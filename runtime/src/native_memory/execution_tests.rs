#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_exception_integer_context_layout(){
    let saved=[1,2,3,4,5,6,7,8,0x202];
    let context=native_exception_context(saved,0x401234,0x1000,0x23,0x2b).unwrap();
    let word=|off:usize|u32::from_le_bytes(context[off..off+4].try_into().unwrap());
    assert_eq!(context.len(),716);
    assert_eq!(word(0),0x10003);
    assert_eq!((word(156),word(160),word(164),word(168),word(172),word(176),word(180)),(1,2,5,6,7,8,3));
    assert_eq!((word(184),word(188),word(192),word(196),word(200)),(0x401234,0x23,0x202,0x1014,0x2b));
    let code=emit_exception_thunk(1,2).unwrap();
    assert_eq!(&code[..2],&[0x9c,0x60]);
    assert_eq!(&code[code.len()-5..],&[0x61,0x9d,0xc2,0x10,0]);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cooperative_worker_has_separate_teb_and_exit_code(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.cooperative_threads=true;
    let worker=d.memory.map_thunks(&[0x64,0xa1,0x24,0,0,0,0xc2,4,0]).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["CreateThread","ResumeThread","GetExitCodeThread"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    let handle=call(&mut d,1,&[0,0,worker,0,4,out]);
    let id=d.memory.read_u32(out).unwrap();
    assert_eq!(call(&mut d,2,&[handle]),1);
    assert_eq!(call(&mut d,3,&[handle,out+4]),1);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),259);
    let wait=d.bind(4,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("WaitForSingleObject".into())),bridge_address()).unwrap();
    let wait=d.memory.map_thunks(&wait).unwrap();
    let mut code=vec![0x6a,0xff,0x68];code.extend_from_slice(&handle.to_le_bytes());
    code.push(0xb8);code.extend_from_slice(&wait.to_le_bytes());code.extend_from_slice(&[0xff,0xd0,0xc3]);
    let entry=d.memory.map_thunks(&code).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    teb.attach_peb(&mut d.memory,0x400000).unwrap();
    assert_eq!(unsafe{bridge::run_with_teb(&mut d,entry,stack+1024*1024,&teb)}.unwrap(),0);
    assert_eq!(call(&mut d,3,&[handle,out+4]),1);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),id);
    assert_eq!(d.crt.thread_id,1);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cooperative_sleep_resumes_workers_with_private_teb_tls_and_stack(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    fn call(code:&mut Vec<u8>,target:u32,args:&[u32]){
        for &arg in args.iter().rev(){code.push(0x68);code.extend_from_slice(&arg.to_le_bytes());}
        code.push(0xb8);code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0]);
    }
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.cooperative_threads=true;
    let mut thunks=BTreeMap::new();
    for (i,name) in ["CreateThread","ResumeThread","GetExitCodeThread","Sleep","TlsAlloc",
        "TlsSetValue","TlsGetValue","SetLastError","GetLastError","ExitThread","WaitForSingleObject"].into_iter().enumerate(){
        let thunk=d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),bridge_address()).unwrap();
        thunks.insert(name,d.memory.map_thunks(&thunk).unwrap());
    }
    let f=d.memory.allocate(32).unwrap();
    d.memory.write_u32(f,1).unwrap();
    let invoke=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(invoke(&mut d,5,&[]),0);
    let a=d.memory.allocate(64).unwrap();
    let b=d.memory.allocate(64).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let peb=teb.attach_peb(&mut d.memory,0x400000).unwrap();
    d.memory.write_u32(teb.base+0xe10,0xfeed).unwrap();
    d.memory.write_u32(teb.base+0x34,123).unwrap();

    // EBX is a nonvolatile parameter pointer, with a stack canary and custom
    // FPU control word. Two live workers share the one guest FS selector.
    let make_worker=|d:&mut NativeDispatch,token:u32,exit:bool,sleep_ms:u32|{
        let mut code=vec![0x53,0x8b,0x5c,0x24,0x08,0x68,0x78,0x56,0x34,0x12,
            0xc7,0x03,1,0,0,0,0x64,0xa1,0x18,0,0,0,0x89,0x43,4,
            0x64,0xa1,0x30,0,0,0,0x89,0x43,8];
        call(&mut code,thunks["TlsSetValue"],&[0,token]);
        call(&mut code,thunks["SetLastError"],&[token+1]);
        code.extend_from_slice(&[0xd9,0x6b,0x20]); // fldcw [ebx+32]
        call(&mut code,thunks["Sleep"],&[sleep_ms]);
        code.extend_from_slice(&[0x64,0xa1,0x18,0,0,0,0x89,0x43,12,
            0xd9,0x7b,0x24]); // fnstcw [ebx+36]
        call(&mut code,thunks["GetLastError"],&[]);
        code.extend_from_slice(&[0x89,0x43,16]);
        call(&mut code,thunks["TlsGetValue"],&[0]);
        code.extend_from_slice(&[0x89,0x43,20,0x58,0x89,0x43,24,0xc7,0x03,2,0,0,0]);
        if exit{
            call(&mut code,thunks["ExitThread"],&[token]);
            code.extend_from_slice(&[0x0f,0x0b]); // ExitThread must not return.
        }else{
            code.extend_from_slice(&[0x5b,0xb8]);code.extend_from_slice(&token.to_le_bytes());
            code.extend_from_slice(&[0xc2,4,0]);
        }
        d.memory.map_thunks(&code).unwrap()
    };
    d.memory.write_u32(a+32,0x077f).unwrap();
    d.memory.write_u32(b+32,0x0b7f).unwrap();
    let wa=make_worker(&mut d,41,false,0);
    let wb=make_worker(&mut d,82,true,0);
    let ha=invoke(&mut d,1,&[0,0,wa,a,4,a+28]);
    let hb=invoke(&mut d,1,&[0,0,wb,b,4,b+28]);
    let mut code=Vec::new();
    call(&mut code,thunks["Sleep"],&[0]);
    code.extend_from_slice(&[0x64,0xa1,0x18,0,0,0,0xc3]);
    let entry=d.memory.map_thunks(&code).unwrap();
    let pulse=|d:&mut NativeDispatch|{
        assert_eq!(unsafe{bridge::run_with_teb(d,entry,stack+1024*1024,&teb)}.unwrap(),teb.base);
        assert_eq!(d.crt.thread_id,1);
        assert_eq!(d.memory.read_u32(teb.base+0xe10).unwrap(),0xfeed);
        assert_eq!(d.memory.read_u32(teb.base+0x34).unwrap(),123);
    };
    pulse(&mut d); // suspended workers do not start
    assert_eq!(d.memory.read_u32(a).unwrap(),0);
    assert_eq!(invoke(&mut d,2,&[ha]),1);
    assert_eq!(invoke(&mut d,2,&[hb]),1);
    pulse(&mut d); // A starts and yields
    assert_eq!((d.memory.read_u32(a).unwrap(),d.memory.read_u32(b).unwrap()),(1,0));
    pulse(&mut d); // B starts and yields
    assert_eq!((d.memory.read_u32(a).unwrap(),d.memory.read_u32(b).unwrap()),(1,1));
    assert_ne!(d.memory.read_u32(a+4).unwrap(),d.memory.read_u32(b+4).unwrap());
    assert_eq!(invoke(&mut d,3,&[ha,a+40]),1);
    assert_eq!(d.memory.read_u32(a+40).unwrap(),259);
    pulse(&mut d); // A resumes and returns normally
    pulse(&mut d); // B resumes and explicitly exits
    for (ptr,handle,token,cw) in [(a,ha,41,0x077f),(b,hb,82,0x0b7f)]{
        assert_eq!(d.memory.read_u32(ptr).unwrap(),2);
        assert_eq!(d.memory.read_u32(ptr+4).unwrap(),d.memory.read_u32(ptr+12).unwrap());
        assert_eq!(d.memory.read_u32(ptr+8).unwrap(),peb);
        assert_eq!(d.memory.read_u32(ptr+16).unwrap(),token+1);
        assert_eq!(d.memory.read_u32(ptr+20).unwrap(),token);
        assert_eq!(d.memory.read_u32(ptr+24).unwrap(),0x12345678);
        assert_eq!(d.memory.read_u32(ptr+36).unwrap()&0xffff,cw);
        assert_eq!(invoke(&mut d,3,&[handle,ptr+40]),1);
        assert_eq!(d.memory.read_u32(ptr+40).unwrap(),token);
    }
    assert!(d.fibers.is_empty());
    assert!(d.crt.thread_tls.is_empty());

    // Reproduce the loading loop's main Sleep(100), not just Sleep(0).
    let c=d.memory.allocate(64).unwrap();
    d.memory.write_u32(c+32,0x037f).unwrap();
    let wc=make_worker(&mut d,99,false,20);
    let hc=invoke(&mut d,1,&[0,0,wc,c,0,c+28]);
    pulse(&mut d);
    assert_eq!(d.memory.read_u32(c).unwrap(),1);
    assert!(matches!(d.threads[&d.crt.thread_handles[&hc]].state,NativeThreadState::Waiting(NativeWait::Sleep(_))));
    let mut loading=Vec::new();
    call(&mut loading,thunks["Sleep"],&[100]);
    loading.push(0xc3);
    let loading=d.memory.map_thunks(&loading).unwrap();
    let before=std::time::Instant::now();
    assert_eq!(unsafe{bridge::run_with_teb(&mut d,loading,stack+1024*1024,&teb)}.unwrap(),0);
    assert!(before.elapsed()>=std::time::Duration::from_millis(100));
    assert_eq!(d.memory.read_u32(c).unwrap(),2);
    assert_eq!(invoke(&mut d,3,&[hc,c+40]),1);
    assert_eq!(d.memory.read_u32(c+40).unwrap(),99);
    assert!(d.fibers.is_empty());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="d3d2-prototype"))]
