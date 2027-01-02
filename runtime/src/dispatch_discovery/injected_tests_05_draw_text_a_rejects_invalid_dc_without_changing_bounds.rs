
    #[test]
    fn draw_text_a_rejects_invalid_dc_without_changing_bounds() {
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x2000);
        let rect = 0x100;
        let original = [0xa5; 16];
        io.write_bytes(rect, &original).unwrap();
        for flags in [0, 0x400] {
            assert_eq!(
                gdi_draw_text(&mut io, &mut crt, 0, b"Test", (0, 0, 20, 20), rect, flags).unwrap(),
                0
            );
            assert_eq!(io.read_bytes(rect, 16).unwrap(), original);
        }
    }

    #[test]
    fn draw_text_a_wordbreak_layout_and_explicit_lines() {
        let layout = |bytes: &[u8], flags| gdi_layout_text(bytes, flags, 5, |_| 1);
        let lines = layout(b"one two\r\n\rthree\nfour", 0x10);
        let texts: Vec<&[u8]> = lines.iter().map(|l| l.bytes.as_slice()).collect();
        assert_eq!(texts, vec![&b"one"[..],&b"two"[..],&b""[..],&b"three"[..],&b"four"[..]]);
        assert_eq!(lines.iter().map(|l| l.width).collect::<Vec<_>>(),vec![3,3,0,5,4]);
        assert_eq!(layout(b"one two",0x30)[0].bytes,b"one two");
        assert_eq!(layout(b"one two",0)[0].width,7);
        let long = layout(b"abcdef g",0x10);
        assert_eq!(long[0].width,6); // overlong word remains intact
        assert_eq!(long[1].bytes,b"g");
        assert_eq!(layout(b"\r\n",0x10).len(),2);
        assert!(layout(b"",0x10).is_empty());
        assert_eq!(gdi_layout_height(3, 10, 2, 0),30);
        assert_eq!(gdi_layout_height(3, 10, 2, 0x200),36);
        assert_eq!(gdi_layout_height(0, 10, 2, 0),0);
    }

    #[test]
    fn draw_text_a_accelerators_measure_wrap_and_render_consistently() {
        let lines=gdi_layout_text(b"&One && &Two",0x10,5,|_|1);
        assert_eq!(lines.iter().map(|l|l.bytes.as_slice()).collect::<Vec<_>>(),vec![&b"One &"[..],&b"Two"[..]]);
        assert_eq!(lines[0].prefixes,vec![0]);
        assert_eq!(lines[1].prefixes,vec![0]);
        let literal=gdi_layout_text(b"&A && B",0x800,100,|_|1);
        assert_eq!(literal[0].bytes,b"&A && B");
        assert!(literal[0].prefixes.is_empty());
        let hidden=gdi_layout_text(b"&A && B",0x0010_0000,100,|_|1);
        assert_eq!(hidden[0].bytes,b"A & B");
        assert!(hidden[0].prefixes.is_empty());

        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x4000);
        let hdc=0x7400;
        let bitmap=0x7410;
        let pixels=0x1000;
        crt.gdi_objects.insert(bitmap,GdiObject::Bitmap(GdiBitmap{width:32,height:20,bpp:32,pixels}));
        crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc{
            bitmap,hwnd:0,is_window_dc:false,font:0,text_color:0x0000_ff00,
            bk_color:0,bk_mode:1,
        }));
        let rect=(1,1,31,19);
        assert_eq!(gdi_draw_text(&mut io, &mut crt,hdc,b"&A",rect,0x180,0x400).unwrap(),16);
        assert_eq!(io.read_u32(0x188).unwrap(),9);
        assert_eq!(gdi_draw_text(&mut io, &mut crt,hdc,b"&A",rect,0x180,0xc00).unwrap(),16);
        assert_eq!(io.read_u32(0x188).unwrap(),17);
        let initial=vec![0;32*20*4];
        let point=pixels+(16*32+8)*4;
        io.write_bytes(pixels,&initial).unwrap();
        gdi_draw_text(&mut io, &mut crt,hdc,b"&A",rect,0x180,0).unwrap();
        assert_eq!(io.read_bytes(point,4).unwrap(),[0,255,0,255]);
        io.write_bytes(pixels,&initial).unwrap();
        gdi_draw_text(&mut io, &mut crt,hdc,b"&A",rect,0x180,0x0010_0000).unwrap();
        assert_eq!(io.read_bytes(point,4).unwrap(),[0,0,0,0]);
    }

    #[test]
    fn draw_text_a_wordbreak_calcrect_and_two_pass_clip() {
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x4000);
        let hdc = 0x7400;
        let bitmap = 0x7410;
        let pixels = 0x1000;
        crt.gdi_objects.insert(bitmap,GdiObject::Bitmap(GdiBitmap {width:40,height:48,bpp:32,pixels}));
        crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc {
            bitmap, hwnd:0, is_window_dc:false, font:0, text_color:0x0000_ff00,
            bk_color:0x00ff_ffff, bk_mode:1,
        }));
        let key = [9,8,7,255];
        let initial = key.repeat(40*48);
        io.write_bytes(pixels,&initial).unwrap();
        let text = b"AA BB";
        let rect = (1,1,21,33);
        assert_eq!(gdi_draw_text(&mut io, &mut crt,hdc,text,rect,0x180,0x410).unwrap(),32);
        assert_eq!(io.read_u32(0x188).unwrap(),17);
        assert_eq!(io.read_u32(0x18c).unwrap(),33);
        assert_eq!(io.read_bytes(pixels,initial.len()).unwrap(),initial);
        assert_eq!(gdi_draw_text(&mut io, &mut crt,hdc,text,rect,0x180,0x10).unwrap(),32);
        if let Some(GdiObject::Dc(dc))=crt.gdi_objects.get_mut(&hdc) { dc.text_color=0x0000_00ff; }
        assert_eq!(gdi_draw_text(&mut io, &mut crt,hdc,text,(2,2,22,34),0x180,0x10).unwrap(),32);
        let output = io.read_bytes(pixels,initial.len()).unwrap();
        for (from,to) in [(1,17),(17,34)] {
            let rows = &output[from*40*4..to*40*4];
            assert!(rows.chunks_exact(4).any(|p| p==[0,255,0,255]));
            assert!(rows.chunks_exact(4).any(|p| p==[0,0,255,255]));
        }
        for y in 0..48 { for x in 0..40 {
            if x<1 || x>=22 || y<1 || y>=34 {
                assert_eq!(&output[(y*40+x)*4..(y*40+x+1)*4],&key);
            }
        }}
        assert!(output.chunks_exact(4).all(|p| p==key || p==[0,255,0,255] || p==[0,0,255,255]));
    }

    #[test]
    fn hud_ansi_trace_keeps_control_and_high_bytes_and_consumed_arguments() {
        assert_eq!(hud_ansi_preview(b"A\x01\x80\n"),r"A\x01\x80\n");
        let mut io = DdrawTestIo::new(0x2000);
        io.write_u32(0x100, 17).unwrap();
        io.write_u32(0x104, 0x200).unwrap();
        io.write_bytes(0x200, b"test\x80\0").unwrap();
        let mut args = Vec::new();
        let result = format_guest_string(&io,0x100,0,"%d %s %%",Some(&mut args)).unwrap();
        assert_eq!(result, "17 test\u{fffd} %"); // old formatting semantics retained
        assert_eq!(args,vec![(0,17,None),(1,0x200,Some(r"test\x80".into()))]);
        assert_eq!(format_guest_string(&io,0x100,0,"%d %s %%",None).unwrap(),result);
    }

    #[test]
    fn draw_text_a_calcrect_updates_bounds_without_drawing() {
        let mut crt = CrtState::default();
        let hdc = 0x7500;
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0,
                is_window_dc: true,
                font: 0,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x100, &[0, 0, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let height =
            gdi_draw_text(&mut io, &mut crt, hdc, b"HI", (0, 0, 40, 20), 0x100, 0x400).unwrap();
        assert_eq!(height, 16);
        assert_eq!(
            io.read_bytes(0x100, 16).unwrap(),
            [0, 0, 0, 0, 0, 0, 0, 0, 13, 0, 0, 0, 16, 0, 0, 0]
        );
    }

    #[test]
    fn retail_text_font_scale_keeps_measurement_and_font_copy_consistent() {
        let mut crt=CrtState::default();
        crt.retail_ui_scale=200;
        let mut io=DdrawTestIo::new(0x2000);
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let invoke=|registry:&GuestCallRegistry,crt:&mut CrtState,io:&mut DdrawTestIo,name:&str,caller:u32,arguments:Vec<u32>| {
            let identity=ImportIdentity::new("GDI32.dll",ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&identity,registry.target_address(&identity).unwrap(),
                &GuestCallFrame{return_address:caller,ecx:0,argument_base:0,arguments},crt,io).unwrap()
        };
        let args=vec![(-12i32) as u32,6,0,0,400,0,0,0,2,0,0,0,0,0];
        let ProviderReturn::U32(font)=invoke(&registry,&mut crt,&mut io,"CreateFontA",0x004b_abf9,args.clone()) else {panic!("font handle");};
        let GdiObject::Font(f)=&crt.gdi_objects[&font] else {panic!("font object");};
        assert_eq!((f.height,f.width),(-24,12));
        let unrelated=invoke(&registry,&mut crt,&mut io,"CreateFontA",0x123456,args);
        let ProviderReturn::U32(unrelated)=unrelated else {panic!("font handle");};
        let GdiObject::Font(f)=&crt.gdi_objects[&unrelated] else {panic!("font object");};
        assert_eq!((f.height,f.width),(-12,6));
        assert_eq!(invoke(&registry,&mut crt,&mut io,"GetObjectA",0x004b_a8b8,vec![font,60,0x100]),ProviderReturn::U32(60));
        let ProviderReturn::U32(copy)=invoke(&registry,&mut crt,&mut io,"CreateFontIndirectA",0x004b_a8c7,vec![0x100]) else {panic!("font copy");};
        assert_eq!(crt.gdi_objects[&font],crt.gdi_objects[&copy]);
        let dc=0x7500;
        crt.gdi_objects.insert(dc,GdiObject::Dc(GdiDc {bitmap:0,hwnd:0,is_window_dc:true,font:copy,
            text_color:0,bk_color:0xffffff,bk_mode:2}));
        io.write_bytes(0x200,b"AB").unwrap();
        assert_eq!(invoke(&registry,&mut crt,&mut io,"GetTextExtentPoint32A",0x004b_b31c,vec![dc,0x200,2,0x220]),ProviderReturn::U32(1));
        assert_eq!(io.read_u32(0x220).unwrap(),24);
        assert_eq!(io.read_u32(0x224).unwrap(),24);
        assert_eq!(gdi_draw_text(&mut io, &mut crt,dc,b"AB",(0,0,100,100),0x240,0x400).unwrap(),24);
        assert_eq!(io.read_u32(0x248).unwrap(),24);
        assert_eq!(io.read_u32(0x24c).unwrap(),24);
        assert_eq!(retail_text_font_dimensions(0x004b_abf9,false,100,-12,0),(-12,0));
        assert_eq!(retail_text_font_dimensions(0x004b_abf9,false,150,-11,0),(-17,0));
        assert_eq!(retail_text_font_dimensions(0x004b_abf9,false,300,-100,0),(-100,0));
        assert!(retail_text_sprite_origin(Some(0x004b_b4fe)));
        assert!(retail_text_sprite_origin(Some(0x004b_b527)));
        assert!(!retail_text_sprite_origin(None));
        for origin in [0x004b_3fe5,0x004b_4023,0x004c_7f9b,0x004b_b4fe,0x004b_b527] {
            assert!(retail_measured_sprite_origin(Some(origin)));
        }
        assert!(!retail_measured_sprite_origin(None));
    }

    #[test]
    fn explicit_text_wordwrap_and_font_scale_together_at_verified_binders(){
        let mut crt=CrtState::default();
        crt.retail_ui_scale=150;
        crt.ddraw.display_width=1920;
        crt.ddraw.display_height=1080;
        let mut io=DdrawTestIo::new(0x2000);
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let identity=ImportIdentity::new("GDI32.dll",ImportSymbol::Name("CreateFontA".into()));
        let frame=GuestCallFrame{return_address:0x004b_abf9,ecx:0,argument_base:0x100,
            arguments:vec![(-12i32) as u32,6,0,0,400,0,0,0,2,0,0,0,0,0]};
        let object=0x400;
        io.write_u32(0x100+56,object).unwrap();
        io.write_u32(0x100+60,0x004b_a20e).unwrap();
        io.write_u32(0x100+140,0x0040_3ae5).unwrap();
        io.write_u32(0x100+148,object).unwrap();
        io.write_u32(object,0x004d_3a88).unwrap();
        io.write_u32(object+0x14,200).unwrap();
        io.write_u32(object+0x18,300).unwrap();
        io.write_u32(object+0x278,1).unwrap();
        let reset=|io:&mut DdrawTestIo,w:u32,h:u32|{
            for (i,v) in [0,0,w,h].into_iter().enumerate(){
                io.write_u32(0x100+108+i as u32*4,v).unwrap();
                io.write_u32(object+0x27c+i as u32*4,v).unwrap();
            }
        };
        let create=|crt:&mut CrtState,io:&mut DdrawTestIo|{
            let ProviderReturn::U32(handle)=registry.invoke_with_io(
                &identity,registry.target_address(&identity).unwrap(),&frame,crt,io
            ).unwrap() else{panic!("font handle");};
            let GdiObject::Font(font)=&crt.gdi_objects[&handle] else{panic!("font object");};
            (font.height,font.width)
        };
        reset(&mut io,401,201);
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        assert_eq!(io.read_u32(object+0x288).unwrap(),302);
        assert_eq!((io.read_u32(object+0x14).unwrap(),io.read_u32(object+0x18).unwrap()),(200,300));
        // Same stack cannot multiply an already modified rectangle again.
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        // Insufficient room for the paired text expansion: retain both
        // the original extent and original font, never clip a larger font.
        reset(&mut io,1200,201);
        assert_eq!(create(&mut crt,&mut io),(-12,6));
        assert_eq!(io.read_u32(object+0x284).unwrap(),1200);
        reset(&mut io,401,201);
        crt.retail_ui_scale=100;
        assert_eq!(create(&mut crt,&mut io),(-12,6));
        assert_eq!(io.read_u32(object+0x284).unwrap(),401);
        // Signal Lost uses the separate TRANSMISSION_HALTED text object
        // but reaches the same verified binder and wrap/font sequence.
        crt.retail_ui_scale=150;
        io.write_u32(0x100+140,0x0040_3b21).unwrap();
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        reset(&mut io,401,201);
        // Non-briefing menu text uses the same explicitly verified binder.
        io.write_u32(0x100+140,0x0040_a874).unwrap();
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        reset(&mut io,1200,201);
        assert_eq!(create(&mut crt,&mut io),(-12,6));
        assert_eq!(io.read_u32(object+0x284).unwrap(),1200);
        reset(&mut io,401,201);
        // Unknown binders remain governed by the existing font policy.
        io.write_u32(0x100+140,0x0040_3b0e).unwrap();
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),401);
    }

    #[test]
    fn signal_lost_message_provider_respects_resource_size_and_missing_entries(){
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x4000);
        let base=0x1000u32;
        // Synthetic PE32 message resource: type 11, name 1, language 0,
        // two entries including retail briefing ID 0x110.
        io.write_u32(base+0x3c,0x80).unwrap();
        io.write_bytes(base+0x98,&0x10bu16.to_le_bytes()).unwrap();
        io.write_u32(base+0x98+112,0x200).unwrap();
        let root=base+0x200;
        for (offset,id,next) in [(0,11,0x80000020),(0x20,1,0x80000040),(0x40,0,0x60)]{
            io.write_bytes(root+offset+14,&1u16.to_le_bytes()).unwrap();
            io.write_u32(root+offset+16,id).unwrap();
            io.write_u32(root+offset+20,next).unwrap();
        }
        io.write_u32(root+0x60,0x300).unwrap();
        let data=base+0x300;
        let mut resource=Vec::new();
        for word in [1u32,0x10f,0x110,16]{resource.extend_from_slice(&word.to_le_bytes());}
        for msg in [&b"Previous\0"[..],&b"Synthetic status\r\n\0"[..]]{
            resource.extend_from_slice(&((4+msg.len()) as u16).to_le_bytes());
            resource.extend_from_slice(&0u16.to_le_bytes());
            resource.extend_from_slice(msg);
        }
        io.write_u32(root+0x64,resource.len() as u32).unwrap();
        io.write_bytes(data,&resource).unwrap();
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity=ImportIdentity::new("KERNEL32.dll",ImportSymbol::Name("FormatMessageA".into()));
        let target=registry.target_address(&identity).unwrap();
        let mut frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,
            arguments:vec![0x900,base,0x110,0,0x80,256,0]};
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(18));
        let p=io.read_u32(0x80).unwrap();
        assert_eq!(io.read_bytes(p,19).unwrap(),b"Synthetic status\r\n\0");
        io.free(p).unwrap();
        // A fixed-size output must fail without publishing a truncated
        // message; a correctly sized buffer includes the terminator.
        frame.arguments[0]=0x800;
        frame.arguments[5]=18;
        io.write_bytes(0x80,&[0xa5;19]).unwrap();
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(crt.last_error,122);
        assert_eq!(io.read_bytes(0x80,19).unwrap(),vec![0xa5;19]);
        frame.arguments[5]=19;
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(18));
        assert_eq!(io.read_bytes(0x80,19).unwrap(),b"Synthetic status\r\n\0");
        frame.arguments[0]=0x900;
        frame.arguments[5]=256;

        io.write_u32(0x80,0x12345678).unwrap();
        frame.arguments[2]=0x111;
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(crt.last_error,317);
        frame.arguments[2]=0x110;
        io.write_u32(root+0x64,resource.len() as u32-1).unwrap();
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(crt.last_error,13);
        assert_eq!(io.read_u32(0x80).unwrap(),0x12345678);
        assert!(io.allocations.is_empty());
        // A malformed preceding entry must never be skipped.
        io.write_u32(root+0x64,resource.len() as u32).unwrap();
        io.write_bytes(data+16,&2u16.to_le_bytes()).unwrap();
        assert!(read_message_table_entry(&io,data,resource.len() as u32,0x110).is_err());
    }

    #[test]
    fn format_message_allocated_buffer_honors_retail_minimum_and_terminator(){
        let mut io=DdrawTestIo::new(0x1000);
        let message=b"Synthetic briefing status";
        publish_format_message_buffer(&mut io,0x100,256,message).unwrap();
        let p=io.read_u32(0x100).unwrap();
        assert!(io.allocation_size(p).unwrap()>=256);
        let actual=io.read_bytes(p,message.len()+1).unwrap();
        assert_eq!(&actual[..message.len()],message);
        assert_eq!(actual[message.len()],0);
        io.free(p).unwrap();
        let before=io.allocations.len();
        assert!(publish_format_message_buffer(&mut io,0,256,message).is_err());
        assert_eq!(io.allocations.len(),before);
    }

    #[test]
    fn weapon_font_follows_committed_panel_geometry() {
        let mut crt = CrtState::default();
        crt.retail_ui_scale = 200;
        let mut io = DdrawTestIo::new(0x2000);
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let identity = ImportIdentity::new("GDI32.dll", ImportSymbol::Name("CreateFontA".into()));
        let frame = GuestCallFrame {
            return_address: 0x004b_abf9, ecx: 0, argument_base: 0x100,
            arguments: vec![(-12i32) as u32, 6, 0, 0, 400, 0, 0, 0, 2, 0, 0, 0, 0, 0],
        };
        io.write_u32(0x138, 0x400).unwrap();
        io.write_u32(0x13c, 0x0041_3fbd).unwrap();
        io.write_u32(0x4e0, 0x004d_3a88).unwrap();
        io.write_u32(0x504, 100).unwrap();
        let create = |crt: &mut CrtState, io: &mut DdrawTestIo| {
            let ProviderReturn::U32(handle) = registry.invoke_with_io(
                &identity, registry.target_address(&identity).unwrap(), &frame, crt, io
            ).unwrap() else { panic!("font handle"); };
            let GdiObject::Font(font) = &crt.gdi_objects[&handle] else { panic!("font object"); };
            (font.height, font.width)
        };
        // OOM/original layout: the count must still fit the original panel.
        io.write_u32(0x50c, 112).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        // Successful atomic resize.
        io.write_u32(0x50c, 124).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-24, 12));
        // Invalid or partially published object does not opt into scaling.
        io.write_u32(0x4e0, 0).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        io.write_u32(0x4e0, 0x004d_3a88).unwrap();
        io.write_u32(0x50c, 116).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        // The early shield constructor must stay at its original scale
        // until the parent image transaction succeeds.
        io.write_u32(0x13c, 0x0040_f642).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        // Other callers of the same general text-object constructor still scale.
        io.write_u32(0x13c, 0x123456).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-24, 12));
        crt.retail_ui_scale = 100;
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
    }

    #[test]
    fn gdi_text_extent_uses_same_advance_widths_as_text_rasterizer() {
        let nominal_width = 8;
        assert_eq!(gdi_measure_text(b"Il i", nominal_width), 19);
        assert_eq!(gdi_measure_text(b"AAAA", nominal_width), 32);
        assert_eq!(gdi_measure_text(b"", nominal_width), 0);
        assert_eq!(gdi_measure_text(b"AAAA", i32::MAX), i32::MAX);
    }

    #[test]
    fn gdi_delete_object_rejects_selected_bitmap_then_frees_it() {
        let mut crt = CrtState::default();
        let bitmap_handle = 0x7600;
        let dc_handle = 0x7610;
        let mut io = DdrawTestIo::new(0x1000);
        let pixels = io.allocate(64).unwrap();
        crt.gdi_objects.insert(
            bitmap_handle,
            GdiObject::Bitmap(GdiBitmap {
                width: 4,
                height: 4,
                bpp: 32,
                pixels,
            }),
        );
        crt.gdi_objects.insert(
            dc_handle,
            GdiObject::Dc(GdiDc {
                bitmap: bitmap_handle,
                hwnd: 0,
                is_window_dc: false,
                font: 0,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );

        assert!(!gdi_delete_object(&mut io, &mut crt, bitmap_handle).unwrap());
        assert!(crt.gdi_objects.contains_key(&bitmap_handle));
        assert!(io.allocations.contains_key(&pixels));

        if let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get_mut(&dc_handle) {
            dc.bitmap = 0;
        }
        assert!(gdi_delete_object(&mut io, &mut crt, bitmap_handle).unwrap());
        assert!(!crt.gdi_objects.contains_key(&bitmap_handle));
        assert!(!io.allocations.contains_key(&pixels));
    }

    #[test]
    fn gdi_delete_dc_only_removes_compatible_memory_dcs() {
        let mut crt = CrtState::default();
        let memory_dc = 0x7700;
        let window_dc = 0x7710;
        for (handle, is_window_dc) in [(memory_dc, false), (window_dc, true)] {
            crt.gdi_objects.insert(
                handle,
                GdiObject::Dc(GdiDc {
                    bitmap: 0,
                    hwnd: if is_window_dc { 0x1234 } else { 0 },
                    is_window_dc,
                    font: 0,
                    text_color: 0,
                    bk_color: 0x00ff_ffff,
                    bk_mode: 2,
                }),
            );
        }

        assert!(gdi_delete_dc(&mut crt, memory_dc));
        assert!(!crt.gdi_objects.contains_key(&memory_dc));
        assert!(!gdi_delete_dc(&mut crt, window_dc));
        assert!(crt.gdi_objects.contains_key(&window_dc));
    }
