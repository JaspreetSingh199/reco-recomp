    #[test]
    fn sensor_hud_moves_monitor_overlay_viewport_crop_and_objective_together(){
        use std::cell::Cell;
        thread_local!{
            static ACCEPT:Cell<bool>=const{Cell::new(false)};
            static EDGE:Cell<[i32;4]>=const{Cell::new([0;4])};
            static CROP:Cell<[i32;4]>=const{Cell::new([0;4])};
            static TAB:Cell<[i32;2]>=const{Cell::new([0;2])};
        }
        extern "fastcall" fn group(p:u32)->u32{
            if !ACCEPT.with(|v|v.get()){return 0;}
            unsafe{
                let p=p as *const u32;
                assert_eq!(*p,2);
                for (i,dims) in [0x00ec010cu32,0x002a002a].into_iter().enumerate(){
                    let h=*p.add(0xbc/4+i) as *mut u32;*h.add(1)=dims;
                }
            }
            1
        }
        extern "fastcall" fn edge(x:i32,y:i32,w:i32,h:i32)->u32{EDGE.with(|v|v.set([x,y,w,h]));1}
        extern "fastcall" fn bind(node:u32,_target:u32,_x:i32,_y:i32,_root:u32,_r:u32)->u32{
            let p=unsafe{*(node as *const u32).add(1)} as *const i32;
            CROP.with(|v|v.set(unsafe{[*p.add(3),*p.add(5),*p.add(7),*p.add(9)]}));1
        }
        extern "fastcall" fn tab(_node:u32,_target:u32,_x:i32,_y:i32,root:u32,_image:u32,_r:u32)->u32{
            let p=root as *const i32;TAB.with(|v|v.set(unsafe{[*p,*p.add(1)]}));1
        }
        extern "thiscall" fn position(p:u32,x:i32,y:i32){
            let p=p as *mut i32;unsafe{*p.add(0x14/4)=x;*p.add(0x18/4)=y;}
        }
        let mut m=LiveMemory::default();
        m.map_image(0x004e6000,&[0u8;4096],&[3]).unwrap();
        m.map_image(0x004ed000,&[0u8;4096],&[3]).unwrap();
        let mut page=[0u8;4096];
        page[0x428+0xc..0x428+0x10].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&page,&[1]).unwrap();
        let mut headers=[[0u32;14];2];headers[0][1]=0x00760086;headers[1][1]=0x00150015;
        unsafe{
            for (i,(addr,x,y)) in [(0x004e6af4u32,0,962),(0x004e6bb0,50,1010)].into_iter().enumerate(){
                let o=std::slice::from_raw_parts_mut(addr as *mut u32,0xbc/4);
                o[0]=0x004d3428;o[0x14/4]=x;o[0x18/4]=y;o[0x34/4]=1;o[0x3c/4]=headers[i].as_mut_ptr() as u32;
            }
            std::slice::from_raw_parts_mut(0x004e6ac0 as *mut i32,4).copy_from_slice(&[0,962,134,1080]);
            std::slice::from_raw_parts_mut(0x004edb58 as *mut i32,6).copy_from_slice(&[10,970,110,1070,100,100]);
        }
        let mut cfg=[0u32;10];cfg[1]=4;cfg[3]=121;cfg[5]=63;cfg[7]=126;cfg[9]=105;
        let node=[4u32,cfg.as_ptr() as u32];
        let mut origin=[0i32,962];let mut crop=[0i32;4];
        let (code,objective)=LiveMemory::sensor_layout_code(200,1920,1080,
            group as *const () as u32,edge as *const () as u32,[bind as *const () as u32,tab as *const () as u32]).unwrap();
        let p=m.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32,u32,i32,i32,u32,u32)->u32=unsafe{std::mem::transmute(p)};
        run(node.as_ptr() as u32,0x004e6c6c,0,0,origin.as_mut_ptr() as u32,crop.as_mut_ptr() as u32);
        assert_eq!(origin,[0,962]);assert_eq!(headers[0][1],0x00760086);
        CROP.with(|v|assert_eq!(v.get(),[121,63,126,105]));
        EDGE.with(|v|assert_eq!(v.get(),[0;4]));
        ACCEPT.with(|v|v.set(true));
        run(node.as_ptr() as u32,0x004e6c6c,0,0,origin.as_mut_ptr() as u32,crop.as_mut_ptr() as u32);
        assert_eq!(origin,[0,844]);
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004e6ac0 as *const i32,4)},&[0,844,268,1080]);
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004edb58 as *const i32,6)},&[20,860,220,1060,200,200]);
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004e6bc4 as *const i32,2)},&[99,939]);
        CROP.with(|v|assert_eq!(v.get(),[242,126,253,211]));
        EDGE.with(|v|assert_eq!(v.get(),[20,860,200,200]));
        assert_eq!((cfg[3],cfg[5],cfg[7],cfg[9]),(121,63,126,105));
        let mut tab_cfg=[0u32;10];tab_cfg[5]=119;
        let node=[4u32,tab_cfg.as_ptr() as u32];
        let draw_tab:extern "fastcall" fn(u32,u32,i32,i32,u32,u32,u32)->u32=unsafe{std::mem::transmute(p+objective)};
        draw_tab(node.as_ptr() as u32,0x004e657c,0,0,origin.as_ptr() as u32,0,0);
        TAB.with(|v|assert_eq!(v.get(),[134,844]));
        assert_eq!(origin,[0,844]);
    }

    #[test]
    fn sensor_edge_installation_covers_initial_and_rebuild_call_atomically(){
        let mut page=vec![0u8;4096];
        let first=[0xe8,0x0c,0x09,0,0];
        let second=[0xe8,0x62,0x0c,0,0];
        page[0x3ff..0x404].copy_from_slice(&first);
        page[0xa9..0xae].copy_from_slice(&second);
        // A bad second signature must not leave the initial call patched.
        {
            let mut m=LiveMemory::default();
            let mut bad=page.clone();bad[0xa9]=0x90;
            m.map_image(0x00410000,&bad,&[5]).unwrap();
            assert!(m.install_sensor_half_edges().is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004103ff as *const u8,5)},&first);
        }
        let mut m=LiveMemory::default();
        m.map_image(0x00410000,&page,&[5]).unwrap();
        m.install_sensor_half_edges().unwrap();
        let destination=|site:u32|{
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,5)};
            assert_eq!(bytes[0],0xe8);
            (site+5).wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()))
        };
        let dst=destination(0x004103ff);
        assert_ne!(dst,0x00410d10);
        assert_eq!(dst,destination(0x004100a9));
    }

    #[test]
    fn sensor_half_edges_keep_full_rect_and_agree_with_endpoint_clip(){
        use std::cell::Cell;
        thread_local!{
            static HALF:Cell<u32>=const{Cell::new(0)};
            static RECT:Cell<*mut i32>=const{Cell::new(std::ptr::null_mut())};
            static INNER:Cell<[i32;4]>=const{Cell::new([0;4])};
        }
        extern "C" fn mode()->u32{HALF.with(|v|v.get())}
        extern "fastcall" fn original(x:i32,y:i32,w:i32,h:i32)->u32{
            RECT.with(|v|unsafe{std::slice::from_raw_parts_mut(v.get(),4).copy_from_slice(&[x,y,x+w,y+h]);});
            INNER.with(|v|v.set([x/2,y/2,x/2+w/2,y/2+h/2]));
            42
        }
        let mut rect=[0i32;4];
        RECT.with(|v|v.set(rect.as_mut_ptr()));
        let mut m=LiveMemory::default();
        let code=LiveMemory::sensor_edges_code(Some([mode as *const () as u32,original as *const () as u32,rect.as_mut_ptr() as u32])).unwrap();
        let run:extern "fastcall" fn(i32,i32,i32,i32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        for (x,y,w,h) in [(11,21,13,15),(10,20,13,15),(11,21,12,14),(10,20,12,14)]{
            HALF.with(|v|v.set(1));
            assert_eq!(run(x,y,w,h),42);
            assert_eq!(rect,[x,y,x+w,y+h]);
            assert_eq!(INNER.with(|v|v.get()),[x/2,y/2,(x+w)/2,(y+h)/2]);
        }
        HALF.with(|v|v.set(0));
        assert_eq!(run(11,21,13,15),42);
        assert_eq!(rect,[11,21,24,36]);
        assert_eq!(INNER.with(|v|v.get()),[5,10,11,17]);
    }

    #[test]
    fn nanite_shared_image_scales_positions_and_rect_transactionally(){
        extern "thiscall" fn init(_:u32,_:u32)->u32{77}
        extern "fastcall" fn resize(p:u32)->u32{
            let header=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,14)};
            if header[4]==0x1000{header[4]=0x2000;}
            p
        }
        extern "thiscall" fn position(p:u32,x:i32,y:i32){
            let obj=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,12)};
            obj[0x14/4]=x;obj[0x18/4]=y;
        }
        extern "thiscall" fn rect(p:u32,flag:u32,rect:*const [i32;4]){
            assert_eq!(flag,0);
            let obj=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,12)};
            obj[0x20/4..0x30/4].copy_from_slice(unsafe{&*rect});
        }
        let mut m=LiveMemory::default();
        for (page,offset) in [(0x004ce000,0x870usize),(0x004d3000,0x428)]{
            let mut bytes=vec![0u8;4096];
            bytes[offset+0xc..offset+0x10].copy_from_slice(&(position as *const () as u32).to_le_bytes());
            bytes[offset+0x18..offset+0x1c].copy_from_slice(&(rect as *const () as u32).to_le_bytes());
            m.map_image(page,&bytes,&[1]).unwrap();
        }
        let delta=1280u32; // 1920-wide target, center 960.
        let code=LiveMemory::nanite_code(150,resize as *const () as u32,
            Some([init as *const () as u32,&delta as *const u32 as u32])).unwrap();
        let run:extern "thiscall" fn(u32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut image=[0u32;14];
        image[4]=0x1000;
        let mut root=vec![0u32;0x270/4];
        root[0]=0x004ce870;
        root[0x14/4]=920;root[0x18/4]=8;
        root[0x20/4..0x30/4].copy_from_slice(&[900,4,970,24]);
        for (i,offset) in [0x3c,0xf8,0x1b4].into_iter().enumerate(){
            let child=&mut root[offset/4..];
            child[0]=0x004d3428;
            child[0x34/4]=u32::from(i==0);
            child[0x3c/4]=image.as_mut_ptr() as u32;
            child[0x14/4]=900+20*i as u32;
            child[0x18/4]=10;
        }
        let original=root.clone();
        // Refuse a shared header with inconsistent ownership before resizing.
        root[(0xf8+0x34)/4]=1;
        assert_eq!(run(root.as_mut_ptr() as u32,0),77);
        assert_eq!(image[4],0x1000);
        root=original.clone();
        // Allocation failure leaves geometry and pixel pointer unchanged.
        image[4]=0x3000;
        assert_eq!(run(root.as_mut_ptr() as u32,0),77);
        assert_eq!(root,original);
        assert_eq!(image[4],0x3000);
        image[4]=0x1000;
        assert_eq!(run(root.as_mut_ptr() as u32,0),77);
        assert_eq!(image[4],0x2000);
        assert_eq!(&root[0x20/4..0x30/4],&[870,6,975,36]);
        assert_eq!((root[0x14/4],root[0x18/4]),(900,12));
        for (i,offset) in [0x3c,0xf8,0x1b4].into_iter().enumerate(){
            let child=&root[offset/4..];
            assert_eq!(child[0x3c/4],image.as_ptr() as u32);
            assert_eq!((child[0x14/4],child[0x18/4]),(870+30*i as u32,15));
        }
    }

    #[test]
    fn shield_parent_transaction_controls_child_marker_and_font() {
        use std::cell::Cell;
        thread_local! {
            static REPLACEMENT:Cell<u32>=const{Cell::new(0)};
            static FONT_CALLS:Cell<u32>=const{Cell::new(0)};
        }
        extern "fastcall" fn bind(_:u32,parent:*mut u32,_a:u32,_b:u32,_c:u32,_d:u32,_e:u32)->u32{
            unsafe{*parent.add(0x3c/4)}
        }
        extern "fastcall" fn resize(image:*mut u32)->u32{
            let replacement=REPLACEMENT.with(Cell::get);
            if replacement!=0{unsafe{*image.add(4)=replacement;}}
            image as u32
        }
        extern "fastcall" fn position(parent:*mut u32,_edx:u32,x:u32,y:u32){
            unsafe{*parent.add(0x14/4)=x;*parent.add(0x18/4)=y;}
        }
        extern "fastcall" fn font(_:u32,_edx:u32,_face:u32,_h:u32,_w:u32,_weight:u32,_e:u32,_f:u32,_g:u32){
            FONT_CALLS.with(|v|v.set(v.get()+1));
        }
        let mut memory=LiveMemory::default();
        let mut vtable=vec![0u8;4096];
        vtable[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        memory.map_image(0x004d3000,&vtable,&[1]).unwrap();
        let mut image=[0u32;14];image[4]=0x1234;
        let mut parent=[0u32;0x4c4/4];
        parent[0]=0x004d3428;parent[0x34/4]=1;parent[0x3c/4]=image.as_mut_ptr() as u32;
        parent[0xbc/4]=0x004ce610;parent[0x360/4]=0x004ce320;
        parent[0x14/4]=1820;parent[0x18/4]=980;
        let mut text=[0u32;10];text[1]=3;text[5]=6;text[7]=7;
        let mut gauge=[0u32;10];gauge[1]=4;gauge[3]=4;gauge[5]=5;gauge[7]=10;gauge[9]=20;
        let config=[4,0,4,text.as_ptr() as u32,4,gauge.as_ptr() as u32];
        let entry=memory.map_thunks(&LiveMemory::shield_parent_code(200,resize as *const () as u32,
            Some([bind as *const () as u32,font as *const () as u32])).unwrap()).unwrap();
        // Original caller: 32 bytes of locals/saved regs, then five
        // arguments. Return the marker at local +0x1c for inspection.
        let mut shim=vec![0x83,0xec,0x20,0x6a,0,0x6a,0,0x6a,0,0x68];
        shim.extend_from_slice(&600u32.to_le_bytes());shim.push(0x68);shim.extend_from_slice(&1280u32.to_le_bytes());
        shim.push(0xb8);shim.extend_from_slice(&entry.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x8b,0x44,0x24,0x1c,0x83,0xc4,0x20,0xc3]);
        let run:extern "fastcall" fn(*const u32,*mut u32)->u32=unsafe{
            std::mem::transmute(memory.map_thunks(&shim).unwrap())
        };
        let original=parent;
        FONT_CALLS.with(|v|v.set(0));REPLACEMENT.with(|v|v.set(0));
        assert_eq!(run(config.as_ptr(),parent.as_mut_ptr()),100);
        assert_eq!(parent,original);assert_eq!(image[4],0x1234);
        assert_eq!(FONT_CALLS.with(Cell::get),0);
        REPLACEMENT.with(|v|v.set(0x5678));
        // Invalid gauge bounds prevent even the parent image replacement.
        gauge[9]=3;
        assert_eq!(run(config.as_ptr(),parent.as_mut_ptr()),100);
        assert_eq!(parent,original);assert_eq!(image[4],0x1234);
        gauge[9]=20;
        assert_eq!(run(config.as_ptr(),parent.as_mut_ptr()),200);
        assert_eq!(image[4],0x5678);
        assert_eq!((parent[0x14/4],parent[0x18/4]),(1720,880));
        assert_eq!(FONT_CALLS.with(Cell::get),1);
    }

    #[test]
    fn font_space_advance_follows_successful_atlas_resize() {
        use std::cell::Cell;
        thread_local! {
            static IMAGE:Cell<u32>=const{Cell::new(0)};
            static BUFFER:Cell<u32>=const{Cell::new(0)};
            static COUNT:Cell<u32>=const{Cell::new(95)};
        }
        extern "fastcall" fn loader(_:u32)->u32{IMAGE.with(Cell::get)}
        extern "C" fn alloc(_:u32)->u32{BUFFER.with(Cell::get)}
        extern "C" fn release(_:u32){}
        extern "fastcall" fn parser(record:*mut u32)->u32 {
            unsafe {
                let image=*record as *const u8;
                let width=u16::from_le_bytes([*image.add(4),*image.add(5)]) as u32;
                *record.add(1)=width/95-1;
            }
            COUNT.with(Cell::get)
        }
        let mut memory=LiveMemory::default();
        let old=[0u16;190];
        let mut output=[0u16;760];
        let mut header=[0u8;56];
        header[0..4].copy_from_slice(&190u32.to_le_bytes());
        header[4..6].copy_from_slice(&190u16.to_le_bytes());
        header[6..8].copy_from_slice(&1u16.to_le_bytes());
        header[9]=0x21;
        header[16..20].copy_from_slice(&(old.as_ptr() as u32).to_le_bytes());
        header[52..56].copy_from_slice(&190u32.to_le_bytes());
        let original=header;
        let image=header.as_mut_ptr() as u32;
        IMAGE.with(|v|v.set(image));
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let atlas=memory.map_thunks(&LiveMemory::font_atlas_code(200,false,Some([
            loader as *const () as u32,&malloc as *const u32 as u32,&free as *const u32 as u32
        ])).unwrap()).unwrap();
        let load=memory.map_thunks(&LiveMemory::font_record_load_code(atlas)).unwrap();
        // Test-call shim reproduces the verified caller's EBP record pointer.
        let mut shim=vec![0x55,0x89,0xcd,0x31,0xc9,0xb8];
        shim.extend_from_slice(&load.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5d,0xc3]);
        let load:extern "fastcall" fn(*mut u32)->u32=unsafe{
            std::mem::transmute(memory.map_thunks(&shim).unwrap())
        };
        let parse:extern "fastcall" fn(*mut u32)->u32=unsafe{
            std::mem::transmute(memory.map_thunks(&LiveMemory::font_record_parse_code(parser as *const () as u32)).unwrap())
        };
        let mut record=[image,0];
        BUFFER.with(|v|v.set(0));
        assert_eq!(load(record.as_mut_ptr()),image);
        assert_eq!(header,original);
        assert_eq!(record[1],u32::MAX);
        assert_eq!(parse(record.as_mut_ptr()),95);
        assert_eq!(record[1],1);
        BUFFER.with(|v|v.set(output.as_mut_ptr() as u32));
        assert_eq!(load(record.as_mut_ptr()),image);
        assert_eq!(u16::from_le_bytes(header[4..6].try_into().unwrap()),380);
        assert_eq!(record[1],2);
        assert_eq!(parse(record.as_mut_ptr()),95);
        assert_eq!(record[1],2); // not the resized parser's unscaled subtraction (3)
        record[1]=2;
        COUNT.with(|v|v.set(94));
        assert_eq!(parse(record.as_mut_ptr()),94);
        assert_eq!(record[1],3); // failed parse is left to original error handling
    }

    #[test]
    fn font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load() {
        use std::cell::Cell;
        thread_local! {
            static IMAGE:Cell<u32>=const{Cell::new(0)};
            static BUFFER:Cell<u32>=const{Cell::new(0)};
            static SIZE:Cell<u32>=const{Cell::new(0)};
            static FREED:Cell<u32>=const{Cell::new(0)};
        }
        extern "fastcall" fn loader(_:u32)->u32{IMAGE.with(Cell::get)}
        extern "C" fn alloc(n:u32)->u32{SIZE.with(|v|v.set(n));BUFFER.with(Cell::get)}
        extern "C" fn release(p:u32){FREED.with(|v|v.set(p))}
        let mut memory=LiveMemory::default();
        let mut header=[0u8;56];
        // Two rows, including an all-key column that the retail parser can
        // still detect after scaling. No retail data is used in the fixture.
        let old=[1u16,0,2,3,0,4];
        let mut output=[0u16;15];
        let old_ptr=old.as_ptr() as u32;
        let image=header.as_mut_ptr() as u32;
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let stubs=[loader as *const () as u32,&malloc as *const u32 as u32,&free as *const u32 as u32];
        header[0..4].copy_from_slice(&6u32.to_le_bytes());
        header[4..6].copy_from_slice(&3u16.to_le_bytes());
        header[6..8].copy_from_slice(&2u16.to_le_bytes());
        header[9]=0x21;
        header[16..20].copy_from_slice(&old_ptr.to_le_bytes());
        header[52..56].copy_from_slice(&3u32.to_le_bytes());
        IMAGE.with(|v|v.set(image));
        let unchanged=header;
        let entry=memory.map_thunks(&LiveMemory::font_atlas_code(150,false,Some(stubs)).unwrap()).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        BUFFER.with(|v|v.set(0));
        assert_eq!(run(0),image);
        assert_eq!(header,unchanged);
        assert_eq!(FREED.with(Cell::get),0);
        assert_eq!(SIZE.with(Cell::get),30);
        SIZE.with(|v|v.set(0));
        BUFFER.with(|v|v.set(output.as_mut_ptr() as u32));
        let original=memory.map_thunks(&LiveMemory::font_atlas_code(100,false,Some(stubs)).unwrap()).unwrap();
        let run_original:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(original)};
        assert_eq!(run_original(0),image);
        assert_eq!(header,unchanged);
        assert_eq!(SIZE.with(Cell::get),0);
        header[9]=0x23; // unsupported auxiliary/keyed form before parsing
        assert_eq!(run(0),image);
        assert_eq!(SIZE.with(Cell::get),0);
        header[9]=0x21;
        assert_eq!(run(0),image);
        assert_eq!(u32::from_le_bytes(header[0..4].try_into().unwrap()),15);
        assert_eq!(u16::from_le_bytes(header[4..6].try_into().unwrap()),5);
        assert_eq!(u16::from_le_bytes(header[6..8].try_into().unwrap()),3);
        assert_eq!(u32::from_le_bytes(header[52..56].try_into().unwrap()),5);
        assert_eq!(FREED.with(Cell::get),old_ptr);
        assert_eq!(output,[1,1,0,0,2,1,1,0,0,2,3,3,0,0,4]);
        IMAGE.with(|v|v.set(0));
        assert_eq!(run(0),0);
        // The sprite path accepts indices, but the font parser still refuses
        // the very same header. Palette bytes and ownership do not change.
        let mut indexed=[0u8;56];
        let indices=[1u8,0,2,3];
        let palette=[0u16;256];
        let mut enlarged=[0u8;16];
        indexed[0..4].copy_from_slice(&4u32.to_le_bytes());
        indexed[4..6].copy_from_slice(&2u16.to_le_bytes());
        indexed[6..8].copy_from_slice(&2u16.to_le_bytes());
        indexed[9]=0x20;
        indexed[14..16].copy_from_slice(&256u16.to_le_bytes());
        indexed[16..20].copy_from_slice(&(indices.as_ptr() as u32).to_le_bytes());
        indexed[24..28].copy_from_slice(&(palette.as_ptr() as u32).to_le_bytes());
        indexed[52..56].copy_from_slice(&2u32.to_le_bytes());
        let original=indexed;
        let image=indexed.as_mut_ptr() as u32;
        IMAGE.with(|v|v.set(image));
        BUFFER.with(|v|v.set(enlarged.as_mut_ptr() as u32));
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        assert_eq!(run(0),image);
        assert_eq!(indexed,original);
        assert_eq!(SIZE.with(Cell::get),0);
        let sprite:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(
            memory.map_thunks(&LiveMemory::font_atlas_code(200,true,Some(stubs)).unwrap()).unwrap())};
        BUFFER.with(|v|v.set(0));
        assert_eq!(sprite(0),image);
        assert_eq!(indexed,original);
        assert_eq!(FREED.with(Cell::get),0);
        BUFFER.with(|v|v.set(enlarged.as_mut_ptr() as u32));
        assert_eq!(sprite(0),image);
        assert_eq!(SIZE.with(Cell::get),16);
        assert_eq!(FREED.with(Cell::get),indices.as_ptr() as u32);
        assert_eq!(&indexed[4..8],&[4,0,4,0]);
        assert_eq!(&indexed[14..16],&original[14..16]);
        assert_eq!(&indexed[24..28],&original[24..28]);
        assert_eq!(enlarged,[1,1,0,0,1,1,0,0,2,2,3,3,2,2,3,3]);
    }

