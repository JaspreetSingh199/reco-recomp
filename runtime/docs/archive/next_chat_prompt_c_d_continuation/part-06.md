## 4M-step retail idle-path follow-up — 2026-12-25 12:40 IST

Archive inspected: `20261225-124052.tar.gz` (user-provided; full `boot-probe.log`, `environment.log`, `summary.txt`, and 1024x768 PPM present).

Run facts:
- Branch `runtime/v0-bootstrap`; HEAD at probe time `7a66ea10a69340d8872bafd4f9ad2b60d4c54464`.
- Exact retail input hashes still match: Recoil.exe `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`; MFC42.DLL `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- Existing release runtime used with `--no-build --max-steps 4000000`; no `RECOIL_INJECT_INPUT` set.
- Probe exit code 0; stop reason explicitly `instruction budget exhausted (4000000)`; final EIP `0x00442da0`, EAX 1, ESP `0x7fffef04`.
- Trace counts: `PeekMessageA` 77,699; calls at `0x0048ae70` 77,691; calls at `0x00443140` 77,691. Framebuffer remains 1024x768 with 325,216 non-black pixels; SHA-256 `25e66755fd5966682c6b14675255b417167fd2f40cfcc950d06221dee256db07`.
- Startup/menu evidence remains present: actual MFC window messages dispatched; Recoil menu loaded/set and drawn. The menu trace shows Game, Campaigns, Options, Help; Campaigns was removed by game code; Help submenu contained Online Manual and About Recoil.

Important correction / exact retail disassembly:
- `0x00443140` is not a simple fixed `[ESI+0xD8]` accessor. It reads an index from `[ECX+0xC8]`, clamps invalid indices to return zero, and otherwise returns `[ECX + index*4 + 0xD8]`. This is a 16-slot object pointer lookup.
- At `0x00442D72` (empty PeekMessage branch), retail code calls `0x0048AE70`, then `0x00443140`; it stores the returned slot pointer in EDI, checks `[ESI+0xD0]`, then checks `[ESI+0x144]`. When `[ESI+0x144]` is zero, it branches to `0x00442FBC`.
- The branch at `0x00442FBC` tests EDI; if nonzero it calls the slot object's vtable method at offset `+0x10`. If that returns nonzero, it calls the owning object's vtable method at `+0xA8`, then calls the imported function at IAT slot `0x004CC6B8`, and loops. If EDI is zero, it returns directly to the message-loop check at `0x00442D3D`.
- The MFC helper `0x0048AE70` reads global `0x0056AA28`; if zero it returns EAX=0 at `0x0048AE91`. Otherwise it checks `0x0056AA40` and proceeds through an indirect vtable call at `[object_vtable+0x64]`. In this 4M run, the repeated return address is `0x00442D7A`, consistent with the early-return path; do not claim the later indirect method executes on each idle iteration.
- The 4M run ends at `0x00442DA0`, just before the conditional branch to `0x00442FBC`; the trace does not expose the live values of ESI, the slot index, EDI, or object fields. Therefore the precise branch outcome and object state are not yet established.

Next investigation (do not change message queue semantics):
1. Inspect the runtime's existing register/memory tracing options and add a narrowly scoped, opt-in trace at the retail EIPs `0x00442D72`, `0x00442D75`, `0x00443140`, `0x00442D83`, `0x00442D91`, and `0x00442FBC` (or use an existing generic trace facility if it can report the needed values).
2. Capture ESI, ECX, [ESI+0xC8], [ESI+0xD0], [ESI+0x144], the selected slot pointer at [ESI+0xD8+index*4], and the return from slot vtable +0x10. Keep instrumentation opt-in and bounded; avoid flooding 4M trace output.
3. Identify the owner object's construction/initialization and the 16 slot population paths by cross-referencing writes to offsets +0xC8, +0xD0, +0xD8..+0x114, and +0x144 in the retail binary.
4. Identify IAT slot `0x004CC6B8` from the PE import table before assigning meaning to the call.
5. Add tests for any runtime behavior found to be missing only after evidence identifies the missing contract. Then rerun the same retail probe and preserve the archive.

Do not describe the loop as a proven queue bug, do not synthesize input, and do not increase the instruction budget again until the object state and hot path are instrumented. Continue to obey branch/CI safety rules.


## Static follow-up: retail object state and quit path — 2026-12-25

Further analysis of the verified retail PE32 executable resolves one of the previous open questions:

- IAT slot `0x004CC6B8` is `USER32.dll!PostQuitMessage` (confirmed by `objdump -p` import table).
- At `0x00442FBC`, after checking the selected slot object pointer in EDI, Recoil calls the slot object's vtable method at `+0x10`. If nonzero, it calls the owner object's vtable method at `+0xA8`, then calls `PostQuitMessage(0)`. This is a deliberate quit-request path, not a generic sleep call.
- The 16-slot lookup at `0x00443140` uses owner field `+0xC8` as an index and returns the selected pointer from `+0xD8 + index*4`; values outside [0,15] return null.
- Initialization at `0x00442C80` clears fields `+0xD0`, `+0xC4`, and `+0x144`, sets `+0xC8` to -1, and clears the 16 dword slot array beginning at `+0xD8`. This establishes a default unselected/empty state for this object layout.
- Another constructor-like path at `0x0040DA00` clears a different object's fields around `+0xC0..+0xDC`; do not conflate this layout with the `0x00442C80` owner object without proving the class relationship.
- Code at `0x00440DE52` (exact address `0x0040DE52`) writes `2` to `[ECX+0x144]` and copies a value into two other objects' `+0x144` fields. This is one candidate state-population path, but its caller/object identities still need to be traced.
- The 4M probe ends at `0x00442DA0`, before the conditional branch to `0x00442FBC`; it does not establish whether the quit path would be taken.

Next source/disassembly audit:
1. Trace the owner object's construction and initialization call chain around `0x00442C80` and the callers of the method beginning at `0x00442D00`.
2. Identify writes to `+0xC8`, `+0xD0`, `+0x144`, and the 16 pointer slots `+0xD8..+0x114` specifically for this object, distinguishing unrelated structures that reuse the same offsets.
3. Determine why the index starts at -1 and when it is set to a valid [0,15] slot. Follow the slot pointer's construction and vtable implementation at +0x10.
4. Trace the caller/registration path for the `+0x144` state value and determine what causes it to remain zero in the current run.
5. Only after the relevant object fields and branch outcome are observable, add a small opt-in runtime trace or guest-memory snapshot. Do not modify the user32 message queue and do not inject input yet.



## Follow-up static audit: owner-object initialization and idle-path semantics — 2026-12-25

Verified against the uploaded retail PE32 executable (SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`) with fresh `objdump -D -Mintel` output:

- **Corrected call identification:** IAT `0x004CC6B8` is `USER32!PostQuitMessage`. The call at `0x00442FDF` passes zero. It is reached only if the selected slot object exists, its vtable method at `+0x10` returns nonzero, and the owner object's vtable method at `+0xA8` returns to the caller. This is a conditional quit-request path, not the normal unconditional idle path.
- **Owner constructor:** `0x00442C70` clears the 16-slot array `[ESI+0xD8 .. +0x114]`, initializes `+0xC8=-1`, and clears `+0xD0`, `+0xC4`, and `+0x144`. A containing-object constructor at `0x0042DFA0` calls it with `ECX=ESI` at `0x0042DFC0`. This gives a concrete construction chain for this owner object.
- **Owner initialization/activation:** method `0x00442C10` checks a virtual method at owner vtable offset `+0xAC`. If that returns nonzero, it sets `[ESI+0xD0]=1`, clears `+0xD4`, and calls `0x00443160`. The latter starts by retrieving the selected slot through `0x00443140`, then allocates/builds a small record. If the initial virtual check returns zero, the method follows alternate virtual calls and does not set `+0xD0` in that path.
- **Slot lookup:** `0x00443140` reads index `+0xC8`; negative or >=16 returns null, otherwise it returns `[ECX+0xD8+index*4]`. The caller at `0x00442D7C` stores this in EDI.
- **Main polling method:** the function beginning at `0x00442D00` polls messages, calls MFC helper `0x0048AE70`, retrieves the selected slot, and tests `+0xD0`. If `+0xD0` is zero it follows the separate message-wait path at `0x00442FEA`; if nonzero it checks `+0x144`. When `+0x144` is zero, it reaches the conditional `PostQuitMessage(0)` path at `0x00442FBC`. When nonzero, it enters the state/record processing path from `0x00442DA6`.
- **MFC helper:** `0x0048AE70` reads global `0x0056AA28`; zero returns 0. If nonzero, it checks `0x0056AA40`; if that is nonzero it returns -1. Otherwise it proceeds through an indirect call at the MFC object's vtable offset `+0x64`. MFC initialization at `0x00489D00` sets `0x0056AA28=1` after successful setup; cleanup at `0x00489E10` clears it. This is MFC subsystem lifecycle state, not evidence of a broken Win32 message queue.
- **Candidate +0x144 writer:** `0x00440DE52` writes 2 to the object passed at `[EBP+0x10]` and copies EBX to two other objects' `+0x144` fields. This is a real writer, but object identity and its relationship to the owner instance from `0x00442C70` are not yet proven. Do not equate same offsets across objects.
- **Probe limit:** the 4M run stops at `0x00442DA0`, immediately before the conditional branch. It does not expose ESI, EDI, `+0xC8`, `+0xD0`, `+0x144`, or the selected slot value at that instant. No branch outcome can be inferred from final EAX alone.

