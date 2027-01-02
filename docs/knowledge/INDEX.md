# Knowledge — subsystem navigation

These are entry points to existing evidence, not new runtime behavior. For a local checkout use docs_catalog.py with the topic keywords (and --include-archive only when required). Unlisted evidence remains at its original path.

| Subsystem | Read first | Search keywords |
|---|---|---|
| CPU, execution, SEH | [backend decision](../../runtime/docs/EXECUTION_BACKEND_POC.md), [P2 185–186](../../runtime/docs/P2_CHECKLIST.md), [segment access audit](../SEGMENT_ACCESS_AUDIT.md), [MFC42 exception prologue evidence](../archive/2027-01-01-pre-v3/docs--MFC42_EH_PROLOG_HANDOFF_2026-12-22.md) | cpu, unwind, seh, native |
| Graphics, rendering, HUD, menus | [module map](../../runtime/docs/NATIVE_MODULE_MAP.md), [retail menu resource](../../runtime/docs/RETAIL_MENU_RESOURCE.md), [P0 archive](../archive/INDEX.md) | d3d, hud, menu, surface |
| Input and controllers | [P1 input compatibility](P1_INPUT_COMPATIBILITY.md), [P1 checklist](../../runtime/docs/P1_CHECKLIST.md) | dinput, input, joystick |
| Audio and warnings | [P2 195](../../runtime/docs/P2_CHECKLIST.md), [blockers](../state/BLOCKERS.md) | audio, sound, warning |
| Video and codecs | [P2 189](../../runtime/docs/P2_CHECKLIST.md), [dynamic dependency candidates](P2_CODEC_DYNAMIC.md), [blockers](../state/BLOCKERS.md) | avi, codec, indeo, vfw |
| Vehicles, physics, collision | [P1 199 onward](../../runtime/docs/P1_CHECKLIST.md), [P2 190–194](../../runtime/docs/P2_CHECKLIST.md) | vehicle, physics, collision |
| Weapons, AI, scripting | [P1 checklist](../../runtime/docs/P1_CHECKLIST.md) | weapon, ai, script |
| Camera / projection | [196 projection](../../runtime/docs/P1_CAMERA_PROJECTION.md), [197 secondary camera](../../runtime/docs/P1_SECONDARY_CAMERAS.md) | camera, projection, sensor |
| Timing and scheduling | [P1 presentation and timing](P1_PRESENTATION_TIMING.md), [198 timing](../../runtime/docs/P1_TIMING_FOUNDATION.md) | frame, timing, scheduler |
| Import/exports, assets and installed file inventory | [binary index](BINARY_INDEX.md), [CD media lookup](../../runtime/docs/RETAIL_CD_MEDIA_LOOKUP.md), [runtime bundle](../../runtime/docs/RETAIL_RUNTIME_BUNDLE.md) | pe, import, asset, cabinet |

P1 collection: [diagnostics](../validation/P1_DIAGNOSTICS.md).

P1 research coverage and remaining evidence gates: [research ledger](P1_RESEARCH_LEDGER.md).

Additional startup evidence: [menu boot path](../../runtime/docs/RETAIL_MENU_BOOT_PATH.md), [startup loop](../../runtime/docs/RETAIL_STARTUP_LOOP_ANALYSIS.md), [WOLAPI dialogs](../../runtime/docs/WOLAPI_DIALOG_REACHABILITY.md). Logs: [diagnostic archive index](../../runtime/docs/DIAGNOSTIC_ARCHIVE_INDEX.md).

The private SQLite index is metadata-only and should be queried before new disassembly. A static candidate is not confirmed behavior.
