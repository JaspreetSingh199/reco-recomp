    #[test]
    fn leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BUFFERS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static FREED:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static REFRESH:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUFFERS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn release(p:u32){FREED.with(|b|b.borrow_mut().push(p));}
        extern "fastcall" fn refresh(p:u32){
            REFRESH.with(|v|v.set(v.get()+1));
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x14c/4)};
            let h=unsafe{std::slice::from_raw_parts(o[0x3c/4] as *const u16,4)};
            o[0xcc/4]=o[0x14/4];o[0xd0/4]=o[0x18/4];
            o[0xd4/4]=o[0xcc/4]+u32::from(h[2]);
            o[0xd8/4]=o[0xd0/4]+u32::from(h[3]);
        }
        let mut m=LiveMemory::default();
        // Original +0x80 is a no-op, so the relocated hook must still tail
        // dispatch there for rejected states and successful transactions.
        let mut page=vec![0u8;4096];
        page[0xe80..0xe83].copy_from_slice(&[0x31,0xc0,0xc3]);
        m.map_image(0x00404000,&page,&[5]).unwrap();
        let mut vt=[0u32;33];
        vt[0x7c/4]=0x004b59f0;vt[0x80/4]=0x00404e80;
        vt[0x2c/4]=0x004b5350;vt[0xc/4]=0x004b3dd0;
        vt[0x20/4]=refresh as *const () as u32;
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let code=LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&free as *const u32 as u32])).unwrap();
        let group=m.map_thunks(&code).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,100,80).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,100,80,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut object=[0u32;0x17c/4];
        object[0]=vt.as_ptr() as u32;
        object[0x34/4]=1;
        object[0x14/4]=10;object[0x18/4]=20;
        let mut parent=[0u16;28];parent[2]=100;parent[3]=80;
        object[0x1c/4]=parent.as_ptr() as u32;
        object[0x20/4]=10;object[0x24/4]=20;object[0x28/4]=12;object[0x2c/4]=21;
        let old=[[1u8,2],[3,4],[5,6],[7,8]];
        let mut headers=[[0u32;14];4];
        let mut new=[[0u8;8];4];
        for (i,offset) in [0xdc,0xe0,0xe4,0xf4].into_iter().enumerate(){
            let h=&mut headers[i];
            h[0]=2;h[1]=0x00010002;h[2]=0x2000;
            h[4]=old[i].as_ptr() as u32;h[13]=2;
            object[offset/4]=h.as_mut_ptr() as u32;
        }
        object[0x3c/4]=object[0xdc/4];
        let original=headers;
        let original_object=object;
        let first=new[0].as_mut_ptr() as u32;
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        assert_eq!(headers,original);assert_eq!(object,original_object);
        FREED.with(|b|assert_eq!(&*b.borrow(),&[first]));
        REFRESH.with(|v|assert_eq!(v.get(),0));
        FREED.with(|b|b.borrow_mut().clear());
        // Unequal state dimensions and a too-small parent are rejected
        // before allocation. No partially enlarged clickable control.
        headers[1][1]=0x00010003;
        run(object.as_mut_ptr() as u32);
        headers[1]=original[1];
        parent[2]=13;
        run(object.as_mut_ptr() as u32);
        parent[2]=100;
        assert_eq!(object,original_object);assert_eq!(headers,original);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        for i in 0..4{
            assert_eq!(headers[i][1],0x00020004);
            assert_eq!(headers[i][4],new[i].as_ptr() as u32);
            assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);
        }
        assert_eq!(&object[0x20/4..0x30/4],&[10,20,14,22]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[10,20,14,22]);
        assert_eq!(object[0x3c/4],original_object[0x3c/4]);
        REFRESH.with(|v|assert_eq!(v.get(),1));
        FREED.with(|b|assert_eq!(&*b.borrow(),&[old[3].as_ptr() as u32,old[2].as_ptr() as u32,old[1].as_ptr() as u32,old[0].as_ptr() as u32]));

        // Cached explicit MOUSERECT variant retains non-owning state aliases.
        headers=original;object=original_object;
        vt[0x7c/4]=0x004b8850;vt[0x2c/4]=0x004b8af0;
        object[0x158/4]=1;
        object[0x16c/4]=object[0xf4/4];
        object[0x170/4]=object[0x3c/4];
        object[0x174/4]=object[0xf4/4];
        object[0x178/4]=object[0xe4/4];
        object[0x15c/4]=9;object[0x160/4]=20;object[0x164/4]=12;object[0x168/4]=21;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        assert_eq!(headers,original);
        assert_eq!(object[0x15c/4],9);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        object[0x15c/4]=11;
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        assert_eq!(&object[0x15c/4..0x16c/4],&[12,20,14,22]);
        assert_eq!(&object[0x20/4..0x30/4],&[10,20,14,22]);
        assert_eq!(object[0x16c/4],object[0xf4/4]);
        assert_eq!(object[0x170/4],object[0x3c/4]);
        for h in &headers {assert_eq!(h[1],0x00020004);}
        REFRESH.with(|v|assert_eq!(v.get(),2));

        // Centered explicit variant: preserve center=(11,20) and move
        // the explicit hit rectangle and background restore in lockstep.
        headers=original;object=original_object;
        object[0x48/4]=1;
        object[0x158/4]=1;
        object[0x16c/4]=object[0xf4/4];
        object[0x170/4]=object[0x3c/4];
        object[0x174/4]=object[0xf4/4];
        object[0x178/4]=object[0xe4/4];
        object[0x15c/4]=11;object[0x160/4]=20;
        object[0x164/4]=12;object[0x168/4]=21;
        let centered=object;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        run(object.as_mut_ptr() as u32);
        assert_eq!(object,centered);
        assert_eq!(headers,original);
        REFRESH.with(|v|assert_eq!(v.get(),2));
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(&object[0x14/4..0x1c/4],&[9,19]);
        assert_eq!(&object[0x20/4..0x30/4],&[9,19,13,21]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[9,19,13,21]);
        assert_eq!(&object[0x15c/4..0x16c/4],&[11,19,13,21]);
        REFRESH.with(|v|assert_eq!(v.get(),3));

        // Center too close to the canvas edge: refuse the whole batch,
        // including the restored background and hit rectangle.
        headers=original;object=original_object;
        vt[0x7c/4]=0x004b59f0;vt[0x2c/4]=0x004b5350;
        object[0x48/4]=1;
        object[0x14/4]=0;object[0x20/4]=0;object[0x28/4]=2;
        let edge=object;
        FREED.with(|b|b.borrow_mut().clear());
        run(object.as_mut_ptr() as u32);
        assert_eq!(object,edge);
        assert_eq!(headers,original);
        FREED.with(|b|assert!(b.borrow().is_empty()));

        // The fourth (disabled) label vector used to bypass the empty
        // label guard. Exercise it with a verified text-object layout,
        // already scaled font metrics and a real position callback.
        extern "thiscall" fn label_position(p:u32,x:i32,y:i32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,0x2c0/4)};
            o[0x14/4]=x;o[0x18/4]=y;
        }
        extern "fastcall" fn label_measure(p:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x2c0/4)};
            o[0x25c/4]=2;o[0x260/4]=2;o[0x270/4]=0;
        }
        let mut page=vec![0u8;4096];
        page[0x388+0xc..0x388+0x10].copy_from_slice(&(label_position as *const () as u32).to_le_bytes());
        page[0x388+0x90..0x388+0x94].copy_from_slice(&(label_measure as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut label=[0u32;0x2c0/4];label[0]=0x004cd388;
        label[0x14/4]=11;label[0x18/4]=20;label[0x270/4]=1;
        let mut labels=[label.as_mut_ptr() as u32];
        let begin=labels.as_mut_ptr() as u32;
        headers=original;object=original_object;
        object[0x140/4]=begin;object[0x144/4]=begin+4;object[0x148/4]=begin+4;
        let labelled=object;
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        run(object.as_mut_ptr() as u32);
        assert_eq!(headers,original);assert_eq!(object,labelled);
        assert_eq!(&label[0x14/4..0x1c/4],&[11,20]);
        assert_eq!(label[0x270/4],0);
        REFRESH.with(|v|assert_eq!(v.get(),3));
        FREED.with(|b|b.borrow_mut().clear());
        // An oversized rendered label cannot fit the enlarged artwork.
        label[0x25c/4]=3;
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(headers,original);assert_eq!(object,labelled);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        label[0x25c/4]=2;
        run(object.as_mut_ptr() as u32);
        assert_eq!(&label[0x14/4..0x1c/4],&[12,20]);
        assert_eq!(&object[0x20/4..0x30/4],&[10,20,14,22]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[10,20,14,22]);
        REFRESH.with(|v|assert_eq!(v.get(),4));

        // A right-aligned label ends at the anchor, not anchor+width.
        // The bitmap-backed alternate binder uses the same placement,
        // and its independently configured pointer rectangle scales once.
        headers=original;object=labelled;
        vt[0x7c/4]=0x004b8850;vt[0x2c/4]=0x004b8af0;
        object[0x158/4]=1;
        object[0x16c/4]=object[0xf4/4];
        object[0x170/4]=object[0x3c/4];
        object[0x174/4]=object[0xf4/4];
        object[0x178/4]=object[0xe4/4];
        object[0x15c/4]=10;object[0x160/4]=20;object[0x164/4]=12;object[0x168/4]=21;
        label[0x144/4]=2;label[0x14/4]=11;label[0x25c/4]=3;
        let before=object;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(object,before);assert_eq!(headers,original);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        label[0x14/4]=12;label[0x25c/4]=2;
        run(object.as_mut_ptr() as u32);
        assert_eq!(&label[0x14/4..0x1c/4],&[14,20]);
        assert_eq!(&object[0x15c/4..0x16c/4],&[10,20,14,22]);
        REFRESH.with(|v|assert_eq!(v.get(),5));

        headers=original;object=labelled;
        vt[0x7c/4]=0x004b59f0;vt[0x2c/4]=0x004b5350;
        label[0x144/4]=1;label[0x14/4]=11;label[0x25c/4]=3;
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(&label[0x14/4..0x1c/4],&[12,20]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[10,20,14,22]);
        REFRESH.with(|v|assert_eq!(v.get(),6));
    }

    #[test]
    fn text_only_menu_labels_share_canvas_and_commit_all_states(){
        extern "thiscall" fn set_position(p:u32,x:i32,y:i32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,0x2c0/4)};
            o[0x14/4]=x;o[0x18/4]=y;
        }
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];
        page[0x388+0xc..0x388+0x10].copy_from_slice(&(set_position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut vt=[0u32;33];vt[0x7c/4]=0x004b59f0;vt[0x80/4]=0x00404e80;
        let mut obj=[0u32;0x17c/4];obj[0]=vt.as_ptr() as u32;
        let mut a=[0u32;0x2c0/4];a[0]=0x004cd388;a[0x14/4]=120;a[0x18/4]=400;
        a[0x25c/4]=30;a[0x260/4]=12;a[0x144/4]=2;
        let mut b=a;b[0x14/4]=150;b[0x18/4]=420;b[0x144/4]=1;b[0x25c/4]=31;
        let va=[a.as_mut_ptr() as u32];let vb=[b.as_mut_ptr() as u32];
        for (off,ptr) in [(0x110,va.as_ptr() as u32),(0x140,vb.as_ptr() as u32)]{
            obj[off/4]=ptr;obj[off/4+1]=ptr+4;obj[off/4+2]=ptr+4;
        }
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let (code,_)=LiveMemory::text_layout_code(1920,1080,layout).unwrap();
        let run:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        b[0x25c/4]=1000;
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&a[0x14/4..0x1c/4],&[120,400]);
        assert_eq!(&b[0x14/4..0x1c/4],&[150,420]);
        b[0x25c/4]=31;
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&a[0x14/4..0x1c/4],&[240,260]);
        assert_eq!(&b[0x14/4..0x1c/4],&[300,300]);
        obj[0xe0/4]=1; // Mixed bitmap states belong to the bitmap transaction.
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&a[0x14/4..0x1c/4],&[240,260]);
    }

    #[test]
    fn command_set_future_labels_and_name_caret_follow_committed_button_layout(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        let mut m=LiveMemory::default();let mut code_page=[0u8;4096];code_page[0xe80]=0xc3;
        m.map_image(0x00404000,&code_page,&[5]).unwrap();
        let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),(0x2c,0x004b5350),
            (0x78,0x004b5740),(0x7c,0x004b82e0),(0x80,0x00404e80)]{
            page[0x640+off..0x644+off].copy_from_slice(&val.to_le_bytes());
        }
        page[0x394..0x398].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),(0x2c,0x004b5350),
            (0x7c,0x004b59f0),(0x80,0x00404e80)]{
            page[0x290+off..0x294+off].copy_from_slice(&val.to_le_bytes());
        }
        m.map_image(0x004d0000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,21,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old=[vec![4u8;80*24],vec![8u8;80*24]];
        let mut new=[vec![0u8;160*48],vec![0u8;160*48]];
        let mut hdr=[[0u32;14];2];
        let mut obj=[0u32;0x374/4];obj[0]=0x004cd640;
        obj[5]=156;obj[6]=345;obj[0xbc/4]=156;obj[0xc0/4]=345;obj[0x34/4]=1;
        obj[0x160/4]=10;obj[0x164/4]=6;
        for (i,off) in [0xdc,0xe4].into_iter().enumerate(){
            let h=&mut hdr[i];h[0]=80*24;h[1]=80|(24<<16);h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=80;
            obj[off/4]=h.as_mut_ptr() as u32;
        }
        obj[0x3c/4]=obj[0xdc/4];
        let before=obj;let original=hdr;
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        run(obj.as_mut_ptr() as u32);assert_eq!(obj,before);assert_eq!(hdr,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&obj[5..7],&[312,150]);assert_eq!(&obj[0xbc/4..0xc4/4],&[312,150]);
        assert_eq!(&obj[0x160/4..0x168/4],&[20,12]);assert_eq!(obj[0x150/4],0);
        assert_eq!(obj[0xbc/4]+obj[0x160/4],332);assert_eq!(obj[0xc0/4]+obj[0x164/4],162);
        for h in &hdr{assert_eq!(h[1],160|(48<<16));}
        // NAME's existing empty label is positioned before character entry
        // begins. The later caret draws at the provider-measured endpoint.
        hdr=original;obj=before;obj[0]=0x004d0290;obj[5]=180;obj[6]=383;
        obj[0xbc/4]=180;obj[0xc0/4]=383;obj[0x260/4]=0x004d3500;
        obj[0x14c/4]=0x004d3608;
        let mut label=[0u32;0x2c0/4];label[0]=0x004cd388;label[5]=194;label[6]=387;
        let labels=[label.as_mut_ptr() as u32];
        obj[0x110/4]=labels.as_ptr() as u32;obj[0x114/4]=obj[0x110/4]+4;obj[0x118/4]=obj[0x114/4];
        let before=obj;let initial=label;
        run(obj.as_mut_ptr() as u32);assert_eq!(obj,before);assert_eq!(label,initial);assert_eq!(hdr,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&obj[5..7],&[360,226]);assert_eq!(&label[5..7],&[388,234]);
        assert_eq!(obj[0x368/4],1);assert_eq!(obj[0x14c/4],before[0x14c/4]);
        assert_eq!(obj[0x370/4],before[0x370/4]);assert_eq!(obj[0x260/4],before[0x260/4]);
    }

    #[test]
    fn command_list_scales_owned_states_anchor_and_row_spacing_together(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        let mut m=LiveMemory::default();
        let mut vt=[0u32;34];vt[0xc/4]=0x004b3dd0;vt[0x2c/4]=0x004b70b0;vt[0x7c/4]=0x004b8de0;
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,3,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_list_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut obj=[0u32;0x44c/4];obj[0]=vt.as_ptr() as u32;obj[0x34/4]=1;
        obj[0xbc/4]=259;obj[0xc0/4]=441;obj[5]=252;obj[6]=438;
        obj[0x42c/4]=15;obj[0x438/4]=(-25f32).to_bits();obj[0x440/4]=18f32.to_bits();
        obj[0x164/4]=7;obj[0x168/4]=2;
        let old=[[1u8,2],[3,4],[5,6]];let mut headers=[[0u32;14];3];let mut new=[[0u8;8];3];
        for (i,offset) in [0xdc,0xe4,0xf4].into_iter().enumerate(){
            let h=&mut headers[i];h[0]=2;h[1]=0x00010002;h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=2;
            obj[offset/4]=h.as_mut_ptr() as u32;
        }
        obj[0x3c/4]=obj[0xdc/4];obj[0x158/4]=obj[0xdc/4];
        obj[0xcc/4..0xdc/4].copy_from_slice(&[252,438,254,439]);
        let mut restore=[0u16;28];restore[2]=1920;restore[3]=1080;obj[0x1c/4]=restore.as_ptr() as u32;
        let before=obj;let original=headers;
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        assert_eq!(run(obj.as_mut_ptr() as u32),0);assert_eq!(obj,before);assert_eq!(headers,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(obj.as_mut_ptr() as u32),1);
        assert_eq!(&obj[0xbc/4..0xc4/4],&[518,342]);assert_eq!(&obj[5..7],&[504,336]);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[504,336,508,338]);
        assert_eq!(&obj[0x20/4..0x30/4],&[504,336,508,338]);
        assert_eq!(obj[0x42c/4],30);assert_eq!(f32::from_bits(obj[0x438/4]),-50.0);
        assert_eq!(f32::from_bits(obj[0x440/4]),36.0);
        assert_eq!(obj[0x164/4],7);assert_eq!(obj[0x168/4],2);
        assert_eq!(obj[0x3c/4],before[0x3c/4]);assert_eq!(obj[0x158/4],before[0x158/4]);
        for i in 0..3{assert_eq!(headers[i][1],0x00020004);assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);}
        // Text-only command column, no art to allocate or cache to invent.
        obj=before;
        for off in [0x3c,0xdc,0xe4,0xf4,0x158,0x1c]{obj[off/4]=0;}
        obj[5]=165;obj[6]=441;obj[0xbc/4]=165;obj[0xc0/4]=441;
        obj[0xcc/4..0xdc/4].fill(0);
        let text_original=obj;
        obj[0x438/4]=(-24f32).to_bits();
        assert_eq!(run(obj.as_mut_ptr() as u32),0);
        obj[0x438/4]=(-25f32).to_bits();assert_eq!(obj,text_original);
        assert_eq!(run(obj.as_mut_ptr() as u32),1);
        assert_eq!(&obj[5..7],&[330,342]);assert_eq!(&obj[0xbc/4..0xc4/4],&[330,342]);
        assert_eq!(obj[0x42c/4],30);assert_eq!(&obj[0xcc/4..0xdc/4],&[0;4]);
        BUFS.with(|b|assert!(b.borrow().is_empty()));
    }

    #[test]
    fn radio_child_binder_runs_owned_art_transaction_before_selection(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static CALLS:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "thiscall" fn bind(p:u32,a:u32,b:u32)->u32{
            assert_eq!((a,b),(0x1234,0x5678));
            CALLS.with(|c|c.set(c.get()+1));
            // Parent and child index are still unpublished at the bind site.
            unsafe{assert_eq!(*(p as *const u32).add(0x150/4),0);}
            1
        }
        let mut m=LiveMemory::default();
        let mut page=[0u8;4096];page[0xe80]=0xc3;
        m.map_image(0x00404000,&page,&[5]).unwrap();
        let mut vt=[0u32;33];
        vt[0xc/4]=0x004b3dd0;vt[0x20/4]=refresh as *const () as u32;
        vt[0x2c/4]=0x004b8af0;vt[0x7c/4]=0x004b8850;vt[0x80/4]=0x00404e80;
        let mut call_vt=vt;call_vt[0x7c/4]=bind as *const () as u32;
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,21,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let button=m.map_thunks(&LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap()).unwrap();
        let radio=m.map_thunks(&LiveMemory::menu_radio_child_code(button)).unwrap();
        // The actual hook has ESI=address of the parent's child slot,
        // ECX=child, EDX=virtual binder table, and two stacked arguments.
        let mut shim=vec![0x56,0x89,0xce,0x8b,0x0e,0x68,0x78,0x56,0,0,0x68,0x34,0x12,0,0,0xb8];
        shim.extend_from_slice(&radio.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5e,0xc3]);
        let run:extern "fastcall" fn(u32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        let mut obj=[0u32;0x17c/4];obj[0]=vt.as_ptr() as u32;obj[0x34/4]=1;obj[5]=205;obj[6]=610;
        obj[0x158/4]=1;
        obj[0x15c/4..0x16c/4].copy_from_slice(&[205,610,207,611]);
        let old=[[1u8,2],[3,4],[5,6]];let mut headers=[[0u32;14];3];let mut new=[[0u8;8];3];
        for (i,offset) in [0xdc,0xe4,0xf4].into_iter().enumerate(){
            let h=&mut headers[i];h[0]=2;h[1]=0x00010002;h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=2;
            obj[offset/4]=h.as_mut_ptr() as u32;
        }
        obj[0x3c/4]=obj[0xdc/4];obj[0x170/4]=obj[0xdc/4];obj[0x178/4]=obj[0xe4/4];
        obj[0x16c/4]=obj[0xf4/4];obj[0x174/4]=obj[0xf4/4];
        let slot=obj.as_mut_ptr() as u32;let arg=&slot as *const u32 as u32;
        let before=obj;let original=headers;
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        assert_eq!(run(arg,call_vt.as_ptr() as u32),slot);
        assert_eq!(obj,before);assert_eq!(headers,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(arg,call_vt.as_ptr() as u32),slot);
        assert_eq!(&obj[5..7],&[410,680]);
        assert_eq!(&obj[0x15c/4..0x16c/4],&[410,680,414,682]);
        for i in 0..3{assert_eq!(headers[i][1],0x00020004);assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);}
        assert_eq!(&obj[0x16c/4..0x17c/4],&before[0x16c/4..0x17c/4]);
        assert_eq!(obj[0x150/4],0);CALLS.with(|c|assert_eq!(c.get(),2));
    }

    #[test]
    fn resolution_cycle_previews_commit_all_owned_images_and_positions(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|v|v.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "fastcall" fn init(_:u32)->u32{7}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        let mut m=LiveMemory::default();let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),
            (0x2c,0x004b5350),(0x78,0x004b5740),(0x7c,0x004b82e0),(0x80,init as *const () as u32)]{
            page[0x640+off..0x644+off].copy_from_slice(&val.to_le_bytes());
        }
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut page=[0u8;4096];page[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,21,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old:Vec<Vec<u8>>=(0..7).map(|i|vec![i as u8+1;if i==0{50*20}else{3*2}]).collect();
        let mut new:Vec<Vec<u8>>=old.iter().map(|v|vec![0;v.len()*4]).collect();
        let mut hdr=[[0u32;14];7];let mut children=[[0u32;0xbc/4];6];
        let mut obj=[0u32;0x208/4];obj[0]=0x004cd640;obj[5]=205;obj[6]=560;obj[0xbc/4]=205;obj[0xc0/4]=560;
        obj[0xe4/4]=hdr[0].as_mut_ptr() as u32;obj[0x150/4]=6;obj[0x14c/4]=3;
        for (i,h) in hdr.iter_mut().enumerate(){
            let (w,hgt)=if i==0{(50,20)}else{(3,2)};
            h[0]=w*hgt;h[1]=w|(hgt<<16);h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=w;
            if i>0{
                let c=&mut children[i-1];c[0]=0x004d3428;c[5]=20;c[6]=540;c[0x34/4]=1;c[0x3c/4]=h.as_mut_ptr() as u32;
                obj[0x1b8/4+i-1]=c.as_mut_ptr() as u32;
            }
        }
        let before=obj;let original=hdr;let originals=children;
        BUFS.with(|v|*v.borrow_mut()=new.iter_mut().take(5).rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(obj,before);assert_eq!(hdr,original);assert_eq!(children,originals);
        BUFS.with(|v|*v.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[410,580,510,620]);assert_eq!(obj[0x14c/4],3);
        for (i,c) in children.iter().enumerate(){
            assert_eq!(&c[5..7],&[40,540]);assert_eq!(c[0x3c/4],hdr[i+1].as_ptr() as u32);
            assert_eq!(hdr[i+1][1],0x00040006);
        }
        for (i,n) in new.iter().enumerate(){assert!(n.iter().all(|&v|v==i as u8+1));}
    }

    #[test]
    fn text_cycle_scales_every_option_and_idle_rollover_hitbox(){
        use std::cell::Cell;
        thread_local!{static BUF:Cell<u32>=const{Cell::new(0)};}
        extern "C" fn alloc(_:u32)->u32{BUF.with(|b|b.replace(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "fastcall" fn init(p:u32)->u32{unsafe{*(p as *mut u32).add(0x14c/4)=1;}7}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        let mut m=LiveMemory::default();let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),
            (0x2c,0x004b5350),(0x78,0x004b5740),(0x7c,0x004b82e0),(0x80,init as *const () as u32)]{
            page[0x640+off..0x644+off].copy_from_slice(&val.to_le_bytes());
        }
        page[0x394..0x398].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        // Return stubs let the exact getter entry be invoked with a
        // synthetic EDI rather than the complete retail caller frame.
        let mut p=[0u8;4096];p[0x621]=0xc3;p[0x3a5]=0xc3;
        m.map_image(0x004b5000,&p,&[5]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let (code,entries)=LiveMemory::text_button_code().unwrap();
        let get=m.map_thunks(&code).unwrap()+entries[0];
        let mut shim=vec![0x57,0x89,0xcf,0xb8];shim.extend_from_slice(&get.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5f,0xc3]);
        let hit:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        let old=vec![4u8;50*20];let mut new=vec![0u8;100*40];
        let mut hdr=[0u32;14];hdr[0]=50*20;hdr[1]=0x00140032;hdr[2]=0x2000;hdr[4]=old.as_ptr() as u32;hdr[13]=50;
        let mut labels=[[0u32;0x2c0/4];2];
        for l in &mut labels{l[0]=0x004cd388;l[5]=230;l[6]=566;l[0x144/4]=1;l[0x25c/4]=32;l[0x260/4]=12;}
        let mut obj=[0u32;0x208/4];obj[0]=0x004cd640;obj[5]=205;obj[6]=560;obj[0xbc/4]=205;obj[0xc0/4]=560;
        obj[0xe4/4]=hdr.as_mut_ptr() as u32;obj[0x150/4]=2;
        for (i,l) in labels.iter_mut().enumerate(){obj[0x168/4+i]=l.as_mut_ptr() as u32;}
        let ptr=obj.as_mut_ptr() as u32;
        assert_eq!(hit(ptr),0);
        let original=hdr;let original_labels=labels;
        assert_eq!(run(ptr),7);assert_eq!(hdr,original);assert_eq!(labels,original_labels);
        BUF.with(|b|b.set(new.as_mut_ptr() as u32));
        assert_eq!(run(ptr),7);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[410,580,510,620]);assert_eq!(hit(ptr),ptr+0xcc);
        for l in labels{assert_eq!(&l[5..7],&[460,592]);}
        assert_eq!(obj[0x14c/4],1);assert_eq!(obj[0x150/4],2);
        assert!(new.iter().all(|&v|v==4));
        obj[0xd4/4]-=1;assert_eq!(hit(ptr),0);
    }

    #[test]
    fn checkbox_rollover_checked_label_and_hitbox_commit_together(){
        use std::cell::Cell;
        thread_local!{
            static BUF:Cell<u32>=const{Cell::new(0)};
            static CALLBACKS:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUF.with(|b|b.replace(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "fastcall" fn init(_p:u32)->u32{CALLBACKS.with(|v|v.set(v.get()+1));7}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){
            unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}
        }
        let mut m=LiveMemory::default();
        let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),
            (0x2c,0x004b70b0),(0x78,0x004b70c0),(0x7c,0x004b7340),(0x80,init as *const () as u32)]{
            page[0xc50+off..0xc54+off].copy_from_slice(&val.to_le_bytes());
        }
        page[0x394..0x398].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old:Vec<u8>=(0..33*23).map(|i|i as u8).collect();
        let mut new=vec![0u8;66*46];
        let mut hdr=[0u32;14];hdr[0]=33*23;hdr[1]=0x00170021;hdr[2]=0x2000;hdr[4]=old.as_ptr() as u32;hdr[13]=33;
        let mut label=[0u32;0x2c0/4];label[0]=0x004cd388;label[5]=522;label[6]=568;
        label[0x25c/4]=12;label[0x260/4]=18;
        let mut obj=[0u32;0x164/4];obj[0]=0x004cdc50;obj[5]=513;obj[6]=566;
        obj[0xbc/4]=513;obj[0xc0/4]=566;
        obj[0xe4/4]=hdr.as_mut_ptr() as u32;obj[0x160/4]=label.as_mut_ptr() as u32;
        let before=obj;let original=hdr;let original_label=label;
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(obj,before);assert_eq!(hdr,original);assert_eq!(label,original_label);
        BUF.with(|b|b.set(new.as_mut_ptr() as u32));
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[1026,592,1092,638]);
        assert_eq!(&label[5..7],&[1044,596]);
        assert_eq!(obj[0x3c/4],0);assert_eq!(obj[0x158/4],0);
        assert_eq!(hdr[1],0x002e0042);
        for y in 0..46{for x in 0..66{assert_eq!(new[y*66+x],old[(y/2)*33+x/2]);}}
        assert_eq!(CALLBACKS.with(|v|v.get()),2);
    }

    #[test]
    fn briefing_progress_pair_resizes_and_recomputes_fraction(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(p:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x188/4)};
            let h=unsafe{std::slice::from_raw_parts(o[0x3c/4] as *const u16,4)};
            o[0xcc/4]=o[0x14/4];o[0xd0/4]=o[0x18/4];
            o[0xd4/4]=o[0x14/4]+u32::from(h[2]);
            o[0xd8/4]=o[0x18/4]+u32::from(h[3]);
        }
        extern "thiscall" fn fraction(p:u32,f:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x188/4)};
            let h=unsafe{std::slice::from_raw_parts(o[0x150/4] as *const u16,4)};
            o[0x15c/4]=(f32::from_bits(f)*f32::from(h[2])) as u32;
            o[0x160/4]=u32::from(h[3]);
        }
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];page[0xe80..0xe83].copy_from_slice(&[0x31,0xc0,0xc3]);
        m.map_image(0x00404000,&page,&[5]).unwrap();
        // The original options callback initializes the fraction after
        // scaling. Stub it to a different saved volume and recompute clip.
        extern "fastcall" fn volume_init(p:u32)->u32{
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x188/4)};
            o[0x14c/4]=0.75f32.to_bits();fraction(p,o[0x14c/4]);7
        }
        let mut page=vec![0u8;4096];
        for off in [0xcc0usize,0xc10]{
            page[off]=0xb8;page[off+1..off+5].copy_from_slice(&(volume_init as *const () as u32).to_le_bytes());
            page[off+5..off+7].copy_from_slice(&[0xff,0xe0]);
        }
        m.map_image(0x0040c000,&page,&[5]).unwrap();
        let mut page=vec![0u8;4096];page[0x6b0]=0xb8;
        page[0x6b1..0x6b5].copy_from_slice(&(fraction as *const () as u32).to_le_bytes());
        page[0x6b5..0x6b7].copy_from_slice(&[0xff,0xe0]);
        m.map_image(0x004b8000,&page,&[5]).unwrap();
        let mut page=vec![0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0),(0x20,refresh as *const () as u32),
            (0x2c,0x004b5350),(0x7c,0x004b85c0),(0x80,0x00404e80),(0x84,0x004b86b0)]{
            page[0x910+off..0x914+off].copy_from_slice(&val.to_le_bytes());
        }
        m.map_image(0x004cc000,&page,&[1]).unwrap();
        let mut page=vec![0u8;4096];
        for (base,init) in [(0xbc8usize,0x0040ccc0u32),(0xcd8,0x0040cc10)]{
            for (off,val) in [(0xc,0x004b3dd0),(0x20,refresh as *const () as u32),
                (0x2c,0x004b5350),(0x7c,0x004b85c0),(0x80,init),(0x84,0x004b86b0)]{
                page[base+off..base+off+4].copy_from_slice(&val.to_le_bytes());
            }
        }
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old=[[1u8,2],[3,4]];
        let mut hdr=[[0u32;14];2];
        for (i,h) in hdr.iter_mut().enumerate(){
            h[0]=2;h[1]=0x00010002;h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=2;
        }
        let mut obj=[0u32;0x188/4];
        obj[0]=0x004cc910;obj[0x34/4]=1;obj[0x14/4]=133;obj[0x18/4]=716;
        obj[0x3c/4]=hdr[0].as_mut_ptr() as u32;obj[0xdc/4]=obj[0x3c/4];obj[0x16c/4]=obj[0x3c/4];
        obj[0x150/4]=hdr[1].as_mut_ptr() as u32;obj[0x14c/4]=0.5f32.to_bits();
        let before=obj;let original=hdr;
        let mut new=[[0u8;8];2];
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        run(obj.as_mut_ptr() as u32);
        assert_eq!(obj,before);assert_eq!(hdr,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[266,892,270,894]);
        assert_eq!(obj[0x15c/4],2);assert_eq!(obj[0x160/4],2);
        assert_eq!(obj[0x16c/4],obj[0x3c/4]);assert_eq!(obj[0x14c/4],0.5f32.to_bits());
        assert_eq!(new,[[1,1,2,2,1,1,2,2],[3,3,4,4,3,3,4,4]]);
        for class in [0x004cdbc8,0x004cdcd8]{
            hdr=original;obj=before;obj[0]=class;
            BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
            assert_eq!(run(obj.as_mut_ptr() as u32),7);
            assert_eq!(&obj[0xcc/4..0xdc/4],&[266,892,270,894]);
            assert_eq!(obj[0x14c/4],0.75f32.to_bits());
            assert_eq!(obj[0x15c/4],3);
        }
    }

    #[test]
    fn briefing_wrap_and_locator_scale_raster_geometry_not_animation_state(){
        use std::cell::Cell;
        thread_local!{
            static WRAP:Cell<[i32;4]>=const{Cell::new([0;4])};
            static RADIUS:Cell<u32>=const{Cell::new(0)};
        }
        extern "thiscall" fn wrap(_p:u32,rect:u32){
            let r=unsafe{std::slice::from_raw_parts(rect as *const i32,4)};
            WRAP.with(|v|v.set(r.try_into().unwrap()));
        }
        extern "fastcall" fn draw(p:u32){RADIUS.with(|v|v.set(unsafe{*(p as *const u32).add(0x34/4)}));}
        extern "fastcall" fn x(p:u32)->i32{unsafe{*(p as *const i32).add(0x14/4)}}
        extern "fastcall" fn y(p:u32)->i32{unsafe{*(p as *const i32).add(0x18/4)}}
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];page[0xec0]=0xb8;
        page[0xec1..0xec5].copy_from_slice(&(wrap as *const () as u32).to_le_bytes());
        page[0xec5..0xec7].copy_from_slice(&[0xff,0xe0]);m.map_image(0x0040b000,&page,&[5]).unwrap();
        let mut vt=[0u32;33];vt[0x6c/4]=0x0040bec0;
        vt[0x64/4]=x as *const () as u32;vt[0x68/4]=y as *const () as u32;
        let mut obj=[0u32;0x40/4];obj[0]=vt.as_ptr() as u32;
        let w=m.map_thunks(&LiveMemory::menu_wrap_code(200,1920,1080).unwrap()).unwrap();
        let do_wrap:extern "thiscall" fn(u32,u32)=unsafe{std::mem::transmute(w)};
        let mut rect=[0i32,0,160,134];let ptr=obj.as_mut_ptr() as u32;
        do_wrap(ptr,rect.as_mut_ptr() as u32);
        WRAP.with(|v|assert_eq!(v.get(),[0,0,320,268]));
        let mut huge=[0i32,0,1000,134];
        do_wrap(ptr,huge.as_mut_ptr() as u32);
        WRAP.with(|v|assert_eq!(v.get(),[0,0,1000,134]));
        let (code,entries)=LiveMemory::locator_code(200,draw as *const () as u32).unwrap();
        let p=m.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(p)};
        let hit:extern "thiscall" fn(u32,i32,i32)->u32=unsafe{std::mem::transmute(p+entries[1])};
        obj[0x14/4]=100;obj[0x18/4]=200;obj[0x34/4]=30;obj[0x38/4]=900;
        run(ptr);RADIUS.with(|v|assert_eq!(v.get(),60));
        assert_eq!(obj[0x34/4],30);assert_eq!(obj[0x38/4],900);
        assert_eq!(hit(ptr,159,200),1);assert_eq!(hit(ptr,160,200),0);
        assert_eq!(hit(ptr,150,250),0);assert_eq!(hit(ptr,i32::MIN,200),0);
        // The original continuation stores the bottom bound and resumes
        // logical decay. Stub only that continuation to inspect the hook.
        let mut page=vec![0u8;4096];
        page[0xcfc..0xd01].copy_from_slice(&[0x89,0x46,0x2c,0x5f,0xc3]);
        m.map_image(0x00403000,&page,&[5]).unwrap();
        let mut shim=vec![0x56,0x89,0xce,0xb8];
        shim.extend_from_slice(&(p+entries[0]).to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5e,0xc3]);
        let bounds:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        bounds(ptr);
        assert_eq!(&obj[0x20/4..0x30/4],&[40,140,161,261]);
        assert_eq!(obj[0x34/4],30);
        obj[0x34/4]=3;run(ptr);RADIUS.with(|v|assert_eq!(v.get(),6));
        assert_eq!(obj[0x34/4],3);
    }

    #[test]
    fn custom_menu_coordinates_share_scaled_logical_canvas(){
        let mut m=LiveMemory::default();
        for (scale,w,h,point,expected) in [
            (200,1920,1080,(269,386),(538,232)),
            (200,1920,1080,(145,561),(290,582)),
            (200,1920,1080,(0,156),(0,-228)),
            (150,1920,1080,(1,539),(2,538)),
            (200,1000,800,(269,386),(269,386)),
            (100,1920,1080,(269,386),(269,386)),
        ]{
            let code=LiveMemory::menu_layout_code(scale,w,h).unwrap();
            let run:extern "fastcall" fn(i32,i32)->u64=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
            let got=run(point.0,point.1);
            assert_eq!((got as i32,(got>>32) as i32),expected);
        }
    }

    #[test]
    fn text_button_bounds_use_aligned_raster_union(){
        extern "fastcall" fn measure(p:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x2c0/4)};
            o[0x25c/4]=5;o[0x260/4]=7;o[0x270/4]=0;
        }
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];
        page[0x388+0x90..0x388+0x94].copy_from_slice(&(measure as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let (code,_)=LiveMemory::text_button_code().unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut a=[0u32;0x2c0/4];a[0]=0x004cd388;
        a[0x14/4]=20;a[0x18/4]=10;a[0x144/4]=1;a[0x270/4]=1;
        let mut b=a;b[0x14/4]=12;b[0x18/4]=30;b[0x144/4]=2;
        let mut labels=[a.as_mut_ptr() as u32,b.as_mut_ptr() as u32];
        let mut button=[0u32;0x17c/4];
        let base=labels.as_mut_ptr() as u32;
        button[0x110/4]=base;button[0x114/4]=base+8;button[0x118/4]=base+8;
        let ptr=button.as_mut_ptr() as u32;
        assert_eq!(run(ptr),ptr+0xcc);
        assert_eq!(&button[0xcc/4..0xdc/4],&[7,10,23,37]);
        assert_eq!(a[0x270/4],0);assert_eq!(b[0x270/4],0);
        let before=button;
        b[0x144/4]=3;
        assert_eq!(run(ptr),0);assert_eq!(button,before);
        b[0x144/4]=0;b[0x14/4]=i32::MAX as u32;
        assert_eq!(run(ptr),0);assert_eq!(button,before);
        b[0x14/4]=(-5i32) as u32;
        assert_eq!(run(ptr),ptr+0xcc);
        assert_eq!(button[0xcc/4] as i32,-5);
        assert_eq!(button[0xd4/4],23);
    }

    #[test]
    fn objective_tab_art_and_moving_primitive_keep_scaled_anchor(){
        use std::cell::Cell;
        thread_local!{static ACCEPT:Cell<bool>=const{Cell::new(false)};}
        extern "fastcall" fn group(p:u32)->u32{
            if !ACCEPT.with(|v|v.get()){return 0;}
            unsafe{
                let p=p as *const u32;assert_eq!(*p,1);
                let h=*p.add(0xbc/4) as *mut u32;*h.add(1)=0x006e001e;
            }
            1
        }
        extern "fastcall" fn noop()->u32{1}
        extern "fastcall" fn tab(_node:u32,target:u32,_x:i32,_y:i32,root:u32,_image:u32,_r:u32)->u32{
            unsafe{
                let p=root as *const u32;let o=target as *mut u32;
                *o.add(5)=*p+119;*o.add(6)=*p.add(1);*o.add(0x3c/4)
            }
        }
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        extern "fastcall" fn original_motion(){
            unsafe{for (a,v) in [(0x004e6730u32,105f32),(0x004e673c,105f32),
                (0x004e6748,112f32),(0x004e6754,112f32)]{*(a as *mut f32)=v;}}
        }
        let mut m=LiveMemory::default();
        m.map_image(0x004e6000,&[0;4096],&[3]).unwrap();
        let mut page=[0u8;4096];page[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&page,&[1]).unwrap();
        let mut header=[0u32;14];header[1]=0x0037000f;
        let obj=0x004e657c as *mut u32;
        unsafe{
            *obj=0x004d3428;*obj.add(0x34/4)=1;*obj.add(0x3c/4)=header.as_mut_ptr() as u32;
            *(0x004e6ac4 as *mut u32)=844;*(0x004e6ac8 as *mut u32)=268;
        }
        let (code,entry)=LiveMemory::sensor_layout_code(200,1920,1080,group as *const () as u32,
            noop as *const () as u32,[noop as *const () as u32,tab as *const () as u32]).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32,u32,i32,i32,u32,u32,u32)->u32=unsafe{std::mem::transmute(thunk+entry)};
        let mut cfg=[0u32;10];cfg[5]=119;let node=[4,cfg.as_ptr() as u32];let root=[0u32,844];
        let invoke=||run(node.as_ptr() as u32,obj as u32,0,0,root.as_ptr() as u32,0,0);
        assert_eq!(invoke(),header.as_mut_ptr() as u32);
        assert_eq!(unsafe{*obj.add(5)},253);assert_eq!(header[1],0x0037000f);
        ACCEPT.with(|v|v.set(true));
        assert_eq!(invoke(),header.as_mut_ptr() as u32);
        assert_eq!(unsafe{*obj.add(5)},238);assert_eq!(header[1],0x006e001e);
        assert_eq!(root,[0,844]);
        let code=LiveMemory::objective_motion_code(200,original_motion as *const () as u32).unwrap();
        let run:extern "fastcall" fn()=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        unsafe{
            *(0x004e6838 as *mut u32)=6;*(0x004e6834 as *mut u32)=43;run();
            assert_eq!(*(0x004e6730 as *const f32),105.);assert_eq!(*(0x004e6754 as *const f32),112.);
            *(0x004e6838 as *mut u32)=12;*(0x004e6834 as *mut u32)=86;run();
            assert_eq!(*(0x004e6730 as *const f32),110.);assert_eq!(*(0x004e673c as *const f32),110.);
            assert_eq!(*(0x004e6748 as *const f32),124.);assert_eq!(*(0x004e6754 as *const f32),124.);
        }
    }

    #[test]
    fn objective_layout_scales_panel_text_and_crop_only_with_committed_sensor(){
        use std::cell::Cell;
        thread_local!{static VALUES:Cell<[u32;4]>=const{Cell::new([0;4])};}
        extern "fastcall" fn read(p:u32,_target:u32,_a:u32,_b:u32)->u32{
            unsafe{
                let v=*(p as *const u32).add(1) as *const u32;
                let n=*v.add(1);
                let mut out=[0;4];
                for i in 0..n.min(4) as usize{out[i]=*v.add(3+i*2);}
                VALUES.with(|cell|cell.set(out));
            }
            1
        }
        extern "fastcall" fn crop(p:u32,target:u32,a:u32,b:u32,_c:u32,_d:u32)->u32{read(p,target,a,b)}
        let mut m=LiveMemory::default();
        m.map_image(0x004e6000,&[0;4096],&[3]).unwrap();
        let mut configs=[[0u32;10];5];
        let mut group=[0u32;12];
        for (i,(offset,vals)) in [(0,[0,0,386,55]),(4,[3,2,0,0]),(6,[3,17,0,0]),(8,[5,6,10,48]),(10,[3,350,0,0])].into_iter().enumerate(){
            configs[i][1]=if i==0||i==3{4}else{2};
            for (j,v) in vals.into_iter().enumerate(){configs[i][3+j*2]=v;}
            group[offset]=4;group[offset+1]=configs[i].as_ptr() as u32;
        }
        let before=configs;
        let (code,entries)=LiveMemory::objective_layout_code(200,1920,[read as *const () as u32,read as *const () as u32,crop as *const () as u32]).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        let run=|i:usize|{
            let off=[0,4,6,8,10][i];
            let p=unsafe{group.as_ptr().add(off)} as u32;
            if i==3{
                let f:extern "fastcall" fn(u32,u32,u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(thunk+entries[i])};
                f(p,0,0,0,0,0);
            }else{
                let f:extern "fastcall" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(thunk+entries[i])};
                f(p,0,0,0);
            }
            VALUES.with(|v|v.get())
        };
        unsafe{*(0x004e6ac8 as *mut u32)=134;}
        assert_eq!(run(0),[0,0,386,55]);
        unsafe{*(0x004e6ac8 as *mut u32)=268;}
        for (i,want) in [[0,0,772,110],[6,4,0,0],[6,34,0,0],[10,12,21,97],[6,220,0,0]].into_iter().enumerate(){
            assert_eq!(run(i),want);
        }
        assert_eq!(configs,before);
        configs[2][5]=18;
        assert_eq!(run(0),[0,0,386,55]);assert_eq!(run(1),[3,2,0,0]);
    }

    #[test]
    fn borrowed_brief_picture_scales_pixels_bounds_and_restores_header(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BOUNDS:Cell<[u32;4]>=const{Cell::new([0;4])};
            static PIXELS:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
            static DIMS:Cell<u32>=const{Cell::new(0)};
        }
        extern "thiscall" fn bounds(_p:u32,r:u32){
            BOUNDS.with(|v|v.set(unsafe{*(r as *const [u32;4])}));
        }
        extern "fastcall" fn original_bounds(_p:u32){BOUNDS.with(|v|v.set([0;4]));}
        extern "fastcall" fn draw(p:u32){
            unsafe{
                let h=*((p as *const u32).add(0x3c/4)) as *const u32;
                DIMS.with(|v|v.set(*h.add(1)));
                let bpp=if *h.add(2)&0x100!=0{2}else{1};
                let pix=std::slice::from_raw_parts(*h.add(4) as *const u8,*h as usize*bpp);
                PIXELS.with(|v|*v.borrow_mut()=pix.to_vec());
            }
        }
        let mut m=LiveMemory::default();
        let mut page=[0u8;4096];
        page[0x898+0x1c..0x898+0x20].copy_from_slice(&(bounds as *const () as u32).to_le_bytes());
        page[0x898+0x74..0x898+0x78].copy_from_slice(&(original_bounds as *const () as u32).to_le_bytes());
        m.map_image(0x004cc000,&page,&[1]).unwrap();
        let mut scratch=[0u8;48];
        let (code,entry)=LiveMemory::brief_picture_code(200,1920,1080,scratch.as_mut_ptr() as u32,
            draw as *const () as u32).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        let render:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(thunk)};
        let measure:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(thunk+entry)};
        let mut obj=[0u32;48];obj[0]=0x004cc898;obj[5]=10;obj[6]=20;
        let mut header=[0u32;14];header[0]=6;header[1]=0x00020003;header[13]=3;
        obj[0x3c/4]=header.as_mut_ptr() as u32;
        let ptr=obj.as_mut_ptr() as u32;
        for bpp in [1usize,2]{
            let source:Vec<u8>=(0..6*bpp as u8).collect();
            header[4]=source.as_ptr() as u32;header[2]=if bpp==1{0x2000}else{0x2100};
            let before=header;
            measure(ptr);render(ptr);
            assert_eq!(DIMS.with(|v|v.get()),0x00040006);
            assert_eq!(BOUNDS.with(|v|v.get()),[10,20,16,24]);
            let expected:Vec<u8>=(0..4).flat_map(|y|(0..6).flat_map(move |x|{let i=(y/2*3+x/2)*bpp;i..i+bpp})).map(|i|source[i]).collect();
            PIXELS.with(|v|assert_eq!(*v.borrow(),expected));
            assert_eq!(header,before);assert_eq!(obj[0x3c/4],header.as_mut_ptr() as u32);
            // Out-of-bounds image retains its original unscaled draw and bounds.
            obj[5]=1919;measure(ptr);render(ptr);
            assert_eq!(DIMS.with(|v|v.get()),before[1]);
            assert_eq!(BOUNDS.with(|v|v.get()),[0;4]);
            PIXELS.with(|v|assert_eq!(*v.borrow(),source));obj[5]=10;
        }
    }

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

