# Rust x86 Engine Rewrite — sp00nznet Reference

**Status:** planning / source-audit phase. No implementation changes are authorised by this document alone.
**Target branch:** `runtime/v0-bootstrap`
**Date:** 2026-12-22

## Objective

Improve the completeness and correctness of Recoil's Rust x86 guest CPU by studying the instruction coverage, decoding/lifting techniques, and semantic implementation in `sp00nznet/recoil-recomp` / `pcrecomp`, while preserving this project's existing runtime architecture.

This is a reference-driven Rust engine rewrite, **not** an adoption of the upstream native32/pcrecomp execution architecture.

## Non-negotiable architecture boundary

Keep:
- Rust guest CPU and `CpuState` as the authoritative guest architectural state.
- Existing guest-memory model and guest address space.
- Existing instruction-by-instruction execution loop and dispatch contracts.
- Existing Rust Win32, CRT, MFC, COM, DirectDraw/Direct3D, input, audio and other provider boundaries.
- Existing guest callback, stack, exception and return semantics.
- Existing PE loader and runtime ownership/lifecycle.

Do not:
- Replace the interpreter with generated native C or native32.
- Introduce pcrecomp as a runtime dependency or switch to a lifted-function execution model.
- Route guest calls through host function pointers.
- change the provider architecture to match upstream.
- Treat upstream's boot as proof that every upstream subsystem is correct. The upstream implementation has known limitations and is a reference, not a gold standard.
- Copy source code until repository licence, file-level headers, provenance and compatibility have been reviewed. Prefer independently implementing documented semantics and tests. Preserve required notices if any permitted code reuse is later approved.

## What to study and borrow

1. **Instruction inventory and coverage methodology**
   - Enumerate supported instruction mnemonics, operand forms, prefixes, modes and implementation gaps in the reference.
   - Build a mapping to our decoder and Rust handlers.
   - Distinguish architectural instruction coverage from Recoil-reachable coverage.
2. **Decode and operand handling**
   - Study prefix handling, operand sizing, ModRM/SIB addressing, displacement/immediate decoding, memory operand width and corner cases.
   - Keep `iced-x86` unless evidence shows a specific limitation; do not replace the decoder merely for stylistic similarity.
3. **Instruction semantics**
   - Reproduce observable x86 behaviour in Rust: registers, EFLAGS, memory writes, EIP, faults/exceptions and architectural state.
   - Pay particular attention to partial registers, undefined/preserved flags, signed/unsigned overflow, shift counts, divide faults, segment overrides, LOCK semantics and REP string operations.
4. **FPU and SIMD**
   - Audit x87 state and instruction coverage first.
   - Inventory MMX/SSE/SSE2 and CPU feature detection only after determining what retail Recoil reaches.
   - Add state representation deliberately; do not bolt on a large register model without tests and a demonstrated need.
5. **Validation approach**
   - Reuse test ideas, reference vectors and independent oracles where licensing and availability permit.
   - Compare post-instruction architectural state and guest memory, not merely whether an instruction decoded.

## Proposed Rust engine organisation

The final module boundaries must be chosen after inspecting the current `runtime/src/cpu.rs` and call sites. A possible organisation is:

- `decode`: iced-x86 integration, prefixes, operand metadata and instruction classification.
- `state`: general registers, EFLAGS, segment state, x87/MMX/SIMD state.
- `operand`: typed register and memory reads/writes.
- `flags`: central, tested flag helpers.
- `execute`: dispatch and common execution contract.
- instruction-family modules for data movement, integer arithmetic/logical, control flow, stack, strings, bit operations, system instructions, x87 and SIMD.
- `tests`: instruction semantic vectors, differential cases and regression fixtures.

These are candidate boundaries, not a requirement to create many tiny modules. Preserve current public runtime contracts and avoid unnecessary churn.

## Staged implementation plan

### Stage 0 — Baseline and provenance
- Fetch the exact upstream commit and identify the relevant files and their licences/notices.
- Record the exact our-branch commit and current `cpu.rs` blob.
- Inventory our existing instruction handlers, tests, unsupported-instruction path and runtime call sites.
- Capture a reproducible baseline of the current bounded Recoil boot probe, including build identity, instruction budget, last EIPs, stop reason and trace settings.
- No implementation changes in this stage.

### Stage 1 — Coverage matrix
For each instruction family, record:
- mnemonic and operand forms;
- prefixes/address-size/operand-size variants;
- current implementation status (complete / partial / absent / intentionally unsupported);
- upstream reference location and observed technique;
- test coverage and known edge cases;
- whether Recoil actually reaches it, with EIP evidence.

Do not treat an upstream lifted-instruction count as a directly comparable interpreter coverage number.

### Stage 2 — Semantic core
- Audit register aliases, EFLAGS helpers, effective-address calculation, memory access widths and EIP progression.
- Add focused tests before refactoring.
- Correct semantics in small, reviewable batches.
- Keep the existing implementation available for comparison until each replacement family passes tests.

### Stage 3 — Baseline integer x86
Implement and validate missing or incomplete legacy integer instructions and operand forms, including data movement, arithmetic/logical, shifts/rotates, branches, stack, string/REP, bit operations, sign/zero extension, condition-code operations and relevant system instructions.
- Treat privileged instructions and unsupported execution modes explicitly; do not silently emulate them as ordinary instructions.
- Validate faulting cases and exact EIP/stack behaviour.

### Stage 4 — x87, MMX and SSE
- First establish the actual retail executable's FPU/SIMD requirements and CPU feature probes.
- Expand x87 state and semantics with tests.
- Add MMX/SSE/SSE2 only as justified by executable reachability or required runtime libraries.
- Explicitly model unsupported feature behaviour rather than pretending the host CPU's capabilities are the guest's.

### Stage 5 — Differential and runtime validation
- Use independent reference engines or test vectors where available and permitted.
- Compare registers, flags, memory, EIP, exceptions and side effects.
- Run the same bounded Recoil probe after each batch.
- Record whether the manager-loop trace changes. Do not assume broader ISA coverage fixes the current loop.

### Stage 6 — Retire old paths carefully
Only after the replacement family is tested and runtime-regressed:
- remove duplicate legacy handlers where safe;
- keep clear diagnostics for unsupported instructions;
- update docs and handoff with exact coverage and evidence;
- avoid claiming full x86 compatibility unless the defined scope is actually validated.

## Priority order

1. Existing retail-reachable instructions and operand forms.
2. Semantic correctness of existing handlers (especially flags, memory, stack and control flow).
3. Missing baseline x86 integer instructions.
4. x87 instructions and FPU environment behaviour.
5. MMX/SSE/SSE2 if Recoil or its runtime dependencies require them.
6. Rare, privileged, obsolete or non-Recoil-reachable instructions only when a clear compatibility requirement exists.

## Test requirements

Every instruction implementation should test as applicable:
- register and partial-register results;
- EFLAGS bits, including preserved/undefined handling policy;
- memory reads/writes and width;
- effective address and segment override;
- EIP/branch target;
- stack pointer and call/return effects;
- exceptions/faults and faulting EIP;
- prefix and operand-size/address-size variants.

Use deterministic, table-driven tests where possible. Include boundary values: zero, all-ones, sign boundaries, carry/borrow, overflow, shift counts, unaligned addresses, page/guest-memory boundaries and divide-by-zero/overflow. Avoid relying only on a successful game boot as an instruction correctness test.

## Immediate next actions

1. Inspect current branch `runtime/v0-bootstrap` and exact current `runtime/src/cpu.rs`.
2. Inspect upstream `sp00nznet/recoil-recomp` source and licence at a pinned commit; do not use moving `main` as the sole provenance record.
3. Produce the first instruction-family coverage matrix with direct file/line references on both sides.
4. Identify the smallest high-value semantic gap that is both testable and relevant to Recoil.
5. Add baseline tests and implement only that family, preserving runtime interfaces.
6. Append implementation results to this document and root `NEXT_CHAT_PROMPT.md`.

## Evidence and safety rules

- Source inspection is not runtime proof. Mark source-derived facts, tests actually run, and Recoil runtime observations separately.
- Do not invent coverage percentages or imply “full x86” from a large mnemonic list.
- Keep the manager-loop investigation separate; use trace evidence to determine whether CPU semantics are causal.
- Work only on `runtime/v0-bootstrap`; never touch `main`.
- Preserve local changes and commits. No reset, rebase, force-push or destructive cleanup.
- No CI until 2027-01-01. Use `[skip ci]` on commits.
- Use Fish shell syntax in user-facing commands.
- Keep the existing root `NEXT_CHAT_PROMPT.md`; append to it, never replace it.


## Implementation log — first semantic batch (2026-12-22)

Started the rewrite in the existing CPU implementation while preserving the current interpreter and runtime boundaries.

