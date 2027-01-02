#[inline]
fn dispatch_arm_user_create_window_ex_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let class_selector = frame.arguments[1];
                let class_name = if class_selector < 0x1_0000 {
                    crt.window_classes
                        .iter()
                        .find(|(_, class)| class.atom == class_selector)
                        .map(|(name, _)| name.clone())
                } else {
                    Some(read_guest_ascii(io, class_selector)?)
                };
                let Some(class_name) = class_name else {
                    return Err(DispatchError::GuestIo(format!(
                        "CreateWindowExA unknown class atom {class_selector:#x}"
                    )));
                };
                let Some(class) = crt.window_classes.get(&class_name).cloned() else {
                    return Err(DispatchError::GuestIo(format!(
                        "CreateWindowExA class not registered: {class_name}"
                    )));
                };
                if class.wnd_proc == 0 {
                    return Err(DispatchError::GuestIo(
                        "CreateWindowExA class has null WndProc".into(),
                    ));
                }
                let hwnd = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                let title = read_guest_ascii(io, frame.arguments[2]).unwrap_or_default();
                eprintln!("CREATEWINDOW class={class_name:?} title={title:?} proc={:#x} style={:#x} rect={:?},{:?},{:?},{:?}", class.wnd_proc, frame.arguments[3], frame.arguments[4] as i32, frame.arguments[5] as i32, frame.arguments[6] as i32, frame.arguments[7] as i32);
                crt.window_proc.insert(hwnd, class.wnd_proc);
                crt.window_class.insert(hwnd, class_name.clone());
                crt.window_text.insert(hwnd, title);
                let x = if frame.arguments[4] == 0x8000_0000 {
                    0
                } else {
                    frame.arguments[4] as i32
                };
                let y = if frame.arguments[5] == 0x8000_0000 {
                    0
                } else {
                    frame.arguments[5] as i32
                };
                let width = frame.arguments[6] as i32;
                let height = frame.arguments[7] as i32;
                crt.window_rect
                    .insert(hwnd, (x, y, x.wrapping_add(width), y.wrapping_add(height)));
                let style = frame.arguments[3];
                crt.window_style.insert(hwnd, style);
                crt.window_long.insert((hwnd, -20), frame.arguments[0]);
                crt.window_long.insert((hwnd, -6), frame.arguments[10]);
                let parent = frame.arguments[8];
                if parent != 0 {
                    crt.window_parent.insert(hwnd, parent);
                }
                if style & 0x4000_0000 != 0 {
                    crt.window_id.insert(hwnd, frame.arguments[9]);
                }
                crt.window_enabled.insert(hwnd, true);
                crt.window_minimized.insert(hwnd, false);
                let create_struct = io.allocate(48).map_err(DispatchError::GuestIo)?;
                io.write_bytes(create_struct, &[0u8; 48])
                    .map_err(DispatchError::GuestIo)?;
                let fields = [
                    frame.arguments[11],
                    frame.arguments[10],
                    frame.arguments[9],
                    frame.arguments[8],
                    frame.arguments[7],
                    frame.arguments[6],
                    frame.arguments[5],
                    frame.arguments[4],
                    frame.arguments[3],
                    frame.arguments[2],
                    class_selector,
                    frame.arguments[0],
                ];
                let mut struct_bytes = Vec::with_capacity(48);
                for value in fields {
                    struct_bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(create_struct, &struct_bytes)
                    .map_err(DispatchError::GuestIo)?;
                let cbt_struct = io.allocate(8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(cbt_struct, &[0u8; 8])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(cbt_struct, create_struct)
                    .map_err(DispatchError::GuestIo)?;
                let hook_call = crt
                    .hooks
                    .values()
                    .find(|(id_hook, ..)| *id_hook == 5)
                    .filter(|(_, lpfn, ..)| *lpfn != 0)
                    .map(|(_, lpfn, ..)| GuestCall {
                        target: *lpfn,
                        arguments: vec![3, hwnd, cbt_struct],
                    });
                Ok(ProviderReturn::WindowCreation(WindowCreation {
                    hwnd,
                    create_struct,
                    hook_call,
                }))
            }

#[inline]
fn dispatch_arm_user_def_window_proc_a(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                let message = frame.arguments[1];
                let result = if message == 0x81 { 1 } else { 0 };
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_user_get_parent(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    crt.window_parent.get(&hwnd).copied().unwrap_or(0),
                ))
            }

