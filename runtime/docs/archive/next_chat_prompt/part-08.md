## Native candidate classification reuse

User local validation of 962eb99: six native tests passed, zero failed, one timing benchmark intentionally ignored. Commit 8ed9678 reuses positive candidate classification on unchanged code generations and limits cold opcode classification to two bytes. Live CPU stamp acquisition and translation eligibility remain unchanged; full bytes are still required for compilation. Existing code-write and scheduler differential tests cover the changed path. New patch not compiled or benchmarked here; compare with fetch-only 3.127 updates/s before claiming improvement. Checked memory/x87 decode reuse remains pending. Preserve legitimate user-supplied installation, upstream licensing and software mode; no retail assets or ownership bypass. Never touch main; [skip ci].


## Simple ModR/M decode fast path

Commit 0841c59 adds a bounded fast path for flat unpaged 32-bit register and base-only ModR/M forms. Retains checked byte fetch and cursor advance; excludes SIB, displacement, address override and wrapping cases. Effective addresses use live registers and existing downstream segment/memory checks. This is a decode shortcut, not a persistent decoded cache or native x87 implementation. Validate alongside 8ed9678 using native_block, modrm, decoder_, x87_ and paging tests before measuring performance. No compilation or speedup claimed yet. Preserve software mode, legitimate user-supplied game and upstream licensing; never touch main; [skip ci].


## Persistent operand expression cache

User reported final paging batch 11/11 passed after 0841c59; earlier filters inferred successful from stop-on-failure loop. Commits e20693a and 964ea3f add a lazy 1024-entry direct-mapped cache of base+disp8/disp32 ModR/M expressions, restricted to flat unpaged 32-bit executable primary PE pages, no stack overlays, no SIB or address override. Cache hits require current code generation, CS limit and instruction-length checks; effective addresses use live registers and existing memory checks. Added modrm_cached_displacement_uses_live_registers_and_code. Shared decoder benefits eligible x87 memory forms, but no full x87 cache or native x87 yet. Local compilation and tests pending; compare release fetch-only/native after validation. No measured gain claimed. Preserve software mode, legitimate user-supplied game, upstream licensing; no retail assets; never touch main; [skip ci].


## SIB operand expression cache

90d0445 extends cached expressions to optional base/index, scale and default segment, including SIB and absolute disp32. Live register arithmetic wraps as before; existing code generation, instruction length, segment and overlay guards retained. Added modrm_cached_sib_matches_uncached_addressing covering four forms and changed registers. Previous local paging batch 11/11 passed, preceding filters inferred successful from stop-on-failure loop. New patch uncompiled/unbenchmarked; run focused tests and compare gameplay before expanding further. Dedicated x87 decoding/native execution remains pending. Preserve user-supplied legitimate installation, upstream licensing, no retail assets, main untouched, [skip ci].


## Bounded native block chaining

Commits b955658, 495e89d, 83597b2 implement bounded chaining of up to 15 additional already-compiled register blocks after normal entry, within existing scheduler budget. Stops at mission update marker, cache miss, stale generation or eligibility failure; no new compilation or memory translation on chained edges. Added loop budget/code-write regression. Local compile/test and scheduler audit pending; no performance gain claimed. Prior chat reported fetch-only 3.783 updates/s and native 2.812, not independently rechecked here. Next validate chaining, then native memory/x87 coverage. Preserve interpreter and renderer, legitimate user-supplied installation, upstream licensing, no retail assets. Main untouched, [skip ci].


## Guarded heap MOV tier

1c68f00 and e678d6e add cached unprefixed 32-bit MOV load/store with live base/index/scale/displacement, DS/SS checks and heap-only backing; other regions fall back. Chained register blocks reacquire live CPU code stamp. This is predecoded Rust execution, not emitted native memory machine code. Differential SIB load/store and unbacked fallback test added. Prior chaining tests user reported 7 passed, 1 ignored. New tier compile/test and benchmark pending; single-instruction entries may cost more than interpreter, do not claim speedup. Next audit heap backing precedence and alignment semantics, then batch memory operations and x87. Preservation only, user-supplied legitimate installation, no retail binaries/assets, respect licensing. Main untouched, skip CI.


## Heap MOV batching

