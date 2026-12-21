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


## WOLAPI TYPEATTR/FUNCDESC recovered — authoritative callback layout (2026-12-21)

The embedded `TYPELIB` resource was extracted from `Westwood/wolapi.dll` (resource ID 1, language 0x0409; MSFT typelib blob at resource RVA 0x23878, size 0x5a94). Parsing its TypeInfo table identifies `IChatEvent` as TypeInfo index 8:

- `TYPEKIND = TKIND_INTERFACE`.
- `cFuncs = 30`, `cVars = 0`.
- `cbSizeVft = 132 (0x84)`, i.e. 33 DWORD entries: 3 IUnknown + 30 declared methods.
- All 30 FUNCDESC records are `FUNC_PUREVIRTUAL`, `INVOKE_FUNC`, `CC_STDCALL`.
- Every method returns the typelib's encoded HRESULT type. Exact parameter type descriptors still need full TYPEDESC decoding; parameter names and counts are available below.

The typeinfo auxiliary arrays provide explicit MEMBERIDs, function-name offsets, and function-record offsets. The method names and `oVft` values below come from FUNCDESC records, not string-pool ordering. This also corrects the earlier swap: `OnPrivateGameOptions` precedes `OnPublicGameOptions`.

| oVft | Method | Parameter names (count) | Observed sink target |
|---:|---|---|---:|
| `0x0c` | `OnServerList` | `res, servers` (2) | `0x0043f6b0` |
| `0x10` | `OnUpdateList` | `res, updates` (2) | `0x0043f830` |
| `0x14` | `OnServerError` | `res, ircmsg` (2) | `0x0043fa70` |
| `0x18` | `OnConnection` | `res, motd` (2) | `0x0043fa90` |
| `0x1c` | `OnMessageOfTheDay` | `res, motd` (2) | `0x0043fde0` |
| `0x20` | `OnChannelList` | `res, channels` (2) | `0x00441040` |
| `0x24` | `OnChannelCreate` | `res, Channel` (2) | `0x0043fe50` |
| `0x28` | `OnChannelJoin` | `res, Channel, User` (3) | `0x0043ff80` |
| `0x2c` | `OnChannelLeave` | `res, Channel, User` (3) | `0x004401d0` |
| `0x30` | `OnChannelTopic` | `res, Channel, topic` (3) | `0x00441240` |
| `0x34` | `OnPrivateAction` | `res, User, action` (3) | `0x004411c0` |
| `0x38` | `OnPublicAction` | `res, Channel, User, action` (4) | `0x00441200` |
| `0x3c` | `OnUserList` | `res, Channel, users` (3) | `0x004402c0` |
| `0x40` | `OnPublicMessage` | `res, Channel, User, message` (4) | `0x00440c80` |
| `0x44` | `OnPrivateMessage` | `res, User, message` (3) | `0x00440ce0` |
| `0x48` | `OnSystemMessage` | `res, message` (2) | `0x00440ef0` |
| `0x4c` | `OnNetStatus` | `res` (1) | `0x00440f40` |
| `0x50` | `OnLogout` | `status, User` (2) | `0x0043f9d0` |
| `0x54` | `OnPrivateGameOptions` | `res, User, options` (3) | `0x00440a30` |
| `0x58` | `OnPublicGameOptions` | `res, Channel, User, options` (4) | `0x004407e0` |
| `0x5c` | `OnGameStart` | `res, Channel, users, gameid` (4) | `0x004404c0` |
| `0x60` | `OnUserKick` | `res, Channel, kicked, kicker` (4) | `0x00441480` |
| `0x64` | `OnUserIP` | `res, User` (2) | `0x00441250` |
| `0x68` | `OnFind` | `res, chan` (2) | `0x00440e10` |
| `0x6c` | `OnPageSend` | `res` (1) | `0x00440d90` |
| `0x70` | `OnPaged` | `res, User, message` (3) | `0x00440d40` |
| `0x74` | `OnServerBannedYou` | `res, bannedTill` (2) | `0x00441260` |
| `0x78` | `OnUserFlags` | `res, name, flags, mask` (4) | `0x00441350` |
| `0x7c` | `OnChannelBan` | `res, name, banned` (3) | `0x004412c0` |
| `0x80` | `OnSquadInfo` | `res, id, Squad` (3) | `0x00441a00`* |

