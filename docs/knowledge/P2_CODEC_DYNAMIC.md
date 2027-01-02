# P2-187/189 — codec dependency and dialog style candidates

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

## Static dialog template style inventory (187A/189C–D)

Read only RT_DIALOG control class/style fields from supplied PE resources. Parsed standard and extended templates, without copying resource text, bitmaps, layouts or IDs. All 32 templates and 376 controls parsed without errors; only standard button/static/listbox/combobox owner-draw flag patterns were counted.

| Supplied module (SHA-256 prefix) | Templates | Controls | Standard owner-draw |
|---|---:|---:|---:|
| Recoil.exe (22423e0bb090) | 17 | 188 | 0 |
| Ir50_32.dll (56760e0ea8c8) | 7 | 102 | 0 |
| MSVFW32.DLL (4cbdbf180f46) | 2 | 28 | 0 |
| MFC42.DLL (f50b12f32d3b) | 6 | 58 | 17 (16 buttons, 1 combobox) |

The codec's seven static templates use standard button, static, combobox and edit controls. The main binary contains eight custom/other controls; their behavior is not inferred from class identifiers. MFC owner-draw resources exist, but reachability is not established. No static owner-draw flag in a codec template does not rule out dynamic controls/style updates, and does not justify fabricating successful callbacks. Confirm actual creation, style changes and WM_MEASUREITEM/WM_DRAWITEM before changing dispatch.

## V2 reference inventory follow-up

Read-only SQLite query joining api_refs and imports by module_id/iat_va, counting distinct sites, restricted to the three known SHA-256 identities. This refines trace filtering; counts are static candidate references, not execution counts.

| Module | LoadLibraryA | GetProcAddress | FreeLibrary | DialogBoxParamA | CreateDialogParamA | SendMessageA |
|---|---:|---:|---:|---:|---:|---:|
| Recoil.exe | 3 | 4 | 8 | 0 | not imported | 27 |
| Ir50_32.dll | 4 | 5 | 4 | 2 | 2 | 6 |
| MSVFW32.DLL | 2 | 4 | 2 | 2 | not imported | 83 |

The main executable's indexed timing candidates are two timeGetTime sites and one block-local QueryPerformanceCounter candidate; these do not distinguish movement/physics consumers without runtime evidence. No new retail patch follows from these counts.

## Runtime next gate

Existing native providers already trace LoadLibraryA names, GetProcAddress module/key/result and generic API caller/return/last-error under RECOIL_NATIVE_TRACE. MessageBoxA is registered. Capture one representative movie/codec configuration and About path on Pauline when available:

```fish
env RECOIL_NATIVE_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware > /tmp/recoil-p2-codec.log 2>&1
rg 'NATIVE_LOAD_LIBRARY|NATIVE_GET_PROC|NATIVE_API .*Kernel(LoadLibraryA|GetProcAddress|FreeLibrary)' /tmp/recoil-p2-codec.log
```

Match caller/module role and result against the private index; keep only relevant log excerpts. Do not load arbitrary external DLLs. Static inventory is now available; completion of 189B–D/F remains gated by observed dynamic calls, dialog behavior and i686 execution.
