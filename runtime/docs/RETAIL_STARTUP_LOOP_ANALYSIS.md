# Retail startup loop investigation

Status: static analysis complete; next runtime trace pending.

This note separates observed runtime evidence from hypotheses. The retail executable is the uploaded Recoil.exe (PE32/i386, image base 0x00400000).

## What the existing runtime trace proves

The captured two-million-instruction probe reaches the game's window/message loop and repeatedly calls USER32 PeekMessageA. The main window is created and receives paint messages; the GDI path renders a genuine retail splash frame.

The captured screen-manager fields include:

- App object: 0x004f3ca8
- Current screen index at +0xc8: -1
- Active flag at +0xd0: observed becoming 1
- Pending event count at +0x144: 0 at the idle check

The immediate idle condition is therefore that no current screen is selected and the app event queue is empty. The loop continues to call its DirectPlay polling helper, but that helper returning zero is not by itself proof that DirectPlay is the reason the main menu is absent.

## Message-loop path

Relevant retail addresses:

- 0x442d00: main message-loop routine.
- 0x442d3d: calls PeekMessageA.
- 0x442d72: no-message path.
- 0x48ae70: DirectPlay polling helper.
- 0x443140: returns the current screen pointer from the screen stack.
- 0x442d91: checks the pending event count at app-object offset +0x144.
- 0x442fbc: idle/no-pending-event branch.

0x443140 returns null when the screen index at +0xc8 is negative or outside the supported screen-stack range. The previous trace shows +0xc8 == -1.

## DirectPlay is a separate subsystem

0x48ae70 first reads global 0x0056aa28. If it is zero, the helper returns zero immediately.

The flag is set by 0x489d00 only after 0x48b730 returns a non-negative HRESULT. 0x48b730:

1. Calls the OLE32 CoInitialize import with a null argument.
2. Calls CoCreateInstance with CLSCTX_INPROC_SERVER and no aggregation.
3. Writes the returned interface pointer to the caller's output slot.

The embedded GUID data in the retail image identifies:

- CLSID: d1eb6d20-8923-11d0-9d97-00a0c90a43cb (DirectPlay class).
- IID: 0ab1c531-4745-11d1-a7a1-0000f803abfc (IDirectPlay4A).

0x489e10 is the cleanup path; it clears the flag and releases the stored interface.

The runtime now registers fail-closed OLE32 providers for CoInitialize, CoUninitialize, and CoCreateInstance, so these imports are no longer unbound. The captured two-million-instruction API trace predates this provider change and did not show the CoInitialize / CoCreateInstance call at 0x430d80 / 0x430da2. Therefore do not claim COM initialization is the current main-menu blocker until a fresh runtime trace demonstrates that path.

## Screen/event initialization path

0x442c10 is an initialization method for the app's screen/event manager. It calls a virtual method at vtable offset +0xac; on success it sets the active flag and queues an event through 0x443160.

0x443160 appends an event record to the manager's internal queue. Its event type is 3 in the observed initialisation path, and the pending count is stored at app-object offset +0x144.

0x42e4d0 configures the screen manager and calls 0x42e490, which creates/initialises the manager via 0x442c10. Static call sites include 0x43087c and 0x430ee3.

The previous trace predates the latest expanded EIP instrumentation and does not establish whether 0x442c10, 0x443160, or either 0x42e4d0 caller executes in the failing run. The next trace is designed to answer that.

## Next trace

Run with both environment variables enabled:

~~~fish
set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-startup-trace.log
~~~

Inspect these transitions in order:

1. Does 0x42e4d0 execute?
2. Does 0x442c10 execute, and what does its virtual +0xac call return?
3. Does 0x443160 execute, and does +0x144 increment?
4. Does the event handler select a screen, changing +0xc8 from -1?
5. Is the DirectPlay initialisation path (0x430d80, 0x430da2, 0x430dde) ever reached?

Do not force 0x56aa28, synthesize a screen, or fake a DirectPlay success result. We need the natural call path and the real return values first.


## Additional static lead: screen activation callback

Further disassembly of the retail image identifies a likely screen activation callback at 0x409180:

- It calls 0x4434b0 with the app/screen manager at 0x004f3ca8 and activation value 1.
- It stores 1 in global 0x004f3d7c.
- It queues an event through 0x443160 using object pointer 0x004f3e78.
- It then calls 0x4b5900 on its own object.

The adjacent routine at 0x409160 appears to be the corresponding deactivation path: it calls 0x4434b0 with activation value 0 and then calls 0x4b5900.

A screen object constructor is also visible at 0x430250. It allocates an object, calls 0x4437d0 with the string resource/pointer "recoil" (0x004dcd4c), and then initializes additional fields. This makes 0x409180 a strong candidate for the event source that should place the initial screen into the manager, but its execution in the failing retail probe has not yet been established.

The EIP trace now includes 0x409160, 0x409180, 0x4091a5, 0x430250, 0x430277, 0x4302a0, the menu setup calls, 0x442a10/0x442a30, 0x442c4a/0x442ce8, and 0x4437d0/0x4437dc. It also logs globals 0x004f3d7c and 0x004f3e78.

The next runtime trace should answer whether the screen activation callback runs and whether it is the event that increments the manager's +0x144 count. Do not call this callback artificially; it must be reached naturally through the retail program's own control flow.


## Candidate producers of the initial screen/event queue

Static cross-references show several retail routines enqueue events into the same manager at 0x004f3ca8 via 0x443160. Their event object pointers differ:

| Retail call site | Event object | Additional observed work |
|---|---|---|
| 0x4091a5 (inside 0x409180) | 0x004f3e78 | Sets 0x004f3d7c = 1; activation callback candidate |
| 0x419035 | 0x004f3e80 | Calls 0x42ee40 and clears 0x004f3ea8 |
| 0x41980f | 0x004f3e48 | Calls 0x41ad80(1) |
| 0x419841 | 0x004f3e78 | Requeues same event object |
| 0x42ee8f | 0x004f3eb0 | Conditional event insertion |
| 0x4332fa / 0x4334d5 | 0x004f3ec8 | Updates state around globals 0x4f3f38/0x4f3f3c |
| 0x43451a | 0x004f3e48 | Clears 0x004f3e84 before insertion |
| 0x435c59 | 0x004f3e80 | Sets 0x004f3ea8 and calls 0x4434b0(1) |

These are candidate event producers, not proof that each path executes during initial boot. The CPU trace now watches the call sites and logs the first DWORD at event objects 0x4f3e48, 0x4f3e78, 0x4f3e80, 0x4f3eb0 and 0x4f3ec8.

When the PC is available, the trace should establish which event object is actually queued before the idle loop, and whether the manager drains it without selecting a screen. This will distinguish a missing producer from an event-dispatch/validation problem.


The routine at 0x409080 is a separate constructor found in the same code neighborhood. It installs vtable 0x004cd1a0 at the object passed in ECX and initializes several large embedded members. The 0x409180 callback is referenced from a separate function-pointer/vtable table at 0x004cd250; the current static evidence does not prove that 0x409080 constructs the object used by 0x409180. The trace watches 0x409080 and its return path at 0x40913b so we can record its ECX value and avoid assuming the objects are related.


## Screen-manager vtable target resolved — static disassembly, 2026-12-21

A follow-up inspection of the supplied retail PE32 resolves the manager's virtual call at offset +0xac:

- The screen-manager constructor at `0x00442c70` installs vtable `0x004d2020`.
- The DWORD at vtable address `0x004d20cc` (slot `+0xac`, index 43) is `0x00442a50`.
- Therefore `0x00442c10`'s indirect call `call [manager_vtable + 0xac]` targets `0x00442a50` for the retail vtable shown in the uploaded executable.
- The normal return path of `0x00442a50` sets EAX to 1 before returning. It performs a substantial subsystem-initialization sequence, including calls to `0x0048c7d0`, `0x0048cc70`, `0x00475c40`, and further initialization routines. The EAX result from `0x00475c40` selects a configuration string path; it is not the final return value of `0x00442a50`.
- This narrows the expected `0x00442c10` path: if the manager has the expected vtable and reaches this method without an earlier failure, its normal return is nonzero, so the caller proceeds to queue the type-3 event using manager field `+0xc4`.

The event insertion routine at `0x00443160` was rechecked:

- It obtains the current screen through `0x00443140`.
- It allocates a 16-byte event record, writes event type 3 at offset `+4`, and copies the two supplied payload values to offsets `+8` and `+0xc`.
- It increments the manager's pending-event count at `+0x144`.
- It invokes the supplied event object's vtable method at offset `+0x8`. Thus the event-object pointer and its first DWORD/vtable must be valid; a non-null queue record alone is not proof of successful dispatch.

Additional static cross-references to event object `0x004f3ec8`:

- `0x004330ee`-path call site `0x004332fa` queues `0x004f3ec8` when bit 1 of the relevant flags value is set.
- `0x004334d5` is another conditional producer for the same event object; it checks global `0x004f3f38` and bit 1 of its flags before setting the global and queuing the event.
- These are additional candidate producers, not evidence that either executes during the current startup probe. The object resides in the PE .data virtual zero-fill range, so its runtime initialization/valid vtable must be established by tracing actual constructors or writes.

### Updated trace priorities

1. Confirm whether the conditional branch at `0x00430e77` executes and whether it writes `0x004f3ec8` to manager `+0xc4` at `0x00430e83`.
2. Confirm the manager vtable pointer at `0x00442c10` and the actual target read from slot `+0xac`; expected retail target is `0x00442a50`.
3. Capture entry/exit of `0x00442a50`, including its final EAX, rather than assuming the method ran from static analysis.
4. If `0x00443160` executes, inspect the event object's vtable and the target at `+0x8`, then verify the queue count increment and subsequent event consumption.
5. Watch the two additional `0x004f3ec8` producer sites only if the trace reaches their callers naturally.

This is static disassembly of the uploaded retail binary. It does not prove any of these paths execute in the current runtime, and it does not justify forcing the event or changing the screen-manager state.


## Runtime trace instrumentation expanded — 2026-12-21

Two trace-only instrumentation commits were added to `runtime/src/cpu.rs`:

- `6d63bbb` adds EIP watches at `0x00430e77`, `0x00430e83`, and `0x00442a50`. At watched points it records the manager's actual global fields, the event object at `0x004f3ec8`, its vtable, and the callback pointer at vtable offset `+0x8`. It also samples candidate event pointers in EDX and the first two stack arguments.
- `8ed4f20` adds dynamic `EVENT_CALLBACK_ENTER` logging when execution reaches the callback address currently read from one of the candidate event objects' vtable `+0x8` slot. It also emits `SCREEN_MANAGER_STATE` whenever the manager's `+0xc8` current-screen field, `+0x144` pending-event count, or `+0xc4` initial-event pointer changes.

The global manager object is `0x004f3ca8`, so the absolute addresses logged are:
- `+0xc4`: `0x004f3d6c`
- `+0xc8`: `0x004f3d70`
- `+0xd0`: `0x004f3d78`
- `+0xd4`: `0x004f3d7c`
- `+0x144`: `0x004f3dec`

