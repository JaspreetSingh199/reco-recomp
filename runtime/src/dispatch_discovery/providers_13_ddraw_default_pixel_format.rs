
fn ddraw_default_pixel_format(bit_count: u32) -> DdrawPixelFormat {
    match bit_count {
        8 => DdrawPixelFormat {
            flags: 0x20,
            bit_count,
            red_mask: 0,
            green_mask: 0,
            blue_mask: 0,
            alpha_mask: 0,
        },
        16 => DdrawPixelFormat {
            flags: 0x40,
            bit_count,
            red_mask: 0xf800,
            green_mask: 0x07e0,
            blue_mask: 0x001f,
            alpha_mask: 0,
        },
        24 => DdrawPixelFormat {
            flags: 0x40,
            bit_count,
            red_mask: 0x00ff_0000,
            green_mask: 0x0000_ff00,
            blue_mask: 0x0000_00ff,
            alpha_mask: 0,
        },
        _ => DdrawPixelFormat {
            flags: 0x40,
            bit_count: 32,
            red_mask: 0x00ff_0000,
            green_mask: 0x0000_ff00,
            blue_mask: 0x0000_00ff,
            alpha_mask: 0,
        },
    }
}

fn ddraw_read_single_color_key(io: &dyn GuestIo, pointer: u32) -> Result<u32, DispatchError> {
    let low = io.read_u32(pointer).map_err(DispatchError::GuestIo)?;
    let high = io.read_u32(pointer + 4).map_err(DispatchError::GuestIo)?;
    if low != high {
        return Err(DispatchError::GuestIo(format!(
            "DirectDraw color-key ranges are not supported (low={low:#x}, high={high:#x})"
        )));
    }
    Ok(low)
}

