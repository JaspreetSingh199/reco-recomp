### P0 — Widescreen HUD composition
- [x] Native render-resolution initialization works in gameplay at 1024x768 and 1920x1080.
- [x] Framebuffer preservation restores HUD with RECOIL_D3D2_DIAGNOSTIC=preserve.
- [x] Experimental named-image widening thunk passed 10 HUD tests on i686 (f4b22a5); live 1080p widening did NOT fix green gaps.
- [ ] Trace actual named-image loader calls and rejection reasons; inspect direct locked-surface CPU drawing as well as Blt/D3D paths.
- [ ] Determine actual background layout and independently implement full-width composition using original assets; avoid stretching decorative end caps where possible.
- [ ] Make correct framebuffer persistence normal behavior after validation; preserve explicit clears and depth semantics.
- [ ] Retire or retain failed widening experiment only as an explicitly diagnostic option.
- [ ] Validate HUD across missions, weapon changes, damage, rear view, menus and transitions.

### P0 — Menu and briefing scaling
- [ ] Map menu, dialog, briefing, font and image layout routines.
- [ ] Apply consistent scale and anchoring, preserving original alignment.
- [ ] Transform input/hitboxes inversely where necessary; verify keyboard and mouse.
- [ ] Investigate recurring Signal Lost and missing briefing preview independently; cause not established.

### P1 — Widescreen projection
- [ ] Map retail camera projection/FOV and viewport setup.
- [ ] Correct aspect-dependent projection without changing simulation or original 4:3 behavior.
- [ ] Verify crosshair, rear-view projection, clipping and scripted cameras.

### Validation and release gates
- [ ] Run local i686 compilation and regression suite; user performs local commands, no Codex.
- [ ] Compare 640x480 and 1024x768 against retail/interpreter baseline.
- [ ] Validate 1920x1080, 2560x1440, 3840x2160; also 720p/800p/900p supported modes.
- [ ] Record screenshots, logs, actual gameplay performance and remaining defects.
- [ ] Preserve software renderer and default behavior when experiments disabled.
- [ ] Update both handoffs after each substantial batch; never touch main; every commit ends [skip ci]; no CI until 2027-01-01.

Deferred: replacement textures, HD HUD assets, custom archives and 32-bit replacement texture support belong to future mod support. Audio, timing and other rendering improvements are outside this initial milestone unless required to resolve a listed blocker.


## 2026-12-29 — reRECOIL compatibility batch 1: verified UI displacement and color load

Base HEAD `76cf0a116c7045c942c620d0b52b71334e5e59bd`. Handoffs and user-supplied 1080p `recoil-ui-full.txt` inspected. The latest trace has 40 UI_SCALE_BLT, 30 UI_GEOMETRY, 153 LOCK / 152 UNLOCK, no UI_FAST_CANDIDATE, and no VIEWPORT_CLEAR markers. In particular (412,414,559,443) became (0,288,294,346) at 200%; the quadrant heuristic confused an interior widget with a screen-edge anchor. CPU lock/unlock changes establish real guest writes, not which individual panel/font was drawn. A generic Blt caller is not sufficient to classify the owning layout or to change input hitboxes.

Reference research: supplied Play Recoil changelog (pasted 2026-12-28, 1.0.9.2 and 1.0.8.2 program/data changes; older retail/OEM/demo release history is historical context), installer manifest, extracted MIT license and executable consulted, never added to this repo. Supplied retail SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0; reference SHA256 ac892709695641e39880e045be31e6e7a48a92bf7bde5332ccdba1ac85e6d57b matches installer manifest. Comparative objdump: retail .text at 0x401000 size 0xca9e8 vs reference 0x13fe72; identical VMAs do not correspond. Retail 0x4a69e0 implements clipped sprite rectangles, invokes Blt returning at 0x4a6b0d; direct wrapper at 0x48f500 returns from this call at 0x48f538. Verified stack offsets from native COM entry argument_base: +0x44 for wrapper return, +0x5c for direct call above wrapper; require a matching direct CALL rel32 to wrapper for origin trace. Lock 0x4a8085 and Unlock 0x4a80ce have parent return at argument_base+0x20/+0xc respectively. Reference executable has a DPI-scale diagnostic string but does not establish address equivalence or a retail patch site. No reference instructions, replacement assets, patched executable or game code imported.

### Per-fix checklist

