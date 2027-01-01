#[inline]
fn dispatch_surface_slot_16(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let flags = frame.arguments[1];
                        let key_pointer = frame.arguments[2];
                        if key_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let key = if flags & (DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY) != 0 {
                            surface.src_color_key
                        } else if flags & (DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY) != 0 {
                            surface.dest_color_key
                        } else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let Some(key) = key else {
                            return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));
                        };
                        io.write_u32(key_pointer, key)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(key_pointer + 4, key)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_17(this: u32, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.lost {
                            return Ok(ProviderReturn::U32(DDERR_SURFACELOST));
                        }
                        if surface.locked {
                            return Ok(ProviderReturn::U32(DDERR_SURFACEBUSY));
                        }
                        let hdc = ddraw_surface_get_dc(crt, io, base)?;
                        io.write_u32(output, hdc).map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            let surface = &crt.ddraw.surfaces[&base];
                            eprintln!(
                                "DDRAW_SURFACE_GETDC surface={this:#010x} hdc={hdc:#010x} width={} height={} bpp={} pitch={} refs={}",
                                surface.width,
                                surface.height,
                                surface.bpp,
                                surface.pitch,
                                surface.dc_count
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_19(this: u32, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let x_output = frame.arguments[1];
                        let y_output = frame.arguments[2];
                        if x_output == 0 || y_output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let (x, y) = crt
                            .ddraw
                            .overlay_positions
                            .get(&this)
                            .copied()
                            .unwrap_or((0, 0));
                        io.write_u32(x_output, x as u32)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(y_output, y as u32)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_20(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.palette == 0 {
                            return Ok(ProviderReturn::U32(DDERR_NOPALETTEATTACHED));
                        }
                        let count = io
                            .read_u32(surface.palette + 4)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(surface.palette + 4, count.saturating_add(1))
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(output, surface.palette)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_21(index: u8, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let format_pointer = frame.arguments[1];
                        if format_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let size = io
                            .read_u32(format_pointer)
                            .map_err(DispatchError::GuestIo)?;
                        if size < 32 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let format = ddraw_pixel_format(surface.pixel_format);
                        for (index, value) in format.iter().enumerate() {
                            io.write_u32(format_pointer + 4 + index as u32 * 4, *value)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_22(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let description = frame.arguments[1];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 108 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        ddraw_write_desc_fields(
                            io,
                            description,
                            size,
                            DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PITCH | DDSD_PIXELFORMAT
                                | if surface.src_color_key.is_some() {DDSD_CKSRCBLT} else {0}
                                | if surface.dest_color_key.is_some() {DDSD_CKDESTBLT} else {0},
                            surface.height,
                            surface.width,
                            surface.pitch,
                            surface.pixel_format,
                            None,
                            surface.caps,
                            surface.caps2,
                        )?;
                        for (offset,key) in [(48,surface.dest_color_key),(64,surface.src_color_key)] {
                            if let Some(key)=key {
                                io.write_u32(description+offset,key).map_err(DispatchError::GuestIo)?;
                                io.write_u32(description+offset+4,key).map_err(DispatchError::GuestIo)?;
                            }
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_24(base: u32, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { match crt.ddraw.surfaces.get(&base) {
                        None => Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT)),
                        Some(surface) if surface.lost => Ok(ProviderReturn::U32(DDERR_SURFACELOST)),
                        Some(_) => Ok(ProviderReturn::U32(DD_OK)),
                    } }

#[inline]
fn dispatch_surface_slot_25(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let rect_pointer = frame.arguments[1];
                        let description = frame.arguments[2];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.locked {
                            return Ok(ProviderReturn::U32(DDERR_SURFACEBUSY));
                        }
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 40 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)?;
                        let (left, top) = match ddraw_rect_bounds(io, rect_pointer)? {
                            Some((l, t, r, b)) => {
                                if l < 0
                                    || t < 0
                                    || r > surface.width as i32
                                    || b > surface.height as i32
                                    || r <= l
                                    || b <= t
                                {
                                    return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                                }
                                (l as u32, t as u32)
                            }
                            None => (0, 0),
                        };
                        let offset = top
                            .checked_mul(surface.pitch)
                            .and_then(|value| value.checked_add(left.checked_mul(bytes_per_pixel)?))
                            .ok_or_else(|| {
                                DispatchError::GuestIo("Lock surface offset overflow".into())
                            })?;
                        let pixels = surface.pixels.checked_add(offset).ok_or_else(|| {
                            DispatchError::GuestIo("Lock surface address overflow".into())
                        })?;
                        let flags = io
                            .read_u32(description + 4)
                            .map_err(DispatchError::GuestIo)?
                            | DDSD_PITCH
                            | DDSD_LPSURFACE
                            | DDSD_HEIGHT
                            | DDSD_WIDTH;
                        io.write_u32(description + 4, flags)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 8, surface.height)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 12, surface.width)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 16, surface.pitch)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 36, pixels)
                            .map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_UI_TRACE").is_some() && composition_trace_screen(&surface) {
                            static UI_LOCK_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_LOCK_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 512 {
                                let gen = crt.ddraw.primary_copies;
                                let parent = if frame.return_address == 0x4a8085 {
                                    frame.argument_base.checked_add(0x20).and_then(|a| io.read_u32(a).ok())
                                } else { None };
                                eprintln!("UI_SURFACE_LOCK gen={gen} caller={:#x} parent={parent:x?} surface={base:#x} size={}x{} pitch={} pixels={:#x}",frame.return_address,surface.width,surface.height,surface.pitch,surface.pixels);
                                composition_trace_surface(io,"UI_LOCK",gen,base,&surface,None);
                            }
                        }
                        surface.locked = true;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_26(this: u32, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let hdc = frame.arguments[1];
                        let result = ddraw_surface_release_dc(crt, io, base, hdc)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            let refs = crt
                                .ddraw
                                .surfaces
                                .get(&this)
                                .map(|surface| surface.dc_count)
                                .unwrap_or(0);
                            eprintln!(
                                "DDRAW_SURFACE_RELEASEDC surface={this:#010x} hdc={hdc:#010x} result={result:#010x} refs={refs}"
                            );
                        }
                        Ok(ProviderReturn::U32(result))
                    }

#[inline]
fn dispatch_surface_slot_27(base: u32, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        surface.lost = false;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_28(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let clipper = frame.arguments[1];
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let old_clipper = crt.ddraw.surface_clippers.get(&base).copied();
                        if clipper != 0 && !crt.ddraw.clippers.contains_key(&clipper) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if old_clipper == Some(clipper) && clipper != 0 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if clipper == 0 {
                            crt.ddraw.surface_clippers.remove(&base);
                        } else {
                            ddraw_clipper_addref(io, clipper)?;
                            crt.ddraw.surface_clippers.insert(base, clipper);
                        }
                        if let Some(old_clipper) = old_clipper {
                            ddraw_clipper_release(crt, io, old_clipper)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_29(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let flags = frame.arguments[1];
                        let key_pointer = frame.arguments[2];
                        let key = if key_pointer == 0 { None } else {
                            Some(ddraw_read_single_color_key(io, key_pointer)?)
                        };
                        let key_flags =
                            DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY | DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY;
                        if flags & key_flags == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if flags & (DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY) != 0 {
                            surface.src_color_key = key;
                        }
                        if flags & (DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY) != 0 {
                            surface.dest_color_key = key;
                        }
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_30(base: u32, frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                        let x = frame.arguments[1] as i32;
                        let y = frame.arguments[2] as i32;
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        crt.ddraw.overlay_positions.insert(base, (x, y));
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_31(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let palette = frame.arguments[1];
                        if palette != 0 && !crt.ddraw.palettes.contains_key(&palette) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let old = surface.palette;
                        if old == palette {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if palette != 0 {
                            let count = io.read_u32(palette + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(palette + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                        }
                        surface.palette = palette;
                        crt.ddraw.surfaces.insert(base, surface);
                        if old != 0 {
                            ddraw_palette_release(crt, io, old)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_32(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if std::env::var_os("RECOIL_UI_TRACE").is_some() && composition_trace_screen(&surface) {
                            static UI_LOCK_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_LOCK_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 512 {
                                let gen = crt.ddraw.primary_copies;
                                let parent = if frame.return_address == 0x4a80ce {
                                    frame.argument_base.checked_add(0xc).and_then(|a| io.read_u32(a).ok())
                                } else { None };
                                eprintln!("UI_SURFACE_UNLOCK gen={gen} caller={:#x} parent={parent:x?} surface={base:#x} size={}x{} pitch={} pixels={:#x}",frame.return_address,surface.width,surface.height,surface.pitch,surface.pixels);
                                composition_trace_surface(io,"UI_UNLOCK",gen,base,&surface,None);
                            }
                        }
                        surface.locked = false;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_33_34_35(base: u32, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        // Overlay composition is not used by the software GameZ
                        // path. Preserve a successful no-op for these legacy calls.
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_37_38(index: u8, base: u32, frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                        if frame.arguments[1] != 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.lost {
                            return Ok(ProviderReturn::U32(DDERR_SURFACELOST));
                        }
                        if surface.caps & DDSCAPS_SYSTEMMEMORY == 0 || surface.is_primary {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        // The software backing remains resident in guest RAM.
                        // Track nested locks which affect PageUnlock results.
                        let locks = &mut crt.ddraw.surface_page_locks;
                        if index == 37 {
                            let count = locks.entry(base).or_default();
                            let Some(next) = count.checked_add(1) else {
                                return Ok(ProviderReturn::U32(DDERR_CANTPAGELOCK));
                            };
                            *count = next;
                        } else {
                            let Some(count) = locks.get_mut(&base) else {
                                return Ok(ProviderReturn::U32(DDERR_NOTPAGELOCKED));
                            };
                            *count -= 1;
                            if *count == 0 {
                                locks.remove(&base);
                            }
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_unsupported(index: u8) -> Result<ProviderReturn, DispatchError> { Err(DispatchError::GuestIo(format!(
                        "unimplemented IDirectDrawSurface method #{index}"
                    ))) }
