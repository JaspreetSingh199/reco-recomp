### P2 batch 145 — skippable cinematic buffered keyboard handling
Retail controller 0x463000 tests skip-enable at +0x10 and calls 0x46fa10 at 0x46301d, then normal input handler 0x471de0 drains remaining events on no reported press. The one-event helper returns zero for a release/modifier, so a queued subsequent press can be swallowed. Preserve original nonblocking behavior at all other callers and original blocking behavior; at verified cinematic return address 0x463022 only, retry when a nonpress event was actually received, stop at empty queue or first nonzero press. On actual skip, call original keyboard drain/reset 0x46f450 (which clears key-state table but not callback pointers), then execute the existing virtual scene cleanup and continuation. This avoids carrying the consumed Escape press into the pause menu. Signature preflight covers caller/control paths and reset routine; exact original interactive native only. Synthetic x86 regression exercises empty queue, release-before-press retry, ordinary caller, blocking caller and success. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu scene_skip_drains_nonpress_events_only_for_scene_caller -- --test-threads=1`. Skippability flags themselves and finale-specific controller admission unchanged; no claim of full movie/audio synchronization. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No compilation or gameplay validation.
 
Current implementation table (validation excluded):
| P2 work package | Status | Remaining implementation |
|---|---|---|
| DirectSound PCM core | Done | — |
| AVI container/index | Done | — |
| AVI metadata/raw reads | Done | — |
| Explicit VFW registration | Done | — |
| Native DriverProc bridge | Done | — |
| VFW open/query/close | Done | — |
| VFW begin/end/frame | Done | — |
| MCI/CD audio | Done | — (retail command subset) |
| Codec dependency resolution | Partial | Complex dialog controls and general nested SEH paths; actual codec admission/attach trace needed to establish remaining behavior |
| Movie presentation/PCM | Partial | Confirm integration of codec outputs and retail presentation; outstanding output/queue lifecycle evidence |
| Movie synchronization/skip | Partial | Audio-master synchronization and finale admission; scoped key skip now implemented |
| Remaining retail fixes | Partial | Difficulty, scroll-off and pickup count fixed; paletted transparency and other verified timing/retail defects outstanding |


### P2 batch 146 — campaign-finale skipping
Verified GRANDPRIZE scene (fmv.zrd) called at 0x42f748–0x42f76f with a zero skip flag at 0x42f75e, in contrast to MISSIONOVER at 0x42f974 which already passes one. The controller at 0x462f50 stores the argument at +0x10; 0x463000 consumes it as the skip-enable flag. After the GRANDPRIZE call returns, the original victory sequence continues to the credits controller; no new content or control flow is required. Change only the one byte on verified original interactive native image, after exact full call-chain bytes and script/archive names are checked. Existing batch 145 skip handling applies. Regression maps synthetic executable/data pages, checks fail before mutation if strings missing, verifies only the exact flag changes and MISSIONOVER is unchanged. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu finale_skip_changes_only_grandprize_controller_flag -- --test-threads=1`. Movie sync/skip remains Partial specifically for audio-master sync and interruption/recovery; finale admission and buffered skip implementation done, validation deferred. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 unchanged 0%. No compilation or gameplay execution.


### P2 batch 147 — partial movie initialization cleanup
Verified original 0x463ef0 controller and inactive destructor: early AVI stream/format/info errors skip allocated stream/header cleanup; null allocations at 0x463f67, 0x4640b3 and 0x46413d are not checked. On explicit verified retail codec runs, initialize stream/HIC fields before publication, bound input format allocation to 40 bytes–1 MiB, guard both header allocations and compressed/decoded buffers, and route early failures through stage-aware release of only initialized fields. Send DECOMPRESS_END only after successful BEGIN, close HIC, free owned allocations, release stream, preserve original AVIFileExit and stack epilogue; inactive controller remains unpublished. Existing ICLocate/BEGIN and decode guards remain. Regression checks exact patch preflight, stack adjustment, END vs no-END cleanup and all six signatures. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_allocation_guards_release_partial_state_and_end_only_after_begin -- --test-threads=1`. No compilation/gameplay execution. P2 remains 8/12 Done (66.7%), four Partial: complex dialog/nested SEH, presentation/PCM lifecycle, audio-master synchronization, and remaining retail bugs. P0 100%, P1 0%.


### P2 batch 148 — movie output and wrapped PCM cursor
Retail 0x464628 used first lock length at ESP+0x14 to advance the cursor after reading the second segment (length ESP+0x10). Use second length in EAX and retain first length in ECX for the existing Unlock ABI. The nonlooping update 0x463709–0x463779 previously presented stale output even on decode failure or EOF. Bound the target before decode, skip presentation on genuine failure, and execute the paired render unlock on the original locked path. The three successful frame epilogues returned the internal next-frame cursor, which wraps to zero after the last decoded frame; all verified callers either test BOOL or ignore it. Return true for successful frames without changing the cursor; elapsed-time EOF ends the nonlooping scene after the final frame. Exact verified retail explicit-codec startup only; generic providers and looping caller behavior preserved. Regression checks seven signatures, branch targets, success vs failure and distinct wrapped lengths. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_output_guards_skip_failed_frames_and_advance_wrapped_second_length -- --test-threads=1`. P2 8/12 Done (66.7%), four Partial (codec controls/SEH, PCM lifecycle, audio-master sync, other retail); P0 100%, P1 0%. No build, tests or gameplay execution.


### P2 batch 149 — optional movie audio initialization failure cleanup
Verified original audio constructor 0x4641a0 and destructor 0x463dd0: failures before active flag +0x130 leave audio stream/header/PCM allocations unreleased, zero dwSampleSize is divided by, and null sound factory return is marked active. Initialize PCM pointer, guard format/PCM allocations, positive sample divisor and sound-object creation; on failure release the initialized sound object if present, owned PCM/format buffers and AVI audio stream, leave video initialization independent and audio inactive. The movie-only sound factory 0x4a3850 now returns via its existing SEH epilogue on failed allocation before constructing locals. No fake audio success. Exact-original explicit-codec activation only; existing successful path preserved. Regression checks nine exact signatures, cleanup suffix and divisor guard. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_guards_leave_unpublished_audio_silent_on_init_failure -- --test-threads=1`. Outstanding: malformed large sample extent/overflow, audio-master clock, complex dialogs/nested SEH and remaining verified retail bugs. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No build/tests/gameplay execution.


### P2 batch 150 — shared palette attachment ownership
Comparative original archive image paths 0x46ddd0/0x46d9ea and reference 0x4c425e/0x4c4a1b: original primary blindly frees existing palette, fallback overwrites it without release or updating palette count. The image destructor at 0x46ecf0 proves palette ownership flag 0x80, external flag 0x10 and independent alpha-mask ownership 0x40. On verified original interactive native image, replace both attachment sites with a bounded ownership-aware attach: release only old nonshared, owned, distinct palette storage, preserve transparency and alpha-mask flags/pointer, clear palette ownership only, set count 256 and publish shared table entry. Null descriptor bypasses attachment. Original loader selection and existing HUD wrappers unchanged. Regression checks both exact sites and ownership/mask instructions. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu palette_attachment_guards_preserve_alpha_flags_and_shared_storage -- --test-threads=1`. Does not claim the separate RGB565 uniform transparency conversion bug or all transparency semantics are fixed. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No compilation/test/gameplay execution.


