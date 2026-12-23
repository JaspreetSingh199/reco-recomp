# Recoil Runtime

A from-scratch Rust PE32/i386 guest runtime for the 1999 retail Recoil executable. The goal is to execute the original game code inside a controlled guest environment, then incrementally reproduce the Win32/DirectDraw/GDI services it actually uses.

The retail executable and game assets are read-only evidence. The runtime does **not** patch the executable or execute it natively through Wine. It interprets guest x86 instructions and loads explicitly selected PE32 guest modules. When a module is sourced from a Wine prefix (currently MFC42.DLL), it is read as a guest PE32 image; the prefix is not modified.

## Build and validate

Run from `~/Desktop/HW/reco-recomp/runtime`:

```fish
cargo fmt --check
cargo test --all-targets
cargo build --release
```

## Analyze the retail executable

```fish
cargo run --release -- analyze /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --manifest recoil-dependencies-mfc.json \
  --exports MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll
```

The PE32/i386 executable uses image base `0x00400000`, entry RVA `0x000C6140`, SizeOfImage `0x003C9000`, 18 imported DLLs and 436 static imported symbols. Its base-relocation directory is absent, so the current mapper is preferred-base-only.

## Run the guest boot probe

```fish
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll"
```

Enable focused diagnostics when investigating the retail startup path:

```fish
set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_DDRAW_METHOD_TRACE 1
set -lx RECOIL_WINDOW_TRACE 1
set -lx RECOIL_MENU_TRACE 1
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-startup-trace.log
```

The probe writes a primary-surface framebuffer dump to `/tmp/recoil-frame.ppm`. When the guest reaches USER32 `WaitMessage` with no asynchronous host event source, the probe reports the explicit `WaitMessageIdle` stop boundary instead of blocking or spinning. This is a headless observation boundary, not a completed interactive game session.

## Current implementation

- PE32 parser, preferred-base image mapper, guest memory, and transactional IAT binding.
- Exact DLL/symbol import identity; explicit provider registry.
- x86 guest CPU with stack, FS/TEB, SEH-related support, CRT execution and native guest PE32 module loading.
- Kernel32/CRT file APIs and isolated runtime filesystem.
- USER32 window hierarchy, window procedures, message queue, timers and paint lifecycle.
- Guest DirectDraw COM objects, surfaces, palettes, display mode, locking, blitting and flipping, with descriptor-size-aware legacy/extended capability fields and mask-aware 16-bit pixel conversion (including ARGB1555 and ARGB4444 layouts).
- GDI DC/bitmap/font objects, PE bitmap resource loading, mask-aware BitBlt/StretchBlt to the primary DirectDraw surface, and limited 5x7 ASCII text rasterization.
- Retail menu resource parsing, including classic popup label encoding.

- A monotonic `WINMM!timeGetTime` provider for the retail intro-animation transition path. This supplies elapsed milliseconds; the guest animation/controller logic still determines when a screen transition occurs.

- Framebuffer evidence export.

### Verified retail milestone

The latest recorded retail probe executed 2,000,000 guest instructions and rendered genuine Recoil startup/splash artwork through the game's own GDI paint path:

- Display mode: 1024x768x16.
- Primary DirectDraw surface: one.
- Non-black framebuffer pixels: 324,984.
- Final EIP: `0x0048ae8b`, instruction budget exhausted.

**This is not the retail main menu.** The game reaches its message loop, but the recorded idle state has no selected screen (`+0xc8 == -1`) and no pending screen/event work (`+0x144 == 0`). The next investigation traces the natural screen activation callback and event insertion path. Do not fake a screen transition or force DirectPlay success.

## Current validation

The last recorded GitHub Actions validation predates the latest unverified loader, WINMM, startup-window, and GDI changes:

- rustfmt application and verification: passed.
- `cargo test --all-targets`: 78 passed, 0 failed.
- `cargo build --release`: passed.

## Known gaps

- No general PE relocations or full Windows loader.
- x86 implementation is a deliberately scoped instruction subset, not a complete 80386 emulator.
- DrawTextA has a limited built-in 5x7 ASCII glyph rasterizer for memory bitmaps and the primary DirectDraw-backed window DC. It is not a complete Windows font engine; font selection/metrics, glyph coverage, clipping and presentation semantics remain partial.
- DirectDraw/GDI/USER32 are partial compatibility implementations.
- OLE32/DirectPlay COM activation is not implemented; the existing startup trace has not yet established that this is the menu blocker.
- Full guest threading, audio, video and input behaviour are incomplete.
- The shared root archive `zbd/zrdr.zbd` is distinct from Mission 1's `zbd/m1/zrdr.zbd`. The root archive contains `fmv.zrd` and `detail.zrd`; the `fmv.zrd` INTRO script starts with the `zipperlogo.avi` and `intro_01.avi` clips. The root archive can be recovered from InstallShield `data1.cab` file entry 95.
- AVIFile/MSVFW32 currently use a graceful unsupported-codec path: the retail intro AVI player is disabled, allowing the guest's null-controller fallback to enqueue the main-menu candidate. Actual AVI frame/audio playback is not implemented; WINMM MCI/CD-audio calls report no device.
- The last recorded retail probe rendered splash artwork but still had no accepted screen on the manager stack; no main-menu boot has been confirmed.

