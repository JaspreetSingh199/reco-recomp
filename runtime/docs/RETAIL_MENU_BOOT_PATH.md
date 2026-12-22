# Retail main-menu boot path

Status: implementation and static analysis are on `runtime/v0-bootstrap`. **The main menu has not yet been runtime-verified.** No compile, unit tests, release build, retail execution, screenshot, or CI has been run for the latest changes.

## Recovered retail assets

The separately uploaded `zrdr.zbd` is the Mission 1 archive at `zbd/m1/zrdr.zbd`. The shared root archive is a different file, recovered from InstallShield `data1.cab` entry 95:

- Path: `zbd/zrdr.zbd`
- Size: 794,432 bytes
- SHA-256: `72affea4bdffde5e841d853d177d24ae0aa5baf8e541f9f73901b7872796ac68`
- ZBD trailer: version DWORD 1, then member-count DWORD 127
- Index: 127 records, each 0x94 bytes, beginning at EOF - (127 * 0x94 + 8)
- Root members include `detail.zrd` (offset 0x8a48, 2,190 bytes) and `fmv.zrd` (offset 0x92d6, 1,791 bytes)

The `fmv.zrd` INTRO script includes `PLAYAVI zipperlogo.avi` and `PLAYAVI intro_01.avi`. The uploaded Video archive contains both. ffprobe reports Cinepak and Indeo5 respectively, both 320x240 at 30 fps; intro_01 is approximately 71.7 seconds.

