### Existing coverage found

There are already tests around adjacent UI setup and synthetic-message policy:
- `initial_synthetic_messages_target_visible_top_level_menu_window`
- `startup_message_target_waits_for_top_level_instead_of_child_only`
- `startup_messages_are_not_consumed_before_any_window_exists`
- `startup_messages_include_process_and_nonclient_activation_before_focus`
- `recoil_run_message_loop_imports_have_explicit_providers`

These validate startup message seeding and provider registration, but they do not directly exercise the `UserPeekMessageA`, `UserGetMessageA`, `UserTranslateMessage`, or `UserDispatchMessageA` provider branches. The scheduled-command tests also inspect the queue helper directly rather than the Win32 provider contract.

### Concrete contract defects / questions to isolate

1. **WM_QUIT return:** the shared Peek/Get provider currently returns `U32(1)` for every dequeued message, including WM_QUIT (message `0x0012`). Win32 GetMessage must return zero for WM_QUIT. This is a concrete implementation mismatch, although the captured splash probe has not shown that WM_QUIT is posted or consumed.
2. **GetMessage empty queue:** it returns a `GuestIo` error when no matching message is queued. A faithful implementation needs a wait/event model or an explicitly documented headless limitation; simply returning zero would falsely signal WM_QUIT. Do not silently change this until the runtime's scheduling/blocking model is understood.
3. **Filter semantics:** the current shared selection predicate applies the HWND filter and message range uniformly. Add tests for thread messages (HWND zero), HWND filters, and message-range filtering, including the WM_QUIT special case, before changing it.
4. **TranslateMessage:** still returns zero without producing WM_CHAR/WM_SYSCHAR. Test only the supported keydown cases and modifier/scan-code behaviour before implementing.
5. **DispatchMessage:** it resolves a registered HWND procedure and forwards the four MSG fields in a guest call sequence. Add a direct test proving argument order, invalid HWND behaviour, and no accidental host/synthetic procedure invocation.

### Recommended implementation order

- First, add provider-level tests using the existing `GuestCallRegistry`, `GuestCallFrame`, `CrtState`, and `DdrawTestIo` test infrastructure. Test PeekMessage PM_NOREMOVE/PM_REMOVE, filters, and queue preservation.
- Add WM_QUIT tests separately for PeekMessage and GetMessage; encode the documented return values without conflating them with empty-queue blocking.
- Add dispatch argument forwarding tests.
- Keep TranslateMessage as an explicit known gap until a minimal, correct keyboard translation model is specified.
- Do not implement blocking GetMessage by spinning or by inventing events. First inspect the CPU/runtime yield or wait boundary and decide how guest waits should be represented.

No implementation changes, builds, tests, or probes were made in this audit. This is a source/test-coverage review only; no claim is made that the observed retail polling is caused by these gaps. Preserve branch and CI constraints.

## Message-pump blocking boundary audit — 2026-12-25 (follow-up)

Read-only source audit at branch HEAD `02f760c71996524bbc0ecab18df43c67cecda711`. Files inspected: `runtime/src/dispatch.rs`, `runtime/src/main.rs`, and `runtime/src/task.rs`.

### Confirmed implementation details

- `UserPeekMessageA` and `UserGetMessageA` share one provider branch. Both read the guest MSG pointer, HWND filter, message-range bounds, and (for Peek) PM_REMOVE. Peek removes only when bit 0 is set; Get always removes.
- Empty/no-match Peek returns zero, as expected for a non-blocking poll.
- Empty/no-match Get returns a `DispatchError::GuestIo` with a distinct diagnostic for empty queue versus filter mismatch.
- `UserWaitMessage` independently returns a `GuestIo` error: “WaitMessage cannot block: no asynchronous event source in the headless runtime”.
- `UserTranslateMessage` remains an unconditional zero return.
- `UserDispatchMessageA` reads the guest MSG, rejects null/zero HWND or unregistered HWND with zero, resolves the registered guest WndProc, rejects synthetic procedure addresses, and emits a guest call with arguments `[hwnd, message, wparam, lparam]`.
- `UserPostQuitMessage` sets `quit_posted` and enqueues a normal queue record with HWND 0, message `0x0012`, wParam=exit code, lParam=0.
- The current Peek/Get provider returns 1 for every selected record, including a WM_QUIT record. This is a concrete GetMessage contract mismatch: GetMessage returns zero when it retrieves WM_QUIT. Do not generalize the same return requirement to PeekMessage without checking the exact Win32 contract and expected retail use.

### Blocking-model conclusion

The GetMessage and WaitMessage failures are consistent with an explicit headless-runtime limitation, not necessarily two independent bugs. A correct fix needs a defined wait/event integration point. The inspected `task.rs` is currently focused on 16/32-bit task-state and switch-effect structures; it does not expose an obvious USER32 message-wait queue or wakeup contract. The small `main.rs` entrypoint inspected here likewise does not establish an asynchronous host event source. This is not proof that no suitable integration point exists elsewhere in the runtime, so inspect the CPU execution loop, task scheduler and host event plumbing before designing one.

