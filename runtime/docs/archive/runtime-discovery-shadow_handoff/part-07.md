### Native x86 loader compile repair (2026-12-28)
Local validation of b7270ee failed with E0308 at both dynamic export registration loops: ExportEntry is a struct, not Option<ExportResolution>. Commit 4a922fcc96175b75381b24935ba5a8ba731997ef uses a shared predicate on entry.resolution and validates nonzero in-image RVAs, with regression coverage for named, ordinal, forwarded and invalid exports. Existing mapped module handles and missing traps remain unchanged. Build/tests and MFC attach are pending local i686 validation; the old GDB output after the failed build is stale. Run native_image and native_memory tests, then build, then a fresh --probe-mfc log only on success. Previously unmapped DLL loading, forwarder resolution and actual unloading remain unimplemented. Preserve launcher and user-supplied legitimate game files; no retail assets/binaries bundled. Never touch main; [skip ci] on every commit.


Native validation at 393e26e: 2 native_image + 24 native_memory tests passed, i686 build successful, CRT attach EAX=1, MFC LoadLibraryA(msvcrt.dll) returned actual mapped base 78000000. Next deliberate missing trap: KERNEL32 SetErrorMode, MFC IAT 5f4cf2ac. Commit 139da48c66e2dbc2532d1bd25537441ae76983e1 enables existing stateful provider in native allowlist and tests previous mode return and reset. Local 25 native_memory tests and fresh MFC probe pending. No actual host error-dialog policy changes. Preserve launcher, legitimate user-supplied game only, no retail redistribution, respect licensing. Never touch main; skip CI.


Native x86: local validation at 975ba5a passed 25 native_memory tests and i686 build; MFC passed SetErrorMode and trapped at LocalAlloc IAT 5f4cf1f8. Source a4db443e8be608fbaad222ccef6138c81f654623 enables six local memory APIs with native fixed-pointer semantics, checked live allocation, zero-filled mmap backing, resize copy and release, error returns and regression native_memory_local_fixed_batch. Movable handles and modify flags rejected; resize currently moves fixed blocks even without LMEM_MOVEABLE, zero-size normalized to one byte, allocation ownership not separated from other live allocations; bootstrap limitations, not full Win32 fidelity. Validate 26 native_memory tests, i686 build and fresh MFC probe. Preserve launcher, legitimate user-supplied game only, no retail redistribution, respect licensing. Never touch main; skip CI.


Native x86: becd979 validated 26/26 native_memory tests and i686 build; MFC progressed to GlobalAlloc IAT 5f4cf1a4. Commit 2e99ce8324aefae98811297df0ff026083a3b647 adds six Global memory APIs, separate fixed/movable handle tracking, lock counts, resize preservation and regression native_memory_global_batch. Bootstrap limitations: no discard/modify flags, zero-size movable blocks use backing rather than discarded state, fixed resize without move permission fails, locked resize fails, no full Win32 fidelity. Validate 27 tests and fresh MFC probe. Preserve launcher, no main, [skip ci], legitimate user-supplied game only, no retail redistribution, respect licensing.


Native x86: 997d323 passed 27/27 native_memory tests and i686 build; MFC next traps at GlobalHandle IAT 5f4cf208, stack argument NULL. b61adb8 registers provider (interpreter fixed allocation fallback); bf1027e implements native reverse lookup of tracked global allocation base to handle, invalid/null returns zero and last error 6, extends global batch regression. Validate 27 tests and fresh MFC probe. MFC attach not complete. Preserve launcher, legitimate user-supplied files only, no redistribution, no main, [skip ci].


Native x86: 002a4fe validated 27 tests and build, MFC throws noncontinuable MSVC exception e06d7363 via MSVCRT RaiseException IAT 78036118. 56af769 and 05ce6c3 implement diagnostic exception record, bounded SEH chain walk and fail-closed RaiseException binding; expect 28 native_memory tests. Probe now deliberately aborts after NATIVE_EXCEPTION/NATIVE_SEH_CHAIN diagnostics; not actual delivery. Full register context capture, handler invocation, RtlUnwind and nonlocal transfer remain outstanding. Inspect exception arguments and handler addresses before implementing; no assumption GlobalHandle caused throw. Preserve launcher, no main, [skip ci], legitimate user-supplied game files only, no redistribution.


09c9830 validated 28/28 and build. MFC exception e06d7363 magic 19930520 ThrowInfo 5f4afa98 caller 5f41be2f, SEH chain empty. 306bfd8 adds bounded MSVC x86 type decoding, opt-in RECOIL_NATIVE_TRACE API arguments/results, synthetic FS registration preservation and metadata tests. Expect 30 tests. GDB disassemble 0x5f41bdf0..0x5f41be40 at abort and inspect NATIVE_CPP_TYPES and API trace. Actual context capture/delivery/unwind not implemented; no exception class confirmed yet. Preserve launcher, no main, [skip ci], legitimate user-supplied game only, no redistribution.


Native x86 0dd5e9c validated 30/30 serial native tests, i686 build, FS synthetic regression. Trace identifies CMemoryException caused by GlobalAlloc(0x2002,0x100) rejected error87; 51ff4f5 accepts GMEM_SHARE in alloc/realloc as single-process compatibility hint, extends global batch. 1e40652 uses width-preserving legacy wide casing (preserve original on expanding mappings), regression sharp-s; CRT 256->257 mapping was observed, exact input not dumped. Validate serial native_memory and lcmap_string_providers_case_map_and_size_strings, build and fresh traced MFC probe. Full NLS fidelity, cross-process sharing, SEH context/delivery/unwind outstanding. No main, launcher unchanged, [skip ci], legitimate user-supplied game files only, no redistribution.


7e36b5d validated 30/30 serial native tests, LCMapString regression, i686 build. MFC progressed past CMemoryException to USER32 RegisterWindowMessageA IAT 5f4cf518, caller 5f407b5d. 4d5f5e4 enables five USER32 bootstrap providers and native regression; 9c1a1f6 registers USER32 in live loader (previously kernel32 only). Expect 31 native tests; rerun guarded traced MFC probe. Cursor/icon handles synthetic, metrics fixed, no real window creation, remaining USER32 imports not audited exhaustively, MFC attach incomplete, full SEH pending. Preserve launcher, never main, [skip ci], legitimate user-supplied game only, no redistribution.


b50a57a validated 31/31 native tests and i686 build; MFC registered messages and queried metrics, next trap USER32 GetDC(NULL), IAT 5f4cf6e0 caller 5f407eb1. 22116d9 enables GetDC/ReleaseDC/GetSysColor/GetSysColorBrush/GetDeviceCaps/GetSystemPaletteEntries and screen DC regression; ec15a25 registers GDI32 in live loader. Expect 32 serial native tests and fresh traced probe. Existing synthetic caps/colors/palette, permissive ReleaseDC, no real host display; MFC attach and full SEH pending. Preserve launcher, no main, [skip ci], legitimate user-supplied files only, no redistribution.


Verified 32 native tests and CRT attach; combined MFC probe resolved msvcrt.dll to 78000000 and then trapped on GetCursorPos IAT 5f4cf688. Enabled 11 existing USER32 cursor/window query provider variants and added signed POINT roundtrip/null regression. Cursor and window state remain synthetic, not host input; local compile and MFC rerun pending. Preserve launcher, renderer, interpreter, future x64; legitimate user-supplied game only, no retail redistribution, respect licensing. Main untouched, skip CI.


### Native x86 allocator checkpoint (2026-12-28)
On `work/native-x86`, commit `e26dd50e007c9e2f8e0c440660908997bb4e4740` accepts LMEM_MOVEABLE for fixed LocalReAlloc, adds an MFC-shaped regression and reports bridge errors before abort. CRT attach returned 1; MFC attach entered and initial LocalAlloc(0,8) appeared successful. Reallocation failure remains a hypothesis pending live validation. General movable local handles and SEH delivery remain unimplemented. PC offline; compile/test/probe deferred. Next: build i686, run native_memory_local_fixed_batch, then native-bind-live --probe-mfc with user-supplied game/MFC/CRT. Preserve unrelated local log changes; never stage them accidentally. Game preservation only; legitimately acquired user-supplied installation, no retail assets/binaries bundled or ownership bypass; respect upstream licensing. Never touch main; commits end [skip ci].


## Native x86 continuation — 2026-12-28 (PC offline)

Active branch: `work/native-x86` only. Base confirmed `ad76873760d3becf0e456b15939d6e886449543d`. Source commits pushed:
- `c6274999dc433177dbd2012b897dfce200f0e751`: separate native local allocation ownership, fixed in-place resizing within existing mapped capacity, movable handles, lock counts, and expanded local allocator regression. Zero-size local requests still normalize to one byte; discard/modify semantics and full Win32 fidelity remain absent.
- `34c9addeb5b81c0e17a6c727fa8c698cc26c8b20`: native performance counter from monotonic elapsed time (10 MHz), selected existing software GDI/rectangle/class/cursor providers, OLE lifecycle and WINMM queries; explicit DirectSound failure clears the interface output. Added `native_memory_multimedia_and_gdi_bootstrap`. No audio playback or native Direct3D/DirectDraw COM integration yet.
- `f47d885598c323e557dd1e000499c6d3ccf7300e`: native live loader registers WINMM, DSOUND and OLE32.
- `5f099fd91be3289b2ce56976ed30e26d5ea0ff24`: native synchronous stdcall window callbacks, executable page validation, release mutable dispatch borrow before guest reentry, WM_NCCREATE/WM_CREATE phases with current WndProc re-read, cleanup on rejection. Added `native_memory_window_creation_reenters_provider` using synthetic executable instructions only.
- `c0056b7e5fc1596dc8eb296b78fd316723f8e92e`: native posted-message queue, Peek/Get distinction and WM_QUIT, filter and non-removing peek, existing limited TranslateMessage routing, no synthetic interpreter injection, CBT veto handling; added `native_memory_message_queue_without_synthetic_input`.

**Validation:** Source edits and remote commits confirmed; no fresh rustfmt, compiler, tests or retail probe performed. Last actual retail evidence remains CRT attach success then MFC allocator/bootstrap failure; the prior allocator fix and all above changes require local i686 validation. Native callback support is limited to synchronous 3/4-argument stdcall windows/hooks, not arbitrary callbacks, host event loop, native thread creation or SEH. No host keyboard/mouse capture, real window, rendering or audio playback. Existing shared window provider still has a CBT allocation leak when no hook is installed; native destruction/paint/timers and window focus behavior are incomplete. Native GetMessage fails closed if no queued event; no asynchronous source. Neither native entrypoint/gameplay nor MFC attach success may be claimed.