### P2 batch 151 — two-track CD division guard
Both original mission entry/resume sites 0x42f1ea/0x42f8c0 calculate a random selection using IDIV(track_count-2), which divides by zero when precisely one audio track (track 2) exists. Verified count query 0x4a2930 returns zero when CD audio is unavailable. Preserve original selection for count >2; count=2 yields remainder zero and selects actual track 2 through the existing +2; count<2 skips playback and resumes the existing mission path with correct stack cleanup. No fake tracks, no MCI provider changes. Exact verified original interactive native only. Regression checks both signatures, branch destinations, unchanged larger-disc arithmetic and one-track selection. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu cd_selection_guard_handles_single_audio_track_and_no_audio -- --test-threads=1`. P2 8/12 Done (66.7%), four Partial; P0 100%, P1 0%. No compilation/gameplay execution.


### P2 batch 152 — queue-consumed PCM master clock
Verified cinematic update 0x463704 converts rational wall time; original audio object +0x1d0 owns DirectSound buffer at +0x4c (verified 0x4a3661), with AVI audio rate/scale/length in +0x150/+0x14c/+0x158. Track absolute host frames submitted and each buffer's actual Play start through existing mixer, resetting on Stop/release/restart; subtract SDL queued bytes to exclude unconsumed audio and preexisting queued frames. At verified original explicit codec cinematic conversion, retain original x87 wall-frame computation, then use a startup-only stdcall provider (no public Win32 export) to select a rational video frame based on consumed PCM while live DirectSound audio exists, clamp to previous displayed frame, and fall back to elapsed-time clock for silence, missing/stopped audio, invalid metadata or PCM end. Existing delta replay, frame guards and skip lifecycle apply; looping world movies unchanged. Regression checks queue lead, Play/Stop/release, rational 30000/1001 target, PCM end and exact thunk ABI. Validate `cargo test --manifest-path runtime/Cargo.toml movie_audio_clock_excludes_preexisting_and_queued_frames`, `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_frame_uses_consumed_rational_clock_and_falls_back_at_pcm_end`, `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_clock_thunk_preserves_original_conversion -- --test-threads=1`. No compilation/playback run. SDL device-internal latency and focus/interruption recovery still require validation and, if evidence shows gaps, further changes. P2 8/12 Done (66.7%), four Partial: dependencies, movie presentation/PCM, synchronization/skip (now queue-clock implemented, recovery still incomplete), remaining retail fixes. P0 100%, P1 0%.


### P2 batch 153 — continuous movie clock fallback and recovery
Keep a per-cinematic clock keyed by controller and reset at the original first-frame sentinel. Track the selected frame, wall target and raw consumed audio target; use consumed frame deltas across active audio, wall deltas after audio ends or is unavailable, and rebase on recovery/restart rather than jumping ahead or replaying displayed frames. Silent movies retain the wall clock. Clamp invalid/saturated targets; no new ABI, no changes to looping world movies. Regression covers stalled queue, fallback, resumed audio, counter reset, new scene, silent playback. Movie synchronization/skip source implementation Done, runtime validation deferred. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_sync_clock_recovers_without_jumps_or_replaying_frames -- --test-threads=1`. P2 9/12 Done (75%), three Partial: codec dependencies, movie presentation/PCM lifecycle, remaining retail fixes. P0 100%, P1 0%. No compilation, test execution or gameplay.


### P2 batch 154 — bound retail PCM format and buffer extents
Verified original format calloc at 0x4641f1, ring half-size at 0x464261, whole-stream signed multiplication at 0x464307. Extend existing stage-aware cleanup guards to reject truncated or excessively large format headers, zero or oversized ring halves, halves that do not contain whole AVI samples, and zero/negative/overflowed or oversized whole-stream byte counts before allocation. Match the existing 16 MiB DirectSound secondary-buffer limit (two equal halves at most 8 MiB each). Keep original accepted path and video-only fallback; no fake PCM. Regression extends every-site signature fixture and verifies bound/division/overflow branch instructions. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_guards_leave_unpublished_audio_silent_on_init_failure -- --test-threads=1`. P2 9/12 Done (75%); presentation/PCM, complex codec dependencies and remaining retail fixes still Partial. No compilation or gameplay.


### P2 batch 155 — real Indeo control messages
Supplied Ir50_32.dll dialog 101/107 contains two dropdowns and numeric edit. Verified CB_ADDSTRING (0x143) at codec RVA 0x443eb, CB_SETCURSEL (0x14e) at 0x44600, CB_GETCURSEL (0x147) at 0x4473a, EM_SETSEL (0xb1) at 0x44cf8. Implement bounded per-dialog combo items, synchronous selection/query/reset and edit selection through the shared SendMessageA provider, and remove state on HWND destruction. Preserve fail-closed unsupported messages and ordinary guest window callbacks. Hidden pages can initialize now; visible modal still requires rendering and actual input control integration. Test exercises provider selection, string case, state and destruction. Validate `cargo test --manifest-path runtime/Cargo.toml codec_dialog_combo_and_edit_messages_keep_control_state`. P2 9/12 Done (75%), three Partial. No compilation or gameplay.


### P2 batch 156 — visible Indeo configuration controls
Use supplied codec resource 101 style evidence to admit group boxes (BS_GROUPBOX), auto-checkboxes, dropdown combos (CBS_DROPDOWN), and single-line numeric edits (ES_NUMBER), still rejecting unsupported classes/styles before publishing HWNDs. Render outlines, check state, closed combo and drop list, numeric text and disabled state using the existing modal host; share control state with the providers. Mouse and keyboard update real selections/checks/numeric values and emit BN_CLICKED, CBN_SELCHANGE and EN_CHANGE WM_COMMAND. Escape, cancel, Enter and focus lifecycle retained. Dropdown keyboard navigation reaches all items (visible list capped to 12). Tests cover modal resource admission and numeric/selection state, no build or GUI run. General nested dialogs, custom bitmap paint, arbitrary editable combos and general nested SEH remain explicitly unsupported; admission/attach trace still deferred. Validate `cargo test --manifest-path runtime/Cargo.toml hidden_dialog_template_creates_controls_and_cleans_up` and `cargo test --manifest-path runtime/Cargo.toml codec_dialog_combo_and_edit_messages_keep_control_state`. P2 9/12 Done (75%), three Partial.


### P2 batch 157 — prime both PCM ring halves
Verified original streaming constructor fills only the first half at 0x464284 and marks the second half for the first frame-driven refill. With queued host audio, delayed first frame or short movie audio could expose the unprimed half (including non-silent zero bytes for 8-bit PCM). Initialize the full ring via the existing signature-scoped padded PCM read, retain the half size in controller state, advance initial AVI sample cursor across both halves and set refill state to wait for the first crossing before rewriting the consumed first half. Existing ring bounds and wrapped refill rules remain; whole-clip path unchanged. Tests check all signatures, doubled initial byte extent, doubled initial sample cursor and first-refill flag. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_audio_guards_leave_unpublished_audio_silent_on_init_failure -- --test-threads=1`. Movie presentation/PCM source package Done for verified retail path (decode lifecycle, DIB presentation, PCM read/padding, ring, failure cleanup); codec admission and runtime playback still require validation. P2 10/12 Done (83.3%); codec dependencies and remaining retail fixes Partial. P0 100%, P1 0%. No build/tests/gameplay.