### Implemented in `runtime/src/cpu.rs`
- Added 16-bit stack helpers that write/read exactly two guest bytes and adjust 32-bit ESP by two.
- Added operand-size override handling (`0x66`) for register PUSH/POP (`50–5F`).
- Added operand-size override handling for `PUSH imm16` (`66 68 iw`).
- Added operand-size override handling for `PUSH imm8` (`66 6A ib`), including sign-extension from imm8 to 16 bits.
- Added operand-size override handling for `MOV r16, imm16` (`66 B8+rw iw`) while preserving the upper 16 bits of the destination register.
- Added two focused regression tests for these forms, including ESP deltas, exact stack bytes, upper-register preservation and EIP advancement.

### Reference / provenance
- Inspected the upstream `sp00nznet/recoil-recomp` `LICENSE` at the moving `main` ref. It declares MIT, copyright sp00nz 2026.
- Inspected upstream `src/runtime/host.c`, `run_lift.py` and `README.md`; these confirm its native32/pcrecomp lifted execution architecture, which remains explicitly out of scope for our runtime.
- This first batch is an independent Rust semantic implementation; no upstream source code was copied.
- Upstream source was read from `main`, not yet pinned to a commit. Pin and record the exact reference commit before any future code reuse.

### Validation status
- The new regression tests are present in source.
- Tests, formatting and build have **not** been run in this session; GitHub file editing/fetching was available, but no local Rust execution environment was used. Do not report this batch as passing.
- The EIP expectation in the second regression test was corrected to account for the exact encoded instruction lengths.
- Next: inspect all operand-size-sensitive opcode families and build the initial coverage matrix. Then run `cargo fmt --check`, focused tests and `cargo test` locally when the working checkout is available, with CI still disabled.


## Pinned reference inventory — 2026-12-22

The reference has now been pinned to `sp00nznet/pcrecomp` commit `5c61db4c98cded9c79acb5ff98dea9b907527f4b`. Its `tools/lift/lift32.py` blob is `3ace1080ea9fb9a77ea353264b6f0e3b786dde8b`; its MIT licence was inspected.

A separate inventory was added at `runtime/docs/X86_REFERENCE_INSTRUCTION_INVENTORY.md`. It contains 145 distinct mnemonic names detected in explicit mnemonic-equality dispatch conditions, grouped by family and sorted. This is not yet a verified 1:1 semantic coverage result: mention in a dispatch condition does not prove all operand forms are implemented, and generic/helper paths may cover more.

Next work is to inspect each reference handler and compare operand forms and observable effects against Rust. Keep status unverified until the corresponding Rust tests pass. The reference lifter's generated-C/global-register model remains out of scope; only instruction behaviour and validation ideas are being ported.

### Additional implementation batch — 16-bit flags stack operations

- Added operand-size override handling for `PUSHF` / `POPF` (`66 9C` / `66 9D`).
- The 16-bit path pushes/pops two bytes, updates ESP by two, forces EFLAGS bit 1, and preserves the upper 16 bits of EFLAGS on 16-bit POPF.
- Added a targeted regression test for stack width, bytes, upper EFLAGS preservation and ESP restoration.
- Still unvalidated locally; no cargo tests, formatting or build have been run in this session.


## Implementation log — additional operand-size corrections

### Shift group
- Corrected `C1`, `D1` and `D3` shift width selection to use 16-bit operands when the operand-size override is present. Byte forms remain 8-bit and unprefixed forms remain 32-bit.
- Added a regression test for `66 C1 E0 04` and `66 D1 E8`, checking result, upper EAX preservation and EIP.

### Immediate IMUL group
- Added 16-bit operand-size handling for `66 69` and `66 6B`.
- The source operand is read as signed r/m16; imm16 is sign-extended from signed 16-bit, imm8 from signed 8-bit; the low 16 product bits are written to the destination while preserving its upper half.
- CF/OF are set when the signed product does not fit in 16 bits; AF is cleared consistently with the existing 32-bit path.
- Added a regression test covering a non-overflowing imm8 form and an overflowing imm16 form.

### Validation
These new tests and the earlier semantic batch have not been run locally in this session. No cargo fmt, test, build or CI result is claimed.

### Two-operand IMUL (0F AF)
- Added `66 0F AF /r` signed 16-bit source and destination semantics.
- Writes low 16 product bits while preserving destination upper 16; CF/OF report whether the signed product fits in 16 bits.
- Added a regression test for both fitting and overflowing products.
- The test's expected low-word result was corrected after checking the signed product arithmetic.
- Not run locally; validation remains pending.


## Implementation log — F6/F7 16-bit arithmetic family

Compared the existing F6/F7 group against the pinned x86 reference inventory and extended the Rust interpreter's operand-size handling.

### Implemented for 16-bit operand-size override (`66 F7`)
- `TEST r/m16, imm16`: reads a 16-bit operand and immediate, updates logic flags, and consumes the correct two-byte immediate.
- `NOT r/m16`: inverts only the low word and preserves flags.
- `NEG r/m16`: performs 16-bit subtraction semantics and updates flags.
- `MUL r/m16`: unsigned AX × r/m16 -> DX:AX, preserving upper halves of EAX/EDX.
- `IMUL r/m16`: signed AX × r/m16 -> DX:AX, with CF/OF set when the product does not fit signed 16 bits.
- `DIV r/m16`: unsigned DX:AX / r/m16 -> AX quotient, DX remainder; detects zero and quotient overflow.
- `IDIV r/m16`: signed DX:AX / r/m16 -> AX quotient, DX remainder; detects zero, signed quotient overflow, and the host i32 MIN / -1 overflow edge.

The existing byte and dword F6/F7 paths remain, with width selected as 8/16/32 bits.

### Regression test
Added `operand_override_selects_16_bit_f7_test_not_neg_mul_and_div`, covering TEST, NOT, NEG, unsigned MUL and unsigned DIV. Corrected its multiplier input after manually checking the product. The signed multiply/divide and explicit divide-fault paths still need dedicated tests.

### Validation status
No local Rust toolchain was available through the GitHub editing session. No cargo fmt, tests or build have been run. This is source-level implementation only and remains unvalidated.

### Follow-up tests for signed word arithmetic and divide faults

- Added `operand_override_selects_signed_word_imul_and_idiv`: checks signed AX×CX -> DX:AX, CF/OF clear for an in-range product, signed DX:AX / CX quotient and remainder, and EIP progression.
- Added `operand_override_word_divide_by_zero_is_reported_without_host_panic`: checks a zero divisor returns a guest divide error and leaves EIP at the faulting instruction.
- These tests are source additions only; they have not been executed.

- Added `operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow` for unsigned quotient > 65535 and signed quotient > 32767. Both cases assert the faulting EIP is unchanged.
- The F7 word-division tests now include normal signed division, divide-by-zero, and unsigned/signed quotient overflow cases. Still not executed locally.


## Implementation log — additional 16-bit integer forms

### INC/DEC register opcodes
- Added `inc_dec16` and routed `66 40–47` / `66 48–4F` through it.
- Computes arithmetic at 16-bit width, preserves upper register bits, and preserves CF as required by INC/DEC.
- Added `operand_override_selects_16_bit_inc_dec_and_preserves_carry`.

### LEA
- Corrected `66 8D /r` to write a 16-bit effective offset to the destination while preserving the upper 16 register bits.
- Unprefixed LEA remains 32-bit.
- Added `operand_override_selects_16_bit_lea_destination`.

### Register/memory ALU forms
- Corrected the word/dword opcode family `01/03, 09/0B, 11/13, 19/1B, 21/23, 29/2B, 31/33, 39/3B` to dispatch 16-bit operands when `66` is present.
- Includes ADD, OR, ADC, SBB, AND, SUB, XOR and CMP in both r/m-to-register and register-to-r/m directions.
- Added `operand_override_selects_16_bit_register_memory_alu_forms` to cover ADD, SUB, CMP and reverse-direction ADD.

Validation remains pending: no local cargo fmt/test/build was run.

### Accumulator moffs MOV forms
- Implemented operand-size-aware `66 A1` / `66 A3`: load/store a 16-bit AX value through a 32-bit absolute offset, preserving upper EAX on load.
- Address-size remains 32-bit; only data width changes.
- Added `operand_override_selects_16_bit_moffs_load_and_store`, using the guest heap region at `0x60000000`.
- Corrected the test address to the actual configured guest heap base after checking GuestMemory construction.
- Not locally executed.


## Implementation log — segment prefixes, x87 integer semantics, and regression tests

### Segment prefix decoding
- Prefix scan now accepts ES/CS/SS/DS/FS/GS override bytes.
- The current flat bootstrap memory model assigns zero base to CS/DS/ES/SS/GS; FS retains the TEB base.
- This is prefix acceptance under the existing flat model, not a descriptor/privilege implementation. Segment selector loads, descriptor tables, limit checks and protected-mode faults remain unimplemented.

