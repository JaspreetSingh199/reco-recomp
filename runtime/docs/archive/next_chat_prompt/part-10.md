### P0 batch 47 — ammunition font follows committed weapon-panel layout
- [x] Comparative verification in the supplied retail executable: weapon initialization calls its embedded text object's virtual font setter at 0x00413fb7 (return 0x00413fbd); the setter's CreateFontA returns at 0x004babf9. At that call, fourteen arguments precede the saved parent ESI and outer return. The weapon text object is at parent+0xe0, vtable 0x004d3a88; the existing verified layout setter publishes its text RECT with original height 12 or the rounded DPI height.
- [x] The existing GDI provider now selects font DPI from that exact committed rectangle for this caller, preserving original font dimensions if the transactional seven-image panel group falls back or if geometry is invalid. Other font callers, indirect font copies, and 100% remain unchanged. Source regression invokes registered CreateFontA for original, resized, invalid and unrelated layouts; existing measurement/copy tests retained.
- Weapon panel and ammunition: Done for the identified seven-state panel and its formatted count, including allocation rollback; render/gameplay validation still required. Unidentified CPU HUD and bitmap text paths remain separately Partial. No new retail code or data distributed.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state image group, DPI and OOM fallback |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Done | Validate formatted count and alignment for all weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Partial | Remaining font/parser/layout coverage |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Exact reset writeback integrated; arbitrary rasterized Z sync outstanding |

5 Done, 10 Partial, 1 Pending. No compilation, regression execution, CI or gameplay performed.
Fish: `cargo test --manifest-path runtime/Cargo.toml weapon_font_follows_committed_panel_geometry`; `cargo test --manifest-path runtime/Cargo.toml retail_text_font_scale_keeps_measurement_and_font_copy_consistent`; `env RECOIL_UI_SCALE=200 RECOIL_HUD_WIDEN=1 RECOIL_UI_TRACE=1 RECOIL_HUD_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 48 — bitmap-font space advance tied to atlas resize
- [x] Verified the supplied executable's font record initializer and parser call at 0x0046f0ab / 0x0046f0c7. The original parser at 0x0046f130 derives its space advance as floor(atlas_width / 95) - 1. Applying this formula after increasing the atlas size scales the one-pixel subtraction incorrectly (e.g. width 190 at 200%: original space 1 becomes 3 instead of 2).
- [x] Existing native atlas thunk computes the original advance and rounds it once at effective DPI; only a successfully published replacement returns that advance. A guarded call-site wrapper passes the value in the caller's own font record, and the parser wrapper retains the original parser's result/count/glyph rectangles, correcting the space field only when all 95 entries parse. Failure/OOM leaves retail spacing intact. No global mutable scratch, changes to the interpreter or resource layout, or additional framebuffer copies. Original 100% bypass preserved; reticles do not use the parser wrapper.
- [x] Regression source invokes actual generated x86 loader and parser wrappers with a synthetic atlas: OOM, original width, 200% space advance, partial parse failure; preflight test verifies malformed parser signature leaves all loader call sites untouched. Existing packed-color/blank-column and GDI measurement tests remain.
- Bitmap text: Done for identified native bitmap-atlas and measured GDI text paths, including space metrics and fallback. Unidentified CPU drawing, custom container sizing and interactive geometry remain separate Partial tasks; real font assets and fractional DPI glyph appearance still require local validation.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Partial | Coordinated parent/text/gauge resize and dynamic fill |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate known atlas/GDI text paths, space and glyph spacing at fractional DPI |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

6 Done, 9 Partial, 1 Pending. Source implementation only; no compilation, regression execution, CI or gameplay performed. No retail assets distributed.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_space_advance_follows_successful_atlas_resize`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader_checks_all_reticle_sites_before_patching`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load`. Compare opt-in scale 100, 150 and 200 in the menu/briefing/HUD with the same original installed game.