Next work:
1. Trace the actual containing-object lifecycle from `0x0042DFA0` through `0x00442C70` and `0x00442C10`; determine which virtual implementation is selected at vtable offsets `+0xAC`, `+0xA8`, and the slot object's `+0x10`.
2. Audit all writes to owner `+0xC8`, `+0xD0`, slot array `+0xD8..+0x114`, and `+0x144`, proving object identity at each callsite. In particular, establish whether the 0x40DE52 writer touches this owner or a different structure.
3. Inspect existing runtime trace support before implementing anything. Prefer a bounded opt-in trace that records first N and then sparse samples at `0x00442D72`, `0x00442D7C`, `0x00442D83`, `0x00442D91`, `0x00442DA0`, and `0x00442FBC`; include ESI, EDI, slot index, selected pointer, `+0xD0`, `+0x144`, and MFC global `0x0056AA28`. No behavior changes.
4. Do not change PeekMessage/GetMessage semantics, synthesize input, or increase the instruction budget until the object state is observable.

The previous 4M probe evidence and its archive remain unchanged. No runtime source change or test result is claimed by this static audit.


## Bounded retail owner-state trace added — 2026-12-25

Source commit: `6a67a4733c740a340725260fa46b4a3057cd8371` — `debug: trace retail owner idle state [skip ci]`.

This is instrumentation-only in `runtime/src/cpu.rs`, gated by the existing `RECOIL_EIP_TRACE` environment variable. It extends the existing first-12-occurrences-per-EIP trace to include owner initialization and the idle-loop decision points:
`0x00442C70`, `0x00442C81`, `0x00442CC8`, `0x00442D00`, `0x00442D72`, `0x00442D75`, `0x00442D7A`, `0x00442D7C`, `0x00442D81`, `0x00442D83`, `0x00442D89`, `0x00442D91`, `0x00442D9B`, `0x00442D9E`, and `0x00442DA0`.

At those EIPs it now records the selected slot pointer computed from owner `+0xC8` and the 16-entry array at `+0xD8`, plus the selected object's vtable and vtable target at `+0x10`. Existing register and owner-field output includes ESI, EDI, `+0xC8`, `+0xD0`, and `+0x144`. The trace is bounded to 12 records per watched EIP and does not alter guest state or call behavior.

Validation status: source edit has been committed; **format/build/tests have not yet been run**. Do not describe this instrumentation as compiled or validated.

Next local validation on the user's branch:
1. `git pull --ff-only origin runtime/v0-bootstrap`
2. `cargo fmt --manifest-path runtime/Cargo.toml -- --check`
3. `cargo test --manifest-path runtime/Cargo.toml --bin recoil-runtime`
4. If those pass, run the existing retail boot probe with `RECOIL_EIP_TRACE=1` and a modest instruction budget (same retail input hashes; no input injection). Keep the output archive. The existing trace emits only the first 12 records per watched EIP, but other watched EIPs also produce records; inspect output size before increasing the budget.
5. Report the ESI owner pointer, index, selected slot, `+0xD0`, `+0x144`, and selected method target at the relevant loop EIPs. Do not infer the branch outcome from final EAX alone.

No CI should be triggered. Continue to preserve branch `runtime/v0-bootstrap`, avoid `main`, and keep `[skip ci]` on commits.


## User-local retail input discovery — 2026-12-25

The user located the retail executable and several candidate MFC42 DLLs on their CachyOS machine.

Confirmed Recoil executable path:
`/home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe`

Candidate MFC42 DLL paths found with a filesystem search:
- `/home/jaspreets/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll`
- `/home/jaspreets/.wine98/drive_c/windows/syswow64/mfc42.dll`
- `/home/jaspreets/Development/recoil-recomp/game/mfc42.dll`
- `/home/jaspreets/Recoil_Extract/msvc_dlls/mfc42.dll`
- `/mnt/9752ba4d-71c6-4c79-9f4f-15507e9fe930/Desktop/RE Recoil/RE cab/Msvc_DLLs/mfc42.dll`

The matching DLL must be selected by SHA-256, not filename or location. Expected retail DLL hash from previous controlled probes:
`f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`

At handoff time, candidate hashes have **not yet been supplied or compared**, so the correct DLL path is not established. Next action: user runs `sha256sum` on all five candidates and shares output. Use only the candidate matching the expected hash for the controlled boot probe. Do not silently substitute a Wine-prefix copy or another build.

Once identified, the probe command will be:
`fish ./recoil-boot-probe.fish /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe <matching-MFC42-DLL-path> --max-steps 2000000`

No source changes, test results, or CI actions are associated with this input-discovery step.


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

## Message-pump source audit — 2026-12-25 14:31 IST

Audit target: current branch `runtime/v0-bootstrap`, HEAD `cbf3b82225a8ab615232d93be17dc67096bd0d48`. Read-only inspection of `runtime/src/dispatch.rs`; no source edits, builds, tests, or runtime probes were performed in this audit.

