# Current native-x86 handoff — 2027-01-01

Baseline before documentation modularization: `1cf52bed0c3fd8af4bcbbf29458b6cb454d61f7f`.
Branch `work/native-x86` only. P0 recorded implementation 100%; P1 0%; P2 10/12 (83.3%). Implementation is not validation.

## Modularization checkpoint
M2 complete source extraction: 329 arms, 357 inline helpers, 32 handler fragments <=500 lines; registry invoke exhaustive and 369 lines. Static expression and enum coverage verification passed; local compilation/performance pending. Source round-trip passed; native build/test pending. M3: D3D2 split into 15 fragments (32-line root, max 499 lines); exact source reassembly passed, local validation pending. M4: AVI/audio/VFW/GPU C split; exact reconstruction passed, C build dependency tracking updated, compilation pending.

M5: loader, PE, live, frontend and main source fragments extracted; exact round-trip passed, compilation pending.

M8–10: research documents indexed, diagnostic archive index added, manual size audit added; the registry is now split, and two native-memory exceptions have exact audit caps.

M6/M7: native-memory and regression fragments extracted; only indivisible menu-button assembly and captured boundary method remain as explicit exceptions. Mechanical round-trip passed, local compilation pending.

Image mapper regression module extracted; all ten planned modularization batches implemented. Run the full local size audit, build/regressions and performance check before resuming P2.

Final remote audit: all 327 tracked source/documentation files at 6a44c1a were read with matching blob IDs; two registration tables exceeded the 500-line target and an extra trailing blank line exceeded the captured-boundary cap. Both registration tables now use ordered, expression-only include arrays (Rust 2021 array iteration; exact tuple text/order preserved), and the blank line was removed. The two approved exceptions remain 875 and 565 lines. Static include-path checks passed; local compile, tests and FPS validation remain pending.

## 195E provider trace
Opt-in RECOIL_WARNING_AUDIO_TRACE correlates duplicate storage, accepted volume and Play state (PCM length, cursor, focus and flags). Diagnostics only; no root cause confirmed. Local compilation and playback pending.

## 195F queued one-shot completion
Retail voice dispatch checks DirectSound GetStatus PLAYING before reusing a buffer. The shared mixer previously retired one-shots at PCM submission, ahead of host consumption. Track the precise last submitted host frame and retain PLAYING/clock ownership through the queued tail; retire on consumption, Stop, Release or output failure, and resume mixing on an explicit seek. Added synthetic queue/status/replay/seek/cleanup regression. Existing SDL shared-queue limitation remains: already submitted samples cannot be selectively recalled. This is a confirmed provider timing gap, not a confirmed cause of the retail warning silence. Local compile and gameplay/audio playback pending.

## 189G codec frame reservation integrity
Exact in-flight frame request is retained until completion; a mismatched/duplicate completion cannot publish output or consume another reservation. Quarantine discovered during a callback prevents publication, and failed size-header staging uses the same completion cleanup. Regression source covers mismatched output, duplicate completion and quarantine. Local execution and actual codec dependency/dialog validation pending.

## P1 196A–D static projection mapping
User authorized independent P1 reverse engineering while remaining P2 evidence blockers await Pauline. Verified constructor, angle and zoom fields, aspect callers and frustum path in the supplied PE. See [camera projection evidence](../docs/P1_CAMERA_PROJECTION.md). No runtime patch or implementation percentage change; 196E–H and live camera identification remain open. Pauline has the original ISO, installed game and Wine files; local diagnostics may use these without distributing them. Local compilation and runtime comparison pending.

## P1 197 secondary camera research
197A scope audit: prior manual/config evidence identifies Target Window, not independent rear view; no separate camera feature added. 197F script command dispatch mapped; CameraSetFOV inputs are degrees and converted to radians, activation/window/world and clip setters identified. 197C/E partial: SENSOR active/full rectangles, margin clamp, two virtual render wrappers and primary camera1 binding mapped; secondary camera node and minimap world transform remain unverified. See [197 evidence](../docs/P1_SECONDARY_CAMERAS.md). No implementation percentage change. 

## P1 198 timing foundation
198A/B/D static mapping: frame dispatcher, callback traversal, raw/scaled clocks and representative delta consumers. The 125 ms clamp limits delta, not FPS. Fixed-per-call HUD telemetry is not proof of fixed-step gameplay. See [198 evidence](../docs/P1_TIMING_FOUNDATION.md); no runtime changes or implementation percentage movement. Next: 199 handling identity mapping. Keep new research in focused files under the 500-line modularization target.

