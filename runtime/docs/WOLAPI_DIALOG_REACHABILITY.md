# Recoil WOLAPI dialog reachability — static retail analysis

Date: 2026-12-21  
Evidence: uploaded retail `Recoil.exe` (PE32/i386, image base `0x00400000`, entry RVA `0x000c6140`).  
Scope: static disassembly only. No retail process was launched and no runtime trace is claimed.

Evidence hashes:
- `Recoil.exe` (1,254,912 bytes): SHA-256 `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0`.
- `Westwood/wolapi.dll` (167,936 bytes): SHA-256 `de0b9658ffc6144e36b7958f5b0f425472fe64ffe68bfab739f239c2f5b79236`.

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



### Observed callback slot addresses

The 30 post-IUnknown entries are:

| Index | Vtable offset | Target |
|---:|---:|---:|
| 0 | `+0x0c` | `0x0043f6b0` |
| 1 | `+0x10` | `0x0043f830` |
| 2 | `+0x14` | `0x0043fa70` |
| 3 | `+0x18` | `0x0043fa90` |
| 4 | `+0x1c` | `0x0043fde0` |
| 5 | `+0x20` | `0x00441040` |
| 6 | `+0x24` | `0x0043fe50` |
| 7 | `+0x28` | `0x0043ff80` |
| 8 | `+0x2c` | `0x004401d0` |
| 9 | `+0x30` | `0x00441240` |
| 10 | `+0x34` | `0x004411c0` |
| 11 | `+0x38` | `0x00441200` |
| 12 | `+0x3c` | `0x004402c0` |
| 13 | `+0x40` | `0x00440c80` |
| 14 | `+0x44` | `0x00440ce0` |
| 15 | `+0x48` | `0x00440ef0` |
| 16 | `+0x4c` | `0x00440f40` |
| 17 | `+0x50` | `0x0043f9d0` |
| 18 | `+0x54` | `0x00440a30` |
| 19 | `+0x58` | `0x004407e0` |
| 20 | `+0x5c` | `0x004404c0` |
| 21 | `+0x60` | `0x00441480` |
| 22 | `+0x64` | `0x00441250` |
| 23 | `+0x68` | `0x00440e10` |
| 24 | `+0x6c` | `0x00440d90` |
| 25 | `+0x70` | `0x00440d40` |
| 26 | `+0x74` | `0x00441260` |
| 27 | `+0x78` | `0x00441350` |
| 28 | `+0x7c` | `0x004412c0` |
| 29 | `+0x80` | `0x00441a00` |

The index is zero-based within the callback region only. This table records observed vtable targets; it does not yet assign method names or parameter signatures.


### Provisional IChatEvent name-to-slot alignment

The WOLAPI type-library string block places the heading `IChatEvent Interface` immediately before these 30 method names, in the same order, and then begins the next interface/class section at `Download Class`. Aligning that declaration order with the 30 observed post-IUnknown vtable entries yields:

| IChatEvent method | Vtable offset | Target |
|---|---:|---:|
| `OnServerList` | `+0x0c` | `0x0043f6b0` |
| `OnUpdateList` | `+0x10` | `0x0043f830` |
| `OnServerError` | `+0x14` | `0x0043fa70` |
| `OnConnection` | `+0x18` | `0x0043fa90` |
| `OnMessageOfTheDay` | `+0x1c` | `0x0043fde0` |
| `OnChannelList` | `+0x20` | `0x00441040` |
| `OnChannelCreate` | `+0x24` | `0x0043fe50` |
| `OnChannelJoin` | `+0x28` | `0x0043ff80` |
| `OnChannelLeave` | `+0x2c` | `0x004401d0` |
| `OnChannelTopic` | `+0x30` | `0x00441240` |
| `OnPrivateAction` | `+0x34` | `0x004411c0` |
| `OnPublicAction` | `+0x38` | `0x00441200` |
| `OnUserList` | `+0x3c` | `0x004402c0` |
| `OnPublicMessage` | `+0x40` | `0x00440c80` |
| `OnPrivateMessage` | `+0x44` | `0x00440ce0` |
| `OnSystemMessage` | `+0x48` | `0x00440ef0` |
| `OnNetStatus` | `+0x4c` | `0x00440f40` |
| `OnLogout` | `+0x50` | `0x0043f9d0` |
| `OnPublicGameOptions` | `+0x54` | `0x00440a30` |
| `OnPrivateGameOptions` | `+0x58` | `0x004407e0` |
| `OnGameStart` | `+0x5c` | `0x004404c0` |
| `OnUserKick` | `+0x60` | `0x00441480` |
| `OnUserIP` | `+0x64` | `0x00441250` |
| `OnFind` | `+0x68` | `0x00440e10` |
| `OnPageSend` | `+0x6c` | `0x00440d90` |
| `OnPaged` | `+0x70` | `0x00440d40` |
| `OnServerBannedYou` | `+0x74` | `0x00441260` |
| `OnUserFlags` | `+0x78` | `0x00441350` |
| `OnChannelBan` | `+0x7c` | `0x004412c0` |
| `OnSquadInfo` | `+0x80` | `0x00441a00` |

This is a positional alignment from the type-library interface declaration order to the observed implementation vtable. It closes the slot-count/name-count discrepancy. It does **not** recover the Automation parameter types, pointer ownership, BSTR lifetime rules, or per-callback semantic behavior.


