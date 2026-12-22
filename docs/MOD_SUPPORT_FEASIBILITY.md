# Recoil Mod Support Feasibility Research

Status: research and architecture proposal only. No runtime code, retail files, or game assets were changed.

Research date: 2026-12-20

## Executive finding

**Mod support is feasible, but it should start as a file/content override system, not a plugin API.**

The strongest evidence is that the original game already consumes separable content packages and map files, and the community has demonstrated texture replacement/repacking and widescreen/HUD patches. More importantly, the 2026 zStudio project reconstructs the shipped ZBD data into editable source files and rebuilds game packages. That provides a credible authoring pipeline for maps, models, textures, animations, sounds, scripts and interface assets.

There is no evidence in the inspected material of a general-purpose native plugin API in the 1999 retail executable. Do not promise arbitrary DLL mods, script injection or live gameplay hooks as the first modding feature.

## 1. Existing modding surface (evidence)

### A. Whole-file package replacement

The retail installation is organized around mission folders and named packages, including:

- `mN/gamez.zbd`: compiled world/model/material data.
- `mN/anim.zbd`: compiled mission animation definitions and sequences.
- `mN/rtexture<N>.zbd`, `texture<N>.zbd`, `rtexture*.zbd`: renderer-specific texture packs.
- `image.zbd`: interface images.
- `interp.zbd`: tokenized game scripts.
- `zrdr.zbd`: resource archive.
- `sounds*.zbd`: sound banks.
- `maps/mN.zmap`: HUD/map overlay data.

These filenames and roles are documented by community reverse-engineering and the zStudio source-project documentation. The game selects some texture packs based on renderer and texture-memory budget, so replacing only one arbitrary pack can leave the active pack unchanged.

Sources:
- https://archive.vg-resource.com/thread-40580.html
- https://github.com/Vorta/zStudio/blob/main/docs/source-project.md
- https://github.com/Vorta/zStudio/blob/main/docs/rgba-packs.md
- https://www.pcgamingwiki.com/wiki/Recoil

### B. Texture replacement has already been demonstrated

The RecoilDev community's texture-editing guide reports that modified textures can be loaded after editing and repacking. Its workflow uses PNG source images, a per-pack manifest, and `rezbd.exe` to rebuild texture archives. It also reports that, in its tested DirectX setup, the game used `rtexture4.zbd` regardless of the other tested settings. That is a community test result, not a universal rule for every renderer, driver or texture-memory configuration.

Source:
- https://github-wiki-see.page/m/Recoil1999/RecoilDev/wiki/03_Editing-Textures

The independent zStudio documentation gives a more extensive current source pipeline: reconstruct retail ZBD files into `data/` plus `gamegen/`, edit PNG/glTF/WAV/script sources, then export compiled archives. Its README says it supports reconstructing, editing and exporting the 1998/1999 RECOIL releases and the September 1998 demo.

Important compatibility caveat: the current zStudio 0.13.6 v1 export target is reRECOIL v1 (1.0.9.0), not the original retail game's exact target. Its changelog explicitly directs original retail users to zStudio 0.13.3. Therefore, treat zStudio as strong evidence and an authoring reference, but do not assume a latest-version export is retail-compatible without testing the output in the original game.

Sources:
- https://github.com/Vorta/zStudio
- https://github.com/Vorta/zStudio/blob/main/docs/source-project.md
- https://github.com/Vorta/zStudio/blob/main/CHANGELOG.md
- https://github.com/Vorta/zStudio/blob/main/docs/zbd-v200.md

### C. Map editing is a viable content-mod category

zStudio documents the mission map source workflow, including editing world hierarchy, placing models, editing pickups and AI vehicles/networks, editing zones and animations, and exporting rebuilt ZBD files. It also documents editing `.zmap` files under the game's maps directory (for example `maps/m1.zmap`).

This means a "new map / changed mission" mod is a realistic content category, but it is not a tiny loose-file texture mod: it can require coordinated changes to the world, animation definitions, resource archives, scripts and texture packs.

Source:
- https://github.com/Vorta/zStudio/blob/main/docs/map-editor.md
- https://github.com/Vorta/zStudio/blob/main/docs/source-project.md

### D. Existing executable patches are a separate category

