#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn emit_provider_thunk(id:u32, dispatcher:u32, convention:crate::dispatch::CallingConvention)->Result<Vec<u8>,String>{
    if dispatcher==0 || id==0{return Err("null native dispatcher or binding".into());}
    let bytes=convention.argument_count().checked_mul(4).ok_or("argument size overflow")?;
    let pop=u16::try_from(bytes).map_err(|_|"native argument frame too large")?;
    let mut code=vec![0x55,0x89,0xe5,0x83,0xe4,0xf0,0x83,0xec,0x04,0x51,0x8d,0x45,0x04,0x50,0x68];
    code.extend_from_slice(&id.to_le_bytes());
    code.push(0xb8);
    code.extend_from_slice(&dispatcher.to_le_bytes());
    code.extend_from_slice(&[0xff,0xd0,0xc9]);
    if convention.callee_pops_arguments() && pop!=0 {
        code.push(0xc2);code.extend_from_slice(&pop.to_le_bytes());
    }else{code.push(0xc3);}
    Ok(code)
}
// RaiseException needs the guest register image before the normal thunk
// changes EBP, EAX and ESP. PUSHFD/PUSHAD save the entry state on guest stack.
#[cfg(all(target_os="linux",target_arch="x86"))]
fn emit_exception_thunk(id:u32,dispatcher:u32)->Result<Vec<u8>,String>{
    if id==0 || dispatcher==0{return Err("invalid exception thunk".into());}
    let mut code=vec![0x9c,0x60,0x89,0xe5,0x83,0xe4,0xf0,0x55,0xff,0x75,0x18,0x8d,0x45,0x24,0x50,0x68];
    code.extend_from_slice(&id.to_le_bytes());
    code.push(0xb8);code.extend_from_slice(&dispatcher.to_le_bytes());
    // Restore the saved register image and return from the four-argument stdcall.
    code.extend_from_slice(&[0xff,0xd0,0x89,0xec,0x61,0x9d,0xc2,0x10,0]);
    Ok(code)
}

#[cfg(all(target_os="linux",target_arch="x86"))]
fn native_exception_context(saved:[u32;9],return_address:u32,frame:u32,cs:u16,ss:u16)->Result<Vec<u8>,String>{
    let mut context=vec![0u8;716];
    let esp=frame.checked_add(20).ok_or("exception resume ESP overflow")?;
    for (offset,value) in [(0,0x10003),(156,saved[0]),(160,saved[1]),(164,saved[4]),
        (168,saved[5]),(172,saved[6]),(176,saved[7]),(180,saved[2]),(184,return_address),
        (188,u32::from(cs)),(192,saved[8]),(196,esp),(200,u32::from(ss))]{
        context[offset..offset+4].copy_from_slice(&value.to_le_bytes());
    }
    Ok(context)
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_thunk_metadata(){
    use crate::dispatch::CallingConvention::*;
    let a=emit_provider_thunk(7,0x12345678,Stdcall{argument_count:3}).unwrap();
    assert_eq!(&a[a.len()-3..],&[0xc2,12,0]);
    let b=emit_provider_thunk(8,0x12345678,Cdecl{argument_count:3}).unwrap();
    assert_eq!(b.last(),Some(&0xc3));
    assert!(emit_provider_thunk(0,0,Cdecl{argument_count:0}).is_err());
    assert!(emit_provider_thunk(1,1,Stdcall{argument_count:16384}).is_err());
}

#[cfg(all(target_os="linux",target_arch="x86"))]
const NATIVE_GAME_APIS:&[(&str,&str,usize)]=&[
    ("kernel32.dll","CreateEventA",4),
    ("kernel32.dll","SetEvent",1),
    ("kernel32.dll","ResetEvent",1),
    ("kernel32.dll","WaitForSingleObject",2),
    ("kernel32.dll","WaitForMultipleObjects",4),
    ("kernel32.dll","CompareFileTime",2),
    ("kernel32.dll","GetSystemDefaultLangID",0),
    ("advapi32.dll","RegCreateKeyExA",9),
    ("advapi32.dll","RegQueryValueExA",6),
    ("advapi32.dll","RegSetValueExA",6),
    ("kernel32.dll","SetCurrentDirectoryA",1),
    ("kernel32.dll","GetExitCodeThread",2),
    ("advapi32.dll","RegOpenKeyA",3),
    ("advapi32.dll","RegCreateKeyA",3),
    ("advapi32.dll","RegSetValueA",5),
    ("advapi32.dll","RegQueryValueA",4),
    ("advapi32.dll","RegDeleteKeyA",2),
    ("advapi32.dll","RegDeleteValueA",2),
    ("advapi32.dll","RegEnumKeyExA",8),
    ("kernel32.dll","CreateFileMappingA",6),
    ("kernel32.dll","OpenFileMappingA",3),
    ("kernel32.dll","MapViewOfFile",5),
    ("kernel32.dll","UnmapViewOfFile",1),
    ("kernel32.dll","CreateSemaphoreA",4),
    ("kernel32.dll","ReleaseSemaphore",3),
    // Startup-only thunk, not a Win32 module export.
    ("recoil.internal","MovieAudioClock",3),
    ("recoil.internal","RetailWarning",1),
    ("recoil.internal","RetailCaptureSourceGain",3),
    ("recoil.internal","RetailResumeSourceGain",1),
];

#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn register_native_game_providers(registry:&mut crate::dispatch::GuestCallRegistry)->Result<(),String>{
    use crate::dispatch::*;
    for (index,(dll,name,count)) in NATIVE_GAME_APIS.iter().enumerate(){
        let identity=ImportIdentity::new(dll,crate::compat::ImportSymbol::Name((*name).into()));
        if registry.registration(&identity).is_some(){return Err(format!("native game provider already registered: {name}"));}
        registry.register_internal(identity,ProviderRegistration{
            address:GuestFunctionAddress(0x7ffe_0f40+index as u32*4),
            convention:CallingConvention::Stdcall{argument_count:*count},
            implementation:InternalProvider::NativeGuest,
        })?;
    }
    Ok(())
}