### P2 batch 158 — owned modal nesting
Actual Indeo imports call DialogBoxParamA for configuration resource 101 at RVA 0x400c7 and About resource 103 at 0x4025b. Existing native synchronous modal bridge already supports reentrant guest callbacks; extend shared modal state to suspend the current owner for a directly owned child, bounded to four active modal levels. Restore prior enabled/focus/foreground state and active modal on child cleanup; unrelated nested requests and destruction of suspended owners fail safely. Existing native cleanup/reset rerenders resumed owner, no synthetic confirmation. Extend resource test for nested EndDialog and original parent disabled until outer close. Validate `cargo test --manifest-path runtime/Cargo.toml hidden_dialog_template_creates_controls_and_cleans_up`. Actual Indeo RtlUnwind calls at RVA 0x73507/0x73803 target their real return addresses, supported by targeted unwind, but exception-handler initiated global unwind and nonlocal context transfer still require a safe guest bridge design/trace; not silently stubbed. P2 10/12 Done (83.3%), codec dependencies and remaining retail fixes Partial. No compilation, playback or GUI validation.


### P2 batch 159 — release consumed retail sound snapshots
Verified 0x49fff0 creates owned snapshot lists; 0x4a0500 stops referenced sounds without freeing the list, 0x4a0590 resumes without freeing, 0x4a05f0 releases owned nodes/sentinel/root. Four original stop-and-discard callsites lose the snapshot immediately; two resume sites retain it without releasing or clearing the owner field; mute/unmute 0x4a0670 traverses a newly created temporary snapshot in EBX and drops it at either return. Insert exact-signature, verified original interactive-only cleanup wrappers at those eight sites, preserve stop/resume return values and original mute return/stack, clear the two consumed owner fields, leave 0x4155df (already releases) and long-lived snapshots untouched. Source regression checks distinct calls, null guard, owner field, destructor and epilogue. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sound_snapshot_cleanup_only_releases_consumed_lists -- --test-threads=1`. P2 10/12 Done (83.3%), codec dependencies and remaining retail fixes Partial. No local compilation/gameplay.


### P2 batch 160 — DirectSound menu-resume logarithmic gain
Verified original snapshot saves linear slider at list sentinel +0x10 (0x4a0074/0x4a009d). Resume 0x4a059b subtracts linear slider values; 0x4a04d1 multiplies the difference by 10000, 0x4a040e adds it to the logarithmic DirectSound volume. Supplied reference independently recomputes multiplicative gain (0x4f3bb0), confirming mismatch. On the verified retail DS mode only, calculate the difference between original gain helper 0x49f9a0 applied to current and saved slider values, convert to the original resume delta units, preserve legacy non-DS path and bound resulting DirectSound argument to valid [-10000,0]. No backend volume changes. Original snapshots lack recoverable pre-mute per-source gain where already saturated; a zero-slider transition cannot restore that lost information exactly. Regression checks both conversion calls, DS-only branch, legacy instructions and clamps. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sound_resume_gain_uses_log_delta_and_bounded_directsound_volume -- --test-threads=1`. P2 10/12 Done (83.3%), remaining retail fixes and codec dependency behavior Partial. No compilation/playback.


### P2 batch 161 — return ordinary file I/O errors to retail
Shared CRT fread/fwrite no longer abort guest dispatch on host I/O errors; report complete items, preserve error/EOF distinction, avoid zero-size guest accesses and retry interrupted transfers. Win32 ReadFile/WriteFile initialize output counts, report ordinary access/handle/read/write errors as FALSE and set last_error (including disk-full on Linux). fclose reports flush failure. This is an independently verified provider defect relevant to retail save failure paths, not a claim that retail save dialogs now report every warning. Regression uses /dev/full to exercise actual dispatch without writing retail data. Deferred: cargo test --manifest-path runtime/Cargo.toml retail_file_io_errors_return_guest_failure_without_dispatch_abort. P2 10/12 Done (83.3%), codec dependencies and remaining retail fixes Partial.