DustTheory's recoil-patch demonstrates widescreen resolutions, HUD background changes and a no-CD patch. Its README says it targets the DirectX renderer and installs built files beside the game executable. This is evidence that binary/runtime patching is possible, but it is not a general content-mod loader and should not be used as the foundation for a safe mod format.

Source:
- https://github.com/DustTheory/recoil-patch

## 2. What this means for reco-recomp

The runtime already has a read-only retail asset lookup path and routes generated writes/logs into a separate runtime directory. That separation is a useful starting point for a mod overlay, but it is not yet a complete virtual filesystem or ZBD member-level override system.

There are two distinct interception levels:

1. **File-level override:** when the guest asks the OS/runtime to open `zbd/m1/gamez.zbd`, resolve a modded replacement file first, then fall back to the retail file. This can replace a complete package without understanding its internal member format.
2. **Archive-member override:** when the game asks its own ZBD reader for a member inside an archive, override that member independently. This requires a hook at the game's archive/member lookup layer or a correctly rebuilt complete archive. A filesystem overlay alone cannot do this.

The current compatibility runtime's CreateFileA/ReadFile layer is a plausible future place for file-level overrides. It must not be confused with member-level VFS support. Before implementation, trace the archive-open/read path and confirm whether the game opens the ZBD as a file and parses it itself, and whether any package is memory-mapped or read through another API.

## 3. Recommended first mod format

Start with a deliberately boring, declarative package format. Example layout:

```text
MyTextureMod/
  mod.json
  files/
    m1/
      rtexture4.zbd
```

Example manifest:

```json
{
  "format": "recoil-mod",
  "format_version": 1,
  "id": "author.texture-pack",
  "name": "Example Texture Pack",
  "version": "1.0.0",
  "game_targets": ["retail-1999"],
  "description": "Replaces selected Mission 1 textures.",
  "files": [
    {
      "path": "m1/rtexture4.zbd",
      "sha256": "..."
    }
  ]
}
```

The manifest should eventually include:
- Stable mod ID, version, author and description.
- Explicit game target: retail 1999, 1998 release/demo, reRECOIL v1 or reRECOIL v2. Do not silently treat these as interchangeable.
- Relative destination paths only; reject absolute paths, drive prefixes, parent traversal, symlinks escaping the package root and case-colliding paths.
- SHA-256 for every payload file.
- Declared conflicts/replacements and optional load priority.
- Optional dependencies with minimum/maximum versions.
- A clear content category (textures, UI, map, mission, audio, scripts, executable patch).
- No executable code in v1. A data-only mod should not be able to run arbitrary commands.

Avoid embedding retail assets in mod packages. Mods should contain only their authors' changes and require the user to own and provide the game files.

## 4. Loader / installer architecture

### Phase 0 — offline mod builder (best first milestone)

No runtime changes. A small tool validates a mod manifest, checks paths/hashes/target compatibility, and stages a modded game directory from a user-supplied clean retail copy.

- Never write into the user's original retail directory.
- Copy or hard-link only after checking that the destination is a separate modded instance.
- Preserve a manifest of every installed file and its original hash.
- Refuse ambiguous overlaps unless the user explicitly chooses a winner.
- Support clean uninstall by restoring the original file or removing only files created by the mod manager.
- Generate a report of which package files were replaced and which remained untouched.

This is the safest first deliverable because it works with the already-demonstrated whole-ZBD replacement model and does not depend on a runtime hook.

### Phase 1 — runtime file overlay

After the guest file-open path is stable, add an opt-in read-only overlay:

1. Resolve the requested guest path against a normalized virtual game root.
2. Check enabled mods in deterministic priority order.
3. If no mod contains that exact relative path, resolve against the retail root.
4. Keep all writes in the existing runtime write sandbox; never let a mod redirect writes into retail assets.
5. Log the chosen provider (mod ID or retail) for every overridden path.
6. Reject traversal, device paths, UNC paths and symlink escapes; do not trust paths from a mod manifest.

The overlay should default to disabled and should be reproducible from a saved mod order.

### Phase 2 — archive-member overrides (only if justified)