### P0 batch 49 — SHIELD background, label and live fill share one DPI transaction
- [x] Verified the owner-supplied retail initializer 0x0040eb00 (SHIELD config selected at 0x00410b69): owned parent at +0x1c, text at +0xd8, four-vertex gauge at +0x37c. Parent bind 0x413d30 receives screen deltas relative to 640x480; child binds 0x413990/0x413c10 use local offsets, and gauge stores its measured height/width at +0x138/+0x13c. The live update 0x411f10 clamps the fraction, multiplies by the stored height, and adjusts two vertices against the existing bottom. No simulation or value/threshold changes.
- [x] Opt-in native bootstrap verifies the full initializer fingerprint before modifying its three call sites. The parent wrapper preflights ownership, object types and child configuration extents; reuses the existing indexed/packed owned-image resize; preserves right/bottom anchor displacement and initial text font on allocation/format failure. Only after replacement publication does it reposition the parent and recreate its original font through the existing GDI provider at effective DPI. The initializer's private, otherwise unused-until-gauge-output stack local carries the committed DPI to the two child binders. They construct temporary local config fields (original text pointer retained, inclusive rectangle endpoints transformed through exclusive edges), then call the original layout routines, including their dynamic gauge extent writes. No permanent config mutation, global scratch, retail-image redistribution or per-frame work.
- [x] Regression source exercises the actual parent and both child wrappers via synthetic original binder/allocator/font stubs: allocation fallback, invalid gauge preflight, right/bottom displacement, font gated by commit, 100/150/200% local coordinates and inclusive bounds, unchanged input data. Existing GDI provider regression covers original-scale early SHIELD font as well.
- Health/shield: implementation Done for the verified SHIELD panel and live fill/label; real asset headers, 100/150/200% placement and depletion/recharge must still be validated. Other semantic HUD objects and CPU-only widgets remain Partial. No P1/P2 changes.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Other semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | Retail custom container transforms |
| Mission briefing | Partial | Retail briefing container transform |
| Hitboxes | Partial | Custom retail hitboxes matching object geometry |
| Signal Lost | Pending | Identify actual effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation/regression execution/gameplay deferred, no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu shield_ -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml weapon_font_follows_committed_panel_geometry`; `env RECOIL_UI_SCALE=200 RECOIL_HUD_TRACE=1 RECOIL_UI_TRACE=1 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080`.

### P0 batch 50 — shared custom-screen vertical origin and TARGET markers
- [x] Verified TARGET's five independently owned image loads at 0x00410b8a..0x00410bca. Reuse the existing guarded native image resize before binding; target-arrow/marker placement reads selected image width/height after binding (0x00412117..0x00412274 and 0x004123cd..0x00412429), including edge bounds. No per-frame transforms or replacement pixels; individual resize failure retains original measured dimensions. Extend atomic loader-site preflight and regression to all five sites.
- [x] Shared custom-screen constructor 0x004b9540 selects vertical origin -40/0/60/144 for retail 400/480/600/768 heights. Extended mode 7 previously retained 144 at every height. Derive the same 480-high centering formula from actual render height and change only the verified mode-7 immediate at 0x004b96cc; leave 800x600, 1024x768 and unmodified retail startup untouched. Main menus and briefing (0x00403a92) use this constructor/loader; common image, button and text positioning (0x004b9bf2, 0x004b9cbf, 0x004b9dfa, 0x004ba165) reads the shared offset, so this introduces no separate mouse coordinate transform. Regression covers original/extended modes, exact instruction neighbors and signature rejection.
- Custom menus, briefing and hitboxes remain Partial: a shared vertical-origin correction is not full DPI scaling. Need ownership-aware image/state resizing, horizontal/aspect layout and measured text/hitbox checks for actual controls. HUD anchoring/CPU HUD remain Partial (additional gameplay widgets and CPU-painted paths). No game resources distributed.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects; five TARGET marker sizes now use measured placement |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | Vertical origin corrected; DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Vertical origin corrected; background and text geometry outstanding |
| Hitboxes | Partial | Shared origin corrected; complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | Filtered alpha+key and effect-specific behavior |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu ui_image_loader_checks_all_reticle_sites_before_patching -- --test-threads=1`; compare main menu, briefing and target markers at 1024x768, 1920x1080 with 100/150/200% DPI using original installed game.

### P0 batch 51 — filtered ARGB1555 key coverage and material alpha
- [x] Remove the linear/mixed filter rejection for verified packed ARGB1555 only. Immutable snapshot stays identical (exact key=0, non-key zero alpha=1, non-key full alpha=255). Nearest retains single-texture decode. Filtered draw mode 3 derives RGBA coverage/premultiplied RGB and one GL_ALPHA plane from that snapshot on GPU-cache upload. Both use identical filtering/address modes; zero coverage discards, RGB is normalized by coverage to avoid key-color fringes, and separately filtered native alpha (including zero key coverage) drives blend and alpha test. Non-key alpha-zero does not become key discard.
- [x] Cache tracks both GL objects and combined bytes; encoding changes for the same snapshot invalidate the GPU representation, both planes share eviction and transient cleanup, allocation failure returns without guest writeback. Ordinary RGB/nearest paths have no new texture allocation/upload or extra framebuffer copy. Actual performance not measured.
- [x] Regression source covers immutable submission/cache reuse through mixed-filter transition and key disable, filtered material alpha, edge coverage, key discard/depth, alpha-test rejection, sampler-state changes and switching one cached ID back to nearest. No execution yet.
- Transparency remains Partial: other alpha+key formats conservatively unsupported and Signal Lost remains unlocated. No change to software, interpreter, or unrelated P1/P2 behavior.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | ARGB1555 nearest and filtered integrated; other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Arbitrary rasterized Z sync outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_argb1555_keeps_native_alpha_distinct_across_filter_changes`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_argb1555_ -- --test-threads=1`; compare hardware keyed HUD and software at original and extended resolutions.

