# Native frontend replacement: first vertical slice

Date: 2026-12-28. Branch: work/native-x86. Parent and rollback reference:
`64927f51b96824dd81d3b6e2b46931389a5d3270`; confirmed native play/FPS:
`026ed71da0583b37cff7e0de53fd5f8a2e5acbc3`. Preserve both in history.
This change is opt-in while validation is pending, and does not replace the
retail gameplay implementation or distribute any game material.

## Evidence and admissible boundaries

* [RETAIL_MENU_RESOURCE.md](RETAIL_MENU_RESOURCE.md): actual MYMENU resource
  command Start = 0x68, Exit = 0x67. The live provider maintains menu identity,
  enabled flags, HWND association, and dispatch via real WM_COMMAND.
* [RETAIL_STARTUP_LOOP_ANALYSIS.md](RETAIL_STARTUP_LOOP_ANALYSIS.md):
  Start 0x68 -> 0x430740 -> 0x42e490 -> manager initialization/event
  pipeline. This is an established menu request, NOT a direct mission start.
  The normal route has initialization prerequisites. Never invoke these retail
  addresses as standalone functions on static evidence.
* The static campaign command 0x9c55 -> 0x431270 -> 0x42e4d0 requests
  campaign setup, including engine startup and mode flags. Prior two-command
  replay hit duplicate video initialization and failed; do not automatically
  queue 0x9c55 after Start or expose stale removed commands.
* Static screen acceptance candidates are 0x42eb20 (single-player),
  0x42edb0 (campaign), 0x42eed0 (game), 0x417810 (campaign resources);
  historical gameplay replay observed update 0x42f82e. These are trace
  targets, not independently callable APIs. Manager events 1/2/3 perform
  pop/push/replace with real virtual callbacks, including rejection behavior.
* [Consolidated knowledge](https://github.com/JaspreetSingh199/reco-recomp/tree/78ba94308cefd283c46eb8eaeb819db61d326901/docs/knowledge)
  and [mission execution map](https://github.com/JaspreetSingh199/reco-1999/blob/07c854f17c488eb8dd293752142efb8c045ce585/docs/MISSION1_ENGINE_EXECUTION_MAP.md)
  show startup, resource mount, HUD/objectives, sound, script, world, save
  and camera initialization dependencies. Reconstructed names are research
  hypotheses unless corroborated by runtime traces; do not copy implementation.
* [Save/registry vtable findings](https://github.com/JaspreetSingh199/reco-1999/blob/5231f5515e73665bf6494450ac406e179b42c77f/docs/MESSAGES_DLL_REGISTRY_RESOURCES_AND_SAVE_VTABLE.md)
  identify 0x42e930 as registry-save/teardown, but not a callable mission
  save/load contract. Preserve original save serialization and shutdown.

## Implemented (source only, not compiled)

`--frontend` enables a Rust-owned, asset-free SDL2 frontend on the live
Win32 menu boundary. It waits for an actual visible, enabled HWND with
an attached menu containing an enabled Start leaf (including enabled parent
menus). The frontend draws its own layout instead of the original menu
overlay; it does not mutate or emulate retail menu objects. Start/Exit use
the existing WM_COMMAND message queue, rechecking current menu and availability.
Start is one shot even if the menu persists. Original Menu explicitly restores
the existing click route. No direct native method invocation, screen pointer
writes, campaign injection, or synthetic gameplay success. Default launcher
remains the checkpoint route; headless probe rejects the experimental option.

The host state machine tracks awaiting-menu, home, settings, start requested,
guest-owned, legacy and exit requested. Lost/replaced menu relinquishes host
ownership; guest-owned does NOT mean gameplay. Settings implement actual
session-only FPS pacing (30/60/120/144/uncapped cycle) and fullscreen toggle.
The frontend has bounded 60 Hz refresh independent of guest cap, reuses
existing SDL presentation and generic glyphs, handles keyboard/mouse with
press/release matching, consumes UI input, and leaves audio, graphics and
cooperative scheduling intact. No separate SDL window, new dependency or
asset. Original graphical main/new-game/difficulty/pause/load/mission result
menus and all mission-state management remain retail-owned for now.

## Validation and next gate

```fish
git pull --ff-only origin work/native-x86
sh runtime/tools/test_play_recoil_native.sh
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype frontend_
fish runtime/tools/play_recoil.fish --frontend
```

Use existing local 32-bit SDL dependency environment if needed. Confirm
home shows only when real menu appears, press Start once, observe log
`FRONTEND command ... id=0068`, then choose difficulty and load from original
menu. Compare 60 FPS, audio, input and actual gameplay against regular launch.
Also test Original Menu, disabled Exit behavior, fullscreen, and hardware
`--hardware --frontend`. Settings are session-only; persistent settings
remain in the Fish launcher. No compilation, CI or gameplay executed here.

For native transition evidence, using the same legitimate executable verified
by `sha256sum "$game"` as
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`,
use the four hardware breakpoints in `runtime/tools/frontend-transitions.gdb`
with the regular built i686 binary, same launcher environment and local game,
CRT and MFC files. Do not apply addresses to other executable builds. Example
(in Fish, from repo root, with local variables already defined and launcher
dependency environment prepared):

```fish
env RECOIL_FRONTEND=1 RECOIL_NATIVE_WINDOW=1 RECOIL_FPS=60 \
    RECOIL_AUDIO=1 RECOIL_NATIVE_COOPERATIVE_THREADS=1 \
    RECOIL_RUNTIME_FS="$HOME/.local/state/recoil-runtime/guest-fs" \
    gdb -x runtime/tools/frontend-transitions.gdb --args \
    runtime/target/play-native/i686-unknown-linux-gnu/release/recoil-runtime \
    native-bind-live --probe-game "$game" "$mfc" "$crt"
```

Type `run`; use the menu normally. Breakpoints observe actual handlers,
acceptance entry, and first known update; no state is modified. Entry alone
does not demonstrate acceptance. Next capture return values, ECX ownership,
screen stack change, mission configuration and dependencies from a natural
transition; then introduce an explicit verified engine adapter for
New Game/difficulty, save/load, pause/resume, restart and mission completion.
Do not hide the retail graphical menu until an equivalent verified transition
exists. Keep the unchanged launch available until native frontend validation.
