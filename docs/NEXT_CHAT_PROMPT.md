# Recoil Recomp — Next Chat Handoff

Updated: 2026-12-20
Target repository: https://github.com/JaspreetSingh199/reco-recomp
Active branch: `experiment/recomp-d7vk-linux`
Base branch: `main`

## Historical bootstrap state (preserved; see latest active-direction section below)

The target repository was previously empty. The GitHub Contents API now successfully created the first commit, so the repository is bootstrapped and writes work.

- `main` bootstrap commit: `11b5340af0999ad6262369adc43416f1783777d8`
- Working branch: `experiment/rust-d7vk-modular`
- Do not force-push or rewrite `main`.
- All current implementation work below is committed to the working branch.

## User's objective

**Current top priority: deliver a launchable Recoil recomp baseline.** Get the unmodified upstream project building and running first. D7VK/DXVK, Rust modularization, Hor+ and mod support are later work, not blockers for the first launch.

## Repositories

- Permanent target: `JaspreetSingh199/reco-recomp`
- Research repo: `JaspreetSingh199/reco-1999`
- Actual upstream recomp: `sp00nznet/recoil-recomp`
- Shared toolkit: `sp00nznet/pcrecomp`
- D7VK source: `WinterSnowfall/d7vk`

## Upstream findings

- Upstream baseline inspected: `92ed7cec257e0a14520396063dc88e06be6415ce` (2026-12-13); upstream `main` was the only branch seen.
- Upstream README reports a working first-mission slice, launcher/menu/briefing/gameplay, native x86 host, 6,850 catalogued functions and zero lift errors. These are upstream claims; reproduce locally before treating as verified.
- Recoil uses DirectDraw 2 / Direct3D 2-shaped guest interfaces. Host calls `d3d6_attach` after `DirectDrawCreate`.
- CMake is 32-bit MSVC/clang-cl and links pcrecomp native32/recomp32, `pcrecomp_gpu3d`, and `pcrecomp_present`.
- Existing graphics path is pcrecomp `gpu3d/d3d6`: guest-facing compatibility shim plus shared D3D11 rasterizer. GPU3D documentation says COM remains title-specific.
- Do not simply delete `d3d6.c` or replace `gpu3d.c` with D7VK. The adapter/API layer and shared rasterizer are different architectural concerns.
- pcrecomp main observed at `5c61db4c98cded9c79acb5ff98dea9b907527f4b`. Historical branches seen: `runtime-d3d6`, `runtime-gpu3d`, `gpu3d-stage1`, `gpu3d-d3d6-directx5`, `feat/gpu3d-gamez`.
- D7VK pinned source revision: `73b8daf0afc884113c176c578d36f0c4c427a53a`.
- DXVK's usual D3D9 backend is not a direct DirectDraw2/D3D2 implementation; it needs an explicit old-API translation bridge.

## Architecture decision

```
Recompiled guest
  -> Recoil-specific x86 COM/DirectDraw adapter
  -> stable provider boundary
      -> legacy pcrecomp gpu3d/d3d6
      -> D7VK adapter (planned)
      -> DXVK adapter via older-API translation (planned)
```

Rust owns config, provider discovery/selection, capability reporting, diagnostics, content manifests and package resolution. Keep ABI-sensitive x86 Windows COM glue small and explicit, likely using `extern "system"`, opaque pointers and strict tests for vtable layout, HRESULT, AddRef/Release, structure packing, surface ownership and thread affinity. Do not rewrite lifted C wholesale in Rust.

## Files committed to target branch

- `README.md` — bootstrap project direction and guardrails.
- `docs/RECOMP_D7VK_MODULARIZATION_RESEARCH.md` — source audit, architecture and mod plan.
- `tools/build-d7vk-x86.sh` — pinned x86 D7VK build helper; not yet run end-to-end.
- `rust/Cargo.toml` — workspace.
- `rust/README.md` — local test/run instructions.
- `rust/crates/recoil-graphics-core` — backend config/registry/validation plus data-only content manifest and dependency ordering.
- `rust/crates/recoil-graphics-cli` — provider status and explicit backend selection diagnostics.

Current state is scaffolding only. Legacy GPU3D is the only integrated provider. D7VK and DXVK are deliberately rejected as not integrated. No D7VK DLL is loaded and no renderer switch has been made.

## Important: validation status

No Cargo tests or Windows build have been executed in this environment. Do not claim compilation or runtime success. Next local validation:
```sh
cd rust
cargo fmt --all -- --check
cargo test --workspace
cargo run -p recoil-graphics-cli -- status
cargo run -p recoil-graphics-cli -- d7vk
```
Also run `bash -n tools/build-d7vk-x86.sh` before attempting the D7VK build. The Meson option names and Win32 cross-file were checked against the pinned D7VK source. The candidate DLL search arithmetic was corrected, but still run the syntax check locally.