Only pursue member-level overrides if a real mod use case needs them and tracing identifies a stable archive lookup boundary. Prefer building a complete valid ZBD archive offline when the format is understood. If runtime interception is needed, implement it as a separate archive VFS layer with tests for duplicate names, case handling, archive versions, missing members and fallback behavior.

### Phase 3 — script/gameplay extensions

Treat script overrides as a later, higher-risk category. `interp.zbd` is compiled/tokenized script content. A mod builder should use known source/build tooling and validate the output; do not invent a text-script format or patch bytecode blindly. Native code injection/DLL plugins should remain out of scope unless a concrete use case, ABI contract and security model are established.

## 5. Compatibility matrix to maintain

| Mod type | Evidence today | Recommended first support |
|---|---|---|
| Whole texture pack replacement | Community texture editing/repacking; ZBD pack pipeline documented | Yes, through offline staging |
| Interface images / HUD assets | zStudio source pipeline rebuilds image archives | Yes, after retail-target output is verified |
| Map/world/model edits | zStudio source project + map editor | Yes, as complete rebuilt mission package sets |
| Animations | zStudio source definitions and compiled animation export | Yes, bundled with the affected mission files |
| Sounds | Source WAV and sound-bank build pipeline | Later, once retail bank target is verified |
| Scripts/interpreter | Source .gs/.gw reconstruction and interp.zbd build pipeline | Later; strict target validation |
| Native DLL/code plugins | No general retail plugin API established by inspected sources | No for v1 |
| Runtime binary patches | Existing widescreen/HUD/no-CD patch project | Separate patch channel; not a content-mod API |

## 6. Critical risks and validation gates

- **Wrong pack selected:** renderer and texture-memory configuration decide which named pack is loaded. A mod that replaces an inactive pack appears to do nothing. Detect/declare the intended pack and test on the target renderer.
- **Version mismatch:** original retail, reRECOIL v1 and reRECOIL v2 are not interchangeable. World/animation version 200 is explicitly not readable by original Recoil or reRECOIL v1.
- **Incomplete package set:** changing a world may require matching animations, resources, textures and scripts. Install/export the coherent set, not a random subset.
- **Duplicate names:** some game lookups resolve by name and may select one duplicate over another. Preserve archive ordering/lookup behavior and report duplicates.
- **Case and path semantics:** Windows paths are case-insensitive in ordinary use; archive member lookup may have its own rules. Do not impose case-sensitive Linux semantics on guest lookups.
- **Unsafe packages:** a mod archive is untrusted input. Enforce size caps, hashes, path normalization and bounded decompression; never execute manifest content.
- **Retail preservation:** all experiments should target a disposable game copy. Keep the original install and source project untouched.

## 7. Recommended decision

**Yes, plan for mod support. Start with whole-file package mods and an offline staging tool.**

Do not begin by implementing DLL injection, a generic plugin host, or a speculative member-level VFS. The modding surface already exists in the game's data layout; the missing product layer is safe packaging, target compatibility, conflict management and repeatable installation.

The first end-to-end proof should be a texture-pack mod that:
1. contains one user-created replacement texture pack only;
2. validates against the retail target;
3. stages into a separate game copy;
4. logs which pack the game actually opens;
5. shows the changed texture in-game;
6. can be uninstalled without changing the original retail files.

Once that works, map/mission packages can reuse the same manifest and staging machinery while declaring their larger set of required companion files.


## Current implementation artifacts

See [`MOD_AUTHORING_PIPELINE.md`](MOD_AUTHORING_PIPELINE.md) for the zStudio-driven authoring/export contract and [`schema/recoil-mod-v1.schema.json`](schema/recoil-mod-v1.schema.json) for the first declarative manifest schema. These define the offline package boundary; they do not yet implement a validator, installer, or runtime overlay.


## Initial milestone scope update — 2026-12-22

The first implementation target is now intentionally limited to **replacing existing retail textures with upscaled versions**. See [`MOD_AUTHORING_PIPELINE.md`](MOD_AUTHORING_PIPELINE.md) for the focused workflow and acceptance test. Maps, models, animation, audio, scripts, native plugins, executable patches, and a general-purpose mod manager are deferred. Prioritize a complete rebuilt texture pack in a disposable profile, prove the runtime opens the active pack, and visibly verify the upscaled texture in-game.
