<p align="center">
  <img src="assets/banner.png" alt="leha-loop" width="720">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.he.md">עברית</a>
</p>

<p align="center">
  <b>Turn one Claude Code session into a feature boss that runs a whole team of coding agents.</b><br>
  Parallel Claude workers in isolated worktrees, a fresh Codex reviewer for every review, a dedicated merger, all in one Herdr window.
</p>

<p align="center">
  <a href="https://docs.anthropic.com/en/docs/claude-code/skills"><img alt="Claude Code skill" src="https://img.shields.io/badge/Claude%20Code-skill-D97757?style=flat-square"></a>
  <a href="https://herdr.app"><img alt="Runs on Herdr" src="https://img.shields.io/badge/runs%20on-Herdr-111111?style=flat-square"></a>
  <a href="https://github.com/Fission-AI/OpenSpec"><img alt="OpenSpec ready" src="https://img.shields.io/badge/OpenSpec-ready-2EA44F?style=flat-square"></a>
  <img alt="macOS | Linux" src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux-lightgrey?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-blue?style=flat-square"></a>
</p>

<p align="center">
  <a href="#how-it-works">How it works</a> ·
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="roles/boss.md">Full playbook</a>
</p>

---

## Why

One agent in one checkout is a bottleneck: it works on one thing at a time, reviews its own code and needs you to merge. leha-loop splits that job into roles, the way a real team does:

- **You** talk only to the boss: what to build, and whether the result is right.
- **The boss** plans, hands out tasks, gates reviews and merges. It never writes product code.
- **Workers** build features in parallel, each in its own branch, worktree, port and app space.
- **Reviewers** are a different model (Codex), started fresh for every round, so they have no stake in the code.
- **The merger** is the only agent that touches the main branch.

Every handoff is checked by the tool, not by trust: a review only runs for the exact commit the boss allowed, and a merge only happens when the verdict matches the branch's current HEAD.

## Features

- **Durable task registry and queue.** Stable IDs, copied briefs, explicit file ownership, dependencies and a parallel limit. Dependencies release only after reviewed work is actually merged and accepted by the Boss. One worker report command saves evidence and notifies the recorded owner; recovery is inspection-first and never duplicates live workers. See [TASKS.md](TASKS.md) for the CLI and migration contract.

- **Small slices, not one big branch.** A feature gets an integration branch (`leha-loop feature add`) and is built as small slices (`leha-loop task add --into`), each with its own worker, review and merge. Independent slices run in parallel; the feature reaches `BASE` once, when every slice is in. The project sets how deep features are cut (`SLICE_DEPTH`), and a branch that outgrows `MAX_SLICE_LINES` is flagged to the boss.
- **Any kind of project, with hints for yours.** The loop is the same for a web app, a CLI or a data pipeline. `PROJECT_KIND` adds hints for that kind (what to check on a phone and on a desktop, how to cut the work, what a reviewer should look at). They are suggestions: the agents decide what applies. The boss can disagree with one, tell you, and edit a copy for that project (`leha-loop hints`).
- **Parallel workers.** `leha-loop mkworker` creates a worktree, copies gitignored files (`node_modules`, `.env.local`), runs setup, assigns a free port and opens the worker in its own Herdr space.
- **Cross-model review.** Each review gets a new Codex reviewer in a pane beside the worker. The worker reads the verdict and fixes findings itself.
- **Commit-pinned verdicts.** `leha-loop verdict` returns `APPROVED`, `STALE` (the base changed the same files) or `NONE`, and `leha-loop merge` refuses anything but `APPROVED` for the current HEAD.
- **Bounded review loops.** After `MAX_REVIEW_ROUNDS` the boss stops and asks you instead of looping forever. A review that ended without a verdict (the reviewer crashed) is not a round.
- **Self-healing babysitting.** `babysit` waits for an agent's turn to end, resumes dropped API connections, waits out usage limits and flags agents blocked on a prompt.
- **Safe cleanup.** `leha-loop cleanup-worker` runs every check before deleting anything and refuses unmerged branches or dirty worktrees.
- **Survives restarts.** Branch state (worker, port, reviewer, reviewed SHA, round, phase) lives in `state.json`; `leha-loop status` rebuilds the picture after a crash or context compaction.
- **OpenSpec-native.** One change per worker, and for a sliced feature one change with a `tasks.md` section per slice. Reviewers run `openspec validate --strict`, and merged but unarchived changes become your "to check" list.
- **You keep the keys.** Push, archive and anything destructive happen only on your explicit command.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/loop-dark.svg">
  <img alt="User → Boss → Worker → Reviewer → Merger loop" src="assets/loop-light.svg" width="100%">