ce084b6 batches up to 32 consecutive recognized heap MOV instructions within same stamped code span and scheduler budget. Each operation retains live address/segment checks and precise partial exit; stops at gameplay marker. Regression covers dependent load, unbacked second access and budget exit. User reported previous tier 8 passed, 1 ignored; new batch untested. Still predecoded Rust, not machine-code memory emission. Benchmark before expanding; heap precedence/alignment audit remains pending. No retail assets bundled, legitimate user-supplied installation, preservation and upstream licensing. Main untouched, skip CI.


## Canonical RAM MOV and mixed chaining

User confirmed 9 passed, 1 ignored at 9bc43e1. DeepSeek unavailable; resumed remote source work. 6f02c08 switches MOV backing to GuestMemory backed_slice/write_slice, preserving low/stack/TEB/CRT/heap precedence, rejects cross-page and paged accesses, allows cached MOV blocks on chained edges, synchronizes fetch page hint. Added stack differential and cross-page fallback regression; updated unmapped fixtures. Local compile/test and equivalent gameplay A/B pending. No measured speedup. Mixed chaining is not fused native code. Audit remaining instrumentation and x87 before expansion. Preservation, legitimate user-supplied installation, no retail assets, respect licensing; main untouched, skip CI.


## Direct native i386 pivot

Active experiment branch work/native-x86, forked from work/discovery-shadow. Preserve interpreter baseline. Latest reported fetch-only 3.897 updates/s vs native tier 2.623; workloads differed, no causal attribution. First synthetic freestanding Linux ELF32 probe runtime/native32/probe.S exercises actual i386 execution, indirect stdcall import, stack cleanup and x87. Build with as --32 and ld -m elf_i386; run locally. Not a PE loader or game boot yet. Next implement isolated 32-bit process PE mapping with checked relocations and section permissions, FS/TEB and ABI thunks; design IPC or in-process i686 provider integration after auditing existing provider coupling. No retail code/assets bundled; user supplies legitimate installation; respect licensing. No main changes, skip CI. Local validation pending.


## Mixed-language reuse policy

User explicitly removed Rust-only requirement. Prefer existing mature components over new implementations: evaluate Wine as native i386 execution/Win32 substrate with our renderer as a replacement DLL/provider, versus standalone loader. C/C++/assembly/Rust allowed. Audit upstream license and per-file notices before importing; prefer unmodified external dependencies and narrow ABI bridges. Do not copy code until provenance, license compatibility and distribution obligations are established. Preserve interpreter as reference, legitimate user-supplied game, no retail binaries/assets. No new dependency imported or validated yet. Main untouched, skip CI.


## Native PE32 bridge checkpoint

17469bb adds runtime/tools/native_recoil.fish --probe and --baseline, original MIT C bridge and synthetic PE32 caller. Uses external Wine and i686 MinGW, separate native-wine prefix, existing installation configuration, no retail redistribution. Probe validates LoadLibrary/GetProcAddress and stdcall exports; baseline is stock Wine, not our renderer. Local tests pending. Next audit renderer/provider dependencies and extract reusable graphics core behind a narrow native COM adapter; do not claim integration before it exists. Preserve interpreter, hardware renderer, diagnostics and licensing. Main untouched, skip CI.


## Standalone native loader preflight

User approved standalone native runtime as ultimate goal; Wine only development reference. 0a0356c / 00320b2 reuse existing strict Pe and MappedImage implementations for native page protection planning, merged page permissions, reject W+X and non-executable entry page, report PE directories. Command cargo run --manifest-path runtime/Cargo.toml -- native-inspect /path/to/Recoil.exe. Unit test native_page_plan. No native mappings or guest calls yet; local compile and retail preflight pending. Next isolated i386 mapper and synthetic import/FS/TEB fixtures, then provider bridge. Preserve original renderer and interpreter, legitimate user-supplied game, no retail files, upstream licensing. Main untouched, skip CI.


## Native mapping checkpoint

85d93a8 fixes missing d3d2-prototype guard on ABI test. User confirmed native-inspect builds and retail image base 0x00400000 entry 0x004c6140 size 3969024 pages 969; page runs R/RX/R/RW/R, directories 1,2,12 only reported. Unit test result not separately supplied. 2666d29 adds synthetic i386 Linux map_probe.c: MAP_FIXED_NOREPLACE reservation at retail base, RW then RX, execute synthetic return-42 fixture, no retail execution. Build gcc -m32 -fPIE -pie runtime/native32/map_probe.c -o /tmp/recoil-map-probe; run it. Requires multilib. Next actual PE image transfer and import bridge. Preserve existing renderer and interpreter; legitimate game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native image transfer

