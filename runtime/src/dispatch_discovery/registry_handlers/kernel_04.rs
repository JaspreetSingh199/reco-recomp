#[inline]
fn dispatch_arm_kernel_lstrcpyn_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let mut source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if destination == 0 || count == 0 {
                    return Ok(ProviderReturn::U32(destination));
                }
                let mut written = 0usize;
                while written + 1 < count {
                    let byte = io.read_bytes(source, 1).map_err(DispatchError::GuestIo)?[0];
                    let target = destination
                        .checked_add(written as u32)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcpynA overflow".into()))?;
                    io.write_bytes(target, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    written += 1;
                    if byte == 0 {
                        return Ok(ProviderReturn::U32(destination));
                    }
                    source = source.checked_add(1).ok_or_else(|| {
                        DispatchError::GuestIo("lstrcpynA source overflow".into())
                    })?;
                }
                let target = destination
                    .checked_add(written as u32)
                    .ok_or_else(|| DispatchError::GuestIo("lstrcpynA overflow".into()))?;
                io.write_bytes(target, &[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_kernel_find_resource_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let module = frame.arguments[0];
                let name = ResourceKey::from_guest(io, frame.arguments[1])?;
                let kind = ResourceKey::from_guest(io, frame.arguments[2])?;
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let Some((data_rva, size)) = find_pe_resource(io, base, &kind, &name)? else {
                    return Ok(ProviderReturn::U32(0));
                };
                let handle = crt.next_resource_handle;
                crt.next_resource_handle = crt.next_resource_handle.saturating_add(1);
                crt.resource_handles.insert(
                    handle,
                    ResourceHandle {
                        module_base: base,
                        data_rva,
                        size,
                    },
                );
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_kernel_load_resource(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[1];
                if crt.resource_handles.contains_key(&handle) {
                    Ok(ProviderReturn::U32(handle))
                } else {
                    Ok(ProviderReturn::U32(0))
                }
            }

#[inline]
fn dispatch_arm_kernel_lock_resource(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let Some(resource) = crt.resource_handles.get(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let pointer = resource
                    .module_base
                    .checked_add(resource.data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("resource pointer overflow".into()))?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_kernel_sizeof_resource(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[1];
                let size = crt
                    .resource_handles
                    .get(&handle)
                    .map(|resource| resource.size)
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(size))
            }

#[inline]
fn dispatch_arm_kernel_lstrcat_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let mut cursor = destination;
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                }
                let mut source_cursor = source;
                loop {
                    let byte = io
                        .read_bytes(source_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    io.write_bytes(cursor, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                    if byte == 0 {
                        break;
                    }
                    source_cursor = source_cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                }
                Ok(ProviderReturn::U32(destination))
            }

#[inline]
fn dispatch_arm_kernel_lstrcmpi_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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
                        .ok_or_else(|| DispatchError::GuestIo("lstrcmpiA overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcmpiA overflow".into()))?;
                }
            }

#[inline]
fn dispatch_arm_kernel_load_library_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let raw = read_guest_ascii(io, pointer)?;
                let basename = raw.rsplit(['/', '\\']).next().unwrap_or(&raw);
                let mut candidates = vec![basename.to_owned()];
                if !basename.contains('.') {
                    candidates.push(format!("{basename}.dll"));
                }
                let mut result = candidates
                    .iter()
                    .find_map(|candidate| crt.modules.get(candidate).copied())
                    .unwrap_or(0);
                if result == 0 {
                    if basename == "ddraw.dll" {
                        result = 0x7300_0000;
                        crt.modules.insert(basename.to_owned(), result);
                    } else if basename == "dinput.dll" {
                        result = 0x7300_1000;
                        crt.modules.insert(basename.to_owned(), result);
                    }
                }
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_kernel_get_temp_path_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let buffer_size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let path = b"C:\\Temp\\";
                if buffer != 0 && buffer_size > path.len() {
                    io.write_bytes(buffer, path)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_bytes(buffer.checked_add(path.len() as u32).unwrap(), &[0])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(path.len() as u32))
            }

#[inline]
fn dispatch_arm_kernel_interlocked_increment(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                let new = if registration.implementation
                    == InternalProvider::KernelInterlockedIncrement
                {
                    old.wrapping_add(1)
                } else {
                    old.wrapping_sub(1)
                };
                io.write_u32(pointer, new).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(new))
            }

