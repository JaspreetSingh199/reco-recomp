#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn retail_movie_pcm_guard_matches_only_verified_call(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let mut page=[0u8;4096];
    page[0x29a..0x2a1].copy_from_slice(&[0xe8,0x2d,0x21,0x06,0,0x85,0xc0]);
    d.memory.map_image(0x00464000,&page,&[5]).unwrap();
    assert!(!d.is_retail_movie_pcm_read(0x0046429f));
    d.crt.main_module_base=0x00400000;
    assert!(d.is_retail_movie_pcm_read(0x0046429f));
    assert!(!d.is_retail_movie_pcm_read(0x004642a0));
    assert!(!d.is_retail_movie_pcm_read(0x0046433f));
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn retail_movie_open_guard_matches_only_verified_call(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let mut page=[0u8;4096];
    page[0xf09..0xf15].copy_from_slice(&[0x68,0x76,0x69,0x64,0x73,0x50,0x56,0xe8,0xb1,0x24,0x06,0x00]);
    d.memory.map_image(0x00463000,&page,&[5]).unwrap();
    assert!(!d.is_retail_movie_video_open(0x00463f15));
    d.crt.main_module_base=0x00400000;
    assert!(d.is_retail_movie_video_open(0x00463f15));
    assert!(!d.is_retail_movie_video_open(0x00463f16));
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_generic_dispatch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    d.bind(1,identity.clone(),1).unwrap();
    assert!(d.bind(1,identity,1).is_err());
    let a=d.memory.allocate(4).unwrap();
    let stack=d.memory.allocate(8).unwrap();
    d.memory.write_u32(a,41).unwrap();
    d.memory.write_u32(stack,1).unwrap();
    d.memory.write_u32(stack+4,a).unwrap();
    assert!(d.invoke(2,stack,0).is_err());
    assert!(d.invoke(1,stack+4,0).is_err());
    assert_eq!(d.invoke(1,stack,0).unwrap(),42);
    assert_eq!(d.memory.read_u32(a).unwrap(),42);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_fixed_image(){
    let mut m=live::LiveMemory::default();
    let base=0x00400000;
    let mut bytes=vec![0;8192];
    bytes[..6].copy_from_slice(&[0xb8,42,0,0,0,0xc3]);
    m.map_image(base,&bytes,&[5,3]).unwrap();
    assert!(m.map_image(base,&bytes,&[5,3]).is_err());
    assert!(m.write_u32(base,0).is_err());
    assert!(m.write_u32(base+4094,0).is_err());
    m.write_u32(base+4096,99).unwrap();
    assert_eq!(m.read_u32(base+4096).unwrap(),99);
    assert!(m.free(base).is_err());
    let f:extern "C" fn()->u32=unsafe{std::mem::transmute(base)};
    assert_eq!(f(),42);
}

