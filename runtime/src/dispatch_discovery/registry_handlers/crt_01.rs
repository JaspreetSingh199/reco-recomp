#[inline]
fn dispatch_arm_crt_purecall(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Err(DispatchError::PureVirtualCall {
                return_address: frame.return_address,
            }) }

#[inline]
fn dispatch_arm_crt_set_app_type(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let value = *frame
                    .arguments
                    .first()
                    .ok_or(DispatchError::ArgumentCount {
                        expected: 1,
                        actual: 0,
                    })?;
                crt.app_type = Some(CrtAppType::try_from(value)?);
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_crt_get_fmode() -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS))
            }

#[inline]
fn dispatch_arm_crt_get_commode() -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS))
            }

#[inline]
fn dispatch_arm_crt_set_user_math_err(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handler = *frame
                    .arguments
                    .first()
                    .ok_or(DispatchError::ArgumentCount {
                        expected: 1,
                        actual: 0,
                    })?;
                crt.user_math_error_handler = Some(handler);
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_crt_control_fp(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let new_value = frame.arguments[0];
                let mask = frame.arguments[1] & !0x0008_0000;
                crt.fp_control_word = (crt.fp_control_word & !mask) | (new_value & mask);
                Ok(ProviderReturn::U32(crt.fp_control_word))
            }

#[inline]
fn dispatch_arm_crt_init_term() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::Void) }

#[inline]
fn dispatch_arm_crt_get_main_args(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let argc_ptr = frame.arguments[0];
                let argv_ptr = frame.arguments[1];
                let env_ptr = frame.arguments[2];
                io.write_u32(argc_ptr, 1).map_err(DispatchError::GuestIo)?;
                io.write_u32(argv_ptr, CRT_ARGV_GUEST_ADDRESS)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(env_ptr, CRT_ENV_GUEST_ADDRESS)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_crt_memset(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let value = frame.arguments[1] as u8;
                let count = frame.arguments[2] as usize;
                if count > 256 * 1024 * 1024 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!memset",
                        argument: 2,
                        value: frame.arguments[2],
                    });
                }
                let bytes = vec![value; count];
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_crt_memcpy(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if count > 256 * 1024 * 1024 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!memcpy",
                        argument: 2,
                        value: frame.arguments[2],
                    });
                }
                let bytes = io
                    .read_bytes(source, count)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_crt_memcmp(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let first = frame.arguments[0];
                let second = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let left = io
                    .read_bytes(first, count)
                    .map_err(DispatchError::GuestIo)?;
                let right = io
                    .read_bytes(second, count)
                    .map_err(DispatchError::GuestIo)?;
                let mut result = 0i32;
                for (a, b) in left.iter().zip(right.iter()) {
                    if a != b {
                        result = i32::from(*a) - i32::from(*b);
                        break;
                    }
                }
                Ok(ProviderReturn::U32(result as u32))
            }

#[inline]
fn dispatch_arm_crt_strlen(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut address = frame.arguments[0];
                let mut length = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    length = length
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strlen length overflow".into()))?;
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strlen address overflow".into()))?;
                    if length > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strlen exceeded safety bound".into(),
                        ));
                    }
                }
                Ok(ProviderReturn::U32(length))
            }

#[inline]
fn dispatch_arm_crt_strcpy(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let mut source = frame.arguments[1];
                let mut offset = 0u32;
                loop {
                    let byte = io.read_bytes(source, 1).map_err(DispatchError::GuestIo)?[0];
                    let target = destination.checked_add(offset).ok_or_else(|| {
                        DispatchError::GuestIo("strcpy destination overflow".into())
                    })?;
                    io.write_bytes(target, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    offset = offset
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcpy offset overflow".into()))?;
                    if byte == 0 {
                        break;
                    }
                    source = source
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcpy source overflow".into()))?;
                    if offset > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strcpy exceeded safety bound".into(),
                        ));
                    }
                }
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_crt_strcmp(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let result = loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        break i32::from(a) - i32::from(b);
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp left overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp right overflow".into()))?;
                };
                Ok(ProviderReturn::U32(result as u32))
            }

