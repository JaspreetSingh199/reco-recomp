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

