# Recoil Recomp — Next Chat Handoff

Updated: 2026-12-20

## Project and direction
We are building our own Recoil recomp from scratch in Rust, using reverse-engineering evidence in the separate `reco-1999` research repository. Do not import upstream recomp as the implementation foundation. Target repository: https://github.com/JaspreetSingh199/reco-recomp. Active branch: `runtime/v0-bootstrap`. Do not modify `main`.

## Local paths and commands
Runtime directory: `~/Desktop/HW/reco-recomp/runtime`
Retail executable: `/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

```fish
cargo build --release
cargo run --release -- analyze /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --manifest recoil-dependencies.json
python -m json.tool recoil-dependencies.json
```

Optional exact MFC42 export resolution:
```fish
cargo run --release -- analyze /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --manifest recoil-dependencies.json --exports MFC42.DLL=/absolute/path/to/MFC42.DLL
```

## Verified executable facts
User successfully built and ran the original PE inspector on 2026-12-20:
- file size 1,254,912 bytes; PE32/i386
- image base `0x00400000`; entry RVA `0x000C6140` (VA `0x004C6140`)
- SizeOfImage `0x003C9000`; SizeOfHeaders `0x400`
- sections `.text`, `.rdata`, `.data`, `.rsrc`
- 18 static import DLLs and 436 symbols
- no base-relocation directory advertised
- MFC42.DLL contributes 193 ordinal imports; MSVCRT 88; KERNEL32 48; USER32 49; GDI32 18.

The original inspection command passed on the user's CachyOS machine. The new import-audit implementation has been committed remotely but has NOT yet been compiled or run locally.

## New implementation
- `runtime/Cargo.toml`: dependency-free Rust crate.
- `runtime/src/main.rs`: PE32 parsing; import symbols represented as Name or Ordinal; subsystem grouping; optional PE export-directory resolver for ordinal imports; JSON dependency manifest generation; boot dependency notes.
- `runtime/README.md`: usage and semantics.
- `NEXT_CHAT_PROMPT.md`: this handoff.
- Output `runtime/recoil-dependencies.json` is generated locally and should not be committed unless asked.

## Import groups implemented
- framework: MFC42
- runtime: MSVCRT, MSVCP50
- win32-core: KERNEL32
- win32-ui: USER32
- win32-gdi: GDI32
- win32-registry: ADVAPI32
- win32-shell: SHELL32
- win32-dialogs: COMDLG32
- com: OLE32
- network: WS2_32, DPLAYX
- graphics: DDRAW
- input: DINPUT
- audio: DSOUND, WINMM
- video: AVIFIL32, MSVFW32

## Ordinal policy and MFC42
Ordinal imports are kept as numeric ordinals. Never infer names from ordinal numbers. The new CLI accepts `--exports DLL=PATH`; it reads the supplied PE export directory, ordinal base, function table, name table and forwarders. Resolution only applies to the supplied DLL matching the import module name. If the matching DLL is not available or the ordinal is not exported, the ordinal stays unresolved.

No matching MFC42.DLL export table has been verified in the assistant workspace. Do not claim the 193 ordinals are resolved yet. Locate the exact 32-bit MFC42.DLL from the installed Recoil distribution or its intended redistributable; record SHA-256 and file version. Do not substitute an arbitrary newer DLL.

## Loader and first-execution interpretation
Every static import symbol must resolve before the PE entrypoint executes, even if some APIs are only used by later features. Resolution can come from a compatible host module or our shim; not every symbol necessarily needs a new implementation. The static table does not identify the actual first-boot call graph. Runtime tracing/disassembly is needed to identify which APIs are called during startup. `LoadLibraryA` and `GetProcAddress` indicate dynamic dependencies beyond the static manifest.

No relocation directory is advertised; retain fixed-base policy at `0x00400000` until independently verified. PE inspection is not execution.

Priority:
1. Resolve all eager static imports, including MFC42's 193 ordinals.
2. Map PE headers, sections, zero-fill and IAT in guest memory at preferred base.
3. Establish CRT startup, x86 calling conventions, SEH and thread semantics.
4. Trace entrypoint; implement only APIs actually reached during startup.
5. Reach window/message loop and graphics initialization; add DirectDraw, input, audio and video interfaces as call paths require.
6. Implement our D3D11 renderer; DXVK only translates D3D11 to Vulkan and does not implement DirectDraw.

## Verification state / limitations
- Verified by user: initial `cargo build --release` and old `inspect-pe` run succeeded.
- Not verified: new audit command, JSON parse, ordinal export resolution, and newly added unit tests (user must run `cargo test`).
- Assistant environment has no Cargo compiler, so no local Rust build can be truthfully claimed.
- Original media files were inspected; the REDIST tar listing did not expose MFC42.DLL. The InstallShield CAB has not been extracted in this environment.
- The branch source was written through GitHub; local working tree is not available to the assistant.

## Next actions
1. User runs the new build/audit and `python -m json.tool`; fix any compile/runtime/JSON errors.
2. Locate matching MFC42.DLL and run with `--exports MFC42.DLL=...`; verify unresolved ordinal count.
3. Add tests for named imports, ordinals, missing export DLL, missing ordinal, forwarded export, malformed RVAs and JSON escaping.
4. Compare import inventory against the separate `reco-1999` research notes.
5. Implement the validated guest image model only after audit output is verified.

## Safety and repository rules
Do not modify `main`, the retail Recoil executable, original ISO, Wine prefixes, or the separate research checkout. Do not reset, stash, force-push, or overwrite user work. Preserve exact ordinal values and binary provenance. Update this handoff after meaningful changes.
