//! lexa-flow: the feature boss's tools for a git project run through the Herdr app.
//! The whole program lives here; `src/bin/lf.rs` and `src/bin/lexa-flow.rs` are its two command names.
mod cmds;
mod config;
mod help;
mod hints;
mod layout;
mod lessons;
mod roles;
mod state;
mod tasks;
mod trust;
mod util;

const HELP: &str = "lf — lexa-flow, feature boss tools (run inside the project's git repository)

Team
  status                                  config, terminals, branches, tasks, features, worktrees
  team-up                                 start the merger and the dev server (safe to rerun)
  team-down                               stop the merger and the dev server
  restart-dev                             restart the dev server in place
  watch [minutes] | --once | --stop       watchdog: exits on a problem it has not reported yet
  babysit <terminal> [lines]              wait for an agent's turn; exit 2 when it is blocked
  send <terminal> <text>                  message an agent so babysit waits for the reply

Work
  feature add|check|merge <feature>       a feature's integration branch; its slices merge into it
  feature list | cleanup [--abandon] <feature>
  task add|start|list|show|schedule|report|accept|recover|resume|adopt|scope|cancel|deliver|features
  mkworker <branch> <name> <task-file>    direct launch, registered with whole-repository ownership

Review and merge
  review-ok [--force] <branch> [note]     Boss: allow one review of the branch's current HEAD
  review [branch]                         worker: start a fresh reviewer beside itself
  wait-review [branch]                    worker: wait for the verdict
  verdict <branch>                        APPROVED (0) / STALE (3) / CHANGES (4) / NONE (5)
  merge [--wait] <branch>                 hand an approved branch to the merger; --wait: until MERGED / NOT MERGED
  cleanup-worker [--abandon] <branch> [name]

Instructions
  hints [list] | show [kind...] | copy|diff|reset <kind>   hints by kind of project (PROJECT_KIND), and this project's own copies
  lessons [list] | add [--task <ID>] <text> | rm <number>   what earlier tasks taught; workers and reviewers get them
  trust [--show]                          approve the project's config (bash that lf executes) after reading it
  playbook [boss|tasks|config]            the Boss's playbook, the task contract, the config template
  install-skill [project|claude|agents|DIR]  offer the boss role in this project (default) or wider
  roles [name]                            list the built-in role templates, or print one

Other
  layout show|find-tab|add-tab|add-space|rm-folder|swap|add-right

`lf <command> --help` explains one command: arguments, who runs it, exit codes.
Errors go to stderr as `lf: <what is wrong and what to do>`; exit code 1 unless the command's help says otherwise, 2 for an unknown command.
The project's files are in its repository, in .lexa-flow/: config.env (template: lf playbook config),
notes.md, lessons.md, hints/ are committed; local/ is this machine's working state and is ignored by git.
config.env is bash, so it runs only after `lf trust` approved its text.
`lexa-flow` is the same program under its full name; `lf` is the one the instructions use.";

/// `lf status | head` closes our stdout early. Rust ignores SIGPIPE by default, so the next
/// println! would panic with a backtrace; with the default action the process just ends, like any
/// other command-line tool.
#[cfg(unix)]
fn quiet_broken_pipe() {
    unsafe extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }
    const SIGPIPE: i32 = 13;
    const SIG_DFL: usize = 0;
    unsafe {
        signal(SIGPIPE, SIG_DFL);
    }
}
#[cfg(not(unix))]
fn quiet_broken_pipe() {}

/// The program: both commands call it.
pub fn run() {
    quiet_broken_pipe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        println!("{HELP}");
        return;
    };
    let rest = &args[1..];
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        return match help::of(cmd) {
            Some(text) => println!("{text}"),
            None => {
                eprintln!("lf: unknown command: {cmd} (lf help lists them)");
                std::process::exit(2);
            }
        };
    }
    match cmd {
        "help" | "-h" | "--help" => return println!("{HELP}"),
        "version" | "-V" | "--version" => return println!("lexa-flow {}", env!("CARGO_PKG_VERSION")),
        "playbook" | "install-skill" => {
            let done = if cmd == "playbook" { roles::playbook(rest.first().map(|s| s.as_str())) } else { roles::install_skill(rest) };
            match done {
                Ok(text) => println!("{}", text.trim_end()),
                Err(e) => {
                    eprintln!("lf: {}", e.msg);
                    std::process::exit(e.code);
                }
            }
            return;
        }
        "roles" => {
            match rest.first() {
                None => roles::names().iter().for_each(|n| println!("{n}")),
                Some(n) => match roles::built_in(n).or_else(|| roles::built_in(&format!("{n}.md"))) {
                    Some(t) => print!("{t}"),
                    None => {
                        eprintln!("lf: no role template {n}");
                        std::process::exit(1);
                    }
                },
            }
            return;
        }
        _ => {}
    }
    if cmd == "trust" {
        // Before the config is read: approving it is what makes reading it possible.
        match config::locate().and_then(|(repo, _)| trust::main(&repo, rest)) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("lf: {}", e.msg);
                std::process::exit(e.code);
            }
        }
    }
    let result = config::load().and_then(|ctx| match cmd {
        "status" => cmds::status_cmd(&ctx, rest),
        "hints" => hints::main(&ctx, rest),
        "lessons" => lessons::main(&ctx, rest),
        "team-up" => cmds::team_up(&ctx, rest),
        "team-down" => cmds::team_down(&ctx, rest),
        "restart-dev" => cmds::restart_dev(&ctx, rest),
        "watch" => cmds::watch(&ctx, rest),
        "babysit" => cmds::babysit(&ctx, rest),
        "send" => cmds::send(&ctx, rest),
        "feature" => cmds::feature(&ctx, rest),
        "task" => tasks::main(&ctx, rest),
        "mkworker" => cmds::mkworker_cmd(&ctx, rest),
        "review-ok" => cmds::review_ok(&ctx, rest),
        "review" => cmds::review(&ctx, rest),
        "wait-review" => cmds::wait_review(&ctx, rest),
        "verdict" => cmds::verdict_cmd(&ctx, rest),
        "merge" => cmds::merge(&ctx, rest),
        "cleanup-worker" => cmds::cleanup_worker(&ctx, rest),
        "layout" => layout::main(&ctx, rest),
        _ => Err(util::Fail { code: 2, msg: format!("unknown command: {cmd} (lf help lists them)") }),
    });
    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("lf: {}", e.msg);
            std::process::exit(e.code);
        }
    }
}
