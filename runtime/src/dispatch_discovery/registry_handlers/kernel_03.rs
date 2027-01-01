#[inline]
fn dispatch_arm_kernel_local_alloc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = frame.arguments[1];
                let pointer = io.allocate(size).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_kernel_local_free(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                io.free(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_kernel_local_lock(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                io.allocation_size(pointer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }

#[inline]
fn dispatch_arm_kernel_local_unlock(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                io.allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_local_size(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }

#[inline]
fn dispatch_arm_kernel_get_version() -> Result<ProviderReturn, DispatchError> {
                // Compatibility profile: Windows 2000 (5.0, build 2195).
                Ok(ProviderReturn::U32(0x0893_0005))
            }

#[inline]
fn dispatch_arm_kernel_get_system_info(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                // NT-compatible 32-bit guest profile, not the host's 64-bit
                // address space or host CPU count. One cooperative guest CPU;
                // allocator granularity matches the existing VirtualAlloc model.
                let out=frame.arguments[0];
                let words=[0u32,VIRTUAL_PAGE_SIZE,0x00010000,0x7ffeffff,1,1,586,VIRTUAL_ALLOCATION_GRANULARITY,6];
                let data:Vec<u8>=words.into_iter().flat_map(u32::to_le_bytes).collect();
                io.write_bytes(out,&data).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_kernel_get_oemcp() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(437)) }

#[inline]
fn dispatch_arm_kernel_get_cpinfo(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let code_page = frame.arguments[0];
                let output = frame.arguments[1];
                if output == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(resolved_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let max_char_size: u32 = if resolved_code_page == 65001 { 4 } else { 1 };
                let mut info = [0u8; 20];
                info[..4].copy_from_slice(&max_char_size.to_le_bytes());
                info[4] = b'?';
                io.write_bytes(output, &info)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_get_process_version(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                let process_id = frame.arguments[0];
                Ok(ProviderReturn::U32(if process_id == 0 || process_id == 1 {
                    0x0004_0000
                } else {
                    0
                }))
            }

#[inline]
fn dispatch_arm_kernel_get_current_process_id() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(1)) }

#[inline]
fn dispatch_arm_kernel_get_current_thread_id(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(crt.thread_id)) }

#[inline]
fn dispatch_arm_kernel_create_thread(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                let [security, stack_size, entry, parameter, flags, id_out] = frame
                    .arguments
                    .as_slice()
                    .try_into()
                    .expect("CreateThread ABI");
                if security != 0 || flags & !4 != 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported CreateThread security={security:#x} flags={flags:#x}"
                    )));
                }
                Ok(ProviderReturn::Thread(ThreadAction::Create {
                    stack_size,
                    entry,
                    parameter,
                    suspended: flags & 4 != 0,
                    id_out,
                }))
            }

#[inline]
fn dispatch_arm_kernel_resume_thread(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::Thread(
                ThreadAction::Resume(frame.arguments[0]),
            )) }

#[inline]
fn dispatch_arm_kernel_exit_thread(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::Thread(ThreadAction::Exit(
                frame.arguments[0],
            ))) }

#[inline]
fn dispatch_arm_kernel_get_current_process() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(u32::MAX)) }

#[inline]
fn dispatch_arm_kernel_get_current_thread() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(u32::MAX - 1)) }

#[inline]
fn dispatch_arm_kernel_lstrlen_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut address = frame.arguments[0];
                if address == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut length = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    length = length.saturating_add(1);
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrlenA overflow".into()))?;
                }
                Ok(ProviderReturn::U32(length))
            }