## Reco research to consult

Use `JaspreetSingh199/reco-1999`, especially `research/reco`, for:
- GameZ v15 world/geometry/display-instance streams.
- Texture format codes, palettes and material-to-texture mapping.
- Mission animation event/keyframe parsing.
- M1 asset pipeline and renderer bundle.
- Coordinate-system and transform uncertainties.
- HUD experiments: RGB565 DirectDraw surface, separate 3D target, keyed overlay compositing.

Use research to define semantics and stable asset IDs. Do not copy retail binaries, copyrighted game assets or generated lifted code into this repository. Use synthetic fixtures and original code.

## Mod support direction

Start with data-driven packages, not native injection:
1. Versioned `ContentManifest`: stable IDs, package/schema version, hashes, dependencies, target game and mount priority.
2. Safe package reader and payload hash verification.
3. Deterministic overlay resolution.
4. Texture/material overrides based on confirmed Reco asset keys.
5. Mission packages only after loader boundaries are mapped.
6. Declared config/gameplay overrides; Classic defaults remain immutable.
7. Script/plugin API only after safe runtime hook points are proven.

The current manifest code validates metadata/path shape and dependency order only. It does not read archives, verify payload hashes, mount files or alter runtime assets. Semver is intentionally constrained to three numeric components for now.

## Next tasks — in order

1. Fetch and inspect the target branch tree and current commit; ensure all expected files are present.
2. Create/update this handoff in target branch with the current exact state.
3. Review and correct the D7VK build script; run shell syntax check.
4. Run Rust formatting, tests and CLI locally if an execution environment is available. Fix compile/test failures; never infer pass.
5. Import/preserve the upstream recomp source and history in this target repository without rewriting user work or upstream history. Confirm the safest GitHub/local workflow before changing default branch.
6. Reproduce the original upstream Windows x86 build/run using the user's own retail files.
7. Inspect Recoil call sites and D7VK exports/source to build a concrete API compatibility matrix.
8. Build a standalone synthetic DirectDraw/D3D2 harness before touching the host.
9. Add native adapter boundary and Rust provider lifecycle; keep legacy backend as rollback.
10. Compare menus, intro, briefing, HUD, first mission, input, palette, blit/flip/lock behavior. Require parity before defaulting to D7VK.
11. Evaluate DXVK only as a distinct bridge path.
12. Continue data-only mod package work after runtime seams are understood.

## Guardrails

- Never change upstream `main`.
- Do not force-push or rewrite target `main`.
- Do not replace the legacy renderer until parity is demonstrated.
- Do not modify the retail executable, Wine prefix, registry or saves.
- Do not commit retail assets, binaries or lifted game code.
- Do not inflate progress percentages.
- Do not spend DeepSeek budget without explicit approval.
- Commit validated increments and keep this handoff accurate.


## 2026-12-20 renderer/source investigation update

New source-backed analysis: `docs/RENDERER_BOUNDARY_AND_HOR_PLUS.md`.

Important correction to the renderer plan:
- Upstream Recoil source confirms its engine transforms, projects and clips 3D geometry on the CPU into a fixed 640x480 view, then submits pre-transformed TLVERTEX geometry. Replacing DirectDraw/D3D provider alone cannot produce true Hor+; camera/frustum/clipping changes are a separate guest-engine task.
- pcrecomp's `runtime/gpu3d/d3d6.c` is an API compatibility/translation layer around real DirectDraw surfaces and a shared GPU3D rasterizer. It intercepts surface creation, QueryInterface, Lock/Unlock, Blt/BltFast, palette changes, Flip/backbuffer, selected Direct3D device/viewport calls, and presentation.
- This creates three seams to test separately: legacy API/COM compatibility, 3D translation/rasterization, and 2D/HUD composition/presentation.
- Reco research independently supports the separate RGB565 CPU HUD surface + 3D target + key-colour composite model. Preserve that contract while swapping providers.
- D7VK's DirectDraw2 QueryInterface path mapping IID_IDirect3D2 to its D3D5 interface is promising but not yet compatibility proof.

Audit risks in current pcrecomp d3d6 source (not yet confirmed runtime defects): fixed 65,536-entry surface/texture tables with slot-zero fallback on exhaustion; fixed 16-vtable hook bookkeeping; intentional non-release of objects; stale GPU texture can be returned after a changed source surface fails to lock/upload; several legacy Direct3D methods are explicitly unsupported. First build a call/behaviour matrix and regression harness before hardening.

