# Native memory source layout

This is a source-only mechanical decomposition of `runtime/src/native_memory.rs` at 6a31808344809f305fdb3b439ab267453c080346. No P2/P1 implementation milestone is advanced by this refactor.

## Navigation

| Concern | Source under runtime/src/native_memory/ |
|---|---|
| Checked guest memory, module wiring | ../native_memory.rs |
| Existing Linux i686 live module | live.rs |
| Mapping and guest I/O | live/live_impl/{mapping,image_mapping}.rs, live/guest_io.rs |
| Retail patch providers | live/live_impl/ (movie guards, timing/audio, HUD/menu geometry) |
| Native assembly template blocks | live/asm_*.rs |
| Live memory regressions | live/regression_*.rs |
| Provider registration and thunk metadata | provider_thunks.rs |
| Pending native SEH request and same-stack validation | pending_unwind.rs |
| Thread and fiber state, movie clock state | thread_state.rs |
| Dispatcher state | dispatch_impl.rs |
| Native dispatcher methods | dispatch/{startup,admission,com_seh,codec_registry_mapping,audio_movie,sync,boundary}.rs |
| Existing bridge module wiring | bridge.rs |
| Callbacks, modal/VfW, frontend, window, SEH, fibers and entry | bridge/*.rs |
| Standard owner-drawn modal button/static packet and DC helpers | `dispatch_discovery/providers_18_owner_draw.rs` |
| Opaque owner-drawn list/combo item state, measurement reservations | `dispatch_discovery/providers_19_owner_items.rs` |
| Native synchronous owner-item measurement, initialization and insertion | bridge/owner_items.rs |
| SEH and pending-unwind propagation regressions | bridge/seh/{regressions,capture_regressions,pending_propagation_tests}.rs |
| Opt-in P1 host-provider timing diagnostics | bridge/p1_timing.rs |
| TEB and PEB allocation | teb.rs |
| RN32 image mapping | rn32.rs |
| Synthetic provider and execution regressions | *tests.rs |
| HUD image helper and tests | hud_image.rs |

The four original inline modules are now normal external modules with the original visibility and cfg attributes. Further files are included at the original lexical module scope deliberately: private types, methods, imports, test paths, assembly order and parent/sibling access are preserved without broadening visibility. Inherent impls are split only between complete associated items; cfg attributes are duplicated where necessary. Do not create nested module wrappers around these include fragments without reviewing Rust visibility and test paths.

## Validation

- Programmatic source round-trip: reinsert extracted modules and included fragments, join the split inherent impls, and recover the exact original 726,004-character source. Passed prior to commit. This verifies mechanical movement, not Rust compilation or runtime behavior.
- Local native build and regression validation still required. Use the existing target/features:
  `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype --no-run`
  then `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype native_memory -- --test-threads=1`.
- Also validate the documented headless/default configuration and gameplay before declaring the refactor behaviorally verified. Local agent reported baseline LiveMemory scope errors and a window_screen_origin feature-gating issue; not independently compiled here, and not modified by this mechanical batch.
- Resume 185F in pending_unwind.rs and bridge/entry.rs. Do not abandon live Rust host frames or alter the nonlocal-transfer evidence gate.

Preservation compatibility runtime only; user supplies legitimate installation. No retail binary/asset distribution, ownership bypass or licensing change.

## Shared dispatch layout (M2 first slice)

`runtime/src/dispatch_discovery.rs` now contains original imports, the audio child module and include wiring only. Fragments under `runtime/src/dispatch_discovery/` are included at their original lexical scope. Provider definitions and helpers: providers_01–17; call registry: registry_01; bootstrap registration: registration_01–05; original tests: tests_01–16 and injected_tests_01–07. Test module paths, visibility and item order retained. The 7,709-line registry implementation includes the indivisible invoke_with_io match and still needs a follow-up refactor. No behavior changes in this slice; exact source reconstruction passed, compilation pending.

## D3D2 (M3)

`runtime/src/d3d2.rs` is 32 lines of original header and include wiring. 15 same-scope fragments under `runtime/src/d3d2/` preserve renderer, registry, adapter, texture, readback, CPU regressions and cfg-gated GPU tests. Largest fragment 499 lines. Exact source reassembly passed; compile and gameplay validation pending.

## Media and GPU (M4)

Audio (2 fragments, 11-line root), AVI (6 fragments, 19-line root), VFW (3 fragments, 17-line root) are same-scope includes with intact test modules; existing cd_audio module path retained. GPU C source includes target.inc (398 lines), depth_replay.inc (171), draw.inc (353) in the same translation unit, and build.rs watches all three. Exact reconstruction passed for all four source files; compile and runtime validation pending.

## Loader and frontend (M5)

PE, native_image, live, frontend and main split into same-scope fragments. Original module declarations and cfg gates retained; Pe and Window inherent impls split between complete methods. Round-trip reconstruction passed (remove additional impl wrappers). All new fragments <=500 lines. Local compilation pending.

## Native-memory follow-up (M6/M7)

Split bridge SEH code/tests, native provider tests, menu/HUD regressions, menu geometry helpers and native dispatch boundary entry/test from its captured method. Assembly templates split only at complete global_asm blocks; symbol/section order and raw bytes unchanged. The menu-button assembly block (875 lines including comments) is an explicit indivisible exception; captured dispatch method (~566 lines) is kept intact until a separately reviewed functional extraction. All other new fragments <=500 lines. Original scopes, cfg gates and test paths retained. Exact reconstruction passed (remove extra impl wrappers). Compilation pending.

## Shared dispatch final split

The registry_01 file now holds registration/lookup and include wiring (244 lines), registry_invoke.rs contains input checks and exhaustive match (369 lines), and registry_handlers/ contains provider family fragments (32 files <=500 lines). Extracted 329 original arms and 28 DirectDrawSurface sub-arms into 357 inline helpers. Static verification compared unchanged expression bodies (356), nested surface routing and prelude, and all 362 enum variants exactly once with original D3D2 cfg. Original return/error type retained. Compilation, regression and performance validation pending.

## Image mapper regression split

`runtime/src/image.rs` retains the mapper and includes `image/guest_memory_tests.rs`; exact original source reconstruction verified. The manual audit caps the two indivisible native-memory exceptions at 875 and 565 lines respectively, rather than allowing further growth.

## Registration table audit

Final remote audit: all 327 tracked source/documentation files at 6a44c1a were read with matching blob IDs; two registration tables exceeded the 500-line target and an extra trailing blank line exceeded the captured-boundary cap. Both registration tables now use ordered, expression-only include arrays (Rust 2021 array iteration; exact tuple text/order preserved), and the blank line was removed. The two approved exceptions remain 875 and 565 lines. Static include-path checks passed; local compile, tests and FPS validation remain pending.

- `dispatch/boundary/owner_items.rs`: native owner-item message and destruction interception extracted from captured dispatch.

- Menu button assembly: A plain retail BUTTONS leaf loads four independently owned bitmap states in its shared binder. Scale the whole set or none; the same current-header dimensions feed the draw and dynamic hit rectangle. One stack argument; align the call site for host SSE callbacks. EDI is callee-saved and reinitialized at commit_labels.

- `dispatch_discovery/providers_19_owner_items_tests.rs`: owner-item fixtures and regressions, included at original lexical scope.
