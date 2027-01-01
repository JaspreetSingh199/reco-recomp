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


### P0 batch 67 — scaled menu hitboxes and composition
Shared legacy-menu rows now stop following disabled/separator ancestors even when their old popup path is still open. Clicks outside the presented canvas dismiss the path rather than activating clipped rows. Scaled DrawMenuBar stages only its actual bar region using the existing format-preserving row writer (no full-frame conversion); original 100% rendering path is unchanged. Expanded live menu regression covers dynamically disabled ancestors. Custom retail menus, briefing and hitboxes remain Partial: animated object scaling and retail control transforms still need evidence; no claim of full custom menu completion. P0 remains 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path` and `cargo test --manifest-path runtime/Cargo.toml draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface`.


### P0 batch 68 — multi-viewport camera lifecycle
Allow SetCurrentViewport during an active scene only for a valid attached viewport with target-bounded geometry and supported depth range. Existing per-command TL clip snapshots and mixed-region composition retain earlier queued draw/clear coordinates. Reject invalid transitions before mutation; validate Clear against the selected target before enqueue. Added provider-input regression for switching between disjoint viewports, rejected out-of-bounds selection, clear ordering and union. Rear-view remains Partial: actual retail rear-view camera position/projection and sequence require further evidence; this removes a provider lifecycle restriction rather than asserting the entire camera is fixed. P0 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml active_viewport_switch_preserves_submitted_clip_and_clear_order` and mixed viewport GPU tests; no tests run.


### P0 batch 69 — Signal Lost message resource path
Verified owner 0x4a5b60 uses FormatMessageA flags 0x900, then strips final CRLF, copies and frees the result. Bound MESSAGE_RESOURCE_DATA header, block and entry traversal by PE resource size; reject invalid preceding lengths, invalid offsets and truncated text without publishing a buffer. Missing IDs report 317; malformed data reports 13; too-small fixed buffers fail rather than report a truncated string as success. Added end-to-end synthetic PE message resource/provider regression with ID 0x110, allocation/free, missing ID and truncated entry cases. Signal Lost remains Partial: no live reproduction establishes the full visual effect. P0 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml signal_lost_message_provider_respects_resource_size_and_missing_entries`.


### P0 batch 70 — depth export fallback
If the NV direct Z16 read rejects the actual format despite advertising support, retain independently eligible OES packing as a one-shot fallback (respecting RECOIL_D3D2_DEPTH_PACK=0/1). Retry the same immutable commands and initial color/depth seed before any guest publication; normal successful direct path still makes one submission. Failed alternate retains existing known-clear-only writeback, never publishes invalid depth samples. Added bounded retry regression; existing odd-width seeded readback and cross-scene occlusion tests exercise exact paths. Depth remains Partial: unsupported drivers cannot export arbitrary raster depth; driver behavior/performance needs local validation. P0 8 Done / 8 Partial. Validate `cargo test --manifest-path runtime/Cargo.toml --features d3d2-gpu-test depth_export_retry_is_bounded_and_never_retries_color_failure` and `env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`.


### P0 batch 71 — integration review and viewport clear boundary
- Cross-reviewed batches 64–70 source integration: new native thunk installation, DC staging and guest message lifetimes, menu geometry, per-command viewport clips, and GPU exact-depth retry. Fixed an interaction introduced by allowing active viewport switches: a live main-view draw no longer authorizes a color-only clear in an unrelated viewport without preservable depth. The existing single-viewport live path is retained. Added regression covering rejection, same-view success, safe import and abort. Expanded the message provider test for fixed buffer capacity/terminator.
- No Rust/C compilation, regression execution or gameplay validation performed (owner PC unavailable). NANITE thunk assembler accepted in isolation only. All other evidence is static. The remaining sensor layout, animated menu/briefing ownership, and retail-specific rear view/Signal Lost sequences are not asserted complete.

| P0 task | Implementation | Remaining dependency |
|---|---|---|
| HUD semantic anchoring | Partial | SENSOR viewport/map/gauge/objective and complete child layout |
| Widescreen backgrounds | Done | Visual validation |
| Weapon panel | Done | Visual validation |
| Health/shield | Done | Visual validation |
| Ammunition | Done | Visual validation |
| Timer | Done | Visual validation |
| Reticle | Done | Visual validation |
| Rear-view camera | Partial | Retail camera placement/projection/lifecycle; provider switch integrated |
| CPU HUD | Partial | Remaining retail-specific CPU object geometry/composition |
| Bitmap text | Done | Visual validation |
| Custom menus | Partial | Animated button/image ownership and control layout |
| Mission briefing | Partial | Original resource/config geometry and complete scaling |
| Hitboxes | Partial | Retail animated controls; legacy menu geometry improved |
| Signal Lost | Partial | Actual transmission-completion visual failure not reproduced |
| Transparency | Done | Visual validation |
| Depth and occlusion | Partial | Unsupported exact depth drivers and actual driver performance/scene sequences |

8 Done / 8 Partial / 0 Pending, 50% implementation-complete; no new Done promotion. Validation separate. Cumulative Fish commands (no CI, no Codex, original mode retained; only owner-supplied valid install):
```fish
git switch work/native-x86
git pull --ff-only origin work/native-x86
cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu -- --test-threads=1
env RECOIL_D3D2_DEPTH_PACK=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1
env RECOIL_D3D2_DEPTH_PACK=0 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1
env RECOIL_UI_SCALE=150 fish runtime/tools/play_recoil.fish --frontend --hardware --fps 60 --render-resolution 1920x1080 --resolution 1920x1080
```
Repeat gameplay for 100/200% UI and legacy 1024x768, software and hardware; inspect NANITE/SENSOR, mission briefing/menu clicks, rear-view, Signal Lost, overlapping depth and performance.


### P0 batch 72 — SENSOR coordinate consistency
Verified retail SENSOR initializer call at 0x4103ff, routine 0x410d10 halves x/y and w/h independently in its reduced-resolution path, while the exclusion rectangle consumer 0x42f3cd halves the endpoints. For odd origins and odd extents the two disagree by one pixel. Install a signature-guarded native wrapper only at extended resolutions; adjust the internal width/height inputs only for that parity case and restore exact full-resolution right/bottom fields after the original routine. Retain original mode, unscaled geometry, projection initialization and CPU/software behavior. Added actual native thunk regression with mock original and full/half bounds; thunk assembled with GNU as --32 only. No compilation/gameplay tests. This fixes a known SENSOR clip mismatch, not full SENSOR DPI scaling. P0 remains 8 Done / 8 Partial pending scope review. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sensor_half_edges_keep_full_rect_and_agree_with_endpoint_clip -- --test-threads=1` and compare sensor map edges.


