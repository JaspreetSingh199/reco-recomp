## Retail MFC42 candidate hashes verified — 2026-12-25

The user supplied SHA-256 output for all five candidate DLL paths. **All five match** the expected retail hash:
`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

Therefore any of the five paths is byte-identical to the DLL used by the previous controlled probes. Recommended convenient path for the next run:
`/home/jaspreets/Development/recoil-recomp/game/mfc42.dll`

Confirmed executable:
`/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

Exact next command from repository root (Fish):
`fish ./recoil-boot-probe.fish /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe /home/jaspreets/Development/recoil-recomp/game/mfc42.dll --max-steps 2000000`

Before running the probe, pull branch `runtime/v0-bootstrap` and validate the new instrumentation:
`git pull --ff-only origin runtime/v0-bootstrap`
`cargo fmt --manifest-path runtime/Cargo.toml -- --check`
`cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime`

The probe script enables `RECOIL_EIP_TRACE` itself. It will build the release runtime unless `--no-build` is supplied. If validation passes, run the probe normally (without `--no-build`) and upload the resulting timestamped log directory as an archive. No need to copy DLLs; all five candidates are verified byte-identical. No CI.


## First bounded owner-state runtime trace — 2026-12-25 12:54 IST

Archive: user-provided `20261225-125452.tar.gz`.

Validation/evidence:
- Branch `runtime/v0-bootstrap`; HEAD `3cf0aa740144934b535557d978a75dfc81b0f710`.
- Exact retail inputs verified again: Recoil.exe SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL SHA-256 `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Release build succeeded (exit 0), with 38 warnings and no errors. The archive does not contain `cargo fmt --check` or `cargo test` output; do not claim those were run/passed.
- Probe exited 0 but stopped because the 2,000,000 guest-instruction budget was exhausted. This is not a normal application exit.
- Framebuffer remains 1024x768, SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`; menu trace still shows Game, Options, Help and the removal of Campaigns.

Runtime state, directly observed in the first 12 trace records:
- Owner object ESI = `0x004F3CA8`, vtable = `0x004D09E0`.
- At entry to the main poll routine (`0x00442D00`), `+0xC8=-1`, `+0xD0=0`, `+0x144=0`.
- By the empty-message poll path (`0x00442D72` onwards), `+0xD0=1`, while `+0xC8` remains `0xFFFFFFFF` and `+0x144` remains 0.
- At `0x00442D7C` / slot lookup `0x00443140`, index -1 is invalid; lookup returns EAX=0. At `0x00442D83`, EDI=0. The 16-slot array's first entry at `+0xD8` is also zero.
- At `0x00442D91`, EAX=1 is the result of `sete cl` / subsequent test setup; do not treat it as a general application state code. `+0x144` is still zero.
- At `0x00442DA0`, the branch condition is true and execution reaches `0x00442FBC`; EDI is zero there, so the code returns to the message poll loop without calling the slot object's virtual method or requesting quit.
- Therefore the observed loop is explained by a concrete owner state: owner active (`+0xD0=1)), no selected slot (`+0xC8=-1)), no selected slot pointer, and `+0x144=0`. This is not evidence of a broken Win32 message queue. It does not yet establish why the slot index remains -1 or which startup/registration path should set it.

Important trace instrumentation note:
- Existing bounded `RECOIL_EIP_TRACE` records show the owner state, selected slot, slot vtable, and +0x10 method target. The new slot lookup trace correctly avoids dereferencing an invalid index.
- The trace currently does not watch the owner activation method `0x00442C10` or the owner constructor entry `0x00442C70` (the latter did not appear in the run). Add those specific addresses plus the vtable callback targets to the watch list only if needed; no broad trace expansion.

Next research:
1. Audit every retail write to owner `+0xC8` and the slot array `+0xD8..+0x114`, then prove which writes target the object at `0x004F3CA8` (or its constructor/caller chain). The decisive missing transition is from index -1 to a valid [0,15] index, or a different owner initialization path if this object is not expected to select a slot during boot.
2. Inspect the virtual target actually called by `0x00442C10` at owner vtable `+0xAC`; determine why activation sets `+0xD0=1` while the selected slot remains unassigned.
3. Trace constructor/registration code and callers that populate the slot array. Do not assume that another object's +0x144 writer or matching field offsets belong to this owner.
4. Add narrowly targeted write tracing only if static xrefs cannot prove the owner-specific writer. Preserve bounded output and do not alter message queue behaviour or synthesize input.
5. No need to increase the instruction budget yet; this 2M run already captures the decisive stable state.

No gameplay claim: this remains a rendered retail startup/menu state, not proven interactive gameplay. No CI.


## Retail slot-index dataflow and next trace points — 2026-12-25

A fresh static disassembly of the verified retail executable (same SHA-256 recorded above) reveals where this owner object's slot index can change:

