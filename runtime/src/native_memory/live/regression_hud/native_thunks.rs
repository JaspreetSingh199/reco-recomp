    #[test]
    fn hud_native_thunk_executes_indexed_copy_and_oom() {
        use std::cell::Cell;
        thread_local! {
            static IMAGE: Cell<u32> = const { Cell::new(0) };
            static BUFFER: Cell<u32> = const { Cell::new(0) };
            static SIZE: Cell<u32> = const { Cell::new(0) };
            static FREED: Cell<u32> = const { Cell::new(0) };
        }
        extern "fastcall" fn loader(_:u32)->u32 { IMAGE.with(Cell::get) }
        extern "C" fn alloc(n:u32)->u32 { SIZE.with(|v|v.set(n)); BUFFER.with(Cell::get) }
        extern "C" fn release(p:u32) { FREED.with(|v|v.set(p)); }
        let mut memory=LiveMemory::default();
        let mut header=[0u8;56];
        let old=[1u8,2,3,4];
        let mut new=vec![0u8;2560];
        let width=1280u32;
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let image=header.as_mut_ptr() as u32;
        let old_ptr=old.as_ptr() as u32;
        let new_ptr=new.as_mut_ptr() as u32;
        header[0..4].copy_from_slice(&4u32.to_le_bytes());
        header[4..6].copy_from_slice(&2u16.to_le_bytes());
        header[6..8].copy_from_slice(&2u16.to_le_bytes());
        header[9]=0x20;
        header[16..20].copy_from_slice(&old_ptr.to_le_bytes());
        header[52..56].copy_from_slice(&2u32.to_le_bytes());
        IMAGE.with(|v|v.set(image));
        let entry=memory.hud_test_thunk([loader as *const () as u32,&width as *const u32 as u32,&malloc as *const u32 as u32,&free as *const u32 as u32],100,1080).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        let original=header;
        BUFFER.with(|v|v.set(0));
        assert_eq!(run(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,original);
        assert_eq!(FREED.with(Cell::get),0);
        BUFFER.with(|v|v.set(new_ptr));
        assert_eq!(run(b"other\0".as_ptr() as u32),image);
        assert_eq!(header,original);
        // An original-sized override never widens even if the name matches.
        let original_width=1024u32;
        let original_entry=memory.hud_test_thunk([loader as *const () as u32,&original_width as *const u32 as u32,&malloc as *const u32 as u32,&free as *const u32 as u32],100,1080).unwrap();
        let run_original:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(original_entry)};
        SIZE.with(|v|v.set(0));
        assert_eq!(run_original(b"TOPSTRIP\0".as_ptr() as u32),image);
        assert_eq!(header,original);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(run(b"ToPsTrIp\0".as_ptr() as u32),image);
        assert_eq!(SIZE.with(Cell::get),2560);
        assert_eq!(FREED.with(Cell::get),old_ptr);
        assert_eq!(&header[4..6],&1280u16.to_le_bytes());
        assert_eq!(&header[16..20],&new_ptr.to_le_bytes());
        for (i,value) in [1u8,2,3,4].into_iter().enumerate(){
            assert!(new[i*640..(i+1)*640].iter().all(|&p|p==value));
        }
        // Repeated load at the requested width must not allocate or free.
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        let widened=header;
        assert_eq!(run(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,widened);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(FREED.with(Cell::get),0);

        // Edge artwork uses the actual native thunk, not only the Rust oracle.
        let strip=[10u8,11,12,13,14,15,16,17];
        let mut expanded=vec![0u8;1280];
        header=original;
        header[0..4].copy_from_slice(&8u32.to_le_bytes());
        header[4..6].copy_from_slice(&8u16.to_le_bytes());
        header[6..8].copy_from_slice(&1u16.to_le_bytes());
        header[16..20].copy_from_slice(&(strip.as_ptr() as u32).to_le_bytes());
        header[52..56].copy_from_slice(&8u32.to_le_bytes());
        BUFFER.with(|v|v.set(expanded.as_mut_ptr() as u32));
        assert_eq!(run(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(&expanded[..2],&[10,11]);
        assert_eq!(&expanded[1278..],&[16,17]);
        assert!(expanded[2..321].iter().all(|&p|p==12));
        assert!(expanded[959..1278].iter().all(|&p|p==15));

        // Each independent load's failure checks start with empty allocator logs.
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        // Direct-color image: two rows of two packed 16-bit pixels.
        let old16=[0x12u8,0x34,0x56,0x78,0x9a,0xbc,0xde,0xf0];
        let mut new16=vec![0u8;5120];
        header=original;
        header[9]=0x21;
        let old16_ptr=old16.as_ptr() as u32;
        header[16..20].copy_from_slice(&old16_ptr.to_le_bytes());
        BUFFER.with(|v|v.set(new16.as_mut_ptr() as u32));
        let valid=header;
        // Reject inconsistent pixel counts and auxiliary ownership.
        header[0..4].copy_from_slice(&3u32.to_le_bytes());
        let malformed=header;
        assert_eq!(run(b"iconback\0".as_ptr() as u32),image);
        assert_eq!(header,malformed);
        header=valid;
        header[20..24].copy_from_slice(&1u32.to_le_bytes());
        let auxiliary=header;
        assert_eq!(run(b"iconback\0".as_ptr() as u32),image);
        assert_eq!(header,auxiliary);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(FREED.with(Cell::get),0);
        header=valid;
        assert_eq!(run(b"iconback_extra\0".as_ptr() as u32),image);
        assert_eq!(header,valid);
        assert_eq!(run(b"ICONBACK\0".as_ptr() as u32),image);
        assert_eq!(SIZE.with(Cell::get),5120);
        assert_eq!(FREED.with(Cell::get),old16_ptr);
        assert_eq!(&header[4..6],&1280u16.to_le_bytes());
        assert_eq!(&header[0..4],&2560u32.to_le_bytes());
        assert_eq!(&header[52..56],&1280u32.to_le_bytes());
        for (i,pixel) in old16.chunks_exact(2).enumerate(){
            assert!(new16[i*1280..(i+1)*1280].chunks_exact(2).all(|p|p==pixel));
        }

        // At 200% the edge art increases uniformly in both directions;
        // the middle fills the remaining width without changing the palette.
        let strip2=[10u8,11,12,13,14,15,16,17,20,21,22,23,24,25,26,27];
        let mut enlarged=vec![0u8;1280*4];
        header=original;
        header[0..4].copy_from_slice(&16u32.to_le_bytes());
        header[4..6].copy_from_slice(&8u16.to_le_bytes());
        header[16..20].copy_from_slice(&(strip2.as_ptr() as u32).to_le_bytes());
        header[52..56].copy_from_slice(&8u32.to_le_bytes());
        let initial=header;
        let scaled=memory.hud_test_thunk([loader as *const () as u32,&width as *const u32 as u32,
            &malloc as *const u32 as u32,&free as *const u32 as u32],200,1080).unwrap();
        let run_scaled:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(scaled)};
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        BUFFER.with(|v|v.set(0));
        assert_eq!(run_scaled(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,initial);
        assert_eq!(SIZE.with(Cell::get),5120);
        assert_eq!(FREED.with(Cell::get),0);
        BUFFER.with(|v|v.set(enlarged.as_mut_ptr() as u32));
        assert_eq!(run_scaled(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(&header[4..6],&1280u16.to_le_bytes());
        assert_eq!(&header[6..8],&4u16.to_le_bytes());
        assert_eq!(&header[0..4],&5120u32.to_le_bytes());
        assert_eq!(FREED.with(Cell::get),strip2.as_ptr() as u32);
        for y in 0..4 {
            let add=if y<2 {0}else{10};
            let row=&enlarged[y*1280..(y+1)*1280];
            assert_eq!(&row[..4],&[10+add,10+add,11+add,11+add]);
            assert_eq!(&row[1276..],&[16+add,16+add,17+add,17+add]);
            for (x,&pixel) in row[4..1276].iter().enumerate() {
                assert_eq!(pixel,12+add+(x*4/1272) as u8);
            }
        }
        // Vertical overflow falls back before allocating or changing ownership.
        let tall=vec![0u8;8*600];
        header=initial;
        header[0..4].copy_from_slice(&4800u32.to_le_bytes());
        header[6..8].copy_from_slice(&600u16.to_le_bytes());
        header[16..20].copy_from_slice(&(tall.as_ptr() as u32).to_le_bytes());
        let too_tall=header;
        SIZE.with(|v|v.set(0));FREED.with(|v|v.set(0));
        assert_eq!(run_scaled(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,too_tall);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(FREED.with(Cell::get),0);
    }
    #[test]
    fn native_memory_live_roundtrip(){
        let mut m=LiveMemory::default();
        let a=m.allocate_aligned(17,16).unwrap();
        m.write_u32(a,42).unwrap();
        assert_eq!(unsafe{(a as *const u32).read()},42);
        unsafe{(a as *mut u32).write(99);}
        assert_eq!(m.read_u32(a).unwrap(),99);
        assert!(m.write_u32(a+15,0).is_err());
        assert_eq!(m.allocation_size(a).unwrap(),17);
        m.free(a).unwrap();
        assert!(m.read_u32(a).is_err());
    }
    #[test]
    fn unanchored_ui_group_rejection_returns_through_original_stack(){
        let mut memory=LiveMemory::default();
        let code=LiveMemory::ui_group_code(200,4,0,[0,0],None).unwrap();
        let entry=memory.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        // Zero and over-capacity counts exit before touching any header
        // or allocator. Repeated calls must preserve the caller's stack.
        for count in [0u32,5,0,5]{
            assert_eq!(run(&count as *const u32 as u32),0);
        }
    }
    #[test]
    fn unanchored_ui_group_accepts_only_supported_capacities(){
        for count in [3u32,4,21]{
            assert!(LiveMemory::ui_group_code(200,count,0,[0,0],None).is_ok());
        }
        for count in [0u32,1,2,5,20,22]{
            assert!(LiveMemory::ui_group_code(200,count,0,[0,0],None).is_err());
        }
        assert!(LiveMemory::ui_group_code(200,3,0,[1,2],None).is_err());
    }
