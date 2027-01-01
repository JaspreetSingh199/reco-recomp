
fn ddraw_encode_bgra(surface: &DdrawSurface, palette: Option<&DdrawPalette>,
    pitch: usize, bytes_per_pixel: usize, original_bgra: &[u8], bgra: &[u8],
    output: &mut [u8]) -> Result<(), DispatchError> {
    let wide_masks=if matches!(surface.bpp,24|32) {Some(ddraw_wide_rgb_masks(surface.pixel_format,surface.bpp)?)}else{None};
    for y in 0..surface.height as usize {
        for x in 0..surface.width as usize {
            let src = (y * surface.width as usize + x) * 4;
            let b = bgra[src];
            let g = bgra[src + 1];
            let r = bgra[src + 2];
            let dst = y * pitch + x * bytes_per_pixel;
            if bgra[src..src + 4] == original_bgra[src..src + 4] { continue; }
            match surface.bpp {
                8 => {
                    let index = if let Some(palette) = palette {
                        palette
                            .entries
                            .iter()
                            .enumerate()
                            .min_by_key(|(_, entry)| {
                                let pr = (**entry & 0xff) as i32;
                                let pg = ((**entry >> 8) & 0xff) as i32;
                                let pb = ((**entry >> 16) & 0xff) as i32;
                                let dr = pr - r as i32;
                                let dg = pg - g as i32;
                                let db = pb - b as i32;
                                dr * dr + dg * dg + db * db
                            })
                            .map(|(index, _)| index)
                            .unwrap_or(0)
                    } else {
                        ((r as u16 + g as u16 + b as u16) / 3) as usize
                    };
                    output[dst] = index.min(255) as u8;
                }
                16 => {
                    let format = surface.pixel_format;
                    let old = ddraw_read_packed_pixel(&output[dst..dst+2]);
                    let value = (old & !(format.red_mask | format.green_mask | format.blue_mask | format.alpha_mask))
                        | ddraw_pack_channel(r, surface.pixel_format.red_mask)
                        | ddraw_pack_channel(g, surface.pixel_format.green_mask)
                        | ddraw_pack_channel(b, surface.pixel_format.blue_mask)
                        | ddraw_pack_channel(bgra[src + 3], surface.pixel_format.alpha_mask);
                    output[dst..dst + 2].copy_from_slice(&(value as u16).to_le_bytes());
                }
                24 | 32 => {
                    let [rm,gm,bm,am]=wide_masks.unwrap();
                    // GDI draws opaque color, not a raw four-byte assignment.
                    // Preserve bits not described by any channel mask.
                    let old=ddraw_read_packed_pixel(&output[dst..dst+bytes_per_pixel]);
                    let value=(old&!(rm|gm|bm|am))|ddraw_pack_channel(r,rm)
                        |ddraw_pack_channel(g,gm)|ddraw_pack_channel(b,bm)
                        |ddraw_pack_channel(bgra[src+3],am);
                    output[dst..dst+bytes_per_pixel].copy_from_slice(&value.to_le_bytes()[..bytes_per_pixel]);
                },
                other => {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported DirectDraw ReleaseDC depth {other}"
                    )))
                }
            }
        }
    }
    Ok(())
}

