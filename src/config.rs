//! Project discovery and config. Everything of a project lives in its repository, in `.lexa-flow/`:
//!   config.env, notes.md, lessons.md, hints/   shared, committed with the project
//!   local/                                     this machine's working state and its own config.env; ignored by git
//! The config is bash and is executed, so it runs only once the user approved its text (`lf trust`).
use crate::bail;
use crate::util::*;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Ctx {
    pub exe: String,
    pub repo: PathBuf,
    pub proj: String,
    /// `.lexa-flow/` in the main checkout: the project's own lexa-flow files.
    pub home_dir: PathBuf,
    pub conf: Option<PathBuf>,
    /// This machine's overrides, read after `conf`: `.lexa-flow/local/config.env`.
    pub local_conf: Option<PathBuf>,
    pub notes_file: PathBuf,
    pub base: String,
    pub prefix: String,
    pub wt_root: PathBuf,
    pub state: PathBuf,
    pub state_file: PathBuf,
    pub reviews: PathBuf,
    pub task_home: PathBuf,
    pub features_file: PathBuf,
    pub max_review_rounds: i64,
    pub reviewer_keep_rounds: i64,
    pub max_parallel: i64,
    pub max_slice_lines: i64,
    /// How deep the Boss cuts features: off, coarse, normal or fine.
    pub slice_depth: String,
    /// PROJECT_KIND: which hint sets the project's agents get (web, cli, …); empty: none.
    pub kinds: Vec<String>,
    /// The user's own hints for every project: ~/.config/lexa-flow/hints/<kind>.md.
    pub hints_home: PathBuf,
    /// This project's edited hints: .lexa-flow/hints/<kind>.md.
    pub project_hints: PathBuf,
    /// A hint file larger than this many KB is reported (0: never).
    pub max_hint_kb: i64,
    /// What earlier tasks taught, one `- ` line each; workers and reviewers get them.
    pub lessons_file: PathBuf,
    /// A lessons file larger than this many KB is reported (0: never).
    pub max_lessons_kb: i64,
    pub merge_tab: String,
    pub dev_tab: String,
    pub dev_name: String,
    pub dev_port: String,
    pub dev_cmd: Vec<String>,
    pub worker_ports: String,
    pub worker_cmd: Vec<String>,
    pub merger_cmd: Vec<String>,
    pub reviewer_cmd: Vec<String>,
    pub reviewer_model: String,
    /// Which agent program each command starts: claude, codex or other.
    pub worker_harness: String,
    pub merger_harness: String,
    pub reviewer_harness: String,
    pub copy: Vec<String>,
    pub wt_setup: String,
    pub merger_reset: String,
    /// The Boss terminal this command runs in, if any. Never guessed from focus.
    pub boss: Option<String>,
}

// Sources the config (it is bash: arrays in parentheses) and prints what it set, NUL-separated.
// Variables already in the environment show through, exactly as when the scripts sourced it.
const DUMP: &str = r#"
# A config with a syntax error must stop the tool: sourcing it would apply only the lines before the error.
if [ -n "$1" ]; then bash -n "$1" || exit 3; . "$1"; fi
# This machine's overrides come second, so they win.
if [ -n "$2" ]; then bash -n "$2" || exit 4; . "$2"; fi
for v in BASE PREFIX WT_ROOT REVIEWS MAX_REVIEW_ROUNDS REVIEWER_KEEP_ROUNDS MERGE_TAB DEV_TAB DEV_NAME DEV_PORT WORKER_PORTS REVIEWER_MODEL WT_SETUP MERGER_RESET NOTES_FILE MAX_PARALLEL_WORKERS MAX_SLICE_LINES SLICE_DEPTH MAX_HINT_KB LESSONS_FILE MAX_LESSONS_KB WORKER_HARNESS MERGER_HARNESS REVIEWER_HARNESS FB_TASK_HOME; do
  eval "[ \"\${$v+x}\" ]" && eval "printf 'S\\0%s\\0%s\\0' \"$v\" \"\${$v}\""