## Bootstrap provider limitations

The KERNEL32/CRT providers are intentionally scoped compatibility shims, not a claim of full Win32/NLS/SEH support:

- **VirtualAlloc/VirtualFree:** Reservations come from the synthetic guest heap with a 64 KiB-aligned base and 4 KiB page-rounded sizes. Explicit region state tracks reserved pages and committed pages; `MEM_COMMIT` adds pages, `MEM_DECOMMIT` removes commitment for every page intersecting the requested byte range (including the base-address/zero-size whole-reservation form) and zeroes those pages, and `MEM_RELEASE` frees the whole reservation. Only `MEM_COMMIT`, `MEM_RESERVE`, `MEM_DECOMMIT`, and `MEM_RELEASE` are supported. Fixed-address reservations outside the synthetic heap, protection changes, guard/no-access faults, shared memory, and page-protection enforcement are not implemented; reserved-but-uncommitted pages remain backed by guest heap RAM and are not access-faulted.
- **Code pages:** `GetACP()` reports 1252 and `GetOEMCP()` reports 437. `WideCharToMultiByte`/`MultiByteToWideChar` implement CP1252, CP437, and UTF-8 (65001); CP1252/CP437 use fixed single-byte tables (undefined CP1252 bytes map one-to-one to their C1 code points). Other code pages fail with `ERROR_INVALID_PARAMETER`. Conversion flags and best-fit mappings are ignored, and UTF-8 decoding replaces malformed byte sequences instead of implementing strict `MB_ERR_INVALID_CHARS` handling. `GetCPInfo` reports a basic `MaxCharSize`/`?` default and zero lead-byte table.
- **Environment:** `GetEnvironmentStrings[A/W]` returns a fresh empty double-NUL block because the bootstrap has no inherited process environment. `FreeEnvironmentStrings[A/W]` accepts a returned block once and rejects unknown/double-freed pointers with `ERROR_INVALID_HANDLE`. Module/attach callbacks and CRT startup continue to use explicit guest memory and synthetic state; this is not evidence of a complete Windows loader or MFC application initialization.

## Important research documents

- `../NEXT_CHAT_PROMPT.md` — chronological handoff and current next steps.
- `docs/RETAIL_STARTUP_LOOP_ANALYSIS.md` — screen/event loop and DirectPlay path evidence.
- `docs/RETAIL_MENU_RESOURCE.md` — MYMENU and GAMEBMP resource decoding.
- `docs/RETAIL_CD_MEDIA_LOOKUP.md` — static evidence for the retail CD-ROM media search and installer package.
- `recoil-dependencies-mfc.json` — import dependency manifest.

## Safety and project boundaries

- Never modify `main`.
- Keep rendering-modernization and mod-support research on their separate research branches.
- Do not modify the retail executable, original ISO, game assets, saves, or Wine prefix.
- Guest writes to retail assets must be redirected into `RECOIL_RUNTIME_FS` (default `/tmp/recoil-runtime-fs`). Writable opens copy existing retail assets into the runtime filesystem before modification.
- Preserve user changes and diagnostic evidence. Do not reset, clean, or drop stashes without explicit approval.


## DirectInput headless bootstrap provider

The bootstrap runtime now provides a deliberately narrow DirectInput 5-compatible surface for the retail startup path:

- `DINPUT.dll!DirectInputCreateA` creates a guest `IDirectInputA` COM object using the correct four-argument stdcall ABI.
- `CreateDevice` supports the retail System Keyboard and System Mouse GUIDs.
- Device setup supports the observed `QueryInterface` upgrade to `IDirectInputDevice2A`, `SetCooperativeLevel`, `SetProperty(DIPROP_BUFFERSIZE)`, `SetDataFormat`, `Acquire`/`Unacquire`, `Poll`, `GetDeviceData`, and `GetDeviceState` calls.
- Headless input is intentionally empty: buffered input reports zero events and device-state buffers are zeroed. No host keyboard/mouse forwarding is implemented.
- `GetDeviceData`, `GetDeviceState`, and `Poll` return `DIERR_NOTACQUIRED` until the device has been acquired; rejected calls preserve the caller's output state/count.

This is not full DirectInput compatibility. Device enumeration, force feedback/effects, arbitrary device GUIDs, host input delivery, and unobserved methods remain unsupported. Set `RECOIL_DINPUT_TRACE=1` to log DirectInput object and device creation. Set `RECOIL_WINDOW_TRACE=1` to log the startup HWND chosen for initial activation/focus/paint messages and each dispatched guest window message. Set `RECOIL_MENU_TRACE=1` to log loaded menu trees, menu removal results, and submenu selection. Set `RECOIL_AVI_TRACE=1` to log AVI open attempts, resolved host paths and fallback HRESULTs; set `RECOIL_MCI_TRACE=1` to log optional MCI/CD-audio commands. Set `RECOIL_DDRAW_METHOD_TRACE=1` to log DirectDraw interface/surface method indices and guest arguments during graphics initialization.