### P0 batch 52 — ordinary viewport draws import existing nonuniform guest Z
- [x] EndScene previously classified a nonuniform attached Z surface, but populated the sample array only for explicit preservation or mixed viewports. An ordinary single-viewport scene without a depth clear silently seeded default max Z instead. Always request exact samples when importing existing depth; matching uniform surfaces still use the scalar fast path. A leading ordered depth reset covering the transfer region bypasses the import entirely. Mixed viewport preservation rejects unsupported/busy depth instead of implicitly clearing gaps. Existing unclassified legacy fallback remains unchanged for ordinary scenes without explicit preservation.
- [x] GPU regression source exercises checkerboard attached depth through the actual ordinary EndScene path with no explicit clear or special preservation flag; occluded pixels retain blue while passing pixels become red. Existing partial/initial-clear, orientation and abort tests retained. Exact arbitrary rasterized Z export/shared GPU-to-guest depth is still outstanding, as is retail rear-view sequencing; do not claim either complete.
- Nonuniform import may cost more than the incorrect reset, while ordinary uniform/explicit full-clear paths retain the existing fast paths. Benchmark locally.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | ARGB1555 nearest/filtered integrated; other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Ordinary/explicit guest-Z import integrated; arbitrary rasterized Z export outstanding |

7 Done, 8 Partial, 1 Pending. Compilation, regression execution and gameplay deferred; no CI.
Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test ordinary_single_viewport_imports_existing_nonuniform_guest_depth -- --test-threads=1`.

### P0 batch 53 — preserve provably cleared Z outside later viewport writes
- [x] Extend exact depth-clear writeback to retain parts of earlier clear rectangles outside later depth-writing clips. Reverse ordered traversal tracks a conservative bounding union of later write clips and subtracts it into at most four disjoint strips per clear. A full-viewport write still terminates the scan immediately; no per-pixel raster prediction, new GPU copy or depth readback. Overlapping unknown rasterized depths remain untouched, including target padding. This is useful for disjoint gameplay/rear-view viewport sequences but is not a substitute for actual rasterized depth export.
- [x] Source regression checks a full reset followed by a central depth-writing viewport, all four surviving strips, untouched unknown Z and padding, disjoint and fully covered clips. Existing suffix/initial/deferred clear regressions remain. Not compiled/executed.

P0 status unchanged (validation deferred): 7 Done, 8 Partial, 1 Pending.
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Partial | Other alpha+key formats/effect-specific verification |
| Depth and occlusion | Partial | Known reset regions and guest-Z import integrated; arbitrary rasterized Z export outstanding |

Fish: `cargo test --manifest-path runtime/Cargo.toml depth_clear_writeback_`. No compilation, CI, gameplay, P1/P2 or retail asset changes.

### P0 batch 54 — exact color-key and alpha planes for remaining supported masked RGB textures
- [x] Extend the filtered ARGB1555 two-plane shader to other already-supported masked RGB 16/24/32-bit alpha formats, for nearest and linear/mixed filters. Compare the whole original packed key before expansion, preserving native alpha including 0 and 1 separately from key coverage; validate contiguous nonoverlapping masks, pitch, dimensions, lifetime and source key range. Store coverage RGBA plus the material-alpha plane in an immutable cached snapshot (5 bytes/texel, accounted in scene/decoded/upload budgets). Mode 4 uploads both planes directly from that snapshot; no intermediate conversion allocation in C. RGB565, indexed keys, unkeyed RGB and the packed ARGB1555 fast paths remain unchanged.
- [x] Source regressions cover full packed key identity including alpha, 32-bit alpha 0/1/2, 16-bit ARGB4444, guest padding, invalid key, filter changes, immutable cache reuse and GPU alpha precision, key discard/depth and filtered blending. No tests executed.
- Transparency: Done for the identified supported-format DirectDraw/D3D2 color-key/alpha provider implementation (including nearest and filtered packed-alpha draws). Actual retail appearance/fidelity and performance still require validation. Unknown effect-specific Signal Lost behavior remains its own Pending task. No claims about unimplemented texture formats, gameplay bugs or unsupported assets.

Updated P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Validate original topstrip/iconback opt-in composition |
| Weapon panel | Done | Validate seven-state group and fallback |
| Health/shield | Done | Validate SHIELD original assets, scale, depletion/recharge and fallback |
| Ammunition | Done | Validate count alignment and weapon states |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and arbitrary rasterized Z sharing |
| CPU HUD | Partial | Retail CPU-painted object coverage |
| Bitmap text | Done | Validate atlas/GDI paths and fractional spacing |
| Custom menus | Partial | DPI/image states/horizontal layout outstanding |
| Mission briefing | Partial | Background and text geometry outstanding |
| Hitboxes | Partial | Complete custom-control geometry verification |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Validate supported-format key/alpha, shader/cache and retail HUD; unknown effect-specific Signal Lost tracked separately |
| Depth and occlusion | Partial | Known reset regions and guest-Z import integrated; arbitrary rasterized Z export outstanding |

8 Done, 7 Partial, 1 Pending (50% implementation completion). No compilation, regression execution, gameplay, CI, P1/P2 or retail asset changes.
Fish: `cargo test --manifest-path runtime/Cargo.toml keyed_masked_alpha_formats_keep_all_alpha_values_and_exact_keys`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test keyed_masked_alpha_planes_shader -- --test-threads=1`.