The extracted Recoil.exe from `data1.cab` is byte-identical to the separately uploaded executable (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`).
The native runtime DLL set was also reconstructed: `mfc42.dll` and `MSVCP50.DLL` from `data1.cab`, plus the exact retail `MSVCRT.DLL` from `REDIST.tar.gz` (`REDIST/DIRECTX6/DIRECTX/MSVCRT.DLL`, SHA-256 `e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553`). The reconstructed workspace has these three DLLs under `system32/`.

A reconstructed asset tree is available in the analysis workspace at `/mnt/data/RecoilRetail`; it is not committed to this repository.

InstallShield CAB format reference: [twogood/unshield](https://github.com/twogood/unshield), MIT license. Its published format implementation was consulted for the one-off extraction script; no Unshield source code was copied into the runtime or committed.

- Startup-message seeding now waits until a top-level HWND exists; an early PeekMessage before CreateWindowExA, or a child-only window state, no longer consumes the one-shot activation sequence. The selected target is then ranked by visibility and menu ownership.

- Bare clip names stored in fmv.zrd are resolved against the installed `Video/` directory as well as the game root, so the AVI trace can distinguish a present-but-unsupported clip from a missing file.
- Absolute guest AVI paths are normalized relative to the guest executable's directory (for example, `C:\\Recoil\\Video\\intro_01.avi` maps to the host game's `Video/intro_01.avi`), and bare script clip names are resolved under `Video/`.

## Evidence-backed AVI-to-menu fallback

Disassembly of the uploaded retail Recoil.exe establishes this guest-controlled path:

1. `0x463ef0` initializes the video player and calls `AVIFIL32!AVIStreamOpenFromFileA` for FOURCC `vids`, mode `0x10`.
2. A nonzero return branches to `0x463f17`, reaches the retail error path at `0x463fb5`, calls `AVIFileExit` at `0x463fc7`, and returns at `0x463fd1`. The controller pointer at `this+0x1c` remains null.
3. The shared update routine at `0x463000` checks `this+0x1c` and returns zero when the controller is null.
4. The default-screen update callback at `0x42eac0` calls `0x4630e0`. When that returns zero, the guest calls the real event enqueue routine `0x443160` with candidate object `0x004f3e70`, the retail main-menu candidate.
5. The error helper reached at `0x404e80` is a bare `ret`; this AVI-open failure path does not display a modal error dialog.

This is a natural fallback through retail code. The runtime does not write the screen index, invoke the screen callback directly, or fabricate a manager event.

## Runtime support added

- WINMM: monotonic `timeGetTime`; MCI and AUX audio-device calls report unavailable/invalid-device results, allowing optional CD audio to be skipped.
- AVIFIL32: `AVIFileInit`/`AVIFileExit` no-op lifecycle; `AVIStreamOpenFromFileA` clears the output stream and returns `AVIERR_UNSUPPORTED` (0x80044065) when the referenced AVI exists, or `AVIERR_FILEOPEN` (0x8004406f) when it does not. Remaining stream methods fail closed.
- MSVFW32: codec lookup returns no codec; codec operations fail closed with `ICERR_UNSUPPORTED`.
- Startup window messages now target the best top-level frame candidate (visible/menu ranking), not the first HWND in map order. The initial sequence includes `WM_ACTIVATEAPP`, `WM_NCACTIVATE`, `WM_ACTIVATE`, focus, size and paint.
- `RECOIL_WINDOW_TRACE=1` logs the chosen HWND and each guest `DispatchMessageA`.
- `RECOIL_AVI_TRACE=1` logs AVI open path, stream type, file existence and HRESULT.
- `RECOIL_MCI_TRACE=1` logs optional MCI calls.
- At `WAIT_MESSAGE_IDLE`, the existing EIP trace now reports manager screen index/current stack object, pending-event count, manager event pointer, route/init flags, selected context, and host-side window/menu/timer/message counts.
- GDI text can rasterize into the primary DirectDraw surface; memory-DC blits to the window surface now respect the actual pixel masks and pitch.

The runtime currently disables intro AVI playback; this is not video decoding support. The objective is to let the game's own null-controller fallback proceed to the main menu.

## Preserve the actual runtime framebuffer

The probe's final primary DirectDraw surface is exported as a binary PPM. By default it writes `/tmp/recoil-frame.ppm`; set `RECOIL_FRAMEBUFFER_OUT` to preserve a named capture for each run. Example Fish invocation:

```fish
set -lx RECOIL_FRAMEBUFFER_OUT "$HOME/recoil-main-menu-attempt-01.ppm"
```

This is a raw capture of the runtime surface, not a screenshot of the host desktop. Inspect it for the actual retail background/menu and correlate it with the event acceptance trace. A non-black frame, successful surface allocation, or static preview of embedded resources is not sufficient to claim menu boot.

## Next validation

Use the reconstructed game root with the root archive at `zbd/zrdr.zbd`, Mission 1 assets under `zbd/m1/`, and the Video folder beside Recoil.exe. Ensure `messages.dll` is beside Recoil.exe; the probe auto-side-loads it. Supply the same known-good native MFC42/MSVCP50/MSVCRT module paths used by the prior retail probe.

Fish-shell trace setup:

```fish
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_WINDOW_TRACE 1
set -lx RECOIL_AVI_TRACE 1
set -lx RECOIL_MCI_TRACE 1
set -l game /path/to/RecoilRetail
cargo run --release --manifest-path runtime/Cargo.toml -- boot-probe "$game/Recoil.exe" --max-steps 2000000 --guest-path 'C:\Recoil\Recoil.exe' --module MFC42.DLL="$game/system32/mfc42.dll" --module MSVCP50.DLL="$game/system32/MSVCP50.DLL" --module MSVCRT.DLL="$game/system32/MSVCRT.DLL"
```

Expected proof sequence:
- AVI open fails cleanly with `AVIERR_UNSUPPORTED` for an existing clip.
- `INITIAL_SCREEN_ANIMATION_GATE` reports zero with a null controller.
- The guest enqueues candidate `0x004f3e70` through `0x443160`.
- The manager drains/accepts that event and records a valid current-screen entry.
- The framebuffer contains the actual retail main menu.

If any step is absent, follow the trace to the next missing guest dependency. Do not force a screen index or call the menu callback directly. Do not claim menu boot until the visible menu is confirmed.

## Validation and license boundary

The code and tests are source-reviewed only. No cargo fmt, compilation, test execution, release build, runtime boot, screenshot, or CI was run. CI remains disabled until 2027-01-01.

No external implementation code was copied into these runtime changes. Wine's public `vfw.h` and `mmsystem.h` definitions were consulted only to verify HRESULT/error constants; no Wine implementation code was copied.


## Menu-bar framebuffer support

- Added a USER32 `DrawMenuBar` provider and automatic redraw on `SetMenu`, `RemoveMenu`, creation of the primary DirectDraw surface, and after `EndPaint`. When a window has an attached parsed menu and a primary surface exists, the runtime paints a grey menu strip and rasterizes actual top-level submenu captions through the existing GDI text path. Labels come from the guest's loaded PE menu resource and reflect menu mutations.
- The implementation clips to the primary surface, uses the current primary surface pixel format through the existing GDI window-DC conversion, and releases its temporary DC/RECT allocation on completion.
- Provider registration uses a unique synthetic guest address (`0x7ffe06dc`); this was audited against the existing CRT/GDI/USER32 provider table.
- Added `draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface`, a unit test that checks the provider produces framebuffer pixels and releases temporary allocations. Test authored, not executed.
- This is a narrow USER32 compatibility implementation, not a complete native menu system: popup tracking, mouse interaction, accelerator handling, menu-item owner draw, and full non-client frame rendering remain unsupported. The provider is reached through SetMenu/RemoveMenu and primary-surface creation even though the retail executable does not import DrawMenuBar.

- Provider-address audit found that `0x7ffe0684` was already assigned to USER32 `DrawTextA`; `1ed2ab113ba7f49c522e70a1eeab226dc185bc3b` moved `DrawMenuBar` to the unused synthetic address `0x7ffe06dc`. The earlier `0x7ffe0288` choice also collided with CRT `atoi`. The final address was checked against the current `0x7ffe_xxxx` provider table.
