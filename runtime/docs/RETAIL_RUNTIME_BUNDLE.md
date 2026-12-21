# Retail runtime dependency extraction

Date: 2026-12-21
Branch: runtime/v0-bootstrap
Scope: static extraction and dependency audit only. No CI and no game execution.

## Source media

The uploaded `data1.cab` is an InstallShield cabinet with signature `ISc(` and common-header version `0x01000004`. Its cabinet descriptor is at file offset `0x200`. The file table has 19 directory entries and 228 file entries.

A small independent extractor was implemented against the InstallShield v0/5 descriptor layout and chunk format documented by the open-source unshield implementation:
- File descriptors: name offset, directory index, flags, expanded/compressed sizes, data offset.
- Compressed file data is a sequence of little-endian 16-bit chunk lengths followed by raw DEFLATE streams.
- Each chunk was decoded with raw DEFLATE (window bits `-15`).
- Every selected file's expanded byte count exactly matched its descriptor.

The extracted retail `Recoil.exe` is byte-identical to the separately uploaded executable:
- Size: 1,254,912 bytes.
- SHA-256: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.

## Original retail runtime files

Extracted from `data1.cab` into the temporary analysis directory `/tmp/recoil-retail-runtime`:

| File | Expanded bytes | SHA-256 |
|---|---:|---|
| `mfc42.dll` | 940,304 | `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1` |
| `MSVCP50.DLL` | 565,760 | `91cd76f9fa3b25008decb12c005c194bdf66c8d6526a954de7051bec9aae462a` |
| `MSVCRT.DLL` | 277,776 | `e390b0529fb9ee1214bb68302a4658b578134d92ab76bc5eb48f3badd843d210` |
| `MSVCRT20.DLL` | 253,952 | `4b3b86420b99341d00b2e55c6273f54e40595978c0c671c8d2f9430a075634ee` |
| `MSVCIRT.DLL` | 70,656 | `9717c95654d34a8e78d712f9c5a3aa82351ec04c6318e7b4aca9e6a4ad701a34` |
| `MSVFW32.DLL` | 129,536 | `4cbdbf180f4619916e181c7d62bcdd38e46845c56a9699e23bace922ec0635c5` |
| `WS2_32.DLL` | 55,808 | `a3f2a139587f8f1f69028ebc30ab3fd3a833bb87c6fc3e2a133b3e917953add0` |
| `WS2HELP.DLL` | 5,120 | `6844f59273a8cbb0c89476cf5c6c16aaa01ca28bfcac29b23e36d0c241ab86cb` |
| `a3dapi.dll` | 201,216 | `ca101adcea647aa7753dce6e736dfa1fc468ef8f1ab383be8dc0fc58f0fc4162` |
| `messages.dll` | 75,776 | `1a58760503771208b16cb46c4872746e8fc61252cb6c80629af14d9fffcd8993` |

Also extracted installer utilities `Uninst.dll`, `regsvr32.exe`, and `recoil3dfx.exe`. The complete table is available in the analysis-session extraction output; temporary files are not committed to this repository.

## MFC42 import compatibility

The retail executable imports 193 MFC42 ordinal symbols. The extracted retail MFC42 export table contains every one of those required ordinals: **193/193 present, zero missing**.

Retail MFC42 metadata:
- PE timestamp: 1997-06-09 23:45:41 UTC (from PE COFF timestamp).
- Optional-header image version: 4.21.
- Imports: MSVCRT, KERNEL32, GDI32, USER32.

This removes a major uncertainty: the exact MFC42 binary shipped with the game is available and satisfies the executable's static ordinal-import requirements. It does not prove that all MFC calls can execute under the current runtime, nor that its dependencies are fully emulated.

## DirectX 6 redistributable

The uploaded `REDIST.tar.gz` includes the DirectX 6 redistributable. Extracted to `/tmp/recoil-retail-runtime/directx6`:
- `DPLAYX.DLL` (215,824 bytes)
- `DDRAW.DLL` (310,544 bytes)
- `DSOUND.DLL` (134,928 bytes)
- `DINPUT.DLL` (175,616 bytes)
- `D3DRM.DLL` (437,008 bytes)

These are retail-era DirectX DLLs, not modern host replacements. Their own imports were enumerated; they depend on Windows system modules such as NTDLL, KERNEL32, USER32, ADVAPI32, WINMM, GDI32, VERSION, and RPC runtime. They have not been loaded or executed by the Rust runtime.

## Relevance to the runtime loader

The current `boot-probe` implementation can map explicitly supplied native PE32 modules at their preferred image bases and bind primary-executable ordinal imports to native guest export addresses. It also binds each native module's imports to already-registered providers or explicit unimplemented traps. It currently supports ordinal imports for native-module resolution; forwarders are rejected.

The retail MFC42 is a strong first candidate for `--module MFC42.DLL=/path/to/mfc42.dll`, because the primary executable's 193 ordinal imports all exist in this exact DLL. Before a future boot-probe run, the runtime should still validate:
1. Native MFC42 preferred base and section ranges do not collide with the main image or other mapped modules.
2. MFC42's own imports bind to real bootstrap providers where required; unimplemented traps must not be mistaken for usable APIs.
3. MFC42's required data exports and code exports are correctly classified.
4. Any import of `MSVCP50.DLL` is serviced by a compatible provider; the existing bootstrap provider should be checked against the exact retail DLL before assuming compatibility.
5. The full primary executable IAT is bound before entrypoint execution.

## Status

- Static cabinet extraction: PASS for selected files; exact expanded sizes.
- Retail Recoil.exe hash match: PASS.
- Retail MFC42 ordinal coverage: PASS, 193/193.
- DirectX 6 runtime candidates found: PASS.
- Rust runtime compilation in this container: unavailable (no cargo/rustc).
- Guest execution: NOT RUN.
- CI: NOT RUN, per user instruction.

No boot success is claimed.


## Preferred image bases and mapping geometry

The following PE headers were read from the extracted binaries. These are preferred image bases and SizeOfImage values, not proof that the current runtime successfully maps or initializes these modules:

| Image | Preferred base | SizeOfImage | Preferred VA interval |
|---|---:|---:|---:|
| Recoil.exe | `0x00400000` | `0x003c9000` | `0x00400000–0x007c9000` |
| MFC42.DLL | `0x5f400000` | `0x000ed000` | `0x5f400000–0x5f4ed000` |
| DPLAYX.DLL | `0x5e080000` | `0x00037000` | `0x5e080000–0x5e0b7000` |
| DINPUT.DLL | `0x70000000` | `0x0002e000` | `0x70000000–0x7002e000` |
| MSVCRT.DLL | `0x78000000` | `0x00048000` | `0x78000000–0x78048000` |
| MSVCP50.DLL | `0x780c0000` | `0x0008d000` | `0x780c0000–0x7814d000` |
| WS2_32.DLL | `0x7a000000` | `0x00012000` | `0x7a000000–0x7a012000` |
| A3DAPI.DLL | `0x10000000` | `0x00035000` | `0x10000000–0x10035000` |
| DDRAW.DLL | `0xbaaa0000` | `0x00053000` | `0xbaaa0000–0xbaaf3000` |
| DSOUND.DLL | `0xbeaf0000` | `0x00024000` | `0xbeaf0000–0xbeb14000` |

These preferred intervals are mutually non-overlapping in the sampled set and do not overlap Recoil.exe. This is encouraging for the current fixed-base native-module loader, which does not yet perform general base relocations. The complete module set and every additional dependency must still be checked before mapping. The interval endpoints above are exclusive.


## Retail entrypoint to MFC application dispatcher

Static disassembly of the exact extracted `Recoil.exe` identifies the first framework boundary:

1. PE entrypoint is `0x004c6140`.
2. It calls the Visual C++ CRT startup helpers through IAT slots including `__set_app_type` (`0x004cc57c`), `__p__fmode` (`0x004cc580`), `__p__commode` (`0x004cc584`), `_adjust_fdiv` (`0x004cc588`), and `__setusermatherr` (`0x004cc58c`). It initializes the two CRT mode globals at `0x00779ab8` and `0x00779abc` to `0xffffffff` before proceeding.
3. The startup stub at `0x004c81c0` forwards four WinMain-style arguments to IAT slot `0x004cc3e0`. That slot is MFC42 ordinal `#1576`.
4. In the retail MFC42 at preferred base `0x5f400000`, ordinal `#1576` resolves to RVA `0x8743`, VA `0x5f408743`, inside executable `.text`.
5. That MFC function calls helper `0x5f40839d`, which records the WinMain parameters into the global `CWinApp` instance and runs MFC initialization. It then obtains the application object and calls its virtual methods at vtable offsets `+0x8c`, `+0x58`, and `+0x5c`, corresponding by behavior to the application initialization/instance/run sequence, before MFC cleanup.

The call graph strongly identifies ordinal `#1576` as the MFC WinMain dispatcher (AfxWinMain-style path). This is an analysis of the exact retail binary, not an assumption based only on the ordinal number. It means the first important native-code execution after CRT setup is the real MFC framework, which in turn calls back into the guest `CWinApp` object through its vtable. Therefore, successfully mapping/binding MFC42 is necessary but not sufficient: the guest application object's vtable methods and all MFC APIs they reach must also be executable in the runtime.

The current Rust `boot-probe` command has a native-module loading path that can bind primary executable ordinal imports to native guest export addresses. Its implementation is not compiled or executed in this container, so the call chain above is static-only.