### P0 batch 55 — conditional exact 16-bit rasterized depth export
- [x] The existing GLES2 target now detects a non-multisampled, actual 16-bit depth buffer and the whole-token GL_NV_read_depth extension. Only supported targets with a matching guest Z16 attachment and a depth-writing draw request rasterized depth readback, scoped to the scene transfer rectangle. No config/profile changes or additional readback on unsupported targets, clear-only scenes or targets without compatible attached Z.
- [x] EndScene validates guest backing and color/Z non-aliasing, imports existing Z as before, and publishes the bottom-up exact u16 samples in guest row order only after successful GPU/color readback. Preserve pitch padding and pixels outside the clip; odd widths use pack alignment 1 only during the depth read. A driver that rejects the optional depth read disables that capability and falls back to the existing provably-known clear-region writeback; uninitialized samples are never published.
- [x] Regression source verifies odd-width subrectangle orientation, untouched padding/outside pixels, rejection without mutation on malformed sample count, and cross-scene occlusion using actual rasterized Z on capable EGL targets (explicit capability skip otherwise). Compilation and execution deferred.
- Remaining: portable arbitrary Z export on targets without an exact readable Z16 buffer, verified retail rear-view sequencing, and FPS measurement on capable drivers. The optional depth transfer and later nonuniform import can add cost; no claim of measured performance or universal depth support.

