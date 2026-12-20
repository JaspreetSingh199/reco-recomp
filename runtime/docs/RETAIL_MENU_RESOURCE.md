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