When PC is available, validate serially from the repository root (Fish):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_memory -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_image -- --test-threads=1
cargo build --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch
```
Only on successful build, repeat existing traced `native-bind-live --probe-mfc "$game" "$mfc" "$crt"`. Capture full NATIVE_API and bridge error output. Next source priorities: COM vtable translation to native RX thunks with object lifetime and QueryInterface tests; mapped provider module/forwarder resolution; SEH context capture and exception dispatch/unwind (do not pretend RaiseException succeeds); timed native messages and real host input; DirectDraw/D3D and audio object integration. Preserve existing interpreter and launcher. Legitimately acquired user-supplied installation only; no retail files/assets bundled, no ownership bypass, respect upstream licensing. Never touch main; all commits end [skip ci].


### Native COM pointer publication follow-up

- `67f3b9f5dc6000e53aaae7727ded17362fe6a068`: added a GuestIo provider-pointer publication boundary in discovery dispatch. Default identity behavior preserves interpreter vtable semantics; DirectDraw root/view/surface/clipper/palette and DirectInput root/device vtable writes use it.
- `1fe0c5ab2edd2d8ade6702e041f5206c157e472e`: native LiveMemory translates provider identities through a checked map to RX thunks, with separate high binding IDs and registry ABI preservation. Enabled shared DirectDraw and DirectInput provider routing and synchronous DirectDraw enumeration callback. Native D3D2 prototype QueryInterface returns E_NOINTERFACE until its distinct publication path is adapted. Added `native_memory_com_vtables_are_executable_and_dispatch` (root AddRef/Release, IDirectDraw2 QueryInterface, DirectInput interface lifecycle through actual native thunks).
- `2006d2a067934b23365cf9652582fab9bd499997`: live loader registers DDRAW and prepares the COM method arena before binding imports.

These changes are **source implemented, not compiled or executed**. Existing software provider semantics are reused; no actual rendering, host input, host audio or retail attach/gameplay claim. Native DirectDraw surface/palette/clipper methods are admitted but need focused lifetime and framebuffer validation; inherited root/surface vtable allocation cleanup is incomplete. D3D2/D3D device/texture integration and complete SEH remain separate outstanding work. Run the serial i686 native tests above, then verify interpreter regressions under discovery-dispatch and default configuration, before the fresh user-PC MFC probe. No retail files or assets committed; no launcher edits; no main; skip CI.


## Native game-first continuation — 2026-12-28

User explicitly prioritized game execution and graphics, deferring audio. Keep the previously validated keyboard setup; this batch reuses the existing SDL2 `live::Window` / `live::Input` and DirectInput logic unchanged, not a new keyboard mapper. No new retail assets or binaries committed. Source commits (all [skip ci]):
- `edca8b40af217aff87acb4165f4abc8d45af4272`: D3D2 GuestAdapter publishes vtables through GuestIo::write_provider_pointer; interpreter default remains identity.
- `d88d602db5adab2c8046d92f545f39e983e25fbc`: native D3D2 COM thunk generation, removed previous native-only QI rejection, routes existing two/six-argument synchronous D3D enumeration callbacks; regression root vtable and retirement. Existing feature/env activation remains required (`d3d2-gpu-test`, `RECOIL_D3D2=1`).
- `1d2d987a8cda82918b9adfe316158b2623a55631`: opt-in actual game entry using same TEB/PEB/stack after DLL attachments; executable entry validation, file APIs routed to existing asset/overlay providers, Sleep and explicit ExitProcess termination; synthetic TEB reuse and file read tests.
- `b697ceb9e71647a885651aa56702fae956de4d18`: new `native-bind-live --probe-game`; deterministic dependency-first attachment of supplied modules, skips zero entry resource modules at attach stage, rejects cycles; canonical user installation root, logical guest C:\\ path, attachment order regression. Existing CRT/MFC-only modes and launcher unchanged.
- `0d5eed8052e4d86708aaa580836d3f91150659b5`: existing interactive window event pump, unchanged DirectInput keyboard/mouse state, timer/message wait integration, native primary surface BGRA conversion, existing menu/resource/GDI APIs; synthetic primary-frame regression. Pump is cooperative on import boundaries, not asynchronous during uninterrupted guest instructions.
- `d863434b40468bae75a737d1c5cb488e238aa714`: opt-in host window with `RECOIL_NATIVE_WINDOW=1`, requires interactive; optional RECOIL_FULLSCREEN.
- `254bf3c6d4cddaabc242d419cc4ec267c459f30e`, `51f0ed4a96480811878a60aa690fb0298abee01e`: stable opaque native provider-only module handles, dynamic named/ordinal GetProcAddress RX thunk cache, supplied PE modules take precedence, invalid FreeLibrary rejected, process-lifetime retention. Dynamic callable export regression.
- `e2537ac0d907a94fb1f5eb321d8f851a84637401`, `823cfab43a22b742c07923a2243376a791640d49`: native-only in-memory registry open/create/query/set/close, case-insensitive names, size/type/ERROR_MORE_DATA handling; unnamed manual/auto reset events and single/multiple waits, CompareFileTime, English default language ID. Native-specific registrations and existing MSVCP50 helpers and optional AVI unsupported-codec fallback. Registry/event regression. Registry is not persistent or seeded; no host registry access. Named events/security descriptors rejected; no actual native worker scheduling, infinite unsignaled wait fails closed. Optional video remains unavailable rather than fabricated; audio playback deferred.
- `daf639fa644aec64ad177ea20a2a903580ddbcde`, `c6b468de56dfe17c61773b5b4b7cc03e21373ee5`: bounded PE forwarded-export resolution against explicitly supplied modules or approved native provider thunks, cycle/depth limit and name/ordinal parser regression. Entryless resource images are permitted without executing them.

**Evidence vs implementation:** inspected the user-provided Recoil.exe import inventory locally with objdump; no retail content copied into repository. Native tests are authored, not compiled/run here. The user's earlier keyboard confirmation applies to their established setup; native integration itself is not validated yet. Last confirmed actual native execution remains CRT attachment with MFC blocked; no successful MFC/game entry, window or hardware rendering claim. The optional native game probe is source-complete at the entry transition, not a guarantee that startup completes. Native renderer remains prototype. Remaining known imported API gaps include native threads/SEH/unwind, SetCurrentDirectoryA and other file/path operations, dialog/network/shell paths; registry import/persistence and live D3D2 device/texture/surface lifetime validation. No ownership bypass, no distribution of user retail files. Native fails closed at unknown imports.

When the PC is back, first validate the existing serial tests, then the added D3D2/interactive configuration (i686 SDL2/OpenGL development libraries required if using interactive/GPU). Fish commands, from repository root:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_memory -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features discovery-dispatch native_image -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test native_memory -- --test-threads=1
cargo build --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test
```
Only after successful compilation and tests, repeat the existing `--probe-mfc "$game" "$mfc" "$crt"` with trace. If MFC returns successfully, use `env RECOIL_NATIVE_TRACE=1 RECOIL_NATIVE_WINDOW=1 RECOIL_D3D2=1 timeout 60s runtime/target/i686-unknown-linux-gnu/debug/recoil-runtime native-bind-live --probe-game "$game" "$mfc" "$crt"` plus other legitimately supplied dependency DLLs as needed. Keep logs untracked. For software fallback omit RECOIL_D3D2; for headless omit RECOIL_NATIVE_WINDOW. Never touch main; preserve interpreter and launcher; [skip ci] on every commit.


## Native startup, SEH, cooperative workers and graphics ownership — 2026-12-28

Base confirmed `46bcd0c94bf7cab7ea7b00daab75fc6055583a31`. Game-first priorities remain in force; existing native/interactive keyboard and mouse mapping, interpreter and launcher are unchanged. No added audio/video features.

Source commits pushed:
- `8cccd8ca3c8c893c487fef28fe5f7323191ecf10` and `8896fb5f74d5cbc0f687db1710d153dc67c2336e`: expose existing path normalization, add native C: guest working directory, Set/GetCurrentDirectoryA and GetFullPathNameA, normalize paths before invoking CreateFileA, FindFirstFileA, GetFileAttributesA and CreateDirectoryA. Only the mapped C: drive is supported; no UNC or other drive support. Also reject zero thunk binding ID (previous test expected rejection). Regression native_memory_current_directory_controls_game_file_reads.
- `602e3a1dae972e457acf088bc8e71f15a360cbff`, `7d7f3aecc0d02443a9bc86615fd06b3504493790`, `15bfae0b72f840ef04ab78d7050fc92710c4b2f2`: generic bounded registry configuration parser and opt-in RECOIL_NATIVE_REGISTRY path list. UTF-8 or UTF-16LE exports, ASCII ANSI strings, DWORD, binary and typed hex values, continuation lines, HKCU/HKLM/HKCR/HKU; reject unsupported deletion/non-ASCII ANSI strings rather than silently changing them. Imports are process-local only; no host registry access or persistent writes, no prepopulated retail values or licensing bypass. Test native_registry_import_utf16_and_typed_values. Set RECOIL_NATIVE_REGISTRY to the user's own exported configuration files, colon-separated on Linux, for --probe-game. No such files committed.
- `a1173a3baf750cc54de71b0ea116e4d8ad00e73f`: dedicated RaiseException thunk captures guest registers before ordinary bridge changes, builds x86 CONTEXT integer/control layout and logs it; opt-in RECOIL_NATIVE_SEH_SEARCH invokes bounded executable cdecl registration handlers. Only unchanged-context continuation for a continuable exception is supported. Noncontinuable continuation, changed contexts, nested/collided unwind and unhandled exceptions fail closed; no hardware signal conversion or RtlUnwind/longjmp/C++ unwind implemented. Test native_memory_exception_integer_context_layout verifies offsets and thunk entry/exit bytes, not live handler execution. Default remains diagnostic only.
- `5fed877d26998c5e6118babb4db0488111606bf0`: opt-in RECOIL_NATIVE_COOPERATIVE_THREADS creates thread records, supports suspended creation/resume, zero-time polls, GetExitCodeThread, infinite single-thread join executing a finite ready worker on a separate guest stack and TEB with shared PEB/provider state. Main TEB, thread ID and allocated TLS values are restored on return. Not parallel or preemptive, no general worker event waits, ExitThread nonlocal transfer or multi-thread waits; workers must return normally and no finite join scheduling. TLS slot free/reallocation during worker lifetime lacks generation tracking; not full thread ABI. Test native_memory_cooperative_worker_has_separate_teb_and_exit_code. Default remains disabled pending validation.
- `4df10382b15ff633d76a21a32354ede92c07a7a5`, `bf5997e0258ba4efed01897851be45694354625b`, `d10749402b26282fb41657935ee2e93f7c5cb304`: reclaim actual DirectDraw surface pixel and shared vtable allocations after final backing release, respecting D3D2 pins. Store ownership from successful creation rather than trusting guest-modifiable object memory; existing fixtures with external allocations are not freed. Test native_memory_d3d2_device_and_texture_keep_surface_alive_until_final_release exercises native COM calls, shared device/texture pins and final storage retirement. Root/clipper/palette cleanup and failure-path rollback still incomplete.

