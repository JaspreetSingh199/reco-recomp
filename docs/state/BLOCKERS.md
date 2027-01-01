# Blockers and evidence gaps

Use IDs in task briefs and validation records. Open does not mean confirmed root cause.

| ID | Scope | Evidence / next gate |
|---|---|---|
| V-01 | i686 briefing regression | SIGSEGV reported; prior EIP=0. Static review found unanchored UI-group epilogue restores 272 of 720 stack bytes. Source repair and direct early-rejection regression prepared; native rerun required. |
| V-02 | Other regression failures | Host-default failures and isolated i686 AVI failure reported; AVI bounds repair source pending i686 run. No proven shared cause. |
| P2-195 | Warning audio | 195E trace exists, warning silence cause unconfirmed; compare observed provider calls/status. 195F queued-tail source alone does not close 195B–D. |
| P2-185/186 | SEH transfer/unwind | Need safe supported host-frame architecture and verified nested/collided cases. Never abandon live Rust host frames. |
| P2-187/189 | Owner-draw / codec | Actual callbacks, dynamic dependencies, dialog and playback traces needed; static [189B candidate inventory](../knowledge/P2_CODEC_DYNAMIC.md) recorded. 189G reservation source implemented; execution pending. |
| P2-190–194 | Retail-specific behavior | Require mapped routines and behavioral fixtures; no speculative changes. |
| PERF-01 | Native performance | Post-refactor gameplay and FPS comparison not performed. |

The [P2 checklist](../../runtime/docs/P2_CHECKLIST.md) owns task completion. [Validation results](../validation/RESULTS.md) owns run evidence. Remove or resolve a blocker only with evidence; no fabricated progress.