#[inline]
fn dispatch_arm_crt_eh_prolog() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::Void) }

#[inline]
fn dispatch_arm_crt_set_mb_cp(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let previous = crt.mb_codepage;
                crt.mb_codepage = frame.arguments[0] as i32;
                Ok(ProviderReturn::U32(previous as u32))
            }

#[inline]
fn dispatch_arm_crt_onexit(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let callback = frame.arguments[0];
                if callback == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.onexit_callbacks.push(callback);
                Ok(ProviderReturn::U32(callback))
            }

#[inline]
fn dispatch_arm_crt_dllonexit(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let callback = frame.arguments[0];
                let begin_pointer = frame.arguments[1];
                let end_pointer = frame.arguments[2];
                if callback == 0 || begin_pointer == 0 || end_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let begin = io.read_u32(begin_pointer).map_err(DispatchError::GuestIo)?;
                let mut end = io.read_u32(end_pointer).map_err(DispatchError::GuestIo)?;
                // The retail CRT accepts an initially empty DLL onexit table:
                // both pointers are null until the first callback is registered.
                // A half-initialized pair is malformed and must not be repaired
                // by guessing which pointer the caller intended.
                if (begin == 0) != (end == 0) || end < begin || (end - begin) % 4 != 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let used = end - begin;
                let capacity = if begin == 0 {
                    0
                } else {
                    io.allocation_size(begin).map_err(DispatchError::GuestIo)?
                };
                if used > capacity {
                    return Ok(ProviderReturn::U32(0));
                }
                let required = used.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("__dllonexit table size overflow".into())
                })?;
                if required > capacity {
                    // Retail MSVCRT grows this table by 0x10 bytes per
                    // expansion: _msize(begin) + 0x10, followed by realloc.
                    // GuestIo exposes allocate/copy/free rather than host
                    // realloc, so preserve the guest-visible capacity policy
                    // while keeping the old table intact until allocation and
                    // copy have succeeded.
                    let new_capacity = capacity.checked_add(0x10).ok_or_else(|| {
                        DispatchError::GuestIo("__dllonexit table growth overflow".into())
                    })?;
                    if new_capacity < required || new_capacity > 0x0100_0000 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let new_begin = io.allocate(new_capacity).map_err(DispatchError::GuestIo)?;
                    if new_begin == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let old_callbacks = if used == 0 {
                        Vec::new()
                    } else {
                        io.read_bytes(begin, used as usize)
                            .map_err(DispatchError::GuestIo)?
                    };
                    io.write_bytes(new_begin, &old_callbacks)
                        .map_err(DispatchError::GuestIo)?;
                    let new_end = new_begin.checked_add(used).ok_or_else(|| {
                        DispatchError::GuestIo("__dllonexit end pointer overflow".into())
                    })?;
                    io.write_u32(begin_pointer, new_begin)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(end_pointer, new_end)
                        .map_err(DispatchError::GuestIo)?;
                    if begin != 0 {
                        io.free(begin).map_err(DispatchError::GuestIo)?;
                    }
                    end = new_end;
                }
                io.write_u32(end, callback)
                    .map_err(DispatchError::GuestIo)?;
                let next_end = end.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("__dllonexit end pointer overflow".into())
                })?;
                io.write_u32(end_pointer, next_end)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(callback))
            }