`*` The final sink target is **not a decoded callback handler**. It is `mov eax,[0x004cc2b0]; ret`; the IAT entry at `0x004cc2b0` is MFC42 ordinal 4234, `?messageMap@CDialog@@1UAFX_MSGMAP@@B` (the static `CDialog::messageMap` object). The same address `0x004d1d10` is the first field of an adjacent `AFX_MSGMAP` structure (`pBaseMap=0x00441a00`, `lpEntries=0x004d1d18`), and `0x00441a10` returns that structure address. The final vtable position expected for OnSquadInfo is therefore occupied/aliased by an MFC message-map accessor, not a normal callback implementation. The sink has 29 real callback handlers plus this anomalous final slot. Do not claim OnSquadInfo works or infer its calling convention from this target.

This is the precise resolution of the count issue: the typelib declares 30 methods and a 0x84-byte vtable; Recoil's object has the expected 30 post-IUnknown pointer positions, but the final position resolves to MFC message-map machinery rather than a semantically valid OnSquadInfo handler. Earlier claims that the 0x80 entry was outside the vtable were too strong; it is at the declared slot address, but its target is the wrong kind of function.

Next: decode the 30 parameter TYPEDESCs (including pointer/BSTR/SAFEARRAY and flags), inspect why the final slot aliases the MFC message map, and trace WOLAPI's callsite for DISPID/method 29. Keep boot-probe separate; no local execution is claimed.


## IChatEvent parameter TYPEDESCs decoded — 2026-12-21

The MSFT TYPEDESC segment resolves the callback parameter encodings. The interface GUID is `{4DD3BAF6-7579-11D1-B1C6-006097176556}`. All methods return HRESULT and use `CC_STDCALL`. The record types `Channel`, `User`, `Update`, and `Squad` are `TKIND_RECORD`, so the `*` below denotes a pointer to a record, not an interface pointer.

Signatures reconstructed from the 30 FUNCDESC records:

| Method | Parameter signature |
|---|---|
| `OnServerList` | `HRESULT res, BSTR servers` |
| `OnUpdateList` | `HRESULT res, Update* updates` |
| `OnServerError` | `HRESULT res, LPSTR ircmsg` |
| `OnConnection` | `HRESULT res, LPSTR motd` |
| `OnMessageOfTheDay` | `HRESULT res, LPSTR motd` |
| `OnChannelList` | `HRESULT res, Channel* channels` |
| `OnChannelCreate` | `HRESULT res, Channel* Channel` |
| `OnChannelJoin` | `HRESULT res, Channel* Channel, User* User` |
| `OnChannelLeave` | `HRESULT res, Channel* Channel, User* User` |
| `OnChannelTopic` | `HRESULT res, Channel* Channel, LPSTR topic` |
| `OnPrivateAction` | `HRESULT res, User* User, LPSTR action` |
| `OnPublicAction` | `HRESULT res, Channel* Channel, User* User, LPSTR action` |
| `OnUserList` | `HRESULT res, Channel* Channel, User* users` |
| `OnPublicMessage` | `HRESULT res, Channel* Channel, User* User, LPSTR message` |
| `OnPrivateMessage` | `HRESULT res, User* User, LPSTR message` |
| `OnSystemMessage` | `HRESULT res, LPSTR message` |
| `OnNetStatus` | `HRESULT res` |
| `OnLogout` | `HRESULT status, User* User` |
| `OnPrivateGameOptions` | `HRESULT res, User* User, LPSTR options` |
| `OnPublicGameOptions` | `HRESULT res, Channel* Channel, User* User, LPSTR options` |
| `OnGameStart` | `HRESULT res, Channel* Channel, User* users, INT gameid` |
| `OnUserKick` | `HRESULT res, Channel* Channel, User* kicked, User* kicker` |
| `OnUserIP` | `HRESULT res, User* User` |
| `OnFind` | `HRESULT res, Channel* chan` |
| `OnPageSend` | `HRESULT res` |
| `OnPaged` | `HRESULT res, User* User, LPSTR message` |
| `OnServerBannedYou` | `HRESULT res, INT bannedTill` |
| `OnUserFlags` | `HRESULT res, LPSTR name, UINT flags, UINT mask` |
| `OnChannelBan` | `HRESULT res, LPSTR name, INT banned` |
| `OnSquadInfo` | `HRESULT res, UINT id, Squad* Squad` |

