## Latest crash and next repair loop — 2026-12-25

User's latest retail experiment evidence directory:
`/home/jaspreets/recoil-level1-experiment-20261225-180233`.

The probe advanced beyond the earlier `GetTickCount` stop and reached 674,575
instructions, then exited with status 1:
`guest address 0x000d90de is below image base`.
Final registers in the supplied output: EIP `0x000d90de`, EAX
`0x7fffeca8`, ESP `0x7fffec54`, EBP `0x7fffecb4`.

The last API activity included `UnregisterClassA`, `InterlockedDecrement`,
critical-section and TLS operations. This suggests a possible cleanup path but
does not prove normal MFC teardown. The run does not prove gameplay or a
rendered Level 1 scene.

### Required next repair

The supplied log does not identify the control-transfer instruction that
generated `0x000d90de`. Add bounded control-transfer provenance to the CPU
interpreter before changing guest mappings or synthesizing a target:
previous EIP, instruction bytes, transfer kind, target, pre/post ESP, bounded
stack snapshot and key registers. Capture only on rejected/out-of-range control
flow. If available, correlate with the most recent synthetic provider return.

Then repair the actual source of the invalid target and add a regression test.
Do not map low addresses executable or blindly skip the fault. Keep unresolved
import ABI/stack cleanup fail-closed.

### Handoff

The canonical next-chat instructions were updated in commit
`086e33887461dd6a3104873c7bc6f0ed3f6860fa`. That update records the observed
failure, what remains unknown, the diagnostic implementation task, validation
requirements, and the repeat-until-fatal-changes workflow.

This handoff append itself does not claim any source repair or post-change
validation. No new CPU source change has yet been committed for this crash.


## Fatal guest-fetch provenance instrumentation — 2026-12-25

Implemented on `work/discovery-shadow` in commit
`83bfa8f82f2789847f2062df0d20af18a83ffd32`.

The CPU now remembers the start EIP of the most recently completed guest
instruction. If an instruction step fails without a pending architectural guest
fault and `RECOIL_DISCOVERY_MODE` is enabled, it emits a bounded
`DISCOVERY_FATAL_CONTROL_FLOW` diagnostic containing:
- rejected/current EIP;
- previous completed instruction EIP;
- up to 15 bytes from the previous executable instruction location (or
  `unavailable` if the range cannot be read);
- EAX, ECX, EDX, EBP and ESP;
- the original fatal error.

A regression test executes a relative JMP to an address below the image base,
checks that the branch commits, then checks that the next fetch fails closed
while preserving the predecessor EIP. No low memory is mapped and no invalid
target is skipped.

This is a first diagnostic slice, not a root-cause repair yet. It identifies
the immediately preceding instruction but does not yet classify RET versus
indirect CALL/JMP, capture stack words, or establish whether a prior synthetic
provider return caused the corruption. Those are follow-up enhancements if the
new retail trace needs them.

Validation has not yet been run after this source change. Run formatting,
the focused regression test, full runtime tests, and a release build with
`--features discovery-dispatch`. Then rerun the retail experiment and inspect
`DISCOVERY_FATAL_CONTROL_FLOW` before deciding on the underlying fix.


## Architectural fault and exception-delivery provenance — 2026-12-25

The next diagnostic gap is now covered in the CPU on this branch.

Commit `a61b9f86b7225023a57c7f2ca3937f0761e1abb7` extends discovery diagnostics across both `step_inner()` failure paths:

- Ordinary fatal interpreter/fetch errors retain `DISCOVERY_FATAL_CONTROL_FLOW` and now include a bounded stack snapshot.
- Architectural faults emit `DISCOVERY_GUEST_FAULT` before delivery, recording the original fault class/vector/error code, faulting EIP, previous completed instruction EIP and bytes, key registers, and stack words.
- Each failed delivery attempt emits a separate `DISCOVERY_EXCEPTION_DELIVERY_FAILURE`, retaining the original fault and EIP while identifying the attempted vector, any second fault, and delivery error.
- Stack capture is read-only and best-effort. It samples four dwords below ESP and four from ESP onward through checked `GuestMemory::read_u32`; unmapped words and address overflow are recorded rather than mapped or faulted in.