When `boot-probe` exits, it writes the primary DirectDraw framebuffer as a binary PPM image to `/tmp/recoil-frame.ppm`. Set `RECOIL_FRAMEBUFFER_OUT=/absolute/path/frame.ppm` to choose a different destination (useful for collecting successive boot attempts without overwriting the previous frame). The dump is a raw framebuffer capture, not a reconstructed UI image; a non-black pixel count alone is not proof that the retail menu rendered.


The USER32 menu-bar renderer paints attached top-level captions into the primary DirectDraw surface using the existing GDI text rasterizer. It is triggered by SetMenu/RemoveMenu, primary-surface creation, and after EndPaint, so it does not depend on the retail executable importing DrawMenuBar. Popup tracking and interactive menu selection are not implemented. A source-level test covers SetMenu and DrawMenuBar; it has not yet been run.


## CPU paging and reference-vector checks

The guest CPU currently uses a 32-bit non-PAE, 4 KiB page-table walker. It applies PDE/PTE present, user/supervisor and read/write checks, CR0.WP supervisor-write semantics, accessed/dirty-bit updates, and 80386-format reserved-bit checks. CR4.PSE may be set for ordinary 4 KiB tables; PAE and 4 MiB pages are deliberately rejected. The walker has no TLB, so each memory access observes the current page tables and INVLPG remains a no-op.

Only CR4.PSE is currently implemented by the CPU execution profile. Attempts to set PAE, other unimplemented CR4 feature bits, or reserved bits raise #GP(0), rather than silently advertising unsupported feature semantics.

Run the pinned one-instruction architectural vectors with:

```fish
cargo run --manifest-path runtime/Cargo.toml -- diff-run runtime/tests/reference_vectors.tsv
```

The reference_vectors.tsv corpus records 13 expected state transitions and exception outcomes. The x86_arithmetic vectors in x86_reference_vectors.tsv record nine additional vectors, including carry/borrow, parity, zero, signed overflow, and explicit initial EFLAGS. Both corpora are hand-derived from Intel 80386 Programmer's Reference Manual semantics; they are not yet outputs captured from an independent emulator. The runner and fixtures are reproducible, but independent QEMU/Bochs differential validation remains a separate task.

The latest vector-parser changes reject non-ASCII/odd-length instruction encodings before byte slicing and compare ESP using architectural 32-bit wrap semantics. Tests have been added but not executed in the current environment. The historical CI result above predates these CPU changes and must not be treated as validation of this revision.


## Task-gate and 32-bit TSS groundwork

The runtime decodes 32-bit task-gate descriptors and validates their reserved fields, software-interrupt DPL, presence, and target GDT TSS descriptor kind/presence. LTR shares the TSS descriptor-kind parser.

The raw 104-byte 32-bit TSS model now has a typed incoming-state decoder for backlink, CR3, EIP/EFLAGS, general registers, segment selectors, LDTR, debug-trap bit, and I/O-map offset. It rejects an unaligned 386 CR3 image and an LDTR selector that names an LDT rather than the GDT. The CPU has source-level helpers to read this incoming state and validate its LDTR, CS, SS, DS, ES, FS, and GS descriptors using the incoming LDT without changing the current segment caches. The validator follows the 80386 task-switch exception distinctions (#TS/#NP/#SS/#GP).

The task module also models the 80386 busy-bit, NT, and backlink effects for JMP, CALL, interrupt/exception task gates, and NT IRET. The CPU now has an outgoing-phase preparation record, a staged outgoing-TSS commit, validated 32-bit TSS busy-state updates, CALL/interrupt backlink writes, and an incoming-NT EFLAGS transform. These helpers are still not orchestrated by the task-gate path; they are not yet a complete task-switch implementation.

The outgoing current-task TSS save path now has a separate staging helper that accepts the return EIP for the instruction causing the switch; staging preserves reserved TSS bytes and does not write the TSS. The existing save helper commits that staged image through the cross-page write-preflight path. This is still groundwork, not a switch transaction. None of the incoming-state/selector, staged-save, or task-effect tests have been executed in this environment. The descriptor/selector helpers are not wired into task-gate delivery; a valid task gate still stops at an explicit unsupported hardware-task-switch boundary. Actual task-switch phase ordering, descriptor busy-bit updates, backlink writes, TR/CR3/TS/NT transitions, segment-cache installation, and NT IRET remain unimplemented.

Architectural sequencing matters: the 80386 first validates the incoming TSS descriptor, saves the outgoing task, switches TR/marks the incoming task busy/sets TS (and writes backlink/NT for CALL or interrupt), then loads the incoming TSS state. Selector validation after that commit point faults in the incoming task context; the whole operation must not be modeled as one all-or-nothing transaction that rolls back every architectural side effect. See Intel's 80386 Programmer's Reference Manual, Chapter 7, Table 7-1 and Chapter 9, §9.8.10.
