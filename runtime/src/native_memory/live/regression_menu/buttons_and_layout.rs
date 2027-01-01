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

