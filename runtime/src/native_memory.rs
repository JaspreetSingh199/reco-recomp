//! Checked guest address regions for the native provider boundary.
#[cfg(all(target_os="linux",target_arch="x86"))]
#[path="native_config.rs"]
mod config;
use crate::dispatch::GuestIo;
use std::collections::BTreeMap;

// Explicit extended modes keep the retail high-resolution layout selector.
// The actual render extent is independent of this legacy enumeration.
#[cfg(any(test, all(target_os="linux",target_arch="x86")))]
fn render_mode_plan(width:u32,height:u32)->Option<(u32,bool)> {
    match (width,height) {
        (800,600)=>Some((6,false)),
        (1024,768)=>Some((7,false)),
        (1280,720)|(1280,800)|(1600,900)|(1920,1080)|(2560,1440)|(3840,2160)=>Some((7,true)),
        _=>None,
    }
}

#[derive(Default)]
pub(crate) struct NativeMemory {
    regions: BTreeMap<u32, (Vec<u8>, bool)>,
    allocations: BTreeMap<u32, u32>,
}
impl NativeMemory {
    // Staging adapter: owned bytes, not live process mappings.
    pub(crate) fn insert(&mut self, base: u32, bytes: Vec<u8>, writable: bool) -> Result<(), String> {
        let size = u32::try_from(bytes.len()).map_err(|_| "region too large")?;
        let end = base.checked_add(size).ok_or("region overflow")?;
        if base == 0 || size == 0 || self.regions.iter().any(|(&b,(v,_))| b < end && base < b.saturating_add(v.len() as u32)) {
            return Err("invalid or overlapping region".into());
        }
        self.regions.insert(base,(bytes,writable));
        Ok(())
    }
    fn locate(&self, address: u32, length: usize, write: bool) -> Result<(u32,usize),String> {
        let (&base,(bytes,writable)) = self.regions.range(..=address).next_back().ok_or("unmapped address")?;
        let offset = (address-base) as usize;
        if offset.checked_add(length).is_none_or(|end| end > bytes.len()) || (write && !writable) {
            return Err("native region access denied".into());
        }
        Ok((base,offset))
    }
}
impl GuestIo for NativeMemory {
    fn read_u32(&self,a:u32)->Result<u32,String>{
        Ok(u32::from_le_bytes(self.read_bytes(a,4)?.try_into().unwrap()))
    }
    fn write_u32(&mut self,a:u32,v:u32)->Result<(),String>{self.write_bytes(a,&v.to_le_bytes())}
    fn read_bytes(&self,a:u32,n:usize)->Result<Vec<u8>,String>{
        let (b,o)=self.locate(a,n,false)?;
        Ok(self.regions[&b].0[o..o+n].to_vec())
    }
    fn write_bytes(&mut self,a:u32,v:&[u8])->Result<(),String>{
        let (b,o)=self.locate(a,v.len(),true)?;
        self.regions.get_mut(&b).unwrap().0[o..o+v.len()].copy_from_slice(v);
        Ok(())
    }
    fn allocate(&mut self,_size:u32)->Result<u32,String>{Err("native allocator not connected".into())}
    fn allocate_aligned(&mut self,_size:u32,_alignment:u32)->Result<u32,String>{Err("native allocator not connected".into())}
    fn free(&mut self,_a:u32)->Result<(),String>{Err("native allocator not connected".into())}
    fn allocation_size(&self,a:u32)->Result<u32,String>{self.allocations.get(&a).copied().ok_or("unknown allocation".into())}
}
#[cfg(test)]
mod tests;

 // Owned, address-identical allocations for the Linux i686 worker.
 // No arbitrary host pointer registration: all mappings originate here.
 #[cfg(all(target_os="linux",target_arch="x86"))]
 pub(crate) mod live;

