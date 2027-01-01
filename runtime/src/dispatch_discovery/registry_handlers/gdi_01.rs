#[inline]
fn dispatch_arm_gdi_get_stock_object(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let index = frame.arguments[0] as i32;
                let handle = if let Some(handle) = crt.stock_gdi_objects.get(&index).copied() {
                    handle
                } else {
                    let handle = gdi_next_handle(crt);
                    crt.stock_gdi_objects.insert(index, handle);
                    let object = match index {
                        0 => GdiObject::Brush(0x00ff_ffff), // WHITE_BRUSH
                        1 => GdiObject::Brush(0x00c0_c0c0), // LTGRAY_BRUSH
                        2 => GdiObject::Brush(0x0080_8080), // GRAY_BRUSH
                        3 => GdiObject::Brush(0x0040_4040), // DKGRAY_BRUSH
                        4 => GdiObject::Brush(0x0000_0000), // BLACK_BRUSH
                        5 => GdiObject::Brush(u32::MAX),    // NULL_BRUSH / HOLLOW_BRUSH
                        10 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "Terminal".into(),
                        }), // OEM_FIXED_FONT
                        11 | 16 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "Courier New".into(),
                        }), // ANSI_FIXED_FONT / SYSTEM_FIXED_FONT
                        12 | 13 | 14 | 17 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "MS Sans Serif".into(),
                        }), // ANSI_VAR_FONT / SYSTEM_FONT / DEVICE_DEFAULT_FONT / DEFAULT_GUI_FONT
                        _ => GdiObject::Other,
                    };
                    crt.gdi_objects.insert(handle, object);
                    handle
                };
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_create_solid_brush(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let color = frame.arguments[0] & 0x00ff_ffff;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(handle, GdiObject::Brush(color));
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_load_bitmap_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let module = frame.arguments[0];
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let key = ResourceKey::from_guest(io, frame.arguments[1])?;
                let Some((data_rva, size)) = find_pe_resource(io, base, &ResourceKey::Id(2), &key)?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                if !(40..=64*1024*1024).contains(&size) {
                    crt.last_error=13;return Ok(ProviderReturn::U32(0));
                }
                let data = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("bitmap resource overflow".into()))?;
                let raw = io
                    .read_bytes(data, size as usize)
                    .map_err(DispatchError::GuestIo)?;
                let (width,height,output)=match gdi_decode_bitmap_resource(&raw){
                    Ok(v)=>v,Err(_)=>{crt.last_error=13;return Ok(ProviderReturn::U32(0));}
                };
                let pixels=io.allocate(output.len() as u32).map_err(DispatchError::GuestIo)?;
                if let Err(error)=io.write_bytes(pixels,&output){
                    io.free(pixels).map_err(DispatchError::GuestIo)?;
                    return Err(DispatchError::GuestIo(error));
                }
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Bitmap(GdiBitmap {
                        width,
                        height,
                        bpp: 32,
                        pixels,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_create_object(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_select_object(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_delete_object(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(gdi_delete_object(
                    io, crt, handle,
                )?)))
            }

#[inline]
fn dispatch_arm_gdi_delete_dc(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(gdi_delete_dc(crt, handle))))
            }

