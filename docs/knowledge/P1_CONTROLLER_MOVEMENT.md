# P1 controller movement — 211G/H

Static evidence from owner-supplied Recoil.exe; no retail bytes bundled. Research only, not implementation or gameplay validation.

## 211G — analog consumer
- 0x425a20 receives object wrapper in ECX; state = [wrapper+4], descriptor = [[wrapper+8]+4]. Global 0x4f36b0 gates entry; 0x4083c0 gates joystick path; 0x472390 returns snapshot.
- Normal mode: signed X negated times [0x4f3358] -> state+0x6c (0x425b02); Z negated times [0x4f3380] -> +0x68 (0x425b16); Rz times [0x4f3394] -> +0x78 (0x425b22). Y negated times [0x4f336c], blended with previous +0xe8 at 0x425ad5–0x425aec. Do not add duplicate host smoothing.
- Mode state+0x58c == 7: positive scaled X -> +0xe4, negative scaled Y -> +0xe8, zero +0xec/+0xf0 (0x425a66–0x425a91).

## 211H — dispatch
- Calls 0x426455 and 0x426545 both gated by wrapper == [0x4f36a4]; latter reached for state+0x60 values 4 or 6. Loop follows wrapper+0 at 0x426583. Global assignment at 0x4209cb; semantic ownership still open.
- First path can call 0x4266b0 at 0x42647f. Dispatcher returns for null wrapper or state+0x60 == 4; nonzero state+0x18 clears +0x74/+0x70/+0x68/+0x6c.
- Descriptor [[wrapper+8]+4]+0xa4 selects jump table 0x426750: 0 -> 0x428120; 1 -> common continuation; 2 -> 0x428520; 3 -> 0x426770; 4 -> 0x427140; 5 -> 0x4279f0; above 5 -> common continuation.
- Common continuation compares wrapper with separate global 0x4f3a88; calls 0x458af0 on state+0x3ec and conditionally 0x42fdc0 after 0x42fa80.

## Reproduction / next
Use objdump -d -Mintel with address ranges 0x425a20–0x425b50, 0x426400–0x4265c0, 0x4266b0–0x426770 on supplied executable. Next trace assignment 0x4209cb and identify five descriptor modes from constructors and consumers. Vehicle identities, physical controller behavior and runtime integration remain unverified. No source changes or runtime tests in this batch.
