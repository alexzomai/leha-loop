//! The project's config is bash that `lf` executes, and it lives in the repository
//! (`.lexa-flow/config.env`), where a clone, a pull or a merge can change it. So a config file is
//! executed only when this user has approved exactly its current text with `lf trust`.
//!
//! The approved copies are kept outside the repository, in `~/.config/lexa-flow/trusted/<id>/`, so
//! nothing in the repository can approve itself. A file that does not exist needs no approval.

use crate::bail;
use crate::util::*;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The config files of a project, in the order they are read: the shared one, then this machine's.
pub fn files(repo: &Path) -> [(&'static str, PathBuf); 2] {
    let home = repo.join(".lexa-flow");
    [("config.env", home.join("config.env")), ("local-config.env", home.join("local/config.env"))]
}

fn store(repo: &Path) -> PathBuf {
    let id: String = Sha256::digest(show(repo).as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    home().join(".config/lexa-flow/trusted").join(id)
}

/// Config files that exist and differ from what was approved, with the approved copy's path.
fn pending(repo: &Path) -> Vec<(PathBuf, PathBuf)> {
    let store = store(repo);
    files(repo)
        .into_iter()
        .filter_map(|(name, file)| {
            let now = std::fs::read(&file).ok()?;
            let approved = store.join(name);
            (std::fs::read(&approved).ok().as_ref() != Some(&now)).then_some((file, approved))
        })
        .collect()
}

/// Refuses to go on while a config file is new or changed: nothing of it has been executed yet.
pub fn check(repo: &Path) -> Res<()> {
    let waiting = pending(repo);
    if waiting.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = waiting.iter().map(|(f, _)| show(f)).collect();
    bail!(
        "{} is not trusted on this machine: it is new, or it changed since it was approved. It is bash and lf executes it, so nothing was run. See what changed with `lf trust --show`; approve it with `lf trust` if you made the change or the user agreed to it.",
        names.join(" and ")
    )
}

pub fn main(repo: &Path, a: &[String]) -> Res<i32> {
    let waiting = pending(repo);
    match a.first().map(|s| s.as_str()) {
        Some("--show") => {
            if waiting.is_empty() {
                println!("nothing to approve: every config file in {} is the approved one", repo.join(".lexa-flow").display());
                return Ok(0);
            }
            for (file, approved) in &waiting {
                if approved.is_file() {
                    println!("== {} changed since it was approved:", file.display());
                    let o = exec(&["git", "--no-pager", "diff", "--no-index", "--no-color", &show(approved), &show(file)], None, None)?;
                    println!("{}", o.out.lines().skip(4).collect::<Vec<_>>().join("\n"));
                } else {
                    println!("== {} was never approved; all of it is new:", file.display());
                    println!("{}", std::fs::read_to_string(file).unwrap_or_default().trim_end());
                }
            }
            println!("\nApprove with `lf trust` if you made the change or the user agreed to it.");
        }
        None => {
            let store = store(repo);
            let existing: Vec<_> = files(repo).into_iter().filter(|(_, f)| f.is_file()).collect();
            if existing.is_empty() {
                println!("no config in {} yet: `lf playbook config` prints the template for config.env", repo.join(".lexa-flow").display());
                return Ok(0);
            }
            atomic_write(&store.join("repo"), show(repo).as_bytes())?;
            for (name, file) in files(repo) {
                match std::fs::read(&file) {
                    Ok(text) => atomic_write(&store.join(name), &text)?,
                    Err(_) => {
                        let _ = std::fs::remove_file(store.join(name));
                    }
                }
            }
            for (_, file) in &existing {
                let changed = waiting.iter().any(|(f, _)| f == file);
                println!("{}: {}", file.display(), if changed { "approved" } else { "already approved" });
            }
        }
        _ => bail!("usage: lf trust [--show]"),
    }
    Ok(0)
}
