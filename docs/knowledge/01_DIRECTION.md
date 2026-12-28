# Direction and architectural decisions

## Active architecture
Custom launcher (Fish, Linux) -> Rust compatibility runtime -> canonical guest CPU/memory and interpreter -> shared provider registry, filesystem, input and rendering -> software or opt-in hardware presentation. The original game logic remains guest execution; no separate native Windows loader is needed to reach the known baseline. Accelerate bounded blocks inside the same runtime only when measured and differential-tested. Preserve current game data policy and application behavior.

| Approach | Evidence and disposition |
|---|---|
| Asset/engine reconstruction | V: local M1 export data; S: Python readers, Godot/Bevy diagnostic adapters. A as primary gameplay approach, useful for diagnosis and future texture tooling. |
| Static x86 lift to C | S: pcrecomp catalog/lifter, native32 ABI and integration research; historical local build progress reported. A as immediate project direction; no claim of a completed Linux lift. |
| Rust interpreter + compatibility providers | V: headless Mission 1 and normal hardware desktop gameplay; active reference. |
| Hybrid cached/translated blocks | V: bounded synthetic benchmark and short interactive A/B; U: latest heap MOV/mixed chaining. Incremental candidate, not a second runtime. |
| Separate direct native i386 PE startup | S/V partial CRT/MFC and window progress; A as active direction, research retained at native branch. |
| Software DirectDraw and D3D2/EGL/GLES2 | V: actual X11 Mission 1; partial fidelity. Active options. |
| Vulkan backend | P: alternative behind existing D3D2 contract; not implemented. D7VK historical helper/experiment, not active. |

Reference [docs/RECOIL_ENGINE_RECONSTRUCTION_DIRECTION.md](https://github.com/JaspreetSingh199/reco-1999/blob/5231f5515e73665bf6494450ac406e179b42c77f/docs/RECOIL_ENGINE_RECONSTRUCTION_DIRECTION.md) explicitly says Godot/Bevy diagnostic scenes are not original renderer acceptance. [runtime/docs/ARCHITECTURE_COMPARISON_SPOONZNET.md](https://github.com/JaspreetSingh199/reco-recomp/blob/d259c52cb73ad256c46f3226e8c496bd2fdb6740/runtime/docs/ARCHITECTURE_COMPARISON_SPOONZNET.md) and [runtime/docs/EXECUTION_BACKEND_POC.md](https://github.com/JaspreetSingh199/reco-recomp/blob/d259c52cb73ad256c46f3226e8c496bd2fdb6740/runtime/docs/EXECUTION_BACKEND_POC.md) establish execution-model differences. Historical Linux HLE planning at c39e2a4 is described in the latter, not independently re-audited. Follow the actual desktop baseline and retain multiple backends: do not rewrite all Windows APIs, replace the renderer wholesale, or merge research that changes guest behavior without an agreed benefit. No architecture change without user approval.
