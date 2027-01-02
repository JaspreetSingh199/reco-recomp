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

### 187D–J standard owner-draw button/static subset

Standard owner-draw button/static templates can use a guest WM_DRAWITEM callback through the existing retained modal canvas. Temporary 48-byte Win32 packet and borrowed clipped DC are cleaned after normal/error returns. Button input/focus/pressed/disabled changes trigger redraw; static controls remain noninteractive. Explicit invalidation is consumed by the modal loop (UpdateWindow delivery is deferred for this subset). Synthetic packet/clip/ownership regression source added. Native execution, retail reachability and owner-drawn list/combo measurement and item handling remain open.

Owner-draw text changes now invalidate the retained client. The standard string-only combo model explicitly rejects owner-draw fixed/variable styles instead of treating arbitrary itemData as a guest string pointer. This does not implement WM_MEASUREITEM or owner-draw list/combo callbacks.

Owner-draw queued WM_PAINT no longer consumes invalidation before the guest draw callback; regression extends the existing borrowed-DC fixture. Latest reported baseline 493/493 at 3ba18239; this change awaits native execution.

187B–C native owner-item measurement: separate bounded opaque DWORD items and dimensions for supported unsorted no-string fixed/variable list/combo controls in native dialog templates. Fixed measurement runs before WM_INITDIALOG; variable insertion reserves an index, measures synchronously, and publishes only after matching ownership and successful mandatory packet release. Reentrant mutations fail while reserved; destruction clears item state. Added state and real i686 callback regression source. Visible modal owner-drawn list/combo admission remains deliberately gated pending item drawing, selection/input and deletion notifications. Native compilation and execution pending; run `fish runtime/tools/native_deps.fish --test owner_ -- --test-threads=1` then full suite. Audit of fetched source subset passed; full repository audit remains pending.

187E/H prerequisite: opaque owner-item selection now supports GETCURSEL/SETCURSEL, rejects mutation during measurement, and preserves selected item identity across insertion. Added fixed-list/variable-combo regression source. Visible drawing, deletion and input remain gated; native execution pending.

187E listbox row drawing: measured row geometry, opaque itemData and selected/focused/disabled flags now feed the existing DRAWITEMSTRUCT and clipped borrowed DC path. Modal draw cache distinguishes item indices; stale row snapshots are revalidated before callbacks. Combo popup, empty-list clearing, deletion and input remain open; visible admission stays gated. Native execution pending.

187E combo selection field: collapsed owner-drawn combo emits ODS_COMBOBOXEDIT with selected item identity/data or the empty item sentinel; uses measured height bounded by client geometry. Packet regression added. Popup, deletion callbacks and visible admission remain open; native execution pending.

187E/H deletion: LB_DELETESTRING/CB_DELETESTRING reserve opaque item identity, synchronously send the 20-byte WM_DELETEITEM packet, free scratch on every return and publish removal only after successful cleanup and ownership revalidation. Selection follows surviving item indices; reentrant mutations reject. State regression added. RESETCONTENT and destruction notifications remain open; native execution pending.

187 reset-content: LB_RESETCONTENT/CB_RESETCONTENT now reuse synchronous deletion transactions, one surviving item at a time from the tail, with bounded iteration, reentrancy rejection and immediate failure propagation. Added reset reservation regression. Notification ordering against retail and native execution remain unverified; destruction-time notifications remain open.

187 destruction subset: normal modal teardown retires surviving owner items synchronously between WM_DESTROY and WM_NCDESTROY, using existing deletion transactions. Error/unwind teardown does not start fresh guest callbacks; mandatory state cleanup remains unconditional. Added descendant-scope regression. Explicit DestroyWindow/modeless teardown notifications and retail ordering remain open; native execution pending.

187 explicit/modeless destruction: native DestroyWindow intercepts windows with registered owner items, preserves suspended-modal and pending-item guards, retires items through synchronous deletion callbacks, then reuses extracted existing provider state cleanup even on unwind. No new window lifecycle provider. Native execution and notification order pending.

187E/J retained owner list canvas: empty/removed rows erase stale pixels before the draw pass. If a guest callback invalidates a prepared list/combo, later item callbacks defer until the next pass validates and rebuilds its rows. Added empty-list and reentrant-invalidation regression source; changed source file below 500 lines, native execution and full size audit pending. Visible admission remains gated; popup/input and retail validation remain open.
