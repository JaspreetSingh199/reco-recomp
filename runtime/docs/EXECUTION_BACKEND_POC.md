# Recoil execution backend decision

Hardware Mission 1 currently takes 335–357 ms per frame in guest
execution and dispatch. Even if guest execution could use the entire
frame budget, 30 FPS requires about 10–11× less guest time and 60 FPS
about 20–22×. The real budgets are tighter once rendering and host API
work are included.

## Existing work and reusable boundaries

The current Rust runtime owns the PE32 map and section permissions
(`image.rs`), guest memory, segment and x87 state (`cpu.rs`), page
translation (`paging.rs`), scheduling (`guest_threads.rs`), and the
stack/callback/provider boundary (`dispatch_discovery.rs`). It already
has an iced-x86 dependency and CPU fixtures covering paging, faults,
instruction semantics and Windows calling conventions. The interpreter
remains the reference implementation for these contracts.

The earlier static recompilation comparison documents the local
research into pcrecomp's function catalog, generated C bodies and
dispatch table. [Previous static recompilation audit](ARCHITECTURE_COMPARISON_SPOONZNET.md)

The historical `origin/experiment/linux-native-win32hle` tree at
`c39e2a4` records a Linux HLE plan and graphics tooling. Its source
tree contains graphics Rust crates and a D7VK build helper. The
static-lift baseline in that research used pcrecomp's 32-bit Windows
host and native Windows DLLs. Its function recovery, lift IR concepts
and differential validation are reusable. Integrating generated code
with the current Rust runtime would require a new guest memory,
callback and import bridge. This experiment uses the existing iced-x86
dependency and repository fixtures directly.

## Architecture comparison

| Path | Cost and performance | Guest compatibility and host boundary |
| --- | --- | --- |
| Decoded interpreter and basic-block cache | Lowest implementation cost. Removes repeated decoding while keeping per-operation semantic work. Measured guarded execution was 1.76–2.85× faster on these blocks. | Reuse existing checked memory, x87, segment, fault and provider helpers. Cache keys need CPU mode and executable mapping identity. Writes through guest memory, aliases and providers must invalidate cached code. Blocks must observe exact scheduler budgets and stop at provider, interrupt and exception boundaries. |
| Dynamic recompilation with interpreter exits | Incremental but higher effort. Native register-only work was much cheaper, and the guarded gain was 2.15–3.01×. Coverage and entry/exit cost determine end-to-end improvement. | Keep a canonical guest state at exits. Start with flat, unpaged code; extend through checked memory helpers before adding fast accesses. Keep x87 in the interpreter until precision control, status and exceptions match. Use mapping/permission generations and write invalidation before removing byte checks. Preserve faulting EIP, per-instruction effects, thread budgets and the existing API/callback dispatcher. |
| Native or static lift with existing API translation | Highest upfront coverage and integration cost here. Ahead-of-time optimization and direct control flow have high throughput potential. The earlier Windows-host lift is useful feasibility evidence; Linux Rust-host throughput is unmeasured. | A lifter must resolve indirect targets, modules and synthetic API addresses, and use managed guest memory or a separately validated flat mapping. Direct execution needs explicit FS/TEB, x87 and protection handling and must translate native traps back to precise guest exceptions. Static code needs a policy for writable code, dynamic modules and guest threads. Windows x86 calling conventions and callback stack state require adapters to the Rust provider ABI. |

Choose tiered dynamic recompilation as the long-term candidate. Use a
decoded block tier for high-coverage measurement and shared semantics.
Compile hot blocks to native code once their exits and invalidation
rules are established. Static lifting remains useful for inspecting
function coverage and comparing generated code.

## Bounded implementation

The Linux x86-64 `native-block-poc` test harness decodes up to 32
unprefixed MOV, ADD, SUB, AND, OR, XOR and CMP instructions with
register or supported immediate operands. iced-x86 encodes host
instructions over caller-saved registers and a fixed register/state
record. Guest ESP is an ordinary value in the record. The private code
mapping transitions from RW to RX, and guest bytes are decoded into
checked operands before code generation. The native block returns
arithmetic flags; Rust merges them into guest EFLAGS and matches the
interpreter's deterministic AF behavior on logical operations.

The checked entry enforces a sufficient instruction budget, flat
32-bit CS, live execute permissions and an exact byte match. Paging,
single-step/debug and interrupt states take the interpreter path. The
mixed fixture executes memory operations and a conditional branch with
the interpreter at the native block boundaries. Differential tests
compare GPRs, EFLAGS, EIP, instruction counts and the mixed fixture's
memory results and branch outcomes. A guard test covers modified code,
permission changes and rejected machine state. The experiment is
compiled into the opt-in test harness only.

## Release benchmark

AMD Ryzen 5 5600H, Linux x86-64. Median of five samples of 60,000
iterations after warm-up. Times are nanoseconds per workload iteration
except the final column. Checked columns include byte validation and
guest-state transfer. The mixed row also includes the same three
interpreter steps in every checked backend. Core columns time only the
register block with a ready state record.

| Workload | Guest ops | Interpreter ns | Decoded checked ns | Native checked ns | Decoded core ns | Native core ns | Decode, compile and drop µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Register moves | 10 | 565.5 | 198.4 | 187.8 | 11.9 | 3.0 | 9.48 |
| Integer ALU and flags | 10 | 631.3 | 284.0 | 211.6 | 77.8 | 4.1 | 9.91 |
| Integer block with memory and branch exits | 13 | 844.3 | 479.7 | 392.4 | 76.5 | 4.0 | 9.69 |

These are synthetic instruction workloads. The hardware Mission 1
numbers remain those from the interpreter checkpoint.

```fish
cargo test --locked --release --manifest-path runtime/Cargo.toml --features native-block-poc,d3d2-prototype native_block
cargo test --locked --release --manifest-path runtime/Cargo.toml --features native-block-poc,d3d2-prototype native_block_benchmark -- --ignored --nocapture --test-threads=1
```

The existing repository test suite uses the D3D2 prototype feature for
provider registration tests. The benchmark itself runs without game
files or a graphics context.

## Next implementation gate

Sample the hardware Mission 1 instruction mix and exit frequency
before expanding opcode coverage. Prototype bounded executable page
generation guards and audit all memory writes and permission changes,
including provider writes, mapped modules and paging aliases. Measure
generation checks and exact guest scheduler budgets against the current
byte-by-byte guard. Progress to checked memory operands and direct
branches with side exits, then replay Mission 1 differentially before
considering broader x87 translation.

## Interactive follow-up

The Linux x86-64 experiment has since gained opt-in interactive entry
with primary PE page generations. It includes integer blocks with
conditional exits and a checked keyed-copy loop translation. The
table above remains the original synthetic test-harness measurement.
The follow-up measured 3.127 Mission 1 updates/s with page-cached
fetch and 2.912 updates/s over 24 updates with the final native tier.
The final tier covered 21.3% of retired instructions. See the
[historical discovery handoff](../../docs/archive/2027-01-01-pre-v3/runtime--discovery--SHADOW_HANDOFF.md) for the A/B results,
correctness guards and launch commands.
