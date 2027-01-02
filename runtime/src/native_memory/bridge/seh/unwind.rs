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
        if !memory.is_executable(seh_word(next,184)){
            return Err("native resume target not executable".into());
        }
        if capture.checked_add(36)!=Some(frame)||frame.checked_add(20)!=Some(seh_word(original,196)){
            return Err("native resume thunk frame mismatch".into());
        }
        let mut bytes=memory.read_bytes(capture,40)?;
        if SEH_RESUME_WORDS.iter().any(|&(offset,index)|seh_word(&bytes,index*4)!=seh_word(original,offset))||
            seh_word(&bytes,12)!=frame-4||seh_word(&bytes,36)!=seh_word(original,184){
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
    // The exception thunk must return through its own live PUSHFD/PUSHAD
    // frame. Never apply an inner callback's saved context to an outer frame.
    fn captured_unwind_bytes(memory:&LiveMemory,capture:u32,frame:u32,
        pending:&PendingNativeUnwind)->Result<Vec<u8>,String>{
        let request=&pending.request;
        if request.stack!=frame||capture.checked_add(36)!=Some(frame)||
            frame.checked_add(20).is_none()||pending.context.len()!=716{
            return Err("native unwind capture frame mismatch".into());
        }
        let bytes=memory.read_bytes(capture,56)?;
        // EAX in the CONTEXT is already the requested unwind result, not the
        // entry EAX. The thunk writes that result only after Rust returns.
        if SEH_RESUME_WORDS.iter().any(|&(offset,index)|index!=7&&
            seh_word(&bytes,index*4)!=seh_word(&pending.context,offset))||
            seh_word(&bytes,12)!=frame-4||
            seh_word(&bytes,36)!=request.caller||
            seh_word(&pending.context,176)!=request.value||
            (0..4).any(|i|seh_word(&bytes,40+i*4)!=
                [request.target,request.target_ip,request.record_ptr,request.value][i]){
            return Err("native unwind saved frame changed".into());
        }
        Ok(bytes)
    }
    unsafe fn settle_captured_unwind(p:*mut NativeDispatch,pending:PendingNativeUnwind,
        capture:u32,frame:u32)->Result<u32,String>{
        // Check ownership and stack bounds before reading the capture.
        validate_pending_unwind(unsafe{&*p},&pending)?;
        let before=captured_unwind_bytes(unsafe{&(*p).memory},capture,frame,&pending)?;
        let resume_ip=pending.request.caller;
        let result=unsafe{settle_pending_unwind(p,pending,resume_ip)}?;
        // A guest handler can write through arbitrary guest pointers. Do
        // not let POPAD/POPFD/RET consume a modified live save area.
        if unsafe{(&*p).memory.read_bytes(capture,56)}?!=before{
            return Err("native unwind saved frame changed during handler".into());
        }
        Ok(result)
    }
    unsafe fn search_exception(p:*mut NativeDispatch,record:[u32;20],context:Vec<u8>,chain:Vec<(u32,u32)>)->Result<Vec<u8>,String>{
        if context.len()!=716||record[4]>15{return Err("invalid native exception record/context".into());}
        let (scratch,teb,stack_bounds)={
            let d=unsafe{&mut *p};
            if d.seh_search_active{return Err("nested native SEH search unsupported".into());}
            if d.active_teb.map(|t|d.seh_chain(t)).transpose()?.unwrap_or_default()!=chain{
                return Err("native SEH search registration snapshot changed".into());
            }
            // Use one owned allocation; failure cannot strand partial
            // scratch mappings or leave the search flag permanently set.
            let stack_bounds=match d.active_teb{
                Some(t)=>Some(d.memory.read_bytes(t.checked_add(4).ok_or("TEB overflow")?,8)?),
                None=>None,
            };
            let scratch=d.memory.allocate(80+716+4)?;
            (scratch,d.active_teb,stack_bounds)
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
                    if let (Some(t),Some(bounds))=(teb,stack_bounds.as_ref()){
                        if d.memory.read_bytes(t.checked_add(4).ok_or("TEB overflow")?,8)?.as_slice()!=bounds.as_slice(){
                            return Err("native SEH handler changed stack bounds".into());
                        }
                    }
                    if d.memory.read_u32(record_ptr+16)?>15{
                        return Err("native SEH handler changed exception parameter count".into());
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
    // Caller-owned EXCEPTION_RECORD must not overlap a registration, the
    // TEB chain/stack fields, or the live provider return frame. Otherwise
    // setting EXCEPTION_UNWINDING could corrupt the very state being checked.
    fn validate_unwind_record_range(record:u32,teb:u32,target:u32,
        chain:&[(u32,u32)],capture:Option<u32>)->Result<(),String>{
        if record==0{return Ok(());}
        let end=record.checked_add(80).ok_or("native unwind exception record overflow")?;
        let overlaps=|address:u32,size:u32|u64::from(record)<u64::from(address)+u64::from(size)
            &&u64::from(address)<u64::from(end);
        if overlaps(teb,12)||overlaps(target,8)||chain.iter().any(|&(frame,_)|overlaps(frame,8))||
            capture.is_some_and(|address|overlaps(address,56)){
            return Err("native unwind exception record overlaps protected state".into());
        }
        Ok(())
    }
    fn validate_pending_unwind(d:&NativeDispatch,pending:&PendingNativeUnwind)->Result<u32,String>{
        let teb=pending.validate_owner(d.active_teb)?;
        let top=d.memory.read_u32(teb.checked_add(4).ok_or("TEB overflow")?)?;
        let low=d.memory.read_u32(teb.checked_add(8).ok_or("TEB overflow")?)?;
        pending.validate_stack(low,top)?;
        pending.validate_target_ip(&d.memory)?;
        let current=d.seh_unwind_prefix(teb,pending.request.target)?;
        pending.validate_registrations(low,top,&current)?;
        validate_unwind_record_range(pending.request.record_ptr,teb,pending.request.target,
            &current,pending.request.stack.checked_sub(36))?;
        Ok(teb)
    }
    unsafe fn finish_pending_unwind(p:*mut NativeDispatch,pending:PendingNativeUnwind,teb:u32)->Result<u32,String>{
        let PendingNativeUnwind{request,context,chain}=pending;
        unsafe{unwind_exception(p,teb,request.target,request.record_ptr,context,chain,request.value)}
    }
    unsafe fn complete_pending_unwind(p:*mut NativeDispatch,pending:PendingNativeUnwind)->Result<u32,String>{
        let teb=validate_pending_unwind(unsafe{&*p},&pending)?;
        unsafe{finish_pending_unwind(p,pending,teb)}
    }
    // An unwind cannot be consumed across a live host->guest callback frame.
    // Carry the owned state outward through normal Rust returns instead; the
    // enclosing callback boundary either consumes it locally (target inside its
    // stack region) or hands it to the next enclosing boundary. Direct SEH
    // handler boundaries and guest-local registrations across a crossing are
    // rejected without mutating the chain or caller records. Local completion
    // is supported only when the captured resume IP already matches the normal
    // provider/callback continuation; restoring other registers or jumping
    // across live host frames remains unsupported.
    unsafe fn settle_pending_unwind(p:*mut NativeDispatch,pending:PendingNativeUnwind,resume_ip:u32)->Result<u32,String>{
        let teb=validate_pending_unwind(unsafe{&*p},&pending)?;
        if let Some((boundary,kind,pending_active))=callback_boundary_for(p as usize,Some(teb)){
            if pending_active{
                return Err("pending native unwind collision at callback boundary".into());
            }
            if pending.request.target>=boundary{
                if kind!=CallbackKind::GuestAbi{
                    return Err("pending native unwind across direct SEH handler boundary unsupported".into());
                }
                if pending.request.stack>=boundary{
                    return Err("pending native unwind stack outside callback boundary".into());
                }
                if pending.chain.iter().any(|&(frame,_)|frame<boundary){
                    return Err("pending native unwind crosses callback boundary with active registration".into());
                }
                let value=pending.request.value;
                store_callback_pending(p as usize,Some(teb),pending)?;
                return Ok(value);
            }
        }
        if pending.request.target_ip!=resume_ip{
            return Err("pending native unwind resume outside current callback boundary".into());
        }
        unsafe{finish_pending_unwind(p,pending,teb)}
    }
    // Propagation may carry a snapshot outward, but a normal provider thunk
    // has no live PUSHAD/PUSHFD image belonging to that inner call. A matching
    // return address alone is not proof of matching ESP or register ownership.
    unsafe fn settle_propagated_unwind(p:*mut NativeDispatch,pending:PendingNativeUnwind,
        resume_ip:u32)->Result<u32,String>{
        let teb=validate_pending_unwind(unsafe{&*p},&pending)?;
        if callback_boundary_for(p as usize,Some(teb))
            .is_some_and(|(boundary,_,_)|pending.request.target>=boundary){
            return unsafe{settle_pending_unwind(p,pending,resume_ip)};
        }
        Err("propagated native unwind lacks live destination register capture".into())
    }
    unsafe fn unwind_exception(p:*mut NativeDispatch,teb:u32,target:u32,record_ptr:u32,context:Vec<u8>,chain:Vec<(u32,u32)>,value:u32)->Result<u32,String>{
        if context.len()!=716{return Err("invalid native unwind context".into());}
        validate_unwind_record_range(record_ptr,teb,target,&chain,None)?;
        eprintln!("NATIVE_SEH_UNWIND target={target:08x} teb={teb:08x} eip={:08x} esp={:08x} frames={}", u32::from_le_bytes(context[184..188].try_into().unwrap()), u32::from_le_bytes(context[196..200].try_into().unwrap()), chain.len());
        let (scratch,target_registration,stack_bounds)={
            let d=unsafe{&mut *p};
            if d.seh_search_active||d.active_teb!=Some(teb){return Err("native unwind no longer active".into());}
            if d.seh_unwind_prefix(teb,target)?!=chain{return Err("native unwind registration snapshot changed".into());}
            let target_registration=d.memory.read_bytes(target,8)?;
            let stack_bounds=d.memory.read_bytes(teb.checked_add(4).ok_or("TEB overflow")?,8)?;
            (d.memory.allocate(80+716+4)?,target_registration,stack_bounds)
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
            let unwind_flags=unsafe{(&*p).memory.read_u32(r+4)}?;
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
                if d.memory.read_u32(r+4)?!=unwind_flags||d.memory.read_u32(r+16)?>15||
                    d.memory.read_bytes(teb+4,8)?!=stack_bounds{
                    return Err("native unwind handler changed exception flags or stack bounds".into());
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
    fn native_seh_search_rejects_stack_bound_and_parameter_mutation(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        let marker=stack+16;
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        // Both handlers retain the chain and write the scratch address to
        // the marker. One shrinks the TEB stack; one corrupts record count.
        for change_bounds in [true,false]{
            let mut code=vec![0x8b,0x44,0x24,4,0xa3];
            code.extend(marker.to_le_bytes());
            if change_bounds{
                code.extend([0xc7,0x05]);
                code.extend((teb+4).to_le_bytes());
                code.extend((stack+4088).to_le_bytes());
            }else{
                code.extend([0xc7,0x40,0x10,16,0,0,0]);
            }
            code.extend([0x31,0xc0,0xc3]);
            let handler=d.memory.map_thunks(&code).unwrap();
            d.memory.write_u32(stack+4,handler).unwrap();
            let chain=d.seh_chain(teb).unwrap();
            let result=unsafe{search_exception(&mut d,[0;20],vec![0;716],chain)};
            let message=if change_bounds{"changed stack bounds"}else{"changed exception parameter count"};
            assert!(result.unwrap_err().contains(message));
            assert!(!d.seh_search_active);
            assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
            let scratch=d.memory.read_u32(marker).unwrap();
            assert_ne!(scratch,0);
            assert!(d.memory.allocation_size(scratch).is_err());
            d.memory.write_u32(teb+4,stack+4096).unwrap();
        }
    }
