
fn ddraw_clipper_method(
    index: usize,
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let this = frame.arguments[0];
    match index {
        0 => {
            let riid_pointer = frame.arguments[1];
            let output = frame.arguments[2];
            if riid_pointer == 0 || output == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            if !crt.ddraw.clippers.contains_key(&this) {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            let riid = io
                .read_bytes(riid_pointer, 16)
                .map_err(DispatchError::GuestIo)?;
            let iid_unknown: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
            let iid_clipper: [u8; 16] = [
                0x85, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b,
                0xe5, 0x60,
            ];
            if riid.as_slice() == iid_unknown.as_slice()
                || riid.as_slice() == iid_clipper.as_slice()
            {
                ddraw_clipper_addref(io, this)?;
                io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(DD_OK))
            } else {
                io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0x8000_4002))
            }
        }
        1 => {
            if !crt.ddraw.clippers.contains_key(&this) {
                return Ok(ProviderReturn::U32(0));
            }
            let count = ddraw_clipper_addref(io, this)?;
            Ok(ProviderReturn::U32(count))
        }
        2 => {
            let count = ddraw_clipper_release(crt, io, this)?;
            Ok(ProviderReturn::U32(count))
        }
        3 => {
            let rect_pointer = frame.arguments[1];
            let clip_list_pointer = frame.arguments[2];
            let size_pointer = frame.arguments[3];
            if size_pointer == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            let Some(clipper) = crt.ddraw.clippers.get(&this).cloned() else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if clipper.window == 0 && clipper.clip_rect.is_none() {
                return Ok(ProviderReturn::U32(DDERR_NOCLIPLIST));
            }
            let bounds = match ddraw_rect_bounds(io, rect_pointer)? {
                Some(rect) => rect,
                None => clipper.clip_rect.unwrap_or((
                    0,
                    0,
                    crt.ddraw.display_width as i32,
                    crt.ddraw.display_height as i32,
                )),
            };
            let capacity = io.read_u32(size_pointer).map_err(DispatchError::GuestIo)?;
            let required = 48u32;
            io.write_u32(size_pointer, required)
                .map_err(DispatchError::GuestIo)?;
            if clip_list_pointer != 0 && capacity >= required {
                let mut data = Vec::with_capacity(required as usize);
                data.extend_from_slice(&32u32.to_le_bytes());
                data.extend_from_slice(&1u32.to_le_bytes());
                data.extend_from_slice(&1u32.to_le_bytes());
                data.extend_from_slice(&16u32.to_le_bytes());
                for value in [bounds.0, bounds.1, bounds.2, bounds.3] {
                    data.extend_from_slice(&value.to_le_bytes());
                }
                for value in [bounds.0, bounds.1, bounds.2, bounds.3] {
                    data.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(clip_list_pointer, &data)
                    .map_err(DispatchError::GuestIo)?;
            }
            Ok(ProviderReturn::U32(DD_OK))
        }
        4 => {
            let output = frame.arguments[1];
            if output == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            let Some(clipper) = crt.ddraw.clippers.get(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            io.write_u32(output, clipper.window)
                .map_err(DispatchError::GuestIo)?;
            Ok(ProviderReturn::U32(DD_OK))
        }
        5 => {
            let Some(clipper) = crt.ddraw.clippers.get_mut(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if clipper.initialized {
                return Ok(ProviderReturn::U32(DDERR_ALREADYINITIALIZED));
            }
            clipper.initialized = true;
            Ok(ProviderReturn::U32(DD_OK))
        }
        6 => {
            let output = frame.arguments[1];
            if output == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            if !crt.ddraw.clippers.contains_key(&this) {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
            Ok(ProviderReturn::U32(DD_OK))
        }
        7 => {
            let region_pointer = frame.arguments[1];
            let Some(clipper) = crt.ddraw.clippers.get_mut(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if clipper.window != 0 {
                return Ok(ProviderReturn::U32(DDERR_CLIPPERISUSINGHWND));
            }
            if region_pointer == 0 {
                clipper.clip_rect = None;
                return Ok(ProviderReturn::U32(DD_OK));
            }
            let header = io
                .read_bytes(region_pointer, 32)
                .map_err(DispatchError::GuestIo)?;
            let bounds = (
                i32::from_le_bytes([header[16], header[17], header[18], header[19]]),
                i32::from_le_bytes([header[20], header[21], header[22], header[23]]),
                i32::from_le_bytes([header[24], header[25], header[26], header[27]]),
                i32::from_le_bytes([header[28], header[29], header[30], header[31]]),
            );
            clipper.clip_rect = Some(bounds);
            Ok(ProviderReturn::U32(DD_OK))
        }
        8 => {
            let flags = frame.arguments[1];
            let window = frame.arguments[2];
            let Some(clipper) = crt.ddraw.clippers.get_mut(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if flags != 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            clipper.window = window;
            Ok(ProviderReturn::U32(DD_OK))
        }
        _ => Err(DispatchError::GuestIo(format!(
            "unimplemented IDirectDrawClipper method #{index}"
        ))),
    }
}

fn ddraw_surface_get_dc(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    surface_handle: u32,
) -> Result<u32, DispatchError> {
    let surface_handle = ddraw_surface_base_or_self(crt, surface_handle);
    if let Some(existing) = crt.ddraw.surface_dcs.get(&surface_handle).cloned() {
        let Some(mut surface) = crt.ddraw.surfaces.get(&surface_handle).cloned() else {
            return Err(DispatchError::GuestIo(
                "DirectDraw surface DC refers to a missing surface".into(),
            ));
        };
        surface.dc_count = surface.dc_count.saturating_add(1);
        crt.ddraw.surfaces.insert(surface_handle, surface);
        return Ok(existing.hdc);
    }
    let Some(surface) = crt.ddraw.surfaces.get(&surface_handle).cloned() else {
        return Err(DispatchError::GuestIo("invalid DirectDraw surface".into()));
    };
    let palette = crt.ddraw.palettes.get(&surface.palette).cloned();
    let bgra = ddraw_surface_to_bgra(io, &surface, palette.as_ref())?;
    let staging_size = u32::try_from(bgra.len())
        .map_err(|_| DispatchError::GuestIo("GDI staging buffer exceeds 4 GiB".into()))?;
    let staging_pixels = io.allocate(staging_size).map_err(DispatchError::GuestIo)?;
    if let Err(error) = io.write_bytes(staging_pixels, &bgra) {
        let _ = io.free(staging_pixels);
        return Err(DispatchError::GuestIo(error));
    }
    let bitmap = gdi_next_handle(crt);
    let hdc = gdi_next_handle(crt);
    crt.gdi_objects.insert(
        bitmap,
        GdiObject::Bitmap(GdiBitmap {
            width: surface.width as i32,
            height: surface.height as i32,
            bpp: 32,
            pixels: staging_pixels,
        }),
    );
    crt.gdi_objects.insert(
        hdc,
        GdiObject::Dc(GdiDc {
            bitmap,
            hwnd: 0,
            is_window_dc: false,
            font: 0,
            text_color: 0,
            bk_color: 0x00ff_ffff,
            bk_mode: 2,
        }),
    );
    if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
        eprintln!("HUD_GETDC surface={surface_handle:#x} hdc={hdc:#x} pixels={:#x} size={}x{} pitch={} format={:?}", surface.pixels, surface.width, surface.height, surface.pitch, surface.pixel_format);
    }
    crt.ddraw.surface_dcs.insert(
        surface_handle,
        DdrawSurfaceDc {
            hdc,
            bitmap,
            staging_pixels,
        },
    );
    let mut surface = surface;
    surface.dc_count = 1;
    crt.ddraw.surfaces.insert(surface_handle, surface);
    Ok(hdc)
}

fn ddraw_surface_ready_status(crt: &CrtState, surface_handle: u32) -> u32 {
    let surface_handle = ddraw_surface_base_or_self(crt, surface_handle);
    crt.ddraw.surfaces.get(&surface_handle)
        .map_or(DDERR_INVALIDOBJECT, ddraw_backing_ready_status)
}

fn ddraw_backing_ready_status(surface: &DdrawSurface) -> u32 {
    if surface.lost { DDERR_SURFACELOST }
    else if surface.locked || surface.dc_count != 0 { DDERR_SURFACEBUSY }
    else { DD_OK }
}

fn ddraw_dispose_surface_dc(
    crt: &mut CrtState, io: &mut dyn GuestIo, dc: DdrawSurfaceDc,
) -> Result<(), DispatchError> {
    crt.gdi_objects.remove(&dc.hdc);
    crt.gdi_objects.remove(&dc.bitmap);
    crt.gdi_dc_brushes.remove(&dc.hdc);
    // A guest may have selected the staging bitmap into another memory DC.
    // Do not leave a reference to freed backing storage in its selection.
    for object in crt.gdi_objects.values_mut() {
        if let GdiObject::Dc(other) = object {
            if other.bitmap == dc.bitmap { other.bitmap = 0; }
        }
    }
    io.free(dc.staging_pixels).map_err(DispatchError::GuestIo)
}

fn ddraw_surface_release_dc(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    surface_handle: u32,
    hdc: u32,
) -> Result<u32, DispatchError> {
    let surface_handle = ddraw_surface_base_or_self(crt, surface_handle);
    let Some(mut surface) = crt.ddraw.surfaces.get(&surface_handle).cloned() else {
        return Ok(DDERR_INVALIDOBJECT);
    };
    let Some(dc) = crt.ddraw.surface_dcs.get(&surface_handle).cloned() else {
        return Ok(DDERR_INVALIDPARAMS);
    };
    if dc.hdc != hdc || surface.dc_count == 0 {
        return Ok(DDERR_INVALIDPARAMS);
    }
    let next_count = surface.dc_count - 1;
    if next_count == 0 {
        let size = (surface.width as usize)
            .checked_mul(surface.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| DispatchError::GuestIo("GDI staging buffer size overflow".into()))?;
        let bgra = io
            .read_bytes(dc.staging_pixels, size)
            .map_err(DispatchError::GuestIo)?;
        let palette = crt.ddraw.palettes.get(&surface.palette).cloned();
        ddraw_bgra_to_surface(io, &surface, &bgra, palette.as_ref())?;
        if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
            let mut colors = BTreeMap::new();
            for pixel in bgra.chunks_exact(4) {
                *colors
                    .entry([pixel[0], pixel[1], pixel[2]])
                    .or_insert(0usize) += 1;
            }
            let mut colors = colors.into_iter().collect::<Vec<_>>();
            colors.sort_unstable_by_key(|&(_, count)| std::cmp::Reverse(count));
            let packed = io.read_u32(surface.pixels).ok();
            eprintln!("HUD_RELEASEDC surface={surface_handle:#x} hdc={hdc:#x} dominant_bgr={:?} first_packed={packed:x?}", &colors[..colors.len().min(4)]);
        }
        crt.ddraw.surface_dcs.remove(&surface_handle);
        ddraw_dispose_surface_dc(crt, io, dc)?;
    }
    surface.dc_count = next_count;
    crt.ddraw.surfaces.insert(surface_handle, surface);
    Ok(DD_OK)
}

fn ddraw_pixel_format(format: DdrawPixelFormat) -> [u32; 7] {
    // [dwFlags, dwFourCC, dwRGBBitCount, dwRBitMask, dwGBitMask, dwBBitMask, dwABitMask]
    [
        format.flags,
        0,
        format.bit_count,
        format.red_mask,
        format.green_mask,
        format.blue_mask,
        format.alpha_mask,
    ]
}

fn ddraw_write_desc_fields(
    io: &mut dyn GuestIo,
    pointer: u32,
    size: u32,
    flags: u32,
    height: u32,
    width: u32,
    pitch: u32,
    pixel_format: DdrawPixelFormat,
    pixels: Option<u32>,
    caps: u32,
    caps2: u32,
) -> Result<(), DispatchError> {
    io.write_u32(pointer + 4, flags)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(pointer + 8, height)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(pointer + 12, width)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(pointer + 16, pitch)
        .map_err(DispatchError::GuestIo)?;
    if flags & DDSD_LPSURFACE != 0 {
        if let Some(pixels) = pixels {
            io.write_u32(pointer + 36, pixels)
                .map_err(DispatchError::GuestIo)?;
        }
    }
    if flags & DDSD_PIXELFORMAT != 0 {
        io.write_u32(pointer + 72, 32)
            .map_err(DispatchError::GuestIo)?;
        let format = ddraw_pixel_format(pixel_format);
        for (index, value) in format.iter().enumerate() {
            io.write_u32(pointer + 76 + index as u32 * 4, *value)
                .map_err(DispatchError::GuestIo)?;
        }
    }
    if flags & DDSD_CAPS != 0 {
        io.write_u32(pointer + 104, caps)
            .map_err(DispatchError::GuestIo)?;
        if size >= 124 {
            io.write_u32(pointer + 108, caps2)
                .map_err(DispatchError::GuestIo)?;
        }
    }
    Ok(())
}

fn ddraw_clamp_rect(rect: (i32, i32, i32, i32), surface: &DdrawSurface) -> (i32, i32, i32, i32) {
    let max_x = surface.width as i32;
    let max_y = surface.height as i32;
    (
        rect.0.clamp(0, max_x),
        rect.1.clamp(0, max_y),
        rect.2.clamp(0, max_x),
        rect.3.clamp(0, max_y),
    )
}


/* Optional, read-only composition diagnostics. A primary-copy generation
 * groups the scene, overlay blits and flip; sample two generations per 120.
 * Cap operations per generation even if the guest never reaches a flip. */
pub(crate) fn composition_trace_sample(generation: u64, boundary: bool) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("RECOIL_COMPOSITION_TRACE")
        .is_some_and(|value| value != "0")) || generation % 120 >= 2 {
        return false;
    }
    thread_local! {
        static BUDGET: std::cell::Cell<(u64, u32, u32)> = const { std::cell::Cell::new((u64::MAX, 0, 0)) };
    }
    BUDGET.with(|budget| {
        let (last, blits, boundaries) = budget.get();
        let (blits, boundaries) = if last == generation { (blits, boundaries) } else { (0, 0) };
        if boundary {
            if boundaries >= 32 { return false; }
            budget.set((generation, blits, boundaries + 1));
        } else {
            if blits >= 128 { return false; }
            budget.set((generation, blits + 1, boundaries));
        }
        true
    })
}

