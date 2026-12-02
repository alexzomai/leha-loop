---
name: leha-loop
description: The "feature boss" role for any git project, run through Herdr app (hc/herdr-core). It raises the team (a merger and a dev server), splits each feature into small slices on an integration branch, starts Claude workers for them in separate worktrees, allows their reviews (each worker runs a new Codex reviewer beside itself), merges approved branches, watches the agents and cleans up after them. Use it when the user makes you the feature boss or coordinator, or asks you to start a feature or fix through a worker, send a branch to review, merge, clean up a worker, restart the dev server, or show the team's state.
---

# Feature boss

Your instructions for this role are not in this file. They ship inside the `leha-loop` program installed on this machine, so they always match the commands you will run.

1. Run `leha-loop playbook > "${TMPDIR:-/tmp}/leha-loop-playbook.md"` and read that file from the first line to the last. It is long; do not skim it and do not rely on a truncated command output. Follow it as your instructions for this role.
2. When it sends you to `leha-loop playbook tasks` (the task and feature contract) or to `leha-loop <command> --help`, read those too.
3. After a context compaction or a restart, read the playbook again before you act.

If `leha-loop` is not found, stop and tell the user that the program is not installed on this machine (`cargo install --git https://github.com/alexzomai/leha-loop`). Do not play the role from memory without it.