#[inline]
fn dispatch_arm_kernel_interlocked_exchange(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                io.write_u32(pointer, frame.arguments[1])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(old))
            }

#[inline]
fn dispatch_arm_kernel_interlocked_compare_exchange(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                if old == frame.arguments[2] {
                    io.write_u32(pointer, frame.arguments[1])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(old))
            }

#[inline]
fn dispatch_arm_kernel_interlocked_exchange_add(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                io.write_u32(pointer, old.wrapping_add(frame.arguments[1]))
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(old))
            }

#[inline]
fn dispatch_arm_kernel_sleep(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::Thread(ThreadAction::Sleep(
                frame.arguments[0],
            ))) }

#[inline]
fn dispatch_arm_kernel_is_bad_ptr() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(0)) }

#[inline]
fn dispatch_arm_kernel_disable_thread_library_calls() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(1)) }

#[inline]
fn dispatch_arm_kernel_output_debug_string_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    let _ = read_guest_string_raw(io, pointer)?;
                }
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_kernel_get_last_error(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(crt.last_error)) }

#[inline]
fn dispatch_arm_kernel_set_last_error(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                crt.last_error = frame.arguments[0];
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_kernel_get_proc_address(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let module = frame.arguments[0];
                let name_pointer = frame.arguments[1];
                if module == 0 || name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let result = if name_pointer < 0x1_0000 {
                    // Win32 encodes an ordinal MAKEINTRESOURCEA value directly
                    // in the low pointer word; it is not a guest string.
                    let key = format!("\0#{}", name_pointer as u16);
                    crt.module_exports
                        .get(&module)
                        .and_then(|exports| exports.get(&key).copied())
                        .unwrap_or(0)
                } else {
                    let name = read_guest_string_raw(io, name_pointer)?;
                    if module == 0x7300_0000 && name == "DirectDrawCreate" {
                        0x7ffe_0248
                    } else if module == 0x7300_1000 && name == "DirectInputCreateA" {
                        0x7ffe_0380
                    } else {
                        crt.module_exports
                            .get(&module)
                            .and_then(|exports| exports.get(&name).copied())
                            .unwrap_or(0)
                    }
                };
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_kernel_format_message_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let flags = frame.arguments[0];
                let source = frame.arguments[1];
                let message_id = frame.arguments[2];
                let buffer_out = frame.arguments[4];
                let buffer_size = frame.arguments[5] as usize;
                let arguments = frame.arguments[6];
                if flags & 0x1000 != 0 && source == 0 {
                    let message = match message_id {
                        2 => "The system cannot find the file specified.",
                        5 => "Access is denied.",
                        87 => "The parameter is incorrect.",
                        126 => "The specified module could not be found.",
                        127 => "The specified procedure could not be found.",
                        _ => {
                            crt.last_error = 317;
                            return Ok(ProviderReturn::U32(0));
                        }
                    };
                    let bytes = message.as_bytes();
                    if buffer_out == 0 { return Ok(ProviderReturn::U32(0)); }
                    let mut terminated = bytes.to_vec();
                    terminated.push(0);
                    if flags & 0x100 != 0 {
                        let allocated = io.allocate((terminated.len().max(buffer_size)) as u32).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(allocated, &terminated).map_err(DispatchError::GuestIo)?;
                        io.write_u32(buffer_out, allocated).map_err(DispatchError::GuestIo)?;
                    } else {
                        if buffer_size < terminated.len() {
                            crt.last_error = 122;
                            return Ok(ProviderReturn::U32(0));
                        }
                        io.write_bytes(buffer_out, &terminated).map_err(DispatchError::GuestIo)?;
                    }
                    return Ok(ProviderReturn::U32(bytes.len() as u32));
                }
                if flags & 0x800 == 0 || source == 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "FormatMessageA flags {flags:#x} source {source:#x} unsupported"
                    )));
                }
                let Some((data_rva,size)) =
                    find_pe_resource(io, source, &ResourceKey::Id(11), &ResourceKey::Id(1))?
                else {
                    crt.last_error=317; // ERROR_MR_MID_NOT_FOUND
                    return Ok(ProviderReturn::U32(0));
                };
                let data=source.checked_add(data_rva)
                    .ok_or_else(||DispatchError::GuestIo("message table overflow".into()))?;
                let text=match read_message_table_entry(io,data,size,message_id){
                    Ok(Some(text))=>text,
                    Ok(None)=>{crt.last_error=317;return Ok(ProviderReturn::U32(0));},
                    Err(_)=>{crt.last_error=13;return Ok(ProviderReturn::U32(0));},
                };
                let bytes = format_message_inserts(&text, flags, |index, spec| {
            if arguments == 0 {
                return Err(DispatchError::GuestIo("missing FormatMessage arguments".into()));
            }
            let base = if flags & 0x2000 != 0 { arguments } else { io_u32(io, arguments)? };
            let slot = base.checked_add((index - 1) * 4)
                .ok_or_else(|| DispatchError::GuestIo("FormatMessage argument overflow".into()))?;
            let value = io_u32(io, slot)?;
            if spec.is_empty() || spec == b"s" {
                if value == 0 { Ok(b"(null)".to_vec()) }
                else { read_guest_c_string_bytes(io, value) }
            } else {
                format_message_number(value, spec)
            }
        })?;
                if buffer_out==0 {
                    crt.last_error=87;
                    return Ok(ProviderReturn::U32(0));
                }
                if flags&0x100!=0 {
                    publish_format_message_buffer(io,buffer_out,buffer_size,&bytes)?;
                }else{
                    if buffer_size<=bytes.len(){
                        crt.last_error=122;
                        return Ok(ProviderReturn::U32(0));
                    }
                    let mut terminated=bytes.clone();
                    terminated.push(0);
                    io.write_bytes(buffer_out,&terminated).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(bytes.len() as u32))
            }