### P2 batch 162 — admit actual codec pointer probes safely
The supplied Indeo import inventory includes IsBadReadPtr, IsBadWritePtr and IsBadCodePtr. They were registered shared stubs but missing from native admission, causing unresolved imports before codec attach. Native implementation now probes the existing LiveMemory mapped extent and page permissions without reads, writes or allocation; zero-sized data ranges succeed, null/overflow/invalid ranges fail, executable probes distinguish RW allocations from RX images/thunks. Shared interpreter behavior is unchanged. Native regression binds all three names and checks bounds, overflow, permissions and no mutation. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_codec_pointer_probes_check_guest_permissions_without_mutation -- --test-threads=1`. Codec normal static import path advanced; exception-handler initiated nonlocal unwind remains unsupported. P2 10/12 Done (83.3%).


### P2 batch 163 — restore muted retail asset/save warnings
Original 0x404e80 is an immediate RET, with 430 direct callers, including GameZ/save write failures (e.g. 0x454493). Verified original interactive image only: signature-check the stub and redirect to a wrapper preserving general registers, flags and cdecl stack, pass original argument frame to a checked guest formatter. Output category, source, line and message to runtime log, fall back to literal format for unsupported varargs and never abort on malformed warning. No modal pause or alteration of game return behavior. Regression checks formatting, fallback and overflow. Validate `cargo test --manifest-path runtime/Cargo.toml retail_warning_formats_checked_guest_varargs_and_falls_back`. P2 10/12 Done (83.3%); remaining retail-specific behavior and exceptional codec unwind Partial.


### P2 batch 164 — complete static codec admission regression and current phase table
Source inventory: 180 distinct named imports across the supplied PE32 Indeo/Cinepak DLLs; add a regression using the actual native registry initialization and admission predicate for every import identity. The pointer probes were the concrete missing approval found in the static review. Retain interactive feature gating for movie clock installation. No binary/code/resources bundled.

Current implementation status (supersedes older tables; verification is separate):
| P2 package | Implementation | Remaining |
|---|---|---|
| DirectSound PCM core | Done | Local validation |
| AVI container/index | Done | Local validation |
| AVI metadata/raw reads | Done | Local validation |
| Explicit VFW registration | Done | Local validation |
| Native DriverProc bridge | Done | Local validation |
| VFW open/query/close | Done | Local validation |
| VFW begin/end/frame | Done | Local validation |
| MCI/CD audio | Done | Local validation with owned tracks |
| Codec dependency resolution | Partial | Handler-initiated global unwind/nonlocal context transfer through live native SEH bridge; custom GDI dialog drawing outside supported templates |
| Movie presentation/PCM | Done | Local validation with owned codecs |
| Movie synchronization/skip | Done | Local validation |
| Remaining retail fixes | Partial | RGB565 uniform paletted alpha path lacks verified routine mapping; remaining exact pre-mute source gain and unverified changelog-specific routines |
P0 100%; P1 0% (unchanged/out of scope); P2 10/12 = 83.3% implemented, 2 Partial. Do not count deferred tests as incomplete implementation. No compilation or gameplay executed.
Fish validation:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_supplied_codec_static_imports_are_admitted -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_codec_pointer_probes_check_guest_permissions_without_mutation -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu movie_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml retail_file_io_errors_return_guest_failure_without_dispatch_abort
cargo test --manifest-path runtime/Cargo.toml retail_warning_formats_checked_guest_varargs_and_falls_back
env RECOIL_CD_AUDIO_DIR=/path/to/owned/tracks fish runtime/tools/play_recoil.fish --frontend --hardware --codec /path/to/Ir50_32.dll IV50 --codec /path/to/iccvid.dll cvid
```



### P2 batch 165 — PCM playback epoch cleanup

Source commit `7a18465cf18e1f59c0352eda14e765b4591200d0`: retire playback clock entries when one-shot buffers naturally finish, retaining active looping clocks. Added `directsound_natural_completion_retires_only_finished_playback_epochs`. Compilation and tests deferred. This is a source-only cleanup, not the retail saturated pre-mute gain fix. RGB565 and exact gain restoration still require verified retail disassembly; P2 remains 10/12 (83.3%). Next: verified retail gain snapshot layout or actionable codec dialog/SEH work. Preserve user-supplied assets policy and existing architecture.


### P2 batch 166 — host audio failure cleanup

Source commit `61e9e92a79aed0aecd021df6368aace44dc9cc8e`. Host queue failure now stops buffers, clears playback epochs and fails CD transport through a shared cleanup method. Synthetic regression checks clock retirement and PCM storage retention. Tests deferred. Retail executable inspection unavailable in this session (container ClientError); exact pre-mute gain and RGB565 fixes remain open. P2 10/12 implementation packages (83.3%), unchanged. Next actionable codec dependency or verified retail fix.


### P2 batch 167A — paint context ownership

Source commit `1bd321eda9a0a43a796707084fd46f02c42f5d11`. BeginPaint writes a complete initialized PAINTSTRUCT before publishing a DC; EndPaint rejects null, stale and wrong-window contexts instead of removing an arbitrary DC. Added `dialog_end_paint_requires_matching_window_and_context`. Compilation/tests deferred. Custom GDI drawing and redraw integration remain open; P2 10/12 (83.3%). Next 167B: inspect existing GDI drawing target and modal presentation integration. No retail assets bundled.


### P2 batch 167B — window-owned GDI context cleanup

Source commit `a60d14005712075585a7472a49b2bbe8e84b380a`. Shared window destruction retires owned window DCs and paint contexts while preserving unrelated and memory DCs. Added `dialog_destroy_retires_owned_window_dcs_only`. This is lifecycle groundwork, not custom drawing completion. Next split: modal drawing target, coordinate clipping, text raster integration, redraw callbacks, regression review. P2 10/12 (83.3%). Compilation and tests deferred; no retail assets bundled.

### P2 batch 167B.2–B.4 — isolated modal GDI client drawing

Window DCs belonging to live modal roots and direct controls (including suspended owners) use bounded retained BGRA client layers, not the game primary. Existing DrawTextA raster and memory-bitmap SRCCOPY destination path share the layer; host scales and clips it to the panel/control and displays untouched pixels transparently. DestroyWindow retires the layer. Added dialog_modal_canvas_text_blit_and_composition_are_isolated. This is not arbitrary owner-draw support or full Win32 GDI; next integrate paint/redraw callbacks and DC lifecycle, then assess additional codec APIs and verified retail fixes. P0 100%; P1 0%; P2 10/12 (83.3%), unchanged: codec dependencies and retail fixes Partial. Compilation/tests deferred; cargo test --manifest-path runtime/Cargo.toml dialog_modal_canvas. User supplies legitimately acquired installation; no retail assets bundled or ownership bypass.

### P2 batch 167C–D — modal invalidate/paint dispatch and DC lifetime

Initial root WM_PAINT is queued; InvalidateRect coalesces clipped client dirty bounds and erase requests. UpdateWindow delivers pending modal paint synchronously through existing native GuestCallSequence. Modal loop dispatches child WM_PAINT to subclass procedures and handles standard host-drawn controls without invoking their synthetic default code. BeginPaint validates the pending region only after writing PAINTSTRUCT, clears only the requested retained region, and clips subsequent text and SRCCOPY to its paint DC. EndPaint and destruction retire clip/brush state; ReleaseDC cannot retire a paint DC. Added dialog_modal_invalidation_coalesces_and_erase_is_clipped. Dirty region is a bounding rectangle, not a full Win32 HRGN; standard control rendering remains host-owned. Compilation/runtime validation deferred. Validate cargo test --manifest-path runtime/Cargo.toml dialog_modal; test nested codec About/configuration on owned codecs. P2 remains 10/12 (83.3%); remaining codec nonlocal unwind, custom drawing APIs beyond DrawTextA/SRCCOPY and retail evidence-specific fixes remain Partial. No bundled retail assets or ownership bypass.

### P2 batch 168 — custom bitmap resource bounds and modal source clipping

Shared LoadBitmapA validates BI_RGB header, plane count, signed height, bounded geometry, palette extent/index and pitched rows before guest allocation; malformed resources return null/ERROR_INVALID_DATA. Existing 1/4/8/16/24/32bpp decode retains valid pixel semantics. Modal SRCCOPY skips out-of-range source samples rather than extending edge pixels; regular primary path unchanged. Added dialog_bitmap_resource_rejects_malformed_geometry_and_palette and an out-of-range source assertion in the modal composition regression. No build/tests run. P2 10/12 (83.3%); arbitrary unsupported owner-draw APIs, handler-initiated nonlocal SEH unwind, exact retail saturated source gain and uniform paletted RGB565 remain open. No copied retail resources or binaries.

