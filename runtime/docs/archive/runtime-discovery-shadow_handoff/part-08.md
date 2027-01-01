### Expanded reRECOIL batch 15 — stopped DirectSound cursor (recorded retrospectively)
- [x] Commit `3a1feb2204d2afebd7c5d7573358c1c5697effb5`: stopped buffers now report the current byte position for both play and write cursors, and FROMWRITECURSOR Lock uses the same position; playing buffers retain the existing 20ms lead. Regression `directsound_stopped_write_cursor_matches_lock_origin` added. Source only; this is not a hardware playback-clock implementation.

### Expanded reRECOIL batch 16 — DirectDraw palette lifetime and surface availability
- [x] Runtime palette attachment now holds exactly one reference per surface, repeat SetPalette is idempotent, replacement/detach and final surface destruction release the old reference, and final provider-owned palette release reclaims the tracked vtable and object. No guest-modifiable pointer used for reclamation. Regression `directdraw_palette_attachment_balances_references_and_allocations` covers repeated attachment, replacement, detach and final destruction.
- [x] Runtime Blt (including fills), BltFast and Flip reject lost/locked/DC-held backing surfaces before copying; existing successful unlocked copy and frame accounting are unchanged. SetColorKey(NULL) removes the selected stored key, and GetColorKey returns DDERR_NOCOLORKEY for absent valid selections. Regression `directdraw_blits_respect_busy_lost_and_removed_keys` checks no framebuffer mutations on blocked copies and normal success after release. References: Microsoft DirectDraw SetPalette, SetColorKey, GetDC and Lock API semantics; no retail code/assets imported.
- [ ] Not compiled/tested locally; monitor actual retail lock/restore sequences and HUD before asserting parity. Range/override keys, complete attachment/clipper/DC ownership, true flip chain rotation, full 3D occlusion, dynamic lost-surface restoration remain separate. This is common runtime API correctness, not evidence that a particular reference changelog retail bug is fixed.
- [ ] Existing P0/P1/P2 checklist above remains authoritative for unresolved game-specific work. Prior comparative disassembly and UI trace results are recorded in batches 1/7/8/14; no new executable mapping or gameplay validation in this batch. Preserve original resolutions, existing architecture, software/hardware paths and legitimately acquired local game; no bundled retail content, ownership bypass, main, CI or Codex.


### Expanded reRECOIL batch 17 — DirectSound focus-aware mixing
- [x] Normal secondary sound buffers now become inaudible when the SDL window loses input focus while their software playback cursors continue; GLOBALFOCUS and STICKYFOCUS buffers remain audible. Refocus does not restart playing or already expired one-shots. Window event queue is drained before mixing the next chunk. No new audio dependency, device/thread architecture, or change to buffer gain, format, locking or foreground behavior.
- [x] Regression `directsound_focus_mutes_normal_buffers_without_resetting_cursors` tests mixed ordinary/global/sticky buffers, position advancement, natural expiry while muted and resume without stale one-shots. Microsoft DSBCAPS/BufferDescriptionFlags define the focus distinctions. SDL does not know whether the other application uses DirectSound or exclusive WRITEPRIMARY; sticky/global behavior is an approximation. Previously queued samples can remain audible for the existing roughly 20–32ms queue latency; no destructive flush or cursor rewind.
- [x] Re-read supplied 1,319-line changelog and latest UI trace (30 UI_GEOMETRY, 40 UI_SCALE_BLT, 153 lock/152 unlock, 256 HUD_D3D, 331 COMPOSITION). Local hashes of the supplied retail/reference executables match the earlier comparison in batch 1. Both import QPC, timeGetTime, MCI and AVI stream APIs; reference adds timeBeginPeriod and AVIStreamFindSample. That is an API-level comparison, not proof of new routine equivalence. Changelog audio fixes include sound group overrun, shared beam ownership, post-load engines, resume gain, objective missing sound, animation sounds, movie/codec and focus recovery; those game-level issues remain separate from window focus handling and require specific routine evidence. No extracted code or content committed.
- [ ] Local compile/run not performed. Alt+Tab with ordinary and background sounds; verify resumed loops, one-shot expiry, silent fallback, menus and unchanged gameplay. Compare with user trace, do not claim retail effects-gain or movie recovery fixed. P0 semantic placement, CPU HUD, rear view, weapon panel, custom menus/briefing, original projection, Signal Lost, occlusion and timing/physics/AI/script patches still require verified individual routines or local evidence; full P0/P1/P2 checklist above remains open. No CI, Codex, main, new media architecture, or bundled retail files.


### Expanded reRECOIL batch 18 — DirectDraw-owned GDI staging teardown
- [x] Final DirectDraw surface destruction now frees abandoned GetDC staging memory and its host GDI bitmap, DC and brush selection, without writing pixels into the dying surface. Normal ReleaseDC uses the same cleanup after successful packed-pixel writeback. Generic DeleteDC/DeleteObject cannot invalidate the DirectDraw-owned DC/bitmap; cleanup invalidates any remaining memory-DC references to that staging bitmap.
- [x] Regression `directdraw_dc_teardown_reclaims_staging_and_rejects_generic_deletion` checks both destruction and normal release, correct writeback only on ReleaseDC, generic deletion refusal and absence of remaining allocations/handles. No new renderer/resources; existing successful software/GPU paths unchanged.
- [ ] Not compiled or locally exercised. This is provider lifetime hardening, not confirmation of fixed CPU HUD placement, retail font layout/Signal Lost or 3D visibility. Remaining P0/P1/P2 game-specific issues are still gated by evidence; prior broad changelog categories and exact verification requirements are retained. No CI/Codex/main, bundled assets, or ownership changes.


### Batch 19 — coverage-correct filtered RGB color keys (2026-12-29)
- [x] GPU texture cache now clears hidden RGB only on keyed snapshots (packed, wide, indexed and fallback cache paths). The fragment shader restores straight RGB after coverage-weighted filtering; fully keyed samples still discard before depth writes. Alpha-test/blend state and non-keyed textures are unchanged. Guest bytes, software renderer and original modes are unchanged.
- [x] Updated cache regressions for packed, wide and indexed color keys; GPU regression covers fully keyed, mixed, and fully opaque footprints. The old mixed-key test expected hidden RGB to bleed into the visible sample; it now checks coverage without color contamination.
- [ ] Compilation, GPU execution and gameplay validation deferred to the owner. This is an independently implemented runtime rendering correction, not an identified retail executable patch; its effect on actual HUD appearance remains unverified.
- [ ] Remaining P0 semantic HUD/layout, CPU drawing, menus/briefing/hitboxes, rear view, projection, Signal Lost and P1/P2 retail-routine timing/audio/movie items retain their prior per-fix status. Do not infer completion from this batch. No assets or executable bytes added.


