# Rendering Modernization Research

Status: research only; no runtime or renderer implementation is proposed by this document.

Research date: 2026-12-20

## Purpose

Record a technically grounded path for improving Recoil's presentation after the current compatibility-runtime milestone. This work is intentionally separate from the active runtime/v0-bootstrap implementation. It must not distract from reaching the genuine retail main menu.

## Current project boundary

At commit 69681896351ccd4418bd955c65ba2a949e561c26, the runtime handoff documents a retail GDI/DirectDraw splash frame written to a 1024x768 PPM framebuffer. The documented primary surface is 16-bit, and the current probe can export the guest framebuffer for inspection. The handoff explicitly says this is the genuine splash artwork, not the main menu; DrawTextA still measures text without rasterizing glyphs.

This is an important architectural boundary:

- The current compatibility layer models legacy guest APIs and guest memory.
- Its DirectDraw surface is not a D3D11/D3D12 swapchain and does not automatically expose the inputs expected by modern temporal/neural upscalers.
- A PPM dump is evidence and a debugging artifact, not yet a real-time host presentation interface.
- Visual enhancement should be layered after the guest framebuffer is correct, not used to conceal incorrect guest rendering.

## Finding 1: OptiScaler is not a generic old-game modernizer

OptiScaler describes itself as middleware that intercepts an upscaler integration already used by a game and redirects that integration to another backend. Its documented supported paths are DirectX 11, DirectX 12 and Vulkan, with backend availability depending on the API. Its feature set includes replacement of existing DLSS/FSR/XeSS upscaler paths, sharpening and experimental frame generation.

Sources:
- https://github.com/optiscaler/OptiScaler
- https://github.com/optiscaler/OptiScaler/blob/master/Features.md

The v0.10.16 Neural Rendering Pass Borrowing feature is even narrower. The surfaced v0.10.16 release is published by the ShyVortex/OptiScaler-NR-PreSR-MFG fork, not the main optiscaler/OptiScaler release page. Its release notes say later neural-rendering passes can reuse work from pass 1 rather than recomputing selected network blocks.

The documented constraints are material:

- It applies to two or more DLSS Neural Rendering passes.
- The passes must use the same model at the same size; independent per-pass resolution disables borrowing.
- It is DX12-only (including certain DX11/Vulkan-over-DX12 routes), not native Vulkan NR.
- It is enabled only for specifically audited nvngx_dlssnr.dll builds matched by exact file hash. Unsupported builds fall back to running the full pass.
- It is a compute/performance optimisation for an existing neural-rendering pipeline, not a generic post-process or texture/geometry enhancement.

Release source:
- https://github.com/ShyVortex/OptiScaler-NR-PreSR-MFG/releases

**Recoil conclusion:** pass borrowing is not currently applicable to the legacy DirectDraw guest surface. Recoil does not presently submit DLSS Neural Rendering passes, and the current framebuffer does not supply the model/runtime integration that feature expects. Revisit only if a future renderer deliberately adopts a compatible DX12 DLSS-NR path. Do not add OptiScaler as a runtime dependency for the current milestone.

## Finding 2: ReShade is a more plausible presentation-layer experiment

ReShade describes itself as a generic post-processing injector. Its documented graphics API support includes Direct3D 9/10/11/12, OpenGL and Vulkan. Its shader system can operate on frame colour and, where the host integration exposes it, depth information. The ReShade API also provides add-ons with callbacks around resources and rendering commands.

Sources:
- https://reshade.me/
- https://crosire.github.io/reshade-docs/index.html

This makes ReShade conceptually closer to a later presentation-stage enhancement layer than OptiScaler. It can apply effects such as sharpening, colour correction, SMAA, depth-of-field and ambient-occlusion-style post-processing where the necessary inputs exist.

Important limits:

- ReShade does not create missing geometry, recover detail absent from low-resolution textures, or replace Recoil's proprietary asset decoder.
- Depth-dependent effects require usable depth data; a colour-only framebuffer cannot provide reliable scene depth.
- ReShade support for an API does not prove it can attach to the eventual Recoil host presentation path. That must be tested against the actual host API, swapchain/window ownership and operating environment.
- The current PPM export path is not itself a ReShade integration point.

**Recoil conclusion:** consider ReShade only after the runtime has a stable real-time host presentation path. A small post-process experiment should first verify that a host-rendered frame can be intercepted and presented without changing guest semantics.

## Finding 3: Asset replacement and post-processing are different systems

A useful future mod architecture should keep these concerns separate:

| Layer | Input | What it can improve | What it cannot do alone |
|---|---|---|---|
| Guest asset override | Bitmap/texture/resource request | Replace UI art, palettes or decoded textures | Add modern lighting or new geometry |
| Host post-processing | Completed colour/depth frame | Sharpening, colour grade, AA and screen-space effects | Recover absent source detail or alter game logic |
| Modern renderer | Geometry, transforms, materials, textures and scene state | Lighting, shadows, material response, higher-quality presentation | Magically infer all missing asset semantics |

The current LoadBitmapA implementation creates a useful GDI resource boundary for Windows bitmap resources. It does not cover Recoil's proprietary .zbd/ZAR texture path, DirectDraw surface writes, or every game asset. Any future mod layer should be explicit per resource family and should preserve retail fallback behavior.

## Recommended sequence (deferred; not current implementation work)

1. Finish the compatibility-runtime objective: stable message pump, correct GDI/DirectDraw behavior, genuine retail main menu, and repeatable framebuffer evidence.
2. Establish a real-time host presentation interface for the guest framebuffer. Keep guest surface formats and host presentation formats explicit.
3. Prototype a simple host-side colour transform/sharpening pass first. This validates the presentation boundary without introducing a third-party injector.
4. If the host API and platform are compatible, evaluate ReShade as an optional user-installed post-processing layer. Do not bundle its binaries.
5. Design asset overrides separately, beginning with a documented resource lookup contract and per-format validation. Never modify retail files.
6. Consider a modern geometry/material renderer only when the scene-data contract and asset semantics are sufficiently understood.
7. Revisit OptiScaler/Neural Rendering only if Recoil later has a compatible supported upscaler/NR integration. Pass borrowing itself is an optimisation, not the rendering foundation.

## Decision

For the current Recoil milestone, **do not integrate OptiScaler or ReShade**. Continue the retail runtime work. Keep this document as a future decision record so that modern presentation ideas do not get confused with the immediate DirectDraw/GDI compatibility task.

The best near-term shortcut is not a third-party neural upscaler: it is first getting a correct, continuously presented frame out of the compatibility runtime.