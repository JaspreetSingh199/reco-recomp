
fn gdi_blit(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    dest_hdc: u32,
    dx: i32,
    dy: i32,
    dw: i32,
    dh: i32,
    src_hdc: u32,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
) -> Result<(), DispatchError> {
    if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
        return Ok(());
    }
    let dest_dc = match crt.gdi_objects.get(&dest_hdc) {
        Some(GdiObject::Dc(dc)) => dc.clone(),
        _ => {
            return Err(DispatchError::GuestIo(format!(
                "blit destination {dest_hdc:#x} is not a DC"
            )))
        }
    };
    let src_dc = match crt.gdi_objects.get(&src_hdc) {
        Some(GdiObject::Dc(dc)) => dc.clone(),
        _ => {
            return Err(DispatchError::GuestIo(format!(
                "blit source {src_hdc:#x} is not a DC"
            )))
        }
    };
    let src_bitmap = match crt.gdi_objects.get(&src_dc.bitmap) {
        Some(GdiObject::Bitmap(bitmap)) => bitmap.clone(),
        _ => {
            return Err(DispatchError::GuestIo(format!(
                "blit source DC has no bitmap"
            )))
        }
    };
    if src_bitmap.bpp != 32 || src_bitmap.width <= 0 || src_bitmap.height <= 0 {
        return Err(DispatchError::GuestIo("GDI blit requires a valid 32-bit source bitmap".into()));
    }
    let src_len = (src_bitmap.width as usize)
        .checked_mul(src_bitmap.height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("GDI blit source size overflow".into()))?;
    let src_bytes = io.read_bytes(src_bitmap.pixels, src_len).map_err(DispatchError::GuestIo)?;
    let dest_bitmap = match crt.gdi_objects.get(&dest_dc.bitmap) {
        Some(GdiObject::Bitmap(bitmap)) => Some(bitmap.clone()),
        _ => None,
    };
    // Modal SRCCOPY must never fall through to the gameplay primary, even
    // if a malformed or oversized client rectangle cannot be allocated.
    let modal_target=dest_dc.is_window_dc && modal_owns_window(crt,dest_dc.hwnd);
    let primary = if dest_dc.is_window_dc && !modal_target {
        crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned()
    } else {
        None
    };
    // Clip to destination bounds.
    let (dest_w, dest_h) = if modal_target {
        let Some(canvas)=modal_canvas(crt,dest_dc.hwnd) else {return Err(DispatchError::GuestIo("invalid modal blit target".into()));};
        (canvas.width,canvas.height)
    } else if let Some(bitmap) = &dest_bitmap {
        (bitmap.width, bitmap.height)
    } else if let Some(surface) = &primary {
        (surface.width as i32, surface.height as i32)
    } else {
        return Ok(());
    };
    let (mut x0,mut y0,mut x1,mut y1)=(dx.max(0),dy.max(0),dx.saturating_add(dw).min(dest_w),dy.saturating_add(dh).min(dest_h));
    if modal_target {
        if let Some(&(l,t,r,b))=crt.modal_paint_clips.get(&dest_hdc){
            x0=x0.max(l);y0=y0.max(t);x1=x1.min(r);y1=y1.min(b);
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let source_point=|x:i32,y:i32|->(i64,i64){
        (i64::from(sx)+(i64::from(x)-i64::from(dx))*i64::from(sw)/i64::from(dw),
         i64::from(sy)+(i64::from(y)-i64::from(dy))*i64::from(sh)/i64::from(dh))
    };
    let sample = |x: i32, y: i32| -> [u8; 4] {
        let px = (i64::from(sx) + (i64::from(x) - i64::from(dx)) * i64::from(sw) / i64::from(dw))
            .clamp(0, i64::from(src_bitmap.width - 1)) as usize;
        let py = (i64::from(sy) + (i64::from(y) - i64::from(dy)) * i64::from(sh) / i64::from(dh))
            .clamp(0, i64::from(src_bitmap.height - 1)) as usize;
        let offset = (py * src_bitmap.width as usize + px) * 4;
        [
            src_bytes[offset],
            src_bytes[offset + 1],
            src_bytes[offset + 2],
            src_bytes[offset + 3],
        ]
    };
    if modal_target {
        let canvas=modal_canvas(crt,dest_dc.hwnd).ok_or_else(||DispatchError::GuestIo("modal blit target unavailable".into()))?;
        for y in y0..y1 {
            for x in x0..x1 {
                // Unlike the legacy primary path, do not smear the source
                // edge over a modal client when a bitmap read is out of bounds.
                let (sx,sy)=source_point(x,y);
                if sx<0||sy<0||sx>=i64::from(src_bitmap.width)||sy>=i64::from(src_bitmap.height){continue;}
                let mut pixel=sample(x,y);
                pixel[3]=255;
                let at=(y as usize*canvas.width as usize+x as usize)*4;
                canvas.pixels[at..at+4].copy_from_slice(&pixel);
            }
        }
    } else if let Some(bitmap) = dest_bitmap {
        let mut rows = Vec::new();
        for y in y0..y1 {
            let mut row = Vec::with_capacity(((x1 - x0) * 4) as usize);
            for x in x0..x1 {
                row.extend_from_slice(&sample(x, y));
            }
            rows.push((y, row));
        }
        for (y, row) in rows {
            let offset = (y * bitmap.width + x0) * 4;
            io.write_bytes(bitmap.pixels + offset as u32, &row)
                .map_err(DispatchError::GuestIo)?;
        }
    } else if let Some(surface) = primary {
        let bpp_bytes = ddraw_bpp_bytes(surface.bpp)? as usize;
        let pitch = if surface.pitch == 0 {
            ddraw_pitch(surface.width, surface.bpp)? as usize
        } else {
            surface.pitch as usize
        };
        let row_bytes = (surface.width as usize)
            .checked_mul(bpp_bytes)
            .ok_or_else(|| DispatchError::GuestIo("GDI blit row size overflow".into()))?;
        if surface.pixels == 0 || pitch < row_bytes {
            return Err(DispatchError::GuestIo(
                "GDI blit destination surface has invalid backing storage".into(),
            ));
        }
        let palette = crt.ddraw.palettes.get(&surface.palette);
        let masks = match surface.bpp {
            8 => None,
            16 => Some([surface.pixel_format.red_mask, surface.pixel_format.green_mask,
                        surface.pixel_format.blue_mask, surface.pixel_format.alpha_mask]),
            24 | 32 => Some(ddraw_wide_rgb_masks(surface.pixel_format, surface.bpp)?),
            other => return Err(DispatchError::GuestIo(format!("unsupported GDI window blit depth {other}"))),
        };
        let unused = masks.map_or(0, |m| {
            let limit = match surface.bpp { 16 => 0xffff, 24 => 0x00ff_ffff, _ => u32::MAX };
            limit & !(m[0] | m[1] | m[2] | m[3])
        });
        let mut rows = Vec::new();
        let span = ((x1 - x0) as usize) * bpp_bytes;
        for y in y0..y1 {
            let offset = (y as usize).checked_mul(pitch)
                .and_then(|n| n.checked_add(x0 as usize * bpp_bytes))
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| DispatchError::GuestIo("GDI blit destination offset overflow".into()))?;
            let address = surface.pixels.checked_add(offset)
                .ok_or_else(|| DispatchError::GuestIo("GDI blit destination address overflow".into()))?;
            // Only the clipped span is read, and only for formats with unused bits.
            let old = if unused != 0 {
                Some(io.read_bytes(address, span).map_err(DispatchError::GuestIo)?)
            } else { None };
            let mut row = Vec::with_capacity(span);
            for x in x0..x1 {
                let [b, g, r, a] = sample(x, y);
                match surface.bpp {
                    8 => {
                        let index = if let Some(palette) = palette {
                            palette
                                .entries
                                .iter()
                                .enumerate()
                                .min_by_key(|(_, entry)| {
                                    let pr = (**entry & 0xff) as i32;
                                    let pg = ((**entry >> 8) & 0xff) as i32;
                                    let pb = ((**entry >> 16) & 0xff) as i32;
                                    let dr = pr - r as i32;
                                    let dg = pg - g as i32;
                                    let db = pb - b as i32;
                                    dr * dr + dg * dg + db * db
                                })
                                .map(|(index, _)| index)
                                .unwrap_or(0)
                        } else {
                            ((r as u16 + g as u16 + b as u16) / 3) as usize
                        };
                        row.push(index.min(255) as u8);
                    }
                    16 | 24 | 32 => {
                        let [rm, gm, bm, am] = masks.unwrap();
                        let preserved = old.as_ref().map_or(0, |bytes| {
                            let at = (x - x0) as usize * bpp_bytes;
                            ddraw_read_packed_pixel(&bytes[at..at+bpp_bytes]) & unused
                        });
                        let value = preserved | ddraw_pack_channel(r, rm) | ddraw_pack_channel(g, gm)
                            | ddraw_pack_channel(b, bm) | ddraw_pack_channel(a, am);
                        row.extend_from_slice(&value.to_le_bytes()[..bpp_bytes]);
                    }
                    _ => unreachable!("format checked before staging"),
                }
            }
            rows.push((address, row));
        }
        for (address, row) in rows {
            io.write_bytes(address, &row).map_err(DispatchError::GuestIo)?;
        }
    }
    Ok(())
}