### P0 batch 73 — static screen images and absolute pointer
Verified owner executable static-image binder 0x4b9c1a, explicit position site 0x4b9c3c and retail bounds recompute 0x4b9c5e. At explicit UI scale >100%, resize independent owned noncentered packed images only where the enlarged extent fits the target; keep retail position and bounds recompute, shared/animated/unsupported images unchanged. Live absolute motion and button paths now publish off-canvas (-1,-1) to guest cursor rather than retain stale last in-canvas location. Relative capture and original mode are unchanged. Added actual thunk ownership/fit/position and cursor invalidation regressions; assembly only checked with GNU as --32, no product build or gameplay. Custom menus, briefing and animated hitboxes remain Partial; full animation/layout overlap needs owner resource evidence. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu static_menu_image_scales_only_owned_fitting_images -- --test-threads=1`; `cargo test --manifest-path runtime/Cargo.toml --features interactive absolute_pointer_leaving_canvas_invalidates_guest_cursor`; compare 100/150/200% and letterbox click behavior.


### P0 batch 74 — CPU font clipping and implementation/validation split
Optional system-font glyphs can extend above their nominal line cell. Use the font's actual maximum upper bearing overhang when deciding whether later lines can intersect the destination clip. This retains outlying pixels in both packed window regions and memory bitmaps; the fallback bitmap rasterizer retains the existing zero-overhang early exit. Added deterministic synthetic glyph clipping regression, independent of installed font packages. Validate `cargo test --manifest-path runtime/Cargo.toml system_font_ink_above_cell_survives_bottom_clip`.

CPU HUD is now **Done — validation needed** for the runtime CPU drawing/composition providers (surface/window DC, packed-region writeback, text measurement and raster, CPU/GPU order). Additional retail-specific widget positioning remains tracked under HUD semantic anchoring, rather than duplicating CPU HUD provider work. Signal Lost is **Done — validation needed** for the identified transmission text/message provider and scaled text binder; actual persistent-symptom resolution is explicitly not established until gameplay. Reopen if the original symptom reproduces, capturing the briefing state transition rather than suppressing retail messages.

| P0 task | Implementation | Remaining dependency |
|---|---|---|
| HUD semantic anchoring | Partial | Complete SENSOR/map/objective component DPI and relative placement |
| Widescreen backgrounds | Done | Validation needed |
| Weapon panel | Done | Validation needed |
| Health/shield | Done | Validation needed |
| Ammunition | Done | Validation needed |
| Timer | Done | Validation needed |
| Reticle | Done | Validation needed |
| Rear-view camera | Partial | Actual retail viewport placement/projection/lifecycle evidence |
| CPU HUD | Done | Validation needed; retail widget geometry tracked in HUD anchoring |
| Bitmap text | Done | Validation needed |
| Custom menus | Partial | Animated states and whole-screen layout/overlap |
| Mission briefing | Partial | Full background/control layout/config evidence |
| Hitboxes | Partial | Matching animated control bounds; pointer mapping integrated |
| Signal Lost | Done | Validation needed; identified provider fix only, persistent symptom unconfirmed |
| Transparency | Done | Validation needed |
| Depth and occlusion | Partial | Drivers lacking exact Z16 import/export, actual scene sequences |

10 Done / 6 Partial / 0 Pending (62.5% implementation-complete under the above scope). Every Done item needs deferred owner-PC validation. No Rust/C product compilation, regression execution or gameplay was performed. Both handoffs updated. Remaining partial items have actual code/evidence dependencies, not just unrun tests. Prior cumulative Fish commands still apply; add batch 72–74 targeted commands. No CI, P1/P2, main, replacement assets or ownership changes.


### P0 batch 75 — portable depth preservation
Added an independent GLES2 D16 depth export mode (3) after NV direct and OES packing. Keep normal shader and fast paths unchanged; only when arbitrary depth output is requested on fallback drivers, replay the exact submitted commands in a separate shader that uses the same alpha/color-key discard logic and writes encoded depth instead of visible color. Replay preserves imported Z16 seed, depth comparison/write state, clipping, ordered depth clears, and ignores color-only clears/non-depth-writing draws. Preserve normal color readback; use core D16 renderbuffer/RGBA8 FBO if default pbuffer has wider depth. Gate on non-MSAA/highp/exact bit formats and actual raster equality/byte probe; fail closed and keep existing conservative known-clear fallback if a driver cannot satisfy exact semantics. No general support claim on low-precision/multisampled drivers. Bound alternate retries to three total attempts; no retry after color failure. Added focused GPU regression covering no-write, key/alpha rejection, split depth/color clear, readback and subsequent normal color; existing odd-width seed and cross-scene occlusion tests apply. **Depth and occlusion: Done — validation needed for supported exact D16 provider paths; incapable drivers still deliberately decline arbitrary export**. No local compilation, tests or gameplay executed. Validate `env RECOIL_D3D2_DEPTH_REPLAY=1 cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-gpu-test depth16_readback_ -- --nocapture --test-threads=1`; A/B `RECOIL_D3D2_DEPTH_REPLAY=0`, previous default and forced OES mode, compare color and profile. P0 11 Done / 5 Partial. No CI, main, P1/P2 or retail assets.


### P0 batch 76 — background-video DPI
Verified owner config key BACKGROUND_VIDEOS 0x4e47f4, loader 0x4bfd40, animation vtable 0x4d4248, draw 0x4bfead and restore bounds 0x4bff94; the latter is a visual/restore rectangle, not proof of clickable BUTTONS behavior. AVI constructor 0x46413d–0x464185 allocates decoded pixels, byte count, width/height and stride, clears palette/alpha/surface. Install both checked sites together for explicit DPI >100. Shared plan permits only decoded packed 16-bit frames, valid storage and dimensions, enlarged rectangle fitting actual target and parent background. Preallocate bounded runtime-owned scratch once; nearest sample current frame in both axes, pass a temporary header to the original drawer, retain original decoder state/pixels/timing. Bounds use the same plan; original 100%, compressed/other/oversized/clipped paths retain retail semantics. Scratch allocation refusal leaves both hooks untouched. Actual native thunk regression covers scaled pixels, next decoded frame, unchanged original header and fitting/nonfitting restore rectangle. Assembly accepted with GNU as --32; no Rust compile or gameplay run. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu decoded_menu_animation_uses_same_scaled_restore_bounds_and_pixels -- --test-threads=1`. P0 remains 11 Done / 5 Partial; buttons, full config layout and independent SENSOR/retail camera still separate. No retail assets distributed.


