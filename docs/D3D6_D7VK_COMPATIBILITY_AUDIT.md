# D3D6 / D7VK compatibility audit

Updated: 2026-12-20
Evidence level: source inspection. No compilation, harness execution or game runtime validation.

## Pinned sources inspected

- Recoil recomp: `sp00nznet/recoil-recomp@92ed7cec257e0a14520396063dc88e06be6415ce`
- pcrecomp: `sp00nznet/pcrecomp@5c61db4c98cded9c79acb5ff98dea9b907527f4b`
- D7VK reference pin previously recorded: `WinterSnowfall/d7vk@73b8daf0afc884113c176c578d36f0c4c427a53a`

Files directly inspected in this audit:
- Recoil `src/runtime/host.c`
- Recoil `CMakeLists.txt`
- pcrecomp `runtime/gpu3d/d3d6.c`
- pcrecomp `runtime/gpu3d/d3d6.h`
- pcrecomp `docs/GPU3D.md`

D7VK implementation source was not retrievable through the available code-search endpoint in this pass. The QueryInterface mapping below is retained as a previously recorded finding and must be reverified against the pinned D7VK source before implementation.

## Confirmed current Recoil graphics path

Recoil's CMake:
- Enforces a 32-bit host and MSVC/clang-cl.
- Links pcrecomp `runtime/native32` and `runtime/recomp32`.
- Includes `pcrecomp_gpu3d.cmake` and `pcrecomp_present.cmake`.
- Builds the renderer as pcrecomp GPU3D, whose implementation is Direct3D 11.
- Links Windows libraries including `user32`, `gdi32`, `vfw32`, `winmm`, and `ole32`.

Recoil's host:
- Uses the pcrecomp native32 bridge for the lifted guest.
- Calls `d3d6_attach(ddraw)` after the guest's `DirectDrawCreate`.
- Calls `d3d6_resized()` from its window-size handling.
- Attaches the shared presenter to the game window.
- Does not itself implement the DirectDraw/Direct3D COM object model.

The host source explicitly describes the lifted guest as calling real MFC42, DirectDraw, DirectSound and DirectInput through the native32 bridge. This means graphics replacement is not equivalent to replacing the whole host or recompilation runtime.

## Confirmed pcrecomp d3d6 responsibilities

The header and implementation establish that `d3d6.c` is a game-facing compatibility layer over real DirectDraw surfaces and the shared GPU3D renderer.

It patches/chains vtables for relevant DirectDraw and surface operations, including:
- DirectDraw QueryInterface and CreateSurface.
- Surface QueryInterface.
- Blt and BltFast.
- GetDC.
- Lock/Unlock.
- Palette SetEntries.
- Flip and back-buffer retrieval.
- Direct3D texture GetHandle and Load.

For Recoil's DirectDraw2 / Direct3D2 path, its source comment says:
- IDirectDraw2 QueryInterface answers IDirect3D2 with the shim's interface.
- Its device exposes IDirect3DDevice2 over the same underlying renderer.
- Texture handles are tracked by the shim.
- IDirectDraw2 CreateSurface is handled by the same surface hook used for later DirectDraw interfaces.

The renderer consumes pre-transformed `D3DFVF_XYZRHW` vertices through DrawPrimitive / DrawIndexedPrimitive, supporting lists, strips and fans, vertex colours, up to two texture-coordinate sets and two texture stages. Table fog is converted to vertex fog.

The module also:
- Tracks primary, target/back buffer and flip-chain surfaces.
- Captures 2D drawn between 3D sections as overlay layers.
- Fills the target with RGB565 key value `0x0001` so later 3D draws show through.
- Routes the present blit to GPU3D presentation.
- Handles resize and optional offscreen presentation.

This is why the replacement must preserve both the guest-facing legacy API contract and the existing 2D/3D composition behavior.

## Important implementation details / risks

Source-visible constraints in current `d3d6.c`:
- Assumes one device and one back buffer at a time.
- Uses fixed 65,536-entry surface and texture lookup tables.
- Uses fixed 16-entry-per-hook-kind vtable tracking.
- Describes object release/lifetime handling as intentionally simplified for games of this era.
- Texture upload failure can return an existing cached texture pointer; test stale-content behavior when the source version changes.
- Unsupported Direct3D methods are logged and fail rather than being fully emulated.

These are audit targets, not confirmed runtime defects. Do not patch them without a reproducing fixture.

## Required Recoil call/behavior matrix

Before integrating D7VK, extract actual Recoil use and classify each operation as required, optional, or not called.

