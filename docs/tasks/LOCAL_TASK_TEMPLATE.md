# Local task — replace for each assignment

- Objective: ONE concrete regression or compatibility boundary.
- Branch: work/native-x86; expected HEAD: <operator-supplied or verify once>.
- Baseline: <verified command/result, already resolved dependencies, known dirty paths>.
- Target: <test identity, relevant module, or exact debugger evidence>.
- Next action: <first bounded command/inspection>.
- Success: <nonzero matched test and pass or concrete validated result>.
- Constraints: no unrelated edits, no commits/push, no CI or sudo. Preserve architecture/modularization. Read AGENTS.md and docs/workflows/LOCAL.md; fetch other evidence only if needed.
- Stop after successful focused validation or three attempts without new evidence. Do not resume the entire roadmap.
- Checkpoint (replace, under 30 lines): HEAD, task, changed paths, command/result, evidence, attempted approaches, blocker, one next action.
