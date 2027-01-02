    #[test]
    fn finale_skip_changes_only_grandprize_controller_flag(){
        let mut memory=LiveMemory::default();
        let mut code=vec![0u8;4096];
        code[0x748..0x770].copy_from_slice(&LiveMemory::FINALE_SKIP_SITE);
        code[0x974..0x976].copy_from_slice(&[0x6a,1]);
        memory.map_image(0x0042f000,&code,&[5]).unwrap();
        assert!(memory.install_finale_skip().is_err());
        assert_eq!(memory.read_bytes(0x0042f748,40).unwrap(),LiveMemory::FINALE_SKIP_SITE);
        let mut data=vec![0u8;4096];
        data[0xcb0..0xcbb].copy_from_slice(b"GRANDPRIZE\0");
        data[0xbd0..0xbd8].copy_from_slice(b"fmv.zrd\0");
        memory.map_image(0x004dc000,&data,&[1]).unwrap();
        memory.install_finale_skip().unwrap();
        let mut expected=LiveMemory::FINALE_SKIP_SITE;expected[22]=1;
        assert_eq!(memory.read_bytes(0x0042f748,40).unwrap(),expected);
        assert_eq!(memory.read_bytes(0x0042f974,2).unwrap(),[0x6a,1]);
    }

    #[test]
    fn scene_skip_drains_nonpress_events_only_for_scene_caller(){
        let mut memory=LiveMemory::default();
        // Synthetic endpoints unwind the mock 28-byte frame and ESI save.
        let done=memory.map_thunks(&[0x83,0xc4,0x1c,0x5e,0x31,0xc0,0xc3]).unwrap();
        let retry=memory.map_thunks(&[0x83,0xc4,0x1c,0x5e,0xb8,1,0,0,0,0xc3]).unwrap();
        let scene=0x00463022u32;
        let thunk=memory.map_thunks(&LiveMemory::scene_skip_retry_code(scene,done,retry)).unwrap();
        for (key,caller,blocking,count,again) in [
            (0u32,scene,0u32,1u32,true),(0,scene,0,0,false),
            (1,scene,0,1,false),(0,0x12345678,0,1,false),
            (0,0x12345678,1,0,true),(1,0x12345678,1,1,false)]{
            let mut wrapper=vec![0x56,0x68];wrapper.extend(caller.to_le_bytes());
            wrapper.push(0x68);wrapper.extend(blocking.to_le_bytes());
            wrapper.push(0x68);wrapper.extend(count.to_le_bytes());
            wrapper.extend([0x83,0xec,0x10,0xbe]);wrapper.extend(key.to_le_bytes());
            wrapper.push(0x68);wrapper.extend(thunk.to_le_bytes());wrapper.push(0xc3);
            let run:extern "C" fn()->u32=unsafe{std::mem::transmute(memory.map_thunks(&wrapper).unwrap())};
            assert_eq!(run(),u32::from(again));
        }
        assert!(memory.install_scene_skip_input_fix().is_err());
    }

    #[test]
    fn pickup_parser_keeps_type_after_ninety_nine_instances(){
        let mut memory=LiveMemory::default();
        let entry=memory.map_thunks(&LiveMemory::pickup_name_parser_code()).unwrap();
        let parse:extern "fastcall" fn(*const u8,*mut u32)->u32=unsafe{std::mem::transmute(entry)};
        for (name,kind,instance) in [
            ("pu00000",0,0),("pu00799",7,99),("pu007100",7,100),
            ("pu039999999",39,999999),("pu0122147483646",12,2147483646)]{
            let mut node=[0u8;24];node[..name.len()].copy_from_slice(name.as_bytes());
            let mut ty=u32::MAX;assert_eq!(parse(node.as_ptr(),&mut ty),instance);assert_eq!(ty,kind);
        }
        for name in ["pu04000","pu0x001","pu003","xx00200","pu001-1","pu0012147483647","pu00199999999999"]{
            let mut node=[0u8;24];node[..name.len()].copy_from_slice(name.as_bytes());
            let mut ty=123;assert_eq!(parse(node.as_ptr(),&mut ty),u32::MAX);assert_eq!(ty,123);
        }
        let mut node=[b'1';24];node[..5].copy_from_slice(b"pu001");
        let mut ty=123;assert_eq!(parse(node.as_ptr(),&mut ty),u32::MAX);assert_eq!(ty,123);
        assert!(memory.install_pickup_instance_parser().is_err());
    }

    #[test]
    fn script_scroll_off_ignores_null_and_preserves_unrelated_model_fields(){
        let mut memory=LiveMemory::default();
        let entry=memory.map_thunks(&LiveMemory::SCROLL_OFF_REPLACEMENT).unwrap();
        let off:extern "thiscall" fn(u32,*const u32)->u32=unsafe{std::mem::transmute(entry)};
        assert_eq!(off(0,std::ptr::null()),0);
        let mut node=[0u32;16];
        assert_eq!(off(0,node.as_ptr()),0);
        let mut model=[0x12345678u32;12];
        model[1]=0xabcdefef;
        model[9]=1.0f32.to_bits();model[10]=(-2.0f32).to_bits();
        node[15]=model.as_mut_ptr() as u32;
        let mut expected=model;
        expected[1]&=!0x20;expected[9]=0;expected[10]=0;
        assert_eq!(off(0,node.as_ptr()),0);
        assert_eq!(model,expected);
        assert_eq!(off(0,node.as_ptr()),0);
        assert_eq!(model,expected);
        let mut page=vec![0u8;4096];
        page[0x8c0..0x8e0].copy_from_slice(&LiveMemory::SCROLL_OFF_ORIGINAL);
        memory.map_image(0x004c5000,&page,&[5]).unwrap();
        assert!(memory.install_script_scroll_off_fix().is_err());
        assert_eq!(memory.read_bytes(0x004c58c0,32).unwrap(),LiveMemory::SCROLL_OFF_ORIGINAL);
    }

    #[test]
    fn difficulty_archive_lookup_uses_loader_search_and_miss_sentinel(){
        let mut memory=LiveMemory::default();
        for value in [0u32,7,u32::MAX]{
            // Map only synthetic loader code at the known address. Execute
            // the emitted thunk, not the retail executable.
            let base=0x0048d000u32;
            let mut page=vec![0u8;4096];
            page[0x1c0]=0xb8;page[0x1c1..0x1c5].copy_from_slice(&value.to_le_bytes());page[0x1c5]=0xc3;
            // Each mock image has its own lifetime and no shared file cursor.
            let mut mock=LiveMemory::default();
            mock.map_image(base,&page,&[5]).unwrap();
            let thunk=mock.map_thunks(&LiveMemory::difficulty_archive_lookup_code()).unwrap();
            let callback:extern "C" fn()->u32=unsafe{std::mem::transmute(thunk as usize)};
            assert_eq!(callback(),u32::from(value!=u32::MAX));
        }
        let base=0x0041d000u32;
        let mut page=vec![0u8;4096];
        page[0xe1a..0xe1f].copy_from_slice(&[0xe8,0x21,0xef,0x06,0]);
        memory.map_image(base,&page,&[5]).unwrap();
        assert!(memory.install_difficulty_archive_lookup().is_err());
        assert_eq!(memory.read_bytes(0x0041de1a,5).unwrap(),[0xe8,0x21,0xef,0x06,0]);
    }

    #[test]
    fn movie_error_guards_preflight_and_branch_to_cleanup(){
        let base=0x00463000u32;
        let mut image=vec![0u8;8192];
        let signatures:[(u32,&[u8]);9]=[
            (0x0046409e,&[0x8b,0x3d,0xac,0xc4,0x4c,0]),
            (0x004640ea,&[0x8b,0x4d,0x68,0x8b,0x75,0x64]),
            (0x0046445a,&[0x33,0xc0,0x5f,0x5e,0xc2,4,0]),
            (0x004636f4,&[0x8b,0x5e,0x10,0xdd,0x44,0x24,0x18,0xdc,0x66,0x18,0xda,0x8b,0xec,0,0,0]),
            (0x00464099,&[0xe8,0x10,0x23,0x06,0]),
            (0x004640e5,&[0xe8,0xb8,0x22,0x06,0]),
            (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3]),
            (0x0046440f,&[0x57,0xff,0x15,0xd0,0xc0,0x4c,0]),
            (0x00464461,&[0x57,0xff,0x15,0xc4,0xc0,0x4c,0]),
        ];
        for (site,bytes) in signatures{let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);}
        for begin in [false,true]{
            let code=LiveMemory::movie_init_guard_code(begin);
            assert_eq!(code[3],if begin{0x75}else{0x74});
            let failure=5+code[4] as usize;
            assert_eq!(code[failure],0x9d);
            assert_eq!(code[failure-1],0xc3);
            assert!(code.ends_with(&[0x68,0xcc,0x3f,0x46,0,0xc3]));
        }
        let mut loop_page=vec![0u8;4096];
        loop_page[0xe54..0xe5a].copy_from_slice(&[0xdb,0x86,0xec,0,0,0]);
        {
            let mut memory=LiveMemory::default();
            memory.map_image(0x004bf000,&loop_page,&[5]).unwrap();
            let mut bad=image.clone();bad[(0x00464461-base) as usize]=0x90;
            memory.map_image(base,&bad,&[5,5]).unwrap();
            assert!(memory.install_movie_error_guards().is_err());
            assert_eq!(memory.read_bytes(0x0046409e,6).unwrap().as_slice(),signatures[0].1);
        }
        let mut memory=LiveMemory::default();
        memory.map_image(base,&image,&[5,5]).unwrap();
        memory.map_image(0x004bf000,&loop_page,&[5]).unwrap();
        memory.install_movie_error_guards().unwrap();
        assert_eq!(memory.read_bytes(0x004bfe54,1).unwrap(),[0xe9]);
        for (site,_) in signatures.into_iter().take(4){
            assert_eq!(memory.read_bytes(site,1).unwrap(),[0xe9]);
        }
    }


    #[test]
    fn movie_allocation_guards_release_partial_state_and_end_only_after_begin(){
        let base=0x00463000u32;
        let mut image=vec![0u8;8192];
        for (site,bytes) in LiveMemory::MOVIE_ALLOCATION_SITES.into_iter().chain([
            (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3][..]),
            (0x004640b3,&[0xff,0xd7][..]),(0x0046413d,&[0xff,0xd7][..]),
            (0x00463d71,&[0x89,0x46,0x44,0x89,0x46,0x48,0x89,0x86,0xe4,0,0,0][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        for stage in 1..6{
            let (site,original)=LiveMemory::MOVIE_ALLOCATION_SITES[stage];
            let code=LiveMemory::movie_allocation_guard_code(stage,site,original);
            let cleanup=LiveMemory::movie_allocation_cleanup_code(stage==5);
            assert!(code.ends_with(&cleanup));
            assert_eq!(cleanup.windows(5).any(|w|w==[0x68,0x0e,0x40,0,0]),stage==5);
            assert!(cleanup.ends_with(&[0x68,0xcc,0x3f,0x46,0,0xc3]));
            if stage>=4{assert_eq!(&code[code.len()-cleanup.len()-3..code.len()-cleanup.len()],&[0x83,0xc4,8]);}
        }
        {
            let mut m=LiveMemory::default();
            let mut bad=image.clone();bad[(0x0046413d-base) as usize]=0;
            m.map_image(base,&bad,&[5,5]).unwrap();
            assert!(m.install_movie_allocation_guards().is_err());
            assert_eq!(m.read_bytes(0x00463efa,6).unwrap().as_slice(),LiveMemory::MOVIE_ALLOCATION_SITES[0].1);
        }
        let mut m=LiveMemory::default();
        m.map_image(base,&image,&[5,5]).unwrap();
        m.install_movie_allocation_guards().unwrap();
        for (site,_) in LiveMemory::MOVIE_ALLOCATION_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn movie_output_guards_skip_failed_frames_and_advance_wrapped_second_length(){
        let clock=LiveMemory::movie_output_guard_code(0);
        let failure=clock.len()-14;
        assert_eq!(6+clock[5] as usize,failure);
        assert_eq!(11+clock[10] as usize,failure);
        assert_eq!(15+clock[14] as usize,21);
        for stage in 1..=2{
            let code=LiveMemory::movie_output_guard_code(stage);
            assert_eq!(&code[..4],&[0x85,0xc0,0x74,6]);
            assert_eq!(code.windows(7).any(|w|w==[0xb8,0xd0,0x68,0x4a,0,0xff,0xd0]),stage==2);
            assert!(code.ends_with(&[0xc7,0x44,0x24,0x10,0,0,0,0,0x68,0x79,0x37,0x46,0,0xc3]));
        }
        for stage in 4..=6 {
            let code=LiveMemory::movie_output_guard_code(stage);
            assert_eq!(&code[..5],&[0xb8,1,0,0,0]);
            assert_eq!(u32::from_le_bytes(code[6..10].try_into().unwrap()),LiveMemory::MOVIE_OUTPUT_SITES[stage].0+6);
        }
        let ring=LiveMemory::movie_output_guard_code(3);
        // The two distinct stack offsets are retained for unequal segments.
        assert_eq!(ring,&[0x8b,0x4c,0x24,0x14,0x8b,0x44,0x24,0x10,0x33,0xd2,
            0x68,0x30,0x46,0x46,0,0xc3]);
        let base=0x00463000u32;let mut image=vec![0u8;8192];
        for (site,bytes) in LiveMemory::MOVIE_OUTPUT_SITES.into_iter().chain([
            (0x0046371b,&[0xe8,0x80,0x0c,0,0][..]),
            (0x0046373d,&[0xe8,0xfe,0x30,4,0][..]),
            (0x00463746,&[0xe8,0x55,0x0c,0,0][..]),
            (0x00463753,&[0xe8,0x78,0x31,4,0][..]),
            (0x00463779,&[0x8b,0x44,0x24,0x10,0x5f,0x5e][..]),
            (0x00464603,&[0xe8,0xc4,0x1d,6,0][..]),
            (0x00464630,&[0xf7,0xb6,0x68,1,0,0][..]),
            (0x00464648,&[0x8b,0x54,0x24,4,0x50,0x51][..]),
            (0x004644c0,&[0x5f,0x5e,0xc2,4,0][..]),
            (0x00464501,&[0xc7,0x86,0xdc,1,0,0,0,0,0,0][..]),
            (0x0046452e,&[0x5f,0x5e,0xc2,4,0][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5,5]).unwrap();
        m.install_movie_output_guards().unwrap();
        for (site,_) in LiveMemory::MOVIE_OUTPUT_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn movie_audio_guards_leave_unpublished_audio_silent_on_init_failure(){
        let cleanup=LiveMemory::movie_audio_cleanup_code();
        assert!(cleanup.ends_with(&[0xc7,0x86,0x30,1,0,0,0,0,0,0,0x5f,0x5e,0x5b,0x59,0xc3]));
        for stage in (1..8).chain(9..12){assert!(LiveMemory::movie_audio_guard_code(stage).ends_with(&cleanup));}
        let prime=LiveMemory::movie_audio_guard_code(3);
        assert!(prime.windows(8).any(|w|w==[0x89,0x86,0xcc,1,0,0,0x01,0xc9]));
        let cursor=LiveMemory::movie_audio_guard_code(12);
        assert_eq!(&cursor[..10],&[0x8b,0x86,0xc8,1,0,0,0x01,0xc0,0x33,0xd2]);
        assert_eq!(&cursor[10..20],&[0xc7,0x86,0xdc,1,0,0,0,0,0,0]);
        let format=LiveMemory::movie_audio_guard_code(9);
        assert!(format.windows(3).any(|w|w==[0x83,0xf8,16]));
        let ring=LiveMemory::movie_audio_guard_code(10);
        assert!(ring.windows(5).any(|w|w==[0x3d,0,0,0x80,0]));
        assert!(ring.windows(8).any(|w|w==[0xf7,0xb6,0x68,1,0,0,0x85,0xd2]));
        let full=LiveMemory::movie_audio_guard_code(11);
        assert_eq!(full[7],0x70);
        assert!(full.windows(5).any(|w|w==[0x3d,0,0,0,1]));
        assert!(LiveMemory::movie_audio_guard_code(2).starts_with(&[0x9c,0x83,0xbe,0x68,1,0,0,0,0x7e]));
        let base=0x00464000u32;let mut image=vec![0u8;4096];
        for (site,bytes) in LiveMemory::MOVIE_AUDIO_SITES.into_iter().filter(|(site,_)|*site!=0x004a387f).chain([
            (0x00464202,&[0x83,0xc4,8][..]),(0x0046427b,&[0x83,0xc4,8][..]),
            (0x004642c7,&[0xe8,0x84,0xf5,3,0][..]),
            (0x00464284,&[0x33,0xd2,0x6a,0,0x6a,0,0x51,0x50,0x8b,0xc1,0xf7,0xb6,0x68,1,0,0][..]),
            (0x004642e4,&[0xf7,0xb6,0x68,1,0,0][..]),(0x00464325,&[0x83,0xc4,8][..]),
            (0x0046435c,&[0x83,0xc4,0x10][..]),(0x00464377,&[0xe8,0xd4,0xf4,3,0][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5]).unwrap();
        let mut factory=vec![0u8;4096];factory[0x87f..0x885].copy_from_slice(LiveMemory::MOVIE_AUDIO_SITES[8].1);
        m.map_image(0x004a3000,&factory,&[5]).unwrap();
        m.install_movie_audio_guards().unwrap();
        for (site,_) in LiveMemory::MOVIE_AUDIO_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn simulation_tick_delta_retains_milliseconds_and_wraps_without_fake_time(){
        let mut m=LiveMemory::default();
        let data=m.allocate(16).unwrap();
        let (previous,scale,delta)=(data,data+4,data+8);
        m.write_u32(scale,0.001f32.to_bits()).unwrap();
        let resume=m.map_thunks(&[0x83,0xc4,8,0xc3]).unwrap();
        let thunk=m.map_thunks(&LiveMemory::simulation_tick_delta_code(previous,scale,delta,resume)).unwrap();
        let mut code=vec![0x8b,0x44,0x24,4,0x83,0xec,8,0x89,4,0x24,0xc7,0x44,0x24,4,0,0,0,0,0x68];
        code.extend(thunk.to_le_bytes());code.push(0xc3);
        let run:extern "C" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap() as usize)};
        for (old,now,expected) in [(100,100,0.0f32),(100,116,0.016),
            (4_000_000_000,4_000_000_001,0.001),(u32::MAX-5,4,0.010)]{
            m.write_u32(previous,old).unwrap();
            assert_eq!(run(now),now);
            assert_eq!(m.read_u32(previous).unwrap(),now);
            let elapsed=f32::from_bits(m.read_u32(delta).unwrap());
            assert!((elapsed-expected).abs()<1e-8,"delta {elapsed}");
        }
    }

    #[test]
    fn paletted_uniform_alpha_uses_texel_not_destination_for_rgb565(){
        let base=0x0049c000u32;
        let mut image=vec![0u8;4096];
        for (site,original,_) in LiveMemory::PALETTED_ALPHA_PATCHES{
            let off=(site-base) as usize;
            image[off..off+original.len()].copy_from_slice(original);
        }
        // Reject a missing second-path signature before modifying first path.
        {
            let mut bad=image.clone();bad[0x2b2]=0x90;
            let mut m=LiveMemory::default();m.map_image(base,&bad,&[5]).unwrap();
            assert!(m.install_paletted_uniform_alpha_fix().is_err());
            let (site,original,_)=LiveMemory::PALETTED_ALPHA_PATCHES[0];
            assert_eq!(m.read_bytes(site,original.len()).unwrap(),original);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5]).unwrap();
        m.install_paletted_uniform_alpha_fix().unwrap();
        for (site,_,replacement) in LiveMemory::PALETTED_ALPHA_PATCHES{
            assert_eq!(m.read_bytes(site,replacement.len()).unwrap(),replacement);
        }
        // Exercise the installed instruction pairs in a synthetic cdecl
        // fixture. EAX initially contains the full source address; ECX
        // returns the destination word, EAX the actual palette color.
        for pair in LiveMemory::PALETTED_ALPHA_PATCHES.chunks_exact(2){
            let mut code=vec![0x55,0x56,0x57,0x8b,0x44,0x24,0x10,
                0x8b,0x74,0x24,0x14,0x8b,0x6c,0x24,0x18,0x33,0xc9];
            for &(site,_,replacement) in pair{
                code.extend(m.read_bytes(site,replacement.len()).unwrap());
            }
            code.extend([0xc1,0xe1,0x10,0x09,0xc8,0x5f,0x5e,0x5d,0xc3]);
            let thunk=m.map_thunks(&code).unwrap();
            let run:extern "C" fn(*const u8,*const u16,*const u16)->u32=
                unsafe{std::mem::transmute(thunk as usize)};
            let mut palette=[0u16;256];palette[7]=0x07e0;palette[255]=0xf81f;
            for (texel,color) in [(7u8,0x07e0u16),(255,0xf81f)]{
                for dest in [0u16,0xffff,0xf800,0x001f,0x07e0]{
                    assert_eq!(run(&texel,palette.as_ptr(),&dest),
                        (u32::from(dest)<<16)|u32::from(color));
                }
            }
        }
    }

    #[test]
    fn palette_attachment_guards_preserve_alpha_flags_and_shared_storage(){
        for fallback in [false,true]{
            let code=LiveMemory::palette_attach_code(fallback);
            let reg=if fallback{3}else{6};
            assert!(code.windows(4).any(|w|w==[0xf6,0x40|reg,9,0x80]));
            assert!(code.windows(4).any(|w|w==[0xf6,0x40|reg,9,0x10]));
            assert!(code.windows(4).any(|w|w==[0x80,0x60|reg,9,0x7f]));
            assert!(code.windows(6).any(|w|w==[0x66,0xc7,0x40|reg,0x0e,0,1]));
            assert!(!code.windows(4).any(|w|w==[0x80,0x60|reg,9,0xbf]));
        }
        let base=0x0046d000u32;let mut image=vec![0u8;8192];
        for (site,bytes) in LiveMemory::PALETTE_ATTACH_SITES.into_iter().chain([
            (0x0046ddc1,&[0xe8,0xaa,0x11,0,0][..]),
            (0x0046ddf0,&[0x66,0xc7,0x46,0x0e,0,1][..]),
            (0x0046de09,&[0x89,0x4e,0x18][..]),
            (0x0046d9d3,&[0xe8,0x98,0x15,0,0][..]),
            (0x0046ed23,&[0xf6,0x46,9,0x40][..]),
            (0x0046ed45,&[0x8a,0x4e,9,0xf6,0xc1,0x80,0x74,0x1a,0xf6,0xc1,0x10][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5,5]).unwrap();
        m.install_palette_attachment_fix().unwrap();
        for (site,_) in LiveMemory::PALETTE_ATTACH_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn sound_resume_gain_uses_log_delta_and_bounded_directsound_volume(){
        let code=LiveMemory::sound_resume_gain_code();
        let legacy=9+code[8] as usize;
        assert_eq!(&code[legacy..legacy+10],LiveMemory::SOUND_RESUME_GAIN_SITES[0].1);
        assert_eq!(code.windows(7).filter(|w|*w==[0xb8,0xa0,0xf9,0x49,0,0xff,0xd0]).count(),2);
        assert!(code.windows(6).any(|w|w==[0xd8,0x35,0xc0,0x2e,0x4d,0]));
        let resume=LiveMemory::sound_resume_source_code(0x12345678);
        assert!(resume.windows(4).any(|w|w==[0x89,0x44,0x24,0x18]));
        assert!(resume.windows(13).any(|w|w==[0x81,0xf9,0xf0,0xd8,0xff,0xff,0x7d,5,0xb9,0xf0,0xd8,0xff,0xff]));
        for offset in [24,28]{
            let play=LiveMemory::sound_capture_play_code(0x12345678,offset);
            assert!(play.windows(3).any(|w|w==[0x8b,0x45,offset]));
            assert!(play.ends_with(&[0xc2,0x0c,0]));
        }
        let set=LiveMemory::sound_capture_set_code(0x12345678);
        assert!(set.windows(4).any(|w|w==[0xff,0x74,0x24,0x38]));
        assert!(set.ends_with(&[0x68,0x30,0x2a,0x4a,0,0xc3]));
    }

    #[test]
    fn sound_snapshot_cleanup_only_releases_consumed_lists(){
        for stage in 0..8{
            let code=LiveMemory::sound_snapshot_code(stage);
            assert_eq!(code.windows(7).filter(|w|*w==[0xb8,0xf0,5,0x4a,0,0xff,0xd0]).count(),1);
            if stage<6{
                assert_eq!(&code[..3],&[0x85,0xc9,0x74]);
                let null=4+code[3] as usize;
                assert_eq!(&code[null..],&[0x33,0xc0,0xc3]);
                let resume=if stage<4{0x004a0500u32}else{0x004a0590};
                assert_eq!(u32::from_le_bytes(code[6..10].try_into().unwrap()),resume);
                if stage>=4{assert!(code.windows(7).any(|w|w==[0xc7,0x46,if stage==4{0x0c}else{0x18},0,0,0,0]));}
            }else{
                assert!(code.windows(6).any(|w|w==[0x8b,0x44,0x24,0x10,0x5b,0x68]));
                assert_eq!(u32::from_le_bytes(code[code.len()-5..code.len()-1].try_into().unwrap()),LiveMemory::SOUND_SNAPSHOT_SITES[stage].0+5);
            }
        }
    }

    #[test]
    fn cd_selection_guard_handles_single_audio_track_and_no_audio(){
        for (site,_) in LiveMemory::CD_SELECTION_SITES{
            let code=LiveMemory::cd_selection_guard_code(site);
            assert_eq!(&code[..7],&[0x83,0xf9,2,0x72,21,0x74,11]);
            assert_eq!(&code[7..12],&[0x83,0xe9,2,0xf7,0xf9]);
            assert_eq!(&code[18..20],&[0x33,0xd2]);
            assert_eq!(u32::from_le_bytes(code[27..31].try_into().unwrap()),if site==0x0042f1ea{0x0042f1fe}else{0x0042f8d4});
        }
        let base=0x0042f000u32;let mut page=vec![0u8;4096];
        for (site,bytes) in LiveMemory::CD_SELECTION_SITES.into_iter().chain([
            (0x0042f1e0,&[0xe8,0x4b,0x37,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
            (0x0042f8b6,&[0xe8,0x75,0x30,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
            (0x0042f1ef,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0xe2,0x33,7,0][..]),
            (0x0042f8c5,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0x0c,0x2d,7,0][..]),
        ]){
            let off=(site-base) as usize;page[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&page,&[5]).unwrap();
        m.install_cd_selection_guard().unwrap();
        for (site,_) in LiveMemory::CD_SELECTION_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn movie_audio_clock_thunk_preserves_original_conversion(){
        let mut m=LiveMemory::default();let mut page=vec![0u8;4096];
        page[0x704..0x709].copy_from_slice(&[0xe8,0x9d,0x29,6,0]);
        m.map_image(0x00463000,&page,&[5]).unwrap();
        m.install_movie_audio_clock_thunk(0x10000000).unwrap();
        let p=m.read_bytes(0x00463704,5).unwrap();
        assert_eq!(p[0],0xe9);
        let target=0x00463709u32.wrapping_add(u32::from_le_bytes(p[1..5].try_into().unwrap()));
        assert_eq!(m.read_bytes(target,23).unwrap(),[0xb8,0xa6,0x60,0x4c,0,0xff,0xd0,0x57,0x50,0x53,0xb8,
            0,0,0,0x10,0xff,0xd0,0x68,9,0x37,0x46,0,0xc3]);
    }

    #[test]
    fn movie_clock_guards_use_fraction_and_skip_before_x87(){
        for looping in [false,true]{
            let code=LiveMemory::movie_clock_guard_code(looping);
            let failure=if looping{code.len()-7}else{code.len()-15};
            assert_eq!(code[failure],0x9d);
            let mut at=if looping{1}else{4};
            if !looping{assert_eq!(at+4+code[at+3] as usize,failure);at+=4;}
            for _ in 0..if looping{4}else{3}{
                assert_eq!(at+6+code[at+5] as usize,failure);at+=6;
            }
            assert_eq!(code[at],0x9d);
            assert!(code.windows(3).any(|w|w==if looping{[0xda,0x76,0x64]}else{[0xda,0x73,0x64]}));
        }
    }

    #[test]
    fn alpha_bottom_clip_rejects_one_past_last_row() {
        let base = 0x0048f000u32;
        let site = 0x0048f61fu32;
        let mut page = vec![0u8; 4096];
        let off = (site - base) as usize;
        page[off..off+5].copy_from_slice(&LiveMemory::ALPHA_BOTTOM_CLIP);
        {
            let mut bad = page.clone();
            bad[off+1] = 4;
            let mut m = LiveMemory::default();
            m.map_image(base, &bad, &[5]).unwrap();
            assert!(m.install_alpha_bottom_clip_fix().is_err());
            assert_eq!(m.read_bytes(site, 5).unwrap(), bad[off..off+5]);
        }
        let mut m = LiveMemory::default();
        m.map_image(base, &page, &[5]).unwrap();
        m.install_alpha_bottom_clip_fix().unwrap();
        let patched = m.read_bytes(site, 5).unwrap();
        assert_eq!(patched, [0x72, 3, 0x8d, 0x42, 0xff]);
        // Execute the installed branch and clamp in a synthetic cdecl fixture.
        let mut code = vec![0x8b,0x44,0x24,4,0x8b,0x54,0x24,8,0x39,0xd0];
        code.extend(patched);
        code.push(0xc3);
        let run: extern "C" fn(u32,u32)->u32 =
            unsafe { std::mem::transmute(m.map_thunks(&code).unwrap() as usize) };
        for limit in [480u32, 720, 1080] {
            assert_eq!(run(limit-2,limit),limit-2);
            assert_eq!(run(limit-1,limit),limit-1);
            assert_eq!(run(limit,limit),limit-1);
            assert_eq!(run(limit+1,limit),limit-1);
        }
        assert_eq!(run(463+18-1,480)-463+1,17);
    }
