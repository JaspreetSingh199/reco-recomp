#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_move_window_routes_synchronous_modal_repaint(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let base=d.memory.allocate(4096).unwrap();
    d.memory.write_u32(base+0x3c,0x80).unwrap();
    d.memory.write_bytes(base+0x98,&0x10bu16.to_le_bytes()).unwrap();
    d.memory.write_u32(base+0x98+112,0x200).unwrap();
    let root=base+0x200;
    for (offset,id,next) in [(0,5,0x80000020),(0x20,101,0x80000040),(0x40,0,0x60)]{
        d.memory.write_bytes(root+offset+14,&1u16.to_le_bytes()).unwrap();
        d.memory.write_u32(root+offset+16,id).unwrap();
        d.memory.write_u32(root+offset+20,next).unwrap();
    }
    let mut template=Vec::new();
    for v in [0x90c80000u32,0]{template.extend(v.to_le_bytes());}
    for v in [0u16,0,0,80,40,0,0,0]{template.extend(v.to_le_bytes());}
    d.memory.write_u32(root+0x60,0x300).unwrap();
    d.memory.write_u32(root+0x64,template.len() as u32).unwrap();
    d.memory.write_bytes(base+0x300,&template).unwrap();
    let proc=d.memory.map_thunks(&[0x31,0xc0,0xc2,0x10,0]).unwrap();
    let init=begin_modal_dialog(&mut d.crt,&d.memory,&[base,101,0,proc,0]).unwrap();
    let hwnd=init.arguments[0];
    d.bind(1,ImportIdentity::new("user32.dll",ImportSymbol::Name("MoveWindow".into())),1).unwrap();
    let frame=d.memory.allocate(28).unwrap();
    for (i,v) in [1,hwnd,10,20,30,40,1].into_iter().enumerate(){
        d.memory.write_u32(frame+i as u32*4,v).unwrap();
    }
    let NativeBoundaryResult::Calls(calls,Some(1))=d.invoke_boundary(1,frame,0).unwrap()else{
        panic!("MoveWindow lost the modal repaint callback at the native boundary");
    };
    assert_eq!(calls.len(),1);
    assert_eq!(calls[0].target,proc);
    assert_eq!(calls[0].arguments,vec![hwnd,0xf,0,0]);
    d.memory.write_u32(frame+24,0).unwrap();
    assert!(matches!(d.invoke_boundary(1,frame,0).unwrap(),NativeBoundaryResult::Value(1)));
    finish_modal_dialog(&mut d.crt);
}
