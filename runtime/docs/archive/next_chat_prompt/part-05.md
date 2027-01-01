### Shadow validation wiring update — 2026-12-25

The isolated `dispatch_discovery.rs` is now included in `runtime/src/main.rs` under
`#[cfg(test)]` with an explicit path. This means Cargo test builds compile the
shadow module and can run its tests, while normal/release builds do not include it.
No production dispatch routing has changed.

New commits:
- `52650f6919fa14c2ef323d90c454d4ce39d865e3` — test-only module wiring.
- `505b8427b25e16c124c20a62d6e944e4064682c7` — validation handoff update.

Run on `work/discovery-shadow`:
```fish
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall
cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::message_box_ex_a_has_five_argument_stdcall_registration
cargo test --manifest-path runtime/Cargo.toml dispatch_discovery::tests::bootstrap_provider_registries_have_disjoint_addresses
cargo test --manifest-path runtime/Cargo.toml
```

These commands have not been run by the assistant. If compilation fails, fix only
the shadow module/test wiring on this branch. Do not port the experimental code
to `runtime/v0-bootstrap` until all checks pass and the user approves.
See `runtime/discovery/SHADOW_HANDOFF.md`.


### Validation repair update — 2026-12-25

User's first shadow validation found formatting diffs and one focused test failure:
`get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall` passed a
zero return address, which correctly triggers `InvalidReturnAddress`. The test
now uses a non-zero synthetic return address and the reported formatting regions
were corrected.

Repair commits:
- `60eb5b3592c83876c743efe7847b42bb49f0b4a0` — fix test frame and format tests.
- `7b7525d342cc1363db2b5296cefa312801de0ee6` — format clock provider.
- `b7930dee6c075be3b2f4e21dd895e604d19dd54e` — record evidence and boundary.

Important: latest retail probe stopped at `USER32!MessageBoxExA` with
`ProviderNotRegistered`. The shadow dispatch module is compiled only under
`#[cfg(test)]`; it cannot fix the production probe. Keep production branch
untouched until shadow tests pass and the provider behavior/ABI is reviewed.


### Additional known startup-loop gaps implemented on shadow — 2026-12-25

Following the user's request to implement the remaining concrete gaps already
identified in the earlier message-loop audit, `work/discovery-shadow` now has:
- `GetMessageA` returns zero when it removes `WM_QUIT`, while still writing the
  MSG structure. Ordinary messages and `PeekMessageA` retain nonzero success.
- `TranslateMessage` translates a conservative ASCII-compatible subset of
  `WM_KEYDOWN`/`WM_SYSKEYDOWN` to queued `WM_CHAR` messages instead of always
  returning zero. Unsupported keys and messages remain untranslated.
- New tests cover WM_QUIT return/removal and WM_CHAR queueing.
- Corrected the rustfmt layout for the GetTickCount/timeGetTime shared clock arm.

Commits:
- `5bd5334ed3edca82980c1a60d28730e00c5903af`
- `6aed6c389becc3ada60b6ab6ef08bed699d3a47b`
- `12ba540d6b2dc6a1d6f6a628e3da8d029a370ef3`
- `f898b36b0fb62203202be962d0d84e57736b0503` — handoff update.

Important remaining architectural/evidence boundaries:
- Blocking GetMessage/WaitMessage requires a persistent runtime session plus a
  host event source/wakeup contract; do not fake messages or busy-loop.
- Real DirectInput state requires a host input backend/lifecycle bridge.
- Direct3D/D3D6/GPU backend is absent, but the retail trace has not yet proven
  that this game path calls Direct3D. Trace actual graphics calls before designing
  an API surface.
- DirectDraw colour-key/ROP/flag gaps remain evidence-driven tasks; do not accept
  unknown flags blindly.
- Production MessageBoxExA integration remains separate; shadow module is test-only.