### Reading the new trace

- A `TRACE 0x00430e77` line proves the branch instruction was reached. Compare its following EIP with the branch destination and check whether `0x00430e83` appears.
- `SCREEN_MANAGER_STATE` changing `manager_event` to `0x004f3ec8` proves the actual guest write occurred. The trace at `0x00442c10` independently reports the manager state before the virtual call.
- `TRACE 0x00442a50` proves entry to the vtable target. `TRACE 0x00442c4a` is the caller-side continuation watch; compare EAX there to establish the observed return value (static disassembly predicts 1 on the normal path).
- At `0x00443160`, inspect `eventc8`, `c8_vtable`, `c8_callback`, and the EDX/stack candidate pointer fields. The exact event-object argument is the one matching the retail call-site disassembly; do not infer it solely from whichever register happens to look pointer-like.
- `EVENT_CALLBACK_ENTER` proves control reached a callback currently stored at vtable `+0x8` of one of the candidate event objects.
- `SCREEN_MANAGER_STATE` with pending count increasing and later decreasing proves queue activity. A transition of screen from `0xffffffff` to a valid index proves selection. If the queue drains but screen remains `0xffffffff`, the callback/dispatcher path did not select a screen; inspect callback return and the type-3 event handler.
- If the manager event pointer never changes, the initial event producer/configuration path is still the blocker; do not jump to DirectPlay.

Run only after syncing and preserving local changes, with the retail MFC module path that was previously used:

```fish
cd ~/Desktop/HW/reco-recomp
git status -sb
git branch --show-current
git log -8 --oneline
git stash list
# Review/preserve local changes before fast-forwarding.
git pull --ff-only origin runtime/v0-bootstrap
cd runtime
cargo fmt --check
cargo test --all-targets
cargo build --release
set -lx RECOIL_API_TRACE 1
set -lx RECOIL_EIP_TRACE 1
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-screen-manager-trace.log
```

The new instrumentation has been committed remotely, but no local compile, test, or retail execution has yet been performed for these commits. CI status must be checked separately. Do not treat the presence of trace code as an answer to the five runtime questions.


## Type-3 event dispatch and screen acceptance — static disassembly, 2026-12-21

A second pass through the retail dispatcher at `0x00442d00` resolves what happens after the manager's pending-event count becomes nonzero:

- The dispatcher reads the event record from the manager queue and switches on the record's type at `event_record + 4`.
- Type 1 follows the screen-pop path at `0x00442e97).
- Type 2 follows the screen-push path at `0x00442e3a).
- Type 3 follows the screen-selection path beginning at `0x00442ddd`.
- For type 3, the dispatcher reads the candidate screen object from `event_record + 8`. If the current screen exists, it first calls that screen's vtable slot `+0x18`.
- It then calls the candidate screen object's vtable slot `+0x0c` at `0x00442e1f`.
- If that callback returns nonzero, the dispatcher writes the candidate object into the screen stack at `manager + 0xd8 + current_index * 4`, at `0x00442e8e). The store has completed by `0x00442e95`.
- If the candidate callback returns zero, the dispatcher does not install the candidate. If a current screen exists, its vtable slot `+0x0c` is called instead.
- After processing, the dispatcher advances the queue head and decrements the pending count at `manager + 0x144`.

This gives a concrete answer to what the next runtime trace must distinguish: an event can be queued and drained while the initial screen remains unselected because the candidate object's `+0x0c` acceptance callback returns zero. That is a static control-flow explanation, not proof that this exact failure occurs in the current runtime.

### Callback instrumentation added

Commits `3984b16`, `d300b86`, and `6420be8` on `runtime/v0-bootstrap` extend `runtime/src/cpu.rs`:

- `SCREEN_VTABLE_CALL/RETURN` capture the current screen's vtable `+0x14` callback around the event insertion path.
- `EVENT_CALLBACK_CALL/RETURN` capture the queued event object's vtable `+0x8` target and its return EAX.
- `SCREEN_ACCEPT_CALLBACK_CALL/RETURN` capture the type-3 candidate object's vtable `+0x0c` target and return EAX.
- `SCREEN_ACCEPT_CALLBACK_ENTER` detects actual guest control flow reaching a candidate object's current `+0x0c` callback address.
- `SCREEN_SELECTION_COMMIT/STORED` mark the successful screen-stack write path.
- The trace watch list now includes the relevant call/return instruction boundaries around `0x00442e1f`, `0x00442e22`, `0x00442e85`, `0x00442e95`, `0x004432f7`, `0x004432fa`, `0x00443300`, and `0x00443303`.

The callback's return value is now directly observable rather than inferred from the later screen index. No guest state is changed by these diagnostics. CI/local compilation and retail execution still need validation; do not claim runtime findings until the probe is run.


## Manager embedded event object vtable resolved — static disassembly, 2026-12-21

The object assigned to manager `+0xc4` is not an uninitialized mystery object. The supplied retail PE's parent manager constructor at `0x0042dfa0` initializes its embedded subobject:

- Manager global: `0x004f3ca8`.
- Embedded object address: manager `+0x220` = `0x004f3ec8`.
- Constructor instruction at `0x0042e039`: writes vtable `0x004d0aa0` to manager `+0x220`.
- Vtable slot `+0x8` at `0x004d0aa8` points to `0x00419740`.
- Vtable slot `+0x0c` at `0x004d0aac` points to `0x004198d0`.

Static disassembly of those callbacks:

- `0x00419740` is the callback invoked by `0x00443160` when the type-3 event is inserted. It initializes/obtains the global object at `0x004f329c`, constructing a large object if the global is null, and then continues through the surrounding initialization path.
- `0x004198d0` is the type-3 screen-acceptance callback. Its normal path performs a sequence of subsystem setup calls and ends with `mov eax, 1; ret` at `0x0041992a`–`0x00419930`. The static body contains no conditional early return before that normal success return.

This establishes the callback behavior for this particular embedded object only. A later static pass identifies `0x00430d80` as a handler registered for WM_COMMAND ID `0x9c53`; the producer branch at `0x00430e77` belongs to that command handler. It must not be treated as proof of the default startup-screen path or used as a proxy for main-menu initialization. Do not infer runtime success from this static return path.

The trace now watches `0x0042dfa0`, `0x0042e039`, `0x00419740`, and `0x004198d0`. At `0x0042e039`, it emits `MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE` with the manager, embedded object, previous vtable and constructor vtable values. The existing dynamic callback logs can independently prove entry to `0x00419740` and `0x004198d0`.

This is a static constructor/vtable resolution from the uploaded retail binary. It does not prove the constructor or callbacks execute in the current runtime.


The constructor trace also records the post-write boundary at `0x0042e043` as `MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE_STORED`, reading the actual guest DWORD at manager `+0x220`. This distinguishes the intended immediate from a completed guest memory write.

The type-3 success branch diagnostic is named `SCREEN_SELECTION_ACCEPTED` at `0x00442e85`: at this instruction boundary EAX is still the callback's nonzero return, while the candidate index is read separately from manager `+0xc8`. `SCREEN_SELECTION_STORED` at `0x00442e95` is the post-store observation. This avoids confusing the callback result with the screen index.


## Important correction: 0x00430d80 is a WM_COMMAND handler, not proven startup code

The retail data at `0x004d0d00` has repeated six-DWORD records matching the standard MFC `AFX_MSGMAP_ENTRY` shape: message, notification code, command ID, last command ID, signature, handler. The entry at `0x004d0d30` is:

- message: `0x0111` (`WM_COMMAND`)
- code: `0`
- command ID / last ID: `0x9c53`
- signature: `0x0c`
- handler: `0x00430d80`

Neighboring entries map command IDs `0x6a`, `0x6b`, `0x9c55`, `0x9c56`, and `0x9c57` to other handlers. Therefore `0x00430d80` is a menu/command handler reached through MFC command dispatch, not an unconditional startup routine. Its body performs COM/DirectPlay-related setup and, on one conditional path, assigns embedded object `0x004f3ec8` to manager `+0xc4` before asking the manager to process it.

This is a critical correction to the earlier startup hypothesis: `0x00430e77` is inside the `WM_COMMAND 0x9c53` handler. It may be a multiplayer/network-related command path, but the exact user-visible command meaning is not yet established. Do not treat its execution as a prerequisite for the default main menu. The initial-screen investigation must identify the actual startup command/event producer separately.

The trace labels for the object at manager `+0x220` were renamed to `MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE` and `MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE_STORED` to avoid prematurely calling it the initial screen.


## Embedded manager child-object inventory — static disassembly

The parent constructor `0x0042dfa0` initializes several embedded objects under manager `0x004f3ca8). Their vtables and relevant event callbacks are:

| Object address | Manager offset | Vtable | vtable +0x8 | vtable +0x0c |
|---|---:|---:|---:|---:|
| `0x004f3e48` | `+0x1a0` | `0x004d0b18` | `0x00404e80` | `0x0042ea20` |
| `0x004f3e70` | `+0x1c8` | `0x004d0af0` | `0x00404e80` | `0x0042eb20` |
| `0x004f3e78` | `+0x1d0` | `0x004d0ac8` | `0x00404e80` | `0x0042f9d0` |
| `0x004f3e80` | `+0x1d8` | `0x004d0b68` | `0x00404e80` | `0x0042edb0` |
| `0x004f3eb0` | `+0x208` | `0x004d0b90` | `0x00404e80` | `0x0042eed0` |
| `0x004f3ec8` | `+0x220` | `0x004d0aa0` | `0x00419740` | `0x004198d0` |

The common `+0x8` target `0x00404e80` is a bare RET stub. The distinct `+0x0c` callbacks contain the candidate-specific acceptance/activation work. This table identifies object types and callback targets, not their user-visible roles. In particular, it does not yet identify which object is the default main menu.

The CPU trace's dynamic callback matching now uses ECX (the thiscall object pointer) as well as the callback target. This avoids falsely attributing the shared `0x00404e80` stub to whichever candidate happens to be first in the scan list. Candidate `0x004f3e70` was added to both callback scans.


## Retail menu command map: single-player Start and campaigns — static resource + MFC map analysis

The uploaded retail executable's `.rsrc` contains the named `MYMENU` menu resource. Decoding its menu tree yields:

- Game → Start: command ID `104` (`0x0068`).
- Game → Multi Player Start: command ID `40019` (`0x9c53`).
- Campaigns → C1: Island Storm through C6: Network Showdown: IDs `40021` through `40026` (`0x9c55` through `0x9c5a`).

The corresponding MFC `AFX_MSGMAP_ENTRY` records are in the `.rdata` table beginning at `0x004d0c10`:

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

### Single-player Start handler

Handler `0x00430740` is deliberately small:

- Clears global DWORDs `0x004f3df4` and `0x004f3ea8`.
- Loads manager `0x004f3ca8` into ECX.
- Tail-jumps to `0x0042e490`.

`0x0042e490` calls manager update `0x00442c10`, which invokes vtable slot `+0xac` (target `0x00442a50`). If that succeeds, the manager queues its current event object at `+0xc4` via `0x00443160`. Therefore, the single-player Start menu command is a concrete route into the manager's screen/event pipeline. It is distinct from the multiplayer command ID `0x9c53`.

