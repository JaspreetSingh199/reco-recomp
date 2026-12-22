# Reco Agent Bridge worker (v0.1)

This is the first, deliberately narrow worker. It polls GitHub over outbound HTTPS and supports only a read-only connectivity probe.

## Current safety boundary

- Does not execute issue text or arbitrary commands.
- Does not invoke OpenCode or Ollama.
- Uses fixed argument-vector subprocess calls; no shell.
- Does not modify repository files, create commits, or push.
- Does not inspect Wine prefixes or game assets.
- Accepts tasks only from the configured GitHub author.
- Requires an exact versioned JSON task envelope.
- A claimed task is not automatically retried after a crash; submit a new task ID instead.

This is not yet the full sandbox. The only supported task is read-only, but the worker process itself is not yet confined by bubblewrap. Do not add write-capable task types until the sandbox and approval policy are implemented and tested.

## Requirements

- CachyOS/Linux
- Python 3.11+ (standard library only)
- Git
- A dedicated GitHub fine-grained token scoped to this repository with Issues: read and write
- A local checkout of `reco-recomp`

## Install in a separate worktree

Keep the existing runtime checkout untouched. From the existing repository root:

```fish
cd ~/Desktop/HW/reco-recomp
git status -sb
git fetch origin infra/reco-agent-bridge
mkdir -p ~/Development
git worktree add --detach ~/Development/reco-agent-bridge origin/infra/reco-agent-bridge
```

The worker code lives in `~/Development/reco-agent-bridge`. For the first read-only probe, `RECO_WORKSPACE` may point to the existing `~/Desktop/HW/reco-recomp` checkout. The worker only reads its Git metadata. Later write-capable work must use a dedicated runtime worktree, never the user's active checkout.

To install the user service after configuring the environment file:

```fish
mkdir -p ~/.config/systemd/user
cp ~/Development/reco-agent-bridge/agent_bridge/reco-agent-bridge.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now reco-agent-bridge.service
systemctl --user status reco-agent-bridge.service
```

The service runs as the current unprivileged user, with a read-only home/system view and private temporary directory. It still needs outbound HTTPS for GitHub polling.

## Configuration

Create a private environment file outside the repository, for example:

`~/.config/reco-agent-bridge/worker.env`

It must contain:

```ini
RECO_GITHUB_TOKEN=github_pat_REPLACE_WITH_YOUR_TOKEN
RECO_GITHUB_REPOSITORY=JaspreetSingh199/reco-recomp
RECO_GITHUB_ALLOWED_AUTHOR=JaspreetSingh199
RECO_WORKSPACE=/absolute/path/to/reco-recomp
RECO_POLL_SECONDS=60
```

Protect it:

```fish
mkdir -p ~/.config/reco-agent-bridge
chmod 700 ~/.config/reco-agent-bridge
chmod 600 ~/.config/reco-agent-bridge/worker.env
```

Do not commit the environment file, paste the token into chat, or include it in reports. Use a fine-grained token limited to this repository and Issues read/write permissions only.

## One-shot local smoke test

For a manual one-shot relay check, enter the token without echoing it:

```fish
read -s -P "GitHub token: " token
set -lx RECO_GITHUB_TOKEN $token
set -lx RECO_GITHUB_REPOSITORY JaspreetSingh199/reco-recomp
set -lx RECO_GITHUB_ALLOWED_AUTHOR JaspreetSingh199
set -lx RECO_WORKSPACE "$HOME/Desktop/HW/reco-recomp"
set -lx RECO_ONCE 1
python3 agent_bridge/worker.py
set -e token
```

This polls once and exits. It does not require a task issue and does not run the connectivity probe unless a valid task is present.

## Read-only Bubblewrap runner (initial sandbox layer)

The separate `agent_bridge/sandbox.py` module builds a fixed Bubblewrap invocation for future read-only repository tasks:

- `--unshare-all` creates a private network namespace (no host network sharing).
- System runtime paths are mounted read-only.
- The selected Git checkout is mounted read-only at `/workspace`.
- A private `/tmp` is provided; the host home directory is not mounted.
- The command must use an absolute executable path and is passed as an argument vector, never through a shell.
- Startup errors and timeouts fail closed.

This remains a command builder/runner library; it is not wired into the GitHub worker and does not launch OpenCode. The operator has now executed it on Bessy and verified: `/usr/bin/id` succeeds; writing under `/workspace` fails with `Read-only file system`; the host checkout remains untouched; `/home/jaspreets` is not visible; `/workspace` is visible; `/proc/net/route` contains no routes; and a TCP connection attempt to `1.1.1.1:53` returns `101` (network unreachable). These are live enforcement checks of the runner on Bessy, not merely argv/unit-test checks. They do not prove the GitHub worker is confined, because the worker has not yet been wired to this runner. The next step is a separately scoped integration design and tests; do not start OpenCode or add write-capable task types yet.

The first sandbox is intentionally read-only. A separate, explicitly approved writable-worktree policy will be required later; do not change this runner to mount a repository read/write.

## Task envelope

A supported issue body must contain exactly one envelope:

```text
<!-- reco-agent-task:v1 -->
{"schema_version":1,"task":"connectivity_probe","task_id":"bessy-probe-0001"}
<!-- /reco-agent-task -->
```

The worker checks the issue author against `RECO_GITHUB_ALLOWED_AUTHOR`, validates the schema and task ID, records a claim comment, runs the fixed probe, and posts a JSON report. Issue text outside the envelope is ignored. Unknown fields or task types are rejected.

## Report contents

- Linux/kernel and architecture
- CPU model and total/available RAM
- Python, Git, Ollama, OpenCode, bubblewrap and NVIDIA driver/GPU command availability
- Configured repository path, current branch, HEAD and dirty status
- Explicit safety assertions for the probe

The probe does not use network access except for the worker's GitHub relay calls. It does not access the Wine prefix.

## Validation status

- Worker syntax compilation and the `agent_bridge` unit-test suite have been run locally by the operator and passed.
- The one-shot GitHub authentication/poll has not yet been run.
- No live task has been dispatched and no Bessy connectivity report has been received.
- The systemd unit is a template; installation and service operation have not yet been verified.

## Next milestones

1. Run the one-shot GitHub poll and verify authentication without dispatching a task.
2. Verify the configured GitHub author login and repository-scoped token permissions.
3. Dispatch one harmless connectivity probe and independently inspect the returned report.
4. Add rootless bubblewrap isolation and validate the exact mount/network policy.
5. Add read-only repository investigation tasks.
6. Add controlled build/test execution.
7. Only then integrate OpenCode for model-driven tasks with policy-enforced approvals.