### Expanded reRECOIL batch 20 — DirectSound fractional-rate mixer
- [x] Existing host PCM mixer now interpolates between adjacent source frames for fractional playback positions, including changed guest frequency and common 22.05/44.1 kHz inputs at the existing 48 kHz output rate. Exact integer samples, gains, pan, sample formats, loops, one-shot duration, and cursor advancement are preserved. Loop interpolation wraps within shared storage; one-shot interpolation clamps its last endpoint rather than borrowing from the beginning. No new dependency or playback architecture.
- [x] Regression `directsound_fractional_rate_interpolates_stereo_and_loop_boundary` covers 8-bit stereo, half-rate interpolation, loop wrap and one-shot expiry; existing 16-bit duplicate/frequency test now expects interpolated samples. Source review only, no compilation or audio listening tests.
- [ ] This is host audio quality/compatibility work, not a measured retail sound-gain, streaming latency or focus recovery fix. Downsampling still lacks an anti-alias filter. Remaining P0/P1/P2 game-specific checklist status is unchanged; no retail assets or code copied.


### Expanded reRECOIL batch 21 — verified DirectDraw color-fill ABI correction
- [x] P0 runtime defect: DDBLT_COLORFILL incorrectly read DDBLTFX+48 (Z-source union) rather than the PE32 fill union at +80. The supplied UI trace records unrelated stack values `0x780014d6` and `0x4a9bd8` as fill colors at retail return addresses 0x004a832d/0x004a825b. Local disassembly verifies retail initializes dwSize=100 and writes the fill value at +80 before both calls. The supplied reRECOIL executable's analogous color-fill path at 0x504de3–0x504df5 also stores at +80 (after accounting for pushes), including a separate 32-bit color conversion. Microsoft DDBLTFX layout confirms the shared fill color/depth field: https://learn.microsoft.com/en-us/windows/win32/api/ddraw/ns-ddraw-ddbltfx .
- [x] Correct the provider's actual Blt color-fill path, validate declared size covers the field and reject nonzero source and overflow before writing. Existing pixel-format packing, clipping, depth-fill path, and original modes are unchanged. No executable patch or copied reference implementation.
- [x] Regression `directdraw_colorfill_uses_actual_pe32_ddbltfx_fill_union` invokes the provider with a poisoned +48 value and valid +80 RGB565, then verifies both rows and nonmutation on malformed size/source. Not compiled or run. Expect valid fill colors in COMPOSITION trace, not former pointer-like values; HUD/Signal Lost and occlusion improvement still requires gameplay evidence.
- [ ] Remaining semantic HUD/layout, projection, game-specific P1/P2 patches retain previous status; this is a verified provider ABI defect, not confirmation of the reference executable's game-level fixes.


### Expanded reRECOIL batch 22 — DirectDraw GetCaps ABI width
- [x] Surface GetCaps now writes precisely DDSCAPS (4 bytes) for IDirectDrawSurface 1–3, and DDSCAPS2 (16 bytes, unsupported caps3/4 zero) for Surface4. Previous provider always wrote 8 bytes, overrunning old callers' one-DWORD structure and leaving newer callers' trailing fields uninitialized. Applies to both execution backends without altering actual surface capability bits. Microsoft structure definitions: https://learn.microsoft.com/en-us/windows/win32/api/ddraw/ns-ddraw-ddscaps and https://learn.microsoft.com/en-us/windows/win32/api/ddraw/ns-ddraw-ddscaps2 .
- [x] Regression `directdraw_surface_getcaps_respects_interface_structure_size` invokes all four registered interface views with canary bytes and validates both returned flags and untouched adjacent storage. Source only, not compiled or run.
- [ ] Runtime ABI hardening, not proof of any particular changelog retail bug. Previous game-specific P0/P1/P2 statuses unchanged. No executable changes, new architecture, retail content or CI.


### Expanded reRECOIL batch 23 — transient DirectDraw key overrides
- [x] Blt now accepts DDBLT_KEYSRCOVERRIDE and DDBLT_KEYDESTOVERRIDE with PE32 DDBLTFX source/destination color-key fields. Inclusive packed-pixel ranges are applied to the actual clipped/scaled/overlapping blit paths without changing persistent surface keys. Reject null/short effects, inverted or out-of-format key ranges, conflicting persistent+override flags and fill+key combinations. Existing single-key and opaque paths retain their behavior; BltFast uses persistent keys as before. Reference: https://learn.microsoft.com/en-us/windows/win32/api/ddraw/nf-ddraw-idirectdrawsurface7-blt .
- [x] Regression `directdraw_blt_effect_keys_are_temporary_inclusive_ranges` calls actual provider with simultaneous ranges including endpoint matches and destination occlusion, verifies no persistent state changes and failure nonmutation. Not compiled/run. Existing keyed/overlap regressions exercise shared copy code.
- [ ] Persistent SetColorKey ranges and GPU alpha+key coverage remain separate unsupported features. No evidence that retail invokes these override flags; this is runtime compatibility, not a claim that the actual HUD or any game-specific P0/P1/P2 checklist item has been completed. No assets/architecture/CI changes.


### P0 batch 24 — reticle sizing at owned-image load (P0.1/P0.3/P0.5)
- [x] Verified local retail HUD configuration RETICULE lookup at 0x4107d2, three loader calls at 0x4107ee/0x4107fe/0x41080e, and midpoint computation at 0x410840–0x41086e used again at 0x4112ee–0x411301 to center the sprite on the projected point. Supplied reference RETICULE lookup at 0x41b440 and independent loaders at 0x41b45c/0x41b46c, changelog documents reticle images. No reference implementation or asset copied.
- [x] Extend existing validated native packed-image scaling thunk to the three RETICULE loader sites, before original sprite creation and midpoint calculation. All four font/reticle signatures are preflighted before patching; both code pages made writable before any changes, then restored. 100% no-op; unsupported formats/null/OOM retain original image. No replacement reticle asset, projection or simulation changes.
- [x] Avoid generic post-layout scaling for verified measured object draw returns 0x4b3fe5/0x4b4023 and bitmap glyph return 0x4c7f9b, along with the prior GDI text cases. This prevents double scaling and preserves object bounds; unclassified paths retain existing experimental fallback. Some previously heuristically enlarged object sprites will now remain at native size pending explicit owner layout scaling. No claim of full semantic anchoring.
- [x] Regression source checks all four sites, atomic signature rejection, 100% identity, shared thunk target and measured-origin exclusion; existing synthetic image scaling exercises actual native thunk. No local compilation or gameplay validation. Strict packed 16-bit guard means a real indexed or auxiliary-image reticle may fall back unscaled; original pixels and ownership remain unchanged. Other P0 subphases remain open. No DirectSound/P1/P2 changes.


