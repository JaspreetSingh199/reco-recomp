# Recoil agent instructions

## Resource-efficient development

- Prefer medium reasoning for routine work; escalate only when evidence warrants it.
- Be frugal with tokens, tool calls and context. Read targeted source sections and filter large logs to relevant errors and context.
- Read NEXT_CHAT_PROMPT.md and runtime/discovery/SHADOW_HANDOFF.md first; prioritize the latest dated evidence over stale checkpoints.
- Reuse established reverse-engineering findings. Prioritize implementation over lengthy explanations.
- Batch related fixes before compiling; run targeted regression tests before expensive full-suite validation.
- Iterate locally through compile, execute, diagnose and repair. Stop on genuine blockers requiring user input; do not retry indefinitely without new evidence.
- Use runtime/tools/recoil_launch.fish for fast experimental probes when appropriate; it builds current source but intentionally skips tests.
- Update both handoff documents after meaningful work. Record exact evidence, changes, validation and remaining blockers concisely.
- Never fabricate successful execution, validation, guest return values or progress. Do not hide failures by altering guest state.

## Repository safeguards

- Work exclusively on work/discovery-shadow. Verify the branch before edits.
- Never touch main. Preserve existing changes and untracked evidence.
- No reset, rebase, force push or destructive cleanup.
- No CI before 2027-01-01. Append [skip ci] to every commit message.
- Use Fish-compatible commands when giving commands to the user.

## Current objective

Boot retail Recoil through the experimental runtime and reach genuine Mission 1 gameplay. Resolve blockers using evidence and correct runtime semantics, not fabricated success responses. Follow the latest handoff for the current technical checkpoint.
