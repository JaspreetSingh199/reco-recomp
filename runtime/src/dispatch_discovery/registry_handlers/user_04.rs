#[inline]
fn dispatch_arm_user_client_to_screen(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let point = frame.arguments[1];
                if point == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some((left, top)) = window_screen_origin(crt, hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let x = io.read_u32(point).map_err(DispatchError::GuestIo)? as i32;
                let y = io.read_u32(point + 4).map_err(DispatchError::GuestIo)? as i32;
                let (new_x, new_y) =
                    if registration.implementation == InternalProvider::UserClientToScreen {
                        (x.wrapping_add(left), y.wrapping_add(top))
                    } else {
                        (x.wrapping_sub(left), y.wrapping_sub(top))
                    };
                io.write_u32(point, new_x as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(point + 4, new_y as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_intersect_rect(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let first = frame.arguments[1];
                let second = frame.arguments[2];
                if destination == 0 || first == 0 || second == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let a = ddraw_rect_bounds(io, first)?.unwrap_or((0, 0, 0, 0));
                let b = ddraw_rect_bounds(io, second)?.unwrap_or((0, 0, 0, 0));
                let left = a.0.max(b.0);
                let top = a.1.max(b.1);
                let right = a.2.min(b.2);
                let bottom = a.3.min(b.3);
                if right <= left || bottom <= top {
                    let mut bytes = Vec::with_capacity(16);
                    for value in [0i32, 0, 0, 0] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    io.write_bytes(destination, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = Vec::with_capacity(16);
                for value in [left, top, right, bottom] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_dlg_item_int(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let parent=frame.arguments[0];let id=frame.arguments[1];
                let op=&registration.implementation;
                let control=|id|crt.window_proc.keys().copied().find(|h|crt.window_parent.get(h)==Some(&parent)&&crt.window_id.get(h)==Some(&id));
                if *op==InternalProvider::UserCheckRadioButton{
                    let last=frame.arguments[2];let selected=frame.arguments[3];
                    if id>last||selected<id||selected>last||control(selected).is_none(){return Ok(ProviderReturn::U32(0));}
                    let buttons:Vec<_>=crt.window_parent.iter().filter_map(|(&h,&p)|{
                        let cid=*crt.window_id.get(&h)?;
                        (p==parent&&cid>=id&&cid<=last&&crt.window_class.get(&h).is_some_and(|s|s.eq_ignore_ascii_case("button"))).then_some((h,cid))
                    }).collect();
                    if !buttons.iter().any(|(_,cid)|*cid==selected){return Ok(ProviderReturn::U32(0));}
                    for (h,cid) in buttons{crt.window_button_checks.insert(h,u32::from(cid==selected));}
                    return Ok(ProviderReturn::U32(1));
                }
                let h=control(id);
                if *op==InternalProvider::UserGetDlgItemInt{
                    let translated=frame.arguments[2];let signed=frame.arguments[3]!=0;
                    let parsed=h.and_then(|h|crt.window_text.get(&h)).and_then(|s|parse_dialog_integer(s,signed));
                    if translated!=0{io.write_u32(translated,u32::from(parsed.is_some())).map_err(DispatchError::GuestIo)?;}
                    return Ok(ProviderReturn::U32(parsed.unwrap_or(0)));
                }
                let Some(h)=h else{return Ok(ProviderReturn::U32(0));};
                if *op==InternalProvider::UserSetDlgItemInt{
                    let v=frame.arguments[2];
                    crt.window_text.insert(h,if frame.arguments[3]!=0{(v as i32).to_string()}else{v.to_string()});
                    invalidate_modal_owner_draw(crt,h);
                    return Ok(ProviderReturn::U32(1));
                }
                if !crt.window_class.get(&h).is_some_and(|s|s.eq_ignore_ascii_case("button")){return Ok(ProviderReturn::U32(0));}
                if *op==InternalProvider::UserIsDlgButtonChecked{return Ok(ProviderReturn::U32(crt.window_button_checks.get(&h).copied().unwrap_or(0)));}
                let state=frame.arguments[2];if state>2{return Ok(ProviderReturn::U32(0));}
                crt.window_button_checks.insert(h,state);Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_dlg_item_text_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let id = frame.arguments[1];
                let text_pointer = frame.arguments[2];
                if hwnd == 0 || text_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let _text = read_guest_string_raw(io, text_pointer)?;
                let control = crt.window_proc.keys().copied().find(|candidate| {
                    crt.window_parent.get(candidate).copied() == Some(hwnd)
                        && crt.window_id.get(candidate).copied() == Some(id)
                });
                match control {
                    Some(control) => {
                        let text = read_guest_string_raw(io, text_pointer)?;
                        crt.window_text.insert(control, text);
                        invalidate_modal_owner_draw(crt,control);
                        Ok(ProviderReturn::U32(1))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }

#[inline]
fn dispatch_arm_user_get_desktop_window() -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::U32(DESKTOP_WINDOW_HANDLE))
            }

#[inline]
fn dispatch_arm_user_get_active_window(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(crt.focused_window)) }

#[inline]
fn dispatch_arm_user_is_window_visible(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let visible = if hwnd == DESKTOP_WINDOW_HANDLE {
                    true
                } else {
                    let own=crt.window_visible.get(&hwnd).copied().unwrap_or(false);
                    let hidden_parent=crt.window_parent.get(&hwnd).is_some_and(|parent|
                        crt.hidden_dialogs.contains(parent)&&!crt.window_visible.get(parent).copied().unwrap_or(false));
                    own&&!hidden_parent
                };
                Ok(ProviderReturn::U32(u32::from(visible)))
            }

#[inline]
fn dispatch_arm_user_get_window_thread_process_id(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let process_pointer = frame.arguments[1];
                if process_pointer != 0 {
                    io.write_u32(process_pointer, 1)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_begin_paint(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let paint_struct = frame.arguments[1];
                if paint_struct == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let (left, top, right, bottom) =
                    crt.window_rect.get(&hwnd).copied().unwrap_or((0, 0, 0, 0));
                let hdc = gdi_next_handle(crt);
                let modal=modal_owns_window(crt,hwnd);
                let paint=if modal {
                    crt.modal_invalid.get(&hwnd).copied().unwrap_or(ModalInvalid{rect:(0,0,0,0),erase:false})
                } else {ModalInvalid{rect:(0,0,right.saturating_sub(left).max(0),bottom.saturating_sub(top).max(0)),erase:true}};
                let mut bytes=[0u8;64];
                for (i,value) in [hdc,u32::from(paint.erase),paint.rect.0 as u32,paint.rect.1 as u32,paint.rect.2 as u32,paint.rect.3 as u32].into_iter().enumerate(){
                    bytes[i*4..i*4+4].copy_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(paint_struct,&bytes).map_err(DispatchError::GuestIo)?;
                if modal {modal_validate(crt,hwnd);crt.modal_paint_clips.insert(hdc,paint.rect);}
                crt.paint_contexts.insert(hdc,hwnd);
                crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc{
                    bitmap:0,hwnd,is_window_dc:true,font:0,text_color:0,bk_color:0x00ff_ffff,bk_mode:2,
                }));
                Ok(ProviderReturn::U32(hdc))
            }

#[inline]
fn dispatch_arm_user_end_paint(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let paint_struct = frame.arguments[1];
                let hdc = if paint_struct != 0 {
                    io.read_u32(paint_struct).map_err(DispatchError::GuestIo)?
                } else {
                    0
                };
                let hwnd=frame.arguments[0];
                if hdc==0||crt.paint_contexts.get(&hdc)!=Some(&hwnd)||!matches!(crt.gdi_objects.get(&hdc),Some(GdiObject::Dc(dc)) if dc.is_window_dc&&dc.hwnd==hwnd){
                    return Ok(ProviderReturn::U32(0));
                }
                crt.paint_contexts.remove(&hdc);
                crt.modal_paint_clips.remove(&hdc);
                crt.gdi_dc_brushes.remove(&hdc);
                crt.gdi_objects.remove(&hdc);
                if hwnd != 0 && crt.window_menu.contains_key(&hwnd) {
                    let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_update_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd=frame.arguments[0];
                Ok(modal_update_paint(crt,hwnd).unwrap_or(ProviderReturn::U32(1)))
            }

#[inline]
fn dispatch_arm_user_message_beep() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(1)) }

#[inline]
fn dispatch_arm_user_message_box_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let text_pointer = frame.arguments[1];
                let caption_pointer = frame.arguments[2];
                let text = if text_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, text_pointer)?
                };
                let caption = if caption_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, caption_pointer)?
                };
                eprintln!("MessageBoxA [{caption}]: {text}");
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_peek_message_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let message_pointer = frame.arguments[0];
                let hwnd_filter = frame.arguments[1];
                let minimum = frame.arguments[2];
                let maximum = frame.arguments[3];
                let is_peek = registration.implementation == InternalProvider::UserPeekMessageA;
                let removing = if is_peek {
                    frame.arguments[4] & 1 != 0
                } else {
                    true
                };
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                seed_synthetic_messages(crt);
                if crt.message_queue.is_empty()
                    && crt.synthetic_messages_sent
                    && !crt.synthetic_input_sent
                {
                    if let Ok(kind) = std::env::var("RECOIL_INJECT_INPUT") {
                        crt.synthetic_input_sent = true;
                        let hwnd = crt.focused_window;
                        let key = |crt: &mut CrtState, message: u32, wparam: u32, lparam: u32| {
                            crt.message_time = crt.message_time.wrapping_add(1);
                            crt.message_queue.push_back(GuestMessage {
                                hwnd,
                                message,
                                wparam,
                                lparam,
                                time: crt.message_time,
                                pt_x: 0,
                                pt_y: 0,
                            });
                        };
                        match kind.as_str() {
                            "space" => {
                                key(crt, 0x0100, 0x20, 0x0039_0001);
                                key(crt, 0x0101, 0x20, 0xc039_0001);
                            }
                            "enter" => {
                                key(crt, 0x0100, 0x0d, 0x001c_0001);
                                key(crt, 0x0101, 0x0d, 0xc01c_0001);
                            }
                            "esc" => {
                                key(crt, 0x0100, 0x1b, 0x0001_0001);
                                key(crt, 0x0101, 0x1b, 0xc001_0001);
                            }
                            "mouse" => {
                                key(crt, 0x0200, 0, (240 << 16) | 320);
                                key(crt, 0x0201, 1, (240 << 16) | 320);
                                key(crt, 0x0202, 0, (240 << 16) | 320);
                            }
                            _ => {}
                        }
                    }
                }
                if crt.message_queue.is_empty() && crt.synthetic_messages_sent {
                    enqueue_next_injected_command(crt, io)?;
                }
                #[cfg(feature = "interactive")]
                let use_headless_timers = crt.live.is_none();
                #[cfg(not(feature = "interactive"))]
                let use_headless_timers = true;
                if use_headless_timers && crt.message_queue.is_empty() && !crt.timers.is_empty() {
                    let id = *crt.timers.keys().next().unwrap();
                    let hwnd = crt.window_proc.keys().next().copied().unwrap_or(0);
                    crt.timer_message_count = crt.timer_message_count.wrapping_add(1);
                    push_guest_message(crt, hwnd, 0x0113, id, 0);
                }
                let all = minimum == 0 && maximum == 0;
                let index = crt.message_queue.iter().position(|message| {
                    (hwnd_filter == 0 || message.hwnd == hwnd_filter)
                        && (all || (message.message >= minimum && message.message <= maximum))
                });
                let Some(index) = index else {
                    if !is_peek {
                        #[cfg(feature = "interactive")]
                        if crt.live.is_some() {
                            return Err(DispatchError::GuestIo(
                                "GetMessageA blocked on an empty message queue".into(),
                            ));
                        }
                        let reason = if crt.message_queue.is_empty() {
                            "GetMessageA blocked on an empty message queue"
                        } else {
                            "GetMessageA found no message matching the requested filter"
                        };
                        return Err(DispatchError::GuestIo(reason.into()));
                    }
                    return Ok(ProviderReturn::U32(0));
                };
                let message = if removing {
                    crt.message_queue.remove(index).unwrap()
                } else {
                    crt.message_queue[index].clone()
                };
                guest_message_pointer_write(io, message_pointer, &message)?;
                crt.last_message_pos = (message.pt_x, message.pt_y);
                crt.last_message_time = message.time;
                // Win32 GetMessage returns zero for WM_QUIT, nonzero for all
                // ordinary messages. The quit record is still removed and
                // copied to the caller's MSG structure.
                Ok(ProviderReturn::U32(u32::from(
                    is_peek || message.message != 0x0012,
                )))
            }

#[inline]
fn dispatch_arm_user_translate_message(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let message_pointer = frame.arguments[0];
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let (hwnd, message, wparam, lparam) = guest_message_read(io, message_pointer)?;
                // This headless profile has no keyboard-layout/IME service.
                // Translate the ASCII-compatible virtual-key subset only;
                // non-printable keys and non-keydown messages are left alone.
                if !matches!(message, 0x0100 | 0x0104) {
                    return Ok(ProviderReturn::U32(0));
                }
                let character = match wparam {
                    0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a => wparam,
                    0x20 => 0x20,
                    0x08 => 0x08,
                    0x09 => 0x09,
                    0x0d => 0x0d,
                    0x1b => 0x1b,
                    _ => return Ok(ProviderReturn::U32(0)),
                };
                push_guest_message(crt, hwnd, 0x0102, character, lparam);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_dispatch_message_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let message_pointer = frame.arguments[0];
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let (hwnd, message, wparam, lparam) = guest_message_read(io, message_pointer)?;
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&proc_address) = crt.window_proc.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if window_trace_enabled() {
                    eprintln!(
                        "WINDOW_DISPATCH hwnd={hwnd:#010x} msg={message:#06x} wparam={wparam:#010x} lparam={lparam:#010x} wndproc={proc_address:#010x}"
                    );
                }
                if (0x7ffe_0000..0x7fff_0000).contains(&proc_address) {
                    return Err(DispatchError::GuestIo(format!(
                        "DispatchMessageA window procedure {proc_address:#010x} is synthetic"
                    )));
                }
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: proc_address,
                        arguments: vec![hwnd, message, wparam, lparam],
                    }],
                    final_eax: None,
                })
            }

