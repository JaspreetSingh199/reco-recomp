#[inline]
fn dispatch_arm_user_get_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let command = frame.arguments[1];
                let parent_of =
                    |candidate: u32| crt.window_parent.get(&candidate).copied().unwrap_or(0);
                if hwnd == DESKTOP_WINDOW_HANDLE && command == 5 {
                    let first = crt
                        .window_proc
                        .keys()
                        .copied()
                        .find(|candidate| parent_of(*candidate) == 0)
                        .unwrap_or(0);
                    return Ok(ProviderReturn::U32(first));
                }
                let windows: Vec<u32> = crt
                    .window_proc
                    .keys()
                    .copied()
                    .filter(|candidate| parent_of(*candidate) == 0)
                    .collect();
                let result = match command {
                    0 => windows.first().copied().unwrap_or(0), // GW_HWNDFIRST
                    1 => windows.last().copied().unwrap_or(0),  // GW_HWNDLAST
                    2 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                        .collect::<Vec<_>>()
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| {
                            crt.window_proc
                                .keys()
                                .copied()
                                .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                                .nth(index + 1)
                        })
                        .unwrap_or(0), // GW_HWNDNEXT
                    3 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                        .collect::<Vec<_>>()
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| {
                            let siblings: Vec<u32> = crt
                                .window_proc
                                .keys()
                                .copied()
                                .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                                .collect();
                            index.checked_sub(1).and_then(|i| siblings.get(i).copied())
                        })
                        .unwrap_or(0), // GW_HWNDPREV
                    4 => 0,                                     // GW_OWNER
                    5 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .find(|candidate| parent_of(*candidate) == hwnd)
                        .unwrap_or(0), // GW_CHILD
                    _ => 0,
                };
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_user_system_parameters_info_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let action = frame.arguments[0];
                let output = frame.arguments[2];
                match action {
                    0x10 => {
                        // SPI_GETSCREENSAVEACTIVE: guest-local BOOL.
                        if output == 0 { return Ok(ProviderReturn::U32(0)); }
                        io.write_u32(output,u32::from(crt.screensaver_active)).map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(1))
                    }
                    0x11 | 0x61 => {
                        // 0x11 is SETSCREENSAVEACTIVE; 0x61 is SETSCREENSAVERRUNNING.
                        // Running state is separate from the enabled preference.
                        if action==0x11 { crt.screensaver_active=frame.arguments[1]!=0; }
                        Ok(ProviderReturn::U32(1))
                    }
                    0x30 => {
                        // SPI_GETWORKAREA writes a RECT in guest memory.
                        if output == 0 {
                            return Ok(ProviderReturn::U32(0));
                        }
                        let mut bytes = Vec::with_capacity(16);
                        for value in [0i32, 0i32, 1024i32, 768i32] {
                            bytes.extend_from_slice(&value.to_le_bytes());
                        }
                        io.write_bytes(output, &bytes)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "SystemParametersInfoA action {action:#x} is not implemented"
                    ))),
                }
            }