**Validation status:** all source changes committed remotely; no Rust compiler/Cargo in this execution environment, no fresh rustfmt, build, test, retail MFC attach or game execution. The last actual native retail checkpoint remains CRT attach successful, MFC incomplete. The SEH/worker modes are experimental and should not initially be enabled in the retail probe; run the existing serial i686 tests and synthetic regressions first. Run the D3D2 feature test for the new surface lifetime regression. Check both default interpreter and discovery-dispatch regressions before trusting the shared geometry cleanup. No claim of native gameplay or fixed graphics. Remaining: true native scheduling/thread exit and synchronization, full exception delivery/unwind, registry persistence/Windows codepage support, remaining file/dialog APIs, D3D2 actual device draw/texture rendering, MFC startup evidence. Audio/video, Android, launcher, modding deferred.

Validation commands from previous section remain authoritative. Additional focused tests: `native_registry_import_utf16_and_typed_values` under discovery-dispatch i686; `native_memory_d3d2_device_and_texture_keep_surface_alive_until_final_release` under d3d2-prototype i686. Once compiled and all local tests pass, fresh --probe-mfc before --probe-game; use optional registry file imports only with the user's authorized config. Keep logs untracked. Main untouched; every commit ends [skip ci]; user-supplied legitimate installation only, no retail binary/asset redistribution or ownership bypass, respect upstream licensing.


### Native retail validation — 2026-12-28

User validated 754/754 i686 d3d2-prototype tests. Interactive/GPU linking remains blocked by host-architecture C objects and missing 32-bit SDL2. Use the locally supplied legacy PE32 MSVCRT (preferred base 0x78000000), not Wine's CRT. Retail CRT attach returned 1; MFC passed GetCursorPos and LocalReAlloc with flag 2, then trapped at KERNEL32 lstrcpynA (IAT 0x5f4cf31c). Commit 8c2afb8 enables the existing shared provider in native dispatch. Rebuild and rerun MFC probe; this latest change is not yet locally tested. Keep experimental SEH and cooperative threads disabled initially.

Native retail follow-up: 8c2afb8 compiled and lstrcpynA returned its destination successfully. Next trap FindResourceA at IAT 0x5f4cf254, caller 0x5f402c21, module 0x5f400000, resource ID 0xe01, type RT_STRING (6). 4f79fb4 enables shared FindResourceA/LoadResource/LockResource/SizeofResource/LoadStringA providers; rebuild and validate retail MFC. No new regression tests or local build for this change yet.

Retail validation: 4f79fb4 compiled; FindResourceA returned 0x71000000, LoadStringA for 0xe000 returned zero (reason unverified). Next trap lstrcpyA at 0x5f4cf334, caller 0x5f4084d5. d7c3836 enables shared CrtStrcpy/CrtStrcmp and KernelLstrcatA/KernelLstrcmpiA providers for native dispatch. Rebuild and probe MFC; latest change untested, no new regression tests. ANSI comparisons retain existing byte/ASCII semantics.

Retail milestone: 4aad295 built successfully on i686 with d3d2-prototype. CRT and MFC both returned 1 from process attachment. --probe-game reached actual retail callers: FindWindowA at 0x0042e99f (recoilclass), LoadIconA at 0x0042e586, LoadCursorA at 0x0042e5a2, CreateSolidBrush at 0x0042e5af, followed by unidentified SIGILL. Next run GDB with --probe-game (not --probe-mfc) and match EIP to missing import trap. Optional MFC LoadLibraryA failed with 126 but attachment succeeded. Window creation and gameplay not yet validated; interactive linking remains blocked. No source changes in this checkpoint.


**Latest continuation:** See the interpreter/native startup parity audit at the top of this file; it supersedes older pending tasks.


Latest direction: native launcher integration checkpoint at the top supersedes archived priorities.


## Native launcher follow-up (2026-12-28)
- 5c138a8: route C: and D: guest paths through existing shared filesystem roots; other drives remain rejected. Regression extends native_full_path_syntax_does_not_authorize_storage with D:\\video\\intro_01.avi. No new host drive mapping or fabricated file results.
- 2507262: register successful FORMAT_MESSAGE_ALLOCATE_BUFFER results as fixed local blocks for LocalFree.
- 835902b: stop native dispatch after three identical automatic message-box responses (all native modes, not only headless); diagnostic guard, not a dialog UI implementation.
- All changes uncompiled and untested locally. Validate i686 d3d2-prototype tests, then bounded launcher probe; confirm actual file exists in user installation. Media detection and Mission 1 remain unverified. Interpreter remains reference; no ownership bypass or bundled assets.


### FormatMessageA repair (2026-12-28)
Commit `c7d0b78fe187f78b24698fc2f0c6d7e23e3d274c` corrects retail va_list indirection, argument arrays, numbered inserts, numeric formatting and raw ANSI strings. Synthetic template parser regression added; compilation, provider ABI integration tests and gameplay validation pending. Font fallback metrics and Signal Lost input provenance remain separate unresolved tasks. No retail assets bundled. Preserve legitimate user-supplied installation and upstream licensing.


### Briefing font and input diagnostics (2026-12-28)
User confirmed FormatMessageA ammunition fix in gameplay. Commits 4cb4d65, eb9d756, f8ffb48, e03b5fc add opt-in RECOIL_EUROSTILE_FAMILY local Fontconfig family override and bounded RECOIL_DINPUT_TRACE INPUT_KEY/DINPUT_KEY records correlated by sequence and timestamp. No change to GDI line metrics or retail panel visibility. Build and visual validation pending. Natural launch trace confirmed queue callers 0x442c63, 0x42eaf9, 0x41c55a, 0x42ee94; game acceptance 0x42eed0 and resource init 0x417810 reached. Difficulty/name storage remains unknown. No retail assets or fonts bundled.


### Retail save/load retention
User chose to retain retail save/load UI and serialization; no save states. `66621a6` adds native Home Load Game (Retail Menu), dispatching verified START without a NewGame request and handing off to the original graphical menu. User must choose Load there; direct dialog entry is not verified. `c3caff1` logs actual difficulty at selection readback, not mission initialization. Both changes await local compilation and gameplay validation. No Codex; preserve retail assets policy and branch isolation.


### Direct retail load investigation
User now requires fully native main menu and save selection, retaining retail serialization. Temporary retail redirect is not final. Live trace: handler 0x435a70 calls 0x4c0050 with ECX pointing to SavedGames\\as; first call succeeds, post-load 0x415630, state-zero branch stores persistent path at 0x4f3ec4 and sets 0x4f3ea8=1, pop(1), campaign 0x4f3e80 then game 0x4f3eb0. Second 0x4c0050 caller 0x42f081 fails native provider 237 GuestIo unmapped address. Commit 9baf44d logs provider identity/frame and memory bounds details; local rebuild and reproduction pending. Fix retail load before direct adapter. No Codex, no CI.

Provider 237 identified as kernel32.dll!EnterCriticalSection, MSVCRT caller 0x7800dd30, ECX=db2e4000, argument=0x20, unmapped read length 4. Investigate CRT object initialization and caller disassembly; do not ignore invalid lock. User reported loading-screen video regression with noisy diagnostics; source reverted exactly to c7a4950 in b886742. Video recovery not yet verified. Avoid hot-path logging.


### Save/load temporary stream repair (2026-12-28)
Retail tmpfile calls CreateFileA with CREATE_NEW and access 0xc0010000. Stale t1.* files caused NULL FILE* and fwrite -> EnterCriticalSection(0x20). Moving stale files aside restored loading locally. Commit b3c91d1 reports collisions as ERROR_FILE_EXISTS and unlinks newly created delete-on-close files while keeping their descriptors open. This is a narrow POSIX approximation, not general Windows delete-pending semantics; compilation and repeated load tests pending. Do not change CRT or graphics architecture. Green loading background and Controls crash remain open. Next: validate repeated save/load, then direct native Load Game, pause menu and settings/recovery restart. Preserve legitimate user-supplied installation, no retail assets/binaries bundled, respect upstream licensing.

### Native load startup timing
Commit `0e03e218`: defer load preflight for retail empty-stack sentinel 0xffffffff and null serializer, retaining existing timeout and invalid-index guard. User GDB idle menu confirmed top=1, active=1, pending=0, stack [0x4f3e70,0x4edc58], serializer non-null. Local compile and direct load validation pending. Preserve retail serialization and gameplay.

### Native load presentation
User confirmed save enumeration and `FRONTEND save loaded and campaign queued; waiting for retail game frame`, with audio playing but overlay remaining. Commit `f07c88d5` decouples overlay dismissal from saved path lifetime and cooperative thread identity, accepts gameplay state anywhere on bounded manager stack, retains nonuniform primary frame and existing timeout. Retail loader unchanged. Local compile and restored gameplay validation pending.

### Load presentation counter
User confirmed restored gameplay appears after 90-second overlay timeout even with f07c88d5. Commits 66ccffa1 and 7ea0b460 arm a primary-copy baseline only after successful retail load queueing; dismiss on a subsequent copy and nonuniform readable primary frame, independent of manager state. Timeout retained. Local validation pending; an intermediate nonuniform campaign frame could appear before gameplay, or a renderer without primary copies could still time out. No serializer changes.

### Reactive green load masking
User confirmed direct load works but green appears after first overlay dismissal. Commits 00f62385, 61092247, f9259b56 retain a bounded 90-second masking window after first valid fresh nonuniform non-green frame; subsequent near-uniform green BGRA frames substitute host loading artwork without retaining frontend input ownership. Detector regression added; thresholds and actual retail clear color require local validation. Mask expires by time, not sustained gameplay detection. No retail serialization changes.


### Experimental sprite offset correction
Opt-in `RECOIL_SPRITE_OFFSET_FIX=1` installs a startup-only in-memory hook at verified retail call 0x4b9911, clearing EBP+0xa944 and EBP+0xa948 before tail-transferring to 0x4a6840. Inspired by DustTheory/recoil-patch sprite initialization findings; no external DLL or assets. Hash and original call bytes required, RX restored before execution. No resolution, font, save or gameplay changes. Validate at 640x480 first; compilation and gameplay pending. Disable by omitting the flag.


### Native hardware profiling
RECOIL_HW_PROFILE=1 now lazily activates on GPU scene completion and samples scene-followed-by-primary-flip intervals after 12 warmup flips (default 120, configurable 12–120). This measures hardware frame throughput, not interpreter updates or SDL refreshes; guest timing unavailable (NaN), window timings not wired. May include 3D loading scenes; benchmark uninterrupted gameplay. No renderer changes. Local compilation/tests pending. Disable capture and verbose traces when benchmarking.