- [x] **P0 UI DPI displacement (runtime defect):** replace quarter-screen heuristic with explicit axis-anchor helper; generic interior sprites scale about their own center, and only within a small (32px) edge margin choose a provisional edge anchor. Reject transformations outside the target instead of forcibly shifting sprites; the existing raw rectangle then remains. Explicit 100% identity and original resolution caps unchanged, still opt-in via RECOIL_UI_SCALE. Regression reproduces the actual traced rectangles and validates checked bounds. This is a safer experiment, NOT a completed semantic HUD/menu layout.
- [x] **P0 CPU/Blt evidence:** UI_SPRITE_ORIGIN now reports verified direct owner return above the generic wrapper; UI_SURFACE_LOCK/UNLOCK logs parent return. Bounded and trace-only. Need local trace with scale 100 and 200, including menu/briefing and gameplay (separate logs).
- [x] **P0 framebuffer persistence (runtime defect):** modern explicit render-resolution path now seeds guest color before GPU draws unless a successful guest color+depth clear was requested; one-shot pending clear flags consumed after successful scene, cleared on abort. Full viewport depth-only Clear supported by keeping guest color; color-only, partial or post-geometry clears remain unsupported (no shared nonuniform depth). `RECOIL_D3D2_DIAGNOSTIC=compose` enables normal explicit-clear-aware color composition even at original resolution, `clear` compares legacy implicit-clear behavior, existing `preserve` force override retained for isolated diagnosis. Retail-resolution default without explicit render override, software renderer, native acceleration/fallback unchanged. CPU writes before EndScene become the seed; GPU still clears depth independently as before. No claim of mid-scene CPU/GPU ordering or nonuniform depth import. Added pure policy/lifetime and synthetic GPU seed orientation/clip regression source. Modern composition adds guest decode/upload cost; previous 166.545 FPS baseline is not a measurement of this change.
- [ ] **P0 semantic anchoring / widened backgrounds and CPU HUD/fonts:** trace owner + map actual retail layout, hit-test and CPU pixel loops; the reference changelog describes GPU HUD rendering, flexible layout, scaled menus, and revised images; original assets retained. Existing experimental named-image widening did not fix gaps. Do not infer asset shape or copy reference HUD/data. Need UI origin traces and actual named image names/widths.
- [ ] **P0 menu/briefing/hitboxes:** reference documents left-aligned vertically centered menus, non-antialiased 100% text, scalable dialog/briefing and font selection; map retail widget layout and bounds together before applying transforms. Current experimental sprite scaling does not fix CPU text, menu hitboxes or preview. No global input scaling.
- [ ] **P0 transparency/occlusion:** reference reports a retail transparent polygon capacity issue and visibility defects, separate from runtime color-key/alpha and implicit color clearing. Existing key/filter fixes retained; no evidence yet for shared-world occlusion, depth retention or exact polygon cap patch. Preserve explicit depth/alpha/cull state; compare scene captures and reference retail behavior.
- [ ] **P0 Signal Lost and objectives:** no verified equivalent reference changelog entry for persistent Signal Lost; other objective panel/map/readout and camera/HUD state bugs are retail candidates. Need retail objective/lock text selection and call trace; no blind suppression of messages.
- [ ] **P1 camera FOV/projection and HUD map aspect:** reference calibrates FOV for new aspect groups and corrects independent X/Y map scale; no matching retail routine identified. TL coordinates already projected, so avoid scaling all 3D vertices.
- [ ] **P1 time and simulation:** reference describes 25 Hz-equivalent gameplay at up to 200 FPS and real-time weapon rates, damping, handling, heat/freezing, pickup motion, weather, AI, turret turning and mouse steering. Runtime frame cap only controls presentation/guest cadence; prove update step and time sources at 25/60/120 before changing simulation. No global sleep/time spoof or copied binary patch.
- [ ] **P1 weapons/AI/physics:** reference also describes collision nearest-hit and swept motion, underwater/mode handling, beam and projectile lifecycle, enemy targeting/range/activation, carrier/self-hit, fire timing, animation and pickup/reward issues. These are reported retail defects or fan changes, not confirmed runtime regressions. Need independent retail reproducer, routine mapping and synthetic regression per issue. Do not rewrite simulation architecture or change balance by assumption.
- [ ] **P1 input:** focus restoration, modifiers, mouse-only bindings, mouse steering, joystick axes/force feedback are reference retail candidates; compare runtime host events and original DirectInput/Win32 behavior first.
- [ ] **P2 audio/movie:** reference notes engine audio/channel sharing, objective ducking, sound state, audio device failure, movie/skip/focus and local codec issues. Validate existing compatibility providers on installed game; no bundled codec/music or ownership/media architecture changes.
- [ ] **Additional reference program fixes:** save/load lifecycle and validation, texture memory and display recovery, resource exhaustion/memory safety, difficulty and script crashes, network protocol/lobby, settings/localization and window behavior need distinct reproductions. New gameplay mechanics (brake, New Game+, reticle variants, aim assist, etc.) are features, not required compatibility fixes. Multiplayer protocol changes deferred; do not break retail compatibility. Older demo/OEM changes are not evidence of a defect in final retail.
- [ ] **Reference data sections:** mission geometry, visibility/placement/patrols, animation/model corrections, map outlines, sounds, revised HUD/32-bit images and true-color textures are data changes, not safe drop-in runtime fixes; do not distribute or reconstruct them. Deferred to separate mod support with lawful user-provided content.
- [ ] **Validation:** user runs all Rust/i686/EGL compilation and gameplay, no CI/Codex. Never touch main; only work/native-x86, every commit ends [skip ci]. Require legitimately acquired installed game.