include!("native_memory/provider_roundtrip_tests.rs");
include!("native_memory/provider_thunks.rs");
include!("native_memory/pending_unwind.rs");
include!("native_memory/thread_state.rs");
include!("native_memory/dispatch_impl.rs");
include!("native_memory/dispatch_bootstrap_tests.rs");
include!("native_memory/rn32.rs");
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_iat_fixup(){
    let mut m=live::LiveMemory::default();
    let base=0x00500000;
    m.map_image(base,&vec![0;8192],&[1,5]).unwrap();
    assert!(m.write_u32(base,42).is_err());
    m.patch_iat(base,0x12345678).unwrap();
    assert_eq!(m.read_u32(base).unwrap(),0x12345678);
    assert!(m.write_u32(base,42).is_err());
    assert!(m.patch_iat(base+4096,42).is_err());
    assert!(m.patch_iat(base+1,42).is_err());
    assert!(m.patch_iat(base,0).is_err());
    assert!(m.patch_iat(base+8192,42).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_iat_thunk_execution(){
    use crate::dispatch::CallingConvention;
    extern "C" fn dispatch(id:u32,frame:*const u32,_ecx:u32)->u32{
        if id!=7 || frame.is_null(){return 0;}
        // Trusted synthetic call frame in this test only.
        unsafe{frame.add(1).read().wrapping_add(frame.add(2).read())}
    }
    let mut m=live::LiveMemory::default();
    let base=0x00600000;
    let code=emit_provider_thunk(7,dispatch as *const () as u32,CallingConvention::Stdcall{argument_count:2}).unwrap();
    let thunk=m.map_thunks(&code).unwrap();
    assert!(m.write_u32(thunk,0).is_err());
    assert!(m.free(thunk).is_err());
    let mut image=vec![0;8192];
    // push 23; push 19; call dword ptr [base+4096]; ret
    image[..6].copy_from_slice(&[0x6a,23,0x6a,19,0xff,0x15]);
    image[6..10].copy_from_slice(&(base+4096u32).to_le_bytes());
    image[10]=0xc3;
    m.map_image(base,&image,&[5,1]).unwrap();
    m.patch_iat(base+4096,thunk).unwrap();
    let call:extern "C" fn()->u32=unsafe{std::mem::transmute(base)};
    for _ in 0..100{assert_eq!(call(),42);}
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_install_provider(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    let base=0x00700000;
    d.memory.map_image(base,&vec![0;4096],&[1]).unwrap();
    assert!(d.install(1,identity.clone(),1,base+1).is_err());
    let thunk=d.install(1,identity.clone(),1,base).unwrap();
    assert_eq!(d.memory.read_u32(base).unwrap(),thunk);
    assert_eq!(d.memory.read_bytes(thunk,3).unwrap(),vec![0x55,0x89,0xe5]);
    assert!(d.install(1,identity,1,base+4).is_err());
    assert_eq!(d.memory.read_u32(base+4).unwrap(),0);
    let a=d.memory.allocate(4).unwrap();
    let frame=d.memory.allocate(8).unwrap();
    d.memory.write_u32(a,41).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_u32(frame+4,a).unwrap();
    assert_eq!(d.invoke(1,frame,0).unwrap(),42);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
mod bridge;
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_checked_iat_bridge(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let a=d.memory.allocate(4).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    d.memory.write_u32(a,41).unwrap();
    let base=0x00800000u32;
    let mut image=vec![0;8192];
    image[0]=0x68;
    image[1..5].copy_from_slice(&a.to_le_bytes());
    image[5..7].copy_from_slice(&[0xff,0x15]);
    image[7..11].copy_from_slice(&(base+4096).to_le_bytes());
    image[11]=0xc3;
    d.memory.map_image(base,&image,&[5,1]).unwrap();
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    d.install(1,identity,bridge::address(),base+4096).unwrap();
    assert_eq!(unsafe{bridge::run(&mut d,base,stack+1024*1024)}.unwrap(),42);
    assert_eq!(d.memory.read_u32(a).unwrap(),42);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
mod teb;

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_teb_peb_bridge(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let base=0x00900000u32;
    let peb=teb.attach_peb(&mut d.memory,base).unwrap();
    d.publish_process_heap(peb).unwrap();
    let heap=d.memory.read_u32(peb+0x18).unwrap();
    assert_eq!(d.crt.process_heap,Some(heap));
    assert!(d.crt.heaps.contains_key(&heap));
    // mov eax,fs:[30h]; mov eax,[eax+8]; ret
    let mut image=vec![0;4096];
    image[..10].copy_from_slice(&[0x64,0xa1,0x30,0,0,0,0x8b,0x40,8,0xc3]);
    d.memory.map_image(base,&image,&[5]).unwrap();
    let selector=teb.selector() as u32;
    let result:u32;
    // Trusted leaf code only: no host calls while FS is changed.
    unsafe{std::arch::asm!(
        "push fs",
        "push ebx",
        "mov ebx, esp",
        "mov fs, {sel:x}",
        "mov esp, edx",
        "call eax",
        "mov esp, ebx",
        "pop ebx",
        "pop fs",
        sel=in(reg) selector,
        inlateout("eax") base=>result,
        inlateout("edx") (stack+1024*1024)=>_,
        lateout("ecx") _,
        clobber_abi("C"),
    );}
    assert_eq!(result,base);
    assert_eq!(d.memory.read_u32(teb.base+0x30).unwrap(),peb);
    drop(teb);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_teb_provider_bridge(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let base=0x00a00000u32;
    let peb=teb.attach_peb(&mut d.memory,base).unwrap();
    d.memory.write_u32(peb+0x100,41).unwrap();
    // Read PEB through FS, pass a pointer into it to InterlockedIncrement.
    let mut image=vec![0;8192];
    image[..15].copy_from_slice(&[0x64,0xa1,0x30,0,0,0,0x05,0,1,0,0,0x50,0xff,0x15,0]);
    image[14..18].copy_from_slice(&(base+4096).to_le_bytes());
    image[18]=0xc3;
    d.memory.map_image(base,&image,&[5,1]).unwrap();
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    d.install(1,identity,bridge::address(),base+4096).unwrap();
    assert_eq!(unsafe{bridge::run_with_teb(&mut d,base,stack+1024*1024,&teb)}.unwrap(),42);
    assert_eq!(d.memory.read_u32(peb+0x100).unwrap(),42);
    drop(teb);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn bridge_address()->u32{bridge::address()}

include!("native_memory/provider_tests.rs");
include!("native_memory/codec_state_tests.rs");
include!("native_memory/execution_tests.rs");
include!("native_memory/hud_image.rs");
