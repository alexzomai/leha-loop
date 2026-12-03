# Working on lexa-flow

This repository is built and used by agents. `lf` (also installed as `lexa-flow`) is the one command-line tool the agents of a team call (Boss, workers, the merger); The Boss's playbook is `roles/boss.md`, compiled into the binary and printed by `lf playbook`; `SKILL.md` is only the short pointer that `lf install-skill` gives to an agent. Humans mostly read the README.

## Build and check

```sh
cargo build                  # the tests below run target/debug/lf
cargo test                   # unit tests
python3 tests/test_cli.py    # end-to-end: the built binary against temporary git repos and a fake hc
cargo clippy --all-targets   # must stay free of warnings
```

Run all four before you report a change as done. The waiting commands (`babysit`, `watch`, `wait-review`, `merge --wait`) are tested with `LEXA_FLOW_TEST_FAST=1`, which turns every `util::sleep` second into a millisecond: wait only through `util::sleep`, and give the fake `hc` in `tests/test_cli.py` the screen, status or `after_send` reaction a new case needs. One test: `python3 tests/test_cli.py TaskTests.test_native_launch_and_metadata`. The end-to-end tests never start agents and never touch a real project or the real Herdr core. To try a change against real agents, use the Docker sandbox below, never the user's running team.

## Try it with real agents, in a container

The end-to-end tests prove the gates; they cannot show whether an agent that has only the playbook and `--help` can actually run a team with the tool. For that, and for any change to the playbook, the roles, the help texts or a command's output, run a real team in the Docker sandbox. It is the standard acceptance check for this project.

```sh
tests/docker/run.sh up             # Ubuntu container, its own herdr-core, `cargo install` of this checkout, a copy of tests/docker/toy
                                   # LEXA_INSTALL=git tests/docker/run.sh up installs the pushed version from GitHub instead
tests/docker/run.sh skills         # the skill is offered in the toy project and not in a second one
tests/docker/run.sh boss           # a Claude Boss gets tests/docker/request.md and works alone
tests/docker/run.sh screen boss    # its screen; `screen toy-merger`, `screen <worker>` for the others
tests/docker/run.sh sh lf status
tests/docker/run.sh result         # git log, tasks, features, the checks on main, the Boss's RESULT.md
tests/docker/run.sh down           # remove the container and its home
```

- The container has its own `hc` core, so nothing reaches the user's terminals, layout or projects. Real Claude workers and a real Codex reviewer run inside it.
- It uses a copy of the host's Claude and Codex access tokens with the refresh tokens blanked: it works while those tokens last and cannot rotate the host's login. `down` deletes the copy. Never mount the real `~/.claude` or `~/.codex`.
- A run takes real time and tokens (a sliced feature is roughly four workers, four reviews and five merges). Start it once per meaningful change, not per edit, and let it finish.
- Read the result as a user of the tool would: did the Boss slice the feature, did each slice get its own review and merge, how many rounds, is `main` green and clean. The request asks the Boss to end `RESULT.md` with what was unclear, awkward or wrong in `lf`; treat each point as a bug report against the help text, the playbook or the command.
- To test another scenario, pass your own request: `tests/docker/run.sh boss /path/to/request.md`.

## Code map

| File | What lives there |
| --- | --- |
| `src/lib.rs` | command dispatch, the top-level help |
| `src/bin/lf.rs`, `src/bin/lexa-flow.rs` | the two command names of the one program: `lf` is the name every text uses, `lexa-flow` also works |
| `src/help.rs` | `lf <command> --help` texts |
| `src/config.rs` | project discovery; where a project's files are (`.lexa-flow/` in the main checkout); the bash config read through `bash` into `Ctx` |
| `src/trust.rs` | the config is executed only when the user approved its text: `trust` CLI, approved copies in `~/.config/lexa-flow/trusted/` |
| `src/util.rs` | errors with exit codes, subprocesses, `hc` and `git` helpers, atomic JSON, file locks |
| `src/state.rs` | `state.json` (runtime branch cache) and `features.json` |
| `src/tasks.rs` | the durable task registry: queue, ownership, reports, recovery, feature checks, `task` CLI |
| `src/cmds.rs` | everything else: `mkworker`, `review`, `verdict`, `merge`, `feature`, `cleanup-worker`, `watch`, `babysit`, `status`, team |
| `src/layout.rs` | the Herdr app layout document |
| `src/hints.rs` + `hints/*.md` | hints by kind of project (`PROJECT_KIND`), per-project copies, the size warning, `hints` CLI |
| `src/lessons.rs` | lessons kept from earlier tasks (`<project>.lessons.md`), their block in the worker's and reviewer's rules, `lessons` CLI |
| `src/roles.rs` + `roles/*.md` | role templates and the Boss's playbook (`roles/boss.md`), compiled into the binary; `playbook`, `install-skill` |
| `tests/test_cli.py` | the fake `hc` and every end-to-end test |
| `tests/docker/` | the sandbox for real agents: `run.sh`, the image, the toy project and its request |

