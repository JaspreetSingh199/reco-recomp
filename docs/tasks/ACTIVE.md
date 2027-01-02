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

## Owner-authorized P1 diagnostics (separate from P2)

After the P2 build/test gate, run the quick diagnostic collector or all nine scenarios. See [P1 diagnostics](../validation/P1_DIAGNOSTICS.md). The collector tests passed in a targeted source fixture; Rust/i686 and live traces require Pauline. Do not mark P1 gameplay work complete from these provider logs.

### P2 hardware crash repair

Core at 0048f717: framebuffer dc669000, 640x480, pitch 1280; fault dc6ff014 is row 480, x10. Retail inclusive bottom clipping at 0048f61f used JBE rather than JB. Signature-guarded startup patch changes only that opcode; synthetic execution regression covers equality and adjacent bounds. Local compilation and gameplay validation pending. Software SIGILL remains separate. P1 remains deferred.

### 185I cleanup hardening

Mandatory bridge cleanup failure cancels pending unwind rather than allowing resume after failed cleanup. Window creation rolls back on cleanup failure. Added callback/window failure regressions; i686 execution pending. 185I remains open until remaining callback cleanup paths are reviewed.

### 185J–185K live register frame integrity

Direct RtlUnwind validates the live PUSHFD/PUSHAD capture and four argument words before settling, then checks that the frame is unchanged after handlers. The existing thunk publishes EAX and restores the other registers/flags. RaiseException publication rejects a non-executable destination even when unchanged and checks the saved ESP word. Synthetic corruption and real-thunk EAX/ECX/EDX/carry restoration regressions added. Changed-file audit and diff whitespace check passed; full audit and native execution pending. Cross-callback nonlocal context restoration remains unsupported; do not mark 185J–185K complete.

### 185L / 186 safety checks

Caller records overlapping TEB stack fields, registrations or the captured thunk frame now fail before mutation. Unwind handlers cannot change unwind flags, exceed the parameter limit or alter TEB stack bounds and still unlink their frame. Propagated requests cannot complete at an ordinary provider return without a live destination capture, even if EIP matches; forwarding through supported callback boundaries remains available. Synthetic rejection tests added. Genuine nonlocal restoration and nested/collided semantics remain open.

### 185I / 189F codec cleanup

Open, close, driver-call completion and replay scratch release retain the pre-callback module identity and quarantine on mandatory cleanup failure. Frame completion also quarantines if scratch release or header restoration fails. Synthetic cleanup-failure admission regression added; native execution pending.

### 187 standard owner-drawn controls

- Button/static: retained modal canvas, clipped borrowed DC and synchronous 48-byte WM_DRAWITEM; text, focus, pressed, disabled and queued WM_PAINT invalidation; modal UpdateWindow delivery deferred.
- Opaque unsorted fixed/variable list/combo: 24-byte MEASUREITEMSTRUCT; reserve/measure/publish; GET/SETCURSEL, deletion/reset and normal teardown transactions; stale ownership and reentrant mutation reject. Collapsed combo selection field emits ODS_COMBOBOXEDIT. Popup remains gated.
- List drawing: measured rows, per-row cache, canvas clearing on removal, and deferral after reentrant invalidation. List input: top-index state, bounded measured hit testing, keyboard Up/Down/Home/End, selection scrolling and LBS_NOTIFY-only selection-change notification. Existing modal host loop routes mouse/keyboard and composites the canvas. Standard modal parser admits only supported opaque child listboxes without native scrollbars; unsupported list styles and owner combos still reject. Source regressions added, native execution pending.
- Local validation: `fish runtime/tools/native_deps.fish --test owner_ -- --test-threads=1`, then `fish runtime/tools/native_deps.fish --test modal_template_admits_only_supported_owner_list_styles -- --test-threads=1`. Test actual focus/notification ordering and rendering with a supported retail-reachable fixture; do not claim reachability from a synthetic template.

### 185/186 SEH search follow-up

Search now snapshots TEB stack limits and rejects changes even where the registration chain still matches; reject a handler-supplied exception parameter count above 15. One-allocation scratch and the search-active flag must be retired on both failure paths. Synthetic native-callback regression source added; native execution pending.

### Small Instant assignments (independent, after verifying HEAD)

1. **187 list viewport lifetime regression — source added in 64d3e16; local execution pending.** File `runtime/src/dispatch_discovery/providers_19_owner_items_tests.rs`. Extend the existing `owner_item_tests` fixture: fixed list, insert four distinct opaque values, set top index 2 (LB_SETTOPINDEX 0x197), insert before top, verify LB_GETTOPINDEX 0x18e follows the same item; delete before top, delete final visible item, reset to empty. Assert indices in range and zero after reset. Cover rejected top index and active measurement/deletion reservation (no state mutation). If a regression fails, repair only `owner_item_message`, `finish_owner_measurement` or `finish_owner_deletion` in `providers_19_owner_items.rs`. No new controls/admission.
2. **187 notification and clip regression — source added in 64d3e16; local execution pending.** File `runtime/src/dispatch_discovery/providers_19_owner_items_tests.rs`. Use `owner_item_test_dialog`, register a fixed list without LBS_NOTIFY, attach an active ModalDialog and visible clipped control. Select via `modal_owner_list_user_select`; assert GETCURSEL changes despite false notification result; same index stays false. Verify `modal_owner_list_hit` rejects clipped edges, hidden/disabled/stale ownership, and measurement/deletion reservations. Compare with an LBS_NOTIFY fixture (true only on changed selection). Do not add notification emission to programmatic SETCURSEL.
3. **185/186 validation.** File `runtime/src/native_memory/bridge/seh/unwind.rs`, regression `native_seh_search_rejects_stack_bound_and_parameter_mutation`. On local i686 run focused `fish runtime/tools/native_deps.fish --test native_seh_search -- --test-threads=1`; preserve evidence for old and new cases. Fix compile errors or straightforward regression failures only; do not implement nonlocal transfers by abandoning host Rust frames.

Acceptance: focused tests pass on Pauline; remote changes are source-only until reported. Keep changed modules under hard caps, commit each source repair with [skip ci] and update the canonical checklist/results. Codec and 190–195 need live evidence; no guessed patches. Combo popup and true nonlocal unwind require a separate design/implementation batch, not mechanical edits.

Instant checkpoint: `owner_list_viewport_lifetime` and `owner_list_notification_and_clipped_input` added in the existing 285-line test module. Run `fish runtime/tools/native_deps.fish --test owner_list_ -- --test-threads=1` and the SEH search command above on Pauline. No native tests or full size audit executed remotely; assignment 3 remains local-validation blocked.