#[inline]
fn dispatch_arm_user_send_message_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let message = frame.arguments[1];
                let wparam = frame.arguments[2];
                let lparam = frame.arguments[3];
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&proc_address) = crt.window_proc.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if crt.window_class.get(&hwnd).is_some_and(|s|s.eq_ignore_ascii_case("button")){
                    if message==0xf0{return Ok(ProviderReturn::U32(crt.window_button_checks.get(&hwnd).copied().unwrap_or(0)));}
                    if message==0xf1&&wparam<=2{crt.window_button_checks.insert(hwnd,wparam);return Ok(ProviderReturn::U32(0));}
                }
                // The supplied Indeo dialog builds its two dropdown lists
                // with CB_ADDSTRING, selects via CB_SETCURSEL and reads
                // CB_GETCURSEL. These are synchronous control operations,
                // not callbacks into the synthetic window procedure.
                let dialog_child=crt.window_parent.get(&hwnd).is_some_and(|p|crt.hidden_dialogs.contains(p));
                if dialog_child&&crt.window_class.get(&hwnd).is_some_and(|s|s=="combobox"){
                    // Owner-draw CB_ADDSTRING can carry an integer itemData,
                    // not a guest text address; this model cannot hold it.
                    if crt.window_style.get(&hwnd).copied().unwrap_or(0)&0x30!=0{
                        return Ok(ProviderReturn::U32(u32::MAX)); // CB_ERR
                    }
                    let ret=match message{
                        0x143=>{
                            let text=read_guest_string_raw(io,lparam)?;
                            let items=crt.window_combo_items.entry(hwnd).or_default();
                            if text.len()>1024||items.len()>=1024{u32::MAX-1}else{
                                let index=items.len();items.push(text);index as u32
                            }
                        }
                        0x146=>crt.window_combo_items.get(&hwnd).map_or(0,|v|v.len() as u32),
                        0x147=>crt.window_combo_selection.get(&hwnd).map_or(u32::MAX,|v|*v as u32),
                        0x14e=>{
                            if let Some(text)=crt.window_combo_items.get(&hwnd).and_then(|v|v.get(wparam as usize)).cloned(){
                                crt.window_combo_selection.insert(hwnd,wparam as usize);
                                crt.window_text.insert(hwnd,text);wparam
                            }else{
                                crt.window_combo_selection.remove(&hwnd);crt.window_text.insert(hwnd,String::new());u32::MAX
                            }
                        }
                        0x14b=>{
                            crt.window_combo_items.remove(&hwnd);crt.window_combo_selection.remove(&hwnd);
                            crt.window_text.insert(hwnd,String::new());0
                        }
                        _=>return Err(DispatchError::GuestIo(format!("unsupported dialog combo message {message:#x}"))),
                    };
                    return Ok(ProviderReturn::U32(ret));
                }
                if dialog_child&&crt.window_class.get(&hwnd).is_some_and(|s|s=="edit")&&message==0xb1{
                    let len=crt.window_text.get(&hwnd).map_or(0,|s|s.chars().count());
                    let start=if wparam==u32::MAX{len}else{(wparam as usize).min(len)};
                    let end=if wparam==u32::MAX||lparam==u32::MAX{len}else{(lparam as usize).min(len)};
                    crt.window_edit_selection.insert(hwnd,(start.min(end),start.max(end)));
                    return Ok(ProviderReturn::U32(0));
                }
                if (0x7ffe_0000..0x7fff_0000).contains(&proc_address) {
                    return Err(DispatchError::GuestIo(format!(
                        "SendMessageA window procedure {proc_address:#010x} is synthetic"
                    )));
                }
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: proc_address,
                        arguments: vec![hwnd, message, wparam, lparam],
                    }],
                    final_eax: None,
                })
            }

#[inline]
fn dispatch_arm_user_post_quit_message(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let code = frame.arguments[0];
                crt.quit_posted = true;
                push_guest_message(crt, 0, 0x0012, code, 0);
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_user_wait_message(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                #[cfg(feature = "interactive")]
                if crt.live.is_some() && !crt.message_queue.is_empty() {
                    return Ok(ProviderReturn::U32(1));
                }
                Err(DispatchError::GuestIo(
                    "WaitMessage cannot block: no asynchronous event source in the headless runtime".into(),
                ))
            }

#[inline]
fn dispatch_arm_user_get_message_pos(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let x = (crt.last_message_pos.0 as u32) & 0xffff;
                let y = (crt.last_message_pos.1 as u32) & 0xffff;
                Ok(ProviderReturn::U32((y << 16) | x))
            }

#[inline]
fn dispatch_arm_user_get_message_time(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(crt.last_message_time)) }