- In the owner poll routine at `0x00442D00`, the no-message path reaches `0x00442D72`, MFC helper `0x0048AE70`, and slot lookup `0x00443140`. It then observes the current owner fields.
- The event-processing path begins after the owner state `+0x144` is nonzero and reaches event-type dispatch around `0x00442DC9`–`0x00442DD7`.
- One event case at `0x00442E3A) reads a payload object from the event record, validates it, and can use the current selected slot. Another case at `0x00442E97) clears the current slot pointer and decrements the index.
- A registration/add-slot path at `0x00442E3A)–`0x00442E95` can increment `[ESI+0xC8]` at `0x00442E6D` and store an object pointer into `[ESI+index*4+0xD8]` at `0x00442E8E`. This is the direct owner-specific index/slot population path in this function.
- The trace did not hit any of these event-processing addresses in the 2M run. Therefore the current evidence says the owner remains at index -1 because no qualifying event reached this registration path during the observed run. It does not yet tell us whether the event should have been generated during startup, requires user input, or is intentionally deferred until later.

Instrumentation-only follow-up commit: `e2948c0a20bc7bb7c99a2a7360afd73e7fb5ca16` — `debug: trace retail event slot transitions [skip ci]`. It adds the event dispatch, slot increment/store, removal, and state-transition EIPs (`0x00442E3A`, `0x00442E45`, `0x00442E63`, `0x00442E6D`, `0x00442E70`, `0x00442E85`, `0x00442E8E`, `0x00442E97`, `0x00442EA2`, `0x00442EB1`, `0x00442EC6`, `0x00442EDC`, `0x00442EE2`, `0x00442EF6`, `0x00442F01`, `0x00442F11`, `0x00442F28`, `0x00442F3A`, and `0x00442FBC`) to the existing bounded `RECOIL_EIP_TRACE` list. These records reuse the existing owner/register/slot field output. This commit has not yet been locally built or tested.

Next probe should use the same exact retail inputs and a 2M budget initially. Inspect whether any new event-path addresses are reached, and whether `+0xC8` transitions from -1 and a slot pointer is stored. If none are reached, investigate which actual Win32/MFC message or initialization callback is supposed to enqueue/dispatch the event; do not synthesize one. Do not infer that user input is required without tracing event creation/callers.

## Retail event-slot probe and producer audit — 2026-12-25 13:01 IST

### Latest controlled probe

Evidence archive: user-supplied `20261225-130112.zip`.

- Branch: `runtime/v0-bootstrap`
- HEAD: `629769dad2516a8cddb9ce05c42f3b705615413a`
- Exact retail inputs verified:
  - Recoil.exe SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`
  - MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`
- Build exit code 0; probe command exit code 0.
- Probe stopped at its 2,000,000 guest-instruction budget. This is not a normal application exit.
- Framebuffer remains 1024x768; SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`.
- Worktree tracked state clean and synced with origin; only timestamped probe artifacts are untracked.
- The full runtime test suite and fmt check were run immediately before this probe: 638 passed, 0 failed, 0 ignored; fmt check passed. Compiler emitted 39 warnings, including unreachable-pattern warnings in CPU trace matching. These validation results are from the user's pasted terminal log, not from the probe archive itself.

### Event trace result

The newly watched registration/removal addresses did not appear in the boot-probe trace:
`0x00442E3A`, `0x00442E45`, `0x00442E63`, `0x00442E6D`, `0x00442E70`, `0x00442E85`, `0x00442E8E`, `0x00442E97`, `0x00442EA2`, `0x00442EB1`, `0x00442EC6`, `0x00442EDC`, `0x00442EE2`, `0x00442EF6`, `0x00442F01`, `0x00442F11`, `0x00442F28`, and `0x00442F3A`.

The bounded trace hit `0x00442FBC` 12 times. Every captured sample had:
- ESI owner = `0x004F3CA8`, vtable = `0x004D09E0`
- EDI = 0; selected slot = 0
- owner `+0xC8 = 0xFFFFFFFF` (-1)
- owner `+0xD0 = 1`
- owner `+0x144 = 0`
- first slot `+0xD8 = 0`

Thus the new trace confirms the same stable idle/empty-slot state. It does not establish why a registration event is absent or whether one should occur before user interaction. Do not label this a message-queue defect.

### Fresh static audit of the verified retail Recoil.exe

A fresh `objdump -D -Mintel` audit was performed against the uploaded executable with the SHA-256 above.

1. **Containing-object constructor chain:** `0x0042DFA0` calls owner initializer/constructor `0x00442C70` at `0x0042DFC0`. It later installs owner vtable `0x004D09E0` at `0x0042E043`. This matches the runtime owner vtable observed at ESI `0x004F3CA8`.
2. **Owner initialization call chain:** `0x0042E490` calls `0x00442C10` at `0x0042E4AD`. The owner vtable's `+0xAC` entry is `0x0042E220` (vtable base `0x004D09E0`, entry address `0x004D0A8C`). `0x00442C10` invokes that virtual method and, when it returns nonzero, sets owner `+0xD0=1`, clears `+0xD4`, and calls `0x00443160`. The observed `+0xD0=1` is therefore consistent with the activation branch having succeeded; it is not evidence that slot registration succeeded.
3. **Registration is event-driven in the poll routine:** at `0x00442D00`, event type 2 dispatches to `0x00442E3A`. That case reads an event payload, obtains the currently selected slot, calls slot/payload virtual methods, and on a successful predicate increments owner `+0xC8` at `0x00442E6D`, then stores the payload object into `[ESI + index*4 + 0xD8]` at `0x00442E8E`. Event type 1 dispatches to `0x00442E97`, clears the current slot, and decrements the index. These paths are not reached in the latest probe.
4. **The pending-event field:** after event-type handling, the poll routine advances its event cursor and decrements owner `+0x144` at `0x00442EF6`; the subsequent branch handles the empty count. The current trace sees `+0x144=0`, so no pending event record is processed.
5. **Do not conflate same-offset objects:** the separate writer at `0x00440DE52` writes `+0x144` on three pointer arguments from its own stack frame. The static listing alone does not prove those arguments include owner `0x004F3CA8`. The observed trace also reports a distinct manager-like pointer `0x004F3E48` at owner `+0xC4`-related diagnostics, while owner `+0xC4` itself is zero. Treat the objects separately until the caller and pointer identity are proven.
6. **Owner vtable detail:** entry `+0xAC` resolves to `0x0042E220`; entry `+0xA8` resolves to `0x00442A10`. The latter reads and clears the receiver's `+0xD0` field. Do not infer the slot object's `+0x10` target; no slot object is selected in the observed run.