Important limits: these are the typelib's declared native Automation/TYPEDESC types, not yet a proof of the runtime's ownership rules. `LPSTR` is a NUL-terminated narrow string, `BSTR` is a length-prefixed Automation string, and the record pointers are not automatically owned by the sink. We still need to inspect the WOLAPI invocation/caller side to determine whether pointers are borrowed for the callback duration, copied, or retained, and whether any callback uses a nonstandard marshalling path. Do not free or retain these values based on the signature alone.

The parameter flags are stored per parameter in the FUNCDESC data; the typelib has several trailing callback records with zero parameter flags rather than the usual `PARAMFLAG_FIN` bit. Preserve those raw flags when implementing the eventual callback ABI instead of normalizing every parameter to `[in]`.

Next: inspect WOLAPI's actual callback invocation sites and the lifetime of its Channel/User/Update/Squad records and LPSTR/BSTR buffers; verify the final OnSquadInfo slot anomaly; only then implement the callback sink. No local game execution is claimed.


## WOLAPI OnSquadInfo call path confirms the bad +0x80 sink slot is live — 2026-12-21

Static disassembly of `Westwood/wolapi.dll` confirms that the declared `OnSquadInfo` slot is actively called through the advised sink pointer; it is not merely an unused vtable tail:

- The IChat typelib has `RequestSquadInfo` at IChat vtable offset `+0xb0`, with one `UINT id` parameter. The corresponding DLL IChat vtable entry at `0x1001ba10` points to wrapper `0x10003b0b`.
- Wrapper `0x10003b0b` forwards the ID to its inner object's vtable offset `+0x80`, target `0x100068f9`.
- The inner method uses the format string at `0x1001d574`, `SQUADINFO %d`, confirming the request command.
- Separately, WOLAPI's event fan-out routine at `0x10003468` iterates its advised-sink array and invokes the sink vtable at offset `+0x80` with three explicit arguments (`res`, `id`, `Squad*` shape), matching the IChatEvent FUNCDESC for `OnSquadInfo` (three parameters). The indirect call is at `0x100034ab`: `call DWORD PTR [ecx+0x80]`. The fan-out routine returns with `ret 0x10`, consistent with a this pointer plus three stdcall arguments being its own input frame.
- Recoil's sink vtable slot `+0x80` points to `0x00441a00`, which is the MFC `CDialog::messageMap` accessor, not an OnSquadInfo body. That function is a plain `mov eax,[0x004cc2b0]; ret`; it does not consume the three callback arguments. If WOLAPI reaches this callback, the declared stdcall contract and actual target disagree, so the callback can corrupt the caller's stack and return a message-map pointer as HRESULT.

This is now a confirmed static ABI defect in the Recoil event sink's OnSquadInfo slot, not just a missing method-name count. It is reachable through the explicit IChat `RequestSquadInfo` API and the WOLAPI `SQUADINFO %d` protocol path. It does not establish that normal WOL login/menu flow requests squad info or that the retail game currently hits the defect.

One separate WOLAPI path at `0x10006937` also calls offset `+0x8c` on an internal object pointer. Do not conflate that with the external advised-sink call at `0x100034ab`; the object identity and role of the +0x8c call remain unresolved.

Next: trace the `SQUADINFO` response parser to `0x10003468`, verify the record construction/lifetime for `Squad*`, and inspect whether the Recoil event-sink class's vtable layout accidentally lets the MFC `GetMessageMap` virtual occupy the OnSquadInfo slot. No local runtime execution is claimed.


## Sink vtable composition explains the OnSquadInfo slot collision (2026-12-21)

The Recoil sink vtable bytes at 0x004d1c90 confirm the exact layout. The first three entries are IUnknown (0x00441660, 0x00442770, 0x00441620), followed by the 30 typelib-declared callback positions. Entries through +0x7c map to the 29 valid callback bodies. The pointer at +0x80 is 0x00441a00.

The constructor at 0x0043f610 allocates a 0x20-byte object, calls 0x00441600 on this+4, then installs 0x004d1c90 at object offset zero. This is a compact MFC-derived event sink object, not the WOL dialog itself.