### P0 batch 77 — inset viewport lifecycle
The Direct3D2 viewport adapter previously required the viewport being cleared to be current, preventing a legal clear-before-select sequence. Resolve its uniquely attached device (retain unique current selection for ambiguous multiple attachments), preflight that viewport against the actual target, and queue its exact rectangle without changing selection. SetViewport2 can now resize/reposition an active current viewport after all affected target/depth-range checks; earlier commands retain their clip snapshots. Permit detaching a noncurrent viewport during a scene without invalidating queued commands; still reject detaching the current viewport. Added integrated adapter regression for a preselection clear, viewport switch, active resize, invalid resize rejection, detach, ordered region union and abort. Validate `cargo test --manifest-path runtime/Cargo.toml attached_inset_clear_and_resize_keep_scene_order_and_selection`. No compile/test/gameplay performed. Rear-view provider lifecycle is closer to complete; exact retail placement/projection and sequencing remain unverified, not a claim that retail camera layout is implemented. P0 remains 11 Done / 5 Partial. No P1/P2, CI, main or retail assets.


### P0 batch 78 — plain bitmap button state transaction
Owner executable shared BUTTONS binder 0x4ba070 calls virtual +0x7c then +0x80 at 0x4ba0a6. The plain binder 0x4b59f0 loads normal, pressed, rollover and disabled bitmap headers at +0xdc/e0/e4/f4; direct hit getter 0x4b5350 derives bounds from current bitmap, and normal position 0x4b3dd0 is shared. Hook the verified postbind instruction for explicit DPI only. Scope to the verified plain class methods, independent current normal image, no label children, no centering/pending draw, same-size optional states, target-fitting extents and (if present) exact original restore rectangle fitting the parent. Reuse the existing multi-image allocation transaction in an anchor-free compact-list mode; abort all if any state is unsuitable, aliases another backing allocation or an allocation fails. Refresh the enlarged bounds and restore rectangle only after all states commit; keep retail coordinates and original virtual callback. Added actual native thunk regression for all four states, failed allocation, mismatched states, parent fit and matching draw/restore bounds. GNU as --32 accepted both assembly sections; no Rust build, regression execution or gameplay. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically -- --test-threads=1` and existing `ui_group_transaction_keeps_pixels_and_anchor_atomic`. Custom menus/briefing/hitboxes remain Partial for controls with child labels, explicit MOSURECT, sliders/radio/list classes and whole-screen layout. No claim of universal DPI. P0 remains 11 Done / 5 Partial; no P1/P2, CI, main or retail assets.


### P0 batch 79 — explicit mouse rectangles
Extended the same button transaction to verified alternate binder 0x4b8850 / vtable 0x4d3850 and hit getter 0x4b8af0. Its cached MOUSERECT at +0x15c..168 and enabled/disabled state aliases +0x16c..178 are separate from ordinary dynamic bounds. Validate documented aliases and the explicit rect inside original visual bounds, scale each endpoint relative to unchanged image origin using the same rounded percentage, then publish only after the shared bitmap transaction succeeds. Out-of-image or degenerate regions retain original visual/hit geometry. Added actual thunk regression for custom inset rectangle, rejection and shared aliases; both assembly sections accepted by GNU as --32. No Rust compilation, tests or gameplay. Same batch 78 test command. Hitboxes are now implemented for identified scaled bitmap paths, along with earlier legacy menus and absolute pointer mapping; controls outside supported DPI scope retain original position/hit geometry. Remaining custom control families/labels and whole-screen layout are implementation dependencies, not just validation. P0 status still 11 Done / 5 Partial pending those dependencies. No P1/P2, CI, main, retail assets.


### P0 batch 80 — SENSOR rebuild parity
Verified both direct calls to 0x410d10 in the owner executable: initial 0x4103ff and map-bounds rebuild 0x4100a9 (routine 0x40ff80, invoked from 0x40ff50/0x412e8e). Previously only initialization used the parity-safe endpoint wrapper, so subsequent rebuild could reintroduce the one-pixel disagreement. Preflight both signatures before mutation and patch their shared executable page to the same existing thunk, retaining the full-resolution rectangle and original-mode behavior. Added installer regression proving bad second signature leaves first unchanged and both valid calls resolve to the same new entry; existing native thunk test covers full/half bounds. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sensor_ -- --test-threads=1`. No compilation or regression/gameplay execution. Full sensor layout DPI still separate; 11 Done / 5 Partial. No P1/P2, CI, main or retail assets.