### Next work — continue producer-side audit

Do not increase the instruction budget or change runtime/message behavior yet.

1. Trace the containing object's actual lifecycle from `0x0042DFA0` through the call to `0x00442C70`, then the `0x0042E490 -> 0x00442C10` activation call. Determine which objects are passed as `this` and how the runtime owner at `0x004F3CA8` relates to the containing object.
2. Follow `0x0042E220` and its call to `0x00442A50`; identify whether it constructs/registers the event producer or only performs unrelated initialization.
3. Trace all callers and dataflow into the writer at `0x00440DE52` and its sibling at `0x00440DFB8`. Prove whether any of their three `+0x144` targets can be the owner instance or its event-manager object.
4. Resolve the object rooted at `0x004F3E48`, its vtable/callback `0x0042E0F0`, and the relationship to the owner. Keep this distinct from owner `+0xC4` until pointer provenance is established.
5. Identify how the event record queue at owner offsets `+0x11C` through `+0x144` is populated. Follow writers of the event buffer, cursor `+0x124`, and count `+0x144`; establish the exact producer call path and event type before considering any runtime fix.
6. Only add a bounded write trace if static xrefs and caller analysis cannot prove pointer identity. No synthetic events, input injection, queue semantic changes, or speculative field writes.

No source implementation change was made during this audit. No gameplay claim is supported. Preserve all untracked probe archives/logs. Continue only on `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; all commits end in `[skip ci]`.

## Producer-side static trace — owner, global payload object, and event queue — 2026-12-25

Source: uploaded retail `Recoil.exe`, SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh disassembly with `objdump -D -Mintel`.

### Strongly established relationship

The global object at `0x004F3E48` is explicitly passed as an event payload to the owner at `0x004F3CA8` through the retail event-enqueue routine `0x00443160`:

- `0x00419800`: pushes zero, pushes `0x004F3E48`, loads ECX with `0x004F3CA8`, and calls `0x00443160`.
- `0x00434504`–`0x0043451A`: clears global `0x004F3E84`, loads ECX with `0x004F3CA8`, pushes zero and `0x004F3E48`, then calls `0x00443160`.
- These are two separate producer call sites targeting the same owner and payload object. This proves the relationship in the retail binary; it is no longer merely an offset-based hypothesis.

### Event queue layout and enqueue behavior

`0x00443160` is not the selected-slot registration function. It is an event-record enqueue routine for the owner:

1. Calls `0x00443140` to obtain the currently selected slot (owner `+0xC8` indexes the pointer array at `+0xD8`).
2. Allocates a 16-byte record and initializes:
   - record `+0x00 = 0`
   - record `+0x04 = 3` (event type 3)
   - record `+0x08 = first stack argument` (the payload pointer, `0x004F3E48` at both identified callers)
   - record `+0x0C = second stack argument` (zero at both identified callers)
3. Uses owner fields beginning at `+0x118) as queue/buffer state. The pending count is owner `+0x144`; the enqueue path increments it at `0x0044332E`–`0x00443303` (see full routine around `0x00443160) for growth/copy branches) and stores the record pointer into the queue storage.
4. If the owner already has pending records, the routine follows its buffer-growth/append path rather than overwriting the current record.

Important correction: the two confirmed callers enqueue **event type 3**, not the event type 2 registration path at `0x00442E3A`. Event type 2 is the separate branch that can increment `+0xC8` and populate a slot. Do not conflate queue insertion with slot registration.

### Consumer semantics

At `0x00442D00`, the owner poll loop reads the queue record at owner `+0x11C), obtains its type from record `+0x04), and dispatches:
- type 1 to `0x00442E97) (slot removal path),
- type 2 to `0x00442E3A) (slot registration path),
- type 3 to `0x00442DDD) (generic payload/event path).