The adjacent code establishes what the anomalous target is: 0x00441a00 loads the MFC42 imported CDialog::messageMap data pointer and returns; 0x00441a10 returns the AFX_MSGMAP structure at 0x004d1d10. The 0x004d1d10 address is exactly the vtable cell at +0x80 (the first DWORD stored there is 0x00441a00), while the message-map structure begins immediately after that cell at 0x004d1d14.

This strongly supports a class-layout explanation: the sink implements only 29 of the 30 IChatEvent methods, and the next inherited/overridden MFC virtual (GetMessageMap) occupies the position where OnSquadInfo is required. This is more specific than saying a random function pointer was corrupted. The exact source-level class declaration is unavailable, so describe this as a static vtable-layout inference, not recovered source.

The ABI consequence remains: WOLAPI invokes sink->vtable[0x80] as a stdcall callback with res, id, Squad*; 0x00441a00 is a plain ret and does not pop those 12 argument bytes. If the server delivers a squad-info event, the callback returns a message-map pointer in EAX and leaves the callback arguments on the stack. This is a concrete runtime hazard, but not evidence that ordinary startup triggers it.

No change to the runtime implementation is justified yet: the current bootstrap rejects Chat activation with REGDB_E_CLASSNOTREG, so it cannot reach this callback path. Do not implement a fake Chat COM object just to exercise it. Next static target is the WOLAPI protocol receive/parser path and the Squad record allocation/ownership. No game execution or boot success is claimed.


## Squad record layout, cache ownership, and Chat fan-out parent resolved (2026-12-21)

The embedded MSFT typelib TypeInfo index 10 identifies `Squad` as a TKIND_RECORD with `cbSizeInstance=188` bytes and six fields. Parsing its VARDESC entries and TYPEDESC/array descriptors gives this exact 32-bit layout:

| Offset | Field | Type |
|---:|---|---|
| 0 | `id` | UINT32 |
| 4 | `SKU` | INT32 |
| 8 | `members` | INT32 |
| 12 | `next` | `Squad*` (self-reference) |
| 16 | `URL` | `char[129]` |
| 145 | `name` | `char[41]` |

The two inline strings are VT_CARRAY of VT_I1 with 129 and 41 elements; they are not LPSTR pointers. The offsets and total size (188) are consistent with the record's TLB `cbSizeInstance`.

WOLAPI's generic cache/hash implementation confirms by-value storage and copy-out:

- Insertion allocates `0xc4` bytes, copies `0x2f` DWORDs (188 bytes) from the supplied record to node offset `+4`, and initializes the node's chain pointer at `+0xc0`. The node therefore holds a 4-byte key, the complete 188-byte record, and a 4-byte chain link.
- Lookup compares the key and copies the same `0x2f` DWORDs from node `+4` into the caller's output buffer. It does not return a pointer into the hash node.
- `RequestSquadInfo` inner method `0x100068f9` allocates a 188-byte local record at `[ebp-0xbc]` and looks it up in the cache at inner-object `+0x6560`. On a hit, it passes that local record pointer onward; on a miss, it formats/sends `SQUADINFO %d`.

The previously unresolved `+0x8c` call is now identified. Inner constructor `0x10006358` passes its parent argument into `0x1000d4f3`, which stores it at inner-object `+0x2014`. The IChat wrapper `0x10002749` constructs the inner object with `this-0x10`, i.e. the Chat base object (the IChat interface subobject is at Chat base `+0x10`). Chat base vtable `0x1001ba34` has `0x10003468` at offset `+0x8c`. Therefore the call at `0x10006937` is Chat::event-fan-out, not an unrelated internal callback. That fan-out iterates the advised sink list and invokes sink vtable `+0x80` at `0x100034ab`.

This closes the dispatch chain for a cached squad result: `RequestSquadInfo` cache hit -> parent Chat vtable `+0x8c` (`0x10003468`) -> advised IChatEvent sink `+0x80` (`OnSquadInfo`). The `Squad*` passed by this path points to the request method's stack-local 188-byte copy, not the cache node. Its lifetime is therefore callback-scoped; a sink must copy the fields it needs before returning and must not free the pointer. This is a stronger ownership conclusion for this specific cache-hit path, not yet a complete analysis of every server-response parser path.

The earlier note that `+0x8c` must not be conflated with the external `+0x80` sink slot remains semantically important: they are different vtables/dispatch layers, but the parent Chat `+0x8c` method is now proven to be the fan-out that reaches the external sink `+0x80`. No local runtime execution or boot success is claimed.


