## Active native launcher (work/native-x86)

The custom launcher starts the original game directly through the native i686 runtime. Native execution, cooperative workers, audio and a 60 FPS limit are default. Use your own legitimate installed game and local 32-bit MFC/CRT files.

```fish
fish runtime/tools/play_recoil.fish
fish runtime/tools/play_recoil.fish --settings
fish runtime/tools/play_recoil.fish --configure --fullscreen --fps 60 --audio --volume 80 --resolution 1280x960
```

Use `--no-audio`, `--fps 0`, `--windowed`, `--software` or `--hardware` for one-shot overrides. `--native-probe` is headless. The window resolution only changes host presentation dimensions. The interpreter and its execution tools are retired here; historical instructions below refer to the preserved research branch `work/discovery-shadow`. See NEXT_CHAT_PROMPT.md and runtime/discovery/SHADOW_HANDOFF.md for current validation status.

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
- x86 implementation is a deliberately scoped instruction subset, not a complete 80386 emulator. The implemented integer/control subset includes CMC/CLC/STC, CLI/STI with CPL/IOPL checks, CLD/STD, DAA/DAS/AAA/AAS/AAM/AAD, PUSHA/POPA (16/32-bit), BSF/BSR (16/32-bit operands), SETcc (byte destinations), SHLD/SHRD double-precision shifts, BOUND/#BR, ARPL, ENTER/LEAVE stack frames, maskable external interrupts, STI/MOV-SS/POP-SS/LSS one-instruction interrupt shadows, HLT wakeup, FE/FF INC/DEC, indirect near and far CALL/JMP, indirect PUSH, BT/BTS/BTR/BTC register-indexed and immediate bit operations, LOCK-prefix validation for supported memory read-modify-write operations (the single-threaded interpreter has no guest-thread atomicity model), LAR/LSL descriptor queries, x87 FNSAVE/FRSTOR 16-bit and 32-bit state images, operand-order-aware DC register arithmetic, FCOMI/FUCOMI integer flags and popping variants, FCMOV condition families, FFREE/FUCOM register forms, typed #UD propagation for unsupported x87 encodings, and pop-after-success semantics for memory FSTP stores; protected-mode 16-bit and 32-bit interrupt/trap gates (VM86 entry remains 32-bit-gate-only), CBW/CWDE/CWD/CDQ, SAHF/LAHF, and operand-size-aware PUSH/POP for legacy and FS/GS segment registers. The system-instruction subset includes SGDT/SIDT/LGDT/LIDT, SMSW/LMSW, INVLPG (architectural no-op without a TLB), and the supported SLDT/STR/LLDT/LTR/VERR/VERW forms. External interrupt delivery observes IF and the instruction-inhibition shadow; a queued vector is delivered at an eligible instruction boundary. Exception delivery continues with a replacement guest exception when a benign fault occurs while delivering another exception, and escalates contributory/page-fault pairs to #DF; a fault while delivering #DF remains a triple-fault stop.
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

The guest CPU currently uses a 32-bit non-PAE, 4 KiB page-table walker. It applies PDE/PTE present, user/supervisor and read/write checks, CR0.WP supervisor-write semantics, accessed/dirty-bit updates, and 80386-format reserved-bit checks. CR4.PSE may be set for ordinary 4 KiB tables and enables 4 MiB pages; PAE remains unsupported. The walker has no TLB, so each memory access observes the current page tables and INVLPG remains a no-op.

CR4.PSE and CR4.DE are implemented by the CPU execution profile. DE enables I/O-breakpoint RW=10 behavior and makes MOV DR4/DR5 raise #UD; with DE clear, DR4/DR5 alias DR6/DR7. Attempts to set PAE, other unimplemented CR4 feature bits, or reserved bits raise #GP(0), rather than silently advertising unsupported feature semantics.

Run the pinned one-instruction architectural vectors with:

```fish
cargo run --manifest-path runtime/Cargo.toml -- diff-run runtime/tests/reference_vectors.tsv
```

The reference_vectors.tsv corpus records 13 expected state transitions and exception outcomes. The x86_arithmetic vectors in x86_reference_vectors.tsv record nine additional vectors, including carry/borrow, parity, zero, signed overflow, and explicit initial EFLAGS. Both corpora are hand-derived from Intel 80386 Programmer's Reference Manual semantics; they are not yet outputs captured from an independent emulator. The runner and fixtures are reproducible, but independent QEMU/Bochs differential validation remains a separate task.

The latest vector-parser changes reject non-ASCII/odd-length instruction encodings before byte slicing and compare ESP using architectural 32-bit wrap semantics. Tests have been added but not executed in the current environment. The historical CI result above predates these CPU changes and must not be treated as validation of this revision.


## 32-bit hardware task switching

The runtime now has a first integrated 32-bit task-switch path:

- IDT task-gate delivery performs a nested task switch, including outgoing TSS save, incoming TSS readability/descriptor-write preflight, backlink write before the TR commit point, incoming BUSY/TR/CR0.TS transition, incoming register/segment restore, and exception error-code push onto the new task stack when supplied.
- Far immediate CALL/JMP through a 32-bit TSS descriptor or task gate are recognized.
- Far indirect `FF /3` CALL and `FF /5` JMP through a memory far pointer support both ordinary code-segment transfers and 32-bit TSS/task-gate switches.
- The far-indirect implementation is decoded under the architectural one-byte `FF` opcode group (not the `0F FE/FF` extended-opcode map); `FE /0` and `FE /1` remain byte INC/DEC, while unsupported `0F FE/FF` forms fail closed.
- NT IRET reads the current TSS backlink, validates the busy 32-bit target TSS, restores that task, clears the abandoned task's busy state and saved NT bit, and preserves the backlink task's busy state.
- Task-switch reason effects distinguish CALL, JMP, interrupt/exception task gates, and NT IRET.
- Outgoing TSS dynamic state (EIP, EFLAGS, GPRs, ES/CS/SS/DS/FS/GS, and LDTR selector) is staged with the post-instruction EIP and stored field-by-field through the paging-aware write path. Static CR3, I/O-map base, backlink (except the separate nested-task write), and reserved bytes are not overwritten during the outgoing save; a fault can leave earlier dynamic-field stores visible.
- The incoming 32-bit TSS readability probe checks the CR3 field and final dynamic-state byte after the outgoing save but before the TR/BUSY commit point. Descriptor access-byte writes are preflighted; CALL/interrupt backlink is written before TR installation, and outgoing BUSY clearing follows the TR/TS transition.
- Incoming TSS state is decoded from the 104-byte image after task metadata commits. Incoming LDTR is validated first; protected-mode CS/SS/data selectors follow 80386 fault precedence and DS/ES/FS/GS order, while VM86 tasks build real-mode segment caches. Accessed bits are set for protected-mode descriptors, and incoming EIP is checked against CS limit. The incoming PDBR is loaded only when paging is enabled and only after segment-register loading. Incoming CR3 validation matches the non-PAE format: PWT/PCD bits 3-4 are accepted, while reserved low bits are rejected.
- Incoming task selector checks preserve the 80386 Table 7-1 fault order: CS presence is checked before its DPL/CPL match; SS presence precedes SS DPL/RPL checks; and data selectors are checked DS, ES, FS, GS. The raw incoming LDTR selector is retained until GPR/EIP state has entered the new task context, then validated before segment loading.
- Incoming hidden segment caches are installed as each selector validates, so a later data-selector fault retains the already validated incoming LDTR/CS/SS and earlier data caches for exception delivery in the new task context.
- TSS busy-state updates preserve the rest of the descriptor access byte.

The task-switch path now supports 16-bit and 32-bit TSS descriptors, including mixed-width switches in both directions, dynamic-only outgoing saves (including LDTR), incoming field-by-field loads, LTR, far TSS CALL/JMP, IDT task gates, and NT IRET. A 16-bit TSS loads 16-bit IP/FLAGS and GPR images (the upper EIP/EFLAGS halves are cleared; the upper GPR halves are modified to `0xffff`, matching the Bochs 286-format task-load behavior), plus ES/CS/SS/DS and LDTR. It cannot represent a VM86 task and has no CR3, FS/GS, TSS.T debug-trap bit, or I/O permission bitmap. Its SPn/SSn pairs are used for privilege stack transitions, privileged I/O is denied when bitmap checks are required, and task-gate exception error codes are pushed as 16-bit words. The mixed-width paths now have source-level regression coverage, including an integrated 16-bit IDT task-gate entry followed by NT IRET back to the original 32-bit task; the round trip checks backlink retention and both TSS BUSY-bit transitions. Tests remain unexecuted and independent QEMU/Bochs differential validation is still pending. VM86-mode IRET is supported only at IOPL=3; lower IOPL raises #GP(0). A 32-bit TSS with EFLAGS.VM set restores VM86 segment caches using selector<<4 bases, 64 KiB limits, and virtual CPL 3. A VM86 interrupt/exception through a 32-bit CPL0 trap/interrupt gate now saves the full VM86 frame (including GS/FS/DS/ES), nulls those data selectors, and clears VM; a CPL0 32-bit IRET can restore the extended frame and return to VM86. VM86 code defaults to 16-bit operand/address sizes from CS.D/B; 66h/67h toggle them. VM86 PUSHF clears the pushed VM bit, POPF/POPFD require IOPL=3 and cannot modify VM, and VM86 IRET is permitted only at IOPL=3. CPL0 register-direct MOV DR support is present for DR0-DR3/DR6/DR7 (with DR4/DR5 aliases when CR4.DE is clear). DR0-DR3 execution breakpoints, scalar guest data-access breakpoints, GD/BD handling, DR6.BT task-switch traps, and task-switch DR7 local-enable clearing are modeled; full debug-register generation-specific reserved-bit behavior and coverage of every implicit/string/vector memory access remain incomplete. IN/OUT immediate-port and DX-port byte/word/dword instructions, plus INS/OUTS byte/word/dword string forms with REP and address-size handling, use an isolated virtual 64K port bus. When CPL exceeds IOPL (or VM86 runs below IOPL 3), a busy 32-bit TSS I/O-map base and every permission bit touched by the access are enforced; a missing/out-of-limit bitmap denies access with #GP(0). A 16-bit TSS has no I/O bitmap, so privileged I/O is denied with #GP(0); CPL/IOPL and VM86 IOPL=3 bypass rules still apply. CR4.DE enables DR7 I/O breakpoints. The virtual bus is not host hardware passthrough. The CPU's existing paging profile has no TLB; CR3 changes therefore take effect immediately in the current page walker. The 0F opcode subset also includes MOVZX/MOVSX byte/word sources and BSF/BSR at 16-bit and 32-bit operand sizes; zero-source bit scans set ZF without modifying the destination. Protected-mode 16-bit IDT gates validate their reserved upper-offset bytes and construct word-sized frames, including privilege-changing TSS stack transitions. The 16-bit IRET path also handles outer-privilege returns by validating the candidate SP/SS pair before committing the new stack, with 16-bit SP semantics. Source regressions now cover a successful ring-0 to ring-3 16-bit IRET and a non-present outer SS fault that must preserve the current context. LSS/LFS/LGS far-pointer loads are implemented for 16-bit and 32-bit operand sizes: the memory offset and selector are fetched first, segment loading is validated, and the destination GPR is committed only after the segment load succeeds; LSS uses the SS interrupt shadow. The x87 register instruction subset also implements FUCOMPP (DA E9), including unordered NaN condition-code reporting and the two required stack pops. Regression coverage also includes FCOMIP (DF F0+i), confirming integer-flag updates, clearing of the defined arithmetic flags, and exactly one x87 stack pop. Interrupt-delivery coverage includes VM86 attempts to enter through a 16-bit gate: the gate is rejected with #GP before target-code lookup or architectural context mutation. This remains f64-backed and does not imply complete 80-bit precision or x87 exception fidelity. The x87 register subset includes FCOMI/FUCOMI and popping variants, FCMOV conditions, FFREE/FST/FSTP/FUCOM/FUCOMP; arithmetic remains limited by the f64 host-side register representation and is not full 80-bit extended precision.

### Task-switch validation status

Source-level regression tests now cover TSS field decoding and partial outgoing saves, incoming selector fault precedence/context, busy/backlink/NT effects, task gates, far CALL/JMP task switches, NT IRET, VM86 task/interrupt/IRET/far-transfer behavior, CS.D/B default sizes, execution/data/I/O breakpoints, and TSS I/O-map permission enforcement. **These tests have not been executed in this environment.** No Rust formatting, compilation, all-target test run, release build, reference-vector run, QEMU/Bochs comparison, or retail boot is claimed for this revision.

The task-switch phase ordering follows the 80386 Programmer's Reference Manual and Intel task-switch pseudocode: validate outgoing/incoming task descriptors; save outgoing dynamic TSS fields; check incoming TSS readability; preflight required descriptor access-byte writes; write the CALL/interrupt backlink; set incoming BUSY; install TR and CR0.TS; clear outgoing BUSY for JMP/IRET where required; then load incoming TSS state. Faults in incoming-state selector validation belong to the incoming task. This is not a globally rollbackable transaction. The integer decoder also supports CMOVcc (0F 40–4F) for 16-bit and 32-bit destinations, preserving flags and leaving the destination unchanged when the condition is false. CMOVcc is a Pentium Pro-era extension, not an original 80386 instruction; it is included as a later compatibility extension. The 0F C8–CF BSWAP register opcodes are also implemented as 32-bit byte reversals without ModR/M decoding, preserving EFLAGS; this is a 486-era instruction extension. Incoming dynamic TSS fields are now read individually in load order, and successful EIP/EFLAGS/GPR/selector loads are applied immediately so a later field fault retains earlier incoming state. CR3 is not read until after incoming segment validation and is skipped entirely when paging is disabled. The preflight readability probe still checks the CR3 field and final TSS byte before metadata commit. The remaining high-risk validation work is to run the suite locally and audit fault delivery/page-fault context at every partial-commit boundary, plus verify the 80386 debug-trap and I/O-map details. See Chapter 7, §7.5 and Table 7-1, Chapter 9, §9.8.10, and the CALL/JMP/IRET operation pseudocode.


## Phase C/D implementation checkpoint — 2026-12-24

The CPU implementation is still under source-level architectural audit. Phase C and Phase D are both open; the source-only estimates recorded in the handoff remain C 90% and D 93%, with validation deferred. In particular, interrupt stack-limit ordering has a same-privilege regression but still needs a privilege-transition collision regression. Phase D still has unresolved 16-bit CS:IP wrap/fetch precedence, flags and partial-commit review, and extended-precision 80-bit x87 semantics. No current Cargo/test/build/runtime/differential result should be inferred from the source additions. See the root `NEXT_CHAT_PROMPT.md` and `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md` for the active audit log and next tasks.


A source-only regression now also covers privilege-transition stack-limit versus invalid target-EIP precedence. It is uncompiled and unverified; Phase C remains open. See the two handoff files for the current audit checkpoint.


## Latest Phase C/D audit checkpoint — 2026-12-24

- Source-only estimates remain **Phase C: 90%**, **Phase D: 93%**; validation of the deferred changes remains **0%**.
- Task-gate and incoming task-segment ordering were re-read; no additional source correction was made without a proven precedence mismatch.
- The 16-bit CS:IP wrap boundary remains open across fetch, decode and final EIP commit. Do not infer correctness from 16-bit operand or stack tests.
- See `NEXT_CHAT_PROMPT.md` and `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md` for the complete audit and next tasks. No Cargo commands, runtime probes, differential verification or CI were run.


## Phase D update — 16-bit code-offset wrapping

The shared decoder now advances offsets according to CS.D/B, wraps 16-bit code offsets, and fetches multi-byte instruction fields byte-by-byte across the IP wrap. A regression covers a 16-bit immediate crossing IP=0xffff. This source change is uncompiled and untested; Phase D remains open and validation remains deferred. Review the full diff before running Cargo. See both handoff files for details.


A second Phase D regression covers ModR/M/displacement decoding across the 16-bit IP wrap. Fetch logic preflights all byte-level CS segment checks before page reads to preserve fault precedence. Both wrap regressions are uncompiled and unverified; Phase D remains open.


A third Phase D regression now covers a 0x66-prefixed rel32 branch in a 16-bit CS: the displacement fetch crosses IP=0xffff and the target wraps as a 16-bit IP. The three wrap regressions remain uncompiled/unverified.


Latest review: 127 simple plus 7 multiline instruction-offset calculations were routed through the 16-bit-aware helper. Three source-only regressions cover immediate, ModR/M/displacement, and 0x66 rel32 wrap cases. Maximum-length/fault-boundary and control-transfer review remain open; validation has not been run.


Two additional Phase D source regressions now cover an exactly-15-byte instruction across 16-bit IP wrap and rejection of a 16th byte after wrap. Neither has been compiled or executed. Phase C's privilege-transition stack-limit collision regression already exists; further Phase C work should focus on task-selector and incoming-task fault ordering.


## Phase D correction — protected-mode USE16 retains 32-bit EIP

A source audit corrected the prior assumption that CS.D=0 wraps protected-mode instruction fetch at 0xffff. The 80386 D bit selects default operand/address sizes; EIP remains 32-bit in protected mode. Only VM86 uses 16-bit IP wrap here. Relative near targets truncate only for effective 16-bit operand size. The five earlier boundary regressions now exercise contiguous EIP crossing 0xffff, including rel32 target 0x10003. This change is uncompiled and untested; Phase D is revised to 88%, validation remains 0%.


A further Phase D regression distinguishes rel16 target truncation from rel32 EIP preservation in a protected-mode USE16 segment. The source changes remain uncompiled and untested; Phase D remains 88%, validation 0%.


## 2026-12-24 correction — effective operand size is CS.D toggled by 66h

- Found and corrected a second defect in the new near-target code: the previous condition treated the presence of 66h as selecting rel16, which is backwards in USE16. Effective operand size is the CS.D default toggled by 66h.
- `near_target` now truncates iff `operand_override != CS.D`: USE16/no-66 => rel16; USE16/66 => rel32; USE32/no-66 => rel32; USE32/66 => rel16.
- Added `use32_operand_override_truncates_rel16_near_target` to cover the fourth quadrant (USE32 + 66h => rel16). Existing USE16 rel16/rel32 regressions cover the other two relevant quadrants.
- Source-only and uncompiled/unexecuted. Phase D estimate reduced to 86% pending a complete review of operand-size use in all near/far control transfers. Phase C remains 90%; validation 0%.


