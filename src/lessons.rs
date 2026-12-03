//! Lessons: what earlier tasks of this project taught, kept so that the next worker does not solve
//! a solved problem again or walk into a known dead end. The Boss writes them (`lf lessons add`);
//! every worker gets them at the end of its rules, and so does its reviewer.
//!
//! One file per project, `<repo>/.lexa-flow/lessons.md` (LESSONS_FILE), committed with the project. Each lesson is
//! one `- ` line; any other line (a title, a blank line) is kept and ignored, so the file can be
//! edited by hand. Lessons are knowledge, not gates: no command refuses because of one.

use crate::bail;
use crate::config::Ctx;
use crate::util::*;
use regex::Regex;

/// A lesson is one or two sentences; anything longer belongs in the code, a test or the docs.
const MAX_CHARS: usize = 400;
const USAGE: &str = "usage: lf lessons [list] | add [--task <ID or branch>] <text> | rm <number>";

fn file_text(ctx: &Ctx) -> String {
    std::fs::read_to_string(&ctx.lessons_file).unwrap_or_default()
}

/// The lessons in the file's order; their numbers in `lf lessons` are positions in this list.
pub fn all(ctx: &Ctx) -> Vec<String> {
    file_text(ctx).lines().filter_map(|l| l.strip_prefix("- ")).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// A lesson without the `(date, task)` its `add` appended, lowercased: what makes two lessons the same.
fn body(lesson: &str) -> String {
    let stamp = Regex::new(r"\s*\(\d{4}-\d{2}-\d{2}[^)]*\)\s*$").unwrap();
    stamp.replace(lesson, "").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The lessons block for a worker's or a reviewer's rules; empty when the project has none.
pub fn for_role(ctx: &Ctx, role: &str) -> String {
    let lessons = all(ctx);
    if lessons.is_empty() {
        return String::new();
    }
    let lead = if role == "reviewer" {
        "What earlier tasks of this project found out; the worker had this list. A change that solves again what is already solved, or repeats a known dead end, is a finding, as long as the lesson still holds in the code. Say so if one no longer does."
    } else {
        "What earlier tasks of this project found out, so that you do not solve a solved problem again or repeat a dead end. Read them before you design anything. Each was true when it was written: check it against the code before you rely on it, and say in your report if one no longer holds."
    };
    format!("## Lessons from earlier work on this project\n\n{lead}\n\n{}", lessons.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n"))
}

/// Every worker and every reviewer reads the lessons, so the file must stay short.
pub fn warnings(ctx: &Ctx) -> Vec<String> {
    let size = file_text(ctx).len() as i64;
    if ctx.max_lessons_kb <= 0 || size <= ctx.max_lessons_kb * 1024 {
        return vec![];
    }
    vec![format!(
        "the lessons ({}) are {:.1} KB, over MAX_LESSONS_KB={}: every worker and reviewer reads them; remove what the code, a test or the docs now say (lf lessons rm <number>)",
        ctx.lessons_file.display(),
        size as f64 / 1024.0,
        ctx.max_lessons_kb
    )]
}

/// One line for `lf status`.
pub fn summary(ctx: &Ctx) -> String {
    match all(ctx).len() {
        0 => "none yet (lf lessons add \"…\" keeps what a task taught the next worker)".to_string(),
        n => format!("{n} in {} — workers and reviewers get them: lf lessons", ctx.lessons_file.display()),
    }
}

/// Printed where a branch or a feature is closed: the moment a lesson is fresh.
pub fn reminder(ctx: &Ctx, what: &str) -> String {
    format!("lessons: {what}; if that taught something the next worker should know, keep it with `lf lessons add \"…\"` ({} kept so far)", all(ctx).len())
}

fn save(ctx: &Ctx, text: &str) -> Res<()> {
    atomic_write(&ctx.lessons_file, text.as_bytes())
}

pub fn main(ctx: &Ctx, a: &[String]) -> Res<i32> {
    match a.first().map(|s| s.as_str()).unwrap_or("list") {
        "list" => {
            let lessons = all(ctx);
            if lessons.is_empty() {
                println!("No lessons for {} yet ({}).", ctx.proj, ctx.lessons_file.display());
                println!("After a task taught something the next worker should know: lf lessons add [--task <ID>] \"<one or two sentences>\"");
                return Ok(0);
            }
            println!("Lessons of {} ({}): {}", ctx.proj, ctx.lessons_file.display(), lessons.len());
            lessons.iter().enumerate().for_each(|(i, l)| println!("{}. {l}", i + 1));
            warnings(ctx).iter().for_each(|w| println!("warning: {w}"));
        }
        "add" => {
            let (mut task, mut words) = (None, vec![]);
            let mut rest = a[1..].iter();
            while let Some(x) = rest.next() {
                match x.as_str() {
                    "--task" => task = Some(rest.next().ok_or_else(|| fail(USAGE))?.clone()),
                    flag if flag.starts_with("--") && words.is_empty() => bail!("unknown option {flag}\n{USAGE}"),
                    word => words.push(word.to_string()),
                }
            }
            let text = words.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
            let text = text.trim_start_matches("- ").to_string();
            if text.is_empty() {
                bail!("a lesson needs its text\n{USAGE}");
            }
            if text.chars().count() > MAX_CHARS {
                bail!("a lesson is one or two sentences (at most {MAX_CHARS} characters, this one has {}): say what is solved or what does not work, and where; details belong in the code, a test or the docs", text.chars().count());
            }
            // Where it came from, so a later reader can check it: the task and its branch.
            let mut stamp = date("+%Y-%m-%d");
            if let Some(key) = task {
                let reg = crate::tasks::Reg::new(ctx)?;
                let data = reg.read()?;
                let id = reg.find(&data, &key)?;
                stamp += &format!(", {id} {}", text_of(&data["tasks"][id.as_str()], "branch"));
            }
            let lessons = all(ctx);
            if let Some(i) = lessons.iter().position(|l| body(l) == body(&text)) {
                println!("already kept as lesson {}: {}", i + 1, lessons[i]);
                return Ok(0);
            }
            let mut file = file_text(ctx);
            if file.trim().is_empty() {
                file = format!("# Lessons of {}\n\nWhat earlier tasks taught. One lesson per \"- \" line; workers and reviewers get them. `lf lessons` lists, adds and removes them.\n\n", ctx.proj);
            } else if !file.ends_with('\n') {
                file.push('\n');
            }
            file += &format!("- {text} ({stamp})\n");
            save(ctx, &file)?;
            println!("lesson {} kept in {}: {text} ({stamp})", lessons.len() + 1, ctx.lessons_file.display());
            warnings(ctx).iter().for_each(|w| println!("warning: {w}"));
        }
        "rm" => {
            let lessons = all(ctx);
            let n = a.get(1).and_then(|x| x.parse::<usize>().ok()).filter(|n| (1..=lessons.len()).contains(n));
            let Some(n) = n else {
                bail!("no such lesson: `lf lessons` lists them with their numbers ({} now)\n{USAGE}", lessons.len());
            };
            let (mut seen, mut kept) = (0, vec![]);
            for line in file_text(ctx).lines() {
                if line.strip_prefix("- ").is_some_and(|l| !l.trim().is_empty()) {
                    seen += 1;
                    if seen == n {
                        continue;
                    }
                }
                kept.push(line.to_string());
            }
            save(ctx, &(kept.join("\n") + "\n"))?;
            println!("removed lesson {n}: {}", lessons[n - 1]);
        }
        _ => bail!("{USAGE}"),
    }
    Ok(0)
}

fn text_of(v: &serde_json::Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::body;

    #[test]
    fn the_same_lesson_is_recognised_without_its_stamp() {
        assert_eq!(body("Tokens are cached in  auth/cache.py (2026-12-03, T0003 sber-auth)"), body("tokens are cached in auth/cache.py"));
        assert_eq!(body("Use (parentheses) freely (2026-12-03)"), "use (parentheses) freely");
        assert_ne!(body("Tokens are cached"), body("Tokens are cached in auth/cache.py"));
    }
}