fn parse_injected_command(value: &str) -> Result<u32, String> {
    let parsed = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse::<u32>()
    }
    .map_err(|_| format!("invalid RECOIL_INJECT_COMMAND value {value:?}"))?;
    if parsed == 0 || parsed > u16::MAX as u32 {
        return Err(format!(
            "RECOIL_INJECT_COMMAND must be a nonzero WM_COMMAND ID <= 0xffff, got {parsed:#x}"
        ));
    }
    Ok(parsed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InjectedCommand {
    command_id: u32,
    after_screen_object: Option<u32>,
}

fn parse_injected_u32(value: &str, context: &str) -> Result<u32, String> {
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse::<u32>()
    }
    .map_err(|_| format!("invalid {context} value {value:?}"))
}

/// Sequence syntax: "0x68,0x9c55@0x004f3e70". A command with an
/// @screen-object suffix is held until that object is the active top screen
/// and the manager's pending-event queue has drained.
fn parse_injected_command_sequence(value: &str) -> Result<VecDeque<InjectedCommand>, String> {
    let mut commands = VecDeque::new();
    for token in value.split(',') {
        let token = token.trim();
        if token.is_empty() {
            return Err("RECOIL_INJECT_COMMAND_SEQUENCE contains an empty command".into());
        }
        let (command, screen) = match token.split_once('@') {
            Some((command, screen)) if !screen.trim().is_empty() => {
                (command.trim(), Some(screen.trim()))
            }
            Some(_) => {
                return Err(format!(
                    "invalid command sequence token {token:?}: missing screen object after @"
                ))
            }
            None => (token, None),
        };
        let command_id = parse_injected_command(command)?;
        let after_screen_object = screen
            .map(|value| parse_injected_u32(value, "screen object"))
            .transpose()?;
        if after_screen_object == Some(0) {
            return Err("screen object address must be nonzero".into());
        }
        commands.push_back(InjectedCommand {
            command_id,
            after_screen_object,
        });
        if commands.len() > 16 {
            return Err("RECOIL_INJECT_COMMAND_SEQUENCE is limited to 16 commands".into());
        }
    }
    Ok(commands)
}

