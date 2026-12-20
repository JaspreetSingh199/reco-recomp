# Linux-native Recoil port plan

Status: reconnaissance / architecture decision. No Linux build or runtime launch has been performed yet.

## Decision

Target a genuinely Linux-native executable using pcrecomp's `runtime/win32hle` runtime. Do not make Wine, Proton, or a Windows VM part of the shipped runtime. Preserve the original Recoil data files; replace the Windows host/API boundary with native implementations.

This is not a conventional source port: Recoil's executable is statically lifted to C, and its Windows imports are answered by a host runtime. The current upstream Recoil host is Windows-only, but pcrecomp already has a POSIX/SDL2 Win32 HLE used by other games.

## Verified upstream facts

Repositories:
- Recoil recomp: https://github.com/sp00nznet/recoil-recomp
- pcrecomp: https://github.com/sp00nznet/pcrecomp

Pinned revisions recorded in the previous handoff:
- recoil-recomp: `92ed7cec257e0a14520396063dc88e06be6415ce`
- pcrecomp's setup-proven baseline: `a23ba8b9f765946714590b475222050608df9bfa`
- A newer pcrecomp main was observed at `5c61db4c98cded9c79acb5ff98dea9b907527f4b`. The Linux HLE findings below are from that newer tree; do not silently replace the known Windows build pin. Select and record a Linux runtime pin after checking its compatibility with the Recoil lift.

The Recoil upstream project currently:
- Lifts `Recoil.exe` to C.
- Builds a 32-bit Windows host using `runtime/native32`.
- Uses the real Windows/MFC42 DLL, DirectDraw, DirectSound and DirectInput.
- Routes its DirectDraw 2 / Direct3D 2 calls through pcrecomp `gpu3d/d3d6`, which uses Direct3D 11.
- Ships the game's `mfc42.dll`, `MSVCP50.DLL`, `Ir50_32.dll`, ZBD data and AVI movies as local game files.
- Explicitly says its current `setup.sh` does not build on Linux.

pcrecomp's `runtime/win32hle`:
- Implements Win32 imports on libc/POSIX/SDL2, with a PE loader and guest memory model.
- Has DirectDraw 1/2/4 software support, DirectSound on SDL2, DirectInput 3/5, registry, user32/GDI, timers, threads and other Win32 APIs.
- Documents a software Direct3D implementation exposing `IDirect3D3` / `IDirect3DDevice3`.
- Has a self-test build script; documented Linux prerequisites include SDL2 and (for the flat 32-bit build) gcc multilib / i386 SDL2 development packages. A based 64-bit Linux host is also documented.
- Reports existing Linux/no-Wine games, including Tiberian Sun, Red Alert 2/Yuri's Revenge and Civilization III.

Relevant upstream docs:
- pcrecomp HLE: https://github.com/sp00nznet/pcrecomp/blob/main/runtime/win32hle/README.md
- pcrecomp GPU3D: https://github.com/sp00nznet/pcrecomp/blob/main/docs/GPU3D.md
- Recoil upstream README: https://github.com/sp00nznet/recoil-recomp/blob/main/README.md
- Recoil host: https://github.com/sp00nznet/recoil-recomp/blob/main/src/runtime/host.c
- Recoil CMake: https://github.com/sp00nznet/recoil-recomp/blob/main/CMakeLists.txt

## Recoil-specific blockers

### 1. MFC42 and MSVCP50

The current Recoil host binds the game's real MFC42 and MSVCP50 DLLs through native Windows. The HLE runtime does not document a general MFC implementation. A Linux host cannot simply load these Windows DLLs natively.

Investigate:
- Inventory the imports and exports used from both DLLs.
- Determine whether the DLLs can be lifted with the same pcrecomp x86 pipeline and mapped as guest modules.
- Determine which MFC entry points are actually reached on the launcher/menu path.
- If lifting both DLLs is impractical, implement a deliberately scoped compatibility layer for the subset used by Recoil. Do not attempt a broad MFC reimplementation before measuring the actual call surface.

### 2. DirectDraw 2 / Direct3D 2

Recoil requests `IDirectDraw2` and `IDirect3D2`. The existing Recoil `d3d6` adapter handles this interface and feeds pcrecomp's GPU3D renderer, but that renderer's current host backend is Direct3D 11 / Windows.

