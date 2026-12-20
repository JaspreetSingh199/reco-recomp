# Recoil Recomp

A modern recompilation project for Recoil, targeting a faithful playable build with a native Linux delivery path.

## Project objective

Use the existing Recoil x86-to-C recompilation pipeline. This is **not** a decompiler or a source reconstruction project. Preserve the original game's behavior while replacing the graphics implementation underneath it.

The immediate graphics objective is to replace the current pcrecomp GPU3D/D3D11-backed path with a D7VK-based DirectDraw/Direct3D implementation, preserving Recoil's DirectDraw 2 / Direct3D 2-facing behavior. Keep the legacy renderer available until parity is demonstrated.

Wine is allowed as a development tool for launching Windows binaries, build tools and test harnesses. It is not the goal of the port. The desired delivery is native Linux where practical, with any remaining Wine dependency reported honestly.

## Working rules

- Reproduce the upstream recompilation baseline before modifying the renderer.
- Do not write a new decompiler, x86 lifter or game engine.
- Separate the Recoil-facing COM/API adapter, graphics provider and 2D composition/presentation.
- Treat D7VK as a candidate requiring a measured compatibility bridge, not a drop-in replacement.
- Keep DXVK as a distinct alternative; do not conflate it with D7VK.
- Keep Hor+ camera/frustum work separate from renderer replacement.
- Use Rust only where it adds value to orchestration/configuration/diagnostics; do not rewrite lifted C or ABI-sensitive COM glue wholesale.
- Keep retail game files and generated lifted code out of Git.

## Current status

The repository is still a bootstrap/scaffolding workspace. The full upstream Recoil source tree has not yet been imported, and no local build or game launch has been validated. See [the active direction and execution plan](docs/ACTIVE_RECOMP_D7VK_DIRECTION.md) and [the next-chat handoff](docs/NEXT_CHAT_PROMPT.md).
