
    #[test]
    fn directdraw_surface_status_reports_lost_and_busy_states() {
        let mut crt = CrtState::default();
        let surface_handle = 0x7200;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 1,
                height: 1,
                pitch: 2,
                bpp: 16,
                pixel_format: ddraw_default_pixel_format(16),
                caps: 0,
                caps2: 0,
                pixels: 0x1000,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: false,
                dc_count: 0,
            },
        );
        assert_eq!(ddraw_surface_ready_status(&crt, surface_handle), DD_OK);
        crt.ddraw.surfaces.get_mut(&surface_handle).unwrap().locked = true;
        assert_eq!(
            ddraw_surface_ready_status(&crt, surface_handle),
            DDERR_SURFACEBUSY
        );
        let surface = crt.ddraw.surfaces.get_mut(&surface_handle).unwrap();
        surface.locked = false;
        surface.lost = true;
        assert_eq!(
            ddraw_surface_ready_status(&crt, surface_handle),
            DDERR_SURFACELOST
        );
        assert_eq!(
            ddraw_surface_ready_status(&crt, 0xdead),
            DDERR_INVALIDOBJECT
        );
    }

    #[test]
    fn gdi_blit_to_window_surface_uses_actual_argb1555_masks() {
        let mut crt = CrtState::default();
        let dest_hdc = 0x7100;
        let src_hdc = 0x7110;
        let src_bitmap = 0x7120;
        let surface_handle = 0x7130;
        let format = DdrawPixelFormat {
            flags: 0x40,
            bit_count: 16,
            red_mask: 0x7c00,
            green_mask: 0x03e0,
            blue_mask: 0x001f,
            alpha_mask: 0x8000,
        };
        crt.ddraw.primary = surface_handle;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 1,
                height: 1,
                pitch: 2,
                bpp: 16,
                pixel_format: format,
                caps: 0,
                caps2: 0,
                pixels: 0x1100,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: true,
                dc_count: 0,
            },
        );
        crt.gdi_objects.insert(
            dest_hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0x1234,
                is_window_dc: true,
                font: 0,
                text_color: 0,
                bk_color: 0,
                bk_mode: 2,
            }),
        );
        crt.gdi_objects.insert(
            src_bitmap,
            GdiObject::Bitmap(GdiBitmap {
                width: 1,
                height: 1,
                bpp: 32,
                pixels: 0x1000,
            }),
        );
        crt.gdi_objects.insert(
            src_hdc,
            GdiObject::Dc(GdiDc {
                bitmap: src_bitmap,
                hwnd: 0,
                is_window_dc: false,
                font: 0,
                text_color: 0,
                bk_color: 0,
                bk_mode: 2,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &[0, 0, 255, 255]).unwrap();
        io.write_bytes(0x1100, &[0, 0]).unwrap();

        gdi_blit(&mut io, &mut crt, dest_hdc, 0, 0, 1, 1, src_hdc, 0, 0, 1, 1).unwrap();
        assert_eq!(io.read_bytes(0x1100, 2).unwrap(), (0xfc00u16).to_le_bytes());

        // Exercise a clipped, pitched destination and nonstandard RGB byte order
        // in both wide formats, keeping unused bits and outside pixels intact.
        for (bpp, masks, expected) in [
            (24, [0x0000ff, 0x00ff00, 0xff0000, 0], vec![255, 0, 0]),
            (32, [0x000000ff, 0x0000ff00, 0x00ff0000, 0], vec![255, 0, 0, 0x5a]),
            (16, [0x7c00, 0x03e0, 0x001f, 0], vec![0x00, 0xfc]),
        ] {
            let bytes = (bpp / 8) as usize;
            let surface = crt.ddraw.surfaces.get_mut(&surface_handle).unwrap();
            surface.width = 2;
            surface.height = 2;
            surface.pitch = 12;
            surface.bpp = bpp;
            surface.pixel_format = DdrawPixelFormat {
                bit_count: bpp, red_mask: masks[0], green_mask: masks[1],
                blue_mask: masks[2], alpha_mask: masks[3], flags: 0x40,
            };
            let mut original = vec![0x5a; 24];
            if bpp == 16 { original[12+bytes+1] |= 0x80; }
            io.write_bytes(0x1100, &original).unwrap();
            gdi_blit(&mut io, &mut crt, dest_hdc, 1, 1, 2, 1, src_hdc, 0, 0, 1, 1).unwrap();
            let mut wanted = original;
            wanted[12+bytes..12+2*bytes].copy_from_slice(&expected);
            assert_eq!(io.read_bytes(0x1100, 24).unwrap(), wanted);
        }
        // Reject overlap in a wide format before touching the destination.
        let surface = crt.ddraw.surfaces.get_mut(&surface_handle).unwrap();
        surface.bpp = 32;
        surface.pixel_format = DdrawPixelFormat {
            flags: 0x40, bit_count: 32, red_mask: 0xff, green_mask: 0xff,
            blue_mask: 0xff0000, alpha_mask: 0,
        };
        let before = io.read_bytes(0x1100, 24).unwrap();
        assert!(gdi_blit(&mut io, &mut crt, dest_hdc, 0, 0, 2, 2, src_hdc, 0, 0, 1, 1).is_err());
        assert_eq!(io.read_bytes(0x1100, 24).unwrap(), before);
    }

    #[cfg(feature = "system-fonts")]
    #[test]
    fn system_font_gdi_raster_preserves_key_and_clip() {
        let font = crate::system_font::cached(&crate::system_font::Request {
            family:"Arial".into(), height:-10, width:6, weight:600, italic:false, charset:0,
        }).expect("local sans-serif font required");
        let key = [0,0,0,255];
        let ink = [0,255,0,255];
        let mut frame = key.repeat(40*20);
        gdi_raster_system_line(&mut frame,40,(2,1,38,19),2,1,b"Rounds",&font,ink,None);
        assert!(frame.chunks_exact(4).any(|p| p==ink));
        assert!(frame.chunks_exact(4).all(|p| p==key || p==ink));
        for y in 0..20 {
            for x in 0..40 {
                if x<2 || x>=38 || y<1 || y>=19 {
                    assert_eq!(&frame[(y*40+x)*4..(y*40+x+1)*4], &key);
                }
            }
        }
    }

    #[test]
    fn draw_text_a_rasterizes_glyphs_into_selected_bitmap() {
        let mut crt = CrtState::default();
        let hdc = 0x7400;
        let bitmap = 0x7410;
        let font = 0x7420;
        crt.gdi_objects.insert(
            bitmap,
            GdiObject::Bitmap(GdiBitmap {
                width: 16,
                height: 10,
                bpp: 32,
                pixels: 0x1000,
            }),
        );
        crt.gdi_objects.insert(
            font,
            GdiObject::Font(GdiFont {
                height: 10,
                width: 0,
                weight: 400,
                italic: false,
                charset: 0,
                facename: "Arial".into(),
            }),
        );
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap,
                hwnd: 0,
                is_window_dc: false,
                font,
                text_color: 0x0000_00ff,
                bk_color: 0x00ff_ffff,
                bk_mode: 1,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &vec![0; 16 * 10 * 4]).unwrap();

        let height = gdi_draw_text(&mut io, &mut crt, hdc, b"A", (0, 0, 8, 8), 0x180, 0).unwrap();
        assert_eq!(height, 10);
        // The top row of the A has lit center columns; COLORREF red is BGRA [0,0,255,255].
        assert_eq!(io.read_bytes(0x1000 + 1 * 4, 4).unwrap(), [0, 0, 255, 255]);
        assert_eq!(io.read_bytes(0x1000, 4).unwrap(), [0, 0, 0, 0]);
        // The next scanline starts at the same x and draws the left stroke.
        assert_eq!(io.read_bytes(0x1000 + 16 * 4, 4).unwrap(), [0, 0, 255, 255]);
        if let Some(GdiObject::Font(f))=crt.gdi_objects.get_mut(&font) {
            f.width=6; f.weight=700;
        }
        io.write_bytes(0x1000,&vec![0;16*10*4]).unwrap();
        gdi_draw_text(&mut io, &mut crt,hdc,b"HH",(0,0,16,10),0x180,0).unwrap();
        // The horizontal bar may be solid but the measured bearing separates letters.
        let row=io.read_bytes(0x1000+5*16*4,16*4).unwrap();
        assert_eq!(&row[5*4..6*4],&[0,0,0,0]);
        assert_eq!(&row[11*4..12*4],&[0,0,0,0]);
    }

    #[test]
    fn draw_text_a_rasterizes_window_dc_into_primary_rgb565_surface() {
        let mut crt = CrtState::default();
        let surface_handle = 0x7000;
        let hdc = 0x7010;
        let pixel_format = ddraw_default_pixel_format(16);
        crt.ddraw.primary = surface_handle;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 8,
                height: 8,
                pitch: 16,
                bpp: 16,
                pixel_format,
                caps: 0,
                caps2: 0,
                pixels: 0x1000,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: true,
                dc_count: 0,
            },
        );
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0x1234,
                is_window_dc: true,
                font: 0,
                text_color: 0x0000_00ff,
                bk_color: 0x00ff_ffff,
                bk_mode: 1,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &vec![0; 8 * 8 * 2]).unwrap();

        assert_eq!(
            gdi_draw_text(&mut io, &mut crt, hdc, b"A", (0, 0, 8, 8), 0x180, 0).unwrap(),
            16
        );
        let output = io.read_bytes(0x1000, 8 * 8 * 2).unwrap();
        assert!(output.chunks_exact(2).any(|pixel| {
            let value = u16::from_le_bytes([pixel[0], pixel[1]]);
            value & pixel_format.red_mask as u16 == pixel_format.red_mask as u16
        }));
    }

    #[test]
    fn system_font_ink_above_cell_survives_bottom_clip(){
        let f=crate::system_font::Font::test_overhang_font();
        assert_eq!(f.upper_overhang(),2);
        assert!(gdi_line_can_reach_clip(4,4,f.upper_overhang()));
        assert!(gdi_line_can_reach_clip(5,4,f.upper_overhang()));
        assert!(!gdi_line_can_reach_clip(6,4,f.upper_overhang()));
        assert!(!gdi_line_can_reach_clip(4,4,0));
        let mut pixels=vec![0u8;4*4*4];
        let color=[10,20,30,255];
        gdi_raster_system_line(&mut pixels,4,(0,0,4,4),1,4,b"A",&f,color,None);
        for y in 0..4 {for x in 0..4{
            let at=(y*4+x)*4;
            assert_eq!(&pixels[at..at+4],if x==1&&y>=2{&color}else{&[0;4]});
        }}
    }

    #[test]
    fn draw_text_window_region_matches_bitmap_and_preserves_packed_padding() {
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x8000);
        let (width,height,pitch)=(31u32,24u32,132u32);
        let address=0x1000;
        let bitmap_address=0x3000;
        let hdc=0x7010;
        let surface_handle=0x7000;
        let bitmap=0x7020;
        let mem_dc=0x7030;
        crt.ddraw.primary=surface_handle;
        crt.ddraw.surfaces.insert(surface_handle,DdrawSurface {
            width,height,pitch,bpp:32,pixel_format:ddraw_default_pixel_format(32),
            caps:0,caps2:0,pixels:address,locked:false,lost:false,attached:Vec::new(),
            palette:0,src_color_key:None,dest_color_key:None,is_primary:true,dc_count:0,
        });
        crt.gdi_objects.insert(bitmap,GdiObject::Bitmap(GdiBitmap{
            width:width as i32,height:height as i32,bpp:32,pixels:bitmap_address,
        }));
        let dc=GdiDc{bitmap:0,hwnd:1,is_window_dc:true,font:0,text_color:0x00ffffff,bk_color:0,bk_mode:1};
        crt.gdi_objects.insert(hdc,GdiObject::Dc(dc.clone()));
        crt.gdi_objects.insert(mem_dc,GdiObject::Dc(GdiDc{bitmap,is_window_dc:false,..dc}));
        let mut initial=vec![0xa5;(pitch*height) as usize];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at=y*pitch as usize+x*4;
                initial[at..at+4].copy_from_slice(&[9,8,7,0x42]);
            }
        }
        io.write_bytes(address,&initial).unwrap();
        io.write_bytes(bitmap_address,&[9,8,7,255].repeat((width*height) as usize)).unwrap();
        // Right-aligned text near the bottom/right edge, clipped to the
        // surface and to a rectangle whose origin is not zero.
        let bounds=(7,11,35,25);
        for handle in [hdc,mem_dc] {
            assert_eq!(gdi_draw_text(&mut io, &mut crt,handle,b"AB",bounds,0,0x22).unwrap(),16);
        }
        let actual=io.read_bytes(address,initial.len()).unwrap();
        let expected=io.read_bytes(bitmap_address,(width*height*4) as usize).unwrap();
        assert!(expected.chunks_exact(4).any(|p|p==[255,255,255,255]));
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at=y*pitch as usize+x*4;
                let src=(y*width as usize+x)*4;
                assert_eq!(&actual[at..at+3],&expected[src..src+3]);
                if x<7 || y<11 || expected[src..src+3]==[9,8,7] {
                    assert_eq!(&actual[at..at+4],&initial[at..at+4]);
                }
            }
            assert_eq!(&actual[y*pitch as usize+width as usize*4..(y+1)*pitch as usize],
                &initial[y*pitch as usize+width as usize*4..(y+1)*pitch as usize]);
        }
        // A completely clipped rectangle performs no guest framebuffer I/O.
        assert_eq!(gdi_draw_text(&mut io, &mut crt,hdc,b"AB",(40,2,50,20),0,0x20).unwrap(),16);
        assert_eq!(io.read_bytes(address,initial.len()).unwrap(),actual);
        // NOCLIP permits glyphs outside the tiny request RECT but not the
        // surface. Signed vertical centering must match a memory DC.
        io.write_bytes(address,&initial).unwrap();
        io.write_bytes(bitmap_address,&[9,8,7,255].repeat((width*height) as usize)).unwrap();
        let tiny=(9,5,14,9);
        let flags=0x126;
        assert_eq!(gdi_text_start_y(tiny,flags,16),-1);
        for handle in [hdc,mem_dc] {
            assert_eq!(gdi_draw_text(&mut io, &mut crt,handle,b"AB",tiny,0,flags).unwrap(),16);
        }
        let actual=io.read_bytes(address,initial.len()).unwrap();
        let expected=io.read_bytes(bitmap_address,(width*height*4) as usize).unwrap();
        assert!(expected.chunks_exact(4).take((width*5) as usize).any(|p|p==[255,255,255,255]));
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at=y*pitch as usize+x*4;
                let src=(y*width as usize+x)*4;
                assert_eq!(&actual[at..at+3],&expected[src..src+3]);
                if expected[src..src+3]==[9,8,7] {
                    assert_eq!(&actual[at..at+4],&initial[at..at+4]);
                }
            }
            assert_eq!(&actual[y*pitch as usize+width as usize*4..(y+1)*pitch as usize],
                &initial[y*pitch as usize+width as usize*4..(y+1)*pitch as usize]);
        }
    }

    #[test]
    fn draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new("USER32.dll", ImportSymbol::Name("DrawMenuBar".into()));
        let target = registry.target_address(&identity).unwrap();
        let hwnd = 0x7000_0000;
        let menu_handle = 0x7000_0004;
        let surface_handle = 0x7000_0008;
        let pixel_format = ddraw_default_pixel_format(16);
        let mut crt = CrtState::default();
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.menus.insert(
            menu_handle,
            Menu {
                items: vec![
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(0x7000_0010),
                        text: "Game".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(0x7000_0014),
                        text: "Options".into(),
                    },
                ],
            },
        );
        crt.ddraw.primary = surface_handle;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 64,
                height: 32,
                pitch: 128,
                bpp: 16,
                pixel_format,
                caps: 0,
                caps2: 0,
                pixels: 0x1000,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: true,
                dc_count: 0,
            },
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &vec![0; 64 * 32 * 2]).unwrap();
        let set_menu = ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetMenu".into()));
        let set_target = registry.target_address(&set_menu).unwrap();
        let set_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![hwnd, menu_handle],
        };
        assert_eq!(
            registry
                .invoke_with_io(&set_menu, set_target, &set_frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        let after_set_menu = io.read_bytes(0x1000, 64 * 32 * 2).unwrap();
        assert!(after_set_menu
            .chunks_exact(2)
            .any(|pixel| { u16::from_le_bytes([pixel[0], pixel[1]]) != 0 }));
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![hwnd],
        };
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        let pixels = io.read_bytes(0x1000, 64 * 32 * 2).unwrap();
        assert!(pixels
            .chunks_exact(2)
            .any(|pixel| { u16::from_le_bytes([pixel[0], pixel[1]]) != 0 }));
        assert!(crt.gdi_objects.is_empty());
        assert_eq!(io.allocations.len(), 0);
    }
