
fn dinput_interface_method(
    index: usize,
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let this = frame.arguments.first().copied().unwrap_or(0);
    if !crt.dinput.interfaces.contains(&this) {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    let result = match index {
        0 => {
            let iid_pointer = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            if iid_pointer == 0 || output == 0 {
                DIERR_INVALIDPARAM
            } else {
                let iid = io
                    .read_bytes(iid_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                if iid.as_slice() != IID_IUNKNOWN_BYTES && iid.as_slice() != IID_IDIRECTINPUTA_BYTES
                {
                    DIERR_NOINTERFACE
                } else {
                    dinput_refcount(this, 1, io)?;
                    io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                    DI_OK
                }
            }
        }
        1 => return Ok(ProviderReturn::U32(dinput_refcount(this, 1, io)?)),
        2 => {
            let count = dinput_refcount(this, -1, io)?;
            if count == 0 {
                crt.dinput.interfaces.remove(&this);
                io.free(this).map_err(DispatchError::GuestIo)?;
            }
            return Ok(ProviderReturn::U32(count));
        }
        3 => {
            let guid_pointer = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            let outer = frame.arguments.get(3).copied().unwrap_or(0);
            if guid_pointer == 0 || output == 0 {
                DIERR_INVALIDPARAM
            } else if outer != 0 {
                CLASS_E_NOAGGREGATION
            } else {
                let guid_bytes = io
                    .read_bytes(guid_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                let guid: [u8; 16] = guid_bytes
                    .try_into()
                    .map_err(|_| DispatchError::GuestIo("DirectInput GUID size mismatch".into()))?;
                if guid != GUID_SYS_KEYBOARD_BYTES && guid != GUID_SYS_MOUSE_BYTES {
                    DIERR_UNSUPPORTED
                } else {
                    ensure_dinput_vtables(crt, io)?;
                    let device = io.allocate(8).map_err(DispatchError::GuestIo)?;
                    io.write_u32(device, crt.dinput.device_vtable)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(
                        device.checked_add(4).ok_or_else(|| {
                            DispatchError::GuestIo("DirectInput device refcount overflow".into())
                        })?,
                        1,
                    )
                    .map_err(DispatchError::GuestIo)?;
                    io.write_u32(output, device)
                        .map_err(DispatchError::GuestIo)?;
                    crt.dinput.devices.insert(
                        device,
                        DinputDevice {
                            guid,
                            ..DinputDevice::default()
                        },
                    );
                    if std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
                        eprintln!("DINPUT_CREATE_DEVICE guid={guid:02x?} device={device:#010x}");
                    }
                    DI_OK
                }
            }
        }
        4 | 5 | 7 => DI_OK,
        _ => DIERR_UNSUPPORTED,
    };
    Ok(ProviderReturn::U32(result))
}

// Replay relative mouse motion and button transitions through DIMOUSESTATE.
fn replay_mouse(
    replay: &str,
    device: &mut DinputDevice,
    io: &dyn GuestIo,
    bytes: &mut [u8],
) -> Result<(), DispatchError> {
    let Some(event) = replay.split(';').nth(device.mouse_replay_step) else {
        return Ok(());
    };
    let invalid = || DispatchError::GuestIo("expected mouse replay dx,dy,button@screen".into());
    let (fields, screen) = event.split_once('@').ok_or_else(invalid)?;
    let screen =
        parse_injected_u32(screen, "mouse replay screen").map_err(DispatchError::GuestIo)?;
    if active_screen_object(io)? != Some(screen) {
        return Ok(());
    }
    let mut fields = fields.split(',');
    let dx: i32 = fields
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid)?;
    let dy: i32 = fields
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid)?;
    let button = match (fields.next(), fields.next()) {
        (Some("0"), None) => 0,
        (Some("1"), None) => 0x80,
        _ => return Err(invalid()),
    };
    bytes[..4].copy_from_slice(&dx.to_le_bytes());
    bytes[4..8].copy_from_slice(&dy.to_le_bytes());
    bytes[12] = button;
    device.mouse_replay_step += 1;
    eprintln!(
        "DINPUT_MOUSE_REPLAY screen={screen:#010x} dx={dx} dy={dy} left={}",
        button != 0
    );
    Ok(())
}