For type 3, if a selected slot exists, its vtable method at `+0x18) is called. Then owner `+0xC8) is clamped into [0,15], the payload object's vtable method at `+0x0C) is called, and when that method returns zero the selected slot's corresponding method is called. The record cursor advances and owner `+0x144) is decremented. Therefore event type 3 is not itself the slot-registration operation.

### What this says about the latest probe

The latest 2M probe showed owner `0x004F3CA8` with `+0x144=0`, `+0xC8=-1`, and no selected slot. The new static xrefs prove that retail code has producer paths capable of enqueuing records for this owner, but the probe did not execute either identified producer call site (no runtime trace at these addresses was captured). Consequently:
- It is proven that `0x004F3E48` is used as an event payload for owner `0x004F3CA8`.
- It is proven that the two call sites enqueue type-3 records.
- It is **not** proven that these producer paths should execute during the observed boot/splash state.
- It is **not** proven that they are responsible for type-2 slot registration.
- It is **not** proven that the current runtime loses events or mishandles the event buffer.

### +0x144 writer correction

The earlier `0x00440DE52` and `0x0040DFB8` writes are in a multi-object initialization/setup routine. They write event count/state value 2 into three object pointers supplied through the routine's argument/descriptor data. The routine is not yet tied to owner `0x004F3CA8`; the two proven producer paths above instead call `0x00443160` directly, which appends event records and updates the owner queue state. Keep the setup routine's three target objects distinct until the caller supplies their identities.

### Next audit — prove producer reachability and event-type-2 origin

1. Find the vtable/callback references to `0x00419800` and establish when that callback is registered/invoked. It uses owner `0x004F3CA8` and payload `0x004F3E48`.
2. Trace the caller/dispatch context for `0x00434504)–`0x0043451A`; identify the object/event type represented by the source structure consumed by `0x004344B0).
3. Audit all callers of `0x00443160` and classify their payload/type arguments. Search for any producer that enqueues record type 2; that is the relevant slot-registration trigger.
4. Resolve the global payload object's constructor/vtable at `0x004F3E48` and the writes to its fields, including the relationship of `0x004F3E84` (cleared by the `0x00434504` caller).
5. If dynamic proof is needed, add bounded, opt-in traces at `0x00419800`, `0x00434504), `0x0043451A), `0x00443160), and the event consumer dispatch. Record owner, payload, record type, count before/after, and call stack/return address where the runtime supports it. Do not change queue semantics or synthesize events.

No runtime implementation change was made. No CI. Preserve branch `runtime/v0-bootstrap`, never touch `main`, preserve local changes, no reset/rebase/force push, and all commits end in `[skip ci]`.

## Follow-up: correct classification of 0x00443650 and vtable evidence — 2026-12-25

Source: uploaded retail `Recoil.exe`, SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. PE32 section mapping was read from the executable's section table; do not map raw offsets to VAs by adding the image base.

### Correction to the previous lead

The earlier description of `0x00443650` as a possible separate registration interface was too speculative. Its body is:

- Calls `0x00443140` to retrieve the currently selected slot from the owner.
- Loads two stack arguments into EDI and EBX.
- Calls helper `0x004A26B0` with those arguments.
- If a selected slot exists, invokes that slot object's vtable method at `+0x24`, passing the two arguments.
- Returns the selected slot pointer (or zero) and uses `ret 8`.

The function itself does not enqueue a record, increment owner `+0xC8`, or write the slot array. It is a selected-slot operation, not evidence of a type-2 registration producer. Do not use it as the registration explanation.

### Vtable reference

The owner vtable installed by constructor `0x0042DFA0` is `0x004D09E0`. The pointer to `0x00443650` occurs at `0x004D0A94`, which is vtable offset `+0xB4` from that owner vtable. This ties `0x00443650` to the owner object's virtual interface. A second pointer occurrence is at `0x004D20D4`; its owning object/class is not established here.

Separately, the PE-correct mapping for the data pointer table containing `0x00419800` is VA `0x004CF0E0`, raw file offset `0x000CDEE0` in `.rdata`. Its first dword is `0x00419800`; following entries include `0x00404E80`, `0x004B5630`, and `0x004B5860`. This is vtable-shaped data, but no constructor/vptr assignment or callback registration for that table has yet been proven. Do not claim the callback's owning class from this table alone.

### Confirmed call-site inventory update

A direct relative-CALL scan of the executable's `.text` section found these direct callers of `0x00443160`:
`0x004091A5`, `0x004093F5`, `0x0041577B`, `0x00419035`, `0x0041980F`, `0x00419841`, `0x0041A17B`, `0x0041BE7C`, `0x0041C555`, `0x0042EAD5`, `0x0042EAF4`, `0x0042EC97`, `0x0042EE8F`, `0x004332FA`, `0x004334D5`, `0x0043451A`, `0x00435C59`, and `0x00442C5E`.

A direct relative-CALL scan found these callers of the type-1 producer `0x004434B0`:
`0x004070EA`, `0x00407107`, `0x0040916A`, `0x0040918A`, `0x004093DA`, `0x00409405`, `0x0040C703`, `0x00414FAA`, `0x00415754`, `0x00415760`, `0x0041A16A`, `0x0041A724`, `0x0041C538`, `0x0041C544`, `0x004353C2`, `0x00435B72`, `0x00435B99`, `0x00435BD1`, `0x00435BDD`, `0x00435C04`, `0x00435C10`, `0x00435C48`, and `0x00435C6C`.

No direct relative-CALL sites to `0x00443650` or `0x00419800` were found; both appear as function-pointer data. This is expected for virtual callbacks and means their invocation paths must be traced through the relevant vtable/object setup, not by searching only direct CALL instructions.

### Next research priority

1. Classify all `0x00443160` call sites by pushed payload and second argument; determine which, if any, build event type 2 (the record type is currently hard-coded to 3 in the audited routine, so verify whether other producers allocate records independently).
2. Audit all direct callers of `0x004434B0` and determine whether the event-type-1 producer is ever passed a target owner other than `0x004F3CA8`.
3. Identify the constructor/vptr assignment for the table at `0x004CF0E0` and trace the callback `0x00419800` registration/invocation.
4. Trace writes to owner `+0xC8` and `+0xD8..+0x114` globally, proving the receiver is the instance at `0x004F3CA8`; do not infer from matching offsets.
5. Do not patch runtime event semantics, inject messages, or synthesize registration events until the retail producer and lifecycle are proven.