### P0 batch 81 — centered bitmap button geometry
Verified the existing position setter 0x4b3dd0 uses the +0x48 center flag and subtracts floor(width/2), floor(height/2). Extend the guarded plain/explicit bitmap-state transaction to centered leaves. Compute new top-left from the same integer center before allocating; reject off-canvas/parent-overflow rectangles and commit the position, restore region, dynamic hit bounds and explicit inset MOUSERECT only after all states have scaled successfully. Noncentered semantics remain unchanged; child labels and unsupported states remain outside this transaction. Extended actual native thunk regression for centered explicit bounds, rollback, and canvas-edge rejection. GNU as --32 accepted the updated section; no Rust compilation, regression run or gameplay. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically -- --test-threads=1`. P0 remains 11 Done / 5 Partial; centered leaf geometry integrated, full screen/label layout still separate. No P1/P2, CI, main or retail assets.


### P0 batch 82 — inset clear-only scene flush
EndScene previously resolved the current viewport even when all queued commands already carried validated rectangles, rejecting an otherwise valid attached inset clear if the unused selection was not initialized. Determine the flush union from the recorded clear/draw rectangles when all commands have snapshots; validate that union against the actual render target. For empty scenes or unsnapshotted commands retain the selected-viewport fallback and its validation. Integrate in the live GPU EndScene adapter without changing the queue, mixed-region seeding or depth behavior. Added regression that routes an attached inset clear through the guest adapter with an unset selected viewport, checks the exact flush region and selection, then checks abort and empty-scene rejection. `cargo test --manifest-path runtime/Cargo.toml attached_inset_clear_only_scene_uses_recorded_region`. Rust compilation/gameplay deferred; exact retail rear-view layout remains Partial. 11 Done / 5 Partial, no P1/P2, CI, main or retail assets.


### P0 batch 83 — labelled bitmap buttons
The owner executable's shared button binder constructs four text-state vectors, +110/+114, +120/+124, +130/+134, and +140/+144 (fourth previously omitted from the empty-label check), each using the text object vtable 0x4cd388 and position setter 0x404cd0. Extend ordinary bitmap-button transactions to bounded, unique, positioned nonwrapped labels without independent restore surfaces. Measure dirty labels with the verified existing +90 virtual method and preflight their already DPI-adjusted raster extents within the enlarged image; calculate every new position relative to the same image origin/center. Only after all owned bitmap states commit, publish child positions through their original setter, retaining the original text, font, state changes and rendering. Reject alternate explicit controls with label-derived hit geometry instead of double-scaling measured bounds; those require their own policy. Regression extends the real thunk test to a fourth-vector child, measured fit, allocation rollback, and oversized label rejection. GNU as --32 accepted the section; no product compilation or tests/gameplay run. Validate `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically -- --test-threads=1`. P0 11 Done, 5 Partial; labels integrated for the ordinary bitmap path, other layout families still outstanding. No P1/P2, CI, main or retail assets.


### P0 batch 84 — aligned button labels and alternate hit rectangles
The retail text draw paths at 0x4bb2a0/0x4bb460 interpret +0x144 as left, center, or right. The bitmap transaction now checks actual aligned raster bounds and keeps the anchor independently. The alternate binder's non-null current bitmap path (0x4b88dd) computes bitmap-based bounds, so verified labelled bitmap states are eligible without re-scaling the text-derived rectangle of text-only controls. Native regressions cover right-aligned rejection/success, center-aligned odd widths and alternate explicit mouse rectangles. Original mode and unknown layout fallbacks retained. P0 status unchanged (11 Done, 5 Partial); no local compilation or gameplay validation. Run `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically` later.


### P0 batch 85 — text-only control hit geometry
At 0x4b539f and 0x4b890e the ordinary getter and explicit binder use the normal-state label vector when no bitmap is present. Their original height accumulation and anchor-only calculations do not match independently positioned scaled raster bounds. Install a signature-guarded native thunk at these two branches only for explicit DPI >100: measure dirty supported labels, union signed half-open raster bounds using the same alignment as drawing, publish only after complete preflight, and leave the alternate binder's subsequent explicit MOUSERECT overrides intact. Unsupported wrapped/malformed layouts fall back to retail. Added native regression for measured gap-separated centered/right labels, invalid alignment, overflow and signed positions. GNU as --32 accepted the thunk without relocations; product compilation/tests/gameplay deferred. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu text_button_bounds_use_aligned_raster_union -- --test-threads=1`. Hitboxes: Done for the identified native DPI-scaled control paths (bitmap/animation/text-only; unsupported controls retain original behavior); validation needed. P0 12 Done / 4 Partial, including semantic HUD, rear-view, custom menus and mission briefing. No P1/P2, CI, main or retail assets.


