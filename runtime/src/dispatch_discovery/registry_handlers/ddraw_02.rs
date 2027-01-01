#[inline]
fn dispatch_arm_ddraw_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> {
                if std::env::var_os("RECOIL_DDRAW_METHOD_TRACE").is_some() {
                    let name = DDRAW_METHOD_NAMES
                        .get(index as usize)
                        .copied()
                        .unwrap_or("<invalid>");
                    eprintln!(
                        "DDRAW_METHOD_ENTER index={index} name={name} args={:?}",
                        frame.arguments
                    );
                }
                match index {
                    0 => {
                        let this = frame.arguments[0];
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_QUERY_INTERFACE this={this:#010x} iid={riid:02x?} output={output:#010x}"
                            );
                        }
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_ddraw1: [u8; 16] = [
                            0x80, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        let iid_ddraw2: [u8; 16] = [
                            0xe0, 0xf3, 0xa6, 0xb3, 0x43, 0x2b, 0xcf, 0x11, 0xa2, 0xde, 0x00, 0xaa,
                            0x00, 0xb9, 0x33, 0x56,
                        ];
                        #[cfg(feature = "d3d2-prototype")]
                        if cfg!(feature = "d3d2-gpu-test") && std::env::var_os("RECOIL_D3D2").is_some()
                            && riid.as_slice() == crate::d3d2::IID_D3D2.as_slice() {
                            let owner = crt.ddraw.views.get(&this).copied().unwrap_or(this);
                            let mut adapter = match crt.d3d2.take() {
                                Some(adapter) => adapter,
                                None => crate::d3d2::GuestAdapter::new(D3D2_PROVIDER_BASES).map_err(DispatchError::GuestIo)?,
                            };
                            let result = adapter.root_view(io, owner, output);
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!("D3D2_QUERY_INTERFACE owner={owner:#010x} output={output:#010x} result={result:?}");
                            }
                            crt.d3d2 = Some(adapter);
                            return result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo);
                        }
                        if riid.as_slice() == iid_ddraw2.as_slice() {
                            let existing = crt
                                .ddraw
                                .views
                                .iter()
                                .find(|(_, base)| **base == this)
                                .map(|(view, _)| *view);
                            let view = if let Some(view) = existing {
                                let count =
                                    io.read_u32(view + 4).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view + 4, count.saturating_add(1))
                                    .map_err(DispatchError::GuestIo)?;
                                view
                            } else {
                                let entries: Vec<u32> = (0..DDRAW_METHOD_COUNT)
                                    .map(ddraw2_method_provider_address)
                                    .collect();
                                let vtable = ddraw_create_vtable(io, &entries)?;
                                let view = io.allocate(8).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view, vtable).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view + 4, 1).map_err(DispatchError::GuestIo)?;
                                let base_count =
                                    io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                                io.write_u32(this + 4, base_count.saturating_add(1))
                                    .map_err(DispatchError::GuestIo)?;
                                crt.ddraw.views.insert(view, this);
                                view
                            };
                            io.write_u32(output, view).map_err(DispatchError::GuestIo)?;
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=IDirectDraw2 view={view:#010x} result=DD_OK"
                                );
                            }
                            Ok(ProviderReturn::U32(DD_OK))
                        } else if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_ddraw1.as_slice()
                        {
                            let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(this + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                            io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=IUnknown-or-IDirectDraw view={this:#010x} result=DD_OK"
                                );
                            }
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=false result=E_NOINTERFACE"
                                );
                            }
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let this = frame.arguments[0];
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_add(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(next))
                    }
                    2 => {
                        let this = frame.arguments[0];
                        let base = crt.ddraw.views.get(&this).copied();
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_sub(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        if next == 0 {
                            if let Some(base) = base {
                                crt.ddraw.views.remove(&this);
                                let _ = io.free(this);
                                let base_count =
                                    io.read_u32(base + 4).map_err(DispatchError::GuestIo)?;
                                let base_next = base_count.saturating_sub(1);
                                io.write_u32(base + 4, base_next)
                                    .map_err(DispatchError::GuestIo)?;
                                if base_next == 0 {
                                    let _ = io.free(base);
                                    ddraw_release_owned_surfaces(crt, io, base)?;
                                }
                            } else {
                                let _ = io.free(this);
                                ddraw_release_owned_surfaces(crt, io, this)?;
                            }
                        }
                        Ok(ProviderReturn::U32(next))
                    }
                    3 => Ok(ProviderReturn::U32(DD_OK)),
                    4 => {
                        let flags = frame.arguments[1];
                        let clipper_out = frame.arguments[2];
                        let outer = frame.arguments[3];
                        if outer != 0 {
                            return Ok(ProviderReturn::U32(CLASS_E_NOAGGREGATION));
                        }
                        if clipper_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let entries: Vec<u32> = (0..DDRAW_CLIPPER_METHOD_COUNT)
                            .map(ddraw_clipper_method_provider_address)
                            .collect();
                        let vtable = ddraw_create_vtable(io, &entries)?;
                        let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                        io.write_u32(object, vtable)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(object + 4, 1)
                            .map_err(DispatchError::GuestIo)?;
                        crt.ddraw.clippers.insert(
                            object,
                            DdrawClipper {
                                flags,
                                window: 0,
                                initialized: false,
                                clip_rect: None,
                            },
                        );
                        io.write_u32(clipper_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let flags = frame.arguments[1];
                        let entries_pointer = frame.arguments[2];
                        let palette_out = frame.arguments[3];
                        if entries_pointer == 0 || palette_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw = io
                            .read_bytes(entries_pointer, 256 * 4)
                            .map_err(DispatchError::GuestIo)?;
                        let entries: Vec<u32> = raw
                            .chunks_exact(4)
                            .map(|chunk| {
                                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                            })
                            .collect();
                        let addresses: Vec<u32> = (0..DDRAW_PALETTE_METHOD_COUNT)
                            .map(ddraw_palette_method_provider_address)
                            .collect();
                        let vtable = ddraw_create_vtable(io, &addresses)?;
                        let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                        io.write_u32(object, vtable)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(object + 4, 1)
                            .map_err(DispatchError::GuestIo)?;
                        crt.ddraw
                            .palettes
                            .insert(object, DdrawPalette { entries, flags });
                        crt.ddraw.palette_allocations.insert(object, vtable);
                        io.write_u32(palette_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    6 => {
                        let description = frame.arguments[1];
                        let surface_out = frame.arguments[2];
                        if description == 0 || surface_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let (width, height, pixel_format, caps, caps2, back_buffer_count) =
                            ddraw_surface_descriptor(
                                io,
                                description,
                                crt.ddraw.display_width,
                                crt.ddraw.display_height,
                                crt.ddraw.display_bpp,
                            )?;
                        let owner = crt
                            .ddraw
                            .views
                            .get(&frame.arguments[0])
                            .copied()
                            .unwrap_or(frame.arguments[0]);
                        let flags = io
                            .read_u32(description + 4)
                            .map_err(DispatchError::GuestIo)?;
                        let source_key = if flags & DDSD_CKSRCBLT != 0 {
                            Some(ddraw_read_single_color_key(io, description + 64)?)
                        } else {
                            None
                        };
                        let dest_key=if flags&DDSD_CKDESTBLT!=0 {
                            Some(ddraw_read_single_color_key(io,description+48)?)
                        } else {None};
                        let is_primary = caps & DDSCAPS_PRIMARYSURFACE != 0;
                        if is_primary && crt.ddraw.primary != 0 {
                            return Ok(ProviderReturn::U32(DDERR_PRIMARYSURFACEALREADYEXISTS));
                        }
                        let mut surface_caps = caps;
                        if is_primary && back_buffer_count > 0 {
                            surface_caps |= DDSCAPS_COMPLEX | DDSCAPS_FLIP;
                        }
                        let (object, mut surface) = ddraw_create_surface_object(
                            io,
                            width,
                            height,
                            pixel_format,
                            surface_caps,
                            caps2,
                            is_primary,
                        )?;
                        surface.src_color_key = source_key;
                        surface.dest_color_key = dest_key;
                        if is_primary && back_buffer_count > 0 {
                            let back_caps = DDSCAPS_BACKBUFFER | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
                            for _ in 0..back_buffer_count {
                                let (back_object, back_surface) = ddraw_create_surface_object(
                                    io,
                                    width,
                                    height,
                                    pixel_format,
                                    back_caps,
                                    caps2,
                                    false,
                                )?;
                                crt.ddraw.surface_allocations.insert(back_object,(back_surface.pixels,io.read_u32(back_object).map_err(DispatchError::GuestIo)?));
                                ddraw_register_surface_interface(crt, back_object);
                                crt.ddraw.surfaces.insert(back_object, back_surface);
                                crt.ddraw.surface_owners.insert(back_object, owner);
                                surface.attached.push(back_object);
                            }
                        }
                        crt.ddraw.surface_allocations.insert(object,(surface.pixels,io.read_u32(object).map_err(DispatchError::GuestIo)?));
                        ddraw_register_surface_interface(crt, object);
                        crt.ddraw.surfaces.insert(object, surface);
                        crt.ddraw.surface_owners.insert(object, owner);
                        if is_primary {
                            crt.ddraw.primary = object;
                            // A frame may have attached its menu before DirectDraw
                            // created the primary surface. Redraw those menus now
                            // that their framebuffer target exists.
                            let menu_windows = crt.window_menu.keys().copied().collect::<Vec<_>>();
                            for hwnd in menu_windows {
                                let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                            }
                        }
                        io.write_u32(surface_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    10 => Ok(ProviderReturn::U32(DD_OK)),
                    11 => {
                        let driver_caps = frame.arguments[1];
                        let hel_caps = frame.arguments[2];
                        if driver_caps == 0 && hel_caps == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let mut outputs = [(driver_caps, 0, 0), (hel_caps, DDCAPS_BLT, 0)];
                        for (address, _, size) in &mut outputs {
                            if *address != 0 {
                                *size = io.read_u32(*address).map_err(DispatchError::GuestIo)?;
                                // DX3, DX5, and DX6/DX7 DDCAPS layouts.
                                if !matches!(*size, 0x13c | 0x16c | 0x17c) {
                                    return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                                }
                            }
                        }
                        for (address, caps, size) in outputs {
                            if address != 0 {
                                let mut bytes = [0; DDCAPS_DX7_SIZE];
                                bytes[..4].copy_from_slice(&size.to_le_bytes());
                                bytes[4..8].copy_from_slice(&caps.to_le_bytes());
                                io.write_bytes(address, &bytes[..size as usize])
                                    .map_err(DispatchError::GuestIo)?;
                            }
                        }
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_GETCAPS driver_caps={driver_caps:#010x} hel_caps={hel_caps:#010x} driver_flags=0 hel_flags={DDCAPS_BLT:#x}"
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    13 | 18 => {
                        let this = frame.arguments[0];
                        let result = ddraw_surface_ready_status(crt, this);
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_SURFACE_STATUS method={index} surface={this:#010x} result={result:#010x}"
                            );
                        }
                        Ok(ProviderReturn::U32(result))
                    }
                    12 => {
                        let description = frame.arguments[1];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 108 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let (width, height, bpp) = (
                            crt.ddraw.display_width,
                            crt.ddraw.display_height,
                            crt.ddraw.display_bpp,
                        );
                        let pitch = ddraw_pitch(width, bpp)?;
                        ddraw_write_desc_fields(
                            io,
                            description,
                            size,
                            DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH | DDSD_PIXELFORMAT,
                            height,
                            width,
                            pitch,
                            ddraw_default_pixel_format(bpp),
                            None,
                            0,
                            0,
                        )?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    13 => {
                        let number = frame.arguments[1];
                        if number != 0 {
                            io.write_u32(number, 0).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    15 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 60).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    16 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    17 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 1).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    19 => {
                        crt.ddraw.display_width = 1024;
                        crt.ddraw.display_height = 768;
                        crt.ddraw.display_bpp = 16;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    20 => {
                        crt.ddraw.cooperative_level = frame.arguments[2];
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    21 => {
                        let (width, height, bpp) =
                            (frame.arguments[1], frame.arguments[2], frame.arguments[3]);
                        if width == 0
                            || height == 0
                            || width > 4096
                            || height > 4096
                            || !matches!(bpp, 8 | 16 | 24 | 32)
                        {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        crt.ddraw.display_width = width;
                        crt.ddraw.display_height = height;
                        crt.ddraw.display_bpp = bpp;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    22 => Ok(ProviderReturn::U32(DD_OK)),
                    23 => {
                        let total = frame.arguments[2];
                        let free = frame.arguments[3];
                        let memory = 16 * 1024 * 1024u32;
                        if total != 0 {
                            io.write_u32(total, memory)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        if free != 0 {
                            io.write_u32(free, memory).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => {
                        let name = DDRAW_METHOD_NAMES
                            .get(index as usize)
                            .copied()
                            .unwrap_or("<invalid>");
                        Err(DispatchError::GuestIo(format!(
                            "unimplemented IDirectDraw method #{index} ({name})"
                        )))
                    }
                }
            }

#[inline]
fn dispatch_arm_ddraw_clipper_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> {
                ddraw_clipper_method(index as usize, frame, crt, io)
            }