### P0 batch 25 — submit-time viewport clipping (P0.4/P0.8)
- [x] Native D3D2 queued draws now capture their validated viewport at submission, rather than using the final viewport for every primitive. Single-viewport transfer uses the drawn viewport even if selection changes afterward; mixed viewport scenes without explicit clears transfer the bounding union once, seed current guest color to preserve gaps, and use per-draw GLES scissor with redundant changes suppressed. This extends the existing queue and renderer, not a new execution architecture.
- [x] Track viewport identity of pending explicit clears; reject unsupported mixed-viewport-with-clear rather than silently clearing the wrong rectangle. Interleaved clears and nonuniform shared depth remain unsupported; no claim that retail rear-view/Signal Lost is fixed without local evidence.
- [x] GPU regression `mixed_viewports_keep_per_draw_clip_and_seed_gaps` checks red/blue disjoint draws and untouched green gap, plus single viewport and incompatible clear policy. Source only, no build/gameplay validation. Existing same-viewport tests remain; software path unchanged. Source audit verified old EndScene override directly; prior UI trace contains no viewport-clear markers, so actual retail rear-view sequence remains unverified. Remaining P0 checklist open, no P1/P2/audio or asset changes.


### P0 batch 26 — ordered viewport clear and occlusion
- P0.4/P0.8: accept supported full-viewport color/depth clears after queued geometry, retain order, capture viewport, scissor GL clears, restore cached state and retain the other buffer. Clear records do not inflate geometry statistics. No change to software renderer or guest code.
- P0.9: synthetic GPU regression covers a depth-only clear allowing subsequent far geometry only in the selected half, and a color-only clear preserving occlusion. Also correct the batch 25 malformed Rust result signature.
- Still open: partial rectangle-list clears, mixed initial explicit clears, nonuniform guest depth import and actual rear-view/Signal Lost gameplay confirmation. No local compilation, EGL tests or gameplay executed. P0.1–P0.7 semantic/UI items not proven by these provider changes.


### P0 batch 27 — mixed viewport initial clear composition
- [x] P0.4/P0.8: include the initial pending clear's viewport in the mixed transfer union and replay it in order after seeding guest color, instead of rejecting a clear followed by geometry in another viewport. Import the same supported uniform attached depth for the uncleared region; the selected depth clear resets only its rectangle. The single-viewport fast path is unchanged.
- [x] P0.9 synthetic GPU test verifies initial color clear changes only its selected half while a depth clear in the other half preserves incoming color. Source review only; owner compilation and GPU validation pending.
- [ ] Multiple different pending clear rectangles before geometry and nonuniform shared depth remain unsupported. Retail rear-view and Signal Lost still need gameplay confirmation. P0 semantic HUD, CPU drawing, weapon panel and custom menu/briefing/hitboxes remain as previously recorded; no P1/P2/audio/asset changes.


### P0 batch 28 — connect ordered clear to guest provider
- [x] P0.4/P0.8: remove unconditional guest rejection of color-only Clear after geometry; the depth-preserving ordered command is now reachable. Same-viewport initial color+depth clear requests merge before drawing; differing full viewport depth/combined clears within an active scene queue in order even before geometry. Initial color-only without known depth clear remains rejected. Multiple partial rectangle-list clears remain unsupported.
- [x] P0.9 test exercises the actual shared Clear policy used by COM dispatch, verifies initial depth/color merge, second viewport clear ordering, live color-only request and geometry-only statistics. No compilation or gameplay validation. Other P0 items unchanged.


### P0 batch 29 — preserve original HUD strip edge artwork
- [x] P0.2: extend only the middle band of the existing opt-in `topstrip`/`iconback` original-image widening path. Keep the outer quarters pixel-exact, preserving edge details and keyed/paletted values; no replacement assets. Existing exact loader names, width gates, allocator ownership and original modes unchanged. This is an independent extension policy, not a recreation of reference art. The middle band can still stretch detail; actual strip artwork and gameplay need validation.
- [x] Regression for indexed pixels and preserved edge samples; existing native thunk 2-pixel input checks full copy and OOM. Compilation and gameplay not run.


### P0 batch 30 — semantic scale for measured mode and weapon groups
- [x] P0.1/P0.3: retail MODES lookup at 0x410c9e initializes three owned states at 0x40f089/0x40f097/0x40f0a5, signed offsets at +0xd8/+0xdc and right/bottom anchored layout at 0x40f130. WEAPON lookup at 0x410c55 initializes seven states at 0x413eda..0x413f2e, offsets +0x388/+0x38c and center-X/top-relative layout at 0x414070. Reference lookup sites 0x41b8d8/0x41b93d instantiate different layout objects; reference changelog calls out changed weapon/mode panels. Independently implement scaling on the retail-owned input group rather than copying reference layout or assets.
- [x] New signature-checked startup hooks intercept the two initializer layout calls only. The native thunk stages all owned packed/indexed image allocations, verifies distinct storage, copies exact packed samples at rounded scaled dimensions, then publishes dimensions and scales signed anchor offsets before tail-calling original layout. On unsupported headers/OOM, free staged allocations and keep every original header/offset. Original 100% modes untouched; no per-frame dispatch. All pages preflight before patching. Existing interpreter path is unchanged; hardware/software native callers share the guest layout.
- [x] Regression source checks actual native thunk success, original offset/pixel rollback on OOM, exact output and release ownership; standalone new thunk assembled with GNU as --32, no Rust build/gameplay. Weapon text fixed-size inset/height, health/timer CPU paths, other UI groups and custom screen hitboxes are not proven by this patch. Reference art and original asset archives were not copied. No P1/P2 changes.


### P0 batch 31 — correct baseline-relative HUD anchors
- [x] Follow-up comparative disassembly of retail initialization 0x40f94d–0x40f96d proves the globals at 0x4e61f0/0x4e61f4 hold width-640 and height-480, not absolute dimensions. Correct batch 30 group offsets: mode uses displacement from (640,480), weapon from (320,0); scale the displacement with symmetric rounding then add the baseline anchor back. Original layout then adds the existing extra-width/height deltas. This fixes the off-screen shift in batch 30 for positive layout coordinates. Test at 200% maps (638,479) to (636,478) before the retail size delta, while OOM still preserves original offsets. No local runtime validation.


### P0 batch 32 — ordered partial viewport clear rectangles
- [x] P0.4/P0.8: actual guest viewport Clear provider parses bounded signed D3DRECT lists and appends validated per-rectangle color/depth commands in submission order. Invalid/overflow/outside-viewport lists fail atomically; original full viewport clear retains fast path. Partial clears require a live scene and known initial clear or queued work; initial standalone partial clears and out-of-viewport clipping still not supported. Nonuniform attached guest depth persistence and retail Signal Lost/rear-view confirmation remain open.
- [x] Regression on shared dispatch policy covers multiple distinct rectangles, invalid-tail atomicity, ordering and clear-only submission statistics. Existing scissor regressions exercise GL color/depth isolation. No compilation or gameplay executed.


