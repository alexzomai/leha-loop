//! Durable tasks: registry, queue, ownership, reports, recovery. No daemon, no auto-merge,
//! and a terminal going idle is never task success.
use crate::bail;
use crate::config::Ctx;
use crate::util::*;
use crate::{cmds, state};
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::path::{Path, PathBuf};

pub const ACTIVE: &[&str] = &["starting", "working", "ready_for_review", "reviewing", "changes_requested", "approved", "merging", "question", "blocked", "lost", "failed"];
pub const FINAL: &[&str] = &["merged", "cancelled"];
pub const REPORTS: &[&str] = &["progress", "ready_for_review", "question", "blocked", "failed", "approved", "changes_requested"];
// Generated lockfiles do not count towards a branch's size.
const LOCKS: &[&str] = &["package-lock.json", "yarn.lock", "pnpm-lock.yaml", "bun.lock", "bun.lockb", "Cargo.lock", "poetry.lock", "uv.lock", "go.sum", "composer.lock", "Gemfile.lock"];
const SHELLS: &[&str] = &["sh", "bash", "zsh", "fish", "dash", "pwsh", "powershell"];

/// A reserved launch handed from the registry to `mkworker`.
pub struct Launch {
    pub id: String,
    pub claim: String,
    pub resume: bool,
    pub worktree: String,
    pub port: String,
    pub base: String,
    pub owner: String,
    /// The caller already holds the launch lock.
    pub locked: bool,
}

fn st(t: &Value) -> &str {
    t["state"].as_str().unwrap_or("")
}
fn is(t: &Value, set: &[&str]) -> bool {
    set.contains(&st(t))
}
fn tasks(data: &Value) -> impl Iterator<Item = &Value> {
    data["tasks"].as_object().into_iter().flat_map(|m| m.values())
}

pub fn live_address(value: Option<String>) -> Res<String> {
    let Some(value) = value else { bail!("an explicit live coordinator is required (--owner or HC_TERMINAL_ID)") };
    let t = hc_json(&["get", &value])?;
    let address = text(&t, "address");
    if t["state"] != "live" || address.is_empty() {
        bail!("coordinator is not live");
    }
    Ok(address)
}
fn caller() -> Res<String> {
    live_address(env("HC_TERMINAL_ID").or_else(|| env("FB_PARENT")))
}

pub fn scopes(values: &[String]) -> Res<Vec<String>> {
    let mut result: Vec<String> = vec![];
    for raw in values {
        let mut value = raw.trim_end_matches('/').to_string();
        if value.is_empty() {
            value = ".".into();
        }
        if value.starts_with('/') || value.split('/').any(|p| p == "..") || value.contains('\\') || value.chars().any(|c| (c as u32) < 32 || "*?[".contains(c)) {
            bail!("ownership must be literal repository-relative files/directories, not globs or parent paths");
        }
        let parts: Vec<&str> = value.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
        let value = if parts.is_empty() { ".".to_string() } else { parts.join("/") };
        if !result.contains(&value) {
            result.push(value);
        }
    }
    if result.is_empty() {
        bail!("declare at least one --owns file/directory (use . explicitly for the whole repository)");
    }
    Ok(result)
}
pub fn overlap(left: &[String], right: &[String]) -> bool {
    left.iter().any(|a| right.iter().any(|b| a == "." || b == "." || a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))))
}

/// A kept shell must not be mistaken for the agent that used to run in the terminal.
pub(crate) fn is_shell(t: &Value) -> bool {
    let fg = &t["foreground"];
    let argv = if truthy(&fg["argv"]) { &fg["argv"] } else { &t["argv"] };
    let Some(first) = argv.get(0).and_then(|a| a.as_str()) else { return false };
    let name = Path::new(first).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    SHELLS.contains(&name.as_str())
        && (!truthy(&t["status"]) || (!fg["pid"].is_null() && fg["pid"] == t["pid"]))
        && (!truthy(&fg["pid"]) || fg["pid"] == t["pid"])
}
fn verified(t: &Value) -> bool {
    truthy(&t["status"]["app"]) || truthy(&t["program"]["agent"])
}
fn is_live(t: &Value) -> bool {
    t["state"] == "live"
}

pub struct Reg<'a> {
    pub ctx: &'a Ctx,
    repo: String,
    path: PathBuf,
}

