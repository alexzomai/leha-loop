//! Hints by kind of project (PROJECT_KIND in the config): what experience says about building,
//! checking and reviewing a web app, a CLI, a library and so on.
//!
//! They are suggestions, never gates: nothing here may make a command refuse. A worker and a reviewer
//! get their own section at the end of their rules; the Boss reads everything with `lf hints show`.
//! A kind's text comes from, in this order:
//!   1. the project's own copy   <repo>/.lexa-flow/hints/<kind>.md              (`hints copy`, then edit; committed with the project)
//!   2. the user's own file      ~/.config/lexa-flow/hints/<kind>.md            (also how a new kind is added)
//!   3. the text built into the program
use crate::bail;
use crate::config::Ctx;
use crate::util::*;
use std::path::PathBuf;

const BUILT_IN: &[(&str, &str)] = &[
    ("web", include_str!("../hints/web.md")),
    ("backend", include_str!("../hints/backend.md")),
    ("mobile", include_str!("../hints/mobile.md")),
    ("cli", include_str!("../hints/cli.md")),
    ("library", include_str!("../hints/library.md")),
    ("data", include_str!("../hints/data.md")),
    ("desktop", include_str!("../hints/desktop.md")),
    ("infra", include_str!("../hints/infra.md")),
    ("extension", include_str!("../hints/extension.md")),
];
const ROLES: &[&str] = &["boss", "worker", "reviewer"];

pub struct Hint {
    pub kind: String,
    pub text: String,
    /// "project copy", "your own" or "built in"
    pub source: &'static str,
    pub path: Option<PathBuf>,
}
impl Hint {
    fn place(&self) -> String {
        match &self.path {
            Some(p) => format!("{}, {}", self.source, p.display()),
            None => self.source.to_string(),
        }
    }
    fn kb(&self) -> f64 {
        self.text.len() as f64 / 1024.0
    }
    /// The words after the dash in the title line: `# web — sites and web apps`.
    fn about(&self) -> String {
        let title = self.text.lines().next().unwrap_or("").trim_start_matches('#').trim();
        title.split_once('—').or_else(|| title.split_once(" - ")).map(|(_, rest)| rest.trim().to_string()).unwrap_or_default()
    }
}

fn valid_name(kind: &str) -> bool {
    !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !kind.starts_with('-')
}
fn project_file(ctx: &Ctx, kind: &str) -> PathBuf {
    ctx.project_hints.join(format!("{kind}.md"))
}
fn user_file(ctx: &Ctx, kind: &str) -> PathBuf {
    ctx.hints_home.join(format!("{kind}.md"))
}
/// What a project copy is made from and compared with: the user's own file, or the built-in text.
fn base(ctx: &Ctx, kind: &str) -> Option<Hint> {
    if !valid_name(kind) {
        return None;
    }
    let file = user_file(ctx, kind);
    if let Ok(text) = std::fs::read_to_string(&file) {
        return Some(Hint { kind: kind.into(), text, source: "your own", path: Some(file) });
    }
    BUILT_IN.iter().find(|(k, _)| *k == kind).map(|(_, t)| Hint { kind: kind.into(), text: t.to_string(), source: "built in", path: None })
}
pub fn load(ctx: &Ctx, kind: &str) -> Option<Hint> {
    if !valid_name(kind) {
        return None;
    }
    let file = project_file(ctx, kind);
    if let Ok(text) = std::fs::read_to_string(&file) {
        return Some(Hint { kind: kind.into(), text, source: "project copy", path: Some(file) });
    }
    base(ctx, kind)
}
/// Every kind that can be named in PROJECT_KIND: the built-in ones, the user's own files and the project's.
fn known(ctx: &Ctx) -> Vec<String> {
    let mut all: Vec<String> = BUILT_IN.iter().map(|(k, _)| k.to_string()).collect();
    for e in [&ctx.hints_home, &ctx.project_hints].into_iter().filter_map(|d| std::fs::read_dir(d).ok()).flat_map(|d| d.flatten()) {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(kind) = name.strip_suffix(".md").filter(|k| valid_name(k) && !all.iter().any(|a| a == k)) {
            all.push(kind.to_string());
        }
    }
    all
}

/// An unknown kind is a mistake in the config, and it is reported at once: with a silent skip the
/// agents would work without the hints the user expects them to have.
pub fn validate(ctx: &Ctx) -> Res<()> {
    for k in &ctx.kinds {
        if load(ctx, k).is_none() {
            bail!(
                "PROJECT_KIND: no hints for the kind \"{k}\". Known kinds: {}. For a kind of your own, write {} (this project) or {} (every project of yours)",
                known(ctx).join(", "),
                project_file(ctx, if valid_name(k) { k } else { "<name>" }).display(),
                user_file(ctx, if valid_name(k) { k } else { "<name>" }).display()
            );
        }
    }
    Ok(())
}