#[inline]
fn dispatch_arm_gdi_create_compatible_dc(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd: 0,
                        is_window_dc: false,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_create_compatible_bitmap(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let width = frame.arguments[1] as i32;
                let height = frame.arguments[2] as i32;
                if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
                    return Ok(ProviderReturn::U32(0));
                }
                let size = (width as u32) * (height as u32) * 4;
                let pixels = io.allocate(size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pixels, &vec![0u8; size as usize])
                    .map_err(DispatchError::GuestIo)?;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Bitmap(GdiBitmap {
                        width,
                        height,
                        bpp: 32,
                        pixels,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_create_font(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let is_indirect = frame.arguments.len() == 1;
                let (mut height, mut width, mut weight, italic, charset, face) = if is_indirect {
                    let pointer = frame.arguments[0];
                    if pointer == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let raw = io.read_bytes(pointer, 60).map_err(DispatchError::GuestIo)?;
                    let height = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                    let width = i32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
                    let weight = i32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
                    let italic = raw[20] != 0;
                    let end = raw[28..60].iter().position(|b| *b == 0).unwrap_or(32);
                    let face = String::from_utf8_lossy(&raw[28..28 + end]).into_owned();
                    (height, width, weight, italic, raw[23], face)
                } else {
                    let face_pointer = frame.arguments[13];
                    let face = if face_pointer != 0 {
                        read_guest_ascii(io, face_pointer)?
                    } else {
                        String::new()
                    };
                    (
                        frame.arguments[0] as i32,
                        frame.arguments[1] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5] != 0,
                        frame.arguments[8] as u8,
                        face,
                    )
                };
                if height == 0 {
                    height = 16;
                }
                if weight == 0 {
                    weight = 400;
                }
                let original=(height,width);
                let font_scale=retail_text_effective_scale(io,frame,is_indirect,crt.retail_ui_scale);
                let font_scale=retail_explicit_text_wrap_scale(io,crt,frame,is_indirect,font_scale,original);
                (height,width)=retail_text_font_dimensions(frame.return_address,is_indirect,font_scale,height,width);
                if (original!=(height,width) || font_scale!=crt.retail_ui_scale) && gdi_font_trace() {
                    eprintln!("UI_FONT_SCALE caller={:#x} scale={} original={original:?} effective=({height},{width})",frame.return_address,font_scale);
                }
                let handle = gdi_next_handle(crt);
                if gdi_font_trace() {
                    eprintln!("HUD_FONT_CREATE caller={:#x} font={handle:#x} face={face:?} height={height} width={width} weight={weight} italic={italic} charset={charset}",frame.return_address);
                }
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Font(GdiFont {
                        height,
                        width,
                        weight,
                        italic,
                        charset,
                        facename: face,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_gdi_get_object(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::U32(gdi_get_object(io,crt,frame.arguments[0],frame.arguments[1],frame.arguments[2])?))
            }

#[inline]
fn dispatch_arm_gdi_select_object_semantic(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let object = frame.arguments[1];
                let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0));
                };
                let mut updated = dc;
                let old = match crt.gdi_objects.get(&object) {
                    Some(GdiObject::Bitmap(_)) => {
                        let previous = updated.bitmap;
                        updated.bitmap = object;
                        previous
                    }
                    Some(GdiObject::Font(_)) => {
                        let previous = updated.font;
                        updated.font = object;
                        if gdi_font_trace() {
                            eprintln!("HUD_FONT_SELECT caller={:#x} hdc={hdc:#x} font={object:#x}",frame.return_address);
                        }
                        previous
                    }
                    Some(GdiObject::Brush(_)) => {
                        crt.gdi_dc_brushes.insert(hdc, object).unwrap_or(0)
                    }
                    Some(GdiObject::Other) => 0,
                    _ => return Ok(ProviderReturn::U32(0)),
                };
                crt.gdi_objects.insert(hdc, GdiObject::Dc(updated));
                Ok(ProviderReturn::U32(old))
            }

#[inline]
fn dispatch_arm_gdi_get_device_caps(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                if !matches!(crt.gdi_objects.get(&hdc), Some(GdiObject::Dc(_))) {
                    return Ok(ProviderReturn::U32(0));
                }
                let index = frame.arguments[1];
                let value = match index {
                    8 | 10 => 1024, // HORZRES/VERTRES
                    12 => 32,       // BITSPIXEL
                    14 => 1,        // PLANES
                    30 => 256,      // PALETTESIZE
                    38 => if gdi_system_palette(crt,hdc).is_some(){0x100}else{0}, // RC_PALETTE
                    104 => gdi_system_palette(crt,hdc).map_or(0,|p|p.len() as u32), // SIZEPALETTE
                    88 | 90 => 96,  // LOGPIXELSX/Y
                    _ => 0,
                };
                Ok(ProviderReturn::U32(value))
            }

#[inline]
fn dispatch_arm_gdi_get_system_palette_entries(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let count=gdi_get_system_palette_entries(io,crt,frame.arguments[0],
                    frame.arguments[1],frame.arguments[2],frame.arguments[3])?;
                Ok(ProviderReturn::U32(count))
            }

#[inline]
fn dispatch_arm_gdi_bit_blt(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let is_stretch = registration.implementation == InternalProvider::GdiStretchBlt;
                let rop = if is_stretch {
                    frame.arguments[10]
                } else {
                    frame.arguments[8]
                };
                if rop & 0x00ff_ffff != 0x00cc_0020 {
                    return Err(DispatchError::GuestIo(format!(
                        "unimplemented GDI blit rop {rop:#010x}"
                    )));
                }
                if is_stretch {
                    gdi_blit(
                        io,
                        crt,
                        frame.arguments[0],
                        frame.arguments[1] as i32,
                        frame.arguments[2] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5],
                        frame.arguments[6] as i32,
                        frame.arguments[7] as i32,
                        frame.arguments[8] as i32,
                        frame.arguments[9] as i32,
                    )?;
                } else {
                    gdi_blit(
                        io,
                        crt,
                        frame.arguments[0],
                        frame.arguments[1] as i32,
                        frame.arguments[2] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5],
                        frame.arguments[6] as i32,
                        frame.arguments[7] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                    )?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_gdi_set_text_color(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let color = frame.arguments[1];
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0xffff_ffff));
                };
                let previous = dc.text_color;
                dc.text_color = color;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous))
            }

#[inline]
fn dispatch_arm_gdi_set_bk_color(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let color = frame.arguments[1];
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0xffff_ffff));
                };
                let previous = dc.bk_color;
                dc.bk_color = color;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous))
            }

#[inline]
fn dispatch_arm_gdi_set_bk_mode(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let mode = frame.arguments[1] as i32;
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0));
                };
                let previous = dc.bk_mode;
                dc.bk_mode = mode;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous as u32))
            }

#[inline]
fn dispatch_arm_gdi_get_text_metrics_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let pointer = frame.arguments[1];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(raw) = gdi_text_metrics(crt, hdc) else {
                    return Ok(ProviderReturn::U32(0));
                };
                io.write_bytes(pointer, &raw)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_gdi_get_text_extent_point32_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let text = frame.arguments[1];
                let count = frame.arguments[2] as i32;
                let size_pointer = frame.arguments[3];
                if size_pointer == 0
                    || count < 0
                    || (count > 0 && text == 0)
                    || !matches!(crt.gdi_objects.get(&hdc), Some(GdiObject::Dc(_)))
                {
                    return Ok(ProviderReturn::U32(0));
                }
                size_pointer.checked_add(8).ok_or_else(|| {
                    DispatchError::GuestIo("GetTextExtentPoint32A SIZE address overflow".into())
                })?;
                let raw = io
                    .read_bytes(text, count as usize)
                    .map_err(DispatchError::GuestIo)?;
                let (mut height, nominal_width) = gdi_font_metrics(crt, hdc);
                let total_width = if let Some(f) = gdi_system_font(crt, hdc) {
                    height = f.metrics.height;
                    f.measure(&raw)
                } else { gdi_measure_text(&raw, nominal_width) };
                io.write_u32(size_pointer, total_width as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(size_pointer + 4, height as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
