# DeepSeek Agent Task — get retail Recoil to menu

Branch: `runtime/v0-bootstrap` only. Never touch `main`.
Repository: `JaspreetSingh199/reco-recomp`
Goal: diagnose, implement, test, and drive the retail Recoil.exe boot path as far as the real menu. Do not stop at a source-only design.

## Current live failure

User ran:

```fish
set -l game "$HOME/Desktop/HW/Recoil_Game"
set -l dll "$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64"
runtime/target/release/recoil-runtime boot-probe "$game/Recoil.exe" \
  --max-steps 2000000 \
  --guest-path 'C:\Recoil\Recoil.exe' \
  --module MFC42.DLL="$dll/mfc42.dll" \
  --module MSVCP50.DLL="$dll/MSVCP50.DLL" \
  --module MSVCRT.DLL="$dll/msvcrt.dll"
```

Observed output:
- `UNRESOLVED_GETPROC_FORWARDER msvcrt.dll!__threadhandle: forwarder msvcrt.dll!__threadhandle targets unloaded module kernel32.dll`
- same for `__threadid`, `_getdrives`, and ordinals `#189`, `#190`, `#398`
- fatal: `module base 0x10000000 overlaps module at 0x10000000`

Retail folder has `Recoil.exe`, `messages.dll`, assets. Wine prefix has 32-bit DLLs in `drive_c/windows/syswow64`:
- MFC42.DLL: ImageBase 0x5f400000, SizeOfImage 0x000ed000, reloc RVA 0x000de000, size 0x0000ebe8
- MSVCP50.DLL: ImageBase 0x780c0000, SizeOfImage 0x0008d000, reloc RVA 0x00088000, size 0x000041d4
- MSVCRT.DLL: ImageBase 0x10000000, SizeOfImage 0x002dc000, reloc RVA 0x000b5000, size 0x00005040
All three report a base relocation directory.

## Recent commits already on branch

- `a2935421a613b4f4c949c3f4f658f26c52444fb0`: `MappedImage::relocate_to()` supports PE32 ABSOLUTE and HIGHLOW relocation entries with bounds checks.
- `0ccb6d4327b34eba4d256d279a6ed53d6f97ed03`: native DLL loader preserves preferred base when free, otherwise allocates a deterministic range beginning at 0x60000000 and applies relocations.
- `806ec9400394ba104305640e4c3fead7cbe3fda4`: handoff note.
- Earlier menu work has focused test passing and release build passing before these latest relocation commits. Latest relocation changes are not yet compiled or tested.

## Immediate tasks

1. Fetch latest branch and inspect `runtime/src/image.rs`, `runtime/src/cpu.rs`, `runtime/src/pe.rs`. Validate the relocation directory representation, RVA-to-file/image mapping, PE32 overflow behavior, entrypoint recomputation, and that every absolute VA inside the image is rebased. Add synthetic PE fixture tests for ABSOLUTE, HIGHLOW, malformed blocks, unsupported types, and out-of-range targets.
2. Inspect the current collision exactly. The fatal message says module base 0x10000000 overlaps module at 0x10000000. Identify which module is already mapped and which is being mapped. Check whether the collision is between MSVCRT and messages.dll, or duplicate module identities/paths, rather than assuming.
3. Check that the relocation directory is actually available in the parsed PE directory array and that relocation is applied before import resolution and export registration. Ensure module export addresses are calculated from the rebased base, not stale preferred-base values.
4. Fix forwarded exports. Current log says MSVCRT forwarders target KERNEL32, which is not loaded. Design a controlled system-module strategy: either load the matching 32-bit KERNEL32 image and its dependencies, or resolve forwarders through an explicit, audited host-provider mapping. Do not silently bind arbitrary exports. Support name and ordinal forwarders, case-insensitive module names, recursion depth/cycle detection, and preserve exact provider ABI.
5. Native DLL imports currently appear to be resolved only against already-loaded native modules; inspect unresolved import handling. Establish a clear split between native-module imports, approved synthetic providers, and unsupported imports. Never leave an unbound IAT entry looking successful.
6. Re-run focused tests, `cargo fmt --check`, `cargo test`, and `cargo build --release` locally if possible. Do not invoke hosted CI; CI is intentionally disabled until Jan 1, 2027.
7. Ask for or use the user's local retail probe only when necessary. Exact game path: `$HOME/Desktop/HW/Recoil_Game`; exact 32-bit DLL directory: `$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64`. Do not change the game installation or Wine prefix.
8. Continue past DLL attach into CRT, MFC, WinMain, window creation, message loop, DirectDraw, and menu. Capture framebuffer and verify visible retail pixels. A unit test or successful DLL mapping is not a game boot.

## Safety and workflow

- Work only on `runtime/v0-bootstrap`; preserve user changes. No reset/rebase/force-push.
- Every commit message ends with `[skip ci]`.
- Update `NEXT_CHAT_PROMPT.md` with exact evidence and commits.
- Do not claim compilation/tests/runtime boot without actual execution evidence.
- User is okay with borrowing/copying code from other projects when useful, but preserve attribution and check license compatibility. Prefer narrow, tested adaptations over wholesale code dumps.
- Keep the implementation focused on getting the retail game to the real menu, not broad refactors.
- Report concrete blockers and next actions. Do not inflate progress percentages.
