# P1 input compatibility — 209–211

Research only. Source baseline `bd7289e620e9438acf275f5e3bf70b1c0319e287`; no runtime changes or hardware tests.
Static PE reference: SHA-256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0, private V2 index module 1. Addresses below identify standard API call sites/data format headers, not dynamic execution. Do not mix another executable's addresses.

## Retail DirectInput ABI evidence

| API/format | Static evidence |
|---|---|
| DirectInputCreateA | 0x471ba0, version 0x500 |
| Keyboard CreateDevice / SetCooperativeLevel | 0x46f35d / 0x46f37c |
| Keyboard SetProperty / SetDataFormat / Acquire | 0x46f399 / 0x46f3b4 / 0x46f3ca |
| Keyboard GetDeviceData | 0x46f483 |
| Mouse CreateDevice / QueryInterface / SetDataFormat | 0x470209 / 0x47021d / 0x470236 |
| Mouse SetCooperativeLevel / SetProperty / Acquire | 0x47024f / 0x47027e / 0x470325 |
| Mouse Poll / GetDeviceState | 0x47040c / 0x470419 |
| Joystick EnumDevices | 0x471e6e, interface slot 4, device type 4, attached-only flag 1 |
| Enumeration callback CreateDevice / QI | 0x471f77 / 0x471f8f; device2A IID 5944e682-c92e-11cf-bfc7-444553540000 |
| Joystick SetDataFormat / GetCapabilities / SetCooperativeLevel | 0x471e93 / 0x471e9e / 0x471ee3; capabilities size 44 |
| Joystick Acquire / Unacquire / Release | 0x471fbc / 0x47228c / 0x472297 |
| SetProperty deadzone / range | 0x4721d2 / 0x47221a; ordinals 5 / 4, by offset |
| GetProperty range | 0x472261, ordinal 4 |
| Joystick Poll / GetDeviceState | 0x4722df / 0x4722ef, state bytes 272 |
| CreateEffect | 0x47246a, device2 slot 18; wrapper at 0x472450, three direct static references |

PE data-format header decoding independently matched the supplied executable hash:

| Header VA | Header/object size | Flags | State bytes | Object records |
|---|---:|---:|---:|---:|
| 0x4c73f0 keyboard | 24/16 | 2 | 256 | 256 |
| 0x4c7480 mouse | 24/16 | 2 | 16 | 7 |
| 0x4c7ee0 joystick | 24/16 | 1 | 272 | 164 |

Joystick format is the standard DIJOYSTATE2-sized absolute format. The descriptors contain 32 axis-type records (including alternate/optional entries), four POV fields at offsets 32, 36, 40, 44 and 128 button bytes starting at 48. Do not infer 32 physical axes. Honor the requested object descriptors, object IDs, offsets and verified device capabilities. Range/deadzone records use 16-byte property headers and total size 24/20 respectively. Numeric configured ranges and effective hardware behavior remain unobserved. CreateEffect is verified as a requested interface path, not proof a physical device has played an effect.

## Runtime source audit

In `runtime/src/dispatch_discovery/providers_12_dinput_interface_method.rs`:
- CreateDevice supports keyboard/mouse, rejects other devices; EnumDevices returns success without enumerating callbacks. QI admits the device2 interface.
- Acquisition is a Boolean. Poll and reads require acquisition. Cooperative level records window/flags, but is not a complete focus-loss/reacquisition policy.
- SetDataFormat records size without interpreting object descriptors. GetCapabilities is mostly zero-filled. Only the buffer-size property is implemented; range and deadzone are not.
- Keyboard immediate state uses 256 bytes; buffered state uses 16/20-byte event records and supports peeking. Unknown state shapes can be zero-filled. Mouse immediate state supplies relative counts, wheel and buttons; no buffered mouse equivalent. A zero-filled 272-byte packet is not controller support.
- No CreateEffect implementation at device slot 18. Force feedback is a confirmed provider gap; unsupported hardware must remain distinguishable from successful effect creation.

In `runtime/src/live/core_01_recoil_window_open.rs` and `core_02_window.rs`:
- Keyboard tracks down/up state and bounded buffered transitions, suppresses duplicate state, provides time and sequence fields. Focus/menu transitions discard stale press events and release held keys/buttons, reset relative motion.
- Focus restoration and capture are separate host state from DirectInput acquisition; current source does not establish guest reacquisition on recovery.
- SDL events feed relative motion, button transitions and wheel; reads drain motion. Current SDL bridge does not enumerate controllers or consume controller events. Relative-mode API return is not checked.
- Host frontend settings manage auto-grab; original game binding persistence, sensitivity and mouse-only controls are not replaced by frontend settings.

## Implementation and validation gates (not started)

- Keep existing shared DirectInput provider, guest callback/ABI machinery, host input and settings infrastructure. Do not introduce a second input system.
- 209: record acquisition/return codes, focus loss/gain, buffered and immediate release ordering, modifier combinations, simultaneous keys, and original binding persistence across restart. Distinguish host menu hotkeys from guest keys.
- 210: compare accumulated relative counts and consumption, capture transitions, wheel/button ordering, mouse-only configurations and sensitivity across elapsed-time-equivalent runs. Do not introduce host-side extra sensitivity/smoothing without evidence.
- 211: validate enumeration with no device and an attached device, callback order and return values; check format/object bounds, properties and acquire/poll/state contract. Exercise neutral/pressed buttons, centered and directional POV, axis extrema and dead-zone boundaries using real or synthetic standard API fixtures. Validate effect support/unsupported results and cleanup on unacquire/disconnect.
- Headless replay is useful for provider tests; it is not live controller replay. For live diagnosis use RECOIL_DINPUT_TRACE and retain concise logs.
- Existing regression source includes `live_input_focus_release_drops_stale_presses_but_keeps_releases`, `live_input_buffers_keys_and_preserves_fast_mouse_clicks`, `keyboard_replay_serializes_partial_buffer_reads`, `mouse_replay_waits_for_screen_and_preserves_button_transitions`, and frontend/settings persistence tests. None executed in this research pass.

Prior [controller movement notes](P1_CONTROLLER_MOVEMENT.md) are candidate consumer research with legacy labels, not evidence of POV or force-feedback handling. See [research ledger](P1_RESEARCH_LEDGER.md) for evidence levels.
