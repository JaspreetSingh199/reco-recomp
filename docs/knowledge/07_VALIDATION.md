# Validation ledger and next authorized work

## Historical evidence (not rerun)
| Evidence | Result / limit |
|---|---|
| [recoil-boot-logs/20261224-171104/summary.txt](https://github.com/JaspreetSingh199/reco-recomp/blob/d259c52cb73ad256c46f3226e8c496bd2fdb6740/recoil-boot-logs/20261224-171104/summary.txt) | build exit 0, probe exit 1, no framebuffer; d1f8b1a. |
| [recoil-validation-logs/20261224-181102/summary.txt](https://github.com/JaspreetSingh199/reco-recomp/blob/d259c52cb73ad256c46f3226e8c496bd2fdb6740/recoil-validation-logs/20261224-181102/summary.txt) | focused failures 0, broad failures 2 at 9c9a133. Do not cite as a full pass. |
| Shadow handoff, 2026-12-25 Mission 1 section | strict replay 754,414,813 instructions, 6 updates at 0x0042f82e, player camera/HUD, maps/m1.zmap opened; not live-input validation. |
| Shadow handoff 2026-12-27 actual desktop | normal X11 hardware launch, 48 scenes, live movement evidence later; release build, 37 D3D2/9 DD/1 input focused tests; subsequent performance filter 70 focused, 38 D3D2, software compile. Full latest suite not run. |
| [runtime/docs/EXECUTION_BACKEND_POC.md](https://github.com/JaspreetSingh199/reco-recomp/blob/d259c52cb73ad256c46f3226e8c496bd2fdb6740/runtime/docs/EXECUTION_BACKEND_POC.md) | bounded benchmark 2.15–3.01x, not gameplay improvement. |
| Final shadow source | 9 passed/1 ignored prior to 6f02c08; latest mixed chaining unvalidated. |
| Native handoff and user trace | prior i686 tests 754/754; CRT/MFC/window reached; no native gameplay; not active. |

The performance baseline for hardware M1 scene flips is 2.61–2.80 FPS (Renoir/Mesa radeonsi, 12 measured scenes after 12 warmup). Gameplay update rate is distinct; initial baseline 2.809 updates/s, fetch-only 3.127 on matched 12 updates, final tier 2.912 on 24. Do not compare frame rates across distinct samples without qualification. Original local captures/logs under /tmp/recoil-egl-normal and /tmp/recoil-hw-perf are referenced in handoff but not available via GitHub in this audit. No retail-derived screenshots or logs newly uploaded.

## Next gated sequence (P)
1. User checks clean branch and preserves local changes from native branch. Switch only when safe; use work/discovery-shadow. Pull ff-only. Run existing launcher (software default, hardware optional). Set up only if config missing, using legitimately supplied files. No speculative code.
2. Re-establish normal Island Storm player-camera gameplay on the existing build, capture private local log and before/after frame, confirm input. Compare software/hardware. Build/targeted tests for latest shadow changes with exact feature flags, then full suite only when allowance permits.
3. Score fidelity issues separately: depth/occlusion, mesh culling/order, HUD/menu/briefing; use existing research and deterministic workload. Fix one verified divergence at a time, keep both render paths.
4. Measure normal gameplay update rate and frame cost with fetch-only vs guarded native tier on identical workload. Keep default interpreter until acceleration wins and tests pass; profile instruction mix before extending opcode or x87 tier.
5. Only after stable gameplay, consider alternative Vulkan backend and deferred media/Android. Update handoffs per batch. No new native i686 startup work.

## Reproduction reference (Fish)
```fish
git status --short --branch
git pull --ff-only origin work/discovery-shadow
fish runtime/tools/play_recoil.fish
env SDL_VIDEODRIVER=x11 RECOIL_HW_PROFILE=1 fish runtime/tools/play_recoil.fish --hardware
```
Commands are for a checked-out clean shadow branch; do not switch or overwrite existing work automatically. See launcher documented --setup option and existing runtime docs. For controlled CPU experiments see backend POC and shadow handoff; preserve user configuration, capture local diagnostics only. Current consolidation did not run any of these commands. 