Regression coverage was added in commits:
- `470a0ee9883a1c9d5091a59abb4876906ea8a13a` — bounded stack snapshot and failed exception-delivery path.
- `78d029d965edbf5d12464c3e7ff0d25d4d48cac5` — correct the stack-overflow fixture.

The failed-delivery test uses UD2 with the default empty IDT and expects the existing #UD → delivery #GP → #DF → triple-fault failure sequence. It does not relax exception delivery or fabricate a target. The stack snapshot test checks a known stack word and overflow handling.

**Validation is pending.** These commits were authored through the GitHub repository interface; no local Cargo output is available here. Do not claim formatting, focused tests, full tests, release build, or retail probe passed until fresh local logs are supplied.

### Required next evidence

The archive `20261225-180233` is still required to correlate the new records with the actual retail failure. Preserve the complete `04-level1-probe.log`, `recoil-frame.ppm`, and all companion trace files. The address `0x000d90de` remains unexplained; do not map it, skip it, or synthesize a return target. First determine whether the new trace shows a RET, indirect transfer, exception delivery failure, or a corrupted stack value.


## DeepSeek retail Level 1 investigation — 2026-12-25

### Evidence and result

DeepSeek ran `runtime/tools/recoil_level1_experiment.fish`; evidence directory:
`/home/jaspreets/recoil-level1-experiment-20261225-190011`.

The probe reached 25,915,349 guest instructions and stopped with exit status 1:
`EIP=0x000d90de`, `ESP=0x7fffec38`, `EBP=0x7fffec98`,
`guest address 0x000d90de is below image base`.

This is not a Level 1 boot. The framebuffer was not inspected in the supplied session, so no rendered scene is claimed.

### Invalid EIP is an unresolved IAT import during cleanup

The final transfer is `0x004b2d58: ff d6` (`call esi`). ESI is loaded from IAT slot `0x004cc008`, confirmed by parsing the primary executable's IAT as `ADVAPI32.dll!RegCreateKeyExA`. Because that import is not bound, the slot contains raw hint/name RVA `0x000d90de`. The CPU correctly rejects the below-image-base target. Do not map this RVA or synthesize a return.

The call is in `0x004b2bf0`, a registry save routine reached through `0x00407e00` from cleanup `0x0042e930`. The cleanup path follows the video-init error; the registry failure is secondary.

Exact IAT:
- `0x4cc000` GetUserNameA
- `0x4cc004` RegCloseKey
- `0x4cc008` RegCreateKeyExA
- `0x4cc00c` RegOpenKeyExA
- `0x4cc010` RegQueryValueExA
- `0x4cc014` RegSetValueExA

Registry routine ABI observed from disassembly:
- RegOpenKeyExA: opens HKCU/HKLM with access mask `0x20019`.
- RegCreateKeyExA: nine arguments, stdcall; called with desired access `0x20006`, output handle pointer and disposition pointer.
- RegQueryValueExA: six arguments, stdcall; called twice per value (size/data pattern).
- RegSetValueExA: six arguments, stdcall.
- RegCloseKey closes both keys.
- Registry linked-list head at `0x56bcd0`; node fields observed at offsets 0, +8, +0xc, +0x10, +0x14, +0x18.

Existing RegOpenKeyExA reports key-not-found, which drives the create path. Implement real, internally consistent guest registry semantics and output pointers only if these calls remain on the corrected successful path. Do not hide the error with a generic discovery bypass.

### Primary boot blocker: two video initialisations

The runner currently injects `0x68,0x9c55@0x004f3e70`. The trace shows two calls into video initialization:

- `0x68 -> 0x430740 -> 0x42e490 -> 0x442c10 -> 0x42e220 -> 0x42e330 -> 0x4a75f0`.
- `0x9c55 -> 0x431270 -> 0x42e4d0 -> 0x42e490 -> 0x442c10 -> 0x42e220 -> 0x42e330 -> 0x4a75f0`.