done
for v in WORKER_CMD MERGER_CMD REVIEWER_CMD DEV_CMD COPY PROJECT_KIND; do
  eval "n=\${#$v[@]}"; printf 'A\0%s\0%s\0' "$v" "$n"
  [ "$n" -gt 0 ] && eval "printf '%s\\0' \"\${$v[@]}\""
done
exit 0
"#;

/// The project's main checkout (also when called from a worker's worktree) and the project's name.
pub fn locate() -> Res<(PathBuf, String)> {
    let repo = match env("FB_REPO") {
        Some(r) => r,
        None => run(&["git", "worktree", "list", "--porcelain"])
            .ok()
            .and_then(|o| o.out.lines().next().and_then(|l| l.strip_prefix("worktree ")).map(String::from))
            .unwrap_or_default(),
    };
    if repo.is_empty() {
        bail!("run it from the project's git repository (or set FB_REPO)");
    }
    let repo = PathBuf::from(repo);
    // FB_PROJ separates two repositories that have the same folder name.
    let proj = env("FB_PROJ").unwrap_or_else(|| repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    Ok((repo, proj))
}

pub fn load() -> Res<Ctx> {
    let (repo, proj) = locate()?;
    // The project's files are read from the main checkout only, never from a worker's worktree: a
    // branch must not be able to change the rules of the team that works on it.
    let home_dir = repo.join(".lexa-flow");
    let state = home_dir.join("local");
    // The config is bash and gets executed, and a clone or a merge can change it: it runs only
    // when the user approved exactly this text.
    crate::trust::check(&repo)?;
    let [conf, local_conf] = crate::trust::files(&repo).map(|(_, f)| f.is_file().then_some(f));
    let arg = |c: &Option<PathBuf>| c.as_ref().map(|c| show(c)).unwrap_or_default();
    let o = run(&["bash", "-c", DUMP, "lexa-flow-config", &arg(&conf), &arg(&local_conf)])?;
    if !o.ok() {
        // Bash quotes the offending line in its message, and a config line may hold a secret: only the line number is shown.
        let file = arg(if o.code == 4 { &local_conf } else { &conf });
        let line = regex::Regex::new(r"line (\d+):").unwrap().captures(&o.err).map(|c| format!(" at line {}", &c[1])).unwrap_or_default();
        bail!("cannot read the project config {file}: bash syntax error{line}. Nothing was run with it; fix the file, check it with `bash -n {file}`, then `lf trust`");
    }
    let mut scalars: HashMap<String, String> = HashMap::new();
    let mut arrays: HashMap<String, Vec<String>> = HashMap::new();
    let mut it = o.out.split('\0');
    while let Some(kind) = it.next() {
        match kind {
            "S" => {
                let k = it.next().unwrap_or("").to_string();
                scalars.insert(k, it.next().unwrap_or("").to_string());
            }
            "A" => {
                let k = it.next().unwrap_or("").to_string();
                let n: usize = it.next().unwrap_or("0").parse().unwrap_or(0);
                arrays.insert(k, (0..n).map(|_| it.next().unwrap_or("").to_string()).collect());
            }
            _ => {}
        }
    }
    let set = |k: &str| scalars.get(k).cloned();
    let get = |k: &str, d: &str| scalars.get(k).filter(|v| !v.is_empty()).cloned().unwrap_or_else(|| d.to_string());
    let arr = |k: &str| arrays.get(k).cloned().unwrap_or_default();
    let num = |k: &str, d: i64| -> Res<i64> {
        get(k, &d.to_string()).parse::<i64>().map_err(|_| fail(format!("{k} must be a number")))
    };


    // SLICE_DEPTH sets how deep features are cut; its size limit applies unless MAX_SLICE_LINES is set.
    let slice_depth = get("SLICE_DEPTH", "normal");
    let Some((_, depth_lines, _)) = DEPTHS.iter().find(|(name, _, _)| *name == slice_depth) else {
        bail!("SLICE_DEPTH must be one of off, coarse, normal, fine (not {slice_depth})");
    };
    let reviews = PathBuf::from(get("REVIEWS", &show(&state.join("reviews"))));
    let task_home = PathBuf::from(get("FB_TASK_HOME", &show(&state.join("tasks"))));
    let prefix = set("PREFIX").unwrap_or_else(|| format!("{proj}-")); // an explicitly empty prefix is kept
    let mut worker_cmd = arr("WORKER_CMD");
    if worker_cmd.is_empty() {
        worker_cmd = ["claude", "--model", "claude-opus-5-5", "--effort", "medium", "--permission-mode", "auto"].map(String::from).to_vec();
    }
    let mut merger_cmd = arr("MERGER_CMD");
    if merger_cmd.is_empty() {
        merger_cmd = worker_cmd.clone();
    }
    // Reviewer: Codex by default; `review` adds the model (REVIEWER_MODEL)
    let mut reviewer_cmd = arr("REVIEWER_CMD");
    if reviewer_cmd.is_empty() {
        reviewer_cmd = ["codex", "--no-daemon", "-s", "workspace-write", "-a", "never"].map(String::from).to_vec();
    }
    let harness_of = |key: &str, cmd: &[String]| -> Res<String> {
        match set(key) {
            None => Ok(harness(cmd).to_string()),
            Some(h) if ["claude", "codex", "other"].contains(&h.as_str()) => Ok(h),
            Some(h) => Err(fail(format!("{key} must be claude, codex or other (not {h})"))),
        }
    };
    let (worker_harness, merger_harness) = (harness_of("WORKER_HARNESS", &worker_cmd)?, harness_of("MERGER_HARNESS", &merger_cmd)?);
    // REVIEWER_MODEL=none is the older way to say "not Codex, add nothing".
    let reviewer_harness = if get("REVIEWER_MODEL", "") == "none" && set("REVIEWER_HARNESS").is_none() { "other".to_string() } else { harness_of("REVIEWER_HARNESS", &reviewer_cmd)? };
    let reset_default = match merger_harness.as_str() {
        "claude" => "/clear",
        "codex" => "/new",
        _ => "",
    };
    let mut copy = arr("COPY");
    if copy.is_empty() {
        copy = ["node_modules", ".env", ".env.local"].map(String::from).to_vec();
    }
    // PROJECT_KIND=(web backend) or PROJECT_KIND="web backend"
    let kinds: Vec<String> = arr("PROJECT_KIND").iter().flat_map(|k| k.split_whitespace().map(String::from).collect::<Vec<_>>()).collect();
    let ctx = Ctx {
        kinds,
        hints_home: home().join(".config/lexa-flow/hints"),
        project_hints: home_dir.join("hints"),
        max_hint_kb: num("MAX_HINT_KB", 4)?,
        lessons_file: PathBuf::from(get("LESSONS_FILE", &show(&home_dir.join("lessons.md")))),
        max_lessons_kb: num("MAX_LESSONS_KB", 4)?,
        exe: std::env::current_exe().map(|p| show(&p)).unwrap_or_else(|_| "lf".into()),
        notes_file: PathBuf::from(get("NOTES_FILE", &show(&home_dir.join("notes.md")))),
        base: get("BASE", "main"),
        dev_name: get("DEV_NAME", &format!("{prefix}dev")),
        wt_root: PathBuf::from(get("WT_ROOT", &show(&home().join(".herdr/worktrees").join(&proj)))),
        state_file: state.join("state.json"),
        features_file: task_home.join("features.json"),
        max_review_rounds: num("MAX_REVIEW_ROUNDS", 3)?,
        // Rounds of one branch the same reviewer serves in a row. 1, the default: a new reviewer every round.
        reviewer_keep_rounds: num("REVIEWER_KEEP_ROUNDS", 1)?,
        max_parallel: num("MAX_PARALLEL_WORKERS", 3)?,
        // Changed lines per branch before the Boss is warned to split it (0: no warning)
        max_slice_lines: num("MAX_SLICE_LINES", *depth_lines)?,
        slice_depth,
        merge_tab: get("MERGE_TAB", "merge"),
        dev_tab: get("DEV_TAB", "dev"),
        dev_port: get("DEV_PORT", ""),
        dev_cmd: arr("DEV_CMD"),
        worker_ports: get("WORKER_PORTS", "3100-3199"),
        reviewer_model: get("REVIEWER_MODEL", "latest-sol"),
        wt_setup: get("WT_SETUP", ""),
        // Slash command that gives the merger a fresh context before each merge (empty: keep the context)
        merger_reset: set("MERGER_RESET").unwrap_or_else(|| reset_default.into()),
        worker_harness,
        merger_harness,
        reviewer_harness,
        boss: env("HC_TERMINAL_ID"),
        repo, proj, home_dir, conf, local_conf, prefix, state, reviews, task_home, worker_cmd, merger_cmd, reviewer_cmd, copy,
    };
    if ctx.max_parallel < 1 {
        bail!("MAX_PARALLEL_WORKERS must be positive");
    }
    std::fs::create_dir_all(&ctx.state)?;
    // local/ ignores itself, so the working state can never be committed by accident.
    let ignore = ctx.state.join(".gitignore");
    if !ignore.is_file() {
        std::fs::write(&ignore, "# lexa-flow's working state on this machine: tasks, reviews, reports, this machine's config.env.\n# Nothing here is committed.\n*\n")?;
    }
    std::fs::create_dir_all(&ctx.reviews)?;
    crate::state::init(&ctx.state_file).map_err(|_| fail("cannot initialize runtime state safely"))?;
    crate::hints::validate(&ctx)?;
    Ok(ctx)
}

/// The agent program a command starts, from the program's name: claude, codex or other.
/// `env VAR=value …` in front of it is skipped; a wrapper script is "other" unless the config says more.
pub fn harness(cmd: &[String]) -> &'static str {
    let program = cmd.iter().find(|a| a.as_str() != "env" && !a.contains('=') && !a.starts_with('-')).map(|a| a.rsplit('/').next().unwrap_or(a));
    match program {
        Some("claude") => "claude",
        Some("codex") => "codex",
        _ => "other",
    }
}

