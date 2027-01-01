#[inline]
fn dispatch_arm_crt_atoi(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut cursor = frame.arguments[0];
                let mut bytes = Vec::new();
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    bytes.push(byte);
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("atoi overflow".into()))?;
                    if bytes.len() > 4096 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&bytes);
                let trimmed = text.trim_start();
                let mut value = 0i64;
                let mut sign = 1i64;
                let mut chars = trimmed.chars().peekable();
                if let Some(&ch) = chars.peek() {
                    if ch == '-' {
                        sign = -1;
                        chars.next();
                    } else if ch == '+' {
                        chars.next();
                    }
                }
                for ch in chars {
                    if !ch.is_ascii_digit() {
                        break;
                    }
                    value = value
                        .saturating_mul(10)
                        .saturating_add(i64::from(ch as u8 - b'0'));
                }
                let result = (value * sign) as i32;
                Ok(ProviderReturn::U32(result as u32))
            }

#[inline]
fn dispatch_arm_crt_vsprintf(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let vararg_base = frame.arguments[2];
                let formatted = trace_guest_format(io, frame, registration.implementation, buffer, format_pointer, vararg_base, 0)?;
                if buffer != 0 {
                    io.write_bytes(buffer, formatted.as_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    let end = buffer
                        .checked_add(formatted.len() as u32)
                        .ok_or_else(|| DispatchError::GuestIo("vsprintf overflow".into()))?;
                    io.write_bytes(end, &[0]).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(formatted.len() as u32))
            }

#[inline]
fn dispatch_arm_crt_stat(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                let output = frame.arguments[1];
                if path_pointer == 0 || output == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(relative) = guest_relative_path(&path) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let mut found: Option<std::fs::Metadata> = None;
                if let Some(root) = &crt.asset_root {
                    if let Ok(metadata) =
                        std::fs::metadata(resolve_case_insensitive_path(root, &relative))
                    {
                        found = Some(metadata);
                    }
                }
                if found.is_none() {
                    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                    if let Ok(metadata) =
                        std::fs::metadata(resolve_case_insensitive_path(&temp_root, &relative))
                    {
                        found = Some(metadata);
                    }
                }
                let Some(metadata) = found else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let mut bytes = vec![0u8; 36];
                let size = u32::try_from(metadata.len()).unwrap_or(u32::MAX);
                bytes[20..24].copy_from_slice(&size.to_le_bytes());
                let mode = if metadata.is_dir() { 0x10 } else { 0x8000 };
                bytes[6..8].copy_from_slice(&(mode as u16).to_le_bytes());
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_crt_access(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(relative) = guest_relative_path(&path) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let exists = crt
                    .asset_root
                    .as_ref()
                    .is_some_and(|root| resolve_case_insensitive_path(root, &relative).exists());
                if exists {
                    Ok(ProviderReturn::U32(0))
                } else {
                    Ok(ProviderReturn::U32(u32::MAX))
                }
            }

#[inline]
fn dispatch_arm_crt_splitpath(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                let drive_out = frame.arguments[1];
                let dir_out = frame.arguments[2];
                let name_out = frame.arguments[3];
                let ext_out = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let bytes = path.as_bytes();
                let mut cursor = 0usize;
                let mut drive = &b""[..];
                if bytes.len() >= 2 && bytes[1] == b':' {
                    drive = &bytes[..2];
                    cursor = 2;
                }
                let rest = &bytes[cursor..];
                let last_slash = rest
                    .iter()
                    .rposition(|byte| *byte == b'\\' || *byte == b'/');
                let (dir, file_part) = match last_slash {
                    Some(index) => (&rest[..index + 1], &rest[index + 1..]),
                    None => (&b""[..], rest),
                };
                let last_dot = file_part.iter().rposition(|byte| *byte == b'.');
                let (name, ext) = match last_dot {
                    Some(index) if index != 0 => (&file_part[..index], &file_part[index..]),
                    _ => (file_part, &b""[..]),
                };
                for (pointer, part) in [
                    (drive_out, drive),
                    (dir_out, dir),
                    (name_out, name),
                    (ext_out, ext),
                ] {
                    if pointer != 0 {
                        let mut out = part.to_vec();
                        out.push(0);
                        io.write_bytes(pointer, &out)
                            .map_err(DispatchError::GuestIo)?;
                    }
                }
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_crt_stricmp(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        let result = i32::from(a) - i32::from(b);
                        return Ok(ProviderReturn::U32(result as u32));
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_stricmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_stricmp overflow".into()))?;
                }
            }