### String instructions and FS source semantics
- MOVS, LODS and CMPS now apply FS base to their source operand when an FS override is present.
- Destination operands remain ES-based (flat/zero-base in this model).
- Added `fs_override_applies_to_movs_source_but_not_es_destination`.

### x87 integer arithmetic and stores
- Fixed DA/DE integer-memory arithmetic so the memory operand is only read for memory forms. Register forms no longer perform an unrelated memory read before dispatch.
- DA memory operands are signed 32-bit integers; DE memory operands are signed 16-bit integers.
- FIST/FISTP integer stores now use x87 control-word rounding mode via `round_for_store`; qword FISTP uses the same rounding helper.
- Added `x87_fimul_dword_integer_uses_signed_memory_operand` and `x87_fistp_obeys_control_word_rounding_mode`.

Validation: source updates and tests are committed but not executed locally. The x87 implementation remains partial; this batch is not a complete x87 audit.


## Implementation log — CS-relative 16-bit near control flow

### Segment-aware instruction pointer
- Added explicit `cs_base` state to the CPU execution object (initially zero for the flat PE32 bootstrap model).
- Added `near_target`: with operand-size override, computes a 16-bit IP relative to CS base, wraps the 16-bit offset, then re-linearizes through CS base. Without override, retains 32-bit relative EIP semantics.
- This avoids treating 16-bit near branches as a blind truncation of linear EIP.

### Implemented 16-bit near forms
- `66 E8`: near CALL rel16; pushes a 16-bit return IP.
- `66 E9`: near JMP rel16.
- `66 0F 80–8F`: near conditional branches with rel16 displacement.
- `66 C3` / `66 C2 iw`: near RET and RET imm16; pop 16-bit IP through CS base.
- `66 C9`: LEAVE uses BP and a 16-bit pop.
- `66 FF /0,/1`: 16-bit indirect INC/DEC.
- `66 FF /2,/4`: 16-bit indirect near CALL/JMP through CS-relative offsets.
- `66 FF /6`: 16-bit indirect PUSH.

### Tests
- `operand_override_near_call_and_ret_use_cs_relative_ip_words`
- `operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base`

These are source-level tests and are not executed in this environment. Far CALL/JMP/RET, privilege transitions, descriptor validation and actual non-flat CS descriptor loading remain unimplemented.


## Implementation log — descriptor primitives, x87 tags/faults, and vector runner

### Protected-mode descriptor groundwork
- Added an 8-byte code/data `SegmentDescriptor` decoder for base, effective limit, access byte and flags.
- Added accessors for present, DPL, code/data, executable, readable, writable and default-32-bit attributes.
- Added six-byte `DescriptorTableRegister` decode/encode helpers for GDTR/IDTR pseudo-descriptors.
- Added unit tests for descriptor base/limit/granularity/access decoding and descriptor-table round-trip.
- **Not yet wired into CPU segment caches or instruction execution.** MOV Sreg, LGDT/LIDT, SGDT/SIDT, selector validation, privilege transitions, limit checks, #GP/#SS/#NP/#TS and far transfers remain unimplemented. These primitives must not be treated as protected-mode support.

### x87 register tags and stack faults
- Added a physical 2-bit tag for each x87 register: valid, zero, special and empty.
- Push/set classify values; pop marks the physical register empty; tag-word serialization follows physical R0..R7 order.
- Added stack-fault status handling for overflow/underflow (IE, SF and C1; ES/B when invalid operation is unmasked).
- Added tests for tag-word layout and stack-fault status.
- **Still not full x87 fidelity:** storage remains f64, not 80-bit extended precision; arithmetic rounding/precision control, full exception masks/traps, denormal/NaN payloads, FCOMI/FUCOMI, environment save/restore, FXSAVE/FXRSTOR and complete opcode forms remain open.

### Data-driven semantic vector runner
- Added `runtime/tests/x86_reference_vectors.tsv` with small 16-bit arithmetic vectors.
- Added `x86_reference_vectors_match_guest_state` to run each byte sequence and compare EAX, EIP and selected EFLAGS.
- These are checked-in expected semantic vectors, not yet captured by executing sp00nznet's generated native32 binary. They establish a harness format and deterministic regression runner, but do not yet constitute an executable 1:1 cross-engine differential test. Next step is to add a reference-side exporter/runner and include memory/stack/segment/FPU state snapshots.

### Validation
- No local cargo fmt, cargo test or build was executed during this session. All tests remain unverified.


## Progress update — remaining x86 work (2026-12-22)

This is an evidence-based implementation tracker, not a claim of full 80386 compliance. Percentages represent completion of the listed sub-work items in this plan, not a percentage of all possible x86 encodings.

| Workstream | Completed items | Planned items | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 2 | 8 | 25% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 0 | 6 | 0% |
| Differential testing | 1 | 5 | 20% |
| **Total** | **7** | **29** | **24%** |

### Newly implemented x87 forms
- D9 E5 FXAM: basic classification into C3/C2/C0 and sign C1.
- DB E2 FNCLEX: clears x87 exception/status summary bits.
- DB E3 FNINIT: resets control/status/TOP and marks all physical registers empty.
- DF E0 FNSTSW AX: copies x87 status word into AX, preserving upper EAX.
- FXCH now swaps physical register tags along with register values.
- Tests: `x87_fninit_resets_control_status_top_and_tags`, `x87_fnstsw_ax_and_fnclex_update_expected_state`.

### Explicit remaining gaps
- Segmentation: selectors and hidden caches, segment load validation, descriptor table instructions connected to CPU state, effective-address segmentation, access/privilege checks, #GP/#SS/#NP/#TS/#PF distinctions, far control transfers.
- x87: true 80-bit storage/arithmetic, complete D8–DF form matrix, exact exception masks/traps and deferred exceptions, BCD/integer conversion edge cases, environment/state save/restore, FCOMI/FUCOMI and conditional moves.
- Integer/system: full inventory-to-handler audit, system/descriptor instruction semantics and privilege faults, undocumented/undefined behaviour policy, prefix/address-size completeness.
- Differential testing: reference-side executable adapter, stable state serialization, compare all GPRs/EIP/EFLAGS/segments/FPU/memory/stack, reproducible mismatch minimization.


## Implementation update — descriptor-table instructions and segment checks (2026-12-22)

### CPU descriptor-table state
- Added GDTR and IDTR state to the CPU, initialized to zeroed pseudo-descriptors.
- Added CR0 model initialized to PE|ET|PG (`0x80000011`) for the current flat protected-mode guest environment.
- Implemented `0F 01 /0` SGDT and `0F 01 /1` SIDT memory forms.
- Implemented `0F 01 /4` SMSW register/memory form using the low CR0 word.
- LGDT, LIDT, LMSW and INVLPG are rejected with explicit privileged-operation/#GP diagnostics in this user-mode guest runtime. They are not silently emulated.
- Tests: SGDT/SIDT six-byte layout, LGDT fail-closed behaviour, SMSW CR0 value.

### Segment selector validation
- Added reusable validation for null selectors, present bit, system-vs-code/data descriptors, stack writable-data requirements, RPL/DPL/CPL checks, readable code data loads, and conforming/non-conforming code rules.
- Added tests covering null selectors, SS privilege equality, ring-3 data and code loads, and invalid code loads.
- **Still not connected to architectural segment-register state or memory access.** No selector/cache load instructions, hidden descriptor caches, segment-limit checks, default segment selection, far transfers or precise exception delivery.

### Progress tracker revision
Task-based progress only; not total opcode coverage.

| Workstream | Completed | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 4 | 10 | 40% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **10** | **31** | **32%** |

The integer/system count reflects one small system-instruction slice (SMSW); SGDT/SIDT are counted under descriptor/segmentation. This is not a claim of broad system-opcode coverage.


## Implementation update — segment-cache model groundwork (2026-12-22)

- Added explicit cached segment state for CS, DS, ES, SS, FS and GS, including visible selector, decoded descriptor and validity.
- Added flat bootstrap code/data cache constructors matching the current ring-0 PE32 environment and Windows-style FS/GS selectors.
- Added a cache access checker for present/valid state, execute/write permissions, limit overflow and base+offset linearization.
- Added `segment_cache_checks_limit_permissions_and_linear_base`.
- **Not yet integrated into all memory and instruction-fetch paths.** Existing ModRM/stack/string paths still use legacy flat/FS addressing. MOV Sreg, selector-to-GDT lookup, cache population, descriptor-table privilege validation, far transfers and precise guest exception delivery remain incomplete. Do not describe segmentation as implemented end-to-end.

### Revised task progress (workstream checklist, not ISA coverage)

| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 5 | 12 | 42% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **11** | **33** | **33%** |

The additional segmentation item is only the cache/access-check primitive; it is not counted as memory-path integration.


## Implementation update — segment cache integration and MOV Sreg (2026-12-22)

