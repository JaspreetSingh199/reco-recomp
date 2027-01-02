#[cfg(test)]
mod pending_propagation_tests {
    use super::*;
    use crate::compat::ImportSymbol;
    use crate::dispatch::{GuestCall,GuestCallRegistry,ImportIdentity,WindowCreation,register_bootstrap_kernel32};
    use std::cell::RefCell;

    struct PropagationState {
        dispatch:*mut NativeDispatch,
        target:u32,
        nested_target:u32,
        hook_hwnd:u32,
        hook_cbt:u32,
        create_struct:u32,
        pending:Option<PendingNativeUnwind>,
        probe_pending:Option<PendingNativeUnwind>,
        ok:Option<u32>,
        message:String,
        probe_message:String,
    }
    impl PropagationState {
        fn new()->Self{
            Self{dispatch:std::ptr::null_mut(),target:0,nested_target:0,
                hook_hwnd:0,hook_cbt:0,create_struct:0,pending:None,probe_pending:None,
                ok:None,message:String::new(),probe_message:String::new()}
        }
    }
    thread_local! {
        static PROPAGATION:RefCell<PropagationState>=RefCell::new(PropagationState::new());
    }
    fn reset_state(p:*mut NativeDispatch,target:u32){
        PROPAGATION.with(|state|{
            *state.borrow_mut()=PropagationState::new();
            state.borrow_mut().dispatch=p;
            state.borrow_mut().target=target;
        });
    }
    fn store_outcome(result:BridgeResult<u32>){
        PROPAGATION.with(|state|{
            let mut state=state.borrow_mut();
            match result {
                Ok(value)=>state.ok=Some(value),
                Err(BridgeError::Unwind(pending))=>state.pending=Some(pending),
                Err(BridgeError::Message(message))=>state.message=message,
            }
        });
    }
    fn store_probe(result:Result<u32,String>){
        PROPAGATION.with(|state|{
            state.borrow_mut().probe_message=match result{
                Ok(value)=>format!("ok:{value}"),
                Err(message)=>message,
            };
        });
    }
    extern "C" fn run_callback_entry()->u32{
        let (p,target)=PROPAGATION.with(|state|{
            let state=state.borrow();
            (state.dispatch,state.target)
        });
        let call=GuestCall{target,arguments:Vec::new()};
        let result=unsafe{call_guest_abi(p,&call,GuestCallAbi::Cdecl0)};
        store_outcome(result);
        0
    }
    extern "C" fn nested_probe_helper()->u32{
        let (p,target)=PROPAGATION.with(|state|{
            let state=state.borrow();
            (state.dispatch,state.nested_target)
        });
        let call=GuestCall{target,arguments:Vec::new()};
        let result=unsafe{call_guest_abi(p,&call,GuestCallAbi::Cdecl0)};
        store_probe(match result{
            Ok(value)=>Ok(value),
            Err(BridgeError::Message(message))=>Err(message),
            Err(BridgeError::Unwind(_))=>Err("<unwind>".into()),
        });
        0
    }
    extern "C" fn switch_probe_helper()->u32{
        let p=PROPAGATION.with(|state|state.borrow().dispatch);
        let result=unsafe{super::select_thread(&mut *p,1)};
        store_probe(result.map(|_|0));
        0
    }
    extern "C" fn settle_probe_helper()->u32{
        let (p,pending)=PROPAGATION.with(|state|{
            let mut state=state.borrow_mut();
            (state.dispatch,state.probe_pending.take().expect("missing probe pending fixture"))
        });
        let result=unsafe{settle_pending_unwind(p,pending,0)};
        store_probe(result);
        0
    }
    extern "C" fn seh_probe_entry()->u32{
        let (p,handler)=PROPAGATION.with(|state|{
            let state=state.borrow();
            (state.dispatch,state.target)
        });
        let result=unsafe{call_seh_handler(p,handler,[0;4])};
        store_outcome(Ok(result));
        0
    }
    extern "C" fn window_cleanup_entry()->u32{
        let (p,target,hwnd,cbt,create_struct)=PROPAGATION.with(|state|{
            let state=state.borrow();
            (state.dispatch,state.target,state.hook_hwnd,state.hook_cbt,state.create_struct)
        });
        let hook=GuestCall{target,arguments:vec![hwnd,0x81,cbt]};
        let window=WindowCreation{hwnd,create_struct,hook_call:Some(hook)};
        let result=unsafe{super::finish_window(p,window)};
        store_outcome(result);
        0
    }