### P0 batch 33 — timer text layout and clipping scale
- [x] P0.3/P0.5: retail timer registration HUDTimer (0x40f995) points to object 0x4ea654. STATS layout at 0x41097c reads x/y through 0x413ad0 and adds width-640 to x. Timer constructor at 0x40efe5–0x40f020 initializes a 60x15 text rectangle. Signature-check both call sites, run original parser and scale its right/top-relative position, then scale the constructor's rectangle to the existing UI font DPI before the original callback. No clock/simulation changes. Preserve no-op 100% and unsupported coordinate behavior.
- [x] Synthetic native thunk regression uses a mock original parser, checks position (570,12)->(500,24) at 200%, 180x45 rectangle at 300% and original continuation return. New assembly checked with GNU as --32, full Rust/GPU/gameplay tests not run. Other CPU HUD statistics and actual timer visibility in custom layouts remain unverified.


### P0 batch 34 — center statistics and ammunition text clip size
- [x] P0.3/P0.5: disassembly at 0x4108c4–0x41092e verifies first STATS label is centered using (width-640)/2 and a fixed +/-20 horizontal/+10 vertical rectangle. Apply the same checked original-parser wrapper with center anchor 320, scale the fixed half-width and height. Weapon text rect at 0x414100 uses 12-pixel height; scale it with DPI (existing left/right image-derived bounds retained). All five signatures validated before writing either code page, immediate values remain signed-byte-safe through 300%. This adjusts the existing text, not gameplay stats or ammo counts; on unsupported group image scale the text rectangle may still be larger than artwork.
- [x] Native fixture checks failed signature leaves bytes untouched and 300% scaled constants; parser mock tests both center/right anchors. Standalone assembly validated; no Rust compilation or runtime tests.


### P0 batch 35 — provider sprite scaling honors effective DPI
- [x] P0.1/P0.5: fallback Blt scaling now uses only the launcher's validated CrtState effective DPI, never re-parses RECOIL_UI_SCALE per draw. This preserves interpreter/default behavior and the original-resolution cap even when UI diagnostics are enabled. Measured object/text/reticle origins remain excluded; the unclassified fallback is still experimental, not semantic layout. Regression covers 100/200%, retail caps, measured origins and self-copy.
- [ ] P0.1–P0.3: complete per-object semantics and shield/health gauge local coordinates; weapon/modes, timer, center stats, ammo rect and reticle have integrated paths, but actual layout/artwork is unverified. Background widening is opt-in and center stretch may distort.
- [ ] P0.4: identify and validate the rear-view-specific object, projection and texture/viewport lifecycle (ordered rectangle clears are implemented).
- [ ] P0.5: verify remaining CPU HUD and font paths/layout; measured bitmap/text scaling and selected native layouts implemented, not universal.
- [ ] P0.6–P0.7: menu/briefing and matching hitboxes must share actual container/config coordinate transforms. Do not apply visual-only sprite scaling to interactive objects as a claimed fix.
- [ ] P0.8: verify Signal Lost and occlusion on owner-supplied retail installation; ordered partial clears, key/alpha and framebuffer provider changes are not proof that all retail effects work. Initial standalone partial clears and nonuniform attached guest-depth import remain unresolved.
- [ ] P0.9: full compile/regression and gameplay validation deferred per user instruction. No test success claimed.

### P0 batch 36 — deferred viewport clears
- P0.4/8 ordered depth and combined rectangle clears now survive BeginScene once, including subsequent full clears. Abort discards deferred commands. Preserve guest color on leading partial clears. Color-only initial clears with unknown depth and nonuniform guest depth remain open. Retail rear-view and Signal Lost unverified. Other batch 35 gaps unchanged.
- Deferred fish check `cargo test --manifest-path runtime/Cargo.toml viewport_rectangle_clear_list_is_ordered_and_atomic`. No build or gameplay run.

