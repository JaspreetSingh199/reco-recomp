# Recoil agent instructions

## Resource-efficient development

- Prefer medium reasoning for routine work; escalate only when evidence warrants it.
- Be frugal with tokens, tool calls and context. Read targeted source sections and filter large logs to relevant errors and context.
- Read NEXT_CHAT_PROMPT.md and runtime/discovery/SHADOW_HANDOFF.md first; prioritize the latest dated evidence over stale checkpoints.
- Reuse established reverse-engineering findings. Prioritize implementation over lengthy explanations.
- Batch related fixes before compiling; run targeted regression tests before expensive full-suite validation.
- Iterate locally through compile, execute, diagnose and repair. Stop on genuine blockers requiring user input; do not retry indefinitely without new evidence.
- Use runtime/tools/play_recoil.fish for native gameplay and --native-probe for headless diagnostics; no Codex.
- Update both handoff documents after meaningful work. Record exact evidence, changes, validation and remaining blockers concisely.
- Never fabricate successful execution, validation, guest return values or progress. Do not hide failures by altering guest state.

## Repository safeguards

- Work exclusively on work/native-x86. Preserve work/discovery-shadow as the interpreter research branch. Verify the branch before edits.
- Never touch main. Preserve existing changes and untracked evidence.
- No reset, rebase, force push or destructive cleanup.
- No CI before 2027-01-01. Append [skip ci] to every commit message.
- Use Fish-compatible commands when giving commands to the user.

## Current objective

Maintain native i686 gameplay via the custom launcher, shared Windows/graphics/input/audio providers, and cooperative scheduler. The interpreter is retired from this branch. Resolve blockers using evidence and correct runtime semantics; do not bypass ownership or bundle retail files. Follow the latest handoff.