The actual Recoil repo does not track pcrecomp as a Git submodule; its setup/build expects a sibling pcrecomp checkout. Copying host.c alone is not a complete source import. Target repo still does not contain the upstream Recoil source tree or its history.

A local container/shell attempt failed with an environment ClientError, so no clone/import/build/test was possible in this turn. Do not claim source import or validation. The next safe import requires a local git workflow that preserves upstream history and merges into a new integration branch, not target main.

Rust manifest bug fix committed:
- `396bb5c78096a274643a06628c91d2023c995f3a`
- `dependency_order` now rejects duplicate package IDs with a dedicated `DuplicatePackage` error.
- `minimum_version` is now enforced against the resolved dependency's three-part numeric version; regression tests added.
- Still uncompiled/unrun; run cargo fmt and cargo test when local shell is available.

Next tasks:
1. Import full upstream Recoil source/history on a new integration branch, preserving target main and existing experiment branch.
2. Add the required pcrecomp sibling checkout at a pinned revision; record the exact upstream-required revision.
3. Inspect upstream build/setup scripts and reproduce baseline before modifying source.
4. Trace Recoil's actual DirectDraw/Direct3D calls; build the API/behaviour coverage matrix.
5. Add a synthetic DDraw2/D3D2 harness covering surface lifetime, lock/unlock, palettes, blit, flip, depth, primitives and present.
6. Investigate pcrecomp table capacity, COM lifetime and stale texture failure with tests; patch only proven defects.
7. Prototype D7VK at the API boundary while retaining legacy GPU3D as rollback.
8. Keep the Hor+ camera/frustum experiment separate from backend work.
9. Continue using reco-1999 research for geometry/material/HUD semantics, with provenance/confidence labels.


## 2026-12-20 — priority reset: launchable Recoil baseline

The user's current instruction supersedes the earlier research-first/D7VK-first objective:

> When the user returns, they should be able to launch Recoil from our project.

The first deliverable is now the **unmodified upstream recomp baseline**, not Rust provider scaffolding, D7VK, DXVK, Hor+ or mod support. Do not spend time extending those until the baseline can launch.

### Verified upstream build contract

Inspected upstream at `sp00nznet/recoil-recomp@92ed7cec257e0a14520396063dc88e06be6415ce`:

- `Setup.cmd` delegates to `tools/setup.ps1`.
- Setup prerequisites: Windows 10/11, Python 3.10+ with `pefile` and `capstone`, Git, Visual Studio 2022 C++ x86 tools, CMake and Ninja (provided by the VS workload), and a sibling `pcrecomp` checkout.
- Setup clones `sp00nznet/pcrecomp` `main` when the required toolkit is absent. The upstream README reports a tested pcrecomp revision around `a23ba8b` / PR #267; record the exact toolkit commit used in our reproducible baseline rather than silently tracking a moving branch.
- Pipeline: user-supplied disc/install -> `game/`; `tools/catalog.py` -> `work/functions.json`; `run_lift.py` -> `src/recomp/gen/`; `build.cmd` -> `build/recoil.exe`; then `build/recoil.exe --run`.
- The host is 32-bit MSVC x86 and uses pcrecomp `runtime/native32`, `runtime/recomp32`, `gpu3d/d3d6`, and `present`.
- First launch opens the game's launcher. Select 640x480 and Card 1 (Direct3D), then Game > Start.
- `setup.sh` explicitly says there is no Linux/macOS build yet. No supported Wine build path is documented in this upstream revision.
- `tools/gamefiles.py` accepts a drive, BIN/CUE, ISO, disc folder containing `data1.cab`, or installed folder containing `Recoil.exe`. It checks for Recoil.exe, MFC42/MSVCP50, ZBD data and video. It does not run the original installer or write registry settings.
- Original game files, generated lifted C, catalog and work products are gitignored and must remain local. Never commit or upload them.

### User-provided input files observed in this session

The uploaded files are mounted in the execution runtime, including `/mnt/data/Recoil.exe` (1,254,912 bytes) and `/mnt/data/data1.cab` (187,858,944 bytes), plus the setup files and ZBD/AVI archives. These are inputs only; no game extraction or build was completed.

### Execution limits encountered

- The container shell tool returned an internal ClientError.
- Python runtime is Linux and has git/cmake/ninja, but no Cargo/Rust, Wine, or MinGW cross compiler.
- A direct `git ls-remote` attempt failed because this runtime cannot resolve github.com.
- GitHub connector reads work, but its Contents API cannot faithfully import the entire upstream Git history/tree by itself.
- Therefore no upstream source import, extraction, compilation, launch or runtime validation has occurred. Do not claim otherwise.

### Exact next actions