#[inline]
fn dispatch_arm_user_move_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd=frame.arguments[0];
                let Some(&old)=crt.window_rect.get(&hwnd) else{return Ok(ProviderReturn::U32(0));};
                let (x,y,w,h)=(frame.arguments[1] as i32,frame.arguments[2] as i32,frame.arguments[3] as i32,frame.arguments[4] as i32);
                let (Some(r),Some(b))=(x.checked_add(w),y.checked_add(h))else{return Ok(ProviderReturn::U32(0));};
                if w<0||h<0{return Ok(ProviderReturn::U32(0));}
                crt.window_rect.insert(hwnd,(x,y,r,b));
                let repaint=frame.arguments[5]!=0;
                if modal_owns_window(crt,hwnd){
                    modal_geometry_changed(crt,hwnd,old,repaint);
                    if repaint{if let Some(result)=modal_update_paint(crt,hwnd){return Ok(result);}}
                }else if repaint{push_guest_message(crt,hwnd,0x000f,0,0);}
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_window_pos(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd=frame.arguments[0];
                let Some(&(left,top,right,bottom))=crt.window_rect.get(&hwnd) else{return Ok(ProviderReturn::U32(0));};
                let flags=frame.arguments[6];
                let (x,y)=if flags&2!=0{(left,top)}else{(frame.arguments[2] as i32,frame.arguments[3] as i32)};
                let (w,h)=if flags&1!=0{
                    let (Some(w),Some(h))=(right.checked_sub(left),bottom.checked_sub(top))else{return Ok(ProviderReturn::U32(0));};
                    (w,h)
                }else{(frame.arguments[4] as i32,frame.arguments[5] as i32)};
                let (Some(r),Some(b))=(x.checked_add(w),y.checked_add(h))else{return Ok(ProviderReturn::U32(0));};
                if w<0||h<0{return Ok(ProviderReturn::U32(0));}
                crt.window_rect.insert(hwnd,(x,y,r,b));
                if modal_owns_window(crt,hwnd){
                    if flags&0x40!=0{crt.window_visible.insert(hwnd,true);}
                    if flags&0x80!=0{crt.window_visible.insert(hwnd,false);}
                    modal_geometry_changed(crt,hwnd,(left,top,right,bottom),flags&8==0);
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_cursor(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let previous = crt.current_cursor;
                crt.current_cursor = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }

#[inline]
fn dispatch_arm_user_show_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let command = frame.arguments[1] as i32;
                let was_visible = crt.window_visible.get(&hwnd).copied().unwrap_or(false);
                crt.window_visible.insert(hwnd, command != 0);
                let minimized = matches!(command, 2 | 6 | 7 | 11);
                crt.window_minimized.insert(hwnd, minimized);
                Ok(ProviderReturn::U32(u32::from(was_visible)))
            }

#[inline]
fn dispatch_arm_user_dialog_box_param_a(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                // Interpreter/headless mode has no modal presentation source.
                crt.last_error=50;Ok(ProviderReturn::U32(u32::MAX))
            }

#[inline]
fn dispatch_arm_user_end_dialog(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd=frame.arguments[0];
                let Some(modal)=crt.modal_dialog.as_mut().filter(|m|m.hwnd==hwnd&&m.result.is_none()) else{
                    crt.last_error=1400;return Ok(ProviderReturn::U32(0));
                };
                modal.result=Some(frame.arguments[1]);
                crt.window_visible.insert(hwnd,false);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_create_dialog_param_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let module=if frame.arguments[0]==0{crt.main_module_base}else{frame.arguments[0]};
                if module==0||frame.arguments[3]==0||!crt.window_proc.contains_key(&frame.arguments[2]){
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                }
                let Ok(resource)=ResourceKey::from_guest(io,frame.arguments[1]) else{
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                };
                let Ok(Some((rva,size)))=find_pe_resource(io,module,&ResourceKey::Id(5),&resource) else{
                    crt.last_error=1814;return Ok(ProviderReturn::U32(0));
                };
                if size>65536{crt.last_error=13;return Ok(ProviderReturn::U32(0));}
                let address=module.checked_add(rva).ok_or_else(||DispatchError::GuestIo("dialog resource overflow".into()))?;
                let bytes=io.read_bytes(address,size as usize).map_err(DispatchError::GuestIo)?;
                let Some(template)=parse_hidden_dialog_template(&bytes) else{
                    crt.last_error=50;return Ok(ProviderReturn::U32(0));
                };
                let Some((hwnd,call))=create_hidden_dialog(crt,io,template,frame.arguments[2],module,frame.arguments[3],frame.arguments[4]) else{
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                };
                Ok(ProviderReturn::GuestCallSequence{calls:vec![call],final_eax:Some(hwnd)})
            }

#[inline]
fn dispatch_arm_user_get_dlg_item(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let id = frame.arguments[1];
                if hwnd == 0 || id == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let result = crt
                    .window_proc
                    .keys()
                    .copied()
                    .find(|candidate| {
                        crt.window_parent.get(candidate).copied() == Some(hwnd)
                            && crt.window_id.get(candidate).copied() == Some(id)
                    })
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_user_get_dlg_ctrl_id(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    crt.window_id.get(&hwnd).copied().unwrap_or(0),
                ))
            }