### P0 batch 86 — common menu and briefing coordinate transform
Locally decoded the owner-supplied InstallShield CAB's common zrdr.zbd and image directory (no assets committed). Verified MAINMENU and CAMPAIGN layouts use a 640x480 left-anchored logical region, original vertical centering, explicit local control positions, and narrow 768-high background strips at local y=-144. Apply a shared signed, symmetric position transform about the original vertical center when the scaled logical region fits. Integrate into the transactional bitmap-button anchor, owned static image (publish transformed position only after successful matching resize), and the existing decoded video/background-text/explicit primitive setters. Allow only the verified narrow backdrop-strip geometry to overhang vertically as in original modes; retail clipping remains responsible. Keep 100% and too-small-canvas behavior. Added actual native coordinate regression including negative backdrop y, fractional rounding and no-fit identity. Existing image/button thunk regressions still exercise rejection and rollback. GNU as --32 accepted changed assembly; no product compilation or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu custom_menu_coordinates_share_scaled_logical_canvas -- --test-threads=1`. Menu/briefing remain Partial until special progress/primitive geometry and actual shared layout integration are accounted for; 12 Done / 4 Partial. No P1/P2, CI, main or retail assets.


### P0 batch 87 — briefing transport progress control
Original CAMPAIGN configuration identifies TRANSPORT_PROGRESS as a normal and fill bitmap pair. Retail class 0x4cc910 uses binder 0x4b85c0, owned fill +0x150, normal alias +0x16c and fraction callback 0x4b86b0. Extend the existing DPI button transaction to precisely this class: matched independent normal/fill headers resize atomically and move via the shared logical canvas transform; after success refresh bounds and call the existing fraction method with the unchanged ratio so both fill/unfill clip rectangles use the new extents. Tests exercise synthetic exact class layout, allocation rollback, correct pixel replication, scaled position and normalized fill coverage. GNU as --32 checked the changed section; no product build or tests/gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu briefing_progress_pair_resizes_and_recomputes_fraction -- --test-threads=1`. 12 Done / 4 Partial; remaining briefing dependencies include borrowed objective pictures and locator radius; no P1/P2, CI, main or game assets.


### P0 batch 88 — text-only custom control placement
At the verified successful shared binder epilogue 0x4b6fa1, transform all four lists of independently positioned text-only controls through the existing logical canvas layout, before the alternate binder calculates measured hit bounds. Preflight state uniqueness, supported raster alignment, dirty text measurement and target fit; publish all label positions together via retail setters. Any bitmap state, independent restore surface, unknown caller or alternate explicit MOUSERECT keeps its original layout; the existing bitmap and measured-hit paths remain separate. Native regression covers two state vectors, an oversized label rejecting all moves, right/center alignment, and mixed bitmap refusal. GNU as --32 accepted the thunk with no relocations. Product compilation and gameplay deferred. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu text_only_menu_labels_share_canvas_and_commit_all_states -- --test-threads=1`. P0 remains 12 Done / 4 Partial (semantic HUD, Target Window, custom menus, briefing); actual special controls and owned/borrowed image layouts still need integration. No P1/P2, main, CI or retail assets.