### Default screen candidate initialization

The manager's vtable is `0x004d09e0`; its slot `+0x58` points to `0x0042e520`. That method:

- Calls `0x0042e990` and returns early if the result is zero. This is a single-instance window guard: it calls `FindWindowA("RecoilClass", NULL)`; if a matching window exists, it restores/foregrounds that window and returns zero. If no matching window exists, it returns one and allows initialization to continue.
- Performs resource and subsystem initialization.
- Sets global `0x004f3ed0 = 1`.
- Calls `0x004429d0` on the manager.
- Writes the manager's `+0xc4` event pointer to its embedded child at `manager + 0x1a0` = `0x004f3e48` at `0x0042e5fc`.

The child object at `0x004f3e48` has vtable `0x004d0b18`; its slot `+0x0c` callback is `0x0042ea20`. The static callback ends in EAX=1 on its normal path. This is now the strongest candidate for the screen requested by Game → Start, but the exact visible screen role and runtime execution are not yet established.

### Campaign handlers

The six campaign handlers at `0x00431270` through `0x00431310` each:

- Read the frame object's `+0x1d8` option field (the **Use ZBD Files** boolean).
- Call `0x0042e4d0` with a campaign selector value 1 through 6 and that mode flag.
- The campaign screen object `0x004f3e80` is a separate embedded child of the screen manager.

`0x0042e4d0` first runs the manager update path at `0x0042e490`, then stores argument 3 in manager `+0x14c` and calls the campaign-state setter at `0x00417770` on global object `0x004f0cc0`. That setter writes the campaign selector (argument 1) to global `+0xdc` (`0x004f0d9c`) and the ZBD-files mode flag (argument 2) to global `+0xe0` (`0x004f0da0`). The precise downstream mission-load sequence still needs analysis.

### New trace instrumentation

Commit `95410d3` adds:
- `SINGLE_PLAYER_START_COMMAND_ENTER/DISPATCH` at `0x00430740` and `0x00430751`.
- `DEFAULT_SCREEN_INIT_ENTER/INSTANCE_GUARD/READY/EVENT_SLOT_STORED` around `0x0042e520) and the embedded-child assignment.
- `CAMPAIGN_MENU_COMMAND_ENTER/DISPATCH` for all six campaign commands.
- `SCREEN_EVENT_REQUEST` and `SCREEN_EVENT_MANAGER_REFRESH_RETURN` around `0x0042e4d0) and its return from `0x0042e490`.

This trace can now distinguish the normal Start command, multiplayer command, and direct campaign selection. It does not synthesize a WM_COMMAND or force a screen transition.


The post-call state fields for the campaign singleton are:
- `0x004f0d9c` (`0x004f0cc0 + 0xdc`): campaign selector 1–6, written by `0x00417770` from its first stack argument.
- `0x004f0da0` (`0x004f0cc0 + 0xe0`): **Use ZBD Files** mode flag, written by `0x00417770` from its second stack argument. This is a boolean, not a pointer.

Commit `4ffecd0` adds `CAMPAIGN_STATE_UPDATED` at `0x0042e512) to log both fields after the setter returns, along with the event object's vtable and manager screen/pending state. This is a post-call guest-memory observation; no state is synthesized.


## Initial screen routing and campaign-to-game chain — static disassembly

The manager's embedded child at `+0x1a0` (`0x004f3e48`, vtable `0x004d0b18`) has a vtable slot `+0x10` at `0x0042eac0`. This method reads global route flag `0x004f3df4` and chooses the next child screen:

- If the flag is nonzero, it queues child `manager + 0x1d8 = 0x004f3e80`.
- If the flag is zero, it calls `0x004630e0`; when that helper returns zero, it queues child `manager + 0x1c8 = 0x004f3e70`.
- Both paths use manager event insertion at `0x00443160`.

The normal Game → Start handler `0x00430740` explicitly clears `0x004f3df4` before calling `0x0042e490). Thus the normal Start route enters the zero-flag branch of `0x0042eac0`, subject to the helper result. The flag's broader semantic name is not yet established, so the trace calls it `screen_route_flag`, not a multiplayer flag.

The two candidate screens have distinct acceptance callbacks:
- `0x004f3e70` (manager `+0x1c8`, vtable `0x004d0af0`) accepts through `0x0042eb20`.
- `0x004f3e80` (manager `+0x1d8`, vtable `0x004d0b68`) accepts through `0x0042edb0`.

The `0x0042edb0` callback for `0x004f3e80` reads the campaign selector from global `0x004f0d9c). If its local selector field at object `+4` is unset, it copies the global selector there. It then calls `0x0042ecb0`, which checks the ZBD-files mode flag `0x004f0da0` and builds the corresponding campaign-specific resource/config state when enabled. Its normal path returns EAX=1.

The campaign screen object's vtable slot `+0x10` is `0x0042ee70`. It checks object state at `+0x28), calls helper `0x004630e0` when appropriate, and on the eligible path queues manager child `+0x208 = 0x004f3eb0` through `0x00443160`.

The game-screen candidate `0x004f3eb0` has vtable `0x004d0b90`; its acceptance callback at slot `+0x0c` is `0x0042eed0`. This callback performs substantial game setup and calls `0x00417810` at `0x0042f006), then calls `0x00417a00` on the successful path. `0x00417810` reads the selected campaign from global `+0xdc`, defaults it to 1 if zero, loads campaign-indexed resources/configuration, and returns EAX=1 on its normal completion path. This is the strongest static candidate for the campaign-to-game initialization stage.

### Trace added for this chain

Commits `6c02371`, `c6ca593`, `c523d37`, and `9729b7c` add:
- `INITIAL_SCREEN_NEXT_STATE` at `0x0042eac0` and its return boundaries.
- `SINGLE_PLAYER_SCREEN_ACCEPT_ENTER` at `0x0042eb20`.
- `CAMPAIGN_SCREEN_ACCEPT_ENTER` at `0x0042edb0`.
- `CAMPAIGN_SCREEN_TRANSITION_CHECK` at `0x0042ee70).
- `GAME_SCREEN_EVENT_ENQUEUE` at `0x0042ee8f`.
- `GAME_SCREEN_ACCEPT_CALLBACK_ENTER` at `0x0042eed0`.
- `CAMPAIGN_RESOURCE_INIT_ENTER/RETURN` at `0x00417810` and `0x004179fc`.
- `CAMPAIGN_STATE_UPDATED` after the setter at `0x0042e512).

The diagnostics only observe guest registers/memory and actual callback boundaries. They do not queue events or force any state. Runtime execution is still required to establish which branch the real program takes and whether the resource loader completes.


## Complete screen-manager event types and consumption

A full disassembly of the manager's vtable dispatcher `0x00442d00` confirms all three event types and the ring-buffer consumption path:

- **Type 1 — pop:** calls the current screen's vtable slot `+0x18`, clears the current stack entry, decrements the screen index (clamping at zero), then calls the newly exposed screen's vtable slot `+0x20` with the event argument.
- **Type 2 — push:** reads the candidate screen object from event-record `+8`, calls the current screen's vtable slot `+0x1c` with the event argument, then calls the candidate's vtable slot `+0x0c`. If accepted (nonzero EAX), it increments the screen index and stores the candidate at `manager + 0xd8 + index*4`.
- **Type 3 — select/replace:** calls the current screen's vtable slot `+0x18`, normalizes the current index into the valid stack range, then calls the candidate's vtable slot `+0x0c`. If accepted, it replaces the current stack slot with the candidate. If rejected, it calls the current screen's `+0x0c` callback instead.
- After processing any event, the dispatcher advances queue head `manager + 0x124` by four bytes and decrements pending count `manager + 0x144`. The updated pending count is stored at `0x00442ef6) and is observable after that store at `0x00442efc).

This is the manager's actual event protocol; an increment followed by decrement proves an event was consumed, but only the type-specific callback result and stack mutation prove a screen transition. The diagnostics now cover all three types rather than only type 3.

### Full dispatcher trace points

Commit `a8196ad` adds:
- `SCREEN_DISPATCH_EVENT` at `0x00442dc9`: event type, record, candidate, argument, current index and pending count.
- `SCREEN_PUSH_CALLBACK_CALL/RETURN` at `0x00442e60` / `0x00442e63`.
- `SCREEN_POP_BEGIN`, `SCREEN_POP_INDEX_UPDATED`, and `SCREEN_POP_RESUME_CALLBACK` around the type-1 path.
- `SCREEN_EVENT_CONSUMED` at `0x00442efc`, after the pending-count store.
- `SCREEN_SELECTION_ACCEPTED` now includes event type as well as callback result and current index.

Commit `0acd045` moves the event-consumed log to the post-store instruction boundary so its pending count is the actual decremented value. All are diagnostics only; no manager state is changed.


## Boot-probe message-pump boundary and explicit WM_COMMAND harness

The bootstrap probe already has a USER32 message queue and dispatches guest window procedures. Its synthetic startup seed posts only `WM_SHOWWINDOW`, `WM_ACTIVATE`, `WM_SETFOCUS`, `WM_SIZE`, and `WM_PAINT`. It does **not** post a menu command. Therefore, observing manager screen index `-1` and pending count zero after those startup messages does not by itself prove a broken screen manager: the normal Game → Start command (`WM_COMMAND`, ID `0x68`) has not necessarily been requested.

Commits `0396cbf`, `a64b844`, `663bcb4`, and `9b96096` add an explicit, opt-in host test harness:

- Set `RECOIL_INJECT_COMMAND=0x68` (or decimal `104`) to enqueue a guest `WM_COMMAND` for Game → Start.
- Set `RECOIL_INJECT_COMMAND=0x9c55` through `0x9c5a` to test campaign menu handlers C1–C6.
- Optionally set `RECOIL_INJECT_COMMAND_HWND=0x...` to target a specific registered guest window. Without it, the harness resolves the focused window to its top-level parent, then falls back to a registered top-level window.
- The message is inserted into the existing guest message queue and reaches the real guest window procedure through `GetMessageA` / `DispatchMessageA`. It does not directly call the handler or alter manager state.
- The harness is one-shot per probe run and emits `INJECT_WM_COMMAND` with the selected HWND and command ID.
- Invalid command IDs, missing windows, and invalid explicit HWNDs fail closed with a clear error.

The deterministic probe now treats an actually empty `GetMessageA` queue as a cooperative idle boundary (`StopReason::MessageQueueEmpty`) instead of an execution error. A non-empty queue with no message matching the requested filter remains an error. This lets the host regain control after processing an injected command without lying about Win32's blocking behavior.

### Next local probe when a PC is available

Fish shell:

```fish
set -lx RECOIL_EIP_TRACE 1
set -lx RECOIL_INJECT_COMMAND 0x68
cargo run --release -- boot-probe /home/jaspreets/Desktop/HW/Recoil_Game/Recoil.exe \
  --max-steps 2000000 \
  --module "MFC42.DLL=$HOME/.local/share/wineprefixes/recoil/drive_c/windows/syswow64/mfc42.dll" \
  2>&1 | tee /tmp/recoil-singleplayer-start-trace.log
