    fn finish_seh_cleanup<T,U>(result:Result<T,String>,cleanup:Result<U,String>)->Result<T,String>{
        match (result,cleanup){
            (Ok(value),Ok(_))=>Ok(value),
            (Err(error),Ok(_))=>Err(error),
            (Ok(_),Err(error))=>Err(error),
            (Err(error),Err(cleanup))=>Err(format!("{error}; SEH scratch cleanup failed: {cleanup}")),
        }
    }
    #[cfg(test)]
    #[test]
    fn native_seh_cleanup_preserves_both_failures(){
        assert_eq!(finish_seh_cleanup(Ok(42),Ok(())),Ok(42));
        assert_eq!(finish_seh_cleanup::<u32,()>(Err("handler".into()),Ok(())),Err("handler".into()));
        assert_eq!(finish_seh_cleanup(Ok(42),Err::<(),String>("free".into())),Err("free".into()));
        assert_eq!(finish_seh_cleanup::<u32,()>(Err("handler".into()),Err("free".into())),
            Err("handler; SEH scratch cleanup failed: free".into()));
    }
    // x86 registration handlers are cdecl, not the stdcall window callback ABI.
    // Only a continuable exception with an unmodified context can return here.
    // ContinueExecution can modify integer/control state without a nonlocal
    // host transfer, provided the original guest ESP and segments remain
    // unchanged. All Rust frames return normally to the captured thunk.
    const SEH_RESUME_WORDS:[(usize,usize);8]=[(156,0),(160,1),(180,2),
        (164,4),(168,5),(172,6),(176,7),(192,8)];
    fn seh_word(context:&[u8],offset:usize)->u32{
        u32::from_le_bytes(context[offset..offset+4].try_into().unwrap())
    }
    fn validate_seh_resume(memory:&LiveMemory,original:&[u8],next:&[u8])->Result<(),String>{
        if original.len()!=716||next.len()!=716{return Err("invalid native resume context".into());}
        for (index,(&before,&after)) in original.iter().zip(next).enumerate(){
            if before!=after&&!(184..188).contains(&index)&&
                !SEH_RESUME_WORDS.iter().any(|&(offset,_)|(offset..offset+4).contains(&index)){
                return Err("native resume changes unsupported context state".into());
            }
        }
        // Only ordinary arithmetic status flags may be edited. In particular
        // no trap, direction, IOPL or interrupt changes across the boundary.
        if (seh_word(original,192)^seh_word(next,192))&!0x8d5!=0{
            return Err("native resume changes unsupported EFLAGS".into());
        }
        let ip=seh_word(next,184);
        if ip!=seh_word(original,184)&&!memory.is_executable(ip){
            return Err("native resume target not executable".into());
        }
        Ok(())
    }
    fn publish_seh_resume(memory:&mut LiveMemory,capture:u32,frame:u32,
        original:&[u8],next:&[u8])->Result<(),String>{
        validate_seh_resume(memory,original,next)?;
        if capture.checked_add(36)!=Some(frame)||frame.checked_add(20)!=Some(seh_word(original,196)){
            return Err("native resume thunk frame mismatch".into());
        }
        let mut bytes=memory.read_bytes(capture,40)?;
        if SEH_RESUME_WORDS.iter().any(|&(offset,index)|seh_word(&bytes,index*4)!=seh_word(original,offset))||
            seh_word(&bytes,36)!=seh_word(original,184){
            return Err("native resume saved frame changed".into());
        }
        for (offset,index) in SEH_RESUME_WORDS{
            bytes[index*4..index*4+4].copy_from_slice(&next[offset..offset+4]);
        }
        bytes[36..40].copy_from_slice(&next[184..188]);
        // POPAD ignores its saved ESP slot; preserve it exactly. The thunk's
        // RET 16 consumes the original call frame with the new return EIP.
        memory.write_bytes(capture,&bytes)
    }
    unsafe fn search_exception(p:*mut NativeDispatch,record:[u32;20],context:Vec<u8>,chain:Vec<(u32,u32)>)->Result<Vec<u8>,String>{
        if context.len()!=716||record[4]>15{return Err("invalid native exception record/context".into());}
        let (scratch,teb)={
            let d=unsafe{&mut *p};
            if d.seh_search_active{return Err("nested native SEH search unsupported".into());}
            if d.active_teb.map(|t|d.seh_chain(t)).transpose()?.unwrap_or_default()!=chain{
                return Err("native SEH search registration snapshot changed".into());
            }
            // Use one owned allocation; failure cannot strand partial
            // scratch mappings or leave the search flag permanently set.
            let scratch=d.memory.allocate(80+716+4)?;
            (scratch,d.active_teb)
        };
        let result=(||{
            let record_ptr=scratch;
            let context_ptr=scratch+80;
            let dispatcher_ptr=context_ptr+716;
            {
                let d=unsafe{&mut *p};
                let raw:Vec<u8>=record.into_iter().flat_map(u32::to_le_bytes).collect();
                d.memory.write_bytes(record_ptr,&raw)?;
                d.memory.write_bytes(context_ptr,&context)?;
                d.seh_search_active=true;
            }
            for &(frame,handler) in &chain{
                {
                    let d=unsafe{&mut *p};
                    if !d.memory.is_executable(handler){return Err("native SEH handler is not executable".into());}
                    d.memory.write_u32(dispatcher_ptr,0)?;
                }
                let disposition=unsafe{call_seh_handler(p,handler,[record_ptr,frame,context_ptr,dispatcher_ptr])};
                // The restricted search can return only through the same
                // registration chain and TEB. Never resume a stale context.
                {
                    let d=unsafe{&*p};
                    if d.active_teb!=teb||teb.map(|t|d.seh_chain(t)).transpose()?.unwrap_or_default()!=chain{
                        return Err("native SEH handler changed registration chain".into());
                    }
                }
                eprintln!("NATIVE_SEH_DISPOSITION handler={handler:08x} frame={frame:08x} disposition={disposition}");
                match disposition{
                    0=>{
                        let d=unsafe{&*p};
                        if (record[1]|d.memory.read_u32(record_ptr+4)?)&1!=0{return Err("noncontinuable exception cannot resume".into());}
                        let next=d.memory.read_bytes(context_ptr,context.len())?;
                        validate_seh_resume(&d.memory,&context,&next)?;
                        return Ok(next);
                    }
                    1=>{},
                    _=>return Err("native nested/collided unwind not implemented".into()),
                }
            }
            Err("native exception unhandled".into())
        })();
        let d=unsafe{&mut *p};
        d.seh_search_active=false;
        let cleanup=d.memory.free(scratch);
        finish_seh_cleanup(result,cleanup)
    }
    // Targeted x86 unwind with the caller's original stack/context preserved.
    // The registration at target remains installed; only completed frames are
    // unlinked, and nested/collided unwind or unexpected context is fail-closed.
    // Keep all checked preconditions and the actual consumption in one path,
    // so regression fixtures exercise the same boundary used by the thunk.
    unsafe fn complete_pending_unwind(p:*mut NativeDispatch,pending:PendingNativeUnwind)->Result<u32,String>{
        let teb={
            let d=unsafe{&*p};
            let teb=pending.validate_owner(d.active_teb)?;
            let top=d.memory.read_u32(teb.checked_add(4).ok_or("TEB overflow")?)?;
            let low=d.memory.read_u32(teb.checked_add(8).ok_or("TEB overflow")?)?;
            pending.validate_stack(low,top)?;
            pending.validate_target_ip(&d.memory)?;
            let current=d.seh_unwind_prefix(teb,pending.request.target)?;
            pending.validate_registrations(low,top,&current)?;
            teb
        };
        let PendingNativeUnwind{request,context,chain}=pending;
        unsafe{unwind_exception(p,teb,request.target,request.record_ptr,context,chain,request.value)}
    }
    unsafe fn unwind_exception(p:*mut NativeDispatch,teb:u32,target:u32,record_ptr:u32,context:Vec<u8>,chain:Vec<(u32,u32)>,value:u32)->Result<u32,String>{
        if context.len()!=716{return Err("invalid native unwind context".into());}
        eprintln!("NATIVE_SEH_UNWIND target={target:08x} teb={teb:08x} eip={:08x} esp={:08x} frames={}", u32::from_le_bytes(context[184..188].try_into().unwrap()), u32::from_le_bytes(context[196..200].try_into().unwrap()), chain.len());
        let (scratch,target_registration)={
            let d=unsafe{&mut *p};
            if d.seh_search_active||d.active_teb!=Some(teb){return Err("native unwind no longer active".into());}
            if d.seh_unwind_prefix(teb,target)?!=chain{return Err("native unwind registration snapshot changed".into());}
            let target_registration=d.memory.read_bytes(target,8)?;
            (d.memory.allocate(80+716+4)?,target_registration)
        };
        let result=(||{
            let r=if record_ptr==0{scratch}else{record_ptr};
            let c=scratch+80;
            let dc=c+716;
            {
                let d=unsafe{&mut *p};
                if record_ptr==0{
                    let mut record=[0u8;80];
                    record[..4].copy_from_slice(&0xc0000027u32.to_le_bytes()); // STATUS_UNWIND
                    record[12..16].copy_from_slice(&context[184..188]);
                    d.memory.write_bytes(r,&record)?;
                }else{
                    d.memory.read_bytes(r,80)?;
                }
                let flags=d.memory.read_u32(r+4)?;
                if flags&!1!=0||d.memory.read_u32(r+16)? > 15{return Err("unsupported unwind exception record".into());}
                d.memory.write_u32(r+4,flags|2)?; // EXCEPTION_UNWINDING
                d.memory.write_bytes(c,&context)?;
                d.seh_search_active=true;
            }
            for (i,&(frame,handler)) in chain.iter().enumerate(){
                let next=chain.get(i+1).map_or(target,|&(f,_)|f);
                {
                    let d=unsafe{&mut *p};
                    if d.memory.read_u32(teb)?!=frame||d.memory.read_u32(frame)?!=next||
                        d.memory.read_u32(frame+4)?!=handler||!d.memory.is_executable(handler){
                        return Err("SEH chain changed during unwind".into());
                    }
                    d.memory.write_u32(dc,0)?;
                }
                eprintln!("NATIVE_SEH_UNWIND_HANDLER frame={frame:08x} handler={handler:08x} next={next:08x}");
                let disposition=unsafe{call_seh_handler(p,handler,[r,frame,c,dc])};
                eprintln!("NATIVE_SEH_UNWIND_DISPOSITION frame={frame:08x} handler={handler:08x} disposition={disposition}");
                let d=unsafe{&mut *p};
                if disposition!=1||d.active_teb!=Some(teb)||d.memory.read_u32(teb)?!=frame||
                    d.memory.read_u32(frame)?!=next||d.memory.read_u32(frame+4)?!=handler||d.memory.read_bytes(c,context.len())?!=context{
                    return Err("native collided/nested or modified-context unwind unsupported".into());
                }
                if d.memory.read_bytes(target,8)?!=target_registration{
                    return Err("native unwind target registration changed".into());
                }
                d.memory.write_u32(teb,next)?;
            }
            let d=unsafe{&*p};
            if d.active_teb!=Some(teb)||d.memory.read_u32(teb)?!=target{
                return Err("native unwind target not reached".into());
            }
            Ok(value)
        })();
        let d=unsafe{&mut *p};
        d.seh_search_active=false;
        let cleanup=d.memory.free(scratch);
        finish_seh_cleanup(result,cleanup)
    }
    #[cfg(test)]
    #[test]
    fn native_seh_search_releases_scratch_and_resets_state_on_all_return_paths(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        // cdecl handlers record the exception scratch pointer, then return
        // ContinueExecution / ContinueSearch.
        let capture=stack+16;
        let mut handler_code=vec![0x8b,0x44,0x24,4,0xa3];
        handler_code.extend(capture.to_le_bytes());
        let mut resume_code=handler_code.clone();
        resume_code.extend([0x31,0xc0,0xc3]);
        handler_code.extend([0xb8,1,0,0,0,0xc3]);
        let resume=d.memory.map_thunks(&resume_code).unwrap();
        let search=d.memory.map_thunks(&handler_code).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        let p=&mut d as *mut NativeDispatch;
        for (handler,success) in [(resume,true),(search,false)]{
            d.memory.write_u32(stack+4,handler).unwrap();
            let chain=d.seh_chain(teb).unwrap();
            assert_eq!(unsafe{search_exception(p,[0;20],vec![0;716],chain)}.is_ok(),success);
            assert!(!d.seh_search_active);
            assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
            let scratch=d.memory.read_u32(capture).unwrap();
            assert_ne!(scratch,0);
            assert!(d.memory.allocation_size(scratch).is_err());
        }
        assert!(unsafe{search_exception(p,[0;20],vec![0;4],vec![])}.is_err());
        assert!(!d.seh_search_active);
    }
    #[cfg(test)]
    #[test]
    fn native_seh_resume_publishes_only_checked_same_stack_registers(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        let old_ip=d.memory.map_thunks(&[0xc3]).unwrap();
        let new_ip=d.memory.map_thunks(&[0xc3]).unwrap();
        let capture=stack+128;
        let frame=capture+36;
        let saved=[1,2,3,0x12345678,5,6,7,8,0x202];
        let original=native_exception_context(saved,old_ip,frame,0x23,0x2b).unwrap();
        let raw:Vec<u8>=saved.into_iter().chain([old_ip]).flat_map(u32::to_le_bytes).collect();
        d.memory.write_bytes(capture,&raw).unwrap();
        // A synthetic cdecl handler edits EAX, EIP and the carry flag.
        let mut code=vec![0x8b,0x44,0x24,0x0c,0xc7,0x80,0xb0,0,0,0,0x2a,0,0,0,
            0xc7,0x80,0xb8,0,0,0];
        code.extend(new_ip.to_le_bytes());
        code.extend([0x83,0x88,0xc0,0,0,0,1,0x31,0xc0,0xc3]);
        let handler=d.memory.map_thunks(&code).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        d.memory.write_u32(stack+4,handler).unwrap();
        let chain=d.seh_chain(teb).unwrap();
        let next=unsafe{search_exception(&mut d,[0;20],original.clone(),chain.clone())}.unwrap();
        assert!(!d.seh_search_active);
        for (offset,value) in [(196,stack),(188,0x99),(192,0x302),(184,stack),(0,0x10007)]{
            let mut invalid=next.clone();invalid[offset..offset+4].copy_from_slice(&value.to_le_bytes());
            assert!(publish_seh_resume(&mut d.memory,capture,frame,&original,&invalid).is_err());
            assert_eq!(d.memory.read_bytes(capture,40).unwrap(),raw);
        }
        let mut noncontinuable=[0;20];noncontinuable[1]=1;
        assert!(unsafe{search_exception(&mut d,noncontinuable,original.clone(),chain)}.is_err());
        publish_seh_resume(&mut d.memory,capture,frame,&original,&next).unwrap();
        assert_eq!(d.memory.read_u32(capture+28).unwrap(),42);
        assert_eq!(d.memory.read_u32(capture+32).unwrap(),0x203);
        assert_eq!(d.memory.read_u32(capture+36).unwrap(),new_ip);
        assert_eq!(d.memory.read_u32(capture+12).unwrap(),0x12345678);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
    }
    #[cfg(test)]
    #[test]
    fn native_targeted_unwind_calls_handlers_and_preserves_target(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // cdecl handler returns ContinueSearch only if EXCEPTION_UNWINDING
        // is present in the live exception record.
        let handler=d.memory.map_thunks(&[0x8b,0x44,0x24,0x04,0xf7,0x40,0x04,2,0,0,0,
            0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xc3]).unwrap();
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        for (i,next) in [(0,stack+8),(8,stack+16),(16,u32::MAX)]{
            d.memory.write_u32(stack+i,next).unwrap();
            d.memory.write_u32(stack+i+4,handler).unwrap();
        }
        assert!(d.seh_unwind_prefix(teb,stack+24).is_err());
        assert!(d.seh_unwind_prefix(teb,0).is_err());
        let chain=d.seh_unwind_prefix(teb,stack+16).unwrap();
        assert_eq!(chain.len(),2);
        let record=d.memory.allocate(80).unwrap();
        d.memory.write_bytes(record,&[0;80]).unwrap();
        let p=&mut d as *mut NativeDispatch;
        assert_eq!(unsafe{unwind_exception(p,teb,stack+16,record,vec![0;716],chain,77)}.unwrap(),77);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert_eq!(d.memory.read_u32(record+4).unwrap(),2);
        assert!(!d.seh_search_active);
        assert!(d.seh_unwind_prefix(teb,stack+16).unwrap().is_empty());
        // A stale snapshot must fail before modifying a caller-owned record.
        d.memory.write_u32(record+4,0).unwrap();
        assert!(unsafe{unwind_exception(p,teb,stack+16,record,vec![0;716],vec![(stack,handler)],0)}.is_err());
        assert_eq!(d.memory.read_u32(record+4).unwrap(),0);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert!(!d.seh_search_active);
        // An already-reached target must not unlink its registration.
        assert_eq!(unsafe{unwind_exception(p,teb,stack+16,0,vec![0;716],Vec::new(),99)}.unwrap(),99);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert!(!d.seh_search_active);
        // Invalid context must fail without changing the registration chain.
        assert!(unsafe{unwind_exception(p,teb,stack+16,0,vec![0;715],Vec::new(),0)}.is_err());
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert!(!d.seh_search_active);
    }

    #[cfg(test)]
    #[test]
    fn pending_native_unwind_boundary_rejects_before_mutation_and_returns_normally(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let handler=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
        let ip=d.memory.map_thunks(&[0xc3]).unwrap();
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        let record=d.memory.allocate(80).unwrap();
        d.memory.write_bytes(record,&[0;80]).unwrap();
        let frame=stack+0x100;
        let first=stack+0x200;
        let target=stack+0x220;
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,first).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(first,target).unwrap();
        d.memory.write_u32(first+4,handler).unwrap();
        d.memory.write_u32(target,u32::MAX).unwrap();
        d.memory.write_u32(target+4,handler).unwrap();
        let make=||{
            let mut context=vec![0;716];
            context[184..188].copy_from_slice(&ip.to_le_bytes());
            context[196..200].copy_from_slice(&(frame+20).to_le_bytes());
            PendingNativeUnwind{
                request:NativeUnwindRequest{target,target_ip:ip,record_ptr:record,value:77,caller:ip,stack:frame,teb:Some(teb),search_active:false},
                context,chain:vec![(first,handler)],
            }
        };
        let p=&mut d as *mut NativeDispatch;
        for case in 0..5{
            let mut pending=make();
            match case{
                0=>pending.request.teb=Some(teb+4),
                1=>{pending.request.target_ip=record;pending.request.caller=record;
                    pending.context[184..188].copy_from_slice(&record.to_le_bytes());},
                2=>pending.context.truncate(184),
                3=>pending.chain[0].1=ip,
                _=>pending.request.search_active=true,
            }
            assert!(unsafe{complete_pending_unwind(p,pending)}.is_err());
            assert_eq!(d.memory.read_u32(teb).unwrap(),first);
            assert_eq!(d.memory.read_u32(record+4).unwrap(),0);
            assert!(!d.seh_search_active);
        }
        assert_eq!(unsafe{complete_pending_unwind(p,make())}.unwrap(),77);
        assert_eq!(d.memory.read_u32(teb).unwrap(),target);
        assert_eq!(d.memory.read_u32(record+4).unwrap(),2);
        assert!(!d.seh_search_active);
    }

    #[cfg(test)]
    #[test]
    fn native_unwind_releases_scratch_after_rejected_dispositions(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        let target=stack+8;
        let capture=stack+32;
        d.active_teb=Some(teb);
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(stack,target).unwrap();
        d.memory.write_u32(target,u32::MAX).unwrap();
        let normal=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
        d.memory.write_u32(target+4,normal).unwrap();
        let p=&mut d as *mut NativeDispatch;
        // Synthetic cdecl handler records the runtime-owned scratch record
        // and returns a disposition. Nested/collided unwind is not supported.
        for disposition in [0u32,2,3,1]{
            let mut code=vec![0x8b,0x44,0x24,4,0xa3];
            code.extend(capture.to_le_bytes());
            code.push(0xb8);
            code.extend(disposition.to_le_bytes());
            code.push(0xc3);
            let handler=d.memory.map_thunks(&code).unwrap();
            d.memory.write_u32(teb,stack).unwrap();
            d.memory.write_u32(stack+4,handler).unwrap();
            d.memory.write_u32(capture,0).unwrap();
            let chain=d.seh_unwind_prefix(teb,target).unwrap();
            let result=unsafe{unwind_exception(p,teb,target,0,vec![0;716],chain,99)};
            if disposition==1{
                assert_eq!(result.unwrap(),99);
                assert_eq!(d.memory.read_u32(teb).unwrap(),target);
            }else{
                assert!(result.is_err());
                assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
            }
            assert!(!d.seh_search_active);
            let scratch=d.memory.read_u32(capture).unwrap();
            assert_ne!(scratch,0);
            assert!(d.memory.allocation_size(scratch).is_err());
        }
    }

    #[cfg(test)]
    #[test]
    fn native_seh_search_rejects_stale_snapshot_before_callback(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        let marker=stack+16;
        let mut code=vec![0xc7,0x05];
        code.extend(marker.to_le_bytes());
        code.extend([1,0,0,0,0x31,0xc0,0xc3]);
        let stale=d.memory.map_thunks(&code).unwrap();
        let current=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        d.memory.write_u32(stack+4,current).unwrap();
        d.memory.write_u32(marker,0).unwrap();
        let error=unsafe{search_exception(&mut d,[0;20],vec![0;716],vec![(stack,stale)])}.unwrap_err();
        assert!(error.contains("snapshot changed"));
        assert_eq!(d.memory.read_u32(marker).unwrap(),0);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
        assert!(!d.seh_search_active);
    }

    #[cfg(test)]
    #[test]
    fn native_unwind_rejects_invalid_caller_records_before_unlink(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        let record=d.memory.allocate(80).unwrap();
        let target=stack+8;
        let handler=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(stack,target).unwrap();
        d.memory.write_u32(stack+4,handler).unwrap();
        d.memory.write_u32(target,u32::MAX).unwrap();
        d.memory.write_u32(target+4,handler).unwrap();
        let chain=d.seh_unwind_prefix(teb,target).unwrap();
        for (flags,count) in [(2u32,0u32),(0,16),(4,0)]{
            let mut bytes=vec![0;80];
            bytes[4..8].copy_from_slice(&flags.to_le_bytes());
            bytes[16..20].copy_from_slice(&count.to_le_bytes());
            d.memory.write_bytes(record,&bytes).unwrap();
            assert!(unsafe{unwind_exception(&mut d,teb,target,record,vec![0;716],chain.clone(),0)}.is_err());
            assert_eq!(d.memory.read_bytes(record,80).unwrap(),bytes);
            assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
            assert!(!d.seh_search_active);
        }
    }

    #[cfg(test)]
    #[test]
    fn native_seh_rejects_handler_marked_noncontinuable_record(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        // Set EXCEPTION_NONCONTINUABLE in the live record, return ContinueExecution.
        let handler=d.memory.map_thunks(&[0x8b,0x44,0x24,4,0x83,0x48,4,1,0x31,0xc0,0xc3]).unwrap();
        d.memory.write_u32(stack+4,handler).unwrap();
        let chain=d.seh_chain(teb).unwrap();
        let result=unsafe{search_exception(&mut d,[0;20],vec![0;716],chain)};
        assert_eq!(result.unwrap_err(),"noncontinuable exception cannot resume");
        assert!(!d.seh_search_active);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
    }

    #[cfg(test)]
    #[test]
    fn native_unwind_rejects_modified_target_registration(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        let target=stack+8;
        let normal=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
        let mut code=vec![0xc7,0x05];
        code.extend((target+4).to_le_bytes());
        code.extend(0u32.to_le_bytes());
        code.extend([0xb8,1,0,0,0,0xc3]);
        let handler=d.memory.map_thunks(&code).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(stack,target).unwrap();
        d.memory.write_u32(stack+4,handler).unwrap();
        d.memory.write_u32(target,u32::MAX).unwrap();
        d.memory.write_u32(target+4,normal).unwrap();
        let chain=d.seh_unwind_prefix(teb,target).unwrap();
        let error=unsafe{unwind_exception(&mut d,teb,target,0,vec![0;716],chain,0)}.unwrap_err();
        assert_eq!(error,"native unwind target registration changed");
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
        assert!(!d.seh_search_active);
    }