| Subsystem | Required observations | Harness cases |
|---|---|---|
| DirectDraw object | Create, QueryInterface, caps, display mode | identity, IID mapping, HRESULT |
| Surface creation | primary, backbuffer, texture, depth, pixel format | caps, attachments, dimensions, pitch |
| COM lifetime | QueryInterface, AddRef, Release | refcount balance, identity, destruction |
| Lock/Unlock | flags, rects, nested calls, returned pitch | partial rect, wait, readonly, failure |
| Blt/BltFast | source/dest rects, fill, ROP, colour key | copy, fill, clipping, key, unsupported flags |
| Flip | chain identity, wait flags, ordering | repeated flip, lost surface, front/back identity |
| Palette | indexed surfaces, SetEntries, palette attachment | update after texture upload |
| D3D object/device | QueryInterface, device creation, caps | expected interfaces and caps |
| Textures | handle allocation, Load, surface association | handle reuse, changed source content |
| Primitive submission | FVF, topology, stride, index format | triangle list/strip/fan, indexed/non-indexed |
| Render state | texture stages, blend, alpha, fog, depth, culling | fixed-function state parity |
| 2D/3D composition | ordering and RGB565 key | menu, HUD, 2D between 3D scenes |
| Presentation | window, resize, fullscreen/windowed, frame timing | stable output and screenshot parity |

## Minimal harness sequence

Implement the harness as original test code with synthetic surfaces/vertices; never use or redistribute retail assets.

1. Create DirectDraw object and query the exact interfaces Recoil requests.
2. Create primary and backbuffer surfaces with Recoil's observed pixel formats/caps.
3. Create a texture surface; lock, write a known pattern, unlock.
4. Attach palette and/or colour key if the observed game path requires it.
5. Create the Direct3D object/device and configure the observed viewport/render states.
6. Submit one pre-transformed triangle and one textured primitive.
7. Blit a synthetic RGB565 HUD panel with key-colour holes before/after 3D.
8. Flip/present and capture pixels.
9. Repeat after resize and after changing the source texture/palette.
10. Run identical test cases against the legacy provider and D7VK; compare pixels, state, HRESULTs and object lifetime.

The first harness need not model all of DirectDraw. It must model the call sequence proven to be used by Recoil.

## D7VK verification gate

Previously recorded source research says D7VK has a DirectDraw2 implementation and maps `IID_IDirect3D2` through a D3D5 compatibility interface. This must be rechecked at the pinned commit before code is written.

Required verification:
- Correct x86 DLL architecture and export names.
- Exact DirectDrawCreate/COM interface entry points.
- QueryInterface mapping and vtable method coverage for Recoil's requested interfaces.
- DirectDraw surface formats/caps/attachments and lock pitch.
- Texture and palette semantics.
- D3D device creation, TL vertex submission and render-state coverage.
- Blit/flip/colour-key semantics and presentation behavior.
- Dependency loading under the chosen Wine/Windows test environment.
- License and redistribution obligations before vendoring or bundling any component.

A D7VK build succeeding is not enough; the harness behavior must match.

## Decision gate

Proceed to a Recoil integration only when:
1. The D7VK source/API mapping is verified at the pin.
2. The harness covers every Recoil-required call in the matrix.
3. Pixel and state parity is demonstrated for the covered behaviors.
4. The legacy renderer remains available as rollback.

Do not claim native Linux output from a Windows x86 host running under Wine. Native delivery is a separate host/runtime milestone after the graphics replacement is proven.


## Additional D7VK source verification (pinned commit)

The pinned D7VK source was subsequently fetched directly at `73b8daf0afc884113c176c578d36f0c4c427a53a`:

- `src/ddraw/ddraw2/ddraw2_interface.cpp`
- `src/ddraw/d3d5/d3d5_interface.cpp`
- `src/ddraw/d3d5/d3d5_device.cpp`
- Corresponding DDraw2 and D3D5 interface headers.

This confirms the QueryInterface mapping precisely: `DDraw2Interface::QueryInterface(__uuidof(IDirect3D2))` constructs and returns a `D3D5Interface`, whose COM type is `IDirect3D2`. The guest receives the requested IID; D3D5 is the internal compatibility implementation.

### Critical backend dependency

D7VK's `D3D5Interface` constructor calls `d3d9::Direct3DCreate9(D3D_SDK_VERSION)`, then queries the D3D9 object for `IDxvkLegacyD3DInterfaceBridge`. It throws if that bridge is unavailable and explicitly reports that `d3d9.dll` might not be DXVK.

The D3D5 device similarly queries `IDxvkLegacyD3DDeviceBridge`. It uses this bridge for legacy D3D compatibility state and device behavior.

**Therefore D7VK is not an independent Vulkan renderer.** It is the DirectDraw/legacy Direct3D compatibility frontend, and its D3D5 implementation depends on the DXVK D3D9 implementation and its private legacy bridge. The intended stack is consequently:

```
Recoil DirectDraw2 / Direct3D2 guest calls
    -> D7VK DirectDraw2 wrapper
        -> D7VK IDirect3D2-compatible D3D5 wrapper
            -> DXVK D3D9 + IDxvkLegacyD3D*Bridge
                -> Vulkan
```

This is a much more concrete candidate architecture than “replace the renderer with D7VK”. Validate the pinned D7VK build, its internal D3D5↔D3D9 bridge, and the Wine/native DirectDraw proxy behavior.

### D3D5 device behavior observed