## 2026-12-24 follow-up — corrected boolean for effective operand-size selection

- A second self-review caught an inverted boolean in the preceding fix. The correct predicate is `operand_override == CS.D`: USE16/no-66 and USE32/66 are 16-bit; USE16/66 and USE32/no-66 are 32-bit.
- Corrected `near_target` to use equality, not inequality. This is why the rel32 USE16 and rel16 USE32 regressions are particularly important.
- Phase D remains at 84% until the full operand-size/control-transfer path is reviewed. Phase C remains 90%; validation 0%.
- Source-only; all regressions remain uncompiled and unexecuted. Do not claim this correction is validated.


## 2026-12-24 correction — near_target consumes the decoder's effective-size flag

- Re-read the prefix decoder and found that `operand_override` is **not** a raw 66h-present flag. It is already the effective OperandSize=16 boolean: initialized to `!CS.D`, and set to `CS.D` when 66h is decoded.
- Therefore the previous `operand_override == CS.D` predicate was wrong. Corrected `near_target` to truncate when `operand_override` is true. This yields the four correct cases: USE16/no-66 rel16; USE16/66 rel32; USE32/no-66 rel32; USE32/66 rel16.
- Existing source regressions cover USE16 rel16, USE16+66 rel32, and USE32+66 rel16. They remain uncompiled and unexecuted. The test fixtures and broad control-transfer path still need validation.
- Updated source-only estimate: Phase C 90%; Phase D 82%; validation 0%. Phase D remains open; no Cargo commands or runtime verification performed.


## Latest verified source checkpoint — near-target operand-size correction

The decoder initializes `operand_override` to `!CS.D`, then sets it to `CS.D` when a 66h prefix is decoded. Thus this variable is already the effective 16-bit operand-size flag, not a raw prefix-present flag. `near_target` now truncates when `operand_override` is true. The four cases are:
- USE16 without 66h: rel16.
- USE16 with 66h: rel32.
- USE32 without 66h: rel32.
- USE32 with 66h: rel16.

This supersedes the earlier equality-predicate notes in this file and previous checkpoints. The existing regressions cover USE16 rel16, USE16+66 rel32, and USE32+66 rel16. They are still uncompiled/unexecuted.

Latest source-only progress estimate: Phase C 90%, Phase D 82%, validation 0%. No tests, formatting, build, runtime or differential verification performed. Phase C/D remain open.


## Authoritative phase inventory and progress — 2026-12-24

This section supersedes older conflicting percentage snapshots earlier in the chronological handoff. Use these estimates until a fresh source audit changes them:

| Phase | Scope | Implementation / evidence status |
|---|---|---:|
| A | Task switching | 100% source implementation; validation deferred |
| B | Paging | 100% source implementation; validation deferred |
| C | Exception and interrupt delivery | 90% source-only; audit open |
| D | CPU instruction semantics | 82% source-only; audit open |
| E | Independent differential verification | 0%; not started |
| F | Retail menu/gameplay proof | 0%; not achieved |

Separate validation status: **0% for the current unverified source changes**. No Cargo formatting, tests, build, runtime probe, independent QEMU/Bochs differential run or current-revision retail boot has been performed. Phase A/B's 100% values describe implementation scope only, not validated correctness. Phase F is not demonstrated by the historical splash-screen/message-loop milestone; it requires the actual retail menu/gameplay proof defined by the project.

Current branch: `runtime/v0-bootstrap`. Latest source checkpoint: near-target branch width uses the decoder's effective OperandSize=16 flag (`operand_override`). Current HEAD is recorded by the GitHub ref; always fetch it again before any future commit.


## 2026-12-24 continuation — near RET immediate fault ordering

- Reviewed the near/far CALL, JMP and RET paths after the effective-operand-size correction.
- Found a partial-commit ordering defect in 16-bit near `RET imm16`: the implementation applied the immediate stack adjustment before validating the popped return IP against CS. The 32-bit path and far-return path already validate the destination before applying their immediate adjustment.
- Corrected the 16-bit path to pop the return IP, validate CS:EIP, then apply the immediate stack adjustment and commit EIP.
- Added `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment`, which configures an out-of-limit return IP and asserts #GP, ESP advanced only by the popped word (not the immediate), and EIP unchanged.
- This is source-only. The regression is uncompiled/unexecuted; no Cargo formatting, tests, build, runtime probe or differential verification was run.
- Phase D remains estimated at 82% source-only pending the remaining control-transfer/flag/partial-commit audit. Phase C remains 90%; validation remains 0%. Do not claim phase closure.


## 2026-12-24 continuation — near CALL validates destination, not saved return offset

- The Intel 80386 PRM §6.3.3/§6.3.4.2 distinguishes near-transfer destination checking from the saved return offset: near CALL must validate its destination; the pushed offset is checked when a later RET attempts to use it. The CALL operation pushes the address after the instruction and transfers to the computed destination.
- Found the near-relative CALL path was additionally validating the fallthrough/return offset against CS before pushing it. This incorrectly rejects a legal CALL at the end of a code segment when its target is within the segment, even though the saved return address itself is beyond the limit.
- Removed that extra return-offset check; target validation remains before stack mutation.
- Added `near_call_can_save_return_offset_past_cs_limit_when_target_is_valid`: USE16 CALL at offsets 0..2 with CS.limit=2 branches back to offset 0, pushes return IP=3, and should succeed.
- Source-only regression, uncompiled and unexecuted. No Cargo formatting/tests/build/runtime/differential/CI run.
- Phase D remains 82% source-only; Phase C 90%; validation 0%. Full control-transfer audit remains open.


## 2026-12-24 continuation — protected-mode 32-bit EIP arithmetic wraps

- Continued the control-transfer/fetch audit and found protected-mode 32-bit EIP arithmetic used checked arithmetic:
  - sequential cursor advancement returned a host error on 32-bit overflow;
  - instruction-length accounting rejected a cursor wrapping from FFFFFFFFh to 00000000h;
  - 32-bit relative near-target arithmetic returned an error instead of wrapping.
- Corrected protected-mode cursor advancement and 32-bit relative targets to use 32-bit wrapping arithmetic. Instruction-length distance now uses modular 32-bit subtraction (VM86 retains 16-bit modular arithmetic).
- Added `protected_mode_eip_and_near_targets_wrap_at_32_bits` covering cursor wrap, instruction-length distance across wrap, positive rel32 wrap and negative rel32 arithmetic.
- Source-only; regression uncompiled/unexecuted. No Cargo formatting, tests, build, runtime probe or differential verification.
- Phase D remains 82% source-only pending review/validation; Phase C 90%; validation 0%. The control-transfer/fetch audit remains open.


## 2026-12-24 continuation — protected-mode far return to outer privilege

- The control-transfer audit found that the prior `RETF` (`CB/CA`) path only popped the return offset and CS, then loaded CS using the ordinary far-transfer validator. It did not restore the outer SS:ESP frame, so a protected-mode far return from CPL0 to CPL3 was not implemented.
- Added `execute_far_return` for protected mode:
  - Reads the return frame without committing ESP.
  - Validates non-null executable target CS, presence, RPL/CPL/DPL rules and target offset.
  - For an outer-privilege return, reads and validates the saved SP/ESP and SS, checks SS presence/type/privilege, sets descriptor accessed bits, invalidates data-segment caches no longer usable at the new CPL, and installs the new CS:SS:EIP:ESP.
  - Applies `RETF imm16` adjustment to the restored outer stack pointer; same-privilege returns adjust the current stack.
- VM86 far returns retain their separate real-mode segment-cache path and operand-size-based stack adjustment.
- Added `far_return_to_outer_privilege_restores_stack_and_applies_immediate`, covering a 32-bit RETF immediate from CPL0 to CPL3 and checking CS, SS, CPL, EIP and the adjusted new ESP.
- The earlier `far_return_immediate_fetch_fault_preserves_stack_pointer` regression covers the immediate instruction-fetch fault before any return-frame pop.
- Source commits in this session:
  - `7c7af2165b82d78a5010a0f1a1b57a32bc6fe874` — outer-privilege far return implementation and regression.
  - `72f6b25de5de3b5ad5bc25b3a4919fd4b2553a8a` — keep VM86 far-return adjustment in the expected i32 helper width.
- **Important:** these changes are source-only and uncompiled/unexecuted. The outer-return privilege matrix (same-level, outer-level, conforming code, 16-bit operand size, invalid SS, page-fault partial commits, VM86) remains incomplete. Do not mark far-return semantics or Phase D complete.
- No Cargo fmt/test/build, runtime probe, differential verification or CI was run. Current phase estimates remain A 100% source implementation (validation deferred), B 100% source implementation (validation deferred), C 90% source-only, D 82% source-only, E 0%, F 0%; current validation 0%.

### Next control-transfer audit

Review far-return descriptor/fault precedence against Intel 80386 pseudocode, especially conforming-code returns and SS/CS descriptor accessed-bit write ordering. Add 16-bit and invalid-outer-SS regressions, then audit IRET/RETF consistency. Keep the implementation freeze/testing restriction in force.


## 2026-12-24 continuation — control-transfer target paging fault timing

- Re-audited every `validate_code_offset` callsite. The helper previously checked the CS limit and then read the destination byte through the paging-aware instruction-fetch path.
- That prefetch caused a target-page #PF during CALL/JMP/RET itself, before the transfer's EIP/CS and stack effects had committed. Ordinary control transfers validate the destination offset against the code-segment limit; the actual instruction fetch happens after the transfer, with EIP already set to the target.
- Changed `validate_code_offset` to perform only the code-segment access/limit check. Removed its now-unneeded MappedImage argument from all 19 callsites. `validate_executable_va` remains for explicit runtime/provider callback validation where preflight is intentional.
- Added `branch_target_page_fault_occurs_after_eip_commits_to_target`: map the branch instruction but leave the target page absent; the branch should commit EIP to 0x00402000, and the following step should raise #PF with CR2 and EIP at that target.
- This is source-only. The regression is uncompiled/unexecuted. No Cargo formatting, tests, build, runtime probe or differential verification was run.
- Phase D remains 82% source-only; Phase C 90%; validation 0%. Control-transfer and exception-return audit remains open.


## 2026-12-24 continuation — far-return privilege semantics and 16-bit path

- Extended the protected-mode far-return implementation after reviewing it against the existing IRET outer-privilege path.
- Reordered target descriptor checks to test presence before executable/type validity, matching the current IRET/ordinary code-segment validation order.
- Far-return target EIP now goes through `validate_code_offset`, preserving the existing instruction-target validation behaviour (segment limit plus executable-memory check).
- Added `far_return_16_bit_operand_restores_outer_stack_pointer`: a 66h-prefixed RETF returns from CPL0 to a 16-bit CPL3 code segment and 16-bit CPL3 stack. It checks the restored 16-bit SP semantics and the resulting CS/SS/CPL/EIP.
- Corrected the test's ring-3 stack descriptor base to encode 0x7fff0000 exactly (base high byte and upper base byte are separate descriptor fields).
- Commits:
  - `fdada8fbbee558fff6eb8b28a22ed3922e169965` — target descriptor precedence, executable target validation, and 16-bit outer-return regression.
  - `8c9c76315f2067ae31deac1b1d84959909f416fb` — correct the 16-bit outer stack descriptor base fixture.
- These changes remain uncompiled and unexecuted. No Cargo formatting/tests/build, runtime probe, differential verification or CI was run. The far-return matrix is still incomplete: invalid outer SS and simultaneous-invalid CS/SS cases, conforming code, selector RPL/DPL collisions, page-fault partial commits, and VM86 edge cases remain open.
- Progress remains Phase A 100% source implementation (validation deferred), Phase B 100% source implementation (validation deferred), Phase C 90% source-only, Phase D 82% source-only, Phase E 0%, Phase F 0%; validation 0%. Do not claim Phase D or far-return semantics complete.

### Next work

Add invalid outer-SS and descriptor-fault precedence regressions for both 16-bit and 32-bit RETF. Then compare RETF and IRET descriptor validation and partial-commit ordering against the Intel 80386 Programmer's Reference Manual before considering the control-transfer audit complete.


## 2026-12-24 continuation — far-return outer SS fault regression

- Added `far_return_non_present_outer_stack_fault_preserves_current_context`.
- The fixture returns from CPL0 to a present ring-3 code descriptor but supplies a non-present ring-3 SS descriptor. It expects #SS(selector 0x28), with the old ESP, EIP, CS and SS preserved.
- This covers the non-present outer-SS branch of the new far-return path. It does not yet cover invalid SS type/RPL/DPL collisions or descriptor accessed-bit write faults.
- Commit: `4701aab771b0212ce286ba1aaf32e181a2ea85df` — pushed to `runtime/v0-bootstrap`, remote HEAD verified.
- The regression remains uncompiled/unexecuted. No Cargo formatting, tests, build, runtime probe, differential verification or CI was run.
- Progress remains A 100% source implementation (validation deferred), B 100% source implementation (validation deferred), C 90% source-only, D 82% source-only, E 0%, F 0%; validation 0%. Far-return semantics and Phase D remain open.


### Follow-up: far-return helper signature after latest implementation

The latest far-return implementation added one additional `validate_code_offset(mapped, ...)` use after the earlier 19-callsite sweep. Updated this new callsite to the segment-only helper signature. Textual verification: 20 uses of `validate_code_offset`, zero remaining `validate_code_offset(mapped, ...)` calls. No compilation was performed.


## 2026-12-24 continuation — near RET target paging is deferred until the next instruction fetch

- Independent Phase D control-transfer review found that 32-bit near RET (C3 and C2) used `fetch_u8(return_address)` to validate the popped target before committing EIP. This performed a page-table access too early and differed from the existing 16-bit RET path and the shared `validate_code_offset` contract.
- Replaced the target-byte prefetch in both 32-bit near RET forms with CS-limit-only `validate_code_offset`. The popped return address and any C2 immediate stack adjustment now commit after segment-limit validation; a non-present target page faults on the subsequent instruction fetch, not during RET.
- Added source regression `near_ret_defers_target_page_fault_until_after_return_state_commits`, covering C3 and C2 with a readable return stack and a valid-CS target on a non-present page. It expects EIP/ESP to commit, then #PF(0) with CR2 at the target on the next step.
- This is source-only. The regression, page-table fixture and changed paths have not been compiled or executed. No Cargo fmt/test/build, runtime probe, differential verification or CI was run.
- Phase D remains 82% source-only pending broader control-transfer audit and eventual validation; Phase C remains 90%. Validation remains 0%; Phase E 0%; Phase F 0%.


## 2026-12-24 continuation — RETF descriptor-class / presence precedence