```

Expected evidence sequence (not yet runtime-verified):
1. `INJECT_WM_COMMAND` for command `0x0068`.
2. `SINGLE_PLAYER_START_COMMAND_ENTER` at `0x00430740`.
3. Manager refresh and event queue diagnostics.
4. Type-specific screen callback and stack mutation logs.
5. Campaign/game-screen resource initialization only if the actual event path reaches those callbacks.

If the first command doesn't route through the expected top-level window, inspect `CREATEWINDOW` logs and use the exact guest HWND with `RECOIL_INJECT_COMMAND_HWND`. Do not treat `MessageQueueEmpty` as a game failure; it means the guest returned to an idle message-pump boundary.


## Screen transition gates are timer/animation updates, not arbitrary availability checks

The helper called from screen vtable methods at `0x0042eac0`, `0x0042ec80), and `0x0042ee70` is `0x004630e0). Its IAT call at `0x004630e6` resolves to `WINMM!timeGetTime`; it converts milliseconds to seconds using the float constant `0.001` at `0x004d2580), then calls `0x00463000`.

`0x00463000` is a timeline/animation controller:
- If its current animation-node pointer at controller `+0x1c` is null, it returns EAX=0 immediately.
- Otherwise it updates the current node using elapsed time and virtual callbacks.
- When a node completes, it advances to the next node; its active/update path returns EAX=1.

Consequences for screen routing:
- The `0x0042eac0` method queues fallback screen `0x004f3e70` only when the route flag is zero **and** the animation controller at child `+8` reports no active animation (EAX=0). If an animation is active, the transition is deferred.
- The `0x0042ee70` campaign-screen method queues game screen `0x004f3eb0` only when object state `+0x28` is zero and its animation controller at `+8` reports no active animation.
- The `0x0042ec80` method similarly uses an animation controller at `+0x10` before queueing `0x004f3e70`.

This means a missing immediate follow-on event can be intentional while an animation sequence is still active. The manager may be correctly waiting rather than failing to select a screen.

Commits `4f16b82` and `d170268` add diagnostics for the EAX result of these animation gates. The latter corrects the object attribution so post-call volatile ECX is not treated as a stable this pointer; object state is captured at the pre-call boundary where available.


The command harness now prefers a registered top-level guest window with an attached menu (the likely MFC frame) over an unrelated focused splash/child window. An explicit `RECOIL_INJECT_COMMAND_HWND` still takes precedence and is resolved to its registered top-level root. This reduces the chance of posting `WM_COMMAND` to the splash window when the actual command map belongs to the frame.


## Single-instance guard and USER32 startup semantics — 2026-12-21

The manager initialization method at `0x0042e520` begins by calling `0x0042e990`. That helper calls the imported `USER32!FindWindowA` at IAT VA `0x004cc628` with:

- Class-name pointer `0x004dcac0`, which points to the string `RecoilClass` at `0x004dcac8`.
- Null window-title pointer.

If a matching top-level window exists, the helper obtains its MFC wrapper, asks for its last active popup, checks whether it is minimized, restores it if necessary, foregrounds it, and returns zero so the new instance does not continue initialization. If no matching window exists, it returns one and the manager initialization proceeds. The call at `0x0042e535` tests this result; zero returns early before the manager event slot `+0xc4) is populated.

This is a distinct startup gate from DirectPlay, event dispatch, or the initial-screen callback. A false-positive `FindWindowA` result would prevent all subsequent screen initialization.

### Runtime provider implementation

The earlier bootstrap provider returned zero unconditionally for `FindWindowA`, which happened to model the no-existing-instance case but was not a correct USER32 implementation. Source commits `d1f854a` through `65b623a` now:

- Track each guest HWND's registered class name and initial window title when `CreateWindowExA` creates it.
- Implement `FindWindowA` class-name and optional title matching, including MAKEINTATOM class identifiers.
- Search top-level windows only; an owned top-level window remains eligible, while a window with `WS_CHILD` is excluded.
- Remove class metadata when a window is destroyed.
- Log `FINDWINDOWA` with its guest arguments and returned HWND.
- Model minimized state for `IsIconic`/`ShowWindow(SW_RESTORE)`, plus the foreground HWND for `SetForegroundWindow`/`GetForegroundWindow`. `GetLastActivePopup` returns the live HWND (there is not yet a separate popup/owner activation model).

This removes a misleading always-zero stub from the very first manager initialization gate. It does not claim that the manager initialization or the subsequent screen flow has executed in the retail probe.


## Retail route-flag producers and the default single-player screen path — static disassembly

The global route flag at `0x004f3df4` has five static write sites in the retail executable:

| Store site | Next instruction | Context established statically |
|---|---|---|
| `0x00430747` | `0x0043074c` | command handler `0x68`; clears route flag and secondary flag `0x004f3ea8`, then calls manager processing at `0x0042e490` |
| `0x00430760` | `0x00430769` | MFC command `0x9c51`; sets route flag and jumps into handler `0x00430770` |
| `0x00430df4` | `0x00430dfb` | command `0x9c53` handler `0x00430d80`; DirectPlay/COM path, sets route and secondary flags |
| `0x00431a38` | `0x00431a3f` | Westwood Online command `0x9c7e`; sets route and secondary flags before calling `0x0043efe0` |
| `0x0041a6b1` | `0x0041a6b8` | later in-game UI/event path; sets route flag before calling `0x00433710` |

The MFC `WM_COMMAND` table around `0x004d0c10` maps command IDs to handlers:

- `0x68` -> `0x00430740` (the existing single-player-start command trace).
- `0x9c51` -> `0x00430760`.
- `0x65` -> `0x00430770`.
- `0x67` -> `0x004308a0`.
- `0x9c53` -> `0x00430d80`.
- `0x9c55` through `0x9c5a` -> `0x00431270` through `0x00431310`, selecting campaign indices 1 through 6 via the manager's embedded campaign-screen object at `0x004f3e80).

This confirms that the single-player-start command `0x68` explicitly clears the route flag. The initial screen object at `0x004f3e48) has vtable `0x004d0b18): its acceptance callback `0x0042ea20` loads `fmv.zrd` entry `INTRO`; its update callback `0x0042eac0` then branches on the route flag. If the flag is nonzero, it queues the campaign screen object `0x004f3e80` (manager `+0x1d8)). If zero, it waits for the intro animation controller and queues the fallback/main-menu candidate `0x004f3e70` (manager `+0x1c8)).

The campaign-screen candidate's acceptance callback is `0x0042edb0`. It reads the selected campaign state, initializes the corresponding campaign/intro resource, and its update callback `0x0042ee70` queues the game-screen object `0x004f3eb0) (manager `+0x208)) after its animation gate. The game-screen acceptance callback at `0x0042eed0` performs the game-mode setup and reaches campaign-resource initialization at `0x00417810`.

This establishes the static intended path from intro to main menu, then campaign selection, then the actual game-screen initializer. It does not yet prove which UI interaction sets the route flag for the normal single-player selection flow, nor that the runtime currently executes all callbacks.

### New route-flag trace

Source commit `2e17bea` adds `SCREEN_ROUTE_FLAG_WRITE` diagnostics after all five stores. Each record includes route flag, secondary flag, campaign selector/object, manager event slot, current screen index and pending event count. The trace watch list now includes the post-store instruction boundaries `0x0041a6b8`, `0x0043074c`, `0x00430769`, `0x00430dfb`, and `0x00431a3f`.

This should distinguish a default Start command from later campaign/UI or multiplayer routes in the eventual local trace, without forcing any state.


## Campaign resource bootstrap and mission file naming — static disassembly, 2026-12-21

The game-screen acceptance path at `0x0042eed0` performs common runtime setup and then reaches `0x0042ef00). That function calls the campaign resource initializer `0x00417810`; on a nonzero return it calls `0x00417a00` to initialize the larger game state.

Static disassembly of `0x00417810` reveals the campaign-dependent resource names and setup sequence:

- It formats either `m%d.gs` or `m%d_zbd.gs` into the resource-name object at `state + 0xe8), depending on the mode flag at `state + 0xe0). The campaign/mission selector is at `state + 0xdc`; zero is normalized to 1.
- It loads resource/string IDs `0x102`, `0x10e`, `0x103`, and `0x104`.
- It formats `M%d` into global buffer `0x004f0ca0` and initializes the resource group using that name.
- It resolves named resources `world1`, `camera1`, `window1`, and `display`, storing handles in the state object at offsets `+0xf0) through `+0xfc).
- It then performs the associated resource setup and sets state `+0xd8 = 1) before returning success.

The following game-state initializer `0x00417a00` loads additional data including `pickup.zrd`, `effects.zrd`, and `anim.zrd`, and processes further resource IDs. The campaign-screen transition also references `StartAnims.zrd`, `objectives.zrd`, and the string/resource key `LOAD_GAME_START`.

The InstallShield cabinet's visible file-name metadata includes mission map files `m1.zmap` through `m12.zmap`, in addition to the ZBD packs. The exact relationship between the formatted `m%d.gs`/ `m%d_zbd.gs` identifiers and the `.zmap` container has not yet been proven; do not conflate those names. The uploaded `data1.cab` is an InstallShield cabinet (`ISc(` signature), not a standard Microsoft CAB, so ordinary CAB extraction tools do not apply.

This gives a concrete asset contract for the first campaign: the selected campaign number drives the `M1` resource group and the game-state script name, followed by world/camera/window/display and ZRD resource initialization. It remains static evidence; actual file-open results and the first failing resource still need the local trace.


## File-open trace for the first campaign — implementation note

The game-screen path contains several resource-manager layers before the actual world is active. To make the next local run actionable, the runtime now has opt-in file-open diagnostics:

- `CRT_FOPEN` / `CRT_FOPEN_MISSING` for CRT `fopen`.
- `CRT_FREOPEN` / `CRT_FREOPEN_MISSING` for `freopen`.
- `KERNEL_CREATE_FILE` / `KERNEL_CREATE_FILE_MISSING` for `CreateFileA`.

Set `RECOIL_FILE_TRACE=1` to enable them. Successful records include the guest path, access/mode/disposition and resolved host path. This should expose whether the `M1` resource group, `m1.gs`/ `m1_zbd.gs`, `.zmap`, or the named ZRD resources are actually opened, and which first path fails. It is opt-in to avoid flooding normal startup logs.


## MYMENU command IDs and default ZBD mode — resource analysis, 2026-12-21

The retail PE's named `MYMENU` RT_MENU resource was parsed. Relevant entries:

| Menu | Label | Command ID |
|---|---|---:|
| Game | Start | `0x0068` |
| Game | Multi Player Start | `0x9c53` |
| Game | Westwood Online... | `0x9c7e` |
| Campaigns | C1: Island Storm | `0x9c55` |
| Campaigns | C2: Dust and Metal | `0x9c56` |
| Campaigns | C3: Thermal Meltdown | `0x9c57` |
| Campaigns | C4: Poison Valley | `0x9c58` |
| Campaigns | C5: Cold Kill Chaos | `0x9c59` |
| Campaigns | C6: Network Showdown | `0x9c5a` |
| Campaigns | Use ZBD Files | `0x9c6b` |
| Campaigns | Use ZBD Textures | `0x9c7b` |
| Options | Software - GameZ | `0x9c83` |
| Options | 3D Card 1 | `0x9c72` |
| Options | 3D Card 2 | `0x9c75` |
| Options | 3D Card 3 | `0x9c76` |

