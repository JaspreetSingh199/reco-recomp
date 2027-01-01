# Active task — V-01: validate and repair isolated briefing regression

Scope: P2 modularized runtime validation; no P1 implementation or new features.
Owner stopped Muse; no autonomous multi-task run is active. This is the proposed next bounded assignment, not permission to start a local agent.

- Verify local branch, HEAD and dirty changes once; preserve pre-existing changes.
- Existing reported failure: native_memory::live::briefing_progress_pair_resizes_and_recomputes_fraction, SIGSEGV; previous debugger EIP=0. Root cause unknown.
- Use the i686 helper, not default cargo or --lib. See [focused command](../validation/COMMANDS.md). Run only the selected test; capture exact result.
- Investigate targeted source and debugger evidence, repair smallest integrated cause, preserve behavior/ABI/performance and tests.
- Success: one matching test executes and passes, with actual evidence. If failure differs, record it rather than guessing. Stop after three attempts without new evidence.
- No commit or push unless owner explicitly authorizes. No unrelated repairs or full suite during this task.
- Update local checkpoint and [RESULTS](../validation/RESULTS.md) with HEAD, commands, output and blocker status. Do not repeat completed checks on resume.

For another assignment replace this file or supply a single operator brief using [template](LOCAL_TASK_TEMPLATE.md). Don't load every backlog.