User verified RECOIL_NATIVE_MAP_OK on Linux i386 synthetic mapping. New native-inspect optional output creates local RN32 package (never commit generated retail image); map_image.c validates header/page flags and maps at preferred base with final protections, does not execute entry. Local compile and mapping pending. Next import binding and FS/TEB synthetic fixtures. Preserve existing renderer/interpreter, legitimate game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native thread ABI checkpoint

User confirmed RECOIL_NATIVE_IMAGE_OK base=00400000 entry=004c6140 pages=969. Added runtime/native32/teb_probe.c synthetic Linux i386 set_thread_area FS descriptor, TEB self pointer and SEH sentinel reads, stdcall stack cleanup check. No retail calls. Build gcc -m32 -fPIE -pie -O0 -Wall -Wextra runtime/native32/teb_probe.c -o /tmp/recoil-teb-probe; run. Local validation pending. Next actual import inventory and ABI binding, full TEB/PEB and exception handling. Preserve existing renderer/interpreter; legitimate user-supplied game only, no retail redistribution, upstream licensing. Main untouched, skip CI.


## Native IAT checkpoint

User confirmed TEB/ABI probe passes. c81e09b adds actual retail import slot inventory to native-inspect using existing Pe::imports, checked IAT extents/alignment and VA arithmetic. f48deee adds synthetic native IAT function pointer binding and read-only protection probe. Local validation pending; actual retail IAT remains unbound. Next resolve import inventory against existing provider registry and native DLL exports; implement native ABI adapters without duplicating existing graphics. Standalone goal, Wine reference only. Legitimate user-supplied game, no retail files bundled, upstream licensing. Main untouched, skip CI.


Native IAT synthetic probe and retail inventory passed locally: 436 slots, 18 modules, MFC42 193, MSVCRT 88, USER32 49, KERNEL32 48. Prefer existing native DLL implementations for CRT/MFC, reuse existing graphics/provider logic; do not recreate MFC. Added duplicate slot rejection and module summaries; local validation pending. Next audit existing DLL loader and export resolution for native reuse. No retail files bundled; main untouched; skip CI.


Native DLL audit command implemented (11368bb): native-dll-audit GAME DLL... uses existing PE mapper and named/ordinal export parser, distinguishes direct/forwarded/missing/unsupplied, lists immediate DLL dependencies. No binding or execution yet. Validate against user-supplied MFC42/MSVCRT/MSVCP50; next multi-image mapping and relocation, recursive forwarders, provider adapters. Preserve renderer and interpreter. Legitimate installed game and DLLs only; no retail redistribution; respect upstream licensing. Main untouched, skip CI.


User DLL audit passed: direct=281 forwarded=0 missing=0 unsupplied=155. MFC42 base 0x5f400000 size 970752, MSVCRT base 0x78000000 size 294912. MFC imports 88 CRT,118 kernel,110 GDI,194 user; CRT imports 142 kernel. map_image.c now accepts multiple RN32 files and retains mappings until process exit, rejects collisions via existing fixed-noreplace. No execution or binding; validate all three local packages together. Next native binding and recursive dependency resolution. Preserve existing renderer, legitimate local game/DLLs only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified RECOIL_NATIVE_MULTI_OK images=3, preferred bases game 00400000, MFC 5f400000, CRT 78000000. Native-bind command (09c477d) prebinds direct exports from supplied DLLs using existing loader fixups before protection, zeros pending slots, rejects overlap and duplicate slots; forwards pending. No execution permitted by current map helper. Validate game bound=281 pending=155, MFC bound=88 pending=422 with CRT supplied. Next recursive forwarders, Win32 provider reuse audit and initialization. Local compile pending. Preserve existing renderer/interpreter, legitimate user supplied game/DLLs only, no retail redistribution, upstream licensing. Main untouched, skip CI.


