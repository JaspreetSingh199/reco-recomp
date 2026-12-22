# Recoil Upscaled Texture Replacement — Initial Scope

Status: first modding milestone specification. No installer or runtime texture override is implemented yet.

## Goal

The first user-facing mod feature is deliberately narrow:

**Let a player replace existing Recoil textures with higher-resolution versions, and see those replacements in-game.**

Do not build a general mod platform first. No map/world editing, model replacement, animation, audio, scripts, native plugins, executable patches, dependency manager, or broad load-order UI in this milestone.

## User workflow

1. Start from a user-owned retail Recoil installation and identify the texture pack actually selected by the active renderer.
2. Extract/convert the chosen source texture using the existing Recoil/zStudio tooling where possible.
3. Upscale and edit the texture while preserving its original logical identity, dimensions metadata, alpha/transparency semantics and intended material association.
4. Rebuild the correct retail-compatible texture archive using the matching tool/version.
5. Install the replacement into a separate disposable game profile, never over the original game.
6. Launch through the runtime and log the exact texture pack path selected.
7. Confirm the upscaled texture is visibly rendered in-game.
8. Restore the original profile cleanly by disabling/removing the replacement.

## First package format

Keep the initial package minimal:
- one manifest identifying the target retail release;
- one or more replacement texture assets, each mapped to an existing logical texture identity;
- the compiled replacement texture pack(s) required by the selected renderer;
- SHA-256 hashes for every packaged file.

For the first proof, prefer a complete rebuilt texture pack over runtime member-level injection. This follows the already-demonstrated whole-ZBD replacement model and avoids inventing a new archive hook before the retail loader is understood.

## Upscaling constraints

- Preserve alpha/transparency and color-space behavior; do not flatten transparent textures.
- Preserve texture identity and material/name mapping.
- Preserve aspect ratio and avoid changing UV assumptions.
- Keep original and upscaled source files separately so the user can revert or regenerate.
- Avoid assuming every texture uses the same pixel format. Recoil packs include multiple encodings and alpha layouts; use format-aware conversion.
- Verify the pack selected by the target renderer. Replacing an inactive `textureN.zbd`/ `rtextureN.zbd` is not a successful test.
- Resolution increases should be explicit and bounded; report source and output dimensions.
- Do not silently resample UI assets or tiny masks with the same filter used for diffuse artwork. Use per-asset review.

## Retail vs recomp output

The initial goal is **retail-compatible upscaled replacement packs**. Recomp-only high-resolution GPU assets are a later optimization, not a requirement for the first milestone. Do not create a parallel modern texture format until the renderer has a stable asset/capability contract.

## Acceptance test

The first milestone is complete only when:
- a user-created upscaled replacement is packaged;
- its target and payload hashes validate;
- it is staged into a separate profile;
- runtime diagnostics prove the game opened the intended replacement pack;
- a screenshot/frame proves the replacement texture appears in-game;
- disabling the mod restores the unmodified base texture.

## Explicitly deferred

All other content types and general mod-platform features are deferred. Keep the manifest extensible, but do not implement abstractions that are not needed for this texture-only workflow.

