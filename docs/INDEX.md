# Recoil documentation map

Start with [AGENTS.md](../AGENTS.md), [active task](tasks/ACTIVE.md), and exactly one workflow. This page is navigation only; status and evidence are not duplicated here.

| Need | Canonical location |
|---|---|
| Current phases and next gate | [STATUS](state/STATUS.md) |
| Known failures and evidence gaps | [BLOCKERS](state/BLOCKERS.md) |
| Single current assignment and phase backlogs | [ACTIVE](tasks/ACTIVE.md), [task index](tasks/INDEX.md) |
| Reverse-engineering evidence | [knowledge index](knowledge/INDEX.md) |
| Runtime design and module ownership | [architecture index](architecture/INDEX.md) |
| Build and test commands | [COMMANDS](validation/COMMANDS.md) |
| Actual results, by environment | [RESULTS](validation/RESULTS.md) |
| Workflows and documentation rules | [local](workflows/LOCAL.md), [remote](workflows/REMOTE.md), [maintenance](workflows/DOCUMENTATION.md) |
| Design decisions | [decision index](decisions/INDEX.md) |
| Superseded handoffs and historical evidence | [archive](archive/INDEX.md) |

Local: use `python3 runtime/tools/docs_catalog.py --query camera` to locate tracked documentation by path or heading. Add `--include-archive` only if necessary. Remote agents without a checkout use these direct links and connector file ranges. Existing detailed evidence remains at its original path; indexes point to it, never copy it.