#[inline]
fn dispatch_arm_kernel_local_re_alloc(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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
fn dispatch_arm_kernel_get_startup_info_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let mut buffer = [0u8; 68];
                buffer[0..4].copy_from_slice(&68u32.to_le_bytes());
                io.write_bytes(pointer, &buffer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_kernel_get_module_handle_w(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer=frame.arguments[0];
                if pointer==0{return Ok(ProviderReturn::U32(crt.main_module_base));}
                let mut units=Vec::new();
                for index in 0..4096u32{
                    let at=pointer.checked_add(index*2).ok_or_else(||DispatchError::GuestIo("module name overflow".into()))?;
                    let bytes=io.read_bytes(at,2).map_err(DispatchError::GuestIo)?;
                    let unit=u16::from_le_bytes([bytes[0],bytes[1]]);
                    if unit==0{break;}
                    units.push(unit);
                }
                if units.len()==4096{crt.last_error=126;return Ok(ProviderReturn::U32(0));}
                let Ok(name)=String::from_utf16(&units)else{crt.last_error=126;return Ok(ProviderReturn::U32(0));};
                let name=name.to_ascii_lowercase();
                let basename=name.rsplit(['/', '\\']).next().unwrap_or("");
                let result=crt.modules.get(basename).or_else(||crt.modules.get(&format!("{basename}.dll"))).or_else(||crt.modules.get(&format!("{basename}.exe"))).copied().unwrap_or(0);
                if result==0{crt.last_error=126;}
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_kernel_get_module_handle_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(crt.main_module_base));
                }
                let mut bytes = Vec::new();
                let mut address = name_pointer;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    bytes.push(byte.to_ascii_lowercase());
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("module name overflow".into()))?;
                    if bytes.len() > 4096 {
                        return Err(DispatchError::GuestIo("module name too long".into()));
                    }
                }
                let raw = String::from_utf8_lossy(&bytes);
                let basename = raw.rsplit(['/', '\\']).next().unwrap_or(&raw).to_owned();
                let mut candidates = vec![basename.clone()];
                if !basename.contains('.') {
                    candidates.push(format!("{basename}.dll"));
                    candidates.push(format!("{basename}.exe"));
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
fn dispatch_arm_kernel_set_error_mode(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let previous = crt.error_mode;
                crt.error_mode = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }

#[inline]
fn dispatch_arm_kernel_exit_process(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Err(DispatchError::GuestProcessExit {
                exit_code: frame.arguments[0],
            }) }

#[inline]
fn dispatch_arm_kernel_get_module_file_name_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let module = frame.arguments[0];
                let buffer = frame.arguments[1];
                let size = frame.arguments[2] as usize;
                if buffer == 0 || size == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let Some(path) = crt.module_file_names.get(&base) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let bytes = path.as_bytes();
                let copy = bytes.len().min(size.saturating_sub(1));
                io.write_bytes(buffer, &bytes[..copy])
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer
                        .checked_add(copy as u32)
                        .ok_or_else(|| DispatchError::GuestIo("filename buffer overflow".into()))?,
                    &[0u8],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(copy as u32))
            }

#[inline]
fn dispatch_arm_kernel_get_system_directory_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                const SYSTEM_DIRECTORY: &[u8] = b"C:\\Windows\\System32";
                let buffer = frame.arguments[0];
                let size = frame.arguments[1] as usize;
                let required = SYSTEM_DIRECTORY.len() + 1;
                if buffer == 0 || size < required {
                    return Ok(ProviderReturn::U32(required as u32));
                }
                io.write_bytes(buffer, SYSTEM_DIRECTORY)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer
                        .checked_add(SYSTEM_DIRECTORY.len() as u32)
                        .ok_or_else(|| {
                            DispatchError::GuestIo("system directory buffer overflow".into())
                        })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(SYSTEM_DIRECTORY.len() as u32))
            }

#[inline]
fn dispatch_arm_kernel_get_current_directory_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let directory = current_guest_directory(crt);
                let required = directory.len() + 1;
                if buffer == 0 || size < required {
                    return Ok(ProviderReturn::U32(required as u32));
                }
                io.write_bytes(buffer, directory.as_bytes())
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer.checked_add(directory.len() as u32).ok_or_else(|| {
                        DispatchError::GuestIo("current directory buffer overflow".into())
                    })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(directory.len() as u32))
            }

#[inline]
fn dispatch_arm_kernel_get_short_path_name_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                // Our guest volume has no generated 8.3 aliases. The API
                // returns the existing long spelling on such volumes.
                let input=frame.arguments[0];let out=frame.arguments[1];let cap=frame.arguments[2];
                if input==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let raw=read_guest_c_string_bytes(io,input)?;
                let dir=current_guest_directory(crt);
                let Some(path)=full_guest_path(&raw,dir.as_bytes())else{crt.last_error=123;return Ok(ProviderReturn::U32(0));};
                if !path.starts_with(b"C:\\")&&!path.starts_with(b"D:\\"){crt.last_error=123;return Ok(ProviderReturn::U32(0));}
                let path_text=String::from_utf8_lossy(&path);
                let known=crt.module_file_names.values().any(|name|name.eq_ignore_ascii_case(&path_text));
                if !known&&guest_file_attributes(&path_text,crt.asset_root.as_deref())==u32::MAX{
                    crt.last_error=2;return Ok(ProviderReturn::U32(0));
                }
                let len=raw.len() as u32;
                if cap<=len{return Ok(ProviderReturn::U32(len+1));}
                if out==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let mut bytes=raw;bytes.push(0);
                io.write_bytes(out,&bytes).map_err(DispatchError::GuestIo)?;Ok(ProviderReturn::U32(len))
            }

