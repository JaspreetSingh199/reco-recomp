#[inline]
fn dispatch_arm_user_is_rect_empty(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let p=frame.arguments[0];
                if p==0{return Ok(ProviderReturn::U32(1));}
                let b=io.read_bytes(p,16).map_err(DispatchError::GuestIo)?;
                let at=|i:usize|i32::from_le_bytes(b[i..i+4].try_into().unwrap());
                Ok(ProviderReturn::U32(u32::from(at(0)>=at(8)||at(4)>=at(12))))
            }

#[inline]
fn dispatch_arm_user_map_window_points(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let [from,to,p,count]=frame.arguments[..4] else{unreachable!()};
                let origin=|h|if h==0||h==DESKTOP_WINDOW_HANDLE{Some((0,0))}else{window_screen_origin(crt,h)};
                let (Some((fx,fy)),Some((tx,ty)))=(origin(from),origin(to))else{
                    crt.last_error=1400;return Ok(ProviderReturn::U32(0));
                };
                if count>65536||p==0&&count!=0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let dx=fx.wrapping_sub(tx);let dy=fy.wrapping_sub(ty);
                if count!=0{
                    let mut update=|b:&mut [u8]|{
                        for point in b.chunks_exact_mut(8){
                            let x=i32::from_le_bytes(point[..4].try_into().unwrap()).wrapping_add(dx);
                            let y=i32::from_le_bytes(point[4..].try_into().unwrap()).wrapping_add(dy);
                            point[..4].copy_from_slice(&x.to_le_bytes());point[4..].copy_from_slice(&y.to_le_bytes());
                        }Ok(())
                    };
                    io.update_bytes(p,count as usize*8,&mut update).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32((dx as u32&65535)|((dy as u32&65535)<<16)))
            }

#[inline]
fn dispatch_arm_user_get_cursor_pos(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&crt.cursor_position.0.to_le_bytes());
                bytes.extend_from_slice(&crt.cursor_position.1.to_le_bytes());
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_cursor_pos(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                crt.cursor_position = (frame.arguments[0] as i32, frame.arguments[1] as i32);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_win_help_a(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                // The optional Windows Help viewer is not provided. Do not
                // launch a host process or claim that a help window opened.
                crt.last_error=120;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_user_load_string_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let wide=matches!(registration.implementation,InternalProvider::UserLoadStringW);
                let module = frame.arguments[0];
                let string_id = frame.arguments[1];
                let buffer = frame.arguments[2];
                let max_chars = frame.arguments[3] as usize;
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let block_id = (string_id / 16) + 1;
                let index = (string_id % 16) as usize;
                let Some((data_rva, data_size)) =
                    find_pe_resource(io, base, &ResourceKey::Id(6), &ResourceKey::Id(block_id))?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                let data_va = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                let end=data_va.checked_add(data_size).ok_or_else(||DispatchError::GuestIo("string resource overflow".into()))?;
                let mut cursor = data_va;
                let mut found: Option<(u32, usize)> = None;
                for current in 0..16usize {
                    if cursor.checked_add(2).is_none_or(|p|p>end){return Ok(ProviderReturn::U32(0));}
                    let length = io_u16(io, cursor)? as usize;
                    let text_va = cursor
                        .checked_add(2)
                        .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                    if text_va.checked_add((length*2) as u32).is_none_or(|p|p>end){return Ok(ProviderReturn::U32(0));}
                    if current == index {
                        found = Some((text_va, length));
                        break;
                    }
                    cursor = text_va
                        .checked_add((length * 2) as u32)
                        .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                }
                let Some((text_va, length)) = found else {
                    return Ok(ProviderReturn::U32(0));
                };
                if wide{
                    if buffer==0||(frame.arguments[3] as i32)<0{return Ok(ProviderReturn::U32(0));}
                    if max_chars==0{io.write_u32(buffer,text_va).map_err(DispatchError::GuestIo)?;return Ok(ProviderReturn::U32(length as u32));}
                    let count=length.min(max_chars-1);
                    let mut bytes=io.read_bytes(text_va,count*2).map_err(DispatchError::GuestIo)?;
                    bytes.extend_from_slice(&[0,0]);io.write_bytes(buffer,&bytes).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(count as u32));
                }
                if buffer == 0 || max_chars == 0 {
                    return Ok(ProviderReturn::U32(length.min(0xffff) as u32));
                }
                let utf16 = io
                    .read_bytes(text_va, length * 2)
                    .map_err(DispatchError::GuestIo)?;
                let mut output = Vec::new();
                for pair in utf16.chunks_exact(2) {
                    let unit = u16::from_le_bytes([pair[0], pair[1]]);
                    let byte = if unit <= 0xff { unit as u8 } else { b'?' };
                    output.push(byte);
                    if output.len() + 1 >= max_chars {
                        break;
                    }
                }
                let written = output.len();
                if hud_text_trace(2) {
                    eprintln!("HUD_RESOURCE caller={:#x} module={module:#x} id={string_id:#x} dest={buffer:#x} utf16_len={length} output_len={written} text=\"{}\"",frame.return_address,hud_ansi_preview(&output));
                }
                output.push(0);
                io.write_bytes(buffer, &output)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(written as u32))
            }