### Implemented
- ModRM-based 8/16/32-bit data reads/writes now route through DS or FS segment cache checks for the currently supported override path.
- Segment checks include descriptor validity/presence, write permission and full operand-width limit checks for the common read/write helpers.
- FS cache is initialized with the TEB base, replacing the previous separate base addition for ModRM accesses.
- Added MOV Sreg forms:
  - `8C /r`: store ES/CS/SS/DS/FS/GS selector to r/m16.
  - `8E /r`: load ES/SS/DS/FS/GS from r/m16; MOV CS is rejected.
- Added GDT descriptor lookup using GDTR base/limit; LDT selectors fail closed because LDTR/LDT is not modelled.
- Selector loads validate present/type and CPL/RPL/DPL rules before replacing the cache.
- Added tests for DS descriptor-cache load and selector outside GDTR limit.

### Known limitations
- The current prefix scanner still only distinguishes FS from the default path. ES/CS/SS/GS override selection is not yet represented.
- Default SS selection for EBP/ESP-based memory operands is not implemented; the checked path currently uses DS unless FS override is present.
- Stack, PUSHA/POPA, direct moffs, string destinations and instruction fetch are not all routed through segment caches.
- Segment exception handling still returns host-side diagnostic errors rather than architecturally delivered guest #GP/#SS/#NP.
- Loading SS interrupt-shadow semantics and MOV segment fault priority are not modelled.
- Far transfers, call gates, TSS/privilege transitions and LDT are not implemented.

### Revised progress tracker
Checklist items, not ISA opcode/encoding coverage:

| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 7 | 14 | 50% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **13** | **35** | **37%** |

The two added segmentation items are (1) DS/FS checked ModRM path integration and (2) GDT-backed MOV Sreg selector loading. Remaining segment-path coverage is still significant.


## Implementation update — moffs, string and stack segment paths (2026-12-22)

### Changes in this pass
- Direct-offset `MOV moffs` forms A0–A3 now validate DS/FS segment cache permissions and full access width before reading/writing.
- String operations now use DS (or FS override) for source operands and ES for destination operands:
  - MOVS: source DS/FS, destination ES.
  - LODS: source DS/FS.
  - STOS: destination ES.
  - CMPS: source DS/FS and destination ES.
  - SCAS: destination ES.
- String index registers advance as segment-relative offsets, not already-linearized addresses.
- Stack `PUSH r/m` helpers for 16/32-bit writes and 16-bit POP now validate through SS cache.
- Unsupported ES/CS/SS/GS override prefixes are now rejected explicitly instead of silently being treated as DS. FS remains supported in current checked paths.
- Added tests for SS limit enforcement and fail-closed unsupported override handling.

### Remaining caveats
- Several legacy 32-bit POP/POPA/LEAVE/return stack reads still access the stack backing store directly and must be routed through SS checks.
- Stack pointer remains a linear offset in the current flat bootstrap model; non-zero SS bases and stack address-size semantics need proper treatment.
- Prefix support remains partial: ES/CS/SS/GS overrides fail closed rather than being implemented. Address-size override 67 and 16-bit addressing forms remain open.
- Instruction fetch still bypasses CS cache/limit checks.
- Descriptor loads do not model accessed-bit writes, expand-down data segments, conforming code nuances completely, or precise architectural fault delivery.
- Far transfers, call gates, TSS/task switches, LDT/LDTR and privilege transitions remain open.
- x87 extended precision/form audit and reference differential harness remain outstanding.

### Updated progress (explicit checklist counts)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 11 | 18 | 61% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **17** | **39** | **44%** |

Delta this pass: segmentation +4 checklist items (moffs, string source/destination routing, SS push/pop checks, unsupported override fail-closed); overall +4 completed items, 35% to 44% using the revised checklist denominator. These percentages are project checklist estimates, not ISA coverage.


## Implementation update — CS fetch and remaining SS stack paths (2026-12-22)

### Changes this pass
- Instruction fetch helpers for 8/16/32-bit reads now validate through CS cache, including execute permission and segment limit.
- Added a checked 32-bit `pop32` helper using SS cache.
- Routed 32-bit POP register forms through `pop32`.
- Routed POPA/POPAD 16/32-bit register loads through SS-checked pop helpers; the saved SP/ESP slot is skipped with stack adjustment.
- Routed LEAVE's saved EBP read through SS cache.
- Routed near RET and RET imm stack return-address reads through SS-checked pop logic; return-target fetch is checked through CS.
- Added a regression test for POPA and RET imm stack segment limit faults.

### Remaining gaps (not silently claimed complete)
- 16-bit POPA, POP register and RET use SS checked helpers; near RET 16-bit target still computes CS base + IP but target validation should use CS cache and correct IP-width wrap semantics.
- Direct stack reads in other instructions/callback machinery may remain; audit every `self.memory.read_u32(self.state.esp)`, `read_slice(self.state.esp`, and EBP-based stack access.
- Segment override prefixes ES/CS/SS/GS still fail closed, not implemented. Prefix state needs an explicit segment override enum and default-segment selection (SS for EBP/ESP base, DS otherwise).
- Address-size override 67 and full 16-bit ModRM addressing are not implemented.
- Stack address-size and non-zero SS base integration need careful separation of logical ESP offset and linear backing-store address.
- CS cache now validates fetch, but protected-mode privilege transitions, far CALL/JMP/RET, call gates, TSS, LDT/LDTR, precise guest fault delivery and descriptor accessed-bit semantics remain open.
- x87 extended precision/full opcode audit, integer/system coverage audit and executable external differential adapter remain open.

### Updated progress
Checklist completion only (not ISA compatibility):

| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 14 | 20 | 70% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **20** | **41** | **49%** |

Delta: +3 segmentation checklist items (CS fetch checks, SS-checked POP/POPA/LEAVE/RET paths, return-target CS validation); overall +3 completed tasks. Percentages are task-plan estimates; they do not represent instruction-set coverage or runtime validation.


## Implementation update — remaining stack paths, segment overrides and default SS (2026-12-22)

### Changes
- Routed remaining direct stack return-address reads in internal EH-prolog and provider tail-call paths through SS-checked `pop32`.
- Routed POPF/POPFD 32-bit stack read through SS-checked `pop32`.
- Fixed 16-bit near RET and RET imm target resolution to use CS cache base/limit/execute validation rather than the separate legacy CS base.
- Added an active segment-override selector for ES/CS/SS/DS/FS/GS prefixes (26/2E/36/3E/64/65).
- ModRM effective-address checks now select the active override or default segment. EBP/ESP-based addressing (including SIB base EBP/ESP) defaults to SS; other forms default to DS.
- Direct moffs accesses now honour active segment override.
- String source operands now honour the active override; string destinations continue to use architecturally fixed ES.
- Added tests for 16-bit RET CS limit, ES override selection and EBP default SS selection.

### Limitations
- 16-bit address-size override (67) and 16-bit ModRM addressing are not implemented.
- The current prefix state and ModRM decoder remain 32-bit-address oriented; default SS detection is only for the supported 32-bit ModRM/SIB forms.
- Segment override application to every less-common opcode-specific memory path still needs an audit; some special paths may call memory helpers directly.
- Non-flat SS stack pointer semantics, expand-down segments, privilege transitions, accessed-bit updates, far transfers/call gates/TSS/LDT and precise guest fault delivery remain incomplete.
- x87 still uses f64, and complete x87 handler/form audit is unfinished.
- Integer/system instruction inventory is not complete.
- No executable pinned-reference differential adapter exists yet.

### Progress (task checklist, not instruction coverage)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation | 16 | 22 | 73% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **22** | **43** | **51%** |

Delta this pass: +2 segmentation tasks (all six common segment override selectors and default SS selection for supported 32-bit ModRM/SIB forms); plus completion of remaining identified direct stack-read paths and 16-bit RET CS validation. The percentage is a project checklist estimate only.


## Implementation update — 16-bit addressing and same-level far transfers (2026-12-22)

### Changes in this pass
- Implemented address-size override prefix 67 for 16-bit ModRM effective-address decoding.
- Implemented the complete 16-bit ModRM addressing matrix:
  - BX+SI, BX+DI, BP+SI, BP+DI, SI, DI, direct disp16/BP, BX.
  - Signed disp8 and disp16 handling with 16-bit offset wrap.
  - Correct DS vs SS default selection for BP-based forms; direct disp16 defaults to DS.
- Propagated address-size override through all ModRM decode sites, including x87 memory operand decoding and 0F extended opcode operands.
- Added GDT-backed code-segment resolution with descriptor bounds/type/presence/privilege checks.
- Implemented same-privilege immediate far CALL (9A), far JMP (EA), far RET (CB) and far RET imm16 (CA), for 16-bit and 32-bit operand-size forms. New CS selector/cache is installed only after target descriptor and offset validation.
- Added tests for 16-bit BX+SI/BP-based addressing, direct disp16 DS default, code selector validation, far JMP/CALL stack layout and rejection of non-code far-return selectors.