### P0 batch 37 — viewport-edge clear clipping
- P0.4/8 guest Clear intersects signed rectangles with the current viewport, skips disjoint regions and rejects inverted bounds before submission. This supersedes batch 32's outside-viewport limitation. Retail effects and all remaining batch 35/36 issues still unverified.
- Deferred fish checks `cargo test --manifest-path runtime/Cargo.toml viewport_rectangle_clear` and `env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.


### P0 batch 38 — preserve depth for initial color-only viewport clears
- [x] P0.4/P0.8: initial color-only D3D2 viewport clears (full or partial rectangle lists) are now accepted only when existing depth can be reproduced safely. `attached_guest_depth` classifies missing/non-Z attachments as `Default`, accepts a single attached 16-bit Z surface matching target dimensions/pitch and readable row-major uniform contents as `Uniform(depth/65535)`, and returns `Unsupported` for nonuniform, unreadable, wrong-format/size/pitch, locked/lost, missing or multiple distinct Z attachments. The guest Clear provider evaluates this only when `clear_needs_preserved_depth` says no geometry and no pending depth clear for the same viewport already establishes depth; rejection returns `0x80004001` without mutating pending clear state. A pending depth clear for the same rectangle makes a subsequent color-only clear safe because depth was explicitly reset.
- [x] Preserve existing behavior: full-viewport clears continue through the pending full-target fast path (no guest framebuffer seed/copy); full initial color-only clears import the uniform attached depth into the GPU clear depth instead of resetting to `1.0`. Partial initial color-only clears queue ordered scissored clear commands, seed current guest color only for the requested region path, preserve pixels outside the rectangle through region writeback, and preserve pixels/depth inside the region. `preserve_guest_depth` tracks this dependency across `BeginScene`, clears on `EndScene`/`AbortScene`, and `flush_scene_region` revalidates attached depth before rendering; if it became nonuniform/unsupported between Clear and EndScene, flush fails before writeback instead of silently resetting depth. Geometry/live-scene clears keep ordered scissored color-only semantics and preserve GPU depth. No software renderer, resolution, native execution, asset or ownership changes.
- [x] P0.9 source regressions added: `attached_guest_depth_accepts_only_uniform_supported_z_surface` (default, uniform, nonuniform, unsupported format/lock/pitch/dimensions, duplicate/multiple Z, missing attachment, read failure), `initial_color_only_clear_requires_preservable_depth_and_orders_deferred_clear` (rejection/acceptance, pending depth clear, deferred rectangle order, end/abort reset), `abort_clears_initial_color_only_preservation_state`, and `adapter_initial_color_only_clear_checks_attached_depth_and_partial_rects` (actual guest Clear provider with attached depth changes). GPU-source regressions under `d3d2-gpu-test`: `initial_partial_color_only_clear_preserves_outside_pixels_and_existing_depth` (existing uniform depth occludes far geometry, near geometry passes, outside pixels preserved), `initial_full_color_only_clear_preserves_existing_depth_fast_path` (full fast path imports uniform depth and writes clear color), `deferred_partial_color_clear_order_reaches_gpu_and_clears_depth_on_request` (deferred queue ordering and later depth reset), and `flush_rejects_mutated_nonuniform_attached_depth_without_writeback`.
- [ ] Remaining limitations: nonuniform attached guest depth still has no import/shared-depth representation, so initial color-only clears over it are rejected rather than approximated; unreadable/multiple/ambiguous Z attachments are conservatively rejected; only 16-bit matching-size Z surfaces are accepted; GPU depth persistence across separate EndScene calls still relies on uniform/default depth replay, not full depth-surface sharing. Compilation, GPU tests and retail gameplay validation were deliberately deferred per instruction. P0 semantic anchoring/CPU HUD/menu briefing/weapon/rear-view/Signal Lost verification and P1/P2 items remain open as recorded above.
- [ ] P0 status after batch 38: ordered color/depth clears and partial rectangle scissoring implemented (source, gameplay unverified); initial full/partial color-only clears supported for default/uniform attached depth only; nonuniform depth import and rear-view/Signal Lost gameplay confirmation still open; compilation/GPU/retail validation pending.
- Deferred Fish validation commands:
```fish
cargo test --manifest-path runtime/Cargo.toml attached_guest_depth
cargo test --manifest-path runtime/Cargo.toml initial_color_only_clear
cargo test --manifest-path runtime/Cargo.toml abort_clears_initial_color_only
cargo test --manifest-path runtime/Cargo.toml viewport_rectangle_clear
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test initial_partial_color_only_clear -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test initial_full_color_only_clear -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test deferred_partial_color_clear_order -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test flush_rejects_mutated_nonuniform -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```


### P0 batch 39 — ordered depth recognition, HUD layout follow-through

- [x] D3D2 Clear now shares a single depth-dependency decision between the guest adapter and both queue paths. A pending or deferred earlier depth clear containing each requested rectangle is sufficient for that later color-only clear; uncovered rectangles still require reproducible guest depth. No inferred union coverage, no assumption that adjacent rectangles cover gaps, no loss of an earlier import dependency. Existing live-geometry policy and full-clear fast path retained.
- [x] Abort restores the previous implicit clear color, discards queued clears and their dependency flags; successful EndScene commits the pending color. Attached uniform depth rejects active DCs and short reads. Moved batch 38 synthetic surface/GPU fixtures into the existing test module where Memory, RefCell, DdrawPixelFormat and sibling gpu_test are in scope (source-level test/build correction). Existing diagnostic preserve override retained.
- [x] Verified retail weapon layout 0x4140f6/0x4140fd/0x414100 and 0x41415d/0x41416c: scale count left/right insets, text height and right/bottom icon inset using effective DPI. Retains original image-derived bounds and existing group anchor. Added seven-state packed image transaction regression covering mixed 8/16-bit synthetic states, skipped embedded fields, center/top-relative anchor and allocation rollback.
- [x] Timer layout: retail 0x4109bf virtual slot +0x18 (0x4bcd40) copies all four RECT fields; STATS initialization overwrites only left/top at 0x4109b0/0x4109b9, leaving the previous label's right/bottom. Signature-check and complete the 60x15 DPI-scaled rectangle from the already anchored left/top before the same virtual call. Constructor scaling and original clock unchanged. Native test checks the actual stack/thiscall transfer and signature failure atomicity.
- [x] Bitmap/reticle path: retain strict packed 16-bit font-atlas parser input; separately instantiate the existing startup image-resize thunk for the three reticle call sites, supporting packed 8-bit indices/palette metadata as well as 16-bit samples. Retail 0x4107ee/0x4107fe/0x41080e and 0x46d900/0x46dd30 verify shared loader and indexed metadata; reticle measures original loader output after binding. Added regression source assertions for exact nearest-neighbor samples, preserved palette and OOM rollback on synthetic headers. Unsupported/auxiliary images unchanged. Separate reticle state allocations are not an all-state transaction.
- [ ] Health/shield inspected from owner-supplied executable: 0x40eb2d -> 0x413d30 parent binding and right/bottom offsets, 0x40eb72 -> 0x413990 text relative to actual parent, 0x40ec20 -> 0x413c10 inclusive gauge coordinates and measured local extent at +0x138/+0x13c. Need verify gauge dynamic fill, configuration schema and transactional parent/child allocation/placement together before modifying this group. No speculative patch.
- [ ] Remaining: nonuniform depth import and depth sharing between scenes; actual retail rear view/Signal Lost; group-wide fallback coordination (fixed DPI text insets may not match unscaled art if a group allocation fails); full CPU HUD/font coverage, remaining semantic objects, widescreen backgrounds, custom menu/briefing/hitbox synchronization. No P1/P2 work or retail redistribution. No actual compilation, regression execution or gameplay performed.

P0 implementation status (Done means the measured source path is integrated, not gameplay validated):

| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects and group fallback |
| Widescreen backgrounds | Partial | Aspect-aware composition and visual check |
| Weapon panel | Partial | Group fallback and other panel placement |
| Health/shield | Partial | Parent/text/gauge coordinated transaction and dynamic fill |
| Ammunition | Partial | Fallback coordination; actual count/layout validation |
| Timer | Done | Validate constructor and STATS rectangle in retail |
| Reticle | Done | Validate packed inputs, alternate state centering and failure behavior |
| Rear-view | Partial | Identify verified rear-view object/lifecycle |
| CPU HUD | Partial | Remaining CPU-painted components |
| Bitmap text | Partial | Remaining fonts/layouts and DPI validation |
| Custom menus | Partial | Retail custom containers |
| Briefing | Partial | Retail layout/container |
| Hitboxes | Partial | Match retail visual transforms |
| Signal Lost | Pending | Identify effect-specific failure and route |
| Transparency | Partial | Additional retail effect validation |
| Depth/occlusion | Partial | Nonuniform import/shared depth; ordered clear subset integrated |

2 Done, 13 Partial, 1 Pending. Regression execution and retail validation remain deferred. New and expanded regression sources:

```fish
git switch work/native-x86
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml d3d2::tests
cargo test --manifest-path runtime/Cargo.toml deferred_depth_clear_recognition
cargo test --manifest-path runtime/Cargo.toml scene_abort_restores
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu timer_ui
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu hud_stats_text_patch
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_group_transaction
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_atlas_native_thunk
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test d3d2::tests -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 RECOIL_D3D2_DIAGNOSTIC=compose fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```


### P0 batch 40 — nonuniform attached depth import

- [x] Valid readable matching 16-bit guest Z attachments are now classified as uniform or nonuniform. Clear dispatch accepts both without allocating a snapshot. Explicit depth-preserving and mixed-viewport flushes recheck the attachment and capture nonuniform samples as tightly packed top-down u16 values (ignore pitch padding). Uniform/default scalar fast paths and ordinary legacy nonuniform fallback retained. Reject unsupported/missing/active-DC/locked/lost depth when explicit preservation requires it.
- [x] GLES2 uses bounded pixel-center GL_POINTS batches with color writes disabled and depth compare ALWAYS before ordered scene replay; skip max-depth samples already established by the initial clear. No new context, extensions, depth texture dependencies or framebuffer format changes. Guest color seed does not alter depth, and later explicit depth clears still take priority within their scissor. Clear flags and GPU error handling remain intact. No GPU-to-guest Z readback or guarantee of cross-EndScene GPU depth persistence; ordinary legacy nonuniform import remains unchanged to avoid unmeasured cost.
- [x] Added source regression coverage for pitched nonuniform snapshot/classification and clear provider, exact checkerboard occlusion, top-down orientation, depth-reset rectangle ordering and busy-depth rejection without color writeback. Compilation/GPU execution deferred. Existing depth/occlusion and rear-view task statuses remain Partial (source import implemented, shared depth and retail sequence outstanding). Other P0 statuses unchanged from batch 39.

Deferred Fish checks:
```fish
cargo test --manifest-path runtime/Cargo.toml attached_guest_depth
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test nonuniform_depth_seed -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test flush_rejects_busy_attached_depth -- --test-threads=1
```

### P0 batch 41 — transactional weapon panel/count layout
- [x] Select the original weapon-layout routine on group allocation failure and a private, DPI-adjusted in-memory copy on success. The supported layout routine is checked by its full fingerprint and each immediate is checked before adjustment. The copy is made at runtime exclusively from the user's mapped, verified installation; no retail bytes are bundled. Original game code is not modified by this operation. Existing seven-state group ownership/rollback, right-bottom anchoring, original clock and font path are retained.
- [x] Added regression source coverage for atomic checked layout adjustment and distinct success/failure layout dispatch through the native group thunk. The fixed text insets no longer diverge from image-group success/failure. Global font scaling remains independent of this allocation transaction, and actual panel/count layout and other semantic paths still need validation. Weapon panel and ammunition remain Partial until the residual font coordination/coverage is addressed; all other P0 statuses unchanged.
- No compilation or gameplay run. Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu weapon_layout_insets` and `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_group_transaction`.

