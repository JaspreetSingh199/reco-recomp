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
        let saved=[1,2,3,frame-4,5,6,7,8,0x202];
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
        d.memory.write_u32(capture+12,0).unwrap();
        assert!(publish_seh_resume(&mut d.memory,capture,frame,&original,&next).is_err());
        d.memory.write_u32(capture+12,frame-4).unwrap();
        let mut invalid=original.clone();
        invalid[184..188].copy_from_slice(&stack.to_le_bytes());
        assert!(publish_seh_resume(&mut d.memory,capture,frame,&invalid,&invalid).is_err());
        assert_eq!(d.memory.read_bytes(capture,40).unwrap(),raw);
        let mut noncontinuable=[0;20];noncontinuable[1]=1;
        assert!(unsafe{search_exception(&mut d,noncontinuable,original.clone(),chain)}.is_err());
        publish_seh_resume(&mut d.memory,capture,frame,&original,&next).unwrap();
        assert_eq!(d.memory.read_u32(capture+28).unwrap(),42);
        assert_eq!(d.memory.read_u32(capture+32).unwrap(),0x203);
        assert_eq!(d.memory.read_u32(capture+36).unwrap(),new_ip);
        assert_eq!(d.memory.read_u32(capture+12).unwrap(),frame-4);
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

#[cfg(test)]
struct PendingUnwindFixture {
    d:NativeDispatch, teb:u32, stack:u32, record:u32, frame:u32, first:u32, target:u32, handler:u32, ip:u32,
}
#[cfg(test)]
fn pending_unwind_fixture()->PendingUnwindFixture{
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let handler=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
    let ip=d.memory.map_thunks(&[0xc3]).unwrap();
    let teb=d.memory.allocate(4096).unwrap();
    let stack=d.memory.allocate(4096).unwrap();
    let record=d.memory.allocate(80).unwrap();
    d.memory.write_bytes(record,&[0;80]).unwrap();
    let frame=stack+0x80;let first=stack+0x120;let target=stack+0x140;
    d.active_teb=Some(teb);
    d.memory.write_u32(teb,first).unwrap();
    d.memory.write_u32(teb+4,stack+4096).unwrap();
    d.memory.write_u32(teb+8,stack).unwrap();
    d.memory.write_u32(first,target).unwrap();
    d.memory.write_u32(first+4,handler).unwrap();
    d.memory.write_u32(target,u32::MAX).unwrap();
    d.memory.write_u32(target+4,handler).unwrap();
    PendingUnwindFixture{d,teb,stack,record,frame,first,target,handler,ip}
}
#[cfg(test)]
impl PendingUnwindFixture {
    fn pending(&self,target:u32,chain:Vec<(u32,u32)>)->PendingNativeUnwind{
        let mut context=vec![0;716];
        context[184..188].copy_from_slice(&self.ip.to_le_bytes());
        context[196..200].copy_from_slice(&(self.frame+20).to_le_bytes());
        PendingNativeUnwind{
            request:NativeUnwindRequest{target,target_ip:self.ip,record_ptr:self.record,value:77,
                caller:self.ip,stack:self.frame,teb:Some(self.teb),search_active:false},
            context,chain,
        }
    }
    fn assert_unchanged(&self){
        assert_eq!(self.d.memory.read_u32(self.teb).unwrap(),self.first);
        assert_eq!(self.d.memory.read_u32(self.record+4).unwrap(),0);
        assert!(!self.d.seh_search_active);
    }
}

#[cfg(test)]
#[test]
fn pending_native_unwind_propagates_owned_state_across_guest_callback_boundary(){
    let mut fixture=pending_unwind_fixture();
    let boundary=fixture.stack+0x110;
    let p=&mut fixture.d as *mut NativeDispatch;
    let frame=CallbackFrame::enter(p as usize,Some(fixture.teb),0x1234,boundary,CallbackKind::GuestAbi);
    let pending=fixture.pending(fixture.target,vec![(fixture.first,fixture.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,pending,fixture.ip)}.unwrap(),77);
    fixture.assert_unchanged();
    let owned=frame.take_pending().expect("cross-boundary unwind was not retained by its callback frame");
    assert_eq!((owned.request.target,owned.request.stack,owned.chain.len()),
        (fixture.target,fixture.frame,1));
    drop(frame);
    assert!(callback_frames_snapshot().is_empty());
    // Once the host callback frame is gone, the same owned request completes
    // only through the normal same-stack continuation path.
    assert_eq!(unsafe{settle_pending_unwind(p,owned,fixture.ip)}.unwrap(),77);
    assert_eq!(fixture.d.memory.read_u32(fixture.teb).unwrap(),fixture.target);
    assert_eq!(fixture.d.memory.read_u32(fixture.record+4).unwrap(),2);
    assert!(!fixture.d.seh_search_active);
}