Native profiling follow-up: HW_NATIVE_TIMING reports actual cooperative scheduler idle sleeps, inclusive synchronous provider dispatch and window pump, pixel conversion and SDL presentation. Inclusive phases overlap existing GPU timings; do not sum them. Guest execution remains residual, not directly measured; worker execution and requested wait durations not separately attributed. No behavior changes. Local build/test pending.


Native provider hotspot profiling: HW_PROVIDER lists top 20 binding IDs by inclusive synchronous boundary time, API identity (including registered COM symbol), calls, per-frame cost, mean and max. Window pumping is included; deferred waits/callbacks are excluded. Final flip crossing measurement boundary may be omitted. Local compilation/test pending; benchmark with RECOIL_HW_PROFILE=1 and no verbose traces. No behavior changes.


Native performance: profile measured 9.475 FPS, Device slots 29/23 cost 68.727/27.880 ms per frame inclusive. First optimization batches inline TEB TLS mirroring into one checked read and one checked write per boundary, retaining allocated-slot and per-thread semantics and last-error handling. No provider bypass or rendering changes. Assumes contiguous mapped inline TEB (existing native allocation). Benchmark and existing TLS regressions locally; improvement not yet measured.


Hardware optimization follow-up: TLS batching benchmark 9.011 FPS versus 9.475 previously; no demonstrated gain. Device slots 23/29/30 now bypass redundant full registry pruning and surface pin reconciliation, retaining existing invoke argument/object validation and draw snapshots. required_surfaces depends on target and registered texture map, not bound texture or queued draws. All other methods retain lifetime synchronization. Slot 29 is DrawPrimitive; 30 is DrawIndexedPrimitive. Assumes ownership changes use existing synchronized live paths. Classification regression added; local compilation, lifetime tests and benchmark pending. No HUD or widescreen changes.


Performance checkpoint: a97617f measured 59.294 FPS at 60 cap and 80.584 FPS at 120 cap (12.41 ms). GPU texture cache already persists immutable snapshot IDs across frames. Next optimization caches linked shader uniform locations per EGL target and sampler parameters per cached texture, still applying all parameters on new uploads and changes, including uncached ID zero. Sampler uniform and active texture unit set once per scene. No cache identity, invalidation, draw order, or pixel semantics changes. Upload timing includes sampler setup, not just actual uploads. Local build, GPU regressions and benchmark pending; 120 FPS target not guaranteed.


GPU cache follow-up: f0cd576 measured 81.478 FPS at 120 cap (12.27 ms). Replace 128 direct-mapped entries with 512 entries, eight-way set associative LRU and 64 MiB estimated RGBA payload budget per EGL target. Oversized or zero-ID textures remain transient; existing snapshot identity and sampler updates retained. HW_TEXTURE_CACHE reports interval hits/uploads/evictions and resident estimated bytes every 120 scenes when profiling; intervals need not align with warmup. Budget excludes driver overhead. Local build, visual/GPU regression and benchmark pending.


Texture identity follow-up: de1ed3f measured 78.517 FPS, zero GPU evictions over 6480 scenes, resident ~7 MiB despite repeated uploads. Rust fallback and oversized packed snapshots previously used ID zero. Cache exact decoded RGBA snapshots by surface/keyed flag, dimensions and byte equality, shared global unique IDs with packed path. Bound fallback cache to 32 entries of <=1 MiB each, clear on capacity; larger textures remain transient. Queued Arc snapshots immutable. GPU counters now distinguish transient uploads. Decoding still occurs before comparison; performance gain not guaranteed. Regression covers equality, mutation, key separation and size bound. Local build/tests pending.


Presentation follow-up: 5d80e3c measured 110.539 FPS at 120 cap, upload 0.02 ms, zero transient uploads. Uncapped measured 49.818 FPS with conversion 8.67 ms and presentation 3.20 ms. Native service polls every 2 ms and uncapped refresh was always due. Coalesce uncapped gameplay refresh by primary identity/copy generation, with 16 ms periodic fallback for direct writes/palette changes; preserve frontend/menu/loading and capped behavior, input/audio pumping unchanged. Regression for generation and fallback. Direct writes may be displayed at fallback cadence; local visual/build/benchmark validation pending. No claim of 120 FPS yet.


## 2026-12-28: native hardware hot-path optimization pass

Baseline HEAD `2e2eb23a09b9b84c0035cc26a197a5d36a924401`; user confirmed uncapped hardware throughput 114.965 FPS / 8.70 ms (120 scenes/flips, provider 8.21 ms inclusive, pump 1.78 ms inclusive, readback 1.39 ms, transfer 0.98 ms, conversion 1.08 ms, present 0.56 ms, draw 0.41 ms, submit 1.80 ms). Target >=125 FPS / <=8.00 ms; inclusive phases overlap. No new performance measurement yet.

- Shared GuestIo defaults retain owned read and read/modify/write semantics. Native checked synchronous views avoid temporary copies for primary conversion, packed texture comparison, depth-clear scan, TLS import and argument decode; checked native u32 reads avoid heap allocation. Native RGB565 GPU writeback merges in place only after full read/write permission and span checks; row-sliced conversion preserves old truncation, vertical orientation, untouched pixels and padding. No guest reentry while a native view is held.
- Packed snapshots compare exact bytes, dimensions, pitch, alpha and key before decoding; cached payload becomes owned on a miss. Larger packed atlases up to 1 MiB decoded/512 KiB packed use the same cache, with 32 MiB aggregate packed+decoded cache budget and 128 entry limit (queued Arcs may independently retain snapshots). Oversized and non-packed formats retain existing fallback.
- GPU target reuses the RGBA readback allocation after successful scene transfer/capture. GLES state/uniform calls are coalesced only within ordinary scenes; first draw resets all state, diagnostic routes do not coalesce state, vertex pointers still set on every draw. Cached texture binding skips identical hits, but uploads and transient deletion invalidate/rebind as needed.
- SDL direct-surface exact BGRA32 unscaled path copies directly into locked pitch-aware window storage; existing SDL blit/scaling and software renderer remain fallback. No event-pump cadence, audio, input, scene/flip, pacing, or guest simulation changes. The interpreter reference remains on untouched work/discovery-shadow.
- Full synchronous GPU readback and guest RGB565 coherence remain required. Direct GPU presentation or deferred readback would need a separate verified synchronization contract covering CPU locks, GDI, blits, HUD and capture; not implemented. Guest timing remains unavailable. Existing HUD/loading issues not addressed. No retail content, ownership/media change, or new dependencies.

Regression additions: native_memory_checked_views_and_updates_preserve_bounds, packed_texture_view_compares_metadata_and_owns_queued_bytes, large_packed_atlas_reuses_exact_snapshot_without_decoding_again, gpu_cached_state_and_reused_readback_preserve_scene_pixels; retain existing readback/padding, texture mutation, depth/blend, native TLS and lifetime tests. Source-only review; no local compilation or retail test run. Validate on user PC with established i686 library environment:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test -- --test-threads=1
env RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=120 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 0
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'Frame cap|HW_PROFILE|HW_NATIVE_TIMING|HW_PROVIDER|HW_TEXTURE_CACHE' "$log"
```
Compare same mission/view/resolution, repeat runs, verify HUD, textures, loading/menu, save/load, audio/input and software path. No CI/Codex, only work/native-x86, commit [skip ci]; lawful user-supplied installation, no bundled retail assets or ownership bypass, upstream licensing respected.


### Exact SIMD conversion follow-up

First hot-path batch pushed as `dfe12545e4a062ac32997001daf8ddd80d73dd90`. Add runtime SSE2-detected x86/x86_64 row conversion in both directions: RGB565 -> BGRA uses exact rounded channel expansion (verified all 32/64 scalar channel inputs against multiply/shift formulas), and RGBA -> RGB565 preserves previous bit truncation, alpha ignore, orientation and region/pitch behavior. Eight pixels per vector iteration, unaligned accesses within validated row slices, scalar tail and portable fallback. Regressions `rgb565_bgra_simd_matches_scalar_for_every_word_and_pitched_tail` and `rgba_to_rgb565_simd_matches_scalar_with_tails_and_padding` compare scalar vs dispatched output. Rust tests/compilation, EGL/SDL and gameplay benchmark remain local validation tasks; no measured FPS gain claimed. No new dependency, no game asset or architectural changes.


### Native flip and geometry submission follow-up

SIMD batch pushed as `801805d8eb8c6763ce7a05cdbe87e1d289c8a476`. For same-size, paired-clipped, unkeyed non-overlapping DirectDraw copies, use a shared checked row-copy operation. Native preflights both complete spans and copies tight surfaces once, pitched surfaces row-by-row without per-row allocation or registry lookups. Reject invalid/overlapping native spans; other adapters retain the old checked per-row copies, and keyed, stretched and overlapping blits retain their existing snapshot/resampling paths. Successful flip/copy counters and pacing unchanged. D3D2 vertex/index reads now use checked views before constructing owned immutable submission data; fixed ABI reads maintain owned results. Added `native_memory_copy_rows_preserves_padding_and_preflights_entire_span`, with existing clipping, source-key, overlap and geometry regressions retained. No compiler or gameplay run; compare flip/submit and provider costs locally. No CI, no Codex, no other branch or asset changes.


## 2026-12-28: sampled HUD composition diagnostics (native x86)

Starting HEAD `6d1122b1fe3131e033d50567715e2a1593f5552d`. User reports 166.545 FPS uncapped after the optimization batches (previous 114.965 FPS baseline); performance work is parked. Software HUD is correct, hardware HUD background/panels missing; source color key is present (including explicit zero), and sprite-offset experiment did not resolve it. Prior composition grep was empty: the launcher forwarded RECOIL_COMPOSITION_TRACE only with RECOIL_CAPTURE_DIR. The independent flag now works with software and hardware, and the launcher writes an enable marker.

Diagnostic-only instrumentation: successful BeginScene, EndScene before GPU render, quantized top-down RGB565 GPU readback, guest after writeback, screen-sized DirectDraw color fills/Blt/BltFast before/after with source and rectangles/flags/key/caller, and Flip source/destination before/after. COMPOSITION lines carry primary-copy generation, surface handle, size, pitch, bpp, top quarter/middle half/bottom quarter and selected-rect signatures as FNV-1a packed-byte hash (hex)/nonzero pixel count (decimal), excluding padding. The GPU selected rectangle should match guest after writeback; outside-viewport bands may differ legitimately. Blit rectangles are individually clamped for observation, not a claim of exact paired clipping/resampling or that nonzero pixels equal HUD coverage. Sampling is generations modulo 120 = 0 or 1; per-thread per-generation cap of 128 blit/fill and 32 scene/flip operations prevents startup floods. Tracing off by default; no extra GPU sync, changes to rendering semantics, conversion, readback, interpreter fallback, ownership checks or retail assets. Trace mode adds CPU reads/hashing and is not for benchmarks. Software has no D3D scene/readback markers.

Added synthetic `composition_signature_ignores_padding_and_counts_pixels` and `composition_readback_quantization_matches_top_down_guest_words`. No local compilation/testing (user runs tests). Validate from branch in Fish:
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test composition_ -- --test-threads=1
env RECOIL_COMPOSITION_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'COMPOSITION' "$log" | tail -n 160
```
Reach Mission 1 gameplay, keep HUD visible at least a few seconds, exit, then capture. Repeat software (omit --hardware) with a separate log if useful. Compare BLT_AFTER against BEGINSCENE/ENDSCENE_BEFORE on the same handle, GPU selected vs ENDSCENE_AFTER_WRITEBACK, then FLIP_SOURCE vs FLIP_AFTER for same-sized full copies. This identifies a stage of loss, not a confirmed cause or a HUD fix. Never upload retail pixel captures. No Codex, no CI, no main or reference-branch changes; user-provided lawful installation required.


