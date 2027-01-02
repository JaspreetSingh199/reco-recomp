
    #[test]
    fn avi_stream_read_rejects_invalid_inputs_without_guest_writes() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-read-invalid-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("read.avi"), avi_test_read_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let read_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamRead".into()));
        let read_target = registry.target_address(&read_identity).unwrap();
        let release_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamRelease".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"read.avi\0").unwrap();
        io.write_u32(0x200, 0).unwrap();
        let open_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &open_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let handle = io.read_u32(0x200).unwrap();
        let sentinel = [0x5a; 64];

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0x1122_3344).unwrap();
        io.write_u32(0x344, 0x5566_7788).unwrap();
        let invalid_handle = avi_test_read_frame(0xdead_beef, 2, 1, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &invalid_handle, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0x1122_3344);
        assert_eq!(io.read_u32(0x344).unwrap(), 0x5566_7788);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_u32(0x340, 0x1122_3344).unwrap();
        io.write_u32(0x344, 0x5566_7788).unwrap();
        let negative_buffer = avi_test_read_frame(handle, 2, 1, 0x400, -1, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &negative_buffer, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADSIZE)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_u32(0x340, 0x1122_3344).unwrap();
        io.write_u32(0x344, 0x5566_7788).unwrap();
        let negative_samples = avi_test_read_frame(handle, 2, -2, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &negative_samples, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        let convenient_no_counts = avi_test_read_frame(handle, 2, -1, 0x400, 64, 0, 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &convenient_no_counts,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        for position in [-1, 1, 5] {
            io.write_bytes(0x400, &sentinel).unwrap();
            io.write_u32(0x340, 0x1122_3344).unwrap();
            io.write_u32(0x344, 0x5566_7788).unwrap();
            let out_of_range =
                avi_test_read_frame(handle, position, 1, 0x400, 64, 0x340, 0x344);
            assert_eq!(
                registry
                    .invoke_with_io(
                        &read_identity,
                        read_target,
                        &out_of_range,
                        &mut state,
                        &mut io
                    )
                    .unwrap(),
                ProviderReturn::U32(AVIERR_NODATA)
            );
            assert_eq!(io.read_u32(0x340).unwrap(), 0);
            assert_eq!(io.read_u32(0x344).unwrap(), 0);
            assert_eq!(
                io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
                sentinel.as_slice()
            );
        }

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0x1122_3344).unwrap();
        io.write_u32(0x344, 0x5566_7788).unwrap();
        let bad_buffer_pointer =
            avi_test_read_frame(handle, 2, 1, 0xffff_fff0, 64, 0x340, 0x344);
        assert!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &bad_buffer_pointer,
                    &mut state,
                    &mut io
                )
                .is_err()
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        let bad_count_pointer = avi_test_read_frame(handle, 2, 1, 0x400, 64, 0xffff_fff0, 0);
        assert!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &bad_count_pointer,
                    &mut state,
                    &mut io
                )
                .is_err()
        );
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        let release = avi_test_release_frame(handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0x1122_3344).unwrap();
        io.write_u32(0x344, 0x5566_7788).unwrap();
        let released = avi_test_read_frame(handle, 2, 1, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &released, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0x1122_3344);
        assert_eq!(io.read_u32(0x344).unwrap(), 0x5566_7788);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codec_system_profile_preserves_unrelated_keys_and_sections(){
        let root=std::env::temp_dir().join(format!("recoil-profile-test-{}",std::process::id()));
        std::fs::create_dir_all(root.join("Windows")).unwrap();
        let path=root.join("Windows/system.ini");
        std::fs::write(&path,";comment\r\n[drivers32]\r\nVIDC.IV50=old.dll\r\nother=keep\r\n[other]\r\nx=y\r\n").unwrap();
        write_codec_profile(&root,"Drivers32",Some("VIDC.IV50"),Some("local.dll")).unwrap();
        let updated=std::fs::read_to_string(&path).unwrap();
        assert_eq!(updated,";comment\r\n[drivers32]\r\nVIDC.IV50=local.dll\r\nother=keep\r\n[other]\r\nx=y\r\n");
        write_codec_profile(&root,"drivers32",Some("vidc.iv50"),None).unwrap();
        let updated=std::fs::read_to_string(&path).unwrap();
        assert!(!updated.contains("IV50"));assert!(updated.contains("other=keep"));
        assert_eq!(write_codec_profile(&root,"bad\n[other]",Some("x"),Some("z")),Err(87));
        assert_eq!(std::fs::read_to_string(&path).unwrap(),updated);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codec_static_bitmap_resource_is_composited_and_retired_with_page(){
        let mut io=DdrawTestIo::new(0x4000);
        let base=0x1000u32;
        io.write_u32(base+0x3c,0x80).unwrap();
        io.write_bytes(base+0x98,&0x10bu16.to_le_bytes()).unwrap();
        io.write_u32(base+0x98+112,0x200).unwrap();
        let root=base+0x200;
        for (offset,id,next) in [(0,2,0x80000020),(0x20,123,0x80000040),(0x40,0,0x60)]{
            io.write_bytes(root+offset+14,&1u16.to_le_bytes()).unwrap();
            io.write_u32(root+offset+16,id).unwrap();
            io.write_u32(root+offset+20,next).unwrap();
        }
        let mut dib=vec![0u8;44];
        dib[..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[40..44].copy_from_slice(&[3,4,5,0]);
        io.write_u32(root+0x60,0x300).unwrap();
        io.write_u32(root+0x64,dib.len() as u32).unwrap();
        io.write_bytes(base+0x300,&dib).unwrap();
        assert!(dialog_static_bitmap(&io,base,&ResourceKey::Id(123),3).is_none());
        assert!(dialog_static_bitmap(&io,base,&ResourceKey::Id(999),16).is_none());

        let mut bytes=Vec::new();
        for v in [0x40000000u32,0]{bytes.extend(v.to_le_bytes());}
        for v in [1u16,0,0,80,40,0,0,0]{bytes.extend(v.to_le_bytes());}
        while bytes.len()%4!=0{bytes.push(0);}
        for v in [0x5000000eu32,0]{bytes.extend(v.to_le_bytes());}
        for v in [4u16,8,12,16,101,0xffff,0x82,0xffff,123,0]{bytes.extend(v.to_le_bytes());}
        let template=parse_hidden_dialog_template(&bytes).unwrap();
        assert_eq!(template.controls[0].bitmap,Some(ResourceKey::Id(123)));
        let mut crt=CrtState::default();
        crt.window_proc.insert(10,0x401000);
        let (page,_)=create_hidden_dialog(&mut crt,&io,template,10,base,0x401000,0).unwrap();
        let control=page+4;
        assert_eq!(crt.dialog_static_bitmaps[&control].pixels,vec![3,4,5,255]);
        let mut target=vec![42;4*4*4];
        composite_modal_canvas(&crt,control,&mut target,(4,4),(1,1),2,(2,2,3,3));
        assert_eq!(&target[(2*4+2)*4..(2*4+3)*4],&[3,4,5,255]);
        assert_eq!(&target[(1*4+1)*4..(1*4+2)*4],&[42;4]);
        assert!(crt.gdi_objects.is_empty());
        destroy_dialog_subtree(&mut crt,page);
        assert!(!crt.dialog_static_bitmaps.contains_key(&control));
    }

    #[test]
    fn dialog_bitmap_resource_rejects_malformed_geometry_and_palette(){
        let mut dib=vec![0u8;48];
        dib[..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&8u16.to_le_bytes());
        dib[32..36].copy_from_slice(&1u32.to_le_bytes());
        dib[40..44].copy_from_slice(&[3,4,5,0]);
        assert_eq!(gdi_decode_bitmap_resource(&dib).unwrap(),(1,1,vec![3,4,5,255]));
        dib[44]=1;
        assert!(gdi_decode_bitmap_resource(&dib).is_err());
        dib[44]=0;
        assert!(gdi_decode_bitmap_resource(&dib[..47]).is_err());
        dib[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
        assert!(gdi_decode_bitmap_resource(&dib).is_err());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(gdi_decode_bitmap_resource(&dib).is_err());
    }

    #[test]
    fn codec_desktop_geometry_uses_guest_display_dimensions() {
        let mut crt = CrtState::default();
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io = DdrawTestIo::new(0x4000);
        let call = |crt: &mut CrtState, io: &mut DdrawTestIo, name: &str, args: Vec<u32>| {
            let id = ImportIdentity::new("user32", ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&id, registry.target_address(&id).unwrap(),
                &GuestCallFrame { return_address:0x00401000, ecx:0, argument_base:0, arguments:args }, crt, io).unwrap()
        };
        assert_eq!(call(&mut crt,&mut io,"GetDesktopWindow",vec![]),ProviderReturn::U32(DESKTOP_WINDOW_HANDLE));
        for (w,h) in [(640,480),(1920,1080)] {
            crt.ddraw.display_width=w;
            crt.ddraw.display_height=h;
            for name in ["GetWindowRect","GetClientRect"] {
                assert_eq!(call(&mut crt,&mut io,name,vec![DESKTOP_WINDOW_HANDLE,0x100]),ProviderReturn::U32(1));
                assert_eq!([io.read_u32(0x100).unwrap(),io.read_u32(0x104).unwrap(),
                    io.read_u32(0x108).unwrap(),io.read_u32(0x10c).unwrap()],[0,0,w,h]);
            }
        }
        crt.window_rect.insert(10,(20,30,40,50));
        crt.window_style.insert(10,0x4000_0000);
        crt.window_parent.insert(10,DESKTOP_WINDOW_HANDLE);
        assert_eq!(window_screen_origin(&crt,10),Some((20,30)));
        assert_eq!(call(&mut crt,&mut io,"GetWindowRect",vec![10,0x100]),ProviderReturn::U32(1));
        assert_eq!(io.read_u32(0x100).unwrap(),20);
        assert_eq!(io.read_u32(0x104).unwrap(),30);
        crt.ddraw.display_width=u32::MAX;
        assert_eq!(call(&mut crt,&mut io,"GetWindowRect",vec![DESKTOP_WINDOW_HANDLE,0x100]),ProviderReturn::U32(0));
        assert_eq!(io.read_u32(0x100).unwrap(),20);
    }

    #[test]
    fn codec_modal_auto_radio_selection_stays_within_page_group(){
        let mut crt=CrtState::default();
        for (h,p,s) in [(20,10,0x50020009),(24,10,0x50000009),(28,10,0x50000003),
            (32,10,0x50020009),(36,10,0x50000004),(40,12,0x50020009)]{
            crt.window_parent.insert(h,p);
            crt.window_proc.insert(h,0x7ffe0254);
            crt.window_style.insert(h,s);
            crt.window_class.insert(h,"button".into());
            crt.window_button_checks.insert(h,1);
        }
        assert!(modal_auto_radio_select(&mut crt,24));
        assert_eq!(crt.window_button_checks[&20],0);
        for h in [24,28,32,36,40]{assert_eq!(crt.window_button_checks[&h],1);}
        assert!(!modal_auto_radio_select(&mut crt,36));
        assert!(modal_auto_radio_select(&mut crt,32));
        assert_eq!(crt.window_button_checks[&36],0);
        assert_eq!(crt.window_button_checks[&24],1);
    }

    #[test]
    fn codec_modal_nested_page_owns_drawing_and_paint_messages(){
        let mut crt=CrtState::default();
        for (h,p,r,style) in [
            (10,0,(100,200,120,220),0),
            (20,10,(4,5,14,15),0x4000_0000),
            (24,20,(-2,7,8,17),0x4000_0000),
            (30,10,(0,0,5,5),0x8000_0000),
            (40,0,(0,0,5,5),0x4000_0000),
        ]{
            crt.window_proc.insert(h,0x401000);
            crt.window_parent.insert(h,p);
            crt.window_rect.insert(h,r);
            crt.window_style.insert(h,style);
            crt.window_visible.insert(h,true);
        }
        crt.modal_dialog=Some(ModalDialog{hwnd:10,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
        assert!(modal_owns_window(&crt,24));
        assert!(!modal_owns_window(&crt,30));
        assert_eq!(modal_descendant_geometry(&crt,10,24),Some(((2,12,12,22),(4,12,12,15),true)));
        crt.window_enabled.insert(20,false);
        assert_eq!(modal_descendant_geometry(&crt,10,24).unwrap().2,false);
        crt.window_visible.insert(20,false);
        assert!(modal_descendant_geometry(&crt,10,24).is_none());
        crt.window_visible.insert(20,true);
        crt.window_parent.insert(40,40);
        assert!(!modal_owns_window(&crt,40));
        push_guest_message(&mut crt,30,0xf,0,0);
        modal_invalidate(&mut crt,24,None,false);
        push_guest_message(&mut crt,20,0x111,2,24);
        push_guest_message(&mut crt,10,0x111,1,0);
        assert_eq!(take_modal_message(&mut crt,10).unwrap().hwnd,24);
        let command=take_modal_message(&mut crt,10).unwrap();
        assert_eq!((command.hwnd,command.message,command.wparam,command.lparam),(20,0x111,2,24));
        assert_eq!(take_modal_message(&mut crt,10).unwrap().hwnd,10);
        assert!(take_modal_message(&mut crt,10).is_none());
        assert_eq!(crt.message_queue.front().unwrap().hwnd,30);
        let mut io=DdrawTestIo::new(0x4000);
        crt.gdi_objects.insert(100,GdiObject::Dc(GdiDc{bitmap:0,hwnd:24,is_window_dc:true,font:0,text_color:0xff,bk_color:0,bk_mode:1}));
        assert_eq!(gdi_draw_text(&mut io,&mut crt,100,b"A",(0,0,10,10),0,0).unwrap(),16);
        assert!(crt.modal_canvases.contains_key(&24));
        assert!(!crt.modal_canvases.contains_key(&10));
    }

    #[test]
    fn codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback(){
        let mut crt=CrtState::default();
        crt.window_proc.insert(10,0x401000);
        crt.window_rect.insert(10,(20,30,24,34));
        crt.modal_dialog=Some(ModalDialog{hwnd:10,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
        modal_canvas(&mut crt,10).unwrap().pixels.fill(255);
        modal_invalidate(&mut crt,10,Some((2,2,4,4)),false);
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x4000);
        let call=|crt:&mut CrtState,io:&mut DdrawTestIo,name:&str,args:Vec<u32>|{
            let id=ImportIdentity::new("user32",ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&id,registry.target_address(&id).unwrap(),&GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args},crt,io).unwrap()
        };
        // Shrink without redraw: retain overlapping pixels and retire fully
        // clipped invalidation. No stale paint notification is delivered.
        assert_eq!(call(&mut crt,&mut io,"SetWindowPos",vec![10,0,20,30,2,2,8]),ProviderReturn::U32(1));
        assert_eq!(crt.modal_canvases[&10].pixels,vec![255;16]);
        assert!(crt.modal_invalid.is_empty());
        assert!(crt.message_queue.is_empty());
        let ProviderReturn::GuestCallSequence{calls,final_eax:Some(1)}=
            call(&mut crt,&mut io,"MoveWindow",vec![10,40,50,5,3,1])else{panic!("missing synchronous repaint");};
        assert_eq!(calls[0].arguments,vec![10,0xf,0,0]);
        assert_eq!(crt.modal_invalid[&10],ModalInvalid{rect:(0,0,5,3),erase:true});
        let ProviderReturn::U32(hdc)=call(&mut crt,&mut io,"BeginPaint",vec![10,0x100])else{panic!("missing paint context");};
        assert_eq!(io.read_u32(0x110).unwrap(),5);
        assert_eq!(io.read_u32(0x114).unwrap(),3);
        assert_eq!(crt.modal_canvases[&10].pixels,vec![0;60]);
        assert_eq!(call(&mut crt,&mut io,"SetWindowPos",vec![10,0,0,0,1,1,10]),ProviderReturn::U32(1));
        assert_eq!(crt.modal_paint_clips[&hdc],(0,0,1,1));
        assert_eq!(call(&mut crt,&mut io,"EndPaint",vec![10,0x100]),ProviderReturn::U32(1));
        assert_eq!(call(&mut crt,&mut io,"MoveWindow",vec![10,i32::MAX as u32,0,2,1,0]),ProviderReturn::U32(0));
        assert_eq!(crt.window_rect[&10],(40,50,41,51));
    }

    #[test]
    fn dialog_modal_invalidation_coalesces_and_erase_is_clipped(){
        let mut crt=CrtState::default();
        crt.window_proc.insert(10,0x401000);
        crt.window_rect.insert(10,(20,30,24,34));
        crt.modal_dialog=Some(ModalDialog{hwnd:10,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
        modal_canvas(&mut crt,10).unwrap().pixels.fill(255);
        modal_invalidate(&mut crt,10,Some((-2,-2,2,2)),false);
        modal_invalidate(&mut crt,10,Some((1,1,3,3)),true);
        assert_eq!(crt.message_queue.len(),1);
        assert_eq!(crt.modal_invalid[&10],ModalInvalid{rect:(0,0,3,3),erase:true});
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x4000);
        let mut call=|name:&str,args:Vec<u32>|{
            let id=ImportIdentity::new("user32",ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&id,registry.target_address(&id).unwrap(),&GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args},&mut crt,&mut io).unwrap()
        };
        let ProviderReturn::GuestCallSequence{calls,final_eax:Some(1)}=call("UpdateWindow",vec![10]) else{panic!("paint callback");};
        assert_eq!(calls[0].arguments,vec![10,0xf,0,0]);
        let ProviderReturn::U32(hdc)=call("BeginPaint",vec![10,0x100]) else{panic!("paint context");};
        assert_eq!(call("ReleaseDC",vec![10,hdc]),ProviderReturn::U32(0));
        assert_eq!(call("EndPaint",vec![10,0x100]),ProviderReturn::U32(1));
        assert!(crt.modal_invalid.is_empty());
        assert!(crt.message_queue.is_empty());
        assert!(crt.modal_paint_clips.is_empty());
        assert_eq!(io.read_u32(0x110).unwrap(),3);
        assert_eq!(&crt.modal_canvases[&10].pixels[..4],&[0;4]);
        assert_eq!(&crt.modal_canvases[&10].pixels[12..16],&[255;4]);
    }

    #[test]
    fn codec_gdi_get_object_reports_real_layout_and_rejects_invalid_handles(){
        let mut io=DdrawTestIo::new(0x4000);
        let mut crt=CrtState::default();
        crt.gdi_objects.insert(100,GdiObject::Bitmap(GdiBitmap{width:3,height:2,bpp:32,pixels:0x2000}));
        crt.gdi_objects.insert(101,GdiObject::Brush(0x00332211));
        crt.gdi_objects.insert(102,GdiObject::Brush(u32::MAX));
        crt.gdi_objects.insert(103,GdiObject::Other);
        io.write_bytes(0x1000,&[0xa5;64]).unwrap();
        assert_eq!(gdi_get_object(&mut io,&crt,100,0,0).unwrap(),24);
        assert_eq!(gdi_get_object(&mut io,&crt,100,23,0x1000).unwrap(),0);
        assert_eq!(gdi_get_object(&mut io,&crt,99,64,0x1000).unwrap(),0);
        assert_eq!(gdi_get_object(&mut io,&crt,103,64,0x1000).unwrap(),0);
        assert_eq!(io.read_bytes(0x1000,64).unwrap(),[0xa5;64]);
        assert_eq!(gdi_get_object(&mut io,&crt,100,64,0x1000).unwrap(),24);
        assert_eq!(io.read_u32(0x1004).unwrap(),3);
        assert_eq!(io.read_u32(0x1008).unwrap(),2);
        assert_eq!(io.read_u32(0x100c).unwrap(),12);
        assert_eq!(io.read_u32(0x1014).unwrap(),0x2000);
        assert_eq!(io.read_bytes(0x1018,4).unwrap(),[0xa5;4]);
        assert_eq!(gdi_get_object(&mut io,&crt,101,12,0x1000).unwrap(),12);
        assert_eq!(io.read_u32(0x1000).unwrap(),0);
        assert_eq!(io.read_u32(0x1004).unwrap(),0x00332211);
        assert_eq!(gdi_get_object(&mut io,&crt,102,12,0x1000).unwrap(),12);
        assert_eq!(io.read_u32(0x1000).unwrap(),1);
    }