User verified native-bind 281/155, 88/422, 0/142 bound/pending. Added native-dependencies to deduplicate external module/symbol identities across supplied local PE files (inventory only, not export validation). Next compare against existing provider registry and evaluate reusable Win32 implementation. Preserve custom launcher, renderer and interpreter fallback; standalone native backend goal. Legitimate user-supplied game/DLLs only, no retail redistribution, respect upstream licensing. Local validation pending; main untouched, skip CI.


Verified native-dependencies unique=563 slots=719. Added registry comparison to same command; use --features discovery-dispatch to audit active discovery providers. Candidate registration is not native ABI readiness or semantic completeness; synthetic addresses must never be called natively. Next implement ABI bridge with validated memory/callback handling, prioritize CRT initialization. Preserve launcher, renderer and interpreter fallback. Legitimate user-supplied game/DLLs only, no retail redistribution, respect upstream licensing. Compile/validation pending. Main untouched, skip CI.


Provider audit verified 257 unique/394 slots registered, 306 unique/325 slots missing. Added NATIVE_PROVIDER_ABI metadata and synthetic i386 generated thunk probe (cdecl/stdcall, original stack frame, ECX, SysV stack alignment, W^X). Not connected to Rust providers; callbacks, thread actions, guest memory and variadic/thiscall need explicit handling. Next native GuestIo and provider bridge integration; do not call synthetic guest addresses. Preserve custom launcher and renderer/interpreter. Game preservation only, legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Local validation pending. Main untouched, skip CI.


Verified RECOIL_NATIVE_THUNK_OK and cargo check discovery-dispatch (50 warnings). Added native_memory.rs checked GuestIo staging adapter with owned byte regions and permission/bounds regression. This is NOT live native memory; allocation deliberately fails closed. Next replace staging backing with validated live mappings and connect provider invocation, callbacks and allocator. Preserve launcher, renderer and interpreter fallback. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Local test pending. Main untouched, skip CI.


Staging native_memory regression passed (1/1). Added Linux i686 LiveMemory GuestIo owning RW mmap allocations, checked logical bounds, exact pointer identity, alignment <=4096, free/drop and native pointer roundtrip test. No arbitrary mapping registration, PE/stack/TEB access or provider invocation yet. Requires i686 Rust target for validation. Preserve custom launcher and existing renderer/interpreter. Preservation only; legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified both native_memory tests on i686 Linux. Added real registry InterlockedIncrement provider integration regression against LiveMemory, pending validation; synthetic frame, not trampoline integration or concurrent atomicity proof. Future x86-64 host/worker separation and eventual recompilation are architectural goals only, not current scope. Keep reusable components pointer-width independent where practical. Preserve launcher and renderer/interpreter. Legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 3/3 i686 native_memory tests including existing InterlockedIncrement provider. Added test-only generated stdcall thunk -> Rust extern C dispatcher -> existing registry -> live heap, 100 calls. Trusted synthetic frame only, no production binding, PE/stack/TEB integration or callback/thread support. Local validation pending. Preserve launcher, renderer, interpreter fallback; x64 future only. Game preservation, legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 4/4 i686 native_memory tests, including generated thunk to real Rust provider. Extracted reusable metadata-driven emitter for cdecl/stdcall, checked frame size and null dispatcher; added regression. Still no production dispatch, live PE/stack/TEB mapping integration, callbacks or retail execution. Next integrate actual mappings and generic provider dispatch. x64 future only; preserve launcher and renderer/interpreter. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 5/5 native_memory i686 tests. Added NativeDispatch context with checked frame reads, unique binding IDs, metadata-driven thunk generation and explicit provider allowlist (InterlockedIncrement only), scalar result handling and regression. No production trampoline callback integration or real stack/PE mappings yet. Future x64 only; preserve launcher, renderer and interpreter fallback. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI. Local test pending.