/// One role's part of a hint file: the text under `## Boss`, `## Worker` or `## Reviewer`.
/// A file without these headings is for everyone and is given whole (without its title line).
fn section(text: &str, role: &str) -> String {
    let heading = |l: &str| l.strip_prefix("## ").map(|h| h.trim().to_lowercase());
    let sectioned = text.lines().any(|l| heading(l).is_some_and(|h| ROLES.contains(&h.as_str())));
    if !sectioned {
        return text.lines().skip_while(|l| l.starts_with("# ") || l.trim().is_empty()).collect::<Vec<_>>().join("\n").trim().to_string();
    }
    let mut out: Vec<&str> = vec![];
    let mut inside = false;
    for l in text.lines() {
        match heading(l) {
            Some(h) => inside = h == role,
            None if inside => out.push(l),
            None => {}
        }
    }
    out.join("\n").trim().to_string()
}

/// The hints block for a worker's or a reviewer's rules; empty when the project has no kind.
pub fn for_role(ctx: &Ctx, role: &str) -> String {
    let parts: Vec<String> = ctx
        .kinds
        .iter()
        .filter_map(|k| load(ctx, k))
        .map(|h| (h.kind.clone(), section(&h.text, role)))
        .filter(|(_, s)| !s.is_empty())
        .map(|(k, s)| format!("### {k}\n{s}"))
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    format!(
        "## Hints for this kind of project ({})\n\nSuggestions from experience with such projects, not rules. The project's own instructions, its notes and your task come first. Use what applies here and skip what does not: you decide.\n\n{}",
        ctx.kinds.join(", "),
        parts.join("\n\n")
    )
}

/// Hint files over the size limit. Every worker and every reviewer reads them, so they must stay short.
pub fn warnings(ctx: &Ctx) -> Vec<String> {
    if ctx.max_hint_kb <= 0 {
        return vec![];
    }
    ctx.kinds
        .iter()
        .filter_map(|k| load(ctx, k))
        .filter(|h| h.text.len() as i64 > ctx.max_hint_kb * 1024)
        .map(|h| {
            let fix = if h.path.is_some() { "shorten that file".to_string() } else { format!("`lf hints copy {}` makes a copy to shorten", h.kind) };
            format!("the {} hints ({}) are {:.1} KB, over MAX_HINT_KB={}: every worker and reviewer reads them; {fix}", h.kind, h.place(), h.kb(), ctx.max_hint_kb)
        })
        .collect()
}

/// One line for `lf status`.
pub fn summary(ctx: &Ctx) -> String {
    if ctx.kinds.is_empty() {
        return format!("not set (PROJECT_KIND in the config adds hints by kind of project: {})", known(ctx).join(", "));
    }
    let kinds: Vec<String> = ctx.kinds.iter().filter_map(|k| load(ctx, k)).map(|h| if h.source == "built in" { h.kind } else { format!("{} ({})", h.kind, h.source) }).collect();
    format!("{} — hints for the Boss, workers and reviewers: lf hints show", kinds.join(", "))
}

const USAGE: &str = "usage: lf hints [list] | show [kind...] | copy <kind> | diff <kind> | reset <kind>";