### P0 batch 89 — SENSOR monitor, inset and objective anchor
The owner-installed common HUD configuration identifies the 134x118 bottom-left SENSOR image, 21x21 centered overlay at (60,58), 100x100 viewport at (10,8), and inclusive monitor crop (121,63,126,105). Hook 0x410465 after both owned image binds, before the primitive consumes the crop. Require the exact original ownership, geometry and config; use the existing group allocation transaction, preserve the monitor's bottom-left edge, move the overlay around its scaled center, publish the new root/viewport rectangles and full/half render projection coordinates through the existing edge wrapper, and pass a private scaled crop node to the original primitive binder. On allocation failure no coordinates are published. The later objective-tab bind at 0x410512 shifts by the committed monitor width delta (tab remains 15px from right edge); its existing retracting panel geometry is computed from the adjusted origin. Original objective panel dimensions and retail timing remain unchanged. Regression exercises refusal, group success, root/overlay, exact viewport and inclusive crop, original config immutability and tab anchor. GNU as --32 accepted with no relocations; no compile or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu sensor_hud_moves_monitor_overlay_viewport_crop_and_objective_together -- --test-threads=1`. The named lower-left window and objective transition are now integrated with DPI; verified retail map/view initialization and rebuild continue using shared provider. The manual identifies the lower-left Target Window, not an independent rear-view camera. Remaining semantic HUD concern is any independent objective screen/text geometry not covered by the original panel; custom menus/briefing remain partial. No P1/P2, CI, main or retail assets.