Verified 6/6 i686 native_memory tests. Added LiveMemory fixed-address image mapping with MAP_FIXED_NOREPLACE, per-page permissions, W^X rejection, checked cross-page accesses and owned cleanup; synthetic executable image regression pending. Actual RN32/retail image loading, stack/TEB and generic trampoline callback integration remain pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 7/7 native_memory i686 tests. Added native-map CLI (Linux i686 discovery-dispatch) loading local RN32 images into LiveMemory with exact file length, layout and executable entry validation, fixed mapping and cleanup. Retail execution disabled; validate three locally exported game/MFC/CRT images next. Preserve launcher, renderer and interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified native-map of all three actual images (00400000,5f400000,78000000), 369 direct bindings and 719 pending, execution disabled. Added loader-only aligned non-code IAT patch primitive with temporary RW and restored original page permissions; abort on restore failure. Synthetic regression pending. Not yet wired to import metadata or executable thunk arena. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 8/8 i686 native_memory tests. Added owned RX thunk arena (RW staging, RX seal, INT3 padding) and synthetic mapped x86 code calling a patched IAT slot into generated stdcall thunk and host dispatcher 100 times. Pending local validation. Synthetic dispatcher only; next connect checked generic provider context and actual PE import metadata, stack and TEB. No retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 9/9 i686 native_memory tests. Added NativeDispatch::install connecting approved registry identity, emitted thunk, RX arena and protected IAT patch, rolling back binding ID on error (failed arena retained until context drop). Regression checks install, duplicate rejection and checked invocation separately; dummy dispatcher address is never executed. Real callback, stack/TEB and retail metadata integration pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 10/10 i686 native_memory tests. Added synchronous test bridge with managed native stack, thread-local active dispatcher, abort on invalid/reentrant callback, and actual mapped IAT call into checked InterlockedIncrement provider. Pending local validation; unsafe trusted synthetic entry only, no retail execution, stack guard pages, FS/TEB, callback reentry or threads yet. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 11/11 i686 native_memory tests including managed stack and real checked IAT bridge. Added Linux i686 TEB descriptor using set_thread_area, NT_TIB self/exception/stack fields and FS read regression. Descriptor must be dropped before backing memory; FS restored before descriptor release. Pending local validation. Not yet integrated into bridge execution; PEB, SEH, TLS and full process environment pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


User verified 12/12 native_memory tests. Added minimal PEB allocation with ImageBaseAddress and TEB FS:30h pointer, plus managed-stack native leaf code regression reading FS:30h then PEB+8. FS restored before host code resumes; full provider bridge with FS active still pending, as are process parameters, loader lists, TLS and SEH. Local validation pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 13/13 native_memory tests. Added run_with_teb and integrated synthetic regression reading FS:30h, passing PEB memory through mapped IAT to checked InterlockedIncrement, restoring host FS/stack. Pending local validation. Host callback currently runs with guest FS active (Linux i686 uses GS for TLS); no separate host stack, guard pages, SEH, threads or retail execution. Next prioritize retail metadata binding and process parameters. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 14/14 i686 native_memory tests. Added native-bind-live CLI: maps original local PE files directly, validates import slots, patches supplied direct exports and approved InterlockedIncrement native provider, explicitly zeros unresolved slots. No RN32 intermediate required; no retail execution. Pending local compile and actual three-image binding validation. Only one provider identity approved; forwarders, other providers, process parameters and DLL attach pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live retail binding: direct=369 provider=3 pending=716, all three images bound InterlockedIncrement. Expanded shared approval policy to nine audited single-thread providers (five interlocked operations and four process/thread ID or pseudo-handle queries). Added batch regression; local validation pending. Interlocked implementations are not atomic across threads; IDs are synthetic. Deferred TLS/last-error until TEB synchronization semantics addressed. No retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live binding direct=369 provider=14 pending=705. Prior 15-test result not separately supplied. Added active TEB tracking and bidirectional FS:34h last-error synchronization around provider dispatch, approved GetLastError/SetLastError, regression checks both directions. TLS still pending; no retail execution. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified live binding direct=369 provider=19 pending=700. Expanded approval to HeapCreate/Alloc/ReAlloc/Free/Destroy, GetVersion/GetOEMCP; added native heap lifecycle regression including zeroing, copying, freeing and scalar queries. Existing heap provider flags/limits are partial and native realloc may move; TLS and process heap initialization still pending. Local validation pending, retail execution disabled. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified direct=369 provider=28 pending=691. Major startup batch expands allowlist by 21: TLS (64 inline slots, no expansion), single-thread recursive critical sections, code page conversions/queries, startup/version/time queries, DisableThreadLibraryCalls and module filenames. Added startup regression, actual module metadata, minimal PEB process parameters with UTF16 image path and quoted command line; native-bind-live now prepares stack/TEB/PEB/parameters and releases descriptor before exit. Pending compile and local tests. No full loader lists, dynamic export resolution, environment block, real Windows paths, static PE TLS, guard pages, multithreading or retail execution. Existing provider semantics partial; no claim of full Win32 compatibility. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified retail preflight direct=369 provider=68 pending=651 and NATIVE_PROCESS. GitHub transient fetch failure recovered. Added unique RX UD2 trap per unresolved slot, logging image/DLL/symbol/slot/trap and per-module counts; unresolved slots remain pending, never fake success. Regression inspects trap without executing. Local validation pending. No signal handler or retail execution yet; next isolated DLL attach probe, fault capture, dynamic exports and virtual memory. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified diagnostic preflight 369 direct, 68 providers, 651 missing (KERNEL32 240, USER32 243, GDI32 128). Added explicit native-bind-live --probe-crt option to attempt actual MSVCRT DLL_PROCESS_ATTACH on managed stack with TEB/PEB and stdcall wrapper. Synthetic ABI regression pending; default remains nonexecuting. Run only in separate process with timeout and debugger, trusted local binaries, no sandbox; missing imports trap, no automatic fault capture, no SEH or static TLS, no MFC/game entrypoint. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Actual CRT attach probe reached unresolved KERNEL32 VirtualAlloc, confirmed GDB EIP f78cc000 matching MSVCRT IAT 780360a4. Added native 64KiB aligned mmap allocations by trimming overmapping, approved existing VirtualAlloc/VirtualFree providers, reject non-PAGE_READWRITE protections, added allocation/release regression. Bootstrap limitation: reserve/decommit bookkeeping does not enforce host page protections; not full Win32 VM. Pending local tests and CRT rerun. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