#[cfg(test)]
#[test]
fn pending_native_unwind_rejects_unsupported_boundary_crossings_and_collisions(){
    // Direct SEH handler callbacks cannot propagate a pending unwind outward.
    let mut f=pending_unwind_fixture();
    let boundary=f.stack+0x110;
    let p=&mut f.d as *mut NativeDispatch;
    let guard=CallbackFrame::enter(p as usize,Some(f.teb),0x1234,boundary,CallbackKind::SehHandler);
    let pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,pending,f.ip)}.unwrap_err(),
        "pending native unwind across direct SEH handler boundary unsupported");
    assert!(guard.take_pending().is_none());
    drop(guard);f.assert_unchanged();

    // Guest-local registrations inside the boundary cannot be left for later.
    let mut f=pending_unwind_fixture();
    let boundary=f.stack+0x130;
    let p=&mut f.d as *mut NativeDispatch;
    let guard=CallbackFrame::enter(p as usize,Some(f.teb),0x1234,boundary,CallbackKind::GuestAbi);
    let pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,pending,f.ip)}.unwrap_err(),
        "pending native unwind crosses callback boundary with active registration");
    assert!(guard.take_pending().is_none());
    drop(guard);f.assert_unchanged();

    // The captured call frame itself must lie inside the callback's stack.
    let mut f=pending_unwind_fixture();
    let boundary=f.stack+0x40;
    let p=&mut f.d as *mut NativeDispatch;
    let guard=CallbackFrame::enter(p as usize,Some(f.teb),0x1234,boundary,CallbackKind::GuestAbi);
    let pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,pending,f.ip)}.unwrap_err(),
        "pending native unwind stack outside callback boundary");
    assert!(guard.take_pending().is_none());
    drop(guard);f.assert_unchanged();

    // Local completion must resume at the current normal return continuation.
    let mut f=pending_unwind_fixture();
    let boundary=f.stack+0x200;
    let p=&mut f.d as *mut NativeDispatch;
    let guard=CallbackFrame::enter(p as usize,Some(f.teb),0x1234,boundary,CallbackKind::GuestAbi);
    let pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,pending,f.record)}.unwrap_err(),
        "pending native unwind resume outside current callback boundary");
    assert!(guard.take_pending().is_none());
    drop(guard);f.assert_unchanged();

    // A second pending unwind collides with retained state at the same frame.
    let mut f=pending_unwind_fixture();
    let boundary=f.stack+0x110;
    let p=&mut f.d as *mut NativeDispatch;
    let guard=CallbackFrame::enter(p as usize,Some(f.teb),0x1234,boundary,CallbackKind::GuestAbi);
    let first_pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,first_pending,f.ip)}.unwrap(),77);
    let second_pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,second_pending,f.ip)}.unwrap_err(),
        "pending native unwind collision at callback boundary");
    let owned=guard.take_pending().expect("collision discarded retained unwind");
    assert_eq!(owned.request.target,f.target);
    drop(guard);f.assert_unchanged();
}

#[cfg(test)]
#[test]
fn pending_native_unwind_preserves_local_completion_inside_direct_seh_handler(){
    let mut f=pending_unwind_fixture();
    let boundary=f.stack+0x200;
    let p=&mut f.d as *mut NativeDispatch;
    let guard=CallbackFrame::enter(p as usize,Some(f.teb),f.handler,boundary,CallbackKind::SehHandler);
    let pending=f.pending(f.target,vec![(f.first,f.handler)]);
    assert_eq!(unsafe{settle_pending_unwind(p,pending,f.ip)}.unwrap(),77);
    assert!(guard.take_pending().is_none());
    drop(guard);
    assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),f.target);
    assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),2);
    assert!(!f.d.seh_search_active);
    assert!(callback_frames_snapshot().is_empty());
}