## First MFC dispatcher dependency cross-check

The MFC42 import slots reached in the first dispatcher path were cross-checked against current bootstrap registrations:

| Retail MFC42 import | Role in inspected path | Current runtime provider |
|---|---|---|
| SetErrorMode at MFC IAT 0x5f4cf2ac | MFC startup helper | Registered in bootstrap KERNEL32 |
| GetModuleFileNameA at 0x5f4cf198 | Reads module path during MFC startup | Registered in bootstrap KERNEL32 |
| _mbsrchr at 0x5f4cf0d8 | MFC path/string helper | Registered in bootstrap MSVCRT as CrtMbsRchr |

The broader retail MFC42 import table contains functions that are not currently registered and will therefore be represented by the runtime's unimplemented-import traps. Examples include CreateSemaphoreA, WaitForMultipleObjects, GetPrivateProfileStringA, _beginthreadex, _except_handler3, and __dllonexit. This is not yet proof that the first AfxWinMain path calls them; it identifies likely later compatibility work. The current design is appropriately fail-closed: a missing provider must stop visibly rather than silently pretending to implement the API.

The MFC42 dispatcher at ordinal #1576 uses the SetErrorMode import, calls internal MFC startup, and then dispatches through the guest application vtable. The first game-specific vtable method and its imports should be audited before treating the native MFC mapping as sufficient.

## MFC startup path and first application callback trace (2026-12-21)

The exact retail MFC42 path was followed further from ordinal #1576:

- 0x5f408743 is the AfxWinMain-style entry. It calls 0x5f40839d and, on successful MFC initialization, calls the current application's vtable slot +0x8c at 0x5f40876d. It then conditionally calls slots +0x58 and +0x5c at 0x5f40877b and 0x5f408786.
- The first slot +0x8c is the CWinApp InitInstance callback by MFC CWinApp vtable layout. Its actual target is read from the live guest object's vtable, not hardcoded.
- 0x5f40839d calls SetErrorMode, stores WinMain parameters into the current application object, and calls 0x5f408400.
- 0x5f408400 reaches these imported APIs in the inspected startup path: KERNEL32!GetModuleFileNameA (IAT 0x5f4cf198), MSVCRT!_mbsrchr (0x5f4cf0d8), MSVCRT!_strdup (0x5f4cf084), KERNEL32!lstrcatA (0x5f4cf244), KERNEL32!lstrcpyA (0x5f4cf334), and KERNEL32!FindResourceA (0x5f4cf254).
- The non-DLL initialization branch at 0x5f4087ab also calls KERNEL32!GetCurrentThreadId (0x5f4cf240) and USER32!SetWindowsHookExA (0x5f4cf55c).
- Each of those imports has an explicit provider registration in the current bootstrap registry. This is provider-presence evidence, not proof that the provider's behavior is fully compatible or that the guest path has executed.

A focused trace was added to runtime/src/cpu.rs (commit f5e10d7049aa072d3fab9220e4d77b8bc55a681f). With RECOIL_MFC_TRACE=1, the interpreter logs entry into retail MFC42 ordinal #1576, the live CWinApp object/vtable/+0x8c callback target immediately before dispatch, entry into that actual callback target, and return from the callback to the MFC dispatcher.

This trace is independent of RECOIL_EIP_TRACE, so it avoids a full per-instruction dump. Example Fish command:

```fish
env RECOIL_MFC_TRACE=1 cargo run --release -- boot-probe /path/to/recoil.dat --module MFC42.DLL=/path/to/retail/mfc42.dll --max-steps 1000000
```

The --module loader maps native PE32 modules at preferred bases, rejects overlap with the primary image or other modules, binds exact primary ordinal imports to native guest exports, and binds module imports to registered providers or fail-closed traps. No MFC import is treated as implemented merely because its trap has an IAT address.

**Validation status:** instrumentation is committed but not compiled or executed in this container (no Rust toolchain). The exact retail MFC42 was statically inspected only. No CRT-to-MFC execution, MFC callback entry, or game boot is claimed. No CI was triggered.

## Corrected CWinApp callback order and global app initializer (2026-12-21)

Correction to the previous section: the virtual callback at vtable +0x8c is CWinApp::InitApplication, not InitInstance. The retail MFC42 AfxWinMain sequence at 0x5f40876d, 0x5f40877b and 0x5f408786 is:

- +0x8c: InitApplication; call returns at 0x5f408773.
- +0x58: InitInstance; call returns at 0x5f40877e.
- +0x5c: Run; call returns at 0x5f408789.

The runtime trace was corrected and expanded in commit 5584f2a4e808f02788006b9f9b1738be7c118212. RECOIL_MFC_TRACE=1 now resolves and reports each slot from the live vtable, logs each callback's actual entry, and logs its return EAX. The first Recoil application callback to verify is InitApplication.

The executable's C++ initializer table spans 0x004da000..0x004da0b4. Its first non-null initializer is 0x004c8214, which enters 0x004c8201 and 0x004c81d8 with ECX=0x0056cc28. The helper calls MFC ordinal #1168 (IAT thunk 0x004c5d50; retail MFC42 VA 0x5f401083) and writes application-state fields at offsets +0x14 and +0x1040 on the object returned by that MFC accessor. This statically ties the initializer to the application state; the live callback trace must still confirm the actual object address and vtable.

Before the first application callback, MFC's helper at 0x5f4087ab installs a thread-specific WH_MSGFILTER hook using USER32!SetWindowsHookExA with callback 0x5f402d34 and the current thread ID. The runtime provider currently returns a synthetic nonzero hook handle and stores the hook tuple; it does not implement Windows hook delivery. That is enough to model the immediate handle-registration result, but it is not a complete hook implementation and may become relevant once the message loop runs.

**Validation status:** the corrected trace and initializer/hook analysis are static-only. No callback has been entered by execution. No CRT/MFC execution or boot success is claimed; no CI was triggered.
## Complete imported-API inventory before InitApplication (2026-12-21)

Following the direct MFC helper calls and the nested resource helper 0x5f402b7d gives the following external imports before MFC dispatches the first application callback:

| API | MFC IAT VA | Runtime provider |
|---|---:|---|
| KERNEL32!SetErrorMode | 0x5f4cf2ac | KernelSetErrorMode |
| KERNEL32!GetModuleFileNameA | 0x5f4cf198 | KernelGetModuleFileNameA |
| MSVCRT!_mbsrchr | 0x5f4cf0d8 | CrtMbsRchr |
| MSVCRT!_strdup | 0x5f4cf084 | CrtStrdup |
| KERNEL32!lstrcatA | 0x5f4cf244 | KernelLstrcatA |
| KERNEL32!lstrcpyA | 0x5f4cf334 | CrtStrcpy (registered as KERNEL32!lstrcpyA) |
| KERNEL32!FindResourceA | 0x5f4cf254 | KernelFindResourceA |
| USER32!LoadStringA | 0x5f4cf800 | UserLoadStringA |
| KERNEL32!GetCurrentThreadId | 0x5f4cf240 | KernelGetCurrentThreadId |
| USER32!SetWindowsHookExA | 0x5f4cf55c | UserSetWindowsHookExA |

The resource helper looks up RT_STRING (type ID 6) and then calls LoadStringA; the existing provider parses the executable's PE string-table resources. The app's WinMain instance handle is recorded by MFC and the runtime's module-path table maps the main image base to C:\\Recoil\\Recoil.exe.

The SetWindowsHookExA call is made by MFC helper 0x5f4087ab before InitApplication. It requests WH_MSGFILTER (-1), callback 0x5f402d34, no module handle, and the current thread ID. The current provider creates a synthetic nonzero handle and records the hook tuple; it does not deliver the hook callback. This is a known semantic gap for later message-pump behavior, not an unresolved import on the immediate pre-InitApplication path.

All listed imports are registered in the bootstrap registry. This inventory establishes static provider coverage only; it does not establish that the provider implementations have been executed against retail MFC42 or that the first callback is reached.
## Provider coverage regression guard (2026-12-21)

Commit f5318196ecb9e2b3ba4886aa4a03c601f34f5b87 adds the unit test mfc_pre_initapplication_imports_have_explicit_bootstrap_providers. It asserts that all ten external imports identified on the static path before InitApplication resolve to their intended explicit bootstrap provider registrations, including the slightly non-obvious KERNEL32!lstrcpyA -> CrtStrcpy registration. This is a future compile/test guard; it has not been run because cargo/rustc are unavailable and CI remains disabled by request.
## Clarification: MFC state wrapper versus CWinApp object (2026-12-21)

Further instruction-level tracing distinguishes the MFC state accessor result from the actual application object. At 0x5f408751, AfxWinMain uses EAX+4 as the CWinApp object pointer (ESI); the virtual calls later use ESI as `this`. The MFC accessor at 0x5f401083 returns a state wrapper whose +4 field is the application object, rather than the CWinApp object directly. The corrected RECOIL_MFC_TRACE=1 now logs both values at 0x5f408751 (`MFC_CURRENT_APP_STATE state=... app_object=...`) and then logs the same live app object/vtable at each callback dispatch.

The global initializer at 0x004c8214 passes ECX=0x0056cc28 through 0x004c8201 to 0x004c81d8. The latter calls the MFC state accessor and writes offsets +0x14 and +0x1040 on the returned state wrapper; it does not visibly dereference the passed ECX. Therefore 0x0056cc28 is only the initializer's `this` value, not yet proven to be the CWinApp object. Do not conflate it with the app object read from [state+4].

