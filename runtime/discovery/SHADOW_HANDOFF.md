# Recoil discovery shadow implementation handoff

Date: 2026-12-25
Repository: JaspreetSingh199/reco-recomp
Working branch: work/discovery-shadow
Base: runtime/v0-bootstrap (branch was created from this ref)

## Isolation guarantee

The production `runtime/src/dispatch.rs` is unchanged. The experimental full copy is
`runtime/src/dispatch_discovery.rs`. It is intentionally not declared as a module
in `runtime/src/main.rs` or any other production module, so it cannot change the
retail executable yet.

## Implemented in the shadow copy

1. `KERNEL32!GetTickCount`
   - Added `InternalProvider::KernelGetTickCount`.
   - Registered as zero-argument stdcall at synthetic guest address `0x7ffe_0f38`.
   - Uses the existing `CrtState.time_origin` monotonic clock, matching the
     existing `WINMM!timeGetTime` clock source.
   - Added a regression test for registration, ABI, return type and monotonicity.

2. `USER32!MessageBoxExA`
   - Added `InternalProvider::UserMessageBoxExA`.
   - Registered as five-argument stdcall at `0x7ffe_0430`.
   - Shares the existing guest-string logging/neutral IDOK behaviour with
     `MessageBoxA`; the fifth `dwLanguageId` argument is accepted by the
     declared ABI and does not change the dialog result.
   - Added a regression test for exact five-argument stdcall registration.

3. The existing provider-registry disjoint-address test remains in the shadow
   copy and includes both new addresses through the registration functions.

## Important limitations / validation status

- The shadow file has not been added to the runtime module graph. It is a source
  workspace copy, not an executable change.
- The copied file has not been run through rustfmt, compiled, or tested. The
  tests are authored but not validated.
- The zero-argument GetTickCount test checks monotonicity, not deterministic
  fixed values. The clock naturally advances with elapsed runtime time.
- MessageBoxExA currently uses the same noninteractive diagnostic behaviour as
  MessageBoxA. It logs the text/caption and returns IDOK (1); it does not display
  a host dialog. The fifth argument is accepted but unused.
- The shadow discovery bypass remains a separate concern in `cpu.rs`; this
  copy does not silently alter CPU execution or production module wiring.

## Validation plan

From the shadow branch, after reviewing the file:

1. Run `cargo fmt --manifest-path runtime/Cargo.toml -- --check`.
2. Compile the shadow module in an isolated test target or temporary harness.
   Do not add it to the production runtime module graph just to validate it.
3. Run the two focused provider tests and the provider-address disjointness test.
4. Review the diff against production `dispatch.rs`.
5. Only then decide whether to port the changes into production dispatch.

## Retail discovery follow-up

After an explicitly reviewed integration, run the existing retail experiment with
`RECOIL_DISCOVERY_MODE=1`. Keep the unresolved-import inventory separate from
provider-registration failures. A discovery stub returning zero is synthetic
and must not be treated as a successful API implementation.

## Branch safety

- Never touch `main`.
- Keep this work on `work/discovery-shadow` until explicit integration.
- Preserve user changes; no reset, rebase, or force push.
- No CI before 2027-01-01.
- Commit messages end with `[skip ci]`.