pub(crate) type CompositionRect = (i32, i32, i32, i32);

/// FNV-1a over packed pixel bytes, excluding pitch padding. Nonzero counts
/// pixels, not bytes. Coordinates are top-down, including GPU readback.
fn composition_signature(bytes: &[u8], pitch: usize, width: u32, height: u32,
    bpp: u32, rect: CompositionRect) -> Option<(u32, usize)> {
    let pixel = ddraw_bpp_bytes(bpp).ok()? as usize;
    let (x0, y0, x1, y1) = rect;
    if x0 < 0 || y0 < 0 || x1 <= x0 || y1 <= y0
        || x1 as u32 > width || y1 as u32 > height
        || pitch < (width as usize).checked_mul(pixel)? {
        return None;
    }
    let mut hash = 2166136261u32;
    let mut nonzero = 0;
    for y in y0 as usize..y1 as usize {
        let row = y.checked_mul(pitch)?;
        let start = row.checked_add((x0 as usize).checked_mul(pixel)?)?;
        let end = row.checked_add((x1 as usize).checked_mul(pixel)?)?;
        for p in bytes.get(start..end)?.chunks_exact(pixel) {
            if p.iter().any(|&b| b != 0) { nonzero += 1; }
            for &b in p { hash = (hash ^ u32::from(b)).wrapping_mul(16777619); }
        }
    }
    Some((hash, nonzero))
}