### P0 batch 90 — options music and sound sliders
Original OPTIONSPANEL config uses the same fill/unfill bitmap family as transport progress. Vtables 0x4cdbc8 and 0x4cdcd8 have the same binder, dynamic hit getter, position setter and fraction clip method; their distinct +0x80 initialization callbacks read the actual persisted sound/music levels. Extend the existing pair transaction to those exact subclasses, retaining the original normalized callback and pointer fraction behavior. Regression extends the actual transport thunk fixture to both options subclasses, ensuring resized art/bounds, saved volume callback after scaling, and correct normalized fill length. GNU as --32 accepted the section with no relocations. No product compilation or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu briefing_progress_pair_resizes_and_recomputes_fraction -- --test-threads=1`. Other check/cycle/list controls and briefing objective pictures remain separate. The previous batch's identified Target Window position/viewport/crop, init and rebuild and ordered provider scene lifecycle constitute implementation-complete for the documented inset (validation needed; no independent rear-view feature exists in the supplied manual). P0 13 Done / 3 Partial (HUD semantic anchoring, custom menus, mission briefing). No P1/P2, CI, main or retail assets.


### P0 batch 91 — briefing wrap and circular locator
The original CAMPAIGN definitions specify an objective-description WORDWRAP region (160x134), and LOCATOR objects are a distinct circular subclass with logical radius 30 decaying to 3. At 0x4ba1ad, scale the bounded local wrap extent consumed by verified text setter 0x40bec0; all other primitive methods and unsupported shapes remain unchanged. At the exact locator draw, restore-bounds and hit call sites, use the same rounded DPI radius, while retaining the logical radius and squared value for the unmodified animation state machine and clock. Draw temporarily substitutes and restores its radius; old-region restoration and hit test use the adjusted geometry, including strict edge exclusion and overflow checks. All sites preflighted before mutation. Native regression exercises scaled wrap and oversized fallback, matching draw/hit/restore rectangle, and unchanged min/max logical radius. GNU as --32 accepted with no relocations. No Rust build or gameplay. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu briefing_wrap_and_locator_scale_raster_geometry_not_animation_state -- --test-threads=1`. P0 remains 13 Done / 3 Partial; borrowed mission objective image and custom control subclasses remain. No P1/P2, CI, main or retail assets.