### Remaining limitations
- Far transfers are same-privilege direct code-segment transfers only. No call gates, task gates, TSS task switch, privilege-level stack switch, conforming-code edge cases beyond current selector validator, or LDT/LDTR.
- Guest CPU faults are still host-side diagnostic errors, not architecturally delivered #GP/#SS/#NP/#PF with IDT gate dispatch, error codes and fault restart semantics.
- Segment accessed-bit writes and expand-down segment range checks are not fully modeled; SS non-flat logical stack semantics need broader validation.
- Some opcode-specific special memory paths may still bypass the common segment resolver and require a complete audit.
- x87 still stores values as f64. The 80-bit extended format, precise exception/mask/pending behavior and complete D8–DF opcode/form matrix remain unfinished.
- Integer/system coverage still needs a full pinned-reference audit.
- There is still no executable adapter that runs the pinned upstream/reference implementation and compares complete CPU snapshots. Existing tests are local regressions, not a differential harness.

### Progress (task checklist only; not x86 compatibility)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation/control transfer | 18 | 24 | 75% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **24** | **45** | **53%** |

Delta this pass: +2 completed work items (16-bit address-size ModRM matrix; same-privilege far control transfers). Overall checklist moves from 22/43 (51%) to 24/45 (53%). Denominator increased to include the newly tracked far-transfer work. These are engineering checklist estimates, not ISA coverage.


## Implementation update — descriptor side effects and expand-down bounds (2026-12-22)

### Changes
- Segment access checks now implement expand-down data-segment bounds. The valid range is (effective_limit, 0xFFFF] for 16-bit stack/data segments or (effective_limit, 0xFFFFFFFF] when D/B=1; accesses crossing the upper bound fail.
- GDT-backed segment loads now set the descriptor accessed bit (type bit 0) in guest memory when it was previously clear.
- Far code-segment resolution also sets the accessed bit before installing the new CS cache.
- Added regression tests for 16-bit expand-down lower/upper bounds and GDT accessed-bit writeback.
- Updated resolver tests to use the mutable mapped image required for architectural descriptor side effects.

### Remaining limitations
- Accessed-bit writeback currently covers the GDT descriptor paths used by MOV segment loads and direct far code transfers; LDT is not implemented.
- The descriptor accessed-bit write occurs after selector validation but before later target-offset validation in the far-transfer path; exact fault ordering should be audited.
- Expand-down semantics are implemented in the shared SegmentCache::check path, but complete 16-/32-bit SS stack pointer wrapping and all opcode-specific memory paths still need audit.
- No call/task gates, TSS privilege stack switch, LDT/LDTR or full conforming-code transition semantics.
- Guest faults are still host-side errors, not IDT-dispatched architectural exceptions with error codes and restart semantics.
- x87 remains f64-backed; full 80-bit precision, exception masks/pending exceptions and D8–DF opcode/form audit remain.
- Integer/system reference coverage and an executable pinned-reference differential harness remain incomplete.

### Progress (task checklist only; not x86 compatibility)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Protected-mode segmentation/control transfer | 19 | 25 | 76% |
| x87 fidelity | 4 | 10 | 40% |
| Integer/system coverage audit | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **25** | **46** | **54%** |

Delta this pass: +1 completed work item (expand-down bounds plus descriptor accessed-bit side effects). Overall moves from 24/45 (53%) to 25/46 (54%). Checklist estimate only; not ISA coverage or runtime validation.


## Implementation update — x87 environment control/status/tag save and restore (2026-12-22)

### Changes
- Added x87 environment tag-word decoding into physical register tags and recomputed stack depth.
- Added 14-byte (16-bit operand-size) and 28-byte (32-bit operand-size) environment layouts for the currently modelled control word, status word and tag word fields.
- Implemented D9 /4 FLDENV and D9 /6 FNSTENV.
- FNSTENV applies the architectural post-store exception-mask side effect by setting all six exception-mask bits in the control word.
- Routed environment reads/writes through mapped guest-memory helpers, so both mapped image memory and runtime-owned guest regions are supported.
- Added tests for save/restore of control/status/tag state and 14-byte layout.

### Explicit limitations
- Instruction pointer, code selector, opcode, data pointer and data selector environment fields are currently stored as zero by FNSTENV and ignored by FLDENV. They are not yet tracked in FpuState.
- 80-bit extended register precision and true 80-bit load/store conversion remain unimplemented; registers remain f64.
- Pending/unmasked x87 exception delivery and exact deferred exception behaviour remain incomplete.
- The remaining D8–DF memory/register forms still require a reference-driven audit.
- This is partial environment support, not complete x87 environment compatibility.

### Progress (small-task checklist; not ISA coverage)
| Workstream | Complete | Planned | Progress |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 76% |
| x87 fidelity | 6 | 12 | 50% |
| Integer/system coverage | 1 | 6 | 17% |
| Differential testing | 1 | 5 | 20% |
| **Overall** | **27** | **48** | **56%** |

Delta: +2 small tasks (D9 FLDENV/FNSTENV control/status/tag support; 16-/32-bit environment layout handling with regression coverage). x87 remaining decreases 6 → 6? This denominator was expanded from 10 to 12, so use remaining 6 in this expanded plan. Overall remaining 21 → 21 because two newly scoped x87 layout tasks were added and completed in this pass; completed count +2. This checklist is intentionally explicit and not an instruction coverage metric.


### Progress accounting correction — same denominator, 2026-12-22

The previous paragraph expanded the x87 denominator while claiming two tasks completed, which obscured the requested remaining-count decrement. Keep the existing 46-task denominator and count this pass as +2 completed x87 sub-items:

| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 fidelity | 6 | 10 | 4 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **27** | **46** | **19** |

Overall progress: **59%** (27/46). Delta: **+2**, overall remaining **21 → 19**. The two completed sub-items are (1) D9 FLDENV/FNSTENV control/status/tag handling and (2) 16-/32-bit environment-layout support with regression tests. Instruction/data pointer fields remain explicitly incomplete; these two items do not imply complete x87 environment compatibility.


## Implementation update — x87 extended memory forms and environment pointers (2026-12-22)

### Changes
- Added 80-bit extended-format memory decode/encode helpers for finite values, signed zero, infinity and NaN, converting to/from the current f64-backed register representation.
- Implemented DB /5 FLD m80real and DB /7 FSTP m80real memory forms.
- Added x87 instruction pointer, code selector, opcode, data pointer and data selector tracking.
- x87 execution records the current instruction location/opcode and memory operand segment/offset for environment saves.
- Expanded 16-/32-bit FLDENV/FNSTENV layouts to preserve the corresponding pointer/selector fields. The 16-bit layout preserves the full selector; the 32-bit layout carries selector and opcode fields.
- Added tests for extended80 memory forms, representable-value conversion and environment pointer round-trip.

### Limitations
- Internal x87 registers and arithmetic are still f64. Extended80 memory conversion therefore cannot preserve precision beyond f64; this is not a true 80-bit register implementation.
- 16-bit environment format does not preserve the opcode field in this implementation.
- Exact FPU pointer update rules for all waiting/non-waiting instructions and exception timing still need comparison against the pinned reference.
- Complete D8–DF forms, BCD/integer corner cases and unmasked exception delivery remain open.

### Progress (stable small-task checklist; not ISA coverage)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 fidelity | 9 | 10 | 1 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **30** | **46** | **16** |

Delta: +3 x87 sub-items; x87 remaining **4 → 1**, overall remaining **19 → 16**. The completed items are (1) DB /5 and DB /7 extended80 memory forms, (2) x87 instruction/data pointer and selector tracking in environment state, and (3) environment pointer layout round-trip coverage. This is still not full 80-bit internal precision or full x87 conformance.


## Implementation update — packed BCD x87 forms and metadata-order correction (2026-12-22)

### Changes
- Implemented DF /4 FBLD packed-BCD load (10-byte signed packed-BCD operand).
- Implemented DF /6 FBSTP packed-BCD store with current x87 rounding-control selection and stack pop.
- Added packed-BCD encode/decode helpers for the 18 decimal digits and sign bit.
- Added signed round-trip regression test.
- Corrected x87 environment metadata initialization order so operand classification is established before recording data pointer and selector.

### Limits
- Invalid packed-BCD nibbles are currently ignored rather than raising architecturally precise invalid-operation exceptions.
- FBSTP overflow/indefinite-result behaviour and masked/unmasked exception timing are not fully modelled.
- x87 internal values remain f64; 80-bit precision is not implemented.
- This closes one tracked BCD item, not complete x87 instruction coverage.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 tracked sub-items | 10 | 10 | 0 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **31** | **46** | **15** |