#[inline]
fn dispatch_arm_user_get_focus(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(crt.focused_window)) }

#[inline]
fn dispatch_arm_user_set_focus(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let previous = crt.focused_window;
                crt.focused_window = hwnd;
                Ok(ProviderReturn::U32(previous))
            }

#[inline]
fn dispatch_arm_user_get_foreground_window(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let result = if crt.window_proc.contains_key(&crt.foreground_window) {
                    crt.foreground_window
                } else if crt.window_proc.contains_key(&crt.focused_window) {
                    crt.focused_window
                } else {
                    crt.window_proc.keys().next().copied().unwrap_or(0)
                };
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_user_set_foreground_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.foreground_window = hwnd;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_enable_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let enable = frame.arguments[1] != 0;
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let previous = crt.window_enabled.get(&hwnd).copied().unwrap_or(true);
                crt.window_enabled.insert(hwnd, enable);
                Ok(ProviderReturn::U32(u32::from(previous)))
            }

#[inline]
fn dispatch_arm_user_is_window_enabled(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let enabled = crt.window_enabled.get(&hwnd).copied().unwrap_or(false);
                Ok(ProviderReturn::U32(u32::from(enabled)))
            }

#[inline]
fn dispatch_arm_user_show_cursor(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let show = frame.arguments[0] as i32;
                if show != 0 {
                    crt.cursor_show_count += 1;
                } else {
                    crt.cursor_show_count -= 1;
                }
                Ok(ProviderReturn::U32(crt.cursor_show_count as u32))
            }

#[inline]
fn dispatch_arm_user_get_last_active_popup(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    if crt.window_proc.contains_key(&hwnd) {
                        hwnd
                    } else {
                        0
                    },
                ))
            }

#[inline]
fn dispatch_arm_user_is_iconic(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(
                    crt.window_minimized.get(&hwnd).copied().unwrap_or(false),
                )))
            }