#[inline]
fn dispatch_arm_user_set_window_long_a(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                let value = frame.arguments[2];
                if !crt.window_proc.contains_key(&hwnd) {
                    crt.last_error = 1400;
                    return Ok(ProviderReturn::U32(0));
                }
                let old = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else if index == -12 {
                    crt.window_id.get(&hwnd).copied().unwrap_or(0)
                } else if index == -16 {
                    crt.window_style.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                if index == -4 {
                    crt.window_proc.insert(hwnd, value);
                } else if index == -12 {
                    crt.window_id.insert(hwnd, value);
                } else if index == -16 {
                    crt.window_style.insert(hwnd, value);
                } else {
                    crt.window_long.insert((hwnd, index), value);
                }
                Ok(ProviderReturn::U32(old))
            }

#[inline]
fn dispatch_arm_user_get_window_long_a(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                if !crt.window_proc.contains_key(&hwnd) {
                    crt.last_error = 1400;
                    return Ok(ProviderReturn::U32(0));
                }
                let value = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else if index == -12 {
                    crt.window_id.get(&hwnd).copied().unwrap_or(0)
                } else if index == -16 {
                    crt.window_style.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                Ok(ProviderReturn::U32(value))
            }

#[inline]
fn dispatch_arm_user_call_next_hook_ex() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(0)) }

