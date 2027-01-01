#[inline]
fn dispatch_arm_kernel_get_environment_strings_w(crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let bytes = vec![0u8; 4];
                let pointer = io
                    .allocate(bytes.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.insert(pointer, bytes.len() as u32);
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_kernel_free_environment_strings_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if !crt.environment_blocks.contains_key(&pointer) {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                io.free(pointer).map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.remove(&pointer);
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_get_locale_info_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let locale=frame.arguments[0];let kind=frame.arguments[1];let out=frame.arguments[2];let capacity=frame.arguments[3] as i32;
                let wide=registration.implementation==InternalProvider::KernelGetLocaleInfoW;
                // Match the fixed US-English/CP1252 guest locale, not host locale.
                if !matches!(locale,0|0x400|0x800|0x409)||capacity<0||kind&0x1fff0000!=0{
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                }
                let Some(value)=codec_locale_info(kind&0xffff)else{crt.last_error=1004;return Ok(ProviderReturn::U32(0));};
                let unit=if wide{2}else{1};
                let bytes:Vec<u8>=if kind&0x2000_0000!=0{
                    let Ok(number)=value.parse::<u32>()else{crt.last_error=1004;return Ok(ProviderReturn::U32(0));};
                    number.to_le_bytes().to_vec()
                }else if wide{value.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()}
                else{value.bytes().chain(std::iter::once(0)).collect()};
                let required=(bytes.len()/unit) as u32;
                if capacity==0{return Ok(ProviderReturn::U32(required));}
                if out==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                if (capacity as u32)<required{crt.last_error=122;return Ok(ProviderReturn::U32(0));}
                io.write_bytes(out,&bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }

#[inline]
fn dispatch_arm_kernel_terminate_process(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                if frame.arguments[0]==u32::MAX{
                    Err(DispatchError::GuestProcessExit{exit_code:frame.arguments[1]})
                }else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }

#[inline]
fn dispatch_arm_kernel_get_acp() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(1252)) }

#[inline]
fn dispatch_arm_kernel_wide_char_to_multi_byte(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let code_page = frame.arguments[0];
                let Some(used_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                };
                let source = frame.arguments[2];
                let wide_count = frame.arguments[3] as i32;
                if source == 0 || wide_count < -1 || wide_count == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let destination = frame.arguments[4];
                let destination_capacity = frame.arguments[5] as i32;
                if destination_capacity < 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let default_pointer = frame.arguments[6];
                let used_default_pointer = frame.arguments[7];
                let default_byte = if default_pointer != 0 {
                    io.read_bytes(default_pointer, 1)
                        .map_err(DispatchError::GuestIo)?[0]
                } else {
                    b'?'
                };
                let units = read_wide_input(io, source, wide_count)?;
                let mut converted = Vec::new();
                let mut used_default = false;
                for scalar in utf16_units_to_scalars(&units) {
                    match scalar.and_then(|value| encode_scalar_to_ansi(value, used_code_page)) {
                        Some(bytes) => converted.extend_from_slice(&bytes),
                        None => {
                            used_default = true;
                            converted.push(default_byte);
                        }
                    }
                }
                let required = u32::try_from(converted.len())
                    .map_err(|_| DispatchError::GuestIo("converted string size overflow".into()))?;
                if destination_capacity == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if destination == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                if required > destination_capacity as u32 {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                io.write_bytes(destination, &converted)
                    .map_err(DispatchError::GuestIo)?;
                if used_default_pointer != 0 {
                    io.write_u32(used_default_pointer, u32::from(used_default))
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(required))
            }

#[inline]
fn dispatch_arm_kernel_multi_byte_to_wide_char(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let code_page = frame.arguments[0];
                let Some(used_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                };
                let source = frame.arguments[2];
                let byte_count = frame.arguments[3] as i32;
                if source == 0 || byte_count < -1 || byte_count == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let destination = frame.arguments[4];
                let destination_capacity = frame.arguments[5] as i32;
                if destination_capacity < 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = if byte_count == -1 {
                    let mut bytes = Vec::new();
                    let mut cursor = source;
                    loop {
                        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                        bytes.push(byte);
                        cursor = cursor
                            .checked_add(1)
                            .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                        if byte == 0 {
                            break;
                        }
                        if bytes.len() > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                    }
                    bytes
                } else {
                    let count = usize::try_from(byte_count)
                        .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                    if count > 8 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo("string too long".into()));
                    }
                    io.read_bytes(source, count)
                        .map_err(DispatchError::GuestIo)?
                };
                let mut units = Vec::new();
                if used_code_page == 65001 {
                    for ch in String::from_utf8_lossy(&bytes).chars() {
                        let mut buffer = [0u16; 2];
                        units.extend_from_slice(ch.encode_utf16(&mut buffer));
                    }
                } else {
                    for byte in bytes {
                        let ch = decode_bootstrap_ansi(byte, used_code_page).ok_or_else(|| {
                            DispatchError::GuestIo("unsupported code page".into())
                        })?;
                        let mut buffer = [0u16; 2];
                        units.extend_from_slice(ch.encode_utf16(&mut buffer));
                    }
                }
                let required = u32::try_from(units.len())
                    .map_err(|_| DispatchError::GuestIo("wide string size overflow".into()))?;
                if destination_capacity == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if destination == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                if units.len() > destination_capacity as usize {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                let mut wide = Vec::with_capacity(units.len() * 2);
                for unit in units {
                    wide.extend_from_slice(&unit.to_le_bytes());
                }
                io.write_bytes(destination, &wide)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }

#[inline]
fn dispatch_arm_kernel_get_std_handle(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let identifier = frame.arguments[0];
                match standard_handle_index(identifier) {
                    Some(index) => Ok(ProviderReturn::U32(crt.std_handles[index])),
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                }
            }

#[inline]
fn dispatch_arm_kernel_set_std_handle(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let identifier = frame.arguments[0];
                let handle = frame.arguments[1];
                match standard_handle_index(identifier) {
                    Some(index) => {
                        crt.std_handles[index] = handle;
                        Ok(ProviderReturn::U32(1))
                    }
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }

#[inline]
fn dispatch_arm_kernel_get_file_type(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                if crt.std_handles.contains(&handle) {
                    Ok(ProviderReturn::U32(2)) // FILE_TYPE_CHAR
                } else if crt.file_handles.contains_key(&handle) {
                    Ok(ProviderReturn::U32(1)) // FILE_TYPE_DISK
                } else {
                    Ok(ProviderReturn::U32(0)) // FILE_TYPE_UNKNOWN
                }
            }

#[inline]
fn dispatch_arm_kernel_set_handle_count(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(frame.arguments[0])) }

#[inline]
fn dispatch_arm_kernel_get_string_type_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let is_wide = frame.arguments.len() == 4;
                let (info_type, source, source_count, output) = if is_wide {
                    (
                        frame.arguments[0],
                        frame.arguments[1],
                        frame.arguments[2] as i32,
                        frame.arguments[3],
                    )
                } else {
                    (
                        frame.arguments[1],
                        frame.arguments[2],
                        frame.arguments[3] as i32,
                        frame.arguments[4],
                    )
                };
                if info_type != 1
                    || source == 0
                    || output == 0
                    || source_count == 0
                    || source_count < -1
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                let code_points: Vec<Option<u32>> = if is_wide {
                    let units = read_wide_input(io, source, source_count)?;
                    units
                        .into_iter()
                        .map(|unit| {
                            if (0xd800..=0xdfff).contains(&unit) {
                                None
                            } else {
                                Some(u32::from(unit))
                            }
                        })
                        .collect()
                } else {
                    let bytes = if source_count == -1 {
                        let mut bytes = Vec::new();
                        let mut cursor = source;
                        loop {
                            let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                            bytes.push(byte);
                            cursor = cursor
                                .checked_add(1)
                                .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                            if byte == 0 {
                                break;
                            }
                            if bytes.len() > 8 * 1024 * 1024 {
                                return Err(DispatchError::GuestIo("string too long".into()));
                            }
                        }
                        bytes
                    } else {
                        let count = usize::try_from(source_count)
                            .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                        if count > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                        io.read_bytes(source, count)
                            .map_err(DispatchError::GuestIo)?
                    };
                    bytes
                        .into_iter()
                        .map(|byte| Some(u32::from(byte)))
                        .collect()
                };
                let mut output_bytes = Vec::with_capacity(code_points.len() * 2);
                for code_point in code_points {
                    let bits = ctype1_bits(code_point.and_then(char::from_u32));
                    output_bytes.extend_from_slice(&bits.to_le_bytes());
                }
                io.write_bytes(output, &output_bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_lcmap_string_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let is_wide = matches!(
                    registration.implementation,
                    InternalProvider::KernelLCMapStringW
                );
                let flags = frame.arguments[1];
                let source = frame.arguments[2];
                let source_count = frame.arguments[3] as i32;
                let destination = frame.arguments[4];
                let destination_count = frame.arguments[5] as i32;
                const LCMAP_LOWERCASE: u32 = 0x0000_0100;
                const LCMAP_UPPERCASE: u32 = 0x0000_0200;
                const LCMAP_LINGUISTIC_CASING: u32 = 0x0100_0000;
                let casing = flags & (LCMAP_LOWERCASE | LCMAP_UPPERCASE);
                if source == 0
                    || source_count == 0
                    || source_count < -1
                    || destination_count < 0
                    || (destination_count > 0 && destination == 0)
                    || casing == 0
                    || casing == (LCMAP_LOWERCASE | LCMAP_UPPERCASE)
                    || flags & !(LCMAP_LOWERCASE | LCMAP_UPPERCASE | LCMAP_LINGUISTIC_CASING) != 0
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                let lowercase = casing == LCMAP_LOWERCASE;
                let (encoded, required) = if is_wide {
                    let units = read_wide_input(io, source, source_count)?;
                    // Legacy NLS casing uses simple, width-preserving mappings.
                    // Do not expand sharp-s or ligatures into multiple characters.
                    let mut mapped = Vec::with_capacity(units.len());
                    for item in char::decode_utf16(units.iter().copied()) {
                        match item {
                            Ok(ch) => {
                                let candidates: Vec<char> = if lowercase {
                                    ch.to_lowercase().collect()
                                } else {
                                    ch.to_uppercase().collect()
                                };
                                let chosen = if candidates.len() == 1 && candidates[0].len_utf16() == ch.len_utf16() {
                                    candidates[0]
                                } else { ch };
                                let mut buffer = [0u16; 2];
                                mapped.extend_from_slice(chosen.encode_utf16(&mut buffer));
                            }
                            Err(e) => mapped.push(e.unpaired_surrogate()),
                        }
                    }
                    let required = u32::try_from(mapped.len())
                        .map_err(|_| DispatchError::GuestIo("mapped string too long".into()))?;
                    let mut encoded = Vec::with_capacity(mapped.len() * 2);
                    for unit in mapped {
                        encoded.extend_from_slice(&unit.to_le_bytes());
                    }
                    (encoded, required)
                } else {
                    let bytes = if source_count == -1 {
                        let mut bytes = Vec::new();
                        let mut cursor = source;
                        loop {
                            let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                            bytes.push(byte);
                            cursor = cursor
                                .checked_add(1)
                                .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                            if byte == 0 {
                                break;
                            }
                            if bytes.len() > 8 * 1024 * 1024 {
                                return Err(DispatchError::GuestIo("string too long".into()));
                            }
                        }
                        bytes
                    } else {
                        let count = usize::try_from(source_count)
                            .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                        if count > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                        io.read_bytes(source, count)
                            .map_err(DispatchError::GuestIo)?
                    };
                    let mapped: Vec<u8> = bytes
                        .into_iter()
                        .map(|byte| {
                            if byte == 0 {
                                0
                            } else if lowercase {
                                byte.to_ascii_lowercase()
                            } else {
                                byte.to_ascii_uppercase()
                            }
                        })
                        .collect();
                    let required = u32::try_from(mapped.len())
                        .map_err(|_| DispatchError::GuestIo("mapped string too long".into()))?;
                    (mapped, required)
                };
                if destination_count == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if required > destination_count as u32 {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                io.write_bytes(destination, &encoded)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }

#[inline]
fn dispatch_arm_kernel_global_alloc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = frame.arguments[1];
                let pointer = io.allocate(size).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_kernel_global_free(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                io.free(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_kernel_global_lock(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                io.allocation_size(pointer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_kernel_global_unlock(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                io.allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_rtl_unwind() -> Result<ProviderReturn, DispatchError> {
                return Err(DispatchError::GuestIo("RtlUnwind requires native SEH boundary".into()));
            }

#[inline]
fn dispatch_arm_kernel_raise_exception(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                return Err(DispatchError::InvalidArgument {provider:"KERNEL32.dll!RaiseException",argument:0,value:frame.arguments[0]});
            }

#[inline]
fn dispatch_arm_kernel_global_handle(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let p=frame.arguments[0];
                if p!=0 && io.allocation_size(p).is_ok(){Ok(ProviderReturn::U32(p))}
                else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }

#[inline]
fn dispatch_arm_kernel_global_size(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
