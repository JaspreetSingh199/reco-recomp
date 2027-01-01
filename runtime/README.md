## Active native launcher (work/native-x86)

The custom launcher starts the original game directly through the native i686 runtime. Native execution, cooperative workers, audio and a 60 FPS limit are default. Use your own legitimate installed game and local 32-bit MFC/CRT files.

```fish
fish runtime/tools/play_recoil.fish
fish runtime/tools/play_recoil.fish --settings
fish runtime/tools/play_recoil.fish --configure --fullscreen --fps 60 --audio --volume 80 --resolution 1280x960
```

Use `--no-audio`, `--fps 0`, `--windowed`, `--software` or `--hardware` for one-shot overrides. `--native-probe` is headless. The window resolution only changes host presentation dimensions. The interpreter and its execution tools are retired here; historical instructions below refer to the preserved research branch `work/discovery-shadow`. See NEXT_CHAT_PROMPT.md and runtime/discovery/SHADOW_HANDOFF.md for current validation status.

## Native build prerequisites

See [requirements.txt](../requirements.txt). On Arch/CachyOS, `fish runtime/tools/native_deps.fish --setup` checks or provisions the private i686 SDL2 prefix; `--check`, `--test --no-run` and `--test` use the same 32-bit library selection. System packages must be provisioned separately by the owner. Hardware builds also need EGL/GLESv2; fonts are optional.

## Historical archive (read targeted parts only)

Original content is preserved in order, with original line ranges. Historical relative links refer to their original document location.

- [Lines 1–465: Active native launcher (work/native-x86)](docs/archive/runtime-readme/part-01.md)
- [Lines 466–938: 2026-12-24 continuation — make the outer-SS validation-order fix real in the current source](docs/archive/runtime-readme/part-02.md)
- [Lines 939–1414: Validation evidence and bounded low-memory follow-up — 2026-12-24 18:01 IST](docs/archive/runtime-readme/part-03.md)
- [Lines 1415–1495: IRET/RETF focused batch closed — 2026-12-25](docs/archive/runtime-readme/part-04.md)
