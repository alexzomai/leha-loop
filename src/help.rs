//! Per-command help. Agents read this instead of the source, so every entry says who runs the
//! command, what it changes and what its exit codes mean.

pub fn of(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "status" => "lf status
Boss. Read-only summary: config, which program plays each role (`Agents:`), the kind of project and its
hints (`Kind:`), the lessons kept from earlier tasks (`Lessons:`), the slicing depth, files in .lexa-flow
that are not committed yet (`Project files:`), project terminals, branches in work with their verdicts,
open tasks and open features one per line (finished ones are counted; the JSON is in `lf task list` and
`lf feature list`), worktrees, branches not merged into BASE, OpenSpec changes, unpushed commits.
Use it after a restart or context compaction instead of relying on memory.",
        "team-up" => "lf team-up
Boss. Starts the merger (MERGE_TAB tab) and the dev server (DEV_TAB tab) in the Boss's app space.
Live terminals are left alone, so it is safe to rerun; a recreated one takes the old one's place.",
        "team-down" => "lf team-down [--force]
Boss, when the work is finished and the terminals should go. Stops and removes the merger and the dev
server; `team-up` starts them again. Refuses while the merger is working, unless --force.
Workers are not touched (cleanup-worker); the watchdog is stopped with `lf watch --stop`.",
        "restart-dev" => "lf restart-dev
Boss. Restarts the DEV_CMD dev server in the same place in the layout (after a merge into BASE).",
        "watch" => "lf watch [minutes]
lf watch --once
lf watch --stop      stops this project's running watchdog (it ends with exit 0)
Boss. Watchdog. Run it in the background; it checks the project every N minutes (10) and exits 0 with a
report only when it finds a problem it has not reported yet. Handle it, then start watch again.
--once prints every current problem now (\"all fine\" if none).
Problems: an agent gone, blocked or in error; a verdict the worker has not picked up; a worker idle
10+ minutes; a merge that did not finish; an agent \"working\" with an unchanged screen for 3 checks.",
        "babysit" => "lf babysit <terminal> [lines]
Boss. Waits until the agent's turn ends, then prints the tail of its screen (40 lines by default).
Resumes the agent after a dropped API connection and waits out usage limits.
One babysit per agent: when a newer `lf babysit`, `lf review-ok` or `lf send` takes the agent over,
an older babysit ends with one line (`replaced — …`) and exit code 4 instead of the tail of an old turn.
Exit codes: 0 the turn ended; 2 the agent is BLOCKED on a permission or question (read the screen,
approve only what is clearly inside the task, otherwise ask the user); 1 gave up (gone, too many
retries); 4 replaced by a newer command: nothing to read or do, the newer one reports.",
        "send" => "lf send [--babysit] <terminal> <text>
Boss. Sends a message to an agent and records it so `babysit` waits for the reply turn.
--babysit then waits for that turn itself (babysit's exit codes 0/1/2/4); run it in the background.
Refuses when the terminal is not live or is working right now.",
        "feature" => "lf feature add <feature>
lf feature list
lf feature check <feature>
lf feature merge [--wait] <feature>
lf feature cleanup [--abandon] <feature>
Boss. A feature too big for one review is built as small slices on an integration branch.
  add      branch <feature> from BASE in its own worktree (COPY and WT_SETUP applied). No agent works there:
           slices (`task add --into <feature>`) fork from it and the merger merges them back into it.
  list     JSON: every feature, its slices with state and size, and READY / NOT READY with the reason.
           `worktree` is null once the integration worktree is gone (after cleanup).
  check    prints `READY — …` (exit 0) or `NOT READY — <reason>` (exit 1). Ready means: at least one merged
           slice, none unfinished, clean integration worktree.
  merge    sends a READY feature to the merger: <feature> -> BASE. No second review of the whole diff.
           --wait (run it in the background) waits for the merger to finish, checks included, and prints
           `MERGED: …` (exit 0) or `NOT MERGED — <reason>` (exit 1).
  cleanup  removes the integration worktree and branch. Needs the feature merged into BASE and its slices
           cleaned up; --abandon drops an unmerged feature and is only for when the user agreed.",
        "task" => "lf task add --branch B --name TERMINAL --brief FILE --owns PATH... [--into FEATURE] [--depends-on ID...] [--owner T]
lf task start <ID> | schedule | list | show <ID> | features
lf task report <ID> --state <state> --file <report.md>
lf task accept <ID>
lf task recover [--apply] | resume <ID> | adopt <branch> --owns PATH... [--brief FILE]
lf task adopt <branch> --worktree PATH --owns PATH... --brief FILE [--port N] [--name TERMINAL] [--into FEATURE]
lf task scope <ID> --owns PATH... | brief <ID> --file FILE | cancel <ID> | deliver [--retry-uncertain]
Durable task registry. Output is JSON. <ID> is T0001…, or a branch name (its newest task).
  add       Boss. Records a task; nothing starts. --quiet prints only the new ID (for --depends-on
            and `task start`) instead of the task. --owns are literal repo-relative paths (`.` = whole repo).
            --into makes it a slice of an open feature: forked from and merged into that branch.
  list, show  `worktree` is null for a finished task whose worktree is gone (after cleanup).
  start     Boss. Prints a JSON list: the named task (launched, or left queued with the reason) and any
            other task this call launched. `schedule` lists every queued task with its reason; the other subcommands print one object, `list` a list of short entries without
            history, `show` the whole task.
            Queues the task and dispatches what can run: dependencies accepted, a free slot
            (MAX_PARALLEL_WORKERS), no ownership overlap with an active task. `schedule` dispatches the queue.
  report    Worker, from its own terminal. States: progress, ready_for_review, question, blocked, failed,
            approved, changes_requested. ready/approved need a clean checkout and changes only inside --owns;
            approved also needs an APPROVED verdict for HEAD. Saves the report, notifies the Boss, returns the size.
            After a review round the Boss's copy of a ready report also lists the earlier verdicts
            (`Review rounds so far`), for it to read as a set before it allows another round.
  accept    Boss, after the merger said MERGED. Verifies the approved SHA is really in the task's base,
            marks it merged and starts queued tasks that depended on it.
  recover   Boss. Read-only plan against live terminals; --apply reconciles metadata, launches nothing.
  resume    Boss. A new worker in a lost task's existing checkout; never when a worker is still live.
  adopt     Boss. Registers a worker started before durable tasks, without touching it.
            With --worktree: registers an orphan, a branch whose worktree exists and whose worker is gone
            (work begun before lf was installed, or a closed worker with no record left). Nothing starts:
            the task is recorded as `lost`, owned by you, with that checkout and a port (--port, or a free
            one from WORKER_PORTS); it holds its --owns paths and a slot until `task resume <ID>` starts a
            worker there (no COPY or WT_SETUP again, commits and uncommitted files kept) or `task cancel`.
            --brief says what the branch is for; the resumed worker starts from it. Refused (exit 1) when
            the path is not a worktree of this repository, is the main checkout or holds another branch;
            when a live agent works on the branch or in that folder; when the branch already changed files
            outside --owns (they are listed); when an unfinished task owns the same paths or the port.
            A branch without a worktree gets one first: git worktree add <path> <branch>.
            The worker's terminal is --name (default w-<branch>); `task scope <ID> --owns ...` changes the paths later.
  brief     Boss. Replaces the brief of a task that has not started (todo or queued). A started worker
            already has its brief: send it the change with `lf send`.
  cancel    Boss. Metadata only; refuses while the worker or its reviewer is live.
`lf playbook tasks` prints the full contract.",
        "mkworker" => "lf mkworker <branch> <terminal-name> <task-file>
Boss. Direct launch of one worker: worktree from BASE, COPY, WT_SETUP, a free port, the worker in its own
app space as a native child of the Boss. Registers a task owning the whole repository; if a slot or
ownership is taken, the task is queued instead and the command fails with its ID.
Prefer `task add` + `task start`: explicit ownership, dependencies and slices.",
        "review-ok" => "lf review-ok [--force] [--fresh] [--babysit] <branch> [note]
Boss. Allows one review of the branch's current HEAD and tells the worker to start it. If the worker
is still finishing its turn, waits for it (up to 2 minutes).
A review that ended without a verdict (the reviewer crashed or could not start) is not a round: its
retry keeps the round number.
The note goes to the worker and into the prompt of this and every later reviewer of the branch: use it
to pin how the task is to be read (\"an empty description is allowed\").
--fresh makes this round start with a new reviewer even when the one of the round before could go on
(REVIEWER_KEEP_ROUNDS above 1): a second opinion.
--babysit then waits for the worker's review turn like `lf babysit <worker>` (exit codes 0/1/2/4):
run it in the background instead of a separate babysit.
Exit code 3: this would exceed MAX_REVIEW_ROUNDS; the earlier verdicts are printed. Tell the user what keeps
failing and what will be different in this round; --force only after they agree.",
        "review" => "lf review [branch]
Worker, in its own worktree (the branch defaults to the worktree's). The first round starts a reviewer in
a pane to the right, as a native child of the worker. A later round starts a new reviewer in its place.
With REVIEWER_KEEP_ROUNDS above 1 (default 1) the reviewer of the round before gets the task in its
terminal instead, when it is live, not busy and finished its last round; a new one replaces it when it is
not, when it has served that many rounds in a row, or after `review-ok --fresh`. The output says which
happened and why.
Only for the exact HEAD the Boss allowed with review-ok, and once per allowance.
A reviewer whose program ends right after it starts (a wrong REVIEWER_CMD) is an error, exit code 1,
with what it printed: the round and the allowance are not used up.
The reviewer is REVIEWER_CMD, any agent program. What the tool appends depends on the program
(recognised by name, or set with REVIEWER_HARNESS=claude|codex|other):
  codex   -m <model> --add-dir <reviews> <prompt>
  claude  [--model <model>] <prompt> --add-dir <reviews>
  other   <prompt>
A command that contains {prompt} gets nothing appended; {model} and {reviews} are filled in too.
Report: <reviews>/review-<branch>.md; earlier rounds are kept as review-<branch>.<sha>.md. From the second
round on the reviewer gets those reports and the diff since the last reviewed commit: it checks the fixes
first, then the whole branch. The task also names the branch's port, for a review that needs the
running app: the reviewer uses the worker's instance there or starts its own on that port.
Next: `lf wait-review` in the background.",
        "wait-review" => "lf wait-review [branch]
Worker, in the background after `review`. Waits for the report's verdict line for the reviewed HEAD
(not for the reviewer's status), up to 90 minutes.
Exit codes: 0 verdict written (prints it and the report path); 2 the reviewer is blocked (prints its
screen); 1 the reviewer died, stopped without a verdict, or timed out. On 1 or 2 report to the Boss.",
        "verdict" => "lf verdict <branch>
Anyone. May this branch be merged right now? Prints one line. The base is the branch's own target:
BASE, or its feature branch for a slice.
Exit codes: 0 APPROVED for the current HEAD; 3 STALE (the base changed the same files since the branch
forked: the worker merges the base in, then a new review); 4 CHANGES requested; 5 NONE (no report for
the current HEAD); 1 no such branch.",
        "merge" => "lf merge [--wait] <branch>
Boss. Hands an approved branch to the merger with a fresh merger context. Refuses unless `verdict` is
APPROVED for the current HEAD and the merger is live and idle. A slice is merged into its feature branch
in that feature's integration worktree.
--wait (run it in the background) waits until the merger has finished, its checks after the merge
included, and then lets git decide: `MERGED: …` (exit 0, with the merger's own line and its checks) or
`NOT MERGED — <reason>` (exit 1). Without it, watch the
merger with `lf babysit <merger>`. After MERGED: `task accept`, then `cleanup-worker`.
`lf feature merge --wait <feature>` works the same way.",
        "cleanup-worker" => "lf cleanup-worker [--abandon] <branch> [terminal-name]
The worker's terminal is the one recorded for the branch; a name, if given, must match it.
Boss. Removes a worker: its dev server, terminal, reviewer, app space, worktree and branch. Every check
runs before anything is deleted: merged into its base, clean worktree, task accepted, no new variables in
its .env files. --abandon throws unmerged work away and is only for when the user agreed.",
        "layout" => "lf layout show
lf layout find-tab SPACE NAME | add-tab SPACE NAME SPEC | add-space FOLDER TAB SPEC
lf layout rm-folder PATH | swap OLD NEW | add-right OLD NEW
Reads and edits the Herdr app layout document, backing it up before every write (last 20 kept).
SPEC: terminals in a row separated by commas, rows by '/', e.g. \"t33,t32/t10\". The other commands
call this themselves; use it directly only to repair a layout.",
        "playbook" => "lf playbook [boss|tasks|config]
Anyone. Prints instructions that ship with this build, so they always match its commands:
  boss    (default) the feature boss's playbook: how to raise the team, slice a feature, run the cycle
  tasks   the durable task and feature contract
  config  the per-project config template for <repository>/.lexa-flow/config.env
The boss playbook is long: redirect it to a file and read the whole file.",
        "install-skill" => "lf install-skill [--force] [--remove] [project|claude|agents|DIR]
User or setup. The program is installed once per machine and does nothing until it is called.
The skill decides where an agent offers the feature boss role. It is a short SKILL.md that tells
the agent to run `lf playbook`:
  project  (default) <this repository>/.claude/skills/lexa-flow/: this project only. Ignored by git
           locally, so it is not committed and workers' worktrees do not get it.
  claude   ~/.claude/skills/lexa-flow/: every project of this user
  agents   ~/.agents/skills/lexa-flow/: the same for agents that read that folder
  DIR      any other skills directory, e.g. <repository>/.agents/skills/lexa-flow
--remove takes the skill away again. Replaces an older lexa-flow skill; refuses a foreign SKILL.md
unless --force. Safe to rerun.",
        "lessons" => "lf lessons [list]
lf lessons add [--task <ID or branch>] <text>
lf lessons rm <number>
Boss. Lessons are what earlier tasks of this project taught: where a solved problem's solution lives,
an approach that did not work and why, a quirk of the project that cost a review round. Every worker
gets them at the end of its rules, so it does not solve a solved problem again; its reviewer gets them too.
  list   (default) the lessons with their numbers
  add    keeps one: one or two sentences (at most 400 characters) that name the path or the condition.
         --task records where it came from. The same text twice is kept once. Add it after the branch
         is merged or the user decided, not from a review finding that may still be overturned.
  rm     removes one by its number: it no longer holds, or the code, a test or the docs now say it
They live in the repository, in .lexa-flow/lessons.md (LESSONS_FILE), one `- ` line each; the file may be
edited by hand and is committed with the project. A file over MAX_LESSONS_KB (default 4) is reported here, by `lf status` and at a
worker's start, and is still used. Lessons never make a command refuse.
`lf cleanup-worker` and `lf feature cleanup` remind you when a branch took several review rounds.",
        "trust" => "lf trust [--show]
User or Boss. The project's config (<repository>/.lexa-flow/config.env, and this machine's
.lexa-flow/local/config.env) is bash that lf executes, and a clone, a pull or a merge can change it.
lf therefore runs a config file only when its exact text was approved on this machine; until then
every command but help, playbook, install-skill, roles and trust refuses (exit 1) and runs nothing.
  lf trust --show   what is waiting: the whole file if it was never approved, else the changed lines
  lf trust          approve the files as they are now
Approve a change you made yourself or one the user agreed to. A change that came with a merge or a
pull is shown to the user first. The approved copies are kept in ~/.config/lexa-flow/trusted/, outside
the repository, so nothing in the repository can approve itself.",
        "hints" => "lf hints [list]
lf hints show [kind...]
lf hints copy <kind>
lf hints diff <kind>
lf hints reset <kind>
Boss. Hints by kind of project: suggestions about building, checking and reviewing a web app, a CLI,
a library and so on. They never make a command refuse. PROJECT_KIND in the config names the project's
kinds; a worker and a reviewer then get their own part at the end of their rules.
  list   the project's kinds with size and source, a warning for a file over MAX_HINT_KB, the other kinds
  show   the full text for the project's kinds, or for the kinds named
  copy   writes an editable copy for this project only: <repository>/.lexa-flow/hints/<kind>.md
         (committed with the project)
         stdout is that path alone (also when the copy already exists); the explanation goes to stderr
  diff   what the project's copy changes
  reset  removes the project's copy
A kind's text is the project's copy, else ~/.config/lexa-flow/hints/<kind>.md (your own, for every
project; also how a new kind is added), else the text built into the program.
A file with `## Boss`, `## Worker`, `## Reviewer` sections gives each role its section; without them
the whole file goes to everyone.",
        "roles" => "lf roles [name]
Lists the built-in role templates, or prints one (`lf roles worker` or `worker.md`). To change a role for every project, save an edited
copy under the same name in ~/.config/lexa-flow/roles/ (or $LEXA_FLOW_ROLES). For one project, use
its .lexa-flow/notes.md instead.",
        _ => return None,
    })
}
