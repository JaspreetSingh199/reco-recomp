# Renderer boundary investigation — Recoil / pcrecomp / D7VK

Date: 2026-12-20
Status: source inspection only; no local build or runtime validation performed.

## Executive conclusion

Do not treat the graphics problem as one indivisible renderer.

The upstream Recoil host delegates its DirectDraw entry point to pcrecomp's native32 shim and then calls `d3d6_attach`. The actual `d3d6.c` implementation lives in the separately checked-out `sp00nznet/pcrecomp` toolkit, not in the Recoil repository. It hooks the guest's DirectDraw/Direct3D COM objects, preserves real DirectDraw surfaces and textures, translates selected 3D operations into GPU3D calls, and routes presentation through GPU3D/pcrecomp presenter.

This yields three distinct seams:

1. Guest API compatibility and COM object lifetime.
2. 3D command translation/rasterization.
3. Surface composition and final presentation.

D7VK's DirectDraw implementation is a candidate at seam 1 (and may own more of seam 2 for supported interfaces); it is not a drop-in replacement for the shared GPU3D rasterizer or the Recoil host. A provider adapter must preserve Recoil's observed API behaviour and the 2D/3D ordering contract.

## Evidence inspected

Pinned source revisions:
- Recoil: `sp00nznet/recoil-recomp@92ed7cec257e0a14520396063dc88e06be6415ce`
- pcrecomp: `sp00nznet/pcrecomp@5c61db4c98cded9c79acb5ff98dea9b907527f4b`
- D7VK: `WinterSnowfall/d7vk@73b8daf0afc884113c176c578d36f0c4c427a53a`

Recoil README says:
- Guest API shape is DirectDraw 2 / Direct3D 2.
- The project currently renders through pcrecomp `gpu3d/d3d6` on D3D11.
- Its engine transforms, projects and clips geometry on the CPU into a fixed 640x480 view, then sends pre-transformed `TLVERTEX` geometry to Direct3D.
- Therefore changing the DirectDraw/Direct3D provider cannot by itself create a wider camera frustum / true Hor+ view. That requires changing the engine-side camera transform and clipping path, which is a separate and higher-risk task.

Recoil host:
- `shim_DirectDrawCreate` invokes `native32_shim("DirectDrawCreate")`, then attaches pcrecomp `d3d6` to the returned object.
- The host's `PeekMessageA` shim attaches the pcrecomp presenter to the game's window.
- Window size changes call `d3d6_resized()`.
- The host does not itself implement the DirectDraw COM interfaces.

pcrecomp `d3d6.c` source comments and implementation:
- Hooks DirectDraw/Surface vtables for QueryInterface, CreateSurface, Blt, BltFast, GetDC, Lock/Unlock, palette SetEntries, Flip and back-buffer retrieval.
- Tracks texture surfaces and uploads their content to GPU3D when the surface/palette version changes.
- Answers Direct3D interfaces and devices for the game's expected legacy path.
- Supports pre-transformed `D3DFVF_XYZRHW` primitives, lists/strips/fans, colours, up to two texture-coordinate sets and two texture stages.
- Translates selected 2D writes into GPU3D overlay layers, key-fills the target, then composites/presents.
- Handles depth fill and clear paths through GPU3D.
- Has a `gpu=0` path in which the real Direct3D does 3D while GPU3D is used for presentation.
- Explicitly logs/fails or leaves unsupported several Direct3D methods, including viewport transform/light operations and device Begin/BeginIndexed/vertex submission methods. The exact Recoil call surface must be traced before deciding which gaps matter.

pcrecomp `d3d6.h` describes the core split: real DirectDraw surfaces, textures, palettes and clipper remain real; the shim answers Direct3D3 and passes pre-transformed triangles to GPU3D. This is a title-specific compatibility layer around a shared rasterizer.

D7VK source inspection:
- Pinned source builds a `ddraw.dll` and includes DirectDraw2 and Direct3D3 implementations.
- `DDraw2Interface::QueryInterface` maps `IID_IDirect3D2` to a D7VK D3D5 interface.
- This is an interface-level match worth testing, not proof that Recoil's exact method usage, COM lifetime, palette, blit, flip, lock or mixed 2D/3D behaviour is compatible.

## What Reco research contributes

The separate `reco-1999` research repo provides useful engine/asset evidence, not a substitute for the retail call trace:
- HUD experiments show a CPU-written RGB565 DirectDraw surface and the 3D target are separate layers, with key-colour compositing at present.
- The observed key fill is `0x0001` in the RGB565 surface.
- The GameZ geometry pipeline has independent vertex/normal/UV index domains, material/display-entry associations and source-preserving geometry.
- Scene-order work warns that serialized node order is not universal camera render order. A camera-aware traversal remains separate from API backend choice.
- The recovered camera/frustum traversal crosswalk is based on the pinned RecoilRewrite reconstruction, not original retail source; keep that evidence label explicit.

The renderer adapter should preserve the original surface/overlay semantics. It must not infer camera/FOV changes from a different presentation size.

## Initial API/behaviour coverage matrix

