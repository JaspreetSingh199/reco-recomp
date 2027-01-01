# Native validation commands (Fish)

Use the repo root, correct branch and existing build helper; avoid direct cargo commands that accidentally link host x86_64 SDL2. See [requirements](../../requirements.txt). Owner handles system package installation. No automatic pull, sudo or CI.

```fish
# Run only when environment/dependencies changed, or before first test.
fish runtime/tools/native_deps.fish --check
# Compile only (interactive,d3d2-prototype on i686).
fish runtime/tools/native_deps.fish --test --no-run
# Focused test; substitute exact full test identity or unique substring.
fish runtime/tools/native_deps.fish --test briefing_progress_pair_resizes_and_recomputes_fraction -- --test-threads=1 > /tmp/recoil-focused.log 2>&1
# Run at the validation gate, not on every isolated repair.
fish runtime/tools/native_deps.fish --test -- --test-threads=1 > /tmp/recoil-tests.log 2>&1
python3 runtime/tools/audit_source_sizes.py --check
```

Capture exit status immediately and verify test counts/results; a successful zero-test filter is not evidence. Check relevant formatting without mass-reformatting existing source. For GDB use the actual helper-built binary path and the helper's runtime library environment (Pauline's private prefix is `$HOME/.local/recoil-deps32/lib`); inspect only relevant registers/backtrace. Never substitute a host build for an i686 validation result.

Owner-run gameplay/audio trace (when requested):
```fish
env RECOIL_WARNING_AUDIO_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware
```
Record exact commands, HEAD, feature flags, test counts and actual observed gameplay/FPS. Collect WARNING_AUDIO_SNAPSHOT, RETAIL_WARNING and NATIVE_SEH_UNWIND_REQUEST only as relevant; avoid unbounded log reads.