// Stage only a clipped window-DC text rectangle. The compact shadow surface
// uses the same pixel decoder/encoder as GetDC/ReleaseDC, without touching
// other pixels, duplicate palette indices or padding in the backing surface.
enum GdiWindowTextTarget {
    Region(GdiTextRegion),
    Full(DdrawSurface,Option<DdrawPalette>),
}
struct GdiTextRegion {
    surface: DdrawSurface,
    palette: Option<DdrawPalette>,
    rows: Vec<u32>,
    packed: Vec<u8>,
    original: Vec<u8>,
    bytes_per_pixel: usize,
}
impl GdiTextRegion {
    fn read(io: &dyn GuestIo, mut surface: DdrawSurface, palette: Option<DdrawPalette>,
        rect: (i32,i32,i32,i32)) -> Result<Self, DispatchError> {
        let (left,top,right,bottom)=rect;
        let bpp=ddraw_bpp_bytes(surface.bpp)? as usize;
        let pitch=if surface.pitch==0 {ddraw_pitch(surface.width,surface.bpp)? as usize}
            else {surface.pitch as usize};
        let row_size=(surface.width as usize).checked_mul(bpp)
            .ok_or_else(||DispatchError::GuestIo("GDI text row overflow".into()))?;
        if pitch<row_size || surface.pixels==0 || left<0 || top<0 || right<=left || bottom<=top
            || right as u32>surface.width || bottom as u32>surface.height {
            return Err(DispatchError::GuestIo("invalid GDI text region".into()));
        }
        let span=(right-left) as usize*bpp;
        let length=span.checked_mul((bottom-top) as usize)
            .ok_or_else(||DispatchError::GuestIo("GDI text region overflow".into()))?;
        let mut packed=Vec::with_capacity(length);
        let mut rows=Vec::with_capacity((bottom-top) as usize);
        for y in top..bottom {
            let offset=(y as usize).checked_mul(pitch).and_then(|n|n.checked_add(left as usize*bpp))
                .and_then(|n|u32::try_from(n).ok())
                .and_then(|n|surface.pixels.checked_add(n))
                .ok_or_else(||DispatchError::GuestIo("GDI text region address overflow".into()))?;
            let end=u32::try_from(span).ok().and_then(|n|offset.checked_add(n))
                .ok_or_else(||DispatchError::GuestIo("GDI text region end overflow".into()))?;
            debug_assert!(end>offset);
            packed.extend_from_slice(&io.read_bytes_view(offset,span).map_err(DispatchError::GuestIo)?);
            rows.push(offset);
        }
        surface.width=(right-left) as u32;
        surface.height=(bottom-top) as u32;
        surface.pitch=u32::try_from(span).map_err(|_|DispatchError::GuestIo("GDI text region pitch overflow".into()))?;
        let original=ddraw_decode_bgra(&surface,palette.as_ref(),span,bpp,&packed)?;
        Ok(Self {surface,palette,rows,packed,original,bytes_per_pixel:bpp})
    }
    fn write(mut self, io: &mut dyn GuestIo, pixels: &[u8]) -> Result<(), DispatchError> {
        let pitch=self.surface.pitch as usize;
        ddraw_encode_bgra(&self.surface,self.palette.as_ref(),pitch,self.bytes_per_pixel,
            &self.original,pixels,&mut self.packed)?;
        let bgra_pitch=self.surface.width as usize*4;
        for (row,&address) in self.rows.iter().enumerate() {
            let color=row*bgra_pitch..(row+1)*bgra_pitch;
            if self.original[color.clone()]!=pixels[color] {
                io.write_bytes(address,&self.packed[row*pitch..(row+1)*pitch])
                    .map_err(DispatchError::GuestIo)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn ddraw_surface_base(crt: &CrtState, handle: u32) -> Option<u32> {
    if crt.ddraw.surfaces.contains_key(&handle) {
        return Some(handle);
    }
    crt.ddraw
        .surface_interfaces
        .get(&handle)
        .map(|interface| interface.base)
        .filter(|base| crt.ddraw.surfaces.contains_key(base))
}

fn ddraw_surface_base_or_self(crt: &CrtState, handle: u32) -> u32 {
    ddraw_surface_base(crt, handle).unwrap_or(handle)
}

fn ddraw_surface_interface_version(crt: &CrtState, handle: u32) -> u8 {
    crt.ddraw
        .surface_interfaces
        .get(&handle)
        .map(|interface| interface.version)
        .unwrap_or(1)
}

fn ddraw_register_surface_interface(crt: &mut CrtState, base: u32) {
    crt.ddraw
        .surface_interfaces
        .insert(base, DdrawSurfaceInterface { base, version: 1 });
}

fn ddraw_surface_interface_handle(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    base: u32,
    version: u8,
) -> Result<u32, DispatchError> {
    if version == 1 {
        crt.ddraw
            .surface_interfaces
            .entry(base)
            .or_insert(DdrawSurfaceInterface { base, version: 1 });
        return Ok(base);
    }
    let existing = crt
        .ddraw
        .surface_interfaces
        .iter()
        .find(|(_, interface)| interface.base == base && interface.version == version)
        .map(|(handle, _)| *handle);
    if let Some(handle) = existing {
        return Ok(handle);
    }
    let vtable = io.read_u32(base).map_err(DispatchError::GuestIo)?;
    let view = io.allocate(8).map_err(DispatchError::GuestIo)?;
    io.write_u32(view, vtable).map_err(DispatchError::GuestIo)?;
    io.write_u32(view + 4, 0).map_err(DispatchError::GuestIo)?;
    crt.ddraw
        .surface_interfaces
        .insert(view, DdrawSurfaceInterface { base, version });
    Ok(view)
}

fn ddraw_surface_addref_interface(io: &mut dyn GuestIo, handle: u32) -> Result<u32, DispatchError> {
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_add(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    Ok(next)
}

fn ddraw_surface_release_interface(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    handle: u32,
) -> Result<u32, DispatchError> {
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_sub(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    if next == 0 {
        let interface = crt
            .ddraw
            .surface_interfaces
            .get(&handle)
            .copied()
            .or_else(|| {
                crt.ddraw
                    .surfaces
                    .contains_key(&handle)
                    .then_some(DdrawSurfaceInterface {
                        base: handle,
                        version: 1,
                    })
            });
        if let Some(interface) = interface {
            let interfaces: Vec<(u32, DdrawSurfaceInterface)> = crt
                .ddraw
                .surface_interfaces
                .iter()
                .map(|(candidate, info)| (*candidate, *info))
                .collect();
            let mut active = false;
            for (candidate, info) in interfaces {
                if info.base != interface.base {
                    continue;
                }
                let current = if candidate == handle {
                    next
                } else {
                    io.read_u32(candidate + 4).map_err(DispatchError::GuestIo)?
                };
                if current != 0 {
                    active = true;
                    break;
                }
            }
            if !active && crt.ddraw.surfaces.contains_key(&interface.base) {
                ddraw_destroy_surface_object(crt, io, interface.base)?;
            }
        }
    }
    Ok(next)
}

/// Internal lifetime pin, deliberately separate from guest COM counts.
#[cfg(feature = "d3d2-prototype")]
pub(crate) fn ddraw_pin_d3d_surface(crt:&mut CrtState,handle:u32)->Result<u32,DispatchError> {
    let base=ddraw_surface_base(crt,handle)
        .ok_or_else(||DispatchError::GuestIo("unknown D3D backing surface".into()))?;
    if !crt.ddraw.d3d_surface_pins.insert(base) {
        return Err(DispatchError::GuestIo("duplicate D3D surface pin".into()));
    }
    Ok(base)
}

#[cfg(feature = "d3d2-prototype")]
pub(crate) fn ddraw_unpin_d3d_surface(crt:&mut CrtState,io:&mut dyn GuestIo,base:u32)->Result<(),DispatchError> {
    if !crt.ddraw.d3d_surface_pins.contains(&base) {
        return Err(DispatchError::GuestIo("unknown D3D surface pin".into()));
    }
    if crt.ddraw.deferred_surface_destruction.contains(&base) {
        // Owner destruction follows existing semantics; a final interface
        // release may instead have been followed by a new AddRef.
        let owner_alive=crt.ddraw.surface_owners.contains_key(&base);
        let mut active=false;
        if owner_alive {
            for (&handle,info) in &crt.ddraw.surface_interfaces {
                if info.base==base && io.read_u32(handle+4).map_err(DispatchError::GuestIo)?!=0 {
                    active=true;
                    break;
                }
            }
        }
        crt.ddraw.d3d_surface_pins.remove(&base);
        if !active { ddraw_destroy_surface_object(crt,io,base)?; }
        else { crt.ddraw.deferred_surface_destruction.remove(&base); }
    } else {
        crt.ddraw.d3d_surface_pins.remove(&base);
    }
    Ok(())
}

fn ddraw_destroy_surface_object(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    base: u32,
) -> Result<(), DispatchError> {
    if crt.ddraw.d3d_surface_pins.contains(&base) {
        crt.ddraw.deferred_surface_destruction.insert(base);
        return Ok(());
    }
    crt.ddraw.deferred_surface_destruction.remove(&base);
    let handles: Vec<u32> = crt
        .ddraw
        .surface_interfaces
        .iter()
        .filter_map(|(handle, interface)| (interface.base == base).then_some(*handle))
        .collect();
    let had_base_interface = crt.ddraw.surface_interfaces.contains_key(&base);
    // Only reclaim allocations recorded by successful creation, never a
    // guest-modifiable vtable pointer or externally supplied test backing.
    let owned=crt.ddraw.surface_allocations.remove(&base);
    if let Some(surface) = crt.ddraw.surfaces.remove(&base) {
        if surface.palette != 0 {
            ddraw_palette_release(crt, io, surface.palette)?;
        }
    }
    crt.ddraw.surface_owners.remove(&base);
    if let Some(clipper) = crt.ddraw.surface_clippers.remove(&base) {
        ddraw_clipper_release(crt, io, clipper)?;
    }
    crt.ddraw.overlay_positions.remove(&base);
    if let Some(dc) = crt.ddraw.surface_dcs.remove(&base) {
        // A surface being destroyed has no destination for writeback.
        // Dispose of its staging handles and memory without rasterizing.
        ddraw_dispose_surface_dc(crt, io, dc)?;
    }
    crt.ddraw.surface_page_locks.remove(&base);
    if crt.ddraw.primary == base {
        crt.ddraw.primary = 0;
    }
    for handle in handles {
        crt.ddraw.surface_interfaces.remove(&handle);
        let _ = io.free(handle);
    }
    if !had_base_interface {
        let _ = io.free(base);
    }
    // Fixtures may use externally provided backing memory. Reclaim only
    // allocations owned by GuestIo, and only after the final backing release.
    if let Some((pixels,vtable))=owned{
        for address in [pixels,vtable]{
            io.free(address).map_err(DispatchError::GuestIo)?;
        }
    }
    for surface in crt.ddraw.surfaces.values_mut() {
        surface.attached.retain(|handle| *handle != base);
    }
    Ok(())
}

fn ddraw_palette_release(
    crt: &mut CrtState, io: &mut dyn GuestIo, handle: u32,
) -> Result<u32, DispatchError> {
    if !crt.ddraw.palettes.contains_key(&handle) {
        return Ok(0);
    }
    let next = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?.saturating_sub(1);
    io.write_u32(handle + 4, next).map_err(DispatchError::GuestIo)?;
    if next == 0 {
        crt.ddraw.palettes.remove(&handle);
        if let Some(vtable) = crt.ddraw.palette_allocations.remove(&handle) {
            io.free(vtable).map_err(DispatchError::GuestIo)?;
            io.free(handle).map_err(DispatchError::GuestIo)?;
        }
    }
    Ok(next)
}

fn ddraw_clipper_addref(io: &mut dyn GuestIo, handle: u32) -> Result<u32, DispatchError> {
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_add(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    Ok(next)
}

fn ddraw_clipper_release(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    handle: u32,
) -> Result<u32, DispatchError> {
    if !crt.ddraw.clippers.contains_key(&handle) {
        return Ok(0);
    }
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_sub(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    if next == 0 {
        crt.ddraw.clippers.remove(&handle);
        let _ = io.free(handle);
    }
    Ok(next)
}
