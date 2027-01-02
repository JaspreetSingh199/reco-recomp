
    #[test]
    fn codec_system_palette_entries_use_live_primary_and_requested_range(){
        let mut io=DdrawTestIo::new(0x4000);
        let mut crt=CrtState::default();
        let dc=100;
        crt.gdi_objects.insert(dc,GdiObject::Dc(GdiDc{bitmap:0,hwnd:10,is_window_dc:true,
            font:0,text_color:0,bk_color:0,bk_mode:1}));
        io.write_bytes(0x1000,&[0xa5;16]).unwrap();
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,dc,0,3,0x1000).unwrap(),0);
        assert_eq!(io.read_bytes(0x1000,16).unwrap(),[0xa5;16]);
        let pixel_format=DdrawPixelFormat{flags:0x20,bit_count:8,red_mask:0,green_mask:0,blue_mask:0,alpha_mask:0};
        let surface=DdrawSurface{width:1,height:1,pitch:4,bpp:8,pixel_format,caps:0,caps2:0,
            pixels:0x2000,locked:false,lost:false,attached:Vec::new(),palette:300,
            src_color_key:None,dest_color_key:None,is_primary:true,dc_count:0};
        crt.ddraw.primary=200;
        crt.ddraw.surfaces.insert(200,surface);
        let mut entries=vec![0;256];entries[254]=0x00332211;entries[255]=0x00665544;
        crt.ddraw.palettes.insert(300,DdrawPalette{entries,flags:0});
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,dc,0,0,0).unwrap(),256);
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,dc,254,u32::MAX,0x1000).unwrap(),2);
        assert_eq!(io.read_bytes(0x1000,16).unwrap(),[0x11,0x22,0x33,0,0x44,0x55,0x66,0,0xa5,0xa5,0xa5,0xa5,0xa5,0xa5,0xa5,0xa5]);
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,dc,256,1,0x1000).unwrap(),0);
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,99,0,1,0x1000).unwrap(),0);
        crt.ddraw.palettes.get_mut(&300).unwrap().entries[255]=0x00ccbbaa;
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,dc,255,1,0x1000).unwrap(),1);
        assert_eq!(io.read_bytes(0x1000,4).unwrap(),[0xaa,0xbb,0xcc,0]);
        crt.ddraw.surfaces.get_mut(&200).unwrap().bpp=16;
        assert_eq!(gdi_get_system_palette_entries(&mut io,&crt,dc,0,1,0x1000).unwrap(),0);
        assert_eq!(io.read_bytes(0x1000,4).unwrap(),[0xaa,0xbb,0xcc,0]);
    }

    #[test]
    fn dialog_modal_canvas_text_blit_and_composition_are_isolated(){
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x4000);
        crt.window_proc.insert(10,1);
        crt.window_rect.insert(10,(50,60,66,76));
        crt.modal_dialog=Some(ModalDialog{hwnd:10,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
        crt.gdi_objects.insert(100,GdiObject::Dc(GdiDc{bitmap:0,hwnd:10,is_window_dc:true,font:0,text_color:0xff,bk_color:0,bk_mode:1}));
        // No primary surface exists; text still draws into the modal client.
        assert_eq!(gdi_draw_text(&mut io,&mut crt,100,b"A",(0,0,16,16),0,0).unwrap(),16);
        assert!(crt.modal_canvases[&10].pixels.chunks_exact(4).any(|p|p==[0,0,255,255]));
        crt.gdi_objects.insert(104,GdiObject::Bitmap(GdiBitmap{width:2,height:2,bpp:32,pixels:0x1000}));
        crt.gdi_objects.insert(108,GdiObject::Dc(GdiDc{bitmap:104,hwnd:0,is_window_dc:false,font:0,text_color:0,bk_color:0,bk_mode:1}));
        io.write_bytes(0x1000,&[7,8,9,0].repeat(4)).unwrap();
        gdi_blit(&mut io,&mut crt,100,-1,-1,2,2,108,0,0,2,2).unwrap();
        assert_eq!(&crt.modal_canvases[&10].pixels[..4],&[7,8,9,255]);
        let before=crt.modal_canvases[&10].pixels.clone();
        gdi_blit(&mut io,&mut crt,100,0,0,1,1,108,-1,0,1,1).unwrap();
        assert_eq!(crt.modal_canvases[&10].pixels,before);
        let mut host=vec![42;8*8*4];
        composite_modal_canvas(&crt,10,&mut host,(8,8),(2,2),2,(3,3,4,4));
        assert_eq!(&host[(3*8+3)*4..(3*8+4)*4],&[7,8,9,255]);
        assert_eq!(&host[(2*8+2)*4..(2*8+3)*4],&[42;4]);
        assert_eq!(&host[..4],&[42;4]);
        finish_modal_dialog(&mut crt);
        assert!(crt.modal_canvases.is_empty());
    }

    #[test]
    fn dialog_subtree_cleanup_retires_nested_controls_and_preserves_owner(){
        let mut crt=CrtState::default();
        for (hwnd,parent) in [(10,0),(20,10),(24,20),(28,24),(40,10)]{
            crt.window_proc.insert(hwnd,0x401000);
            crt.window_parent.insert(hwnd,parent);
            crt.window_text.insert(hwnd,"test".into());
            crt.gdi_objects.insert(hwnd+100,GdiObject::Dc(GdiDc{
                bitmap:0,hwnd,is_window_dc:true,font:0,text_color:0,bk_color:0,bk_mode:2,
            }));
            crt.paint_contexts.insert(hwnd+100,hwnd);
        }
        crt.hidden_dialogs.insert(20);
        crt.hidden_dialogs.insert(24);
        crt.focused_window=28;
        destroy_dialog_subtree(&mut crt,20);
        for hwnd in [20,24,28]{
            assert!(!crt.window_proc.contains_key(&hwnd));
            assert!(!crt.window_parent.contains_key(&hwnd));
            assert!(!crt.hidden_dialogs.contains(&hwnd));
            assert!(!crt.gdi_objects.contains_key(&(hwnd+100)));
            assert!(!crt.paint_contexts.contains_key(&(hwnd+100)));
        }
        assert_eq!(crt.focused_window,0);
        for hwnd in [10,40]{
            assert!(crt.window_proc.contains_key(&hwnd));
            assert!(crt.gdi_objects.contains_key(&(hwnd+100)));
        }
        destroy_dialog_subtree(&mut crt,20);
        assert_eq!(crt.window_proc.len(),2);
    }
    #[test]
    fn dialog_destroy_retires_owned_window_dcs_only(){
        let mut crt=CrtState::default();
        for (handle,hwnd,is_window_dc) in [(100,10,true),(104,10,true),(108,20,true),(112,10,false)]{
            crt.gdi_objects.insert(handle,GdiObject::Dc(GdiDc{
                bitmap:0,hwnd,is_window_dc,font:0,text_color:0,bk_color:0,bk_mode:2,
            }));
        }
        crt.paint_contexts.insert(100,10);
        crt.paint_contexts.insert(108,20);
        destroy_window_state(&mut crt,10);
        assert!(!crt.gdi_objects.contains_key(&100));
        assert!(!crt.gdi_objects.contains_key(&104));
        assert!(crt.gdi_objects.contains_key(&108));
        assert!(crt.gdi_objects.contains_key(&112));
        assert!(!crt.paint_contexts.contains_key(&100));
        assert_eq!(crt.paint_contexts.get(&108),Some(&20));
    }

    #[test]
    fn dialog_end_paint_requires_matching_window_and_context(){
        let mut crt=CrtState::default();
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x4000);
        crt.window_proc.insert(10,0x401000);
        crt.window_proc.insert(20,0x401000);
        let mut call=|name:&str,args:Vec<u32>|{
            let id=ImportIdentity::new("user32",ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&id,registry.target_address(&id).unwrap(),&GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args},&mut crt,&mut io).unwrap()
        };
        let ProviderReturn::U32(hdc)=call("BeginPaint",vec![10,0x100]) else{panic!("paint context");};
        assert_ne!(hdc,0);
        assert_eq!(call("EndPaint",vec![20,0x100]),ProviderReturn::U32(0));
        assert_eq!(call("EndPaint",vec![10,0]),ProviderReturn::U32(0));
        assert_eq!(call("EndPaint",vec![10,0x100]),ProviderReturn::U32(1));
        assert_eq!(call("EndPaint",vec![10,0x100]),ProviderReturn::U32(0));
        assert!(!crt.paint_contexts.contains_key(&hdc));
        assert!(!crt.gdi_objects.contains_key(&hdc));
    }

    #[test]
    fn hidden_dialog_template_creates_controls_and_cleans_up(){
        let mut bytes=Vec::new();
        for v in [0x40000000u32,0]{bytes.extend(v.to_le_bytes());}
        for v in [1u16,0,0,80,40,0,0,0]{bytes.extend(v.to_le_bytes());}
        while bytes.len()%4!=0{bytes.push(0);}
        for v in [0x50010000u32,0]{bytes.extend(v.to_le_bytes());}
        for v in [4u16,8,12,16,101,0xffff,0x80,0,0]{bytes.extend(v.to_le_bytes());}
        let mut crt=CrtState::default();
        crt.window_proc.insert(10,0x401000);
        assert!(parse_hidden_dialog_template(&bytes[..bytes.len()-1]).is_none());
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x4000);
        let base=0x1000u32;
        io.write_u32(base+0x3c,0x80).unwrap();
        io.write_bytes(base+0x98,&0x10bu16.to_le_bytes()).unwrap();
        io.write_u32(base+0x98+112,0x200).unwrap();
        let root=base+0x200;
        for (offset,id,next) in [(0,5,0x80000020),(0x20,102,0x80000040),(0x40,0,0x60)]{
            io.write_bytes(root+offset+14,&1u16.to_le_bytes()).unwrap();
            io.write_u32(root+offset+16,id).unwrap();
            io.write_u32(root+offset+20,next).unwrap();
        }
        io.write_u32(root+0x60,0x300).unwrap();
        io.write_u32(root+0x64,bytes.len() as u32).unwrap();
        io.write_bytes(base+0x300,&bytes).unwrap();
        let id=ImportIdentity::new("user32",ImportSymbol::Name("CreateDialogParamA".into()));
        let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![base,102,10,0x401000,42]};
        let ProviderReturn::GuestCallSequence{calls,final_eax:Some(hwnd)}=
            registry.invoke_with_io(&id,registry.target_address(&id).unwrap(),&frame,&mut crt,&mut io).unwrap()
            else{panic!("hidden child dialog not created");};
        let control=hwnd+4;
        assert_eq!(calls.len(),1);
        assert_eq!(calls[0].arguments,vec![hwnd,0x110,control,42]);
        assert_eq!(crt.window_parent.get(&control),Some(&hwnd));
        assert_eq!(crt.window_id.get(&control),Some(&101));
        assert_eq!(crt.window_class[&control],"button");
        let mut call=|name:&str,args:Vec<u32>|{
            let id=ImportIdentity::new("user32",ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&id,registry.target_address(&id).unwrap(),&GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args},&mut crt,&mut io).unwrap()
        };
        assert_eq!(call("GetDlgItem",vec![hwnd,101]),ProviderReturn::U32(control));
        assert_eq!(call("IsWindowVisible",vec![control]),ProviderReturn::U32(0));
        assert_eq!(call("DestroyWindow",vec![hwnd]),ProviderReturn::U32(1));
        assert_eq!(call("GetDlgItem",vec![hwnd,101]),ProviderReturn::U32(0));
        assert!(!crt.window_proc.contains_key(&control));
        // Reuse the synthetic resource as a visible standard modal. Real
        // creation shares the owner-disable and EndDialog lifecycle.
        bytes[..4].copy_from_slice(&0x90c80000u32.to_le_bytes());
        io.write_bytes(base+0x300,&bytes).unwrap();
        crt.focused_window=10;crt.foreground_window=10;
        let init=begin_modal_dialog(&mut crt,&io,&frame.arguments).unwrap();
        let modal=init.arguments[0];
        assert_eq!(crt.window_enabled.get(&10),Some(&false));
        assert_eq!(crt.foreground_window,modal);
        assert!(begin_modal_dialog(&mut crt,&io,&frame.arguments).is_err());
        let owner_focus=crt.focused_window;
        let child=begin_modal_dialog(&mut crt,&io,&[base,102,modal,0x401000,43]).unwrap().arguments[0];
        assert_eq!(crt.modal_dialog.as_ref().unwrap().hwnd,child);
        assert_eq!(crt.window_enabled.get(&modal),Some(&false));
        assert_eq!(crt.window_enabled.get(&10),Some(&false));
        let end=ImportIdentity::new("user32",ImportSymbol::Name("EndDialog".into()));
        let target=registry.target_address(&end).unwrap();
        let nested_end=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![child,1]};
        assert_eq!(registry.invoke_with_io(&end,target,&nested_end,&mut crt,&mut io).unwrap(),ProviderReturn::U32(1));
        finish_modal_dialog(&mut crt);
        assert_eq!(crt.modal_dialog.as_ref().unwrap().hwnd,modal);
        assert_eq!(crt.window_enabled.get(&modal),Some(&true));
        assert_eq!(crt.window_enabled.get(&10),Some(&false));
        assert_eq!(crt.focused_window,owner_focus);
        assert_eq!(crt.foreground_window,modal);
        assert!(!crt.window_proc.contains_key(&child));
        let end_frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![modal,0xfffffffe]};
        assert_eq!(registry.invoke_with_io(&end,target,&end_frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(1));
        assert_eq!(crt.modal_dialog.as_ref().unwrap().result,Some(0xfffffffe));
        assert_eq!(registry.invoke_with_io(&end,target,&end_frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        finish_modal_dialog(&mut crt);
        assert_eq!(crt.window_enabled.get(&10),Some(&true));
        assert_eq!(crt.focused_window,10);
        assert_eq!(crt.foreground_window,10);
        assert!(!crt.window_proc.contains_key(&modal));
        assert!(!crt.window_proc.contains_key(&(modal+4)));
        assert!(crt.modal_dialog.is_none());
        // Unsupported nonnumeric edit controls must fail before any HWND is published.
        bytes[44..46].copy_from_slice(&0x81u16.to_le_bytes());
        io.write_bytes(base+0x300,&bytes).unwrap();
        let count=crt.window_proc.len();
        assert!(begin_modal_dialog(&mut crt,&io,&frame.arguments).is_err());
        assert_eq!(crt.window_proc.len(),count);
        bytes[24..28].copy_from_slice(&0x50812080u32.to_le_bytes());
        assert!(parse_dialog_template(&bytes,true).is_some());
        bytes[24..28].copy_from_slice(&0x50210002u32.to_le_bytes());
        bytes[44..46].copy_from_slice(&0x85u16.to_le_bytes());
        assert!(parse_dialog_template(&bytes,true).is_some());
        bytes[44..46].copy_from_slice(&0x80u16.to_le_bytes());
        bytes[24..28].copy_from_slice(&0x50010003u32.to_le_bytes());
        assert!(parse_dialog_template(&bytes,true).is_some());
    }
    #[test]
    fn codec_locale_and_dialog_controls_use_guest_state(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt=CrtState::default();
        crt.window_proc.insert(10,0x00401000);
        for (h,id) in [(20,100),(21,101),(22,102)]{
            crt.window_proc.insert(h,0x7ffe_0000);crt.window_parent.insert(h,10);
            crt.window_id.insert(h,id);crt.window_class.insert(h,if h==22{"edit".into()}else{"button".into()});
            crt.window_rect.insert(h,(0,0,10,10));
        }
        let mut io=DdrawTestIo::new(0x2000);
        let mut call=|dll:&str,name:&str,args:Vec<u32>,io:&mut DdrawTestIo|{
            let id=ImportIdentity::new(dll,ImportSymbol::Name(name.into()));
            let target=registry.target_address(&id).unwrap();
            registry.invoke_with_io(&id,target,&GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args},&mut crt,io).unwrap()
        };
        assert_eq!(call("kernel32","GetLocaleInfoW",vec![0,1,0,0],&mut io),ProviderReturn::U32(5));
        io.write_bytes(0x100,&[0xaa;16]).unwrap();
        assert_eq!(call("kernel32","GetLocaleInfoW",vec![0x409,0x2a,0x100,6],&mut io),ProviderReturn::U32(0));
        assert_eq!(io.read_u32(0x100).unwrap(),0xaaaaaaaa);
        assert_eq!(call("kernel32","GetLocaleInfoW",vec![0x409,0x2a,0x100,7],&mut io),ProviderReturn::U32(7));
        assert_eq!(io.read_bytes(0x100,14).unwrap(),b"M\0o\0n\0d\0a\0y\0\0\0");
        assert_eq!(call("kernel32","GetLocaleInfoA",vec![0x409,0x1004,0x200,5],&mut io),ProviderReturn::U32(5));
        assert_eq!(io.read_bytes(0x200,5).unwrap(),b"1252\0");
        assert_eq!(call("kernel32","GetLocaleInfoW",vec![0x409,0x20001004,0x200,2],&mut io),ProviderReturn::U32(2));
        assert_eq!(io.read_u32(0x200).unwrap(),1252);
        assert_eq!(call("user32","CheckRadioButton",vec![10,100,101,101],&mut io),ProviderReturn::U32(1));
        assert_eq!(call("user32","IsDlgButtonChecked",vec![10,101],&mut io),ProviderReturn::U32(1));
        assert_eq!(call("user32","CheckDlgButton",vec![10,100,2],&mut io),ProviderReturn::U32(1));
        assert_eq!(call("user32","SendMessageA",vec![20,0xf0,0,0],&mut io),ProviderReturn::U32(2));
        assert_eq!(call("user32","SetDlgItemInt",vec![10,102,(-42i32) as u32,1],&mut io),ProviderReturn::U32(1));
        assert_eq!(call("user32","GetDlgItemInt",vec![10,102,0x300,1],&mut io),ProviderReturn::U32((-42i32) as u32));
        assert_eq!(io.read_u32(0x300).unwrap(),1);
        assert_eq!(call("user32","GetDlgItemInt",vec![10,102,0x300,0],&mut io),ProviderReturn::U32(0));
        assert_eq!(io.read_u32(0x300).unwrap(),0);
        assert_eq!(parse_dialog_integer("2147483648",true),None);
        assert_eq!(parse_dialog_integer("4294967295",false),Some(u32::MAX));
        io.write_bytes(0x400,b"%d:%s\0").unwrap();io.write_bytes(0x440,b"ok\0").unwrap();
        io.write_u32(0x480,7).unwrap();io.write_u32(0x484,0x440).unwrap();
        assert_eq!(call("user32","wvsprintfA",vec![0x500,0x400,0x480],&mut io),ProviderReturn::U32(4));
        assert_eq!(io.read_bytes(0x500,5).unwrap(),b"7:ok\0");
    }

    #[test]
    fn codec_dialog_combo_and_edit_messages_keep_control_state(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt=CrtState::default();
        crt.window_proc.insert(10,0x401000);crt.hidden_dialogs.insert(10);
        for (h,class) in [(20,"combobox"),(21,"edit")]{
            crt.window_proc.insert(h,0x7ffe0254);crt.window_parent.insert(h,10);
            crt.window_class.insert(h,class.into());
        }
        crt.window_text.insert(21,"1234".into());
        let mut io=DdrawTestIo::new(0x2000);
        io.write_bytes(0x100,b"First\0Second\0").unwrap();
        let id=ImportIdentity::new("user32",ImportSymbol::Name("SendMessageA".into()));
        let target=registry.target_address(&id).unwrap();
        let mut call=|h,msg,w,l|registry.invoke_with_io(&id,target,&GuestCallFrame{
            return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![h,msg,w,l]},&mut crt,&mut io).unwrap();
        assert_eq!(call(20,0x147,0,0),ProviderReturn::U32(u32::MAX));
        assert_eq!(call(20,0x143,0,0x100),ProviderReturn::U32(0));
        assert_eq!(call(20,0x143,0,0x106),ProviderReturn::U32(1));
        assert_eq!(call(20,0x14e,1,0),ProviderReturn::U32(1));
        assert_eq!(call(20,0x147,0,0),ProviderReturn::U32(1));
        assert_eq!(call(20,0x146,0,0),ProviderReturn::U32(2));
        assert_eq!(call(21,0xb1,0,u32::MAX),ProviderReturn::U32(0));
        assert_eq!(crt.window_text[&20],"Second");
        assert_eq!(crt.window_edit_selection[&21],(0,4));
        assert!(modal_numeric_key(&mut crt,21,32));
        assert_eq!(crt.window_text[&21],"3");
        assert!(modal_numeric_key(&mut crt,21,39));
        assert_eq!(crt.window_text[&21],"30");
        assert!(modal_numeric_key(&mut crt,21,42));
        assert_eq!(crt.window_text[&21],"3");
        assert!(modal_combo_select(&mut crt,20,0));
        assert!(!modal_combo_select(&mut crt,20,9));
        assert_eq!(crt.window_text[&20],"First");
        destroy_window_state(&mut crt,20);
        assert!(!crt.window_combo_items.contains_key(&20));
        assert!(!crt.window_combo_selection.contains_key(&20));
    }

    #[test]
    fn codec_leaf_providers_use_guest_memory_and_coordinates(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_ole32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_winmm(&mut registry).unwrap();
        let mut crt=CrtState::default();
        crt.window_rect.insert(10,(100,200,300,400));
        crt.window_rect.insert(11,(20,30,60,90));
        let mut io=DdrawTestIo::new(0x2000);
        let mut call=|dll:&str,name:&str,args:Vec<u32>,io:&mut DdrawTestIo|{
            let identity=ImportIdentity::new(dll,ImportSymbol::Name(name.into()));
            let target=registry.target_address(&identity).unwrap();
            registry.invoke_with_io(&identity,target,&GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args},&mut crt,io).unwrap()
        };
        io.write_bytes(0x100,&[0x78,0x56,0x34,0x12,0xbc,0x9a,0xf0,0xde,1,2,3,4,5,6,7,8]).unwrap();
        io.write_bytes(0x200,&[0xaa;80]).unwrap();
        assert_eq!(call("ole32","StringFromGUID2",vec![0x100,0x200,38],&mut io),ProviderReturn::U32(0));
        assert_eq!(io.read_u32(0x200).unwrap(),0xaaaaaaaa);
        assert_eq!(call("ole32","StringFromGUID2",vec![0x100,0x200,39],&mut io),ProviderReturn::U32(39));
        let units:Vec<u16>=io.read_bytes(0x200,76).unwrap().chunks_exact(2).map(|p|u16::from_le_bytes([p[0],p[1]])).collect();
        assert_eq!(String::from_utf16(&units).unwrap(),"{12345678-9ABC-DEF0-0102-030405060708}");
        assert_eq!(io.read_bytes(0x24c,4).unwrap(),[0,0,0xaa,0xaa]);
        io.write_bytes(0x300,&[0;16]).unwrap();
        assert_eq!(call("user32","IsRectEmpty",vec![0x300],&mut io),ProviderReturn::U32(1));
        assert_eq!(call("user32","MapWindowPoints",vec![10,11,0x300,2],&mut io),ProviderReturn::U32(80|(170<<16)));
        assert_eq!(io.read_u32(0x300).unwrap(),80);assert_eq!(io.read_u32(0x304).unwrap(),170);
        assert_eq!(io.read_u32(0x308).unwrap(),80);
        assert_eq!(call("winmm","DefDriverProc",vec![0,0,1,0,0],&mut io),ProviderReturn::U32(1));
        assert_eq!(call("winmm","DefDriverProc",vec![0,0,3,0,0],&mut io),ProviderReturn::U32(0));
        let ProviderReturn::U32(p)=call("ole32","CoTaskMemAlloc",vec![32],&mut io)else{panic!("allocation")};
        assert!(io.allocation_size(p).is_ok());
        assert_eq!(call("ole32","CoTaskMemFree",vec![p],&mut io),ProviderReturn::Void);
        assert!(io.allocation_size(p).is_err());
        assert_eq!(call("kernel32","FreeResource",vec![77],&mut io),ProviderReturn::U32(0));
    }

    #[test]
    fn codec_get_system_info_returns_exact_win32_layout(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let id=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("GetSystemInfo".into()));
        let target=registry.target_address(&id).unwrap();
        let mut io=DdrawTestIo::new(0x1000);
        io.write_bytes(0x100,&[0xaa;40]).unwrap();
        let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![0x100]};
        assert_eq!(registry.invoke_with_io(&id,target,&frame,&mut CrtState::default(),&mut io).unwrap(),ProviderReturn::Void);
        let words:Vec<u32>=io.read_bytes(0x100,36).unwrap().chunks_exact(4).map(|c|u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(words,[0,4096,0x10000,0x7ffeffff,1,1,586,65536,6]);
        assert_eq!(io.read_u32(0x124).unwrap(),0xaaaaaaaa);
    }

    #[test]
    fn winmm_optional_audio_devices_fail_without_trapping_guest_startup() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_winmm(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("WINMM.dll", ImportSymbol::Name("mciSendCommandA".into()));
        let target = registry.target_address(&identity).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0, 0x0806, 0x0d, 0x100],
        };
        assert_eq!(
            registry
                .invoke(&identity, target, &frame, &mut CrtState::default())
                .unwrap(),
            ProviderReturn::U32(257)
        );
        let open=GuestCallFrame{arguments:vec![0,0x0803,0x2000,0x100],..frame};
        assert_eq!(registry.invoke(&identity,target,&open,&mut CrtState::default()).unwrap(),
            ProviderReturn::U32(MCIERR_DEVICE_NOT_INSTALLED));

        let error_string =
            ImportIdentity::new("WINMM.dll", ImportSymbol::Name("mciGetErrorStringA".into()));
        let error_target = registry.target_address(&error_string).unwrap();
        let mut io = DdrawTestIo::new(0x1000);
        let error_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![257, 0x200, 64],
        };
        assert_eq!(
            registry
                .invoke_with_io(
                    &error_string,
                    error_target,
                    &error_frame,
                    &mut CrtState::default(),
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            io.read_bytes(0x200, b"Invalid device ID.".len() + 1)
                .unwrap(),
            b"Invalid device ID.\0"
        );

        let num_devs = ImportIdentity::new("WINMM.dll", ImportSymbol::Name("auxGetNumDevs".into()));
        let num_target = registry.target_address(&num_devs).unwrap();
        let empty = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        assert_eq!(
            registry
                .invoke(&num_devs, num_target, &empty, &mut CrtState::default())
                .unwrap(),
            ProviderReturn::U32(0)
        );
    }

    #[test]
    fn initial_synthetic_messages_target_visible_top_level_menu_window() {
        let mut state = CrtState::default();
        let child = 0x1000;
        let frame = 0x2000;
        state.window_proc.insert(child, 0x0040_1000);
        state.window_style.insert(child, 0x4000_0000);
        state.window_parent.insert(child, frame);
        state.window_proc.insert(frame, 0x0040_2000);
        state.window_style.insert(frame, 0x00cf_0000);
        state.window_visible.insert(frame, true);
        state.window_menu.insert(frame, 0x7200_0001);

        assert_eq!(initial_message_window(&state), Some(frame));
    }

    #[test]
    fn startup_message_target_waits_for_top_level_instead_of_child_only() {
        let mut state = CrtState::default();
        let child = 0x1000;
        state.window_proc.insert(child, 0x0040_1000);
        state.window_style.insert(child, 0x4000_0000);
        state.window_parent.insert(child, 0x2000);

        assert_eq!(initial_message_window(&state), None);
        seed_synthetic_messages(&mut state);
        assert!(!state.synthetic_messages_sent);
        assert!(state.message_queue.is_empty());
    }

    #[test]
    fn startup_messages_are_not_consumed_before_any_window_exists() {
        let mut state = CrtState::default();
        seed_synthetic_messages(&mut state);
        assert!(!state.synthetic_messages_sent);
        assert!(state.message_queue.is_empty());

        let frame = 0x2000;
        state.window_proc.insert(frame, 0x0040_2000);
        state.window_style.insert(frame, 0x00cf_0000);
        state.window_visible.insert(frame, true);
        state.window_menu.insert(frame, 0x7200_0001);
        seed_synthetic_messages(&mut state);

        assert!(state.synthetic_messages_sent);
        assert_eq!(
            state.message_queue.front().map(|message| message.message),
            Some(0x0018)
        );
    }