    struct CallbackStack {
        d:NativeDispatch,
        teb:u32,
        stack:u32,
        top:u32,
        target:u32,
        record:u32,
        marker:u32,
        handler:u32,
        rtl:u32,
        value:u32,
    }
    impl CallbackStack {
        fn new()->Self{
            let mut registry=GuestCallRegistry::new();
            register_bootstrap_kernel32(&mut registry).unwrap();
            let mut d=NativeDispatch::new(registry);
            let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("RtlUnwind".into()));
            let code=d.bind(1,identity,crate::native_memory::bridge_address()).unwrap();
            let rtl=d.memory.map_thunks(&code).unwrap();
            let handler=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
            let teb=d.memory.allocate(4096).unwrap();
            let size=1<<20;
            let stack=d.memory.allocate(size).unwrap();
            let top=stack+0x80000;
            let target=stack+0xf0000;
            let record=d.memory.allocate(80).unwrap();
            d.memory.write_bytes(record,&[0;80]).unwrap();
            let marker=d.memory.allocate(20).unwrap();
            d.memory.write_bytes(marker,&[0;20]).unwrap();
            d.active_teb=Some(teb);
            d.memory.write_u32(teb,target).unwrap();
            d.memory.write_u32(teb+4,stack+size).unwrap();
            d.memory.write_u32(teb+8,stack).unwrap();
            d.memory.write_u32(target,u32::MAX).unwrap();
            d.memory.write_u32(target+4,handler).unwrap();
            Self{d,teb,stack,top,target,record,marker,handler,rtl,value:77}
        }
        fn p(&mut self)->*mut NativeDispatch{&mut self.d as *mut NativeDispatch}
        fn run_entry(&mut self,entry:extern "C" fn()->u32)->u32{
            unsafe{bridge::run(&mut self.d,entry as *const () as u32,self.top)}.unwrap()
        }
        fn read_state<T>(&self,f:impl FnOnce(&PropagationState)->T)->T{
            PROPAGATION.with(|state|f(&state.borrow()))
        }
        fn take_pending(&self)->PendingNativeUnwind{
            PROPAGATION.with(|state|state.borrow_mut().pending.take().expect("pending unwind was not retained"))
        }
    }
    fn guest_unwind_code(rtl:u32,target:u32,record:u32,value:u32,marker:u32,
        helper:Option<u32>,ret_args:u16)->Vec<u8>{
        let mut code=Vec::new();
        code.extend_from_slice(&[0xE8,0,0,0,0]); // call $+5
        code.push(0x5A); // pop edx
        let add=code.len();
        code.extend_from_slice(&[0x81,0xC2,0,0,0,0]); // add edx, resume-base
        code.push(0x68);code.extend_from_slice(&value.to_le_bytes());
        code.push(0x68);code.extend_from_slice(&record.to_le_bytes());
        code.push(0x52); // target_ip
        code.push(0x68);code.extend_from_slice(&target.to_le_bytes());
        code.push(0xB8);code.extend_from_slice(&rtl.to_le_bytes());
        code.extend_from_slice(&[0xFF,0xD0]);
        let resume=code.len() as u32;
        code[add+2..add+6].copy_from_slice(&(resume-5).to_le_bytes());
        code.push(0xA3);code.extend_from_slice(&marker.to_le_bytes());
        if let Some(helper)=helper{
            code.extend_from_slice(&[0x83,0xEC,0x0C]);
            code.push(0xB8);code.extend_from_slice(&helper.to_le_bytes());
            code.extend_from_slice(&[0xFF,0xD0]);
            code.extend_from_slice(&[0x83,0xC4,0x0C]);
        }
        if ret_args==0{code.push(0xC3);}
        else{code.push(0xC2);code.extend_from_slice(&ret_args.to_le_bytes());}
        code
    }
    fn local_unwind_code(rtl:u32,teb:u32,handler:u32,record:u32,value:u32,
        marker:u32,local_marker:u32)->(Vec<u8>,u32){
        let mut code=Vec::new();
        code.extend_from_slice(&[0x83,0xEC,0x08,0x8B,0xD4]); // sub esp,8; mov edx,esp
        code.extend_from_slice(&[0xC7,0x02,0xFF,0xFF,0xFF,0xFF]); // registrations.next = -1
        code.extend_from_slice(&[0xC7,0x42,0x04]);code.extend_from_slice(&handler.to_le_bytes());
        for address in [teb,local_marker]{
            code.extend_from_slice(&[0x89,0x15]);code.extend_from_slice(&address.to_le_bytes());
        }
        code.extend_from_slice(&[0xE8,0,0,0,0]); // call $+5
        let ip_base=code.len() as u32;
        code.push(0x59); // pop ecx
        let add=code.len();
        code.extend_from_slice(&[0x81,0xC1,0,0,0,0]);
        code.push(0x68);code.extend_from_slice(&value.to_le_bytes());
        code.push(0x68);code.extend_from_slice(&record.to_le_bytes());
        code.push(0x51); // target_ip
        code.push(0x52); // target frame edx
        code.push(0xB8);code.extend_from_slice(&rtl.to_le_bytes());
        code.extend_from_slice(&[0xF9,0xFF,0xD0]); // STC; call EAX
        let resume=code.len() as u32;
        code[add+2..add+6].copy_from_slice(&(resume-ip_base).to_le_bytes());
        code.push(0xA3);code.extend_from_slice(&marker.to_le_bytes());
        // Save the restored EFLAGS, ECX and EDX before changing flags or
        // releasing the local registration. EAX remains the unwind result.
        code.extend_from_slice(&[0x9C,0x8F,0x05]); // pushfd; pop [absolute]
        code.extend((marker+8).to_le_bytes());
        code.extend_from_slice(&[0x89,0x0D]);code.extend((marker+12).to_le_bytes());
        code.extend_from_slice(&[0x89,0x15]);code.extend((marker+16).to_le_bytes());
        code.extend_from_slice(&[0x83,0xC4,0x08,0xC3]);
        (code,resume)
    }

    #[test]
    fn real_callback_retains_pending_unwind_through_normal_return(){
        let mut f=CallbackStack::new();
        let value=f.value;
        let code=guest_unwind_code(f.rtl,f.target,f.record,value,f.marker,None,0);
        let callback=f.d.memory.map_thunks(&code).unwrap();
        let p=f.p();
        reset_state(p,callback);
        assert_eq!(f.run_entry(run_callback_entry),0);
        assert_eq!(f.d.memory.read_u32(f.marker).unwrap(),value);
        assert!(callback_frames_snapshot().is_empty());
        assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),f.target);
        assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),0);
        assert!(f.read_state(|state|state.ok.is_none()));
        let pending=f.take_pending();
        assert_eq!((pending.request.target,pending.request.record_ptr,pending.request.value),
            (f.target,f.record,value));
        assert!(pending.request.stack>=f.stack&&pending.request.stack<f.stack+(1<<20));
        // The owned request validates against the original TEB/chain and is
        // consumable only after the host callback frame has returned.
        let resume=pending.request.target_ip;
        let p=f.p();
        assert_eq!(unsafe{settle_pending_unwind(p,pending,resume)}.unwrap(),value);
        assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),2);
        assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),f.target);
        assert!(!f.d.seh_search_active);
    }

    #[test]
    fn real_callback_completes_same_stack_unwind_locally(){
        let mut f=CallbackStack::new();
        let value=f.value;
        let local_marker=f.marker+4;
        let (code,resume_offset)=local_unwind_code(f.rtl,f.teb,f.handler,f.record,value,f.marker,local_marker);
        let callback=f.d.memory.map_thunks(&code).unwrap();
        let p=f.p();
        reset_state(p,callback);
        assert_eq!(f.run_entry(run_callback_entry),0);
        assert_eq!(f.d.memory.read_u32(f.marker).unwrap(),value);
        assert!(f.read_state(|state|state.pending.is_none()));
        assert_eq!(f.read_state(|state|state.ok),Some(value));
        let local_target=f.d.memory.read_u32(local_marker).unwrap();
        assert_ne!(f.d.memory.read_u32(f.marker+8).unwrap()&1,0);
        assert_eq!(f.d.memory.read_u32(f.marker+12).unwrap(),callback+resume_offset);
        assert_eq!(f.d.memory.read_u32(f.marker+16).unwrap(),local_target);
        assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),local_target);
        assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),2);
        assert!(!f.d.seh_search_active);
        assert!(callback_frames_snapshot().is_empty());
    }

    #[test]
    fn real_callback_rejects_nested_guest_call_and_teb_switch_with_pending(){
        let mut f=CallbackStack::new();
        let valid=f.d.memory.map_thunks(&[0xB8,7,0,0,0,0xC3]).unwrap();
        let value=f.value;
        let nested=guest_unwind_code(f.rtl,f.target,f.record,value,f.marker,
            Some(nested_probe_helper as *const () as u32),0);
        let callback=f.d.memory.map_thunks(&nested).unwrap();
        let p=f.p();
        reset_state(p,callback);
        PROPAGATION.with(|state|state.borrow_mut().nested_target=valid);
        assert_eq!(f.run_entry(run_callback_entry),0);
        assert_eq!(f.d.memory.read_u32(f.marker).unwrap(),value);
        assert_eq!(f.read_state(|state|state.probe_message.clone()),
            "pending native unwind across nested guest callback unsupported");
        assert!(f.read_state(|state|state.pending.is_some()));
        assert!(callback_frames_snapshot().is_empty());

        let mut g=CallbackStack::new();
        let value=g.value;
        let switching=guest_unwind_code(g.rtl,g.target,g.record,value,g.marker,
            Some(switch_probe_helper as *const () as u32),0);
        let callback=g.d.memory.map_thunks(&switching).unwrap();
        g.d.main_teb=Some(g.teb+4);
        let p=g.p();
        reset_state(p,callback);
        assert_eq!(g.run_entry(run_callback_entry),0);
        assert_eq!(g.d.memory.read_u32(g.marker).unwrap(),value);
        assert_eq!(g.read_state(|state|state.probe_message.clone()),
            "pending native unwind across TEB stack switch unsupported");
        assert!(g.read_state(|state|state.pending.is_some()));
        g.d.main_teb=None;
        assert!(callback_frames_snapshot().is_empty());
    }

    #[test]
    fn real_seh_handler_boundary_rejects_pending_unwind_crossing(){
        let mut f=CallbackStack::new();
        let mut code=vec![0x83,0xEC,0x0C,0xB8];
        code.extend_from_slice(&(settle_probe_helper as *const () as u32).to_le_bytes());
        code.extend_from_slice(&[0xFF,0xD0,0x83,0xC4,0x0C,0xB8,1,0,0,0,0xC3]);
        let handler=f.d.memory.map_thunks(&code).unwrap();
        let frame=f.stack+0x70000;
        let ip=f.handler;
        let mut context=vec![0;716];
        context[184..188].copy_from_slice(&ip.to_le_bytes());
        context[196..200].copy_from_slice(&(frame+20).to_le_bytes());
        let pending=PendingNativeUnwind{
            request:NativeUnwindRequest{target:f.target,target_ip:ip,record_ptr:f.record,
                value:77,caller:ip,stack:frame,teb:Some(f.teb),search_active:false},
            context,chain:Vec::new(),
        };
        let p=f.p();
        reset_state(p,handler);
        PROPAGATION.with(|state|state.borrow_mut().probe_pending=Some(pending));
        assert_eq!(f.run_entry(seh_probe_entry),0);
        assert_eq!(f.read_state(|state|state.probe_message.clone()),
            "pending native unwind across direct SEH handler boundary unsupported");
        assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),f.target);
        assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),0);
        assert!(callback_frames_snapshot().is_empty());
    }

    #[test]
    fn real_window_callback_cleanup_preserves_pending_unwind(){
        let mut f=CallbackStack::new();
        let value=f.value;
        let hook_code=guest_unwind_code(f.rtl,f.target,f.record,value,f.marker,None,12);
        let hook=f.d.memory.map_thunks(&hook_code).unwrap();
        let cbt=f.d.memory.allocate(16).unwrap();
        let create_struct=f.d.memory.allocate(32).unwrap();
        let hwnd=0x1234;
        let proc=f.d.memory.map_thunks(&[0x31,0xC0,0xC2,0x10,0]).unwrap();
        f.d.crt.window_proc.insert(hwnd,proc);
        f.d.crt.window_class.insert(hwnd,"fixture".into());
        f.d.crt.window_long.insert((hwnd,-20),7);
        f.d.crt.window_menu.insert(hwnd,9);
        f.d.crt.window_text.insert(hwnd,"fixture".into());
        f.d.crt.window_rect.insert(hwnd,(0,0,10,10));
        f.d.crt.window_parent.insert(hwnd,0);
        f.d.crt.window_id.insert(hwnd,3);
        f.d.crt.window_style.insert(hwnd,0);
        f.d.crt.window_enabled.insert(hwnd,true);
        f.d.crt.window_minimized.insert(hwnd,false);
        f.d.crt.window_visible.insert(hwnd,true);
        f.d.crt.focused_window=hwnd;
        f.d.crt.foreground_window=hwnd;
        let p=f.p();
        reset_state(p,hook);
        PROPAGATION.with(|state|{
            let mut state=state.borrow_mut();
            state.hook_hwnd=hwnd;
            state.hook_cbt=cbt;
            state.create_struct=create_struct;
        });
        assert_eq!(f.run_entry(window_cleanup_entry),0);
        assert_eq!(f.d.memory.read_u32(f.marker).unwrap(),value);
        assert!(f.read_state(|state|state.ok.is_none()));
        let pending=f.take_pending();
        assert_eq!((pending.request.target,pending.request.value),(f.target,value));
        assert!(f.d.memory.allocation_size(cbt).is_err());
        assert!(f.d.memory.allocation_size(create_struct).is_err());
        assert!(!f.d.crt.window_proc.contains_key(&hwnd));
        assert!(!f.d.crt.window_class.contains_key(&hwnd));
        assert!(!f.d.crt.window_long.keys().any(|(candidate,_)|*candidate==hwnd));
        assert!(!f.d.crt.window_menu.contains_key(&hwnd));
        assert!(!f.d.crt.window_text.contains_key(&hwnd));
        assert!(!f.d.crt.window_rect.contains_key(&hwnd));
        assert!(!f.d.crt.window_parent.contains_key(&hwnd));
        assert!(!f.d.crt.window_id.contains_key(&hwnd));
        assert!(!f.d.crt.window_style.contains_key(&hwnd));
        assert!(!f.d.crt.window_enabled.contains_key(&hwnd));
        assert!(!f.d.crt.window_minimized.contains_key(&hwnd));
        assert!(!f.d.crt.window_visible.contains_key(&hwnd));
        assert_eq!((f.d.crt.focused_window,f.d.crt.foreground_window),(0,0));
        assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),f.target);
        assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),0);
        assert!(callback_frames_snapshot().is_empty());
    }
    #[test]
    fn window_cleanup_failure_cancels_pending_and_retires_window(){
        let mut f=CallbackStack::new();
        let hook_code=guest_unwind_code(f.rtl,f.target,f.record,f.value,f.marker,None,12);
        let hook=f.d.memory.map_thunks(&hook_code).unwrap();
        let cbt=f.d.memory.allocate(16).unwrap();
        let hwnd=0x1234;
        f.d.crt.window_proc.insert(hwnd,f.handler);
        f.d.crt.focused_window=hwnd;
        let p=f.p();
        reset_state(p,hook);
        PROPAGATION.with(|state|{
            let mut state=state.borrow_mut();
            state.hook_hwnd=hwnd;
            state.hook_cbt=cbt;
            state.create_struct=0; // invalid owned allocation: mandatory cleanup fails
        });
        assert_eq!(f.run_entry(window_cleanup_entry),0);
        assert!(f.read_state(|state|state.pending.is_none()));
        assert!(f.read_state(|state|state.message.contains("cancelled: cleanup failed")));
        assert!(f.d.memory.allocation_size(cbt).is_err());
        assert!(!f.d.crt.window_proc.contains_key(&hwnd));
        assert_eq!(f.d.crt.focused_window,0);
        assert_eq!(f.d.memory.read_u32(f.teb).unwrap(),f.target);
        assert_eq!(f.d.memory.read_u32(f.record+4).unwrap(),0);
        assert!(callback_frames_snapshot().is_empty());
    }
}