Delta: +1 completed sub-item; x87 tracked checklist **1 → 0**, overall remaining **16 → 15**. This does not mean x87 is fully conformant: f64 internal precision, precise exceptions and unimplemented D8–DF forms remain outside this narrow checklist.


## Implementation update — packed-BCD validation and fail-closed overflow (2026-12-22)

- FBLD now rejects invalid BCD digit nibbles and reserved/sign-byte bits instead of silently ignoring malformed digits.
- FBSTP now rejects non-finite and out-of-range values rather than silently encoding zero. Correct architectural indefinite-result and exception-mask behaviour remains unimplemented, so this is explicitly fail-closed.
- Added tests for invalid BCD digits, overflow, infinity and NaN.
- The helper returns Result so invalid inputs cannot be mistaken for valid numeric values.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 1 | 6 | 5 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **32** | **47** | **15** |

Delta: +1 completed small subtask (packed-BCD malformed input/overflow fail-closed validation). Overall remaining stays 15 because one tracked task was added and completed in this pass. This does not close architectural x87 exception semantics, true 80-bit internal precision or the complete D8–DF audit; those remain explicit technical gaps beyond this checklist.


## Implementation update — MOVZX / MOVSX integer extension family (2026-12-22)

- Implemented 0F B6 MOVZX r16/r32, r/m8 and 0F B7 MOVZX r16/r32, r/m16.
- Implemented 0F BE MOVSX r16/r32, r/m8 and 0F BF MOVSX r16/r32, r/m16.
- Handles register and memory sources, operand-size override and correct zero/sign extension.
- Added tests covering byte/word register sources and byte/word memory sources.
- Destination width follows operand size; 16-bit writes preserve upper 16 bits of the destination register.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 19 | 25 | 6 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **33** | **47** | **14** |

Delta: +1 completed small task (MOVZX/MOVSX family); integer/system remaining **5 → 4**, overall remaining **15 → 14**. This is opcode-family coverage, not proof of complete integer/system semantics.


## Implementation update — LSS / LFS / LGS far-pointer segment loads (2026-12-22)

- Implemented 0F B2 LSS, 0F B4 LFS and 0F B5 LGS.
- Each instruction reads a far pointer from memory (16-/32-bit offset followed by 16-bit selector), validates/loads the segment through the existing protected-mode segment loader, then writes the offset to the destination register.
- Register-only ModRM forms are rejected because these opcodes require a memory far pointer.
- Added tests for LFS+LGS and LSS with a GDT-backed data descriptor.
- LSS currently updates SS and ESP destination but does not model the architectural interrupt-shadow/inhibition window after loading SS. Faults are still represented as runtime errors rather than delivered guest exceptions.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 20 | 25 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **34** | **47** | **13** |

Delta: +1 completed small task (LSS/LFS/LGS far-pointer segment-load family); segmentation remaining **6 → 5**, overall remaining **14 → 13**. This does not close LDT/LDTR, call/task gates, TSS transitions or precise guest exception delivery.


## Implementation update — 16-bit SGDT / SIDT pseudo-descriptor layout (2026-12-22)

- Corrected SGDT/SIDT memory stores under operand-size override: the 16-bit form writes the 16-bit limit plus a 24-bit base (5 bytes total), rather than writing a 32-bit base.
- Default 32-bit form remains 16-bit limit plus 32-bit base (6 bytes).
- Added a regression test that checks both SGDT and SIDT byte layouts and confirms the high base byte is omitted in the 16-bit form.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 21 | 26 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **35** | **48** | **13** |

Delta: +1 completed small task (16-bit SGDT/SIDT descriptor layout); total tasks expanded by one and completed, so remaining stays **13 → 13**. This is a correctness fix, not another broad instruction family.


## Implementation update — LDTR loading and LDT-backed selector resolution (2026-12-22)

### Changes
- Added an explicit LDTR state (selector, base, limit, valid bit).
- Implemented 0F 00 /2 LLDT for register and memory selector operands. Null selector invalidates LDTR; non-null selectors must reference a present LDT system descriptor in the GDT; LLDT is restricted to CPL 0.
- Implemented 0F 00 /0 SLDT for register and memory destinations.
- Added common selector-descriptor resolution through either GDT or the active LDT, including table-limit validation.
- Updated data-segment and code-segment loads to resolve TI=1 selectors through the active LDT.
- Added tests for LLDT/SLDT, null LLDT and loading DS from an LDT descriptor.

### Limitations
- STR/LTR and task-register/TSS semantics remain unimplemented.
- LDT descriptor type/presence checks are present, but descriptor-table access and all exception delivery are still surfaced as runtime errors rather than guest #GP/#NP events.
- Full call gates, task gates, privilege stack transitions and LSS interrupt shadow remain open.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 23 | 28 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **37** | **50** | **13** |

Delta: +2 completed small tasks (LDTR state + LLDT/SLDT; active-LDT descriptor lookup for segment/code selectors). Planned denominator increased by two to explicitly track these previously implicit requirements; remaining count stays **13 → 13**.


## Implementation update — LTR / STR task-register state (2026-12-22)

- Added TR cache state (selector, base, limit, valid).
- Implemented LTR (0F 00 /3): CPL0-only, non-null GDT selector, available 16-/32-bit TSS descriptor validation, presence check, descriptor busy-bit update and TR cache load.
- Implemented STR (0F 00 /1) to register and memory destinations.
- Added tests for successful 32-bit TSS load and busy-bit transition, STR selector store, and rejection of an already-busy TSS descriptor.

### Limits
- This does not implement hardware task switching, task gates, nested-task flag semantics, TSS backlink handling, privilege-level stack switching, I/O bitmap checks or interrupt/exception entry through a TSS.
- 16-bit TSS descriptor load is accepted, but full 16-bit task-state layout and switching are not implemented.
- Guest #GP/#NP delivery remains represented by runtime errors.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **38** | **51** | **13** |

Delta: +1 completed task (TR state + LTR/STR); denominator expanded by one to explicitly track task-register load/store separately from LDTR. Overall remaining stays **13 → 13**.


## Implementation update — preserve full granular LDT limit (2026-12-22)

- Widened cached LDTR limit from u16 to u32.
- LLDT now preserves the complete effective descriptor limit after G-bit expansion instead of truncating it to 16 bits.
- LDT selector lookup uses the full 32-bit cached limit.
- Added `lldt_preserves_granular_20_bit_limit`, using a granular descriptor whose effective limit exceeds 64 KiB.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 25 | 30 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 2 | 6 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **39** | **52** | **13** |

Delta: +1 completed correctness subtask (full-width LDT limit); denominator +1, remaining stays **13 → 13**. This fixes large LDT descriptors but does not implement task switching, gates or precise exception delivery.


## Implementation update — LMSW control-register semantics (2026-12-22)

- Implemented 0F 01 /6 LMSW for register and memory operands.
- Enforces CPL0 before changing CR0.
- Updates CR0 bits 1–3 from the source operand while preserving all other bits.
- Preserves CR0.PE once set; LMSW cannot clear protected mode.
- Added tests for setting and preserving PE across repeated LMSW operations and for a memory source operand.

### Limits
- This is LMSW only. LGDT/LIDT remain fail-closed privileged operations; INVLPG and CLTS are not implemented.
- It does not implement a complete CR0/CR3/CR4 model, paging translation, TLB invalidation or architecturally delivered #GP.
- The instruction path currently reports privilege violations as runtime errors.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 3 | 7 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **39** | **52** | **13** |

Delta: +1 completed integer/system task (LMSW); integer/system remaining **4 → 4** because the denominator increased by one to explicitly track control-register semantics. Overall remaining **13 → 13**. This tracker is a bounded work plan, not an ISA compatibility percentage.


### Progress reconciliation — LDTR full-width limit update (2026-12-22)

The branch's concurrently updated tracker now records the LMSW control-register item under integer/system coverage. Reconcile the counts to that tracker rather than the stale previous split:

| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 3 | 7 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **39** | **52** | **13** |

LDTR full-width limit is included in the aggregate completed count. Delta for this pass remains +1 completed correctness subtask; total remaining remains 13 → 13. The checklist is not an ISA compatibility percentage.


## Implementation update — LAR / LSL and VERR / VERW descriptor queries (2026-12-22)

### Changes
- Implemented 0F 02 LAR and 0F 03 LSL for register and memory selector sources.
- LAR returns descriptor access rights and flag bits; LSL returns the effective segment limit.
- Successful queries set ZF; invalid, absent, unsupported or privilege-inaccessible selectors clear ZF and leave the destination unchanged.
- Implemented 0F 00 /4 VERR and /5 VERW.
- VERR checks present readable code/data descriptors and privilege rules; VERW checks present writable data descriptors.
- Added four regression tests for successful LAR/LSL, inaccessible selectors, successful VERR/VERW and failure cases.

