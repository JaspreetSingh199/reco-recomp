# x86 reference instruction inventory — sp00nznet / pcrecomp

**Reference:** `sp00nznet/pcrecomp`
**Pinned commit:** `5c61db4c98cded9c79acb5ff98dea9b907527f4b`
**Reference file:** `tools/lift/lift32.py`
**Reference file blob:** `3ace1080ea9fb9a77ea353264b6f0e3b786dde8b`
**License inspected:** MIT, copyright sp00nz 2026. Any future direct code reuse must retain required notices and be reviewed file-by-file.
**Scope:** 145 distinct mnemonic names detected in explicit mnemonic-equality dispatch conditions in the pinned lifter source. This is a *source inventory*, not a claim that all operand forms or architectural semantics are fully supported.

## Important interpretation

The reference is a static x86-32-to-C lifter. Its mnemonic handlers emit code into a different global-register / generated-C execution model. Our project remains an instruction-by-instruction Rust guest interpreter. The inventory below is the reference surface to audit and reproduce semantically where appropriate; it is not a drop-in implementation list.

Mnemonic mentions can include special-case, partial, compatibility-only or incomplete handling. The actual handler body and operand forms must be reviewed before marking a row supported. Conversely, helper paths and generic handling may support forms without a simple equality check. Do not infer completeness from this list alone.

## Reference mnemonic set

### Integer, data movement, arithmetic, logic and bit operations

`adc`, `add`, `and`, `bsf`, `bswap`, `cbw`, `cdq`, `clc`, `cmc`, `cmp`, `cmpxchg`, `cmpxchg8b`, `cwd`, `cwde`, `dec`, `div`, `imul`, `inc`, `lea`, `mov`, `movd`, `movsx`, `movzx`, `mul`, `neg`, `not`, `or`, `sahf`, `sal`, `sar`, `sbb`, `shl`, `shld`, `shr`, `shrd`, `sub`, `test`, `xadd`, `xchg`, `xor`

### Stack, control flow and string operations

`call`, `enter`, `int`, `int1`, `int3`, `iretd`, `jecxz`, `jmp`, `jp`, `leave`, `loop`, `loope`, `pop`, `popaw`, `popf`, `push`, `pushaw`, `pushf`, `ret`, `retf`, `retn`, `scasd`, `xlat`, `xlatb`

### x87 FPU

`f2xm1`, `fabs`, `fadd`, `faddp`, `fbld`, `fbstp`, `fchs`, `fclex`, `fcos`, `fdecstp`, `fdiv`, `fdivp`, `fdivr`, `fdivrp`, `fild`, `fincstp`, `finit`, `fistp`, `fisubr`, `fld`, `fld1`, `fldcw`, `fldl2e`, `fldl2t`, `fldlg2`, `fldln2`, `fldpi`, `fldz`, `fmul`, `fmulp`, `fnclex`, `fninit`, `fnsave`, `fnstcw`, `fnstsw`, `fpatan`, `fprem`, `fprem1`, `fptan`, `frndint`, `frstor`, `fsave`, `fscale`, `fsin`, `fsincos`, `fsqrt`, `fst`, `fstcw`, `fstp`, `fstsw`, `fsub`, `fsubp`, `fsubr`, `fsubrp`, `ftst`, `fwait`, `fxam`, `fxch`, `fxtract`, `fyl2x`, `fyl2xp1`

### System, I/O, CPU state and miscellaneous

`cli`, `cpuid`, `emms`, `hlt`, `in`, `out`, `outsb`, `outsd`, `rdtsc`, `std`, `sti`, `wait`

## Full sorted inventory (145 mnemonics)

```text
adc add and bsf bswap call cbw cdq clc cld cli cmc cmp cmpxchg cmpxchg8b cpuid cwd cwde dec div emms enter f2xm1 fabs fadd faddp fbld fbstp fchs fclex fcos fdecstp fdiv fdivp fdivr fdivrp fild fincstp finit fistp fisubr fld fld1 fldcw fldl2e fldl2t fldlg2 fldln2 fldpi fldz fmul fmulp fnclex fninit fnsave fnstcw fnstsw fpatan fprem fprem1 fptan frndint frstor fsave fscale fsin fsincos fsqrt fst fstcw fstp fstsw fsub fsubp fsubr fsubrp ftst fwait fxam fxch fxtract fyl2x fyl2xp1 hlt imul in inc int int1 int3 iretd jecxz jmp jp lahf lds lea leave loop loope lss mov movd movsx movzx mul neg nop not or out outsb outsd pop popaw popf push pushaw pushf rcl rcr rdtsc ret retf retn ror sahf sal sar sbb scasd shl shld shr shrd std sti sub test wait xadd xchg xlat xlatb xor
```