The Linux HLE has software DirectDraw and a software Direct3D implementation documented as `IDirect3D3`. Verify whether its COM layer can expose the older `IDirect3D2` and `IDirect3DDevice2` contracts. Likely work:
- Implement or adapt the DirectDraw2 QueryInterface path to return an IDirect3D2-compatible object.
- Map the Recoil methods, structures, texture handles and render states to the HLE software rasterizer.
- Preserve the Recoil-specific texture and surface semantics proven by the Windows adapter.
- Add interface-level self-tests before launching the game.

Do not assume that the Windows `d3d6.c` can simply be compiled on Linux; it depends on the Windows Direct3D 11 backend.

### 3. MFC window / message lifecycle

The current Recoil host customizes the game window, hooks PeekMessage, attaches the pcrecomp presenter and routes input. The Linux host must instead use the HLE window manager and SDL2 screen/pump. Reuse the game-specific behavior only where it is still needed; do not carry over Win32 window subclassing.

### 4. Movies / Indeo

The disc includes `Ir50_32.dll` and AVI files. The current Windows host relies on the game's Indeo codec. The HLE documents Bink/FFmpeg support, not a general Video-for-Windows / Indeo path.

Investigate whether the retail AVI streams can be decoded with system FFmpeg/libavcodec. If so, provide a small game-facing movie shim that feeds decoded frames and audio into the HLE's surfaces/audio path. Keep movie playback isolated so it can be disabled during initial boot tests.

### 5. Sound, input, registry and filesystem

The HLE already documents SDL2 audio, DirectInput, an in-memory registry and mapped Windows paths. Confirm Recoil's exact imports and runtime behavior against those shims. Seed the expected Zipper registry keys and map the original game directory without modifying retail files.

## Execution plan

1. **Pin and build the HLE baseline on Linux.** Clone pcrecomp at a selected revision, run `runtime/win32hle/build_selftests.sh`, record compiler, architecture, SDL2 versions and results. Prefer a 64-bit based host if the Recoil guest-memory model and HLE support it; also keep 32-bit flat as a reference if dependencies are available.
2. **Audit Recoil's actual dependency surface.** Use the retail `Recoil.exe`, `mfc42.dll`, `MSVCP50.DLL` and `Ir50_32.dll` to produce import/export inventories. Identify all dynamic `GetProcAddress` lookups and COM interfaces. Separate imports from functions actually reached at boot.
3. **Create a Linux host skeleton.** Adapt the game-specific boot, path mapping, command line and logging from Recoil's `host.c` to `win32hle` APIs. Start permissively so unresolved imports identify themselves. Do not add the Windows `gpu3d` / `present` modules.
4. **Bring up PE mapping and CRT.** Map Recoil and resolve the CRT/Win32 imports needed to reach its entry point. Then resolve MFC/MSVCP dependencies based on measured execution.
5. **Bring up the launcher in SDL2.** Initially stub/disable movies and nonessential audio if needed. Validate input, menu rendering and settings persistence.
6. **Implement the Direct3D 2 → HLE software rasterizer adapter.** Add focused COM/self-tests; then render a known Recoil scene.
7. **Add AVI playback.** Use FFmpeg/libavcodec if codec support is available; validate the intro and briefing separately.
8. **Play through the first mission.** Test keyboard/mouse, sound, saves/settings and filesystem behavior. Only then consider performance work or a GPU renderer.

## Acceptance gates

- [ ] pcrecomp HLE self-tests pass on the target Linux distribution.
- [ ] Recoil PE maps and all boot-critical imports resolve.
- [ ] Recoil launcher opens in a native SDL2 window.
- [ ] 640x480 / Direct3D card selection succeeds.
- [ ] Main menu and campaign briefing render.
- [ ] First mission loads and renders.
- [ ] Player controls work.
- [ ] Audio works; movie playback is either supported or explicitly documented as a known limitation.
- [ ] No Wine/Proton/Windows VM is involved in the shipped runtime.

## Guardrails

- Keep this work on `experiment/linux-native-win32hle`; do not touch `main`.
- Preserve the existing `experiment/rust-d7vk-modular` branch.
- Never commit retail executables, DLLs, CABs, ISO/BIN images, AVI/ZBD assets or generated lifted C.
- Do not claim a Linux build or game launch until the exact commands have been run and their output recorded.
- Keep progress evidence-based. A documented plan is not an implementation milestone.
