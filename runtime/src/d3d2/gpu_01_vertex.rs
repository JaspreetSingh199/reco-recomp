    use super::{RenderState, SceneDraw, TriangleDraw, TriangleTopology};
    use std::ffi::{c_char, CStr};

    #[repr(C)]
    struct Vertex {
        x: f32,
        y: f32,
        z: f32,
        rhw: f32,
        color: [u8; 4],
        uv: [f32; 2],
        fog_factor: f32,
    }

    #[repr(C)]
    struct Draw {
        vertices: *const Vertex,
        count: usize,
        indices: *const u16,
        index_count: usize,
        topology: i32,
        texture: *const u8,
        tex_width: i32,
        tex_height: i32,
        texture_id: u64,
        state: RenderState,
        clip: [i32;4],
        clear_flags:u32,
        clear_color:u32,
    }

    struct Texture<'a> { id: u64, width: u32, height: u32, rgba: &'a [u8] }

    extern "C" {
        fn recoil_d3d2_target_create(width: i32, height: i32, error: *mut c_char, error_size: usize) -> *mut std::ffi::c_void;
        fn recoil_d3d2_target_destroy(target: *mut std::ffi::c_void);
        fn recoil_d3d2_target_can_read_depth16(target: *const std::ffi::c_void) -> i32;
        fn recoil_d3d2_target_draw(
            target: *mut std::ffi::c_void,
            draws: *const Draw,
            draw_count: usize,
            clip_x: i32, clip_y: i32, clip_width: i32, clip_height: i32,
            clear_color: u32,
            clear_depth: f32,
            depth_seed: *const u16, depth_count: usize,
            rgba: *mut u8, depth_out:*mut u16, depth_out_count:usize, timings: *mut u64,
            error: *mut c_char,
            error_size: usize,
        ) -> i32;
    }

    pub fn draw(draw: &TriangleDraw, width: u32, height: u32) -> Result<(Vec<u8>, String), String> {
        draw_scene(&[draw], width, height, false)
    }

    // NonNull keeps the EGL context on its creating host thread.
    #[derive(Debug)]
    pub(super) struct Target {
        raw: std::ptr::NonNull<std::ffi::c_void>,
        width: u32,
        height: u32,
        clip: super::TransferRect,
        clear_color: u32,
        clear_depth: f32,
        depth_seed: Vec<u16>,
        depth_readback: Vec<u16>,
        readback: Vec<u8>,
    }
    impl Drop for Target {
        fn drop(&mut self) { unsafe { recoil_d3d2_target_destroy(self.raw.as_ptr()) } }
    }
    impl Target {
        pub(super) fn can_read_depth16(&self)->bool {
            unsafe { recoil_d3d2_target_can_read_depth16(self.raw.as_ptr())!=0 }
        }
        fn new(width: u32, height: u32) -> Result<Self, String> {
            if width == 0 || height == 0 || width > 4096 || height > 4096 { return Err("invalid test target dimensions".into()); }
            let mut error = [0i8; 256];
            let raw = unsafe { recoil_d3d2_target_create(width as i32, height as i32, error.as_mut_ptr(), error.len()) };
            let raw = std::ptr::NonNull::new(raw).ok_or_else(|| unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy().into_owned())?;
            Ok(Self { raw, width, height, clear_color:0xff000000, clear_depth:1.0, clip: super::TransferRect { x:0,y:0,width,height },depth_seed:Vec::new(),depth_readback:Vec::new(),readback:Vec::new() })
        }
    }
    // One context, clear and readback per synthetic scene, not per primitive.
    pub fn draw_scene(draws: &[&TriangleDraw], width: u32, height: u32, depth: bool) -> Result<(Vec<u8>, String), String> {
        let mut target = Target::new(width, height)?;
        render(&mut target, draws, depth)
    }
    fn render(target: &mut Target, draws: &[&TriangleDraw], depth: bool) -> Result<(Vec<u8>, String), String> {
        let submissions: Vec<_> = draws.iter().map(|&draw| (draw, None)).collect();
        render_textured(target, &submissions, depth)
    }
    fn render_textured(target: &mut Target, draws: &[(&TriangleDraw, Option<&Texture<'_>>)], depth: bool) -> Result<(Vec<u8>, String), String> {
        let submissions: Vec<_> = draws.iter().map(|&(draw, texture)| (draw, texture, RenderState::opaque(depth))).collect();
        render_states(target, &submissions)
    }
    fn render_states(target: &mut Target, draws: &[(&TriangleDraw, Option<&Texture<'_>>, RenderState)]) -> Result<(Vec<u8>, String), String> {
        render_states_clipped(target,draws,None,None)
    }
    #[test]
    fn depth16_readback_preserves_seed_samples_and_color_after_target_switch(){
        let mut target=Target::new(5,3).unwrap();
        if !target.can_read_depth16(){
            eprintln!("exact Z16 readback unavailable");
            return;
        }
        target.clip=super::TransferRect{x:1,y:1,width:3,height:2};
        target.clear_color=0xff123456;
        target.depth_seed=vec![0xffff,0xffff,0xffff,0xffff,0xffff,
            0xffff,1,255,256,0xffff,
            0xffff,32769,65534,0,0xffff];
        target.depth_readback.resize(6,0);
        let (rgba,_)=render_states_clipped(&mut target,&[],None,None).unwrap();
        if !target.can_read_depth16(){
            eprintln!("driver failed optional exact Z16 target probe");
            return;
        }
        assert_eq!(target.depth_readback,[32769,65534,0,1,255,256]);
        assert!(rgba.chunks_exact(4).all(|p|p==[0x12,0x34,0x56,0xff]));
        // A later seed replaces old values, including max-depth texels.
        // The clip has odd width, and the two rows deliberately differ.
        target.depth_seed[6..9].copy_from_slice(&[0xffff,2,0xffff]);
        target.depth_seed[11..14].copy_from_slice(&[1234,0xffff,43210]);
        let (rgba,_)=render_states_clipped(&mut target,&[],None,None).unwrap();
        assert_eq!(target.depth_readback,[1234,0xffff,43210,0xffff,2,0xffff]);
        assert!(rgba.chunks_exact(4).all(|p|p==[0x12,0x34,0x56,0xff]));
        // Switch back to an ordinary no-export scene. No depth packing
        // program, scissor, color mask or attached texture may leak.
        target.depth_seed.clear();target.depth_readback.clear();
        target.clear_color=0xffabcdef;
        let (rgba,_)=render_states_clipped(&mut target,&[],None,None).unwrap();
        assert!(rgba.chunks_exact(4).all(|p|p==[0xab,0xcd,0xef,0xff]));
    }
    #[test]
    fn depth16_readback_respects_nonwrites_keys_and_rect_clears(){
        let mut target=Target::new(8,4).unwrap();
        if !target.can_read_depth16(){
            assert!(std::env::var("RECOIL_D3D2_DEPTH_REPLAY").ok().as_deref()!=Some("1"),"forced D16 replay is unavailable");
            eprintln!("exact depth export unavailable");return;
        }
        let full=super::TransferRect{x:0,y:0,width:8,height:4};
        let left=super::TransferRect{x:0,y:0,width:4,height:4};
        let right=super::TransferRect{x:4,y:0,width:4,height:4};
        let quad=|z,diffuse| TriangleDraw{topology:TriangleTopology::Strip,indices:None,
            vertices:[(0.0,0.0),(8.0,0.0),(0.0,4.0),(8.0,4.0)].into_iter().map(|(x,y)|super::TlVertex{
                position:[x,y,z],rhw:1.0,diffuse,specular:0,uv:[0.5,0.5]}).collect()};
        let near=quad(0.25,0xffff0000);
        let no_write=quad(0.125,0xffffffff);
        let keyed=quad(0.0625,0xffffffff);
        let alpha_reject=quad(0.0625,0x000000ff);
        let far=quad(0.75,0xff0000ff);
        let dummy=TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None};
        let tex=Texture{id:0,width:1,height:1,rgba:&[0,0,0,0]};
        let base=RenderState::opaque(true);
        let draws=[(&near,None,base),(&no_write,None,RenderState{depth_write:0,..base}),
            (&keyed,Some(&tex),RenderState{color_key:1,..base}),
            (&alpha_reject,None,RenderState{alpha_test:1,alpha_ref:1,alpha_func:7,..base}),
            (&dummy,None,base),(&dummy,None,base),(&far,None,base)];
        let clips=[Some(full),Some(full),Some(full),Some(full),Some(left),Some(right),Some(full)];
        let clears=[None,None,None,None,Some((1,0xff00ff00)),Some((2,0)),None];
        target.depth_readback.resize(32,0);
        let (color,_)=render_states_clipped(&mut target,&draws,Some(&clips),Some(&clears)).unwrap();
        if !target.can_read_depth16(){
            assert!(std::env::var("RECOIL_D3D2_DEPTH_REPLAY").ok().as_deref()!=Some("1"),"forced D16 replay probe failed");
            eprintln!("driver failed exact depth probe");return;
        }
        assert_eq!(target.depth_readback.len(),32);
        for y in 0..4 {for x in 0..8{
            assert_eq!(target.depth_readback[y*8+x],if x<4{0x4000}else{0xbfff});
            let at=((3-y)*8+x)*4;
            assert_eq!(&color[at..at+4],if x<4{&[0,255,0,255]}else{&[0,0,255,255]});
        }}
        target.depth_readback.clear();
        let (normal,_)=render_states_clipped(&mut target,&draws,Some(&clips),Some(&clears)).unwrap();
        assert_eq!(normal,color);
    }
    // Result 2 means color succeeded but depth export did not. Retry only
    // when C has switched to an alternate exact mode; the same immutable
    // scene and seed are replayed before any guest framebuffer writeback.
    fn retry_depth_export(mut attempt:impl FnMut()->(i32,bool))->i32 {
        // NV direct -> OES packing -> D16 replay. Every alternate is
        // independently capability-gated; never loop after a color error.
        for _ in 0..2 {
            let (result,alternate)=attempt();
            if result!=2 || !alternate {return result;}
        }
        attempt().0
    }

    #[test]
    fn depth_export_retry_is_bounded_and_never_retries_color_failure(){
        let mut calls=0;
        assert_eq!(retry_depth_export(||{calls+=1;if calls==1{(2,true)}else{(1,false)}}),1);
        assert_eq!(calls,2);
        calls=0;
        assert_eq!(retry_depth_export(||{calls+=1;(2,true)}),2);
        assert_eq!(calls,3);
        calls=0;
        assert_eq!(retry_depth_export(||{calls+=1;if calls<3{(2,true)}else{(1,false)}}),1);
        assert_eq!(calls,3);
        calls=0;
        assert_eq!(retry_depth_export(||{calls+=1;(2,false)}),2);
        assert_eq!(calls,1);
        assert_eq!(retry_depth_export(||(0,true)),0);
    }

    fn render_states_clipped(target:&mut Target,draws:&[(&TriangleDraw,Option<&Texture<'_>>,RenderState)],clips:Option<&[Option<super::TransferRect>]>,clears:Option<&[Option<(u32,u32)>]>)->Result<(Vec<u8>,String),String>{
        if clips.is_some_and(|c|c.len()!=draws.len()) || clears.is_some_and(|c|c.len()!=draws.len()){return Err("draw clip count mismatch".into());}
        let (width, height) = (target.width, target.height);
        target.clip.validate(width,height)?;
        use crate::hw_profile::{self, Phase};
        let prepare_started = hw_profile::start();
        let mut storage = Vec::with_capacity(draws.len());
        let mut commands = Vec::with_capacity(draws.len());
        for (i,&(draw, texture, state)) in draws.iter().enumerate() {
        let clip=clips.and_then(|c|c[i]).unwrap_or(target.clip);
        clip.validate(width,height)?;
        if let Some((clear_flags,clear_color))=clears.and_then(|c|c[i]) {
            commands.push(Draw{vertices:std::ptr::null(),count:0,indices:std::ptr::null(),index_count:0,topology:0,texture:std::ptr::null(),tex_width:0,tex_height:0,texture_id:0,state,clip:[clip.x as i32,clip.y as i32,clip.width as i32,clip.height as i32],clear_flags,clear_color});
            continue;
        }
        if let Some(t) = texture {
            if (!t.width.is_power_of_two() || !t.height.is_power_of_two()) && (state.address_u != 0x812f || state.address_v != 0x812f) {
                return Err("GLES2 NPOT repeat unsupported by prototype".into());
            }
        }
        let (texture, tex_width, tex_height, texture_id) = match texture {
            Some(t) if t.width > 0 && t.height > 0 && t.width <= 4096 && t.height <= 4096 && t.rgba.len() == t.width as usize * t.height as usize * (if state.color_key==4 {5} else {4}) => (t.rgba.as_ptr(), t.width as i32, t.height as i32, t.id),
            Some(_) => return Err("invalid texture dimensions or data".into()),
            None => (std::ptr::null(), 0, 0, 0),
        };
        if draw.vertices.len() > 65_535 || draw.indices.as_ref().is_some_and(|v| v.len() > 65_535) {
            return Err("draw exceeds prototype limits".into());
        }
        let mut vertices = Vec::with_capacity(draw.vertices.len());
        for vertex in &draw.vertices {
            if !vertex.rhw.is_finite()
                || vertex.rhw <= 0.0
                || vertex.position.iter().any(|x| !x.is_finite())
                || vertex.uv.iter().any(|x| !x.is_finite())
                || !vertex.rhw.recip().is_finite()
            {
                return Err("invalid transformed vertex".into());
            }
            let color = vertex.diffuse;
            vertices.push(Vertex {
                x: vertex.position[0],
                y: vertex.position[1],
                z: vertex.position[2],
                rhw: vertex.rhw,
                uv: vertex.uv,
                fog_factor: ((vertex.specular >> 24) as u8) as f32 / 255.0,
                color: [
                    (color >> 16) as u8,
                    (color >> 8) as u8,
                    color as u8,
                    (color >> 24) as u8,
                ],
            });
        }
        if draw
            .indices
            .as_ref()
            .is_some_and(|indices| indices.iter().any(|&i| usize::from(i) >= vertices.len()))
        {
            return Err("index exceeds vertex count".into());
        }
        let (indices, count) = draw
            .indices
            .as_ref()
            .map_or((std::ptr::null(), 0), |v| (v.as_ptr(), v.len()));
        let topology = match draw.topology {
            TriangleTopology::Points => 0,
            TriangleTopology::Lines => 1,
            TriangleTopology::LineStrip => 3,
            TriangleTopology::List => 4,
            TriangleTopology::Strip => 5,
            TriangleTopology::Fan => 6,
        };
        commands.push(Draw { vertices: vertices.as_ptr(), count: vertices.len(), indices, index_count: count, topology, texture, tex_width, tex_height, texture_id, state, clip:[clip.x as i32,clip.y as i32,clip.width as i32,clip.height as i32],clear_flags:0,clear_color:0 });
        storage.push(vertices);
        }
        let mut pixels = std::mem::take(&mut target.readback);
        pixels.resize(width as usize * height as usize * 4,0);
        let mut error = [0i8; 256];
        hw_profile::end(Phase::Submit, prepare_started);
        let measured = hw_profile::start().is_some();
        let result = retry_depth_export(|| {
        let mut timings = [0; 3];
        let result = unsafe {
            recoil_d3d2_target_draw(
                target.raw.as_ptr(),
                commands.as_ptr(),
                commands.len(),
                target.clip.x as i32, target.clip.y as i32, target.clip.width as i32, target.clip.height as i32,
                target.clear_color,
                target.clear_depth,
                if target.depth_seed.is_empty(){std::ptr::null()}else{target.depth_seed.as_ptr()},
                target.depth_seed.len(),
                pixels.as_mut_ptr(),
                if target.depth_readback.is_empty(){std::ptr::null_mut()}else{target.depth_readback.as_mut_ptr()},
                target.depth_readback.len(),
                if measured { timings.as_mut_ptr() } else { std::ptr::null_mut() },
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if measured {
            for (phase, time) in [Phase::Upload, Phase::Draw, Phase::Readback].into_iter().zip(timings) {
                hw_profile::add(phase, time);
            }
        }

        (result,result==2 && target.can_read_depth16())
        });
        let message = unsafe { CStr::from_ptr(error.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        if result == 0 {
            // Never expose partial readback on failure.
            target.readback=pixels;
            return Err(message);
        }
        // A driver may advertise depth reads but reject the actual format.
        // Color succeeded; after any exact alternate also failed, the
        // caller falls back to the conservative known-clear plan.
        if result==2 {target.depth_readback.clear();}
        Ok((pixels, message))
    }

    fn render_queued(target: &mut Target, scene: &[SceneDraw]) -> Result<(Vec<u8>, String), String> {
        let textures: Vec<_> = scene.iter().map(|s| s.texture.as_ref().map(|t| Texture {
            id: t.id, width: t.width, height: t.height, rgba: &t.rgba
        })).collect();
        let draws: Vec<_> = scene.iter().zip(textures.iter()).map(|(s,t)| (&s.draw,t.as_ref(),s.state)).collect();
        let clips:Vec<_>=scene.iter().map(|s|s.clip).collect();
        let clears:Vec<_>=scene.iter().map(|s|s.clear).collect();
        render_states_clipped(target,&draws,Some(&clips),Some(&clears))
    }

    // The seed is a transient texture (id 0) so queued texture caching never
    // suppresses uploads after CPU writes. It cannot write depth or blend.
    fn render_seeded(target: &mut Target, scene: &[SceneDraw], rgba: &[u8]) -> Result<(Vec<u8>, String), String> {
        render_seeded_initial(target,scene,rgba,None)
    }
    fn render_seeded_initial(target: &mut Target, scene: &[SceneDraw], rgba: &[u8], initial:Option<(super::TransferRect,u32,u32)>) -> Result<(Vec<u8>,String),String> {
        let (width,height) = (target.width,target.height);
        let seed_texture = Texture { id: 0, width, height, rgba };
        let vertex = |x, y, u, v| super::TlVertex {
            position: [x,y,0.0], rhw: 1.0, diffuse: 0xffffffff,
            specular: 0, uv: [u,v],
        };
        let seed = super::TriangleDraw {
            topology: super::TriangleTopology::Strip,
            vertices: vec![vertex(0.0,0.0,0.0,0.0), vertex(width as f32,0.0,1.0,0.0),
                vertex(0.0,height as f32,0.0,1.0), vertex(width as f32,height as f32,1.0,1.0)],
            indices: None,
        };
        let textures: Vec<_> = scene.iter().map(|s| s.texture.as_ref().map(|t| Texture {
            id:t.id, width:t.width, height:t.height, rgba:&t.rgba
        })).collect();
        let empty=TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None};
        let mut draws = Vec::with_capacity(scene.len()+2);
        draws.push((&seed, Some(&seed_texture), RenderState {
            depth_write:0, texture_blend:1, ..RenderState::opaque(false)
        }));
        let mut clips=vec![None];
        let mut clears=vec![None];
        if let Some((rect,flags,color))=initial {
            draws.push((&empty,None,RenderState::opaque(false)));
            clips.push(Some(rect));
            clears.push(Some((flags,color)));
        }
        draws.extend(scene.iter().zip(textures.iter()).map(|(s,t)| (&s.draw,t.as_ref(),s.state)));
        clips.extend(scene.iter().map(|s|s.clip));
        clears.extend(scene.iter().map(|s|s.clear));
        render_states_clipped(target,&draws,Some(&clips),Some(&clears))
    }

    #[test]
    fn composition_seed_preserves_top_down_pixels_and_clip() {
        let mut target = Target::new(8,8).unwrap();
        let mut rgba = vec![0u8;8*8*4];
        for (i,p) in rgba.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(if i<32 { &[255,0,0,255] } else { &[0,0,255,255] });
        }
        target.clip = super::TransferRect {x:1,y:1,width:6,height:6};
        let (pixels,_) = render_seeded(&mut target,&[],&rgba).unwrap();
        let pixel = |x:usize,y:usize| &pixels[((7-y)*8+x)*4..((7-y)*8+x)*4+4];
        assert_eq!(pixel(2,2), &[255,0,0,255]);
        assert_eq!(pixel(2,5), &[0,0,255,255]);
        assert_eq!(pixel(0,0), &[0,0,0,255]);
        let (cleared,_) = render_queued(&mut target,&[]).unwrap();
        assert_eq!(&cleared[((7-2)*8+2)*4..((7-2)*8+2)*4+4], &[0,0,0,255]);
    }