```fish
git pull --ff-only origin work/native-x86
fish -n runtime/tools/play_recoil.fish
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test composition_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test ui_sprite_rect -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 RECOIL_COMPOSITION_TRACE=1 RECOIL_SPRITE_OFFSET_FIX=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'UI_SPRITE_ORIGIN|UI_SCALE_BLT|UI_SURFACE_|COLOR_LOAD|VIEWPORT_CLEAR|UI_GEOMETRY|HUD_BLT' "$log" > /tmp/recoil-ui-composition.txt
```

Repeat with UI scale 100, then original 640x480 with diagnostic compose and without any diagnostic, then software (omit --hardware). Keep logs separate. Compare normal modern composition against explicit diagnostic clear/preserve. Benchmark uncapped separately with traces disabled and RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=120; test menu interaction, mission briefing, HUD/background, depth/transparent world and Signal Lost. No local compile/test or actual FPS run performed in this batch.


### reRECOIL batch 2 — presentation/hitbox and focus input parity

Batch 1 pushed and verified as `8c0a48682729e118a90b824475caab5cd27968df`. Source audit found a separate host/runtime bug: direct SDL surface presents an aspect-fit picture, but only the native frontend (not the legacy menu or uncaptured cursor) previously inverted that mapping. The software SDL renderer already translates absolute events through its logical size. Shared integer aspect-fit rectangle and inverse transform now cover both host menu modes and uncaptured cursor, account for differing window/surface pixel dimensions, reject clicks in bars, and leave captured relative DirectInput motion alone. SDL relative-motion scaling is disabled on the software SDL presenter to match device delta semantics across presenter scale changes (SDL2 documentation: https://wiki.libsdl.org/SDL2/SDL_HINT_MOUSE_RELATIVE_SCALING and https://wiki.libsdl.org/SDL2/SDL_RenderSetLogicalSize). Original same-size coordinates are identity. Retail menu widget/HUD-specific scaling is still unimplemented.

- [x] Runtime direct-surface absolute mouse/hitbox mapping and bars; regression source exercises 640x480 identity, 1920x1080 letterbox, high-DPI window/surface mismatch, 4:3 window with 16:9 frame, boundaries and zero size.
- [x] Runtime input focus/menu transition: clear stale buffered key-down events instead of replaying them on next poll; synthesize releases for both held keys and queued transitions (guest may already have consumed earlier press), clear motion and button snapshots as before. Regression tests focus release, fresh press, and existing quick click buffering. Does not fix retail modifier-binding logic or every focus/movie skip defect.
- [x] Mouse sensitivity presentation dependency: request raw relative motion from SDL software renderer; no new multiplier, no change in guest timestep. User must compare software/hardware steering at matching and mismatched host/render resolutions.
- [ ] Retail frame-rate independent simulation and native game timer changes are still blocked on per-frame guest update and reference mapping. Existing provider QPC uses 100ns monotonic elapsed ticks / 10MHz frequency in live runtime; timeGetTime/GetTickCount use process-relative monotonic elapsed milliseconds. Do not change these providers to fake retail simulation time. At 25 FPS use baseline comparison for investigations; 60/120/uncapped behavior not proven simulation-equivalent.
- [ ] DirectSound review: existing PCM buffer copies/duplicates have independent state, format and length validation, queue-only SDL output and a no-driver return on failed audio device. No evidence yet of which retail engine/beam/ducking/movie behavior needs correction, so no speculative audio or codec patches.
- [ ] All remaining batch 1 items (semantic retail UI, fonts, wider background, briefing, Signal Lost, projection, actual simulation, game audio/movie and gameplay bugs) remain open pending local validation and mapped retail routines.

Validation in Fish (existing i686 SDL setup):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test live_input_ -- --test-threads=1
fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --resolution 1920x1080
```
Test original render size in a 16:9 window, click native frontend and legacy menus at edges and center, resize, use Alt+Tab while pressing movement or mouse button, then return, verify no stuck controls. Repeat software and explicit 1920x1080 render size. Compare captured steering at different window sizes. Use previous batch's trace command (with scale 100 and 200), and compare 25/60/120 FPS missions by wall-clock travel, weapon/AI rate, objective time. No local compilation or test run; no new dependency, retail assets/binaries, or game architecture change, no CI/Codex, main untouched.


### reRECOIL batch 3 — original-mode guard and explicit depth clear priority

Batch 2 pushed and verified as `2c770474684437839f8e7ad002118cf3a4753ed6`. Follow-up source review found two boundary cases in batch 1: an explicit original-size render override (e.g. 1024x768) was classified as modern, and a successful full-viewport depth clear could still be replaced by an old uniform value from the attached guest depth surface.

- [x] Automatic composition now only activates for an explicit render resolution exceeding 1024x768 in either dimension. Original-size overrides retain legacy default; use diagnostic compose to request normal preservation there.
- [x] Successful explicit viewport depth clear wins over attached-surface import (depth remains 1.0); when no explicit depth clear occurred, keep existing uniform-depth import. This is limited to the existing deferred full-viewport pre-geometry clear model; arbitrary interleaved clears and nonuniform depth contents still unsupported. Expanded pure regression coverage.
- [ ] Retail historical known-issues follow-up: the published final-retail section specifically identifies Easy/Hard archive-only lookup fallback, effects-volume linear/log gain mismatch, pickup instance exhaustion, old CPU time precision/zero-delta motion, paletted uniform-transparency software errors, and script texture-scroll crashes. These are additional targeted reproduction candidates, not proven compatibility-layer failures. The provided retail executable contains no plain ASCII Signal Lost label; message lookup/resource path must be investigated rather than removing a guessed draw. No fallback behavior or ownership/media changes made.
- [ ] All pending items in prior checklists continue; no local test or gameplay execution. Use `composition_` test filter and the same Fish commands from batch 1, including explicit 1024x768 both with and without diagnostic compose. Only work/native-x86, no CI/Codex, user-owned installed game required.


### reRECOIL batch 4 — valid extended-video selector and indexed texture transparency

Starting HEAD: `95866973ac6233f815cfc47993c9ff753b222647`. Static comparative investigation: retail mode setters accept only 2..7; the layout setter's default branch writes zero to the selected-mode field. The existing extended-resolution hook wrote synthetic IDs 8..13, which can reach that invalid branch and skip retail menu selection logic. This is a runtime-introduced compatibility issue, not a demonstrated retail bug.

- [x] Extended render overrides retain a valid high-resolution retail selector (7) while both checked mode setters install the independently requested dimensions. Validate both original entry signatures before changing code; only modern explicit modes add the second hook. 800x600/1024x768 and default startup keep prior behavior. Regression covers all supported modes and rejects unknown ones. This is a candidate fix for inconsistent UI geometry, not proof of a Signal Lost fix. Validate mode changes/menu transitions, HUD and software/hardware parity locally.
- [x] GPU conversion now supports an explicitly keyed indexed 8-bit surface, testing the raw palette index rather than RGB equality; palette edits and guest writes invalidate decoded snapshots correctly. Padded rows, duplicate RGB entries, keyed/unkeyed snapshots and out-of-range keys covered. No new advertised texture capability, no asset changes, no changes to packed RGB565 hot path. DirectDraw software color-key blits already compare packed source bytes. Retail paletted uniform-transparency bug is separate and remains unverified.
- [ ] P0 semantic HUD/menu anchoring, CPU HUD/font scaling, weapon panel, rear view, briefing, guest hitboxes, Signal Lost, full-screen background and occlusion: not completed; use fresh caller/parent traces and compare render/logic dimensions. P1 simulation/projection and P2 remaining fixes still open; do not equate renderer changes with gameplay fixes. No local build/test run, no CI or Codex, no retail redistribution. Existing verified retail image guard and ownership requirements remain.

Fish validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test extended_render_modes_keep_a_valid_retail_selector` and same command with `indexed_texture_key_uses_index_and_preserves_palette_changes`. Compare explicit 1920x1080 at scale 100/200 with 1024x768 and original default; test menu transitions and both renderers.


### reRECOIL batch 5 — host timer phase and pre-clamp audio output gain

Batch 4 pushed as `0f83a5d04a0242cfc0379336f2cb4eeb072724ba`. Two independently identified provider defects are addressed; neither is a claim that the retail executable's frame-dependent game simulation has been corrected.

- [x] The interactive Win32 WM_TIMER pump now advances a late timer to the first future deadline on its original interval phase, coalescing missed deadlines rather than accumulating lateness or replaying stale ticks. Earliest due timer wins rather than lowest handle/ID. Keeps one timer message per empty queue/pump, existing minimum interval and uncapped presentation unchanged. Regression covers late, exact, early and long-stall deadlines. Verify menu/mission timers at 25/60/120 FPS and focus changes.
- [x] DirectSound host output volume now applies to the floating-point mixed bus before i16 saturation instead of reducing already-clipped samples. The per-buffer DirectSound dB/pan and primary-device gain remain unchanged. Regression mixes two loud opposite-polarity samples and checks half/full/mute gain. This fixes runtime output clipping only, not the retail effects-volume linear/log mapping defect from the changelog.
- [ ] Retail-specific simulation timing, physics, weapons, projectile, AI, turret, camera, weather, particles, animation and zero-delta fixes remain unverified; changing QPC, timeGetTime or global frame rate is not an evidence-backed replacement. Movie skipping/sound effects gain and the remaining P0/P2 checklist items still need mapped call sites and test evidence. No replacement assets, no ownership/media modifications, no CI/Codex or local test execution.

Fish filters: `live_timer_coalesces_missed_ticks_without_deadline_drift`, `directsound_host_gain_precedes_mix_saturation`. Run with the existing i686 interactive,d3d2-gpu-test features. Compare RECOIL_AUDIO_VOLUME=50 vs 100 and muted audio with simultaneous effects; no gameplay claims before validation.


### reRECOIL batch 6 — true-color texture alpha and mask semantics

Batch 5 pushed as `2aeb451a57790bed7200e920bb54fb92f756f6aa`. The DirectDraw GDI staging converter intentionally returns opaque BGRA; the hardware texture fallback previously reused it for 24/32-bit surfaces, discarding a declared alpha channel and ignoring nonstandard RGB masks. This is a runtime defect for those accepted surface descriptors; the original retail gameplay path is primarily 16-bit.

- [x] Hardware texture snapshots of RGB 24/32-bit surfaces now decode declared disjoint contiguous color masks, preserve alpha when declared, and support a packed source key on non-alpha surfaces. Validate backing span and key width, skip pitch padding, reject ambiguous combined native alpha + coverage key as with 16-bit. Independent implementation; no retail data or new capabilities advertised, no change to the common packed 16-bit upload/renderer or GDI window staging.
- [x] Regression tests include partial/zero/full alpha, keyed/unkeyed snapshots, padded rows, 24-bit keys and invalid mask layouts. Source reviewed only; user compilation and GPU validation pending.
- [ ] Comparative timer inspection: retail imports timeGetTime and QPC; the supplied reference additionally imports multimedia timer period APIs and uses different timing routines. Our provider already exposes process-relative monotonic time, which avoids wall-clock/Windows uptime dependence but does not repair guest float accumulation, zero-delta movement or simulation formulas. Do not patch generic time APIs or copy reference binary code. Existing MCI/AVI providers intentionally return unavailable/unsupported and the original fallback is preserved; actual playback requires design approval/new backend and user-owned media, not an invented success. No claim that movie skipping or pure retail physics fixes have landed.
- [ ] Remaining P0 HUD/weapon/rear-view/menu/briefing/CPU font scaling and semantic hitboxes, Signal Lost, full-screen background and occlusion need updated caller evidence at valid mode 7. Remaining P1/P2 checklist unchanged. No local compilation, no CI/Codex, no main changes.

Fish filter: `wide_texture_snapshot_respects_alpha_masks_and_source_keys`; run full i686 test suite and normal 16-bit software/hardware comparisons first.


### reRECOIL batch 7 — measured retail text DPI scaling

Starting HEAD `1f3178a3b71296031c9ce3b5cfa95e56e10863fe`. Comparative disassembly: retail direct CreateFontA return 0x4babf9 stores the text object's font, its two indirect creators at 0x4ba8c7 and 0x4baa36 clone a LOGFONT via GetObjectA, DrawTextA CALCRECT at 0x4bacdf feeds the text sprite allocation, and GetTextExtentPoint32A at 0x4bb31c feeds the object's position and bounds. The reference changelog describes scaled menus/briefings/fonts; the supplied reference binary also has separate text measurement and draw routines, rather than a presentation-only scale. These findings support scaling the actual retail font selection, not stretching its raster after layout.

- [x] Explicit high-resolution UI scale now reaches the verified retail text object's fresh font creation. Signed LOGFONT height, width (including zero automatic width), rounding and safe size cap preserved; indirect clones retain the measured size rather than multiplying again. Default/100% and unrelated GDI callers unchanged. Font scaling is configured on native startup only after existing retail image hash and resolution hook validation, so interpreter behavior remains unchanged. Both fallback bitmap and local system-font metrics/drawing receive the same font.
- [x] Generic sprite scaling now excludes the audited text-object draw returns 0x4bb4fe and 0x4bb527 when verified native font scaling is active; the checked wrapper origin is recovered for this exclusion as well as tracing. No stack inspection added to the normal default render path. Unknown draw origins remain unclassified; other sprites keep existing experimental policy. Regression invokes CreateFontA, GetObjectA, CreateFontIndirectA, GetTextExtentPoint32A and CALCRECT using deterministic bitmap metrics, checks exact dimensions and clone identity, unrelated callers, caps and owner classification. Not compiled/run here.
- [ ] P0 full semantic anchoring, bitmap-only HUD, weapon panel, rear view and CPU pixel loops remain open. Text sizes are now integrated with retail measurement but scaling long labels may affect fixed-size dialog bounds or overlap icons; check menu and briefing, click labels and buttons, software/hardware parity and 100/200% traces. No claim of a complete guest hitbox transform, smoothing, Signal Lost fix or full widescreen layout. Existing retail resource data unchanged; no bundled fonts/assets, no ownership bypass. No local compilation, CI or Codex.

Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test retail_text_font_scale_keeps_measurement_and_font_copy_consistent`; launch with prior 1920x1080 UI_SCALE=100 and 200, RECOIL_HUD_TRACE=1 and RECOIL_UI_TRACE=1; compare UI_FONT_SCALE, HUD_FONT_CREATE/RESOLVE, UI_SPRITE_ORIGIN, UI_SCALE_BLT and visual/click behavior. Disable system fonts with RECOIL_SYSTEM_FONTS=0 for comparison.

### Expanded reRECOIL batch 8 — HUD background loader coverage (source integrated, local validation pending)
- [x] P0 widescreen background hook: comparative retail disassembly shows the shared loader at 0x46d900 tries the archive at 0x46d904 (0x46dd30), then the fallback at 0x46d911 (0x46d940), before common normalization. The previous opt-in hook only covered the first call. Independently implemented signature-checked wrappers for both, preserving original loader order, null and allocation-failure behavior. Both signatures checked before changing either call.
- [x] P0 exact asset selection: retail archive lookup uses case-insensitive comparison; match the eight ASCII characters of topstrip/iconback case-insensitively and require a terminator. Widen only above 1024 pixels; original 640/800/1024 modes remain untouched. Owned packed indexed/16-bit buffers only; no new or replacement assets. Existing RECOIL_HUD_WIDEN opt-in and verified executable gate remain.
- [x] Regression coverage: synthetic executable page validates both rel32 call targets and rejects mismatching fallback without changing primary; x86 thunk smoke test exercises mixed case, indexed and packed pixels, original width, exact name and allocation failure. Helper tests cover original modes. Not compiled or executed in connector session.
- [ ] P0 verify real HUD strips, spacing and fallback selection in local gameplay at 1280x720/1920x1080 with RECOIL_HUD_WIDEN=1; auxiliary/compressed images, weapon/rear-view layout, CPU HUD widgets, menus and matching hitboxes remain separate and unverified. No claim that the visual HUD defect is resolved.
- [ ] P1/P2 remaining checklist unchanged: avoid speculative guest physics/timing patches until individual retail callers and local traces establish semantics. No architecture change, no retail binaries or assets committed.

### Expanded reRECOIL batch 9 — DirectDraw destination-key composition (source integrated, local validation pending)
- [x] P0 runtime transparency/occlusion defect: stored destination keys were ignored/rejected in Blt/BltFast. Implemented destination-key matching against existing destination pixels, alongside source-key rejection, in both paired row and clipped/stretch paths. Preserve original pixels, overlap snapshot, pitch padding, and unkeyed non-overlap fast copy. Fill+key combinations rejected; missing requested key returns DDERR_NOCOLORKEY.
- [x] DDSURFACEDESC destination key accepted at creation and both single-value keys returned by GetSurfaceDesc with corresponding flags. Existing SetColorKey/GetColorKey semantics retained; color ranges and override flags remain unsupported. Behavior checked against Microsoft DirectDraw API documentation (SetColorKey/BltFast), not copied third-party implementation.
- [x] Regression source: provider Blt/BltFast with both keys and missing-key error, clipped stretch, padding, and descriptor create/roundtrip. Not compiled or run here.
- [ ] No evidence yet of destination-key draw flags in the captured retail HUD path; this is a runtime API fix, not a verified fix for HUD transparency, 3D occlusion or Signal Lost. Local differential rendering tests still required. P1/P2 gameplay fixes remain deferred where no individual verified routine/caller or reproducible timing evidence exists; preserve existing architecture and defaults.

### Expanded reRECOIL batch 10 — Win32 DrawText accelerator width and raster semantics
- [x] P0 provider text layout: verified retail uses DrawTextA CALCRECT (0x400) and CALCRECT|NOPREFIX (0xc00) in its text-object routines. Existing implementation counted all ampersands as ink, inconsistent with Win32 default prefix processing. Implemented literal escaped ampersands, NOPREFIX, HIDEPREFIX, and measured accelerator positions across wrapping/CRLF; same layout feeds CALCRECT and both font renderers. Clipped measured-cell underline rendered on bitmap and system font paths. GetTextExtentPoint32A still measures literal bytes (correct separate API). No invented guest hitbox transformation.
- [x] Regression source runs wrapping and flags, CALCRECT width for the same marked string under both retail flag combinations, and checks actual fallback raster underline versus hidden mode. No local compilation or test execution here. Underline position is a cell-baseline approximation, not exact font-specific native metrics. No expanded DBCS/prefix-only support or retail text replacements.
- [ ] Local menu/briefing comparison still required, especially legacy labels at 100/200%, hitboxes, CPU-only HUD, fixed dialog geometry, Signal Lost and full semantic anchoring. P1/P2 individually mapped game defects remain pending per prior checklist; no speculative guest simulation changes, no architecture/ownership changes.

### Expanded reRECOIL batch 11 — verified-scale legacy Win32 menus and matching hitboxes
- [x] P0 host legacy Win32 menu overlay: scale font cell geometry, bar, popup, separators, margins and hit rectangles using the verified native UI scale (render size policy still caps original modes at 100%). Use one row layout for rendering, hover and click. Escaped ampersands occupy one cell and accelerator underline is rendered, using shared GDI prefix parsing. Existing frontend and raw relative mouse motion untouched.
- [x] P0 nested menus: fix stale submenu path when selecting a sibling; toggle an already open branch; flip nested popups left where needed and keep the popup origin in the viewport. Oversized menus still clip rather than scroll. Scaled framebuffer DrawMenuBar fallback uses same cell geometry; original-size framebuffer fallback retained. Only bar pixels are changed, packed surface padding and other pixels preserved by GDI conversion.
- [x] Regression source checks exact 200%/original-mode rectangles, edge hit-testing, escaped ampersand width, nested popup positions and sibling/repeated selection. Static comparative import check: both supplied executables use SetMenu and GetSystemMetrics, reference also imports GetMenu/GetCursorPos/ScreenToClient; its changelog describes scaled in-game menus/briefing. This batch fixes a runtime's independent legacy Win32 menu path, not those retail custom screens. No local build or tests.
- [ ] P0 retail custom menu/briefing/weapon panel/rear view/CPU HUD placement and hitboxes, Signal Lost, 3D occlusion remain open; require caller/geometry evidence. Do not treat host menu fixes as verified game screen fixes. P1/P2 remaining checklist unchanged. No architecture, ownership or assets changes. User runs local tests; no CI/Codex.
Fish filter: `legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path`. Compare original size and explicit 1920x1080 at RECOIL_UI_SCALE=100/200; test top/sibling/deep popup selection and edge clicks without changing raw captured steering.

### Expanded reRECOIL batch 12 — CPU/GDI framebuffer channel masks
- [x] P0 runtime color/fidelity: wide 24/32-bit GDI staging and presentation now decode declared RGB masks instead of assuming byte-ordered BGR; reject overlapping, sparse, missing or out-of-word masks. Preserve conventional BGR decode shortcut and existing SIMD RGB565 path.
- [x] CPU-drawn text/menu/DC writeback packs channels into the actual destination masks, preserves unused bits of changed wide pixels and native alpha/packed bytes of untouched pixels, plus pitch padding. A newly drawn GDI pixel uses the supplied staging alpha (normally opaque), not texture alpha blending. This completes the CPU counterpart of batch 6's wide GPU texture handling; original 16-bit paths are unchanged.
- [x] Regression source exercises swapped RGB byte order in 24/32-bit, non-byte-aligned 10:10:10:2, alpha and unused bits, padding and invalid masks. Not compiled/run; retail gameplay is predominantly 16-bit, so this is not evidence that it fixes Signal Lost or original HUD occlusion. Relevant to the changelog's true-color rendering feature without advertising new capabilities or copying assets.
- [ ] P0 custom CPU HUD loops, semantic anchor/weapon/rear-view layouts, game menu/briefing hitboxes and Signal Lost remain open. P1/P2 checklist remains unchanged where individual routines/callers are unmapped. User tests with `directdraw_wide_dc_honors_masks_and_preserves_padding_and_unused_bits`; compare original 16-bit parity. No architecture, licensing, CI/Codex or main changes.

### Expanded reRECOIL batch 13 — DirectSound partial PCM unlock
- [x] P2 runtime audio defect: DirectSound Unlock reports bytes actually written, which may be less than the reserved Lock region (Microsoft IDirectSoundBuffer::Unlock contract). Previous provider required exact lengths and rejected legitimate partial streaming updates. Accept bounded counts for each original pointer, including zero-byte commits; read both ranges before publishing to shared PCM snapshot. Reject changed pointers/oversized counts without clearing the lock or altering PCM.
- [x] Regression source covers wrapped region partial commits, invalid count/pointer preserving snapshot and lock, duplicate lock exclusion, playback through shared duplicate storage and zero-byte commit. No local compilation/run. Host queue architecture, original buffer formats, gain and playback timing unchanged.
- [ ] This is a DirectSound provider fix, not proof of fixing reference changelog retail sound-group bursts, linear/log effects gain, focus recovery, movie skip or MCI/AVI playback. Both supplied binaries reference DSOUND.dll and use MCI/AVI imports; reference also imports timeBeginPeriod. Existing unavailable-device/media fallbacks retained. No fabricated success, media/ownership bypass, new architecture or redistributed assets. Remaining P0/P1/P2 checklist still open where evidence is missing. Fish filter: `directsound_unlock_commits_only_written_bytes_in_both_wrapped_regions`.

### Expanded reRECOIL batch 14 — native bitmap atlas font DPI (integrated, unverified locally)
- [x] P0 comparative retail evidence: the font-only call at 0x46f0ab invokes the generic image loader, then the caller applies its font key flag and parses glyph columns at 0x46f130. Both the measurement routine at 0x46f260 and raster loop at 0x4c7f00 use those parsed glyph rectangles plus the same image height/space metrics. The reference changelog explicitly scales bitmap HUD/menu text at modern modes. Independently scale the owned packed 16-bit atlas BEFORE the retail parser, not individual glyphs or a finished text sprite; both dimensions use the verified effective UI percentage and the source column/key values are preserved by nearest-neighbor sampling.
- [x] Native startup installs a checked rel32 wrapper at this single call site only when UI scale exceeds 100, reusing existing executable-page patch/guest CRT allocation design. Original modes and 100%, interpreter, user installation, and unrelated image loaders stay unchanged. Validate dimensions, pitch, ownership, packed format and absent auxiliary buffers; unknown layout, null or allocation failure leaves original image intact. Publish fully initialized replacement before freeing original. No replacement assets or copied reference code.
- [x] Regression source invokes the actual x86 wrapper using a synthetic two-row keyed-column atlas and stub guest allocator: 150% rounded 3x2 to 5x3, both axes, exact packed colors/column separation, original width/height preservation at 100%, unsupported flags, OOM and null loader. Not compiled/run. No claim that all retail font images meet the strict header guard or that the original parser succeeds after scaling on actual assets; test menu, briefing and HUD at 100/150/200% with user-owned installation. In particular the parser derives space from atlas width, so spacing may differ slightly from exact scale; fixed-size caller rectangles still need local validation.
- [ ] P0 full semantic HUD anchoring, weapon and rear-view panels, custom menu/briefing hitboxes, Signal Lost and 3D occlusion still open. P1/P2 game-specific simulation/audio/script bugs need individual routine evidence and local parity runs. No architecture changes or CI/Codex. Fish filter: `font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load`; launch with prior UI flags and look for NATIVE_BITMAP_FONT_SCALE. If glyph parser errors or text overlaps, revert to UI_SCALE=100 for clean comparison.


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

