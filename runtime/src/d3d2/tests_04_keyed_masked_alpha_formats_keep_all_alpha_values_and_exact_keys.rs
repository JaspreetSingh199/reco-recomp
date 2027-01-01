
    #[test]
    fn keyed_masked_alpha_formats_keep_all_alpha_values_and_exact_keys(){
        let mut io=Memory(RefCell::new(vec![0;128]));
        let mut crt=CrtState::default();
        let mut surface=test_rgb565_surface(3,1,16,0x10);
        surface.bpp=32;
        surface.pixel_format=DdrawPixelFormat{flags:0x41,bit_count:32,red_mask:0x00ff0000,
            green_mask:0x0000ff00,blue_mask:0x000000ff,alpha_mask:0xff000000};
        surface.src_color_key=Some(0x80ff0000);
        for (i,word) in [0x80ff0000u32,0x00ff0000,0x0100ff00].into_iter().enumerate(){
            io.write_bytes(0x10+i as u32*4,&word.to_le_bytes()).unwrap();
        }
        io.write_bytes(0x1c,&[0xaa;4]).unwrap();
        assert_eq!(keyed_alpha_planes(&io,&surface).unwrap(),
            [0,0,0,0,255,0,0,255,0,255,0,255,0,0,1]);
        crt.ddraw.surfaces.insert(1,surface);
        let mut device=DevicePrototype::default();
        let handle=device.register_texture(&crt,1).unwrap();
        device.set_render_state(1,handle).unwrap();
        device.set_render_state(41,1).unwrap();
        device.set_render_state(21,2).unwrap();
        let triangle=||TriangleDraw{topology:TriangleTopology::List,indices:None,
            vertices:[(0.0,0.0),(1.0,0.0),(0.0,1.0)].into_iter().map(|(x,y)|TlVertex{
                position:[x,y,0.5],rhw:1.0,diffuse:0xffffffff,specular:0,uv:[0.5,0.5]
            }).collect()};
        device.begin_scene().unwrap();
        device.submit(&io,&crt,triangle()).unwrap();
        device.set_render_state(17,2).unwrap();
        device.submit(&io,&crt,triangle()).unwrap();
        io.write_bytes(0x18,&0x0200ff00u32.to_le_bytes()).unwrap();
        device.submit(&io,&crt,triangle()).unwrap();
        let scene=device.end_scene().unwrap();
        assert!(scene.iter().all(|d|d.state.color_key==4 && d.state.texture_blend==MODULATE_TEXTURE_ALPHA));
        let first=scene[0].texture.as_ref().unwrap();let second=scene[1].texture.as_ref().unwrap();
        let third=scene[2].texture.as_ref().unwrap();
        assert!(std::sync::Arc::ptr_eq(first,second));
        assert_ne!(first.id,third.id);
        assert_eq!((first.rgba[14],third.rgba[14]),(1,2));
        assert_eq!(io.read_bytes(0x1c,4).unwrap(),[0xaa;4]);
        let mut packed=test_rgb565_surface(2,1,6,0x30);
        packed.pixel_format=DdrawPixelFormat{flags:0x41,bit_count:16,red_mask:0x0f00,
            green_mask:0x00f0,blue_mask:0x000f,alpha_mask:0xf000};
        packed.src_color_key=Some(0xf00f);
        io.write_bytes(0x30,&[0x0f,0xf0,0x00,0x9f,0xaa,0xbb]).unwrap();
        assert_eq!(keyed_alpha_planes(&io,&packed).unwrap(),[0,0,0,0,255,0,0,255,0,153]);
        packed.src_color_key=Some(0x10000);
        assert!(keyed_alpha_planes(&io,&packed).is_err());
    }

    #[test]
    fn large_packed_atlas_reuses_exact_snapshot_without_decoding_again() {
        let mut io=Memory(RefCell::new(vec![0;2+512*128*2]));
        let mut crt=CrtState::default();
        crt.ddraw.surfaces.insert(1,DdrawSurface{
            width:512,height:128,pitch:1024,pixels:2,bpp:16,
            pixel_format:DdrawPixelFormat{flags:0x40,bit_count:16,red_mask:0xf800,green_mask:0x07e0,blue_mask:0x001f,alpha_mask:0},
            caps:0,caps2:0,locked:false,lost:false,attached:vec![],palette:0,
            src_color_key:None,dest_color_key:None,is_primary:false,dc_count:0,
        });
        let mut cache=TextureCache::default();
        let old=cache.snapshot(&io,&crt,1,false).unwrap();
        assert_eq!(cache.packed_bytes,512*128*6);
        assert!(cache.decoded.is_empty());
        assert!(std::sync::Arc::ptr_eq(&old,&cache.snapshot(&io,&crt,1,false).unwrap()));
        io.write_bytes(2,&[0,0xf8]).unwrap();
        let new=cache.snapshot(&io,&crt,1,false).unwrap();
        assert_ne!(old.id,new.id);
        assert_eq!(&old.rgba[..4],&[0,0,0,255]);
        assert_eq!(&new.rgba[..4],&[255,0,0,255]);
        assert_eq!(cache.packed_bytes,512*128*6);
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn texture_surface_gpu_render_target_roundtrip() {
        let mut io = Memory(RefCell::new(vec![0; 16384]));
        io.write_bytes(16, &[0x00,0xf8,0xe0,0x07,0x1f,0x00,0xff,0xff]).unwrap();
        let mut crt = CrtState::default();
        for (handle, width, height, pitch, pixels) in [(1,2,2,4,16), (2,64,64,130,128)] {
            crt.ddraw.surfaces.insert(handle, DdrawSurface {
                width, height, pitch, pixels, bpp: 16,
                pixel_format: DdrawPixelFormat { flags: 0x40, bit_count: 16, red_mask: 0xf800, green_mask: 0x07e0, blue_mask: 0x001f, alpha_mask: 0 },
                caps: 0, caps2: 0, locked: false, lost: false, attached: vec![], palette: 0,
                src_color_key: None, dest_color_key: None, is_primary: false, dc_count: 0,
            });
        }
        io.write_bytes(128, &vec![0xaa; 130*64]).unwrap();
        let triangle = TriangleDraw {
            topology: TriangleTopology::List,
            vertices: [(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter()
                .map(|(x,y)| TlVertex { position: [x,y,0.5], rhw: 1.0, diffuse: 0xffffffff, specular: 0, uv: [0.75,0.25] }).collect(),
            indices: Some(vec![0,1,2]),
        };
        super::gpu_test::render_surface(&mut io, &crt, 1, 2, &triangle).unwrap();
        assert_eq!(io.read_bytes(128+32*130+32*2,2).unwrap(), [0xe0,0x07]);
        assert_eq!(io.read_bytes(128,2).unwrap(), [0,0]);
        assert_eq!(io.read_bytes(128+128,2).unwrap(), [0xaa,0xaa]);
        let (_,_,pixels) = surface_bgra(&io,&crt,2).unwrap();
        assert_eq!(&pixels[(32*64+32)*4..(32*64+32)*4+4], &[0,255,0,255]);
    }

    #[test]
    fn surface_snapshot_uses_registered_rgb565_pitch_and_masks() {
        let mut io = Memory(RefCell::new(vec![0; 128]));
        io.write_bytes(
            16,
            &[0x00, 0xf8, 0xe0, 0x07, 0xaa, 0xaa, 0x1f, 0x00, 0xff, 0xff],
        )
        .unwrap();
        let mut crt = CrtState::default();
        crt.ddraw.surfaces.insert(
            1,
            DdrawSurface {
                width: 2,
                height: 2,
                pitch: 6,
                bpp: 16,
                pixel_format: DdrawPixelFormat {
                    flags: 0x40,
                    bit_count: 16,
                    red_mask: 0xf800,
                    green_mask: 0x07e0,
                    blue_mask: 0x001f,
                    alpha_mask: 0,
                },
                caps: 0,
                caps2: 0,
                pixels: 16,
                locked: false,
                lost: false,
                attached: vec![],
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: false,
                dc_count: 0,
            },
        );
        let (_, _, pixels) = surface_bgra(&io, &crt, 1).unwrap();
        assert_eq!(
            pixels,
            [0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 255]
        );
        let (w, h, rgba) = surface_rgba_texture(&io, &crt, 1).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgba, [255,0,0,255, 0,255,0,255, 0,0,255,255, 255,255,255,255]);
        // GL readback starts at the bottom row. Use distinct colors to
        // verify both orientation and channel packing.
        let rgba = [
            255, 255, 255, 255, 0, 0, 255, 255,
            0, 255, 0, 255, 255, 0, 0, 255,
        ];
        write_rgb565_readback(&mut io, &crt, 1, 2, 2, &rgba).unwrap();
        let expected = [0xe0, 0x07, 0x00, 0xf8, 0xaa, 0xaa, 0xff, 0xff, 0x1f, 0x00];
        assert_eq!(io.read_bytes(16, 10).unwrap(), expected);
        assert!(write_rgb565_readback(&mut io, &crt, 1, 2, 2, &rgba[..12]).is_err());
        crt.ddraw.surfaces.get_mut(&1).unwrap().dc_count = 1;
        assert!(write_rgb565_readback(&mut io, &crt, 1, 2, 2, &rgba).is_err());
        crt.ddraw.surfaces.get_mut(&1).unwrap().dc_count = 0;
        crt.ddraw.surfaces.get_mut(&1).unwrap().locked = true;
        assert!(surface_bgra(&io, &crt, 1).is_err());
        assert!(write_rgb565_readback(&mut io, &crt, 1, 2, 2, &rgba).is_err());
        assert_eq!(io.read_bytes(16, 10).unwrap(), expected);
    }