No runtime source change, probe, build, or test was performed in this follow-up. Existing latest controlled probe remains the 2M-instruction run documented above; it stopped at the instruction budget and proves splash/menu rendering, not gameplay. Preserve all branch constraints: only `runtime/v0-bootstrap`; no `main`; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends `[skip ci]`.

## Critical correction: retail event-type-2 producer found — 2026-12-25

Source: uploaded retail `Recoil.exe`; SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh PE32 disassembly and a direct relative-CALL scan of the `.text` section.

### The missing producer is `0x00443310`

The prior handoff left event type 2's origin unresolved and suggested it might be created by an independent record allocator. That was incomplete: the executable contains a sibling queue-enqueue routine at `0x00443310` that explicitly constructs a type-2 record.

Its entry and record initialization are unambiguous:

- Saves ECX as owner/manager in ESI.
- Calls `0x00443140` to retrieve the currently selected slot.
- Allocates a 16-byte record.
- Writes record `+0x00 = 0`, `+0x04 = 2`, `+0x08 = first stack argument`, `+0x0C = second stack argument`.
- Appends the record to the same owner queue state rooted at owner `+0x118), increments owner `+0x144), and invokes the selected object's vtable `+0x14` callback when present.
- Returns the selected object pointer and uses `ret 8`.

This is structurally parallel to `0x00443160` (type 3) and `0x004434B0` (type 1). The type-2 producer is not a theoretical alternative path; it is a dedicated retail routine.

### Direct callers and payloads

A direct relative-CALL scan found 11 call sites to `0x00443310`. Every inspected call site explicitly loads ECX with owner global `0x004F3CA8`, pushes a zero second argument, and pushes the following payload pointer:

| Call site | Payload | Additional observed setup |
|---|---|---|
| `0x0040711C` | `0x004E5CE8` | Direct enqueue |
| `0x00408FFC` | `0x004E5DD0` | Direct enqueue |
| `0x00409B0C` | `0x004E5DE0` | Direct enqueue |
| `0x0040BDAC` | `0x004E5DF0` | Direct enqueue |
| `0x0040D1CC` | `0x004E5E08` | Direct enqueue |
| `0x00415662` | `0x004EDC58` | Stores incoming ECX at `0x004EDC64` first |
| `0x004159BC` | `0x004EDC48` | Direct enqueue |
| `0x0041AD92` | `0x004F32A0` | Stores incoming ECX at `0x004F32A8` first |
| `0x0041C6CC` | `0x004F32C8` | Direct enqueue |
| `0x00435F78` | `0x004F3FB0` | Stores incoming ESI at `0x004F3FC0`; sets `0x004F3FB8=1` |
| `0x00435FBE` | `0x004F3FB0` | Stores incoming ESI at `0x004F3FC4`; conditionally sets `0x004F3FC0=1`; sets `0x004F3FB8=0` |

This establishes the owner identity for these 11 direct call sites: ECX is explicitly set to `0x004F3CA8` at each call. It also proves that the retail binary has multiple type-2 producer paths, including several stateful global payload objects.

### Implication for the boot-probe state

The previous 2M probe showed owner `0x004F3CA8` with `+0xC8=-1), `+0xD0=1), and `+0x144=0). The type-2 consumer branch at `0x00442E3A` was not reached in that probe. We can now state more precisely:

- The retail executable has an explicit type-2 queue producer (`0x00443310`).
- Its known direct callers enqueue type-2 records into the exact owner observed by the probe.
- Those producer call sites were not shown as executed by the existing bounded probe trace.
- Therefore the unresolved question is now producer reachability/lifecycle during the observed startup phase, not whether a type-2 producer exists.
- Do not synthesize one or change queue behavior. Determine which payload producer should execute in the boot path and whether the relevant callback/object initialization has happened.

### Revised next audit

1. Identify the constructors/vtables and field initialization for payload objects at `0x004E5CE8`, `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, `0x004E5E08`, `0x004EDC58`, `0x004EDC48`, `0x004F32A0`, `0x004F32C8), and `0x004F3FB0`.
2. Trace each caller's containing function and lifecycle trigger; distinguish startup registration from later UI/input/state transitions.
3. Trace the type-2 consumer's virtual calls at `0x00442E3A)–`0x00442E95` and match their expected payload vtable methods against those objects.
4. Add a bounded probe trace at `0x00443310` and the 11 call sites only if a fresh controlled probe is needed; log owner, payload, second argument, return address, pending count before/after, and consumer dispatch.
5. Keep all runtime semantics unchanged until the retail lifecycle and expected startup producer are proven.

No runtime source change, build, test, or new probe was performed in this audit. This finding corrects the previous “event type 2 origin unresolved” status. All existing branch rules remain in force: only `runtime/v0-bootstrap`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends `[skip ci]`.

## Verified type-2 event producer and corrected caller inventory — 2026-12-25

Source: uploaded `/mnt/data/Recoil.exe`; SHA-256 verified as `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`. Fresh GNU objdump disassembly with Intel syntax.

### Confirmed producer: `0x00443310`

Disassembly of `0x00443310` confirms it is a distinct event-record enqueue routine whose event type is hard-coded to **2**:

