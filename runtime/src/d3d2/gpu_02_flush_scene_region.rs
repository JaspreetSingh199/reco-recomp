
    pub(super) fn flush_scene_region(
        retained: &mut Option<Target>,
        io: &mut dyn super::GuestIo,
        crt: &super::CrtState,
        destination: u32,
        scene: &[SceneDraw],
        rect: super::TransferRect,
        clear_color:u32,
        pending_clear_flags:u32,
        pending_clear_rect:Option<super::TransferRect>,
        mixed_viewports:bool,
        preserve_guest_depth:bool,
    ) -> Result<(), String> {
        let dst = crt.ddraw.surfaces.get(&destination).ok_or("unknown render target")?;
        if dst.lost || dst.locked || dst.dc_count != 0 { return Err("render target unavailable".into()); }
        let (width,height) = (dst.width,dst.height);
        rect.validate(width,height)?;
        let depth_writeback=super::depth_clear_writeback_plan(io,crt,dst,scene,rect,
            pending_clear_flags,pending_clear_rect)?;
        let gen = crt.ddraw.primary_copies;
        let trace = crate::dispatch::composition_trace_sample(gen, true);
        let region = (rect.x as i32, rect.y as i32, (rect.x + rect.width) as i32, (rect.y + rect.height) as i32);
        if trace {
            eprintln!("COMPOSITION stage=ENDSCENE gen={gen} target={destination:#010x} primary={:#010x} draws={} clear={clear_color:#x} clip={region:?}", crt.ddraw.primary, scene.len());
            crate::dispatch::composition_trace_surface(io, "ENDSCENE_BEFORE", gen, destination, dst, Some(region));
        }
        // Screen-space TL vertices retain full-target coordinates. The
        // selected viewport restricts rasterization and destination transfer.
        use crate::hw_profile::{self, Phase};
        let target_started = hw_profile::start();
        if retained.as_ref().is_none_or(|target| (target.width, target.height) != (width, height)) {
            *retained = Some(Target::new(width,height)?);
        }
        let target = retained.as_mut().unwrap();
        hw_profile::end(Phase::Target, target_started);
        let transfer_started = hw_profile::start();
        target.clip = rect;
        target.clear_color=clear_color;
        target.clear_depth=1.0;
        target.depth_seed.clear();
        target.depth_readback.clear();
        // Any scene without a complete initial depth reset must import
        // existing guest depth, including ordinary single-viewport draws.
        // Uniform depth still uses the scalar fast path (no allocation).
        // Nonuniform samples are seeded before ordered draws/clears.
        let leading_depth_reset=scene.first().is_some_and(|d|
            d.clear.is_some_and(|(flags,_)|flags&2!=0) &&
            super::clear_rect_contains(d.clip.unwrap_or(rect),rect));
        if !leading_depth_reset &&
            (mixed_viewports || super::scene_import_guest_depth(pending_clear_flags) || preserve_guest_depth) {
            match super::attached_guest_depth_snapshot(io,crt,dst,Some(&mut target.depth_seed))? {
                super::GuestDepthState::Uniform(depth)=>target.clear_depth=depth,
                super::GuestDepthState::Default|super::GuestDepthState::Nonuniform=>{},
                super::GuestDepthState::Unsupported if preserve_guest_depth || mixed_viewports =>
                    return Err("unsupported attached guest depth".into()),
                super::GuestDepthState::Unsupported=>{},
            }
        }
        // Read arbitrary rasterized depth only when the current target can
        // export exact 16-bit samples and a matching guest surface exists.
        // Mixed scenes have imported the initial Z for gaps (or reset the
        // entire region); single-viewport scenes share the same clip.
        let has_depth_draw=scene.iter().any(|d|d.clear.is_none() && d.state.depth!=0 && d.state.depth_write!=0);
        let exact_depth=if has_depth_draw && target.can_read_depth16(){
            match super::matching_guest_depth(crt,dst){
                Ok(Some((depth,size)))=>{
                    let color_end=u64::from(dst.pixels)+u64::from(dst.pitch)*u64::from(dst.height);
                    if u64::from(dst.pixels)<u64::from(depth.pixels)+size as u64 && u64::from(depth.pixels)<color_end {
                        return Err("attached depth aliases render target".into());
                    }
                    if io.read_bytes_view(depth.pixels,size)?.len()!=size {
                        return Err("unreadable attached depth for raster writeback".into());
                    }
                    let count=rect.width as usize*rect.height as usize;
                    target.depth_readback.try_reserve_exact(count).map_err(|_|"depth readback allocation failed")?;
                    target.depth_readback.resize(count,0);
                    Some((depth,size))
                },
                _=>None,
            }
        }else{None};
        let mode = std::env::var("RECOIL_D3D2_DIAGNOSTIC").unwrap_or_default();
        hw_profile::end(Phase::Transfer, transfer_started);
        let modern = super::modern_composition_resolution(std::env::var_os("RECOIL_RENDER_RESOLUTION").is_some(), width, height);
        // A leading partial clear cannot implicitly erase surrounding color,
        // even at legacy resolutions with only one clip.
        let preserve = mixed_viewports || (pending_clear_flags==0 && scene.first().is_some_and(|d|d.clear.is_some()))
            || super::scene_preserve_color(&mode, modern, pending_clear_flags);
        if trace {
            eprintln!("COMPOSITION stage=COLOR_LOAD gen={gen} preserve={preserve} explicit_flags={pending_clear_flags:#x} mode={mode}");
        }
        let (pixels,_) = if preserve {
            // Seed the GPU with the current guest color surface. Depth is
            // still cleared independently; the seed never writes depth.
            let (_, _, rgba) = super::surface_rgba_texture(io, crt, destination)?;
            let initial=if mixed_viewports && pending_clear_flags!=0 {
                pending_clear_rect.map(|r|(r,pending_clear_flags,clear_color))
            } else {None};
            render_seeded_initial(target,scene,&rgba,initial)?
        } else {
            render_queued(target,scene)?
        };
        if trace {
            // Quantize into the same top-down RGB565 representation as the
            // guest destination, so selected-region signatures compare exactly.
            // This is a diagnostic-only buffer; normal writeback stays unchanged.
            if width <= 4096 && height <= 4096 {
                let mut packed = vec![0; width as usize * height as usize * 2];
                let full = super::TransferRect { x:0, y:0, width, height };
                match super::merge_rgb565_region(&mut packed, width as usize * 2, width, height, &pixels, full) {
                    Ok(()) => crate::dispatch::composition_trace_pixels("GPU_READBACK_RGB565", gen, destination,
                        &packed, width as usize * 2, width, height, 16, Some(region)),
                    Err(e) => eprintln!("COMPOSITION stage=GPU_READBACK_RGB565 gen={gen} unavailable={e}"),
                }
            }
        }
        if std::env::var_os("RECOIL_PRESENT_TRACE").is_some() {
            let mut lo = [f32::INFINITY;3]; let mut hi = [f32::NEG_INFINITY;3];
            for v in scene.iter().flat_map(|s| s.draw.vertices.iter()) { for i in 0..3 { lo[i]=lo[i].min(v.position[i]); hi[i]=hi[i].max(v.position[i]); } }
            let states: std::collections::BTreeSet<_> = scene.iter().map(|s| (s.state.depth,s.state.depth_func,s.state.cull,s.state.alpha_test,s.state.blend)).collect();
            let colored = pixels.chunks_exact(4).filter(|p| p[0]!=0 || p[1]!=0 || p[2]!=0).count();
            eprintln!("D3D2_RASTER clip={},{},{}x{} depth_clear={} bounds={lo:?}..{hi:?} states={states:?} colored={colored} mode={mode}",rect.x,rect.y,rect.width,rect.height,target.clear_depth);
        }
        let transfer_started = hw_profile::start();
        super::write_rgb565_region(io,crt,destination,width,height,&pixels,rect)?;
        if let Some((depth,size))=exact_depth.filter(|_|!target.depth_readback.is_empty()) {
            io.update_bytes(depth.pixels,size,&mut |bytes|super::merge_depth16_region(bytes,
                depth.pitch as usize,width,height,rect,&target.depth_readback))?;
        }else if let Some(plan)=depth_writeback {plan.commit(io)?;}
        target.depth_readback.clear();
        hw_profile::end(Phase::Transfer, transfer_started);
        hw_profile::scene();
        if trace {
            crate::dispatch::composition_trace_surface(io, "ENDSCENE_AFTER_WRITEBACK", gen, destination, dst, Some(region));
        }
        // Optional local evidence: capture one GPU frame every 60 scenes.
        // Never publish these retail-derived pixels to the repository.
        if let Some(dir) = std::env::var_os("RECOIL_CAPTURE_DIR") {
            static SEQUENCE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n % 60 == 0 {
                let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
                for row in pixels.chunks_exact(width as usize * 4).rev() {
                    for p in row.chunks_exact(4) { ppm.extend_from_slice(&p[..3]); }
                }
                let path = std::path::PathBuf::from(dir).join(format!("gpu-{n:06}.ppm"));
                if let Err(e) = std::fs::write(&path, ppm) { eprintln!("GPU_CAPTURE failed: {e}"); }
                else { eprintln!("GPU_CAPTURE {}", path.display()); }
            }
        }
        if std::env::var_os("RECOIL_PRESENT_TRACE").is_some() {
            let hash = pixels.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619));
            eprintln!("D3D2_FRAME target={destination:#010x} primary={:#010x} size={width}x{height} draws={} hash={hash:08x}", crt.ddraw.primary, scene.len());
        }
        target.readback=pixels;
        Ok(())
    }

    pub(super) fn flush_scene(
        io: &mut dyn super::GuestIo,
        crt: &super::CrtState,
        destination: u32,
        scene: &[SceneDraw],
    ) -> Result<(), String> {
        let dst = crt.ddraw.surfaces.get(&destination).ok_or("unknown render target")?;
        if dst.lost || dst.locked || dst.dc_count != 0 { return Err("render target unavailable".into()); }
        let (width,height) = (dst.width,dst.height);
        let mut target = Target::new(width,height)?;
        let (pixels,_) = render_queued(&mut target,scene)?;
        super::write_rgb565_readback(io,crt,destination,width,height,&pixels)
    }

    // Explicit synchronous prototype transfer. No guest COM hooks yet.
    pub(super) fn render_surface(
        io: &mut dyn super::GuestIo,
        crt: &super::CrtState,
        source: u32,
        destination: u32,
        draw: &TriangleDraw,
    ) -> Result<(), String> {
        if source == destination { return Err("texture/render target alias".into()); }
        let (tw, th, rgba) = super::surface_rgba_texture(io, crt, source)?;
        let dst = crt.ddraw.surfaces.get(&destination).ok_or("unknown render target")?;
        if dst.lost || dst.locked || dst.dc_count != 0 {
            return Err("render target unavailable".into());
        }
        let (width, height) = (dst.width, dst.height);
        let texture = Texture { id: 0, width: tw, height: th, rgba: &rgba };
        let mut target = Target::new(width, height)?;
        let (pixels, _) = render_textured(&mut target, &[(draw, Some(&texture))], false)?;
        super::write_rgb565_readback(io, crt, destination, width, height, &pixels)
    }

    #[test]
    fn gpu_scissor_uses_top_down_viewport_coordinates() {
        use super::{TlVertex, TriangleDraw, TriangleTopology};
        let vertex = |x,y| TlVertex { position:[x,y,0.5],rhw:1.0,diffuse:0xffff0000,specular:0,uv:[0.0,0.0] };
        let triangle = TriangleDraw { topology:TriangleTopology::List,
            vertices:vec![vertex(0.0,0.0),vertex(128.0,0.0),vertex(0.0,128.0)],indices:None };
        let mut target = Target::new(64,64).unwrap();
        target.clip = super::TransferRect { x:8,y:4,width:16,height:16 };
        let (pixels,_) = render(&mut target,&[&triangle],false).unwrap();
        let pixel = |x:usize,y:usize| &pixels[((63-y)*64+x)*4..((63-y)*64+x)*4+4];
        assert_eq!(pixel(12,12), &[255,0,0,255]);
        assert_eq!(pixel(12,40), &[0,0,0,255]);
        assert_eq!(pixel(30,12), &[0,0,0,255]);
        target.clip = super::TransferRect { x:0,y:0,width:64,height:64 };
        let (pixels,_) = render(&mut target,&[&triangle],false).unwrap();
        assert_eq!(&pixels[((63-40)*64+12)*4..((63-40)*64+12)*4+4], &[255,0,0,255]);
    }

    #[test]
    fn synthetic_indexed_triangle_renders_and_reads_back() {
        use super::{TlVertex, TriangleDraw, TriangleTopology};
        let vertex = |x, y| TlVertex {
            position: [x, y, 0.5],
            rhw: 1.0,
            diffuse: 0xffff0000,
            specular: 0,
            uv: [0.0, 0.0],
        };
        let triangle = TriangleDraw {
            topology: TriangleTopology::List,
            vertices: vec![vertex(8.0, 8.0), vertex(56.0, 8.0), vertex(32.0, 56.0)],
            indices: Some(vec![0, 1, 2]),
        };
        let (pixels, renderer) =
            draw(&triangle, 64, 64).expect("offscreen EGL/GLES rendering failed");
        let pixel = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert_eq!(pixel(32, 32), &[255, 0, 0, 255]);
        assert_eq!(pixel(1, 1), &[0, 0, 0, 255]);
        eprintln!("Offscreen GL renderer: {renderer}");
    }

    #[test]
    fn synthetic_scene_preserves_depth_between_draws() {
        use super::TlVertex;
        let triangle = |z, diffuse| TriangleDraw {
            topology: TriangleTopology::List,
            vertices: [(8.0, 8.0), (56.0, 8.0), (32.0, 56.0)]
                .into_iter()
                .map(|(x, y)| TlVertex {
                    position: [x, y, z], rhw: 1.0, diffuse, specular: 0, uv: [0.0, 0.0],
                }).collect(),
            indices: Some(vec![0, 1, 2]),
        };
        let near = triangle(0.2, 0xffff0000);
        let far = triangle(0.8, 0xff0000ff);
        let mut target = Target::new(64, 64).unwrap();
        for draws in [[&near, &far], [&far, &near]] {
            let (pixels, _) = render(&mut target, &draws, true).unwrap();
            assert_eq!(&pixels[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4], &[255, 0, 0, 255]);
        }
        let (pixels, _) = render(&mut target, &[&near, &far], false).unwrap();
        assert_eq!(&pixels[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4], &[0, 0, 255, 255]);
    }

    #[test]
    fn gpu_cached_state_and_reused_readback_preserve_scene_pixels() {
        use super::TlVertex;
        let triangle=|diffuse| TriangleDraw {topology:TriangleTopology::List,
            vertices:[(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter()
                .map(|(x,y)| TlVertex{position:[x,y,0.5],rhw:1.0,diffuse,specular:0,uv:[0.0,0.0]}).collect(),indices:None};
        let red=triangle(0xffff0000);
        let green=triangle(0xff00ff00);
        let mut target=Target::new(64,64).unwrap();
        let opaque=RenderState::opaque(false);
        let (first,_)=render_states(&mut target,&[(&red,None,opaque),(&red,None,opaque)]).unwrap();
        let center=(32*64+32)*4;
        assert_eq!(&first[center..center+4],&[255,0,0,255]);
        let ptr=first.as_ptr();
        target.readback=first;
        let (second,_)=render_states(&mut target,&[(&red,None,opaque),(&green,None,opaque)]).unwrap();
        assert_eq!(second.as_ptr(),ptr);
        assert_eq!(&second[center..center+4],&[0,255,0,255]);
        assert_eq!(&second[..4],&[0,0,0,255]);
    }

    #[test]
    fn synthetic_texture_samples_top_down_texels_and_resets_binding() {
        use super::TlVertex;
        let triangle = TriangleDraw {
            topology: TriangleTopology::List,
            vertices: [(8.0, 8.0), (56.0, 8.0), (32.0, 56.0)].into_iter()
                .map(|(x,y)| TlVertex { position: [x,y,0.5], rhw: 1.0, diffuse: 0xffffffff, specular: 0, uv: [0.75,0.25] }).collect(),
            indices: None,
        };
        let texture = Texture { id: 1, width: 2, height: 2, rgba: &[255,0,0,255, 0,255,0,255, 0,0,255,255, 255,255,255,255] };
        let replacement = Texture { id: 129, width: 1, height: 1, rgba: &[0,0,255,255] };
        let mut target = Target::new(64,64).unwrap();
        let (pixels, _) = render_textured(&mut target, &[(&triangle, Some(&texture))], false).unwrap();
        assert_eq!(&pixels[(32*64+32)*4..(32*64+32)*4+4], &[0,255,0,255]);
        for (sample, expected) in [
            (&texture, [0,255,0,255]), (&replacement, [0,0,255,255]), (&texture, [0,255,0,255]),
        ] {
            let (pixels, _) = render_textured(&mut target, &[(&triangle, Some(sample))], false).unwrap();
            assert_eq!(&pixels[(32*64+32)*4..(32*64+32)*4+4], &expected);
        }
        let (pixels, _) = render(&mut target, &[&triangle], false).unwrap();
        assert_eq!(&pixels[(32*64+32)*4..(32*64+32)*4+4], &[255,255,255,255]);
    }

    #[test]
    fn mixed_viewports_keep_per_draw_clip_and_seed_gaps(){
        use super::{SceneDraw,TransferRect,TlVertex};
        let quad=|diffuse|TriangleDraw{topology:TriangleTopology::Strip,indices:None,
            vertices:[(0.,0.),(16.,0.),(0.,8.),(16.,8.)].into_iter().map(|(x,y)|TlVertex{
                position:[x,y,0.5],rhw:1.,diffuse,specular:0,uv:[0.,0.]
            }).collect()};
        let left=TransferRect{x:0,y:0,width:4,height:8};
        let right=TransferRect{x:12,y:0,width:4,height:8};
        let full=TransferRect{x:0,y:0,width:16,height:8};
        let scene=[SceneDraw{draw:quad(0xffff0000),state:RenderState::opaque(false),texture:None,clip:Some(left),clear:None},
            SceneDraw{draw:quad(0xff0000ff),state:RenderState::opaque(false),texture:None,clip:Some(right),clear:None}];
        assert_eq!(super::scene_draw_region(&scene,right,None).unwrap(),(full,true));
        assert_eq!(super::scene_draw_region(&scene[..1],right,None).unwrap(),(left,false));
        assert_eq!(super::scene_draw_region(&scene,right,Some(left)).unwrap(),(full,true));
        let mut target=Target::new(16,8).unwrap();
        let seed=[0,255,0,255].repeat(16*8);
        let (pixels,_)=render_seeded(&mut target,&scene,&seed).unwrap();
        assert_eq!(&pixels[(4*16+2)*4..(4*16+2)*4+4],&[255,0,0,255]);
        assert_eq!(&pixels[(4*16+8)*4..(4*16+8)*4+4],&[0,255,0,255]);
        assert_eq!(&pixels[(4*16+14)*4..(4*16+14)*4+4],&[0,0,255,255]);
    }

    #[test]
    fn mixed_initial_color_clear_preserves_guest_pixels_outside_viewport(){
        let left=super::TransferRect{x:0,y:0,width:8,height:8};
        let right=super::TransferRect{x:8,y:0,width:8,height:8};
        let full=super::TransferRect{x:0,y:0,width:16,height:8};
        let draw=SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(right),clear:Some((2,0))};
        assert_eq!(super::scene_draw_region(std::slice::from_ref(&draw),right,Some(left)).unwrap(),(full,true));
        let mut target=Target::new(16,8).unwrap();
        let seed=[0,255,0,255].repeat(16*8);
        let (pixels,_)=render_seeded_initial(&mut target,&[draw],&seed,Some((left,1,0xffff0000))).unwrap();
        let l=(4*16+3)*4;let r=(4*16+12)*4;
        assert_eq!(&pixels[l..l+4],&[255,0,0,255]);
        assert_eq!(&pixels[r..r+4],&[0,255,0,255]);
    }

    #[test]
    fn ordered_viewport_clear_preserves_unselected_depth_and_color() {
        let full=super::TransferRect{x:0,y:0,width:16,height:8};
        let left=super::TransferRect{x:0,y:0,width:8,height:8};
        let quad=|z,diffuse| TriangleDraw{topology:TriangleTopology::Strip,
            vertices:[(0.0,0.0),(16.0,0.0),(0.0,8.0),(16.0,8.0)].into_iter().map(|(x,y)|super::TlVertex{
                position:[x,y,z],rhw:1.0,diffuse,specular:0,uv:[0.0,0.0]}).collect(),indices:None};
        let draw=|z,color|SceneDraw{draw:quad(z,color),state:RenderState::opaque(true),texture:None,clip:Some(full),clear:None};
        let clear=|flags,color|SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
            state:RenderState::opaque(false),texture:None,clip:Some(left),clear:Some((flags,color))};
        let mut target=Target::new(16,8).unwrap();
        let (depth,_)=render_queued(&mut target,&[draw(0.2,0xffff0000),clear(2,0),draw(0.8,0xff0000ff)]).unwrap();
        let l=(4*16+3)*4;let r=(4*16+12)*4;
        assert_eq!(&depth[l..l+4],&[0,0,255,255]);
        assert_eq!(&depth[r..r+4],&[255,0,0,255]);
        let (color,_)=render_queued(&mut target,&[draw(0.2,0xffff0000),clear(1,0xff00ff00),draw(0.8,0xff0000ff)]).unwrap();
        assert_eq!(&color[l..l+4],&[0,255,0,255]);
        assert_eq!(&color[r..r+4],&[255,0,0,255]);
    }

    #[test]
    fn queued_guest_state_reaches_gpu() {
        use super::{DevicePrototype, SceneDraw, TlVertex};
        let mut device = DevicePrototype::default();
        device.set_render_state(7,1).unwrap();
        device.set_render_state(23,4).unwrap();
        let triangle = |z,diffuse| TriangleDraw { topology: TriangleTopology::List,
            vertices: [(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter().map(|(x,y)| TlVertex {
                position: [x,y,z], rhw: 1.0, diffuse, specular: 0, uv: [0.0,0.0]
            }).collect(), indices: None };
        let scene = vec![SceneDraw { draw: triangle(0.2,0xffff0000), state: device.state, texture: None, clip:None, clear:None },
            SceneDraw { draw: triangle(0.8,0xff0000ff), state: device.state, texture: None, clip:None, clear:None }];
        let mut target = Target::new(64,64).unwrap();
        let (pixels,_) = render_queued(&mut target,&scene).unwrap();
        assert_eq!(&pixels[(32*64+32)*4..(32*64+32)*4+4], &[255,0,0,255]);
    }

    #[test]
    fn per_draw_blend_and_depth_write_are_independent() {
        use super::TlVertex;
        let triangle = |z, diffuse| TriangleDraw {
            topology: TriangleTopology::List,
            vertices: [(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter()
                .map(|(x,y)| TlVertex { position: [x,y,z], rhw: 1.0, diffuse, specular: 0, uv: [0.0,0.0] }).collect(),
            indices: None,
        };
        let red = triangle(0.2,0xffff0000);
        let blue = triangle(0.8,0xff0000ff);
        let half_blue = triangle(0.1,0x800000ff);
        let mut target = Target::new(64,64).unwrap();
        let center = (32*64+32)*4;
        let (pixels,_) = render_states(&mut target, &[(&red,None,RenderState::opaque(false)),(&half_blue,None,RenderState::alpha(false))]).unwrap();
        assert!((126..=128).contains(&pixels[center]));
        assert!((127..=129).contains(&pixels[center+2]));
        let no_write = RenderState { depth_write: 0, ..RenderState::opaque(true) };
        let (pixels,_) = render_states(&mut target, &[(&red,None,no_write),(&blue,None,RenderState::opaque(true))]).unwrap();
        assert_eq!(&pixels[center..center+4], &[0,0,255,255]);
        let (pixels,_) = render_states(&mut target, &[(&red,None,RenderState::opaque(true)),(&blue,None,RenderState::opaque(true))]).unwrap();
        assert_eq!(&pixels[center..center+4], &[255,0,0,255]);
    }

    #[test]
    fn hud_texture_modulate_alpha_and_filtered_key_reach_gpu() {
        use super::TlVertex;
        let triangle = |uv| TriangleDraw { topology: TriangleTopology::List, indices: None,
            vertices: [(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter().map(|(x,y)| TlVertex {
                position:[x,y,0.5], rhw:1.0, diffuse:0xffff_ffff, specular:0, uv
            }).collect() };
        let texture = Texture { id:0, width:1, height:1, rgba:&[255,0,0,64] };
        let draw = triangle([0.5,0.5]);
        let mut target = Target::new(64,64).unwrap();
        let center = (32*64+32)*4;
        let state = RenderState { texture_blend:super::MODULATE_TEXTURE_ALPHA,
            alpha_test:1, alpha_ref:128, alpha_func:5, ..RenderState::opaque(false) };
        let (pixels,_) = render_states(&mut target,&[(&draw,Some(&texture),state)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[0,0,0,255]);
        let diffuse_alpha = RenderState { texture_blend:2, ..state };
        let (pixels,_) = render_states(&mut target,&[(&draw,Some(&texture),diffuse_alpha)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[255,0,0,255]);
        let no_test = RenderState { alpha_test:0, ..state };
        let (pixels,_) = render_states(&mut target,&[(&draw,Some(&texture),no_test)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[255,0,0,64]);

        // RGB color key expanded before bilinear sampling. A fully keyed
        // texel is discarded; a mixed footprint retains fractional alpha
        // and only the visible red color, not the hidden green key.
        let keyed_pixels=super::keyed_gpu_pixels(vec![0,255,0,0,255,0,0,255],true);
        let keyed = Texture { id:0, width:2, height:1, rgba:&keyed_pixels };
        let key_state = RenderState { color_key:1, min_filter:0x2601, mag_filter:0x2601,
            ..RenderState::opaque(false) };
        let masked = triangle([0.25,0.5]);
        let (pixels,_) = render_states(&mut target,&[(&masked,Some(&keyed),key_state)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[0,0,0,255]);
        let (pixels,_) = render_states(&mut target,&[(&draw,Some(&keyed),key_state)]).unwrap();
        assert_eq!(&pixels[center..center+3], &[255,0,0]);
        assert!((126..=129).contains(&pixels[center+3]));
        let opaque = triangle([0.75,0.5]);
        let (pixels,_) = render_states(&mut target,&[(&opaque,Some(&keyed),key_state)]).unwrap();
        assert_eq!(&pixels[center..center+4], &[255,0,0,255]);
    }

    #[test]
    fn keyed_argb1555_nearest_shader_preserves_alpha_test_and_depth(){
        let triangle=|u,z,color|TriangleDraw{topology:TriangleTopology::List,indices:None,
            vertices:[(8.0,8.0),(56.0,8.0),(32.0,56.0)].into_iter().map(|(x,y)|super::TlVertex{
                position:[x,y,z],rhw:1.0,diffuse:color,specular:0,uv:[u,0.5]
            }).collect()};
        let encoded=[0,0,0,0,255,0,0,1,0,255,0,255];
        let texture=Texture{id:0,width:3,height:1,rgba:&encoded};
        let near_key=triangle(1.0/6.0,0.25,0xffffffff);
        let near_zero=triangle(0.5,0.25,0xffffffff);
        let near_one=triangle(5.0/6.0,0.25,0xffffffff);
        let far=triangle(0.5,0.75,0xff0000ff);
        let mut target=Target::new(64,64).unwrap();
        let center=(32*64+32)*4;
        let opaque=RenderState::opaque(true);
        let state=RenderState{color_key:2,texture_blend:super::MODULATE_TEXTURE_ALPHA,..opaque};
        let (pixels,_)=render_states(&mut target,&[(&near_key,Some(&texture),state),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[0,0,255,255]); // key wrote neither color nor depth
        let (pixels,_)=render_states(&mut target,&[(&near_zero,Some(&texture),state),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[255,0,0,0]); // non-key alpha zero still writes depth
        let test=RenderState{alpha_test:1,alpha_ref:1,alpha_func:7,..state};
        let (pixels,_)=render_states(&mut target,&[(&near_zero,Some(&texture),test),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[0,0,255,255]); // alpha test rejects zero correctly
        let (pixels,_)=render_states(&mut target,&[(&near_one,Some(&texture),test),(&far,None,opaque)]).unwrap();
        assert_eq!(&pixels[center..center+4],&[0,255,0,255]);
    }