## Resume order
- P2 first; local Pi/Qwen may perform baseline validation and actionable P2 work. Keep P1 paused until user resumes it.
- See ../../AGENTS.md, ../docs/NATIVE_MODULE_MAP.md and ../docs/REFACTOR_BACKLOG.md. No gameplay/ABI/provider behavior changes during refactors.
- Then resume warning audio provider comparison (195E research label; checklist 195B–D remain open). Existing 195B snapshot diagnostic commit 446f2d8. Compare DuplicateSoundBuffer, GetStatus, SetCurrentPosition, SetVolume, Play and Stop against the observed retail call sites. Static research in chat mapped backend dispatch 49fa10, DirectSound instance selection 49f830, DuplicateSoundBuffer call 49f8f9, status 49fc0a, volume 49fc69, cursor 49fc77, Play 49fcc7. A non-null instance return is not proof of playback; no root cause or fix confirmed.
- Remaining SEH nonlocal/nested/collided transfer requires safe host-frame architecture and evidence. Owner drawing requires actual callbacks (not present in seven inspected codec standard dialog templates); configuration/About and dynamic codec dependencies need local trace. 190–195 require verified retail behavior fixtures. No speculative simulation patches.
- Detailed checklist: [P2](../docs/P2_CHECKLIST.md), [P1](../docs/P1_CHECKLIST.md). Historical references remain in archives, not active instructions.

## Local build prerequisites (Pauline)
See [requirements.txt](../../requirements.txt) for the i686 toolchain, SDL2, EGL/GLES and optional font dependencies. Pi reported the local audit passed; its one-line modal.rs syntax repair is local (not included in this dependency commit). Interactive linking was blocked by missing i686 SDL2; multilib is enabled but no lib32-sdl2 package was listed. The private-prefix setup helper builds checksum-verified upstream SDL2 from source when needed. Run setup/check before the first interactive test; no unverified build success claimed. Keep agent sudo prohibited, and ask the owner to install system packages.

## Local validation
```fish
git pull --ff-only origin work/native-x86
python3 runtime/tools/audit_source_sizes.py --check
fish runtime/tools/native_deps.fish --check
fish runtime/tools/native_deps.fish --test --no-run
fish runtime/tools/native_deps.fish --test -- --test-threads=1
env RECOIL_WARNING_AUDIO_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware
```
Use existing i686 dependencies. Collect WARNING_AUDIO_SNAPSHOT, RETAIL_WARNING, NATIVE_SEH_UNWIND_REQUEST and actual codec playback evidence as relevant. No fresh build or gameplay validation claimed.

## Preservation rules
Legitimately acquired user-supplied installation only; no retail binaries/assets distributed, ownership bypass or upstream licensing violations. Preserve shared providers, FPS, software renderer and original resolutions. No main/shadow changes, Codex or CI; commits end [skip ci].

## Historical archive (read targeted parts only)

Original content is preserved in order, with original line ranges. Historical relative links refer to their original document location.

- [Lines 1–478: 2026-12-28: persistent native settings](../docs/archive/runtime-discovery-shadow_handoff/part-01.md)
- [Lines 479–939: Latest crash and next repair loop — 2026-12-25](../docs/archive/runtime-discovery-shadow_handoff/part-02.md)
- [Lines 940–1409: Campaign 1 map and mission initialization](../docs/archive/runtime-discovery-shadow_handoff/part-03.md)
- [Lines 1410–1873: Horizon span visibility after c25581f](../docs/archive/runtime-discovery-shadow_handoff/part-04.md)
- [Lines 1874–2348: Tank descent and ground contact after 0661a4c](../docs/archive/runtime-discovery-shadow_handoff/part-05.md)
- [Lines 2349–2822: Material initialization checkpoint](../docs/archive/runtime-discovery-shadow_handoff/part-06.md)
- [Lines 2823–3301: Native x86 loader compile repair (2026-12-28)](../docs/archive/runtime-discovery-shadow_handoff/part-07.md)
- [Lines 3302–3766: Expanded reRECOIL batch 15 — stopped DirectSound cursor (recorded retrospectively)](../docs/archive/runtime-discovery-shadow_handoff/part-08.md)
- [Lines 3767–4245: P0 batch 53 — preserve provably cleared Z outside later viewport writes](../docs/archive/runtime-discovery-shadow_handoff/part-09.md)
- [Lines 4246–4725: P0 batch 96 — resolution preview image cycles](../docs/archive/runtime-discovery-shadow_handoff/part-10.md)
- [Lines 4726–4929: Batch 172 — RGB565 paletted uniform-transparency fix](../docs/archive/runtime-discovery-shadow_handoff/part-11.md)
