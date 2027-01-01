#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    pub(crate) fn invoke(&mut self,id:u32,stack:u32,ecx:u32)->Result<u32,String>{
        match self.invoke_boundary(id,stack,ecx)?{
            NativeBoundaryResult::Value(value)=>Ok(value),
            NativeBoundaryResult::Vfw(_)|NativeBoundaryResult::VfwClose(_)|NativeBoundaryResult::VfwFrame(_)=>Ok(crate::vfw::ICERR_UNSUPPORTED),
            NativeBoundaryResult::VfwOpen(handle)=>{self.crt.msvfw.release_hic(handle);Ok(0)},
            _=>Err("native guest callback requires active bridge".into()),
        }
    }
    fn invoke_boundary(&mut self,id:u32,stack:u32,ecx:u32)->Result<NativeBoundaryResult,String>{
        self.invoke_boundary_captured(id,stack,ecx,None)
    }
    fn invoke_boundary_captured(&mut self,id:u32,stack:u32,ecx:u32,saved:Option<[u32;9]>)->Result<NativeBoundaryResult,String>{
        use crate::dispatch::{GuestCallFrame,ProviderReturn};
        #[cfg(feature="interactive")]
        if !Self::service_window(&mut self.window,&mut self.crt,&self.memory,&mut self.next_window_pump)?{
            return Ok(NativeBoundaryResult::Exit(0));
        }

        let identity=self.bindings.get(&id).cloned().ok_or("unknown native binding")?;
        let r=self.registry.registration(&identity).cloned().ok_or("missing registration")?;
        let target=r.address.0;
        let count=r.convention.argument_count();
        let size=count.checked_add(1).and_then(|n|n.checked_mul(4)).ok_or("native frame overflow")?;
        let bytes=self.memory.read_bytes_view(stack,size)?;
        let mut words=bytes.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap()));
        let frame=GuestCallFrame{return_address:words.next().ok_or("empty frame")?,ecx,
            argument_base:stack.checked_add(4).ok_or("argument base overflow")?,arguments:words.collect()};
        drop(bytes);
        if let Some(teb)=self.active_teb{
            self.crt.last_error=self.memory.read_u32(teb+0x34)?;
        }
        // Mirror the 64 inline Win32 TLS slots before and after each call.
        if let Some(teb)=self.active_teb{
            self.mirror_tls_from_teb(teb)?;
        }
        if r.implementation==crate::dispatch::InternalProvider::KernelTlsAlloc && self.crt.tls_slots.iter().take(64).all(Option::is_some) && self.crt.tls_slots.len()>=64{
            return Ok(NativeBoundaryResult::Value(u32::MAX));
        }
        // Bootstrap only: existing virtual-region bookkeeping uses RW backing.
        // Reject unsupported page protections rather than pretending to enforce them.
        #[cfg(feature="interactive")]
        let primary_copies_before=self.crt.ddraw.primary_copies;
        #[cfg(feature="interactive")]
        if r.implementation==crate::dispatch::InternalProvider::UserDialogBoxParamA&&self.window.is_some(){
            let result=if self.memory.is_executable(frame.arguments[3]){
                crate::dispatch::begin_modal_dialog(&mut self.crt,&self.memory,&frame.arguments)
            }else{Err(87)};
            match result{
                Ok(call)=>return Ok(NativeBoundaryResult::Modal(call)),
                Err(code)=>{
                    self.crt.last_error=code;
                    if let Some(teb)=self.active_teb{self.memory.write_u32(teb+0x34,code)?;}
                    return Ok(NativeBoundaryResult::Value(u32::MAX));
                }
            }
        }
        if r.implementation==crate::dispatch::InternalProvider::KernelIsBadPtr {
            let crate::compat::ImportSymbol::Name(name)=&identity.symbol else{return Err("pointer probe requires named import".into());};
            let address=frame.arguments[0];
            let valid=match name.as_str(){
                "IsBadReadPtr"=>self.memory.probe_data(address,frame.arguments[1],false),
                "IsBadWritePtr"=>self.memory.probe_data(address,frame.arguments[1],true),
                "IsBadCodePtr"=>self.memory.is_executable(address),
                _=>return Err("unknown native pointer probe".into()),
            };
            return Ok(NativeBoundaryResult::Value(u32::from(!valid)));
        }
        let mut outcome=if r.implementation==crate::dispatch::InternalProvider::NativeGuest || matches!(r.implementation,
            crate::dispatch::InternalProvider::AdvapiRegOpenKeyExA | crate::dispatch::InternalProvider::AdvapiRegCloseKey){
            let crate::compat::ImportSymbol::Name(name)=&identity.symbol else{return Err("native game API requires named import".into());};
            if name=="WaitForSingleObject"{
                if let Some(&id)=self.crt.thread_handles.get(&frame.arguments[0]){
                    let thread=self.threads.get(&id).ok_or("native thread handle has no state")?;
                    return match thread.state{
                        NativeThreadState::Finished(_)=>Ok(NativeBoundaryResult::Value(0)),
                        _ if frame.arguments[1]==0=>Ok(NativeBoundaryResult::Value(258)),
                        _ if self.cooperative_threads && self.active_teb.is_some()=>Ok(NativeBoundaryResult::Join(id,frame.arguments[1])),
                        _=>Err("native thread wait requires an active cooperative bridge".into()),
                    };
                }
            }
            if self.cooperative_threads && self.active_selector.is_some() &&
                matches!(name.as_str(),"WaitForSingleObject"|"WaitForMultipleObjects"){
                let Some((handles,all,ms))=self.event_wait_args(name,&frame.arguments)? else{
                    if let Some(teb)=self.active_teb{self.memory.write_u32(teb+0x34,self.crt.last_error)?;}
                    return Ok(NativeBoundaryResult::Value(u32::MAX));
                };
                return Ok(NativeBoundaryResult::WaitEvents(handles,all,ms));
            }
            let value=if name=="MovieAudioClock"&&identity.module=="recoil.internal"{
                    #[cfg(feature="interactive")]
                    {self.native_movie_audio_frame(frame.arguments[0],frame.arguments[1],frame.arguments[2])}
                    #[cfg(not(feature="interactive"))]
                    {frame.arguments[1]}
                }else if name=="RetailCaptureSourceGain"&&identity.module=="recoil.internal"{
                    let voice=frame.arguments[0];
                    if let Some(buffer)=self.retail_voice_buffer(voice){
                        self.crt.audio.capture_retail_source_gain(buffer,voice,
                            f32::from_bits(frame.arguments[1]),f32::from_bits(frame.arguments[2]));
                    }
                    0
                }else if name=="RetailResumeSourceGain"&&identity.module=="recoil.internal"{
                    self.retail_resume_source_gain(frame.arguments[0]).unwrap_or(u32::MAX)
                }else if name=="RetailWarning"&&identity.module=="recoil.internal"{
                    if let Ok(message)=crate::dispatch::retail_warning_message(&self.memory,frame.arguments[0]){
                        eprintln!("RETAIL_WARNING {message}");
                        if std::env::var_os("RECOIL_WARNING_AUDIO_TRACE").is_some(){
                            let read=|address|self.memory.read_u32(address).ok();
                            let master=read(0x0056b3c4).and_then(read).map(f32::from_bits);
                            for (kind,address) in [("lock_on",0x00779a74),("no_ammo",0x00779a8c)]{
                                let handle=read(address);
                                let field=|offset|handle.filter(|&h|h!=0).and_then(|h|h.checked_add(offset)).and_then(read);
                                let source=field(16).map(f32::from_bits);
                                let sound_type=field(0);
                                let flags=field(12).map(|v|v&0xff);
                                let init_a=read(0x0056b2a0);
                                let init_b=read(0x0056b2a4);
                                let backend=read(0x0056b2ac);
                                let estimated_gain=if matches!(sound_type,Some(t) if t!=1){
                                    source.zip(master).map(|(s,m)|s*m)
                                }else{None};
                                eprintln!("WARNING_AUDIO_SNAPSHOT kind={kind} handle={handle:08x?} type={sound_type:?} flags={flags:02x?} source_gain={source:?} master_gain={master:?} estimated_gain={estimated_gain:?} init_a={init_a:?} init_b={init_b:?} backend={backend:?}");
                            }
                        }
                    }
                    0
                }else if identity.module=="advapi32.dll"{self.native_registry(name,&frame.arguments)?}
                else if name=="SetCurrentDirectoryA"{self.native_directory(name,&frame.arguments)?}
                else{self.native_sync(name,&frame.arguments)?};
            Ok(ProviderReturn::U32(value))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelGetCurrentDirectoryA | crate::dispatch::InternalProvider::KernelGetFullPathNameA){
            let crate::compat::ImportSymbol::Name(name)=&identity.symbol else{return Err("directory API requires named import".into());};
            Ok(ProviderReturn::U32(self.native_directory(name,&frame.arguments)?))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelCreateFileA | crate::dispatch::InternalProvider::KernelFindFirstFileA | crate::dispatch::InternalProvider::KernelGetFileAttributesA | crate::dispatch::InternalProvider::KernelCreateDirectoryA){
            // The shared provider accepts absolute guest paths; resolve relative
            // paths against native process CWD without changing interpreter behavior.
            if let Some(mut path)=self.native_path(frame.arguments[0])?{
                path.push(0);
                let ptr=self.memory.allocate(path.len() as u32)?;
                self.memory.write_bytes(ptr,&path)?;
                let mut resolved=GuestCallFrame{return_address:frame.return_address,ecx:frame.ecx,argument_base:frame.argument_base,arguments:frame.arguments.clone()};
                resolved.arguments[0]=ptr;
                let result=self.registry.invoke_with_io(&identity,target,&resolved,&mut self.crt,&mut self.memory);
                self.memory.free(ptr)?;
                result
            }else{
                self.crt.last_error=123;
                Ok(ProviderReturn::U32(if r.implementation==crate::dispatch::InternalProvider::KernelCreateDirectoryA{0}else{u32::MAX}))
            }
        }else if r.implementation==crate::dispatch::InternalProvider::KernelCloseHandle && self.close_codec_object(frame.arguments[0])?{
            Ok(ProviderReturn::U32(1))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelCloseHandle && self.events.remove(&frame.arguments[0]).is_some(){
            Ok(ProviderReturn::U32(1))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::UserMessageBoxA | crate::dispatch::InternalProvider::UserMessageBoxExA){
            let text=if frame.arguments[1]==0{String::new()}else{self.bounded_native_string(frame.arguments[1])?};
            let title=if frame.arguments[2]==0{String::new()}else{self.bounded_native_string(frame.arguments[2])?};
            let count=self.dialog_counts.entry((title,text,frame.arguments[3])).or_default();
            *count=count.saturating_add(1);
            if *count>3{return Err("native repeated dialog: stopping automatic retries".into());}
            self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory)
        }else if r.implementation==crate::dispatch::InternalProvider::KernelFormatMessageA{
            let result=self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory);
            if let Ok(ProviderReturn::U32(count))=&result{
                if *count!=0 && frame.arguments[0]&0x100!=0{
                    let ptr=self.memory.read_u32(frame.arguments[4])?;
                    let size=self.memory.allocation_size(ptr)?;
                    self.local_blocks.insert(ptr,(ptr,size,0,false));
                }
            }
            result
        }else if r.implementation==crate::dispatch::InternalProvider::KernelRtlUnwind {
            eprintln!("NATIVE_SEH_UNWIND_REQUEST target={:08x} target_ip={:08x} record={:08x} value={:08x} caller={:08x} esp={:08x} search_active={} teb={:08x?}", frame.arguments[0], frame.arguments[1], frame.arguments[2], frame.arguments[3], frame.return_address, stack, self.seh_search_active, self.active_teb);
            let request=NativeUnwindRequest{target:frame.arguments[0],target_ip:frame.arguments[1],record_ptr:frame.arguments[2],value:frame.arguments[3],caller:frame.return_address,stack,teb:self.active_teb,search_active:self.seh_search_active};
            let teb=request.same_stack_teb()?;
            let target=request.target;
            let chain=self.seh_unwind_prefix(teb,target)?;
            let saved=saved.ok_or("native unwind requires captured registers")?;
            let (cs,ss):(u16,u16);
            unsafe{std::arch::asm!("mov {cs:x}, cs","mov {ss:x}, ss",cs=out(reg) cs,ss=out(reg) ss,options(nomem,nostack,preserves_flags));}
            let mut context=native_exception_context(saved,request.caller,request.stack,cs,ss)?;
            let value=request.value;
            context[176..180].copy_from_slice(&value.to_le_bytes());
            return Ok(NativeBoundaryResult::Unwind(PendingNativeUnwind{request,context,chain}));
        }else if r.implementation==crate::dispatch::InternalProvider::KernelRaiseException {
            let record=self.exception_record(frame.arguments[0],frame.arguments[1],frame.return_address,frame.arguments[2],frame.arguments[3])?;
            eprintln!("NATIVE_EXCEPTION record={:08x?} esp={:08x} ecx={:08x}",record,stack,ecx);
            if record[0]==0xe06d7363 && record[4]==3 && record[5]==0x19930520{
                eprintln!("NATIVE_CPP_TYPES {:?}",self.cpp_exception_types(record[7]));
            }
            let chain=self.active_teb.map(|teb|self.seh_chain(teb)).transpose()?.unwrap_or_default();
            eprintln!("NATIVE_SEH_CHAIN {chain:08x?}");
            if let Some(saved)=saved{
                let (cs,ss):(u16,u16);
                unsafe{std::arch::asm!("mov {cs:x}, cs","mov {ss:x}, ss",cs=out(reg) cs,ss=out(reg) ss,options(nomem,nostack,preserves_flags));}
                let context=native_exception_context(saved,frame.return_address,stack,cs,ss)?;
                eprintln!("NATIVE_SEH_CONTEXT saved={saved:08x?} resume={:08x}",frame.return_address);
                // Opt-in only until tested against actual MFC. No unwind or
                // arbitrary stack transfer; search supports checked same-stack continuation.
                if std::env::var_os("RECOIL_NATIVE_SEH_SEARCH").is_some() && !self.seh_search_active{
                    return Ok(NativeBoundaryResult::Exception{record,context,chain});
                }
            }
            return Err("native exception unwind not implemented (search is opt-in)".into());
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelLoadLibraryA | crate::dispatch::InternalProvider::KernelGetModuleHandleA){
            let ptr=frame.arguments[0];
            let lookup=r.implementation==crate::dispatch::InternalProvider::KernelGetModuleHandleA;
            let result=if ptr==0 && lookup{self.crt.main_module_base}
            else if ptr==0{0}
            else{
                let raw=self.bounded_native_string(ptr)?.to_ascii_lowercase();
                if !lookup && std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){eprintln!("NATIVE_LOAD_LIBRARY name={raw:?}");}
                let name=raw.rsplit(['/', '\\']).next().unwrap_or("");
                self.crt.modules.get(name).or_else(||self.crt.modules.get(&format!("{name}.dll"))).or_else(||self.crt.modules.get(&format!("{name}.exe"))).copied().unwrap_or(0)
            };
            if result==0{self.crt.last_error=126;}
            Ok(ProviderReturn::U32(result))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelGetProcAddress{
            let module=frame.arguments[0];
            let ptr=frame.arguments[1];
            let key=if ptr<65536{format!("\0#{ptr}")}else{self.bounded_native_string(ptr)?};
            let direct=self.crt.module_exports.get(&module).and_then(|e|e.get(&key)).copied().unwrap_or(0);
            let result=if direct!=0{direct}else{self.provider_export(module,&key)?};
            if result==0{self.crt.last_error=127;}
            println!("NATIVE_GET_PROC module={module:08x} name={key:?} result={result:08x}");
            Ok(ProviderReturn::U32(result))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelFreeLibrary{
            let known=self.crt.modules.values().any(|&base|base==frame.arguments[0]);
            if !known{self.crt.last_error=6;}
            // Images and opaque provider tokens remain process-lifetime mappings.
            Ok(ProviderReturn::U32(u32::from(known)))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelLocalHandle{
            let p=frame.arguments[0];
            let h=self.local_blocks.iter().find_map(|(&h,&(base,_,_,_))|(p==base).then_some(h)).unwrap_or(0);
            if h==0{self.crt.last_error=6;}
            Ok(ProviderReturn::U32(h))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelGlobalHandle{
            let p=frame.arguments[0];
            let h=self.global_blocks.iter().find_map(|(&h,&(base,_,_,_))|if p==base{Some(h)}else{None}).unwrap_or(0);
            if h==0{self.crt.last_error=6;}
            Ok(ProviderReturn::U32(h))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelGlobalAlloc | crate::dispatch::InternalProvider::KernelGlobalFree | crate::dispatch::InternalProvider::KernelGlobalLock | crate::dispatch::InternalProvider::KernelGlobalUnlock | crate::dispatch::InternalProvider::KernelGlobalSize | crate::dispatch::InternalProvider::KernelGlobalReAlloc){
            use crate::dispatch::InternalProvider::*;
            let op=r.implementation.clone();
            let h=frame.arguments[0];
            let value=if op==KernelGlobalAlloc{
                let flags=h;
                let size=frame.arguments[1];
                if flags & !0x2042 != 0 {self.crt.last_error=87;0}
                else if let Ok(p)=self.memory.allocate(size.max(1)){
                    let movable=flags&2!=0;
                    let handle=if movable{self.memory.allocate(4).unwrap_or(0)}else{p};
                    if handle==0{self.memory.free(p)?;self.crt.last_error=8;0}
                    else{self.global_blocks.insert(handle,(p,size,0,movable));handle}
                }else{self.crt.last_error=8;0}
            }else if h==0 && op==KernelGlobalFree{0}
            else if let Some(&(p,size,locks,movable))=self.global_blocks.get(&h){
                match op{
                    KernelGlobalFree=>{
                        self.memory.free(p)?;
                        if movable{self.memory.free(h)?;}
                        self.global_blocks.remove(&h);0
                    }
                    KernelGlobalLock=>{
                        if movable{self.global_blocks.get_mut(&h).unwrap().2=locks.saturating_add(1).min(255);}
                        p
                    }
                    KernelGlobalUnlock=>{
                        if !movable || locks==0{self.crt.last_error=158;0}
                        else{self.global_blocks.get_mut(&h).unwrap().2=locks-1;self.crt.last_error=0;u32::from(locks>1)}
                    }
                    KernelGlobalSize=>size,
                    KernelGlobalReAlloc=>{
                        let n=frame.arguments[1];
                        let flags=frame.arguments[2];
                        if flags & !0x2042 != 0 || n==0 {self.crt.last_error=87;0}
                        else if n==size{h}
                        else if locks!=0 || (!movable && flags&2==0){self.crt.last_error=8;0}
                        else if let Ok(q)=self.memory.allocate(n){
                            let bytes=self.memory.read_bytes(p,size.min(n) as usize)?;
                            self.memory.write_bytes(q,&bytes)?;
                            self.memory.free(p)?;
                            self.global_blocks.remove(&h);
                            let new_handle=if movable{h}else{q};
                            self.global_blocks.insert(new_handle,(q,n,0,movable));new_handle
                        }else{self.crt.last_error=8;0}
                    }
                    _=>unreachable!()
                }
            }else{self.crt.last_error=6;if op==KernelGlobalFree{h}else{0}};
            Ok(ProviderReturn::U32(value))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelLocalAlloc | crate::dispatch::InternalProvider::KernelLocalFree | crate::dispatch::InternalProvider::KernelLocalLock | crate::dispatch::InternalProvider::KernelLocalUnlock | crate::dispatch::InternalProvider::KernelLocalSize | crate::dispatch::InternalProvider::KernelLocalReAlloc){
            use crate::dispatch::InternalProvider::*;
            let op=r.implementation.clone();
            let h=frame.arguments[0];
            let value=if op==KernelLocalAlloc{
                let flags=h;
                let size=frame.arguments[1].max(1);
                if flags & !0x42 != 0 {self.crt.last_error=87;0}
                else if let Ok(p)=self.memory.allocate(size){
                    let movable=flags&2!=0;
                    let handle=if movable{self.memory.allocate(4).unwrap_or(0)}else{p};
                    if handle==0{self.memory.free(p)?;self.crt.last_error=8;0}
                    else{self.local_blocks.insert(handle,(p,size,0,movable));handle}
                }else{self.crt.last_error=8;0}
            }else if h==0 && op==KernelLocalFree{0}
            else if let Some(&(p,size,locks,movable))=self.local_blocks.get(&h){
                match op{
                    KernelLocalFree=>{
                        self.memory.free(p)?;
                        if movable{self.memory.free(h)?;}
                        self.local_blocks.remove(&h);0
                    }
                    KernelLocalLock=>{
                        if movable{self.local_blocks.get_mut(&h).unwrap().2=locks.saturating_add(1).min(255);}
                        p
                    }
                    KernelLocalUnlock=>{
                        if !movable || locks==0{self.crt.last_error=158;0}
                        else{self.local_blocks.get_mut(&h).unwrap().2=locks-1;self.crt.last_error=0;u32::from(locks>1)}
                    }
                    KernelLocalSize=>size,
                    KernelLocalReAlloc=>{
                        let n=frame.arguments[1].max(1);
                        let flags=frame.arguments[2];
                        if flags & !0x42 != 0 {self.crt.last_error=87;0}
                        else if n==size{h}
                        else if locks!=0{self.crt.last_error=8;0}
                        else if !movable && flags&2==0{
                            if self.memory.resize_in_place(p,n){
                                self.local_blocks.get_mut(&h).unwrap().1=n;h
                            }else{self.crt.last_error=8;0}
                        }
                        else if let Ok(q)=self.memory.allocate(n){
                            let bytes=self.memory.read_bytes(p,size.min(n) as usize)?;
                            self.memory.write_bytes(q,&bytes)?;
                            self.memory.free(p)?;
                            self.local_blocks.remove(&h);
                            let new_handle=if movable{h}else{q};
                            self.local_blocks.insert(new_handle,(q,n,0,movable));new_handle
                        }else{self.crt.last_error=8;0}
                    }
                    _=>unreachable!()
                }
            }else{self.crt.last_error=6;if op==KernelLocalFree{h}else{0}};
            Ok(ProviderReturn::U32(value))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelGetCommandLineA | crate::dispatch::InternalProvider::KernelGetCommandLineW){
            let wide=r.implementation==crate::dispatch::InternalProvider::KernelGetCommandLineW;
            let index=usize::from(wide);
            if self.command_lines[index]==0{
                let path=self.crt.module_file_names.get(&self.crt.main_module_base).ok_or("missing main module filename")?;
                let command=format!("\"{}\"",path);
                let bytes:Vec<u8>=if wide{command.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()}else{command.bytes().chain(std::iter::once(0)).collect()};
                let p=self.memory.allocate(bytes.len() as u32)?;
                self.memory.write_bytes(p,&bytes)?;
                self.command_lines[index]=p;
            }
            Ok(ProviderReturn::U32(self.command_lines[index]))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::UserPeekMessageA | crate::dispatch::InternalProvider::UserGetMessageA){
            // Unlike the interpreter probe, native execution must not seed
            // synthetic startup/input events. Consume only explicitly posted messages.
            let peek=r.implementation==crate::dispatch::InternalProvider::UserPeekMessageA;
            let output=frame.arguments[0];
            let hwnd=frame.arguments[1];
            let minimum=frame.arguments[2];
            let maximum=frame.arguments[3];
            if output==0 || (hwnd!=0 && hwnd!=u32::MAX && !self.crt.window_proc.contains_key(&hwnd)){
                self.crt.last_error=87;
                Ok(ProviderReturn::U32(if peek{0}else{u32::MAX}))
            }else{
                let index=loop{
                    let index=self.crt.message_queue.iter().position(|msg|{
                        msg.message==0x12 ||
                        ((hwnd==0 || msg.hwnd==hwnd || (hwnd==u32::MAX && msg.hwnd==0))
                        && ((minimum==0 && maximum==0) || (minimum<=msg.message && msg.message<=maximum)))
                    });
                    if peek || index.is_some(){break index;}
                    #[cfg(feature="interactive")]
                    if self.window.is_some(){
                        std::thread::sleep(std::time::Duration::from_millis(2));
                        if !Self::service_window(&mut self.window,&mut self.crt,&self.memory,&mut self.next_window_pump)?{
                            return Ok(NativeBoundaryResult::Exit(0));
                        }
                        continue;
                    }
                    break None;
                };
                if let Some(index)=index{
                    let msg=self.crt.message_queue[index].clone();
                    let raw:[u32;7]=[msg.hwnd,msg.message,msg.wparam,msg.lparam,msg.time,msg.pt_x as u32,msg.pt_y as u32];
                    let bytes:Vec<u8>=raw.into_iter().flat_map(u32::to_le_bytes).collect();
                    // Do not lose the record if the caller supplied an invalid buffer.
                    self.memory.write_bytes(output,&bytes)?;
                    if !peek || frame.arguments[4]&1!=0{self.crt.message_queue.remove(index);}
                    self.crt.last_message_pos=(msg.pt_x,msg.pt_y);
                    self.crt.last_message_time=msg.time;
                    Ok(ProviderReturn::U32(u32::from(peek || msg.message!=0x12)))
                }else if peek{Ok(ProviderReturn::U32(0))}
                else{return Err("native GetMessageA would block: no asynchronous host event source".into());}
            }
        }else if r.implementation==crate::dispatch::InternalProvider::UserWaitMessage{
            if self.cooperative_threads && self.active_selector.is_some() && self.crt.message_queue.is_empty(){
                return Ok(NativeBoundaryResult::WaitMessage);
            }
            loop{
                if !self.crt.message_queue.is_empty(){break Ok(ProviderReturn::U32(1));}
                #[cfg(feature="interactive")]
                if self.window.is_some(){
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    if !Self::service_window(&mut self.window,&mut self.crt,&self.memory,&mut self.next_window_pump)?{
                        return Ok(NativeBoundaryResult::Exit(0));
                    }
                    continue;
                }
                return Err("native WaitMessage requires a host event source".into());
            }
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelQueryPerformanceFrequency | crate::dispatch::InternalProvider::KernelQueryPerformanceCounter){
            let output=frame.arguments[0];
            if output==0{Ok(ProviderReturn::U32(0))}
            else{
                let ticks=if r.implementation==crate::dispatch::InternalProvider::KernelQueryPerformanceFrequency{
                    10_000_000u64
                }else{
                    (self.crt.time_origin.elapsed().as_nanos()/100).min(u64::MAX as u128) as u64
                };
                self.memory.write_bytes(output,&ticks.to_le_bytes())?;
                Ok(ProviderReturn::U32(1))
            }
         }else if r.implementation==crate::dispatch::InternalProvider::AvifilAviStreamRead&&self.is_retail_movie_pcm_read(frame.return_address){
            if let Some(value)=crate::dispatch::retail_movie_pcm_read(&mut self.crt,&mut self.memory,&frame.arguments){
                Ok(ProviderReturn::U32(value))
            }else{
                self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory)
            }
        }else if r.implementation==crate::dispatch::InternalProvider::UserCreateDialogParamA&&!self.memory.is_executable(frame.arguments[3]){
            self.crt.last_error=87;
            Ok(ProviderReturn::U32(0))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelVirtualAlloc && frame.arguments[3]!=4{
            self.crt.last_error=87;
            Ok(ProviderReturn::U32(0))
        }else{
            self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory)
        };
        // Retail video initialization ignores a failed ICLocate/BEGIN and
        // nevertheless sets playback-active. At the exact original AVI open
        // call, preserve its earlier null-controller fallback when no attached
        // codec is available; generic AVI stream consumers remain unaffected.
        if r.implementation==crate::dispatch::InternalProvider::AvifilAviStreamOpenFromFileA
            && matches!(&outcome,Ok(ProviderReturn::U32(0)))
            && self.is_retail_movie_video_open(frame.return_address){
            let output=frame.arguments[0];
            let handle=self.memory.read_u32(output)?;
            let available=self.crt.avi.stream(handle).and_then(|s|s.header())
                .is_some_and(|header|self.crt.msvfw.codec_available(crate::vfw::FOURCC_VIDC,u32::from_le_bytes(header.codec)));
            if !available{
                self.memory.write_u32(output,0)?;
                self.crt.avi.release_stream(handle);
                outcome=Ok(ProviderReturn::U32(crate::dispatch::AVIERR_UNSUPPORTED));
            }
        }
        if let Some(teb)=self.active_teb{
            self.memory.write_u32(teb+0x34,self.crt.last_error)?;
            // TLS indices are process-wide. Clear reused/freed index storage in
            // every TEB (not just the one which called TlsAlloc/TlsFree).
            let reset=match (&r.implementation,&outcome){
                (crate::dispatch::InternalProvider::KernelTlsAlloc,Ok(ProviderReturn::U32(index))) if *index<64=>Some(*index),
                (crate::dispatch::InternalProvider::KernelTlsFree,Ok(ProviderReturn::U32(1))) if frame.arguments[0]<64=>Some(frame.arguments[0]),
                _=>None,
            };
            if let Some(index)=reset{
                self.crt.thread_tls.retain(|&(_,slot),_|slot!=index as usize);
                for base in self.main_teb.into_iter().chain(self.fibers.values().map(|f|f.teb)){
                    self.memory.write_u32(base+0xe10+index*4,0)?;
                }
            }
            self.mirror_tls_to_teb(teb)?;
        }
        if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
            eprintln!("NATIVE_API {:?} caller={:08x} args={:08x?} result={:?} last_error={}",r.implementation,frame.return_address,frame.arguments,outcome,self.crt.last_error);
        }
        #[cfg(feature="interactive")]
        if self.crt.ddraw.primary_copies!=primary_copies_before && !self.seh_search_active&&self.crt.modal_dialog.is_none(){
            if let Ok(ProviderReturn::U32(value))=&outcome{
                if let Some(deadline)=self.window.as_mut().and_then(|window|window.primary_copy_deadline()){
                    return Ok(NativeBoundaryResult::FramePace(*value,deadline));
                }
            }
        }
        let callback_provider=matches!(r.implementation,
            crate::dispatch::InternalProvider::UserSendMessageA | crate::dispatch::InternalProvider::UserDispatchMessageA | crate::dispatch::InternalProvider::DdrawEnumerateA | crate::dispatch::InternalProvider::UserCallWindowProcA | crate::dispatch::InternalProvider::UserCreateDialogParamA | crate::dispatch::InternalProvider::UserUpdateWindow | crate::dispatch::InternalProvider::UserMoveWindow);
        #[cfg(feature="d3d2-prototype")]
        let callback_provider=callback_provider || matches!(r.implementation,crate::dispatch::InternalProvider::D3d2Method);
        match outcome{
            Ok(ProviderReturn::U32(handle)) if r.implementation==crate::dispatch::InternalProvider::MsvfwICLocate && handle!=0=>Ok(NativeBoundaryResult::VfwOpen(handle)),
            Ok(ProviderReturn::VfwClose(handle))=>Ok(NativeBoundaryResult::VfwClose(handle)),
            Ok(ProviderReturn::VfwFrame(frame))=>Ok(NativeBoundaryResult::VfwFrame(frame)),
            Ok(ProviderReturn::U32(v)|ProviderReturn::GuestPointer(v))=>Ok(NativeBoundaryResult::Value(v)),
            Ok(ProviderReturn::Void)=>{
                if r.implementation==crate::dispatch::InternalProvider::KernelInitializeCriticalSection{
                    self.critical_sections.insert(frame.arguments[0],(0,0));
                }
                Ok(NativeBoundaryResult::Value(0))
            },
            Ok(ProviderReturn::Thread(action))=>{
                use crate::dispatch::ThreadAction;
                match action{
                    ThreadAction::Create{stack_size,entry,parameter,suspended,id_out}=>{
                        if !self.cooperative_threads{return Err("native worker execution is opt-in (RECOIL_NATIVE_COOPERATIVE_THREADS)".into());}
                        if !self.memory.is_executable(entry){return Err("native worker entry not executable".into());}
                        let size=stack_size.max(1024*1024).checked_add(4095).ok_or("worker stack overflow")? & !4095;
                        if size>16*1024*1024{return Err("native worker stack exceeds 16 MiB".into());}
                        let id=self.next_thread_id;
                        self.next_thread_id=id.checked_add(1).ok_or("native thread ID overflow")?;
                        let handle=self.next_object_handle()?;
                        if id_out!=0{self.memory.write_u32(id_out,id)?;}
                        self.threads.insert(id,NativeThread{entry,parameter,stack_size:size,
                            state:if suspended{NativeThreadState::Suspended}else{NativeThreadState::Ready}});
                        self.crt.thread_handles.insert(handle,id);
                        return Ok(NativeBoundaryResult::Value(handle));
                    }
                    ThreadAction::Resume(handle)=>{
                        let Some(thread)=self.crt.thread_handles.get(&handle).and_then(|id|self.threads.get_mut(id))else{
                            return Err("invalid native thread handle".into());
                        };
                        let was_suspended=matches!(thread.state,NativeThreadState::Suspended);
                        if was_suspended{thread.state=NativeThreadState::Ready;}
                        return Ok(NativeBoundaryResult::Value(u32::from(was_suspended)));
                    }
                    ThreadAction::Exit(code)=>{
                        if self.crt.thread_id==1{return Err("native main ExitThread unsupported".into());}
                        return Ok(NativeBoundaryResult::ThreadExit(code));
                    }
                    ThreadAction::Sleep(ms)=>{
                        if ms==u32::MAX{return Err("native infinite Sleep requires a host event source".into());}
                        if self.cooperative_threads && self.active_selector.is_some(){
                            return Ok(NativeBoundaryResult::Sleep(ms));
                        }
                        if ms==0{std::thread::yield_now();}
                        else{std::thread::sleep(std::time::Duration::from_millis(ms.into()));}
                    }
                    ThreadAction::EnterCriticalSection(p)=>{
                        let (owner,depth)=*self.critical_sections.get(&p).ok_or("uninitialized critical section")?;
                        if depth!=0 && owner!=self.crt.thread_id{
                            return Ok(NativeBoundaryResult::Acquire(p));
                        }
                        self.acquire_critical(p)?;
                    }
                    ThreadAction::LeaveCriticalSection(p)=>{
                        let (owner,depth)=*self.critical_sections.get(&p).ok_or("uninitialized critical section")?;
                        if owner!=self.crt.thread_id{return Err("critical section leave by non-owner".into());}
                        let next=depth.checked_sub(1).ok_or("unowned critical section")?;
                        self.memory.write_u32(p+4,next.wrapping_sub(1))?;
                        self.memory.write_u32(p+8,next)?;
                        self.memory.write_u32(p+12,if next==0{0}else{owner})?;
                        self.critical_sections.insert(p,(if next==0{0}else{owner},next));
                    }
                    ThreadAction::DeleteCriticalSection(p)=>{
                        if self.critical_sections.get(&p)!=Some(&(0,0)){return Err("invalid critical section deletion".into());}
                        self.memory.write_bytes(p,&[0;24])?;
                        self.critical_sections.remove(&p);
                    }
                    _=>return Err("native thread action unsupported".into()),
                }
                Ok(NativeBoundaryResult::Value(0))
            },
            Ok(ProviderReturn::GuestCallSequence{mut calls,final_eax:Some(hwnd)}) if r.implementation==crate::dispatch::InternalProvider::UserCreateDialogParamA&&calls.len()==1=>Ok(NativeBoundaryResult::DialogInit(calls.remove(0),hwnd)),
            Ok(ProviderReturn::GuestCallSequence{calls,final_eax}) if callback_provider=>Ok(NativeBoundaryResult::Calls(calls,final_eax)),
            Ok(ProviderReturn::VfwDriverCall(call))=>Ok(NativeBoundaryResult::Vfw(call)),
            Ok(ProviderReturn::WindowCreation(window))=>Ok(NativeBoundaryResult::Window(window)),
            Ok(_)=>Err("native callback or thread action unsupported".into()),
            Err(crate::dispatch::DispatchError::GuestProcessExit{exit_code})=>Ok(NativeBoundaryResult::Exit(exit_code)),
            Err(e)=>Err(format!("native provider error: {e:?}")),
        }
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_move_window_routes_synchronous_modal_repaint(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let base=d.memory.allocate(4096).unwrap();
    d.memory.write_u32(base+0x3c,0x80).unwrap();
    d.memory.write_bytes(base+0x98,&0x10bu16.to_le_bytes()).unwrap();
    d.memory.write_u32(base+0x98+112,0x200).unwrap();
    let root=base+0x200;
    for (offset,id,next) in [(0,5,0x80000020),(0x20,101,0x80000040),(0x40,0,0x60)]{
        d.memory.write_bytes(root+offset+14,&1u16.to_le_bytes()).unwrap();
        d.memory.write_u32(root+offset+16,id).unwrap();
        d.memory.write_u32(root+offset+20,next).unwrap();
    }
    let mut template=Vec::new();
    for v in [0x90c80000u32,0]{template.extend(v.to_le_bytes());}
    for v in [0u16,0,0,80,40,0,0,0]{template.extend(v.to_le_bytes());}
    d.memory.write_u32(root+0x60,0x300).unwrap();
    d.memory.write_u32(root+0x64,template.len() as u32).unwrap();
    d.memory.write_bytes(base+0x300,&template).unwrap();
    let proc=d.memory.map_thunks(&[0x31,0xc0,0xc2,0x10,0]).unwrap();
    let init=begin_modal_dialog(&mut d.crt,&d.memory,&[base,101,0,proc,0]).unwrap();
    let hwnd=init.arguments[0];
    d.bind(1,ImportIdentity::new("user32.dll",ImportSymbol::Name("MoveWindow".into())),1).unwrap();
    let frame=d.memory.allocate(28).unwrap();
    for (i,v) in [1,hwnd,10,20,30,40,1].into_iter().enumerate(){
        d.memory.write_u32(frame+i as u32*4,v).unwrap();
    }
    let NativeBoundaryResult::Calls(calls,Some(1))=d.invoke_boundary(1,frame,0).unwrap()else{
        panic!("MoveWindow lost the modal repaint callback at the native boundary");
    };
    assert_eq!(calls.len(),1);
    assert_eq!(calls[0].target,proc);
    assert_eq!(calls[0].arguments,vec![hwnd,0xf,0,0]);
    d.memory.write_u32(frame+24,0).unwrap();
    assert!(matches!(d.invoke_boundary(1,frame,0).unwrap(),NativeBoundaryResult::Value(1)));
    finish_modal_dialog(&mut d.crt);
}
