### Static completion shape of the 0x00442a50 initializer

The function `0x00442a50` performs a sequence of startup helpers, including `0x0048c7d0`, `0x0048cc70`, `0x00475c40`, `0x004a12c0`, `0x004b1090`, `0x0046eb20`, `0x00471b50`, `0x004a5670`, and `0x004a59a0`, then returns `1`. It logs several helper results through the retail `printf` IAT, but does not branch away based on the DirectInput helper's returned status. The interpreter previously stopped because the DirectInput provider itself raised a dispatch error, not because the retail caller immediately rejected a failed optional keyboard/mouse/joystick setup.

The remaining helpers are not all fully reverse-engineered. `0x004a5670` uses the imported CRT/file/environment surface (including `GetTempPathA`, `freopen`, `fprintf`, `fflush`, `GetLogicalDriveStringsA`, `GetDriveTypeA`, and `_stat`), which currently has explicit runtime providers. `0x004b1090` initializes several globals and conditionally calls the timer-manager wrapper `0x004bffe0` only if global `0x004e42ec` is nonzero; that condition's runtime value is not established statically. `0x00470670` is also conditional on `[0x0056bbe8] == 2` and is not part of the unconditional path. Static call mapping is not proof the function has executed; the next probe must confirm the actual return from `0x00442a50` and identify the first subsequent runtime stop.


Timer-wrapper note: `0x004b1090` does reach `0x004bffe0` because the `0x004e42ec` guard is nonzero in the image. However, `0x004bffe0` immediately returns when global `0x0056bf70` is null; the retail executable has no code references that write `0x0056bf70` (only reads in the wrapper family). Thus the timer registration is likely skipped in the current guest unless another module/runtime component initializes that global. Keep this as static evidence, not a runtime observation.


## Experimental Level 1 route — 2026-12-25

A separate opt-in local campaign was added at `runtime/tools/recoil_level1_experiment.fish`. It is intentionally separate from the non-injected default main-menu campaign.

### Exact guest command sequence

The experiment configures the existing host-side message-queue harness with:

```text
RECOIL_INJECT_COMMAND_SEQUENCE=0x68,0x9c55@0x004f3e70
```

This posts two real guest `WM_COMMAND` messages through the registered top-level window procedure:

1. `0x0068`: retail Game → Start, handler `0x00430740`.
2. `0x9c55`: retail Campaigns → C1: Island Storm, handler `0x00431270`, held until screen object `0x004f3e70` is the active top screen and the manager queue is drained.

The command IDs and handlers are sourced from the decoded retail `MYMENU` resource and MFC message map above. The second command is explicitly gated on the single-player screen candidate, preventing it from being delivered before that retail transition has completed.

The campaign does not call the handlers directly, write manager globals, fake AVI success, or synthesize a game-screen object. It uses the existing guest message queue and WndProc dispatch path. It also passes the guest executable path as `C:\Recoil\Recoil.exe`, so resource-relative file lookups have a consistent guest identity.

### What it is intended to exercise

The route should exercise the retail chain:

`WM_COMMAND 0x68` → single-player Start handler → initial/single-player screen transition → `WM_COMMAND 0x9c55` → C1 campaign state update → campaign screen acceptance → campaign animation/update gate → game-screen event → game-screen acceptance and campaign resource initialization.

The campaign runs with EIP, MFC, screen-manager and AVI traces enabled and writes a framebuffer plus a timestamped evidence directory. It runs the runtime test suite and release build first, and refuses to launch the probe if either fails.

### Evidence and limitations

This is an experimental route driver, not an implemented interactive menu and not proof of playable Level 1. The harness supplies deterministic menu commands; it does not yet provide live mouse/keyboard input. The campaign screen may depend on animation timing, FMV resources, DirectInput/audio services, campaign files, or further unimplemented guest APIs. Existing AVI handling remains fail-closed and must not be changed to report fake playback success.

A successful run must be evaluated from the actual trace and framebuffer. In particular, distinguish:
- both `INJECT_WM_COMMAND` records and their exact HWNDs;
- `SINGLE_PLAYER_START_COMMAND_ENTER` and `CAMPAIGN_MENU_COMMAND_ENTER`;
- acceptance of `0x004f3e70` and `0x004f3e80`;
- campaign selector `1` and the selected ZBD-files flag;
- `GAME_SCREEN_EVENT_ENQUEUE` and `GAME_SCREEN_ACCEPT_CALLBACK_ENTER`;
- resource/file opens and any stop/fault after game-screen acceptance;
- visible mission rendering and continued guest execution.

Do not call the result Level 1 gameplay unless the actual mission scene is visible and the guest can advance/update it. The first useful runtime result may instead identify the next missing API or resource.

Run with:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_level1_experiment.fish
```

Upload the entire `~/recoil-level1-experiment-<timestamp>/` directory, including `04-level1-probe.log`, `05-level1-analysis.txt`, and `recoil-frame.ppm`. No CI is invoked. Keep all work on `runtime/v0-bootstrap`; every commit message ends in `[skip ci]`.


### Experiment diagnostics expanded

The Level 1 script now also enables:
- `RECOIL_DINPUT_TRACE=1` to record DirectInput creation and device acquisition paths.
- `RECOIL_MENU_TRACE=1` and `RECOIL_WINDOW_TRACE=1` to capture the real guest menu/window setup and help diagnose WM_COMMAND target selection.
- Informational preflight checks for `fmv.zrd`, the two known intro AVI files, `zbd/image.zbd`, and Mission 1's `gamez.zbd` / `zrdr.zbd`. Missing files are reported but do not abort the run, because install layouts and optional video content can vary.

These diagnostics do not make DirectInput interactive: the current provider still returns neutral/empty device state and does not yet forward physical host input. The purpose of this run is to determine whether the guest reaches device creation/acquisition and whether input is actually required before the game-screen/mission transition. Do not mistake successful DirectInput object creation for working controls.


The experiment's preflight gate now runs `cargo fmt --check` and `cargo test --all-targets` before the release build. A formatting or test failure aborts the retail probe, keeping the evidence bundle tied to a validated source tree.


## USER32 SetCursorPos provider — 2026-12-25

The retail boot probe stopped at guest EIP `0x00470051` on the unresolved import
`USER32.dll!SetCursorPos`. The runtime now registers this import as a two-argument
stdcall provider. It stores the requested screen-coordinate pair in synthetic
runtime cursor state and returns Win32 TRUE. `GetCursorPos` reads the same state,
so the two APIs are internally consistent; the initial headless cursor position
is (0, 0). This is a deterministic headless cursor model, not host-pointer
integration or physical mouse input.

A regression test covers provider registration, the TRUE return, and round-trip
coordinates through `GetCursorPos`. Source changes are committed on
`runtime/v0-bootstrap`; local formatting, tests, release build, and retail probe
still need to be run by the developer. The next probe should confirm that the
guest passes the former `SetCursorPos` boundary and record the next actual stop.