## Coverage ledger

No per-mnemonic row is marked complete yet. Current Rust CPU source has substantial opcode-family handling, but a 1:1 comparison requires decoding the reference handler bodies and comparing operand forms/side effects. Use this status vocabulary:

- `not audited`: handler and current Rust behaviour not yet compared.
- `partial`: some forms or semantics exist, gaps known.
- `implemented-unverified`: handler exists but no adequate tests.
- `tested`: targeted semantic tests pass.
- `not-applicable`: reference special case is outside our guest CPU contract, with rationale.
- `missing`: no equivalent Rust implementation.

The next audit must add per-mnemonic status, operand-form notes, reference source line ranges and Rust implementation/test references. Do not fill statuses from assumptions.

## Next work

1. Inspect the complete reference handler for each mnemonic, recording all operand shapes and implicit register/flag/memory effects.
2. Map the handler to the existing Rust opcode dispatch and helpers in `runtime/src/cpu.rs`.
3. Identify actual gaps, prioritising the retail Recoil path and shared CRT/MFC runtime.
4. Add tests before or with each Rust semantic change.
5. Keep a separate ledger for decoder acceptance versus execution semantics. A decoder accepting an instruction is not implementation.
6. Include prefixes, 16/32-bit operand forms, segment/addressing cases, flags, faults, EIP and memory side effects.

## Provenance note

The upstream repository and file were pinned after inspecting the current `main` content. The pinned pcrecomp file blob matched the previously inspected source blob. The reference is MIT-licensed; this inventory is original documentation of mnemonic names and does not copy handler source.

## First handler-to-Rust comparison slice

The first focused comparison is the 16-bit operand-size stack/data-movement subset. Reference line numbers below are from the pinned `tools/lift/lift32.py` blob.

| Reference mnemonic | Reference handler locations | Rust implementation in this branch | Current audit status |
|---|---:|---|---|
| `push` | 827–832 | `push16`, register PUSH, immediate PUSH; 16/32-bit paths selected by operand override | Implemented in selected forms; not fully audited |
| `pop` | 979 | `pop16`, register POP; 16/32-bit paths selected by operand override | Implemented in selected forms; not fully audited |
| `pushf` | 1009–1021 | `66 9C` pushes low 16 EFLAGS bits; unprefixed path remains 32-bit | Implemented in selected forms; not fully audited |
| `popf` | 1024–1025 | `66 9D` pops low 16 EFLAGS bits, preserves upper 16, forces bit 1 | Implemented in selected forms; not fully audited |
| `mov` | 827, 832, 914 and other forms | `66 B8+rw iw` implemented; existing register/memory MOV forms include selected 16-bit cases | Implemented in selected forms; not fully audited |

Regression tests added in this batch:
- `operand_override_selects_16_bit_push_pop_and_preserves_upper_register_bits`
- `operand_override_selects_16_bit_push_immediates_and_mov_register_immediate`
- `operand_override_selects_16_bit_pushf_popf_and_preserves_upper_eflags`

These tests have been added to source but have not yet been run locally. The table intentionally does not mark the entire mnemonics complete: the reference supports more operand forms and the full Rust/reference semantic comparison remains outstanding.

## Second handler-to-Rust comparison slice

| Reference family | Rust opcode forms compared | Change in this batch | Audit status |
|---|---|---|---|
| Shift/rotate family (`shl/sal/shr/sar/rcl/rcr/ror`) | `C0/C1/D0/D1/D2/D3` dispatch | Corrected operand width for non-byte shift forms under `66`; added SHL/SHR regression coverage | Selected forms implemented; full family not audited |
| `imul` | `69` and `6B` immediate forms | Added signed 16-bit source/result and immediate handling under `66`; tested overflow flags | Selected forms implemented; full family not audited |

Rust tests added:
- `operand_override_selects_16_bit_shift_width_for_immediate_and_one_counts`
- `operand_override_selects_16_bit_immediate_imul`

The source comparison identified concrete operand-size gaps: shift opcodes previously treated every non-byte form as 32-bit, and immediate IMUL ignored the 16-bit override. The new code addresses those forms only. Do not infer the other shift/rotate variants or all IMUL forms are complete.

### Third handler-to-Rust comparison slice — IMUL