### P0 batch 42 — CPU paint to actual packed RGB surfaces
- [x] GDI BitBlt/StretchBlt window-surface path now honors validated 24/32-bit RGB masks and preserves unused destination bits (including RGB555's high bit), rather than assigning BGR/BGRA bytes unconditionally. Read only affected clipped spans for formats with unused bits; fully specified packed formats and paletted paths do not add a destination read. Source bitmap dimensions, address arithmetic and invalid wide masks checked. Existing 16-bit alpha-mask behavior remains intact. GDI text/DirectDraw DC staged writeback likewise keeps unassigned RGB555 bits even for changed pixels.
- [x] Extended source regressions for reversed RGB order in 24/32 bpp, clipped writes, preservation of row padding/outside pixels and unused bits, ARGB1555, and rejecting overlapping masks without destination mutation.
- P0 CPU HUD, bitmap text, transparency, custom menus and briefing continue Partial: the shared CPU paint path is corrected, but the retail object-specific layout/coverage and visual checks remain. No P1/P2 changes, retail content or gameplay validation.
- Fish: `cargo test --manifest-path runtime/Cargo.toml gdi_blit_to_window_surface` and `cargo test --manifest-path runtime/Cargo.toml directdraw_hud_dc_preserves`.

### P0 batch 43 — guest screen/client coordinates
- [x] Absolute SDL frame-relative mouse positions are converted to the root guest window's screen coordinates before storing GetCursorPos state. Native menu hit tests still consume frame-relative points; relative DirectInput is untouched. ClientToScreen, ScreenToClient and GetWindowRect now resolve nested WS_CHILD origins from the same stored window geometry (not popup owner coordinates); GetClientRect stays local. Missing parents/cycles are rejected. The existing no-nonclient-border model is unchanged.
- [x] Regression source exercises live cursor translation and actual User32 provider calls with a negative root origin, nested child positions, owned popup, cycle and missing parent. Existing render/presentation mapping and letterbox rejection are unchanged. No retail object geometry is guessed.
- Fish: `cargo test --manifest-path runtime/Cargo.toml live_cursor_and_nested_guest_hitboxes`.

Current P0 implementation table (validation separately deferred; supersedes older snapshots):

| Task | Status | Remaining implementation dependency |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional measured semantic objects, font fallback |
| Widescreen backgrounds | Partial | Aspect-aware composition beyond existing edge-preserving stretch |
| Weapon panel | Partial | Measured image/layout transaction integrated; global font fallback and other paths |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Partial | Local layout transaction integrated; font fallback and remaining paths |
| Timer | Done | Retail validation deferred |
| Reticle | Done | Retail validation deferred |
| Rear-view camera | Partial | Identify verified rear-view lifecycle; ordered clear and attached depth import integrated |
| CPU HUD | Partial | Actual CPU-painted object coverage beyond corrected shared GDI paint paths |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Shared screen/client provider fixed; custom retail hitboxes must track corresponding object geometry |
| Signal Lost | Pending | Identify effect-specific failure and route |
| Transparency | Partial | Shared GPU/CPU mask/key handling improved; remaining effect-specific behavior |
| Depth and occlusion | Partial | 16-bit nonuniform import integrated; GPU-to-guest Z synchronization and cross-scene depth sharing |

2 Done, 13 Partial, 1 Pending. No compilation, regression execution or gameplay validation. Users supply legitimately acquired game installation; no retail resources bundled. No P1/P2 changes.

### P0 batch 44 — persist exact explicit depth resets across scenes
- [x] Factor shared matching 16-bit attached-depth validation. EndScene prepares an exact depth-clear writeback for explicit depth-reset rectangles after the last possible depth-writing draw, including a pending initial reset when no depth-writing draw follows. Validate the entire plan and readable backing before GPU/color writeback; reject ambiguous, locked/lost/DC-active, aliased or invalid depth attachments for this exact writeback. No extra surface read for ordinary geometry scenes with no known reset suffix.
- [x] After successful GPU color writeback, publish only the known reset rectangles as 0xffff in guest Z memory; preserve other pixels and pitch padding. The next explicit preservation scene can import those values using batch 40. The routine does not replace unknown rasterized depth with a guessed constant; full GPU-to-guest rasterized Z synchronization remains open. Software/interpreter compatibility and ordinary full-viewport rendering path retained. Source-only regression for suffix ordering, non-depth-writing draws, busy attachment and pitch padding; GPU regression for reset in one EndScene and occlusion in the next.
- P0 depth/occlusion and rear-view remain Partial (explicit depth-reset persistence now integrated, arbitrary rasterized Z sharing/retail lifecycle outstanding). Other P0 statuses unchanged: 2 Done, 13 Partial, 1 Pending. No CI, compilation or gameplay run. No retail data added.
- Fish: `cargo test --manifest-path runtime/Cargo.toml depth_clear_writeback_only`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test explicit_depth_clear_survives -- --test-threads=1`.

### P0 batch 45 — independent color key and binary alpha for nearest sampling
- [x] Permit keyed ARGB1555 draws when both texture filters are nearest. Encode exact packed key match, non-key alpha-zero, and non-key alpha-one as three distinct GPU snapshot alpha codes; the shader discards only the key, restores original binary alpha before texture blending and alpha test, and never unpremultiplies the non-key RGB. Key-disabled snapshots retain raw alpha. Existing cache identity and RGB-key bilinear path unchanged, no supplementary texture/channel upload or additional copy on ordinary formats.
- [x] Focused source regression checks queued immutable snapshots, exact key including the native alpha bit, cache reuse, key-disabled behavior and rejection of filtered alpha keys. GPU regression checks keyed fragments do not occlude, non-key zero-alpha fragments can still write depth if alpha testing is disabled, and alpha testing uses the original binary value.
- Transparency stays Partial: filtered alpha-plus-key formats need independent coverage (not approximated); no proof that retail Signal Lost or other effect uses this state. No P1/P2 changes, original resolutions and software path preserved. No compilation or gameplay performed.
- Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_argb1555_nearest_keeps`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_argb1555_nearest_shader -- --test-threads=1`.

### P0 batch 46 — DPI-aware aspect-preserving widescreen strips
- [x] The opt-in verified native topstrip/iconback loader now receives the existing effective UI percentage and render height. Uniform nearest-neighbor scale of both edge bands and vertical dimension preserves the edge artwork aspect ratio; only the center band absorbs remaining display width. The exact packed source pixels and indexed palette are retained; no new assets. Publish width/height/row stride/count/pointer only after complete allocation/copy, preserve original image on OOM, unsupported layouts, nonpositive center span or vertically oversized DPI result. 100% behavior and <=1024 width gate unchanged.
- [x] Expanded actual native-thunk source regression: 200% edge samples, vertical duplication, center interpolation, coherent metadata, OOM rollback and rejecting vertical overflow before allocation. Reset allocator logs between independent existing 100% fixtures to avoid stale success counts. Both original loader call sites retain existing signature checks. No build or visual validation yet.
- P0.2 Widescreen backgrounds: Done for the two identified HUD-strip assets and the existing opt-in widening path; other custom screen/menu/briefing layouts remain separate Partial items. Actual retail art/placement at 100/150/200% must be checked after compile. No replacement assets or retail bytes added.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects and font fallback |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition at multiple DPI values |
| Weapon panel | Partial | Global font fallback and other paths |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Partial | Font fallback and remaining paths |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Exact reset writeback integrated; arbitrary rasterized Z sync outstanding |

3 Done, 12 Partial, 1 Pending. Source changes only; compilation, regression execution and gameplay remain deferred.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu hud_native_thunk_executes_indexed_copy_and_oom`; `env RECOIL_HUD_WIDEN=1 RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 47 — ammunition font follows committed weapon-panel layout
- [x] Comparative verification in the supplied retail executable: weapon initialization calls its embedded text object's virtual font setter at 0x00413fb7 (return 0x00413fbd); the setter's CreateFontA returns at 0x004babf9. At that call, fourteen arguments precede the saved parent ESI and outer return. The weapon text object is at parent+0xe0, vtable 0x004d3a88; the existing verified layout setter publishes its text RECT with original height 12 or the rounded DPI height.
- [x] The existing GDI provider now selects font DPI from that exact committed rectangle for this caller, preserving original font dimensions if the transactional seven-image panel group falls back or if geometry is invalid. Other font callers, indirect font copies, and 100% remain unchanged. Source regression invokes registered CreateFontA for original, resized, invalid and unrelated layouts; existing measurement/copy tests retained.
- Weapon panel and ammunition: Done for the identified seven-state panel and its formatted count, including allocation rollback; render/gameplay validation still required. Unidentified CPU HUD and bitmap text paths remain separately Partial. No new retail code or data distributed.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state image group, DPI and OOM fallback |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Done | Validate formatted count and alignment for all weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Exact reset writeback integrated; arbitrary rasterized Z sync outstanding |

5 Done, 10 Partial, 1 Pending. No compilation, regression execution, CI or gameplay performed.
Fish: `cargo test --manifest-path runtime/Cargo.toml weapon_font_follows_committed_panel_geometry`; `cargo test --manifest-path runtime/Cargo.toml retail_text_font_scale_keeps_measurement_and_font_copy_consistent`; `env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 RECOIL_UI_TRACE=1 RECOIL_HUD_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 48 — bitmap-font space advance tied to atlas resize
- [x] Verified the supplied executable's font record initializer and parser call at 0x0046f0ab / 0x0046f0c7. The original parser at 0x0046f130 derives its space advance as floor(atlas_width / 95) - 1. Applying this formula after increasing the atlas size scales the one-pixel subtraction incorrectly (e.g. width 190 at 200%: original space 1 becomes 3 instead of 2).
- [x] Existing native atlas thunk computes the original advance and rounds it once at effective DPI; only a successfully published replacement returns that advance. A guarded call-site wrapper passes the value in the caller's own font record, and the parser wrapper retains the original parser's result/count/glyph rectangles, correcting the space field only when all 95 entries parse. Failure/OOM leaves retail spacing intact. No global mutable scratch, changes to the interpreter or resource layout, or additional framebuffer copies. Original 100% bypass preserved; reticles do not use the parser wrapper.
- [x] Regression source invokes actual generated x86 loader and parser wrappers with a synthetic atlas: OOM, original width, 200% space advance, partial parse failure; preflight test verifies malformed parser signature leaves all loader call sites untouched. Existing packed-color/blank-column and GDI measurement tests remain.
- Bitmap text: Done for identified native bitmap-atlas and measured GDI text paths, including space metrics and fallback. Unidentified CPU drawing, custom container sizing and interactive geometry remain separate Partial tasks; real font assets and fractional DPI glyph appearance still require local validation.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate known atlas/GDI text paths, space and glyph spacing at fractional DPI |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

6 Done, 9 Partial, 1 Pending. Source implementation only; no compilation, regression execution, CI or gameplay performed. No retail assets distributed.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_space_advance_follows_successful_atlas_resize`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader_checks_all_reticle_sites_before_patching`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load`. Compare opt-in scale 100, 150 and 200 in the menu/briefing/HUD with the same original installed game.

### P0 batch 49 — SHIELD background, label and live fill share one DPI transaction
- [x] Verified the owner-supplied retail initializer 0x0040eb00 (SHIELD config selected at 0x00410b69): owned parent at +0x1c, text at +0xd8, four-vertex gauge at +0x37c. Parent bind 0x413d30 receives screen deltas relative to 640x480; child binds 0x413990/0x413c10 use local offsets, and gauge stores its measured height/width at +0x138/+0x13c. The live update 0x411f10 clamps the fraction, multiplies by the stored height, and adjusts two vertices against the existing bottom. No simulation or value/threshold changes.
- [x] Opt-in native bootstrap verifies the full initializer fingerprint before modifying its three call sites. The parent wrapper preflights ownership, object types and child configuration extents; reuses the existing indexed/packed owned-image resize; preserves right/bottom anchor displacement and initial text font on allocation/format failure. Only after replacement publication does it reposition the parent and recreate its original font through the existing GDI provider at effective DPI. The initializer's private, otherwise unused-until-gauge-output stack local carries the committed DPI to the two child binders. They construct temporary local config fields (original text pointer retained, inclusive rectangle endpoints transformed through exclusive edges), then call the original layout routines, including their dynamic gauge extent writes. No permanent config mutation, global scratch, retail-image redistribution or per-frame work.
- [x] Regression source exercises the actual parent and both child wrappers via synthetic original binder/allocator/font stubs: allocation fallback, invalid gauge preflight, right/bottom displacement, font gated by commit, 100/150/200% local coordinates and inclusive bounds, unchanged input data. Existing GDI provider regression covers original-scale early SHIELD font as well.
- Health/shield: implementation Done for the verified SHIELD panel and live fill/label; real asset headers, 100/150/200% placement and depletion/recharge must still be validated. Other semantic HUD objects and CPU-only widgets remain Partial. No P1/P2 changes.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Other semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation/regression execution/gameplay deferred, no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu shield_ -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml weapon_font_follows_committed_panel_geometry`; `env RECOIL_UI_SCALE=200 RECOIL_HUD_TRACE=1 RECOIL_UI_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 50 — shared custom-screen vertical origin and TARGET markers
- [x] Verified TARGET's five independently owned image loads at 0x00410b8a..0x00410bca. Reuse the existing guarded native image resize before binding; target-arrow/marker placement reads selected image width/height after binding (0x00412117..0x00412274 and 0x004123cd..0x00412429), including edge bounds. No per-frame transforms or replacement pixels; individual resize failure retains original measured dimensions. Extend atomic loader-site preflight and regression to all five sites.
- [x] Shared custom-screen constructor 0x004b9540 selects vertical origin -40/0/60/144 for retail 400/480/600/768 heights. Extended mode 7 previously retained 144 at every height. Derive the same 480-high centering formula from actual render height and change only the verified mode-7 immediate at 0x004b96cc; leave 800x600, 1024x768 and unmodified retail startup untouched. Main menus and briefing (0x00403a92) use this constructor/loader; common image, button and text positioning (0x004b9bf2, 0x004b9cbf, 0x004b9dfa, 0x004ba165) reads the shared offset, so this introduces no separate mouse coordinate transform. Regression covers original/extended modes, exact instruction neighbors and signature rejection.
- Custom menus, briefing and hitboxes remain Partial: a shared vertical-origin correction is not full DPI scaling. Need ownership-aware image/state resizing, horizontal/aspect layout and measured text/hitbox checks for actual controls. HUD anchoring/CPU HUD remain Partial (additional gameplay widgets and CPU-painted paths). No game resources distributed.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects; five TARGET marker sizes now use measured placement |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | Vertical origin corrected; DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Vertical origin corrected; background and text geometry outstanding |
| Hitboxes | Partial | Shared origin corrected; complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader_checks_all_reticle_sites_before_patching -- --test-threads=1`; compare main menu, briefing and target markers at 1024x768, 1920x1080 with 100/150/200% DPI using original installed game.

### P0 batch 51 — filtered ARGB1555 key coverage and material alpha
- [x] Remove the linear/mixed filter rejection for verified packed ARGB1555 only. Immutable snapshot stays identical (exact key=0, non-key zero alpha=1, non-key full alpha=255). Nearest retains single-texture decode. Filtered draw mode 3 derives RGBA coverage/premultiplied RGB and one GL_ALPHA plane from that snapshot on GPU-cache upload. Both use identical filtering/address modes; zero coverage discards, RGB is normalized by coverage to avoid key-color fringes, and separately filtered native alpha (including zero key coverage) drives blend and alpha test. Non-key alpha-zero does not become key discard.
- [x] Cache tracks both GL objects and combined bytes; encoding changes for the same snapshot invalidate the GPU representation, both planes share eviction and transient cleanup, allocation failure returns without guest writeback. Ordinary RGB/nearest paths have no new texture allocation/upload or extra framebuffer copy. Actual performance not measured.
- [x] Regression source covers immutable submission/cache reuse through mixed-filter transition and key disable, filtered material alpha, edge coverage, key discard/depth, alpha-test rejection, sampler-state changes and switching one cached ID back to nearest. No execution yet.
- Transparency remains Partial: other alpha+key formats conservatively unsupported and Signal Lost remains unlocated. No change to software, interpreter, or unrelated P1/P2 behavior.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | ARGB1555 nearest and filtered integrated; other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_argb1555_keeps_native_alpha_distinct_across_filter_changes`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_argb1555_ -- --test-threads=1`; compare hardware keyed HUD and software at original and extended resolutions.

### P0 batch 52 — ordinary viewport draws import existing nonuniform guest Z
- [x] EndScene previously classified a nonuniform attached Z surface, but populated the sample array only for explicit preservation or mixed viewports. An ordinary single-viewport scene without a depth clear silently seeded default max Z instead. Always request exact samples when importing existing depth; matching uniform surfaces still use the scalar fast path. A leading ordered depth reset covering the transfer region bypasses the import entirely. Mixed viewport preservation rejects unsupported/busy depth instead of implicitly clearing gaps. Existing unclassified legacy fallback remains unchanged for ordinary scenes without explicit preservation.
- [x] GPU regression source exercises checkerboard attached depth through the actual ordinary EndScene path with no explicit clear or special preservation flag; occluded pixels retain blue while passing pixels become red. Existing partial/initial-clear, orientation and abort tests retained. Exact arbitrary rasterized Z export/shared GPU-to-guest depth is still outstanding, as is retail rear-view sequencing; do not claim either complete.
- Nonuniform import may cost more than the incorrect reset, while ordinary uniform/explicit full-clear paths retain the existing fast paths. Benchmark locally.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | ARGB1555 nearest/filtered integrated; other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Ordinary/explicit guest-Z import integrated; arbitrary rasterized Z export outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test ordinary_single_viewport_imports_existing_nonuniform_guest_depth -- --test-threads=1`.