1. Obtain a Windows 10/11 build environment with VS 2022 C++ x86 tools. The upstream project cannot be built here on Linux using its documented setup.
2. Clone the full upstream repo with history at the pinned baseline, and clone the compatible pcrecomp sibling. Preserve upstream as a remote.
3. Import/merge the existing target experiment branch into a new integration branch based on upstream. Keep target `main` and `experiment/rust-d7vk-modular` intact; no force push.
4. Run upstream setup against the user's own disc/install files. If using the supplied loose Recoil files, stage a local install folder only after checking all required DLL/ZBD/video inputs are present. Prefer the original disc extraction path when complete.
5. Run catalog, lift, build and host dry-run. Inspect `setup.log`; record exact compiler/toolkit revisions and outputs.
6. Launch `build/recoil.exe --run`, configure 640x480 / Card 1 Direct3D, reach main menu, then test intro/briefing/first mission. A successful compile alone is not the launch milestone.
7. Only after baseline runtime succeeds, reintroduce the Rust modularization experiment as a separate layer/branch. Keep legacy graphics path untouched until compatibility is proven.
8. Update this handoff with exact branch/commit, toolkit pin, build logs, and what was actually launched.

### Launch milestone definition

- Full upstream source and history are present in our project.
- Reproducible local setup/build completes without modifying the retail source or registry.
- `build/recoil.exe --run` opens the Recoil launcher.
- The game reaches the main menu; ideally also the first mission with input/rendering.
- Exact tested commands and environment are documented.


## 2026-12-20 — exact baseline/toolkit pin verified

A follow-up GitHub commit search resolved the toolkit ambiguity:

- Upstream Recoil baseline: `sp00nznet/recoil-recomp@92ed7cec257e0a14520396063dc88e06be6415ce`.
- Exact pcrecomp revision used by upstream's fresh-clone setup proof: `sp00nznet/pcrecomp@a23ba8b9f765946714590b475222050608df9bfa` (commit message: DirectDraw2 / Direct3D2 / Device2 / Texture2 support for Recoil, PR #267).
- Upstream Recoil commit `5f33b8bd6e68379b3dc113727db4ce2ad8421562` explicitly records that setup was proven from a fresh clone on plain pcrecomp main at `a23ba8b`; the later README repeats that pin.
- pcrecomp's inspected later main was `5c61db4c98cded9c79acb5ff98dea9b907527f4b` (Dec 18), but do **not** substitute it for the proven setup pin without a regression build. Use exact `a23ba8b9f765946714590b475222050608df9bfa` for the first reproducible baseline.

The upstream repository's latest commit at the inspected point remains `92ed7cec257e0a14520396063dc88e06be6415ce` (Dec 13). No later Recoil commits were found in the repository commit search.

No runtime/build progress is implied by this source-pin discovery. Windows build and launch remain outstanding.


## 2026-12-20 — direction change: native Linux port

The user has explicitly changed the target: pursue a genuinely Linux-native Recoil build ("if they can fake it so can we"), not a Windows-only launch baseline. Keep the previous Windows baseline notes as historical context, but this new Linux-native path is now the active priority.

New branch:
- `experiment/linux-native-win32hle`
- Created from the prior handoff commit `34ab77a69cb1b7ff321220bca5a5e672473d9f73`.
- Linux port plan: `docs/LINUX_NATIVE_PORT_PLAN.md`
- Plan commit: `76b3416326b7b005d029b8e93ca4ab129202de15`
- Keep `main` and `experiment/rust-d7vk-modular` unchanged.

### New source findings

The pcrecomp README and `runtime/win32hle/README.md` document a real native Linux path:
- Win32 PE loading and import shims implemented on POSIX/libc/SDL2, no Wine.
- DirectDraw 1/2/4 software layer, DirectSound, DirectInput, registry, user32/GDI, timer/thread support.
- Software Direct3D HLE exposes `IDirect3D3` / `IDirect3DDevice3`.
- Linux selftests: `runtime/win32hle/build_selftests.sh`; documented Debian/Ubuntu prerequisites include SDL2 and gcc multilib/i386 SDL2 dev packages for 32-bit flat mode, or SDL2 dev packages for based 64-bit mode.
- The HLE README reports Tiberian Sun, Red Alert 2/Yuri's Revenge and Civilization III running on Linux without Wine.