#[inline]
fn dispatch_arm_kernel_write_private_profile_string_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let [section,key,value,filename]=frame.arguments[..4]else{unreachable!()};
                if filename==0||section==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let filename=read_guest_string_raw(io,filename)?;
                if !filename.eq_ignore_ascii_case("system.ini")&&!filename.eq_ignore_ascii_case("C:\\Windows\\system.ini"){
                    crt.last_error=50;return Ok(ProviderReturn::U32(0));
                }
                let section=read_guest_string_raw(io,section)?;
                let key=if key==0{None}else{Some(read_guest_string_raw(io,key)?)};
                let value=if value==0{None}else{Some(read_guest_string_raw(io,value)?)};
                let root=std::env::var("RECOIL_RUNTIME_FS").map(PathBuf::from).unwrap_or_else(|_|PathBuf::from("/tmp/recoil-runtime-fs"));
                let result=write_codec_profile(&root,&section,key.as_deref(),value.as_deref());
                if let Err(error)=result{crt.last_error=error;return Ok(ProviderReturn::U32(0));}
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_get_full_path_name_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let directory = current_guest_directory(crt);
                guest_full_path_name_a(io, &mut crt.last_error, &frame.arguments, directory.as_bytes())
            }

#[inline]
fn dispatch_arm_kernel_get_command_line_a() -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::U32(CRT_CMDLINE_GUEST_ADDRESS))
            }

#[inline]
fn dispatch_arm_kernel_get_command_line_w() -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::U32(CRT_WCMDLINE_GUEST_ADDRESS))
            }

#[inline]
fn dispatch_arm_kernel_get_time_zone_information(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                const TIME_ZONE_ID_UNKNOWN: u32 = 0;
                const TIME_ZONE_INFORMATION_SIZE: usize = 172;
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    io.write_bytes(pointer, &[0u8; TIME_ZONE_INFORMATION_SIZE])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(TIME_ZONE_ID_UNKNOWN))
            }

#[inline]
fn dispatch_arm_kernel_get_local_time(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    let (seconds, millis) = current_unix_time();
                    write_system_time(io, pointer, seconds, millis)?;
                }
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_kernel_file_time_to_system_time(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let file_time_pointer = frame.arguments[0];
                let system_time_pointer = frame.arguments[1];
                if file_time_pointer == 0 || system_time_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let low = io
                    .read_u32(file_time_pointer)
                    .map_err(DispatchError::GuestIo)? as u64;
                let high = io
                    .read_u32(file_time_pointer.wrapping_add(4))
                    .map_err(DispatchError::GuestIo)? as u64;
                let file_time = low | (high << 32);
                let seconds_since_1601 = (file_time / 10_000_000) as i64;
                let millis = ((file_time % 10_000_000) / 10_000) as u16;
                let unix_seconds = seconds_since_1601 - 116_444_736_000;
                write_system_time(io, system_time_pointer, unix_seconds, millis)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_file_time_to_local_file_time(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let source = frame.arguments[0];
                let destination = frame.arguments[1];
                if source == 0 || destination == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = io.read_bytes(source, 8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_kernel_set_unhandled_exception_filter(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let previous = crt.unhandled_exception_filter;
                crt.unhandled_exception_filter = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }

#[inline]
fn dispatch_arm_kernel_system_time_to_file_time(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let system_time_pointer = frame.arguments[0];
                let file_time_pointer = frame.arguments[1];
                if system_time_pointer == 0 || file_time_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = io
                    .read_bytes(system_time_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                let mut fields = [0u16; 8];
                for (index, field) in fields.iter_mut().enumerate() {
                    *field = u16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]]);
                }
                let year = i64::from(fields[0]);
                if year < 1601 {
                    return Ok(ProviderReturn::U32(0));
                }
                let unix_seconds = system_time_fields_to_unix(&fields);
                let file_time = (unix_seconds + 116_444_736_000) as u64 * 10_000_000
                    + u64::from(fields[7]) * 10_000;
                io.write_u32(file_time_pointer, file_time as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(file_time_pointer.wrapping_add(4), (file_time >> 32) as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
