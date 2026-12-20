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

The installer metadata is InstallShield 3-era:
- `SETUP.INI`: `AppName=Recoil`, `FreeDiskSpace=481`.
- `setup.tar.gz` contains `setup.ins`, identified as an InstallShield script.
- Script strings expose selectable components for HW Texture Files, SW Texture Files, several sound formats, and AVI Files.
- `ReadMe.txt` says the AVI files can be copied to the hard drive during installation; it specifically recommends this for slow CD-ROM drives.
- `Video.tar.gz` contains `Video/intro_01.avi` (20,188,862 bytes) plus the other mission and logo videos.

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

Other callers at `0x0046360b` and `0x004bfd96` also pass `ECX = 5` to the same helper. Their exact media paths and user-visible purpose still need separate confirmation.

This is strong evidence that the retail game actively searches CD-ROM roots for `video\\intro_01.avi`. It is not yet proof of a copy-protection check: the code may be locating media on the disc, and the README explicitly documents an option to copy AVI files to the hard drive. The remaining question is why this startup path still requests a CD-ROM path and how it interacts with the installed-video option and the game's configured media root.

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
