    #[test]
    fn hud_loader_patches_both_paths_only_after_signature_validation() {
        let mut page=vec![0u8;4096];
        let primary=[0xe8,0x27,0x04,0,0];
        let fallback=[0xe8,0x2a,0,0,0];
        let thunk=[0xb8,0x30,0xdd,0x46,0,0xc3];
        page[0x904..0x909].copy_from_slice(&primary);
        {
            let mut memory=LiveMemory::default();
            memory.map_image(0x0046d000,&page,&[5]).unwrap();
            assert!(memory.install_hud_loader_thunks(&thunk,1).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0046d904 as *const u8,5)},&primary);
        }
        page[0x911..0x916].copy_from_slice(&fallback);
        let mut memory=LiveMemory::default();
        memory.map_image(0x0046d000,&page,&[5]).unwrap();
        memory.install_hud_loader_thunks(&thunk,1).unwrap();
        for (site,expected) in [(0x0046d904u32,0x0046dd30u32),(0x0046d911,0x0046d940)] {
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,5)};
            assert_eq!(bytes[0],0xe8);
            let target=(site+5).wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()));
            let code=unsafe{std::slice::from_raw_parts(target as *const u8,6)};
            assert_eq!(code[0],0xb8);
            assert_eq!(u32::from_le_bytes(code[1..5].try_into().unwrap()),expected);
            assert_eq!(code[5],0xc3);
        }
    }

    #[test]
    fn custom_screen_origin_matches_extended_render_height(){
        let expected=[0x89,0xbe,0x44,0xa9,0,0,0xc7,0x86,0x48,0xa9,0,0,0x90,0,0,0];
        for (w,h,y) in [(800,600,144u32),(1024,768,144),(1280,720,120),
                           (1280,800,160),(1920,1080,300),(3840,2160,840)]{
            let mut m=LiveMemory::default();
            let mut page=vec![0x90u8;4096];
            page[0x6c6..0x6d6].copy_from_slice(&expected);
            m.map_image(0x004b9000,&page,&[5]).unwrap();
            m.install_custom_screen_origin(w,h).unwrap();
            let code=unsafe{std::slice::from_raw_parts(0x004b9000 as *const u8,4096)};
            page[0x6d2..0x6d6].copy_from_slice(&y.to_le_bytes());
            // The left-anchor store, all surrounding bytes and original
            // selectors must remain byte-for-byte identical.
            assert_eq!(code,page.as_slice());
        }
        for corrupt in [0x6c6,0x6cc]{
            let mut m=LiveMemory::default();
            let mut page=vec![0x90u8;4096];
            page[0x6c6..0x6d6].copy_from_slice(&expected);
            page[corrupt]^=1;
            m.map_image(0x004b9000,&page,&[5]).unwrap();
            assert!(m.install_custom_screen_origin(1920,1080).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004b9000 as *const u8,4096)},page.as_slice());
        }
    }

    #[test]
    fn ui_image_loader_checks_all_reticle_sites_before_patching(){
        let mut font=vec![0u8;4096];
        let mut reticle=vec![0u8;4096];
        let font_call=[0xe8,0x50,0xe8,0xff,0xff];
        let sites=[(0x7ee,[0xe8,0x0d,0xd1,0x05,0x00]),
            (0x7fe,[0xe8,0xfd,0xd0,0x05,0x00]),
            (0x80e,[0xe8,0xed,0xd0,0x05,0x00]),
            (0xb8a,[0xe8,0x71,0xcd,0x05,0x00]),
            (0xb9a,[0xe8,0x61,0xcd,0x05,0x00]),
            (0xbaa,[0xe8,0x51,0xcd,0x05,0x00]),
            (0xbba,[0xe8,0x41,0xcd,0x05,0x00]),
            (0xbca,[0xe8,0x31,0xcd,0x05,0x00])];
        font[0xab..0xb0].copy_from_slice(&font_call);
        let parser_call=[0xe8,0x64,0x00,0x00,0x00];
        font[0xc7..0xcc].copy_from_slice(&parser_call);
        for (off,call) in sites[..sites.len()-1].iter(){reticle[*off..*off+5].copy_from_slice(call);}
        {
            let mut m=LiveMemory::default();
            m.map_image(0x0046f000,&font,&[5]).unwrap();
            m.map_image(0x00410000,&reticle,&[5]).unwrap();
            assert!(m.install_font_atlas_scale(150).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0046f0ab as *const u8,5)},&font_call);
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004107ee as *const u8,5)},&sites[0].1);
        }
        let (off,call)=sites[sites.len()-1];
        reticle[off..off+5].copy_from_slice(&call);
        {
            let mut wrong_parser=font.clone();
            wrong_parser[0xc7]=0x90;
            let mut m=LiveMemory::default();
            m.map_image(0x0046f000,&wrong_parser,&[5]).unwrap();
            m.map_image(0x00410000,&reticle,&[5]).unwrap();
            assert!(m.install_font_atlas_scale(150).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0046f0ab as *const u8,5)},&font_call);
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004107ee as *const u8,5)},&sites[0].1);
        }
        let mut m=LiveMemory::default();
        m.map_image(0x0046f000,&font,&[5]).unwrap();
        m.map_image(0x00410000,&reticle,&[5]).unwrap();
        m.install_font_atlas_scale(100).unwrap();
        assert_eq!(unsafe{std::slice::from_raw_parts(0x0046f0ab as *const u8,5)},&font_call);
        m.install_font_atlas_scale(150).unwrap();
        let target=|site:u32|{
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,5)};
            assert_eq!(bytes[0],0xe8);
            (site+5).wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()))
        };
        let thunk=target(0x0046f0ab);
        assert_ne!(thunk,0x0046d900);
        assert_ne!(target(0x0046f0c7),0x0046f130);
        assert_ne!(target(0x0046f0c7),thunk);
        let reticle=target(0x004107ee);
        assert_ne!(reticle,thunk);
        for (off,_) in sites {assert_eq!(target(0x00410000+off as u32),reticle);}
    }

    #[test]
    fn hud_stats_text_patch_checks_signatures_before_writes(){
        let mut stats=vec![0u8;4096];
        stats[0x8c4..0x8c9].copy_from_slice(&[0xe8,0x07,0x32,0,0]);
        stats[0x8fe..0x901].copy_from_slice(&[0x8d,0x47,0xec]);
        stats[0x901..0x904].copy_from_slice(&[0x83,0xc7,0x14]);
        {
            let mut m=LiveMemory::default();
            m.map_image(0x00410000,&stats,&[5]).unwrap();
            assert!(m.install_hud_stats_text_scale(200).is_err());
            assert_eq!(unsafe{*(0x00410903 as *const u8)},20);
        }
        stats[0x91d..0x920].copy_from_slice(&[0x83,0xc0,0x0a]);
        let mut m=LiveMemory::default();
        m.map_image(0x00410000,&stats,&[5]).unwrap();
        m.install_hud_stats_text_scale(300).unwrap();
        assert_eq!(unsafe{*(0x00410900 as *const i8)},-60);
        assert_eq!(unsafe{*(0x00410903 as *const u8)},60);
        assert_eq!(unsafe{*(0x0041091f as *const u8)},30);
    }

    #[test]
    fn weapon_layout_insets_are_atomic_on_private_copy(){
        let mut original=vec![0u8;0x10c];
        original[0x86..0x89].copy_from_slice(&[0x83,0xc7,0x03]);
        original[0x8d..0x90].copy_from_slice(&[0x8d,0x42,0xfe]);
        original[0x90..0x93].copy_from_slice(&[0x8d,0x51,0x0c]);
        original[0xed..0xf1].copy_from_slice(&[0x8d,0x44,0x05,0xff]);
        let mut copy=original.clone();
        assert!(LiveMemory::weapon_layout_insets(300,&mut copy).is_err());
        assert_eq!(copy,original);
        original[0xfc..0x100].copy_from_slice(&[0x8d,0x44,0x03,0xff]);
        let mut copy=original.clone();
        LiveMemory::weapon_layout_insets(300,&mut copy).unwrap();
        assert_eq!((copy[0x88],copy[0x8f] as i8,copy[0x92],copy[0xf0] as i8,copy[0xff] as i8),
                   (9,-6,36,-3,-3));
        assert_eq!((original[0x88],original[0x8f] as i8,original[0x92]),(3,-2,12));
        // A synthetic image is never treated as the verified retail routine.
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];
        page[0x70..0x17c].copy_from_slice(&original);
        m.map_image(0x00414000,&page,&[5]).unwrap();
        assert!(m.map_scaled_weapon_layout(300).is_err());
    }

    #[test]
    fn timer_ui_layout_scales_measured_bounds_and_anchor(){
        extern "fastcall" fn parser(_:u32,x:*mut i32,y:*mut i32,_:u32)->u32{
            unsafe{*x=570;*y=12;}1
        }
        extern "fastcall" fn finish(_:u32)->u32{77}
        let mut m=LiveMemory::default();
        let code=LiveMemory::timer_layout_code(200,640,Some(parser as *const () as u32)).unwrap();
        let run:extern "fastcall" fn(u32,*mut i32,*mut i32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let (mut x,mut y)=(0,0);
        assert_eq!(run(0,&mut x,&mut y,0),1);
        assert_eq!((x,y),(500,24));
        let center=LiveMemory::timer_layout_code(200,320,Some(parser as *const () as u32)).unwrap();
        let center_call:extern "fastcall" fn(u32,*mut i32,*mut i32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&center).unwrap())};
        assert_eq!(center_call(0,&mut x,&mut y,0),1);
        assert_eq!((x,y),(820,24));
        let slot=finish as *const () as u32;
        let bounds=LiveMemory::timer_bounds_code(300,&slot as *const u32 as u32).unwrap();
        let finish_call:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&bounds).unwrap())};
        let mut obj=[0i32;16];
        obj[0x20/4]=5;obj[0x24/4]=7;
        assert_eq!(finish_call(obj.as_mut_ptr() as u32),77);
        assert_eq!((obj[0x28/4],obj[0x2c/4]),(185,52));
        extern "thiscall" fn set_rect(this:u32,flags:u32,rect:*const [i32;4])->u32{
            assert_eq!(this,0x1234);
            assert_eq!(flags,0);
            assert_eq!(unsafe{*rect},[500,24,620,54]);
            88
        }
        let mut vtable=[0u32;7];
        vtable[6]=set_rect as *const () as u32;
        let entry=m.map_thunks(&LiveMemory::timer_rect_code(200).unwrap()).unwrap();
        let call:extern "fastcall" fn(u32,u32,*mut [i32;4])->u32=unsafe{std::mem::transmute(entry)};
        let mut rect=[500,24,111,222]; // stale previous STATS label bounds
        assert_eq!(call(0x1234,vtable.as_ptr() as u32,&mut rect),88);
        assert_eq!(rect,[500,24,620,54]);
    }

    #[test]
    fn timer_ui_scale_preflights_reused_rect_call(){
        let mut stats=vec![0u8;4096];let mut timer=vec![0u8;4096];
        let parser=[0xe8,0x4f,0x31,0,0];
        let constructor=[0xff,0x15,0x38,0xe8,0x4c,0];
        stats[0x97c..0x981].copy_from_slice(&parser);
        timer[0x20..0x26].copy_from_slice(&constructor);
        {
            let mut m=LiveMemory::default();
            m.map_image(0x00410000,&stats,&[5]).unwrap();
            m.map_image(0x0040f000,&timer,&[5]).unwrap();
            assert!(m.install_timer_ui_scale(200).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0041097c as *const u8,5)},&parser);
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0040f020 as *const u8,6)},&constructor);
        }
        let layout=[0x6a,0x00,0xff,0x52,0x18];
        stats[0x9bf..0x9c4].copy_from_slice(&layout);
        let mut m=LiveMemory::default();
        m.map_image(0x00410000,&stats,&[5]).unwrap();
        m.map_image(0x0040f000,&timer,&[5]).unwrap();
        m.install_timer_ui_scale(100).unwrap();
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004109bf as *const u8,5)},&layout);
        m.install_timer_ui_scale(200).unwrap();
        assert_eq!(unsafe{*(0x004109bf as *const u8)},0xe8);
    }

    #[test]
    fn ui_group_transaction_keeps_pixels_and_anchor_atomic(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BUFFERS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static FREED:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static CALLS:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUFFERS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn release(p:u32){FREED.with(|b|b.borrow_mut().push(p));}
        extern "fastcall" fn layout(_:u32)->u32{CALLS.with(|v|v.set(v.get()+1));123}
        let mut memory=LiveMemory::default();
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let code=LiveMemory::ui_group_code(200,3,0xd8,[layout as *const () as u32;2],
            Some([&malloc as *const u32 as u32,&free as *const u32 as u32])).unwrap();
        let entry=memory.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        let mut object=[0u32;64];
        let old=[[1u8,2],[3,4],[5,6]];
        let mut headers=[[0u8;56];3];
        let mut new=[[0u8;8];3];
        for i in 0..3 {
            let h=&mut headers[i];
            h[0..4].copy_from_slice(&2u32.to_le_bytes());
            h[4..6].copy_from_slice(&2u16.to_le_bytes());
            h[6..8].copy_from_slice(&1u16.to_le_bytes());
            h[9]=0x20;
            h[16..20].copy_from_slice(&(old[i].as_ptr() as u32).to_le_bytes());
            h[52..56].copy_from_slice(&2u32.to_le_bytes());
            object[0xbc/4+i]=h.as_mut_ptr() as u32;
        }
        object[0xd8/4]=638;
        object[0xdc/4]=479;
        let original=headers;
        let original_object=object;
        let first=new[0].as_mut_ptr() as u32;
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        assert_eq!(run(object.as_mut_ptr() as u32),123);
        assert_eq!(headers,original);
        assert_eq!(object,original_object);
        FREED.with(|b|assert_eq!(&*b.borrow(),&[first]));
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(object.as_mut_ptr() as u32),123);
        assert_eq!(object[0xd8/4],636);
        assert_eq!(object[0xdc/4],478);
        for i in 0..3 {
            assert_eq!(&headers[i][4..6],&4u16.to_le_bytes());
            assert_eq!(&headers[i][6..8],&2u16.to_le_bytes());
            assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);
        }
        FREED.with(|b|assert_eq!(&*b.borrow(),&[old[2].as_ptr() as u32,old[1].as_ptr() as u32,old[0].as_ptr() as u32]));
        CALLS.with(|v|assert_eq!(v.get(),2));

        // Seven-state weapon layout skips two embedded fields, and anchors
        // relative to the center/top rather than the modes' right/bottom.
        extern "fastcall" fn scaled_layout(_:u32)->u32{CALLS.with(|v|v.set(v.get()+1));456}
        let code=LiveMemory::ui_group_code(150,7,0x388,[layout as *const () as u32,scaled_layout as *const () as u32],
            Some([&malloc as *const u32 as u32,&free as *const u32 as u32])).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(memory.map_thunks(&code).unwrap())};
        let mut weapon=[0u32;0x390/4];
        let old=[[1u8,2,3,4];7];
        let mut headers=[[0u8;56];7];
        let mut new=[[0u8;12];7];
        for i in 0..7 {
            let h=&mut headers[i];
            h[0..4].copy_from_slice(&2u32.to_le_bytes());
            h[4..6].copy_from_slice(&2u16.to_le_bytes());
            h[6..8].copy_from_slice(&1u16.to_le_bytes());
            h[9]=if i%2==0 {0x21} else {0x20};
            h[16..20].copy_from_slice(&(old[i].as_ptr() as u32).to_le_bytes());
            h[52..56].copy_from_slice(&2u32.to_le_bytes());
            weapon[0xbc/4+i+if i>=5 {2}else{0}]=h.as_mut_ptr() as u32;
        }
        weapon[0xd0/4]=0x12345678;weapon[0xd4/4]=0x23456789;
        weapon[0x388/4]=318;weapon[0x38c/4]=3;
        let before=weapon;
        let original=headers;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new[..6].iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(weapon.as_mut_ptr() as u32),123);
        assert_eq!(weapon,before);
        assert_eq!(headers,original);
        FREED.with(|b|assert_eq!(b.borrow().len(),6));
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(weapon.as_mut_ptr() as u32),456);
        assert_eq!(weapon[0x388/4],317);
        assert_eq!(weapon[0x38c/4],5);
        assert_eq!(&weapon[0xd0/4..0xd8/4],&before[0xd0/4..0xd8/4]);
        for i in 0..7 {
            assert_eq!(&headers[i][4..8],&[3,0,2,0]);
            if i%2==0 {
                assert_eq!(new[i],[1,2,1,2,3,4,1,2,1,2,3,4]);
            }else{
                assert_eq!(&new[i][..6],&[1,1,2,1,1,2]);
            }
        }
        FREED.with(|b|assert_eq!(b.borrow().len(),7));
        CALLS.with(|v|assert_eq!(v.get(),4));
    }

    #[test]
    fn shield_child_geometry_uses_committed_dpi_and_preserves_source_config() {
        // Synthetic original binders only capture the fields they consume.
        extern "fastcall" fn text(cfg:*const u32,out:*mut i32,a:u32,b:u32,c:u32)->u32 {
            assert_eq!((a,b,c),(0,0,0));
            unsafe {
                let data=*cfg.add(1) as *const i32;
                *out=*data.add(3);
                *out.add(1)=*data.add(5);
                *out.add(2)=*data.add(7);
            }
            1
        }
        extern "fastcall" fn gauge(cfg:*const u32,out:*mut i32,a:u32,b:u32,c:u32,d:u32)->u32 {
            assert_eq!((a,b,c,d),(0,0,0,0));
            unsafe {
                let data=*cfg.add(1) as *const i32;
                for (i,field) in [3,5,7,9].into_iter().enumerate(){*out.add(i)=*data.add(field);}
            }
            1
        }
        let mut memory=LiveMemory::default();
        let mut data=[0i32;10];
        data[1]=4;data[3]=-3;data[5]=5;data[7]=9;data[9]=14;
        let before=data;
        let cfg=[4u32,data.as_ptr() as u32];
        let mut out=[0i32;4];
        for (is_gauge,target) in [(false,text as *const () as u32),(true,gauge as *const () as u32)] {
            let child=memory.map_thunks(&LiveMemory::shield_child_code(is_gauge,target).unwrap()).unwrap();
            for scale in [100u32,150,200] {
                // Reproduce the outer initializer's stack local and ABI.
                let mut shim=vec![0x83,0xec,0x20,0xc7,0x44,0x24,0x1c];
                shim.extend_from_slice(&scale.to_le_bytes());
                for _ in 0..(if is_gauge{4}else{3}){shim.extend_from_slice(&[0x6a,0]);}
                shim.push(0xb8);shim.extend_from_slice(&child.to_le_bytes());
                shim.extend_from_slice(&[0xff,0xd0,0x83,0xc4,0x20,0xc3]);
                let invoke:extern "fastcall" fn(*const u32,*mut i32)->u32=unsafe{
                    std::mem::transmute(memory.map_thunks(&shim).unwrap())
                };
                assert_eq!(invoke(cfg.as_ptr(),out.as_mut_ptr()),1);
                let expected=match (is_gauge,scale) {
                    (false,100)=>[-3,5,9], (false,150)=>[-3,8,14], (false,200)=>[-3,10,18],
                    (true,100)=>[-3,5,9], (true,150)=>[-5,8,14], (true,200)=>[-6,10,19],
                    _=>unreachable!(),
                };
                assert_eq!(&out[..3],&expected);
                if is_gauge{assert_eq!(out[3],match scale{100=>14,150=>22,200=>29,_=>unreachable!()});}
                assert_eq!(data,before);
            }
        }
    }

    #[test]
    fn decoded_menu_animation_uses_same_scaled_restore_bounds_and_pixels(){
        use std::cell::RefCell;
        thread_local!{static FRAME:RefCell<(i32,i32,u32,u32,Vec<u16>)>=RefCell::new((0,0,0,0,Vec::new()));}
        extern "fastcall" fn draw(p:u32,x:i32,y:i32,key:u32,rect:u32)->u32{
            assert_eq!((key,rect),(0,0));
            let h=unsafe{std::slice::from_raw_parts(p as *const u32,14)};
            let w=h[1]&0xffff;let hgt=h[1]>>16;
            assert_eq!(h[13],w);
            let pixels=unsafe{std::slice::from_raw_parts(h[4] as *const u16,(w*hgt) as usize)}.to_vec();
            FRAME.with(|f|*f.borrow_mut()=(x,y,w,hgt,pixels));
            77
        }
        extern "thiscall" fn bounds(p:u32,r:*const [i32;4]){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,16)};
            o[8..12].copy_from_slice(unsafe{&*r});
        }
        let mut m=LiveMemory::default();
        let mut v=vec![0u8;4096];
        v[0x264..0x268].copy_from_slice(&(bounds as *const () as u32).to_le_bytes());
        m.map_image(0x004d4000,&v,&[1]).unwrap();
        let mut scratch=[0u16;24];
        let (code,off)=LiveMemory::menu_anim_code(200,1000,800,scratch.as_mut_ptr() as u32,draw as *const () as u32).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        // ECX=object, EDX=animation, stack=x,y: match 4bfead's ESI
        // object, ECX decoded header, EDX x and three stack arguments.
        let mut a=vec![0x56,0x89,0xce,0x89,0xd1,0x8b,0x54,0x24,0x08,0x6a,0,0x6a,0,0xff,0x74,0x24,0x14,0xb8];
        a.extend_from_slice(&thunk.to_le_bytes());
        a.extend_from_slice(&[0xff,0xd0,0x5e,0xc2,8,0]);
        let run:extern "fastcall" fn(u32,u32,i32,i32)->u32=unsafe{std::mem::transmute(m.map_thunks(&a).unwrap())};
        let mut b=vec![0x56,0x89,0xce,0x52,0xb8];
        b.extend_from_slice(&(thunk+off).to_le_bytes());
        b.extend_from_slice(&[0xff,0xd0,0x5e,0xc3]);
        let set:extern "fastcall" fn(u32,*mut [i32;4])=unsafe{std::mem::transmute(m.map_thunks(&b).unwrap())};
        let mut info=[0u16;20];info[7]=16;
        let pixels=[1u16,2,3,4,5,6];
        let mut header=[0u32;20];header[0]=12;header[1]=3|(2<<16);
        header[4]=pixels.as_ptr() as u32;header[13]=3;header[18]=info.as_mut_ptr() as u32;
        let before=header;
        let mut object=[0u32;81];object[0]=0x004d4248;object[13]=header.as_mut_ptr() as u32;
        let addr=object.as_mut_ptr() as u32;
        for (x,y,enabled) in [(10,20,true),(995,20,false),(10,797,false)]{
            object[5]=x as u32;object[6]=y as u32;
            let mut rect=[x,y,x+3,y+2];
            set(addr,&mut rect);
            let (w,h)=if enabled{(6,4)}else{(3,2)};
            assert_eq!(rect,[x,y,x+w,y+h]);
            assert_eq!(run(addr,header.as_mut_ptr() as u32,x,y),77);
            FRAME.with(|f|{
                let f=f.borrow();
                assert_eq!((f.0,f.1,f.2,f.3),(x,y,w as u32,h as u32));
                if enabled{assert_eq!(f.4,[1,1,2,2,3,3,1,1,2,2,3,3,4,4,5,5,6,6,4,4,5,5,6,6]);}
                else{assert_eq!(f.4,pixels);}
            });
            assert_eq!(header,before);
        }
        // A different decoded frame must be read afresh, not cached.
        let pixels2=[6u16,5,4,3,2,1];header[4]=pixels2.as_ptr() as u32;
        object[5]=10;object[6]=20;
        assert_eq!(run(addr,header.as_mut_ptr() as u32,10,20),77);
        FRAME.with(|f|assert_eq!(&f.borrow().4[..6],&[6,6,5,5,4,4]));
    }


