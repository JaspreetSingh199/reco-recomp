# Recoil Mod Authoring Pipeline

Status: format and workflow specification; installer/runtime overlay are not implemented.

## Design target

Use **zStudio as the content authoring tool**, and reco-recomp as the packaging, compatibility, profile and runtime layer. Do not rebuild zStudio's editor. Keep the authored project editable and make the mod package a reproducible export from it.

Pipeline:

```text
Retail source project + zStudio
        |
        | edit PNG / model / animation / map / audio / script sources
        v
zStudio export (target-specific compiled ZBD and map files)
        |
        | select outputs + hashes + compatibility declaration
        v
Recoil Mod Package (manifest + files/)
        |
        | validate, resolve conflicts, stage into disposable profile
        v
Modded game profile (original retail directory remains untouched)
        |
        v
reco-recomp runtime (future opt-in overlay)
```

## Manifest v1

The normative JSON Schema is `docs/schema/recoil-mod-v1.schema.json`.

A package contains:
- `mod.json`: identity, SemVer version, target game releases, category, dependencies/conflicts, and payload hashes.
- `files/<relative-game-path>`: only changed compiled game files. Do not include retail originals or generated files that the author does not own.

The schema is intentionally data-only. There is no command, script hook, DLL, executable, post-install action, or arbitrary path field.

### Path validation is stricter than JSON Schema

The schema catches common mistakes, but the installer MUST additionally:
- normalize both slash styles before validation;
- reject absolute paths, drive/UNC/device prefixes, empty segments, `.`, `..`, trailing dots/spaces and reserved Windows device names;
- reject symlinks and any canonical path escaping the package root;
- compare paths using Windows case-insensitive semantics and reject case-fold collisions;
- reject duplicate destinations inside one manifest;
- impose file-count, per-file and total-size limits before copying or hashing;
- open files without following symlinks where the platform supports it;
- verify SHA-256 immediately before staging, not only during initial package scan.

## zStudio export contract

zStudio is the authoring source of truth. Package compiled outputs, not editor caches or temporary files. A future exporter integration should:
1. identify the source project and the selected game target;
2. invoke or guide the user through the matching zStudio export profile;
3. collect only declared game outputs from the export directory;
4. require explicit target confirmation before accepting a ZBD build;
5. calculate SHA-256 for every payload;
6. emit `mod.json` and a build report listing included and omitted outputs.

**Retail compatibility must be proven per zStudio version and export target.** zStudio's newer export targets may target reRECOIL rather than the original 1999 retail binary. Do not label an output `retail-1999` merely because the source project originated from retail assets. Record the exact tool version and export target in the build report (a future manifest extension may make this mandatory).

## Texture variants: separate source from runtime representation

Texture support should not be limited to replacing a single retail `rtextureN.zbd`.

The authoring model should allow one logical texture asset to have multiple build variants:
- retail-compatible packed texture variants for the actual renderer/texture-memory tier;
- high-resolution RGBA8 variants for the recomp renderer;
- optional mipmapped GPU-ready formats when the renderer supports them.

The runtime must select variants using an explicit capability profile (renderer backend, maximum dimensions, supported formats, alpha support, memory budget), not by guessing from filenames.

Important distinction:
- **Retail-compatible variant**: compiled to the exact legacy pack format and filename the retail executable opens. Validate by observing the actual file opened and rendering it in the retail path.
- **Recomp-only variant**: modern format/extra resolution supported by the new renderer. This must never be installed over a legacy ZBD and should be tagged as recomp-only in a future manifest extension.

For the first package version, the manifest records whole-file payloads and target game releases. Texture tier metadata belongs in a later optional typed asset section after the runtime exposes a stable capability contract. Avoid prematurely freezing GPU format names in v1.

## Profiles and install behavior

The first installer should create a separate modded game profile:
- original game directory is read-only input;
- destination must be a distinct, user-selected directory;
- apply packages in explicit deterministic order;
- detect two mods writing the same normalized destination and require a chosen winner;
- write an install ledger containing package ID/version, source package hash, destination, original-file hash (if replacing a copied base file), and installed-file hash;
- uninstall only files tracked by that ledger and verify the current hash still matches the installed hash before removing/reverting;
- never overwrite a user's post-install edits silently.

The first proof should replace one known active texture pack in a disposable profile and log that exact path selection. A changed image must be visible in-game before calling the mod pipeline proven.

## Runtime overlay boundary

Do not add overlay lookup to the runtime until the guest file-open path is fully traced. File-level override and ZBD member-level override are different features:
- file-level overlay selects a complete replacement file before the guest opens it;
- member-level overlay changes one named resource inside an archive and requires an archive parser/lookup hook or a rebuilt archive.

The runtime overlay must be opt-in, read-only, deterministic, and path-contained. Runtime writes remain in the existing sandbox.

## Version 1 exclusions

- arbitrary DLL/native plugins;
- executable patches or post-install scripts;
- live hot reload;
- member-level ZBD injection;
- automatic conversion between retail and reRECOIL formats;
- implicit resolution/texture-tier guessing.

These exclusions keep the first mod system auditable and safe.