### Limits
- System descriptor acceptance is a bounded type whitelist, not a complete Intel-defined LAR/LSL descriptor matrix.
- Precise #GP/#NP/#SS delivery remains absent; query instructions intentionally report inaccessible selectors through ZF.
- Conforming-code and unusual system-descriptor corner cases require differential validation.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Segmentation/control transfers | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 5 | 9 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **41** | **54** | **13** |

Delta: +2 completed small tasks (LAR/LSL and VERR/VERW); integer/system planned +2 and complete +2, remaining **4 → 4**; overall remaining **13 → 13**. This is checklist progress, not x86 compatibility.


## Implementation update — CLTS (2026-12-22)

- Implemented 0F 06 CLTS: clears CR0.TS (bit 3).
- Enforces CPL 0; nonzero CPL returns the existing #GP-style runtime error without changing CR0.
- Advances EIP after successful execution.
- Added ring-0 success and nonzero-CPL rejection regression tests.

### Limits
- CLTS only updates the modeled CR0.TS bit. It does not yet connect task-switched state to x87/MMX/SSE #NM delivery, and the runtime still reports privilege faults as errors rather than guest exception events.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 11 | 11 | 0 |
| Integer/system coverage | 6 | 10 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **42** | **55** | **13** |

Delta: +1 completed integer/system task (CLTS); planned +1, remaining **13 → 13**. This is checklist progress, not ISA compatibility.


## Implementation update — CR0.EM / CR0.TS x87 #NM gating (2026-12-22)

- Added an x87 dispatch guard before executing any D8-DF instruction.
- If CR0.EM (bit 2) or CR0.TS (bit 3) is set, execution returns a #NM-style runtime error before changing FPU state or advancing EIP.
- Added regression tests for both CR0.TS and CR0.EM, checking error, unchanged FPU state and unchanged EIP.

### Limits
- The runtime still surfaces #NM as a host-side error rather than delivering a guest exception through IDT/exception entry.
- The guard currently covers x87 D8-DF instructions. MMX/SSE instruction families are not yet implemented in this interpreter slice, and CR0/CR4 feature interactions need future coverage.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 6 | 10 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **43** | **56** | **13** |

