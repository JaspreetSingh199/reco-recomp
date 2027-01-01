    use super::*;
    use crate::dispatch::{DdrawPixelFormat, DdrawSurface};
    use std::cell::RefCell;

    #[derive(Default)]
    struct Memory(RefCell<Vec<u8>>);
    impl GuestIo for Memory {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            Ok(u32::from_le_bytes(
                self.read_bytes(address, 4)?.try_into().unwrap(),
            ))
        }
        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }
        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let mut data = self.0.borrow_mut();
            let dst = data
                .get_mut(address as usize..address as usize + bytes.len())
                .ok_or("unmapped")?;
            dst.copy_from_slice(bytes);
            Ok(())
        }
        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            self.0
                .borrow()
                .get(address as usize..address as usize + length)
                .map(|v| v.to_vec())
                .ok_or("unmapped".into())
        }
        fn allocate(&mut self, _: u32) -> Result<u32, String> {
            Err("unused".into())
        }
        fn allocate_aligned(&mut self, _: u32, _: u32) -> Result<u32, String> {
            Err("unused".into())
        }
        fn free(&mut self, _: u32) -> Result<(), String> {
            Err("unused".into())
        }
        fn allocation_size(&self, _: u32) -> Result<u32, String> {
            Err("unused".into())
        }
    }

    fn test_rgb565_surface(width:u32,height:u32,pitch:u32,pixels:u32)->DdrawSurface {
        DdrawSurface {
            width,height,pitch,pixels,bpp:16,
            pixel_format:DdrawPixelFormat {flags:0x40,bit_count:16,red_mask:0xf800,
                green_mask:0x07e0,blue_mask:0x001f,alpha_mask:0},
            caps:0,caps2:0,locked:false,lost:false,attached:vec![],palette:0,
            src_color_key:None,dest_color_key:None,is_primary:false,dc_count:0,
        }
    }
    fn test_depth_surface(width:u32,height:u32,pitch:u32,pixels:u32)->DdrawSurface {
        let mut surface=test_rgb565_surface(width,height,pitch,pixels);
        surface.caps=0x20000;
        surface.pixel_format=DdrawPixelFormat {flags:0,bit_count:16,red_mask:0,
            green_mask:0,blue_mask:0,alpha_mask:0};
        surface
    }

    #[test]
    fn attached_guest_depth_classifies_and_snapshots_supported_z_surface(){
        let mut io=Memory(RefCell::new(vec![0;0x600]));
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(4,2,8,0);
        let mut depth=test_depth_surface(4,2,12,0x100);
        crt.ddraw.surfaces.insert(1,target.clone());
        crt.ddraw.surfaces.insert(2,depth.clone());
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Default);
        let mut other=test_rgb565_surface(2,2,4,0);
        other.caps=0;
        crt.ddraw.surfaces.insert(3,other);
        target.attached=vec![3];
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Default);
        let mut uniform=Vec::new();
        for _ in 0..2 {
            uniform.extend_from_slice(&[0x00,0x80,0x00,0x80,0x00,0x80,0x00,0x80,0xaa,0xaa,0xaa,0xaa]);
        }
        io.write_bytes(0x100,&uniform).unwrap();
        target.attached=vec![2];
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),
            GuestDepthState::Uniform(f32::from(0x8000u16)/65535.0));
        io.write_bytes(0x100+2,&[0x00,0x40]).unwrap();
        io.write_bytes(0x100+12+6,&[0xff,0xff]).unwrap();
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Nonuniform);
        let mut samples=vec![1,2,3];
        assert_eq!(attached_guest_depth_snapshot(&io,&crt,&target,Some(&mut samples)).unwrap(),GuestDepthState::Nonuniform);
        assert_eq!(samples,vec![0x8000,0x4000,0x8000,0x8000,0x8000,0x8000,0x8000,0xffff]);
        io.write_bytes(0x100,&uniform).unwrap();
        assert_eq!(attached_guest_depth_snapshot(&io,&crt,&target,Some(&mut samples)).unwrap(),
            GuestDepthState::Uniform(f32::from(0x8000u16)/65535.0));
        assert!(samples.is_empty());
        crt.ddraw.surfaces.get_mut(&2).unwrap().bpp=24;
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        crt.ddraw.surfaces.get_mut(&2).unwrap().bpp=16;
        crt.ddraw.surfaces.get_mut(&2).unwrap().locked=true;
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        crt.ddraw.surfaces.get_mut(&2).unwrap().locked=false;
        crt.ddraw.surfaces.get_mut(&2).unwrap().dc_count=1;
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        crt.ddraw.surfaces.get_mut(&2).unwrap().dc_count=0;
        crt.ddraw.surfaces.get_mut(&2).unwrap().pitch=6;
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        crt.ddraw.surfaces.get_mut(&2).unwrap().pitch=12;
        target.width=0;
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        target.width=4;
        let mut second=test_depth_surface(4,2,8,0x140);
        second.attached.clear();
        crt.ddraw.surfaces.insert(4,second);
        target.attached=vec![2,4];
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        target.attached=vec![99];
        assert_eq!(attached_guest_depth(&io,&crt,&target).unwrap(),GuestDepthState::Unsupported);
        depth.pixels=0x1000;
        crt.ddraw.surfaces.insert(2,depth);
        target.attached=vec![2];
        assert!(attached_guest_depth(&io,&crt,&target).is_err());
    }

    #[test]
    fn initial_color_only_clear_requires_preservable_depth_and_orders_deferred_clear(){
        let mut d=DevicePrototype::default();
        let full=TransferRect{x:0,y:0,width:16,height:8};
        let part=TransferRect{x:2,y:1,width:5,height:3};
        assert_eq!(d.queue_viewport_clear(full,1,0xff00ff00,false),0x80004001);
        assert!(!d.preserve_guest_depth);
        assert_eq!(d.queue_viewport_rect_clears(full,&[part],1,0xffff0000,false),0x80004001);
        assert!(!d.preserve_guest_depth);
        assert!(d.pending_rects.is_empty());
        assert_eq!(d.queue_viewport_clear(full,1,0xff00ff00,true),0);
        assert_eq!(d.pending_clear_flags,1);
        assert_eq!(d.pending_clear_rect,Some(full));
        assert!(d.preserve_guest_depth);
        assert!(d.pending_rects.is_empty());
        assert_eq!(d.queue_viewport_clear(full,2,0,false),0);
        assert_eq!(d.pending_clear_flags,3);
        assert!(!d.preserve_guest_depth);
        d.abort_scene();
        assert_eq!(d.queue_viewport_rect_clears(full,&[part],1,0xffff0000,true),0);
        assert!(d.preserve_guest_depth);
        assert_eq!(d.pending_rects.len(),1);
        assert_eq!(d.pending_rects[0].clip,Some(part));
        assert_eq!(d.pending_rects[0].clear,Some((1,0xffff0000)));
        d.begin_scene().unwrap();
        assert!(d.pending_rects.is_empty());
        assert_eq!(d.queue_viewport_clear(full,1,0xff00ff00,true),0);
        let scene=d.end_scene().unwrap();
        assert_eq!(scene.len(),2);
        assert_eq!(scene[0].clip,Some(part));
        assert_eq!(scene[0].clear,Some((1,0xffff0000)));
        assert_eq!(scene[1].clip,Some(full));
        assert_eq!(scene[1].clear,Some((1,0xff00ff00)));
        assert_eq!(d.pending_clear_flags,0);
        assert_eq!(d.pending_clear_rect,None);
        assert!(!d.preserve_guest_depth);
        assert_eq!(d.queue_viewport_rect_clears(full,&[part],1,0xffff0000,true),0);
        d.begin_scene().unwrap();
        d.abort_scene();
        assert!(d.scene.is_none());
        assert!(d.pending_rects.is_empty());
        assert!(d.pending_rects.is_empty());
        assert_eq!(d.pending_clear_flags,0);
        assert_eq!(d.pending_clear_rect,None);
        assert!(!d.preserve_guest_depth);
        assert_eq!(d.queue_viewport_clear(full,1,0xff000000,false),0x80004001);
    }

    #[test]
    fn deferred_depth_clear_recognition_is_ordered_and_region_specific(){
        let mut d=DevicePrototype::default();
        let vp=TransferRect{x:0,y:0,width:16,height:8};
        let left=TransferRect{x:1,y:1,width:5,height:5};
        let inside=TransferRect{x:2,y:2,width:2,height:2};
        let right=TransferRect{x:10,y:1,width:4,height:4};
        assert_eq!(d.queue_viewport_rect_clears(vp,&[left],2,0,false),0);
        assert_eq!(d.queue_viewport_rect_clears(vp,&[inside,right],1,0xff00ff00,false),0x80004001);
        assert_eq!(d.pending_rects.len(),1);
        assert_eq!(d.queue_viewport_rect_clears(vp,&[inside],1,0xff00ff00,false),0);
        assert!(!d.preserve_guest_depth);
        d.begin_scene().unwrap();
        assert_eq!(d.queue_viewport_rect_clears(vp,&[right],1,0xffff0000,false),0x80004001);
        assert_eq!(d.queue_viewport_clear(vp,2,0,false),0);
        assert_eq!(d.queue_viewport_rect_clears(vp,&[right],1,0xffff0000,false),0);
        assert!(!d.preserve_guest_depth);
        let scene=d.end_scene().unwrap();
        assert_eq!(scene.iter().map(|s|s.clear.unwrap().0).collect::<Vec<_>>(),vec![2,1,2,1]);
        assert_eq!(d.queue_viewport_rect_clears(vp,&[inside],1,0,false),0x80004001);
        assert_eq!(d.queue_viewport_rect_clears(vp,&[left],2,0,false),0);
        d.abort_scene();
        assert_eq!(d.queue_viewport_rect_clears(vp,&[inside],1,0,false),0x80004001);
        // An earlier imported-depth dependency cannot be erased by a later reset.
        assert_eq!(d.queue_viewport_rect_clears(vp,&[inside],1,0,true),0);
        assert_eq!(d.queue_viewport_clear(vp,2,0,false),0);
        assert!(d.preserve_guest_depth);
    }
    #[test]
    fn live_main_view_draw_does_not_authorize_initial_rear_view_color_clear(){
        let mut d=DevicePrototype::default();
        let main=TransferRect{x:0,y:0,width:8,height:8};
        let rear=TransferRect{x:8,y:0,width:8,height:8};
        d.begin_scene().unwrap();
        d.scene.as_mut().unwrap().push(SceneDraw{
            draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(true),texture:None,clip:Some(main),clear:None});
        assert_eq!(d.queue_viewport_clear(rear,1,0xff123456,false),0x80004001);
        assert_eq!(d.scene.as_ref().unwrap().len(),1);
        assert_eq!(d.queue_viewport_clear(main,1,0xff123456,false),0);
        assert!(!d.preserve_guest_depth);
        assert_eq!(d.queue_viewport_clear(rear,1,0xff123456,true),0);
        assert!(d.preserve_guest_depth);
        assert_eq!(d.scene.as_ref().unwrap().len(),3);
        d.abort_scene();
        assert!(!d.preserve_guest_depth);
    }

    #[test]
    fn scene_abort_restores_last_completed_clear_color(){
        let mut d=DevicePrototype::default();
        let vp=TransferRect{x:0,y:0,width:16,height:8};
        assert_eq!(d.queue_viewport_clear(vp,3,0xff112233,false),0);
        d.begin_scene().unwrap();
        d.end_scene().unwrap();
        assert_eq!(d.clear_color,0xff112233);
        assert_eq!(d.queue_viewport_clear(vp,3,0xff445566,false),0);
        assert_eq!(d.queue_viewport_clear(vp,1,0xff778899,false),0);
        d.abort_scene();
        assert_eq!(d.clear_color,0xff112233);
        assert!(d.saved_clear_color.is_none());
        d.begin_scene().unwrap();
        assert_eq!(d.queue_viewport_clear(vp,3,0xff123456,false),0);
        d.abort_scene();
        assert_eq!(d.clear_color,0xff112233);
        assert_eq!(d.submission_stats().scenes,1);
    }
    #[test]
    fn abort_clears_initial_color_only_preservation_state(){
        let mut d=DevicePrototype::default();
        let full=TransferRect{x:0,y:0,width:16,height:8};
        assert_eq!(d.queue_viewport_clear(full,1,0xff00ff00,true),0);
        assert!(d.preserve_guest_depth);
        d.abort_scene();
        assert!(!d.preserve_guest_depth);
        assert_eq!(d.pending_clear_flags,0);
        assert_eq!(d.pending_clear_rect,None);
        assert!(d.pending_rects.is_empty());
        assert_eq!(d.queue_viewport_clear(full,1,0xff00ff00,false),0x80004001);
    }

    #[test]
    fn adapter_initial_color_only_clear_checks_attached_depth_and_partial_rects(){
        let mut io=Memory(RefCell::new(vec![0;0x2000]));
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(16,8,32,0x100);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(16,8,32,0x1000));
        io.write_bytes(0x1000,&0x8000u16.to_le_bytes().repeat(16*8)).unwrap();
        let mut adapter=GuestAdapter::new([0x1000,0x2000,0x3000,0x4000,0x5000]).unwrap();
        let root=adapter.registry.create_root().unwrap();
        let device_id=adapter.registry.create_device(&crt,root,1).unwrap();
        let viewport=adapter.registry.create_viewport(root).unwrap();
        let params=ViewportParameters{x:0,y:0,width:16,height:8,
            clip:[-1.0,1.0,2.0,2.0],min_z:0.0,max_z:1.0};
        adapter.registry.set_viewport_parameters(viewport,params).unwrap();
        adapter.registry.attach_viewport(device_id,viewport).unwrap();
        adapter.registry.set_current_viewport(&crt,device_id,viewport).unwrap();
        let vp_ptr=0x10000;
        adapter.pointers.insert(vp_ptr,viewport);
        let address=0x4000+12*4;
        let full=[vp_ptr,0,0,1];
        assert_eq!(adapter.invoke(&mut io,&crt,address,&full).unwrap(),0);
        {
            let device=adapter.registry.device_mut(device_id).unwrap();
            assert_eq!(device.pending_clear_flags,1);
            assert_eq!(device.pending_clear_rect,Some(TransferRect{x:0,y:0,width:16,height:8}));
            assert!(device.preserve_guest_depth);
            assert!(device.pending_rects.is_empty());
            device.abort_scene();
        }
        let rect_addr=0x1800;
        io.write_bytes(rect_addr,&[1,0,0,0,1,0,0,0,5,0,0,0,4,0,0,0]).unwrap();
        let partial=[vp_ptr,1,rect_addr,1];
        assert_eq!(adapter.invoke(&mut io,&crt,address,&partial).unwrap(),0);
        {
            let device=adapter.registry.device_mut(device_id).unwrap();
            assert_eq!(device.pending_clear_flags,0);
            assert_eq!(device.pending_clear_rect,None);
            assert!(device.preserve_guest_depth);
            assert_eq!(device.pending_rects.len(),1);
            assert_eq!(device.pending_rects[0].clip,
                Some(TransferRect{x:1,y:1,width:4,height:3}));
            assert_eq!(device.pending_rects[0].clear,Some((1,0xff000000)));
            device.abort_scene();
        }
        io.write_bytes(0x1000+2,&[0x00,0x40]).unwrap();
        assert_eq!(adapter.invoke(&mut io,&crt,address,&full).unwrap(),0);
        assert!(adapter.registry.device_mut(device_id).unwrap().preserve_guest_depth);
        adapter.registry.device_mut(device_id).unwrap().abort_scene();
        assert_eq!(adapter.invoke(&mut io,&crt,address,&partial).unwrap(),0);
        assert!(adapter.registry.device_mut(device_id).unwrap().preserve_guest_depth);
        adapter.registry.device_mut(device_id).unwrap().abort_scene();
        // A queued reset of exactly this rectangle makes the import unnecessary.
        assert_eq!(adapter.invoke(&mut io,&crt,address,&[vp_ptr,1,rect_addr,2]).unwrap(),0);
        assert_eq!(adapter.invoke(&mut io,&crt,address,&partial).unwrap(),0);
        {
            let device=adapter.registry.device_mut(device_id).unwrap();
            assert_eq!(device.pending_rects.len(),2);
            assert!(!device.preserve_guest_depth);
            device.begin_scene().unwrap();
            assert_eq!(device.scene.as_ref().unwrap().len(),2);
            device.abort_scene();
        }
        crt.ddraw.surfaces.get_mut(&2).unwrap().locked=true;
        assert_eq!(adapter.invoke(&mut io,&crt,address,&partial).unwrap(),0x80004001);
        crt.ddraw.surfaces.get_mut(&2).unwrap().locked=false;
        {
            let device=adapter.registry.device_mut(device_id).unwrap();
            assert_eq!(device.pending_clear_flags,0);
            assert_eq!(device.pending_clear_rect,None);
            assert!(!device.preserve_guest_depth);
            assert!(device.pending_rects.is_empty());
        }
        io.write_bytes(0x1000,&0x8000u16.to_le_bytes().repeat(16*8)).unwrap();
        crt.ddraw.surfaces.get_mut(&2).unwrap().bpp=24;
        assert_eq!(adapter.invoke(&mut io,&crt,address,&full).unwrap(),0x80004001);
        crt.ddraw.surfaces.get_mut(&2).unwrap().bpp=16;
        crt.ddraw.surfaces.get_mut(&1).unwrap().attached.clear();
        assert_eq!(adapter.invoke(&mut io,&crt,address,&full).unwrap(),0);
        let device=adapter.registry.device_mut(device_id).unwrap();
        assert_eq!(device.pending_clear_flags,1);
        assert!(device.preserve_guest_depth);
        device.abort_scene();
    }

    #[cfg(feature = "d3d2-gpu-test")]
    fn test_fill_guest_rgb565(io:&mut Memory,address:u32,width:u32,height:u32,pitch:u32,word:u16){
        let mut row=vec![0u8;pitch as usize];
        for x in 0..width as usize {
            row[x*2..x*2+2].copy_from_slice(&word.to_le_bytes());
        }
        for y in 0..height as usize {
            io.write_bytes(address+y*pitch,&row).unwrap();
        }
    }
    #[cfg(feature = "d3d2-gpu-test")]
    fn test_fill_guest_depth(io:&mut Memory,address:u32,width:u32,height:u32,pitch:u32,word:u16){
        let mut row=vec![0u8;pitch as usize];
        for x in 0..width as usize {
            row[x*2..x*2+2].copy_from_slice(&word.to_le_bytes());
        }
        for y in 0..height as usize {
            io.write_bytes(address+y*pitch,&row).unwrap();
        }
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn initial_partial_color_only_clear_preserves_outside_pixels_and_existing_depth(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(16u32,8u32,32u32);
        let (color_addr,depth_addr)=(0x100u32,0x2000u32);
        test_fill_guest_rgb565(&mut io,color_addr,width,height,pitch,0x07e0);
        test_fill_guest_depth(&mut io,depth_addr,width,height,pitch,0x8000);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,color_addr);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,depth_addr));
        let full=TransferRect{x:0,y:0,width,height};
        let part=TransferRect{x:2,y:1,width:4,height:3};
        let left=TransferRect{x:2,y:1,width:2,height:3};
        let right=TransferRect{x:4,y:1,width:2,height:3};
        let quad=|z,diffuse|TriangleDraw {
            topology:TriangleTopology::Strip,
            vertices:vec![
                TlVertex{position:[0.0,0.0,z],rhw:1.0,diffuse,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,0.0,z],rhw:1.0,diffuse,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[0.0,8.0,z],rhw:1.0,diffuse,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,8.0,z],rhw:1.0,diffuse,specular:0,uv:[0.0,0.0]},
            ],
            indices:None,
        };
        let clear=SceneDraw{
            draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(part),clear:Some((1,0xffff0000)),
        };
        let far=SceneDraw{draw:quad(0.8,0xff0000ff),state:RenderState::opaque(true),
            texture:None,clip:Some(left),clear:None};
        let near=SceneDraw{draw:quad(0.2,0xffffff00),state:RenderState::opaque(true),
            texture:None,clip:Some(right),clear:None};
        let scene=vec![clear,far,near];
        let (rect,mixed)=scene_draw_region(&scene,full,None).unwrap();
        assert_eq!(rect,part);
        assert!(mixed);
        let mut retained=None;
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&scene,rect,
            0xff000000,0,None,mixed,true).unwrap();
        let pixel=|x:u32,y:u32|{
            let bytes=io.read_bytes(color_addr+(y*pitch+x)*2,2).unwrap();
            u16::from_le_bytes([bytes[0],bytes[1]])
        };
        assert_eq!(pixel(1,1),0x07e0);
        assert_eq!(pixel(3,2),0xf800);
        assert_eq!(pixel(5,2),0xffe0);
        assert_eq!(pixel(10,5),0x07e0);
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn initial_full_color_only_clear_preserves_existing_depth_fast_path(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(16u32,8u32,32u32);
        let (color_addr,depth_addr)=(0x100u32,0x2000u32);
        test_fill_guest_rgb565(&mut io,color_addr,width,height,pitch,0x07e0);
        test_fill_guest_depth(&mut io,depth_addr,width,height,pitch,0x8000);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,color_addr);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,depth_addr));
        let full=TransferRect{x:0,y:0,width,height};
        let scene=vec![SceneDraw{
            draw:TriangleDraw{topology:TriangleTopology::Strip,indices:None,vertices:vec![
                TlVertex{position:[0.0,0.0,0.8],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,0.0,0.8],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[0.0,8.0,0.8],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,8.0,0.8],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0]},
            ]},
            state:RenderState::opaque(true),texture:None,clip:Some(full),clear:None,
        }];
        let (rect,mixed)=scene_draw_region(&scene,full,Some(full)).unwrap();
        assert_eq!(rect,full);
        assert!(!mixed);
        let mut retained=None;
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,&scene,rect,
            0xff0000ff,1,Some(full),mixed,true).unwrap();
        let pixel=|x:u32,y:u32|{
            let bytes=io.read_bytes(color_addr+(y*pitch+x)*2,2).unwrap();
            u16::from_le_bytes([bytes[0],bytes[1]])
        };
        for y in 0..height {
            for x in 0..width {
                assert_eq!(pixel(x,y),0x001f);
            }
        }
    }

    #[cfg(feature = "d3d2-gpu-test")]
    #[test]
    fn deferred_partial_color_clear_order_reaches_gpu_and_clears_depth_on_request(){
        let mut io=Memory(RefCell::new(vec![0;0x5000]));
        let (width,height,pitch)=(16u32,8u32,32u32);
        let (color_addr,depth_addr)=(0x100u32,0x2000u32);
        test_fill_guest_rgb565(&mut io,color_addr,width,height,pitch,0x07e0);
        test_fill_guest_depth(&mut io,depth_addr,width,height,pitch,0x8000);
        let mut crt=CrtState::default();
        let mut target=test_rgb565_surface(width,height,pitch,color_addr);
        target.attached=vec![2];
        crt.ddraw.surfaces.insert(1,target);
        crt.ddraw.surfaces.insert(2,test_depth_surface(width,height,pitch,depth_addr));
        let full=TransferRect{x:0,y:0,width,height};
        let part=TransferRect{x:2,y:1,width:4,height:3};
        let mut device=DevicePrototype::default();
        assert_eq!(device.queue_viewport_rect_clears(full,&[part],1,0xffff0000,true),0);
        assert_eq!(device.queue_viewport_clear(part,2,0,false),0);
        device.begin_scene().unwrap();
        device.scene.as_mut().unwrap().push(SceneDraw{
            draw:TriangleDraw{topology:TriangleTopology::Strip,indices:None,vertices:vec![
                TlVertex{position:[0.0,0.0,0.8],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,0.0,0.8],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[0.0,8.0,0.8],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
                TlVertex{position:[16.0,8.0,0.8],rhw:1.0,diffuse:0xff0000ff,specular:0,uv:[0.0,0.0]},
            ]},
            state:RenderState::opaque(true),texture:None,clip:Some(part),clear:None,
        });
        let scene=device.scene.as_ref().unwrap();
        let (rect,mixed)=scene_draw_region(scene,full,device.pending_clear_rect).unwrap();
        assert_eq!(rect,part);
        assert!(!mixed);
        assert!(device.preserve_guest_depth);
        let mut retained=None;
        super::gpu_test::flush_scene_region(&mut retained,&mut io,&crt,1,scene,rect,
            device.clear_color,device.pending_clear_flags,device.pending_clear_rect,
            mixed,device.preserve_guest_depth).unwrap();
        let scene=device.end_scene().unwrap();
        assert_eq!(scene.len(),3);
        assert_eq!(device.pending_clear_flags,0);
        assert!(!device.preserve_guest_depth);
        assert_eq!(device.pending_rects.len(),0);
        let pixel=|x:u32,y:u32|{
            let bytes=io.read_bytes(color_addr+(y*pitch+x)*2,2).unwrap();
            u16::from_le_bytes([bytes[0],bytes[1]])
        };
        assert_eq!(pixel(3,2),0x001f);
        assert_eq!(pixel(1,1),0x07e0);
        assert_eq!(pixel(10,5),0x07e0);
    }