fn active_screen_object(io: &dyn GuestIo) -> Result<Option<u32>, DispatchError> {
    let index = io.read_u32(0x004f_3d70).map_err(DispatchError::GuestIo)?;
    if index == u32::MAX || index > 31 {
        return Ok(None);
    }
    let pending = io.read_u32(0x004f_3dec).map_err(DispatchError::GuestIo)?;
    if pending != 0 {
        return Ok(None);
    }
    let slot = 0x004f_3d80u32
        .checked_add(
            index
                .checked_mul(4)
                .ok_or_else(|| DispatchError::GuestIo("active screen index overflow".into()))?,
        )
        .ok_or_else(|| DispatchError::GuestIo("active screen slot overflow".into()))?;
    let object = io.read_u32(slot).map_err(DispatchError::GuestIo)?;
    Ok((object != 0).then_some(object))
}

fn initialize_injected_commands(crt: &mut CrtState) -> Result<(), DispatchError> {
    if crt.injected_commands_initialized {
        return Ok(());
    }
    crt.injected_commands_initialized = true;
    let sequence = std::env::var("RECOIL_INJECT_COMMAND_SEQUENCE").ok();
    let single = std::env::var("RECOIL_INJECT_COMMAND").ok();
    if sequence.is_some() && single.is_some() {
        return Err(DispatchError::GuestIo(
            "set either RECOIL_INJECT_COMMAND_SEQUENCE or RECOIL_INJECT_COMMAND, not both".into(),
        ));
    }
    if let Some(value) = sequence {
        crt.injected_commands =
            parse_injected_command_sequence(&value).map_err(DispatchError::GuestIo)?;
    } else if let Some(value) = single {
        crt.injected_commands.push_back(InjectedCommand {
            command_id: parse_injected_command(&value).map_err(DispatchError::GuestIo)?,
            after_screen_object: None,
        });
    }
    if !crt.injected_commands.is_empty() {
        crt.injected_command_hwnd = std::env::var("RECOIL_INJECT_COMMAND_HWND")
            .ok()
            .map(|value| parse_injected_u32(&value, "RECOIL_INJECT_COMMAND_HWND"))
            .transpose()
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(())
}

fn enqueue_next_injected_command(
    crt: &mut CrtState,
    io: &dyn GuestIo,
) -> Result<bool, DispatchError> {
    initialize_injected_commands(crt)?;
    let Some(command) = crt.injected_commands.front().copied() else {
        return Ok(false);
    };
    if let Some(expected) = command.after_screen_object {
        if active_screen_object(io)? != Some(expected) {
            return Ok(false);
        }
    }
    let requested_hwnd = crt.injected_command_hwnd;
    enqueue_injected_command(crt, command.command_id, requested_hwnd)
        .map_err(DispatchError::GuestIo)?;
    crt.injected_commands.pop_front();
    Ok(true)
}

fn root_window(crt: &CrtState, hwnd: u32) -> Option<u32> {
    if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
        return None;
    }
    let mut current = hwnd;
    for _ in 0..=crt.window_parent.len() {
        match crt.window_parent.get(&current).copied() {
            Some(parent) if parent != 0 && crt.window_proc.contains_key(&parent) => {
                current = parent;
            }
            _ => return Some(current),
        }
    }
    None
}