/// An agent command with its prompt. `{prompt}` (and other `{name}` placeholders) in the command are
/// filled in; a command without `{prompt}` gets `tail` appended, which ends with the prompt.
pub fn agent_argv(cmd: &[String], vars: &[(&str, &str)], tail: &[&str]) -> Vec<String> {
    let fill = |a: &String| vars.iter().fold(a.clone(), |s, (k, v)| s.replace(&format!("{{{k}}}"), v));
    let mut argv: Vec<String> = cmd.iter().map(fill).collect();
    if !cmd.iter().any(|a| a.contains("{prompt}")) {
        argv.extend(tail.iter().map(|s| s.to_string()));
    }
    argv
}

/// Slicing depths: name, changed lines a slice should stay under (0: no limit), what the Boss does.
pub const DEPTHS: &[(&str, i64, &str)] = &[
    ("off", 0, "do not slice: one branch per feature, as for a small fix"),
    ("coarse", 800, "slice only along big seams (a layer, a subsystem): usually 2-3 slices per feature"),
    ("normal", 400, "contract slice, independent slices in parallel, wiring slice"),
    ("fine", 150, "one behaviour per slice; even a medium change is sliced"),
];

impl Ctx {
    /// One line for the Boss: how deep to cut features in this project.
    pub fn slicing(&self) -> String {
        let what = DEPTHS.iter().find(|(n, _, _)| *n == self.slice_depth).map(|(_, _, w)| *w).unwrap_or("");
        let limit = if self.max_slice_lines > 0 { format!("warn above {} changed lines per branch", self.max_slice_lines) } else { "no size warning".to_string() };
        format!("{} — {what}; {limit}", self.slice_depth)
    }
    /// The Boss's space in the Herdr app, from its own terminal's labels. Without a Boss terminal
    /// we do not guess: another terminal's space would get our tabs.
    pub fn space(&self) -> String {
        self.boss.as_deref().and_then(hc_get).map(|v| label_of(&v, "herdr.space")).unwrap_or_default()
    }
    pub fn merger(&self) -> String {
        format!("{}merger", self.prefix)
    }
    pub fn sent_file(&self, terminal: &str) -> PathBuf {
        self.state.join(format!("sent-{terminal}"))
    }
    pub fn report_file(&self, branch: &str) -> PathBuf {
        self.reviews.join(format!("review-{branch}.md"))
    }
}