</picture>

| Role | Agent | Where it runs | Lifetime |
| --- | --- | --- | --- |
| Boss | Claude Code (your session) | main checkout | the whole session |
| Worker | Claude | own worktree, own app space, own port | one branch |
| Reviewer | Codex | pane right of its worker | one review round |
| Merger | Claude | main checkout, `MERGE_TAB` tab | standing, context reset before each merge |
| Dev server | `DEV_CMD` | `DEV_TAB` tab | standing, restarted after each merge |

With [OpenSpec](https://github.com/Fission-AI/OpenSpec), branch = worktree = change id. The boss creates each worker's change in the main checkout before the worktree exists; a shared multi-worker plan stays with the boss. Projects without OpenSpec work too, with plain branches.

## Install

```sh
cargo install --git https://github.com/alexzomai/leha-loop   # the program, once per machine
cd /path/to/big-project && leha-loop install-skill           # the boss role, in this project only
```

The program is everything the team runs. Installed, it does nothing until it is called, and it carries its own instructions: `leha-loop playbook` prints the boss's playbook for exactly that build.

The skill decides where your agent offers the feature boss role. It is a few lines that tell the agent to read the playbook, so it never goes stale. By default it goes into the current project (`.claude/skills/leha-loop/`, ignored by git locally), so you can run a big project through leha-loop and keep working on small ones the usual way. `leha-loop install-skill --remove` takes it away.

| Target | Where | Who gets the role |
| --- | --- | --- |
| `install-skill` | `<project>/.claude/skills/leha-loop/` | Claude Code in this project only |
| `install-skill claude` | `~/.claude/skills/leha-loop/` | Claude Code in every project |
| `install-skill agents` | `~/.agents/skills/leha-loop/` | agents that read that folder, in every project |
| `install-skill <dir>` | any skills folder | whoever reads it |

To update, run `cargo install` again; the skills stay as they are.

### Requirements

| Tool | Used for |
| --- | --- |
| [Herdr](https://herdr.app) with `hc` (herdr-core) | terminals, panes, spaces |
| [`claude`](https://docs.anthropic.com/en/docs/claude-code) | boss, workers, merger |
| [`codex`](https://github.com/openai/codex) | reviewers |
| `git`, `bash` | worktrees; the per-project config is a bash file |
| Rust toolchain (`cargo`) | building `leha-loop` once |
| `lsof` *(optional)* | stopping a worker's dev server on cleanup |
| [`openspec`](https://github.com/Fission-AI/OpenSpec) *(optional)* | specs and the "to check" list |

Runs on macOS (the system bash 3.2 is enough) and Linux. `jq` and Python are no longer needed at run time; Python 3 is used only by the end-to-end tests. Without `lsof`, cleanup warns about a port still in use instead of stopping the process.

## Quick start

1. Open the project folder in a Claude Code session inside the Herdr app.
2. Say **"you are the feature boss"** or run `/leha-loop`.
3. The boss runs `leha-loop status`, writes `~/.config/leha-loop/<project>.env` from [`config.example.env`](config.example.env) (asking only what it can't find in your repo), offers to set up OpenSpec, and starts the merger and dev server with `leha-loop team-up`.
4. Ask for a feature:

   > Add CSV export to the reports page.

   The boss names the branch, writes the task, starts a worker and reports back when the work is merged and ready for you to check at `DEV_URL`.

## Configuration

Each project has one config at `~/.config/leha-loop/<repo-folder>.env`. It is bash and gets executed, so it is never read from the repository. The main keys:

| Key | Example | Meaning |
| --- | --- | --- |
| `REPO_PATH` | `/path/to/repo` | repository this config belongs to |
| `BASE` | `main` | branch to merge into |
| `PREFIX` | `myproj-` | terminal name prefix |
| `WORKER_CMD` | `(claude --model claude-opus-5-5 --permission-mode auto)` | how workers start |
| `MERGER_CMD` | same shape | how the merger starts |
| `REVIEWER_CMD` / `REVIEWER_MODEL` | `(codex …)` / `latest-sol` | how reviewers start |
| `WORKER_HARNESS` / `MERGER_HARNESS` / `REVIEWER_HARNESS` | `claude`, `codex`, `other` | which agent program a command starts, when its name does not say (a wrapper script). Any program works: put `{prompt}` in the command where it takes its prompt |
| `MAX_REVIEW_ROUNDS` | `3` | rounds before the boss asks you |
| `SLICE_DEPTH` | `normal` | how deep the boss cuts a feature: `off` (one branch), `coarse` (2-3 slices), `normal`, `fine` (one behaviour per slice) |
| `MAX_SLICE_LINES` | `400` | overrides the depth's size limit: changed lines per branch before the boss is warned to split it |
| `PROJECT_KIND` | `(web backend)` | kinds of project whose hints the agents get: `web`, `backend`, `mobile`, `cli`, `library`, `data`, `desktop`, `infra`, `extension`, or your own. Empty: none |
| `MAX_HINT_KB` | `4` | a hint file larger than this is reported |
| `MAX_PARALLEL_WORKERS` | `3` | unfinished task slots; ownership conflicts also serialize |
| `FB_TASK_HOME` | `~/.local/share/leha-loop/<project>` | durable registry, copied briefs, reports and delivery receipts |
| `DEV_CMD` / `DEV_PORT` / `DEV_URL` | `(npm run dev -- -p 3000)` | main dev server |
| `WORKER_PORTS` | `3100-3199` | port range for workers |
| `COPY` / `WT_SETUP` | `(node_modules .env.local)` | how a new worktree is prepared |

See [`config.example.env`](config.example.env) for every option, including proxy setup.

Rules for every agent in one project go in `~/.config/leha-loop/<project>.notes.md`. Rules for every project are the role templates in [`roles/`](roles), compiled into the binary; a copy in `~/.config/leha-loop/roles/` overrides one.

## Commands

One binary, `leha-loop`, written in Rust. It finds the project from the current git folder. `leha-loop help` lists the commands and `leha-loop <command> --help` explains one: arguments, who runs it, exit codes. The agents on the team read that help themselves.

| Command | Who runs it | What it does |
| --- | --- | --- |
| `leha-loop status` | boss | config, slicing depth, terminals, branches in work, worktrees, unmerged branches, OpenSpec changes |
| `leha-loop team-up` | boss | starts the merger and dev server; safe to rerun |
| `leha-loop task add/start/list/show/schedule` | boss | durable task planning, ownership, dependencies and dispatch |
| `leha-loop task brief <ID> --file <brief>` | boss | replaces the brief of a task that has not started |
| `leha-loop feature add/list/check/merge/cleanup` | boss | a feature's integration branch: create it, see its slices, merge it into `BASE`, remove it |
| `leha-loop task report <ID> --state <state> --file <report>` | worker | persist evidence and notify the actual coordinator, idempotently |
| `leha-loop task accept <ID>` | boss | verify reviewed SHA is merged, accept and release queued dependencies |
| `leha-loop task recover [--apply]` / `resume <ID>` | boss | inspect/reconcile metadata; explicitly resume only a lost worker in its existing checkout |
| `leha-loop mkworker <branch> <name> <task>` | boss | direct launch, registered with conservative whole-repo ownership |
| `leha-loop babysit <name>` | boss | waits for an agent's turn, recovers from drops, detects blocks |
| `leha-loop send <name> <text>` | boss | messages an agent so babysit waits for the reply |
| `leha-loop review-ok <branch>` | boss | allows a review of exactly the current HEAD |
| `leha-loop review` | worker | starts a fresh Codex reviewer beside itself |
| `leha-loop verdict <branch>` | boss | `APPROVED` / `STALE` / `NONE` for the current HEAD |
| `leha-loop merge [--wait] <branch>` | boss | hands an approved branch to the merger; `--wait` ends with `MERGED` or `NOT MERGED` |
| `leha-loop team-down` / `watch --stop` | boss | stops the merger and dev server / the watchdog when the work is done |
| `leha-loop restart-dev` | boss | restarts the dev server in place |
| `leha-loop cleanup-worker <branch> <name>` | boss | removes worker, reviewer, space, worktree and branch |
| `leha-loop hints [show\|copy\|diff\|reset]` | boss | hints by kind of project, and this project's own edited copies |
| `leha-loop playbook [boss\|tasks\|config]` | anyone | prints the boss's playbook, the task contract or the config template |
| `leha-loop install-skill [--remove] [target]` | you | installs or removes the pointer skill |
| `leha-loop layout` | the tool itself | reads and edits the Herdr app layout, with backups |

## Guardrails

- The boss never writes product code, switches the main checkout or merges.
- Agents never start other agents, except a worker starting its own reviewer after `leha-loop review-ok`.
- Secrets (`.env*`, keys) are never printed, committed or retold.
- Other people's terminals, processes, ports and spaces are left alone.
- Push, OpenSpec archiving, deleting data and touching external systems need your explicit command.

## FAQ

<details>
<summary><b>Why Codex for review instead of another Claude?</b></summary>

A different model catches different mistakes, and a fresh reviewer per round has no memory of defending earlier code. Change `REVIEWER_CMD` if you want something else: any agent program can be the reviewer, the worker or the merger.
</details>

<details>
<summary><b>Why is a feature split into slices?</b></summary>

A big branch gets a big review: findings pile up, each fix uncovers more, and it is unclear which part is at fault. Slices of a few hundred lines are reviewed against their own brief, so a problem is tied to one small branch, and independent slices are built at the same time. Slices merge into the feature's integration branch, so `BASE` never holds a half-built feature.
</details>

<details>
<summary><b>How do I control how finely features are cut?</b></summary>

With `SLICE_DEPTH` in the project's config: `off` does not slice at all, `coarse` makes 2-3 slices along big seams, `normal` is a contract slice, parallel slices and a wiring slice, `fine` is one behaviour per slice. For a single request you can tell the boss otherwise: "do this in one branch" or "cut this finer".
</details>

<details>
<summary><b>Can I use leha-loop in one project only?</b></summary>

Yes, that is the default: `leha-loop install-skill` in the project folder installs the skill there only. In every other project your agent works as usual.
</details>

<details>
<summary><b>Do I need OpenSpec?</b></summary>

No. Without it, workers use plain branches and reviewers check the diff and run the project's tests, linter and build without a spec. The boss offers OpenSpec once and remembers if you decline.
</details>

<details>
<summary><b>What happens if the session crashes or the context is compacted?</b></summary>

Nothing is lost. Run `leha-loop status`: branch phases, ports, reviewers and reviewed SHAs are in `~/.cache/leha-loop/<project>/state.json`. A crashed merger or dev server is recreated by `leha-loop team-up` in its old place in the layout.
</details>

<details>
<summary><b>Can I run it on two repos with the same folder name?</b></summary>

Yes. Set `FB_PROJ` to give one of them a different project name.
</details>

<details>
<summary><b>Windows?</b></summary>

Not supported. macOS and Linux only.
</details>

## Project layout

```text
leha-loop/
├── SKILL.md              # the pointer skill that `install-skill` gives an agent
├── TASKS.md              # the durable task and feature contract
├── AGENTS.md             # for agents changing this repository: build, tests, code map
├── config.example.env    # per-project config template
├── roles/                # the boss's playbook and the other roles, compiled into the binary
├── hints/                # hints by kind of project (web, cli, …), compiled into the binary
├── src/                  # the `leha-loop` CLI (Rust)
├── tests/test_cli.py     # end-to-end tests of the built binary against a fake hc
└── tests/docker/         # the sandbox for trying it with real agents
```

Working files (tasks, `state.json`, review reports, setup logs, layout backups) go to `~/.cache/leha-loop/<project>/`.

## License

[MIT](LICENSE)