- Extended the `imul` comparison to two-operand `0F AF /r`.
- Implemented `66 0F AF` with signed 16-bit operands, 16-bit destination write, upper-register preservation and CF/OF overflow.
- Added `operand_override_selects_16_bit_two_operand_imul`.
- Immediate forms `69/6B` are covered by the previous batch. This is still selected-form coverage, not a complete IMUL audit.

## Fourth handler-to-Rust comparison slice — F6/F7 arithmetic

- Implemented the 16-bit `66 F7 /0` TEST, `/2` NOT, `/3` NEG, `/4` MUL, `/5` IMUL, `/6` DIV and `/7` IDIV forms.
- Word MUL/IMUL produce DX:AX; word DIV/IDIV consume DX:AX and write AX:DX. Upper halves of EAX and EDX are preserved.
- Added divide-zero, quotient overflow and signed i32 MIN / -1 guards for word IDIV.
- Added a regression test for TEST/NOT/NEG/unsigned MUL/unsigned DIV. Dedicated signed MUL/IDIV and fault tests remain outstanding.
- This closes selected operand-size gaps only; the full F6/F7 and instruction-set audit remains open.

### F6/F7 test expansion

- Added signed word IMUL and IDIV regression coverage, including DX:AX dividend, quotient/remainder and EIP.
- Added a divide-by-zero test asserting the guest fault is returned without advancing EIP.
- The full family remains unvalidated until the Rust test suite is actually run.

- Additional F7 tests now cover unsigned and signed word-division quotient overflow, with EIP preserved at the faulting instruction. Together with prior tests, signed division, divide-by-zero and both quotient-overflow cases have source-level regression coverage; execution is pending.

## Fifth handler-to-Rust comparison slice — 16-bit integer forms

- INC/DEC short-register forms `66 40–4F`: implemented at 16-bit width, preserving upper register bits and CF; regression test added.
- LEA `66 8D /r`: implemented 16-bit destination write; regression test added.
- Main register/memory ALU opcode family `66 01/03, 09/0B, 11/13, 19/1B, 21/23, 29/2B, 31/33, 39/3B`: now selects 16-bit operand reads/writes and flags rather than incorrectly using 32-bit forms.
- Covers ADD/OR/ADC/SBB/AND/SUB/XOR/CMP in both directions. Added a focused test covering ADD, SUB, CMP and reverse-direction ADD.
- These are selected-form comparisons; full per-mnemonic/operand coverage is still open and unexecuted.

### Sixth handler-to-Rust comparison slice — accumulator moffs
- `66 A1 moffs32`: 16-bit load into AX, upper EAX preserved.
- `66 A3 moffs32`: 16-bit store from AX.
- Absolute address remains 32-bit in this 32-bit guest address-size mode.
- Regression test uses mapped guest heap address `0x60000100`; test address was corrected to match the configured heap base.

## Seventh handler-to-Rust comparison slice — segment and x87 corrections

- Segment prefix scanner accepts 26/2E/36/3E/64/65. Flat segments currently have zero base; FS uses the TEB base. This is not protected-mode descriptor support.
- MOVS/LODS/CMPS apply FS base to source-side ESI operands; ES destination remains flat. Regression test added.
- x87 DA/DE integer-memory forms now read signed dword/word operands only for memory addressing modes. Register DA forms continue to report unsupported instead of accidentally attempting an unrelated memory read.
- x87 FIST/FISTP word/dword stores and FISTP qword store now use the x87 control-word rounding mode. Regression tests cover signed dword FIMUL and round-down FISTP.
- Tests: `fs_override_applies_to_movs_source_but_not_es_destination`, `x87_fimul_dword_integer_uses_signed_memory_operand`, `x87_fistp_obeys_control_word_rounding_mode`.
- Remaining x87 gaps include exception/status fidelity, stack tags/empty-register semantics, extended precision, integer indefinite results, and many unimplemented opcode forms. Segment selectors, descriptors and protected-mode checks remain open.

## Eighth handler-to-Rust comparison slice — 16-bit near control flow

- Added explicit CS base to CPU execution state and a helper that calculates 16-bit near targets as wrapped IP offsets re-linearized through CS base.
- Added 16-bit relative CALL/JMP, near Jcc, RET/RET imm16, LEAVE, and FF-group indirect INC/DEC/CALL/JMP/PUSH forms.
- Added tests for CS-relative near CALL/RET and near Jcc.
- This is not far-control-transfer or protected-mode support. Segment selector/descriptor state and validation remain open.

## Ninth handler-to-Rust comparison slice — descriptor/x87/vector groundwork

