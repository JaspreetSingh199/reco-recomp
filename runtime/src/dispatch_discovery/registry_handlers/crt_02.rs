#[inline]
fn dispatch_arm_crt_freopen(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                let stream = frame.arguments[2];
                if stream == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                if filename == 0 {
                    crt.file_handles.remove(&stream);
                    return Ok(ProviderReturn::U32(0));
                }
                let guest_path = read_guest_string_raw(io, filename)?;
                let mode_text = if mode == 0 {
                    "<null>".to_owned()
                } else {
                    read_guest_string_raw(io, mode)?
                };
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "CRT_FREOPEN path={guest_path:?} mode={mode_text:?} resolved={}",
                                file.path.display()
                            );
                        }
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!("CRT_FREOPEN_MISSING path={guest_path:?} mode={mode_text:?}");
                        }
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }

#[inline]
fn dispatch_arm_crt_fopen(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                let guest_path = read_guest_string_raw(io, filename)?;
                let mode_text = if mode == 0 {
                    "<null>".to_owned()
                } else {
                    read_guest_string_raw(io, mode)?
                };
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "CRT_FOPEN path={guest_path:?} mode={mode_text:?} resolved={}",
                                file.path.display()
                            );
                        }
                        let stream = io.allocate(0x40).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(stream, &[0u8; 0x40])
                            .map_err(DispatchError::GuestIo)?;
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!("CRT_FOPEN_MISSING path={guest_path:?} mode={mode_text:?}");
                        }
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }

#[inline]
fn dispatch_arm_crt_fclose(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let stream = frame.arguments[0];
                match crt.file_handles.remove(&stream) {
                    Some(mut file) => {
                        let result = file.file.flush();
                        Ok(ProviderReturn::U32(if result.is_ok() { 0 } else { u32::MAX }))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }

#[inline]
fn dispatch_arm_crt_fwrite(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                let item_size = frame.arguments[1] as usize;
                let count = frame.arguments[2] as usize;
                let stream = frame.arguments[3];
                let total = item_size
                    .checked_mul(count)
                    .ok_or_else(|| DispatchError::GuestIo("fwrite size overflow".into()))?;
                if total == 0 { return Ok(ProviderReturn::U32(0)); }
                let bytes = io.read_bytes(pointer, total).map_err(DispatchError::GuestIo)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        let mut written = 0;
                        while written < bytes.len() {
                            match handle.file.write(&bytes[written..]) {
                                Ok(n) if n != 0 => written += n,
                                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                _ => { handle.error = true; break; }
                            }
                        }
                        Ok(ProviderReturn::U32((written / item_size) as u32))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(0))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }

#[inline]
fn dispatch_arm_crt_fread(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                let item_size = frame.arguments[1] as usize;
                let count = frame.arguments[2] as usize;
                let stream = frame.arguments[3];
                let total = item_size
                    .checked_mul(count)
                    .ok_or_else(|| DispatchError::GuestIo("fread size overflow".into()))?;
                if total == 0 { return Ok(ProviderReturn::U32(0)); }
                let mut buffer = vec![0u8; total];
                let mut read = 0;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.readable => {
                        while read < total {
                            match handle.file.read(&mut buffer[read..]) {
                                Ok(0) => { handle.eof = true; break; }
                                Ok(n) => read += n,
                                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                Err(_) => { handle.error = true; break; }
                            }
                        }
                    }
                    Some(handle) => { handle.error = true; }
                    None => {}
                }
                io.write_bytes(pointer, &buffer[..read])
                    .map_err(DispatchError::GuestIo)?;
                let items = if item_size == 0 { 0 } else { read / item_size };
                Ok(ProviderReturn::U32(items as u32))
            }

#[inline]
fn dispatch_arm_crt_fgets(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let buffer = frame.arguments[0];
                let count = frame.arguments[1] as usize;
                let stream = frame.arguments[2];
                if count == 0 || buffer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut output = Vec::new();
                let mut hit_eof = false;
                if let Some(handle) = crt.file_handles.get_mut(&stream) {
                    if !handle.readable {
                        handle.error = true;
                        return Ok(ProviderReturn::U32(0));
                    }
                    while output.len() + 1 < count {
                        let mut byte = [0u8; 1];
                        match handle.file.read(&mut byte) {
                            Ok(0) => {
                                hit_eof = true;
                                handle.eof = true;
                                break;
                            }
                            Ok(_) => {
                                output.push(byte[0]);
                                if byte[0] == b'\n' {
                                    break;
                                }
                            }
                            Err(error) => {
                                handle.error = true;
                                return Err(DispatchError::GuestIo(format!(
                                    "fgets failed: {error}"
                                )));
                            }
                        }
                    }
                } else {
                    return Ok(ProviderReturn::U32(0));
                }
                if output.is_empty() && hit_eof {
                    return Ok(ProviderReturn::U32(0));
                }
                output.push(0);
                io.write_bytes(buffer, &output)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(buffer))
            }

#[inline]
fn dispatch_arm_crt_fputs(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let string_pointer = frame.arguments[0];
                let stream = frame.arguments[1];
                let text = read_guest_string_raw(io, string_pointer)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        handle.file.write_all(text.as_bytes()).map_err(|error| {
                            handle.error = true;
                            DispatchError::GuestIo(format!("fputs failed: {error}"))
                        })?;
                        Ok(ProviderReturn::U32(0))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }

#[inline]
fn dispatch_arm_crt_fflush(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let stream = frame.arguments[0];
                if stream == 0 {
                    for handle in crt.file_handles.values_mut() {
                        let _ = handle.file.flush();
                    }
                } else if let Some(handle) = crt.file_handles.get_mut(&stream) {
                    let _ = handle.file.flush();
                }
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_crt_fprintf(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let stream = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let format = trace_guest_format(io, frame, registration.implementation, stream, format_pointer, frame.argument_base, 2)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        handle.file.write_all(format.as_bytes()).map_err(|error| {
                            handle.error = true;
                            DispatchError::GuestIo(format!("fprintf failed: {error}"))
                        })?;
                        Ok(ProviderReturn::U32(format.len() as u32))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }

#[inline]
fn dispatch_arm_crt_printf(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let format_pointer = frame.arguments[0];
                let format = trace_guest_format(io, frame, registration.implementation, 0, format_pointer, frame.argument_base, 1)?;
                print!("{format}");
                let _ = std::io::stdout().flush();
                Ok(ProviderReturn::U32(format.len() as u32))
            }

#[inline]
fn dispatch_arm_crt_strncpy(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if count > 16 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("strncpy length too large".into()));
                }
                let mut saw_nul = false;
                for index in 0..count {
                    let byte = if saw_nul {
                        0
                    } else {
                        let value = io
                            .read_bytes(
                                source.checked_add(index as u32).ok_or_else(|| {
                                    DispatchError::GuestIo("strncpy source overflow".into())
                                })?,
                                1,
                            )
                            .map_err(DispatchError::GuestIo)?[0];
                        if value == 0 {
                            saw_nul = true;
                        }
                        value
                    };
                    io.write_bytes(
                        destination.checked_add(index as u32).ok_or_else(|| {
                            DispatchError::GuestIo("strncpy destination overflow".into())
                        })?,
                        &[byte],
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_crt_strncat(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let max_append = frame.arguments[2] as usize;
                let mut cursor = destination;
                while io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0] != 0 {
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                }
                let mut source_cursor = source;
                let mut appended = 0usize;
                while appended < max_append {
                    let byte = io
                        .read_bytes(source_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    io.write_bytes(cursor, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                    source_cursor = source_cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                    appended += 1;
                }
                io.write_bytes(cursor, &[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_crt_strnicmp(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let mut remaining = frame.arguments[2] as usize;
                let mut result = 0i32;
                while remaining > 0 {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_strnicmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_strnicmp overflow".into()))?;
                    remaining -= 1;
                }
                Ok(ProviderReturn::U32(result as u32))
            }

#[inline]
fn dispatch_arm_crt_sprintf(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let formatted = trace_guest_format(io, frame, registration.implementation, buffer, format_pointer, frame.argument_base, 2)?;
                if registration.implementation == InternalProvider::UserWsprintfA
                    && (!formatted.is_ascii() || formatted.len() >= 1024)
                {
                    return Err(DispatchError::GuestIo(
                        "wsprintfA output exceeds supported ASCII buffer".into(),
                    ));
                }
                if buffer != 0 {
                    io.write_bytes(buffer, formatted.as_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    let end = buffer
                        .checked_add(formatted.len() as u32)
                        .ok_or_else(|| DispatchError::GuestIo("sprintf overflow".into()))?;
                    io.write_bytes(end, &[0]).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(formatted.len() as u32))
            }

#[inline]
fn dispatch_arm_crt_strtok(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut cursor = if frame.arguments[0] != 0 {
                    frame.arguments[0]
                } else {
                    crt.strtok_cursor
                };
                if cursor == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let delimiter_pointer = frame.arguments[1];
                let mut delimiters = Vec::new();
                let mut delimiter_cursor = delimiter_pointer;
                loop {
                    let byte = io
                        .read_bytes(delimiter_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    delimiters.push(byte);
                    delimiter_cursor = delimiter_cursor.checked_add(1).ok_or_else(|| {
                        DispatchError::GuestIo("strtok delimiter overflow".into())
                    })?;
                }
                while delimiters
                    .contains(&io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0])
                {
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strtok cursor overflow".into()))?;
                }
                if io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0] == 0 {
                    crt.strtok_cursor = 0;
                    return Ok(ProviderReturn::U32(0));
                }
                let token = cursor;
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        crt.strtok_cursor = 0;
                        break;
                    }
                    if delimiters.contains(&byte) {
                        io.write_bytes(cursor, &[0])
                            .map_err(DispatchError::GuestIo)?;
                        crt.strtok_cursor = cursor.checked_add(1).ok_or_else(|| {
                            DispatchError::GuestIo("strtok cursor overflow".into())
                        })?;
                        break;
                    }
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strtok cursor overflow".into()))?;
                }
                Ok(ProviderReturn::U32(token))
            }

#[inline]
fn dispatch_arm_crt_strncmp(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let mut remaining = frame.arguments[2] as usize;
                let mut result = 0i32;
                while remaining > 0 {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncmp overflow".into()))?;
                    remaining -= 1;
                }
                Ok(ProviderReturn::U32(result as u32))
            }