impl<'a> Reg<'a> {
    pub fn new(ctx: &'a Ctx) -> Res<Self> {
        std::fs::create_dir_all(&ctx.task_home)?;
        let repo = show(&std::fs::canonicalize(&ctx.repo).unwrap_or_else(|_| ctx.repo.clone()));
        Ok(Reg { ctx, repo, path: ctx.task_home.join("tasks.json") })
    }
    pub fn lock(&self, name: &str) -> Res<File> {
        lock(&self.ctx.task_home.join(format!("{name}.lock")))
    }
    pub fn read(&self) -> Res<Value> {
        if !self.path.exists() {
            return Ok(json!({"version": 1, "repo": self.repo, "project": self.ctx.proj, "sequence": 0, "tasks": {}, "outbox": {}}));
        }
        let data: Value = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or_else(|| fail("task registry unreadable; refusing to reset or overwrite it"))?;
        if data["version"] != 1 || data["repo"] != self.repo.as_str() || !data["tasks"].is_object() {
            bail!("registry version/repository mismatch; use a separate FB_PROJ/FB_TASK_HOME");
        }
        Ok(data)
    }
    fn save(&self, data: &Value) -> Res<()> {
        atomic_json(&self.path, data)
    }
    fn runtime(&self) -> Res<Map<String, Value>> {
        state::load(&self.ctx.state_file).map_err(|_| fail("runtime state unreadable; cannot safely allocate a worker"))
    }
    fn features(&self) -> Res<Map<String, Value>> {
        state::load(&self.ctx.features_file).map_err(|_| fail("feature registry unreadable; refusing to guess a merge target"))
    }
    /// The branch a task forks from and is merged into: the project BASE, or an open feature's integration branch.
    fn target(&self, into: Option<&str>) -> Res<String> {
        let Some(into) = into else { return Ok(self.ctx.base.clone()) };
        if self.features()?.get(into).map(|f| text(f, "phase")).as_deref() != Some("open") {
            bail!("no open feature branch {into}; create it with `feature add`");
        }
        Ok(into.to_string())
    }
    fn check_base(&self, task: &Value) -> Res<()> {
        if let Some(into) = task["into"].as_str() {
            self.target(Some(into))?;
        } else if task["base"] != self.ctx.base.as_str() {
            bail!("BASE changed since task creation; inspect the task instead of silently changing its target");
        }
        Ok(())
    }
    fn slices<'d>(&self, data: &'d Value, feature: &str) -> Vec<&'d Value> {
        tasks(data).filter(|t| t["into"] == feature).collect()
    }
    fn unfinished(&self, data: &Value, feature: &str) -> Res<()> {
        let open: Vec<String> = self.slices(data, feature).iter().filter(|t| !is(t, FINAL)).map(|t| format!("{} {} ({})", text(t, "id"), text(t, "branch"), st(t))).collect();
        if !open.is_empty() {
            bail!("unfinished slices: {}", open.join(", "));
        }
        Ok(())
    }
    pub fn feature_slices_done(&self, feature: &str) -> Res<()> {
        if !self.features()?.contains_key(feature) {
            bail!("unknown feature: {feature}");
        }
        self.unfinished(&self.read()?, feature)?;
        let left: Vec<String> = self.runtime()?.iter().filter(|(_, v)| v["base"] == feature).map(|(b, _)| b.clone()).collect();
        if !left.is_empty() {
            bail!("slices not cleaned up yet: {}", left.join(", "));
        }
        Ok(())
    }
    /// Ok("<feature>@<sha>, N slices merged") when the feature may go to BASE.
    pub fn feature_check(&self, data: &Value, feature: &str) -> Res<String> {
        let features = self.features()?;
        let Some(f) = features.get(feature).filter(|f| f["phase"] == "open") else { bail!("{feature} is not an open feature") };
        self.unfinished(data, feature)?;
        let merged = self.slices(data, feature).iter().filter(|t| st(t) == "merged").count();
        if merged == 0 {
            bail!("no slice has been merged into it");
        }
        let wt = text(f, "wt");
        if wt.is_empty() || !p(&wt).is_dir() || git(p(&wt), &["branch", "--show-current"]).unwrap_or_default() != feature {
            bail!("integration worktree is missing or not on the feature branch");
        }
        if !git(p(&wt), &["status", "--porcelain"])?.is_empty() {
            bail!("integration worktree {wt} has uncommitted changes");
        }
        Ok(format!("{feature}@{}, {merged} slices merged", git(p(&wt), &["rev-parse", "--short", "HEAD"])?))
    }
    pub fn feature_name_free(&self, name: &str) -> Res<()> {
        if tasks(&self.read()?).any(|t| !is(t, FINAL) && t["branch"] == name) {
            bail!("an unfinished task already uses that branch name");
        }
        Ok(())
    }

    /// A task by ID, or the newest task of a branch. Returns its ID.
    pub fn find(&self, data: &Value, key: &str) -> Res<String> {
        if data["tasks"].get(key).is_some() {
            return Ok(key.to_string());
        }
        tasks(data).filter(|t| t["branch"] == key).max_by_key(|t| t["number"].as_i64().unwrap_or(0)).map(|t| text(t, "id")).ok_or_else(|| fail(format!("unknown task: {key}")))
    }
    /// The command must come from the recorded coordinator (or the recorded worker).
    fn actor(&self, task: &Value, worker: bool) -> Res<String> {
        let address = caller()?;
        let expected = if worker { text(task, "terminal") } else { text(task, "owner") };
        if address != expected {
            bail!("command must be run by the recorded {}", if worker { "worker" } else { "coordinator" });
        }
        Ok(address)
    }
    fn event(task: &mut Value, kind: &str, details: Value) {
        let at = now();
        task["updated_at"] = json!(at);
        let mut entry = json!({"at": at, "kind": kind});
        for (k, v) in details.as_object().into_iter().flatten() {
            entry[k.as_str()] = v.clone();
        }
        if !task["history"].is_array() {
            task["history"] = json!([]);
        }
        task["history"].as_array_mut().unwrap().push(entry);
    }
    fn text_file(path: &Path) -> Res<String> {
        let bytes = std::fs::read(path).map_err(|e| fail(format!("{}: {e}", path.display())))?;
        if bytes.iter().all(|b| b.is_ascii_whitespace()) || bytes.len() > 1024 * 1024 {
            bail!("brief/report must be nonempty and at most 1 MiB");
        }
        String::from_utf8(bytes).map_err(|_| fail("brief/report must be UTF-8"))
    }

    #[allow(clippy::too_many_arguments)]
    fn add(&self, data: &mut Value, branch: &str, name: &str, brief: &Path, owned: &[String], owner: &str, deps: &[String], into: Option<&str>) -> Res<String> {
        git(&self.ctx.repo, &["check-ref-format", "--branch", branch])?;
        let base = self.target(into)?;
        let open: Vec<String> = self.features()?.iter().filter(|(_, f)| f["phase"] == "open").map(|(k, _)| k.clone()).collect();
        if open.iter().any(|f| f == branch || branch.starts_with(&format!("{f}/")) || f.starts_with(&format!("{branch}/"))) {
            bail!("branch name collides with a feature branch; name a slice <feature>-<part>, without a slash");
        }
        if !Regex::new(r"^[A-Za-z0-9_-]{1,32}$").unwrap().is_match(name) {
            bail!("terminal name must be 1–32 letters, digits, hyphens or underscores");
        }
        if tasks(data).any(|t| !is(t, FINAL) && (t["branch"] == branch || t["worker"] == name)) {
            bail!("an unfinished task already uses that branch or terminal name");
        }
        let mut dependencies: Vec<String> = vec![];
        for key in deps {
            let Some(dep) = data["tasks"].get(key) else { bail!("dependency must name an existing task ID: {key}") };
            // "Merged" means merged into the dependency's own target; another target would not contain it.
            if dep["base"] != base.as_str() {
                bail!("dependency {key} merges into {}, not {base}", text(dep, "base"));
            }
            if !dependencies.contains(key) {
                dependencies.push(key.clone());
            }
        }
        let number = data["sequence"].as_i64().unwrap_or(0) + 1;
        data["sequence"] = json!(number);
        let key = format!("T{number:04}");
        let mut owned = scopes(owned)?;
        // A slice has no OpenSpec change of its own: its feature's change belongs to the Boss.
        if self.ctx.repo.join("openspec").is_dir() && into.is_none() {
            owned.push(format!("openspec/changes/{branch}"));
            owned = scopes(&owned)?;
        }
        let body = Self::text_file(brief)?;
        let copy = self.ctx.task_home.join("briefs").join(format!("{key}.md"));
        atomic_write(&copy, body.as_bytes())?;
        let mut task = json!({"id": key, "number": number, "branch": branch, "worker": name, "brief": show(&copy), "owns": owned, "owner": owner,
            "depends_on": dependencies, "state": "todo", "repo": self.repo, "base": base, "created_at": now(), "updated_at": now(), "history": [], "attempts": 0});
        if let Some(into) = into {
            task["into"] = json!(into);
        }
        Self::event(&mut task, "created", json!({}));
        data["tasks"][key.as_str()] = task;
        Ok(key)
    }

    /// Why a queued task cannot start right now, or None.
    fn reason(&self, data: &Value, id: &str) -> Res<Option<String>> {
        let task = &data["tasks"][id];
        let waiting: Vec<String> = strings(&task["depends_on"]).into_iter().filter(|k| st(&data["tasks"][k.as_str()]) != "merged").collect();
        if !waiting.is_empty() {
            return Ok(Some(format!("dependencies not accepted/merged: {}", waiting.join(", "))));
        }
        let active: Vec<&Value> = tasks(data).filter(|t| t["id"] != id && is(t, ACTIVE)).collect();
        let legacy: Vec<String> = self
            .runtime()?
            .iter()
            .filter(|(b, v)| {
                !["merged", "cleaned", "cancelled"].contains(&text(v, "phase").as_str())
                    && !tasks(data).any(|t| t["branch"] == b.as_str() && (v["task_id"] == t["id"] || (truthy(&v["term"]) && v["term"] == t["terminal"])))
            })
            .map(|(b, _)| b.clone())
            .collect();
        if !legacy.is_empty() {
            return Ok(Some(format!("legacy workers have unknown ownership; adopt them first: {}", legacy.join(", "))));
        }
        if active.len() as i64 >= self.ctx.max_parallel {
            return Ok(Some(format!("parallel limit {}", self.ctx.max_parallel)));
        }
        let owns = strings(&task["owns"]);
        let conflicts: Vec<String> = active.iter().filter(|t| overlap(&owns, &strings(&t["owns"]))).map(|t| text(t, "id")).collect();
        if !conflicts.is_empty() {
            return Ok(Some(format!("file ownership held by: {}", conflicts.join(", "))));
        }
        Ok(None)
    }
    fn claim(&self, data: &mut Value, id: &str, resume: bool) -> Res<String> {
        self.check_base(&data["tasks"][id])?;
        if let Some(reason) = self.reason(data, id)? {
            bail!("{reason}");
        }
        let claim = hex(16);
        let task = &mut data["tasks"][id];
        task["state"] = json!("starting");
        task["claim"] = json!(claim);
        task["launch_attempted"] = json!(false);
        task["resume"] = json!(resume);
        task["attempts"] = json!(task["attempts"].as_i64().unwrap_or(0) + 1);
        Self::event(task, "claimed", json!({"resume": resume}));
        Ok(claim)
    }

    /// Called by `mkworker` before it creates anything: consume a registry claim, or register a
    /// direct launch with conservative whole-repository ownership.
    pub fn reserve(&self, branch: &str, name: &str, brief: &Path, owner: &str, launch: Option<&Launch>) -> Res<String> {
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let id = if let Some(l) = launch {
            let id = self.find(&data, &l.id)?;
            let task = &data["tasks"][id.as_str()];
            let same_brief = std::fs::canonicalize(brief).ok() == std::fs::canonicalize(text(task, "brief")).ok();
            if st(task) != "starting" || task["claim"] != l.claim.as_str() || truthy(&task["launch_attempted"]) || task["branch"] != branch || task["worker"] != name || task["owner"] != owner || !same_brief {
                bail!("invalid or already consumed task launch claim");
            }
            id
        } else {
            let id = self.add(&mut data, branch, name, brief, &[".".to_string()], owner, &[], None)?;
            if self.claim(&mut data, &id, false).is_err() {
                let task = &mut data["tasks"][id.as_str()];
                task["state"] = json!("queued");
                Self::event(task, "queued", json!({}));
                self.save(&data)?;
                bail!("direct launch queued as {id}; inspect `task list`, then use `task schedule`");
            }
            id
        };
        self.save(&data)?;
        Ok(id)
    }

    /// A launcher's phase change. Branches without a task keep their old workflow.
    pub fn phase(&self, branch: &str, phase: &str, pairs: &[(&str, &str)]) -> Res<()> {
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let Ok(id) = self.find(&data, branch) else { return Ok(()) };
        let snapshot = data["tasks"][id.as_str()].clone();
        if is(&snapshot, FINAL) {
            return Ok(());
        }
        let state = st(&snapshot);
        let mut next: Option<&str> = None;
        match phase {
            "preparing" => {
                if state != "starting" {
                    bail!("task is not reserved for setup");
                }
            }
            "launching" => {
                if state != "starting" || truthy(&snapshot["launch_attempted"]) {
                    bail!("launch already attempted");
                }
            }
            "working" => {
                if state != "starting" {
                    bail!("task is not reserved for launch");
                }
                next = Some("working");
            }
            "failed" | "lost" => {
                if !["starting", "working", "lost"].contains(&state) {
                    return Ok(());
                }
                next = Some(phase);
            }
            "reviewing" => {
                if !["ready_for_review", "changes_requested", "reviewing"].contains(&state) {
                    bail!("report ready_for_review before starting review");
                }
                next = Some("reviewing");
            }
            "merging" => {
                if !["approved", "merging"].contains(&state) {
                    bail!("report approved after verdict before merging");
                }
                if text(&snapshot, "approved_sha") != self.check_approval(&snapshot)? {
                    bail!("report approved for the current SHA before merging");
                }
                next = Some("merging");
            }
            _ => {}
        }
        let task = &mut data["tasks"][id.as_str()];
        if phase == "launching" {
            task["launch_attempted"] = json!(true);
        }
        if let Some(s) = next {
            task["state"] = json!(s);
        }
        for (k, v) in pairs {
            task[*k] = json!(v);
        }
        Self::event(task, phase, json!({}));
        self.save(&data)
    }

    fn check_checkout(&self, task: &Value) -> Res<String> {
        let wt = text(task, "worktree");
        if wt.is_empty() || !p(&wt).is_dir() {
            bail!("recorded worktree is missing; no checkout will be recreated automatically");
        }
        let top = git(p(&wt), &["rev-parse", "--show-toplevel"])?;
        if std::fs::canonicalize(&top).ok() != std::fs::canonicalize(&wt).ok() || git(p(&wt), &["branch", "--show-current"])? != text(task, "branch") {
            bail!("recorded worktree no longer holds the task branch");
        }
        Ok(wt)
    }
    /// Clean checkout, and committed changes only inside the declared ownership. Returns HEAD.
    fn check_ready(&self, task: &Value) -> Res<String> {
        self.check_base(task)?;
        let wt = self.check_checkout(task)?;
        if !git(p(&wt), &["status", "--porcelain"])?.is_empty() {
            bail!("commit work before reporting ready/approved");
        }
        let head = git(p(&wt), &["rev-parse", "HEAD"])?;
        let changed = must(&["git", "-C", &wt, "diff", "--name-only", "-z", &format!("{}...HEAD", text(task, "base"))])?;
        let owns = strings(&task["owns"]);
        let outside: Vec<&str> = changed.split('\0').filter(|f| !f.is_empty() && !overlap(&owns, &[f.to_string()])).collect();
        if !outside.is_empty() {
            bail!("changes outside declared ownership: {}", outside.join(", "));
        }
        Ok(head)
    }
    fn check_approval(&self, task: &Value) -> Res<String> {
        let head = self.check_ready(task)?;
        let (code, line) = cmds::verdict(self.ctx, &text(task, "branch"))?;
        if code != 0 {
            bail!("{line}");
        }
        Ok(head)
    }
    /// Changed lines of the task's branch against its base.
    fn size(&self, task: &Value) -> Res<Value> {
        let range = format!("{}...HEAD", text(task, "base"));
        let excludes: Vec<String> = LOCKS.iter().map(|n| format!(":(exclude,glob)**/{n}")).collect();
        let wt = text(task, "worktree");
        let mut argv = vec!["git", "-C", &wt, "diff", "--numstat", &range, "--", "."];
        argv.extend(excludes.iter().map(|s| s.as_str()));
        let out = must(&argv)?;
        let rows: Vec<Vec<&str>> = out.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
        let lines: i64 = rows.iter().filter_map(|r| Some(r.first()?.parse::<i64>().ok()? + r.get(1)?.parse::<i64>().ok()?)).sum();
        let limit = self.ctx.max_slice_lines;
        Ok(json!({"lines": lines, "files": rows.len(), "limit": limit, "over": limit > 0 && lines > limit}))
    }

    /// Send one stored report to its recorded owner. Never --force, never blindly repeated.
    fn deliver(&self, key: &str, retry_uncertain: bool) -> Res<String> {
        let _delivery = self.lock("delivery")?;
        let (owner, message) = {
            let _guard = self.lock("registry")?;
            let mut data = self.read()?;
            let item = data["outbox"][key].clone();
            if item["delivery"] == "delivered" {
                return Ok("delivered".into());
            }
            if item["delivery"] == "sending" && !retry_uncertain {
                return Ok("uncertain — inspect before retrying".into());
            }
            let owner = text(&item, "owner");
            let check = (|| -> Res<()> {
                let t = hc_json(&["get", &owner])?;
                if !is_live(&t) || is_shell(&t) {
                    bail!("owner is gone or is a shell");
                }
                if !verified(&t) {
                    bail!("owner program cannot be verified; not sending text to an unknown terminal");
                }
                Ok(())
            })();
            if let Err(e) = check {
                data["outbox"][key]["delivery"] = json!("pending");
                data["outbox"][key]["error"] = json!(e.msg);
                self.save(&data)?;
                return Ok("pending".into());
            }
            data["outbox"][key]["delivery"] = json!("sending");
            self.save(&data)?;
            (owner, text(&item, "message"))
        };
        // Never --force: a real permission prompt must not be answered by a task report.
        if let Err(e) = must(&["hc", "send", &owner, &message]) {
            let _guard = self.lock("registry")?;
            let mut data = self.read()?;
            data["outbox"][key]["delivery"] = json!("sending");
            data["outbox"][key]["error"] = json!(e.msg);
            self.save(&data)?;
            return Ok("uncertain — inspect before retrying".into());
        }
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        data["outbox"][key]["delivery"] = json!("delivered");
        data["outbox"][key]["delivered_at"] = json!(now());
        self.save(&data)?;
        Ok("delivered".into())
    }

    pub fn report(&self, key: &str, state: &str, file: &Path) -> Res<Value> {
        if !REPORTS.contains(&state) {
            bail!("unsupported worker report state");
        }
        let body = Self::text_file(file)?;
        let (task, digest, size) = {
            let _guard = self.lock("registry")?;
            let mut data = self.read()?;
            let id = self.find(&data, key)?;
            let snapshot = data["tasks"][id.as_str()].clone();
            self.actor(&snapshot, true)?;
            if is(&snapshot, FINAL) {
                bail!("task is already final");
            }
            let mut head = if ["ready_for_review", "approved"].contains(&state) { self.check_ready(&snapshot)? } else { String::new() };
            if state == "approved" {
                head = self.check_approval(&snapshot)?;
            }
            let size = if head.is_empty() { Value::Null } else { self.size(&snapshot)? };
            let digest: String = Sha256::digest(format!("{id}\0{state}\0{head}\0{body}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
            // The same report again only retries its delivery while it is the task's latest one. After
            // another report (blocked, then ready again with the same words) it is a new report.
            let latest = text(&snapshot, "report").ends_with(&format!("{digest}.md"));
            if data["outbox"].get(&digest).is_none() || !latest {
                let report = self.ctx.task_home.join("reports").join(&id).join(format!("{digest}.md"));
                atomic_write(&report, body.as_bytes())?;
                let task = &mut data["tasks"][id.as_str()];
                task["state"] = json!(if state == "progress" { "working" } else { state });
                task["report"] = json!(show(&report));
                let mut note = String::new();
                if !head.is_empty() {
                    task["reported_sha"] = json!(head);
                    task["size"] = size.clone();
                    note = format!("\nSize: {} changed lines in {} files against {}", size["lines"], size["files"], text(task, "base"));
                    if size["over"] == true {
                        // A warning for the Boss to weigh, so it says how far over: 7% of finished work is not 70%.
                        let (lines, limit) = (size["lines"].as_i64().unwrap_or(0), size["limit"].as_i64().unwrap_or(0).max(1));
                        note += &format!(" — OVER MAX_SLICE_LINES={limit} by {}%. A warning, not a gate: a small overshoot of finished work is fine; if more is still to be written, it goes into another slice instead of growing this branch", (lines - limit) * 100 / limit);
                    }
                }
                if state == "ready_for_review" {
                    // The moment the Boss decides on another round: it sees the earlier ones as a set.
                    let rounds = cmds::rounds_note(self.ctx, &text(task, "branch"));
                    if !rounds.is_empty() {
                        note += &format!("\n{rounds}");
                    }
                }
                if state == "approved" {
                    task["approved_sha"] = json!(head);
                }
                Self::event(task, "reported", json!({"report_state": state, "report": show(&report), "sha": head}));
                let at = if head.is_empty() { String::new() } else { format!("@{head}") };
                let message = format!("LEXA REPORT {id} {state} {}{at}{note}\nReport: {}\n{body}", text(task, "branch"), show(&report));
                let owner = text(task, "owner");
                data["outbox"][digest.as_str()] = json!({"task": id, "owner": owner, "delivery": "pending", "message": message});
                self.save(&data)?;
            }
            (data["tasks"][id.as_str()].clone(), digest, size)
        };
        // Only the actual independent worker may update its own attention label.
        if on_path("herdr-attention") {
            let phase = match state {
                "progress" | "changes_requested" => "working",
                "ready_for_review" | "approved" => "review",
                "failed" => "blocked",
                other => other,
            };
            // The durable report still stands if this fails; never fabricate user completion.
            if let Ok(t) = hc_json(&["get", &text(&task, "terminal")]) {
                let label: Value = serde_json::from_str(&label_of(&t, "herdr.attention")).unwrap_or(Value::Null);
                let owner = text(&task, "owner");
                if label["role"] != "worker" || label["owner"] != owner.as_str() {
                    quiet(&["herdr-attention", "start", "--role", "worker", "--owner", &owner, "--title", &text(&task, "branch")]);
                }
                quiet(&["herdr-attention", phase, "--title", &format!("{}: {state}", text(&task, "id"))]);
            }
        }
        Ok(json!({"task": task["id"], "state": task["state"], "report": task["report"], "size": size, "delivery": self.deliver(&digest, false)?}))
    }
    pub fn deliver_pending(&self, retry_uncertain: bool) -> Res<Value> {
        let keys: Vec<String> = self.read()?["outbox"].as_object().into_iter().flatten().filter(|(_, i)| i["delivery"] != "delivered").map(|(k, _)| k.clone()).collect();
        let mut result = Map::new();
        for k in keys {
            result.insert(k.clone(), json!(self.deliver(&k, retry_uncertain)?));
        }
        Ok(Value::Object(result))
    }

    /// Every terminal Core knows. `ls` can omit foreground/argv, so live ones are fetched one by one.
    fn snapshot(&self) -> Res<Vec<Value>> {
        let result = hc_json(&["ls", "--all", "--json"])?;
        let mut terminals: Vec<Value> = result.as_array().or_else(|| result["terminals"].as_array()).cloned().ok_or_else(|| fail("hc returned invalid JSON"))?;
        for t in terminals.iter_mut() {
            if is_live(t)
                && let Ok(full) = hc_json(&["get", &text(t, "address")]) {
                    *t = full; // on failure it stays an unknown live program: a conservative no-restart case
                }
        }
        Ok(terminals)
    }
    fn matches<'t>(&self, terminals: &'t [Value], task: &Value) -> Vec<&'t Value> {
        terminals
            .iter()
            .filter(|t| is_live(t) && ((truthy(&t["address"]) && t["address"] == task["terminal"]) || (label_of(t, "lexa.task") == text(task, "id") && label_of(t, "lexa.project") == self.ctx.proj)))
            .collect()
    }
    pub fn recover(&self, apply: bool) -> Res<Value> {
        let _launch = if apply { Some(self.lock("launch")?) } else { None };
        // Query first; a disconnected core must not turn every task into "lost".
        let terminals = self.snapshot()?;
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let ids: Vec<String> = tasks(&data).filter(|t| is(t, ACTIVE)).map(|t| text(t, "id")).collect();
        let mut result = vec![];
        for id in ids {
            let snapshot = data["tasks"][id.as_str()].clone();
            let agents: Vec<&Value> = self.matches(&terminals, &snapshot).into_iter().filter(|t| !is_shell(t)).collect();
            let task = &mut data["tasks"][id.as_str()];
            let action = if agents.len() > 1 {
                "ambiguous — inspect; do not restart"
            } else if let Some(terminal) = agents.first() {
                let ok = verified(terminal);
                if apply && ok && ["lost", "starting"].contains(&st(task)) {
                    task["terminal"] = terminal["address"].clone();
                    task["state"] = json!("working");
                    Self::event(task, "reattached", json!({}));
                }
                if ok { "live — leave running" } else { "live program unknown — inspect; do not restart" }
            } else {
                if apply {
                    task["state"] = json!("lost");
                    Self::event(task, "lost", json!({}));
                }
                "lost — explicit resume required; keep existing checkout"
            };
            result.push(json!({"id": id, "branch": snapshot["branch"], "action": action, "worktree": snapshot["worktree"]}));
        }
        if apply {
            self.save(&data)?;
        }
        Ok(json!(result))
    }

    /// Start the worker of a claimed task. Setup can be slow, so no registry lock is held here.
    fn launch(&self, task: &Value, claim: &str, locked: bool) -> Res<Value> {
        let id = text(task, "id");
        let resume = task["resume"] == true;
        let launch = Launch { id: id.clone(), claim: claim.to_string(), resume, worktree: if resume { text(task, "worktree") } else { String::new() },
            port: if resume { text(task, "port") } else { String::new() }, base: text(task, "base"), owner: text(task, "owner"), locked };
        match cmds::mkworker(self.ctx, &text(task, "branch"), &text(task, "worker"), p(&text(task, "brief")), Some(launch)) {
            Ok(line) => Ok(json!({"id": id, "launch": line})),
            Err(e) => {
                let _guard = self.lock("registry")?;
                let mut data = self.read()?;
                let current = &mut data["tasks"][id.as_str()];
                if st(current) == "starting" {
                    current["state"] = json!(if truthy(&current["launch_attempted"]) { "lost" } else { "failed" });
                    Self::event(current, "launch_error", json!({}));
                    self.save(&data)?;
                }
                Err(fail(if e.msg.is_empty() { "worker launch failed; inspect task recovery before retrying".to_string() } else { e.msg }))
            }
        }
    }
    /// Queue `selected` (if given), then dispatch every eligible queued task of the calling coordinator.
    pub fn schedule(&self, selected: Option<&str>) -> Res<Value> {
        let actor = caller()?;
        let mut results = vec![];
        let mut chosen = None;
        let _dispatch = self.lock("dispatch")?;
        if let Some(key) = selected {
            let _guard = self.lock("registry")?;
            let mut data = self.read()?;
            let id = self.find(&data, key)?;
            chosen = Some(id.clone());
            self.actor(&data["tasks"][id.as_str()], false)?;
            let task = &mut data["tasks"][id.as_str()];
            if !["todo", "queued"].contains(&st(task)) {
                bail!("only todo/queued tasks may start");
            }
            task["state"] = json!("queued");
            Self::event(task, "queued", json!({}));
            self.save(&data)?;
        }
        // Stable order; one dispatcher; no retry of ambiguous starts.
        let ids: Vec<String> = self.read()?["tasks"].as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect();
        for id in ids {
            let (task, claim) = {
                let _guard = self.lock("registry")?;
                let mut data = self.read()?;
                let task = &data["tasks"][id.as_str()];
                if st(task) != "queued" || task["owner"] != actor.as_str() {
                    continue;
                }
                if let Some(reason) = self.reason(&data, &id)? {
                    results.push(json!({"id": id, "queued": reason}));
                    continue;
                }
                let claim = self.claim(&mut data, &id, false)?;
                self.save(&data)?;
                (data["tasks"][id.as_str()].clone(), claim)
            };
            results.push(self.launch(&task, &claim, false)?);
        }
        // `task start <ID>` answers for that task and for what this call launched; tasks that only
        // stay queued, as before the call, are `task schedule`'s to list.
        if let Some(id) = chosen {
            results.retain(|r| r["id"] == id.as_str() || r.get("queued").is_none());
        }
        Ok(json!(results))
    }
    /// An explicit new worker in a lost task's existing checkout. Never a duplicate of a live one.
    pub fn resume(&self, key: &str) -> Res<Value> {
        let _dispatch = self.lock("dispatch")?;
        let _launch = self.lock("launch")?;
        let terminals = self.snapshot()?;
        let (task, claim) = {
            let _guard = self.lock("registry")?;
            let mut data = self.read()?;
            let id = self.find(&data, key)?;
            let snapshot = data["tasks"][id.as_str()].clone();
            // Never respawn if a live agent/unknown program exists, even if the record says lost.
            if self.matches(&terminals, &snapshot).iter().any(|t| !is_shell(t)) {
                bail!("worker is live or ambiguous; no duplicate will be started");
            }
            if !["lost", "failed", "starting"].contains(&st(&snapshot)) {
                bail!("recover/apply first; only lost/failed launches may resume");
            }
            self.check_checkout(&snapshot)?;
            if !text(&snapshot, "port").parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n)) {
                bail!("recorded worker port is missing/invalid");
            }
            let owner = live_address(env("FB_PARENT").or_else(|| env("HC_TERMINAL_ID")))?;
            let task = &mut data["tasks"][id.as_str()];
            task["owner"] = json!(owner);
            // A relaunch gets a new terminal name, the old one may still be on screen. A task that was
            // never launched (an adopted orphan) starts under the name it was given.
            let attempts = task["attempts"].as_i64().unwrap_or(0);
            if attempts > 0 || truthy(&task["terminal"]) {
                let short: String = text(task, "worker").chars().take(22).collect();
                task["worker"] = json!(format!("{short}-r{}", attempts + 1));
            }
            task.as_object_mut().unwrap().remove("approved_sha");
            let claim = self.claim(&mut data, &id, true)?;
            self.save(&data)?;
            (data["tasks"][id.as_str()].clone(), claim)
        };
        self.launch(&task, &claim, true)
    }

    /// The Boss accepts a merged task: same approved SHA, still-approving report, real ancestry in its base.
    pub fn accept(&self, key: &str) -> Res<Value> {
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let id = self.find(&data, key)?;
        let task = data["tasks"][id.as_str()].clone();
        self.actor(&task, false)?;
        if st(&task) == "merged" {
            return Ok(json!({"id": id, "state": "merged"}));
        }
        if !["approved", "merging"].contains(&st(&task)) {
            bail!("task must pass its review gate before acceptance");
        }
        let wt = self.check_checkout(&task)?;
        let head = git(p(&wt), &["rev-parse", "HEAD"])?;
        if text(&task, "approved_sha") != head || !git(p(&wt), &["status", "--porcelain"])?.is_empty() {
            bail!("approved SHA changed or checkout is dirty");
        }
        let branch = text(&task, "branch");
        let review = std::fs::read_to_string(self.ctx.report_file(&branch)).map_err(|_| fail("no review report for this branch"))?;
        let last = review.lines().map(|l| l.trim().trim_matches(|c| "`* ".contains(c))).rfind(|l| !l.is_empty()).unwrap_or("").to_string();
        let re = Regex::new(&format!(r"^{}@([0-9a-fA-F]+): APPROVED(?:\s|$)", regex::escape(&branch))).unwrap();
        let approved = re.captures(&last).map(|c| commit(&self.ctx.repo, &c[1]));
        if approved.as_deref() != Some(head.as_str()) {
            bail!("current reviewer report no longer approves this SHA");
        }
        // Acceptance verifies actual Git ancestry, never the worker merely saying "done".
        let base = text(&task, "base");
        if !git_ok(&self.ctx.repo, &["merge-base", "--is-ancestor", &head, &base]) {
            bail!("{branch}@{} is not merged into {base}", &head[..head.len().min(9)]);
        }
        let task = &mut data["tasks"][id.as_str()];
        task["state"] = json!("merged");
        Self::event(task, "accepted", json!({"sha": head}));
        self.save(&data)?;
        Ok(json!({"id": id, "state": "merged"}))
    }
    /// Metadata only: never kills or deletes anything.
    pub fn cancel(&self, key: &str) -> Res<Value> {
        let _dispatch = self.lock("dispatch")?;
        let _launch = self.lock("launch")?;
        let terminals = self.snapshot()?;
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let id = self.find(&data, key)?;
        let task = data["tasks"][id.as_str()].clone();
        self.actor(&task, false)?;
        if is(&task, FINAL) || st(&task) == "merging" {
            bail!("final/merging tasks cannot be cancelled here");
        }
        let mut related: Vec<String> = Some(text(&task, "terminal")).filter(|t| !t.is_empty()).into_iter().collect();
        for _ in &terminals {
            for t in &terminals {
                let (address, parent) = (text(t, "address"), text(t, "parent"));
                if !parent.is_empty() && related.contains(&parent) && !related.contains(&address) {
                    related.push(address);
                }
            }
        }
        let busy = terminals.iter().any(|t| {
            is_live(t) && !is_shell(t) && (related.contains(&text(t, "address")) || (label_of(t, "lexa.task") == id && label_of(t, "lexa.project") == self.ctx.proj))
        });
        if busy {
            bail!("task or reviewer is still live; cancellation never kills or abandons it automatically");
        }
        let task = &mut data["tasks"][id.as_str()];
        task["state"] = json!("cancelled");
        Self::event(task, "cancelled", json!({}));
        self.save(&data)?;
        Ok(json!({"id": id, "state": "cancelled"}))
    }
    /// Replace the brief of a task that has not started yet (a finding to add, a clearer scope).
    pub fn change_brief(&self, key: &str, file: &Path) -> Res<Value> {
        let body = Self::text_file(file)?;
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let id = self.find(&data, key)?;
        let task = data["tasks"][id.as_str()].clone();
        self.actor(&task, false)?;
        if !["todo", "queued"].contains(&st(&task)) {
            bail!("{id} is {}: its worker already has the brief. Send the change with `lf send {} <text>` instead", st(&task), text(&task, "worker"));
        }
        atomic_write(p(&text(&task, "brief")), body.as_bytes())?;
        Self::event(&mut data["tasks"][id.as_str()], "brief_changed", json!({}));
        self.save(&data)?;
        Ok(json!({"id": id, "brief": task["brief"]}))
    }
    pub fn change_scope(&self, key: &str, owned: &[String]) -> Res<Value> {
        let mut owned = scopes(owned)?;
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let id = self.find(&data, key)?;
        let task = data["tasks"][id.as_str()].clone();
        self.actor(&task, false)?;
        if is(&task, FINAL) || st(&task) == "merging" {
            bail!("cannot change scope of a final/merging task");
        }
        if self.ctx.repo.join("openspec").is_dir() && task["into"].is_null() {
            owned.push(format!("openspec/changes/{}", text(&task, "branch")));
            owned = scopes(&owned)?;
        }
        if is(&task, ACTIVE) && tasks(&data).any(|t| t["id"] != id.as_str() && is(t, ACTIVE) && overlap(&owned, &strings(&t["owns"]))) {
            bail!("new ownership overlaps another active task; serialize or finish that task first");
        }
        let task = &mut data["tasks"][id.as_str()];
        task["owns"] = json!(owned);
        Self::event(task, "scope_changed", json!({}));
        self.save(&data)?;
        Ok(data["tasks"][id.as_str()].clone())
    }
    /// Register a worker started before durable tasks, without touching it.
    pub fn adopt(&self, branch: &str, owned: &[String], brief: Option<&str>) -> Res<Value> {
        let runtime = self.runtime()?;
        let Some(entry) = runtime.get(branch).filter(|e| truthy(&e["term"])) else {
            bail!("no legacy worker record for that branch. If its worker is gone and the branch has a worktree, register it as an orphan: lf task adopt {branch} --worktree <path> --owns <path>... --brief <file>")
        };
        let terminal = hc_json(&["get", &text(entry, "term")])?;
        if !is_live(&terminal) || is_shell(&terminal) || !verified(&terminal) {
            bail!("legacy worker is not a verified live agent");
        }
        let address = text(&terminal, "address");
        let mut owner = Some(text(&terminal, "parent")).filter(|s| !s.is_empty()).unwrap_or_else(|| text(entry, "parent"));
        if owner.is_empty() {
            bail!("legacy worker has no recorded owner; do not guess from focus");
        }
        if address.contains('/') && !owner.contains('/') {
            owner = format!("{}/{owner}", address.split('/').next().unwrap_or(""));
        }
        let source = brief.map(String::from).unwrap_or_else(|| text(entry, "task"));
        if source.is_empty() {
            bail!("provide the original --brief");
        }
        let name = Some(text(entry, "worker")).filter(|s| !s.is_empty()).unwrap_or_else(|| text(&terminal, "name"));
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let id = self.add(&mut data, branch, &name, p(&source), owned, &owner, &[], None)?;
        let task = &mut data["tasks"][id.as_str()];
        task["state"] = json!("working");
        task["terminal"] = json!(address);
        task["worktree"] = entry["wt"].clone();
        task["port"] = entry["port"].clone();
        let snapshot = task.clone();
        self.check_checkout(&snapshot)?;
        Self::event(&mut data["tasks"][id.as_str()], "adopted_metadata_only", json!({}));
        self.save(&data)?;
        Ok(data["tasks"][id.as_str()].clone())
    }

    /// Registers a branch whose worktree exists and whose worker is gone (work begun before the tool
    /// was installed, or a worker whose records were lost). Metadata only: the task is recorded as
    /// `lost` and nothing is launched; `task resume` then starts a worker in that checkout.
    #[allow(clippy::too_many_arguments)]
    pub fn adopt_orphan(&self, branch: &str, worktree: &str, owned: &[String], brief: Option<&str>, port: Option<&str>, name: Option<&str>, into: Option<&str>) -> Res<Value> {
        let Some(brief) = brief else { bail!("--brief is required with --worktree: write what the branch is for, the resumed worker starts from it") };
        if owned.is_empty() {
            bail!("--owns is required");
        }
        if !branch_exists(&self.ctx.repo, branch) {
            bail!("no branch {branch}");
        }
        // The checkout: a worktree of this repository, not the main checkout, holding this branch.
        let real = |dir: &Path| std::fs::canonicalize(dir).ok();
        let common = |dir: &Path| git(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).ok().and_then(|c| real(p(&c)));
        let Some(wt) = real(p(worktree)).filter(|w| w.is_dir()) else { bail!("--worktree {worktree}: no such directory") };
        if common(&wt).is_none() || common(&wt) != common(&self.ctx.repo) {
            bail!("{} is not a worktree of this repository ({}): `git worktree list` shows them", wt.display(), self.ctx.repo.display());
        }
        if real(&self.ctx.repo) == Some(wt.clone()) {
            bail!("{} is the main checkout: a worker never works there. Give the branch its own worktree first: git worktree add <path> {branch}", wt.display());
        }
        let holds = git(&wt, &["branch", "--show-current"]).unwrap_or_default();
        if git(&wt, &["rev-parse", "--show-toplevel"]).ok().and_then(|t| real(p(&t))) != Some(wt.clone()) || holds != branch {
            bail!("{} holds {}, not {branch}", wt.display(), if holds.is_empty() { "no branch (detached or not a checkout's top folder)".to_string() } else { format!("the branch {holds}") });
        }
        let owner = live_address(env("FB_PARENT").or_else(|| env("HC_TERMINAL_ID")))?;
        // Never over a running agent: one recorded for the branch, labelled with it, or working in the checkout.
        // The Boss that runs this command is not that agent, wherever its own terminal was opened.
        let runtime = self.runtime()?;
        let recorded = runtime.get(branch).map(|e| text(e, "term")).unwrap_or_default();
        let busy: Vec<String> = self
            .snapshot()?
            .iter()
            .filter(|t| is_live(t) && !is_shell(t))
            .filter(|t| {
                let cwd = text(t, "cwd");
                (!recorded.is_empty() && (t["address"] == recorded.as_str() || t["name"] == recorded.as_str()))
                    || (label_of(t, "lexa.branch") == branch && label_of(t, "lexa.project") == self.ctx.proj)
                    || (t["address"] != owner.as_str() && !cwd.is_empty() && real(p(&cwd)).is_some_and(|c| c.starts_with(&wt)))
            })
            .map(|t| Some(text(t, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| text(t, "address")))
            .collect();
        if !busy.is_empty() {
            bail!("{branch} is not an orphan: a live agent works on it ({}). A running worker from before the registry is adopted without --worktree: lf task adopt {branch} --owns <path>...", busy.join(", "));
        }
        let name = name.map(String::from).unwrap_or_else(|| {
            let clean: String = branch.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).take(30).collect();
            format!("w-{clean}")
        });
        let _guard = self.lock("registry")?;
        let mut data = self.read()?;
        let port = match port {
            Some(given) => {
                if !given.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n)) {
                    bail!("--port must be a port number, 1-65535");
                }
                let held = tasks(&data).any(|t| is(t, ACTIVE) && t["port"] == given) || runtime.iter().any(|(b, e)| b != branch && e["port"] == given);
                if held {
                    bail!("port {given} is held by another worker; leave --port out to get a free one from WORKER_PORTS");
                }
                given.to_string()
            }
            None => cmds::free_port(self.ctx, self)?,
        };
        let id = self.add(&mut data, branch, &name, p(brief), owned, &owner, &[], into)?;
        let (base, owns) = (text(&data["tasks"][id.as_str()], "base"), strings(&data["tasks"][id.as_str()]["owns"]));
        // What the branch already changed must be inside the declared ownership, as for any task.
        let wts = show(&wt);
        let changed = must(&["git", "-C", &wts, "diff", "--name-only", "-z", &format!("{base}...HEAD")])?;
        let outside: Vec<&str> = changed.split('\0').filter(|f| !f.is_empty() && !overlap(&owns, &[f.to_string()])).collect();
        if !outside.is_empty() {
            bail!("{branch} already changed files outside --owns (against {base}): {}. Add them to --owns, or `.` for the whole repository", outside.join(", "));
        }
        let held: Vec<String> = tasks(&data).filter(|t| t["id"] != id.as_str() && is(t, ACTIVE) && overlap(&owns, &strings(&t["owns"]))).map(|t| format!("{} {}", text(t, "id"), text(t, "branch"))).collect();
        if !held.is_empty() {
            bail!("these paths are owned by unfinished tasks: {}. Finish or cancel them first, or narrow --owns", held.join(", "));
        }
        let task = &mut data["tasks"][id.as_str()];
        task["state"] = json!("lost");
        task["worktree"] = json!(wts);
        task["port"] = json!(port);
        Self::event(task, "adopted_orphan", json!({"worktree": wts}));
        self.save(&data)?;
        // A stale runtime record of the branch now belongs to this task, so it does not hold new launches back.
        if runtime.contains_key(branch) {
            state::set(&self.ctx.state_file, branch, &[("task_id", &id)])?;
        }
        eprintln!("{id}: {branch} is registered as lost, nothing was started. Start a worker in {wts} with: lf task resume {id} (its terminal will be {name}). Change the owned paths later with: lf task scope {id} --owns <path>...");
        Ok(data["tasks"][id.as_str()].clone())
    }

    /// Ports held by unfinished tasks (the runtime cache can be lost; the registry is not).
    pub fn ports(&self) -> Res<Vec<String>> {
        Ok(tasks(&self.read()?).filter(|t| is(t, ACTIVE)).map(|t| text(t, "port")).filter(|p| !p.is_empty()).collect())
    }
    /// Cleanup of a registered branch needs the Boss's acceptance first.
    pub fn require_accepted(&self, branch: &str) -> Res<()> {
        let data = self.read()?;
        let Ok(id) = self.find(&data, branch) else { return Ok(()) };
        if st(&data["tasks"][id.as_str()]) != "merged" {
            bail!("accept the reviewed/merged task before cleanup: lf task accept {id}");
        }
        Ok(())
    }
    pub fn feature_list(&self) -> Res<Value> {
        let data = self.read()?;
        let mut result = vec![];
        for (name, f) in self.features()? {
            let open = f["phase"] == "open";
            let merge = match self.feature_check(&data, &name) {
                Ok(line) => format!("READY — {line}"),
                Err(e) => format!("NOT READY — {}", e.msg),
            };
            let slices: Vec<Value> = self.slices(&data, &name).iter().map(|t| pick(t, &["id", "branch", "state", "depends_on", "size"])).collect();
            result.push(json!({"feature": name, "phase": f["phase"], "base": f["base"], "worktree": if f["wt"].as_str().is_some_and(|w| Path::new(w).is_dir()) { f["wt"].clone() } else { Value::Null }, "merge": if open { json!(merge) } else { Value::Null }, "slices": slices}));
        }
        Ok(json!(result))
    }
}

