# Retail CD/media lookup investigation

Status: static call path identified; runtime behaviour and user-facing dialog text still need confirmation.

## Uploaded package inventory

The uploaded retail package contains several distinct executable layers:

| File | Size | SHA-256 | Role / evidence |
|---|---:|---|---|
| `/mnt/data/Recoil.exe` | ~1.2 MiB | `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0` | Main PE32 game executable used by the runtime research; image base `0x00400000`, entry point VA `0x004c6140` (RVA `0x000c6140`). |
| `Westwood/RECOIL/Recoil.exe` in `Westwood.tar.gz` | ~72 KiB | `46dc73ecde67e2592919fabc52445cf7add834674afcedbe85f2b1905f5ca1de` | Separate small launcher/updater executable, not the 1.2 MiB game binary. |
| `Westwood/RECOIL/Recoil3Dfx.exe` in `Westwood.tar.gz` | ~72 KiB | same as launcher above | Byte-identical to the small `Recoil.exe` in that archive. |

Do not confuse the two files named `Recoil.exe`. The launcher has its own PE image (entry RVA `0x5c1e`, image size `0x14000`) and imports `GetDriveTypeA`; the main game has a different PE image and the media-discovery path below.

The installer metadata identifies a compiled InstallShield script and a proprietary InstallShield cabinet (not a Microsoft Cabinet):
- `SETUP.INI`: `AppName=Recoil`, `FreeDiskSpace=481`.
- `SETUP.EXE` is a 59 KiB 16-bit NE Windows 3.10 GUI executable. Its embedded strings identify InstallShield Software Corporation (1996–1997), `Version 1.03`, and `InstallShieldSetup30`; it references `SETUP.INS`, `setup.ini`, `INSTALL.EXE`, and `_SETUP.DLL`. This is the 16-bit InstallShield setup launcher, distinct from the compiled `setup.ins` script and the `ISc(` data cabinets.
- `setup.tar.gz` contains `setup.ins`; its first eight bytes are `b8 c9 0c 00 50 00 01 00`, matching the documented 1997-format InstallShield INS signature/version family (the script is compiled, not plain text). The cabinet files begin with `ISc(`, the InstallShield Cabinet signature, not Microsoft's `MSCF` signature.
- Script strings expose selectable components for HW Texture Files, SW Texture Files, several sound formats, and AVI Files.
- `ReadMe.txt` says the AVI files can be copied to the hard drive during installation; it specifically recommends this for slow CD-ROM drives.
- `Video.tar.gz` contains `Video/intro_01.avi` (20,188,862 bytes) plus the other mission and logo videos.
- Static string inventory of the 235 MiB `data1.cab` InstallShield cabinet also contains `intro_01.avi`, the other mission/logo AVI names, a `video` directory marker, the ZBD world/animation/texture assets, and sound packs. This confirms the installer cabinet knows about these media/assets, but string scanning is not a substitute for extracting the cabinet or proving which components are selected by a Typical install.

## Main-game CD-ROM discovery path

The 1.2 MiB game executable imports both `GetLogicalDriveStringsA` and `GetDriveTypeA`. Their call sites are in a helper at `0x004a59e0`.

Observed control flow:
1. `0x004a59fe` calls `GetLogicalDriveStringsA(0x100, local_buffer)`.
2. The helper walks the returned drive-root strings and calls `GetDriveTypeA` at `0x004a5a2a`.
3. It distinguishes drive type 3 (fixed disk) and drive type 5 (CD-ROM), then uses the CRT `_stat` path to test a candidate file beneath each root.
4. The helper returns the matched path buffer or null if no qualifying drive contains the file.

A particularly clear caller is `0x0042e753`:
- It sets `ECX = 5` (the Win32 `DRIVE_CDROM` value).
- It passes the string at `0x004dcb74`, which resolves to `video\\intro_01.avi`.
- It calls `0x004a59e0` and branches on whether a path was found.
- On failure it enters a dialog/retry loop beginning at `0x0042e75c`; the loop calls the game's string/dialog helpers and retries the lookup when the dialog returns the retry result.

Other callers at `0x0046360b` and `0x004bfd96` also pass `ECX = 5` to the same helper. Their call-site structure adds important context:

- The routine beginning at `0x00463570` constructs a candidate path from two input strings, calls CRT `_stat` on that local path, and only if the file is absent calls `0x004a59e0` with `ECX = 5`. If a CD-ROM match is found, it copies the returned full path into the file object's path buffer. This is a local-file-first, CD-ROM-fallback path.
- The routine around `0x004bfd7d` likewise calls `_stat` on its current path first; only on `_stat == -1` does it call the CD-ROM search helper. A found path is copied into the object's path buffer before the next `_stat`/open attempt.

