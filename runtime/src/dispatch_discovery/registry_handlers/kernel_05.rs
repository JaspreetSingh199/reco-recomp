#[inline]
fn dispatch_arm_kernel_global_memory_status(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let output = frame.arguments[0];
                if output == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let values = [
                    32u32,
                    25,
                    128 * 1024 * 1024,
                    96 * 1024 * 1024,
                    256 * 1024 * 1024,
                    160 * 1024 * 1024,
                    0x7fff_0000,
                    0x6000_0000,
                ];
                let mut bytes = Vec::with_capacity(32);
                for value in values {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_kernel_create_directory_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    crt.last_error = 123;
                    return Ok(ProviderReturn::U32(0));
                }
                if frame.arguments[1] != 0 {
                    return Err(DispatchError::GuestIo(
                        "CreateDirectoryA security attributes are unsupported".into(),
                    ));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(host_path) = (!path.is_empty()).then(|| map_guest_path(&path)).flatten()
                else {
                    crt.last_error = 123;
                    return Ok(ProviderReturn::U32(0));
                };
                let result = if guest_file_attributes(&path, crt.asset_root.as_deref()) != u32::MAX
                {
                    Err(183)
                } else {
                    create_guest_directory(&host_path)
                };
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!("KERNEL_CREATE_DIRECTORY path={path:?} result={result:?}");
                }
                if let Err(code) = result {
                    crt.last_error = code;
                    return Ok(ProviderReturn::U32(0));
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_create_file_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                let desired = frame.arguments[1];
                let disposition = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                // The retail CRT uses CREATE_NEW with DELETE access for tmpfile().
                // Keep temporary files in the writable overlay and never unlink retail assets.
                let delete_on_close = frame.arguments[5] & 0x0400_0000 != 0;
                let root = std::env::var("RECOIL_RUNTIME_FS")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                if delete_on_close && (disposition != 1 || desired & 0x0001_0000 == 0) {
                    crt.last_error = 5;
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                match open_create_file_in_root(&path, desired, disposition, crt.asset_root.as_deref(), &root)? {
                    Some(file) => {
                        // POSIX unlink keeps the open descriptor usable and also cleans up on abort.
                        if delete_on_close {
                            if std::fs::remove_file(&file.path).is_err() {
                                crt.last_error = 5;
                                return Ok(ProviderReturn::U32(u32::MAX));
                            }
                        }
                        crt.last_error = 0;
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "KERNEL_CREATE_FILE path={path:?} desired={desired:#010x} disposition={disposition} resolved={}",
                                file.path.display()
                            );
                        }
                        let handle = crt.next_object_handle;
                        crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                        crt.file_handles.insert(handle, file);
                        Ok(ProviderReturn::U32(handle))
                    }
                    None => {
                        let collision = disposition == 1 && guest_relative_path(&path).is_some_and(|relative| {
                            resolve_case_insensitive_path(&root, &relative).exists()
                                || crt.asset_root.as_deref().is_some_and(|asset| resolve_case_insensitive_path(asset, &relative).exists())
                        });
                        crt.last_error = if collision { 80 } else { 2 };
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "KERNEL_CREATE_FILE_MISSING path={path:?} desired={desired:#010x} disposition={disposition}"
                            );
                        }
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                }
            }

