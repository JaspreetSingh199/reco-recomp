# Recoil WOLAPI dialog reachability — static retail analysis

Date: 2026-12-21  
Evidence: uploaded retail `Recoil.exe` (PE32/i386, image base `0x00400000`, entry RVA `0x000c6140`).  
Scope: static disassembly only. No retail process was launched and no runtime trace is claimed.

## Top-level MFC command path

The previously unresolved outer WOL dialog entry path is now statically identified:

1. The menu resource identifies command ID `0x9c7e` as **“Westwood Online…”**. The MFC command-map entry at `0x004d1008` routes it to handler `0x004319a0`. The same menu resource identifies `0x9c53` as **“Multi Player Start”**, confirming that DirectPlay setup is a separate menu route. The neighbouring IDs `0x9c7d`, `0x9c7f`, `0x9c81`, and `0x9c84` remain unlabeled.
2. Handler `0x004319a0` uses global guard `0x004f3f04`, loads localized string resources `0x12` and `0x26`, and calls `0x0043ce80`. On the successful branch it sets `0x004f3df4=1` and `0x004f3ea8=1`, then calls `0x0043efe0`.
3. `0x0043efe0` constructs the dialog class whose constructor is `0x0043d740`. That constructor calls the MFC `CDialog` base constructor with resource ID `0x9a` and installs vtable `0x004d1bb8`. Its message map is the previously analysed WOL dialog map at `0x004d1918`; its initialization override is `0x0043dcd0`.
4. The same routine also constructs a second dialog class at `0x00442220`, whose base dialog resource ID is `0x9d` and vtable is `0x004d1ed0`. The WOL dialog pointer is staged through global `0x00538568`. The exact user-visible semantics of this secondary dialog and the MFC virtual call sequence in `0x0043efe0` remain to be named; the constructor/vtable identity is concrete.
5. The WOL dialog initialization override `0x0043dcd0` calls wrapper `0x0043d2e0`; that wrapper calls Chat initializer `0x0043d130`. The Chat initializer performs COM initialization, activates Chat Class F5 / IChat F4, advises IChatEvent F6, and opens the Name/Password modal resource `0x9c`.

Compact chain:

`WM_COMMAND ID 0x9c7e -> 0x4319a0 -> 0x43efe0 -> 0x43d740 (CDialog resource 0x9a) -> 0x43dcd0 -> 0x43d2e0 -> 0x43d130 -> Chat COM activation / IChatEvent Advise`.

This is a static reachability chain. It does not establish that the control is visible/enabled in a particular retail menu state, or that the runtime reaches it.

## IChatEvent sink vtable count — correction

The event sink constructor at `0x0043f610` allocates a `0x20`-byte object and writes vtable address `0x004d1c90`.

The vtable contains:
- Three IUnknown entries at offsets `+0x00`, `+0x04`, and `+0x08`.
- Thirty code pointers at offsets `+0x0c` through `+0x80`, inclusive.
- The next dword at `+0x84` is `0x004d1d18`, outside the 33-entry sequence.

Therefore the earlier count of 29 callback pointers was an off-by-one: the observed table has 30 post-IUnknown slots, matching the 30 IChatEvent method names found in the WOLAPI type-library string metadata. The final slot is a real code pointer at `0x00441a00`; it must not be discarded as adjacent metadata. The positional method-name-to-function mapping and full callback signatures still need independent confirmation, so this count correction does not claim that every callback has been semantically decoded.

## Next static tasks

1. Decode the `0x9c7e` command-map owner and identify the user-facing control/menu label from its resource context.
2. Resolve the exact MFC virtual call performed on the WOL dialog object inside `0x0043efe0`, and distinguish the outer dialog from the resource-`0x9d` secondary dialog.
3. Map all 30 IChatEvent names to the 30 vtable slots and recover argument layouts, beginning with the final `0x00441a00` slot.
4. Keep local boot-probe validation separate: confirm IAT binding and actual default single-player route behavior only after the user runs the runtime locally.