- D7VK's D3D5 device creates a D3D9 device and applies legacy compatibility settings through the private bridge.
- `DrawIndexedPrimitive` converts the old vertex type to an FVF and calls D3D9 `DrawIndexedPrimitiveUP` with 16-bit indices.
- `DrawPrimitive` similarly converts the old vertex type and submits user-memory vertex data to D3D9.
- The `SetTextureInternal` path binds texture stage 0 and explicitly rejects paletted textures as unsupported.
- Most legacy render states are forwarded to D3D9, with selected special cases translated and some states logged as unimplemented or ignored.

These are important compatibility risks for Recoil:
1. Confirm whether Recoil uses paletted textures in its Direct3D path, or only in DirectDraw/HUD assets.
2. Confirm whether the game requires texture stages beyond stage 0. The current pcrecomp shim supports two stages; D7VK's inspected D3D5 texture binding path is stage-0-centric.
3. Confirm FVF conversion for the exact TL vertex structure and flags used by Recoil.
4. Confirm the D3D9 bridge build is from the same DXVK/D7VK source family and that its private interfaces match.
5. Verify depth-stencil attachment selection and dirty-surface upload behavior against Recoil's render-target usage.

### Revised go/no-go

Do not implement a bespoke provider abstraction first. The shortest meaningful proof is to build the pinned D7VK + its matching DXVK D3D9 dependency, then run a small DirectDraw2/IDirect3D2 harness under Wine. If the COM/API and pixel behavior pass, the integration can likely be much thinner than the previous generic provider design.

If the D7VK/DXVK pair fails a required Recoil behavior, patch the smallest missing behavior in the D7VK layer or keep the legacy pcrecomp path. Do not fork the entire graphics stack preemptively.


## Recoil host integration seam (source-confirmed)

Further inspection of the pinned Recoil host and pcrecomp native32 source identifies the smallest host-side change and the remaining presenter dependency.

### DirectDraw loading path

- Recoil's `shim_DirectDrawCreate` calls `native32_shim("DirectDrawCreate")` and then calls `d3d6_attach` on the returned DirectDraw object.
- pcrecomp native32's `ddraw_create` resolves `DirectDrawCreate` from `LoadLibraryA("ddraw.dll")`, calls it, then applies its own DirectDraw vtable fixes.
- Therefore placing the built 32-bit D7VK `ddraw.dll` in the recomp host's application directory should put D7VK in the DirectDraw load path under normal Windows DLL search order. D7VK then attempts to load `ddraw_.dll` as an explicit proxy, otherwise the system `ddraw.dll` (under Wine, Wine's DirectDraw implementation).
- The D7VK object is then additionally patched by native32's `dd_fix` for QueryInterface/CreateSurface. This hook-on-hook chain must be tested; do not assume it is harmless merely because both projects support vtable wrapping.

### Minimal graphics-host replacement

The first experiment should not rewrite the host:
1. Keep the lifted guest, native32 loader, CD-check shim, game folder, input, sound and registry behavior unchanged.
2. Remove the Recoil host's `d3d6_attach` call so pcrecomp no longer intercepts the IDirect3D2 interface ahead of D7VK.
3. Stop linking pcrecomp GPU3D/D3D6 for this experiment. D7VK owns the Direct3D compatibility layer and bundled DXVK D3D9/Vulkan backend.
4. Keep the legacy renderer build as a separate fallback configuration/branch.
5. Retain native32's `native32_on_present` callback for frame capture. It observes the DirectDraw surface presented to the primary (or primary after Flip) and can lock/read it without relying on GPU3D.
6. Revisit the optional pcrecomp presenter separately. Recoil currently calls `d3d6_window()` to obtain the game HWND and calls `d3d6_resized()` from its subclassed window procedure. Those functions disappear with d3d6.

### Window/presenter options

For the first D7VK bring-up, the lowest-risk option is to leave the game's own windowing/presentation alone and temporarily disable the extra pcrecomp presenter UI. This avoids blocking the graphics proof on window discovery.

If retaining the F10/F11/recoil.ini presenter features, obtain the HWND independently. Candidate mechanisms, in order:
- Capture the HWND passed to `IDirectDraw::SetCooperativeLevel` by a narrowly scoped native32/host hook, including the IDirectDraw2 interface returned by QueryInterface.
- If that is too invasive, enumerate this process's top-level windows when the first `PeekMessageA` occurs and identify the actual Recoil render window using class/title/visibility/ownership evidence.
- Do not keep a dummy `d3d6_window()` or assume the window is the first visible process window.

The current host's `on_present` screenshot callback already locks the presented DirectDraw surface and writes a BMP. The current screenshot thread prefers `gpu3d_shot` when GPU3D is active; that branch must be removed or guarded for D7VK mode, otherwise it will reference a renderer that is no longer linked.

### GDI/MFC compatibility warning

D7VK's pinned README explicitly warns that games mixing DirectDraw/Direct3D with GDI may not work properly. Recoil's MFC launcher and host window procedure make this a real risk. Validate these stages independently:
- MFC launcher/dialog before Direct3D device creation.
- DirectDraw surface and blit behavior.
- D3D scene rendering.
- GDI/dialog transitions while a D3D device exists.
- Return from dialogs to the scene and final presentation.

This warning is a reason to build the Recoil-specific harness and then test the actual launcher/menu; it is not proof Recoil is incompatible.
