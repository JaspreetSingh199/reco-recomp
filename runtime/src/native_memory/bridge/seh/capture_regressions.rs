    #[cfg(test)]
    #[test]
    fn native_captured_unwind_rejects_corrupted_restore_frame(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let stack=d.memory.allocate(4096).unwrap();
        let teb=d.memory.allocate(4096).unwrap();
        let record=d.memory.allocate(80).unwrap();
        let ip=d.memory.map_thunks(&[0xc3]).unwrap();
        let capture=stack+0x100;
        let frame=capture+36;
        let first=stack+0x200;
        let target=stack+0x220;
        let normal=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc3]).unwrap();
        // A handler that overwrites the saved EFLAGS, then returns ContinueSearch.
        let mut code=vec![0xc7,0x05];
        code.extend((capture+32).to_le_bytes());
        code.extend([0,0,0,0,0xb8,1,0,0,0,0xc3]);
        let corrupt=d.memory.map_thunks(&code).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        d.memory.write_u32(first,target).unwrap();
        d.memory.write_u32(target,u32::MAX).unwrap();
        d.memory.write_u32(target+4,normal).unwrap();
        let saved=[1,2,3,frame-4,5,6,7,8,0x202];
        let raw:Vec<u8>=saved.into_iter().chain([ip,target,ip,record,77]).flat_map(u32::to_le_bytes).collect();
        let make=|handler|{
            let mut context=native_exception_context(saved,ip,frame,0x23,0x2b).unwrap();
            context[176..180].copy_from_slice(&77u32.to_le_bytes());
            PendingNativeUnwind{
                request:NativeUnwindRequest{target,target_ip:ip,record_ptr:record,value:77,caller:ip,stack:frame,teb:Some(teb),search_active:false},
                context,chain:vec![(first,handler)],
            }
        };
        let p=&mut d as *mut NativeDispatch;
        for (handler,invalid_before) in [(normal,true),(corrupt,false),(normal,false)]{
            d.memory.write_u32(teb,first).unwrap();
            d.memory.write_u32(first+4,handler).unwrap();
            d.memory.write_bytes(record,&[0;80]).unwrap();
            d.memory.write_bytes(capture,&raw).unwrap();
            if invalid_before{d.memory.write_u32(capture+12,0).unwrap();}
            let result=unsafe{settle_captured_unwind(p,make(handler),capture,frame)};
            if invalid_before{
                assert!(result.unwrap_err().contains("saved frame changed"));
                assert_eq!(d.memory.read_u32(teb).unwrap(),first);
                assert_eq!(d.memory.read_u32(record+4).unwrap(),0);
            }else if handler==corrupt{
                assert!(result.unwrap_err().contains("changed during handler"));
                assert_eq!(d.memory.read_u32(capture+32).unwrap(),0);
            }else{
                assert_eq!(result.unwrap(),77);
                assert_eq!(d.memory.read_bytes(capture,56).unwrap(),raw);
                assert_eq!(d.memory.read_u32(teb).unwrap(),target);
            }
            assert!(!d.seh_search_active);
        }
    }
