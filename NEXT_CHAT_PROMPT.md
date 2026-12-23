# Recoil Runtime — Rust PE32 import audit

From-scratch Rust tooling for the Recoil recomp project. The retail executable is read-only evidence: never patch it or launch it as a host process. The Rust runtime may map and execute it as a guest PE in its controlled emulation environment; do not modify or touch the user's Wine prefixes.

Historical checkpoint notes are retained below. The latest consolidated WOLAPI/COM and OLE32 status is in the final section of this handoff.

## Build

```fish
cargo build --release
cargo test
```

## Import audit + JSON manifest

Run from `~/Desktop/HW/reco-recomp/runtime`:

```fish
cargo run --release -- analyze /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --manifest recoil-dependencies.json
```

The manifest groups modules into subsystems, preserves every import by name or ordinal, and reports summary counts and initial loader requirements.

## MFC42 ordinal audit — verified 2026-12-20

Candidate supplied to the export parser:

- Path: `~/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll`
- Format: PE32 / i386 DLL
- SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`
- Export ordinal base: 1
- Export Address Table slots: 6,466
- Named exports: 6

The user-generated manifest `recoil-dependencies-mfc.json` confirms:

| Imported module | Ordinal imports | Export matches | Unresolved |
|---|---:|---:|---:|
| MFC42.DLL | 193 | 193 | 0 |
| WS2_32.dll | 2 | 0 | 2 |
| DSOUND.dll | 1 | 0 | 1 |
| DPLAYX.dll | 1 | 0 | 1 |
| **Total** | **197** | **193** | **4** |

MFC42 candidate export-table coverage is therefore 193/193. This proves only that all imported ordinal values map to non-empty export entries in this candidate's export table. It does **not** prove ABI compatibility, semantic compatibility, or that this Wine-provided DLL is the exact retail-distribution build. Do not register it as a runtime provider on export-table coverage alone.

The four unresolved ordinals are:
- WS2_32.dll: #115, #116
- DSOUND.dll: #1
- DPLAYX.dll: #4

Those DLL export tables were not supplied in the audit, so their expected status is `export_table_not_supplied`. The new status/error fields have been committed but still need local build/test and manifest verification.

## Export audit diagnostics — implemented, validation pending

Commit `8ab7e40fbc9a1011c43a34daf102f497ab88bd60` changes the audit to preserve per-ordinal export lookup outcomes in each manifest symbol as `export_audit_status`, plus `export_audit_error` for failures. Statuses include:

- `export_table_not_supplied`
- `export_directory_missing`
- `ordinal_below_export_base`
- `ordinal_out_of_range`
- `empty_export_slot`
- `malformed_export_table` (catch-all for parser/validation errors not yet assigned a more specific category)
- `resolved_named`
- `resolved_ordinal_only`
- `resolved_forwarder`

Keep provider resolution separate from export-table lookup. The registry is intentionally empty; export-table matches must never be counted as executable providers.

## Current executable evidence

The tested Recoil.exe is PE32/i386, image base `0x00400000`, entry RVA `0x000C6140`, SizeOfImage `0x003C9000`, four sections, 18 imported DLLs and 436 static imported symbols. Its PE base-relocation directory is absent. The user's local branch validation previously passed: `cargo fmt --check`, 8 tests, and release build. Re-run after subsequent changes.

## Interpretation

- **Static loader requirement:** Windows-style PE loading resolves every static import descriptor/symbol before entrypoint execution. A symbol can be provided by a compatible host module or a shim; it does not necessarily need a fresh implementation.
- **Runtime implementation minimum:** the import table alone cannot identify which APIs are called before the first window/game boot. Use disassembly and runtime tracing to determine the actual call graph. `LoadLibraryA` and `GetProcAddress` mean dynamic imports must also be investigated.
- **Ordinal safety:** ordinal imports remain numeric until resolved against the export table of the exact compatible DLL. No names are inferred from ordinal numbers.
- **No-relocations:** current policy is fixed preferred base only; this is not proof that execution is otherwise ready.

## First execution plan

1. Improve export audit diagnostics and verify export tables for WS2_32, DSOUND and DPLAYX if matching candidates are available.
2. Audit the exact MFC42 candidate's provenance/build and ABI compatibility; do not register solely from export-table matches.
3. Build the guest image at `0x00400000`; model headers, section mapping, zero-fill, page-protection metadata and IAT.
4. Establish CRT startup, x86 calling conventions, SEH and thread semantics.
5. Trace the entrypoint and implement only the actually reached Win32/CRT APIs.
6. Add the minimal DirectDraw/Direct3D, input, audio and video interfaces as their call paths are reached.
7. Build our D3D11 renderer; DXVK is the D3D11-to-Vulkan translation layer, not a DirectDraw implementation.

## Boundaries

Do not import upstream recomp code as the foundation. Do not modify the retail executable, original ISO, existing Wine prefixes, or the separate `reco-1999` research checkout. Preserve all user changes.

## PE32 image-mapping MVP — locally verified 2026-12-20

Branch: `runtime/v0-bootstrap`.

Commits after the pushed baseline:
- `55bb298324609053ee8faa014091af3471b553a7` — adds `runtime/src/image.rs` with a preferred-base flat PE32 image mapper.
- `5ec0b0a10d984d100f3e42cae49e0ccd61aacdfd` — adds the `map-pe` CLI command.
- `d7eb6af1b73e1d56d2a885290a2a8c049a91ecf4` — declares/imports the image mapper module after the initial CLI commit omitted the wiring.

Run from `~/Desktop/HW/reco-recomp/runtime`:

```fish
cargo fmt
cargo fmt --check
cargo test
cargo build --release

cargo run --release -- map-pe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
cargo run --release -- map-pe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --dump /tmp/recoil-mapped-image.bin
```

The mapper currently:
- Allocates a zero-initialized flat image buffer sized by PE `SizeOfImage` (with a 512 MiB safety cap).
- Copies `SizeOfHeaders` bytes to RVA 0.
- Copies each section's raw bytes to its `VirtualAddress`; virtual tails remain zero-filled.
- Records section R/W/X characteristics as metadata.
- Reports preferred image base, entrypoint RVA and computed entrypoint VA.
- Optionally writes the mapped image bytes as a flat dump.

Important limits (not implemented yet):
- This is a mapping prototype, not a Windows loader or executable process.
- No relocation application; mapping is only described at the preferred base.
- No import/IAT resolution or DLL loading.
- No page protection enforcement, TLS, PEB/TEB, process startup, x86 execution, or entrypoint invocation.
- The mapper reuses the existing PE parser; it does not resolve the parser-hardening findings from the prior audit.
- The user pulled commit `d7eb6af` and locally verified the mapper on the retail executable. `cargo fmt --check`, `cargo test` (8 passed), `cargo build --release`, and `cargo run --release -- map-pe ...` all completed successfully. The output reported preferred base `0x00400000`, mapped size `0x3c9000`, entrypoint RVA `0x000c6140` / VA `0x004c6140`, and four mapped sections (`.text`, `.rdata`, `.data`, `.rsrc`). The user's `cargo fmt` left a formatting-only modification in local `runtime/src/main.rs`; preserve it. There are non-fatal dead-code warnings in `main.rs` and `compat.rs`.

Next vertical slice: implement explicit import/IAT slot metadata and a fail-closed binding plan. Validate every IAT slot RVA against the mapped image, retain exact DLL/name-or-ordinal identity, and do not write any IAT entry unless every required symbol has an explicitly registered provider. Initially the registry is empty, so the expected result is a clear blocked report, not fabricated bindings. Then define the guest execution boundary. Keep scope focused on reaching a real entrypoint; defer exhaustive adversarial testing and full API coverage.


## Read-only IAT binding planner — locally verified 2026-12-20

Commits on `runtime/v0-bootstrap`:
- `84174507ec77a16ca4862541769f6ace6ed0a23e` — adds `plan-iat` CLI and records each import descriptor's FirstThunk RVA.
- `8b6324e8f1788deb305ef648f4b36412e32f091a` — adds `runtime/src/iat.rs`, a read-only IAT inspection and provider-resolution report.
- Latest follow-up removes unused lookup metadata from `ImportDll`.

Run from `~/Desktop/HW/reco-recomp`:
```fish
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- plan-iat /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

The user pulled the branch and locally verified `cargo fmt --check`, `cargo test` (8 passed), `cargo build --release`, and `cargo run --release -- plan-iat ...`. The retail executable produced 18 imported modules, 436 IAT slots inspected, 0 provider bindings, 436 unresolved imports, and 0 invalid slot bounds. The command correctly reported `BLOCKED` and did not modify the IAT. The initial pull/stash-pop caused a conflict in `runtime/src/main.rs`; the user resolved it by keeping the updated branch version (`git checkout --ours runtime/src/main.rs`, then `git add`). A local modification to `runtime/src/image.rs` remains and must be preserved/inspected; the stash entry also remains. The 436/0/436/0 result verifies the current read-only planner's output, not runtime compatibility or IAT write readiness.


## Guest memory and atomic IAT binding — coded, local verification pending

Implemented on runtime/v0-bootstrap:

- MappedImage now tracks SizeOfHeaders and exposes checked guest-VA reads/writes (read_va, read_u32_va, write_va, write_u32_va).
- Guest addresses are translated relative to the preferred image base with checked subtraction/addition and image bounds.
- Accesses must fit wholly inside headers or one mapped section; reads require readable section metadata, writes require writable section metadata. Headers are readable and never writable. Cross-section accesses are rejected.
- ProviderAddress(u32) is a distinct type from ProviderKind metadata. An ExportBinding carries both separately; zero provider addresses are rejected by the binder.
- iat::bind_all stages every exact import binding, validates every destination as writable, and only then commits writes. Missing providers, null addresses, invalid slot ranges or denied permissions abort before the first write.
- plan-iat now checks actual writable section permissions and reports guest VA + RVA.
- bind-iat <exe> exercises the transaction. The registry remains empty by design, so the retail executable should be blocked at its first unresolved import and no guest IAT writes should occur.
- Added unit tests for checked guest memory access, section permissions, cross-section access, successful staged writes, and all-destination preflight (a denied later write leaves earlier bytes unchanged).

Local validation is pending. Run:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- plan-iat /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
cargo run --release -- bind-iat /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

No runtime shims are registered in this change. The next step after local verification is to validate the actual retail IAT section permissions and then establish a guest execution/trampoline address model before registering any shim targets.


## Loader-phase IAT fixups — verified locally 2026-12-20

The loader-phase distinction is implemented and locally exercised:

- `MappedImage::validate_write_va` / `write_va` continue enforcing final guest section permissions.
- `validate_loader_fixup_va` / `write_loader_fixup_va` validate image bounds and section containment but permit loader writes before final guest protections are enforced.
- IAT inspection and binding use the loader-fixup path.
- Retail planner output: 18 modules, 436 IAT slots, 0 provider bindings, 436 unresolved imports, and 0 invalid IAT destinations.
- At that earlier checkpoint, `bind-iat` safely blocked at `ole32.dll!CoCreateInstance` because the provider registry was intentionally empty. This was superseded by the fail-closed OLE32 providers added on 2026-12-21.
- The user ran `cargo fmt`, `cargo fmt --check`, release build, `plan-iat`, and `bind-iat`. Formatting and release build succeeded. The test run exposed one failing atomicity-test fixture; 14 other tests passed.

Test-fixture correction committed after inspecting the failure:
- Commit `51c305b75cd64e6007ff49e02d571ed342b705ab` changes the second destination in `transaction_preflights_every_slot_before_any_write` from the read-only executable `.text` section to `0x00403000`, exactly beyond the mapped image.
- Reason: loader fixups intentionally ignore final R/W permissions, so a read-only executable section is a valid loader-fixup destination. The original test incorrectly expected it to fail. The corrected fixture tests a genuinely invalid out-of-image destination while still asserting that the first staged write remains untouched.
- This is a test correction, not a relaxation of the all-destinations-preflight contract.

Next action: pull commit `51c305b` and rerun `cargo fmt --check`, `cargo test`, and `cargo build --release`. Expected test count is 15, all passing. Then proceed to the guest execution boundary; do not register guessed providers or treat the Wine MFC42 export-table match as ABI proof.


## First x86 guest execution boundary — coded on runtime/v0-bootstrap

A deliberately narrow bootstrap interpreter is now part of the implementation:

- `runtime/src/cpu.rs` defines the 32-bit general-register state and EFLAGS, initialized at the mapped PE entrypoint with a provisional stack pointer.
- Instruction fetch is restricted to mapped executable sections through `MappedImage::read_executable_va`.
- The initial instruction subset is PUSH EBP, MOV EBP,ESP, PUSH imm8, PUSH imm32, and NOP.
- Unsupported instructions stop without advancing EIP; the CPU state and instruction count are reported.
- New CLI: `cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe` (optional `--max-steps N`).
- The retail Recoil entrypoint begins with the prologue bytes `55 8b ec 6a ff 68 48 43 4d 00 68 26 63 4c 00 64 a1 ...`. The probe should execute the first five supported instructions and stop at the FS-prefixed `MOV EAX, FS:[0]` at VA `0x004c614f`.
- The current stack is intentionally a shadow-value stack, not guest-addressable RAM. FS/TEB/SEH, memory operands, calls, imports, and full x86 semantics are not implemented. This is a controlled execution-boundary MVP, not a claim that the game can boot.

The added CPU unit tests cover the supported prologue semantics, fail-closed unsupported-opcode stopping, and executable-section fetch enforcement. Verify locally with `cargo fmt --check`, `cargo test`, `cargo build --release`, and the `boot-probe` command before expanding the instruction set.

## First local guest execution probe — verified 2026-12-20

The user ran the first retail executable probe from the active `reco-recomp` folder on `runtime/v0-bootstrap` at commit `4ca2370`.

Observed:
- `cargo build --release` succeeded.
- `boot-probe` successfully parsed and mapped the retail Recoil.exe, then executed five supported instructions.
- Entry VA: `0x004c6140`; stopped at EIP `0x004c614f` on unsupported opcode `0x64` (FS prefix), preserving guest state.
- ESP `0x7fffeff0`, EBP `0x7fffeffc`, four shadow-stack values.
- This confirms the first real retail guest instruction execution in our Rust interpreter. It does not mean the game boots; imports, guest RAM stack, FS/TEB/SEH, and API calls remain unimplemented.

Local validation also exposed:
- `cargo fmt --check` fails because committed Rust files need standard rustfmt formatting.
- `cargo test` ran 18 tests: 17 passed, one failed. The failing prologue test asked the CPU to run 8 instructions even though its fixture contains only 4 supported instructions; after those 4, the zero-filled next byte correctly triggers unsupported opcode 0. The test budget is corrected to 4 in the next commit.
- Rust dead-code warnings are non-fatal.

Next: pull the test-budget fix, run `cargo fmt` to format the active checkout, then rerun formatting check, tests, release build, and `boot-probe`. Preserve the old `reco-recomp_` checkout unchanged.

## Guest stack RAM + initial FS/TEB support — coded, local verification pending

Commit `4ea36934ef610d87ce47512fbf023ef664c16818` on `runtime/v0-bootstrap` extends `runtime/src/cpu.rs`:

- Replaces shadow-only PUSH behavior with a 64 KiB guest-addressable stack region. PUSH now writes little-endian values into guest RAM before updating ESP.
- Adds a minimal TEB region at guest VA `0x7ffde000`; initializes `TEB.NtTib.ExceptionList` at offset 0 to `0xffffffff`, the empty x86 SEH-chain sentinel.
- Adds `FS` base to CPU state and supports the specific first-startup instruction form `64 A1 disp32` (`MOV EAX, FS:[disp32]`). Address calculation is checked and guest reads must resolve to the mapped TEB region.
- Probe output now reports EAX and FS base.
- Adds tests for real guest stack writes and the initial `FS:[0]` read. Existing unsupported-instruction and executable-fetch tests remain.

This is deliberately not full TEB, TLS, SEH, or general segment support. Only the TEB field needed by the observed entrypoint instruction is initialized. Stack and TEB are isolated guest RAM regions; arbitrary guest memory accesses and writes outside the stack are rejected.

Local verification has NOT yet been run. Next commands from the active checkout:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Inspect the next stop address/opcode and actual register state. Do not claim the FS/TEB change works on retail until the user runs the probe. Preserve `reco-recomp_` unchanged.


## Retail probe advanced through FS/TEB — locally verified 2026-12-20

The user pulled commit `38393d5bc2895fe8632b22bbd4a0162301ad5c5c` and ran the full validation chain from the active `reco-recomp/runtime` checkout:

- `cargo fmt` and `cargo fmt --check` succeeded.
- `cargo test`: 19 passed, 0 failed.
- `cargo build --release` succeeded.
- Retail `boot-probe` executed 6 instructions and advanced to EIP `0x004c6155`.
- `MOV EAX, FS:[0]` read `0xffffffff` from the initial TEB exception-chain head at FS base `0x7ffde000`.
- ESP remained `0x7fffeff0`; EBP `0x7fffeffc`; the guest stack values are stored in guest RAM.
- Next retail instruction is unsupported opcode `0x50` at `0x004c6155`, which is `PUSH EAX`.

This verifies the guest stack RAM + initial TEB/FS:[0] slice on the retail entrypoint. It does not implement full SEH, imports, API calls, or game boot.

## Register PUSH instruction slice — coded, local verification pending

Commit `121ca273a2f0e55e14dbafa57c9164e6f799de6a` on `runtime/v0-bootstrap` adds:

- `PUSH r32` opcode family `0x50..=0x57`, mapping the x86 register encoding to EAX, ECX, EDX, EBX, ESP, EBP, ESI and EDI.
- Values are captured before the stack pointer is decremented, preserving the expected `PUSH ESP` source value.
- The existing `push` helper writes to guest stack RAM before updating ESP.
- A unit test covers all eight register encodings and verifies the values at their guest stack addresses, including the pre-decrement ESP value.

Next: pull `runtime/v0-bootstrap`, run `cargo fmt`, `cargo fmt --check`, `cargo test`, `cargo build --release`, and the retail `boot-probe`. Inspect the next actual instruction boundary before extending the interpreter. Do not claim this slice is locally verified until the user shares the run output.


## Retail entrypoint SEH registration and stack adjustment — coded, local verification pending

Commits on `runtime/v0-bootstrap`:
- `cac6f314` — adds the observed `FS:[0] = ESP` store form and a bounded guest-stack-pointer adjustment.
- `a3bc1c09` — corrects the distinct instruction lengths for `64 A1 disp32` and `64 89 25 disp32`.
- `43dfba40` — adds focused tests for the TEB SEH-chain write and sign-extended `ADD ESP, imm8`.

Retail disassembly supplied by the user for `0x004c6140..0x004c6180` confirms this sequence:
- `0x004c614f: 64 A1 00 00 00 00` — `MOV EAX, FS:[0]`
- `0x004c6155: 50` — `PUSH EAX`
- `0x004c6156: 64 89 25 00 00 00 00` — `MOV DWORD PTR FS:[0], ESP`
- `0x004c615d: 83 C4 98` — `ADD ESP, -0x68`- `0x004c6160..0x004c6162` — `PUSH EBX/ESI/EDI`
- `0x004c6163: 89 65 E8` — next memory store, not yet implemented.

The CPU's FS store writes to the guest TEB region; `GuestMemory::write_u32` now permits validated writes to either the guest stack or TEB. `ADD ESP, imm8` sign-extends the immediate and rejects a resulting ESP outside the allocated guest stack. The redundant dedicated `0x55` PUSH EBP arm was removed because the generic `0x50..=0x57` implementation already handles it.

Local verification is pending. Pull the latest branch and run:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -5 --oneline
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Expected new test count: 22. Confirm the retail probe executes the FS registration write and stack adjustment, then stops at the first unsupported instruction. Do not assume the next EIP or instruction count until the actual run is observed. The next retail instruction after the current supported sequence is `MOV DWORD PTR [EBP-0x18], ESP` at `0x004c6163`; implement it only after the current slice is locally verified.

This remains a narrow x86 bootstrap interpreter. It does not implement general FS addressing, general memory operands, full SEH, imports, API calls, or game boot.


## EBP-relative stack-local store — coded, local verification pending

Commit `507a26d6` on `runtime/v0-bootstrap` adds the exact next retail instruction form:
- Opcode `89 65 disp8`: `MOV DWORD PTR [EBP+sign_extended_disp8], ESP`.
- Effective-address arithmetic is checked for overflow/underflow.
- The write is accepted only if the full dword lies in the explicitly modeled guest stack or TEB region; unmapped writes fail closed without advancing EIP or incrementing the instruction count.
- Added tests for a valid stack-local store and an unmapped EBP-relative store.
- Corrected `GuestMemory::write_u32`: an earlier preflight stack-only `ok_or` accidentally rejected TEB writes before the TEB-region branch. The method now checks stack and TEB independently. This is important for the preceding `MOV FS:[0], ESP` instruction and its test.

The retail disassembly supplied by the user shows:
- `0x004c6163: 89 65 e8` — `MOV DWORD PTR [EBP-0x18], ESP`.
- `0x004c6166: c7 45 fc 00 00 00 00` — next instruction, a stack-local immediate store, not yet implemented.
- `0x004c616d: 6a 02` — PUSH 2.
- `0x004c616f: ff 15 7c c5 4c 00` — indirect call through IAT; not yet implemented and requires a valid provider/call boundary.

Local validation of commits `cac6f31`, `a3bc1c0`, `43dfba4`, and `507a26d` is pending. Pull latest and run `cargo fmt`, `cargo fmt --check`, `cargo test`, `cargo build --release`, and retail `boot-probe`. Expected test count is 24 if all preceding tests remain intact. Do not claim the SEH write or new stack-local store works on the retail path until locally validated. The next implementation candidate after verification is the exact `C7 45 FC imm32` stack-local immediate store; then stop before the IAT-indirect call until the call ABI and provider strategy are explicit.


## Retail stack-local immediate store — coded, local verification pending

Commit `966d0a7` on `runtime/v0-bootstrap` adds the exact next observed retail instruction form:

- `C7 45 disp8 imm32`: `MOV DWORD PTR [EBP+sign_extended_disp8], imm32`.
- ModRM is restricted to `0x45`; the displacement is sign-extended and effective-address arithmetic is checked.
- The immediate is fetched from the instruction stream and written only through the bounded guest stack/TEB memory model.
- Unsupported ModRM forms stop without advancing EIP. Invalid guest destinations fail closed without advancing EIP or incrementing the instruction count.
- Added tests for a valid EBP-relative immediate store and rejection of an unmapped destination.

The user has locally verified the previous slice through the retail prologue: 24 tests passed, release build succeeded, and the retail probe executed 13 instructions before stopping at `0x004c6166` on opcode `0xc7`. The observed instruction bytes are `C7 45 FC 00 00 00 00`, so this implementation targets that exact instruction form.

Local verification of commit `966d0a7` is pending. Run:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -5 --oneline
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Expected test count: 26. The retail probe should advance past `0x004c6166` and then encounter the already-supported `PUSH 2` at `0x004c616d`. The next instruction is the indirect IAT call at `0x004c616f`; do not execute it until guest call/return semantics, calling convention, IAT provider dispatch, and API boundary are deliberately designed. Do not infer a successful API call or game boot from instruction-level progress.


## First retail IAT call identified — locally verified 2026-12-20

The user pulled commit `081e4e9`, ran `cargo fmt`, `cargo fmt --check`, `cargo test` (26 passed), `cargo build --release`, and the retail `boot-probe`.

Observed retail probe:
- 15 instructions executed.
- EIP stops at `0x004c616f`, opcode `0xff`.
- ESP `0x7fffef74`, EBP `0x7fffeffc`, EAX `0xffffffff`.
- The instruction is `FF 15 7C C5 4C 00`: `CALL DWORD PTR [0x004cc57c]`.
- The preceding instruction at `0x004c616d` is `PUSH 2`.

The uploaded retail `Recoil.exe` was inspected directly. Its PE32 import descriptor/thunks establish the exact import:
- DLL: `MSVCRT.dll`
- Symbol: `__set_app_type`
- IAT slot VA: `0x004cc57c`; RVA: `0x000cc57c`
- Import descriptor: OriginalFirstThunk RVA `0x000d8244`; FirstThunk RVA `0x000cc488`
- The matching lookup thunk is at RVA `0x000d8338`; it points to IMAGE_IMPORT_BY_NAME RVA `0x000d88a6`.
- The on-disk FirstThunk/IAT slot value is also `0x000d88a6`, an import-by-name RVA, **not a callable function VA**. The loader must resolve and replace this slot before a guest indirect call can execute. Never jump to this on-disk value.

Microsoft's CRT documentation specifies `void __set_app_type(int at)`; enum values are unknown=0, console=1, GUI=2. The preceding `PUSH 2` therefore sets the CRT application type to GUI. Microsoft documents this as an internal/obsolete CRT startup function. References: Microsoft Learn `__set_app_type` (https://learn.microsoft.com/en-us/cpp/c-runtime-library/internal-set-app-type?view=msvc-170) and the legacy function documentation (https://learn.microsoft.com/en-us/previous-versions/ff770596(v=vs.140)).

The call is a cdecl-style CRT call; the caller's next instruction at `0x004c6175` is `ADD ESP, 4`, consistent with caller cleanup of the single 4-byte argument. This is corroborating call-site evidence, not a complete general calling-convention implementation.

### Next architecture milestone — import dispatch, not blind CALL execution

Before implementing the retail `FF 15` call:
1. Preserve exact import identity (DLL + name/ordinal) and IAT slot metadata from the PE import parser.
2. Design explicit provider registration and guest-callable target addresses. The current registry is empty; no provider is callable yet.
3. Establish the guest call frame: read the resolved IAT pointer, validate that it names an approved guest trampoline/provider, push the correct return VA, and transfer control through an explicit dispatch boundary.
4. Implement a narrow internal CRT provider for `MSVCRT.dll!__set_app_type` only after the provider ABI and runtime CRT state are defined. It should accept the one 32-bit cdecl argument, record/validate app type 2, and return through the modeled guest boundary. Do not map arbitrary host DLL exports directly into guest addresses.
5. Model the return path and let the caller execute `ADD ESP, 4`. Add focused tests for unresolved IAT rejection, exact provider identity, cdecl argument access/cleanup, return-address handling, and invalid provider targets.
6. Keep unsupported imports fail-closed. Do not execute a raw on-disk IAT thunk value such as `0x000d88a6`.

Do not claim the executable boots from this progress. The current retail probe stops before the first imported function; import binding, API dispatch, full CRT startup, and game initialization remain unimplemented.


## Generic fail-closed guest import dispatch core — coded, local verification pending

Commits on `runtime/v0-bootstrap`:
- `3f0dfef` — adds `runtime/src/dispatch.rs`, a generic provider-dispatch registry.
- `6635985` — fixes import module path normalization.
- `f9f8472` — wires the dispatch module into the runtime crate.

The new dispatch core separates:
- `ImportIdentity`: normalized DLL basename plus exact `ImportSymbol` name/ordinal.
- `GuestFunctionAddress`: a synthetic guest trampoline VA, distinct from a host pointer.
- `ProviderRegistration`: guest target, explicit calling convention/argument count, and internal implementation ID.
- `GuestCallFrame`: return address plus 32-bit arguments in x86 stack order.
- `CrtState`: runtime-owned CRT startup state.
- `GuestCallRegistry`: exact import-to-provider and target-to-import maps; rejects duplicate identities, duplicate targets, and null targets.

Fail-closed checks:
- A null IAT value is rejected.
- An unregistered exact DLL+symbol identity is rejected.
- A raw on-disk import thunk value such as `0x000d88a6` does not match the synthetic provider target and is rejected.
- A target registered for one import cannot be used under another import identity.
- Provider invocation validates the return address and exact cdecl argument count before mutating CRT state.
- `__set_app_type` accepts only values 0, 1, or 2; value 2 records `CrtAppType::Gui`. Invalid values do not mutate state.

First registered provider helper:
- `register_bootstrap_crt()` registers exact identity `MSVCRT.dll!__set_app_type`.
- Synthetic guest trampoline VA: `0x7ffe0000` (reserved runtime address; never a host function pointer).
- Calling convention: cdecl, one 32-bit argument.
- Implementation: `InternalProvider::CrtSetAppType`.
- Provider returns a void result; the future CPU/guest-call bridge must preserve the caller's responsibility for argument cleanup (`ADD ESP,4` in this retail call site).

Five unit tests cover exact registration, raw/unresolved IAT rejection, cdecl argument/state handling, invalid arguments/counts, duplicate targets and zero addresses.

**Important integration boundary:** this commit adds and wires the provider-dispatch core, but does not yet modify the CPU's `FF 15` instruction path, populate the retail IAT, or execute a guest call/return. The current `boot-probe` should still stop at `0x004c616f`. The next implementation slice must connect PE IAT-slot metadata to `ImportIdentity`, perform controlled loader binding for approved targets, then integrate indirect CALL and a guest return/trampoline path. Do not claim the retail CRT function has executed until that bridge is implemented and locally tested.

Verify from the active checkout:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
```

Expected test count: 31 (26 existing + 5 dispatch tests). Preserve unrelated local edits; if pull is blocked by rustfmt-only changes in `runtime/src/main.rs` or `runtime/src/dispatch.rs`, inspect `git diff` before restoring only formatting-only changes.


## Retail IAT → internal CRT dispatch → guest return bridge — coded, local verification pending

Commits on `runtime/v0-bootstrap`:
- `39d03b5` — exposes exact provider registrations to the loader.
- `1f2529f` — adds selective, all-preflight `iat::bind_registered`.
- `243d2b0` — adds the observed `FF 15 disp32` indirect-call dispatch path.
- `efc6c81` — wires the retail `boot-probe` through selective binding and dispatch.
- `18dfdbc` — adds CPU-level positive and negative IAT-call tests.

End-to-end path now implemented:
1. Parse the retail PE import table and preserve exact DLL + name/ordinal identity and FirstThunk slot RVA.
2. Register the explicit `MSVCRT.dll!__set_app_type` internal provider at synthetic guest target `0x7ffe0000`.
3. Selectively bind only imports present in the guest-call registry. The other 435 imports remain untouched/unresolved; no guessed addresses or host function pointers are written.
4. `boot-probe` constructs a slot-VA → exact ImportIdentity map from the selected PE imports.
5. CPU supports only the observed absolute indirect form `FF 15 disp32` for this first dispatch slice. It requires a known IAT slot, reads the mapped IAT target, checks the exact identity/target against the registry, and validates the return instruction address as executable.
6. The provider receives the cdecl argument(s) from the guest stack. For this retail call, the existing `PUSH 2` supplies GUI app type. The provider records `CrtAppType::Gui`.
7. Internal dispatch returns synchronously to the instruction after CALL. The call/return pair has no net ESP change; cdecl arguments remain for the caller's observed `ADD ESP,4`. This models the internal trampoline boundary without jumping into unmapped synthetic trampoline memory.
8. The probe reports approved bound import count and resulting CRT app type.

Fail-closed behavior:
- Unknown IAT slot, unregistered exact import, null target, wrong target (including raw disk thunk `0x000d88a6`), invalid return fetch, invalid argument count, or invalid app type stops execution with an error before advancing EIP/instruction count.
- Provider argument reads are bounded by the modeled guest stack/TEB memory.
- The selective binder validates every selected destination before the first write. It does not require every static import to be implemented for this bootstrap execution experiment.
- This is not yet a general x86 CALL implementation: only `FF 15 disp32` is recognized, and provider calls are synchronous internal dispatch rather than execution of guest machine-code trampoline stubs.

Tests added:
- Positive CPU integration test: exact IAT slot + exact provider target + cdecl argument 2 → GUI CRT state, return to next instruction, caller cleanup remains possible.
- Negative CPU integration test: raw on-disk import thunk `0x000d88a6` is rejected with EIP, ESP, instruction count and CRT state unchanged.
- Previous five dispatch-registry tests remain.

### One-go local verification

The user asked to implement the remaining bridge before running validation. **No local compiler/test run has been performed from this environment.** Pull and run the complete chain from the active checkout:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -8 --oneline
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Expected test count is 33 if all previous 26 tests plus five dispatch tests and two CPU dispatch tests are present. Treat this as an expectation, not a verified result.

Expected retail path if the integration compiles and behaves as designed:
- Executes the previously verified 15-instruction entrypoint prologue.
- Binds exactly one approved import, `MSVCRT.dll!__set_app_type`.
- Dispatches the indirect call at `0x004c616f`, records `Some(Gui)`, and returns to `0x004c6175`.
- Executes the already-supported `ADD ESP,4`.
- Likely stops at the next unsupported absolute memory instruction at `0x004c6178` (`C7 05 ...`); confirm the actual probe output before asserting the stop address/count.

Do not describe this as game boot or full CRT startup. Only the first observed internal CRT call is covered; all other imports, full CRT, dynamic loading, general CALL/RET, complete SEH and game initialization remain out of scope.

## First retail internal CRT call — locally verified 2026-12-20

After preserving the local stack/SEH commits and fast-forwarding to the dispatch integration, the user ran the full validation chain:

- `cargo fmt` and `cargo fmt --check` succeeded.
- `cargo test`: **33 passed, 0 failed**.
- `cargo build --release` succeeded.
- Retail probe executed 17 instructions and stopped at `0x004c6178` on opcode `0xc7`.
- Exactly one approved guest import was bound: `MSVCRT.dll!__set_app_type`.
- The provider recorded `CRT app type: Some(Gui)`.
- CPU returned from the indirect IAT call to `0x004c6175` and executed the caller's `ADD ESP,4`.
- Final ESP: `0x7fffef78`; EBP: `0x7fffeffc`.
- Probe boundary explicitly remains limited to executable-section fetch, guest stack RAM, initial TEB/FS:[0], exact IAT identity, one internal CRT provider, and synchronous guest CALL/RET dispatch.

This is verified execution of one actual retail CRT import call through our own dispatch boundary. It is **not** game boot, full CRT startup, full SEH, or broad Win32 compatibility.

## Next retail instruction — absolute image-data store coded, local verification pending

Retail execution next stops at `0x004c6178` on `C7 05 ...`, the absolute-memory form of `MOV r/m32, imm32`. The observed instruction target is VA `0x00779ab8`, with immediate `0xffffffff` (verify the complete instruction bytes from the user's retail disassembly/probe before making stronger claims).

Commits added after the user's 33-test validation:
- `f43576a` — adds the narrow `C7 05 disp32 imm32` decoder path alongside the existing `C7 45 disp8 imm32` stack-local form. Absolute writes go through `MappedImage::write_u32_va`, so the target must be inside a mapped writable PE section. CPU execution APIs now take `&mut MappedImage` because guest instructions can modify mapped image data.
- `b5281f4` — updates CPU tests/call sites to pass the mapped image mutably.
- `1f69009` — adds positive writable-image-data and negative read-only-section tests for absolute stores.

The absolute store is deliberately fail-closed: no write to unmapped or read-only image regions; on failure EIP and instruction count remain unchanged. Do not relax PE section permissions or use loader-fixup write APIs for ordinary guest execution.

**Local validation of these three commits has NOT yet been run.** From the active checkout:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -8 --oneline
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Expected test count is 35 if the two new absolute-store tests and all previous 33 tests remain intact. This is an expectation, not a result. Confirm that the retail write target is in a writable mapped section and that the probe advances beyond `0x004c6178`; inspect the next actual stop before implementing another instruction.

Keep the active checkout at `runtime/v0-bootstrap`. Never modify `main`. Preserve `~/Desktop/HW/reco-recomp_` untouched. Research remains in the separate `reco-1999` repository.

## Foundation hardening — PE section mapping correction

Architecture direction agreed with the user:
1. Correct PE specification semantics.
2. Make invalid inputs impossible to accidentally accept.
3. Establish explicit contracts between parser, mapper and guest memory.
4. Test those contracts independently.
5. Only then expand execution and loader functionality.

The DeepSeek PE32 architecture report was audited against the source. Confirmed issues include:
- MappedImage::from_pe previously used max(VirtualSize, SizeOfRawData) for the in-memory extent and copied all raw bytes. This exposed file-alignment padding beyond the virtual section.
- Pe::imports reads the import directory size but does not use it to bound descriptor traversal.
- Several PE parser offset calculations are unchecked.
- Section overlaps and comprehensive data-directory bounds are not validated.
- RVA mapping also uses the max of virtual and raw sizes.

First correction committed:
- 622e427 — fix: map PE sections by virtual size.
- MappedSection::mapped_size now uses VirtualSize.
- Copies only min(VirtualSize, SizeOfRawData) bytes.
- Remaining virtual bytes are zero-filled by the zero-initialized image buffer.
- Raw file padding beyond VirtualSize is no longer mapped.
- Added three tests: raw smaller than virtual, equal sizes, and raw larger than virtual.

Verification pending: this commit has not yet been compiled or tested locally. Next work is strict PE parser validation and directory-bounded import/export parsing. Do not claim those are fixed until implemented and tested.

Run from the active checkout:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Expected test count is 38 if the three new mapping tests compile and all previous 35 tests remain. This is an expectation only; report the actual result.

## PE32 parser hardening — original plan (superseded by implementation below)
Commit `0da8c75` adds `runtime/docs/PE32_VALIDATION_CONTRACT.md`. This is the normative contract for the parser → mapper → guest-memory boundary. Read it before changing loader code.

The current branch head before the contract commit was `bf4b616`; the contract commit is now on `runtime/v0-bootstrap`.

Next implementation slice (do not expand CPU/execution functionality):

1. Refactor the PE parser into checked primitives and typed address domains (`FileOffset`, `Rva`, `Va`). Ensure all offset/range arithmetic is checked before slicing or indexing.
2. Validate the complete DOS/NT/COFF/optional-header/section-table extents against the file and declared optional-header size. Reject impossible `NumberOfRvaAndSizes`; never clamp it.
3. Validate PE32 alignment, image dimensions, section raw/virtual ranges, header overlap, and nonempty virtual-section overlap. Keep PE-defined low-alignment handling explicit.
4. Replace the current `rva()` translation with complete-range translation into file-backed bytes only. A virtual zero-fill tail must not resolve to a file offset.
5. Bound import descriptor traversal by the import directory size and each thunk/name read by validated file-backed ranges. Bound export table reads and forwarder strings by their declared ranges.
6. Add parser-only malformed fixture tests before mapper/guest-memory integration tests. Include truncated headers at every boundary, overflow, alignment errors, invalid directory counts, overlaps, directory overrun, unterminated descriptors/thunks/strings, and zero-fill RVA cases.
7. Only after parser tests pass, add independent mapper tests and guest-memory tests against their documented contracts.

Known defects in the current parser source (confirmed by inspection):
- `u16le`/`u32le` form `o + width` before checking, so the end calculation itself is not overflow-safe.
- PE signature, COFF/optional-header and section-table offsets use unchecked additions/multiplications.
- Directory count is silently clamped to available entries instead of rejecting a contradictory header.
- `rva()` uses `max(VirtualSize, SizeOfRawData)`, exposing raw padding as file-backed RVA space.
- Import descriptor traversal ignores the declared import-directory byte size and uses a fixed iteration count only.
- Import thunk/name reads are not constrained to the containing directory/validated image range.
- Export arrays and forwarder strings are not comprehensively range-preflighted.
- Section overlap, header overlap, and complete alignment semantics are not validated.

Important PE semantic distinction: the security/certificate data-directory entry (index 4) is file-offset based, unlike ordinary RVA-based directories. Do not run it through RVA translation. Keep directory-specific validation aware of its address domain.

Do not claim the parser is hardened because Recoil.exe still parses. Acceptance requires independent malformed-input tests and no panic/unbounded allocation for arbitrary byte input. Do not add more CPU instructions, relocations, TLS, or providers until the parser, mapper, and guest-memory suites independently satisfy the contract.

Local validation is still required. The GitHub-side source edits must be pulled and tested from the user's active checkout; no local Cargo test result is implied by these commits.


## Strict PE32 parser implementation — committed, local validation pending

Branch: `runtime/v0-bootstrap`.

The PE32 parser-hardening slice has been implemented and committed. Latest implementation/documentation commits include:
- `d19cfa4` — replace the permissive PE32 header, section and directory parser with checked parsing.
- `6c38bcc` / `737f48b` — add malformed PE32 fixture coverage and fix test error assertions.
- `24e3fc3` — tighten section and directory bounds, including low-alignment raw/virtual equality and complete descriptor sizing.
- `99d4cfe` / `33d3aaa` — introduce typed `Rva`, `FileOffset`, and `Va` translation boundaries and test them.
- `8063e26` — cap bounded strings to available file-backed spans.
- `7c31239` / `3492d24` — add export-name and forwarder tests and correct the fixture RVA.
- `4154732` — validate export table pointers and target RVAs.
- `3e45d9d` / `2821576` — extract parser into `runtime/src/pe.rs` and wire the runtime through it.
- `9578948` / `2c81541` / `6a63a85` / `d0d297d` — expose exact import metadata and typed address-domain conversions to the mapper, loader and tests.
- `ff5a13d` — record parser implementation status in the validation contract.
- `695e530` — keep address-domain imports test-only and remove an unused fixture variable.
- `8533c78` — expose typed address-domain values to parser tests.
- `0c8ec88` — cap import descriptor, thunk and aggregate symbol resource usage.
- `8d48316` — record parser resource limits in the contract.
- `fc4083d` / `5197776` — add a GitHub Actions Rust validation workflow (no run is currently visible for this branch).

The normative contract is `runtime/docs/PE32_VALIDATION_CONTRACT.md`. Read it before changing parser or loader code.

### Implemented

- Checked file slices and arithmetic; no unchecked offset+width slice construction in the parser.
- Complete DOS/NT/COFF/declared optional-header/section-table extent checks.
- PE32/i386 validation and explicit directory-count validation; no silent clamping.
- Image base, SectionAlignment, FileAlignment, SizeOfImage, SizeOfHeaders, section raw/virtual range and overlap checks.
- Typed `Rva`, `FileOffset`, and `Va` translation boundary.
- RVA-to-file mapping uses only the file-backed prefix `min(VirtualSize, SizeOfRawData)`; zero-fill, raw padding, gaps and cross-section ranges are rejected.
- Every declared data directory is range-checked. Security directory index 4 is correctly file-offset based and checked separately.
- Import descriptors are bounded by the declared import directory; terminator required inside range. Thunk walks, DLL names, symbol names, ordinal reserved bits, and FirstThunk slot ranges are checked.
- Export header and table ranges, table pointers, counts, ordinal indices, empty slots, target RVAs and forwarder strings are checked.
- Parser moved to `runtime/src/pe.rs`; existing `image.rs`, `cpu.rs`, and `iat.rs` consume the parsed `Pe` type through the crate root.
- Added parser fixtures for valid PE32, all truncated fixture prefixes, invalid directory count, overlapping virtual sections, import termination, exact import identity, unterminated DLL name, security-directory file offset, export name/ordinal lookup, forwarder bounds, and deterministic arbitrary-input no-panic smoke coverage.

### Validation status — do not overclaim

No local Cargo compiler/test run has been completed for these commits in this session. A GitHub Actions workflow was added at `.github/workflows/runtime.yml` to run rustfmt, all-target tests and release build, but no workflow run was returned for the latest branch commits. Therefore compilation, formatting and runtime compatibility remain unverified.

The parser test count added in this slice is 11. The previous handoff expected 38 tests after the three mapper tests; expected total is therefore 49 if all previous tests remain present. This is an estimate, not a verified test count.

### Required next actions

From the user's active checkout:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -12 --oneline

cd runtime
cargo fmt
cargo fmt --check
cargo test --all-targets
cargo build --release

cargo run --release -- map-pe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
cargo run --release -- plan-iat /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

If formatting, compilation or tests fail, fix the implementation and add a regression test before proceeding. Preserve all user-local changes. Do not use a destructive reset or overwrite local modifications.

After the test suite passes, verify the retail executable and the candidate MFC42 DLL against the stricter parser. Record exact command output. If a legitimate PE edge case is rejected, inspect the relevant PE fields and adjust the contract with evidence; do not reintroduce silent clamping, saturating arithmetic, unbounded string scans or permissive RVA translation.

The deterministic arbitrary-input test is only a smoke test, not a fuzz campaign. Add a sustained parser fuzz target only after the basic tests pass.

Do not add relocations, TLS, more CPU instructions, new providers, or execution functionality until the parser/mapper/guest-memory tests pass independently. Keep `main` untouched and preserve the separate `reco-1999` research checkout.

## Retail disassembly confirms the absolute MOV sequence — implementation already committed, local validation pending

User supplied an LLVM objdump of the retail executable around the current stop. Exact bytes and decoded instructions:

```asm
004c6178: c7 05 b8 9a 77 00 ff ff ff ff  mov dword ptr [0x779ab8], 0xffffffff
004c6182: c7 05 bc 9a 77 00 ff ff ff ff  mov dword ptr [0x779abc], 0xffffffff
004c618c: ff 15 80 c5 4c 00             call dword ptr [0x4cc580]
```

This confirms two consecutive instances of the same absolute-memory instruction form:
- Opcode/ModRM: `C7 05` (`MOV r/m32, imm32`, absolute disp32 destination).
- First destination: VA `0x00779ab8`, immediate `0xffffffff`.
- Second destination: VA `0x00779abc`, immediate `0xffffffff`.
- Each instruction is 10 bytes.
- The next instruction after both stores is an indirect IAT call through VA `0x004cc580`. The import plan identifies that slot as `MSVCRT.dll!__p__fmode`; this is a candidate next dependency, not yet implemented or executed.

The current branch source already contains a narrow `C7 05 disp32 imm32` handler in `runtime/src/cpu.rs`. It fetches the complete destination/immediate, calls `MappedImage::write_u32_va` (ordinary guest-write permissions, not loader-fixup permissions), and advances EIP by 10 only after the write succeeds. Existing CPU tests include:
- positive absolute write into a writable `.data` section;
- rejection of the same form when targeting read-only `.text`;
- EIP and instruction count remain unchanged on rejected write.

Relevant implementation commits recorded in the earlier section: `f43576a`, `b5281f4`, `1f69009`. These tests and commits were not yet covered by the user's latest 33-test output; the user's output predates local validation of this slice.

### Required next verification

Pull the latest branch commits and run:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -8 --oneline
cd runtime
cargo fmt
cargo fmt --check
cargo test --all-targets
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe
```

Expected test count after the two absolute-store tests is 35 if all prior tests remain. This is an expectation, not a result. Confirm that the retail probe executes both stores and reaches the next actual boundary at or beyond `0x004c618c`. Check the final mapped values at `0x00779ab8` and `0x00779abc` if the probe is extended to report them; do not infer successful writes solely from a later EIP.

### Clippy status from the user's local run

The user ran `cargo clippy --all-targets --all-features -- -D warnings` against the earlier checkout. It failed on:
- unnecessary `mut` in a CPU test;
- unused `ExportResolution::OrdinalOnly.ordinal`;
- currently unconstructed `ProviderKind` variants;
- currently unused `ImportRegistry::register/len/is_empty`;
- `Cpu::step/run` not used by the non-test binary path;
- `IatPlanEntry::provider_address` not read;
- mapped-image write helpers used by the new CPU slice but not yet used by the older checkout's compiled target.

Do not use a blanket crate-wide dead-code allowance. Re-run Clippy after pulling the C7 slice. Fix the unnecessary mut directly; for intentionally staged interfaces, either wire them into the real execution path or use narrowly scoped, documented allowances only where justified. Some warnings may disappear once the newer C7 code is present. Keep test-only APIs under `#[cfg(test)]` where appropriate.

### Next likely retail boundary

The disassembly shows the next call is `FF 15 80 C5 4C 00`, an indirect call through IAT VA `0x004cc580`. The earlier import-plan output identifies this as `MSVCRT.dll!__p__fmode`. Do not implement it until the C7 stores compile, pass tests, and are confirmed by the retail probe. Then inspect the exact provider ABI/return contract and model the returned pointer as guest memory; never return a host pointer into the guest.

Keep branch `runtime/v0-bootstrap`; do not modify `main`. Preserve local changes and the separate `reco-1999` research checkout.


## Runtime validation recovery — CI green at 49 tests

On 2026-12-20, the first GitHub Actions run after the strict PE32 parser integration exposed three compile errors:
- `runtime/src/pe.rs::slice_at` needed an explicit output lifetime tied to the input byte slice.
- `runtime/src/image.rs` mapper tests still referenced `Section` through its pre-extraction module path.
- `runtime/src/main.rs` needed crate-visible access to `Pe::dir`.

Fixes committed on `runtime/v0-bootstrap`:
- `8ca859f` — tie PE slice lifetime to input buffer.
- `6ce3364` — reference the PE section type in mapper tests.
- `55ad839` — expose PE directory lookup within the crate.

The next CI run compiled and ran 49 tests. It found one failing test, `pe_hardening_tests::rejects_unterminated_import_dll_name`. Inspection showed the fixture only filled 16 bytes with `X`, leaving a zero byte immediately after the test string; the parser correctly treated that byte as the NUL terminator. The fixture was corrected to fill the remainder of the file-backed section:
- `12a616d` — make the unterminated DLL-name fixture truly unterminated.

### Verified CI result

GitHub Actions run for commit `12a616de44e21407fbb30267b8991f973e960bcf`:
- `cargo fmt`: passed.
- `cargo fmt --check`: passed.
- `cargo test --all-targets`: **49 passed, 0 failed**.
- `cargo build --release`: passed.
- Workflow conclusion: success.

Run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50639632925

Warnings remain for staged/dead-code APIs and fields (including provider metadata, standalone CPU step/run methods, typed VA conversion, and export ordinal metadata). They do not fail the current CI workflow. Do not blanket-suppress them; address intentionally staged interfaces when their runtime path is implemented or add narrowly scoped documented allowances where appropriate.

### Next execution step — local retail validation required

The CI run validates compilation, unit tests and release build only. It does not contain the user's retail `Recoil.exe` and does not prove the retail probe executed the two absolute stores.

The user's local checkout was at `697352c`, 36 commits behind the remote before the four fixes above, and had formatting-only local modifications in:
- `runtime/src/cpu.rs`
- `runtime/src/dispatch.rs`
- `runtime/src/iat.rs`
- `runtime/src/image.rs`
- `runtime/src/main.rs`

The user created patch backups at:
- `/tmp/reco-local-unstaged-before-sync.patch`
- `/tmp/reco-local-staged-before-sync.patch`

Preserve the stash until the updated checkout is confirmed. The local changes were generated by formatting and the visible diff showed formatting-only changes; do not reapply the old formatting stash on top of the newer branch.

After stashing the local formatting changes, fast-forward to the current branch head and run the retail probe. Confirm:
- The C7 store at `0x004c6178` writes `0xffffffff` to `0x00779ab8`.
- The C7 store at `0x004c6182` writes `0xffffffff` to `0x00779abc`.
- Execution reaches the next boundary at `0x004c618c`, the indirect call through IAT VA `0x004cc580`.

Only after this retail confirmation should work begin on `MSVCRT.dll!__p__fmode`. The candidate ABI is a no-argument CRT accessor returning a guest pointer to the `_fmode` integer; do not return a host pointer. The next implementation must explicitly model a guest-owned storage address, the provider's 32-bit return value in EAX, and subsequent guest reads/writes. Verify the exact import identity and calling convention before registering it.

Keep the branch at `runtime/v0-bootstrap`. Do not modify `main`; preserve the separate `reco-1999` research checkout and all other protected local projects.


## Retail probe now reports the two observed C7 store destinations

Commit `041c154` adds post-execution reporting to `boot-probe` for the two retail globals observed in the disassembly:
- VA `0x00779ab8`
- VA `0x00779abc`

The probe prints each actual mapped DWORD value after execution, or an explicit unavailable/error message if the address cannot be read. This is diagnostic-only and does not change CPU execution semantics.

CI for `041c15455cd9e81b5e0e5ff3c5eb390488c0d9f8` completed successfully:
- rustfmt and `cargo fmt --check`: passed.
- `cargo test --all-targets`: 49 passed, 0 failed.
- release build: passed.
- Run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50639711593

For the first retail check, use `boot-probe ... --max-steps 19`. The first 17 instructions reach the first C7 at `0x004c6178`; the two 10-byte C7 stores should then execute, leaving EIP at `0x004c618c` after exactly 19 executed instructions. The 19-step budget intentionally prevents attempting the following unimplemented `__p__fmode` IAT call. The probe should print both globals as `0xffffffff`. This retail execution remains unverified until the user runs the updated build against the local retail executable.


## Retail CRT mode accessor slice — implemented and CI green

The user verified the previous 19-instruction retail boundary locally against the uploaded retail `Recoil.exe`:
- 19 instructions executed.
- EIP reached `0x004c618c`.
- Retail globals `0x00779ab8` and `0x00779abc` both read back as `0xffffffff`.
- `MSVCRT.dll!__set_app_type` set `CrtState.app_type = Gui`.

The retail import table was independently parsed from the uploaded executable:
- IAT VA `0x004cc580` is exactly `MSVCRT.dll!__p__fmode`.
- IAT VA `0x004cc584` is exactly `MSVCRT.dll!__p__commode`.
- IAT VA `0x004cc588` is exactly `MSVCRT.dll!_adjust_fdiv`.
- The disassembly after the first accessor uses EAX as a guest writable pointer:
  - `mov ecx, dword ptr [0x0056cbc4]`
  - `mov dword ptr [eax], ecx`
  - then calls `__p__commode`, loads `EDX` from `0x0056cbc0`, and stores it through EAX.

Implemented on `runtime/v0-bootstrap`:
- `9f2d55f` — register exact `__p__fmode` and `__p__commode` providers alongside `__set_app_type`.
- `09187f2` — add a dedicated guest-owned CRT data region at `0x7ffd_c000`; pointer accessors return guest VAs, never host pointers. Add the retail `MOV ECX/EDX,[absolute]` and `MOV [EAX],ECX/EDX` forms.
- `d9f5a6d` — test both accessors' exact guest pointers and zero-argument ABI.
- `7d43bd6` — test retail global-to-CRT guest-pointer stores.
- `14a9a15` — print `_fmode` and `_commode` guest storage values in `boot-probe`.

Validation:
- CI for `7d43bd668ffc948cd88a6e48e6c74f1d75624195`: formatting, all-target tests, release build passed.
- The test suite at that commit includes 51 tests.
- CI for latest commit `14a9a151867413f19fa4f265f59dee8f1761e3c3`: success.
- Latest run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50640395099

### Next local retail validation

Pull the latest `runtime/v0-bootstrap` branch and run:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt --check
cargo test --all-targets
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 25
```

Expected evidence for 25 steps:
- `Approved guest imports bound: 3` (`__set_app_type`, `__p__fmode`, `__p__commode`).
- `EIP: 0x004c61a8`.
- `CRT guest _fmode [0x7ffdc000]` equals the DWORD read from retail VA `0x0056cbc4` (the PE virtual tail currently maps this as zero).
- `CRT guest _commode [0x7ffdc004]` equals the DWORD read from retail VA `0x0056cbc0` (also expected zero from the mapped virtual tail).
- The next instruction at `0x004c61a8` is `A1 88 C5 4C 00`, loading the IAT value for `MSVCRT.dll!_adjust_fdiv`. This is a data-import boundary, not another ordinary function call. Do not register it as a callable provider or allow CALL dispatch to treat a data pointer as a function.

The next investigation is the exact PE export classification and runtime storage semantics for `_adjust_fdiv`, then a separate typed guest-data binding path if confirmed. Preserve fail-closed function dispatch. Do not conflate function providers with imported data symbols.


## CRT data import: _adjust_fdiv — typed guest data binding implemented

Additional inspection of the supplied installer redistributable found:
- Archive member: `REDIST/DIRECTX6/DIRECTX/MSVCRT.DLL` in `REDIST.tar.gz` (271,632 bytes).
- PE32 image base: `0x78000000`.
- `__p__fmode`: export ordinal 111, RVA `0x3787`, bytes `B8 F8 01 04 78 C3` (returns guest DLL VA `0x780401f8`).
- `__p__commode`: export ordinal 106, RVA `0x378d`, bytes `B8 70 03 04 78 C3` (returns guest DLL VA `0x78040370`).
- `_adjust_fdiv`: export ordinal 155, RVA `0x40604`, located in the DLL `.data` virtual zero-fill tail. It is an exported data variable, not a callable function; initial mapped value is zero.

The runtime uses separate guest-owned data slots:
- `_fmode`: `0x7ffdc000`- `_commode`: `0x7ffdc004`
- `_adjust_fdiv`: `0x7ffdc008`

Implemented:
- `cc2757e` — add explicit data registrations to `GuestCallRegistry`, separate from callable provider registrations.
- `8a08c5d` — reject duplicate identities and guest-address collisions across callable/data registrations.
- `be90db9` — allow `bind_registered` to bind exact registered guest data targets as well as callable providers. Data entries remain in the exact IAT identity map but are not callable.
- `462185f` — implement retail `A1 moffs32`, `MOV ECX,[EAX]`, and `MOV [absolute],ECX` forms needed to copy the data variable into the retail global.
- `f465d87` — correct the CPU test's final EIP expectation.
- `6e30175` — test that `_adjust_fdiv` is a data target and is rejected by function-call resolution.
- `9440382` — report callable and data IAT binding counts separately.
- `c3b99fd` — clarify the IAT binding contract.

CI for `6e30175adb168c6a1ff469f2f41239d990162ab5` passed:
- formatting passed.
- `cargo test --all-targets`: **52 passed, 0 failed**.
- release build passed.
Run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50640614148

### Next retail probe boundary

Latest code is expected to bind four imports: three callable CRT providers (`__set_app_type`, `__p__fmode`, `__p__commode`) and one data import (`_adjust_fdiv`). The 28-instruction retail probe should reach EIP `0x004c61b5`, immediately before the relative CALL at that address:
- EIP `0x004c61b5`
- bound count: 4 (3 callable, 1 data)
- `_fmode` and `_commode` storage should match retail globals at `0x0056cbc4` and `0x0056cbc0`; both are in the retail image's zero-filled .data tail and should currently read zero.
- `_adjust_fdiv` guest storage should be zero, and the retail global at `0x00779ab0` should receive zero.

Run after pulling latest:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt --check
cargo test --all-targets
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 28
```

The next relative CALL at `0x004c61b5` is not yet implemented. Do not assume its target is a provider; decode the relative target and inspect the callee's first basic block before extending the CPU. Continue using retail evidence and keep data-import and callable-import handling distinct.


## Direct relative CALL/RET slice — CI green

The retail instruction at VA `0x004c61b5` is `E8 36 15 F4 FF`, a direct relative CALL. Its signed displacement resolves to VA `0x004076f0`, whose first byte is `C3` (RET). This was confirmed directly from the uploaded retail executable.

Implemented in `runtime/src/cpu.rs`:
- `CALL rel32` validates both the call target and return site as executable before pushing the return VA to guest stack and transferring EIP.
- `RET` reads the guest return VA, validates executable fetch before changing ESP, then restores control flow.
- Added a focused test verifying CALL/RET round-trip and ESP restoration.

Commit: `04c2579`.
CI run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50640760269
- rustfmt and format check passed.
- `cargo test --all-targets`: **53 passed, 0 failed**.
- release build passed.

### Next local retail probe

With all current changes pulled, run:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt --check
cargo test --all-targets
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 30
```

Expected at 30 instructions:
- EIP `0x004c61ba` (the direct call to `0x004076f0` and its immediate RET have completed).
- 4 imports bound: 3 callable, 1 data.
- `_fmode`, `_commode`, and `_adjust_fdiv` guest storage all read zero with current guest initialization.
- Retail globals `0x00779ab0`, `0x00779ab8`, and `0x00779abc` read zero, `0xffffffff`, and `0xffffffff`, respectively.

Next retail sequence begins with `A1 B4 9A 77 00` (load global `0x00779ab4`), `TEST EAX,EAX`, then conditional branch. If the global is zero, the path pushes guest callback VA `0x00472d30` and calls IAT slot `0x004cc58c`, confirmed as `MSVCRT.dll!__setusermatherr`. Its exact target DLL export is a one-argument setter that stores a user math-error handler pointer. Before implementing it, validate the branch semantics and confirm the callback target is executable. Do not implement the next call based only on its name.


## CRT math-error setter and zero-branch slice — CI green

The next retail IAT slot `0x004cc58c` was confirmed as `MSVCRT.dll!__setusermatherr`. The supplied redistributable's export body begins:
`8B 44 24 04 C7 05 E0 B0 03 78 00 00 00 00 A3 E4 FA 03 78 C3`
This reads one stack argument, clears the CRT's internal math-error flag, stores the handler pointer, and returns. The retail caller passes guest callback VA `0x00472d30`.

Implemented:
- `af926d1` — add exact one-argument `__setusermatherr` callable provider and store the callback pointer in `CrtState`.
- `9c2a0b8` — add the observed `TEST EAX,EAX` and short `JNZ rel8` forms, using ZF for the branch. Before invoking `__setusermatherr`, the CPU verifies that a non-null callback pointer targets executable guest code.
- CI run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50640904626
- Formatting passed; `cargo test --all-targets`: **55 passed, 0 failed**; release build passed.

### Next local retail probe

Latest branch now binds five imports: four callable CRT providers (`__set_app_type`, `__p__fmode`, `__p__commode`, `__setusermatherr`) and one data import (`_adjust_fdiv`).

Run:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt --check
cargo test --all-targets
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 36
```

Expected at 36 instructions:
- EIP `0x004c61d1`, immediately before the next relative CALL.
- `Approved guest imports bound: 5 (4 callable, 1 data)`.
- `CRT user math-error handler: Some(0x00472d30)`.
- The three CRT guest data slots remain zero after the retail copies.
- Retail globals `0x00779ab0`, `0x00779ab8`, `0x00779abc` are `0`, `0xffffffff`, `0xffffffff`.

Next direct CALL at `0x004c61d1` targets `0x004c6350`. That function pushes `0x30000` and `0x10000`, calls the `_controlfp` import thunk at `0x004c6376` (IAT slot `0x004cc574`), adds eight to ESP, and returns. The exact import is `MSVCRT.dll!_controlfp`, a two-argument CRT control-word API. Before implementing it, inspect the actual DLL function semantics and establish the guest floating-point control-word model; do not make it a no-op just to get past the call.


## Retail MSVCRT `_controlfp` + FF 25 import-thunk dispatch implemented

The user supplied PE-aware LLVM disassembly for the retail executable. It confirms:

```asm
004c6350: 68 00 00 03 00    push 0x30000
004c6355: 68 00 00 01 00    push 0x10000
004c635a: e8 17 00 00 00    call 0x004c6376
004c635f: 83 c4 08          add esp, 8
004c6362: c3                ret
004c6376: ff 25 74 c5 4c 00 jmp dword ptr [0x004cc574]
```

Caller:
- `0x004c61d1`: direct CALL to wrapper `0x004c6350`.
- `0x004c61d6`: continuation after wrapper returns.
- IAT slot `0x004cc574`: exact `MSVCRT.dll!_controlfp` import.
- Because x86 cdecl places the last pushed value at `[ESP+4]`, the provider receives `new=0x00010000` and `mask=0x00030000` (not the reverse). These are `_PC_53` and `_MCW_PC`.

Implemented on `runtime/v0-bootstrap`:
- `249484d` — register exact two-argument `MSVCRT.dll!_controlfp` provider at synthetic guest VA `0x7ffe0010`.
- `1462d3d` — add typed 32-bit provider return and x87 control-word state; implement masked update while excluding denormal exception mask bit `0x00080000`.
- `f661c31` — test cdecl argument order, precision mask behavior and denormal-mask exclusion.
- `4fa89f5` — implement `FF 25 disp32` import-thunk tail-jump dispatch with exact IAT identity validation; preserve the existing caller return address and ESP; test successful and rejected dispatch.
- `4e40704` — print the CRT x87 control word and update the probe boundary description.

The default modeled x87 control word is `0x0009001f`. The retail request selects 53-bit precision using mask `0x00030000`; with that initial state the resulting word remains `0x0009001f`. The provider returns the resulting 32-bit word in EAX. The `FF 25` thunk does not push or pop anything: it reads the existing return VA from `[ESP]`, reads cdecl arguments from `[ESP+4]` and `[ESP+8]`, validates the exact import/provider and executable return site, invokes the provider, then resumes at the existing return VA. Unsupported or mismatched IAT targets fail closed.

### Validation required after pull

These changes have been committed remotely but have **not yet been validated in the user's local checkout**. Pull and run:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
git log -8 --oneline
cd runtime
cargo fmt
cargo fmt --check
cargo test --all-targets
cargo build --release
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 43
```

Expected probe boundary after 43 executed instructions:
- The wrapper CALL, two pushes, CALL to the import thunk, `FF 25` provider dispatch, `ADD ESP,8`, and wrapper RET have all completed.
- EIP should be `0x004c61d6`, immediately after the wrapper call.
- Exact import count should now be 6: 5 callable CRT providers and 1 data import.
- CRT app type should remain `Gui`.
- User math-error handler should remain `Some(0x00472d30)`.
- CRT x87 control word should be `0x0009001f`.
- ESP should be restored to its value at the wrapper's call site after the wrapper's cdecl cleanup and RET.

If the probe stops at a different EIP or errors, capture the complete output; do not increase the step budget until the failure is understood. Passing unit tests/release build is not evidence of retail execution. After the 43-step retail probe passes, inspect the next instructions from `0x004c61d6` and the next helper/thunk before extending the interpreter. Keep all changes on `runtime/v0-bootstrap`; do not touch `main`.

## FF 25 provider-return stack correction — committed, local validation pending

The first retail probe after the _controlfp/FF 25 implementation failed with:

    guest address 0x00030000 is below image base

Inspection of the retail wrapper and interpreter showed the exact cause:

- The wrapper's CALL 0x004c6376 pushes its return VA (0x004c635f).
- The import thunk executes FF 25 [0x004cc574], tail-jumping to the registered _controlfp provider.
- The provider must return as if executing RET: consume the caller's return VA, then resume at 0x004c635f.
- The previous interpreter resumed at the return VA but incorrectly left the return VA on the stack.
- The wrapper's ADD ESP,8 then skipped the return VA and first argument, leaving 0x00030000 for the wrapper's RET. The image mapper correctly rejected that non-image value as an instruction address.

Fix committed:

- 885413b0a129e3fa9a74241366a6a70e1bafba8b — FF 25 provider dispatch now advances ESP by four bytes after successful provider invocation, consuming the caller-owned return address. The cdecl arguments remain for the caller's ADD ESP,8. FF 15 behavior is unchanged.
- Renamed and updated the _controlfp thunk regression test to assert that ESP advances by four bytes after successful FF 25 dispatch while EAX and the control word remain 0x0009001f.
- Rejected/unregistered target paths still fail before changing ESP or CRT state.

The local retail probe, formatting, tests and release build have NOT yet been rerun against this commit. Next action from the user's active checkout:

    cd ~/Desktop/HW/reco-recomp
    git pull --ff-only origin runtime/v0-bootstrap
    cd runtime
    cargo fmt
    and cargo fmt --check
    and cargo test --all-targets
    and cargo build --release
    and cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 43

Expected retail result remains EIP 0x004c61d6 after 43 executed instructions, with the wrapper's stack cleanup and RET completed. This is an expectation to verify, not a claimed result. If the probe reaches that boundary, inspect the next retail instructions before implementing anything else. Keep all work on runtime/v0-bootstrap; never modify main.

## Native MFC42 guest execution + broadened x86/runtime bootstrap — 2026-12-20 session

Branch: `runtime/v0-bootstrap`. Baseline before this session: `f356446` (FF25 provider-return stack correction merged after resolving formatting-only local changes safely).

### What changed

- Loaded the genuine PE32 `MFC42.DLL` candidate as a native guest module via `--module MFC42.DLL=<path>`:
  - candidate path used locally: `~/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll`
  - SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`
  - maps at preferred base `0x5f400000`; Recoil's 193 MFC ordinal imports bind to executable/data exports only after verifying the target section; no host pointers are exposed.
  - MFC's 510 imports without explicit providers get unique synthetic fail-closed trap addresses; invoking one fails with the exact import identity.
- Extended `MappedImage` to support multiple non-overlapping mapped modules sharing checked guest fetch/read/write/permission logic.
- Fixed import-directory parsing compatibility for real linkers whose `SizeOfDirectory[IMPORT]` includes trailing bytes (MFC42 has size `0x94`); still requires a null terminator within complete descriptors.
- Generalized CPU execution substantially:
  - real stack semantics for provider/native guest dispatch, stdcall argument cleanup, provider dispatch by direct synthetic target as well as IAT slot identity, `_EH_prolog` emulation, `_initterm` guest callback scheduling with a runtime return sentinel.
  - 32-bit ModRM/SIB effective addressing (including absolute, EBP/ESP-relative, indexed memory), 8/16/32-bit MOV variants, 16-bit operand override on MOV/ALU immediates, LEA, PUSH/POP, INC/DEC, ADC/SBB, IMUL/MUL, DIV/IDIV, NEG/NOT/TEST, shifts/rotates, near/short conditional branches, LEAVE, MOVZX/MOVSX, string ops with REP/REPE/REPNE (STOS/MOVS/LODS/SCAS/CMPS), and a minimal x87 FPU stack/control implementation (FLD/FST/FSTP/FMUL/FADD/FSUB/FDIV/FXCH/FCOMP/FNSTSW/FNSTCW/FLDCW/common constants/math helpers).
- Added runtime providers and guest-state modeling for:
  - MSVCRT: `_initterm`, `__getmainargs`, `_acmdln`, `_setmbcp`, `_onexit`, `_EH_prolog`, ctype family, malloc/calloc/realloc/free/_msize/_strdup, memset/memcpy/memmove/memcmp/strlen/strcpy/strcmp/strchr/strrchr/_mbsinc/_mbschr/_mbsrchr.
  - KERNEL32: TLS alloc/get/set/free, critical sections, Global/Local allocator family with a growable synthetic guest heap at `0x60000000`, GetVersion (modeled as NT 4.0 `0x05650004`), GetCurrentProcess/Thread(Id), lstr* string APIs, GetStartupInfoA, GetModuleHandleA/GetModuleFileNameA/GetCommandLineA, SetErrorMode, LoadLibraryA (returns existing module base or 0 for optional DLLs), PE resource lookup (FindResourceA/LoadResource/LockResource/SizeofResource) and resource-backed LoadStringA.
  - GDI32/USER32 startup providers: GetStockObject, LoadBitmapA, LoadIconA/LoadCursorA, brush/pen/font/DC creation and selection/deletion, GetSystemMetrics, GetCursorPos, SetWindowsHookExA/UnhookWindowsHookEx, FindWindowA, GetClassInfoA, RegisterClassA/Ex, RECT helpers.
  - MSVCP50: `_Lockit` constructor/destructor no-ops with thiscall/ECX preservation.
- Added regression tests for module memory mapping/overlap rejection, 16-bit word stores, REP STOSD, x87 round-trip, and stdcall provider stack cleanup.

### Validation actually run

```fish
cd ~/Desktop/HW/reco-recomp/runtime
cargo test
# 67 passed; 0 failed

cargo build --release
# succeeded (warnings only)

cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 1000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll"
```

Actual retail result: reached `EIP 0x004c6140` entry startup, ran MFC42 global constructors and CRT startup through `WinMain`, executed **23,193 instructions**, bound 335 guest imports (329 callable, 6 data), and stopped fail-closed at:

```text
EIP: 0x004a5805
error: import dispatch ... rejected MSVCRT.dll!freopen: ProviderNotRegistered
```

The failing instruction is `FF D3` (`call ebx`, where `EBX` was loaded from IAT slot `0x4cc51c` = `MSVCRT.dll!freopen`). Recoil is attempting to redirect `stdout` (`_iob + 0x40`) to a log file with mode string `"w"` at `0x4da248`.

### Current blocker / next exact task

Implement minimal MSVCRT file I/O providers with real guest file-handle modeling (never host FILE* pointers in guest memory): `freopen`, `fopen`, `fclose`, `fwrite`, `fread`, `fgets`, `fputs`, `fflush`, `feof`, `ferror`, `fseek`, `ftell`, `remove`, plus `GetTempPathA` (called on the fallback path immediately after at `0x4a5817`). For startup logging, `freopen(filename, "w", stdout)` only needs to return a valid guest FILE* handle stored in the existing `_iob`/stdout stream slot so the game's logging writes succeed; map file paths into a controlled host directory under the runtime workspace (or `/tmp` for probe) without modifying retail assets. Then rerun the same 1,000,000-step retail probe and continue to the next observed boundary.

### Unresolved assumptions / notes

- `MFC42.DLL` candidate provenance/ABI compatibility is still validated only by successful execution progress and 193/193 ordinal mapping; do not assume it is the exact retail-distribution build.
- `GetVersion` currently returns Windows NT 4.0 profile; adjust only with evidence if a Win9x-specific path is required.
- Guest heap is bump-only (no reuse of freed blocks) and capped at 256 MiB; enough for bring-up, revisit if game allocations require reuse.
- Providers not yet implemented remain bound as identity-specific synthetic traps, so failures remain explicit and fail-closed.

## File I/O, printf formatting, DirectDraw enumeration — 2026-12-20 follow-up

- Implemented guest file I/O providers (`freopen`, `fopen`, `fclose`, `fwrite`, `fread`, `fgets`, `fputs`, `fflush`, `fprintf`, `printf`, `GetTempPathA`) with guest FILE* handles mapped to host files under `RECOIL_RUNTIME_FS` or `/tmp/recoil-runtime-fs` (never host pointers in guest memory; retail assets are not modified). Added `_iob` data binding at guest address `0x7ffdc400`.
- Implemented variadic printf/fprintf formatting via `GuestCallFrame.argument_base` for `%s/%c/%d/%i/%u/%x/%X/%p/%f/%g` with width/precision/flags; unsupported conversions fail explicitly.
- Added `strncpy`, `strncat`, `_strnicmp`.
- Generalized provider-triggered guest callback scheduling to support argument frames and final EAX (used by `DirectDrawEnumerateA` callback with `lpGUID=NULL`, driver description `"Primary Display Driver"`, name `"display"`).
- Implemented `DDRAW.dll!DirectDrawEnumerateA`; the retail program prints:
  `ENUMERATE GRAPHICS DEVICES...` and `0: Device [display] - Primary Display Driver`.

Validation:
- `cargo fmt --check` passed.
- `cargo test`: 67 passed; 0 failed.
- `cargo build --release`: succeeded.
- Retail probe with MFC42 module now executes **23,538 instructions** and stops at:
  `EIP 0x004c63de: DDRAW.dll!DirectDrawCreate` (ProviderNotRegistered), after `recoil.err` creation and DirectDraw device enumeration.

Next exact task: implement the DirectDraw compatibility boundary (`DirectDrawCreate`, COM object/vtable in guest memory, `IDirectDraw` core methods and surface creation/display mode/cooperative level enough for startup) and continue the retail probe. Preserve all fail-closed identity and no-host-pointer rules.

## DirectDraw compatibility boundary initial bring-up — 2026-12-20

Implemented guest-memory COM object/vtable support for `DDRAW.dll`:

- `DirectDrawCreate` (stdcall 3): allocates guest COM object + 24-entry vtable, writes guest executable provider addresses only, stores object in caller `lplpDD`, returns `DD_OK` (0).
- `IDirectDraw` vtable methods implemented so far:
  - `QueryInterface` (index 0): recognizes IID_IUnknown, IID_IDirectDraw, IID_IDirectDraw2; writes `ppv = this`; returns `S_OK`; unknown returns `E_NOINTERFACE` (`0x80004002`).
  - `AddRef`/`Release` (indices 1/2): return 1 / 0.
  - `GetCaps` (index 11): preserves/sets `DDCAPS.dwSize=0x17c` and returns `DD_OK`.
  - `GetAvailableVidMem` (index 23, IDirectDraw2 extension): writes 16 MiB total/free and returns `DD_OK`.
  - `SetCooperativeLevel` (index 20): returns `DD_OK`.
  - all other vtable slots remain explicit fail-closed traps with method name diagnostics.
- Added `MSVCRT.dll!sprintf` using the existing guest varargs formatter.
- Added regression test for DirectDrawCreate guest object layout/vtable/refcount/stdcall cleanup.

Validation:
- `cargo fmt --check`: passed
- `cargo test --all-targets`: 68 passed, 0 failed
- `cargo build --release`: succeeded
- Retail probe now executes **24,082 instructions**, still prints DirectDraw enumeration output, passes DirectDrawCreate/QueryInterface/GetCaps/GetAvailableVidMem/SetCooperativeLevel, and stops at:
```text
EIP: 0x5f409db1 (MFC42.DLL)
error: provider invocation ... USER32.dll!CreateWindowExA: UnimplementedProvider
```

Next blocker/task: implement USER32 window-creation compatibility needed by MFC (`CreateWindowExA`, window classes already tracked, MFC CBT hook / WndProc message flow likely needed for CWnd attachment). Do not fake HWND success without the WndProc/hook path required by MFC; inspect MFC call path at `0x5f409db1` and implement minimal hook/WM_NCCREATE/WM_CREATE dispatch using the existing provider guest-callback mechanism.

## USER32 window creation and MFC bring-up — 2026-12-20

Implemented the observed MFC window-creation path:

- `USER32.dll!CreateWindowExA` (stdcall 12): validates class lookup via `RegisterClassA` tracking, creates guest HWND handle, writes guest `CREATESTRUCTA`/`CBT_CREATEWND` structures, invokes the registered `WH_CBT` hook (id 5) through the guest callback mechanism, and returns the HWND. When class WndProc is guest executable code it also queues `WM_NCCREATE`/`WM_CREATE`; when the stored WndProc is the synthetic `DefWindowProcA` provider address, only the CBT hook is dispatched and the synthetic messages are skipped provisionally.
- Added `USER32.dll!DefWindowProcA` (returns 1 for WM_NCCREATE, 0 otherwise), `GetParent`, `SetWindowLongA`/`GetWindowLongA` with guest window-proc and per-window property maps, `CallNextHookEx`, `LoadMenuA`, `SetMenu`, `RemoveMenu`, `GetSubMenu`.
- Added `KERNEL32.dll!InterlockedIncrement`/`InterlockedDecrement`.
- Added `MSVCRT.dll!strtok`, `strncmp`, `atoi`/`atol`.
- Added x86 `0F AF` (`IMUL r32,r/m32`) and `0F 90..9F` (`SETcc r/m8`).
- Added regression test for `DefWindowProcA` and `SetWindowLongA` window-proc behavior.

Validation:
- `cargo fmt --check`: passed
- `cargo test --all-targets`: 69 passed, 0 failed
- `cargo build --release`: succeeded
- Retail probe: **26,449 instructions**, final EIP `0x5f401ddd`, stops fail-closed at `MSVCRT.dll!_ismbcdigit` (UnimplementedProvider). DirectDraw enumeration, DirectDrawCreate/SetCooperativeLevel, MFC `WinMain`, `CreateWindowExA`, CBT hook, window subclassing, and menu APIs have executed.

Next blocker/task: implement `_ismbcdigit` (and nearby `_ismbcspace`-style ctype helpers) using the existing ctype provider; continue the retail probe and handle the next observed boundary. Also revisit real `WM_NCCREATE`/`WM_CREATE` delivery and provider-target callbacks when the trace demonstrates message handling is required.

## CRT ctype/vsprintf and window text/menu follow-up — 2026-12-20

- Added observed MBCS ctype providers (`_ismbcdigit`, `_ismbcspace`, `_ismbcalpha`, `_ismbcupper`, `_ismbclower`) using the existing CtypeKind implementation.
- Reworked printf formatting vararg access so `MSVCRT.dll!vsprintf` reads from a guest `va_list` pointer; printf/fprintf/sprintf behavior preserved.
- Added `USER32.dll!SetWindowTextA` (returns TRUE).
- Verified `CBT_CREATEWND` layout remains `{ lpcs, hwndInsertAfter }` (8 bytes) and `CREATESTRUCTA` remains 48 bytes; the previously noted layout concern was already correct in code.
- Retail probe now executes **26680 instructions**, EIP **0x00430551**, stopping fail-closed at `USER32.dll!CheckMenuItem` (UnimplementedProvider).
- Tests: 69 passed; release build succeeded; formatting checked.
- Next exact task: implement observed menu/message-loop API(s) starting with `CheckMenuItem` (and any `EnableMenuItem`/`GetMenu`/`ShowWindow` calls reached), then continue toward DirectDraw surface creation/display mode and first frame.

## Menu model, window callback correctness, and menu bring-up — 2026-12-20

- Fixed `GetModuleHandleA(NULL)` to return the main executable base (`0x00400000`) instead of the first alphabetically keyed module (`mfc42.dll`, which had misdirected `LoadMenuA` to the MFC module).
- Implemented a real minimal guest menu model:
  - `LoadMenuA` parses the actual PE `RT_MENU` resource template (`MYMENU`, 4 root popups: Game/Campaigns/Options/Help) into nested guest menu objects keyed by stable guest handles.
  - Handles after `LoadMenuA` are looked up in `CrtState.menus`; `GetSubMenu` returns actual child menu handles (0 when absent).
  - `SetMenu` validates window/menu existence and records `window_menu`.
  - `RemoveMenu` removes by position or item ID and returns false when absent.
  - `CheckMenuItem` looks up by ID/position, updates persisted `MF_CHECKED` state, returns previous state (`0x8`/0) or `0xFFFFFFFF` on failure.
- Reworked `CreateWindowExA` callback semantics:
  - new `ProviderReturn::WindowCreation` carries hwnd/create_struct/hook call;
  - CPU continuation state machine runs the CBT hook first, re-reads effective `window_proc` after the hook (subclassing), dispatches `WM_NCCREATE`, checks its return value (failure destroys window and returns NULL), then dispatches `WM_CREATE`, checks failure, and only then returns the HWND;
  - preserves individual guest callback return values in EAX between phases.
- Added real `SetWindowTextA` storage in `CrtState.window_text` (still no GetWindowTextA yet; provider remains incomplete list).
- Added `GetWindowLongA/SetWindowLongA`, `GetParent`, `CallNextHookEx`, `CallWindowProcA` (synthetic DefWindowProc path), `LoadMenuA`, `SetMenu`, `RemoveMenu`, `GetSubMenu`, `CheckMenuItem`, `SetWindowTextA`, `PostMessageA` queueing, `GetClientRect/GetWindowRect`, deferred window position APIs, `GetTopWindow`, `GetWindow`, `ADVAPI32!RegOpenKeyExA` (key-not-found) and `RegCloseKey`.
- Added x86 `0F AF` / `0F 9x` / `A8-A9` support, MBCS ctype helpers, `vsprintf`, `strtok`, `strncmp`, `atoi/atol`.
- Added focused regression tests for menu relationships/CheckMenuItem and for window creation callback re-evaluation + WM_NCCREATE failure.

Validation actually run:
- `cargo fmt --check`: passed
- `cargo test --all-targets`: **71 passed, 0 failed**
- `cargo build --release`: succeeded
- Retail probe: **29,248 instructions**, final EIP `0x5f4120a7`, next blocker `USER32.dll!SystemParametersInfoA` (UnimplementedProvider). Game still stops before creating any visible framebuffer/menu frame.

Next exact task: implement observed `SystemParametersInfoA` query (SPI_GETWORKAREA etc.) with real guest output writes; continue tracing toward DirectDraw surface/display mode and the genuine menu frame. No menu frame has been rendered yet.

## Window creation semantics, DirectX detection, game assets/file IO — 2026-12-20

- Fixed `WM_CREATE` semantics in `cpu.rs`: zero now means success, `-1 (0xFFFFFFFF)` means failure/destroy; `WM_NCCREATE` zero still fails. Updated regression test to cover WM_NCCREATE failure, hook effective-WndProc re-evaluation, WM_CREATE zero success and WM_CREATE -1 failure.
- Implemented `USER32!SystemParametersInfoA` SPI_GETWORKAREA (0x30) writing a real `RECT`.
- Implemented DirectX detection prerequisites:
  - synthetic DDRAW/DINPUT module handles via `LoadLibraryA`/`GetProcAddress`;
  - `GetVersionExA` now reports Windows 2000 profile (5.0.2195, VER_PLATFORM_WIN32_NT) consistent with `GetVersion` 0x08930005;
  - `CreateSurface` creates a guest COM surface object with guest vtable (IUnknown QueryInterface/AddRef/Release implemented; remaining surface methods fail-closed traps).
- Implemented `MSVCRT!_stat`, `_access`, `_splitpath`, `_stricmp`; mapped read-only asset lookups to the retail executable directory (writes/log files still go to `/tmp/recoil-runtime-fs`; retail directory is not modified).
- Implemented `GetLogicalDriveStringsA` (C: and D:), `GetDriveTypeA` (D: = CDROM 5), enabling Recoil's CD check and intro video lookup (`video\intro_01.avi` exists in the retail folder).
- Automatically loads sibling `messages.dll` native PE32 module (base `0x10000000`, export `ZLocGetID`), added PE export-by-name parsing, `GetProcAddress`, `FreeLibrary`, and `FormatMessageA` parsing RT_MESSAGETABLE resources with insert substitution. Removed the false "DirectX version 6 required" error path.
- Added `KERNEL32` file APIs `CreateFileA`, `ReadFile`, `CloseHandle`, `SetFilePointer`, `GetFileSize`, plus `QueryPerformanceFrequency/Counter`, `GetThreadPriority/SetThreadPriority`, `GlobalMemoryStatus`, `GetLastError/SetLastError`, `OutputDebugStringA`, `MessageBeep`, `GetLogicalDriveStringsA`, `GetDriveTypeA`, `FreeLibrary`.
- Added CPU support: `CDQ/CWDE`, `PUSHF/POPF`, `CPUID`, `RDTSC`, 8-bit ALU reg/mem opcodes, `0F AF` IMUL, `SETcc`, `QPC` synthetic timing; added `MessageBoxA` headless logging/IDOK and `DSOUND.dll!#1` failure HRESULT (audio optional path).

Validation actually run:
- `cargo fmt --check`: passed
- `cargo test --all-targets`: **71 passed, 0 failed**
- `cargo build --release`: succeeded
- Retail probe: **153,681 instructions**, final EIP `0x00407abb`, stops fail-closed at `ADVAPI32.dll!GetUserNameA` (UnimplementedProvider). Game passed DirectDraw/DirectInput version check, CD/intro checks, messages.dll localization, menu resource load and substantial startup initialization. No framebuffer/menu frame yet.

Next task: implement observed `GetUserNameA` (write guest username + size) and continue the trace; prioritize reaching DirectDraw surface creation/display mode and actual menu rendering.

## GDI rendering, message pump, and genuine retail frame — 2026-12-20

- Implemented message pump and window hierarchy in `runtime/src/dispatch.rs`:
  - `CrtState.message_queue` (`VecDeque<GuestMessage>`), synthetic startup burst, timer messages, `PeekMessageA`/`GetMessageA`/`TranslateMessage`/`DispatchMessageA`/`SendMessageA` using guest callback sequencing.
  - Window tree/state (`window_parent`, `window_id`, `window_style`, `window_enabled`, `window_visible`, `focused_window`, `paint_contexts`, `DESKTOP_WINDOW_HANDLE = 0x7ffe1000`), plus `GetDlgItem`, `GetDlgCtrlID`, `GetFocus`/`SetFocus`, `GetForegroundWindow`/`SetForegroundWindow`, `EnableWindow`/`IsWindowEnabled`, `ShowCursor`, `GetLastActivePopup`, `IsIconic`, `DestroyWindow`, `GetDC`/`ReleaseDC`, `ClientToScreen`/`ScreenToClient`, `IntersectRect`, `SetDlgItemTextA`, `GetDesktopWindow`, `GetActiveWindow`, `IsWindowVisible`, `GetWindowThreadProcessId`, `BeginPaint`/`EndPaint` (64-byte `PAINTSTRUCT`), `GetWindow(desktop, GW_CHILD)`.
- DirectDraw COM objects (guest memory + guest vtables only): `IDirectDraw` `0x7ffe0300` (24), `IDirectDraw2` view `0x7ffe0520` (24), surfaces `0x7ffe0400` (64), palettes `0x7ffe0500` (7); side tables in `DdrawState` (`surfaces`, `palettes`, `views`, `primary`). Surface create, lock/unlock, blit, flip, surface desc, display mode, palette and cooperative level operations implemented; defaults to 1024x768x16.
- GDI subsystem in `CrtState.gdi_objects` (`GdiObject::{Dc,Bitmap,Font,Other}` with `GdiDc`, `GdiBitmap`, `GdiFont`):
  - `CreateCompatibleDC`, `CreateCompatibleBitmap`, `CreateFontA`/`CreateFontIndirectA`, semantic `SelectObject`, `GetObjectA` (BITMAP 24 bytes / LOGFONTA 60 bytes), `GetDeviceCaps`, `GetSystemPaletteEntries`, `BitBlt`/`StretchBlt` (SRCCOPY, 32/16/8bpp conversion), `SetTextColor`, `SetBkColor`, `SetBkMode`, `GetTextMetricsA` (56-byte `TEXTMETRICA`), `GetTextExtentPoint32A`, `DrawTextA` (measurement/DT_CALCRECT/line counting; glyph rasterization not yet implemented — placeholder metrics only).
  - `LoadBitmapA` parses the real PE `RT_BITMAP` resource (BIH, palettes, bottom-up/top-down rows, 1/4/8/16/24/32bpp) into a `GdiBitmap` with a guest pixel buffer. Previously `LoadBitmapA` returned an untracked generic handle; `GdiSelectObject` saw `0x70000020` as unknown, which blocked `StretchBlt` with `blit source DC has no bitmap`.
- Window/paint DCs target the DirectDraw primary surface in `gdi_blit`; memory DCs read/write the selected bitmap.
- Added framebuffer evidence dump at probe end in `runtime/src/cpu.rs`: writes primary surface as binary PPM to `/tmp/recoil-frame.ppm` and prints mode/surface/framebuffer summary.

Validation actually run:
- `cargo fmt`: passed (re-run `cargo fmt --check` before finalizing)
- `cargo test --all-targets`: **76 passed, 0 failed**
- `cargo build --release`: succeeded
- Retail probe command:
  `cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 2000000 --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll"`
- Retail probe result:
  - **2,000,000 instructions executed**, final EIP `0x0048ae8b`, stopped on instruction budget (not an unsupported instruction/provider).
  - DirectDraw state: mode `1024x768x16`, 1 surface, primary `0x602ae160` (1024x768 16bpp pitch=2048 pixels=0x6012e060 caps=0x200).
  - Framebuffer: wrote `/tmp/recoil-frame.ppm` (1024x768, **324,984 non-black pixels**), converted to `/tmp/recoil-frame.png` for visual inspection. The image contains the genuine retail Recoil startup/splash artwork rendered through the game's own GDI paint path (`0x00443900` etc.).
  - **This is not the main menu** — no main menu frame has been reached/rendered yet. No glyph rasterization exists yet (`DrawTextA` only measures), so menu text cannot render until a rasterizer/system font is added.

Probe-loop observation:
- After the initial `WM_PAINT` and splash frame, the game spins its MFC message loop (`0x00442d3d` -> `PeekMessageA` returns 0 -> `0x00442d72` -> `0x48ae70`), repeatedly calling `0x48ae70` with `[0x56aa28] == 0`; it returns immediately and the loop cycles without advancing the splash animation or reaching menu selection. `0x48ae70` appears to be a timing/wait helper gated by `0x56aa28` (likely set by a timer/thread/input event not yet modeled). Investigate `0x56aa28` and the loop condition; do not fake progress.

Next exact steps:
1. Remove any remaining debug printing (none expected after cleanup), keep `cargo fmt --check`, all 76+ tests, release build green.
2. Diagnose why the frame loop spins at `0x442d3d`/`0x48ae70` with `[0x56aa28] == 0` (check `SetTimer`/timer messages, multimedia timers, thread priority, or input events that would set the flag / advance splash timing).
3. Implement glyph rasterization for `DrawTextA` (and any `TextOutA`/`ExtTextOutA` reached) so menu labels and buttons draw real pixels, with a built-in deterministic bitmap font at minimum; add focused tests.
4. Add focused regression tests for message pump, DirectDraw surface lock/blt/flip/desc/display-mode/palette, GDI DC/bitmap/blit, and `LoadBitmapA` resource parsing.
5. Continue retail probe toward the genuine main menu; only claim menu rendered when a new `/tmp/recoil-frame.ppm`/screenshot visibly shows the menu, and preserve that evidence.


## Runtime takeover continuation — filesystem isolation, retail menu decoding, and next trace — 2026-12-20

Current branch: runtime/v0-bootstrap. Latest source work is committed on this branch. Do not modify main.

### Commits added after the 6968189 splash milestone

- 3047db97 — fix: isolate writable guest asset opens.
- 6a53bc86 — research: trace retail screen initialization and startup loop.
- 138e1905 — fix: isolate append-only guest file access.
- 79cf0b70 — fix: decode classic popup menu labels correctly.
- 303a3620 — fix: use no-command sentinel for popup menu items.
- 23bffa4b — docs: record complete retail menu and GAMEBMP resource.

The user’s diagnostic tracing and one-shot input experiment were committed separately as b3795ce ("some incomplete"). The local working tree had matched origin after that push.

### Filesystem write-isolation fix

The retail asset directory must remain read-only from the guest's perspective. Writable opens now use a private copy under RECOIL_RUNTIME_FS (default /tmp/recoil-runtime-fs):

- CRT fopen modes r+ and a/a+ copy an existing retail asset before opening it writable; plain r can continue to read the retail asset.
- CreateFileA OPEN_EXISTING and OPEN_ALWAYS with write intent copy an existing asset into the runtime filesystem first.
- TRUNCATE_EXISTING copies an existing retail asset before truncating the runtime copy.
- FILE_APPEND_DATA (0x4) is treated as write access and uses append semantics when it is the only write right.

Regression coverage checks that r+, append, OPEN_EXISTING, OPEN_ALWAYS, and TRUNCATE_EXISTING do not modify the retail source asset. These changes passed the GitHub Actions Rust workflow (formatting, tests, release build).

### Retail popup-menu parser correction

The actual RT_MENU resource MYMENU uses the classic MENUITEMTEMPLATE format. For MF_POPUP items, the second WORD is the first UTF-16 character of the popup label, not a command ID. The old parser incorrectly treated it as an ID and dropped the first character.

The parser now reconstructs labels and assigns the Win32 no-command-ID sentinel u32::MAX to popup items. A regression test covers both an ampersand-prefixed popup label and a popup whose first letter is stored in that second WORD.

The retail resource inventory is documented in runtime/docs/RETAIL_MENU_RESOURCE.md. Recovered top-level labels:

- &Game
- Campaigns
- &Options
- &Help

The full nested menu tree and command IDs are recorded in that document. The resource is RT_MENU type 4, name MYMENU, language 0x0409, data RVA 0x0037a530, size 976 bytes.

### GAMEBMP resource

The retail executable also contains RT_BITMAP type 2, name GAMEBMP, language 0x0409, data RVA 0x0037cd20, size 308266 bytes. It is a 640x480, 8bpp, uncompressed DIB with a 256-entry palette. It contains Recoil title/vehicle artwork and EA/Zipper branding.

The OpenCode API trace records USER32 LoadBitmapA with the GAMEBMP resource name during the painting path. This confirms the resource-loading call is reached; it does not by itself prove the bitmap was fully blitted in that specific trace. No retail asset binary was added to the repository.

### Startup-loop analysis — evidence vs hypothesis

New detailed analysis: runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md.

Observed from the recorded two-million-instruction run:

- The app reaches its message loop and renders genuine retail splash artwork.
- App/screen-manager object observed at 0x004f3ca8.
- Current screen index at +0xc8 is -1.
- Active flag at +0xd0 is observed as 1.
- Pending event count at +0x144 is 0 at the idle check.
- 0x442d00 is the message-loop routine; 0x442d3d calls PeekMessageA; 0x442d72 is the no-message path; 0x443140 checks the active screen; 0x442d91 checks pending events.

DirectPlay is a separate polling subsystem:

- 0x48ae70 returns immediately when global 0x0056aa28 is zero.
- 0x489d00 sets that flag only after 0x48b730 succeeds.
- 0x48b730 calls OLE32 CoInitialize and CoCreateInstance for CLSID_DirectPlay d1eb6d20-8923-11d0-9d97-00a0c90a43cb and IID_IDirectPlay4A 0ab1c531-4745-11d1-a7a1-0000f803abfc.
- The captured two-million-instruction API trace does not show CoInitialize or CoCreateInstance. Do not claim DirectPlay initialization failure is the main-menu blocker until a new trace proves that path is reached.

The immediate observed idle state is: no selected screen and no pending screen/event work. The exact reason the initial screen is not selected remains unresolved.

### New diagnostic instrumentation

runtime/src/cpu.rs now traces additional EIPs and state around:

- Screen setup: 0x42e220, 0x42e4ad, 0x42e4d0, 0x42e490.
- Window/application startup: 0x42e520, 0x42e5da, 0x4308c0.
- DirectPlay path: 0x430d80, 0x430da2, 0x430dde, 0x430ee3, 0x489d00, 0x489d32, 0x489d3f, 0x489e10, 0x48b730, 0x48ae70.
- Screen/event manager: 0x442c00, 0x442c10, 0x442c3f, 0x442d00, 0x442d3d, 0x442d72, 0x442d91, 0x442fbc, 0x443140, 0x443160, 0x4432e8.

The trace includes registers, stack arguments, app fields +0xc4/+0xc8/+0xd0/+0xd4/+0xd8/+0x118/+0x120/+0x124/+0x128/+0x12c/+0x140/+0x144/+0x14c, and DirectPlay globals 0x56aa28/0x56aaf0.

### Validation

Latest code-changing commits passed the GitHub Actions workflow "Recoil runtime":
- rustfmt applied and formatting verification passed.
- cargo test passed: 78 tests, 0 failed.
- cargo build --release succeeded.

The docs-only 23bffa4b commit was queued for the same workflow at the time of this handoff update. Existing compiler warnings are non-fatal.

### Next work

1. Continue the retail startup analysis from the new trace. Do not fabricate a screen, force DirectPlay success, or inject events as proof of natural progress.
2. Determine whether 0x42e4d0 / 0x442c10 / 0x443160 execute, and whether the initial event count at +0x144 increments.
3. Determine why current screen index +0xc8 remains -1.
4. Only investigate/implement OLE32/DirectPlay if the new trace reaches 0x430d80/0x430da2.
5. Add focused tests for message pump, DirectDraw, GDI, resource parsing, and glyph rendering. DrawTextA still measures text but does not rasterize glyphs.
6. Keep retail asset writes isolated. Never modify the uploaded retail executable, game assets, saves, Wine prefix, or main branch without explicit approval.


## Follow-up static lead — screen activation callback — 2026-12-20

Commit 187b8ed6 adds the next set of EIP watchpoints and updates runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md.

New disassembly finding from the uploaded retail executable:

- 0x409180 is a likely screen-activation callback.
- It calls 0x4434b0 with app manager 0x004f3ca8 and activation value 1.
- It sets global 0x004f3d7c = 1.
- It queues an event through 0x443160 with object pointer 0x004f3e78.
- Adjacent 0x409160 appears to be the deactivation counterpart.
- 0x430250 constructs a screen-like object through 0x4437d0 using the string "recoil" at 0x004dcd4c.

This is a stronger static candidate for the missing initial screen event than the DirectPlay poller. It remains a hypothesis until a runtime trace shows 0x409180 executing naturally. The CPU EIP trace now watches 0x409160/0x409180/0x4091a5, 0x430250/0x430277 and the screen manager/event functions, and logs globals 0x004f3d7c and 0x004f3e78.

Latest branch HEAD at this update: 187b8ed6f114980828f6586c709a71a26c68d925.

Latest code validation:
- GitHub Actions "Recoil runtime": success.
- rustfmt verification: success.
- Tests: 78 passed, 0 failed.
- Release build: success.

Next test when the PC is available: run RECOIL_API_TRACE=1 and RECOIL_EIP_TRACE=1 and check whether 0x409180 runs, whether 0x443160 increments the app event count at +0x144, and whether current screen index +0xc8 changes from -1. Do not invoke the callback artificially.


## Latest continuation — event producer cross-references — 2026-12-20

Follow-up commits:
- 330f8a14 — research: trace retail event queue producers.
- 667351d6 — research: trace retail screen event object construction.
- 1858d013 — docs: clarify screen callback constructor evidence.
- de434e7a — docs: refresh runtime README for current boot milestone.

The retail disassembly contains multiple call sites that enqueue type-3 events through 0x443160 into the manager at 0x004f3ca8. Candidate event objects include 0x004f3e48, 0x004f3e78, 0x004f3e80, 0x004f3eb0, and 0x004f3ec8. Their producer call sites and adjacent state changes are documented in runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md. CPU tracing now records these producer call sites and the first DWORD at each event object.

Important correction: 0x409080 installs vtable 0x004cd1a0, while 0x409180 appears in a separate function-pointer/vtable table at 0x004cd250. Do not assume the 0x409080 constructor initializes the object used by 0x409180. The trace records ECX at 0x409080 so the runtime can establish the actual object address.

Latest code-changing commit 667351d6 passed GitHub Actions:
- rustfmt: passed.
- cargo test: 78 passed, 0 failed.
- release build: passed.

Current branch head at this handoff update: 1858d013c9b2215bc9c4afb49570e4a872f0705b. The newest commit is documentation-only; no runtime code changed after the successful 667351d6 validation.

When the PC is available, the next run should answer:
1. Which event producer executes before the idle loop?
2. Does its event object have a valid vtable at runtime?
3. Does 0x443160 increment +0x144?
4. Does the event's virtual +0x0c method return nonzero?
5. Does the manager change +0xc8 from -1 and store a screen pointer in its +0xd8 stack?


## Final filesystem-access hardening — 2026-12-20

Latest runtime code commit: d570d3afa36b9d8a602d87466544742cca1e86d0.

Additional filesystem access semantics:

- FILE_APPEND_DATA (0x4) is isolated into the runtime filesystem and uses append semantics when it is the only data-write right.
- GENERIC_ALL (0x10000000) and MAXIMUM_ALLOWED (0x02000000) are conservatively treated as read/write-capable, so existing retail assets are copied before a writable open. Generic-all also grants read access in the guest handle model.
- The data-write mask includes GENERIC_WRITE, GENERIC_ALL, MAXIMUM_ALLOWED, FILE_WRITE_DATA, and FILE_APPEND_DATA.
- Regression coverage checks r+, append, OPEN_EXISTING, OPEN_ALWAYS, TRUNCATE_EXISTING, FILE_APPEND_DATA-only and GENERIC_ALL paths. The generic-all OPEN_EXISTING test confirms that writing changes only the runtime copy and preserves the original asset.

Two intermediate commits had a failing assertion in the new GENERIC_ALL test because OPEN_EXISTING correctly preserves the file suffix. The test expectation was corrected in a2e52087; the follow-up generic read-right correction is d570d3af. The latest d570d3af GitHub Actions run completed successfully:
- rustfmt applied and verification passed.
- cargo test passed.
- cargo build --release passed.

Current branch head at this handoff update: d570d3afa36b9d8a602d87466544742cca1e86d0. No runtime code remains unvalidated by the latest successful workflow.


## Retail menu API follow-up — 2026-12-20

Commit 517f386a records the observed MYMENU API sequence in runtime/docs/RETAIL_MENU_RESOURCE.md.

The API trace shows LoadMenuA -> SetMenu -> RemoveMenu(root position 1, MF_BYPOSITION) -> GetSubMenu(root position 2) -> RemoveMenu(submenu command ID 0x9c4e). The decoded resource puts 0x9c4e (Fullscreen) under Options, but after removing root position 1 (Campaigns), zero-based root position 2 would be Help. The trace does not include provider return values, so this is an unresolved observation, not a confirmed runtime bug. Do not reorder menus or alter GetSubMenu semantics without result logging and confirmation.

Current branch head: 517f386a5cefc19911a95820f3ce367e6b4c8f86.

Latest code-changing commit d570d3af passed rustfmt, all tests, and release build. The commits after it are documentation-only.

## Reco continuation snapshot — 2026-12-21 00:08 IST

This section is the latest authoritative handoff. Earlier append-only sections below it may contain older branch-head values; use this snapshot for the current state.

### Repository state

- Repository: `JaspreetSingh199/reco-recomp`
- Active runtime branch: `runtime/v0-bootstrap`
- Branch HEAD before this handoff update: `fdfe007e978fa8af9e295b9086680a063c02c26e`
- HEAD subject: `docs: record retail menu API investigation`
- `main` remains untouched.
- User's PC is currently unavailable. We have worked against the remote GitHub branch only; no claim is made about unobserved local working-tree changes, local-only commits, or stashes. When the PC is available, inspect status/reflog before any pull or cleanup.

### Commits since the earlier splash milestone

Recent runtime branch history, newest first:

- `fdfe007e` — docs: record retail menu API investigation.
- `517f386a` — docs: record retail menu API sequence.
- `ec870297` — docs: record filesystem access validation.
- `d570d3af` — fix: model read rights in generic file access.
- `a2e52087` — test: preserve existing data on writable open.
- `b01a22f1` — fix: limit write routing to data-write access masks (intermediate CI failure; superseded by later corrections).
- `016f96ef` — fix: isolate all write-capable Win32 file access (intermediate CI failure; superseded by later corrections).
- `da045c30` — docs: update event producer handoff.
- `1858d013` — docs: clarify screen callback constructor evidence.
- `667351d6` — research: trace retail screen event object construction.
- `330f8a14` — research: trace retail event queue producers.
- `de434e7a` — docs: refresh runtime README for current boot milestone.
- `187b8ed6` — research: trace retail screen activation callback.

The earlier commits in the branch include the menu parser correction, startup-loop instrumentation, and retail menu/GAMEBMP inventory. See git history for the complete sequence.

### Filesystem isolation — current code state

The latest code-changing commit is `d570d3af`. The implementation routes write-capable guest opens away from the retail asset root and into the runtime filesystem:

- CRT writable modes preserve retail source files by copying existing assets before writes.
- Win32 `OPEN_EXISTING`, `OPEN_ALWAYS`, and `TRUNCATE_EXISTING` use runtime copies when write access is requested.
- `FILE_APPEND_DATA` is treated as write intent and append-only mode is preserved.
- `GENERIC_ALL` and `MAXIMUM_ALLOWED` are conservatively treated as read/write-capable.
- Regression tests cover writable CRT modes, Win32 dispositions, append-only access, and generic-all access.

Two intermediate commits had failing CI due to an incorrect test expectation and incomplete access-right modelling. These were corrected. The latest code-changing commit `d570d3af` passed the Recoil runtime GitHub Actions workflow, including formatting, tests, and release build. The docs-only commits after it do not change runtime code.

### Retail menu findings

- The retail `MYMENU` resource is a classic MENU template.
- For `MF_POPUP`, the second WORD is the first UTF-16 character of the popup label, not a command ID.
- The parser reconstructs popup labels and uses `u32::MAX` as the no-command-ID sentinel.
- A regression test covers both ampersand-prefixed and ordinary popup labels.
- The complete menu tree and command IDs are in `runtime/docs/RETAIL_MENU_RESOURCE.md`.

The API trace records this sequence: `LoadMenuA` -> `SetMenu` -> `RemoveMenu(root position 1, MF_BYPOSITION)` -> `GetSubMenu(root position 2)` -> `RemoveMenu(submenu command ID 0x9c4e)`. In the decoded resource, command `0x9c4e` is Fullscreen under Options. The call sequence appears inconsistent if the first removal succeeds and root indexing is zero-based, but provider return values were not captured. This is an unresolved observation only. Do not reorder the retail menu or change API semantics without logging actual return values and resulting menu contents.

The `GAMEBMP` RT_BITMAP resource is 640x480, 8bpp, uncompressed, with a 256-entry palette. Its inventory is also documented in `runtime/docs/RETAIL_MENU_RESOURCE.md`.

### Startup state — still unresolved

The verified visual milestone remains a genuine retail splash frame rendered through the game's own GDI paint path. The recorded 2,000,000-instruction probe reaches the message loop; it does not reach the main menu.

Observed idle state:
- Screen manager/app object: `0x004f3ca8`.
- Current screen index at `+0xc8`: `-1`.
- Active flag at `+0xd0`: `1`.
- Pending event count at `+0x144`: `0`.

Static analysis identified candidate screen/event producers and callbacks, including `0x409180`, plus event objects at `0x004f3e48`, `0x004f3e78`, `0x004f3e80`, `0x004f3eb0`, and `0x004f3ec8`. These remain hypotheses until the instrumented retail run shows which code executes and what values are present. The constructor at `0x409080` must not be assumed to construct the object used by `0x409180`; their relationship is not established.

DirectPlay remains a separate subsystem. The captured trace has not established that OLE32/DirectPlay initialization is reached, so it must not be blamed for the missing main menu without new evidence.

Detailed evidence and watchpoints are in `runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md`.

### Next actions when the PC is available

1. Before pulling, inspect local `git status -sb`, current branch, reflog, stashes, and local commits. Preserve any local-only work. Do not reset, clean, or drop stashes.
2. Pull `runtime/v0-bootstrap` only after confirming the local worktree and recovery state.
3. Run with `RECOIL_API_TRACE=1` and `RECOIL_EIP_TRACE=1`; capture the complete log.
4. Determine which candidate event producer executes before the idle loop, whether its event object's vtable is valid, whether `0x443160` increments `+0x144`, whether the event's virtual `+0x0c` method returns nonzero, and whether `+0xc8` changes from `-1`.
5. Capture actual `RemoveMenu`/`GetSubMenu` provider return values and inspect the resulting menu tree.
6. Continue to the genuine retail main menu only through the natural game control flow. Do not synthesize screen events, force DirectPlay success, or treat an injected transition as proof.
7. Keep adding focused tests for message pump, DirectDraw, GDI, resource parsing, and text glyph rendering. `DrawTextA` currently measures text but does not rasterize glyphs.

### Boundaries

- Never modify `main`.
- Keep rendering-modernization and mod-support research on their separate branches.
- Do not modify the retail executable, ISO, original game assets, saves, or Wine prefix without explicit approval.
- Keep guest writes isolated under `RECOIL_RUNTIME_FS` (default `/tmp/recoil-runtime-fs`).
- Do not claim a main-menu milestone until there is a real framebuffer/screenshot showing it.


## Retail CD/media lookup findings — 2026-12-21

A static inspection of the newly uploaded retail installer/media package found a concrete CD-ROM lookup path in the main game executable. Full evidence is documented in `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md`.

Important executable distinction:
- Uploaded `/mnt/data/Recoil.exe` (~1.2 MiB; SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`) is the main PE32 game binary used for runtime research.
- `Westwood/RECOIL/Recoil.exe` inside `Westwood.tar.gz` is a separate ~72 KiB launcher/updater.
- `Westwood/RECOIL/Recoil3Dfx.exe` is byte-identical to that small launcher. Do not confuse either with the 1.2 MiB game binary.

Main-game CD scan:
- The main game imports `GetLogicalDriveStringsA` and `GetDriveTypeA`.
- Helper `0x004a59e0` enumerates logical drives, checks drive types, and tests a candidate file beneath each root.
- Caller `0x0042e753` explicitly passes `ECX = 5` (`DRIVE_CDROM`) and the path string at `0x004dcb74`, which is `video\\intro_01.avi`.
- If no CD-ROM contains that path, the caller enters a dialog/retry loop beginning at `0x0042e75c`.
- Other callers at `0x0046360b` and `0x004bfd96` also request drive type 5; their exact candidate paths remain to be identified.
- This is strong evidence of CD-ROM media discovery, not yet proof of copy protection. The README says AVI files can be copied to the hard drive during installation, so we still need to understand why this code path asks for the CD and how it interacts with installed media/configuration.

Package evidence:
- `SETUP.INI` identifies the product as Recoil and declares `FreeDiskSpace=481`.
- InstallShield script strings show selectable HW/SW texture, sound-format, and AVI components.
- `Video.tar.gz` contains `Video/intro_01.avi` (20,188,862 bytes) and the other mission/logo AVIs.
- The small launcher’s `GetDriveTypeA` call at `0x0040568c` only rejects unknown/no-root drives; do not mistake that generic path validation for the main game’s explicit CD-ROM media scan.

No executable was run and no Wine prefix, retail binary, or game asset was modified during this static investigation.

### Next CD/media investigation
1. Trace `0x0042e753` and `0x004a59e0`, capturing each constructed candidate path and API return value.
2. Identify dialog string/resource ID `0x0901` and confirm retry/cancel semantics.
3. Trace the other CD-ROM lookup callers and identify their candidate files.
4. Determine whether the installed `Video/intro_01.avi` is checked before/after the CD scan and how working directory / registry configuration affects the lookup.
5. Implement only the necessary guest drive/filesystem semantics with tests. Do not patch the retail executable or fake a CD-ROM result.

The user's PC remains unavailable. Continue safe static analysis and remote documentation work only; when PC access returns, preserve local changes and inspect status/reflog/stashes before pulling.


### Remote documentation update verification — 2026-12-21

- Latest runtime branch HEAD: `bf193efcf71a1be7520fc498fb9409cf6f25883b` — `docs: link retail CD media investigation`.
- Added `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md` with the package inventory and static CD-ROM lookup evidence.
- Added the new document to `runtime/README.md`.
- This documentation-only series is four commits ahead of the prior handoff HEAD `0dbccbdc7e6d9315d8352fd30f9b67fc9084bab7`; no runtime source files changed.
- No push-triggered workflow runs were returned for the latest documentation commit. The last recorded runtime-code validation remains the successful workflow on `d570d3af` (78 tests passed, release build passed).
- Verified the new research document and README link on `runtime/v0-bootstrap`. `main` remains untouched.


### CD lookup refinement — local-first fallback

Follow-up disassembly of the other callers refined the interpretation:
- The routine beginning at `0x00463570` first calls CRT `_stat` on its locally constructed file path. Only when that lookup fails does it call `0x004a59e0` with `ECX = 5` and copy a found CD-ROM path into the file object's path buffer.
- The routine around `0x004bfd7d` follows the same local-`_stat`-first, CD-ROM-fallback pattern.
- Therefore the shared helper is a general missing-file media fallback, not inherently a copy-protection check.
- For the startup path, the leading hypothesis is now that the game cannot find local `video\\intro_01.avi` (AVI component absent, wrong working directory, or failed local path lookup), then searches CD-ROM roots. This remains a hypothesis until runtime logging captures the local `_stat` result and exact candidate paths.

Updated evidence is in `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md`.

Latest branch HEAD after this refinement: `0ce62cdd358686511686fffcc3e881189f6df320` (documentation-only). No runtime source changes; `main` untouched.


### Installer cabinet inventory refinement

A static string inventory of the uploaded 235 MiB `data1.cab` confirms it contains names for `intro_01.avi`, the other mission/logo AVI files, a `video` directory marker, ZBD world/animation/texture assets, and sound packs. This confirms the installer cabinet includes references to the media/assets; it does not establish which components a Typical install selects or prove successful extraction. Full note: `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md`.

Latest branch HEAD: `0588cab4b1d63232a6ba3e1a08da3fcf5a4c5283` (documentation-only). No runtime source changed.

### Video error strings and installer-format correction

Further static inspection of the uploaded main game PE found exact `.data` strings:
- `Error opening HSE... ABORTING RUN`
- `Error opening video... ABORTING RUN` at file offset `0x000dad24`, VA `0x004da824`
- `video\\intro_01.avi` at file offset `0x000dad74`, VA `0x004da874`
- Nearby string-pool entries include `zbd\\zrdr.zbd`, `..\\data\\common\\zrdr`, `D:\\Proj\\Battlesport\\RecoilApp.cpp`, and `fmv.zrd`. Proximity is contextual evidence only; it does not prove a single call path.

Installer-format correction: the package should not be described as simply “InstallShield 3-era.” `setup.ins` begins `b8 c9 0c 00 50 00 01 00`, matching the documented 1997-format compiled InstallShield INS signature/version family. The cabinet files begin with `ISc(`, the proprietary InstallShield Cabinet signature, not Microsoft Cabinet `MSCF`. The setup script is compiled binary, so ordinary `strings` output is only an inventory of embedded names and does not reveal component selection logic.

The uploaded `Video.tar.gz` contains `Video/intro_01.avi`; this proves the archive has the file, not that a particular install placed it in the game working directory.

Updated `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md` with these findings. No executable was run; no runtime source changed.
### Installer launcher identification

Static inspection of uploaded `SETUP.EXE` shows it is a 59 KiB 16-bit NE Windows 3.10 GUI executable. Embedded strings identify InstallShield Software Corporation (1996–1997), `Version 1.03`, and `InstallShieldSetup30`; it references `SETUP.INS`, `setup.ini`, `INSTALL.EXE`, and `_SETUP.DLL`. This is the setup launcher, distinct from the compiled `setup.ins` and the `ISc(` data cabinets. The evidence is recorded in `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md`.

No installer or game executable was run.
### Missing-media dialog resource-ID caution

Resource-tree inspection of the main PE shows RT_DIALOG resource ID `0x91` is a dialog titled `Pickup Parameters`, not the missing-media prompt. RT_STRING in the main executable exposes only string-block resource ID `0x0d`, not `0x91`. Therefore the earlier `0x0901` mention is not confirmed as an RT_STRING resource ID; treat it as an unverified helper/code argument until the call at `0x0042e75c` is traced. The executable contains the literal `MESSAGES.DLL`, which may be relevant to the prompt text, but its use on this path is not established.

Updated `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md`. Do not infer the CD prompt from unrelated dialog resources.

### Missing-media localization path — static disassembly, 2026-12-21

The uploaded main PE's missing-media branch at `0x0042e75c` has now been traced through its message lookup wrappers:

- Caller sets `ECX = 0x0901` and calls `0x004a5bf0`.
- The wrapper reaches `0x004a5b60`, which calls imported `FormatMessageA` (IAT VA `0x004cc0f4`) with flags `0x900` including `FORMAT_MESSAGE_FROM_HMODULE`, using module handle global `0x0056b670`.
- Module initialization at `0x004a5ad0` calls `LoadLibraryA` with a module-name pointer supplied in ECX, stores the handle at `0x0056b670`, and resolves export name `ZLocGetID` at VA `0x004e2ff8` through `GetProcAddress`. The resulting function pointer is stored at `0x0056b568`.
- `0x004a5b20` calls that pointer; `0x004a5b40` passes the supplied ID through `ZLocGetID` and then formats the returned message ID via `FormatMessageA`.
- Caller `0x0042e602` sets ECX to VA `0x004dcbc0`, the exact string `MESSAGES.DLL`, before calling the loader. It is passed to `LoadLibraryA` as a relative module name; the actual resolved file path is not yet known. The DLL message-table contents are not yet recovered.
- Thus `0x0901` is a game message identifier routed through the localization export, not a confirmed RT_DIALOG/RT_STRING resource ID in the main EXE. Do not claim the human-readable prompt text until MESSAGES.DLL is extracted/read.
- Caller passes the formatted text, a separate buffer and owner/window handle `[0x004f3eec]` to an indirect dialog function. The retry branch compares its result to 1 and retries the media scan on equality; exact dialog function identity and button labels remain unconfirmed.

Updated evidence: `runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md`.
No executable was run; no runtime source, installer, retail binary, Wine prefix, or user installation was modified.

## Recoil 24-hour challenge — Round 2 kickoff — 2026-12-21

The user has started a new 24-hour sprint with the explicit goal of reaching a **genuinely playable first single-player mission**, not full-game parity. The previous 24-hour attempt did not reach a playable game; do not rewrite that history. This round is an aggressive vertical-slice attempt.

### Sprint priorities

1. Re-establish the natural retail startup path and reach the genuine main menu.
2. Get real keyboard/mouse interaction through the game’s actual input path.
3. Start one single-player mission and reach interactive gameplay.
4. Stabilize only the path required for that mission.

### Scope cuts allowed

- Single-player only; multiplayer/networking is out of scope unless startup demonstrably requires a minimal DirectPlay interface.
- One known display mode/resolution and the simplest working rendering path.
- Audio may be disabled or left unsupported if the game can reach playable state without it.
- Implement only APIs and instruction forms observed on the chosen startup/mission path.
- Avoid broad Win32 completeness, generalized compatibility work, and renderer modernization during this sprint.
- Prefer narrow, evidence-backed shims over implementing unused API surface.

### Non-negotiable correctness boundaries

- Never fabricate successful API results, screen transitions, events, input, or gameplay.
- No synthetic event injection counted as natural retail progress.
- Keep exact import identity, guest-address semantics, fail-closed unsupported calls, and no host pointers in guest memory.
- Never modify `main`, the retail executable, original media/assets, saves, or Wine prefix without explicit approval.
- Preserve local changes, stashes, and diagnostic logs. Do not reset/clean the working tree.
- Report actual test/probe output; do not infer local runtime validation from CI or static analysis.
- A main-menu milestone requires a real framebuffer/screenshot showing the retail menu. A playable-mission milestone requires a real mission with functional input and simulation, not a placeholder.

### Current verified baseline carried into this sprint

- Repository: `JaspreetSingh199/reco-recomp`.
- Active branch: `runtime/v0-bootstrap`; `main` remains untouched.
- Last documented retail runtime milestone: 2,000,000 guest instructions, genuine splash artwork rendered through the retail GDI path, 1024x768x16 DirectDraw primary surface, 324,984 non-black pixels.
- This is **not** the main menu. The recorded idle state has manager index `+0xc8 == -1`, event count `+0x144 == 0`, and no active screen.
- The documented GitHub Actions validation baseline is 78 tests passing and a successful release build. This is not a fresh local run for the current sprint.
- The previous handoff said the user's PC was unavailable. Current local working-tree state, local-only commits, and stashes therefore remain unknown. Before any pull or cleanup on the user's machine, inspect branch/status/reflog/stashes and preserve everything.
- The user has supplied the retail `Recoil.exe` and installer/media archives in this conversation. These are available for static analysis here; that does not provide access to the user's local runtime checkout or prove a runtime probe can be run in this environment.

### New static disassembly lead from the supplied retail Recoil.exe

Static inspection of the uploaded main-game PE32 executable (image base `0x00400000`) refines the screen-manager initialization path:

- At `0x00430e6d`, the caller compares a stack-local value against `0xff`. If it is greater, the branch at `0x00430e77` executes.
- At `0x00430e83`, that branch writes `0x004f3ec8` to `0x004f3d6c`, which is the screen-manager object at `0x004f3ca8` plus offset `0xc4`.
- The same branch calls `0x0048c0a0` with size `0x14`, callback `0x004344b0`, and argument `2`. Static disassembly of `0x0048c0a0` shows it allocates and links a callback record into a global list; exact scheduling semantics still need runtime confirmation.
- The caller later reaches `0x00430ee3` and calls `0x0042e4d0` with manager ECX `0x004f3ca8`.
- `0x0042e4d0` calls `0x0042e490`; `0x0042e490` calls `0x00442c10` and then `0x00417640`.
- `0x00442c10` calls the manager vtable method at offset `+0xac`. If that method returns nonzero, it sets manager fields `+0xd0 = 1` and `+0xd4 = 0`, then calls `0x00443160` with the event object currently stored at manager `+0xc4` and a zero second argument. If the virtual method returns zero, it takes the alternate `+0xb0` / `+0x70` cleanup path.
- `0x00443160` constructs a type-3 event record, appends it to the manager queue, increments manager `+0x144`, and invokes the event object's vtable method at `+0x8`. This makes the event object's validity and the virtual `+0xac` return value decisive observations.
- The manager constructor at `0x00442c70` initializes `+0xc4 = 0`, `+0xc8 = -1`, clears the event queue fields, and installs vtable `0x004d2020`. The caller's `0x00430e83` assignment is therefore a concrete candidate for populating `+0xc4` before `0x0042e4d0`.
- The callback at `0x004344b0` is a separate candidate event producer: it eventually queues event object `0x004f3e48` through `0x00443160`. Do not conflate that later callback event with the initial `+0xc4` event.

These are static control-flow findings from the supplied executable, not proof that the branch executes in the current runtime. They sharpen the next trace rather than justify forcing the event.

### Immediate next action when the runtime checkout is available

Run the existing diagnostic probe from the active local checkout after inspecting its state and syncing safely:

```fish
cd ~/Desktop/HW/reco-recomp
git status -sb
git branch --show-current
git log -8 --oneline
git stash list

# Only after preserving/reviewing any local changes:
git pull --ff-only origin runtime/v0-bootstrap

cd runtime
cargo fmt --check
cargo test --all-targets
cargo build --release

set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \\
  --max-steps 2000000 \\
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \\
  2>&1 | tee /tmp/recoil-round2-startup.log
```

Inspect these points in order:

1. Does the branch at `0x00430e77` execute, and is manager `+0xc4` set to `0x004f3ec8` at `0x00430ee3`?
2. Does `0x00442c10` execute? What exact vtable target is at manager vtable `+0xac`, and what EAX value returns at `0x00442c3f`?
3. Does `0x00443160` execute? Is the ZBD-files mode flag valid, does its vtable `+0x8` call succeed, and does `+0x144` increment?
4. Does the event dispatcher consume the type-3 event? Which event object's virtual `+0x0c` method runs, and does manager `+0xc8` change from `-1`?
5. Is callback `0x00409180` reached naturally, and does it enqueue its separate `0x004f3e78` event?
6. Only if the trace actually reaches `0x00430d80` / `0x00430da2`, investigate OLE32/DirectPlay. Do not blame DirectPlay based on the idle poller alone.

The current `RECOIL_EIP_TRACE` implementation already reads mapped guest state through `self.read_mem(mapped, ...)` and watches `0x00430ee3`, `0x0042e4d0`, `0x0042e490`, `0x00442c10`, `0x00442c3f`, `0x00443160`, and `0x004432e8`. It does not currently watch `0x00430e83`; add that single watchpoint if the `+0xc4` write is not sufficiently clear from the later state dump. The trace already logs the manager's `+0xc4`, `+0xc8`, `+0xd0`, `+0xd4`, `+0x144`, and candidate event-object first DWORDs.

### Sprint execution rule

At every blocker, ask: "What is the smallest evidence-backed implementation that gets this exact retail path to the next real milestone?" Do not broaden the implementation unless the trace proves it is required. Keep this handoff current with actual commands, outputs, commits, and screenshots.


## Continuation audit — DeepSeek PE32 report, branch separation, and screen-manager trace — 2026-12-21

This section records a review of the current `runtime/v0-bootstrap` handoff, the DeepSeek PE32 architecture report and its implemented follow-up, the separate research/experiment branches, and the newly supplied retail files. It does not replace the Round 2 playability goal.

### DeepSeek PE32 report: audit result and implementation status

The DeepSeek PE32 architecture report was compared against the parser/mapper source and the defects recorded earlier in this handoff. The strict parser implementation addresses the identified correctness issues:

- Checked file-range arithmetic and slices; complete DOS/NT/COFF/optional-header/section-table validation.
- PE32/i386, alignment, image-size, raw/virtual section-range and overlap validation.
- Typed `FileOffset`, `Rva`, and `Va` domains.
- RVA-to-file translation limited to the file-backed prefix; virtual zero-fill, raw padding, gaps and cross-section reads do not become file offsets.
- Directory-specific bounds, including the security directory's file-offset semantics.
- Import descriptor/thunk/name/ordinal/FirstThunk bounds and required in-range terminator.
- Export table/count/index/target/forwarder bounds.
- Bounded parser resource use and malformed-input regression fixtures.

The parser work was integrated into `runtime/src/pe.rs` and consumed by the mapper, IAT and runtime. CI recorded in this handoff passed the strict-parser suite at 49 tests, and later runtime CI recorded 78 tests plus a successful release build. These are CI results for their respective commits, not proof of the latest local retail probe. The current source still needs local validation whenever the user checkout is next available. The deterministic arbitrary-input test is a smoke test, not a sustained fuzz campaign.

Keep the distinction clear: DeepSeek supplied an architecture audit; the code changes were separately implemented and tested in this repository. Do not credit report findings as runtime features until the corresponding implementation/test exists.

### Branch audit — compare against `runtime/v0-bootstrap`

GitHub compare results report the following branch divergence from the active runtime branch (base commit reported as `67462c9cb3da0f807764fe0ba88eb0c41ad44c9b`):

| Branch | Ahead | Behind | Current role |
|---|---:|---:|---|
| `runtime/v0-bootstrap` | — | — | Active runtime/playability integration path |
| `research/mod-support` | 2 | 44 | Research docs for mod feasibility and rendering modernization |
| `research/mod-support-standalone` | 1 | 44 | Standalone mod-feasibility document |
| `research/rendering-modernization` | 1 | 44 | Standalone rendering-modernization document |
| `experiment/recomp-d7vk-linux` | 43 | 203 | Divergent D7VK/recomp scaffolding and research |
| `experiment/rust-d7vk-modular` | 22 | 203 | Rust backend/manifest scaffolding |
| `experiment/linux-native-win32hle` | 24 | 203 | Linux-native Win32 HLE port experiment |
| `main` | 0 | 203 | Untouched; do not modify |

The research branches are not integrated into the active runtime branch. The D7VK/Linux-native branches are substantially divergent and must not be bulk-merged or cherry-picked into the Round 2 runtime without a deliberate, file-by-file review.

Research conclusions worth preserving for later phases:

- Mod support should begin with safe data/content replacement, not arbitrary DLL injection or a speculative plugin API. The first practical path is whole-file package replacement via an offline staging tool; a runtime file overlay comes later, after the guest file-open path is stable. Archive-member overrides require a distinct interception point or a rebuilt complete archive.
- zStudio is the credible authoring/rebuild tool for new content. Keep authoring/editing (including texture resolution variants and higher-resolution source assets) distinct from the runtime's package-loading mechanism. Verify retail-target compatibility: the research notes that current zStudio v0.13.6 targets reRECOIL v1, while original retail users are directed to zStudio v0.13.3. Do not assume current exports are retail-compatible without testing.
- Rendering modernization remains deferred during the playability sprint. OptiScaler's neural-rendering pass borrowing is not applicable to the current legacy DirectDraw guest framebuffer. ReShade is a possible later presentation-layer experiment only after a stable real-time host presentation path exists.
- The D7VK work remains scaffolding/research, not an integrated backend replacement. The legacy GPU3D path remains the rollback/reference path; no D7VK/DXVK default switch is justified by the branch documents.
- The Linux-native HLE branch is a separate experiment. Its documented HLE capabilities and upstream game claims were not locally reproduced here; do not treat them as Recoil Linux-playability proof.

Do not let these research branches displace the active Round 2 goal: reach the genuine retail main menu, obtain real input, and start one playable single-player mission.

### Newly supplied retail package recheck

The uploaded `ReadMe.txt` and `SETUP.INI` were reopened in this session:

- `SETUP.INI` contains only `AppName=Recoil`, `FreeDiskSpace=481`, and `EnableLangDlg=Y`. It does not identify which optional installer components were selected.
- The README's FAQ explicitly says AVI files may be copied to the hard drive during installation and recommends doing so for slow CD-ROM drives to avoid choppy/slow video playback.
- This supports the existing hypothesis that a missing local `video\\intro_01.avi` or incorrect working-directory/path lookup can trigger the game's CD-ROM fallback. It does not prove which components were installed or establish that the current retail install contains the AVI locally.
- The existing cabinet string inventory and `Video.tar.gz` entry prove that the package contains references/the archived video, not that a particular installation extracted it.

No installer or executable was run, and no retail binary, original media, Wine prefix, registry, save or installation was modified.

### New static screen-manager finding

The detailed evidence is now recorded in `runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md`.

- Manager constructor `0x00442c70` installs vtable `0x004d2020`.
- Vtable slot `+0xac` at `0x004d20cc` contains `0x00442a50`.
- `0x00442a50` performs subsystem initialization and its normal return path sets EAX to 1. This is the concrete target called by `0x00442c10`; the expected success branch is no longer an unknown virtual target.
- `0x00442c10` then queues a type-3 event through `0x00443160`, using manager field `+0xc4`.
- `0x00443160` increments `+0x144` and calls the event object's vtable method at `+0x8`. The object's runtime initialization and callback target still need proof.
- `0x004f3ec8` has two additional conditional queue sites at `0x004332fa` and `0x004334d5`. They are candidates only; trace them if naturally reached.
- The conditional assignment at `0x00430e83` remains important: if the branch at `0x00430e77` does not execute, manager `+0xc4` may remain null when `0x00442c10` reaches the event insertion path.

All of the above is static evidence from the uploaded retail PE. It is not proof that the active runtime executes these addresses. Do not synthesize the event, force a manager field, or claim menu progress.

### Current milestone and immediate next action

The last recorded runtime proof remains:
- 2,000,000 guest instructions.
- Genuine retail splash artwork through the GDI paint path.
- 1024x768x16 DirectDraw primary surface.
- 324,984 non-black framebuffer pixels.
- No genuine main menu yet; manager index `+0xc8 == -1` and pending-event count `+0x144 == 0` at the recorded idle state.

When the user's local runtime checkout is available, inspect and preserve it before syncing:

```fish
cd ~/Desktop/HW/reco-recomp
git status -sb
git branch --show-current
git log -8 --oneline
git stash list
```

Only after reviewing/preserving local work, sync `runtime/v0-bootstrap`, then run `cargo fmt --check`, `cargo test --all-targets`, and `cargo build --release`. The existing trace command and ordered observations in the Round 2 kickoff section remain the next runtime task. Add/enable the watch at `0x00430e83` if needed, and capture the actual vtable target/EAX at `0x00442c10`/`0x00442a50`, event-object vtable at `0x00443160`, queue count, and event consumption.

Do not claim a new runtime validation from this static session. Keep `main` untouched, preserve the separate branches/checkouts, and keep the sprint scoped to the first playable single-player mission.


## Screen-manager investigation — trace instrumentation committed, runtime answers pending — 2026-12-21

The user selected the five concrete questions for the next Recoil investigation:

1. Establish whether `0x00430e77` executes.
2. Verify manager `+0xc4` receives `0x004f3ec8`.
3. Trace the actual call to `0x00442a50`.
4. Verify the event object's vtable callback and whether the event is consumed.
5. Find why the manager never selects the initial screen.

### Instrumentation now committed

Two source commits on `runtime/v0-bootstrap` extend `runtime/src/cpu.rs`:

- `6d63bbb` — add EIP watches for `0x00430e77`, `0x00430e83`, and `0x00442a50`; log manager global fields and the candidate event object's vtable/callback values, plus candidate event pointers in registers/stack.
- `8ed4f20` — dynamically log `EVENT_CALLBACK_ENTER` when guest EIP reaches a callback currently found at a candidate event object's vtable `+0x8`; log `SCREEN_MANAGER_STATE` transitions whenever manager `+0xc4`, `+0xc8`, or `+0x144` changes.

Manager global is `0x004f3ca8`:
- `+0xc4` = `0x004f3d6c`
- `+0xc8` = `0x004f3d70`
- `+0xd0` = `0x004f3d78`
- `+0xd4` = `0x004f3d7c`
- `+0x144` = `0x004f3dec`

Detailed trace interpretation and the Fish-compatible command are documented in `runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md` under “Runtime trace instrumentation expanded”.

### Validation status — do not overclaim

- GitHub Actions run `50671475924` for commit `8ed4f205a5af096eab074043e4fbd8d1c6341222` was observed as `in_progress` at the last check. No pass/fail result was available yet.
- No local Cargo formatting/test/build run has been performed for these instrumentation commits.
- No new retail runtime trace has been executed. Therefore none of the five runtime questions is answered yet.

### Exact next operation

First inspect/preserve the user's local checkout and stashes as specified in the Round 2 kickoff section. Do not overwrite local work. After safe fast-forward to `runtime/v0-bootstrap`, run format check, all-target tests, release build, then the two-million-step trace with both `RECOIL_API_TRACE=1` and `RECOIL_EIP_TRACE=1`, using the same MFC42 candidate path as the previous successful 23,193-instruction run.

Interpretation order:
1. `TRACE 0x00430e77` confirms branch reach; inspect the next EIP and whether `0x00430e83` executes.
2. `SCREEN_MANAGER_STATE` must show manager_event changing to `0x004f3ec8` to prove the write. Check it again at `0x00442c10`.
3. `TRACE 0x00442a50` confirms entry. The caller-side `0x00442c4a` watch captures the observed post-call EAX; static analysis predicts 1 only on the normal return path.
4. At `0x00443160`, resolve the actual event-object argument from the caller's registers/stack and compare its object vtable +8 target. `EVENT_CALLBACK_ENTER` confirms callback execution.
5. Pending count increment/decrement plus screen-index transition determine whether the event is enqueued, consumed and selects a screen. If the queue drains but `+0xc8` stays `-1`, inspect the actual callback/type-3 handler. If the producer never runs, follow its caller/guard. Do not force the event, screen index, or DirectPlay success.

The trace additions are diagnostic-only. They do not synthesize events or alter guest state. Keep `main` untouched and retain the Round 2 goal: one genuinely playable single-player mission.


### Instrumentation CI result

GitHub Actions run `50671475924` for source commit `8ed4f205a5af096eab074043e4fbd8d1c6341222` has now completed successfully:
- `cargo fmt`: passed.
- `cargo fmt --check`: passed.
- `cargo test --all-targets`: **78 passed, 0 failed**.
- `cargo build --release`: passed.
- Release build still reports existing unused/dead-code warnings; no new compile/test failure was reported.

Run: https://github.com/JaspreetSingh199/reco-recomp/actions/runs/50671475924

This is CI validation only. It does not run the uploaded retail executable or answer any of the five runtime questions. The latest trace code is present on `runtime/v0-bootstrap`; local checkout sync and the actual retail trace remain required.


## Follow-up: type-3 screen acceptance trace — 2026-12-21

The user's PC is currently unavailable. Continue implementation and static analysis remotely; do not ask for a local trace until the user says the PC is available. Runtime facts remain unverified.

### New static dispatcher finding

A direct disassembly of the supplied retail Recoil.exe at `0x00442d00` shows that pending events are dispatched by type:

- Type 1 pops the current screen.
- Type 2 pushes a screen.
- Type 3 selects the candidate screen object carried at event-record offset `+8).
- The type-3 path calls the candidate object's vtable slot `+0x0c` at `0x00442e1f`. A nonzero return writes the object to the screen stack at `0x00442e8e); zero means the candidate is not installed.
- The queue head advances and pending count at manager `+0x144` is decremented after processing.

Therefore a queue increment followed by a decrement does not prove screen selection. The decisive result is the candidate object's `+0x0c` callback return and the subsequent screen-stack store.

### New diagnostic source commits

- `3984b16ff0c6e329dce82a18a08c6b1318aedbd1` — log current-screen vtable `+0x14` and queued-event vtable `+0x8` call/return boundaries in `0x00443160`.
- `d300b86f4ad20f2a013093eb6ddc4089cecf246c` — add dynamic detection of candidate screen-accept callbacks at vtable `+0x0c`, and log type-3 callback call/return plus screen-stack commit.
- `6420be8b361186f6f790e33e25fbffb06440a603` — correct the screen-object pointer used by the commit diagnostic to read it from the event record.

New trace labels: `SCREEN_VTABLE_CALL`, `SCREEN_VTABLE_RETURN`, `EVENT_CALLBACK_CALL`, `EVENT_CALLBACK_RETURN`, `SCREEN_ACCEPT_CALLBACK_ENTER`, `SCREEN_ACCEPT_CALLBACK_CALL`, `SCREEN_ACCEPT_CALLBACK_RETURN`, `SCREEN_SELECTION_COMMIT`, and `SCREEN_SELECTION_STORED`.

These commits add diagnostics only; no event, callback, screen index, or guest return value is synthesized. They have not yet been compiled/tested by CI or run against the retail executable. Check CI before further source changes.

### Immediate continuation

1. Check GitHub Actions for commit `6420be8b361186f6f790e33e25fbffb06440a603`. If no run exists, inspect the repository workflow trigger/path before assuming it ran.
2. Review the new trace instrumentation for correct guest instruction boundaries and stack/register assumptions. In particular, the type-3 dispatcher has EBX pointing to the event record at `0x00442e1a`; candidate object is `[EBX+8]). At `0x00442e22`, EAX is the candidate callback return.
3. Continue static analysis of the actual type-3 event producers and their object constructors. Identify who initializes the vtable of `0x004f3ec8` and whether its `+0x0c` callback is the initial-screen candidate.
4. Add regression tests for any newly discovered CPU/runtime behavior; keep instrumentation itself side-effect-free.
5. Do not force the screen selection. Keep the goal the first genuinely playable single-player mission, not merely a main-menu screenshot.

CI and local runtime validation are still separate. The latest confirmed CI baseline is 78 passing tests for the earlier trace commit `8ed4f20`; that result does not cover these new callback diagnostics.


## Follow-up: manager embedded event object constructor and vtable resolved — 2026-12-21

Static disassembly of the supplied retail PE resolves the object passed to the type-3 screen event:

- Manager: `0x004f3ca8`.
- Embedded embedded event object: manager `+0x220` = `0x004f3ec8`.
- Parent constructor `0x0042dfa0` writes vtable `0x004d0aa0` to this object at `0x0042e039`.
- Vtable `+0x8` = `0x00419740` (called by event insertion at `0x00443160`).
- Vtable `+0x0c` = `0x004198d0` (called by type-3 dispatcher at `0x00442e1f`).

Static disassembly of `0x004198d0` shows its normal path ends with EAX=1 and RET. Thus, if this particular embedded object is selected by a type-3 event and reaches the dispatcher, its acceptance callback is expected to succeed on its normal path. This is not runtime proof; a fault or early path in one of the called subsystem routines is still possible. It is not yet identified as the default main-menu screen.

Source commit `6cc676264c6bb741f701ba175cb7080058b7ac67` adds trace watches for `0x0042dfa0`, `0x0042e039`, `0x00419740`, and `0x004198d0`, plus an `MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE` diagnostic at the constructor's vtable write.

The latest source change has not yet been validated by CI. Check the run triggered by commit `6420be8b361186f6f790e33e25fbffb06440a603` and then check/trigger CI for `6cc676264c6bb741f701ba175cb7080058b7ac67`.

### Updated static reasoning

If the manager stays at screen index `-1`, investigate in this order:

1. Does the parent constructor `0x0042dfa0` execute, and does `0x0042e039` install vtable `0x004d0aa0` at `0x004f3ec8`?
2. Does producer branch `0x00430e77` execute and assign `0x004f3ec8` to manager `+0xc4`?
3. Does `0x00442c10` call `0x00442a50` and then queue the type-3 event through `0x00443160`?
4. Does event callback `0x00419740` run?
5. Does the dispatcher invoke `0x004198d0`, and does it return EAX=1?
6. Does the dispatcher write `0x004f3ec8` to the screen stack at `0x00442e8e` and subsequently expose a nonnegative screen index?

Do not force any of these states. The immediate implementation task remains to finish the diagnostic and runtime code path so the local test can identify the real first failing condition.


### CI result for callback and constructor diagnostics

GitHub Actions run `50674299643` (run #87) for source commit `6cc676264c6bb741f701ba175cb7080058b7ac67` completed successfully:

- Rust formatting application: passed.
- `cargo fmt --check`: passed.
- `cargo test`: passed.
- Release build: passed.

This validates the constructor/vtable trace addition as it existed in commit `6cc6762`. A subsequent tiny follow-up commit `c61dbcf893f3ed36c75a29e76b435db1714a9550` adds a post-write diagnostic at `0x0042e043` to prove the embedded object's vtable was actually stored; its CI run #89 is queued at the time of this handoff. Do not attribute run #87 to commit `c61dbcf`.

The user does not currently have a PC running. Continue source/static work and check run #89. Do not ask for local runtime traces until the user says their PC is available.


### Latest validation and diagnostic correction

Run #89 (`50674376863`) for commit `c61dbcf893f3ed36c75a29e76b435db1714a9550` completed successfully: rustfmt application, format check, tests, and release build all passed.

Follow-up commit `2c8079bd27eb80305ad6bdef5b59d793f8dd9ba8` corrects the type-3 success-branch log: at `0x00442e85`, EAX is the callback result, not the screen index. The diagnostic is now `SCREEN_SELECTION_ACCEPTED`, and it reads the candidate index separately from manager `+0xc8`. The actual post-store log remains `SCREEN_SELECTION_STORED` at `0x00442e95`. This tiny correction is not yet covered by a completed CI run at the time of this handoff.


### Critical correction: 0x00430e77 is inside an MFC WM_COMMAND handler

The retail table at `0x004d0d00` contains six-DWORD records matching MFC `AFX_MSGMAP_ENTRY` layout. The entry at `0x004d0d30` maps `WM_COMMAND` (`0x0111`), code `0`, command ID `0x9c53`, signature `0x0c`, to handler `0x00430d80`. Neighboring entries map IDs `0x6a`, `0x6b`, `0x9c55`, `0x9c56`, and `0x9c57` to other handlers.

Therefore `0x00430d80` is a command handler reached through MFC command dispatch, not a proven unconditional startup function. Its body performs COM/DirectPlay-related setup and conditionally assigns object `0x004f3ec8` to manager `+0xc4`. `0x00430e77` is part of that handler. The exact user-visible meaning of command ID `0x9c53` is not established, but it must not be used as a proxy for default main-menu initialization.

The vtable resolution for `0x004f3ec8` remains valid, but this object should be called the manager's embedded event object, not the initial screen, until its UI role is established. The source trace labels were renamed accordingly in commit `e8921acf8f567ba8edf11c9c16700361414f9890`.

### Revised investigation priority

1. Identify the actual startup path that initializes/selects the default screen; do not assume command ID `0x9c53` is involved.
2. Map all manager embedded objects and their constructors/vtables: `+0x1a0`, `+0x1c8`, `+0x1d0`, `+0x1d8`, `+0x208`, and `+0x220`.
3. Identify which object corresponds to the default main menu from constructor call flow, resource references, and the startup event producer.
4. Keep the new type-3 callback diagnostics because they apply to all candidate screen objects and can reveal acceptance/selection once the correct producer is identified.
5. Do not force a screen transition or infer the main menu from the network command handler.


### Embedded child-object inventory and trace fix

Static constructor/vtable mapping:

| Object | Offset | Vtable | slot +0x8 | slot +0x0c |
|---|---:|---:|---:|---:|
| `0x004f3e48` | `+0x1a0` | `0x004d0b18` | `0x00404e80` | `0x0042ea20` |
| `0x004f3e70` | `+0x1c8` | `0x004d0af0` | `0x00404e80` | `0x0042eb20` |
| `0x004f3e78` | `+0x1d0` | `0x004d0ac8` | `0x00404e80` | `0x0042f9d0` |
| `0x004f3e80` | `+0x1d8` | `0x004d0b68` | `0x00404e80` | `0x0042edb0` |
| `0x004f3eb0` | `+0x208` | `0x004d0b90` | `0x00404e80` | `0x0042eed0` |
| `0x004f3ec8` | `+0x220` | `0x004d0aa0` | `0x00419740` | `0x004198d0` |

The shared slot `+0x8` target `0x00404e80` is a bare RET stub for the first five objects. The distinct slot `+0x0c` targets contain their acceptance/activation work. These addresses do not yet establish the user-visible role of each object or which one is the default main menu.

Source commit `5aa4660132a1766bc004b67664a78d53563576df` corrects dynamic callback attribution: the trace now checks ECX as the thiscall object pointer instead of scanning candidate objects and taking the first matching callback address. This matters because five embedded objects share the same `0x00404e80` callback. The missing candidate `0x004f3e70` was added. The trace now logs the object whose callback is actually executing rather than potentially mislabeling it.


### Latest CI validation for the diagnostic series

The following GitHub Actions runs all completed successfully (formatting, tests, and release build):

- Run #90, `50674437535`, commit `2c8079bd27eb80305ad6bdef5b59d793f8dd9ba8`.
- Run #92, `50674618891`, commit `e8921acf8f567ba8edf11c9c16700361414f9890`.
- Run #94, `50674751465`, commit `5aa4660132a1766bc004b67664a78d53563576df`.

This validates the current CPU diagnostic changes through the ECX-based callback attribution fix. It does not validate retail execution, actual screen selection, or game playability.


## New retail menu route discovery — 2026-12-21

Parsed the retail `.rsrc` named menu `MYMENU` and correlated its command IDs to MFC `AFX_MSGMAP_ENTRY` records in `.rdata`:

| Menu item | Command ID | Handler |
|---|---:|---:|
| Game → Start | `0x0068` | `0x00430740` |
| Game → Multi Player Start | `0x9c53` | `0x00430d80` |
| Campaign C1 | `0x9c55` | `0x00431270` |
| Campaign C2 | `0x9c56` | `0x00431290` |
| Campaign C3 | `0x9c57` | `0x004312b0` |
| Campaign C4 | `0x9c58` | `0x004312d0` |
| Campaign C5 | `0x9c59` | `0x004312f0` |
| Campaign C6 | `0x9c5a` | `0x00431310` |

This conclusively identifies `0x00430d80` as Multi Player Start, not normal Start. The normal single-player Start handler `0x00430740` clears globals `0x004f3df4` and `0x004f3ea8`, loads manager `0x004f3ca8`, then tail-jumps to `0x0042e490`. That calls manager update `0x00442c10), which invokes vtable `+0xac` and queues the manager's current event pointer via `0x00443160` when initialization succeeds.

Manager vtable `0x004d09e0` slot `+0x58` is `0x0042e520`. That method performs resource/subsystem initialization, calls `0x004429d0`, and sets manager `+0xc4` to embedded child `manager + 0x1a0 = 0x004f3e48` at `0x0042e5fc`. The child has vtable `0x004d0b18), with acceptance callback `0x0042ea20` at slot `+0x0c`. This is the leading candidate for the screen requested by Game → Start, but exact UI role and runtime execution are unverified.

Campaign handlers `0x00431270` through `0x00431310` pass selector values 1–6 and embedded child `manager + 0x1d8 = 0x004f3e80` to `0x0042e4d0`. That helper first updates the manager through `0x0042e490), stores the campaign selector at manager `+0x14c), then calls `0x00417770` with global campaign object `0x004f0cc0`. Further downstream campaign-to-mission flow remains to be mapped.

Source commit `95410d369bd8e35dc07019d719945973e92f2c0c` adds trace points for:
- Normal single-player Start handler entry and dispatch.
- Default screen candidate initialization and manager event-slot assignment.
- All six campaign menu handler entries and call arguments.
- `0x0042e4d0` event request arguments and return from manager refresh.

### Current next steps

1. Check CI for `95410d369bd8e35dc07019d719945973e92f2c0c`.
2. Trace static downstream behavior of `0x00417770`, `0x004177d0`, and global `0x004f0cc0` to identify campaign-to-mission loading.
3. Identify how/when vtable slot `0x0042e520` is invoked by the normal window lifecycle; do not assume it executes merely because it is present in the vtable.
4. Determine whether the current boot probe implements the Windows message pump and MFC command routing required to dispatch menu command `0x68`. If it does not, add a separate explicit host-side command-injection test mode only after validating call/return ABI and startup readiness. Label it a test harness, not natural UI input.
5. Keep main untouched, don't modify retail assets or Wine prefix, and don't synthesize guest manager state.

User's PC is unavailable. Continue static analysis/source implementation remotely; do not ask for a runtime trace until user says the PC is available.


### Campaign-state field mapping correction

The setter at `0x00417770` writes:
- `[0x004f0cc0 + 0xe0]` = second stack argument, the Use ZBD Files mode boolean.
- `[0x004f0cc0 + 0xdc]` = first stack argument, the campaign selector 1–6.

So campaign selector is at absolute `0x004f0d9c`; Use ZBD Files mode flag is at `0x004f0da0`. Source commit `4ffecd0f172298c84a694d11762b4af197d38623` adds `CAMPAIGN_STATE_UPDATED` after the setter returns to log the selector, mode boolean, actual manager event pointer, and screen-manager state.


### Further screen routing and game-screen initialization path

Static vtable analysis reveals the next steps after the manager's embedded child at `+0x1a0` (`0x004f3e48)) is accepted:

- Its vtable slot `+0x10` is `0x0042eac0`. This reads global route flag `0x004f3df4).
  - Nonzero: queues child `manager +0x1d8 = 0x004f3e80`.
  - Zero: calls `0x004630e0`; if that returns zero, queues child `manager +0x1c8 = 0x004f3e70`.
- Normal Game → Start handler `0x00430740` clears `0x004f3df4`, so it enters the zero-flag route (subject to helper result). The flag's general semantics remain unknown; trace label uses neutral `screen_route_flag`.
- Child `0x004f3e70` accepts through `0x0042eb20`.
- Child `0x004f3e80` accepts through `0x0042edb0). This callback reads campaign selector global `0x004f0d9c`, copies it to object `+4) if unset, calls `0x0042ecb0), and returns 1 on the normal path. `0x0042ecb0` checks ZBD-files mode global `0x004f0da0` and builds campaign-specific resource/config state when present.
- The `0x004f3e80` object's vtable slot `+0x10` is `0x0042ee70`. It conditionally queues manager child `+0x208 = 0x004f3eb0` via `0x00443160`.
- Child `0x004f3eb0` has vtable `0x004d0b90), acceptance callback `0x0042eed0). That callback performs game setup and calls campaign resource initializer `0x00417810` at `0x0042f006), then `0x00417a00` on success. `0x00417810` reads selector global `0x004f0d9c`, defaults it to 1 if zero, loads campaign-indexed resources/configuration, and normally returns 1.

This gives a plausible static route from campaign selection to the actual game-screen initialization, but it is not runtime proof. The decisive next evidence is whether the campaign screen callback `0x0042edb0` runs, whether its slot `+0x10` callback `0x0042ee70` queues `0x004f3eb0`, and whether `0x0042eed0` completes `0x00417810`.

Source commits:
- `6c023719ecd66cf5b88415b8eff96a031486cf69` — first campaign-to-game transition/resource-init diagnostics.
- `c6ca593bdc2908c7b4990859e19c9a869295bad9` — correct queued event argument read at `0x0042ee8f`.
- `c523d37ebf623da1ab26e0bfb37840bd93a19e56` — trace initial screen routing and campaign acceptance callbacks.
- `9729b7c613988133071e42b5658c6e762a0c9d23` — rename ambiguous flag label to `screen_route_flag`.

Check CI for these commits before treating source instrumentation as validated. Continue static analysis of the fallback screen `0x004f3e70` and the campaign event producer/consumer conditions. Do not synthesize menu commands or screen state.


### CI validation for the single-player/campaign trace series

All relevant source commits in this series have now passed the GitHub Actions Rust job (formatting, tests, release build):

- Run #97 `50676981804` — commit `95410d369bd8e35dc07019d719945973e92f2c0c`.
- Run #99 `50677090750` — commit `4ffecd0f172298c84a694d11762b4af197d38623`.
- Run #101 `50677271093` — commit `6c023719ecd66cf5b88415b8eff96a031486cf69`.
- Run #102 `50677291362` — commit `c6ca593bdc2908c7b4990859e19c9a869295bad9`.
- Run #103 `50677348733` — commit `c523d37ebf623da1ab26e0bfb37840bd93a19e56`.
- Run #104 `50677367790` — commit `9729b7c613988133071e42b5658c6e762a0c9d23`.

All six runs completed successfully. This validates source formatting, tests and release compilation only; none executes the retail game or proves that any of the traced callbacks runs in the real application.


### Full manager event protocol traced

Full disassembly of `0x00442d00` confirms:
- Type 1 pops: current screen vtable `+0x18`, clears current stack slot, decrements index, calls newly exposed screen vtable `+0x20`.
- Type 2 pushes: current screen vtable `+0x1c` with event arg, candidate vtable `+0x0c`; on nonzero return increments index and stores candidate.
- Type 3 selects/replaces: current screen vtable `+0x18`, candidate vtable `+0x0c`; on nonzero return replaces current stack slot, otherwise calls current screen `+0x0c`.
- All types advance ring-buffer head `manager +0x124` and decrement pending count `manager +0x144`. Post-store count is visible at `0x00442efc`.

Source commits:
- `a8196ad9b80462e64615e7eefac8a239c1c5fcb0` adds event type/record diagnostics, type-2 push callback call/return, type-1 pop/index/resume callback logs, and event-type metadata on selection acceptance.
- `0acd045f88a0c084060d47964b9b88a2302716e8` corrects `SCREEN_EVENT_CONSUMED` to run after the pending-count store at `0x00442efc`.

This makes the event instrumentation cover push, pop and replace/select, including actual queue consumption. Check CI for these latest commits before proceeding.


## WM_COMMAND test harness implemented — 2026-12-21

Important correction to the interpretation of the earlier idle manager state: the bootstrap probe already dispatches guest USER32 messages, but its synthetic startup seed posts only `WM_SHOWWINDOW`, `WM_ACTIVATE`, `WM_SETFOCUS`, `WM_SIZE`, and `WM_PAINT`. It does not send Game → Start. Therefore manager screen index `-1` with no pending events can be a normal idle state before a user command; it is not sufficient evidence of a broken screen manager.

### New opt-in command injection

Set `RECOIL_INJECT_COMMAND=0x68` (or `104`) to enqueue the actual guest `WM_COMMAND` for Game → Start. Campaign IDs `0x9c55`–`0x9c5a` are also supported. Optional `RECOIL_INJECT_COMMAND_HWND` overrides the target guest window; otherwise it resolves focused window to top-level root and then falls back to a registered top-level window.

The message is placed into the existing guest message queue and passes through the guest window procedure via USER32 `GetMessageA`/`DispatchMessageA`. This is not a direct call to `0x00430740`, and it does not write any game-manager state. It is explicit, one-shot per probe run, and logs `INJECT_WM_COMMAND`.

Source commits:
- `0396cbfa9ba2feca11bd719900103d5e0c97e12c` — add WM_COMMAND queue injection and `synthetic_command_sent`.
- `a64b8441f2057bf29145331d8a017729211bd97d` — add parsing/window-routing tests and reject invalid explicit HWNDs.
- `663bcb48f43479e2a8fe74880cfa88eea363d6a2` — add `StopReason::MessageQueueEmpty` for deterministic cooperative return from a genuinely empty GetMessage queue.
- `9b96096053115badc9de41d8dceb29e44c8aa413` — distinguish truly empty queue from a non-empty queue with no matching filtered message.

CI runs #109–#112 all passed formatting, tests, and release build. Run #112 reports **81 tests passed, 0 failed**.

### Next local test command (Fish)

```fish
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_INJECT_COMMAND 0x68
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-singleplayer-start-trace.log
```

Expected trace starts with `INJECT_WM_COMMAND`, then should reach `SINGLE_PLAYER_START_COMMAND_ENTER` at `0x00430740). If it doesn't, inspect `CREATEWINDOW` logs and use the registered top-level guest HWND with `RECOIL_INJECT_COMMAND_HWND`. Do not treat `MessageQueueEmpty` as a crash; it is the guest's deterministic idle boundary.

The user has no PC running at present. Continue static work remotely; no local runtime claims.


### Screen transition gates resolved as animation timers

Helper `0x004630e0` is not a generic availability check. Its IAT call at `0x004630e6` is `WINMM!timeGetTime`; it converts milliseconds to seconds with float constant `0.001` at `0x004d2580`, then calls `0x00463000`.

`0x00463000` updates a timeline/animation controller:
- Null current node at controller `+0x1c` -> EAX=0.
- Active node -> update using elapsed time and virtual callbacks.
- Completed node -> advance to next node; active/update path returns EAX=1.

This gates screen transitions:
- `0x0042eac0`: if route flag is zero, queue fallback screen `0x004f3e70` only after child `+8)'s animation controller returns zero.
- `0x0042ee70`: if object `+0x28` is zero, queue game screen `0x004f3eb0` only after its `+8) animation controller returns zero.
- `0x0042ec80`: another transition path waits on an animation controller at `+0x10) before queueing `0x004f3e70`.

So a delayed event can be expected animation sequencing, not a stuck manager. Commits `4f16b822d00a907cb734f1a96bf73bcf588ed59d` and `d1702685522cb0365b557ccccb7eb2e544db5af2` add the animation gate traces; the latter avoids relying on volatile ECX after helper calls.


### CI result for animation-gate diagnostics

- Run #114 `50677931235` for `4f16b822d00a907cb734f1a96bf73bcf588ed59d`: success.
- Run #115 `50677950525` for `d1702685522cb0365b557ccccb7eb2e544db5af2`: success.

Both passed formatting, tests and release build. Latest confirmed suite count remains 81 tests, 0 failures (run #112); run #115 also passed the full job after the animation-gate trace fix.


Command target selection was hardened in commit `3da8bb91cc7d54a7e79a2c1dbc877733049310bc`: without an explicit HWND override, injection prefers a registered top-level guest window with an attached menu (the MFC frame) over a focused splash/child window. Added a unit test for this. Explicit HWND still resolves to its top-level root.


### Latest command-targeting validation

Commit `3da8bb91cc7d54a7e79a2c1dbc877733049310bc` passed GitHub Actions run #117 (`50678102957`): formatting, release build, and **82 tests passed, 0 failed**. The new test verifies that when the focused window belongs to a splash/child window but a main frame has a menu, the injected command is routed to the main frame.

### Expected trace for the single-player Start command

With `RECOIL_INJECT_COMMAND=0x68`, expected control-flow evidence (still unverified against retail execution):

1. `INJECT_WM_COMMAND` targets the top-level menu window.
2. MFC routes WM_COMMAND ID `0x68` to `0x00430740` (`SINGLE_PLAYER_START_COMMAND_ENTER`).
3. The handler clears route flags and calls manager refresh at `0x0042e490`.
4. Manager queues its current event candidate, expected to be embedded child `0x004f3e48`.
5. Type-3 dispatcher invokes candidate acceptance callback `0x0042ea20` and stores the accepted screen.
6. Its vtable `+0x10` method `0x0042eac0` checks route flag and timer/animation gate `0x004630e0`. With route flag zero, it queues fallback screen `0x004f3e70` only when the animation controller returns zero.
7. The fallback screen acceptance callback is `0x0042eb20`.

If step 4 has no candidate, inspect whether manager initialization method `0x0042e520` ran and assigned `manager +0xc4 = 0x004f3e48`. If step 6 returns 1, the transition is waiting on animation, not necessarily stuck.

For campaign command `0x9c55` (C1), expected evidence is campaign handler `0x00431270`, selector/ZBD-mode write to globals `0x004f0d9c`/`0x004f0da0`, campaign screen acceptance `0x0042edb0), animation gate `0x0042ee70), enqueue of game screen `0x004f3eb0), and game-screen acceptance `0x0042eed0` calling resource initialization `0x00417810`. The trace labels for each step are in `cpu.rs`.


### CI for main-frame command targeting

Run #117 `50678102957` for commit `3da8bb91cc7d54a7e79a2c1dbc877733049310bc` completed successfully: formatting, release build, and **82 tests passed, 0 failed**. This includes the main-frame-with-menu preference test for WM_COMMAND injection.


## Follow-up: USER32 single-instance guard implemented — 2026-12-21

### Static finding

Manager init method `0x0042e520` starts with `0x0042e990`, a single-instance guard. The helper calls imported `USER32!FindWindowA` at IAT VA `0x004cc628` with class string `RecoilClass` (pointer `0x004dcac0` -> string at `0x004dcac8`) and a null title. If a matching top-level window exists, it obtains its MFC wrapper, resolves the last active popup, restores it if iconic, foregrounds it, and returns zero to stop a second instance. If none exists, it returns one; `0x0042e535` tests that result and continues manager initialization.

This is an early startup gate. It is independent of DirectPlay and event acceptance. The prior `FindWindowA` bootstrap implementation returned zero unconditionally, so it could not represent this guard correctly.

### Implementation commits

- `d1f854a` — first implementation of `FindWindowA` over guest window state.
- `09eff89` — initial test-fixture corrections.
- `c504d6e` — corrected guest string addresses/fixture sizes; CI passed.
- `e179db3` — corrected top-level matching: `WS_CHILD` excludes child windows, but owned top-level windows remain searchable.
- `c37a4e7` — added `FINDWINDOWA` trace log.
- `80155c9` — model minimized state, restore behavior, and foreground HWND for the duplicate-instance activation path.
- `65b623a` — add regression test for `IsIconic`, `ShowWindow(SW_RESTORE)`, and foreground tracking.

Current guest USER32 model stores each created window's class and initial title, supports class atoms and optional title matching, excludes `WS_CHILD` windows, and removes class metadata on destroy. It tracks minimized state and foreground window. `GetLastActivePopup` currently returns the given live HWND; separate popup-owner tracking remains future work.

### CI

- Run #121 (`50731684874`), commit `c504d6e`: 85 passed, 0 failed; format check and release build passed.
- Run #122 (`50731722412`), commit `e179db3`: 85 passed, 0 failed; format check and release build passed.
- Run #123 (`50731758013`), commit `c37a4e7`: 85 passed, 0 failed; format check and release build passed.
- Run #124 (`50731855547`), commit `80155c9`: 85 passed, 0 failed; format check and release build passed.
- Run #125 (`50731893094`), commit `65b623a`: 86 passed, 0 failed; format check and release build passed.

The two earlier failed runs (#119 and #120) were caused by test fixture pointer/length mistakes in the new tests; these were corrected before run #121. No production-code failure remained in those runs.

### Next implementation target

Continue along the real default-start path. The next initialization segment in `0x0042e520` builds a `WNDCLASSA` and calls MFC42 ordinal 1232 through thunk `0x004c5d44`. The ordinal map identifies this as `AfxRegisterClass(WNDCLASSA*)`, not `AfxRegisterWndClass` (ordinal 1233). The structure uses style `0x0b`, `DefWindowProcA`, the module instance, icon resource ID `0x97`, cursor resource ID `0x7f00`, a black solid brush from `CreateSolidBrush(0)`, a null menu name, and class name `RecoilClass`. The brush model is no longer a generic opaque stub: solid/stock brush objects and selected-brush lifetime tracking are implemented. Preserve the fail-closed rule: don't invent window creation or manager state to bypass failed class registration.

The user's PC remains unavailable; continue source/static work only. CI is stopped because GitHub minutes are unavailable; do not trigger or retry Actions. Do not claim retail runtime validation.


## Follow-up: retail route-flag producers and campaign flow mapped — 2026-12-21

Static scan of the retail PE found five writes to route flag `0x004f3df4`:

- `0x00430747` (next EIP `0x0043074c`): command `0x68`, clears route flag and secondary flag `0x004f3ea8`, then calls manager processing.
- `0x00430760` (next EIP `0x00430769`): MFC command `0x9c51`, sets route flag then jumps to handler `0x00430770`.
- `0x00430df4` (next EIP `0x00430dfb`): command `0x9c53`, DirectPlay/COM handler, sets route and secondary flags.
- `0x00431a38` (next EIP `0x00431a3f`): Westwood Online command `0x9c7e`, sets route and secondary flags before `0x0043efe0`.
- `0x0041a6b1` (next EIP `0x0041a6b8`): later UI/event path, sets route flag before `0x00433710`.

MFC `WM_COMMAND` map around `0x004d0c10`:
- `0x68` -> `0x00430740` (single-player-start command).
- `0x9c51` -> `0x00430760`.
- `0x65` -> `0x00430770`.
- `0x67` -> `0x004308a0`.
- `0x9c53` -> `0x00430d80`.
- `0x9c55` through `0x9c5a` -> `0x00431270` through `0x00431310`, campaign selectors 1–6.

Static screen flow:
1. The intro screen object `0x004f3e48` is accepted through `0x0042ea20`, which loads `fmv.zrd` entry `INTRO`.
2. Its update method `0x0042eac0` checks route flag `0x004f3df4`.
3. Route flag nonzero queues campaign-screen object `0x004f3e80` (manager `+0x1d8)); route flag zero waits for the intro animation controller then queues fallback/main-menu candidate `0x004f3e70` (manager `+0x1c8)).
4. Campaign screen acceptance callback `0x0042edb0` reads the selected campaign and initializes its campaign/intro resource.
5. Campaign screen update callback `0x0042ee70` queues game-screen object `0x004f3eb0` (manager `+0x208)) after its animation gate.
6. Game-screen acceptance callback `0x0042eed0` performs game-mode setup and reaches campaign resource initialization at `0x00417810`.

The route flag is explicitly cleared by single-player-start command `0x68`, so the default route proceeds intro -> fallback/main menu. Campaign selector commands `0x9c55`–`0x9c5a` carry the campaign-screen object and selector 1–6. Still unknown statically: which normal UI interaction changes the route flag for the single-player campaign-selection route, and which exact command is expected after the default main menu.

Source commit `2e17bea2ef4b39184939c2ef3511e036b9c4142d` adds `SCREEN_ROUTE_FLAG_WRITE` logs after every static route-flag store. It records the flags, campaign globals, manager event pointer, screen index, and pending count.

### CI

The latest completed CI run before this route-flag instrumentation is run #125 (`50731893094`), commit `65b623a`: 86 tests passed, 0 failed; formatting and release build passed. Commit `2e17bea` remains unvalidated; do not run CI while GitHub minutes are unavailable.

### Next investigation

1. Identify the exact user-visible labels/resources associated with command IDs `0x68`, `0x9c51`, `0x65`, `0x67`, and `0x9c55`–`0x9c5a`.
2. Treat `0x00431a38` / `0x0043efe0` as the Westwood Online path (`0x9c7e`); the remaining unresolved route-flag path is `0x0041a6b1` and its caller.
3. Trace `0x0041a6b1` and its caller to identify the later in-game route transition.
4. Continue auditing game-screen acceptance at `0x0042eed0` and the exact prerequisites for `0x00417810`.
5. Leave commit `2e17bea` unvalidated until CI minutes are restored. No retail runtime validation has occurred; the user's PC is still unavailable.


## Follow-up: sequenced campaign command injection and resource bootstrap — 2026-12-21

### Screen-gated command sequence

Source commits `434c6a8`, `c1c1057`, `41043e7`, `02bb922`, and `430a573` add multi-step WM_COMMAND injection to the guest USER32 message pump.

New environment variable syntax:

```text
RECOIL_INJECT_COMMAND_SEQUENCE=0x68,0x9c55@0x004f3e70
```

- First command `0x68) is injected after the initial synthetic window messages drain.
- Second command `0x9c55) is held until the current top-of-stack screen object is exactly `0x004f3e70` (the fallback/main-menu candidate) and manager pending-event count at `0x004f3dec` is zero.
- The sequence parser accepts up to 16 comma-separated command IDs. Append `@0xSCREEN_OBJECT` to gate a command on a screen. Decimal and `0x` hexadecimal values are accepted.
- The existing single-command variable `RECOIL_INJECT_COMMAND` remains supported. Do not set it at the same time as `RECOIL_INJECT_COMMAND_SEQUENCE`.
- `RECOIL_INJECT_COMMAND_HWND` remains available to target a specific guest window.

The scheduler reads the actual screen index at `0x004f3d70`, resolves the top stack entry from `0x004f3d80 + index * 4`, and checks the pending-event count before injecting a gated command. It does not alter screen state or synthesize the campaign transition. Tests cover parsing, active stack resolution, waiting for the event queue to drain, waiting for the correct screen object, and then enqueueing the command.

Suggested Fish command for the next local session:

```fish
set -e RECOIL_INJECT_COMMAND
set -lx RECOIL_INJECT_COMMAND_SEQUENCE '0x68,0x9c55@0x004f3e70'
set -lx RECOIL_FILE_TRACE 1
set -lx RECOIL_DDRAW_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_API_TRACE 1
cargo run --release -- boot-probe /home/jaspreet/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-single-player-sequence.log
```

This is a proposed probe command, not yet run locally. The user's PC remains unavailable.

### Campaign resource bootstrap findings

Static disassembly of `0x0042ef00` shows it calls `0x00417810` and, if successful, `0x00417a00`. The resource initializer `0x00417810`:

- Formats `m%d.gs` or `m%d_zbd.gs` depending on mode flag `state + 0xe0), using campaign/mission selector `state + 0xdc` (defaulting zero to 1).
- Formats `M%d` into global `0x004f0ca0`.
- Resolves `world1`, `camera1`, `window1`, and `display`.
- Loads further data through resource IDs `0x102`, `0x10e`, `0x103`, and `0x104`.
- The following `0x00417a00` initializer loads `pickup.zrd`, `effects.zrd`, and `anim.zrd). The preceding campaign transition references `StartAnims.zrd`, `objectives.zrd`, and `LOAD_GAME_START`.

The InstallShield cabinet's visible filename metadata includes `m1.zmap` through `m12.zmap`. `data1.cab` has InstallShield signature `ISc(`, not Microsoft CAB, so standard CAB extraction is not applicable. The exact relation between the runtime's `m%d.gs` names and the `.zmap` files remains unproven.

### CI

Run #132 (`50732664309`), commit `02bb922`, completed successfully: 89 passed, 0 failed; rustfmt, format check, and release build passed. The subsequent commit `430a573` strengthens the scheduler test to verify both the pending-event gate and screen-object identity gate; CI for this final test refinement still needs checking.

### Next

1. Check CI for `430a573`.
2. Continue static analysis of `0x00417a00` and the asset/resource loading helpers to identify exact file-open and failure paths for campaign 1.
3. Verify how the `.zmap` file is resolved relative to the `M1` resource group and the `m1.gs` script identifier.
4. Keep the command sequence gated on the fallback screen object and drained queue. Do not inject campaign command early.
5. Do not claim a playable mission until the local probe reaches and sustains the actual game loop.


### Opt-in file-open diagnostics

Source commit `c9bd15e9a39a10f15cc36f41f47e3bf1f5fb5660` adds file path diagnostics behind `RECOIL_FILE_TRACE=1`:

- `CRT_FOPEN` / `CRT_FOPEN_MISSING`
- `CRT_FREOPEN` / `CRT_FREOPEN_MISSING`
- `KERNEL_CREATE_FILE` / `KERNEL_CREATE_FILE_MISSING`

Success logs include guest path and resolved host path; CreateFile also logs desired access and disposition. This is intended to identify the first missing resource in the campaign path without changing file-open behavior.

### CI update

- Run #133 (`50733081867`), commit `430a573`: 89 passed, 0 failed; format check and release build passed. The scheduler test now proves it waits for both pending-event drain and the expected screen object.
- Run #135 (`50733212260`), commit `c9bd15e`: 89 passed, 0 failed; format check and release build passed. File-open diagnostics compile cleanly.

### Updated local probe command

When the PC is available, enable the sequenced command injection and file tracing together:

```fish
set -e RECOIL_INJECT_COMMAND
set -lx RECOIL_INJECT_COMMAND_SEQUENCE '0x68,0x9c55@0x004f3e70'
set -lx RECOIL_FILE_TRACE 1
set -lx RECOIL_DDRAW_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_API_TRACE 1
cargo run --release -- boot-probe /home/jaspreet/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-single-player-sequence.log
```

Do not run this until the local PC is available. It is only the prepared next probe, not an execution result.


## Critical correction: campaign global +0xe0 is the ZBD-files mode, not an event pointer — 2026-12-21

A closer look at the menu-owning frame constructor and the six campaign handlers corrects the earlier interpretation of `0x004f0da0`:

- Global game-state object: `0x004f0cc0`.
- `+0xdc` / `0x004f0d9c`: selected campaign index.
- `+0xe0` / `0x004f0da0`: **Use ZBD Files** boolean. It is not a pointer.
- The campaign command handlers `0x00431270`–`0x00431310` read the frame object's `+0x1d8` option flag and pass that as the second argument to `0x00417770). They do not pass the manager's campaign screen child as an event pointer.
- `0x0042edb0` reads the campaign selector and passes the mode flag into `0x0042ecb0` to build campaign-specific resource/config state.

The named `MYMENU` resource was parsed. Relevant labels:

- Game → Start: `0x68`.
- Game → Multi Player Start: `0x9c53`.
- Game → Westwood Online...: `0x9c7e`.
- Campaigns → C1: Island Storm: `0x9c55`.
- Campaigns → C2: Dust and Metal: `0x9c56`.
- Campaigns → C3: Thermal Meltdown: `0x9c57`.
- Campaigns → C4: Poison Valley: `0x9c58`.
- Campaigns → C5: Cold Kill Chaos: `0x9c59`.
- Campaigns → C6: Network Showdown: `0x9c5a`.
- Campaigns → Use ZBD Files: `0x9c6b`.
- Campaigns → Use ZBD Textures: `0x9c7b`.
- Options → Software - GameZ: `0x9c83`.
- Options → 3D Card 1: `0x9c72`.
- Options → 3D Card 2: `0x9c75`.
- Options → 3D Card 3: `0x9c76`.

The frame constructor `0x004303d0` sets its `+0x1d8` Use ZBD Files field to 1 at `0x004304e5` and copies it to `0x004f0da0` at `0x0043055d`. Texture mode global `0x004e073c` is also statically initialized to 1, and the constructor checks the Use ZBD Textures menu item accordingly. Both ZBD modes are on by default.

Do not inject `0x9c6b` or `0x9c7b` in the first campaign test: these are toggles, so they would turn the default-on modes off. The sequence stays `0x68,0x9c55@0x004f3e70`; the campaign initializer should then choose `m1_zbd.gs` rather than `m1.gs`.

The route-flag write at `0x00431a38` is inside the Westwood Online command handler (`0x9c7e`), not the single-player route. The write at `0x00430df4` is Multi Player Start (`0x9c53`). Game → Start (`0x68`) clears the flag. The `0x00430760` handler for `0x9c51` is not present in the parsed `MYMENU`; its UI role is still unknown.

Source commits `685467b` and `d916173` correct the CPU trace labels and add explicit `ZBD_FILES_DEFAULT`, `ZBD_FILES_MODE_GLOBAL`, and `ZBD_TEXTURES_DEFAULT` diagnostics. `CAMPAIGN_STATE_UPDATED` now reports the manager event pointer separately from the ZBD-files mode flag.


### Latest CI for ZBD trace corrections

- Run #137 (`50733847843`), commit `685467b`: 89 passed, 0 failed; format check and release build passed.
- Run #138 (`50733876604`), commit `d916173`: 89 passed, 0 failed; format check and release build passed.

The source trace now distinguishes the manager's actual event pointer from the game-state ZBD-files boolean. Do not interpret `0x004f0da0` as a pointer.


### Mission 1 resources found in the supplied archives

A static raw-string inspection of the actual uploaded packs confirms the expected Mission 1 resources are present:

- `gamez.zbd`: `M1`, `world1`, `window1`, `camera1`, `display`.
- `anim.zbd`: `..\\data\\m1\\zrdr\\anim.zrd`, `start_single_m1.zrd`, plus many M1 animation/model paths.
- `zrdr.zbd`: `anim.zrd`, `pickup.zrd`, `StartAnims.zrd`, `objectives.zrd`, and objective/message IDs such as `MSG_M1_O1_SUMMARY), `MSG_M1_O1_OBJ), and `MSG_M1_O1_COMP).
- All five supplied texture packs contain the `M1` group marker at directory offset `0x2026), consistent with the known shared texture-name directory.

The exact offsets in `gamez.zbd`: `M1=0x104`, `world1=0x1b3d54`, `window1=0x1b3e18`, `camera1=0x1b3edc), `display=0x1b3fa0`.

The archive strings confirm that the expected Mission 1 resources exist in the supplied packs, but actual guest path resolution and resource-open success remain unverified until the local run with `RECOIL_FILE_TRACE=1`.


### Latest CI: FindWindowA owned-window semantics

Run #141 (`50734431766`), commit `1bdf248f03cb6b3dfede62f68b15504dc6f77315`, completed successfully:
- `cargo fmt --check`: passed.
- `cargo test --all-targets`: 89 passed, 0 failed.
- `cargo build --release`: passed.

The added regression verifies that `FindWindowA` excludes `WS_CHILD) windows but still finds an owned top-level window.


## Follow-up: first-campaign init script dependency found — 2026-12-21

### Read of the latest handoff

Read the current `NEXT_CHAT_PROMPT.md` on `runtime/v0-bootstrap` (file blob SHA `8815457e3f20ce92acb950b3f35630933f71dc86`, 2,497 lines). Its latest completed section records:
- Campaign mode global `0x004f0da0` is **Use ZBD Files**, not a pointer.
- Both Use ZBD Files and Use ZBD Textures are enabled by default.
- Retail menu labels/IDs are confirmed, including Game → Start `0x68` and Campaigns → C1: Island Storm `0x9c55`.
- Mission 1 named resources are present in the uploaded ZBD packs.
- Sequenced command injection and `RECOIL_FILE_TRACE` are implemented.
- Run #138 passed with 89 tests, format check and release build.
- No local retail runtime probe has been run for this prepared sequence.

### New static finding: `support\\initm1.gw`

A complete mapped-image disassembly of the retail executable shows that `0x00417810` checks an additional campaign-specific file before selecting the `m%d.gs` / `m%d_zbd.gs` resource name:

- Format string at `0x004db034`: `support\\initm%d.gw`.
- Campaign selector comes from state `+0xdc), with zero normalized to 1.
- For C1, the expected path is `support\\initm1.gw`.
- It passes the formatted path to file/resource object `0x004edb78) via `0x004c1500`.
- The uncached path in `0x004c1500` calls imported `MSVCRT!fopen` at IAT VA `0x004cc5b8` with mode `"r"` (string `0x004df81c`), then obtains file metadata/length and hands the stream to the loader.
- Only after that lookup does the initializer format `m1_zbd.gs` (default ZBD-files mode) or `m1.gs`, register the `M1` group name, and resolve `world1`, `camera1`, `window1), and `display`.

This is a new dependency, separate from the named resources found inside `gamez.zbd`, `anim.zbd), and `zrdr.zbd`. The InstallShield `data1.cab` has not been unpacked; a raw-string search not finding the path does not establish that the installer lacks it.

### Next local probe interpretation

The existing `RECOIL_FILE_TRACE=1` instrumentation covers this `fopen` call. Inspect for:

- `CRT_FOPEN path="support\\initm1.gw" mode="r"` and its resolved path; or
- `CRT_FOPEN_MISSING path="support\\initm1.gw" mode="r"`.

If missing, inspect the installed retail `support/` directory and the probe's asset-root/current-directory mapping before investigating the ZBD parser. Do not fabricate the file or bypass the resource loader.

The prepared Fish probe remains:

```fish
set -e RECOIL_INJECT_COMMAND
set -lx RECOIL_INJECT_COMMAND_SEQUENCE '0x68,0x9c55@0x004f3e70'
set -lx RECOIL_FILE_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_API_TRACE 1
cargo run --release -- boot-probe /home/jaspreet/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-single-player-sequence.log
```

This is still a prepared command, not a runtime result. The user's PC remains unavailable.


### Init-script lookup trace instrumentation and validation

Commit `e67d921416a414a04e2b4fe40bcb2887b1eff681` adds three opt-in EIP trace records to distinguish the init-script path from cache hits:

- `CAMPAIGN_INIT_SCRIPT_LOOKUP` at `0x00417883`: formatted path, path pointer, resource object, selector.
- `CAMPAIGN_INIT_SCRIPT_RESOURCE_OPEN` at `0x004c1500`: path passed to the file/resource object.
- `CAMPAIGN_INIT_SCRIPT_FOPEN_FALLBACK` at `0x004c1567`: path when the uncached path reaches `fopen("r")`.

These diagnostics work with the existing `RECOIL_FILE_TRACE=1` output. A cache hit may bypass the fopen fallback, so absence of a `CRT_FOPEN` line alone is not proof that the path was not reached; use the new EIP records to distinguish lookup/cache from disk-open behavior.

CI run #144 (`50735233184`) for `e67d921` completed successfully:
- rustfmt: passed
- format check: passed
- tests: **89 passed, 0 failed**
- release build: passed

### Current next step

The source work is ready for a local retail probe. The decisive next output is whether the run reaches `CAMPAIGN_INIT_SCRIPT_LOOKUP`, whether the path is `support\\initm1.gw`, whether the cache/file layer is entered, and what the first subsequent resource-open result is. Only after this can we tell whether the blocker is missing init data, ZBD group resolution, or later mission resource setup. No retail runtime validation has occurred yet.


## Follow-up: software renderer fallback and DirectDraw trace — 2026-12-21

Static analysis of the retail graphics-mode selector:

- Frame graphics-mode initialization is `0x00431730).
- It checks the selected 3D-driver record at global `0x00632f98` through `0x004a7480`.
- If no 3D driver record is available, it selects graphics-mode slot 0, menu label **Software - GameZ**, command `0x9c83`.
- Hardware options are 3D Card 1 (`0x9c72`), 3D Card 2 (`0x9c75`), and 3D Card 3 (`0x9c76`).

Current bootstrap DirectDraw provider advertises one Primary Display Driver, supports IUnknown/IDirectDraw/IDirectDraw2 only, does not expose IDirect3D/IDirect3D2, and returns `DDCAPS.dwCaps=0x17c), `dwCaps2=0` (no DDCAPS_3D). Thus the intended first playable path is the software GameZ renderer. Do not start implementing Direct3D hardware support as a prerequisite unless the local trace disproves the fallback path; hardware 3D remains a separate future milestone.

Source commits `e69c4ba`, `7e2d85c`, `ad93b59`, and `77f063f` add diagnostics:
- CPU: `GRAPHICS_MODE_INIT_ENTER/RETURN`, `GRAPHICS_MODE_COMMAND`.
- Dispatch, enabled by `RECOIL_DDRAW_TRACE=1`: `DDRAW_ENUMERATE`, `DDRAW_CREATE`, `DDRAW_QUERY_INTERFACE`, `DDRAW_QUERY_INTERFACE_RESULT`, and `DDRAW_GETCAPS`.

These logs should reveal if the game falls back to Software - GameZ or attempts to query an unsupported Direct3D IID. No rendering mode is forced.

### Updated local probe environment

Add this Fish variable to the prepared command sequence:

```fish
set -lx RECOIL_DDRAW_TRACE 1
```

Use it alongside `RECOIL_INJECT_COMMAND_SEQUENCE`, `RECOIL_FILE_TRACE`, `RECOIL_EIP_TRACE), and `RECOIL_API_TRACE`. The next local trace will show selected graphics mode and actual resource opens.


### CI for graphics-mode diagnostics

- Run #145 (`50735288495`), commit `e69c4ba`: 89 passed, 0 failed; format check and release build passed.
- Run #146 (`50735298210`), commit `7e2d85c`: 89 passed, 0 failed; format check and release build passed.
- Run #148 (`50735348962`), commit `ad93b59`: 89 passed, 0 failed; format check and release build passed.

Commit `77f063f` adds explicit QueryInterface result logs; no workflow run was returned for that commit at the time of this handoff, so check CI before treating that final log-only change as validated.


### Direct3D2 boundary confirmed from retail code

The IID at retail VA `0x004d3048` is `IID_IDirect3D2`. The retail hardware-driver path at `0x004a9627` calls QueryInterface on the DirectDraw interface at global `0x006333d8`, passing that IID and writing the result to `0x006333ec`. A second QI attempt appears at `0x004a9d59`. This is the hardware-driver initialization path associated with the selected driver record at `0x00632f98`.

The bootstrap DirectDraw provider intentionally returns E_NOINTERFACE for IDirect3D2. Since the graphics-mode selector at `0x00431730` checks for the selected driver record and falls back to Software - GameZ when absent, the first mission should be pursued through the software path. The local trace must confirm that `0x00632f98` stays zero and the frame selects slot 0. Do not implement D3D2 as a prerequisite unless that check fails or the user later wants the hardware renderer.

### Latest CI

Run #153 (`50735836357`), commit `3adbf8c3977b7aeaf8c0c88427ae444034261fee`, completed successfully:
- rustfmt and `cargo fmt --check`: passed.
- `cargo test --all-targets`: 90 passed, 0 failed.
- `cargo build --release`: passed.

This run includes the explicit DirectDraw QueryInterface result diagnostics and the regression asserting the primary DirectDraw caps do not advertise DDCAPS_3D.


## Continuation: startup call path versus multiplayer event object — 2026-12-21

### Repository synchronization

- Active branch: `runtime/v0-bootstrap`.
- Upstream HEAD at this handoff: `3adbf8c3977b7aeaf8c0c88427ae444034261fee` (`Guard software DirectDraw caps from claiming 3D`).
- The previously recorded local baseline `4ca2370c4da13e2d34b0ba78947f50acccb0d436` is an ancestor of upstream HEAD; GitHub compare reports 263 commits ahead and 0 behind. The local machine was unavailable, so this is a remote comparison, not a statement about the current local working tree.
- Current remote branch list includes `runtime/v0-bootstrap`, `main`, three Linux/D7VK experiments, and two mod-support/rendering research branches. Do not switch or merge them as part of this runtime task.
- CI run #153 for HEAD `3adbf8c` completed successfully. The change keeps the primary DirectDraw caps at `0x17c` and explicitly verifies that `DDCAPS_3D` is not advertised.

### Static address verification from the supplied retail Recoil.exe

The following is static disassembly evidence only. It does not establish that either address was reached in a retail runtime probe.

- `0x00430e77` is inside the handler beginning at `0x00430d80`. The instruction immediately before it compares `DWORD PTR [esp+0x10]` with `0xff`; `JBE 0x00430e9a` skips the block when the value is at most 255. Therefore the block at `0x00430e77` executes only when that value is greater than 255.
- If that branch is taken, the block stores `0x004f3ec8` directly to absolute address `0x004f3d6c`, then calls `0x0048c0a0`. The app/manager object base is `0x004f3ca8`, so `0x004f3d6c` is exactly manager `+0xc4`. Thus the assignment is statically proven, conditional on reaching the block; runtime execution remains unverified.
- Prior command-map analysis identifies `0x00430d80` as the MFC `WM_COMMAND` handler for command ID `0x9c53` (Game → Multi Player Start). Consequently, `0x00430e77` is not evidence of the default startup screen producer. Treat `0x004f3ec8` as an embedded/event object until its role is independently established; do not label it the default menu.
- Static xref scan of the supplied executable finds one direct caller of `0x00442a50`: `0x0042e231`, inside the startup routine beginning at `0x0042e220`. The callee performs a sequence of subsystem/resource initialization calls and returns to `0x0042e236`. This establishes the static caller, not that the runtime took that path.
- Current `runtime/src/cpu.rs` EIP trace watchlist includes `0x00430e77`, `0x00430e83`, `0x00442a50`, the manager/event dispatcher addresses, and the screen callback addresses. Its trace reads mapped-image state through `self.read_mem(mapped, ...)`, not the old heap-only memory accessor. The per-step `SCREEN_MANAGER_STATE` logger watches the global at `0x004f3d6c`, so it can capture the manager `+0xc4` transition after the store.
- Existing event diagnostics include `SCREEN_PUSH_CALLBACK_CALL/RETURN`, `SCREEN_ACCEPT_CALLBACK_CALL/RETURN`, `SCREEN_SELECTION_ACCEPTED`, `SCREEN_SELECTION_STORED`, and `SCREEN_EVENT_CONSUMED`. Use these to establish callback acceptance and actual stack installation; a queued event or non-null candidate alone is not proof of an active screen.

### Next probe when the local machine is available

1. Run the retail probe with `RECOIL_EIP_TRACE=1` and inspect whether `0x0042e220` and `0x00442a50` are reached; confirm the return to `0x0042e236`.
2. Inspect the trace count for `0x00430e77`. If reached, verify the branch predicate ([ESP+0x10] > 0xff) and correlate the post-store `SCREEN_MANAGER_STATE` record showing `manager_event` / manager `+0xc4` transition to `0x004f3ec8`. If not reached, do not infer that the object should have been installed at startup.
3. Identify the actual startup producer for the first screen by tracing writes to manager `+0xc8` / `+0xd8), event enqueue calls, and the type-3 event callback. Confirm callback return is nonzero before expecting the screen-stack write.
4. Keep the prepared command sequence and screen-gating logic separate from startup initialization. Do not inject `0x9c53` as a substitute for a default-menu transition; it is the multiplayer-start command.
5. Do not claim a main menu or playable mission without a real retail framebuffer/runtime result. No new retail runtime probe was possible in this session.

### Latest DirectDraw/GDI surface integration — 2026-12-21

After the startup/event investigation note above, the branch added a software GDI bridge for DirectDraw surfaces:

- `ef779727786702bd9fa2e6e03461f16b5f5ae7ed` adds BGRA staging conversion between DirectDraw surface backing pixels and GDI bitmap/DC objects. It handles 8-bit palette-indexed, 16-bit RGB565, 24-bit BGR, and 32-bit BGRA surfaces, with checked size/pitch arithmetic and guest-memory allocation.
- `5383848e1b1725e682b0c13f7d5fd638c7f143cc` implements DirectDraw surface vtable `GetDC` (slot 17) and `ReleaseDC` (slot 26). GetDC rejects null output pointers, invalid/lost/locked surfaces; ReleaseDC validates the surface and matching HDC, flushes the staging bitmap back on the final release, and releases the guest allocation.
- CI run #155 for `ef779727` completed successfully. CI run #156 for `5383848e` was in progress when this note was written; check its result before treating GetDC/ReleaseDC as validated.
- The current branch HEAD at this note is `5383848e1b1725e682b0c13f7d5fd638c7f143cc`. The immediately preceding handoff update is commit `47fe2a8584355ec0ad3742d26d57f2aee783fb69`.

This improves the path needed for retail GDI drawing onto a DirectDraw surface. It does not implement glyph rasterization in DrawTextA, prove that the retail menu has been reached, or replace the outstanding local runtime probe. Keep the main-menu claim gated on actual framebuffer evidence.

### GetDC/ReleaseDC regression coverage and latest CI — 2026-12-21

- Commit `eed5c94ea3` adds a focused guest-I/O fixture and an RGB565 DirectDraw surface round-trip test for GetDC/staging/ReleaseDC, including DC count and object cleanup assertions.
- Commit `f663696bcc` fixes the test to assert the allocation map owned by the test I/O fixture (`io.allocations`), not the unrelated runtime allocation map.
- CI run #156 for `5383848e` completed successfully. Run #157 for `eed5c94e` failed because the new test asserted against the wrong allocation map; commit `f663696b` corrected the assertion to use the fixture's `io.allocations`. CI run #158 for `f663696b` then completed successfully.
- Branch HEAD at this update: `f663696bcc` (the subsequent handoff-only commit is `cbaa44658a`). The latest implementation has an automated RGB565 GetDC/ReleaseDC round-trip regression, but runtime visual validation on the retail executable remains outstanding.



## DirectDraw GetDC implementation completed — 2026-12-21

The software GameZ renderer can use GDI against DirectDraw surfaces. Surface vtable slot 17 (`GetDC`) was missing despite slot 26 (`ReleaseDC`) being present. It is now implemented:

- GetDC creates/reuses a per-surface HDC and 32-bit BGRA staging bitmap in guest memory.
- GDI providers write to the staging bitmap.
- ReleaseDC converts the staging pixels back into the surface format: indexed 8-bit palette, RGB565 16-bit, 24-bit BGR, or 32-bit BGRA.
- Multiple acquisitions reuse the same HDC; the final release flushes and frees GDI objects and guest memory.
- Locked/lost surfaces are rejected.

Regression test: RGB565 red → BGRA red staging → GDI-style blue write → RGB565 blue after ReleaseDC, with allocation cleanup verified.

Source commits: `5383848e1b1725e682b0c13f7d5fd638c7f143cc` (implementation), `f663696bccb44408e62d4d3715b2bba68220abf0` (test).

CI run #158 (`50736478477`) passed: 91 tests, 0 failures; `cargo fmt --check` and release build passed.

### Additional static xrefs for the 0x004f3ec8 candidate

A second xref pass over the supplied retail executable found two additional type-3 screen-event enqueue sites:

- In callback `0x00433250`, when its `[edx+0x0c]` flags include bit `0x2`, it calls `0x00443160` with manager `0x004f3ca8`, candidate object `0x004f3ec8`, and argument 0.
- In callback `0x00433410`, after its state/flag checks, the `0x2` path likewise calls `0x00443160` with manager `0x004f3ca8`, candidate `0x004f3ec8`, and argument 0.
- Registration tables around `0x00431ca0` and `0x004321e0` register these callback functions under IDs `0x0d` and `0x0c`, respectively. This links the object to callback-driven state transitions, but does not yet establish the screen's user-visible identity or prove that either callback runs during startup.
- The EIP watchlist already includes the enqueue call sites `0x004332fa` and `0x004334d5`. Correlate those records with the type-3 dispatcher, its vtable `+0x0c` acceptance callback, and the resulting screen-stack write. Keep the distinction between "candidate enqueued" and "screen accepted/installed".

### Follow-up: DirectDraw surface status semantics — 2026-12-21

- Commit `b38927f1be` implements DirectDraw surface `IsLost` / `GetBltStatus`-style readiness handling (vtable slots 13 and 18): invalid object returns `DDERR_INVALIDOBJECT`, lost returns `DDERR_SURFACELOST`, and locked or DC-acquired surfaces return `DDERR_SURFACEBUSY`.
- A focused regression covers ready, locked, lost, and invalid-object states.
- CI run #160 for `b38927f1` completed successfully. The GetDC test correction run #158 also completed successfully; run #157 is the earlier failed test revision and is superseded by #158.
- This completes the current narrow DirectDraw surface GDI/status slice at the unit-test/CI level. Retail visual behavior is still unverified without the local probe.



### DirectDraw status methods and static call-site confirmation

Retail code has indirect surface-vtable calls at offsets `+0x44` (GetDC) and `+0x34` / `+0x48` (GetBltStatus / GetFlipStatus). The GetDC implementation is therefore not speculative: retail code calls it from several places, including `0x004a119d`, `0x004a1e3b`, `0x004a2ded`, `0x004a2ef7`, `0x004a86ca`, `0x004a9e91`, and `0x004bc642`.

The status methods at slots 13 and 18 now return DD_OK for ready surfaces, SURFACELOST for lost surfaces, SURFACEBUSY for locked/DC-acquired surfaces, and INVALIDOBJECT for unknown handles. Test added for these states.

CI run #160 (`50736606985`), commit `b38927f`: 92 passed, 0 failed; format check and release build passed.


### Clipper/overlay surface compatibility boundary

Static disassembly at `0x004a8a9a` shows the retail hardware path creates a DirectDraw clipper, sets its HWND, then attaches it to a surface. This follows the Direct3D2 hardware-interface setup. Current software fallback does not expose IDirect3D2, so this CreateClipper path should not be reached.

For generic surface compatibility, the current provider now stores GetClipper/SetClipper handles and GetOverlayPosition/SetOverlayPosition coordinates. UpdateOverlay/UpdateOverlayDisplay/UpdateOverlayZOrder return successful no-ops. This is not full clipper COM support or overlay composition. If the software path reaches CreateClipper or relies on actual overlay display, implement that separately based on trace evidence.

Latest branch head: `16db234bf6353a77acb4e438014c8b7ee3ba842a`.
CI run #164 (`50736944695`): 92 passed, 0 failed; formatting and release build passed.


## GDI text measurement and rasterization follow-up — 2026-12-21

### Implemented

- Commit `e8f0e9b730` adds a deterministic 5x7 ASCII glyph rasterizer for `DrawTextA`, writing BGRA pixels into a selected 32-bit GDI bitmap. It respects the selected font height/weight, text and background colours, transparent/opaque background mode, horizontal alignment, clipping, single-line vertical alignment, and multiline text.
- Commit `3bf838bb27` fixes the `DT_CALCRECT` implementation to update the caller's actual RECT rather than writing to address zero. The handler now passes the RECT pointer into the helper.
- Commits `e203db8770`, `631916403b`, and `5cbf5afcbc` refine glyph width and the regression fixtures.
- Commit `feeec988ac` corrects the RECT byte-order assertion. CI run #171 (`50739381322`) passed.
- Commit `758d1f0164` centralizes glyph advance measurement in `gdi_measure_text` and makes `GetTextExtentPoint32A` use the same width rules as the rasterizer, including narrow I/i/l glyphs and saturating width accumulation.
- Commit `37cf012b89` corrects the narrow-glyph regression expectation. CI run #173 (`50739642062`) passed; run #172 is the superseded failing test revision.

### Retail executable import evidence

Static PE import inspection of the supplied `Recoil.exe` confirms the GDI surface the retail binary actually imports:

- `CreateSolidBrush`, `SelectObject`, `DeleteObject`, `GetTextExtentPoint32A`, `SetTextColor`, `SetBkMode`, `SetBkColor`, `GetTextMetricsA`, `CreateFontA`, `DeleteDC`, `GetObjectA`, `CreateFontIndirectA`, `GetStockObject`, `GetDeviceCaps`, `GetSystemPaletteEntries`, `CreateCompatibleDC`, `StretchBlt`, and `BitBlt`.
- USER32 imports `DrawTextA`, `GetDC`, and `ReleaseDC` among the window APIs.
- Disassembly around `0x004bb1c0` shows a compatible memory DC being created, a bitmap being selected into it, and subsequent `DrawTextA` / `GetTextExtentPoint32A` calls. This statically confirms the game uses the compatible-DC/bitmap text path. It does not prove the bootstrap currently produces the correct retail pixels.
- Several `DrawTextA` call sites pass `DT_CALCRECT` (0x400); keep measurement and actual rasterization semantics distinct. The custom 5x7 glyph renderer is a bootstrap approximation, not a substitute for the original Windows font rasterizer.

### Remaining GDI compatibility gaps

- `CreateSolidBrush` initially routed through the generic opaque-object provider; this was superseded by the brush-state implementation documented below. Solid brush COLORREF retention is now implemented.
- `SelectObject` initially lacked brush selection; per-HDC selected-brush tracking is now implemented as documented below.
- `DeleteObject` / `DeleteDC` initially returned success without cleanup; selected-object protection and owned bitmap cleanup are now implemented as documented below.
- `GetTextMetricsA` initially emitted a fixed 400 weight; selected-font weight and italic reporting are now implemented as documented below.
- Window DCs have no software backing bitmap; `DrawTextA` on a window DC preserves layout return semantics but does not present pixels. The known retail text path creates a compatible memory DC, so prioritize that route first.
- The bitmap renderer supports a small ASCII glyph table and maps lowercase letters to uppercase. It is deterministic and testable, but typography fidelity is not established.

### Validation boundary

CI run #173 (`50739642062`) passed after the text-extent consistency fix. The current source has automated unit coverage for glyph rasterization, CALCRECT bounds, and consistent character advances. No local retail execution or framebuffer validation was performed because the PC was unavailable. Do not claim a rendered menu or visual parity until the retail executable is run locally and its framebuffer is inspected.

### Next remote-only tasks

1. Implement real GDI object lifetime semantics for `DeleteObject` and `DeleteDC`, including selected-object protection and cleanup of compatible bitmap allocations.
2. Add brush objects carrying COLORREF; support `CreateSolidBrush`, `GetStockObject`, and brush selection without pretending to implement unimported drawing APIs.
3. Make `GetTextMetricsA` reflect the selected font's metrics and attributes; keep `GetTextExtentPoint32A` and `DrawTextA(DT_CALCRECT)` width/height calculations consistent.
4. Inspect the retail call path around `0x004bac60`–`0x004bb3c3` to establish which calls measure text, which rasterize, and how the compatible bitmap is eventually copied to the destination.
5. Keep all retail pixel/presentation claims gated on the local runtime probe.


### GDI lifecycle, brushes, and stock-font follow-up — 2026-12-21

#### Implemented and validated

- Commit `02376c76bf` implements real `DeleteObject` / `DeleteDC` behavior:
  - DeleteObject rejects null handles, stock objects, DC handles, and objects still selected into a DC.
  - Deleting an owned bitmap frees its guest pixel allocation before removing the object.
  - DeleteDC removes compatible memory DCs but refuses window DCs; selected brush bookkeeping is removed with the DC.
  - CI run #174 (`50739830872`) passed.
- Commit `9e1dce32d9` adds solid brush objects carrying COLORREF, stock brush colours, and per-HDC selected-brush tracking. A selected brush cannot be deleted. CI run #175 was a compile failure caused by an omitted CrtState default field and a non-exhaustive object match; it was corrected in `8b10827474`.
- Commit `8b10827474` completed brush-state initialization and exhaustive deletion matching. CI run #178 (`50740064219`) passed: 99 tests, 0 failures; formatting and release build passed.
- Commit `fa4aed4f1a` makes GetTextMetricsA report the selected font's weight and italic attribute, rejects invalid HDCs, and removes selected-brush bookkeeping when ReleaseDC runs. Its first CI run exposed the same missing-field / exhaustive-match issues from the earlier brush commit; the subsequent correction is included in #178.
- Commit `8cd1814984` preserves LOGFONT italic state through CreateFontA/CreateFontIndirectA and GetObjectA serialization.
- Commit `c5ea98237a` models stock font objects, including OEM_FIXED_FONT (index 10), ANSI_FIXED_FONT, SYSTEM_FIXED_FONT, and common system/GUI font handles. CI run #179 (`50740125890`) passed: 99 tests, 0 failures; formatting and release build passed.

#### Additional retail GDI call-path evidence

Static disassembly of the supplied retail executable establishes these details:

- At `0x004ba77c`, retail pushes stock object index 10, then calls GetStockObject at `0x004ba7a4`. This is OEM_FIXED_FONT.
- The returned object is passed to GetObjectA at `0x004ba8b2`; the resulting LOGFONT buffer is passed to CreateFontIndirectA at `0x004ba8c1`. The bootstrap now models this exact stock-font round trip instead of returning an untyped empty object.
- At `0x004bb1cf`, retail creates a compatible memory DC; at `0x004bb1e9`, it selects the bitmap. GetTextExtentPoint32A is called at `0x004bb316`.
- The text layout/drawing routine contains DrawTextA calls around `0x004bacd9`, `0x004baf0b`, `0x004baf7a`, and `0x004bb227`. The `0x400` flags at some call sites are DT_CALCRECT; do not conflate those measurement calls with the calls that actually rasterize.
- These are static call-path findings from the supplied PE, not proof of runtime execution or visual output.

#### Remaining limits

- Brush creation, stock brush lookup, selection, and lifetime are modeled; brush-based fill/raster operations are not added because the retail import table does not show FillRect or PatBlt.
- Stock fonts are coarse bootstrap descriptions, not actual Windows font resources. The custom 5x7 glyph renderer still uppercases lowercase ASCII and is not typography-compatible with GDI.
- Window DCs still have no software backing surface. The evidenced retail text route uses compatible memory DCs and selected bitmaps.
- No retail process or framebuffer was available during this work. Do not claim a visible menu or pixel parity.

#### Current remote state

- Active branch: `runtime/v0-bootstrap`.
- Latest code commit: `c5ea98237ad1f12c0a334e057698c53ae575700e`.
- Latest validated CI: run #179 (`50740125890`), 99 passed, 0 failed, format check and release build passed.
- Handoff document update follows this code commit. Local working-tree synchronization remains unverified; do not assume the PC's branch is clean or at this commit.


## Static startup-call-path clarification — 2026-12-21

Further disassembly of the supplied retail `Recoil.exe` clarifies the role of the previously requested `0x00442a50` call:

- The function beginning at `0x0042e220` loads its caller-supplied object into EBX, pushes it, and calls `0x00442a50` at `0x0042e231`. The return address is `0x0042e236`.
- `0x00442a50` is a subsystem initialization aggregator, not a screen-stack or event-dispatch routine. It invokes several initializers and logs their individual results against strings including `gModInit: %s`, `gClsInit: %s`, `zEffInit: %s`, `zRndrInit: %s`, `zSndInit: %s`, `zUtlInit: %s`, `zWepInit: %s`, `zImgInit: %s`, and `zInInit: %s`.
- Each result selects either the `PASSED` or `FAILED` string for its log entry. The routine continues through the remaining initializers and ends by setting EAX to 1 before returning with `ret 4`. Thus, its own return value does not propagate the individual initializer failures.
- After returning at `0x0042e236`, the caller invokes `0x00437aa0` and logs its result with the `turret: %s` format. It then calls `0x004a1420` with the object in ECX and the string `sounds.zrd` in EDX, followed by `0x004a12b0`, `0x004080a0`, and the startup predicate at `0x0042e330`.
- If `0x0042e330` returns zero, the caller prepares message resources (IDs `0x901` and `0x1f`) and calls MessageBoxExA, then returns zero. If nonzero, it continues through a different startup path beginning at `0x0042e2d1`.

This statically identifies the purpose and immediate continuation of the `0x00442a50` call. It does **not** establish that the caller ran in the current retail launch, nor does it identify the producer of the first screen. The outstanding runtime probe must still check EIP at `0x0042e231` / `0x0042e236`, the `0x00430e77` conditional store, and the manager/event callback path. Do not conflate subsystem initialization success with a screen being constructed or accepted.


## Global manager construction and type-3 event queue linkage — 2026-12-21

Additional static analysis connects the `0x004f3ca8` singleton, the `+0xc4` candidate field, and the type-3 event queue:

### Global object construction

- CRT initializer `0x0042de20` calls `0x0042de30`; that thunk loads ECX with `0x004f3ca8` and jumps to constructor `0x0042dfa0`.
- Constructor `0x0042dfa0` calls `0x00442c70` on that exact global object.
- `0x00442c70` initializes the base state, including `+0xc4 = 0`, `+0xc8 = 0xffffffff`, `+0xd0 = 0`, and `+0xd4 = 0`. The derived constructor subsequently installs its final vtable at `0x004d09e0`.
- Therefore the manager's `+0xc4` field is initially zeroed during global construction; the later assignment of `0x004f3ec8` is a runtime state change, not its initial value.

### Update and queue path

- At `0x00430e6d`, the handler compares its local DWORD at `[ESP+0x10]` with `0xff`; `jbe 0x00430e9a` skips the candidate store for values 0–255. The store at `0x00430e83` therefore requires a value greater than 255, after the preceding `0x0048a520` call has returned nonzero. The handler identity is established by the MFC message-map entry documented above: command ID `0x9c53` (Game → Multi Player Start). The semantic meaning of the local value at `[ESP+0x10]` is still unresolved; it is not the WM_COMMAND ID itself.
- The update routine `0x0042e490` is called with ECX = `0x004f3ca8` from at least `0x00430740` and `0x00431012`.
- More importantly, the same handler path containing the conditional store at `0x00430e77` later calls `0x0042e4d0` at `0x00430ede`, passing ECX = `0x004f3ca8`. The wrapper at `0x0042e4d0` immediately calls `0x0042e490` at `0x0042e4d3`, before it updates its other fields or returns.
- `0x0042e490` calls `0x00442c10` with that same object in ECX. Thus, if execution takes the `0x00430e77` branch and continues to `0x00430ede`, the type-3 enqueue attempt is made synchronously in that handler path, not merely on some later unrelated frame.
- `0x00442c10` reads the object's `+0x20) member, then the nested object's `+0x20) member, and passes that nested value to the object's virtual method at vtable offset `+0xac`. The final vtable entry at `0x004d09e0 + 0xac` is a thunk to MFC42 ordinal 2648; its semantic identity is not resolved yet.
- If that virtual call returns nonzero, `0x00442c10` reads `manager+0xc4`, sets `+0xd0 = 1` and `+0xd4 = 0`, then calls `0x00443160` with arguments `(manager+0xc4, 0)`.
- `0x00443160` allocates a 0x10-byte event record, writes event type 3 at offset `+4`, and writes the two supplied arguments at `+8` and `+0xc`. It then links the record into the event queue and updates the queue bookkeeping.
- Sibling insertion helpers at `0x00443310` and `0x004434b0` create event records with types 2 and 1 respectively. This confirms `0x00443160` is the type-3 variant of a shared event-queue insertion family, not an arbitrary allocation helper.
- Consequently, when the earlier conditional store at `0x00430e77` has populated `manager+0xc4 = 0x004f3ec8`, and the later `0x00442c10` virtual-method predicate succeeds, the queue record carries `0x004f3ec8` as its first payload argument.

### What this proves — and what it does not

- Statically proven: the global object's constructor initializes `+0xc4`; the handler path can assign `0x004f3ec8`; that same branch later calls `0x0042e4d0` which immediately enters the `0x0042e490 -> 0x00442c10` update path; and that function can enqueue `+0xc4` as a type-3 event payload.
- Still unproven: whether the handler reaches its value-greater-than-255 branch during the launch being investigated; whether the virtual predicate at vtable `+0xac` returns nonzero; whether the event is subsequently accepted/consumed; and whether it installs a user-visible screen.
- The MFC42 ordinal 2648 behind the final vtable entry remains unresolved. Do not infer its behavior from the call signature alone.
- This is stronger static linkage than merely finding a write to `+0xc4`, but it is not a substitute for the pending EIP/event trace. The local probe must correlate the conditional store, the `0x0042e490` update, the type-3 enqueue, the acceptance callback, and the screen-stack write.


### Additional producers of the same event payload

Static xrefs show that `0x004f3ec8` is not only assigned to `manager+0xc4` by the `0x00430d80` command handler:

- At `0x004332ee`, another state-processing routine pushes zero and `0x004f3ec8`, loads ECX with `0x004f3ca8`, and calls `0x00443160` directly.
- At `0x004334ce`, a second state-processing path pushes zero and the same `0x004f3ec8`, then calls `0x00443160` with ECX still set to `0x004f3ca8`.
- Both calls therefore enqueue the same type-3 event record with payload `0x004f3ec8) and second argument zero, without going through the `+0xc4` staging field.
- The first producer derives several state flags from a 16-bit value at `[EDX+0x0c]`; when bit 1 is set it writes `1` to global `0x004f3f38) and enqueues the shared payload. The second path checks that flag and bit 1 before setting it and enqueuing the same payload.
- This strengthens the classification of `0x004f3ec8` as a shared type-3 event payload used by multiple state transitions. It does not identify the object's high-level class or prove that its consumer installs a particular screen.


## Retail screen-manager consumer and transition callback trace — 2026-12-21

### Exact consumer control flow confirmed from the uploaded retail PE

A fresh disassembly of `Recoil.exe` at `0x00442d00` confirms the manager's event consumer. The queue is not merely drained: it dispatches three distinct screen-stack operations.

- The consumer obtains the current screen through `0x00443140`, then processes the queued record from the manager's ring buffer.
- Event type is the DWORD at `event_record+4`; payload object is at `+8); transition argument is at `+0xc`.
- **Type 1 (pop):** current screen vtable `+0x18) is called; the current stack slot is cleared; manager `+0xc8) is decremented and clamped at zero; the newly exposed screen's vtable `+0x20) receives the event argument.
- **Type 2 (push):** the current screen's vtable `+0x1c) receives the transition argument; the candidate's vtable `+0x0c) is called; only a nonzero result increments `+0xc8) and stores the candidate at `manager+0xd8+index*4`.
- **Type 3 (replace/select):** if a current screen exists, its vtable `+0x18) is called first. The candidate's vtable `+0x0c) then decides acceptance. A nonzero result stores the candidate into the existing current stack slot without incrementing the index. A zero result leaves the stack unchanged and calls the current screen's own vtable `+0x0c) callback.
- Each event is consumed by advancing queue head `+0x124) and decrementing pending count `+0x144). Therefore, pending count returning to zero does not imply that a screen was installed.

### New diagnostic coverage

Commit `d4c4d60d17334dd0b4d695b8147ef540ea60997c` adds diagnostics to `runtime/src/cpu.rs` for the transition callbacks that were previously only implicit in the disassembly:

- `SCREEN_REPLACE_CURRENT_DEACTIVATE_CALL/RETURN`: current screen vtable `+0x18) around type-3 replacement.
- `SCREEN_REPLACE_REJECT_RESUME_CALL/RETURN`: current screen vtable `+0x0c) when the type-3 candidate rejects.
- `SCREEN_PUSH_CURRENT_PREPARE_CALL/RETURN`: current screen vtable `+0x1c) before a type-2 push.
- `SCREEN_POP_CURRENT_DEACTIVATE_CALL/RETURN`: current screen vtable `+0x18) during a type-1 pop.
- Existing logs still capture candidate `+0x0c) acceptance, successful stack storage, resumed-screen `+0x20), and event consumption.
- The EIP watchlist includes the new callback boundaries. These are observation-only logs; they do not modify guest state.

### Default intro-to-fallback route: tighter static description

- The manager's initial embedded screen candidate is `0x004f3e48) (manager `+0x1a0)). Its acceptance callback `0x0042ea20) loads the FMV resource `fmv.zrd` entry `INTRO`; it also prepares the `ATTRACT` entry when the route flag is clear.
- Its update callback `0x0042eac0) checks route flag `0x004f3df4). A nonzero flag queues campaign candidate `0x004f3e80). A zero flag checks the animation/timer helper `0x004630e0); when that helper returns zero, it queues fallback candidate `0x004f3e70).
- Candidate `0x004f3e70)'s type-3 acceptance callback is `0x0042eb20). Its normal path performs shared setup, initializes its local state field at `+4) to zero, and returns 1. Its exact user-visible label is not proven by these instructions alone; call it the fallback candidate, not definitively the main menu.
- Candidate `0x004f3e80) is the campaign screen; its update callback `0x0042ec80) queues game screen `0x004f3eb0) after its own animation gate.
- This makes the static intended path more explicit: initial intro/attract object -> fallback candidate when route flag is zero and animation completes, or campaign candidate when route flag is nonzero -> game screen after the campaign transition gate. Runtime execution is still unverified.

### Local probe questions, in priority order

1. Does the retail run naturally initialize and enqueue `0x004f3e48) through the default-screen initialization path?
2. Does the type-3 consumer reach candidate `0x004f3e48)'s acceptance callback `0x0042ea20), and does it store the object into the manager stack?
3. Does the intro object's update callback `0x0042eac0) execute? What does `0x004630e0) return over time?
4. Does the resulting type-3 event for `0x004f3e70) reach `0x0042eb20), return nonzero, and get stored at the current stack index?
5. If the queue drains without a valid stack index, use the new replace-deactivate / candidate-accept / reject-resume logs to identify the exact branch.

Do not inject a menu command as a substitute for the default intro route. The optional `RECOIL_INJECT_COMMAND=0x68` harness remains useful only as a separate controlled test of the explicit Game -> Start command path.


### Intro animation gate decoded further — static refinement

The fallback route's helper `0x004630e0` is not a generic Boolean or DirectPlay check:

- `0x004630e0` calls the imported timer function at IAT slot `0x004cc6d8` (the retail helper previously identified as `timeGetTime`), converts milliseconds to seconds using the float constant `0.001` at `0x004d2580`, and calls `0x00463000` with the resulting time.
- `0x00463000` checks its animation/controller pointer at object offset `+0x1c). If it is null, it returns zero immediately.
- With an active controller, it advances the controller using elapsed time. Depending on controller callbacks/state it may finish and clear the pointer; otherwise it returns one while the animation remains active.
- The intro screen's acceptance callback `0x0042ea20` loads `fmv.zrd:INTRO` and, when the route flag is clear, loads `fmv.zrd:ATTRACT` into its child animation state and initializes that animation controller.
- The intro screen's update callback `0x0042eac0` calls `0x004630e0` on that child state. It queues fallback candidate `0x004f3e70` only when the helper returns zero (no active controller or the controller has completed).

This explains the default-route gate as an FMV/animation lifecycle condition. It is distinct from the startup subsystem aggregator, the DirectPlay poll, and the explicit Game -> Start menu command. The existing `INITIAL_SCREEN_ANIMATION_GATE` log at `0x0042eae5` records the helper's actual return value before the branch. Runtime values are still needed to determine whether the resource/controller initializes and how long it remains active.


### Validation update

- Screen-transition lifecycle instrumentation commit: `d4c4d60d17334dd0b4d695b8147ef540ea60997c`.
- CI run #180 (`50741916812`) completed successfully: formatting passed, release build passed, and 99 tests passed with 0 failures.
- Follow-up documentation commits: `265fd1da`, `bdced883`, `e090ef40`, and `906c7f18`.
- No local retail run was performed. The runtime facts remain static PE analysis plus CI-validated diagnostic code; callback execution and visible screen output still require the local probe.


## Single-instance guard and intro-animation lifecycle diagnostics — 2026-12-21

### Single-instance guard decoded

The default-screen initializer `0x0042e520) begins by calling `0x0042e990). This is not a graphics/configuration check:

- `0x0042e990) calls `FindWindowA("RecoilClass", NULL)`, using the class-name pointer in the static data structure at `0x004dcac0).
- If a matching window exists, it calls `GetLastActivePopup`, checks `IsIconic`, restores the window with `ShowWindow(SW_RESTORE)` if minimized, calls `SetForegroundWindow`, and returns zero.
- If no matching window exists, it returns one.
- `0x0042e520) returns immediately when the guard returns zero. It proceeds with default-screen initialization only when no existing `RecoilClass` window was found.
- The CPU diagnostic formerly called `DEFAULT_SCREEN_CONFIG_CHECK` was renamed `DEFAULT_SCREEN_INSTANCE_GUARD` at `0x0042e535`.

The runtime's `FindWindowA` implementation searches registered top-level guest windows by class/title (case-insensitive), ignores `WS_CHILD), and includes owned top-level windows. Focused tests already cover class matching, title matching, child exclusion, owned windows, and registered class atoms. Commit `d09b9fecc4` also makes `FINDWINDOWA` log decoded class/title strings in addition to pointers and the returned HWND. The next local trace should confirm that this call reports class `RecoilClass` and result zero before the initializer proceeds.

### Intro animation controller lifecycle diagnostics

Commit `6eefdcf2907a97d8c1204d94fa608b50e38bb25e` adds more precise trace boundaries around the initial intro/attract animation:

- `INITIAL_SCREEN_ATTRACT_RESOURCE_LOOKUP` at `0x0042eaa5`: captures the `ATTRACT` resource lookup result and child-state pointer.
- `INITIAL_SCREEN_ANIMATION_INIT_CALL` at `0x0042eaac): captures the child state, resource object, and controller pointer before timer/controller initialization.
- `INITIAL_SCREEN_ANIMATION_INIT_RETURN` at `0x0042eab1): captures the controller pointer after initialization.
- `INITIAL_SCREEN_NEXT_STATE` at `0x0042eac0) now records the animation-controller pointer before the update call.
- `INITIAL_SCREEN_ANIMATION_GATE` at `0x0042eae5) records the helper return plus controller pointer before and after the update. A nonzero-before / zero-after transition identifies controller completion; zero-before identifies no controller at the start of the update.

CI run #183 (`50742279417`) passed: formatting, release build, and 99 tests (0 failures). CI run #184 (`50742341645`) passed after the instance-guard diagnostic rename, with the same 99-test result. The FindWindowA string-log change is commit `d09b9fecc4fda330f75e8e60a9f8be5d07a2f0ca`; CI run #186 (`50742445242`) passed: formatting, release build, and 99 tests (0 failures).


### Current remote checkpoint — 2026-12-21

- Active branch: `runtime/v0-bootstrap`; `main` remains untouched.
- Latest code commit: `3414a106726d9b6e36ca6ce6b1d790e60819f8b0` (tests fail-closed OLE32 activation with retail Chat CLSID F5 and IID F4).
- Latest code CI: run #223 (`50756475139`) passed formatting, tests, and release build.
- Latest handoff update: `67a7488af638d81653b60775a11a006d1904e517`; current branch tip after analysis-document updates is `81945f606fe9a8ae2e7d1a1e6c4391266cc04cbc`.
- Local checkout state has not been queried; no local retail execution or visible-menu result is claimed.
- The static default-route path remains mapped as intro object `0x004f3e48` -> FMV/animation gate -> fallback object `0x004f3e70` when route flag is zero, or campaign object `0x004f3e80` when nonzero. The manager's type-1/type-2/type-3 consumer and transition callbacks are mapped statically.
- Corrected WOLAPI identity: the F5/F4/F6 activation is Chat Class / IChat / IChatEvent, not Download. The WOL Chat dialog and its MFC control message map are mapped; its top-level command remains unresolved. Command ID `0x9c53` is separately mapped to the Game -> Multi Player Start DirectPlay handler `0x00430d80`. Download, DirectPlay, and A3D are separate CoCreateInstance clients.
- Next work: decode the typelib signatures/remaining IChat vtable slots, reconcile the IChatEvent vtable's 29 observed callbacks against 30 typelib names, then validate the fail-closed OLE32 path with a local boot-probe. The PC is available, but no local test has been started. Preserve the separate `reco-recomp_` checkout and all retail/Wine assets.

### Default-screen class registration gate decoded

The retail method `0x0042e520` has two separate early gates:

1. `0x0042e990` single-instance guard: `FindWindowA("RecoilClass", NULL)`. Existing window -> restore/foreground and return zero; no existing window -> return one.
2. It constructs a 40-byte `WNDCLASSA` and calls MFC42 ordinal 1232 through thunk `0x004c5d44`. The public ordinal map resolves 1232 to `AfxRegisterClass(WNDCLASSA*)`; ordinal 1233 is the distinct `AfxRegisterWndClass`. The WNDCLASS uses style `0x0b`, `DefWindowProcA`, the module instance, icon ID `0x97`, cursor ID `0x7f00`, a black brush from `CreateSolidBrush(0)`, null menu name, and class name `RecoilClass`.
3. The BOOL result is tested at `0x0042e5cb`. Zero exits at `0x0042e5cf`; nonzero continues at `0x0042e5da`, sets `0x004f3ed0`, and eventually stores the embedded intro candidate at manager `+0xc4`.

Commit `f736c14cc8d29bf55bb019b40065c4e9d62c5db6` first added the result trace under the provisional name `DEFAULT_SCREEN_RESOURCE_GATE`. Commit `bae629ba783e6eef5203830a5bd791f18719dd83` corrects this to `DEFAULT_SCREEN_CLASS_REGISTER` and logs the WNDCLASS fields, including style, WndProc, module instance, icon, cursor, background brush, and class-name pointer. The class registration helper is now semantically resolved; the local trace must still establish whether registration succeeds in the retail bootstrap run.


### Validation update: class-registration trace

- Commit `bae629ba783e6eef5203830a5bd791f18719dd83` renamed the provisional resource-gate diagnostic to `DEFAULT_SCREEN_CLASS_REGISTER` and records the actual WNDCLASS fields.
- CI run #189 (`50742822447`) passed: formatting, release build, and 99 tests (0 failures).
- MFC42 ordinal mapping: 1232 = `AfxRegisterClass(WNDCLASSA*)`; 1233 = `AfxRegisterWndClass`. Source mapping: `vivisect/PE/ordlookup/mfc42.py`.
- Latest code change is CI-validated. The subsequent handoff/doc commits are documentation-only.


## WOLAPI Chat COM path — separate from default-screen startup

The previous handoff incorrectly identified Recoil's CoCreateInstance target as Download Class. Inspection of the supplied retail PE and bundled `Westwood/wolapi.dll` corrects this: Recoil activates **Chat Class / IChat**, not Download Class / IDownload. Do not implement the F5/F4 call as Download COM.

### Exact retail COM identity

At `0x0043d180`, Recoil calls `CoCreateInstance` with:

- CLSID pointer `0x004d18d8`: `{4DD3BAF5-7579-11D1-B1C6-006097176556}` (Chat Class).
- Requested IID pointer `0x004d1838`: `{4DD3BAF4-7579-11D1-B1C6-006097176556}` (IChat).
- Event IID pointer `0x004d1848`: `{4DD3BAF6-7579-11D1-B1C6-006097176556}` (IChatEvent).
- Context `1`; output pointer `0x00538574`.

The DLL registration script maps F5 to `Chat.Chat` / `Chat.Chat.1`, display name **Chat Class**, with `InprocServer32=%MODULE%`. The same DLL separately registers Download Class as CLSID `{BF6EA206-9E55-11D1-9DC6-006097C54321}` and DownloadEvent Class as CLSID `{6869E99E-9FB4-11D1-9DC8-006097C54321}`. Those are distinct components and are not the object Recoil requests here.

### IChat interface and method mapping

The DLL class descriptor row for F5 selects creator `0x1000d9a7`, which calls constructor `0x1000db6b`. That constructor installs primary vtable `0x1001ba34`, secondary vtable `0x1001ba14`, and the IChat interface subobject vtable `0x1001b960` at object offset `+0x10`. QueryInterface thunk `0x1000e169` uses interface map `0x1001bc48`: IID F4 maps to offset `+0x10`; IID_IConnectionPointContainer maps to offset `+0`. Recoil receives the IChat subobject at `base+0x10`.

Map the IChat methods from their inner implementations and wire-command strings, not from type-library string-pool order:

- Slot `+0x10` / wrapper `0x10002749` is `RequestServerList`. It accepts five explicit arguments, allocates the `0x65c0`-byte inner object through constructor `0x10006358`, stores it at interface `this+0x0c`, then calls inner slot `+0x20` / target `0x10006a99` with four arguments. That target formats `verchk`, `lobcount`, and `whereto` protocol messages.
- Slot `+0x14` / wrapper `0x10002837` is `RequestConnection`. It accepts three explicit arguments, initializes/replaces the inner object, and calls inner slot `+0x24` / target `0x100069a9`. That target formats `CVERS`, `PASS`, `NICK`, `USER`, `verchk`, and `SETOPT` handshake messages.
- Slot `+0x18` / wrapper `0x100028a5` is `RequestChannelList`. It forwards to inner slot `+0x28` / target `0x10006ba9`, which formats and sends `LIST %d %d` / `LIST -1 %d`. Recoil calls it at `0x00440123`,  passing the value at `0x004f53c8` and `1`; it accepts two explicit arguments.
- Slot `+0x58` / wrapper `0x10002ada` is `RequestUserIP`. It forwards to inner slot `+0x64` / target `0x100077bc`, which formats and sends `USERIP %s`. Recoil calls it at `0x004401b8`, passing the user-data pointer in EBP; it accepts one explicit argument.

Constructor `0x10006358` installs inner vtable `0x1001b5a0`. The parameter types, pointer ownership, and exact cleanup behavior still need typelib descriptor confirmation.

### IChatEvent connection point

Recoil helper `0x0042dc30` performs the event hookup:

1. Query the Chat object for `IID_IConnectionPointContainer` (`{B196B284-BAB4-101A-B69C-00AA00341D07}`).
2. Call `FindConnectionPoint` at container vtable `+0x10` using event IID F6.
3. Call `Advise` at connection-point vtable `+0x14`, passing the guest event-sink object and cookie output.

The DLL's connection-point implementation is mapped:

- Chat base vtable `0x1001ba34` implements IConnectionPointContainer: `EnumConnectionPoints` at `+0x0c` is `0x10003b3a`; `FindConnectionPoint` at `+0x10` is `0x10003c42`.
- The embedded connection-point subobject is at Chat object offset `+4`, with vtable `0x1001ba14`. Its methods are QueryInterface `0x10003cc5`, AddRef thunk `0x1000fcd9`, Release thunk `0x1000fce3`, GetConnectionInterface `0x10003d36` at `+0x0c`, GetConnectionPointContainer `0x10003d57` at `+0x10`, Advise `0x1000ccf3` at `+0x14`, Unadvise `0x1000cd78` at `+0x18`, and EnumConnections `0x10004c3e` at `+0x1c`.
- GetConnectionInterface returns IID F6 from DLL global `0x1001b808`. GetConnectionPointContainer QIs the parent Chat object for IID_IConnectionPointContainer.
- FindConnectionPoint enumerates the embedded connection-point list and compares the requested IID. The list initializer at `0x10003c10` contains one connection-point offset `+4` followed by its terminator.
- Advise validates the sink/cookie pointers, QIs the sink for IChatEvent, and stores the returned interface pointer in the connection point's sink array. The cookie returned to Recoil is that interface-pointer value. Unadvise removes the matching pointer by cookie and releases the sink interface. This is the concrete lifetime/ownership contract; it is not a DownloadEvent connection point.

The event sink is allocated by `0x0043f610) as a `0x20)-byte guest object whose vtable pointer is `0x004d1c90`. The observed table has 32 pointers: three IUnknown entries and 29 callback pointers. The embedded type-library string metadata names 30 IChatEvent methods, so one slot is unaccounted for. Do not claim all 30 callbacks are implemented or invoke an unverified final slot. The type-library names are:

`OnServerList`, `OnUpdateList`, `OnServerError`, `OnConnection`, `OnMessageOfTheDay`, `OnChannelList`, `OnChannelCreate`, `OnChannelJoin`, `OnChannelLeave`, `OnChannelTopic`, `OnPrivateAction`, `OnPublicAction`, `OnUserList`, `OnPublicMessage`, `OnPrivateMessage`, `OnSystemMessage`, `OnNetStatus`, `OnLogout`, `OnPublicGameOptions`, `OnPrivateGameOptions`, `OnGameStart`, `OnUserKick`, `OnUserIP`, `OnFind`, `OnPageSend`, `OnPaged`, `OnServerBannedYou`, `OnUserFlags`, `OnChannelBan`, `OnSquadInfo`.

### WOL dialog and MFC message map

- Dialog constructor `0x0043d800` initializes control/string members and installs vtable `0x004d1bb8`. `0x0043db20` is DoDataExchange and binds the dialog's control IDs.
- `0x0043dcc0` is GetMessageMap and returns structure `0x004d1918`; its entries begin at `0x004d1920`. The map includes WM_TIMER (`0x113`) -> `0x0043dfe0`, WM_DESTROY -> `0x0043e160`, and WM_COMMAND handlers for control IDs `0x47e`, `0x48e`, `0x48b`, `0x48a`, `0x489`, `0x478`, `0x477`, `0x479`, `0x488`, `0x41b`, `0x482`, `0x483`, `0x493`, `0x462`, `0x463`, `0x47f`, `0x490`, `0x491`, and `0x492`. These are the dialog's controls/notifications, not the top-level command that opens it.
- `0x0043dcd0` is the dialog initialization override; it calls `0x0043d2e0` at `0x0043de60`. That wrapper calls Chat initializer `0x0043d130` at `0x0043d318`, aborting its initialization if the result is zero. On success it continues into an MFC dialog helper at `0x0043d367` with resource ID `0x9d`; the helper signature is not yet confirmed.
- `0x0043d130` performs COM initialization, activates Chat Class / IChat, advises IChatEvent, and invokes the WOL Name and Password modal dialog through `CDialog::DoModal` at `0x00441ce5`. The modal dialog is resource `0x9c`; only modal result 1 continues. The outer WOL dialog's top-level command remains unresolved. Separately, the main-menu MFC message-map table at `0x004d0d18` maps WM_COMMAND ID `0x9c53` to handler `0x00430d80` (Game -> Multi Player Start); that handler initializes DirectPlay, so `0x9c53` is not the Chat dialog entry point.
- The default intro/attract route remains independently mapped through objects `0x004f3e48` and `0x004f3e70`. Do not conflate this Chat/Westwood Online UI path with the default single-player bootstrap.

### OLE32 bootstrap and other COM clients

The retail executable statically imports `CoInitialize`, `CoUninitialize`, and `CoCreateInstance`. Minimal fail-closed OLE32 providers are implemented and registered in `probe_file`:

- `CoInitialize` tracks the main-thread apartment reference count: S_OK on the first call, S_FALSE on nested calls, E_INVALIDARG for non-null reserved.
- `CoUninitialize` decrements the count without underflow.
- `CoCreateInstance` validates CLSID/IID pointers, clears `*ppv`, returns CO_E_NOTINITIALIZED outside an initialized apartment, and otherwise returns REGDB_E_CLASSNOTREG. It never fabricates a COM object or returns S_OK from activation.

The retail executable has four distinct CoCreateInstance identities; the fail-closed provider deliberately denies all of them until their contracts are implemented:

- Chat Class F5 / IChat F4 at `0x0043d180`,  event IID F6. This is the Westwood Online dialog path.
- Download Class `{BF6EA206-9E55-11D1-9DC6-006097C54321}` / IID `{0BF5FCEB-9F03-11D1-9DC7-006097C54321}` at `0x004422b3`,  event IID `{6869E99D-9FB4-11D1-9DC8-006097C54321}`. This is a separate download-dialog/window-message path.
- DirectPlay Class `{D1EB6D20-8923-11D0-9D97-00A0C90A43CB}` / IID IDirectPlay4A `{0AB1C531-4745-11D1-A7A1-0000F803ABFC}` at `0x0048b758`. The caller explicitly handles REGDB_E_CLASSNOTREG; this is the legacy multiplayer networking path. [DirectPlay header GUID definitions](https://github.com/ForNeVeR/warcraft-2000-nuclear-epidemic/blob/main/DPLAY.H)
- Aureal A3D API Class `{92FA2C24-253C-11D2-90FB-006008A1F441}` / IA3d3 `{C398E560-D90B-11D1-90FB-006008A1F441}` at `0x004a1d34`.  The caller is in audio initialization and falls back when A3D activation fails. [A3D IA3d3 GUID definition](https://github.com/docbrown/3dml/blob/master/3dml/A3D/ia3dapi.h)

A generic REGDB_E_CLASSNOTREG is a defensible offline baseline: Chat, Download and DirectPlay remain unavailable, while A3D has an explicit fallback. It does not prove the whole game boots; a local trace is still required.

The diagnostic-only rename is committed as `93f76069fc9c6b6d866aa92c37e545d9304a00d4`: `WOLAPI_DOWNLOAD_*` labels now say `WOLAPI_CHAT_*`, and `download_object` / `download_vtable` now say `chat_object` / `chat_vtable`; trace addresses and fields are unchanged.

### Next exact tasks

1. Resolve the MFC message-map owner and the exact state/control path for menu command `0x9c7e` (“Westwood Online…”); decode the exact MFC virtual call sequence inside `0x43efe0` and distinguish the outer resource-`0x9a` dialog from the secondary resource-`0x9d` dialog.
2. Decode typelib signatures and pointer ownership for IChat methods RequestServerList, RequestConnection, RequestChannelList, and RequestUserIP; map the remaining IChat slots without assuming signatures from string names alone.
3. The IChatEvent count discrepancy is resolved: 30 callback slots match 30 type-library methods, and the method names are positionally aligned to the observed vtable in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md`. Recover the Automation parameter types, pointer ownership, and per-callback semantics, especially the final OnSquadInfo slot at `+0x80` / `0x00441a00`.
4. Keep unsupported COM activation fail-closed. The next local checkpoint is to run the registered OLE32 providers through `boot-probe`, confirm the IAT binding result, and verify that the default single-player path is not pulled into the WOL/DirectPlay dialogs.

No local retail execution or visible-menu result is claimed. Latest code commit: `3414a106726d9b6e36ca6ce6b1d790e60819f8b0`; CI run #223 passed formatting, tests, and release build. The handoff and analysis documents are updated on this branch; use the current branch HEAD for their exact documentation revision. Preserve `main`, the separate `reco-recomp_` checkout, the retail executable, ISO, and Wine prefixes.


## WOLAPI dialog reachability — static update, 2026-12-21

New static analysis from the uploaded retail Recoil.exe is documented in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md` (latest doc commit `8fd01c7111bad2db54eaab077fd75ee991930177`); it includes the full 30-slot IChatEvent name-to-target alignment and evidence-file SHA-256 hashes.

- The menu resource labels command ID `0x9c7e` **“Westwood Online…”**; the MFC command-map entry at `0x004d1008` routes it to handler `0x004319a0`. The separate `0x9c53` menu item is **“Multi Player Start”**.
- Handler `0x004319a0` sets route globals `0x004f3df4` and `0x004f3ea8`, then calls `0x0043efe0`.
- `0x0043efe0` constructs the WOL dialog class through `0x0043d740`; the constructor uses CDialog resource `0x9a` and installs vtable `0x004d1bb8`.
- The same routine constructs a second dialog class at `0x00442220`, based on resource `0x9d`; its exact role remains unresolved.
- WOL dialog initialization continues through `0x0043dcd0 -> 0x0043d2e0 -> 0x0043d130`, where Chat Class F5/IChat F4 is activated and IChatEvent F6 is advised.
- The event sink vtable at `0x004d1c90` has 3 IUnknown entries plus 30 code pointers (`+0x0c` through `+0x80`). The prior 29-callback count was off by one. The 30 method names from the IChatEvent type-library declaration are now positionally aligned to those 30 slots in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md`; the final OnSquadInfo slot is `+0x80` / `0x00441a00`. Parameter types, pointer ownership, and callback semantics remain unverified.

Static only: the menu resource label and command-map route are established, but this does not prove the item is enabled in a particular running state or that the runtime reaches it. Next investigate the command-map owner/state, the MFC virtual call inside `0x0043efe0`, and all 30 callback signatures.


## WOL dialog virtual dispatch — static update, 2026-12-21

The previously unresolved indirect call inside `0x0043efe0` is now identified as MFC `CDialog::DoModal()`:

- `0x0043d740` constructs the first dialog with resource ID `0x9a` and vtable `0x004d1bb8`; its pointer is stored in global `0x00538568`.
- At `0x0043f068`, Recoil calls vtable offset `+0xc0`. The slot at `0x004d1c78` points to thunk `0x004c5a6e`, which jumps through MFC42 IAT slot `0x004cc3f8` (import RVA `0x000cc3f8`), ordinal 2514.
- MFC42 ordinal 2514 is `?DoModal@CDialog@@UAEHXZ`, i.e. `CDialog::DoModal()`. Reference: https://github.com/vivisect/vivisect/blob/master/PE/ordlookup/mfc42.py.
- Therefore `0x0043efe0` constructs the resource-`0x9a` WOL dialog and invokes its modal loop through the virtual `CDialog::DoModal()` slot.
- It also constructs a second object via `0x00442220`, resource ID `0x9d`, vtable `0x004d1ed0`; its exact semantic role remains unresolved.

The final sink target `0x00441a00` is `mov eax,[0x004cc2b0]; ret`; the referenced DWORD is `0x8000108a`. It does not read ECX or stack arguments. Treat this as a no-argument status-returning stub candidate, not as independent proof of the `OnSquadInfo` semantic mapping. The 30-name positional alignment remains provisional pending type-library FUNCDESC/signature confirmation.

Detailed evidence is in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md` (commit `47a470352ac38121ef62cce9f620dc34909e7250`). Static analysis only; no local runtime or visible-menu claim.


### Callback ABI caveat discovered after the modal-dispatch update

Do not infer that `0x00441a00` is a valid zero-argument IChatEvent method merely because it returns a constant. It is `mov eax,[0x004cc2b0]; ret`, with `[0x004cc2b0]=0x8000108a`, and performs no stack cleanup. The same sink's IUnknown entries demonstrate stack-based COM `__stdcall` cleanup: QueryInterface at `0x00441660` reads three stack args and `ret 0x0c`; AddRef/Release at `0x00442770` / `0x00441620` use `ret 0x04`. The final callback slot therefore has an unresolved calling-convention/slot-classification anomaly. It could be a custom callback ABI or a nonstandard thunk; do not assume either. Next trace how WOLAPI actually invokes the sink's final vtable slot and compare the type-library FUNCDESC. The 30-name positional alignment remains provisional.

The caveat is recorded in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md` (commit `65e80c3fd287a169842590e12ff375e13152341c`).


## Latest correction — IChatEvent sink table boundary (2026-12-21)

**Supersedes every earlier statement that the sink has 30 callback pointers or that `OnSquadInfo` maps to `0x00441a00`.** The prior count accidentally included the first field of an adjacent MFC message-map structure.

- Sink vtable base: `0x004d1c90`.
- IUnknown entries: offsets `+0x00`, `+0x04`, `+0x08`.
- Actual callback pointers: offsets `+0x0c` through `+0x7c` inclusive, **29 entries**. Last callback target: `0x004412c0`.
- `0x004d1d10` begins an `AFX_MSGMAP` structure, not a 30th callback pointer. Its fields are base-map accessor `0x00441a00` and entries pointer `0x004d1d18`.
- `0x00441a00` returns MFC42 IAT slot `0x004cc2b0`; that is ordinal 4234, `?messageMap@CDialog@@1UAFX_MSGMAP@@B` (`CDialog::messageMap`). `0x00441a10` returns the derived `AFX_MSGMAP` address `0x004d1d10`.
- WOLAPI type-library string metadata still names 30 `IChatEvent` methods. One declared method is therefore not accounted for by the 29 observed sink callbacks. Name-to-slot mapping must remain provisional; specifically do not assign `OnSquadInfo` to `0x00441a00`.
- Outer WOL dialog `0x0043efe0` calls MFC42 ordinal 2514 via vtable `+0xc0`, which is `CDialog::DoModal()`. The resource-`0x9d` object's role is still unresolved.

Next: parse the embedded WOLAPI typelib FUNCDESC/TYPEATTR records; trace all IChatEvent invocation sites and Advise storage; then recover signatures/ownership for the 29 real callbacks. Keep local boot-probe separate. Static analysis only; no local game run claimed.


## Latest authoritative IChatEvent typelib and sink mapping (2026-12-21)

The embedded `TYPELIB` resource in `Westwood/wolapi.dll` has now been parsed beyond strings. `IChatEvent` is TypeInfo index 8, `TKIND_INTERFACE`, `cFuncs=30`, `cVars=0`, `cbSizeVft=0x84` (3 IUnknown entries + 30 methods). Its 30 FUNCDESC records are `FUNC_PUREVIRTUAL`, `INVOKE_FUNC`, `CC_STDCALL`, with explicit `oVft` values `0x0c..0x80` in 4-byte steps. Parameter counts/names are in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md`; `OnPrivateGameOptions` is before `OnPublicGameOptions` (earlier string-order table had them swapped).

Mapping: the first 29 FUNCDESC methods map by their explicit `oVft` to the first 29 sink targets, ending `OnChannelBan` at `+0x7c -> 0x004412c0`. The declared `OnSquadInfo` method is `+0x80` with params `res, id, Squad`, but the sink target at `0x00441a00` is not a callback implementation: it loads MFC42 IAT slot `0x004cc2b0` and returns it. That slot is MFC42 ordinal 4234, `?messageMap@CDialog@@1UAFX_MSGMAP@@B` (`CDialog::messageMap`). The same address is also the `pBaseMap` field of an `AFX_MSGMAP` at `0x004d1d10`; `0x00441a10` returns that message-map structure. Therefore the final expected callback slot is occupied/aliased by MFC message-map machinery. Treat `OnSquadInfo` as unimplemented/unverified; don't label `0x00441a00` as its valid callback.

Correction to previous count language: there are 30 declared callback slots after IUnknown and 30 pointer positions in the expected vtable; only 29 are valid callback handlers. The final pointer is anomalous. Do not say the +0x80 pointer is outside the vtable; it is at the declared `OnSquadInfo` offset but has the wrong target semantics.

Next: decode the full TYPEDESC chain for all callback params (including BSTR, pointers, SAFEARRAY, custom user-defined types and PARAMFLAGs); trace WOLAPI invocation of the final slot; inspect whether OnSquadInfo is optional/never fired or a retail implementation defect. The 30 method names/counts/offsets and parameter names are now explicit from FUNCDESC, not string order. Static only; no local runtime test claimed.


## IChatEvent callback parameter types recovered (2026-12-21)

The embedded typelib's `IChatEvent` GUID is F6 (`{4DD3BAF6-7579-11D1-B1C6-006097176556}`). All 30 methods return HRESULT and use `CC_STDCALL`. TYPEDESC resolution shows:

- `servers` is BSTR.
- `ircmsg`, `motd`, `topic`, `action`, `message`, `options`, and `name` are LPSTR (NUL-terminated narrow strings).
- `Channel*`, `User*`, `Update*`, and `Squad*` are pointers to TKIND_RECORD structures, not COM interface pointers.
- `gameid` is INT; `bannedTill` and `banned` are INT; `id` is UINT; `flags` and `mask` are UINT.
- The first result parameter is HRESULT (named `res`, except `OnLogout` calls it `status`).

Complete 30 method signatures are in `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md`. Do not infer ownership from the typelib alone: LPSTR/BSTR and record pointers may be borrowed only for the duration of the callback. Trace WOLAPI invocation sites and allocation/free paths before retaining or freeing anything. Preserve raw parameter flags; the later methods include zero-valued flags rather than a uniform `[in]` marker.

Remaining: callback-side pointer/string lifetime, exact caller ABI/stack cleanup, and the OnSquadInfo +0x80 anomaly. The first 29 methods map to normal callback bodies; +0x80 points to MFC message-map machinery instead. No local runtime test claimed.


## OnSquadInfo is a live callback slot with a bad Recoil target (2026-12-21)

New WOLAPI disassembly proves the `IChatEvent` +0x80 slot is invoked by the DLL. `IChat.RequestSquadInfo` is at IChat vtable `+0xb0` (one `UINT id`); its DLL wrapper is `0x10003b0b`, forwarding to inner target `0x100068f9`. That target uses `SQUADINFO %d` at `0x1001d574`. WOLAPI's advised-sink fan-out at `0x10003468` calls sink vtable `+0x80` at `0x100034ab` with three arguments, matching `OnSquadInfo(res, id, Squad*)` from FUNCDESC.

Recoil's slot +0x80 target `0x00441a00` is the MFC `CDialog::messageMap` accessor, not an OnSquadInfo callback. It is a plain `mov eax,[0x004cc2b0]; ret`, so it does not perform the declared stdcall cleanup for three arguments. If WOLAPI delivers this callback, the result is an ABI mismatch and likely stack corruption. This is a confirmed static defect, though no evidence yet that ordinary WOL login/menu flow triggers squad info.

Do not conflate WOLAPI's separate internal-object call at `0x10006937` to vtable `+0x8c` with the advised-sink callback at `0x100034ab` `+0x80`; +0x8c identity remains unresolved. Next trace SQUADINFO response parsing and the lifetime of its Squad record, then inspect the Recoil sink class's MFC vtable composition. No local execution claimed.


## OnSquadInfo vtable composition follow-up (2026-12-21)

The retail sink constructor at 0x0043f610 allocates a 0x20-byte object, calls 0x00441600 on this+4, and installs vtable 0x004d1c90 at offset zero. The table has three IUnknown entries, 29 valid IChatEvent callback bodies through +0x7c, then +0x80 -> 0x00441a00. 0x00441a00 returns MFC42 CDialog::messageMap; adjacent 0x00441a10 returns the AFX_MSGMAP structure at 0x004d1d10. The vtable cell at 0x004d1d10 aliases the first field immediately before that structure (0x00441a00). Strong static inference: the sink class omitted OnSquadInfo, so an MFC GetMessageMap virtual occupies the required callback slot. Exact source declaration is unavailable.

WOLAPI definitely invokes external sink +0x80 with three args. Recoil target is plain ret, so a delivered OnSquadInfo callback would leave 12 argument bytes on the stack and return a message-map pointer as HRESULT. This is a real conditional runtime hazard, not proof of a normal startup failure. The current bootstrap returns REGDB_E_CLASSNOTREG for Chat, so this path is not reached in the present offline baseline. Do not fake Chat activation to test it.

Next: trace WOLAPI receive/parser dispatch for SQUADINFO and the Squad record construction/free path. Keep this static until an execution environment is available. No local game execution or boot success claimed.


## Squad cache and callback ownership resolved (2026-12-21)

WOLAPI typelib TypeInfo 10 declares `Squad` as a 188-byte TKIND_RECORD with six fields: `id` UINT32 @0, `SKU` INT32 @4, `members` INT32 @8, `next` Squad* @12, inline `URL char[129]` @16, and inline `name char[41]` @145. The last two are CARRAY-of-I1, not LPSTR pointers.

The WOLAPI cache allocates 0xc4-byte nodes: 4-byte key + 188-byte record copied as 0x2f DWORDs at node+4 + 4-byte chain link at +0xc0. Lookup copies the record back to the caller's output; it does not expose the cache node. `RequestSquadInfo` inner method 0x100068f9 uses a 188-byte stack local at [ebp-0xbc]. On cache hit it dispatches that local record; on miss it formats/sends `SQUADINFO %d`.

The `+0x8c` call identity is resolved: inner constructor 0x10006358 passes parent `this-0x10` from the IChat wrapper 0x10002749, i.e. the Chat base object, to 0x1000d4f3, which stores it at inner+0x2014. Chat base vtable 0x1001ba34 has 0x10003468 at +0x8c. Thus 0x10006937 calls Chat's event fan-out, which invokes the advised external sink at +0x80. Different dispatch layers, same event path.

For this cache-hit path, `Squad*` is a pointer to a stack-local copy valid only during callback execution. A correct sink copies needed fields and never frees/retains the pointer. The full server-response parser path still needs tracing. No local runtime execution or boot success claimed.


## No-CI container boot-simulation attempt (2026-12-21)

User explicitly requested a local simulation in this environment and prohibited CI until January 1. No CI/workflow was triggered. The current container has the uploaded retail Recoil.exe and InstallShield data1.cab, but no `cargo`, `rustc`, `wine`, `qemu-i386`, or `unshield`; an `apt-get update` attempt timed out, so no toolchain was installed. Consequently no Rust boot-probe or guest instruction execution occurred here.

Independent Python PE audit of `/mnt/data/Recoil.exe` (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`) confirms PE32/i386, 4 sections, image base `0x00400000`, SizeOfImage `0x003c9000`, entrypoint VA `0x004c6140`, 18 import descriptors / 436 imported symbols, and no base-relocation directory. This confirms structural parseability only, not runtime loadability or boot.

The uploaded `data1.cab` is an InstallShield cabinet (magic `ISc(`). Its internal name table contains `MFC42.DLL`, `MSVCP50.DLL`, and `WS2_32.DLL`; they have not been extracted in this environment. The original retail MFC42 candidate should be extracted and audited before relying on the Wine-prefix MFC42 candidate for further execution. The `REDIST.tar.gz` contains DirectX 6 redistributables including DPLAYX.DLL and DSOUND.DLL.

The WOLAPI Chat/OnSquadInfo analysis is an optional Westwood Online path, not evidence of a default single-player startup blocker. The default intro/attract/screen-manager route remains the relevant boot path. Keep all future work off CI until the user lifts the restriction. No local boot success is claimed.


## WOLAPI numeric receive parser follow-up (2026-12-21)

`0x10007808` parses incoming server numerics and dispatches `0x25a..0x262` via a nine-entry table at `0x10009d93`: 25a->10009d50, 25b->10009d82, 25c->10009d82, 25d->10009bef, 25e->100098b4, 25f->10009d50, 260->10009c2f, 261->10009c6f, 262->10009d26. The 0x262 handler parses a numeric from token `[esi+8]` and writes it to Chat parent offset +0x24 through `0x10003b2c`. This is a confirmed receive-side state update, but not yet proven to be the full Squad response or an OnSquadInfo dispatch. It constructs no Squad pointer. Do not label it OnSquadInfo yet.

Handlers 0x10009c2f and 0x10009c6f allocate/populate 0xf8-byte records, not the 188-byte typelib Squad record. Next trace the Chat+0x24 state consumer, the 0x260/0x261 message semantics, and any cache insertion keyed by that state. Static only; no CI or local game execution.


## Correction: WOL numeric dispatch table (2026-12-21)

Byte-accurate dump of the nine DWORDs at 0x10009d93 corrects the previous mapping: 25a->10009d50, 25b->10009d82, 25c->10009d82, 25d->10009bef, 25e->100098b4, 25f->10009d50, 260->10009c2f, 261->10009c6f, 262->10009d26. The earlier table omitted a duplicate entry and shifted later handlers by one. Treat this corrected sequence as authoritative. The 0x262 handler stores a parsed numeric in Chat parent +0x24; semantic identity and connection to Squad callback remain unproven.


## Confirmed WOL Squad response route (2026-12-21)

Incoming numeric `0x166` (358 decimal) takes the receive-parser branch at `0x100079c5`, which calls `0x1000883c`. This is distinct from the `0x25a..0x262` custom numeric table; `0x262` is only the separate Chat+0x24 state update.

`0x1000883c` creates a 188-byte stack-local candidate at `[ebp-0xbc]`, parses the ID into its first DWORD and copies a string into `[ebp-0x2b]`, exactly record offset +0x91 (`Squad.name[41]`). It consults the Squad cache at inner+0x6560, inserts a 188-byte by-value copy through `0x10009e9e`, then calls parent Chat vtable +0x8c with `(0, id, &stack_record)`. That slot is `0x10003468` and fans out to advised sinks at their vtable +0x80. This proves the inbound numeric 0x166 path can reach external `IChatEvent::OnSquadInfo`.

The event pointer is a stack-local record passed synchronously after cache insertion; the cache holds its own by-value copy. Sink must copy retained fields and never free the callback pointer. Caveat: this handler visibly fills ID and name; a separate adjacent 188-byte temp is populated by a cache lookup, but its relationship to the candidate and initialization of the other Squad fields remain unexplained. Do not claim full record population. No runtime execution or boot success.


## Retail MFC42 extracted and first framework boundary mapped (2026-12-21)

Successfully parsed the uploaded InstallShield `data1.cab` in the analysis container and extracted the exact retail MFC42, MSVCP50, MSVCRT, MSVCRT20, MSVCIRT, MSVFW32, WS2_32, WS2HELP, a3dapi, messages and installer utility binaries. The cabinet's compressed file data is chunked raw DEFLATE; selected extracted output sizes match each descriptor exactly. Extracted retail Recoil.exe SHA-256 exactly matches the separately uploaded `/mnt/data/Recoil.exe`: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.

Retail MFC42 is 940,304 bytes, SHA-256 `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`, preferred base `0x5f400000`, SizeOfImage `0x000ed000`, PE image version 4.21. Recoil.exe imports 193 MFC42 ordinals; all 193 exist in this exact retail MFC42 export table. MFC42 imports MSVCRT, KERNEL32, GDI32 and USER32. DirectX 6 REDIST archive contains exact DPLAYX, DDRAW, DSOUND, DINPUT and D3DRM DLLs; these were extracted to `/tmp/recoil-retail-runtime/directx6`.

Static disassembly maps the first framework boundary: Recoil entrypoint `0x004c6140` runs CRT setup (`__set_app_type`, `_p__fmode`, `_p__commode`, `_adjust_fdiv`, `__setusermatherr`), then wrapper `0x004c81c0` forwards four WinMain-style args to IAT slot `0x004cc3e0` = MFC42 ordinal #1576. Retail MFC42 #1576 is RVA `0x8743`, VA `0x5f408743`. Its body invokes MFC initialization helper `0x5f40839d`, then virtual CWinApp methods at +0x8c, +0x58, +0x5c, consistent with InitApplication/InitInstance/Run, and cleanup. This is strong static evidence that #1576 is the AfxWinMain-style framework dispatcher. Mapping MFC42 is necessary but the CWinApp guest object callbacks and MFC dependencies still need runtime support.

Native module preferred bases/SizeOfImage were audited and do not overlap in the sampled set: MFC42 `5f400000/ed000`, DPLAYX `5e080000/37000`, DINPUT `70000000/2e000`, MSVCRT `78000000/48000`, MSVCP50 `780c0000/8d000`, WS2_32 `7a000000/12000`, A3DAPI `10000000/35000`, DDRAW `baaa0000/53000`, DSOUND `beaf0000/24000`; Recoil.exe `00400000/3c9000`. All interval ends are exclusive. These are preferred-base static values only.

Detailed evidence: `runtime/docs/RETAIL_RUNTIME_BUNDLE.md`. All extracted binaries are temporary analysis files under `/tmp/recoil-retail-runtime`, not committed. No Rust toolchain/Wine/QEMU exists in the container, so no guest execution occurred. No CI triggered; user forbids CI until Jan 1. Next step: inspect MFC42 ordinal #1576's guest callback sequence and current runtime provider coverage, then define a no-CI boot-probe command using exact retail MFC42. Do not claim boot.



## MFC dispatcher import audit (2026-12-21)

The first MFC42 AfxWinMain-style path's observed imports were checked against runtime provider registrations: MFC IAT 0x5f4cf2ac SetErrorMode is registered in KERNEL32; 0x5f4cf198 GetModuleFileNameA is registered in KERNEL32; 0x5f4cf0d8 _mbsrchr is registered in MSVCRT as CrtMbsRchr. Other MFC42 imports not currently registered include CreateSemaphoreA, WaitForMultipleObjects, GetPrivateProfileStringA, _beginthreadex, _except_handler3 and __dllonexit. These are fail-closed traps; their presence does not prove they are used during first startup. First game-specific vtable callback after AfxWinMain and its immediate imports are the next static audit target.

See runtime/docs/RETAIL_RUNTIME_BUNDLE.md for retail extraction, MFC ordinal coverage, preferred bases, CRT-to-MFC call chain, and dependency audit. Keep no-CI restriction until Jan 1. No runtime execution claimed.


## MFC startup path and callback instrumentation (2026-12-21)

Retail MFC42 ordinal #1576 resolves to 0x5f408743. Its AfxWinMain-style path calls 0x5f40839d and then the current application's vtable slot +0x8c at 0x5f40876d; subsequent slots +0x58 and +0x5c are called conditionally. Slot +0x8c is CWinApp::InitInstance by MFC CWinApp vtable layout. The callback target is dynamic and must be read from the live guest object's vtable.

The inspected MFC startup branch reaches KERNEL32!SetErrorMode, GetModuleFileNameA, lstrcatA, lstrcpyA, FindResourceA, GetCurrentThreadId; MSVCRT!_strdup and _mbsrchr; and USER32!SetWindowsHookExA. The current bootstrap registry contains explicit providers for each of these exact imports. This is provider registration evidence only, not execution or full compatibility proof. Other MFC imports remain fail-closed traps until reached.

Commit f5e10d7049aa072d3fab9220e4d77b8bc55a681f adds RECOIL_MFC_TRACE=1 instrumentation in runtime/src/cpu.rs. It logs entry to ordinal #1576, the live app object/vtable and resolved +0x8c callback target, actual callback entry, and callback return. Example Fish command:

```fish
env RECOIL_MFC_TRACE=1 cargo run --release -- boot-probe /path/to/Recoil.exe --module MFC42.DLL=/path/to/retail/mfc42.dll --max-steps 1000000
```

Commit e8d66b3a178ccaeddf42464715f2f65073cdcdfc adds the expanded static call-path and provider audit to runtime/docs/RETAIL_RUNTIME_BUNDLE.md. The trace and loader changes are not compiled or executed here (no cargo/rustc). No CRT-to-MFC execution, first callback entry, or game boot is claimed. No CI; keep CI disabled until Jan 1.


## Correction: exact MFC application callback order (2026-12-21)

Important correction: retail MFC42 AfxWinMain vtable slot +0x8c is CWinApp::InitApplication, not InitInstance. Sequence is +0x8c InitApplication (call at 0x5f40876d, return 0x5f408773), +0x58 InitInstance (0x5f40877b -> 0x5f40877e), then +0x5c Run (0x5f408786 -> 0x5f408789). The first Recoil app callback to validate is InitApplication.

Commit 5584f2a4e808f02788006b9f9b1738be7c118212 corrects and expands RECOIL_MFC_TRACE=1 to resolve all three targets from the live vtable and log each callback entry/return with EAX. Previous commit f5e10d7 had incorrectly labelled +0x8c as InitInstance; use the corrected trace.

Static C++ initializer table in Recoil.exe spans 0x004da000..0x004da0b4. First non-null initializer is 0x004c8214 -> 0x004c8201 -> 0x004c81d8, passing ECX=0x0056cc28. The helper calls MFC ordinal #1168 through 0x004c5d50 (retail MFC42 VA 0x5f401083) and writes fields +0x14 and +0x1040 on the object returned by that MFC accessor. The live MFC callback trace must confirm the actual CWinApp object/vtable; do not overstate static identity.

Before the first app callback, MFC helper 0x5f4087ab calls USER32!SetWindowsHookExA for a thread-specific WH_MSGFILTER hook with callback 0x5f402d34. Current provider returns a synthetic nonzero handle and stores the hook tuple, but does not deliver hook callbacks. This may matter when the message pump begins, not merely for reaching InitApplication.

See runtime/docs/RETAIL_RUNTIME_BUNDLE.md for details. All findings are static; no callback has been entered by execution, no boot success claimed. No CI until Jan 1.


## MFC callback trace correction and provider guard (2026-12-21)

Commit 5584f2a4e808f02788006b9f9b1738be7c118212 corrected the earlier trace mislabel: vtable +0x8c is InitApplication, +0x58 is InitInstance, +0x5c is Run. RECOIL_MFC_TRACE=1 now resolves each target from the live vtable and logs dispatch, actual entry and return EAX for each callback. The first callback to prove is InitApplication.

Static startup path: Recoil.exe C++ initializer range 0x004da000..0x004da0b4 includes initializer 0x004c8214 -> 0x004c8201 -> 0x004c81d8 with ECX=0x0056cc28. Its helper calls MFC ordinal #1168 via 0x004c5d50 (retail MFC42 0x5f401083) and writes app-state fields +0x14 and +0x1040 on the object returned by that accessor. Keep the 0x56cc28 identity tentative until the live AfxGetApp object/vtable is logged.

Before InitApplication, MFC installs a thread-specific WH_MSGFILTER hook via USER32!SetWindowsHookExA, callback 0x5f402d34. Current provider returns a synthetic handle and records the tuple but does not deliver callbacks. This is a known later message-pump gap.

Static pre-InitApplication external imports audited: KERNEL32 SetErrorMode, GetModuleFileNameA, lstrcatA, lstrcpyA (registered as CrtStrcpy), FindResourceA, GetCurrentThreadId; MSVCRT _mbsrchr and _strdup; USER32 LoadStringA and SetWindowsHookExA. All ten have explicit bootstrap provider registrations. Commit f5318196ecb9e2b3ba4886aa4a03c601f34f5b87 adds unit test mfc_pre_initapplication_imports_have_explicit_bootstrap_providers to guard that mapping. Commit 878ab8d85e59b939236a72c20506bea54b4bed19 documents the guard.

Latest code/doc commits after the previous handoff: 5584f2a (trace all callbacks), 936d011 (callback-order/app-init analysis), f1a695c (pre-InitApplication API inventory), 7577eb6 (correct lstrcpy provider label), f531819 (provider coverage test and correction), 878ab8d (doc). No cargo/rustc in container; test not run. No CI. No execution, callback-entry or boot success claim.


## Clarification: MFC state wrapper and CWinApp pointer (2026-12-21)

Do not equate 0x0056cc28 with the CWinApp object. The initializer 0x004c8214 passes ECX=0x0056cc28 to 0x004c8201/0x004c81d8, but 0x004c81d8 does not visibly dereference ECX. It calls MFC ordinal #1168 / 0x5f401083 and writes +0x14 and +0x1040 on the returned MFC state wrapper. In AfxWinMain, at 0x5f408751, EAX is that state wrapper and ESI is loaded from [EAX+4]; ESI is the actual object used for virtual callbacks. Thus the app pointer is state+4, not the accessor result itself.

Commit 5ff8d1957336576ccb575d7ed3f2b80da8b0544b adds a `MFC_CURRENT_APP_STATE` trace at 0x5f408751 logging both wrapper and [wrapper+4] app object. Each callback dispatch then logs the live object and vtable. Use these live values to correlate the static initializer only after execution.


## Callback target ownership classification (2026-12-21)

Commit 92fc2e53581309380f52f5997bf8aff943cc3e70 changes callback trace labels to MFC_APP_CALLBACK_* and classifies each target as Recoil.exe, MFC42.dll, or other using mapped image intervals. Do not assume +0x8c is a Recoil override: it may be inherited MFC CWinApp::InitApplication. The first Recoil-owned application callback is the earliest phase whose target resolves inside Recoil.exe; inspect InitApplication, InitInstance and Run independently. Commit e386af3c44d2c79236254205e0ecea15e2b74fb3 documents this distinction.


## MFC startup resource fallback audit (2026-12-21)

MFC helper 0x5f402b7d requests RT_STRING type 6, block 3585, for string ID 0xe000. Recoil.exe has only RT_STRING block 13 and lacks 3585. Exact retail MFC42 has 43 RT_STRING blocks and includes block 3585 (62 bytes); requested index 0 is empty. Helper first tries current app resource handle then traverses MFC resource-handle chain. Current KernelFindResourceA/UserLoadStringA providers parse resources from the passed mapped module base, so they can service either Recoil.exe or MFC42 once mapped. Exact live fallback-chain selection remains unexecuted. Details in runtime/docs/RETAIL_RUNTIME_BUNDLE.md.


## Resource fallback caveat (2026-12-21)

MFC42 RT_STRING block 3585 exists, but index 0 (string ID 0xe000) is empty. MFC helper tests LoadStringA's return value and continues its fallback chain when zero; therefore presence of the block does not prove a successful string load. Current UserLoadStringA returns zero for empty string, as Win32 does. Exact fallback traversal remains unexecuted. See runtime/docs/RETAIL_RUNTIME_BUNDLE.md.


## MFC DLL process-attach implementation (2026-12-21)

Critical loader correction: mapping MFC42 and binding its IAT is insufficient; its PE entrypoint is 0x5f406c92 and DLL_PROCESS_ATTACH must run before Recoil.exe entrypoint. Static path: 0x5f406c92 -> CRT helper 0x5f406f4b -> _initterm table 0x5f4c8000..0x5f4c8100 (63 non-null initializers) -> __dllonexit registrations; then MFC helper 0x5f4070c0 initializes module state, calls 0x5f40839d, resource-state helper 0x5f408517, GetSystemDirectoryA, lstrcatA and LoadLibraryA for optional MFC42LOC.DLL. The attach path also can install WH_MSGFILTER through GetCurrentThreadId/SetWindowsHookExA.

Commit ef0e7aa implements KERNEL32!GetSystemDirectoryA as C:\\Windows\\System32; commit 1a0cb52 gives it an aligned unique provider trap. Commit e6aaf87 implements MSVCRT!__dllonexit against the guest begin/end callback table, including guest allocation/growth; commit 69dac11 adds a growth regression test. Commit 22dfcdb tests GetSystemDirectoryA. MFC CRT _initterm already schedules its initializer callbacks through the guest execution loop.

Commit bdfb27f adds run_with_dispatch_until and a bounded stdcall guest call boundary. Commit a85c028 makes boot-probe invoke each mapped native module entrypoint with DLL_PROCESS_ATTACH before the main EXE entrypoint, passing module base/reason/reserved, checking nonzero result and stack cleanup, then restoring CPU registers. Explicit dependencies get a non-null process-startup marker (main image base); auto-side-loaded messages.dll gets null. Commit b66a20e handles the case where the return occurs on the final step.

Known limits: MFC42LOC.DLL is absent; LoadLibraryA returns NULL for that optional localization module, and static code indicates the handle is stored without failing attach. SetWindowsHookExA remains a synthetic handle store without callback delivery. No TLS callbacks in MFC42 (TLS directory is zero); mapped at preferred base, so no relocations needed. Native module entrypoint invocation is not yet compiled or executed. No cargo/rustc available; no CI until Jan 1; no MFC attach success, first callback, or boot success claimed.

Detailed static evidence and implementation notes: runtime/docs/RETAIL_RUNTIME_BUNDLE.md.


## DLL attach runner and regression tests (2026-12-21)

Native module attach is now part of boot-probe: `load_native_module` returns the module entrypoint and attach reserved marker; `probe_file` calls each native module entrypoint as stdcall `(module_base, DLL_PROCESS_ATTACH=1, reserved)` before the Recoil.exe entrypoint. Explicit modules receive a non-null marker (main image base), auto-side-loaded messages.dll receives null. `Cpu::call_guest_stdcall` pushes args/return address, runs with a bounded stop-at-EIP, checks nonzero DllMain result in caller and verifies stack cleanup, then restores CPU registers while retaining guest memory/CRT state. Commit bdfb27f added the bounded boundary; a85c028 invokes module attach; b66a20e handles return at the final permitted instruction; 294d61f adds a synthetic stdcall-boundary regression test.

Missing MFC attach imports identified and addressed: KERNEL32!GetSystemDirectoryA (returns C:\\Windows\\System32; ef0e7aa, aligned trap 1a0cb52, test 22dfcdb), MSVCRT!__dllonexit (e6aaf87, unique trap 1cb2da3). __dllonexit appends callbacks to the guest DLL onexit table, grows it through GuestIo allocation when needed, updates begin/end pointers, and frees the old table. Test 69dac11 covers growth. MFC DllMain's CRT `_initterm` callbacks can now register their destructors. Provider inventory test is now `mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers` (renamed c585ea3).

Before assuming attach works, audit actual MFC42 DllMain path: entrypoint 0x5f406c92; CRT helper 0x5f406f4b; 63 non-null `_initterm` callbacks in 0x5f4c8000..0x5f4c8100; MFC attach helper 0x5f4070c0; `GetSystemDirectoryA` + `lstrcatA` + `LoadLibraryA` attempt for optional MFC42LOC.DLL; `SetErrorMode`; `GetCurrentThreadId` + `SetWindowsHookExA` hook. MFC42LOC.DLL is absent and LoadLibraryA returns NULL; static path stores optional handle without failing. Hook remains a synthetic handle without callback delivery. No TLS directory/callbacks; fixed preferred base.

These changes are uncompiled and unexecuted: container has no cargo/rustc. Do not claim MFC DllMain success, CRT initializer execution, first application callback, or boot. No CI until Jan 1. Detailed notes: runtime/docs/RETAIL_RUNTIME_BUNDLE.md.


## MFC attach TLS/critical-section import audit (2026-12-21)

Follow-up call-graph inspection of MFC helpers 0x5f401000, 0x5f401494 and 0x5f401624 found KERNEL32!TlsAlloc, TlsGetValue, TlsSetValue, TlsFree, InitializeCriticalSection and LeaveCriticalSection, plus MSVCRT!memcmp. All have existing bootstrap providers. Commit 5ee3daaa expands the MFC DLL attach provider regression test to assert these exact providers; commit e0d0dfd documents the call graph. No execution claim.


## MFC global initializer API coverage (2026-12-21)

Disassembled every non-null MFC `_initterm` target (63 callbacks, 0x5f40770f..0x5f4081ea). Additional APIs reached: KERNEL32 GetOEMCP/GetCPInfo/GetVersion/GetProcessVersion/GetCurrentThread/GetCurrentThreadId/InitializeCriticalSection/LeaveCriticalSection; USER32 RegisterWindowMessageA/GetSystemMetrics/GetDC/ReleaseDC/GetSysColor/GetSysColorBrush/RegisterClipboardFormatA/LoadCursorA; GDI32 GetDeviceCaps; MSVCRT memcmp. Existing providers already covered GetVersion/GetCurrentThread/GetSystemMetrics/GetDC/ReleaseDC/GetDeviceCaps/LoadCursorA/memcmp/critical sections/TLS. Newly implemented providers: GetOEMCP=437; GetCPInfo with CPINFO; GetProcessVersion=0x00040000 (Recoil.exe subsystem 4.0); RegisterWindowMessageA and RegisterClipboardFormatA stable IDs; GetSysColor and cached GetSysColorBrush. GetDC(NULL) now returns a synthetic desktop DC and ReleaseDC removes it.

Dedicated tests added for codepage/process-version providers, stable message/clipboard IDs, system colors, desktop DC and GetDeviceCaps. The MFC provider inventory test now registers GDI32 too and asserts all initializer and AfxWinMain imports. `GetVersion` comment corrected: 0x08930005 is Windows 2000 5.0 build 2195, not NT4.0. Static initializer coverage is much stronger; still no interpreter execution.


## MFC initializer provider behavior details (2026-12-21)

Provider semantics: GetOEMCP=437; GetCPInfo supports ANSI/OEM aliases, 437, 1252, UTF-8 sizing and writes 20-byte CPINFO; GetProcessVersion(0/current pseudo-ID 1)=0x00040000 matching Recoil PE subsystem 4.0; RegisterWindowMessageA and RegisterClipboardFormatA allocate stable separate IDs from 0xc000..0xffff; GetSysColor supplies classic MFC system palette; GetSysColorBrush caches synthetic brushes; GetDC(NULL) returns a synthetic desktop DC, GetDeviceCaps(LOGPIXELSX/Y)=96 and ReleaseDC frees it. Tests cover these behaviours and MFC import inventory.

All imported APIs observed in the 63 MFC CRT initializer callbacks are now explicitly registered, including GetOEMCP, GetCPInfo, RegisterWindowMessageA, GetProcessVersion, GetDC/ReleaseDC, GetSysColor/GetSysColorBrush and RegisterClipboardFormatA. Unobserved APIs remain fail-closed. This is still static/provider coverage, not execution.


## First Recoil-owned CWinApp callback and final constructor vtable (2026-12-21)

The complete Recoil app constructor is wrapper 0x0042dfa0, not the inner constructor alone. CRT initializer 0x0042de20 calls 0x0042de30, sets ECX=0x004f3ca8, and jumps to 0x0042dfa0. The wrapper calls inner constructor 0x00442c70, which invokes MFC42 ordinal 561 / CWinApp base constructor and temporarily writes vtable 0x004d2020. It then constructs embedded members at +0x160, +0x1a0, +0x1d8, and +0x208, and finally writes vtable 0x004d09e0 to [this] at 0x0042e043. The 0x004d2020 table is intermediate only.

The MFC base constructor stores this in the current thread-state wrapper at [wrapper+4]. AfxWinMain (MFC ordinal 1576, target 0x5f408743) retrieves that pointer and dispatches:
- +0x8c = 0x004c5cfc (MFC InitApplication).
- +0x58 = 0x0042e520 (actual first Recoil-owned callback, InitInstance).
- +0x5c = 0x00442d00 (Recoil Run).
- +0xb8 = 0x0042e110 (Recoil helper).

Actual InitInstance 0x0042e520 first calls 0x0042e990 (single-instance RecoilClass guard), then performs resource/subsystem setup. At 0x0042e5e6 it calls helper 0x004429d0. That helper calls MFC42 ordinal 2621, then at 0x004429dc calls the app vtable slot +0xb8. With final vtable 0x004d09e0, the target is 0x0042e110, not _purecall. The target allocates a 0x230-byte object and calls constructor 0x00430250, which installs vtable 0x004d1140 on that object.

The earlier purecall prediction at 0x004429dc was an intermediate-vtable false positive. Keep MSVCRT!_purecall fail-closed for genuine calls, but do not treat this software-payload helper call as a purecall or patch the vtable. The runtime trace should confirm the live object and final vtable; no guest execution or boot claim is made.
## Fail-closed _purecall handling (2026-12-21)

Commit e2d5e258a237530f71a5a13429900819f1f8d8d6 adds InternalProvider::CrtPurecall and DispatchError::PureVirtualCall. MSVCRT!_purecall is registered at synthetic address 0x7ffe040c, cdecl/zero args, and always returns a fail-closed error with the guest return site. It does not return a fake zero. The dispatch unit test verifies the error. This is intended to make the CRecoilApp InitInstance +0xb8 target diagnostic if reached.

Commit a63654bd641aac89a8c4a056ba38fdebc463f5ce records this in runtime/docs/RETAIL_RUNTIME_BUNDLE.md. This source change is not compiled or executed. Keep CI disabled until Jan 1. No callback completion or boot success claimed.


## Purecall IAT regression test (2026-12-21)

Commit 80fde4e93f9fcf5154eb3a04946f7d5dbf9dd320 adds a CPU-level test for an indirect IAT call to MSVCRT!_purecall. It asserts the explicit PureVirtualCall error and guest return site 0x00401006, with EIP/ESP/instruction count unchanged. Commit c658efefbeccb1932546cd73509f141050cc6fc4 records this in the retail runtime audit. Tests not run (no cargo/rustc); no CI triggered.


## Qualification: live AfxGetApp pointer still needs trace confirmation

Static Recoil CWinApp constructor code writes its object into the current thread-state app slot, and its vtable contains Recoil InitInstance at +0x58. However, the definitive proof that MFC AfxWinMain's AfxGetApp lookup observes the Recoil object is the runtime trace's live object/vtable report. Keep the purecall finding conditional on that live pointer being the Recoil object; do not assert reachability from static vtable analysis alone.


## Launcher/payload distinction and 3Dfx cross-check (2026-12-21)

Westwood.tar.gz contains a 73,728-byte `Westwood/RECOIL/Recoil.exe` launcher, not the 1,254,912-byte MFC payload. `recoil.lcf` configures `RUN = . recoil.dat`; `recoil3dfx.lcf` configures `RUN = . recoil3dfx.dat`. The launcher imports LoadLibraryA/GetProcAddress, references Patchw32.dll/RTPatch and scans a patches directory before starting the payload. Registry InstallPath points to this small launcher. Uploaded `/mnt/data/Recoil.exe` hash matches the large cabinet payload, which is likely installed as recoil.dat. When the user's PC is available, compare the installed recoil.dat hash because launcher-applied patches may alter it. `boot-probe` should target the payload, not the launcher.

Cabinet also contains 1,271,296-byte `recoil3dfx.exe` payload (1999 timestamp, SizeOfImage 0x004d0000). Its CRecoilApp vtable at 0x004d60c8 has +0x8c -> MFC thunk 0x004c946c, +0x58 -> InitInstance 0x00442a20, +0x5c -> Run 0x00442d50, +0xb8 -> 0x004c9a60 -> MSVCRT!_purecall. Its InitInstance calls +0xb8 at 0x00442a2c. Both software and 3Dfx payloads therefore share the static purecall pattern; this is not proof of runtime reachability. Commit 2d010f555e2e609eba77e05293158c5f104c7d48 adds the 3Dfx call-site trace.

Commit 9a05ed77b7963dc022f567d1dd4b8decdf929bad documents this distinction. No build/test/guest execution or CI has run.


## Boot-probe target path correction (2026-12-21)

Update the documented boot-probe example to target `/path/to/recoil.dat`, the payload named by `recoil.lcf`, rather than the small `Recoil.exe` launcher. PE parsing does not depend on the extension. The installed recoil.dat may have been modified by RTPatch, so compare its hash to the cabinet payload before interpreting runtime results. Commit 8855d049cbb3b613cccdfdf682ffbb4c75181f7c updates the example.


## Callback trace import-thunk resolution (2026-12-21)

Commit fe143eaafd10cb1ea3f80d357ed751d13ff764c7 extends RECOIL_MFC_TRACE: at callback entry it recognizes `FF 25 [IAT]` import thunks and follows one IAT indirection, logging raw thunk address, IAT slot and resolved target/image. This prevents the MFC InitApplication thunk in Recoil.exe from being mislabeled as a Recoil-owned callback. Commit bfe6c510bbad69f56c83d2cd1118b8bcd7372b02 documents it. Not compiled or run.


## InitApplication dispatch thunk classification (2026-12-21)

Commit 5eb58d02b66f764e6a28c8f8c0955a469bdb7eff resolves the +0x8c InitApplication thunk at dispatch time as well as callback entry, logging raw thunk, IAT slot, resolved target and actual image. Commit 7134ea05257a99b5caa2b07d4af4be2e56aba5ca records this. Not compiled or run.


## Guest module path basename correction (2026-12-21)

Commit a4317c516d8a41dfcec837493ecb73145e009367 replaces hardcoded `C:\\Recoil\\Recoil.exe` with `C:\\Recoil\\<input basename>` and prints the guest module path. When probing installed `recoil.dat`, GetModuleFileNameA now reports `C:\\Recoil\\recoil.dat`. Directory remains synthetic/default and may need `--guest-path` if path-sensitive startup requires the exact install directory. Commit e6efec1e1ea0a6d570a9455385d640b6d4299130 documents this.


## Explicit guest module path option (2026-12-21)

Commits a1fc2249e0106b1eb0309b1794350e57cebe2aac (CLI) and 7f10a8f0bb8bbc59afb137f7342f67331fd8439c (probe) add `boot-probe --guest-path WINDOWS_PATH`. Default is `C:\\Recoil\\<payload basename>`; explicit path can model the installed payload location for GetModuleFileNameA/path-sensitive startup. Example (illustrative path only):

```fish
env RECOIL_MFC_TRACE=1 cargo run --release -- boot-probe /path/to/recoil.dat --guest-path 'Z:\\home\\user\\games\\Reco\\recoil.dat' --module MFC42.DLL=/path/to/mfc42.dll --max-steps 1000000
```

Commit 6afc1eb388d2c6134bd43a2aa7b669d8f16387a8 documents the option. Not compiled or executed.


## MFC42 DLL process attach is part of boot-probe (2026-12-21)

Current `probe_file` invokes every explicitly loaded native PE32 module's entrypoint with `(base, DLL_PROCESS_ATTACH, reserved)` before the primary payload entrypoint. Explicit startup dependencies get non-null process-startup reserved marker; optional messages.dll side-load gets null. A zero DllMain result aborts. Thus MFC42 CRT/DllMain/static initializer path is intended to execute before Recoil CRT; it is not merely mapped. Its imported calls use registered bootstrap providers or fail-closed traps. Source-level only, uncompiled/unexecuted. Commit 6576ead29eb65919525a8020f5a2707abc4431c documents this.


## Launcher RTPatch caveat

The small launcher references Patchw32.dll, RTPatchApply32@12 and a `patches\\*.%s` search before launching the configured `.dat` payload. No patch archive/file was found in the supplied Westwood tarball; this does not rule out updates in the user's installed directory or downloaded later. The base cabinet payload's vtable is authoritative only for that base file. Compare the installed recoil.dat hash when PC is available. Commit 7d12649869d606a030483bf7304b6d397a1622cb documents this.


## Guest CRT command line follows configured payload path (2026-12-21)

The --guest-path option previously updated the path returned by GetModuleFileNameA, but GuestMemory::new still initialized the CRT command-line buffer to C:\\Recoil\\Recoil.exe. This made a recoil.dat probe expose inconsistent executable paths to guest startup code.

Commits:
- 970e42c31ef17355c35f5a367d61bd5df5684776 adds Cpu::new_with_command_line, validates the command-line buffer bounds and embedded NULs, and passes the resolved guest module path from probe_file into guest CRT memory.
- c60c6ed7e7c8aa47eab149bc3af88fc8ebc01ca6 corrects the retained default Cpu::new path literal.

A regression test verifies the configured path bytes, trailing NUL, and _acmdln pointer. Existing Cpu::new callers retain the previous default for isolated fixtures.

**Validation status:** source and regression test are committed but not compiled or run in this environment (no cargo/rustc). No CI was triggered, per the no-CI-until-Jan-1 restriction. This fixes the executable-path mismatch only; it does not claim full CRT argument parsing or runtime startup success.


## Recovery: stale provider-address test accesses (2026-12-21)

The two accidental push-triggered Actions runs from the guest CRT command-line commits were inspected read-only:
- Run #314 / `970e42c31ef17355c35f5a367d61bd5df5684776` failed during `cargo test` compilation.
- Run #315 / `c60c6ed7e7c8aa47eab149bc3af88fc8ebc01ca6` failed at the same stage.

Both failures were caused by 12 stale `.0` field accesses in `runtime/src/dispatch.rs` tests. `GuestCallRegistry::target_address()` returns `Option<u32>`, not `Option<GuestFunctionAddress>`; `.unwrap()` already yields the `u32` expected by `invoke()`. No runtime/game failure was involved.

Commit `8e73de314ee26b087798ca8206990dbd0707356b` removes those 12 invalid `.0` accesses. A source re-read confirms zero remaining `target_address(...).unwrap().0` occurrences. Its commit message includes `[skip ci]`; the push produced no workflow run. This fix is not compiled or test-validated here.

**CI restriction remains active until 2027-01-01.** Do not trigger or retry Actions. The next allowed validation should run `cargo fmt --check`, `cargo test --all-targets`, and `cargo build --release` locally first, then use CI only after the restriction expires. Do not claim the guest CRT path fix or this compile repair is validated until then.


## Guest CRT command-line storage boundary hardened (2026-12-21)

A second source audit found that the configurable command line starts at `CRT_CMDLINE_GUEST_ADDRESS` (`0x7ffd_c100`) while the argv pointer table starts at `CRT_ARGV_GUEST_ADDRESS` (`0x7ffd_c300`). The earlier size check only guarded the end of the 0x1000-byte CRT region, so a command line longer than the 0x200-byte gap could overwrite the argv table and adjacent CRT state before reaching the region boundary.

Commit `7c2593b01eb4a1029a9daee2f49c8971ed520a13` now rejects a command line whose terminating NUL would overlap the argv table. The configured-path regression also verifies `_acmdln`, `argv[0]`, `argv[1] == NULL`, and the empty environment array. A new regression rejects a command line exactly as long as the available gap. The bound is exclusive: at most 511 command-line bytes fit before the argv table at `0x7ffd_c300`.

This is source-level reasoning and test coverage only. The test has not been compiled or run. The commit uses `[skip ci]`; no workflow run was created. Keep CI disabled until 2027-01-01.


## Retail MSVCRT __dllonexit empty-table initialization correction (2026-12-21)

A source audit found that the bootstrap `MSVCRT.dll!__dllonexit` provider rejected `*begin == 0`, although the bundled retail MSVCRT initializes an empty onexit table on the first registration.

Evidence:
- Supplied file: `REDIST/DIRECTX6/DIRECTX/MSVCRT.DLL`.
- SHA-256: `e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553`.
- PE32 image base: `0x78000000`.
- Export `__dllonexit`: ordinal 86, RVA `0x361a`, VA `0x7800361a`.
- Disassembly reads the begin pointer, obtains its allocation size, computes used bytes from end-begin, and grows the table when capacity is not greater than used. With both begin and end initially zero, the zero-capacity path requests a new allocation with a null old pointer, then stores the new begin/end pointers before appending the callback. This is the initial-table behavior missing from the previous provider.

Commit `edfb72cde2b1f7593fb3cad15757d48ae6f10e0c` updates `runtime/src/dispatch.rs`:
- Accepts the valid empty pair `begin == 0 && end == 0`.
- Allocates guest-owned callback storage before appending the first callback.
- Continues rejecting half-initialized pairs, invalid ranges, misaligned lengths, and used bytes beyond allocation capacity.
- Frees an old allocation only when a non-null old begin pointer exists.
- Adds two tests: first registration initializes a null table; malformed half-initialized pairs return zero without pointer mutation or allocation.

Validation status:
- Source was re-fetched from the branch after the commit and the implementation plus both regression tests were confirmed present.
- No `cargo fmt`, Rust compilation, tests, release build, retail guest execution, or CI was run. The commit message contains `[skip ci]`; the no-CI-until-2027-01-01 rule remains active.
- This is a narrow CRT provider correction, not proof that MFC42 DLL_PROCESS_ATTACH now completes. The next safe step is further static auditing of MFC42's exact onexit table globals/call arguments and the remaining pre-InitApplication path; local execution must wait until the user has the PC available.



## Startup instruction budget now spans DLL attach and EXE entrypoint (2026-12-21)

A source audit found that `boot-probe --max-steps N` was passed independently to each native DLL process-attach call and then passed again to the primary EXE execution loop. With one or more native modules, total guest instructions could therefore exceed the advertised probe budget.

Commit `50f03f3dcbf80e5f558c64a66a7312492072f216` changes `runtime/src/cpu.rs`:
- Adds `remaining_guest_steps(limit, executed)`, rejecting exhausted or exceeded budgets.
- Each DLL_PROCESS_ATTACH call receives only the remaining instruction budget.
- The primary EXE entrypoint receives only the budget remaining after all DLL attaches.
- Adds two unit tests for remaining-budget arithmetic and exhaustion.

This is a probe resource-boundary correction, not a guest startup result. Source re-read confirms the helper, both call sites, and tests. No Rust formatting, compilation, tests, release build, local guest execution, or CI was run. The commit uses `[skip ci]`; CI remains prohibited until 2027-01-01.



## Retail MSVCRT __dllonexit growth policy matched (2026-12-21)

A read-only disassembly of the exact supplied redistributable `REDIST/DIRECTX6/DIRECTX/MSVCRT.DLL` refines the prior empty-table fix:

- SHA-256: `e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553`.
- PE image base: `0x78000000`.
- `__dllonexit`: ordinal 86, RVA `0x361a`, VA `0x7800361a`.
- Retail code computes `used = *end - *begin`, obtains allocation capacity through the CRT allocation-size helper, and grows when capacity is not greater than used.
- Retail growth requests `capacity + 0x10` bytes through its reallocation helper. With both pointers null, the first table allocation is 16 bytes. After preserving the old callbacks, it updates begin/end and appends the new callback. The export uses plain `ret`, consistent with cdecl; the provider's three-argument cdecl registration is correct.

Commit `7579fea9c7db0af67f134d12f5902fa1047939ce` updates `runtime/src/dispatch.rs` to match the retail 16-byte growth policy instead of an 0x80-byte initial allocation and geometric doubling. The null-table test asserts the exact initial 0x10 capacity. The growth regression fills a 0x10-byte allocation with four callbacks, appends a fifth, and verifies growth to 0x20 with all old callbacks preserved. It retains guest-owned allocation/copy/free semantics; no host pointer enters guest memory.

Commit `c5ef9617b57c0b144061a184cc3c7c590d596bb9` records the disassembly and policy in `runtime/docs/RETAIL_RUNTIME_BUNDLE.md`.

Validation:
- Source was re-fetched after the source commit; the 0x10 increment and updated test assertions are present.
- No `cargo fmt`, compilation, tests, release build, retail guest execution, or CI was run. Both commits use `[skip ci]`.
- This narrows the CRT provider contract but does not prove MFC42 DLL_PROCESS_ATTACH completes or that Recoil's first application callback is reached.

Next static task: correlate the MFC42 CRT helper's actual `__dllonexit` call arguments and begin/end global storage against this exact provider contract, then finish the pre-InitApplication call-path audit. Do not claim MFC attach, callback entry, or boot without an executed guest trace.


## Retail MSVCRT onexit global storage cross-check (2026-12-21)

A second disassembly pass over the exact redistributable `REDIST/DIRECTX6/DIRECTX/MSVCRT.DLL` confirms the null-table startup state for the CRT's own process-global onexit table:

- `_onexit`: ordinal 386, RVA `0x3938`, VA `0x78003938`.
- Its body reads begin from `0x78040618`, end from `0x78040614`, calls the allocation-size helper for the begin pointer, then writes the callback at end and advances the end global.
- The PE `.data` section has VirtualSize `0x6760` and SizeOfRawData `0x4c00`. Both global addresses (RVAs `0x40614` and `0x40618`) are in the virtual zero-fill tail, so their initial mapped values are zero.
- `atexit` at RVA `0x22220` calls `_onexit` and translates the returned pointer into its success/failure result.

This independently corroborates that the exact retail CRT starts its process-global onexit table as a null begin/end pair. It supports the valid empty-pair handling in the `__dllonexit` provider, but does not identify MFC42's own per-DLL begin/end globals or prove which addresses its initializer wrappers pass.

The evidence is recorded in `runtime/docs/RETAIL_RUNTIME_BUNDLE.md` (commit `28d2c501345d996ed070ad6adaa548ea427b9f6b`).

Next static task remains: identify the MFC42 per-DLL onexit begin/end global addresses and verify the actual three stack arguments at each `__dllonexit` callsite. If the cabinet extraction metadata cannot be decoded safely in this environment, keep the exact MFC callsite question open rather than guessing. No Rust build/test, guest execution, or CI was run.


## Exact retail MFC42 __dllonexit arguments and preallocated table resolved (2026-12-21)

The MFC42 member was extracted from the supplied InstallShield `data1.cab` using the cabinet's version-0 descriptor layout and chunked raw-DEFLATE format. Exact member identity:
- File descriptor index 160; expanded size `0xe5910`; compressed size `0x75d17`; data offset `0x266a10e`; 92 chunks.
- SHA-256 `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- PE image base `0x5f400000`; entrypoint `0x5f406c92`; SizeOfImage `0xed000`.

Exact MFC42 disassembly findings:
1. CRT attach helper `0x5f406f4b`, process-attach branch at `0x5f406f8b), calls the MSVCRT `malloc` IAT slot `0x5f4cf148` with size `0x80`.
2. It stores the returned table base at `0x5f4cefd8`, writes a zero first slot, then stores the same base at `0x5f4cefd4`. Therefore `0x5f4cefd8` is the begin-pointer global and `0x5f4cefd4` is the end/next-free pointer global; initially both point to the 0x80-byte allocation.
3. It calls MFC's `_initterm` wrapper `0x5f407709` with range `0x5f4c8000..0x5f4c8100`.
4. Registration wrapper `0x5f407738` reads callback from `[esp+4]`, pushes `0x5f4cefd4`, then `0x5f4cefd8`, then callback, and calls `0x5f40775d`, a thunk to IAT slot `0x5f4cf018` (`MSVCRT.dll!__dllonexit`).
5. Cdecl argument order is exactly: arg1 callback, arg2 `&0x5f4cefd8` (begin pointer), arg3 `&0x5f4cefd4` (end pointer).
6. Both globals are inside MFC42's writable `.data` virtual zero-fill tail (section VA `0xc8000`, VirtualSize `0x6fdc`, raw size `0x3e00`; global RVAs `0x8efd8` and `0x8efd4`).

Important correction to the prior hypothesis: **MFC42's actual process-attach path does not begin with a null onexit pair.** It explicitly allocates 0x80 bytes and sets begin=end before running the 63-entry initializer table. The empty-pair provider case remains correct and useful for other CRT users; MSVCRT's own process-global `_onexit` begin/end globals are confirmed zero-filled. MFC's normal registration path uses the preallocated 0x80-byte table, then the retail +0x10 growth rule if full.

A targeted regression models the exact MFC sequence through the providers: `malloc(0x80)`, set begin/end to the returned base, call `__dllonexit(callback, &begin, &end)`, and assert no reallocation, callback storage, and end advancement. Source commits:
- `c94d36ec23bb422169a27697abdac20262b905c1` — add the MFC-style provider regression.
- `3febcd4780404ed3d20a4f04f2271683024eba6f` — keep one `CrtState` across malloc and registration in the regression.
- `95aecdb57b2af2ddbe4440f5169fc3f472f2b036` — record exact MFC onexit evidence in `runtime/docs/RETAIL_RUNTIME_BUNDLE.md`.

This resolves the static MFC per-DLL onexit globals and call argument order. It does not prove the actual DllMain path executes or that all 63 initializer callbacks complete. No Rust formatting, compilation, tests, guest execution, or CI was run. CI remains stopped.

Next: continue static audit of the MFC DllMain/CRT attach path before AfxWinMain, including the exact post-`_initterm` return path and all required providers. Then, when local machine access is available, run the controlled guest trace with `RECOIL_API_TRACE=1` and `RECOIL_MFC_TRACE=1`; no first Recoil callback or boot claim until observed.


## Exact MFC42 DllMain post-CRT attach path audited (2026-12-21)

The exact MFC42 binary extracted from `data1.cab` was disassembled beyond its CRT helper. PE entrypoint is `0x5f406c92). For `DLL_PROCESS_ATTACH` (reason 1), static control flow is:
1. Optional callback at global `0x5f4cbc50` if non-null.
2. CRT attach helper `0x5f406f4b`: allocate the 0x80-byte per-DLL onexit table, run `_initterm(0x5f4c8000, 0x5f4c8100)` (63 non-null entries), increment attach count.
3. MFC module initializer `0x5f4070c0).
4. Return success if the preceding calls succeed.

MFC module initializer `0x5f4070c0` statically calls these setup paths:
- `0x5f407603`: `TlsAlloc` via IAT `0x5f4cf200`, stores TLS index, then `InitializeCriticalSection` via `0x5f4cf1fc`.
- `0x5f406e22`: `LocalAlloc(0x40, size)` via IAT `0x5f4cf1f8`; `0x40` is `LMEM_ZEROINIT`. First thread-state allocation from `0x5f408679` is `0x1090` bytes.
- `TlsGetValue` / `TlsSetValue`, `GetModuleFileNameA`, `_mbsrchr`, `_strdup`, critical-section helpers, `lstrcatA`, and `lstrcpyA` are used to build thread/module state.
- `SetErrorMode(0)`, then `SetErrorMode(previous | 0x8001)`.
- `GetSystemDirectoryA` plus `lstrcatA("\\MFC42")`, `lstrcatA("LOC")`, and `lstrcatA(".DLL")` construct `C:\\Windows\\System32\\MFC42LOC.DLL`; `LoadLibraryA` result is stored, with no failure branch on a zero handle. MFC42LOC is optional.
- `SetWindowsHookExA(-1, 0x5f402d34, 0, GetCurrentThreadId())` is called via IAT `0x5f4cf55c`. The current provider only records the hook and returns a synthetic handle; callback delivery is not implemented. That limitation does not by itself block DllMain return, but later message-driven hook behavior remains unsupported.
- `0x5f408517` walks an extension-module list. The fresh thread-state constructor `0x5f4086c5` zeros `[thread_state+0x2c]`, so the initial list is empty unless another path populated it first.

The provider inventory test `mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers` was expanded to explicitly check `LocalAlloc`, `LocalFree`, `EnterCriticalSection`, and `DeleteCriticalSection` in addition to the existing MFC startup providers. Commit `231d4ce2a63ac4182ae261a6e68c7a9fe7401b5e`.

Detailed findings are in `runtime/docs/RETAIL_RUNTIME_BUNDLE.md`, commit `f97b60cba98e1a3280f4b1cb5d706b61bdb967e2`.

This is a static path audit only. No Rust formatting, compilation, tests, DllMain guest execution, MFC InitApplication, or Recoil callback was performed. The hook provider remains synthetic; do not claim callback delivery. The next live milestone remains MFC DllMain return followed by MFC `InitApplication`, then Recoil `InitInstance`.



## Correction: software-payload purecall prediction was an intermediate-vtable false positive

The complete constructor 0x0042dfa0 calls 0x00442c70, which temporarily installs vtable 0x004d2020, but the complete constructor writes final vtable 0x004d09e0 at 0x0042e043. Final +0x58 is 0x0042e520 (actual InitInstance); final +0xb8 is 0x0042e110. Function 0x004429d0 is a helper called from InitInstance at 0x0042e5e6, not the first app callback. Its call at 0x004429dc resolves to 0x0042e110. The old 0x004c62f0 purecall target belongs to the intermediate vtable and is not the final software-app path.
## Recoil app object identity traced through MFC AfxWinMain (2026-12-21)

1. CRT initializer 0x0042de20 -> 0x0042de30 sets ECX=0x004f3ca8 and enters complete constructor 0x0042dfa0.
2. Inner constructor 0x00442c70 calls MFC ordinal 561 / CWinApp base constructor at 0x5f408201, which stores this at [thread-state wrapper+4] and temporarily installs 0x004d2020.
3. The complete constructor builds embedded members and writes final vtable 0x004d09e0 at 0x0042e043.
4. Recoil WinMain wrapper 0x004c81c0 calls MFC ordinal 1576 / AfxWinMain at 0x5f408743. AfxWinMain retrieves the app pointer from [wrapper+4] and dispatches +0x8c, +0x58, +0x5c.
5. Final app vtable slots are +0x8c=0x004c5cfc, +0x58=0x0042e520, +0x5c=0x00442d00, +0xb8=0x0042e110.
6. Actual InitInstance 0x0042e520 calls helper 0x004429d0; at helper callsite 0x004429dc, slot +0xb8 resolves to 0x0042e110.

The previous software-payload purecall prediction is superseded. It inspected intermediate vtable 0x004d2020 and missed the final write of 0x004d09e0 at 0x0042e043.
## InitInstance helper trace captures the final app vtable (2026-12-21)

Commit 3187a0d92fca79d05fbd00ffd8f96a4bfdf4705f extends RECOIL_MFC_TRACE at 0x004429dc and 0x00442a2c. It logs ECX, EAX, [ECX], slot +0xb8, and any purecall IAT slot/target.

Expected static values at the software payload helper callsite 0x004429dc: object 0x004f3ca8; EAX and [object] vtable 0x004d09e0; slot target 0x0042e110; no purecall IAT slot (iat_slot=0, iat_target=0). AfxWinMain's dynamic callback trace should report InitInstance at 0x0042e520. These are static expectations only; the trace has not been executed.


## Recoil InitInstance direct imports: ExitProcess and UnregisterClassA added (2026-12-21)

Static disassembly of final software-payload InitInstance 0x0042e520 through 0x0042e990 found direct IAT calls:
- USER32: LoadIconA 0x004cc668, LoadCursorA 0x004cc60c, UnregisterClassA 0x004cc638.
- GDI32: CreateSolidBrush 0x004cc068.
- MSVCRT: sprintf 0x004cc5c4.
- KERNEL32: OutputDebugStringA 0x004cc0b4, GetLastError 0x004cc0dc, FormatMessageA 0x004cc0f4, LocalFree 0x004cc0fc, ExitProcess 0x004cc0ec.

The successful InitInstance path branches around ExitProcess; it is a fatal initialization-error path. UnregisterClassA is used by Recoil cleanup/ExitInstance at 0x0042e930.

Commits:
- 51a41e4de40f894cf135cc4fd5c141a11c2025f adds KERNEL32 ExitProcess as a fail-closed GuestProcessExit error (never exits the host) and USER32 UnregisterClassA with string/atom lookup, HINSTANCE validation, live-window protection, and class removal.
- 57c793c22de9be85a0b8e15646ff7a219019152e corrects the NUL-terminated class-name test fixture and keeps one CRT state in the ExitProcess test.

Tests added: Recoil InitInstance provider inventory, UnregisterClassA live-window/refusal and removal behavior, and ExitProcess guest-code reporting. Source was re-fetched and inspected, but no Rust formatting, compilation, tests, guest execution, or CI was run.


## Current continuation checkpoint — 2026-12-21 (supersedes older startup/CI notes)

Repository: JaspreetSingh199/reco-recomp, branch runtime/v0-bootstrap. Never touch main. User has explicitly stopped CI because GitHub minutes are unavailable. Do not trigger, retry, or request Actions. Keep [skip ci] on any necessary remote commits. Historical "check CI" notes above are superseded by this current rule.

### Correct current Recoil startup path

- Global app object: **0x004f3ca8**.
- CRT global initializer: **0x0042de20 -> 0x0042de30 -> 0x0042dfa0**.
- Complete constructor wrapper 0x0042dfa0 calls inner constructor 0x00442c70, constructs embedded members, then writes final app vtable **0x004d09e0** at **0x0042e043**. 0x004d2020 is only an intermediate construction vtable.
- MFC base constructor stores the app pointer in the current thread-state wrapper at [wrapper+4].
- MFC AfxWinMain: ordinal 1576 / **0x5f408743**. It retrieves the same app pointer and dispatches InitApplication **0x004c5cfc**, Recoil InitInstance **0x0042e520**, then Recoil Run **0x00442d00**.
- Actual first Recoil-owned callback is **0x0042e520**, not 0x004429d0. The latter is a helper called from InitInstance at **0x0042e5e6**.
- Final app vtable 0x004d09e0 has +0xb8 = **0x0042e110**. The helper callsite 0x004429dc therefore calls a real Recoil method; the prior purecall prediction from intermediate vtable 0x004d2020 is false for the software payload.
- 0x0042e110 allocates a 0x230-byte object and calls 0x00430250, which installs vtable 0x004d1140 on that object.
- InitInstance starts with single-instance guard 0x0042e990, then class/resource and manager initialization. It links the embedded child object at 0x004f3e48 into the manager at manager+0xc4.

### MFC42 and provider work in this continuation

- Exact retail MFC42 __dllonexit globals and call arguments are mapped: begin global 0x5f4cefd8, end global 0x5f4cefd4; MFC CRT attach allocates 0x80 bytes before _initterm.
- Exact MFC42 DllMain path is statically audited: CRT attach, 63-entry initializer table, TLS/thread-state setup, LocalAlloc(0x40,...), optional MFC42LOC load, optional CTL3D32 load through ordinal 2621, and synthetic SetWindowsHookExA registration. Hook callback delivery remains unsupported.
- Added MFC-style malloc(0x80) + __dllonexit regression, and provider inventory coverage for LocalAlloc/LocalFree and critical-section APIs.
- Added explicit KERNEL32 ExitProcess provider that fails closed with guest exit code without terminating host, and USER32 UnregisterClassA provider with atom/name lookup, HINSTANCE check, live-window guard, and class removal. Added provider inventory and behavior tests.
- Expanded trace at 0x004429dc to log ECX, EAX vtable, independently read [ECX], slot target and purecall IAT target; event label is RECOIL_APP_VCALL.

### Validation truth

- All recent remote commits use [skip ci]; CI has not been triggered by this continuation.
- No Rust formatting, compilation, unit tests, release build, or retail guest execution was run. The current container lacks the Rust toolchain. Do not imply tests passed.
- No MFC DllMain completion, MFC InitApplication execution, Recoil InitInstance entry, or boot success has been observed.
- The first live trace must verify object 0x004f3ca8, final vtable 0x004d09e0, AfxWinMain callback target 0x0042e520, and helper target 0x0042e110. No boot claim until executed.

## Latest CPU correction — MFC42 operand-size decode and control-flow instrumentation (2026-12-21)

**Runtime code checkpoint:** `dc4b8c991db9caa507fe90281abe835460ad3704` (short `dc4b8c9`), pushed after the prior `bf2ace8` checkpoint. The handoff update itself is commit `8ef85499a3c6f983b0b1acc4d75a0105d7bec43b` (short `8ef8549`). A later documentation-only correction moved the remote branch head to `1735e12ec23185cea8d221f73c6777e5ffda01bf` (short `1735e12`), the branch head at the time of this audit. Commit message: `runtime: fix 16-bit C7 immediate decode [skip ci]`.

### What the preceding live trace established

The user's release probe on the prior source reached this failure:

```text
guest data read failed: EIP=0x5f4081d8, address=0xbec00004, width=0x2
```

The exact retail MFC42.DLL was recovered from the supplied `data1.cab`, with SHA-256:

`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

Its disassembly around the failure site is:

```asm
5f4081cc: 66 c7 05 48 de 4c 5f 0a 00    movw $0xa, 0x5f4cde48
5f4081d5: c7 05 50 de 4c 5f 04 00 02 80 movl $0x80020004, 0x5f4cde50
5f4081df: c3                            retl
```

The first instruction is `MOV r/m16, imm16` (`66 C7 /0`). The interpreter's C7 /0 implementation previously always fetched a 32-bit immediate, wrote 32 bits, and advanced EIP by four immediate bytes. That incorrectly consumed the beginning of the next instruction and desynchronized execution. The reported EIP `0x5f4081d8` was therefore a decode-boundary symptom, not evidence that the game legitimately dereferenced `0xbec00004`. Do not map or synthesize that address.

### Changes in dc4b8c9

In `runtime/src/cpu.rs`:

- C7 /0 now honors the operand-size override. With prefix `0x66`, it fetches a 16-bit immediate, writes through `write_rm16`, and advances EIP by two immediate bytes. Without the prefix, the existing 32-bit path remains.
- Added regression coverage for:
  - `66 C7 05 <addr32> 0A 00` absolute word store.
  - The exact MFC42 word-store followed by the next dword-store and RET, ensuring the next instruction remains aligned.
  - Register-form `66 C7 C0 34 12`, preserving the upper half of EAX.
- Added opt-in `RECOIL_CF_TRACE=1` instrumentation for relative CALL/JMP, indirect CALL/JMP, RET/RET imm, pending guest calls and pending guest returns. Trace lines include transfer kind, source instruction, destination, ESP before/after, target and return address.
- Expanded unmapped guest-read diagnostics to include ESP, EBP and all general registers, in addition to EIP/address/width.

The regression tests are present in source. **They have not yet been run locally in the evidence available at this checkpoint.** The commit message and code describe the intended fix; do not claim the full retail startup probe is fixed until the user executes it.

### Immediate next validation — do not use CI

From `~/Desktop/HW/reco-recomp`:

```fish
git status --short --branch
git log -3 --oneline --decorate
cd runtime
cargo fmt --check
cargo test
cargo build --release

set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_MFC_TRACE 1
set -lx RECOIL_CF_TRACE 1
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 2000000 --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" 2>&1 | tee /tmp/recoil-startup-trace.log
```

Review the resulting trace in this order:

1. Confirm execution passes the MFC42 word store at `0x5f4081cc` and the following dword store at `0x5f4081d5` without EIP entering an instruction's immediate/displacement bytes.
2. Confirm the old `EIP=0x5f4081d8 / address=0xbec00004` failure is gone. If another fault occurs, use the new register snapshot and the last `CF_TRANSFER` line to identify the actual preceding control transfer; do not patch around an unexplained address.
3. Determine whether MFC42 process attach completes and returns successfully.
4. Then verify MFC `InitApplication` at `0x5f40882f`, AfxWinMain at `0x5f408743`, and the first Recoil-owned callback at `0x0042e520`. The expected app object is `0x004f3ca8`, final vtable `0x004d09e0`, and the +0xb8 helper target `0x0042e110`; these remain static expectations until logged live.
5. Do not call this a game boot or claim InitInstance/Run success unless those callbacks actually execute.

### Repository and operating constraints

- Never touch `main`; do not trigger/retry GitHub Actions. CI minutes are unavailable. Keep `[skip ci]` on any required commit.
- The user's local branch previously contained rustfmt commit `1ed15b8` and a merge of the diagnostic commit, while remote was still at `bf2ace8`. The user has now pushed the later commit `dc4b8c9`; reconcile local status carefully before any pull/push. Do not reset, rebase, force-push, or discard local work.
- Preserve the existing stash `stash@{0}: On runtime/v0-bootstrap: pre-sync rustfmt-only changes`. Do not manipulate it.
- Retail executable, MFC DLL, CAB/ISO, assets, saves, registry exports and Wine prefix remain read-only. Do not spend DeepSeek budget without approval.
- User runs Rust locally and shares results; the assistant environment does not have the user's active checkout/toolchain.



## MFC initializer tail and first application callback clarified (2026-12-21)

A fresh read-only disassembly of the exact MFC42 member from the supplied `data1.cab` (SHA-256 `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`) and the uploaded retail `Recoil.exe` confirms the next path after the previous MFC42 decode failure.

### Final three MFC `_initterm` entries

The MFC initializer table is `0x5f4c8000..0x5f4c8100` and contains 63 non-null callbacks. Its final three entries are:

| Table slot | Callback | Verified behavior |
|---|---:|---|
| `0x5f4c80f4` | `0x5f4081cc` | `66 C7 /0` writes word `0x000a` to `0x5f4cde48`; following 32-bit C7 writes `0x80020004` to `0x5f4cde50`; RET. |
| `0x5f4c80f8` | `0x5f4081e0` | A second `66 C7 /0` writes word `0x0001` to `0x5f4cde38`; RET. |
| `0x5f4c80fc` | `0x5f4081ea` | Calls `0x5f4081f4`, then jumps to `0x5f40834f`. The helper calls MFC `CWinApp` constructor `0x5f408201` with `this=0x5f4ceef0`; the continuation registers destructor callback `0x5f413467` through MFC wrapper `0x5f407723` / MSVCRT `__dllonexit`. |

The C7 correction in `dc4b8c9` therefore covers two adjacent 16-bit immediate stores in the last two initializer callbacks, not only the original failing store. The existing MFC-style `malloc(0x80)` + `__dllonexit` regression covers the final callback's destructor-registration contract. This remains static evidence; the callbacks have not been observed executing after the fix.

### MFC CWinApp constructor provider inventory

MFC `CWinApp` constructor `0x5f408201` is ordinal #561. Its helper path calls these imported APIs:

- `KERNEL32!GetCurrentThread`, IAT `0x5f4cf2a4`, callsite `0x5f408246`.
- `KERNEL32!GetCurrentThreadId`, IAT `0x5f4cf240`, callsite `0x5f40824f`.
- `USER32!GetCursorPos`, IAT `0x5f4cf688`, callsite `0x5f408339`.

The current runtime has explicit providers for all three. `GetCursorPos` is registered as `InternalProvider::UserGetCursorPos` at guest trampoline `0x7ffe0134`, stdcall with one argument. The provider writes an eight-byte zero POINT and returns zero. The inspected MFC constructor does not test the BOOL return; it proceeds after the call. Do not change this provider based only on this path.

**Test coverage gap:** `mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers` in `runtime/src/dispatch.rs` includes `GetCurrentThread` and `GetCurrentThreadId`, but does not include `USER32!GetCursorPos`, despite the MFC CWinApp constructor calling it during the final `_initterm` callback. Add `("USER32.dll", "GetCursorPos", InternalProvider::UserGetCursorPos)` to that expected-provider list. This is a test-only inventory correction; the provider already exists. No implementation change is indicated by the static evidence.

### Exact MFC InitApplication dispatch

The Recoil final app vtable at `0x004d09e0` has slot +0x8c = `0x004c5cfc`. That address is a six-byte import thunk:

```asm
004c5cfc: ff 25 20 c2 4c 00    jmp dword ptr [0x004cc220]
```

The IAT slot `0x004cc220` is MFC42 ordinal #3922. In the exact retail MFC42 export table, ordinal #3922 resolves to RVA `0x882f`, VA `0x5f40882f`. This is the MFC `CWinApp::InitApplication` implementation called by AfxWinMain at `0x5f40876d`; it is not a Recoil-owned implementation in the EXE. The first Recoil-owned application callback remains `InitInstance` at `0x0042e520` (vtable +0x58).

The MFC `InitApplication` body at `0x5f40882f`:

1. Reads `0x5f4cdc00`, which lies in MFC42 `.data` virtual zero-fill (section VirtualSize `0x6fdc`, raw size `0x3e00`; RVA `0xcdc00` is beyond the raw-data extent). Its mapped initial value is therefore zero.
2. Reads `[this+0x84]`. MFC `CWinApp` constructor `0x5f408201` explicitly zeroes this field at `0x5f40827f`. The Recoil constructor invokes that base constructor through thunk `0x004c5e64` (MFC ordinal #561) and does not overwrite +0x84 in the inspected constructor path.
3. With both values zero, clears MFC global `0x5f4c9438` and returns `EAX=1` at `0x5f408862..0x5f408865`.

Thus the statically expected path is: AfxWinMain `0x5f408743` -> Recoil vtable thunk `0x004c5cfc` -> MFC body `0x5f40882f` -> return to `0x5f408773` with TRUE -> dispatch Recoil `InitInstance` at `0x0042e520`. The default InitApplication body has no external import calls on this path. Do not add a fake Recoil InitApplication implementation or API provider to make it pass.

The existing MFC trace resolves the one-hop thunk and reports `resolved=0x5f40882f`; the control-flow trace should independently show the indirect jump from `0x004c5cfc` to `0x5f40882f`. A callback-return event at `0x5f408773` with EAX=1 is the useful live confirmation before expecting the `InitInstance` dispatch at `0x5f40877b`.

### Next research/implementation checkpoint

- First validate the C7 fix locally; do not use CI.
- Confirm the two final MFC word-store callbacks complete, followed by the CWinApp constructor/destructor registration callback.
- Add the missing `GetCursorPos` entry to the MFC startup provider-inventory regression (provider already registered).
- Then verify live MFC InitApplication return and Recoil InitInstance entry. No game-boot claim until InitInstance and Run are actually observed.


## Exact retail MSVCRT _EH_prolog semantics and next predicted blocker (2026-12-21)

A read-only disassembly of the exact REDIST/DIRECTX6/DIRECTX/MSVCRT.DLL supplied in REDIST.tar.gz establishes that the current CrtEhProlog provider is not semantically sufficient for the next MFC initializer callback.

Exact binary:
- SHA-256: e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553.
- PE image base: 0x78000000.
- Export _EH_prolog: ordinal #67, RVA 0x1000, VA 0x78001000.

Retail x86 implementation:

~~~asm
78001000: 6a ff                push -1
78001002: 50                   push eax
78001003: 64 a1 00 00 00 00    mov eax, fs:[0]
78001009: 50                   push eax
7800100a: 8b 44 24 0c          mov eax, [esp+0xc]
7800100e: 64 89 25 00 00 00 00 mov fs:[0], esp
78001015: 89 6c 24 0c          mov [esp+0xc], ebp
78001019: 8d 6c 24 0c          lea ebp, [esp+0xc]
7800101d: 50                   push eax
7800101e: c3                   ret
~~~

This is a compiler-generated nonstandard prologue helper. EAX carries the exception-handler address. The helper:
1. Pushes the SEH sentinel 0xffffffff and handler address.
2. Pushes the previous FS:[0] chain head.
3. Installs the new stack record at FS:[0].
4. Saves the previous EBP in the helper return-address slot and establishes EBP at that slot.
5. Returns to the instruction after CALL while leaving the 12-byte SEH record on the stack.

The current runtime source has:
- InternalProvider::CrtEhProlog => Ok(ProviderReturn::Void) — a no-op.
- _EH_prolog registered as a zero-argument CRT provider at guest trampoline 0x7ffe007c.
- CpuState::at_entrypoint initializes EBP to zero.
- call_guest_stdcall preserves the original CPU state, pushes the DLL entrypoint arguments/return address, and does not establish EBP before executing DLL_PROCESS_ATTACH.
- No CPU-side special handling for CrtEhProlog was found.

### Why this is the next likely failure

The final MFC _initterm callback at 0x5f4081ea calls 0x5f4081f4, which invokes MFC CWinApp constructor 0x5f408201 with this=0x5f4ceef0. At 0x5f408206, that constructor calls the MFC import thunk 0x5f40107d, which jumps through IAT 0x5f4cf06c to MSVCRT.dll!_EH_prolog.

Immediately after the helper call, the constructor pushes ECX/EBX/ESI/EDI and executes mov [ebp-0x10], esi at 0x5f408211. With the current no-op provider and the DLL attach CPU's initial EBP still zero, this address calculation is 0xfffffff0, outside the guest stack and mapped images. This is a strong static prediction, not a failure observed after the C7 fix. The preceding live trace stopped earlier at 0x5f4081d8, before this callback.

### Recommended implementation contract for OpenCode

Do not keep _EH_prolog as a generic no-op provider if MFC is expected to execute with the synthetic MSVCRT provider.

Preferred minimal implementation: handle _EH_prolog as a CPU-level special helper with the exact retail effects. At entry, after CALL has pushed the return address:
- Read the old SEH head from guest FS:[0].
- Push 0xffffffff, then the handler currently in EAX, then the old SEH head.
- Write the new ESP to FS:[0].
- Save old EBP at [ESP+0x0c].
- Set EBP to ESP+0x0c.
- Return to the original call return address, leaving the three dwords of SEH registration record on the stack.
- Match the retail helper's resulting EAX (the call return address).
- Enforce guest stack and TEB bounds; never use host pointers.

Alternative: explicitly map the exact retail MSVCRT.DLL as a native guest module and execute its real export. That is a larger integration path and requires checking its dependency imports and native-module binding precedence. Do not silently assume that adding MSVCRT as a module is collision-free or fully supported.

### Required regression tests

1. Exercise _EH_prolog with known EAX handler, ESP, EBP, return address, and initial FS:[0]. Assert the resulting EIP, EAX, ESP, EBP, and exact SEH stack layout.
2. Exercise a matching epilogue that restores FS:[0] from [EBP-0x0c], executes the frame teardown, and verifies the original EBP/ESP/SEH head are restored.
3. Add a focused MFC constructor-prologue fixture or equivalent CPU-level test proving the first EBP-relative local store lands in guest stack RAM rather than 0xfffffff0.
4. Extend mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers to cover both existing provider registrations used by the audited CWinApp constructor:
   - MSVCRT.dll!_EH_prolog -> InternalProvider::CrtEhProlog (or its explicitly documented CPU special-helper registration).
   - USER32.dll!GetCursorPos -> InternalProvider::UserGetCursorPos.

The inventory test currently checks GetCurrentThread and GetCurrentThreadId but omits GetCursorPos; it also omits _EH_prolog. Both providers are registered, so these are coverage gaps. The important functional correction is the missing _EH_prolog state transition, not merely adding its name to the test.

### Validation boundaries

- Static analysis only; no post-C7 retail guest execution was run.
- No Rust format, build, or unit tests were run in this environment.
- CI remains disabled.
- Do not call this the observed next failure until a local probe reaches the final _initterm callback and confirms the predicted state/fault.

## Agent A/B continuation — post-DeepSeek _EH_prolog review (2026-12-21)

Repository: `JaspreetSingh199/reco-recomp`, branch `runtime/v0-bootstrap`.
Reviewed head: `00424912f81d66f36d31a7e80bb36964e9691332`.
Reviewed commit message: `runtime: fix EH prolog EAX and virtual allocation state [skip ci]`.
The branch head is still this commit at the time of this handoff update.

### Attribution and evidence boundary

The user identified this as the latest DeepSeek-produced commit. GitHub metadata records the repository owner as author and committer; GitHub does not independently identify which AI system authored the changes. Treat DeepSeek as user-provided attribution, not verified Git metadata.

### Agent A — exact _EH_prolog CPU semantics

Reviewed `runtime/src/cpu.rs::exec_eh_prolog`, its dispatch interception, and the new regression tests against the exact retail MSVCRT assembly documented above.

**Correction to the immediately preceding ChatGPT review:** the apparent normal-call test stack mismatch is not a defect. The test's `entry_esp` is captured before the guest CALL instruction is intercepted. For a normal CALL, `exec_eh_prolog` models the CALL-pushed return address at `s0 = entry_esp - 4`; final ESP is `s0 - 12 = entry_esp - 16`, and final EBP is `s0 = entry_esp - 4`. Those are exactly the normal-call test expectations. For the import-thunk tail-jump case, entry ESP already points at the caller's return address; final ESP is `entry_esp - 12`, EBP is `entry_esp`. The tail-jump test expectations are also correct.

The final retail frame layout, expressed relative to final EBP (= S0), is:
- `[EBP-0x0c]`: previous FS:[0] chain head.
- `[EBP-0x08]`: exception handler originally supplied in EAX.
- `[EBP-0x04]`: `0xffffffff` sentinel.
- `[EBP]`: previous EBP.

The helper returns with EAX = original return address, EIP = original return address, and ESP = EBP - 0x0c. The epilogue fixture reads `[EBP-0x0c]`, restores FS:[0], sets ESP=EBP, pops old EBP, then returns. This matches the documented retail byte sequence.

Current tests cover normal CALL, import-thunk tail jump, stack-boundary rejection without mutation, epilogue restoration, and 64 KiB heap alignment. The normal-call and tail-jump stack expectations are consistent with the dispatch interception model.

**Validation remains outstanding:** no local rustfmt, compilation, unit tests, release build, or retail guest probe has been run for commit `00424912`. Do not report these tests as passing merely because they exist in source.

Agent A next tasks:
1. Independently compare every state mutation and stack bound in `exec_eh_prolog` with the exact retail instructions, including failure atomicity and FS-base/TEB bounds.
2. Check whether a CALL through the import thunk and a direct provider call have any additional return-address/stack differences not represented by the current fixtures.
3. Do not rewrite correct test offsets. If a concrete defect is found, provide a minimal patch and a regression test with a derivation from the retail instruction sequence.
4. No CI. No changes to `main`.

### Agent B — MFC attach dependency audit

Re-fetched and checked `runtime/src/dispatch.rs` at the same branch head.

The test `mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers` now includes both previously identified coverage gaps:
- `MSVCRT.dll!_EH_prolog` -> `InternalProvider::CrtEhProlog`.
- `USER32.dll!GetCursorPos` -> `InternalProvider::UserGetCursorPos`.

Both providers are registered. The `GetCursorPos` provider writes a zero POINT and returns FALSE; the statically audited MFC CWinApp constructor does not branch on its BOOL result. Do not change its behavior without new retail evidence.

The next static audit should continue from exact MFC42 CWinApp constructor `0x5f408201` and its helper/callers:
1. Enumerate every direct and indirect call/import on the path through the constructor return.
2. Verify provider identity, calling convention, argument count, return semantics, guest-memory effects, and any thread/TLS state touched.
3. Follow the final MFC initializer callback at `0x5f4081ea` through destructor registration using `__dllonexit`.
4. Continue the DllMain return path into MFC `InitApplication` at `0x5f40882f`, then the AfxWinMain dispatch to Recoil `InitInstance` at `0x0042e520`.
5. Distinguish statically proven control flow from live execution. Do not claim the callback ran until a local trace proves it.

### Parallel handoff briefs for DeepSeek / OpenCode

**A — CPU/SEH correctness review**
```text
Review commit 00424912f81d66f36d31a7e80bb36964e9691332 on runtime/v0-bootstrap.
Focus only on runtime/src/cpu.rs exec_eh_prolog and its tests.
Use the exact retail MSVCRT.DLL _EH_prolog bytes and derive stack addresses instruction by instruction.
The CALL-interception fixture captures entry_esp before CALL; the normal path models the pushed return address at entry_esp-4. The tail-jump path enters with ESP already pointing at the caller return address.
Do not assume the normal and tail-jump expected offsets should be identical.
Find concrete semantic, bounds, or atomicity defects only. If none, report none.
Do not run CI, touch main, modify retail inputs, or claim tests passed without execution.
Return findings with file/line, exact state derivation, and minimal regression-test proposal.
```

**B — MFC startup provider audit**
```text
Review runtime/v0-bootstrap at 00424912f81d66f36d31a7e80bb36964e9691332.
Continue the exact retail MFC42 DLL_PROCESS_ATTACH audit from CWinApp constructor 0x5f408201 through the final _initterm callback, __dllonexit registration, DllMain return, MFC InitApplication 0x5f40882f, and AfxWinMain.
Cross-check each actual import/call against runtime/src/dispatch.rs registration and provider behavior.
The provider inventory already includes MSVCRT!_EH_prolog and USER32!GetCursorPos.
Do not invent APIs or add providers from generic MFC expectations; only use exact retail callsites.
Separate static findings from live execution evidence.
No CI, no main, no retail/Wine-prefix writes, no DeepSeek API spending without explicit approval.
Return a concise dependency table and the single next missing provider/semantic issue, if any.
```

### Current shared constraints and next gate

- Keep work on `runtime/v0-bootstrap`; never touch `main`.
- GitHub Actions/CI are disabled due to the user's budget constraint. Do not trigger or retry them. Keep `[skip ci]` on any remote commit.
- Do not reset, rebase, force-push, discard local work, or manipulate the existing stash.
- Retail executable, MFC/MSVCRT DLLs, CAB/ISO, game assets, saves, registry exports, and Wine prefix remain read-only.
- Do not spend DeepSeek budget without explicit approval.
- The next validation gate is local `cargo fmt --check`, `cargo test`, and `cargo build --release`, followed by the controlled retail startup probe. The tests in `00424912` are source-level additions, not yet verified runtime results.
- No MFC DllMain completion, MFC InitApplication execution, Recoil InitInstance entry, or Recoil Run success has been newly observed in this continuation.

## VirtualFree semantics audit — MEM_DECOMMIT range correction (2026-12-21)

**Current runtime commit:** `9c799ae42b71653813ac974cdae8018f4b11d673` (short `9c799ae`), followed by README-only commit `a231b52f5fc4a82ec669e5e8b3bdb0d4d2c31b1c` (short `a231b52`). Current branch head after those commits: `a231b52f5fc4a82ec669e5e8b3bdb0d4d2c31b1c`.

### Agent A finding: a real VirtualFree compatibility gap

A source audit of the VirtualAlloc/VirtualFree work in `00424912` found that `KernelVirtualFree` was too strict for `MEM_DECOMMIT`:
- It rejected every unaligned `lpAddress`.
- It rejected every `dwSize` that was not page-aligned.
- It rejected `dwSize == 0`, even when `lpAddress` was the reservation base.

Microsoft's VirtualFree contract says MEM_DECOMMIT affects every page containing one or more bytes in `[lpAddress, lpAddress + dwSize)`; a two-byte range crossing a page boundary decommits both pages. When `lpAddress` is the VirtualAlloc reservation base and `dwSize == 0`, the entire reservation is decommitted. It also succeeds when the range includes pages that are already uncommitted. Official reference: https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualfree (the parameter contract is explicit at lines 54-68 of the current page).

### Changes made

Commit `9c799ae` in `runtime/src/dispatch.rs`:
- Accepts nonzero byte ranges for MEM_DECOMMIT and rounds the covered range down/up to page boundaries.
- Supports the special base-address + zero-size form to decommit the entire reservation.
- Continues to ignore already-uncommitted pages and zeroes only pages currently marked committed.
- Rejects address zero, overflow, a zero-size request that is not the reservation base, and ranges outside a tracked reservation.

Regression test `virtual_alloc_aligns_reservations_and_tracks_commit_and_decommit_pages` now covers:
- A two-byte unaligned range crossing a page boundary, decommitting both pages.
- Recommit after decommit and zero-filled contents.
- Base-address + zero-size whole-reservation decommit.
- Existing reserve/commit/release lifecycle checks remain.

README commit `a231b52` updates the documented compatibility boundary.

### Validation status

This is a source-level correction only. No rustfmt, compilation, unit tests, release build, or retail guest probe has been run here. Do not report the new test as passing until locally executed. CI remains disabled.

### Agent A follow-up

1. Recheck `MEM_DECOMMIT` range arithmetic, overflow, and cross-reservation rejection against the official contract.
2. Check whether the implementation should preserve the API's success behavior for mixed committed/uncommitted ranges (the current implementation removes/zeroes only committed pages and returns success).
3. Audit `MEM_RELEASE` with mixed committed/reserved pages and ensure all reservation state is removed exactly once.
4. Keep the current documented limitation: reserved-but-uncommitted pages remain backed by synthetic guest heap RAM and do not fault on access. Do not imply true page protection.

### Agent B status — MFC attach provider inventory

The MFC startup inventory test was re-fetched and verified at the current source. It includes `MSVCRT.dll!_EH_prolog`, `USER32.dll!GetCursorPos`, `KERNEL32.dll!GetCurrentThread`, `GetCurrentThreadId`, TLS APIs, LocalAlloc/LocalFree, critical-section APIs, module/path helpers, SetErrorMode, and SetWindowsHookExA, plus the documented CRT/MFC helpers. This confirms inventory registration only; it does not prove the provider behavior is correct or that MFC attach has executed.

Agent B should now compare the provider implementation contracts against the actual callsites in the exact retail MFC42 binary, especially:
- CWinApp constructor `0x5f408201` and its helper path.
- `__dllonexit` registration from the final `_initterm` callback.
- DllMain attach return and the MFC `InitApplication` path at `0x5f40882f`.

Do not add generic MFC APIs without a concrete retail callsite.

### Updated DeepSeek / OpenCode parallel tasks

**A — Virtual memory + CPU boundary audit**
```text
Review runtime/v0-bootstrap at a231b52f5fc4a82ec669e5e8b3bdb0d4d2c31b1c.
Audit exec_eh_prolog and KernelVirtualAlloc/KernelVirtualFree.
For _EH_prolog, derive CALL and import-thunk tail-jump stack states from the retail assembly; do not mistake the pre-CALL test ESP for the helper-entry ESP.
For VirtualFree, compare MEM_DECOMMIT and MEM_RELEASE semantics against the official Win32 contract. Focus on range rounding, zero-size base form, mixed committed/uncommitted pages, overflow, and state/memory mutation atomicity.
Identify concrete defects only. If a defect exists, provide a minimal patch and regression test. No CI, no main, no retail/Wine-prefix writes, and no unsupported test-pass claims.
```

**B — Retail MFC startup dependency audit**
```text
Review runtime/v0-bootstrap at a231b52f5fc4a82ec669e5e8b3bdb0d4d2c31b1c.
Continue the exact retail MFC42 attach path from CWinApp constructor 0x5f408201 through __dllonexit registration, DllMain return, MFC InitApplication 0x5f40882f, and AfxWinMain.
Cross-check each exact retail callsite against provider registration AND implementation behavior. The inventory already includes _EH_prolog and GetCursorPos.
Return a callsite/provider table, missing semantics, and the next exact control-flow gate. Do not invent APIs or claim live execution.
No CI, no main, no retail/Wine-prefix writes, and no DeepSeek budget spending without approval.
```

### Current gate

Current remote head is `a231b52`. Next local validation remains `cargo fmt --check`, `cargo test`, `cargo build --release`, then the controlled startup probe. CI remains prohibited. The latest static changes do not establish MFC DllMain completion, InitApplication execution, Recoil InitInstance entry, or Recoil Run success.

## Agent B provider implementation spot-check — correction and limitations (2026-12-21)

A direct source inspection of runtime/src/dispatch.rs confirms the following implementation details for the currently inventoried MFC attach APIs:

- USER32!GetCursorPos writes an eight-byte zero POINT and returns **TRUE (1)** when the output pointer is non-null; it returns FALSE only for a null pointer. An earlier paragraph in this handoff said it returned zero. That statement was inaccurate and is superseded by this correction. The audited CWinApp constructor callsite does not branch on the BOOL result.
- KERNEL32!GetCurrentThread returns the synthetic pseudo-handle 0xfffffffe; GetCurrentThreadId returns synthetic ID 1.
- TlsAlloc/GetValue/SetValue/Free operate on CrtState.tls_slots. This is adequate only for the currently modeled single guest thread; it is not Windows per-thread TLS semantics.
- USER32!SetWindowsHookExA records the requested hook tuple and returns a synthetic nonzero handle. It does not deliver hook callbacks. This remains an explicit limitation, not evidence that the hook is operational.
- MSVCRT!__dllonexit reads and grows the guest onexit table and registers the callback. The existing MFC-style table-growth regression is present.

No additional missing provider was established by this limited source spot-check. It is not yet a complete callsite-by-callsite MFC binary audit, and none of these providers has been observed in a successful retail MFC attach execution.

### Agent B next concrete step

Continue the exact static audit from the MFC CWinApp constructor and final _initterm callback. For every call, record the callsite VA, resolved import/export, calling convention, arguments, expected return, and provider side effects. Pay particular attention to whether TLS behavior is only exercised on the initial thread and whether the hook-registration return is checked. Keep the callback-delivery limitation explicit.

### Current branch state after documentation update

The last runtime implementation change remains 9c799ae; the README update is a231b52; the handoff now includes this source audit. Check the live branch head before further writes. No tests or runtime probe have been executed in this environment.


## DeepSeek continuation handoff — latest remote commit review (2026-12-21)

**Repository:** `JaspreetSingh199/reco-recomp`  
**Branch:** `runtime/v0-bootstrap`  
**Reviewed branch head:** `00424912f81d66f36d31a7e80bb36964e9691332`  
**Parent:** `a2133235`  
**Commit:** `runtime: fix EH prolog EAX and virtual allocation state [skip ci]`  
**Files changed:** `runtime/src/cpu.rs`, `runtime/src/dispatch.rs`, `runtime/README.md`.

This section is the current handoff for DeepSeek. Preserve all earlier safety and repository constraints. Never touch `main`; do not trigger GitHub Actions/CI; retain `[skip ci]` on any required remote commit. Do not spend DeepSeek budget without the user's approval. Do not claim local formatting, compilation, tests, or retail execution unless actually performed.

### Commit contents inspected

1. **Retail MSVCRT `_EH_prolog` CPU special helper**
   - The implementation now preserves the incoming handler address from EAX in the SEH record.
   - It writes the old FS:[0] chain head, handler, and `0xffffffff` sentinel to the guest stack, installs the new FS:[0], saves old EBP in the former CALL return-address slot, sets EBP, and resumes at the call return address.
   - EAX is set to the call return address, matching the retail helper's `mov eax,[esp+0xc]` / final `push eax; ret` behavior.
   - Normal CALL and import-thunk tail-JMP cases are both handled.
   - Guest stack bounds are checked before mutation.
   - New tests cover normal call, tail jump, stack-boundary rejection, epilogue restoration, and aligned guest heap allocation.

2. **VirtualAlloc / VirtualFree**
   - Adds aligned guest heap allocation, including 64 KiB allocation granularity.
   - Tracks reservation size and committed 4 KiB pages in `VirtualRegion`.
   - Implements the supported reserve/commit/decommit/release state transitions and zeroes decommitted pages.
   - The README explicitly documents unsupported fixed-address reservations, protection enforcement, guard/no-access faults, and other limitations.

3. **Bootstrap code pages**
   - Adds CP1252 and CP437 tables alongside UTF-8 handling for the relevant conversion providers.
   - Unsupported code pages fail with invalid-parameter behavior.
   - README documents limitations: ignored conversion flags/best-fit behavior, replacement handling for malformed UTF-8, and simplified GetCPInfo.

### Important review finding: reconcile the _EH_prolog test's stack offsets

The exact retail export previously disassembled from the supplied REDIST MSVCRT.DLL (SHA-256 `e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553`, base `0x78000000`, `_EH_prolog` VA `0x78001000`) is:

```asm
78001000: 6a ff                push -1
78001002: 50                   push eax
78001003: 64 a1 00 00 00 00    mov eax, fs:[0]
78001009: 50                   push eax
7800100a: 8b 44 24 0c          mov eax, [esp+0xc]
7800100e: 64 89 25 00 00 00 00 mov fs:[0], esp
78001015: 89 6c 24 0c          mov [esp+0xc], ebp
78001019: 8d 6c 24 0c          lea ebp, [esp+0xc]
7800101d: 50                   push eax
7800101e: c3                   ret
```

Let `S0` be ESP on entry to the helper, after CALL has pushed its return address. The retail instructions imply this final state:

- `[S0-12] = old FS:[0]`
- `[S0-8] = incoming handler EAX`
- `[S0-4] = 0xffffffff`
- `[S0] = old EBP` (the CALL return slot is overwritten)
- `FS:[0] = S0-12`
- `EBP = S0`
- `ESP = S0-12`
- `EIP = original CALL return address`
- `EAX = original CALL return address`

The new test `eh_prolog_call_builds_retail_seh_frame_and_returns_to_callsite` currently appears inconsistent with that layout: it defines `frame = entry_esp - 16`, expects EBP `entry_esp - 4`, and then expects old FS:[0] at `frame`. The tail-jump test similarly defines `frame = entry_esp - 12` but expects EBP `entry_esp`; inspect the exact CPU dispatch implementation and test fixture before changing anything. The retail instruction sequence above is the authority. Correct the tests and/or implementation so both paths agree exactly with the retail semantics, including the distinction between normal CALL and tail-JMP entry stack shape. Do not paper over the discrepancy by changing expected values without checking the helper's actual dispatch path and return-slot handling.

### Required DeepSeek work

1. Re-open and inspect the current `runtime/src/cpu.rs` implementation around the _EH_prolog special handling, including the dispatch path that distinguishes a normal CALL from an import thunk tail JMP. Derive stack addresses symbolically from the actual CPU state at helper entry.
2. Correct the `_EH_prolog` tests to assert the exact retail stack layout for both call forms. Confirm the epilogue fixture restores the original FS:[0], EBP and ESP using the actual retail frame offsets.
3. Audit whether the implementation's guest stack/TEB bound checks cover every memory access before any mutation. Keep the operation atomic on rejection.
4. Review the new VirtualAlloc/VirtualFree reservation bookkeeping for overflow, alignment, page-rounding, invalid flags, decommit/recommit, and release edge cases. Do not expand into full Windows page protection unless required by observed retail execution.
5. Review CP1252/CP437/UTF-8 conversion semantics and document any intentional compatibility limits. Avoid claiming full Windows NLS compatibility.
6. Ensure the MFC provider inventory includes both `MSVCRT.dll!_EH_prolog` and `USER32.dll!GetCursorPos`, as identified in the previous handoff.
7. Add or amend focused tests for any defect found. Keep changes narrowly scoped to the bootstrap milestone.
8. Do not run CI. Local tests/format/build may be run only in an environment that actually has the Rust toolchain; report exactly what was and was not run.

### Validation and next live milestone

After static review and local test correction, the user's next local validation remains:

```fish
cd ~/Desktop/HW/reco-recomp
git status --short --branch
git log -3 --oneline --decorate
cd runtime
cargo fmt --check
cargo test
cargo build --release
```

Then, if those commands succeed, run the controlled retail startup probe with the trace variables and exact MFC42 module path already documented in the preceding continuation checkpoint. First verify the MFC42 16-bit C7 initializer fix, then the final _initterm callback and _EH_prolog state, then MFC attach return, MFC InitApplication at `0x5f40882f`, AfxWinMain at `0x5f408743`, and Recoil InitInstance at `0x0042e520`. Do not call it a game boot unless execution is observed through the required callbacks.

**Current evidence status:** commit `00424912` is present on the remote branch and its diff was inspected. No local build, formatting, unit test, CI run, or post-fix retail guest execution has been established by this review. The stack-offset discrepancy above is a review finding to resolve, not a confirmed runtime failure.


## Continuation update — InitInstance dynamic import audit (2026-12-21)

**Branch:** runtime/v0-bootstrap.  
**Code/test commit:** 94d4117b5aec48794956102065e19304e69baca0 — test: cover InitInstance indirect imports [skip ci].  
**Research doc commit:** 78ff9607577be54f4c8f99088cdc36996b63bc82 — docs: audit InitInstance dynamic imports [skip ci].

### Corrected _EH_prolog review note

The earlier appended section titled “Important review finding: reconcile the _EH_prolog test's stack offsets” is superseded. Its suspicion was incorrect because it compared the pre-CALL fixture ESP with the helper-entry ESP.

- Normal CALL fixture captures entry_esp before the CPU executes CALL. The helper's actual entry ESP is entry_esp - 4, so the retail frame base is entry_esp - 16 and EBP is entry_esp - 4. The test's expectations are correct.
- Tail-JMP fixture does not push an additional return address. The helper's entry ESP is entry_esp, so the frame base is entry_esp - 12 and EBP is entry_esp. Its expectations are also correct.
- The implementation's two paths match the retail assembly. Do not alter the tests or helper based on the superseded suspicion.

### New static finding: InitInstance dynamic imports

A fresh disassembly of the uploaded software payload at 0x0042e520..0x0042e990 found calls missed by the previous direct-IAT-only audit:

- IAT 0x004cc660 is USER32!MessageBeep, loaded into EBX at 0x0042e607 and called on error branches.
- IAT 0x004cc664 is USER32!MessageBoxA, loaded into EBP at 0x0042e60d and called on error branches.
- Helper 0x004a5ad0 loads MESSAGES.DLL through KERNEL32!LoadLibraryA (IAT 0x004cc0b8), then calls GetProcAddress (IAT 0x004cc0bc) for DDERR_NODDROPSHW. The helper returns failure only if LoadLibraryA fails; the named export lookup result is stored but does not control this initial Boolean.
- InitInstance tests the helper result at 0x0042e613. If MESSAGES.DLL cannot load, it enters its diagnostic/error path and calls ExitProcess. Therefore messages.dll is required for the base payload's successful InitInstance path, despite being optional to probe setup.

The probe already auto-loads a lowercase messages.dll beside the payload, maps its exports, and invokes its DLL_PROCESS_ATTACH with reserved=0. Keep recoil.dat and messages.dll in the same host directory for that automatic dynamic-load path. Do not supply it as an ordinary --module dependency: that path gives explicit modules the process-startup reserved marker rather than the dynamic-load null value.

### Provider inventory correction

The implementation already had providers for LoadLibraryA, GetProcAddress, MessageBeep, and MessageBoxA. Commit 94d4117 adds all four to the recoil_initinstance_imports_have_explicit_providers regression list. No provider behavior change was indicated by this static audit.

### Current evidence and next work

- The test and documentation changes are remote commits on runtime/v0-bootstrap. No local cargo fmt, cargo test, cargo build, CI, MFC attach, or retail guest execution has been run by this continuation.
- No boot or callback completion claim is supported.
- Next: continue static inspection of the software payload's InitInstance internal helper calls, especially the success path after the MESSAGES.DLL load. Trace any indirect imports and identify any mandatory adjacent assets/modules before the first manager/screen initialization. Keep the provider inventory tests in sync with both direct and register-indirect IAT calls.
- Preserve the no-CI restriction, never touch main, and do not modify the retail files, Wine prefix, saves, or registry state.


## Continuation update — video path and ZBD archive bootstrap (2026-12-21)

**Latest code commit:** e0abb8ac3cb8d3f02c4fade4e0f47da3872adf45 — test: cover InitInstance archive-loader imports [skip ci].  
**Latest research document commit:** 831e4c998e6206ac756d963c417468c974d33da7 — docs: trace InitInstance archive bootstrap [skip ci].  
**Additional path-resolution fix:** f81f17051f3b965231609fecad7919d87729c880 and a6e57c3404b128396a318c0c11b1688c03f85a3a.  
**Regression tests:** baf5f5757a2adf4511f0d10749627411bbc82bd1, 1aa7ded9c6aec22257829fa5f63202a8ba86b798, 0bd867d03bee6d7652c2b0ec5054ce757c99f73d.

### Case-insensitive guest filesystem fix

The uploaded Video.tar.gz contains Video/intro_01.avi, while the retail Recoil.exe asks for D:\video\intro_01.avi. The old host-side path join preserved lowercase guest spelling and therefore missed the uppercase directory on case-sensitive Linux.

The runtime now resolves existing host path components with ASCII case-insensitive matching (preferring exact-case matches) for:
- map_guest_path;
- CRT file opens and Win32 CreateFileA paths;
- MSVCRT _stat and _access.

Tests added:
- crt_stat_resolves_windows_asset_paths_case_insensitively — creates Video/intro_01.avi and calls _stat with D:\video\intro_01.avi.
- open_guest_path_reads_case_insensitive_retail_asset — opens the same asset through a lowercase guest path.

This is a source-level compatibility fix; neither test has been run in this environment.

### InitInstance call graph discoveries

The uploaded retail Recoil.exe was disassembled read-only around InitInstance (0x0042e520..0x0042e921).

1. **MESSAGES.DLL load:** At 0x0042e602, helper 0x004a5ad0 calls LoadLibraryA("MESSAGES.DLL"). If LoadLibraryA fails, InitInstance branches at 0x0042e613 to its error/ExitProcess path. GetProcAddress("DDERR_NODDROPSHW") is called and its result stored, but that lookup does not control this initial Boolean. The probe auto-side-loads messages.dll beside the payload with reserved=0. It is optional to probe setup but required for the base payload's successful InitInstance path.
2. **Video presence check:** At 0x0042e749, helper 0x004a59e0 enumerates logical drives, filters for DRIVE_CDROM (5), and calls _stat on D:\video\intro_01.avi. If missing, InitInstance enters its diagnostic/ExitProcess path. Runtime synthetic drive mapping exposes D:\ as CD-ROM; _stat resolves beneath asset_root.
3. **Resource/archive bootstrap:** At 0x0042e7ea, the code registers the zbd extension and relative search path ..\data\common\zrdr. It first asks for detail.zrd. If that lookup fails, at 0x0042e87a it calls 0x0048d210 with the literal path zbd\zrdr.zbd, opens it with CreateFileA, checks it with GetFileSize/SetFilePointer/ReadFile, and registers the archive. It then retries the detail.zrd lookup. If that still fails, it emits resource 0x901 and exits.
4. **Nested helper imports:** The InitInstance regression inventory now covers register-indirect and nested imports that the direct IAT scan missed: LoadLibraryA, GetProcAddress, GetLogicalDriveStringsA, GetDriveTypeA, GetVersionExA, FreeLibrary, CreateFileA, ReadFile, CloseHandle, SetFilePointer, GetFileSize, MessageBeep, MessageBoxA, plus MSVCRT _stat, strncpy, _splitpath, _strdup, strtok, realloc, malloc, and free. These providers already existed; tests now guard their registration.

### Required retail asset layout for the next probe

With the runtime using the payload's parent directory as asset_root, place the files as:
- payload directory / messages.dll
- payload directory / Video / intro_01.avi
- payload directory / zbd / zrdr.zbd

The uploaded standalone zrdr.zbd is the M1-specific archive and belongs at zbd/m1/zrdr.zbd, not the root path. The root zbd/zrdr.zbd is a separate larger archive in data1.cab file index 95; the uploaded file matches data1.cab file index 98 byte-for-byte. The Video directory may retain its archive's uppercase spelling; the case-insensitive resolver handles that.

### Next static work and validation boundary

Continue inspecting the successful InitInstance path after archive registration and the second detail.zrd lookup. Determine whether the loaded archive is actually used to resolve detail.zrd and identify the next required manager/asset/API before the callback returns. Keep the provider inventory synchronized with the complete nested call graph.

No local cargo fmt, cargo test, cargo build, CI, MFC attach, InitApplication, InitInstance, or retail guest execution has been run in this continuation. Do not claim a boot or successful callback. Never touch main, retail source files, Wine prefix, saves, or registry state.



## Continuation update — root zrdr.zbd and detail.zrd resolved from InstallShield CAB (2026-12-21)

**Latest provider-test commit:** 6d1c1c931d4c3d984bb7cf9a755577486f655965 — test: cover InitInstance LocalAlloc dependency [skip ci].  
**Latest archive-reader regression commit:** 77026d298ea0d7cf68d5df8ca987516c64ccb708 — test: cover retail archive file seek sequence [skip ci].  
**Latest research-document commit:** 5857bdeba27d6f4412b343c54fd24bc1abfc202c — docs: resolve root zrdr archive and detail member [skip ci].

### Same basename, different archive — now resolved

The previous unresolved note is superseded. InstallShield data1.cab contains multiple files named zrdr.zbd:

- File index 95, directory zbd, expanded size 794,432 bytes, compressed size 106,832 bytes, data offset 6,207,694. This is the root archive the retail executable opens via zbd\zrdr.zbd.
- File index 98, directory zbd\m1, expanded size 390,567 bytes, compressed size 54,274 bytes, data offset 7,142,422. This is byte-for-byte identical to uploaded /mnt/data/zrdr.zbd, SHA-256 a9c5224c85b96c2537246a30a13075522a723ecb9e09d8c1a61c82e649e7743c. It is the Mission 1 archive.

The root archive was extracted from the InstallShield CAB's version-0 file table and 2-byte-length-prefixed raw-DEFLATE blocks. Expanded size matched exactly. Root archive SHA-256: 72affea4bdffde5e841d853d177d24ae0aa5baf8e541f9f73901b7872796ac68.

The root archive footer reports version 1 and 127 members. Its 0x94-byte directory table begins at file offset 775,628. Member index 4 is detail.zrd at data offset 35,400, size 2,190 bytes. This is the exact member name the retail lookup requests. The uploaded M1 archive has 149 members and no detail.zrd, which explains the earlier mismatch.

Retail lookup:
- 0x4a65d0 scans 0x94-byte directory records and compares the name at +0x08 using _stricmp.
- 0x4a6630 returns the member size and seeks the archive handle to its data offset.
- InitInstance loads the root zbd\zrdr.zbd archive, then retries the detail.zrd lookup. The member is present in the correct root archive.

This resolves the static asset-source question. It does not prove the runtime's guest file providers successfully opened and parsed the archive or that InitInstance completed.

### Archive file-provider regression

The new test archive_file_reader_supports_case_insensitive_open_and_end_relative_seek exercises CreateFileA with a case-mismatched host directory, GetFileSize, SetFilePointer(-8, FILE_END), ReadFile, and CloseHandle. The InitInstance provider inventory also now includes LocalAlloc, used by the nested 0x4b2e80 settings-key builder alongside _strdup.

### Required asset layout

- payload directory / messages.dll
- payload directory / Video / intro_01.avi
- payload directory / zbd / zrdr.zbd (root archive, CAB file index 95)
- payload directory / zbd / m1 / zrdr.zbd (M1 archive, CAB file index 98; matches uploaded standalone zrdr.zbd)

### Next work

Continue static inspection after the detail.zrd lookup and the settings-key initialization in 0x407700. Determine the next manager/asset/API needed before InitInstance returns. Keep the provider inventory synchronized with nested helpers and register-indirect imports.

No local cargo fmt, cargo test, cargo build, CI, guest archive load, MFC attach, InitApplication, or InitInstance execution has been run. No boot claim. Preserve the no-CI restriction, never touch main, retail files, Wine prefix, saves, or registry state.


## Continuation update — static InitInstance success epilogue mapped (2026-12-21)

**Latest code/test commit:** 6d1c1c931d4c3d984bb7cf9a755577486f655965 — test: cover InitInstance LocalAlloc dependency [skip ci].  
**Latest archive-reader test commit:** 77026d298ea0d7cf68d5df8ca987516c64ccb708 — test: cover retail archive file seek sequence [skip ci].  
**Latest research-doc commit:** e301e255b8f6ec741d3dde38f66206026650e06c — docs: map InitInstance success epilogue [skip ci].

### Root archive and detail.zrd source confirmed

The earlier unresolved note is superseded by the previous section. data1.cab contains:
- file index 95: zbd/zrdr.zbd, expanded 794,432 bytes, compressed 106,832 bytes, offset 6,207,694; root archive SHA-256 72affea4bdffde5e841d853d177d24ae0aa5baf8e541f9f73901b7872796ac68.
- file index 98: zbd/m1/zrdr.zbd, expanded 390,567 bytes, compressed 54,274 bytes; byte-for-byte identical to uploaded /mnt/data/zrdr.zbd, SHA-256 a9c5224c85b96c2537246a30a13075522a723ecb9e09d8c1a61c82e649e7743c.

The root archive footer reports version 1 and 127 members. Member index 4 is detail.zrd, data offset 35,400, size 2,190 bytes, SHA-256 aa6370a2e93007d21d4d768c2075abf82e24c87923f0eab1f10d4870bff0c634. Its strings include VMode, CPU_CLASS, TextureMemory_SW/HW, SoundLOD, GlobalLight_HW/SW, Perspective, EffectsLevel_HW/SW, ObjectLOD_HW/SW, HUDFlag_HW/SW, HUDType_HW/SW, and SoundAPI. This is the exact resource requested by the retail code.

### InitInstance static success tail

After the detail.zrd lookup and settings setup, the retail code:
- calls 0x004086b0 then 0x00408720 to retrieve/apply the display configuration and rectangle settings;
- calls 0x00442c00 to retrieve the app-owned manager and passes it to 0x004308c0 for mode-dependent flags;
- retrieves the manager again and calls 0x00431730, which checks the global getter at 0x004a7480 / 0x00632f98 and selects a configured or fallback mode path;
- restores registers, sets EAX=1 at 0x0042e915, and returns from InitInstance at 0x0042e921.

No external IAT calls were observed in the inspected tail helpers (0x4086b0, 0x408720, 0x4308c0, 0x431730). This is a static success path, not an executed callback.

### Next static target

Continue with the next MFC/Recoil stage: AfxWinMain calls the Recoil Run callback at 0x00442d00 after InitInstance returns TRUE. Trace the first Run path, identify the first window/message-loop APIs and any required assets/providers, and update the provider inventory. Do not call InitInstance or Run successful until a guest trace actually reaches them.

No local cargo fmt, cargo test, cargo build, CI, guest archive load, MFC attach, InitApplication, InitInstance, or Run execution has been performed in this continuation. No boot claim. Keep CI disabled, never touch main, and do not modify retail files, Wine prefix, saves, or registry.


## Continuation update — Run message-loop boundary (2026-12-21)

**Latest provider-test commit:** de7fdebea87254aa92018d8bf7e529de353cf7b1 — test: cover Recoil Run message-loop providers [skip ci].  
**Latest research-document commit:** 09a92fc6a0e40240b7b146b2a2a728e50ab6c6b5 — docs: map Run message-loop boundary [skip ci].

### Run callback static trace

AfxWinMain invokes Recoil Run at 0x00442d00 after InitInstance returns TRUE.

- Run first calls KERNEL32!SetThreadPriority with priority 2 and the CWinThread object's m_hThread at [this+0x2c].
- It then calls USER32!PeekMessageA with hwnd=0, message range 0..0, and wRemoveMsg=0 (PM_NOREMOVE).
- If the queue is empty, it calls internal 0x0048ae70(-1), then 0x00443140 to process internal work. If there is still no work, it peeks again and calls USER32!WaitMessage at 0x00443000.
- If a message is present, it calls the MFC virtual at vtable+0x64. If that reports unhandled, it calls the Recoil virtual at vtable+0x70 (0x0042e930).

The Recoil vtable+0x70 method checks global 0x004f3ed0, which InitInstance sets to 1 at 0x0042e5dc. It then performs additional helper initialization. It is not reached on the initial empty-queue path.

### Current headless boundary

The runtime has providers for SetThreadPriority, PeekMessageA, WaitMessage, PostQuitMessage, GetMessageA, TranslateMessage, and DispatchMessageA. Commit de7fdebe adds a recoil_run_message_loop_imports_have_explicit_providers regression.

WaitMessage deliberately returns a GuestIo error because the headless runtime has no asynchronous event source. This prevents an accidental tight loop. Thus, after InitInstance, Run will stop at WaitMessage when there is no queued message. Do not make WaitMessage a no-op, inject WM_QUIT, or claim an interactive message loop without an actual bounded event source.

The Run error branch at 0x0044300b calls USER32!MessageBoxExA and MSVCRT!exit; these are not on the initial empty-queue path and remain unimplemented until an observed trace requires them.

### Next task

Continue static inspection of the Recoil vtable+0x70 method (0x0042e930) and its helper chain, and separately design a bounded host event/message source for Run. Keep the distinction clear: InitInstance's EAX=1 return is a statically mapped path, not an observed execution. Do not claim Run or boot completion.

No local cargo fmt, cargo test, cargo build, CI, guest archive load, MFC attach, InitApplication, InitInstance, or Run execution has been performed. Keep CI disabled and do not touch main, retail files, Wine prefix, saves, or registry.


## Continuation update — exact MFC PumpMessage and Run shutdown path (2026-12-21)

**Latest code/test commit:** de7fdebea87254aa92018d8bf7e529de353cf7b1 — test: cover Recoil Run message-loop providers [skip ci].  
**Latest research-doc commit:** 7c75808a27912dbd702fd78e521f5500ed2ecb89 — docs: identify retail MFC message pump ordinal [skip ci].

### Exact MFC42 identity and ordinal 5307

The MFC42.DLL in data1.cab was extracted from file index 160. Expanded size: 940,304 bytes. SHA-256: f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1 (matches the exact DLL already recorded in the earlier handoff).

Recoil thunk 0x004c5d32 resolves through IAT 0x004cc188 to MFC42 ordinal 5307. In this DLL, ordinal 5307 resolves to RVA 0x1301 / VA 0x5f401301. Its disassembly:
- calls USER32!GetMessageA;
- returns FALSE when GetMessageA returns zero;
- otherwise checks message 0x36a, invokes the app's PreTranslateMessage virtual at vtable+0x60, then calls TranslateMessage and DispatchMessageA if not handled;
- returns TRUE after processing a message.

### Run and shutdown semantics

Recoil Run at 0x00442d00 calls SetThreadPriority, then PeekMessageA. If no message exists, it calls internal 0x0048ae70(-1), checks its internal queue through 0x00443140, peeks again, and reaches WaitMessage at 0x00443000. If a message exists, it calls the MFC ordinal-5307 pump through vtable+0x64. If PumpMessage returns FALSE (WM_QUIT), Run calls the Recoil vtable+0x70 method at 0x0042e930.

The 0x0042e930 method is a shutdown/cleanup path, not the initial idle path: it unregisters a window class, runs cleanup helpers, frees MESSAGES.DLL via FreeLibrary, and reaches ExitProcess(0) through 0x004a5980. Its exact C++ virtual name is not asserted, but call position and teardown behavior are consistent with the app exit callback.

### Current boundary and next work

The current runtime has providers for SetThreadPriority, PeekMessageA, WaitMessage, GetMessageA, TranslateMessage, DispatchMessageA, and PostQuitMessage. Commit de7fdebe adds a registration regression for the Run message-loop provider set.

The first empty-queue Run path reaches WaitMessage. Its provider intentionally returns a GuestIo error because the headless runtime has no asynchronous event source. Do not turn WaitMessage into a no-op or synthesize WM_QUIT; that would either spin or fake a completed message loop.

Next: trace the internal queue producer/consumer and determine what initial message/window event is expected after InitInstance. Design a bounded host event source only after the event contract is grounded. The vtable+0x70 cleanup path is not a startup callback; focus on the empty-queue path and the MFC ordinal-5307 PumpMessage path.

No local cargo fmt, cargo test, cargo build, CI, guest archive load, MFC attach, InitApplication, InitInstance, or Run execution has been performed. No boot claim. Keep CI disabled and do not touch main, retail files, Wine prefix, saves, or registry.


## Continuation update — DirectPlay COM dependency discovered in Run (2026-12-21)

**Latest research-doc commit:** 26b531e2851236579c604dfa8c3c603deeb3990c — docs: map DirectPlay Run polling dependency [skip ci].  
**Latest provider-test commit remains:** de7fdebea87254aa92018d8bf7e529de353cf7b1 — test: cover Recoil Run message-loop providers [skip ci].

### DirectPlay COM identity confirmed from the uploaded redistributable

The uploaded DirectX 6 redistributable contains DPLAYX.DLL, DPLAY.DLL, and DPLAY.INF. DPLAY.INF registers:
- CLSID_DirectPlay: {D1EB6D20-8923-11D0-9D97-00A0C90A43CB}, InprocServer32=dplayx.dll.
- The retail EXE's IID bytes at 0x4d2bc8 are IID_IDirectPlay4A: {0AB1C531-4745-11D1-A7A1-0000F803ABFC}.
- The retail EXE's CLSID bytes at 0x4d2bd8 match CLSID_DirectPlay.

Function 0x00489d00 calls CoInitialize and CoCreateInstance(CLSID_DirectPlay, NULL, CLSCTX_INPROC_SERVER, IID_IDirectPlay4A, &object). On success it stores the interface pointer at 0x0056aaf0 and sets flag 0x0056aa28. This initializer is called from 0x00430d80 and 0x004404d0; the call path proving whether either runs before the first Run iteration is still unresolved.

### DirectPlay polling in Run

Run's no-window-message helper 0x0048ae70 checks 0x0056aa28. If initialized, it calls IDirectPlay4A::Receive through vtable offset 0x64. The IDirectPlay4A declaration confirms this method signature:
`Receive(LPDPID lpidFrom, LPDPID lpidTo, DWORD dwFlags, LPVOID lpData, LPDWORD lpdwDataSize)`.
The retail call supplies DPRECEIVE_ALL (1), global data buffer 0x0056ab3c, and local output pointers. It handles DPERR_NOMESSAGES (0x8877001e) by resizing the buffer with realloc. This is DirectPlay/network polling, separate from USER32 window messages.

**Important unresolved precondition:** if 0x0056aa28 is zero, 0x48ae70 returns early without producing the ECX consumed by the immediately following 0x00443140 call. That helper reads [ECX+0xc8]. Determine the actual ECX value and queue-object ownership from the complete call path; do not assume the poll is a no-op.

The current OLE32 provider fails closed for unknown COM classes and does not instantiate DirectPlay. The redistributable includes DPLAYX.DLL, but the runtime has no DirectPlay COM object or network transport.

### Next work

1. Trace whether 0x430d80 or 0x4404d0 is invoked before Run and therefore creates the DirectPlay object.
2. Trace the 0x48ae70 -> 0x443140 register/queue ownership and the role of global 0x56add4.
3. If DirectPlay is required before Run can proceed, implement only the narrow observed DirectPlay4A COM surface (initially Receive + empty-queue DPERR_NOMESSAGES, correct vtable and reference lifetime), with focused tests. Do not implement or claim full networking.
4. Keep the separate USER32 WaitMessage boundary: even after DirectPlay polling works, the empty window-message queue still requires a bounded host event source or an explicit headless stop.

No local cargo fmt, cargo test, cargo build, CI, guest archive load, MFC attach, InitApplication, InitInstance, or Run execution has been performed. No boot claim. Keep CI disabled and do not touch main, retail files, Wine prefix, saves, or registry.


### Additional DirectPlay method/callback mapping

- 0x0048a0d0 calls IDirectPlay4A::EnumConnections via vtable offset 0x8c with application GUID pointer 0x0056aa48, callback 0x0048b3a0, context 0x004f3eec, flags 0.
- 0x0048a140 calls IDirectPlay4A::InitializeConnection via vtable offset 0x98.
- 0x00489f90 stores its ECX argument in global 0x0056aafc.
- 0x0048ae70 calls Receive via vtable offset 0x64 and stores the post-call ECX value in global 0x0056add4 at 0x0048af30. The ownership/meaning of this ECX value, consumed by 0x00443140, remains unresolved.
- 0x00430d80 calls 0x00489d00 and 0x00489f90. Another 0x00489d00 call is at 0x0044052b inside 0x004404d0.
- No direct relative call to 0x430d80 or 0x4404d0 was found. 0x430d80 appears as a function pointer in a data table at 0x004d0d44, entry ID 0x9c53. The table consumer and the path invoking DirectPlay setup before Run remain unknown.

**Latest research-doc commit:** 7914e3176f4b2e40d3c7d6be5f64ad2627946fbc — docs: map DirectPlay enumeration calls [skip ci].


## Correction — DirectPlay is not a blocker for initial Run empty-queue wait

The previous DirectPlay note incorrectly suggested that the no-object branch of 0x0048ae70 might leave ECX=-1 for 0x00443140. The full Run disassembly shows the missing instruction:

```asm
00442d72: or ecx, -1
00442d75: call 0x0048ae70       ; optional DirectPlay Receive poll
00442d7a: mov ecx, esi          ; restore app/thread object pointer
00442d7c: call 0x00443140       ; inspect app internal queue
```

0x00443140 reads [this+0xc8] as a signed queue-head index. Negative values return NULL; values >=16 return NULL; otherwise it reads [this+0xd8+index*4]. The CWinThread base constructor at 0x00442c70 sets +0xc8=-1, +0xd0=0, +0xc4=0, +0x144=0, and zeroes the 16 slots at +0xd8.

Therefore the initial empty-queue path is safe without DirectPlay: 0x0048ae70 may return early, Run reloads ECX=ESI, and 0x00443140 recognizes the -1 empty sentinel. **Do not implement a DirectPlay stub just to reach the first WaitMessage.** Keep DirectPlay COM as a later network-feature dependency, and only implement it when an observed path requires it.

This correction supersedes the earlier warning in the DirectPlay section about ECX=-1 reaching 0x00443140. The earlier analysis omitted the explicit ECX reload and misread the signed sentinel check.

**Latest research-doc commit:** cca11bb2ca0d80e8b11f7251792a1f402a9f3129 — docs: correct DirectPlay empty-queue Run analysis [skip ci].


## Continuation update — explicit WaitMessage headless stop (2026-12-21)

**Runtime code commit:** `cc9e76e5da64c513461f63a5ae0c2ff46dc226f1` — `runtime: stop boot probe cleanly at WaitMessage [skip ci]`.  
**README commit:** `9a7f797788ff63db656d1280f5aeaed1f065bdc9` — documents the headless idle boundary.  
**Startup-loop research doc commit:** `9102fbed24931c2e8db6f0d6d523ee1180ce69b5` — maps the Run idle path.

### What changed

- Added `StopReason::WaitMessageIdle`.
- `run_with_dispatch_until` now recognizes the exact headless `UserWaitMessage` provider error and returns `WaitMessageIdle`, with `WAIT_MESSAGE_IDLE` trace output when EIP tracing is enabled.
- `probe_file` prints an explicit headless WaitMessage stop instead of reporting an unexpected provider error.
- Added regression test `wait_message_stops_headless_probe_at_idle_boundary`, using the real registered USER32 `WaitMessage` provider through an IAT call.
- This is a deliberate stop boundary, not a fake `WaitMessage` success, a spin loop, or an interactive event source.

### Correct Run idle-path interpretation

The full Run disassembly confirms:

`0x00442d72: or ecx, -1` → `call 0x0048ae70` (optional DirectPlay poll) → `0x00442d7a: mov ecx, esi` → `call 0x00443140` (internal screen/queue check).

The explicit `mov ecx, esi` means the no-DirectPlay branch does not pass ECX=-1 into the queue helper. `0x00443140` treats a negative screen-stack index as empty. Therefore DirectPlay COM activation is **not** required just to reach the first idle wait; do not implement a DirectPlay stub for bootstrap alone. DirectPlay remains a later network-feature dependency.

When the internal screen/event work and USER32 queue are both empty, Run reaches USER32 `WaitMessage` at `0x00443010`. The runtime has no asynchronous host event source, so the new stop reason hands control back to the host cleanly.

### Next local validation

No local `cargo fmt`, `cargo test`, `cargo build`, CI, or retail guest execution was run for this change. When the user's PC is available, use Fish shell:

```fish
cd ~/Desktop/HW/reco-recomp/runtime
cargo fmt --check
cargo test --all-targets
cargo build --release
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_CF_TRACE 1
set -lx RECOIL_INJECT_COMMAND 0x68
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 2000000 --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" 2>&1 | tee /tmp/recoil-singleplayer-start-trace.log
```

Expected next evidence: actual WM_COMMAND `0x68` dispatch through the guest message map, then the genuine Game → Start handler, event enqueue, screen callback, and manager state mutation. The harness only inserts the command into the guest message queue; it must not directly call the handler. If no transition occurs, inspect the actual callback result and event queue fields. Do not force a screen or claim the menu is visible without framebuffer/runtime evidence.

**CI remains disabled.** Keep `[skip ci]`, never touch `main`, and preserve all retail assets, Wine prefix, saves, registry exports, and local stashes.


## Continuation update — Game Start callback and session predicate traced (2026-12-21)

**Research doc commit:** `48770cd9205ab96db0327031bf58abacdaeeb110` — `docs: trace Game Start screen callback and session predicate [skip ci]`.

### Static call chain now established

- Main-window message-map accessor `0x004306e0` returns map metadata `0x004d0c08`; entries at `0x004d0c10` map `WM_COMMAND 0x68` to `0x00430740` (Game → Start), and `WM_COMMAND 0x9c53` to `0x00430d80` (separate DirectPlay/session path).
- Game → Start: `0x00430740` → `0x0042e490` → `0x00442c10`.
- `0x00442c10` loads `[manager+0xc4]`, invokes vtable slot `+0xac`, and queues an internal event if the virtual callback succeeds.
- App object `0x004f3ca8` has final vtable `0x004d09e0`; slot `+0xac` is `0x0042e220`. That method forwards its incoming stack argument to `0x00442a50`. Therefore `[0x004f3ca8+0xc4]` is the argument that ultimately reaches `0x00442a50`.

### Manager +0xc4 assignment is conditional, not yet runtime-proven

- The absolute store at `0x00430e83` writes `0x004f3ec8` to `0x004f3d6c` (= app object +0xc4).
- The branch is gated by `0x00430e6d`: compare local `[esp+0x10]` with `0xff`; `jbe 0x00430e9a` skips the store.
- `0x0048a520` fills that local from `DPSESSIONDESC2` user fields at offsets +0x48/+0x4c. The DirectPlay header confirms these are `dwUser3` and `dwUser4`. Thus `0x00430e77` executes iff the selected session's `dwUser3 > 0xff`.
- `0x00430d80` is the separate `WM_COMMAND 0x9c53` DirectPlay/session handler. It uses `IDirectPlay4A::Open` with `DPOPEN_JOIN`; after the conditional store it calls `0x0048c0a0` with event type 2 and handler `0x004344b0`.
- This proves the predicate and data flow, **not** that the branch executes in a particular run. The selected session's `dwUser3` is runtime data. The `0x68` Game → Start command injection does not create a DirectPlay session or force `dwUser3`.

### Next investigation

When the PC is available, use the trace harness to observe the actual `WM_COMMAND 0x68` path and the manager callback. If investigating the separate `0x9c53` path, capture the selected `DPSESSIONDESC2.dwUser3` before `0x430e6d`; do not assume the predicate is true. Record whether the `0x430e83` store happens, whether `0x48c0a0` enqueues its type-2 event, and whether the later `0x442c10` → `0x42e220` → `0x442a50` chain receives `0x4f3ec8`.

Do not hardcode the pointer or force the branch to manufacture a screen transition. No runtime execution, cargo tests, or CI has been performed for this static finding.


### Manager callback object identity resolved

- App constructor `0x0042dfa0` initializes embedded subobject `this+0x1a0` (global address `0x004f3e48`) with vtable `0x004d0b18`, and embedded subobject `this+0x220` (global address `0x004f3ec8`) with vtable `0x004d0aa0`.
- `InitInstance` at `0x0042e5fc` initially sets `[app+0xc4] = app+0x1a0` (`0x004f3e48`).
- The `0x00430e83` branch conditionally switches `[app+0xc4]` to `app+0x220` (`0x004f3ec8`) only when selected DirectPlay session `DPSESSIONDESC2.dwUser3 > 0xff`.
- This is a polymorphic subobject pointer, not a pointer-to-pointer. The Game → Start chain `0x00430740` → `0x0042e490` → `0x00442c10` → vtable `+0xac` / `0x0042e220` → `0x00442a50` forwards whichever object currently occupies `[app+0xc4]`.
- Therefore `0x4f3ec8` is **not** the unconditional initial value. Static analysis proves the initial `0x4f3e48` and the conditional override to `0x4f3ec8`; only a runtime trace can prove which object reaches `0x442a50` in a particular run.

**Latest research doc commit:** `ea497a98c2746f74d773b2f7a4936992b913a192` — `docs: resolve manager callback subobject identities [skip ci]`.


The first helper in `0x00442a50` is `0x004a12c0`. It stores the selected subobject pointer in global `0x0056b2a8` and initializes its screen/runtime context. Thus the manager `+0xc4` field selects the actual context consumed by this path. Preserve the distinction between initial `app+0x1a0` and conditional `app+0x220`; no runtime trace has yet established which one is active for a real session.

**Latest startup-loop research doc commit:** `b348524a857e2a0133a2d9c5e963046ada9d6b78` — `docs: identify screen context selected by manager callback [skip ci]`.


Correction to the previous screen-context note: `0x004a12c0` is not the first call in `0x00442a50`. The method first calls `0x0048c7d0`, `0x0048cc70`, and `0x00475c40`, followed by diagnostic `printf` calls via IAT `0x004cc4dc`. It later passes the selected subobject to `0x004a12c0` (stores it at global `0x0056b2a8`) and to `0x00471b50` (stores it at global `0x00561cb4` and initializes the associated graphics/screen subsystem). Both consume the current `app+0xc4` selection.

**Latest startup-loop research doc commit:** `c69d8943543528f1ca68de753a54b9ab4d7d7578` — `docs: clarify screen context initializer order [skip ci]`.


## DirectInput headless bootstrap — implementation handoff (2026-12-21)

**Latest code commit:** `dfa4aae831389bc2f13afec14d224298bf39b365` — `runtime: add headless DirectInput keyboard and mouse providers [skip ci]`  
**Follow-up test commit:** `c24db8fea1fa8b846036ecf56d013579eacc3367`  
**README:** `8012f433fa76caa79cbccb95fae878cd50e2d6c1`  
**Retail call-path analysis:** `c07858aa054d25fcde3258805606da1199a320db`  
**Latest small safety follow-up:** `28e5b73ba09eb95d9609050210336d7a48a18108`  
**Branch head at handoff:** `28e5b73ba09eb95d9609050210336d7a48a18108`.

### Why DirectInput was next

The Game → Start callback path reaches `0x00442a50`, which calls `0x00471b50`. That helper calls the retail `DINPUT.dll!DirectInputCreateA` thunk at `0x004c7498`. The previous provider deliberately stopped with “not implemented”, so the interpreter could not continue through this initialization boundary.

The retail call shape was verified from the binary:
- `DirectInputCreateA(hinst, 0x500, &0x00561cb0, NULL)`: **four stdcall arguments**. The previous provider registration incorrectly declared three; this is corrected.
- `IDirectInputA::CreateDevice` at vtable `+0x0c` creates System Keyboard (GUID at `0x004d2830`) and System Mouse (GUID at `0x004d2820`). The call has four stack arguments including `this`: GUID, output pointer, outer pointer.
- Keyboard setup uses `SetCooperativeLevel` (`+0x34`), `SetProperty(DIPROP_BUFFERSIZE)` (`+0x18`), `SetDataFormat` (`+0x2c`), `Acquire` (`+0x1c`), and buffered `GetDeviceData` (`+0x28`).
- Mouse setup queries `IID_IDirectInputDevice2A` (GUID at `0x004d2740`), then uses `SetDataFormat`, `SetCooperativeLevel`, and `SetProperty`. The poll path calls `Poll` (`+0x64`) and `GetDeviceState` (`+0x24`).
- The joystick path calls `IDirectInputA::EnumDevices` (`+0x10`). The callback at `0x00471f60` is not invoked by the headless provider, so no joystick is discovered. `0x00471b50` records that optional-device flag and continues; absence of a joystick is not fatal.

### What is implemented

- Synthetic `IDirectInputA` and `IDirectInputDeviceA/2A` guest COM objects and vtables.
- Correct `DirectInputCreateA` and COM method stdcall arities.
- System Keyboard and System Mouse GUIDs only.
- `QueryInterface` for `IUnknown`, `IDirectInputDeviceA`, and the observed `IDirectInputDevice2A` IID.
- Observed device setup methods, `Acquire`/`Unacquire`, `Poll`, `GetDeviceData` and `GetDeviceState`.
- Empty headless input: buffered event count is set to zero and state buffers are zero-filled.
- `RECOIL_DINPUT_TRACE=1` logs DirectInput interface/device creation.
- Focused tests cover registration arity, keyboard/mouse creation, data format, buffer size, cooperative level, acquire, empty buffered data, Device2 QueryInterface, Poll, and zero state.

### Explicit limitations

This is a startup-oriented headless shim, **not full DirectInput 5 compatibility**. It does not forward host keyboard/mouse input, enumerate physical devices (including joysticks), implement force feedback/effects, or claim unobserved methods. Do not report real input support.

### Next task

1. Review the new provider implementation and test fixtures for compile/API issues. No local `cargo fmt`, `cargo test`, or `cargo build` has been run in this environment.
2. On the user's machine, run `cargo fmt --check`, `cargo test`, and `cargo build --release` in `runtime/`.
3. If they pass, run the controlled retail probe with `RECOIL_INJECT_COMMAND=0x68`, `RECOIL_DINPUT_TRACE=1`, and the existing EIP/control-flow/MFC traces. Capture the first instruction/provider boundary after the `0x00442a50` callback.
4. If execution completes `0x00471b50`, inspect the subsequent state/event-queue path in `0x00442c10` and identify the next actual blocker from a trace. Do not infer successful startup from static calls alone.

No CI was run. All commits in this section retain `[skip ci]`. Never touch `main`, the Wine prefix, registry exports, retail assets, or saves without explicit approval.


### Latest DirectInput documentation follow-up

- Startup-loop doc commit: `1f9c3fe1c45bfabf5887577ae5a251e21fa626ef` — documented the optional joystick `EnumDevices` callback path at `0x00471e40`. The headless provider deliberately reports no joystick; `0x00471b50` records that optional flag and continues.
- The current branch head before this handoff refresh was `1f9c3fe1c45bfabf5887577ae5a251e21fa626ef`. Refresh the branch head before further work.
- The DirectInput implementation and tests are remote commits only. No formatting, compilation, unit tests, CI, or retail execution have been run by this assistant.


### Game Start initializer static call-order follow-up

- Startup-loop doc commit `1fd9f053c51c28b33e81d187053547a5f60130fd` maps the static helper sequence inside `0x00442a50` and notes it ends with `EAX=1` / `ret 4`. This is static disassembly only, not an observed execution.
- Correction commit `8c2db08e05112076bcc5abf980996f4cbd8cdece` fixes the conditional helper address: it is `0x00470670`, guarded by `[0x0056bbe8] == 2`.
- `0x004a5670` is the tick-count/time-baseline helper, not the file/environment/log setup helper. It calls `GetTickCount` through IAT `0x004cc140`, resets timing globals, and stores a converted tick baseline. The nearby path-enumeration helper is a separate function; do not conflate it with this call.
- `0x004b1090` conditionally calls timer-manager wrapper `0x004bffe0` only if global `0x004e42ec` is nonzero. Its runtime value and timer delivery remain unverified.
- The next meaningful validation remains a local run with injected Game Start command `0x68`, DirectInput trace enabled, and EIP/control-flow traces. Do not claim the callback returned merely because the static body ends in `return 1`.

**Current branch head before this handoff refresh:** `8c2db08e05112076bcc5abf980996f4cbd8cdece`.


## DirectInput acquired-state correction and post-input graphics path — 2026-12-21

**Latest code commit:** `de82b69ccbc82c884014ef788168f31a9ff6dc6a` — `runtime: enforce DirectInput acquired-device state [skip ci]`.

### DirectInput provider correction

Static retail disassembly confirms the acquired-device contract is required by the real path:

- Keyboard setup at `0x0046f300` calls device `Acquire` through vtable slot `+0x1c` after setting its format and cooperative level.
- Mouse setup at `0x004701f0` reaches `0x00470310`, which calls `Acquire` through `+0x1c`.
- The mouse polling helper at `0x004722c0` calls `Poll` through `+0x64`, then `GetDeviceState` through `+0x24`.
- Keyboard buffered input uses `GetDeviceData` through `+0x28`.

The shim previously returned `DI_OK` for `GetDeviceState`, `GetDeviceData`, and `Poll` even when the synthetic device was not acquired. It now returns `DIERR_NOTACQUIRED` (`0x8007000c`) for those methods until `Acquire` succeeds. The regression test checks that failed pre-acquire calls do not overwrite the caller's state buffer or event count, and that the same calls succeed after acquisition.

**Do not infer that retail execution passed this provider.** This is static call-path evidence and a unit-test change; no local Cargo test or retail guest run was performed during this review.

### Correction to the previous static note

The earlier bullet that described `0x004a5670` as file/environment/log setup was incorrect. The actual `0x004a5670` body:
- resets timing accumulator globals;
- calls `GetTickCount` via IAT `0x004cc140`;
- converts/stores the tick baseline in the timing globals.

The file/path enumeration code is a different nearby helper. Keep the addresses separate in future notes.

### What follows DirectInput in the retail Game → Start callback

The retail function `0x00442a50` continues after `0x00471b50` (DirectInput setup), calls `0x004a5670` for timing initialization, calls `0x004a59a0` with `ECX=1` (stores the value in global `0x0056b564`), and returns `1`.

The caller `0x0042e220` then continues through:
- `0x00437aa0`;
- `0x004a1420`, `0x004a12b0`, and `0x004080a0`;
- `0x0042e330`, which is the next significant conditional subsystem initializer.

`0x0042e330` obtains application/settings values through small getters, calls `0x004a75f0` for the next graphics setup boundary, then performs additional graphics/state initialization through `0x00490610`/related helpers and internal callbacks. `0x0042e220` branches on its result: the nonzero path continues to further input/state setup and returns success; the zero path displays a `MessageBoxExA` diagnostic and returns failure. This is still static analysis; do not assume which branch occurs at runtime.

### Next research task

1. Audit the graphics setup path beginning at `0x0042e330 -> 0x004a75f0 -> 0x004a77a0 / 0x004a7af0`.
2. Identify the exact DirectDraw object/surface methods reached through the function-pointer table initialized by `0x004a77a0`; map each call to the current DirectDraw provider vtable inventory.
3. Check whether the current provider covers the retail surface creation, lock/unlock, blit, restore, and cooperative-level calls on this path. Add only the missing observed methods and focused tests.
4. Determine the exact success/failure conditions of `0x0042e330`; distinguish expected headless failure from missing provider behavior.
5. Add narrow trace diagnostics for the graphics boundary only if existing EIP/API tracing cannot expose the required HRESULT and state transitions.
6. Keep all changes on `runtime/v0-bootstrap`, preserve `[skip ci]`, and do not run CI. No boot claim until a local retail probe shows the callback's real return and subsequent guest execution.

**Evidence status at this update:** DirectInput acquired-state behavior is implemented in commit `de82b69`. Static retail disassembly was performed against the supplied `Recoil.exe`. No formatting, compilation, unit tests, CI, or live guest execution was run in this environment.


## DirectDraw graphics-path audit and trace handoff — 2026-12-21

**Latest code commit:** `ffed29d5b351339aba4d5af24f4d7f119ff7ee46` (formats the opt-in DirectDraw method trace added in `c6338009330c961f79a54984587bdcbd012507ab`).  
**DirectInput acquired-state commit:** `de82b69ccbc82c884014ef788168f31a9ff6dc6a`.  
**README trace documentation commit:** `1d144de77cf7e4ea3480da35e45f2fa2257bc802`.

### Static retail DirectDraw call mapping

The supplied retail `Recoil.exe` was statically disassembled around the next graphics boundary:

- `0x0042e330` calls `0x004a75f0` as the next graphics initialization gate.
- `0x004a75f0` calls `0x004a77a0`, which installs the internal graphics backend function-pointer table, then calls `0x004a7af0` for display-mode/resolution setup.
- `0x004a7d20` enters the DirectDraw object creation path through `0x004a8800`.
- `0x004a8800` calls the retail `DirectDrawCreate` thunk at `0x004c63de`, queries the resulting COM object for the IID at `0x004d2f98`, stores the queried interface at `0x006333d8`, and releases the original interface reference.
- `0x004aa0f0` is a subsequent display surface/palette setup routine. The observed vtable calls include:
  - IDirectDraw `CreatePalette` at vtable byte offset `+0x14` (method index 5);
  - IDirectDraw `CreateSurface` at `+0x18` (method index 6);
  - IDirectDrawSurface `Blt` at `+0x14` (method index 5);
  - IDirectDrawSurface `Lock` at `+0x64` (method index 25);
  - IDirectDrawSurface `SetPalette` at `+0x7c` (method index 31);
  - IDirectDrawSurface `Unlock` at `+0x80` (method index 32).
- The current provider inventory contains implementations for these methods. This is a static coverage check, not proof that their guest call arguments/HRESULTs are correct at runtime. Continue auditing descriptors, flags, surface ownership, and pixel format against the exact retail arguments.

### New opt-in method trace

The runtime now supports `RECOIL_DDRAW_METHOD_TRACE=1`. It logs DirectDraw interface and surface method indices plus guest arguments. This is separate from the existing `RECOIL_DDRAW_TRACE` diagnostics. Pair it with `RECOIL_EIP_TRACE=1` and `RECOIL_API_TRACE=1` to correlate guest call sites, method indices, and import calls.

Fish example (run from `runtime` after a local build):

```fish
set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_DDRAW_TRACE 1
set -lx RECOIL_DDRAW_METHOD_TRACE 1
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 2000000 --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" 2>&1 | tee /tmp/recoil-startup-trace.log
```

### Next task

1. Continue static review of `0x004a75f0 -> 0x004a77a0 / 0x004a7af0 -> 0x004aa0f0`.
2. Verify the IDirectDraw method argument counts and DDSURFACEDESC fields/flags at every observed CreatePalette/CreateSurface call.
3. Verify the surface Lock/Unlock, Blt, and SetPalette contracts against the actual callsite arguments; check for unsupported flags or incorrect success values.
4. Inspect the return values/branch conditions in `0x004a75f0` and `0x0042e330` to distinguish renderer setup failure from missing runtime behavior.
5. Use the new method trace on the next local probe. Do not infer execution from static call graphs.
6. Keep the branch isolated, preserve `[skip ci]`, and do not run CI.

**Validation status:** DirectInput acquired-state semantics and DirectDraw method-entry tracing are committed. The new trace has not been exercised locally. No `cargo fmt`, build, unit test, CI run, or retail guest execution was performed in this review.


## Legacy DDSURFACEDESC boundary fix — 2026-12-21

**Implementation commit:** `8ee35a5aff51506cea7aa8738ec9e645a06bc86c`  
**Regression-test commit:** `67e416f047d77b9ea58b01c5e3152888d836d7c1`.

Static retail disassembly of `0x004aa0f0` shows the game explicitly initializes its surface description with `dwSize = 0x6c` (108 bytes), then passes it to `IDirectDraw::CreateSurface`. The provider previously read `caps2` at offset `+108` unconditionally even though the legacy `DDSURFACEDESC` ends at offset 108. Its `GetSurfaceDesc` writer also wrote `caps2` at `+108` for any output structure whose size was only checked as 108 bytes. Both could access four bytes beyond a caller-provided legacy descriptor.

The fix:
- Reads the legacy `DDSCAPS` field at offset `+104` for a 108-byte `DDSURFACEDESC`.
- Reads the extended `caps2` field at `+108` only when `dwSize >= 124` (the supported `DDSURFACEDESC2` size).
- Passes the descriptor's actual `dwSize` to the descriptor writer and only writes the extended field for 124-byte-or-larger descriptors.
- Adds a boundary test whose 108-byte guest buffer ends exactly at the structure boundary, plus an extended 124-byte descriptor test.

This is a concrete memory-boundary correction based on the retail structure size. It is not yet validated by local Cargo execution.

### Updated next actions

1. Keep auditing the DirectDraw CreateSurface path using the real 108-byte descriptors from `0x004aa0f0`.
2. Check all descriptor field offsets, pixel-format masks, caps, and output-size handling in the 108-byte legacy and 124-byte extended forms.
3. Review surface Lock/Unlock and Blt argument semantics against retail callsites; method-entry tracing is now available through `RECOIL_DDRAW_METHOD_TRACE=1`.
4. Verify the next `0x0042e330` branch conditions and distinguish graphics setup failures from unsupported APIs.
5. No local format/build/test/retail execution or CI has been run for these changes. Preserve `[skip ci]`.


## DirectDraw 16-bit pixel-format preservation — 2026-12-21

**Implementation chain:** `9b78ca9` → `b7abde6` → `a584c10` → `3efd39d` → `e000d13` → `4852dd2` → `6ecf499` → `875c6c4` → `9b255e9` → `669ad74`.  
**README update:** `6b97240165520630b2387d670209963de7ebc52d`.

Further inspection of retail `0x004aa0f0` shows the game populates the `DDPIXELFORMAT` masks for 16-bit surfaces, including ARGB1555-style masks (`R=0x7c00, G=0x03e0, B=0x001f, A=0x8000`) and ARGB4444-style masks (`R=0x0f00, G=0x00f0, B=0x000f, A=0xf000`) on the corresponding branches. The previous provider retained only bit depth and hardcoded RGB565 for every 16-bit surface, so it discarded the retail channel layout.

The runtime now:
- Stores a `DdrawPixelFormat` with flags, bit count, and R/G/B/A masks on each `DdrawSurface`.
- Parses the masks from the legacy `DDSURFACEDESC` pixel format at offsets `+88`, `+92`, `+96`, and `+100`.
- Preserves the mask values when returning surface descriptions.
- Converts 16-bit pixels through the stored masks rather than assuming RGB565, including GDI GetDC/ReleaseDC staging conversions.
- Uses default RGB masks only when all three RGB masks are absent; explicit zero channel masks are otherwise retained.
- Adds tests for 108-byte descriptor parsing/writing, extended 124-byte caps2 handling, and ARGB1555/ARGB4444 pixel round trips.

This extends the prior descriptor-boundary correction. The retail callsite is statically disassembled evidence; the new code/tests have not been run locally, and no runtime rendering claim is made from this change.

### Remaining DirectDraw audit points

1. Confirm all 16-bit retail branches and masks from `0x004aa0f0`; don't assume the two observed formats are exhaustive.
2. Review `Blt`/color-fill operations for format-aware packing. The GDI conversion paths now use channel masks, but the generic fill path must be checked separately if retail uses it.
3. Confirm same-depth surface blits are between compatible pixel formats; if not, add explicit conversion or fail with a documented unsupported-format HRESULT.
4. Verify the 108-byte legacy descriptor and 124-byte extended descriptor behavior with local tests before the next guest probe.
5. Continue tracing `0x0042e330` and distinguish graphics setup failures from unsupported provider methods.

**Validation status:** static source review and regression tests were authored; no rustfmt, Cargo test/build, CI, or live retail guest execution has been performed.


## Follow-up: mask-aware surface model and trace compile correction — 2026-12-21

**Latest code commit:** `e282842a39d507acf014885d7da942cc056a7c35`.

The DirectDraw surface model now carries a `DdrawPixelFormat` (flags, bit count, and R/G/B/A masks) rather than reducing every descriptor to bit depth. The 16-bit GDI staging conversion uses the actual masks for decode and encode, preserving the retail ARGB1555/ARGB4444-style layouts while retaining RGB565 as the default only when a descriptor provides no RGB masks. `GetSurfaceDesc` writes the retained pixel format back to the caller.

Regression coverage now includes:
- legacy 108-byte descriptor parse/write with the buffer ending exactly at the descriptor boundary;
- extended 124-byte descriptor `caps2` read/write;
- custom mask preservation in descriptor output;
- ARGB1555 and ARGB4444 pixel round trips;
- existing RGB565 GDI staging conversion.

The opt-in DirectDraw method trace also had its method-name lookup corrected to cast the provider's `u8` method index to `usize`. This was found by static type review; it has not been confirmed by a Rust compiler in this environment.

### Important review caveats

- The code changes and regression tests are present remotely, but **no Cargo formatting, compilation, test execution, CI, or retail guest execution has occurred here**.
- The DirectDraw trace logs method entry and arguments; it does not itself guarantee an HRESULT/result trace for every early-return path. Correlate with EIP/API tracing.
- The GDI conversion paths are now mask-aware. Review the generic DirectDraw color-fill path separately if a retail callsite is found; it still needs its own format-specific audit.
- Raw Blt copies should be checked for source/destination format compatibility when the retail path creates multiple surfaces.

Next local validation must run `cargo fmt --check`, `cargo test --all-targets`, and `cargo build --release` before using the opt-in DirectDraw trace. Do not run CI; keep `[skip ci]`.


## Latest static review correction — 2026-12-21

**Latest code commit:** `b2eec2bbb6b605e9833ebf41856571c5463aec5f`.

During manual type review of the new pixel-format parser, a stale fallback assignment to an immutable local `bpp` was identified and removed. The parser always initializes a nonzero `DdrawPixelFormat` from the display depth before optionally replacing it with a valid descriptor pixel format, so the old zero-depth fallback was redundant. This is a static source correction only; the Rust compiler has not been run.

Before any further implementation, review the current `runtime/src/dispatch.rs` diff from the latest branch head as a whole. In particular, confirm all `DdrawSurface` constructors, `ddraw_surface_descriptor` tuple consumers, and `ddraw_write_desc_fields` callsites were updated consistently. Then run local `cargo fmt --check`, `cargo test --all-targets`, and `cargo build --release` when the user's PC is available. CI remains prohibited for this pass.


## Post-handoff static consistency pass — 2026-12-21

**Latest code commit after the previous handoff:** `2ce71f24f5ddea0e5688df1e81a90fd589b4cc2f`.

A final source-level consistency pass:
- Removed an unused `bpp` binding from the DirectDraw CreateSurface provider after the descriptor was upgraded to return a complete `DdrawPixelFormat`.
- Added explicit trailing commas to the newly wrapped DirectDraw provider match arms.
- Confirmed by source search that the DirectDraw descriptor writer callsites pass the actual structure size and a `DdrawPixelFormat`, and that the CreateSurface primary/backbuffer constructor calls pass the parsed pixel format.
- Confirmed the DirectInput provider method trace indexes its name table using `index as usize`.

This is still not a compiler validation. The branch must be checked locally before any claim that the changes compile or tests pass. The immediate next action is to run formatting, unit tests, and a release build locally; only then use the DirectDraw trace on the retail probe.

## 2026-12-21 — DirectDraw test validation and collaboration workflow

- Local validation was run from the correct checkout at `~/Desktop/HW/reco-recomp/runtime`; the earlier `~/Development/reco-recomp/runtime` path does not exist on this machine.
- `cargo fmt` and `cargo fmt --check` completed; `cargo test` compiled and ran 151 tests, with 150 passing and one failing:
  - `cpu::tests::directdraw_create_surface_creates_guest_surface_object`
  - Error: `GuestIo("DDPIXELFORMAT dwSize 0 is smaller than 32")`.
- Root cause in the test fixture: the embedded `DDPIXELFORMAT` begins at `DDSURFACEDESC + 72`, but the fixture initialized its flags at `+76` and bit count at `+84` without initializing `dwSize` at `+72`. The production parser's minimum-size validation should remain strict.
- Corrective fixture change: write `32` to `description + 72` before initializing the remaining pixel-format fields. Re-run the focused test, then `cargo test --all-targets` and `cargo build --release`. The reported command chain stopped at the failed test, so no successful release build or retail `boot-probe` result is established.
- The run emitted 18 warnings, including duplicate/unreachable match arms in `cpu.rs` and `dispatch.rs`; track these separately rather than mixing warning cleanup into the pixel-format fixture fix.
- **Working agreement:** for Recoil/reco-recomp tasks, the assistant should make the code and handoff-document changes directly in the active repository branch and commit/push them when repository tools permit. Do not merely give the user manual edit instructions. If direct repository modification is unavailable, state that limitation clearly. Keep `NEXT_CHAT_PROMPT.md` current with actionable handoff state. Never touch `main`; preserve branch safety and avoid force-push/reset/rebase or overwriting unreviewed local work.


## MFC42 ordinal 1168 / module-state implementation research — 2026-12-21

**Branch:** `runtime/v0-bootstrap`  
**Code baseline at start of this investigation:** `c00733feb9d2536dc629702de0fcc3cc4b0d5471` (latest branch commit observed before this documentation update; parent `5a61e88c47512c8811931944c01ef5eabb819e82`).  
**Retail input:** uploaded `Recoil.exe`, PE32 image base `0x00400000`.

### Runtime frontier

The latest user-run release probe used `--max-steps 100000` and executed 24,096 guest instructions. Native `messages.dll` process attach returned TRUE. The probe stopped before mutation at the first unresolved MFC import:

- Import identity: `mfc42.dll`, ordinal `1168`.
- Retail import thunk: `0x004c5d50` (`jmp [0x004cc19c]`).
- First known callsite: `0x0042e562`; after the call at `0x0042e567`, retail reads `[EAX+8]`.
- Other observed callsites: `0x0042e93c` and `0x004c81d8`.

The exact Ghidra export database entry is:

```xml
<EXPORT ORDINAL="1168" NAME="?AfxGetModuleState@@YGPAVAFX_MODULE_STATE@@XZ" PURGE="-1" COMMENT="" />
```

This identifies a zero-argument MFC C++ method returning `AFX_MODULE_STATE*`; the MSVC decoration indicates stdcall. Register the provider with zero stack arguments and stdcall semantics if implementing it in the guest dispatcher.

### Critical disassembly correction: 0x004c81d8 is AfxInitialize's helper path

Static disassembly of `0x004c81d8..0x004c821e`:

- `0x004c81d8` calls the MFC import thunk `0x004c5d50`.
- It writes the first argument's low byte to `[EAX+0x14]`.
- It writes the second argument to `[EAX+0x1040]`.
- It returns TRUE and performs `ret 8`.
- `0x004c8201` calls this helper with arguments `0` and `0x421`, then returns its original `this` pointer.
- `0x004c8219` loads `ECX=0x0056cc28` and tail-jumps to `0x004c8201`.

This matches the MFC 4.2 source for `AfxInitialize(BOOL bDLL, DWORD dwVersion)`: it calls `AfxGetModuleState()`, writes `m_bDLL`, and under `_AFXDLL` writes `m_dwVersion`. Therefore:

- `AFX_MODULE_STATE.m_bDLL` is at offset `+0x14`.
- `AFX_MODULE_STATE.m_dwVersion` is at offset `+0x1040` in this ANSI/32-bit layout.
- The observed value `0x421` is the MFC version passed by this retail initializer.
- `0x0056cc28` is the `this` pointer for the surrounding static object constructor, not the module-state pointer.

Do not interpret the write at `+0x1040` as proof that the getter itself always needs an allocation of precisely that size; it proves the returned state must expose that field at that offset, and the full structure extends beyond it.

### MFC source semantics established from 1992–1998 MFC source mirror

The MFC source mirror's `afxstate.cpp` provides the relevant implementation:

- `AfxGetAppModuleState()` returns `_afxBaseModuleState.GetData()`.
- `AfxGetModuleState()` checks the current `_AFX_THREAD_STATE::m_pModuleState`; if non-null it returns that override, otherwise it falls back to `_afxBaseModuleState.GetData()`.
- The base module state is a process-local `_AFX_BASE_MODULE_STATE` object derived from `AFX_MODULE_STATE`.
- Its constructor uses `AFX_MODULE_STATE(TRUE, AfxWndProcBase, _MFC_VER)` in the shared-MFC build, or `AFX_MODULE_STATE(TRUE)` otherwise.
- The base constructor initializes the runtime-class/factory list heads, registered-class flags, `m_bDLL`, version fields when present, and `m_bUserCtrl=TRUE`; other static-storage fields begin zeroed.

The MFC source mirror's `appmodul.cpp` matches the retail helper sequence exactly: `AfxInitialize(FALSE, _MFC_VER)` calls `AfxGetModuleState()`, writes `m_bDLL=FALSE`, and for `_AFXDLL` writes `m_dwVersion=dwVersion`. The retail immediate value `0x421` matches the MFC version constant expected by this code path.

The MFC source mirror's `appinit.cpp` confirms that `AfxWinInit` obtains the module state and sets both `m_hCurrentInstanceHandle` and `m_hCurrentResourceHandle` to `hInstance`. The retail caller's `[EAX+8]` read is therefore the expected `m_hCurrentInstanceHandle` access.

Microsoft TN058 describes the active module state as a per-thread context that changes at module boundaries and is restored when the managed scope ends. This reinforces that the provider should not blindly return an arbitrary pointer. For the current single-thread bootstrap, the initial expected path is the base application module state unless evidence shows a thread override was installed first.

### Provider design implications (not implemented yet)

1. Implement a stable guest-address representation of the MFC base module state, not a host pointer.
2. Preserve a per-thread current-state override slot if/when the runtime reaches `AfxSetModuleState`/thread-state setup; initial `AfxGetModuleState` should follow the base-state fallback when no override exists.
3. Initialize static-zero fields and the constructor-established values/list heads that are actually consumed; verify the exact ANSI MFC42 layout before defining a Rust layout or hard-coded offsets.
4. Ensure `m_hCurrentInstanceHandle` and `m_hCurrentResourceHandle` become the mapped guest module handle (`0x00400000`) through the correct MFC initialization path, rather than fabricating a host handle.
5. The returned object must cover the full MFC structure fields accessed by subsequent retail calls. The `+0x1040` write alone is not a complete size contract.
6. Add isolated dispatcher tests for zero-argument stdcall return, stable pointer, state-field initialization, and no guest stack corruption. Add memory-layout tests for offsets `+0x08`, `+0x0c`, `+0x14`, and `+0x1040`.
7. Re-run the retail probe only after local compilation/tests are available. Do not claim boot from the current frontier.

### Next investigation steps

- Verify whether MFC's current thread override is initialized before the failing call in the actual guest path; inspect MFC TLS initialization and the retail call stack/return address at the import boundary.
- Derive the exact MFC42 ANSI `AFX_MODULE_STATE` size and relevant member offsets from the matching headers/source, including optional OLE/OCC/DAO configuration. Avoid using an arbitrary 0x1044 or 0x2000 allocation as a claimed exact structure.
- Trace `0x0042e562` in the actual runtime stack to confirm the caller and confirm that `AfxWinInit` has already populated the instance/resource handles before this point.
- Inspect the next MFC imports likely to be reached after ordinal 1168, and implement only explicit, evidence-backed providers.
- Keep CI disabled until Jan 1; do not run GitHub Actions. Preserve `[skip ci]` on commits. Do not spend DeepSeek API budget without explicit approval.

**Validation:** static disassembly and source comparison only. No repository code change, local Cargo validation, or new guest execution was performed during this investigation. The previously reported 100k probe remains the latest runtime evidence.

**Research sources:** Microsoft MFC TN058; MFC 4.2 source mirror files `afxstat_.h`, `afxstate.cpp`, `appmodul.cpp`, and `appinit.cpp`; Ghidra Win32 `mfc42.exports`; retail `Recoil.exe` disassembly. These are research references, not vendored dependencies.


## Correction: first AfxGetModuleState call is the global MFC initializer — 2026-12-21

A follow-up search of the uploaded retail `Recoil.exe` corrected the earlier uncertainty about which callsite produces the current unresolved-import stop.

- The PE section table maps file offset `0xD8204` to `.data` VA `0x004DA004`.
- The DWORD at file offset `0xD8204` is `0x004C8214`, the first pointer in the initializer pointer array beginning at `0x004DA004`.
- `0x004C8214` jumps to `0x004C8219`; that thunk sets `ECX=0x0056CC28` and jumps to `0x004C8201`.
- `0x004C8201` calls `0x004C81D8` with arguments `FALSE` and `0x421`.
- `0x004C81D8` calls the `AfxGetModuleState` import thunk at `0x004C5D50`, then writes `m_bDLL=FALSE` at `+0x14` and `m_dwVersion=0x421` at `+0x1040`.

This is the MFC `AfxInitialize(FALSE, _MFC_VER)` initializer path, and it is invoked from the executable's global initializer array. Therefore the observed `EIP=0x004C5D50` failure is most likely the early global-initialization call from `0x004C81D8`, not yet the later `InitInstance` call at `0x0042E562`. The runtime output did not include the guest stack's top return address, so confirm it by reading `[ESP]` at the failure boundary; expected return address for this callsite is `0x004C81DD`.

**State initialization consequence:** the provider must return a stable base MFC module-state object during global initialization. At this point the constructor-established defaults apply; do not pre-fill `m_hCurrentInstanceHandle` or `m_hCurrentResourceHandle` with the EXE base merely because the later `InitInstance` code reads them. MFC's later `AfxWinInit` path is responsible for setting those handles to `hInstance`. The first initializer then overwrites `m_bDLL` with FALSE and `m_dwVersion` with `0x421`.

The earlier provider-design step that suggested initializing the instance/resource handles immediately from `crt.main_module_base` is superseded by this correction. Preserve zero-initialized handle fields until the actual `AfxWinInit` path writes them. The 100k probe remains the latest runtime execution evidence; no boot or InitInstance entry is established by it.


### Follow-up: initializer's second import is the already-supported MSVCRT _setmbcp

The IAT slot used by the helper after its state writes is `0x004CC5E0`. Parsing the retail PE import directory identifies it exactly as `MSVCRT.dll!_setmbcp` (not `SetErrorMode`). The helper pushes `-3` before calling it, matching MFC's `_MBCS` branch in `AfxInitialize(FALSE, _MFC_VER)`, where `_setmbcp(_MB_CP_ANSI)` is invoked and `_MB_CP_ANSI == -3`.

The current runtime already registers `MSVCRT.dll!_setmbcp` as `InternalProvider::CrtSetMbCp` at synthetic address `0x7FFE00C0`, and records the selected code page in `CrtState.mb_codepage`. Thus the only missing provider on this first initializer path is `MFC42.dll!#1168 AfxGetModuleState`; after it returns a valid state pointer, this helper's subsequent `_setmbcp(-3)` call has an existing provider.


## MFC42 ordinal 1168 bootstrap provider added — 2026-12-21

**Latest implementation commits:**
- `8f8cb9aadaa3964a986c6dbdceae19e351a919f8` — add MFC42 module-state provider and regression test.
- `9e96d12b9dd871d0cc23ce0794bfd60f458b4820` — register the fallback provider in `probe_file`.
- `14964d3e4cc354e6450d03264d22bc191bde8dd3` — move its synthetic address to avoid DirectInput method slots.

### Implemented

- Added `InternalProvider::MfcGetModuleState` for `MFC42.dll` ordinal `1168`, with zero-argument stdcall convention.
- Added `CrtState.mfc_base_module_state` to retain one stable guest allocation across calls.
- Added `register_bootstrap_mfc42`, using synthetic guest address `0x7FFE09B0`.
- `probe_file` registers this fallback only when the caller has not explicitly supplied a native `MFC42.dll` module. An explicit native MFC image therefore retains precedence and does not collide with the fallback export.
- The provider allocates a `0x1100`-byte guest storage envelope (an over-allocation for bootstrap use, **not** a claim about exact `sizeof(AFX_MODULE_STATE)`) and initializes the confirmed MFC42 base-state fields:
  - `+0x14` `m_bDLL = TRUE` (base-state constructor default; the retail `AfxInitialize(FALSE, 0x421)` initializer overwrites it).
  - `+0x38` `m_bUserCtrl = TRUE` (constructor default).
  - `+0x1040` `m_dwVersion = 0x421` (shared MFC base-state constructor version).
  - `+0x04` current application pointer and `+0x08/+0x0c` instance/resource handles remain zero at this early global-initializer stage; later constructors / `AfxWinInit` must establish them through their real paths.
- Added a unit test checking the provider returns a stable guest pointer, preserves the expected initial fields, leaves the app/instance/resource fields zero, and does not allocate a second state on repeat calls.
- The chosen address `0x7FFE09B0` follows the DirectInput device method range (`base 0x7FFE0940`, 27 methods, last slot `0x7FFE09A8`) and avoids its registrations.

### Deliberate limitations / review items

- This is a narrow bootstrap provider for the first observed MFC42 getter call, not a full MFC42 implementation.
- The backing storage is zero-filled by the guest allocator. The MFC `CNoTrackObject` vtable pointer and `m_pfnAfxWndProc` at `+0x103c` are not yet represented; neither is a per-thread `_AFX_THREAD_STATE` override. Add these only when the retail call path demonstrates they are needed, or load the matching native MFC42 DLL explicitly.
- Do not initialize instance/resource handles in this provider. The first observed call is the global `AfxInitialize(FALSE, 0x421)` initializer, before the later `AfxWinInit` handle assignment.
- The initializer's next import is already supported: `0x004CC5E0` is `MSVCRT.dll!_setmbcp`, called with `-3` (`_MB_CP_ANSI`) and handled by `InternalProvider::CrtSetMbCp`.

### Validation status

**No local Rust formatting, compilation, unit tests, release build, or retail guest probe has been run for these commits. No GitHub Actions/CI was run.** These changes were made through the repository connection only. Preserve `[skip ci]` and wait for local validation before claiming the provider works.

### Next local validation and probe

1. Run `cargo fmt --check`.
2. Run the focused `mfc42_get_module_state_returns_stable_initialized_guest_storage` test, then `cargo test --all-targets`.
3. Run `cargo build --release`.
4. Re-run the 100k-step retail `boot-probe` without CI. At the prior boundary, expected stack return address for the first getter call is `0x004C81DD` (`[ESP]` at the unresolved thunk); verify that this is the callsite before treating the earlier callsite inference as runtime-confirmed.
5. Confirm the global initializer continues through its `m_bDLL` / `m_dwVersion` writes and `_setmbcp(-3)`. Record the next exact unresolved import or CPU boundary. Do not claim `InitInstance` entry until the guest reaches `0x0042E520` and the callback trace confirms it.


## Upstream reuse investigation — 2026-12-21

The user has confirmed that upstream licensing review is complete and has directed an upstream-first implementation strategy. Do not spend time re-litigating licenses; preserve upstream notices/provenance as appropriate while adapting code to Recoil's runtime.

### First upstream target: retrowin32

Repository: https://github.com/evmar/retrowin32

Inspected current upstream structure and source:
- `x86/`: reusable 32-bit x86 interpreter, basic-block cache, register/FPU model; uses `iced-x86` 1.17.0.
- `win32/src/machine_unicorn.rs`: an alternative Unicorn Engine x86-32 backend, including memory mapping, register access, FS/GDT setup, syscall hooks and guest callback handling.
- `win32/src/machine_emu.rs`: interpreter backend and the guest-to-host syscall boundary.
- `doc/shims.md`: documents synchronous and asynchronous guest callback bridging.
- `win32/dll/ddraw/`, `dinput/`, `dsound/`, `winmm/`, `user32/`, `gdi32/`, `kernel32/`, and `ole32/`: concrete Windows subsystem implementations to compare and selectively port.

Important architecture finding: retrowin32 already has both a custom interpreter and a Unicorn backend. Its Unicorn backend maps guest memory into Unicorn and traps at a synthetic syscall instruction; its shim layer supports guest callbacks through async futures. This is directly relevant to Recoil's current synthetic-provider dispatcher and pending-callback machinery, but it is not a drop-in replacement because Recoil has a separate `MappedImage`, `GuestMemory`, and `GuestCallRegistry` model.

### First adopted component: iced-x86 instruction decoding

- Added the upstream-used `iced-x86 = 1.17.0` dependency to `runtime/Cargo.toml`.
- Added an Intel-syntax disassembly helper to `runtime/src/cpu.rs`.
- Unsupported-opcode stop output now includes the decoded instruction text when bytes are available.
- Added a focused decoder regression test for `PUSH EBP`.

This is diagnostic reuse, not yet a replacement CPU execution backend. It should make the next unsupported retail instruction actionable instead of reporting only its first opcode byte.

### Next implementation targets

1. Validate the iced-x86 integration locally; update Cargo.lock through Cargo on the user's machine, then run `cargo fmt --check`, focused test, `cargo test --all-targets`, and `cargo build --release`. Do not run CI.
2. Evaluate retrowin32's x86 interpreter as a source for expanding Recoil's current opcode semantics. Port individual instruction families with regression tests, or port the CPU core behind an adapter if the memory abstraction cost is acceptable.
3. Prototype the retrowin32 Unicorn backend against Recoil's guest address regions and synthetic provider hooks. Do not replace the current interpreter until register/stack/FS state and API-dispatch parity are demonstrated.
4. Compare retrowin32's DirectDraw COM/surface implementation with Recoil's existing DirectDraw providers; port only concrete missing or incorrect semantics, retaining Recoil's guest-memory and provider contracts.
5. Revisit DirectInput, DirectSound and WinMM similarly when their call paths become relevant.

Keep `runtime/v0-bootstrap`; never touch `main`. Preserve user-local changes. Keep CI disabled until Jan 1 and use `[skip ci]` on commits.


### Dependency lock and validation note — 2026-12-21

- Added `iced-x86 = "1.17.0"` as a direct runtime dependency; the lockfile resolves it to `iced-x86 1.20.0` with `lazy_static 1.4.0`, matching the versions/checksums present in retrowin32's current Cargo.lock.
- The lockfile was updated remotely to include those package records. Cargo has not regenerated or validated it locally; the user's next Cargo run must confirm the lockfile is accepted.
- The disassembler helper reads up to 15 executable bytes, shrinking the window near section boundaries, and reports Intel syntax at the unsupported guest EIP. The regression test expects `PUSH EBP` to decode as `push ebp`.
- No formatting, compile, unit tests, release build, or retail probe has been run after this change. Do not claim it compiles until locally verified.


### x86 instruction reuse — PUSHA/POPA — 2026-12-21

- Inspected retrowin32's `x86/src/ops/stack.rs` and `x86/src/ops/table.rs`. Its interpreter explicitly implements 32-bit `PUSHAD` and `POPAD` semantics, including saving the pre-instruction ESP value and skipping that saved slot during POPAD.
- Ported the same architectural semantics into Recoil's existing interpreter as opcodes `0x60` (PUSHA/PUSHAD) and `0x61` (POPA/POPAD), using Recoil's checked guest-stack accessors.
- Added a regression test that checks stack layout, register restoration, ESP restoration, and confirms POPAD ignores a deliberately corrupted saved-ESP slot.
- Commit: `ad88828df1947a1584234f9dfc4317aa4c63267b` — `feat: implement x86 PUSHA and POPA [skip ci]`.
- This is a narrow semantics port, not adoption of retrowin32's whole CPU. Recoil's checked guest-memory model, FS base, exception state and provider callbacks remain authoritative.
- Not locally formatted, compiled or tested; no CI was run. Validate before claiming the new opcodes execute correctly.

### Upstream subsystem comparison

- Recoil's current DirectDraw provider is materially more complete than retrowin32's DirectDraw implementation in several areas: Recoil already tracks surfaces, palettes, locks, blits, pixel formats, DC staging and loss/busy status. Do not replace it wholesale.
- retrowin32's DirectSound implementation is intentionally disabled by default and has only a narrow software-buffer subset. It is not a safe wholesale replacement for Recoil audio.
- The useful upstream value currently is its instruction semantics and CPU design, plus selective API ideas—not blindly replacing more advanced Recoil subsystems with simpler stubs.


### x86 instruction reuse — status/DF operations — 2026-12-21

- Ported retrowin32's documented `SAHF`, `LAHF`, `CLD` and `STD` semantics into Recoil's interpreter:
  - `SAHF` transfers SF/ZF/AF/PF/CF from AH while preserving unrelated EFLAGS.
  - `LAHF` transfers those status flags into AH and sets reserved bit 1.
  - `CLD` clears DF; `STD` sets DF.
- Added a regression test covering status-flag transfer and direction-flag toggling.
- Commit: `b497f187061b610879d7bc3b0c566447c8ee6a39` — `feat: implement x86 status flag instructions [skip ci]`.
- Alongside the preceding PUSHA/POPA port, these are small instruction-family ports from retrowin32's `x86/src/ops/flags.rs` and `x86/src/ops/stack.rs`. They remain adapted to Recoil's EFLAGS representation and checked guest memory.
- Still not locally compiled or tested; no CI was run.


### x86 instruction reuse — BSWAP — 2026-12-21

- Ported retrowin32's BSWAP semantics for `0F C8`–`0F CF` into Recoil, covering EAX through EDI.
- Uses Rust's `u32::swap_bytes`; flags remain untouched as required.
- Added a regression test for EAX and EDI byte reversal.
- Commit: `2fb0ae9f5ee8290e972633216680a6da03cb30dc` — `feat: implement x86 BSWAP instruction [skip ci]`.
- No local formatting, compilation, tests or CI have been run.


### PUSHA/POPA operand-size correction — 2026-12-21

- Follow-up audit caught an important edge case: the initial PUSHA/POPA port handled only the default 32-bit operand size.
- Updated both opcodes to honor the `0x66` operand-size override. The 16-bit forms now push/pop AX,CX,DX,BX, original SP, BP,SI,DI in the architectural order, preserve upper halves of general-purpose registers, and skip the saved SP slot during POPA.
- Added a separate 16-bit regression test for stack layout, register preservation and ESP restoration.
- Commit: `32ab74b3549e0888a0ccfc01b5dcc05683649297` — `fix: honor operand-size override for PUSHA POPA [skip ci]`.
- Still requires local formatting, compilation and test validation.


### x86 instruction reuse — multi-byte NOP — 2026-12-21

- Added support for the `0F 1F /0` multi-byte NOP family, decoding and consuming its ModRM/SIB/displacement bytes without memory access or flag changes.
- Rejects nonzero ModRM reg fields rather than treating reserved encodings as NOP.
- Added a regression test for the common five-byte `0F 1F 44 00 00` form, checking EIP, registers and EFLAGS.
- Commit: `c2ec79538be2308a051d8a63981e5a0733307592` — `feat: support x86 multi-byte NOP [skip ci]`.
- No local formatting, compilation or tests; no CI run.


### x86 instruction reuse — CMPXCHG/XADD — 2026-12-21

- Ported retrowin32's `CMPXCHG` and `XADD` semantics into Recoil:
  - `0F B0`: byte CMPXCHG.
  - `0F B1`: 16-/32-bit CMPXCHG, selected by operand-size override.
  - `0F C1`: 16-/32-bit XADD, selected by operand-size override.
- CMPXCHG computes subtraction flags from the accumulator and destination; on equality it stores the source, otherwise it loads the destination into AL/AX/EAX.
- XADD computes addition flags, stores the sum in the destination and the old destination in the source register.
- Added tests for byte and dword compare-failure, dword compare-success, dword XADD, and 16-bit XADD preserving upper register halves.
- Commit: `4488d3d649a7c59b34ea7c803de14af31412f709` — `feat: implement x86 CMPXCHG and XADD [skip ci]`.
- Follow-up cleanup commit: `3b14f76b8d3f2e926c2fd386b539a3b08e38265b` — `style: simplify byte CMPXCHG flags calculation [skip ci]`.
- No local formatting, compilation or tests; no CI run. These instruction additions need the complete local validation pass before relying on them.

## Expanded Recoil ecosystem and runtime research — 2026-12-21

The upstream review is no longer limited to retrowin32. The following repositories were inspected directly (README plus selected source/docs); distinguish documented project claims from independently reproduced results.

### Same-game implementation: rustcoil

Repository: https://github.com/RadiatorTwo/rustcoil

Inspected: `README.md`, `PLAN.md`, `CLAUDE.md`, `Cargo.toml`, `crates/win32/src/setup.rs`, and its shared framework `recomp_kit` documentation.

- rustcoil is a native recompilation, not an emulator. It uses `recomp_kit` to lift the player's Recoil executable to native code with Cranelift and rebuilds Windows/DirectX/Glide/audio/input services in Rust.
- Its README documents Windows and Linux support, own-copy input (CD image, copied CD files, or installed folder), automatic first-run setup, and release packages. It explicitly labels the project work in progress.
- Its PLAN records that the port currently targets the Glide executable (`recoil3dfx.exe`), not the DirectDraw `Recoil.exe` used by this runtime branch. The Glide route avoids the software-renderer MMX routines and has a mature OpenGL/Glide backend.
- Important MFC/CRT strategy: rustcoil loads the game's own `MFC42.DLL`, `MSVCRT.DLL`, and `MSVCP50.DLL` as guest modules, combines them with the EXE image, resolves inter-module exports, and compiles their functions together. Its PLAN reports 24,076 combined functions at the recorded checkpoint. This is a strong alternative to implementing all MFC behavior as Rust shims.
- Its PLAN records the MFC window layer work (GDI objects, window classes, CBT hooks, subclassing, resources, menus, file APIs) and the first startup stop at USER32 `GetSysColor`; this is useful evidence for the shape of the startup boundary.
- It also documents a working main menu, first mission, audio, videos, saves and Linux support in the README/PLAN. These are project-reported milestones, not reproduced by this runtime branch.
- Its setup implementation has a valuable safety pattern: known executable SHA-256 validation, staged `.part` writes, EXE copied last, and explicit no-delete behavior. Reuse the defensive patterns if adding a setup/asset staging path; do not transplant unrelated setup UI.

**Decision:** rustcoil is now the highest-priority technical reference for guest DLL loading, import/export resolution, CRT/MFC initialization, Win32 windowing, and Linux host integration. It is not a drop-in replacement: its current target executable is the Glide build and its runtime architecture is Cranelift recompilation, while this branch currently maps and interprets the DirectDraw executable.

### Same-game implementation: sp00nznet/recoil-recomp + pcrecomp

Repositories:
- https://github.com/sp00nznet/recoil-recomp
- https://github.com/sp00nznet/pcrecomp

Inspected: upstream Recoil README, `src/runtime/host.c`, `src/runtime/sound.c`, and pcrecomp native32 headers/runtime search results.

- This Recoil project uses static x86-to-C lifting and pcrecomp's 32-bit `native32` runtime. Its README reports the DirectDraw 2 / Direct3D 2 path routed through a D3D11-backed `gpu3d/d3d6` layer, with the first mission reached on Windows WARP in a VM.
- The documented build lifts 6,850 functions (4,549 bodies plus 2,301 alias stubs) and reports zero unsupported instructions at that checkpoint. It loads the game's own MFC42/MSVCP50 and binds imports to Windows/DirectX/game DLLs; guest functions run as lifted C.
- `host.c` demonstrates a narrow COM interception point: after `DirectDrawCreate`, it attaches the returned object to `d3d6_attach`. The DirectSound tap also accounts for the engine creating DirectSound through `CoCreateInstance(CLSID_DirectSound)`, not only `DirectSoundCreate`.
- `sound.c` demonstrates a useful diagnostic technique: hook the DirectSound buffer vtable's `Play`, snapshot buffer contents at playback time, and mix them into a WAV timeline. This is a diagnostic tap, not an audio backend to copy wholesale.
- pcrecomp `native32` exposes guest module mapping, import binding, guest entry invocation, export lookup, shim lookup, and guest ABI ranges. Search results also identify dedicated SEH, C++ EH, registry, DirectInput and x87 bridge components. Inspect exact files and contracts before adapting any of them.
- This route is Windows-hosted and uses native Windows APIs/DirectX; it is not a direct Linux runtime. Its strongest value is the same-game DirectDraw path, import/ABI/SEH design, and exact call-path evidence.

**Decision:** compare the existing Recoil Rust COM/provider model against the pcrecomp `native32` and `d3d6` contracts. Do not replace Recoil's DirectDraw provider blindly; Recoil already has its own guest-memory-safe surfaces/palettes/locks/blits model. The pcrecomp path is a reference for missing semantics and for the long-term option of lifting rather than interpreting the whole EXE.

### Framework: recomp_kit

Repository: https://github.com/RadiatorTwo/recomp_kit

- The framework is a reusable Rust native-port kit: x86-to-Cranelift lifting (including x87 and self-modifying-code support), Win32/DirectDraw/Direct3D/DirectSound/DirectInput/DirectShow/DirectPlay/Glide, tools, and game-specific hook points.
- Its guide explicitly recommends adding each missing instruction with a test, then carrying generally useful instruction support back to the shared framework.
- Its import guidance says inspect sibling ports before implementing APIs; game-specific imports belong in the game layer.
- Its architecture and code are a more mature alternative to expanding the current interpreter indefinitely. The cost is a major architecture migration: recompilation/lifting, function discovery, guest DLL combination, and host ABI integration.
- Do not attempt a wholesale switch during the current bootstrap. First extract a compatibility inventory: x86 instruction coverage, FPU semantics, PE/DLL loading, callback/SEH behavior, and API subsystem coverage.

### Patch-only reference: recoil-patch

Repository: https://github.com/DustTheory/recoil-patch

- README documents widescreen/HUD and no-CD patches for the DirectX build; it does not support the 3dfx/Glide executable.
- Treat it as a narrow reference for known binary locations and behavior only. Do not make binary patching the runtime architecture.

### Updated upstream priority

1. **rustcoil / recomp_kit:** guest DLL loading, MFC/CRT, x86 lifting, Win32 windowing, Linux-native port patterns.
2. **sp00nznet/recoil-recomp / pcrecomp:** exact DirectDraw build behavior, DirectDraw2/Direct3D2 integration, native32 ABI/SEH/import binding, DirectSound COM creation.
3. **retrowin32:** individual x86 instruction semantics, interpreter architecture, guest callback patterns, and selective Win32 API comparisons.
4. **recoil-patch:** isolated compatibility behavior only.

Do not start a wholesale framework replacement based on README claims. Pin the exact upstream commits, inspect the concrete implementation, map its ABI and memory assumptions to Recoil's types, and port one vertical slice with tests. The next high-value slice is a guest-DLL/export model spike, because it may eliminate a large amount of hand-written MFC compatibility work.

### Branch and validation discipline

- Continue only on `runtime/v0-bootstrap`; never touch `main`.
- CI remains disabled until 2027-01-01. Use `[skip ci]` on commits.
- No claims of compilation, test success, or retail boot without actual local execution evidence.
- Preserve local changes and the separate `reco-1999` research checkout.

## Native guest DLL dependency linking hardening — 2026-12-21

A source audit after the expanded upstream review found that the branch already had an explicit native PE32 guest-module path (boot-probe --module DLL=path), but its loader was not yet dependency-aware. It mapped modules in CLI order and only resolved the primary executable's imported exports. A supplied MFC42/MSVCRT/MSVCP50 set could therefore bind a dependent DLL's imports to fail-closed traps even when the dependency DLL was also supplied.

Commits on runtime/v0-bootstrap:

- ad366675cba3666916de4f2d5b814647cf502616 — derive a dependency order from each supplied PE32 module's import directory, rather than trusting CLI order. Reject duplicate normalized module names, cap the supplied module set at 256, and report dependency cycles/out-of-range graph edges.
- 9cd62e72500700bed20e8dcc1193e90ce168b514 — refactor the graph walk into a pure helper and add tests for dependency-first ordering, cycles, and invalid dependency indices.
- 21dc697a6ad0ad18f17fb552450e11b2b12405b7 — resolve native module imports against already-loaded dependency exports by exact name or ordinal; register the resulting guest VA as a native guest function or data address before binding the dependent module's IAT. Generalize primary executable export resolution to names and ordinals. When a native MSVCRT or MSVCP50 is explicitly supplied, do not pre-register the reduced bootstrap fallback for that same DLL, so real guest exports can own those identities.
- 3884a6c81794e40cc34bc3071c4beac61df06dff — pass dependency state through the optional messages.dll side-load path and normalize MFC42 detection.
- 99df3030a73f3c3885f509812be7e19f7232fba2 — add a regression test for registering a native guest export at its actual guest VA with the exact import identity.

The loader now:
1. Inspects supplied module imports and orders configured dependencies before dependents.
2. Maps the dependency module at its PE preferred base.
3. Resolves dependent imports from that already-mapped module's export table, including ordinal-only exports.
4. Binds the dependent module's IAT only after those real exports are registered; unresolved imports remain explicit synthetic traps.
5. Registers the current module's primary-EXE imports and named exports for the existing GetProcAddress model.
6. Invokes native module process attach before the primary EXE entrypoint, as already implemented.

Current deliberate limitations:
- Forwarded exports are rejected; forwarder resolution is not implemented.
- Cyclic native-module import graphs are rejected rather than handled with a two-phase map-all/resolve-all loader.
- Only configured native modules plus the existing optional messages.dll side-load are mapped; this is not a general Windows loader.
- The module dependency parser currently reads each supplied DLL once for ordering and again for loading. This is acceptable for the small bootstrap set but can be cleaned up later.
- No native DLL process attach, MFC callback, or Recoil boot result has been executed in this environment.

Validation status: source was re-fetched after each commit and the helper, dependency resolution path, conditional CRT fallback registration, all three loader call sites, and focused tests were inspected. No cargo fmt, compilation, tests, release build, local guest execution, or CI was run. Keep CI disabled until 2027-01-01. The next local validation should run cargo fmt --check, cargo test --all-targets, and cargo build --release, then test the exact retail MFC42/MSVCRT/MSVCP50 modules in dependency-unsorted CLI order to verify the loader sorts and links them correctly. Do not claim success until that trace is observed.

## Broader Windows/runtime project comparison — 2026-12-21

Additional source-level review beyond the same-game Recoil projects:

### Wine

Repository: https://github.com/wine-mirror/wine

Inspected: top-level README, dlls/ntdll/loader.c, dlls/ddraw/ddraw.c and dlls/dsound/dsound.c.

- Wine separates PE loading from Windows API implementation: its README describes a Windows binary loader plus Win32 API libraries implemented over Unix/X11/macOS.
- ntdll loader source has explicit load_dll and process_attach stages. LdrLoadDll calls load_dll, then process_attach. process_attach recursively walks dependency nodes before invoking a module entrypoint; it marks modules LOAD_IN_PROGRESS / PROCESS_ATTACHED to avoid recursive attach loops.
- It has separate named and ordinal export resolution paths, and maintains module/load-order structures. This is a much stronger reference than a simple topological sort for a general loader.
- Wine DirectDraw and DirectSound are full COM implementations. DirectSoundCreate validates output/aggregation parameters, creates the interface, then initializes it. The same-game pcrecomp observation about CoCreateInstance is still important: Recoil may take the COM activation path instead of DirectSoundCreate.
- **Use:** compare loader ordering, recursive/cyclic dependency handling, attach failure cleanup, export resolution, and exact COM method behavior. Do not transplant Wine wholesale; Recoil's current guest-memory model and provider boundary are intentionally smaller and different.

### ReactOS

Repository: https://github.com/reactos/reactos

Inspected: README, dll/ntdll/ldr/ldrinit.c and dll/ntdll/ldr/ldrutils.c.

- ReactOS is a Windows NT-compatible operating system, not a focused game runtime.
- LdrpLoadDll handles module name/extension normalization and invokes initialization routines when requested and when the loader database is ready. If initialization fails, it unloads the DLL.
- LdrpRunInitializeRoutines iterates the loader's initialization-order list and invokes module entrypoints with exception handling.
- **Use:** cross-check Windows loader sequencing and failure cleanup, especially when comparing our process-attach behavior against Wine. It is not a sensible source for copying an entire kernel/loader subsystem into Recoil.

### DOSBox Staging and 86Box

Repositories:
- https://github.com/dosbox-staging/dosbox-staging
- https://github.com/86Box/86Box

Inspected: project READMEs and stated scope.

- DOSBox Staging is a DOS-focused continuation of DOSBox. It is not a Win32 PE/DLL loader reference for this target.
- 86Box is a low-level x86 PC emulator that emulates CPU generations and hardware/peripherals to run complete operating systems. It could be a useful independent baseline for old hardware/peripheral behavior, but it is far heavier than the current targeted runtime and does not solve our native Linux Win32 API layer.
- **Use:** neither is a direct implementation donor for the current boot path. Keep them as optional full-system comparison environments, not as architecture candidates.

### Updated project-reference conclusions

- Same-game guest DLL/recomp work remains the most valuable source of concrete Recoil behavior.
- Wine is the best general reference for loader dependency graphs, attach recursion/cycles, and COM semantics.
- ReactOS is a useful second implementation for loader sequencing and failure handling.
- retrowin32 remains the best narrow interpreter reference.
- DOSBox Staging and 86Box are not candidates for replacing this targeted runtime.
- No dedicated Recoil mod-loader framework was established by this search. recoil-patch is a narrow patch project, not evidence of a general mod API. Keep mod support research separate from loader boot work until the game’s asset lookup and override paths are mapped.

No additional code was ported from these broader projects in this pass. The source review is recorded to guide later targeted comparisons.

## Recoil asset/mod override research — 2026-12-21

A targeted search for Recoil mod support found no general-purpose mod loader, but it did find a concrete, narrow file-override pattern in DustTheory/recoil-patch and a canonical game-directory layout in sp00nznet/recoil-recomp.

### Existing file override precedent: recoil-patch

Inspected:
- https://github.com/DustTheory/recoil-patch/blob/master/include/patch.h
- https://github.com/DustTheory/recoil-patch/blob/master/src/patch/patch.c
- https://github.com/DustTheory/recoil-patch/blob/master/tools/patch-builder/widescreen_patch.py
- https://github.com/DustTheory/recoil-patch/blob/master/scripts/build.sh

The patch defines ImageOverrideEntry with a logical image name, target render width, and replacement file. Its loadImageOverride hook:
- Matches the requested logical image name and current render width.
- Builds a path under the game directory's patch-assets folder.
- Opens the replacement through the game's own CRT fopen import.
- Decodes it through the original game's image loader.
- Falls back to the original loadImage(name) if the override is absent or cannot be decoded.

The patch-builder scans the executable for calls to the original loadImage function and rewrites their relative call targets to loadImageOverride. Build scripts convert source PNGs into the game's expected binary image format under patch-assets.

This is an actual file-based image override mechanism, but it is narrowly scoped to widescreen menu assets (topstrip/iconback). It is not a general ZBD archive override system and should not be described as one.

### Canonical game data layout: sp00nznet/recoil-recomp

Inspected:
- https://github.com/sp00nznet/recoil-recomp/blob/main/tools/gamefiles.py
- https://github.com/sp00nznet/recoil-recomp/blob/main/src/runtime/host.c

The setup helper stages the player's own files into a game directory without running the installer or touching the registry. Its required-file list includes Recoil.exe, mfc42.dll, MSVCP50.DLL, Ir50_32.dll, zbd/image.zbd, zbd/m1/gamez.zbd, and video/intro_01.avi. Its extraction path uses pcrecomp's InstallShield/ISO tools, then copies video files beside the game.

The runtime sets the process working directory to the game directory because Recoil opens zbd, maps and video relative to its own folder. This is important: a future mod layer must preserve the game's relative-path expectations, not merely point the asset decoder at an arbitrary absolute directory.

### Proposed mod-support direction — research only, not implemented

1. Keep the original game directory immutable as the base layer.
2. Add a separate user-controlled mods/overlay directory with explicit priority and an allowlisted relative-path namespace (initial candidates: zbd/, maps/, video/, and selected standalone UI assets).
3. Resolve an override first, then fall back to the original file path exactly as recoil-patch does for individual images.
4. For ZBD archives, do not assume a loose-file override is equivalent to archive-member override. First map the game's actual archive open/member lookup path and confirm whether it supports replacement of individual members, whole archive replacement, or only fixed paths.
5. Keep mod resolution deterministic and observable: log the winning source path, preserve the original file on misses, and reject path traversal/absolute paths from mod manifests.
6. Treat executable/DLL replacement as a separate, explicitly trusted extension mechanism; ordinary asset mods should not be allowed to replace code modules.

No generic mod framework was found in the searched projects. The current useful precedent is the patch-assets table and original-loader fallback, plus the separate game-directory staging model. Do not implement a mod loader until the asset path and ZBD member lookup call graph is mapped.

## Native PE export alias compatibility — 2026-12-21

A follow-up audit of the native DLL linker found an ordinary PE compatibility case that the first implementation rejected: multiple export names/ordinals can legally point to the same function RVA or data RVA. The original provider registry required every callable address and every data address to be unique, which could make a valid native MFC/CRT DLL fail to load even though each IAT identity was distinct.

Commits on runtime/v0-bootstrap:

- `9d993b16bc0dd41c284dabc27aa1ebfb57af709e` — allow multiple native guest export identities to share one function VA while preserving identity-specific IAT registrations. Reverse lookup of a direct address keeps one canonical identity; IAT resolution validates the requested identity's own registration and accepts aliases only when both registrations resolve to the same native guest address. Synthetic host providers remain unique and cannot be aliased onto native guest functions.
- `1f7028c232e386057619fea04f43daa372781795` — allow multiple native data export identities to share the same guest storage address, while still rejecting a data export that collides with a callable provider address.

Added focused tests:
- `native_guest_export_aliases_share_an_address_but_keep_iat_identity` — two import identities share one guest function VA and both resolve through their own IAT identities.
- `native_guest_data_export_aliases_share_storage_address` — two data identities share one guest storage VA.

Validation is source-level only. No cargo fmt, compile, test, or runtime execution was performed. The current provider registry still intentionally uses one reverse-lookup identity per callable VA; this is sufficient for direct guest execution because the CPU jumps into the mapped guest code, while import dispatch remains identity-aware.

Remaining native-loader gaps to investigate after local validation:
- GetProcAddress currently handles named exports only; ordinal-form MAKEINTRESOURCE arguments are not implemented in the bootstrap provider.
- Forwarded exports are rejected.
- Cyclic DLL graphs are rejected instead of being handled through map-all / resolve-all / attach-order phases.
- Loader module state is not yet a complete PEB/LDR model.

## Native GetProcAddress ordinal support — 2026-12-21

A targeted comparison against pcrecomp's `native32_export` and self-test showed that its guest export resolver accepts both named exports and ordinal values encoded as MAKEINTRESOURCE-style pointers. Our bootstrap `KernelGetProcAddress` only accepted names, even though the PE parser already resolved ordinal imports. This left a gap for guest DLLs that dynamically look up ordinal exports.

Commits on runtime/v0-bootstrap:

- `e3231e08718048f8f6e4d0e5333dbaaa87aeffea` — add bounded PE32 export ordinal enumeration. It validates the ordinal range, function table, SizeOfImage bounds, and skips empty slots and forwarded exports. Add a collision-free internal key for ordinal entries in the module export map.
- `0bb453164ade7dee836c030aaff6b27358ebbfa1` — correct the ordinal map key to use an actual NUL-prefixed internal key, which cannot collide with a legal PE export name.
- `e135a3334f5f8a70e5bd6704b2216ca12b6e5911` — populate each loaded native module's GetProcAddress lookup map with direct ordinal exports as well as named exports.
- `bc538b98ac6e09773f560dc3ece965a42ae162b8` — teach the bootstrap GetProcAddress provider to interpret low-word pointer values as ordinals, preserving the named-export and synthetic DirectDraw/DirectInput lookup paths.
- `c25350e6064bc650923c64c1bcb4b71fec4e9f75` — isolate the ordinal lookup regression test to the supported MAKEINTRESOURCE path.

The ordinal lookup key is an internal NUL-prefixed string of the form `\0#1576`. It is not exposed as a guest string. Forwarded exports remain skipped and return NULL from this lookup path; recursive forwarder resolution is still a future loader task.

The pcrecomp self-test explicitly compares a named export's lookup with its ordinal lookup, which is the reference behaviour this change follows. No source was copied wholesale; the implementation was adapted to the current PE parser and guest module export map.

Validation remains source-level only: no formatting, compilation, unit tests, release build, retail probe, or CI was run. Add a PE parser fixture test for ordinal enumeration during the next local validation pass; the current regression test covers the GetProcAddress provider's ordinal decoding and map lookup, not malformed/forwarded PE ordinal tables.

Ordinal-key integration correction:
- `fab7b89761df19745305e9c3c87215682ad839f1` — aligned the GetProcAddress provider's internal key with the PE loader's actual NUL-prefixed key. The two sides now use the same collision-free ordinal identity.

The implementation was source-re-fetched after this correction. The PE export map writes keys via `Pe::export_ordinal_key`; GetProcAddress builds the matching key from the low-word ordinal. The focused provider test inserts the same key and verifies the returned guest VA. This is still not a parser-fixture test; malformed ordinal ranges and forwarder behavior need dedicated PE fixtures.

Ordinal key regression coverage:
- `4eb2d866fe265513c73c073dafe35460dc198fec` — added a focused test for the internal NUL-prefixed export key helper.
- `404d009a1f69fd6471b3b9923659098b5c08bd32` — corrected the test literal to assert an actual NUL character rather than the two printable characters backslash and zero.

The latest source audit confirms the PE loader and GetProcAddress provider both use the same NUL-prefixed ordinal key. The provider regression test exercises ordinal 1576; the PE helper test checks the key encoding. Full PE export-table fixture coverage is still pending.


## Native PE export forwarder resolution — 2026-12-21

Implemented a first bounded forwarder-resolution path for static imports from configured native DLLs.

Commits on `runtime/v0-bootstrap`:
- `200e05676666c4776b2905c9f45ea21087a86245` — add `Pe::export_named_entry`, resolving a named export through the export-name/ordinal tables and returning the full export entry, including a forwarder string when the function RVA points inside the export directory.
- `11ac0ba11ae093fb9c634363774c63f4c3fc8f72` — resolve named and ordinal native export forwarders recursively to guest VAs, with a 16-hop bound and cycle detection. Forwarder targets must already be among the configured, previously loaded native modules.
- `b26b03c90a8a30d2ebf381a64e5cd115f39f50e1` — validate a forwarded primary-executable import against the image that actually owns the target VA, rather than assuming it belongs to the source DLL.

Resolution supports standard `MODULE.Symbol` and `MODULE.#Ordinal` forwarder strings. Module names are normalized through the same import-identity path as regular PE imports. The resolver fails closed on malformed strings, invalid ordinals, cycles, depth exhaustion, or a target module that was not loaded. A forwarded function/data address is registered under the original importing DLL identity, while the guest VA points to the final target export.

Important scope limits:
- This handles forwarders encountered while binding static imports from the primary EXE or a configured native DLL.
- The GetProcAddress export map still contains only direct exports; dynamic GetProcAddress lookups of forwarded exports are not yet supported.
- A forwarder target DLL must already be present in the configured dependency set and loaded before its consumer. The loader does not yet discover and load a forwarder-only dependency automatically.
- No API-set schema resolution, Windows KnownDLL search, or system DLL discovery is implemented.
- Forwarder resolution does not yet handle cyclic DLL dependency graphs; dependency cycles remain rejected by the earlier topological sorter.

No external source code was copied into this implementation. The PE export/forwarder behavior was implemented against the PE32 structure and the project's existing parser/guest-module abstractions. No new third-party license or attribution requirement was introduced.

Validation is source-review only. No cargo fmt, compile, tests, release build, retail probe, or CI was run. Before claiming the forwarder path works at runtime, add synthetic PE fixtures covering named forwarders, ordinal forwarders, malformed strings, missing target modules, cycles, and target-address ownership, then compile and run the tests locally after the CI freeze ends. Do not claim Recoil boot.

- `1c889515f29c7b7b55a3d5313f0d9117c59ef99a` — extract forwarder-string parsing into a bounded helper and add focused named/ordinal/malformed/overflow parser tests. These tests are authored for this repository; they do not replace the still-needed synthetic PE export-directory fixtures or runtime validation.


## Forwarded exports exposed through GetProcAddress — 2026-12-21

The forwarder path now also populates the per-module dynamic export lookup map, closing the previous gap where static imports could follow forwarders but guest `GetProcAddress` returned NULL for the same forwarded export.

Commits:
- `72c2ed193291f676fef05bf1cb103cdbff4b3376` — add PE enumeration APIs that retain full named and ordinal export entries, including forwarder strings.
- `b0cccb36ba908e2d1f2a8841f95207155841f0c7` — preserve malformed ordinal-table errors instead of silently treating every export-entry error as an empty slot.
- `b6bcda27610438e323cbd08ed4260d43a39a7de5` — resolve direct and forwarded named/ordinal exports while constructing each loaded module's `GetProcAddress` map.
- `177e373b5f8ec8629e67078225c27ac988961894` — source cleanup.

Parser fixture coverage:
- `8baf8b23ee6e6a8dac724d22080e728de876b724` — add a synthetic PE32 image with one direct ordinal and one named/ordinal forwarded export. Tests assert that named and ordinal enumeration preserve the forwarder string and that named lookup returns the forwarder entry.

The export-map builder creates a temporary resolver view containing the current module plus modules already loaded in dependency order. This lets self-forwarders be diagnosed by cycle detection rather than misreported as missing modules. The final resolved guest VA is stored under both the named identity and ordinal key where applicable.

Still unresolved:
- A forwarder-only dependency that is not already in the configured dependency graph is not discovered or loaded automatically.
- A forwarder to an OS/API-set module without a configured guest image still fails closed.
- The synthetic PE fixture exercises parser enumeration and named lookup, not a full multi-module loader integration test.
- No compile, formatting, test execution, retail probe, or CI was run for these commits. Source review is not execution evidence. Do not claim the forwarder feature is runtime-validated or that Recoil boots.


## WINMM monotonic clock for retail intro transition — 2026-12-21

Static retail analysis already identified the intro/fallback screen gate at `0x004630e0` as a call to `WINMM!timeGetTime` through IAT `0x004cc6d8`. The helper converts milliseconds to seconds and updates the intro animation controller; the default route queues the fallback/main-menu candidate only after that gate reports completion (or the controller is absent). The runtime had no WINMM provider registration, so this was an unimplemented dependency on the natural intro transition path.

Implementation commits:
- `ae9930203ef74eb8fc6befd5f0705a361ca493d0` — add `WINMM!timeGetTime` as a zero-argument stdcall provider backed by a monotonic host `Instant` origin stored in `CrtState`. Return value naturally follows DWORD millisecond wrap semantics.
- `80e47fb842420b228dbe1c435bc44dea53ded567` — register the provider during boot-probe provider setup.
- `9f2b9f13d612f2e8f14455c3dc60269b452f1331` — add a registration/ABI and return-type regression test.
- `2f9c5bf16f15824288da5f6446928da30733ced4` — strengthen the test to invoke twice and assert nondecreasing time.

This is a host monotonic clock, not a fabricated animation-completion result. It does not force the intro controller to complete or synthesize a screen event. If the retail controller is active, its own guest code decides when to advance; if it is null, the retail helper's existing null-controller branch returns zero.

Source audit confirms the enum, provider match arm, registration helper, CrtState clock origin/default, and probe_file registration are all present. **No Rust compilation, cargo test, release build, local retail execution, or CI was run.** Next runtime validation should trace the initial intro acceptance/update callbacks, the actual call through IAT `0x004cc6d8`, the animation controller state, fallback event enqueue, candidate acceptance, and manager screen-stack store. Do not claim a menu until the framebuffer shows the actual menu and the guest screen index is valid.

- `bfbcdb0b8c65eb345ab7809ad40b3f36aa20b964` — prevent an unrequested forwarded export from making an otherwise loadable native DLL fail. The dynamic `GetProcAddress` map now logs and omits a forwarded export whose target is unavailable; direct exports remain available. Static imports that actually require the unavailable forwarder still fail closed during IAT binding.


## Startup activation messages target the main frame — 2026-12-21

A source audit found that `seed_synthetic_messages` delivered the initial `WM_SHOWWINDOW`, `WM_ACTIVATE`, `WM_SETFOCUS`, `WM_SIZE`, and `WM_PAINT` sequence to the first HWND in a BTreeMap. With multiple guest windows, that can be a child or splash/helper window rather than the actual top-level frame that owns the retail menu and startup command map.

Commit:
- `1fb1f6f4506f0c13b21aa3471e180beeb10247f1` — add `initial_message_window`, exclude `WS_CHILD` windows when a top-level candidate exists, and rank candidates by visible+menu, menu, visible, then remaining top-level. The startup synthetic activation/focus/paint messages now target the best main-frame candidate rather than an arbitrary first HWND.
- Added `initial_synthetic_messages_target_visible_top_level_menu_window` to cover a child inserted first and a visible top-level menu frame.

This does not manufacture a screen event or call a retail callback directly. It routes the existing startup window-message sequence to the most plausible real frame HWND, allowing the guest's actual MFC/WndProc path to decide what happens. If the main frame does not yet have a menu attached when initial messages are seeded, the visible top-level fallback is used.

No local compilation, tests, release build, or retail execution was run. This is a high-priority validation target because the 2M-step splash capture previously proved paint dispatch but did not prove that activation/focus messages reached the actual frame. Inspect the trace for `WM_ACTIVATE` dispatch, entry into any activation callback, event enqueue, event drain, and screen selection; do not assume this change fixes the menu until the guest state/framebuffer confirms it.

- `d5ee1ba0eedd0a2bfd08924c1c5721fb41212004` — add opt-in `RECOIL_WINDOW_TRACE=1` diagnostics for the selected startup HWND (WndProc/style/visibility/menu) and each guest `DispatchMessageA` delivery. This lets the next probe prove which actual window receives `WM_ACTIVATE` and subsequent startup messages.


## GDI DrawTextA reaches the primary window surface — 2026-12-21

The GDI text path already had a small 5x7 ASCII glyph rasterizer for memory DCs, but window DCs (GdiDc.is_window_dc == true, bitmap == 0) returned after text measurement without drawing. This left a gap for menu/UI text rendered directly to the game window.

Commits:
- 4f79c543e1747e2a03a87484972b080fcaef300a — extend gdi_draw_text so memory DCs continue to draw into their selected 32-bit bitmap, while window DCs can rasterize through the current primary DirectDraw surface. The window surface is converted to BGRA using the existing DirectDraw pixel-format/palette conversion, modified by the glyph rasterizer, and packed back using its actual surface masks/pitch.
- c63cb72b5a8f792f1506a45244b27820df6fe7d2 — add a window-DC regression test using a primary RGB565 surface.
- e3f481d59811d58485e9abd731213a706acfef75 — assert that the surface receives red glyph pixels without assuming a particular glyph coordinate.

Scope and caveats:
- This uses the existing built-in 5x7 ASCII glyph set; it is not a full GDI font engine, does not provide real font rasterization/kerning/Unicode, and only draws a window DC when a primary DirectDraw surface exists.
- It converts the full primary surface to BGRA and back for each DrawTextA call. This is correctness-first and may be expensive; optimize to dirty rectangles/row writes after visual validation.
- The new test is authored but unexecuted. No cargo fmt, compile, tests, release build, screenshot, or CI was run.
- The README's previous blanket statement that DrawTextA did not rasterize text was stale; it now records memory-bitmap and primary-window-surface support, plus the remaining limitations.

- `86afc0ae9a0518311e11d7d3bfa70104eddb3302` — extend the seeded main-frame activation sequence with `WM_ACTIVATEAPP(TRUE)` and `WM_NCACTIVATE(TRUE)` before `WM_ACTIVATE`/`WM_SETFOCUS`, matching the normal Win32 activation notification order. Added a queue-order regression test. This is OS-message simulation only; it does not directly invoke a retail screen callback or insert a screen-manager event.

- `f55ede48ba0621294c9fdbc340bce334eae89491` — extend the opt-in WAIT_MESSAGE_IDLE trace with retail manager state: screen index/current stack object, pending-event count, +0xc4 manager event pointer, route flag, default-screen init flag, selected screen context, plus host-side window/menu/timer/message counts. This gives the next local probe a useful state snapshot even when no screen-state transition occurred after the previous trace sample.

- `adf622402e20ea5ceb6e2be66625f2634136309a` — correct GDI BitBlt/StretchBlt from a compatible memory bitmap into a window DC backed by the primary DirectDraw surface: use the destination's actual RGB masks for 16-bit formats, support 8/24/32-bit conversion paths, and honor destination pitch. Added an ARGB1555 regression test proving the red+alpha masks are used instead of hardcoded RGB565.
- `74dafe3226e6c67f33e7f9e66a46f737e76fde28` — validate destination surface backing storage/pitch and checked address arithmetic before writing GDI blit rows.

- `0ad7658308b4bd7b7f62ae490001beb4584fd5e3` — reject GDI destination row offsets that cannot be represented in the guest 32-bit address space before adding them to the surface pointer.


## Retail root archive recovery and natural AVI-to-menu fallback — 2026-12-21

### Reconstructed the actual retail asset layout

The uploaded standalone `zrdr.zbd` is the Mission 1 archive, not the shared root archive. The root archive was recovered from InstallShield `data1.cab`, file entry 95, path `zbd/zrdr.zbd`.

Validated extraction facts:
- Root `zbd/zrdr.zbd`: 794,432 bytes, SHA-256 `72affea4bdffde5e841d853d177d24ae0aa5baf8e541f9f73901b7872796ac68`.
- Its trailer is DWORD version=1 followed by DWORD member_count=127; the index starts at EOF - (127 * 0x94 + 8). This corrects the earlier handoff's reversed trailer-word order.
- The index contains `detail.zrd` at offset `0x8a48`, length 2,190, and `fmv.zrd` at offset `0x92d6`, length 1,791.
- The root `fmv.zrd` INTRO script contains `PLAYAVI zipperlogo.avi` and `PLAYAVI intro_01.avi`, followed by blur/demo/show-image/wait actions.
- The uploaded Video archive contains both AVI files. ffprobe identifies zipperlogo as Cinepak and intro_01 as Indeo5, both 320x240 at 30 fps; intro_01 duration is about 71.7 seconds. FFmpeg can decode frames on the analysis host.
- The extracted Recoil.exe from data1.cab is byte-identical to the separately uploaded Recoil.exe: SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
- A reconstructed working asset tree exists in the current analysis workspace at `/mnt/data/RecoilRetail`, including root ZBDs, Mission 1 ZBDs/textures, messages.dll, sound archives, and the Video folder. It is not part of the Git repository.

InstallShield format reference: https://github.com/twogood/unshield (MIT license). I used its published CAB structure as a reference while writing a small one-off Python extractor; no Unshield source code was copied into the runtime or committed. Preserve attribution if the extraction helper is later committed or redistributed.

### Static proof of the retail AVI failure fallback

Disassembly of the exact uploaded retail Recoil.exe establishes a useful natural path to the menu:

1. `0x463ef0` initializes the video player, clears its stream field, and calls `AVIFIL32!AVIStreamOpenFromFileA` for FOURCC `vids` (mode `0x10`).
2. If the call returns nonzero, the guest branches at `0x463f17` to its own error/log path at `0x463fb5`, calls `AVIFileExit` at `0x463fc7`, and returns at `0x463fd1`. This is before the player-active/controller state is established; the controller pointer remains null.
3. The shared update routine at `0x463000` checks that controller pointer at `this+0x1c`; if null, it returns zero.
4. The default-screen update callback at `0x42eac0` calls `0x4630e0`; when the result is zero, it calls the real manager enqueue routine `0x443160` with the candidate object at `0x004f3e70` — the retail main-menu candidate.
5. Therefore, a clean AVI-open failure lets the guest's own fallback logic enqueue the menu. This does not write the screen index, call the screen callback directly, or fabricate a manager event.

### Implemented graceful multimedia providers

Commits on `runtime/v0-bootstrap`:
- `c26282d61db16e10af2111b95abeac1be1095203` — add WINMM optional audio/MCI providers, AVIFIL32 lifecycle/open/read fallbacks, and MSVFW32 codec fail-closed providers.
- `8367a4f8ee6fb3e135043891ff5cec4cb867ab0e` — register these providers only when the corresponding native modules are not supplied.
- `0b2a74c2857b61a00768b26b4d211411227ccf92`, `bd6918e16d6fc20e2642d559a6b514f068ec56e5`, `fec93fad36509528a97892611af191dd6e033939`, `d5eb7de29f02f6e50bf9abd616c6cb3bbf1201e7`, `5213eb961d266575882d9a6bb0d1843b95e4d6f9`, `93146634ad79204c11f4518f73ebd82223ccbc8c`, `632c0c3f33e754141756dd257cbddbdecb46e786`, and `013d5cd99dad1940f26ce06bb025f198aa63e588` — ABI tests, null output stream handling, argument-order correction, MCI error-string coverage, import coverage, and AVI-specific error codes.

Behavior:
- WINMM timeGetTime is monotonic host elapsed milliseconds.
- MCI and AUX audio-device calls report unavailable/invalid device results; no CD-audio device or auxiliary mixer is fabricated.
- AVIFileInit/Exit are no-ops. AVIStreamOpenFromFileA clears the output stream and returns AVIERR_UNSUPPORTED when the referenced file exists, or AVIERR_FILEOPEN when missing. This deliberately disables intro AVI playback while allowing the guest's null-controller fallback to execute.
- Remaining AVIFIL32 stream operations fail closed; MSVFW32 codec lookup reports no codec and decode calls fail closed. This is not AVI playback support.

### Validation boundary

All changes remain source-reviewed. No cargo fmt, compile, unit test execution, release build, retail execution, screenshot, or CI was run. The current next probe must use the reconstructed root archive and Video folder, set `RECOIL_AVI_TRACE=1`, `RECOIL_WINDOW_TRACE=1`, and the existing retail trace, then confirm:
- AVI open failure follows the guest error branch.
- `0x463000` returns zero because the controller pointer is null.
- `0x42eac0` enqueues `0x004f3e70` through `0x443160`.
- the manager drains the event, accepts the main-menu candidate, stores a valid screen index, and the framebuffer shows the actual retail menu.

Do not claim menu boot until those runtime conditions and the visible menu are confirmed. If the natural fallback does not complete, implement the next missing guest dependency from the trace; do not force the manager's screen index or call the callback directly.

- `97aea1112212224855ac4e7cfe765a1c30d0cb0f` — align AVIFIL32 failures with the actual Win32 VFW HRESULTs (`AVIERR_UNSUPPORTED=0x80044065`, `AVIERR_FILEOPEN=0x8004406f`) and MSVFW32 codec failures with `ICERR_UNSUPPORTED=-1`; correct the MCIERR_DEVICE_NOT_INSTALLED message ID to 306. Constants cross-checked against Wine's public `include/vfw.h` and `include/mmsystem.h` definitions; no Wine source implementation copied.

- Added `runtime/docs/RETAIL_MENU_BOOT_PATH.md` (commit `262e232ac91c693301331afc8584b714b745dde1`, Fish path quoting correction `947eb895de7c37031c25db28d46671b040b4f4e9`). It records the recovered root archive, INTRO AVI script, exact guest fallback control flow, multimedia provider behavior, trace flags, and the validation boundary.

- `4a5ac464e853752a375c91b9e54e1b25154b2ac6` — fix a startup-message race: PeekMessage may be called before CreateWindowExA has registered any HWND. The one-shot `synthetic_messages_sent` flag is now set only after a real target HWND is selected, so an early empty-queue poll no longer permanently consumes the activation/focus/paint sequence. Added a regression test that polls with no window, creates the frame, and verifies seeding occurs on the next poll.

- `a31fe3a5846b9e81b2402a5e31af29ff80199080` — do not seed activation/focus messages when only child HWNDs exist. The helper now waits for a top-level window instead of falling back to an arbitrary child. Added a regression test for the child-only state.

- `58389b870c9e9555cdcd435920d7a37e51e47723` — resolve bare AVI clip names from fmv.zrd under the installed `Video/` directory when the direct game-root path misses. The AVIFIL32 regression test now uses the same bare `intro_01.avi` form as the script.

- `f0ec9acd21cd89f625e91c8bba9832c26d81bccc` — include the resolved host path in `RECOIL_AVI_TRACE`, not just the guest path/existence flag.

- `74d22b94f5b5dc5c4c06967c685348d1180f633f` — fix the new AVI/MCI provider tests to call `invoke_with_io` for providers that read/write guest memory. This was caught during source audit; tests remain unexecuted.

- `e692e3bb52549ede4933f2434498308cb64cfa49` — correct the missing-AVI test fixture to use a real NUL terminator rather than a literal backslash-zero sequence.

- `c3426a5ee5a4787f94bd610968b2e84476d49bb8` — update the retail menu boot document with the extracted native DLL set. `MSVCRT.DLL` from `REDIST.tar.gz` matches the known retail SHA-256 `e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553`; MFC42 and MSVCP50 are extracted from data1.cab. The Fish probe command now points at the reconstructed `system32/` folder.

- `fb8d326111d67fa9aa07934a7a670cb3446736f3` and `c0aa72bc710d23a10c0afa0c273b6e60e75d9600` — replace multimedia error-code magic numbers with named constants for MMSYSERR, MCIERR, AVIERR and ICERR values.

- `2d88b2a1d9a0e04dde86e82cb174a1f12881892e`, `af1e97d54de66fa56e0a364fd1a3661b02b7216b`, `8b35213daadd8c2c1699d17d37a4fd33b74a370c`, and `09e3d9f4fd7d04b9200b6bbf89a3e86ce5a29911` — normalize absolute AVI paths against the guest executable's install directory and add a regression case for `C:\\Recoil\\Video\\intro_01.avi`; fix the Windows separator literal and use an explicit drive-prefix count.

- `db3ca4d182a9aebf838029ae70b4212604faa6f3` — use an explicit slash/backslash predicate when splitting guest Windows module paths, avoiding reliance on array-pattern support.


## Additional event-pipeline diagnostics — 2026-12-22

- `28dd10ff93ea9edb576d47039580ace4e952c860` adds `SCREEN_EVENT_ENQUEUE_ENTER` at the retail enqueue helper `0x00443160`. It records the live register set, eight guest stack DWORDs, manager event slot, screen index, and pending count. This is intended to identify the actual event-object argument from the live calling convention rather than guessing from a candidate-looking register.
- `41a3b531b9ae33200542896a91822fe05c263d59` adds a register-only `SCREEN_EVENT_DISPATCH_ENTRY` observation at `0x00442d00`. The dispatcher prologue has not yet established the later `ESI=manager` / `EBX=event-record` values at this entry boundary, so this log deliberately avoids dereferencing them. The already-existing `SCREEN_DISPATCH_EVENT` at `0x00442dc9` is the authoritative event-record snapshot after those registers are established.
- No queue layout was inferred for the new entry trace. The known ring-buffer head is manager `+0x124`; pending count is `+0x144`. The dispatcher event record is read at its proven `0x00442dc9` boundary via EBX.
- These are diagnostics only. No local compile, test, runtime execution, screenshot, or CI was performed.

- `0a8084fa58c35d41252104b38f9886cfac65a6e3` adds opt-in `RECOIL_MENU_TRACE=1`: logs the parsed MYMENU tree, SetMenu association, RemoveMenu return/result and remaining entries, and GetSubMenu selected item/result/submenu contents. This targets the unresolved retail sequence that removes root position 1, then asks for submenu position 2, then removes command `0x9c4e` from the returned handle. No menu model semantics were changed. README and `RETAIL_MENU_RESOURCE.md` document the diagnostic.

- `9ab38295c0caae31128d1524b2b0cc28874af323` simplifies the new enqueue stack diagnostic to ordinary Rust `Debug` formatting; no runtime behavior changed.

- `740f1d522f06c2fbd43d2843bc6ffbe571b206ae` adds a focused USER32 menu-model regression test: `RemoveMenu(root, 1, MF_BYPOSITION)` shifts subsequent root positions, `GetSubMenu(root, 1)` resolves Options, `GetSubMenu(root, 2)` resolves Help, and the detached Campaigns submenu handle remains valid. This documents standard Win32 behavior; it does not resolve the observed retail call-sequence mismatch. Test is authored, not executed.


## Visible-frame capture handoff — 2026-12-22

- `3a0c1efb19a059ea0897aef7335f1d8af3094827` makes the primary DirectDraw framebuffer dump destination configurable with `RECOIL_FRAMEBUFFER_OUT`; default remains `/tmp/recoil-frame.ppm`. The output is the runtime's raw framebuffer capture, not a synthesized UI. This makes it possible to preserve multiple actual probe frames instead of overwriting one fixed path.
- `46ec8b18ae4bd1def27641a7072dc6335737bebf` documents the environment variable and warns that a non-black pixel count alone is not proof of menu rendering.
- The uploaded retail `Recoil.exe` contains a named `GAMEBMP` bitmap resource at 640x480 (8bpp), and a named `MYMENU` menu resource. The menu resource parses to Game / Campaigns / Options / Help; Game contains Start (command 0x68), Campaigns contains C1–C6 and Use ZBD Files/Use ZBD Textures, and Options contains display/audio toggles. This is direct retail-resource evidence, not runtime proof. A static composite made from these resources must be labeled as a resource preview, never as a recomp screenshot.
- Python execution can access the uploaded retail assets, but the local shell/container and Rust toolchain are not available in this session. No compile, unit tests, boot-probe execution, or real framebuffer screenshot was produced. Do not imply otherwise.
- Next priority remains: obtain a real `boot-probe` framebuffer after the AVI failure path naturally enqueues `0x004f3e70`; inspect `SCREEN_EVENT_ENQUEUE_ENTER`, `SCREEN_DISPATCH_EVENT`, selection acceptance/store, and the framebuffer. If a runtime attempt is not possible, continue source-level work and clearly label any resource-based image as static.

- `ebba803239446287c73d6829985da218cea63398` adds a dedicated section to `runtime/docs/RETAIL_MENU_BOOT_PATH.md` documenting how to preserve and inspect the real raw DirectDraw framebuffer via `RECOIL_FRAMEBUFFER_OUT`. It explicitly separates raw runtime evidence from resource previews and non-black pixel counts.


## Menu-bar rendering milestone — 2026-12-22

- `47803402839ab4fe4e27d5d478abbd9709086aec` adds a USER32 `DrawMenuBar` provider. It paints the attached menu's top-level submenu captions into the primary DirectDraw framebuffer using the existing GDI text rasterizer, with a grey menu strip and clipped caption layout. It reads the current menu object, so existing guest `RemoveMenu` changes are reflected.
- `8c6e27391a3a7ab9e39737f4489411b7ac0c1b38` adds `draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface`, checking that a real provider invocation changes framebuffer pixels and frees its temporary GDI/RECT state.
- `894a4b52a883eb11e451a6bedf117b3c3cc9b40e` moves the provider to unique synthetic address `0x7ffe0684`; the initially chosen `0x7ffe0288` collided with the existing CRT `atoi` provider and must not be reused.
- `20e3c4a7aea5632477b2fd790922ef111a18c604` clones the primary surface descriptor before mutating GDI state to avoid a Rust borrow conflict.
- README and retail boot-path docs describe the narrow support. This is only source-reviewed; no compile, formatting, unit test, or retail execution was possible. The provider only runs when the guest calls DrawMenuBar; popup tracking, menu interaction, owner-draw and full frame rendering remain absent.
- Next: source-audit this implementation for provider-address collisions, GDI colour/rectangle correctness and cleanup on every error path; add tests for missing menu/surface and removed menu captions. Then inspect retail disassembly/call sites to establish whether DrawMenuBar is called during initial window setup or menu attachment. Do not claim a visible runtime menu without a real framebuffer capture.

- `1ed2ab113ba7f49c522e70a1eeab226dc185bc3b` moves DrawMenuBar to `0x7ffe06dc` after source audit found `0x7ffe0684` was already the DrawTextA provider. Both earlier collisions are recorded; the current provider address table was checked for a free slot.


## Automatic retail menu redraw follow-up — 2026-12-22

- `cd6e137a7cfddf648b4a1fd78f83aecc74eacf4b` extracts the framebuffer menu painter into `draw_menu_bar_surface()` and calls it on `SetMenu` and `RemoveMenu`, not just explicit `DrawMenuBar`.
- `056b4994fe2484dc57a4449be4c0aca200571e20` scopes the mutable menu borrow so redraw can safely inspect the attached window and access GDI state after the menu mutation.
- `7086ea89e2a37e71011fbefc68d2ee17fed1156f` redraws attached menus when the primary DirectDraw surface is created. This covers the common ordering where the frame attaches its menu before graphics initialization.
- `f0d7c2a2364c98ffdd7adc1cb02a3e944aee858a` extends the menu renderer test to invoke SetMenu and DrawMenuBar and verify the primary framebuffer changes.
- The retail PE import table was inspected from the uploaded Recoil.exe: USER32 imports include `SetMenu`, `GetSubMenu`, `RemoveMenu`, `CheckMenuItem`, `LoadMenuA`; it does **not** import `DrawMenuBar`. Therefore SetMenu and primary-surface creation are the actual useful automatic redraw triggers. A DrawMenuBar-only implementation would be dead code for this executable.
- DrawMenuBar provider is at `0x7ffe06dc`, checked free in the current synthetic provider table. It was not placed at `0x7ffe0288` (CRT atoi) or `0x7ffe0684` (USER32 DrawTextA).
- Current state remains source-only and uncompiled. The test is authored, not run. Check the menu drawing helper's borrow lifetimes, GDI colour/pitch conversion, menu strip clipping, and all provider addresses before any runtime claim. Next source target: inspect the menu drawing output path against the retail window's client/non-client coordinates and ensure the primary surface isn't subsequently cleared over the menu bar during first paint.

- `a7d79cc6dc095a1ae6413bb0e5e0d28be41e845a` removes the unnecessary guest RECT allocation from menu painting; DrawText's RECT pointer is not dereferenced unless DT_CALCRECT is requested. The temporary GDI DC is still removed on the error/success path.
- `cd6e137a7cfddf648b4a1fd78f83aecc74eacf4b` extracts menu painting to a shared helper; `056b4994fe2484dc57a4449be4c0aca200571e20` ends the menu-map mutable borrow before invoking it.
- `7086ea89e2a37e71011fbefc68d2ee17fed1156f` redraws attached menus at primary-surface creation, covering SetMenu-before-DirectDraw order.
- `4f708fda65a21459f536dc50df60327d33244b49` strengthens the test to assert framebuffer pixels immediately after SetMenu, before the explicit DrawMenuBar call.
- Source review confirmed the retail EXE does not import DrawMenuBar. The new renderer is reached through SetMenu/RemoveMenu and primary-surface creation. Still no compile/test/boot/screenshot in this session.

- `b6d63d0b25a842cbd1c1dbac93e04f6cacbf460e` redraws the attached menu after `EndPaint`, so a guest WM_PAINT handler that draws over the primary surface cannot permanently erase the menu strip. `0f3d1479be39b357cbae17e59a0ff7fc538063a7` makes the fallback paint-context cleanup borrow-safe.
- Menu redraw triggers now cover SetMenu, RemoveMenu, primary DirectDraw surface creation, and EndPaint. This is a pragmatic bridge until a full Win32 non-client painting implementation exists. No compile/test/runtime validation has been performed.


## Local compile failure repair — 2026-12-22

- User's first local `cargo test` exposed malformed Rust byte literals in `gdi_draw_text` (`b'\\r'` / `b'\\n'` instead of `b'\r'` / `b'\n'`) and an orphaned duplicate WINMM `timeGetTime` registration block after `register_bootstrap_msvfw32`, which caused the unexpected closing delimiter.
- `045a69d2c61f39d6869a6f8c425497703ff3ebf9` repairs those exact source issues. The real `register_bootstrap_winmm()` implementation earlier in the file remains intact; only the stray duplicate block was removed.
- Source re-fetch confirms the GDI byte literals are now single-escape Rust byte characters and the file tail transitions cleanly from `register_bootstrap_msvfw32()` into `register_bootstrap_dsound()`.
- This fix has not yet been compiled locally. Ask the user to `git pull` and rerun the focused test; do not run CI.


## Follow-up local compiler fixes — 2026-12-22

User reran the focused test after `020cada` and exposed six compiler errors:
- `DdrawTestIo` was private to the sibling `injected_command_tests` module while provider tests referenced it. `dc37532e4496a0734a2aecf918314239487f2587` exposes the existing helper to the parent/descendant test modules and imports it into `tests`; its allocation map is visible for cleanup assertions.
- `Symbol` lacked equality traits required by forwarder parser tuple assertions. `45bcbf40115f1a1eaa2c6fc320fe5a67f006bee0` derives `PartialEq, Eq`.
- `mapped` mutable reference was moved when selecting the main-image export registration target. `c27445596afc60b42af428e6d416dfe0c0fc98fa` explicitly reborrows it as `&*mapped`.
- AVI trace borrowed `stream_type.to_le_bytes()` temporary through `Cow`; `dc37532...` binds the byte array before `from_utf8_lossy`.
- Remaining reported messages were warnings for duplicate match arms/unreachable patterns and an unused assignment; not compile blockers. These warnings need cleanup only after compilation succeeds.
- None of these fixes have been compiled. Next ask user to pull and rerun the focused test. Keep CI disabled.


## First successful local compile and focused menu test — 2026-12-22

User pulled through `f29d60a` and reported:
- `cargo test --manifest-path runtime/Cargo.toml draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface -- --nocapture`: PASS, 1 passed / 0 failed. Trace showed `MENU_SET` and `MENU_DRAW` for two captions (`Game`, `Options`) against a 64x24 menu area.
- `cargo build --release --manifest-path runtime/Cargo.toml`: PASS, optimized release profile completed in 11.09s.
- Warnings remain (unreachable duplicate address patterns, one unreachable GDI case, unused assignment, dead-code warnings). Not build blockers; don't let cleanup delay runtime validation.

Next validation: run the retail `boot-probe` using `runtime/target/release/recoil-runtime` with the known game directory and supplied native modules MFC42.DLL, MSVCP50.DLL, MSVCRT.DLL; enable EIP/window/AVI/MCI/menu tracing and framebuffer output to `$HOME/recoil-menu-test.ppm`. User's prior command used max steps 2,000,000 and guest path `C:\Recoil\Recoil.exe`. Capture full probe output and determine whether the runtime reaches menu creation, message loop, or a later failure. A PPM framebuffer is not automatically a screenshot until it is confirmed to contain visible pixels; inspect/convert it locally if possible. Do not claim menu boot solely from menu unit test. No CI.


## Native DLL base-collision repair — 2026-12-22

- User's live retail probe loaded the three 32-bit Wine DLLs, then failed because MSVCRT.DLL and another native module both requested `0x10000000`. The three DLLs have PE32 relocation directories: MFC42 `ImageBase=0x5f400000`, `SizeOfImage=0xed000`, reloc RVA `0xde000`, size `0xebe8`; MSVCP50 `0x780c0000`, size `0x8d000`, reloc `0x88000/0x41d4`; MSVCRT `0x10000000`, size `0x2dc000`, reloc `0xb5000/0x5040`.
- `a2935421a613b4f4c949c3f4f658f26c52444fb0` adds bounded PE32 base relocation application to `MappedImage::relocate_to()`. It supports ABSOLUTE padding and HIGHLOW entries, checks relocation blocks and target bounds, and fails closed on unsupported relocation types.
- `0ccb6d4327b34eba4d256d279a6ed53d6f97ed03` makes native module loading retain preferred bases when free, otherwise allocate a deterministic 16-MiB-spaced range starting at `0x60000000` and apply the module's relocation directory before binding imports/registering exports.
- Source-level implementation only so far. No compile, tests, or retail retry yet. User should pull and rerun the same boot-probe command. Expected next output: no identical-base overlap; possible next failure may be unresolved KERNEL32 forwarders or a native DLL import/attach issue. Do not claim launch until confirmed.


## DeepSeek second-engineer task — 2026-12-22

- Added `DEEPSEEK_BOOT_TASK.md` in commit `eda2e906ac61ef958ba0483156ee4c8aed6d3d94`. It contains the exact user's retail loader failure, DLL image bases/relocation metadata, current relocation commits, branch/CI safety rules, and a concrete checklist for validating PE relocation, identifying the actual collision, resolving KERNEL32 forwarders, auditing native import binding, running tests/build, and pursuing the real retail menu.
- No DeepSeek API/session is connected to this ChatGPT environment, so no claim that DeepSeek has been dispatched or run. User can feed the task file to their DeepSeek coding setup. Our own work can continue in parallel.


## Recoil texture/mod-support R&D — DirectX 5 replacement seam — 2026-12-22

### Evidence reviewed

- Inspected sp00nznet/pcrecomp docs/GPU3D.md and runtime/gpu3d/d3d6.c at upstream commit 5c61db4c98cded9c79acb5ff98dea9b907527f4b.
- Recoil is explicitly identified there as a DirectX 5 / GameZ title. It requests IDirectDraw2, then IDirect3D2; creates surfaces through DDSURFACEDESC; retains IDirectDrawSurface3; obtains texture handles through IDirect3DTexture2::GetHandle; and selects a bound texture using D3DRENDERSTATE_TEXTUREHANDLE.
- The upstream D3D6 bridge tracks texture objects to their backing DirectDraw surfaces. h_tgh assigns a stable handle to each texture object. The device's d2_setrs resolves the handle back to that texture object. The GPU texture is uploaded lazily from the backing surface by texture_of().
- Surface changes invalidate the GPU copy: writable Lock, Blt, BltFast, and GetDC call touched(); IDirect3DTexture2::Load marks the destination surface changed; palette SetEntries increments a global palette epoch. texture_of() uses surface version × 31 + palette epoch as the upload version.
- gpu3d_texture() accepts a gpu3d_image with independent width, height, pitch, bpp and channel masks. It converts pixels, creates/recreates the D3D11 resource when dimensions change, uploads pixels and generates a full mip chain.
- Therefore the GPU upload API itself is not fundamentally restricted to original DirectDraw dimensions. The current D3D6 adapter supplies the original surface's dimensions and pixel pointer. A replacement image could theoretically be supplied at that seam without changing the guest-visible DirectDraw surface, provided the game samples it with normalized texture coordinates and no code depends on original texel dimensions.

### Proven vs inferred

- Proven from source: Recoil's DirectX 5 texture-handle path and the D3D6 adapter's surface-to-GPU upload lifecycle.
- Proven from source: GPU3D can create a GPU texture whose dimensions differ from the source image dimensions passed to it.
- Not yet proven for Recoil: whether every texture uses normalized UVs, whether any material/renderer code reads texture dimensions, whether guest CPU code samples texture pixels, or whether all source images pass through the same DirectDraw surface upload path.
- Not yet located: the Recoil-specific point where a ZBD member name is resolved, decoded, and associated with a created DirectDraw surface. The D3D6 layer sees surface/texture objects and handles, not a semantic ZBD member name. This is the key missing link for name-based mod overrides.
- No code was changed and no runtime/test claims are made in this R&D entry.

### Recoil patch precedent and its limit

- DustTheory/recoil-patch src/patch/patch.c contains loadImageOverride(). It matches a logical image name plus render width against a static override table, reads a replacement from patch-assets, decodes it with the game's existing image decoder (FUN_0046ef70), and falls back to the original loadImage(name) on missing/failed replacement.
- Its patch builder redirects selected calls to the original loadImage function to the override. This is a useful precedent for a name-aware fallback overlay and reusing the retail decoder.
- Scope limit: this is a small menu/widescreen image override for named UI images, not a general ZBD texture override or a general-purpose mod loader.

### Current architecture recommendation (research hypothesis, not implementation decision)

1. Keep guest-visible DirectDraw surfaces and texture handles stable.
2. Resolve a logical asset identity at the ZBD/member or retail decode layer, where the member name is still available.
3. Store a replacement descriptor keyed by canonical logical asset identity, not by transient surface pointer or GPU handle.
4. When the texture is uploaded, provide replacement pixels/dimensions through an adapter-side image view; preserve the original surface as fallback.
5. Keep original UVs initially. Validate normalized UV assumptions and texture-coordinate behavior before supporting arbitrary aspect-ratio changes.
6. Regenerate mipmaps after replacement upload. Treat alpha/key semantics, palettes, wrap/clamp mode and color-space conversion as compatibility requirements.
7. Make overlay precedence explicit and deterministic: built-in assets < user mod packs < user-selected override, with safe relative paths and no writes into the immutable retail install.

Semantic identity and replacement selection likely belong near the ZBD/decoder; GPU resource creation belongs at the existing texture upload seam. A GPU handle-to-filename map is insufficient because the handle has no proven stable asset identity.

### Next R&D tasks

- Trace Recoil's retail call chain from ZBD open/member lookup through texture decode and DirectDraw surface creation. Find the last function that still has the logical member name and the first function that owns the decoded pixel buffer.
- Inspect the retail texture loader and surface descriptor creation to establish whether dimensions, pixel format and alpha/key metadata are preserved or transformed before D3D upload.
- Inspect gpu3d_texture() failure behavior and D3D6 texture_of() built-version bookkeeping. gpu3d_texture() returns void, while texture_of() assigns e->built = v after calling it; determine whether failed GPU allocation can leave the cache falsely marked current. Do not copy this pattern blindly.
- Establish UV normalization and material dimension assumptions from actual Recoil draw data or disassembly before enabling larger replacements.
- Design a format-neutral replacement descriptor for retail-decoded pixels and external PNG/TGA authoring outputs without coupling runtime to zStudio project-file internals.
- Keep zStudio as the authoring integration target: author/edit assets there, export a documented runtime-compatible pack/manifest, and let runtime consume that output. Do not make runtime depend on zStudio being installed.



## Retail texture-loader reverse engineering — first name-bearing path — 2026-12-22

### Input and method

- Static analysis was performed against the user-uploaded retail Recoil.exe (PE32, image base 0x00400000). The file was not modified or executed.
- Used PE section mapping, string cross-references and 32-bit disassembly. All addresses below are retail virtual addresses; interpretations are separated from direct instruction evidence.

### Newly established call path

- Retail function 0x004C2E33 calls 0x00455520 after obtaining a pointer from 0x004C1990. This is a concrete caller of the filename-oriented image/texture loading path.
- Function 0x00455520 receives a filename-like string in ECX (it scans it for NUL termination and checks its length), then calls 0x004556A0 with that string and a stack output structure. The helper returns a non-null object/pointer in ESI on success.
- The returned object is passed through a sequence of loader stages:
  - 0x0046D420 (called with ECX=ESI and EDX from the caller's stack);
  - 0x004808C0 (called with ECX=ESI);
  - 0x00481FA0 (called with ECX=ESI);
  - 0x00455350 (called with ECX from the caller's stack and EDX=ESI).
- The stages report distinct failures using strings including “Error reading GameZ texture data” and “Error reading GameZ material data”. This is a strong candidate path for the retail image/texture loader, but the exact object type and whether 0x004556A0 resolves a ZBD member versus an ordinary file still need confirmation.
- 0x004C2E33 is reached after a call to 0x004C1990. The latter's return value is passed as the filename to 0x00455520. Next inspect 0x004C1990 and 0x004556A0 to determine where the logical ZBD member identity is formed and whether it survives into the decoded object.

### Texture registration and validation evidence

- 0x0046D420 validates a count against 0x1000 (4096), allocates/initializes a 0x24-byte-stride table at 0x0053D79C, and registers entries through 0x0046D340. The registration helper compares strings and returns the matching 0x24-byte entry by index. This appears to be a name-keyed texture directory/registry, not a transient GPU-handle table.
- Retail diagnostics and their cross-references identify texture validation in 0x004AA0F0:
  - dimensions are read from signed 16-bit fields at descriptor +0x04 and +0x06;
  - each dimension is checked against configured maxima at a graphics/settings object +0x148 and +0x14C;
  - aspect ratio is constrained to no more than 8:1 in either direction;
  - when a configuration flag is set, both dimensions are checked against the next-power-of-two helper at 0x004AD680;
  - a palette pointer/field at descriptor +0x18 is rejected with “Texture [%s] Palettes not supported Using default texture”;
  - errors are logged with a name pointer passed in ECX (saved in EBP), giving direct evidence that this validation layer still has the logical texture name available.
- 0x004AA0F0 then constructs a DirectDraw surface descriptor and calls through the selected graphics interface at 0x006333D8. For one path it uses 16-bit RGB565 masks (0xF800/0x07E0/0x001F); another uses 16-bit 4:4:4:4 masks (0x0F00/0x00F0/0x000F/0xF000). It later obtains/locks the surface and copies/converts pixel rows.
- 0x004AA600 is a surface pixel-copy/conversion routine. It copies the decoded pixels into the locked surface, with a special conversion path selected by descriptor +0x14. This supports the architecture hypothesis that the decoded image and guest-visible DirectDraw surface are distinct stages.
- The retail error strings “dimensions too large”, “bad aspect ratio”, “palettes not supported”, and “not power of 2” are all referenced from 0x004AA0F0. These are retail constraints, not assumptions imported from another renderer.

### Mod-support implications

- A likely interception point exists before 0x004AA0F0: the filename/name-bearing image-loading path at 0x00455520 and its upstream caller 0x004C2E33. A replacement can be selected while a logical name is still available, before surface allocation and pixel conversion.
- Do not assume arbitrary high-resolution replacements can pass through unchanged. The retail loader itself enforces configured maximum dimensions, an 8:1 aspect bound, optional power-of-two dimensions, and rejects palette-backed descriptors. A replacement system must either preserve these constraints for compatibility or deliberately bypass/replace the validation and surface-allocation path with a documented adapter contract.
- The DirectDraw upload seam remains useful for GPU-side resource replacement, but the retail CPU-side loader is a better place to bind a semantic asset name to replacement content.
- No patch or runtime code was changed. No compile, test, or runtime execution was performed. All findings are static disassembly of the uploaded retail executable.

### Next exact targets

1. Disassemble 0x004C1990 and all callers to establish how the filename is assembled (directory + logical name, archive member, or external path).
2. Disassemble 0x004556A0 to identify file/archive opening, member lookup, and ownership/lifetime of the returned object.
3. Trace where the name passed to 0x004AA0F0 originates and whether it is the canonical ZBD member name or a derived path.
4. Inspect 0x004AA0F0's callers/indirect vtable routes and descriptor fields +0x04/+0x06/+0x0E/+0x14/+0x18 to document dimensions, format, palette, and pixel ownership.
5. Compare the loader's max-size/power-of-two settings with the existing ZBD texture metadata and determine the safest first mod format: same dimensions first, then larger dimensions only after UV and material-dimension assumptions are proven.



### Follow-up correction and ZBD container boundary — 2026-12-22

Further disassembly of 0x004C1990 and 0x004556A0 narrows the interpretation above:

- 0x004C1990 is an iterator over a caller-owned list: it increments a cursor at object +0x0C, bounds-checks against +0x08, fetches a pointer from object +0x20 + index*4, and passes it through 0x004C1250. It is not itself evidence of a ZBD member lookup.
- 0x004C2E33 obtains one such returned string from 0x004C1990 and passes it to 0x00455520.
- 0x004556A0 calls the imported fopen pointer at 0x004CC5B8 with the string in ECX and mode string at 0x004DAF54, then reads exactly 0x24 bytes into the supplied buffer. It validates the first DWORD against 0x02971222 and the DWORD at +0x04 against version 15. This is direct evidence that the input is a GameZ ZBD container file, not merely an ordinary image file.
- 0x00455520 then runs the ZBD object's staged readers. Its first calls include 0x0046D420 (texture-directory registration), 0x004808C0 (material data), 0x00481FA0 (model-related data), and 0x00455350 (additional GameZ content). The error strings identify these as GameZ texture/material readers.
- Consequently, the prior description of 0x00455520 as a filename-oriented image/texture loader was too broad. It is better classified as a GameZ ZBD container loader. It is a useful outer archive boundary, but not yet the per-texture member resolver.
- The name-bearing image/surface validation at 0x004AA0F0 remains a distinct downstream stage. The missing link is now more precisely: trace how texture-directory entries registered at 0x0046D420 and texture/material records parsed by 0x004808C0 eventually select the named image/texture record that reaches 0x004AA0F0.
- The next best targets are 0x004C1250 (string/list entry normalization), 0x0046D340 (texture-name registry lookup), 0x004808C0 (material reader and texture references), and xrefs/callers to 0x004AA0F0. Also inspect the contents and path strings passed through the ZBD loader list at 0x004C2E33 to identify which archive (image.zbd, texturemax.zbd, mission ZBD, etc.) each entry represents.
- This follow-up remains static analysis only; no executable changes or runtime claims.



### Texture registry/material linkage — 2026-12-22

- 0x0046D420's caller in 0x00455520 supplies the count and parsed ZBD texture-directory data. It allocates the 0x24-byte-stride directory table at 0x0053D79C, copies the records, then normalizes/registers each record's name through 0x0046D310. Exact field offsets in the 0x24-byte record still need a full field map.
- 0x0046D340 is not the string-comparison lookup itself: it converts a valid integer texture index to 0x0053D79C + index*0x24 (and returns NULL for -1). 0x0046D310 is called while registering the copied entries and is the next name-normalization target.
- 0x004808C0 is the material reader. It parses an array of 0x2C-byte material records and allocates auxiliary 0x1C-byte cycle-texture records. For flagged material entries, it resolves stored texture indices through 0x0046D340 and stores the resulting texture-directory record pointer. This proves a material-to-texture-directory relationship in the retail ZBD parser.
- This is a meaningful bridge: material records refer to the texture-directory table by index, while the texture directory itself has name-bearing records. A mod system can potentially resolve names from the directory table and associate overrides with materials without using GPU handles as identities.
- 0x004C1990's iterator and 0x004C1250's string handling are part of a separate list/path setup used to enumerate ZBD container paths. Keep container-level and texture-member-level identities distinct.
- Next: inspect 0x0046D310 and its callers, map the 0x24-byte texture-directory record fields from loader and renderer consumers, and locate the function that turns a directory record into the image descriptor passed to 0x004AA0F0. Also trace 0x004808C0's 0x2C-byte material fields to identify the texture-index field and whether multiple texture slots/cycle records exist.



## PINNED R&D CHECKPOINT — named retail texture resource and decoder — 2026-12-22

**Status:** research checkpoint only. No code implementation or runtime claims. Continue from this exact point; do not restart the investigation or prematurely choose an override architecture.

### Current address-level observations

- Texture-directory registry:
  - `0x0046D310`: pointer-to-index conversion helper (exact semantics still need validation against all callers).
  - `0x0046D340`: resolves an index to a registry record.
  - `0x0046D420`: registry initialization/allocation.
  - `0x0046D4D0`: name-based registry search.
  - `0x0046D5D0`: registry cleanup.
  - Registry records have a `0x24`-byte stride; observed maximum capacity 4096. Field ownership/meaning is not fully mapped.
- `0x0046D900`: candidate named-resource load/resolve path. Observed call sequence includes `0x0046DD30`, fallback path `0x0046D940`, then retail image decoder `0x0046EF70`. Verify arguments and branches from disassembly before treating this as universal texture path.
- `0x0046EF70`: retail image decoder. Input is passed through ECX as a resource object. Output object layout, pixel pointer, dimensions, pitch, pixel format and alpha semantics remain to be mapped.
- `0x0046E3E0`: candidate named-resource registration/initialization helper. Observed reads string at `ECX+8`, calls registry name lookup `0x0046D4D0`, may call `0x0046D900`, stores a record pointer at object `+0x20`, and updates state at registry-record `+0x1C`. Its use by GameZ material textures versus UI/other image resources is not proven.
- `0x004808C0`: retail material reader. Parses an array of `0x2C`-byte material records and allocates auxiliary `0x1C`-byte cycle-texture records. Flagged material entries resolve stored texture indices through `0x0046D340` and store the texture-directory record pointer. This establishes a material-to-texture-directory relationship, but not yet the full decode-to-GPU path.
- `0x004AA0F0`: previously identified candidate texture image/surface creation function; exact relationship to `0x0046EF70` and the material path must be established.

### Key distinction

There are at least three identities to keep separate:
1. ZBD container/path identity;
2. logical texture-directory/member name and its registry record;
3. runtime DirectDraw/Direct3D texture object or GPU handle.

Do not use a transient GPU handle as the mod override key. The likely semantic identity lives earlier in the texture-directory/resource path, but this remains to be proven.

### Next research steps (no edits to runtime code)

1. Fully disassemble `0x0046EF70`: calling convention, ECX object fields, input resource type, output structure, dimensions, pitch, pixel format, alpha/key handling, allocations and ownership.
2. Trace every caller of `0x0046E3E0` and `0x0046D900`; classify GameZ texture, UI, video, and other uses. Confirm whether GameZ materials reach these functions.
3. Map all reads/writes of the 0x24-byte texture-directory record, especially offsets `+0x00..+0x23`, including `+0x1C`; identify name pointer, decoded image pointer, state/flags, dimensions and lifetime only where evidence supports it.
4. Trace `0x004808C0` material fields and cycle-texture records to identify exact texture-index fields, multiple slots and animation/cycle semantics.
5. Establish the call/data-flow bridge from a material's resolved texture-directory record to `0x004AA0F0` and then to DirectDraw surface creation / Direct3D texture handle.
6. Compare the retail decoder output with GPU3D's upload input. Determine whether an override can substitute decoded pixels/dimensions while preserving the original guest-visible surface and material identity.
7. Keep conclusions labelled proven / inferred / unknown. No architecture selection or implementation until the semantic identity and full call path are evidenced.

### Research scope reminder

User's initial modding goal is upscaled texture replacement at runtime when the recomp is playable. This is R&D only now. No general mod manager, no broad asset types, no retail ZBD repacking as the default approach, and no code changes on this checkpoint. Keep the detailed technical record on `runtime/v0-bootstrap`, the branch carrying the retail executable reverse-engineering work.

## Merge checkpoint — 2026-12-22

Local DeepSeek-session work (`0d29061`, retail startup Win32/file/time providers and CPU opcodes) was merged with the remote bootstrap work (`963c784`, PE32 base-relocation support, native DLL rebasing, and the ZBD/texture R&D notes above). The merge conflict was in `runtime/src/cpu.rs`; resolving it also required extracting the base-relocation byte iteration in `runtime/src/image.rs::relocate_to` into an owned `Vec<u16>` to satisfy the borrow checker (the in-place mutation of `self.bytes` could no longer coexist with the prior immutable `chunks_exact` borrow). `cargo fmt`, `cargo test`, and `git diff --check` all pass (184 tests). Pushed to `origin/runtime/v0-bootstrap`.


## Post-merge code audit — 2026-12-22

### Verified branch state

- Repository: `JaspreetSingh199/reco-recomp`
- Branch: `runtime/v0-bootstrap`
- Merge commit: `6dc9b37951eaf522203e3d9578811fef4f1ec98e`
  - First parent: local startup work `0d290617f68278e0a02a226d2cd6451409c9cc76`
  - Second parent: remote bootstrap/R&D work `963c784043d460251372eabc1e199c3c9374310b`
- The merge commit records `cargo fmt --check`, `cargo test` (184 passed), and `git diff --check` as passing.
- Follow-up documentation correction: `579ebb0c57e68d25eb300ec489508e22683176c9` clarifies the `MappedImage` module-level description: `from_pe` maps at the preferred base, while `relocate_to` is an explicit supported PE32 rebasing operation. This was a documentation-only change; no new build/test result is claimed for it.

### Static code audit after the merge

**PE directory parsing**
- `Pe::parse` stores data-directory entries in order in `Pe.directories`.
- The native loader reads `directories.get(5)`, which is the PE32 Base Relocation directory (index 5). Missing entries become `(0, 0)`, and rebasing then fails closed if needed.
- This confirms the directory index is correct. It does not by itself validate all relocation semantics.

**Current `MappedImage::relocate_to` behavior**
- Supports `IMAGE_REL_BASED_ABSOLUTE` (0) and `IMAGE_REL_BASED_HIGHLOW` (3).
- Checks relocation directory bounds, block minimum/even size, block end, target RVA addition, target bounds, and new image base range.
- Recomputes `entrypoint_va` after rebasing.
- The merge's owned `Vec<u16>` resolves the Rust borrow conflict.
- **Remaining correctness gap:** it mutates `self.bytes` while iterating. If an early HIGHLOW entry succeeds and a later entry is malformed/unsupported/out of bounds, the function returns an error after leaving earlier bytes modified. Rebase must become transactional: apply to a cloned byte buffer, precompute the new entrypoint, and commit bytes/base/entrypoint only after every block succeeds.
- **Test gap:** `runtime/src/image.rs` currently has no tests calling `relocate_to`. Its existing tests cover PE mapping, guest-memory permissions and module memory routing, not relocation success/failure. Add synthetic relocation-directory tests before relying on the new loader path.

**Native module loading**
- `native_module_load_order` normalizes configured module names, rejects duplicate configured names, reads import directories, and topologically orders dependencies that are explicitly supplied.
- `load_native_module` keeps a preferred base when it does not overlap the primary image or an already-added module. On collision it searches from `0x60000000` in `0x01000000` increments and calls `relocate_to`.
- Module bytes/base are registered after `mapped.add_module`; exports use the selected mapped base.
- Forwarder resolution currently resolves only through `loaded_module_bytes` / `loaded_module_bases`. It does not automatically load a missing system DLL such as KERNEL32 or provide an audited host-forwarder mapping.
- Unrequested unresolved forwarded exports are logged and omitted from the GetProcAddress export map. Requested/static forwarders still fail when their target module is absent. Keep this distinction explicit; never convert a missing target into a fake successful export.
- The old `DEEPSEEK_BOOT_TASK.md` collision and KERNEL32-forwarder output predates merge commit `6dc9b379`. Treat it as historical evidence until the exact probe is rerun against the merged HEAD. Do not assume the collision still reproduces.

### Next execution checkpoint

First rerun the exact retail probe against the merged branch and capture the complete output. Use the known local paths and do not modify the game install or Wine prefix:

```fish
set -l game "$HOME/Desktop/HW/Recoil_Game"
set -l dll "$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64"
runtime/target/release/recoil-runtime boot-probe "$game/Recoil.exe" \
  --max-steps 2000000 \
  --guest-path 'C:\\Recoil\\Recoil.exe' \
  --module MFC42.DLL="$dll/mfc42.dll" \
  --module MSVCP50.DLL="$dll/MSVCP50.DLL" \
  --module MSVCRT.DLL="$dll/msvcrt.dll"
```

Then proceed in this order:

1. If the module-overlap error remains, add temporary diagnostic context identifying the configured module name/path, preferred base, selected candidate, and the already-mapped module name/base/range. Do not guess which DLL collides.
2. Make `relocate_to` transactional and add focused synthetic tests for HIGHLOW, ABSOLUTE padding, multiple entries, lower-base delta, same-base no-op, missing directory, truncated/invalid blocks, unsupported types, out-of-range directory/target, and rollback after a later failure.
3. Test the native-module base allocator with overlapping and non-overlapping ranges. Preserve preferred bases whenever safe; never silently overlap images.
4. Resolve required KERNEL32 forwarders only through an explicitly loaded compatible 32-bit guest module or a separately audited ABI-compatible provider. Preserve name/ordinal forwarders, recursion/cycle checks, and exact provider identity.
5. Re-run `cargo fmt --manifest-path runtime/Cargo.toml --check`, `cargo test --manifest-path runtime/Cargo.toml`, and `cargo build --manifest-path runtime/Cargo.toml` locally. No hosted CI until the user's restriction expires.
6. Re-run the retail probe and record the exact next EIP/opcode, loaded module map, unresolved imports, and callback progress. Do not claim boot until real guest execution reaches and visibly renders the retail menu.

### Evidence discipline

The merge commit's 184-test result is recorded as commit-authored evidence. The post-merge audit above is static source inspection plus GitHub branch/commit inspection; no local compile, test, release build, or retail runtime probe was executed during this audit. Keep those evidence categories separate.


## Installer MFC42 import follow-up — 2026-12-22

The user inspected the installer-extracted `$HOME/Recoil_Extract/msvc_dlls/mfc42.dll`:

- `objdump -p` again confirms IAT RVA `0x000CF06C`, ordinal `0x0042`, symbol `_EH_prolog`, bound address `0x7801A540`.
- The displayed grep excerpt (output lines 74–106) contains the thunk entries but not enough surrounding import-descriptor context to identify the DLL name. Do not claim the CRT module identity from this excerpt.
- `find "$HOME/Recoil_Extract" ...` returned only `/home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll`; no installer-extracted `msvcrt.dll`, `msvcr*.dll`, or `msvcp*.dll` was found in that extraction tree.
- The previous hash for this MFC42 is recorded above. No additional CRT binary is available from the shown extraction result.

Next:
1. Print the complete import descriptor block, including the DLL name, rather than grepping only the symbol:
   ```fish
   set -l mfc "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"
   objdump -p $mfc | sed -n '1,125p'
   ```
   Identify which descriptor owns IAT RVA `0x000CF06C`. If the descriptor is still ambiguous, inspect the PE import directory with a parser that prints each descriptor's DLL name and FirstThunk/OriginalFirstThunk ranges.
2. Once the CRT DLL name is known, search the original installer payload/cabinets (not only the extracted MFC42 output directory) for that exact DLL. The uploaded setup includes `data1.cab`, `_user1.cab`, and `_sys1.cab`; use cabinet listing/search first, then extract only the matching CRT DLL to a separate research directory. Do not overwrite Wine system DLLs or touch the Wine prefix.
3. If no matching CRT is bundled, record that as a provenance gap and compare clearly labelled candidates only. Do not treat Wine's system MSVCRT as the exact retail implementation without identity evidence.

No runtime implementation, provider registration, local test, or runtime probe is claimed from this output.


## CRT identity confirmed for MFC42 _EH_prolog — 2026-12-22

The user supplied the full PE import-directory header and descriptor context for the installer-extracted MFC42:

- MFC42 PE timestamp: Tue Jun 10 05:15:41 1997.
- PE32/i386, ImageBase 0x5F400000, SizeOfImage 0x000ED000.
- Import directory RVA 0x000CF840, size 0x94.
- Import descriptor:
  - DLL Name: MSVCRT.dll
  - FirstThunk RVA 0x000CF000
  - OriginalFirstThunk RVA 0x000CF900
- IAT RVA 0x000CF06C is ordinal 0x0042, _EH_prolog, bound address 0x7801A540.
- Therefore the import module identity is now confirmed as MSVCRT.dll. This supersedes the previous uncertainty about the DLL name.
- The MFC42 file hash is recorded in the prior MFC42 section: f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1.
- The user's extraction-tree search found only the extracted MFC42 DLL, not an MSVCRT DLL. The actual CRT implementation has not yet been located or inspected.

### Next exact step

Search the original installer cabinets for MSVCRT.dll (case-insensitive), starting with cabinet inventory/listing. The current upload set includes data1.cab, _user1.cab, _sys1.cab, and other installer archives; the user also has the original installer directory available. Do not assume the CRT is bundled until the cabinet contents confirm it.

If present, extract only the matching 32-bit MSVCRT into a separate research directory, hash it, inspect PE timestamp/version/ImageBase/export directory, resolve export ordinal 0x42 and the _EH_prolog export RVA, then disassemble the actual implementation. Keep the original installer and Wine prefix untouched.

If absent, record that the installer does not supply the matching CRT and compare an explicitly identified system/runtime candidate only as comparative evidence. Do not label Wine's MSVCRT as the exact retail CRT without provenance evidence.

No runtime code/provider changes or test/runtime claims are associated with this update.


## InstallShield CAB inventory correction — 2026-12-22

The user attempted to search the original installer cabinets with cabextract:

- data1.cab
- _user1.cab
- _sys1.cab

All three returned the same diagnostic: "found InstallShield header. Use unshield ... to unpack this file" and "no valid cabinets found". This is an expected format/tool mismatch, not evidence that the files are corrupt or that MSVCRT.dll is absent.

Next step: use the InstallShield-aware `unshield` utility. From the installer directory, list each cabinet (for example, `unshield l data1.cab`) and search the listing for MSVCRT.dll. Repeat for _user1.cab and _sys1.cab. Do not use cabextract absence/failure as evidence about cabinet contents.

If unshield is not installed, check availability with `command -v unshield`; install the distro package providing unshield only if needed. Once located, extract the matching file to a separate research directory (never into the Wine prefix or over a system DLL), then verify its PE32 architecture, hash, timestamp/version, export ordinal 0x42 and _EH_prolog implementation. No CRT implementation has yet been identified and no runtime code has changed.


## InstallShield cabinet confirms bundled MSVCRT.DLL — 2026-12-22

The user ran `unshield l` on all three InstallShield cabinets. The full inventory establishes:

- `data1.cab`: 220 files; includes `Msvc DLLs\MSVCRT.DLL`, size 277,776 bytes.
- Same cabinet also includes MSVCRT20.DLL (253,952 bytes), msvcrtd.dll (376,320 bytes), MSVCIRT.DLL (70,656 bytes), MSVCP50.DLL (565,760 bytes), mfc42.dll (940,304 bytes), and MSVFW32.DLL.
- `_user1.cab`: one USERSTRING resource.
- `_sys1.cab`: four InstallShield support files.
- Therefore the likely matching CRT candidate is the explicitly bundled `Msvc DLLs\MSVCRT.DLL` from data1.cab, and the cabinet inventory provides strong installer provenance. It has not yet been extracted, hashed, or verified as PE32 / exact dependency build. Do not conflate it with MSVCRT20.DLL or the debug CRT msvcrtd.dll.

### Next step

Extract only `Msvc DLLs\MSVCRT.DLL` from data1.cab to a separate research directory using InstallShield-aware extraction. Preserve the original cabinet and do not install/copy the DLL into the Wine prefix or system directories. Then record SHA-256, PE machine/optional-header details, timestamp, version resource, export table (confirm ordinal 0x42 and _EH_prolog), and disassemble the implementation at its resolved RVA/VA. Compare the DLL's export identity with the MFC42 import ordinal 0x42.

No runtime implementation or tests were changed/run in this step.


## InstallShield extraction filter returned zero files — 2026-12-22

The user attempted:
`unshield x -d ~/Recoil_Extract/crt_research data1.cab "Msvc DLLs/MSVCRT.DLL"`
The command completed but reported 0 files, and the destination search found no MSVCRT.DLL.

This does NOT contradict the earlier `unshield l data1.cab` inventory, which explicitly listed `Msvc DLLs\MSVCRT.DLL` (277,776 bytes). The most likely issue is that this unshield build's positional arguments do not treat the trailing path as a file filter (or the filter syntax/path matching differs). Do not infer absence from this extraction attempt.

Next safe diagnostic: inspect `unshield --help` / `unshield -h` and the installed version to establish supported filtering syntax. Simplest robust fallback is extracting the whole 220-file data1.cab into the already-created isolated directory `~/Recoil_Extract/crt_research`, then locate the DLL with case-insensitive find. This leaves the original cabinet and Wine prefix untouched. Before extracting, ensure the destination is the dedicated research directory and not a live game or Wine directory.

After extraction, verify the resulting file size against the listing (277,776 bytes), then hash and inspect PE/export details. No CRT implementation has yet been disassembled and no runtime code changed.


## unshield CLI syntax confirmed — 2026-12-22

The user's `unshield --help` output confirms this build supports:
`unshield x [-d DIRECTORY] CABFILE [FILENAME...]`
and that FILENAME supports wildcards. The earlier extraction used a forward-slash path string (`Msvc DLLs/MSVCRT.DLL`) while the cabinet listing displays a backslash path (`Msvc DLLs\MSVCRT.DLL`); this may explain the zero-file match. The help output alone does not prove the exact cause.

Next low-risk attempt: use a quoted basename wildcard, avoiding path separator and case matching:
`unshield x -d ~/Recoil_Extract/crt_research data1.cab '*MSVCRT.DLL'`
Then locate the extracted file and verify size 277,776 bytes. If still zero, extract the full cabinet into the dedicated research directory (no filename filter). Original cabinet and Wine prefix remain untouched. No runtime changes.


## Bundled MSVCRT.DLL successfully extracted — 2026-12-22

The user successfully extracted the exact inventory-listed file using a basename wildcard:
`unshield x -d ~/Recoil_Extract/crt_research data1.cab '*MSVCRT.DLL'`

Output:
- Extracted one file to `/home/jaspreets/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL`.
- `find -iname 'msvcrt.dll'` independently confirms the path.
- This is the 277,776-byte MSVCRT.DLL listed in data1.cab's InstallShield inventory. Verify actual size before proceeding; no hash/PE/export/disassembly output has yet been supplied.
- Installer provenance: extracted from data1.cab, whose listing identifies it under Msvc DLLs.

Next: inspect file size, SHA-256, PE machine/timestamp/version and exports. Suggested Fish commands:
```fish
set -l crt ~/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL
stat -c '%n %s bytes' $crt
sha256sum $crt
file $crt
objdump -p $crt | grep -n -B 12 -A 18 -E '(_EH_prolog|Export Address Table|Ordinal Base|Number in Export)'
```
If grep doesn't show enough context, capture the full export section with `objdump -p $crt` and inspect it. Resolve ordinal 0x42 to its RVA and disassemble that address. Do not assume the export's ordinal base or RVA. No runtime code changes yet.


## Critical import/export terminology correction and CRT fingerprint — 2026-12-22

User inspected the extracted installer-bundled `~/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL`:

- Size: 277,776 bytes (matches InstallShield inventory).
- SHA-256: `e390b0529fb9ee1214bb68302a4658b578134d92ab76bc5eb48f3badd843d210`.
- PE32, Intel i386, 5 sections.
- Export directory timestamp: `0x345E964F`.
- Export name: `MSVCRT.dll`.
- Export ordinal base: 1.
- Number of export address entries: 0x2F4.
- Name pointer table row for `_EH_prolog`: `[66] +base[67] 0042 _EH_prolog`.

**Correction:** Earlier handoff entries incorrectly called MFC42's `0x0042` value an import ordinal. In the MFC42 import-table output the columns are VMA, Ordinal, Hint, Member-Name, Bound-To, and the row is `<none> 0042 _EH_prolog`. Thus MFC42 imports `_EH_prolog` by name; `0x42` is the import hint, not an ordinal. In the CRT export name-pointer table, `0042` is likewise the hint. `+base[67]` indicates export ordinal 67 decimal (0x43), because export ordinal base is 1. The actual export RVA must be read from EAT index 66 (the row labelled `[66] +base[67]`) in the Export Address Table. Do not infer the RVA from the hint or the bound address.

This corrects all prior statements that the import itself was ordinal 0x42. Keep the name-import identity and hint separate from the export ordinal.

### Next commands

Run with Fish:
```fish
set -l crt ~/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL
objdump -p $crt | grep -n -B 3 -A 3 '\[  66\] +base\[  67\]'
objdump -p $crt | grep -n -B 8 -A 12 '_EH_prolog'
objdump -f $crt
objdump -h $crt
```
The first command should expose the EAT entry for export ordinal 67 and its RVA. Then use `objdump -d -Mintel --start-address=0x<RVA> --stop-address=0x<RVA+length> $crt` only after confirming the CRT ImageBase and RVA. For a PE image, objdump's VMA display may use image-base-adjusted addresses depending on tool output; inspect headers/sections and use a reliable RVA-to-file/VA mapping. Capture a modest range around the function, and inspect any direct branch targets as needed.

No CRT code has yet been disassembled, and no runtime implementation or tests have changed/run. This is a correction to evidence interpretation, not a code change.


## Bundled MSVCRT _EH_prolog export RVA resolved — 2026-12-22

User supplied EAT and section output for installer-bundled MSVCRT.DLL (SHA-256 e390b0529fb9ee1214bb68302a4658b578134d92ab76bc5eb48f3badd843d210):

- EAT index 66 / export ordinal 67 decimal (0x43) has RVA `0x00003F1C`.
- Name-pointer table index 66 / hint `0x0042` maps to `_EH_prolog`.
- PE image base inferred from section VMAs is `0x78000000`; .text begins at RVA `0x1000`, VMA `0x78001000`.
- Therefore function VA for this preferred image base is `0x78003F1C` (RVA 0x3F1C). This is the export implementation address to disassemble, subject to normal loader relocations at runtime.
- PE architecture i386; objdump start address `0x78001000`.
- Section .text size 0x34A80, file offset 0x600.

Next: disassemble around VA 0x78003F1C. Suggested:
`objdump -d -Mintel --start-address=0x78003ef0 --stop-address=0x78003fa0 ~/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL`
If symbol/function boundary is unclear, inspect a wider range and verify entry bytes from file offset (RVA 0x3F1C lies in .text: file offset 0x600 + (0x3F1C - 0x1000) = 0x351C). Record exact instruction sequence and follow direct branch targets. Do not yet implement a guessed provider.


## Bundled MSVCRT _EH_prolog disassembly confirmed — 2026-12-22

User supplied disassembly of installer-bundled MSVCRT.DLL at preferred VA 0x78003F1C (export RVA 0x3F1C). Exact implementation:

    78003f1c: 6a ff                   push 0xffffffff
    78003f1e: 50                      push eax
    78003f1f: 64 a1 00 00 00 00       mov eax, fs:0x0
    78003f25: 50                      push eax
    78003f26: 8b 44 24 0c             mov eax, [esp+0xc]
    78003f2a: 64 89 25 00 00 00 00    mov fs:0x0, esp
    78003f31: 89 6c 24 0c             mov [esp+0xc], ebp
    78003f35: 8d 6c 24 0c             lea ebp, [esp+0xc]
    78003f39: 50                      push eax
    78003f3a: c3                      ret

Static stack-effect derivation, where entry ESP = S and [S] is caller return address:

1. push -1: [S-4] = 0xFFFFFFFF.
2. push EAX: [S-8] = incoming EAX.
3. Read old FS:[0] and push it: [S-12] = previous SEH head.
4. Load original return address from [S] into EAX.
5. Set FS:[0] = S-12, linking this registration record.
6. Save caller EBP at [S] (overwriting old return-address slot after saving return address in EAX).
7. Set EBP = S.
8. Push saved return address and RET. Caller resumes with ESP = S-12 and EBP = S.

Resulting layout relative to established EBP:
- [EBP-0x0C] = previous SEH chain head (registration record Next).
- [EBP-0x08] = incoming EAX value.
- [EBP-0x04] = 0xFFFFFFFF (sentinel field; do not overstate its handler semantics without further analysis).
- [EBP+0x00] = caller's previous EBP.
- [EBP+0x04] = first original stack argument.
- FS:[0] points to EBP-0x0C.
- ESP on return = EBP-0x0C. The helper leaves the 12-byte SEH record below EBP allocated.

Caller correlation: MFC42's constructor caller later reads [EBP-0x0C] as the prior SEH pointer and restores it to FS:[0], matching this layout. The caller's later pushes/locals occupy addresses below the record, including its use of [EBP-0x10].

Implementation implications:
- Existing provider that returns Void without changing CPU state is demonstrably insufficient.
- Reproduction must model guest stack writes, ESP, EBP, FS:[0], and preserve incoming EAX in the record.
- EAX is clobbered: after setup it contains the original return address and remains that value after RET. Do not assume EAX is preserved.
- EBX/ESI/EDI are untouched by this helper.
- No conventional stack cleanup; return ESP = entry ESP - 12.

Evidence boundary: static deductions from user-provided disassembly and observed MFC42 caller. No runtime provider implementation, unit test, or guest execution has yet validated this behavior. Next: inspect current runtime provider/CPU state abstractions and tests, implement the exact stack/SEH effects in the appropriate path, add focused unit tests for memory/register invariants, update this handoff, then run permitted local tests (no CI until 2027-01-01).


## Runtime source audit after exact CRT disassembly — 2026-12-22

The user asked to continue by reading and updating this handoff. The current `runtime/v0-bootstrap` branch was inspected directly through GitHub at branch head `5d50be2b31ce18b249e570358f415c6b143e5d78`.

**Important correction to the previous next-step statement:** `runtime/src/cpu.rs` already contains a dedicated `exec_eh_prolog` implementation and focused tests. Do not start a duplicate implementation or claim the provider is still a no-op. The current code is already structurally consistent with the newly recovered retail disassembly.

Observed implementation (`Cpu::exec_eh_prolog`):
- Resolves return address from `fallthrough_return` for a normal CALL dispatch, or from `[ESP]` for an import-thunk tail jump.
- Validates return address executable and validates a 16-byte stack span before mutating state.
- Uses `s0 = entry ESP - 4` for a normal CALL (models the CALL-pushed return address), and `s0 = entry ESP` for a tail jump.
- Writes `0xFFFFFFFF` at `s0-4`, incoming EAX at `s0-8`, previous `FS:[0]` at `s0-12`, and old EBP at `s0`.
- Writes new `FS:[0] = s0-12`, sets EBP=s0, ESP=s0-12, EAX=return address and EIP=return address.
- This reproduces the actual helper's final state for both direct CALL and tail-jump thunk paths.

Observed tests in `runtime/src/cpu.rs`:
- `eh_prolog_call_builds_retail_seh_frame_and_returns_to_callsite`
- `eh_prolog_tail_jump_builds_same_seh_frame_and_returns_to_thunk_caller`
- `eh_prolog_rejects_guest_stack_boundary_without_mutation`
- `eh_prolog_epilogue_restores_fs0_ebp_and_esp`

The tests assert frame words, EAX/EIP/EBP/ESP, TEB `FS:[0]`, and failure atomicity at stack boundaries. A synthetic epilogue test restores the prior SEH head, EBP and ESP.

### Audit interpretation / remaining verification

The recovered MSVCRT disassembly now independently validates the implementation's stack layout and register effects. The branch already has the implementation; the immediate task is therefore **review and test verification**, not reimplementation.

Potential review points to check before changing code:
1. The current stack-span check requests 16 bytes from `new_frame`, which covers the three SEH words plus saved EBP at `[EBP]`; verify exact boundary semantics and error atomicity.
2. Confirm the `fs_base` model intentionally maps `FS:[0]` to the TEB base and that all supported guest FS overrides use the same semantics. `CpuState.fs_base` is the segment base; `read_u32(fs_base)` models offset zero.
3. `exec_eh_prolog` bypasses the generic provider convention path; keep this special handling because the helper has zero declared arguments but performs a nonstandard frame-building return sequence.
4. Check `stack_words` bookkeeping is not relied upon for correctness or diagnostics after this custom ESP/memory mutation.
5. Confirm the test helper routes both direct import CALL and `FF 25` tail-jump through the special provider path.

No local checkout was available to this assistant in this turn, and no `cargo fmt`, `cargo test`, build, or guest runtime probe was executed here. Do not claim fresh test success. A prior merge commit `6dc9b37951eaf522203e3d9578811fef4f1ec98e` reports 184 tests passing, but that is historical evidence from the merge and must not be represented as a fresh run after this source audit.

Next action when local execution is available: run targeted EH-prolog tests, then the full runtime test suite locally (no CI until 2027-01-01), inspect `git diff` and working-tree state first, and only patch a demonstrated defect. After tests, run the actual boot probe to determine whether this provider advances past the MFC constructor path. No boot/gameplay claim until observed.


## Follow-up `_EH_prolog` CPU bookkeeping audit — 2026-12-22

A second source-only review was performed against the current `runtime/v0-bootstrap` branch after the previous handoff update. No runtime source files were modified.

### Findings

- `CpuState.fs_base` is used by `effective_address()` for FS-prefixed memory operands (`rm.offset + fs_base`). `exec_eh_prolog()` reads/writes the TEB head directly at `self.state.fs_base`, so its `FS:[0]` operation is consistent with the emulator's segment-base model. The initial CPU state sets `fs_base = TEB_BASE`, and guest memory maps the TEB there.
- `Cpu::push()` writes the guest stack and also appends the value to `stack_words`. The custom `_EH_prolog` path writes the frame directly through `GuestMemory::write_u32` and adjusts ESP without appending to `stack_words`.
- In the current `cpu.rs` source, `stack_words` has only two references: the field declaration and `self.stack_words.push(value)` in `Cpu::push()`. No read, pop, or validation path consumes it. Therefore it is currently non-authoritative bookkeeping and the `_EH_prolog` path does not appear to desynchronize any active stack correctness mechanism. Do not add synthetic bookkeeping just to mirror the direct frame writes unless a future consumer is introduced.
- `adjust_esp()` validates ESP against the guest stack region. `_EH_prolog` independently validates its required 16-byte frame span before performing writes, so it does not rely on `adjust_esp()`.

### Status / next step

This source audit resolves the previous handoff's open questions about FS base semantics and `stack_words`: no defect was established in either area. The remaining critical work is dynamic verification on the user's local checkout: run the four targeted `_EH_prolog` tests and full local test suite, then re-run `boot-probe` with the retail Recoil executable and capture the first stop reason / EIP / registers after the MFC constructor path. No CI before 2027-01-01. No local test, build, or runtime execution was performed during this source-only audit.

Do not change the `_EH_prolog` implementation based on speculation. If tests pass but boot still stops, investigate the next actual stop point rather than continuing to tweak this provider.
## Follow-up runtime dispatch audit — 2026-12-22

A further read-only audit was performed against the current runtime/v0-bootstrap source after the previous CPU bookkeeping review. The exact branch version of runtime/src/cpu.rs was fetched; no runtime code was changed and no tests/build/probe were run.

### Confirmed control-flow behaviour

- invoke_provider_boundary() has a dedicated InternalProvider::CrtEhProlog branch that calls exec_eh_prolog() directly, before the generic provider argument/convention handling. This is necessary: the retail helper's stack/SEH effects are not representable as an ordinary zero-argument provider return.
- For normal CALL dispatch, exec_eh_prolog() uses the decoded fallthrough return address and models the CALL-pushed return slot at entry ESP - 4. For an import thunk's FF 25 [IAT] tail JMP, it reads the existing return address at [ESP] and uses the current ESP as the original return slot. Both paths return directly to the saved guest return address.
- The custom helper validates that the complete 16-byte frame span is inside guest stack RAM before reading or writing frame state. The old FS:[0] value is read before mutation. The normal-call path writes the saved return address into the synthetic return slot before replacing that slot with old EBP; the tail-jump path does not need that intermediate write because the return address is already on the stack.
- The dedicated tests cover both dispatch forms, exact frame words/registers, stack-boundary failure without mutation, and a synthetic caller epilogue that restores FS:[0], EBP and ESP.

### Review conclusion

No new defect was established in the _EH_prolog dispatch path. The retail disassembly and MFC42 caller evidence remain consistent with the current implementation. In particular, do not change the frame arithmetic or add stack_words entries without a demonstrated consumer or failing runtime trace.

### Next evidence-producing step

The next meaningful action is dynamic validation on the user's active local checkout, not another speculative source edit:

1. Run the four focused _EH_prolog tests and then the full local test suite.
2. Run the release boot probe against the retail Recoil.exe with the user's current command-line/options.
3. Preserve the first failure/stop verbatim: stop reason, EIP, opcode/instruction, EAX/ECX/EDX/EBX/ESI/EDI/EBP/ESP, FS base, and relevant import/provider trace.
4. If the probe advances, investigate the next reached guest instruction/provider only. If it fails inside _EH_prolog, compare the live stack and TEB bytes against the recovered retail frame before changing code.

No CI until 2027-01-01. No claim of a fresh passing test, successful boot, stable menu, mission load, or gameplay is made by this source-only audit.


## Repeatable MFC42 ordinal-540 audit script — 2026-12-22

Added `runtime/tools/recoil_ordinal540_audit.py` on `runtime/v0-bootstrap`.

Run from the runtime directory:

```fish
cd ~/Desktop/HW/reco-recomp/runtime
python tools/recoil_ordinal540_audit.py
```

The script writes `~/Desktop/recoil-ordinal540-audit.txt`. It is intentionally read-only: no build, tests, runtime probe, CI, source mutation, game/asset writes, or Wine-prefix access. It records:
- Retail Recoil.exe and extracted MFC42 file existence, size and SHA-256.
- PE32 section mapping and a direct walk of the MFC42 import descriptor's ILT, independently resolving ordinal 540 and its exact IAT slot/file offset.
- LLVM import/export listings and disassembly around the Recoil import thunk, all direct thunk callers, and MFC42 export ordinal 540.
- MFC42 global-pointer data, code references and base relocations.
- Runtime provider/dispatch source references.
- Git branch, working-tree status and recent commit history.

Expected current mapping from the user's supplied PE parser output:
- MFC42 ILT index 147; ILT RVA `0xD817C`; ILT file offset `0xD6F7C`.
- Ordinal encoding `0x8000021C` (ordinal 540).
- IAT RVA `0xCC3C0`; guest VA `0x004CC3C0`; file offset `0xCB1C0`.
- Recoil import thunk `0x004C5BA0` is `jmp dword ptr [0x004CC3C0]`.

The script uses the actual PE section table for RVA-to-file conversion and rejects RVAs that fall in virtual zero-fill tails. It does not infer ordinal identity from the order printed by `llvm-objdump`.

### Ordinal-540 evidence captured so far

The extracted MFC42 candidate's ordinal 540 export is at RVA `0x32C3`, preferred VA `0x5F4032C3`. Its observed instructions:
- preserve ESI;
- copy ECX to ESI;
- obtain address `0x5F4C86C4`;
- dereference the global pointer chain;
- write the resulting DWORD to `[ESI]`;
- return the original ECX in EAX;
- plain RET, with no callee stack cleanup.

Static data supplied by the user:
- `[0x5F4C86C4] = 0x5F4C86BC`
- `[0x5F4C86BC] = 0`

Thus the initial static data state would cause a zero DWORD to be written to the supplied object. This is not yet proof of the value at runtime after module initialization. Disassembly grep found the direct immediate address reference in the export's own helper sequence; it did not establish that no indirect/dynamic writers exist. The nearby RTTI string `.?AVCNoTrackObject` is contextual metadata only; no class identity has been assigned to ordinal 540.

### Recoil caller evidence

The verified direct callsites include:
- `0x0040702D`, passing a stack-local address (`lea ecx,[esp+4]`);
- `0x004173BF`, `0x004173CF`, and `0x004173DF`, passing three adjacent embedded subobjects at `ESI+0xE4`, `ESI+0xE8`, and `ESI+0xEC`;
- additional callers throughout the executable.

These patterns are consistent with a small embedded-object initialization helper, but the precise MFC type and semantic role remain unproven. Do not name the class or hardcode zero based on the current evidence.

### Current investigation status and next milestone

- Exact import identity, thunk, and export implementation are established for the supplied files.
- The extracted MFC42 candidate hash matches a previously inspected candidate, but exact retail provenance/ABI identity is not proven.
- Runtime global initialization/lifecycle and caller object semantics remain unresolved.
- No ordinal-540 provider has been implemented.
- No new local build/test/probe was run as part of adding the audit script.

Next: user runs the audit script and uploads its text report. Compare the PE parser's exact mapping, caller contexts, MFC relocation/global data and current provider registry. Then inspect the live boot-probe stop and runtime module mapping before deciding whether ordinal 540 needs a native guest export path or a narrow provider. Do not implement a guessed zero-writing stub. Preserve fail-closed import identity, guest-memory-only pointers, and the no-CI-until-2027-01-01 constraint.



## Ordinal-540 audit report review — 2026-12-22

Reviewed the user's generated `recoil-ordinal540-audit.txt` report (27.5 MB; 654,503 rendered lines). The report's Git snapshot identifies `runtime/v0-bootstrap` at `0cefd756acf576423ea62b94a1e2a822f43b5204`, with a clean tree at that captured moment. This is the report-time snapshot, not a claim about the branch head at the moment this note is committed.

### Confirmed MFC42 global data

The candidate MFC42 export at preferred VA `0x5F4032C3` calls a local helper that returns the address `0x5F4C86C4`, then dereferences it and writes the resulting DWORD to the object pointer supplied in ECX.

The report's data dump around `0x5F4C86A0` shows:
- DWORD at `0x5F4C86C0`: `0x5F4C86B0`
- DWORD at `0x5F4C86C4`: `0x5F4C86BC`
- DWORD at `0x5F4C86C8`: `0x5F4A854C`
- DWORD at `0x5F4C86BC`: `0x00000000` in the supplied file image.

Therefore, for the supplied on-disk candidate before any runtime initialization or mutation, the export's pointer chain resolves as `[0x5F4C86C4] = 0x5F4C86BC`, then `[0x5F4C86BC] = 0`. This predicts a zero DWORD write only for that static file-image state. It does **not** establish the runtime value after MFC initialization, relocation, or other writes. Do not implement a constant-zero provider from this observation.

### Import thunk and caller evidence

- Recoil's import thunk is at `0x004C5BA0`; it tail-jumps through IAT slot `0x004CC3C0`.
- The report's direct-caller listing identifies a call at `0x0040702D`. Its immediate setup uses `lea ecx,[esp+0x4]`, so the supplied object address is a stack-local address.
- Other recorded direct callers pass embedded addresses `ESI+0xE4`, `ESI+0xE8`, and `ESI+0xEC` at `0x004173BF`, `0x004173CF`, and `0x004173DF`.
- These call patterns support the narrow description "one-DWORD embedded/stack object field initializer". They do not identify the C++ class or prove the intended runtime value.

### Recommendation

Do not add an ordinal-540 shim yet. The static export body is simple, but a faithful implementation still needs the guest-visible value and lifecycle of the global pointer chain, plus confirmation that the supplied MFC42 candidate is the correct compatible module. The safest next step is a read-only source/runtime audit of MFC42 module mapping, initialization order, relocation handling, and all writes/references involving `0x5F4C86BC` and `0x5F4C86C4`. If the runtime can load and execute the exact compatible MFC42 export as guest code, prefer that over a guessed provider. Otherwise implement a narrowly scoped provider only after the global's initialized value and call-site expectations are proven.

No runtime source was changed by this report review. No build, test, boot probe, CI, game launch, asset write, or Wine-prefix operation was performed. Keep the no-CI-until-2027-01-01 constraint. Preserve fail-closed provider resolution.


## Native MFC42 loading path audit — 2026-12-22

Reviewed the current `runtime/v0-bootstrap` source in GitHub (including `runtime/src/cpu.rs`, `runtime/src/image.rs`, `runtime/src/compat.rs`, and `runtime/src/iat.rs`) after the ordinal-540 report. This was a source-only audit; no local build, test, probe, game launch, or CI was run.

### Important finding: ordinal 540 can be tested as real guest MFC code

The runtime already has a native PE32 module path. `boot-probe` accepts repeatable `--module DLL=path` arguments. The path:

1. Parses and maps each supplied PE32 module.
2. Keeps its preferred base unless it collides with the primary image or an already mapped module.
3. If a collision exists, rebases only when a valid supported base-relocation directory is present; unsupported relocation types fail closed.
4. Resolves native-module dependencies in dependency-first order.
5. Binds imports using registered guest addresses and records unresolved imports as explicit unimplemented traps.
6. Adds the module to the shared guest address space.
7. Calls its DLL entrypoint with `DLL_PROCESS_ATTACH` before starting the primary Recoil entrypoint.

The supplied MFC42 candidate has preferred ImageBase `0x5F400000`; Recoil's image base is `0x00400000` and SizeOfImage is `0x003C9000`. Those ranges do not overlap. The MFC42 data/code addresses in the ordinal-540 report (including `0x5F4C86C4`) therefore align with the existing loader's preferred-base mapping path, assuming no other supplied module collides with that range. This is a strong reason to test the native export rather than writing a Rust shim.

The MFC42 candidate hash remains `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`. Its exact retail provenance and ABI compatibility are still not proven.

### What this does and does not establish

- The runtime source has a mechanism capable of mapping MFC42 at its preferred guest base and executing its DLL attach entrypoint.
- The MFC42 export ordinal 540 can then resolve to its actual guest VA, `0x5F4032C3`, through the existing native export resolver.
- The static pointer chain at `0x5F4C86C4 -> 0x5F4C86BC -> 0` remains only the candidate's file-image initial state. Native DLL attach and later MFC initialization may mutate it.
- Native mapping alone does not prove the MFC candidate's imports are all satisfied. The supplied CRT and any other required dependency modules must be provided or already supported by explicit bootstrap providers. Missing imports must remain traps; do not fabricate return values.
- Do not register a duplicate internal ordinal-540 provider when the native MFC42 module is supplied. The native export should own that import identity.

### Recommended next local experiment

Use the user's extracted candidate and installer-bundled CRT paths, adjusting only if their local filenames differ. From Fish:

```fish
cd ~/Desktop/HW/reco-recomp/runtime

cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe --max-steps 100000 --module mfc42.dll=/home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll --module msvcrt.dll=/home/jaspreets/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL
```

This is a bounded diagnostic probe, not a gameplay attempt. Capture the complete output, especially:
- Native module base/entrypoint/import counts.
- Each DLL_PROCESS_ATTACH result.
- The first unresolved import/trap or unsupported guest instruction.
- EIP and all general registers, ESP/EBP, FS base, and guest memory around `0x5F4C86BC` / `0x5F4C86C4` if the probe reaches the constructor.

If the loader fails before Recoil entry because MFC42's imports are unresolved, record the exact module/symbol and do not add a broad stub batch. If MFC42 attaches and the probe advances past `0x004C5BA0`, inspect the next real stop. If it reaches ordinal 540 and executes the native export, compare the resulting object field with the guest global value after DLL attach. That observation will settle whether the static zero chain was changed during initialization.

No runtime source edit is recommended yet. First use the native loader path already present. After the user supplies the probe output, investigate only the first actual blocker. No CI until 2027-01-01; preserve the current branch and all local changes.


## Native MFC42 + installer CRT probe — user-run result, 2026-12-22

The user ran the previously recommended bounded probe from `runtime/v0-bootstrap` with these native guest modules:

- `mfc42.dll=/home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll`
- `msvcrt.dll=/home/jaspreets/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL`
- Primary executable: `/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`
- Instruction budget: 100,000

### Observed results

- Build completed and the release executable launched. The compiler emitted 25 warnings, including several `unreachable pattern` warnings in `src/cpu.rs` and `src/dispatch.rs`; these are cleanup/audit items, not the reported runtime stop.
- Native DLL attach succeeded:
  - `msvcrt.dll`: entrypoint `0x78001000`, result `1`.
  - `mfc42.dll`: entrypoint `0x5F406C92`, result `1`.
  - `messages.dll`: entrypoint `0x10001190`, result `1`.
- Native modules were mapped at:
  - `msvcrt.dll`: base `0x78000000`, 142 imports.
  - `mfc42.dll`: base `0x5F400000`, 510 imports.
  - `messages.dll`: base `0x10000000`, 47 imports.
- Recoil then executed 100,000 guest instructions. The probe stopped only because the instruction budget was exhausted, at EIP `0x7800347E`.
- Reported registers/state: EAX `0x00000011`, ESP `0x7FFFE2D8`, EBP `0x004DCD4C`, FS base `0x7FFDE000`. The probe output did not include ECX, EDX, EBX, ESI, EDI, or EFLAGS.
- 421 approved guest imports were bound (411 callable, 10 data).
- `FindWindowA` for class `recoilclass` returned zero, followed by successful `REGCLASS` instrumentation for that class.
- No DirectDraw primary surface exists: `surfaces=0 primary=0x0`; framebuffer reports `no primary surface`.
- CRT diagnostic fields show `app type: None`, user math-error handler None, and x87 control word `0x0009001F`. The reported guest `_fmode`, `_commode`, and `_adjust_fdiv` values are zero. Do not infer a CRT failure from these fields alone without checking their expected initialization semantics and the live execution path.

### Interpretation

This is a significant positive result for native module loading: all three DLL process-attach calls returned success, and the previous MFC42 ordinal-540 import-dispatch stop did not recur. The runtime advanced well beyond the earlier 24,255-instruction stop. Do not add an ordinal-540 shim; the native MFC42 export path is now being exercised through the mapped DLL.

This is **not** proof that all MFC/CRT initialization is correct, nor that Recoil has booted. The budget stop occurred in the mapped MSVCRT address range, but the available output is insufficient to determine whether execution is in a legitimate CRT routine, a repeated callback/loop, or an unintended control-flow path. No primary DirectDraw surface or framebuffer exists, so there is no rendered menu/gameplay evidence.

### Next investigation — find why execution is spending its budget in MSVCRT

Do not simply raise the instruction budget and call this progress. First obtain a bounded execution trace around the stop:

1. Add or use a diagnostic mode that records the last ~100–200 guest instruction addresses/opcodes and CALL/RET/import-dispatch transitions, with module-relative addresses and resolved symbols/ordinals where available.
2. Include all general registers and EFLAGS in the stop dump, plus ESP/EBP and FS base. Preserve the exact CPU state at the budget boundary.
3. Resolve EIP `0x7800347E` against the exact supplied MSVCRT file and inspect the surrounding function/disassembly. Determine whether the address is a loop body, callback, CRT startup routine, or another code path.
4. Check whether the trace repeatedly cycles through a small address range, and identify the caller/return address chain. If it is a legitimate long-running initialization path, establish why it has not returned; if it is a spin caused by an unsupported or incorrectly modeled API/state, identify the first divergence and fix only that demonstrated behavior.
5. Keep the native MFC42 and MSVCRT modules loaded for this experiment. Do not replace them with speculative internal shims or bulk-register missing imports.
6. Re-run with the same 100,000-step budget after instrumentation, then adjust the budget only if the trace proves useful forward progress.

The compiler's duplicate/unreachable pattern warnings should be inspected separately after the runtime trace is captured; avoid mixing cleanup changes with the next execution diagnosis unless one warning is directly implicated.

### Validation and evidence boundaries

The above runtime output was supplied by the user. It establishes successful release launch, three successful DLL attach return values, 100,000 executed guest instructions, and the exact budget-stop state. It does not establish fresh tests passing, a successful boot, a stable main menu, mission load, or gameplay. No CI was triggered. Continue honoring the no-CI-until-2027-01-01 constraint, preserve local changes, and never touch `main`.


## Main-menu campaign handoff — 2026-12-22

### Current branch and latest tooling

Active branch: `runtime/v0-bootstrap`. Never touch `main`. No CI until 2027-01-01.

A continuous local campaign script was added:

- File: `runtime/tools/recoil_main_menu_campaign.fish`
- Commit: `cca0ce5f47e1662972f28eb55992b381bbc64d85`
- URL: https://github.com/JaspreetSingh199/reco-recomp/blob/runtime/v0-bootstrap/runtime/tools/recoil_main_menu_campaign.fish

Run from Fish:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_main_menu_campaign.fish
```

The script:
1. Checks repository branch, input paths, hashes and Git state.
2. Runs the local `cargo test` suite.
3. Runs `cargo build --release`.
4. Runs one continuous guest boot probe with a 100,000,000 instruction cap and 45-minute wall-clock timeout, loading the extracted native MFC42 and MSVCRT modules.
5. Enables `RECOIL_EIP_TRACE=1` and `RECOIL_MFC_TRACE=1`, writes the guest framebuffer to the campaign output directory, and extracts screen/event transition evidence.
6. Checks for trace evidence involving the known main-menu candidate object `0x004F3E70`.

Output is created under `~/recoil-main-menu-campaign-YYYYMMDD-HHMMSS/`. Upload the complete directory as an archive, including `recoil-frame.ppm` if generated.

Safety and interpretation:
- This is local execution only; no CI is invoked.
- It does not modify the retail executable, game assets, saves, Wine prefix, or `main`.
- It does not inject synthetic menu commands or fabricate DirectPlay/DirectInput/API success.
- It is one continuous process execution, not a sequence of restarted probes with increasing budgets.
- The current runtime does not provide a verified automatic "main menu visible" stop condition. The script's `MAIN_MENU_CANDIDATE_REACHED` marker only means the trace showed a known object/address; it is not proof of a visible or interactive menu. Inspect the framebuffer and screen-manager trace before claiming the menu is reached.
- The script has been committed but has not yet been locally executed or validated by the user. Do not claim its tests/build/probe pass until the user returns the output.

### Latest focused event/device investigation

The user supplied archive `recoil-boot-diagnostics-20261222-170853.tar.gz` from the focused diagnostic script. The observed execution counts were:
- `0x00442D3D`: 9,806
- `0x00442D72`: 9,798
- `0x0048AE70`: 9,798
- `0x00443140`: 9,798

Interpretation refined after disassembly:
- The `0x00442D00` region contains an inner indirect/virtual callback path and a separate outer update path. Do not describe all 9,798 repetitions as the same DirectPlay polling loop.
- The outer path repeatedly reaches `0x0048AE70` and then `0x00443140`.
- `0x0048AE70` reads global `0x0056AA28`. In the supplied trace this global is zero, and the function returns zero immediately; the later code using `0x0056AAF0` is not reached in that state.
- This is not proof that DirectPlay is missing or that either global should be forced nonzero. Exact object/callback semantics and initialization writers remain to be established.
- Current investigation targets: identify the function pointer stored at `0x004CC64C`; decode manager vtable slots `+0x64` and `+0x70` around `0x004D09E0`; understand `0x00443140`; find all writes to `0x0056AA28` and `0x0056AAF0`; establish why screen state does not advance.
- Do not fake DirectPlay/DirectInput success, patch globals, force callbacks to return success, or change screen state to manufacture apparent progress.

### Earlier focused diagnostics tooling

The broader diagnostics script is `runtime/tools/recoil_boot_diagnostics.fish`. It was fixed for Fish block syntax and extended with event/device disassembly and source-reference collection.

Relevant commits:
- `1df82abe92e0d4440a3d6e8c50e32c2151532404` — initial diagnostics script.
- `7fbc196212d3806e05fa17528285f271c012d873` — Fish block terminator fix.
- `274ba8e6bac00c4f23dab6d969eb498f9c2a4190` — enable targeted EIP/MFC trace.
- `c5c34e008c9faef61981330272284be8acf3e06b` — focused event/device investigation.
- `0636916c53515b826acebcbdccf8ecaadf44a9da` — correct bundle index.

There was an earlier local Git pull conflict because the executable permission had been changed with `chmod +x`. The user was advised to restore the tracked non-executable mode with `chmod -x runtime/tools/recoil_boot_diagnostics.fish` before pulling. Do not use reset/clean/stash to resolve local changes. Both scripts are invoked explicitly through `fish`; executable permission is unnecessary.

### Immediate next step

Wait for the user to run `runtime/tools/recoil_main_menu_campaign.fish` and upload the resulting campaign directory. Review:
- test and release-build logs and exit statuses;
- complete probe stop reason, final EIP/registers and native DLL attach results;
- screen-manager state transitions, event callback entries and whether object `0x004F3E70` is actually observed;
- framebuffer image itself (not just non-black pixel count);
- Git state captured by the script.

If the campaign hits the 100M instruction cap or 45-minute timeout, do not just increase the budget again. Correlate repeated EIPs and manager/global state, identify the first real stalled subsystem, and implement only evidence-backed behavior. If it reaches a message-queue idle boundary, distinguish that from a successful visible menu and inspect the framebuffer.

The actual milestone remains a stable, visibly rendered main menu. A successful probe, created window, DirectDraw surface, or non-black framebuffer alone is insufficient. Gameplay is a later milestone and must not be claimed from menu evidence.

No local tests/build/probe were performed by the assistant while writing this handoff. Preserve all existing local user changes and continue to avoid CI until 2027-01-01.


## Intro-to-menu fallback runner — 2026-12-22

Added `runtime/tools/recoil_intro_to_menu.fish` on `runtime/v0-bootstrap`.

Commit: `807bffdc69eea909b79c67a559685219410d2c07`
URL: https://github.com/JaspreetSingh199/reco-recomp/blob/runtime/v0-bootstrap/runtime/tools/recoil_intro_to_menu.fish

This is the focused replacement for the older main-menu campaign invocation. It follows the newer `runtime/docs/RETAIL_MENU_BOOT_PATH.md` evidence: retail AVI open is intentionally unsupported, allowing the game's own null-controller animation fallback to enqueue the main-menu candidate naturally. It does not set screen state, call menu callbacks, inject synthetic input, or fabricate API success.

### Run

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_intro_to_menu.fish
```

Default paths:
- Game root: `~/Desktop/HW/Recoil_Game` (fallbacks include `~/Desktop/HW/RecoilRetail`, `~/RecoilRetail`, and `~/Games/Recoil`).
- MFC42: `~/Recoil_Extract/msvc_dlls/mfc42.dll` or game-root system32.
- MSVCP50: `~/Recoil_Extract/msvc_dlls/MSVCP50.DLL` or game-root system32.
- MSVCRT: `~/Recoil_Extract/crt_research/Msvc_DLLs/MSVCRT.DLL` or game-root system32.
- Required game-root contents: `Recoil.exe`, `messages.dll`, `Video/zipperlogo.avi`, `Video/intro_01.avi`, `zbd/zrdr.zbd`, and `zbd/m1/`.

Override any detected paths with `RECOIL_GAME_ROOT`, `RECOIL_MFC_DLL`, `RECOIL_MSVC_DLL`, and `RECOIL_CRT_DLL`.

The script performs a local release build and one bounded 2,000,000-instruction probe (15-minute wall limit), enabling EIP, MFC, window, AVI and MCI traces and preserving the actual primary-surface PPM. Output is under `~/recoil-intro-to-menu-YYYYMMDD-HHMMSS/`. It captures AVI fallback, animation-gate, event-queue/screen transition and stop evidence.

### Evidence boundary

- The retail disassembly and current source document a natural AVI failure → null video controller → intro update returns zero → enqueue of candidate `0x004F3E70` path.
- The new script has been committed but has not been run by the assistant or validated on the user's machine.
- The PPM may still show the splash, a partial screen, or no framebuffer. Do not claim success until the captured pixels visibly show the intended retail screen.
- If the screen remains at splash, inspect `03-analysis.txt` and `02-probe.log`: confirm AVI open returned `AVIERR_UNSUPPORTED`, the animation gate returned zero, event enqueue/acceptance occurred, and manager screen index changed. Fix the first missing natural step only.
- No CI was triggered. Preserve local changes; never touch `main`.



## Runner path-discovery fix — 2026-12-22

User's first invocation stopped at preflight because the script did not find MSVCP50.DLL under its three exact-case guesses. No build or guest probe ran.

Fixed in commit `d0d1a2606028912adfa816323b8b0c39126274e4`:
- Search case-insensitively for `msvcp50.dll` under `~/Recoil_Extract`, `~/Desktop/HW`, `~/Downloads`, and `~/Games` after checking the known direct paths.
- Corrected output-directory visibility inside the Fish `fail` function by making `OUT` global.
- No runtime code changed; no CI triggered; no build/probe run by assistant.

User should pull and rerun:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_intro_to_menu.fish
```

If MSVCP50.DLL truly is not present in those folders, the script will still stop safely. The next step is to locate/extract the retail MSVCP50.DLL from the user's InstallShield `data1.cab` / recovered retail files, not substitute an arbitrary modern DLL.


## MSVCP50 candidates found — 2026-12-22

User's local search found:
- `~/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/MSVCP50.DLL`
- `~/.wine98/drive_c/windows/syswow64/MSVCP50.DLL`
- `~/Development/recoil-recomp/game/MSVCP50.DLL`

Updated `runtime/tools/recoil_intro_to_menu.fish` to check all three explicit paths before recursive search.

Commit: `657ca486b7b412e1a03dcc7cbfe6aed2b0eccfcd`.

The copy under `~/Development/recoil-recomp/game/` is the best first candidate because it appears to be in a reconstructed Recoil game workspace. However, its exact retail identity/hash has not yet been verified in this turn. The Wine-prefix copies are fallback candidates only; don't assume they are byte-identical to the retail DLL.

Next: user pulls and reruns. If it reaches probe, inspect preflight hashes to verify selected MSVCP50 path and compare with known retail cabinet provenance. No CI/build/probe performed by assistant.


## Complete game-root discovery fix — 2026-12-22

User reran the intro runner; MSVCP50 discovery passed, but the script selected a directory containing Recoil.exe that did not contain the required Video directory. No build or probe ran.

Fixed in commit `917a4bf9f99d490e3669c5ee096330e596370372`:
- A valid game root now requires Recoil.exe, Video/zipperlogo.avi, Video/intro_01.avi, zbd/zrdr.zbd, and zbd/m1/.
- If the known candidate roots are incomplete, the script searches Recoil.exe locations under ~/Desktop/HW, ~/Development, ~/Games, and ~/Recoil_Extract and validates the full required tree before selecting one.
- This avoids selecting the first partial Recoil.exe directory.
- No build, test, or probe performed; no CI triggered.

User should pull and rerun. If no complete tree is found, next action is to locate/extract the Video and root ZBD assets into the reconstructed game root, not relax the checks or fake AVI fallback.


## 2026-12-22 — Installed retail game root validation

User-provided filesystem inventory confirmed the installed retail game is already present at `/home/jaspreets/Games/Reco` (also a copy at `~/Desktop/HW/Recoil_Game`). The install uses lowercase `video/`, not `Video/`. Mission archives are under `zbd/m1/` through `zbd/m13/`; the retail root contains `zbd/image.zbd` and `zbd/interp.zbd`, while the Mission 1 renderer archive is `zbd/m1/zrdr.zbd`. There is no root-level `zbd/zrdr.zbd`. The previous runner's validation was therefore wrong in two ways: case-sensitive `Video/` and an incorrect root archive path.

Updated `runtime/tools/recoil_intro_to_menu.fish` in commit `c84cdd884c60bfd90e27dfa631032fcbe3c581d4` [skip ci]:
- Search `~/Games` first, then other known workspace locations.
- Resolve the video directory and AVI filenames case-insensitively.
- Validate `zbd/image.zbd`, `zbd/m1/`, and `zbd/m1/zrdr.zbd`.
- Record the actual resolved AVI and archive paths in preflight hashes.

This is a script-only correction. It has not yet been pulled or run on the user's machine. No runtime build, probe, CI, retail-file modification, or Wine-prefix modification was performed. Next action: pull `runtime/v0-bootstrap` and rerun `fish runtime/tools/recoil_intro_to_menu.fish`; inspect the new preflight result before making any runtime changes.


### 2026-12-22 follow-up — corrected preflight block

The first attempted script edit updated root discovery but failed to replace the later hard-coded validation block. User's subsequent run therefore still hit the stale `$GAME/Video` check. This was our script-edit error, not a user environment issue. Fixed the exact validation block in commit `2225cc3d5772ce27199342b84d5a90d447d9a9f3` [skip ci]. It now resolves the lowercase/case-insensitive video directory, both AVI paths, and validates `zbd/image.zbd` plus `zbd/m1/zrdr.zbd`. The script hashes the resolved files in preflight. Not yet run locally or by user; next pull and rerun.


## Focused control-flow follow-up — 2026-12-22

The user supplied the latest output from `recoil_intro_to_menu.fish`. That run passed preflight, built the release runtime, and reached the 2,000,000-instruction cap after entering the Recoil InitInstance path. Native process attach succeeded for MSVCRT, MFC42, MSVCP50, and messages.dll; MFC AfxWinMain, InitApplication, InitInstance, default-screen initialization, and window-class registration were observed. The captured primary-surface PPM was 1024x768 with non-black pixels, but this is not menu proof.

The run repeatedly executed around `0x00442d72`, `0x00442d83`, `0x00442d9b`, and `0x0048ae70`; final EIP was `0x0048ae7b`. The expected AVI open / animation-gate / main-menu candidate event trace was absent in that 2M run. Do not assume the AVI fallback path was reached. Do not claim DirectPlay is the blocker or alter its globals.

### New diagnostic runner revision

Updated `runtime/tools/recoil_intro_to_menu.fish` on `runtime/v0-bootstrap`:

- Commit: `3d137d5bce5f69a366b23cd10bba584c308f14f5` [skip ci]
- The instruction cap is now 10,000,000 (still bounded by the existing 15-minute wall timeout).
- Enables the existing `RECOIL_CF_TRACE=1` instrumentation in addition to EIP/MFC/window/AVI/MCI tracing. This records guest CALL/RET/JMP control transfers with instruction address, target, return address, and stack movement.
- `03-analysis.txt` now includes the last 250 control-flow records whose instruction, target, or return address touches the `0x0048ae..` range, to expose the caller/return path around the repeated function.
- Full control-flow trace remains in `02-probe.log`; filtered excerpt is in `03-analysis.txt`.
- No runtime implementation behavior changed. No screen state, input, DirectPlay state, or API return was forced.

### Next test

Pull the branch and run:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_intro_to_menu.fish
```

Upload the complete newest `~/recoil-intro-to-menu-*/` output directory as an archive. Review in this order:

1. Confirm preflight selected the expected retail game root and native DLL hashes.
2. Confirm build/probe exit statuses.
3. Inspect the filtered `CF_TRANSFER` lines around `0x0048ae70` to identify its actual caller, return address, and whether it is being called from a stable loop.
4. Check whether the longer run reaches `AVIStreamOpenFromFileA`, `INITIAL_SCREEN_ANIMATION_GATE`, enqueue `0x004f3e70`, and manager acceptance.
5. Inspect the PPM itself and correlate it with manager state. A non-black framebuffer is not sufficient.

Do not increase the budget again automatically. If the new trace still spends its time in the same path, use the recorded caller/return and stack evidence to inspect the exact retail instructions and relevant object/global writes. Make the smallest evidence-backed runtime correction. No CI until 2027-01-01; never touch `main`; preserve local changes. This update and runner commit were made through the GitHub connector; the assistant did not run the build, tests, or guest probe locally.


## 10M intro-run result and manager callback trace — 2026-12-22

User supplied recoil-intro-to-menu-20261222-184936.tar.gz.

### Run facts

- Branch runtime/v0-bootstrap; captured Git status was clean and aligned with origin.
- Preflight passed. Recoil.exe SHA-256: 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0.
- MFC42 SHA-256: f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1.
- MSVCP50 selected from ~/Development/recoil-recomp/game/MSVCP50.DLL, SHA-256 91cd76f9fa3b25008decb12c005c194bdf66c8d6526a954de7051bec9aae462a.
- Selected MSVCRT SHA-256: e390b0529fb9ee1214bb68302a4658b578134d92ab76bc5eb48f3badd843d210. This differs from the known REDIST retail hash e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553; verify provenance before treating it as the exact retail CRT.
- Build exit 0; probe exit 0; guest instruction budget exhausted at 10,000,000 instructions.
- Final EIP 0x00442d3d, EAX 1, ESP 0x7fffef04, EBP 0x7fffef40.
- Native attach succeeded for MSVCRT, MFC42, MSVCP50, and messages.dll. InitApplication and InitInstance executed; default screen/window class initialisation succeeded.
- Primary DirectDraw surface 1024x768x16 exists. The captured PPM was inspected: it is still the red Recoil / Zipper Interactive / EA retail splash, not the menu.
- No AVI open / animation-gate / candidate enqueue / menu acceptance evidence appears in this run.

### Confirmed retail loop from the uploaded Recoil.exe

Disassembly around 0x00442d00 shows:
- 0x00442d37 loads an indirect function pointer from 0x004cc64c.
- 0x00442d49 calls that function pointer with a pointer to manager+0x34 and four zero arguments.
- 0x00442d4b tests EAX; on nonzero, it calls the manager vtable callback at slot +0x64 (0x00442d53).
- 0x00442d56 tests callback EAX; nonzero loops back to 0x00442d3d.
- When the first call returns zero, 0x00442d72 calls 0x0048ae70 with ECX=-1. That function reads global 0x0056aa28 and returns zero immediately when it is null (also observed in the earlier trace).
- 0x00442d7c calls 0x00443140 with manager in ECX; later code continues the manager update.

Trace counts: 0x00442d3d 197,134; 0x00442d72 197,126; 0x00442d7c, 0x00442d83, 0x00442d91, 0x00442d9b, and 0x00442fbc about 197,126; 0x0048ae70 197,126; 0x00443140 197,127. This confirms the repeating manager path. It does not prove DirectPlay is the root cause or justify forcing 0x0056aa28. The prior CF_TRANSFER filtered excerpt was empty even though EIP trace counts were present; do not infer absence of calls from that empty excerpt.

### Diagnostic changes made after inspecting this run

- Commit b5a59a9f07be890da1506dbe37230b3cbea46da8 [skip ci]: added opt-in RECOIL_MANAGER_TRACE=1 snapshots in runtime/src/cpu.rs at 0x00442d3d, 0x00442d49, 0x00442d4b, 0x00442d53, 0x00442d56, 0x00442d72, 0x00442d7c, and 0x00442d81. Logs the indirect function pointer from 0x004cc64c, manager vtable slot +0x64, registers, stack arguments, manager event/pending fields, and global 0x0056aa28. It emits the first 12 occurrences and then every 50,000 occurrences per watched address.
- Commit 0769be8cb4afcc96444b4a8f79d88207935d9e84 [skip ci]: enables RECOIL_MANAGER_TRACE=1 in the runner and adds those records to 03-analysis.txt.
- Both changes are diagnostics only; no runtime compatibility behaviour or game state is modified.

### Next test and investigation

Run in Fish:

    cd ~/Desktop/HW/reco-recomp
    git pull --ff-only origin runtime/v0-bootstrap
    fish runtime/tools/recoil_intro_to_menu.fish

Inspect MANAGER_CALLBACK_TRACE:
1. Resolve the function pointer loaded from 0x004cc64c against the actual IAT/import identity and determine its return value.
2. Identify the manager vtable +0x64 target and its return EAX at 0x00442d56. The first loop branch depends on this return; do not assume it is a DirectPlay callback.
3. Compare early and periodic records for changes to manager +0xd0, +0xc4, pending count, and global 0x0056aa28.
4. Continue from the first evidenced missing dependency. Do not patch globals or synthesize an event/screen transition.
5. Verify MSVCRT provenance/hash; the latest selected file differs from the known REDIST DLL hash.

No CI was triggered. No local test/build/probe was run by the assistant. No main or retail files were modified. The splash PPM is evidence of the current visible state; menu/gameplay remains unverified.


---

## Architecture comparison with sp00nznet/recoil-recomp — 2026-12-22

A focused source-level comparison was completed and recorded in `runtime/docs/ARCHITECTURE_COMPARISON_SPOONZNET.md`.

Key conclusion:
- sp00nznet uses static recompilation: catalog/disassemble the PE, lift functions to generated C, and execute them in pcrecomp's native32 host with native Windows/game DLLs and pcrecomp graphics/input/audio integration.
- `runtime/v0-bootstrap` uses a Rust PE32 interpreter with explicit guest CPU/memory state and fail-closed IAT provider dispatch.
- These are different execution models. The upstream native32 bridge is not a drop-in subsystem for the interpreter; adopting it would effectively introduce another runtime backend.
- pcrecomp `gpu3d/d3d6` is the clearest isolated subsystem to assess behind a narrow graphics adapter, but it does not explain or directly fix the current screen-manager loop.
- The catalog/lifter is strategically valuable as a possible second backend or diagnostic oracle, but is a substantial separate milestone. No code was copied.

Immediate recommended sequence:
1. Instrument the manager loop around `0x00442D3D`: resolve `[0x004CC64C]`, record its arguments/return, record the manager vtable callback at `[ESI]+0x64` and its return, inspect `[0x0056AA28]`, and capture the `0x00443140` return. Keep records bounded.
2. Compare only the APIs actually reached by that path against upstream host semantics.
3. Separately inspect pcrecomp `gpu3d/d3d6` ABI, COM/vtable ownership, window/thread assumptions and build dependencies before deciding whether an adapter is feasible.
4. Defer Indeo/video integration until trace evidence establishes it is needed; preserve the natural retail AVI-failure/menu-event path.

Constraints unchanged: do not touch `main`; no CI until 2027-01-01; no forced screen state or fabricated event; no menu/gameplay claim without framebuffer and input proof. The architecture comparison is source review only; no build, tests or runtime were run for it.


## Synthetic 1:1 runtime gap audit — 2026-12-22

User requested a synthetic 1:1 comparison between our Rust runtime and sp00nznet/recoil-recomp because upstream boots while ours has not yet reached the retail main menu. This is a source-level comparison, not yet a complete instruction/API equivalence proof. Preserve the user's explicit direction: **do not switch architectures**. Keep our Rust guest runtime; use upstream as a behavioural and coverage reference only.

### Sources inspected

Our branch `runtime/v0-bootstrap`:
- `runtime/src/cpu.rs`, blob SHA `55092a1bc633572e491fef0f3cc3aa50d60ad410`
- `runtime/src/dispatch.rs`, blob SHA `58c0d539973e07d345a0e0233ef106cfc2a9f88c`
- `runtime/src/main.rs`, blob SHA `f4f3e5c0b39cfcc1e7fc83108603a1b584820aea`
- `runtime/docs/RETAIL_MENU_BOOT_PATH.md`, blob SHA `984228179ba08fedf38dbc574134135167b20022`

Upstream `sp00nznet/recoil-recomp` main:
- `src/runtime/host.c`, blob SHA `e1e88e6339b8d5824765cb365cec8a10b3f2e343`
- `CMakeLists.txt`, blob SHA `0446fdf87056145352efad7d9c219eafb06f1afd`
- `run_lift.py`, blob SHA `96ae8848eb51034e095008184911dbc8a6155767`
- `tools/catalog.py`, blob SHA `98308ebd012f3eba6532c2bf678e9f09bfb53781`
- `README.md`, blob SHA `818827b6b4d35d248ce1246c1ae1d32d08548fc1`

### Synthetic 1:1 gap ledger

Verdicts:
- **Equivalent in purpose**: same contract appears to be provided, though implementation differs.
- **Different model**: implementations intentionally use different execution mechanisms.
- **Unproven**: code exists, but equivalent runtime behaviour has not been demonstrated.
- **Known gap**: source explicitly shows missing/limited behaviour.
- **Intentional difference**: deliberately not implemented for current boot scope.

| Boundary | Our Rust runtime | Upstream | Verdict / next proof |
|---|---|---|---|
| PE mapping | Explicit PE parser and guest image mapping | `native32_map` at Recoil base | Equivalent in purpose; retain current loader unless a concrete loader semantic fails |
| Import binding | Exact import identity, IAT validation, synthetic guest provider addresses, fail-closed dispatch | `native32_bind` with native imports and shims | Different model; compare exact import resolution, calling convention and error behaviour |
| Guest code execution | `cpu.rs` describes an explicitly supported bootstrap x86 subset; instruction-by-instruction interpreter | pcrecomp catalog + `drive32.lift_image`, generated C bodies and dispatch table | **Known structural coverage gap**: upstream README reports 6,850 functions, 4,549 lifted bodies + 2,301 alias stubs, zero lift errors and zero unimplemented instructions. Ours is not yet whole-image coverage. Do not infer this is the current manager-loop cause |
| Guest callbacks / virtual dispatch | Guest CPU state, guest vtables, synthetic provider trampolines, callback tracing | Lifted C calls through native32/recomp dispatch | Different model; compare target, args, return, stack and side effects at real callback boundaries |
| CRT/MFC startup | Existing probe reached AfxWinMain, InitApplication and InitInstance | Native MFC42/MSVCRT path | Early startup is demonstrated on our side; compare deeper CRT/MFC contracts only where execution evidence points |
| Win32 API behaviour | Rust providers with guest-memory access | Real Windows APIs plus targeted shims | Unproven equivalence. Compare observable return values, output structures, handles, errors, callbacks and lifetime semantics |
| Message loop | USER32 providers and runtime-owned message queue / wait behaviour | Native `PeekMessageA` shim and Windows message infrastructure | High-priority semantic comparison; prove message queue ordering, HWND routing, dispatch, idle/wait and callback behaviour |
| Threads / synchronization | Runtime-owned provider model; guest runtime has explicit execution state | Native Windows host threads; upstream creates watchdog, screenshot and input threads | Potential major difference; inventory Recoil-reachable thread APIs and TLS/critical-section semantics; do not assume all upstream helper threads are guest threads |
| Window lifecycle / presentation | Rust USER32 window and message providers | DirectDraw-created game window plus pcrecomp presenter attached on the game's next PeekMessage | Unproven equivalence; compare creation, visibility, activation, WndProc, resize, focus and message delivery |
| COM | CoInitialize/CoUninitialize; CoCreateInstance provider is explicitly `OleCoCreateInstanceUnregistered` and does not activate an unregistered class | Native `CoCreateInstance` shim / host COM activation | **Known capability gap** for requested classes not registered by our runtime. Identify exact CLSIDs Recoil requests before implementing |
| DirectDraw / Direct3D | Explicit DirectDraw, DirectDraw2, palette and surface method providers and guest COM interfaces | `DirectDrawCreate` shim attaches pcrecomp `gpu3d/d3d6`, D3D11 backend | Different backend and substantial validation gap, not absence of our DirectDraw implementation. Compare required interface methods, HRESULTs, descriptors, cooperative level, surface loss/restore, refcounts and presentation |
| DirectInput | Explicit Rust provider path | Native32 DirectInput with synthetic input injection | Unproven equivalence; compare device enumeration/acquisition, state formats, cooperative level, cursor and event delivery |
| DirectSound | DSOUND ordinal provider exists | Upstream `shim_CoCreateInstance` / native DirectSound path and WAV tap | Unproven equivalence; determine whether Recoil uses DSOUND ordinal or COM CLSID route and compare actual audio output |
| Filesystem / game identity | Guest path translation and explicit providers | Native filesystem plus shims for module path, command line, drive type, CreateFile and working directory | Different model; compare guest-visible path, CD detection, sharing flags, file handles, errors and relative path semantics |
| Registry | Explicit ADVAPI32 providers | Native registry calls / shims | Unproven equivalence; compare exact keys, types, default values and errors |
| AVI/video | AVI provider deliberately returns unsupported/failure to allow natural retail fallback | Upstream installs process-local Indeo 5 and plays intro/briefing movies | Intentional difference for current boot scope; not a proven blocker for manager loop |
| Audio/video extras | Some providers deliberately fail closed | Upstream uses native libraries/codecs | Defer until execution path proves required for menu/gameplay |

### Important source facts

1. Upstream `tools/catalog.py` uses pcrecomp `rtti.py` and `disasm32.py`; its comments describe entry-point recursive descent, prologues, data scan for code pointers, and RTTI vtable slots as seeds.
2. Upstream `run_lift.py` calls `drive32.lift_image` and generates `recomp_funcs.h` and `recomp_dispatch.c`.
3. Upstream `CMakeLists.txt` requires a 32-bit MSVC/clang-cl host, links pcrecomp `native32`, `gpu3d` and presenter modules, and native Windows libraries. This is not a drop-in provider for our Rust runtime.
4. Upstream `host.c` shims include `GetProcAddress`, `PeekMessageA`, DirectSound creation, `CoCreateInstance`, registry APIs, `DirectDrawCreate`, `CreateFileA`, module identity, command line and drive type.
5. Upstream `DirectDrawCreate` calls native32's shim then `d3d6_attach` on success. Presenter attachment uses the DirectDraw window and hooks the game WndProc.
6. Our `dispatch.rs` registers DirectDrawCreate and a broad set of DirectDraw/DirectDraw2/palette/surface method providers. Therefore the honest gap is backend behaviour/coverage, not simply “no DirectDraw”.
7. Our `dispatch.rs` registers `CoCreateInstance` as `OleCoCreateInstanceUnregistered`; its comment explicitly says no COM class is fabricated or activated. This is a concrete capability difference from upstream's native COM path. Identify actual requested CLSIDs before changing it.
8. Our AVI failure path is intentional and documented as a natural fallback strategy. Do not mislabel this as the present menu blocker.
9. Upstream boots and reports main menu, New Game, briefing and first mission with scripted input, but its README also documents limitations (no Hor+, CD audio unresolved, classic path not tested after shared layer move, not played by a person on a real GPU). User has separately noted HUD issues. Treat upstream as a useful reference, not a gold standard.

### Immediate manager-loop investigation remains highest priority

Our prior 10M-instruction probe reached the splash and repeatedly executed the screen manager loop around `0x00442D3D`. It did not show an unsupported-instruction stop. Therefore interpreter coverage is a broad structural risk but is not yet established as the cause of this specific stall.

Current `cpu.rs` has `RECOIL_MANAGER_TRACE` at the following EIPs:
- `0x00442D49`: before indirect callback
- `0x00442D4B`: after indirect callback
- `0x00442D53`: before manager virtual callback
- `0x00442D56`: after manager virtual callback
- `0x00442D72`, `0x00442D7C`, `0x00442D81`: subsequent loop checks / return boundary

The current trace records registers, stack words, `[0x004CC64C]`, manager vtable, slot +0x64, event fields and global `[0x0056AA28]`. Trace is captured before each instruction at `before_eip`; use the post-call EIP entries to interpret EAX and other state as post-call state. The watched list includes post-call addresses 0x00442D4B and 0x00442D56. Need inspect the actual probe log to verify it was built from a source revision containing this instrumentation before relying on its output.

Next manager-loop steps:
1. Resolve and label the exact target stored at `[0x004CC64C]`; inspect its guest code and compare its behavioural equivalent in upstream generated/lifted path if available.
2. At 0x00442D4B record EAX and all relevant state after the indirect call; capture its arguments from the pre-call state at 0x00442D49.
3. At 0x00442D56 record EAX after the vtable +0x64 callback; capture target and arguments at 0x00442D53.
4. Check `[0x0056AA28]` and the return from 0x00443140 at 0x00442D81.
5. Determine whether a missing provider/API semantic, callback side effect, guest state, or instruction semantic explains the loop. Do not assume DirectPlay is the blocker merely because a helper returns zero when a global is zero.
6. Keep trace bounded (first 8 or 12, then every ~50k); don't flood logs.
7. Investigate why `RECOIL_CF_TRACE` produced no lines in the earlier probe; inspect trace call sites and env activation rather than assuming it works.
8. Only after identifying the exact target, compare that same boundary with upstream. Avoid speculative porting.

### Work plan for the full 1:1 audit

- Build a source-backed ledger for each *reachable* API and guest callback, not just broad subsystem labels.
- For every boundary record: guest call site, exact API/function/slot, calling convention, arguments, return value/HRESULT, output memory, side effects, ownership/lifetime, error path, our implementation, upstream implementation, runtime evidence and status.
- Start with screen manager callback + message loop, then thread/synchronization, COM activation, DirectDraw/Direct3D, input/audio, file/registry and finally non-boot extras.
- Build an instruction-coverage ledger from actually reached EIPs and unsupported-instruction diagnostics. Do not compare only total ISA lists or assume upstream's lifted coverage directly maps to a runtime provider gap.
- No wholesale native32 adoption, no architecture switch, no code copy without a demonstrated contract and a deliberate Rust-side design.
- No forced screen transitions, fake callbacks or fabricated COM objects just to advance boot.
- No CI until 2027-01-01. Use `[skip ci]` for commits. Preserve branch safety, never touch `main`, no reset/rebase/force push/destructive cleanup.
- Continue to append to this root `NEXT_CHAT_PROMPT.md`; never replace the existing handoff.

### Evidence / claims discipline

This audit was performed by reading source files on GitHub. It did not run either implementation, compile, test, inspect a fresh runtime trace or prove API equivalence. Keep “source shows”, “probe demonstrated”, “inferred” and “unproven” distinct. Existing prior probe evidence (10M guest instructions, splash, manager loop) remains as previously documented; this audit adds no new runtime result.


---

## Rust x86 engine rewrite plan — 2026-12-22

A separate design/implementation plan was added at `runtime/docs/X86_ENGINE_REWRITE_PLAN.md`.

### Direction agreed
- Continue on the existing `runtime/v0-bootstrap` branch.
- Keep the current Rust guest runtime and instruction-by-instruction CPU execution approach.
- Study sp00nznet/recoil-recomp and pcrecomp for instruction inventory, decode/operand techniques, semantic edge cases and validation methodology.
- Reimplement useful x86 semantics in our Rust CPU; do not adopt native32, generated native C, pcrecomp's lifted-function execution model, or upstream provider architecture.
- Do not copy code until licence, file-level notices and provenance have been checked. Independent Rust implementation is the default.
- The new plan lives in `runtime/docs/X86_ENGINE_REWRITE_PLAN.md`; root handoff remains this file and must continue to be appended, never replaced.

### Plan contents
- Stage 0: pin/reference upstream provenance and licence; baseline current CPU and bounded Recoil probe.
- Stage 1: build a per-instruction / operand-form coverage matrix.
- Stage 2: audit and test register, flags, operand, memory and EIP semantics.
- Stage 3: close baseline integer x86 gaps.
- Stage 4: add x87, then MMX/SSE/SSE2 only where justified by Recoil reachability.
- Stage 5: differential semantic tests and repeated bounded Recoil regression.
- Stage 6: retire old handler paths only after validated replacement.
- Prioritise Recoil-reachable instructions and semantic correctness over an unsupported claim of universal “full x86”.

### Immediate next action
Inspect the exact current `runtime/src/cpu.rs` and pin the upstream reference commit/licence. Produce the initial instruction-family coverage matrix before changing CPU implementation. Keep this work separate from the manager-loop investigation; broader ISA coverage is not presumed to fix that loop.

### Constraints
Same branch `runtime/v0-bootstrap`; never touch `main`. Preserve local work and history. No reset/rebase/force-push/destructive cleanup. No CI until 2027-01-01; use `[skip ci]`. Distinguish source inspection, tests actually run and runtime proof.


---

## Rust x86 rewrite — first implementation batch (2026-12-22)

Started implementation on `runtime/v0-bootstrap`, preserving the existing Rust interpreter architecture.

- Updated `runtime/src/cpu.rs` with 16-bit operand-size handling for register PUSH/POP, `PUSH imm16`, sign-extended `PUSH imm8` to 16 bits, and `MOV r16, imm16`.
- Added two regression tests covering stack width/ESP movement, sign extension, upper register preservation and EIP.
- Added `push16` / `pop16` helpers; existing 32-bit paths remain unchanged.
- No pcrecomp/native32 execution path was introduced; no upstream source was copied. Upstream MIT licence was inspected at `sp00nznet/recoil-recomp` main; exact upstream commit still needs pinning before future code reuse.
- Detailed log and next steps: `runtime/docs/X86_ENGINE_REWRITE_PLAN.md`.
- **Not yet validated:** no local `cargo fmt`, tests or build were run in this session. Do not call this batch passing until run locally.
- Next: audit remaining operand-size-sensitive opcode families and build coverage matrix, then validate this batch locally. Keep manager-loop diagnosis separate.

Same branch `runtime/v0-bootstrap`; never touch `main`. No CI until 2027-01-01; use `[skip ci]`. Preserve existing history and local changes.


---

## Pinned x86 reference inventory — 2026-12-22

- Pinned `sp00nznet/pcrecomp` at commit `5c61db4c98cded9c79acb5ff98dea9b907527f4b`.
- Inspected `tools/lift/lift32.py` (blob `3ace1080ea9fb9a77ea353264b6f0e3b786dde8b`) and confirmed its MIT licence.
- Added `runtime/docs/X86_REFERENCE_INSTRUCTION_INVENTORY.md`: 145 distinct mnemonic names extracted from explicit mnemonic-equality dispatch conditions, grouped into integer/data, stack/control/string, x87 and system/I/O families.
- Important: 145 is a source-inventory count, **not** verified 1:1 semantic coverage. Every handler and operand form still needs comparison with Rust and tests. Generic/helper handling may add coverage beyond explicit mnemonic equality checks.
- The pcrecomp lifter's generated-C architecture remains excluded. Port observable semantics into our existing Rust interpreter only.
- Plan updated at `runtime/docs/X86_ENGINE_REWRITE_PLAN.md`.
- Previous Rust semantic batch remains unvalidated locally; no cargo tests/build/fmt were run in this session.

Next: inspect the pinned reference handler bodies family by family, map all operand forms to Rust, and implement/test actual gaps. Continue on `runtime/v0-bootstrap`; no CI until 2027-01-01; never touch `main`.

### Additional x86 implementation — 16-bit PUSHF/POPF

- Added `66 9C` / `66 9D` operand-size override semantics to `runtime/src/cpu.rs`.
- 16-bit stack width and ESP adjustment; POPF preserves upper EFLAGS and forces reserved bit 1.
- Added a focused regression test. Not yet run locally.

### Reference-to-Rust comparison progress

- Added a first handler-to-Rust comparison slice to `runtime/docs/X86_REFERENCE_INSTRUCTION_INVENTORY.md` for `push`, `pop`, `pushf`, `popf`, and selected `mov` forms, with pinned reference line locations.
- Current implementation is explicitly marked partial / selected forms only; no whole-mnemonic completeness claim.
- Latest CPU source includes operand-size-aware 16-bit PUSH/POP, PUSH immediate, MOV immediate, PUSHF/POPF and three focused tests. All remain unvalidated locally.
- New commits: `c57e5fa` (16-bit PUSHF/POPF), `47f27d6` (plan log), `da81b26` (handoff log), `c3338fa` (first handler comparison slice).


### Further x86 comparison/implementation — 2026-12-22

- Compared operand-size behaviour in shift and immediate IMUL dispatch against the pinned pcrecomp reference inventory.
- Fixed `66 C1/D1/D3` shift forms to use 16-bit width; added a SHL/SHR test.
- Implemented `66 69` / `66 6B` immediate IMUL 16-bit signed semantics, destination upper-half preservation and CF/OF overflow; added a test.
- Updated `runtime/docs/X86_REFERENCE_INSTRUCTION_INVENTORY.md` with the second comparison slice and `runtime/docs/X86_ENGINE_REWRITE_PLAN.md` with implementation details.
- New CPU commit: `9500c0a` (shift width); `7eec37f` (16-bit immediate IMUL). Documentation commits recorded in Git history.
- No local cargo fmt/tests/build/CI run. These changes remain unvalidated.
- Continue per-family comparison against pinned `sp00nznet/pcrecomp` commit `5c61db4c98cded9c79acb5ff98dea9b907527f4b`; don't mark entire mnemonics complete based on selected forms.

### Further x86 comparison/implementation — two-operand IMUL

- Added 16-bit `66 0F AF /r` signed semantics in `runtime/src/cpu.rs`: signed 16-bit operands, low-word destination, preserved upper destination bits and CF/OF overflow.
- Added a focused regression test for fitting and overflowing results; corrected its expected low-word result after checking the arithmetic.
- Updated the rewrite plan and reference inventory with this comparison slice.
- CPU commits: `7459c5a` implementation; `2fe033f` test expectation correction.
- Still no local cargo fmt/tests/build/CI. Keep validation status pending.


---

## x86 rewrite continuation — F6/F7 word arithmetic (2026-12-22)

Latest implementation on `runtime/v0-bootstrap`:

- `runtime/src/cpu.rs`: added 16-bit operand-size handling for `66 F7`:
  - TEST r/m16, imm16
  - NOT r/m16
  - NEG r/m16
  - MUL r/m16 -> DX:AX
  - IMUL r/m16 -> DX:AX
  - DIV r/m16 -> AX quotient, DX remainder
  - IDIV r/m16 -> AX quotient, DX remainder
- Preserves upper 16 bits of EAX/EDX on word-result writes.
- Adds divide-by-zero, quotient-overflow and signed `i32::MIN / -1` guards.
- Added `operand_override_selects_16_bit_f7_test_not_neg_mul_and_div`, currently covering TEST/NOT/NEG/unsigned MUL/unsigned DIV. Dedicated signed MUL/IDIV and divide-fault tests are still needed.
- Fixed the test multiplier input after manually verifying the expected product.
- Updated `runtime/docs/X86_ENGINE_REWRITE_PLAN.md` and `runtime/docs/X86_REFERENCE_INSTRUCTION_INVENTORY.md` with this fourth comparison slice.

Commits:
- `71d0083` — F7 16-bit arithmetic implementation
- `1956f69` — IDIV overflow guard and regression-input correction
- Documentation commits immediately follow in history.

Validation is still **pending**: no local `cargo fmt`, `cargo test` or `cargo build` was run. Do not treat source edits as passing tests. No CI was triggered.

Next work: add signed MUL/IMUL and IDIV plus divide-fault tests; compare remaining F6/F7 byte/dword semantics, then continue reference-family audit. Preserve current Rust interpreter architecture.

### F6/F7 signed-path test additions

- Added `operand_override_selects_signed_word_imul_and_idiv` to cover signed word IMUL, signed DX:AX IDIV, quotient/remainder, flags and EIP.
- Added `operand_override_word_divide_by_zero_is_reported_without_host_panic` to cover guest divide-error handling and unchanged faulting EIP.
- Updated rewrite plan and reference inventory.
- CPU test commit: `a327d52`. The preceding F7 implementation and overflow/test correction commits are `71d0083` and `1956f69`.
- Tests remain unexecuted; no local cargo validation and no CI. Continue with quotient-overflow and unsigned word-division cases, then full comparison.

- Added `operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow`, covering unsigned quotient 65536 and signed quotient +32768, with faulting EIP unchanged. CPU test commit `15a3923`.
- Updated rewrite plan and reference inventory. F7 word divide source tests now cover normal signed division, divide-by-zero, and unsigned/signed quotient overflow. None have been executed yet.

### Further integer x86 implementation — 2026-12-22

- Added `inc_dec16` and operand-size-aware short-register INC/DEC (`66 40–4F`), preserving upper register bits and CF. Test: `operand_override_selects_16_bit_inc_dec_and_preserves_carry`.
- Fixed `66 8D /r` LEA to write only the low 16-bit destination. Test: `operand_override_selects_16_bit_lea_destination`.
- Fixed the main register/memory ALU opcode family to honour `66`: ADD/OR/ADC/SBB/AND/SUB/XOR/CMP in both directions. Test: `operand_override_selects_16_bit_register_memory_alu_forms`.
- Updated rewrite plan and reference inventory with the fifth comparison slice.
- CPU commits: `a0f1591` (INC/DEC and LEA), `86252d1` (register/memory ALU).
- Still no local cargo fmt/test/build or CI. These changes are not yet validated.

### Additional x86 integer forms — moffs (2026-12-22)

- Implemented `66 A1 moffs32` and `66 A3 moffs32` as 16-bit accumulator load/store; preserves upper EAX on load and keeps the absolute address 32-bit.
- Added `operand_override_selects_16_bit_moffs_load_and_store`.
- Corrected test's absolute address from an unmapped guessed region to actual guest heap base `0x60000000`; data uses `0x60000100`.
- CPU commits: `7d99352` (implementation/test), `86b2f6d` (test address correction).
- Also added `66 40–4F` INC/DEC, `66 8D` LEA, and 16-bit register/memory ALU forms. CPU commits `a0f1591`, `86252d1`.
- Plan and reference inventory updated. No local cargo fmt/test/build or CI was run; all tests remain pending.

### Segment-prefix and x87 comparison batch — 2026-12-22

- Segment-prefix scanner now accepts ES/CS/SS/DS/FS/GS override bytes. Only FS has a non-zero base (TEB); all other segments remain flat zero-base. This does **not** implement segment selectors, descriptors, limits or protected-mode fault semantics.
- MOVS/LODS/CMPS now apply FS base to ESI source addresses; ES destinations remain flat. Test: `fs_override_applies_to_movs_source_but_not_es_destination`.
- Fixed x87 DA/DE integer memory arithmetic to avoid reading memory for register forms; DA uses signed dword, DE signed word.
- x87 FIST/FISTP word/dword and qword stores now use control-word rounding. Tests: `x87_fimul_dword_integer_uses_signed_memory_operand`, `x87_fistp_obeys_control_word_rounding_mode`.
- CPU commits: `3a4f0ba` (x87 DA/DE and string FS semantics), `16deec6` (regression tests), `6323608` (x87 FIST rounding).
- Updated rewrite plan and reference inventory. No local cargo fmt/test/build or CI run.
- Next work: selector state and MOV Sreg semantics only after deciding how to represent segment bases/limits; complete x87 form matrix and exception model; 16-bit near control-flow requires explicit CS base/IP semantics; then build differential harness against pinned upstream/recomp reference. Do not claim these areas complete.

### 16-bit near control-flow implementation — 2026-12-22

- Added explicit `cs_base` to CPU and `near_target` helper: 16-bit near offsets wrap in IP space and are re-linearized through CS base; 32-bit near control flow remains unchanged.
- Implemented `66 E8` CALL rel16, `66 E9` JMP rel16, `66 0F 80–8F` Jcc rel16, `66 C3/C2` RET/RET imm16, `66 C9` LEAVE, and `66 FF /0,/1,/2,/4,/6` indirect word INC/DEC/CALL/JMP/PUSH.
- Tests added: `operand_override_near_call_and_ret_use_cs_relative_ip_words`, `operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base`.
- CPU commits: `e60481f` (CS-relative CALL/JMP), `fea263c` (RET/LEAVE/Jcc), `3bb33d2` (tests), `cae3a0e` (FF indirect operand-size semantics).
- Segment descriptors, selectors, far transfers and privilege/fault checks remain open. x87 is still not a complete 1:1 implementation; differential harness not yet built.
- No local cargo fmt/test/build and no CI. All new source tests remain unexecuted.

### Descriptor, x87 and differential-vector groundwork — 2026-12-22

- Added `SegmentDescriptor` decoder for 8-byte 80386 code/data descriptors (base, granularity-expanded limit, access, flags and DPL/type accessors).
- Added `DescriptorTableRegister` six-byte GDTR/IDTR pseudo-descriptor codec.
- Added descriptor decode and table-register round-trip tests. These primitives are **not wired** to MOV Sreg/LGDT/LIDT/SGDT/SIDT, segment caches, privilege checks, faults or far transfers.
- Added x87 physical register tags (valid/zero/special/empty), tag-word serialization, and basic stack overflow/underflow status flags IE/SF/C1 plus ES/B for unmasked invalid. Tests cover tag layout and stack faults.
- x87 remains f64-backed. 80-bit extended precision, full precision/rounding-control, complete exception/trap semantics, environment save/restore and full opcode coverage remain open.
- Added `runtime/tests/x86_reference_vectors.tsv` and `x86_reference_vectors_match_guest_state`; currently four deterministic arithmetic vectors compare EAX, EIP and selected EFLAGS.
- **Differential limitation:** vectors are manually pinned expected semantics, not generated by executing the pinned sp00nznet/native32 reference. No memory/stack/FPU snapshot comparison or external reference runner yet.
- CPU commits: `f163948` (x87 tags), `005789b` (tag order test correction), `c9a10c0` (descriptor primitives), `1b577a2` (descriptor limit expectation correction), `297f2b3` (x87 stack fault status).
- Vector commits: `af1344c` (TSV), `e653d39` (INC flags correction), `2e10a2d` (data-driven vector runner).
- No cargo fmt/test/build or CI executed. Continue with segment-cache and privileged descriptor instruction implementation; then connect checks to all memory/control-transfer paths. After that add external reference-side vector generation and complete register/flags/memory/stack/FPU comparisons. Do not mark requested four areas complete.

### x87 control/status extension and remaining-work progress — 2026-12-22

- Added D9 E5 FXAM (basic class/sign condition-code reporting), DB E2 FNCLEX, DB E3 FNINIT and DF E0 FNSTSW AX.
- Corrected FXCH to swap physical tag entries along with register values.
- Added tests `x87_fninit_resets_control_status_top_and_tags` and `x87_fnstsw_ax_and_fnclex_update_expected_state`.
- Commit: `a72a4cb`.
- Added explicit remaining-work tracker (plan item counts, not total ISA encoding coverage):
  - Protected-mode segmentation: 2/8 = 25%.
  - x87 fidelity: 4/10 = 40%.
  - Integer/system coverage audit: 0/6 = 0%.
  - Differential testing: 1/5 = 20%.
  - Aggregate: 7/29 = 24%.
- These are project-plan task completion estimates, not instruction-set coverage metrics. Current runtime remains partial. No 80-bit extended precision, complete protected-mode segmentation, full integer/system inventory audit, or external reference executable differential adapter.
- No local cargo fmt/test/build and no CI executed. Tests added in this session are unverified.
- Continue by implementing selector/cache state and routing all effective addresses/control transfers through segment checks; then x87 extended-format representation and opcode matrix; then exhaustive inventory pass; then reference adapter and full-state comparison.

### Descriptor-table operations, selector checks and updated progress — 2026-12-22

- Added CPU GDTR/IDTR state and CR0 model (PE|ET|PG = `0x80000011`).
- Implemented `0F 01 /0` SGDT and `/1` SIDT memory forms; implemented `/4` SMSW from CR0 low word.
- LGDT/LIDT/LMSW/INVLPG return explicit privileged-operation/#GP diagnostics; no privileged state mutation is fabricated.
- Added reusable selector validation for null, present, system/code/data type, SS writable-data, RPL/DPL/CPL, readable code and conforming-code checks.
- Tests: `sgdt_and_sidt_store_six_byte_table_registers`, `lgdt_and_lidt_fail_closed_as_privileged_operations`, `smsw_reports_low_cr0_word`, `segment_load_validation_checks_null_present_type_and_privilege`.
- Commits: `ed1be19` (GDTR/IDTR + SGDT/SIDT + privileged diagnostics), `16afedf` (CR0/SMSW), `50d8324` (selector validation).
- **Not complete:** no segment selector/cache registers or MOV Sreg integration; selector validation not wired to memory/control transfers; no descriptor limit checks/far transfers/precise CPU exception delivery. x87 still uses f64, no complete D8–DF audit. No executable upstream reference adapter or full-state differential compare.
- Updated task-based progress (not opcode coverage): segmentation 4/10=40%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; total 10/31=32%.
- No cargo fmt/test/build or CI executed. Added tests remain unverified.
- Next: wire segment cache/selector state into MOV Sreg and every memory path; implement segment limit and access validation with guest exception model; continue x87 format and form matrix; inventory all integer/system encodings; add reference-side execution adapter and full snapshot comparisons.

### Segment cache groundwork and current progress — 2026-12-22

- Added `SegmentCache` records for CS/DS/ES/SS/FS/GS, each with visible selector, descriptor cache and valid bit. Bootstrap constructors represent flat PE32 code/data and Windows-style FS/GS selectors.
- Added segment cache access validation for present/valid, execute/write permissions, descriptor limit and base+offset linearization.
- Test: `segment_cache_checks_limit_permissions_and_linear_base`.
- Commit: `1d5251d`.
- **Critical limitation:** these cache checks are not wired into all memory accesses, stack operations, string instructions or instruction fetch. MOV Sreg and GDT selector lookup/cache reload are not implemented. Far transfers and precise #GP/#SS/#NP/#PF delivery remain open.
- Revised checklist (not instruction coverage): segmentation 5/12=42%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; aggregate 11/33=33%.
- No cargo fmt/test/build or CI. New test is unexecuted.
- Next required implementation: route every CPU memory/fetch access through selected segment cache with correct default-segment selection and explicit override; implement MOV Sreg and descriptor lookup; add fault state; then far transfers. x87 still requires extended precision and full form audit. Differential runner still needs a real pinned reference executable adapter and full state snapshot comparison.

### Segment-cache integration and MOV Sreg — 2026-12-22

- Common ModRM read/write helpers (8/16/32-bit) now route through DS or FS segment-cache checks; FS cache carries TEB base.
- Added 8C MOV r/m16,Sreg and 8E MOV Sreg,r/m16 for ES/SS/DS/FS/GS. MOV CS is rejected.
- Added GDTR-backed GDT descriptor lookup, selector bounds checks, descriptor decode and privilege/presence/type validation. LDT selector use fails closed (LDTR not modelled).
- Tests: `mov_ds_from_gdt_selector_loads_descriptor_cache`, `mov_ds_rejects_selector_outside_gdt_limit`, `modrm_memory_reads_and_writes_use_segment_cache_limits`.
- Commits: `cb385eb` (DS/FS checked ModRM paths), `cb601af` (x87 segment width decoupling), `716b6c0` (MOV Sreg + GDT lookup).
- **Still incomplete:** default SS selection for EBP/ESP operands; ES/CS/SS/GS overrides; stack, direct moffs, strings and fetch integration; precise guest segment exceptions; MOV SS interrupt shadow; far transfers, call gates, LDT and privilege transitions.
- Updated task checklist: segmentation 7/14=50%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; total 13/35=37%. This is checklist completion, not x86 compatibility.
- No cargo fmt/test/build or CI. Added tests are unexecuted.
- Next: complete all segment override/default segment rules and route every memory class through segment checks; then add guest exception delivery and far transfers. Continue x87 extended precision/form audit, integer/system inventory and external reference differential harness.

### Moffs, string and stack segment routing — 2026-12-22

- A0–A3 moffs loads/stores now use DS/FS cache checks with the full 1/2/4-byte width.
- String operations route source through DS/FS and destination through ES for MOVS/LODS/STOS/CMPS/SCAS. ESI/EDI advance as offsets, not linearized addresses.
- 16/32-bit push helpers and 16-bit POP now check SS cache.
- Unsupported ES/CS/SS/GS segment override prefixes are explicitly rejected (rather than silently treated as DS); FS remains the supported non-default override.
- Tests: `push_and_pop16_obey_ss_segment_limit`, `unsupported_segment_override_is_not_silently_ignored`.
- Commits: `3ec22cc` (moffs validation and override fail-closed), `99d4759` (string DS/FS/ES routing), `08605ff` (SS push/pop checks).
- Remaining: direct 32-bit stack reads in POP/POPA/LEAVE/RET; CS-based instruction fetch; complete ES/CS/SS/GS overrides; address-size override/16-bit addressing; non-flat SS stack offsets; expand-down segments/accessed-bit semantics; precise guest exceptions; far transfers/call gates/TSS/LDT/privilege transitions.
- Updated checklist: segmentation 11/18=61%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; total 17/39=44%. Delta +4 completed checklist items, overall 40% -> 44% using this revision's denominator. This is a project-plan checklist, not x86 opcode coverage.
- No cargo fmt/test/build or CI. New tests are unexecuted.
- Next: finish all remaining direct stack/fetch paths and segment override/address-size handling; implement architectural fault delivery/far control transfer. Continue x87 extended precision and full instruction inventory; create external pinned-reference execution adapter and compare full snapshots.

### CS fetch and SS stack-path integration — 2026-12-22

- Instruction fetch helpers (8/16/32-bit) now route through CS cache checks for valid/present code, execute permission and segment limit.
- Added `pop32` through SS cache. 32-bit POP register forms and POPA/POPAD 16/32-bit register reads now use SS-checked pop helpers.
- LEAVE saved EBP load now checks SS.
- Near RET/RET imm return-address reads now use SS-checked pop; return target is validated by CS-checked fetch.
- Added test `popad_and_ret_imm_use_segment_checked_stack_reads`.
- Commits: `ef68a90` (CS fetch and RET path), `70faaed` (POPA and RET imm), `a9dfc26` (32-bit POP registers).
- Current implementation still has important caveats: 16-bit RET target should be routed through CS cache and correct IP wrap; other stack/callback direct reads need audit. ES/CS/SS/GS overrides fail closed; 67/address-size and full 16-bit addressing remain unimplemented. Far transfers/call gates/TSS/LDT/privilege transitions and precise guest exception delivery remain open.
- Progress tracker updated: segmentation 14/20=70%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; total 20/41=49%. Delta +3 planned segmentation tasks (CS fetch, stack paths, return-target validation). Checklist only, not ISA coverage.
- No local cargo fmt/test/build and no CI. New tests are unverified.
- Next: audit remaining direct stack and callback accesses; implement explicit segment override/default segment selection; add 67 and 16-bit addressing; far transfers and guest exception model. Continue x87 extended precision, integer/system inventory and external differential adapter.

### Segment override/default SS and final identified stack reads — 2026-12-22

- Routed remaining direct stack return-address reads in internal EH-prolog/provider tail-call paths and POPF/POPFD through SS-checked `pop32`.
- 16-bit near RET/RET imm now validate targets through CS cache base/limit/execute checks.
- Added active segment override state for ES/CS/SS/DS/FS/GS prefixes (26/2E/36/3E/64/65).
- ModRM memory accesses select the override or default DS/SS; EBP/ESP bases and SIB EBP/ESP bases default to SS. Moffs honours the active override.
- String source operands honour active override; string destinations remain ES.
- Tests: `ret16_target_uses_cs_cache_limit_and_base`, `segment_override_selects_es_cache_for_modrm_access`, `ebp_based_modrm_defaults_to_ss_segment`.
- Commits: `86056b1` (remaining SS provider/POPF paths and 16-bit RET CS), `de0d55b` (segment overrides/default SS), `8173db4` (string source override).
- Remaining: 67 address-size override and 16-bit ModRM addressing; audit all opcode-specific memory paths; non-flat SS/expand-down semantics; far CALL/JMP/RET, call gates, TSS, LDT and privilege transitions; precise guest exception delivery and descriptor accessed-bit writes. x87 remains f64-backed with incomplete D8–DF form/exception coverage. Integer/system reference audit and executable pinned-reference differential harness are still not complete.
- Updated checklist: segmentation 16/22=73%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; overall 22/43=51%. Delta +2 segmentation items this pass, plus stack/RET closure work. Task checklist only, not x86 ISA compatibility.
- No cargo fmt/test/build or CI was run; new tests remain unverified.
- Next: implement 67 + 16-bit effective-address forms; add precise guest exception state and far transfers; audit opcode-specific memory paths. Then complete x87 extended precision/form matrix, system instruction inventory and a real pinned-reference adapter with complete state comparison.

### 16-bit addressing and far control transfers — 2026-12-22

- Added 67 address-size override and all 16-bit ModRM effective-address forms (BX+SI, BX+DI, BP+SI, BP+DI, SI, DI, direct disp16/BP, BX), signed disp8/disp16 and 16-bit wrapping.
- 16-bit BP-based forms default to SS; direct disp16 and non-BP forms default to DS.
- Propagated address-size override through all ModRM decode sites, including x87 and 0F extended opcodes.
- Added GDT-backed code selector resolver and same-privilege direct far CALL/JMP/RET/RET imm16 (9A/EA/CB/CA), supporting 16-/32-bit operand-size forms. Descriptor/type/presence/privilege and target limit/execute checks precede CS installation.
- Tests: `address_size_override_decodes_16_bit_bx_si_and_bp_forms`, `address_size_override_direct_disp16_uses_ds_not_ss`, `far_code_selector_resolution_checks_gdt_and_code_type`, `far_jmp_and_call_load_validated_code_segment`, `far_return_rejects_non_code_selector`.
- Commits: `dc5babac` (16-bit address decode), `f855a2a9` (direct disp16 cursor fix), `0e3eb33d` (far CS selector resolver), `5772b07a` (far transfer handlers), `edf7fbca` and `97d570a9` (address-override propagation and regression tests).
- Important remaining gaps: far transfers only same-privilege direct code-segment transfers; no call/task gates, TSS stack switch, privilege transitions or LDT. Guest faults remain host-side errors, not architectural IDT-dispatched exceptions. Accessed-bit writes/expand-down limits and special opcode memory path audit remain. x87 is still f64-backed; 80-bit precision, full D8–DF form/exception audit remain. Integer/system reference audit and executable pinned-reference differential harness remain.
- Updated task checklist: segmentation/control transfer 18/24=75%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; overall 24/45=53%. Delta +2 completed work items; denominator expanded by two newly tracked far-transfer tasks. Checklist only, not instruction coverage.
- No cargo fmt/test/build or CI run; added tests are unverified. The last source fetch confirms all decode_modrm call sites now pass address_override.
- Next: implement architectural guest exception delivery and remaining descriptor/task semantics; audit special memory operands; x87 80-bit representation and D8–DF matrix; pinned integer/system vectors; real reference runner and full-state differential harness.

### Expand-down segment bounds and descriptor accessed-bit side effects — 2026-12-22

- Implemented expand-down data/stack segment range checking in `SegmentCache::check`: valid offsets are strictly above effective limit and at/below 0xFFFF or 0xFFFFFFFF according to descriptor D/B.
- GDT segment loads now set the descriptor accessed bit (access-byte bit 0) in guest memory; far CS selector resolution does the same.
- Tests added: `expand_down_data_segment_rejects_lower_bound_and_accepts_upper_range`, `segment_load_sets_descriptor_accessed_bit_in_gdt`.
- Fixed resolver test call sites for mutable mapped memory and changed accessed-byte assertion to use existing GuestMemory::read_slice.
- Commits: `dad570df` (expand-down and accessed bit), `82ce69bd` (16-bit expand-down test descriptor), `13134840` (mutable resolver tests), `94c7e0e1` (access-byte test read).
- Caveat: no Cargo compile/test run in this environment. Review the exact fault ordering (accessed bit is set during descriptor load before far target offset check) and run tests locally before relying on it.
- Remaining: LDT/LDTR, call/task gates, TSS and privilege stack switches, complete conforming code semantics, precise IDT-dispatched guest exceptions, complete SS wrap/special memory audit; x87 80-bit and exception behaviour; integer/system reference audit; executable reference differential harness.
- Updated checklist: segmentation/control transfer 19/25=76%, x87 4/10=40%, integer/system 1/6=17%, differential 1/5=20%; overall 25/46=54%. Delta +1 completed item. Checklist only, not x86 compatibility.

### x87 environment subset — 2026-12-22

- Implemented D9 /4 FLDENV and D9 /6 FNSTENV for currently modelled control/status/tag fields.
- Added physical tag-word decode and stack-depth reconstruction.
- Added 14-byte (16-bit operand size) and 28-byte (32-bit operand size) environment layouts.
- FNSTENV masks all six x87 exceptions after storing.
- Routed environment accesses through mapped guest-memory read/write helpers.
- Tests: `x87_environment_store_and_load_preserve_control_status_and_tags`, `x87_environment_16_bit_layout_is_fourteen_bytes`.
- Commits: `90f68d07` (environment forms and tests), `cc562fe8` (mapped guest memory access).
- Important limitation: x87 instruction/data pointers, selectors and opcode fields are not tracked and are zeroed/ignored. This is not a complete architectural environment image. x87 remains f64-backed; 80-bit extended precision, precise pending exceptions and complete D8–DF forms remain.
- Progress now tracks smaller tasks: segmentation 19/25; x87 6/12; integer/system 1/6; differential 1/5; overall 27/48=56%. Delta +2 small tasks. Expanded denominator means total remaining remains 21; x87 remaining is 6 in the newly decomposed plan. Checklist only, not ISA compatibility.
- No Cargo tests/build run; no CI triggered. The new tests are unverified.
- Next: add x87 instruction/data pointer tracking and complete environment fields; then 80-bit representation and conversion; audit remaining D8–DF forms and exception semantics. In parallel, add remaining system descriptor operations and executable pinned-reference runner.

### Progress-count correction — 2026-12-22

Use a stable 46-task denominator for the latest tracker (do not expand denominator mid-pass). This x87 environment slice is **+2 completed sub-items**, so overall remaining decreases **21 → 19**:
- Segmentation/control transfers: 19/25, **6 left**.
- x87 fidelity: 6/10, **4 left**.
- Integer/system: 1/6, **5 left**.
- Differential testing: 1/5, **4 left**.
- Overall: 27/46, **19 left**, **59%**.
The +2 are D9 FLDENV/FNSTENV control/status/tag subset and 16-/32-bit environment layout with regression coverage. Instruction/data pointer environment fields, full 80-bit precision and precise exceptions remain open.

### x87 extended memory forms and environment pointers — 2026-12-22

- Added DB /5 FLD m80real and DB /7 FSTP m80real.
- Added extended80 memory encoding/decoding for finite values, signed zero, infinity and NaN. Important: the internal register file remains f64; this is not true 80-bit precision.
- Added x87 instruction pointer, CS selector, opcode, data pointer and data selector tracking. x87 execution records instruction and memory-operand metadata for environment saves.
- FLDENV/FNSTENV now include tracked pointer/selector fields in 16-/32-bit layouts; corrected 16-bit layout to preserve the full selector (opcode is not preserved in 16-bit layout).
- Tests: `x87_extended80_round_trips_representable_values`, `x87_fld_fstp_extended80_memory_forms`, `x87_environment_round_trips_instruction_and_data_pointers`, `x87_environment_16_bit_layout_preserves_full_code_selector`.
- Commits: `738bc85d` (extended80 memory forms), `5f35faf6` (environment pointer tracking), `5e4d7ea9` (16-bit selector layout correction).
- Updated task counts: segmentation 19/25 (6 left), x87 9/10 (1 left), integer/system 1/6 (5 left), differential 1/5 (4 left), overall 30/46 (16 left, 65%). Delta +3 x87 sub-items; x87 remaining 4 → 1 and overall 19 → 16.
- Validation not run: no Cargo fmt/test/build available in this session; no CI triggered. New tests remain unverified.
- Remaining x87 gap is still substantial despite the checklist: f64 internal storage, incomplete exception timing and full D8–DF form audit. Do not claim full x87 conformance.

### x87 16-bit environment selector regression follow-up — 2026-12-22

- Added `x87_environment_16_bit_layout_preserves_full_code_selector` after the implementation audit found the test name listed in the plan but absent from the source.
- Verified the test is now present alongside the three other x87 extended/environment tests.
- Commit: `831f743d`.
- No Cargo validation run; all four tests remain unexecuted in this session.

### Packed BCD x87 forms and metadata-order correction — 2026-12-22

- Added DF /4 FBLD packed-BCD load and DF /6 FBSTP packed-BCD store for 10-byte operands (18 digits plus sign).
- Added packed-BCD conversion helpers and signed round-trip test `x87_packed_bcd_load_store_round_trips_signed_value`.
- Corrected x87 instruction metadata initialization order: establish `is_mem` before recording data pointer/selector.
- Commits: `6d902637` (packed BCD); `6f3b6951` (metadata initialization ordering).
- Caveats: invalid BCD nibbles currently ignored; exact invalid-operation/indefinite and masked/unmasked exception semantics are incomplete. Internal x87 registers remain f64, not true 80-bit. Full D8–DF form audit still needed.
- Updated checklist: segmentation 19/25 (6 left); x87 tracked sub-items 10/10 (0 left in this narrow checklist); integer/system 1/6 (5 left); differential 1/5 (4 left); overall 31/46 (15 left, 67%). Delta +1; overall remaining 16 → 15. Do not interpret x87 checklist completion as full architectural x87 compatibility.
- No Cargo fmt/test/build executed; no CI triggered. New test remains unverified.
- Next: resolve packed-BCD invalid digit and overflow semantics; implement actual 80-bit internal precision or explicitly split that into tracked work; continue integer/system opcode comparison and build the executable reference differential runner.

### Packed-BCD validation follow-up — 2026-12-22

- Changed FBLD packed-BCD decode to return an error on any invalid digit nibble or reserved/sign-byte bits; malformed values are no longer silently coerced.
- Changed FBSTP packed-BCD encode to fail closed on NaN, infinity and values outside the 18-digit range instead of silently writing zero.
- Added tests: `x87_packed_bcd_rejects_invalid_digits_instead_of_silently_coercing`, `x87_packed_bcd_rejects_overflow_and_non_finite_store`.
- Commit: `c740ca02`.
- This does not implement architectural x87 invalid-operation/stack-fault delivery or indefinite-result semantics; it prevents incorrect silent data corruption while those are absent.
- Updated tracked counts: segmentation 19/25 (6 left), x87 tracked subset 11/11 (0 left), integer/system 1/6 (5 left), differential 1/5 (4 left), overall 32/47 (15 left, 68%). Delta +1 completed subtask. Denominator expanded by one and the new subtask completed, so total remaining stays 15. True 80-bit internal precision, precise x87 exceptions and complete D8–DF audit remain explicit technical gaps outside this narrow checklist.
- No Cargo fmt/test/build run; no CI triggered. Tests are committed but unverified.
- Next: continue system/descriptor instruction coverage and protected-mode privilege/exception implementation; build executable differential harness; expand tracked checklist to include true 80-bit precision and x87 exception delivery rather than implying those are complete.

### MOVZX / MOVSX integer extension family — 2026-12-22

- Implemented 0F B6/B7 MOVZX and 0F BE/BF MOVSX with register and memory sources.
- Operand-size override selects 16-bit destination and preserves upper 16 destination bits; default is 32-bit.
- Added tests `movzx_and_movsx_extend_byte_and_word_operands` and `movzx_and_movsx_read_memory_operands`.
- Commit: `edcaaa81`.
- Updated tracker: segmentation 19/25 (6 left), x87 tracked subset 11/11 (0 left), integer/system 2/6 (4 left), differential 1/5 (4 left), overall 33/47 (14 left, 70%). Delta +1; remaining 15 → 14.
- No Cargo fmt/test/build run and no CI triggered. New tests remain unverified.
- Next: continue reference-driven system/descriptor opcode work and create an executable differential harness. Keep x87's f64 internal precision and exception limitations explicit despite the narrow x87 checklist being at zero.

### LSS / LFS / LGS far-pointer segment loads — 2026-12-22

- Implemented 0F B2 LSS, 0F B4 LFS and 0F B5 LGS.
- Far pointer format: 16-/32-bit offset followed by 16-bit selector. Segment selector is validated by existing protected-mode `load_segment`; destination register receives the offset.
- Register ModRM forms are rejected because these instructions require memory operands.
- Added tests `lfs_and_lgs_load_offset_and_segment_selector` and `lss_loads_stack_pointer_and_stack_segment_from_far_pointer`.
- Commit: `bb282f1d`.
- LSS does not yet model the interrupt-shadow window after SS load. Guest faults still surface as runtime errors, not full architectural exception delivery.
- Updated tracker: segmentation 20/25 (5 left), x87 tracked subset 11/11 (0 left), integer/system 2/6 (4 left), differential 1/5 (4 left), overall 34/47 (13 left, 72%). Delta +1; remaining 14 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests are committed but unverified.
- Next: implement remaining protected-mode descriptor/table and task-state mechanisms; continue integer/system opcode audit; build executable differential harness. Do not treat the narrow x87 tracker as full x87 conformance.

### 16-bit SGDT / SIDT pseudo-descriptor layout — 2026-12-22

- Corrected 0F 01 /0 SGDT and /1 SIDT when operand-size override is active: write 16-bit limit + 24-bit base (5 bytes), not a 32-bit base. Default 32-bit layout remains 16-bit limit + 32-bit base (6 bytes).
- Added test `sgdt_sidt_store_24_bit_base_with_operand_override` asserting exact output bytes for both GDTR and IDTR.
- Commit: `d2d91db8`.
- Tracker: segmentation 21/26 (5 left), x87 tracked subset 11/11 (0 left), integer/system 2/6 (4 left), differential 1/5 (4 left), overall 35/48 (13 left, 73%). Delta +1 task; denominator expanded +1 and task completed, so total remaining stays 13.
- Validation not run: no Cargo fmt/test/build; no CI triggered. New test is committed but unverified.
- Remaining segmentation work includes LDT/LDTR, task gates/TSS, far-transfer privilege details, LSS interrupt shadow and architectural exception delivery. Do not overstate the 73% tracker as ISA compatibility.

### LDTR and LDT-backed selector resolution — 2026-12-22

- Added LDTR state (selector/base/limit/valid).
- Implemented 0F 00 /2 LLDT and /0 SLDT, register and memory forms. LLDT null selector clears LDTR; non-null selector must reference a present LDT system descriptor in the GDT; LLDT requires CPL 0.
- Added shared GDT/LDT descriptor lookup and changed data/code segment loading to resolve TI=1 selectors from active LDT.
- Added tests: `lldt_loads_gdt_ldt_descriptor_and_sldt_stores_selector`, `lldt_null_selector_invalidates_ldtr`, `data_segment_load_resolves_descriptor_from_ldt`.
- Commits: `84374d52` (LLDT/SLDT + LDTR state), `a2a18abb` (LDT descriptor lookup for segment/code loads).
- Remaining: STR/LTR, task register/TSS, task/call gates, privilege stack transitions, LSS interrupt shadow and real guest exception delivery.
- Updated checklist: segmentation 23/28 (5 left), x87 tracked subset 11/11 (0 left), integer/system 2/6 (4 left), differential 1/5 (4 left), overall 37/50 (13 left, 74%). Delta +2 completed subtasks; denominator +2 and remaining stays 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified.
- Continue with TSS/task-register semantics and gate transfers, then build the executable differential harness. Preserve Rust interpreter architecture and do not treat this tracker as ISA coverage percentage.

### LTR / STR task-register state — 2026-12-22

- Added TR cache (selector/base/limit/valid).
- Implemented LTR (0F 00 /3), CPL0-only, GDT-only, non-null selector, available 16-/32-bit TSS type and present validation; marks descriptor busy and caches its fields.
- Implemented STR (0F 00 /1) to register and memory destinations.
- Tests: `ltr_loads_available_32_bit_tss_and_marks_descriptor_busy`, `str_stores_task_register_selector`, `ltr_rejects_non_available_tss_descriptor`.
- Commit: `94cbc5a9`.
- This is task-register load/store only, not task switching. Task/call gates, TSS state save/restore, privilege stack switching, I/O bitmap checks, nested-task semantics and guest exception delivery remain open.
- Updated tracker: segmentation 24/29 (5 left), x87 tracked subset 11/11 (0 left), integer/system 2/6 (4 left), differential 1/5 (4 left), overall 38/51 (13 left, 74%). Delta +1 completed task; denominator +1, remaining unchanged.
- No Cargo fmt/test/build run; no CI triggered. New tests committed but unverified.
- Next: task gate and TSS transition semantics, protected-mode exception delivery, remaining integer/system coverage, and executable differential runner. Keep tracker scope narrow and don't claim full protected-mode implementation.

### Full-width LDTR limit — 2026-12-22

- Changed `LocalDescriptorTableRegister.limit` from u16 to u32.
- LLDT now preserves `SegmentDescriptor.effective_limit` without truncating granular descriptors to 0xffff.
- LDT selector resolution now uses the full cached 32-bit limit.
- Added test `lldt_preserves_granular_20_bit_limit` (granular effective limit 0x12345fff).
- Commit: `778faf4d`.
- Tracker: segmentation 25/30 (5 left), x87 tracked subset 11/11 (0 left), integer/system 2/6 (4 left), differential 1/5 (4 left), overall 39/52 (13 left, 75%). Delta +1 completed correctness subtask; denominator +1 and remaining unchanged.
- No Cargo fmt/test/build run; no CI triggered. Test is committed but unverified.
- Remaining protected-mode gaps: task switching/TSS state save-restore, task/call gates, privilege stack transitions, LSS interrupt shadow and architectural exception delivery. Continue differential runner work and reference-driven instruction audit. Keep Rust interpreter architecture.

### LMSW control-register semantics — 2026-12-22

- Implemented 0F 01 /6 LMSW for register and memory operands.
- Checks CPL0, writes CR0 bits 1–3 from the operand, preserves all other bits, and preserves PE once PE=1 (LMSW cannot clear PE).
- Added tests `lmsw_updates_cr0_protection_bits_without_clearing_pe` and `lmsw_memory_operand_updates_cr0`.
- Commit: `025daeae`.
- LGDT/LIDT remain fail-closed privileged operations; CLTS/INVLPG and complete control-register/paging/TLB semantics remain incomplete. Privilege violations are still runtime errors, not guest #GP delivery.
- Tracker: segmentation 24/29 (5 left), x87 tracked subset 11/11 (0 left), integer/system 3/7 (4 left), differential 1/5 (4 left), overall 39/52 (13 left). Delta +1 completed and +1 planned; total remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified.
- Next: implement VERR/VERW or remaining descriptor/system instructions, then protected-mode exception delivery and the runnable differential harness. Preserve existing Rust interpreter architecture.


### Progress reconciliation for LDTR limit follow-up

- The live implementation plan also contains an LMSW integer/system task committed during concurrent branch work. Use the reconciled counts: segmentation 24/29 (5 left), x87 11/11 (0), integer/system 3/7 (4), differential 1/5 (4), overall 39/52 (13 left). This preserves the aggregate and avoids double-counting the LDTR item across category rows.
- LDTR limit implementation remains commit `778faf4d`; source and test verified by fresh fetch.

### LAR / LSL / VERR / VERW descriptor-query implementation — 2026-12-22

- Implemented 0F 02 LAR and 0F 03 LSL (register/memory selector source). LAR returns access rights/flags; LSL returns effective descriptor limit. Successful query sets ZF; invalid/inaccessible selector clears ZF and preserves destination.
- Implemented 0F 00 /4 VERR and /5 VERW. VERR checks present readable code/data descriptors and privilege; VERW checks present writable data descriptors.
- Added tests: `lar_lsl_load_access_rights_and_effective_limit_from_gdt`, `lar_lsl_clear_zf_and_preserve_destination_for_inaccessible_selector`, `verr_accepts_readable_data_segment_and_verw_requires_writable_data`, `verr_verw_clear_zf_for_inaccessible_and_read_only_selectors`.
- Commits: `8be558a5` (LAR/LSL); `3680f4ab` (VERR/VERW).
- Limits: LAR/LSL system descriptor whitelist is bounded, not the complete architectural descriptor matrix; conforming-code and unusual system descriptor rules require reference differential checks. Precise #GP/#NP/#SS delivery is still absent.
- Updated checklist: segmentation 24/29 (5 left), x87 tracked subset 11/11 (0 left), integer/system 5/9 (4 left), differential 1/5 (4 left), overall 41/54 (13 left, 76%). Delta +2 completed, +2 planned; remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified. Continue with remaining system instructions, task switching/gates and executable differential harness. Preserve the Rust interpreter architecture.

### CLTS implementation — 2026-12-22

- Implemented 0F 06 CLTS: CPL0-only, clears CR0.TS (bit 3), advances EIP on success.
- Nonzero CPL returns #GP-style runtime error and preserves CR0.
- Added tests `clts_clears_task_switched_bit_at_ring_zero` and `clts_rejects_nonzero_privilege_level`.
- Commit: `110afc87`.
- Remaining integration: CR0.TS must trigger guest #NM on x87/MMX/SSE use; privilege faults still need architectural exception delivery.
- Updated tracker: segmentation 24/29 (5 left), x87 tracked subset 11/11 (0 left), integer/system 6/10 (4 left), differential 1/5 (4 left), overall 42/55 (13 left, 76%). Delta +1 completed, +1 planned; remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified. Continue reference-driven system instruction work and executable differential harness, retaining the Rust interpreter.

### CR0.EM / CR0.TS x87 #NM gating — 2026-12-22

- Added pre-dispatch guard for x87 D8-DF instructions: CR0.EM (bit 2) or CR0.TS (bit 3) set returns a #NM-style runtime error before FPU mutation or EIP advance.
- Added tests `x87_instruction_raises_nm_when_cr0_ts_is_set` and `x87_instruction_raises_nm_when_cr0_em_is_set`, asserting error, unchanged FPU state and unchanged EIP.
- Commit: `ad7ac9cf`.
- Limitation: #NM is not yet delivered through guest IDT; this is a host error boundary. MMX/SSE are not covered; CR0/CR4 feature interactions need more work.
- Updated tracker: segmentation 24/29 (5 left), x87 tracked subset 12/12 (0 left), integer/system 6/10 (4 left), differential 1/5 (4 left), overall 43/56 (13 left, 77%). Delta +1 completed, +1 planned; remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified. Next priority: architectural exception delivery and executable differential harness; continue integer/system and descriptor semantics with pinned reference vectors. Keep Rust interpreter architecture.

### LMSW CR0.PE semantics correction — 2026-12-22

- Corrected LMSW (0F 01 /6) to load CR0[3:0] from r/m16, preserve CR0[31:4], allow PE to transition 0→1, and prohibit PE 1→0.
- Added tests `lmsw_can_set_protected_mode_enable` and `lmsw_cannot_clear_protected_mode_enable`.
- Commit: `da612b82`.
- This models LMSW's register semantics only; it does not execute the full protected-mode transition sequence (descriptor setup/far transfer/segment reload).
- Updated tracker: segmentation 24/29 (5 left), x87 tracked subset 12/12 (0 left), integer/system 7/11 (4 left), differential 1/5 (4 left), overall 44/57 (13 left, 77%). Delta +1 completed, +1 planned; remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. New tests are committed but unverified.
- Continue with full protected-mode transition and architectural exception delivery, then executable differential harness and remaining reference-driven system opcodes. Keep the Rust interpreter architecture.

### LGDT / LIDT descriptor-table loads — 2026-12-23

- Implemented 0F 01 /2 LGDT and /3 LIDT, memory pseudo-descriptors only and CPL0-only.
- Default 32-bit layout: 16-bit limit + 32-bit base. Operand-size override: 16-bit limit + 24-bit base.
- Updates GDTR/IDTR after reading fields; register forms rejected.
- Tests: `lgdt_and_lidt_load_32_bit_pseudo_descriptors`, `lgdt_loads_24_bit_base_with_operand_override`, `lgdt_and_lidt_reject_nonzero_privilege_level`.
- Commit: `26145a17`.
- Updated checklist: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 7/11 (4), differential 1/5 (4), overall 44/57 (13 left, 77%). Delta +1 completed, +1 planned; remaining 13 → 13.
- Guest #GP is still a host-side error; no architectural IDT exception delivery. Task switching, call/task gates and complete descriptor semantics remain open.
- No Cargo fmt/test/build run; no CI triggered. Tests are committed but unverified. Next priority: executable differential harness and precise guest exception delivery, then remaining task/gate and system semantics. Keep Rust interpreter architecture.

### INVLPG and LGDT/LIDT progress reconciliation — 2026-12-23

- Implemented INVLPG (0F 01 /7): CPL0-only, memory operand required, segmented effective address/limit checked. It is a no-op for translation state because this runtime has no TLB; EIP advances normally.
- Tests: `invlpg_is_accepted_at_ring_zero_with_memory_operand`, `invlpg_rejects_nonzero_privilege_level`, `invlpg_rejects_register_operand`.
- Commit: `58f5ff93`.
- Live source also includes LGDT/LIDT (0F 01 /2,/3), with tests, in a concurrent commit after the previous LMSW handoff. Do not reimplement; verify tests when local build access is available.
- Progress reconciled to segmentation 24/29 (5 left), x87 12/12 (0), integer/system 9/13 (4), differential 1/5 (4), overall 46/59 (13 remaining, 78%). Delta this pass +1; including previously uncounted LGDT/LIDT +2 completed and +2 planned, remaining 13 → 13. Checklist is not ISA compatibility.
- No Cargo fmt/test/build run; no CI triggered. Tests are committed but unverified. INVLPG has no real TLB effect until a translation cache is introduced. Privilege faults still use host-side errors rather than guest exception delivery.
- Continue with executable differential harness and architectural exception delivery; inspect live source and tracker before adding more system instructions to avoid double-counting concurrent commits. Preserve Rust interpreter architecture and branch.

### MOV control-register transfers — 2026-12-23

- Implemented 0F 20 MOV r32,CRn and 0F 22 MOV CRn,r32 for CR0, CR2, CR3 and CR4.
- CPL0-only; register-direct ModRM required. Memory operands and unsupported CR indices fail explicitly.
- Tests: `mov_from_and_to_control_registers_round_trip_cr0_cr2_cr3_cr4`, `mov_to_control_register_rejects_nonzero_privilege_level`, `mov_control_register_rejects_memory_operand`.
- Commits: `fdb77714` (initial implementation/tests), `1416ee16` (borrow-safe dispatch and corrected CR3/CR4 test expectations).
- Limits: CR0 writes lack reserved-bit/mode-transition side effects; CR3 has no paging/TLB implementation; CR4 bits are stored but not connected to feature semantics; CR1 and MOV DRn remain unsupported.
- Updated checklist: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 10/14 (4), differential 1/5 (4), overall 47/60 (13 left, 78%). Delta +1 completed, +1 planned; remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified. Next: validate with cargo fmt/test/build when allowed, then continue MOV DRn, architectural exceptions, task/gate transitions and executable differential harness. Preserve Rust interpreter and branch safety.


- Follow-up test-vector correction: changed the CR3-to-EBX ModRM byte from `D8` (EAX) to `D9` (EBX), commit `33eb0f7b`. This fixes the test encoding; no semantic implementation change.

### MOV CR0 paging-transition guard — 2026-12-23

- MOV CR0 write path now rejects PG=1 while PE=0 and rejects PG-bit transitions while paging/page-table walker is unimplemented. This avoids silently accepting a mode the runtime cannot execute.
- Rejected writes preserve CR0 and EIP.
- Added tests `mov_cr0_rejects_paging_without_protected_mode` and `mov_cr0_rejects_unimplemented_paging_transition`.
- Commit: `4b8f0cd0`.
- This is fail-closed validation, not paging implementation. Page walks, page permissions, #PF delivery, PAE and TLB semantics remain absent.
- Progress: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), differential 1/5 (4), overall 48/61 (13 left, 79%). Delta +1 completed, +1 planned; remaining 13 → 13.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified.
- Next major work remains guest architectural exception delivery, complete task/gate transitions, paging if needed by Recoil, and an executable differential harness against pinned reference vectors. Do not overstate the current 79% checklist as x86 compatibility. Preserve Rust interpreter and current branch.

### IDT software interrupt delivery and IRET — 2026-12-23

- Added `Cpu::deliver_software_interrupt` with 32-bit IDT interrupt/trap gate lookup, IDTR bounds, present checks and software gate DPL validation.
- Added INT3 (CC), INT imm8 (CD ib), and same-privilege IRET (CF).
- Interrupt frame: pushes EFLAGS, CS as a full dword slot, then return EIP; interrupt gates clear IF; both gate types clear TF/RF. IRET pops EIP, full-width CS slot and EFLAGS for 32-bit form.
- Tests already present: `int3_delivers_through_present_32_bit_interrupt_gate_and_iret_returns`, `software_interrupt_rejects_gate_dpl_violation`.
- Commits: `d55b0cef` (initial helper/tests), `47114c30` (helper), `504fe629` (opcode wiring), `dce11b13` (stack primitive correction). Fresh source fetch confirms helper, opcodes and tests are present.
- Critical limitation: this is same-privilege software INT/INT3 delivery only. CPU-generated faults (#GP/#NM/etc.) are not routed into the IDT yet. No ring transition, TSS stack switch, call/task gates, hardware task switch, error-code frame, double/triple-fault logic or outer-ring IRET.
- Paging is still absent (CR3 storage only, no page walker, permission checks or #PF). Runnable differential harness against pinned reference vectors remains unimplemented.
- Progress tracker expanded to include previously hidden scope: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), exception delivery 1/5 (4), task/gate transitions 0/4 (4), paging 0/4 (4), differential 1/5 (4), total 49/74 (25 left). Delta +1 completed and +13 planned; remaining 13 → 25 because new categories expose untracked work. This is a checklist, not ISA compatibility.
- No Cargo fmt/test/build run; tests are committed but unverified. No CI triggered. Next: wire CPU-generated faults to exception entry with architectural error-code rules, then same/outer privilege gate semantics and TSS stack switching. Build a runnable vector harness only after defining stable vector schema and reference provenance. Preserve Rust interpreter and branch.

### Exception error-code frame support — 2026-12-23

- Extended `deliver_software_interrupt` with `error_code: Option<u32>`; optional error code is pushed after EFLAGS, CS and return EIP, giving the correct same-privilege 32-bit exception-frame order.
- INT3 and INT imm8 pass `None`.
- Added `exception_gate_entry_pushes_error_code_after_return_frame`, checking ESP and error-code/EIP/CS stack slots.
- Commits: `a2160f0f` (implementation/test), `df2618d6` (test borrow cleanup).
- This is frame plumbing only. No CPU-generated fault routing into IDT yet; #GP/#NP/#SS/#PF/#AC/#NM paths still do not uniformly become guest exceptions. Same-privilege only; no TSS stack switch, task/call gates, outer-ring IRET, paging or differential harness.
- Progress: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), exception delivery 2/6 (4), task/gate transitions 0/4 (4), paging 0/4 (4), differential 1/5 (4), total 50/75 (25 left, 67%). Delta +1 completed, +1 planned; remaining 25 → 25.
- No Cargo fmt/test/build run; no CI triggered. Tests committed but unverified.
- Next: define a typed guest-fault result so instruction and memory helpers can distinguish guest #GP/#SS/#PF/#UD/#NM from host/runtime errors; route those through IDT with correct error-code and restart EIP semantics. Then implement ring transitions/TSS and paging. Build differential runner around a checked-in, provenance-pinned reference vector schema. Preserve Rust interpreter and branch.

### IDT gate descriptor validation — 2026-12-23

- Tightened `deliver_software_interrupt`: reject IDT gate S=1 and null code selector before code-segment descriptor lookup.
- Added tests `software_interrupt_rejects_null_gate_selector` and `software_interrupt_rejects_gate_with_system_bit_set`.
- Commit: `48a29666`.
- This improves software interrupt gate validation only. No typed guest-fault propagation or CPU-generated exception routing; do not parse host error strings as architectural faults. No privilege transition/TSS stack switch, task/call gates, paging or executable differential harness.
- Progress: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), exception delivery 3/7 (4), task/gate transitions 0/4 (4), paging 0/4 (4), differential 1/5 (4), total 51/76 (25 left, 67%). Delta +1 completed, +1 planned; remaining 25 → 25.
- No Cargo fmt/test/build run; no CI triggered. Tests are committed but unverified.
- Next: introduce typed GuestFault propagation (separate from host/runtime errors) and route CPU exceptions through IDT with restart EIP and architectural error-code rules. Then ring transitions/TSS, paging, and a runnable pinned-reference differential harness. Preserve Rust interpreter and branch.

### Typed guest-fault propagation and #NM routing — 2026-12-23

- Added `GuestFault` typed enum and `Cpu.pending_guest_fault`, separate from host/runtime errors.
- Split execution into `step_inner` wrapper and `step_inner_unchecked`; wrapper routes typed faults through IDT and leaves ordinary host errors untouched.
- x87 CR0.EM/TS now raises typed `DeviceNotAvailable` (#NM), delivered through IDT with restart EIP at the faulting instruction and no error-code slot.
- Added test `x87_nm_fault_enters_idt_handler_and_preserves_restart_eip`.
- Commits: `694a0757` (typed fault plumbing and #NM route), `20d9a1aa` (IDT delivery regression).
- #NM is the only typed guest fault so far. #UD/#GP/#SS/#NP/#PF remain untyped; invalid/missing IDT surfaces a host diagnostic with fault and delivery context.
- Still absent: privilege-changing gates, TSS stack switching, task/call gates, outer-ring IRET, paging/page-table walker/#PF, executable pinned-reference differential harness.
- Progress: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), guest exception delivery 4/8 (4), task/gate transitions 0/4 (4), paging 0/4 (4), differential 1/5 (4), total 52/82 (30 left, 63%). Delta +1 completed, +6 planned; remaining 25 → 30 due to explicitly tracking the next infrastructure milestones.
- No Cargo fmt/test/build run; tests committed but unverified; no CI triggered.
- Next: add typed #UD and #GP at instruction decode/privilege checks, then gate privilege transitions and TSS stack switching. Paging requires a guest linear-to-physical memory abstraction and page-table tests before enabling CR0.PG. Differential runner needs a provenance-pinned vector schema and reproducible CLI. Preserve Rust interpreter and branch.

### Typed #UD/#GP propagation — 2026-12-23

- Expanded typed `GuestFault`: InvalidOpcode => vector 6/no error code; GeneralProtection(u32) => vector 13/with error code; #NM remains vector 7/no error code.
- UD2 (0F 0B) and invalid MOV CS register encoding now route typed #UD through IDT, restarting at faulting EIP.
- CPL>0 LMSW, INVLPG, MOV CR and CLTS now route typed #GP(0). #GP always contributes an error-code dword; adjusted CPL3 MOV CR test to verify frame size and zero error code.
- Added tests `ud2_enters_invalid_opcode_handler_with_restart_eip` and `privileged_mov_cr_at_cpl3_enters_general_protection_handler`.
- Commits: `6486513f` (typed #UD/#GP + handlers), `107015e6` (#GP error-code semantics), `23691d3f` (test frame expectation), `1b091dcb` (same-CPL ring-3 test descriptor).
- Important limit: only UD2/invalid MOV CS and the listed privileged-operation CPL checks produce typed #UD/#GP. Other descriptor, segment, far-transfer and invalid-opcode paths still return host errors. The #GP test uses a same-CPL ring-3 handler; privilege-changing IDT gates and TSS stack switching are still missing.
- Paging/linear-to-physical translation and executable pinned-reference differential harness remain unimplemented. Task gates/hardware task switch/outer-ring IRET remain unimplemented.
- Progress: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), exception delivery 6/10 (4), task/gate 0/4 (4), paging 0/4 (4), differential 1/5 (4), total 54/86 (32 left, 63%). Delta +2 completed fault classes, +4 planned; remaining 30 → 32 due to explicit scope expansion.
- No Cargo fmt/test/build run; no CI triggered. Tests are committed but unverified.
- Next: implement privilege-changing interrupt/trap gates with TSS ESP0/SS0 reads and atomic stack-frame construction; first add a proper guest-memory stack mapping model for multiple privilege stacks. Then implement task/call gates as separate system-descriptor paths. Paging requires guest linear/physical memory abstraction before CR0.PG can be enabled. Differential harness: add a pinned JSON vector corpus with provenance, deterministic CPU setup and a runner that compares registers/EFLAGS/EIP/memory/stack. Preserve Rust interpreter and branch.

### Follow-up: privilege transition / TSS / paging / differential boundary audit — 2026-12-23

Current branch remains `runtime/v0-bootstrap`.

Latest verified CPU state:
- Typed `GuestFault`: InvalidOpcode (#UD, vector 6, no code), DeviceNotAvailable (#NM, vector 7, no code), GeneralProtection(u32) (#GP, vector 13, error code).
- #UD sites: UD2 and invalid MOV CS register encoding.
- #GP sites: CPL>0 LMSW, INVLPG, MOV CR and CLTS, each #GP(0).
- IDT helper still uses same-CPL `resolve_code_segment` and current SS:ESP; privilege-changing gates are not implemented.
- TR metadata exists but gate delivery does not read TSS ESPn/SSn.
- GuestMemory stack is a single allocation; push/adjust_esp bounds checks enforce it. Separate privilege stacks need multi-region memory/stack support.
- `read_mem`/ `write_mem` use segmented linear addresses with GuestMemory/MappedImage; no page-table walker or linear-to-physical translation. CR0.PG remains fail-closed.
- Pinned-reference executable differential runner still absent.

This pass deliberately did not fake ring switching. Correct sequence: multi-region guest memory → validate/load 32-bit TSS and read ESPn/SSn → validate inward target CS/new SS → preflight and atomically construct old SS/ESP + EFLAGS/CS/EIP/error-code frame on new stack → implement outward IRET. Then build paging translation with CR3, PDE/PTE permissions, A/D bits, #PF/CR2 and tests. Differential runner needs pinned vector provenance/hash, deterministic setup and register/EFLAGS/EIP/memory/stack comparisons.

Progress unchanged: segmentation 24/29 (5 left), x87 12/12 (0), integer/system 11/15 (4), guest exceptions 6/10 (4), task/gate 0/4 (4), paging 0/4 (4), differential 1/5 (4), total 54/86 (32 remaining, 63%). Delta +0/+0; audit only, no false increment.

Commits in this continuation:
- `7a83d491` introduced a redundant always-true helper.
- `a13138d7` immediately removed it. Net source effect is zero; do not count either as progress.
- Earlier in this continuation, `6486513f`, `107015e6`, `23691d3f`, `1b091dcb` contain the #UD/#GP work already described in the previous section.

No Cargo fmt/test/build run; no CI triggered. No main-branch changes. Next session should begin with multi-region GuestMemory refactor and focused tests, not claim privilege transitions until a real ring-3→ring-0→ring-3 round trip passes.


### Implementation continuation: multi-stack guest memory and TSS stack reads — 2026-12-23

Current branch: `runtime/v0-bootstrap`.

This continuation made concrete preparatory implementation changes for privilege-changing IDT gates:

- Added `GuestMemory::stack_regions`, a collection of separately bounded writable guest stack regions keyed by guest base address. The original bootstrap stack remains unchanged.
- Added `map_stack_region(base, size)`. It rejects empty regions, 32-bit address-space overflow, and overlap with the bootstrap stack, TEB, CRT data, the full reserved heap address range, or another mapped stack region.
- Updated guest-memory `contains`, `read_slice`, and `write_slice` to recognize the additional stack regions while preserving whole-access-in-one-region bounds checks. Reads/writes crossing a region boundary remain rejected.
- Added `guest_memory_maps_independent_bounded_stack_regions`, covering independent regions, writes/reads, boundary crossing, overlap rejection, zero-sized mapping, and address-space overflow.
- Added `Cpu::tss_privilege_stack` to read the 32-bit TSS ESPn/SSn pair for CPL 0–2. It requires a valid TR and checks the TSS limit before reading the selected fields.
- Added `tss_privilege_stack_reads_esp0_ss0_and_checks_limit`, covering ESP0/SS0, ESP1/SS1, invalid CPL, insufficient TSS limit, and invalid TR.

Commits:
- `8476d853` — independently bounded guest stack regions.
- `a3b664c4` — active 32-bit TSS ESPn/SSn reader and focused test.
- `e1740fa2` — corrected the stack-region registration return value to return the mapped base.
- `2f2bfa58` — reserved the full heap address range during stack-overlap checks so future heap growth cannot collide with a newly mapped stack.

Important limits:
- These are memory/TSS prerequisites, not privilege-changing gate delivery.
- `deliver_software_interrupt` still performs same-CPL delivery; it does not yet validate an inward target code segment, switch SS:ESP, or construct the old-SS/old-ESP frame.
- `tss_privilege_stack` reads fields but does not yet validate the new SS selector/descriptor or atomically preflight the full exception frame.
- Outer-privilege IRET, task gates/hardware task switching, paging, and the executable differential harness remain unimplemented.
- No Cargo fmt, tests, or release build were run through the GitHub connector. Added tests are therefore unverified; no CI was triggered.

Progress accounting remains unchanged at 54/86 (63%). The two implementation slices are prerequisites and are not counted as completed privilege-transition milestones. Do not claim ring-transition support until a real ring-3 → ring-0 → ring-3 test passes.

Next implementation step:
1. Add a dedicated interrupt-target code-segment resolver with protected-mode interrupt-gate rules (including conforming vs non-conforming DPL behavior and RPL handling), without weakening ordinary far-transfer validation.
2. Validate the TSS-provided SS selector as a writable data segment with DPL=target CPL and RPL=target CPL; reject null/not-present/invalid descriptors with the correct typed fault.
3. Preflight all destination stack writes before mutating CPU state, then construct the privilege-transition frame in architectural order: old SS, old ESP, EFLAGS, old CS, return EIP, optional error code.
4. Add ring-3 → ring-0 gate-entry tests, failure-atomicity tests, and later outer-privilege IRET round-trip tests.
5. Only after the transition path is sound, proceed to paging translation and the pinned-reference differential runner.


## Continuation: privilege-changing interrupt gate implementation — 2026-12-23

The runtime now has an initial implementation of inward privilege-changing 32-bit interrupt/trap gates on `runtime/v0-bootstrap`.

Commits:
- `9cbef1305c135e66fefd2be37b5ad2d99a8d8ad9` — adds interrupt-target privilege checks and TSS stack switching.
- `9bd853e75ff56837ff6b89c49aa77312dd8778da` — corrects the ring-3 software INT fixture to use a DPL-3 gate.

Implementation details:
- Interrupt-gate code-segment validation is separate from ordinary far-transfer validation. Conforming code retains the caller CPL and requires DPL <= CPL; nonconforming code may enter the same or a more privileged ring, but may not transition outward.
- The target CS selector's RPL is normalized to the resulting CPL.
- On an inward transition, the active 32-bit TSS supplies ESPn/SSn. The SS selector is checked for non-null, present, writable data-segment semantics, with descriptor DPL and selector RPL matching the target CPL.
- The new stack frame is staged as one contiguous byte vector and its complete range is checked before the write. The privilege-transition frame layout from low to high addresses is old SS, old ESP, EFLAGS, old CS, return EIP, and optional error code.
- CPU SS/ESP/CS/EIP/EFLAGS are updated only after the frame write succeeds. Same-CPL interrupt delivery also uses a staged contiguous frame write.
- Added `ring3_interrupt_gate_switches_to_tss_ring0_stack_atomically`, covering ring-3 to ring-0 gate entry and the five-word privilege frame.

Important verification limits:
- No PC/local Rust toolchain is available in this session. `cargo fmt --check`, `cargo test`, and `cargo build --release` have NOT been run; do not report this test as passing until it is executed locally.
- This is an initial inward-transition slice, not complete x86 privilege-transition support. IRET still needs outer-privilege SS:ESP restoration and validation. Gate/task-gate semantics, all architectural fault-vector/error-code details, and descriptor-write failure atomicity still need review.
- The test exercises a direct delivery helper call. Add end-to-end guest instruction coverage and fault-path tests before calling this complete.

Next implementation order:
1. Add IRET outer-privilege return: validate the popped CS at the destination CPL, then validate and restore SS:ESP; preflight the complete frame before mutating CPU state. Preserve same-CPL and 16-bit IRET behavior.
2. Add tests for ring-3 entry, ring-0 IRET return to ring 3, invalid TSS SS, not-present SS, stack-boundary failure with unchanged state, and error-code frame layout.
3. Implement paging as a real linear-to-physical translation layer. Keep CR0.PG fail-closed until a 32-bit non-PAE page-directory/page-table walker is implemented with present, R/W, U/S, CR0.WP, accessed/dirty updates, CR2 and #PF error-code propagation. Route instruction fetch and data accesses through translation; do not silently treat linear addresses as physical.
4. Add pinned differential reference vectors and a reproducible runner. Vectors must identify source/version, input CPU state, memory, instruction bytes, expected registers/flags/memory/fault, and checksums. Keep expected results deterministic and do not use host-native execution as an oracle.
5. Run formatting, all tests, release build, and focused guest probes on a PC when available. Until then, mark code as committed but unverified.

Progress accounting remains unchanged until architectural milestones pass. The tracked baseline is 54/86 (63%); this preparatory gate implementation does not yet earn the complete task checkbox.


## Continuation: outer-privilege IRET, 32-bit paging, and reference-vector runner — 2026-12-23

Additional implementation commits on `runtime/v0-bootstrap`:

- `c4dc7503da3783581dcfd204e149e0883b013549` — IRET now reads and validates a full outer-privilege return frame and restores SS:ESP when returning to a less privileged ring.
- `cdd4034ddcf86870d54ab51c3bf96b8a434e57fd` — corrects interrupt frame memory order and extends the ring-3 gate test through IRET.
- `b7a7e781adee68a45f867ef24d016612b8a40128` — adds `runtime/src/paging.rs`, a 32-bit non-PAE 4 KiB page-table walker.
- `c978774980ee85e95f65c933978e38ef15d58e17` — wires the paging module into the runtime.
- `cab01ee4e74cc71921d430ba7f2ad7b703e9ebba` and follow-ups — routes scalar guest memory reads/writes, instruction fetch, control-flow target validation, stack operations, descriptor/TSS accesses, and interrupt-frame writes through linear-to-physical translation.
- `c73ed7ea58b9d1c0c0f848ba69464645409ae459` — starts the guest CPU in protected mode with paging disabled until CR3/page tables are configured.
- `00f62c14c0b699eab5fc0e92f9e02d4a363223d9` — permits CR0.PG enablement when CR0.PE is set and rejects unsupported PSE/PAE CR4 feature bits.
- `457d0bc9064c448e29f5b0f5e12379bd4d38d0dd` — adds a deterministic reference-vector runner in the CPU module.
- `308e75ace052d0b3092f014022c948ec63f63bc3` — pins initial CPU reference vectors in `runtime/tests/reference_vectors.tsv`.
- `1baa79c14917eed889ab2a641bda876e52e3d0b7` — adds the `diff-run` CLI command.
- `0de6326ae90153175ae8af1dd2aed77651b5913f`, `79d1c1cae276ef989405afb7b5589cb3d356f72d`, `d3b4520d1b564341ca2e44426613041576e3be4c`, `0aba5a4b565292da809450de523d3264ce3e7ea6`, `3a56c757944ba9558a6a888aa369e78380bd8c28`, `60207bf9fcc6dc3f6ce0a23f38b87a90c6593e5c`, `3a5ed20d85fbaa2eedff7e8515bb54dadff03610`, `98f335e625d11eea4d2ffa61d4a5c814f1c5a733`, `ceed13c0aabfc76aa2530b631405262a762dad27`, `93f33199189240bedfae3c4991c835c219e6e96f`, `c1c6a73e17363b60945cdbb1a643a858d82e332e`, `d96e58dba49883919de9aa0bc95106910dfc9d59` — paging integration hardening, typed #GP/#PF codes, cross-page memory handling, and stack/IRET preflight follow-ups.

### IRET and interrupt-frame layout

The frame is now written in architectural memory order (lowest address first):
- Same-CPL interrupt: return EIP, old CS, EFLAGS, optional error code at the lowest address.
- Privilege-changing interrupt: return EIP, old CS, EFLAGS, old ESP, old SS, optional error code at the lowest address.

The outer-privilege IRET path reads the candidate frame without first mutating ESP, validates target CS and the restored SS, checks the restored stack pointer against the segment, marks descriptors accessed, and only then commits the CPU state. The ring-3 test now enters ring 0 using the TSS stack and executes IRET back to ring 3. Keep testing malformed CS/SS selectors, not-present descriptors, invalid stack pointers, and unchanged state on failed returns.

### Paging implementation

`runtime/src/paging.rs` currently implements:
- CR0.PG=0 identity translation.
- 32-bit non-PAE 4 KiB PDE/PTE walk using CR3.
- Present checks and combined PDE/PTE U/S and R/W permissions.
- Supervisor write-protect behavior through CR0.WP.
- PDE/PTE accessed bits and PTE dirty bit.
- CR2 update and typed #PF error-code propagation through GuestFault vector 14.
- Reserved-bit faults for unsupported PAE/large-page encodings.
- No TLB; every access walks page tables, so INVLPG remains a correct no-op for this implementation.

Core CPU fetch/data/stack/descriptor/TSS and interrupt-frame paths have been redirected through the translation layer, including chunking scalar/frame accesses at page boundaries. The default CPU state now has CR0.PG clear; enabling paging requires protected mode. MOV CR4 rejects PSE/PAE feature bits that this profile does not implement.

Remaining paging work:
- Verify all instruction paths and compatibility-provider guest-memory helpers are covered by translation; public raw debug readers are not guest instruction accesses.
- Add page-fault delivery tests with a valid IDT, including supervisor/user read/write protection and error-code frame layout.
- Add page-directory/table boundary and physical backing failure tests.
- Decide whether the target requires PSE/4 MiB pages; current implementation deliberately rejects them.
- No TLB is present; do not claim TLB invalidation behavior beyond direct-walk semantics.
- The code has NOT been built or tested in this session.

### Pinned CPU reference vectors

New command (run from `runtime/`):
```fish
cargo run --release -- diff-run tests/reference_vectors.tsv
```

The runner creates a synthetic executable page for each vector, initializes CPU state, executes exactly one instruction, and compares the full general-register set, EFLAGS, EIP delta, and ESP delta. A matching unit test loads the same pinned fixture using `include_str!`.

The initial TSV pins three vectors: MOV EAX,imm32; ADD EAX,1 with signed overflow; and SUB EAX,1 with borrow. The fixture identifies the Intel 80386 Programmer's Reference Manual (1986) instruction semantics as its reference basis. These first expected results are hand-derived golden values, not outputs captured from a second emulator. The runner is reproducible and deterministic, but this is not yet a full independent-engine differential corpus. Add pinned QEMU/Bochs or another independent reference-engine outputs, memory snapshots, fault cases, source/version identifiers, and checksums before describing the corpus as fully differential.

### Verification and progress

No local Rust toolchain was available during this continuation. Do NOT state that formatting, tests, or release builds passed. All changes above are committed but unverified. On a PC, first run:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt --check
cargo test
cargo build --release
cargo run --release -- diff-run tests/reference_vectors.tsv
```

If any test fails, inspect the exact failure and fix it on `runtime/v0-bootstrap`; do not reset, rebase, or touch `main`. Keep `[skip ci]` on commits and preserve all local user work.

The tracked progress baseline remains 54/86 (63%) until these newly added architectural slices pass local validation. Do not count unverified code as completed milestones.


## Paging and differential follow-up hardening — 2026-12-23

Further commits after the prior paging checkpoint:

- `1c396b49dbff522cd1b924a1ce40a34e63e0459f` — tests non-identity instruction fetch through the page walker.
- `94b71adb7c9108a6db7953cbc7f15a870850a502` — tests PDE/PTE accessed and dirty-bit behavior on a denied write.
- `3d0af8814462890287470f9bb86a3ef064f64df3` — separates supervisor accesses to system tables from CPL-based guest data accesses.
- `58834021a1a03f1be731c3dc432f6f8876993cf9` — tests supervisor-only page mappings for descriptor/system access while denying a ring-3 data read.
- `ac50f97388425d1ce60cd31c684bbcd18f45af1a` — tests that a cross-page write preflights all translations before changing the first page.
- `355c7e5be5c48b81060a6778fdb93b43173541fd` — constrains conforming-code IRET returns to preserve the current CPL.
- `cab082152cc9b7d5dff58ec8345be7588e571f36` — rejects empty differential-vector files and uses a conservative result check.
- `79f31d3c436345ca12cf166f1d50518060c63bdd` — updates guest callback setup to use mutable mapped-image access for translated executable validation.

System descriptor-table and TSS accesses now request supervisor page permissions even while the current guest CPL is 3. The ring-transition frame write requests permissions for the destination CPL, not the caller CPL. This matters when the OS keeps GDT/IDT/TSS and ring-0 stacks supervisor-only while user pages remain inaccessible to ring 0 only according to the page-table flags.

The paging integration now splits reads and writes at 4 KiB boundaries. Multi-page writes preflight every translated destination before committing bytes. Instruction fetch uses executable-section checks on translated physical addresses; guest RAM stack regions are not executable.

The differential fixture currently contains three hand-derived golden vectors. Fetch the current blob for `runtime/tests/reference_vectors.tsv` before recording its exact Git blob SHA/checksum in future handoff updates. Do not call this corpus cross-emulator differential validation until an independent reference engine's pinned outputs have been added.

Verification remains pending. None of these changes has been run through `cargo fmt --check`, `cargo test`, or `cargo build --release` in this session.


## Final continuation checkpoint: IRET flag rules and pinned fixture identity — 2026-12-23

Latest commits:
- `f720407052c3a3ef8801580ab6a5374a12a25903` — applies CPL/IOPL rules when restoring IF and IOPL from IRET.
- `fee9dcb481cf724d3a89f714ed049c2df416ae72` — preflights the 16-bit same-CPL IRET frame before changing architectural state.
- `7988902fa2810b5f935e7c5c559ae93ea2a9becb` — adds a ring-3 IRET test that attempts to raise IOPL and enable IF; those privileged flag changes must be ignored.

The pinned fixture `runtime/tests/reference_vectors.tsv` currently has Git blob SHA `ca60cbe781f3e7f85abe165a9b777d0a6ba74786`. This is a Git blob identifier, not a SHA-256 digest.

Remaining known IRET gaps:
- The 16-bit operand-size IRET path is preflighted for same-CPL returns but does not yet implement the outer-privilege 16-bit SS:ESP frame.
- Full VM86 return semantics, NT/task-return semantics, RF/VM handling, and every reserved EFLAGS bit rule are not implemented.
- Descriptor accessed-bit writes are staged before CPU state commit, but a failed second descriptor write can still leave an accessed bit changed in memory. CPU architectural registers remain unchanged.
- Continue testing all return paths against Intel-documented behavior before marking the task complete.

Latest branch head at this checkpoint: `7988902fa2810b5f935e7c5c559ae93ea2a9becb` on `runtime/v0-bootstrap`. No changes were made to `main`. No CI was triggered. No local compile/test/build was run.


## Continuation: system-page privilege, IRET flags, and expanded reference corpus — 2026-12-23

Latest changes:
- `f720407052c3a3ef8801580ab6a5374a12a25903` — applies IOPL/IF privilege restrictions during IRET EFLAGS restoration.
- `fee9dcb481cf724d3a89f714ed049c2df416ae72` — preflights 16-bit same-CPL IRET before changing CPU state.
- `7988902fa2810b5f935e7c5c559ae93ea2a9becb` — tests that ring-3 IRET cannot raise IOPL or enable IF.
- `32f0285c9e38ff4242c40bdb97506f3dd1be50e9` — expands the pinned reference corpus with XOR, INC and DEC.
- `97a4b87a0b68df409db9687961293d33dfe64a32` — updates the runner's unit-test count to six vectors.
- `016abe903b23363d15ae0116034ca93a7df56117` — updates the vector provenance note to cover all six instruction forms.

The vector fixture's current Git blob SHA is `b7d631e4bbfcfc1fb4036dbee97c3a273253fd20` (not a SHA-256 checksum). It now contains six vectors: MOV immediate, ADD signed overflow, SUB borrow, XOR zero result, INC preserving CF, and DEC preserving CF.

Paging access class is now explicit:
- Ordinary guest data and instruction accesses use CPL-based U/S permission.
- GDT/LDT/IDT/TSS accesses use supervisor permission.
- Interrupt frame writes use the destination CPL's permission, so ring-3 to ring-0 transitions can write to supervisor-only stacks.
- The CPU integration tests include non-identity instruction fetch, page-fault CR2/error propagation, supervisor-only system-table access, and cross-page write preflight.

IRET now restores IF and IOPL according to the pre-return CPL and current IOPL. The 16-bit same-CPL path reads/preflights its candidate frame before state mutation. The 16-bit outer-privilege return remains an explicit gap; do not silently treat it as supported.

Latest branch head at this checkpoint: `016abe903b23363d15ae0116034ca93a7df56117` on `runtime/v0-bootstrap`. No main changes and no CI triggered. Rust formatting, tests and release build remain unverified because no local Rust environment is available in this session.


## 16-bit outer-privilege IRET completion slice — 2026-12-23

Commits:
- `e9efea7d8985481f39b299a43d9bf6aead120803` — preserves the upper half of ESP when a 16-bit IRET restores SP and clears RF for 16-bit IRET.
- `73615192d62bf54dec613fbf8d1ed33cb4979cae` — implements outer-privilege 16-bit IRET frame validation and SS:SP restoration.
- `77132aabee13ae360a1fbd6af62cf02ee642a724` — adds a ring-0 to ring-3 16-bit IRET test that checks CS, SS, IP and the restored SP/upper-ESP behavior.

This supersedes the earlier note that outer-privilege 16-bit IRET was entirely unimplemented. The current code handles same-CPL and outer-privilege 16-bit IRET frames. The implementation still needs validation against the full architectural corner cases, especially mixed SS.B stack sizes and exact upper-ESP semantics under mixed 16/32-bit interrupt-handler scenarios.

Reference basis checked during this slice:
- Intel 80386 Programmer's Reference Manual, Section 9.6.1.2: IRET restores IOPL only at CPL 0 and IF only when CPL <= IOPL.
- Intel 80386 Programmer's Reference Manual, Section 16.4.2: 16-bit control-transfer pairs use 16-bit SP stack values; 32-bit pairs use ESP.
- 80386 stepping information notes the special upper-ESP behavior when 32-bit IRET returns to a 16-bit stack. Preserve this distinction when extending mixed-size tests.

The 16-bit IRET test is committed but not executed. Formatting, tests and release build remain unverified.


## Reference-vector runner expansion and control-register test adjustment — 2026-12-23

Latest implementation commits:
- `166fa66b57401456de020c72e8d71dfccec99815` — updates older CR0/LMSW tests to leave paging disabled unless they install page tables. This is required now that instruction fetch really walks page tables when CR0.PG is set.
- `9fcc79d9e0f1af53e73d7be1ca1769f8b10187f4` — extends the reference runner to map initial memory and compare post-instruction memory.
- `d73eb0c2931fe8532af6c80f0543d7bc7bd44fd4` — adds absolute memory read/write vectors.
- `858ad79f0a344d4adaf8fe6116865c814b6366fd` — makes the runner execute one raw instruction step and compare typed fault vector/error code without requiring IDT delivery.
- `76e1c411cf47a6dd9575569af4858c8953349f42` — pins a UD2/#UD vector.
- `4a2e518305e0e1c0d945afb7d2a83b4d96e456e8` — adds initial CPL to the vector schema.
- `0fe432a5e21d07a6eb40e39ca413b81d4183c91d` — pins a ring-3 INVLPG/#GP(0) vector.
- `94c931a578918f3905ffb696e6e2583b3fb4d370` — updates the unit-test corpus count to ten.

The TSV schema now compares all general registers, EFLAGS, EIP/ESP deltas, optional initial/expected memory, and optional typed fault vector/error code. It initializes CPL per vector. The ten current vectors cover MOV immediate, ADD overflow, SUB borrow, XOR, INC/DEC carry preservation, absolute memory read/write, UD2/#UD, and ring-3 INVLPG/#GP(0).

The runner invokes one raw guest instruction step, not the exception-delivery wrapper, so it can compare the typed exception produced by the instruction before IDT delivery. This is intentional for a CPU semantics reference harness. The corpus is still hand-derived from the Intel 80386 Programmer's Reference Manual, not captured from an independent emulator; it is a golden-vector harness, not yet cross-emulator differential testing.

Current fixture Git blob SHA: `af22b0d8df3519bd2f7d1cd943fddeaec3edf4d7`. Current branch head: `94c931a578918f3905ffb696e6e2583b3fb4d370`. No CI run and no local Rust build/test/format verification.


## Final implementation hardening before local validation — 2026-12-23

Additional commits:
- `cc5d32e58836fa6723c31880a53c8f69952d42b8` — validates CR3 reserved low bits while preserving PWT/PCD bits 3-4.
- `98bb46a144ab50f1b697c9f7aa41a6d175b34727` — tests CR3 PWT/PCD retention and reserved-bit rejection.
- `c0735c90c844a38939c312949c1b6d6837bc89f4` — tests that a null TSS SS0 selector leaves ring-3 registers and the destination stack unchanged.
- `7400bd33fa7d410eee61a08e4af3f559429fdfdd` — tests scalar reads crossing a 4 KiB page boundary.
- `35dfe6f59131119efe11cfdbe959ddcbc5e7503c` and `d771f95a1c2e1eeb744c588018ef2c1ef080bf6f` — tests #PF vector 14/error-code frame delivery and avoids a mutable/immutable mapped-image borrow in the fixture.

The differential runner now has ten pinned vectors, including memory read/write and typed #UD/#GP outcomes. Its TSV file is currently `runtime/tests/reference_vectors.tsv`, Git blob SHA `af22b0d8df3519bd2f7d1cd943fddeaec3edf4d7`. This SHA is a Git object identifier, not a SHA-256 checksum.

Paging test coverage now includes:
- Non-identity instruction fetch.
- Non-identity data reads.
- User access denied to supervisor-only pages while supervisor system-table reads succeed.
- PDE/PTE accessed and dirty-bit behavior on denied writes.
- Cross-page scalar reads.
- Cross-page writes that fail preflight without modifying the first page.
- CR2 and typed #PF error code capture.
- #PF vector 14 and error-code frame construction.

Privilege-transition test coverage now includes:
- Ring-3 interrupt gate to ring 0 using TSS ESP0/SS0.
- The full five-dword privilege frame and ring-0 IRET back to ring 3.
- Null TSS SS0 rejection with unchanged guest state and untouched destination stack.
- 16-bit outer IRET restoring SP/SS and preserving the upper ESP half.
- Ring-3 IRET cannot raise IOPL or set IF when IOPL does not permit it.

All tests remain unexecuted. The latest changes are code plus tests only; no claim of successful compilation or runtime behavior is justified until a local Rust toolchain is available. The next PC session must run format, tests, release build, and `diff-run` before any progress percentage is increased.


## Continued static audit and runner hardening — 2026-12-23

After the previous checkpoint, continued a source-level audit of the paging and privilege-transition implementation and made these follow-up commits:

- `89f6ef93348bdb1265d800b9ba4baa3f21364da4` — removes a stale reference to the deleted CPL field in the paging unit test. This was a compile-time defect found by static inspection; the test remains unexecuted.
- `aec954642060ee88ccf95722af560a60427bd167` — removes the incorrect restriction that ESP arithmetic must remain inside the original bootstrap stack allocation. ESP is architectural state: arithmetic may move it beyond currently backed RAM, and the next actual memory access is where the mapping/page fault occurs. Added a test covering an independently mapped privilege stack and an unmapped pointer.
- `a0d1e49d87fcea0f7219caece0c66ccb37e084a6` — tightens reference-vector schema validation (memory before/after values cannot appear without a memory address) and initializes the code/data segment cache DPL/RPL consistently with each vector's initial CPL.

The current fixture still contains ten vectors; its Git blob SHA remains `af22b0d8df3519bd2f7d1cd943fddeaec3edf4d7`. The paging module no longer contains references to the removed `PagingContext.cpl` field.

### Audit notes / remaining architectural limitations

- The paging walker has no TLB. This is intentional for now; page-table changes are observed on the next access and INVLPG has no cache to invalidate.
- Only 32-bit non-PAE 4 KiB paging is supported. PAE and large pages are rejected/unsupported.
- This is a software interpreter with a deliberately narrow system-instruction profile, not a complete 80386/486/Pentium emulator.
- Segment access checks, fault vectors/error codes and page-table accessed/dirty semantics still need independent reference-engine validation.
- Interrupt/IRET descriptor accessed-bit writes are not a fully transactional multi-write operation. A later descriptor write can fail after an earlier accessed bit has been committed, although architectural CPU registers are not committed until validation completes.
- Task gates, hardware task switching, VM86 IRET, nested-task return, full #DF/triple-fault behavior, and full fault delivery for every exception class remain outside the current implementation.
- The reference runner is deterministic and checks state/memory/fault outputs, but the current ten expected rows are hand-derived. Do not label it cross-emulator differential testing until QEMU/Bochs or another independent reference engine is run and its pinned outputs and version/hash provenance are checked in.

### Current verification rule

No local Rust toolchain was available in this session. The stale field reference was fixed by source inspection, not by a compiler. Do not claim `cargo fmt --check`, `cargo test`, `cargo build --release`, or `diff-run` passed. Keep the tracked progress at 54/86 (63%) until the new work is validated locally. The next available-PC session must run the commands in the earlier verification checklist and fix any failures before advancing milestone counts.


## Continued CPU/paging integration audit — provider I/O and stack fixes — 2026-12-23

Additional source changes after the previous audit checkpoint:

- `0485be573a6f5db4b456f99e385217a9e8daa0e5` — makes CRT `_initterm` callback-table reads use the CPU's translated guest-memory accessor and removes a bootstrap-stack-only assumption from the MSVCRT EH frame setup.
- `ef08c8b9e9de172901f7a0be8fdd646baa5b868b` — writes the MSVCRT EH registration frame as one preflighted translated memory operation.
- `6bfdfed76bd3833adfb7732511d9756f1a0cf353` — changes pending guest callback return validation to use mutable mapped-image access, required by the page-aware executable check.
- `57b18ab651372578d20976997c85176444ba89d7` — removes a duplicate derive attribute on `SegmentDescriptor`.
- `2767530ae529248eef3b3a5c9e0ab7678803bdeb` — makes interrupt frame word counts explicit rather than relying on a bool-to-`usize` conversion.
- `ff455919932837220b81bfa3a1120c49edbb8cd6` — adds checked address arithmetic for descriptor, IDT gate and descriptor-access-byte accesses.
- `ea737002f7d5ba9fe14ce0f62ff1e3a93f9525de` and `1a3ab1486c4b5610a5d6daa693a33b4eaa89e9e5` — updates both `CpuGuestIo` adapters to use interior mutability so the existing shared-read `GuestIo` trait can call the paging-aware CPU read path.
- `0fe0dc5fcc70cb2d65ef6200e1875f2aa214d21c` — adds a provider read test through non-identity page translation.
- `37707417dc52bd02d2ff893ea1c975b91ce15495` — routes provider byte reads/writes through the bulk translated memory helpers, including cross-page write preflight.
- `37829830a0fb681c9beb77cd2527009ef2300fc1` — tests that a provider byte write crossing into a non-present page leaves the first page unchanged.

The static audit found several integration defects that would likely have been compiler failures or paging bypasses: a stale CPL test-field reference, duplicate `SegmentDescriptor` derive, mismatched mutability in callback return validation, an `_initterm` callback collector using `self` without taking `&mut self`, x87 memory-read closures using immutable CPU/mapped references after the accessor became paging-aware, and provider `GuestIo` read methods attempting to call mutable CPU accessors. These have been corrected in source. This is source inspection only, not a compiler result.

Provider byte writes now use `write_linear_bytes`, so all target pages are translated and preflighted before the first byte is committed. Provider reads use `read_linear_bytes` and therefore update page-table accessed bits and CR2/fault state through the same path as CPU guest reads.

The `_initterm` callback array itself is now read through `self.read_mem`; callback targets are validated through translated executable fetch. The MSVCRT EH prolog frame now uses SS limit validation and a single translated write rather than assuming that the active stack must be the bootstrap stack.

### Current state

Latest code commit at this point: `37829830a0fb681c9beb77cd2527009ef2300fc1`. The handoff file still needs the next update commit after this section. The reference-vector fixture remains ten rows at Git blob SHA `af22b0d8df3519bd2f7d1cd943fddeaec3edf4d7`.

Do not advance the tracked 54/86 (63%) baseline until the code is actually formatted, compiled, and tested. The available tool environment has no `rustc` or `cargo`; no CI was started because the project explicitly defers CI until 2027-01-01.


## Final static integration pass: provider adapter and declarations — 2026-12-23

More compile-oriented fixes and coverage:

- `befba7b3ac2fdc51a6ba060bfb75b59d448289e5` — adapts `CpuGuestIo` to the existing `GuestIo` shared-read API with `RefCell`, allowing paging-aware reads to update page-table A bits and CPU fault state without changing the provider trait.
- `1a3ab1486c4b5610a5d6daa693a33b4eaa89e9e5` — applies that adapter construction to the second provider invocation path.
- `0fe0dc5fcc70cb2d65ef6200e1875f2aa214d21c` — adds a non-identity paging test for provider `read_u32`.
- `37707417dc52bd02d2ff893ea1c975b91ce15495` — changes provider `read_bytes`/ `write_bytes` to the bulk page-aware accessors. Provider writes now preflight all pages before writing any bytes.
- `37829830a0fb681c9beb77cd2527009ef2300fc1` — adds a cross-page provider write fault atomicity test.
- `3e27abeef5b70f4f19243581f1ef337cb8b4a90e` — cleans up the typed `GuestFault` declaration, removing a malformed visibility/duplicate-derive sequence discovered during static inspection.

The provider adapter now uses interior mutability only at the adapter boundary; the CPU and mapped image remain the authoritative guest memory implementation. The provider trait in `dispatch.rs` is unchanged, avoiding a broad signature change across all provider implementations and fixtures.

### Last source-level checks

- All runtime Rust source files were scanned for duplicate derive sequences and malformed `pub ///` declaration patterns; no remaining matches were found.
- The paging module has no stale `PagingContext.cpl` references.
- The CPU module has no remaining instruction callsites for the old unpaged `self.push`, `self.pop32`, `self.push16`, or `self.pop16` helpers; instruction paths use mapped helpers.
- `_initterm`, x87 memory operands, provider reads/writes, interrupt frames, and callback return validation now route through the translated memory path.
- The old unpaged helpers remain for test setup and direct guest-RAM fixture access. Debug-only inspection helpers also remain unpaged by design.

Current fixture still has ten pinned vectors at blob SHA `af22b0d8df3519bd2f7d1cd943fddeaec3edf4d7`. Tracked progress remains 54/86 (63%) because none of the new tests has been executed. The latest Rust source commit in this subsection is `3e27abeef5b70f4f19243581f1ef337cb8b4a90e`; the next handoff update should record the final branch head after all source edits.


## IDT gate reserved-field validation — 2026-12-23

Final gate validation addition:
- `975f476ab0f8908cf994fae0f4ee11cad90f798c` — rejects a nonzero reserved byte in a 32-bit IDT interrupt/trap gate.
- `59aa31ce28bfe9d67bd8c5a9ed1a7247ebbc7b5f` — fixes the test fixture's mapped-image borrow ordering by saving the return EIP before the mutable gate-delivery call.

The test asserts that a malformed gate is rejected before EIP, ESP or EFLAGS changes. Current source has no stale `PagingContext.cpl` references, no duplicate derive patterns, and no remaining instruction callsites for the legacy unpaged stack helper calls. The reference TSV remains ten rows at blob SHA `af22b0d8df3519bd2f7d1cd943fddeaec3edf4d7`.

Latest code commit before this documentation update: `59aa31ce28bfe9d67bd8c5a9ed1a7247ebbc7b5f`. Continue to treat all new tests as unverified until local `cargo fmt --check`, `cargo test`, release build and `diff-run` execute successfully. No CI was triggered.


## Typed divide-error delivery and PSE paging guard — 2026-12-23

New source changes:

- `dde2643a1f1153987eca29c70c89f549489e6373` — adds `GuestFault::DivideError` (vector 0, no error code) and marks every implemented DIV/IDIV divide-by-zero and quotient-overflow exit as a typed guest fault. This covers 8-, 16- and 32-bit DIV/IDIV forms, including signed overflow.
- `59ee85de623f33e8e820df84ae17072e1ec32b98` — extends `runtime/tests/reference_vectors.tsv` with two independent expected cases: 32-bit DIV by zero and 32-bit IDIV signed quotient overflow. Fixture now has 12 vectors, all 26 fields per row; blob SHA `c6a9b20d3b21d26bf797056c1009705504ec3ca4`.
- `d813e05d7d1a51039c96596c1e72ba5b75818d72` — updates the pinned-vector unit test to expect 12 vectors.
- `ca9ca3b7a87776d48c60b04c184e27b778c77fa7` — adds an end-to-end CPU test where DIV ECX with ECX=0 delivers #DE through IDT vector 0 and returns through IRET.
- `2cb6abe2d57245e16e37a8ace8b9db0291575c2c` — rejects CR4.PSE as well as CR4.PAE in the 4 KiB-only paging walker, rather than permitting a mode whose 4 MiB PDE interpretation is not implemented. Adds a PSE-specific reserved-page-fault test.

The reference corpus remains hand-derived from the Intel 80386 Programmer's Reference Manual; the two #DE rows are deterministic golden vectors, not independently captured QEMU/Bochs outputs. Do not describe the runner as cross-emulator differential testing until independent-engine outputs and provenance are pinned.

### Source audit after this slice

- All 12 TSV rows have exactly 26 fields.
- The CPU runner's unit-test expectation is 12 vectors.
- `GuestFault::DivideError` maps to vector 0 with no error code.
- All eleven DIV/IDIV divide-by-zero and quotient-overflow exits set the typed #DE state before returning.
- PSE and PAE are both rejected by the paging walker; large pages remain unsupported.
- No Rust compiler, formatter, or Cargo execution was available. The new tests remain unexecuted. Keep the milestone baseline at 54/86 (63%).
- No CI was triggered.

Latest source branch head at this handoff addition: `2cb6abe2d57245e16e37a8ace8b9db0291575c2c` on `runtime/v0-bootstrap`. `main` remains untouched.


## Conditional overflow trap and reference-runner schema hardening — 2026-12-23

Additional work after the #DE/PSE slice:

- `022fc5850c1c9753ec070b3aa8f4b5033afa6099` — implements opcode INTO (0xCE). When EFLAGS.OF=1 it enters IDT vector 4 as an overflow trap and returns to the following instruction; when OF=0 it advances normally. The implementation deliberately bypasses the software-INT gate-DPL check because INTO is an exception/trap, not an INT n instruction.
- `967175ed86418d75f158af4e468b20b07b7344fa` — hardens the reference-vector parser by rejecting empty/duplicate vector IDs and fault-vector values outside architectural exception vectors 0..=31. Adds a duplicate-ID parser test.

The INTO test covers both OF=1 (vector 4 gate entry and IRET return) and OF=0 (no stack change, normal fallthrough). It is committed but unexecuted.

Current corpus remains 12 vectors with exactly 26 fields per row; the two divide-error cases are included. The parser test suite now also asserts duplicate IDs are rejected. The CPU source still expects 12 passing vectors.

### Current audit status

- #DE is typed and can enter vector 0 through the exception-delivery wrapper.
- INTO raises vector 4 on OF and is treated as a trap (IF is not cleared by an interrupt gate unless the selected gate type is interrupt gate; this implementation follows the existing gate type behavior).
- #UD, #NM, #GP and #PF remain typed as previously documented.
- PSE and PAE are rejected by the current non-PAE 4 KiB paging walker.
- Reference runner schema now checks row width, nonempty unique IDs, memory field consistency, fault/error-code consistency, and exception vector range. Expected values remain hand-derived, not independently captured from QEMU/Bochs.
- No compiler/test/formatter/build execution was available. No CI was started. Keep progress at 54/86 (63%) until local verification.
- Latest code branch head: `967175ed86418d75f158af4e468b20b07b7344fa` on `runtime/v0-bootstrap`; `main` untouched.


## Segment fault typing and IDT delivery — 2026-12-23

Additional protected-mode exception work:

- `68e30cce4d056a478a6d06895648f26fa5857085` — adds typed `#NP` (vector 11) and `#SS` (vector 12) guest faults. Segment-register loads now distinguish non-present data segments (#NP(selector)) from a non-present SS (#SS(selector)); invalid selectors/privilege/type checks are typed #GP(selector). Far code-segment transfers now type null/invalid selectors as #GP and non-present code as #NP.
- `7633e81379df380da1141f92abcff89350f0f87c` — adds unit coverage for distinct non-present data-segment and stack-segment fault vectors/error codes.
- `3d761d2b4d2f1c5cf7b2274a7d153ac12c551a12` — adds an end-to-end MOV DS,AX test proving #NP enters IDT vector 11 and builds the exception return frame.

The existing `into` and #DE work remains in the prior section:
- `022fc5850c1c9753ec070b3aa8f4b5033afa6099` implements conditional INTO vector 4.
- `dde2643a1f1153987eca29c70c89f549489e6373` types DIV/IDIV #DE.
- `2cb6abe2d57245e16e37a8ace8b9db0291575c2c` rejects PSE as well as PAE.

### Fault coverage status

Typed architectural fault variants now include:
- #DE (0, no error code)
- #UD (6, no error code)
- #NM (7, no error code)
- #NP (11, selector error code)
- #SS (12, selector error code)
- #GP (13, error code)
- #PF (14, page-fault error code)

This does not mean every possible instruction/segment/system-table failure is yet translated into the correct typed exception. Some descriptor-table lookup failures, IRET validation failures, and exception-delivery failures still return runtime errors rather than the complete architectural fault sequence. #TS/#DF, nested-task handling and triple-fault behavior are still outstanding. Do not overstate exception coverage.

Latest code branch head before this docs append: `3d761d2b4d2f1c5cf7b2274a7d153ac12c551a12`. Tests are committed but unexecuted; progress remains 54/86 (63%). No CI was triggered; `main` untouched.


## INTO overflow trap and typed segment-fault delivery — 2026-12-23

Further exception work:

- `022fc5850c1c9753ec070b3aa8f4b5033afa6099` — implements INTO (0xCE): with OF set, enter IDT vector 4 and return to the following instruction; with OF clear, fall through without touching the stack.
- `967175ed86418d75f158af4e468b20b07b7344fa` — rejects empty or duplicate golden-vector IDs and expected fault vectors outside 0..=31.
- `68e30cce4d056a478a6d06895648f26fa5857085` — adds typed #NP (vector 11) and #SS (vector 12), maps absent data/stack segment loads to their correct distinct fault classes, and types far code-transfer null/not-present/invalid segment cases as #GP/#NP.
- `7633e81379df380da1141f92abcff89350f0f87c` — tests absent data and stack segment fault type/error code.
- `3d761d2b4d2f1c5cf7b2274a7d153ac12c551a12` — tests an absent data segment load entering IDT vector 11 and constructing the exception frame.

These changes extend typed exceptions but do not complete all segment/system fault paths. In particular, descriptor-table limit failures, IRET descriptor validation, TSS validation, and faults raised while delivering another exception still need correct typed propagation and #DF/triple-fault handling. The current step wrapper does not implement the full architectural double-fault matrix. Treat this as an explicit remaining milestone.

### Verification

The static source audit confirms:
- INTO test exercises both OF=1 trap entry/IRET and OF=0 fallthrough.
- MOV DS non-present descriptor produces #NP(selector) and enters vector 11 in the new test.
- MOV SS non-present descriptor produces #SS(selector) in the typed-fault unit test.
- The reference runner still has 12 golden rows, each with 26 fields; expected values are hand-derived.
- Tests remain unexecuted; no cargo fmt, cargo test, release build, or independent-emulator comparison is claimed.
- Progress remains 54/86 (63%). No CI was triggered; main remains untouched.

Latest code branch head before this docs append: `3d761d2b4d2f1c5cf7b2274a7d153ac12c551a12` on `runtime/v0-bootstrap`.


## Additional DIV/IDIV width coverage and source cleanup — 2026-12-23

- `5d4623721d0eb7364fc13522598c6fee46465514` — aligns all eleven typed #DE return branches after the initial implementation.
- `b2a666aa667db614d42a7942ac5700272c3e0c0b` — adds targeted 8-bit IDIV and 16-bit DIV quotient-overflow tests. The test checks typed vector 0 and verifies EAX/ECX/EDX/ESP/EIP are unchanged when quotient overflow occurs.

The divide-error implementation now has test coverage for 32-bit divide-by-zero and signed overflow in the golden vectors, plus targeted narrow-width overflow cases in the CPU unit tests. All remain unexecuted.

Latest code branch head before this docs append: `b2a666aa667db614d42a7942ac5700272c3e0c0b`. No percentage increase: keep 54/86 (63%) until local compile/test verification. No CI was triggered.


## Cross-page memory reference-vector coverage — 2026-12-23

- `c492e4841e21577a262e493090d031ccb67a09fa` — makes the golden-vector runner map enough contiguous guest RAM for a 32-bit memory operand that crosses a 4 KiB boundary; updates the expected corpus count to 13.
- `6b2fb9665586b4f370271cf60852b57afada8c14` — adds a MOV EAX,moffs32 golden vector reading a dword beginning at `0x50000fff`, which spans two 4 KiB pages.
- `e0ad1c7821d3059e66dfef90df5e0da1d7df512e` — clarifies parentheses in the runner's page-span calculation.

The vector has 26 columns and checks EAX plus unchanged memory. The runner now allocates a 0x2000 guest region for a four-byte scalar beginning in the final three bytes of a page; otherwise it allocates one page. The fixture now contains 13 rows, each with exactly 26 fields, and the included unit-test expectation is 13 passing vectors.

This expands deterministic coverage of the scalar read path across a page boundary, but it does not replace the separate paging-enabled cross-page translation tests. All vectors remain hand-derived. No local Rust compile/test/format/build or external emulator run was possible; no progress increase is claimed.

Latest code branch head before this docs append: `e0ad1c7821d3059e66dfef90df5e0da1d7df512e`. No CI; `main` untouched.


## LTR implementation and missing-method audit — 2026-12-23

A source-level method audit found an actual unresolved CPU method call: the 0F 00 /3 LTR decoder invoked `load_task_register`, but no such method existed in the current `Cpu` implementation. This was a concrete compile blocker, not just a missing feature.

- `9d11bc33214d13eba50a0df8b9800c32b4a39614` — replaces two unresolved `push32` calls in 32-bit far CALL with the existing paging-aware `push_mapped` helper.
- `e2cfba23666c78b99c22d94b2eb59fa64ee486b0` — implements `load_task_register`: validates non-null GDT selector, GDT limit, available 32-bit TSS descriptor type and presence; sets the descriptor busy bit; commits TR only after the descriptor write succeeds.
- `e44fdc4181e02c75d833ace0b9ac470fffcb8c78` — adds a test for LTR against a non-present available TSS descriptor, checking #NP(selector), unchanged TR and unchanged available descriptor type.
- `e9d74bbc0dc2c938e42e255d9aee4cb8e3e90089` — adds a 32-bit far CALL/RETF test that checks the mapped stack frame and stack restoration.

A static call/definition scan now finds no unresolved `self.method(...)` call names in `runtime/src/cpu.rs`. This scan is not a substitute for compilation and does not prove all Rust type/borrow errors are gone.

### Remaining task-switch boundary

LTR now loads the task register, but this does **not** implement hardware task switching. Task gates, CALL/JMP task switches, nested task state, task return via IRET, backlink/busy-bit transitions and full TSS save/restore remain unimplemented. The current TSS work is sufficient only for privilege stack selection through ESPn/SSn in the active 32-bit TSS.

### Verification

No Cargo/Rust toolchain was available, so all newly added tests remain unexecuted. The branch progress baseline remains 54/86 (63%). No CI was triggered and `main` remains untouched.

Latest code branch head before this docs append: `e44fdc4181e02c75d833ace0b9ac470fffcb8c78` on `runtime/v0-bootstrap`.


## Additional mapped-stack audit: far CALL, LEAVE and provider callback frames — 2026-12-23

The follow-up stack audit found more bootstrap-stack assumptions and one additional unresolved method call:

- `81c54d5813cc8dc105c0d824e10ed2595af22313` — removes LEAVE's bootstrap-stack allocation bounds check. The SS access validates the saved EBP read; ESP may legitimately move to an independently mapped stack.
- `fabcd0c06befe9f80f4d1f29a43347d804fcf3a5` — replaces the bootstrap-stack-only preflight in both pending guest callback paths with a single helper that validates the active SS and writes the entire callback frame through the translated memory accessor.
- `ed9af2cfeb8f9b074b2325e5422cc6d53ba8317c` — tests callback frame order on an independent mapped stack and verifies an unmapped frame failure leaves ESP and stack-word bookkeeping unchanged.
- `9d11bc33214d13eba50a0df8b9800c32b4a39614` — also fixed the missing `push32` helper calls in far CALL by using `push_mapped`.
- `e9d74bbc0dc2c938e42e255d9aee4cb8e3e90089` — tests 32-bit far CALL/RETF stack frame and restoration.

The callback-frame helper builds memory as return sentinel followed by arguments in call order, preflights the complete translated write, then commits ESP and diagnostic stack-word bookkeeping. This removes the previous restriction that pending callbacks had to fit inside the original bootstrap stack Vec.

Static scan now finds only one remaining `memory.stack_base` reference in the CPU module, in a test that deliberately inspects the original bootstrap stack. No production callback/LEAVE path depends on the bootstrap stack allocation. A scan of direct `self.method(...)` calls found no unresolved method names after implementing LTR.

All tests remain unexecuted; the above are source-level changes and committed tests only. Progress remains 54/86 (63%) pending a real local build/test. No CI; `main` untouched.

Latest code branch head before this docs append: `ed9af2cfeb8f9b074b2325e5422cc6d53ba8317c` on `runtime/v0-bootstrap`.


## SS.B stack-address-size handling — 2026-12-23

Continued the mixed stack-size work noted in the earlier handoff:

- `30dbcc568aa7fc98ed5f02974d287cfb45379cd0` — adds SS.B-aware stack offset and pointer arithmetic to push/pop helpers. A 16-bit stack uses SP and preserves the upper ESP half; a 32-bit stack uses full ESP.
- `4aee6dc03a2f2d0b6fddc3b171d57372a055e638` — applies the same stack-size helpers to PUSHA16 and provider callback frame setup, and refactors the helper so privilege-transition stacks can use their own SS descriptor's B bit.
- `6d469ceaa8a6876d21cec64d59b25f770da2732b` — fixes privilege-gate stack construction to create/use the TSS-provided SS cache before checking the frame; applies SS.B to new ring-stack pointer subtraction.
- `0261e46c9cbb44e870ecc097c01ecc732cb8ef8c` — applies SS.B-aware stack offsets to same-level interrupt frames and 16-/32-bit IRET frame reads and same-level ESP restoration.
- `fa617758d570e0767f6f51d7965907dab77d0dcf` — applies SS.B to outer IRET destination-stack validation and MSVCRT EH frame checks.
- `e3e49ee780b6f80d469f03b6043fb1c807187fdc` and `426a7039893c1e7c1a7509130a01a6eb358bc1d1` — add/correct tests for 16-bit SS push/pop with upper ESP preservation and SP wrap from 0000h to FFFCh.
- `7936e9b183c7ed0e5a6598cc3092e6cbefb120a1` — extends the ring-3 to ring-0 privilege-transition test to use a 16-bit ring-0 SS, preserve upper ESP during stack switch, and return through outer IRET.

### SS.B coverage and limitations

The CPU stack helpers, same-level interrupt frame construction, IRET frame reads, privilege-transition stack pointer calculation, PUSHA16, callback frame setup and EH frame checks now consult the active SS descriptor's B bit. The new test covers a ring-0 16-bit stack through interrupt entry and outer IRET, in addition to push/pop.

This is not yet a complete mixed-size stack implementation. In particular, callback-frame bulk writes and interrupt-frame bulk writes currently require the full frame to fit contiguously within the selected stack segment; a frame that wraps across the 16-bit SP boundary is rejected rather than emitted as multiple wrapped writes. Mixed 16-bit/32-bit stack transitions and all corner cases around stack-limit wrap still need independent reference validation.

The latest source audit finds no production references to the original bootstrap stack allocation; the remaining `memory.stack_base` use is in a test. No unresolved direct `self.method(...)` call names were found in the CPU module. This is static inspection only.

All tests remain unexecuted. Keep progress at 54/86 (63%) pending a local format/test/build. No CI; `main` untouched.

Latest code branch head before this docs append: `7936e9b183c7ed0e5a6598cc3092e6cbefb120a1` on `runtime/v0-bootstrap`.


## SS.B stack arithmetic completion pass and additional compile-risk fixes — 2026-12-23

Further mixed stack-size integration:

- `30dbcc568aa7fc98ed5f02974d287cfb45379cd0` — SS.B-aware push/pop and ESP/SP adjustment.
- `4aee6dc03a2f2d0b6fddc3b171d57372a055e638` — applies SS.B to PUSHA16/callback stack frames and makes stack helpers accept a target SS descriptor.
- `6d469ceaa8a6876d21cec64d59b25f770da2732b` — fixes the privilege interrupt path's previously undefined `new_ss` reference by constructing the TSS-provided SS cache before checking the destination frame; applies 16-bit stack pointer subtraction for B=0.
- `0261e46c9cbb44e870ecc097c01ecc732cb8ef8c` — uses SS.B-aware stack offsets for same-level interrupt frames and IRET input frames.
- `fa617758d570e0767f6f51d7965907dab77d0dcf` — uses the destination stack's B bit when validating an outer IRET stack and the active stack's B bit for EH frame checks.
- `e3e49ee780b6f80d469f03b6043fb1c807187fdc` and `426a7039893c1e7c1a7509130a01a6eb358bc1d1` — test/correct 16-bit stack push/pop, SP wrap from zero to FFFCh, upper ESP preservation, and frame slot assertions.
- `7936e9b183c7ed0e5a6598cc3092e6cbefb120a1` — exercises a ring-3 to ring-0 transition using a 16-bit ring-0 stack and returns with outer IRET.

The stack helper refactor intentionally leaves one explicit limitation: a multi-dword callback or interrupt frame that wraps across the 16-bit SP boundary is rejected as a segment-limit violation rather than split into multiple wrapped writes. The ordinary push/pop operations do use 16-bit SP wrap semantics. This edge case needs a transactional multi-range write helper and independent CPU-reference validation.

Latest code branch head before this docs append: `7936e9b183c7ed0e5a6598cc3092e6cbefb120a1`. The source-level tests are committed but unexecuted. Do not advance progress from 54/86 (63%). No CI; `main` untouched.


## Wrapped 16-bit stack frames: transactional write and IRET read — 2026-12-23

This supersedes the earlier limitation note that wrapped multi-dword callback/interrupt frames were rejected.

- `3fa5ebdd08a050e9734b845e978f4e6f42dd75d4` — introduces a multi-region translated write preflight and stack-frame writer. A 16-bit stack frame that crosses SP=FFFFh is split into tail and head ranges, both fully preflighted before either range is committed.
- `d7bbe204d475fe377711300b43c1bd6a672ce633` — routes both same-level and privilege-changing interrupt frames through the wrapped stack-frame writer.
- `2388252b0f27a9c731f5e6c6fbbcbc9aa62c569b` — adds a stack-frame reader and uses it for 16-/32-bit IRET frame reads, including outer-privilege SS:ESP fields across a 16-bit stack wrap.
- `2af4bb79f387b332b40c5b282724a4e6da0b9095` — changes the 16-bit ring-0 stack transition test to place ESP0 near SP wrap, exercising the split privilege frame and outer IRET roundtrip.
- `34bc56fd614e544ef2072ab6db7111e8ce08bd89` — tests callback frame construction across 16-bit SP wrap, checking sentinel and both arguments on either side of the boundary.
- `6737ba50939bd717b99dde4d2e1aea9a76be6911` — fixes the 16-bit privilege test fixture to execute IRET at its handler entry.

The write helper accepts multiple logical linear regions and preflights all translations/backing ranges before committing any byte. The read helper reconstructs a logical frame in stack order from the tail and wrapped head. This now supports wrapped 16-bit stack frames for interrupt entry, IRET and callback-frame construction.

Remaining mixed-size stack caveats:
- Some non-frame instruction paths and segment-limit boundary corner cases still need a complete 80386 reference audit.
- The stack frame writer limits one logical frame to at most 64 KiB for B=0.
- Independent reference-engine validation remains outstanding.
- Tests remain committed but unexecuted; no cargo fmt/test/build result is claimed.

Latest code branch head before this docs append: `6737ba50939bd717b99dde4d2e1aea9a76be6911`. No CI; `main` untouched. Keep tracked progress at 54/86 (63%) pending local verification.


## Wrapped stack-frame completion and system-segment descriptor faults — 2026-12-23

Further changes:

- `6737ba50939bd717b99dde4d2e1aea9a76be6911` — corrects the 16-bit privilege-stack test to execute IRET at the handler target.
- `95c9597b1e227dac1adbd3d171bfd6154cf30429` — maps GDT/LDT selector table-limit failures from data-segment loads and far code transfers to typed #GP(selector), while preserving a pending #PF from the actual descriptor memory access.
- `976644b32968096024c31d4f6c218447a13cc198` — tests typed #GP for both MOV DS,AX and far CALL selector table-limit failures, and checks far CALL did not change ESP.
- `cf39e1eaad59b31759bf0e27d161868248c022f2` — types LLDT/LTR privilege and descriptor failures. LLDT/LTR outside CPL0 now raise #GP(0); LLDT rejects non-GDT selectors, table-limit violations and wrong descriptor types with #GP(selector), and non-present LDT descriptors with #NP(selector). LTR enforces CPL0 and retains the available-32-bit-TSS requirement.
- `3c7a0cc5dd7840fdf5e0ac4c07fce44e658251f0` — tests non-present LLDT descriptor #NP and user-mode LTR #GP(0).

The wrapped-frame implementation was completed across callback construction, interrupt delivery and IRET input reads:
- `3fa5ebdd08a050e9734b845e978f4e6f42dd75d4` — multi-region preflighted stack writes and wrapped frame writer.
- `d7bbe204d475fe377711300b43c1bd6a672ce633` — uses it for same-level and privilege-changing interrupt frames.
- `2388252b0f27a9c731f5e6c6fbbcbc9aa62c569b` — wrapped frame reader for 16-/32-bit IRET.
- `2af4bb79f387b332b40c5b282724a4e6da0b9095` — tests ring0 16-bit stack wrap through privilege entry and outer IRET.
- `34bc56fd614e544ef2072ab6db7111e8ce08bd89` — tests callback frame wrap.

This supersedes the prior note that interrupt/callback frames wrapping over SP=FFFFh were rejected. The writer preflights all wrapped ranges before committing bytes; the reader reconstructs wrapped frames. Remaining mixed-stack limitations include some instruction/segment boundary corner cases and lack of independent reference-engine validation.

### Latest source audit

- No unresolved direct `self.method(...)` calls in `cpu.rs`.
- No production CPU references to the original bootstrap stack allocation.
- Stack push/pop, PUSHA16, callback frames, interrupt frames and IRET reads use SS.B-aware offsets.
- Golden vector corpus: 13 rows, all 26 columns; runner expects 13.
- New tests are unexecuted. Do not claim cargo fmt/test/build or cross-emulator differential success.
- Progress remains 54/86 (63%). No CI; `main` untouched.

Latest code branch head before this docs append: `3c7a0cc5dd7840fdf5e0ac4c07fce44e658251f0` on `runtime/v0-bootstrap`.


## Final wrapped-stack and LTR/LLDT follow-up — 2026-12-23

Latest source additions since the previous handoff append:

- `6737ba50939bd717b99dde4d2e1aea9a76be6911` — ensures the 16-bit ring-0 stack transition fixture executes IRET at the handler entry.
- `cf39e1eaad59b31759bf0e27d161868248c022f2` — types LLDT/LTR privilege violations as #GP(0), selector/type/table failures as #GP(selector), and non-present LDT descriptors as #NP(selector).
- `3c7a0cc5dd7840fdf5e0ac4c07fce44e658251f0` — tests non-present LLDT and user-mode LTR faults.
- `dc38c2e1201a6f99100ad3763d49f5b0d287770e` — corrects the 16-bit ring-0 privilege-transition fixture to invoke the gate as a hardware interrupt (software INT from CPL3 would correctly fail a DPL0 gate).

The wrapped stack-frame support is now integrated:
- `3fa5ebdd08a050e9734b845e978f4e6f42dd75d4` — multi-region write preflight and wrapped frame writer.
- `d7bbe204d475fe377711300b43c1bd6a672ce633` — interrupt frames use the wrapped writer.
- `2388252b0f27a9c731f5e6c6fbbcbc9aa62c569b` — IRET uses wrapped frame reads.
- `2af4bb79f387b332b40c5b282724a4e6da0b9095` — ring0 16-bit stack test crosses SP=FFFFh and returns via outer IRET.
- `34bc56fd614e544ef2072ab6db7111e8ce08bd89` — callback frame test crosses SP=FFFFh.

The writer preflights every region and translated page before committing any bytes. The reader reconstructs the logical frame from the stack tail and wrapped head. The 16-bit stack tests now exercise upper ESP preservation and SP wrap; they remain unexecuted.

### Current source-level audit snapshot

- CPU source: 12,217 lines.
- No unresolved direct `self.method(...)` call names.
- No production use of the original bootstrap stack allocation.
- Stack frame writer and reader both exist; IRET has four wrapped frame-read callsites.
- Golden vector fixture remains 13 rows, 26 columns each; runner expectation is 13.
- LTR now has an implementation and test coverage; hardware task switching is still not implemented.
- Typed faults include #DE/#UD/#NM/#NP/#SS/#GP/#PF; #TS/#DF and the full nested-exception matrix remain outstanding.
- No Rust toolchain/PC was available, so there is no compile, test, format, release-build, or QEMU/Bochs validation claim. Tracked progress remains 54/86 (63%). No CI; `main` untouched.

Latest code head: `dc38c2e1201a6f99100ad3763d49f5b0d287770e` on `runtime/v0-bootstrap`.


## Typed invalid-TSS faults and nested-delivery cleanup — 2026-12-23

- `978abbf6bde7d752aa7ddc5c5bd8a90673127419` — adds typed #TS (vector 10, selector error code) for an invalid task register, insufficient active TSS limit, and TSS field address overflow.
- `979b166c4c96bebe676b4c803c1de563fe3dedee` — types TSS-provided SS selector failures: null/invalid selector or invalid descriptor/type/privilege as #TS(selector), and non-present SS as #SS(selector). It also clears a pending second fault if exception delivery itself fails, preventing that fault from leaking into the next guest step.
- `c233ac1cdc557c4ce3a7847112a10fbd5b0db56a` — tests #TS from a TSS limit that does not cover ESP0/SS0 and asserts the null-SS0 transition produces #TS(0).

Typed fault set now includes #TS (10) in addition to #DE, #UD, #NM, #NP, #SS, #GP and #PF. This is not complete double-fault handling: when delivery of #TS itself needs the invalid TSS stack, the runtime reports that #TS could not be delivered and clears the nested pending fault. It does not yet synthesize #DF (vector 8) or a triple-fault reset. The architectural double-fault combination matrix remains outstanding.

Latest code head before this docs append: `c233ac1cdc557c4ce3a7847112a10fbd5b0db56a`. Tests are committed but unexecuted. No CI; `main` untouched; progress remains 54/86 (63%).


## TSS field-access fault completion — 2026-12-23

- `b5d1ff3262b3fb2fbb71ae71cc9bec8a842dc972` — if ESPn/SSn fields in the active TSS cannot be read, records #TS(TR selector) unless the memory accessor already raised a more specific typed #PF. This closes the generic-error gap for inaccessible TSS privilege-stack fields.

The TSS privilege-stack path now types invalid TR state, insufficient TSS limit, TSS base+offset overflow, inaccessible TSS fields, null/invalid TSS-provided SS, and non-present TSS-provided SS. Faults raised during exception delivery still do not implement the full #DF/triple-fault matrix.

No new progress points are counted. Tests remain unexecuted; no local compiler or CI. `main` untouched.


## Paging, typed IDT faults, #DF escalation and complete SS access typing — 2026-12-23

The latest continuation added these source changes on `runtime/v0-bootstrap`:

- `4505eaf063741bf14653db2b34e4070b5a79da34` — fixes the non-PAE paging walker so CR4.PSE does not reject ordinary 4 KiB page tables. PSE is compatible with 4 KiB PDEs; a PDE with PS=1 still produces a reserved-bit #PF because 4 MiB pages are not implemented.
- `fce50a52ec80b975a87d3fd615085564c1f0db09` — adds a common typed-fault helper and maps IDT bounds, malformed gate, gate DPL, absent gate and target code descriptor faults to #GP/#NP with the appropriate IDT or selector error code. Page faults during descriptor reads are preserved.
- `fc3b887c732e53de53e43ce5a22d6090ebd9f2ba` — tests typed IDT #GP/#NP results, including IDT error code format (vector*8 | IDT bit).
- `425facb70312fafadb1b4a1a206201b7f53b2194` — adds exception classes and 386-style nested-fault classification. A contributory exception followed by contributory/#PF, or #PF followed by contributory/#PF, escalates to #DF (vector 8, error code 0). Failure while delivering #DF reports a triple fault rather than leaking a nested pending fault.
- `415661cfaeb077545fa542ca6395d7c03f91f539` — types stack-frame read/write segment-limit failures as #SS(0).
- `b8717177bf54d2bd12b526104c0737253e60de1f` and `bd9f5549011c2c0f37a50ed408fac640c02d3e7f` — route remaining push/pop accesses through typed #SS checks, make the MSVCRT EH frame writer use the shared wrapped-frame writer, and make LEAVE honor SS.B when advancing ESP.
- `144942480030a1ad03343673054db2c02fc7cb42` — tests that a stack-limit fault on PUSH raises typed #SS without committing ESP.
- `91f687e5a43ec5c2905918b1fd362e810f6a11c2` — allows CR4.PSE while continuing to reject CR4.PAE, matching the 4 KiB walker support.
- `931a14c9d00343cc6c54f4ad903820fe0878a006` — fixes a privilege transition validation defect: the TSS-provided SS selector's RPL is now validated as supplied instead of being silently rewritten to target CPL before validation. Adds a test expecting #TS(selector) and no state/stack mutation for a mismatched SS0 RPL.

### Exception delivery state

The runtime now has typed #DE, #UD, #NM, #TS, #NP, #SS, #GP and #PF, plus #DF delivery and triple-fault reporting. This remains an incomplete exception subsystem:
- The full nested exception matrix and external interrupt/debug/breakpoint exception classes are not implemented.
- A triple fault currently returns a host/runtime error; it does not reset/reinitialize the guest machine.
- Some descriptor-table memory/backing failures still surface as runtime errors when they are not page faults.
- Interrupt delivery and descriptor accessed-bit writes need full transactional fault-order auditing.
- No hardware task switching or task gates.

### Paging follow-up

CR4.PSE is accepted for 4 KiB page tables. A PS=1 PDE still raises a reserved-bit #PF. PAE remains rejected by CR4 writes and the walker. PSE 4 MiB pages, PAE, global pages, and TLB behavior are not implemented; the no-TLB walker makes INVLPG a no-op.

### Verification boundary

The changes include source-level tests for PSE, typed IDT errors, #DF escalation/triple fault, typed stack-limit #SS, and TSS SS RPL validation. The tests have **not** been executed. Do not claim formatting, compilation, runtime tests, or emulator differential validation. The existing progress ledger remains 54/86 (63%) until local verification. No CI was triggered; `main` remains untouched.

Latest code head before this handoff append: `931a14c9d00343cc6c54f4ad903820fe0878a006` on `runtime/v0-bootstrap`.


## Final continuation: #DF, typed stack accesses, PSE and TSS selector validation — 2026-12-23

Latest commits after the preceding handoff append:

- `4505eaf063741bf14653db2b34e4070b5a79da34` — permits CR4.PSE with ordinary 4 KiB paging while continuing to reject a PDE with PS=1 (4 MiB pages are not implemented).
- `fce50a52ec80b975a87d3fd615085564c1f0db09` — adds typed IDT delivery faults: #GP with IDT selector error codes for bounds/reserved/S/DPL/type/target faults and #NP for a non-present gate or target code segment.
- `fc3b887c732e53de53e43ce5a22d6090ebd9f2ba` — tests typed IDT gate #GP/#NP and the IDT error-code format.
- `425facb70312fafadb1b4a1a206201b7f53b2194` — adds benign/contributory/page-fault classes, #DF vector 8 with error code zero, 386-style nested contributory/page-fault escalation, and explicit triple-fault reporting when #DF delivery fails.
- `415661cfaeb077545fa542ca6395d7c03f91f539` — types interrupt/IRET stack-frame segment-boundary faults as #SS(0).
- `b8717177bf54d2bd12b526104c0737253e60de1f` and `bd9f5549011c2c0f37a50ed408fac640c02d3e7f` — route all ordinary push/pop helpers through typed stack checks, apply SS.B to LEAVE's ESP update, and route the MSVCRT EH frame through the wrapped transactional stack-frame writer.
- `144942480030a1ad03343673054db2c02fc7cb42` — tests PUSH stack-limit #SS and unchanged ESP.
- `91f687e5a43ec5c2905918b1fd362e810f6a11c2` — accepts CR4.PSE (4 KiB paging supported) and still rejects CR4.PAE; adds an instruction-level CR4 test.
- `931a14c9d00343cc6c54f4ad903820fe0878a006` — validates the raw TSS-provided SS selector RPL before changing privilege level; a mismatch raises #TS(selector) instead of silently fixing the RPL.
- `e99714966557e09368f8b250a383e7256b240af0` — moves descriptor accessed-bit writes before the interrupt frame commit, so a fault while updating GDT descriptors cannot leave a partially committed guest stack frame.

### New source-level tests

- #DF class-pair matrix, #DF gate delivery after a contributory fault during #GP delivery, and triple-fault reporting.
- IDT absent-gate #NP and IDT-limit #GP with IDT error codes.
- Stack-limit #SS on PUSH without ESP commit.
- TSS SS0 RPL mismatch #TS with ring-3 CPU state and destination stack unchanged.
- CR4.PSE 4 KiB acceptance and CR4.PAE rejection.

### Remaining caveats

- These are committed tests but remain **unexecuted**. No Cargo formatting/build/test result is claimed.
- The #DF classifier currently covers the implemented #DE/#UD/#NM/#TS/#NP/#SS/#GP/#PF subset. #DB, #BP, #OF, #BR, external interrupts and the full architectural exception matrix are not implemented.
- Triple fault is reported as a runtime error; guest reset/restart semantics are not implemented.
- PSE 4 MiB pages, PAE, global pages and TLB behavior are not implemented. CR4.PSE is allowed only because 4 KiB PDEs remain valid; PS=1 PDEs fault reserved.
- Hardware task switching/task gates remain out of scope for this slice.
- Descriptor accessed-bit writes are ordered before the stack-frame commit. If the frame itself subsequently faults, accessed bits may remain set; that is an architectural side effect and CPU state/stack frame remain uncommitted.
- Do not raise the 54/86 (63%) progress ledger until the user can run local verification. No CI; `main` untouched.

Latest branch head: `e99714966557e09368f8b250a383e7256b240af0` on `runtime/v0-bootstrap`.


## IRET and interrupt flag/selector hardening — 2026-12-23

Additional source work after the #DF checkpoint:

- `3ff2a95c99ced4647ee5f29363f3c569e7ecccb3` — clears TF, NT and RF on interrupt/trap entry; rejects VM86 interrupt entry explicitly until its extra segment frame is supported; rejects IRET with NT=1 rather than misinterpreting a nested-task return as an ordinary stack return.
- `6959e36b4d1005ce2021185f65d672d237f34cfe` — fixes a borrow issue in the VM86 fail-closed test.
- `5127d9d2eacf92f444858bc78100e50ef1f8bc24` — tests that IRET with NT=1 fails closed without changing CPU state.
- `2fd19f162fd1e56769bb464d161e6f8e6e22b48f` — validates the raw SS selector RPL on both 16-bit and 32-bit outer IRET paths instead of normalizing it before validation.
- `e0138aec3b885902dacc7aebe08fde9826732261` — types IRET selector/descriptor faults as #GP/#NP/#SS, preserves more specific page faults, and removes premature stack-pointer memory validation from outer IRET (loading SS:ESP does not itself dereference the destination stack).
- `212f2b82639e23abe4b9791be6c6ecf29370273e` — tests an outer IRET with mismatched SS RPL, expecting #GP(selector) and no architectural state change.

### Explicit unsupported modes

- VM86 interrupt entry is currently rejected as a host/runtime unsupported-mode error; the VM86-specific ES/DS/FS/GS stack frame and segment-cache transition are not implemented.
- IRET with NT=1 is rejected as an unsupported hardware task return. Backlink TSS validation, task-state restore, and busy-bit transitions are not implemented.
- Interrupt/trap entry clears TF, NT and RF. Interrupt gates additionally clear IF; trap gates preserve IF.
- Both 16-bit and 32-bit outer IRET now validate the SS selector exactly as supplied, including RPL. The destination ESP/SP value is loaded without prematurely touching destination stack memory.

Tests are source-level only and unexecuted. Progress remains 54/86 (63%) until local verification. No CI; `main` untouched.

Latest code head before this handoff append: `212f2b82639e23abe4b9791be6c6ecf29370273e`.


## IRET outer-return and unsupported VM86/task-return hardening — 2026-12-23

Latest commits:

- `3ff2a95c99ced4647ee5f29363f3c569e7ecccb3` — clears TF, NT and RF on interrupt/trap entry; fails closed on VM86 interrupt entry and IRET with NT=1.
- `6959e36b4d1005ce2021185f65d672d237f34cfe` — fixes the VM86 test's overlapping mutable/immutable mapped-image borrow.
- `5127d9d2eacf92f444858bc78100e50ef1f8bc24` — tests IRET NT=1 rejection.
- `2fd19f162fd1e56769bb464d161e6f8e6e22b48f` — validates raw SS RPL in both 16-bit and 32-bit outer IRET.
- `e0138aec3b885902dacc7aebe08fde9826732261` — types IRET CS/SS selector and descriptor failures (#GP/#NP/#SS), preserves page faults, and removes premature destination stack-pointer dereference during outer IRET.
- `212f2b82639e23abe4b9791be6c6ecf29370273e` — tests mismatched outer IRET SS RPL: #GP(selector), no state mutation.
- `4d451b90df28df0e1c0593ebd1aaba9a17f51ce6` — rejects IRET executed in VM86 mode and 32-bit IRET attempting to return to VM86 mode until the extra VM86 frame/segment semantics exist; adds no-mutation tests for both paths.

### IRET validation status

Both 16-bit and 32-bit IRET paths now validate the raw outer SS selector RPL against the destination CPL. The CS/SS descriptor faults are typed, and outer IRET loads the destination stack pointer without prematurely checking memory at that pointer. IRET with NT=1 is rejected rather than accidentally performing a normal stack return when hardware task switching is absent.

VM86 entry/return remains explicitly unsupported. The runtime does not pretend to implement VM86's extended ES/DS/FS/GS frame and segment-cache transitions.

All new tests remain unexecuted. No formatting/build/test/emulator result is claimed. Progress remains 54/86 (63%) pending local verification. No CI; `main` untouched.

Latest code head before this handoff append: `4d451b90df28df0e1c0593ebd1aaba9a17f51ce6`.


## Typed protected-mode segment access across instruction/data paths — 2026-12-23

Additional implementation:

- `3c54e61d2137c13a1a4d9c67fdd8c47b3c4e17f1` — adds `SegmentCache::check_guest`, mapping invalid/null selectors, non-present data/stack segments, non-readable code, non-writable data, segment limits, expand-down limits and linear-address overflow to typed #GP/#NP/#SS.
- `f8413d78d6e62af10d0b249c860f229700bd6fdb` — routes instruction fetch and ordinary effective/moffs data accesses through typed segment validation.
- `e2b1f691d76a08fb30db8304c7759c18147caf50` — routes far CALL/JMP/RET target checks and string instruction source/destination accesses through typed validation; string source segment overrides now consistently select ES/CS/SS/DS/FS/GS.
- `e1c8f425d6207c8b8aa77f4d45f2ce1257396559` — centralizes stack frame read/write segment checks through the same typed SS path.
- `6e9529fdf9df741b10335fb7a62bd85cdf7c9198` — tests #NP on a non-present DS memory operand and #GP(0) on an instruction-fetch CS limit violation.
- `07ff8452aa96c57a86be760ba8785e75deac617c` — tests typed #GP/#NP/#SS distinctions for null, non-present, read-only, execute-only and stack-limit segment access.
- `2a33816913e15d3fc141c26c201e8bba5d83c3b4` — detects base+last-byte linear overflow for segment accesses and tests typed #GP(0).

The source audit now shows only three production calls to the legacy string-returning `SegmentCache.check`, all in interrupt/IRET target-CS paths where the caller explicitly maps the error to #GP(0). Stack and data/fetch paths use typed checks. The direct `self.method(...)` scan remains clean.

### Scope caveat

This improves fault typing for the supported memory/fetch/string/control-transfer paths; it is not a complete segmentation conformance proof. Segment privilege-cache loading, expand-down boundaries, 16-bit address-size wrap, and all exception precedence combinations still need local test execution and independent reference checks.

All tests remain unexecuted. Progress stays at 54/86 (63%). No CI; `main` untouched.

Latest code head before this handoff append: `2a33816913e15d3fc141c26c201e8bba5d83c3b4`.


## Typed segment, IRET and system-descriptor follow-up — 2026-12-23

Latest code changes:

- `5ef129ab9e5b1f7380a78d7ba050692abdbb4466` — corrects the IDT gate's null target selector fault code to #GP(0). Malformed IDT entry faults retain IDT-form error codes; a null target code selector is a null selector fault.
- `3c54e61d2137c13a1a4d9c67fdd8c47b3c4e17f1` — adds typed segment access checking for invalid/null, non-present, non-readable, non-writable, limit, expand-down and linear-address overflow cases.
- `f8413d78d6e62af10d0b249c860f229700bd6fdb` — applies typed checks to instruction fetch and normal data/moffs accesses.
- `e2b1f691d76a08fb30db8304c7759c18147caf50` — applies typed checks to far control transfers and string operations, including all source segment override choices.
- `e1c8f425d6207c8b8aa77f4d45f2ce1257396559` — centralizes stack-frame segment checks through typed #SS handling.
- `6e9529fdf9df741b10335fb7a62bd85cdf7c9198` — tests DS not-present #NP and instruction fetch limit #GP(0).
- `07ff8452aa96c57a86be760ba8785e75deac617c` — tests #GP/#NP/#SS segment access fault distinctions.
- `2a33816913e15d3fc141c26c201e8bba5d83c3b4` — detects segment base + final-byte linear overflow and types it as #GP(0)/#SS(0).
- `0c8ab79273805c30dfa15f1121cd6d91c20d8b40` — types LLDT descriptor address/read failures and LTR descriptor read/access-byte write failures as #GP(selector), while preserving a more specific pending #PF.

### Current audit

Only the three interrupt/IRET target-CS checks retain the legacy `SegmentCache.check` API; each explicitly maps the result to typed #GP(0). Instruction fetch, data operands, string operations, stack access, callback frames and EH frames use typed segment checks. Direct method-call scan is clean.

Tests added for the typed access paths and descriptor fault cases are source-only and have not been executed. No Cargo formatting/build/test or emulator result is claimed. Progress remains 54/86 (63%) pending local verification. No CI; `main` untouched.

Latest code head before this handoff append: `0c8ab79273805c30dfa15f1121cd6d91c20d8b40`.


## Paging execute semantics and final typed segment/system faults — 2026-12-23

- `5ef129ab9e5b1f7380a78d7ba050692abdbb4466` — corrects a null selector in an otherwise valid IDT gate to #GP(0), distinct from faults that identify the IDT gate itself.
- `0c8ab79273805c30dfa15f1121cd6d91c20d8b40` — types LLDT descriptor address/read and LTR descriptor read/access-byte write failures as #GP(selector), preserving a pending #PF from page translation.
- `10deeed5675d29d88fe90fef8c988f4a44ab4910` — removes an incorrect execute prohibition on guest RAM. The 80386 non-PAE paging format has no NX bit, so a present guest RAM page is executable; PE section execute metadata remains enforced for mapped-image backing. Adds an instruction-fetch test where code is fetched from a guest RAM page through a non-identity page-table mapping.

### Latest paging and segment notes

- PSE is allowed for 4 KiB pages; PS=1 PDEs remain reserved-bit faults because 4 MiB pages are not implemented.
- PAE is rejected.
- Guest RAM has no NX protection in this 386 paging model. Mapped PE image sections still use the image mapper's executable metadata as a host loader policy.
- Typed segment access now covers ordinary memory operands, instruction fetch, string operations, stack accesses, far control-transfer targets and IRET paths.
- LLDT/LTR descriptor table access faults now become typed #GP unless a more specific #PF already exists.

The added test for guest-RAM instruction fetch and the LLDT/LTR access fault paths remains unexecuted. No Cargo fmt/test/build or emulator result is claimed. Progress remains 54/86 (63%) pending local verification. No CI; `main` untouched.

Latest code head before this handoff append: `10deeed5675d29d88fe90fef8c988f4a44ab4910`.


## 80386 paging reserved-bit validation — 2026-12-23

- `063bee5e8dd23c9c3f69285ee454b9278ce88fdd` — the non-PAE walker now faults reserved PDE bits 6/7/8 and PTE bits 7/8 with #PF.P=1, RSVD=1. PSE remains valid for ordinary 4 KiB PDEs; PS=1 large PDEs remain unsupported/reserved. Added tests for each reserved-bit class.

The paging walker now covers 4 KiB translation, PDE/PTE present checks, U/S and R/W permissions, CR0.WP supervisor semantics, accessed/dirty bits, reserved large-page/PAE modes, and baseline 80386 reserved PDE/PTE bits. It has no TLB and no 4 MiB/PAE support.

The CPU path permits executable guest RAM because this 386 paging profile has no NX bit. Mapped PE image sections still follow the image mapper's execute metadata. This is a runtime backing policy distinction, not an NX implementation.

Tests remain unexecuted; progress stays 54/86 (63%). No CI; `main` untouched.

Latest code head before this handoff append: `063bee5e8dd23c9c3f69285ee454b9278ce88fdd`.


## Guest physical region alignment and latest paging snapshot — 2026-12-23

- `814afc82e1e671ad684b91f583aa00876a7f4dc9` — requires additional guest physical stack regions to have 4 KiB-aligned bases and sizes, matching the page granularity used by the translation layer. Adds rejection tests for unaligned bases/sizes. Existing callers use page-aligned regions.

Current paging implementation: 32-bit non-PAE 4 KiB walk, PSE accepted for 4 KiB PDEs, large pages rejected, PAE rejected, PDE reserved bits 6/7/8 and PTE reserved bits 7/8 checked, PDE/PTE A and PTE D bits updated, U/S and R/W permission checks with CR0.WP semantics, and no TLB. Guest RAM instruction fetch is allowed (no NX in this model).

Source-level tests now cover non-identity translation, permissions, A/D updates, absent PDE/PTE, reserved bits, PSE/PAE modes, cross-page accesses, and execution from a translated guest RAM page. None have been executed in this environment.

Latest code head before this handoff append: `814afc82e1e671ad684b91f583aa00876a7f4dc9`. Progress remains 54/86 (63%) pending local verification. No CI; `main` untouched.


## Architectural stack-pointer wrap and per-slot 16-bit frame bounds — 2026-12-23

- `4d34d6978870518d4ba5cd803e865c48b6bd8e4e` — changes 32-bit ESP adjustment to architectural modulo-2^32 wrapping before SS validation; adds PUSH/POP at ESP=0 roundtrip coverage.
- `713a883229a94100a816a0fe248c56de0b386ac7` — validates each dword slot in wrapped 16-bit stack-frame writes and each 16-/32-bit slot in IRET frame reads. A slot that straddles the 16-bit SS limit now raises #SS(0), while a frame may still wrap cleanly between complete slots.
- `4297d844719e581f3f877d88ae0d2152e932a1b2` — tests that a callback frame with a dword crossing the 16-bit SS limit fails atomically: no stack bytes, ESP or stack-word bookkeeping are committed.

The 32-bit stack pointer now wraps like a 32-bit register; subsequent segment-limit/memory access checks decide whether the resulting access is valid. For 16-bit SS, SP wraps while each individual stack operand/frame slot must still fit inside the segment limit.

These are source-level tests, not executed tests. Keep the progress ledger at 54/86 (63%) until local verification. No CI; `main` untouched.

Latest code head before this handoff append: `4297d844719e581f3f877d88ae0d2152e932a1b2`.


## TSS selector and stack fault coverage — 2026-12-23

- `37808851afebc641b79ef0a443bd683ed56b3efb` — adds a privilege-transition test for a non-present TSS-provided SS0 descriptor. Expected result is #SS(selector), with ring-3 CS/SS/EIP/ESP and destination stack bytes unchanged.

The TSS stack-switch tests now cover invalid/null SS0 (#TS(0)), mismatched SS0 RPL (#TS(selector)), non-present SS0 (#SS(selector)), TSS limit (#TS(TR selector)), and successful ring-3 to ring-0 transitions including 16-bit ring-0 SS stack wrap/IRET roundtrip. Tests are committed but unexecuted.

Latest code head before this handoff append: `37808851afebc641b79ef0a443bd683ed56b3efb`. Progress remains 54/86 (63%) pending local verification. No CI; `main` untouched.


## CPU profile hardening and reference-vector corpus expansion — 2026-12-23

Latest source/documentation continuation:

- `38d8a00336c23a07899df13ebc14d96556dc3495` — limits CR4 to the one currently implemented feature, PSE. PAE retains its explicit unsupported #GP path; VME/PVI/TSD/DE/MCE/PGE/OSFXSR and reserved bits now fail with #GP(0) rather than being silently accepted. Added a test covering unimplemented and reserved bits and checking CR4 remains unchanged.
- `06e2f7247f22566d6dda3d61d5844dda4c315528` — hardens the differential vector byte decoder against non-ASCII and odd-length hex before byte slicing; changes expected ESP calculation to architectural 32-bit wrapping; adds a malformed non-ASCII input test.
- `7b863f80e1255e98817685da4be5431d85da3982` and `390fd002a27410dcad8bb7dfcae11f5c309ac342` — expand the independent x86 arithmetic fixture from four to nine vectors and add an explicit initial EFLAGS column. This allows INC/DEC tests to verify that CF is preserved from a set initial CF rather than assuming a default flag state.
- `2d3db6cbc2b7f38c62fcfb0cd4dcc204b8e1f5de` — updates the x86 vector unit-test parser to require the ten-column schema and load the initial EFLAGS field before execution.
- `af5bb68ba99a4816b3e849b95b85feeaa831478e` — records the initial EFLAGS vector input in the x86 reference test runner and compares the expected EAX/EIP/flag mask against the resulting guest state.
- `20eb2f99969df244a636e438ccc0c6d7c75cdd5a` — documents the paging feature profile, exact reproducible `diff-run` command, fixture counts/provenance, and independent emulator-validation gap in `runtime/README.md`.

### Current reproducible CPU fixtures

- `runtime/tests/reference_vectors.tsv`: 13 rows, 26 fields per row, hand-derived state/fault expectations; executable via the `diff-run` CLI.
- `runtime/tests/x86_reference_vectors.tsv`: 9 rows, 10 fields per row, explicit initial EFLAGS; consumed by a CPU unit test.
- Both fixtures are deterministic and version-controlled, but their expected values are manual architectural vectors, not captured outputs from QEMU/Bochs. Do not describe them as an independent emulator differential pass.

### Paging/CR4 profile

- 32-bit non-PAE, 4 KiB paging; PDE/PTE presence, U/S, R/W, CR0.WP, A/D bits and reserved-bit validation.
- CR4.PSE is the only implemented CR4 feature bit; PAE, other feature bits and reserved bits fail closed with #GP(0).
- No TLB; INVLPG remains a no-op because translations are not cached.
- Page-fault error-code/CR2 paths and cross-page atomic writes have source-level tests.

### Verification state and next implementation sequence

No Rust toolchain was available to this session. Do not claim the new tests pass or that rustfmt/build/release/diff-run was executed. Historical CI recorded in README predates this branch state. No CI was triggered; `main` remains untouched.

Next, audit and implement the hardware task-switch path in bounded slices: first centralize 16-/32-bit TSS descriptor parsing and task-gate decoding; then implement a validated task-state image read/write transaction; only then wire CALL/JMP/interrupt task gates and NT IRET with busy/backlink/CR3/TS semantics. Keep task-switching separate from the already implemented privilege-stack switch using ESPn/SSn. Add tests for invalid TSS descriptors, task-gate DPL/presence, busy-state transitions, and failure atomicity before counting any architectural milestone.

Latest code branch head before this handoff append: `af5bb68ba99a4816b3e849b95b85feeaa831478e` on `runtime/v0-bootstrap`. Progress remains 54/86 (63%) until local verification and tracked milestone completion. No CI; `main` untouched.


## Task-gate descriptor groundwork and differential fixture correction — 2026-12-23

Latest implementation slices:

- `6a1d969434bf0d093409b48e058060fce2968b27` — adds `runtime/src/task.rs` with typed task-gate descriptor decoding and 16-/32-bit available/busy TSS descriptor classification.
- `a72032f2e8b6b0e14af9ea4c10a80de2a0218988` — registers the task descriptor module.
- `12035c1b165acf59667faf7e55a45ff3fd640e50` — reuses the shared TSS descriptor classifier in LTR and validates IDT task-gate reserved fields, S/type, software-INT DPL, gate presence, GDT-only TSS selector, target descriptor type and presence. A valid task gate currently stops at an explicit unsupported hardware-task-switch boundary; it does not pretend to switch tasks.
- `d8c880d8d3966ff2dc384306a03e8f6629adab6d` — tests valid task-gate decode/boundary, malformed reserved fields, absent task gate, busy target TSS, non-present target TSS, and software task-gate DPL rejection.
- `60aa4bef73e3af29a531c4b3bd544c5b4eedc849` — documents the task-gate boundary and remaining hardware task-switch work in `runtime/README.md`.

CPU profile and reference fixture hardening:
- `38d8a00336c23a07899df13ebc14d96556dc3495` — only CR4.PSE is accepted by this runtime profile; unimplemented/reserved CR4 bits raise #GP(0).
- `06e2f7247f22566d6dda3d61d5844dda4c315528` — reject non-ASCII/odd-length reference instruction hex before slicing and use 32-bit wrapping ESP expectations in the differential runner.
- `7b863f80e1255e98817685da4be5431d85da3982`, `390fd002a27410dcad8bb7dfcae11f5c309ac342`, and `af5bb68ba99a4816b3e849b95b85feeaa831478e` — expand the x86 reference vectors to nine cases and make initial EFLAGS explicit in the fixture and runner. This fixes the earlier false carry-preservation expectation: INC/DEC now start with CF=1 in their vectors.
- `2d3db6cbc2b7f38c62fcfb0cd4dcc204b8e1f5de` — validates the x86 fixture's ten-column schema and instruction-byte encoding.
- `20eb2f99969df244a636e438ccc0c6d7c75cdd5a` — documents paging and vector-runner scope in the runtime README.

### Task-switch status

Task-gate parsing and TSS descriptor classification are groundwork only. The runtime still does not save the outgoing task image, load the incoming 32-bit TSS state, update CR3, validate/load the incoming LDTR and segment registers, set CR0.TS/NT, update backlink/busy bits, or implement task return through IRET. Valid task-gate entry currently returns a host-side unsupported-boundary error. Next slice should define and test the exact 104-byte 32-bit TSS state image layout, then add atomic read/validate/save/load helpers before connecting CALL/JMP/interrupt task gates and NT IRET.

### Current verification and counts

- `reference_vectors.tsv`: 13 rows, 26 fields each.
- `x86_reference_vectors.tsv`: 9 rows, 10 fields each, explicit initial EFLAGS.
- New tests have not been run. No rustfmt, cargo test, cargo build, release build, or external emulator comparison is claimed.
- `main` untouched; no CI triggered. Keep progress at 54/86 (63%) pending local verification and milestone completion.

Latest code branch head before this handoff append: `d8c880d8d3966ff2dc384306a03e8f6629adab6d` on `runtime/v0-bootstrap`.


## 32-bit TSS image model foundation — 2026-12-23

- `6a1d969434bf0d093409b48e058060fce2968b27` adds the task descriptor module; `a72032f2e8b6b0e14af9ea4c10a80de2a0218988` registers it.
- `12035c1b165acf59667faf7e55a45ff3fd640e50` shares the TSS descriptor classifier with LTR and validates task-gate descriptors/targets before stopping at the explicit not-yet-implemented task-switch boundary.
- `d8c880d8d3966ff2dc384306a03e8f6629adab6d` covers task-gate decoding, reserved bytes, gate DPL/presence and TSS available/busy/presence checks.
- `1db208c911a50f3eaeee746ab9d9bdd4bcda5652` adds the raw 104-byte 32-bit TSS image model. It retains reserved bytes verbatim, offers checked little-endian field access, and reads/writes ESPn/SSn at the architectural offsets. Tests cover field round-trips, reserved-byte preservation, ring stack offsets and truncated/out-of-range access.
- `8a7527821e298cde3628b1632f3d6ac692769a4b` moves the TSS image byte count to a module constant to avoid relying on an associated const in the struct field type.

The TSS image model is currently a tested data-layout foundation, not yet wired into task switching. The active privilege-stack path still reads ESPn/SSn directly from the active TSS because it is valid to use a TSS whose limit only covers the requested ring-stack fields; do not force a full 104-byte read for ordinary privilege stack switching.

Latest source-level audit at this checkpoint:
- `runtime/src/cpu.rs`: 13,226 lines, 222 test functions.
- `runtime/src/task.rs`: 239 lines, 7 test functions.
- Direct `self.method(...)` name scan: no unresolved method names.
- The 13-row/26-field main vector corpus and 9-row/10-field x86 arithmetic corpus remain unchanged.
- No tests/build/format run is claimed; no local compiler or CI was available. Keep tracked progress at 54/86 (63%) until local verification and milestone completion.

Next task-switch slice: use the raw TSS image model to implement a supervisor-checked, limit-checked TSS read/write transaction and a separate preflighted current-task save operation. Do not yet mutate TR, CR3, busy bits, backlink, NT, or segment caches until all target-state validation has succeeded. Then add task-gate entry for available 32-bit TSS and only after that implement task return via NT IRET. `main` untouched; no CI.

Latest code branch head before this handoff append: `8a7527821e298cde3628b1632f3d6ac692769a4b` on `runtime/v0-bootstrap`.


## 32-bit TSS image read and current-task save transaction — 2026-12-23

- `85db718010e7a47729543bad26fd8fd49925d307` — adds `Cpu::read_task_state32`, `write_task_state32`, and `save_current_task_state32`. The helpers validate 32-bit TSS kind/presence, require the full 104-byte image to fit the descriptor limit, check base+size overflow, and use supervisor paging-aware linear access. Writes use the existing multi-page preflight path so a later-page fault cannot partially overwrite the first page. Current-task save updates CR3, EIP, EFLAGS, general registers, ESP/EBP/ESI/EDI, segment selectors and LDTR while retaining reserved TSS bytes.
- The same commit adds tests for register/selector save offsets, reserved-byte preservation, too-short TSS #TS, and cross-page write failure atomicity/#PF CR2.
- `8ac68f3042d179a81d20ed34bcc33607526f63f4` — updates README to distinguish the new current-task save groundwork from the still-missing incoming task restore and actual switch.

Important: these helpers are not yet called by task-gate entry or IRET. They do not mutate TR, busy bits, backlink, CR3, NT, TS, or segment caches as a switch operation. `save_current_task_state32` writes the outgoing TSS only; incoming task validation/load and the final atomic task-switch commit are the next required work.

Latest code branch head before this handoff append: `85db718010e7a47729543bad26fd8fd49925d307` on `runtime/v0-bootstrap` (README-only follow-up `8ac68f3042d179a81d20ed34bcc33607526f63f4` follows). New tests remain unexecuted; no CI, `main` untouched, and tracked progress remains 54/86 (63%).


## Corrected source audit after TSS save helper — 2026-12-23

The prior section's source line/test counts were captured before the TSS read/save implementation. Current checkpoint:

- `runtime/src/cpu.rs`: 13,445 lines, 225 test functions.
- `runtime/src/task.rs`: 239 lines, 7 test functions.
- Combined CPU/task unit-test declarations: 232.
- Direct `self.method(...)` scan, including generic method definitions: no unresolved names.
- The latest source now has current-task TSS read/save helpers and the cross-page preflight test. These are still unexecuted.
- Branch HEAD at this audit: `6ffd9db39cd84938a90724a9154e18a692b09478` (`runtime/v0-bootstrap`).

Do not treat static scans as a Rust compiler. Next required work remains incoming task-state validation/restore, transactional busy/backlink/TR/CR3/NT/TS commit, task-gate task switch, and NT IRET. No CI; `main` untouched; progress remains 54/86 (63%) until local verification.


## Remote continuation audit — 2026-12-23

The active branch and current task-switch source were reopened through the repository connector.

### Source confirmed

- `runtime/src/task.rs` contains the typed task-gate descriptor decoder, available/busy 16-/32-bit TSS descriptor classifier, and raw 104-byte `TaskState32` image.
- The raw TSS image preserves reserved bytes and supports checked little-endian field access plus ESPn/SSn accessors.
- `runtime/src/cpu.rs` imports the task types and contains `read_task_state32`, `write_task_state32`, and `save_current_task_state32` paths, plus tests for outgoing-state offsets, reserved-byte preservation, short TSS limits, and cross-page write preflight.
- The outgoing save helper is still not a complete task switch. The source-level handoff still identifies incoming task-state validation/restore, task-register/CR3/segment-cache transitions, busy/backlink/NT/TS semantics, task-gate entry and NT IRET as missing.

### Important distinction

The latest task-switch additions remain source-level work. No new `cargo fmt`, `cargo test`, `cargo build`, release build, `diff-run`, external-emulator comparison, or retail boot result was produced by this remote audit. Do not upgrade the 54/86 (63%) tracked progress figure on the basis of reading source or counting tests.

### Next implementation sequence

1. Extend the 32-bit TSS image model with a typed incoming task snapshot using the architectural offsets: backlink 0x00, CR3 0x1c, EIP 0x20, EFLAGS 0x24, general registers 0x28..0x44, ES/CS/SS/DS/FS/GS 0x48..0x5c, and LDTR 0x60. Validate reserved selector bits and required image/descriptor bounds before exposing a staged snapshot.
2. Add descriptor-table resolution and privilege/presence/type validation for the incoming LDTR and segment selectors. Keep descriptor reads supervisor-checked and paging-aware; preserve any more-specific #PF instead of replacing it with #TS/#GP.
3. Build a no-mutation task-switch plan. It must preflight the outgoing TSS save, incoming TSS read, descriptor access-byte writes, backlink write (CALL/interrupt only), and all memory writes before committing any architectural state.
4. Encode the distinct task-switch reasons: CALL/task gate and interrupt task gate set the incoming backlink and preserve the outgoing busy state; JMP clears the outgoing busy bit and does not set backlink; IRET follows the NT backlink path and clears the outgoing busy bit. Validate the exact 386 busy-bit and NT/TS/CR3 rules against the pinned architecture reference before implementation.
5. Commit memory and CPU state only after all validation succeeds. Add failure-atomicity tests for each later-stage fault, busy/present transitions, invalid selector/type/limit cases, and successful CALL/JMP/interrupt/IRET round trips.
6. Wire the transaction into task-gate delivery first, then far CALL/JMP task selectors, then NT IRET. Keep ordinary privilege-stack switching separate.
7. Only count the milestone after rustfmt, all-target tests, release build, deterministic reference vectors, and (where relevant) a retail/runtime probe have actually run. Do not trigger CI before 2027-01-01; keep commit messages ending in `[skip ci]`.

### Environment note

This was a repository/source audit only. No local checkout, Rust execution environment, or live retail trace was available to this session. Preserve the user's local files, stashes, and branch state; never touch `main`, retail binaries/assets, or the Wine prefix.


## Incoming 32-bit task-state and selector-validation groundwork — 2026-12-23

Continued on `runtime/v0-bootstrap` from the prior remote handoff. The following source slices were added:

- `3a36622` — adds `IncomingTaskState32`, decoding the architectural 104-byte TSS fields: backlink, CR3, EIP/EFLAGS, all general registers, ES/CS/SS/DS/FS/GS, LDTR, debug-trap bit, and I/O-map base. It rejects unaligned CR3 and a non-null LDTR selector with TI=1. Adds field-offset, reserved selector, and null-LDTR tests.
- `4bf29c6` — adds `Cpu::read_incoming_task_state32`, which reads an available 32-bit TSS and decodes the staged snapshot without mutating CPU registers/TR/CR3.
- `3764820` — adds descriptor resolution against the incoming LDT and source-level validation for incoming LDTR, CS and SS. This helper stages segment caches; it does not install them or switch tasks.
- `80603da`, `d697648`, `1b01cee`, and `e9b1ef1` — add tests and correct task-switch-specific #TS/#NP/#SS/#GP distinctions, including incoming LDT, CS, SS, data-selector and page-fault preservation cases.
- `ad65a7b` — adds `TaskSwitchReason` and explicit 80386 BUSY/NT/backlink effects for JMP, CALL, interrupt/exception task gates, and NT IRET.
- `84bce1e` — corrects an already-busy incoming 32-bit TSS to #GP rather than #TS.

Documentation follow-up:
- `a90b1e4` updates `runtime/README.md` with the new groundwork and the architectural phase boundary.

### Important architecture correction

The earlier remote plan's “preflight every validation and roll back the entire switch atomically” model was too strong and is not faithful to the 80386. Intel's 80386 Programmer's Reference Manual, Chapter 7, §7.5 and Table 7-1, specifies that the processor validates the incoming TSS descriptor, saves the outgoing task, loads TR/marks the incoming TSS busy/sets TS (and writes backlink plus NT for CALL/interrupt), then loads the incoming task state. Selector-validation faults after that point are delivered in the incoming task context. Chapter 9, §9.8.10 confirms the boundary: once the incoming TSS is verified, TR is updated and CALL/interrupt backlink is set; later failures belong to the new task.

Task selector fault details now reflected in the source helper:
- Invalid incoming LDT selector or absent LDT descriptor: #TS.
- Invalid CS selector/type/table bounds or CS DPL mismatch: #TS; non-present CS: #NP.
- Invalid SS selector/type/table bounds: #GP; SS DPL mismatch or non-present SS: #SS; SS RPL mismatch: #GP.
- Invalid DS/ES/FS/GS selector/type/table bounds, unreadable segment, or privilege mismatch: #GP; non-present data segment: #NP.
- Incoming busy TSS: #GP; absent incoming TSS: #NP; TSS image limit/invalid state: #TS.

### Current source boundary

The incoming snapshot reader and selector validator are not yet connected to task-gate delivery. The selector validator is deliberately a post-commit phase helper, but no task-switch commit currently calls it. The existing task-gate path still stops at the explicit unsupported boundary. The reason/effect model is likewise not wired to descriptor mutations.

Still missing:
1. A task-switch phase/state structure that separates outgoing-context prechecks from the architectural switch commit and incoming-context state/selector loading.
2. CALL/JMP/interrupt/IRET-specific busy-bit, backlink, NT and TR/TS transitions, with correct partial-commit behavior and error context.
3. CR3 loading and page-translation state transition.
4. Installation of incoming GPR/EIP/EFLAGS/LDTR/CS/SS/DS/ES/FS/GS caches, including correct ordering and fault delivery.
5. Task-gate entry wiring, far CALL/JMP to TSS/task gate, and NT IRET backlink return.
6. Failure/partial-commit tests for every architectural phase boundary, plus successful switch/return round trips.

### Verification status

No local `cargo fmt`, `cargo test --all-targets`, `cargo build --release`, reference-vector run, QEMU/Bochs comparison, or retail boot was executed. These are source additions and source-level tests only. Do not claim they compile or pass. Keep progress at **54/86 (63%)** until local verification and the tracked milestone criteria are satisfied.

Latest source/doc commits at this checkpoint:
- Runtime source latest: `84bce1eb8f3058df4bd5cfc119e764d46e0d52a3`.
- README follow-up: `a90b1e43f41e3613588171ea0f4cc04e10af4477`.
- Handoff is being updated after these changes; verify branch head before continuing.

Keep all prior guardrails: only `runtime/v0-bootstrap`; never touch `main`; do not reset/rebase/force-push or discard local work; no CI before 2027-01-01; every commit message ends with `[skip ci]`; retail executable/assets, saves, and Wine prefix remain read-only.


## Outgoing TSS save staging — 2026-12-23

Additional runtime source slice:
- `3640d74` — extracts `Cpu::stage_current_task_state32(mapped, saved_eip)`. It reads the current busy 32-bit TSS, creates a staged image with current CR3/EFLAGS/GPR/segment selectors and the caller-supplied post-instruction EIP, and returns the descriptor plus image without writing the TSS. `save_current_task_state32` now delegates to this staging helper and commits through the existing paging-aware cross-page write-preflight path.
- A source-level test checks the supplied return EIP, preserved current CPU EIP, register values, and no TSS write during staging.
- `0f9017c` corrects the task module's test-module boundary so the incoming-state and task-effect tests remain inside `#[cfg(test)] mod tests`.
- `5a5a172` documents the staged outgoing-save helper in `runtime/README.md`.

This provides the outgoing-state staging primitive needed by a future switch phase machine. It does not yet model the architectural commit boundary, descriptor access-byte updates, incoming TSS load, TR/CR3/TS/NT changes, or segment-cache installation.

### Latest verified repository reads

- `runtime/src/cpu.rs` contains the outgoing staging helper, incoming TSS decoder wrapper, and incoming segment validation helpers.
- `runtime/src/task.rs` contains the 104-byte TSS snapshot decoder and the pure JMP/CALL/interrupt/IRET BUSY/NT/backlink effect model.
- `runtime/README.md` describes these as unintegrated groundwork.
- Branch remains `runtime/v0-bootstrap`; do not infer compilation or test success from a successful GitHub file read.

### Next concrete implementation

Build the task-switch state machine in architectural phases, not as a globally rollbackable transaction:

1. **Outgoing-context prechecks:** validate the switch mechanism and target TSS descriptor (GDT-only, available 32-bit TSS for JMP/CALL/task gate/interrupt; busy target is #GP; absent target is #NP; limit under 103 is #TS). For NT IRET, resolve the backlink and require a busy 32-bit TSS.
2. **Outgoing save:** stage current TSS with the caller-provided return EIP, then write the saved outgoing TSS image.
3. **Architectural switch commit:** apply reason-specific old/new busy bits; set new TR and CR0.TS; for CALL/interrupt, write incoming TSS backlink and set incoming NT semantics. Respect the 80386's partial-commit boundary.
4. **Incoming state load:** load the incoming TSS image under the correct new-task fault context; update CR3 and general state; load LDTR and then validate/install segment caches. A page fault while reading/validating incoming task structures must be attributed to the new task when required by the 80386 sequencing.
5. **Return path:** implement NT IRET from current TSS backlink, clear current busy and current NT, preserve target busy/backlink, and restore the prior task.
6. Wire IDT task-gate delivery first, then far CALL/JMP task selectors, then NT IRET. Add phase-boundary tests for partial state changes and error context, not just success-path round trips.

Do not wire the existing post-commit selector validator before the commit phase; its #TS/#NP/#SS/#GP outcomes are intended to be raised in the incoming task context. The earlier all-or-nothing preflight plan was superseded by the architecture correction section above.

No tests, rustfmt, build, release build, diff vectors, external emulator run, or retail boot were executed. Progress remains **54/86 (63%)**. No CI before 2027-01-01; preserve all branch/local-work/retail-data guardrails.


## Task-switch outgoing phase and linkage helpers — 2026-12-23

Further source implementation on `runtime/v0-bootstrap`:

- `e9e28a8` — adds `TaskSwitchPlan32` and `prepare_task_switch32`. It validates the target GDT selector, presence, available-vs-busy state according to switch reason, 32-bit TSS type, 104-byte limit, and base+size overflow. It stages the outgoing task using the caller-supplied return EIP without reading the incoming TSS or changing architectural state. Incoming TSS reads remain deferred until after the commit boundary because faults there belong to the incoming task.
- `a11ca35` — adds `commit_outgoing_task_state32`, which writes the staged outgoing TSS through the existing paging-aware multi-region preflight path.
- `b0bfeb2` — adds `update_tss_descriptor_busy_state`, validating GDT TSS descriptors and changing only the available/busy type nibble while preserving descriptor flags and other access bits.
- `5c60e25` — adds reason-driven busy-state commits: CALL/interrupt set incoming busy and retain outgoing busy; JMP sets incoming busy and clears outgoing busy; IRET retains incoming busy and clears outgoing busy.
- `5af15f2` — adds the CALL/interrupt incoming-TSS backlink write and an incoming EFLAGS NT transform (set for CALL/interrupt, clear for JMP, preserve for IRET).
- `8629592` — corrects the backlink test to read its two bytes through the existing guest-memory slice API.
- `845579e` — documents these source helpers in `runtime/README.md`.

### Current implementation boundary

These are individually callable phase helpers, not an orchestrated switch:
- `prepare_task_switch32` validates target metadata and stages outgoing state.
- `commit_outgoing_task_state32` saves outgoing registers/EIP.
- `commit_task_switch_busy_states` updates the relevant descriptor busy bits.
- `commit_task_switch_backlink` writes backlink for CALL/interrupt only.
- `incoming_task_eflags` computes the reason-specific incoming NT flag.

The task-gate branch still returns the explicit unsupported-boundary error. The helpers do not yet update TR, CR0.TS, CR3, incoming GPR/EIP/EFLAGS, LDTR/segment caches, nor handle NT IRET. The separate helper calls are not yet sequenced, and failure behavior between those calls has not been tested as an integrated architectural path. Do not describe task switching as implemented.

### Next implementation sequence

1. Add a single phase coordinator that consumes `TaskSwitchPlan32` and sequences outgoing save, backlink/busy updates, TR/TS transition, incoming TSS read, CR3 and register restore, then LDTR/segment-cache load. Preserve the 80386 partial-commit boundary; do not roll back the outgoing save or descriptor changes when a later incoming-task selector check faults.
2. Resolve incoming TSS-read page-fault context carefully: incoming TSS structure faults occur after the switch is committed and must be delivered as incoming-task faults. The TSS image must be read before its CR3 field can be installed, so retain the architectural old/new address-space ordering from the 80386 reference.
3. Load incoming visible selector values before descriptor validity checks as the hardware does, then install hidden caches in the documented order. Ensure #TS/#NP/#SS/#GP error codes use the exact selector and context.
4. Update TR selector/base/limit and CR0.TS at the documented switch point; load CR3 and guest registers only at their architectural stage. Ensure 16-bit CS/SS behavior is not silently flattened.
5. Implement NT IRET by reading the backlink from the current TSS, requiring a busy backlink TSS, restoring it, clearing the current task's busy/NT state, and preserving the target task's busy/backlink state.
6. Wire task-gate delivery first, then far CALL/JMP to task descriptors/task gates, then NT IRET. Add integration tests for CALL/JMP/interrupt/IRET and injected failures at every phase boundary.

### Verification and safety

No local Rust formatting, compile, unit test, release build, diff-vector run, external QEMU/Bochs differential run, or retail probe was executed. All added tests are source-only. Keep progress at **54/86 (63%)** pending actual local verification and milestone criteria. CI remains prohibited until 2027-01-01. Do not modify `main`, discard user work, touch retail data/saves, or modify the Wine prefix.


## Integrated 32-bit task switching — source implementation complete for first pass, verification pending — 2026-12-23

The earlier task-switch groundwork has now been wired into the runtime source on `runtime/v0-bootstrap`.

### Implemented paths

- **IDT task gates:** task-gate delivery validates the gate and target GDT TSS descriptor, prepares and saves the outgoing task, applies reason-specific busy transitions, updates TR and CR0.TS, writes the backlink, loads the incoming task, and pushes a supplied exception error code onto the new task's stack.
- **Far immediate CALL/JMP:** `9A` and `EA` now attempt direct TSS/task-gate transfers before the ordinary code-segment path. CALL uses nested-task semantics; JMP does not set backlink/NT and clears the outgoing busy bit.
- **Far indirect CALL/JMP:** `FF /3` and `FF /5` accept memory far pointers and route TSS/task-gate selectors through the same task-switch path. Ordinary non-task far indirect transfers remain unsupported.
- **NT IRET:** `CF` with NT set reads the backlink from the current TSS, resolves and validates a busy 32-bit backlink TSS, saves the outgoing task with NT cleared in its saved EFLAGS, clears the abandoned task's busy bit, restores the backlink task, and preserves the backlink task's busy state and backlink field.
- **Incoming task state:** restores EIP/EFLAGS/GPRs, LDTR and segment selectors/caches; validates CS/SS and data segments against the incoming LDT/GDT; sets descriptor accessed bits; checks incoming EIP against CS limit.
- **Task-switch metadata:** reason-specific BUSY/NT/backlink behavior is modeled for CALL, JMP, interrupt/exception task gates and IRET. CR0.TS is set on each task switch.

### Architectural corrections made during implementation

- The operation is not treated as a single globally rollbackable transaction. Outgoing TSS save and metadata updates occur before incoming state/selector loading; later selector faults are in the incoming task context.
- The 80386 loads the incoming PDBR only when paging is enabled, and after segment-register loading. The code now defers CR3 update until that point. When paging is disabled, the TSS CR3 field is ignored.
- Incoming TSS decode is now a raw state decode; CR3 alignment is checked only when paging is enabled.
- IDT task-gate target errors use the task-gate-specific #TS/#NP distinctions; direct far task transfers retain their #GP/#NP behavior for busy/present targets.
- Incoming segment descriptor accessed bits are set after successful selector validation.
- IRET requires a busy 32-bit backlink TSS; a non-busy backlink is #TS. A busy target for ordinary far CALL/JMP is #GP.

### Current limitations / known precision gap

- Only 32-bit TSS task switches are implemented. 16-bit TSS task switching is not supported.
- The incoming TSS is currently read as one bounded 104-byte image. If a TSS crosses a page boundary and a later page faults, the runtime does not yet reproduce every partial field load that the hardware may have performed.
- TSS debug-trap bit is decoded but does not yet trigger the post-switch #DB.
- The I/O-map base is decoded but I/O permission bitmap enforcement is not implemented.
- Full page-fault/partial-commit behavior still needs a detailed audit at every phase boundary.
- Far indirect `FF /3` and `FF /5` task transfers are source-implemented but have not yet received dedicated execution tests.
- No independent QEMU/Bochs differential validation has been performed.

### Source-level tests added/updated

Coverage now includes:
- Incoming TSS register/selector offset decoding and CR3/PDBR gating.
- Incoming LDTR/CS/SS/data selector fault classes.
- Outgoing TSS staging with caller-supplied return EIP and staged save commit.
- TSS descriptor busy-bit transitions for CALL/JMP/IRET.
- Backlink and NT effects for CALL/JMP/interrupt/IRET.
- IDT task-gate task entry, including exception error-code stack push.
- Far immediate CALL/JMP to available 32-bit TSS descriptors.
- NT IRET round-trip to the backlink task.

**None of these tests has been executed in this session.** No rustfmt, compile, `cargo test --all-targets`, release build, reference-vector run, external emulator comparison, or retail boot is claimed. The latest changes are source-only until the local Rust environment verifies them.

### Latest source/doc checkpoint

This handoff is written directly to the current `runtime/v0-bootstrap` ref. Fetch the branch head before further work; do not rely on a cached SHA. The current file blob hashes from a fresh branch read are:
- `runtime/src/cpu.rs`: `a9aa70c3c16276d321a86ef7b6024831ae8f71c1`.
- `runtime/src/task.rs`: `f30a10aec6a002087453f9505a71b1da99b06a34`.
- `runtime/README.md`: `3f598acc02a78d76bb8437597c62109a132b4298`.

These are blob hashes, not commit IDs. Always fetch the current branch version before editing; do not rely on earlier per-file commit IDs in the chronological notes.

Keep tracked progress at **54/86 (63%)** until local verification and the milestone criteria are met. Do not run CI before 2027-01-01. All existing constraints remain: only `runtime/v0-bootstrap`; never modify `main`; preserve local work/stashes; no reset/rebase/force-push; every commit message ends in `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Task-switch source audit and compile-blocker correction — 2026-12-23

Reopened the current branch handoff, CPU implementation, task model, and runtime README before continuing.

### Source audit findings

- The previous handoff's “first integrated 32-bit task-switch path” description matches the current source wiring: IDT task-gate delivery, far immediate/indirect task selectors, and NT IRET route through the task-switch helpers.
- `commit_task_switch_metadata` sequences outgoing TSS save, BUSY descriptor changes, TR/CR0.TS update, then CALL/interrupt backlink write. Incoming TSS state and selector loading happen after this metadata phase.
- `load_incoming_task_state32` installs incoming GPR/EIP/EFLAGS first, invalidates visible segment caches, validates/loads LDTR and segment caches, then applies CR3 only when paging is enabled. The current page walker has no TLB.
- The task-state reader still fetches the entire 104-byte TSS image in one bounded read. Partial field-by-field TSS-load effects across a page fault are not modeled.
- The code decodes the TSS debug-trap bit and I/O-map base, but task-switch #DB delivery and I/O permission bitmap enforcement remain absent.
- Far indirect `FF /3` and `FF /5` task-switch paths exist in the decoder, but the handoff still identifies a lack of dedicated execution tests for those forms.
- **A definite compile blocker was found:** `TaskSwitchPlan32` had two adjacent derive attributes, one requiring `Copy` even though the struct contains non-`Copy` `TaskState32`. Removed the conflicting derive; the plan now derives `Debug, Clone, PartialEq, Eq`.
- Updated the `task.rs` module header so it no longer incorrectly says that CPU task-switch execution is still forthcoming.

### Commits created during this continuation

- `861092a4aafbb5e3b108d0c038dac4a8c89a9858` — fixes the conflicting `TaskSwitchPlan32` derive.
- `e9f61580b375e8857a2ec1d52b6df76743282697` — clarifies that `task.rs` owns task descriptor/TSS models and pure effects, while execution sequencing lives in `cpu.rs`.

### Verification status

This was a remote source audit and correction only. No local Rust toolchain was available to execute `cargo fmt`, `cargo check`, `cargo test --all-targets`, release build, reference vectors, QEMU/Bochs comparison, or retail boot. The derive correction removes an evident Rust compile error, but it does not establish that the complete branch compiles. Keep tracked progress at **54/86 (63%)** until real local validation.

### Next required work

1. Pull the latest `runtime/v0-bootstrap` fast-forward-only when the local machine is available; preserve the local `runtime/src/main.rs`, `runtime/src/image.rs`, all stashes and uncommitted changes.
2. Run `cargo fmt --check`, `cargo check --all-targets`, `cargo test --all-targets`, `cargo build --release`, then the pinned `diff-run` vectors. Fix every compile/test failure before adding more architecture.
3. Audit task-switch partial-commit/fault context against the 80386 reference, especially faults while reading a cross-page incoming TSS, writing backlink/BUSY state, loading LDTR/segments, and changing CR3.
4. Add execution tests for far indirect `FF /3` and `FF /5`, task-gate error-code delivery, absent/busy targets, CALL/JMP/IRET success and failure phase boundaries, and incoming TSS page-fault context.
5. Implement and test task T-bit #DB delivery and I/O bitmap permission checks only after the base switch path compiles and passes.
6. Do not increase progress until the local verification gates and agreed runtime milestone are genuinely satisfied.

All guardrails remain: only `runtime/v0-bootstrap`; never modify `main`; no reset/rebase/force-push; preserve local changes and stashes; no CI before 2027-01-01; every commit message ends with `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


### Post-audit file fingerprints

Fresh reads after the correction confirm:
- `runtime/src/cpu.rs` blob: `364a010fad3210be08fa41df429b154c8f6b76c8`.
- `runtime/src/task.rs` blob: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `NEXT_CHAT_PROMPT.md` before this fingerprint append: `bbf987d636e676db995f1321fd053e340737df82`.

The older “Latest source/doc checkpoint” hashes in the historical integrated-task-switch section are intentionally retained as historical snapshots; use these newer fingerprints only as the post-audit state, and always fetch current files before another edit.


## Far indirect task-transfer decoder correction — 2026-12-23

A deeper audit found that the previous far-indirect implementation had been placed in the `0F FE/FF` extended-opcode decoder instead of the architectural one-byte `FE/FF` groups. That would not execute retail `FF /3` or `FF /5` instructions correctly, and it incorrectly associated byte INC/DEC and the near indirect group with extended opcodes.

### Changes made

- Moved the existing `FF` group implementation into the top-level one-byte opcode dispatch.
- Added task-switch handling for memory far pointers in `FF /3` (far CALL) and `FF /5` (far JMP), routing task descriptors/task gates through `try_task_switch_selector`.
- Moved byte INC/DEC `FE /0` and `FE /1` to the real one-byte `FE` group.
- Removed the incorrect `0F FE/FF` interpretations; those extended-opcode forms now fail closed as unsupported rather than accidentally executing group-4/group-5 behavior.
- Added `far_indirect_call_and_jump_to_tss_descriptors_switch_tasks`, covering both nested CALL and non-nested JMP, backlink/NT state, BUSY transitions, and saved post-instruction EIP.
- Updated `runtime/README.md` to record the corrected opcode-map boundary.

### Commits

- `3fb378e3a1fe11eed3b7affb09977b36c45cb4c0` — corrects opcode dispatch and adds far-indirect task-switch execution tests.
- `bc4bcb1930b0f613521755e8610492b2668a660d` — documents the corrected opcode map.

### Verification and remaining caution

This was a source-level correction based on the x86 opcode map. The new test has **not** been run; no Rust formatting, compilation, all-target tests, release build, reference vectors, independent emulator comparison, or retail boot is claimed. In particular, inspect the moved `FF` group against existing indirect-call/provider dispatch behavior and compile the resulting match arm locally before treating this correction as validated. Add a regression test that `0F FE` no longer enters the task-transfer path if useful.

Current freshly fetched blob fingerprints at the time of this handoff append:
- `runtime/src/cpu.rs`: `9b46db717e336a6058a618bda8b166821b2df77e`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `921583ebb7273e1cca13beebdcfeadc0fdc759f6`.
- `NEXT_CHAT_PROMPT.md` before this append: `7d5599c10cd0efba54929a832050c795ad9a8f11`.

Tracked progress remains **54/86 (63%)**. Continue only on `runtime/v0-bootstrap`; never modify `main`; preserve local changes/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit message must end in `[skip ci]`; keep retail executable/assets/saves and Wine prefix read-only.


## Ordinary far-indirect code path and post-commit documentation correction — 2026-12-23

Continued the opcode-map audit after moving the FF group into the top-level decoder.

### Additional changes

- `FF /3` and `FF /5` now preserve the ordinary code-segment far CALL/JMP behavior when the selector is a code/data descriptor, rather than treating every non-task selector as unsupported. CALL pushes the old CS and post-instruction EIP; JMP leaves the stack unchanged.
- Added `far_indirect_call_and_jump_to_code_segments_keep_ordinary_semantics` to cover ordinary far CALL/JMP alongside the task-switch execution test.
- Corrected a stale `read_incoming_task_state32` comment that described a “failure-atomic plan.” Incoming TSS reads occur after metadata commit; faults in that phase belong to the incoming task and are deliberately not rolled back.
- Updated README wording to say that far-indirect `FF /3` and `FF /5` cover both ordinary code transfers and TSS/task-gate switches.

### Additional commits

- `f9247e62dd68883124e7171ee38afe78adda766a` — restores ordinary far-indirect code transfers in the FF group.
- `a3fece9b70685e1073a7ccd3fac6db4b05ab3179` — adds ordinary far CALL/JMP regression coverage.
- `3798c92142431c08ec58afac59c318b5c29fc3b3` — corrects the incoming TSS post-commit fault-context comment.
- `8b4b94f5cfd5e63f2e56fa0fdb6f6daa1333b17b` — clarifies README support scope.

### Review notes and validation boundary

The relocated top-level FF group retains its existing /0-/2-/4-/6 handling for INC/DEC, near indirect CALL/JMP, and PUSH, and adds /3-/5 far-pointer handling. The 0F FE/FF extended-opcode map now rejects those forms as unsupported. `FE /0` and `/1` are restored as byte INC/DEC. This was checked by source inspection and commit-diff review only.

No Rust toolchain execution was available: the new task and ordinary-code tests are unrun; no `cargo fmt --check`, `cargo check --all-targets`, `cargo test --all-targets`, release build, reference vectors, QEMU/Bochs comparison, or retail boot is claimed. The ordinary far CALL test's 16-bit operand-size return-address semantics and the full FF group should receive local compiler/test coverage before this is treated as verified.

Fresh blob fingerprints for this checkpoint:
- `runtime/src/cpu.rs`: `8914e3bb5e5dfe9b1d7831c8beaedbfbef371d64`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `89bb8e72c0b5cf2625f67886e6001817bea2e37c`.
- `NEXT_CHAT_PROMPT.md` before this append: `750225cb47e55e39ad9b6e0fbca533dbce4934ba`.

Progress remains **54/86 (63%)**. Keep the branch and environment guardrails unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local changes/stashes; no reset/rebase/force-push; no CI before 2027-01-01; all commit messages end in `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Far-pointer address-size semantics — 2026-12-23

The FF far-pointer path now advances from the offset field to the selector field using the active address size. With 16-bit address-size override, selector-field address calculation wraps at 16 bits; with 32-bit addressing it uses checked 32-bit offset addition.

Added `far_indirect_pointer_selector_wraps_with_16_bit_address_size`, using a far pointer whose selector field wraps from offset `0x10000` to `0x0000`. This is source-only coverage and remains unexecuted.

Commits:
- `db443a530e1fe7677ca0a5b271534c37995a4857` — applies 16-bit effective-address wrapping to the selector field.
- `185b6b74058f2acbab497819215ecf4c7880af31` — adds the address-size wrapping regression test.

Fresh blob fingerprints for this checkpoint:
- `runtime/src/cpu.rs`: `74e1b9bb629ba7fe48f8d9b7b0eb92cf4021a544`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `89bb8e72c0b5cf2625f67886e6001817bea2e37c`.
- `NEXT_CHAT_PROMPT.md` before this append: `8efa96c31b083a17b28ade361caed152d253a5c0`.

Do not infer test success from source presence. The 16-bit address-wrap test, ordinary far-transfer tests, and task-switch tests all require local Rust execution. Progress remains **54/86 (63%)** and all branch/CI/retail-data guardrails remain in force.


## 80386 incoming task-segment fault precedence — 2026-12-23

Rechecked incoming task selector validation against the Intel 80386 Programmer's Reference Manual §7.5, Table 7-1. The architectural test order matters when more than one selector property is invalid:

- Incoming CS: selector/type validity (#TS), then code-segment presence (#NP), then DPL/CPL consistency (#TS).
- Incoming SS: selector/type validity (#GP), then presence (#SS), then DPL=CPL (#SS), then selector RPL=CPL (#GP).
- Incoming data selectors already follow valid/readable checks, then presence (#NP), then privilege checks (#GP).

The previous source checked CS DPL before presence, and SS DPL/RPL before presence. Reordered those checks to match Table 7-1. Added `incoming_task_segment_fault_precedence_checks_presence_before_privilege` to assert #NP for a non-present CS that also has a DPL mismatch, and #SS for a non-present SS that also has DPL/RPL mismatches. Updated README accordingly.

Commit:
- `81d01ddb9bfbae342d84cf681e3e2ab20adc7ced` — fixes the incoming CS/SS fault-check ordering and adds precedence tests.
- `7bff602094e4b2b8164b3bd9a687fb0bee34c8a2` — documents the Table 7-1 ordering.

Reference used: Intel 80386 Programmer's Reference Manual, §7.5 task-switch sequence and Table 7-1. The source's task-switch commit boundary remains: incoming selector errors are delivered in the incoming task context. This correction is based on source/reference inspection; tests are unexecuted.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `bbde9ce8869ab743e3f19cb99a53d66739e15ee6`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `dfc62d8529fb5bb63d9bf149cbe6eb4d1c2c0ef9`.
- `NEXT_CHAT_PROMPT.md` before this append: `8c43ccd8c07910970377051d4acc11e09112a7b5`.

Progress remains **54/86 (63%)**. Do not claim task-switch validation complete until local `cargo fmt --check`, `cargo check --all-targets`, `cargo test --all-targets`, release build, reference vectors, and architectural comparison have run. All existing branch, CI, local-work, and retail-data guardrails remain unchanged.


## Incoming segment-cache partial-load behavior — 2026-12-23

A further incoming-fault-context audit found that `validate_incoming_task_segments` previously staged all hidden segment caches in a local `IncomingTaskSegments` value and installed them only after every selector had validated. That meant a later DS/ES/FS/GS fault could be delivered with the incoming CS/SS hidden caches still invalid, even though those earlier selectors had already passed validation.

Changed the validator to install the incoming LDTR immediately after it validates, then install CS (and update `cs_base`), SS, and each data-segment cache as each descriptor passes its checks. The visible selector values are already copied from the TSS before validation; now successful earlier hidden-cache loads survive a later selector fault. The all-success return value remains available to the caller. Updated the execute-only DS test to assert that already validated CS and SS caches remain loaded when DS faults. README documents this partial-load behavior.

Commits:
- `e3bc20ed9dccc5904b66691372e033802d2d3e9e` — installs validated incoming caches in sequence.
- `df24a247ab712e20f47bd79b2b9afeee086a3dfe` — asserts earlier CS/SS cache loads survive a later DS fault.
- `6e9e42bb5086e3c4ed527e19d611a5257499f240` — documents the partial incoming-cache behavior.

This change is source-level only. It needs tests for faults at each selector stage and actual Rust compilation before acceptance. The exact internal cache side effects at every incoming segment fault remain a high-priority 80386 validation item; the manual Table 7-1 establishes the selector check order, but it does not fully describe every hidden-cache micro-effect. Do not overstate this as hardware-verified.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `7ca91a330286ccd71895916a2217edc88d1a69e2`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `3379b98294126623c227e506086cf7db1adec3e0`.
- `NEXT_CHAT_PROMPT.md` before this append: `3be0d5bd15e2d0ce4ab0df90dc6ef9bd1a47483e`.

Progress remains **54/86 (63%)**. All previous guardrails remain: only `runtime/v0-bootstrap`; never modify `main`; preserve local changes/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit ends in `[skip ci]`; retail executable/assets/saves and Wine prefix stay read-only.


## Incoming selector fault-context follow-through — 2026-12-23

Followed the Table 7-1 fault-order correction with a partial hidden-cache load improvement. `load_incoming_task_state32` already installs incoming visible selector values before validation. `validate_incoming_task_segments` now installs the validated incoming LDTR before CS validation, then installs CS/updates `cs_base`, SS, and each data-segment cache as its own validation succeeds. This prevents a later DS/ES/FS/GS fault from discarding earlier valid CS/SS cache state before the fault is delivered.

The existing successful validator test was renamed to reflect the new behavior. The execute-only DS test now asserts that CS and SS caches remain valid after the later DS #GP. This is a deliberate partial-state model, but the exact hidden-cache micro-effects still require 80386-specific validation; do not treat this as emulator-proven.

Commits:
- `e3bc20ed9dccc5904b66691372e033802d2d3e9e` — sequential incoming cache installation.
- `df24a247ab712e20f47bd79b2b9afeee086a3dfe` — test earlier caches retained after DS fault.
- `6e9e42bb5086e3c4ed527e19d611a5257499f240` — README partial-cache note.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `7ca91a330286ccd71895916a2217edc88d1a69e2`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `3379b98294126623c227e506086cf7db1adec3e0`.
- `NEXT_CHAT_PROMPT.md` before this append: `c7614442ae3664769e8931df664a70f1c662fe5a`.

Next task-switch audit focus: incoming TSS read faults and partial GPR/segment/PDBR loads; current code still reads the full 104-byte TSS as one block before applying incoming registers. Do not claim precise incoming page-fault context until this is resolved and tested. Keep progress **54/86 (63%)**. No local Rust verification has occurred. All branch, CI, local-work and retail-data guardrails remain unchanged.


## Task-switch pre-commit access checks and commit ordering — 2026-12-23

Cross-checked the current implementation against the Intel SDM task-switch pseudocode and the 80386 reference. The integrated coordinator now follows these source-level phases:

1. Stage and save the outgoing TSS using the post-instruction EIP.
2. Check incoming 32-bit TSS readability by probing the CR3 field byte (offset 28) and the last byte of the 104-byte dynamic image (offset 103). A page fault here leaves the outgoing TSS save visible but does not change BUSY state, TR, or CR0.TS.
3. Preflight the GDT access-byte write for the incoming TSS when its BUSY bit must be set, and for the outgoing TSS when its BUSY bit must be cleared.
4. Write the CALL/interrupt backlink before the TR/BUSY commit point.
5. Set incoming BUSY as required, install TR and CR0.TS, then clear outgoing BUSY for JMP/IRET as required.
6. Load incoming TSS state and validate incoming LDTR/segment selectors in the new task context.

Added `check_incoming_task_tss_readability32` and descriptor writeability preflight. Split incoming/outgoing BUSY commits so the execution coordinator can preserve the above order; the combined helper remains for focused unit tests. Added two fault-boundary tests:
- `incoming_tss_page_fault_occurs_after_outgoing_save_but_before_switch_commit`: incoming TSS crosses a page boundary whose second page is absent; verifies #PF, saved outgoing EIP/GPR, and unchanged TR/TS.
- `incoming_tss_descriptor_write_fault_precedes_backlink_and_tr_commit`: incoming descriptor page is supervisor read-only with CR0.WP set; verifies #PF before backlink, BUSY updates, and TR/TS, while the outgoing TSS save remains visible.

Commits:
- `24b7b4479d426a8d3f812c7dbcab2cc232038d19` — adds incoming TSS readability probe.
- `c5339592c04231b7684dfd4d9bcd1a8e27f6aa51` — updates direct preparation tests to map their incoming TSS images.
- `645dc3377d3b3f7acb68018fbb133e65df6ea017` — places readability check after outgoing save and before metadata commit.
- `c2282df8cf6cc88d6e79d3ed4ceae85a4b990dd4` — exercises the TSS readability page-fault boundary.
- `175c0ba7dea2f4c31e14d426b8e0cb89950ac096` — moves CALL/interrupt backlink write before TR commit.
- `c24a4fea9ad5249a1abd1eb1aecb17db33efbcbf` — preflights descriptor writeability and orders incoming/outgoing BUSY commits around TR.
- `af10966f196c54b306f95e1de371d711d48a1dd1` — adds descriptor-write page-fault boundary test.
- `69450b835ea8655dba718dbdb5a175326143cbbe` — fixes the readability-probe phase comment.
- `28be7ccadefcc9c6415a6057b7f5906d56fefe42` — documents the phase ordering in README.

References reviewed: Intel SDM `Task_Switch`, `Check_TSS_Readability`, and `Check_Task_Descriptor_Writeability`; Intel 80386 Programmer's Reference Manual §7.5. The Intel pseudocode places `Check_TSS_Readability` after `Store_Old_TSS`, performs descriptor writeability checks before the linkage/commit sequence, writes the backlink before loading TR, then performs BUSY/TR/TS updates. The tests and code remain source-only and unexecuted. Review the exact legacy 80386 vs modern Intel pseudocode compatibility and any paging-model differences before treating the implementation as hardware-accurate.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `5d07cb9b4ad99196b61581c289c445e9477efead`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `99af446aaac59bc2f95367af6ca82dd13e2e44af`.
- `NEXT_CHAT_PROMPT.md` before this append: `65e99a07ba1b990f7040bdd2c771e27e01253dc8`.

Progress remains **54/86 (63%)**. No Rust toolchain was available, so none of the new tests, formatting, compile, release, vectors, or emulator comparisons are verified. Keep all existing guardrails: only `runtime/v0-bootstrap`; never touch `main`; preserve local changes/stashes; no reset/rebase/force-push; no CI before 2027-01-01; all commits end in `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Incoming TSS task-debug trap (#DB) — 2026-12-23

Implemented the 32-bit TSS T-bit behavior at the execution boundary:

- `Cpu` now tracks a pending task-switch debug trap.
- After a successful incoming TSS load, a set TSS.T bit schedules #DB rather than synchronously delivering it from the middle of task-state loading.
- The next instruction-step entry consumes the pending event and delivers vector 1 before executing the new task's first instruction.
- For task-gate delivery with an exception error code, the existing path pushes that code onto the incoming task stack before the pending #DB is delivered.
- Added `incoming_tss_debug_trap_is_delivered_after_task_gate_error_code_push`, which asserts the incoming task is loaded, the task-gate error code is pushed, then #DB enters the configured handler with the original error code still below the debug frame.
- README now lists full DR6/DR7 debug-register semantics as unsupported rather than claiming TSS T-bit delivery itself is absent.

Commits:
- `6231fe1942f0aa501d25cf00f40cbe8875115542` — schedules and delivers the incoming TSS T-bit debug trap.
- `93f25d230888297efa992449afde6932c849892a` — adds task-gate error-code/#DB ordering coverage.
- `b2d78ee71bfecbdc114138513a985e9c75b36fc7` — documents the implemented T-bit behavior and remaining DR6/DR7 gap.

This is still source-only and unverified. The test does not validate DR6.BT visibility, DR7 local-breakpoint clearing, task debug-trap interactions with nested #DB task gates, or exact exception-priority corner cases. Do not claim complete debug-register support.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `445a6643d43cdfdf09a56038c6b5139562e6025c`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `6276073d6ec719959f3ecb173be32f56113bbc8b`.
- `NEXT_CHAT_PROMPT.md` before this append: `42ec95a92f7db8fbae51129f52217856b7027d90`.

Progress remains **54/86 (63%)**; no tests, formatting, compilation, release build, vector run, or emulator comparison has been executed. Continue on `runtime/v0-bootstrap` only. Preserve all local work and stashes; never touch `main`; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends with `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## DR6/DR7 task-switch state and MOV DR support — 2026-12-23

Extended the task-switch debug-trap work with a minimal debug-register model:

- Added CPU debug-register storage with reset defaults for DR6 (`0xffff0ff0`) and DR7 (`0x400`).
- Added CPL0 register-direct `0F 21` / `0F 23` MOV DR handlers. DR0-DR3, DR6 and DR7 are readable/writable; DR4/DR5 alias DR6/DR7 when CR4.DE is clear and #UD when CR4.DE is set. Memory-form MOV DR raises #UD; nonzero CPL raises #GP(0).
- DR6 writes force reserved-one bits while preserving writable status bits; DR7 writes force bit 10 to one.
- Every task switch clears DR7 local enable bits L0-L3 and LE (`0x155` mask), retaining global enables and other bits.
- A TSS.T task-switch trap sets DR6.BT (bit 15) and queues #DB for the next instruction-step boundary.
- Added tests for MOV DR6/DR7 round trips, task-switch DR7 local-enable clearing, DR6.BT setting, and #DB delivery after task-gate error-code push.

Commits:
- `337ac76f626f8b9217da49c2bfc4eed2b60b8242` — adds DR6/DR7 state, MOV DR support, DR7 task-switch clearing and DR6.BT setting.
- `b627aa4c8572ad171d0dfc0451b69eefbd3d31c9` — extends the MOV DR regression test to DR7.
- `061b705383a1c4d4af41948b8016fc24bd4b77db` — asserts DR7 local-enable clearing and DR6.BT.
- `dc3947a1629433862d2c89f786ca25c8f9a8ea44` — stages DR reads before GPR writes to avoid overlapping mutable/immutable borrows.
- `5972558595676e0d50d2782b58aadbb494e3f1c1` — documents the implemented subset and remaining debug-register gaps.

Remaining debug gaps: DR0-DR3 hardware breakpoint matching, full DR6/DR7 reserved-bit and write semantics across CPU generations, and precise nested debug-event priority. This does not constitute complete debug support. All new code/tests remain uncompiled and unexecuted.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `7fae70694a499576b49fd29abb78a41740da1fde`.
- `runtime/src/task.rs`: `72f7f57dae8b8d233ce5c0be960239a5de018a80`.
- `runtime/README.md`: `70bef63a923879b9a88e6d73b3f9eb3f2bfc6640`.
- `NEXT_CHAT_PROMPT.md` before this append: `27f7e9cd66f103dd65d17b11215afdd1577f1928`.

Progress remains **54/86 (63%)**. No Rust formatter, compiler, test suite, release build, reference vectors, QEMU/Bochs differential run, or retail boot has been executed. Keep the project constraints: only `runtime/v0-bootstrap`; never modify `main`; preserve local changes/stashes; no reset/rebase/force-push; no CI before 2027-01-01; all commit messages end with `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Incoming TSS CR3 PWT/PCD correction — 2026-12-23

A final comparison against the CPU's existing MOV CR3 validation found a mismatch in `IncomingTaskState32::page_directory_base`: it rejected every nonzero low CR3 bit, incorrectly rejecting the architecturally valid PWT (bit 3) and PCD (bit 4) flags. Updated it to use the same 386 non-PAE reserved-bit mask as MOV CR3 (`cr3 & 0x0000_0fe7` must be zero) and preserve only the page-directory base plus PWT/PCD (`cr3 & 0xffff_f018`). Paging-disabled task loads still ignore the TSS CR3 field entirely.

Updated the task model test to verify reserved low bits are rejected, PWT/PCD are accepted, and aligned CR3 remains accepted. README now records the rule.

Commits:
- `50df3defcf26231a3c0d60948ce9e24e40cb3208` — aligns incoming TSS CR3 validation with 386 CR3 semantics.
- `61cbc10c1e647d7e603a3cafb6844bb5eed4facc` — documents PWT/PCD handling.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `7fae70694a499576b49fd29abb78a41740da1fde`.
- `runtime/src/task.rs`: `40eb992452f360599927eeca426ccf4ba83e3324`.
- `runtime/README.md`: `c4afd9edfda28e96ac88cbac6813f63b905768f3`.
- `NEXT_CHAT_PROMPT.md` before this append: `716ee82b95643f3b1feb992423fa65153f8b09df`.

This remains uncompiled/unexecuted. Progress remains **54/86 (63%)**. Continue with task-switch I/O-map permission behavior only if the runtime gains IN/OUT instruction semantics; currently no IN/OUT opcodes are implemented, so do not claim I/O bitmap enforcement. Full DR0-DR3 breakpoint execution and complete DR6/DR7 semantics also remain out of scope. All branch/CI/local-work/retail-data guardrails remain unchanged.


## Incoming TSS decode and selector-validation sequencing — 2026-12-23

Found and corrected another new-task fault-context issue:

- `IncomingTaskState32::decode` previously rejected an LDTR selector with TI=1 before the CPU copied incoming EIP/EFLAGS/GPRs and visible selector values into the new context. That made an invalid incoming LDTR fault occur with outgoing-task registers still live.
- The pure TSS decoder now preserves the raw LDTR selector. `load_incoming_task_state32` installs incoming GPR/EIP/EFLAGS and visible selector values first; `validate_incoming_task_segments` then validates/installs LDTR before CS/SS/data segment caches. Invalid LDTR therefore faults after the incoming register state is loaded.
- Incoming data-selector validation order is now DS, ES, FS, GS, matching the 80386 task-switch selector-check sequence. CS and SS remain validated before data selectors.
- Updated the task-model unit test to assert raw invalid LDTR selector preservation, and README to document the context/ordering.

Commits:
- `7a2158cc9f9fd5985b14ab8e9e46debbf90027ad` — corrects the IncomingTaskState32 decode documentation.
- `1bc438405e3abfb573cd6995fe318ab05a42f700` — defers LDTR selector validation to CPU new-task context.
- `dba7ec7f9b6d30d82964a4ccb5e964e337f2141f` — validates DS before ES.
- `4dec6ed64f11e41f79ffb1d476d59c8aa08830a0` — documents the incoming selector order.

This is still source-level only. Verify the exact selector/cache load ordering against Intel 80386 §7.5/Table 7-1 and an independent emulator. Tests remain unexecuted. In particular, add an integrated invalid-LDTR test that proves incoming EIP/GPRs are visible when #TS is delivered, plus a multi-invalid-selector test that proves DS fault precedence over ES.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `3da60674152f329d7ffb4a3bb7801c358de35cc0`.
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `0ed5763af4f0f7d0f66b8c9b297c158fbcda2464`.
- `NEXT_CHAT_PROMPT.md` before this append: `75521d5c625fd63f9252eb63e6a8cbfe6ba5d3d6`.

Progress remains **54/86 (63%)**. No local Rust formatter/compiler/test run, release build, vector run, emulator comparison, or retail boot has occurred. All previous branch, CI, local-work, and retail-data constraints remain in force.


## Incoming LDTR and DS/ES fault-order regression tests — 2026-12-23

Added integrated coverage for the selector-context corrections:

- `invalid_incoming_ldtr_faults_after_new_task_registers_are_loaded` builds a real 32-bit task switch with an incoming LDTR selector using TI=1. It commits the task switch, then verifies #TS(selector) occurs with incoming TR, EIP, EAX and visible LDTR/CS selectors already loaded, while the invalid LDTR cache remains invalid.
- `incoming_task_data_selector_fault_order_checks_ds_before_es` gives both DS and ES invalid execute-only code descriptors and verifies the DS #GP(selector) wins, proving DS is validated before ES.

Commits:
- `1887753516913593e42edf668b701d534f601286` — integrated invalid-LDTR new-task-context test.
- `ba5ba24d5d83d00ed7c935df908bcf99a491254c` — DS-before-ES fault-order test.

These tests are source-only and unexecuted. The integrated invalid-LDTR test is especially important because it exercises metadata commit, incoming register load, and fault context together. Confirm its assumptions with a local test run and Bochs/QEMU comparison.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `bfd13bc897f1d1bf9a8cdbf875f66d6cf59a5acd`.
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `0ed5763af4f0f7d0f66b8c9b297c158fbcda2464`.
- `NEXT_CHAT_PROMPT.md` before this append: `8b6e97c854745002fec7cdb22fc07be69c0b7837`.

Progress remains **54/86 (63%)**. No formatting, compile, tests, release build, reference vectors, independent emulator comparison, or retail boot has been run. All branch, CI, local-work, and retail-data guardrails remain unchanged.


## Debug breakpoint execution/data paths and TSS I/O permission map — 2026-12-23

Per the agreed workflow, **do not run Cargo formatting, compilation, tests, or release builds yet**. The user wants the implementation completed first, then a single DeepSeek-assisted local verification/debugging pass until its token budget is exhausted. Keep adding source-level regression tests, but mark them unexecuted.

### Debug-register execution and data breakpoints

- Added DR0-DR3 instruction-execution breakpoint matching against the current linear CS:EIP. A hit sets DR6.B0-B3 and delivers #DB before the instruction executes.
- Added RF suppression for one execution-breakpoint check; RF is consumed when the instruction begins.
- Added scalar guest data read/write breakpoint matching in the `read_mem`/`write_mem` paths. Hits set DR6.Bn and deliver #DB after the instruction completes, with post-instruction EIP.
- Implemented DR7.GD handling for MOV DR: clears GD, sets DR6.BD, and delivers #DB at the MOV DR instruction before the transfer.
- Added tests for pre-execution breakpoint behavior, RF suppression, post-read and post-write traps, and GD/BD behavior.
- This is not complete breakpoint coverage: implicit stack accesses and any memory paths bypassing `read_mem`/`write_mem` still need audit; DR7 generation-specific reserved-bit rules and precise priority interactions remain.

### Port I/O and TSS I/O permission bitmap

- Added an isolated 64K virtual port bus (`io_ports`); it never passes guest I/O to host hardware.
- Implemented IN/OUT immediate-port and DX-port forms for byte, word, and dword widths: `E4/E5`, `E6/E7`, `EC/ED`, `EE/EF`.
- Added CPL/IOPL and VM86 privilege checks. When the I/O bitmap is required, the runtime reads the current TSS I/O-map base at offset 102 and checks each port bit for the full operand width.
- Missing/out-of-limit bitmap entries deny access with #GP(0); bitmap reads use the normal paged system-memory path, so page faults can propagate.
- Added tests for virtual port reads/writes, denied/allowed bitmap bits, bitmap-limit overrun, and IOPL=3 bypass.
- String I/O instructions (`INS/OUTS`, 6C-6F), I/O-breakpoint RW=10 behavior, and port-device models beyond the zero-initialized virtual bus are not implemented yet.

### Commits

- `63b2acb240c96b9c17cf96e8749f93eefcbc298c` — DR0-DR3 execution breakpoints and RF suppression.
- `4246fab11c4b31bedf8ad954019a4d528c706a90` — scalar data-access breakpoint detection.
- `3d6d69f8c740709e97a1edf05dc2b2aa5306eef7` — DR7.GD / DR6.BD MOV DR handling.
- `84ec50f8f9056aa9fc499e5e61f94b0779085fe2` — TSS I/O bitmap permission checks and virtual port bus.
- `3ff06fef72d154d34aba118e88bc50a46b9b2dc3` — immediate/DX IN/OUT instruction forms and I/O tests.
- `0b049dbaed081022e5cf43c66e0529fda05aeacc` — write-breakpoint and IOPL bypass tests.
- `598ad709c847e81e20f1fe510e2459ca7ea56f78` — README support/limitations update.

### Current source fingerprints
- `runtime/src/cpu.rs`: `8cfbd323dd8ecbba0f3ab48c858b44a177324d3c`.
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `6f0e565b6784b95d426ddb31dd229a8ae5093cec`.
- `NEXT_CHAT_PROMPT.md` before this append: `5769486ea77d78355e98d117583f5d6fa1a75ca5`.

Progress remains **54/86 (63%)**; do not increase until the implementation is complete and the planned DeepSeek local validation resolves all failures. No Cargo commands have been run in this phase. Keep all constraints: only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Expanded debug/I/O support and dynamic-only outgoing TSS stores — 2026-12-23

The user explicitly requested that local Cargo verification wait until the implementation is in place. Continue source work and source-level regression coverage only; do not run `cargo fmt`, `cargo check`, `cargo test`, or release builds until the user says the code is ready for the DeepSeek verification pass.

### Debug breakpoints

- DR0-DR3 instruction execution breakpoints compare the current linear CS:EIP and deliver #DB before execution; RF suppresses one execution-breakpoint check.
- Scalar guest data read/write accesses observed through `read_mem`/`write_mem` match DR7 RW/LEN and set DR6.Bn; #DB is delivered after the instruction.
- REP string instructions now stop after the matching iteration when a data breakpoint hits, preserving remaining ECX/CX, updated SI/DI/ESI/EDI, and restart EIP for the remaining iterations.
- DR7.GD on MOV DR clears GD, sets DR6.BD and delivers #DB at the MOV DR instruction.
- CR4.DE is now writable alongside PSE; DE controls DR4/DR5 #UD versus DR6/DR7 alias behavior and enables DR7 I/O breakpoint RW=10.
- I/O breakpoint hits are checked for immediate/DX IN/OUT and string INS/OUTS when CR4.DE is enabled.
- Coverage remains incomplete for memory access paths that bypass `read_mem`/`write_mem`, all generation-specific DR6/DR7 reserved semantics, and debug-event priority edge cases.

### I/O instructions and permission map

- Implemented immediate and DX IN/OUT byte/word/dword forms.
- Implemented INS/OUTS byte/word/dword forms, REP, DF pointer direction, 16-bit address-size CX/SI/DI wrapping, and ES destination semantics for INS.
- TSS I/O-map enforcement checks every port bit touched by the full operand width, handles 16-bit port-number wrap, honors CPL/IOPL and VM86 IOPL=3 bypass, and denies absent/out-of-limit bitmap bytes with #GP(0).
- All port operations use an isolated 64K virtual port array; there is no host hardware passthrough.
- Added tests for immediate/DX I/O, word/dword endianness, port wrap, REP INS/OUTS, I/O-map allow/deny/limit, IOPL bypass, and I/O debug breakpoints.

### Outgoing TSS save correction

Found a more fundamental task-switch bug: `stage_current_task_state32` read the entire current TSS and `write_task_state32` wrote all 104 bytes back. This incorrectly touched static CR3/LDT/I/O-map fields and reserved bytes, even though the processor saves only the dynamic outgoing state. Corrected this:

- Staging no longer reads the current TSS; it constructs only the outgoing dynamic image.
- Commit writes EIP, EFLAGS, GPRs, and ES/CS/SS/DS/FS/GS individually in ascending TSS-offset order.
- Static CR3, LDT selector, I/O-map base, backlink (except the separate nested-task backlink write), and reserved bytes are preserved.
- Individual field writes preserve visible partial-save behavior if a later TSS page faults.
- Added a page-boundary regression test: EIP/EFLAGS/early GPR stores remain visible when the ESI field faults on the next unmapped page; later selectors and static fields remain untouched.
- Existing task-switch commit test now asserts static CR3/LDTR/I/O-map bytes survive the outgoing save.

### Commits since the previous handoff append

- `9d4d69bf5cfe907c2fa4a6d083f053090fb6160b` — INS/OUTS string I/O with REP.
- `51922cf65fd8be114b1dde3b53e87c39859adff6` — preserve REP restart state on data breakpoints.
- `a401f7586422a304d928f86b07e2783e2a3ae72a` — REP MOVSB breakpoint partial-iteration test.
- `4928f282f373152d1e09bc073ccbf9e54fa02786` — DR7 I/O breakpoints.
- `8fcc6d1d0bbb2b1e77907d4f8a605a8a4f58ddea` — dynamic-only outgoing TSS saves.
- `6e118c9d65d745e77c16abb98dfb161ad66997c5` — partial outgoing TSS page-fault test.
- `f73ebe0a4215622d459d1dce3277fa3b3ed37e30` — README outgoing TSS dynamic-field note.
- `bfdbd0d65a7e9639384b0c7e1110b619c74b7599` — CR4.DE support.
- `80d638ba6565535f2f9aff58af0cac41f8e29a79` — README CR4.DE note.
- `e6545ab9f5f933c76ed01f21c80bd3cac145c044` — word/dword/wrapping port I/O tests.
- `72036e890ca93d5de34818eaf1a2a9df10d729fe` — binds output bytes before virtual-port iteration.

### Current source fingerprints
- `runtime/src/cpu.rs`: `6138a3654aeaaadb2d7dec2136c529a824e6eeef`.
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `febfa75850d4cc2b153dd5de4b3b39ac1af11d71`.
- `NEXT_CHAT_PROMPT.md` before this append: `02b577b1b3ca9e07137fd58b8b389308e52d84c9`.

Progress remains **54/86 (63%)**. The added tests are not executed. No local Cargo verification has occurred in this phase, by user request. Keep branch/CI/retail-data guardrails unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## VM86 task/interrupt transitions, 16-bit string addressing, and source cleanup — 2026-12-23

Continue to honor the user's verification workflow: do not run Cargo formatting, compilation, tests, or release builds until all implementation code is in place. The planned DeepSeek run is the single local validation/debugging phase. All source tests added here remain unexecuted.

### VM86 support added

- Added `current_cpl()`, which reports CPL 3 whenever EFLAGS.VM is set instead of incorrectly inferring CPL from the low bits of a real-mode segment value. Replaced direct CS.RPL privilege checks throughout the CPU with this helper.
- Added reusable VM86 segment-cache construction: base=`selector << 4`, limit=`0xffff`, 16-bit defaults, code/data access attributes, and preserved visible selector values.
- 32-bit TSS task switches with EFLAGS.VM now restore VM86 ES/CS/SS/DS/FS/GS caches without protected-mode descriptor lookups (incoming LDTR is still validated first).
- Implemented VM86-to-protected-mode exception/interrupt gate entry through a 32-bit CPL0 gate. The new TSS stack receives error code (if any), EIP, CS, original EFLAGS, old ESP/SS, then ES/DS/FS/GS in the correct low-to-high frame order. ES/DS/FS/GS are nulled in the handler context and VM is cleared.
- Implemented CPL0 32-bit IRET to VM86 using the nine-dword extended frame, restoring EIP/CS/EFLAGS/ESP/SS/ES/DS/FS/GS and the real-mode caches. VM86-mode IRET itself remains unsupported.
- Added direct and integrated tests for VM86 TSS entry, full VM86 interrupt/error-code frame, and protected-mode IRET back into VM86.

### 16-bit string address-size behavior

- `exec_string_op` now honors address-size override for MOVS/STOS/LODS/CMPS/SCAS, including 16-bit SI/DI/CX updates and high-half preservation.
- Added 16-bit wrapping semantics for REP string pointers and counts; REP data-breakpoint interruption preserves the remaining CX and restarts at the instruction EIP.
- Added an address-override REP MOVSB test that crosses 0xffff to 0x0000 and distinguishes DS source from ES destination.

### Important source-file cleanup

A source-editing mistake in several test-insertion scripts duplicated the tail of `runtime/src/cpu.rs` repeatedly. I detected it during a source-size/function-count audit before the DeepSeek compile phase. The production implementation was before the duplicated test suffix; I retained the first complete, balanced `mod tests` block, which contains all current first-occurrence test implementations, and removed the repeated trailing copies. The CPU file is now 16,669 lines / about 759 KB rather than 68,328 lines / about 3.27 MB. A source scan confirms 279 test/helper functions in the main CPU test module with no duplicate function names. This is a source-structure cleanup only; it has not been compiled.

### Commits since the previous handoff append

- `409e9972ffef578daeacc9b4cea69288866e25ee` — 16-bit address-size semantics for string operations.
- `6aafe441dea0445bab64e322d31e69dcb3185499` — applies address override to LODS/CMPS.
- `a53da7d55334460e41900ec206492891241b5918` — 16-bit REP MOVSB wrap test.
- `aec025edf830d713bcb4d20c37c67e10fa1e3533` — distinct ES destination in the wrap test.
- `d89a9de4a26ea70ade8b5499ed183a9dcb596379` — multi-byte and VM86 I/O permission tests.
- `c8bc4a86444143b1a379931123ceff2f95ec429c` — VM86 segment caches and virtual CPL.
- `4ae7bd8a4347dea93482fe01e65f6706f830d5ae` — VM86 segment-cache test.
- `fb87ff42752a9b42a32a817dbe0a62741172b884` — README VM86 TSS scope.
- `6607ff6d8d7196a4e7fcd55a0568813a27074ff2` — integrated VM86 task-switch test.
- `e2f1df7ded33a8c588b7c290d35b9e70630be6f8` — VM86 interrupt/exception stack-frame implementation.
- `6ca7b947bac949d30692236b18f2644ff932f8f0` — VM86 interrupt-frame test.
- `0bbfa32140410f4b0f593a30196f31c038e5038c` — CPL0 IRET into VM86.
- `e1a6874321630ec246314c98677f0e096cc9e757` — protected-to-VM86 IRET test.
- `cc955eda7873914945eee314b663895bb99fdf31` — removes duplicated CPU test-module suffix.
- `6b36e7249602ab452b532377f0003e9bf2990cb8` — counts completed VM86 IRET instruction.
- `5a913b271b34a86694313bab00b24ef3f7d70417` — README VM86 transition scope.

### Fresh source fingerprints
- `runtime/src/cpu.rs`: `c3f6c6a8f61bf4487f2b1c96d728143d99c32ee9`.
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `ce35a93c143cf061a04d1be5e943b9bd1e68040d`.
- `NEXT_CHAT_PROMPT.md` before this append: `428aa069aca65c76eac5f0958c5519fa42489300`.

Progress remains **54/86 (63%)**; do not increase until the implementation is complete and DeepSeek has run the planned validation. No Cargo commands have been run, as requested. Keep constraints: only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## VM86 execution completion pass and segmented-EIP correction — 2026-12-23

Follow the user's verification workflow: do not run Cargo formatting, compilation, tests, or release builds until all implementation work is in place. The planned DeepSeek run is the local verification/debugging pass. All source tests remain unexecuted.

### VM86 execution semantics added

- CPU instruction operand/address-size defaults now derive from CS.D/B. 16-bit code and VM86 default to 16-bit operand/address sizes; 66h/67h toggle to 32-bit. This applies across the decoder, ModRM addressing, strings, and stack operations.
- Fixed near-branch target calculation to keep EIP segment-relative. Added `validate_code_offset` to translate the offset through the active CS cache only for executable-memory validation. This avoids double-applying CS base in VM86 and non-flat protected code.
- Updated relative CALL/JMP, short JMP/Jcc, near Jcc, LOOP/JCXZ, near indirect CALL/JMP, RET, and protected IRET to retain segment-relative EIP. LOOP counter width now follows address size (CX vs ECX), while branch IP width follows operand size.
- CS-base cache is refreshed on interrupt entry, IRET, and far code transfers.
- VM86 far immediate/indirect CALL/JMP and far RET now use real-mode selector<<4 caches rather than protected descriptor lookup or task-gate interpretation.
- VM86 IRET is implemented at IOPL=3; below IOPL 3 it raises #GP(0). VM86 PUSHF/PUSHFD hides VM in the pushed image; POPF/POPFD require IOPL=3 in VM86 and cannot modify VM. The current VM86 flag and IOPL are preserved appropriately.
- VM86-to-protected interrupt/exception entry uses the full extended frame, clears VM/TF/NT/RF as appropriate, and nulls ES/DS/FS/GS. Protected CPL0 IRET restores the extended frame back to VM86.

### New regression tests

- `code_segment_default_size_controls_operand_and_address_overrides`
- `vm86_relative_branch_uses_ip_offset_not_linear_address`
- `vm86_loop_uses_cx_for_default_16_bit_address_size`
- `vm86_far_call_and_return_use_real_mode_segment_values`
- `vm86_far_jump_immediate_loads_real_mode_segment_cache`
- `vm86_mode_iret_restores_ip_cs_flags_at_iopl_three`
- `vm86_pushfd_hides_vm_and_popfd_preserves_vm_and_iopl`
- `vm86_popf_below_iopl_three_faults_without_popping_stack`

### Commits since previous handoff

- `cceb38a6f78f4b5163b70cb3aa8f2b3485717dad` — derives default operand/address sizes from CS.D/B.
- `7165d8dc683428961463034c78fed10ab7e21e25` — implements VM86-mode IRET at IOPL 3.
- `7a577857ca3c9ae25a64880259a612b673435429` — VM86 IRET test.
- `72f7ced111602b45746150c2dff5de7fce34d976` — qualifies VM86 cache helper in test.
- `d8e19b145abf60632130a41c004ae655a899b8f4` — VM86 PUSHF/POPF semantics and tests.
- `7118fd40becf6561f3bc2d1481de852c6f51da45` — README VM86 default sizes/flag behavior.
- `9233f15facc2d24c81068e071564e284e6e4b6c5` — segment-relative near-branch target calculation.
- `f8193d0ef08fe10d53302f504bce182f09209512` — segment-relative interrupt/IRET/near control targets.
- `ed09783a43dcf4b221ccae860d00059459f7264f` — address-size LOOP and Jcc behavior.
- `ee8edf010b2edaef7c432052b825fd64be20a535` — normalizes LOOP counter width.
- `dae732d38f71d07c79b68460cc2aafcda59bbdd7` — far control transfers keep segment-relative EIP.
- `9f21480800061573a0cd13a8d6094f85e25d4b8f` — indirect near transfers keep segment-relative EIP.
- `7797c4e2aa95b37244da18eae7abe53e58a49149` — VM86 far CALL/JMP/RET semantics.
- `c99a4f51584e3d3416e7ed78692c8ae30276f0cc` — VM86 far transfer tests.
- `57efb32469f38161d38658eed1653764ff1a592b` — VM86 LOOP/CX test.

### Source audit and fingerprints

- CPU test module was checked for duplicate function names after the earlier suffix cleanup: **287 test/helper functions, no duplicate names**.
- `runtime/src/cpu.rs`: `50492fd5a2cc78673ebe4906a5a28f11bc0276a4` (16,962 lines; 773,632 bytes).
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `64259989ff71075bb3eabc3741c465ebf6544c9d`.
- `NEXT_CHAT_PROMPT.md` before this append: `1e28c74f62bf0d124a331591fdac9dc61a07dcea`.
- Latest branch head: `57efb32469f38161d38658eed1653764ff1a592b`.

Progress remains **54/86 (63%)** until the implementation is complete and the planned DeepSeek verification phase is done. No Cargo commands have been run. Keep constraints unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.



## Incremental incoming 32-bit TSS field loading — 2026-12-23

User clarified the validation workflow: do **not** run Cargo formatting, compilation, tests, or release builds until the implementation code is in place. Once implementation is complete, the user will use the free DeepSeek budget to run Cargo and report compiler/test issues for follow-up. Respect this explicitly; source inspection is allowed, but no Cargo commands or CI during this implementation phase.

### Implementation change

The previous `read_incoming_task_state32` called `read_task_state32`, which fetched the entire 104-byte TSS image into one buffer before changing any incoming register. That also read CR3 before incoming segment validation, even though the 80386 task-switch sequence loads the PDBR only after segment-register loading and does not load CR3 at all when paging is disabled.

Refactored the incoming path:

- Added field-width readers `read_incoming_tss_field32`, `read_incoming_tss_u16`, and `read_incoming_tss_u32`, preserving #PF from linear-memory reads and mapping descriptor/field-range failures to #TS(selector).
- `read_incoming_task_state32` now reads the dynamic fields individually: EIP, EFLAGS, GPRs, then ES/CS/SS/DS/FS/GS and LDTR. Each successfully read value is immediately installed in CPU state / visible selector caches. A later field fault therefore retains earlier incoming register loads.
- CR3 is read separately in `load_incoming_task_state32`, after incoming LDTR/segment validation, and only if CR0.PG is set. TSS.T is read after that and schedules the existing debug trap when set.
- The pre-commit readability check still probes the CR3 field and final byte, matching the task-switch readability check; it does not load CR3.
- Removed the now-obsolete whole-image `read_task_state32` helper from the incoming path. Outgoing saves remain dynamic-field-only and field-by-field.

### Regression coverage added/updated (not executed)

- Updated the direct incoming-state read test to assert dynamic fields are loaded while CR3 remains unread/unapplied.
- Updated the busy-descriptor test for the new reason argument.
- Added `incoming_tss_field_fault_preserves_earlier_register_loads`: constructs an incoming TSS beginning near a page boundary, maps only the first page, and checks that EIP/EFLAGS/EAX..EBP are installed before the ESI field read faults with #PF; ESI/EDI retain their outgoing values.

### Commits

- `1ac2057718a8967ab7f3d9d9b2fa8b122a1cb350` — incremental incoming TSS field reads and delayed CR3/T-bit reads.
- `77b81816394f982538d11fcae8e8172102dea3a9` — updates incoming-state reader tests.
- `8d56b2d5fde5c16271d79b779a7f529f7e19ff54` — partial-register-load fault test.
- `81b04bfe69747cdd3cd1fa70c2e72ad7a1b50320` — README documents incremental loads and delayed CR3.
- `1e855e1be7c6f8f99045e9a13be4bb92723c2c3a` — removes obsolete bulk incoming TSS reader.
- `dc5eee7e1c90e2fb949161a85fd71626d9f45a16` — clarifies the incremental reader's fault semantics.

### Source audit and fingerprints

- `runtime/src/cpu.rs`: `f9140f0a39b0230a4ce155750cf9efc95c11d355` (778186 bytes; 17051 lines).
- `runtime/src/task.rs`: `50e3aa05c9db3eb94acefe0a9024ab82df8da945`.
- `runtime/README.md`: `aa9670501123a3b125bec9cb5107b1bbdd2a5d98`.
- `NEXT_CHAT_PROMPT.md` before this append: `cb627329f952954ab92bdecc317652eb600b6357`.
- The new test and all existing tests are unexecuted by design. No `cargo fmt`, `cargo check`, `cargo test`, release build, reference-vector run, QEMU/Bochs comparison, or CI was performed.

### Remaining task-switch implementation gaps

- 16-bit TSS task switching is still unsupported (descriptor kinds are decoded, but execution paths accept only 32-bit TSS descriptors). A complete implementation must support mixed 16/32-bit outgoing and incoming tasks, task-gate entry, far CALL/JMP, and NT IRET, including 16-bit TSS dynamic save/load, BUSY/backlink/NT effects, 16-bit EIP/FLAGS/register semantics, and null FS/GS behavior.
- VM86 task/interrupt/IRET paths have source coverage but still need manual architecture audit and later DeepSeek compile/test feedback.
- Incoming TSS reads are field-by-field, but exact Intel 80386 partial-state order and exception delivery at every field boundary still require manual reference/emulator review.
- I/O map and debug-register support are implemented as documented subsets; check implicit memory paths and exact generation-specific behavior during the later validation phase.

Tracked progress remains **54/86 (63%)**. Do not increase progress until implementation is complete and the user's DeepSeek validation pass has been run. Keep all guardrails: only `runtime/v0-bootstrap`; never modify `main`; preserve local changes/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.



## 16-bit TSS model groundwork and width-aware BUSY transitions — 2026-12-23

Continued implementation work without running Cargo, as explicitly requested. The user plans one later DeepSeek validation phase after the code is in place.

### 16-bit TSS data model added

- Added `TaskState16`, a typed 44-byte 16-bit TSS image with bounded 16-bit field reads/writes.
- Added `IncomingTaskState16` decode for backlink, IP, FLAGS, AX/CX/DX/BX, SP/BP/SI/DI, ES/CS/SS/DS, and LDTR.
- Added 16-bit TSS privilege-stack pair read/write helpers for SPn/SSn at the 286/386 16-bit TSS offsets.
- Added source tests for architectural field offsets, reserved/static-byte preservation, privilege-stack pairs, truncated images, and out-of-range fields.

### Descriptor BUSY support generalized

- `update_tss_descriptor_busy_state` now supports width-preserving transitions for both 16-bit descriptors (available type 1 ↔ busy type 3) and 32-bit descriptors (available type 9 ↔ busy type 11). It rejects width-changing or otherwise invalid transitions.
- Incoming/outgoing BUSY commit helpers now select the appropriate 16-bit or 32-bit descriptor transition from the descriptor kind, instead of hardcoding 32-bit type values.
- This is groundwork only: the task-switch plan, outgoing-state staging, incoming-state execution, task-gate/far-transfer/NT-IRET paths still accept only 32-bit TSS execution. Do not claim 16-bit task switching is implemented.

### Commits since the incremental incoming-TSS checkpoint

- `be9eb91aa63fe65aaef004f9c9e3d3f39f310817` — typed 44-byte 16-bit TSS model and incoming-state decode.
- `86b6d1a1df2016a06097defa9db404740d95a1db` — 16-bit TSS privilege-stack pair helpers.
- `cd450876400214e5f7f20a2440a2769fb5f9fe2b` — documents model groundwork versus unsupported execution.
- `1a6ffa3ac95303562d8da6ac9e1a4e21621c12e7` — width-preserving 16-bit/32-bit descriptor BUSY-bit update.
- `6d90fc40fa433aac80f90284f6a05c44b0867d70` — width-aware incoming/outgoing BUSY commit helpers.
- `85272ee6a8666165eedea8e73a0af664442e4377` — README clarifies 16-bit descriptor groundwork.

### Current source fingerprints

- `runtime/src/cpu.rs`: `e2d544e283d7dfa8eccb1301c5a855d6a96fdb61` (780719 bytes; 17094 lines).
- `runtime/src/task.rs`: `5ae90c0ccd03f7ff30b13663260def89b945a416`.
- `runtime/README.md`: `03c27fa86fb502203fa5373337e55e3c367fb02f`.
- `NEXT_CHAT_PROMPT.md` before this append: `61062669120b02b64de88b9557b4c0c80a322464`.
- Source-only test scan: 288 test functions; duplicate test names: none. This is a textual scan, not compilation or test execution.

### Next implementation priorities

1. Decide whether full 16-bit TSS task-switch execution is needed for the target. If yes, generalize the task-switch plan to represent 16-bit or 32-bit outgoing state; record the current TR's descriptor kind; implement dynamic-only 16-bit outgoing saves, incoming 16-bit field loads, protected-mode segment validation, null FS/GS caches, 16-bit EIP/FLAGS/GPR semantics, and 16-bit TSS readability checks. Then route task gates, far CALL/JMP, and NT IRET through the generic path. Mixed 16/32 switches must work in both directions.
2. Audit incoming 32-bit TSS field order and partial-load fault context against the 80386 manual and an independent emulator. Current code reads EIP/EFLAGS/GPRs/selectors incrementally, installs successful fields immediately, then validates selectors; CR3 is read after segment validation only when PG=1; TSS.T is read afterward.
3. Keep VM86, I/O bitmap, debug breakpoint and string-I/O edge-case work in the implementation phase until ready for DeepSeek validation.

### Validation workflow and guardrails

Do not run Cargo formatting, compilation, tests, or release builds yet. The user will use free DeepSeek to run Cargo once implementation is complete and report issues until its budget runs out. Do not trigger CI before 2027-01-01. Keep progress at **54/86 (63%)** until implementation is complete and the later validation pass supplies evidence. Work only on `runtime/v0-bootstrap`; never touch `main`; preserve local changes/stashes; no reset/rebase/force-push; every commit message ends with `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.



## 16-bit TSS LTR and privilege-stack integration groundwork — 2026-12-23

Continued 16-bit TSS support without running Cargo, per the user's explicit validation plan.

### CPU integration groundwork

- Added the active TSS descriptor kind to the cached Task Register state. Existing 32-bit fixtures default/explicitly use Busy32; LTR now records Busy16 or Busy32 as appropriate.
- Extended `LTR` to accept available 16-bit TSS descriptors (type 1), set their BUSY type to 3, and cache the active TR kind. Existing 32-bit behavior remains type 9 → type 11.
- `tss_privilege_stack` now reads SPn/SSn from an active busy 16-bit TSS (offset pairs 2/4, 6/8, 10/12) and continues to read ESPn/SSn from a busy 32-bit TSS. 16-bit SP values are zero-extended into the runtime's stack-pointer representation. Missing fields and read failures become #TS(selector).
- The existing outgoing save path is still 32-bit only. It now explicitly rejects a Busy16 active TR with #TS rather than misinterpreting the 44-byte TSS as a 104-byte image or corrupting it.
- Generalized descriptor BUSY transitions and incoming/outgoing BUSY commit helpers to preserve 16-bit versus 32-bit descriptor width.

### Regression coverage added (not executed)

- 16-bit TSS raw layout/decode and static-field preservation.
- 16-bit SPn/SSn privilege-stack pair read/write.
- LTR loading of an available 16-bit TSS and marking it busy.
- Active 16-bit TR privilege-stack reads and limit fault.
- 32-bit save rejection for a Busy16 TR without memory mutation.
- 16-bit descriptor BUSY transition available↔busy while preserving type width.

### Commits since previous handoff

- `082aa0394a865fb5f8a50b706f58b0f75745c20b` — defines default descriptor-kind state for the active TR.
- `20ddfb8cf44c733aff3742b742ef60f4d0d5cc49` — tracks TR width and reads privilege stack pairs from 16-bit TSS.
- `d7afe4fd030e10f1daa11956d6a52d664fa7b69a` — tests active 16-bit TSS stack reads and typed limit faults.
- `fa98d6508230f57de62fba48216745236118ab43` — LTR accepts available 16-bit TSS descriptors and sets Busy16.
- `9bb4d32b3eef0a53d65cafe8865459f09009ec57` — documents 16-bit LTR and stack support.
- `8c28aadf10d40e9df5ffc48c51c46d394efebd58` — rejects 32-bit outgoing save from active Busy16 TR rather than corrupting it.
- `35c25812f3ca9b5836317c8781fec2cb1981661a` — requires Busy16 for active 16-bit stack reads.
- `b7a0b7f451c679697378b0e790fc043dcb0090ed` — README scope clarification.

### Current source fingerprints

- `runtime/src/cpu.rs`: `9de2a25efbd44e2e5c19c55d6c04d206da97ae0e` (787751 bytes; 17217 lines).
- `runtime/src/task.rs`: `1d80539e1117e211ded94f5b7bccc841fd56f886`.
- `runtime/README.md`: `2ff551bc32b9d456da31ce91f164d9606b3ec271`.
- `NEXT_CHAT_PROMPT.md` before this append: `fb0f5ebf492f8a52787d48eab6c88974c9006dd7`.
- Combined CPU/task source test-name scan: 304 tests; duplicate names: none. Text scan only; no compilation/test execution.

### Important remaining 16-bit task-switch work

This is **not full 16-bit task switching**. The runtime can load a 16-bit TR with LTR and use its SPn/SSn pairs for privilege stack transitions, but task-switch execution is still 32-bit only. A 16-bit active task is explicitly rejected by the 32-bit outgoing-save path. To complete this feature, introduce a generic task-switch plan with 16/32-bit outgoing-state variants, implement 16-bit dynamic-only outgoing saves and partial incoming 16-bit loads, then route task gates, far CALL/JMP, and NT IRET through mixed-width switching. Preserve BUSY/backlink/NT effects and test 16→32 and 32→16 transitions.

### Workflow

No Cargo formatting, compilation, tests, or release build until all implementation code is in place; user will run DeepSeek/Cargo afterward. No CI before 2027-01-01. Progress remains **54/86 (63%)**. Only `runtime/v0-bootstrap`; never modify `main`; preserve local work/stashes; no reset/rebase/force-push; all commit messages end `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.



## Active 16-bit TR, LTR, privilege-stack and I/O permission behavior — 2026-12-23

Continued source implementation without Cargo commands.

### Additional 16-bit active-TR support

- The cached Task Register now records its descriptor kind. LTR sets the correct Busy16/Busy32 kind after changing the descriptor type.
- The privilege-transition stack reader branches on the active TR kind: Busy16 reads SPn/SSn from offsets 2+4*n and 4+4*n; Busy32 reads ESPn/SSn from offsets 4+8*n and 8+8*n. The 16-bit stack pointer is zero-extended into the CPU's 32-bit stack representation.
- LTR now accepts available 16-bit TSS descriptors and sets type 1→3, while preserving 32-bit type 9→11 behavior.
- A 16-bit active TR is explicitly rejected by the still-32-bit-only outgoing task-save path with #TS, so the 44-byte TSS cannot be accidentally serialized as a 104-byte TSS.
- Privileged I/O with CPL>IOPL and a Busy16 TR now raises #GP(0): a 16-bit TSS has no I/O permission bitmap. The normal CPL/IOPL and VM86 IOPL=3 bypasses remain ahead of this check.
- The descriptor BUSY update helper supports width-preserving 16-bit and 32-bit transitions.

### Added source tests (not executed)

- `ltr_loads_available_16_bit_tss_and_marks_descriptor_busy`
- `tss_privilege_stack_reads_sp_ss_pairs_from_16_bit_tss`
- `32_bit_task_save_rejects_active_16_bit_tss_without_mutation`
- `io_permission_denies_privileged_io_for_16_bit_tss_without_bitmap`
- `tss_busy_state_update_preserves_16_bit_descriptor_type`
- 16-bit TSS decode/privilege-stack model tests.

### Commits since prior handoff

- `082aa0394a865fb5f8a50b706f58b0f75745c20b` — default TSS descriptor kind.
- `20ddfb8cf44c733aff3742b742ef60f4d0d5cc49` — active TR width and 16-bit privilege-stack reads.
- `d7afe4fd030e10f1daa11956d6a52d664fa7b69a` — 16-bit SPn/SSn test.
- `fa98d6508230f57de62fba48216745236118ab43` — LTR 16-bit support.
- `8c28aadf10d40e9df5ffc48c51c46d394efebd58` — fail-closed 32-bit save from Busy16 TR.
- `35c25812f3ca9b5836317c8781fec2cb1981661a` — require Busy16 for active 16-bit stack reads.
- `1a6ffa3ac95303562d8da6ac9e1a4e21621c12e7` — width-aware BUSY descriptor updates.
- `6d90fc40fa433aac80f90284f6a05c44b0867d70` — width-aware BUSY commit helpers.
- `5f8660b4591214bad53cd3778e1ef413c078b200` — deny privileged I/O for 16-bit TSS.
- `41486cca19b764bab32bd4a00153956f67828034` — documents 16-bit TSS I/O denial.

### Fresh source fingerprints

- `runtime/src/cpu.rs`: `5061101dda078902dda027ec15084bb01c9e5b24` (788779 bytes; 17242 lines).
- `runtime/src/task.rs`: `1d80539e1117e211ded94f5b7bccc841fd56f886`.
- `runtime/README.md`: `dfd4d23c07b29919bf347292ab6b1c073be26cb5`.
- `NEXT_CHAT_PROMPT.md` before this append: `c4d71aab49c8abd513cc2dd56af9166c06d239de`.
- TaskRegister literal scan: 38 blocks; valid TR literals missing descriptor kind: 0.
- CPU/task test-name scan: 305 test functions; duplicate names: none. Text scan only, no compile.

### Remaining 16-bit execution gap

16-bit TSS task switching is still not implemented. LTR, active 16-bit SPn/SSn reads, descriptor BUSY transitions, and I/O-denial behavior are foundations only. The next major feature requires a generic task-switch plan and mixed-width outgoing/incoming TSS handling for task gates, far CALL/JMP, and NT IRET. Do not report full 16-bit task-switch support.

### Validation workflow

No Cargo formatting, compilation, tests, or release builds until implementation is complete. User plans to use free DeepSeek for the eventual Cargo validation/debug loop. No CI before 2027-01-01. Progress remains **54/86 (63%)**. Only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.



## Mixed-width 16-bit/32-bit TSS task-switch execution — 2026-12-23

This session completed the first integrated mixed-width 16-bit/32-bit task-switch execution path. No Cargo formatting, compilation, tests, release build, or CI was run, per the user's explicit plan to defer validation until implementation is in place and then use free DeepSeek for the Cargo feedback loop.

### Mixed-width task-switch implementation

- Generalized the task-switch plan and function names so the same coordinator handles 16-bit and 32-bit incoming/outgoing TSS state.
- The cached TR retains its active descriptor kind (Busy16 or Busy32).
- Outgoing staging branches by active TR kind:
  - Busy32 stages the dynamic 104-byte TSS fields.
  - Busy16 stages the dynamic 44-byte TSS fields (IP, FLAGS, AX/CX/DX/BX, SP/BP/SI/DI, ES/CS/SS/DS).
- Outgoing 16-bit save writes only dynamic fields, preserving backlink, SPn/SSn and LDT static fields.
- Incoming descriptor validation accepts available 16-bit or 32-bit TSS for CALL/JMP/task-gate transfers and busy 16-bit or 32-bit TSS for NT IRET. Limit and readability checks use 44-byte or 104-byte sizes.
- Incoming 16-bit state loads IP/FLAGS/GPRs/selectors/LDTR field-by-field, applying each successful load immediately. It clears FS/GS to null caches, does not load CR3, and has no TSS.T debug trap or I/O bitmap.
- Mixed-width TR installation, BUSY transitions, backlink writes, NT behavior, CR0.TS and DR7 task-switch behavior use the common coordinator.
- NT IRET accepts a busy 16-bit or 32-bit backlink target; outgoing 16-bit or 32-bit state is saved, outgoing BUSY is cleared, and the backlink task is loaded.
- IDT task gates may target available 16-bit or 32-bit TSS descriptors. For a 16-bit task-gate target, an exception error code is pushed as a 16-bit word on the incoming task's stack; 32-bit targets retain a 32-bit push.
- Direct far TSS CALL/JMP routes through the generic selector task-switch path. LTR supports both available 16-bit and 32-bit descriptors.
- Privilege-level stack transitions read SPn/SSn from a Busy16 TSS and ESPn/SSn from a Busy32 TSS. Privileged I/O requiring a bitmap is denied for Busy16 TSS tasks; IOPL bypass behavior remains.

### New/updated regression coverage (source only; unexecuted)

- `far_call_from_32_bit_task_switches_into_16_bit_tss`
- `task_switch_from_16_bit_to_32_bit_tss_saves_16_bit_dynamic_state`
- `idt_task_gate_enters_16_bit_tss_and_pushes_error_code` (checks 16-bit error-code push and incoming SP)
- `nt_iret_from_16_bit_task_returns_to_busy_32_bit_backlink_task`
- `nt_iret_from_32_bit_task_returns_to_busy_16_bit_backlink_task`
- `outgoing_16_bit_task_save_writes_dynamic_fields_only`
- `tss_privilege_stack_reads_sp_ss_pairs_from_16_bit_tss`
- `ltr_loads_available_16_bit_tss_and_marks_descriptor_busy`
- `io_permission_denies_privileged_io_for_16_bit_tss_without_bitmap`
- 16-bit TSS field decode, static-field preservation, descriptor BUSY transition and failure-boundary tests.

### Commits since the previous handoff

- `024971f9d5e655763479fa4e17055e566d7b6a01` — stages mixed-width outgoing task state.
- `cbc4ae63f9b23e53727df8861299eefb30361e73` — writes outgoing 16-bit TSS dynamic fields.
- `19cb175382a4575efe8dab430f7f656f737be40e` — validates 16-bit and 32-bit incoming TSS descriptors.
- `1fe0f9217c8fb2cfc18c7be2582b9ad6917e167e` — loads incoming 16-bit task state.
- `fa8aeeff3a3716d65bbe3e92cdb6f8f5109f69de` — integrates 16-bit outgoing saves.
- `19d3865e8af2ed092f773c6532bc0c919b5c7207` — adds mixed-width task-switch tests.
- `b5b922275d37cec7e32d2fedff8177a53b1df560` — updates staged-state tuple test.
- `00e0a4ce6933a59eb810c9bc303f50e535064577` — covers NT IRET from 16-bit to 32-bit task.
- `4e2192d7d98f3ac0274cff9c29e624c44601c433` — enables 16-bit TSS task-gate targets.
- `cc7d3deea8fbc43900071fb56a406daf7884a20c` — tests 16-bit task-gate entry.
- `410c5a4117641182b088572b66e78ebde1ba5b23` — stages return EIP in task-gate test.
- `160afe519ab737d2cfbd738c1bd533e05c782790` — maps incoming 16-bit task-gate stack in test.
- `ed15d0e693430108384a5899263aaedc8a9b3f46` — pushes task-gate error code at 16-bit width for 16-bit target.
- `9e4bf2c79dbde1e52abe99f4ff9c954b7bffd410` — documents mixed-width task-switch support.
- `ce6972895e0ebe97c578c1ce0bc2e1cfb249353c` — clarifies mixed-width readability preflight.
- `f494152cd70fb1ddbe557e028e1f66eae54f2ca9` — exercises direct far CALL into a 16-bit TSS.
- `f9fcce5d12952fc1550618cae9c8a8d2e13f244b` — renames mixed-width task-switch plan/helpers generically.
- `45bac229654f62f62319662b45f2b2d2db0fda11` — covers NT IRET from 32-bit to 16-bit backlink task.

### Current source fingerprints

- `runtime/src/cpu.rs`: `a4590d2ad01e725535b0ed91b20899bffe404d36` (814956 bytes; 17775 lines).
- `runtime/src/task.rs`: `1d80539e1117e211ded94f5b7bccc841fd56f886`.
- `runtime/README.md`: `acbb526c86715ce84edd5637d104495042382635`.
- `NEXT_CHAT_PROMPT.md` before this append: `32b7b43b93fbb75702fe3423a7551399043b0d7b`.
- Source scan: 310 `#[test]` functions across CPU/task files, no duplicate test names; 43 TaskRegister literals, none missing the active descriptor-kind field. This is a textual source audit only, not a build or test run.

### Remaining audit points before calling mixed-width switching complete

- Confirm 16-bit task register upper-half semantics (implementation currently zero-extends 16-bit TSS GPR values into 32-bit CPU registers) against Intel 80386 manual and Bochs/QEMU.
- Confirm the 16-bit task-gate error-code width/stack behavior against the 80386 task-gate exception rules.
- Review exact 16-bit TSS readability probe order and selector-validation partial-load behavior.
- Add 16-bit task-gate nested-IRET round trip and far-JMP/indirect far CALL/JMP coverage if needed.
- Confirm mixed-width task switch from/to VM86 32-bit tasks and the 16-bit task's protected-mode segment-cache behavior.
- DeepSeek should compile/test the whole runtime after implementation freeze; use its findings to repair errors. Do not run Cargo locally in this implementation phase.

Tracked progress remains **54/86 (63%)** until the user runs the deferred DeepSeek validation pass. All guardrails remain: only `runtime/v0-bootstrap`; never modify `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; all commit messages end with `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Small task 1 — direct far JMP into a 16-bit TSS — 2026-12-23

User explicitly chose to defer all Cargo formatting/compilation/tests until the implementation is in place, then use free DeepSeek to run the Cargo loop and report issues until its token budget is exhausted. Do not run Cargo or CI during this implementation phase. Continue making small, reviewable source changes and update this handoff after each completed task.

Added `far_jump_from_32_bit_task_switches_into_16_bit_tss_without_nested_link` in `runtime/src/cpu.rs`. It executes a direct far JMP (`EA`) from an active 32-bit task into an available 16-bit TSS and asserts:
- incoming TR selector/kind become Busy16;
- incoming 16-bit IP/GPR/SP state is loaded;
- NT is clear;
- incoming TSS backlink remains unchanged (JMP is non-nested);
- outgoing Busy32 descriptor becomes available and incoming Busy16 descriptor becomes busy;
- outgoing 32-bit dynamic state is saved with the post-instruction EIP.

Commit: `920b23820a367ffef47f27430d4f5bedca51e33f` — `test: cover far JMP into 16-bit TSS task [skip ci]`.

This test is source-only and intentionally unexecuted under the user's deferred-validation plan. It covers direct far JMP, complementing the existing direct far CALL into a 16-bit TSS. Remaining task-switch audit items include indirect far CALL/JMP into 16-bit TSS, 16-bit task-gate nested IRET round trip, VM86/16-bit transition edges, and precise 16-bit TSS partial-read fault order.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `32e951ebb57f66c3e88f9df4444bab6177ff4537`.
- `runtime/src/task.rs`: `79c3843a383f0b364d5b7f25d59931ab3b399ba5`.
- `runtime/README.md`: `752b761b4a461c565be7b548f3229653ef4cb692`.
- `NEXT_CHAT_PROMPT.md` before this append: `f70af1278ce7d4e8978662315063ee583d343960`.

Progress remains **54/86 (63%)**; no validation checkpoint is credited before the planned DeepSeek run. Only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Small task 2 — indirect far CALL/JMP into a 16-bit TSS — 2026-12-23

Added `far_indirect_call_and_jump_from_32_bit_task_switch_into_16_bit_tss`, covering both `FF /3` and `FF /5` memory far-pointer task transfers from a 32-bit task into an available 16-bit TSS. The test asserts incoming Busy16 TR/state, correct 16-bit register load, CALL backlink preservation of outgoing selector versus JMP backlink preservation, outgoing BUSY retained for nested CALL versus cleared for JMP, incoming BUSY set, and outgoing post-instruction EIP saved.

The initial test body had a redundant expected-access assertion; a follow-up cleanup reduced the tuple to one explicit expected outgoing descriptor access byte and one assertion. No behavioral change in that cleanup.

Commits:
- `aaeefc0cd1b87069a1f3ea327f23c13974e03d13` — adds indirect far task transfer coverage for 16-bit TSS.
- `b619b46266ea136f16a831b5749cd9c3b2742709` — simplifies expected BUSY/access assertions.

Both tests remain source-only and unexecuted, per the deferred DeepSeek Cargo-validation plan. This closes the direct/indirect far CALL/JMP source-coverage gap for 16-bit TSS task targets. Next small task: exercise an IDT 16-bit task-gate CALL followed by NT IRET back to the 32-bit backlink task in one integrated round trip, then add the inverse 32-to-16 IRET coverage if needed.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `b6ae7d542f814bcb2d5bf7c522a33bbb3a0921cf`.
- `runtime/src/task.rs`: `79c3843a383f0b364d5b7f25d59931ab3b399ba5`.
- `runtime/README.md`: `752b761b4a461c565be7b548f3229653ef4cb692`.
- `NEXT_CHAT_PROMPT.md` before this append: `0897ecd39f9a4ea18ee6456ae06a73b773bb4499`.

Progress remains **54/86 (63%)**; no test/compile/format/build/vector checkpoint credited before planned DeepSeek validation. Continue only on `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Small task 3 — short incoming 16-bit TSS limit rejection — 2026-12-23

Added `task_switch_rejects_short_16_bit_tss_limit_before_outgoing_save`. It constructs an active Busy32 outgoing task and an Available16 incoming descriptor with limit `0x2b` (one byte shorter than the 44-byte 16-bit TSS dynamic image). The test expects #TS(selector), verifies the outgoing TSS bytes remain unchanged, and confirms TR remains on the outgoing Busy32 task. This exercises the mixed-width incoming-size check before outgoing-state commit.

Commit: `38876c9e3a6be828baded955226c88dfa425c338` — `test: reject short incoming 16-bit TSS before outgoing save [skip ci]`.

Source-only/unexecuted by design until the user's planned DeepSeek validation pass. This complements the far transfer tests and checks that a too-short 16-bit TSS cannot partially overwrite the old task before rejection.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `addb9a2200b6308d0059bae03c49a1322b8fe97e`.
- `runtime/src/task.rs`: `79c3843a383f0b364d5b7f25d59931ab3b399ba5`.
- `runtime/README.md`: `752b761b4a461c565be7b548f3229653ef4cb692`.
- `NEXT_CHAT_PROMPT.md` before this append: `a2f4b95489ed2625b76d238dc5a3fb15c3f6a01d`.

Progress remains **54/86 (63%)** until deferred validation. Continue in small tasks; do not run Cargo/CI now. Only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; every commit ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Small task 4 — 16-bit task-gate error-code width assertions — 2026-12-23

Strengthened `idt_task_gate_enters_16_bit_tss_and_pushes_error_code`:
- Writes a sentinel word at `SP-4` before task-gate delivery and asserts it remains untouched after the error code is pushed at `SP-2`, proving the push is exactly 16-bit rather than a 32-bit store.
- Asserts the incoming 16-bit TSS backlink contains the outgoing selector `0x28`.
- Asserts the outgoing Busy32 descriptor remains busy for the nested task-gate CALL and the incoming Available16 descriptor becomes Busy16.

Commit: `a7a41ce043d4392a05e3255446497b0dcb67dbdc` — `test: assert 16-bit task gate error-code push width [skip ci]`.

This is source-only coverage; it has not been executed. It tightens the task-gate entry contract before the planned DeepSeek validation pass.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `c336f0ff42c7bc9bb612f6809cebf20e9c7f0ee5`.
- `runtime/src/task.rs`: `79c3843a383f0b364d5b7f25d59931ab3b399ba5`.
- `runtime/README.md`: `752b761b4a461c565be7b548f3229653ef4cb692`.
- `NEXT_CHAT_PROMPT.md` before this append: `6ab45e2c1f22c18f3ba58c868c69b37ff0868e1b`.

Progress remains **54/86 (63%)**. User's validation plan is unchanged: finish implementation first, then use free DeepSeek for Cargo formatting/check/test/build and iterate on its reported issues until its token budget is exhausted. Do not run Cargo or CI during implementation. Only `runtime/v0-bootstrap`; never touch `main`; preserve local work/stashes; no reset/rebase/force-push; no CI before 2027-01-01; all commits end `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Small task 5 — 16-bit TSS register upper-half semantics audit — 2026-12-23

Reviewed the existing 16-bit TSS load behavior against Intel 80386 compatibility documentation and the Bochs 286-format task-load implementation. Bochs explicitly loads the upper words of the general-purpose registers as `0xffff`, clears the upper words of EIP/EFLAGS, and clears FS/GS for a 16-bit TSS. The current implementation already followed that behavior; this task makes the test coverage comprehensive rather than changing runtime semantics.

Expanded `far_call_from_32_bit_task_switches_into_16_bit_tss` to assert all eight GPR upper halves (`EAX/ECX/EDX/EBX/ESP/EBP/ESI/EDI`) are `0xffff`, and that EFLAGS upper 16 bits are cleared. Existing assertions cover 16-bit EIP and null FS/GS. README now describes the precise upper-half behavior and notes the Bochs compatibility reference.

Commits:
- `689387be38174ee71d0a115158a4913255209fa9` — covers every 16-bit TSS GPR upper half and EFLAGS upper half.
- `bbe89b3aed47f1346de44a1b77da80d1444b935c` — documents the 16-bit TSS upper-register load behavior.

Reference inspected: Intel 80386 Programmer's Reference Manual compatibility/task-switch material and Bochs `cpu/tasking.cc` 286-format task-load code (search result snippet explicitly describes upper GPR words set to `0xffff`, upper EFLAGS/EIP words cleared, and FS/GS cleared). This is not a runtime validation; tests remain unexecuted.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `536617eca420a9f3ab3dd1cc9ae8dc12fc8635cf`.
- `runtime/src/task.rs`: `79c3843a383f0b364d5b7f25d59931ab3b399ba5`.
- `runtime/README.md`: `314bd9568ff5c02e521b37ddd4213eb999be8270`.
- `NEXT_CHAT_PROMPT.md` before this append: `133eca6a8e0937e87af53c77318e44681febcd5b`.

Progress remains **54/86 (63%)**. The user explicitly wants all implementation/source work completed before any Cargo run; afterwards free DeepSeek will run formatting/check/test/build and report issues for iterative fixes until its token budget is exhausted. Do not run Cargo or CI now. Keep all existing branch, main, local-work, CI-date, and retail-data guardrails.


## Small task 6 — integrated 16-bit task-gate entry and NT IRET round trip — 2026-12-23

The prior checkpoint already had separate tests for 16-bit task-gate entry and 16-bit-to-32-bit NT IRET. Combined them into one round-trip regression inside `idt_task_gate_enters_16_bit_tss_and_pushes_error_code`:

1. Deliver an IDT task gate into an available 16-bit TSS from an active 32-bit task, including a 16-bit error-code push.
2. Verify incoming Busy16 TR, 16-bit IP/SP, backlink to outgoing selector `0x28`, and outgoing Busy32 retention during nested task entry.
3. Execute NT IRET from the 16-bit task and verify the original Busy32 task is restored, NT is cleared, outgoing 32-bit descriptor remains Busy32, and the abandoned 16-bit task descriptor becomes Available16.
4. Verify the 16-bit task backlink remains `0x28` after the return.

The first assertion draft expected the 16-bit descriptor to remain busy after IRET. Corrected it to `0x81` (Available16), matching the IRET outgoing-BUSY-clear rule; the 32-bit backlink task remains `0x8b` (Busy32) and is not cleared. Also corrected the restored code selector expectation to `0x08`, which is the `Cpu::new` flat code selector used by the outgoing task.

Commits:
- `6cb889ec0085c684daffb797b8a1f2b0cd89b854` — adds integrated 16-bit task-gate/NT-IRET round-trip assertions.
- `342e2e66cece9ef4e7775e96de48af357ab16c0c` — corrects restored outgoing code selector expectation.
- `19df4db4dcd7657ee4e746f6e97615b1ff8b5c1b` — asserts the abandoned 16-bit TSS becomes Available16 after IRET.
- `9ca3ccd6277e58540a8019e5d863726accca5019` — documents integrated round-trip source coverage.

This is a source-level test addition only. It has **not** been compiled or run, per the user's explicit plan to defer all Cargo work until implementation is complete and then use free DeepSeek for the Cargo formatting/check/test/build loop. Do not run Cargo or CI during the implementation phase. Before adding another broad feature, the next small task should inspect the 16-bit task-return implementation and add narrow tests for backlink selector validation and fault mapping (null backlink, LDT backlink, not-present/busy/available wrong-type target), avoiding duplicate coverage already present in `nt_iret_from_16_bit_task_returns_to_busy_32_bit_backlink_task`.

Fresh blob fingerprints:
- `runtime/src/cpu.rs`: `193f47ac9ea21cf4b8f2657737e5a6f42054c32f`.
- `runtime/src/task.rs`: `79c3843a383f0b364d5b7f25d59931ab3b399ba5`.
- `runtime/README.md`: `64044687349370239fea2afa3c16b9fe1efd4b88`.
- `NEXT_CHAT_PROMPT.md` before this append: `f0578c616c5736aadf8f415a4805827794090761`.

Progress remains **54/86 (63%)**. The user wants implementation completed first; only then should free DeepSeek run `cargo fmt --check`, `cargo check --all-targets`, `cargo test --all-targets`, and `cargo build --release`, iterating on reported issues until its token budget is exhausted. No CI before 2027-01-01. Only `runtime/v0-bootstrap`; never modify `main`; preserve local work/stashes; no reset/rebase/force-push; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## 2026-12-23 audit follow-up — 16-bit TSS inclusive limit

- Corrected the minimum 16-bit TSS descriptor limit to `TaskState16::BYTE_LEN - 1` (`0x2b`), because segment limits are inclusive and the 44-byte image occupies offsets `0x00..=0x2b`.
- Changed the short-TSS rejection regression from limit `0x2b` to `0x2a`.
- Added a boundary regression proving that an exactly 44-byte mapped TSS with descriptor limit `0x2b` passes the incoming readability probe.
- Reconciled the runtime README paging summary with the existing PSE 4 MiB page implementation; PAE remains unsupported.
- This is a source/documentation-only change. Cargo formatting, check, tests and release build remain intentionally deferred until the implementation phase is complete, per user instruction. No CI was run.
- Next small implementation task: add focused 16-bit NT-IRET backlink selector validation tests (null selector, LDT selector, non-present descriptor, wrong TSS type/busy state), checking exact #TS/#GP/#NP error codes and that outgoing task state is not modified before the specified validation point.


## Phase A progress — NT IRET backlink validation regressions — 2026-12-23

Added `nt_iret_backlink_validation_reports_exact_faults_before_outgoing_save` in `runtime/src/cpu.rs`. The source-only regression covers five 16-bit NT-IRET backlink cases:

- Null backlink selector -> #TS(0).
- LDT/TI backlink selector -> #TS(selector).
- Non-present busy 32-bit TSS backlink -> #NP(selector).
- GDT data descriptor instead of a TSS -> #TS(selector).
- Available (not busy) TSS backlink -> #TS(selector).

For every case it asserts the exact typed guest fault, unchanged architectural CPU state and TR, and byte-for-byte preservation of the outgoing 16-bit TSS. This exercises the validation boundary before task-return metadata or outgoing task state is committed.

Commit: `08cc589616c8c92c489dcdbe1cdaa016937fd156` — `test: cover NT IRET backlink validation faults [skip ci]`.

No Cargo command or CI was run. The new test is source-only and awaits the user's planned DeepSeek validation pass.

### Phase A/B audit snapshot

- A1 (16-bit TSS inclusive minimum limit): implemented and regression added.
- A2 (NT-IRET backlink selector validation): focused source regression added; still requires compilation/runtime validation.
- B1 (reserved-bit faults), B2 (U/S and R/W), B3 (CR0.WP), and B4 (accessed/dirty bits): the non-PAE walker already contains these behaviours and unit coverage.
- B5 (page-fault exception delivery): typed #PF delivery path and vector/error-code coverage exist; end-to-end fault-trigger-to-IDT coverage still needs review.
- B6 (CR3 on task switch): incoming 32-bit TSS CR3 is loaded after segment validation when paging is enabled; verify switching semantics with focused tests.
- B7 (cross-page accesses): scalar reads span translated pages; writes preflight all translations before mutation; guest-I/O writes have corresponding cross-page fault coverage.
- CR4.PSE 4 MiB pages are implemented in `paging.rs`; PAE remains unsupported. Do not reimplement PSE. The paging test `pse_mode_allows_4k_pages_but_rejects_large_pdes` currently rejects a large PDE with reserved bit 13 set (0x2087), which is correct; its name/message should be clarified to say it rejects reserved large-page bits, not all large pages.

Next Phase A task: A3, add explicit fault-precedence tests for busy/present/available incoming TSS descriptors across CALL/JMP/INT/NT-IRET. Then proceed through A4-A7. For Phase B, focus on end-to-end #PF delivery and CR3/task-switch/cross-page boundary verification rather than duplicating already implemented walker features.

Guardrails unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local work; no reset/rebase/force-push; no Cargo validation until implementation freeze and the planned DeepSeek run; no CI before 2027-01-01; every commit message ends `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Phase A progress — task-switch fault precedence — 2026-12-23

Added `task_switch_busy_and_presence_fault_precedence_matches_transfer_reason` in `runtime/src/cpu.rs`. It asserts the exact architectural fault for:
- CALL to a busy TSS -> #GP(selector).
- JMP to a busy TSS -> #GP(selector).
- Task-gate/interrupt task switch to a busy TSS -> #TS(selector).
- NT IRET to a non-present busy TSS -> #NP(selector).
- NT IRET to an available rather than busy TSS -> #TS(selector).

Each case also verifies TR remains on the outgoing task and the outgoing TSS bytes remain unchanged, proving descriptor validation precedes outgoing task-state save.

Commit: `c5941cd9c879d5fc4be266d14adc3f33679352f6` — `test: cover task switch fault precedence [skip ci]`.

This is source-only coverage; Cargo formatting/check/tests/build remain deferred. A2 and A3 now have focused regression coverage, pending the later DeepSeek validation run.

Phase A/B source inventory from the current branch:
- Existing A4 foundations: 16-bit SPn/SSn reads and 32-bit ESPn/SSn reads; ring-3 interrupt gate stack-switch test currently exercises the 32-bit TSS path. Add an integrated 16-bit TSS privilege-stack transition test.
- Existing A5/A6 foundations: mixed-width switches, direct/indirect far CALL/JMP, task-gate/NT-IRET round-trip, backlink writes, and BUSY-bit transitions have substantial source coverage. Review VM86 and failure boundaries rather than duplicate happy paths.
- Existing A7 foundation: incoming TSS.T debug trap is covered after task-gate error-code push; still verify remaining task-switch debug-register side effects.
- B1-B4 are implemented and unit-tested in `paging.rs`: 386 reserved bits, U/S and R/W permissions, CR0.WP, accessed/dirty updates, including PSE large-page rules.
- B5 has typed #PF vector/error-code delivery coverage; still add a test where a real translated guest memory access raises #PF and the execution loop delivers it through IDT.
- B6 has `committed_task_switch_loads_incoming_registers_cr3_and_segment_caches` plus paging-disabled CR3-read coverage; review failure ordering and verify page-table context changes with an observable post-switch access.
- B7 has cross-page scalar read and write-preflight tests, plus provider-I/O cross-page failure coverage. Expand to 4-byte/word accesses and page-boundary overflow/fault ordering if required.

Next implementation task: A4 integrated ring transition using a Busy16 TSS and its SP0/SS0 fields, then B5 end-to-end page-fault delivery from a real CPU memory access. Continue to avoid duplicate work already present in the branch.


## Phase A progress — integrated 16-bit TSS privilege-stack transition — 2026-12-23

Added `ring3_interrupt_gate_uses_16_bit_tss_sp0_ss0_and_iret_returns` in `runtime/src/cpu.rs`.

The regression configures a Busy16 current TSS with SP0/SS0, enters a 32-bit ring-0 interrupt gate from ring 3, and verifies:
- the 16-bit TSS SP0/SS0 pair supplies the new ring-0 stack;
- the complete 32-bit privilege-transition frame is written at the expected stack address;
- CS/SS and EIP enter the handler correctly;
- the handler's IRET restores the original ring-3 CS/SS, EIP and ESP.

Commit: `c7306c3e6320a086d0a3f7485eeabf877b8edd58` — `test: cover ring transition through 16-bit TSS stack [skip ci]`.

Source-only; not compiled or executed. This fills the integrated 16-bit TSS privilege-stack transition gap (A4) alongside the existing SPn/SSn accessor tests and 32-bit TSS ring-transition test.

Next A tasks: finish A5 mixed-width fault-path matrix, A6 BUSY/backlink edge transitions, and A7 debug-trap side effects. Next B task remains an end-to-end page-fault delivery test initiated by a real translated CPU memory access, rather than calling the IDT delivery helper directly.


## Phase B progress — end-to-end page-fault delivery regression — 2026-12-23

Added `real_paged_memory_access_fault_is_delivered_through_page_fault_idt_gate` in `runtime/src/cpu.rs`.

The test enables paging with an identity-mapped low-memory region, executes a real guest `MOV EAX, [0x8000]` instruction whose target page is absent, and verifies that:
- the memory translation raises a non-present supervisor #PF;
- CR2 receives the faulting linear address (0x8000);
- `Cpu::step` routes the typed fault through IDT vector 14;
- the handler EIP is installed and the exception frame contains error code 0, faulting EIP 0x4000, and CS 0x08;
- pending guest-fault state is cleared after successful delivery.

Commit: `6edbb499637e553dc65eba98620196f3a5730f01` — `test: cover end-to-end paged guest page fault delivery [skip ci]`.

Source-only; not compiled or executed. This closes the previous gap where page-fault delivery coverage called the IDT delivery helper directly rather than triggering #PF through an actual paged CPU memory access.

Phase B status remains: B1-B4 are already implemented and have unit coverage; B5 now has an end-to-end regression; B6 has CR3-load coverage but still needs a post-switch observable translation test; B7 has cross-page scalar read/write-preflight coverage. Continue with a post-task-switch CR3 mapping test and broader cross-page widths.


## Phase B progress — observable CR3 switch during task change — 2026-12-23

Added `task_switch_cr3_change_selects_the_incoming_page_directory` in `runtime/src/cpu.rs`.

The regression builds two non-PAE page directories that identity-map the GDT/TSS/runtime structures but map linear page 0x9000 differently (old CR3 -> physical 0xA000; incoming CR3 -> physical 0xB000). It performs a real task-switch preparation, metadata commit and incoming-state load from a 32-bit TSS carrying the new CR3, then verifies:
- the old page directory is active before switching;
- the incoming CR3 is loaded from TSS offset 28;
- TR changes to the incoming task;
- the same linear address translates to the new physical page after the switch;
- a guest read returns data from the new physical mapping.

Commit: `d1221e9ecadd8e8f49ad8cdc56def32eeba7eeb3` — `test: verify task switch changes paging context [skip ci]`.

Source-only and intentionally unexecuted. This supplements existing CR3 field-load and paging-disabled tests with an observable translation-context assertion.


## Phase A/B implementation batch checkpoint — 2026-12-23

This batch added four focused CPU regressions and recorded each in this handoff:

1. `08cc589616c8c92c489dcdbe1cdaa016937fd156` — NT-IRET backlink validation: null, LDT, not-present busy TSS, wrong descriptor class, and available-not-busy TSS; exact #TS/#NP faults and no outgoing TSS mutation.
2. `c5941cd9c879d5fc4be266d14adc3f33679352f6` — task-switch busy/present fault precedence for CALL/JMP/INT/NT-IRET; exact #GP/#TS/#NP and no outgoing TSS save.
3. `c7306c3e6320a086d0a3f7485eeabf877b8edd58` — ring-3 interrupt entry through a Busy16 TSS SP0/SS0 pair, 32-bit privilege frame, and IRET restoration.
4. `6edbb499637e553dc65eba98620196f3a5730f01` — real paged guest load from an absent page, automatic #PF delivery through IDT vector 14, CR2, error code and saved fault EIP.
5. `d1221e9ecadd8e8f49ad8cdc56def32eeba7eeb3` — observable CR3 task-switch test: same linear page resolves to different physical pages before and after incoming TSS load.

The corresponding handoff-only commits are:
- `81aacd5951128ba8505ee1c216ca9dfd482dbd59` — A2 backlink validation note.
- `fe39edb18b16dc7f918a0bed0625a9b1f9567b97` — A3 fault-precedence note and source inventory.
- `ec722a09a17ff821da599d6fe03e66bbf15afd2e` — A4 16-bit TSS privilege-stack note.
- `d4c6a3463aa97a2b668416e879a45fa07f72ab11` — B5 end-to-end page-fault note.
- `696fb2674494b700ec87d7f9281b2e0afd45ea49` — B6 observable CR3 note.

### Current Phase A/B status — source audit only

**Phase A**
- A1: 16-bit TSS inclusive minimum limit corrected; exact-boundary and short-limit regressions exist.
- A2: backlink selector/type/presence cases now have exact fault/no-mutation coverage.
- A3: busy/present precedence now has transfer-reason coverage.
- A4: 16-bit TSS SP0/SS0 is exercised through an actual ring-3 to ring-0 interrupt transition and IRET.
- A5: mixed-width 16/32-bit switching and several partial-load/short-limit/page-fault boundaries have existing tests. Remaining work is a systematic mixed-width failure matrix, not the basic switch paths.
- A6: CALL/JMP/INT/IRET backlink and BUSY-bit transitions have existing source coverage; remaining work is edge-case review.
- A7: incoming TSS.T debug trap after task-gate error-code push is covered; remaining work is side-effect/order verification for debug registers and VM86 interactions.

**Phase B**
- B1: 386 reserved-bit checks exist for PDE/PTE and 4 MiB PDE formats.
- B2: PDE/PTE U/S and R/W permission combination checks exist.
- B3: CR0.WP supervisor-write behaviour exists.
- B4: PDE/PTE accessed and dirty updates exist.
- B5: added real memory-fault-to-IDT #PF regression.
- B6: added observable new-CR3 page translation after task switch.
- B7: cross-page scalar read and preflighted write paths already have regressions; broaden width/fault-boundary coverage if further audit identifies a gap.
- PSE 4 MiB pages are implemented and tested; PAE is intentionally unsupported.

**Validation is still deferred.** No Cargo fmt/check/test/build was run and no CI was triggered. All newly added tests are source-only until the planned DeepSeek validation pass. Current source scan finds 306 CPU test functions (textual count only; not evidence they compile or pass).

The branch compare against baseline `9ca3ccd6277e58540a8019e5d863726accca5019` reports `runtime/v0-bootstrap` ahead by 15 commits and behind by 0. Changes remain limited to `runtime/src/cpu.rs`, `runtime/src/task.rs`, `runtime/README.md`, and `NEXT_CHAT_PROMPT.md`. Do not touch `main`; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends `[skip ci]`; keep the retail executable/assets/saves and Wine prefix read-only.

Next work: finish the A5 mixed-width failure matrix and A6/A7 edge audits, then broaden B7 access-width coverage. After the implementation freeze, hand the branch to free DeepSeek for `cargo fmt --check`, `cargo check --all-targets`, `cargo test --all-targets`, and `cargo build --release`, fixing issues from that run.


## Phase A progress — mixed-width TSS limit failure boundaries — 2026-12-23

Added `mixed_width_switch_limit_faults_preserve_16_bit_outgoing_tss` in `runtime/src/cpu.rs`. It covers both sides of a 16-bit-to-32-bit task switch:
- An outgoing Busy16 TSS one byte shorter than its architectural minimum produces #TS(0x28).
- An incoming Available32 TSS one byte shorter than its required image produces #TS(0x30).

Both cases assert the outgoing 16-bit TSS remains byte-for-byte unchanged and TR remains on the outgoing Busy16 task. This exercises validation ordering across mixed-width task switching.

Commit: `defe1c2246ae04038f52845b07c5e2cd4d34d0aa` — `test: cover mixed-width TSS limit fault boundaries [skip ci]`.

Source-only and unexecuted. This adds A5 mixed-width fault-boundary coverage; the full matrix still needs review for page faults during mixed-width outgoing saves/incoming loads and partial commits.


## Phase B progress — 32-bit scalar access across page boundaries — 2026-12-23

Added `scalar_dword_read_and_write_span_two_translated_pages` in `runtime/src/cpu.rs`. The test maps adjacent linear pages to separate physical pages and verifies a four-byte scalar read and four-byte write spanning the page boundary. It checks byte ordering and that the write reaches both translated physical frames.

Commit: `c9d0ef78908d2d6a8fac8208fa28eb8bb7a48b42` — `test: cover dword accesses across paging boundaries [skip ci]`.

Source-only and unexecuted. This broadens B7 beyond the existing two-byte scalar read/write-preflight coverage.


## Phase A/B follow-up — mixed-width and dword page-boundary coverage — 2026-12-23

Two additional source-only regressions were added after the prior batch checkpoint:

- `defe1c2246ae04038f52845b07c5e2cd4d34d0aa` — `mixed_width_switch_limit_faults_preserve_16_bit_outgoing_tss`: checks both an undersized outgoing Busy16 TSS (#TS(0x28)) and an undersized incoming Available32 TSS (#TS(0x30)) in a 16-to-32-bit switch, with no outgoing TSS mutation.
- `c9d0ef78908d2d6a8fac8208fa28eb8bb7a48b42` — `scalar_dword_read_and_write_span_two_translated_pages`: checks four-byte reads and writes across two distinct translated physical pages.

Handoff commits:
- `a556d40aff8e58eaeb70387624b781b34ade3498` — records mixed-width TSS limit fault coverage.
- `68209cb4560f938c2e71c8c31e202af779b5b883` — records dword cross-page access coverage.

Latest branch source audit:
- `runtime/src/cpu.rs`: blob SHA `c9977d20ceff1e0355f98a20f4eea0b2c57b211b`, 18,347 lines, 308 `#[test]` functions (textual count only).
- `NEXT_CHAT_PROMPT.md`: blob SHA `23351b4331cdf5692882e74791c056eb9ce0a989`.
- Compare against `9ca3ccd6277e58540a8019e5d863726accca5019`: branch ahead 20, behind 0; changed paths remain CPU source, task model, README, and handoff only.

No Cargo commands, test execution, release build, or CI were run. Do not mark source-only regressions as passing until DeepSeek validation executes them. Macro progress remains unchanged until that validation checkpoint. Continue Phase A5 mixed-width partial-fault matrix and A6/A7 edge audits; then review any remaining B5-B7 gaps. Preserve all branch and retail-data guardrails.


## Parallel Phase A/B continuation — 2026-12-23

User requested both phases continue in parallel and asked for percentages again. Work is interleaved across A and B. Percentages below measure source implementation + targeted regression coverage, not validated runtime correctness. No Cargo validation has been run.

### New Phase A work

1. `3db6850539d8e8c445b3406186119cdb1af628d3` — `test: verify task switch debug register side effects [skip ci]`.
   - Added `task_switch_clears_local_debug_enables_but_preserves_global_controls`.
   - Verifies task switch clears DR7 local breakpoint enables and LE while preserving global enables, GD, and RW/LEN control fields.

2. `103d89b22388e25f385f7485a5a4e82e8bd4ee1f` — `fix: preflight outgoing TSS busy descriptor before switch commit [skip ci]`.
   - Found a real ordering hazard in `commit_task_switch_metadata`: outgoing BUSY descriptor type was not validated during preflight, while its later BUSY clear occurred after incoming BUSY state, TR, and CR0.TS had been committed. A stale/corrupted outgoing GDT descriptor could therefore fault after partial task-switch commit.
   - Extended `preflight_tss_descriptor_busy_write` to validate selector table, descriptor class, presence, and expected available/busy type before the commit point, in addition to write translation/permission.
   - Incoming descriptors are checked against their expected available type; outgoing descriptors are checked against their expected busy type.
   - Added `outgoing_tss_busy_type_mismatch_faults_before_incoming_busy_commit`, asserting #GP(selector), unchanged incoming descriptor, unchanged TR/CPU state/CR0.TS, and the architecturally earlier outgoing TSS save.
   - This is an implementation fix, not merely extra coverage.

3. `2843f058b9b1f51bbccd1f55d1614ad32a765082` — `test: cover mixed-width incoming TSS page fault ordering [skip ci]`.
   - Added `mixed_width_incoming_16_bit_tss_page_fault_follows_outgoing_save`.
   - A Busy16 outgoing task saves its 16-bit state; the incoming Available16 TSS crosses from a mapped page into an absent page. The test checks #PF/CR2, visible outgoing save, and unchanged architectural TR/state/CR0.

### New Phase B work

4. `302c6e565e27476219d0e300086e18610b95fbb7` — `test: cover atomic cross-page write under CR0 WP [skip ci]`.
   - Added `cross_page_dword_write_is_atomic_when_wp_rejects_second_page`.
   - A four-byte write spans a writable first page and a present read-only second page with CR0.WP enabled. The test asserts #PF error code 0b011, CR2 at the first denied byte, and no mutation of either physical page.

### Current progress estimates

These are explicitly source-level estimates, not passing-test percentages:
- Phase A: **82%** — A1-A4 have targeted coverage; A5 now covers short-limit and incoming-page-fault ordering across widths; A6 has a BUSY-preflight implementation fix and regression; A7 now checks DR7 task-switch side effects. Remaining work is edge coverage/audit for mixed-width fault sequencing, BUSY/backlink commit edges, and VM86/debug-trap interaction.
- Phase B: **98%** — B1-B4 already have paging-walker implementation/tests; B5 has end-to-end real #PF delivery; B6 has observable CR3 switching; B7 now covers cross-page dword read/write and an atomic WP-denied write. Remaining work is final fault-priority/exception-delivery review and any uncovered boundary case.
- Combined A+B: **90%** (rounded from equal weighting of the phase estimates).
- Validation: **not started** by design. The 308+ CPU test functions are source inventory only; all new tests remain unexecuted.

The prior phase batch commits and progress notes remain valid. All commits target only `runtime/v0-bootstrap`, with `[skip ci]`. Do not touch `main`; no reset/rebase/force-push; no CI before 2027-01-01; no Cargo commands until the agreed implementation freeze and DeepSeek validation pass. Retail EXE/assets/saves and Wine prefix remain read-only.

### Next parallel work

- Phase A: review the remaining A6 failure ordering (particularly nested-task IRET BUSY clear and descriptor faults), then test TSS.T/debug-trap behaviour when entering VM86 and confirm DR6.BT/DR7 effects.
- Phase B: review nested #PF delivery and double-/triple-fault escalation with real page-table faults, and inspect cross-page instruction fetch/read error-code bits.
- Keep alternating one bounded A task and one bounded B task; update this handoff after each meaningful batch.


## Parallel Phase A/B continuation — additional A6/A7 and B5/B7 coverage — 2026-12-23

New source commits after the previous checkpoint:

- `3db6850539d8e8c445b3406186119cdb1af628d3` — A7: `task_switch_clears_local_debug_enables_but_preserves_global_controls`. Checks task-switch clearing of DR7 L0-L3 and LE while preserving G0-G3, GD, and RW/LEN fields.
- `103d89b22388e25f385f7485a5a4e82e8bd4ee1f` — A6 implementation fix: BUSY-state preflight now validates selector class/table, descriptor type, presence, and expected available/busy state before commit. Added `outgoing_tss_busy_type_mismatch_faults_before_incoming_busy_commit` to prevent a stale outgoing GDT descriptor from causing a fault after incoming BUSY/TR/TS commit.
- `be5a504ee54bbac52cceb3504fa3af20df5bbce7` — ensures descriptor lookup errors in BUSY preflight become typed #GP when no more specific guest fault was already raised.
- `2843f058b9b1f51bbccd1f55d1614ad32a765082` — A5: `mixed_width_incoming_16_bit_tss_page_fault_follows_outgoing_save`, covering a Busy16 outgoing task and an incoming Available16 TSS whose final byte is on an absent page.
- `c426e222537efb7b8068fb34c16409d8113e060c` — corrected the mixed-width TSS test's CR2 expectation: readability preflight probes the first dynamic field and final TSS byte, so the expected fault address is `incoming.base + TaskState16::MIN_LIMIT`, not the first unmapped byte of the page.
- `302c6e565e27476219d0e300086e18610b95fbb7` — B7: `cross_page_dword_write_is_atomic_when_wp_rejects_second_page`; verifies #PF error code 0b011, CR2, and no partial mutation when CR0.WP denies the second page of a dword write.
- `3615683f59e0d0e49dbee7b2cd3a43d02f1e0f45` — B5: `real_page_fault_during_page_fault_gate_fetch_escalates_to_double_fault`; triggers a real #PF with a missing #PF IDT gate page, then verifies #DF vector 8 is delivered from a mapped descriptor, with error code 0 and the original faulting EIP.

The new B5 test complements existing #DF pairing, nested contributory-fault, and triple-fault tests. It exercises the actual page walker during exception-gate lookup rather than only calling the exception-delivery helper.

### Updated phase estimates (source implementation + targeted regression coverage)

- Phase A: **86%** — A1-A4 covered; A5 now has mixed-width limit and incoming-page-fault cases; A6 has a preflight implementation fix and stale-BUSY regression; A7 checks DR7 task-switch side effects. Remaining: VM86 + TSS.T/#DB interaction, remaining BUSY/IRET partial-fault ordering, and review the mixed-width matrix for missing width/direction combinations.
- Phase B: **99%** — B1-B4 existing walker coverage; B5 real #PF delivery plus real #PF-to-#DF escalation; B6 observable task-switch CR3; B7 dword cross-page reads/writes and atomic WP-denied writes. Remaining: final review of instruction-fetch page-fault bits and any uncovered cross-page widths.
- Combined A+B: **93%** (equal weighting, rounded).
- Validation: **0% / not started by design**. Do not call these tests passing until DeepSeek runs the agreed Cargo validation after implementation freeze.

Latest source audit before this note counted 312 CPU test functions; this is a textual inventory only. Continue alternating Phase A and Phase B tasks. Keep all branch/CI/retail-data guardrails unchanged.


## Parallel Phase A/B continuation — VM86 debug trap and nested #PF escalation — 2026-12-23

Additional source-only commits:

- `3615683f59e0d0e49dbee7b2cd3a43d02f1e0f45` — B5: `real_page_fault_during_page_fault_gate_fetch_escalates_to_double_fault`. A real guest data #PF occurs, then the #PF gate lookup itself faults because its IDT page is absent; the #DF gate remains mapped and receives vector 8 with error code zero.
- `a02a5a079c28d930aa7c2b6c20903abb2aab7ad8` — A7: `vm86_task_debug_trap_enters_ring_zero_with_full_vm86_frame`. Switches into a VM86 task with TSS.T set, then confirms the scheduled #DB transitions to ring 0 using ESP0/SS0, clears VM in the handler, and pushes/restores the VM86 frame including EIP, CS, EFLAGS, ESP, SS, ES, DS, FS, GS. DR6.BT remains set.
- The earlier mixed-width incoming-TSS page-fault test's CR2 assertion was corrected in `c426e222537efb7b8068fb34c16409d8113e060c`: the TSS readability probe touches the final byte, so CR2 is the final-byte linear address.

### Current source-level progress

- Phase A: **90%**. A7 now includes DR7 local/global control semantics and VM86 TSS.T/#DB delivery. A6 now validates expected descriptor type/presence before BUSY commit, with a stale outgoing descriptor regression. Remaining: exhaustive task-return BUSY-clear/page-fault ordering and any uncovered mixed-width switch permutations.
- Phase B: **99%**. Real #PF delivery, real #PF→#DF escalation, CR3 context switching, PSE/permission/accessed/dirty walker coverage, cross-page dword success and WP-denied atomic failure are covered in source. Remaining: inspect instruction-fetch fault error bits and final corner-case audit.
- Combined A+B: **95%** (equal weighting, rounded).
- Validation: **not started**; these are not passing-test claims. Do not run Cargo commands until implementation freeze and the planned DeepSeek validation loop.

Latest source additions remain uncompiled/unexecuted. Continue with one bounded A task and one bounded B task per iteration, preserving all branch, no-CI, and retail-data constraints.


## Parallel Phase A/B continuation — NT IRET BUSY ordering and instruction-fetch #PF — 2026-12-23

Additional source-only commits:

- `985e41dfec3d3be284468ae3cd506823617b2e86` — A6: `nt_iret_outgoing_busy_mismatch_faults_before_return_task_commit`. Verifies nested-task IRET rejects a stale outgoing descriptor whose GDT type no longer matches Busy32 before the backlink task, TR, or CR0.TS is committed; outgoing task-state save remains visible in the architecturally earlier phase.
- `b323a53a6d4339fc5ebe8033b916b646b1fa5267` — B5: `instruction_fetch_page_fault_uses_read_error_code_and_faulting_eip`. Executes from a non-present paged instruction page, verifies CR2, #PF error code 0 (386 has no instruction-fetch error bit), and saved EIP equal to the faulting instruction address.

Phase A now has explicit BUSY preflight regression coverage for both JMP and NT-IRET paths, plus VM86 TSS.T debug-trap delivery. Phase B now has both data-access and instruction-fetch page-fault delivery, as well as a real nested #PF-to-#DF escalation test.

Current estimate (source implementation + targeted regression coverage):
- Phase A: **92%** — remaining work is a final review of task-return partial commits and any uncovered mixed-width direction/fault cases.
- Phase B: **100%** — source coverage now includes walker semantics, end-to-end data and instruction-fetch #PF, #DF escalation, task-switch CR3, and cross-page dword success/failure atomicity.
- Combined A+B: **96%** (equal weighting, rounded).
- Validation: **0% / not started**. Do not interpret implementation coverage as test pass rate; all new tests remain unexecuted pending implementation freeze and DeepSeek validation.


## Parallel Phase A/B continuation — final mixed-width outgoing-save boundary — 2026-12-23

Added `896deb1c9af1b3c0f96014d8125efb1dfd541c5f` — `test: cover partial 16-bit TSS save page fault [skip ci]`.

Regression: `outgoing_16_bit_tss_partial_save_fault_keeps_earlier_field`.
- Uses a Busy16 outgoing TSS positioned so its EIP field fits at the end of a mapped page, while the next dynamic field (EFLAGS) begins on an absent page.
- Expects a supervisor write #PF with error code 0b010 and CR2 at the first inaccessible field.
- Confirms the earlier EIP save remains visible, the next field remains untouched, and architectural EIP/TR remain unchanged.
- This complements the existing 32-bit partial-save test and the incoming 16-bit TSS read-fault test.

Latest Phase A/B estimate:
- Phase A: **94%** — mixed-width partial outgoing/incoming page-fault boundaries now cover 16-bit and 32-bit directions; A6 includes JMP and NT-IRET stale-BUSY preflight; A7 includes protected-mode and VM86 TSS.T debug traps plus DR7 local/global semantics. Remaining work is a final source-level audit of nested-task IRET fault ordering and edge cases, not a missing primary path.
- Phase B: **100%** source implementation/targeted coverage — B1-B7 are covered, including data/fetch #PF and #PF→#DF escalation.
- Combined: **97%** (equal weighting, rounded).
- Validation remains **0% / not started** by explicit plan. No Cargo fmt/check/test/build and no CI. Source tests are not represented as passing.

Keep the phase percentages distinct from the wider Recoil macro tracker (previously 54/86, 63%). All changes stay on `runtime/v0-bootstrap`; no `main`, no reset/rebase/force-push, no CI before 2027-01-01, and every commit message ends `[skip ci]`.


## Parallel Phase A/B continuation — nested IRET backlink fault and paging A-bit boundary — 2026-12-23

Additional source-only commits:

- `4c850c7fbfbc3edb429c6f02d608423d97d931b6` — Phase A: `nt_iret_backlink_page_fault_precedes_outgoing_tss_save`.
  - Exercises the actual NT-IRET path with paging enabled and the current TSS backlink page absent.
  - Verifies the backlink read raises a non-present supervisor #PF at CR2=0x8000 before the outgoing TSS save or any TR/CPU/CR0.TS mutation.
  - This fills a fault-ordering gap before `prepare_task_switch`, complementing the existing invalid-backlink and outgoing BUSY preflight cases.

- `aa39b2dead04538f4775282b88359dd85d4ea1f4` — Phase B: `page_walk_sets_directory_accessed_before_missing_or_reserved_pte_fault`.
  - Verifies the PDE accessed bit is retained when a later PTE lookup faults as non-present or reserved.
  - Verifies the non-present/reserved PTE itself is not marked accessed.
  - Confirms reserved-PTE page-fault error bits include P=1, W/R=1, RSVD=1 for a supervisor write.

### Current estimates (source implementation + targeted regression coverage only)

- Phase A: **95%** — adds direct NT-IRET backlink-read #PF ordering coverage before outgoing save. Remaining work is final fault-precedence review and source-level completeness review; no claim of architectural validation.
- Phase B: **100%** — adds a focused PDE/PTE accessed-bit fault-boundary regression on top of the existing paging and end-to-end #PF coverage.
- Combined A+B: **98%** (equal-weight rounded estimate).
- Validation: **0% / not started**. No Cargo formatting, check, tests, release build, or CI was run.

The new tests are source-only and unexecuted. Keep the implementation/validation percentages separate. Continue the final Phase A fault-ordering audit alongside Phase B final paging-walker review. Preserve branch `runtime/v0-bootstrap`, no `main`, no reset/rebase/force-push, no CI before 2027-01-01, and `[skip ci]` on every commit.

- `7385987b464838d9c2a118734184f19f47611476` — Phase B documentation audit: corrected stale `paging.rs` comments that said PSE large pages were unsupported. The implementation already supports 4 MiB PSE pages; the docs now accurately describe both 4 KiB and 4 MiB paths. No runtime behavior changed.


## Parallel Phase A/B continuation — NT-IRET descriptor-fetch fault and PSE A/D semantics — 2026-12-23

New source-only regressions:

- `c23c94642d11cc399a9a1e7c54702a528a78086b` — Phase A: `nt_iret_backlink_descriptor_page_fault_precedes_outgoing_tss_save`.
  - Runs the real NT-IRET path with the backlink selector present in the current TSS, but places the GDT descriptor page on an absent linear page.
  - Confirms descriptor lookup raises a non-present supervisor #PF at CR2=0x8030 before outgoing TSS state is saved, and before TR/CPU/CR0.TS mutation.
  - Complements the prior missing-backlink-page test: one covers the backlink selector read, this one covers the subsequent descriptor fetch.

- `2488ce9ae844587c38820873f6107b6f35cc8e19` — Phase B: `pse_large_page_sets_accessed_but_not_dirty_on_protection_fault`.
  - Confirms a denied supervisor write to a read-only 4 MiB PSE page sets PDE.A but not PDE.D.
  - Then disables CR0.WP and confirms the supervisor write succeeds and PDE.D becomes set.
  - Adds large-page A/D fault-ordering coverage complementary to the existing 4 KiB PDE/PTE case.

### Current source-level estimates

- Phase A: **96%** — now covers NT-IRET faulting while reading the backlink and while fetching its GDT descriptor, both before outgoing save. Remaining: final review of mixed-width nested return and task-state commit boundaries.
- Phase B: **100%** — adds explicit 4 MiB PSE A/D semantics on permission failure and successful supervisor write; all listed B1-B7 implementation areas have targeted source coverage.
- Combined A+B: **98%** (equal-weight rounded).
- Validation: **0% / not started**. These tests remain uncompiled and unexecuted; do not describe them as passing.

No Cargo commands or CI were run. Continue alternating bounded Phase A and Phase B audits, preserve `runtime/v0-bootstrap`, do not touch `main`, do not reset/rebase/force-push, and keep `[skip ci]` on every commit.

## Implementation-first mode — validation deferred by user — 2026-12-23

The user explicitly chose to prioritise implementation speed over running validation during the current Phase A/B implementation push.

Operating policy until the user changes it:
- Continue implementing Phase A (task switching) and Phase B (paging) in parallel.
- Do **not** run `cargo fmt`, `cargo fmt --check`, `cargo check`, `cargo test`, `cargo build`, runtime probes, or CI during this implementation-first phase.
- Do not spend time writing tests as a substitute for implementation. Add tests later during the dedicated validation/coverage pass unless a test is essential to safely define a new behavior.
- Keep a precise list of changed source files, unvalidated code paths, and known risks so validation can be performed as one planned pass after the implementation freeze.
- Never describe unexecuted tests as passing. Validation status remains **deferred / 0%**, separate from source implementation coverage.
- Continue using source inspection and architectural reasoning to guide changes, but label conclusions as unverified until the deferred validation pass.
- Preserve all existing guardrails: only `runtime/v0-bootstrap`; never touch `main`; no reset, rebase, or force-push; no CI before 2027-01-01; every commit message ends with `[skip ci]`; preserve retail files/assets and Wine prefixes.
- Keep Phase A and Phase B percentages as subjective source-implementation estimates only. Do not alter the wider Recoil macro tracker based on this work.

This instruction supersedes earlier handoff notes that asked for immediate targeted tests during each implementation batch. Those tests are deferred, not cancelled.

## Implementation-first batch — shared CR3 validation — 2026-12-23

The implementation-first policy above is now active. No Cargo command, test, runtime probe, or CI was run.

Source changes:
- `c763f1355e9ee894601fac8bc475ca67a8bc16a7` — added `paging::page_directory_base` as the single validator/normalizer for the 32-bit non-PAE CR3 format. It preserves PWT/PCD (bits 3-4), rejects reserved low bits with mask `0x0000_0fe7`, and returns the normalized page-directory base.
- `6c7bee95e2d6d5ceb817a4eb1efa10b65acbc41b` — incoming 32-bit TSS CR3 validation now uses the shared paging helper while retaining the task-switch-specific #GP diagnostic.
- `9f5685e2e4086fc57a546a3adfbbcca34b6facdd` — MOV CR3 uses the same helper, preserving its existing #GP(0) behavior for reserved bits.

This is a consistency refactor across Phase A task switching and Phase B control/paging state; it does not expand the architectural feature set. The source edits are unvalidated and may still contain compile or behavior regressions.

Current estimates remain:
- Phase A: **96%** source implementation/coverage.
- Phase B: **100%** source implementation/coverage.
- Combined A+B: **98%** equal-weight estimate.
- Validation: **deferred / 0%** by explicit user instruction.

Next work remains parallel: finish the Phase A nested-task return/descriptor commit audit and continue Phase B address-translation/control-register edge implementation. Do not add test-only batches during this phase. Preserve all existing branch and CI guardrails.


## Phase A completion — outgoing LDTR save fixed — 2026-12-23

Phase A's remaining source-level gap was found and closed: outgoing task saves did not stage or write the LDTR selector, despite the incoming task-load path restoring it and an existing 32-bit save regression already expecting it at TSS offset 96.

Source changes on `runtime/v0-bootstrap`:

- `302db0d315d304522fde7402d11a40ae7dd3a211` — outgoing 16-bit and 32-bit task-state staging now captures `self.ldtr.selector` at TSS offsets 42 and 96 respectively. The save paths now write those fields in architectural TSS order. The 16-bit save regression now checks that LDTR is written rather than preserved as static data.
- `c50e50ba92671ad3a9bda3d3f6f2dad141551e8b` — corrected the `TaskState16` ownership comment: privilege-stack fields remain task-image-owned, but LDTR is part of the processor-saved dynamic state.
- `423e1caa99ee8cb030f3e7b4a6108ac7da8941d9` — corrected the 32-bit TSS save comment to distinguish the dynamic LDTR selector from static CR3, I/O-map base, and reserved fields.

Source-level review confirms:
- 16-bit outgoing save stages and writes LDTR at offset 42.
- 32-bit outgoing save stages and writes LDTR at offset 96.
- Incoming 16-bit and 32-bit task-load paths already read and install LDTR.
- Existing 32-bit save coverage asserts offset 96; the 16-bit save coverage now asserts offset 42.
- Partial-save behavior remains field-ordered: LDTR is the final dynamic field in both formats, after the segment selectors.

### Phase estimates after Phase A source completion

- Phase A task switching: **100%** source implementation/targeted coverage.
- Phase B paging: **100%** source implementation/targeted coverage.
- Combined A+B: **100%** equal-weight source estimate.
- Validation: **deferred / 0%**. No Cargo formatting, check, tests, build, runtime probe, or CI was run. The changed Rust source and adjusted regressions remain uncompiled and unexecuted; 100% here is not a correctness or test-pass claim.
- Wider Recoil macro tracker remains unchanged at **54/86 (63%)**.

### Validation freeze queue

The implementation-first policy remains active until the user explicitly starts validation. At the eventual validation pass, include:
- `runtime/src/cpu.rs`: 16-bit and 32-bit outgoing TSS save/staging, LDTR offsets 42/96, nested-task IRET, BUSY descriptor preflight/commit, mixed-width task switching, VM86/TSS.T debug trap, and task-switch fault ordering.
- `runtime/src/task.rs`: TSS layout/ownership documentation and descriptor/task-state models.
- `runtime/src/paging.rs` and CR3 call sites: shared non-PAE CR3 validation, page-walk semantics, A/D bits, permissions, cross-page accesses, and exception delivery.
- Run the agreed formatting, test, build, and runtime-probe sequence only after implementation freeze; no CI before 2027-01-01.

Phase A no longer has a known source implementation item outstanding in the current handoff. Preserve all existing guardrails: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit message ends with `[skip ci]`; preserve retail files/assets and Wine prefixes.


## Remaining roadmap audit — Phases C through F — 2026-12-23

The A/B source implementation pass is complete, but the wider runtime roadmap is not complete. The remaining tracks are distinct and must not be collapsed into a single “boot complete” claim:

- **Phase C — exception handling:** architectural fault delivery, error-code handling, IDT gate validation, privilege transitions, nested exception delivery, #DF/triple-fault escalation, and partial-state/fault-priority semantics.
- **Phase D — CPU execution coverage:** remaining 386 instruction families and encodings, operand/address-size overrides, segment and descriptor semantics, implicit memory accesses, breakpoint/debug interactions, string operations, and privileged-instruction fault behaviour.
- **Phase E — independent CPU verification:** compare the supported architectural behaviour against QEMU/Bochs or equivalent independent reference execution. This is verification, not source implementation; it remains deferred under the current implementation-first policy.
- **Phase F — retail runtime integration:** continue from the actual retail entrypoint through CRT/MFC startup, reached Win32 APIs, window/message loop, graphics/input/audio paths, and ultimately gameplay. Do not claim this phase complete until the retail guest reaches and demonstrates gameplay.

### Phase D source change in this batch

- `bb1343aa4f12b46a88f8ff62b7c9bf5b2ee78dfc` — corrected the NOP decoder so a segment-override prefix is ignored when the instruction performs no memory access. Added a focused regression for `FS: NOP`. The existing memory-operand segment-override rejection remains unchanged. This change is source-only and unvalidated.

### Source audit observations

- Phase C already has a substantial implementation foundation in `runtime/src/cpu.rs`: IDT interrupt/trap/task-gate handling; software-vs-fault DPL checks; gate and target descriptor validation; ring transitions and TSS stack selection; VM86 frame handling; error-code pushes; nested-fault classification; #PF-to-#DF escalation; and triple-fault stop behaviour. This does not establish complete architectural coverage. Remaining work is a deliberate fault-priority/partial-state audit, including faults while fetching IDT gates, target descriptors, TSS stack state, and writing old/new privilege frames.
- Phase D remains open. The interpreter has broad instruction coverage, but still contains explicit unsupported-opcode exits and unsupported x87 forms. The current source audit found a 511-method CPU module and numerous explicit unsupported paths; that is not a coverage percentage. Continue from the retail-reached instruction stream and add semantics only where justified by the 386 contract or observed retail path. Do not silently treat an unsupported instruction as a no-op.
- The NOP prefix correction does not change the existing rule that a segment override must be applied to memory operands; the existing `ES: MOV EAX,[EAX]` regression remains a guard against silently ignoring a meaningful override.

### Status and constraints

- Phase A: **100%** source implementation/targeted coverage, unvalidated.
- Phase B: **100%** source implementation/targeted coverage, unvalidated.
- Phase C: **substantial implementation present; not yet declared complete**. Do not invent a percentage until the remaining fault-priority and partial-commit matrix is audited.
- Phase D: **in progress; not complete**. The interpreter still has explicit unsupported instruction families/encodings.
- Phase E: **deferred / 0% verification** under the user's implementation-first policy. No QEMU/Bochs comparison has been run in this batch.
- Phase F: **not complete**. No claim of retail boot, window/message loop, rendered gameplay, or playable state is made.
- Cargo formatting/check/tests/build, runtime probes, and CI remain deferred. The new CPU source and regression are uncompiled and unexecuted.
- Keep the wider Recoil macro tracker unchanged at **54/86 (63%)** until its own criteria are met.

Next implementation push should continue C and D source work in bounded, architecture-grounded batches, using the retail-reached path to prioritize D. After an explicit implementation freeze, perform the full Rust validation pass, then independent E verification, then continue F toward demonstrated gameplay. Preserve the existing guardrails: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends with `[skip ci]`; retail EXE/assets/saves and Wine prefix remain read-only.


## C/D implementation push — nested exception delivery and 386 flag controls — 2026-12-23

This batch advances the remaining source implementation without breaking the implementation-first rule. No Cargo command, test, formatter, build, runtime probe, emulator comparison, or CI was run.

### Phase C — nested exception delivery

- `1012d07d73715eef5d6ab5a493b2c2cf04b30568` — changed `step_inner` exception delivery from a single nested-fault check to a replacement-exception loop. When delivering a guest exception faults:
  - contributory/contributory, contributory/page-fault, page-fault/contributory, and page-fault/page-fault pairs escalate to #DF using the existing `GuestFault::requires_double_fault` matrix;
  - otherwise the exception raised during delivery replaces the original event and is itself delivered instead of being converted into a host-side error;
  - failure while delivering #DF remains a triple-fault stop.
- `72dae5e2f8e42b47b86e8651999c4654d8285f61` — adds `benign_exception_delivery_fault_replaces_original_with_second_exception`. The fixture raises #DE, makes the #DE gate's target selector invalid so delivery raises #GP(0x10), and provides a valid #GP gate. It asserts that #GP is delivered and its error code/frame are visible on the guest stack.

This closes a concrete gap where a non-double-fault pair previously terminated as a host error instead of delivering the second guest exception. The broader IDT/TSS/privilege-frame partial-commit audit remains open, and the new regression is source-only/unexecuted.

### Phase D — integer/control instruction coverage

- `d3ab35282ef349ebd3f91e162668991a8577da82` — implements CMC, CLC, STC, CLI, STI, CLD, and STD. CLI/STI check CPL against IOPL and raise #GP(0) when privileged execution is not permitted.
- `9dccc063f00eedf3f040633f4bf49f6b9d030fbf` — corrects the CMC regression's initial CF state so the expected complement transition is meaningful.
- The same source batch adds coverage for carry/direction flag preservation and CLI/STI privilege denial. These tests have not been run.
- `bb1343aa4f12b46a88f8ff62b7c9bf5b2ee78dfc` — prior NOP/segment-override correction remains part of this phase.

Known limits of this addition: asynchronous external interrupt delivery and the one-instruction STI interrupt shadow are not modeled. This is not complete 80386 coverage; explicit unsupported opcode and x87 paths remain.

### Documentation corrections

- `04e277b66ae9ac3ae7c73695f65f73edf4585ef9` — updates `runtime/README.md` to state that outgoing TSS saves include LDTR, and records the new flag-instruction subset and its interrupt-delivery limits.
- `1dbd08bb0ea3ddb7edcf814be86e07b20d3c48ac` — documents replacement-exception delivery, #DF escalation, and triple-fault termination.

### Status after this push

- Phase A: **100%** source implementation/targeted coverage; unvalidated.
- Phase B: **100%** source implementation/targeted coverage; unvalidated.
- Phase C: **advanced, not complete**. Nested replacement-exception delivery is implemented, but the full IDT, TSS stack, privilege-frame and partial-commit fault matrix remains unaudited/unvalidated.
- Phase D: **advanced, not complete**. NOP prefix semantics and CMC/CLC/STC/CLI/STI/CLD/STD were added; broad unsupported opcode and x87 paths remain.
- Phase E: **not performed**. Independent QEMU/Bochs comparison requires execution of the code and remains deferred.
- Phase F: **not complete**. The recorded retail milestone remains splash artwork followed by an idle message-loop boundary, not an accepted main menu or gameplay. No runtime probe was run in this batch.
- Validation: **deferred / 0%** by the active implementation-first instruction. New code and regressions remain uncompiled/unexecuted.
- Wider Recoil macro tracker remains **54/86 (63%)**, unchanged.

### Explicit remaining blockers

1. Finish Phase C's source audit for exception delivery faults at IDT fetch, target descriptor fetch, TSS privilege-stack reads, and stack-frame writes; verify the replacement-event/#DF matrix against 80386 reference semantics.
2. Continue Phase D from the retail-reached instruction trace. Implement only architecturally grounded instructions/encodings; preserve fail-closed unsupported behaviour.
3. After the user ends implementation-first mode, run rustfmt, all-target tests, release build, reference vectors, then independent QEMU/Bochs differential tests. Do not describe source tests as passing before that.
4. Resume Phase F only after validation: obtain a fresh retail boot trace and framebuffer, trace natural screen activation/event insertion, then implement the actually reached missing providers/behaviour. Do not force DirectPlay success or fake a menu transition. A splash render is not gameplay.

All changes remain on `runtime/v0-bootstrap`. Preserve: never touch `main`; no reset/rebase/force-push; no CI before 2027-01-01; every commit message ends with `[skip ci]`; retail executable/assets/saves and Wine prefix remain read-only.


## Follow-up C/D source audit — opcode dispatch cleanup — 2026-12-23

A fresh reread of the current CPU source found one cleanup left by the previous flag-instruction batch:

- `0fa4a443d9f445bcc078f1f13a3aa495836eeb62` — removed the older duplicate CLD/STD match arms later in the main opcode dispatch. The newer CMC/CLC/STC/CLI/STI/CLD/STD handlers remain the single authoritative implementations. This avoids unreachable duplicate match arms and keeps direction-flag semantics in one location.
- The current CPU source was re-read after this change. The nested exception replacement loop and its #DE→#GP regression remain present; the new flag handlers and privilege/flag regressions remain present.

### Remaining source audit notes

- Exception entry reads the IDT gate in two dword accesses, then validates the gate and target descriptor, and builds privilege-transition frames through the paging-aware stack helpers. The replacement-exception loop now covers a second guest fault during delivery. The complete architectural fault-precedence/partial-commit matrix is still not proven; do not mark Phase C complete based on this narrow correction.
- The decoder still explicitly rejects LOCK-prefixed instructions and unsupported instruction families. Do not implement LOCK by silently dropping the prefix: correct LOCK validity requires instruction/operand validation and atomic memory semantics. The runtime's current guest execution profile does not establish SMP/guest-thread atomicity, so this remains an explicit Phase D limitation.
- No retail trace was generated and no new retail behaviour was inferred in this batch.

### Current honest status

- A/B remain 100% source implementation/targeted coverage, unvalidated.
- C has improved nested exception replacement delivery, but IDT/TSS/privilege-stack fault precedence and all partial-commit boundaries remain open.
- D has improved flag-control instruction coverage and opcode-dispatch cleanup, but LOCK semantics, additional instruction families, x87 completeness and other explicit unsupported paths remain open.
- E remains unperformed: no independent QEMU/Bochs execution comparison.
- F remains unperformed in this batch: no fresh retail execution, accepted main-menu evidence or gameplay evidence.
- Validation remains deferred / 0% as instructed. The new and prior source regressions are uncompiled and unexecuted.

Next work must not fabricate completion of E or F. Those require leaving implementation-first mode and running the runtime/reference environments. Preserve the existing branch/CI/retail safety rules.


## Continued implementation in this chat — VM86 regression repair and FS/GS opcodes — 2026-12-23

The user explicitly asked to use this chat to finish the remaining work. I continued source implementation and inspected the execution environment for the deferred validation/retail tasks.

### Phase C — VM86 exception-entry regression repair

- `df93d1469fb04dbd080731d11555b5e7bb2dadea` — replaced a stale test named `vm86_interrupt_entry_fails_closed_without_mutating_cpu_state`. The production implementation already supports VM86-to-ring-0 interrupt/exception entry and a neighbouring test verifies the complete 9-dword VM86 frame, segment clearing, and VM flag clearing. The stale test expected a removed fail-closed behaviour and would contradict the implemented path.
- The replacement test, `vm86_interrupt_rejects_non_ring_zero_gate_target_without_state_change`, constructs a valid IDT gate targeting a present nonconforming CPL3 code descriptor. VM86 entry correctly rejects it with #GP(selector) and preserves the original architectural state.
- `60ff0b5c105a98c46e034c129abcddad7f9b1585` — captures the return EIP before borrowing the mapped image mutably in the test call.

This is a test correction, not a claim that the complete Phase C fault-priority matrix is finished.

### Phase D — PUSH/POP FS and GS

- `684901de3361302ee24082a61b45937a6ae350ee` — implements 386 two-byte opcodes PUSH FS, POP FS, PUSH GS, POP GS. Operand-size override selects 16-bit stack operations; the default 32-bit form pushes a zero-extended selector dword and pops a dword while loading its low selector word through the existing protected-mode segment loader.
- Adds `push_pop_fs_gs_honor_operand_size_and_restore_stack`, covering 32-bit and 16-bit forms and verifying stack restoration and segment-cache updates.
- `5f045c674a2ab824bc00bd954af8df1efd7ea911` — updates `runtime/README.md` to include this instruction coverage.

The new source and test remain uncompiled/unexecuted. Phase D is still incomplete: unsupported opcode families, x87, LOCK semantics, STI shadow and asynchronous interrupt delivery remain outside the implemented subset.

### Execution environment check and remaining hard boundary

This chat's execution environment does not have `cargo`, `rustc`, `wine`, `qemu-system-i386`, `qemu-i386`, or `bochs` installed. An attempt to reach the public GitHub repository from the isolated runtime failed because DNS/network access is unavailable. The repository source is accessible through the GitHub connector, but that connector cannot execute the Rust runtime or launch the retail game.

Therefore this chat cannot honestly complete:
- Phase E: independent QEMU/Bochs differential execution.
- Phase F: a fresh retail run through accepted main menu and gameplay.

No GitHub Actions workflow was dispatched or rerun. The pre-existing prohibition on CI before 2027-01-01 remains active. Do not treat read-only GitHub metadata or source inspection as a substitute for emulator execution.

### Status

- A/B: 100% source implementation/targeted coverage, still unvalidated.
- C: VM86 entry is implemented and the contradictory regression was repaired; complete fault-priority/partial-commit audit remains open.
- D: FS/GS stack opcodes added; broad 386 coverage remains incomplete.
- E: 0% performed; requires a machine with QEMU/Bochs and a runnable checkout.
- F: not demonstrated; requires the actual runtime, retail assets and Wine/Windows execution environment.
- Validation: still deferred / 0% in this chat; no formatting, compilation, tests, build or CI was run.

All work remains on `runtime/v0-bootstrap`; `main` untouched. Every commit ends with `[skip ci]`. No reset, rebase, force-push, or retail asset/save/Wine-prefix modification.


## Ongoing implementation push — legacy segment stack and decimal adjust instructions — 2026-12-23

Continued Phase D source work in this chat; no test/build/validation commands were run.

### Phase D additions

- `d8e3c72739df5be8f3b5ff730422ce7b2f02e7e4` — implements legacy segment stack opcodes:
  - PUSH ES, PUSH CS, PUSH SS, PUSH DS (`06/0E/16/1E`)
  - POP ES, POP SS, POP DS (`07/17/1F`)
  - 16-bit operand-size override and default 32-bit stack widths use the existing mapped stack helpers; POP uses the existing protected-mode segment loader.
  - Adds `legacy_segment_push_pop_supports_operand_size_and_ss_load`.
- `266bd34bc7f8ddb0bd7f2d2745136e1d99a2a49f` — implements decimal adjust instructions:
  - DAA / DAS (`27/2F`)
  - AAA / AAS (`37/3F`)
  - AAM / AAD (`D4/D5`) with the encoded radix
  - AAM with radix zero raises guest #DE rather than a host-side arithmetic exception.
  - Adds accumulator/flag regressions and the AAM-zero #DE regression.
- `9d5f1c1a2507571797b99842078d616b667cb50f` — corrects the AAS test expectation to include the architectural borrow into AH before masking AL.
- `27c2cf63b4e11f0903664c695a07c7d03fb4e371` — records decimal-adjust and segment-stack instruction coverage in `runtime/README.md`.
- `615684edba9d5d06c4d1f2c3af2664ab39ec4669` — clarifies that POP SS uses the protected-mode segment loader, while external interrupt delivery and the one-instruction interrupt inhibition after POP SS/STI remain unimplemented.

### Source-level semantics and caveats

- DAA/DAS update AL and documented CF/AF/SF/ZF/PF state; OF remains unchanged because it is undefined for these instructions.
- AAA/AAS update AX and CF/AF; other status flags are left unchanged because they are undefined.
- AAM/AAD update AX and SF/ZF/PF; other status flags are left unchanged because they are undefined.
- The implementation remains a scoped 386-compatible subset, not a complete 80386. LOCK atomicity, x87 completeness, asynchronous external interrupt delivery, STI/POP-SS interrupt shadow, and additional instruction families remain open.
- The segment stack operations share existing mapped push/pop and descriptor validation helpers. They have not been compiled or executed in this chat.

### Current status

- Phase A/B: 100% source implementation/targeted coverage; unvalidated.
- Phase C: substantial exception delivery/task/VM86 implementation; full IDT, target descriptor, TSS stack, privilege-frame fault precedence and partial-commit matrix remains incomplete.
- Phase D: advanced with legacy/FS/GS segment stack and decimal adjust instructions; still incomplete due unsupported families and the caveats above.
- Phase E: not performed; independent QEMU/Bochs execution remains unavailable in this chat.
- Phase F: not demonstrated; no fresh retail main-menu/gameplay run.
- Validation remains deferred / 0%. No Cargo, rustfmt, test, build, runtime probe, emulator comparison, or CI was run.

Keep all existing guardrails: work only on `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit message ends with `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix stay read-only.


### Additional Phase D batch — decimal edge coverage and PUSHA/POPA — 2026-12-23

- `bf2bac5fd5be9be5ad58acfc5dc44696b423df41` — adds explicit DAA/DAS high-digit adjustment regression coverage, including CF/AF and zero-result behaviour.
- `d07d29027e8472d1d29e043854c3ae816bf3db5c` — implements PUSHA/PUSHAD (`60`) and POPA/POPAD (`61`) for 16-bit and 32-bit operand sizes. PUSHA captures the original SP/ESP in its fifth stack slot; POPA discards that slot and restores DI/SI/BP/BX/DX/CX/AX in architectural order. Adds a round-trip regression for both widths.
- `a527a7532f902ae923b94a9aa64cc148fe47138b` — updates `runtime/README.md` to include PUSHA/POPA coverage.

These additions remain source-only and unvalidated. The PUSHA/POPA regression checks both register images and stack restoration; it has not been executed. Continue treating the Phase D instruction set as incomplete until unsupported opcodes and the execution trace are audited.


### Continued Phase D implementation — BSF/BSR — 2026-12-23

- `10f4857759bc5ce90790e37d312959036f8782bb` — implements 386 BSF and BSR (`0F BC` / `0F BD`) with 16-bit and 32-bit operand sizes. Nonzero sources set the destination to the least/most significant set-bit index and clear ZF; zero sources set ZF and leave the destination unchanged.
- `1c484ad3f20a7ba562c360aa657d1bb4cf144c48` and `b3d21c51bd55360ea63a9f5d1470e72afd0c023f` — corrected the BSR index calculation to use the 32-bit leading-zero count consistently for both operand widths, then removed an unused width local.
- `f9c6c1654e5580270e7693956c932b4cdd75f829` and `e5aacec5014e2d324d9cb0db93c37519ac7fafef` — extend the regression to cover 16-bit BSR and correct the instruction-stream length assertion.
- `e0914f7c827207d8b775f36c5b9b22112155e791` — updates `runtime/README.md` to list BSF/BSR coverage.

The new regression covers 32-bit BSF/BSR, 16-bit BSF/BSR, and the architectural zero-source behaviour (ZF set, destination preserved). It remains uncompiled/unexecuted under the active validation deferral.

Current Phase D remains incomplete: additional instruction families and exact unsupported/invalid-encoding fault semantics remain to be audited. Phase C's complete exception fault-ordering matrix, E's independent emulator verification, and F's retail gameplay milestone remain open. No claim of validation or gameplay is made.


### Additional Phase D regression coverage — sign extension and status transfer — 2026-12-23

- `bda8fe6e625c3c6296ab9bc049c2a1c70da4a873` — adds regression coverage for existing 386 accumulator sign-extension opcodes:
  - CWDE / CBW (`98`) with operand-size selection and upper-register preservation.
  - CDQ / CWD (`99`) with 32-bit and 16-bit sign propagation.
- The same commit adds SAHF/LAHF coverage for the five documented status flags, LAHF's fixed bit 1, and preservation of unrelated EFLAGS bits.
- `fb581818d9dfd974a6f0c4074f7a6fc838ee7f60` — updates `runtime/README.md` to record these tested-source areas.

This batch strengthens targeted source coverage of implemented operations; it does not add new opcode semantics and the tests remain unexecuted. Phase D remains incomplete. No validation or runtime execution was performed.


## Continued Phase D implementation push — SETcc and SHLD/SHRD — 2026-12-23

The current chat continued source implementation rather than stopping at the prior BSF/BSR batch.

### New opcode implementation

- `4d3d2184835556bcf4a53734145d8a58f1598b35` — implements the complete SETcc family (`0F 90` through `0F 9F`). It uses the existing 16-way condition evaluator, writes a byte register or memory operand through the existing ModRM/paging-aware helper, and preserves EFLAGS.
- `39bbe38df38649481ef8f06610a68b41ff76f64c` — implements SHLD/SHRD (`0F A4/A5` and `0F AC/AD`) for 16-bit and 32-bit operands, with immediate and CL counts. Count is masked to five bits; count zero leaves destination and flags unchanged. For counts greater than operand width, Intel documents the result as undefined; this implementation uses a deterministic concatenated-shift result and a bounded carry selection rather than claiming a defined architectural result.
- `7f7895df3af99af85008fe497c7a1ec370d09c09` — corrects the SHLD/SHRD regression's final instruction-stream EIP expectation.
- `4c77bc93d5d2ed87bfc3d221e154fe88d800556b` and `65c7358f985aa2bd403a1355cd2ab3b06bfd8bfc` — document SETcc byte destinations and SHLD/SHRD support in `runtime/README.md`.

### New regression coverage

- `setcc_covers_all_conditions_and_preserves_eflags` exercises all sixteen condition encodings and checks that flags remain unchanged.
- `shld_shrd_cover_16_and_32_bit_immediate_and_cl_counts` exercises left/right double shifts in both operand sizes with immediate and CL counts.
- `shld_shrd_zero_count_preserves_destination_and_flags` verifies the special zero-count behaviour.

These tests are source-only and have not been compiled or executed. The SHLD/SHRD implementation explicitly does not claim defined results for counts above operand width.

### Status and remaining work

- Phase A/B remain at 100% source implementation/targeted coverage, unvalidated.
- Phase C remains incomplete: the full exception-delivery fault-precedence and partial-commit matrix still needs architectural audit and execution.
- Phase D has expanded with SETcc and SHLD/SHRD, but remains incomplete. Unsupported opcode families, invalid-encoding semantics, LOCK atomicity, x87, external interrupt delivery and interrupt shadow behaviour remain open.
- Phase E remains unperformed: no independent QEMU/Bochs differential run.
- Phase F remains unproven: no fresh retail main-menu/gameplay execution.

Validation remains deferred / 0% under the user's implementation-first instruction. No rustfmt, Cargo check/test/build, runtime probe, QEMU/Bochs execution, or CI was run. All changes remain on `runtime/v0-bootstrap`; `main` untouched; no reset/rebase/force-push; every commit message ends in `[skip ci]`; CI prohibition before 2027-01-01 remains active.


## Continued implementation push — ENTER, BOUND/#BR, ARPL and opcode cleanup — 2026-12-23

The current chat continued implementation on `runtime/v0-bootstrap` and reread this handoff before editing.

### Phase D — ENTER and frame construction

- `6aa2d03d03e85050560d20a193d6dee066aef921` — implements ENTER (`C8 iw ib`) with operand-size-selected BP/EBP pushes, nesting-level masking, frame-chain copies, frame-temporary push and local allocation. It uses the existing SS segment validation and paging-aware stack/memory helpers.
- `66fbc872fb2c308ee8fb818fbe8a2478c2434b22` — corrects the 16-bit nested-frame regression's seeded frame-chain location.
- `c17caf67f683a05beaa857b60c8c1fc4d2941c2e` — corrects ENTER's frame temporary to follow SS stack-address size, independently of operand size.
- The regression `enter_leave_support_16_and_32_bit_frames_and_nesting` covers 32-bit ENTER/LEAVE, 16-bit nested ENTER/LEAVE and stack/frame restoration. It remains unexecuted.

### Phase C/D — BOUND and typed #BR

- `91fd4c720ab44753c3abd070cd9f17242342f752` — adds `GuestFault::BoundRange` with vector 5 (#BR), no error code and benign fault classification. Implements BOUND (`62`) for signed 16-bit and 32-bit bounds pairs. Register-direct operands raise #UD; out-of-range values raise typed #BR while preserving the faulting EIP.
- `551d9fb60fce190bd9e1fa61c038f4e7abea8803` — fixes the regression's disp32 encodings and ARPL ModRM operand ordering.
- `34e2ac42af869f7639fc06afaf4cbc526bcb77c8` — adds #BR vector/error-code/classification assertions to the guest-fault matrix.
- `9afe9dc0bacfdb1314ccfdbd0f1d341b00015582` — adds #UD regressions for register-direct BOUND and ARPL outside protected non-VM86 mode.

### Phase D — ARPL and decoder cleanup

- `91fd4c720ab44753c3abd070cd9f17242342f752` — implements ARPL (`63`) for protected non-VM86 mode. It raises destination RPL only when source RPL is greater, updates ZF accordingly, and uses the paging-aware read/write path.
- The same source cleanup removes a duplicate MOVZX/MOVSX opcode arm in the two-byte dispatch. The earlier arm already handles the complete `B6/B7/BE/BF` family; the later copy was unreachable duplicate source and added no distinct semantics.
- `76bfa18db9d268695c810f774a5d317f66264302` — updates `runtime/README.md` to record BOUND/#BR, ARPL and ENTER support.

### Scope / validation notes

- ENTER's local allocation and nested frame operations are source implemented; fault atomicity across a multi-push frame is not claimed. A fault may expose architecturally earlier committed stack writes, and that partial-commit matrix still needs reference validation.
- BOUND uses signed comparisons and validates the complete two-element memory range before reading its lower/upper elements. #BR is modeled as a benign guest fault with no error code.
- ARPL is gated to protected mode outside VM86; it does not attempt to emulate real-mode ARPL.
- The runtime still does not claim complete 80386 coverage. LOCK atomicity, x87, interrupt inhibition after STI/POP SS/LSS, asynchronous external interrupt delivery, and additional instruction families remain open.
- New regressions remain source-only/uncompiled/unexecuted. No rustfmt, Cargo check/test/build, runtime probe, QEMU/Bochs execution, or CI was run.

### Status

- A/B: 100% source implementation/targeted coverage, unvalidated.
- C: #BR added to typed fault delivery; full exception-entry fault precedence and partial-commit audit remains incomplete.
- D: ENTER, BOUND and ARPL added; instruction-set completeness remains open.
- E: not performed; requires independent QEMU/Bochs execution.
- F: not demonstrated; requires a fresh retail run through accepted menu/gameplay evidence.
- Validation remains deferred / 0%.

All existing guardrails remain active: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit ends with `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


## Further implementation push — interrupt delivery, HLT, and FE/FF group — 2026-12-23

The latest work continued from the prior handoff on `runtime/v0-bootstrap`. No validation commands were run.

### Interrupt delivery and shadow state

- `91fc2110bdd6781319d93655b9cb49b2454e12dd` — adds a one-entry maskable external-interrupt queue and public `request_external_interrupt(vector)` API. Delivery occurs at an instruction boundary only when EFLAGS.IF is set and the interrupt shadow is clear. A second queued vector is rejected rather than overwriting the first.
- STI sets a two-count shadow; the step wrapper consumes one count for STI itself, inhibiting delivery through exactly the following guest instruction.
- Successful SS loads through the shared segment-load path (MOV SS, POP SS and LSS) establish the same shadow.
- The step wrapper decrements the shadow only when the guest instruction count advances; breakpoint stops and interrupt delivery do not consume the protected instruction slot. Faulting instructions clear the shadow.
- External interrupt delivery runs after pending task-debug and instruction-breakpoint handling, preserving those higher-priority checks.
- `e1f3e9fa8449506c1e2da7ffb684dd131c4c1b8d`, `8d0aa86fb2d8e553a0f76221c2683875536bb7e3`, and `653d5ffcd3bbf194d98549e2fd29576e986fd2cf` — add/fix regressions for STI and MOV-SS shadows, IF masking, duplicate pending-vector rejection, and STI followed by HLT. A duplicate MOV-SS regression definition found during source review was removed; one corrected definition remains.

### HLT and wakeup

- `ad4d7ce2d821ecda62fb2a72773d808845a54328` — implements HLT with CPL0 privilege checking, EIP advance, a persistent halted state and a `StopReason::Halted` result. A deliverable external interrupt clears the halted state and enters its IDT gate; a masked IRQ does not wake the CPU.
- `35c0f541afb1e9259b862ccebeb94052635ee89f` — ensures HLT increments the guest instruction counter, so an HLT immediately after STI consumes the final interrupt-shadow slot correctly.
- HLT regressions cover interrupt wakeup and #GP(0) at nonzero CPL. The STI→HLT test checks that the protected HLT executes before the pending interrupt wakes the CPU.
- `70aafbefd152ba24d5302269844825acc10aa808` — documents HLT and interrupt wakeup.

The external interrupt interface is deliberately minimal: it queues one already-selected vector. It is not a PIC/APIC implementation; IRQ prioritisation, masking, acknowledgement/EOI, NMI and asynchronous device scheduling remain outside this batch.

### FE/FF group implementation

- `a3ef2363a979271b68ec2fcc3f84bd1d93c745a0` — implements:
  - FE /0 and /1: INC/DEC r/m8.
  - FF /0 and /1: INC/DEC r/m16/r/m32.
  - FF /2: near indirect CALL r/m16/r/m32.
  - FF /4: near indirect JMP r/m16/r/m32.
  - FF /6: PUSH r/m16/r/m32.
  - INC/DEC preserve CF; memory accesses use the existing segment/paging-aware helpers; indirect control transfers validate executable targets and use the guest stack.
- FF /3 and /5 far CALL/JMP remain unsupported; FF /7 and invalid FE extensions raise #UD.
- `b16b4924bcba18f2ed0daed5466ed27942ab91ba` — fixes indirect CALL/JMP paths so they complete through the normal instruction-accounting and post-instruction machinery rather than returning early.
- `653d5ffcd3bbf194d98549e2fd29576e986fd2cf` — adds/retains FE/FF regressions for byte and dword INC/DEC, CF preservation, indirect CALL/RET, indirect JMP and PUSH r/m.
- `e86b0c4e29ca497df997fae1001a19d9804aee5c` — documents the implemented FE/FF group subset.

### Remaining scope and status

- A/B remain 100% source implementation/targeted coverage, unvalidated.
- C has gained #BR, maskable interrupt entry, STI/SS interrupt shadows and HLT wakeup, but full exception-entry fault-precedence, nested-fault partial commits and external-interrupt controller semantics remain incomplete.
- D has gained FE/FF near-control-transfer and stack operations, but the 386 instruction set is not complete. Far indirect CALL/JMP, the rest of the FE/FF groups, LOCK semantics, remaining x87 instruction/exception fidelity and other unsupported opcodes remain open.
- E remains unperformed: no QEMU/Bochs differential execution.
- F remains unproven: no fresh retail main-menu/gameplay demonstration.
- Validation remains deferred / 0%. No rustfmt, Cargo check/test/build, runtime probe, differential emulator, or CI was run. New tests are authored source, not passing test results.

Guardrails unchanged: only `runtime/v0-bootstrap`; `main` untouched; no reset/rebase/force-push; every commit message ends in `[skip ci]`; no CI before 2027-01-01; preserve retail executable/assets/saves and Wine prefix as read-only.


### Follow-up review corrections and width coverage

- `653d5ffcd3bbf194d98549e2fd29576e986fd2cf` — removes a duplicate MOV-SS shadow test definition, adds the missing GDT descriptors to the remaining MOV-SS test, and adds explicit tests for IF-masked pending IRQs, rejection of a second queued vector, and STI→HLT→IRQ wakeup.
- `ebb7a8ad3b388034838e2df1de7d9095c2a07c32` — extends FE/FF regression coverage to 16-bit memory INC/DEC and 16-bit PUSH/POP, in addition to the 8-bit and 32-bit cases.
- `35c0f541afb1e9259b862ccebeb94052635ee89f` — HLT now counts as an executed instruction before returning `StopReason::Halted`, allowing the normal step wrapper to consume the last interrupt-shadow slot.


## Continued Phase C/D implementation — split IDT fault, 386 bit operations, LAR/LSL — 2026-12-23

This batch continued source implementation on `runtime/v0-bootstrap`. It did not run Cargo, rustfmt, builds, runtime probes, reference emulators or CI.

### Phase C — IDT gate partial-fetch fault coverage

- `fe69f600ef04c062ed30135687d00ad4cca9bd96` — adds `second_dword_of_page_fault_gate_fetch_faults_and_escalates_to_double_fault`.
- The fixture maps the low dword of the #PF IDT gate at linear `0x5ffc` but leaves the page containing the high dword at `0x6000` unmapped. It provides a valid #DF gate on the mapped page.
- Expected source-level path: an instruction data access raises #PF; fetching the high dword of the #PF gate raises a second #PF; the contributory/page-fault pairing escalates to #DF; #DF is delivered through its valid gate.
- The regression asserts CR2 is updated to `0x6000`, #DF's zero error code is on the guest stack, the original faulting EIP is retained, and delivery leaves no pending guest fault.
- This targets the second half of the split IDT descriptor read. It does not close the full Phase C fault-priority/partial-commit matrix, especially target-descriptor faults, TSS privilege-stack reads and privilege-frame write faults.

### Phase D — 386 bit-test and bit-modify instructions

- `2e2b1d7d4f6600833938020a9c6a30dda4a312e9` — implements:
  - BT r/m16,r16 and BT r/m32,r32 (`0F A3`)
  - BTS (`0F AB`), BTR (`0F B3`) and BTC (`0F BB`) with register bit indices
  - BT/BTS/BTR/BTC immediate group (`0F BA /4` through `/7`)
- Register-indexed memory bit strings use signed bit offsets and select adjacent operand-sized words. Address-size override wraps 16-bit effective offsets. Register destinations use modulo-operand-width indexing.
- Immediate group indices are masked to the operand width and do not walk adjacent words.
- The operations update CF from the original selected bit and preserve other flags; modifying forms write through the existing segment/paging-aware helpers.
- Invalid `0F BA` group extensions raise #UD.
- Regressions cover register operations, memory word selection, negative signed memory offsets, immediate 16-bit operations and immediate index masking. They are authored but unexecuted.
- `fe69f600ef04c062ed30135687d00ad4cca9bd96` also corrects the immediate-index addressing behaviour and adds the negative/split-page regression source.

### Phase D — LAR and LSL

- `b36cd7c7785849e5373e227d94f95f801ddac2c4` — implements `LAR` (`0F 02`) and `LSL` (`0F 03`) for 16-bit and 32-bit destinations.
- Invalid, inaccessible or non-present selectors clear ZF and leave the destination unchanged. Descriptor-memory page faults remain typed guest faults rather than being swallowed as an invalid selector.
- LAR returns the descriptor access byte and flags nibble; LSL returns the effective segment limit.
- System descriptor types are filtered separately for LAR and LSL; code/data privilege checks distinguish conforming code.
- `95bb38def67869ec27697cd07152d10c5618ae72` — corrects the LAR/LSL test descriptor's granularity flags and expected access-right/limit values.
- The focused regression covers a present data descriptor, access-right output, granularity-expanded limit, and a null selector that clears ZF without changing the destination. It remains uncompiled/unexecuted.
- `6d445024f6b4663d6305c5bd10c6d83c198ada1f` and `28cdada5cca2d2afb05ed70b8d71d5e9249a4043` — update runtime feature documentation for bit operations and LAR/LSL.

### Status and next remaining scope

- A/B remain 100% source implementation/targeted coverage, unvalidated.
- C has additional split-IDT-page fault coverage, but remains incomplete until the remaining IDT target descriptor, TSS privilege-stack and privilege-frame write fault-order/partial-commit cases are audited.
- D now additionally includes BT/BTS/BTR/BTC and LAR/LSL. It remains incomplete: far indirect CALL/JMP, additional instruction families, full x87 fidelity, LOCK atomicity, and a complete invalid-encoding/unsupported-opcode audit remain open.
- E remains unperformed; independent QEMU/Bochs differential execution has not happened.
- F remains unproven; no fresh retail main-menu/gameplay run has happened.
- Validation remains deferred / 0%. Do not describe any source regression as passing.

All work remains on `runtime/v0-bootstrap`; `main` untouched; no reset/rebase/force-push; every commit message ends in `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


### Additional interrupt-shadow regression

- `870816cbf6d5c24859923c8f7f43a7d7e40ed67b` — adds `lss_interrupt_shadow_defers_pending_external_interrupt`, exercising a real LSS memory far-pointer load, SS cache replacement, one protected following instruction and subsequent external IRQ delivery.
- `316e67d91b67bfee81353f080eb146fcc9d810a2` — clarifies in `runtime/README.md` that interrupt inhibition applies to STI and SS loads through MOV SS, POP SS and LSS.
- This is targeted source coverage only; the test remains uncompiled and unexecuted.


## Continued Phase C/D implementation — far-indirect transfers and typed system-instruction faults — 2026-12-23

This batch continued implementation on `runtime/v0-bootstrap`. No Cargo command, formatter, build, runtime probe, QEMU/Bochs run, or CI was executed.

### Phase D — far indirect CALL/JMP

- `2209e9f47be056c15df997222149d48774d277da` — implements memory-indirect far CALL/JMP through `FF /3` and `FF /5`.
- The decoder rejects register-direct far pointers with typed #UD; these encodings require a memory far pointer.
- Supports 16-bit and 32-bit operand-size pointers, segment-checked pointer reads, selector resolution, code-segment validation, CALL return CS:EIP frames, and the existing task-switch path for TSS selectors.
- The task-switch route preserves CALL versus JMP semantics through `TaskSwitchReason`, including backlink/busy-state behaviour handled by the existing task engine.
- `0ae1d31cd6afa8fa056c77576189df0d45ac6cd8` — adds a 16-bit far indirect CALL regression for pointer width and return-frame layout.
- `dbc7c6b1edc66287b86c5c637ea85bee86c49fae` — moves the new far-pointer test fixtures into mapped guest memory and removes an invalid attempt to write test code through the guest-RAM helper.
- `runtime/src/cpu.rs` already contains existing far-indirect task-switch regression coverage; this implementation now provides the normal code-segment transfer path as well. All of these tests are authored source and remain unexecuted.

### Phase C — system-instruction fault typing

- `7510653afac0adfeb052d495c64186956e790ac6` — changes privileged LGDT/LIDT and INVLPG violations to typed #GP(0), and invalid register/reserved encodings to typed #UD.
- Adds focused regressions for a ring-3 LGDT privilege fault, register-form LGDT, a reserved 0F 01 group extension, and register-form INVLPG.
- `502bb0c261f582fc441c76b39da0758b64775ae8` — corrects the regression encodings so the cases actually exercise reserved /5 and invalid register-form /7 rather than the valid SMSW /4 encoding.
- This improves architectural fault propagation but does not complete the full IDT entry fault-order/partial-commit matrix.

### Documentation

- `d132164e778d3f0337c1877433b282da20b67d2f` — refreshes the x86 feature/gap paragraph in `runtime/README.md`. It removes the stale claim that external interrupts and SS-load shadows are not modeled, records STI/MOV-SS/POP-SS/LSS shadows, far indirect transfers, and the supported system-instruction subset.

### Current source scope and remaining work

- Phase A — task switching: retain 100% source implementation/targeted-coverage estimate; not validated.
- Phase B — paging: retain 100% source implementation/targeted-coverage estimate; not validated.
- Phase C — exception/interrupt delivery: advanced but incomplete. Remaining work includes a complete target-code-descriptor/TSS-stack/frame-write fault-order and partial-commit matrix, further delivery precedence cases, and independent architectural comparison.
- Phase D — CPU instructions: advanced but incomplete. Far indirect CALL/JMP and BT/BTS/BTR/BTC, LAR/LSL, selected 0F 01 system instructions and the documented legacy families are implemented. Remaining scope includes broader unsupported opcode coverage, remaining x87 instruction and exception fidelity, LOCK/atomic instruction semantics, and a systematic invalid-encoding audit.
- Phase E — differential verification: not performed. QEMU/Bochs reference execution and pinned vector comparison remain outstanding.
- Phase F — retail execution: not demonstrated. No new retail main-menu/gameplay proof is available.
- Validation remains deferred / 0%. Do not claim any newly authored regression passes or infer correctness from source inspection.

### Latest source/document revisions

- `runtime/src/cpu.rs`: latest fetched SHA `b02e085cb560f31c2fd296d6fb2ce9be7ddefbce` before the final far-pointer fixture correction; fetch the live branch before further edits.
- `runtime/README.md`: latest fetched SHA `43b1b7474473e9485329fe907a919af1b739edc0`.
- This handoff is to be updated again after this entry is committed; always fetch its latest SHA before editing.

Guardrails unchanged: only `runtime/v0-bootstrap`; `main` untouched; no reset/rebase/force-push; every commit message ends in `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


### Additional Phase D batch — LOCK prefix and memory RMW validation — 2026-12-23

- `4cbde8a5b596e6f1e529d5d8506ffb3f0ebf3612` — recognizes the LOCK prefix and validates its use on supported memory read-modify-write instructions.
- Supported lockable families include memory-destination ALU operations, XCHG, NOT/NEG, FE/FF INC/DEC, CMPXCHG/XADD, and BTS/BTR/BTC (including immediate bit forms). LOCK on a register operand, a non-lockable opcode, a compare-only group extension, or together with REP raises typed #UD.
- The instruction executes as one interpreter step, but this is not a guest-thread atomicity guarantee: guest threading/concurrent CPU execution is not implemented. Do not claim full SMP/LOCK bus semantics.
- `51e02e412d04c2743404e68d60fe04fcccff18ea` — corrects the LOCK ADD regression's encoded effective address to match the mapped guest-memory fixture.
- `be016c18ea08fa7d5e97bca165b0079e8376229c` — adds LOCK BTS memory coverage and rejects LOCK CMP.
- `414bdbf213b67c1b10049b1eaa0cced0e2b2d058` — updates the README to record the supported LOCK-prefix validation and the absence of a guest-thread atomicity model.
- These regressions are authored source and remain unexecuted.

Latest fetched source revision after this batch: `runtime/src/cpu.rs` SHA `6592273e762df2b04f463a5de5d9973d0ab04b4e`; `runtime/README.md` SHA `b3e2ee56afde748ae060c71b522b19e02f6133b3`. Fetch the live branch before any subsequent edit.


## Continued Phase C/D implementation — delivery fault ordering and x87 state semantics — 2026-12-23

A further implementation batch has been committed on `runtime/v0-bootstrap`. Validation remains deferred: no rustfmt, Cargo check/test/build, runtime probe, QEMU/Bochs run, or CI was executed.

### Phase C — IDT target and privilege-transition fault ordering

- `1ebaafeb6e16a7cb263cbf7404dc8ebc05d5b277` — adds `page_fault_target_code_descriptor_fetch_fault_escalates_to_double_fault`. It makes the #PF gate target selector resolve to an absent page in the GDT while keeping the #DF target descriptor and gate accessible. The source regression checks the second #PF updates CR2 and escalates to #DF.
- `c81ca51d7d58652549fcf5b15ac2be12d3f2f30d` — adds `ring3_interrupt_tss_stack_pointer_page_fault_precedes_frame_mutation`. It faults the TSS ESP0 read at a page boundary and asserts that the privilege state and current stack remain unchanged.
- `f37d07aa59769600f6c41b33ddad03a704a688fa` — adds `ring3_interrupt_frame_cross_page_fault_keeps_old_privilege_state_and_bytes`. The ring-0 destination frame straddles a present and absent page; the regression asserts #PF, unchanged CS/SS/EIP/ESP and unchanged bytes in the mapped portion of the destination frame.
- These cases extend the existing split-IDT-gate fetch, #PF-to-#DF and triple-fault source coverage. They do not close every descriptor-table, TSS field, gate type, stack wrapping or partial-commit edge case.

### Phase D — x87 save/restore and instruction semantics

- `761d04203ccec4ff8e310c4fd97718525f7ca29d` — implements x87 `FNSAVE`/`FRSTOR` through DD /4 and DD /6. The save image includes the 16-bit (94-byte) or 32-bit (108-byte) environment and eight 80-bit register slots. FNSAVE resets the x87 state only after its image has been written; FRSTOR reads the complete image before restoring the environment, tags, TOP and register values.
- `f6bfd7efbdd4d66650d367097bcb12ab93e057b2` — corrects DC register arithmetic: DC arithmetic destinations are ST(i), with the correct operand order for subtract/reverse-subtract and divide/reverse-divide. DC compare/pop forms compare ST(0) against ST(i).
- `038f2dbb834f94a328a377ed8b0a4d940198f08f` — propagates unsupported x87 encodings as typed #UD while preserving other errors that already carry a typed guest fault.
- `d647f3a1764080efbdb2936f95c36f8001b89bf9` — changes memory FSTP store ordering so the x87 source is popped only after the memory store succeeds. Adds a page-fault regression that checks the source register and EIP remain unchanged.
- The x87 additions include authored regressions for 16/32-bit FNSAVE/FRSTOR, DC arithmetic operand order, FCOMP stack behaviour, unsupported x87 encoding and FSTP page-fault ordering. They remain uncompiled and unexecuted.
- `8ff2fb1e78db5d3fa26854027147d5c7e9f15c6e` and `4e346167df43a48970bc0840c083fefdb34afebe` — update `runtime/README.md` with these x87 capabilities and caveats.

### Current estimates and remaining scope

These are subjective source-implementation estimates, not validation or correctness claims:

- Phase A — task switching: **100% source**; validation deferred.
- Phase B — paging: **100% source**; validation deferred.
- Phase C — exception/interrupt delivery: **80% source**. The new target-descriptor, TSS stack-read and privilege-frame cross-page write cases are now represented. Remaining work includes a wider architectural priority/partial-commit matrix, 16-bit and VM86 boundary cases, and independent reference comparison.
- Phase D — CPU instructions: **82% source**. Far indirect transfers, LOCK-prefix validation, x87 FNSAVE/FRSTOR, DC arithmetic direction, x87 invalid-encoding propagation and FSTP fault ordering are included. Remaining work includes broader x87 precision/exception fidelity, missing 386 instruction families and systematic opcode/encoding review. LOCK is not a guest-thread atomicity guarantee.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. Do not describe these regressions as passing.

### Latest fetched revisions after this batch

- `runtime/src/cpu.rs`: `c9697cb69e9af9f2258d993dccf3287a923c7144`
- `runtime/README.md`: `4b6c667699853ec36e9e92357d224a2671712625`
- Fetch the live branch and use its current SHA before the next update.

All guardrails remain in force: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit message ends with `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


## Continued Phase C/D implementation — 16-bit gates and expanded x87 register subset — 2026-12-23

This batch continues on `runtime/v0-bootstrap`. No Cargo command, rustfmt, build, test, runtime probe, QEMU/Bochs run or CI was executed.

### Phase C — protected-mode 16-bit interrupt/trap gates

- `0de398ff5b2ed22cf3364ce593eac1f1a05bc658` — adds protected-mode 16-bit interrupt/trap gate support (gate types 6 and 7) alongside the existing 32-bit gate types 14 and 15.
- 16-bit gates use the 16-bit target offset and 16-bit IP/CS/FLAGS frame fields; an exception error code is narrowed to the 16-bit gate frame width. Interrupt gates clear IF; trap gates preserve it. The implementation rejects VM86 entry through a 16-bit gate with #GP rather than silently constructing a 32-bit VM86 frame for a 16-bit gate.
- `3fac1c9c4692ec7db2190a1e786fed19b8f13a26` — corrects the regression fixture to use operand-size-16 IRET and avoids borrowing the mapped image's return address during the mutable delivery call.
- Source regression: `protected_mode_16_bit_interrupt_gate_builds_16_bit_frame_and_iret_returns`.
- The new path is source-only and unvalidated. Privilege-changing 16-bit gates, 16-bit TSS stack transitions, and detailed gate/error-code fault precedence still need further audit.

### Phase D — x87 compare, conditional move and stack-register operations

- `32eaa8001e85ff6412f8e013efdb73b6a5c3569e` — adds FCOMI/FUCOMI and FCOMIP/FUCOMIP families. The implementation maps unordered to ZF|PF|CF, less-than to CF, equal to ZF, greater-than to clear condition flags, and clears OF/SF/AF. DF encodings pop once after comparison.
- `215610314c10fb1ef3ac54d1029c7b9b625a3d49` — adds complementary FCMOVNB/NE/NBE/NU conditions alongside FCMOVB/E/BE/U.
- `685eca7235542084ef9c818b85f825ce7639d2fc` — implements DD register FFREE, FST, FSTP, FUCOM and FUCOMP forms. FFREE marks the selected physical register tag empty without moving TOP; FUCOMP updates x87 condition codes and pops once.
- `91a50e7d001fa4a8e581c3fe9e015597160757f8` — moves the x87 ModRM byte into shared decoder scope so DB/DF compare and conditional-move families can inspect their complete encoding.
- `fc66ee26b2ea17514e675d973363a02f4b71d3cc` — corrects compare and conditional-move regression operand order.
- Source regressions now cover FCOMI integer flags, unordered FUCOMIP plus pop, FCMOVB, FCMOVNB, FFREE and FUCOMP.
- `e630fb8d724f55dd7b4c203864211241d2f8b0ca` — updates the runtime README for the 16-bit gates and expanded x87 subset.

### Current estimates and remaining scope

These are subjective source-implementation estimates only, not verified correctness:

- Phase A — task switching: **100% source**; validation deferred.
- Phase B — paging: **100% source**; validation deferred.
- Phase C — exception/interrupt delivery: **88% source**. Protected-mode 16-bit gates, privilege-changing 16-bit gate/TSS stack transitions, and 16-bit outer IRET are represented with new source regressions. Remaining work includes broader VM86/gate fault-precedence cases, 16-bit stack-wrap/page-fault boundary combinations, and the remaining descriptor/TSS partial-commit matrix.
- Phase D — CPU instructions: **90% source**. Added MOVZX/MOVSX, BSF/BSR and LSS/LFS/LGS, alongside the existing x87 compare/conditional-move/register operations. Remaining work includes full 80-bit x87 arithmetic precision and exception/rounding fidelity, remaining x87 encodings, additional instruction families and systematic prefix/opcode validation. The internal x87 numeric representation is still f64, not full 80-bit extended precision. LOCK remains validation-only/single-interpreter-step and is not guest-thread atomicity.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. No newly authored regression has been compiled or executed.

### Latest fetched revisions

- `runtime/src/cpu.rs`: `df9d68fc8fe6781175f9d52e166461500523d862`
- `runtime/README.md`: `c690cfa754748dd2611602344c23bcff4288deb7`
- Fetch the live branch and current SHA before any further update.

Guardrails unchanged: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit message ends in `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


## Continued Phase C/D implementation — 16-bit privilege frames and 386 opcode coverage — 2026-12-23

Another source implementation batch is committed on `runtime/v0-bootstrap`. Validation remains deliberately deferred: no rustfmt, Cargo check/test/build, runtime probe, QEMU/Bochs run, or CI was executed.

### Phase C — 16-bit IDT gate correctness and privilege transitions

- `abebfd6acf471006264db28585b42ff21c185988` — removes the incorrect dword-alignment requirement from interrupt stack-frame writes. A 16-bit gate creates a 6-byte same-level frame or a 10-byte privilege-transition frame (plus a 2-byte error code where applicable); the stack writer now handles arbitrary byte-sized frames and 16-bit SP wrap while preflighting the full destination before committing bytes.
- `9dd46b34f0962b3b78c21790ae9166f0bebe46d5` — validates the reserved upper-offset bytes in 16-bit IDT gates. Nonzero reserved bytes now raise #GP with the IDT vector error code before CS/EIP/ESP changes. Adds `protected_mode_16_bit_gate_rejects_nonzero_reserved_offset_bytes`.
- `f73c4c2f0b505c388c269c67b390868929e36a8b` — adds `ring3_16_bit_interrupt_gate_switches_tss_stack_and_writes_word_frame`. The source regression covers a ring-3 to ring-0 transition, TSS ESP0/SS0 use, and the 10-byte word-field frame on the new stack.
- The existing same-level 16-bit gate regression remains `protected_mode_16_bit_interrupt_gate_builds_16_bit_frame_and_iret_returns`.
- These additions improve source coverage but do not establish that 16-bit gate behavior is correct. In particular, the 16-bit stack-wrap/page-fault combinations and 16-bit privilege-return IRET path still need further targeted audit and execution.

### Phase D — additional 80386 integer instructions

- `df5626b9349bc485a582667025c00ee2305f1ae9` — implements MOVZX/MOVSX for byte and word sources into 16-bit or 32-bit destinations. Sign extension and zero extension follow operand size.
- The same commit implements BSF/BSR for 16-bit and 32-bit operands. A zero source sets ZF and leaves the destination unchanged; nonzero sources write the least/most significant set-bit index and clear ZF. Other flags are preserved because their results are architecturally undefined.
- `f958a1584d3171e5b3221d5ad06cf268d5328ee4` — adds source regressions for byte MOVZX/MOVSX, word MOVZX/MOVSX with operand-size override, BSF/BSR index selection, and BSF zero-source destination preservation.
- Existing x87 limitations remain: internal registers are f64, not full 80-bit extended-precision values; exception masking, sticky flags, denormal handling and exact rounding are not fully modeled. Do not represent the current x87 as a complete 387 implementation.

### Current estimates and remaining scope

Subjective source-implementation estimates only; not correctness or test results:

- Phase A — task switching: **100% source**; validation deferred.
- Phase B — paging: **100% source**; validation deferred.
- Phase C — exception/interrupt delivery: **88% source**. Added reserved-byte validation, privilege-changing 16-bit gate frames, and source coverage for 16-bit outer IRET success and non-present outer-SS fault atomicity. Remaining work includes 16-bit stack-wrap/page-fault boundary combinations, VM86/gate precedence, and the remaining descriptor/TSS partial-commit matrix.
- Phase D — CPU instructions: **90% source**. Added LSS/LFS/LGS far-pointer loads for 16-bit and 32-bit operand sizes, including LSS interrupt-shadow behavior and fault-atomic GPR updates. MOVZX/MOVSX and BSF/BSR remain covered. Remaining work includes full 80-bit x87 precision/exception semantics, additional instruction families, exact flag/undefined behavior and systematic prefix/opcode auditing.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. All new tests are authored source and remain uncompiled/unexecuted.

### Latest fetched revisions

- `runtime/src/cpu.rs`: `e8935ae83e8cbfb7b811b04f043af99addcd24d1`
- `runtime/README.md`: `b49f3121bdc8f7115898f613a2963f4b674baca3`
- Fetch the live branch and current SHA before any further edit.

All guardrails remain unchanged: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit message ends in `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


## Continued Phase C/D implementation — outer 16-bit IRET and far segment loads — 2026-12-23

A further source-only implementation batch is committed on `runtime/v0-bootstrap`. The previous handoff contained stale/contradictory progress snapshots (83/85 and 86/88); those entries have now been reconciled to the current estimates below. Validation is still intentionally deferred.

### Phase C — 16-bit outer IRET coverage

- The 16-bit protected-mode IRET implementation already existed in the branch; this batch did not claim to invent it. The path reads the candidate IP/CS/FLAGS frame, validates the outer SP/SS pair, applies 16-bit SP semantics, and commits the new stack only after descriptor validation.
- `84bf7a0716ed0a07c6ed26008390a31703933bd4` — adds `iret16_returns_to_outer_privilege_and_restores_sp_ss`, covering ring-0 to ring-3 outer return, 16-bit IP/CS/FLAGS/SP/SS frame layout, and loading the outer SP/SS.
- The same commit adds `iret16_nonpresent_outer_stack_fault_preserves_current_context`, asserting #SS(selector) and preservation of EIP, ESP, EFLAGS, CS and SS when the outer stack descriptor is not present.
- Existing interrupt delivery work still covers 16-bit IDT gate reserved bytes, arbitrary byte-sized stack frames, 16-bit SP wrapping, and privilege-changing gate entry using TSS ESP0/SS0.
- Remaining source work: broaden 16-bit IRET page-fault and SP-wrap fault-order cases; test VM86-to-protected gate type/privilege precedence; complete the remaining descriptor accessed-bit and TSS partial-commit matrix.

### Phase D — 80386 far segment-pointer loads

- `f3a27d7bbc17e95746b1d18b735cf9a44628c1bd` — implements 0F B2/B4/B5: LSS, LFS and LGS.
- Supports 16-bit and 32-bit offset operands. The implementation rejects register-direct operands with #UD, fetches the offset and selector, validates/loads the segment, and only then commits the destination GPR. LSS obtains the SS interrupt shadow through the shared segment-load path.
- `8b8407ca049dc0bfef12d90c507953952f90f08e` — adds regressions for LSS, LFS and LGS, plus invalid register-direct LSS.
- `a9b0d268a11511a3f8e37320799c9537c97f8c19` — adds a non-present SS selector regression for LSS, asserting #SS and that the destination GPR and SS cache remain unchanged.
- Existing MOVZX/MOVSX and BSF/BSR implementations and regressions remain in place.
- Remaining source work: additional 386/486-era instruction coverage and prefix/flag auditing; full x87 80-bit arithmetic precision and architectural exception delivery remain a distinct substantial gap. The current x87 representation is still f64 even though extended80 memory encode/decode paths exist.

### Reconciled progress

Subjective source-implementation estimates only; not verified correctness:

- Phase A — task switching: **100% source**; validation deferred.
- Phase B — paging: **100% source**; validation deferred.
- Phase C — exception/interrupt delivery: **88% source**.
- Phase D — CPU instructions: **90% source**.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. No rustfmt, Cargo check/test/build, runtime probe, QEMU/Bochs comparison, or CI was run for this batch. New regressions are authored but uncompiled and unexecuted.

### Latest fetched revisions

- `runtime/src/cpu.rs`: `a0276398f7a3e575520c6ee6bf894346020846cd`
- `runtime/README.md`: `d4a00b8db669dff142d5649b7528ae6a8bdc7456`
- Fetch the live branch and current SHA before any further update.

All guardrails remain unchanged: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit message ends in `[skip ci]`; no CI before 2027-01-01; retail executable/assets/saves and Wine prefix remain read-only.


## Continued Phase C/D implementation — x87 FUCOMPP — 2026-12-23

A further source-only Phase D batch was added on `runtime/v0-bootstrap`. The current Phase C estimate is unchanged; no new C implementation was necessary in this narrow batch because the previously added 16-bit outer-IRET coverage and far-segment-load implementation remain the current C/D baseline.

### Phase D — FUCOMPP

- `dd68a073d6130ecf8b0038e75e762706255d9c22` — implements x87 FUCOMPP (DA E9): compares ST(0) with ST(1), sets x87 condition codes, reports unordered for NaN operands, and pops both stack entries.
- `941bb328fdb3609e4dc473e7f4d19d35f562d559` — adds ordered comparison and two-pop regression coverage.
- `576e614fa112d6512d88996e7dcf9b6fc9e4cc4a` — corrects the unordered/NaN test setup so the NaN is actually in ST(0) at FUCOMPP execution.
- This does not close the x87 precision gap: FPU register storage and arithmetic remain f64-backed. Full 80-bit precision, exception masking/sticky semantics and exact rounding remain unimplemented.

### Current estimates

Subjective source implementation only:

- Phase A — task switching: **100% source**.
- Phase B — paging: **100% source**.
- Phase C — exception/interrupt delivery: **88% source**.
- Phase D — CPU instructions: **91% source**. FUCOMPP is now included alongside MOVZX/MOVSX, BSF/BSR, LSS/LFS/LGS and existing x87 subsets.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. The new FUCOMPP regressions are authored but have not been compiled or executed.

### Latest fetched revisions

- `runtime/src/cpu.rs`: `82136e39a6c6a7660e43c307f68252dd0cd447ae`
- `runtime/README.md`: `632c1650f488037e0c30b6d70604ea95e87f5683`
- Fetch the live branch and current SHA before further edits.

Guardrails remain: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit ends in `[skip ci]`; no CI before 2027-01-01; no validation commands until the implementation freeze.


## Continued Phase C/D implementation — 16-bit IRET wrap boundary and CMOVcc — 2026-12-23

Another source-only implementation batch was added on `runtime/v0-bootstrap`. The current live branch had moved beyond the previous handoff snapshot; this update records the latest fetched source/README revisions and preserves the newer README notes already present on the branch.

### Phase C — 16-bit IRET wrap boundary

- `6f64ee51ec375b3dd810c92aa621c010ea187acd` — adds `iret16_outer_frame_wraps_sixteen_bit_stack_pointer`.
- The regression builds an outer-privilege 16-bit IRET frame beginning at SP=FFFC, with the remaining fields wrapping to offset zero. It checks the restored ring-3 CS/SS and the expected 16-bit SP value while preserving the upper ESP half.
- This extends source coverage of the 16-bit outer-return frame boundary. It does not close Phase C: descriptor/gate/TSS/page-fault precedence and partial-commit combinations remain extensive, and independent architectural validation is still outstanding.

### Phase D — CMOVcc compatibility extension

- `a0545bd1abc3f3f6348499bb650eb6b59a9172e9` — implements 0F 40–4F CMOVcc for 16-bit and 32-bit operands. The source reads the r/m source operand, conditionally commits the destination register, and preserves EFLAGS.
- CMOVcc is a Pentium Pro-era instruction, not an original 80386 instruction. It is explicitly treated as a later compatibility extension rather than 386 baseline coverage.
- `c75f40bd6db941b46e7a080b6804505292bb6933` — adds regressions for true 32-bit CMOVZ, true 16-bit CMOVNE (including preservation of the destination's upper half), and a false condition that leaves the destination unchanged.
- Existing concurrent source/README additions on this branch also document FCOMIP integer-flag semantics and VM86 rejection of 16-bit interrupt gates. Their tests/source are present in the current branch; do not attribute them to the commits above.

### Reconciled progress

Subjective source implementation estimates only; not correctness claims:

- Phase A — task switching: **100% source**.
- Phase B — paging: **100% source**.
- Phase C — exception/interrupt delivery: **89% source**. Added the 16-bit outer-IRET SP-wrap regression. Remaining work is a broad fault-precedence/partial-commit matrix, especially descriptor/TSS/IDT fetch faults, VM86 boundaries, and page faults during frame reads/writes.
- Phase D — CPU instructions: **92% source**. Added CMOVcc as a Pentium Pro compatibility extension, plus prior MOVZX/MOVSX, BSF/BSR, LSS/LFS/LGS and x87 subsets. Remaining work includes full x87 80-bit arithmetic and exception/rounding semantics, additional opcode families, exact undefined-flag behaviour and systematic prefix/encoding auditing.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. All new regressions remain uncompiled and unexecuted.

### Latest fetched revisions

- `runtime/src/cpu.rs`: `27e9585b0ad70fa256a5a864feac86989c94595f`
- `runtime/README.md`: `1ba4f5d7ceeb713f4daa42823b305594cf7c72f2`
- Fetch the live branch and current SHA before further edits.

Guardrails remain unchanged: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit ends with `[skip ci]`; no CI before 2027-01-01; no validation commands until implementation freeze.


## Continued Phase C/D implementation — IDT reserved-byte fault and BSWAP — 2026-12-23

A further source-only batch was committed on `runtime/v0-bootstrap`.

### Phase C — IDT gate validation

- `8eca145f28669f33f485c46e08dc493fb562d467` — adds `interrupt_gate_reserved_byte_faults_before_context_commit`.
- The regression supplies a nonzero reserved byte in a 32-bit interrupt gate and checks #GP with the vector's IDT error code, while verifying EIP, ESP, EFLAGS, CS and SS remain unchanged.
- This adds a specific gate-format fault-precedence/atomicity case. It does not close the broader IDT/TSS/descriptor/page-fault matrix or establish full exception-delivery correctness.

### Phase D — BSWAP

- `19ebd3ce8bf13aef47129cb5a99d03fda88ea667` — implements 0F C8–CF BSWAP r32. The opcode embeds the register number; no ModR/M byte is consumed. It reverses the four bytes and leaves EFLAGS unchanged.
- Adds `bswap_reverses_all_four_bytes_of_register` and `bswap_selects_each_encoded_register_without_modrm`.
- BSWAP is a 486-era extension, not an original 386 instruction.
- `502197cc91ba904591a2e081311f691826b2be4e` — documents the BSWAP compatibility extension in the runtime README.

### Reconciled progress

Subjective source implementation estimates only:

- Phase A — task switching: **100% source**.
- Phase B — paging: **100% source**.
- Phase C — exception/interrupt delivery: **90% source**. The reserved IDT gate byte fault now has a no-context-commit regression. Remaining gaps still include extensive nested-fault precedence, system-table page faults, TSS stack-switch partial commits, VM86 edge cases and independent architectural comparison.
- Phase D — CPU instructions: **93% source**. BSWAP joins CMOVcc, MOVZX/MOVSX, BSF/BSR, LSS/LFS/LGS and the implemented x87 subset. Remaining gaps include full 80-bit x87 precision/rounding/exception semantics, further opcode families, undefined-flag details, and systematic prefix/encoding coverage.
- Phase E — QEMU/Bochs differential verification: not performed.
- Phase F — retail main-menu/gameplay proof: not demonstrated.
- Validation: **deferred / 0%**. New tests have not been compiled or executed.

### Latest fetched revisions

- `runtime/src/cpu.rs`: `8f152bb1816eca46250e42303608b3f79337daac`
- `runtime/README.md`: `1ba1165789a243987cf53ca2f4debacaca7b86df`
- `NEXT_CHAT_PROMPT.md`: fetched pre-update at `82df351fe8a6c4d82742e13c769c079a3b2e0a65`; fetch again before any subsequent update.

Guardrails: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force-push; every commit ends with `[skip ci]`; no CI before 2027-01-01; no formatting/build/test/runtime probe until implementation freeze.


## 2026-12-24 — Phase C/D continuation session

- Re-read the current CPU implementation on `runtime/v0-bootstrap`.
- Phase D source change: removed the arbitrary eight-prefix decoder cap. The decoder now permits up to fourteen prefix bytes followed by the opcode, matching the 15-byte maximum instruction envelope for the prefix/opcode portion. A 15-byte prefix-only sequence raises typed #UD rather than treating another byte as an opcode.
- Added regression coverage for a 14-prefix + NOP maximum-length instruction and a 15-prefix sequence with no opcode.
- Commits:
  - `4cf15370b2ae9653466c889ffe1a1c23d644ee80` — prefix decoder change.
  - `7d136ac435ee60079973ec89a97e876275850ffa` — maximum-length prefix regression tests.
- Validation remains deliberately deferred: no cargo fmt, cargo test, build, differential runner, or retail probe was run. The new tests are source additions only and remain unverified.
- Phase C is not closed by this session. Exception-delivery fault-injection coverage, nested-fault precedence, descriptor/TSS partial commits, and VM86 boundary coverage remain open. Phase D remains open for operand/flag correctness, legal-prefix combinations, broader instruction coverage, and real 80-bit x87 arithmetic.
- Keep recorded estimates unchanged until implementation is broader and reviewed: C 90% source; D 93% source. Validation remains deferred.



## 2026-12-24 — Additional Phase D decoder and REP work

- Corrected x86 Group 1 prefix precedence: F0, F2 and F3 now replace one another in decode order; the last encountered prefix is effective. This prevents the prior false #UD for mixed F0/F2/F3 sequences and correctly distinguishes LOCK from REP.
- REP/REPE/REPNE prefixes are now ignored for non-string instructions rather than terminating the bootstrap interpreter with UnsupportedOpcode. String instructions continue to consume the repeat prefix in their string execution paths.
- Added regression coverage for F3/F2-prefixed NOP, both orders of LOCK/REP prefixes on memory ADD, REPE CMPSB stopping at the first mismatch, and REPNE SCASB stopping at the first match.
- Commits:
  - `1451e825330f6fb3d0290e267983fa0f8d4d3344` — Group 1 precedence and non-string REP handling.
  - `289cc658ac9dbd595280fe8860e2c882d37cf57a` — move the prefix-precedence test operand to guest RAM.
  - `a06a8bf95514e7eca26b3b9ce9fa7e2482508014` — REPE/REPNE string regression tests.
- Validation remains deferred: no Cargo tests, formatting, build, differential runner, or retail probe. All newly added tests remain unverified.
- Estimates remain C 90% source and D 93% source. This is targeted prefix/string correctness work, not completion of Phase C or D.



## 2026-12-24 — Full instruction-length enforcement and C fault-pair matrix

- Starting branch head: `fb3fed995f4eddc42d5d5b8e56726b06def7a062` on `runtime/v0-bootstrap`.
- Phase D implementation in `runtime/src/cpu.rs` now tracks the current instruction's starting EIP around the complete decode/execute step. The shared instruction fetch helpers validate the total byte range, so the 15-byte architectural limit covers prefixes, opcode, ModR/M, SIB, displacement and immediate reads—not just the prefix train.
- An overlong fetch raises typed `GuestFault::InvalidOpcode` (#UD) and leaves the architectural EIP at the faulting instruction start.
- Added regressions for an overlong disp32 fetch and for an immediate that begins after the first 15 bytes. The existing 14-prefix + one-byte opcode test remains the exact 15-byte success boundary; the 15-prefix-only test remains the missing-opcode #UD case.
- Phase C test coverage now enumerates every pair among the ten modeled `GuestFault` variants and checks the contributory/page-fault double-fault pairing rule, including benign and already-double-fault classes.
- Commits:
  - `d170c5df5d163b7fdea82f884215b3be97e8cc6b` — full instruction-length enforcement and regressions.
  - `fb3fed995f4eddc42d5d5b8e56726b06def7a062` — exhaustive modeled fault-pair matrix test.
- Validation remains deferred by instruction: no `cargo fmt`, `cargo test`, build, CI, differential runner, or retail probe was run. Treat all added tests and source changes as uncompiled and unverified.
- Known limitation: the new length accounting uses the instruction's EIP-relative fetch addresses and deliberately rejects fetch-address wrap before the 15-byte check. Full 16-bit CS/IP wrap semantics and page-fault-versus-overlength precedence at boundary cases still need architectural review.
- Progress estimates remain unchanged: C 90% source; D 93% source; validation 0%; E differential verification not started; F retail menu/gameplay not demonstrated. The new work is targeted coverage/correctness, not closure of either phase.
- Next C work: fault injection at IDT gate reads, descriptor reads/writes, TSS stack reads and each frame write; assert architecturally committed partial state. Next D work: systematic flag/undefined-flag audit and memory-fault partial-commit vectors, followed by the separate true 80-bit x87 representation/rounding/exception workstream.



## 2026-12-24 — Rotate semantics and operand-width correction (Phase D)

- Audited `compute_shift` and `exec_shift` and found rotate-specific correctness gaps.
- ROL/ROR/RCL/RCR now return/update only CF and OF; SF/ZF/PF/AF remain unchanged. A zero effective rotate count (including operand-width and operand-width+1 modulo cases) now leaves destination and all flags unchanged.
- OF is computed for an effective one-bit rotate, including counts that become one after the architectural modulo operation. RCL/RCR now calculate their one-bit OF according to the resulting MSB/CF relationship.
- Fixed `exec_shift` to read and write the actual 8/16/32-bit operand width. The 16-bit path previously used 32-bit register/memory accessors, risking clobber of the upper half of a register.
- Added pure flag/count regressions and execution-level tests for 16-bit upper-half preservation, arithmetic-flag preservation, and effective-zero ROL behavior.
- Commits:
  - `ce5d65cd5f6b282ba122ca6ad94ba29166562ac8` — rotate CF/OF semantics and zero-effective-count handling in the flag calculator.
  - `a51d0698d6e7ad746817b686431a7166577ecb4c` — keep the rotate flag vectors focused.
  - `369c53f4f254502cc78aba4f8e1c314695817b6d` — fix execution-level width and flag preservation.
- No tests/build/format/CI run. Source and regression tests remain uncompiled and unverified pending the agreed implementation freeze.
- Phase D remains incomplete: shifts with out-of-range counts and undefined flags need pinned reference vectors; x87 remains f64-backed and requires a real 80-bit representation plus rounding/exception semantics. Phase C still needs systematic delivery fault injection and partial-commit verification.



## 2026-12-24 — External-event error-code propagation (Phase C)

- Audited the interrupt-delivery entry points and found that a pending hardware interrupt was delivered through the same path as CPU exceptions. That lost the architectural EXT bit in selector/IDT error codes when delivery itself raised #GP, #TS, #NP, or #SS.
- Added a distinct deliver_external_interrupt entry point for the pending hardware-interrupt path. It delegates to the shared delivery implementation, then marks bit 0 (EXT) on selector/IDT error-code faults raised during that external event.
- The propagation is deliberately limited to #GP/#TS/#NP/#SS. It does not modify #PF error codes, where bit 0 means P (present/protection), nor the fixed #DF error code.
- Added regression coverage for external IDT-limit #GP (EXT set), CPU-exception IDT-limit #GP (EXT clear), a non-present target descriptor (#NP selector code includes EXT), and a page fault while reading the IDT (PF error bit 0 remains unchanged).
- Commits:
  - f976965dbebb110066a49f119815cc86320f1882 — preserve EXT on external-event delivery faults.
  - 07177978f3bbd38d05239fa6cb3aae1d8e5d50f5 — keep the regression focused.
- No Cargo formatting, tests, build, CI, differential runner, or retail probe was run. The new source and test are uncompiled and unverified.
- Phase C remains open. This closes one error-code propagation gap only; the descriptor/TSS fault-injection matrix and partial-commit review remain outstanding. Phase D remains open with broad flag/memory-fault vectors and true 80-bit x87 precision/rounding/exception behavior outstanding.
- Follow-up regression expansion: 4a01c1131809639565350e3d7bd5f4d7df9b32e6. Latest source branch head before this documentation update: 4a01c1131809639565350e3d7bd5f4d7df9b32e6.


## 2026-12-24 — Phase C external-event matrix and TSS stack fault boundary

- Refactored EXT error-code transformation into GuestFault::with_external_event. The mapping is now explicit and independently testable: #GP/#TS/#NP/#SS selector errors set bit 0; #PF preserves its P bit; #DF and exceptions without error codes remain unchanged.
- Added exhaustive unit vectors for all four selector-fault classes, both #PF P-bit states, #DF, #DE and #UD.
- Added a privilege-transition delivery fault test where the TSS ESP0 field is readable but the following SS0 field lies on an absent page. The test checks #PF(0), CR2=0x7000, unchanged CPL/CS/SS/EIP/ESP, and unchanged old-stack bytes.
- Commits:
  - f656a76e50deb62515f2c3547931db0fa6ffa4ad — centralize EXT error-code mapping and add class matrix.
  - a5e2e7186375834b088e2089c3e663162a7acfa9 — add TSS SS0-field page-fault ordering regression.
- No Cargo fmt/test/build, CI, differential runner or retail probe was run. New tests remain uncompiled/unverified as requested.
- C is still not complete. Existing coverage includes task-switch save/load fault order, IDT second-dword fetch, target descriptor fetch, ring-transition frame preflight, TSS ESP0 faults and #DF/triple-fault paths. Remaining C closure work is independent 80386 review plus additional fault injection around IDT first-dword fetch, GDT/LDT descriptor halves, accessed/busy-bit writes and task-gate metadata commit ordering.
- Current source-only estimate remains C 90% pending validation; do not inflate the phase percentage based on tests that have not been run.


## 2026-12-24 — Phase C delivery-fault matrix expansion

- Centralized external-event error-code transformation in GuestFault::with_external_event. The mapping is explicitly limited to selector-error faults (#GP/#TS/#NP/#SS); #PF P, #DF's fixed error code, and no-error-code faults remain unchanged.
- Added a complete unit matrix for those fault classes and an integration test that requests a pending hardware interrupt, faults while validating its gate, then verifies the resulting #GP error code includes EXT on the guest stack.
- Added three delivery-order regressions:
  - TSS ESP0 read succeeds but SS0 read page-faults: #PF is raised before privilege state or old-stack bytes change.
  - Target code descriptor is readable but its accessed-bit write faults under CR0.WP: the delivery fault escalates through #DF, and the descriptor byte remains unchanged.
  - An LDT target descriptor straddles a mapped/unmapped page boundary: the low dword read succeeds, the high dword fetch faults, and #DF delivery succeeds through a separate GDT descriptor.
- Commits:
  - f656a76e50deb62515f2c3547931db0fa6ffa4ad — EXT mapping helper and fault-class matrix.
  - a5e2e7186375834b088e2089c3e663162a7acfa9 — TSS SS0 read-fault ordering.
  - f2b5f0f99ee548c0ff5f818b1278b6705b9e6961 — descriptor accessed-bit write fault and #DF escalation.
  - 4eb38d20c8aaa1372a8edbe21da3f7bccb8d6d34 — pending hardware-interrupt integration regression.
  - 40e1380afdeaac8aa9ccd07708dcb8db916e14e1 — split LDT descriptor fetch fault.
- No Cargo fmt/test/build, CI, differential runner, or retail probe was run. All newly added tests remain uncompiled and unverified.
- Phase C remains open. The next remaining review points are IDT first-dword fetch, GDT/LDT descriptor low/high fetch and accessed-bit writes in other load paths, task-gate backlink/BUSY metadata write failures, and an independent 80386 architectural audit. Existing task-switch tests already cover outgoing partial saves, incoming field faults, backlink ordering, busy-state changes, and TR/CR3 commit boundaries.
- Keep C at 90% source-only until review and deferred validation; do not count added unrun tests as validated completion.