pub fn main(ctx: &Ctx, a: &[String]) -> Res<i32> {
    let need = |i: usize| -> Res<Hint> {
        let Some(k) = a.get(i) else { bail!("{USAGE}") };
        match base(ctx, k) {
            Some(h) => Ok(h),
            None => Err(fail(format!("no hints for the kind \"{k}\". Known kinds: {}", known(ctx).join(", ")))),
        }
    };
    match a.first().map(|s| s.as_str()).unwrap_or("list") {
        "list" => {
            if ctx.kinds.is_empty() {
                println!("This project has no kind: its agents get no hints. Set PROJECT_KIND=(<kind> ...) in the config.");
            } else {
                println!("This project's kinds (PROJECT_KIND), limit {} KB each:", ctx.max_hint_kb);
                for h in ctx.kinds.iter().filter_map(|k| load(ctx, k)) {
                    println!("  {:<10} {:>4.1} KB  {}  — {}", h.kind, h.kb(), h.place(), h.about());
                }
                for w in warnings(ctx) {
                    println!("warning: {w}");
                }
                println!("Read them: lf hints show. Workers and reviewers get their own part automatically.");
            }
            let others: Vec<String> = known(ctx).into_iter().filter(|k| !ctx.kinds.contains(k)).filter_map(|k| base(ctx, &k)).map(|h| format!("  {:<10} {}", h.kind, h.about())).collect();
            if !others.is_empty() {
                println!("Other kinds:\n{}", others.join("\n"));
            }
        }
        "show" => {
            let kinds: Vec<String> = if a.len() > 1 { a[1..].to_vec() } else { ctx.kinds.clone() };
            if kinds.is_empty() {
                // Asked before a kind is chosen (the first run): show what there is to choose from.
                println!("This project has no PROJECT_KIND yet, so there are no hints to show for it.");
                println!("Kinds:\n{}", known(ctx).iter().filter_map(|k| base(ctx, k)).map(|h| format!("  {:<10} {}", h.kind, h.about())).collect::<Vec<_>>().join("\n"));
                println!("Read one with `lf hints show <kind>`; set the project's kinds with PROJECT_KIND=(<kind> ...) in the config.");
                return Ok(0);
            }
            for k in &kinds {
                let Some(h) = load(ctx, k) else { bail!("no hints for the kind \"{k}\". Known kinds: {}", known(ctx).join(", ")) };
                println!("== {} ({}, {:.1} KB)\n{}\n", h.kind, h.place(), h.kb(), h.text.trim_end());
            }
            println!("These are suggestions, not rules. To change one for this project: lf hints copy <kind>, then edit the copy.");
        }
        "copy" => {
            let h = need(1)?;
            let file = project_file(ctx, &h.kind);
            if file.is_file() {
                println!("{}", file.display());
                eprintln!("it already exists: edit it (lf hints diff {0} shows your changes, lf hints reset {0} removes it)", h.kind);
                return Ok(0);
            }
            atomic_write(&file, h.text.as_bytes())?;
            // stdout is the path alone, so a script can take it; the explanation goes to stderr
            println!("{}", file.display());
            eprintln!("wrote it from the {} text: edit this copy; it replaces the {} hints for the project {} only and is committed with the project", h.source, h.kind, ctx.proj);
            eprintln!("keep it under {} KB; `lf hints diff {}` shows what you changed, `lf hints reset {}` goes back", ctx.max_hint_kb, h.kind, h.kind);
        }
        "diff" => {
            let h = need(1)?;
            let file = project_file(ctx, &h.kind);
            if !file.is_file() {
                println!("{} has no project copy: it uses the {} text unchanged", h.kind, h.source);
                return Ok(0);
            }
            let original = ctx.state.join(format!("hints-{}.original.md", h.kind));
            atomic_write(&original, h.text.as_bytes())?;
            let (from, to) = (show(&original), show(&file));
            let out = exec(&["git", "diff", "--no-index", "--no-color", "--", &from, &to], None, None).map(|o| o.out).unwrap_or_default();
            let _ = std::fs::remove_file(&original);
            let body: Vec<&str> = out.lines().filter(|l| !l.starts_with("diff --git") && !l.starts_with("index ") && !l.starts_with("--- ") && !l.starts_with("+++ ")).collect();
            if body.is_empty() {
                println!("{}: the project copy is the same as the {} text", h.kind, h.source);
            } else {
                println!("{}: the project copy ({}) against the {} text\n{}", h.kind, file.display(), h.source, body.join("\n"));
            }
        }
        "reset" => {
            let h = need(1)?;
            let file = project_file(ctx, &h.kind);
            if !file.is_file() {
                println!("{} has no project copy", h.kind);
                return Ok(0);
            }
            std::fs::remove_file(&file)?;
            let _ = std::fs::remove_dir(file.parent().unwrap()); // only if it is empty now
            println!("removed {}: the project uses the {} {} hints again", file.display(), h.source, h.kind);
        }
        _ => bail!("{USAGE}"),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_gets_only_its_own_section() {
        let text = "# web — sites\n\n## Boss\n- plan\n\n## Worker\n- build\n- check\n\n## Reviewer\n- judge\n";
        assert_eq!(section(text, "worker"), "- build\n- check");
        assert_eq!(section(text, "reviewer"), "- judge");
        assert_eq!(section("# web\n\n## Boss\n- plan\n", "worker"), "");
    }
    #[test]
    fn a_file_without_role_sections_is_for_everyone() {
        assert_eq!(section("# game — games\n\n- keep the frame rate\n\n## Assets\n- small\n", "reviewer"), "- keep the frame rate\n\n## Assets\n- small");
    }
    #[test]
    fn built_in_hints_have_a_title_and_all_three_roles_and_stay_small() {
        for (kind, text) in BUILT_IN {
            assert!(text.starts_with(&format!("# {kind} — ")), "{kind}: title");
            for role in ROLES {
                let n = section(text, role).lines().filter(|l| l.starts_with("- ")).count();
                assert!((4..=9).contains(&n), "{kind}/{role}: {n} hints");
            }
            assert!(text.len() < 3 * 1024, "{kind} is {} bytes", text.len());
            assert!(valid_name(kind));
        }
        assert!(!valid_name("../x") && !valid_name("") && !valid_name("Web"));
    }
}
