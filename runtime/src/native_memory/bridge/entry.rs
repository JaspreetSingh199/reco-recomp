    extern "C" fn callback(id:u32,frame:u32,ecx:u32)->u32{callback_impl(id,frame,ecx,None)}
    extern "C" fn exception_callback(id:u32,frame:u32,ecx:u32,saved:u32)->u32{callback_impl(id,frame,ecx,Some(saved))}
    fn callback_impl(id:u32,frame:u32,ecx:u32,capture:Option<u32>)->u32{
        let result=std::panic::catch_unwind(||ACTIVE.with(|active|{
            let p=active.replace(std::ptr::null_mut());
            if p.is_null(){return Err(BridgeError::Message("inactive or reentrant native dispatcher".to_string()));}
            let result=unsafe{
                let d=&mut *p;
                let saved=if let Some(ptr)=capture{
                    let bytes=d.memory.read_bytes(ptr,36)?;
                    let mut words=[0u32;9];
                    for (i,chunk) in bytes.chunks_exact(4).enumerate(){words[i]=u32::from_le_bytes(chunk.try_into().unwrap());}
                    Some(words)
                }else{None};
                #[cfg(feature="d3d2-gpu-test")]
                let _provider=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::NativeProvider);
                #[cfg(feature="d3d2-gpu-test")]
                let started=crate::hw_profile::start();
                let p1=p1_timing::P1Timing::begin(d,id);
                let result=d.invoke_boundary_captured(id,frame,ecx,saved);
                if let Some(sample)=p1{sample.finish(d,&result);}
                #[cfg(feature="d3d2-gpu-test")]
                crate::hw_profile::provider_done(id,started,||d.bindings.get(&id).map(|i|format!("{}!{:?}",i.module,i.symbol)).unwrap_or_else(||"unknown".into()));
                result
            };
            active.set(p);
            let settle_pending=|pending:PendingNativeUnwind|->BridgeResult<u32>{
                let resume_ip=match unsafe{(&*p).memory.read_u32(frame)}{
                    Ok(value)=>value,
                    Err(error)=>{
                        eprintln!("NATIVE_BRIDGE_SETTLE_ERROR frame={frame:08x} error={error}");
                        return Err(BridgeError::Message(format!("cannot read unwind continuation: {error}")));
                    }
                };
                unsafe{settle_propagated_unwind(p,pending,resume_ip)}.map_err(BridgeError::Message)
            };
            let outcome:BridgeResult<u32>=(||{
                #[cfg(feature="interactive")]
                if matches!(&result,Ok(NativeBoundaryResult::Value(0))){
                    unsafe{maybe_frontend_load(p,id,frame)}?;
                    unsafe{maybe_frontend_launch(p,id,frame)}?;
                }
                match result?{
                    NativeBoundaryResult::Value(value)=>Ok(value),
                    #[cfg(feature="interactive")]
                    NativeBoundaryResult::FramePace(value,deadline)=>{
                        let sample=p1_timing::p1_pace_start(deadline);
                        unsafe{wait(p,NativeWait::Sleep(deadline),false)}?;
                        p1_timing::p1_pace_finish(sample);
                        Ok(value)
                    }
                    NativeBoundaryResult::Calls(calls,final_eax)=>{
                        let mut value=0;
                        for call in &calls{value=unsafe{call_guest(p,call)}?;}
                        Ok(final_eax.unwrap_or(value))
                    }
                    NativeBoundaryResult::OwnerItemMessage(args)=>unsafe{owner_item_message(p,args)},
                    NativeBoundaryResult::DestroyOwnerWindow(hwnd)=>unsafe{destroy_owner_window(p,hwnd)},
                    NativeBoundaryResult::DialogInit(call,hwnd)=>{
                        let initialized:BridgeResult<bool>=(||{
                            if !unsafe{initialize_owner_items(p,hwnd,call.target)}?{return Ok(false);}
                            unsafe{call_guest(p,&call)}?;
                            Ok(true)
                        })();
                        match initialized{
                            Ok(true)=>{},
                            other=>{
                                crate::dispatch::destroy_dialog_subtree(unsafe{&mut (*p).crt},hwnd);
                                return other.map(|_|0);
                            }
                        }
                        Ok(if unsafe{(&*p).crt.window_proc.contains_key(&hwnd)}{hwnd}else{0})
                    }
                    #[cfg(feature="interactive")]
                    NativeBoundaryResult::Modal(call)=>unsafe{run_modal(p,call)},
                    NativeBoundaryResult::Vfw(call)=>unsafe{finish_vfw(p,call)},
                    NativeBoundaryResult::VfwOpen(handle)=>unsafe{open_vfw(p,handle)},
                    NativeBoundaryResult::VfwClose(handle)=>unsafe{close_vfw(p,handle)},
                    NativeBoundaryResult::VfwFrame(frame)=>unsafe{frame_vfw(p,frame)},
                    NativeBoundaryResult::Window(window)=>unsafe{finish_window(p,window)},
                    NativeBoundaryResult::Exception{record,context,chain}=>{
                        let capture=capture.ok_or("native exception lacks register capture")?;
                        let next=unsafe{search_exception(p,record,context.clone(),chain)}?;
                        publish_seh_resume(unsafe{&mut (*p).memory},capture,frame,&context,&next)?;
                        Ok(0)
                    },
                    NativeBoundaryResult::Unwind(pending)=>{
                        let capture=capture.ok_or("native unwind lacks register capture")?;
                        unsafe{settle_captured_unwind(p,pending,capture,frame)}.map_err(BridgeError::Message)
                    },
                    NativeBoundaryResult::Sleep(ms)=>{
                        unsafe{wait(p,NativeWait::Sleep(std::time::Instant::now()+std::time::Duration::from_millis(ms.into())),true)}?;
                        Ok(0)
                    }
                    NativeBoundaryResult::Join(id,ms)=>{
                        let deadline=(ms!=u32::MAX).then(||std::time::Instant::now()+std::time::Duration::from_millis(ms.into()));
                        unsafe{wait(p,NativeWait::Join(id,deadline),false)}?;
                        Ok(if matches!(unsafe{(&*p).threads[&id].state},NativeThreadState::Finished(_)){0}else{258})
                    }
                    NativeBoundaryResult::Acquire(ptr)=>{
                        unsafe{wait(p,NativeWait::Critical(ptr),false)}?;
                        unsafe{(&mut *p).acquire_critical(ptr)}?;
                        Ok(0)
                    }
                    NativeBoundaryResult::ThreadExit(code)=>unsafe{finish_worker(p,code)},
                    NativeBoundaryResult::WaitMessage=>{
                        unsafe{wait(p,NativeWait::Message,false)}?;
                        Ok(1)
                    },
                    NativeBoundaryResult::WaitEvents(handles,all,ms)=>{
                        let deadline=(ms!=u32::MAX).then(||std::time::Instant::now()+std::time::Duration::from_millis(ms.into()));
                        loop{
                            let value=unsafe{(&mut *p).poll_events(&handles,all)}?;
                            if value!=258 || deadline.is_some_and(|end|std::time::Instant::now()>=end){break Ok(value);}
                            // The handle list is snapshotted on entry. A blocked
                            // event waiter yields rather than putting all fibers to sleep.
                            let next=std::time::Instant::now()+std::time::Duration::from_millis(2);
                            unsafe{wait(p,NativeWait::Sleep(deadline.map_or(next,|end|end.min(next))),true)}?;
                        }
                    },
                    NativeBoundaryResult::Exit(code)=>{
                        eprintln!("NATIVE_GAME_PROCESS_EXIT code={code}");
                        std::process::exit(code as i32);
                    }
                }
            })();
            match outcome {
                Ok(value)=>Ok(value),
                Err(BridgeError::Unwind(pending))=>settle_pending(pending),
                Err(error)=>Err(error),
            }
        }));
        match result {
            Ok(Ok(v))=>v,
            Ok(Err(BridgeError::Message(e)))=>{eprintln!("NATIVE_BRIDGE_ERROR id={id} frame={frame:08x} ecx={ecx:08x} error={e}");std::process::abort()},
            Ok(Err(BridgeError::Unwind(pending)))=>{eprintln!("NATIVE_BRIDGE_ERROR id={id} frame={frame:08x} ecx={ecx:08x} error=unsettled pending native unwind target={:08x}",pending.request.target);std::process::abort()},
            Err(_)=>{eprintln!("NATIVE_BRIDGE_PANIC id={id} frame={frame:08x} ecx={ecx:08x}");std::process::abort()},
        }
    }
    pub(crate) fn address()->u32{callback as *const () as u32}
    pub(crate) fn exception_address()->u32{exception_callback as *const () as u32}
    pub(crate) unsafe fn run_with_teb(d:&mut NativeDispatch,entry:u32,stack_top:u32,teb:&super::teb::Teb)->Result<u32,String>{
        if entry==0 || stack_top%16!=0 || stack_top<4096{return Err("invalid native entry or stack".into());}
        ACTIVE.with(|active|{
            if !active.get().is_null(){return Err("native dispatcher already active".into());}
            d.active_teb=Some(teb.base);
            d.main_teb=Some(teb.base);
            d.active_selector=Some(teb.selector());
            d.memory.write_u32(teb.base+0x20,1)?;
            d.memory.write_u32(teb.base+0x24,1)?;
            active.set(d as *mut _);
            let result:u32;
            unsafe{std::arch::asm!(
                "push fs",
                "push ebx",
                "mov ebx, esp",
                "mov fs, cx",
                "mov esp, edx",
                "call eax",
                "mov esp, ebx",
                "pop ebx",
                "pop fs",
                inlateout("eax") entry=>result,
                inlateout("edx") stack_top=>_,
                inlateout("ecx") teb.selector() as u32=>_,
                clobber_abi("C"),
            );}
            active.set(std::ptr::null_mut());
            d.active_teb=None;
            d.active_selector=None;
            d.main_teb=None;
            Ok(result)
        })
    }
    // Only trusted, synchronous guest code; no other threads or reentry.
    pub(crate) unsafe fn run(d:&mut NativeDispatch,entry:u32,stack_top:u32)->Result<u32,String>{
        if entry==0 || stack_top%16!=0 || stack_top<4096{return Err("invalid native entry or stack".into());}
        ACTIVE.with(|active|{
            if !active.get().is_null(){return Err("native dispatcher already active".into());}
            active.set(d as *mut _);
            let result:u32;
            unsafe{std::arch::asm!(
                "push ebx",
                "mov ebx, esp",
                "mov esp, edx",
                "call eax",
                "mov esp, ebx",
                "pop ebx",
                inlateout("eax") entry=>result,
                inlateout("edx") stack_top=>_,
                lateout("ecx") _,
                clobber_abi("C"),
            );}
            active.set(std::ptr::null_mut());
            Ok(result)
        })
    }
