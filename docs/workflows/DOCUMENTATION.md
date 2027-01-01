# Documentation policy

1. One mutable owner for every kind of information: [index](../INDEX.md). Legacy active handoffs have been retired and preserved in archive, not maintained as journals.
2. Start with AGENTS.md, ACTIVE.md and exactly one workflow; opt into other material only as needed.
3. Put evidence in the original subsystem leaf or a new focused knowledge document. Each leaf labels verified observations, inference, remaining gaps, source/binary identity and validation. Keep existing stable paths and links; do not duplicate entire source or retail data.
4. Status is implementation and validation separately. Blockers reference evidence. Task state lives in existing phase checklist and active brief. Results live in validation ledger.
5. Active routes target 20–40 lines and stay under 200; research documents target 500. Keep archival evidence out of automatic context; no append-only active handoffs.
6. Use docs_catalog.py to locate tracked docs without loading all contents. Exclude archive normally; query specifically when necessary. It discovers previously unclassified paths as well.
7. When superseding a document, preserve its exact original in archive or Git history and record original paths. Do not move leaf documents blindly; links from source, historical docs and tooling may depend on them.
8. Update canonical files once per meaningful verified result, not every command. The local checkpoint is overwritten, not a new journal; no branch pushes absent owner approval.