### P2 batch 169 — native SEH search scratch and continuation checks

Use one owned scratch allocation for exception record, x86 CONTEXT and dispatcher slot. Set search-active only after successful setup, clear it and release scratch on all ordinary success/error returns. Reset dispatcher slot before each handler, reject stale TEB/registration-chain continuation and malformed context length before allocation. Regression native_seh_search_releases_scratch_and_resets_state_on_all_return_paths captures the real synthetic handler scratch pointer and checks it was freed after both success and unhandled failure. No nonlocal control transfer implemented: abandoning active Rust bridge frames would need a dedicated safe transfer design and actual handler trace. Existing return-address targeted RtlUnwind remains. Local static inspection of supplied original SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0 confirms source volume field +0x24 receives converted gain at 0x49fc21 and 0x4a122a; 0x4a1216 multiplies source by global slider before conversion. Once saturated, exact original linear source gain cannot be inferred from that field. Need verified source-gain provenance/voice lifetime across creation, setter and resume before restoring zero-slider transitions. Uniform-paletted RGB565 routine mapping still unverified. P2 10/12 (83.3%), two Partial; no build, test or gameplay execution, no bundled retail binaries/assets or ownership bypass.

### P2 checkpoint — batch 170 static integration review and evidence gates

Verified branch source commits (all [skip ci]):
- 5d2ea0411ebc5ee4c0f17ff62b03ae9f409abfc3: modal client target, DrawTextA, clipped composition, bitmap SRCCOPY.
- dd4b53868d5428f46f9552a4c87b601bda3a1168: paint invalidation, callbacks, brush/DC cleanup.
- 8bf810f380cea42ba82b5e3cb8d979ab86dc0eaf: bitmap resource validation/source clipping.
- bf02f5093b9411ab1ca9a3b2448cee85031cddd2: native SEH scratch lifetime/continuation checks.

| P2 package | Implementation | Remaining |
|---|---|---|
| DirectSound PCM core | Done | Local validation |
| AVI container/index | Done | Local validation |
| AVI metadata/raw reads | Done | Local validation |
| Explicit VFW registration | Done | Local validation |
| Native DriverProc bridge | Done | Local validation |
| VFW open/query/close | Done | Local validation |
| VFW begin/end/frame | Done | Local validation |
| MCI/CD audio | Done | Local validation with owned tracks |
| Codec dependency resolution | Partial | Targeted RtlUnwind and modal drawing implemented within stated scope; live handler-initiated nonlocal transfer needs safe bridge design and trace; additional owner-draw APIs need actual call evidence |
| Movie presentation/PCM | Done | Local validation with owned codecs |
| Movie synchronization/skip | Done | Local validation |
| Remaining retail fixes | Partial | Source gain capture/recompute implemented for verified DirectSound paths (local validation pending); uniform paletted RGB565 palette-index defect corrected (local validation pending); other unverified changelog behavior |
P0 100%, P1 0%, P2 10/12 (83.3%). Tests are deferred, not counted as incomplete implementation. The two partial packages remain genuinely incomplete.

Read-only supplied retail original has recorded hash 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0, stripped symbol table. Original play paths 0x49fd29..0x49fd43 and 0x49fd80..0x49fd97 compute product with global slider and per-call source multiplier before the 0x49fa10 conversion/voice choice; 0x49fc21 stores only converted result on selected voice. Setter 0x4a1216..0x4a122a overwrites it with converted product too. Need trace or verified complete voice provenance (including reused duplicates) before adding a base-gain cache. The archive's two Recoil executables both hash to 46dc73ecde67e2592919fabc52445cf7add834674afcedbe85f2b1905f5ca1de, not the previously recorded comparative reference ac892709695641e39880e045be31e6e7a48a92bf7bde5332ccdba1ac85e6d57b; do not apply reference addresses to the original. No verified uniform-alpha mapping from the present original. Nonlocal SEH would abandon Rust host frames; do not remove current search/target-IP guards without designing and validating a safe transfer boundary. Need actual codec/retail traces to choose additional owner-draw APIs, not broad speculative stubs.

Local Fish validation (no CI):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu dialog_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu draw_text_a_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_seh_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_targeted_unwind -- --test-threads=1
```
Use existing 32-bit interactive feature/dependency environment for codec dialog and movie validation. Verify real config and nested About, redraw/close, original gameplay regression and absence of primary surface damage. No compilation/gameplay ran here; user supplies legitimately acquired installed game and codecs. No retail assets, binaries or ownership bypass; respect licensing. Never touch main or work/discovery-shadow.


### Batch 171 — Source gain provenance and saturated slider recovery

At the two verified retail play call sites, retain the original source and per-call multiplier before guest selection, then associate them with the returned voice and live DirectSound buffer. The verified volume setter replaces the source operands; final buffer Release removes provenance; duplicates do not inherit stale voice state. The resume thunk uses the current slider and original retail volume conversion, including recovery after the slider was zero or the old volume saturated. Missing or invalid provenance retains the bounded delta fallback. The product uses f64 intermediates with a final f32 conversion, not a claim of bit-exact guest x87 multiplication. Hook signatures and original stdcall cleanup are retained; only the hash-gated retail interactive path is affected. Regression checks cover saturation, zero, setter replacement, voice mismatch, duplicate isolation, release and thunk ABI bytes. Native gameplay and compilation remain unvalidated; run `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu retail_source_gain` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sound_resume_gain` locally, then exercise slider zero/full and overlapping voices across pause/resume. P2 remains 83.3% (10/12): unverified retail changes, nonlocal SEH transfer and owner-draw trace evidence are unresolved. Existing providers and installation requirements remain unchanged.


### Batch 172 — RGB565 paletted uniform-transparency fix

Read-only inspection of the hash-gated original located both keyed indexed uniform-alpha dispatch variants at 0x49c020/0x49c230 (selected through 0x4901d3/0x49024b). In each partial-alpha branch the original discards AX (source index), sign-extends destination RGB565 to EDI and indexes the source palette with EDI, allowing an out-of-bounds palette read. The opaque branch demonstrably indexes by the actual texel. Exact byte-pattern scan found just those two defective lookup sequences in the original .text. In-place, length-preserving changes at 0x49c070/0x49c280 zero-extend source texel into EAX, and 0x49c0a2/0x49c2b2 read the palette with that index while retaining the destination in EDI/ECX. Preflight all four original signatures before a single page protection change; no per-pixel host call, no extra allocations, no modification to disk executable or other rendering paths. Existing key, alpha threshold, blend math and software/hardware architecture unchanged. Synthetic x86 regression exercises installed instruction pairs with palette indices 7/255 and destination colors including 0xffff and rejects missing signatures without partial mutation. Source-only; run `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu paletted_uniform_alpha_uses_texel_not_destination_for_rgb565 -- --test-threads=1` and validate original software rendering locally. P2 retains 10/12 (83.3%) pending remaining unverified retail changelog/timing behavior and codec exception-transfer/owner-draw evidence; both previously mapped gain and palette defects now have integrated fixes. No reference executable required for this defect; no retail binaries/assets bundled.


