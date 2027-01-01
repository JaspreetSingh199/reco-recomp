#[inline]
fn dispatch_arm_codec_crt_getenv(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                // The compatibility guest's environment blocks are empty;
                // do not leak host WINEDEBUG or unrelated environment data.
                let _=read_guest_c_string_bytes(io,frame.arguments[0])?;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_codec_crt_iob(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::U32(crt.std_handles.get(frame.arguments[0] as usize).copied().unwrap_or(0)))
            }

#[inline]
fn dispatch_arm_codec_crt_fwrite(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let [pointer,size,count,stream]=<[u32;4]>::try_from(frame.arguments.as_slice()).unwrap();
                if size==0||count==0{return Ok(ProviderReturn::U32(0));}
                let Some(total)=size.checked_mul(count).filter(|size|*size<=1024*1024)else{return Ok(ProviderReturn::U32(0));};
                if stream!=crt.std_handles[1]&&stream!=crt.std_handles[2]{return Ok(ProviderReturn::U32(0));}
                let bytes=io.read_bytes(pointer,total as usize).map_err(DispatchError::GuestIo)?;
                use std::io::Write as _;
                let wrote=if stream==crt.std_handles[2]{std::io::stderr().lock().write_all(&bytes)}else{std::io::stdout().lock().write_all(&bytes)};
                Ok(ProviderReturn::U32(if wrote.is_ok(){count}else{0}))
            }

#[inline]
fn dispatch_arm_codec_crt_strcspn(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let source=read_guest_c_string_bytes(io,frame.arguments[0])?;
                let reject=read_guest_c_string_bytes(io,frame.arguments[1])?;
                Ok(ProviderReturn::U32(source.iter().position(|b|reject.contains(b)).unwrap_or(source.len()) as u32))
            }

#[inline]
fn dispatch_arm_codec_crt_vsnprintf(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                let common=registration.implementation==InternalProvider::CodecCrtCommonVsprintf;
                let (buffer,capacity,format,va)=if common{
                    // Supplied Cinepak uses option 6 (standard snprintf,
                    // legacy wide specifiers), NULL locale, x86 va_list.
                    if frame.arguments[0]!=6||frame.arguments[1]!=0||frame.arguments[5]!=0{return Ok(ProviderReturn::U32(u32::MAX));}
                    (frame.arguments[2],frame.arguments[3],frame.arguments[4],frame.arguments[6])
                }else{(frame.arguments[0],frame.arguments[1],frame.arguments[2],frame.arguments[3])};
                if capacity>1024*1024||format==0||(capacity!=0&&buffer==0){return Ok(ProviderReturn::U32(u32::MAX));}
                let raw=read_guest_c_string_bytes(io,format)?;
                let fmt=String::from_utf8_lossy(&raw);
                // Actual Wine debug format uses pointer-width %Id on x86.
                let mut normalized=String::new();
                let mut chars=fmt.chars().peekable();
                while let Some(ch)=chars.next(){
                    normalized.push(ch);
                    if ch=='%'&&chars.peek()==Some(&'%'){normalized.push(chars.next().unwrap());}
                    else if ch=='%'&&chars.peek()==Some(&'I'){
                        let mut look=chars.clone();look.next();
                        if look.peek()==Some(&'d'){chars.next();}
                    }
                }
                let Ok(output)=format_guest_string(io,va,0,&normalized,None)else{return Ok(ProviderReturn::U32(u32::MAX));};
                let output=output.as_bytes();
                if output.len()>1024*1024{return Ok(ProviderReturn::U32(u32::MAX));}
                let cap=capacity as usize;
                if cap!=0{
                    let copy=output.len().min(if common{cap-1}else{cap});
                    let mut bytes=output[..copy].to_vec();
                    if common||copy<cap{bytes.push(0);}
                    io.write_bytes(buffer,&bytes).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(if !common&&output.len()>=cap{u32::MAX}else{output.len() as u32}))
            }
