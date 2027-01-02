# P1 provider diagnostics — 2027-01-02

Owner-authorized collection only; do not change gameplay. Finish the P2 baseline gate in [active task](../tasks/ACTIVE.md) first.

## One-command workflow

From work/native-x86, run:

    fish runtime/tools/p1_collect.fish --mode all

Follow the prompts and quit each session normally. The same route and comparable in-game duration matter more than exact wall-clock launch duration. Upload the printed ZIP after reviewing its contents. Quick smoke check: omit --mode all. Use --dry-run to preview without launching. Optional modes: timing (25/60/120/200 FPS), projection (software/hardware at default and 1920x1080 internal render size), input (keyboard/mouse/focus/controller). All mode runs nine sessions, stopping on launcher failure or missing logs. Existing settings other than explicit command overrides remain in force; the collector does not save settings or install dependencies.

## Evidence

- Exact commit and dirty flag; SHA-256 fingerprints and lengths of the configured game/CRT/MFC, settings file and observed runtime binary, never file contents. A missing fingerprint is explicit. The runtime fingerprint is sampled after launch, not a proof of the exact bytes loaded.
- Launcher output, exact launcher-reported log path validated inside the configured state log directory; first/last 8 MiB of long game logs. Original logs remain untouched.
- P1_TIMING: independent channels for QPC, QPF, GetTickCount, timeGetTime, primary-copy changes and frame pacing. First 32 events and every 128th event up to 4096 emitted lines per channel; sequence gaps are intentional. QPC/QPF return values are success indicators, not the guest output counters. Copy transitions are not simulation frames. Frame pace samples record requested remaining wait and actual host wait, including any cooperative scheduling.
- Hardware profiles, projection-specific presentation/composition and input-specific DirectInput trace counts. Timing sessions omit those additional verbose traces. Missing metrics are explicitly reported.
- summary.json and report.md compare available host telemetry without declaring behavioral equivalence. The private state diagnostics directory retains per-run files even if the process is interrupted. Ctrl-C stops the owned launch process; the collector attempts to archive partial evidence.

No binaries, assets, saves, settings contents, broad environment dumps or automatic uploads. Home/repo redaction is best effort; arbitrary guest strings may contain personal information. Inspect ZIP before sharing.

## Validation and limitations

    python3 -m unittest discover -s runtime/tools -p test_p1_analyse.py
    fish runtime/tools/native_deps.fish --test p1_timing_tests -- --test-threads=1
    python3 runtime/tools/audit_source_sizes.py --check

Remote targeted fixture: 9 Python unit/integration tests passed, including subprocess-backed mock collection and archive validation. All nine dry-run scenarios resolved. Changed-source size audit passed; captured dispatch restored byte-for-byte to 565-line baseline. No Rust toolchain/Fish/i686 SDL environment here; full repo audit, native compile, trace validation and untraced FPS comparison pending on Pauline.

Do not infer vehicle, projectile, collision, weapon or AI state from host API counts. [Research ledger](../knowledge/P1_RESEARCH_LEDGER.md) tracks the remaining live behavioral evidence. Diagnostics do not advance P2 percentage or prove P1 gameplay implementation.