#[inline]
fn dispatch_arm_user_set_windows_hook_ex_a(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.hooks.insert(
                    handle,
                    (
                        frame.arguments[0],
                        frame.arguments[1],
                        frame.arguments[2],
                        frame.arguments[3],
                    ),
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_unhook_windows_hook_ex(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let removed = crt.hooks.remove(&frame.arguments[0]).is_some();
                Ok(ProviderReturn::U32(u32::from(removed)))
            }

#[inline]
fn dispatch_arm_user_find_window_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let class_pointer = frame.arguments[0];
                let title_pointer = frame.arguments[1];
                let class_name = if class_pointer == 0 {
                    "<null>".to_owned()
                } else if class_pointer < 0x1_0000 {
                    format!("#ATOM:{class_pointer:#06x}")
                } else {
                    read_guest_ascii(io, class_pointer)?
                };
                let title = if title_pointer == 0 {
                    "<null>".to_owned()
                } else if title_pointer < 0x1_0000 {
                    format!("#ATOM:{title_pointer:#06x}")
                } else {
                    read_guest_ascii(io, title_pointer)?
                };
                let hwnd = find_window_a(crt, io, class_pointer, title_pointer)?;
                eprintln!(
                    "FINDWINDOWA class={class_name:?} title={title:?} class_ptr={class_pointer:#010x} title_ptr={title_pointer:#010x} result={hwnd:#010x}",
                );
                Ok(ProviderReturn::U32(hwnd))
            }

#[inline]
fn dispatch_arm_user_load_icon_a(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_get_system_metrics(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                let value = match frame.arguments[0] {
                    0 => 1024,
                    1 => 768,
                    2 | 3 => 17,
                    4 => 19,
                    5 | 6 => 1,
                    7 | 8 => 3,
                    9 | 10 => 17,
                    11 | 12 | 13 | 14 => 32,
                    15 => 19,
                    16 => 1024,
                    17 => 768,
                    _ => 0,
                };
                Ok(ProviderReturn::U32(value))
            }

#[inline]
fn dispatch_arm_user_draw_text_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[0];
                let text = frame.arguments[1];
                let count = frame.arguments[2] as i32;
                let rect_pointer = frame.arguments[3];
                let flags = frame.arguments[4];
                if rect_pointer == 0 || text == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                if count > 1024 * 1024 || count < -1 { return Ok(ProviderReturn::U32(0)); }
                let raw = if count < 0 {
                    let mut bytes = Vec::new();
                    let mut cursor = text;
                    loop {
                        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                        if byte == 0 {
                            break;
                        }
                        bytes.push(byte);
                        cursor = cursor.checked_add(1).ok_or_else(|| {
                            DispatchError::GuestIo("DrawTextA string address overflow".into())
                        })?;
                        if bytes.len() > 1024 * 1024 {
                            return Err(DispatchError::GuestIo(
                                "DrawTextA string exceeds 1 MiB".into(),
                            ));
                        }
                    }
                    bytes
                } else {
                    io.read_bytes(text, count as usize)
                        .map_err(DispatchError::GuestIo)?
                };
                let bounds = ddraw_rect_bounds(io, rect_pointer)?.ok_or_else(|| {
                    DispatchError::GuestIo("DrawTextA received a null RECT".into())
                })?;
                if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
                    let dc = crt.gdi_objects.get(&hdc);
                    eprintln!("HUD_DRAWTEXT return={:#x} hdc={hdc:#x} bytes={} flags={flags:#x} bounds={bounds:?} dc={dc:?}", frame.return_address, raw.len());
                }
                let trace = hud_draw_trace(frame.return_address, flags, &raw);
                if trace {
                    eprintln!("HUD_ANSI caller={:#x} ptr={text:#x} hdc={hdc:#x} count={count} bytes={} flags={flags:#x} rect={bounds:?} text=\"{}\"",frame.return_address,raw.len(),hud_ansi_preview(&raw));
                }
                let height = gdi_draw_text(io, crt, hdc, &raw, bounds, rect_pointer, flags)?;
                if trace {
                    eprintln!("HUD_LAYOUT caller={:#x} ptr={text:#x} height={height} rect_after={:?}",frame.return_address,ddraw_rect_bounds(io,rect_pointer).ok().flatten());
                }
                Ok(ProviderReturn::U32(height))
            }