#[test]
fn native_memory_d3d2_device_and_texture_keep_surface_alive_until_final_release(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.prepare_com_thunks().unwrap();
    d.bind(1,ImportIdentity::new("ddraw.dll",ImportSymbol::Name("DirectDrawCreate".into())),bridge_address()).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(4).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,arg) in [0,out,0].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,arg).unwrap();}
    assert_eq!(d.invoke(1,f,0).unwrap(),0);
    let draw=d.memory.read_u32(out).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    fn method(d:&mut NativeDispatch,stack:u32,object:u32,slot:u32,args:&[u32])->u32{
        let table=d.memory.read_u32(object).unwrap();
        let target=d.memory.read_u32(table+slot*4).unwrap();
        assert!(d.memory.is_executable(target));
        let mut code=Vec::new();
        for arg in args.iter().rev().copied().chain(std::iter::once(object)){
            code.push(0x68);code.extend_from_slice(&arg.to_le_bytes());
        }
        code.push(0xb8);code.extend_from_slice(&target.to_le_bytes());code.extend_from_slice(&[0xff,0xd0,0xc3]);
        let wrapper=d.memory.map_thunks(&code).unwrap();
        unsafe{bridge::run(d,wrapper,stack)}.unwrap()
    }
    let desc=d.memory.allocate(108).unwrap();
    for (offset,value) in [(0,108),(4,7),(8,16),(12,16),(104,0x2040)]{
        d.memory.write_u32(desc+offset,value).unwrap();
    }
    assert_eq!(method(&mut d,stack,draw,6,&[desc,out,0]),0);
    let surface=d.memory.read_u32(out).unwrap();
    let pixels=d.crt.ddraw.surfaces[&surface].pixels;
    let surface_table=d.memory.read_u32(surface).unwrap();
    let kinds=[crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,crate::d3d2::ObjectKind::Texture,
        crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material];
    let bases=kinds.map(|kind|d.registry.target_address(&ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_D3D2_{kind:?}_0")))).unwrap());
    let mut adapter=crate::d3d2::GuestAdapter::new(bases).unwrap();
    assert_eq!(adapter.root_view(&mut d.memory,draw,out).unwrap(),0);
    let root=d.memory.read_u32(out).unwrap();
    d.crt.d3d2=Some(adapter);
    let iid=d.memory.allocate(16).unwrap();
    d.memory.write_bytes(iid,&crate::d3d2::IID_HAL_DEVICE).unwrap();
    assert_eq!(method(&mut d,stack,root,8,&[iid,surface,out]),0);
    let device=d.memory.read_u32(out).unwrap();
    let mut adapter=d.crt.d3d2.take().unwrap();
    assert_eq!(adapter.texture_view(&mut d.memory,&mut d.crt,surface,out).unwrap(),0);
    let texture=d.memory.read_u32(out).unwrap();
    d.crt.d3d2=Some(adapter);
    assert_eq!(method(&mut d,stack,surface,2,&[]),0);
    assert!(d.crt.ddraw.surfaces.contains_key(&surface));
    assert!(d.memory.read_u32(pixels).is_ok());
    assert_eq!(method(&mut d,stack,device,2,&[]),0);
    assert!(d.crt.ddraw.surfaces.contains_key(&surface));
    assert_eq!(method(&mut d,stack,texture,2,&[]),0);
    assert!(!d.crt.ddraw.surfaces.contains_key(&surface));
    assert!(d.memory.read_u32(pixels).is_err());
    assert!(d.memory.read_u32(surface_table).is_err());
    assert_eq!(method(&mut d,stack,root,2,&[]),0);
    assert_eq!(method(&mut d,stack,draw,2,&[]),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_full_path_syntax_does_not_authorize_storage(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let path=d.memory.allocate(64).unwrap();
    let out=d.memory.allocate(64).unwrap();
    let part=d.memory.allocate(4).unwrap();
    d.memory.write_bytes(path,b"Q:\\folder\\fixture.bin\0").unwrap();
    let len=21;
    assert_eq!(d.native_directory("GetFullPathNameA",&[path,0,0,0]).unwrap(),len+1);
    assert_eq!(d.native_directory("GetFullPathNameA",&[path,64,out,part]).unwrap(),len);
    assert_eq!(d.memory.read_bytes(out,len as usize+1).unwrap(),b"Q:\\folder\\fixture.bin\0".to_vec());
    assert_eq!(d.memory.read_u32(part).unwrap(),out+10);
    assert!(d.native_path(path).unwrap().is_none());
    d.memory.write_bytes(path,b"D:\\video\\intro_01.avi\0").unwrap();
    assert_eq!(d.native_path(path).unwrap().unwrap(),b"D:\\video\\intro_01.avi".to_vec());
    d.memory.write_bytes(path,b"Q:\\folder\\fixture.bin\0").unwrap();
    assert_eq!(d.native_directory("SetCurrentDirectoryA",&[path]).unwrap(),0);
    assert_eq!(d.crt.last_error,123);
    assert_eq!(d.native_directory("GetFullPathNameA",&[0,64,out,part]).unwrap(),0);
    assert_eq!(d.crt.last_error,87);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_checked_views_and_updates_preserve_bounds(){
    use std::borrow::Cow;
    let mut memory=live::LiveMemory::default();
    let base=memory.allocate(8).unwrap();
    memory.write_bytes(base,&[1,2,3,4,5,6,7,8]).unwrap();
    assert_eq!(memory.read_u32(base+1).unwrap(),0x05040302);
    assert!(matches!(memory.read_bytes_view(base,8).unwrap(),Cow::Borrowed(_)));
    assert!(memory.read_bytes_view(base+7,2).is_err());
    memory.update_bytes(base+2,3,&mut |bytes|{bytes.copy_from_slice(&[9,10,11]);Ok(())}).unwrap();
    assert!(memory.update_bytes(base+7,2,&mut |_|panic!("invalid range reached update")).is_err());
    assert_eq!(memory.read_bytes(base,8).unwrap(),[1,2,9,10,11,6,7,8]);
    let code=memory.map_thunks(&[0xc3]).unwrap();
    assert!(memory.update_bytes(code,1,&mut |_|panic!("RX reached update")).is_err());
    assert_eq!(memory.read_bytes(code,1).unwrap(),[0xc3]);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_copy_rows_preserves_padding_and_preflights_entire_span(){
    let mut memory=live::LiveMemory::default();
    let src=memory.allocate(12).unwrap();
    let dst=memory.allocate(16).unwrap();
    memory.write_bytes(src,&[1,2,3,99,4,5,6,99,7,8,9,99]).unwrap();
    memory.write_bytes(dst,&[0xaa;16]).unwrap();
    memory.copy_rows(src,dst,4,5,3,3).unwrap();
    let expected=[1,2,3,0xaa,0xaa,4,5,6,0xaa,0xaa,7,8,9,0xaa,0xaa,0xaa];
    assert_eq!(memory.read_bytes(dst,16).unwrap(),expected);
    assert!(memory.copy_rows(src,dst,4,5,3,4).is_err());
    assert_eq!(memory.read_bytes(dst,16).unwrap(),expected);
    assert!(memory.copy_rows(src,src+1,4,4,3,2).is_err());
    let code=memory.map_thunks(&[0xc3]).unwrap();
    assert!(memory.copy_rows(src,code,3,3,3,1).is_err());
    memory.copy_rows(src,dst,4,4,4,3).unwrap();
    assert_eq!(memory.read_bytes(dst,12).unwrap(),memory.read_bytes(src,12).unwrap());
}