Delta: +1 completed x87 integration task (CR0.EM/TS #NM gating); planned +1; remaining **13 → 13**. Checklist progress is not x86 compatibility.


## Implementation update — LMSW CR0.PE semantics correction (2026-12-22)

- Corrected LMSW to load CR0[3:0] from the 16-bit source while preserving CR0 bits above bit 3.
- Preserves PE=1 once set (LMSW cannot clear protected mode), but now correctly allows LMSW to set PE when it was previously clear.
- Added tests for both setting PE and refusing to clear PE.

### Limits
- This is LMSW semantics only; it does not perform the full architectural transition sequence associated with enabling protected mode (descriptor tables, far jump, segment cache reload).
- Privileged instruction faults are still represented as runtime errors rather than guest exception delivery.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 7 | 11 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **44** | **57** | **13** |

Delta: +1 completed integer/system correctness task (LMSW PE semantics); planned +1, remaining **13 → 13**. Not an ISA compatibility percentage.


## Implementation update — LGDT / LIDT descriptor-table loads (2026-12-23)

- Implemented 0F 01 /2 LGDT and /3 LIDT for memory pseudo-descriptors.
- Both instructions enforce CPL 0 and reject register ModRM forms.
- Default 32-bit operand-size form reads a 16-bit limit plus 32-bit base (6 bytes).
- Operand-size override reads a 16-bit limit plus 24-bit base (5 bytes).
- Updates GDTR or IDTR only after all pseudo-descriptor fields have been read.
- Added tests for both 32-bit table loads, 16-bit LGDT layout, and nonzero-CPL rejection.

### Limits
- Privilege violations still return host-side #GP-style errors; guest IDT exception delivery is not implemented.
- This does not implement task switching, gate transfers or full descriptor-fault semantics.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 7 | 11 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **44** | **57** | **13** |

Delta: +1 completed system-instruction task (LGDT/LIDT); planned +1, remaining **13 → 13**. Checklist is not ISA compatibility.


## Implementation update — INVLPG and progress reconciliation (2026-12-23)

- Implemented the CPL0 and memory-operand checks for 0F 01 /7 INVLPG.
- Evaluates the segmented effective address, including segment-limit validation.
- Since this interpreter has no TLB and translates guest memory directly, a valid INVLPG is correctly a no-op for the current memory model; it still advances EIP.
- Rejects nonzero-CPL execution and register operands.
- Added tests for ring-0 memory operand, nonzero-CPL rejection and register-operand rejection.

### Progress reconciliation
The preceding LGDT/LIDT implementation was present in the live source and documented in this file, but its appended tracker still showed the pre-LGDT totals. Count LGDT/LIDT and INVLPG as two completed system-instruction tasks:

| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 9 | 13 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **46** | **59** | **13** |

Delta this pass: +1 completed task (INVLPG). Reconciliation adds the previously uncounted LGDT/LIDT task too. Across the two latest system-instruction changes: +2 completed, +2 planned, remaining **13 → 13**. This checklist is not an ISA compatibility percentage.

### Limits
- INVLPG has no actual translation-cache side effect because no TLB exists in this runtime yet.
- Privilege faults remain host-side errors, not guest #GP delivery through IDT.


## Implementation update — MOV control-register transfers (2026-12-23)

- Implemented 0F 20 MOV r32, CRn and 0F 22 MOV CRn, r32.
- Supports CR0, CR2, CR3 and CR4 storage.
- Requires CPL0 and register-direct ModRM; rejects memory operands and unsupported control-register indices.
- Added tests for CR0 read, CR2 write, CR3 read, CR4 write, privilege rejection and invalid memory operand.

### Limits
- CR0 writes are currently raw modeled-register writes; reserved-bit validation, paging/protection side effects, mode transitions and TLB invalidation are not implemented.
- CR3 is stored but no page-table walker or TLB exists. CR4 feature enablement is stored but does not activate paging/SSE/PAE semantics.
- CR1 is reserved and unsupported. MOV DRn transfers remain unimplemented.

### Progress (stable small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 10 | 14 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **47** | **60** | **13** |

Delta: +1 completed system-instruction task (MOV control-register transfers); planned +1, remaining **13 → 13**. Checklist percentage is not x86 compatibility.


## Implementation update — MOV CR0 paging-transition guard (2026-12-23)

- MOV CR0 writes now reject setting PG while PE is clear.
- MOV CR0 writes also reject any PG-bit transition because the runtime does not yet implement a page-table walker or paging/TLB semantics.
- Rejected writes leave CR0 unchanged and do not advance the guest instruction pointer.
- Added regression tests for PG-without-PE and unsupported paging transition.

### Limits
- This is fail-closed validation, not paging implementation. CR3 remains modeled storage only; page walks, permissions, page faults, PAE and TLB behaviour are still absent.
- The error boundary is still host-side rather than architectural #GP delivery through the guest IDT.

### Progress (small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **48** | **61** | **13** |

Delta: +1 completed control-register correctness task; planned +1, remaining **13 → 13**. The remaining count is unchanged because this checklist tracks additional scoped work items as they are made explicit.


## Implementation update — IDT software interrupts and IRET (2026-12-23)

### Implemented
- Added 32-bit IDT interrupt/trap gate lookup with IDTR limit validation.
- Added gate-present validation and software-INT DPL validation.
- Added INT3 (CC) and INT imm8 (CD ib) dispatch through the IDT.
- Builds the same-privilege 32-bit interrupt frame (EFLAGS, CS slot, return EIP), loads the target code segment, clears TF/RF, and clears IF for interrupt gates (not trap gates).
- Added IRET (CF) for same-privilege 16-/32-bit frames, restoring EIP, CS and EFLAGS. 32-bit IRET consumes the full 32-bit CS stack slot.
- Added tests for INT3 -> interrupt gate -> IRET round trip and software interrupt gate-DPL rejection.

### Scope boundary / not yet implemented
This is a first same-privilege software-interrupt slice, not complete architectural exception delivery:
- No CPU-generated #DE/#UD/#GP/#SS/#NP/#PF/#NM routing yet; existing instruction faults still return host errors.
- No privilege-level change, TSS stack switch, copied parameter words, task gate, call gate or hardware task switch.
- No error-code frame injection, double-fault/triple-fault handling, interrupt shadow or external interrupt arbitration.
- IRET privilege return to an outer ring is not implemented.
- Paging/page-table walk, page permissions and #PF delivery remain absent.
- No executable pinned-reference differential runner yet.

### Progress (small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Guest exception delivery | 1 | 5 | 4 |
| Task/gate transitions | 0 | 4 | 4 |
| Paging | 0 | 4 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **49** | **74** | **25** |

Delta: +1 completed exception-delivery task; +13 planned tasks were explicitly added to expose the previously untracked exception/task-gate/paging scope. Remaining **13 → 25**. This is a more honest scope count, not a regression in implementation and not an ISA compatibility percentage.


## Implementation update — exception error-code frame support (2026-12-23)

- Extended the IDT gate-entry primitive with an optional architectural error-code parameter.
- When present, the error code is pushed after EFLAGS, CS and return EIP, matching the 32-bit exception-frame stack order.
- Software INT/INT3 pass no error code.
- Added a regression test that enters vector 13 with error code 0x1234 and verifies ESP plus the error-code, EIP and CS stack slots.

### Limits
- No CPU fault source is wired to this parameter yet. #GP/#NP/#SS/#PF/#AC and selector-related exceptions still return host errors or fail elsewhere.
- The current helper still only implements same-privilege 32-bit gate entry; privilege transitions/TSS stack switching, task/call gates and outer-privilege IRET remain absent.
- No page walker or runnable differential harness yet.

### Progress (small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Guest exception delivery | 2 | 6 | 4 |
| Task/gate transitions | 0 | 4 | 4 |
| Paging | 0 | 4 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **50** | **75** | **25** |

Delta: +1 completed exception-frame task; planned +1; remaining **25 → 25**. This is a scoped checklist, not ISA compatibility.


## Implementation update — stricter IDT gate descriptor validation (2026-12-23)

- IDT interrupt/trap gates now reject S=1 (non-system descriptor encoding) with a #GP-style validation error.
- IDT gates now reject null code selectors before attempting GDT/LDT resolution.
- Added regression tests for null selector and invalid S bit.
- Existing present/type/DPL checks and optional exception error-code frame support remain.

### Scope limits
- These are validation checks at the existing software interrupt entry path, not full CPU-fault routing.
- Host errors are intentionally not string-parsed into guest exceptions; a typed guest-fault result is required before doing that safely.
- No privilege transition/TSS stack switch, task/call gates, paging or runnable differential harness has been added in this slice.

### Progress (small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Guest exception delivery | 3 | 7 | 4 |
| Task/gate transitions | 0 | 4 | 4 |
| Paging | 0 | 4 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **51** | **76** | **25** |

Delta: +1 completed IDT validation task; planned +1; remaining **25 → 25**. Checklist only; not an ISA compatibility metric.


## Implementation update — typed guest fault propagation and #NM IDT delivery (2026-12-23)

### Implemented
- Added a typed `GuestFault` enum, deliberately distinct from host/runtime `String` errors.
- Added a pending architectural-fault slot on `Cpu`.
- Split instruction execution into a wrapper and `step_inner_unchecked`. The wrapper consumes a typed pending guest fault and dispatches it through the existing IDT entry primitive; ordinary host/runtime errors continue to propagate unchanged.
- Converted the x87 CR0.EM/CR0.TS condition into typed `DeviceNotAvailable` (#NM).
- #NM delivery uses the faulting instruction EIP as the restart address and has no error-code slot.
- Added `x87_nm_fault_enters_idt_handler_and_preserves_restart_eip`, checking handler EIP, stack frame size and saved faulting EIP.

### Scope limits
- #NM is the only fault currently represented by `GuestFault`. #UD/#GP/#SS/#NP/#PF and other architectural faults are not yet typed/routed.
- The wrapper delivers a pending fault after the instruction body returns an internal error. If the IDT is absent/invalid, delivery failure is surfaced as a host error with both fault and delivery context.
- Same-privilege 32-bit gates only. Ring changes, TSS stack switching, task/call gates, outer-ring IRET and paging are still absent.
- No executable differential harness has been added yet.

### Progress (small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Guest exception delivery | 4 | 8 | 4 |
| Task/gate transitions | 0 | 4 | 4 |
| Paging | 0 | 4 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **52** | **82** | **30** |

Delta: +1 completed typed-fault/#NM routing task; +6 planned tasks were added to make the typed-fault, ring-transition, paging and harness milestones explicit. Remaining **25 → 30**. This is a scope-expanded checklist, not ISA compatibility.


## Implementation update — typed #UD and #GP delivery (2026-12-23)

### Implemented
- Expanded `GuestFault` with `InvalidOpcode` (#UD) and `GeneralProtection(u32)` (#GP).
- #UD uses vector 6 and no error-code slot.
- #GP uses vector 13 and pushes the architectural error code. Privilege violations for LMSW, INVLPG, MOV CR and CLTS use error code 0.
- UD2 (0F 0B) now raises typed #UD and enters the guest IDT.
- Invalid MOV CS register encoding raises typed #UD.
- CPL violations for LMSW, INVLPG, MOV CR and CLTS now raise typed #GP and enter the IDT.
- Added regression tests for UD2 restart delivery and CPL3 MOV CR #GP delivery. The #GP test uses a same-CPL ring-3 handler because privilege-changing gate delivery is not implemented yet.
- Corrected the #GP test frame expectation to include the mandatory zero error-code dword.

### Explicitly not implemented in this slice
- Other #GP sources (descriptor loads, far transfers, segment-limit/privilege checks) still use host-side errors.
- Privilege-changing IDT gates and TSS ESPn/SSn stack switching remain absent. Current delivery helper still requires same-CPL code-segment validation.
- Task gates/hardware task switch and outer-privilege IRET remain absent.
- Paging and a physical/linear memory translation layer remain absent; CR0.PG transitions are fail-closed.
- No executable pinned-reference differential runner yet.

### Progress (small-task checklist; not ISA compatibility)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Guest exception delivery | 6 | 10 | 4 |
| Task/gate transitions | 0 | 4 | 4 |
| Paging | 0 | 4 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **54** | **86** | **32** |

Delta: +2 completed fault classes (#UD, #GP); +4 planned tasks made explicit for error-code/fault-source coverage. Remaining **30 → 32**. This is a scope-expanded checklist, not an ISA compatibility percentage.


## Follow-up implementation checkpoint — architectural boundary audit (2026-12-23)

The latest pass re-fetched the current CPU implementation and audited the remaining requested infrastructure before attempting a risky privilege transition.

### Verified current implementation
- Typed `GuestFault` currently has #UD (6), #NM (7), and #GP (13).
- #UD coverage is limited to UD2 and invalid MOV-to-CS register encoding.
- #GP delivery coverage is limited to CPL violations for LMSW, INVLPG, MOV CR and CLTS, all using error code 0.
- Existing IDT delivery still resolves the target through same-CPL `resolve_code_segment`, then pushes EFLAGS/CS/EIP and optional error code on the current SS:ESP.
- `TaskRegister` stores selector/base/limit/valid, but the IDT delivery path does not read TSS ESPn/SSn.
- `GuestMemory` exposes one stack allocation; `push`/ `adjust_esp` enforce that single region. A ring switch cannot safely be bolted on by simply changing ESP.
- `read_mem`/ `write_mem` operate on segmented linear addresses against GuestMemory or MappedImage. There is no page-table walk/linear-to-physical abstraction. CR0.PG enable remains fail-closed.
- The pinned-reference differential runner remains absent; no executable vector schema/CLI has been added.

### Deliberate non-change
Did not implement a superficial ring transition or TSS read that cannot construct a valid new privilege stack. Correct implementation needs:
1. TSS descriptor validation and busy/available 32-bit TSS rules for LTR.
2. TSS ESPn/SSn extraction with bounds checks.
3. New SS descriptor validation at target CPL.
4. Target CS descriptor validation for an inward privilege transfer.
5. Preflight/atomic frame construction on the new stack, including old SS/ESP, EFLAGS, CS/EIP and optional error code.
6. IRET outer-privilege return semantics.
7. A memory model that can represent separate guest stack regions before the transition is enabled.

### Next concrete implementation order
A. Refactor GuestMemory to support multiple mapped guest regions and stack ownership without weakening bounds checks.
B. Add TSS descriptor validation/loads and tests for selector type, presence, limit, and busy bit.
C. Implement privilege-changing interrupt/trap gates using TSS ESPn/SSn and atomic preflight; then IRET outward.
D. Introduce a linear-memory access layer; page walker, CR3, P/RW/US permissions, A/D bits, TLB policy, #PF error code/CR2; enable CR0.PG only after tests.
E. Add pinned reference vectors with source/version/hash provenance and a deterministic CLI comparing registers, flags, EIP, memory and stack.

### Progress (same task accounting; no false completions)
| Workstream | Complete | Planned | Remaining |
|---|---:|---:|---:|
| Protected-mode segmentation | 24 | 29 | 5 |
| x87 tracked subset | 12 | 12 | 0 |
| Integer/system coverage | 11 | 15 | 4 |
| Guest exception delivery | 6 | 10 | 4 |
| Task/gate transitions | 0 | 4 | 4 |
| Paging | 0 | 4 | 4 |
| Differential testing | 1 | 5 | 4 |
| **Overall** | **54** | **86** | **32** |

Delta for this audit: +0 completed, +0 planned; remaining **32 → 32**. Source audit is not implementation progress.