P0 implementation status (validation separately deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Background and text geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Exact Z16 export integrated on compatible targets; portable fallback still only known clears |

8 Done, 7 Partial, 1 Pending (50%). Fish validation: `cargo test --manifest-path runtime/Cargo.toml raster_depth16_readback_preserves_outside_and_padding`; `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test raster_depth16_readback_preserves_occlusion_across_scenes_when_supported -- --nocapture --test-threads=1`. Benchmark uncapped hardware at original and extended resolutions. Keep user-supplied legitimate installation; no retail assets, no CI, no P1/P2.

### P0 batch 56 — paired mission briefing WORDWRAP and font DPI
- [x] Verified in the user-supplied retail executable: the shared explicit binder at 0x004ba0e0 reads WORDWRAP, builds a local zero-origin RECT, calls virtual +0x6c (0x0040bec0 for text) and creates the font through 0x004babb0. The briefing's MISSION_NAME, OBJECTIVE_SUMMARY and OBJECTIVE_DESC return sites are 0x00403abd/0x00403ad1/0x00403ae5; their plain-text vtable is 0x004d3a88. The later text measurement/raster routine consumes the object's WORDWRAP RECT.
- [x] At the existing CreateFontA provider, pair the opt-in DPI increase with the verified wrap extent for those three wrapped controls only. Check the exact outer/binder return chain, saved and explicit object identity, vtable, wrap flag, original local RECT, and actual primary/display dimensions; round both extents once and keep the retail origin. If the larger rectangle cannot fit or the layout cannot be established, retain the original font instead. Already scaled extents are not multiplied again. Unwrapped/unrelated controls, indirect font copies, 100% and other font paths retain their existing policy.
- [x] Integrated provider regression source covers fractional DPI rounding, matching font and wrap, unchanged origin, repeat calls, off-screen fallback, 100%, and unrelated binders. No compilation or regression execution.
- Remaining: complete briefing background/locator layout, text/control overlap and hitbox checks with actual configuration/retail gameplay; this narrow implementation does not establish all custom-screen DPI geometry.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Verified title/summary/description wrapped typography integrated; whole-screen geometry/background and overlap checks outstanding |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Portable arbitrary rasterized Z |

8 Done, 7 Partial, 1 Pending (50%). Fish validation: `cargo test --manifest-path runtime/Cargo.toml briefing_wordwrap_and_font_scale_together_at_verified_binder`; compare briefing at 100% and 150%/200% with original and extended resolutions, including long objective text and navigation. No P1/P2, CI, retail executable or asset distribution.

### P0 batch 57 — retain cleared Z between disjoint later viewport draws
- [x] On the portable known-clear writeback path, track up to eight distinct, non-contained later depth-writing clips and subtract their actual rectangles instead of their enclosing bounding box. This retains exactly known cleared gaps between separate viewports while never publishing unknown rasterized pixels. A single full-viewport write still exits the reverse scan immediately; the tracker uses a fixed stack array, and only multiple clips require temporary fragment vectors. Cap fragments at 64 and collapse excessive clip complexity to the previous conservative bounding-box behavior.
- [x] Regression source covers a full clear followed by two disjoint depth-writing views, exact gap publication, preserved unknown samples and padding, and conservative bounded fallback after too many clips. Existing partial/ordered clear and exact-Z16 tests retained. Not compiled/executed.
- No new GPU transfer/readback or changes to software rendering. Arbitrary portable Z export and retail rear-view lifecycle still outstanding; depth and occlusion remains Partial.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Wrapped typography integrated; full background/control geometry outstanding |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Pending | Identify effect-specific failure |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Portable arbitrary rasterized Z |

8 Done, 7 Partial, 1 Pending (50%). Fish validation: `cargo test --manifest-path runtime/Cargo.toml depth_clear_writeback_`; run prior Z16 and briefing regression commands. No compilation, regression execution, gameplay, CI, P1/P2 or retail asset changes.

### P0 batch 58 — map Signal Lost to the briefing text and correct message buffer allocation
- [x] Comparative evidence: supplied reference's message-name table maps MSG_SIGNAL_LOST to integer 0x110. In the owner retail executable, the briefing loop at 0x00404280 calls the normal message lookup at 0x004a5bf0 with that ID (0x00404366), sets the embedded text at +0xb394 and makes it visible. This is the TRANSMISSION_HALTED control constructed by 0x004ba740 and bound at 0x00403b1c (return 0x00403b21); it is not an assumed special D3D shader. The original lookup passes 256 as nSize with FORMAT_MESSAGE_FROM_HMODULE|FORMAT_MESSAGE_ALLOCATE_BUFFER.
- [x] Extend the verified paired wrap/font DPI path to that specific plain-text control. Correct the existing module FormatMessageA allocate-buffer route to honor nSize as the minimum allocated character count as well as the actual message plus terminator, validate the output address, and release the allocation if its publication fails. Use only the installed game's resources; no hardcoded replacement message or bundled resources.
- [x] Regression source extends the actual font provider test to the Signal Lost binder and checks synthetic allocated message terminator, allocation size and invalid output nonallocation.
- Signal Lost advances Pending -> Partial: identified retail text/lifecycle and integrated relevant provider/UI fixes. Actual reason for the reported visual defect still needs a live transmission-completion comparison, including message-resource loading, text visibility, background/image state and color/depth composition. Do not equate the identified text control with a proven fix for the entire effect.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle and portable shared Z |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Wrapped text integrated; full background/control geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Partial | Text lookup/binder mapped and DPI/buffer fix integrated; visual effect not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Portable arbitrary rasterized Z |

8 Done, 8 Partial, 0 Pending (50% implementation-complete). Fish: `cargo test --manifest-path runtime/Cargo.toml briefing_wordwrap_and_font_scale_together_at_verified_binder`; `cargo test --manifest-path runtime/Cargo.toml format_message_allocated_buffer_honors_retail_minimum_and_terminator`; verify briefing at completion/skip with owner-installed localized message resources. Compilation, regression execution and gameplay remain deferred. No CI, Codex, main, P1/P2 or bundled retail assets.

### P0 batch 59 — exact Z16 export through optional GLES2 depth textures
- [x] Extend batch 55's exact depth readback with a driver-independent (non-NV-specific) path using the standard GL_OES_depth_texture extension. Prefer existing direct NV_read_depth; otherwise lazily create a color RGBA8 + depth texture FBO for scenes that already request arbitrary guest Z16 export. Check FBO completeness, actual depth and color channel bits, nonmultisampled buffers, fragment highp precision, and seven exact clear/sample/byte-pack probes before using the alternate target. See Khronos OES_depth_texture specification (https://registry.khronos.org/OpenGL/extensions/OES/OES_depth_texture.txt).
- [x] Read scene color before packing depth into two 8-bit channels on the existing pbuffer; source texture is detached from the active framebuffer. Pack only the scene clip with nearest sampling, dithering/blending/depth disabled, restore normal bindings/state for next scene, keep reusable CPU scratch, decode exact bottom-up Z16 into batch 55's existing guest writeback. No extra FBO/readback for scenes without matching attached guest depth and depth-writing geometry. Optional setup/readback failures disable the path and retain known-clear fallback, never publish uninitialized samples.
- [x] Added GPU regression source for exact nonuniform seed values including 0/1/255/256/32769/65534, odd-width subrectangle orientation, independent color readback and switching back to ordinary rendering. Run with `RECOIL_D3D2_DEPTH_PACK=1` to select the texture path (capability skip if unsupported); `=0` disables packed fallback for comparison. Existing cross-scene occlusion test exercises the same exporter.
- Remaining: unsupported GLES2 implementations without exact readable/sampleable depth16 still only export known clear regions; no portable guarantee on every driver. Benchmark on owner hardware, check FPS and rear-view lifecycle. Existing interpretation/software path untouched. This is an integrated extension-based portable subset, not universal support.

P0 status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Full background/control geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Exact export on NV/OES-capable targets; unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50%). Fish validation (deferred): `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; repeat without flag and benchmark with `RECOIL_D3D2_DEPTH_PACK=0`. No compilation, regression execution, gameplay or CI run. No retail assets distributed; require legitimate owner-provided installation.


### P0 batch 60 — clipped CPU text staging
- [x] Window-DC DrawTextA now stages only the visible intersection of its clipping rectangle with the primary surface. Word wrapping, alignment and line origins still derive from the original bounds; memory DCs, full-surface clipping and DT_NOCLIP keep their existing bulk paths.
- [x] Share existing packed pixel decoding/encoding with GetDC/ReleaseDC. Read only clipped packed rows, retain exact unchanged pixels and padding, and write only rows with changed color. No conversion of the rest of the frame for ordinary clipped labels. Empty/off-screen rectangles return layout height without framebuffer access.
- [x] Regression source compares clipped right-aligned text at the bottom/right of a padded 32-bit primary against the bitmap DC raster, verifies untouched pixels/padding and off-screen text. Existing RGB565, paletted, masks, wrap and accelerator tests retained. No tests compiled or executed.
- CPU HUD remains Partial: this integrates a safe CPU text composition/performance improvement, not proof of all CPU-painted retail objects or custom-screen geometry. Existing layout policies, software renderer, native/interpreter separation and original resolutions retained.

P0 implementation status (validation deferred): 8 Done (widescreen backgrounds, weapon panel, health/shield, ammunition, timer, reticle, bitmap text, transparency); 8 Partial (HUD semantic anchoring, rear-view camera, CPU HUD, custom menus, mission briefing, hitboxes, Signal Lost, depth/occlusion); 0 Pending, 50% implementation-complete. Remaining dependencies as in batch 59.
Deferred Fish regression: `cargo test --manifest-path runtime/Cargo.toml draw_text_`; `cargo test --manifest-path runtime/Cargo.toml draw_text_window_region_matches_bitmap_and_preserves_packed_padding`; repeat batch 59 exact depth regressions and compare CPU HUD/briefing at original and extended modes. No compilation, CI, gameplay, P1/P2 or retail asset distribution.


### P0 batch 61 — bulk Z16 texture seed on exact portable path
- [x] On the batch 59 OES-depth-texture target only, check exact ushort subimage import with the same seven value probes as export. On capable drivers, replace per-pixel point submission with one tightly packed depth texture subimage upload, flipping guest top-down rows into GL bottom-up order and copying only the active clip. Reuse the depth-pack scratch allocation; restore unpack alignment and FBO/texture bindings.
- [x] Optional upload failure disables only the upload optimization. Restore the scene FBO, reset the affected depth clip (not color), then run the existing point seed. Probe failure retains point import with exact export. RECOIL_D3D2_DEPTH_UPLOAD=0 chooses the original point importer for comparison. The NV direct readback, no-export, uniform depth, and unsupported-driver paths retain existing behavior.
- [x] Extended exact-readback regression to a second nonuniform odd-width seed replacing earlier samples with max-depth values in both rows, checking scene color remains unchanged. Prior cross-scene occlusion regression remains applicable. Source/static review only; compilation, driver support and performance remain unverified.
- Depth/occlusion remains Partial: exact import/export integrated on capable drivers, known-clear fallback on unsupported drivers; retail rear-view/Signal Lost sequencing and performance require future owner validation.

P0 implementation status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects; clipped text staging integrated |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | DPI/image states/horizontal layout |
| Mission briefing | Partial | Full background/control geometry |
| Hitboxes | Partial | Matching custom-control geometry |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50% implementation-complete). Deferred Fish: `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; repeat with `RECOIL_D3D2_DEPTH_UPLOAD=0` and compare original point seed; run batch 60 text tests. Benchmark with/without optional depth export/seed on owner hardware. No builds, CI, P1/P2, retail assets or ownership changes.


