# Architecture navigation

- [Native module map](../../runtime/docs/NATIVE_MODULE_MAP.md): canonical source ownership and split layout.
- [Execution backend research and rationale](../../runtime/docs/EXECUTION_BACKEND_POC.md).
- [Mechanical refactor backlog](../../runtime/docs/REFACTOR_BACKLOG.md): size exceptions and extraction status.
- [Runtime launcher and requirements](../../runtime/README.md), [build prerequisites](../../requirements.txt).
- [Frontend replacement](../../runtime/docs/NATIVE_FRONTEND_REPLACEMENT.md), [native system fonts](../../runtime/docs/NATIVE_SYSTEM_FONTS.md).
- [PE32 validation contract](../../runtime/docs/PE32_VALIDATION_CONTRACT.md), [x86 engine rewrite plan](../../runtime/docs/X86_ENGINE_REWRITE_PLAN.md), [x86 reference instruction inventory](../../runtime/docs/X86_REFERENCE_INSTRUCTION_INVENTORY.md).
- [Decisions](../decisions/INDEX.md) and [root rules](../../AGENTS.md).

Native execution accelerates the existing compatibility-provider runtime. Preserve shared resources, software path, scheduling, ABI and performance; do not introduce a parallel architecture.
