
// Recover only an audited direct call above the retail generic sprite
// wrapper. Unknown or indirect return addresses remain unclassified.
fn retail_sprite_origin(io:&dyn GuestIo, frame:&GuestCallFrame)->(Option<u32>,Option<u32>) {
    let parent=frame.argument_base.checked_add(0x44).and_then(|a|io.read_u32(a).ok());
    let origin=if parent==Some(0x0048_f538) {
        frame.argument_base.checked_add(0x5c).and_then(|a|io.read_u32(a).ok())
            .filter(|&ret| {
                let Some(call)=ret.checked_sub(5) else {return false;};
                let Ok(bytes)=io.read_bytes(call,5) else {return false;};
                bytes.len()==5 && bytes[0]==0xe8 &&
                    ret.wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()))==0x0048_f500
            })
    } else {None};
    (parent,origin)
}
fn retail_text_sprite_origin(origin:Option<u32>)->bool {
    matches!(origin,Some(0x004b_b4fe|0x004b_b527))
}
// These render paths already consume object/atlas dimensions. A generic
// post-layout stretch would move their measured bounds (or reticle center).
fn retail_measured_sprite_origin(origin:Option<u32>)->bool {
    retail_text_sprite_origin(origin) || matches!(origin,Some(0x004b_3fe5|0x004b_4023|0x004c_7f9b))
}


 // Only the native launcher-approved effective scale may enable this
 // experimental fallback. In particular a trace flag or environment request
 // alone must never change compatibility-provider drawing semantics.
fn retail_fallback_sprite_rect(
    effective_scale:u32, caller:u32, origin:Option<u32>, self_copy:bool,
    src:&DdrawSurface,dest:&DdrawSurface,raw_src:Option<(i32,i32,i32,i32)>,
    rect:(i32,i32,i32,i32),
)->Option<(i32,i32,i32,i32)> {
    if effective_scale<=100 || caller!=0x004a_6b0d || self_copy
        || retail_measured_sprite_origin(origin) || !composition_trace_screen(dest)
        || src.width>256 || src.height>64
        || raw_src!=Some((0,0,src.width as i32,src.height as i32))
        || rect.0<0 || rect.1<0 || rect.2>dest.width as i32 || rect.3>dest.height as i32
        || rect.2.checked_sub(rect.0)!=Some(src.width as i32)
        || rect.3.checked_sub(rect.1)!=Some(src.height as i32)
    {return None;}
    let scale=crate::native_image::ui_scale_percent(dest.width,dest.height,effective_scale).ok()?;
    if scale<=100 {return None;}
    crate::native_image::ui_sprite_rect(rect,dest.width as i32,dest.height as i32,scale).ok()
}

