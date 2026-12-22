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

Load the environment file into the current Fish session without printing its contents:

```fish
set -lx RECO_GITHUB_TOKEN (string match -r '^RECO_GITHUB_TOKEN=(.*)$' < ~/.config/reco-agent-bridge/worker.env)[2]
set -lx RECO_GITHUB_REPOSITORY JaspreetSingh199/reco-recomp
set -lx RECO_GITHUB_ALLOWED_AUTHOR JaspreetSingh199
set -lx RECO_WORKSPACE /absolute/path/to/reco-recomp
set -lx RECO_ONCE 1
python3 agent_bridge/worker.py
```

For the initial connectivity probe, no task is required; this only checks that the worker can authenticate, poll the repository, and exit. A later task issue will use the envelope below. (If the token-loading expression does not work with your Fish version, set the variable privately in your shell rather than echoing it.)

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

## Next milestones

1. Add unit tests and a one-shot task dispatch test.
2. Add a systemd user service and operational logging.
3. Add rootless bubblewrap isolation and validate the exact mount/network policy.
4. Add read-only repository investigation tasks.
5. Add controlled build/test execution.
6. Only then integrate OpenCode for model-driven tasks with policy-enforced approvals.