The menu-owning frame constructor at `0x004303d0` initializes **Use ZBD Files = 1** at `0x004304e5` and copies it to game-state global `0x004f0da0` at `0x0043055d`. The texture-mode global `0x004e073c` is statically initialized to 1; the frame constructor reads it at `0x0043052b` and checks menu item `0x9c7b` accordingly. Both ZBD options are enabled by default.

Do **not** inject `0x9c6b` or `0x9c7b` in the default test sequence: both are toggles, and issuing them from the default-on state would turn the ZBD modes off. The campaign handler passes the frame's `+0x1d8` ZBD-files boolean to `0x00417770`; `0x00417810` then selects `m%d_zbd.gs` when that flag is 1, otherwise `m%d.gs`.

The route-flag stores are now better understood:
- `0x00430747) belongs to Game → Start (`0x68`) and clears the route flag for the normal single-player path.
- `0x00430df4) belongs to Multi Player Start (`0x9c53`) and sets the route flag for the network path.
- `0x00431a38) belongs to Westwood Online... (`0x9c7e`) and sets the route flag for the online path.
- `0x00430760) is command ID `0x9c51`, not present in the parsed `MYMENU`; its user-visible role remains unknown.
- `0x0041a6b1) is a later in-game route transition.

This confirms the first single-player probe sequence should remain `0x68`, then `0x9c55` after fallback menu object `0x004f3e70` becomes active. Leave both ZBD modes at their retail defaults.


## Mission 1 archive contents confirmed from supplied ZBD files

A raw archive-string pass over the uploaded retail asset packs confirms that the static resource names in `0x00417810` correspond to actual entries in the supplied files:

- `gamez.zbd` contains group/name `M1` and the resources `world1`, `window1`, `camera1`, and `display`. Their observed offsets in this file are `M1: 0x104`, `world1: 0x1b3d54`, `window1: 0x1b3e18`, `camera1: 0x1b3edc`, and `display: 0x1b3fa0`.
- `anim.zbd` contains the path `..\\data\\m1\\zrdr\\anim.zrd`, plus references to `start_single_m1.zrd` and many Mission 1 animation/model resources.
- `zrdr.zbd` contains `anim.zrd`, `pickup.zrd`, `StartAnims.zrd`, `objectives.zrd`, and Mission 1 objective/message identifiers such as `MSG_M1_O1_SUMMARY), `MSG_M1_O1_OBJ), and `MSG_M1_O1_COMP).
- All five supplied texture packs expose the `M1` group marker at the same directory offset `0x2026), consistent with the previously established shared 576-name texture directory.

This proves the supplied packs contain the exact named resources expected by the static game-screen initializer. It does not yet prove that the runtime's file/path resolver successfully opens the packs or that every required mission dependency is present. The opt-in `RECOIL_FILE_TRACE` will provide that evidence in the next local run.


## Additional first-campaign dependency: support/initm%d.gw — static disassembly

A deeper pass over the full retail PE mapping found an earlier campaign-specific file lookup inside `0x00417810), before the `m%d.gs` / `m%d_zbd.gs` resource-group selection:

1. The function normalizes `state +0xdc` (campaign selector) to 1 if it is zero.
2. It formats the path `support\\initm%d.gw` using that selector. The format string is at `0x004db034`; for C1 the resulting path is `support\\initm1.gw`.
3. It passes that path to the file/resource object at `0x004edb78` through `0x004c1500`.
4. The `0x004c1500` path checks the object's cached/resource-backed path first. On the uncached path it calls the retail import `MSVCRT!fopen` at IAT VA `0x004cc5b8` with mode `"r"` (mode string at `0x004df81c`), then queries file length/metadata and hands the stream to the parser/loader.
5. Only after this step does `0x00417810` format `m%d.gs` or `m%d_zbd.gs`, build the `M%d` group name, and resolve `world1`, `camera1`, `window1`, and `display`.

This makes `support\\initm1.gw` a concrete first-campaign dependency to check before blaming the ZBD packs. It is not one of the named entries previously found in `gamez.zbd`, `anim.zbd), or `zrdr.zbd`; those packs are separate resource containers. The uploaded InstallShield `data1.cab` is not unpacked here, so a raw-string miss in that cabinet is not evidence that the file is absent from the installer.

The runtime's opt-in `RECOIL_FILE_TRACE=1` already instruments `fopen`, so the next local trace should show either:

- `CRT_FOPEN path="support\\initm1.gw" mode="r"` with the resolved host path; or
- `CRT_FOPEN_MISSING path="support\\initm1.gw" mode="r"`.

If it is missing, first establish whether the retail installation contains `support/initm1.gw` and whether the probe's asset root/current-directory mapping exposes the installed `support` directory. Do not synthesize the file or bypass the loader. The resource-group and ZRD lookups happen later in this same initializer.


### Script-lookup trace points

Commit `e67d921` adds EIP diagnostics for the campaign init-script path:

- `CAMPAIGN_INIT_SCRIPT_LOOKUP` at `0x00417883` logs the formatted guest path, pointer, resource object and campaign selector.
- `CAMPAIGN_INIT_SCRIPT_RESOURCE_OPEN` at `0x004c1500` logs the path passed into the resource/file object.
- `CAMPAIGN_INIT_SCRIPT_FOPEN_FALLBACK` at `0x004c1567` logs the path when the uncached path reaches the CRT `fopen("r")` fallback.

The first two distinguish reaching the lookup from reaching the file/resource object; the third distinguishes the actual disk fallback from a cache/resource hit. `RECOIL_FILE_TRACE=1` then reports whether the CRT open resolves or fails. No behavior is changed by these diagnostics.

CI run #144 (`50735233184`), commit `e67d921`, passed: rustfmt, format check, release build, and **89 tests passed, 0 failed**.


## Graphics-mode selection and DirectDraw capability boundary — static disassembly

The frame's graphics-mode initialization method is `0x00431730`. It queries the selected 3D-driver record through helper `0x004a7480`, which returns global `0x00632f98). If no selected 3D driver record is available, the fallback path marks graphics-mode slot 0 as selected; the menu label for slot 0 is **Software - GameZ** (command `0x9c83`). The hardware choices are 3D Card 1 (`0x9c72`), 3D Card 2 (`0x9c75`), and 3D Card 3 (`0x9c76`).

The current bootstrap DirectDraw provider:
- Enumerates one `Primary Display Driver` adapter.
- Supports `IUnknown`, `IDirectDraw`, and `IDirectDraw2` QueryInterface views.
- Does not expose `IDirect3D` / `IDirect3D2` interfaces.
- Preserves the caller’s `DDCAPS.dwSize` and reports basic blits in the software HEL’s `dwCaps`. Hardware capability flags and `dwCaps2` are zero.

Therefore the current runtime is expected to use the retail software renderer fallback, provided the game accepts the advertised 2D DirectDraw capabilities. Hardware 3D rendering is not implemented on this branch and must not be claimed. See the renderer selection audit in `runtime/discovery/SHADOW_HANDOFF.md` for current Mission 1 evidence.

### Graphics diagnostics

Set `RECOIL_DDRAW_TRACE=1` to emit:
- `DDRAW_ENUMERATE`
- `DDRAW_CREATE`
- `DDRAW_QUERY_INTERFACE` and `DDRAW_QUERY_INTERFACE_RESULT` (including unsupported IID results)
- `DDRAW_GETCAPS` (caps and absence of 3D caps)

The CPU trace now emits `GRAPHICS_MODE_INIT_ENTER` and `GRAPHICS_MODE_INIT_RETURN`, including the selected 3D-driver record/interface globals and the frame's graphics-mode slots, plus `GRAPHICS_MODE_COMMAND` for menu mode selections. These diagnostics distinguish a successful software fallback from an unexpected hardware-mode selection without forcing either mode.


### Direct3D2 interface request in the hardware-only path

The GUID at retail VA `0x004d3048` is `IID_IDirect3D2`. Hardware-driver initialization at `0x004a9627` calls QueryInterface on the DirectDraw interface held at global `0x006333d8`, passing this IID and storing the returned interface at `0x006333ec`. A second attempt appears at `0x004a9d59). This path is associated with the selected driver record at `0x00632f98).

The bootstrap provider returns E_NOINTERFACE for IDirect3D2. The retail graphics-mode selector at `0x00431730` falls back to Software - GameZ when the selected driver record is absent. This confirms the current mission-boot strategy: keep the Direct3D2 hardware path unsupported and validate the software renderer path first. The runtime trace must confirm the selected driver record remains zero and graphics-mode slot 0 is selected before this is considered runtime-verified.


## DirectDraw surface GetDC/ReleaseDC completed

The software renderer may use GDI on a DirectDraw surface. The surface vtable's `GetDC` (slot 17) was previously missing even though `ReleaseDC` (slot 26) existed. Both are now implemented:

- `GetDC` creates/reuses a per-surface HDC and a 32-bit BGRA staging bitmap backed by guest memory.
- Existing GDI providers draw directly into that staging bitmap.
- `ReleaseDC` flushes the staging bitmap back into the DirectDraw surface, converting to the surface's pixel depth (8-bit palette, RGB565 16-bit, 24-bit BGR, or 32-bit BGRA).
- Multiple GetDC references reuse the same HDC; the final ReleaseDC performs the conversion and frees the staging allocation.
- Locked/lost surfaces are rejected with the appropriate DirectDraw status.

A regression test verifies an RGB565 red surface pixel is exposed as BGRA through GetDC, a GDI-style blue pixel written into the staging buffer is converted back to RGB565 on ReleaseDC, and all temporary GDI/guest allocations are released.

Source commits `5383848` and `f663696` implement and test this path. GitHub Actions run #158 (`50736478477`) passed: 91 tests, 0 failures; formatting and release build passed.


### Additional DirectDraw surface status methods

