# P1 presentation and timing — 196–198

Static compatibility audit, no runtime changes or new gameplay measurements. Existing [projection](../../runtime/docs/P1_CAMERA_PROJECTION.md), [secondary camera](../../runtime/docs/P1_SECONDARY_CAMERAS.md) and [clock-domain](../../runtime/docs/P1_TIMING_FOUNDATION.md) findings remain authoritative within their stated evidence limits.

## Projection / viewport boundary

- Primary and secondary camera paths have separate existing static mapping. The documented inset is Target Window, not a distinct rear-view camera. Targeting camera node identity and minimap XY transform remain open.
- D3D2 pretransformed TL vertices are already screen-space; renderer_01_tl_vertex.rs / renderer_02_device_prototype.rs validate the reciprocal W and preserve screen coordinates before UI-only transformations. renderer_05_guest_adapter.rs carries viewport parameters; gpu_02_flush_scene_region.rs applies per-draw clipping using full-target coordinates.
- A global viewport-coordinate rescale would affect UI, overlays and secondary views. Compare actual guest render dimensions separately from host window dimensions. Preserve 4:3 and software rendering.
- Existing tests to reuse: active_viewport_switch_preserves_submitted_clip_and_clear_order, viewport_registry_stores_only_valid_records, viewport_wire_roundtrip_and_bounds, gpu_scissor_uses_top_down_viewport_coordinates, mixed_viewports_keep_per_draw_clip_and_seed_gaps. Source reviewed; not executed.

## Provider clocks and pacing

| Path | Current source behavior |
|---|---|
| WinMM timeGetTime / GetTickCount | Shared elapsed monotonic origin, milliseconds as u32 (wrap) |
| QPC/QPF | 100 ns ticks, frequency 10,000,000, same origin |
| FramePacer | Period ceil(1e9/fps) ns; zero cap means no pacing; after stalls reserve from max(now,next), no catch-up burst |
| WM_TIMER | Coalescing of missed ticks while retaining deadline phase |
| frame_due | Host refresh deadline |
| primary_copy_deadline | Guest frame completion deadline |
| Native frame pace | Boundary checks primary-copy generation; scheduler waits outside provider borrow; modal and active SEH paths excluded |
| Fibers | Round-robin runnable workers; suspended/sleeping workers skipped |

Source pointers: registry_handlers/winmm_01.rs, registry_handlers/kernel_04.rs, native_memory/dispatch/boundary/invoke_captured.rs, native_memory/bridge/entry.rs, native_memory/bridge/fibers.rs, live/core_01_recoil_window_open.rs, live/core_02_window_part2.rs (all under runtime/src).

Settings apply both frame pacers. Host resize is not a guest render resolution change. The clock API does not slow elapsed time when the presentation cap changes.
Existing tests: live_timer_coalesces_missed_ticks_without_deadline_drift and live_fps_pacer_caps_and_recovers_without_catchup. Not run.

## Validation after P2 is stable

Use the existing legitimate installation; no new game logic or balance parameters. Keep the same mission, starting state, input and elapsed duration, record guest update/primary-copy count separately from host presents and wall time. Repeat at 25/60/120/200 FPS. 25 Hz is the requested reference, not a demonstrated mandatory retail simulation rate. Determine whether any remaining discrepancy belongs to host timing or the original application before changing the provider.

Use `fish runtime/tools/play_recoil.fish --frontend --hardware --fps 25`, repeat with 60/120/200; `--fps 0` is uncapped. Omit render-resolution for the retail default; compare explicit supported guest resolutions using `--render-resolution` and host window sizing via `--resolution` separately. Use documented RECOIL_HW_PROFILE, RECOIL_HW_FRAMES and RECOIL_PRESENT_TRACE sampling, then software/hardware comparison. No gameplay run in this audit.

Research boundary: the clock and pacing contracts are mapped. Fixed-step subsystem identity, live 25 Hz equivalence, projection clipping/secondary camera alignment and measured independence of presentation cadence are still evidence gates. Do not implement a speculative global elapsed-time multiplier.