#[inline]
fn dispatch_arm_user_destroy_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                // Do not destroy a suspended modal while a synchronous
                // child procedure is executing against its owner state.
                if crt.modal_owners.iter().any(|m|m.hwnd==hwnd||m.parent==hwnd){
                    crt.last_error=5;return Ok(ProviderReturn::U32(0));
                }
                destroy_native_window_state(crt,hwnd);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_get_dc(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if hwnd != 0 && hwnd != DESKTOP_WINDOW_HANDLE && !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd,
                        is_window_dc: true,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_release_dc(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hdc = frame.arguments[1];
                // BeginPaint DCs are exclusively retired by EndPaint.
                if crt.paint_contexts.contains_key(&hdc) {return Ok(ProviderReturn::U32(0));}
                // Only GetDC-owned window/screen contexts may be released here.
                // A mismatched HWND, memory DC, bitmap, or stale handle is not ours.
                if !matches!(crt.gdi_objects.get(&hdc),
                    Some(GdiObject::Dc(dc)) if dc.is_window_dc && dc.hwnd == frame.arguments[0])
                    || crt.ddraw.surface_dcs.values().any(|dc| dc.hdc == hdc) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.gdi_objects.remove(&hdc);
                crt.gdi_dc_brushes.remove(&hdc);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_get_sys_color(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                let index = frame.arguments[0];
                let color = match index {
                    0 => 0x00c8_c8c8, // COLOR_SCROLLBAR
                    1 => 0x0000_0080, // COLOR_BACKGROUND
                    2 => 0x00a6_caf0, // COLOR_ACTIVECAPTION
                    3 => 0x0080_8080, // COLOR_INACTIVECAPTION
                    4 => 0x00c0_c0c0, // COLOR_MENU
                    5 => 0x00ff_ffff, // COLOR_WINDOW
                    6 | 7 | 8 | 19 | 23 => 0x0000_0000,
                    9 | 20 | 28 => 0x00ff_ffff,
                    10 | 11 | 14 | 15 | 26 | 29 | 31 => 0x00c0_c0c0,
                    12 | 13 | 16 | 17 | 18 | 27 | 30 => 0x0080_8080,
                    21 => 0x0040_4040,
                    22 => 0x00e3_e3e3,
                    24 => 0x00e1_ffff,
                    _ => 0,
                };
                Ok(ProviderReturn::U32(color))
            }

#[inline]
fn dispatch_arm_user_get_sys_color_brush(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let index = frame.arguments[0];
                if index > 31 {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = if let Some(handle) = crt.system_color_brushes.get(&index).copied() {
                    handle
                } else {
                    let color = match index {
                        0 => 0x00c8_c8c8,
                        1 => 0x0000_0080,
                        2 => 0x00a6_caf0,
                        3 => 0x0080_8080,
                        4 | 10 | 11 | 14 | 15 | 26 | 29 | 31 => 0x00c0_c0c0,
                        5 | 9 | 20 | 28 => 0x00ff_ffff,
                        6 | 7 | 8 | 19 | 23 => 0x0000_0000,
                        12 | 13 | 16 | 17 | 18 | 27 | 30 => 0x0080_8080,
                        21 => 0x0040_4040,
                        22 => 0x00e3_e3e3,
                        24 => 0x00e1_ffff,
                        _ => 0,
                    };
                    let handle = gdi_next_handle(crt);
                    crt.gdi_objects.insert(handle, GdiObject::Brush(color));
                    crt.system_color_brushes.insert(index, handle);
                    handle
                };
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_register_window_message_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                if name.is_empty() {
                    return Ok(ProviderReturn::U32(0));
                }
                if let Some(id) = crt.registered_messages.get(&name).copied() {
                    return Ok(ProviderReturn::U32(id));
                }
                if crt.next_registered_message > 0xffff {
                    return Ok(ProviderReturn::U32(0));
                }
                let id = crt.next_registered_message;
                crt.next_registered_message += 1;
                crt.registered_messages.insert(name, id);
                Ok(ProviderReturn::U32(id))
            }

#[inline]
fn dispatch_arm_user_register_clipboard_format_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                if name.is_empty() {
                    return Ok(ProviderReturn::U32(0));
                }
                if let Some(id) = crt.registered_clipboard_formats.get(&name).copied() {
                    return Ok(ProviderReturn::U32(id));
                }
                if crt.next_clipboard_format > 0xffff {
                    return Ok(ProviderReturn::U32(0));
                }
                let id = crt.next_clipboard_format;
                crt.next_clipboard_format += 1;
                crt.registered_clipboard_formats.insert(name, id);
                Ok(ProviderReturn::U32(id))
            }

pub(crate) fn destroy_native_window_state(crt:&mut CrtState,hwnd:u32){
                // Remove hidden dialog roots owned by this window, including
                // their controls, before removing the original parent.
                let mut dialogs:Vec<u32>=crt.window_parent.iter().filter_map(|(&child,&parent)|
                    (parent==hwnd&&crt.hidden_dialogs.contains(&child)).then_some(child)).collect();
                if crt.hidden_dialogs.contains(&hwnd){dialogs.push(hwnd);}
                for dialog in dialogs{destroy_dialog_subtree(crt,dialog);}
                if crt.window_proc.contains_key(&hwnd){destroy_window_state(crt,hwnd);}

}
