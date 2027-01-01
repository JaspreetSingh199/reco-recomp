
    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn nonuniform_depth_seed_preserves_per_pixel_occlusion_and_clear_order(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(16u32,8u32,32u32);
        let (color_addr,depth_addr)=(0x100u32,0x2000u32);
        test_fill_guest_rgb565(&mut io,color_addr,width,height,pitch,0x07e0);
        let depth_pitch=pitch+4;
        // Different values in both axes detect orientation and row-padding bugs.
        for y in 0..height {
            let mut row=vec![0xaa;depth_pitch as usize];
            for x in 0..width {
                let value=if (x+y)%2==0 {0x4000u16}else{0xc000u16};
                row[x as usize*2..x as usize*2+2].copy_from_slice(&value.to_le_bytes());
            }
            io.write_bytes(depth_addr+y*depth_pitch,&row).unwrap();
        }
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,color_addr);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,depth_pitch,depth_addr));
        let full=TransferRect{x:0,y:0,width,height};
        let part=TransferRect{x:2,y:1,width:4,height:4};
        let reset=TransferRect{x:4,y:3,width:2,height:2};
        let cmd=|clip,flags,color|SceneDraw {
            draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(clip),clear:Some((flags,color)),
        };
        let scene=vec![cmd(part,1,0xffff0000),cmd(reset,2,0),SceneDraw{
            draw:TriangleDraw{topology:TriangleTopology::Strip,indices:None,vertices:vec![
                TlVertex{position:[0.0,0.0,0.5],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,0.0,0.5],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[0.0,8.0,0.5],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,8.0,0.5],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
            ]},state:RenderState::opaque(true),texture:None,clip:Some(part),clear:None,
        }];
        let (rect,mixed)=scene_draw_region(&scene,full,None).unwrap();
        let mut retained=None;
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&scene,rect,
            0xff000000,0,None,mixed,true).unwrap();
        for y in 0..height {
            for x in 0..width {
                let expected=if x<2 || x>=6 || y<1 || y>=5 {0x07e0}
                    else if (x>=4 && y>=3) || (x+y)%2==1 {0x001f}else{0xf800};
                let bytes=io.read_bytes(color_addr+(y*pitch+x)*2,2).unwrap();
                assert_eq!(u16::from_le_bytes([bytes[0],bytes[1]]),expected,"pixel {x},{y}");
            }
        }
    }

    #[test]
    fn depth_clear_writeback_only_publishes_known_suffix_and_keeps_padding(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(8u32,4u32,20u32);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,16,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,0x2000));
        let original=vec![0x44;pitch as usize*height as usize];
        io.write_bytes(0x2000,&original).unwrap();
        let full=TransferRect{x:0,y:0,width,height};
        let left=TransferRect{x:0,y:0,width:2,height};
        let right=TransferRect{x:4,y:1,width:3,height:2};
        let cmd=|clip,flags|SceneDraw {
            draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(clip),clear:Some((flags,0)),
        };
        let draw=SceneDraw {
            draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(true),texture:None,clip:Some(full),clear:None,
        };
        let mut scene=vec![cmd(left,2),draw,cmd(right,3),cmd(left,1)];
        let target=&crt.ddraw.surfaces[&1];
        let plan=depth_clear_writeback_plan(&io,&crt,target,&scene,full,2,Some(full)).unwrap().unwrap();
        assert_eq!(plan.rects,vec![right]);
        plan.commit(&mut io).unwrap();
        let mut expected=original.clone();
        for y in 1..3 {
            let at=y*pitch as usize+8;
            expected[at..at+6].fill(0xff);
        }
        assert_eq!(io.read_bytes(0x2000,expected.len()).unwrap(),expected);
        // No trailing reset: never claim to know rasterized Z.
        scene.truncate(2);
        assert!(depth_clear_writeback_plan(&io,&crt,target,&scene,full,2,Some(full)).unwrap().is_none());
        // A non-depth-writing draw cannot invalidate the exact reset.
        scene[1].state.depth_write=0;
        let plan=depth_clear_writeback_plan(&io,&crt,target,&scene,full,0,None).unwrap().unwrap();
        assert_eq!(plan.rects,vec![left]);
        plan.commit(&mut io).unwrap();
        for y in 0..height as usize {expected[y*pitch as usize..y*pitch as usize+4].fill(0xff);}
        assert_eq!(io.read_bytes(0x2000,expected.len()).unwrap(),expected);
        crt.ddraw.surfaces.get_mut(&2).unwrap().locked=true;
        assert!(depth_clear_writeback_plan(&io,&crt,&crt.ddraw.surfaces[&1],&scene,full,0,None).is_err());
        assert_eq!(io.read_bytes(0x2000,expected.len()).unwrap(),expected);
    }

    #[test]
    fn depth_clear_writeback_preserves_known_regions_around_later_depth_draw(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(8u32,4u32,20u32);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,16,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,0x2000));
        let original=vec![0x44;pitch as usize*height as usize];
        io.write_bytes(0x2000,&original).unwrap();
        let full=TransferRect{x:0,y:0,width,height};
        let center=TransferRect{x:2,y:1,width:4,height:2};
        let draw=SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(true),texture:None,clip:Some(center),clear:None};
        let plan=depth_clear_writeback_plan(&io,&crt,&crt.ddraw.surfaces[&1],&[draw],full,2,Some(full)).unwrap().unwrap();
        assert_eq!(plan.rects.len(),4);
        plan.commit(&mut io).unwrap();
        for y in 0..height{for x in 0..pitch{
            let expected=if x>=width*2 || ((1..3).contains(&y)&&(4..12).contains(&x)){0x44}else{0xff};
            assert_eq!(io.read_bytes(0x2000+y*pitch+x,1).unwrap(),[expected],"byte {x},{y}");
        }}
        // A disjoint viewport draw cannot invalidate a known clear, while
        // a full-cover write never publishes stale depth.
        let mut out=Vec::new();
        let left=TransferRect{x:0,y:0,width:2,height};
        append_known_depth_clear(&mut out,left,Some(center));
        assert_eq!(out,[left]);
        out.clear();
        append_known_depth_clear(&mut out,left,Some(full));
        assert!(out.is_empty());
    }

    #[test]
    fn depth_clear_writeback_preserves_gap_between_disjoint_views(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(12u32,4u32,28u32);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,24,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,0x2000));
        io.write_bytes(0x2000,&vec![0x44;(pitch*height) as usize]).unwrap();
        let full=TransferRect{x:0,y:0,width,height};
        let left=TransferRect{x:0,y:0,width:3,height};
        let right=TransferRect{x:9,y:0,width:3,height};
        let draw=|clip|SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(true),texture:None,clip:Some(clip),clear:None};
        let plan=depth_clear_writeback_plan(&io,&crt,&crt.ddraw.surfaces[&1],
            &[draw(left),draw(right)],full,2,Some(full)).unwrap().unwrap();
        assert_eq!(plan.rects,vec![TransferRect{x:3,y:0,width:6,height}]);
        plan.commit(&mut io).unwrap();
        for y in 0..height{for x in 0..pitch{
            assert_eq!(io.read_bytes(0x2000+y*pitch+x,1).unwrap(),
                [if (6..18).contains(&x){0xff}else{0x44}]);
        }}
        // More distinct clips than the bounded tracker can retain:
        // conservatively subtract their union bounds, never expose a draw.
        let mut writes=LaterDepthWrites::new();
        let many=TransferRect{x:0,y:0,width:40,height:1};
        for x in (0..18).step_by(2){writes.add(TransferRect{x,y:0,width:1,height:1});}
        assert!(writes.collapsed);
        let mut rects=Vec::new();
        writes.append_clear(&mut rects,many);
        assert_eq!(rects,[TransferRect{x:17,y:0,width:23,height:1}]);
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn explicit_depth_clear_survives_next_end_scene_import(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(8u32,4u32,16u32);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,0x2000));
        test_fill_guest_rgb565(&mut io,0x100,width,height,pitch,0x07e0);
        test_fill_guest_depth(&mut io,0x2000,width,height,pitch,0x4000);
        let full=TransferRect{x:0,y:0,width,height};
        let part=TransferRect{x:1,y:1,width:3,height:2};
        let cmd=SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(part),clear:Some((2,0))};
        let mut retained=None;
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&[cmd],part,0xff000000,
            0,None,false,false).unwrap();
        assert_eq!(io.read_bytes(0x100,64).unwrap(),0x07e0u16.to_le_bytes().repeat(32));
        let v=|x,y|TlVertex{position:[x,y,0.5],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0]};
        let draw=SceneDraw {draw:TriangleDraw{topology:TriangleTopology::Strip,
            vertices:vec![v(0.0,0.0),v(8.0,0.0),v(0.0,4.0),v(8.0,4.0)],indices:None},
            state:RenderState::opaque(true),texture:None,clip:Some(full),clear:None};
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&[draw],full,0xff0000ff,
            1,Some(full),false,true).unwrap();
        for y in 0..height {for x in 0..width {
            let bytes=io.read_bytes(0x100+(y*pitch+x*2),2).unwrap();
            let expected=if (1..4).contains(&x)&&(1..3).contains(&y){0xf800}else{0x001f};
            assert_eq!(u16::from_le_bytes([bytes[0],bytes[1]]),expected,"{x},{y}");
        }}
    }

    #[test]
    fn raster_depth16_readback_preserves_outside_and_padding(){
        let mut bytes=vec![0xaa;36];
        let rect=TransferRect{x:1,y:1,width:3,height:2};
        let samples=[0x4001,0x4002,0x4003,0x8001,0x8002,0x8003];
        merge_depth16_region(&mut bytes,12,5,3,rect,&samples).unwrap();
        for y in 0..3 {for x in 0..6 {
            let at=y*12+x*2;
            let expected=match (y,x){
                (1,1..=3)=>0x8000+x as u16,
                (2,1..=3)=>0x4000+x as u16,
                _=>0xaaaa,
            };
            assert_eq!(u16::from_le_bytes([bytes[at],bytes[at+1]]),expected);
        }}
        let before=bytes.clone();
        assert!(merge_depth16_region(&mut bytes,12,5,3,rect,&samples[..5]).is_err());
        assert_eq!(bytes,before);
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn raster_depth16_readback_preserves_occlusion_across_scenes_when_supported(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(8u32,4u32,20u32);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,0x2000));
        test_fill_guest_depth(&mut io,0x2000,width,height,pitch,0xffff);
        for y in 0..height{io.write_bytes(0x2000+y*pitch+width*2,&[0xaa;4]).unwrap();}
        let full=TransferRect{x:0,y:0,width,height};
        let part=TransferRect{x:1,y:1,width:3,height:2};
        let draw=|z,color,clip| {
            let v=|x,y|TlVertex{position:[x,y,z],rhw:1.0,diffuse:color,specular:0,uv:[0.0,0.0]};
            SceneDraw{draw:TriangleDraw{topology:TriangleTopology::Strip,
                vertices:vec![v(0.0,0.0),v(8.0,0.0),v(0.0,4.0),v(8.0,4.0)],indices:None},
                state:RenderState::opaque(true),texture:None,clip:Some(clip),clear:None}
        };
        let mut retained=None;
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&[draw(0.25,0xffff0000,part)],part,
            0xff000000,3,Some(part),false,false).unwrap();
        if !retained.as_ref().unwrap().can_read_depth16(){
            eprintln!("exact depth16 readback unavailable on this EGL target");
            return;
        }
        for y in 0..height{for x in 0..pitch/2{
            let b=io.read_bytes(0x2000+y*pitch+x*2,2).unwrap();
            let expected=if x>=width{0xaaaa}else if (1..4).contains(&x)&&(1..3).contains(&y){0x4000}else{0xffff};
            assert_eq!(u16::from_le_bytes([b[0],b[1]]),expected,"{x},{y}");
        }}
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&[draw(0.5,0xff00ff00,full)],full,
            0xff0000ff,1,Some(full),false,true).unwrap();
        for y in 0..height{for x in 0..width{
            let b=io.read_bytes(0x100+y*pitch+x*2,2).unwrap();
            assert_eq!(u16::from_le_bytes([b[0],b[1]]),
                if (1..4).contains(&x)&&(1..3).contains(&y){0x001f}else{0x07e0},"{x},{y}");
        }}
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn ordinary_single_viewport_imports_existing_nonuniform_guest_depth(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(8u32,4u32,16u32);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,0x2000));
        test_fill_guest_rgb565(&mut io,0x100,width,height,pitch,0x001f);
        test_fill_guest_depth(&mut io,0x2000,width,height,pitch,0x4000);
        for y in 0..height{for x in 0..width{
            if (x+y)%2==1{io.write_bytes(0x2000+y*pitch+x*2,&0xc000u16.to_le_bytes()).unwrap();}
        }}
        let full=TransferRect{x:0,y:0,width,height};
        let v=|x,y|TlVertex{position:[x,y,0.5],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0]};
        let draw=SceneDraw{draw:TriangleDraw{topology:TriangleTopology::Strip,
            vertices:vec![v(0.0,0.0),v(8.0,0.0),v(0.0,4.0),v(8.0,4.0)],indices:None},
            state:RenderState::opaque(true),texture:None,clip:Some(full),clear:None};
        let mut retained=None;
        // Ordinary path: no explicit clear, no mixed viewport, no special
        // preservation flag. Guest depth still controls occlusion.
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&[draw],full,0xff0000ff,
            0,None,false,false).unwrap();
        for y in 0..height{for x in 0..width{
            let bytes=io.read_bytes(0x100+y*pitch+x*2,2).unwrap();
            assert_eq!(u16::from_le_bytes([bytes[0],bytes[1]]),
                if (x+y)%2==0 {0x001f}else{0xf800},"{x},{y}");
        }}
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn flush_rejects_busy_attached_depth_without_writeback(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(16u32,8u32,32u32);
        let (color_addr,depth_addr)=(0x100u32,0x2000u32);
        test_fill_guest_rgb565(&mut io,color_addr,width,height,pitch,0x07e0);
        test_fill_guest_depth(&mut io,depth_addr,width,height,pitch,0x8000);
        io.write_bytes(depth_addr+2,&0x4000u16.to_le_bytes()).unwrap();
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,color_addr);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,depth_addr));
        crt.ddraw.surfaces.get_mut(&2).unwrap().locked=true;
        let full=TransferRect{x:0,y:0,width,height};
        let part=TransferRect{x:2,y:1,width:4,height:3};
        let scene=[SceneDraw{
            draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(part),clear:Some((1,0xffff0000)),
        }];
        let (rect,mixed)=scene_draw_region(&scene,full,None).unwrap();
        let mut retained=None;
        let result=super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,
            &scene,rect,0xff000000,0,None,mixed,true);
        assert!(result.is_err());
        for y in 1..4 {
            for x in 2..6 {
                let bytes=io.read_bytes(color_addr+(y*pitch+x)*2,2).unwrap();
                assert_eq!(u16::from_le_bytes([bytes[0],bytes[1]]),0x07e0);
            }
        }
    }

    #[test]
    fn surface_pin_plan_deduplicates_and_waits_for_acknowledgment() {
        let mut registry=ObjectRegistry::default();
        let a=registry.insert(None,ObjectPayload::Texture { surface:16 }).unwrap();
        let b=registry.insert(None,ObjectPayload::Texture { surface:16 }).unwrap();
        let mut pins=SurfacePins::default();
        assert_eq!(pins.plan(&registry),(vec![16],vec![]));
        assert_eq!(pins.plan(&registry),(vec![16],vec![]));
        pins.acquired(16).unwrap();
        assert!(pins.acquired(16).is_err());
        registry.release(a).unwrap();
        assert_eq!(pins.plan(&registry),(vec![],vec![]));
        registry.release(b).unwrap();
        assert_eq!(pins.plan(&registry),(vec![],vec![16]));
        pins.released(16).unwrap();
        assert!(pins.released(16).is_err());
        assert_eq!(pins.plan(&registry),(vec![],vec![]));
    }

    #[test]
    fn candidate_caps_wire_sizes_and_limits() {
        let caps=PrototypeCapabilities::conservative().constrain_texture_size(1024).unwrap();
        for size in [172,204,252] {
            let bytes=caps.encode_device_desc(size).unwrap();
            let word=|i:usize|u32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap());
            assert_eq!(bytes.len(),size as usize);
            assert_eq!(word(0),size);
            assert_eq!(word(3),0x440);
            assert_eq!(word(11),56);
            assert_eq!(word(25),56);
            assert_eq!(word(39),0x400);
            assert_eq!(word(42),65535);
            if size>=204 { assert_eq!(word(45),1024); assert_eq!(word(46),1024); }
        }
        assert!(caps.encode_device_desc(173).is_err());
        assert!(!caps.hardware_enumeration);
    }

    #[test]
    fn legacy_stats_wire_layout_saturates_counts() {
        let stats=SubmissionStats { scenes:2,draws:3,vertices:u64::MAX,triangles:7 };
        let bytes=stats.encode_legacy();
        let words:Vec<u32>=bytes.chunks_exact(4).map(|v|u32::from_le_bytes(v.try_into().unwrap())).collect();
        assert_eq!(words,[24,7,0,0,0,u32::MAX]);
    }

    #[test]
    fn retirement_removes_cascaded_identities_even_if_free_fails() {
        let mut adapter=GuestAdapter::new([0x1000,0x2000,0x3000,0x4000,0x5000]).unwrap();
        let root=adapter.registry.create_root().unwrap();
        let viewport=adapter.registry.create_viewport(root).unwrap();
        for (id,ptr,table) in [(root,16,32),(viewport,64,80)] {
            adapter.pointers.insert(ptr,id);
            adapter.reverse.insert(id,ptr);
            adapter.allocations.insert(id,(ptr,table));
        }
        let mut io=Memory::default();
        adapter.registry.release(root).unwrap();
        adapter.prune(&mut io);
        assert_eq!(adapter.published_objects(),2);
        adapter.registry.release(viewport).unwrap();
        adapter.prune(&mut io);
        assert_eq!(adapter.published_objects(),0);
        assert_eq!(adapter.retirement_failures(),4);
        assert!(adapter.resolve(16,ObjectKind::Direct3D).is_err());
        assert!(adapter.resolve(64,ObjectKind::Viewport).is_err());
        adapter.prune(&mut io);
        assert_eq!(adapter.retirement_failures(),4);
    }

    #[test]
    fn screen_winding_maps_to_gl_cull_faces() {
        let mut device=DevicePrototype::default();
        device.set_render_state(22,2).unwrap();
        assert_eq!(device.state.cull,0x0405);
        device.set_render_state(22,3).unwrap();
        assert_eq!(device.state.cull,0x0404);
    }

    #[test]
    fn submission_stats_count_only_completed_batches() {
        let mut device=DevicePrototype::default();
        device.begin_scene().unwrap();
        device.abort_scene();
        assert_eq!(device.submission_stats(),SubmissionStats::default());
        device.begin_scene().unwrap();
        device.end_scene().unwrap();
        assert_eq!(device.submission_stats().scenes,1);
        assert_eq!(device.submission_stats().draws,0);
        assert!(device.end_scene().is_err());
        assert_eq!(device.submission_stats().scenes,1);
    }

    #[test]
    fn render_state_guest_values_roundtrip() {
        let mut device = DevicePrototype::default();
        for (kind,value) in [(3,2),(7,1),(14,0),(15,1),(17,2),(18,1),(19,5),(20,6),(22,3),(23,4),(24,127),(25,7),(27,1),(28,1),(34,0x123456),(35,0),(41,1),(44,1),(45,3)] {
            device.set_render_state(kind,value).unwrap();
            assert_eq!(device.get_render_state(kind).unwrap(),value);
        }
        assert!(device.get_render_state(3).is_err());
        assert!(device.get_render_state(999).is_err());
    }

    #[test]
    fn color_key_state_rejects_invalid_values() {
        let mut device = DevicePrototype::default();
        assert_eq!(device.state.color_key,0);
        device.set_render_state(41,1).unwrap();
        assert!(device.set_render_state(41,2).is_err());
        assert_eq!(device.state.color_key,1);
        device.set_render_state(41,0).unwrap();
        assert_eq!(device.state.color_key,0);
    }

    #[test]
    fn region_transfer_preserves_surrounding_pixels_and_padding() {
        let mut output = [0xaa;16];
        let rgba = [255,0,0,255,0,255,0,255,0,0,255,255,255,255,255,255];
        let rect = TransferRect { x:1,y:0,width:1,height:1 };
        merge_rgb565_region(&mut output,8,2,2,&rgba,rect).unwrap();
        assert_eq!(&output[..4],&[0xaa,0xaa,0xff,0xff]);
        assert!(output[4..].iter().all(|&b| b==0xaa));
        let before = output;
        assert!(merge_rgb565_region(&mut output,8,2,2,&rgba,TransferRect { x:u32::MAX,..rect }).is_err());
        assert_eq!(output,before);
        assert!(merge_rgb565_region(&mut output,8,2,2,&rgba[..15],rect).is_err());
        assert_eq!(output,before);
    }

    #[test]
    fn capability_contract_only_narrows_host_limits() {
        let caps = PrototypeCapabilities::conservative();
        assert!(!caps.hardware_enumeration);
        assert!(!caps.mipmaps);
        assert_eq!(caps.constrain_texture_size(8192).unwrap(),caps);
        let limited = caps.constrain_texture_size(1024).unwrap();
        assert!(limited.validate_texture(1024,1024).is_ok());
        assert!(limited.validate_texture(1025,1).is_err());
        assert!(limited.validate_texture(0,1).is_err());
        assert!(caps.constrain_texture_size(0).is_err());
    }

    #[test]
    fn adapter_hresult_values_are_explicit() {
        assert_eq!(AdapterRejection::NullPointer.hresult(),0x80004003);
        assert_eq!(AdapterRejection::NoInterface.hresult(),0x80004002);
        assert_eq!(AdapterRejection::InvalidArgument.hresult(),0x80070057);
        assert_eq!(AdapterRejection::NoAggregation.hresult(),0x80040110);
    }

    #[test]
    fn packed_load_preserves_padding_and_preflights_lengths() {
        let source = [1,2,3,4,99,99,5,6,7,8];
        let mut dst = [0xaa;12];
        copy_packed_rows(&source,6,&mut dst,8,4,2).unwrap();
        assert_eq!(dst,[1,2,3,4,0xaa,0xaa,0xaa,0xaa,5,6,7,8]);
        let before = dst;
        assert!(copy_packed_rows(&source[..9],6,&mut dst,8,4,2).is_err());
        assert_eq!(dst,before);
    }
