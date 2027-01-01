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