CRT progressed beyond VirtualAlloc to GetStdHandle(-10), GDB confirmed UD2 at f78e9000, IAT 78036030. Approved standard handles/file type/handle count, wide empty environment and free providers, module lookup, native cached ANSI/UTF16 command line buffers; regression added. Standard handles synthetic, no host console I/O, empty environment, ANSI path uses UTF8 bytes (ASCII paths recommended). Local validation pending. Preserve launcher, renderer, interpreter; x64 future only. Legitimate user-supplied installed game, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


Verified 22 native tests pass and CRT progressed to GetStringTypeW (IAT 780360f4, GDB UD2 f78b8000). Enabled existing GetStringType A/W, CPInfo, ACP/OEMCP, multibyte/wide conversions, ANSI empty environment, LCMapString A/W; added native locale regression. Existing bootstrap codepage/classification limitations remain; pending local tests and attach rerun. Preserve custom launcher, renderer, interpreter, future x64; user-supplied legitimate game only, no retail redistribution, respect licensing. Main untouched, skip CI.


Native locale batch verified 23/23 tests and successful build. CRT attach now traps on KERNEL32 SetUnhandledExceptionFilter at IAT 0x78036014 (handler argument observed 0x78001e8a). Enabled existing stateful registration provider and added replacement/reset regression; deduplicated and formatted native provider allowlist. Registration only, not native SEH delivery. Pending 24-test validation and CRT attach rerun. Preserve launcher, interpreter, renderer, future x64; legitimate user-supplied game only, no retail redistribution, respect licensing. Main untouched, skip CI.


Verified actual native MSVCRT process attach returned EAX=1 and exited normally after exception-filter repair. Added --probe-mfc to run CRT then MFC attach in dependency order sharing stack, TEB, PEB, and provider state; no game entry execution. Local compile and MFC probe pending. Preserve launcher, renderer, interpreter, future x64. User-supplied legitimate game only; no retail redistribution; respect upstream licensing. Main untouched, skip CI.


24 native tests passed; CRT attach success repeated, MFC entry 5f406c92 reached and trapped on LoadLibraryA IAT 5f4cf330. Native LoadLibraryA now resolves only already mapped local modules (case insensitive), GetProcAddress resolves mapped named/ordinal direct exports, FreeLibrary retains mappings. Missing modules return zero, no fake interpreter pointers, forwarders not resolved. Local compile and MFC rerun pending. Preserve launcher, renderer, interpreter, future x64; legitimate user-supplied game only, no retail redistribution, respect upstream licensing. Main untouched, skip CI.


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

