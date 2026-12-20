# Recoil Runtime — Rust PE32 import audit

From-scratch Rust tooling for the Recoil recomp project. The retail executable is read-only evidence; this project does not patch it, run it, or touch a Wine prefix.

## Build

```fish
cargo build --release
```

## Import audit + JSON manifest

Run from `~/Desktop/HW/reco-recomp/runtime`:

```fish
cargo run --release -- analyze /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --manifest recoil-dependencies.json
```

The manifest groups modules into subsystems, preserves every import by name or ordinal, and reports summary counts and initial loader requirements.

## Resolve MFC42 ordinals

Ordinal names are never guessed. Supply the **matching 32-bit MFC42.DLL** from the same runtime/distribution as the game:

```fish
cargo run --release -- analyze /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --manifest recoil-dependencies.json --exports MFC42.DLL=/absolute/path/to/MFC42.DLL
```

The resolver parses the DLL PE export directory (ordinal base, function table, name table and forwarders). If an ordinal is not exported, it remains unresolved in the manifest. Do not use an arbitrary modern MFC42 build as a substitute for the target's matching DLL.

Find candidate DLLs on the user's machine without modifying them:

```fish
find ~/Desktop/HW/Recoil_Game ~/.local/share/wineprefixes -iname 'mfc42.dll' -o -iname 'mfc42u.dll' 2>/dev/null
```

If Recoil's installed directory contains MFC42.DLL, prefer that exact file. Otherwise inspect the original installation media's redistributables and installed Wine prefix. Record the SHA-256 and file version before trusting an export mapping.

## Current executable evidence

The tested Recoil.exe is PE32/i386, image base `0x00400000`, entry RVA `0x000C6140`, SizeOfImage `0x003C9000`, four sections, 18 imported DLLs and 436 static imported symbols. Its PE base-relocation directory is absent. The first successful local run of the original inspector was reported by the user on 2026-12-20.

## Interpretation

- **Static loader requirement:** Windows-style PE loading resolves every static import descriptor/symbol before entrypoint execution. A symbol can be provided by a compatible host module or a shim; it does not necessarily need a fresh implementation.
- **Runtime implementation minimum:** the import table alone cannot identify which APIs are called before the first window/game boot. Use disassembly and runtime tracing to determine the actual call graph. `LoadLibraryA` and `GetProcAddress` mean dynamic imports must also be investigated.
- **Ordinal safety:** ordinal imports remain numeric until resolved against the export table of the exact compatible DLL. No names are inferred from ordinal numbers.
- **No-relocations:** current policy is fixed preferred base only; this is not proof that execution is otherwise ready.

## First execution plan

1. Resolve all eager static imports, including MFC42's 193 ordinal imports.
2. Build the guest image at `0x00400000`; model headers, section mapping, zero-fill and IAT.
3. Establish CRT startup, x86 calling conventions, SEH and thread semantics.
4. Trace the entrypoint and implement only the actually reached Win32/CRT APIs.
5. Add the minimal DirectDraw/Direct3D, input, audio and video interfaces as their call paths are reached.
6. Build our D3D11 renderer; DXVK is the D3D11-to-Vulkan translation layer, not a DirectDraw implementation.

## Boundaries

Do not import upstream recomp code as the foundation. Do not modify the retail executable, original ISO, existing Wine prefixes, or the separate `reco-1999` research checkout. Preserve all user changes.


## Compatibility runtime foundation

The runtime now contains `src/compat.rs`, an exact import-provider registry. It
models three explicit provider classes:

- `InternalShim`: functionality implemented by our Rust runtime.
- `NativePe32`: a separately validated guest PE32 DLL, identified by path and SHA-256.
- `HostModule`: an explicitly approved host facility.

Import identity is exact: DLL names are normalized case-insensitively, while
named imports and numeric ordinals remain distinct. The registry never guesses
ordinal names and never falls back to a different DLL. This is the first
compatibility-policy layer, not yet a PE loader or executable shim dispatcher.

The intended architecture is a from-scratch Rust recomp runtime, with internal
compatibility implementations where practical and isolated PE32 DLLs only
where a real guest ABI boundary is useful. DXVK remains a possible D3D11-to-
Vulkan backend; our own DirectDraw/legacy Direct3D compatibility is still
required above it.

### Next implementation slice

1. Convert parsed PE imports into registry keys and produce an explicit
   unresolved-import report.
2. Add guest image layout/mapping at the preferred image base.
3. Implement the import address table and guest-call boundary.
4. Only then add first-execution shims based on observed call paths.
5. Introduce the mod/plugin ABI after execution and lifecycle boundaries exist.