impl Reg<'_> {
    /// The registry for `lf status`: a line per open task and per open feature, counts for the rest.
    /// The JSON stays in `task list` and `feature list`.
    pub fn overview(&self) -> Res<Vec<String>> {
        let data = self.read()?;
        let (mut open, mut done): (Vec<String>, std::collections::BTreeMap<String, usize>) = (vec![], Default::default());
        for t in tasks(&data) {
            let state = st(t);
            if FINAL.contains(&state) {
                *done.entry(state.to_string()).or_default() += 1;
                continue;
            }
            let mut line = format!("  {}  {}  {}  into {}", text(t, "id"), text(t, "branch"), state, text(t, "base"));
            if truthy(&t["terminal"]) {
                line += &format!("  worker {} ({})", text(t, "worker"), text(t, "terminal"));
            }
            if let Some(n) = t["size"]["lines"].as_i64() {
                line += &format!("  {n} lines{}", if t["size"]["over"] == true { " OVER the limit" } else { "" });
            }
            let after: Vec<&str> = t["depends_on"].as_array().into_iter().flatten().filter_map(|d| d.as_str()).filter(|d| !FINAL.contains(&st(&data["tasks"][*d]))).collect();
            if !after.is_empty() {
                line += &format!("  after {}", after.join(", "));
            }
            open.push(line);
        }
        let counts = |open: usize, done: &std::collections::BTreeMap<String, usize>| {
            let mut parts = vec![format!("{open} open")];
            parts.extend(done.iter().map(|(k, n)| format!("{n} {k}")));
            parts.join(", ")
        };
        let mut lines = vec![format!("\n== Tasks: {} (JSON: lf task list; one task: lf task show <ID>)", counts(open.len(), &done))];
        lines.extend(open);
        let (mut open, mut done): (Vec<String>, std::collections::BTreeMap<String, usize>) = (vec![], Default::default());
        for f in self.feature_list()?.as_array().into_iter().flatten() {
            if f["phase"] != "open" {
                *done.entry(text(f, "phase")).or_default() += 1;
                continue;
            }
            let slices = f["slices"].as_array().map(|s| s.as_slice()).unwrap_or(&[]);
            let merged = slices.iter().filter(|s| s["state"] == "merged").count();
            open.push(format!("  {}  into {}  {merged}/{} slices merged  {}", text(f, "feature"), text(f, "base"), slices.len(), text(f, "merge")));
        }
        lines.push(format!("\n== Features: {} (JSON: lf feature list)", counts(open.len(), &done)));
        lines.extend(open);
        Ok(lines)
    }
}