### Batch 173 — Codec GDI system-palette compatibility

The supplied codec's recorded static import inventory explicitly includes GDI32 GetSystemPaletteEntries. The existing implementation falsely reported success and wrote black entries regardless of HDC, requested start or actual display format. Route it through the live shared DirectDraw indexed primary palette, return count for NULL output, clip reads to the existing 256-entry table, reject invalid DC/lost primary/true-color or missing palette without mutating guest output, and reflect available palette in SIZEPALETTE/RC_PALETTE. No synthetic palette or unrelated texture palette. Synthetic codec_system_palette_entries_use_live_primary_and_requested_range checks invalid DC, true-color/no-primary, size query, clipped range, output sentinel and live palette edit. Compilation/tests deferred. Existing GDI provider, modal layers and native rendering architecture retained. Validate `cargo test --manifest-path runtime/Cargo.toml codec_system_palette_entries_use_live_primary_and_requested_range`. Static import inventory still does not prove arbitrary owner-draw calls or exceptional nonlocal SEH; no additional speculative GDI stubs. P2 remains 10/12 (83.3%) with codec dependency and unverified retail-specific changelog packages Partial. Batch 171 source commit 102024b16f541253b30df479569cd593c92906b3; batch 172 source commit 99a77c2889206a5c8a694dc1e2c2f5487664065e; both verified pushed to work/native-x86. No bundled retail assets, ownership bypass, CI or compilation.


### Batch 174 — Codec GetObjectA metadata and bounded writes

GetObjectA is another actual codec GDI import. Shared metadata provider now reports required size on NULL output; serializes supported BITMAP, LOGFONTA and LOGBRUSH objects; returns failure for unknown/unsupported handles and undersized buffers without writing fabricated zeros or partial structures. Preserve existing bitmap backing address and font semantics. Regression codec_gdi_get_object_reports_real_layout_and_rejects_invalid_handles covers size query, malformed/unsupported handles, output sentinel, real bitmap geometry and solid/null brushes. Local compilation and test deferred: `cargo test --manifest-path runtime/Cargo.toml codec_gdi_get_object_reports_real_layout_and_rejects_invalid_handles`. Batch 173 verified pushed source commit ab12db80dbee7a5c5814b8bb4aa2bdddd025c9ec. P2 remains 10/12 (83.3%) pending nonlocal exception transfer with runtime trace, owner-draw behavior beyond statically recorded calls, and unverified retail timing/changelog behavior. No changes to other branches or retail binaries/assets.


### Batch 175 — Checked same-stack SEH continuation

ContinueExecution previously rejected every change to the captured x86 CONTEXT. Accept edits to the seven captured integer registers, executable return EIP and arithmetic status flags only; require unchanged ESP, segments, context flags, other state, active TEB and SEH chain. Publish the validated saved-register image and return address into the original exception thunk only after the Rust search callback returns normally and scratch storage is freed. Preserve the ignored PUSHAD ESP slot, original RET 16 cleanup and reject stale saved register frames/noncontinuable exceptions without publishing changes. Regression native_seh_resume_publishes_only_checked_same_stack_registers uses a synthetic cdecl handler and checks accepted EAX/EIP/CF, rejected ESP/segment/flag/nonexecuting-IP/context changes, unchanged registration and noncontinuable exception. Not arbitrary stack-changing nonlocal unwind, collided unwind, context segment/x87 restoration, or a claim of actual codec recovery. Local validation: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu native_seh_resume_publishes_only_checked_same_stack_registers -- --test-threads=1. P2 remains 10/12 (83.3%) because handler-initiated stack-changing transfers and other evidence-dependent retail/codec behavior remain open. Batch 174 verified HEAD ceda1df54be952a4edbad7bb5a0aeff4f9833dad. No compilation, gameplay, CI, assets or ownership bypass.


### Batch 176 — Codec modal MoveWindow/SetWindowPos redraw geometry

Both are recorded codec imports. MoveWindow previously posted WM_PAINT with no modal dirty region, so BeginPaint returned an empty rectangle. Connect the repaint option to the existing modal invalidation and synchronous guest callback; SetWindowPos reconciles client geometry, queued invalidation, retained canvas contents and active paint clipping, honors modal SWP_NOREDRAW and show/hide, rejects negative/overflow geometry. Resize retains overlapping client pixels in the existing bounded compositor (new pixels transparent); requested repaint invalidates the new client. Existing nonmodal paint notification path and provider architecture retained. Regression codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback checks clipped dirty regions, no-redraw retention, real synchronous callback, BeginPaint/EndPaint and geometry overflow. Full Win32 position-change notification/z-order behavior not implied. Local validation: cargo test --manifest-path runtime/Cargo.toml codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback. Batch 175 source commit 81d29568e5f978b42ffa7a0d85b80559b77ec472. P2 stays 10/12 (83.3%) because arbitrary nonlocal unwind and evidence-dependent retail/codec behavior remain Partial; no test run, compilation, CI or asset redistribution.


### Batch 177 — Verified retail simulation tick precision

Original GetTickCount wrapper at 0x4a59d0 feeds clock reset 0x4a5670 and update 0x4a56d0. The previous absolute time at 0x4e2fb0 is stored as f32, then subtracted from the newer x87 absolute timestamp, causing quantization/cancellation and incorrect deltas as uptime increases. Direct reference scan finds only reset store, update subtraction and final store. Preserve the private word as raw u32 milliseconds, subtract modulo 2^32 before original 0.001f32 x87 conversion, leave public absolute/current, scaled, accumulated and capped fields and existing zero delta behavior intact. Hash-gated interactive native patch validates all three sites, timer call signatures and data before enabling writes; no extra provider calls or frame-rate changes. Synthetic x86 regression simulation_tick_delta_retains_milliseconds_and_wraps_without_fake_time exercises identical ticks, 16ms, 1ms at 4 billion ticks and wraparound. Local validation: cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu simulation_tick_delta_retains_milliseconds_and_wraps_without_fake_time -- --test-threads=1. No claim of correcting all guest physics or accumulated-float consumers. Batch 176 source commit 91f6c846912416743b5ea6d7645129dc117ac70f. P2 10/12 (83.3%) until remaining changelog-specific behavior and exceptional codec control transfer are resolved; no build, tests, gameplay or CI performed.


### Batch 178 — Codec window-long identity and stale HWND rejection

