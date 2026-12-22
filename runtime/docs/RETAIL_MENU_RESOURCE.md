# Retail MYMENU resource notes

Source: uploaded retail Recoil.exe, PE32/i386 image base 0x00400000.

The PE resource directory identifies a named resource:

- Resource type: 4 (MENU)
- Resource name: MYMENU
- Language: 0x0409
- Data RVA: 0x0037a530
- Data size: 0x3d0 bytes (976 bytes)
- Corresponding file offset in the uploaded executable: 0x000e4330

The resource is a classic MENU template (version 0, header offset 0). Its visible top-level popup labels are:

- &Game
- Campaigns
- &Options
- &Help

The important parser detail is that, for a popup item (MF_POPUP), the second WORD in the item header is not a command ID. It is the first UTF-16 character of the popup label. The following null-terminated UTF-16 string contains the remainder of that label.

Examples from the retail resource:

- Game: flags 0x0010, second WORD 0x0026 ('&'), following string 'Game'.
- Campaigns: flags 0x0010, second WORD 0x0043 ('C'), following string 'ampaigns'.
- Options: flags 0x0010, second WORD 0x0026 ('&'), following string 'Options'.
- Help: flags 0x0090 (MF_POPUP | MF_END), second WORD 0x0026 ('&'), following string 'Help'.

The previous parser treated that second WORD as a numeric command ID and therefore dropped the first character from popup labels. It also exposed bogus popup IDs such as 0x26 and 0x43. The parser now reconstructs the first character and reports the Win32 no-command-ID sentinel (u32::MAX, equivalent to -1); submenu handles remain in MenuItem.submenu.

Representative child items and command IDs observed in the resource:

| Menu | Item | ID | Flags |
|---|---|---:|---:|
| Game | Start | 0x0068 | 0 |
| Game | Multi Player Start | 0x9c53 | 0 |
| Game | Westwood Online... | 0x9c7e | 0 |
| Game | E&xit | 0x0067 | MF_END |
| Campaigns | C1: Island Storm | 0x9c55 | 0 |
| Campaigns | C2: Dust and Metal | 0x9c56 | 0 |
| Campaigns | C3: Thermal Meltdown | 0x9c57 | 0 |
| Campaigns | C4: Poison Valley | 0x9c58 | 0 |
| Campaigns | C5: Cold Kill Chaos | 0x9c59 | 0 |
| Campaigns | C6: Network Showdown | 0x9c5a | 0 |
| Campaigns | Use ZBD Files | 0x9c6b | MF_CHECKED |
| Campaigns | Use ZBD Textures | 0x9c7b | MF_CHECKED |
| Options | Software - GameZ | 0x9c83 | MF_CHECKED |
| Options | 320 x 240 | 0x0207 | MF_CHECKED |
| Options | Fullscreen | 0x9c4e | MF_CHECKED |
| Options | Full HUD | 0x9c4f | MF_CHECKED |
| Options | CD Audio | 0x9c7c | MF_CHECKED |
| Help | Online Manual | 0x006a | 0 |
| Help | About Recoil | 0x006b | MF_END |

Some zero-flag, zero-ID, empty-text entries are present in the resource. They are preserved by the parser; their UI meaning has not been inferred here.

A regression test now exercises the popup-label encoding with both an ampersand-prefixed label and a label whose first letter is stored in the second WORD.


## Complete recovered menu tree

The parser's corrected interpretation of the full resource is:

~~~text
&Game
  &Start                         command 0x0068
  Multi Player Start             command 0x9c53
  Westwood Online...             command 0x9c7e
  [empty item]                   command 0x0000
  E&xit                          command 0x0067

Campaigns
  C1: Island Storm               command 0x9c55
  C2: Dust and Metal             command 0x9c56
  C3: Thermal Meltdown           command 0x9c57
  C4: Poison Valley              command 0x9c58
  C5: Cold Kill Chaos            command 0x9c59
  C6: Network Showdown           command 0x9c5a
  Use ZBD Files                  command 0x9c6b [checked]
  Use ZBD Textures               command 0x9c7b [checked]