/// A task as `list` and `show` print it: a finished task's worktree is gone after cleanup, and a path
/// to a folder that does not exist only misleads. The registry keeps what it recorded.
fn shown(mut t: Value) -> Value {
    if FINAL.contains(&st(&t)) && t["worktree"].as_str().is_some_and(|w| !Path::new(w).is_dir()) {
        t["worktree"] = Value::Null;
    }
    t
}

fn pick(t: &Value, keys: &[&str]) -> Value {
    let mut m = Map::new();
    for k in keys {
        m.insert(k.to_string(), t[*k].clone());
    }
    Value::Object(m)
}
fn on_path(name: &str) -> bool {
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| !d.is_empty() && Path::new(d).join(name).is_file())
}

// ---- command line ----

struct Args {
    positional: Vec<String>,
    options: Vec<(String, String)>,
    flags: Vec<String>,
}
impl Args {
    fn parse(args: &[String], valued: &[&str], flags: &[&str]) -> Res<Args> {
        let mut a = Args { positional: vec![], options: vec![], flags: vec![] };
        let mut it = args.iter();
        while let Some(x) = it.next() {
            if valued.contains(&x.as_str()) {
                let Some(v) = it.next() else { bail!("{x} needs a value") };
                a.options.push((x.clone(), v.clone()));
            } else if flags.contains(&x.as_str()) {
                a.flags.push(x.clone());
            } else if x.starts_with("--") {
                bail!("unknown option {x}");
            } else {
                a.positional.push(x.clone());
            }
        }
        Ok(a)
    }
    fn all(&self, key: &str) -> Vec<String> {
        self.options.iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect()
    }
    fn one(&self, key: &str) -> Option<String> {
        self.all(key).pop()
    }
    fn need(&self, key: &str) -> Res<String> {
        self.one(key).ok_or_else(|| fail(format!("{key} is required")))
    }
    fn pos(&self, i: usize, what: &str) -> Res<&str> {
        self.positional.get(i).map(|s| s.as_str()).ok_or_else(|| fail(format!("missing <{what}>")))
    }
}