Commit 5ff8d1957336576ccb575d7ed3f2b80da8b0544b adds the state-wrapper/app-object trace. This remains static instrumentation; no execution has yet confirmed the runtime values.
## Distinguish framework callbacks from Recoil overrides (2026-12-21)

An MFC virtual dispatch is not automatically a Recoil-owned callback. CWinApp::InitApplication (+0x8c) may resolve to the inherited MFC42 implementation if Recoil does not override it; InitInstance (+0x58) and Run (+0x5c) must be classified independently. Commit 92fc2e53581309380f52f5997bf8aff943cc3e70 changes the trace labels to MFC_APP_CALLBACK_* and classifies each resolved target by mapped image interval (Recoil.exe, MFC42.dll, or other). This avoids claiming that a framework-owned default method is a Recoil override.

The state trace logs both the MFC state wrapper and the actual callback object pointer read from state+4. The callback dispatch trace then logs the object's vtable and the selected method address. The first Recoil-owned callback is the earliest phase whose resolved target falls in the Recoil.exe image interval; it may be InitApplication or a later phase.
## MFC startup string-resource fallback (2026-12-21)

The nested MFC resource helper at 0x5f402b7d requests RT_STRING (type 6), block ID 3585, for string ID 0xe000. The exact retail Recoil.exe resource tree has only one RT_STRING block, ID 13; it does not contain block 3585. The exact retail MFC42 resource tree has 43 RT_STRING blocks, including block 3585. That block is 62 bytes and contains an empty string at index 0 (the requested ID 0xe000), plus other MFC format strings.

The helper first tries the current application resource handle, then traverses MFC's resource-handle chain. The MFC42 binary therefore contains the requested fallback block. The exact chain's live selection still needs execution confirmation, but the resource data itself is present and readable through the current mapped-module resource providers: KernelFindResourceA and UserLoadStringA accept a module base and use the PE resource directory of that mapped image.

This is a concrete reason to map the exact retail MFC42, beyond its 193/193 ordinal export coverage. Static only; no claim that the runtime has executed the resource fallback.
### Empty-string behavior caveat

Although MFC42 contains block 3585, the requested index 0 (string ID 0xe000) is empty. The helper tests the LoadStringA return value and continues its fallback path when the result is zero. Therefore the resource block's presence proves the lookup is structurally possible, not that this first lookup succeeds or terminates the fallback. The current UserLoadStringA provider returns zero for this empty string, matching the Win32 API contract; the rest of the resource-chain traversal still needs runtime validation.
## Native MFC42 DLL process-attach path (2026-12-21)

The native-module loader previously mapped MFC42 and bound its imports but did not execute the module entrypoint. That was insufficient: the exact MFC42 PE entrypoint is RVA 0x6c92, VA 0x5f406c92, and its DLL_PROCESS_ATTACH path performs CRT initialization and MFC module initialization before Recoil.exe reaches AfxWinMain.

Static process-attach call path:

- MFC42 entrypoint 0x5f406c92 receives DLL_PROCESS_ATTACH (reason 1).
- CRT attach helper 0x5f406f4b allocates the DLL on-exit table, calls MSVCRT!_initterm over 0x5f4c8000..0x5f4c8100, and the MFC initializer callbacks register cleanup functions through MSVCRT!__dllonexit.
- MFC attach helper 0x5f4070c0 initializes MFC module state, invokes helper 0x5f40839d, traverses MFC resource state, obtains the system directory, constructs the optional MFC42LOC.DLL path, and attempts LoadLibraryA.
- The MFC initialization helper can install a thread-specific WH_MSGFILTER hook through GetCurrentThreadId and SetWindowsHookExA. The current hook provider returns a synthetic handle and records the hook; it does not deliver callbacks.
- MFC42 has no TLS data directory/callbacks. It is mapped at its preferred base, so its relocation directory is not applied.

The MFC CRT initializer table has 63 non-null entries. Its first initializer wrappers reach __dllonexit. A fail-closed trap here would prevent MFC DLL attach, so the runtime now has an explicit MSVCRT!__dllonexit provider. It appends callback pointers to the DLL-owned guest table, grows the table using guest allocation when full, updates the guest begin/end pointers, and frees the old allocation after a successful growth. Unit test dllonexit_appends_callback_and_grows_guest_table covers the growth path.

GetSystemDirectoryA was also missing from the bootstrap registry and is now implemented with the compatibility path C:\\Windows\\System32, including Win32 required-size behavior for a short buffer. MFC then attempts to load MFC42LOC.DLL from that directory; the current LoadLibraryA provider returns NULL because that optional localization DLL is not in the mapped module set. The inspected MFC attach path stores this optional handle and continues.

Implementation commits: ef0e7aa adds GetSystemDirectoryA; 1a0cb52 assigns its aligned provider address; e6aaf87 implements __dllonexit; 22dfcdb adds the GetSystemDirectoryA provider test; 69dac11 adds the __dllonexit table-growth test; bdfb27f adds a bounded guest stdcall call boundary; a85c028 invokes native module DLL_PROCESS_ATTACH before the primary EXE entrypoint; b66a20e handles a DLL return at the final allowed instruction.

The loader invokes each explicitly supplied native module entrypoint with (module_base, DLL_PROCESS_ATTACH, non-null process-startup marker) before the primary executable entrypoint. The auto-side-loaded messages.dll is passed a null reserved argument. It checks the DLL entrypoint's nonzero return and stdcall stack cleanup, then restores the pre-call CPU register state while preserving guest memory and CRT changes. This is a controlled guest call boundary, not a full Windows loader implementation.

**Validation status:** code and regression tests are committed but not compiled or run (no cargo/rustc in this container). No MFC DLL attach execution, no CRT initializer execution, no first application callback, and no boot success are claimed. No CI was triggered.
### Process-attach execution boundary and regression coverage

The bounded guest stdcall helper runs a native module entrypoint until it returns to the primary executable entrypoint, then verifies stdcall stack cleanup and restores the pre-call CPU register state while retaining guest memory/CRT mutations. The boot probe now invokes mapped native module entrypoints with DLL_PROCESS_ATTACH before starting Recoil.exe. The process-attach reserved argument is a non-null main-image-base marker for explicit native dependencies and null for the auto-side-loaded messages.dll. This models the static-versus-dynamic distinction; it is not a complete Windows loader contract.

Regression coverage added: `get_system_directory_a_writes_windows_system_path_and_reports_required_size`, `dllonexit_appends_callback_and_grows_guest_table`, and `bounded_guest_stdcall_restores_loader_state_after_dll_return`. The provider inventory test is now named `mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers`.

Relevant exact commits: GetSystemDirectoryA provider `ef0e7aa400e2e53e3e2bb4b2874737b292e690b8`; aligned provider address `1a0cb52b3d2ea6e19a5f9527945d711cc684b5da`; GetSystemDirectoryA test `22dfcdb7d91da5688f9754b0b720eea17f1caf05`; __dllonexit implementation `e6aaf87c854463e3382b844bcfdaea3ef9c06fff`; unique __dllonexit provider address `1cb2da3457f24b2a6b4e28fe6a5c9aad529fd9e4`; __dllonexit table-growth test `69dac116e49f803b8060eebc02591778ca06a67a`; bounded call boundary `bdfb27f0a980eca3643e965a4e0820f5d1896bdd`; native DLL attach invocation `a85c02896ae32fdd7889aeb172fdea5d1a4402db`; return-boundary edge case `b66a20eef69adb5918cb6831802e3651913e4936`; bounded-call test `294d61f341d6d220c6c6910693dbd1e1b48eef27`.
### Additional CRT and KERNEL32 imports reached during MFC attach

Follow-up call-graph inspection of MFC helpers 0x5f401000, 0x5f401494 and 0x5f401624 found additional direct imports on the process-attach path: KERNEL32!TlsAlloc, TlsGetValue, TlsSetValue, TlsFree, InitializeCriticalSection and LeaveCriticalSection, plus MSVCRT!memcmp. All are already implemented in the bootstrap registry. The provider coverage test now asserts these registrations as well as the entrypoint's GetSystemDirectoryA/LoadLibraryA path and the MFC CRT `_initterm`/`__dllonexit` path.

This is static call-graph coverage; no MFC DllMain has yet executed under the interpreter.
### MFC CRT initializer import coverage: locale, window and GDI APIs

Disassembly of all 63 non-null `_initterm` callback targets (the complete range 0x5f40770f..0x5f4081ea) found additional imported APIs used during MFC42 process attach: KERNEL32!GetOEMCP, GetCPInfo, GetVersion, GetProcessVersion, GetCurrentThread, GetCurrentThreadId, InitializeCriticalSection and LeaveCriticalSection; USER32!RegisterWindowMessageA, GetSystemMetrics, GetDC, ReleaseDC, GetSysColor, GetSysColorBrush, RegisterClipboardFormatA and LoadCursorA; GDI32!GetDeviceCaps; and MSVCRT!memcmp. The previous TLS APIs are also reached through the MFC module-state helpers.

