
    #[test]
    fn keyed_argb1555_filtered_shader_keeps_coverage_and_material_alpha_independent(){
        let triangle=|u,z,color|TriangleDraw{topology:TriangleTopology::List,indices:None,
            vertices:[(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter().map(|(x,y)|super::TlVertex{
                position:[x,y,z],rhw:1.0,diffuse:color,specular:0,uv:[u,0.5]
            }).collect()};
        let encoded=[255,0,0,1,0,255,0,255,0,0,0,0,0,0,255,255];
        let texture=Texture{id:101,width:4,height:1,rgba:&encoded};
        let mixed=triangle(0.25,0.25,0xffffffff);
        let edge=triangle(0.5,0.25,0xffffffff);
        let key=triangle(0.625,0.25,0xffffffff);
        let far=triangle(0.5,0.75,0xff0000ff);
        let opaque=RenderState::opaque(true);
        let nearest=RenderState{color_key:2,texture_blend:super::MODULATE_TEXTURE_ALPHA,..opaque};
        let filtered=RenderState{color_key:3,min_filter:0x2601,mag_filter:0x2601,..nearest};
        let mut target=Target::new(64,64).unwrap();
        let center=(32*64+32)*4;
        // Same immutable ID, different GPU representation.
        render_states(&mut target,&[(&mixed,Some(&texture),nearest)]).unwrap();
        let (pixels,_)=render_states(&mut target,&[(&mixed,Some(&texture),filtered),(&far,None,opaque)]).unwrap();
        let p=&pixels[center..center+4];
        assert!((125..=130).contains(&p[0]) && (125..=130).contains(&p[1]) &&
                p[2]==0 && (125..=130).contains(&p[3]),"{p:?}");
        let mixed_filter=RenderState{min_filter:0x2600,..filtered};
        let (pixels,_)=render_states(&mut target,&[(&edge,Some(&texture),mixed_filter)]).unwrap();
        let p=&pixels[center..center+4];
        assert_eq!(&p[..3],&[0,255,0]);
        assert!((125..=130).contains(&p[3]), "{p:?}"); // key coverage attenuates alpha
        let (pixels,_)=render_states(&mut target,&[(&key,Some(&texture),filtered),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[0,0,255,255]);
        let test=RenderState{alpha_test:1,alpha_ref:192,alpha_func:7,..filtered};
        let (pixels,_)=render_states(&mut target,&[(&mixed,Some(&texture),test),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[0,0,255,255]);
        let zero=triangle(0.125,0.25,0xffffffff);
        let (pixels,_)=render_states(&mut target,&[(&zero,Some(&texture),nearest),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[255,0,0,0]);
    }

    #[test]
    fn keyed_masked_alpha_planes_shader_uses_full_alpha_precision(){
        let triangle=|u,z,color|TriangleDraw{topology:TriangleTopology::List,indices:None,
            vertices:[(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter().map(|(x,y)|super::TlVertex{
                position:[x,y,z],rhw:1.0,diffuse:color,specular:0,uv:[u,0.5]
            }).collect()};
        // RGBA coverage followed by the four original material alpha bytes.
        let planes=[0,0,0,0,255,0,0,255,0,255,0,255,0,0,255,255,0,0,1,128];
        let texture=Texture{id:102,width:4,height:1,rgba:&planes};
        let opaque=RenderState::opaque(true);
        let state=RenderState{color_key:4,texture_blend:super::MODULATE_TEXTURE_ALPHA,..opaque};
        let far=triangle(0.5,0.75,0xffffffff);
        let mut target=Target::new(64,64).unwrap();
        let center=(32*64+32)*4;
        for (u,expected) in [(0.125,[255,255,255,255]),(0.375,[255,0,0,0]),
                (0.625,[0,255,0,1]),(0.875,[0,0,255,128])]{
            let near=triangle(u,0.25,0xffffffff);
            let (pixels,_)=render_states(&mut target,&[(&near,Some(&texture),state),(&far,None,opaque)]).unwrap();
            assert_eq!(&pixels[center..center+4],&expected);
        }
        let filtered=RenderState{min_filter:0x2601,mag_filter:0x2601,..state};
        let at=triangle(0.75,0.25,0xffffffff);
        let (pixels,_)=render_states(&mut target,&[(&at,Some(&texture),filtered)]).unwrap();
        let p=&pixels[center..center+4];
        assert!(p[0]==0 && (125..=130).contains(&p[1]) && (125..=130).contains(&p[2])
            && (62..=67).contains(&p[3]),"{p:?}");
    }

    #[test]
    fn alpha_rejection_and_vertex_fog_reach_shader() {
        use super::{DevicePrototype,TlVertex};
        let triangle = TriangleDraw { topology: TriangleTopology::List,
            vertices: [(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter().map(|(x,y)| TlVertex {
                position: [x,y,0.5], rhw: 1.0, diffuse: 0x40ff0000, specular: 0, uv: [0.0,0.0]
            }).collect(), indices: None };
        let mut device = DevicePrototype::default();
        device.set_render_state(15,1).unwrap();
        device.set_render_state(24,128).unwrap();
        device.set_render_state(25,5).unwrap();
        let mut target = Target::new(64,64).unwrap();
        let center = (32*64+32)*4;
        let (pixels,_) = render_states(&mut target,&[(&triangle,None,device.state)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[0,0,0,255]);
        device.set_render_state(15,0).unwrap();
        device.set_render_state(28,1).unwrap();
        device.set_render_state(34,0x0000ff).unwrap();
        let (pixels,_) = render_states(&mut target,&[(&triangle,None,device.state)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[0,0,255,64]);
    }
