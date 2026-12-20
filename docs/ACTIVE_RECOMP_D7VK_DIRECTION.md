# Active direction: modern Recoil recompilation with a D7VK graphics path

Updated: 2026-12-20
Status: direction reconciled; implementation audit next. No build/runtime validation claimed.

## Product goal

Produce a faithful, playable Recoil recompilation with a native Linux delivery path. This is a **recompiler project**, not a decompiler project and not a source-code reconstruction effort.

We use the existing upstream Recoil recompilation pipeline: the original x86 executable is catalogued/lifted into generated C, then compiled with the recompilation runtime. We do not build a general-purpose decompiler, invent a new x86 lifting pipeline, or rewrite the game engine.

The focused graphics objective is to replace the current Windows/D3D11-backed graphics implementation with D7VK's combined DirectDraw/legacy Direct3D frontend and bundled DXVK D3D9/Vulkan backend, while preserving the Recoil-facing DirectDraw 2 / Direct3D 2 behavior. Keep the legacy pcrecomp renderer available as a fallback until parity is demonstrated.

Wine is permitted as a **development convenience**: launching the original game, running Windows build tools or binaries, comparing behaviour, and debugging. Wine is not the architectural objective and must not be confused with recompilation. The desired delivery is a native Linux build/runtime where practical; if an intermediate build still requires Wine, record that honestly rather than calling it native.

## What we are not doing

- Not writing a decompiler or a new general-purpose recompilation engine.
- Not replacing the whole Windows API/runtime before proving the graphics path.
- Not adopting pcrecomp's Linux Win32 HLE as the primary architecture; preserve that branch as a useful experiment/reference only.
- Not rewriting the game in Rust.
- Not doing Hor+ camera/frustum changes as part of the initial graphics replacement.
- Not removing the legacy renderer before D7VK compatibility is proven.
- Not treating DXVK or D7VK as drop-in replacements without an API/behavior bridge.

## Existing architecture and the real seam

The inspected upstream Recoil source uses DirectDraw 2 / Direct3D 2-shaped guest calls. Its host calls pcrecomp's `d3d6_attach`; pcrecomp's `gpu3d/d3d6` is a title-specific API/COM compatibility layer that translates selected legacy operations into the shared GPU3D renderer and presenter.

Keep these concerns separate:

1. **Recoil-facing ABI/API adapter** — DirectDraw2/Direct3D2 COM interfaces, vtables, HRESULTs, reference counting, surface semantics and calling conventions.
2. **Graphics implementation/provider** — current pcrecomp GPU3D/D3D11 path versus the candidate D7VK implementation.
3. **2D composition and presentation** — primary/backbuffer, lock/unlock, blits, palettes, HUD overlay/key-colour composition, flip and window presentation.

D7VK is the candidate because its inspected source has a DirectDraw2 path and maps the `IID_IDirect3D2` query to its D3D5 compatibility interface. That is an interface-level lead, not compatibility proof. Recoil's actual method/structure usage must be compared against D7VK before integration.

DXVK is a separate candidate route and is not equivalent to D7VK. Do not conflate their APIs or claim that either can be dropped into the current host without an adapter.

## Execution approach

### Phase 0 — recover a reproducible baseline

1. Import the full upstream Recoil source tree and history into this target repo on a dedicated integration branch, preserving upstream as a remote and preserving all existing experiment branches.
2. Pin the exact pcrecomp revision required by the upstream Recoil baseline.
3. Build and launch the unmodified recompilation using the fastest available environment. Use Wine for Windows executables/tooling where it works; otherwise use the documented Windows x86 build environment.
4. Record exact commands, compiler/toolchain versions, commit pins, logs and launch checkpoints.
5. Do not proceed on the assumption that source inspection equals a successful build.

### Phase 1 — characterize the current renderer contract

1. Inspect the actual pinned `pcrecomp/gpu3d/d3d6.c`, headers, Recoil host call sites and CMake wiring.
2. Extract every DirectDraw/Direct3D COM method Recoil reaches, including dynamic QueryInterface paths.
3. Record surface formats/caps, primary/backbuffer relationships, Lock/Unlock flags, pitch, Blt/colour-key behavior, palettes, Flip, texture uploads, primitive FVF/stages, depth/clear and present behavior.
4. Preserve the separate RGB565 HUD/2D layer and its composition ordering; do not assume the 3D backbuffer is the whole frame.
5. Keep fixed-640x480 guest camera/projection/clipping as a separate issue. A wider host window alone is not Hor+.

