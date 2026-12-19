# Rust workspace

This workspace starts the modular graphics control plane. It is not a replacement
for the x86 C host and does not yet load D7VK or DXVK.

Run:

```sh
cd rust
cargo test --workspace
cargo run -p recoil-graphics-cli -- status
cargo run -p recoil-graphics-cli -- d7vk
```

The D7VK request intentionally returns an explicit not-integrated error. The
default remains the upstream pcrecomp provider.

The next native milestone is a 32-bit Windows adapter with tested COM vtables,
`extern "system"` calling convention, HRESULT handling, reference counting,
surface ownership and thread-affinity rules. Only then should the Rust control
plane load a provider.
