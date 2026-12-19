# Recoil Recomp — D7VK / DXVK modularization research

Date: 2026-12-20
Status: architecture verified from public upstream source; integration not yet implemented.

## Executive finding

The user's fork target is `JaspreetSingh199/reco-recomp`. The actual upstream project is `sp00nznet/recoil-recomp`, baseline `92ed7cec257e0a14520396063dc88e06be6415ce` (2026-12-13). Upstream exposed only `main` at inspection time.

The upstream Recoil project is not merely a compiling stub: its README reports an end-to-end first-mission slice, with launcher/menu/briefing/mission gameplay and a native x86 host. It uses pcrecomp's `gpu3d/d3d6` path (described as Direct3D 5-shaped calls on D3D11). Rebuild and reproduce this baseline before changing graphics code.

## Verified source facts

- Recoil's source README says the game uses DirectDraw 2 / Direct3D 2-shaped calls.
- The host calls `d3d6_attach` after `DirectDrawCreate`.
- The top-level CMake project is 32-bit MSVC/clang-cl only, links `src/runtime/host.c`, `sound.c`, pcrecomp native32/recomp32, then calls `pcrecomp_gpu3d(recoil)` and `pcrecomp_present(recoil)`.
- The pcrecomp GPU3D documentation says GPU3D is a shared rasterizer for transformed/lit/clipped triangles, while the COM side stays title-specific.
- `runtime/gpu3d/d3d6.h` describes the shim as answering the game's DirectDraw/Direct3D interfaces and sending triangle data to gpu3d. It also controls force16 surfaces, stages, windowed mode and presentation.
- Its upstream `d3d6_settings` includes `gpu`, `wide`, offscreen dimensions, log, force16, hwnd, mode dimensions, stages and windowed.
- The CMake file explicitly links the legacy renderer by including pcrecomp's `pcrecomp_gpu3d.cmake`.

## Branch audit

Upstream `sp00nznet/recoil-recomp` had only `main` when checked. Shared toolkit `sp00nznet/pcrecomp` has many branches, including:
- `runtime-d3d6`
- `runtime-gpu3d`
- `gpu3d-stage1`
- `gpu3d-d3d6-directx5`
- `feat/gpu3d-gamez`

These are historical/experimental lines, not presumed improvements. Compare each against pcrecomp main and the Recoil's pinned/required revision before adopting anything. The Recoil README reports it builds against pcrecomp main at a23ba8b or later; current pcrecomp main observed at `5c61db4c98cded9c79acb5ff98dea9b907527f4b`.

## D7VK / DXVK implication

D7VK is a candidate implementation for older DirectDraw/Direct3D interfaces over Vulkan. Inspection of the pinned D7VK revision confirms it builds a `ddraw.dll` and includes `ddraw2` and `d3d3` implementations. In `DDraw2Interface::QueryInterface`, the `IDirect3D2` IID is explicitly mapped to D7VK's `D3D5Interface`; its D3D3 interface also has a compatibility path for `IDirect3D2`. This is a promising interface-level match for Recoil's DirectDraw2 / Direct3D2-shaped calls, not proof of behavioral compatibility. Surface/COM lifetime behavior, palette and blit semantics, mixed 2D/3D behavior and Wine/Windows compatibility still need an audit against Recoil's actual call surface. Do not swap `gpu3d.c` for D7VK: GPU3D is the renderer abstraction, while D7VK potentially replaces part/all of the API implementation/translation layer.

DXVK's normal D3D9 implementation does not directly satisfy DirectDraw 2 / Direct3D 2. It requires a DirectDraw/D3D2-to-D3D9 translation layer (or a distinct API bridge). Therefore D7VK and DXVK can share a provider lifecycle/configuration interface, but not the same assumptions or a fake common API that erases their differences.

## Recommended architecture

- Keep the existing C host and lifted code unchanged initially.
- Rust workspace owns backend selection, config, provider discovery, capabilities, diagnostics, mod manifest, package resolution and later plugin lifecycle.
- A small, explicit x86 Windows ABI adapter owns `extern "system"` COM vtables and calls into providers. Treat COM pointers as opaque, preserve AddRef/Release semantics, calling conventions, HRESULTs, structure packing and thread affinity.
- Provider interface models the operations the game needs, not a pretend universal D3D API.
- Initial provider: upstream legacy pcrecomp `gpu3d/d3d6`.
- Candidate provider: D7VK behind a translation/adapter boundary.
- Candidate DXVK route: explicit older-API-to-D3D9 bridge; not drop-in.
- Do not enable automatic fallback silently. Record the selected and actually active provider in logs.

## Rust implementation status

