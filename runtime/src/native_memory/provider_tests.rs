#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_provider_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let a=d.memory.allocate(4).unwrap();
    let frame=d.memory.allocate(16).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_u32(a,41).unwrap();
    let cases=[("InterlockedDecrement",vec![a],40),("InterlockedExchange",vec![a,42],40),
        ("InterlockedCompareExchange",vec![a,43,42],42),("InterlockedExchangeAdd",vec![a,2],43),
        ("GetCurrentProcessId",vec![],1),("GetCurrentThreadId",vec![],1),
        ("GetCurrentProcess",vec![],u32::MAX),("GetCurrentThread",vec![],u32::MAX-1)];
    for (i,(name,args,expected)) in cases.into_iter().enumerate(){
        let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into()));
        assert!(d.approved(&identity),"{name}");
        d.bind(i as u32+1,identity,1).unwrap();
        for (j,arg) in args.into_iter().enumerate(){d.memory.write_u32(frame+4+j as u32*4,arg).unwrap();}
        assert_eq!(d.invoke(i as u32+1,frame,0).unwrap(),expected,"{name}");
    }
    assert_eq!(d.memory.read_u32(a).unwrap(),45);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_last_error_teb(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(65536).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,65536).unwrap();
    let frame=d.memory.allocate(8).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_u32(frame+4,123).unwrap();
    for (id,name) in [(1,"SetLastError"),(2,"GetLastError")]{
        d.bind(id,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.active_teb=Some(teb.base);
    d.invoke(1,frame,0).unwrap();
    assert_eq!(d.memory.read_u32(teb.base+0x34).unwrap(),123);
    d.memory.write_u32(teb.base+0x34,456).unwrap();
    assert_eq!(d.invoke(2,frame,0).unwrap(),456);
    d.active_teb=None;
    drop(teb);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_heap_provider_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let frame=d.memory.allocate(20).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    for (i,name) in ["HeapCreate","HeapAlloc","HeapReAlloc","HeapFree","HeapDestroy","GetVersion","GetOEMCP"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,frame:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(frame+4+i as u32*4,v).unwrap();}
        d.invoke(id,frame,0).unwrap()
    }
    let heap=call(&mut d,frame,1,&[0,0,0]);
    assert_ne!(heap,0);
    let p=call(&mut d,frame,2,&[heap,8,16]);
    assert_ne!(p,0);
    assert_eq!(d.memory.read_bytes(p,16).unwrap(),vec![0;16]);
    d.memory.write_u32(p,42).unwrap();
    let q=call(&mut d,frame,3,&[heap,8,p,32]);
    assert_ne!(q,0);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(d.memory.read_bytes(q+16,16).unwrap(),vec![0;16]);
    assert_eq!(call(&mut d,frame,4,&[heap,0,q]),1);
    assert!(d.memory.read_u32(q).is_err());
    assert_eq!(call(&mut d,frame,5,&[heap]),1);
    assert_eq!(call(&mut d,frame,6,&[]),0x08930005);
    assert_eq!(call(&mut d,frame,7,&[]),437);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_startup_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(65536).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,65536).unwrap();
    d.active_teb=Some(teb.base);
    let frame=d.memory.allocate(32).unwrap();
    let cs=d.memory.allocate(24).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    for (i,name) in ["TlsAlloc","TlsSetValue","TlsGetValue","TlsFree","InitializeCriticalSection","EnterCriticalSection","LeaveCriticalSection","DeleteCriticalSection","GetACP","GetStartupInfoA","GetModuleFileNameA"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    let index=call(&mut d,frame,1,&[]);
    assert!(index<64);
    assert_eq!(call(&mut d,frame,2,&[index,42]),1);
    assert_eq!(d.memory.read_u32(teb.base+0xe10+index*4).unwrap(),42);
    d.memory.write_u32(teb.base+0xe10+index*4,43).unwrap();
    assert_eq!(call(&mut d,frame,3,&[index]),43);
    assert_eq!(call(&mut d,frame,4,&[index]),1);
    assert_eq!(d.memory.read_u32(teb.base+0xe10+index*4).unwrap(),0);
    call(&mut d,frame,5,&[cs]);
    call(&mut d,frame,6,&[cs]);call(&mut d,frame,6,&[cs]);
    assert_eq!(d.memory.read_u32(cs+8).unwrap(),2);
    call(&mut d,frame,7,&[cs]);call(&mut d,frame,7,&[cs]);
    assert_eq!(d.memory.read_u32(cs+4).unwrap(),u32::MAX);
    call(&mut d,frame,8,&[cs]);
    assert_eq!(call(&mut d,frame,9,&[]),1252);
    let buf=d.memory.allocate(128).unwrap();
    call(&mut d,frame,10,&[buf]);
    assert_eq!(d.memory.read_u32(buf).unwrap(),68);
    d.register_image("recoil.exe","Recoil.exe",0x400000,true);
    assert_eq!(call(&mut d,frame,11,&[0,buf,128]),10);
    assert_eq!(d.memory.read_bytes(buf,11).unwrap(),b"Recoil.exe\0");
    d.active_teb=None;
    drop(teb);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_missing_import_trap(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let base=0x00b00000;
    d.memory.map_image(base,&vec![0;4096],&[1]).unwrap();
    let trap=d.install_missing(base).unwrap();
    assert_eq!(d.memory.read_u32(base).unwrap(),trap);
    assert_eq!(d.memory.read_bytes(trap,2).unwrap(),vec![0x0f,0x0b]);
    assert!(d.memory.write_u32(trap,0).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_dll_attach_abi(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let base=0x00c00000u32;
    let mut image=vec![0;4096];
    // Return hModule XOR reason XOR reserved; stdcall cleanup.
    image[..15].copy_from_slice(&[0x8b,0x44,0x24,4,0x33,0x44,0x24,8,0x33,0x44,0x24,12,0xc2,12,0]);
    d.memory.map_image(base,&image,&[5]).unwrap();
    d.probe_dll_attach(0x400000,"Recoil.exe",base,base).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_virtual_alloc_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(20).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (id,name) in [(1,"VirtualAlloc"),(2,"VirtualFree")]{
        d.bind(id,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    for (i,v) in [0,8192,0x3000,4].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    let p=d.invoke(1,f,0).unwrap();
    assert_ne!(p,0);
    assert_eq!(p&65535,0);
    assert_eq!(d.memory.read_u32(p).unwrap(),0);
    d.memory.write_u32(p+4096,42).unwrap();
    assert_eq!(unsafe{((p+4096) as *const u32).read()},42);
    for (i,v) in [p,0,0x8000].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    assert!(d.memory.read_u32(p).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_crt_stdio_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.register_image("recoil.exe","Recoil.exe",0x400000,true);
    let f=d.memory.allocate(12).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GetStdHandle","GetFileType","GetCommandLineA","GetCommandLineW","GetEnvironmentStringsW","FreeEnvironmentStringsW","GetModuleHandleA"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,(-10i32) as u32).unwrap();
    let h=d.invoke(1,f,0).unwrap();
    assert_ne!(h,u32::MAX);
    d.memory.write_u32(f+4,h).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),2);
    let p=d.invoke(3,f,0).unwrap();
    assert_eq!(d.memory.read_bytes(p,13).unwrap(),b"\"Recoil.exe\"\0");
    assert_eq!(d.invoke(3,f,0).unwrap(),p);
    let w=d.invoke(4,f,0).unwrap();
    assert_eq!(d.memory.read_bytes(w,2).unwrap(),vec![34,0]);
    let e=d.invoke(5,f,0).unwrap();
    assert_eq!(d.memory.read_bytes(e,4).unwrap(),vec![0;4]);
    d.memory.write_u32(f+4,e).unwrap();
    assert_eq!(d.invoke(6,f,0).unwrap(),1);
    d.memory.write_u32(f+4,0).unwrap();
    assert_eq!(d.invoke(7,f,0).unwrap(),0x400000);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_locale_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(36).unwrap();
    let src=d.memory.allocate(8).unwrap();
    let dst=d.memory.allocate(20).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GetStringTypeW","GetCPInfo","GetACP","MultiByteToWideChar"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_bytes(src,&[65,0,49,0]).unwrap();
    for (i,v) in [1,src,2,dst].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    assert_eq!(d.invoke(1,f,0).unwrap(),1);
    let flags=d.memory.read_u32(dst).unwrap();
    assert_ne!(flags&1,0);
    assert_ne!(flags&(4<<16),0);
    d.memory.write_u32(f+4,1252).unwrap();
    d.memory.write_u32(f+8,dst).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    assert_eq!(d.memory.read_u32(dst).unwrap(),1);
    assert_eq!(d.invoke(3,f,0).unwrap(),1252);
    d.memory.write_bytes(src,b"A\0").unwrap();
    for (i,v) in [1252,0,src,2,dst,10].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    assert_eq!(d.invoke(4,f,0).unwrap(),2);
    assert_eq!(d.memory.read_bytes(dst,4).unwrap(),vec![65,0,0,0]);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_exception_filter_registration(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.bind(1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("SetUnhandledExceptionFilter".into())),1).unwrap();
    for (next,previous) in [(0x78001e8a,0),(0x78002000,0x78001e8a),(0,0x78002000)]{
        d.memory.write_u32(f+4,next).unwrap();
        assert_eq!(d.invoke(1,f,0).unwrap(),previous);
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_error_mode_roundtrip(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.bind(1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("SetErrorMode".into())),1).unwrap();
    for (next,previous) in [(1,0),(3,1),(0,3)]{
        d.memory.write_u32(f+4,next).unwrap();
        assert_eq!(d.invoke(1,f,0).unwrap(),previous);
        assert_eq!(d.crt.error_mode,next);
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_local_fixed_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["LocalAlloc","LocalFree","LocalLock","LocalUnlock","LocalSize","LocalReAlloc"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[0x80,16]),0);
    let p=call(&mut d,f,1,&[0x40,16]);
    assert_ne!(p,0);
    assert_eq!(d.memory.read_bytes(p,16).unwrap(),vec![0;16]);
    assert_eq!(call(&mut d,f,3,&[p]),p);
    assert_eq!(call(&mut d,f,4,&[p]),0);
    assert_eq!(d.crt.last_error,158);
    assert_eq!(call(&mut d,f,5,&[p]),16);
    d.memory.write_u32(p,42).unwrap();
    assert_eq!(call(&mut d,f,6,&[p,32,0x80]),0);
    assert_eq!(d.memory.read_u32(p).unwrap(),42);
    let q=call(&mut d,f,6,&[p,32,0x42]);
    assert_ne!(q,0);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(d.memory.read_bytes(q+16,16).unwrap(),vec![0;16]);
    assert_eq!(call(&mut d,f,5,&[q]),32);
    assert!(d.memory.read_u32(p).is_err());
    assert_eq!(call(&mut d,f,2,&[q]),0);
    assert!(d.memory.read_u32(q).is_err());
    assert_eq!(call(&mut d,f,2,&[0]),0);
    assert_eq!(call(&mut d,f,5,&[q]),0);
    // Unknown pointers (including the caller's own stack) are not local blocks.
    assert_eq!(call(&mut d,f,2,&[f]),f);
    assert_eq!(call(&mut d,f,5,&[f]),0);
    // Fixed resize without relocation preserves address within committed pages.
    let fixed=call(&mut d,f,1,&[0,16]);
    d.memory.write_u32(fixed+8,0xdeadbeef).unwrap();
    assert_eq!(call(&mut d,f,6,&[fixed,8,0]),fixed);
    assert_eq!(call(&mut d,f,6,&[fixed,16,0x40]),fixed);
    assert_eq!(d.memory.read_u32(fixed+8).unwrap(),0);
    assert_eq!(call(&mut d,f,6,&[fixed,8192,0]),0);
    assert_eq!(call(&mut d,f,5,&[fixed]),16);
    assert_eq!(call(&mut d,f,2,&[fixed]),0);
    // Movable local handles retain identity across unlocked reallocations.
    let h=call(&mut d,f,1,&[0x42,16]);
    let p=call(&mut d,f,3,&[h]);
    assert_ne!(h,p);
    assert_ne!(p,0);
    d.memory.write_u32(p,42).unwrap();
    assert_eq!(call(&mut d,f,3,&[h]),p);
    assert_eq!(call(&mut d,f,4,&[h]),1);
    assert_eq!(call(&mut d,f,6,&[h,32,2]),0);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,6,&[h,32,0x42]),h);
    let q=call(&mut d,f,3,&[h]);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(call(&mut d,f,5,&[h]),32);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,2,&[h]),0);
    assert_eq!(call(&mut d,f,3,&[h]),0);
    // MFC slot table: fixed eight-byte allocation, then relocation permitted.
    let p=call(&mut d,f,1,&[0,8]);
    assert_ne!(p,0);
    d.memory.write_u32(p,0x12345678).unwrap();
    let q=call(&mut d,f,6,&[p,64,2]);
    assert_ne!(q,0);
    assert_eq!(d.memory.read_u32(q).unwrap(),0x12345678);
    assert_eq!(call(&mut d,f,5,&[q]),64);
    assert_eq!(call(&mut d,f,2,&[q]),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_global_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GlobalAlloc","GlobalFree","GlobalLock","GlobalUnlock","GlobalSize","GlobalReAlloc","GlobalHandle"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    // MFC42 requests GMEM_MOVEABLE | GMEM_SHARE during process attach.
    let shared=call(&mut d,f,1,&[0x2002,0x100]);
    assert_ne!(shared,0);
    let shared_ptr=call(&mut d,f,3,&[shared]);
    assert_ne!(shared_ptr,shared);
    assert_ne!(shared_ptr,0);
    assert_eq!(call(&mut d,f,4,&[shared]),0);
    assert_eq!(call(&mut d,f,6,&[shared,0x200,0x2002]),shared);
    assert_eq!(call(&mut d,f,5,&[shared]),0x200);
    assert_eq!(call(&mut d,f,2,&[shared]),0);
    let h=call(&mut d,f,1,&[0x42,16]);
    assert_ne!(h,0);
    let p=call(&mut d,f,3,&[h]);
    assert_ne!(p,h);
    assert_eq!(call(&mut d,f,7,&[p]),h);
    assert_eq!(call(&mut d,f,7,&[0]),0);
    assert_eq!(d.crt.last_error,6);
    assert_eq!(d.memory.read_bytes(p,16).unwrap(),vec![0;16]);
    d.memory.write_u32(p,42).unwrap();
    assert_eq!(call(&mut d,f,3,&[h]),p);
    assert_eq!(call(&mut d,f,4,&[h]),1);
    assert_eq!(call(&mut d,f,6,&[h,32,0x42]),0);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,6,&[h,32,0x42]),h);
    let q=call(&mut d,f,3,&[h]);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(call(&mut d,f,5,&[h]),32);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,2,&[h]),0);
    assert_eq!(call(&mut d,f,3,&[h]),0);
    let fixed=call(&mut d,f,1,&[0x40,8]);
    assert_ne!(fixed,0);
    assert_eq!(call(&mut d,f,3,&[fixed]),fixed);
    assert_eq!(call(&mut d,f,7,&[fixed]),fixed);
    assert_eq!(call(&mut d,f,2,&[fixed]),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_seh_record_and_chain(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let stack=d.memory.allocate(4096).unwrap();
    let teb=d.memory.allocate(4096).unwrap();
    d.memory.write_u32(teb,stack).unwrap();
    d.memory.write_u32(teb+4,stack+4096).unwrap();
    d.memory.write_u32(teb+8,stack).unwrap();
    d.memory.write_u32(stack,stack+8).unwrap();
    d.memory.write_u32(stack+4,0x401000).unwrap();
    d.memory.write_u32(stack+8,u32::MAX).unwrap();
    d.memory.write_u32(stack+12,0x402000).unwrap();
    assert_eq!(d.seh_chain(teb).unwrap(),vec![(stack,0x401000),(stack+8,0x402000)]);
    d.memory.write_u32(stack+8,stack).unwrap();
    assert!(d.seh_chain(teb).is_err());
    d.memory.write_u32(stack+16,0x19930520).unwrap();
    let r=d.exception_record(0xe06d7363,1,0x403000,1,stack+16).unwrap();
    assert_eq!(&r[..6],&[0xe06d7363,1,0,0x403000,1,0x19930520]);
    assert!(d.exception_record(1,0,0,1,0).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cpp_metadata(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let p=d.memory.allocate(256).unwrap();
    d.memory.write_u32(p+12,p+32).unwrap();
    d.memory.write_u32(p+32,1).unwrap();
    d.memory.write_u32(p+36,p+64).unwrap();
    d.memory.write_u32(p+68,p+96).unwrap();
    d.memory.write_bytes(p+104,b".?AVCMemoryException@@\0").unwrap();
    assert_eq!(d.cpp_exception_types(p).unwrap(),vec![".?AVCMemoryException@@".to_string()]);
    d.memory.write_u32(p+32,65).unwrap();
    assert!(d.cpp_exception_types(p).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_fs_chain_survives_dispatch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let base=0x00e90000u32;
    let mut image=vec![0;8192];
    // Push sentinel and handler, publish registration, call provider, read FS head, restore.
    let code=[0x68,0,0,0x40,0,0x6a,0xff,0x64,0x89,0x25,0,0,0,0,0xff,0x15,0,0,0,0,0x64,0xa1,0,0,0,0,0x64,0xc7,0x05,0,0,0,0,0xff,0xff,0xff,0xff,0x83,0xc4,8,0xc3];
    image[..code.len()].copy_from_slice(&code);
    image[16..20].copy_from_slice(&(base+4096).to_le_bytes());
    d.memory.map_image(base,&image,&[5,1]).unwrap();
    d.install(1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("GetCurrentProcessId".into())),bridge::address(),base+4096).unwrap();
    let head=unsafe{bridge::run_with_teb(&mut d,base,stack+1024*1024,&teb)}.unwrap();
    assert!(head>=stack && head<stack+1024*1024);
    assert_eq!(d.memory.read_u32(teb.base).unwrap(),u32::MAX);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_user32_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    let p=d.memory.allocate(32).unwrap();
    d.memory.write_bytes(p,b"AfxWndProc\0").unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["RegisterWindowMessageA","RegisterClipboardFormatA","GetSystemMetrics","LoadCursorA","LoadIconA"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("user32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,p).unwrap();
    let msg=d.invoke(1,f,0).unwrap();
    assert!((0xc000..=0xffff).contains(&msg));
    assert_eq!(d.invoke(1,f,0).unwrap(),msg);
    let fmt=d.invoke(2,f,0).unwrap();
    assert!((0xc000..=0xffff).contains(&fmt));
    assert_eq!(d.invoke(2,f,0).unwrap(),fmt);
    d.memory.write_u32(f+4,0).unwrap();
    assert_eq!(d.invoke(1,f,0).unwrap(),0);
    assert!(d.invoke(3,f,0).unwrap()>0);
    d.memory.write_u32(f+8,32512).unwrap();
    assert_ne!(d.invoke(4,f,0).unwrap(),0);
    assert_ne!(d.invoke(5,f,0).unwrap(),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_screen_dc_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(24).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,(dll,name)) in [("user32.dll","GetDC"),("user32.dll","ReleaseDC"),("gdi32.dll","GetDeviceCaps"),("user32.dll","GetSysColor"),("user32.dll","GetSysColorBrush"),("gdi32.dll","GetSystemPaletteEntries")].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new(dll,ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,0).unwrap();
    let dc=d.invoke(1,f,0).unwrap();
    assert_ne!(dc,0);
    d.memory.write_u32(f+4,dc).unwrap();
    d.memory.write_u32(f+8,12).unwrap();
    assert_eq!(d.invoke(3,f,0).unwrap(),32);
    d.memory.write_u32(f+8,14).unwrap();
    assert_eq!(d.invoke(3,f,0).unwrap(),1);
    d.memory.write_u32(f+4,0).unwrap();
    d.memory.write_u32(f+8,dc).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    d.memory.write_u32(f+4,dc).unwrap();
    d.memory.write_u32(f+8,12).unwrap();
    assert_eq!(d.invoke(3,f,0).unwrap(),0);
    d.memory.write_u32(f+4,5).unwrap();
    assert_eq!(d.invoke(4,f,0).unwrap(),0xffffff);
    let brush=d.invoke(5,f,0).unwrap();
    assert_ne!(brush,0);
    assert_eq!(d.invoke(5,f,0).unwrap(),brush);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cursor_queries(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    let p=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GetCursorPos","SetCursorPos","GetDesktopWindow","GetFocus","GetActiveWindow"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("user32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,(-12i32) as u32).unwrap();
    d.memory.write_u32(f+8,34).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    d.memory.write_u32(f+4,p).unwrap();
    assert_eq!(d.invoke(1,f,0).unwrap(),1);
    assert_eq!(d.memory.read_u32(p).unwrap(),(-12i32) as u32);
    assert_eq!(d.memory.read_u32(p+4).unwrap(),34);
    d.memory.write_u32(f+4,0).unwrap();
    assert_eq!(d.invoke(1,f,0).unwrap(),0);
    assert_ne!(d.invoke(3,f,0).unwrap(),0);
    assert_eq!(d.invoke(4,f,0).unwrap(),d.invoke(5,f,0).unwrap());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_multimedia_and_gdi_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    register_bootstrap_winmm(&mut registry).unwrap();
    register_bootstrap_dsound(&mut registry).unwrap();
    register_bootstrap_ole32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,(dll,name)) in [
        ("kernel32.dll","QueryPerformanceFrequency"),
        ("kernel32.dll","QueryPerformanceCounter"),
        ("winmm.dll","timeGetTime"),
        ("winmm.dll","auxGetNumDevs"),
        ("ole32.dll","CoInitialize"),
        ("ole32.dll","CoUninitialize"),
        ("gdi32.dll","CreateCompatibleDC"),
        ("gdi32.dll","CreateCompatibleBitmap"),
        ("gdi32.dll","GetObjectA"),
        ("gdi32.dll","DeleteObject"),
        ("gdi32.dll","DeleteDC"),
    ].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new(dll,ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.bind(12,ImportIdentity::new("dsound.dll",ImportSymbol::Ordinal(1)),1).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(24).unwrap();
    d.memory.write_u32(f,1).unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[out]),1);
    assert_eq!(d.memory.read_u32(out).unwrap(),10_000_000);
    assert_eq!(call(&mut d,f,2,&[out]),1);
    let before=u64::from_le_bytes(d.memory.read_bytes(out,8).unwrap().try_into().unwrap());
    assert_eq!(call(&mut d,f,2,&[out]),1);
    assert!(u64::from_le_bytes(d.memory.read_bytes(out,8).unwrap().try_into().unwrap())>=before);
    let ms=call(&mut d,f,3,&[]);
    assert!(call(&mut d,f,3,&[]).wrapping_sub(ms)<1000);
    assert_eq!(call(&mut d,f,4,&[]),0);
    assert_eq!(call(&mut d,f,5,&[0]),0);
    assert_eq!(call(&mut d,f,5,&[0]),1);
    assert_eq!(call(&mut d,f,6,&[]),0);
    assert_eq!(call(&mut d,f,6,&[]),0);
    let dc=call(&mut d,f,7,&[0]);
    assert_ne!(dc,0);
    let bitmap=call(&mut d,f,8,&[dc,4,2]);
    assert_ne!(bitmap,0);
    assert_eq!(call(&mut d,f,9,&[bitmap,24,out]),24);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),4);
    assert_eq!(d.memory.read_u32(out+8).unwrap(),2);
    let pixels=d.memory.read_u32(out+20).unwrap();
    assert_eq!(d.memory.read_bytes(pixels,32).unwrap(),vec![0;32]);
    assert_eq!(call(&mut d,f,10,&[bitmap]),1);
    assert!(d.memory.read_u32(pixels).is_err());
    assert_eq!(call(&mut d,f,11,&[dc]),1);
    d.memory.write_u32(out,0xdeadbeef).unwrap();
    assert_eq!(call(&mut d,f,12,&[0,out,0]),0x80004005);
    assert_eq!(d.memory.read_u32(out).unwrap(),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_window_creation_reenters_provider(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let class=d.memory.allocate(40).unwrap();
    let name=d.memory.allocate(8).unwrap();
    d.memory.write_bytes(name,b"Native\0").unwrap();
    let def=d.bind(1,ImportIdentity::new("user32.dll",ImportSymbol::Name("DefWindowProcA".into())),bridge_address()).unwrap();
    let def=d.memory.map_thunks(&def).unwrap();
    // Forward all four WndProc arguments into a nested imported stdcall.
    let mut wndproc=vec![];
    for _ in 0..4{wndproc.extend_from_slice(&[0xff,0x74,0x24,0x10]);}
    wndproc.push(0xb8);
    wndproc.extend_from_slice(&def.to_le_bytes());
    wndproc.extend_from_slice(&[0xff,0xd0,0xc2,0x10,0]);
    let wndproc=d.memory.map_thunks(&wndproc).unwrap();
    d.memory.write_u32(class+4,wndproc).unwrap();
    d.memory.write_u32(class+36,name).unwrap();
    d.bind(2,ImportIdentity::new("user32.dll",ImportSymbol::Name("RegisterClassA".into())),bridge_address()).unwrap();
    let f=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.memory.write_u32(f+4,class).unwrap();
    let atom=d.invoke(2,f,0).unwrap();
    assert_ne!(atom,0);
    let create=d.bind(3,ImportIdentity::new("user32.dll",ImportSymbol::Name("CreateWindowExA".into())),bridge_address()).unwrap();
    let create=d.memory.map_thunks(&create).unwrap();
    let mut wrapper=vec![];
    for arg in [0u32,atom,name,0,0,0,64,64,0,0,0,0].into_iter().rev(){
        wrapper.push(0x68);
        wrapper.extend_from_slice(&arg.to_le_bytes());
    }
    wrapper.push(0xb8);
    wrapper.extend_from_slice(&create.to_le_bytes());
    wrapper.extend_from_slice(&[0xff,0xd0,0xc3]);
    let entry=d.memory.map_thunks(&wrapper).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    let hwnd=unsafe{bridge::run(&mut d,entry,stack+1024*1024)}.unwrap();
    assert_ne!(hwnd,0);
    assert_eq!(d.crt.window_proc.get(&hwnd),Some(&wndproc));
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_message_queue_without_synthetic_input(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,name) in ["PeekMessageA","GetMessageA","PostMessageA","TranslateMessage","PostQuitMessage"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("user32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let hwnd=0x1234;
    d.crt.window_proc.insert(hwnd,0x401000);
    let f=d.memory.allocate(32).unwrap();
    let msg=d.memory.allocate(28).unwrap();
    d.memory.write_u32(f,1).unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[msg,0,0,0,1]),0);
    assert_eq!(call(&mut d,f,3,&[hwnd,0x100,0x41,1]),1);
    assert_eq!(call(&mut d,f,1,&[msg,hwnd,0x101,0x102,0]),0);
    assert_eq!(call(&mut d,f,1,&[msg,hwnd,0,0,0]),1);
    assert_eq!(d.crt.message_queue.len(),1);
    assert_eq!(call(&mut d,f,1,&[msg,hwnd,0,0,1]),1);
    assert_eq!(d.memory.read_u32(msg+4).unwrap(),0x100);
    assert_eq!(call(&mut d,f,4,&[msg]),1);
    assert_eq!(call(&mut d,f,2,&[msg,0,0,0]),1);
    assert_eq!(d.memory.read_u32(msg+4).unwrap(),0x102);
    assert_eq!(d.memory.read_u32(msg+8).unwrap(),0x41);
    assert_eq!(call(&mut d,f,5,&[7]),0);
    assert_eq!(call(&mut d,f,2,&[msg,hwnd,0x100,0x101]),0);
    assert_eq!(d.memory.read_u32(msg+4).unwrap(),0x12);
    assert_eq!(d.memory.read_u32(msg+8).unwrap(),7);
    assert!(d.crt.message_queue.is_empty());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_pointer_probes_check_guest_permissions_without_mutation(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (id,name) in [(1,"IsBadReadPtr"),(2,"IsBadWritePtr"),(3,"IsBadCodePtr")]{
        let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into()));
        assert!(d.approved(&identity));
        d.bind(id,identity,bridge_address()).unwrap();
    }
    let stack=d.memory.allocate(32).unwrap();
    let data=d.memory.allocate(8).unwrap();
    d.memory.write_u32(data,0x12345678).unwrap();
    let code=d.memory.map_thunks(&[0xc3]).unwrap();
    let call=|d:&mut NativeDispatch,id:u32,address:u32,size:u32|{
        d.memory.write_u32(stack,1).unwrap();
        d.memory.write_u32(stack+4,address).unwrap();
        d.memory.write_u32(stack+8,size).unwrap();
        d.invoke(id,stack,0).unwrap()
    };
    assert_eq!(call(&mut d,1,data,8),0);
    assert_eq!(call(&mut d,2,data,8),0);
    assert_eq!(call(&mut d,1,data+7,2),1);
    assert_eq!(call(&mut d,1,0,0),0);
    assert_eq!(call(&mut d,2,0,1),1);
    assert_eq!(call(&mut d,1,u32::MAX,2),1);
    assert_eq!(call(&mut d,1,code,1),0);
    assert_eq!(call(&mut d,2,code,1),1);
    assert_eq!(call(&mut d,3,code,0),0);
    assert_eq!(call(&mut d,3,data,0),1);
    assert_eq!(d.memory.read_u32(data).unwrap(),0x12345678);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_com_vtables_are_executable_and_dispatch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_dsound(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.prepare_com_thunks().unwrap();
    let audio_table=d.memory.allocate((DSOUND_METHOD_COUNT+DSBUFFER_METHOD_COUNT) as u32*4).unwrap();
    for (slot,provider) in (0..DSOUND_METHOD_COUNT).map(dsound_method_provider_address)
        .chain((0..DSBUFFER_METHOD_COUNT).map(dsbuffer_method_provider_address)).enumerate(){
        let address=audio_table+slot as u32*4;
        d.memory.write_provider_pointer(address,provider).unwrap();
        let thunk=d.memory.read_u32(address).unwrap();
        assert_ne!(thunk,provider);
        assert!(d.memory.is_executable(thunk));
    }

    d.bind(1,ImportIdentity::new("ddraw.dll",ImportSymbol::Name("DirectDrawCreate".into())),bridge_address()).unwrap();
    d.bind(2,ImportIdentity::new("dinput.dll",ImportSymbol::Name("DirectInputCreateA".into())),bridge_address()).unwrap();
    let out=d.memory.allocate(4).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    d.memory.write_u32(f,1).unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    fn method(d:&mut NativeDispatch,stack:u32,object:u32,index:u32,args:&[u32])->u32{
        let table=d.memory.read_u32(object).unwrap();
        let target=d.memory.read_u32(table+4*index).unwrap();
        assert!(d.memory.is_executable(target));
        let mut code=Vec::new();
        for arg in args.iter().rev().copied().chain(std::iter::once(object)){
            code.push(0x68);
            code.extend_from_slice(&arg.to_le_bytes());
        }
        code.push(0xb8);
        code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0,0xc3]);
        let wrapper=d.memory.map_thunks(&code).unwrap();
        unsafe{bridge::run(d,wrapper,stack)}.unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[0,out,0]),0);
    let draw=d.memory.read_u32(out).unwrap();
    let table=d.memory.read_u32(draw).unwrap();
    for i in 0..DDRAW_METHOD_COUNT{
        let target=d.memory.read_u32(table+i as u32*4).unwrap();
        assert_ne!(target,ddraw_method_provider_address(i));
        assert!(d.memory.is_executable(target));
    }
    assert_eq!(method(&mut d,stack,draw,1,&[]),2);
    let iid=d.memory.allocate(16).unwrap();
    d.memory.write_bytes(iid,&[0xe0,0xf3,0xa6,0xb3,0x43,0x2b,0xcf,0x11,0xa2,0xde,0,0xaa,0,0xb9,0x33,0x56]).unwrap();
    assert_eq!(method(&mut d,stack,draw,0,&[iid,out]),0);
    let draw2=d.memory.read_u32(out).unwrap();
    assert_ne!(draw2,draw);
    assert_eq!(method(&mut d,stack,draw2,2,&[]),0);
    assert_eq!(method(&mut d,stack,draw,2,&[]),1);
    assert_eq!(method(&mut d,stack,draw,2,&[]),0);
    assert!(d.memory.read_u32(draw).is_err());
    assert_eq!(call(&mut d,f,2,&[0,0x500,out,0]),0);
    let input=d.memory.read_u32(out).unwrap();
    assert_eq!(method(&mut d,stack,input,1,&[]),2);
    assert_eq!(method(&mut d,stack,input,2,&[]),1);
    assert_eq!(method(&mut d,stack,input,2,&[]),0);
    assert!(d.memory.read_u32(input).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="d3d2-prototype"))]