fn replay_keyboard(
    replay: &str,
    step: usize,
    requested: u32,
    stride: usize,
    time: u32,
    return_address: u32,
    io: &dyn GuestIo,
) -> Result<Vec<u8>, DispatchError> {
    let mut bytes = Vec::new();
    let mut sequence = 0;
    for key in replay.split(';') {
        let invalid = || {
            DispatchError::GuestIo(
                "expected keyboard replay [+|-]scancode@screen with optional /return-address"
                    .into(),
            )
        };
        let (code, target) = key.split_once('@').ok_or_else(invalid)?;
        let (code, transitions): (&str, &[u32]) = if let Some(code) = code.strip_prefix('+') {
            (code, &[0x80])
        } else if let Some(code) = code.strip_prefix('-') {
            (code, &[0])
        } else {
            (code, &[0x80, 0])
        };
        let entry_start = sequence;
        sequence += transitions.len();
        if sequence <= step {
            continue;
        }
        let (screen, caller) = target
            .split_once('/')
            .map_or((target, None), |(screen, caller)| (screen, Some(caller)));
        let screen =
            parse_injected_u32(screen, "keyboard replay screen").map_err(DispatchError::GuestIo)?;
        if active_screen_object(io)? != Some(screen) {
            break;
        }
        if let Some(caller) = caller.filter(|_| step <= entry_start) {
            let expected = parse_injected_u32(caller, "keyboard replay return address")
                .map_err(DispatchError::GuestIo)?;
            if return_address != expected {
                break;
            }
        }
        let code =
            parse_injected_u32(code, "keyboard scan code").map_err(DispatchError::GuestIo)?;
        if code > u8::MAX.into() {
            return Err(invalid());
        }
        for (event, value) in transitions.iter().enumerate() {
            let sequence = entry_start + event;
            if sequence < step || bytes.len() / stride == requested as usize {
                continue;
            }
            bytes.extend_from_slice(&code.to_le_bytes());
            bytes.extend_from_slice(&value.to_le_bytes());
            bytes.extend_from_slice(&time.to_le_bytes());
            bytes.extend_from_slice(&(sequence as u32).to_le_bytes());
            bytes.resize(bytes.len() + stride - 16, 0);
        }
        if bytes.len() / stride == requested as usize {
            break;
        }
    }
    Ok(bytes)
}

