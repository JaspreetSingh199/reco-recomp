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