Recoil-specific compatibility gaps confirmed from upstream source:
1. Current Recoil host uses `runtime/native32`, real MFC42/MSVCP50 DLLs and Windows API. It cannot be reused unchanged as a Linux host.
2. Recoil uses `IDirectDraw2` -> `IDirect3D2` / `IDirect3DDevice2`. pcrecomp's existing `gpu3d/d3d6` implements this API for Recoil but depends on the Windows Direct3D 11 backend. HLE's documented software renderer exposes D3D3 interfaces. Need a D3D2-to-HLE adapter or older interface implementation.
3. Recoil ships `mfc42.dll`, `MSVCP50.DLL`; current host loads them natively. Investigate lifting these DLLs or implementing only the actually-used MFC surface. First inventory imports and trace reachable calls; do not speculate a full MFC rewrite.
4. Recoil's shipped `Ir50_32.dll` / Indeo 5 and AVI files need a native decode route. HLE docs describe Bink/FFmpeg but not general VFW/Indeo. Investigate FFmpeg/libavcodec AVI decode and a small game-facing movie shim.
5. Adapt game-specific host logic (game folder, registry seed, CD check, logging, input, movie/audio toggles) to `win32hle` and SDL2; do not carry Windows window subclassing or D3D11 presenter code across.

### Immediate next actions

1. Read `docs/LINUX_NATIVE_PORT_PLAN.md` first.
2. Inspect the pinned/current pcrecomp HLE runtime and run its self-tests on Linux as soon as local shell/container execution is available. Record exact commit and compiler/dependency versions.
3. Audit imports/exports of Recoil.exe, mfc42.dll, MSVCP50.DLL and Ir50_32.dll; distinguish imported APIs from calls actually reached on launcher/menu startup.
4. Prototype a minimal Linux Recoil host against `win32hle`, initially with permissive unresolved-import stubs and movies disabled.
5. Bring up PE mapping/CRT, then solve MFC dependencies based on measured runtime calls.
6. Implement and test the Recoil D3D2 COM adapter to the HLE software rasterizer.
7. Add FFmpeg-backed AVI playback only after launcher/menu boot works.
8. Reach main menu, briefing and first mission with native SDL2 input/render/audio. No Wine/Proton/Windows VM in shipped runtime.

### Validation status

The pcrecomp HLE and its Linux games are upstream-documented, not locally reproduced in this environment. No Linux HLE selftests, Recoil Linux build, or Recoil runtime launch has been run yet. The container shell previously returned ClientError; retry local execution before claiming any test result. Keep progress evidence-based.


## 2026-12-20 — corrected active objective: modern recompilation + D7VK graphics replacement

This section supersedes the earlier Linux HLE plan as the active product direction. Keep the HLE plan and branch as historical research; do not continue expanding it as the main implementation.

### User's clarified objective

- Build on the existing Recoil recompilation pipeline. **This is a modern recompilation project, not a decompiler/source-reconstruction project.**
- Preserve the original x86 guest behavior and existing lifted C/runtime approach.
- Replace the current Windows/D3D11-backed graphics implementation with a D7VK-based legacy DirectDraw/Direct3D path, retaining Recoil's DirectDraw2 / Direct3D2-facing contract.
- Wine is allowed as a development convenience for running original/game binaries, build tools and test harnesses. Wine is not the product objective. Native Linux delivery remains the goal where practical.
- Do not write a new decompiler, x86 lifter, game engine or broad Win32 HLE before proving it is needed.
- DXVK is a separate alternative and must not be conflated with D7VK.
- Hor+ camera/frustum work is separate from graphics-provider replacement.

### Active branch

- New working branch: `experiment/recomp-d7vk-linux`
- Created from `experiment/linux-native-win32hle` so no previous work is discarded.
- Previous branches remain intact: `experiment/rust-d7vk-modular`, `experiment/linux-native-win32hle`.
- `main` remains untouched.
- Added `docs/ACTIVE_RECOMP_D7VK_DIRECTION.md`.
- Updated `README.md` to state the corrected objective.
- Branch commits include the direction document and README alignment. The latest handoff update is being committed now.

### Key architecture correction

The renderer must be treated as three separate seams:

1. Recoil-facing DirectDraw2 / Direct3D2 COM compatibility: vtables, QueryInterface, HRESULTs, reference counting, surface lifetime and ABI.
2. Graphics implementation/provider: current pcrecomp GPU3D/D3D11 implementation versus candidate D7VK path.
3. 2D composition and presentation: primary/backbuffer, Lock/Unlock, Blt, palettes, Flip, HUD overlay/key-colour composition and final present.

Do not replace the shared GPU3D renderer by blindly swapping one source file. The existing pcrecomp `d3d6` layer is title-specific compatibility glue around a shared renderer/presenter. D7VK's `IDirect3D2` QueryInterface mapping is promising but not proof of Recoil behavior parity.

### Immediate work queue

