    #[test]
    fn static_menu_image_scales_only_owned_fitting_images(){
        use std::cell::Cell;
        thread_local!{static CALLS:Cell<u32>=const{Cell::new(0)};}
        extern "fastcall" fn resize(p:u32)->u32{
            CALLS.with(|v|v.set(v.get()+1));
            let h=unsafe{std::slice::from_raw_parts_mut(p as *mut u16,4)};
            h[2]*=2;h[3]*=2;
            p
        }
        extern "thiscall" fn position(p:u32,x:i32,y:i32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,12)};
            o[5]=x;o[6]=y;
        }
        let mut m=LiveMemory::default();
        let mut vt=vec![0u8;4096];
        vt[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&vt,&[1]).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1000,800).unwrap()).unwrap();
        let code=LiveMemory::menu_image_code(200,1000,800,resize as *const () as u32,layout).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        // Rust fastcall ECX=object, EDX=x, stack=y. Recreate retail ESI and
        // the original two pushed coordinates before invoking the real hook.
        let mut shim=vec![0x56,0x89,0xce,0xff,0x74,0x24,0x08,0x52,0xb8];
        shim.extend_from_slice(&thunk.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5e,0xc2,0x04,0x00]);
        let run:extern "fastcall" fn(u32,i32,i32)=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        let mut header=[0u16;28];
        let mut obj=[0u32;47];
        obj[0]=0x004d3428;obj[0x3c/4]=header.as_mut_ptr() as u32;
        for (owner,x,y,expected) in [(1,100,200,true),(0,100,200,false),
            (1,850,200,false),(1,100,750,false),(1,-1,200,false)]{
            obj[0x34/4]=owner;header[2]=100;header[3]=50;
            CALLS.with(|v|v.set(0));
            run(obj.as_mut_ptr() as u32,x,y);
            assert_eq!((obj[5] as i32,obj[6] as i32),(x,y));
            assert_eq!(CALLS.with(|v|v.get()),u32::from(expected));
            assert_eq!((header[2],header[3]),if expected{(200,100)}else{(100,50)});
        }
    }