The first call sets `ds:0x632154=1`. The second `0x4a75f0` returns `0x5a560001` because that state is already set; retail then displays `Failed to initalize video device.`

The legitimate teardown routine `0x42e430` includes `0x4a7740`, which resets `ds:0x632154`. Do not write that state or call teardown artificially. Establish whether the injected sequence is wrong or whether a legitimate teardown should occur between these screen transitions.

Other callsites to inspect:
- `0x42e4d0`: `0x43087c`, `0x430ee3`, `0x431a6c`, and six campaign handlers `0x431270..0x431310`.
- `0x4a7740`: `0x419a3d`, `0x42e478` (teardown), `0x430d14`, `0x431f38`, `0x443ab8`, `0x4a7690` (error path).

`0x42e4d0` calls `0x42e490), stores arg3 at manager+0x14c, then dispatches `0x4177d0(arg2)` when arg2 != 0, otherwise `0x417770(0x4f0cc0,arg1,arg4)`. Command table at `0x4d0c10` maps `0x68 -> 0x430740`, `0x9c55 -> 0x431270`; other campaign handlers pass arg1 values 1..6.

### DeepSeek source work and validation

The uploaded session snapshot shows work in `runtime/src/dispatch_discovery.rs`:
- DirectDraw surface interface ownership/version tracking.
- IDirectDrawClipper provider, including vtable/refcount and surface SetClipper/GetClipper behavior.
- KERNEL32 GetCurrentDirectoryA provider, resolving the prior current-directory loop.
- The session snapshot showed the file modified with approximately 1,152 additions and 108 deletions; the user reports these changes have since been pushed. Confirm exact commit(s) and clean/dirty state on the branch before changing anything further.

The session reports `cargo fmt --check` and `cargo test --all-targets` at 740 passed / 0 failed as the latest baseline. No tests/build were rerun after the subsequent disassembly/route analysis. Revalidate current HEAD before another retail probe.

The runner reports `AVI_STREAM_OPEN_UNAVAILABLE` for `zipperlogo.avi` and `intro_01.avi`; keep this separate from the double-video-init issue. The session also lists untracked `recoil-boot-logs/20261225-130112.zip` and `recoil-boot-logs/20261225-130112/`; preserve these.

### Immediate work order

1. Verify pushed branch HEAD, upstream, worktree, commits and preserved evidence.
2. Reconstruct initial screen/event state and legitimate command flow. Inspect `0x430770`, `0x430d14`, `0x430ee3`, `0x431f38`, `0x431a6c`; compare call/teardown ordering.
3. Validate a route that invokes video initialization once. Do not reset zVideo state manually, force screen state, or synthesize guest transitions.
4. Add regression tests for the route/lifecycle fix and rerun the exact probe.
5. Implement registry APIs with correct ABI/state only if still reached after the video route is fixed.
6. Inspect framebuffer and prove actual Level 1 rendering/interaction before claiming boot success.

Use `NEXT_CHAT_PROMPT.md` as the concise continuation entry point. Keep all work on `work/discovery-shadow`; never touch `main`, no reset/rebase/force push, no CI before 2027-01-01, and every commit message must end `[skip ci]`.


## DirectDraw framebuffer capture on fatal probe exit — 2026-12-25

### Finding

The 2026-12-25 19:00 experiment did create and operate DirectDraw surfaces before failing. The supplied trace includes:

- \`SetDisplayMode(640, 480, 16)\`.
- Several \`CreateSurface\` calls and surface Lock/Unlock calls.
- Multiple \`IDirectDrawSurface::Blt\` calls (provider method index 5).
- \`MENU_LOAD\`, \`MENU_SET\`, and \`MENU_DRAW\` records for the Recoil window/menu.
- The primary-surface identity and pixel buffer are held in \`crt.ddraw\`.

The missing \`recoil-frame.ppm\` was caused by a probe control-flow bug, not evidence that no surface existed: the boot-probe function matched \`stop_result\` and returned immediately on \`Err(error)\` before reaching its existing DirectDraw state/framebuffer dump. The experiment correctly set \`RECOIL_FRAMEBUFFER_OUT\`, but the fatal \`0x000d90de\` exit bypassed the writer.

The log therefore supports actual guest graphics-surface operations and menu construction/drawing. It does **not** yet prove that the primary surface contains a complete visible menu, that pixels were presented to a host window, or that Level 1 rendered.

### Capture fix

Commit \`55703e19fc25875155e8fd37931e21d9b42c8d4d\` moves stop-result reporting/early error return until after the existing DirectDraw surface diagnostics and primary-surface PPM dump. The guest execution path, DirectDraw implementation, memory permissions, and error result are unchanged. On a fatal guest stop, the probe should now still:
- report DirectDraw mode/surface/primary metadata;
- attempt a checked read of the primary pixel buffer;
- convert the supported surface format to P6 PPM;
- write to \`RECOIL_FRAMEBUFFER_OUT\` (or the existing default path);
- then report and return the original probe error.

This is a capture-order correction, not a rendering fix and not a Level 1 boot milestone. It has **not yet been compiled or run locally**.

### Next validation

From the repository root, use Fish:

\`\`\`fish
git switch work/discovery-shadow
git pull --ff-only origin work/discovery-shadow
git status --short --branch
cargo test --manifest-path runtime/Cargo.toml --all-targets
cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
fish runtime/tools/recoil_level1_experiment.fish
\`\`\`

The experiment runner already exports \`RECOIL_FRAMEBUFFER_OUT="$OUT/recoil-frame.ppm"\`. After the run, inspect the exact new evidence directory printed by the script:

\`\`\`fish
set evidence ~/recoil-level1-experiment-<new-timestamp>
ls -lh $evidence/recoil-frame.ppm
file $evidence/recoil-frame.ppm
xdg-open $evidence/recoil-frame.ppm
grep -nE 'DirectDraw state:|DirectDraw surface|Framebuffer:|Stop:' $evidence/04-level1-probe.log
\`\`\`

Replace the timestamp placeholder with the actual directory name. Preserve the full evidence directory. If the capture reports no primary surface or a read failure, inspect the surface state and guest-memory address; do not fabricate pixels. If the PPM is written, inspect it before claiming a visible menu. The known duplicate-video-initialisation failure and secondary unbound registry IAT call remain unresolved.

### Current status / guardrails

- Current branch: \`work/discovery-shadow\`.
- Source capture-order fix: \`55703e19fc25875155e8fd37931e21d9b42c8d4d\`.
- Validation of that commit: pending; do not claim tests/build/probe passed.
- No source changes to DirectDraw semantics or production \`dispatch.rs\` were made in this capture fix.
- Never touch \`main\`; preserve all untracked evidence; no reset/rebase/force push; no CI before 2027-01-01; every commit message ends \`[skip ci]\`.


## Retail command/video lifecycle disassembly audit — 2026-12-25

### Source inspected

Inspected the uploaded retail executable directly (SHA-256
`22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`)
with PE32/i386 disassembly. No executable bytes were modified.

The common screen-manager route is confirmed:

- `0x42e4d0` calls `0x42e490` unconditionally before dispatching through
  `0x4177d0` (when arg2 is nonzero) or `0x417770` (when arg2 is zero).
- `0x42e490` calls `0x442c10`, then `0x417640`.
- `0x442c10` invokes a virtual method at vtable offset `+0xac`. On success
  it marks manager fields at `+0xd0/+0xd4` and calls `0x443160`; on failure
  it takes the alternate virtual-method path. This is a real manager lifecycle
  transition, not a direct call to the video API by the command wrapper.
- `0x4a75f0` checks global `0x632154`. If already nonzero it returns
  `0x5a560001`. Otherwise it performs the video-device setup and sets
  `0x632154=1`. `0x4a7740` is the corresponding teardown: if the flag is
  set, it clears it and calls the video shutdown import.

### The two observed retail entry routes

- The first observed route reaches `0x42e4d0` from `0x430ee3`. The caller
  at `0x430d80` has already performed substantial screen/menu setup and
  passes four stack arguments to the common manager function.
- The second route is the campaign command handler at `0x431270`, reached
  from command `0x9c55`. It loads the campaign object's field at `+0x1d8`,
  sets `ECX=0x004f3ca8`, pushes `1,0,1,field` (right-to-left ABI order),
  and calls `0x42e4d0`. The adjacent handlers `0x431290..0x431310`
  dispatch campaign choices 2 through 6 through the same common function.
- The campaign handler's call is therefore not a random duplicate API call:
  it is a second legitimate retail screen-manager route. The unresolved
  question is why the manager's video ownership/lifecycle is still active when
  this second route reaches `0x4a75f0`.

### Important correction / do not overfit

The disassembly confirms the two callsites and the one-bit video lifecycle
guard, but it does **not** establish that the injection timing alone is wrong,
nor that `0x42e430` should be called between these screens. The teardown
routine is only valid when the owning screen/manager is actually leaving the
video-backed lifecycle. Do not insert a synthetic teardown, clear
`0x632154`, or suppress the second `0x4a75f0` call.

### Next implementation-grade evidence

Add narrowly scoped trace points (or extract existing trace records) for both
calls to `0x42e4d0` and their nested manager transitions, recording:

- caller return EIP and all four stack arguments at `0x42e4d0`;
- manager object and the active/pending screen state before and after
  `0x42e490` / `0x442c10`;
- the virtual method target at vtable offset `+0xac` and its return value;
- entry/exit of the real teardown route `0x42e430` and whether it is reached
  between the two command routes;
- `0x632154` immediately before and after each `0x4a75f0` call.

Use this to determine whether the first manager transition should complete
through a retail teardown, whether the injected second command is being sent
before a required callback, or whether the guest's manager/vtable state is
wrong. Keep the message-queue audit separate: the current probe's command
gating checks active screen object and an empty pending-event queue, but that
alone does not prove all screen initialization callbacks have completed.

No source behaviour was changed in this audit. The previous framebuffer
capture-order fix remains unvalidated locally. Preserve all probe evidence and
the existing branch/CI guardrails.


## Bounded lifecycle instrumentation added — 2026-12-25

Added observational-only trace records in `runtime/src/cpu.rs` at the retail
manager/video lifecycle boundaries identified by the binary audit:

- `RETAIL_SCREEN_MANAGER_CALL`: caller return EIP, manager pointer, all four
  stack arguments, active screen index, pending-event state, and video-active
  flag at `0x42e4d0`.
- `RETAIL_SCREEN_MANAGER_AFTER_COMMON`: state after the common
  `0x42e490` call.
- `RETAIL_SCREEN_MANAGER_VCALL` / `_RETURN`: manager vtable, target at
  slot `+0xac`, argument, and return value around `0x442c10`.
- `RETAIL_VIDEO_INIT_ENTER` / `_STATE`: arguments, owner, and lifecycle
  flag around `0x4a75f0`.
- `RETAIL_VIDEO_TEARDOWN_ENTER` / `_STATE`: caller, owner, and lifecycle
  flag around `0x4a7740`.

The records use checked guest reads through the existing diagnostic read
helper. They do not write guest state, alter dispatch, skip calls, or change
video lifecycle behaviour.

Commit: `091193211026338699aac5b286d7091bead25f07`
(`debug: trace retail screen and video lifecycle [skip ci]`).

**Validation is pending.** Run formatting policy check, focused tests, the
full test suite and release build before another retail probe. The probe should
then preserve the full output and framebuffer. Inspect the new trace records
to identify whether the first screen route reaches a legitimate teardown or
whether the second command is dispatched while the first screen still owns
the video device. Do not treat the added logs as evidence of a lifecycle fix.

## Fast experimental launch script — 2026-12-25

Added `runtime/tools/recoil_launch.fish` for the user's requested
"build and launch, don't run tests first" workflow. It refuses to run outside
`work/discovery-shadow`, checks the retail executable and MFC/CRT DLL paths,
builds the isolated `discovery-dispatch` release target, then runs the existing
retail command-sequence probe with the lifecycle traces and framebuffer output
enabled. It writes preflight, build, probe, and framebuffer evidence under
`~/recoil-launch-<timestamp>/`.

This script deliberately skips `cargo test` and formatting checks, as requested.
It does **not** skip compilation. It does not modify the retail executable,
does not launch via Wine, and does not claim playable gameplay. Use:

```fish
cd ~/Desktop/HW/reco-recomp
fish runtime/tools/recoil_launch.fish
```

Commit: `2abef5b4acdccc3d6770a959ce2e368cd22ce5d6`.


## Fast launch evidence review — 2026-12-25 19:42 IST

Evidence archive supplied by the user: `recoil-launch-20261225-194240.tar.gz`.

### Run identity and command status

- Branch: `work/discovery-shadow`.
- HEAD at run: `b3fb5452c088a65b6c271984cbec6bec8bfcb65d`; preflight says the branch was synced with `origin/work/discovery-shadow`.
- Tracked worktree was clean. Existing untracked `recoil-boot-logs/` archives/directories were present and preserved.
- Retail executable SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
- MFC42.DLL SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- MSVCRT.DLL SHA-256: `e390b0529fb9ee1214bb68302a4658b578134d92ab76bc5eb48f3badd843d210`.
- Release build exit status: **0**.
- Probe exit status: **1**.
- Guest instructions executed: **25,915,354**.
- Final fatal EIP: `0x000d90de`; previous instruction: `0x004b2d58: ff d6` (`call esi`).
- Final DirectDraw report: mode 640x480x16, `surfaces=0`, `primary=0x0`; no primary framebuffer was captured.

### New lifecycle observations

The trace contains two `RETAIL_VIDEO_INIT_ENTER` records and two manager virtual-call return records. The first video-init path reaches DirectDraw setup calls, including `SetCooperativeLevel`, `SetDisplayMode(640,480,16)`, multiple `CreateSurface` calls, surface methods, and clipper operations. The first manager virtual-call return reports `eax=1`, `screen_index=0xffffffff`, `pending=0`, `video_active=1`.

A later manager transition attempts video initialisation again while `video_active=1`. Retail displays `Failed to initalize video device.`; the manager virtual-call return then reports `eax=0`. The trace subsequently reaches the real teardown routine from caller `0x004f3ca8`, which clears `video_active` from 1 to 0. DirectDraw release/cleanup follows.

The later manager-call diagnostic reports `caller=0x00000001`, which is not a credible return address. Treat this field as an instrumentation/stack-observation limitation; do not infer the true caller from it. Also, `RETAIL_VIDEO_INIT_STATE` is sampled at an early point inside the retail routine (after `ShowCursor` and before later DirectDraw setup calls), not at the complete function return.

### Interpretation

This confirms that the duplicate video-init guard is still reached and the second initialisation attempt fails. It also proves the first attempt proceeded into DirectDraw setup and that retail later performed its own teardown. It does **not** establish that a usable primary surface survived the first attempt, that the screen-manager route was correct, or that a menu/mission was rendered. No Level 1 boot or gameplay milestone is established.

The terminal `0x000d90de` failure remains the unresolved `ADVAPI32.dll!RegCreateKeyExA` IAT path previously identified at slot `0x004cc008`. The final `call esi` is still rejected correctly; do not map the hint/name RVA, synthesize a return target, or add a zero-return bypass.

### Next work order

1. Audit the first DirectDraw initialisation at `0x004a75f0` from its actual call/return path. Determine why the retail manager later retries while the lifecycle flag remains active and why final DirectDraw state has no surfaces.
2. Inspect the full DirectDraw provider trace around each `CreateSurface`, surface interface acquisition/release, and cleanup. Correlate HRESULTs/output pointers and ownership; do not assume provider calls succeeded merely because they were logged.
3. Fix the misleading manager caller capture if the trace point is reading the wrong stack location; keep tracing observational and add a focused diagnostic regression if practical.
4. Reconstruct the legitimate screen transition/teardown order from retail callsites and live trace. Do not force teardown or clear `0x632154`.
5. Only after the video path is understood, implement the correctly typed registry APIs if still reached. Preserve Win32 ABI, output-pointer, handle, and state semantics.
6. Add focused regression tests, update this handoff, then validate the release build and repeat the exact probe. Inspect any PPM before claiming visible output.

### Validation and guardrails

The archive proves the release build passed and the probe ran; it does not provide post-run Cargo tests or formatting results. No new source fix is validated by this archive. Preserve the user's existing untracked evidence. Continue only on `work/discovery-shadow`; never touch `main`; no reset/rebase/force push; no CI before 2027-01-01; all commit messages end in `[skip ci]`.

## Strict Game → Start reaches the retail main menu

The previous two-command probe delivered `0x9c55` after retail had removed the
Campaigns menu and initialized video through Game → Start. The ensuing video
failure triggered normal teardown before the unbound `RegCreateKeyExA` call.
The launcher now sends only `0x68` by default and disables discovery bypasses.

MFC calls `USER32!wsprintfA` at `0x5f409d12` with `Afx:%x:%x`.
The discovery provider uses two fixed cdecl arguments and reads the remaining
arguments from the guest stack. Retail registered `afx:400000:83` after this
change. The lifecycle traces now read arguments from the correct stack offsets
at entry and before the relevant call instructions.

Strict evidence is in `/tmp/recoil-start-strict-3` and
`/tmp/recoil-start-render-1`. The 36M and 100M runs both captured the
640×480 retail main menu with 95,946 non-black pixels. Retail pushed screen
`0x004edc58`, its callback `0x00415220` returned 1, and the captured menu
offers New Game. Both runs stopped at their instruction budgets. The AVI
stream provider still reports unavailable and the retail intro advances.

An experimental client click at (355, 105) sent ordinary mouse move, down,
and up messages to the retail window after the main menu became active. All
three reached its MFC WndProc. The 45M run retained the same menu and pixel
count. Evidence is in `/tmp/recoil-start-click-1`. Check the retail menu's
DirectInput polling and coordinate handling before implementing input replay.

## New Game and first Mission 1 asset open

The retail mouse poll at `0x00470419` requests the 16-byte DirectInput mouse
state. Relative movement and left-button transitions through that provider
select New Game on screen `0x004edc58`. The next screen is `0x004f32c8`.
Its initial render hit `DDBLT_KEYSRC` at `0x004a6b0a`. The software blit now
preserves destination pixels when the source pixel matches its configured
color key. The follow-up capture shows the New Game name and difficulty
controls in `/tmp/recoil-di-keyblt-1/recoil-frame.ppm`.

Reproduce the Start selection with the local retail installation.

```fish
env RECOIL_REPLAY_KEYS='0x13@0x004f32c8;0x12@0x004f32c8;0x2e@0x004f32c8' \
    RECOIL_REPLAY_MOUSE='27,-124,0@0x004edc58;0,0,1@0x004edc58;0,0,0@0x004edc58;75,248,0@0x004f32c8;0,0,0@0x004f32c8;0,0,1@0x004f32c8;0,0,0@0x004f32c8' \
    RECOIL_FILE_TRACE=1 RECOIL_LAUNCH_STEPS=240000000 \
    fish runtime/tools/recoil_launch.fish
```

Keyboard replay feeds bounded key transitions through the acquired keyboard's
buffered reads. Mouse replay feeds input through its acquired device state.
Both use the current screen and drained queue as readiness checks. Launches
separate writable guest files into each evidence directory by default.

`/tmp/recoil-new-game-start-1` records six keyboard transitions followed by the
Start click and a successful open of retail `zbd\m1\zrdr.zbd`. This 48M
instruction run ended at `0x0048e4ea` with a black primary framebuffer.
The release build and six focused test instances passed. Mission rendering
and gameplay still need verification.