fn dinput_device_method(
    index: usize,
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let this = frame.arguments.first().copied().unwrap_or(0);
    if !crt.dinput.devices.contains_key(&this) {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    let result = match index {
        0 => {
            let iid_pointer = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            if iid_pointer == 0 || output == 0 {
                DIERR_INVALIDPARAM
            } else {
                let iid = io
                    .read_bytes(iid_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                if iid.as_slice() != IID_IUNKNOWN_BYTES
                    && iid.as_slice() != IID_IDIRECTINPUTDEVICEA_BYTES
                    && iid.as_slice() != IID_IDIRECTINPUTDEVICE2A_BYTES
                {
                    DIERR_NOINTERFACE
                } else {
                    dinput_refcount(this, 1, io)?;
                    io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                    DI_OK
                }
            }
        }
        1 => return Ok(ProviderReturn::U32(dinput_refcount(this, 1, io)?)),
        2 => {
            let count = dinput_refcount(this, -1, io)?;
            if count == 0 {
                crt.dinput.devices.remove(&this);
                io.free(this).map_err(DispatchError::GuestIo)?;
            }
            return Ok(ProviderReturn::U32(count));
        }
        3 => {
            let output = frame.arguments.get(1).copied().unwrap_or(0);
            if output == 0 {
                DIERR_INVALIDPARAM
            } else {
                let size = io.read_u32(output).map_err(DispatchError::GuestIo)?;
                if size < 4 {
                    DIERR_INVALIDPARAM
                } else {
                    let mut bytes = vec![0; size.min(0x100) as usize];
                    bytes[..4].copy_from_slice(&size.to_le_bytes());
                    io.write_bytes(output, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    DI_OK
                }
            }
        }
        6 => {
            let property = frame.arguments.get(1).copied().unwrap_or(0);
            let header = frame.arguments.get(2).copied().unwrap_or(0);
            if property != 1 || header == 0 {
                DIERR_UNSUPPORTED
            } else {
                let header_size_address = header.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("DirectInput property header address overflow".into())
                })?;
                let data_address = header.checked_add(16).ok_or_else(|| {
                    DispatchError::GuestIo("DirectInput property data address overflow".into())
                })?;
                let size = io.read_u32(header).map_err(DispatchError::GuestIo)?;
                let header_size = io
                    .read_u32(header_size_address)
                    .map_err(DispatchError::GuestIo)?;
                if size < 20 || header_size < 16 {
                    DIERR_INVALIDPARAM
                } else {
                    let buffer_size = io.read_u32(data_address).map_err(DispatchError::GuestIo)?;
                    if let Some(device) = crt.dinput.devices.get_mut(&this) {
                        device.buffer_size = buffer_size;
                    }
                    DI_OK
                }
            }
        }
        7 => {
            crt.dinput.devices.get_mut(&this).unwrap().acquired = true;
            DI_OK
        }
        8 => {
            crt.dinput.devices.get_mut(&this).unwrap().acquired = false;
            DI_OK
        }
        9 => {
            let size = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            if size > 0x10000 || (size != 0 && output == 0) {
                DIERR_INVALIDPARAM
            } else if !crt
                .dinput
                .devices
                .get(&this)
                .is_some_and(|device| device.acquired)
            {
                DIERR_NOTACQUIRED
            } else if size != 0 {
                let device = crt.dinput.devices.get_mut(&this).unwrap();
                let mut bytes = vec![0; size as usize];
                if !device.traced_poll && std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
                    device.traced_poll = true;
                    eprintln!(
                        "DINPUT_FIRST_STATE guid={:02x?} bytes={size} return={:#010x}",
                        device.guid, frame.return_address
                    );
                }
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    if device.guid == GUID_SYS_MOUSE_BYTES && matches!(size, 16 | 20) {
                        live.mouse_state(&mut bytes[..16]);
                    } else if device.guid == GUID_SYS_KEYBOARD_BYTES && size == 256 {
                        bytes.copy_from_slice(&live.keys);
                    }
                    io.write_bytes(output, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(DI_OK));
                }
                if device.guid == GUID_SYS_MOUSE_BYTES && size == 16 {
                    if let Ok(replay) = std::env::var("RECOIL_REPLAY_MOUSE") {
                        replay_mouse(&replay, device, io, &mut bytes)?;
                    }
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                DI_OK
            } else {
                DI_OK
            }
        }
        10 => {
            let object_size = frame.arguments.get(1).copied().unwrap_or(0);
            let count_pointer = frame.arguments.get(3).copied().unwrap_or(0);
            if object_size < 16 || count_pointer == 0 {
                DIERR_INVALIDPARAM
            } else if !crt
                .dinput
                .devices
                .get(&this)
                .is_some_and(|device| device.acquired)
            {
                DIERR_NOTACQUIRED
            } else {
                let device = crt.dinput.devices.get_mut(&this).unwrap();
                let mut count = 0;
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    if device.guid == GUID_SYS_KEYBOARD_BYTES && matches!(object_size, 16 | 20) {
                        let requested =
                            io.read_u32(count_pointer).map_err(DispatchError::GuestIo)?;
                        let bytes = live.keyboard_data(
                            object_size as usize,
                            requested.min(device.buffer_size) as usize,
                            frame.arguments[4] & 1 != 0,
                        );
                        count = bytes.len() as u32 / object_size;
                        if count != 0 && std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
                            use std::sync::atomic::{AtomicUsize, Ordering};
                            static EVENTS: AtomicUsize = AtomicUsize::new(0);
                            for event in bytes.chunks_exact(object_size as usize) {
                                if EVENTS.fetch_add(1, Ordering::Relaxed) >= 1024 { break; }
                                let field = |offset: usize| u32::from_le_bytes(event[offset..offset+4].try_into().unwrap());
                                eprintln!("DINPUT_KEY caller={:#x} device={this:#x} peek={} code={:#x} value={:#x} time={} seq={}", frame.return_address, frame.arguments[4] & 1 != 0, field(0), field(4), field(8), field(12));
                            }
                        }
                        let output = frame.arguments[2];
                        if output != 0 && count != 0 {
                            io.write_bytes(output, &bytes)
                                .map_err(DispatchError::GuestIo)?;
                        }
                    }
                    io.write_u32(count_pointer, count)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(DI_OK));
                }
                if device.guid == GUID_SYS_KEYBOARD_BYTES && matches!(object_size, 16 | 20) {
                    if let Ok(replay) = std::env::var("RECOIL_REPLAY_KEYS") {
                        let requested =
                            io.read_u32(count_pointer).map_err(DispatchError::GuestIo)?;
                        let bytes = replay_keyboard(
                            &replay,
                            device.key_replay_step,
                            requested.min(device.buffer_size),
                            object_size as usize,
                            crt.message_time,
                            frame.return_address,
                            io,
                        )?;
                        count = bytes.len() as u32 / object_size;
                        let output = frame.arguments[2];
                        if output != 0 && count > 0 {
                            io.write_bytes(output, &bytes)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        if frame.arguments[4] & 1 == 0 {
                            device.key_replay_step += count as usize;
                            if count > 0 {
                                eprintln!("DINPUT_KEYS_REPLAY events={count}");
                            }
                        }
                    }
                }
                io.write_u32(count_pointer, count)
                    .map_err(DispatchError::GuestIo)?;
                DI_OK
            }
        }
        11 => {
            let format = frame.arguments.get(1).copied().unwrap_or(0);
            if format == 0 {
                DIERR_INVALIDPARAM
            } else {
                let header = io.read_bytes(format, 24).map_err(DispatchError::GuestIo)?;
                let size = u32::from_le_bytes(header[0..4].try_into().unwrap());
                let object_size = u32::from_le_bytes(header[4..8].try_into().unwrap());
                let data_size = u32::from_le_bytes(header[12..16].try_into().unwrap());
                let object_count = u32::from_le_bytes(header[16..20].try_into().unwrap());
                let object_array = u32::from_le_bytes(header[20..24].try_into().unwrap());
                if size < 24
                    || object_size < 16
                    || data_size > 0x10000
                    || object_count > 0x1000
                    || (object_count != 0 && object_array == 0)
                {
                    DIERR_INVALIDPARAM
                } else {
                    crt.dinput.devices.get_mut(&this).unwrap().data_size = data_size;
                    DI_OK
                }
            }
        }
        12 => DI_OK,
        13 => {
            let hwnd = frame.arguments.get(1).copied().unwrap_or(0);
            let flags = frame.arguments.get(2).copied().unwrap_or(0);
            let device = crt.dinput.devices.get_mut(&this).unwrap();
            device.cooperative_window = hwnd;
            device.cooperative_flags = flags;
            DI_OK
        }
        15 | 17 => DI_OK,
        25 => {
            if crt
                .dinput
                .devices
                .get(&this)
                .is_some_and(|device| device.acquired)
            {
                DI_OK
            } else {
                DIERR_NOTACQUIRED
            }
        }
        _ => DIERR_UNSUPPORTED,
    };
    Ok(ProviderReturn::U32(result))
}

fn ddraw_create_vtable(io: &mut dyn GuestIo, entries: &[u32]) -> Result<u32, DispatchError> {
    let vtable = io
        .allocate((entries.len() * 4) as u32)
        .map_err(DispatchError::GuestIo)?;
    for (index, address) in entries.iter().enumerate() {
        io.write_provider_pointer(vtable + index as u32 * 4, *address)
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(vtable)
}
