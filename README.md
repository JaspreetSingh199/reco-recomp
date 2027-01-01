## Active native launcher (work/native-x86)

The custom launcher starts the original game directly through the native i686 runtime. Native execution, cooperative workers, audio and a 60 FPS limit are default. Use your own legitimate installed game and local 32-bit MFC/CRT files.

```fish
fish runtime/tools/play_recoil.fish
fish runtime/tools/play_recoil.fish --settings
fish runtime/tools/play_recoil.fish --configure --fullscreen --fps 60 --audio --volume 80 --resolution 1280x960
```

Use `--no-audio`, `--fps 0`, `--windowed`, `--software` or `--hardware` for one-shot overrides. `--native-probe` is headless. The window resolution only changes host presentation dimensions. The interpreter and its execution tools are retired here; historical instructions below refer to the preserved research branch `work/discovery-shadow`. See [documentation index](docs/INDEX.md) and [current status](docs/state/STATUS.md) for the active branch.

# Recoil Recomp

A modular development workspace for the Recoil recompilation project.

## Upstream

This repository is based on the public upstream project [`sp00nznet/recoil-recomp`](https://github.com/sp00nznet/recoil-recomp). The upstream source and history are to be imported and preserved as the baseline before runtime changes are made.

## Development direction

- Reproduce the upstream build before changing runtime behavior.
- Keep the existing legacy graphics path available while evaluating alternatives.
- Introduce a provider boundary for graphics backends; D7VK and DXVK integrations remain experimental until compatibility is demonstrated.
- Use Rust for new orchestration, configuration, package metadata, diagnostics, and mod-system components. Keep ABI-sensitive x86 COM boundaries explicit and narrowly scoped.
- Keep game assets, retail binaries, and generated lifted game code out of this repository unless their redistribution is explicitly licensed.

## Status

See the [current project status](docs/state/STATUS.md). The legacy instructions below are historical; prefer the active native launcher above.

## Playing Recoil with the Rust runtime

The interactive launcher runs on a Linux desktop. It uses SDL2 to display
the game's software framebuffer and forward keyboard and mouse input.
You need Fish, Rust and Cargo, a C compiler, `ar`, `pkg-config`, and the
SDL2 development package. For example, install `libsdl2-dev` on Debian
or Ubuntu, or `sdl2-devel` on Fedora.

Use your own legitimately acquired Recoil installation and local 32-bit
Windows copies of `mfc42.dll` and `msvcrt.dll`. Keep the game's asset
directories next to `Recoil.exe` and provide original media as required.
The project does not provide game files or Windows DLLs.

Run setup once. If both DLLs are already in the game folder, you can
omit their paths.

```fish
fish runtime/tools/play_recoil.fish --setup "/path/to/Recoil" "/path/to/mfc42.dll" "/path/to/msvcrt.dll"
fish runtime/tools/play_recoil.fish
```

Choose **Game → Start** in the window, then use the retail game menus.
Click the game window to recapture the mouse after switching focus.
Use F11 or Alt+Enter to toggle fullscreen, or select a startup mode:

```fish
fish runtime/tools/play_recoil.fish --fullscreen
fish runtime/tools/play_recoil.fish --windowed
```

Setup saves the three paths in `~/.config/recoil-runtime/install`
(or under `XDG_CONFIG_HOME`). Rerun setup if a file moves. Launching
builds the runtime only when its interactive executable is missing
or its source or build inputs have changed. The launcher prints the
path to a per-run log under `~/.local/state/recoil-runtime/logs/`
(or under `XDG_STATE_HOME`). Guest writable files are stored alongside
the logs in `guest-fs/`.

- If the build reports missing SDL2 files, install the SDL2 development
  package and check that `pkg-config --exists sdl2` succeeds.
- If SDL cannot open a display, start the command in a terminal within
  your desktop session.
- If a module fails to load, check that the saved paths point to 32-bit
  PE DLLs and rerun setup. If retail reports missing media, use your
  original installation media.
- If the window closes unexpectedly, open the log printed by the launcher.
  It records build errors, guest failures and the process exit status.

The existing `runtime/tools/recoil_launch.fish` remains available for
headless diagnostic runs and replays.