pub(crate) fn composition_trace_pixels(stage: &str, generation: u64, handle: u32,
    bytes: &[u8], pitch: usize, width: u32, height: u32, bpp: u32,
    region: Option<CompositionRect>) {
    let w = width as i32;
    let h = height as i32;
    let band = (h / 4).max(1);
    let sig = |rect| composition_signature(bytes, pitch, width, height, bpp, rect);
    let fmt = |signature: Option<(u32, usize)>| match signature {
        Some((hash, count)) => format!("{hash:08x}/{count}"),
        None => "unavailable".to_string(),
    };
    let top = fmt(sig((0, 0, w, band)));
    let middle = fmt(sig((0, band, w, h - band)));
    let bottom = fmt(sig((0, h - band, w, h)));
    let selected = fmt(region.and_then(sig));
    eprintln!("COMPOSITION stage={stage} gen={generation} surface={handle:#010x} size={width}x{height} bpp={bpp} pitch={pitch} top={top} middle={middle} bottom={bottom} rect={region:?} selected={selected}");
}

pub(crate) fn composition_trace_surface(io: &dyn GuestIo, stage: &str, generation: u64,
    handle: u32, surface: &DdrawSurface, region: Option<CompositionRect>) {
    let result = (|| {
        if surface.lost || surface.pixels == 0 || surface.width == 0
            || surface.height == 0 || surface.width > 4096 || surface.height > 4096 {
            return None;
        }
        let pitch = surface.pitch as usize;
        let row = (surface.width as usize).checked_mul(ddraw_bpp_bytes(surface.bpp).ok()? as usize)?;
        if pitch < row { return None; }
        let span = pitch.checked_mul(surface.height as usize - 1)?.checked_add(row)?;
        if span > 128 * 1024 * 1024 { return None; }
        io.read_bytes_view(surface.pixels, span).ok()
    })();
    if let Some(bytes) = result {
        composition_trace_pixels(stage, generation, handle, &bytes, surface.pitch as usize,
            surface.width, surface.height, surface.bpp, region);
    } else {
        eprintln!("COMPOSITION stage={stage} gen={generation} surface={handle:#010x} unavailable");
    }
}