- Continued the far-return validation audit and found `execute_far_return` checked the target descriptor's P bit before checking whether it was an executable code descriptor.
- This reverses selector-validation precedence for a collision case: a not-present data descriptor used as RETF's CS target must fail the descriptor-class check with #GP(selector), rather than #NP(selector). RETF target validation requires a code segment before checking presence.
- Reordered the checks: descriptor must first be a code segment (#GP otherwise), then its present bit is checked (#NP).
- Added `far_return_non_code_descriptor_fault_precedes_not_present`, using a non-present data descriptor as the return CS and asserting #GP(0x10), with ESP and EIP unchanged.
- Source-only; regression uncompiled/unexecuted. No Cargo fmt/test/build, runtime or differential validation was run.
- This is a narrow far-return ordering correction, not closure of the IRET/far-return audit. Outer SS validation, descriptor accessed-bit write timing, IRET selector/flags precedence, and VM86 return frame behavior remain open.
- Keep Phase C/D validation at 0%; do not mark either phase complete.


## 2026-12-24 continuation — immediate far CALL/JMP operand cursors use architectural code-offset advancement

- Continued the near/far control-transfer audit and found the immediate far CALL/JMP (9A/EA) decoder used raw `next + 2/4/6` arithmetic to locate the selector and instruction end.
- Replaced those additions with `advance_code_offset`, which applies 16-bit IP wrapping in VM86 and 32-bit EIP modular arithmetic in protected mode. This also avoids debug-overflow behaviour at the 32-bit EIP boundary.
- Added `vm86_code_offset_advance_wraps_at_sixteen_bits` to cover 16-bit cursor wrap and modular distance.
- Source-only and uncompiled/unexecuted. No Cargo fmt/test/build, runtime probe, differential verification or CI was run. The far-transfer boundary itself still needs an integration regression and validation.
- Phase D remains 82% source-only; Phase C 90%; validation 0%; Phase E 0%; Phase F 0%.


## 2026-12-24 continuation — IRET descriptor-class / presence precedence

- The RETF audit exposed the same ordering defect in both ordinary 16-bit and 32-bit IRET paths: they checked descriptor P before confirming that the selector names an executable code descriptor.
- Corrected both paths to validate descriptor class first (#GP(selector) for data/system descriptors), then presence (#NP(selector) for a valid but not-present code descriptor). This also explicitly rejects system descriptors as return CS targets.
- Added `iret_descriptor_class_fault_precedes_not_present_for_16_and_32_bit_frames`, exercising 16-bit and 32-bit IRET frames with a non-present data descriptor in the return CS slot. Both expect #GP(0x10) and unchanged ESP/EIP.
- Source-only; test uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI.
- Remaining IRET audit: privilege/DPL collision ordering, target EIP limit ordering vs outer SS reads, VM86 16/32-bit frame semantics, flags privilege mask and descriptor accessed-bit side effects. Keep Phase C/D validation at 0%.


## 2026-12-24 continuation — enforce outer-SS validation order without shared-helper side effects

- Follow-up source inspection caught an important flaw in the first implementation of the Table 6-3 ordering correction: the shared `validate_segment_load` helper itself checks P before descriptor type. Merely moving that call before the explicit P check did not actually change the observed precedence.
- Replaced that attempted ordering with two narrowly scoped helpers:
  - `validate_stack_segment_type`: non-null selector, segment descriptor, writable data type; no P or DPL/RPL check.
  - `validate_stack_segment_privilege`: DPL and RPL must equal the return CPL.
- RETF, 16-bit IRET and 32-bit IRET outer-stack paths now perform the Table 6-3 order explicitly: type -> P (#SS if absent) -> privilege. The existing generic segment-load helper remains unchanged for unrelated instructions.
- Added `far_return_outer_ss_type_fault_precedes_not_present` and `iret_outer_ss_type_fault_precedes_not_present_for_16_and_32_bit_frames`; these use a non-present executable descriptor in the SS slot and expect #GP(selector) before #SS, while preserving ESP/EIP.
- This replaces the previous attempted correction in this session. The source is now split so the ordering is real, not merely apparent from call order.
- Source-only; tests uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase A/B source completion claims remain unvalidated; Phase C 90%, Phase D 82%, Phase E/F 0%, validation 0%.
- Next: add the complementary simultaneous-invalid SS privilege-vs-presence collision (#SS should win for a not-present writable data descriptor whose DPL/RPL are also wrong), and descriptor-table-limit vs type/presence collision tests. Then review descriptor accessed-bit update timing and flags restoration.


### Follow-up regression coverage — outer SS presence precedes DPL/RPL

- Added the complementary collision tests for the Table 6-3 SS ordering:
  - `far_return_outer_ss_presence_fault_precedes_privilege_fault`
  - `iret_outer_ss_presence_fault_precedes_privilege_for_16_and_32_bit_frames`
- The candidate outer SS is a writable data descriptor with P=0 and DPL=2, while the saved SS selector has RPL=3 and the return CPL is 3. The descriptor type is valid, but both presence and privilege checks fail. Expected result is #SS(selector), proving the P check precedes the DPL/RPL check.
- These complement the prior not-present executable-SS tests, which expect #GP for type before presence. Together the tests encode type -> presence -> privilege.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C/D percentages unchanged; validation remains 0%.


## 2026-12-24 continuation — conforming-code interlevel return CPL

- The far-return review of Intel 80386 Table 6-3 found a separate conforming-code issue. The table permits a conforming return code descriptor when DPL <= the return CS selector's RPL. The previous implementation instead required RPL == old CPL and retained old CPL, which rejected a valid interlevel return to a conforming code segment.
- Updated RETF: for conforming code, require return RPL >= old CPL and descriptor DPL <= return RPL; the resulting CPL is the return selector RPL. Nonconforming code retains DPL == RPL. This permits a CPL0 -> CPL3 return into conforming code with DPL2, while executing at CPL3.
- Updated both 16-bit and 32-bit IRET code-segment privilege checks to permit a conforming return descriptor whose DPL <= the return selector RPL; the IRET frame's selector RPL determines the restored CPL. This is consistent with the 80386 system software guide's statement that conforming procedures run at the privilege level of the task invoking them.
- Added `far_return_to_outer_conforming_code_uses_return_selector_rpl_as_cpl` and `iret_to_outer_conforming_code_uses_return_selector_rpl_as_cpl`; the latter covers both 16-bit and 32-bit IRET frames. Fixtures use conforming readable code DPL2, return CS RPL3 and writable SS DPL3.
- References: Intel 80386 Programmer's Reference Manual, §6.3.4.2 / Table 6-3 (https://www.bitsavers.org/components/intel/80386/230985-001_80386_Programmers_Reference_Manual_1986.pdf); Intel 80386 System Software Writer's Guide, §3.2.2, conforming handlers (https://www.bitsavers.org/components/intel/80386/231499-001_80386_System_Software_Writers_Guide_1987.pdf).
- Source-only; tests uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase A/B source implementation 100% (validation deferred), Phase C 90%, Phase D 82%, Phase E/F 0%; validation 0%.
- Remaining: verify the full interlevel return table order and accessed-bit effects, confirm IRET conforming-code privilege behaviour against the original IRET pseudocode/errata, then finish VM86 and EFLAGS semantics. Do not infer completion from these focused fixes.


### Verification follow-up — ensure RETF conforming-return hunk is present

A final source-vs-handoff cross-check caught that the prior commit included the 16/32-bit IRET conforming-return change but did not include the corresponding RETF source hunk or its regression, despite the preceding note describing both. This continuation now applies the RETF CPL/RPL correction and adds `far_return_to_outer_conforming_code_uses_return_selector_rpl_as_cpl`. The IRET correction and its test remain present. Both source paths are now included in the next commit; this is a textual check, not a test result.


## 2026-12-24 continuation — make the outer-SS validation-order fix real in the current source

- Reopened the current branch source instead of relying on the previous handoff claim. The RETF and 16/32-bit IRET outer-SS paths still had the old sequence: P check before the generic `validate_segment_load` helper. That helper also checks P before type, so the prior claimed type -> presence -> privilege correction was not actually present in the source at HEAD.
- Corrected the source now by introducing two explicit helpers:
  - `validate_stack_segment_type`: non-null selector, system-vs-segment descriptor class, writable data type.
  - `validate_stack_segment_privilege`: SS DPL and selector RPL must both equal the return CPL.
- RETF, 16-bit IRET and 32-bit IRET now explicitly execute type -> presence -> privilege. The existing generic helper remains unchanged for unrelated segment loads.
- Existing source regressions are retained:
  - `far_return_outer_ss_type_fault_precedes_not_present`
  - `far_return_outer_ss_presence_fault_precedes_privilege_fault`
  - `iret_outer_ss_type_fault_precedes_not_present_for_16_and_32_bit_frames`
  - `iret_outer_ss_presence_fault_precedes_privilege_for_16_and_32_bit_frames`
- This is a correction to the prior handoff/status assertion: do not treat the outer-SS ordering fix as implemented until this commit containing the actual helpers and reordered source is on the branch.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C/D validation remains 0%; phase estimates remain C 90% and D 82% pending broader audit and eventual validation.
- Next: audit IRET flag masks and VM86 return transitions against 80386 pseudocode, and verify descriptor accessed-bit update ordering for RETF/IRET. Do not change the user's test deferral without explicit authorization.


## 2026-12-24 continuation — distinguish RETF and IRET outer-return validation order

- Rechecked the implementation against the actual 80386 instruction pseudocode rather than carrying the RETF Table 6-3 sequence over to IRET. The two instructions have related but not identical outer-stack checks.
- **RETF:** Intel 80386 §6.3.4.2 / Table 6-3 orders the outer SS checks as selector non-null and in-table, writable data type, present (#SS), then saved SS DPL/RPL equality with saved CS RPL. The RETF helper path remains type -> presence -> privilege.
- **IRET:** Intel 80386 IRET pseudocode orders outer SS checks as selector non-null and in-table, SS selector RPL equals return-CS selector RPL, writable-data type, SS DPL equals return-CS selector RPL, then SS presence. A not-present SS in this IRET path raises #NP(selector), not #SS. Split the IRET checks into selector-RPL, type, DPL and presence steps; do not use the RETF helper's combined privilege check.
- IRET's return-CS descriptor checks also require class, then privilege (nonconforming DPL == return CS RPL; conforming DPL <= return CS RPL), then presence. Reordered both 16-bit and 32-bit paths accordingly.
- IRET outer-level ordering validates the candidate outer SS descriptor before checking the return IP/EIP against the target CS limit. Moved the target limit check after the outer SS validation in both operand-size paths.
- Replaced the earlier misleading IRET regression that expected SS presence to beat privilege. New source regressions cover:
  - SS selector RPL mismatch before descriptor type;
  - SS type fault before #NP;
  - SS DPL mismatch before #NP;
  - valid writable SS with P=0 produces #NP;
  - return-CS DPL mismatch before #NP;
  - outer SS descriptor fault before invalid target IP limit;
  - each applicable matrix runs 16-bit and 32-bit IRET.
- The previous handoff statement that IRET used RETF's type -> presence -> privilege ordering was incorrect. The latest source and this note supersede it. RETF still uses its own Table 6-3 order.
- References: Intel 80386 Programmer's Reference Manual IRET operation, lines 123-205 (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/IRET.htm); §6.3.4.2 / Table 6-3 for RETF (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/s06_03.htm).
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%. This work does not close IRET/RETF semantics.
- Next: review IRET EFLAGS privilege masks, RF/VM/NT behavior and VM86 frame edge cases; then audit descriptor accessed-bit update order and stack-page-fault partial commits.


## 2026-12-24 continuation — VM86 IRET dispatch and NT semantics

- The 80386 EFLAGS description states that NT is a protected-mode task-nesting flag; VM86 IRET is instead IOPL-sensitive and uses the 8086-style stack return when IOPL=3.
- The opcode dispatch previously checked NT before checking VM. If a VM86 context had NT set, it incorrectly entered `task_return_iret` rather than the VM86 IRET path.
- Changed dispatch so NT selects task return only when VM=0. VM86 mode continues through its IOPL check and 16/32-bit stack-frame return regardless of the NT bit.
- Extended `vm86_mode_iret_restores_ip_cs_flags_at_iopl_three` to start with both VM and NT set, and verify the 16-bit VM86 IRET completes normally and restores NT from the popped FLAGS image.
- Reference: Intel 80386 DX datasheet, EFLAGS NT description says NT applies to protected mode and IRET uses it to choose inter-task vs intra-task return; VM86-sensitive IRET behavior is described in the 80386 Programmer's Reference Manual §15.4 (https://pdos.csail.mit.edu/6.1810/2017/readings/i386/s15_04.htm).
- Source-only; test uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Current IRET audit still open: verify flags masks against original 80386 rules, check VM86 32-bit frame and segment-cache side effects, and validate descriptor accessed-bit write ordering and partial commits.


## 2026-12-24 continuation — IRET flags matrix and VM86 32-bit return coverage

- Audited `restore_iret_flags` directly. Its intended 80386 rules are:
  - IRET with 32-bit operand size restores the supplied EFLAGS image, except IOPL is retained from current EFLAGS when current CPL is nonzero.
  - IF is retained from current EFLAGS when current CPL exceeds current IOPL; otherwise IF is restored from the frame.
  - The fixed EFLAGS bit 1 remains set.
  - A 16-bit IRET restores only FLAGS[15:0], retains the old upper EFLAGS half, and clears RF.
- Added `iret_flags_restore_respects_cpl_iopl_operand_size_and_rf`, a direct matrix over CPL0, CPL1 at IOPL1, CPL3 above IOPL1, and 16-bit operand size. It checks IOPL, IF, RF, VM/high-half preservation and ordinary writable flags.
- Added `vm86_32_bit_iret_restores_eip_cs_eflags_and_keeps_vm86_mode`. It executes an operand-size-overridden IRET in VM86 and checks 32-bit EIP/ESP frame consumption, CS real-mode base, VM retention, NT restoration, and IOPL=3/IF behavior.
- This extends the earlier VM86+NT dispatch regression to both default 16-bit and 32-bit operand-size paths.
- No implementation change to the flags helper was justified by this pass; the new tests make its existing privilege-mask contract explicit. Do not treat that as hardware validation until the tests are run and compared.
- Descriptor accessed-bit write ordering and page-fault partial commits remain open. The current outer IRET code validates candidate descriptors before setting accessed bits, then writes the outer SS accessed bit before the CS accessed bit. This order needs a focused fault-injection test and manual confirmation before changing it.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Next: audit IRET descriptor-table read faults and accessed-bit write failures; then check RETF and IRET target limit vs stack page fault ordering and ensure no descriptor/state partial commit violates the 80386 sequence.


## 2026-12-24 continuation — corrected 16-bit IRET RF preservation

- The new flags matrix prompted a manual check of the Intel 80386 IRET operation and RF documentation. The 16-bit form writes FLAGS[15:0], not the upper half of EFLAGS. RF is bit 16, so it must remain unchanged; clearing RF was an implementation error.
- Corrected `restore_iret_flags` 16-bit path from `(current & 0xffff_0000 & !(1 << 16)) | (popped & 0xffff)` to `(current & 0xffff_0000) | (popped & 0xffff)`.
- Updated `iret_flags_restore_respects_cpl_iopl_operand_size_and_rf` to require RF and the entire upper half to remain unchanged for 16-bit IRET. The 32-bit case continues to restore RF from the stack image.
- Evidence: Intel 80386 IRET operation distinguishes 32-bit EFLAGS pop from 16-bit FLAGS pop; Intel manual §12.3.1.2 explicitly notes a 16-bit IRET does not affect RF. References: https://read.seas.harvard.edu/~kohler/class/aosref/i386/IRET.htm and https://pdos.csail.mit.edu/6.828/2018/readings/i386/s12_03.htm.
- This supersedes the earlier note claiming that 16-bit IRET clears RF. That prior assertion was wrong.
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.


## 2026-12-24 continuation — RETF operand-sized frame layout and outer-return ordering

- Audited RETF against the 80386 RET operation pseudocode and Table 6-3. Found a structural layout bug independent of the outstanding SS-fault precedence ambiguity:
  - A 32-bit far-return frame uses an operand-sized (4-byte) slot for CS, although only the low selector word is consumed. The implementation had treated CS as a 2-byte slot, making the same-level stack increment 6 instead of 8 bytes and placing saved outer ESP:SS two bytes too early.
  - RET imm16 places the saved outer ESP:SS pair after the caller parameter block. The implementation ignored the immediate when locating the pair.
  - The outer privilege return checks the full frame range (16+N bytes for 32-bit operand size; 8+N for 16-bit) before examining the return CS descriptor. The implementation had validated the CS descriptor and target IP before checking the full outer stack range and SS descriptor.
- Reworked `execute_far_return`:
  - Base return frame is now `width * 2` (EIP/IP slot plus operand-sized CS slot).
  - Same-level ESP adjustment consumes the full operand-sized CS slot.
  - Added `check_stack_read_limits` to check the complete upward-growing outer frame against SS limits without walking pages or reading unused parameter bytes.
  - Outer ESP:SS pair offset is now `width * 2 + immediate`; saved ESP/SS slots each use the effective operand width.
  - 16-bit outer RETF loads SP while preserving ESP[31:16], then applies the immediate adjustment using the destination stack's address-size semantics.
  - Return IP/EIP limit validation now occurs after outer SS descriptor validation. Accessed-bit writes remain deferred until all descriptor and target-offset checks have succeeded.
- Updated existing 32-bit outer-return fixtures to place saved ESP at +8 and SS at +12; RETF 4 places the pair at +12 and +16. 16-bit no-immediate layout remains +4/+6.
- Added source regressions:
  - `far_return_same_level_32_bit_operand_consumes_full_cs_slot`
  - `far_return_16_bit_outer_immediate_skips_parameters_before_saved_stack_pair`
  - `far_return_outer_frame_stack_limit_fault_precedes_return_cs_descriptor_fault`
  - Existing 32-bit immediate, conforming-code, SS type/presence and context-preservation tests updated to the corrected frame layout.
- Important unresolved documentation conflict: RET operation pseudocode and Table 6-3 do not state identical SS/CS validation order or identical absent-SS exception labels. This change preserves the existing Table 6-3-based RETF SS behavior (type -> presence/#SS -> privilege) and class -> presence -> privilege for the return CS. Do not silently claim that every simultaneous-invalid RETF precedence case is settled; a dedicated source-hierarchy decision and collision tests are still required.
- References: Intel 80386 RET operation pseudocode (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/RET.htm); §6.3.4.2 and Table 6-3 (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/s06_03.htm).
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Next: verify RETF stack-frame/page-fault precedence with controlled page tables; resolve RET opcode pseudocode vs Table 6-3 SS fault-order conflict; then audit descriptor accessed-bit writes and VM86 far-return path.


## 2026-12-24 continuation — VM86 far RET stack consumption

- Audited the separate VM86 branch in the RETF opcode dispatch. It used `pop16_mapped`/`pop32_mapped` to mutate ESP for IP and CS, then applied another `width + 2 + immediate` adjustment. This double-consumed the return frame (the 16-bit path advanced twice the required base size; the 32-bit path also consumed an undersized CS slot and then adjusted again).
- The VM86 branch also read CS with a 16-bit pop even for 32-bit operand size, despite the 80386 RET operation specifying a full operand-sized CS stack slot with only the low selector bits used.
- Reworked VM86 RETF to read the complete operand-sized IP:CS frame without mutating ESP, validate/read it as one stack frame, compute the final ESP once as `old_esp + 2*operand_width + immediate` using the active VM86 stack's address-size behavior, then commit CS: EIP:ESP.
- Removed the protected-mode code-segment limit check from VM86 far RET. The 80386 RET operation treats real/VM86 far RET as a direct segment:offset load; an out-of-range 32-bit EIP is not a protected-mode descriptor-validation fault during RETF itself and is left for the subsequent instruction fetch to handle.
- Existing `vm86_far_call_and_return_use_real_mode_segment_values` is retained; its 16-bit call/return round-trip now exercises the single-commit stack adjustment.
- Added:
  - `vm86_32_bit_far_return_consumes_operand_sized_cs_slot_and_immediate`
  - `vm86_32_bit_far_return_loads_eip_without_protected_limit_check`
- References: Intel 80386 RET operation, real/VM86 branch and operand-size-specific CS pop (https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/RET.htm).
- Source-only, uncompiled/unexecuted. No Cargo fmt/test/build/runtime/differential/CI. Phase C remains 90% source-only; Phase D 82% source-only; validation 0%.
- Next: audit VM86 RET stack read fault atomicity, then run the deferred tests only when explicitly authorized. Continue resolving RETF operation-pseudocode vs Table 6-3 precedence conflict before declaring return semantics complete.


## 2026-12-24 continuation — VM86 RETF page-fault atomicity coverage

- Added `vm86_far_return_second_slot_page_fault_preserves_original_esp`.
- The fixture places the first 32-bit EIP slot at the end of a 16-bit VM86 stack window and leaves the wrapped CS slot's backing page unmapped. The intended outcome is a page fault while reading the second operand-sized slot, with original ESP/EIP unchanged.
- This specifically protects the new VM86 RETF implementation's read-then-commit behavior against a future regression to sequential POP operations.
- Source-only, uncompiled/unexecuted; expected fault fixture still needs runtime confirmation. No Cargo fmt/test/build/runtime/differential/CI.


## 2026-12-24 continuation — final VM86 RETF read/commit audit

- Added a page-fault atomicity regression for the VM86 far-return path. It places the first operand-sized slot at the end of a 16-bit stack window and makes the wrapped CS slot unmapped; expected behavior is a page fault with ESP/EIP unchanged.
- The new VM86 path now obtains both IP/EIP and the full operand-sized CS slot through `read_stack_frame`, computes the final stack pointer only after target state is prepared, and commits ESP once. The test is specifically intended to catch a future reintroduction of incremental POP side effects.
- Note: the test's page mapping and expected CR2/error code are source-fixture assumptions until Cargo tests run. Do not report it as passing.
- VM86 far CALL still has a separate target-offset validation path; compare its real/VM86 semantics with the RET behavior in a later pass rather than assuming they share the same protected-mode checks.


## 2026-12-24 — Phase C/D source-audit freeze checkpoint

### Checkpoint decision

The current source-only audit pass is frozen at this commit. Do not continue adding speculative CPU changes before the deferred validation pass. This is an implementation/audit checkpoint, **not** a claim that Phase C/D are architecturally complete or validated.

### Final RETF audit findings and corrections

The Intel 80386 RET operation pseudocode (1986 Programmer's Reference Manual, RET entry, printed pp. 378–380; online PDF lines 11909–12040) was compared directly with `execute_far_return`. The operation pseudocode is more specific than the prose summary/Table 6-3, and the two contain some precedence/exception-label differences. Current code follows the explicit operation sequence for descriptor ordering, while retaining the Table 6-3-style #SS mapping for a not-present outer SS pending resolution of the manual's #SF/#NP discrepancy.

- Return CS descriptor: validate descriptor class, then DPL/privilege, then presence. The earlier implementation checked presence before DPL; this hid #GP behind #NP when both were invalid. Reordered.
- Outer SS descriptor: validate selector RPL against return-CS RPL, then writable-data type, then descriptor DPL, then presence. The earlier implementation checked type, presence, then combined privilege, which was not the operation pseudocode order. Split the existing validation helpers into explicit steps.
- Added `far_return_code_dpl_fault_precedes_not_present` and `far_return_outer_ss_selector_rpl_is_checked_before_descriptor_type`; renamed/updated the SS DPL-vs-presence regression to reflect the corrected order.
- **Known Intel manual conflict:** RET operation pseudocode says a not-present outer SS raises #NP; Table 6-3 labels SS-not-present as Stack Fault (#SF). The runtime currently emits `GuestFault::StackSegment` (#SS), consistent with Table 6-3 and existing behavior. Do not silently change this until the project chooses and documents a hardware-evidence policy. This is an explicit unresolved acceptance item.
- RET imm16 locates the saved outer ESP:SS pair after the immediate parameter block, but the immediate does **not** get added to the saved outer ESP. It advances the current/inner stack to locate the pair; then the saved outer ESP is restored exactly. Removed the incorrect `new_esp + extra` behavior and updated both 16-bit and 32-bit outer-return tests. The earlier handoff/test name claiming the saved outer ESP was adjusted was incorrect and is superseded.
- The protected RETF frame layout remains operand-sized: IP/EIP slot plus operand-sized CS slot (4+4 bytes for 32-bit, 2+2 for 16-bit). 32-bit CS high word is discarded. The outer pair follows that base frame plus immediate bytes.
- Full outer frame segment-limit preflight remains non-paging and non-writing; actual saved ESP:SS reads occur after descriptor/selector order reaches that point. Descriptor accessed-bit writes remain deferred until the CS target limit check succeeds.

### Final VM86 far CALL/RETF audit findings

- Intel RET and CALL operation entries branch directly to real/VM86 CS:EIP loads; protected-mode descriptor-limit checks do not apply to those paths.
- VM86 far RET was changed in the previous checkpoint to read operand-sized IP:CS slots without incremental POP side effects, then commit ESP once. The 32-bit CS slot is four bytes and its upper half is discarded. An out-of-range 32-bit EIP is loaded directly; the next instruction fetch handles it.
- The VM86 far CALL path still called `validate_code_offset`, incorrectly applying a protected-mode-style 64 KiB segment limit. Removed that check so VM86 far CALL directly loads CS:EIP, matching the RET path and the manual's real/VM86 operation branch.
- Added `vm86_32_bit_far_call_loads_eip_without_protected_limit_check`; its target EIP is 0x10000 and the target linear page is mapped in the fixture. Its expected stack memory offsets were corrected to SS base + 0xF8/+0xFC. This test is still source-only.

### Source regressions in the frozen checkpoint

Recent return-path coverage includes:
- `iret_flags_restore_respects_cpl_iopl_operand_size_and_rf`
- `vm86_32_bit_iret_restores_eip_cs_eflags_and_keeps_vm86_mode`
- `far_return_same_level_32_bit_operand_consumes_full_cs_slot`
- `far_return_16_bit_outer_immediate_skips_parameters_before_saved_stack_pair`
- `far_return_outer_frame_stack_limit_fault_precedes_return_cs_descriptor_fault`
- `far_return_code_dpl_fault_precedes_not_present`
- `far_return_outer_ss_selector_rpl_is_checked_before_descriptor_type`
- `far_return_outer_ss_dpl_fault_precedes_not_present`
- `far_return_to_outer_privilege_restores_saved_stack_without_adjusting_it`
- `vm86_32_bit_far_return_consumes_operand_sized_cs_slot_and_immediate`
- `vm86_32_bit_far_return_loads_eip_without_protected_limit_check`
- `vm86_far_return_second_slot_page_fault_preserves_original_esp`
- `vm86_32_bit_far_call_loads_eip_without_protected_limit_check`

All above are source regressions only. None have been compiled or executed.

### Remaining explicit audit/acceptance items

1. Resolve RETF not-present outer SS exception-label conflict (#NP in operation pseudocode vs #SF in Table 6-3); retain current #SS until an evidence-based decision is made.
2. Inject faults into descriptor accessed-bit writes. Establish whether SS-before-CS accessed-bit writes can leave a partial memory side effect and whether that ordering matches 80386 behavior.
3. Verify page-fault precedence/partial commits while reading saved outer stack slots and GDT/LDT descriptors, including cross-page descriptor reads and writes.
4. Revisit IRET EFLAGS masks, VM86 16/32-bit frames, and descriptor accessed-bit sequencing after tests expose fixture/runtime behavior.
5. Revisit VM86 far CALL stack-write atomicity and the newly added >64 KiB EIP regression.
6. Retain the unresolved 16-bit TSS upper-GPR-half behavior: current 0xffff fill is emulator policy, not proven deterministic hardware state.
7. Revisit task-gate simultaneous-invalid conditions and incoming task TSS/LDT page-fault context after the return-path suite.
8. Complete the remaining exception-return EIP, EXT/IDT error-code, privilege-stack, VM86-frame and triple-fault review.
9. Validate every new test fixture. Some may need correction once compiled; do not assume test names or assertions prove correctness.

### Frozen progress (honest estimates)

| Phase | Source implementation estimate | Validation | Product proof |
|---|---:|---:|---:|
| A — Task switching | 100% | 0% | — |
| B — Paging | 100% | 0% | — |
| C — Exceptions / interrupts | 90% | 0% | — |
| D — CPU instructions | 85% | 0% | — |
| E — Differential verification | 0% | 0% | — |
| F — Retail gameplay | 0% | 0% | 0% |

These percentages are planning estimates, not measured coverage. A/B source estimates do not imply validation. Phase C/D are not cleared for release or gameplay.

### Validation gate / next session

- Implementation is frozen here to preserve a stable validation target.
- Do not run `cargo fmt`, `cargo test`, `cargo build`, runtime probes, differential verification or CI until the user explicitly starts the validation phase and supplies/authorizes the planned free DeepSeek run.
- First validation pass should be diagnostic-only: `cargo fmt --check`, `cargo test`, `cargo build`; capture exact failures, do not let the agent rewrite files autonomously. Review each finding before changing source.
- Preserve branch `runtime/v0-bootstrap`; never touch `main`; never reset/rebase/force-push/discard user work; every commit message ends `[skip ci]`; no CI before 2027-01-01.
- Latest checkpoint is intended to be the clean handoff point. Start the next session by reading all handoff files and this freeze section, then verify remote HEAD before any work.
- Separate MFC42 `_EH_prolog` research remains unresolved and is not changed by this CPU audit checkpoint.


## 2026-12-24 validation continuation — after DeepSeek quota exhaustion

### Repository checkpoint

- Branch: `runtime/v0-bootstrap`.
- Parent checkpoint at start of this continuation: `c0b8761b76dd69c320db40c80a9db30a4d5c65e9` (commit message: `some incomplete`). This user-created commit contains the large CPU source/test-module cleanup and paging fixture corrections. Do not rewrite or amend it.
- The working tree represented by the remote branch was inspected directly. No changes were made to `main`.

### Validation evidence carried forward from the user's DeepSeek run

- `cargo build --message-format short`: exit 0 (production build succeeds).
- `cargo test paging::tests`: 11 passed, 0 failed after the large-page fixture corrections.
- `cargo test --no-fail-fast`: last recorded full run was 477 passed, 153 failed (630 total); failures were in CPU tests. This count predates the raw-fault test-harness corrections below and must not be presented as the current post-edit result.
- `cargo fmt --check`: still failing at the last recorded run; formatting has not been applied.
- No CI was triggered. No retail runtime or differential verification was performed.

### Source-level correction in this continuation

Several tests were asserting `pending_guest_fault` after calling `Cpu::step`. That API intentionally consumes the pending fault and attempts architectural exception delivery through the guest IDT, so it is the wrong entry point for tests whose purpose is to inspect the raw fault produced by one instruction. Changed the following tests to use `step_inner_unchecked` and retain assertions on the typed pending fault and unchanged EIP:

- `aam_zero_radix_raises_guest_divide_error`
- `bound_register_operand_and_arpl_real_mode_raise_invalid_opcode`
- `decoder_rejects_fifteen_prefix_bytes_without_an_opcode`
- `protected_mode_use16_rejects_sixteenth_instruction_byte_past_ffff`
- `x87_instruction_raises_nm_when_cr0_ts_is_set`
- `x87_instruction_raises_nm_when_cr0_em_is_set`

The AAM and BOUND/ARPL tests now assert the actual initialized entrypoint EIP (`mapped.entrypoint_va`) rather than zero. The x87 tests assert the typed `DeviceNotAvailable` fault instead of depending on an error string produced by exception-delivery failure. These are test-harness corrections, not a claim that the corresponding CPU behavior has passed validation.

**Important:** these six test changes have not been compiled or executed in this continuation. No `cargo fmt`, `cargo test`, or `cargo build` was run after them. The last measured full-suite result remains 477/630, 153 failures.

### Remaining work / next actions

1. Obtain a local checkout/build environment and rerun `cargo fmt --check`, `cargo build`, and the full `cargo test --no-fail-fast` suite. Do not infer post-edit test counts.
2. Triage remaining CPU failures in groups: bounded guest-memory/stack fixtures, stale EIP expectations, descriptor/task-switch fault precedence, x87 state/operand handling, VM86 and control-register instructions.
3. Fix only failures whose root cause is established. Keep production memory bounds and architectural fault behavior intact; do not weaken tests to force green results.
4. Run targeted tests after each repair batch, then the full suite. Keep exact command output, exit codes, warnings and failing test names in the handoff.
5. Resolve the previously listed Intel 80386 acceptance items (RETF not-present outer SS #NP/#SF documentation conflict, accessed-bit write partial effects, descriptor/page-fault ordering, 16-bit TSS upper-GPR policy, task-gate collision precedence, IRET/VM86 and triple-fault paths).
6. Update this handoff after each meaningful session. All new commits must end in `[skip ci]`; never touch `main`; no CI before 2027-01-01; no reset/rebase/force-push/discard of user changes.

### Progress snapshot (not release readiness)

| Area | Implementation estimate | Validation evidence |
|---|---:|---|
| A — task switching | 100% source | Not fully validated; full suite still has failures |
| B — paging | 100% source | 11/11 paging tests passed in the recorded targeted run |
| C — exceptions/interrupts | 90% source | Not validated; full suite still has failures |
| D — CPU instructions | 82% source | Not validated; full suite still has failures |
| E — independent differential verification | 0% | Not started |
| F — retail menu/gameplay proof | 0% | Not achieved |
| Build | — | Last recorded build passed |
| Formatting | — | Last recorded `cargo fmt --check` failed |
| Full test suite | — | Last recorded 477 passed / 153 failed, before the six test-harness edits |

These are scope estimates, not measured correctness. Do not label Phase C/D complete, and do not treat a successful build or paging-only test run as proof of gameplay readiness.


## 2026-12-24 continuation — stale linear-EIP assertions

A second fixture-only batch corrected 12 tests that still expected instruction-relative offsets in `CpuState::eip`, even though the default test image starts at `mapped.entrypoint_va == 0x0040_1000` and the initial flat CS base is zero. The implementation's EIP is therefore the linear guest offset/VA in these fixtures, not a zero-based byte count. Updated only the final EIP assertions to `mapped.entrypoint_va + instruction_length` in:

- `arpl_raises_destination_rpl_only_when_source_is_higher`
- `accumulator_sign_extension_instructions_cover_16_and_32_bit_forms`
- `bit_test_and_modify_register_forms_set_only_carry`
- `bsf_bsr_find_bit_indices_and_preserve_destination_on_zero`
- `decimal_adjust_instructions_update_accumulator_and_documented_flags`
- `legacy_segment_push_pop_supports_operand_size_and_ss_load`
- `push_pop_fs_gs_honor_operand_size_and_restore_stack`
- `pusha_popa_round_trip_16_and_32_bit_register_sets`
- `sahf_lahf_transfer_only_documented_status_flags`
- `setcc_covers_all_conditions_and_preserves_eflags`
- `segment_override_prefix_is_ignored_by_nop`
- `ff_push_rm_uses_operand_width_and_stack_helpers`

This does not alter production CPU code. These fixture corrections have not been compiled or executed; do not subtract them from the recorded 153 failures until a fresh full test run confirms the result. Continue checking each EIP assertion individually where tests deliberately install a nonzero CS base or explicitly exercise VM86/USE16 semantics.


## 2026-12-24 continuation — LAR access-rights result layout

- The validation failure in `lar_lsl_load_access_rights_and_effective_limit_from_gdt` exposed a production bug, not a stale fixture. The test expects the 32-bit LAR result mask `00FxFF00h`, as specified by the 80386 PRM: descriptor access byte in bits 8–15, descriptor AVL/L/D-B/G flags in bits 20–23, and bits 19–16 undefined. The implementation had shifted the descriptor flag nibble into bits 16–19.
- Corrected the LAR result assembly to shift `descriptor.flags & 0x0f` by 20. The existing LAR/LSL regression checks the resulting value and the LSL limit separately; no production behavior outside LAR result formatting was changed.
- Evidence: Intel 80386 Programmer's Reference Manual §6.3, LAR description says the second descriptor doubleword is masked by `00FxFF00h` (https://css.csail.mit.edu/6.858/2012/readings/i386.pdf#page=124; https://www.ardent-tool.com/CPU/docs/Intel/386/manuals/prref386/LAR.htm). The modern Intel instruction reference explicitly maps AVL/L/D-B/G to bits 20–23 (https://intel.github.io/SDM/instruction/LAR.html).
- This production correction is source-only in this session: it has not been compiled or tested. Do not mark the LAR regression as passing until a fresh targeted test run confirms it.


## 2026-12-24 continuation — MOVSX 16-bit destination assertion

- The recorded failure in `movzx_and_movsx_extend_byte_and_word_operands` was a malformed test assertion, not a production MOVSX defect. The instruction is `66 0F BF C2` (`MOVSX AX, DX`): it sign-extends the 16-bit source into a 16-bit destination, then writes AX while preserving EAX[31:16]. The test masked EAX with `0xffff` but compared that 16-bit result against `0xffff8001`, which can never be correct.
- Corrected the assertion to check the complete EAX value `0xffff8001`, which verifies that the upper half remains preserved from the preceding 32-bit MOVSX/MOVZX sequence and the final 16-bit destination write does not clear it.
- This is a test-only correction and remains uncompiled/unexecuted. No test pass is claimed.


## 2026-12-24 continuation — reconcile duplicate LAR decode and regression expectations

- Re-read the current `runtime/src/cpu.rs` at the latest remote HEAD rather than relying only on the prior DeepSeek notes.
- Found two `0x02 | 0x03` LAR/LSL arms in the same `0F` secondary-opcode match. The first arm is the active implementation and correctly formats LAR as `(access << 8) | ((flags & 0x0f) << 20)`, while preserving descriptor-read page faults and handling the documented descriptor classes. The later duplicate arm was unreachable and retained stale, weaker logic. Removed only that duplicate arm; the earlier active implementation remains unchanged.
- Corrected `lar_lsl_load_access_rights_and_effective_limit` to expect `0x00c0_9200` for access byte `0x92` and descriptor flag nibble `0x0c` (AVL/L/D-B/G in bits 20–23). Also corrected its final EIP expectation to `mapped.entrypoint_va + 9`, consistent with the test image's `0x0040_1000` entrypoint and flat initial CS.
- This is a source/test-fixture correction based on direct inspection; it has **not** been compiled or executed in this session. Do not count the LAR test as passing or reduce the recorded 153 failures without a fresh test run.
- Validation status remains: last recorded full suite 477 passed / 153 failed before subsequent source/test edits; last recorded `cargo build` passed; last recorded `cargo fmt --check` failed; paging-only suite previously passed 11/11. These are historical measurements, not current post-edit results.
- Next: obtain a local checkout and run formatting/build/full tests; triage remaining failures from current output. Keep all architectural uncertainty explicit, do not weaken tests, and preserve `runtime/v0-bootstrap` / `[skip ci]` / no-CI-before-2027-01-01 restrictions.

## 2026-12-24 continuation — remove stale duplicate 0F opcode arms

- A wider source audit of the `0F` secondary-opcode dispatch found more duplicated top-level match arms left behind by earlier implementation edits. Later copies of BSWAP (`0xC8–0xCF`, two stale copies), SETcc (`0x90–0x9F`), LSS/LFS/LGS (`0xB2/0xB4/0xB5`), MOVZX/MOVSX (`0xB6/0xB7/0xBE/0xBF`) and BSF/BSR (`0xBC/0xBD`) were unreachable because an earlier arm already matched each opcode.
- Removed the six later duplicate blocks and retained the first active implementation for each opcode. The retained LSS/LFS/LGS path raises typed #UD for register operands and reads the full far pointer before destination commit; the retained MOVZX/MOVSX path handles byte/word source widths and operand-size destination writes; the retained BSF/BSR path preserves the destination on zero input. BSWAP and SETcc retained paths are equivalent to the removed copies.
- This is dispatch cleanup, not a claim of newly implemented instruction behavior: Rust's earlier match arms already shadowed the removed copies. It should eliminate unreachable-pattern noise for these cases, but no compiler run was performed to measure warning changes.
- Source-only and uncompiled/unexecuted. No `cargo fmt`, `cargo test`, `cargo build`, runtime probe, differential verification or CI. The last recorded full-suite measurement remains 477 passed / 153 failed before later edits.
- Next: validate this source on a local checkout, then continue with evidence-based test triage. Do not weaken architectural tests or memory bounds to force green results.

## 2026-12-24 continuation — correct x87 regression fixtures

- Audited the remaining named x87 failures against the current instruction encodings and the `FpuState` stack model. Six failures were explained by test-fixture/assertion defects rather than a demonstrated production x87 defect:
- `x87_fimul_dword_integer_uses_signed_memory_operand`: changed the FIMUL memory operand from `[EAX]` (which contained the IEEE-754 bits for 1.5 and was therefore interpreted as a huge signed integer) to `[EAX+4]`, where the fixture stores integer 4. Updated the expected instruction-end EIP for the one-byte-longer ModR/M+disp8 encoding.
- `x87_ffree_marks_selected_register_empty_without_moving_top`: after FFREE ST(1), logical depth is reduced, so `st_index(1)` correctly rejects index 1. The test now checks the freed physical tag slot directly using `(TOP + 1) & 7` instead of calling a depth-checked read helper.
- `x87_fucomp_sets_condition_codes_and_pops_once`: with pushes 5.0 then 2.0, ST(0)=2 and ST(1)=5. FUCOMP compares ST(0) against ST(1), so C0 must be set for less-than. Corrected the test's expected condition bits.
- `x87_fnsave_frstor_round_trip_restores_environment_tags_and_registers` and `x87_fnsave_frstor_support_16_bit_environment_layout`: swapped the DD /4 and DD /6 ModR/M bytes so the first instruction is FNSAVE and the second is FRSTOR. The previous fixtures encoded FRSTOR first, loading zero-initialized state before saving.
- `x87_fstp_page_fault_does_not_pop_the_source_register`: changed the test to call `step_inner_unchecked`, because it is asserting the raw #PF and atomic no-pop behavior. `Cpu::step` consumes the pending fault and attempts guest IDT delivery, so it is not a valid raw-fault inspection API.
- These are test-only corrections. No production x87 semantics were changed. The edits have not been compiled or executed; do not mark these tests as passing until targeted and full Cargo runs confirm them. The historical full-suite result remains 477 passed / 153 failed before these edits.
- Next: validate the corrected fixtures, then inspect remaining x87 state serialization and task/descriptor/privilege failures from fresh test output rather than guessing.

## 2026-12-24 continuation — correct DC FCOMP comparison fixture

- Corrected `x87_dc_fcomp_compares_st0_with_sti_and_pops_once`: FCOMP compares ST(0) against its source operand and then pops ST(0). The old fixture pushed 2 then 3, making ST(0)=3 and ST(1)=2 while incorrectly expecting the less-than condition. It now pushes 3 then 2, so ST(0)=2 < ST(1)=3, expects C0=1, and verifies the remaining ST(0) is 3 after the pop.
- This follows the 80387 Programmer's Reference Manual §4.5.1–4.5.2: FCOM compares the stack top with its source, and FCOMP performs the same comparison before popping. References: https://www.bitsavers.org/components/intel/80386/231917-001_80387_Programmers_Reference_Manual_1987.pdf#page=91 and https://www.dosdays.co.uk/media/intel/231917-001_80387_Programmers_Reference_Manual_1987.pdf#page=91.
- Test-fixture-only correction; no production x87 comparison code changed. Uncompiled/unexecuted. No test pass is claimed.

## 2026-12-24 continuation — make privileged-instruction regressions assert architectural outcomes

- Several remaining control-register/system-instruction tests were checking diagnostic error strings after calling `Cpu::step`. When the instruction raises a typed guest fault, `Cpu::step` consumes it and attempts architectural IDT delivery; tests that intend to inspect the instruction's raw fault must use `step_inner_unchecked` and assert `pending_guest_fault` plus restart EIP.
- `lgdt_and_lidt_fail_closed_as_privileged_operations` was itself invalid: `Cpu::new` starts at CPL0, where LGDT/LIDT are permitted. Replaced it with a ring-0 success regression that loads both GDTR and IDTR from a six-byte pseudo-descriptor. Existing `lgdt_and_lidt_reject_nonzero_privilege_level` covers the CPL3 #GP case.
- Updated `invlpg_rejects_register_operand` to assert typed #UD; `mov_cr3_preserves_cache_bits_and_rejects_reserved_bits` and `mov_cr0_rejects_paging_without_protected_mode` to assert typed #GP(0); `ltr_rejects_non_available_tss_descriptor` to assert #GP(0x18); and `mov_ds_rejects_selector_outside_gdt_limit` to assert #GP(0x10). These preserve the intended architecture and no longer depend on host-facing exception-delivery text.
- These are test-harness/fixture corrections; production instruction handlers were not changed. All edits are uncompiled/unexecuted. Do not claim they pass until targeted and full Cargo runs confirm them.
- Next: fresh validation is still required. The last measured full suite remains 477 passed / 153 failed before these corrections; `cargo fmt --check` was last recorded failing and `cargo build` last recorded passing.

## 2026-12-24 continuation — align task-gate busy-target regression with #GP precedence

- Rechecked `task_gate_validation_reports_idt_and_target_tss_faults` against the earlier task-switch audit. Its present+busy TSS target case still expected `InvalidTss(0x18)`, contradicting the Intel 80386 Table 7-1 / §9.8.13 rule already applied in the implementation and covered by `idt_task_gate_to_busy_tss_raises_general_protection`: switching to an already-busy TSS target raises #GP(selector).
- Corrected only that assertion to `GeneralProtection(0x18)`. The not-present TSS case remains #NP(0x18), preserving the present-before-BUSY precedence check.
- Test-only expectation correction; no task-switch production code changed. Uncompiled/unexecuted; do not claim the test passes without validation.

## 2026-12-24 retail boot-probe audit — MFC42 CRT tail-jump boundary

Evidence received from `recoil-boot-logs/20261224-171104`:

- Branch `runtime/v0-bootstrap`, HEAD `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`; clean tracked tree, only generated log directory untracked.
- Release build succeeded with Rust 1.100.1 / Cargo 1.100.1.
- Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
- MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Guest execution loaded MFC42 and reached `MSVCRT.dll!memset`, then stopped before framebuffer creation.
- Trace: `ret=0x5f4076fb args=[0, 256, 1598864936]`; the final value is `0x5f4cbe28`. The provider rejected it as an oversized count. Do not relax the 256 MiB guard.

### Source-level root cause and correction

Reviewed `runtime/src/cpu.rs::invoke_provider_boundary`. For an indirect import thunk using `FF 25 [IAT]` (tail JMP), the thunk inherits the caller's return address at [ESP]. The dispatcher pops that return address, leaving ESP pointing at argument 0. The old code then incorrectly advanced the argument base by another four bytes and also added another four bytes to return cleanup. That shifted all extracted arguments and double-consumed stack space. The observed `memset` vector is consistent with this one-dword shift: expected argument order was destination, fill byte, count; the trace began with the next two arguments and the destination in the count slot.

Committed source correction:
- Tail-jump provider argument base is now the post-pop ESP, identical to the normal CALL path's argument-0 base.
- Removed the extra four-byte tail-jump cleanup. The return address is already consumed by the pop. Cdecl leaves arguments for caller cleanup; stdcall removes only its declared argument bytes.
- Added `indirect_iat_tail_jump_memset_reads_arguments_and_preserves_cdecl_stack`, which exercises a real synthetic FF 25 thunk, verifies the memset destination contents and return value, and asserts the cdecl caller still owns argument cleanup.
- Commit: `3b35f3398692d4fc43b8fcd47068253f6576fea2` — `fix: correct tail-jump provider argument frame [skip ci]`.

The boot runner now enables `RECOIL_CF_TRACE=1` as well as API/EIP/DirectDraw/window/menu traces:
- Commit: `ce54abd23cc2bc0dc54165bec2551aa82ab5b4c7` — `chore: capture guest control-flow trace in boot probe [skip ci]`.

### Validation status — do not overstate

- The original release build passed at the pre-fix HEAD.
- The new production correction and regression test have **not** been compiled or executed in this environment.
- The boot probe has **not** yet been rerun after the correction.
- No framebuffer was produced by the first probe.
- Next validation must run the targeted new test, the existing indirect-IAT call/jump tests, `cargo fmt --check`, the full runtime test suite and release build. Only after those pass should the controlled boot probe be rerun with the same executable/DLL hashes.
- If the probe advances, use the next exact failure as the next audit boundary. Do not claim MFC attach, InitApplication, AfxWinMain, Recoil InitInstance, menu or gameplay completion until trace evidence demonstrates each.

### Additional handoff integrity finding

The remote `NEXT_CHAT_PROMPT.md` blob currently begins with Rust source (`//! Deliberately small x86 bootstrap interpreter...`) and is about 1.36 MB, rather than being a Markdown handoff. Treat it as malformed; the canonical readable handoff is `NEXT_CHAT_PROMPT_C_D_CONTINUATION.md`. A concise root handoff is being restored to point at the canonical Phase C/D audit and runtime README.


The repository validation runner `recoil-validation.fish` now defaults to four focused provider-boundary regressions before broad checks: the new tail-jump memset test, existing indirect IAT JMP/controlfp, indirect IAT CALL/cdecl, and stdcall cleanup. Use `fish ./recoil-validation.fish` from repo root; it writes timestamped logs under `recoil-validation-logs/`. Commit `36c8b873b14dfd81b963c917473bb952ecdf90bd`.


## Validation runner logging correction (2026-12-24)

The first run of `recoil-validation.fish` produced only `repository-state.log`, `run.log`, and `summary.txt`. Its summary reported zero focused-test failures and two broad-stage failures, but the individual command logs were missing, so the failing stages could not be identified. The runner's logging helper has now been changed to receive explicit master-log and per-stage log paths as arguments rather than relying on caller-local Fish variables. Each stage should now produce its own `.log` file and append its command/output/exit code to `run.log`. This correction is committed as `61ef5b37135e85aeb4b4bb9af5270db924a1d82a`; it has not yet been executed locally. Re-run `fish ./recoil-validation.fish` after pulling the branch, then inspect the generated per-stage logs before attempting another boot probe. Do not infer that the earlier two broad failures are source failures until their exact logs are available.


## Validation evidence — 2026-12-24 17:37 IST

Validation archive `20261224-173713.tar.gz` was captured on branch `runtime/v0-bootstrap`, HEAD `d3a7a349e33c87e0f39318d79df0ce4387892bda`, with tracked tree clean and upstream equal. The corrected runner successfully emitted per-stage logs. Results:

- All four focused provider tests passed individually: tail-JMP memset argument/stack regression, indirect-IAT JMP/controlfp, indirect-IAT CALL/cdecl, and stdcall provider cleanup.
- `cargo fmt --manifest-path runtime/Cargo.toml --check` failed. Rustfmt reported 979 diff blocks across four files: `runtime/src/cpu.rs`, `runtime/src/main.rs`, `runtime/src/paging.rs`, and `runtime/src/task.rs`. Do not run `cargo fmt` blindly yet; inspect toolchain/version and formatting policy before applying a broad rewrite.
- Full `cargo test --manifest-path runtime/Cargo.toml` failed: 513 passed, 118 failed, 0 ignored. Failures span CPU tests and include guest-memory write-permission/range errors, segment/stack behavior, fault delivery, task switching, and instruction semantics. This is not isolated to the provider-thunk tests. The log does not establish whether these failures predate the tail-JMP fix; do not attribute them to that fix without a baseline comparison.
- `cargo build --manifest-path runtime/Cargo.toml` passed (dev profile).
- Summary: `TARGET_FAILURES=0`, `BROAD_FAILURES=2`.

The runner had one remaining logging defect: top-level header calls still used the old one-argument `log_line` form after the helper was changed to take explicit destination and line arguments. That created untracked files named `RECOIL VALIDATION RUN` and `DATE: ...`, and omitted those header lines from the master log. Fixed in commit `064c0309caa77179065e661cad06df2a0a490252`; this follow-up has not yet been run locally. Next action: pull the latest branch and rerun the validation script to verify clean log creation, but do not use this rerun as a substitute for investigating the 118 failing tests or formatting policy. Preserve generated evidence; do not delete user files automatically.

Do not run the retail boot probe until the full test suite and formatting policy are understood. No CI was triggered. All commits retain `[skip ci]`.


## Validation rerun — 2026-12-24 17:41 IST

Archive `20261224-174128.tar.gz` confirms the logging helper correction is effective: the current `run.log` contains its header and every validation stage emitted an individual log. The two oddly named untracked files `DATE: 2026-12-24T17:37:13+05:30` and `RECOIL VALIDATION RUN` were already present from the earlier defective run; this rerun did not create new timestamped equivalents. Branch and HEAD match upstream at `9147b1d28e615e03aeba0b515f95b6f7c40e2cbd`; tracked tree is clean.

Results repeat exactly: all four focused provider tests pass; full suite is 513 passed / 118 failed; `cargo fmt --check` fails with 979 rustfmt diff blocks across `runtime/src/cpu.rs` (926), `runtime/src/main.rs` (3), `runtime/src/paging.rs` (35), and `runtime/src/task.rs` (15); `cargo build` passes. Failure output is heterogeneous but dominated by `guest write is not permitted` at test fixture addresses, alongside segmentation, exception-delivery, task-switch and instruction tests. This does not by itself prove a single root cause.

The tail-jump fix commit `3b35f3398692d4fc43b8fcd47068253f6576fea2` has parent `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`. Its production change is limited to indirect IAT tail-jump provider argument-base and stack cleanup, plus one regression test. Run the full suite and fmt check at the parent commit in a detached temporary git worktree to establish a true pre-fix baseline. Do not switch/reset the active branch, do not apply rustfmt broadly, and do not run the boot probe until the baseline comparison is complete.


## Pre-provider-fix baseline comparison — 2026-12-24

User ran the exact parent of the tail-jump provider correction in a detached worktree: `d1f8b1a77ef5852c84d33da612d05f613ee2be4f`. Baseline full test output: 511 passed, 119 failed, 0 ignored (630 tests total). Post-fix validation at `9147b1d28e615e03aeba0b515f95b6f7c40e2cbd`: 513 passed, 118 failed, 0 ignored (631 tests total). Comparing test names, the only failure removed is `cpu::tests::indirect_iat_jump_dispatches_controlfp_and_consumes_return_address`; there are no newly failing test names. The one additional test is the new tail-jump memset regression test, which passes. This strongly indicates the provider correction fixed the pre-existing indirect-IAT JMP failure and introduced no observed test regressions; the other 118 failures predate the correction.

Formatting baseline also fails. Both baseline and post-fix rustfmt logs contain exactly 978 diff blocks across the same four files: `runtime/src/cpu.rs` (926), `runtime/src/main.rs` (3), `runtime/src/paging.rs` (35), and `runtime/src/task.rs` (15). This is pre-existing formatting debt, not introduced by the provider correction. Do not run blanket `cargo fmt` without explicit review because it would rewrite a large amount of source.

Baseline evidence archive: `recoil-baseline-logs.tar.gz`. The baseline worktree was created detached at the parent commit; active branch was not switched. The test exit code was 101 and fmt exit code was 1 as expected for failing checks.

### Interpretation and next investigation

- Provider fix: validated by four focused tests and baseline comparison; one existing failing test is now passing, with zero new failing test names.
- Full suite: 118 failures remain and are confirmed pre-existing at the baseline.
- Formatting: 978 existing rustfmt diff blocks remain; defer broad formatting cleanup.
- Build: post-fix `cargo build` passed.
- Do not rerun the boot probe yet. Next audit should classify the 118 pre-existing failures into root-cause clusters using the full failure output, starting with shared fixture/memory setup errors, then segmentation/exception/task/instruction groups. Establish a small representative test per cluster and inspect production code versus fixture assumptions before changing behavior.


## Guest-memory failure-cluster inspection — 2026-12-24

After the baseline comparison, inspected current `runtime/src/cpu.rs` and confirmed the runtime's `GuestMemory` is a sparse set of separately bounded regions: the initial stack, explicitly mapped privilege-transition stack regions, TEB, CRT data, and heap. It does not currently expose a general low-address guest RAM region. The CPU linear read/write paths first test `GuestMemory::contains`; if false, they fall through to `MappedImage::read_va` / `write_va`, which only accept addresses within the PE image. The CPU test helper `image()` maps only a read-only executable `.text` section at RVA 0x1000 (preferred base 0x00400000), not a writable data or low-memory region.

The baseline log has 36 failures whose panic is explicitly `guest write is not permitted`. They divide into low addresses (e.g. 0x20, 0x120, 0x5000, 0x7000, 0x7004, 0x7efe, 0x3008) and stack-region boundary/out-of-range addresses (most often 0x7ffff000, also 0x7ffff100 and 0x8000dffc). With the common test constructor stack_top=0x7ffff000, GuestMemory maps [0x7ffef000, 0x7ffff000), so a direct access at 0x7ffff000 is one-past the mapped stack. These observations identify two concrete backing/fixture mismatches, not yet proof that all 36 should be fixed by expanding production memory.

Recommended investigation sequence (no implementation change made yet):
1. Separate tests that intentionally exercise real-mode/low linear memory from tests that incorrectly seed memory at the one-past stack pointer. Determine which need a general guest RAM backing region and which need corrected fixture ESP/stack setup.
2. Design bounded, explicit guest RAM mapping with overlap and overflow checks, preserving sparse-region safety. Do not make unmapped addresses silently writable.
3. Add tests for low-memory reads/writes, cross-region accesses, and unmapped rejection before changing CPU instruction paths.
4. Audit stack-boundary tests individually; do not enlarge the stack speculatively, because addresses above the declared stack top should remain invalid unless the test maps a separate stack region.

Baseline comparison is exact: baseline parent `d1f8b1a77ef5852c84d33da612d05f613ee2be4f` had 511 passed / 119 failed; post-provider-fix checkpoint had 513 passed / 118 failed. The only removed failure is `cpu::tests::indirect_iat_jump_dispatches_controlfp_and_consumes_return_address`; no previously passing test became failing. This supports treating all 118 remaining failures as pre-existing at that parent, not as regressions from the tail-JMP fix.


## Guest memory bounded-region implementation — 2026-12-24

The local status report at HEAD `5bdcd63` showed the branch clean against upstream except for generated, untracked artifacts: two oddly named files from the earlier validation-runner bug plus `recoil-boot-logs/` and `recoil-validation-logs/`. These are user evidence and must be preserved; do not delete or clean them as part of source work.

Implemented the first bounded guest-memory cluster in `runtime/src/cpu.rs`:

- Added an explicitly bounded 64 KiB low-memory RAM region at `0x00000000..0x00010000`, readable and writable through the same checked region helpers as the existing guest regions.
- `map_stack_region` now reuses that region when the requested stack range is wholly contained in low RAM; partial overlaps still fail closed.
- Extended the initial stack backing by one 4 KiB page above the supplied `stack_top`. The lower boundary remains unchanged, so this supports fixtures that seed a frame at the initial ESP without relaxing the lower stack guard.
- Added five focused tests: low-memory bounds/read-write, initial stack-top accessibility, preserved lower guard, low-memory stack-region reuse, and partial-overlap rejection.
- Added those five tests to the default focused stage in `recoil-validation.fish`.

Commits:
- `3dbb5cc7e4e2d148785660916d149b1b5dbd8944` — bounded low RAM and initial stack-top backing.
- `69b7027f9364977512b15cbda825208e43b426ea` — include the five memory regressions in the validation runner.

**Validation status:** These changes were authored through the GitHub repository interface and have not been compiled or executed locally. Do not call the memory cluster fixed until the five focused tests and full runtime suite have fresh passing output. No formatting was applied, no generated user logs were deleted, no branch switch/reset/rebase/force push was performed, and no CI was triggered.

Next: pull the commits, run `fish ./recoil-validation.fish`, and inspect all focused-test output first. If compilation fails, fix that before interpreting test failures. If focused tests pass, compare the full suite's remaining failures against the 118-failure pre-fix baseline; do not assume every prior memory-related test is resolved by the bounded region.


## Validation evidence and bounded low-memory follow-up — 2026-12-24 18:01 IST

Archive `20261224-180104.tar.gz` was captured at HEAD `78154b3219f237063f016277edded5e969857aad`, branch `runtime/v0-bootstrap`, tracked tree clean. All nine then-configured focused tests passed (four provider tests and five guest-memory tests). `cargo build` passed. `cargo fmt --check` failed as before. Full test suite improved from the post-provider checkpoint's 513 passed / 118 failed to 526 passed / 110 failed. Compared with the original pre-provider baseline (511 passed / 119 failed), the current run has 15 additional passes and 9 fewer failures. Failure-name comparison indicates 10 old failing tests no longer fail, with one newly failing test; one of the removed failures is the already-validated provider fix. The memory changes therefore resolved nine previously failing tests but introduced one regression.

The new regression is `cpu::tests::privilege_transition_16_bit_interrupt_frame_wraps_tss_stack_and_writes_frame`. It maps `0x1000 + 0x17000`, which partially extended beyond the original 64 KiB low-memory region and was rejected by the new overlap guard. Existing fixture `0x9000 + 0x10000` also requires low-memory coverage through `0x19000`. Corrected the bounded low-memory capacity to 128 KiB (`0x00000000..0x0001ffff`), moved the partial-overlap rejection test to `0x1f000 + 0x2000`, and added a regression for the `0x1000 + 0x17000` fixture. This preserves a hard upper bound and still rejects mappings that cross it.

Follow-up commits:
- `21066fcf4952b6efd2bea4b53ad9fb564e2b90ff` — extend bounded low memory to cover existing task/stack fixtures and add the large-fixture regression.
- `9a8a145aeb362489f8c6d45ac2b77b2c8ae35903` — include the new regression in the validation runner.

**Follow-up code is not yet compiled or tested.** Pull latest branch and rerun the validation script. Confirm the new tenth focused test passes, the previously failing 16-bit task/interrupt test is fixed, and the full failure count falls from 110 without new failures. Build and formatting status must be read from fresh output. Do not run the boot probe yet. The generated log artifacts and baseline worktree remain user evidence and must not be deleted.


## Validation follow-up — 2026-12-24 18:11 (+05:30)

Fresh validation archive: `20261224-181102.tar.gz`, captured on branch `runtime/v0-bootstrap` at HEAD `9c9a13318e3c132d1b112f7807514809133686f9`. The tracked worktree is clean and the branch is synced with `origin/runtime/v0-bootstrap`; preserve the listed untracked validation/boot logs and marker files.

Results:
- All 10 focused tests passed, including `large_low_stack_fixture_fits_bounded_low_memory`.
- The prior regression `privilege_transition_16_bit_interrupt_frame_wraps_tss_stack_and_writes_frame` now passes in the full suite.
- Full runtime suite: **529 passed, 108 failed** (previous run: 526 passed, 110 failed). This is a net improvement of 3 passes and 2 fewer failures; the broad suite is still not green.
- `cargo build`: passed (45 warnings; warnings include existing unreachable-pattern and unused-code warnings).
- `cargo fmt --check`: failed. Formatting debt remains substantial in `runtime/src/cpu.rs`; do not run whole-file formatting blindly because it may create large unrelated churn.
- No CI was triggered.

Next:
1. Keep the low-memory correction; do not reduce the 128 KiB bound or remove its regression tests.
2. Audit the remaining 108 failures by grouping shared causes and comparing against the previous baseline before changing CPU semantics. Prioritize a small coherent cluster, not scattered one-off expectation changes.
3. Resolve formatting debt separately and narrowly, with a diff review.
4. Do not run the retail boot probe yet; the full suite still has 108 failures. Preserve all untracked user logs.
5. Keep commits on `runtime/v0-bootstrap`, never touch `main`, and end every commit message with `[skip ci]`.



## CPU failure audit — 2026-12-24 follow-up

Reviewed the 18:11 validation failure bodies and the current `runtime/src/cpu.rs` implementation. This is a source audit, not a new test run.

### Segment-access cluster: do not change CPU semantics yet

The current source already routes decoded memory operands through:
- `checked_effective_address()`, which selects the explicit segment override or the ModR/M default SS/DS segment;
- `check_segment_access()`, which calls `SegmentCache::check_guest()` and raises typed guest faults;
- `read_rm32/read_rm8/write_rm32/write_rm8`, which use the checked linear address;
- `check_stack_access()`, which is used by push/pop helpers.

The 16-bit ModR/M decoder also sets `default_ss` for BP-based forms. Therefore the failures in `ebp_based_modrm_defaults_to_ss_segment`, `address_size_override_decodes_16_bit_bx_si_and_bp_forms`, `segment_override_selects_es_cache_for_modrm_access`, `modrm_memory_reads_and_writes_use_segment_cache_limits`, and `push_and_pop16_obey_ss_segment_limit` are not enough to establish a missing segment-check implementation. Their assertions look for the old literal text `segment limit violation`, while the current typed-fault path reports `protected-mode segment access fault: GeneralProtection(0)` or `StackSegment(0)`. Verify the pending fault and state atomicity before updating these tests; do not weaken or bypass the typed fault path merely to restore old error strings.

The test `unsupported_segment_override_is_not_silently_ignored` is also stale against the current implementation: ES override is explicitly supported by `checked_effective_address()`. Replace the obsolete expectation with a positive ES-override selection test that constrains ES and DS differently, and assert the selected segment's typed fault/result.

### Wider failure patterns observed

- Multiple tests expect a direct error or unchanged EIP but the current `step()` wrapper attempts architectural exception delivery. Tests that intend to inspect the first fault should use the unchecked single-step boundary and assert `pending_guest_fault`; tests of delivery should configure the relevant IDT/GDT gates and assert the delivered state.
- Several page-fault tests differ on error-code bits (e.g. actual `PageFault(2)` vs expected `PageFault(0)`). Audit access type, user/supervisor state, and present/write bits from the fixture before changing expected values.
- Several control-flow assertions compare EIP against a small raw offset while the current code-segment base is nonzero; inspect the intended CS-relative IP semantics before changing either implementation or expectation.
- Task-switch, descriptor, interrupt/IRET, VM86, and x87 failures remain separate clusters. Do not fold them into the segment-access patch.

### Next bounded implementation/test batch

1. Re-run only the segment-access tests after updating their assertions to the typed-fault contract; assert the exact `GuestFault`, EIP/ESP/register preservation, and correct SS/DS/override selection.
2. Replace the obsolete unsupported-ES-override test with a positive ES override test.
3. Run the focused segment tests and then the full suite; compare failure names against the 18:11 baseline (529 passed / 108 failed).
4. Only after this cluster is clean, choose one independent failure family (prefer page-fault error-code semantics or control-flow EIP expectations) and audit it separately.
5. Keep the full boot probe blocked until the broad suite shows no newly introduced regressions.

No runtime source or test code was changed in this audit because the local execution environment for this turn did not include a checked-out repository to compile and run. This is intentional: do not commit speculative CPU changes without fresh targeted-test evidence. The 18:11 archive's untracked user evidence remains preserved.

## Segment-access failure audit checkpoint (2026-12-24)

- Repository: `runtime/v0-bootstrap` at `98927012efb6a0ecde302d6a7b6c6ebe0a961aa9`, synced with `origin/runtime/v0-bootstrap` (0 ahead/0 behind). All pre-existing untracked evidence files/directories were preserved.
- Deliverable: `docs/SEGMENT_ACCESS_AUDIT.md` records the source-and-log audit of the segment-access failures from `recoil-validation-logs/20261224-181102/full-test.log` (529 passed / 108 failed).
- Confirmed: `SegmentCache::check_guest` returns typed faults (`GeneralProtection(0)` or `StackSegment(0)` for limit faults), `check_segment_access` formats `protected-mode segment access fault: {fault:?}`, and `step_inner`/`step()` consumes `pending_guest_fault` and escalates through the default zero-limit IDT to a triple-fault error. Tests asserting the old literal `segment limit violation` or inspecting a first fault after `step()` are stale (classes A/D), not evidence of missing segment checks.
- Confirmed: ES overrides are implemented in `checked_effective_address`; `unsupported_segment_override_is_not_silently_ignored` is obsolete (class B). No primary test establishes a CPU bug; no class C production defect was found in this cluster.
- Setup defects identified: `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` sets `eip = 0` and executes zeroed low memory instead of the mapped RET; `ret16_target_uses_cs_cache_limit_and_base` faults instruction fetch against the 0x100 CS limit before executing RET; `push_and_pop16_obey_ss_segment_limit` has a masked second `pop16` assertion at `esp = 0x80` that is inside the 0x100 limit and readable in low memory.
- Scope guard: the adjacent far-return/IRET `pending_guest_fault == None` failures and descriptor/page-fault clusters are recorded separately and excluded from this correction batch.
- No production code, test code, or formatting was changed. No Cargo test/build/fmt or boot probe was run for this audit; conclusions are source-and-log-based, with exact primary-test error strings marked source-derived pending the focused rerun.
- Pending approval: implement only test-only corrections per `docs/SEGMENT_ACCESS_AUDIT.md`, then run the focused segment tests with `cargo test --manifest-path runtime/Cargo.toml --lib "cpu::tests::<name>" -- --exact` before any full-suite or boot work. This documentation checkpoint adds `docs/SEGMENT_ACCESS_AUDIT.md` and this section only.

## Targeted ES segment-override validation — 2026-12-24

Fresh local output was supplied for the exact test command:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::es_segment_override_is_supported_and_uses_es_cache" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. Cargo compiled the binary test target and ran the named test successfully. This confirms the positive ES-override regression test distinguishes ES from DS and passes on the user's local checkout. Compilation emitted 45 warnings, including existing unreachable-pattern, unused-code/variable, and unused-Result warnings; no warning was addressed in this narrow test step. This is a single targeted test result only—not evidence that the full suite, formatting check, release build, or retail boot probe passes.

Next bounded test: correct and validate `segment_override_selects_es_cache_for_modrm_access` against the typed guest-fault contract using `step_inner_unchecked`, asserting the exact fault and relevant state preservation. Keep production CPU code untouched unless a focused test demonstrates a real implementation defect. Do not run the full suite or boot probe as part of this step.


## Typed ES segment-override fault test — 2026-12-24

Fresh local output confirms the focused command passed:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::segment_override_selects_es_cache_for_modrm_access" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. The test now uses `step_inner_unchecked` and confirms the ES limit violation yields `GuestFault::GeneralProtection(0)`, preserves EIP/EAX, and leaves the deliberately different ES/DS limits unchanged. Together with `es_segment_override_is_supported_and_uses_es_cache`, both positive ES selection and the ES-limit fault path have fresh passing evidence. Compilation again emitted 45 warnings; this targeted result does not validate the full suite, formatting, release build, or boot probe.

Next bounded test: update `ebp_based_modrm_defaults_to_ss_segment` to assert the typed `GuestFault::StackSegment(0)` through `step_inner_unchecked`, preserving EIP/EAX. Keep this test-only unless evidence identifies a production defect.


## Typed EBP-default SS segment-fault validation — 2026-12-24

Fresh local output was supplied for:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ebp_based_modrm_defaults_to_ss_segment" -- --exact
```

The user first fast-forwarded from `5df0f85` to `9986aa3`, receiving the test-only assertion update and the preceding handoff documentation. The focused test then compiled and passed: **1 passed, 0 failed, 636 filtered out**. It uses `step_inner_unchecked` and confirms that EBP-based ModR/M addressing defaults to SS, a limit violation raises exactly `GuestFault::StackSegment(0)`, and EIP, EAX, EBP, SS limit, and DS limit remain unchanged. Compilation emitted 45 warnings, including existing unreachable-pattern, unused-code/variable, and unused-Result warnings.

This is fresh evidence for one focused test only. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code was changed in this step.

Next bounded test: inspect and correct only the BP-based 16-bit addressing case in `address_size_override_decodes_16_bit_bx_si_and_bp_forms`. Keep the BX+SI and other addressing cases intact; use `step_inner_unchecked` for the BP case if the test is intended to inspect the first guest fault, and assert the exact `GuestFault::StackSegment(0)` plus relevant register/EIP preservation. First inspect the fixture and test structure before editing. Keep this test-only unless fresh evidence demonstrates a production defect. Do not run the full suite or boot probe as part of this next step.


## 16-bit BP-default SS test correction — 2026-12-24

The BP-based arm of `address_size_override_decodes_16_bit_bx_si_and_bp_forms` was inspected and updated in test code only. The BX+SI arm remains unchanged. The BP arm now calls `step_inner_unchecked` and asserts the typed `GuestFault::StackSegment(0)`, the protected-mode segment-fault error, preservation of EIP/EAX/EBP/ESP, and unchanged SS/DS limits. Commit: `e4eeb9693c8af8aca8de672a645b5b3cc9d3547d` (`test: assert 16-bit BP default SS fault [skip ci]`).

**Validation pending:** the user has not yet supplied a run for this updated test. Pull the commit and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::address_size_override_decodes_16_bit_bx_si_and_bp_forms" -- --exact
```

Do not describe this test as passing until fresh output confirms it. This test is expected to cover both the unchanged BX+SI success case and the corrected BP-to-SS typed-fault case. No production CPU code changed. Do not run the full suite or boot probe as part of this bounded check.


## 16-bit address-size BP/SS validation — 2026-12-24

Fresh local output was supplied for:

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::address_size_override_decodes_16_bit_bx_si_and_bp_forms" -- --exact
```

The user fast-forwarded from `9986aa3` to `5baee83`, receiving the BP test correction and handoff update. The focused test passed: **1 passed, 0 failed, 636 filtered out**. This single test exercises the unchanged 16-bit BX+SI success case and the BP-based case, which now verifies default-SS selection through an exact `GuestFault::StackSegment(0)` assertion. The BP case also checks EIP/EAX/EBP/ESP preservation and unchanged SS/DS limits. Compilation emitted 45 warnings; no warning cleanup was included.

This result is limited to the named test. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code changed.

Next bounded action: inspect `modrm_memory_reads_and_writes_use_segment_cache_limits` and its fixture before editing. Determine whether it mixes multiple independent read/write cases and whether any assertions still use the stale string-only or `step()` fault contract. Split or adjust only the stale case(s), retaining valid success coverage; use `step_inner_unchecked` and exact typed guest-fault/state-preservation assertions where appropriate. Do not assume it is stale until the source is inspected. Keep changes test-only unless fresh evidence proves a production defect. Do not run the full suite or boot probe in this step.


## ModR/M read/write segment-limit test correction — 2026-12-24

Source inspection found that `modrm_memory_reads_and_writes_use_segment_cache_limits` did not actually exercise its write instruction: the first read fault stopped execution. The test was corrected in test code only in commit `25aa13b5a35957faa62cb8cffb17b696dc429471` (`test: isolate ModRM read and write segment faults [skip ci]`).

The test now creates independent read and write fixtures. Each uses an out-of-limit DS-based [EAX] access and `step_inner_unchecked`, asserting the exact `GuestFault::GeneralProtection(0)`, the protected-mode segment-fault error, and preservation of EIP and relevant registers. The write case is no longer masked by the earlier read fault.

**Validation pending.** Pull and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::modrm_memory_reads_and_writes_use_segment_cache_limits" -- --exact
```

Do not call this corrected test passing until fresh output confirms both cases. No production code changed; do not run the full suite or boot probe in this step.


## ModR/M read/write segment-limit validation — 2026-12-24

Fresh local output was supplied for the focused command:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::modrm_memory_reads_and_writes_use_segment_cache_limits" -- --exact
```

The pull reported `Already up to date` at branch HEAD `9b6d05be6d51df09983d66fb36641ae23106d873`. The focused test passed: **1 passed, 0 failed, 636 filtered out**. Compilation completed successfully and emitted **45 warnings**. The corrected test independently exercises the DS-based ModR/M read and write fault paths; each asserts the typed `GuestFault::GeneralProtection(0)` and preserves EIP and the relevant registers. This is test-only validation, not evidence that the full runtime suite or retail boot probe passes. No production code changed in this correction.

Next bounded task: inspect `push_and_pop16_obey_ss_segment_limit` and the `push16`/`pop16` fault paths. Its current test uses the stale `"segment limit violation"` message and checks the second pop only with `is_err()`; moreover, the configured SS limit is `0x100` while ESP is set to `0x80`, so the pop may not actually cross the limit. Verify the exact stack address/range semantics before changing the fixture. If stale, isolate push and pop cases with fresh CPU state, use `step_inner_unchecked` or the direct typed-fault path as appropriate, and assert the exact `GuestFault::StackSegment(0)` plus state preservation. Keep this test-only unless fresh evidence demonstrates a production defect. Do not run the full suite or boot probe.


## 16-bit PUSH/POP SS-limit test correction — 2026-12-24

Source inspection confirmed the old test had a false-positive POP check: with SS limit `0x100`, ESP `0x80` was in range. The test also asserted the stale string-only fault message. The test has now been corrected in test code only.

The PUSH and POP cases use separate CPU fixtures. PUSH starts from ESP `0x7fff_f000`, so its decremented two-byte range is beyond the SS limit. POP starts at ESP `0x100`, making its two-byte range `0x100..=0x101`, which crosses the inclusive limit. Both assert the protected-mode segment-fault message, exact `GuestFault::StackSegment(0)`, and unchanged ESP/EIP; POP also checks EAX preservation. No production code changed.

**Validation pending.** Pull and run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

Do not describe the test as passing until fresh local output confirms it. The full suite, formatting check, and retail boot probe remain out of scope.


## 16-bit PUSH/POP SS-limit validation — 2026-12-24

Fresh local output was supplied after the user fast-forwarded to `c6d2035`. Exact command:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
```

Result: **1 passed, 0 failed, 636 filtered out**. Compilation completed successfully and emitted **45 warnings**. The corrected test independently checks PUSH and POP against the inclusive SS limit, asserts the exact `GuestFault::StackSegment(0)`, and verifies the relevant state remains unchanged. The output includes one `unused_mut` warning at the test fixture declaration (`let mut mapped`); it is harmless and can be cleaned up in a later narrow change, but no warning-only commit is required.

This validates only the named test. It does not establish that the full suite, formatting check, release build, or retail boot probe passes. No production code changed in this test correction.

Next bounded task: inspect `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` and its RET-immediate fixture. The prior source audit found that the test sets EIP to zero and executes zeroed low memory instead of a mapped RET instruction. Verify the exact decoder/RET semantics and fixture before editing; correct only this test if the fixture is demonstrably stale, then validate it with one exact focused test. Keep the unrelated `ret16_target_uses_cs_cache_limit_and_base`, far-return/IRET, descriptor, page-fault, task-switch, VM86, and x87 clusters separate. Do not run the full suite or retail boot probe as part of this bounded step.


## RET imm16 return-target test fixture correction — 2026-12-24

Source inspection confirmed that `ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment` was not executing its mapped RET instruction: it set EIP to zero while CS.base remained zero, so instruction fetch read low guest memory. The test now sets CS.base to `0x00401000`, allowing EIP=0 to fetch the mapped `66 C2 04 00` instruction while a popped return IP of `0x0200` remains beyond the inclusive CS limit `0x100`. It also uses `step_inner_unchecked` to inspect the first typed fault rather than allowing default exception delivery to obscure it.

The corrected assertions require the protected-mode segment-access fault, exact `GuestFault::GeneralProtection(0)`, ESP advanced by the two-byte RET pop but not by the immediate adjustment, and unchanged EIP. This is a test-only fixture/contract correction; production RET semantics are unchanged.

**Validation pending.** After pulling, run only:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment" -- --exact
```

Do not report it passing until fresh local output confirms it. Keep `ret16_target_uses_cs_cache_limit_and_base` and the far-return/IRET cluster separate. Do not run the full suite or retail boot probe as part of this bounded step.


## RET imm16 test validation and warning follow-up — 2026-12-24

Fresh local output was supplied for the exact RET imm16 regression command. Result: **1 passed, 0 failed, 636 filtered out**. The corrected fixture successfully executes the mapped 16-bit RET-immediate instruction and verifies the typed `GeneralProtection(0)` fault while preserving the intended return-stack semantics.

The same compile output reported **45 warnings**. One warning was introduced by the preceding PUSH/POP test correction: `unused_mut` on the shared immutable image fixture declaration (`let mut mapped`, then-current line 14887). This has now been removed without changing test behavior. **The warning cleanup is not yet locally revalidated**; the remaining compiler warnings are pre-existing and should be audited in coherent groups rather than suppressed globally.

Next action: pull and rerun the two focused tests below to validate the one-warning cleanup and the RET regression together:

```fish
git pull --ff-only origin runtime/v0-bootstrap
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::push_and_pop16_obey_ss_segment_limit" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment" -- --exact
```

After that, continue warning cleanup by inspecting each warning's source and intent. Do not add crate-wide `allow(warnings)`, blanket suppressions, or run `cargo fix` across the runtime. Prioritize correctness-sensitive warnings (ignored `Result` values and unreachable opcode arms) separately from straightforward unused mutability/variables. Full-suite, fmt, and boot-probe status remain unchanged and are not validated by these focused tests.


## Focused test validation and ignored-Result warning cleanup — 2026-12-24

Fresh user-provided output after pulling commit `604992e` confirms both exact focused tests pass:

- `cpu::tests::push_and_pop16_obey_ss_segment_limit`: **1 passed, 0 failed, 636 filtered out**.
- `cpu::tests::ret_imm16_validates_return_ip_before_applying_immediate_stack_adjustment`: **1 passed, 0 failed, 636 filtered out**.

The test build warning count decreased from **45 to 44**; the PUSH/POP fixture's `unused_mut` warning is gone. The output still reports 12 ignored `Result` warnings from test-only `GuestMemory::write_slice` setup calls. Source inspection confirmed these writes are fixture setup expected to succeed, so each is now explicitly unwrapped rather than discarded. This is limited to test setup and makes fixture construction fail loudly if memory setup is invalid.

**Validation pending for the 12 `.unwrap()` changes.** After pulling the next commit, run the two exact tests above. Do not infer a new warning count until the compiler output confirms it. Other warning classes (unreachable patterns, dead code, unused values) remain separate audit tasks; do not suppress them globally or delete opcode arms without checking dispatch semantics.

The full runtime suite, formatting check, release build, and retail boot probe remain unvalidated by these two focused runs. No gameplay milestone is implied.


## Exception-frame assertions and final ignored-Result cleanup — 2026-12-24

Source inspection of `Cpu::deliver_software_interrupt_inner` confirmed the 32-bit same-privilege frame is serialized as saved EIP, CS, then EFLAGS, with an exception error code prepended when present. Because the stack grows downward, the saved EIP is at `old_esp - 12`; for `#GP`, the error code is at `old_esp - 16`. The earlier UD2, privileged MOV CR, and x87 #NM tests incorrectly read `old_esp - 4` as EIP (and the MOV CR test read the error code at the EFLAGS slot). Their reported value `2` was the expected reserved EFLAGS bit, not a failed exception delivery.

The test-only correction updates those frame offsets and explicitly unwraps the final ignored `GuestMemory::write_slice` result in the VERR read-only descriptor fixture at `runtime/src/cpu.rs`. No production CPU behavior is changed.

Fresh user-provided focused-test output for the previous checkpoint reports:

- LAR/LSL: **3 passed**.
- VERR/VERW: **2 passed**.
- LGDT/LIDT: **6 passed**.
- INT3 delivery + IRET: **1 passed**.
- Exception-gate error-code frame: **1 passed**.
- UD2, privileged MOV CR, and x87 #NM: each reached the expected handler/stack setup assertions but failed on the incorrect saved-frame offsets described above. These assertions are corrected in the current source change; **the three tests still require a fresh local rerun**.

The previous compile output showed one remaining ignored-Result warning at the VERR fixture write; this change handles it. Other warning classes remain under audit. No fresh compile, targeted test, full-suite run, formatting check, release build, or boot probe is claimed for this commit. The full suite and retail boot probe remain blocked pending evidence from the focused rerun and broader validation.


## Exception-frame regression validation — 2026-12-24

Fresh user-provided local output after fast-forwarding from `99a5de9` to `18d7ff1` confirms all four exact focused tests pass:

- `cpu::tests::ud2_enters_invalid_opcode_handler_with_restart_eip`: **1 passed, 0 failed**.
- `cpu::tests::privileged_mov_cr_at_cpl3_enters_general_protection_handler`: **1 passed, 0 failed**.
- `cpu::tests::x87_nm_fault_enters_idt_handler_and_preserves_restart_eip`: **1 passed, 0 failed**.
- `cpu::tests::verr_verw_clear_zf_for_inaccessible_and_read_only_selectors`: **1 passed, 0 failed**.

The three exception-handler tests now validate the correct 32-bit interrupt-frame offsets: saved EIP at `old_esp - 12`, and the `#GP(0)` error code at `old_esp - 16`. The final ignored `GuestMemory::write_slice` result was also corrected; no ignored-Result warning appears in the supplied compile output. The compiler reports **32 warnings** for the test binary, down from 44 in the preceding checkpoint. Remaining warnings include unused variables/mutability, overwritten prefix state, unreachable opcode/dispatch patterns, and dead code. The 32 count is the compiler's reported aggregate for this test build; do not treat it as 32 distinct source defects without auditing warning locations and duplication.

This evidence covers only the four named focused tests. The full runtime suite, formatting check, release build, and retail boot probe remain unvalidated at this checkpoint. No gameplay milestone is implied.


## Narrow unused-state warning cleanup — 2026-12-24

Source inspection confirmed the following warning-only cleanups are behavior-preserving:

- Removed the unused `mapped` argument from `stage_current_task_state` and updated its two production call sites plus the focused test call. The function stages architectural register/TSS state only and did not access the mapped image.
- Removed unnecessary `mut` from the three outer-stack descriptor bindings in far RET and 16-/32-bit IRET. Each descriptor is moved into the staged outer-stack tuple and mutability is introduced only at the later binding where the accessed bit is written.
- Removed the unused `last_prefix` variable and its assignments. Effective segment, operand-size, address-size, REP and LOCK prefix state is tracked by the dedicated variables; no code read `last_prefix`.
- Removed the unused local `flags` in the rotate test; the test directly checks the computed changed-flag mask and did not consume this local.

This is a source-level cleanup only. No test, build, formatting check, or boot probe has yet been run for this change. The remaining unreachable-pattern warnings and the separate dispatch warning are deliberately untouched pending semantic audit.


## CPU test-group validation and follow-up warning audit — 2026-12-24

User-run command after pulling commit `24b2dfa`:

`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::"`

Result: 386 passed, 98 failed, 153 filtered out (484 CPU tests selected). Compilation succeeded and reported 23 warnings. The 98 failures span multiple existing CPU areas (including task switching, paging, segment validation, instruction decoding, and interrupt delivery); this run alone does not establish that the warning-only cleanup caused them. Preserve the full failure output as the current diagnostic evidence. No full-suite, release-build, formatting, or boot-probe result is claimed.

The follow-up warning audit found additional safe cleanup candidates: an unused `mapped` parameter on `prepare_task_switch`, an unnecessary mutable test fixture, an unused `preserved` test local, and an overwritten initial `strcmp` result. The duplicate later PUSHA/POPA opcode arms are unreachable; the earlier arms are retained because they skip the saved SP/ESP slot without reading it, matching POPA semantics. The overlapping DirectDraw dispatch arm for method 13 is not removed: it needs semantic review rather than warning-driven deletion.


Source-diff assessment for `6e00b0f`: the `prepare_task_switch` edit removes an unused parameter, the removed PUSHA/POPA arms were shadowed by earlier matching arms (the retained handlers still implement the architectural operations), and the `strcmp` rewrite preserves the same byte-comparison result. These edits appear behavior-preserving by inspection, but the 98 failures cannot be classified as pre-existing without running the same CPU test filter against parent `24b2dfa`. Do not start mass test-by-test fixes until that baseline comparison is available.


## Parent CPU-test baseline comparison — 2026-12-24

The user ran the identical `cargo test --manifest-path /tmp/recoil-baseline-24b2dfa/runtime/Cargo.toml --bin recoil-runtime "cpu::tests::"` command in a detached worktree at parent `24b2dfa12f68f98184aecc8e75720a553d5f8464`. Result: 386 passed, 98 failed, 0 ignored, 153 filtered (484 executed). The current branch at `6e00b0f` had the same aggregate result: 386 passed, 98 failed. Parent emitted 24 compiler warnings; current emitted 23. This establishes no aggregate increase in CPU-test failures from the intervening changes, but does not prove the exact failing test identities are identical; compare failure-name lists before claiming full equivalence. The parent failure output shows broad pre-existing failures across execution, segmentation, paging, interrupt delivery, task switching, VM86 and x87. Do not mass-fix or attribute these to `6e00b0f` without a test-by-test diff.


## Exact CPU-test failure-set comparison — 2026-12-24

Compared the complete failure-name lists from the user-provided current-branch run at `6e00b0f` (`Pasted text(20261224-144735).txt`) and detached parent run at `24b2dfa` (`Pasted text(20261224-145913).txt`). Both lists contain exactly 98 failing test names. Set comparison: 0 failures unique to current; 0 failures unique to parent. Therefore the exact failing test set is identical, not merely the aggregate count. Both runs also report 386 passed / 98 failed / 153 filtered; warning count is 23 current versus 24 parent. The warning reduction is consistent with the unused-variable cleanup. No CPU test regression was introduced by the changes between `24b2dfa` and `6e00b0f` according to this matched test run. The 98 failures are baseline failures already present at `24b2dfa`; retain the detailed logs as evidence and resume triage by root-cause cluster rather than treating them as a regression.


## CPU EIP assertion cluster — 2026-12-24

Root cause isolated: five CPU regression tests compared protected-mode `Cpu.state.eip` against small image-relative offsets even though `Cpu::new` initializes EIP to the mapped entrypoint virtual address and protected-mode EIP remains in that address domain. Actual values in the failure logs were exactly `mapped.entrypoint_va + expected_offset` (for example `0x0040101b` versus `27`). Corrected the BOUND, BTS/BT, and FE/FF INC/DEC test assertions to use `mapped.entrypoint_va + offset`. The BOUND test now also positions its second instruction using `mapped.entrypoint_va + 6`, and expects #BR to preserve that instruction-start EIP. No CPU execution implementation was changed.

Validation is pending. After pulling, run the five targeted tests:

- `cpu::tests::bound_checks_signed_16_and_32_bit_ranges_and_raises_br`
- `cpu::tests::bit_test_memory_register_index_adjusts_word_address`
- `cpu::tests::bit_test_immediate_group_supports_16_bit_operands`
- `cpu::tests::enter_leave_support_16_and_32_bit_frames_and_nesting`
- `cpu::tests::fe_ff_inc_dec_preserve_carry_for_register_and_memory_operands`

The last two are included as neighboring members of the same stale-offset assertion cluster. Do not proceed to another failure cluster until this batch is validated.


## EIP-offset batch follow-up — 2026-12-24

The five-test validation returned 3 passes and 2 failures. The two failures were test-fixture/assertion defects, not evidence of an execution-core defect:

- `bound_checks_signed_16_and_32_bit_ranges_and_raises_br`: the second instruction is `BOUND CX, [0x7010]`, but the fixture changed EAX to 11. CX remained zero and was correctly within [-5, 5]. The fixture now sets CX to 6 before the failing 16-bit BOUND, and its #BR restart-EIP assertion uses `mapped.entrypoint_va + 6`.
- `enter_leave_support_16_and_32_bit_frames_and_nesting`: the final assertion still expected image-relative EIP 12; corrected to `mapped.entrypoint_va + 12`.

The other three tests passed: `bit_test_memory_register_index_adjusts_word_address`, `bit_test_immediate_group_supports_16_bit_operands`, and `fe_ff_inc_dec_preserve_carry_for_register_and_memory_operands`. Validation of the two corrected tests is pending. Do not move to another failure cluster until they pass.


## DeepSeek validation archive audit and BOUND coverage refinement — 2026-12-24

The uploaded archive `20261224-181102.tar.gz` was audited. It records local HEAD `9c9a13318e3c132d1b112f7807514809133686f9`, which is an ancestor of the current branch checkpoint `7dd3599`; it is historical validation evidence, not validation of the later 37-commit descendant. The current branch is now `07cdcc576559d76ef9b7015de7214e5717b37d93` (a log-upload commit atop `7dd3599`). No uploaded log files were modified or deleted.

At archived HEAD `9c9a133`: all 10 configured targeted tests passed; `cargo build` passed; `cargo fmt --check` failed; full runtime tests reported 529 passed / 108 failed / 0 ignored. These results must not be attributed to current HEAD because subsequent source/test changes are not covered. The archive's working tree contained untracked log directories and marker files; tracked source tree was clean. The source history from `9c9a133` to `7dd3599` is a fast-forward with 37 commits, confirmed by GitHub compare; current branch did not diverge from that archive checkpoint.

Static review of the pending BOUND/ENTER batch found the ENTER/LEAVE EIP assertion now uses `mapped.entrypoint_va + 12`. The BOUND test had accidentally duplicated the 16-bit CX out-of-range check after the first correction. Refined it to cover both intended operand widths: after the in-range 32-bit lower-bound case, EAX=11 re-executes the 32-bit BOUND at the entrypoint and expects #BR with restart EIP unchanged; then CX=6 executes the 16-bit BOUND at entrypoint+6 and expects #BR with that restart EIP unchanged. This is a test-only coverage correction; production BOUND implementation is unchanged.

Validation of the revised BOUND test and the prior ENTER/LEAVE correction is pending. Run both exact tests after pulling the latest branch. Do not infer pass status from the older archive.


## BOUND/ENTER validation command correction — 2026-12-24

User-provided output after pulling `2072ba7` shows that both commands compiled the test binary but executed **zero tests**: `running 0 tests`, `0 passed; 0 failed; 637 filtered out`. The shortened filter names combined with `-- --exact` did not match the fully qualified Rust test names. These runs are not validation and must not be recorded as passes.

The compile output reports 23 warnings. It identifies five unnecessary `mut` bindings in CPU tests, one unreachable `0xfe | 0xff` fallback, five duplicate CPU dispatch addresses, and one unreachable dispatch arm, alongside dead-code warnings. Do not apply blanket suppressions or delete overlapping dispatch entries until their ordering/intent is audited.

Correct exact commands (full module-qualified names):

```fish
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::bound_checks_signed_16_and_32_bit_ranges_and_raises_br" -- --exact
cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime "cpu::tests::enter_leave_support_16_and_32_bit_frames_and_nesting" -- --exact
```

Next action: run these exact commands. Only after they report one test executed each should the BOUND/ENTER batch be marked validated. Then proceed to the separate far-return/IRET descriptor-fault audit. The 23-warning count is compile evidence from this invocation, not a claim that the entire warning inventory has 23 distinct defects.


## BOUND fault-observation correction — 2026-12-24

The latest focused run executed both tests correctly: ENTER/LEAVE passed (1/1); BOUND failed because the test called `Cpu::step` and then expected `pending_guest_fault == Some(BoundRange)`. `Cpu::step` routes pending guest faults through exception delivery and consumes the pending fault; with no IDT/handler configured in this unit fixture, the post-delivery state cannot be inspected as the original #BR. This is a test observation-layer mismatch, not evidence that BOUND range comparison failed.

Changed the two faulting BOUND test executions to call the existing private `step_inner_unchecked(&mut mapped, None)` helper. This observes the raw instruction fault before `step`'s architectural exception-delivery layer consumes it, consistent with the test's explicit inspection of `pending_guest_fault`. The initial in-range BOUND still uses normal `step`. No production CPU behavior changed.

Validation after this change is pending. Re-run the exact BOUND and ENTER/LEAVE tests; expect one test executed by each command. ENTER/LEAVE passed in the preceding user run; BOUND did not.


## BOUND/ENTER validation and IRET/RETF fault-observation audit — 2026-12-24

User validation after `5fd9fa3`: `bound_checks_signed_16_and_32_bit_ranges_and_raises_br` passed 1/1; `enter_leave_support_16_and_32_bit_frames_and_nesting` passed 1/1. Both exact filters executed one test. Test build reported 23 warnings; no full-suite result was produced.

Next shared test issue found by source audit: a set of IRET/RETF descriptor-fault tests called `Cpu::step` and then asserted that `pending_guest_fault` still held the original instruction fault. The `step` wrapper deliberately takes that pending fault and attempts architectural exception delivery, so the original pending value is consumed. Tests specifically inspecting raw fault classification and pre-commit context must call `step_inner_unchecked(mapped, None)`, matching the existing convention used by other typed-fault unit tests.

Updated the IRET/RETF descriptor-fault tests in the 15468–16008 source range and `iret16_nonpresent_outer_stack_fault_preserves_current_context` to observe the raw instruction result before delivery. This changes test invocation only; no production code or expected architectural fault was changed. Validation is pending. Run each affected test by full module-qualified exact filter or run the whole IRET/RETF test-name group; confirm nonzero executed tests and exact results before marking this audit batch complete.

Do not infer that this test-only correction resolves unrelated IRET implementation issues. Continue to keep Intel-manual acceptance questions separate, especially outer SS #NP/#SS fault mapping, descriptor accessed-bit write-fault ordering, and stack-frame preflight/atomicity.


Follow-up audit correction: two boundary tests were outside the first source-range edit and are now included: `iret_outer_ss_dpl_fault_precedes_not_present_for_16_and_32_bit_frames` and `iret16_nonpresent_outer_stack_fault_preserves_current_context`. Both also inspect `pending_guest_fault`, so they now use `step_inner_unchecked` for the same reason. The complete affected set is 16 IRET/RETF descriptor-fault tests. Validation remains pending.


## IRET/RETF validation triage — 2026-12-24

Latest user run on commit `2645847`: IRET group 26 passed / 7 failed (33 executed); far-return group 14 passed / 3 failed (17 executed). Combined 40/50 passed. Compiler still reports 23 warnings.

Clear issues addressed in this follow-up:
- Protected-mode IRET loading a non-present outer SS reports #SS(selector), not #NP; corrected both 16-bit and 32-bit IRET paths and updated the typed-fault expectation.
- VM86 IRET is implemented when IOPL=3; replaced the stale “fails closed in VM86” test with an IOPL<3 #GP guard.
- IRET-to-VM86 now asserts the typed #GP and unchanged context instead of relying on an obsolete diagnostic phrase.
- Far-return non-code test now inspects raw #GP rather than a stale error string.
- VM86 far-return page-fault test now uses the unchecked instruction path to inspect the original #PF before delivery.
- 16-bit IRET wrap fixture maps the linear page backing the pre-wrap frame.
- 16-bit interrupt-gate round trip uses a code-segment base of 0x00400000 and checks the architectural 16-bit EIP offset.
- Same-level 32-bit RETF fixture installs a GDT code descriptor for selector 0x08 rather than relying on an uninitialized GDTR.

Still unresolved:
- `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` triple-faults while delivering #GP. Investigate task-return descriptor/state sequence; do not paper over it with test changes.
- Rerun all affected tests before marking this batch complete. No full suite, format check, release build, or retail boot result is established.


## IRET/RETF follow-up validation — 2026-12-25

User reran the focused groups on `c443c63`: IRET 29/33 passed (4 failures), RETF 16/17 passed (1 failure); 45/50 combined. Warning count remained 23.

Follow-up source/fixture corrections:
- VM86 IRET IOPL guard now actually enters VM86: VM86 CS/SS caches, code at CS base, EIP=0. Previous test only set EFLAGS.VM while retaining protected-mode CS.
- NT IRET without a valid current TR now expects typed #TS(0), not the stale “unimplemented hardware task return” string.
- 16-bit interrupt-gate fixture now uses a 16-bit code descriptor (D=0, G=0) and a 16-bit gate offset. Previous flags 0x0f set D/B and granularity; gate target used a linear address rather than a segment offset.
- VM86 16-bit RETF wrap fixture now places a 2-byte EIP at SS:FFFE and makes the 2-byte CS slot wrap to SS:0000. The old ESP=FFFC/dword fixture did not wrap.

Still unresolved:
- `nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt` faults during task return; previous output only showed triple fault because the fixture IDTR excludes #GP/#DF. Underlying first fault remains unknown. Diagnose independently; do not claim nested task IRET success.
- Rerun focused groups after this patch. No full-suite, formatting, release-build, or retail boot result is established.


## Follow-up after focused IRET/RETF run — 2026-12-25

Latest user run on `023149f`:
- IRET: 31/33 passed. Remaining: nested task IRET and 16-bit interrupt-gate round trip.
- Far return: 16/17 passed. Remaining: VM86 second-slot page-fault fixture.
- Compiler warning count: 23.

Inspected the three remaining fixtures:
- The 16-bit interrupt test targeted a 16-bit code segment but handler bytes used `66 CF`, switching IRET to 32-bit operand size while the interrupt frame was 16-bit. Fixture corrected to plain `CF`.
- VM86 defaults to 16-bit operand size. Its far-return fixture used `66 CB`, switching to a 32-bit EIP/CS slot; ESP=FFFE then correctly triggers #SS because a 4-byte slot crosses the 64-KiB SS limit. Fixture corrected to plain `CB` so two 16-bit slots exercise wrap and second-slot #PF.
- Nested task IRET test now uses `step_inner_unchecked` instead of `step`, to expose the first task-return failure directly rather than converting it into a triple fault through an intentionally undersized IDT. This is diagnostic; successful task-return behavior remains unverified until the test passes.

Rerun the IRET and far_return focused groups. No full suite, formatting, release build, or retail boot result is established.


## Focused IRET/RETF follow-up — 2026-12-25

User validation on `0c53c07`:
- IRET 31/33 passed; two failures: nested task IRET and 16-bit interrupt-gate round trip.
- RETF 16/17 passed; one failure: VM86 second-slot test did not set a typed page fault (pending fault was None).
- Warning count remains 23.

This patch addresses three fixture causes identified from source:
- 16-bit interrupt round trip: caller CS now has the same 0x00400000 base as the handler segment, and the supplied/restored EIP is the 16-bit segment offset (0x1000), not linear VA 0x00401000. The test checks restored EIP and CS base.
- Nested task IRET: original task context inherited Cpu::new's FS=0x30 and GS=0x38, but the test GDT ends at selector 0x20. The fixture now seeds valid FS/GS selectors 0x10 before saving the outgoing task context.
- VM86 RETF: paging was disabled, so an unmapped backing address did not produce a typed #PF. The fixture now enables paging and maps only the instruction page and SS:FFFE page, leaving wrapped SS:0000 absent to exercise #PF at 0x20000.

Rerun focused IRET and far_return groups. Validation remains pending. No full suite, formatting, release build, or retail boot result is established.


## Latest IRET/RETF validation — 2026-12-25

User reran focused tests on `ae8954c`:
- IRET: **33/33 passed**, including nested task IRET and the 16-bit interrupt-gate round trip.
- Far return: 16/17 passed. The sole remaining VM86 wrapped second-slot test now reports `PageFault(4)` instead of expected `PageFault(0)`; CR2 is the intended wrapped second slot.
- Warning count remains 23.

The remaining mismatch is the page-fault error-code U/S bit: VM86 executes at virtual CPL3, so a not-present page read is a user access and #PF error code bit 2 must be set. The test expectation is corrected from 0 to 4; no runtime behavior change is made.

Rerun `far_return` to validate this final focused case. Full suite/build/format/boot remain unvalidated.


## IRET/RETF focused batch closed — 2026-12-25

User validation after pulling `5c1e3a8`:
- IRET group: **33 passed, 0 failed** (604 filtered out).
- Far-return group: **17 passed, 0 failed** (620 filtered out).
- Combined focused coverage: **50/50 passing**.
- Test build still emits 23 warnings. Warning classes include unreachable opcode/dispatch patterns, five unnecessary `mut` bindings, and dead-code items. No warning suppression was added.

The final VM86 RETF fixture expectation is now validated: the wrapped second-slot read produces `PageFault(4)`, as expected for a not-present user-mode access from VM86. The IRET group includes nested task IRET and the 16-bit interrupt-gate round trip, both passing.

This closes the focused BOUND/ENTER + IRET/RETF work already recorded above. It does **not** establish a full-suite pass, release build, format check, or retail boot.

Next step: refresh the full runtime test inventory on the current branch and classify the remaining failures by shared root cause. Do not immediately edit multiple unrelated tests. Pick one cluster, inspect its common production/test path, make the smallest correction, and rerun the exact affected tests before proceeding.


## Full-suite inventory — 2026-12-25

User ran `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime` at the prior checkpoint:
- **637 tests: 569 passed, 68 failed, 0 ignored**.
- Test build emitted **23 warnings**.
- This is a fresh full-suite baseline, not a passing suite. Failures span instruction semantics, paging/exception delivery, task switching, segment handling, and test fixture assumptions.

First isolated cluster: page-fault error-code expectations for writes. The paging path calls `translate_linear_for_access(..., write=true, ...)` for `write_linear_bytes`; the 386 page-fault W/R bit is therefore set even when the destination page is not present. The cross-page guest-write test expected `PageFault(0)` but the observed result is `PageFault(2)`. Updated that one test expectation only; no production behavior changed. Run the focused test before extending this correction to other write-fault fixtures.

Do not infer that every full-suite failure is the same root cause. Next investigate the remaining write-fault expectations individually, then cluster other failures only after inspecting the operation and architectural error-code semantics. No full-suite pass, release build, format check, or retail boot is established.


## Cross-page write page-fault regression — 2026-12-25

User validation after pulling the write-fault expectation correction:
- Command: `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime cross_page_guest_write_preflights_all_translations_before_mutation`
- Result: **1 passed, 0 failed, 636 filtered out**.
- The test now expects `GuestFault::PageFault(2)`, matching a not-present page fault caused by a write access (W/R bit set).
- No production runtime code changed for this correction.

Compiler output: **23 warnings** for this test build. Visible categories include unreachable opcode/dispatch patterns, five unnecessary-`mut` suggestions, and intentionally unfinished/dead-code scaffolding. This is a build diagnostic count, not 23 distinct runtime defects. The earlier full-suite baseline remains 569 passed / 68 failed; this focused pass does not establish a full-suite pass.

Next: inspect the remaining 68 failures from the captured full-suite output, group them by actual architectural behavior, and isolate the next smallest reproducible case. Do not mass-edit page-fault expectations or suppress warnings globally. No release build, formatting check, or retail boot is established.


## Shared page-fault write-bit root cause — 2026-12-25

The full-suite log captured on `d6e5cc6` had 68 failures. A concrete shared root cause is now isolated: several interrupt-frame construction tests perform a guest memory **write** into an absent page but expected `#PF(0)`. On 386 page faults, error-code bit 1 (W/R) is set for a write access, so the correct not-present supervisor-write error is `#PF(2)`.

The cross-page scalar write test was corrected in `4d68c2a` and its focused run passed 1/1. This batch corrects seven additional, independently named write-frame cases:
- `same_privilege_interrupt_frame_page_fault_preflights_cross_page_write`
- `same_privilege_16_bit_interrupt_frame_wrap_fault_preflights_both_regions`
- `privilege_transition_16_bit_interrupt_frame_wrap_fault_preserves_old_context`
- `privilege_transition_interrupt_frame_page_fault_preserves_old_context`
- `task_gate_32_bit_error_code_push_page_fault_keeps_incoming_task_active`
- `task_gate_16_bit_error_code_push_page_fault_keeps_incoming_task_active`
- `vm86_extended_interrupt_frames_preflight_all_bytes_before_state_commit`

These tests assert a missing-page fault on a frame/error-code write; their expected error code is updated from 0 to 2. This is test-only; no paging or interrupt-delivery implementation changed. Read-fault cases and user-mode writes retain their distinct expected bits. Validate the seven exact tests before applying the same classification elsewhere.

A separate full-suite failure, `task_state_write_preflights_all_pages_before_mutating_first_page`, is **not** part of this cluster: its log shows the first 32 bytes were modified before the later page fault, indicating a possible task-state write preflight/atomicity defect. Keep it as a production-path investigation; do not change its expectation.


## Interrupt-frame page-fault batch validation — 2026-12-25

User ran the seven focused tests from commit `62c7ab6`. Five passed:
- `same_privilege_interrupt_frame_page_fault_preflights_cross_page_write`
- `same_privilege_16_bit_interrupt_frame_wrap_fault_preflights_both_regions`
- `privilege_transition_16_bit_interrupt_frame_wrap_fault_preserves_old_context`
- `privilege_transition_interrupt_frame_page_fault_preserves_old_context`
- `vm86_extended_interrupt_frames_preflight_all_bytes_before_state_commit`

Two task-gate tests progressed beyond the page-fault error-code assertion but exposed incorrect post-switch fixture expectations:
- The 32-bit task-gate test expected the outgoing TSS descriptor busy bit to clear. For a nested task switch through an IDT task gate, the outgoing task remains busy (the incoming task's backlink permits nested-task return). Its expected access byte is corrected from `0x89` to `0x8b`.
- The 16-bit task-gate test still fails at the CR2 assertion: observed decimal `4294926334` (`0xffffa002`) versus expected `0x8000`. This is not yet explained; leave the assertion and implementation unchanged pending focused inspection.

The build reports 23 warnings in this test configuration, down from the earlier 32/44 snapshots. The warning set includes unreachable opcode/dispatch patterns, five unnecessary `mut` bindings, and dead-code warnings. Do not apply blanket warning suppression.

The remaining task-state write atomicity failure remains a separate production-path investigation.


## 16-bit task-gate stack expectation correction — 2026-12-25

Follow-up inspection of `read_incoming_task_state16` and `IncomingTaskState16::decode` confirms that the active stack pointer is read from TSS offset 26. Offset 2 is the CPL0 privilege-stack pointer and is not used as the current task's ESP during this task-gate entry. The 386 model deliberately loads upper GPR halves as ones, so the test's current ESP is `0xffff6000`; the attempted word push faults at `0xffff5ffe`. The fixture now expects CR2 `0xffff5ffe` and verifies ESP remains `0xffff6000` after the failed write.

The earlier local log recorded CR2 as decimal 4294926334 (`0xffff5ffe`). A previous handoff note contained a different decimal/hex observation; the current correction is based on the actual supplied run and source-level TSS offsets. Re-run the 16-bit task-gate test to validate. No production implementation changed.
