# Recoil Recomp — Next Chat Handoff

Updated: 2026-12-20
Target repository: https://github.com/JaspreetSingh199/reco-recomp
Active branch: `experiment/rust-d7vk-modular`
Base branch: `main`

## Current verified GitHub state

The target repository was previously empty. The GitHub Contents API now successfully created the first commit, so the repository is bootstrapped and writes work.

- `main` bootstrap commit: `11b5340af0999ad6262369adc43416f1783777d8`
- Working branch: `experiment/rust-d7vk-modular`
- Do not force-push or rewrite `main`.
- All current implementation work below is committed to the working branch.

## User's objective

Rebuild the original recomp project step by step, using the user's `reco-1999` research as evidence. Explore a modular game architecture for future mod support. Replace the graphics layer with D7VK as the first candidate provider, while keeping DXVK as a possible separate provider. New modular control-plane code should be Rust. Replacing the original executable/direct launch is low priority.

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
