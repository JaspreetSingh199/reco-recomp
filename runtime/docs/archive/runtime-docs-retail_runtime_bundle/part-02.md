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