### P0 batch 62 — shared horizontal custom-screen origin
- [x] Verified owner executable stores both custom-screen origins at 0x004b96c6 (object+0xa944=0, +0xa948=144 in selector 7). Graphic binder 0x004b9bf2, animated button binder 0x004b9cbf, generic text binder 0x004b9dfa, explicit briefing binder 0x004ba165 and nested-control setup 0x004b5a25 use the same two fields. The button binder adds the origin before its virtual position call, not after draw submission.
- [x] Extend the existing extended-resolution-only origin hook with a guarded 16-byte instruction signature and small no-register/no-flags store thunk. Keep the prior y=(height-480)/2 and add x=(width-1024)/2 relative to selector 7's original 1024-wide canvas. This is a layout policy preserving relative reference-mode positions, not independently scaling artwork or inventing a new control rectangle. Keep original selectors untouched. All listed object position consumers receive the same translation.
- [x] Extended existing native regression to check both origin stores, untouched original modes and bytes outside the patch, signature mismatch atomicity, and execute the actual patched site against a synthetic object with neighboring sentinels.
- Custom menus, mission briefing and hitboxes remain Partial: shared origin alignment is integrated; animated state ownership/size, DPI-dependent image and text geometry, full-screen background coverage, independently positioned controls and actual pointer hit testing still need evidence/retail comparison. No claim of complete custom-screen scaling. The new horizontal centering policy needs gameplay validation at extended aspect ratios.