## Rules that are easy to break

- **Every new feature comes with its tests, in the same change.** A new command, flag, config key, exit code or refusal gets an end-to-end test in `tests/test_cli.py` before the change is reported as done: the normal path, every refusal, and every exit code it can return. A bug fix gets a test that fails without the fix. Do not leave tests for a later change.
- **The readers are agents.** A command's output and errors are an agent's only view of what happened. An error says what is wrong and what to do next, and names the exact command. Keep one line per fact; keep JSON output for `task` and `feature list`.
- **Help is part of the interface.** A new command or flag, a changed exit code or a changed refusal goes into `src/help.rs` and, if the Boss or a worker needs it, into `roles/boss.md`, `TASKS.md` or a role template in the same change. `test_every_command_explains_itself` lists the commands that must have help.
- **Exit codes are a contract.** `verdict` 0/3/4/5, `babysit` 0/1/2/4, `wait-review` 0/1/2, `review-ok` 3, unknown command 2, everything else 1 on failure. The roles and the playbook rely on them.
- **Stored formats are shared with running teams.** `tasks.json`, `state.json`, `features.json`, review report names and the verdict line (`<branch>@<sha>: APPROVED — …`) must stay readable by an older and a newer binary; add fields, do not rename them.
- **Gates never weaken silently.** A review runs only for the exact commit the Boss allowed, a merge only for an APPROVED current HEAD, acceptance only for real git ancestry, cleanup only after every check. A change to one of these needs a test that shows the refusal.
- **A project's files live in the project.** Everything is in `.lexa-flow/` of the main checkout: `config.env`, `notes.md`, `lessons.md`, `hints/` are committed, `local/` (registry, state, reviews, this machine's `config.env`) ignores itself and is never committed. They are read from the main checkout only, never from a worker's worktree. Only the user's own files for every project (`roles/`, `hints/`, `trusted/`) are in `~/.config/lexa-flow/`.
- **The config never runs unapproved.** It is bash from a repository. `config::load` calls `trust::check` before `bash` sees a config file, and the approved copy is outside the repository; a new way to read config needs the same check and a test that shows the refusal.
- **Nothing is guessed from UI focus.** Owners, parents and targets come from recorded state or explicit arguments.
- **One program per machine, one pointer per project.** `install-skill` defaults to the current project so that lexa-flow never changes how the user's other projects are worked on; keep that default. Instructions live in the binary so they cannot drift from the commands: the playbook, `TASKS.md` and `config.example.env` are compiled in (`lf playbook [boss|tasks|config]`). Never put playbook content into `SKILL.md`; it stays a pointer that needs no update when the playbook changes.
- **The README exists in three languages.** `README.md` is the source; a change to it goes into `README.ru.md` and `README.he.md` in the same change.
- **Hints stay hints.** `hints/<kind>.md` holds suggestions for the Boss, the worker and the reviewer of one kind of project. No command may refuse or change its exit code because of a hint, and the core roles must stay free of advice that fits only one kind of project (put it in that kind's file). A file has a `# <kind> — <what it is>` title and `## Boss`, `## Worker`, `## Reviewer` sections of 4-9 short bullets; a unit test checks this and the size. A new kind is a file in `hints/`, a line in `BUILT_IN` in `src/hints.rs`, and the lists in the READMEs, `config.example.env` and `roles/boss.md`.
- **Lessons are knowledge, not gates.** The Boss writes them, workers and reviewers read them; no command may refuse or change its exit code because of one, and the file stays plain text a person can edit (one `- ` line per lesson, other lines ignored).
- **Templates fail loudly.** An unknown `{{VAR}}` in a role is an error. New variables are passed in `render(...)` where the role is used.
- **No new runtime dependencies** without a reason: the tool needs `git`, `bash` (for the config and `WT_SETUP`) and `hc`. Python is for the tests only.
- **Secrets** are never printed, logged or put in briefs, reports or test fixtures.

## Adding a command

1. Implement it in `src/cmds.rs` (or `src/tasks.rs` for the registry) as `fn name(ctx: &Ctx, args: &[String]) -> Res<i32>`, returning the exit code.
2. Register it in `src/lib.rs` and in the top-level `HELP`; add its text to `src/help.rs`.
3. Add an end-to-end test in `tests/test_cli.py`, including the refusals.
4. Document it where its user reads: `roles/boss.md` for the Boss, another role in `roles/` for a worker, reviewer or merger.
