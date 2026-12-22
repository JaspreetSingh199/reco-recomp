# Recoil Runtime Texture Replacement R&D

Status: research only. No installer, package manager, or runtime replacement hook is being implemented in this workstream yet.

## Objective

When the recomp is playable, a user should be able to replace an existing game texture with an upscaled version **while the game is running**. The initial scope is texture replacement only.

This is not a retail texture-pack rebuilding project. Do not make the user rebuild `textureN.zbd` / `rtextureN.zbd` for the intended recomp workflow unless research shows the runtime cannot reasonably support an override layer.

## Desired runtime behavior

- The original retail assets remain immutable.
- The runtime resolves the original logical texture identity as it does today.
- An optional override source is checked for a replacement of that identity.
- If a valid override exists, decode/upload it using the recomp renderer's texture path.
- If no override exists or it fails validation, fall back to the original retail texture without breaking the game.
- Replacement should be possible while running: define whether this means reload on file change, an explicit in-game reload command, or a dev UI action. Research the least invasive reliable option.
- Keep the texture identity/material association stable; replacement changes pixel content and resolution, not which material references the texture.

## R&D questions to answer

1. Where does the retail asset pipeline map material/texture names to ZBD pack members and texture codes?
2. Which exact function/data structure becomes the stable logical texture key in the recomp renderer?
3. At what point are decoded pixels cached, uploaded, and referenced by materials?
4. Can a texture resource be replaced safely after upload? Which GPU resources, descriptors, dimensions, mip levels and material bindings need refresh?
5. What happens when the replacement has a different resolution? Check UV assumptions, sampler state, atlas/packed layout assumptions and any hard-coded dimensions.
6. Which source formats should the override accept first? Prefer a simple lossless format (PNG) for user-authored upscaled images, decoded to the renderer's canonical format.
7. How should alpha, color space, channel order, filtering and mipmap generation be handled?
8. How should the runtime detect updates while running without polling every frame? Consider explicit reload first, then file-watch support.
9. What is the deterministic fallback if an override is missing, malformed, too large, or incompatible?
10. How can a test prove the override was selected and actually changed rendered pixels?

## Proposed narrow architecture to investigate

```text
Retail ZBD / material references
          |
          v
Stable logical texture key
          |
          v
Texture resolver
     /           \
override found   no override
   |                |
   v                v
decode PNG       decode retail
   \                /
    v              v
 canonical renderer texture
          |
          v
 GPU upload / material binding
          |
          v
 in-game render
```

Keep the override resolver separate from archive parsing and GPU upload. It should answer only: "Is there a valid replacement for this logical texture key?" The existing asset pipeline remains responsible for original retail decoding; the renderer remains responsible for GPU resource lifetime.

## Upscaled image constraints

- Preserve logical texture identity and material mapping.
- Preserve aspect ratio unless research proves the texture is an atlas or fixed-layout resource with a different rule.
- Preserve alpha/transparency semantics and color-space behavior.
- Do not assume all original textures share one encoding. Existing research found multiple retail encodings, including RGB565, RGB565+alpha, palette-indexed RGB565 and L8+alpha.
- Prefer PNG as the initial editable override source; retain original files and metadata for revert.
- Use high-quality upscaling appropriate to the asset: pixel art/UI/masks should not automatically use the same filter as photographic/diffuse textures.
- Treat resolution increases as a renderer capability question, not a retail ZBD format constraint. Confirm max dimensions, VRAM use, mipmaps and texture-coordinate behavior.
- Avoid changing filtering or material parameters as part of a texture-only replacement unless needed to preserve the original visual intent.

## Runtime reload semantics

Research two stages separately:

**Stage A — startup override:** resolve override files when the game loads textures. This is the minimum viable proof and avoids GPU lifetime hazards.

**Stage B — live replacement:** while the game is running, explicitly reload a selected texture or reload overrides. The implementation must safely replace GPU resources and update all references, or use stable indirection/handles so materials see the new resource. Do not destroy a texture still referenced by an in-flight frame; use the renderer's existing deferred destruction/fence mechanism.

File watching is optional and should come after explicit reload works. Avoid per-frame filesystem polling.

## Research deliverables

- Trace document with actual source files/functions and data flow from ZBD member to material binding.
- Proposed logical texture key and override directory naming convention, grounded in existing identifiers.
- Renderer resource-lifetime analysis for replacing an uploaded texture.
- Small prototype/test plan proving an override changes rendered output.
- Compatibility matrix for alpha, format, dimensions, mipmaps and renderer backend.

## Out of scope

No general mod manager, package dependency graph, script/native plugin system, map/model/audio/animation replacement, retail ZBD pack rebuilding, executable patching, or public mod distribution platform in this R&D phase.