1. Import the full upstream Recoil source tree/history into a dedicated integration branch, preserving upstream as a remote. The current target repo is only a scaffold and docs; source import is still outstanding.
2. Pin the exact pcrecomp revision required by upstream Recoil and build the baseline with the fastest workable environment. Use Wine where useful; otherwise use the documented Windows x86 toolchain.
3. Pin D7VK and inspect its actual DirectDraw2/Direct3D2 implementation, build architecture, exports/imports and dependencies.
4. Extract Recoil's actual COM/API call surface from host and pcrecomp source.
5. Create a small synthetic DirectDraw2/Direct3D2 harness. Compare legacy and D7VK behavior before touching the game.
6. Integrate D7VK behind an explicit switch; legacy remains default and rollback.
7. Compare launcher, menu, briefing, HUD and first-mission output. Require parity before defaulting to D7VK.
8. Only after graphics stability, scope remaining native Linux host dependencies from runtime evidence.

### Validation truth

- No full upstream source import into this repo has been performed.
- No D7VK build, synthetic harness, Wine launch, native Linux build or Recoil game launch has been run in this environment.
- The container shell has previously returned ClientError. GitHub connector operations work for documentation, but cannot substitute for a local compiler/runtime or faithfully import the entire upstream Git history by individual content writes.
- Do not claim a build, test, launch, or native port until actually executed. Record exact commands, source pins and logs.

### Guardrails

- Never rewrite/force-push `main`.
- Preserve all experiment branches.
- Do not commit retail Recoil binaries, DLLs, CAB/ISO archives, ZBD/AVI assets or generated lifted C.
- Do not modify the retail executable, Wine prefix, registry or saves without explicit approval.
- Keep progress metrics honest. Source inspection and documentation are not implementation or runtime milestones.


### D7VK backend dependency clarification (verified against pinned source)

The pinned D7VK source was fetched and inspected:
- `src/ddraw/ddraw2/ddraw2_interface.cpp`
- `src/ddraw/d3d5/d3d5_interface.cpp`
- `src/ddraw/d3d5/d3d5_device.cpp`
- `src/ddraw/meson.build`
- `src/d3d9/meson.build`
- D7VK `README.md`

Important correction to avoid a false dependency:
- `IDirectDraw2::QueryInterface(IDirect3D2)` returns D7VK's `D3D5Interface`, whose guest COM type is `IDirect3D2`.
- D7VK's D3D5 frontend calls its internal `d3d9::Direct3DCreate9` and queries D7VK's private legacy bridge.
- `src/ddraw/meson.build` links `d3d9_static` into the `ddraw` shared library. The modified DXVK D3D9/Vulkan backend is bundled into the built D7VK `ddraw.dll`; do not add a separate arbitrary `d3d9.dll` dependency.
- D7VK proxies the underlying Wine or native Windows DirectDraw implementation for surface/2D operations. Its README describes the Linux use case as running with Wine.
- The existing `tools/build-d7vk-x86.sh` copies only `ddraw.dll`; this is consistent with the pinned Meson build, which links the D3D9 backend statically into it.

Correct stack:
```
Recoil DirectDraw2 / Direct3D2
  -> D7VK ddraw.dll
      -> Wine/native DirectDraw proxy (surfaces and 2D)
      -> D7VK IDirect3D2-compatible D3D5 frontend
          -> bundled modified DXVK D3D9 backend
              -> Vulkan
```

Additional compatibility risks observed:
- D7VK's D3D5 device submits DrawPrimitive/DrawIndexedPrimitive to D3D9 user-memory draw calls after FVF conversion.
- Its texture binding path uses stage 0 and rejects paletted textures.
- Need to verify Recoil's actual texture formats, palette usage and stage requirements before declaring parity.
- D7VK's README explicitly says D3D retained-mode applications are unsupported and warns about games mixing DDraw/D3D with GDI. Recoil's actual mix of DirectDraw, MFC/GDI and D3D must be tested, not assumed compatible.

No build or runtime test has been run; this is pinned-source inspection only.


### Local execution check in this session (2026-12-20)