#[inline]
fn dispatch_arm_user_get_class_info_a(identity: &ImportIdentity, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let instance = frame.arguments[0];
                let selector = frame.arguments[1];
                let out = frame.arguments[2];
                if selector == 0 || out == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let requested = if selector > 0xffff { Some(read_guest_ascii(io, selector)?) } else { None };
                let Some(class) = crt.window_classes.iter().find_map(|(name, class)| {
                    let matches = requested.as_ref().map_or(class.atom == selector, |value| name.eq_ignore_ascii_case(value));
                    (matches && (instance == class.instance || (instance == 0 && class.style & 0x4000 != 0))).then_some(class)
                }) else {
                    crt.last_error = 1411;
                    return Ok(ProviderReturn::U32(0));
                };
                let is_ex = identity.symbol == ImportSymbol::Name("GetClassInfoExA".into());
                let mut words = vec![class.style, class.wnd_proc, 0, 0, class.instance, class.icon, class.cursor, class.background, 0, selector];
                if is_ex {
                    words.insert(0, 48);
                    words.push(class.icon);
                }
                let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
                io.write_bytes(out, &bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_register_class_a(identity: &ImportIdentity, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let is_ex = identity.symbol == ImportSymbol::Name("RegisterClassExA".into());
                let base = if is_ex { 4 } else { 0 };
                let style = io_u32(io, pointer.checked_add(base).unwrap())?;
                let wnd_proc = io_u32(io, pointer.checked_add(base + 4).unwrap())?;
                let instance = io_u32(io, pointer.checked_add(base + 16).unwrap())?;
                let icon = io_u32(io, pointer.checked_add(base + 20).unwrap())?;
                let cursor = io_u32(io, pointer.checked_add(base + 24).unwrap())?;
                let background = io_u32(io, pointer.checked_add(base + 28).unwrap())?;
                let name_pointer = io_u32(io, pointer.checked_add(base + 36).unwrap())?;
                if name_pointer == 0 || wnd_proc == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                eprintln!("REGCLASS name={name:?} wndproc={wnd_proc:#x} style={style:#x} bg={background:#x}");
                let atom = if let Some(existing) = crt.window_classes.get(&name) {
                    existing.atom
                } else {
                    let atom = crt.next_class_atom;
                    crt.next_class_atom += 1;
                    crt.window_classes.insert(
                        name,
                        WindowClass {
                            atom,
                            wnd_proc,
                            instance,
                            cursor,
                            icon,
                            background,
                            style,
                        },
                    );
                    atom
                };
                Ok(ProviderReturn::U32(atom))
            }

#[inline]
fn dispatch_arm_user_unregister_class_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let class_pointer = frame.arguments[0];
                let instance = frame.arguments[1];
                if class_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let class_name = if class_pointer <= 0xffff {
                    crt.window_classes.iter().find_map(|(name, class)| {
                        (class.atom == class_pointer && class.instance == instance)
                            .then(|| name.clone())
                    })
                } else {
                    let requested = read_guest_ascii(io, class_pointer)?;
                    crt.window_classes
                        .keys()
                        .find(|name| name.eq_ignore_ascii_case(&requested))
                        .cloned()
                };
                let Some(class_name) = class_name else {
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(class) = crt.window_classes.get(&class_name) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if class.instance != instance
                    || crt
                        .window_class
                        .values()
                        .any(|active| active.eq_ignore_ascii_case(&class_name))
                {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_classes.remove(&class_name);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_rect_empty(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let rect = frame.arguments[0];
                io.write_bytes(rect, &[0u8; 16])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_rect(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let rect = frame.arguments[0];
                let mut bytes = Vec::with_capacity(16);
                for value in &frame.arguments[1..5] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(rect, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_copy_rect(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let rect = io.read_bytes(source, 16).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &rect)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_offset_rect(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let rect = frame.arguments[0];
                let dx = frame.arguments[1] as i32;
                let dy = frame.arguments[2] as i32;
                let mut values = [
                    io_u32(io, rect)? as i32,
                    io_u32(io, rect.checked_add(4).unwrap())? as i32,
                    io_u32(io, rect.checked_add(8).unwrap())? as i32,
                    io_u32(io, rect.checked_add(12).unwrap())? as i32,
                ];
                values[0] = values[0].wrapping_add(dx);
                values[2] = values[2].wrapping_add(dx);
                values[1] = values[1].wrapping_add(dy);
                values[3] = values[3].wrapping_add(dy);
                for (index, value) in values.iter().enumerate() {
                    io.write_bytes(
                        rect.checked_add(index as u32 * 4).unwrap(),
                        &value.to_le_bytes(),
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_inflate_rect(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let rect = frame.arguments[0];
                let dx = frame.arguments[1] as i32;
                let dy = frame.arguments[2] as i32;
                let mut values = [
                    io_u32(io, rect)? as i32,
                    io_u32(io, rect.checked_add(4).unwrap())? as i32,
                    io_u32(io, rect.checked_add(8).unwrap())? as i32,
                    io_u32(io, rect.checked_add(12).unwrap())? as i32,
                ];
                values[0] = values[0].wrapping_sub(dx);
                values[2] = values[2].wrapping_add(dx);
                values[1] = values[1].wrapping_sub(dy);
                values[3] = values[3].wrapping_add(dy);
                for (index, value) in values.iter().enumerate() {
                    io.write_bytes(
                        rect.checked_add(index as u32 * 4).unwrap(),
                        &value.to_le_bytes(),
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_equal_rect(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let left = io
                    .read_bytes(frame.arguments[0], 16)
                    .map_err(DispatchError::GuestIo)?;
                let right = io
                    .read_bytes(frame.arguments[1], 16)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(u32::from(left == right)))
            }

#[inline]
fn dispatch_arm_user_wvsprintf_a(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let buffer=frame.arguments[0];let format=frame.arguments[1];let va=frame.arguments[2];
                if buffer==0||format==0{return Ok(ProviderReturn::U32(0));}
                let formatted=trace_guest_format(io,frame,registration.implementation,buffer,format,va,0)?;
                if !formatted.is_ascii()||formatted.len()>=1024{return Err(DispatchError::GuestIo("wvsprintfA output exceeds supported ASCII buffer".into()));}
                let len=formatted.len() as u32;let mut bytes=formatted.into_bytes();bytes.push(0);
                io.write_bytes(buffer,&bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(len))
            }
