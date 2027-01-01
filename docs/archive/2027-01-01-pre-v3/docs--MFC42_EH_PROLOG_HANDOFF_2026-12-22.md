# Recoil runtime — MFC42 / MSVCRT _EH_prolog_ investigation addendum (2026-12-22)

This addendum records the latest installer-extracted MFC42 evidence. Keep it with the runtime handoff; do not treat it as an implementation approval.

## Newly verified evidence

Installer extraction path on the user's machine:
- $HOME/Recoil_Extract/msvc_dlls/mfc42.dll
- SHA-256: f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1
- PE32 / i386.

This hash is identical to the previously audited candidate MFC42 hash in the main handoff. It establishes byte identity between those two candidate files, not that the DLL is necessarily the exact retail runtime shipped for Recoil.

The disassembly at VA 0x5F40107D is an import thunk:
~~~asm
5f40107d: ff 25 6c f0 4c 5f    jmp dword ptr ds:0x5f4cf06c
~~~

The PE import table identifies IAT RVA 0x000CF06C as ordinal 0x0042, symbol _EH_prolog. The thunk therefore dispatches to the imported CRT implementation; it is not the implementation itself.

A caller at 0x5F4010AB does:
~~~asm
5f4010ab: b8 a2 f7 48 5f       mov eax,0x5f48f7a2
5f4010b0: e8 c8 ff ff ff       call 0x5f40107d
5f4010b5: 51                   push ecx
5f4010b6: 51                   push ecx
5f4010b7: 51                   push ecx
5f4010b8: 53                   push ebx
5f4010b9: 56                   push esi
5f4010ba: 8b f1                mov esi,ecx
5f4010bc: 57                   push edi
5f4010bd: 89 65 f0             mov [ebp-0x10],esp
5f4010c0: 89 75 ec             mov [ebp-0x14],esi
...
5f4010ca: 8b 4d f4             mov ecx,[ebp-0x0c]
...
5f4010cf: 64 89 0d 00 00 00 00 mov fs:[0],ecx
~~~

This is direct caller-side evidence that _EH_prolog must establish the EBP-relative frame and state expected by the MFC function. The function uses [ebp-0x0C] as the previous SEH-chain value and restores it to FS:[0] on its exit path. The exact CRT instruction sequence and complete register/stack effects remain unverified until the actual imported CRT implementation is inspected.

## Important correction to keep in mind

Do not infer the CRT DLL name solely from the symbol or the displayed bound address. The supplied objdump -p excerpt identifies the thunk's IAT slot, ordinal and symbol, but the import descriptor/module name must be read from the surrounding descriptor output. Also, the shown 0x7801A540 value is a bound address in the dump, not sufficient evidence of the exact runtime mapping or implementation bytes.

## Next exact investigation

On the user's CachyOS machine, run:

~~~fish
set -l mfc "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"

# Show the complete import descriptor surrounding the _EH_prolog IAT entry.
objdump -p $mfc | grep -n -B 24 -A 8 '_EH_prolog'

# Show all installer-extracted CRT DLL candidates and their hashes.
find "$HOME/Recoil_Extract" -type f \( -iname 'msvcrt.dll' -o -iname 'msvcr*.dll' -o -iname 'msvcp*.dll' \) -print

# Inspect the extracted DLL inventory if the CRT was not found above.
find "$HOME/Recoil_Extract" -type f -iname '*.dll' -print
~~~

Once the exact imported module is established, inspect its export table for ordinal 0x42 and _EH_prolog, then disassemble the implementation at the export RVA using the DLL's actual image base/RVA mapping. Record the CRT DLL SHA-256 and PE timestamp/version. If the installer did not include that CRT DLL, explicitly record that absence and use a separately identified candidate only as comparative evidence.

Then compare the real implementation's effects against the caller contract:
- entry ESP/EBP and return address placement;
- saved EBP / frame layout;
- SEH registration record layout and FS:[0] update;
- value left at [ebp-0x0C];
- callee-saved and volatile register effects;
- return convention and stack cleanup.

Do not implement a guessed _EH_prolog shim. The current runtime provider that returns without changing CPU state remains insufficient, but replace it only after the matching implementation or a fully evidenced ABI contract is available.

## Runtime handoff status

No runtime source was changed, no provider was registered, and no local build/test/runtime probe was performed as part of this addendum. Continue on runtime/v0-bootstrap; preserve the user's local changes, avoid main, and do not run CI before 2027-01-01.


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