- Confirmed uploaded `/mnt/data/Recoil.exe` is a PE32 Intel i386 Windows GUI executable. SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. This is a local identification hash only; the retail executable is not added to Git.
- Retrieved the complete Recoil upstream tree metadata at the pinned commit: 23 tracked blobs, no recursive tree truncation. The repository snapshot is small, but the Git history is still not imported into this target repo.
- Retrieved and inspected the pinned D7VK `README.md`, `meson.build`, `meson_options.txt`, `build-win32.txt`, `src/meson.build`, `src/ddraw/meson.build`, `src/ddraw/ddraw.def`, `src/ddraw/ddraw_main.cpp`, `src/ddraw/ddraw2/ddraw2_interface.cpp`, `src/ddraw/d3d5/d3d5_interface.cpp`, `src/ddraw/d3d5/d3d5_device.cpp`, and `src/d3d9/meson.build`.
- Confirmed D7VK builds its modified DXVK D3D9 backend as `d3d9_static` and links it into the DDraw DLL. The helper's single-DLL output is correct.
- Copied the current repository's `tools/build-d7vk-x86.sh` contents into a temporary local file and ran `bash -n`: **PASS**. This validates shell syntax only, not Meson configuration or compilation.
- Local environment has `git` and `ninja`, but no `wine`, `meson`, or i686 MinGW compiler/binutils. GitHub network access from the shell also fails DNS resolution. Therefore the D7VK build and game launch cannot be run in this environment.
- The Recoil host integration audit now records the exact seam: native32 loads `ddraw.dll`, Recoil then calls `d3d6_attach`; D7VK must receive the DirectDraw COM object without the d3d6 hook. The optional presenter currently obtains its HWND through `d3d6_window()`, so that window helper must be replaced or the presenter bypassed for the first test. native32's `native32_on_present` callback already provides a renderer-independent DirectDraw frame-capture path.

No runtime progress is implied by these checks.


### D7VK build-helper hardening

Updated `tools/build-d7vk-x86.sh` on the active branch:
- Checkout the exact D7VK commit **before** initializing submodules, so submodules resolve to the pinned commit's gitlinks rather than the default branch's revisions.
- Verify the existing source checkout's `origin` matches the expected D7VK repository.
- Verify submodules are initialized at their pinned revisions.
- Reconfigure an existing Meson build directory instead of failing on every rerun.
- Verify the produced DLL is PE32/i386 and exposes `DirectDrawCreate`, `DirectDrawCreateEx` and `DirectDrawCreateClipper`.
- Print the DLL SHA-256 and explicitly document that the modified DXVK D3D9 backend is statically linked into `ddraw.dll`.

The updated script contents pass `bash -n` in the available shell. The actual build remains blocked because this environment lacks Meson, Wine and the i686 MinGW toolchain, and cannot resolve github.com from the shell. No build is claimed.


## 2026-12-20 — Bessy local build-machine handoff / Fish shell correction

The user is continuing D7VK build preparation on **Bessy**, their Lenovo IdeaPad Gaming 3 15ACH6 with NVIDIA GeForce RTX 3050 4GB. Their interactive shell is **Fish**, not Bash.

### Important command-format correction

Do not give Bash loop syntax (`for ...; do ...; done`) as a command to paste directly into the user's Fish prompt. For future local diagnostics, use Fish-native syntax. Example:

```fish
printf '\n=== OS ===\n'
cat /etc/os-release

printf '\n=== ARCH ===\n'
uname -m

printf '\n=== GPU ===\n'
lspci -nn | grep -Ei 'VGA|3D|Display'

printf '\n=== NVIDIA DRIVER ===\n'
nvidia-smi

printf '\n=== VULKAN ===\n'
if command -q vulkaninfo
    vulkaninfo --summary
else
    echo 'MISSING: vulkaninfo'
end

printf '\n=== BUILD TOOLS ===\n'
for tool in git meson ninja i686-w64-mingw32-gcc i686-w64-mingw32-g++ i686-w64-mingw32-ar i686-w64-mingw32-strip i686-w64-mingw32-windres i686-w64-mingw32-objdump glslangValidator wine
    if command -q $tool
        printf '%-36s %s\n' $tool (command -v $tool)
    else
        printf 'MISSING: %s\n' $tool
    end
end
```

The checked-in tools/build-d7vk-x86.sh is intentionally a Bash script (it uses Bash features such as arrays, mapfile, and [[ ... ]]). From a Fish prompt, invoke it explicitly as:

```fish
bash tools/build-d7vk-x86.sh
```

Do not rewrite the build helper into Fish; its shebang and Bash implementation are appropriate for a portable build script. Fish is the user's interactive shell, not a constraint on the script interpreter.

### Current local-machine preparation status

- Target machine: Bessy (Lenovo IdeaPad Gaming 3 15ACH6, NVIDIA GeForce RTX 3050 4GB).
- Interactive shell: Fish.
- No Bessy OS release, NVIDIA driver version, Vulkan loader/ICD version, Vulkan API level, or installed build-tool inventory has yet been collected in this session.
- No packages have been installed and no system configuration has been changed.
- First step is to run the Fish-native diagnostic block above and inspect the output before recommending packages.
- Verify Vulkan support against the pinned D7VK requirement (Vulkan 1.4 in the inspected source line); do not infer support from the RTX 3050 model alone.
- Keep system changes separate from Wine prefixes and Recoil files. Do not install D7VK into a prefix or alter registry/game files during toolchain setup.

### Next action

