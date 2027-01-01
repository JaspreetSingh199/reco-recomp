# Local agent — bounded task mode

Read root AGENTS.md and the supplied task brief (or [ACTIVE.md](../tasks/ACTIVE.md)) only. Do not automatically load the remote handoff, phase checklists, historical research, or whole modules. Open only evidence explicitly required for the task.

1. Verify branch/HEAD and dirty state once. Preserve unrelated changes; no commit/push unless the owner explicitly instructs it.
2. Start with the stated failure and baseline. Do not repeat dependency checks, audit or full suite simply because context compacted. Recheck only when relevant input changes.
3. Read a targeted source range (typically 40–100 lines), then get concrete debugger or test evidence. Use grep/rg, bounded logs and exact test filters.
4. Make the smallest integrated fix, add or preserve focused regression coverage, and run the isolated test. Stop when the task succeeds; do not select new tasks automatically.
5. If stuck, choose a genuinely different evidence-producing action. After three attempts without new evidence, stop with the exact blocker.
6. Before compaction or stopping, replace the persistent checkpoint with the task, HEAD, changed paths, last command/result, evidence, rejected hypotheses and one next action. Resume from that checkpoint, not from the opening prompt.

Use [COMMANDS.md](../validation/COMMANDS.md) only for needed commands. Never use `cargo test --lib` (runtime is a binary target). Redirect long output to a log, inspect only relevant lines. An exact filter matching zero tests is not a pass.

Operator-owned checkpoint: `~/.local/share/recoil-ai/checkpoints/LOCAL_PROGRESS.md`. Use [LOCAL_TASK_TEMPLATE.md](../tasks/LOCAL_TASK_TEMPLATE.md) to prepare each task. Keep the checkpoint under 30 lines. Local reports are not remote implementation or validation claims.