- Added 80386 8-byte segment descriptor decoder and six-byte GDTR/IDTR pseudo-descriptor codec, with tests.
- Added x87 physical tag-word tracking (valid/zero/special/empty) and basic stack-fault status bits, with tests.
- Added a data-driven TSV semantic vector runner comparing EAX, EIP and selected EFLAGS for four 16-bit arithmetic forms.
- Vector file: `runtime/tests/x86_reference_vectors.tsv`.
- Important limitations: descriptor primitives are not yet connected to segment registers or privileged descriptor instructions; x87 remains f64-backed and is not 80-bit extended precision; the vectors are manually pinned expected semantics, not output captured from running the upstream pcrecomp/native32 engine. Do not call these complete protected-mode, x87 or differential implementations.

## Tenth handler-to-Rust comparison slice — x87 control/status forms

- Added D9 E5 FXAM basic classification, DB E2 FNCLEX, DB E3 FNINIT and DF E0 FNSTSW AX.
- FXCH now swaps the physical x87 tag entries together with register payloads.
- Tests cover FNINIT state reset and FNSTSW AX/FNCLEX behaviour.
- This is a small extension, not complete x87 coverage. Extended precision and full exception fidelity remain open.

## Eleventh handler-to-Rust comparison slice — descriptor-table operations

- Added GDTR/IDTR state and CR0 state to the CPU.
- Implemented SGDT and SIDT memory forms plus SMSW register/memory form.
- LGDT/LIDT/LMSW/INVLPG are explicitly rejected as privileged operations in this user-mode guest execution model; no fake privileged state changes.
- Added segment selector validation helper for null selectors, present/type, stack writable-data, RPL/DPL/CPL, readable code and conforming code checks.
- Added tests for SGDT/SIDT descriptor layout, LGDT fail-closed, SMSW CR0 value and selector privilege rules.
- Segment validation is not yet wired into segment-register caches or memory accesses. This is not complete protected-mode support.

## Twelfth handler-to-Rust comparison slice — segment cache groundwork

- Added CS/DS/ES/SS/FS/GS cache records carrying selector, decoded descriptor and valid state.
- Added bootstrap flat code/data constructors and cache-level limit/permission/base validation.
- Added a focused segment-cache test.
- Cache checks are not yet wired into the CPU's existing memory, stack, string, or instruction-fetch paths. No claim of end-to-end protected-mode segmentation.

## Thirteenth handler-to-Rust comparison slice — segment register movement and cache use

- Added 8C MOV r/m16,Sreg and 8E MOV Sreg,r/m16 for supported ES/SS/DS/FS/GS loads; CS load is rejected.
- Added GDT selector lookup through GDTR, descriptor decode and privilege/presence/type validation; LDT selectors fail closed.
- Common ModRM 8/16/32-bit data read/write helpers now use DS or FS segment-cache checks.
- Tests: `mov_ds_from_gdt_selector_loads_descriptor_cache`, `mov_ds_rejects_selector_outside_gdt_limit`, and `modrm_memory_reads_and_writes_use_segment_cache_limits`.
- Remaining: default SS selection, all segment override prefixes, stack/moffs/string/fetch integration, architecturally delivered segment faults, SS interrupt shadow, far transfers, LDT and privilege transitions.

## Fourteenth handler-to-Rust comparison slice — moffs/string/stack segment routing

- A0–A3 direct-offset MOV forms now use DS/FS segment-cache validation, including full operand width.
- String operations now validate source through DS/FS and destination through ES; source/destination indices remain offsets when advanced.
- 16/32-bit push helpers and 16-bit pop validate through SS.
- Unsupported ES/CS/SS/GS override prefixes fail closed instead of silently falling back to DS.
- Tests: `push_and_pop16_obey_ss_segment_limit`, `unsupported_segment_override_is_not_silently_ignored`.
- Remaining direct stack reads (32-bit POP/POPA/LEAVE/RET), CS fetch checks, non-flat SS semantics, full override and 16-bit addressing remain open.

## Fifteenth handler-to-Rust comparison slice — CS fetch and SS stack reads

- 8/16/32-bit instruction fetch helpers now validate CS cache execute permission and segment limit.
- Added SS-checked 32-bit pop helper; routed POP register and POPA/POPAD forms through SS checks.
- LEAVE saved-EBP read now checks SS.
- Near RET and RET imm use SS-checked return-address reads and CS-checked return-target fetch.
- Test: `popad_and_ret_imm_use_segment_checked_stack_reads`.
- Remaining stack/direct accesses require a full grep-based audit. Far transfers, all segment overrides, address-size 67/16-bit addressing, precise guest faults and privilege transitions remain incomplete.

