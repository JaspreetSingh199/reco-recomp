# Active task — validate P2 source repairs

Scope: validate modularized P2; no P1 implementation or new features.

- Verify local branch work/native-x86 and preserve dirty changes once.
- Remote source repairs: RIFF/AVI external-length classification (V-02) and UI group unanchored stack restoration (V-01). See [RESULTS](../validation/RESULTS.md).
- Use `fish runtime/tools/native_deps.fish --test avi:: -- --test-threads=1`.
- Run `fish runtime/tools/native_deps.fish --test unanchored_ui_group_rejection_returns_through_original_stack -- --test-threads=1` and then the isolated `briefing_progress_pair_resizes_and_recomputes_fraction` test with the same helper.
- Run `fish runtime/tools/native_deps.fish --test unanchored_ui_group_accepts_only_supported_capacities -- --test-threads=1` and `fish runtime/tools/native_deps.fish --test command_list_scales_owned_states_anchor_and_row_spacing_together -- --test-threads=1` (three-state group admission repair).
- If all focused tests pass, run the full suite using [COMMANDS](../validation/COMMANDS.md); capture output to a file. Investigate new failures with targeted evidence; stop after three attempts without new evidence.
- No commit/push without owner approval. Report actual test counts, head, target, command and failures in RESULTS; never suppress tests.

Remote P2 tasks may proceed independently where supported by source evidence. Do not mark V-01/V-02 resolved before the local run.