### Safe next sequence

1. Add isolated provider tests for Peek remove/no-remove, HWND/range filters, queue order, and MSG field writes.
2. Add a specific GetMessage + WM_QUIT regression test asserting return zero and correct MSG contents. Keep empty-queue GetMessage as an explicit expected error until blocking is designed.
3. Add DispatchMessage tests for exact guest-call argument order and invalid/unregistered HWND behaviour.
4. Audit CPU stepping/task scheduling and any host event ingress before changing GetMessage/WaitMessage. A guest wait should suspend/yield and be woken by an actual event source; never busy-spin, fabricate WM_QUIT, or synthesize user input as a compatibility shortcut.
5. Keep TranslateMessage separate: specify required WM_KEYDOWN/WM_SYSKEYDOWN → WM_CHAR/WM_SYSCHAR behaviour and test scan-code/repeat/modifier semantics before implementation.

No source changes, builds, tests, probes, or CI runs were performed. This follow-up only narrows the implementation contract and identifies the missing scheduler/event design dependency. Existing boot evidence remains the budget-limited splash/menu framebuffer, not interactive gameplay. Preserve all existing branch rules.

## Correction: guest message wait is a deliberate run-loop stop boundary — 2026-12-25

Read-only audit at branch HEAD `7be8f5235ec0813dbb550d36c285d11b7d57639d`. Inspected the CPU's `run_with_dispatch_until` loop in `runtime/src/cpu.rs` (around line 11235 onward), plus the provider implementation in `runtime/src/dispatch.rs`.

### Important correction to the previous interpretation

The USER32 providers do return `DispatchError::GuestIo` when GetMessage/WaitMessage would block, but the CPU's dispatch run loop explicitly recognizes those exact diagnostic strings and converts them into distinct, normal stop reasons:

- Empty GetMessage queue → `StopReason::MessageQueueEmpty`.
- WaitMessage with no asynchronous event source → `StopReason::WaitMessageIdle`.

The loop returns immediately at that boundary; it does not spin or repeatedly execute the guest while the queue remains empty. For WaitMessage, the optional trace reports pending USER32 messages, timers, windows/menu windows, and selected retail screen-manager state. This is a deliberate headless execution boundary, not an uncaught guest crash.

Consequently, do not describe the current empty-queue behaviour simply as “GetMessage crashes/errors the runtime”. More accurate: the provider signals a non-runnable wait condition through a dispatch error, and the CPU's outer runner translates it into a typed stop reason. The guest is not resumed automatically because there is no host event source/wakeup mechanism connected to this runner.

### Architectural implication

The runtime already has a useful pause boundary. A future interactive host can preserve guest CPU state and resume execution after it queues a real message or signals a real event. The missing work is not to invent a new wait loop; it is to define the host-facing resume/event contract and ensure that the runner can continue from the preserved CPU + mapped guest + CRT state without reinitializing them.

Before implementation, inspect all callers of `run_with_dispatch_until`, the ownership/lifetime of `Cpu`, `MappedImage`, `GuestCallRegistry`, and `CrtState`, and the boot-probe orchestration. Determine whether the current public runner already retains those objects across calls or whether a session wrapper is needed. Do not add a background thread, busy-spin, or synthetic input as a substitute.

### Still-valid provider gaps

- GetMessage's WM_QUIT return remains a concrete mismatch: the shared provider returns 1 for every selected message, including WM_QUIT, instead of returning 0 for WM_QUIT.
- TranslateMessage remains a stub.
- Provider-level tests for Peek remove/no-remove, filtering, WM_QUIT, and DispatchMessage argument order are still missing from the inspected test section.
- The retail splash probe has not established that any of these gaps causes the observed polling/idle state.

No source changes, builds, tests, probes, or CI runs were performed. This section supersedes any wording in earlier handoff notes that characterizes the GetMessage empty-queue path as an unhandled runtime error. Keep all branch/CI constraints unchanged.


## TSS outgoing-save atomicity — verified 2026-12-25

The old `task_state_write_preflights_all_pages_before_mutating_first_page` failure is closed at current branch HEAD `5ec6736cc552395ea5eee7f514b3b76832413fcb`. Both 16-bit and 32-bit TSS save paths collect dynamic field regions and call `write_linear_regions_for_access`, which preflights all translations and backing ranges before committing writes. The supplied full-suite log reports both the 16-bit and 32-bit TSS preflight regression tests passing; total runtime suite is 638 passed / 0 failed. Focused task-switch tests are 19/19. Release build completed with 32 warnings. These are results from the user's supplied logs, not a fresh execution in this environment. Do not keep the TSS atomicity issue on the open-defect list.
