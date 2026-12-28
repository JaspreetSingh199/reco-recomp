# Native system fonts (2026-12-28)
Branch work/native-x86; parent afdd86120bf6fb0eb9cf5536944e7dda325e4fe7.

## Evidence
The user found Arial at 0x004dacc0 in their installed executable and confirmed local Arial Regular/Bold via fc-match. The native log shows CreateFontA caller 0x004babf9 with small height (8/10/13), width (6/7), weight (500/600); no DrawTextA in that particular log. Historical strict replay in both handoffs records the game clearing its bitmap-font table at 0x0056179c and using DirectDraw GetDC, DrawTextA at 0x004baf12 and 0x004baf7a then ReleaseDC. The native bridge dispatches DrawTextA to the shared provider, which previously ignored the actual face for rendering. The current native screenshot's precise corruption remains unverified; unresolved font imports alone are not proof of execution.

## Implementation
Optional `system-fonts` feature; C FFI uses local Fontconfig font match and FreeType monochrome rasterization. Negative height approximates em size, positive height targets cell size, explicit width approximates average advance via OS/2 metrics. Actual advances, ascent/descent, internal/external leading, bearings and mono pixels feed existing GDI text measurements and BGRA DC staging. CP1252 Western ANSI only; individual missing glyphs use the resolved question mark. Unsupported or unresolved faces fall back to the old bitmap implementation. Cache is keyed by full request, max 16 entries, 4 MiB raster data per face; FT faces are released after extracting owned glyphs. No proprietary font files, no changes to DirectDraw/D3D or gameplay, no new guest import traps. This is not complete Windows GDI fidelity: no kerning, exotic charsets, complex shaping, or all DrawText variants.

## Local validation
Use the same i686 dependency environment for the launcher. Verify pkg-config resolves 32-bit libraries (user already has packages).
```fish
git pull --ff-only origin work/native-x86
env PKG_CONFIG_LIBDIR=/usr/lib32/pkgconfig:/usr/share/pkgconfig pkg-config --modversion fontconfig freetype2
env PKG_CONFIG_LIBDIR=/usr/lib32/pkgconfig:/usr/share/pkgconfig cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features system-fonts system_font_
sh runtime/tools/test_play_recoil_native.sh
env RECOIL_HUD_TRACE=1 fish runtime/tools/play_recoil.fish
```
If using the private SDL2 compatibility installation, retain the previously working PKG_CONFIG_PATH, PKG_CONFIG_LIBDIR and LD_LIBRARY_PATH. The launcher's first rebuild selects system-fonts when pkg-config finds both libraries. A headless probe does not require them. If installed after a previous build without the feature, remove the selected runtime binary or touch runtime/build.rs to force its rebuild. To compare using identical executable and scene:
```fish
env RECOIL_SYSTEM_FONTS=0 RECOIL_HUD_TRACE=1 fish runtime/tools/play_recoil.fish
```
For either run, after exiting:
```fish
set log (/usr/bin/ls -t "$HOME/.local/state/recoil-runtime/logs/"play-* | head -n 1)
rg 'HUD_FONT_(CREATE|SELECT|RESOLVE|DRAW)|HUD_DRAWTEXT' "$log" | tail -n 80
```
Verify actual resolved family and style, then actual draw; compare text, FPS and HUD behavior. If no native DrawTextA calls are captured during a real affected HUD scene, use callsite tracing rather than asserting that the new rasterizer fixed it. Existing bitmap fallback and regular native path remain usable.

No local compilation, test execution, or gameplay performed by the connector. No CI; only user-supplied legitimately acquired installation, no bundled retail assets/fonts/ownership bypass.