### P0 batch 92 — Borrowed campaign objective picture
The original objective-picture class at 0x004cc898 now uses a guarded temporary packed image for the synchronous draw/fade routine (0x004038a0), with matching restore bounds at 0x00404977. Both hooks are signature checked; original shared headers and pixels remain untouched, including palette metadata. Scratch memory is bounded by output dimensions, allocated once, and the original draw/bounds path remains for unsupported formats, invalid geometry or allocation failure. Regression covers byte and word pixels, nearest-neighbor content, matching bounds, unchanged owner/header and out-of-bounds fallback. Assembly syntax checked; native Rust compile and gameplay remain deferred. Campaign picture path is implemented; in-game objective/briefing panel and specialized menu controls remain source-audit dependencies. P0 remains 13/16 implementation-complete, with semantic anchoring, custom menus and mission briefing partial (not due to validation).


### P0 batch 93 — OBJECTIVE panel and text geometry
The five verified original OBJECTIVE config calls (0x41054b, 0x4105a1, 0x4105d1, 0x41063b, 0x410698) use one exact full-group preflight and temporary scaled config nodes. Panel extent, title/body text offsets, inclusive primitive ends and the bottom-anchored notice now scale together only when the SENSOR width transaction succeeded and the combined panel fits. Retail calls still own panel animation state, timing, color, and clipping; shared configuration remains unmodified. Original tab keeps its 15-pixel overlap as documented in batch 89. Regression covers original/scaled dimensions and notice position, source immutability, and rejection of a modified child node. GNU as --32 accepted all entrypoints without relocations. Deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu objective_layout_scales_panel_text_and_crop_only_with_committed_sensor -- --test-threads=1`. This closes the mapped independent objective layout gap; the original CAMPAIGN screen implementations (backgrounds, controls, progress, objective images, locator and word-wrap) are implementation-complete, with gameplay validation needed. Mission briefing Done for the original CAMPAIGN screens. HUD semantic anchoring remains Partial for any independently bound BRIEFING/HUD or tab-art path; custom menus remain Partial for specialized control classes. 14/16 Done (87.5%).


### P0 batch 94 — options checkbox DPI
The verified 0x4b7340 checkbox class (cached hit getter 0x4b70b0 and state method 0x4b70c0) uses the original 33x23 rollover bitmap and separately owned checked-text child. Extend the existing postbind group transaction to that exact rollover-only shape, preserving normal/checked aliases, saved setting callbacks and ownership. Use the common canvas anchor, measured raster offsets and a matching cached hit rectangle; publish the enlarged image, child and geometry together. Other checkbox formats, non-original cached regions or unsupported parents retain retail behavior. Regression covers allocation failure, matching hitbox and checked mark location, replicated pixels, unchanged alias state and exactly one original callback per invocation. GNU as --32 accepted the section, no relocations. Deferred: `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu checkbox_rollover_checked_label_and_hitbox_commit_together -- --test-threads=1`. P0 stays 14/16 Done, 2 Partial (HUD anchoring and specialized menu classes); no P1/P2, CI, main or retail asset changes.


### P0 batch 95 — options text cycles
Verified cycle binder 0x4b82e0, state method 0x4b5740, 20-entry text list +0x168 and preview-image list +0x1b8. The original rollover-only text cycle family now transactionally resizes its owned rollover and repositions all existing choice labels after measured-fit/uniqueness preflight, with no change to the existing choice indices or callbacks. Its idle hit getter uses the committed rectangle only if it exactly matches the current rollover geometry. Image-preview cycles are explicitly excluded from this transaction; no guessed format or allocation. Regression exercises two choices, failure rollback, each scaled label position, unchanged choice count/callback, idle hit result and malformed rectangle fallback using the actual getter entry. GNU as --32 accepted both sections without relocations; product tests and gameplay deferred. `cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu text_cycle_scales_every_option_and_idle_rollover_hitbox -- --test-threads=1`. P0 remains 14/16 implementation-complete; resolution preview, radio/list/edit controls and remaining HUD anchoring are separate source dependencies.


