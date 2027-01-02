    // Shared synchronous measurement boundary. The caller must revalidate
    // control/item ownership before publishing the returned dimensions.
    unsafe fn measure_modal_item(p:*mut NativeDispatch,owner:u32,target:u32,
        item:crate::dispatch::ModalMeasureItem)->BridgeResult<Option<(u32,u32)>>{
        if unsafe{(&*p).crt.window_proc.get(&owner).copied()}!=Some(target){
            return Ok(None);
        }
        let packet=unsafe{(&mut *p).memory.allocate(24)}?;
        let result=(||{
            unsafe{(&mut *p).memory.write_bytes(packet,&item.bytes())}?;
            let handled=unsafe{call_guest(p,&item.callback(owner,target,packet))}?;
            let d=unsafe{&*p};
            if handled==0||d.crt.window_proc.get(&owner).copied()!=Some(target){
                return Ok(None);
            }
            let bytes=d.memory.read_bytes(packet,24)?;
            Ok(item.measured(&bytes))
        })();
        let free=unsafe{(&mut *p).memory.free(packet)};
        finish_bridge_cleanup(result,free)
    }

    // Complete or cancel reservations after every normal/error/unwind return.
    unsafe fn execute_owner_measurement(p:*mut NativeDispatch,request:crate::dispatch::OwnerItemMeasurement)
        ->BridgeResult<Option<u32>>{
        let measured=unsafe{measure_modal_item(p,request.owner,request.target,request.packet)};
        let dimensions=measured.as_ref().ok().copied().flatten();
        let published=crate::dispatch::finish_owner_measurement(unsafe{&mut (*p).crt},request,dimensions);
        measured.map(|_|published)
    }

    unsafe fn initialize_owner_items(p:*mut NativeDispatch,owner:u32,target:u32)->BridgeResult<bool>{
        let fixed=crate::dispatch::register_owner_items(unsafe{&mut (*p).crt},owner);
        for control in fixed{
            let Some(request)=crate::dispatch::reserve_fixed_owner_measurement(unsafe{&mut (*p).crt},control)else{return Ok(false);};
            if unsafe{execute_owner_measurement(p,request)}?.is_none(){return Ok(false);}
        }
        Ok(unsafe{(&*p).crt.window_proc.get(&owner).copied()}==Some(target))
    }

    unsafe fn execute_owner_deletion(p:*mut NativeDispatch,request:crate::dispatch::OwnerItemDeletion)->BridgeResult<u32>{
                let result=(||{
                    let packet=unsafe{(&mut *p).memory.allocate(20)}?;
                    let result=(||{
                        unsafe{(&mut *p).memory.write_bytes(packet,&request.bytes())}?;
                        unsafe{call_guest(p,&request.callback(packet))}.map(|_|())
                    })();
                    let free=unsafe{(&mut *p).memory.free(packet)};
                    finish_bridge_cleanup(result,free)
                })();
                let count=crate::dispatch::finish_owner_deletion(unsafe{&mut (*p).crt},request,result.is_ok());
                result.map(|_|count.unwrap_or(u32::MAX))

    }

    unsafe fn owner_item_message(p:*mut NativeDispatch,args:[u32;4])->BridgeResult<u32>{
        match crate::dispatch::owner_item_message(unsafe{&mut (*p).crt},args){
            crate::dispatch::OwnerItemReply::Value(value)=>Ok(value),
            crate::dispatch::OwnerItemReply::Delete(request)=>unsafe{execute_owner_deletion(p,request)},
            crate::dispatch::OwnerItemReply::Reset=>{
                // Bounded by the admitted item capacity. Each successful
                // callback retires one item; failure stops immediately.
                for _ in 0..=1024{
                    match crate::dispatch::reserve_owner_reset_item(unsafe{&mut (*p).crt},args[0]){
                        Ok(None)=>return Ok(0),
                        Ok(Some(request))=>{
                            if unsafe{execute_owner_deletion(p,request)}?==u32::MAX{return Ok(u32::MAX);}
                        },
                        Err(())=>return Ok(u32::MAX),
                    }
                }
                Ok(u32::MAX)
            },
            crate::dispatch::OwnerItemReply::Measure(request)=>
                Ok(unsafe{execute_owner_measurement(p,request)}?.unwrap_or(u32::MAX)),
        }
    }


    // Real i686 guest callbacks: record the packet address, modify only
    // itemHeight, and return a caller-selected handled flag.
    #[cfg(test)]
    fn owner_measurement_test_proc(d:&mut NativeDispatch,marker:u32,height:u32,handled:u32)->u32{
        let mut code=vec![0x8b,0x44,0x24,0x10,0xa3]; // mov eax,[esp+16]; mov [marker],eax
        code.extend_from_slice(&marker.to_le_bytes());
        code.extend_from_slice(&[0xc7,0x40,0x10]); // mov dword [eax+16],height
        code.extend_from_slice(&height.to_le_bytes());
        code.push(0xb8); // mov eax,handled
        code.extend_from_slice(&handled.to_le_bytes());
        code.extend_from_slice(&[0xc2,16,0]);
        d.memory.map_thunks(&code).unwrap()
    }

    #[test]
    fn owner_measurement_real_guest_packet_cleanup(){
        for (height,handled,expected) in [(22,1,Some((80,22))),(22,0,None),(0,1,None)]{
            let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
            let marker=d.memory.allocate(4).unwrap();
            let target=owner_measurement_test_proc(&mut d,marker,height,handled);
            d.crt.window_proc.insert(1,target);
            let item=crate::dispatch::ModalMeasureItem{kind:2,id:7,item:0,width:80,height:0,data:0xdeadbeef};
            let result=unsafe{measure_modal_item(&mut d,1,target,item)}.unwrap();
            assert_eq!(result,expected);
            let packet=d.memory.read_u32(marker).unwrap();
            assert_ne!(packet,0);
            assert!(d.memory.allocation_size(packet).is_err());
            d.memory.free(marker).unwrap();
        }
    }

    #[test]
    fn owner_measurement_real_fixed_and_variable_bridge(){
        use crate::dispatch::{owner_item_test_dialog,destroy_dialog_subtree};
        for (style,class,add,count,get,height) in [(0x12,"combobox",0x143,0x146,0x150,0x154),
                (0x20,"listbox",0x180,0x18b,0x199,0x1a1)]{
            let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
            let marker=d.memory.allocate(4).unwrap();
            let target=owner_measurement_test_proc(&mut d,marker,23,1);
            owner_item_test_dialog(&mut d.crt,target,style,class);
            let p=&mut d as *mut NativeDispatch;
            assert!(unsafe{initialize_owner_items(p,1,target)}.unwrap());
            if style==0x12{assert_ne!(d.memory.read_u32(marker).unwrap(),0);}
            assert_eq!(unsafe{owner_item_message(p,[2,add,0,0xdeadbeef])}.unwrap(),0);
            assert_eq!(unsafe{owner_item_message(p,[2,count,0,0])}.unwrap(),1);
            assert_eq!(unsafe{owner_item_message(p,[2,get,0,0])}.unwrap(),0xdeadbeef);
            assert_eq!(unsafe{owner_item_message(p,[2,height,0,0])}.unwrap(),23);
            let packet=d.memory.read_u32(marker).unwrap();
            assert_ne!(packet,0);
            assert!(d.memory.allocation_size(packet).is_err());
            destroy_dialog_subtree(&mut d.crt,1);
            assert!(!crate::dispatch::has_owner_items(&d.crt,2));
            d.memory.free(marker).unwrap();
        }
    }

    #[test]
    fn owner_measurement_rejected_callback_cancels_reservation(){
        use crate::dispatch::*;
        let mut d=NativeDispatch::new(GuestCallRegistry::new());
        owner_item_test_dialog(&mut d.crt,0x401000,0x20,"listbox");
        register_owner_items(&mut d.crt,1);
        let OwnerItemReply::Measure(request)=crate::dispatch::owner_item_message(
            &mut d.crt,[2,0x180,0,77])else{panic!("missing reservation");};
        assert!(!d.memory.is_executable(request.target));
        assert!(unsafe{execute_owner_measurement(&mut d,request)}.is_err());
        assert!(matches!(crate::dispatch::owner_item_message(
            &mut d.crt,[2,0x18b,0,0]),OwnerItemReply::Value(0)));
        assert!(matches!(crate::dispatch::owner_item_message(
            &mut d.crt,[2,0x180,0,88]),OwnerItemReply::Measure(_)));
    }

    // Normal modal teardown only: do not invoke fresh guest callbacks while
    // propagating a failed callback or pending native unwind.
    unsafe fn retire_modal_owner_items(p:*mut NativeDispatch,root:u32)->BridgeResult<()>{
        let controls=crate::dispatch::owner_destroy_controls(unsafe{&(*p).crt},root);
        for control in controls{
            if !crate::dispatch::has_owner_items(unsafe{&(*p).crt},control){continue;}
            for _ in 0..=1024{
                match crate::dispatch::reserve_owner_reset_item(unsafe{&mut (*p).crt},control){
                    Ok(None)=>break,
                    Ok(Some(request))=>{
                        if unsafe{execute_owner_deletion(p,request)}?==u32::MAX{
                            if !crate::dispatch::has_owner_items(unsafe{&(*p).crt},control){break;}
                            return Err("owner-item teardown changed during callback".into());
                        }
                    },
                    Err(())=>return Err("owner-item teardown reservation failed".into()),
                }
            }
        }
        Ok(())
    }

    unsafe fn destroy_owner_window(p:*mut NativeDispatch,hwnd:u32)->BridgeResult<u32>{
        if !crate::dispatch::owner_destroy_allowed(unsafe{&(*p).crt},hwnd){return Ok(0);}
        let result=unsafe{retire_modal_owner_items(p,hwnd)};
        // Even on unwind, retire the host window state without starting
        // another guest callback. Preserve the original bridge error.
        crate::dispatch::destroy_native_window_state(unsafe{&mut (*p).crt},hwnd);
        result.map(|_|1)
    }