Validation status: prior user output showed 90 shadow tests and 729 full tests
passing, but rustfmt failed. The new changes above have not yet been locally
validated. Run rustfmt check, focused `dispatch_discovery::tests::get_message_returns_zero_for_wm_quit_and_removes_the_record`,
focused `dispatch_discovery::tests::translate_message_posts_ascii_wm_char_for_keydown`,
the discovery test group, then the full runtime suite. Review any failure before
the next retail probe. Keep production `runtime/v0-bootstrap` unchanged.


### Production provider port on shadow branch — 2026-12-25

The previous release-path audit found that `dispatch_discovery.rs` was test-only
and that the retail executable still used `dispatch.rs`. The first two proven
provider gaps have now been ported into production `runtime/src/dispatch.rs`
on `work/discovery-shadow` (not into `runtime/v0-bootstrap`):

- `KERNEL32!GetTickCount`: zero-argument stdcall at `0x7ffe_0f38`, uses the
  existing monotonic `CrtState.time_origin`.
- `USER32!MessageBoxExA`: five-argument stdcall at `0x7ffe_0430`, reads
  guest caption/text and returns IDOK like the existing diagnostic MessageBoxA.
  No host dialog is displayed.
- Added production-dispatch tests for GetTickCount monotonicity/ABI and
  MessageBoxExA five-argument stdcall registration.
- Both provider addresses are included in the existing production registry
  disjoint-address test.

Commit: `29a2f334a78dce1f8c64f101b00624925a690db7`.
Handoff update: `3e5300f365c9edc7c400d26cf0dd8f2888c81e07`.

This is now a real release-path provider change when building
`work/discovery-shadow`. It is not merged into `runtime/v0-bootstrap`.
Validation has not yet been run after the port. Run:
```fish
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall
cargo test --manifest-path runtime/Cargo.toml message_box_ex_a_has_five_argument_stdcall_registration
cargo test --manifest-path runtime/Cargo.toml bootstrap_provider_registries_have_disjoint_addresses
cargo test --manifest-path runtime/Cargo.toml
cargo build --manifest-path runtime/Cargo.toml --release
```
Only after those pass should the user run `fish runtime/tools/recoil_level1_experiment.fish`
to verify the retail process advances beyond the earlier MessageBoxExA provider
failure. The probe's discovery bypass inventory remains diagnostic; do not
confuse bypassed imports with implemented providers.


### First opt-in retail trial wiring — 2026-12-25

The discovery dispatcher is now selectable in a normal release build on
`work/discovery-shadow`:

```fish
cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
```

Mechanism:
- Added Cargo feature `discovery-dispatch`, disabled by default.
- In `main.rs`, default builds bind `dispatch` to `dispatch.rs`; feature
  builds bind `dispatch` to `dispatch_discovery.rs`.
- This compile-time module alias preserves the existing CPU's `super::dispatch`
  integration surface.
- The retail experiment script now requires branch `work/discovery-shadow` and
  builds/runs with `--features discovery-dispatch`.
- `RECOIL_DISCOVERY_MODE=1` remains the separate CPU unresolved-import bypass;
  it does not select the dispatcher.

Commits:
- `c4df4c6d` feature declaration.
- `4a67d6db` feature-selected dispatch module.
- `83bd430e` retail experiment script.
- `3e41ea8f` shadow handoff.

Run the experiment script from the shadow branch:
```fish
git switch work/discovery-shadow
git pull --ff-only origin work/discovery-shadow
fish runtime/tools/recoil_level1_experiment.fish
```

The script now does fmt, tests, release build with the discovery feature, then
runs the retail probe with that same feature plus the CPU discovery bypass.
Validation of this new wiring is pending. Preserve existing evidence directories.
No main branch, no force push, no CI. Do not claim the retail executable used
the shadow dispatcher until the probe log's preflight/build metadata and
execution evidence confirm it.


### Permissive provider-error continuation — 2026-12-25

The discovery CPU now has an opt-in "keep going" mode, enabled by the
experiment script:

- `RECOIL_DISCOVERY_MODE=1` — bypass imports registered as the synthetic
  zero-argument cdecl `UnimplementedTrap`, returning EAX=0 and logging identity,
  EIP, and up to eight raw stack dwords for later ABI investigation.
- `RECOIL_DISCOVERY_CONTINUE_ON_PROVIDER_ERROR=1` — when a registered provider
  returns `DispatchError`, log `DISCOVERY_PROVIDER_ERROR_BYPASS`, synthesize
  EAX=0, and continue using that provider's declared stack-cleanup convention.
- With continuation disabled, provider errors remain fatal as before.
- CPU instruction faults, invalid guest memory/control flow and other fatal
  emulator errors remain fatal. The script still has 100M instruction and 45m
  wall-time caps to prevent an infinite guest loop.

This is deliberately permissive and speculative. It can return semantically
wrong values and corrupt guest state later; logs preserve each original provider
error. It does not invent argument counts or calling conventions for unresolved
imports.

Commits:
- `cab145be` — CPU provider-error continuation and unresolved stack snapshot.
- `57fbb675` — experiment enables continuation and reports both bypass types.
- `7186cc24` — handoff update.

Next: pull `work/discovery-shadow` and run
`fish runtime/tools/recoil_level1_experiment.fish`. The script performs fmt,
tests, release build with `discovery-dispatch`, then retail probe with both
discovery variables and API tracing. Check final `PROBE_EXIT_STATUS`, first
fatal `Stop:` reason, and all `DISCOVERY_PROVIDER_ERROR_BYPASS` /
`DISCOVERY_BYPASS` records. No validation after these commits has yet been
performed. Preserve existing evidence directories. No merge to
`runtime/v0-bootstrap`, no main, no CI.


## DISCOVERY-SHADOW REPAIR LOOP — 2026-12-25 (latest user run)

Working branch: `work/discovery-shadow`  
Production branch remains isolated: `runtime/v0-bootstrap`  
Do not touch `main`, do not merge the shadow branch yet, do not force-push, and
keep `[skip ci]` at the end of every commit message.

### Latest experiment evidence

User supplied the run output from:
`/home/jaspreets/recoil-level1-experiment-20261225-180233`

- The previous `GetTickCount` stop no longer occurs.
- Guest instruction count reached 674,575.
- The run stopped with exit status 1:
  `guest address 0x000d90de is below image base`.
- Final register snapshot reported EIP `0x000d90de`, EAX `0x7fffeca8`,
  ESP `0x7fffec54`, EBP `0x7fffecb4`.
- Last observed API activity included `UnregisterClassA`,
  `InterlockedDecrement`, critical-section operations and TLS access.
- This may be a teardown path, but that is not established. Do not state that
  MFC teardown is confirmed.
- The probe has not established gameplay or a rendered Level 1 scene.

### Current diagnosis status

The error text establishes that execution attempted to use a guest address below
the mapped image base. The supplied output does **not** identify the instruction
that generated the target. It is not yet known whether the cause is a bad RET,
indirect CALL/JMP, corrupted function pointer, synthetic provider return, or
another control-flow defect.

Do not fix this by mapping low memory as executable, skipping the instruction,
or blindly changing EIP. That would conceal corruption and make later evidence
unreliable.

### Next implementation task: control-transfer provenance