## Outer WOL dialog modal dispatch resolved — static, 2026-12-21

The indirect call in `0x0043efe0` is now identified as MFC `CDialog::DoModal()`, not an unknown dialog helper:

- The first dialog object is constructed at stack-local `[ESP+0x64]` through `0x0043d740`; that constructor calls the MFC base constructor with resource ID `0x9a` and installs vtable `0x004d1bb8`.
- The object pointer is stored in global `0x00538568`. At `0x0043f068`, Recoil loads its vtable and dispatches through byte offset `+0xc0`.
- Vtable slot `0x004d1c78` contains thunk `0x004c5a6e`. The thunk is `jmp dword ptr [0x004cc3f8]`; the IAT entry at RVA `0x000cc3f8` is MFC42 ordinal 2514.
- MFC42 ordinal 2514 resolves to decorated symbol `?DoModal@CDialog@@UAEHXZ` (`CDialog::DoModal()`). Reference: [MFC42 ordinal map](https://github.com/vivisect/vivisect/blob/master/PE/ordlookup/mfc42.py).

Therefore the concrete sequence is: construct the resource-`0x9a` WOL dialog, store its pointer, then call its virtual `CDialog::DoModal()`. This closes the specific virtual-call identification gap. It still does not establish whether the dialog is enabled/visible in a particular runtime state or whether the guest runtime can reach the call.

The routine also constructs a second dialog at `0x00442220` with resource ID `0x9d` and vtable `0x004d1ed0`. Its semantic role remains unresolved; do not describe it as a second modal dialog without tracing its use.

### Final event-sink slot observation

The final observed sink target, `0x00441a00`, is a two-instruction leaf:

```asm
mov eax, dword ptr [0x004cc2b0]
ret
```

The DWORD at `0x004cc2b0` is `0x8000108a`. The function does not dereference ECX or read stack arguments, and ends in a plain `ret` with no stack cleanup. That is an ABI anomaly if this slot is an ordinary COM `__stdcall` method: the same object's IUnknown entries show the expected stack-based `this` argument and callee cleanup (QueryInterface at `0x00441660` reads three stack arguments and returns with `ret 0x0c`; AddRef/Release targets `0x00442770` and `0x00441620` return with `ret 0x04`). It may be a custom callback calling convention, a nonstandard thunk, or evidence that the final slot is not a normal IChatEvent method; static evidence here does not choose among those explanations. Do not infer a zero-argument signature or confirm `OnSquadInfo` from this target alone. Keep the name-to-slot mapping explicitly provisional until the WOLAPI callback callsite and type-library FUNCDESC/ABI are reconciled.


## Authoritative event-sink table boundary correction — 2026-12-21

This section supersedes the earlier 30-callback interpretation above. The prior analysis treated the first dword of the adjacent MFC message-map structure as a vtable entry. Re-reading the boundary shows the actual layout:

- Event-sink object is allocated as 0x20 bytes at `0x0043f610` and its interface vtable pointer is written as `0x004d1c90`.
- IUnknown occupies vtable offsets `+0x00`, `+0x04`, and `+0x08` (targets `0x00441660`, `0x00442770`, `0x00441620`).
- The actual callback pointer region is `0x004d1c9c` through `0x004d1d0c` inclusive: 29 pointers at offsets `+0x0c` through `+0x7c`. The final callback pointer in this region is `0x004412c0`.
- Address `0x004d1d10` is not another vtable slot. It begins an `AFX_MSGMAP` structure: its first field is `0x00441a00` (base-map accessor) and its second field is `0x004d1d18` (message entries).
- `0x00441a00` loads the MFC42 IAT entry at `0x004cc2b0` and returns it. That IAT slot is ordinal 4234, which the MFC42 ordinal map identifies as `?messageMap@CDialog@@1UAFX_MSGMAP@@B` — the static `CDialog::messageMap` object. `0x00441a10` returns `0x004d1d10`, the derived class's message-map structure. This pair is MFC message-map metadata, not an IChatEvent callback.

Therefore the concrete implementation evidence is **3 IUnknown entries + 29 callback pointers**, not 3 + 30. The WOLAPI type-library string metadata still names 30 IChatEvent methods. The one-method discrepancy is real and unresolved; do not align `OnSquadInfo` to `0x00441a00`. The 29 callback targets listed above remain in order, but their name-to-slot mapping is only provisional until the typelib FUNCDESC and WOLAPI dispatch path establish it. In particular, the absent thirtieth callback could be omitted by this client, supplied through another dispatch mechanism, or reflect a mismatch in how the string metadata was grouped; do not choose among these without evidence.

The resource-`0x9a` WOL modal call is independently resolved: `0x0043efe0` dispatches through vtable offset `+0xc0` to MFC42 ordinal 2514, `CDialog::DoModal()`. The secondary resource-`0x9d` object's role remains open.

Next static tasks:
1. Parse the embedded WOLAPI type-library resource and recover `IChatEvent` TYPEATTR/FUNCDESC counts, memids, invkind, parameter types, and flags; do not rely on strings alone.
2. Trace the WOLAPI connection-point Advise storage and every invocation path to determine whether it calls all 30 named methods or only 29.
3. Match the 29 actual sink methods to their argument stack layouts, pointer/BSTR ownership, and caller cleanup.
4. Keep boot-probe validation separate; no retail runtime execution is claimed.