P0 status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | Shared origin XY integrated; DPI/image state/layout coverage |
| Mission briefing | Partial | Shared origin XY and paired text integrated; full background/control layout |
| Hitboxes | Partial | Shared origin before button positioning; other scaled bounds and pointer comparison |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50%). Fish regression: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --nocapture`; run batch 56/58 briefing, batch 60 CPU text, batch 59/61 depth tests when hardware is available. Visual checklist: compare original 800x600 / 1024x768 against 1280x720 / 1920x1080, verify full backgrounds and click each displayed custom menu/briefing control, including nested controls. Defer build, tests and gameplay; no CI, main, P1/P2, bundled game files or ownership bypass.


### P0 batch 63 — correct custom-screen anchor policy and isolate depth packing state
- [x] **Supersedes batch 62's horizontal translation.** Rechecked supplied reRECOIL changelog (Pasted text 20261228-192332, resolution/menu entry): menus at new resolutions explicitly retain left alignment and vertical centering. Owner selector-7 constructor already has x=0. Preserve that original store and the prior y=(height-480)/2 policy, verifying the full adjacent XY signature; modify only the original Y immediate. Remove batch 62's unnecessary horizontal thunk. Do not claim all controls scale or that a centered 1024-wide canvas is the desired design. The five verified shared-origin readers from batch 62 remain relevant for subsequent ownership-aware DPI work.
- [x] Updated native regression to require byte-for-byte preservation of the x-anchor store and original modes, exact y at extended modes, and no mutations on a signature mismatch in either store.
- [x] Preserve the normal GLES2 dithering state during optional Z16-to-color byte packing, including error paths and first-use precision probes. Exact depth pack still disables dithering only for its own pass. The existing depth seed/color/target-switch regression remains the relevant driver check.
- P0 custom menus, briefing, hitboxes and depth remain Partial; no status promotion. Current missing evidence: full owner-installed custom screen image/config and state geometry, semantic NANITE/SENSOR child placement and CPU draws, retail rear-view and Signal Lost lifecycle, and exact depth support/performance on actual drivers. No speculative changes to those unmapped parts.

P0 status (validation deferred):
| Task | Status | Remaining |
| --- | --- | --- |
| HUD semantic anchoring | Partial | Additional semantic objects |
| Widescreen backgrounds | Done | Retail validation |
| Weapon panel | Done | Retail validation |
| Health/shield | Done | Retail validation |
| Ammunition | Done | Retail validation |
| Timer | Done | Retail validation |
| Reticle | Done | Retail validation |
| Rear-view camera | Partial | Retail lifecycle |
| CPU HUD | Partial | Additional CPU-painted objects |
| Bitmap text | Done | Retail validation |
| Custom menus | Partial | Left anchor preserved; DPI/image state/layout coverage |
| Mission briefing | Partial | Shared vertical origin and paired text; full background/control layout |
| Hitboxes | Partial | Matching scaled custom-control bounds and pointer comparison |
| Signal Lost | Partial | Visual effect/lifecycle not established |
| Transparency | Done | Retail/provider validation |
| Depth and occlusion | Partial | Exact NV/OES path; unsupported-driver fallback and practical fidelity/performance |

8 Done, 8 Partial, 0 Pending (50%). Deferred Fish: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_screen_origin_matches_extended_render_height -- --nocapture`; `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; repeat with RECOIL_D3D2_DEPTH_UPLOAD=0 and compare color with default no-export. Prior CPU text, briefing and Signal Lost tests still required. No compilation, regression execution, gameplay, CI, P1/P2, bundled retail assets or ownership changes.


### P0 batch 64 — NANITE shared image and anchor
- Verified retail NANITE initializer 0x0040f2e0, call 0x00410331, root vtable 0x004ce870, three bitmap children at +0x3c/+0xf8/+0x1b4 (0x004d3428). First owns image; other two share its header. Root RECT is installed by 4b4190/4b41b0 and position from last child. Screen width delta is assigned at 40f957. 
- Integrated verified callsite hook: after original initialization preflight root/children, one owning image and two nonowning aliases, supported noncentered bitmap objects, measured coordinates and rect. Scale relative to actual horizontal center, preserve top anchor; resize one existing packed image, publish all positions and root rect only if allocation commits. Original 100% path and fallback unchanged; no asset copies committed.
- Regression source exercises actual thunk with mock owner/shared aliases, allocation failure and signed center coordinates; independently assembled thunk with GNU as --32, no Rust build/test/gameplay. Sensor viewport/background/map outline separate; do not classify either full HUD anchoring or CPU HUD as Done.
- Validation: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu nanite_shared_image_scales_positions_and_rect_transactionally -- --nocapture`; compare NANITE visibility 100/150/200% and transition/reload. P0 8 Done, 8 Partial (50%); latest table batch 63 still applies. No CI, main, P1/P2, retail assets or ownership bypass.