#[inline]
fn dispatch_arm_crt_malloc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = io
                    .allocate(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_crt_calloc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let total = frame.arguments[0].checked_mul(frame.arguments[1]).ok_or(
                    DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!calloc",
                        argument: 1,
                        value: frame.arguments[1],
                    },
                )?;
                let pointer = io.allocate(total).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_crt_realloc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let old_pointer = frame.arguments[0];
                let new_size = frame.arguments[1];
                if old_pointer == 0 {
                    let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(pointer));
                }
                let old_size = io
                    .allocation_size(old_pointer)
                    .map_err(DispatchError::GuestIo)?;
                let keep = old_size.min(new_size) as usize;
                let bytes = io
                    .read_bytes(old_pointer, keep)
                    .map_err(DispatchError::GuestIo)?;
                let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.free(old_pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_crt_free(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_crt_msize(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }

#[inline]
fn dispatch_arm_crt_ctype(frame: &GuestCallFrame, kind: CtypeKind) -> Result<ProviderReturn, DispatchError> {
                let value = frame.arguments[0] as i32;
                let byte = (value & 0xff) as u8;
                let result = match kind {
                    CtypeKind::Print => (0x20..=0x7e).contains(&byte),
                    CtypeKind::Cntrl => byte < 0x20 || byte == 0x7f,
                    CtypeKind::Space => {
                        matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
                    }
                    CtypeKind::Blank => byte == b' ' || byte == b'\t',
                    CtypeKind::Graph => (0x21..=0x7e).contains(&byte),
                    CtypeKind::Alnum => byte.is_ascii_alphanumeric(),
                    CtypeKind::Alpha => byte.is_ascii_alphabetic(),
                    CtypeKind::Digit => byte.is_ascii_digit(),
                    CtypeKind::Xdigit => byte.is_ascii_hexdigit(),
                    CtypeKind::Lower => byte.is_ascii_lowercase(),
                    CtypeKind::Upper => byte.is_ascii_uppercase(),
                    CtypeKind::Punct => byte.is_ascii_punctuation(),
                    CtypeKind::Ascii => byte < 0x80,
                    CtypeKind::ToLower => byte.is_ascii_uppercase(),
                    CtypeKind::ToUpper => byte.is_ascii_lowercase(),
                };
                match kind {
                    CtypeKind::ToLower => {
                        let converted = if result {
                            byte.to_ascii_lowercase()
                        } else {
                            byte
                        };
                        Ok(ProviderReturn::U32(u32::from(converted)))
                    }
                    CtypeKind::ToUpper => {
                        let converted = if result {
                            byte.to_ascii_uppercase()
                        } else {
                            byte
                        };
                        Ok(ProviderReturn::U32(u32::from(converted)))
                    }
                    _ => Ok(ProviderReturn::U32(u32::from(result))),
                }
            }

#[inline]
fn dispatch_arm_crt_strdup(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let source = frame.arguments[0];
                let mut bytes = Vec::new();
                let mut address = source;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    bytes.push(byte);
                    if byte == 0 {
                        break;
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strdup address overflow".into()))?;
                    if bytes.len() > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strdup exceeded safety bound".into(),
                        ));
                    }
                }
                let length = u32::try_from(bytes.len())
                    .map_err(|_| DispatchError::GuestIo("strdup size overflow".into()))?;
                let destination = io.allocate(length).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_crt_mbs_rchr(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let string = frame.arguments[0];
                let needle = (frame.arguments[1] & 0xff) as u8;
                let mut address = string;
                let mut found = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == needle {
                        found = address;
                    }
                    if byte == 0 {
                        break;
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strrchr overflow".into()))?;
                }
                Ok(ProviderReturn::U32(found))
            }

#[inline]
fn dispatch_arm_crt_mbs_chr(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let string = frame.arguments[0];
                let needle = (frame.arguments[1] & 0xff) as u8;
                let mut address = string;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == needle {
                        return Ok(ProviderReturn::U32(address));
                    }
                    if byte == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strchr overflow".into()))?;
                }
            }

#[inline]
fn dispatch_arm_crt_mbs_inc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                io.read_bytes(pointer, 1).map_err(DispatchError::GuestIo)?;
                let next = pointer
                    .checked_add(1)
                    .ok_or_else(|| DispatchError::GuestIo("_mbsinc overflow".into()))?;
                Ok(ProviderReturn::U32(next))
            }