#[test]
fn native_memory_d3d2_root_vtable_calls_and_retirement(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.prepare_com_thunks().unwrap();
    let kinds=[crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,
        crate::d3d2::ObjectKind::Texture,crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material];
    let bases=kinds.map(|kind|d.registry.target_address(&ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_D3D2_{kind:?}_0")))).unwrap());
    let mut adapter=crate::d3d2::GuestAdapter::new(bases).unwrap();
    let out=d.memory.allocate(4).unwrap();
    assert_eq!(adapter.create_root_output(&mut d.memory,out).unwrap(),0);
    d.crt.d3d2=Some(adapter);
    let root=d.memory.read_u32(out).unwrap();
    let table=d.memory.read_u32(root).unwrap();
    for slot in 0..kinds[0].argument_counts().len(){
        let ptr=d.memory.read_u32(table+slot as u32*4).unwrap();
        assert_ne!(ptr,bases[0]+slot as u32*4);
        assert!(d.memory.is_executable(ptr));
    }
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    let mut method=|slot:u32|{
        let target=d.memory.read_u32(table+slot*4).unwrap();
        let mut code=vec![0x68];
        code.extend_from_slice(&root.to_le_bytes());
        code.push(0xb8);
        code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0,0xc3]);
        let wrapper=d.memory.map_thunks(&code).unwrap();
        unsafe{bridge::run(&mut d,wrapper,stack)}.unwrap()
    };
    assert_eq!(method(1),2);
    assert_eq!(method(2),1);
    assert_eq!(method(2),0);
    assert!(d.memory.read_u32(root).is_err());
    assert!(d.memory.read_u32(table).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_game_entry_reuses_attach_teb(){
    use crate::dispatch::GuestCallRegistry;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    // Synthetic DLL routine sets FS:[34h] and returns TRUE, stdcall with 3 args.
    let attach=d.memory.map_thunks(&[0x64,0xc7,0x05,0x34,0,0,0,0x78,0x56,0x34,0x12,0xb8,1,0,0,0,0xc2,12,0]).unwrap();
    let entry=d.memory.map_thunks(&[0x64,0xa1,0x34,0,0,0,0xc3]).unwrap();
    assert_eq!(d.probe_game_entry(0x400000,"C:\\Recoil.exe",&[(0x500000,attach)],entry).unwrap(),0x12345678);
    assert!(d.probe_game_entry(0x400000,"C:\\Recoil.exe",&[],0x1234).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_reads_user_asset_through_file_provider(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let root=std::env::temp_dir().join(format!("recoil-native-assets-{}",std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("native-asset-fixture.bin"),b"native").unwrap();
    d.set_asset_root(root.clone());
    for (i,name) in ["CreateFileA","ReadFile","GetFileSize","SetFilePointer","CloseHandle"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let frame=d.memory.allocate(32).unwrap();
    let path=d.memory.allocate(64).unwrap();
    let out=d.memory.allocate(16).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_bytes(path,b"C:\\NATIVE-ASSET-FIXTURE.BIN\0").unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    let file=call(&mut d,frame,1,&[path,0x80000000,1,0,3,0,0]);
    assert_ne!(file,u32::MAX);
    assert_eq!(call(&mut d,frame,3,&[file,0]),6);
    assert_eq!(call(&mut d,frame,4,&[file,2,0,0]),2);
    assert_eq!(call(&mut d,frame,2,&[file,out,4,out+8,0]),1);
    assert_eq!(d.memory.read_bytes(out,4).unwrap(),b"tive".to_vec());
    assert_eq!(d.memory.read_u32(out+8).unwrap(),4);
    assert_eq!(call(&mut d,frame,5,&[file]),1);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_primary_frame_uses_existing_rgb565_conversion(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let pixels=d.memory.allocate(4).unwrap();
    d.memory.write_bytes(pixels,&[0,0xf8,0x1f,0]).unwrap();
    let handle=0x1234;
    d.crt.ddraw.primary=handle;
    d.crt.ddraw.surfaces.insert(handle,DdrawSurface{
        width:2,height:1,pitch:4,bpp:16,
        pixel_format:DdrawPixelFormat{flags:0x40,bit_count:16,red_mask:0xf800,green_mask:0x07e0,blue_mask:0x001f,alpha_mask:0},
        caps:0,caps2:0,pixels,locked:false,lost:false,attached:vec![],palette:0,
        src_color_key:None,dest_color_key:None,is_primary:true,dc_count:0,
    });
    let (width,height,frame)=NativeDispatch::primary_frame(&d.crt,&d.memory).unwrap().unwrap();
    assert_eq!((width,height),(2,1));
    assert_eq!(frame,vec![0,0,255,255,255,0,0,255]);
    d.crt.ddraw.surfaces.get_mut(&handle).unwrap().locked=true;
    assert!(NativeDispatch::primary_frame(&d.crt,&d.memory).unwrap().is_none());
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn installed_indeo_static_import_inventory_is_admitted(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    register_bootstrap_winmm(&mut registry).unwrap();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_bootstrap_ole32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let d=NativeDispatch::new(registry);
    // API-name metadata only, from user-supplied installer codec PE imports.
    // No DLL, executable fixture or copied resources are needed for this test.
    let modules:&[(&str,&[&str])]=&[
        ("WINMM.dll",&[
            "DefDriverProc","timeGetTime",
        ]),
        ("KERNEL32.dll",&[
            "GetSystemDirectoryA","GlobalUnlock","GlobalHandle","MapViewOfFile","CreateFileMappingA",
            "OpenFileMappingA","GlobalReAlloc","UnmapViewOfFile","CloseHandle","CreateSemaphoreA",
            "WaitForSingleObject","ReleaseSemaphore","OutputDebugStringA","Sleep","GetLastError",
            "GetSystemInfo","FreeLibrary","GetProcAddress","LoadLibraryA","GetModuleHandleA",
            "WritePrivateProfileStringA","GetVersion","GlobalAlloc","GlobalFree","GetModuleFileNameA",
            "InitializeCriticalSection","DeleteCriticalSection","InterlockedIncrement","InterlockedDecrement",
            "VirtualAlloc","VirtualFree","WideCharToMultiByte","GetACP","GetCurrentThreadId","GetVersionExA",
            "DisableThreadLibraryCalls","lstrlenA","GetShortPathNameA","LocalHandle","RtlUnwind",
            "GetCommandLineA","TlsSetValue","TlsAlloc","IsBadReadPtr","GlobalLock","TlsGetValue",
            "RaiseException","ExitProcess","HeapFree","TerminateProcess","GetCurrentProcess","SetHandleCount",
            "GetStdHandle","GetFileType","GetStartupInfoA","GetCPInfo","GetOEMCP","FreeEnvironmentStringsA",
            "FreeEnvironmentStringsW","GetEnvironmentStrings","GetEnvironmentStringsW","HeapDestroy",
            "HeapCreate","WriteFile","SetUnhandledExceptionFilter","IsBadWritePtr","IsBadCodePtr","LocalAlloc",
            "LCMapStringA","LCMapStringW","GetStringTypeA","GetStringTypeW","GetLocaleInfoA","GetLocaleInfoW",
            "FlushFileBuffers","SetStdHandle","SetFilePointer","LocalLock","MultiByteToWideChar",
            "QueryPerformanceCounter","QueryPerformanceFrequency","FindResourceA","LoadResource",
            "LockResource","FreeResource","EnterCriticalSection","LeaveCriticalSection","LocalUnlock",
            "LocalFree","TlsFree","SetLastError","HeapAlloc",
        ]),
        ("USER32.dll",&[
            "GetDesktopWindow","BeginPaint","PostMessageA","wsprintfA","SendMessageA","EnableWindow",
            "GetDlgItem","SetWindowTextA","WinHelpA","ShowWindow","SetFocus","MessageBoxA","SetWindowPos",
            "OffsetRect","MapWindowPoints","GetClientRect","CheckRadioButton","IsRectEmpty",
            "CreateDialogParamA","MoveWindow","InvalidateRect","DestroyWindow","DefWindowProcA","LoadStringW",
            "LoadBitmapA","GetWindowRect","EndPaint","SetDlgItemTextA","EndDialog","GetDC","ReleaseDC",
            "SetDlgItemInt","CheckDlgButton","GetFocus","GetDlgCtrlID","IsDlgButtonChecked","GetDlgItemInt",
            "GetWindowLongA","SetWindowLongA","wvsprintfA","DialogBoxParamA","LoadStringA",
        ]),
        ("GDI32.dll",&[
            "DeleteDC","SelectObject","CreateCompatibleDC","GetObjectA","GetSystemPaletteEntries","BitBlt",
        ]),
        ("ADVAPI32.dll",&[
            "RegCreateKeyExA","RegSetValueA","RegCloseKey","RegOpenKeyExA","RegSetValueExA","RegDeleteKeyA",
            "RegQueryValueExA","RegQueryValueA","RegOpenKeyA","RegCreateKeyA","RegDeleteValueA",
            "RegEnumKeyExA",
        ]),
        ("ole32.dll",&[
            "CoCreateInstance","CoTaskMemAlloc","CoUninitialize","CoFreeUnusedLibraries","CoInitialize",
            "CoTaskMemFree","StringFromGUID2",
        ]),
    ];
    assert_eq!(modules.iter().map(|(_,names)|names.len()).sum::<usize>(),161);
    for &(module,names) in modules{
        for &name in names{
            let identity=ImportIdentity::new(module,ImportSymbol::Name(name.into()));
            assert!(d.approved(&identity),"missing native Indeo provider: {module}!{name}");
        }
    }
}