## Sixteenth handler-to-Rust comparison slice — segment override/default selection and stack closure

- Internal EH-prolog/provider tail-call return-address reads and POPF/POPFD now use SS-checked `pop32`.
- 16-bit near RET/RET imm targets use CS cache validation.
- Added active segment override selection for ES/CS/SS/DS/FS/GS; ModRM uses the override or default DS/SS based on EBP/ESP base selection, including SIB.
- Moffs uses active override; string source operands honour active override while destinations remain ES.
- Tests: `ret16_target_uses_cs_cache_limit_and_base`, `segment_override_selects_es_cache_for_modrm_access`, `ebp_based_modrm_defaults_to_ss_segment`.
- 67/16-bit addressing, opcode-specific special memory paths, non-flat stack semantics, far transfers and architectural faults remain open.

## Seventeenth handler-to-Rust comparison slice — 16-bit addressing and far control transfers

- Added 67 address-size override and 16-bit ModRM addressing matrix (BX/SI/DI/BP combinations, direct disp16, disp8/disp16, 16-bit wrap).
- Correct DS/SS default segment selection for 16-bit BP-based vs direct/other forms.
- Propagated address-size override into all ModRM decode sites, including x87 and 0F opcode paths.
- Added GDT-backed code selector resolution and same-level 9A/EA/CB/CA far CALL/JMP/RET/RET imm forms for 16-/32-bit operand sizes.
- Tests: `address_size_override_decodes_16_bit_bx_si_and_bp_forms`, `address_size_override_direct_disp16_uses_ds_not_ss`, `far_code_selector_resolution_checks_gdt_and_code_type`, `far_jmp_and_call_load_validated_code_segment`, `far_return_rejects_non_code_selector`.
- Remaining: call gates/task gates/TSS/privilege transitions/LDT; precise guest exception delivery; segment accessed bits and expand-down semantics; special memory-path audit; x87 80-bit precision/full opcode-form audit; integer/system reference audit; executable pinned-reference differential harness.

## Eighteenth handler-to-Rust comparison slice — expand-down bounds and descriptor accessed bit

- SegmentCache checks now enforce expand-down data/stack bounds using D/B to select 16-bit or 32-bit upper bound.
- GDT segment loads and direct far CS resolution set the descriptor accessed bit in guest memory.
- Regression tests: `expand_down_data_segment_rejects_lower_bound_and_accepts_upper_range`, `segment_load_sets_descriptor_accessed_bit_in_gdt`.
- LDT descriptor side effects, precise fault ordering, full stack pointer wrapping, privilege transitions and IDT exception delivery remain open.

## Nineteenth handler-to-Rust comparison slice — x87 environment subset

- Added D9 /4 FLDENV and D9 /6 FNSTENV.
- Added physical tag-word decode and stack-depth reconstruction.
- Added 14-byte 16-bit and 28-byte 32-bit environment layouts for control/status/tag fields.
- FNSTENV masks all six x87 exceptions after storing.
- Environment memory transfers use mapped guest read/write helpers.
- Tests: `x87_environment_store_and_load_preserve_control_status_and_tags`, `x87_environment_16_bit_layout_is_fourteen_bytes`.
- Not complete: instruction/data pointers/selectors/opcode environment fields are zeroed/ignored; x87 remains f64-backed; pending exceptions and complete D8–DF matrix remain open.

## Progress accounting correction — 2026-12-22

Keep the 46-task plan denominator unchanged for the x87 environment subset. Count +2 completed sub-items: D9 FLDENV/FNSTENV control/status/tag handling and 16-/32-bit environment layout with tests. Updated totals: segmentation 19/25 (6 left), x87 6/10 (4 left), integer/system 1/6 (5 left), differential 1/5 (4 left), overall 27/46 (19 left, 59%). Instruction/data pointer fields and full x87 environment fidelity remain open.

## Twentieth handler-to-Rust comparison slice — x87 extended memory and environment pointers

- Added DB /5 FLD m80real and DB /7 FSTP m80real.
- Added 80-bit memory format conversion helpers for finite values, signed zero, infinities and NaNs. Internal storage remains f64, so precision is not true extended precision.
- Track x87 instruction pointer, CS, opcode, data offset and data selector for environment saves.
- FLDENV/FNSTENV now round-trip pointer fields in the supported 16-/32-bit environment layouts; 16-bit layout preserves full CS selector and has no opcode field in this implementation.
- Tests: `x87_extended80_round_trips_representable_values`, `x87_fld_fstp_extended80_memory_forms`, `x87_environment_round_trips_instruction_and_data_pointers`, `x87_environment_16_bit_layout_preserves_full_code_selector`.
- Remaining x87 concerns: true 80-bit internal arithmetic, exact FPU pointer update and exception timing, full D8–DF forms and BCD/integer edge cases.

