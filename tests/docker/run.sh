#!/bin/bash
# A real team in a disposable Ubuntu container: herdr-core, a Claude Boss, Claude workers, a Codex
# reviewer, and lexa-flow installed from this checkout with `cargo install`, as on a new machine.
# They work on a copy of tests/docker/toy, where the skill is installed for that project only.
# Nothing here touches the host's Herdr core, its terminals or any real project.
#
# usage: tests/docker/run.sh up                 start the container and its core, install lexa-flow, make the toy repo
#        tests/docker/run.sh boss [request.md]  start the Boss on a request (default: request.md here)
#        tests/docker/run.sh sh <command...>    run a command in the container, in the toy repo
#        tests/docker/run.sh screen [name] [n]  an agent's screen (default: boss, 40 lines)
#        tests/docker/run.sh skills             is the boss role offered in the toy project only? (asks a Claude in each project)
#        tests/docker/run.sh result             what the run left behind: git log, tasks, features
#        tests/docker/run.sh down               remove the container and its home (credentials included)
#
# Auth: the container gets a COPY of the host's Claude and Codex access tokens with the refresh
# tokens blanked, so it can work for the tokens' remaining lifetime but can never rotate (and so
# invalidate) the host's login. The copy lives in $BOX/home and is deleted by `down`.
# Models: LEXA_BOSS_MODEL / LEXA_WORKER_MODEL (explicit ids; defaults below).
# LEXA_REVIEWER=claude makes the reviewer a Claude ($LEXA_BOSS_MODEL) instead of Codex.
# LEXA_INSTALL=git installs the pushed version from GitHub (`cargo install --git`) instead of this checkout.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); ROOT=$(cd "$HERE/../.." && pwd)
BOX=${LEXA_SANDBOX_DIR:-$HOME/.cache/lexa-flow-sandbox}
NAME=${LEXA_SANDBOX_NAME:-lexa-sandbox}
BOSS_MODEL=${LEXA_BOSS_MODEL:-claude-opus-5-5}
WORKER_MODEL=${LEXA_WORKER_MODEL:-claude-sonnet-5-5}
TOY=/home/agent/work/toy
OTHER=/home/agent/work/other   # a second project that must not get the boss role
GIT_URL=https://github.com/alexzomai/lexa-flow
inbox() { docker exec -u agent -w "$TOY" "$NAME" "$@"; }
# Remove the sandbox home; anything Docker created there as root is removed through Docker.
wipe() { rm -rf "$BOX" 2>/dev/null || { docker run --rm -u root -v "$BOX:/box" lexa-flow-sandbox:ubuntu sh -c 'rm -rf /box/* /box/.[!.]*' && rm -rf "$BOX"; }; }

case ${1:-} in
up)
  docker build -q -t lexa-flow-sandbox:ubuntu "$HERE" >/dev/null
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  wipe; mkdir -p "$BOX/home"/{.claude,.codex,work}; chmod 700 "$BOX"
  hc_bin=$(readlink -f "$(command -v hc)"); claude_bin=$(readlink -f "$HOME/.local/bin/claude"); codex_bin=$(mise which codex 2>/dev/null || command -v codex)
  # Access tokens only: a blank refresh token fails closed instead of rotating the host's.
  python3 - "$BOX/home" <<'PY'