On `work/discovery-shadow`, inspect the exact image-base validation path and
the CPU's near/far RET, indirect CALL and indirect JMP execution paths. Add
bounded diagnostic state that captures:
- previous instruction start EIP;
- decoded instruction bytes (bounded to x86's 15-byte maximum);
- control-transfer kind (RET/CALL/JMP/far transfer/other);
- target EIP and pre/post ESP;
- stack words around ESP (bounded, best-effort reads);
- relevant register values (EAX, ECX, EDX, EBP, ESP);
- if available, the most recent provider call identity and whether its return
  was synthetic.

Emit this provenance only when the next EIP is rejected as below-image or
otherwise outside the executable guest ranges. Keep normal execution overhead
small and logs bounded. Add focused regression tests for the diagnostic
capture and ensure normal invalid-target behaviour remains fail-closed.

Then use the captured evidence to repair the actual source of the invalid
target. Add a regression test for that underlying defect. Do not invent a
calling convention or stack cleanup for unresolved imports.

### Validation and handoff requirements

- Run `cargo fmt --manifest-path runtime/Cargo.toml -- --check`.
- Run `cargo test --manifest-path runtime/Cargo.toml`.
- Build the release runtime with `--features discovery-dispatch`.
- Do not claim tests/build passed unless the actual output is available.
- After the repair, update this file and
  `runtime/discovery/SHADOW_HANDOFF.md` with exact commit IDs, test counts,
  build status, probe evidence and remaining uncertainty.
- Ask the user to run
  `fish runtime/tools/recoil_level1_experiment.fish` and provide the new log.
- Repeat the repair loop until the first fatal failure changes. Preserve all
  existing evidence directories.

### Important distinction

The feature-selected dispatcher and permissive discovery policy are experimental.
They can synthesize zero return values and may drive semantically invalid guest
paths. Record every bypass and correlate it with control-flow provenance. A
later crash after a synthetic return is not automatically a CPU emulator bug;
trace causality before changing the interpreter.


### Fatal guest-fetch provenance instrumentation — 2026-12-25

Latest source change on `work/discovery-shadow`:
- Commit `83bfa8f82f2789847f2062df0d20af18a83ffd32` adds
  `Cpu.last_completed_instruction_eip`.
- On an unhandled instruction-step error, when
  `RECOIL_DISCOVERY_MODE` is set, CPU logs
  `DISCOVERY_FATAL_CONTROL_FLOW` with current EIP, previous completed
  instruction EIP, up to 15 bytes from that instruction, EAX/ECX/EDX/EBP/ESP,
  and original error.
- Regression test
  `records_last_completed_instruction_before_invalid_guest_fetch` executes a
  relative JMP to 0x1000, verifies the previous instruction EIP is retained,
  and verifies the following fetch still fails closed below the image base.
- No low memory mapping, instruction skipping, or EIP repair was added.

Handoff commit: `5a6db552c273ac032393e87a8bc10c8d4d4bea92`.

This is diagnostic provenance, not the underlying crash repair. It does not
yet identify RET versus indirect CALL/JMP or capture stack words/provider
synthetic-return causality. Validation is pending; no test/build success should
be claimed until the user runs it.

Next commands (Fish, from repository root):
```fish
git switch work/discovery-shadow
git pull --ff-only origin work/discovery-shadow
cargo fmt --manifest-path runtime/Cargo.toml -- --check
cargo test --manifest-path runtime/Cargo.toml records_last_completed_instruction_before_invalid_guest_fetch
cargo test --manifest-path runtime/Cargo.toml
cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
```
If all pass, run `fish runtime/tools/recoil_level1_experiment.fish` and inspect
the `DISCOVERY_FATAL_CONTROL_FLOW` line in the new evidence. Use that to
identify the real invalid-target source before changing interpreter semantics.
Keep the production branch isolated; no main, no CI, no destructive cleanup.


## Latest discovery-shadow diagnostic batch — 2026-12-25

Working branch: `work/discovery-shadow`. The latest branch HEAD includes bounded provenance for both ordinary fatal interpreter errors and architectural guest faults.

- `a61b9f86b7225023a57c7f2ca3937f0761e1abb7`: ordinary fatal-control-flow diagnostics now include bounded stack words; architectural faults emit `DISCOVERY_GUEST_FAULT`; failed exception-delivery attempts emit `DISCOVERY_EXCEPTION_DELIVERY_FAILURE` with original-fault context.
- `470a0ee9883a1c9d5091a59abb4876906ea8a13a`: tests for bounded stack snapshots and failed guest exception delivery.
- `78d029d965edbf5d12464c3e7ff0d25d4d48cac5`: corrected the stack-overflow test fixture.
- `runtime/discovery/SHADOW_HANDOFF.md` contains the full implementation notes.

The stack snapshot is read-only and uses checked GuestMemory reads. No guest mapping, control-flow bypass, fabricated return address, or exception-policy relaxation was introduced.

**Not validated in this environment:** run formatting, both focused tests, the full runtime suite, and a release build with `--features discovery-dispatch` before another retail probe. Then rerun the same retail inputs and inspect the new diagnostic markers.

The `20261225-180233` evidence archive has not been attached in this chat. Obtain the complete archive, especially `04-level1-probe.log` and `recoil-frame.ppm`, before drawing conclusions about the origin of `0x000d90de`. Keep all work on `work/discovery-shadow`; never touch `main`, do not trigger CI before 2027-01-01, and retain `[skip ci]` on every commit.


## Latest DeepSeek retail Level 1 investigation — 2026-12-25

**Working branch:** `work/discovery-shadow`. This entry supersedes the earlier pending-`20261225-180233` investigation below. Preserve the older entries as history.

### Result

The DeepSeek session ran `fish runtime/tools/recoil_level1_experiment.fish` and produced evidence at:

`/home/jaspreets/recoil-level1-experiment-20261225-190011`

The probe executed **25,915,349 guest instructions**, then exited 1 at EIP `0x000d90de` with `guest address 0x000d90de is below image base`. This is not a Level 1 boot and is not proof of gameplay or a rendered mission. The framebuffer path exists in the evidence directory but was not inspected/confirmed in the supplied terminal session.

### Root-cause distinction

The trace/disassembly shows that `0x000d90de` is a secondary unresolved-import failure during cleanup, not the original video failure and not evidence that a valid guest return address should be fabricated:

- Previous instruction: `0x004b2d58: ff d6` (`call esi`).
- ESI was loaded from primary-executable IAT slot `0x004cc008`, confirmed as `ADVAPI32.dll!RegCreateKeyExA`.
- The import remained unbound, so the IAT value was the raw hint/name RVA `0x000d90de`; the indirect call therefore failed below the image base.
- The caller is registry-save routine `0x004b2bf0), reached via `0x00407e00` from cleanup `0x0042e930`. It runs after the engine's video-init failure. Do not treat the registry call as the primary cause or map `0x000d90de` executable.

Exact primary-executable ADVAPI32 IAT slots:
- `0x4cc000`: GetUserNameA
- `0x4cc004`: RegCloseKey
- `0x4cc008`: RegCreateKeyExA
- `0x4cc00c`: RegOpenKeyExA
- `0x4cc010`: RegQueryValueExA
- `0x4cc014`: RegSetValueExA

The registry routine opens HKCU/HKLM keys with RegOpenKeyExA; on missing keys it calls 9-argument stdcall RegCreateKeyExA; it then walks the registry-value list at `0x56bcd0`, calls RegQueryValueExA and RegSetValueExA (six-argument stdcall), and closes keys. Existing RegOpenKeyExA currently reports key-not-found, so the create path is expected. If these APIs remain on the successful retail path after correcting video startup, implement real registry state/semantics and output parameters with ABI tests; do not add guessed zero-return bypasses.

### Actual blocker: duplicate video initialization

The injected sequence `0x68,0x9c55@0x004f3e70` enters video startup twice:

1. Command `0x68` maps to handler `0x00430740`, which clears manager flags and tail-jumps to `0x0042e490`.
2. `0x42e490` calls `0x442c10`, then manager vtable +0xac -> `0x42e220`, which reaches `0x42e330` and `0x4a75f0`.
3. Campaign command `0x9c55` maps to `0x00431270`; it calls `0x42e4d0`, which calls `0x42e490` again.
4. The second `0x4a75f0` sees `ds:0x632154 == 1` and returns `0x5a560001`; retail then displays `Failed to initalize video device.`

The normal teardown path `0x42e430` includes `0x4a7740`, which resets `ds:0x632154`. Do not manually clear this state or call teardown synthetically. Determine the real retail route and lifecycle from callsites and screen/event traces.

Relevant additional `0x42e4d0` callsites: `0x43087c`, `0x430ee3`, `0x431a6c`, and the six campaign handlers `0x431270..0x431310`. Explicit `0x4a7740` callsites include `0x419a3d`, `0x42e478` (inside teardown), `0x430d14`, `0x431f38`, `0x443ab8`, and `0x4a7690` (video-init error path).

### Source and validation state

- DeepSeek's source work includes DirectDraw surface-interface ownership/version handling, an IDirectDrawClipper provider, and KERNEL32 GetCurrentDirectoryA. The uploaded session snapshot showed these as changes in `runtime/src/dispatch_discovery.rs`; the user subsequently reports pushing DeepSeek's changes. Confirm current branch HEAD, clean/dirty status and exact commit hashes locally before further edits.
- The session recorded `cargo fmt --check` and `cargo test --all-targets` with **740 passed, 0 failed** as its latest test baseline. No validation was rerun after the later disassembly/route investigation. Revalidate the current pushed tree before another probe.
- Session snapshot showed untracked `recoil-boot-logs/20261225-130112.zip` and `recoil-boot-logs/20261225-130112/`; preserve these and all other generated evidence.
- Latest probe analysis reports AVI stream open unavailable for `zipperlogo.avi` and `intro_01.avi`, despite retail files existing. Keep this as a separate media-provider limitation; it is not the current video-init failure.

### Next actions — in order

1. Confirm `work/discovery-shadow` HEAD, upstream sync, tracked/untracked state, and the pushed DeepSeek commit(s). Preserve all evidence and source changes.
2. Inspect the initial screen/event state before the first injected command. Trace the retail command-table routing and `0x430770` setup; inspect `0x430d14`, `0x430ee3`, `0x431f38`, and `0x431a6c` to establish the legitimate transition and teardown order.
3. Run controlled route experiments only after understanding their prerequisites. Compare the existing two-command sequence against a single campaign route on a fresh process if the screen state makes that valid. Never force `ds:0x632154`, synthesize a teardown, or write screen-manager state.
4. Fix the actual video lifecycle/route divergence with regression coverage. Re-run the probe and verify it passes the second video-init boundary.
5. If registry APIs are still reached on the corrected path, implement RegCreateKeyExA (9-arg stdcall), RegQueryValueExA and RegSetValueExA (6-arg stdcall), plus correct RegOpenKeyExA semantics as needed. Test stack cleanup, handles, output pointers, query sizing, values/types and Win32 errors. Bind primary-executable imports explicitly; do not let unresolved IAT RVAs become executable targets.
6. Inspect `recoil-frame.ppm`, screen/resource progression and all API bypasses. A screen callback alone is not a rendered/playable Level 1.
7. Run Fish validation commands from repo root:
   ```fish
   git switch work/discovery-shadow
   git pull --ff-only origin work/discovery-shadow
   git status --short
   git log --oneline -8
   cargo fmt --manifest-path runtime/Cargo.toml -- --check
   cargo test --manifest-path runtime/Cargo.toml --all-targets
   cargo build --manifest-path runtime/Cargo.toml --release --features discovery-dispatch
   fish runtime/tools/recoil_level1_experiment.fish
   ```
   Record exact outputs, evidence directory, hashes, test count and first remaining blocker. Do not claim validation passed without fresh output.

### Guardrails

Never touch `main`; preserve user changes and all evidence; no reset, rebase, force push or destructive cleanup; no CI before 2027-01-01; every commit message ends `[skip ci]`. Keep Fish syntax in user-facing commands. Do not map the unresolved import RVA, fabricate return targets, skip guest control flow, or weaken memory protections.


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