### P0 batch 65 — measured NOCLIP CPU text
- Use common signed horizontal/vertical text origins for window and bitmap drawing. A too-small single-line RECT now centers/bottom-aligns instead of silently top-aligning.
- For DT_NOCLIP window DCs derive a tight region from the laid-out cell extents and actual resolved glyph bearings/bitmap dimensions, including opaque cells/accelerators; clip only to physical target. Stage just that packed rectangle using batch 60 path; full-surface regions keep bulk conversion. Memory DC behavior otherwise unchanged.
- Extended window-vs-bitmap regression with tiny right/vertically aligned NOCLIP RECT extending outside its bounds and screen, checking all RGB values and unchanged packed pixels/padding. Source only, no compilation/test run.
- CPU HUD remains Partial (remaining direct retail-painted sensor and other object layouts). P0 8 Done/8 Partial, 50%. Deferred Fish: `cargo test --manifest-path runtime/Cargo.toml draw_text_window_region_matches_bitmap_and_preserves_packed_padding`; `cargo test --manifest-path runtime/Cargo.toml draw_text_a_`. No CI, P1/P2, bundled resources or architecture change.


### P0 batch 66 — explicit menu text DPI
Expanded the existing scoped word-wrap/font transaction to all 20 verified direct return sites of the retail explicit text binder 0x4ba0e0 (owner-supplied executable). Retains object identity, vtable, fit, original dimensions, repeated-call and 100% checks. Integrated GDI provider regression covers non-briefing caller 0x40a874, oversized wrap fallback and unknown caller. Custom menus remain Partial: animated image/button ownership and full control layout/hitboxes remain unresolved. P0 status remains 8 Done / 8 Partial; no compilation or gameplay tests executed. Validate `cargo test --manifest-path runtime/Cargo.toml explicit_text_wordwrap_and_font_scale_together_at_verified_binders`.