fn composition_trace_screen(surface: &DdrawSurface) -> bool {
    surface.caps & DDSCAPS_ZBUFFER == 0 && surface.width >= 320 && surface.height >= 200
}

#[test]
fn composition_signature_ignores_padding_and_counts_pixels() {
    let pitched = [0, 0, 1, 2, 99, 99, 3, 0, 0, 0, 88, 88];
    let tight = [0, 0, 1, 2, 3, 0, 0, 0];
    let rect = (0, 0, 2, 2);
    let signature = composition_signature(&pitched, 6, 2, 2, 16, rect).unwrap();
    assert_eq!(signature.1, 2);
    assert_eq!(Some(signature), composition_signature(&tight, 4, 2, 2, 16, rect));
    assert_ne!(Some(signature), composition_signature(&pitched, 6, 2, 2, 16, (0, 0, 1, 2)));
    assert_eq!(composition_signature(&pitched, 6, 2, 2, 16, (1, 0, 2, 2)).unwrap().1, 1);
    assert!(composition_signature(&pitched[..9], 6, 2, 2, 16, rect).is_none());
    assert!(composition_signature(&pitched, 3, 2, 2, 16, rect).is_none());
    assert!(composition_signature(&pitched, 6, 2, 2, 16, (-1, 0, 2, 2)).is_none());
}
