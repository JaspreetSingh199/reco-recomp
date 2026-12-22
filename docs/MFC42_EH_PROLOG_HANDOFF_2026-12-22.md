# Recoil runtime — MFC42 / MSVCRT _EH_prolog_ investigation addendum (2026-12-22)

This addendum records the latest installer-extracted MFC42 evidence. Keep it with the runtime handoff; do not treat it as an implementation approval.

## Newly verified evidence

Installer extraction path on the user's machine:
- $HOME/Recoil_Extract/msvc_dlls/mfc42.dll
- SHA-256: f50b12f32d3ba0b34cc07d5cd89ba78e58d3a4ff2781eca646da171951910fd1
- PE32 / i386.

This hash is identical to the previously audited candidate MFC42 hash in the main handoff. It establishes byte identity between those two candidate files, not that the DLL is necessarily the exact retail runtime shipped for Recoil.

The disassembly at VA 0x5F40107D is an import thunk:
~~~asm
5f40107d: ff 25 6c f0 4c 5f    jmp dword ptr ds:0x5f4cf06c
~~~

The PE import table identifies IAT RVA 0x000CF06C as ordinal 0x0042, symbol _EH_prolog. The thunk therefore dispatches to the imported CRT implementation; it is not the implementation itself.

A caller at 0x5F4010AB does:
~~~asm
5f4010ab: b8 a2 f7 48 5f       mov eax,0x5f48f7a2
5f4010b0: e8 c8 ff ff ff       call 0x5f40107d
5f4010b5: 51                   push ecx
5f4010b6: 51                   push ecx
5f4010b7: 51                   push ecx
5f4010b8: 53                   push ebx
5f4010b9: 56                   push esi
5f4010ba: 8b f1                mov esi,ecx
5f4010bc: 57                   push edi
5f4010bd: 89 65 f0             mov [ebp-0x10],esp
5f4010c0: 89 75 ec             mov [ebp-0x14],esi
...
5f4010ca: 8b 4d f4             mov ecx,[ebp-0x0c]
...
5f4010cf: 64 89 0d 00 00 00 00 mov fs:[0],ecx
~~~

This is direct caller-side evidence that _EH_prolog must establish the EBP-relative frame and state expected by the MFC function. The function uses [ebp-0x0C] as the previous SEH-chain value and restores it to FS:[0] on its exit path. The exact CRT instruction sequence and complete register/stack effects remain unverified until the actual imported CRT implementation is inspected.

## Important correction to keep in mind

Do not infer the CRT DLL name solely from the symbol or the displayed bound address. The supplied objdump -p excerpt identifies the thunk's IAT slot, ordinal and symbol, but the import descriptor/module name must be read from the surrounding descriptor output. Also, the shown 0x7801A540 value is a bound address in the dump, not sufficient evidence of the exact runtime mapping or implementation bytes.

## Next exact investigation

On the user's CachyOS machine, run:

~~~fish
set -l mfc "$HOME/Recoil_Extract/msvc_dlls/mfc42.dll"

# Show the complete import descriptor surrounding the _EH_prolog IAT entry.
objdump -p $mfc | grep -n -B 24 -A 8 '_EH_prolog'

# Show all installer-extracted CRT DLL candidates and their hashes.
find "$HOME/Recoil_Extract" -type f \( -iname 'msvcrt.dll' -o -iname 'msvcr*.dll' -o -iname 'msvcp*.dll' \) -print

# Inspect the extracted DLL inventory if the CRT was not found above.
find "$HOME/Recoil_Extract" -type f -iname '*.dll' -print
~~~

Once the exact imported module is established, inspect its export table for ordinal 0x42 and _EH_prolog, then disassemble the implementation at the export RVA using the DLL's actual image base/RVA mapping. Record the CRT DLL SHA-256 and PE timestamp/version. If the installer did not include that CRT DLL, explicitly record that absence and use a separately identified candidate only as comparative evidence.

Then compare the real implementation's effects against the caller contract:
- entry ESP/EBP and return address placement;
- saved EBP / frame layout;
- SEH registration record layout and FS:[0] update;
- value left at [ebp-0x0C];
- callee-saved and volatile register effects;
- return convention and stack cleanup.

Do not implement a guessed _EH_prolog shim. The current runtime provider that returns without changing CPU state remains insufficient, but replace it only after the matching implementation or a fully evidenced ABI contract is available.

## Runtime handoff status

No runtime source was changed, no provider was registered, and no local build/test/runtime probe was performed as part of this addendum. Continue on runtime/v0-bootstrap; preserve the user's local changes, avoid main, and do not run CI before 2027-01-01.