## 2026-12-28: hardware HUD texture-state semantics follow-up

Starting HEAD `2b101bb60a529c36e58897c56e23130f1898a1d9`. User composition evidence: sampled GPU RGB565 readback and guest after-writeback match; Flip source and destination match. Post-scene blits still modify frame regions; this is not proof of which missing HUD pixels are affected. Software HUD works. The 166.545 FPS prior uncapped baseline remains the comparison point, not a measurement of this patch.

- Reviewed DirectDraw copy/key path (packed equality, including explicit zero keys; preserved destination on match); software renders guest pixels directly and does not share the GPU shader. Reviewed D3D2 texture decoding, shader alpha modes, depth functions/write mask, culling/Y flip, TL reciprocal W, scissor and sampler state. No changes to depth/cull/viewport, pixel-center convention or scene clearing in this batch; those remain candidates if HUD still fails. GPU clear before each scene can overwrite pre-scene guest color; fixing that needs separate evidence and synchronization design, not black masking.
- Legacy D3DTBLEND_MODULATE (2) uses modulated RGB and uses texture alpha for alpha-bearing formats, diffuse alpha for RGB textures. Previously shader always used diffuse alpha. Select an internal shader mode 9 only for draws with real alpha-mask textures, leaving guest Set/GetRenderState(21) unchanged and keeping immutable snapshots. Mode 4 still multiplies the two alpha values. References (semantics only, no third-party code copied): https://library.thedatadungeon.com/directx2/html/dire8uwp.content.htm and https://goma.googlesource.com/wine/+/refs/tags/wine-1.3.31/dlls/ddraw/device.c.
- Remove the categorical rejection of RGB color-keyed textures with linear min/mag filtering. Existing exact packed-color key expansion sets alpha zero before sampling; GLES filters RGBA, then shader rejects zero coverage and applies the selected combiner/alpha test. This matches the documented general approach (https://developer.download.nvidia.com/assets/gamedev/docs/ColorKey.pdf). Partial filtered coverage follows the existing blend/alpha mode, and historical driver-specific fringe/threshold behavior is not claimed identical. Genuine alpha textures combined with explicit keys and unsupported formats remain rejected. No evidence yet that retail actually requested the rejected combination. Existing HUD_D3D trace distinguishes guest blend vs shader blend.
- Regressions `hud_texture_state_preserves_modulate_alpha_and_filtered_rgb_keys` and `hud_texture_modulate_alpha_and_filtered_key_reach_gpu`: ARGB4444 alpha selection vs RGB, explicit zero key and unchanged linear state, guest state roundtrip, shader alpha rejection and partial bilinear coverage. Retain all existing texture-cache, blend/depth, scene and software tests. No new readback, texture upload, memory allocation in normal submission, or change to the previous performance optimization paths; runtime performance and graphical fidelity must still be verified locally.

Validation (Fish, established local i686 EGL/GLES libraries):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test hud_texture_ -- --test-threads=1
fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60
```
Compare Mission 1 HUD and world against the working software path. If still absent, try existing isolated `RECOIL_D3D2_DIAGNOSTIC=depth` and `cull` independently; do not interpret those debug overrides as fixes. If neither changes HUD, investigate pre-scene color and exact geometry/viewport coverage next. No local build or gameplay run, no CI/Codex, no main/reference branch edits. Require user-owned installed retail game; no retail assets/binaries or ownership bypass; respect upstream licensing.


### HUD fragment isolation (353c5e49)
Hardware HUD remains black with depth and cull diagnostics; depth override restores the pale band. Added independent RECOIL_D3D2_DIAGNOSTIC modes alpha, blend, key, fog in d3d2_gpu.c. Test individually, starting with alpha. Default rendering unchanged; local compilation, gameplay and performance validation pending.


### Experimental native resolution
User visually confirmed HUD restored with RECOIL_D3D2_DIAGNOSTIC=preserve (922b0e14). acaca3dc/b69c6acf/f0b6c080 add hash-guarded startup video initialization hook at 0x004a7990 and one-shot --render-resolution option, based on DustTheory/recoil-patch address research. Test 1024x768 then 1920x1080 with preserve. No HUD asset adaptation, mode ID/menu changes or camera projection correction yet; no compile/test or performance validation. Original game files untouched, no bundled assets or ownership bypass. Main untouched, no Codex, [skip ci].


### Experimental HUD widening (2026-12-29)
Native branch through 389422f0 adds an opt-in named-image loader call-site patch at 0x46d904, enabled by RECOIL_HUD_WIDEN=1 with explicit render resolution and verified retail hash. Raw x86 thunk is NOT independently validated; do not enable until branch targets, name matching, pixel loops and CRT ABI are verified. Rust resize/metadata/adapter tests are separate from the executable thunk and do not prove its correctness. Keep RECOIL_D3D2_DIAGNOSTIC=preserve for HUD persistence. Default path unchanged. Full UI scaling and Signal Lost remain open. User runs local compilation and gameplay; no Codex, no CI, never main. Use legitimately acquired installed game only; no retail assets bundled or ownership bypass.


## Initial modern-resolution milestone — implementation checklist

Scope: original retail assets only; native backend remains an acceleration of the existing compatibility runtime. reRECOIL is a research reference, not a dependency. No replacement executable/assets, ownership bypass, new media requirements, or dgVoodoo dependency.

### P0 — DPI-based HUD scaling
- [x] Bounded percentage policy and unit-test source (4dfb693).
- [x] Runtime configuration and launcher forwarding (01b9431, 1436242).
- [x] Checked anchor-relative coordinate helper and test source (e75b9fd).
- [ ] Compile and run new policy/coordinate tests on i686; not yet validated.
- [ ] Verify scale caps per supported mode against reference; 900p threshold provisional.
- [ ] Map retail HUD-specific callers of sprite dispatcher and both rendering paths; verify addresses and ABI against retail hash.
- [ ] Connect effective scale to HUD-only layout, before clipping; preserve source rectangles and 3D geometry.
- [ ] Scale left/right/center and top/bottom anchored elements, fonts, rear-view display and reticle as appropriate.
- [ ] Verify 100% identity and configurable 100–300% with mode caps.

### P0 — Widescreen HUD composition
- [x] Native render-resolution initialization works in gameplay at 1024x768 and 1920x1080.
- [x] Framebuffer preservation restores HUD with RECOIL_D3D2_DIAGNOSTIC=preserve.
- [x] Experimental named-image widening thunk passed 10 HUD tests on i686 (f4b22a5); live 1080p widening did NOT fix green gaps.
- [ ] Trace actual named-image loader calls and rejection reasons; inspect direct locked-surface CPU drawing as well as Blt/D3D paths.
- [ ] Determine actual background layout and independently implement full-width composition using original assets; avoid stretching decorative end caps where possible.
- [ ] Make correct framebuffer persistence normal behavior after validation; preserve explicit clears and depth semantics.
- [ ] Retire or retain failed widening experiment only as an explicitly diagnostic option.
- [ ] Validate HUD across missions, weapon changes, damage, rear view, menus and transitions.

### P0 — Menu and briefing scaling
- [ ] Map menu, dialog, briefing, font and image layout routines.
- [ ] Apply consistent scale and anchoring, preserving original alignment.
- [ ] Transform input/hitboxes inversely where necessary; verify keyboard and mouse.
- [ ] Investigate recurring Signal Lost and missing briefing preview independently; cause not established.

### P1 — Widescreen projection
- [ ] Map retail camera projection/FOV and viewport setup.
- [ ] Correct aspect-dependent projection without changing simulation or original 4:3 behavior.
- [ ] Verify crosshair, rear-view projection, clipping and scripted cameras.

### Validation and release gates
- [ ] Run local i686 compilation and regression suite; user performs local commands, no Codex.
- [ ] Compare 640x480 and 1024x768 against retail/interpreter baseline.
- [ ] Validate 1920x1080, 2560x1440, 3840x2160; also 720p/800p/900p supported modes.
- [ ] Record screenshots, logs, actual gameplay performance and remaining defects.
- [ ] Preserve software renderer and default behavior when experiments disabled.
- [ ] Update both handoffs after each substantial batch; never touch main; every commit ends [skip ci]; no CI until 2027-01-01.

Deferred: replacement textures, HD HUD assets, custom archives and 32-bit replacement texture support belong to future mod support. Audio, timing and other rendering improvements are outside this initial milestone unless required to resolve a listed blocker.


## 2026-12-29 — reRECOIL compatibility batch 1: verified UI displacement and color load

Base HEAD `76cf0a116c7045c942c620d0b52b71334e5e59bd`. Handoffs and user-supplied 1080p `recoil-ui-full.txt` inspected. The latest trace has 40 UI_SCALE_BLT, 30 UI_GEOMETRY, 153 LOCK / 152 UNLOCK, no UI_FAST_CANDIDATE, and no VIEWPORT_CLEAR markers. In particular (412,414,559,443) became (0,288,294,346) at 200%; the quadrant heuristic confused an interior widget with a screen-edge anchor. CPU lock/unlock changes establish real guest writes, not which individual panel/font was drawn. A generic Blt caller is not sufficient to classify the owning layout or to change input hitboxes.

Reference research: supplied Play Recoil changelog (pasted 2026-12-28, 1.0.9.2 and 1.0.8.2 program/data changes; older retail/OEM/demo release history is historical context), installer manifest, extracted MIT license and executable consulted, never added to this repo. Supplied retail SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0; reference SHA256 ac892709695641e39880e045be31e6e7a48a92bf7bde5332ccdba1ac85e6d57b matches installer manifest. Comparative objdump: retail .text at 0x401000 size 0xca9e8 vs reference 0x13fe72; identical VMAs do not correspond. Retail 0x4a69e0 implements clipped sprite rectangles, invokes Blt returning at 0x4a6b0d; direct wrapper at 0x48f500 returns from this call at 0x48f538. Verified stack offsets from native COM entry argument_base: +0x44 for wrapper return, +0x5c for direct call above wrapper; require a matching direct CALL rel32 to wrapper for origin trace. Lock 0x4a8085 and Unlock 0x4a80ce have parent return at argument_base+0x20/+0xc respectively. Reference executable has a DPI-scale diagnostic string but does not establish address equivalence or a retail patch site. No reference instructions, replacement assets, patched executable or game code imported.

### Per-fix checklist

- [x] **P0 UI DPI displacement (runtime defect):** replace quarter-screen heuristic with explicit axis-anchor helper; generic interior sprites scale about their own center, and only within a small (32px) edge margin choose a provisional edge anchor. Reject transformations outside the target instead of forcibly shifting sprites; the existing raw rectangle then remains. Explicit 100% identity and original resolution caps unchanged, still opt-in via RECOIL_UI_SCALE. Regression reproduces the actual traced rectangles and validates checked bounds. This is a safer experiment, NOT a completed semantic HUD/menu layout.
- [x] **P0 CPU/Blt evidence:** UI_SPRITE_ORIGIN now reports verified direct owner return above the generic wrapper; UI_SURFACE_LOCK/UNLOCK logs parent return. Bounded and trace-only. Need local trace with scale 100 and 200, including menu/briefing and gameplay (separate logs).
- [x] **P0 framebuffer persistence (runtime defect):** modern explicit render-resolution path now seeds guest color before GPU draws unless a successful guest color+depth clear was requested; one-shot pending clear flags consumed after successful scene, cleared on abort. Full viewport depth-only Clear supported by keeping guest color; color-only, partial or post-geometry clears remain unsupported (no shared nonuniform depth). `RECOIL_D3D2_DIAGNOSTIC=compose` enables normal explicit-clear-aware color composition even at original resolution, `clear` compares legacy implicit-clear behavior, existing `preserve` force override retained for isolated diagnosis. Retail-resolution default without explicit render override, software renderer, native acceleration/fallback unchanged. CPU writes before EndScene become the seed; GPU still clears depth independently as before. No claim of mid-scene CPU/GPU ordering or nonuniform depth import. Added pure policy/lifetime and synthetic GPU seed orientation/clip regression source. Modern composition adds guest decode/upload cost; previous 166.545 FPS baseline is not a measurement of this change.
- [ ] **P0 semantic anchoring / widened backgrounds and CPU HUD/fonts:** trace owner + map actual retail layout, hit-test and CPU pixel loops; the reference changelog describes GPU HUD rendering, flexible layout, scaled menus, and revised images; original assets retained. Existing experimental named-image widening did not fix gaps. Do not infer asset shape or copy reference HUD/data. Need UI origin traces and actual named image names/widths.
- [ ] **P0 menu/briefing/hitboxes:** reference documents left-aligned vertically centered menus, non-antialiased 100% text, scalable dialog/briefing and font selection; map retail widget layout and bounds together before applying transforms. Current experimental sprite scaling does not fix CPU text, menu hitboxes or preview. No global input scaling.
- [ ] **P0 transparency/occlusion:** reference reports a retail transparent polygon capacity issue and visibility defects, separate from runtime color-key/alpha and implicit color clearing. Existing key/filter fixes retained; no evidence yet for shared-world occlusion, depth retention or exact polygon cap patch. Preserve explicit depth/alpha/cull state; compare scene captures and reference retail behavior.
- [ ] **P0 Signal Lost and objectives:** no verified equivalent reference changelog entry for persistent Signal Lost; other objective panel/map/readout and camera/HUD state bugs are retail candidates. Need retail objective/lock text selection and call trace; no blind suppression of messages.
- [ ] **P1 camera FOV/projection and HUD map aspect:** reference calibrates FOV for new aspect groups and corrects independent X/Y map scale; no matching retail routine identified. TL coordinates already projected, so avoid scaling all 3D vertices.
- [ ] **P1 time and simulation:** reference describes 25 Hz-equivalent gameplay at up to 200 FPS and real-time weapon rates, damping, handling, heat/freezing, pickup motion, weather, AI, turret turning and mouse steering. Runtime frame cap only controls presentation/guest cadence; prove update step and time sources at 25/60/120 before changing simulation. No global sleep/time spoof or copied binary patch.
- [ ] **P1 weapons/AI/physics:** reference also describes collision nearest-hit and swept motion, underwater/mode handling, beam and projectile lifecycle, enemy targeting/range/activation, carrier/self-hit, fire timing, animation and pickup/reward issues. These are reported retail defects or fan changes, not confirmed runtime regressions. Need independent retail reproducer, routine mapping and synthetic regression per issue. Do not rewrite simulation architecture or change balance by assumption.
- [ ] **P1 input:** focus restoration, modifiers, mouse-only bindings, mouse steering, joystick axes/force feedback are reference retail candidates; compare runtime host events and original DirectInput/Win32 behavior first.
- [ ] **P2 audio/movie:** reference notes engine audio/channel sharing, objective ducking, sound state, audio device failure, movie/skip/focus and local codec issues. Validate existing compatibility providers on installed game; no bundled codec/music or ownership/media architecture changes.
- [ ] **Additional reference program fixes:** save/load lifecycle and validation, texture memory and display recovery, resource exhaustion/memory safety, difficulty and script crashes, network protocol/lobby, settings/localization and window behavior need distinct reproductions. New gameplay mechanics (brake, New Game+, reticle variants, aim assist, etc.) are features, not required compatibility fixes. Multiplayer protocol changes deferred; do not break retail compatibility. Older demo/OEM changes are not evidence of a defect in final retail.
- [ ] **Reference data sections:** mission geometry, visibility/placement/patrols, animation/model corrections, map outlines, sounds, revised HUD/32-bit images and true-color textures are data changes, not safe drop-in runtime fixes; do not distribute or reconstruct them. Deferred to separate mod support with lawful user-provided content.
- [ ] **Validation:** user runs all Rust/i686/EGL compilation and gameplay, no CI/Codex. Never touch main; only work/native-x86, every commit ends [skip ci]. Require legitimately acquired installed game.

```fish
git pull --ff-only origin work/native-x86
fish -n runtime/tools/play_recoil.fish
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test composition_ -- --test-threads=1
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test ui_sprite_rect -- --test-threads=1
env RECOIL_UI_SCALE=200 RECOIL_UI_TRACE=1 RECOIL_COMPOSITION_TRACE=1 RECOIL_SPRITE_OFFSET_FIX=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'UI_SPRITE_ORIGIN|UI_SCALE_BLT|UI_SURFACE_|COLOR_LOAD|VIEWPORT_CLEAR|UI_GEOMETRY|HUD_BLT' "$log" > /tmp/recoil-ui-composition.txt
```

Repeat with UI scale 100, then original 640x480 with diagnostic compose and without any diagnostic, then software (omit --hardware). Keep logs separate. Compare normal modern composition against explicit diagnostic clear/preserve. Benchmark uncapped separately with traces disabled and RECOIL_HW_PROFILE=1 RECOIL_HW_FRAMES=120; test menu interaction, mission briefing, HUD/background, depth/transparent world and Signal Lost. No local compile/test or actual FPS run performed in this batch.


### reRECOIL batch 2 — presentation/hitbox and focus input parity

Batch 1 pushed and verified as `8c0a48682729e118a90b824475caab5cd27968df`. Source audit found a separate host/runtime bug: direct SDL surface presents an aspect-fit picture, but only the native frontend (not the legacy menu or uncaptured cursor) previously inverted that mapping. The software SDL renderer already translates absolute events through its logical size. Shared integer aspect-fit rectangle and inverse transform now cover both host menu modes and uncaptured cursor, account for differing window/surface pixel dimensions, reject clicks in bars, and leave captured relative DirectInput motion alone. SDL relative-motion scaling is disabled on the software SDL presenter to match device delta semantics across presenter scale changes (SDL2 documentation: https://wiki.libsdl.org/SDL2/SDL_HINT_MOUSE_RELATIVE_SCALING and https://wiki.libsdl.org/SDL2/SDL_RenderSetLogicalSize). Original same-size coordinates are identity. Retail menu widget/HUD-specific scaling is still unimplemented.

- [x] Runtime direct-surface absolute mouse/hitbox mapping and bars; regression source exercises 640x480 identity, 1920x1080 letterbox, high-DPI window/surface mismatch, 4:3 window with 16:9 frame, boundaries and zero size.
- [x] Runtime input focus/menu transition: clear stale buffered key-down events instead of replaying them on next poll; synthesize releases for both held keys and queued transitions (guest may already have consumed earlier press), clear motion and button snapshots as before. Regression tests focus release, fresh press, and existing quick click buffering. Does not fix retail modifier-binding logic or every focus/movie skip defect.
- [x] Mouse sensitivity presentation dependency: request raw relative motion from SDL software renderer; no new multiplier, no change in guest timestep. User must compare software/hardware steering at matching and mismatched host/render resolutions.
- [ ] Retail frame-rate independent simulation and native game timer changes are still blocked on per-frame guest update and reference mapping. Existing provider QPC uses 100ns monotonic elapsed ticks / 10MHz frequency in live runtime; timeGetTime/GetTickCount use process-relative monotonic elapsed milliseconds. Do not change these providers to fake retail simulation time. At 25 FPS use baseline comparison for investigations; 60/120/uncapped behavior not proven simulation-equivalent.
- [ ] DirectSound review: existing PCM buffer copies/duplicates have independent state, format and length validation, queue-only SDL output and a no-driver return on failed audio device. No evidence yet of which retail engine/beam/ducking/movie behavior needs correction, so no speculative audio or codec patches.
- [ ] All remaining batch 1 items (semantic retail UI, fonts, wider background, briefing, Signal Lost, projection, actual simulation, game audio/movie and gameplay bugs) remain open pending local validation and mapped retail routines.

Validation in Fish (existing i686 SDL setup):
```fish
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test live_input_ -- --test-threads=1
fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --resolution 1920x1080
```
Test original render size in a 16:9 window, click native frontend and legacy menus at edges and center, resize, use Alt+Tab while pressing movement or mouse button, then return, verify no stuck controls. Repeat software and explicit 1920x1080 render size. Compare captured steering at different window sizes. Use previous batch's trace command (with scale 100 and 200), and compare 25/60/120 FPS missions by wall-clock travel, weapon/AI rate, objective time. No local compilation or test run; no new dependency, retail assets/binaries, or game architecture change, no CI/Codex, main untouched.


### reRECOIL batch 3 — original-mode guard and explicit depth clear priority

Batch 2 pushed and verified as `2c770474684437839f8e7ad002118cf3a4753ed6`. Follow-up source review found two boundary cases in batch 1: an explicit original-size render override (e.g. 1024x768) was classified as modern, and a successful full-viewport depth clear could still be replaced by an old uniform value from the attached guest depth surface.

- [x] Automatic composition now only activates for an explicit render resolution exceeding 1024x768 in either dimension. Original-size overrides retain legacy default; use diagnostic compose to request normal preservation there.
- [x] Successful explicit viewport depth clear wins over attached-surface import (depth remains 1.0); when no explicit depth clear occurred, keep existing uniform-depth import. This is limited to the existing deferred full-viewport pre-geometry clear model; arbitrary interleaved clears and nonuniform depth contents still unsupported. Expanded pure regression coverage.
- [ ] Retail historical known-issues follow-up: the published final-retail section specifically identifies Easy/Hard archive-only lookup fallback, effects-volume linear/log gain mismatch, pickup instance exhaustion, old CPU time precision/zero-delta motion, paletted uniform-transparency software errors, and script texture-scroll crashes. These are additional targeted reproduction candidates, not proven compatibility-layer failures. The provided retail executable contains no plain ASCII Signal Lost label; message lookup/resource path must be investigated rather than removing a guessed draw. No fallback behavior or ownership/media changes made.
- [ ] All pending items in prior checklists continue; no local test or gameplay execution. Use `composition_` test filter and the same Fish commands from batch 1, including explicit 1024x768 both with and without diagnostic compose. Only work/native-x86, no CI/Codex, user-owned installed game required.


### reRECOIL batch 4 — valid extended-video selector and indexed texture transparency

Starting HEAD: `95866973ac6233f815cfc47993c9ff753b222647`. Static comparative investigation: retail mode setters accept only 2..7; the layout setter's default branch writes zero to the selected-mode field. The existing extended-resolution hook wrote synthetic IDs 8..13, which can reach that invalid branch and skip retail menu selection logic. This is a runtime-introduced compatibility issue, not a demonstrated retail bug.

- [x] Extended render overrides retain a valid high-resolution retail selector (7) while both checked mode setters install the independently requested dimensions. Validate both original entry signatures before changing code; only modern explicit modes add the second hook. 800x600/1024x768 and default startup keep prior behavior. Regression covers all supported modes and rejects unknown ones. This is a candidate fix for inconsistent UI geometry, not proof of a Signal Lost fix. Validate mode changes/menu transitions, HUD and software/hardware parity locally.
- [x] GPU conversion now supports an explicitly keyed indexed 8-bit surface, testing the raw palette index rather than RGB equality; palette edits and guest writes invalidate decoded snapshots correctly. Padded rows, duplicate RGB entries, keyed/unkeyed snapshots and out-of-range keys covered. No new advertised texture capability, no asset changes, no changes to packed RGB565 hot path. DirectDraw software color-key blits already compare packed source bytes. Retail paletted uniform-transparency bug is separate and remains unverified.
- [ ] P0 semantic HUD/menu anchoring, CPU HUD/font scaling, weapon panel, rear view, briefing, guest hitboxes, Signal Lost, full-screen background and occlusion: not completed; use fresh caller/parent traces and compare render/logic dimensions. P1 simulation/projection and P2 remaining fixes still open; do not equate renderer changes with gameplay fixes. No local build/test run, no CI or Codex, no retail redistribution. Existing verified retail image guard and ownership requirements remain.

Fish validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test extended_render_modes_keep_a_valid_retail_selector` and same command with `indexed_texture_key_uses_index_and_preserves_palette_changes`. Compare explicit 1920x1080 at scale 100/200 with 1024x768 and original default; test menu transitions and both renderers.


### reRECOIL batch 5 — host timer phase and pre-clamp audio output gain

Batch 4 pushed as `0f83a5d04a0242cfc0379336f2cb4eeb072724ba`. Two independently identified provider defects are addressed; neither is a claim that the retail executable's frame-dependent game simulation has been corrected.

- [x] The interactive Win32 WM_TIMER pump now advances a late timer to the first future deadline on its original interval phase, coalescing missed deadlines rather than accumulating lateness or replaying stale ticks. Earliest due timer wins rather than lowest handle/ID. Keeps one timer message per empty queue/pump, existing minimum interval and uncapped presentation unchanged. Regression covers late, exact, early and long-stall deadlines. Verify menu/mission timers at 25/60/120 FPS and focus changes.
- [x] DirectSound host output volume now applies to the floating-point mixed bus before i16 saturation instead of reducing already-clipped samples. The per-buffer DirectSound dB/pan and primary-device gain remain unchanged. Regression mixes two loud opposite-polarity samples and checks half/full/mute gain. This fixes runtime output clipping only, not the retail effects-volume linear/log mapping defect from the changelog.
- [ ] Retail-specific simulation timing, physics, weapons, projectile, AI, turret, camera, weather, particles, animation and zero-delta fixes remain unverified; changing QPC, timeGetTime or global frame rate is not an evidence-backed replacement. Movie skipping/sound effects gain and the remaining P0/P2 checklist items still need mapped call sites and test evidence. No replacement assets, no ownership/media modifications, no CI/Codex or local test execution.

Fish filters: `live_timer_coalesces_missed_ticks_without_deadline_drift`, `directsound_host_gain_precedes_mix_saturation`. Run with the existing i686 interactive,d3d2-gpu-test features. Compare RECOIL_AUDIO_VOLUME=50 vs 100 and muted audio with simultaneous effects; no gameplay claims before validation.


### reRECOIL batch 6 — true-color texture alpha and mask semantics

Batch 5 pushed as `2aeb451a57790bed7200e920bb54fb92f756f6aa`. The DirectDraw GDI staging converter intentionally returns opaque BGRA; the hardware texture fallback previously reused it for 24/32-bit surfaces, discarding a declared alpha channel and ignoring nonstandard RGB masks. This is a runtime defect for those accepted surface descriptors; the original retail gameplay path is primarily 16-bit.

- [x] Hardware texture snapshots of RGB 24/32-bit surfaces now decode declared disjoint contiguous color masks, preserve alpha when declared, and support a packed source key on non-alpha surfaces. Validate backing span and key width, skip pitch padding, reject ambiguous combined native alpha + coverage key as with 16-bit. Independent implementation; no retail data or new capabilities advertised, no change to the common packed 16-bit upload/renderer or GDI window staging.
- [x] Regression tests include partial/zero/full alpha, keyed/unkeyed snapshots, padded rows, 24-bit keys and invalid mask layouts. Source reviewed only; user compilation and GPU validation pending.
- [ ] Comparative timer inspection: retail imports timeGetTime and QPC; the supplied reference additionally imports multimedia timer period APIs and uses different timing routines. Our provider already exposes process-relative monotonic time, which avoids wall-clock/Windows uptime dependence but does not repair guest float accumulation, zero-delta movement or simulation formulas. Do not patch generic time APIs or copy reference binary code. Existing MCI/AVI providers intentionally return unavailable/unsupported and the original fallback is preserved; actual playback requires design approval/new backend and user-owned media, not an invented success. No claim that movie skipping or pure retail physics fixes have landed.
- [ ] Remaining P0 HUD/weapon/rear-view/menu/briefing/CPU font scaling and semantic hitboxes, Signal Lost, full-screen background and occlusion need updated caller evidence at valid mode 7. Remaining P1/P2 checklist unchanged. No local compilation, no CI/Codex, no main changes.

Fish filter: `wide_texture_snapshot_respects_alpha_masks_and_source_keys`; run full i686 test suite and normal 16-bit software/hardware comparisons first.


### reRECOIL batch 7 — measured retail text DPI scaling

Starting HEAD `1f3178a3b71296031c9ce3b5cfa95e56e10863fe`. Comparative disassembly: retail direct CreateFontA return 0x4babf9 stores the text object's font, its two indirect creators at 0x4ba8c7 and 0x4baa36 clone a LOGFONT via GetObjectA, DrawTextA CALCRECT at 0x4bacdf feeds the text sprite allocation, and GetTextExtentPoint32A at 0x4bb31c feeds the object's position and bounds. The reference changelog describes scaled menus/briefings/fonts; the supplied reference binary also has separate text measurement and draw routines, rather than a presentation-only scale. These findings support scaling the actual retail font selection, not stretching its raster after layout.

- [x] Explicit high-resolution UI scale now reaches the verified retail text object's fresh font creation. Signed LOGFONT height, width (including zero automatic width), rounding and safe size cap preserved; indirect clones retain the measured size rather than multiplying again. Default/100% and unrelated GDI callers unchanged. Font scaling is configured on native startup only after existing retail image hash and resolution hook validation, so interpreter behavior remains unchanged. Both fallback bitmap and local system-font metrics/drawing receive the same font.
- [x] Generic sprite scaling now excludes the audited text-object draw returns 0x4bb4fe and 0x4bb527 when verified native font scaling is active; the checked wrapper origin is recovered for this exclusion as well as tracing. No stack inspection added to the normal default render path. Unknown draw origins remain unclassified; other sprites keep existing experimental policy. Regression invokes CreateFontA, GetObjectA, CreateFontIndirectA, GetTextExtentPoint32A and CALCRECT using deterministic bitmap metrics, checks exact dimensions and clone identity, unrelated callers, caps and owner classification. Not compiled/run here.
- [ ] P0 full semantic anchoring, bitmap-only HUD, weapon panel, rear view and CPU pixel loops remain open. Text sizes are now integrated with retail measurement but scaling long labels may affect fixed-size dialog bounds or overlap icons; check menu and briefing, click labels and buttons, software/hardware parity and 100/200% traces. No claim of a complete guest hitbox transform, smoothing, Signal Lost fix or full widescreen layout. Existing retail resource data unchanged; no bundled fonts/assets, no ownership bypass. No local compilation, CI or Codex.

Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test retail_text_font_scale_keeps_measurement_and_font_copy_consistent`; launch with prior 1920x1080 UI_SCALE=100 and 200, RECOIL_HUD_TRACE=1 and RECOIL_UI_TRACE=1; compare UI_FONT_SCALE, HUD_FONT_CREATE/RESOLVE, UI_SPRITE_ORIGIN, UI_SCALE_BLT and visual/click behavior. Disable system fonts with RECOIL_SYSTEM_FONTS=0 for comparison.

### Expanded reRECOIL batch 8 — HUD background loader coverage (source integrated, local validation pending)
- [x] P0 widescreen background hook: comparative retail disassembly shows the shared loader at 0x46d900 tries the archive at 0x46d904 (0x46dd30), then the fallback at 0x46d911 (0x46d940), before common normalization. The previous opt-in hook only covered the first call. Independently implemented signature-checked wrappers for both, preserving original loader order, null and allocation-failure behavior. Both signatures checked before changing either call.
- [x] P0 exact asset selection: retail archive lookup uses case-insensitive comparison; match the eight ASCII characters of topstrip/iconback case-insensitively and require a terminator. Widen only above 1024 pixels; original 640/800/1024 modes remain untouched. Owned packed indexed/16-bit buffers only; no new or replacement assets. Existing RECOIL_HUD_WIDEN opt-in and verified executable gate remain.
- [x] Regression coverage: synthetic executable page validates both rel32 call targets and rejects mismatching fallback without changing primary; x86 thunk smoke test exercises mixed case, indexed and packed pixels, original width, exact name and allocation failure. Helper tests cover original modes. Not compiled or executed in connector session.
- [ ] P0 verify real HUD strips, spacing and fallback selection in local gameplay at 1280x720/1920x1080 with RECOIL_HUD_WIDEN=1; auxiliary/compressed images, weapon/rear-view layout, CPU HUD widgets, menus and matching hitboxes remain separate and unverified. No claim that the visual HUD defect is resolved.
- [ ] P1/P2 remaining checklist unchanged: avoid speculative guest physics/timing patches until individual retail callers and local traces establish semantics. No architecture change, no retail binaries or assets committed.

### Expanded reRECOIL batch 9 — DirectDraw destination-key composition (source integrated, local validation pending)
- [x] P0 runtime transparency/occlusion defect: stored destination keys were ignored/rejected in Blt/BltFast. Implemented destination-key matching against existing destination pixels, alongside source-key rejection, in both paired row and clipped/stretch paths. Preserve original pixels, overlap snapshot, pitch padding, and unkeyed non-overlap fast copy. Fill+key combinations rejected; missing requested key returns DDERR_NOCOLORKEY.
- [x] DDSURFACEDESC destination key accepted at creation and both single-value keys returned by GetSurfaceDesc with corresponding flags. Existing SetColorKey/GetColorKey semantics retained; color ranges and override flags remain unsupported. Behavior checked against Microsoft DirectDraw API documentation (SetColorKey/BltFast), not copied third-party implementation.
- [x] Regression source: provider Blt/BltFast with both keys and missing-key error, clipped stretch, padding, and descriptor create/roundtrip. Not compiled or run here.
- [ ] No evidence yet of destination-key draw flags in the captured retail HUD path; this is a runtime API fix, not a verified fix for HUD transparency, 3D occlusion or Signal Lost. Local differential rendering tests still required. P1/P2 gameplay fixes remain deferred where no individual verified routine/caller or reproducible timing evidence exists; preserve existing architecture and defaults.

### Expanded reRECOIL batch 10 — Win32 DrawText accelerator width and raster semantics
- [x] P0 provider text layout: verified retail uses DrawTextA CALCRECT (0x400) and CALCRECT|NOPREFIX (0xc00) in its text-object routines. Existing implementation counted all ampersands as ink, inconsistent with Win32 default prefix processing. Implemented literal escaped ampersands, NOPREFIX, HIDEPREFIX, and measured accelerator positions across wrapping/CRLF; same layout feeds CALCRECT and both font renderers. Clipped measured-cell underline rendered on bitmap and system font paths. GetTextExtentPoint32A still measures literal bytes (correct separate API). No invented guest hitbox transformation.
- [x] Regression source runs wrapping and flags, CALCRECT width for the same marked string under both retail flag combinations, and checks actual fallback raster underline versus hidden mode. No local compilation or test execution here. Underline position is a cell-baseline approximation, not exact font-specific native metrics. No expanded DBCS/prefix-only support or retail text replacements.
- [ ] Local menu/briefing comparison still required, especially legacy labels at 100/200%, hitboxes, CPU-only HUD, fixed dialog geometry, Signal Lost and full semantic anchoring. P1/P2 individually mapped game defects remain pending per prior checklist; no speculative guest simulation changes, no architecture/ownership changes.

### Expanded reRECOIL batch 11 — verified-scale legacy Win32 menus and matching hitboxes
- [x] P0 host legacy Win32 menu overlay: scale font cell geometry, bar, popup, separators, margins and hit rectangles using the verified native UI scale (render size policy still caps original modes at 100%). Use one row layout for rendering, hover and click. Escaped ampersands occupy one cell and accelerator underline is rendered, using shared GDI prefix parsing. Existing frontend and raw relative mouse motion untouched.
- [x] P0 nested menus: fix stale submenu path when selecting a sibling; toggle an already open branch; flip nested popups left where needed and keep the popup origin in the viewport. Oversized menus still clip rather than scroll. Scaled framebuffer DrawMenuBar fallback uses same cell geometry; original-size framebuffer fallback retained. Only bar pixels are changed, packed surface padding and other pixels preserved by GDI conversion.
- [x] Regression source checks exact 200%/original-mode rectangles, edge hit-testing, escaped ampersand width, nested popup positions and sibling/repeated selection. Static comparative import check: both supplied executables use SetMenu and GetSystemMetrics, reference also imports GetMenu/GetCursorPos/ScreenToClient; its changelog describes scaled in-game menus/briefing. This batch fixes a runtime's independent legacy Win32 menu path, not those retail custom screens. No local build or tests.
- [ ] P0 retail custom menu/briefing/weapon panel/rear view/CPU HUD placement and hitboxes, Signal Lost, 3D occlusion remain open; require caller/geometry evidence. Do not treat host menu fixes as verified game screen fixes. P1/P2 remaining checklist unchanged. No architecture, ownership or assets changes. User runs local tests; no CI/Codex.
Fish filter: `legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path`. Compare original size and explicit 1920x1080 at RECOIL_UI_SCALE=100/200; test top/sibling/deep popup selection and edge clicks without changing raw captured steering.

### Expanded reRECOIL batch 12 — CPU/GDI framebuffer channel masks
- [x] P0 runtime color/fidelity: wide 24/32-bit GDI staging and presentation now decode declared RGB masks instead of assuming byte-ordered BGR; reject overlapping, sparse, missing or out-of-word masks. Preserve conventional BGR decode shortcut and existing SIMD RGB565 path.
- [x] CPU-drawn text/menu/DC writeback packs channels into the actual destination masks, preserves unused bits of changed wide pixels and native alpha/packed bytes of untouched pixels, plus pitch padding. A newly drawn GDI pixel uses the supplied staging alpha (normally opaque), not texture alpha blending. This completes the CPU counterpart of batch 6's wide GPU texture handling; original 16-bit paths are unchanged.
- [x] Regression source exercises swapped RGB byte order in 24/32-bit, non-byte-aligned 10:10:10:2, alpha and unused bits, padding and invalid masks. Not compiled/run; retail gameplay is predominantly 16-bit, so this is not evidence that it fixes Signal Lost or original HUD occlusion. Relevant to the changelog's true-color rendering feature without advertising new capabilities or copying assets.
- [ ] P0 custom CPU HUD loops, semantic anchor/weapon/rear-view layouts, game menu/briefing hitboxes and Signal Lost remain open. P1/P2 checklist remains unchanged where individual routines/callers are unmapped. User tests with `directdraw_wide_dc_honors_masks_and_preserves_padding_and_unused_bits`; compare original 16-bit parity. No architecture, licensing, CI/Codex or main changes.

### Expanded reRECOIL batch 13 — DirectSound partial PCM unlock
- [x] P2 runtime audio defect: DirectSound Unlock reports bytes actually written, which may be less than the reserved Lock region (Microsoft IDirectSoundBuffer::Unlock contract). Previous provider required exact lengths and rejected legitimate partial streaming updates. Accept bounded counts for each original pointer, including zero-byte commits; read both ranges before publishing to shared PCM snapshot. Reject changed pointers/oversized counts without clearing the lock or altering PCM.
- [x] Regression source covers wrapped region partial commits, invalid count/pointer preserving snapshot and lock, duplicate lock exclusion, playback through shared duplicate storage and zero-byte commit. No local compilation/run. Host queue architecture, original buffer formats, gain and playback timing unchanged.
- [ ] This is a DirectSound provider fix, not proof of fixing reference changelog retail sound-group bursts, linear/log effects gain, focus recovery, movie skip or MCI/AVI playback. Both supplied binaries reference DSOUND.dll and use MCI/AVI imports; reference also imports timeBeginPeriod. Existing unavailable-device/media fallbacks retained. No fabricated success, media/ownership bypass, new architecture or redistributed assets. Remaining P0/P1/P2 checklist still open where evidence is missing. Fish filter: `directsound_unlock_commits_only_written_bytes_in_both_wrapped_regions`.

### Expanded reRECOIL batch 14 — native bitmap atlas font DPI (integrated, unverified locally)
- [x] P0 comparative retail evidence: the font-only call at 0x46f0ab invokes the generic image loader, then the caller applies its font key flag and parses glyph columns at 0x46f130. Both the measurement routine at 0x46f260 and raster loop at 0x4c7f00 use those parsed glyph rectangles plus the same image height/space metrics. The reference changelog explicitly scales bitmap HUD/menu text at modern modes. Independently scale the owned packed 16-bit atlas BEFORE the retail parser, not individual glyphs or a finished text sprite; both dimensions use the verified effective UI percentage and the source column/key values are preserved by nearest-neighbor sampling.
- [x] Native startup installs a checked rel32 wrapper at this single call site only when UI scale exceeds 100, reusing existing executable-page patch/guest CRT allocation design. Original modes and 100%, interpreter, user installation, and unrelated image loaders stay unchanged. Validate dimensions, pitch, ownership, packed format and absent auxiliary buffers; unknown layout, null or allocation failure leaves original image intact. Publish fully initialized replacement before freeing original. No replacement assets or copied reference code.
- [x] Regression source invokes the actual x86 wrapper using a synthetic two-row keyed-column atlas and stub guest allocator: 150% rounded 3x2 to 5x3, both axes, exact packed colors/column separation, original width/height preservation at 100%, unsupported flags, OOM and null loader. Not compiled/run. No claim that all retail font images meet the strict header guard or that the original parser succeeds after scaling on actual assets; test menu, briefing and HUD at 100/150/200% with user-owned installation. In particular the parser derives space from atlas width, so spacing may differ slightly from exact scale; fixed-size caller rectangles still need local validation.
- [ ] P0 full semantic HUD anchoring, weapon and rear-view panels, custom menu/briefing hitboxes, Signal Lost and 3D occlusion still open. P1/P2 game-specific simulation/audio/script bugs need individual routine evidence and local parity runs. No architecture changes or CI/Codex. Fish filter: `font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load`; launch with prior UI flags and look for NATIVE_BITMAP_FONT_SCALE. If glyph parser errors or text overlaps, revert to UI_SCALE=100 for clean comparison.


