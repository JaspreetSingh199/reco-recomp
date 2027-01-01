    thread_local! {static ACTIVE:Cell<*mut NativeDispatch>=const{Cell::new(std::ptr::null_mut())};}
    // Track synchronous guest calls by TEB, not host thread alone: guest
    // fibers can suspend and resume in a different global nesting order.
    thread_local! {
        static CALLBACK_FRAMES: std::cell::RefCell<Vec<(usize,Option<u32>,u32)>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    struct CallbackFrame(usize,Option<u32>,u32);
    impl CallbackFrame {
        fn enter(dispatch:usize,teb:Option<u32>,target:u32)->Self {
            CALLBACK_FRAMES.with(|frames|frames.borrow_mut().push((dispatch,teb,target)));
            Self(dispatch,teb,target)
        }
    }
    impl Drop for CallbackFrame {
        fn drop(&mut self){
            CALLBACK_FRAMES.with(|frames|{
                let mut frames=frames.borrow_mut();
                if let Some(index)=frames.iter().rposition(|f|f.0==self.0&&f.1==self.1){
                    debug_assert_eq!(frames[index].2,self.2);
                    frames.remove(index);
                }
            });
        }
    }
    // Callers validate the handler address and registration before entry.
    unsafe fn call_seh_handler(p:*mut NativeDispatch,handler:u32,args:[u32;4])->u32{
        let _frame=CallbackFrame::enter(p as usize,unsafe{(&*p).active_teb},handler);
        let f:extern "C" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(handler)};
        f(args[0],args[1],args[2],args[3])
    }
    #[test]
    fn callback_frames_isolate_dispatchers_and_recursive_targets(){
        let a=CallbackFrame::enter(1,Some(10),100);
        let b=CallbackFrame::enter(2,Some(10),100);
        let nested=CallbackFrame::enter(1,Some(10),100);
        drop(nested);
        drop(a);
        CALLBACK_FRAMES.with(|f|assert_eq!(&*f.borrow(),&[(2,Some(10),100)]));
        drop(b);
        CALLBACK_FRAMES.with(|f|assert!(f.borrow().is_empty()));
    }
    #[test]
    fn callback_frames_allow_interleaved_guest_threads(){
        let a=CallbackFrame::enter(1,Some(10),100);
        let b=CallbackFrame::enter(1,Some(20),200);
        let nested=CallbackFrame::enter(1,Some(10),300);
        drop(nested);
        drop(a);
        CALLBACK_FRAMES.with(|f|assert_eq!(&*f.borrow(),&[(1,Some(20),200)]));
        drop(b);
        CALLBACK_FRAMES.with(|f|assert!(f.borrow().is_empty()));
    }
    #[derive(Clone,Copy)]
    enum GuestCallAbi { Stdcall, Cdecl0, Cdecl1, Thiscall(u32) }
    // Call only validated synchronous guest procedures/hooks.
    // No Rust reference to the dispatcher may live across a guest call,
    // because the guest can reenter this bridge via an imported provider.
    unsafe fn call_guest(p:*mut NativeDispatch,call:&crate::dispatch::GuestCall)->Result<u32,String>{
        unsafe{call_guest_abi(p,call,GuestCallAbi::Stdcall)}
    }
    unsafe fn call_guest_abi(p:*mut NativeDispatch,call:&crate::dispatch::GuestCall,abi:GuestCallAbi)->Result<u32,String>{
        if !(unsafe{(&*p).memory.is_executable(call.target)}){
            return Err(format!("native callback target not executable: {:08x}",call.target));
        }
        let _callback_frame=CallbackFrame::enter(p as usize,unsafe{(&*p).active_teb},call.target);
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
        Ok(result)
    }
