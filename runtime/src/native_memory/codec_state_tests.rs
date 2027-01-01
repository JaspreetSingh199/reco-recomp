#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_provider_module_dynamic_exports_are_callable(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.register_provider_modules().unwrap();
    for (i,name) in ["LoadLibraryA","GetModuleHandleA","GetProcAddress","FreeLibrary"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(16).unwrap();
    let name=d.memory.allocate(64).unwrap();
    let symbol=d.memory.allocate(64).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.memory.write_bytes(name,b"KERNEL32\0").unwrap();
    d.memory.write_bytes(symbol,b"InterlockedIncrement\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    let module=call(&mut d,1,&[name]);
    assert_ne!(module,0);
    assert_eq!(module,call(&mut d,2,&[name]));
    let target=call(&mut d,3,&[module,symbol]);
    assert!(d.memory.is_executable(target));
    assert_eq!(target,call(&mut d,3,&[module,symbol]));
    let counter=d.memory.allocate(4).unwrap();
    d.memory.write_u32(counter,41).unwrap();
    let mut code=vec![0x68];
    code.extend_from_slice(&counter.to_le_bytes());
    code.push(0xb8);
    code.extend_from_slice(&target.to_le_bytes());
    code.extend_from_slice(&[0xff,0xd0,0xc3]);
    let entry=d.memory.map_thunks(&code).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    assert_eq!(unsafe{bridge::run(&mut d,entry,stack)}.unwrap(),42);
    d.memory.write_bytes(symbol,b"NotAnExport\0").unwrap();
    assert_eq!(call(&mut d,3,&[module,symbol]),0);
    assert_eq!(d.crt.last_error,127);
    assert_eq!(call(&mut d,4,&[module]),1);
    assert_eq!(call(&mut d,4,&[0]),0);
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn movie_sync_clock_recovers_without_jumps_or_replaying_frames(){
    let mut state=None;
    let mut select=|controller,wall,previous,audio|MovieSync::select(&mut state,controller,wall,previous,audio);
    assert_eq!(select(1,0,u32::MAX,None),0);
    assert_eq!(select(1,5,0,None),5);
    assert_eq!(select(1,7,5,Some(6)),6);
    assert_eq!(select(1,20,6,Some(6)),6); // queued but not consumed
    assert_eq!(select(1,22,6,None),8); // no jump to wall frame 22
    assert_eq!(select(1,24,8,None),10);
    assert_eq!(select(1,25,10,Some(0)),10); // restarted playback
    assert_eq!(select(1,28,10,Some(3)),13);
    assert_eq!(select(1,29,13,Some(1)),13); // reset while still active
    assert_eq!(select(1,30,13,Some(2)),14);
    assert_eq!(select(1,31,u32::MAX,None),31); // new playback, same object
    assert_eq!(select(2,0,u32::MAX,Some(0)),0);
    assert_eq!(select(2,0,0,None),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn movie_audio_frame_uses_consumed_rational_clock_and_falls_back_at_pcm_end(){
    assert_eq!(NativeDispatch::movie_audio_frame(24000,44100,44100,1,30000,1001,u32::MAX),Some(14));
    assert_eq!(NativeDispatch::movie_audio_frame(24000,44100,44100,1,30000,1001,16),Some(16));
    assert_eq!(NativeDispatch::movie_audio_frame(48000,44100,44100,1,30000,1001,16),None);
    assert_eq!(NativeDispatch::movie_audio_frame(0,44100,44100,1,30,0,0),None);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_game_registry_and_event_state(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,(dll,name)) in [
        ("advapi32.dll","RegCreateKeyExA"),("advapi32.dll","RegSetValueExA"),("advapi32.dll","RegQueryValueExA"),
        ("advapi32.dll","RegCloseKey"),("advapi32.dll","RegOpenKeyExA"),
        ("kernel32.dll","CreateEventA"),("kernel32.dll","SetEvent"),("kernel32.dll","WaitForSingleObject"),
        ("kernel32.dll","ResetEvent"),("kernel32.dll","CloseHandle"),("kernel32.dll","WaitForMultipleObjects"),
    ].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new(dll,ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(48).unwrap();
    let key=d.memory.allocate(32).unwrap();
    let value=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(32).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.memory.write_bytes(key,b"Software\\Fixture\0").unwrap();
    d.memory.write_bytes(value,b"Mode\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(call(&mut d,1,&[0x80000001,key,0,0,0,0,0,out,out+4]),0);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),1);
    let h=d.memory.read_u32(out).unwrap();
    d.memory.write_u32(out+8,42).unwrap();
    assert_eq!(call(&mut d,2,&[h,value,0,4,out+8,4]),0);
    d.memory.write_u32(out+12,2).unwrap();
    assert_eq!(call(&mut d,3,&[h,value,0,out+4,out+16,out+12]),234);
    assert_eq!(d.memory.read_u32(out+12).unwrap(),4);
    assert_eq!(call(&mut d,3,&[h,value,0,out+4,out+16,out+12]),0);
    assert_eq!(d.memory.read_u32(out+16).unwrap(),42);
    assert_eq!(call(&mut d,4,&[h]),0);
    assert_eq!(call(&mut d,5,&[0x80000001,key,0,0,out]),0);
    assert_ne!(d.memory.read_u32(out).unwrap(),h);
    let auto=call(&mut d,6,&[0,0,0,0]);
    let manual=call(&mut d,6,&[0,1,1,0]);
    assert_ne!(auto,0);
    assert_eq!(call(&mut d,8,&[auto,0]),258);
    assert_eq!(call(&mut d,7,&[auto]),1);
    d.memory.write_u32(out,auto).unwrap();
    d.memory.write_u32(out+4,manual).unwrap();
    assert_eq!(call(&mut d,11,&[2,out,1,0]),0);
    assert_eq!(call(&mut d,8,&[auto,0]),258);
    assert_eq!(call(&mut d,8,&[manual,0]),0);
    assert_eq!(call(&mut d,9,&[manual]),1);
    assert_eq!(call(&mut d,8,&[manual,0]),258);
    assert_eq!(call(&mut d,10,&[auto]),1);
    assert_eq!(call(&mut d,8,&[auto,0]),u32::MAX);
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_registry_legacy_default_values_and_delete(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,name) in ["RegCreateKeyA","RegOpenKeyA","RegSetValueA","RegQueryValueA","RegEnumKeyExA","RegDeleteValueA","RegDeleteKeyA","RegCloseKey"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("advapi32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(48).unwrap();let key=d.memory.allocate(32).unwrap();
    let child=d.memory.allocate(32).unwrap();let value=d.memory.allocate(32).unwrap();let out=d.memory.allocate(64).unwrap();
    d.memory.write_u32(f,1).unwrap();d.memory.write_bytes(key,b"CodecFixture\0").unwrap();
    d.memory.write_bytes(child,b"Settings\0").unwrap();d.memory.write_bytes(value,b"profile\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(call(&mut d,1,&[0x80000001,key,out]),0);
    let parent=d.memory.read_u32(out).unwrap();
    assert_eq!(call(&mut d,3,&[parent,child,1,value,0]),0);
    assert_eq!(call(&mut d,2,&[parent,child,out]),0);
    let handle=d.memory.read_u32(out).unwrap();
    d.memory.write_u32(out+4,2).unwrap();
    assert_eq!(call(&mut d,4,&[handle,0,out+16,out+4]),234);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),8);
    assert_eq!(call(&mut d,4,&[handle,0,out+16,out+4]),0);
    assert_eq!(d.memory.read_bytes(out+16,8).unwrap(),b"profile\0");
    d.memory.write_u32(out+4,32).unwrap();
    assert_eq!(call(&mut d,5,&[parent,0,out+16,out+4,0,0,0,0]),0);
    assert_eq!(d.memory.read_bytes(out+16,9).unwrap(),b"settings\0");
    assert_eq!(call(&mut d,5,&[parent,1,out+16,out+4,0,0,0,0]),259);
    assert_eq!(call(&mut d,7,&[0x80000001,key]),5);
    assert_eq!(call(&mut d,6,&[handle,0]),0);
    assert_eq!(call(&mut d,7,&[parent,child]),0);
    assert_eq!(call(&mut d,2,&[parent,child,out]),2);
    assert_eq!(call(&mut d,4,&[handle,0,out+16,out+4]),6);
    assert_eq!(call(&mut d,7,&[0x80000001,key]),0);
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_mapping_and_semaphore_lifetime(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();let mut d=NativeDispatch::new(registry);
    for (i,name) in ["CreateFileMappingA","OpenFileMappingA","MapViewOfFile","UnmapViewOfFile","CloseHandle","CreateSemaphoreA","ReleaseSemaphore","WaitForSingleObject","WaitForMultipleObjects"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(48).unwrap();let name=d.memory.allocate(64).unwrap();
    let sem=d.memory.allocate(64).unwrap();let out=d.memory.allocate(16).unwrap();
    d.memory.write_u32(f,1).unwrap();d.memory.write_bytes(name,b"CodecShared\0").unwrap();d.memory.write_bytes(sem,b"CodecGuard\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(call(&mut d,2,&[2,0,name]),0);
    let h=call(&mut d,1,&[u32::MAX,0,4,0,4096,name]);assert_ne!(h,0);
    let other=call(&mut d,2,&[2,0,name]);assert_ne!(other,h);
    let p=call(&mut d,3,&[h,2,0,0,4096]);assert_ne!(p,0);assert_eq!(p&65535,0);
    assert_eq!(d.memory.read_u32(p).unwrap(),0);d.memory.write_u32(p,0x12345678).unwrap();
    assert_eq!(call(&mut d,3,&[other,2,0,0,0]),p);
    assert_eq!(call(&mut d,3,&[other,2,0,1,0]),0);
    assert_eq!(call(&mut d,5,&[h]),1);assert_eq!(call(&mut d,5,&[other]),1);
    assert_eq!(call(&mut d,4,&[p]),1);assert_eq!(d.memory.read_u32(p).unwrap(),0x12345678);
    assert_eq!(call(&mut d,4,&[p]),1);assert!(d.memory.allocation_size(p).is_err());
    assert_eq!(call(&mut d,2,&[2,0,name]),0);
    let a=call(&mut d,6,&[0,1,1,sem]);let b=call(&mut d,6,&[0,0,1,sem]);assert_ne!(a,b);assert_ne!(a,0);
    assert_eq!(call(&mut d,8,&[a,0]),0);assert_eq!(call(&mut d,8,&[b,0]),258);
    assert_eq!(call(&mut d,7,&[b,1,out]),1);assert_eq!(d.memory.read_u32(out).unwrap(),0);
    assert_eq!(call(&mut d,7,&[a,1,0]),0);
    d.memory.write_u32(out,a).unwrap();d.memory.write_u32(out+4,b).unwrap();
    assert_eq!(call(&mut d,9,&[2,out,1,0]),u32::MAX);
    assert_eq!(call(&mut d,5,&[a]),1);assert_eq!(call(&mut d,8,&[b,0]),0);
    assert_eq!(call(&mut d,5,&[b]),1);assert_eq!(call(&mut d,8,&[b,0]),u32::MAX);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_current_directory_controls_game_file_reads(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let root=std::env::temp_dir().join(format!("recoil-native-cwd-{}",std::process::id()));
    std::fs::create_dir_all(root.join("Data")).unwrap();
    std::fs::write(root.join("Data").join("cwd-fixture.bin"),b"ok").unwrap();
    d.set_asset_root(root.clone());
    for (i,name) in ["SetCurrentDirectoryA","GetCurrentDirectoryA","GetFullPathNameA","CreateFileA","ReadFile","CloseHandle"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(32).unwrap();
    let path=d.memory.allocate(64).unwrap();
    let out=d.memory.allocate(64).unwrap();
    d.memory.write_u32(f,1).unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    d.memory.write_bytes(path,b"data\0").unwrap();
    assert_eq!(call(&mut d,1,&[path]),1);
    assert_eq!(call(&mut d,2,&[0,0]),8);
    assert_eq!(call(&mut d,2,&[64,out]),7);
    assert_eq!(d.memory.read_bytes(out,8).unwrap(),b"C:\\data\0".to_vec());
    d.memory.write_bytes(path,b"cwd-fixture.bin\0").unwrap();
    assert_eq!(call(&mut d,3,&[path,64,out,out+48]),23);
    assert_eq!(d.memory.read_u32(out+48).unwrap(),out+8);
    let file=call(&mut d,4,&[path,0x80000000,1,0,3,0,0]);
    assert_ne!(file,u32::MAX);
    assert_eq!(call(&mut d,5,&[file,out,2,out+8,0]),1);
    assert_eq!(d.memory.read_bytes(out,2).unwrap(),b"ok".to_vec());
    assert_eq!(call(&mut d,6,&[file]),1);
    d.memory.write_bytes(path,b"..\0").unwrap();
    assert_eq!(call(&mut d,1,&[path]),1);
    assert_eq!(call(&mut d,2,&[64,out]),3);
    std::fs::remove_dir_all(root).unwrap();
}

