# P2-189B — dynamic codec dependency candidates

Date: 2027-01-01. Static interoperability evidence, not a DriverProc execution trace. No binary, code listing, media, registration key or retail data is included.

## Input identity and method

Private V2 index selected by SHA-256; only the two supplied InstallShield executable entries were decompressed into temporary files, hash checked and read with objdump. No retail code was executed. Indexed direct-IAT and block-local register call candidates were cross-checked for immediate printable string arguments in the same straight-line block. These are preferred-image VAs and candidates, not guaranteed active paths. Dynamic arguments remain unresolved.

- Ir50_32.dll: `56760e0ea8c8709f4a0c34bee7289a87188aedd8bddfd05f8f62bee2f3f91238`
- MSVFW32.DLL: `4cbdbf180f4619916e181c7d62bcdd38e46845c56a9699e23bace922ec0635c5`

## Candidate dependencies

| Module | LoadLibraryA sites | GetProcAddress sites |
|---|---|---|
| Indeo | 0x10045e23 dynamic; 0x100460f9 ir50_lcs.dll; 0x10049ab6 OleAut32.dll; 0x10078f43 user32.dll | 0x10045e58 CompressQuery; 0x1004610f SetRTEKey; 0x10049ace LoadRegTypeLib; 0x10073d3c IsTNT; 0x10078f5b MessageBoxA |
| VFW DLL | 0x7d6415d4 WOW32.DLL; 0x7d64ed9e COMDLG32.DLL | 0x7d6421fa DriverProc; 0x7d645466 WOWGetVDMPointer; 0x7d64d67c AVIStreamGetFrameOpen; 0x7d64edaf dynamic |

Indeo also has four indexed FreeLibrary sites; the VFW DLL has two. No matching supplied PE module for ir50_lcs.dll, OleAut32.dll, user32.dll, WOW32.DLL or COMDLG32.DLL was found in V2. System/provider tokens are distinct from supplied DLLs. Do not infer that optional paths run, implement unknown exports, fabricate licensing/registration success or bypass checks. The actual local installed DLL versions and active calls must be confirmed.

## Runtime next gate

Existing native providers already trace LoadLibraryA names, GetProcAddress module/key/result and generic API caller/return/last-error under RECOIL_NATIVE_TRACE. MessageBoxA is registered. Capture one representative movie/codec configuration and About path on Pauline when available:

```fish
env RECOIL_NATIVE_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware > /tmp/recoil-p2-codec.log 2>&1
rg 'NATIVE_LOAD_LIBRARY|NATIVE_GET_PROC|NATIVE_API .*Kernel(LoadLibraryA|GetProcAddress|FreeLibrary)' /tmp/recoil-p2-codec.log
```

Match caller/module role and result against the private index; keep only relevant log excerpts. Do not load arbitrary external DLLs. Static inventory is now available; completion of 189B–D/F remains gated by observed dynamic calls, dialog behavior and i686 execution.