#[derive(Clone,Copy,Debug)]
struct BltColorKey { low:u32, high:u32 }
impl BltColorKey {
    fn single(value:u32)->Self {Self{low:value,high:value}}
    fn matches(self,pixel:&[u8])->bool {
        if self.low==self.high {return pixel==&self.low.to_le_bytes()[..pixel.len()];}
        let mut packed=[0u8;4];
        packed[..pixel.len()].copy_from_slice(pixel);
        let value=u32::from_le_bytes(packed);
        value>=self.low && value<=self.high
    }
}
fn ddraw_effect_key(io:&dyn GuestIo,fx:u32,offset:u32,bpp:u32)->Result<Option<BltColorKey>,DispatchError> {
    if fx==0 {return Ok(None);}
    let size=io.read_u32(fx).map_err(DispatchError::GuestIo)?;
    if size<offset+8 {return Ok(None);}
    let Some(address)=fx.checked_add(offset) else {return Ok(None);};
    let Some(high_address)=address.checked_add(4) else {return Ok(None);};
    let low=io.read_u32(address).map_err(DispatchError::GuestIo)?;
    let high=io.read_u32(high_address).map_err(DispatchError::GuestIo)?;
    let bits=ddraw_bpp_bytes(bpp)?*8;
    let max=u32::MAX>>(32-bits);
    if low>high || high>max {return Ok(None);}
    Ok(Some(BltColorKey{low,high}))
}
fn ddraw_copy_rect(
    io: &mut dyn GuestIo,
    dest: &DdrawSurface,
    dest_rect: (i32, i32, i32, i32),
    src: &DdrawSurface,
    src_rect: (i32, i32, i32, i32),
    source_key: Option<u32>,
    dest_key: Option<u32>,
) -> Result<(), DispatchError> {
    ddraw_copy_rect_keys(io,dest,dest_rect,src,src_rect,
        source_key.map(BltColorKey::single),dest_key.map(BltColorKey::single))
}
fn ddraw_copy_rect_keys(
    io: &mut dyn GuestIo,
    dest: &DdrawSurface,
    dest_rect: (i32, i32, i32, i32),
    src: &DdrawSurface,
    src_rect: (i32, i32, i32, i32),
    key: Option<BltColorKey>,
    dest_key: Option<BltColorKey>,
) -> Result<(), DispatchError> {
    if dest.bpp != src.bpp {
        return Err(DispatchError::GuestIo(format!(
            "DirectDraw blit between mismatched pixel depths {} -> {}",
            src.bpp, dest.bpp
        )));
    }
    let pixel = ddraw_bpp_bytes(dest.bpp)? as usize;
    let dw = i64::from(dest_rect.2)-i64::from(dest_rect.0);
    let dh = i64::from(dest_rect.3)-i64::from(dest_rect.1);
    let sw = i64::from(src_rect.2)-i64::from(src_rect.0);
    let sh = i64::from(src_rect.3)-i64::from(src_rect.1);
    if dw<=0 || dh<=0 || sw<=0 || sh<=0 {return Ok(());}
    let (dx0,dy0,dx1,dy1)=ddraw_clamp_rect(dest_rect,dest);
    if dx1<=dx0 || dy1<=dy0 {return Ok(());}
    let (sx0,sy0,sx1,sy1)=ddraw_clamp_rect(src_rect,src);
    if sx1<=sx0 || sy1<=sy0 {return Ok(());}
    let address = |surface:&DdrawSurface,x:i32,y:i32| -> Result<u32,DispatchError> {
        let offset=(y as u32).checked_mul(surface.pitch)
            .and_then(|v|v.checked_add((x as u32).checked_mul(pixel as u32)?))
            .ok_or_else(||DispatchError::GuestIo("blit offset overflow".into()))?;
        surface.pixels.checked_add(offset)
            .ok_or_else(||DispatchError::GuestIo("blit address overflow".into()))
    };
    if u64::from(src.pitch)<u64::from(src.width)*pixel as u64
        || u64::from(dest.pitch)<u64::from(dest.width)*pixel as u64 {
        return Err(DispatchError::GuestIo("blit pitch smaller than row".into()));
    }
    let span=|s:&DdrawSurface|u64::from(s.pitch)*u64::from(s.height);
    let overlap=u64::from(src.pixels)<u64::from(dest.pixels)+span(dest)
        && u64::from(dest.pixels)<u64::from(src.pixels)+span(src);
    #[cfg(feature = "d3d2-gpu-test")]
    let copy_started = crate::hw_profile::start();
    let map=|p:i32,d0:i32,s0:i32,ds:i64,ss:i64| -> i64 {
        i64::from(s0)+(((i128::from(p)-i128::from(d0))*i128::from(ss))/i128::from(ds)) as i64
    };
    // Freeze source pixels for overlapping blits, including vertical scrolls.
    let source_row_bytes=(sx1-sx0) as usize*pixel;
    let snapshot=if overlap {
        let mut bytes=Vec::new();
        for y in sy0..sy1 {
            bytes.extend_from_slice(&io.read_bytes(address(src,sx0,y)?,source_row_bytes).map_err(DispatchError::GuestIo)?);
        }
        Some(bytes)
    } else {None};
    // Same-size blits dominate gameplay. Clip paired coordinates and copy
    // contiguous rows without resampling or reading unrelated atlas pixels.
    if dw==sw && dh==sh {
        let left=i64::from(dx0).max(i64::from(dest_rect.0)+i64::from(sx0)-i64::from(src_rect.0));
        let right=i64::from(dx1).min(i64::from(dest_rect.0)+i64::from(sx1)-i64::from(src_rect.0));
        let top=i64::from(dy0).max(i64::from(dest_rect.1)+i64::from(sy0)-i64::from(src_rect.1));
        let bottom=i64::from(dy1).min(i64::from(dest_rect.1)+i64::from(sy1)-i64::from(src_rect.1));
        if left<right && top<bottom {
            let row_bytes=(right-left) as usize*pixel;
            let x=(left-i64::from(dest_rect.0)+i64::from(src_rect.0)) as i32;
            if key.is_none() && dest_key.is_none() && !overlap {
                let sy=(top-i64::from(dest_rect.1)+i64::from(src_rect.1)) as i32;
                io.copy_rows(address(src,x,sy)?,address(dest,left as i32,top as i32)?,
                    src.pitch as usize,dest.pitch as usize,row_bytes,(bottom-top) as usize)
                    .map_err(DispatchError::GuestIo)?;
            } else {
            for y in top..bottom {
                let sy=(y-i64::from(dest_rect.1)+i64::from(src_rect.1)) as i32;
                let mut row=if let Some(bytes)=&snapshot {
                    let start=(sy-sy0) as usize*source_row_bytes+(x-sx0) as usize*pixel;
                    bytes[start..start+row_bytes].to_vec()
                } else {io.read_bytes(address(src,x,sy)?,row_bytes).map_err(DispatchError::GuestIo)?};
                let out=address(dest,left as i32,y as i32)?;
                if key.is_some() || dest_key.is_some() {
                    let before=io.read_bytes(out,row_bytes).map_err(DispatchError::GuestIo)?;
                    for (p,old) in row.chunks_exact_mut(pixel).zip(before.chunks_exact(pixel)) {
                        if key.is_some_and(|k| k.matches(p))
                            || dest_key.is_some_and(|k| !k.matches(old)) {p.copy_from_slice(old);}
                    }
                }
                io.write_bytes(out,&row).map_err(DispatchError::GuestIo)?;
            }
            }
        }
    } else {
        // Preserve the original mapping when clipping either rectangle; never
        // stretch the truncated rectangle or sample pitch padding.
        let row_bytes=(dx1-dx0) as usize*pixel;
        let columns:Vec<_>=(dx0..dx1).map(|x|map(x,dest_rect.0,src_rect.0,dw,sw)).collect();
        let mut cached:Option<(i32,Vec<u8>)>=None;
        for y in dy0..dy1 {
            let sy=map(y,dest_rect.1,src_rect.1,dh,sh);
            if sy<i64::from(sy0) || sy>=i64::from(sy1) {continue;}
            let sy=sy as i32;
            if cached.as_ref().map(|(v,_)|*v)!=Some(sy) {
                let bytes=if let Some(all)=&snapshot {
                    let start=(sy-sy0) as usize*source_row_bytes;
                    all[start..start+source_row_bytes].to_vec()
                } else {io.read_bytes(address(src,sx0,sy)?,source_row_bytes).map_err(DispatchError::GuestIo)?};
                cached=Some((sy,bytes));
            }
            let source=&cached.as_ref().unwrap().1;
            let out=address(dest,dx0,y)?;
            let mut row=io.read_bytes(out,row_bytes).map_err(DispatchError::GuestIo)?;
            for (p,&sx) in row.chunks_exact_mut(pixel).zip(&columns) {
                if sx<i64::from(sx0) || sx>=i64::from(sx1) {continue;}
                let at=(sx-i64::from(sx0)) as usize*pixel;
                let sample=&source[at..at+pixel];
                if key.is_some_and(|k|k.matches(sample)) || dest_key.is_some_and(|k| !k.matches(p)) {continue;}
                p.copy_from_slice(sample);
            }
            io.write_bytes(out,&row).map_err(DispatchError::GuestIo)?;
        }
    }
    #[cfg(feature = "d3d2-gpu-test")]
    crate::hw_profile::copy_done(copy_started);
    Ok(())
}