## WOLAPI numeric receive-dispatch narrowed (2026-12-21)

The receive-line parser at `0x10007808` parses the server numeric and dispatches the custom WOL range `0x25a..0x262` through a nine-entry jump table at `0x10009d93`. The exact table is:

| Numeric | Handler |
|---:|---:|
| `0x25a` | `0x10009d50` |
| `0x25b` | `0x10009d82` |
| `0x25c` | `0x10009d82` |
| `0x25d` | `0x10009bef` |
| `0x25e` | `0x100098b4` |
| `0x25f` | `0x10009d50` |
| `0x260` | `0x10009c2f` |
| `0x261` | `0x10009c6f` |
| `0x262` | `0x10009d26` |

The `0x262` handler (`0x10009d26`) parses a numeric value from the third parsed token (`[esi+8]`, bounded to 0x20 chars) and calls `0x10003b2c` on the Chat parent object stored at inner `+0x2014`. That method writes the value to Chat object offset `+0x24`. This proves the numeric route and state update, but does not yet prove that `0x262` is the full Squad-record payload or that it directly invokes `OnSquadInfo`. No Squad pointer is constructed in this handler. Avoid labeling it as the Squad event until the neighbouring `0x260/0x261` handlers and the state consumer are traced.

The two adjacent handlers `0x10009c2f` and `0x10009c6f` allocate and populate `0xf8`-byte records, while `Squad` is 188 bytes. They are therefore not straightforward copies of the typelib Squad record. The receive parser likely has a multi-message or separate record path; next trace is the consumer of Chat+0x24 and the semantics of numeric 0x260/0x261, then follow any cache insertion keyed by the stored ID. This remains static analysis only.


### Correction: receive jump-table indexing (2026-12-21)

A second byte-accurate read of the nine DWORDs at `0x10009d93` corrects the table printed in the preceding section. The actual order is: `0x25a -> 0x10009d50`, `0x25b -> 0x10009d82`, `0x25c -> 0x10009d82`, `0x25d -> 0x10009bef`, `0x25e -> 0x100098b4`, `0x25f -> 0x10009d50`, `0x260 -> 0x10009c2f`, `0x261 -> 0x10009c6f`, `0x262 -> 0x10009d26`. The previous mapping omitted the duplicate second entry and shifted the later handlers by one; use this corrected mapping. The semantic caveat about 0x262 remains unchanged.


## Confirmed server response path to OnSquadInfo (2026-12-21)

The receive parser at `0x10007808` has a separate numeric branch for `0x166` (decimal 358). The branch at `0x100079c5` calls `0x1000883c`; it is not part of the `0x25a..0x262` table. This is the missing inbound Squad path.

`0x1000883c` builds a 188-byte stack-local candidate at `[ebp-0xbc]`. It parses the squad ID into the first DWORD and copies a parsed string into `[ebp-0x2b]`, which is exactly record offset `+0x91` (the typelib `name[41]` field). It consults the Squad cache at inner-object `+0x6560`, then inserts the stack record through `0x10009e9e` (which copies 0x2f DWORDs / 188 bytes into a cache node). Finally it calls the parent Chat object's vtable `+0x8c` with `(result=0, id=[ebp-0xbc], Squad*=&[ebp-0xbc])`. Parent slot `+0x8c` is `0x10003468`, the event fan-out; that fan-out invokes each advised IChatEvent sink's slot `+0x80`. Thus numeric `0x166` is the concrete receive-side path that reaches the external `OnSquadInfo` callback slot.

This also confirms callback lifetime on the response path: the pointer passed to Chat fan-out is the parser's stack-local record. The cache stores a by-value copy first; the callback receives the stack object synchronously. The sink must copy any fields it retains and must not free the pointer. The current Recoil sink's `+0x80 -> 0x00441a00` mismatch therefore is reachable if a `0x166` response arrives, not merely if the cache was pre-populated.

Caution on record completeness: this routine visibly writes the ID and `name` field, and performs a cache lookup into a separate adjacent 188-byte temporary before inserting the candidate. The exact purpose of that lookup/output and the initialization of the other Squad fields are not yet fully explained. Do not claim every Squad field is populated or validated by this handler. The distinct numeric `0x262` handler only updates Chat parent offset `+0x24`; it is not the confirmed OnSquadInfo payload path.