The retail binary contains indirect calls through surface-vtable offsets `+0x34` and `+0x48), corresponding to `GetBltStatus` (slot 13) and `GetFlipStatus` (slot 18). Both were missing from the bootstrap provider and are now implemented as synchronous status checks: invalid object, lost surface, busy/locked surface, or DD_OK. The regression test covers all four conditions.

CI run #160 (`50736606985`) for commit `b38927f` passed: 92 tests, 0 failures; formatting and release build passed.


### Clipper and overlay surface metadata

The retail hardware-driver path at `0x004a8a9a` calls IDirectDraw::CreateClipper, then IDirectDrawClipper::SetHWnd, and attaches the clipper to a surface with SetClipper. This occurs after the Direct3D2 hardware-interface setup. The current software fallback does not expose IDirect3D2, so this hardware-specific CreateClipper path should not be entered.

For general surface compatibility, the provider now implements:
- GetClipper / SetClipper as per-surface handle metadata (GetClipper returns a null handle when none is attached).
- GetOverlayPosition / SetOverlayPosition as per-surface coordinate metadata.
- UpdateOverlay / UpdateOverlayDisplay / UpdateOverlayZOrder as successful no-ops; actual overlay composition remains unsupported.

This is intentionally not a full IDirectDrawClipper COM implementation or overlay renderer. If a local software-mode trace enters CreateClipper or depends on overlay composition, that is a separate blocker to implement. The latest CI run validates compilation/tests, not runtime call reachability.

Latest branch CI: run #164 (`50736944695`), head `16db234bf6353a77acb4e438014c8b7ee3ba842a`: 92 passed, 0 failed; formatting and release build passed.


## Screen transition callback lifecycle instrumentation — 2026-12-21

Commit `d4c4d60d17334dd0b4d695b8147ef540ea60997c` adds the callback boundaries needed to distinguish current-screen teardown, candidate acceptance, and rejected-transition recovery:

| Event path | Call boundary | Return boundary | Meaning |
|---|---:|---:|---|
| Type 3 replace | `0x00442df0` | `0x00442df3` | Current screen vtable `+0x18` before candidate acceptance |
| Type 3 rejected | `0x00442e32` | `0x00442e35` | Current screen vtable `+0x0c` recovery callback after candidate returns zero |
| Type 2 push | `0x00442e58` | `0x00442e5b` | Current screen vtable `+0x1c` preparation callback before candidate acceptance |
| Type 1 pop | `0x00442e9f` | `0x00442ea2` | Current screen vtable `+0x18` before clearing the stack entry |

The existing `SCREEN_ACCEPT_CALLBACK_CALL/RETURN` remains the candidate vtable `+0x0c) result. `SCREEN_SELECTION_ACCEPTED` is logged before the successful store, and `SCREEN_SELECTION_STORED` is logged after the write at `0x00442e8e). `SCREEN_EVENT_CONSUMED` reports the decremented pending count after the queue bookkeeping store.

This closes an instrumentation gap: a trace can now show whether the current screen's lifecycle callback ran, whether the new candidate accepted, and whether a rejected candidate caused the current screen to resume. All new records are read-only observations of guest registers and memory.

## Default intro and fallback candidates — static refinement

The embedded screen at manager `+0x1a0) (`0x004f3e48)) is the initial intro/attract candidate:

- Acceptance callback `0x0042ea20) loads `fmv.zrd` entry `INTRO`; when route flag `0x004f3df4) is clear, it also prepares the `ATTRACT` entry.
- Update callback `0x0042eac0) checks the route flag. Nonzero queues campaign candidate `0x004f3e80). Zero checks helper `0x004630e0), and queues fallback candidate `0x004f3e70) only when that helper returns zero.
- Fallback candidate `0x004f3e70) accepts through `0x0042eb20), whose normal path returns 1 after shared setup and clearing its local state field at `+4). The static evidence establishes that it is the default-route fallback object; it does not by itself prove the visible screen's product name or exact appearance.
- Campaign candidate `0x004f3e80) updates through `0x0042ec80), which queues game screen `0x004f3eb0) after its animation gate.

The next runtime trace should prioritize the natural default path (initial intro object -> timer/animation gate -> fallback candidate) rather than assuming the multiplayer command handler is responsible for startup. The opt-in Game -> Start command injection is a separate diagnostic path and should remain separate from the default startup probe.


## Intro animation gate decoded — static analysis

The fallback-screen gate in `0x0042eac0) calls `0x004630e0), which is a timer-driven animation-controller update, not a DirectPlay or generic readiness predicate:

- `0x004630e0` calls the timer import at IAT slot `0x004cc6d8`, multiplies the millisecond count by `0.001) (float constant at `0x004d2580)), then calls `0x00463000`.
- `0x00463000` returns zero immediately if its animation/controller pointer at object `+0x1c) is null.
- If a controller exists, it advances it using elapsed time and invokes its lifecycle callbacks. When the controller completes, the helper can clear the pointer and return zero; while the animation remains active it returns one.
- Intro acceptance callback `0x0042ea20` loads `fmv.zrd:INTRO`; when the route flag is clear it also loads `fmv.zrd:ATTRACT) into the child animation state and initializes the controller.
- Intro update callback `0x0042eac0` queues fallback candidate `0x004f3e70) only when the timer-driven update returns zero.

The existing `INITIAL_SCREEN_ANIMATION_GATE` diagnostic at `0x0042eae5) captures the helper return before the branch. The next retail trace should correlate that value with file-open logs for `fmv.zrd`, the initial screen acceptance callback, and the fallback type-3 event. A zero result can mean no controller or a completed controller; distinguish those by observing the child `+0x1c) pointer and the FMV resource initialization path.


The runtime diagnostic formerly called `DEFAULT_SCREEN_CONFIG_CHECK` has been renamed `DEFAULT_SCREEN_INSTANCE_GUARD` to reflect the actual FindWindowA check. Its result is captured at `0x0042e535), immediately after `0x0042e990) returns. A zero result means an existing `RecoilClass` window was found and the initial-screen initializer intentionally returned early; it is not evidence of a failed graphics/configuration check.


### Default-screen class registration gate

After the `RecoilClass` single-instance check succeeds, `0x0042e520` builds a 40-byte `WNDCLASSA` and calls the MFC42 thunk at `0x004c5d44). MFC42 ordinal 1232 maps to `AfxRegisterClass(WNDCLASSA*)`; ordinal 1233 is the distinct `AfxRegisterWndClass`. The WNDCLASS fields are statically visible:

- style `0x0b) (CS_VREDRAW | CS_HREDRAW | CS_DBLCLKS);
- `DefWindowProcA` as the window procedure;
- the current module instance;
- icon resource ID `0x97` and cursor resource ID `0x7f00`;
- a black solid brush created by `CreateSolidBrush(0)`;
- null menu name and class name `RecoilClass`.

The BOOL return is tested at `0x0042e5cb). Zero exits at `0x0042e5cf); nonzero continues at `0x0042e5da), sets `0x004f3ed0), and eventually stores the embedded intro candidate at manager `+0xc4).

The trace diagnostic is now `DEFAULT_SCREEN_CLASS_REGISTER` at `0x0042e5cb). It logs EAX plus the WNDCLASS address, style, WndProc, module instance, icon, cursor, background brush, class-name pointer, and candidate details. This separates the instance guard from actual class-registration failure. The ordinal mapping is sourced from the public MFC42 ordinal database: https://github.com/vivisect/vivisect/blob/master/PE/ordlookup/mfc42.py (ordinal 1232 = `AfxRegisterClass`).


## WOLAPI Chat COM path — corrected static contract, 2026-12-21

Recoil activates **Chat Class / IChat**, not Download Class / IDownload. This correction is based on the supplied retail PE and bundled `Westwood/wolapi.dll`.

### Retail identity and class factory

At `0x0043d180`,  Recoil calls `CoCreateInstance` with CLSID F5 (`{4DD3BAF5-7579-11D1-B1C6-006097176556}`), IID F4 (`{4DD3BAF4-7579-11D1-B1C6-006097176556}`), and event IID F6 (`{4DD3BAF6-7579-11D1-B1C6-006097176556}`). The DLL registration script maps F5 to `Chat.Chat` / `Chat.Chat.1`, display name Chat Class. It separately registers Download Class as `{BF6EA206-9E55-11D1-9DC6-006097C54321}`; that is not this activation.

The class descriptor row for F5 selects creator `0x1000d9a7`,  which calls constructor `0x1000db6b`.  It installs primary vtable `0x1001ba34`, connection-point subobject vtable `0x1001ba14` at object offset +4, and IChat subobject vtable `0x1001b960` at object offset +0x10. QueryInterface map `0x1001bc48` maps IID F4 to +0x10 and IID_IConnectionPointContainer to +0.

### IChat method mapping

The relevant IChat vtable methods are mapped by tracing their inner implementations to wire-command strings, not by assuming type-library string-pool order:

- Slot +0x10 / wrapper `0x10002749`: RequestServerList. It allocates the 0x65c0-byte inner object through `0x10006358), stores it at interface this+0x0c, and calls inner slot +0x20 / `0x10006a99), which formats verchk, lobcount, and whereto protocol messages. The wrapper accepts five explicit arguments and forwards four to the inner method.
- Slot +0x14 / wrapper `0x10002837`: RequestConnection. It initializes/replaces the inner object and calls inner slot +0x24 / `0x100069a9`,  which formats CVERS, PASS, NICK, USER, verchk, and SETOPT handshake messages. The wrapper accepts three explicit arguments.
- Slot +0x18 / wrapper `0x100028a5`: RequestChannelList. It forwards to inner slot +0x28 / `0x10006ba9`,  which formats LIST %d %d / LIST -1 %d. Retail call site: `0x00440123`; two explicit arguments.
- Slot +0x58 / wrapper `0x10002ada`: RequestUserIP. It forwards to inner slot +0x64 / `0x100077bc`,  which formats USERIP %s. Retail call site: `0x004401b8`; one explicit argument.

Constructor `0x10006358` installs inner vtable `0x1001b5a0`. Full typelib parameter types, pointer ownership, and cleanup behavior remain to be decoded.

### IChatEvent connection point

Recoil helper `0x0042dc30` queries IID_IConnectionPointContainer (`{B196B284-BAB4-101A-B69C-00AA00341D07}`), calls FindConnectionPoint at container vtable +0x10 with F6, then calls Advise at connection-point vtable +0x14.

The Chat base vtable `0x1001ba34` implements EnumConnectionPoints (`0x10003b3a`) and FindConnectionPoint (`0x10003c42`). The embedded connection-point subobject at object offset +4 has vtable `0x1001ba14`:
- GetConnectionInterface `0x10003d36` at +0x0c returns IID F6 from global `0x1001b808`.
- GetConnectionPointContainer `0x10003d57` at +0x10 QIs the parent Chat object.
- Advise `0x1000ccf3` at +0x14 QIs the sink for IChatEvent and stores the returned interface pointer.
- Unadvise `0x1000cd78` at +0x18 removes the matching pointer and releases it.

FindConnectionPoint enumerates the single embedded connection-point offset +4. The Advise cookie returned to Recoil is the QI interface-pointer value.

Recoil creates the event sink at `0x0043f610`, a 0x20-byte guest object with vtable `0x004d1c90`. The observed vtable has 32 pointers: three IUnknown entries plus 29 callback pointers. The type-library string metadata names 30 IChatEvent methods, leaving a one-slot discrepancy unresolved. Do not claim all callbacks are implemented or invoke an unverified final slot.

### WOL dialog and reachability

