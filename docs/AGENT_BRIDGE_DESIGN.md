# Reco Agent Bridge — design and implementation plan

Status: v0.1 read-only worker and unit tests implemented; local syntax compilation and 11 unit tests passed on Bessy; live GitHub relay and connectivity probe completed; the standalone Bubblewrap runner has now passed live filesystem, home-visibility, and network-isolation checks on Bessy. The worker itself is not yet wired into Bubblewrap.

## Goal

Provide an outbound-only bridge between ChatGPT (engineering lead) and a local worker on Bessy (CachyOS/Linux). The worker is responsible for local repository inspection, command execution, tests, reverse-engineering utilities, and returning evidence. ChatGPT remains responsible for architecture, task definition, implementation decisions, and review.

The human operator should not need to copy every command or intermediate log. Human approval remains required for privileged, destructive, network-sensitive, or otherwise high-impact actions.

## Current project constraints

- Repository: `JaspreetSingh199/reco-recomp`
- Working branch at design time: `runtime/v0-bootstrap`
- Bridge implementation branch: `infra/reco-agent-bridge`
- Never access or modify `main`.
- Never push or force-push from the worker.
- Never reset, clean, rebase, or overwrite user changes.
- Never modify the retail Recoil executable, original ISO, or existing Wine prefixes.
- No hosted CI until 2027-01-01.
- Keep the user's Fish shell as the interactive shell; worker internals may use Python subprocess argv arrays.
- Every task must produce an auditable report and preserve command exit codes.

## Architecture

1. **ChatGPT control plane**
   - Defines one bounded task at a time.
   - Supplies task ID, repository, branch, objective, allowed scope, verification criteria, and timeout.
   - Reviews returned evidence and decides the next task.
   - Does not assume a task succeeded merely because it was dispatched.

2. **GitHub relay**
   - Initial transport is the private repository's Issues API over HTTPS.
   - Bessy initiates all connections; no inbound port, public SSH, or exposed Ollama endpoint.
   - Task messages use a versioned, strict JSON schema.
   - Results are posted as a separate report comment/artifact.
   - Worker accepts tasks only from a configured GitHub account and only from the configured repository.
   - Task IDs are idempotent; already completed tasks are not executed again.

3. **Bessy worker**
   - Runs as an unprivileged user.
   - Keeps GitHub polling/commenting in the host-side relay process; the GitHub token is not passed to Bubblewrap.
   - Dispatches `readonly_repo_snapshot` to the fixed Bubblewrap runner; the existing connectivity probe remains unchanged.
   - Polls the relay at a conservative interval.
   - Uses a dedicated checkout/worktree and a dedicated cache/log directory.
   - Validates repository, branch, task type, paths, timeout, and task schema before execution.
   - Does not evaluate issue text as shell code.
   - Uses argument-vector process execution (never shell interpolation) for built-in operations.
   - For model-driven work, invokes the configured local agent only after the sandbox and permission policy are in place.
   - Returns bounded stdout/stderr, exit status, timing, changed-file list, Git status, and a machine-readable summary.

4. **Isolation and permissions**
   - Prefer a rootless bubblewrap (bwrap) sandbox on CachyOS, with a dedicated workspace bind-mounted read/write.
   - Keep home directory, SSH/GPG credentials, browser profiles, personal files, and Wine prefixes outside the sandbox.
   - Network is disabled inside execution by default; enable only for a separately approved research task.
   - Do not pass GitHub tokens or other secrets into the model context or sandbox.
   - Use a narrowly scoped GitHub token stored in a user-owned file with mode 0600 or an OS credential store. Never place it in repository files, logs, prompts, or reports.
   - Worker cannot push, force-push, change protected refs, or access `main`.
   - File modifications are limited to the dedicated worktree. Preserve pre-existing dirty state by refusing to start if the worktree is not clean.

## Task lifecycle

`queued -> claimed -> running -> completed | failed | needs_approval`

- Claiming must be atomic/idempotent enough to prevent duplicate execution.
- A worker restart must not silently rerun a task whose state is uncertain.
- Every state transition is recorded with task ID and timestamp.
- A task exceeding its timeout is terminated and reported.
- An incomplete or malformed task is rejected without execution.

## Initial milestone: safe connectivity probe

The first executable milestone must be deliberately harmless:

- Verify Python, Git, Ollama, OpenCode, and bwrap availability.
- Report OS/kernel, CPU model, RAM, GPU name/VRAM where available, and tool versions.
- Report repository path, current branch, HEAD, and dirty status without modifying anything.
- Do not inspect unrelated home-directory contents.
- Do not run build/test commands or touch game files in this first probe.

The bridge is not considered operational until a real result from Bessy is received and independently checked.

## Follow-on milestones

1. Run the one-shot relay poll and verify GitHub authentication without dispatching a task. (Complete.)
2. Dispatch one harmless connectivity probe and independently verify the report. (Complete.)
3. Implement a read-only Bubblewrap command builder with no host-home mount and a private network namespace. (Complete; library and unit tests added.)
4. Execute harmless commands through Bubblewrap on Bessy and verify namespace, mount, home, network, and write restrictions. (Complete on Bessy: identity command succeeded; `/workspace` write was denied; host checkout stayed untouched; host home was invisible; workspace was visible; route table was empty; TCP connect returned 101/network unreachable.)
5. Integrate the verified read-only sandbox into a dedicated task type; keep the current connectivity probe unchanged. (Complete; 14 tests passed on Bessy.)
6. Add isolated, read-only repository investigation tasks. (Initial fixed `readonly_repo_snapshot` task added and executed locally on Bessy; branch, HEAD, and clean status returned successfully. No issue-supplied argv or parameters.)
7. Design a separate writable-worktree sandbox and approval policy; do not reuse the read-only runner for writes.
8. Add controlled build/test execution.
9. Add model-driven OpenCode tasks with explicit tool permissions and sandboxing.
10. Add patch handoff: worker produces a patch/diff; ChatGPT reviews it; applying changes is a separately authorized action.

## Security notes

- A GitHub issue is untrusted input, not executable authority.
- The worker must authenticate the author and validate a signed/allowlisted task envelope; repository membership alone is not sufficient.
- Do not implement a generic arbitrary-command endpoint.
- Do not let the model choose its own sandbox mounts, environment variables, network policy, or Git permissions.
- The model may propose commands, but the worker's policy layer decides whether they can run.
- Approval gates must be enforced by the worker, not merely described in the prompt.

## Completion criteria

- Bessy can poll without any inbound network exposure.
- A harmless task completes and returns a verifiable report.
- Invalid, replayed, unauthorized, and out-of-scope tasks are rejected.
- The worker cannot access personal files or Wine prefixes from its execution sandbox.
- The worker cannot push or modify `main`.
- A task's output and file changes are auditable.
- No claim of success is made without a returned result and verification evidence.