import json, os, sys
home = sys.argv[1]
def save(path, data):
    with open(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f: json.dump(data, f)
d = json.load(open(os.path.expanduser('~/.claude/.credentials.json')))
d['claudeAiOauth']['refreshToken'] = ''
save(home + '/.claude/.credentials.json', d)
d = json.load(open(os.path.expanduser('~/.codex/auth.json')))
if isinstance(d.get('tokens'), dict): d['tokens']['refresh_token'] = ''
save(home + '/.codex/auth.json', d)
toy = '/home/agent/work/toy'
trusted = {'hasTrustDialogAccepted': True, 'hasCompletedProjectOnboarding': True}
save(home + '/.claude.json', {'hasCompletedOnboarding': True, 'bypassPermissionsModeAccepted': True, 'theme': 'dark',
     'projects': {toy: trusted, '/home/agent/work/other': trusted}})
PY
  cp "$HOME/.codex/models_cache.json" "$BOX/home/.codex/" 2>/dev/null || true
  printf '[projects."%s"]\ntrust_level = "trusted"\n' "$TOY" > "$BOX/home/.codex/config.toml"
  cp -r "$HERE/toy" "$BOX/home/work/toy"; cp "$HERE/request.md" "$BOX/home/work/request.md"
  # The sandbox is the isolation, so agents run without permission prompts and Codex without its own sandbox.
  if [ "${LEXA_REVIEWER:-codex}" = claude ]; then reviewer="REVIEWER_CMD=(claude --model $BOSS_MODEL --dangerously-skip-permissions)"
  else reviewer=$'REVIEWER_CMD=(codex --no-daemon --dangerously-bypass-approvals-and-sandbox)\nREVIEWER_MODEL=latest-sol'; fi
  # The project's lexa-flow files are part of the project: they are committed with it, in .lexa-flow/.
  mkdir -p "$BOX/home/work/toy/.lexa-flow"
  cat > "$BOX/home/work/toy/.lexa-flow/config.env" <<CONF
BASE=main
PREFIX="toy-"
MAX_REVIEW_ROUNDS=3
MAX_PARALLEL_WORKERS=3
SLICE_DEPTH=fine
DEV_CMD=()
WORKER_PORTS=3900-3949
WORKER_CMD=(claude --model $WORKER_MODEL --effort medium --dangerously-skip-permissions)
MERGER_CMD=(claude --model $WORKER_MODEL --effort medium --dangerously-skip-permissions)
$reviewer
COPY=()
CONF
  cat > "$BOX/home/work/toy/.lexa-flow/notes.md" <<'NOTES'
Project notes (toy sandbox):
- OpenSpec: declined. Work with plain branches.
- Checks: `python3 -m unittest discover -s tests -v`. There is no dev server and no UI; "checking live" means running `python3 -m paykit ...`.
- This is a disposable container. There is no human to ask: decide from the request, docs/ and AGENTS.md.
- Never push; there is no remote.
NOTES
  proxy=(); for v in HTTPS_PROXY HTTP_PROXY NO_PROXY https_proxy http_proxy no_proxy ALL_PROXY; do [ -n "${!v:-}" ] && proxy+=(-e "$v"); done
  # Host network: the agents reach their APIs the same way the host does (a local proxy included).
  docker run -d --name "$NAME" --network host "${proxy[@]}" \
    -v "$BOX/home:/home/agent" -v "$hc_bin:/opt/tools/hc:ro" -v "$claude_bin:/opt/tools/claude:ro" -v "$(dirname "$(dirname "$codex_bin")"):/opt/codex:ro" \
    -v "$ROOT:/src/lexa-flow:ro" \
    lexa-flow-sandbox:ubuntu /opt/tools/hc serve >/dev/null
  sleep 1
  # Install the way a user would; the read-only source needs its build directory elsewhere.
  if [ "${LEXA_INSTALL:-path}" = git ]; then from=(--git "$GIT_URL"); else from=(--path /src/lexa-flow); fi
  docker exec -u agent -e CARGO_TARGET_DIR=/home/agent/.cache/lexa-build "$NAME" cargo install -q --locked "${from[@]}"
  docker exec -u agent "$NAME" bash -c "mkdir -p $OTHER && cd $OTHER && git init -q -b main && echo '# another project' > README.md && git add -A && git -c user.name=Sandbox -c user.email=sandbox@example.invalid commit -qm init"
    inbox bash -c 'git init -q -b main && git config user.name "Sandbox" && git config user.email sandbox@example.invalid && git add -A && git commit -qm "paykit: alfa provider" && lf trust >/dev/null && lf install-skill >/dev/null && python3 -m unittest discover -s tests 2>&1 | tail -1'
  inbox hc server status >/dev/null && echo "sandbox $NAME is up: core running, toy repo at $TOY, home in $BOX/home"
  ;;
boss)
  request=${2:-}; [ -z "$request" ] || cp "$request" "$BOX/home/work/request.md"
  inbox hc run --bg --no-parent --keep --name boss --label herdr.space= --cwd "$TOY" \
    claude --model "$BOSS_MODEL" --dangerously-skip-permissions "You are the feature boss for this project: load and follow the lexa-flow skill. The team's tool is \`lf\` (on PATH); the project config and notes already exist. The request from the user is in /home/agent/work/request.md. Read it and carry it out to the end." | head -1
  echo "watch: $0 screen boss | $0 sh lf status"
  ;;
skills)
  # The skill is installed in the toy project only: a Claude there must be offered it, a Claude in the other project must not.
  ask='Look at the skills available to you in this session. Reply with one line only: LEXA-FLOW: YES if a skill named lexa-flow is among them, otherwise LEXA-FLOW: NO.'
  toy=$(docker exec -u agent -w "$TOY" "$NAME" claude -p --model "$WORKER_MODEL" "$ask" 2>&1 | tail -1)
  other=$(docker exec -u agent -w "$OTHER" "$NAME" claude -p --model "$WORKER_MODEL" "$ask" 2>&1 | tail -1)
  echo "toy (skill installed): $toy"; echo "other (no skill):      $other"
  echo "files: $(docker exec -u agent "$NAME" bash -c "ls -d $TOY/.claude/skills/lexa-flow $OTHER/.claude /home/agent/.claude/skills 2>/dev/null | tr '\n' ' '")"
  [[ $toy == *YES* && $other == *NO* ]] && echo "OK: the boss role is offered in the toy project only" || { echo "FAILED: expected YES in toy and NO in other"; exit 1; }
  ;;
sh) shift; inbox "$@" ;;
screen) inbox hc read "${2:-boss}" --lines "${3:-40}" ;;
result)
  inbox bash -c 'echo "== git log main"; git log --oneline --graph -25 main; echo; echo "== branches"; git branch -a; echo; echo "== tasks"; lf task list | grep -E "\"(id|branch|base|state)\"|lines" ; echo; echo "== features"; lf feature list | grep -E "\"(feature|phase|merge)\""; echo; echo "== checks on main"; python3 -m unittest discover -s tests 2>&1 | tail -3; echo; echo "== RESULT.md"; cat /home/agent/work/RESULT.md 2>/dev/null || echo "(not written)"'
  ;;
down)
  docker rm -f "$NAME" >/dev/null 2>&1 || true; wipe; echo "sandbox removed"
  ;;
*) sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; exit 1 ;;
esac