## Twenty-first handler-to-Rust comparison slice — packed BCD x87 forms

- Added DF /4 FBLD and DF /6 FBSTP for 10-byte signed packed BCD.
- Added packed-BCD conversion helpers and signed round-trip test `x87_packed_bcd_load_store_round_trips_signed_value`.
- Corrected x87 instruction metadata initialization order (operand classification before data pointer/selector recording).
- Invalid BCD digit exception behaviour, indefinite result, exact rounding/exception timing and f64-backed precision remain incomplete.

## Twenty-second handler-to-Rust comparison slice — packed-BCD input validation

- FBLD rejects invalid BCD nibbles and reserved/sign-byte bits.
- FBSTP rejects NaN, infinity and values outside the 18-digit packed-BCD range rather than silently emitting zero.
- Tests: `x87_packed_bcd_rejects_invalid_digits_instead_of_silently_coercing`, `x87_packed_bcd_rejects_overflow_and_non_finite_store`.
- This is fail-closed error handling, not architectural #IA/#MF delivery or indefinite-result emulation.

## Twenty-third handler-to-Rust comparison slice — MOVZX / MOVSX

- Added 0F B6/B7 MOVZX and 0F BE/BF MOVSX.
- Supports register and memory r/m sources and 16-/32-bit destination widths.
- Tests: `movzx_and_movsx_extend_byte_and_word_operands`, `movzx_and_movsx_read_memory_operands`.
- Remaining integer/system families include descriptor queries, remaining system opcodes and exact exception/privilege semantics.

## Twenty-fourth handler-to-Rust comparison slice — LSS / LFS / LGS

- Added 0F B2 LSS, 0F B4 LFS and 0F B5 LGS memory far-pointer forms.
- Supports 16-/32-bit offset width, selector validation through `load_segment`, and destination register update.
- Tests: `lfs_and_lgs_load_offset_and_segment_selector`, `lss_loads_stack_pointer_and_stack_segment_from_far_pointer`.
- Remaining protected-mode gaps include LDTR/LDT, call/task gates, TSS and privilege stack transitions, and architecturally delivered exceptions.

## Twenty-fifth handler-to-Rust comparison slice — 16-bit SGDT / SIDT layout

- SGDT/SIDT now store the legacy 16-bit operand-size pseudo-descriptor as a 16-bit limit and 24-bit base (5 bytes); default 32-bit operand size remains 6 bytes.
- Added `sgdt_sidt_store_24_bit_base_with_operand_override` to assert exact bytes for both table registers.

## Twenty-sixth handler-to-Rust comparison slice — LDTR and LDT descriptor resolution

- Added LDTR cache state and LLDT (0F 00 /2), SLDT (0F 00 /0).
- LLDT validates a non-null selector against a present GDT LDT system descriptor; null selector clears LDTR; privilege check requires CPL 0.
- Shared selector descriptor reader chooses GDT vs LDT by TI and enforces selected table limit.
- Data and code segment loads now resolve LDT selectors.
- Tests: `lldt_loads_gdt_ldt_descriptor_and_sldt_stores_selector`, `lldt_null_selector_invalidates_ldtr`, `data_segment_load_resolves_descriptor_from_ldt`.
- STR/LTR, TSS, task/call gates, precise guest exception delivery and LSS interrupt shadow remain incomplete.

## Twenty-seventh handler-to-Rust comparison slice — LTR / STR

- Added TR cache state and 0F 00 /3 LTR and /1 STR.
- LTR requires CPL0 and an available, present GDT 16-/32-bit TSS descriptor; sets the descriptor busy bit and caches selector/base/limit.
- STR stores TR selector to register or memory.
- Tests: `ltr_loads_available_32_bit_tss_and_marks_descriptor_busy`, `str_stores_task_register_selector`, `ltr_rejects_non_available_tss_descriptor`.
- Hardware task switching, task/call gates, TSS privilege stack switching, I/O bitmap and precise guest exceptions remain incomplete.

## Twenty-eighth handler-to-Rust comparison slice — full-width LDT limit

- Changed cached LDTR limit to u32 and retained the full effective descriptor limit including granularity expansion.
- LDT selector bounds checks now compare against the full 32-bit limit.
- Added `lldt_preserves_granular_20_bit_limit` for an effective limit above 64 KiB.