- Dialog constructor `0x0043d800` installs vtable `0x004d1bb8`; `0x0043db20` is DoDataExchange.
- `0x0043dcc0` returns message map `0x004d1918`; entries begin at `0x004d1920`. The map includes WM_TIMER -> `0x0043dfe0`, WM_DESTROY -> `0x0043e160`, and WM_COMMAND handlers for the dialog's control IDs.
- Dialog initialization override `0x0043dcd0` calls `0x0043d2e0` at `0x0043de60`. That wrapper calls Chat initializer `0x0043d130` at `0x0043d318`. On success it continues to an MFC dialog helper at `0x0043d367` with resource ID 0x9d; helper signature remains unconfirmed.
- `0x0043d130` initializes COM, activates Chat, advises IChatEvent, then invokes the WOL Name and Password modal (resource 0x9c) through CDialog::DoModal at `0x00441ce5`. Only modal result 1 continues.
- The top-level command that creates the outer WOL dialog remains unresolved. This is a WOL UI subsystem, not evidence that the default intro/attract path requires Chat. The default intro route remains separately mapped through objects `0x004f3e48` and `0x004f3e70`.

### OLE32 baseline and other COM clients

The runtime now registers fail-closed OLE32 providers in `probe_file`:
- CoInitialize tracks main-thread apartment count: S_OK first call, S_FALSE nested calls, E_INVALIDARG for non-null reserved.
- CoUninitialize decrements without underflow.
- CoCreateInstance validates CLSID/IID pointers, clears *ppv, returns CO_E_NOTINITIALIZED outside an initialized apartment, and otherwise returns REGDB_E_CLASSNOTREG. It never fabricates an object or returns activation S_OK.