This branch has a Rust workspace containing:
- backend enum: legacy-gpu3d, d7vk, dxvk;
- config serialization;
- provider registry with availability states;
- explicit selection errors for D7VK/DXVK until integrated;
- CLI status output;
- tests for parsing, serialization and the default legacy provider;
- a data-only content manifest validator with deterministic dependency ordering.

This is scaffolding only. It does not load a DLL or replace the renderer. Cargo tests have not yet been run in this environment.

## Reco research to import as evidence (not raw assets)

Use the separate private repo `JaspreetSingh199/reco-1999`, especially `research/reco`, as a source of validated facts:
- GameZ v15 world/geometry and display-instance stream parsing;
- texture format codes and material-to-texture mapping;
- animation event/keyframe parsing;
- M1 scene bundle/renderer work;
- coordinate-system/transform uncertainties;
- HUD layer experiments showing the 565 DirectDraw surface and 3D target are separate, with key-colour compositing at present.

Do not copy copyrighted game binaries, assets, lifted code or generated derivatives into this repository. Translate research into schemas, test fixtures made from synthetic data, documentation and original code.

## Modular game / mod support direction

The first modularity target should be data and content packaging, not arbitrary native code injection.

Proposed layers:
1. `GameProfile`: Classic / Modern and versioned runtime settings.
2. `ContentManifest`: stable IDs, schema version, package version, hashes, dependencies, mount priority.
3. `AssetPackage`: texture/material/model/audio/video/animation overrides.
4. `MissionPackage`: mission data overrides with dependency checks and a deterministic load order.
5. `ConfigPackage`: declared balance/input/render settings, with Classic defaults immutable.
6. `ExtensionAPI`: later, constrained script/plugin hooks only after safe runtime call points are mapped.

The original asset keys and loader boundaries discovered by Reco research should guide the schema. Do not invent a scripting API before the game’s actual loader/mission boundaries are mapped. Classic mode must not silently inherit Modern/modded rules.

## Priority order

1. Reproduce the upstream build first, on a clean Windows x86 toolchain with the user's own retail files.
2. Pin pcrecomp and D7VK commits; build D7VK x86 and inspect exports, imports, architecture and dependencies.
3. Extract a Recoil API/behavior matrix from `d3d6.c`, `d3d6.h`, host call sites and D7VK source.
4. Build a synthetic DirectDraw/D3D2 harness in C/C++ and a Rust orchestration layer.
5. Prototype required DDraw surfaces, lock/unlock, blit, flip, palettes, D3D object/device creation and DrawPrimitive.
6. Connect into Recoil behind a runtime flag while retaining the legacy renderer.
7. Compare exact screenshots and gameplay stages; require parity before default switch.
8. Only after graphics parity, explore executable replacement/direct-launch (low priority).
9. Add manifest-based mod support, starting with read-only package validation then controlled texture/material overrides.

## Guardrails

- Never change upstream `main`.
- Do not replace the existing provider until parity is demonstrated.
- Do not bundle retail Recoil files, generated lifted C, or game assets.
- Do not modify Wine prefixes/registry or retail executable as part of renderer tests.
- Report build/test outcomes only when actually run; GitHub source inspection is not a build.


## Renderer boundary / Hor+ follow-up (2026-12-20)

See `docs/RENDERER_BOUNDARY_AND_HOR_PLUS.md` for the detailed source audit and coverage matrix.

The key distinction is now explicit: Recoil's guest engine CPU-transforms/projects/clips the scene into a fixed 640x480 view before submitting pre-transformed TLVERTEX geometry. A new DirectDraw/Direct3D provider can replace or improve API handling, rasterization and presentation, but cannot alone widen the camera frustum. True Hor+ requires a separate camera/projection/clipping investigation in guest code.

pcrecomp's d3d6 implementation is a title-specific compatibility/translation layer over real DirectDraw surfaces plus shared GPU3D. It already separates:
- DirectDraw surface and texture semantics;
- pre-transformed primitive translation to GPU3D;
- 2D/HUD overlay capture and key-colour composition;
- final presentation and resize handling.

Reco research confirms the need to preserve the separate RGB565 HUD surface and 3D target composition model. This is a strong reason to keep the surface/presentation contract stable while experimenting with D7VK.

The audit identified test candidates (not yet confirmed defects): bounded fixed-size surface/vtable tracking tables, intentional COM object non-release, stale cached texture return after upload failure, and explicitly unsupported legacy Direct3D methods. Reproduce each with a harness before changing pcrecomp.

The Recoil repository expects pcrecomp as a sibling checkout, not as a tracked submodule. The target repo still does not contain the full upstream source/history. A local history-preserving Git import remains required; the shell was unavailable during this session, so no import or build is claimed.