## Twenty-eighth handler-to-Rust comparison slice — LMSW

- Implemented 0F 01 /6 LMSW for register and memory source operands.
- CPL0 check; updates CR0[3:1], preserves other CR0 bits and cannot clear PE once set.
- Tests: `lmsw_updates_cr0_protection_bits_without_clearing_pe`, `lmsw_memory_operand_updates_cr0`.
- LGDT/LIDT, CLTS, INVLPG, paging and precise guest privilege exceptions remain open.

## Twenty-ninth handler-to-Rust comparison slice — LAR / LSL / VERR / VERW

- Implemented 0F 02 LAR and 0F 03 LSL with selector lookup through GDT/LDT, bounded descriptor type and privilege checks, ZF success/failure semantics and unchanged destination on failure.
- Implemented 0F 00 /4 VERR and /5 VERW with readable/writable descriptor checks and privilege rules.
- Tests: `lar_lsl_load_access_rights_and_effective_limit_from_gdt`, `lar_lsl_clear_zf_and_preserve_destination_for_inaccessible_selector`, `verr_accepts_readable_data_segment_and_verw_requires_writable_data`, `verr_verw_clear_zf_for_inaccessible_and_read_only_selectors`.
- Remaining: complete descriptor-type/privilege matrix and precise architectural fault delivery; task switching and differential harness remain open.

## Thirtieth handler-to-Rust comparison slice — CLTS

- Implemented 0F 06 CLTS, CPL0-only; clears CR0.TS and advances EIP.
- Added `clts_clears_task_switched_bit_at_ring_zero` and `clts_rejects_nonzero_privilege_level`.
- Remaining integration: connect CR0.TS to guest #NM behavior on x87/MMX/SSE use and deliver #GP architecturally.

## Thirty-first handler-to-Rust comparison slice — CR0.EM / CR0.TS x87 gating

- x87 D8-DF dispatch now checks CR0.EM and CR0.TS before calling the FPU handler.
- Either bit set produces a #NM-style error; FPU state and EIP remain unchanged.
- Tests: `x87_instruction_raises_nm_when_cr0_ts_is_set`, `x87_instruction_raises_nm_when_cr0_em_is_set`.
- Architectural IDT delivery for #NM remains unimplemented; MMX/SSE paths are not covered by this guard.

## Thirty-second handler-to-Rust comparison slice — LMSW CR0.PE semantics

- LMSW now loads CR0[3:0], preserving CR0[31:4].
- PE is sticky: source bit 0 may set PE, but cannot clear an already-set PE.
- Tests: `lmsw_can_set_protected_mode_enable`, `lmsw_cannot_clear_protected_mode_enable`.
- Does not implement the full protected-mode transition sequence; architectural guest exception delivery remains incomplete.

## Thirty-second handler-to-Rust comparison slice — LGDT / LIDT

- Implemented 0F 01 /2 LGDT and /3 LIDT, memory operands only, CPL0-only.
- Supports both 32-bit 6-byte and 16-bit 5-byte pseudo-descriptor layouts.
- Tests: `lgdt_and_lidt_load_32_bit_pseudo_descriptors`, `lgdt_loads_24_bit_base_with_operand_override`, `lgdt_and_lidt_reject_nonzero_privilege_level`.
- Guest #GP delivery remains a runtime error; task switching and gate semantics remain open.

## Thirty-third handler-to-Rust comparison slice — INVLPG

- Implemented 0F 01 /7 privilege check and memory-only operand validation.
- Resolves the segmented effective address and applies segment-limit checks; no-op invalidation is appropriate while the runtime has no TLB.
- Tests: `invlpg_is_accepted_at_ring_zero_with_memory_operand`, `invlpg_rejects_nonzero_privilege_level`, `invlpg_rejects_register_operand`.
- LGDT/LIDT (0F 01 /2,/3) are also now implemented in the live source; prior tracker counts had not incorporated that concurrent change. See progress reconciliation in the engine plan.

## Thirty-third handler-to-Rust comparison slice — MOV control registers

- Implemented 0F 20 and 0F 22 for CR0, CR2, CR3 and CR4.
- CPL0-only; register-direct ModRM only; unsupported CR index and memory form rejected.
- Tests: `mov_from_and_to_control_registers_round_trip_cr0_cr2_cr3_cr4`, `mov_to_control_register_rejects_nonzero_privilege_level`, `mov_control_register_rejects_memory_operand`.
- CR0/CR3/CR4 architectural side effects and paging are not modeled; MOV DRn remains open.

