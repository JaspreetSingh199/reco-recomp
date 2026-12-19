# Recoil Recomp

A modular development workspace for the Recoil recompilation project.

## Upstream

This repository is based on the public upstream project [`sp00nznet/recoil-recomp`](https://github.com/sp00nznet/recoil-recomp). The upstream source and history are to be imported and preserved as the baseline before runtime changes are made.

## Development direction

- Reproduce the upstream build before changing runtime behavior.
- Keep the existing legacy graphics path available while evaluating alternatives.
- Introduce a provider boundary for graphics backends; D7VK and DXVK integrations remain experimental until compatibility is demonstrated.
- Use Rust for new orchestration, configuration, package metadata, diagnostics, and mod-system components. Keep ABI-sensitive x86 COM boundaries explicit and narrowly scoped.
- Keep game assets, retail binaries, and generated lifted game code out of this repository unless their redistribution is explicitly licensed.

## Status

Repository bootstrap only. No backend replacement is considered integrated at this stage.
