#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_real_provider_roundtrip() {
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut crt=CrtState::default();
    let mut memory=live::LiveMemory::default();
    let address=memory.allocate(4).unwrap();
    memory.write_u32(address,41).unwrap();
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    let target=registry.target_address(&identity).unwrap();
    let frame=GuestCallFrame{return_address:1,ecx:0,argument_base:0,arguments:vec![address]};
    let result=registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut memory).unwrap();
    assert_eq!(result,ProviderReturn::U32(42));
    assert_eq!(unsafe{(address as *const u32).read()},42);
    memory.free(address).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_thunk_provider_roundtrip() {
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    use std::cell::RefCell;
    use std::ffi::c_void;
    struct Context { registry:GuestCallRegistry, crt:CrtState, memory:live::LiveMemory }
    thread_local! { static CTX:RefCell<Option<Context>>=const{RefCell::new(None)}; }
    extern "C" fn dispatch(id:u32,frame:*const u32,ecx:u32)->u32 {
        if id!=1 || frame.is_null(){return 0;}
        // Test-only trusted frame from our generated thunk.
        let result=std::panic::catch_unwind(||CTX.with(|cell|{
            let mut guard=cell.borrow_mut();
            let c=guard.as_mut().unwrap();
            let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
            let target=c.registry.target_address(&identity).unwrap();
            let f=GuestCallFrame{return_address:unsafe{frame.read()},ecx,
                argument_base:unsafe{frame.add(1)} as u32,arguments:vec![unsafe{frame.add(1).read()}]};
            match c.registry.invoke_with_io(&identity,target,&f,&mut c.crt,&mut c.memory){
                Ok(ProviderReturn::U32(v))=>v,_=>0,
            }
        }));
        result.unwrap_or(0)
    }
    unsafe extern "C" {
        fn mmap(a:*mut c_void,n:usize,p:i32,f:i32,fd:i32,o:i32)->*mut c_void;
        fn mprotect(a:*mut c_void,n:usize,p:i32)->i32;
        fn munmap(a:*mut c_void,n:usize)->i32;
    }
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut memory=live::LiveMemory::default();
    let address=memory.allocate(4).unwrap();
    memory.write_u32(address,41).unwrap();
    CTX.with(|c|*c.borrow_mut()=Some(Context{registry,crt:CrtState::default(),memory}));
    let code=emit_provider_thunk(1,dispatch as *const () as u32,CallingConvention::Stdcall{argument_count:1}).unwrap();
    unsafe {
        let p=mmap(std::ptr::null_mut(),4096,3,0x22,-1,0);
        assert_ne!(p as usize,usize::MAX);
        std::ptr::copy_nonoverlapping(code.as_ptr(),p.cast::<u8>(),code.len());
        assert_eq!(mprotect(p,4096,5),0);
        let call:extern "stdcall" fn(u32)->u32=std::mem::transmute(p);
        for expected in 42..142 {assert_eq!(call(address),expected);}
        assert_eq!((address as *const u32).read(),141);
        assert_eq!(munmap(p,4096),0);
    }
    CTX.with(|c|*c.borrow_mut()=None);
}