| Area | Current pcrecomp d3d6 behaviour | D7VK assessment | Next proof |
|---|---|---|---|
| DirectDraw2 object | Hooks real object and QueryInterface path | DDraw2 implementation exists | Recoil call trace + ABI harness |
| IDirect3D2 | Shim exposes compatible D3D interface/device | D7VK maps IID_IDirect3D2 through DDraw2 QueryInterface | Verify returned interface vtables and methods |
| Surface creation | Hooks CreateSurface; force16 policy; tracks primary/back/target | D7VK has surface implementation | Caps, pixel format, attachment and lifetime tests |
| Lock/Unlock | Real surfaces; hooks Lock/Unlock; uploads changed textures | Must inspect semantics and locks | Lock flags, pitch, lost surfaces, nested locks |
| Blt/BltFast | Real DirectDraw operation with overlay/present interception | D7VK implements legacy API | ROPs, colour key, rectangles, clipping, async flags |
| Flip/back buffer | Tracks flip chain and presents back buffer | Must verify flip chain semantics | primary/backbuffer identity and flip ordering |
| Palette | Palette changes increment upload epoch | D7VK palette path requires audit | 8-bit texture and palette update fixture |
| 3D primitive draw | Pretransformed TL vertices translated to GPU3D | D7VK D3D interfaces may handle path differently | Vertex formats, winding, stages, depth, fog |
| 2D/3D composition | GPU3D overlay + key fill + present | Not assumed equivalent | HUD/menu/movie screenshot parity |
| Window/present | pcrecomp presenter and GPU3D resize | D7VK swapchain/window behaviour separate | resize/fullscreen/vsync test |
| True Hor+ | Not provided by wider viewport alone; guest clips at 640x480 | Not fixed by API provider | Recover camera/FOV/clip code and patch guest path |

## Risks visible in current pcrecomp source

These are audit findings, not yet confirmed runtime bugs:
- The source explicitly assumes one device and one back buffer at a time.
- Surface/texture bookkeeping uses fixed 65,536-entry open-addressed tables. On table exhaustion, lookup falls back to slot zero, which can alias unrelated objects.
- Several objects are intentionally never freed; GPU copies are invalidated by surface-address reuse rather than normal COM lifetime.
- Hook bookkeeping has a fixed 16-vtable capacity per hook kind.
- A failed texture read/upload can return an existing cached GPU texture even though the source surface version changed; this deserves a stale-texture regression test.
- Some Direct3D methods are explicitly unsupported. Do not implement them blindly; first determine whether Recoil calls them.

These are good candidates for focused tests and incremental hardening in a pcrecomp fork, but avoid silently changing upstream pcrecomp behaviour before parity fixtures exist.

## Recommended experimental architecture

Keep the guest and lifted code stable initially:

```
Recoil guest (DirectDraw2 / Direct3D2 calls)
    -> x86 COM/API adapter
        -> Legacy pcrecomp d3d6 + GPU3D
        -> D7VK-backed adapter (candidate)
        -> DXVK-backed adapter (separate DDraw/D3D2-to-D3D9 bridge)
    -> stable surface/present contract
    -> host presenter
```

Do not force every provider through an abstract "universal D3D" API. Define the smallest Recoil-facing contract from observed calls: object creation, surfaces, lock/unlock, palette, blit, flip, texture upload, device setup, primitive submission, depth/clear and present.

The first prototype should be a standalone synthetic DirectDraw2/D3D2 harness, not the full game. Reproduce the game's required call sequence and compare legacy versus D7VK output. Retain the legacy provider as rollback.

For the Hor+ issue, make a separate engine research track:
1. Locate camera projection, viewport setup and CPU clipping in lifted/recovered code.
2. Trace inputs/outputs and fixed 640x480 constants.
3. Determine whether the frustum can be widened while retaining a 640x480 UI/HUD layer.
4. Prototype a camera-only patch behind a flag.
5. Compare object visibility and clipping at 4:3 and 16:9.
Do not mix this camera experiment into the provider replacement.

## Source import / repository workflow

The actual Recoil repository depends on pcrecomp as a sibling checkout; the pcrecomp source is not a tracked subdirectory or Git submodule in the inspected Recoil commit. A direct copy of only `host.c` would be incomplete.

The target repo currently contains scaffolding and research docs, not the upstream source tree. The execution/container shell was unavailable during this session, so no git clone, local build, test or full history-preserving import could be performed. The correct next operation is a local Git import that preserves upstream history and keeps the target work branch safe:
- clone upstream Recoil at the pinned baseline;
- add the user's target repo as a second remote;
- fetch the target work branch;
- merge histories on a new integration branch (never rewrite target main);
- preserve upstream as an explicit remote;
- clone the pcrecomp revision required by upstream separately as a sibling dependency;
- inspect the actual upstream setup/build scripts before resolving compile/runtime defects.

Do not claim the upstream source has been copied until the complete tree and commit history are verified in the target repository.

## Validation status

No local shell was available. No Cargo test, CMake build, D7VK build, Windows build or game runtime test was run. All statements above are source inspection and design analysis only.