This makes the shared helper look like a general missing-file media fallback, not inherently a copy-protection check. The `0x0042e753` startup caller still explicitly asks for `video\\intro_01.avi` on a CD-ROM and displays a retry dialog if no match is found, but the README and installer component list document an AVI-to-hard-drive installation option. The leading hypothesis is now that the game cannot see the expected local video file (for example, because the AVI component was not installed, the working directory is wrong, or the local path lookup failed) and falls back to searching the disc. This is not yet proven until the local `_stat` result and actual runtime paths are captured.

## Additional binary-string evidence

The main game's `.data` string pool includes:
- `Error opening HSE... ABORTING RUN`
- `Error opening video... ABORTING RUN`
- `zbd\\zrdr.zbd`
- `..\\data\\common\\zrdr`
- `video\\intro_01.avi`
- `D:\\Proj\\Battlesport\\RecoilApp.cpp`
- `fmv.zrd`

The video error string is at file offset `0x000dad24` (VA `0x004da824`); the intro path is at file offset `0x000dad74` (VA `0x004da874`). These are exact strings/locations in the uploaded PE32. Their proximity in the string pool is supporting context, not proof that all are used by the same function. The executable also contains the separate HSE error string, so startup may have more than one required resource stage.

The extracted `Video.tar.gz` listing includes `Video/intro_01.avi`. This confirms the upload contains the media archive entry, not that the installed game has copied it to the runtime working directory.

## Launcher distinction

The small launcher imports `GetDriveTypeA` at IAT VA `0x0040e134`. Its call at `0x0040568c` builds a drive-root string and rejects only `DRIVE_UNKNOWN` / `DRIVE_NO_ROOT_DIR`; this is a generic drive-root validation helper, not evidence by itself of a Recoil CD check. The main game's explicit CD-ROM media scan is the more relevant path for the reported missing-disc behaviour.

## Next investigation

When local runtime access is available:
1. Trace `0x0042e753` and `0x004a59e0` with API return values and record the exact candidate path built for each drive.
2. Identify the dialog text/resource ID `0x0901` and confirm the retry/cancel semantics.
3. Trace the other two callers and determine which files they search for.
4. Establish whether the installed `Video/intro_01.avi` path is checked before or after the CD-ROM scan, and whether the current working directory / registry configuration affects it.
5. Implement only the required guest filesystem/drive semantics in the runtime, with tests. Do not patch the retail executable or fake a CD-ROM result.
6. Keep all experiments read-only against the uploaded retail binary and preserve the original Wine prefix and game assets.

No executable was run during this static investigation, and no retail file, Wine prefix, or user installation was modified.

## Dialog/localization call-path result — 2026-12-21

Static disassembly of the uploaded main PE now resolves the missing-media dialog's message lookup path.

At the failure branch in `0x0042e75c`:

- `0x0042e762` loads `ECX = 0x0901`.
- `0x0042e767` calls `0x004a5bf0`.
- `0x004a5bf0` calls `0x004a5b60`, which invokes the imported `FormatMessageA` at IAT VA `0x004cc0f4`, using `FORMAT_MESSAGE_FROM_HMODULE` (flags `0x900`) and the module handle stored at `0x0056b670`.
- The module handle is initialized by `0x004a5ad0`: it calls imported `LoadLibraryA` with the module-name pointer supplied in ECX, stores the handle at `0x0056b670`, then calls imported `GetProcAddress` for the export name at `0x004e2ff8`.
- The exact string at `0x004e2ff8` is `ZLocGetID`; the resolved function pointer is stored at `0x0056b568`.
- The caller at `0x0042e602` sets ECX to `0x004dcbc0`, the exact string `MESSAGES.DLL`, before calling the loader. Thus this is a relative module name resolved from the process's normal DLL search context; the actual loaded file path is not yet known.
- `0x004a5b20` invokes that function pointer. `0x004a5b40` first passes its input through `ZLocGetID`, then passes the returned message identifier to the FormatMessage wrapper.
- The DLL's actual message-table contents have not yet been recovered.

Interpretation:
- `0x0901` is a game message identifier passed through the localization export `ZLocGetID`; it is not established as an RT_DIALOG or RT_STRING resource ID in the main executable.
- The final text is formatted from the loaded module's message resources through `FormatMessageA`. This is a message-table/localization path, not a direct `LoadStringA` lookup in the main EXE.
- At `0x0042e75c`, the caller passes the formatted message pointer, a separately prepared buffer, and owner/window handle `[0x004f3eec]` to an indirect dialog function. The exact function identity and button/result semantics still need confirmation from the IAT mapping or runtime trace.
- The retry branch compares the dialog result with 1 and retries the CD lookup when equal. This establishes the observed branch condition, but do not label the button “Retry” until the dialog implementation and message text are recovered.

The earlier RT_DIALOG/RT_STRING caution remains valid. This new disassembly narrows the external message source but does not reveal the human-readable prompt because the MESSAGES.DLL payload has not yet been extracted or inspected.

No executable was run. No installer, retail binary, Wine prefix, or user installation was modified.
