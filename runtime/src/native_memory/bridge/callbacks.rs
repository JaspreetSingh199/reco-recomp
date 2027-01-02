    thread_local! {static ACTIVE:Cell<*mut NativeDispatch>=const{Cell::new(std::ptr::null_mut())};}
    // Shared bridge errors can carry an owned pending unwind through normal
    // Rust returns. This never jumps over a live host frame.
    enum BridgeError {
        Message(String),
        Unwind(PendingNativeUnwind),
    }
    type BridgeResult<T> = Result<T,BridgeError>;
    impl From<String> for BridgeError {
        fn from(value:String)->Self{Self::Message(value)}
    }
    impl From<&str> for BridgeError {
        fn from(value:&str)->Self{Self::Message(value.to_string())}
    }
    impl std::fmt::Debug for BridgeError {
        fn fmt(&self,formatter:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
            match self {
                Self::Message(message)=>formatter.debug_tuple("Message").field(message).finish(),
                Self::Unwind(pending)=>formatter.debug_struct("Unwind")
                    .field("target",&pending.request.target).finish(),
            }
        }
    }
    // A failed mandatory cleanup makes the pending transfer unsafe to resume.
    // Drop its owned snapshot normally and retain the failure diagnostic.
    fn finish_bridge_cleanup<T>(result:BridgeResult<T>,cleanup:Result<(),String>)->BridgeResult<T>{
        match (result,cleanup) {
            (Err(BridgeError::Unwind(pending)),Err(error))=>{
                Err(BridgeError::Message(format!("pending native unwind target={:08x} cancelled: cleanup failed: {error}",pending.request.target)))
            }
            (Err(BridgeError::Unwind(pending)),Ok(()))=>Err(BridgeError::Unwind(pending)),
            (Err(BridgeError::Message(message)),Err(error))=>Err(format!("{message}; {error}").into()),
            (Err(BridgeError::Message(message)),Ok(()))=>Err(BridgeError::Message(message)),
            (Ok(_),Err(error))=>Err(BridgeError::Message(error)),
            (Ok(value),Ok(()))=>Ok(value),
        }
    }
    // Track synchronous guest calls by TEB, not host thread alone: guest
    // fibers can suspend and resume in a different global nesting order.
    #[derive(Clone,Copy,PartialEq,Eq)]
    enum CallbackKind { GuestAbi, SehHandler }
    struct CallbackFrameState {
        id:u64,
        dispatch:usize,
        teb:Option<u32>,
        target:u32,
        boundary:u32,
        kind:CallbackKind,
        pending:Option<PendingNativeUnwind>,
    }
    thread_local! {
        static CALLBACK_FRAMES: std::cell::RefCell<Vec<CallbackFrameState>> =
            const { std::cell::RefCell::new(Vec::new()) };
        static CALLBACK_NEXT_ID: Cell<u64> = const { Cell::new(1) };
    }
    fn current_stack_pointer()->u32{
        let esp:u32;
        unsafe{std::arch::asm!("mov {}, esp",out(reg) esp,options(nomem,nostack,preserves_flags));}
        esp
    }
    struct CallbackFrame(u64);
    impl CallbackFrame {
        fn enter(dispatch:usize,teb:Option<u32>,target:u32,boundary:u32,kind:CallbackKind)->Self {
            let id=CALLBACK_NEXT_ID.with(|next|{
                let id=next.get();
                next.set(id.wrapping_add(1));
                id
            });
            CALLBACK_FRAMES.with(|frames|frames.borrow_mut().push(CallbackFrameState{
                id,dispatch,teb,target,boundary,kind,pending:None,
            }));
            Self(id)
        }
        fn take_pending(&self)->Option<PendingNativeUnwind>{
            CALLBACK_FRAMES.with(|frames|{
                frames.borrow_mut().iter_mut()
                    .find(|frame|frame.id==self.0)
                    .and_then(|frame|frame.pending.take())
            })
        }
    }
    impl Drop for CallbackFrame {
        fn drop(&mut self){
            CALLBACK_FRAMES.with(|frames|{
                let mut frames=frames.borrow_mut();
                if let Some(index)=frames.iter().position(|f|f.id==self.0){
                    debug_assert!(frames[index].pending.is_none(),
                        "pending native unwind dropped at callback boundary");
                    frames.remove(index);
                }
            });
        }
    }
    fn callback_frames_snapshot()->Vec<(usize,Option<u32>,u32)>{
        CALLBACK_FRAMES.with(|frames|frames.borrow().iter()
            .map(|frame|(frame.dispatch,frame.teb,frame.target)).collect())
    }
    fn callback_boundary_for(dispatch:usize,teb:Option<u32>)->Option<(u32,CallbackKind,bool)>{
        CALLBACK_FRAMES.with(|frames|frames.borrow().iter().rev()
            .find(|frame|frame.dispatch==dispatch&&frame.teb==teb)
            .map(|frame|(frame.boundary,frame.kind,frame.pending.is_some())))
    }
    fn callback_has_pending(dispatch:usize,teb:Option<u32>)->bool{
        CALLBACK_FRAMES.with(|frames|frames.borrow().iter()
            .any(|frame|frame.dispatch==dispatch&&frame.teb==teb&&frame.pending.is_some()))
    }
    fn store_callback_pending(dispatch:usize,teb:Option<u32>,pending:PendingNativeUnwind)->Result<(),String>{
        CALLBACK_FRAMES.with(|frames|{
            let mut frames=frames.borrow_mut();
            let frame=frames.iter_mut().rev()
                .find(|frame|frame.dispatch==dispatch&&frame.teb==teb)
                .ok_or("pending native unwind callback boundary disappeared")?;
            if frame.kind!=CallbackKind::GuestAbi{
                return Err("pending native unwind across direct SEH handler boundary unsupported".into());
            }
            if frame.pending.is_some(){
                return Err("pending native unwind collision at callback boundary".into());
            }
            frame.pending=Some(pending);
            Ok(())
        })
    }
    // Callers validate the handler address and registration before entry.
    unsafe fn call_seh_handler(p:*mut NativeDispatch,handler:u32,args:[u32;4])->u32{
        let boundary=current_stack_pointer();
        let _frame=CallbackFrame::enter(p as usize,unsafe{(&*p).active_teb},handler,
            boundary,CallbackKind::SehHandler);
        let f:extern "C" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(handler)};
        f(args[0],args[1],args[2],args[3])
    }
    #[test]
    fn callback_frames_isolate_dispatchers_and_recursive_targets(){
        let a=CallbackFrame::enter(1,Some(10),100,1000,CallbackKind::GuestAbi);
        let b=CallbackFrame::enter(2,Some(10),100,1000,CallbackKind::GuestAbi);
        let nested=CallbackFrame::enter(1,Some(10),100,900,CallbackKind::GuestAbi);
        drop(nested);
        drop(a);
        assert_eq!(callback_frames_snapshot(),vec![(2,Some(10),100)]);
        drop(b);
        assert!(callback_frames_snapshot().is_empty());
    }
    #[test]
    fn callback_frames_allow_interleaved_guest_threads(){
        let a=CallbackFrame::enter(1,Some(10),100,1000,CallbackKind::GuestAbi);
        let b=CallbackFrame::enter(1,Some(20),200,1000,CallbackKind::GuestAbi);
        let nested=CallbackFrame::enter(1,Some(10),300,900,CallbackKind::GuestAbi);
        drop(nested);
        drop(a);
        assert_eq!(callback_frames_snapshot(),vec![(1,Some(20),200)]);
        drop(b);
        assert!(callback_frames_snapshot().is_empty());
    }
    #[test]
    fn callback_frames_return_owned_pending_unwind_and_reject_collisions(){
        let dispatch=3usize;let teb=Some(30u32);
        let pending=||PendingNativeUnwind{
            request:NativeUnwindRequest{target:0x220,target_ip:0x100,record_ptr:0,value:7,
                caller:0x100,stack:0x80,teb,search_active:false},
            context:vec![0;716],chain:vec![],
        };
        let frame=CallbackFrame::enter(dispatch,teb,300,0x200,CallbackKind::GuestAbi);
        store_callback_pending(dispatch,teb,pending()).unwrap();
        assert_eq!(store_callback_pending(dispatch,teb,pending()).unwrap_err(),
            "pending native unwind collision at callback boundary");
        let error=finish_guest_callback(4,&frame).unwrap_err();
        assert!(matches!(error,BridgeError::Unwind(ref p) if p.request.target==0x220));
        assert!(frame.take_pending().is_none());
        drop(frame);
        let seh=CallbackFrame::enter(dispatch,teb,300,0x200,CallbackKind::SehHandler);
        assert_eq!(store_callback_pending(dispatch,teb,pending()).unwrap_err(),
            "pending native unwind across direct SEH handler boundary unsupported");
        drop(seh);
        assert!(callback_frames_snapshot().is_empty());
        let error=finish_bridge_cleanup::<u32>(Err(BridgeError::Unwind(pending())),Err("cleanup".into())).unwrap_err();
        assert!(matches!(error,BridgeError::Message(ref message) if message.contains("cancelled: cleanup failed: cleanup")));
        let error=finish_bridge_cleanup::<u32>(Err("primary".into()),Err("cleanup".into())).unwrap_err();
        assert_eq!(format!("{error:?}"),"Message(\"primary; cleanup\")");
    }
    #[derive(Clone,Copy)]
    enum GuestCallAbi { Stdcall, Cdecl0, Cdecl1, Thiscall(u32) }
    // Call only validated synchronous guest procedures/hooks.
    // No Rust reference to the dispatcher may live across a guest call,
    // because the guest can reenter this bridge via an imported provider.
    unsafe fn call_guest(p:*mut NativeDispatch,call:&crate::dispatch::GuestCall)->BridgeResult<u32>{
        unsafe{call_guest_abi(p,call,GuestCallAbi::Stdcall)}
    }
    unsafe fn call_guest_abi(p:*mut NativeDispatch,call:&crate::dispatch::GuestCall,abi:GuestCallAbi)->BridgeResult<u32>{
        if !(unsafe{(&*p).memory.is_executable(call.target)}){
            return Err(format!("native callback target not executable: {:08x}",call.target).into());
        }
        let teb=unsafe{(&*p).active_teb};
        if callback_has_pending(p as usize,teb){
            return Err("pending native unwind across nested guest callback unsupported".into());
        }
        let boundary=current_stack_pointer();
        let _callback_frame=CallbackFrame::enter(p as usize,teb,call.target,
            boundary,CallbackKind::GuestAbi);
        let result=match (abi,call.arguments.as_slice()){
            (GuestCallAbi::Cdecl0,[])=>{
                let f:extern "C" fn()->u32=unsafe{std::mem::transmute(call.target)};
                f()
            }
            (GuestCallAbi::Cdecl1,[a])=>{
                let f:extern "C" fn(u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a)
            }
            (GuestCallAbi::Thiscall(ecx),[])=>{
                let f:extern "thiscall" fn(u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(ecx)
            }
            (GuestCallAbi::Thiscall(ecx),[a])=>{
                let f:extern "thiscall" fn(u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(ecx,*a)
            }
            (GuestCallAbi::Thiscall(ecx),[a,b])=>{
                let f:extern "thiscall" fn(u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(ecx,*a,*b)
            }
            (GuestCallAbi::Stdcall,[a,b])=>{
                let f:extern "stdcall" fn(u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a,*b)
            }
            (GuestCallAbi::Stdcall,[a,b,c])=>{
                let f:extern "stdcall" fn(u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a,*b,*c)
            }
            (GuestCallAbi::Stdcall,[a,b,c,d])=>{
                let f:extern "stdcall" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a,*b,*c,*d)
            }
            (GuestCallAbi::Stdcall,[a,b,c,d,e])=>{
                let target:extern "stdcall" fn(u32,u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                target(*a,*b,*c,*d,*e)
            }
            (GuestCallAbi::Stdcall,[a,b,c,d,e,f])=>{
                let target:extern "stdcall" fn(u32,u32,u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                target(*a,*b,*c,*d,*e,*f)
            }
            _=>return Err("unsupported native synchronous callback ABI".into()),
        };
        finish_guest_callback(result,&_callback_frame)
    }
    fn finish_guest_callback(result:u32,frame:&CallbackFrame)->BridgeResult<u32>{
        if let Some(pending)=frame.take_pending(){return Err(BridgeError::Unwind(pending));}
        Ok(result)
    }
