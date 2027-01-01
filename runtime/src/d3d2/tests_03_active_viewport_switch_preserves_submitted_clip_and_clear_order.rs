
    #[test]
    fn active_viewport_switch_preserves_submitted_clip_and_clear_order() {
        let mut crt=CrtState::default();
        crt.ddraw.surfaces.insert(1,test_rgb565_surface(32,16,64,0x100));
        let mut io=Memory(RefCell::new(vec![0;0x2000]));
        let mut registry=ObjectRegistry::default();
        let root=registry.create_root().unwrap();
        let device=registry.create_device(&crt,root,1).unwrap();
        let a=registry.create_viewport(root).unwrap();
        let b=registry.create_viewport(root).unwrap();
        let invalid=registry.create_viewport(root).unwrap();
        let p=ViewportParameters{x:0,y:0,width:12,height:16,clip:[-1.0,1.0,2.0,2.0],min_z:0.0,max_z:1.0};
        for (id,v) in [(a,p),(b,ViewportParameters{x:20,..p}),(invalid,ViewportParameters{x:24,..p})] {
            registry.set_viewport_parameters(id,v).unwrap();
            registry.attach_viewport(device,id).unwrap();
        }
        registry.set_current_viewport(&crt,device,a).unwrap();
        let left=registry.scene_transfer_rect(&crt,device).unwrap();
        registry.invoke_device_input(&io,&crt,10,&[device]).unwrap();
        assert_eq!(registry.device_mut(device).unwrap().queue_viewport_clear(left,3,0xff000000,false),0);
        for (i,word) in [1.0f32.to_bits(),1.0f32.to_bits(),0.5f32.to_bits(),1.0f32.to_bits(),0xffffffff,0,0,0].into_iter().enumerate(){
            io.write_bytes(0x1800+i as u32*4,&word.to_le_bytes()).unwrap();
        }
        let args=[device,1,D3DVT_TLVERTEX,0x1800,1,0];
        registry.invoke_device_input(&io,&crt,29,&args).unwrap();
        assert!(registry.set_current_viewport(&crt,device,invalid).is_err());
        assert_eq!(registry.current_viewport(device).unwrap(),a);
        registry.set_current_viewport(&crt,device,b).unwrap();
        let right=registry.scene_transfer_rect(&crt,device).unwrap();
        assert_eq!(registry.device_mut(device).unwrap().queue_viewport_clear(right,2,0,false),0);
        registry.invoke_device_input(&io,&crt,29,&args).unwrap();
        let d=registry.device_mut(device).unwrap();
        let scene=d.end_scene().unwrap();
        assert_eq!(scene.len(),3);
        assert_eq!(scene[0].clip,Some(left));
        assert_eq!((scene[1].clip,scene[1].clear),(Some(right),Some((2,0))));
        assert_eq!(scene[2].clip,Some(right));
        assert_eq!(scene_draw_region(&scene,right,Some(left)).unwrap(),
            (TransferRect{x:0,y:0,width:32,height:16},true));
    }

    #[test]
    fn attached_inset_clear_and_resize_keep_scene_order_and_selection() {
        let mut io=Memory(RefCell::new(vec![0;0x2000]));
        let mut crt=CrtState::default();
        crt.ddraw.surfaces.insert(1,test_rgb565_surface(32,16,64,0x100));
        let mut adapter=GuestAdapter::new([0x1000,0x2000,0x3000,0x4000,0x5000]).unwrap();
        let r=&mut adapter.registry;
        let root=r.create_root().unwrap();
        let device=r.create_device(&crt,root,1).unwrap();
        let main=r.create_viewport(root).unwrap();
        let inset=r.create_viewport(root).unwrap();
        let p=ViewportParameters{x:0,y:0,width:12,height:16,clip:[-1.0,1.0,2.0,2.0],min_z:0.0,max_z:1.0};
        let q=ViewportParameters{x:20,..p};
        r.set_viewport_parameters(main,p).unwrap();
        r.set_viewport_parameters(inset,q).unwrap();
        r.attach_viewport(device,main).unwrap();
        r.attach_viewport(device,inset).unwrap();
        r.set_current_viewport(&crt,device,main).unwrap();
        let main_rect=r.scene_transfer_rect(&crt,device).unwrap();
        adapter.pointers.insert(0x10000,inset);
        let address=0x4000+12*4;
        assert_eq!(adapter.invoke(&mut io,&crt,address,&[0x10000,0,0,3]).unwrap(),0);
        assert_eq!(adapter.registry.current_viewport(device).unwrap(),main);
        let old_rect=TransferRect{x:20,y:0,width:12,height:16};
        assert_eq!(adapter.registry.device_mut(device).unwrap().pending_clear_rect,Some(old_rect));
        adapter.registry.invoke_device_input(&io,&crt,10,&[device]).unwrap();
        assert_eq!(adapter.registry.device_mut(device).unwrap().queue_viewport_clear(main_rect,3,0,false),0);
        adapter.registry.set_current_viewport(&crt,device,inset).unwrap();
        let resized=ViewportParameters{x:22,width:8,..q};
        io.write_bytes(0x1800,&resized.encode().unwrap()).unwrap();
        assert_eq!(adapter.invoke(&mut io,&crt,0x4000+17*4,&[0x10000,0x1800]).unwrap(),0);
        let new_rect=TransferRect{x:22,y:0,width:8,height:16};
        assert_eq!(adapter.registry.scene_transfer_rect(&crt,device).unwrap(),new_rect);
        io.write_bytes(0x1800,&ViewportParameters{x:28,..resized}.encode().unwrap()).unwrap();
        assert!(adapter.invoke(&mut io,&crt,0x4000+17*4,&[0x10000,0x1800]).is_err());
        assert_eq!(adapter.registry.viewport_parameters(inset).unwrap(),resized);
        assert_eq!(adapter.invoke(&mut io,&crt,address,&[0x10000,0,0,2]).unwrap(),0);
        adapter.registry.set_current_viewport(&crt,device,main).unwrap();
        adapter.registry.detach_viewport(device,inset).unwrap();
        assert!(adapter.registry.detach_viewport(device,main).is_err());
        assert_eq!(adapter.invoke(&mut io,&crt,address,&[0x10000,0,0,2]).unwrap(),0x80004001);
        let d=adapter.registry.device_mut(device).unwrap();
        assert_eq!(d.pending_clear_rect,Some(old_rect));
        let scene=d.scene.as_ref().unwrap();
        assert_eq!(scene.len(),2);
        assert_eq!(scene[0].clip,Some(main_rect));
        assert_eq!(scene[1].clip,Some(new_rect));
        assert_eq!(scene_draw_region(scene,main_rect,d.pending_clear_rect).unwrap(),
            (TransferRect{x:0,y:0,width:32,height:16},true));
        d.abort_scene();
        assert_eq!(d.pending_clear_rect,None);
        assert_eq!(adapter.registry.current_viewport(device).unwrap(),main);
    }

    #[test]
    fn attached_inset_clear_only_scene_uses_recorded_region(){
        let mut io=Memory(RefCell::new(vec![0;0x2000]));
        let mut crt=CrtState::default();
        crt.ddraw.surfaces.insert(1,test_rgb565_surface(32,16,64,0x100));
        let mut adapter=GuestAdapter::new([0x1000,0x2000,0x3000,0x4000,0x5000]).unwrap();
        let r=&mut adapter.registry;
        let root=r.create_root().unwrap();
        let device=r.create_device(&crt,root,1).unwrap();
        let unset=r.create_viewport(root).unwrap();
        let inset=r.create_viewport(root).unwrap();
        r.set_viewport_parameters(inset,ViewportParameters{
            x:20,y:2,width:8,height:10,clip:[-1.0,1.0,2.0,2.0],min_z:0.0,max_z:1.0,
        }).unwrap();
        r.attach_viewport(device,unset).unwrap();
        r.attach_viewport(device,inset).unwrap();
        r.set_current_viewport(&crt,device,unset).unwrap();
        adapter.pointers.insert(0x10000,inset);
        // Explicit clear via the adapter is valid even though the
        // selected viewport has not been initialized yet.
        assert_eq!(adapter.invoke(&mut io,&crt,0x4000+12*4,&[0x10000,0,0,3]).unwrap(),0);
        adapter.registry.invoke_device_input(&io,&crt,10,&[device]).unwrap();
        let rect=TransferRect{x:20,y:2,width:8,height:10};
        assert!(adapter.registry.scene_transfer_rect(&crt,device).is_err());
        assert_eq!(adapter.registry.scene_flush_region(&crt,device).unwrap(),(rect,false));
        assert_eq!(adapter.registry.current_viewport(device).unwrap(),unset);
        adapter.registry.device_mut(device).unwrap().abort_scene();
        adapter.registry.invoke_device_input(&io,&crt,10,&[device]).unwrap();
        // A scene with no recorded region must still validate its selection.
        assert!(adapter.registry.scene_flush_region(&crt,device).is_err());
        adapter.registry.device_mut(device).unwrap().abort_scene();
    }

    #[test]
    fn viewport_registry_stores_only_valid_records() {
        let mut registry = ObjectRegistry::default();
        let root = registry.create_root().unwrap();
        let viewport = registry.create_viewport(root).unwrap();
        assert!(registry.viewport_parameters(viewport).is_err());
        let p = ViewportParameters { x:0,y:0,width:640,height:480,clip:[-1.0,1.0,2.0,2.0],min_z:0.0,max_z:1.0 };
        registry.set_viewport_parameters(viewport,p).unwrap();
        assert!(registry.set_viewport_parameters(viewport,ViewportParameters { width:0,..p }).is_err());
        assert_eq!(registry.viewport_parameters(viewport).unwrap(),p);
        assert!(registry.set_viewport_parameters(root,p).is_err());
    }

    #[test]
    fn viewport_wire_roundtrip_and_bounds() {
        let v = ViewportParameters { x:8,y:4,width:640,height:480,clip:[-1.0,1.0,2.0,2.0],min_z:0.0,max_z:1.0 };
        assert_eq!(ViewportParameters::decode(&v.encode().unwrap()).unwrap(),v);
        assert!(v.validate_target(648,484).is_ok());
        assert!(v.validate_target(640,480).is_err());
        assert!(ViewportParameters { min_z:f32::NAN,..v }.encode().is_err());
        assert!(ViewportParameters { x:u32::MAX,..v }.encode().is_err());
    }

    #[test]
    fn packed_texture_pitch_alpha_and_key() {
        let bytes = [0,0xf8,0xe0,7,0xaa,0xaa,0x1f,0,0xff,0xff];
        assert_eq!(decode_packed_texture(&bytes,2,2,6,false,Some((0x07e0,0x07e0))).unwrap(),
            vec![255,0,0,255,0,255,0,0,0,0,255,255,255,255,255,255]);
        assert_eq!(decode_packed_texture(&[0,0x7c,0,0xfc],2,1,4,true,None).unwrap(),
            vec![255,0,0,0,255,0,0,255]);
        assert!(decode_packed_texture(&bytes[..9],2,2,6,false,None).is_err());
        assert!(decode_packed_texture(&bytes,2,2,6,false,Some((2,1))).is_err());
    }

    #[test]
    fn detached_provider_ranges_are_checked() {
        assert!(GuestAdapter::new([0x1000,0x1004,0x2000,0x3000,0x4000]).is_err());
        assert!(GuestAdapter::new([0x1001,0x2000,0x3000,0x4000,0x5000]).is_err());
        let adapter = GuestAdapter::new([0x1000,0x2000,0x3000,0x4000,0x5000]).unwrap();
        assert_eq!(adapter.decode_provider(0x2000+29*4),Some((ObjectKind::Device,29,24)));
        assert_eq!(adapter.decode_provider(0x2001),None);
        assert_eq!(adapter.decode_provider(0x2000+33*4),None);
        assert!(adapter.resolve(0x1234,ObjectKind::Device).is_err());
    }

    #[test]
    fn d3d2_abi_stack_sizes_and_iids() {
        assert_eq!(ObjectKind::Direct3D.stack_bytes(8),Some(16));
        assert_eq!(ObjectKind::Device.stack_bytes(23),Some(12));
        assert_eq!(ObjectKind::Device.stack_bytes(29),Some(24));
        assert_eq!(ObjectKind::Device.stack_bytes(30),Some(32));
        assert_eq!(ObjectKind::Device.stack_bytes(33),None);
        assert_eq!(ObjectKind::Texture.stack_bytes(5),Some(8));
        assert_eq!(ObjectKind::Viewport.stack_bytes(17),Some(8));
        let mut registry = ObjectRegistry::default();
        let root = registry.create_root().unwrap();
        assert!(registry.query_iid(root,&IID_DEVICE2).is_err());
        assert_eq!(registry.query_iid(root,&IID_D3D2).unwrap(),root);
        assert_eq!(registry.query_iid(root,&IID_UNKNOWN).unwrap(),root);
        assert_eq!(registry.release(root).unwrap(),2);
    }

    #[test]
    fn logical_com_registry_retains_parent_and_rejects_stale_ids() {
        let mut objects = ObjectRegistry::default();
        let root = objects.create_root().unwrap();
        let viewport = objects.create_viewport(root).unwrap();
        assert_eq!(objects.kind(viewport).unwrap(), ObjectKind::Viewport);
        assert!(objects.create_viewport(viewport).is_err());
        assert!(objects.query_same_kind(root,ObjectKind::Device).is_err());
        assert_eq!(objects.query_same_kind(root,ObjectKind::Direct3D).unwrap(),root);
        assert_eq!(objects.release(root).unwrap(),2);
        assert_eq!(objects.release(root).unwrap(),1);
        assert_eq!(objects.release(viewport).unwrap(),0);
        assert!(objects.kind(root).is_err());
        assert!(objects.release(viewport).is_err());
        assert_ne!(objects.create_root().unwrap(),root);
    }

    #[test]
    fn device_state_and_scene_lifecycle() {
        let mut device = DevicePrototype::default();
        let io = Memory(RefCell::new(vec![0;128]));
        let crt = CrtState::default();
        assert!(device.end_scene().is_err());
        assert!(device.set_render_state(1, 999).is_err());
        device.set_render_state(7,1).unwrap();
        device.set_render_state(23,4).unwrap();
        device.set_render_state(17,2).unwrap();
        let state = device.state;
        assert!(device.set_render_state(23,9).is_err());
        assert_eq!(device.state,state);
        device.begin_scene().unwrap();
        assert!(device.begin_scene().is_err());
        let triangle = || TriangleDraw { topology: TriangleTopology::List,
            vertices: [(0.0,0.0),(1.0,0.0),(0.0,1.0)].into_iter().map(|(x,y)| TlVertex {
                position: [x,y,0.5], rhw: 1.0, diffuse: 0xffffffff, specular: 0, uv: [0.0,0.0]
            }).collect(), indices: None };
        device.submit(&io,&crt,triangle()).unwrap();
        device.set_render_state(14,0).unwrap();
        device.submit(&io,&crt,triangle()).unwrap();
        let scene = device.end_scene().unwrap();
        assert_eq!(scene[0].state.depth_write,1);
        assert_eq!(scene[1].state.depth_write,0);
        assert_eq!(scene[0].state.depth_func,0x0203);
        assert_eq!(scene[0].state.mag_filter,0x2601);
        assert_eq!(scene[0].state.min_filter,0x2600);
        assert!(device.submit(&io,&crt,triangle()).is_err());
        device.begin_scene().unwrap();
        device.abort_scene();
        assert!(device.end_scene().is_err());
    }

    #[test]
    fn synthetic_triangle_marshalling_checks_abi_and_indices() {
        let mut io = Memory(RefCell::new(vec![0; 256]));
        for (i, (x, y, color)) in [
            (1.0f32, 2.0f32, 0xffff0000u32),
            (8.0, 2.0, 0xff00ff00),
            (1.0, 9.0, 0xff0000ff),
        ]
        .into_iter()
        .enumerate()
        {
            let address = 16 + i as u32 * 32;
            for (offset, word) in [
                x.to_bits(),
                y.to_bits(),
                0.5f32.to_bits(),
                1.0f32.to_bits(),
                color,
                0,
                0,
                0,
            ]
            .into_iter()
            .enumerate()
            {
                io.write_u32(address + offset as u32 * 4, word).unwrap();
            }
        }
        io.write_bytes(160, &[0, 0, 1, 0, 2, 0]).unwrap();
        let draw = read_triangle_draw(&io, 4, 3, 16, 3, Some((160, 3))).unwrap();
        assert_eq!(draw.vertices[2].position, [1.0, 9.0, 0.5]);
        assert_eq!(draw.vertices[0].diffuse, 0xffff0000);
        assert_eq!(draw.indices, Some(vec![0, 1, 2]));
        io.write_bytes(164, &[3, 0]).unwrap();
        assert!(read_triangle_draw(&io, 4, 3, 16, 3, Some((160, 3))).is_err());
        assert!(read_triangle_draw(&io, 4, 3, u32::MAX - 4, 3, None).is_err());
        assert!(read_triangle_draw(&io, 4, 1, 16, 3, None).is_err());
    }

    #[test]
    fn wide_texture_snapshot_respects_alpha_masks_and_source_keys() {
        let io=Memory(RefCell::new(vec![0,0,0x11,0x22,0x33,0x44,0x66,0x55,0x44,0x80,
            0xEE,0xEE,0xEE,0xEE,0x99,0x88,0x77,0x00,0x33,0x22,0x11,0xFF]));
        let mut crt=CrtState::default();
        crt.ddraw.surfaces.insert(1,DdrawSurface {
            width:2,height:2,pitch:12,pixels:2,bpp:32,
            pixel_format:DdrawPixelFormat {flags:0x41,bit_count:32,red_mask:0x00ff0000,
                green_mask:0x0000ff00,blue_mask:0x000000ff,alpha_mask:0xff000000},
            caps:0,caps2:0,locked:false,lost:false,attached:vec![],palette:0,
            src_color_key:Some(0x44332211),dest_color_key:None,is_primary:false,dc_count:0,
        });
        let mut cache=TextureCache::default();
        assert_eq!(cache.snapshot(&io,&crt,1,false).unwrap().rgba,
            [0x33,0x22,0x11,0x44,0x44,0x55,0x66,0x80,0x77,0x88,0x99,0,0x11,0x22,0x33,0xff]);
        assert!(cache.snapshot(&io,&crt,1,true).is_err()); // coverage and native alpha differ
        let surface=crt.ddraw.surfaces.get_mut(&1).unwrap();
        surface.pixel_format.alpha_mask=0;
        surface.pixel_format.flags=0x40;
        assert_eq!(cache.snapshot(&io,&crt,1,true).unwrap().rgba,
            [0,0,0,0,0x44,0x55,0x66,255,0x77,0x88,0x99,255,0x11,0x22,0x33,255]);
        assert_eq!(cache.snapshot(&io,&crt,1,false).unwrap().rgba[3],255);
        let surface=crt.ddraw.surfaces.get_mut(&1).unwrap();
        surface.bpp=24;
        surface.pixel_format.bit_count=24;
        surface.src_color_key=Some(0x332211);
        assert_eq!(cache.snapshot(&io,&crt,1,true).unwrap().rgba,
            [0,0,0,0,0x55,0x66,0x44,255,0x77,0x88,0x99,255,0x22,0x33,0,255]);
        assert!(rgb_masks_fit([0xff,0xff00,0xff0000,0],0xffffff));
        assert!(!rgb_masks_fit([0xff,0xff00,0xff000000,0],0xffffff));
        assert_eq!(unpack_wide_rgb(0x3ff0_0000,[0x3ff0_0000,0x000f_fc00,0x0000_03ff,0xc000_0000]),[255,0,0,0]);
    }

    #[test]
    fn indexed_texture_key_uses_index_and_preserves_palette_changes() {
        let mut io=Memory(RefCell::new(vec![0,0,1,2,1,0xee,2,1,2,0xee]));
        let mut crt=CrtState::default();
        crt.ddraw.palettes.insert(9,crate::dispatch::DdrawPalette {
            entries:vec![0,0x00332211,0x00332211],flags:0,
        });
        crt.ddraw.surfaces.insert(1,DdrawSurface {
            width:3,height:2,pitch:4,pixels:2,bpp:8,
            pixel_format:DdrawPixelFormat {flags:0x20,bit_count:8,red_mask:0,green_mask:0,blue_mask:0,alpha_mask:0},
            caps:0,caps2:0,locked:false,lost:false,attached:vec![],palette:9,
            src_color_key:Some(1),dest_color_key:None,is_primary:false,dc_count:0,
        });
        let mut cache=TextureCache::default();
        let first=cache.snapshot(&io,&crt,1,true).unwrap();
        assert_eq!(first.rgba,[0,0,0,0,17,34,51,255,0,0,0,0,
            17,34,51,255,0,0,0,0,17,34,51,255]);
        assert_eq!(cache.snapshot(&io,&crt,1,false).unwrap().rgba[3],255);
        crt.ddraw.palettes.get_mut(&9).unwrap().entries[2]=0x00665544;
        let second=cache.snapshot(&io,&crt,1,true).unwrap();
        assert_ne!(first.id,second.id);
        assert_eq!(&second.rgba[4..8],&[68,85,102,255]);
        assert_eq!(&first.rgba[4..8],&[17,34,51,255]);
        io.write_bytes(2,&[2]).unwrap();
        assert_eq!(cache.snapshot(&io,&crt,1,true).unwrap().rgba[3],255);
        crt.ddraw.surfaces.get_mut(&1).unwrap().src_color_key=Some(256);
        assert!(cache.snapshot(&io,&crt,1,true).is_err());
    }

    #[test]
    fn texture_cache_preserves_queued_pixels_after_guest_write() {
        let mut io = Memory(RefCell::new(vec![0, 0, 0x00, 0xf8, 0, 0]));
        let mut crt = CrtState::default();
        crt.ddraw.surfaces.insert(1, DdrawSurface {
            width: 1, height: 1, pitch: 2, pixels: 2, bpp: 16,
            pixel_format: DdrawPixelFormat { flags: 0x40, bit_count: 16, red_mask: 0xf800, green_mask: 0x07e0, blue_mask: 0x001f, alpha_mask: 0 },
            caps: 0, caps2: 0, locked: false, lost: false, attached: vec![], palette: 0,
            src_color_key: None, dest_color_key: None, is_primary: false, dc_count: 0,
        });
        let mut cache = TextureCache::default();
        let old = cache.snapshot(&io, &crt, 1, false).unwrap();
        let same = cache.snapshot(&io, &crt, 1, false).unwrap();
        assert_eq!(same.id, old.id);
        io.write_bytes(2, &[0xe0, 0x07]).unwrap();
        let new = cache.snapshot(&io, &crt, 1, false).unwrap();
        assert_ne!(new.id, old.id);
        assert_eq!(old.rgba, [255, 0, 0, 255]);
        assert_eq!(new.rgba, [0, 255, 0, 255]);
        crt.ddraw.surfaces.get_mut(&1).unwrap().src_color_key = Some(0x07e0);
        assert_eq!(cache.snapshot(&io, &crt, 1, true).unwrap().rgba, [0, 0, 0, 0]);
        assert_eq!(cache.snapshot(&io,&crt,1,false).unwrap().rgba,[0,255,0,255]);
        crt.ddraw.surfaces.get_mut(&1).unwrap().locked = true;
        assert!(cache.snapshot(&io, &crt, 1, false).is_err());
    }

    #[test]
    fn hud_texture_state_preserves_modulate_alpha_and_filtered_rgb_keys() {
        let io = Memory(RefCell::new(vec![0, 0, 0x00, 0x4f, 0, 0, 0, 0xf8, 0, 0]));
        let mut crt = CrtState::default();
        let rgb = DdrawSurface {
            width: 2, height: 1, pitch: 4, bpp: 16, pixels: 6,
            pixel_format: DdrawPixelFormat { flags: 0x40, bit_count: 16, red_mask: 0xf800,
                green_mask: 0x07e0, blue_mask: 0x001f, alpha_mask: 0 },
            caps: 0, caps2: 0, locked: false, lost: false, attached: vec![], palette: 0,
            src_color_key: Some(0), dest_color_key: None, is_primary: false, dc_count: 0,
        };
        let mut argb = rgb.clone();
        argb.pixels = 2;
        argb.width = 1;
        argb.pitch = 2;
        argb.src_color_key = None;
        argb.pixel_format = DdrawPixelFormat { flags: 0x41, bit_count: 16, red_mask: 0x0f00,
            green_mask: 0x00f0, blue_mask: 0x000f, alpha_mask: 0xf000 };
        crt.ddraw.surfaces.insert(1, argb);
        crt.ddraw.surfaces.insert(2, rgb);
        let mut device = DevicePrototype::default();
        let alpha = device.register_texture(&crt, 1).unwrap();
        let opaque = device.register_texture(&crt, 2).unwrap();
        device.set_render_state(21, 2).unwrap();
        device.set_render_state(17, 2).unwrap();
        device.set_render_state(18, 2).unwrap();
        device.set_render_state(41, 1).unwrap();
        let triangle = || TriangleDraw { topology: TriangleTopology::List, indices: None,
            vertices: [(0.0,0.0),(1.0,0.0),(0.0,1.0)].into_iter().map(|(x,y)| TlVertex {
                position: [x,y,0.5], rhw:1.0, diffuse:0xffffffff, specular:0, uv:[0.5,0.5]
            }).collect() };
        device.begin_scene().unwrap();
        device.set_render_state(1, alpha).unwrap();
        device.submit(&io, &crt, triangle()).unwrap();
        assert_eq!(device.get_render_state(21).unwrap(), 2);
        device.set_render_state(1, opaque).unwrap();
        device.submit(&io, &crt, triangle()).unwrap();
        let scene = device.end_scene().unwrap();
        assert_eq!(scene[0].state.texture_blend, MODULATE_TEXTURE_ALPHA);
        assert_eq!(scene[0].texture.as_ref().unwrap().rgba[3], 68);
        assert_eq!(scene[1].state.texture_blend, 2);
        assert_eq!(scene[1].state.color_key, 1);
        assert_eq!(scene[1].state.min_filter, 0x2601);
        assert_eq!(scene[1].state.mag_filter, 0x2601);
        assert_eq!(scene[1].texture.as_ref().unwrap().rgba, [255,0,0,255,0,0,0,0]);
    }

    #[test]
    fn keyed_argb1555_keeps_native_alpha_distinct_across_filter_changes(){
        let io=Memory(RefCell::new(vec![0,0,0x1f,0x80,0x00,0x7c,0xe0,0x83]));
        let mut crt=CrtState::default();
        crt.ddraw.surfaces.insert(1,DdrawSurface {
            width:3,height:1,pitch:6,bpp:16,pixels:2,
            pixel_format:DdrawPixelFormat{flags:0x41,bit_count:16,red_mask:0x7c00,
                green_mask:0x03e0,blue_mask:0x001f,alpha_mask:0x8000},
            caps:0,caps2:0,locked:false,lost:false,attached:vec![],palette:0,
            src_color_key:Some(0x801f),dest_color_key:None,is_primary:false,dc_count:0,
        });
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
        device.submit(&io,&crt,triangle()).unwrap();
        device.set_render_state(17,2).unwrap(); // linear mag
        device.submit(&io,&crt,triangle()).unwrap();
        device.set_render_state(17,1).unwrap();
        device.set_render_state(41,0).unwrap();
        device.submit(&io,&crt,triangle()).unwrap();
        let scene=device.end_scene().unwrap();
        assert_eq!(scene.len(),4);
        assert_eq!(scene[0].state.color_key,2);
        assert_eq!(scene[0].state.texture_blend,MODULATE_TEXTURE_ALPHA);
        assert_eq!(scene[0].texture.as_ref().unwrap().rgba,[0,0,0,0,255,0,0,1,0,255,0,255]);
        assert!(std::sync::Arc::ptr_eq(scene[0].texture.as_ref().unwrap(),scene[1].texture.as_ref().unwrap()));
        assert_eq!(scene[2].state.color_key,3);
        assert!(std::sync::Arc::ptr_eq(scene[0].texture.as_ref().unwrap(),scene[2].texture.as_ref().unwrap()));
        assert_eq!(scene[3].state.color_key,0);
        assert_eq!(scene[3].texture.as_ref().unwrap().rgba,[0,0,255,255,255,0,0,0,0,255,0,255]);
    }