fn enqueue_injected_command(
    crt: &mut CrtState,
    command_id: u32,
    requested_hwnd: Option<u32>,
) -> Result<u32, String> {
    if command_id == 0 || command_id > u16::MAX as u32 {
        return Err(format!(
            "WM_COMMAND ID must be in 1..=0xffff, got {command_id:#x}"
        ));
    }
    let hwnd = match requested_hwnd {
        Some(value) => root_window(crt, value).ok_or_else(|| {
            format!(
                "cannot inject WM_COMMAND: requested guest window {value:#010x} is not registered"
            )
        })?,
        None => {
            let focused_root = root_window(crt, crt.focused_window);
            let focused_menu_root =
                focused_root.filter(|candidate| crt.window_menu.contains_key(candidate));
            let any_menu_root = crt
                .window_menu
                .keys()
                .copied()
                .find_map(|candidate| root_window(crt, candidate))
                .filter(|candidate| crt.window_menu.contains_key(candidate));
            focused_menu_root
                .or(any_menu_root)
                .or(focused_root)
                .or_else(|| {
                    crt.window_proc
                        .keys()
                        .copied()
                        .find_map(|candidate| root_window(crt, candidate))
                })
                .ok_or_else(|| {
                    "cannot inject WM_COMMAND: no registered top-level guest window".to_owned()
                })?
        }
    };
    push_guest_message(crt, hwnd, 0x0111, command_id, 0);
    crt.synthetic_command_sent = true;
    eprintln!(
        "INJECT_WM_COMMAND hwnd={hwnd:#010x} command_id={command_id:#06x} wparam={command_id:#010x} lparam=0"
    );
    Ok(hwnd)
}

// The compatibility window model does not decorate nonclient borders. A
// WS_CHILD rectangle is stored relative to its parent's client origin;
// top-level and owned popup rectangles are already in screen coordinates.
fn window_screen_origin(crt: &CrtState, mut hwnd: u32) -> Option<(i32, i32)> {
    let (mut x, mut y) = (0i32, 0i32);
    for _ in 0..=crt.window_rect.len() {
        if hwnd == DESKTOP_WINDOW_HANDLE { return Some((x, y)); }
        let &(left, top, _, _) = crt.window_rect.get(&hwnd)?;
        x = x.checked_add(left)?;
        y = y.checked_add(top)?;
        if crt.window_style.get(&hwnd).copied().unwrap_or(0) & 0x4000_0000 == 0 {
            return Some((x, y));
        }
        hwnd = *crt.window_parent.get(&hwnd)?;
    }
    None // invalid parent cycle
}

pub(crate) fn update_live_client_cursor(crt: &mut CrtState, hwnd: u32, point: (i32, i32)) {
    let (left, top) = window_screen_origin(crt, hwnd).unwrap_or((0, 0));
    crt.cursor_position = (point.0.wrapping_add(left), point.1.wrapping_add(top));
}

pub(crate) fn live_window(crt: &CrtState) -> u32 {
    root_window(crt, crt.focused_window)
        .or_else(|| initial_message_window(crt))
        .unwrap_or(0)
}
fn initial_message_window(crt: &CrtState) -> Option<u32> {
    let mut top_level = crt
        .window_proc
        .keys()
        .copied()
        .filter(|hwnd| {
            crt.window_style
                .get(hwnd)
                .is_none_or(|style| *style & 0x4000_0000 == 0)
        })
        .collect::<Vec<_>>();
    if top_level.is_empty() {
        return None;
    }
    let rank = |hwnd: &u32| {
        let visible = crt.window_visible.get(hwnd).copied().unwrap_or(false);
        let has_menu = crt.window_menu.get(hwnd).copied().unwrap_or(0) != 0;
        match (visible, has_menu) {
            (true, true) => 0,
            (false, true) => 1,
            (true, false) => 2,
            (false, false) => 3,
        }
    };
    top_level.sort_by_key(rank);
    top_level.first().copied()
}