fn ddraw_fill_rect(
    io: &mut dyn GuestIo,
    dest: &DdrawSurface,
    dest_rect: (i32, i32, i32, i32),
    color: u32,
) -> Result<(), DispatchError> {
    let bytes_per_pixel = ddraw_bpp_bytes(dest.bpp)? as usize;
    let width = (dest_rect.2 - dest_rect.0) as u32;
    let height = (dest_rect.3 - dest_rect.1) as u32;
    if width == 0 || height == 0 {
        return Ok(());
    }
    let pixel = color.to_le_bytes();
    let mut row_data = Vec::with_capacity(width as usize * bytes_per_pixel);
    for _ in 0..width {
        row_data.extend_from_slice(&pixel[..bytes_per_pixel]);
    }
    for row in 0..height {
        let dst_row = (dest_rect.1 as u32)
            .checked_add(row)
            .ok_or_else(|| DispatchError::GuestIo("fill row overflow".into()))?;
        let offset = dst_row
            .checked_mul(dest.pitch)
            .and_then(|value| {
                value.checked_add((dest_rect.0 as u32).checked_mul(bytes_per_pixel as u32)?)
            })
            .ok_or_else(|| DispatchError::GuestIo("fill offset overflow".into()))?;
        let address = dest
            .pixels
            .checked_add(offset)
            .ok_or_else(|| DispatchError::GuestIo("fill address overflow".into()))?;
        io.write_bytes(address, &row_data)
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(())
}

fn ddraw_create_surface_object(
    io: &mut dyn GuestIo,
    width: u32,
    height: u32,
    pixel_format: DdrawPixelFormat,
    caps: u32,
    caps2: u32,
    is_primary: bool,
) -> Result<(u32, DdrawSurface), DispatchError> {
    let bpp = pixel_format.bit_count;
    let pitch = ddraw_pitch(width, bpp)?;
    let size = pitch
        .checked_mul(height)
        .ok_or_else(|| DispatchError::GuestIo("surface allocation overflow".into()))?;
    if size > 64 * 1024 * 1024 {
        return Err(DispatchError::GuestIo(format!(
            "surface allocation too large: {width}x{height}x{bpp}"
        )));
    }
    let pixels = io.allocate(size).map_err(DispatchError::GuestIo)?;
    let zeros = vec![0u8; size as usize];
    io.write_bytes(pixels, &zeros)
        .map_err(DispatchError::GuestIo)?;
    let vtable = io
        .allocate((DDRAW_SURFACE_METHOD_COUNT * 4) as u32)
        .map_err(DispatchError::GuestIo)?;
    for index in 0..DDRAW_SURFACE_METHOD_COUNT {
        let entry = vtable
            .checked_add(index as u32 * 4)
            .ok_or_else(|| DispatchError::GuestIo("surface vtable overflow".into()))?;
        io.write_provider_pointer(entry, ddraw_surface_method_provider_address(index))
            .map_err(DispatchError::GuestIo)?;
    }
    let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
    io.write_u32(object, vtable)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(object.checked_add(4).unwrap(), 1)
        .map_err(DispatchError::GuestIo)?;
    Ok((
        object,
        DdrawSurface {
            width,
            height,
            pitch,
            bpp,
            pixel_format,
            caps,
            caps2,
            pixels,
            locked: false,
            lost: false,
            attached: Vec::new(),
            palette: 0,
            src_color_key: None,
            dest_color_key: None,
            is_primary,
            dc_count: 0,
        },
    ))
}

fn ddraw_release_owned_surfaces(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    owner: u32,
) -> Result<(), DispatchError> {
    let surfaces: Vec<u32> = crt
        .ddraw
        .surface_owners
        .iter()
        .filter_map(|(surface, base)| (*base == owner).then_some(*surface))
        .collect();
    for surface in surfaces {
        if crt.ddraw.surfaces.contains_key(&surface) {
            ddraw_destroy_surface_object(crt, io, surface)?;
            if crt.ddraw.d3d_surface_pins.contains(&surface) {
                crt.ddraw.surface_owners.remove(&surface);
            }
        }
    }
    Ok(())
}

fn ensure_dinput_vtables(crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<(), DispatchError> {
    if crt.dinput.interface_vtable == 0 {
        let vtable = io
            .allocate((DINPUT_INTERFACE_METHOD_COUNT * 4) as u32)
            .map_err(DispatchError::GuestIo)?;
        for index in 0..DINPUT_INTERFACE_METHOD_COUNT {
            io.write_provider_pointer(
                vtable
                    .checked_add(index as u32 * 4)
                    .ok_or_else(|| DispatchError::GuestIo("DirectInput vtable overflow".into()))?,
                dinput_interface_method_provider_address(index),
            )
            .map_err(DispatchError::GuestIo)?;
        }
        crt.dinput.interface_vtable = vtable;
    }
    if crt.dinput.device_vtable == 0 {
        let vtable = io
            .allocate((DINPUT_DEVICE_METHOD_COUNT * 4) as u32)
            .map_err(DispatchError::GuestIo)?;
        for index in 0..DINPUT_DEVICE_METHOD_COUNT {
            io.write_provider_pointer(
                vtable.checked_add(index as u32 * 4).ok_or_else(|| {
                    DispatchError::GuestIo("DirectInput device vtable overflow".into())
                })?,
                dinput_device_method_provider_address(index),
            )
            .map_err(DispatchError::GuestIo)?;
        }
        crt.dinput.device_vtable = vtable;
    }
    Ok(())
}

fn dinput_create_a(
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let output = frame.arguments.get(2).copied().unwrap_or(0);
    let version = frame.arguments.get(1).copied().unwrap_or(0);
    let outer = frame.arguments.get(3).copied().unwrap_or(0);
    if output == 0 {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    if outer != 0 {
        return Ok(ProviderReturn::U32(CLASS_E_NOAGGREGATION));
    }
    if !(0x0300..=0x0700).contains(&version) {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    ensure_dinput_vtables(crt, io)?;
    let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
    io.write_u32(object, crt.dinput.interface_vtable)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(
        object.checked_add(4).ok_or_else(|| {
            DispatchError::GuestIo("DirectInput refcount address overflow".into())
        })?,
        1,
    )
    .map_err(DispatchError::GuestIo)?;
    io.write_u32(output, object)
        .map_err(DispatchError::GuestIo)?;
    crt.dinput.interfaces.insert(object);
    if std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
        eprintln!(
            "DINPUT_CREATEA hinst={:#010x} version={version:#x} object={object:#010x}",
            frame.arguments.first().copied().unwrap_or(0)
        );
    }
    Ok(ProviderReturn::U32(DI_OK))
}

fn dinput_refcount(this: u32, delta: i32, io: &mut dyn GuestIo) -> Result<u32, DispatchError> {
    let count_address = this
        .checked_add(4)
        .ok_or_else(|| DispatchError::GuestIo("DirectInput refcount address overflow".into()))?;
    let count = io.read_u32(count_address).map_err(DispatchError::GuestIo)?;
    let next = if delta >= 0 {
        count.saturating_add(delta as u32)
    } else {
        count.saturating_sub(delta.unsigned_abs())
    };
    io.write_u32(count_address, next)
        .map_err(DispatchError::GuestIo)?;
    Ok(next)
}