## Thirty-fourth handler-to-Rust comparison slice — MOV CR0 paging guard

- MOV CR0 write path rejects PG=1 with PE=0.
- Rejects PG transitions while paging infrastructure is absent, rather than silently updating CR0 and continuing with flat memory semantics.
- Both rejected writes preserve CR0 and EIP.
- Tests: `mov_cr0_rejects_paging_without_protected_mode`, `mov_cr0_rejects_unimplemented_paging_transition`.
- Paging implementation remains out of scope for this handler slice: page tables, permissions, #PF, PAE and TLB are still missing.

## Thirty-fifth handler-to-Rust comparison slice — IDT software INT and IRET

- Added 32-bit IDT interrupt/trap gate lookup, IDTR limit, present and software gate-DPL checks.
- INT3 (CC) and INT imm8 (CD ib) now enter same-privilege 32-bit gates.
- Interrupt gate clears IF; both gate types clear TF/RF. Frame pushes EFLAGS, CS dword slot, return EIP.
- IRET (CF) restores same-privilege 16-/32-bit EIP, CS and EFLAGS; 32-bit form consumes a full dword CS slot.
- Tests: `int3_delivers_through_present_32_bit_interrupt_gate_and_iret_returns`, `software_interrupt_rejects_gate_dpl_violation`.
- Not covered: CPU fault routing/error codes, ring transitions/TSS stack switch, task/call gates, outer-privilege IRET, paging/#PF and external interrupt arbitration.

## Thirty-sixth handler-to-Rust comparison slice — exception error-code frame

- IDT delivery helper accepts `Option<u32>` error code.
- Error code is pushed after return EIP, below the standard EFLAGS/CS/EIP frame.
- Software INT/INT3 supply `None`.
- Test: `exception_gate_entry_pushes_error_code_after_return_frame`.
- Fault-source routing and architectural #GP/#NP/#SS/#PF generation remain outstanding.

## Thirty-seventh handler-to-Rust comparison slice — IDT descriptor validation

- IDT gate validation now rejects S=1 and null code selectors before descriptor resolution.
- Tests: `software_interrupt_rejects_null_gate_selector`, `software_interrupt_rejects_gate_with_system_bit_set`.
- CPU-generated fault routing, privilege transitions/TSS, paging and differential harness remain outstanding.

## Thirty-eighth handler-to-Rust comparison slice — typed #NM delivery

- Added typed `GuestFault::DeviceNotAvailable`; it is not encoded in or inferred from host error strings.
- `step_inner` now wraps `step_inner_unchecked`, consumes a pending typed fault, and dispatches it through IDT. Non-fault host/runtime errors remain unchanged.
- x87 CR0.EM/TS checks raise typed #NM and restart at the faulting instruction EIP.
- Test: `x87_nm_fault_enters_idt_handler_and_preserves_restart_eip`.
- Remaining fault types (#UD/#GP/#SS/#NP/#PF), privilege-changing gates/TSS, paging and differential runner remain open.

## Thirty-ninth handler-to-Rust comparison slice — typed #UD/#GP

- #UD: vector 6, no error code. UD2 (0F 0B) and invalid MOV CS register encoding now set typed `GuestFault::InvalidOpcode`.
- #GP: vector 13 with error code. Privileged LMSW, INVLPG, MOV CR and CLTS at CPL>0 set `GeneralProtection(0)`; the frame includes #GP(0).
- Tests: `ud2_enters_invalid_opcode_handler_with_restart_eip`, `privileged_mov_cr_at_cpl3_enters_general_protection_handler`.
- The #GP test deliberately uses a same-ring-3 gate. Ring-changing gate/TSS switching is not implemented yet.
- Descriptor/segment #GP sources and other invalid encodings remain host errors; no blanket error-string conversion.

## Fortieth handler-to-Rust comparison slice — privilege/paging boundary audit

- Confirmed typed #UD/#NM/#GP are the only currently represented guest faults; current #GP sites are limited to privileged LMSW, INVLPG, MOV CR and CLTS at CPL>0.
- Current IDT gate delivery still validates target CS with same-CPL rules and pushes the frame on current SS:ESP. No privilege transition.
- TR metadata exists but delivery does not consume TSS ESPn/SSn.
- GuestMemory stack bounds cover one stack allocation; no multi-region stack mapping.
- Segmented access is not paged linear-to-physical translation; CR0.PG remains fail-closed.
- No executable differential vector runner.
- No compatibility percentage inferred from the checklist. This is an audit, not a completion increment.