#[inline]
fn dispatch_arm_user_load_menu_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let module = frame.arguments[0];
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let key = ResourceKey::from_guest(io, frame.arguments[1])?;
                let Some((data_rva, size)) = find_pe_resource(io, base, &ResourceKey::Id(4), &key)?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                if size < 4 {
                    return Err(DispatchError::GuestIo("menu resource too small".into()));
                }
                let data = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("menu resource overflow".into()))?;
                let end = data
                    .checked_add(size)
                    .ok_or_else(|| DispatchError::GuestIo("menu resource overflow".into()))?;
                let _version = io_u16(io, data)?;
                let header_size = u32::from(io_u16(io, data + 2)?);
                let mut cursor = data
                    .checked_add(4)
                    .and_then(|value| value.checked_add(header_size))
                    .ok_or_else(|| DispatchError::GuestIo("menu header overflow".into()))?;
                let items = parse_menu_level(
                    io,
                    &mut cursor,
                    end,
                    &mut crt.menus,
                    &mut crt.next_menu_handle,
                    0,
                )?;
                let handle = crt.next_menu_handle;
                crt.next_menu_handle = crt.next_menu_handle.saturating_add(4);
                let menu = Menu { items };
                if menu_trace_enabled() {
                    eprintln!(
                        "MENU_LOAD handle={handle:#010x} module={base:#010x} resource={key:?} items={}",
                        menu_snapshot(&menu)
                    );
                }
                crt.menus.insert(handle, menu);
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_set_menu(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let menu = frame.arguments[1];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                if menu != 0 && !crt.menus.contains_key(&menu) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_menu.insert(hwnd, menu);
                // SetMenu changes the non-client menu immediately on Win32.
                let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                if menu_trace_enabled() {
                    let snapshot = crt.menus.get(&menu).map(menu_snapshot).unwrap_or_default();
                    eprintln!("MENU_SET hwnd={hwnd:#010x} menu={menu:#010x} items={snapshot}");
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_draw_menu_bar(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let drawn = draw_menu_bar_surface(io, crt, hwnd)?;
                Ok(ProviderReturn::U32(u32::from(drawn)))
            }

#[inline]
fn dispatch_arm_user_remove_menu(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let flags = frame.arguments[2];
                let (removed_item, remaining) = {
                    let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    let removed_item = if flags & MF_BYPOSITION != 0 {
                        let index = item as usize;
                        (index < menu.items.len()).then(|| menu.items.remove(index))
                    } else if let Some(index) = menu.items.iter().position(|entry| entry.id == item)
                    {
                        Some(menu.items.remove(index))
                    } else {
                        None
                    };
                    (removed_item, menu_snapshot(menu))
                };
                let changed = removed_item.is_some();
                if changed {
                    if let Some(hwnd) = crt
                        .window_menu
                        .iter()
                        .find_map(|(hwnd, attached)| (*attached == menu_handle).then_some(*hwnd))
                    {
                        let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                    }
                }
                if menu_trace_enabled() {
                    eprintln!(
                        "MENU_REMOVE caller={:#010x} menu={menu_handle:#010x} item={item:#010x} flags={flags:#010x} removed={removed_item:?} remaining={}",
                        frame.return_address,
                        remaining
                    );
                }
                Ok(ProviderReturn::U32(u32::from(changed)))
            }

#[inline]
fn dispatch_arm_user_get_sub_menu(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let menu_handle = frame.arguments[0];
                let position = frame.arguments[1] as usize;
                let selected = crt
                    .menus
                    .get(&menu_handle)
                    .and_then(|menu| menu.items.get(position))
                    .cloned();
                let result = selected
                    .as_ref()
                    .and_then(|item| item.submenu)
                    .filter(|submenu| crt.menus.contains_key(submenu))
                    .unwrap_or(0);
                if menu_trace_enabled() {
                    let submenu = crt
                        .menus
                        .get(&result)
                        .map(menu_snapshot)
                        .unwrap_or_default();
                    eprintln!(
                        "MENU_GET_SUBMENU caller={:#010x} menu={menu_handle:#010x} position={position} selected={selected:?} result={result:#010x} submenu_items={submenu}",
                        frame.return_address
                    );
                }
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_user_check_menu_item(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let check = frame.arguments[2];
                let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let index = if check & MF_BYPOSITION != 0 {
                    let index = item as usize;
                    (index < menu.items.len()).then_some(index)
                } else {
                    menu.items.iter().position(|entry| entry.id == item)
                };
                let Some(index) = index else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let old = menu.items[index].flags & MF_CHECKED;
                if check & MF_CHECKED != 0 {
                    menu.items[index].flags |= MF_CHECKED;
                } else {
                    menu.items[index].flags &= !MF_CHECKED;
                }
                Ok(ProviderReturn::U32(old))
            }

#[inline]
fn dispatch_arm_user_set_window_text_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let text_pointer = frame.arguments[1];
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let text = if text_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, text_pointer)?
                };
                crt.window_text.insert(hwnd, text);
                invalidate_modal_owner_draw(crt,hwnd);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_call_window_proc_a(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                let previous = frame.arguments[0];
                let message = frame.arguments[2];
                if (0x7ffe_0000..0x7fff_0000).contains(&previous) {
                    let result = if message == 0x81 { 1 } else { 0 };
                    Ok(ProviderReturn::U32(result))
                } else {
                    Ok(ProviderReturn::GuestCallSequence {
                        calls: vec![GuestCall { target: previous, arguments: frame.arguments[1..5].to_vec() }],
                        final_eax: None,
                    })
                }
            }

#[inline]
fn dispatch_arm_user_post_message_a(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.message_time = crt.message_time.wrapping_add(1);
                let time = crt.message_time;
                crt.message_queue.push_back(GuestMessage {
                    hwnd,
                    message: frame.arguments[1],
                    wparam: frame.arguments[2],
                    lparam: frame.arguments[3],
                    time,
                    pt_x: crt.last_message_pos.0,
                    pt_y: crt.last_message_pos.1,
                });
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_get_client_rect(identity: &ImportIdentity, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                let output = frame.arguments[1];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let rect = if hwnd == DESKTOP_WINDOW_HANDLE {
                    match (i32::try_from(crt.ddraw.display_width), i32::try_from(crt.ddraw.display_height)) {
                        (Ok(w), Ok(h)) if w > 0 && h > 0 => Some((0, 0, w, h)),
                        _ => None,
                    }
                } else { crt.window_rect.get(&hwnd).copied() };
                let Some((left, top, right, bottom)) = rect else {
                    return Ok(ProviderReturn::U32(0));
                };
                let (l, t, r, b) = if matches!(identity.symbol, ImportSymbol::Name(ref name) if name == "GetClientRect")
                {
                    (0, 0, right.wrapping_sub(left), bottom.wrapping_sub(top))
                } else {
                    let Some((x, y)) = window_screen_origin(crt, hwnd) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    (x, y, x.wrapping_add(right.wrapping_sub(left)), y.wrapping_add(bottom.wrapping_sub(top)))
                };
                let mut bytes = Vec::with_capacity(16);
                for value in [l, t, r, b] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_begin_defer_window_pos(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.defer_positions.insert(handle, Vec::new());
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_defer_window_pos(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let hwnd = frame.arguments[1];
                if !crt.defer_positions.contains_key(&handle)
                    || !crt.window_rect.contains_key(&hwnd)
                {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.defer_positions.entry(handle).or_default().push((
                    hwnd,
                    frame.arguments[3] as i32,
                    frame.arguments[4] as i32,
                    frame.arguments[5] as i32,
                    frame.arguments[6] as i32,
                    frame.arguments[7],
                ));
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_user_end_defer_window_pos(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let Some(entries) = crt.defer_positions.remove(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                for (hwnd, x, y, cx, cy, flags) in entries {
                    let Some(&(left, top, right, bottom)) = crt.window_rect.get(&hwnd) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    let (x, y) = if flags & 2 != 0 { (left, top) } else { (x, y) };
                    let (cx, cy) = if flags & 1 != 0 { (right.wrapping_sub(left), bottom.wrapping_sub(top)) } else { (cx, cy) };
                    crt.window_rect.insert(hwnd, (x, y, x.wrapping_add(cx), y.wrapping_add(cy)));
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_get_top_window(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let parent = frame.arguments[0];
                let result = crt
                    .window_proc
                    .keys()
                    .copied()
                    .find(|candidate| {
                        crt.window_parent.get(candidate).copied().unwrap_or(0) == parent
                    })
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(result))
            }