Recorded codec GetWindowLongA/SetWindowLongA imports now share GWL_ID with existing dialog control identity, including GetDlgCtrlID/GetDlgItem, rather than a disconnected slot. Both reject unknown HWND with ERROR_INVALID_WINDOW_HANDLE; SetWindowLongA can no longer resurrect removed windows by inserting a procedure. Existing valid procedure/style/user-data slots retained. Regression codec_window_long_control_id_matches_dialog_lookup covers reassignment and stale handle, and existing subclass fixture now registers a live window. Local validation: cargo test --manifest-path runtime/Cargo.toml codec_window_long_control_id_matches_dialog_lookup. Batch 177 source commit 62c82cb1539034af49d6082c9ce5875af78a802d. Supplied changelog confirms vehicle movement on zero/short delta as separate from absolute timestamp precision, plus other gameplay-specific issues (destroyed-vehicle mine triggers, turret effect/aim, HOVER state and silent warnings); those require verified mapping and a behavioral fixture before changing native simulation or mission data. Existing guarded division at 0x44ad06 is not evidence of the unguarded movement path. P2 remains 10/12 (83.3%); arbitrary nonlocal unwind and codec call sequences need actual codec evidence/bridge design; no compilation/tests/gameplay/CI run.


### Batch 179 — Codec GetDC/ReleaseDC ownership

The recorded codec imports GetDC and ReleaseDC now distinguish acquired window/screen contexts from compatible memory DCs. GetDC accepts the existing desktop pseudo-window and NULL screen target. ReleaseDC rejects stale/unknown handles, brushes/bitmaps, mismatched owners, memory DCs, BeginPaint contexts and DirectDraw staging contexts without deleting anything; matching window/screen contexts and their selected brush tracking are retired normally. Expanded mfc_system_colors_and_desktop_dc_are_available regression verifies screen/desktop, wrong-owner, duplicate release, invalid object and memory DC lifetime. Local validation: cargo test --manifest-path runtime/Cargo.toml mfc_system_colors_and_desktop_dc_are_available. Batch 178 source commit e83d5723263acfa6a031feb23b10e379a4ca33c4. No compilation or gameplay run. P2 remains 10/12 (83.3%); no broad unsupported codec behavior claimed.


### Batch 180 — Codec desktop rectangle routing

GetDesktopWindow/GetWindowRect/GetClientRect are recorded codec imports. The desktop pseudo-window now reports the existing logical guest display rectangle with origin zero and bounded nonzero dimensions, not a failed lookup into regular HWND storage. Parent-origin walks can terminate at the desktop; no host-monitor geometry or fabricated HWND is inserted. Regression codec_desktop_geometry_uses_guest_display_dimensions checks 640x480 and 1920x1080, child coordinates and invalid-size output preservation. Local validation: cargo test --manifest-path runtime/Cargo.toml codec_desktop_geometry_uses_guest_display_dimensions. Batch 179 source commit ee99790ad61d429b4e7a0cd33e521decc8a3690f. No compilation or runtime validation.

#### P2 checkpoint after batch 180

| Package | Implementation | Remaining evidence gate |
|---|---|---|
| DirectSound PCM core | Done | Local validation |
| AVI container/index | Done | Local validation |
| AVI metadata/raw reads | Done | Local validation |
| Explicit VFW registration | Done | Local validation |
| Native DriverProc bridge | Done | Local validation |
| VFW open/query/close | Done | Local validation |
| VFW begin/end/frame | Done | Local validation |
| MCI/CD audio | Done | Local validation |
| Codec dependency resolution | Partial | All recorded static import names admitted; handler-initiated stack-changing SEH requires exact live handler/target/stack trace and safe host-frame transfer; further owner-draw behavior requires actual callback/operation evidence |
| Movie presentation/PCM | Done | Local validation |
| Movie synchronization/skip | Done | Local validation |
| Remaining retail fixes | Partial | Raw tick precision fixed; zero/short-delta vehicle physics consumer not mapped; other historical gameplay-specific changes lack confirmed source mapping and behavioral fixtures |

P0 100%, P1 0%, P2 10/12 (83.3%). Batches 175–180 only on work/native-x86. Supplied retail PE disassembly has many direct delta consumers, including guarded division at 0x44ad06; this does not establish which update advances vehicles on zero elapsed time. Do not clamp/fabricate time or skip entire guest frames. Supplied changelog explicitly separates movement, long-uptime precision, proximity mine active state, turret aim/effects, HOVER transitions and silent warnings; a changelog symptom isn't a verified instruction mapping. Need local original-game traces/repro fixtures of these states (vehicle update caller with tick/delta/position, entity state and relevant call stacks) before patching the simulation. Supplied tar archives were checked for named Indeo/Cinepak DLLs and none matched; runtime requires locally provided owned codec DLLs. Existing stackful provider/callback bridge uses Rust host frames on the guest stack; general nonlocal RtlUnwind into a codec handler cannot simply set ESP/EIP without dropping live host frames. Obtain a live codec exception trace with handler/target/active call boundaries, and configuration/About UI callback log before extending the bridge or adding undocumented drawing operations. No claims of 100%, no CI, no compilation/test execution or gameplay. No retail binaries/assets redistributed; preserve existing providers and licensing.


### Batches 181–182 — Native unwind evidence capture

Source commits c3314c73bc3f2a05fb18fa63d2b44a6902cf2c67 and ea99347dbdcc7ff7d3a46b9d3d238852d0f3a745 add NATIVE_SEH_UNWIND_REQUEST before rejection guards, plus NATIVE_SEH_UNWIND, NATIVE_SEH_UNWIND_HANDLER and NATIVE_SEH_UNWIND_DISPOSITION. Capture target frame/IP, caller, ESP, TEB, active search state and handler outcomes from local codec reproduction. No change to transfer semantics. Existing targeted unwind regression should be rerun locally; no new regression or compilation performed. P2 remains 10/12 (83.3%). Resume batch 183; remaining evidence gates from batch 180 still apply.


# Current Instant execution backlog — supersedes earlier next-task pointers

P0 recorded implementation 100%; P1 0%; P2 10/12 (83.3%). Implementation is not validation. Source checkpoint 2db7d9abac2d3e8caed9ded891b0bc16782d8200. Proposed tasks are not confirmed defects; merge overlaps, require evidence before retail patches, and never inflate percentages.

- [x] 181–182 unwind diagnostics (c3314c7, ea99347)
- [x] 183 empty/malformed unwind regression source (7f9dc00)
- [x] 184 stale unwind snapshot safeguards and regression source (2db7d9a)
- [ ] Local validation of 181–184

### 185 — SEH transfer (P2)