Providers added for GetOEMCP (437), GetCPInfo (single-byte OEM/ANSI code pages plus UTF-8 sizing), GetProcessVersion (the Recoil image's 4.0 subsystem version), RegisterWindowMessageA, GetSysColor, GetSysColorBrush and RegisterClipboardFormatA. Registered message and clipboard-format names receive stable per-process IDs in the 0xC000..0xFFFF range. System color brushes are cached synthetic GDI brush handles. GetDC(NULL) now creates a desktop DC, allowing the MFC initializer to call GetDeviceCaps(LOGPIXELSX/LOGPIXELSY) and ReleaseDC.

The MFC import-provider regression test now covers these APIs along with the previously audited CRT, TLS, critical-section, hook and AfxWinMain startup imports. Dedicated tests cover CPINFO contents, stable registered IDs, system colors, desktop DC behavior and release. `GetVersion`'s provider comment was corrected: 0x08930005 encodes Windows 2000 5.0 build 2195, not NT 4.0. `GetProcessVersion(0)` returns 0x00040000, matching Recoil.exe's PE subsystem version 4.0.

All of this remains static/provider-level validation. The MFC initializer callbacks have not executed under the guest interpreter.
### Implemented MFC initializer APIs and provider semantics

The additional provider implementations are deliberately bounded to the values used by the retail initializer path:

- `GetOEMCP` returns 437; `GetCPInfo` supports the default ANSI/OEM aliases, 437, 1252 and UTF-8 sizing, writing a 20-byte CPINFO record.
- `GetProcessVersion(0)` returns 0x00040000, matching Recoil.exe's PE subsystem major/minor version 4.0; the current process pseudo-ID 1 is also accepted.
- `RegisterWindowMessageA` and `RegisterClipboardFormatA` allocate stable IDs from 0xC000 through 0xFFFF in separate per-process namespaces.
- `GetSysColor` supplies the classic system palette used by MFC's initializer; `GetSysColorBrush` caches synthetic brush handles for those colors.
- `GetDC(NULL)` now returns a synthetic desktop DC; `GetDeviceCaps` supplies 96 DPI for LOGPIXELSX/Y, and `ReleaseDC` releases that handle.

Regression tests now cover these provider behaviors and the complete set of imported APIs observed in the MFC CRT initializer table. The providers are not a complete implementation of USER32/KERNEL32/GDI32; unobserved APIs remain fail-closed.
## First Recoil-owned CWinApp callback and final constructor vtable (2026-12-21)

The complete Recoil app constructor is wrapper 0x0042dfa0, not the inner constructor alone. CRT initializer 0x0042de20 calls 0x0042de30, sets ECX=0x004f3ca8, and jumps to 0x0042dfa0. The wrapper calls inner constructor 0x00442c70, which invokes MFC42 ordinal 561 / CWinApp base constructor and temporarily writes vtable 0x004d2020. It then constructs embedded members at +0x160, +0x1a0, +0x1d8, and +0x208, and finally writes vtable 0x004d09e0 to [this] at 0x0042e043. The 0x004d2020 table is intermediate only.

The MFC base constructor stores this in the current thread-state wrapper at [wrapper+4]. AfxWinMain (MFC ordinal 1576, target 0x5f408743) retrieves that pointer and dispatches:
- +0x8c = 0x004c5cfc (MFC InitApplication).
- +0x58 = 0x0042e520 (actual first Recoil-owned callback, InitInstance).
- +0x5c = 0x00442d00 (Recoil Run).
- +0xb8 = 0x0042e110 (Recoil helper).

Actual InitInstance 0x0042e520 first calls 0x0042e990 (single-instance RecoilClass guard), then performs resource/subsystem setup. At 0x0042e5e6 it calls helper 0x004429d0. That helper calls MFC42 ordinal 2621, then at 0x004429dc calls the app vtable slot +0xb8. With the final vtable 0x004d09e0, the target is 0x0042e110, not _purecall. The target allocates a 0x230-byte object and calls constructor 0x00430250, which installs vtable 0x004d1140 on that object.

The earlier purecall prediction at 0x004429dc was an intermediate-vtable false positive. Keep MSVCRT!_purecall fail-closed for genuine calls, but do not treat this software-payload helper call as a purecall or patch the vtable. The runtime trace should confirm the live object and final vtable; no guest execution or boot claim is made.
## Fail-closed MSVCRT purecall provider (2026-12-21)

Commit e2d5e258a237530f71a5a13429900819f1f8d8d6 registers MSVCRT!_purecall as an explicit fail-closed provider at synthetic guest address 0x7ffe040c. It returns DispatchError::PureVirtualCall with the guest return site; it never returns a fake zero or pretends the callback succeeded. A unit test verifies the exact error and return address. This makes the suspected CRecoilApp InitInstance slot +0xb8 failure explicit if execution reaches it.

The provider/test change is not compiled or executed in this environment. No claim that the purecall is reached or that the app callback completes.
## Purecall IAT dispatch regression test (2026-12-21)

Commit 80fde4e93f9fcf5154eb3a04946f7d5dbf9dd320 adds a CPU-level regression test that executes an indirect IAT call to the registered MSVCRT!_purecall provider. It asserts a PureVirtualCall error with return site 0x00401006 and verifies EIP, ESP, and instruction count remain unchanged. This complements the dispatch-level unit test. Source tests remain unrun because this environment has no Rust toolchain.
## Launcher versus game payload (2026-12-21)

The Westwood archive contains a separate 73,728-byte `Westwood/RECOIL/Recoil.exe` launcher (1998 timestamp), not the 1,254,912-byte MFC game payload analyzed above. Its adjacent `recoil.lcf` says `RUN = . recoil.dat`; `recoil3dfx.lcf` says `RUN = . recoil3dfx.dat`. The launcher imports `LoadLibraryA`/`GetProcAddress`, references `Patchw32.dll` and RTPatch entry points, and searches a `patches` directory before launching the configured payload. The registry InstallPath points to this small launcher. The uploaded `/mnt/data/Recoil.exe` hash matches the large cabinet payload, not the small launcher. Therefore `boot-probe` should target the large PE payload (installed under the `.dat` name), not the 73 KB launcher. The actual installed payload hash should be compared when the user's PC is available, because the launcher may apply an RTPatch before execution.

The cabinet also contains a separate 1,271,296-byte `recoil3dfx.exe` payload (1999 timestamp, SizeOfImage 0x004d0000). Its CRecoilApp vtable at 0x004d60c8 has +0x8c -> MFC thunk 0x004c946c, +0x58 -> Recoil InitInstance 0x00442a20, +0x5c -> Recoil Run 0x00442d50, and +0xb8 -> 0x004c9a60 -> MSVCRT!_purecall. Its InitInstance calls the +0xb8 slot at 0x00442a2c as well. The software payload's complete constructor installs final vtable 0x004d09e0, whose +0xb8 slot is 0x0042e110; it does not share this intermediate-vtable purecall observation. The 3Dfx payload's inspected vtable snapshot has a +0xb8 purecall target, but its complete constructor path needs the same final-vtable audit before treating that as reachable. Account for possible launcher-applied patches.

Commit 2d010f555e2e609eba77e05293158c5f104c7d48 extends the focused trace to the 3Dfx payload's InitInstance call site 0x00442a2c as well as the software payload's 0x004429dc.
## MFC callback trace resolves import thunks (2026-12-21)

Commit fe143eaafd10cb1ea3f80d357ed751d13ff764c7 improves RECOIL_MFC_TRACE callback-entry reporting. If a vtable entry points to an x86 `FF 25 [IAT]` thunk, the trace now follows the one-hop IAT target and reports both the thunk and resolved guest address, so an MFC method reached through a Recoil import thunk is not mislabeled as Recoil-owned code. This matters for the +0x8c InitApplication slot; the +0x58 InitInstance slot can then be classified by its actual target.
## InitApplication dispatch trace classification (2026-12-21)

Commit 5eb58d02b66f764e6a28c8f8c0955a469bdb7eff also resolves the +0x8c InitApplication thunk at dispatch time, not only at callback entry. Its dispatch line now reports both raw callback thunk and resolved MFC42 target, avoiding the misleading `image=Recoil.exe` label for the import stub.
## Guest module path now preserves payload filename (2026-12-21)

Commit a4317c516d8a41dfcec837493ecb73145e009367 removes the hardcoded guest path `C:\\Recoil\\Recoil.exe`. `probe_file` now derives the filename from the supplied host payload path and reports a guest path under `C:\\Recoil\\`. Probing `recoil.dat` therefore exposes `C:\\Recoil\\recoil.dat` to GetModuleFileNameA rather than falsely reporting Recoil.exe. The directory remains a synthetic default; exact installed guest path can be made configurable if the startup path proves directory-sensitive.
## Explicit guest module path option (2026-12-21)

Commits a1fc2249e0106b1eb0309b1794350e57cebe2aac and 7f10a8f0bb8bbc59afb137f7342f67331fd8439c add `boot-probe --guest-path WINDOWS_PATH`. The default remains `C:\\Recoil\\<input basename>`, but the exact installed path can now be supplied so GetModuleFileNameA and related path-sensitive startup code see the intended Windows path. Example:

```fish
env RECOIL_MFC_TRACE=1 cargo run --release -- boot-probe /path/to/recoil.dat --guest-path 'Z:\\home\\user\\games\\Reco\\recoil.dat' --module MFC42.DLL=/path/to/mfc42.dll --max-steps 1000000
```

The example path is illustrative; use the actual installed payload path. Host file access still uses the input file path/asset root.
## Native DLL process-attach ordering (2026-12-21)

The current `probe_file` path does more than map MFC42: after binding imports and constructing the guest module/path state, it calls each explicitly loaded native module's PE entrypoint with `(module_base, DLL_PROCESS_ATTACH, reserved)` before entering the primary Recoil payload. Explicit startup dependencies receive a non-null process-startup reserved marker; the optional `messages.dll` side-load is treated as a dynamic load with null reserved. A zero DllMain return aborts the probe. Therefore MFC42's own CRT/DllMain initialization and static initializer table are part of the planned startup path, not skipped. Its imported CRT/Win32 calls must resolve through bootstrap providers or fail-closed traps. This is source-level behavior only; it has not been compiled or executed here.
## Launcher patch behavior caveat (2026-12-21)

The 73 KB launcher references `Patchw32.dll`, `RTPatchApply32@12`, and a `patches\\*.%s` search pattern before it starts the configured `.dat` payload. No patch archive/file was found in the supplied Westwood tarball; the supplied cabinet contains the base software and 3Dfx payloads. This does not rule out updates already applied in the user's installed directory or downloaded later by the launcher. Consequently, the raw cabinet payload's vtable bytes are authoritative only for that base payload; the installed `recoil.dat` hash remains necessary to determine whether a patch changed the callback path.

## Retail MSVCRT __dllonexit allocation-growth semantics (2026-12-21)

The exact redistributable MSVCRT was extracted from the supplied `REDIST.tar.gz` and inspected read-only:

- SHA-256: `e11e3ede579dddca1f8b7507d51f4ec13bcb419b1ab9b6e993fb7acfe5200553`.
- Image base: `0x78000000`.
- `__dllonexit`: export ordinal 86, RVA `0x361a`, VA `0x7800361a`.

Disassembly of `0x7800361a` establishes the table growth contract:
- Reads `*begin`, calls the CRT allocation-size helper (the `_msize` path), and computes used bytes as `*end - *begin`.
- If allocation capacity is greater than used bytes, appends the callback and advances `*end` by four.
- Otherwise requests `capacity + 0x10` bytes through the CRT reallocation helper, copies/retains the existing table, updates `*end` to the new base plus used bytes and updates `*begin` to the new base, then appends the callback.
- With both pointers initially null, the zero-capacity path requests a 16-byte allocation. The function returns the callback pointer and uses plain `ret`, consistent with cdecl rather than callee argument cleanup.

The guest provider initially used a conservative 0x80-byte first allocation and geometric doubling. Commit `7579fea9c7db0af67f134d12f5902fa1047939ce` changes that policy to match the retail `+0x10` growth increments while preserving the runtime's guest-owned allocation/copy/free model (the provider does not pass host pointers into guest memory). The growth regression fills a 0x10-byte table with four callbacks, appends a fifth, and asserts the table grows to 0x20 bytes with all four old entries preserved; the null-table test asserts the first allocation is 0x10 bytes.

This is a source-level correction based on exact retail MSVCRT disassembly. It has not been formatted, compiled, or tested locally; no CI or guest execution was run. It does not establish the MFC42 DLL attach path or Recoil callback reachability.


### MSVCRT's own onexit globals confirm the null-table startup state

The same retail MSVCRT image's `_onexit` export provides an independent cross-check:

- `_onexit`: ordinal 386, RVA `0x3938`, VA `0x78003938`.
- Its body reads the table begin pointer from `0x78040618` and the table end pointer from `0x78040614), calls the allocation-size helper on the begin pointer, and appends a callback by writing through end and advancing the end global.
- The PE `.data` section has VirtualSize `0x6760` and SizeOfRawData `0x4c00`. Both globals (RVAs `0x40614` and `0x40618`) lie in its virtual zero-fill tail, so their initial mapped contents are zero.
- The `atexit` export at RVA `0x22220` calls `_onexit` and converts its result to the standard success/failure result.

This proves that the exact retail CRT's process-global onexit table begins as a null begin/end pair before first registration. It corroborates the empty-pair case already implemented for `__dllonexit`; it does not identify MFC42's separate per-DLL begin/end globals or replace the need to trace the exact addresses passed by MFC's initializer wrappers.


## Exact MFC42 per-DLL onexit table and __dllonexit callsite (2026-12-21)

The supplied InstallShield `data1.cab` was parsed using its version-0 file descriptors and 16-bit-length chunked raw-DEFLATE streams. The exact cabinet member is `mfc42.dll` (file descriptor index 160):
- Expanded size: `0x000e5910` (940,304 bytes).
- Compressed size: `0x00075d17` (482,583 bytes).
- Data offset: `0x0266a10e`.
- 92 compressed chunks; extracted SHA-256: `f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1`.
- PE image base `0x5f400000`, entrypoint RVA `0x6c92` / VA `0x5f406c92`, SizeOfImage `0x000ed000`.

Static disassembly establishes the exact MFC42 per-DLL onexit storage and argument order:

1. MFC's CRT attach helper is `0x5f406f4b`. On process attach, branch `0x5f406f8b` pushes `0x80` and calls IAT slot `0x5f4cf148`, which is imported `MSVCRT.dll!malloc`.
2. It stores the returned table base at `0x5f4cefd8`, writes a null first entry at `[base]`, then copies the same base into `0x5f4cefd4`. Thus:
   - `0x5f4cefd8` is the per-DLL table-begin pointer global.
   - `0x5f4cefd4` is the per-DLL table-end/next-free pointer global.
   - Both initially contain the same `malloc(0x80)` result.
3. It then pushes end `0x5f4c8100` and begin `0x5f4c8000` and calls `0x5f407709`, the MFC `_initterm` wrapper.
4. The registration wrapper at `0x5f407738` loads the callback from `[esp+4]`, then pushes `0x5f4cefd4`, `0x5f4cefd8`, and the callback, in that order. It calls `0x5f40775d`, a tail jump through IAT `0x5f4cf018` to `MSVCRT.dll!__dllonexit`.
5. Under cdecl right-to-left argument passing, the actual `__dllonexit` arguments are therefore:
   - arg1: callback pointer
   - arg2: address `0x5f4cefd8` (begin-pointer global)
   - arg3: address `0x5f4cefd4` (end-pointer global)

Both globals are inside MFC42's writable `.data` section's virtual zero-fill tail: section VA `0xc8000`, VirtualSize `0x6fdc`, SizeOfRawData `0x3e00`; their RVAs are `0x8efd4` and `0x8efd8`. They are written before the initializer table runs, so the first MFC `__dllonexit` call sees a preallocated 0x80-byte table with begin == end, not a null pair.

This resolves the previously open MFC42 per-DLL argument/global question. The empty-pair provider case remains useful for other CRT users and is independently confirmed by MSVCRT's own zero-filled `_onexit` globals. The MFC-specific hot path is the preallocated 0x80-byte case; retail MSVCRT grows a full table by `capacity + 0x10`, now matched by the provider.

A targeted regression in `runtime/src/dispatch.rs` models the exact MFC sequence: invoke the guest `malloc(0x80)` provider, initialize begin/end globals to the returned base, invoke `__dllonexit(callback, &begin, &end)`, and assert the same base is retained, the callback is stored, and end advances by four. Commits: `c94d36ec23bb422169a27697abdac20262b905c1` and `3febcd4780404ed3d20a4f04f2271683024eba6f`.

**Validation:** this is exact static analysis of the supplied retail cabinet member and MSVCRT import thunks. The new regression has not been compiled or run; no guest execution or CI was performed. This proves the static MFC CRT onexit contract, not that MFC42 DllMain completes in the emulator.


## MFC42 DllMain post-CRT attach path and provider requirements (2026-12-21)

Further disassembly of the extracted MFC42 image closes the next part of the pre-`AfxWinMain` audit.

### DllMain ordering

The PE entrypoint is `0x5f406c92`. For `DLL_PROCESS_ATTACH` (reason 1), the wrapper:
1. Calls the optional callback stored at `0x5f4cbc50`, if non-null.
2. Calls CRT attach helper `0x5f406f4b`. This allocates the 0x80-byte per-DLL onexit table, runs the 63-entry `_initterm` range `0x5f4c8000..0x5f4c8100`, and increments the attach count.
3. Calls MFC module initializer `0x5f4070c0`.
4. Returns success if those calls succeed.

The CRT attach helper's process-detach branch is distinct: it walks the onexit callbacks in reverse, frees the table, and clears the begin global. Do not confuse this detach path with process attach.

### MFC module initializer

`0x5f4070c0` performs the following relevant setup:
- Calls `0x5f406de8` / MFC state helpers and initializes the module/thread-state structures.
- Initializes MFC TLS through `0x5f407603`: calls `KERNEL32!TlsAlloc` via IAT `0x5f4cf200`, stores the TLS index, then calls `InitializeCriticalSection` via `0x5f4cf1fc`.
- Creates a thread-state allocation through `0x5f406e22`, which calls `KERNEL32!LocalAlloc(0x40, size)` via IAT `0x5f4cf1f8`; the first thread-state block requested by `0x5f408679` is `0x1090` bytes. Flag `0x40` is `LMEM_ZEROINIT`.
- Uses `TlsGetValue` / `TlsSetValue` to obtain and populate thread state. `GetModuleFileNameA`, `_mbsrchr`, `_strdup`, critical-section helpers, `lstrcatA`, and `lstrcpyA` are used while constructing MFC state.
- Calls `SetErrorMode(0)`, then `SetErrorMode(previous | 0x8001)`.
- Builds `C:\\Windows\\System32\\MFC42LOC.DLL` using `GetSystemDirectoryA` and three `lstrcatA` calls (`\\MFC42`, `LOC`, `.DLL`), then calls `LoadLibraryA`. The returned handle is stored; there is no failure branch on a zero handle, so MFC42LOC remains optional.
- Calls `SetWindowsHookExA(-1, 0x5f402d34, 0, GetCurrentThreadId())` through IAT `0x5f4cf55c`. The current provider returns a synthetic handle and records the hook but does not deliver hook callbacks. This is sufficient to model registration for the DllMain return path only; later message-driven hook behavior remains unsupported.

The `0x5f408517` extension-module walk uses the thread-state linked-list head at `[thread_state+0x2c]`. The fresh thread-state constructor at `0x5f4086c5` zeros that field before the walk, so the first-attach list is empty unless some prior initialization populated it.

### Provider coverage audit

The existing explicit provider inventory covers the path's CRT, KERNEL32, and USER32 dependencies. The test `mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers` was expanded in commit `231d4ce2a63ac4182ae261a6e68c7a9fe7401b5e` to include `LocalAlloc`, `LocalFree`, `EnterCriticalSection`, and `DeleteCriticalSection` alongside the previously listed providers.

Static audit only: no compile, tests, guest DllMain execution, MFC InitApplication, or Recoil callback was performed. The synthetic hook remains a known limitation and must not be represented as real callback delivery.


## Correction: software-payload InitInstance uses the final CRecoilApp vtable (2026-12-21)

The prior purecall note inspected intermediate vtable 0x004d2020. Complete constructor wrapper 0x0042dfa0 replaces it with final vtable 0x004d09e0 at 0x0042e043. Final +0x58 is 0x0042e520 (actual InitInstance), and final +0xb8 is 0x0042e110. Function 0x004429d0 is a helper called from InitInstance at 0x0042e5e6, not the first application callback. Its call at 0x004429dc resolves to 0x0042e110. The old 0x004c62f0 purecall target belongs to the intermediate vtable and is not the final software app path.
## Static object-identity chain from CRT construction through MFC AfxWinMain (2026-12-21)

1. CRT initializer 0x0042de20 -> 0x0042de30 sets ECX=0x004f3ca8 and enters complete constructor 0x0042dfa0.
2. Inner constructor 0x00442c70 calls MFC ordinal 561 / CWinApp base constructor at 0x5f408201, which stores this at [thread-state wrapper+4] and temporarily installs 0x004d2020.
3. The complete constructor builds embedded members and writes final vtable 0x004d09e0 at 0x0042e043.
4. Recoil WinMain wrapper 0x004c81c0 calls MFC ordinal 1576 / AfxWinMain at 0x5f408743. AfxWinMain retrieves the app pointer from [wrapper+4] and dispatches +0x8c, +0x58, +0x5c.
5. Final slots are +0x8c=0x004c5cfc, +0x58=0x0042e520, +0x5c=0x00442d00, +0xb8=0x0042e110.
6. Actual InitInstance 0x0042e520 calls helper 0x004429d0; the helper's indirect call at 0x004429dc resolves to 0x0042e110.

This resolves the software-payload purecall hypothesis: it came from the intermediate constructor vtable, not the final app vtable. Static trace values still need live confirmation.
### Runtime trace records the final software-app vtable and helper target

Commit 3187a0d92fca79d05fbd00ffd8f96a4bfdf4705f extends RECOIL_MFC_TRACE at 0x004429dc and 0x00442a2c. It logs ECX, EAX, the independent [ECX] vtable value, slot +0xb8, and any decoded purecall IAT slot/target.

Expected static values at helper callsite 0x004429dc: object 0x004f3ca8; EAX and [object] vtable 0x004d09e0; slot target 0x0042e110; no purecall IAT slot (iat_slot=0, iat_target=0). AfxWinMain's dynamic callback trace should report InitInstance at 0x0042e520. These are static expectations only; the trace has not been executed.


## Recoil InitInstance direct import surface and exit-path providers (2026-12-21)

The final software-payload InitInstance entry is 0x0042e520. Static disassembly of 0x0042e520..0x0042e990 identified these direct imported calls:
- USER32 LoadIconA (IAT 0x004cc668), LoadCursorA (0x004cc60c), and UnregisterClassA (0x004cc638).
- GDI32 CreateSolidBrush (0x004cc068).
- MSVCRT sprintf (0x004cc5c4).
- KERNEL32 OutputDebugStringA (0x004cc0b4), GetLastError (0x004cc0dc), FormatMessageA (0x004cc0f4), LocalFree (0x004cc0fc), and ExitProcess (0x004cc0ec).

The successful InitInstance path branches around the ExitProcess call; it is a fatal initialization-error path. UnregisterClassA is used by the Recoil cleanup/ExitInstance path at 0x0042e930 after the app's main loop.

Commit 51a41e4de40f894cf135cc4fd5c141a11c2025f adds explicit providers for the two previously missing imports:
- KERNEL32 ExitProcess is fail-closed as DispatchError::GuestProcessExit { exit_code }, so guest termination never terminates the host process.
- USER32 UnregisterClassA accepts either an ANSI class-name pointer or an atom, validates the HINSTANCE, refuses to unregister while a live guest window still references the class, and removes the class on success.

Commit 57c793c22de9be85a0b8e15646ff7a219019152e fixes the NUL-terminated class-name fixture and keeps one CRT state in the ExitProcess test. New tests cover the Recoil InitInstance import inventory, class unregister semantics, and guest ExitProcess fail-closed behavior.

Validation: source was re-fetched and the new provider branches/registrations/tests were inspected. No Rust compile, formatting, tests, guest execution, or CI was run. The first Recoil callback remains unexecuted.


## Recoil InitInstance indirect imports and MESSAGES.DLL dependency (2026-12-21)

A fresh read-only disassembly of the uploaded retail software payload (/mnt/data/Recoil.exe, PE32 image base 0x00400000) extends the earlier direct-IAT audit of InitInstance at 0x0042e520.

### Indirect import calls found

The earlier list of direct FF 15 [IAT] calls was incomplete because two USER32 functions are loaded from the IAT into registers and invoked indirectly:

- 0x0042e607: loads IAT slot 0x004cc660 into EBX. The executable import table identifies it as USER32!MessageBeep.
- 0x0042e60d: loads IAT slot 0x004cc664 into EBP. The executable import table identifies it as USER32!MessageBoxA.
- Error branches at 0x0042e700 and 0x0042e715 call those registers respectively. The path then calls KERNEL32!ExitProcess at 0x0042e71f / 0x0042e8e0. These are failure-reporting paths; they are not on the successful initialization branch.

The runtime already has UserMessageBeep and UserMessageBoxA providers. The regression recoil_initinstance_imports_have_explicit_providers previously covered only the direct calls and ExitProcess. Commit 94d4117b5aec48794956102065e19304e69baca0 adds inventory assertions for both USER32 functions and for the dynamic loader calls below. This is a test-coverage change only; no new provider implementation was required.

### MESSAGES.DLL is required by the base payload's successful InitInstance path

The same function contains a dynamic-load helper call that the earlier direct-import inventory did not classify:

1. At 0x0042e5fc, Recoil sets up its message-module initialization state.
2. At 0x0042e602, it loads the address of the NUL-terminated string MESSAGES.DLL (0x004dcbc0) into ECX and calls helper 0x004a5ad0.
3. The helper calls KERNEL32!LoadLibraryA through IAT slot 0x004cc0b8.
4. If loading succeeds, it calls KERNEL32!GetProcAddress through IAT slot 0x004cc0bc with the export-name string DDERR_NODDROPSHW at 0x004e2ff8. It stores the returned address, but the helper's Boolean return is determined by whether LoadLibraryA succeeded; it does not reject a missing export at this point.
5. Back in InitInstance, test eax,eax at 0x0042e613 branches to the error/report/ExitProcess path at 0x0042e61b if the DLL could not be loaded. The success path continues at 0x0042e727.

The cabinet-extracted messages.dll is 75,776 bytes with SHA-256 1a58760503771208b16cb46c4872746e8fc61252cb6c80629af14d9fffcd8993. The runtime's probe_file already auto-side-loads a lowercase messages.dll found beside the payload, maps its exports, and invokes its DLL_PROCESS_ATTACH with a null reserved argument (dynamic-load model). The LoadLibraryA provider normalizes the guest DLL name and resolves it from the loaded module map; GetProcAddress looks up the named export in that module's export map.

**Correction to earlier wording:** messages.dll is optional to the probe's loader setup, but it is not optional for the base software payload's successful InitInstance path. If the sidecar is absent beside the payload, the guest takes its own error path and calls ExitProcess. Keep the payload and messages.dll together in the same host directory for the automatic side-load. Do not pass it as an ordinary --module dependency unless the loader's reserved-argument semantics are deliberately changed: the automatic side-load correctly uses reserved=0.

### Current provider and validation status

- LoadLibraryA and GetProcAddress were already implemented and registered; the InitInstance inventory test now guards them.
- MessageBeep and MessageBoxA were already implemented and registered; the InitInstance inventory test now guards them.
- This is static disassembly and source review. The new test has not been compiled or run; no Rust format/build/test, CI, MFC attach, InitApplication, or InitInstance execution is claimed.


## InitInstance video-media probe and Windows path casing (2026-12-21)

A deeper disassembly of the successful Recoil InitInstance path found a second required host asset after the MESSAGES.DLL load:

- At 0x0042e749, Recoil passes drive type 5 and a pointer to the string video\intro_01.avi at 0x004dcb74 to helper 0x004a59e0.
- The helper calls KERNEL32!GetLogicalDriveStringsA (IAT 0x004cc164), iterates the synthetic C:\ and D:\ roots, and calls KERNEL32!GetDriveTypeA (IAT 0x004cc160).
- For a DRIVE_CDROM result (5), it builds the candidate with sprintf format %s%s and calls MSVCRT!_stat (IAT 0x004cc508).
- The runtime's synthetic drive provider identifies D:\ as a CD-ROM drive. _stat strips the drive prefix and resolves the relative asset beneath the payload directory.
- If _stat finds D:\video\intro_01.avi, the helper returns success and InitInstance continues at 0x0042e789. If not, the function takes its error-reporting branch.

The supplied Video.tar.gz contains the directory Video/ with intro_01.avi (capital V). The guest path uses lowercase video. The old host lookup joined that lowercase path directly, which fails on case-sensitive Linux filesystems even when the correct retail asset is present.

### Case-insensitive guest path resolution

The runtime now has resolve_case_insensitive_path, which walks path components and matches existing host entries using ASCII case-insensitive comparison while preferring an exact-case path when present. It is used for:

- runtime scratch paths and the map_guest_path helper;
- CRT file opens and Win32 CreateFileA path resolution;
- MSVCRT _stat and _access asset checks.

This preserves the guest's Windows path semantics without renaming or modifying retail assets. New regressions:
- crt_stat_resolves_windows_asset_paths_case_insensitively creates Video/intro_01.avi and verifies that guest D:\video\intro_01.avi succeeds through _stat.
- open_guest_path_reads_case_insensitive_retail_asset verifies that the same lowercase guest path opens the uppercase host directory's file.

The InitInstance provider inventory was also expanded to cover the call graph reached through helpers and register-indirect IAT calls: KERNEL32 LoadLibraryA, GetProcAddress, GetLogicalDriveStringsA, GetDriveTypeA; MSVCRT _stat and strncpy; USER32 MessageBeep and MessageBoxA. These providers already existed; the regression list now protects their coverage.

**Asset layout requirement:** place the extracted Video/ directory alongside the payload (the runtime uses the payload's parent directory as asset_root), and keep messages.dll beside the payload as documented above. This establishes the file-presence prerequisites only; it does not claim video decoding/playback or a successful InitInstance execution.

**Validation status:** the source and regression changes are remote commits. cargo fmt, cargo test, cargo build, CI, and guest execution have not been run in this continuation.


## InitInstance archive bootstrap: detail.zrd and zbd\zrdr.zbd (2026-12-21)

Static disassembly of the path after the video-media probe shows the next archive bootstrap dependency:

- At 0x0042e7ea, InitInstance enters its resource/bootstrap sequence. It calls the OS-version helper at 0x0040c370, initializes internal containers, registers the zbd extension, and registers the relative search path ..\data\common\zrdr.
- At 0x0042e871, it calls 0x00407700. That helper first asks the archive/resource manager for detail.zrd.
- If that lookup fails, InitInstance calls 0x0048d210 at 0x0042e87a with EDX=1 and ECX pointing to the NUL-terminated path zbd\zrdr.zbd (0x004dcb4c).
- 0x0048d210 creates an archive object and calls 0x004a61d0 to open the supplied path. The file helper uses KERNEL32!CreateFileA (IAT 0x004cc130), GetFileSize (0x004cc14c), SetFilePointer (0x004cc144), ReadFile (0x004cc134), and CloseHandle (0x004cc0e4) to validate/read the archive header and contents.
- On successful archive registration, InitInstance calls 0x00407700 again. The manager can then resolve detail.zrd from its registered archive set. If this second lookup still fails, the guest builds the resource-0x901 diagnostic and exits through its error path.

The runtime already implements the required file and CRT providers. The regression recoil_initinstance_imports_have_explicit_providers now also guards the nested archive-loader dependencies: GetVersionExA, FreeLibrary, CreateFileA, ReadFile, CloseHandle, SetFilePointer, GetFileSize, _splitpath, _strdup, strtok, realloc, malloc, and free. These were provider-inventory additions; they do not claim those paths have executed successfully.

### Asset layout expected by the retail code

The retail path literal is zbd\zrdr.zbd, so with the current asset_root mapping the archive should be available at:

- payload directory / zbd / zrdr.zbd
- payload directory / Video / intro_01.avi
- payload directory / messages.dll

The uploaded standalone /mnt/data/zrdr.zbd is the M1-specific archive for zbd/m1/zrdr.zbd, not the root zbd/zrdr.zbd required by this InitInstance fallback. Its SHA-256 is a9c5224c85b96c2537246a30a13075522a723ecb9e09d8c1a61c82e649e7743c. The root archive is a separate, larger payload in data1.cab; see the resolved archive note below. The case-insensitive host resolver now allows the uppercase Video directory from Video.tar.gz to satisfy the lowercase guest video path. The archive file itself is opened through the same case-insensitive asset path resolver.

**Evidence boundary:** this is static disassembly and source inspection only. The archive open/read provider path has not been executed in the guest. No claim is made that detail.zrd was found, that zrdr.zbd was accepted, or that InitInstance returned TRUE.



### Resolved detail.zrd source: root and mission archives are different

The earlier uncertainty came from confusing two distinct files with the same basename. The InstallShield data1.cab contains multiple zrdr.zbd payloads:

- File index 95: directory zbd, filename zrdr.zbd, expanded size 794,432 bytes, compressed size 106,832 bytes, data offset 6,207,694. This is the exact root archive opened by Recoil's literal path zbd\zrdr.zbd.
- File index 98: directory zbd\m1, filename zrdr.zbd, expanded size 390,567 bytes, compressed size 54,274 bytes, data offset 7,142,422. This is byte-for-byte identical to the user-uploaded /mnt/data/zrdr.zbd (SHA-256 a9c5224c85b96c2537246a30a13075522a723ecb9e09d8c1a61c82e649e7743c). It is the Mission 1 archive, not the root archive.

The root file was extracted from InstallShield data1.cab using the version-0 file table and its 2-byte-length-prefixed raw-DEFLATE chunks. The extraction matched the descriptor's expanded size exactly. Its SHA-256 is 72affea4bdffde5e841d853d177d24ae0aa5baf8e541f9f73901b7872796ac68.

The root archive's trailing footer reports version 1 and 127 members. Its directory table begins at offset 775,628 and uses the retail 0x94-byte record stride. Member index 4 is detail.zrd, with data offset 35,400 and size 2,190 bytes. This exactly satisfies the name requested by the retail lookup:
- 0x4a65d0 scans the 0x94-byte records and compares the name at +0x08 using _stricmp.
- 0x4a6630 returns the member's size and seeks the archive file handle to its data offset.
- The previously uploaded M1 archive has 149 members and no detail.zrd; that was the wrong same-basename archive for this root lookup.

Thus the retail fallback path zbd\zrdr.zbd has a grounded source in the supplied installer, and the detail.zrd member is present. This resolves the static asset-source uncertainty. It still does not prove the guest loader has executed the archive open/read or that InitInstance completed.

### Archive reader provider contract and regression

The retail archive parser reads the final eight bytes, checks the footer version, obtains the member count, seeks backward by count * 0x94, and reads the directory table. The runtime providers implement the required GetFileSize, SetFilePointer (including negative FILE_END offsets), ReadFile, and CreateFileA behavior. The new archive_file_reader_supports_case_insensitive_open_and_end_relative_seek regression exercises that provider sequence against a case-mismatched host path and verifies the final eight bytes are read after a negative FILE_END seek.

The nested settings helper at 0x4b2e80 also calls LocalAlloc(1, 0x20) and _strdup to create key records (including HWCardFlag and EffectsLevel_SW); LocalAlloc is now included in recoil_initinstance_imports_have_explicit_providers. Existing LocalFree coverage remains.

### Confirmed retail asset layout

- payload directory / messages.dll
- payload directory / Video / intro_01.avi (the guest asks for lowercase video; the host resolver is case-insensitive)
- payload directory / zbd / zrdr.zbd (root archive, file index 95 from data1.cab)
- payload directory / zbd / m1 / zrdr.zbd (Mission 1 archive, file index 98; the uploaded standalone file)

InstallShield format references used for the cabinet metadata and compressed-block extraction: [unshield libunshield.c](https://github.com/twogood/unshield/blob/master/lib/libunshield.c) and [unshield file.c](https://github.com/twogood/unshield/blob/master/lib/file.c).

**Evidence boundary:** archive identity, member table, and member offset/size are statically established from the supplied CAB and the retail executable. No cargo fmt, cargo test, cargo build, CI, guest archive load, MFC attach, InitApplication, or InitInstance execution has been run.


### InitInstance tail after detail.zrd lookup

The remaining success path from the retail disassembly is now mapped:

- The root archive's detail.zrd member is 2,190 bytes (SHA-256 aa6370a2e93007d21d4d768c2075abf82e24c87923f0eab1f10d4870bff0c634). Its strings include VMode, CPU_CLASS, TextureMemory_SW/HW, SoundLOD, GlobalLight_HW/SW, Perspective, EffectsLevel_HW/SW, ObjectLOD_HW/SW, HUDFlag_HW/SW, HUDType_HW/SW, and SoundAPI.
- 0x0042e8ea calls 0x004086b0 to retrieve the current display/config object, then 0x00408720 to apply its mode and rectangle settings.
- It retrieves the app-owned manager at 0x00442c00 and passes it to 0x004308c0, which derives mode-dependent flags from the selected mode and the current detail settings.
- It retrieves the manager again and calls 0x00431730. That helper checks the global returned by 0x004a7480 (a getter for 0x00632f98); if available it configures the selected path, otherwise it writes fallback mode flags and calls 0x00431680.
- InitInstance then restores its saved registers, sets EAX=1 at 0x0042e915, and returns at 0x0042e921.

No external IAT calls were observed in the inspected tail helpers (0x4086b0, 0x408720, 0x4308c0, 0x431730); these are internal object/configuration operations. This establishes the static success epilogue and its dependencies, not that the code has executed. AfxWinMain's next stage after a TRUE InitInstance return is the app's Run callback at 0x00442d00; that is the next static trace target.


## Recoil Run callback and headless message-loop boundary (2026-12-21)

AfxWinMain calls the Recoil Run method at 0x00442d00 after InitInstance returns TRUE. The first instructions in Run are:

- SetThreadPriority (KERNEL32 IAT 0x004cc128) with priority 2 and the CWinThread object's m_hThread at [this+0x2c].
- PeekMessageA (USER32 IAT 0x004cc64c) with hwnd=0, message range 0..0, and wRemoveMsg=0 (PM_NOREMOVE).

When PeekMessageA reports no queued message, Run calls internal helper 0x0048ae70(-1), then 0x00443140 to process its internal work queue. If there is still no internal work, it peeks again; if the Win32 queue is still empty, it calls USER32!WaitMessage at 0x00443000 and loops.

The runtime already registers SetThreadPriority, PeekMessageA, GetMessageA, TranslateMessage, DispatchMessageA, PostQuitMessage, and WaitMessage. The new recoil_run_message_loop_imports_have_explicit_providers regression guards those registrations.

**Headless boundary:** the current WaitMessage provider intentionally returns a GuestIo error stating that it cannot block without an asynchronous event source. This is preferable to pretending the wait succeeded and spinning the guest in a tight loop. Therefore the next Run attempt will stop at WaitMessage if no message is queued. No message/event source is currently connected to the headless runtime.

The Run method's message-present path calls the MFC virtual at vtable+0x64 and, when that reports unhandled, the Recoil virtual at vtable+0x70 (0x0042e930). The latter checks global 0x004f3ed0, which InitInstance sets to 1 at 0x0042e5dc, then invokes additional initialization helpers. This path is not reached on the initial empty-queue path. The Run error-reporting branch at 0x0044300b uses USER32!MessageBoxExA and MSVCRT!exit; those are not part of the empty-queue path and remain unimplemented until a trace proves they are required.

**Next milestone:** connect a deliberate, bounded event/message source or define a safe headless stopping condition for Run. Do not make WaitMessage a no-op, synthesize WM_QUIT, or claim a successful interactive loop without a real event source and observed guest trace.


### Exact MFC message-pump implementation and shutdown callback

The exact retail MFC42.DLL was also extracted from data1.cab file index 160. Its expanded size is 940,304 bytes and its SHA-256 is f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1, matching the MFC42 binary already recorded in the prior handoff.

Recoil's vtable+0x64 thunk at 0x004c5d32 calls MFC42 ordinal 5307. In the extracted MFC42 image, ordinal 5307 resolves to RVA 0x1301 (VA 0x5f401301). Disassembly shows the message-pump sequence:
- call USER32!GetMessageA with the thread's MSG structure and no window/message filter;
- return FALSE if GetMessageA returns zero;
- otherwise check the message against 0x36a, call the app's PreTranslateMessage virtual at vtable+0x60, and if not handled call TranslateMessage and DispatchMessageA;
- return TRUE after processing a message.

This confirms the Run control flow: Run first uses PeekMessageA to check for queued work; if a message exists, it calls MFC ordinal 5307 to remove/process it. If there is no message, it reaches WaitMessage. If PumpMessage returns FALSE (the WM_QUIT path), Run calls the Recoil vtable+0x70 method at 0x0042e930.

The 0x0042e930 method is a shutdown/cleanup path, not the initial idle path: it unregisters a window class, runs cleanup helpers, frees MESSAGES.DLL via FreeLibrary, and reaches ExitProcess(0) through 0x004a5980. The exact C++ virtual name is not asserted here, but its call position and teardown behavior are consistent with the app's exit callback.

The initial empty-queue path does not call this cleanup method. It reaches WaitMessage, whose current headless provider intentionally errors because no asynchronous event source exists. The MFC message-pump providers are registered and covered by recoil_run_message_loop_imports_have_explicit_providers; the runtime still needs a bounded event source to progress beyond the empty queue.


### DirectPlay polling dependency inside Run

The redistributable contains DirectX 6 DirectPlay components: DPLAYX.DLL, DPLAY.DLL, and DPLAY.INF. DPLAY.INF registers CLSID_DirectPlay {D1EB6D20-8923-11D0-9D97-00A0C90A43CB} with InprocServer32=dplayx.dll. The retail executable's GUID data at 0x4d2bd8 is that CLSID; 0x4d2bc8 is IID_IDirectPlay4A {0AB1C531-4745-11D1-A7A1-0000F803ABFC}.

The helper at 0x00489d00 initializes COM and calls CoCreateInstance(CLSID_DirectPlay, NULL, CLSCTX_INPROC_SERVER, IID_IDirectPlay4A, &object). On success it stores the interface pointer at 0x0056aaf0 and sets 0x0056aa28. The same initializer is called from 0x00430d80 and 0x004404d0; which of these paths runs before the first Run iteration remains to be proven.

Run's no-message helper 0x0048ae70 checks 0x0056aa28. If initialized, it calls IDirectPlay4A::Receive through vtable offset 0x64. Per the IDirectPlay4A declaration, Receive takes LPDPID lpidFrom, LPDPID lpidTo, DWORD dwFlags, LPVOID lpData, and LPDWORD lpdwDataSize. The retail call supplies DPRECEIVE_ALL (1), a global receive buffer at 0x0056ab3c, and local output pointers. It handles DPERR_NOMESSAGES (0x8877001e) by resizing the buffer through realloc. This is a network-message poll, distinct from USER32's window-message queue.

**Important unresolved precondition:** if 0x0056aa28 is zero, 0x48ae70 returns early without producing the ECX value used by the immediately following 0x00443140 call. That helper reads an object field at [ECX+0xc8]. Establish the actual ECX and queue-object ownership from the complete call path before implementing a stub; do not assume this is a simple no-op poll.

The current OLE32 provider is deliberately fail-closed for unknown COM classes and does not instantiate DirectPlay. DPLAYX.DLL is present in the uploaded DirectX 6 redistributable, but no DirectPlay COM server or transport has been integrated into the guest runtime. If tracing proves this path is required before Run can proceed, implement only the narrow DirectPlay4A object/method surface needed by observed calls (starting with Receive and the empty-queue result), with explicit tests; do not claim full DirectPlay or network support.


DirectPlay's other observed methods are also mapped:
- 0x0048a0d0 calls IDirectPlay4A::EnumConnections through vtable offset 0x8c, passing the application GUID at 0x0056aa48, callback 0x0048b3a0, context at 0x004f3eec, and flags 0.
- 0x0048a140 calls IDirectPlay4A::InitializeConnection through vtable offset 0x98.
- The wrapper at 0x00489f90 stores its ECX argument in global 0x0056aafc.
- 0x0048ae70 calls Receive at vtable offset 0x64, then stores the post-call ECX value in global 0x0056add4 at 0x0048af30. The ownership and meaning of that ECX value, which is consumed by 0x00443140, remain unresolved.

The 0x00430d80 path calls 0x00489d00 and 0x00489f90. The other 0x00489d00 call is at 0x0044052b inside 0x004404d0. No direct relative call to either 0x430d80 or 0x4404d0 was found; 0x430d80 appears as a function pointer in the data table at 0x004d0d44 (entry ID 0x9c53). The table's consumer and the path that invokes these DirectPlay setup routines before Run still need to be located.


### Correction — DirectPlay is optional on the initial empty-queue Run path

A closer instruction-by-instruction reread corrected the earlier concern about ECX after 0x0048ae70. Run explicitly reloads the app pointer before the queue lookup:

```asm
00442d72: or ecx, -1
00442d75: call 0x0048ae70       ; DirectPlay Receive poll, if initialized
00442d7a: mov ecx, esi          ; restore CWinThread/CWinApp this pointer
00442d7c: call 0x00443140       ; inspect Recoil's internal queue
```

The queue lookup at 0x00443140 treats the head field as a signed index: negative values return NULL; values >= 16 also return NULL; otherwise it loads the node pointer from [this+0xd8+index*4]. The CWinThread base constructor at 0x00442c70 initializes:
- [this+0xc8] = -1 (empty queue sentinel)
- [this+0xd0] = 0 (queue count)
- [this+0xc4] = 0
- [this+0x144] = 0
- the 16 queue slots from +0xd8 are zeroed.

Therefore, if DirectPlay is not initialized, 0x0048ae70 returns early, but Run still restores ECX=ESI and the queue lookup safely returns NULL for the -1 sentinel. **A DirectPlay COM stub is not required merely to reach the initial empty-queue wait.** Keep DirectPlay as a later network-feature dependency, not a bootstrap blocker.

This supersedes the earlier warning that the no-DirectPlay branch could pass ECX=-1 into 0x00443140. That warning omitted the explicit `mov ecx, esi` at 0x00442d7a and misread the queue sentinel check.