- Saves incoming ECX as the owner/manager pointer in ESI.
- Calls `0x00443140` to retrieve the currently selected slot.
- Allocates a 16-byte event record.
- Writes record `+0x00 = 0`, `+0x04 = 2`, `+0x08 = first stack argument`, and `+0x0C = second stack argument`.
- Appends the record to the same queue structure rooted at owner `+0x118), updates queue cursor/storage state, and increments pending count at owner `+0x144`.
- Invokes a virtual method at `[selected_slot_vtable + 0x08]` after the queue insertion path.
- Returns with `ret 8`.

This is the missing type-2 producer corresponding to the consumer's registration branch at `0x00442E3A`. The function body and event-type field are directly confirmed. The consumer still needs to be traced with actual type-2 records to establish the full registration lifecycle.

### All 11 direct callers and their visible arguments

A full disassembly scan found exactly these direct relative-CALL sites to `0x00443310`:

| Call site | Owner setup | First argument | Second argument |
|---|---|---|---|
| `0x0040711C` | ECX = `0x004F3CA8` | `0x004E5CE8` | 0 |
| `0x00408FFC` | ECX = `0x004F3CA8` | `0x004E5DD0` | 0 |
| `0x00409B0C` | ECX = `0x004F3CA8` | `0x004E5DE0` | 0 |
| `0x0040BDAC` | ECX = `0x004F3CA8` | `0x004E5DF0` | 0 |
| `0x0040D1CC` | ECX = `0x004F3CA8` | `0x004E5E08` | 0 |
| `0x00415662` | ECX = `0x004F3CA8` | `0x004EDC58` | 0 |
| `0x004159BC` | ECX = `0x004F3CA8` | `0x004EDC48` | 0 |
| `0x0041AD92` | ECX = `0x004F3CA8` | `0x004F32A0` | 0 |
| `0x0041C6CC` | ECX = `0x004F3CA8` | `0x004F32C8` | 0 |
| `0x00435F78` | ECX = `0x004F3CA8` | `0x004F3FB0` | 0 |
| `0x00435FBE` | ECX = `0x004F3CA8` | `0x004F3FB0` | 0 |

All 11 sites explicitly load ECX with the same owner global `0x004F3CA8` before calling the producer. Thus, unlike the earlier type-1/type-3 producer discussion, the type-2 call-site receiver identity is directly established for every direct caller found by the scan. Each caller passes zero as the second argument.

### Initial caller interpretation (limited to visible code)

- `0x00407110` is a short wrapper that queues payload `0x004E5CE8`, then returns 1.
- `0x00408FF0`, `0x00409B00`, `0x0040BDA0`, and `0x0040D1C0` are similarly small wrappers for payloads `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, and `0x004E5E08`.
- `0x00415650) stores incoming ECX at global `0x004EDC64`, then queues `0x004EDC58`.
- `0x004159B0) queues `0x004EDC48`.
- `0x0041AD80) stores incoming ECX at global `0x004F32A8), then queues `0x004F32A0`.
- `0x0041C6C0) queues `0x004F32C8`.
- `0x00435F50) and `0x00435F80) queue `0x004F3FB0) after different predicates involving helpers `0x00414B90) and `0x00414B60). The former stores the incoming object at `0x004F3FC0) and sets `0x004F3FB8=1); the latter updates `0x004F3FC4) and may set `0x004F3FC0=1), then sets `0x004F3FB8=0).

These are call-site observations only. Payload class identities, constructors, vtables, and the semantic reason each producer is invoked remain to be established. Do not label any of these payloads as a specific screen or mission object based only on address.

### Updated interpretation

The previous uncertainty about whether retail code has a type-2 enqueue producer is resolved: it does. The remaining question is reachability and lifecycle. The latest recorded 2M probe did not hit the type-2 consumer branch, but that probe's trace predates any targeted tracing of these 11 producer call sites. It therefore does not prove these producers are absent in all startup states or that the runtime loses their events.

### Next work

1. Resolve constructors/vtables and initialization paths for payload globals `0x004E5CE8`, `0x004E5DD0`, `0x004E5DE0`, `0x004E5DF0`, `0x004E5E08`, `0x004EDC58`, `0x004EDC48`, `0x004F32A0`, `0x004F32C8`, and `0x004F3FB0`.
2. Trace the call chains leading to each of the 11 producer call sites; distinguish startup callbacks from later interaction/mission lifecycle callbacks.
3. Add bounded, opt-in traces at the 11 producer sites, `0x00443310), and consumer `0x00442E3A). Record caller EIP, owner, payload, queue count before/after, and whether the consumer accepts the payload.
4. Compare the trace with the same controlled retail inputs and instruction budget before increasing the budget.
5. Do not synthesize type-2 records or modify runtime queue semantics until producer reachability and payload validation are understood.

No runtime source, build, test, or new probe was changed or executed during this audit. The existing probe evidence remains the 2M-instruction budget-limited splash/menu run, not gameplay. Repository rules remain unchanged: only `runtime/v0-bootstrap`; never touch `main`; preserve local changes; no reset/rebase/force push; no CI before 2027-01-01; all commit messages end `[skip ci]`.

## Latest message-pump audit — 2026-12-25 14:31 IST

Read-only inspection of current `runtime/src/dispatch.rs` at the pre-update branch checkpoint `cbf3b82225a8ab615232d93be17dc67096bd0d48`. PeekMessage filters the FIFO guest queue and returns zero when no matching message exists; repeated PeekMessage polling in the 2M retail probe is therefore not, by itself, a queue bug. DispatchMessage resolves the HWND procedure and calls it in guest context. Confirmed gaps: GetMessage errors instead of waiting on an empty queue, WM_QUIT's special GetMessage return contract is not implemented, and TranslateMessage is an unconditional zero-return stub. The probe does not yet show these gaps are reached or causal. Next: focused tests and bounded trace of the exact PeekMessage caller/arguments/return and dispatch path. No source change, build, test, or probe was performed. Full details are in the C/D and D continuation appendices. All branch/CI safety rules remain unchanged.

## Follow-up message-pump test audit — 2026-12-25

A second read-only pass at prior HEAD `627465e` found existing tests for startup-message seeding and provider registration, but no direct tests of the PeekMessage/GetMessage/TranslateMessage/DispatchMessage provider branches. One concrete mismatch is visible: the shared provider returns 1 for any dequeued record, including WM_QUIT, whereas GetMessage must return 0 for WM_QUIT. This is not yet shown to be reached by the splash probe. Empty-queue GetMessage needs a real wait/yield model, not a fabricated return or busy loop. Next: provider-level tests for PM_NOREMOVE/PM_REMOVE, filters/thread messages, WM_QUIT, and DispatchMessage argument forwarding. TranslateMessage remains an explicit gap. No source changes or validation runs. Detailed analysis appended to both C/D continuation documents.

## Message-pump blocking boundary follow-up — 2026-12-25

Read-only audit at prior HEAD `02f760c` confirms GetMessage and WaitMessage both fail when they would need to block; WaitMessage explicitly reports that the headless runtime has no asynchronous event source. This points to a shared architectural dependency: a correct fix needs a guest suspend/yield + real event wakeup contract, not a busy loop or fabricated input. PeekMessage's empty-queue zero is normal. GetMessage's WM_QUIT return is a concrete mismatch (currently returns 1 for all dequeued records; should return 0 for WM_QUIT). DispatchMessage forwards `[hwnd, message, wparam, lparam]` to the registered guest WndProc and rejects synthetic procedure addresses. No source/build/test/probe changes. Detailed notes and safe sequence appended to C/D and D continuation docs.

## Correction: GetMessage/WaitMessage idle is a typed run-loop stop — 2026-12-25

Read-only inspection of `Cpu::run_with_dispatch_until` shows that the provider's empty-queue GetMessage and unavailable WaitMessage errors are caught by the outer CPU loop and converted into `StopReason::MessageQueueEmpty` and `StopReason::WaitMessageIdle`. The runner returns at this deliberate headless pause boundary; it does not busy-spin or crash. No automatic resume exists because no host event source/wakeup is wired in. Future work should inspect runner callers and object lifetimes to determine whether a persistent runtime session can resume after real host events. This corrects earlier handoff wording that implied an uncaught runtime error. WM_QUIT return mismatch and TranslateMessage stub remain. No source/build/test/probe changes; details in C/D and D continuation docs.


## TSS write-atomicity gate — verified at current branch HEAD 5ec6736 — 2026-12-25

The previously flagged `task_state_write_preflights_all_pages_before_mutating_first_page` failure is no longer open at the current branch checkpoint. Source inspection confirms `write_task_state32` and `write_task_state16` build the complete set of architecturally dynamic TSS write regions and pass them to `write_linear_regions_for_access`. That helper translates every page and validates every backing range before committing any chunk. Static TSS fields remain excluded from the outgoing save.

Fresh user-supplied validation log `Pasted text(20261225-072909).txt` records both `task_state_write_preflights_all_pages_before_mutating_first_page` and `task_state16_write_preflights_all_pages_before_mutating_first_page` as passing. The same full runtime suite reports **638 passed, 0 failed**. The task-switch-focused run reports **19 passed, 0 failed**; the release build completed successfully (32 compiler warnings). These are user-run results from the supplied logs, not commands run by this assistant. No test expectation was weakened.

No production source change was needed in this pass: the preflight implementation and both regressions are already present and green at the current branch. Keep the older failure note as historical context, but do not list it as an outstanding defect. Do not infer that all task switching is fully validated beyond the covered suite.


## Experimental Level 1 route added — 2026-12-25

The branch now contains a dedicated local experiment script:
`runtime/tools/recoil_level1_experiment.fish`.

It uses the existing opt-in guest WM_COMMAND queue harness to drive:
1. Game → Start: command `0x0068`, retail handler `0x00430740`.
2. C1: Island Storm: command `0x9c55`, retail handler `0x00431270`, gated until screen object `0x004f3e70` is the active top screen and the manager event queue has drained.

The second command is not sent early. Both commands travel through the guest message queue and registered WndProc; no handler is called directly and no screen-manager globals are forced. The probe uses guest path `C:\\Recoil\\Recoil.exe`, enables EIP/MFC/manager/AVI traces, saves a framebuffer, and is bounded to 100M instructions / 45 minutes. The script runs cargo test and release build first and stops if either fails.

Commits:
- `2fb5599a4030e25a704e40143c3c82937ac3827c` — add gated retail Level 1 experiment script.
- `19970e8a5335cace8cc478177f5186dc24ae4a16` — document route, evidence requirements and limits.

**Not yet executed locally.** This is a test harness/route experiment, not a completed interactive menu or proof of gameplay. The target path is retail Single Player → C1: Island Storm → campaign/game screen → Level 1. Validate actual transitions and framebuffer from the uploaded run before claiming mission boot. If the game-screen callback is reached but the scene does not render, use the trace to identify the next missing API/resource; do not fake AVI success or force manager state.

Run:
```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_level1_experiment.fish
```

Upload the full `~/recoil-level1-experiment-<timestamp>/` directory. Continue only on `runtime/v0-bootstrap`; never touch `main`; preserve local changes; no reset/rebase/force push; no CI before 2027-01-01; every commit message must end `[skip ci]`.


### Level 1 experiment diagnostics follow-up — 2026-12-25

The Level 1 experiment script was expanded after reviewing current DirectInput and resource handling:
- enables `RECOIL_DINPUT_TRACE`, `RECOIL_MENU_TRACE`, and `RECOIL_WINDOW_TRACE` in addition to EIP/MFC/manager/AVI tracing;
- logs presence/absence of `fmv.zrd`, `Video/zipperlogo.avi`, `Video/intro_01.avi`, `zbd/image.zbd`, `zbd/m1/gamez.zbd`, and `zbd/m1/zrdr.zbd` (informational only; no hard abort);
- expands the final grep summary to include DirectInput, window creation and menu events.

Important: DirectInput currently has a minimal guest provider. It can create interfaces/devices and tracks acquire/unacquire, but `GetDeviceState` returns zero-filled state and `GetDeviceData` reports zero events. No physical host input bridge exists yet. Do not call the experiment playable based on device creation. First inspect the trace to determine whether Level 1 transition/rendering is blocked before input, then implement a narrowly scoped host-input bridge only if the guest actually reaches and needs it.

New commits:
- `6f41692bccf68088aad4a46cb7fef3b1af8af115` — add Level 1 asset preflight and wider trace summary.
- `63badc50eae84824476e239685620f1975932719` — enable DirectInput/menu/window traces.
- `6b976bc03297d664563de5d2ef0cec38852d88cf` — document diagnostic scope and input limitation.

No local build/test/retail probe was run by the assistant. Run the experiment on the user's CachyOS machine and use the evidence to choose the next implementation. Do not invent a host input API or alter DirectInput semantics before the trace proves the guest's call pattern.


The Level 1 experiment preflight was tightened once more: it now runs `cargo fmt --check`, `cargo test --all-targets`, then `cargo build --release`, aborting the retail run on any validation failure. The detailed retail-startup document records this gate.


## Unimplemented-import discovery mode — 2026-12-25

Two commits add an opt-in discovery bypass to the retail experiment:

- `44a0ac37bf011fec1f7aeda1d7d3ecf261b7a6dd`: CPU provider boundary recognizes `RECOIL_DISCOVERY_MODE=1`. It bypasses only `InternalProvider::UnimplementedTrap` registrations whose current declared ABI is zero-argument cdecl, returns a clearly synthetic EAX value of zero, and emits one `DISCOVERY_BYPASS` event per invocation with module, symbol, guest EIP and arguments. Normal mode remains fail-closed. Unknown/unsupported trap ABI still stops.
- `c501666cca85a9ce700fdc55ade4b5c23c60c2df`: retail experiment exports discovery mode and adds raw event plus unique-count summaries to `05-level1-analysis.txt`.

Important limitations:
- This is a diagnostic bypass, not an implementation of the missing API. A zero return may change guest control flow; inventory entries must be reviewed before implementing providers.
- The current unresolved-trap registry declares zero-argument cdecl for every unresolved import. Therefore this bypass is intentionally limited to that declaration, but the declaration itself is not proof of the real API ABI. Treat each result as provisional until its real ABI is established from import metadata/call sites.
- No GetTickCount-specific implementation was added.
- These commits have not yet been compiled, formatted, tested, or run against the retail executable. Do not claim the discovery run works until the user pulls and runs validation.
- After pull, run the focused/full runtime tests and the experiment script. Inspect `05-level1-analysis.txt` and the raw `DISCOVERY_BYPASS` events. If the process stops on a non-trap provider error, preserve that as a separate blocker rather than classifying it as an unresolved import.


## Isolated discovery shadow implementation — 2026-12-25

A separate working branch `work/discovery-shadow` was created from `runtime/v0-bootstrap` so provider experiments do not touch the active runtime branch.

The production `runtime/src/dispatch.rs` is unchanged. A complete source copy lives at `runtime/src/dispatch_discovery.rs` and is not declared in the production module graph.

Shadow-only additions:
- `KERNEL32!GetTickCount`: zero-argument stdcall at `0x7ffe_0f38`, using the existing `CrtState.time_origin` monotonic clock, matching `timeGetTime`.
- `USER32!MessageBoxExA`: five-argument stdcall at `0x7ffe_0430`, sharing the existing diagnostic MessageBoxA behaviour (log caption/text, return IDOK=1; no host dialog).
- Regression tests for GetTickCount registration/ABI/monotonicity and MessageBoxExA five-argument stdcall registration.
- Existing provider disjoint-address test remains present in the shadow copy and will cover the new registration addresses.

Commits on `work/discovery-shadow`:
- `20a3c8b6294d846516bec79c59a0c99c68d87804` — shadow provider source copy and implementations.
- `5622cc892da7b4c7e64b4ee5e1a456b137a65fc6` — dedicated shadow handoff.

Validation status: source-only and **not yet rustfmt-checked, compiled, or tested**. The shadow copy is not wired into the production runtime, so the retail executable is unaffected. See `runtime/discovery/SHADOW_HANDOFF.md` for limitations and the isolated validation plan. Do not claim these providers are validated until tests are actually run. Keep production `runtime/v0-bootstrap` untouched until explicit review and integration.