#[inline]
fn dispatch_arm_kernel_read_file(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let buffer = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let bytes_read_out = frame.arguments[3];
                if count > 64 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("ReadFile size too large".into()));
                }
                if bytes_read_out != 0 { io.write_u32(bytes_read_out, 0).map_err(DispatchError::GuestIo)?; }
                let mut data = vec![0u8; count];
                let read = match crt.file_handles.get_mut(&handle) {
                    Some(file) if file.readable => match file.file.read(&mut data) {
                        Ok(read) => { if count != 0 && read == 0 { file.eof = true; } read }
                        Err(_) => {
                            file.error = true;
                            crt.last_error = 30; // ERROR_READ_FAULT
                            return Ok(ProviderReturn::U32(0));
                        }
                    },
                    Some(file) => {
                        file.error = true;
                        crt.last_error = 5;
                        return Ok(ProviderReturn::U32(0));
                    }
                    None => { crt.last_error = 6; return Ok(ProviderReturn::U32(0)); }
                };
                io.write_bytes(buffer, &data[..read])
                    .map_err(DispatchError::GuestIo)?;
                if bytes_read_out != 0 {
                    io.write_u32(bytes_read_out, read as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_write_file(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let buffer = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let bytes_written_out = frame.arguments[3];
                if count > 64 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("WriteFile size too large".into()));
                }
                if bytes_written_out != 0 { io.write_u32(bytes_written_out, 0).map_err(DispatchError::GuestIo)?; }
                let data = if count == 0 { Vec::new() } else { io.read_bytes(buffer, count).map_err(DispatchError::GuestIo)? };
                let written = match crt.file_handles.get_mut(&handle) {
                    Some(file) if file.writable => match file.file.write(&data) {
                        Ok(written) => written,
                        Err(error) => {
                            file.error = true;
                            crt.last_error = if error.raw_os_error() == Some(28) { 112 } else { 29 }; // disk full or write fault
                            return Ok(ProviderReturn::U32(0));
                        }
                    },
                    Some(file) => {
                        file.error = true;
                        crt.last_error = 5; // ERROR_ACCESS_DENIED
                        return Ok(ProviderReturn::U32(0));
                    }
                    None if crt.std_handles.contains(&handle) => data.len(),
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        return Ok(ProviderReturn::U32(0));
                    }
                };
                if bytes_written_out != 0 {
                    io.write_u32(bytes_written_out, written as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_close_handle(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                if crt.thread_handles.remove(&handle).is_some() {
                    return Ok(ProviderReturn::U32(1));
                }
                if let Some(mut file) = crt.file_handles.remove(&handle) {
                    let _ = file.file.flush();
                    Ok(ProviderReturn::U32(1))
                } else {
                    Ok(ProviderReturn::U32(1))
                }
            }

#[inline]
fn dispatch_arm_kernel_set_file_pointer(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let low = frame.arguments[1] as i32 as i64;
                let high_pointer = frame.arguments[2];
                let method = frame.arguments[3];
                let distance = if high_pointer != 0 {
                    let high = io_u32(io, high_pointer)? as i32 as i64;
                    (high << 32) | (low as u32 as i64)
                } else {
                    low
                };
                let Some(file) = crt.file_handles.get_mut(&handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let from = match method {
                    0 => SeekFrom::Start(distance.max(0) as u64),
                    1 => SeekFrom::Current(distance),
                    2 => SeekFrom::End(distance),
                    _ => return Ok(ProviderReturn::U32(u32::MAX)),
                };
                match file.file.seek(from) {
                    Ok(position) => {
                        if high_pointer != 0 {
                            io.write_u32(high_pointer, (position >> 32) as u32)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(position as u32))
                    }
                    Err(_) => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }

#[inline]
fn dispatch_arm_kernel_get_file_size(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let high_pointer = frame.arguments[1];
                let Some(file) = crt.file_handles.get(&handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let length = file
                    .file
                    .metadata()
                    .map(|metadata| metadata.len())
                    .unwrap_or(0);
                if high_pointer != 0 {
                    io.write_u32(high_pointer, (length >> 32) as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(length as u32))
            }

#[inline]
fn dispatch_arm_kernel_find_first_file_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                let data_pointer = frame.arguments[1];
                if path_pointer == 0 || data_pointer == 0 {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let entries = find_first_entries(&path, crt.asset_root.as_deref());
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!(
                        "KERNEL_FIND_FIRST_FILE path={path:?} matches={}",
                        entries.len()
                    );
                }
                if entries.is_empty() {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                write_find_data(io, data_pointer, &entries[0])?;
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.find_handles
                    .insert(handle, FindSearch { entries, index: 1 });
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_kernel_find_next_file_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let data_pointer = frame.arguments[1];
                if data_pointer == 0 {
                    crt.last_error = 2;
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(search) = crt.find_handles.get_mut(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                if search.index >= search.entries.len() {
                    crt.last_error = 18; // ERROR_NO_MORE_FILES
                    return Ok(ProviderReturn::U32(0));
                }
                let entry = search.entries[search.index].clone();
                search.index += 1;
                write_find_data(io, data_pointer, &entry)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_find_close(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                if crt.find_handles.remove(&handle).is_some() {
                    Ok(ProviderReturn::U32(1))
                } else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    Ok(ProviderReturn::U32(0))
                }
            }

#[inline]
fn dispatch_arm_kernel_get_file_attributes_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    crt.last_error = 123; // ERROR_INVALID_NAME
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let attributes = guest_file_attributes(&path, crt.asset_root.as_deref());
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!("KERNEL_GET_FILE_ATTRIBUTES path={path:?} result={attributes:#010x}");
                }
                if attributes == u32::MAX {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                }
                Ok(ProviderReturn::U32(attributes))
            }