&Options
  Software - GameZ               command 0x9c83 [checked]
  Card 1                         command 0x9c72 [disabled]
  Card 2                         command 0x9c75 [disabled]
  Card 3                         command 0x9c76 [disabled]
  [empty item]                   command 0x0000
  320 x 200                      command 0x0206
  320 x 240                      command 0x0207 [checked]
  640 x 400                      command 0x0208
  640 x 480                      command 0x0209
  800 x 600                      command 0x9c71 [disabled]
  1024 x 768                     command 0x0210 [disabled]
  [empty item]                   command 0x0000
  DirectSound                    command 0x9c80
  A3D                            command 0x9c82
  [empty item]                   command 0x0000
  &Fullscreen                    command 0x9c4e [checked]
  Full HUD                       command 0x9c4f [checked]
  CD Audio                       command 0x9c7c [checked]
  Joystick                       command 0x9c7d

&Help
  Online Manual                  command 0x006a
  About Recoil                   command 0x006b
~~~

The empty entries are preserved as present in the resource. Their precise visual meaning has not been established.

## GAMEBMP bitmap resource

The same executable contains a named RT_BITMAP resource:

- Name: GAMEBMP
- Language: 0x0409
- Data RVA: 0x0037cd20
- Data size: 0x4b42a bytes (308,266)
- File offset: 0x000e6b20
- DIB header: BITMAPINFOHEADER, 40 bytes
- Dimensions: 640 x 480
- Pixel format: 8 bits per pixel, uncompressed BI_RGB
- Palette: 256 RGBQUAD entries
- Pixel data: 307,200 bytes

The extracted DIB visibly contains Recoil title artwork, vehicles, and Electronic Arts / Zipper Interactive branding. The retail API trace also records USER32 LoadBitmapA being called with the resource name GAMEBMP from the main executable during the painting path. This confirms the runtime reaches the resource-loading call; it does not by itself prove the bitmap was fully blitted to the framebuffer in that particular trace.


## Observed retail menu API sequence

The OpenCode API trace records the executable's menu setup sequence:

- LoadMenuA returns at 0x004303d1 for the named MYMENU resource.
- SetMenu returns at 0x004303f5 with window handle 0x70000018 and menu handle 0x72000010.
- RemoveMenu returns at 0x0043045b with arguments (0x72000010, 1, 0x400), i.e. root menu position 1 with MF_BYPOSITION.
- GetSubMenu returns at 0x00430466 with arguments (0x72000010, 2).
- A second RemoveMenu returns at 0x00430478 with arguments (0x7200000c, 0x9c4e, 0).

There is an unresolved consistency question: the decoded MYMENU root order is Game, Campaigns, Options, Help. Removing root position 1 should remove Campaigns; the subsequent zero-based GetSubMenu position 2 would then select Help, while command 0x9c4e (Fullscreen) belongs to Options. The trace records API call arguments/return addresses, not provider return values, so it does not prove that the first removal succeeded or that GetSubMenu returned the expected submenu.

Do not silently reorder the resource or change GetSubMenu semantics to compensate. When the PC is available, add temporary result logging for RemoveMenu/GetSubMenu and inspect the resulting root/submenu contents. This may be an original game quirk, a conditional menu path, or a remaining menu-model issue.


## Menu mutation diagnostics

The current source has an unresolved retail call-sequence question: `RemoveMenu(root, 1, MF_BYPOSITION)` is followed by `GetSubMenu(root, 2)`, and then a removal of command `0x9c4e` (Fullscreen) from the returned submenu. The static MYMENU tree labels position 2 as Options before mutation, but after a successful removal at root position 1, Help would ordinarily shift to position 2. Do not change ordering or API semantics based on this alone.

`RECOIL_MENU_TRACE=1` now logs:
- the complete menu tree produced by `LoadMenuA`;
- the HWND/root menu association from `SetMenu`;
- each `RemoveMenu` call, caller return address, removed item, and remaining root items;
- each `GetSubMenu` call, selected root item, returned handle, and returned submenu contents.

The next local trace can determine whether the first removal succeeded, whether the submenu handles are assigned as assumed, and whether the Fullscreen command is actually removed from the Options submenu. These logs are diagnostic only; the provider's menu semantics are unchanged. No compile/test/runtime validation was run for the trace addition.