- [x] 185A Map callback boundaries (shared ABI bridge, provider reentry, direct SEH calls, TEB stack switch)
- [x] 185B Track active callback frames (8d85353, 75c28fb)
- [x] 185C Track per-thread ownership (dispatcher/TEB, 75c28fb)
- [x] 185D Define pending transfer state (owned boundary payload, 0ec2ad2, 3326d98)
- [x] 185E Validate stack bounds (existing same-stack pending unwind, 14c2173)
- [x] 185F Validate target IP (same-stack source; local tests pending)
- [x] 185G Validate registration ownership (same-stack source; local tests pending)
- [ ] 185H Propagate through supported boundaries
- [ ] 185I Release host resources
- [ ] 185J Restore registers
- [ ] 185K Restore flags
- [ ] 185L Resume safely
- [ ] 185M Test successful transfer
- [ ] 185N Test rejected and cross-thread transfers

### 186 — Handler unwind (P2)

- [ ] 186A Integrate handler RtlUnwind
- [ ] 186B Handle termination
- [ ] 186C Verify nested exceptions
- [ ] 186D Verify collided unwind
- [ ] 186E Test cleanup

### 187 — Owner drawing (P2)

- [x] 187A Audit styles (source admission reviewed; owner draw remains blocked)
- [ ] 187B Define MEASUREITEMSTRUCT
- [ ] 187C Route WM_MEASUREITEM
- [ ] 187D Define DRAWITEMSTRUCT
- [ ] 187E Route WM_DRAWITEM
- [ ] 187F Integrate modal DC (standard nested DC integrated; owner-draw callbacks unverified)
- [ ] 187G Clip controls (standard ancestor clipping integrated; owner-draw unverified)
- [ ] 187H Selection/focus states (standard radio/input integrated; owner-draw unverified)
- [ ] 187I Disabled states (standard ancestor disabled state integrated; owner-draw unverified)
- [ ] 187J Redraw invalidation (nested WM_PAINT and native MoveWindow integrated; owner-draw unverified)
- [ ] 187K Regression

### 188 — Dialog lifecycle (P2)

- [x] 188A Initialization ordering (source reviewed)
- [x] 188B Command ordering (supported root queue / host command source reviewed)
- [x] 188C Modal termination (source reviewed)
- [x] 188D Nested lifetime (subtree cleanup)
- [x] 188E GDI cleanup (subtree retirement)
- [x] 188F Failure cleanup (init error and stale teardown callback)

### 189 — Codec audit (P2)

- [x] 189A Static imports (recorded batch 180 inventory; local codec validation pending)
- [ ] 189B Dynamic dependencies
- [ ] 189C Configuration dialog (standard nested pages, bitmaps and radio input integrated; actual codec validation pending)
- [ ] 189D About dialog (standard modal source supported; actual codec validation pending)
- [x] 189E Open/close lifecycle (existing reserve/quarantine source reviewed)
- [ ] 189F Regression review (new synthetic fixtures; local execution pending)

### 190 — Vehicle delta (P2)

- [ ] 190A Locate movement update
- [ ] 190B Identify zero-delta consumer
- [ ] 190C Correct zero-delta movement
- [ ] 190D Test zero/short intervals

### 191 — Physics timing (P2)

- [ ] 191A Identify frame-dependent consumers
- [ ] 191B Correct verified time scaling
- [ ] 191C Test elapsed-time equivalence

### 192 — Mines (P2)

- [ ] 192A Locate trigger
- [ ] 192B Identify destroyed state
- [ ] 192C Correct activation
- [ ] 192D Test targets

### 193 — Turrets (P2)

- [ ] 193A Locate aiming
- [ ] 193B Correct aiming
- [ ] 193C Locate effects
- [ ] 193D Correct effects
- [ ] 193E Test

### 194 — HOVER (P2)

- [ ] 194A Map transitions
- [ ] 194B Identify invalid transition
- [ ] 194C Correct conditions
- [ ] 194D Test

### 195 — Warnings (P2)

- [x] 195A Locate triggers (lock-on and no-ammo static playback sites mapped; runtime validation pending)
- [ ] 195B Identify silence cause
- [ ] 195C Correct playback
- [ ] 195D Test

### 196 — Projection (P1)

- [ ] 196A Locate initialization
- [ ] 196B Horizontal FOV
- [ ] 196C Vertical FOV
- [ ] 196D Aspect calculation
- [ ] 196E Aspect-aware projection
- [ ] 196F Preserve 4:3
- [ ] 196G Clipping
- [ ] 196H Regression

### 197 — Secondary cameras (P1)

- [ ] 197A Map rear view
- [ ] 197B Correct rear aspect
- [ ] 197C Map targeting camera
- [ ] 197D Correct targeting aspect
- [ ] 197E Crosshair alignment
- [ ] 197F Scripted cameras
- [ ] 197G Map minimap XY
- [ ] 197H Correct map scaling
- [ ] 197I Regression

### 198 — Timing foundation (P1)

- [ ] 198A Map update entry
- [ ] 198B Elapsed sources
- [ ] 198C Fixed-step consumers
- [ ] 198D Variable-step consumers
- [ ] 198E Separate presentation cadence
- [ ] 198F Preserve cap
- [ ] 198G 25 Hz equivalence
- [ ] 198H Deterministic fixtures
- [ ] 198I Compare 25/60/120/200 FPS

### 199 — Handling (P1)

- [ ] 199A Map acceleration
- [ ] 199B Map braking
- [ ] 199C Map steering
- [ ] 199D Map damping
- [ ] 199E Correct acceleration
- [ ] 199F Correct braking
- [ ] 199G Correct steering
- [ ] 199H Correct damping
- [ ] 199I Regression

### 200 — Environment (P1)

- [ ] 200A Map heat
- [ ] 200B Correct heat
- [ ] 200C Map freezing
- [ ] 200D Correct freezing
- [ ] 200E Map weather
- [ ] 200F Correct weather
- [ ] 200G Regression

### 201 — Weapons (P1)

- [ ] 201A Cooldown state
- [ ] 201B Firing intervals
- [ ] 201C Correct rates
- [ ] 201D Ammo consumption
- [ ] 201E Switch cooldown
- [ ] 201F Continuous fire
- [ ] 201G Regression

### 202 — Projectiles (P1)

- [ ] 202A Creation
- [ ] 202B Movement
- [ ] 202C Expiration
- [ ] 202D Correct movement
- [ ] 202E Correct lifetime
- [ ] 202F Impact cleanup
- [ ] 202G Ownership
- [ ] 202H Regression

### 203 — Beams (P1)

- [ ] 203A Activation
- [ ] 203B Damage intervals
- [ ] 203C Termination
- [ ] 203D Correct damage timing
- [ ] 203E Correct lifecycle
- [ ] 203F Regression

### 204 — Collision (P1)

- [ ] 204A Candidate selection
- [ ] 204B Nearest hit
- [ ] 204C Correct nearest hit
- [ ] 204D Swept motion
- [ ] 204E High-speed misses
- [ ] 204F Correct swept motion
- [ ] 204G Response
- [ ] 204H Overlapping candidates test
- [ ] 204I High-speed test

