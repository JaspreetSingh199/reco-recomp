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

## Second slice: campaign draft and HUD (2026-12-28)

Parent `f88c33f8936ac35697222d233637abd636a1fdf2`. Both playable checkpoints above remain in history. The graphical screen itself is **not removed** yet: historical evidence in [SHADOW_HANDOFF](../discovery/SHADOW_HANDOFF.md), "New Game and first Mission 1 asset open", proves the screen identities 0x004edc58 (main), 0x004f32c8 (name/difficulty), and 0x004f3eb0 (campaign map); the natural input routes reached an actual open of zbd\\m1\\zrdr.zbd. Screen identity is not a callable method or a difficulty encoding. The earlier 0x9c55 command caused duplicate initialization. Do not use replayed mouse clicks, fixed state writes, or a second initializer.

The opt-in host frontend adds a campaign (draft indices 1–6 based on the distinct static command handlers, not verified campaign availability) and difficulty (draft Easy/Normal/Hard, not verified guest values) selection screen. It clearly labels choices as draft-only and continues using the existing verified Start WM_COMMAND once, or Back. The original graphical flow still requires real choices; choices are logged as applied=false. The default launch remains unchanged. Tests cover cycling, stale binding, one-shot command and mouse release. This is infrastructure, not a completed second-menu replacement.

Read-only follow-up: run the documented GDB command above with `runtime/tools/frontend-graphical-transitions.gdb` instead of the first script. It observes the documented manager queue entry 0x443160, accepted branch 0x442e85 (EAX), stored screen stack 0x442e95, and first gameplay update 0x42f82e. Record the natural transitions with different difficulties and campaign choices; identify the actual event producer, its caller, full argument contract, name/difficulty storage and prerequisites. The addresses are pinned to the same verified executable hash above. No forced transitions; do not treat a queue insertion or first asset open as proof of gameplay.

### HUD audit and changes

The screenshot shows glyph corruption; it does not identify the render path. The DirectDraw GetDC/ReleaseDC BGRA staging conversion previously repacked all pixels and zeroed row padding, potentially changing transparent packed alpha/duplicate palette indices/color-key identity even when the host did not draw there. Preserve unchanged packed pixels and padding. The GDI 5x7 approximation now reserves a bearing at advances >=6 and avoids synthetic thickening of tiny glyphs; measured advances are unchanged. DirectDraw source and destination clipping now preserves paired original coordinates, nearest-neighbor stretch, pitch, exact packed source keys and overlap snapshots instead of silently shifting clipped glyphs. BltFast supports source key; destination key still unsupported. Fast equal-size row copies remain. Tests cover packed ARGB1555, row padding, paired clipping, keyed stretch, overlap and glyph bearing.

D3D texture decoding already honors packed pitch and formats, rejects filtered color-key textures and unsupported alpha/key combinations; existing GPU shader handles alpha test/zero-alpha key rejection. No speculative UV shift, alpha-test override or texture filtering change: `HUD_D3D` optionally samples UV bounds, pitch, masks/key, alpha and filter state for small/keyed draws (max 256 records). `RECOIL_HUD_TRACE` is now passed through the launcher environment. Software traces already include HUD_GETDC/HUD_DRAWTEXT/HUD_RELEASEDC/HUD_BLT. Attribution of the reported corruption and performance impact remain unvalidated.

```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --features d3d2-prototype directdraw_hud_
cargo test --manifest-path runtime/Cargo.toml --features d3d2-prototype draw_text_a_rasterizes
cargo test --manifest-path runtime/Cargo.toml --features d3d2-prototype frontend_
env RECOIL_HUD_TRACE=1 fish runtime/tools/play_recoil.fish --frontend
```

Repeat the affected HUD scene using regular launch too and report the actual renderer mode, screenshot, and `rg 'HUD_(GETDC|DRAWTEXT|RELEASEDC|BLT|D3D)' "$log"` (use the printed log path). No local compilation, regression execution, or gameplay validation performed here. No retail data, ownership bypass, or modifications to main/work/discovery-shadow.
