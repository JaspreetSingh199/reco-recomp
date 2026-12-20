# Recoil Runtime — V0 bootstrap

A from-scratch Rust bootstrap for the Recoil recomp project. V0 is deliberately an **inspector**, not an executor: it validates the retail PE32 image and extracts its import surface before guest execution is implemented.

## Build (CachyOS / Arch Linux)

```fish
sudo pacman -S --needed rust
cargo build --release
```

## Run

```fish
cargo run --release -- /path/to/Recoil.exe inspect-pe
```

The uploaded retail executable used for initial validation had:
- PE32 / i386
- preferred image base `0x00400000`
- entry RVA `0x000C6140`
- `SizeOfImage` `0x003C9000`
- four sections: `.text`, `.rdata`, `.data`, `.rsrc`
- import directory RVA `0x000D7C40`
- no base-relocation directory advertised

These are observations from one binary, not hard-coded assumptions.

## Safety / implementation boundary

This program only reads the input file. It does not patch or execute it, install DLLs, write registry values, touch a Wine prefix, allocate executable memory, or jump to the entry point.

The absence of a relocation directory means V0 reports fixed-base policy; it does not prove that every absolute address is safe or that the image can execute at its preferred base.

## Next milestones

1. **V0.1 — import audit:** classify imported DLLs and symbols into Win32 shim families; compare with the research repo's import notes.
2. **V0.2 — image model:** validated in-memory PE image (headers, sections, zero-fill, IAT), without execution.
3. **V0.3 — guest memory + x86 execution:** define 32-bit address space, calling conventions, exception/SEH strategy, and instruction execution/lifting.
4. **V0.4 — Win32 compatibility:** implement only APIs actually required by Recoil, driven by import and runtime evidence.
5. **V0.5 — graphics:** minimal DirectDraw / Direct3D 5/6 COM surface, then our D3D11 backend; DXVK handles D3D11-to-Vulkan translation.

## Design rule

The retail game and original ISO are evidence and remain immutable. This is our own implementation. Upstream recomp projects may be consulted for architectural clues, not imported as the foundation.