The retail executable has four distinct CoCreateInstance clients, all denied by this offline baseline:
- Chat F5/F4/F6 at `0x0043d180`.
- Download Class `{BF6EA206-9E55-11D1-9DC6-006097C54321}` / IID `{0BF5FCEB-9F03-11D1-9DC7-006097C54321}` at `0x004422b3`,  event IID `{6869E99D-9FB4-11D1-9DC8-006097C54321}`.
- DirectPlay Class `{D1EB6D20-8923-11D0-9D97-00A0C90A43CB}` / IID IDirectPlay4A `{0AB1C531-4745-11D1-A7A1-0000F803ABFC}` at `0x0048b758`; the caller explicitly handles REGDB_E_CLASSNOTREG. [DirectPlay header GUID definitions](https://github.com/ForNeVeR/warcraft-2000-nuclear-epidemic/blob/main/DPLAY.H)
- Aureal A3D API Class `{92FA2C24-253C-11D2-90FB-006008A1F441}` / IA3d3 `{C398E560-D90B-11D1-90FB-006008A1F441}` at `0x004a1d34`; audio initialization has a fallback when activation fails. [A3D IA3d3 GUID definition](https://github.com/docbrown/3dml/blob/master/3dml/A3D/ia3dapi.h)

The diagnostic-only rename is commit `93f76069fc9c6b6d866aa92c37e545d9304a00d4`: WOLAPI_DOWNLOAD_* labels became WOLAPI_CHAT_* and download_object/download_vtable became chat_object/chat_vtable, with trace addresses and fields unchanged. The OLE32 provider implementation is in `d1099f139250b66464337f3dc62384ec51905df5`, registered by `468d27cd73c535c8044ae01e32e95976eaddd404`,  and its retail Chat GUID test is `3414a106726d9b6e36ca6ce6b1d790e60819f8b0`.

### Next tasks

1. Resolve the top-level MFC command/dialog path that creates the outer WOL dialog.
2. Decode typelib signatures and pointer ownership for RequestServerList, RequestConnection, RequestChannelList, and RequestUserIP; map remaining IChat slots.
3. Reconcile the 29 observed event-sink callbacks against the 30 IChatEvent type-library names and recover callback argument layouts.
4. Validate the registered fail-closed OLE32 path with local boot-probe: confirm IAT binding, then verify the default single-player path is not pulled into WOL/DirectPlay dialogs.

Static analysis only; no local retail execution or visible-menu result is claimed. Latest code commit `3414a106726d9b6e36ca6ce6b1d790e60819f8b0`; CI run #223 passed formatting, tests, and release build.


## WOLAPI outer-dialog entry path and event sink count — 2026-12-21

See `runtime/docs/WOLAPI_DIALOG_REACHABILITY.md` for the detailed static chain and evidence.

The previously unresolved outer-dialog command path is now identified statically: the menu resource labels command ID `0x9c7e` “Westwood Online…”, and its MFC map entry routes to handler `0x004319a0`; that handler sets globals `0x004f3df4` and `0x004f3ea8`, then calls `0x0043efe0`. The latter constructs the WOL dialog class via `0x0043d740` (CDialog resource `0x9a`, vtable `0x004d1bb8`), plus a second dialog class at `0x00442220` (resource `0x9d`, vtable `0x004d1ed0`). The WOL class initialization path continues `0x0043dcd0 -> 0x0043d2e0 -> 0x0043d130`, reaching Chat COM activation and IChatEvent Advise.

The event sink vtable at `0x004d1c90` contains 3 IUnknown entries and 30 code pointers through offset `+0x80`. This corrects the earlier 29-callback count and matches the 30 IChatEvent names in WOLAPI metadata. The last slot points to `0x00441a00`; the 30 method names are now positionally aligned to the observed slots using the IChatEvent type-library declaration order; Automation parameter types, pointer ownership, and per-callback semantics remain to be decoded.

All findings are static. They do not establish visible menu state, successful COM activation, or a runtime trace.


## MFC Run idle path and explicit headless WaitMessage boundary — 2026-12-21

The `CWinApp::Run` implementation at `0x00442d00` now has a statically mapped idle path:

1. It calls USER32 `PeekMessageA` for the thread/window message queue.
2. When no message is available, it calls `0x0048ae70(-1)` to poll DirectPlay if its COM object has been initialized.
3. It explicitly restores `ECX = ESI` at `0x00442d7a` before calling `0x00443140`; the latter inspects the app's internal screen/queue state. This is important: the optional DirectPlay poll's no-object return does **not** pass `ECX=-1` into the next helper.
4. If there is no internal work and no Win32 message, the loop reaches USER32 `WaitMessage` at `0x00443010`, then loops back to the message check.

The app object's constructor initializes its screen-stack sentinel to `-1`; `0x00443140` uses a signed check and returns NULL for negative indices. The separate pending event count/manager queue is covered in the screen-manager sections above. Do not conflate the internal screen/event queue with USER32's message queue.

The DirectPlay poll is optional for the initial idle boundary. Its activation is a separate network path: `0x00489d00` creates CLSID_DirectPlay / IID_IDirectPlay4A; `0x0048ae70` calls `IDirectPlay4A::Receive` only when the DirectPlay flag is set. The no-object path returns, after which Run reloads its app pointer before checking internal state. No DirectPlay COM stub is needed solely to reach the first idle wait.

### Headless probe behavior

The USER32 `WaitMessage` provider deliberately refuses to block because the runtime has no asynchronous host event source. The CPU now converts that exact provider boundary into `StopReason::WaitMessageIdle`, with a trace marker `WAIT_MESSAGE_IDLE`, rather than surfacing it as an unexpected provider failure. This is distinct from `StopReason::MessageQueueEmpty`, which represents the `GetMessageA` empty-queue boundary.

A regression test, `wait_message_stops_headless_probe_at_idle_boundary`, covers the stop classification. The code/doc change is static and has **not** been locally built or executed in this review. When a PC is available, rerun the controlled boot probe and confirm the observed stop EIP is the WaitMessage call site. With `RECOIL_INJECT_COMMAND=0x68`, the host test harness should enqueue the genuine Game → Start WM_COMMAND; the guest should process it through its real message map before reaching a later idle boundary. Do not claim a screen transition unless the actual callback and manager state mutation are observed.


## Game Start and DirectPlay session callback handoff — 2026-12-21

### Main-window command map

The main-window message-map accessor at `0x004306e0` returns message-map metadata at `0x004d0c08`; its entries begin at `0x004d0c10`. Relevant `WM_COMMAND` entries include:
- command `0x0068` → handler `0x00430740` (Game → Start)
- command `0x9c53` → handler `0x00430d80` (separate DirectPlay/session path)

The Game → Start handler `0x00430740` clears the two observed state flags and jumps to `0x0042e490`. That helper calls `0x00442c10` and then continues with screen/UI setup. `0x00442c10` loads `[manager+0xc4]`, invokes the manager vtable slot `+0xac`, and, when that virtual method reports success, queues the internal event through `0x00443160`.

For the final Recoil app object at `0x004f3ca8`, vtable `0x004d09e0` slot `+0xac` resolves to `0x0042e220`. That method retrieves its incoming stack argument and calls `0x00442a50` with it. `0x00442a50` consumes the pointer as its screen/setup object and returns success. Thus the argument flow is statically established:

`[0x004f3ca8 + 0xc4]` → `0x00442c10` → vtable `+0xac` / `0x0042e220` → `0x00442a50`.

### Conditional manager+0xc4 assignment in the DirectPlay path

The only absolute write found to the global field address `0x004f3d6c` (the app object `0x004f3ca8 + 0xc4`) is at `0x00430e83`:

`mov dword ptr [0x004f3d6c], 0x004f3ec8`

It is conditional. Immediately before it, `0x00430e6d` compares the local dword at `[esp+0x10]` against `0xff`; `jbe 0x00430e9a` skips the assignment. The value is not the WM_COMMAND ID. The DirectPlay helper `0x0048a520` fills the local two-dword result from the selected `DPSESSIONDESC2` fields at offsets `+0x48` and `+0x4c`. In the DirectPlay SDK layout, these are `dwUser3` and `dwUser4`; therefore the branch at `0x00430e77` executes iff the selected session's `dwUser3 > 0xff`. See the DirectPlay header's `DPSESSIONDESC2` definition: https://raw.githubusercontent.com/mingw-w64/mingw-w64/master/mingw-w64-headers/include/dplay.h (fields at lines 216–245).

`0x0048a520` uses IDirectPlay4A::Open with `DPOPEN_JOIN`, then obtains/retains the session descriptor. The `0x00430e83` store is followed by a call to `0x0048c0a0` with event type `2` and handler `0x004344b0`. The actual `dwUser3` value depends on the selected DirectPlay session; static analysis proves the predicate and write, **not** that this branch executes in a particular run.

The `0x9c53` DirectPlay command path and `0x68` Game → Start command path are distinct message-map entries. Do not assume one necessarily precedes the other. To prove the full runtime sequence, observe the selected session's `dwUser3`, the store at `0x430e83`, the `0x48c0a0` event, and then the `0x442c10` → `0x42e220` → `0x442a50` call chain. The `RECOIL_INJECT_COMMAND=0x68` harness only injects the genuine Game → Start command; it does not synthesize a DirectPlay session or force `dwUser3`.


### Resolved manager+0xc4 object identity and initial value

The app constructor at `0x0042dfa0` initializes two distinct embedded subobjects:
- app `this+0x1a0` (absolute `0x004f3e48` for global app `0x004f3ca8`) gets vtable `0x004d0b18`.
- app `this+0x220` (absolute `0x004f3ec8`) gets vtable `0x004d0aa0`.

During `InitInstance`, `0x0042e5fc` sets `[this+0xc4] = this+0x1a0` (for the global app, `0x004f3e48`). This is the initial manager callback object. Later, the `0x00430e83` conditional store can switch `[this+0xc4]` to the other embedded subobject `0x004f3ec8` when the selected DirectPlay session's `DPSESSIONDESC2.dwUser3 > 0xff`. This is a polymorphic object pointer switch, not a pointer-to-pointer.

Consequently, the `0x00442c10` → `0x0042e220` → `0x00442a50` chain is statically proven, and its argument is dynamic: normally the initialized `+0x1a0` subobject unless the DirectPlay session predicate selects the `+0x220` subobject. Do not report that `0x4f3ec8` is the unconditional value; only the conditional write is proven. Runtime observation is still required to establish which vtable/object reaches `0x442a50` in a given run.


The first helper inside `0x00442a50` is `0x004a12c0`; it stores the selected subobject pointer (received in ECX) in global `0x0056b2a8` and initializes the associated screen/runtime state. This confirms that the `+0xc4` value is not merely checked: it selects the object/context used by the screen initialization path. The pointer remains either the initial `app+0x1a0` subobject or the conditional `app+0x220` subobject until a runtime trace proves which one is active.


### Correction — selected screen context is consumed by multiple initializers

The earlier wording that called `0x004a12c0` the *first* helper in `0x00442a50` was imprecise. The function first calls `0x0048c7d0`, `0x0048cc70`, and `0x00475c40`, then performs diagnostic `printf` calls through IAT `0x004cc4dc`. It later calls `0x004a12c0` with the selected subobject pointer; that helper stores it at global `0x0056b2a8`. It also calls `0x00471b50` with the same pointer in ECX and app field `[this+0x6c]` in EDX; `0x00471b50` stores the selected object at global `0x00561cb4` and initializes the associated graphics/screen subsystem. The selected `+0xc4` subobject therefore feeds at least these two global initialization paths.


## DirectInput boundary on the Game → Start path

The `0x00442a50` initializer calls `0x00471b50` with the selected `app+0xc4` subobject. `0x00471b50` calls the `DINPUT.dll!DirectInputCreateA` thunk at `0x004c7498` with four stdcall arguments (`hinst, 0x500, &0x00561cb0, NULL`). On success it stores the selected subobject in `0x00561cb4` and initializes keyboard and mouse devices.

Observed COM calls in the retail path:
- `IDirectInputA::CreateDevice` at vtable `+0x0c` for `GUID_SysKeyboard` (`0x4d2830`) and `GUID_SysMouse` (`0x4d2820`). The method receives `this, GUID, output, outer` (four stack arguments including `this`).
- Keyboard device: `SetCooperativeLevel` (`+0x34`), `SetProperty(DIPROP_BUFFERSIZE)` (`+0x18`), `SetDataFormat` (`+0x2c`), and `Acquire` (`+0x1c`). Its data format at `0x4c73f0` describes 256 bytes/256 objects.
- Mouse device: `QueryInterface` at `0x47021b` requests IID `IDirectInputDevice2A` (GUID bytes at `0x4d2740`), then uses `SetDataFormat` with the 16-byte/7-object format at `0x4c7480`, `SetCooperativeLevel`, and `SetProperty(DIPROP_BUFFERSIZE)`. The poll path calls `IDirectInputDevice2A::Poll` at vtable `+0x64` and `GetDeviceState` at `+0x24`.

The runtime now has a minimal synthetic DirectInput provider for exactly this observed keyboard/mouse path. It returns successful setup calls, zeroes device-state buffers, and reports zero buffered events. It does not forward host input or claim general DirectInput support. This removes the previously explicit `DirectInputCreateA` fail-closed boundary, but the next retail trace is still required to identify any subsequent missing provider or runtime behavior. Enable `RECOIL_DINPUT_TRACE=1` for provider-side object creation logs.


The optional joystick path is also mapped: `0x00471e40` calls `IDirectInputA::EnumDevices` at vtable `+0x10` for device type `4` with callback `0x00471f60`. The current headless provider returns success without invoking the callback, so the joystick-present flag remains false. `0x00471b50` stores keyboard, mouse, and joystick initialization flags separately and continues after these optional device results; only failure of `DirectInputCreateA` itself takes its immediate error return. This makes no-joystick behavior an intentional supported headless case, not an initialization failure.


### Static completion shape of the 0x00442a50 initializer

The function `0x00442a50` performs a sequence of startup helpers, including `0x0048c7d0`, `0x0048cc70`, `0x00475c40`, `0x004a12c0`, `0x004b1090`, `0x0046eb20`, `0x00471b50`, `0x004a5670`, and `0x004a59a0`, then returns `1`. It logs several helper results through the retail `printf` IAT, but does not branch away based on the DirectInput helper's returned status. The interpreter previously stopped because the DirectInput provider itself raised a dispatch error, not because the retail caller immediately rejected a failed optional keyboard/mouse/joystick setup.

The remaining helpers are not all fully reverse-engineered. `0x004a5670` uses the imported CRT/file/environment surface (including `GetTempPathA`, `freopen`, `fprintf`, `fflush`, `GetLogicalDriveStringsA`, `GetDriveTypeA`, and `_stat`), which currently has explicit runtime providers. `0x004b1090` initializes several globals and conditionally calls the timer-manager wrapper `0x004bffe0` only if global `0x004e42ec` is nonzero; that condition's runtime value is not established statically. `0x00470670` is also conditional on `[0x0056bbe8] == 2` and is not part of the unconditional path. Static call mapping is not proof the function has executed; the next probe must confirm the actual return from `0x00442a50` and identify the first subsequent runtime stop.


Timer-wrapper note: `0x004b1090` does reach `0x004bffe0` because the `0x004e42ec` guard is nonzero in the image. However, `0x004bffe0` immediately returns when global `0x0056bf70` is null; the retail executable has no code references that write `0x0056bf70` (only reads in the wrapper family). Thus the timer registration is likely skipped in the current guest unless another module/runtime component initializes that global. Keep this as static evidence, not a runtime observation.


## Experimental Level 1 route — 2026-12-25

A separate opt-in local campaign was added at `runtime/tools/recoil_level1_experiment.fish`. It is intentionally separate from the non-injected default main-menu campaign.

### Exact guest command sequence

The experiment configures the existing host-side message-queue harness with:

```text
RECOIL_INJECT_COMMAND_SEQUENCE=0x68,0x9c55@0x004f3e70
```

This posts two real guest `WM_COMMAND` messages through the registered top-level window procedure:

1. `0x0068`: retail Game → Start, handler `0x00430740`.
2. `0x9c55`: retail Campaigns → C1: Island Storm, handler `0x00431270`, held until screen object `0x004f3e70` is the active top screen and the manager queue is drained.

The command IDs and handlers are sourced from the decoded retail `MYMENU` resource and MFC message map above. The second command is explicitly gated on the single-player screen candidate, preventing it from being delivered before that retail transition has completed.

The campaign does not call the handlers directly, write manager globals, fake AVI success, or synthesize a game-screen object. It uses the existing guest message queue and WndProc dispatch path. It also passes the guest executable path as `C:\Recoil\Recoil.exe`, so resource-relative file lookups have a consistent guest identity.

### What it is intended to exercise

The route should exercise the retail chain:

`WM_COMMAND 0x68` → single-player Start handler → initial/single-player screen transition → `WM_COMMAND 0x9c55` → C1 campaign state update → campaign screen acceptance → campaign animation/update gate → game-screen event → game-screen acceptance and campaign resource initialization.

The campaign runs with EIP, MFC, screen-manager and AVI traces enabled and writes a framebuffer plus a timestamped evidence directory. It runs the runtime test suite and release build first, and refuses to launch the probe if either fails.

### Evidence and limitations

This is an experimental route driver, not an implemented interactive menu and not proof of playable Level 1. The harness supplies deterministic menu commands; it does not yet provide live mouse/keyboard input. The campaign screen may depend on animation timing, FMV resources, DirectInput/audio services, campaign files, or further unimplemented guest APIs. Existing AVI handling remains fail-closed and must not be changed to report fake playback success.

A successful run must be evaluated from the actual trace and framebuffer. In particular, distinguish:
- both `INJECT_WM_COMMAND` records and their exact HWNDs;
- `SINGLE_PLAYER_START_COMMAND_ENTER` and `CAMPAIGN_MENU_COMMAND_ENTER`;
- acceptance of `0x004f3e70` and `0x004f3e80`;
- campaign selector `1` and the selected ZBD-files flag;
- `GAME_SCREEN_EVENT_ENQUEUE` and `GAME_SCREEN_ACCEPT_CALLBACK_ENTER`;
- resource/file opens and any stop/fault after game-screen acceptance;
- visible mission rendering and continued guest execution.

Do not call the result Level 1 gameplay unless the actual mission scene is visible and the guest can advance/update it. The first useful runtime result may instead identify the next missing API or resource.

Run with:

```fish
cd ~/Desktop/HW/reco-recomp
git pull --ff-only origin runtime/v0-bootstrap
fish runtime/tools/recoil_level1_experiment.fish
```

Upload the entire `~/recoil-level1-experiment-<timestamp>/` directory, including `04-level1-probe.log`, `05-level1-analysis.txt`, and `recoil-frame.ppm`. No CI is invoked. Keep all work on `runtime/v0-bootstrap`; every commit message ends in `[skip ci]`.


### Experiment diagnostics expanded

The Level 1 script now also enables:
- `RECOIL_DINPUT_TRACE=1` to record DirectInput creation and device acquisition paths.
- `RECOIL_MENU_TRACE=1` and `RECOIL_WINDOW_TRACE=1` to capture the real guest menu/window setup and help diagnose WM_COMMAND target selection.
- Informational preflight checks for `fmv.zrd`, the two known intro AVI files, `zbd/image.zbd`, and Mission 1's `gamez.zbd` / `zrdr.zbd`. Missing files are reported but do not abort the run, because install layouts and optional video content can vary.

These diagnostics do not make DirectInput interactive: the current provider still returns neutral/empty device state and does not yet forward physical host input. The purpose of this run is to determine whether the guest reaches device creation/acquisition and whether input is actually required before the game-screen/mission transition. Do not mistake successful DirectInput object creation for working controls.


The experiment's preflight gate now runs `cargo fmt --check` and `cargo test --all-targets` before the release build. A formatting or test failure aborts the retail probe, keeping the evidence bundle tied to a validated source tree.


## USER32 SetCursorPos provider — 2026-12-25

The retail boot probe stopped at guest EIP `0x00470051` on the unresolved import
`USER32.dll!SetCursorPos`. The runtime now registers this import as a two-argument
stdcall provider. It stores the requested screen-coordinate pair in synthetic
runtime cursor state and returns Win32 TRUE. `GetCursorPos` reads the same state,
so the two APIs are internally consistent; the initial headless cursor position
is (0, 0). This is a deterministic headless cursor model, not host-pointer
integration or physical mouse input.

A regression test covers provider registration, the TRUE return, and round-trip
coordinates through `GetCursorPos`. Source changes are committed on
`runtime/v0-bootstrap`; local formatting, tests, release build, and retail probe
still need to be run by the developer. The next probe should confirm that the
guest passes the former `SetCursorPos` boundary and record the next actual stop.
