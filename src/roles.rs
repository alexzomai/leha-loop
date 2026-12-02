//! Role templates: `{{VAR}}` placeholders, `{{NOTES}}` for the project notes.
//! The built-in texts are compiled in; a file with the same name in `$LEHA_LOOP_ROLES` or
//! `~/.config/leha-loop/roles/` replaces one for every project.
use crate::bail;
use crate::config::Ctx;
use crate::util::*;
use regex::Regex;

const BUILT_IN: &[(&str, &str)] = &[
    ("worker.md", include_str!("../roles/worker.md")),
    ("reviewer.md", include_str!("../roles/reviewer.md")),
    ("review-task.md", include_str!("../roles/review-task.md")),
    ("merger.md", include_str!("../roles/merger.md")),
    ("slice-worker.md", include_str!("../roles/slice-worker.md")),
    ("slice-review.md", include_str!("../roles/slice-review.md")),
];

fn template(name: &str) -> Res<String> {
    let dirs = [env("LEHA_LOOP_ROLES").map(std::path::PathBuf::from), Some(home().join(".config/leha-loop/roles"))];
    for dir in dirs.into_iter().flatten() {
        if let Ok(t) = std::fs::read_to_string(dir.join(name)) {
            return Ok(t);
        }
    }
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, t)| t.to_string()).ok_or_else(|| fail(format!("no role template {name}")))
}

/// An unknown `{{VAR}}` is an error, so a typo in a template does not silently become an empty string.
pub fn render(ctx: &Ctx, name: &str, vars: &[(&str, &str)]) -> Res<String> {
    let notes = std::fs::read_to_string(&ctx.notes_file).unwrap_or_default();
    let (repo, cli) = (show(&ctx.repo), ctx.exe.clone());
    let mut all: Vec<(&str, &str)> = vec![
        ("PROJ", &ctx.proj), ("REPO", &repo), ("BASE", &ctx.base), ("TARGET_WT", &repo),
        ("DEV_PORT", &ctx.dev_port), ("CLI", &cli), ("NOTES", notes.trim_end()),
    ];
    all.extend_from_slice(vars); // later entries win
    let value = |k: &str| all.iter().rev().find(|(n, _)| *n == k).map(|(_, v)| *v);
    let t = template(name)?;
    let re = Regex::new(r"\{\{(\w+)\}\}").unwrap();
    let mut missing: Vec<&str> = re.captures_iter(&t).map(|c| c.get(1).unwrap().as_str()).filter(|k| value(k).is_none()).collect();
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        bail!("{name}: unknown template variables: {}", missing.join(", "));
    }
    Ok(re.replace_all(&t, |c: &regex::Captures| value(&c[1]).unwrap_or("").to_string()).trim_end().to_string())
}

pub fn names() -> Vec<&'static str> {
    BUILT_IN.iter().map(|(n, _)| *n).collect()
}
pub fn built_in(name: &str) -> Option<&'static str> {
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}