fn ddraw_surface_descriptor(
    io: &dyn GuestIo,
    pointer: u32,
    display_width: u32,
    display_height: u32,
    display_bpp: u32,
) -> Result<(u32, u32, DdrawPixelFormat, u32, u32, u32), DispatchError> {
    let size = io.read_u32(pointer).map_err(DispatchError::GuestIo)?;
    if size < 108 {
        return Err(DispatchError::GuestIo(format!(
            "DDSURFACEDESC dwSize {size} is smaller than 108"
        )));
    }
    let flags = io.read_u32(pointer + 4).map_err(DispatchError::GuestIo)?;
    let caps = io.read_u32(pointer + 104).map_err(DispatchError::GuestIo)?;
    // DDSURFACEDESC is 108 bytes and ends after the legacy DDSCAPS field.
    // DDSURFACEDESC2 is 124 bytes and extends the capability structure.
    let caps2 = if size >= 124 {
        io.read_u32(pointer + 108).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let back_buffer_count = if flags & DDSD_BACKBUFFERCOUNT != 0 {
        io.read_u32(pointer + 20).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let mut width = if flags & DDSD_WIDTH != 0 {
        io.read_u32(pointer + 12).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let mut height = if flags & DDSD_HEIGHT != 0 {
        io.read_u32(pointer + 8).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let mut pixel_format = ddraw_default_pixel_format(display_bpp);
    if flags & DDSD_PIXELFORMAT != 0 {
        let pf_size = io.read_u32(pointer + 72).map_err(DispatchError::GuestIo)?;
        let pf_flags = io.read_u32(pointer + 76).map_err(DispatchError::GuestIo)?;
        let bit_count = io.read_u32(pointer + 84).map_err(DispatchError::GuestIo)?;
        if pf_size < 32 {
            return Err(DispatchError::GuestIo(format!(
                "DDPIXELFORMAT dwSize {pf_size} is smaller than 32"
            )));
        }
        if pf_flags & 0x60 != 0 && matches!(bit_count, 8 | 16 | 24 | 32) {
            let defaults = ddraw_default_pixel_format(bit_count);
            let red_mask = io.read_u32(pointer + 88).map_err(DispatchError::GuestIo)?;
            let green_mask = io.read_u32(pointer + 92).map_err(DispatchError::GuestIo)?;
            let blue_mask = io.read_u32(pointer + 96).map_err(DispatchError::GuestIo)?;
            let alpha_mask = io.read_u32(pointer + 100).map_err(DispatchError::GuestIo)?;
            let use_default_rgb_masks = red_mask == 0 && green_mask == 0 && blue_mask == 0;
            pixel_format = DdrawPixelFormat {
                flags: pf_flags,
                bit_count,
                red_mask: if use_default_rgb_masks {
                    defaults.red_mask
                } else {
                    red_mask
                },
                green_mask: if use_default_rgb_masks {
                    defaults.green_mask
                } else {
                    green_mask
                },
                blue_mask: if use_default_rgb_masks {
                    defaults.blue_mask
                } else {
                    blue_mask
                },
                alpha_mask,
            };
        }
    }
    let bpp = pixel_format.bit_count;
    let is_primary = caps & DDSCAPS_PRIMARYSURFACE != 0;
    if is_primary {
        if width == 0 {
            width = display_width;
        }
        if height == 0 {
            height = display_height;
        }
    } else {
        if width == 0 || height == 0 {
            return Err(DispatchError::GuestIo(format!(
                "CreateSurface offscreen description missing dimensions: {width}x{height}"
            )));
        }
    }
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || !matches!(bpp, 8 | 16 | 24 | 32)
    {
        return Err(DispatchError::GuestIo(format!(
            "CreateSurface invalid geometry {width}x{height}x{bpp}"
        )));
    }
    if back_buffer_count > 8 {
        return Err(DispatchError::GuestIo(format!(
            "CreateSurface back buffer count {back_buffer_count} exceeds limit"
        )));
    }
    Ok((width, height, pixel_format, caps, caps2, back_buffer_count))
}

pub(crate) fn push_guest_message(
    crt: &mut CrtState,
    hwnd: u32,
    message: u32,
    wparam: u32,
    lparam: u32,
) {
    crt.message_time = crt.message_time.wrapping_add(1);
    let time = crt.message_time;
    let (pt_x, pt_y) = crt.last_message_pos;
    crt.message_queue.push_back(GuestMessage {
        hwnd,
        message,
        wparam,
        lparam,
        time,
        pt_x,
        pt_y,
    });
}

// Decode only bounded BI_RGB DIB resources; no allocation in guest memory until validated.
fn gdi_decode_bitmap_resource(raw:&[u8])->Result<(i32,i32,Vec<u8>),DispatchError>{
    if raw.len()<40||u16::from_le_bytes([raw[12],raw[13]])!=1{return Err(DispatchError::GuestIo("invalid bitmap resource header".into()));}
    let width = i32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    let raw_height = i32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let bit_count = u16::from_le_bytes([raw[14], raw[15]]) as u32;
    let compression = u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
    let colors_used = u32::from_le_bytes([raw[32], raw[33], raw[34], raw[35]]);
    if width <= 0 || width > 4096
        || raw_height == 0 || raw_height.checked_abs().is_none_or(|h|h>4096)
        || compression != 0
        || !matches!(bit_count, 1 | 4 | 8 | 16 | 24 | 32)
    {
        return Err(DispatchError::GuestIo(format!(
            "unsupported bitmap resource {width}x{raw_height} {bit_count}bpp compression={compression}"
        )));
    }
    let height = raw_height.abs();
    let bottom_up = raw_height > 0;
    let header_size = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let palette_count = if bit_count <= 8 {
        if colors_used == 0 {
            1usize << bit_count
        } else {
            colors_used as usize
        }
    } else if colors_used > 0 {
        colors_used as usize
    } else {
        0
    };
    if header_size<40||header_size>raw.len()||palette_count>256 || (bit_count<=8 && palette_count>(1usize<<bit_count)) {
        return Err(DispatchError::GuestIo("invalid bitmap resource header/palette".into()));
    }
    let palette_offset = header_size;
    let pixel_offset = palette_offset.checked_add(palette_count*4).ok_or_else(||DispatchError::GuestIo("bitmap resource palette overflow".into()))?;
    let row_stride = (((width as usize) * bit_count as usize + 31) / 32) * 4;
    if pixel_offset.checked_add(row_stride * height as usize).is_none_or(|end|end>raw.len()) {
        return Err(DispatchError::GuestIo("truncated bitmap resource".into()));
    }
    let total = (width as u32) * (height as u32) * 4;
    let mut output = vec![0u8; total as usize];
    for y in 0..height as usize {
        let src_y = if bottom_up {
            height as usize - 1 - y
        } else {
            y
        };
        let row = &raw[pixel_offset + src_y * row_stride..];
        for x in 0..width as usize {
            let out = (y * width as usize + x) * 4;
            let (b, g, r) = match bit_count {
                32 => (row[x * 4], row[x * 4 + 1], row[x * 4 + 2]),
                24 => (row[x * 3], row[x * 3 + 1], row[x * 3 + 2]),
                16 => {
                    let value = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                    let r5 = ((value >> 10) & 0x1f) as u8;
                    let g5 = ((value >> 5) & 0x1f) as u8;
                    let b5 = (value & 0x1f) as u8;
                    (
                        (b5 << 3) | (b5 >> 2),
                        (g5 << 3) | (g5 >> 2),
                        (r5 << 3) | (r5 >> 2),
                    )
                }
                8 | 4 | 1 => {
                    let index = match bit_count {
                        8 => row[x] as usize,
                        4 => {
                            let byte = row[x / 2];
                            if x % 2 == 0 {
                                (byte >> 4) as usize
                            } else {
                                (byte & 0xf) as usize
                            }
                        }
                        _ => {
                            let byte = row[x / 8];
                            if byte & (0x80 >> (x % 8)) != 0 {
                                1
                            } else {
                                0
                            }
                        }
                    };
                    if index>=palette_count {return Err(DispatchError::GuestIo("bitmap resource palette index out of bounds".into()));}
                    let entry = palette_offset + index * 4;
                    (raw[entry], raw[entry + 1], raw[entry + 2])
                }
                _ => (0, 0, 0),
            };
            output[out] = b;
            output[out + 1] = g;
            output[out + 2] = r;
            output[out + 3] = 0xff;
        }
    }
    Ok((width,height,output))
}

// SS_BITMAP resources are borrowed from the caller's mapped PE image and
// decoded into bounded host-owned pixels. Missing/unsupported resources leave
// the static control blank; no GDI handle or guest allocation is invented.
fn dialog_static_bitmap(io:&dyn GuestIo,module:u32,key:&ResourceKey,budget:usize)->Option<ModalCanvas>{
    let (rva,size)=find_pe_resource(io,module,&ResourceKey::Id(2),key).ok()??;
    if !(40..=4*1024*1024+4096).contains(&size){return None;}
    let raw=io.read_bytes(module.checked_add(rva)?,size as usize).ok()?;
    let w=i32::from_le_bytes(raw.get(4..8)?.try_into().ok()?);
    let h=i32::from_le_bytes(raw.get(8..12)?.try_into().ok()?).checked_abs()?;
    if !(1..=1024).contains(&w)||!(1..=1024).contains(&h)||w as usize*h as usize*4>budget{return None;}
    let (width,height,pixels)=gdi_decode_bitmap_resource(&raw).ok()?;
    Some(ModalCanvas{width,height,pixels})
}

fn gdi_next_handle(crt: &mut CrtState) -> u32 {
    let handle = crt.next_object_handle;
    crt.next_object_handle = crt.next_object_handle.saturating_add(4);
    handle
}

fn gdi_delete_object(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    handle: u32,
) -> Result<bool, DispatchError> {
    if handle == 0 || crt.stock_gdi_objects.values().any(|stock| *stock == handle)
        || crt.ddraw.surface_dcs.values().any(|dc| dc.bitmap == handle) {
        return Ok(false);
    }
    if crt.gdi_objects.values().any(|object| match object {
        GdiObject::Dc(dc) => dc.bitmap == handle || dc.font == handle,
        _ => false,
    }) || crt.gdi_dc_brushes.values().any(|brush| *brush == handle)
    {
        return Ok(false);
    }
    match crt.gdi_objects.get(&handle) {
        Some(GdiObject::Bitmap(bitmap)) => {
            if io.allocation_size(bitmap.pixels).is_ok() {
                io.free(bitmap.pixels).map_err(DispatchError::GuestIo)?;
            }
        }
        Some(GdiObject::Font(_)) | Some(GdiObject::Brush(_)) | Some(GdiObject::Other) => {}
        Some(GdiObject::Dc(_)) | None => return Ok(false),
    }
    crt.gdi_objects.remove(&handle);
    Ok(true)
}

fn gdi_delete_dc(crt: &mut CrtState, handle: u32) -> bool {
    // DirectDraw's GetDC owns the staging lifetime until ReleaseDC.
    if crt.ddraw.surface_dcs.values().any(|dc| dc.hdc == handle) { return false; }
    match crt.gdi_objects.get(&handle) {
        Some(GdiObject::Dc(dc)) if !dc.is_window_dc => {
            crt.gdi_objects.remove(&handle);
            crt.gdi_dc_brushes.remove(&handle);
            true
        }
        _ => false,
    }
}

// The verified retail text object creates a fresh LOGFONT at this return
// site. Its two CreateFontIndirectA sites copy an existing LOGFONT via
// GetObjectA, so multiplying those would scale the same font twice.
// The weapon panel publishes a resized seven-image group and its text rectangle
// transactionally. Its subsequent font creation must follow that same decision,
// not the requested global DPI when allocation or layout publication failed.
fn retail_text_effective_scale(io: &dyn GuestIo, frame: &GuestCallFrame, indirect: bool, requested: u32) -> u32 {
    if indirect || frame.return_address != 0x004b_abf9 || !(101..=300).contains(&requested) {
        return requested;
    }
    let read_at = |base: u32, offset: u32| base.checked_add(offset).and_then(|address| io.read_u32(address).ok());
    // CreateFontA's fourteen stack arguments are followed by the saved ESI
    // (the weapon parent) and the outer return from the text virtual method.
    let outer=read_at(frame.argument_base, 60);
    // SHIELD creates its font before loading/validating the panel image.
    // The guarded native parent binder recreates it only after committing
    // the resized background, so failed resize keeps the retail font.
    if outer==Some(0x0040_f642) {
        return 100;
    }
    if outer!=Some(0x0041_3fbd) {
        return requested;
    }
    let Some(parent) = read_at(frame.argument_base, 56).filter(|&p| p != 0) else { return 100; };
    let Some(text) = parent.checked_add(0xe0) else { return 100; };
    if read_at(text, 0) != Some(0x004d_3a88) {
        return 100;
    }
    // The verified weapon layout sets the embedded text object's RECT height
    // to 12 at retail scale and rounds that extent once at effective DPI.
    let (Some(top), Some(bottom)) = (read_at(text, 0x24), read_at(text, 0x2c)) else { return 100; };
    let height = (bottom as i32).checked_sub(top as i32);
    let scaled = (12 * requested + 50) / 100;
    if scaled != 12 && height == Some(scaled as i32) { requested } else { 100 }
}

// The verified briefing binder passes WORDWRAP as a zero-origin RECT to
// the text object's virtual +0x6c (40bec0), then calls its CreateFontA
// method. Scale the local wrap extent together with the font so the
// original line capacity does not shrink solely due to DPI. Keep the
// retail position, and decline the paired resize if it cannot fit within
// the actual render area. Only the verified explicit text binder is used.
fn retail_explicit_text_wrap_scale(io:&mut dyn GuestIo,crt:&CrtState,frame:&GuestCallFrame,
    indirect:bool,requested:u32,original:(i32,i32))->u32 {
    if indirect || frame.return_address!=0x004b_abf9 || !(101..=300).contains(&requested) {
        return requested;
    }
    let read=|io:&dyn GuestIo,base:u32,off:u32|base.checked_add(off).and_then(|p|io.read_u32(p).ok());
    let stack=frame.argument_base;
    // 4ba0e0 reserves 32 bytes and saves four registers. Its seven font
    // arguments plus saved ESI and fourteen GDI arguments put the binder
    // return at +140, the object argument at +148 and the local wrap RECT
    // at +108. These return addresses are the direct CALL sites to 4ba0e0
    // in the supplied retail executable, including menus and briefing.
    // The object identity and plain-text vtable are verified below.
    if read(io,stack,60)!=Some(0x004b_a20e) ||
        !matches!(read(io,stack,140),Some(0x0040_3abd|0x0040_3ad1|0x0040_3ae5|0x0040_3af9|
            0x0040_3b0d|0x0040_3b21|0x0040_3b35|0x0040_3b49|
            0x0040_3b5d|0x0040_3b71|0x0040_3b85|0x0040_3b99|
            0x0040_a874|0x0040_a888|0x0041_9d4b|0x0041_9d5f|
            0x0043_4876|0x0043_4d86|0x004b_f18a|0x004b_f19e)) {
        return requested;
    }
    let Some(object)=read(io,stack,148).filter(|&p|p!=0) else{return 100;};
    if read(io,stack,56)!=Some(object) || read(io,object,0)!=Some(0x004d_3a88) {
        return 100;
    }
    if read(io,object,0x278)==Some(0){return requested;}
    if read(io,object,0x278)!=Some(1){return 100;}
    // Use the fresh local RECT as the reference; if the same object
    // already contains that exact scaled extent, keep it without scaling
    // twice. Do not modify a different or repurposed object rectangle.
    let Some(address)=object.checked_add(0x27c) else{return 100;};
    let Some(local)=stack.checked_add(108) else{return 100;};
    let Ok(raw)=io.read_bytes(address,16) else{return 100;};
    let Ok(reference)=io.read_bytes(local,16) else{return 100;};
    if raw.len()!=16 || reference.len()!=16 {return 100;}
    let word=|i:usize|i32::from_le_bytes(reference[i..i+4].try_into().unwrap());
    let (w,h)=(word(8),word(12));
    if word(0)!=0 || word(4)!=0 || w<=0 || h<=0 || w>4096 || h>4096 {return 100;}
    if retail_text_font_dimensions(frame.return_address,false,requested,original.0,original.1)==original{
        return 100;
    }
    let (Some(x),Some(y))=(read(io,object,0x14),read(io,object,0x18)) else{return 100;};
    let (x,y)=(x as i32,y as i32);
    let (width,height)=crt.ddraw.surfaces.get(&crt.ddraw.primary)
        .map_or((crt.ddraw.display_width,crt.ddraw.display_height),|s|(s.width,s.height));
    let extent=|n:i32|((i64::from(n)*i64::from(requested)+50)/100) as i32;
    let (sw,sh)=(extent(w),extent(h));
    if x<0 || y<0 || sw>4096 || sh>4096 ||
        i64::from(x)+i64::from(sw)>i64::from(width) ||
        i64::from(y)+i64::from(sh)>i64::from(height) {
        return 100;
    }
    let mut scaled=reference.clone();
    scaled[8..12].copy_from_slice(&sw.to_le_bytes());
    scaled[12..16].copy_from_slice(&sh.to_le_bytes());
    if raw==scaled{return requested;}
    if raw!=reference{return 100;}
    if io.update_bytes(address,16,&mut |bytes|{
        if &*bytes!=raw.as_slice(){return Err("briefing WORDWRAP changed before DPI publication".into());}
        bytes.copy_from_slice(&scaled);
        Ok(())
    }).is_err(){return 100;}
    requested
}

fn retail_text_font_dimensions(caller:u32, indirect:bool, scale:u32, height:i32, width:i32)->(i32,i32) {
    if caller!=0x004b_abf9 || indirect || !(101..=300).contains(&scale) {
        return (height,width);
    }
    let scaled=|value:i32| {
        let n=i64::from(value)*i64::from(scale);
        let rounded=if n<0 {(n-50)/100} else {(n+50)/100};
        i32::try_from(rounded).ok()
    };
    // Bound the opt-in path to the existing system-font backend's size
    // limit, leave an unusually large guest font unchanged.
    match (scaled(height),scaled(width)) {
        (Some(h),Some(w)) if h.unsigned_abs()<=128 && w.unsigned_abs()<=128 => (h,w),
        _=>(height,width),
    }
}

fn gdi_font_metrics(crt: &CrtState, dc: u32) -> (i32, i32) {
    if let Some(GdiObject::Dc(state)) = crt.gdi_objects.get(&dc) {
        if let Some(GdiObject::Font(font)) = crt.gdi_objects.get(&state.font) {
            let height = font.height.saturating_abs().clamp(8, 4096);
            let width = if font.width == 0 {
                (height / 2).max(4)
            } else {
                font.width.saturating_abs().clamp(1, 4096)
            };
            return (height, width);
        }
    }
    (16, 8)
}

// Bound diagnostics independently of the broad native API trace.
fn gdi_font_trace() -> bool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    std::env::var_os("RECOIL_HUD_TRACE").is_some() && COUNT.fetch_add(1, Ordering::Relaxed) < 512
}

fn gdi_system_font(crt: &CrtState, hdc: u32) -> Option<std::sync::Arc<crate::system_font::Font>> {
    let GdiObject::Dc(dc) = crt.gdi_objects.get(&hdc)? else { return None; };
    let GdiObject::Font(font) = crt.gdi_objects.get(&dc.font)? else { return None; };
    crate::system_font::selected(&crate::system_font::Request {
        family:font.facename.clone(), height:font.height, width:font.width,
        weight:font.weight, italic:font.italic, charset:font.charset,
    })
}