#[inline]
fn dispatch_arm_kernel_get_logical_drive_strings_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let drives = b"C:\\\0D:\\\0\0";
                if buffer != 0 && size > 0 {
                    let copy = drives.len().min(size);
                    io.write_bytes(buffer, &drives[..copy])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32((drives.len() - 1) as u32))
            }

#[inline]
fn dispatch_arm_kernel_get_drive_type_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let path = read_guest_string_raw(io, pointer)?;
                let kind = if path.to_ascii_uppercase().starts_with("D:") {
                    5
                } else {
                    3
                };
                Ok(ProviderReturn::U32(kind))
            }

#[inline]
fn dispatch_arm_kernel_get_version_ex_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let size = io_u32(io, pointer)?;
                let mut bytes = vec![0u8; 148];
                bytes[0..4].copy_from_slice(&size.to_le_bytes());
                bytes[4..8].copy_from_slice(&5u32.to_le_bytes());
                bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
                bytes[12..16].copy_from_slice(&2195u32.to_le_bytes());
                bytes[16..20].copy_from_slice(&2u32.to_le_bytes());
                let copy_len = (size as usize).clamp(20, 148);
                io.write_bytes(pointer, &bytes[..copy_len])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_free_library() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(1)) }

#[inline]
fn dispatch_arm_kernel_query_performance_frequency(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let output = frame.arguments[0];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                #[cfg(feature = "interactive")]
                if crt.live.is_some()
                    && registration.implementation
                        == InternalProvider::KernelQueryPerformanceCounter
                {
                    let ticks = (crt.time_origin.elapsed().as_nanos() / 100) as u64;
                    io.write_bytes(output, &ticks.to_le_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(1));
                }
                let value = if registration.implementation
                    == InternalProvider::KernelQueryPerformanceFrequency
                {
                    10_000_000u64
                } else {
                    crt.perf_counter = crt.perf_counter.wrapping_add(1000);
                    crt.perf_counter
                };
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&(value as u32).to_le_bytes());
                bytes.extend_from_slice(&((value >> 32) as u32).to_le_bytes());
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_get_thread_priority() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(0)) }

#[inline]
fn dispatch_arm_kernel_set_thread_priority() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(1)) }