### Phase 2 — prove D7VK outside the game

1. Pin the D7VK source commit and build the correct x86 Windows DLL.
2. Inspect exports/imports, architecture, dependencies and runtime assumptions.
3. Build a small synthetic DirectDraw2/Direct3D2 harness that reproduces Recoil's observed call sequence.
4. Test COM identity, QueryInterface, AddRef/Release, surface creation/attachments, lock/unlock, Blt/BltFast, colour keys, palette updates, flip, textures, device creation, primitive submission and presentation.
5. Run the same fixtures against the legacy provider and D7VK; compare pixels, state transitions and errors.
6. Use Wine to run the harness if it speeds iteration. Keep results separate from actual Recoil game validation.

### Phase 3 — integrate behind a switch

1. Add a narrow runtime provider switch; legacy remains the default.
2. Implement only the translation/adapter required by Recoil's measured API calls.
3. Do not rewrite lifted C or the Recoil engine.
4. Capture deterministic screenshots/traces for launcher, menu, briefing, HUD and first mission.
5. Compare legacy and D7VK paths; investigate every meaningful mismatch.
6. Switch the default only after parity gates pass.

### Phase 4 — native Linux delivery

After the renderer replacement is stable, determine the smallest remaining Windows-host dependencies and choose the least costly route to a Linux-native executable/runtime. Wine may remain a development oracle, but must not be silently included in a claim of native delivery. Avoid implementing unrelated Win32/MFC/codec subsystems until runtime evidence shows they are required for the agreed milestone.

## Immediate next actions

1. Inspect branch heads and create this work on `experiment/recomp-d7vk-linux`, leaving `main`, `experiment/rust-d7vk-modular` and `experiment/linux-native-win32hle` untouched.
2. Recover the complete upstream Recoil tree and pinned pcrecomp dependency; the current target repo is only a scaffold and documentation, not yet the full upstream source.
3. Fetch exact D7VK and pcrecomp source files needed for the API matrix; record commit hashes.
4. Build the call/behavior matrix from source, then design the smallest harness.
5. Validate toolchain/runtime availability locally. If shell execution is unavailable, do not claim compilation or tests.
6. Update this handoff after every verified implementation increment.

## Guardrails

- Never force-push or rewrite `main`.
- Preserve all existing experiment branches.
- Never commit retail binaries, DLLs, ISO/CAB archives, ZBD/AVI assets or generated lifted game code.
- Never edit the user's retail executable, Wine prefix, registry or saves without explicit approval.
- Keep legacy rendering as rollback until parity.
- Keep progress evidence-based; docs and source inspection are not runtime milestones.


## Platform reality of the D7VK path

The pinned D7VK README says it is intended to run D3D7/6/5/3 applications on Linux using Wine. It uses a modified DXVK D3D9 Vulkan backend and proxies Wine's DirectDraw implementation (or native Windows DirectDraw on Windows). It requires a Vulkan 1.4-capable GPU/driver in this pinned line; D7VK's README points to DXVK-Sarek as an older Vulkan compatibility alternative.

Consequences:
- The D7VK experiment is a **Windows x86 recomp host + D7VK DLL running under Wine on Linux**. It is not, by itself, a native ELF Linux executable.
- This is acceptable for the first graphics replacement and matches the user's instruction to use Wine where it speeds progress.
- Do not describe this milestone as a fully native Linux port. A true native ELF host would require a later host/API adaptation and is a separate acceptance gate.
- The current user-provided Recoil executable is PE32/i386, matching the x86 guest and the 32-bit D7VK DLL target.

### Debian/Ubuntu build prerequisites

The checked-in build helper requires:
- Git, Meson (>= 0.58), Ninja.
- i686 MinGW-w64 GCC/G++, archiver, strip, windres and objdump.
- The pinned D7VK submodules (Vulkan-Headers, SPIRV-Headers, DirectX headers, libdisplay-info and dxbc-spirv).
- A host `glslang` / `glslangValidator` executable for shader compilation.

A likely Debian/Ubuntu package set is:

```sh
sudo apt install git meson ninja-build mingw-w64 \
  gcc-mingw-w64-i686 g++-mingw-w64-i686 \
  binutils-mingw-w64-i686 glslang-tools pkg-config
```

Confirm the exact package names and available Vulkan driver support on the target distribution before treating this as a completed setup. The script's prerequisite checks remain authoritative.
