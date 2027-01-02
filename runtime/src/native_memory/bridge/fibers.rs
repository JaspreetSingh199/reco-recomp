    // Stackful, single-host-thread cooperative fibers. An ordinary i386 C ABI
    // call saves the nonvolatile integer registers; the suspended guest and host
    // frames remain on that fiber's own stack. Preserve x87/SSE state as well.
    // No Rust borrow of NativeDispatch may span this transfer.
    std::arch::global_asm!(
        ".text",
        ".globl recoil_native_fiber_switch",
        ".type recoil_native_fiber_switch,@function",
        "recoil_native_fiber_switch:",
        "mov eax, [esp+4]",
        "mov edx, [esp+8]",
        "push ebp",
        "push ebx",
        "push esi",
        "push edi",
        "mov [eax+512], esp",
        "fxsave [eax]",
        "fxrstor [edx]",
        "mov esp, [edx+512]",
        "pop edi",
        "pop esi",
        "pop ebx",
        "pop ebp",
        "ret",
        ".size recoil_native_fiber_switch, .-recoil_native_fiber_switch",
    );
    unsafe extern "C" {
        fn recoil_native_fiber_switch(from:*mut NativeFiberContext,to:*const NativeFiberContext);
    }
    fn init_fiber(d:&mut NativeDispatch,id:u32)->Result<(),String>{
        if d.fibers.contains_key(&id){return Ok(());}
        let thread=d.threads[&id];
        let main=d.main_teb.ok_or("native worker requires active main TEB")?;
        let peb=d.memory.read_u32(main+0x30)?;
        let stack=d.memory.allocate(thread.stack_size)?;
        // i386 Linux has very few TLS descriptors. All fibers share the main
        // guest FS selector, rebased to their own TEB at each context switch.
        let teb=super::teb::allocate(&mut d.memory,stack,thread.stack_size)?;
        d.memory.write_u32(teb+0x30,peb)?;
        d.memory.write_u32(teb+0x20,1)?;
        d.memory.write_u32(teb+0x24,id)?;
        let top=stack+thread.stack_size;
        let mut fiber=Box::new(NativeFiber{context:NativeFiberContext::new(),stack,teb});
        // Four saved registers, return address to trampoline, and a dummy
        // return address. On entry ESP is 12 mod 16, as required by i386 SysV.
        fiber.context.esp=top-24;
        d.memory.write_bytes(top-24,&[0;24])?;
        d.memory.write_u32(top-8,worker_entry as *const () as u32)?;
        d.fibers.insert(id,fiber);
        Ok(())
    }
    fn select_thread(d:&mut NativeDispatch,id:u32)->Result<(),String>{
        let old=d.active_teb.ok_or("native scheduler requires active TEB")?;
        let base=if id==1{d.main_teb.ok_or("missing main TEB")?}
            else{d.fibers.get(&id).ok_or("missing fiber TEB")?.teb};
        // A pending unwind is owned by one callback stack; do not carry it
        // into another fiber's stack via a cooperative TEB switch.
        if old!=base&&callback_has_pending(d as *const NativeDispatch as usize,Some(old)){
            return Err("pending native unwind across TEB stack switch unsupported".into());
        }
        d.mirror_tls_from_teb(old)?;
        let selector=d.active_selector.ok_or("native scheduler requires FS selector")?;
        super::teb::rebase(selector,base)?;
        d.active_teb=Some(base);
        d.crt.thread_id=id;
        d.crt.last_error=d.memory.read_u32(base+0x34)?;
        Ok(())
    }
    unsafe fn suspend_worker(p:*mut NativeDispatch,state:NativeThreadState)->Result<(),String>{
        let (from,to)={
            let d=unsafe{&mut *p};
            let id=d.crt.thread_id;
            if id==1 || d.main_context.is_null(){return Err("native worker has no scheduler".into());}
            if d.seh_search_active{return Err("yield during native SEH search unsupported".into());}
            d.threads.get_mut(&id).ok_or("missing native thread")?.state=state;
            if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
                eprintln!("NATIVE_THREAD_YIELD id={id} state={state:?}");
            }
            let to=d.main_context;
            select_thread(d,1)?;
            let from=std::ptr::addr_of_mut!(d.fibers.get_mut(&id).ok_or("missing native fiber")?.context);
            (from,to)
        };
        unsafe{recoil_native_fiber_switch(from,to);}
        Ok(())
    }
    unsafe fn finish_worker(p:*mut NativeDispatch,code:u32)->!{
        let id=unsafe{(*p).crt.thread_id};
        if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
            eprintln!("NATIVE_THREAD_EXIT id={id} code={code:#010x}");
        }
        let result=unsafe{suspend_worker(p,NativeThreadState::Finished(code))};
        eprintln!("NATIVE_THREAD_EXIT_TRANSFER_FAILED id={id} result={result:?}");
        std::process::abort()
    }
    extern "C" fn worker_entry()->!{
        ACTIVE.with(|active|{
            let p=active.get();
            if p.is_null(){std::process::abort();}
            let (entry,parameter)=unsafe{
                let d=&*p;
                let thread=d.threads[&d.crt.thread_id];
                (thread.entry,thread.parameter)
            };
            let f:extern "stdcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
            let code=f(parameter);
            unsafe{finish_worker(p,code)}
        })
    }
    unsafe fn run_one(p:*mut NativeDispatch)->Result<bool,String>{
        let mut main=NativeFiberContext::new();
        let (id,to)={
            let d=unsafe{&mut *p};
            if d.crt.thread_id!=1 || !d.main_context.is_null(){return Err("nested native scheduler".into());}
            let now=std::time::Instant::now();
            let ready=|t:&NativeThread|match t.state{
                NativeThreadState::Ready=>true,
                NativeThreadState::Waiting(wait)=>wait.ready(d,now),
                _=>false,
            };
            // Round-robin by guest ID; sleeping/suspended workers are skipped.
            let id=d.threads.range((std::ops::Bound::Excluded(d.last_worker),std::ops::Bound::Unbounded))
                .chain(d.threads.range(..=d.last_worker)).find(|(_,t)|ready(t)).map(|(&id,_)|id);
            let Some(id)=id else{return Ok(false);};
            let first=!d.fibers.contains_key(&id);
            init_fiber(d,id)?;
            select_thread(d,id)?;
            d.last_worker=id;
            d.threads.get_mut(&id).unwrap().state=NativeThreadState::Running;
            d.main_context=std::ptr::addr_of_mut!(main);
            let to=std::ptr::addr_of!(d.fibers[&id].context);
            if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
                if first{eprintln!("NATIVE_THREAD_START id={id} teb={:08x}",d.active_teb.unwrap());}
                else{eprintln!("NATIVE_THREAD_RESUME id={id}");}
            }
            (id,to)
        };
        unsafe{recoil_native_fiber_switch(std::ptr::addr_of_mut!(main),to);}
        let d=unsafe{&mut *p};
        d.main_context=std::ptr::null_mut();
        if d.crt.thread_id!=1{return Err("native worker returned without restoring main thread".into());}
        if matches!(d.threads[&id].state,NativeThreadState::Finished(_)){
            // Completed fiber will never be resumed. Do not unmap the active stack.
            let fiber=d.fibers.remove(&id).ok_or("missing completed native fiber")?;
            d.crt.thread_tls.retain(|&(owner,_),_|owner!=id);
            d.memory.free(fiber.teb)?;
            d.memory.free(fiber.stack)?;
        }
        Ok(true)
    }
    unsafe fn wait(p:*mut NativeDispatch,condition:NativeWait,force_slice:bool)->Result<(),String>{
        {
            let d=unsafe{&*p};
            if d.seh_search_active{return Err("wait during native SEH search unsupported".into());}
            if let NativeWait::Join(id,_)=condition{
                if id==d.crt.thread_id{return Err("native thread cannot join itself".into());}
            }
            if d.crt.thread_id!=1{
                if !force_slice && condition.ready(d,std::time::Instant::now()){return Ok(());}
                return unsafe{suspend_worker(p,NativeThreadState::Waiting(condition))};
            }
        }
        let mut force=force_slice;
        loop{
            if !force && condition.ready(unsafe{&*p},std::time::Instant::now()){return Ok(());}
            force=false;
            if unsafe{run_one(p)}?{continue;}
            let d=unsafe{&mut *p};
            if condition.ready(d,std::time::Instant::now()){return Ok(());}
            #[cfg(feature="interactive")]
            if !NativeDispatch::service_window(&mut d.window,&mut d.crt,&d.memory,&mut d.next_window_pump)?{
                std::process::exit(0);
            }
            #[cfg(feature="interactive")]
            let host_events=d.window.is_some();
            #[cfg(not(feature="interactive"))]
            let host_events=false;
            let pending=d.threads.values().any(|t|matches!(t.state,NativeThreadState::Waiting(w) if w.timer() || (host_events && matches!(w,NativeWait::Message))));
            if !(condition.timer() || pending || (host_events && matches!(condition,NativeWait::Message))){
                return Err("native scheduler deadlock: no runnable worker or pending timer/event source".into());
            }
            #[cfg(feature="d3d2-gpu-test")]
            let _idle=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::NativeIdle);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
