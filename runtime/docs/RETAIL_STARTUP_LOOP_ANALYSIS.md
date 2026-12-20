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

The existing runtime import audit records OLE32 CoInitialize and CoCreateInstance as unimplemented/unbound. However, the captured two-million-instruction API trace does not show either call. Therefore we must not claim that failed COM initialization is the current main-menu blocker until the trace demonstrates that 0x430d80 / 0x430da2 is reached.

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