const USAGE: &str = "usage: lf task add --branch B --name N --brief FILE --owns PATH... [--into FEATURE] [--depends-on ID...] [--owner T]
       lf task list | features | schedule | recover [--apply] | deliver [--retry-uncertain]
       lf task show|start|resume|accept|cancel <ID>
       lf task report <ID> --state <state> --file <report.md>
       lf task scope <ID> --owns PATH... | brief <ID> --file FILE
       lf task adopt <branch> --owns PATH... [--brief FILE]
       lf task adopt <branch> --worktree PATH --owns PATH... --brief FILE [--port N] [--name N] [--into FEATURE]";

pub fn main(ctx: &Ctx, argv: &[String]) -> Res<i32> {
    let Some(cmd) = argv.first() else { bail!("{USAGE}") };
    let a = Args::parse(&argv[1..], &["--branch", "--name", "--brief", "--owns", "--owner", "--depends-on", "--into", "--state", "--file", "--worktree", "--port"], &["--apply", "--retry-uncertain", "--quiet"])?;
    let quiet = a.flags.iter().any(|f| f == "--quiet");
    if quiet && cmd != "add" {
        bail!("--quiet is for `lf task add` only: it prints the new task's ID instead of the task");
    }
    let r = Reg::new(ctx)?;
    let result = match cmd.as_str() {
        "add" => {
            let owns = a.all("--owns");
            if owns.is_empty() {
                bail!("--owns is required");
            }
            let owner = live_address(a.one("--owner").or_else(|| env("FB_PARENT")).or_else(|| env("HC_TERMINAL_ID")))?;
            let _guard = r.lock("registry")?;
            let mut data = r.read()?;
            let id = r.add(&mut data, &a.need("--branch")?, &a.need("--name")?, p(&a.need("--brief")?), &owns, &owner, &a.all("--depends-on"), a.one("--into").as_deref())?;
            r.save(&data)?;
            data["tasks"][id.as_str()].clone()
        }
        "list" => json!(tasks(&r.read()?).map(|t| shown(pick(t, &["id", "branch", "base", "state", "owner", "terminal", "depends_on", "owns", "worktree", "report", "size"]))).collect::<Vec<_>>()),
        "features" => r.feature_list()?,
        "show" => {
            let data = r.read()?;
            shown(data["tasks"][r.find(&data, a.pos(0, "ID")?)?.as_str()].clone())
        }
        "start" => r.schedule(Some(a.pos(0, "ID")?))?,
        "schedule" => r.schedule(None)?,
        "report" => {
            let state = a.need("--state")?;
            if !REPORTS.contains(&state.as_str()) {
                bail!("--state must be one of: {}", REPORTS.join(", "));
            }
            r.report(a.pos(0, "ID")?, &state, p(&a.need("--file")?))?
        }
        "recover" => r.recover(a.flags.iter().any(|f| f == "--apply"))?,
        "resume" => r.resume(a.pos(0, "ID")?)?,
        "accept" => {
            let mut result = r.accept(a.pos(0, "ID")?)?;
            result["queue"] = r.schedule(None)?;
            result
        }
        "scope" => r.change_scope(a.pos(0, "ID")?, &a.all("--owns"))?,
        "brief" => r.change_brief(a.pos(0, "ID")?, p(&a.need("--file")?))?,
        "adopt" => match a.one("--worktree") {
            Some(wt) => r.adopt_orphan(a.pos(0, "branch")?, &wt, &a.all("--owns"), a.one("--brief").as_deref(), a.one("--port").as_deref(), a.one("--name").as_deref(), a.one("--into").as_deref())?,
            None => r.adopt(a.pos(0, "branch")?, &a.all("--owns"), a.one("--brief").as_deref())?,
        },
        "deliver" => r.deliver_pending(a.flags.iter().any(|f| f == "--retry-uncertain"))?,
        "cancel" => r.cancel(a.pos(0, "ID")?)?,
        _ => bail!("{USAGE}"),
    };
    if quiet {
        // For scripts: the ID alone, ready for --depends-on and `task start`.
        println!("{}", text(&result, "id"));
        return Ok(0);
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn scopes_are_literal_repository_paths() {
        assert_eq!(scopes(&v(&["src/api/", "./src//api", "."])).unwrap(), v(&["src/api", "."]));
        for bad in ["../outside", "/tmp/outside", "src/*", "a\\b", "src/../x"] {
            assert!(scopes(&v(&[bad])).is_err(), "{bad}");
        }
        assert!(scopes(&[]).is_err());
    }

    #[test]
    fn overlap_is_by_path_component() {
        assert!(overlap(&v(&["src/api"]), &v(&["src/api/users.ts"])));
        assert!(overlap(&v(&["."]), &v(&["anything"])));
        assert!(!overlap(&v(&["src/api"]), &v(&["src/apix"])));
        assert!(!overlap(&v(&["a.txt"]), &v(&["b.txt"])));
    }

    #[test]
    fn a_kept_shell_is_not_an_agent() {
        assert!(is_shell(&json!({"argv": ["/bin/bash"], "status": null})));
        assert!(is_shell(&json!({"pid": 7, "foreground": {"pid": 7, "argv": ["/bin/zsh"]}, "status": {"app": "claude-code"}})));
        assert!(!is_shell(&json!({"argv": ["/usr/bin/vim"]})));
        assert!(!is_shell(&json!({"argv": ["/bin/bash"], "status": {"app": "claude-code"}})));
    }
}
