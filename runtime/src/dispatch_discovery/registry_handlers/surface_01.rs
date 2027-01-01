#[inline]
fn dispatch_surface_slot_0(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_surface1: [u8; 16] = [
                            0x81, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        let iid_surface2: [u8; 16] = [
                            0x85, 0x58, 0x80, 0x57, 0xec, 0x6e, 0xcf, 0x11, 0x94, 0x41, 0xa8, 0x23,
                            0x03, 0xc1, 0x0e, 0x27,
                        ];
                        let iid_surface3: [u8; 16] = [
                            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa,
                            0x00, 0xb8, 0xdf, 0xbb,
                        ];
                        let iid_surface4: [u8; 16] = [
                            0x30, 0x86, 0x2b, 0x0b, 0x35, 0xad, 0xd0, 0x11, 0x8e, 0xa6, 0x00, 0x60,
                            0x97, 0x97, 0xea, 0x5b,
                        ];
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        #[cfg(feature = "d3d2-prototype")]
                        if riid.as_slice() == crate::d3d2::IID_TEXTURE2.as_slice() && crt.d3d2.is_some() {
                            let mut adapter = crt.d3d2.take().unwrap();
                            let result = adapter.texture_view(io, crt, base, output);
                            crt.d3d2 = Some(adapter);
                            return result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo);
                        }
                        let version = if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_surface1.as_slice()
                        {
                            Some(1)
                        } else if riid.as_slice() == iid_surface2.as_slice() {
                            Some(2)
                        } else if riid.as_slice() == iid_surface3.as_slice() {
                            Some(3)
                        } else if riid.as_slice() == iid_surface4.as_slice() {
                            Some(4)
                        } else {
                            None
                        };
                        if let Some(version) = version {
                            let interface = ddraw_surface_interface_handle(crt, io, base, version)?;
                            ddraw_surface_addref_interface(io, interface)?;
                            io.write_u32(output, interface)
                                .map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }

#[inline]
fn dispatch_surface_slot_1(this: u32, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let count = ddraw_surface_addref_interface(io, this)?;
                        Ok(ProviderReturn::U32(count))
                    }

#[inline]
fn dispatch_surface_slot_2(this: u32, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let count = ddraw_surface_release_interface(crt, io, this)?;
                        Ok(ProviderReturn::U32(count))
                    }

#[inline]
fn dispatch_surface_slot_3(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let attachment = frame.arguments[1];
                        let attachment_base = ddraw_surface_base_or_self(crt, attachment);
                        if !crt.ddraw.surfaces.contains_key(&base)
                            || !crt.ddraw.surfaces.contains_key(&attachment_base)
                        {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        if let Some(surface) = crt.ddraw.surfaces.get_mut(&base) {
                            if !surface.attached.contains(&attachment_base) {
                                surface.attached.push(attachment_base);
                            }
                        }
                        ddraw_surface_addref_interface(io, attachment)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_5(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let dest_rect_pointer = frame.arguments[1];
                        let src_handle = frame.arguments[2];
                        let src_handle = ddraw_surface_base_or_self(crt, src_handle);
                        let src_rect_pointer = frame.arguments[3];
                        let flags = frame.arguments[4];
                        let fx_pointer = frame.arguments[5];
                        if frame.return_address == 0x004a_6b0d
                            && std::env::var_os("RECOIL_HUD_TRACE").is_some()
                        {
                            let src_rect = ddraw_rect_bounds(io, src_rect_pointer);
                            let dest_rect = ddraw_rect_bounds(io, dest_rect_pointer);
                            let key = crt
                                .ddraw
                                .surfaces
                                .get(&src_handle)
                                .and_then(|src| src.src_color_key);
                            eprintln!("HUD_BLT_REQUEST src={src_handle:#x} dest={base:#x} flags={flags:#x} configured_key={key:x?} src_rect={src_rect:?} dest_rect={dest_rect:?}");
                        }

                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let allowed_flags = DDBLT_WAIT
                            | DDBLT_DONOTWAIT
                            | DDBLT_ASYNC
                            | DDBLT_COLORFILL
                            | DDBLT_DEPTHFILL
                            | DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE;
                        if flags & !allowed_flags != 0 {
                            return Err(DispatchError::GuestIo(format!(
                                "unimplemented DDBLT flags {flags:#010x}"
                            )));
                        }
                        if (flags & DDBLT_KEYSRC != 0 && flags & DDBLT_KEYSRCOVERRIDE !=0)
                            || (flags & DDBLT_KEYDEST !=0 && flags & DDBLT_KEYDESTOVERRIDE !=0) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw_dest = ddraw_rect_bounds(io, dest_rect_pointer)?;
                        let dest_rect = ddraw_clamp_rect(
                            raw_dest.unwrap_or((0, 0, dest.width as i32, dest.height as i32)),
                            &dest,
                        );
                        if dest_rect.2 <= dest_rect.0 || dest_rect.3 <= dest_rect.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if flags & DDBLT_DEPTHFILL != 0 {
                            if fx_pointer == 0 || src_handle != 0 || flags & (DDBLT_COLORFILL | DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE) != 0 || dest.caps & DDSCAPS_ZBUFFER == 0 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let size=io.read_u32(fx_pointer).map_err(DispatchError::GuestIo)?;
                            if size < 84 { return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)); }
                            let depth=io.read_u32(fx_pointer+80).map_err(DispatchError::GuestIo)?;
                            ddraw_fill_rect(io,&dest,dest_rect,depth)?;
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if flags & DDBLT_COLORFILL != 0 {
                            if fx_pointer == 0 || src_handle != 0 || flags & (DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE) != 0 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let fx_size =
                                io.read_u32(fx_pointer).map_err(DispatchError::GuestIo)?;
                            // PE32 DDBLTFX shares the DWORD at +80 between
                            // dwFillColor and dwFillDepth. +48 is the Z-source
                            // union, not a color (and retail leaves it unset).
                            if fx_size < 84 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let Some(fill_pointer)=fx_pointer.checked_add(80) else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            let color = io
                                .read_u32(fill_pointer)
                                .map_err(DispatchError::GuestIo)?;
                            let gen = crt.ddraw.primary_copies;
                            let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                            if trace {
                                eprintln!("COMPOSITION stage=COLORFILL gen={gen} color={color:#x} caller={:#010x}", frame.return_address);
                                composition_trace_surface(io, "COLORFILL_BEFORE", gen, base, &dest, Some(dest_rect));
                            }
                            ddraw_fill_rect(io, &dest, dest_rect, color)?;
                            if trace {
                                composition_trace_surface(io, "COLORFILL_AFTER", gen, base, &dest, Some(dest_rect));
                            }
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if src_handle == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(src) = crt.ddraw.surfaces.get(&src_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&src);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let raw_src = ddraw_rect_bounds(io, src_rect_pointer)?;
                        let src_rect = ddraw_clamp_rect(
                            raw_src.unwrap_or((0, 0, src.width as i32, src.height as i32)),
                            &src,
                        );
                        if src_rect.2 <= src_rect.0 || src_rect.3 <= src_rect.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        let source_key = if flags & DDBLT_KEYSRCOVERRIDE !=0 {
                            let Some(key)=ddraw_effect_key(io,fx_pointer,92,src.bpp)? else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            Some(key)
                        } else if flags & DDBLT_KEYSRC != 0 {
                            let Some(key) = src.src_color_key else {
                                return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));
                            };
                            Some(BltColorKey::single(key))
                        } else {
                            None
                        };
                        let dest_key=if flags&DDBLT_KEYDESTOVERRIDE!=0 {
                            let Some(key)=ddraw_effect_key(io,fx_pointer,84,dest.bpp)? else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            Some(key)
                        } else if flags&DDBLT_KEYDEST!=0 {
                            let Some(key)=dest.dest_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(BltColorKey::single(key))
                        } else {None};
                        if std::env::var_os("RECOIL_HUD_TRACE").is_some()
                            && (frame.return_address == 0x004a_6b0d || src.width <= 256 && src.height <= 64 || source_key.is_some() || (src.width >= 320 && src.height <= 160))
                        {
                            eprintln!("HUD_BLT gen={} return={:#x} src={src_handle:#x} src_size={}x{} src_pixels={:#x} src_pitch={} dest={base:#x} dst_size={}x{} dest_pixels={:#x} dest_pitch={} flags={flags:#x} key={source_key:x?} src_rect={src_rect:?} dest_rect={dest_rect:?}", crt.ddraw.primary_copies, frame.return_address, src.width, src.height, src.pixels, src.pitch, dest.width, dest.height, dest.pixels, dest.pitch);
                        }
                        // Reuse the verified wrapper owner for text-sprite
                        // exclusion and diagnostics, without stack reads at
                        // retail/default scale on the normal hot path.
                        let trace_ui=frame.return_address==0x004a_6b0d && composition_trace_screen(&dest)
                            && std::env::var_os("RECOIL_UI_TRACE").is_some();
                        let (parent,origin)=if frame.return_address==0x004a_6b0d
                            && composition_trace_screen(&dest) && (trace_ui || crt.retail_ui_scale>100)
                        {
                            retail_sprite_origin(io,frame)
                        } else {(None,None)};
                        if frame.return_address==0x004a_6b0d && trace_ui && composition_trace_screen(&dest) {
                            static UI_ORIGIN_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_ORIGIN_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<512 {
                                eprintln!("UI_SPRITE_ORIGIN gen={} parent={parent:x?} origin={origin:x?} src_size={}x{} src={src_rect:?} dst={raw_dest:?}",crt.ddraw.primary_copies,src.width,src.height);
                            }
                        }
                        // Experimental sprite-only scaling: never scale fills, world vertices,
                        // offscreen targets or already-clipped source rectangles.
                        let mut raw_dest = raw_dest;
                        if let Some(rect) = raw_dest {
                            let transformed = retail_fallback_sprite_rect(
                                crt.retail_ui_scale, frame.return_address, origin,
                                base == src_handle, &src, &dest, raw_src, rect,
                            );
                            if let Some(scaled) = transformed {
                                raw_dest = Some(scaled);
                                if trace_ui {
                                    eprintln!("UI_SCALE_BLT scale={} old={rect:?} new={raw_dest:?}",crt.retail_ui_scale);
                                }
                            }
                        }
                        let dest_rect = ddraw_clamp_rect(raw_dest.unwrap_or((0,0,dest.width as i32,dest.height as i32)), &dest);
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                        if trace {
                            eprintln!("COMPOSITION stage=BLT gen={gen} src={src_handle:#010x} dst={base:#010x} flags={flags:#x} key={source_key:x?} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "BLT_SOURCE", gen, src_handle, &src, Some(src_rect));
                            composition_trace_surface(io, "BLT_BEFORE", gen, base, &dest, Some(dest_rect));
                        }
                        ddraw_copy_rect_keys(io, &dest,
                            raw_dest.unwrap_or((0,0,dest.width as i32,dest.height as i32)),
                            &src,raw_src.unwrap_or((0,0,src.width as i32,src.height as i32)),source_key,dest_key)?;
                        if trace {
                            composition_trace_surface(io, "BLT_AFTER", gen, base, &dest, Some(dest_rect));
                        }
                        if base == crt.ddraw.primary && base != src_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_7(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let x = frame.arguments[1] as i32;
                        let y = frame.arguments[2] as i32;
                        let src_handle = frame.arguments[3];
                        let src_handle = ddraw_surface_base_or_self(crt, src_handle);
                        let src_rect_pointer = frame.arguments[4];
                        let flags = frame.arguments[5];
                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        if flags & !(DDBLTFAST_WAIT | DDBLTFAST_DONOTWAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
                            return Err(DispatchError::GuestIo(format!(
                                "unimplemented BltFast flags {flags:#010x}"
                            )));
                        }
                        if src_handle == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(src) = crt.ddraw.surfaces.get(&src_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&src);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let raw_src = ddraw_rect_bounds(io, src_rect_pointer)?;
                        let src_rect=raw_src.unwrap_or((0,0,src.width as i32,src.height as i32));
                        let width=i64::from(src_rect.2)-i64::from(src_rect.0);
                        let height=i64::from(src_rect.3)-i64::from(src_rect.1);
                        if width<=0 || height<=0 {return Ok(ProviderReturn::U32(DD_OK));}
                        let (Ok(right),Ok(bottom))=(i32::try_from(i64::from(x)+width),i32::try_from(i64::from(y)+height)) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let dest_rect=(x,y,right,bottom);
                        if std::env::var_os("RECOIL_UI_TRACE").is_some()
                            && composition_trace_screen(&dest) && base != src_handle
                        {
                            static UI_FAST_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_FAST_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 1024 {
                                eprintln!("UI_FAST_CANDIDATE gen={} caller={:#x} src_size={}x{} dst_size={}x{} src={src_rect:?} dst={dest_rect:?}",crt.ddraw.primary_copies,frame.return_address,src.width,src.height,dest.width,dest.height);
                            }
                        }
                        let clipped=ddraw_clamp_rect(dest_rect,&dest);
                        let clipped_src=ddraw_clamp_rect(src_rect,&src);
                        if clipped.2<=clipped.0 || clipped.3<=clipped.1 || clipped_src.2<=clipped_src.0 || clipped_src.3<=clipped_src.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        let source_key=if flags&DDBLTFAST_SRCCOLORKEY!=0 {
                            let Some(key)=src.src_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(key)
                        } else {None};
                        let dest_key=if flags&DDBLTFAST_DESTCOLORKEY!=0 {
                            let Some(key)=dest.dest_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(key)
                        } else {None};
                        if std::env::var_os("RECOIL_HUD_TRACE").is_some()
                            && (frame.return_address == 0x004a_6b0d || source_key.is_some() || src.height <= 160)
                        {
                            eprintln!("HUD_BLTFAST caller={:#x} src_size={}x{} dst_size={}x{} src_rect={src_rect:?} dest_rect={dest_rect:?} key={source_key:x?}", frame.return_address, src.width, src.height, dest.width, dest.height);
                        }
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                        if trace {
                            eprintln!("COMPOSITION stage=BLTFAST gen={gen} src={src_handle:#010x} dst={base:#010x} flags={flags:#x} key={source_key:x?} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "BLTFAST_SOURCE", gen, src_handle, &src, Some(clipped_src));
                            composition_trace_surface(io, "BLTFAST_BEFORE", gen, base, &dest, Some(clipped));
                        }
                        ddraw_copy_rect(io, &dest, dest_rect, &src, src_rect, source_key,dest_key)?;
                        if trace {
                            composition_trace_surface(io, "BLTFAST_AFTER", gen, base, &dest, Some(clipped));
                        }
                        if base == crt.ddraw.primary && base != src_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_11(base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let target = frame.arguments[1];
                        let target = ddraw_surface_base_or_self(crt, target);
                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let source_handle = if target != 0 {
                            if target == base {
                                return Ok(ProviderReturn::U32(DD_OK));
                            }
                            if !dest.attached.contains(&target) {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            target
                        } else if let Some(&first) = dest.attached.first() {
                            first
                        } else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let Some(source) = crt.ddraw.surfaces.get(&source_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&source);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let dest_rect = (0, 0, dest.width as i32, dest.height as i32);
                        let src_rect = (0, 0, source.width as i32, source.height as i32);
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_sample(gen, true);
                        if trace {
                            eprintln!("COMPOSITION stage=FLIP gen={gen} src={source_handle:#010x} dst={base:#010x} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "FLIP_SOURCE", gen, source_handle, &source, Some(src_rect));
                            composition_trace_surface(io, "FLIP_BEFORE", gen, base, &dest, Some(dest_rect));
                        }
                        #[cfg(feature = "d3d2-gpu-test")]
                        crate::hw_profile::begin_flip();
                        ddraw_copy_rect(io, &dest, dest_rect, &source, src_rect, None,None)?;
                        if base == crt.ddraw.primary && base != source_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        #[cfg(feature = "d3d2-gpu-test")]
                        crate::hw_profile::finish_flip(base == crt.ddraw.primary);
                        if trace {
                            composition_trace_surface(io, "FLIP_AFTER", gen, base, &dest, Some(dest_rect));
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_12(this: u32, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let caps_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if caps_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let required = io.read_u32(caps_pointer).map_err(DispatchError::GuestIo)?;
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let found = surface.attached.iter().copied().find(|handle| {
                            crt.ddraw
                                .surfaces
                                .get(handle)
                                .is_some_and(|candidate| (candidate.caps & required) == required)
                        });
                        match found {
                            Some(handle) => {
                                let version = ddraw_surface_interface_version(crt, this);
                                let interface =
                                    ddraw_surface_interface_handle(crt, io, handle, version)?;
                                ddraw_surface_addref_interface(io, interface)?;
                                io.write_u32(output, interface)
                                    .map_err(DispatchError::GuestIo)?;
                                Ok(ProviderReturn::U32(DD_OK))
                            }
                            None => Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)),
                        }
                    }

#[inline]
fn dispatch_surface_slot_14(this: u32, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let caps_pointer = frame.arguments[1];
                        if caps_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        // Surface versions 1–3 take a one-DWORD DDSCAPS;
                        // version 4 takes a four-DWORD DDSCAPS2. Writing caps2
                        // through the old ABI corrupts the caller's next word.
                        let mut caps=[0u8;16];
                        caps[..4].copy_from_slice(&surface.caps.to_le_bytes());
                        caps[4..8].copy_from_slice(&surface.caps2.to_le_bytes());
                        let size=if ddraw_surface_interface_version(crt,this)>=4 {16}else{4};
                        io.write_bytes(caps_pointer,&caps[..size])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }

#[inline]
fn dispatch_surface_slot_15(this: u32, base: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let clipper = crt.ddraw.surface_clippers.get(&base).copied().unwrap_or(0);
                        io.write_u32(output, clipper)
                            .map_err(DispatchError::GuestIo)?;
                        if clipper == 0 {
                            return Ok(ProviderReturn::U32(DDERR_NOCLIPPERATTACHED));
                        }
                        ddraw_clipper_addref(io, clipper)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_SURFACE_GETCLIPPER surface={this:#010x} clipper={clipper:#010x}"
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