Ask the user to run the Fish-native diagnostic block on Bessy and paste the output. Then identify only missing prerequisites for the pinned x86 D7VK build, check the distro's package names, and provide Fish-compatible installation/invocation commands. No build or runtime milestone is claimed until the DLL is actually built and verified.


## 2026-12-20 — Bessy diagnostics received (CachyOS / hybrid AMD+NVIDIA)

The user supplied diagnostics from Bessy using Fish.

### Hardware and OS observed

- OS: CachyOS rolling, Arch-based (`ID=cachyos`, `ID_LIKE=arch`).
- Architecture: x86_64.
- Discrete GPU: NVIDIA GeForce RTX 3050 Laptop GPU, PCI `10de:25a2`, 4 GiB VRAM.
- Integrated GPU: AMD Cezanne/Radeon Vega (`1002:1638`).
- NVIDIA driver: 620.85.02; `nvidia-smi` works.
- Vulkan instance version: 1.4.363.
- Vulkan devices reported by `vulkaninfo`: AMD RADV device at API 1.4.363 and NVIDIA proprietary device at API 1.4.357. NVIDIA therefore meets the pinned D7VK README's Vulkan 1.4 requirement; ensure tests/build runtime select the NVIDIA GPU when that is the intended target rather than relying on enumeration order.
- `glslangValidator`, `git`, `ninja`, and `wine` are present.
- Missing: `meson`, and the complete `i686-w64-mingw32-*` x86 toolchain (`gcc`, `g++`, `ar`, `strip`, `windres`, `objdump`).
- `vulkaninfo --summary` succeeded. No package installation or system changes have occurred.

### Important platform/build correction

The earlier example package command targeted Debian/Ubuntu and is not appropriate for Bessy. Use CachyOS/Arch package names and verify availability first. Likely packages to investigate/install are `meson`, `mingw-w64-gcc` (Arch's MinGW-w64 toolchain package, which supplies the i686-prefixed binaries), plus any required headers/build utilities discovered from D7VK's pinned Meson setup. Do not blindly assume package names; check `pacman -Si` / `pacman -Ss` first.

### Next local step

Give the user Fish-compatible, read-only package/repo checks first, e.g. `pacman -Si meson mingw-w64-gcc` or `pacman -Ss mingw-w64`, plus `pacman -Q` checks. Then install only the required packages after confirming the exact Arch/CachyOS package mapping. Since Wine and glslangValidator already exist, do not ask the user to install them again.

### GPU selection note

The machine is hybrid graphics. The Vulkan loader enumerates AMD as GPU0 and NVIDIA as GPU1. For validation, use a deliberate NVIDIA selection (e.g. verify `__NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only vulkaninfo --summary` works on this setup) before running D7VK under Wine. Do not globally change PRIME configuration or system GPU defaults for this experiment.

No D7VK build, DLL output, synthetic harness, or Recoil launch has been performed yet. This diagnostic collection is environment discovery only.


## 2026-12-20 — Bessy package and NVIDIA offload checks completed

Further Fish-terminal diagnostics supplied by the user:

- CachyOS repositories resolve `meson` to `extra/meson 1.12.1-2`.
- `mingw-w64-gcc` resolves to CachyOS `cachyos-extra-v3` version `16.2.0-2.1` (also an `extra` x86_64 build `16.2.0-2`). The CachyOS v3 package reports 279.81 MiB download and about 1.19 GiB installed size; warn the user before installing because this is a substantial toolchain footprint. Dependencies include mingw-w64-binutils, CRT, headers and winpthreads.
- Already installed packages include `glslang 1:1.4.363.0-1.1`, `ninja 1.13.2-3.1`, Vulkan loader/tools, `vulkan-radeon`, `wine 11.23-1.1`, `wine-cachyos-opt`, and winetricks.
- NVIDIA PRIME Vulkan selection was verified with `env __NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only vulkaninfo --summary`. It enumerates NVIDIA RTX 3050 Laptop GPU first as GPU0 (API 1.4.357) and AMD RADV integrated GPU second. This confirms NVIDIA offload works without global configuration changes.
- The only confirmed missing packages are Meson and MinGW-w64 GCC toolchain. `glslangValidator`, Wine, Ninja and Git are present.

### Next action

Explain that installing `meson` is small, while `mingw-w64-gcc` is a large package (~280 MiB download, ~1.2 GiB installed). Ask the user to install both only if they accept that disk footprint, or offer to inspect disk space first. Do not re-request diagnostics already provided. After installation, verify all exact i686-prefixed commands required by `tools/build-d7vk-x86.sh`, then invoke the helper from Fish as `bash tools/build-d7vk-x86.sh`. No packages have been installed yet; no D7VK build has been run.
