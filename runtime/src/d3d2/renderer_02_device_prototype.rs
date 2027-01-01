impl DevicePrototype {
    /// Legacy D3DRENDERSTATETYPE subset. Defaults are prototype choices.
    /// Unknown values leave all state unchanged.
    pub fn set_render_state(&mut self, kind: u32, value: u32) -> Result<(), String> {
        let mut next = self.state;
        match kind {
            1 => {
                if value != 0 && !self.textures.contains_key(&value) {
                    return Err("unknown texture handle".into());
                }
                self.bound_texture = value;
            }
            3 => { let mode = address_mode(value)?; next.address_u = mode; next.address_v = mode; }
            2 | 5 | 6 | 11 | 30 | 33 | 39 | 40 => { if value != 0 { return Err(format!("unsupported enabled render state {kind}")); } }
            4 | 16 => { if value != 1 { return Err(format!("unsupported disabled render state {kind}")); } }
            8 => { if value != 3 { return Err("unsupported non-solid fill".into()); } }
            12 => { if value != 13 { return Err("unsupported raster operation".into()); } }
            13 => { if value != u32::MAX { return Err("unsupported plane mask".into()); } }
            26 => next.dither=bool_state(value)?,
            9 => { if !matches!(value,1|2) { return Err("unsupported shade mode".into()); } self.shade_mode=value; }
            15 => next.alpha_test = bool_state(value)?,
            24 => { if value > 255 { return Err("alpha reference exceeds byte".into()); } next.alpha_ref = value as i32; }
            25 => next.alpha_func = match value { 1..=8 => value as i32, _ => return Err("unsupported alpha comparison".into()) },
            28 => next.fog = bool_state(value)?,
            29 => { if bool_state(value)? != 0 { return Err("specular lighting unsupported".into()); } }
            34 => next.fog_color = value & 0x00ffffff,
            35 => { if value != 0 { return Err("table fog unsupported".into()); } }
            41 => next.color_key = bool_state(value)?,
            44 => next.address_u = address_mode(value)?,
            45 => next.address_v = address_mode(value)?,
            7 => next.depth = bool_state(value)?,
            14 => next.depth_write = bool_state(value)?,
            17 => next.mag_filter = filter_mode(value)?,
            18 => next.min_filter = filter_mode(value)?,
            19 => {
                if value == 11 { return Err("unsupported source blend saturation".into()); }
                next.src_blend = blend_factor(value)?;
            }
            20 => next.dst_blend = blend_factor(value)?,
            // D3D screen-space Y increases downwards; the shader flips Y.
            21 => { if !matches!(value,1..=4|7|8) { return Err("unsupported texture blend".into()); } next.texture_blend=value as i32; }
            22 => next.cull = match value { 1 => 0, 2 => 0x0405, 3 => 0x0404, _ => return Err("unsupported cull mode".into()) },
            23 => next.depth_func = match value { 1..=8 => 0x0200 + value as i32 - 1, _ => return Err("unsupported depth comparison".into()) },
            27 => next.blend = bool_state(value)?,
            _ => return Err(format!("unsupported D3D render state {kind}")),
        }
        self.state = next;
        Ok(())
    }
    /// Return guest enum values, never backend GL constants.
    pub fn get_render_state(&self,kind:u32) -> Result<u32,String> {
        let s = self.state;
        let address = |v:i32| match v { 0x2901=>Ok(1),0x8370=>Ok(2),0x812f=>Ok(3),_=>Err("invalid internal address mode".to_string()) };
        let filter = |v:i32| match v { 0x2600=>Ok(1),0x2601=>Ok(2),_=>Err("invalid internal filter".to_string()) };
        let blend = |v:i32| match v { 0=>Ok(1),1=>Ok(2),0x0300..=0x0307=>Ok((v-0x0300+3) as u32),_=>Err("invalid internal blend factor".to_string()) };
        match kind {
            1=>Ok(self.bound_texture),
            2|5|6|11|30|33|39|40=>Ok(0),4|16=>Ok(1),8=>Ok(3),12=>Ok(13),13=>Ok(u32::MAX),26=>Ok(s.dither as u32),
            3 if s.address_u==s.address_v=>address(s.address_u),
            7=>Ok(s.depth as u32),9=>Ok(self.shade_mode),14=>Ok(s.depth_write as u32),15=>Ok(s.alpha_test as u32),
            17=>filter(s.mag_filter),18=>filter(s.min_filter),19=>blend(s.src_blend),20=>blend(s.dst_blend),21=>Ok(s.texture_blend as u32),
            22=>match s.cull { 0=>Ok(1),0x0405=>Ok(2),0x0404=>Ok(3),_=>Err("invalid internal cull".into()) },
            23=>Ok((s.depth_func-0x0200+1) as u32),24=>Ok(s.alpha_ref as u32),25=>Ok(s.alpha_func as u32),
            27=>Ok(s.blend as u32),28=>Ok(s.fog as u32),29=>Ok(0),34=>Ok(s.fog_color),35=>Ok(0),
            41=>Ok(s.color_key as u32),44=>address(s.address_u),45=>address(s.address_v),
            _=>Err(format!("unsupported D3D render state {kind}")),
        }
    }
    pub fn register_texture(&mut self, crt: &CrtState, surface: u32) -> Result<u32, String> {
        if !crt.ddraw.surfaces.contains_key(&surface) { return Err("unknown texture surface".into()); }
        if let Some((&handle, _)) = self.textures.iter().find(|(_, s)| **s == surface) { return Ok(handle); }
        if self.textures.len() >= 4096 { return Err("texture handle limit".into()); }
        let handle = self.next_handle;
        self.next_handle = handle.checked_add(1).ok_or("texture handle exhaustion")?;
        self.textures.insert(handle, surface);
        Ok(handle)
    }
    pub fn release_texture(&mut self, handle: u32) -> Result<(), String> {
        self.textures.remove(&handle).ok_or("unknown texture handle")?;
        if self.bound_texture == handle { self.bound_texture = 0; }
        Ok(())
    }
    pub fn begin_scene(&mut self) -> Result<(), String> {
        if self.scene.is_some() { return Err("scene already active".into()); }
        self.scene = Some(std::mem::take(&mut self.pending_rects));
        self.scene_bytes = 0;
        Ok(())
    }
    pub fn submit(&mut self, io: &dyn GuestIo, crt: &CrtState, draw: TriangleDraw) -> Result<(), String> {
        let scene = self.scene.as_mut().ok_or("no active scene")?;
        if scene.len() >= MAX_SCENE_DRAWS { return Err("scene draw limit".into()); }
        let count = draw.indices.as_ref().map_or(draw.vertices.len(), Vec::len);
        if draw.vertices.len() > MAX_VERTICES as usize || count > MAX_VERTICES as usize
            || match draw.topology { TriangleTopology::Points=>count==0, TriangleTopology::Lines=>count<2 || count%2!=0, TriangleTopology::LineStrip=>count<2, TriangleTopology::List => count < 3 || count % 3 != 0, _ => count < 3 }
            || draw.indices.as_ref().is_some_and(|v| v.iter().any(|&i| usize::from(i) >= draw.vertices.len()))
            || draw.vertices.iter().any(|v| !v.rhw.is_finite() || v.rhw <= 0.0 || !v.rhw.recip().is_finite()
                || v.position.iter().chain(v.uv.iter()).any(|x| !x.is_finite()))
        { return Err("invalid scene geometry".into()); }
        let draw = if self.shade_mode == 1 { flat_shaded(draw)? } else { draw };
        // Capture screen-space geometry before attempting any UI-only transform.
        if std::env::var_os("RECOIL_UI_TRACE").is_some() {
            static UI_COUNT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
            // Keep the budget for screen-aligned, constant-depth candidates.
            // This is a diagnostic filter, not proof of HUD identity.
            let candidate = draw.vertices.first().is_some_and(|first| {
                draw.vertices.len() >= 4 && draw.vertices.iter().all(|v|
                    (v.position[2]-first.position[2]).abs() <= 1e-6 &&
                    (v.rhw-first.rhw).abs() <= 1e-6 &&
                    (v.position[0]-v.position[0].round()).abs() <= 0.01 &&
                    (v.position[1]-v.position[1].round()).abs() <= 0.01)
            });
            if candidate && UI_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<4096 {
                let bounds=draw.vertices.iter().fold([f32::INFINITY,f32::INFINITY,f32::NEG_INFINITY,f32::NEG_INFINITY],|mut b,v|{
                    b[0]=b[0].min(v.position[0]); b[1]=b[1].min(v.position[1]);
                    b[2]=b[2].max(v.position[0]); b[3]=b[3].max(v.position[1]); b
                });
                let first=draw.vertices.first().map(|v|(v.position,v.rhw));
                eprintln!("UI_GEOMETRY gen={} texture={:#x} vertices={} bounds={bounds:?} first={first:?} depth_write={} blend={} key={}",crt.ddraw.primary_copies,self.bound_texture,draw.vertices.len(),self.state.depth_write,self.state.texture_blend,self.state.color_key);
            }
        }
        let mut bytes = draw.vertices.len() * TL_VERTEX_SIZE + draw.indices.as_ref().map_or(0, |v| v.len()*2);
        let mut draw_state = self.state;
        draw_state.color_key = 0;
        let texture = if self.bound_texture == 0 { None } else {
            let surface = *self.textures.get(&self.bound_texture).ok_or("unknown bound texture")?;
            let desc = crt.ddraw.surfaces.get(&surface).ok_or("released texture surface")?;
            let size = u64::from(desc.width) * u64::from(desc.height);
            if size > (MAX_SCENE_BYTES/4) as u64 { return Err("texture exceeds scene budget".into()); }
            bytes += size as usize * 4;
            if bytes > MAX_SCENE_BYTES - self.scene_bytes { return Err("scene byte limit".into()); }
            let keyed = self.state.color_key != 0 && desc.src_color_key.is_some();
            // RGB color keys are encoded into alpha before sampling. The GPU
            // can filter that coverage along with the color, then discard zero
            // coverage, rather than reject the entire primitive.
            draw_state.color_key = i32::from(keyed);
            if keyed && desc.pixel_format.alpha_mask!=0 {
                let fmt=&desc.pixel_format;
                if desc.bpp==16 && fmt.bit_count==16 && fmt.flags&0x40!=0 &&
                    (fmt.red_mask,fmt.green_mask,fmt.blue_mask,fmt.alpha_mask)==(0x7c00,0x03e0,0x001f,0x8000) {
                    // Preserve the common ARGB1555 sentinel fast path.
                    draw_state.color_key=if draw_state.min_filter==0x2600 && draw_state.mag_filter==0x2600 {2}else{3};
                }else{
                    // Other masked alpha formats require exact separate
                    // coverage: no sentinel can represent all 256 alphas.
                    bytes+=size as usize;
                    if bytes>MAX_SCENE_BYTES-self.scene_bytes{return Err("scene byte limit".into());}
                    draw_state.color_key=4;
                }
            }
            // Legacy MODULATE selects texture alpha for genuine alpha formats
            // and diffuse alpha for RGB formats. Keep the guest state at 2;
            // only the immutable draw's shader selector changes.
            if draw_state.texture_blend == 2 && desc.pixel_format.alpha_mask != 0 {
                draw_state.texture_blend = MODULATE_TEXTURE_ALPHA;
            }
            let snapshot=if draw_state.color_key==4 {
                let rgba=keyed_alpha_planes(io,desc)?;
                self.texture_cache.decoded_snapshot_raw((surface,true),desc.width,desc.height,rgba)
            }else{self.texture_cache.snapshot(io, crt, surface, keyed)?};
            // Bounded diagnostic for atlas-like textures and explicit keyed draws.
            // Do not dump the retail texture bytes or alter render state.
            if std::env::var_os("RECOIL_HUD_TRACE").is_some() &&
                (keyed || (desc.width<=256 && desc.height<=64)) {
                static COUNT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
                if COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<256 {
                    let bounds=draw.vertices.iter().fold([f32::INFINITY,f32::INFINITY,f32::NEG_INFINITY,f32::NEG_INFINITY],|mut b,v|{
                        b[0]=b[0].min(v.uv[0]); b[1]=b[1].min(v.uv[1]);
                        b[2]=b[2].max(v.uv[0]); b[3]=b[3].max(v.uv[1]); b
                    });
                    let zero=snapshot.rgba[..size as usize*4].chunks_exact(4).filter(|p|p[3]==0).count();
                    eprintln!("HUD_D3D surface={surface:#x} size={}x{} pitch={} format={:?} key={:?} keyed={keyed} zero_alpha={zero} uv={bounds:?} alpha_test={} alpha_ref={} alpha_func={} min={} mag={} blend={} shader_blend={}",
                        desc.width,desc.height,desc.pitch,desc.pixel_format,desc.src_color_key,
                        draw_state.alpha_test,draw_state.alpha_ref,draw_state.alpha_func,draw_state.min_filter,draw_state.mag_filter,self.state.texture_blend,draw_state.texture_blend);
                }
            }
            Some(snapshot)
        };
        if bytes > MAX_SCENE_BYTES - self.scene_bytes { return Err("scene byte limit".into()); }
        scene.push(SceneDraw { draw, state: draw_state, texture, clip:None, clear:None });
        self.scene_bytes += bytes;
        Ok(())
    }
    // A clear inside a live scene can preserve the actual GPU depth. A
    // color-only clear before any geometry needs a uniform/default depth
    // value the renderer can reproduce; reject unknown/nonuniform guest depth
    // instead of silently resetting it.
    fn queue_viewport_clear(&mut self,rect:TransferRect,flags:u32,color:u32,depth_preservable:bool)->u32 {
        if flags==0 || flags&!3!=0 {return 0x80070057;}
        let different=self.pending_clear_rect.is_some_and(|previous|previous!=rect);
        let needs_depth=clear_needs_preserved_depth(self,&[rect],flags);
        let scene=self.scene.as_mut().unwrap_or(&mut self.pending_rects);
        if !scene.is_empty() || different {
            if scene.len()>=MAX_SCENE_DRAWS {return 0x80004001;}
            if needs_depth && !depth_preservable {return 0x80004001;}
            scene.push(SceneDraw {
                draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
                state:RenderState::opaque(false),texture:None,clip:Some(rect),clear:Some((flags,color)),
            });
            if needs_depth {self.preserve_guest_depth=true;}
            return 0;
        }
        if needs_depth && !depth_preservable {return 0x80004001;}
        if flags&2!=0 && self.pending_clear_rect==Some(rect) {self.preserve_guest_depth=false;}
        if flags&1!=0 {
            self.saved_clear_color.get_or_insert(self.clear_color);
            self.clear_color=color;
        }
        if needs_depth {self.preserve_guest_depth=true;}
        self.pending_clear_rect=Some(rect);
        self.pending_clear_flags|=flags;
        0
    }
    // A rectangle list is validated in full before appending any command.
    // Retain pre-scene clear order until the next BeginScene.
    fn queue_viewport_rect_clears(&mut self,viewport:TransferRect,rects:&[TransferRect],flags:u32,color:u32,depth_preservable:bool)->u32 {
        if flags==0 || flags&!3!=0 || rects.is_empty(){return 0x80070057;}
        if rects.len()==1 && rects[0]==viewport{return self.queue_viewport_clear(viewport,flags,color,depth_preservable);}
        let needs_depth=clear_needs_preserved_depth(self,rects,flags);
        let scene=self.scene.as_mut().unwrap_or(&mut self.pending_rects);
        if rects.len()>MAX_SCENE_DRAWS.saturating_sub(scene.len()){return 0x80004001;}
        let Some(right)=viewport.x.checked_add(viewport.width) else{return 0x80070057;};
        let Some(bottom)=viewport.y.checked_add(viewport.height) else{return 0x80070057;};
        if rects.iter().any(|r|r.width==0 || r.height==0 || r.x<viewport.x || r.y<viewport.y ||
            r.x.checked_add(r.width).is_none_or(|x|x>right) || r.y.checked_add(r.height).is_none_or(|y|y>bottom)){
            return 0x80070057;
        }
        if needs_depth && !depth_preservable {return 0x80004001;}
        for &r in rects {
            scene.push(SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,vertices:Vec::new(),indices:None},
                state:RenderState::opaque(false),texture:None,clip:Some(r),clear:Some((flags,color))});
        }
        if needs_depth {self.preserve_guest_depth=true;}
        0
    }
    pub fn end_scene(&mut self) -> Result<Vec<SceneDraw>, String> {
        let scene = self.scene.take().ok_or("no active scene")?;
        self.scene_bytes = 0;
        self.completed.record(&scene);
        self.saved_clear_color=None;
        self.pending_clear_flags = 0;
        self.pending_clear_rect = None;
        self.preserve_guest_depth = false;
        Ok(scene)
    }
    pub fn submission_stats(&self) -> SubmissionStats { self.completed }
    pub fn abort_scene(&mut self) {
        self.scene = None;
        self.pending_rects.clear();
        if let Some(color)=self.saved_clear_color.take() {self.clear_color=color;}
        self.scene_bytes = 0;
        self.pending_clear_flags = 0;
        self.pending_clear_rect = None;
        self.preserve_guest_depth = false;
    }
}

// An explicit color clear wins over normal composition. Keep the proven
// retail-resolution fast path unless composition is requested, the guest asks
// to clear depth alone, or the experimental modern render mode is active.
// "preserve" is the old force-override diagnostic; "clear" compares the old
// implicit clear path, but never overrides a guest depth-only clear.
fn modern_composition_resolution(explicit: bool, width: u32, height: u32) -> bool {
    explicit && (width > 1024 || height > 768)
}

// A successful viewport depth clear must take precedence over stale CPU
// bytes in an attached depth surface. Import the guest depth
// value or full samples when there was no explicit viewport depth clear.
fn scene_import_guest_depth(flags: u32) -> bool { flags & 2 == 0 }

#[derive(Debug,Clone,Copy,PartialEq)]
enum GuestDepthState {
    Default,
    Uniform(f32),
    Nonuniform,
    Unsupported,
}

// Classify the attached depth without allocating during Clear dispatch.
// EndScene can also request a tightly packed top-down snapshot of nonuniform
// 16-bit depth. Uniform surfaces retain the original scalar fast path.
fn attached_guest_depth(io:&dyn GuestIo,crt:&CrtState,target:&DdrawSurface)->Result<GuestDepthState,String> {
    attached_guest_depth_snapshot(io,crt,target,None)
}
// Shared validation for CPU depth import and known clear writeback.
fn matching_guest_depth<'a>(crt:&'a CrtState,target:&DdrawSurface)
    ->Result<Option<(&'a DdrawSurface,usize)>,&'static str> {
    if target.width==0 || target.height==0 {return Err("unsupported attached guest depth");}
    let mut found=None;
    for &handle in &target.attached {
        let Some(depth)=crt.ddraw.surfaces.get(&handle) else {return Err("unsupported attached guest depth");};
        if depth.caps&0x20000==0 {continue;}
        if found==Some(handle) {continue;}
        if found.is_some() {return Err("unsupported attached guest depth");}
        found=Some(handle);
    }
    let Some(found)=found else {return Ok(None);};
    let depth=&crt.ddraw.surfaces[&found];
    if depth.bpp!=16 || depth.lost || depth.locked || depth.dc_count!=0 ||
        depth.width!=target.width || depth.height!=target.height ||
        depth.pitch<target.width.saturating_mul(2) {
        return Err("unsupported attached guest depth");
    }
    let size=u64::from(depth.pitch).checked_mul(u64::from(target.height)).ok_or("depth size overflow")?;
    if size>128*1024*1024 || depth.pixels==0 || u64::from(depth.pixels)+size>u64::from(u32::MAX)+1 {
        return Err("unsupported attached guest depth");
    }
    Ok(Some((depth,size as usize)))
}

fn attached_guest_depth_snapshot(io:&dyn GuestIo,crt:&CrtState,target:&DdrawSurface,
    mut snapshot:Option<&mut Vec<u16>>)->Result<GuestDepthState,String> {
    if let Some(out)=snapshot.as_deref_mut(){out.clear();}
    let (depth,size)=match matching_guest_depth(crt,target) {
        Ok(Some(value))=>value,
        Ok(None)=>return Ok(GuestDepthState::Default),
        Err(_)=>return Ok(GuestDepthState::Unsupported),
    };
    let bytes=io.read_bytes_view(depth.pixels,size)?;
    if bytes.len()!=size || bytes.len()<2 {return Ok(GuestDepthState::Unsupported);}
    let word=[bytes[0],bytes[1]];
    let row_bytes=target.width as usize*2;
    if !bytes.chunks_exact(depth.pitch as usize).all(|row|
        row[..row_bytes].chunks_exact(2).all(|pixel|pixel==word.as_slice())) {
        if let Some(out)=snapshot {
            let count=(target.width as usize).checked_mul(target.height as usize)
                .ok_or("depth sample count overflow")?;
            out.try_reserve_exact(count).map_err(|_|"depth snapshot allocation failed")?;
            for row in bytes.chunks_exact(depth.pitch as usize) {
                out.extend(row[..row_bytes].chunks_exact(2).map(|p|u16::from_le_bytes([p[0],p[1]])));
            }
        }
        return Ok(GuestDepthState::Nonuniform);
    }
    Ok(GuestDepthState::Uniform(f32::from(u16::from_le_bytes(word))/65535.0))
}

// GLES2 cannot portably read back arbitrary Z values. However portions of
// explicit clears not touched by any later depth-writing clip have an
// exactly known result. Publish only those portions, never approximate
// unknown rasterized Z.
struct DepthClearWriteback<'a> {
    surface:&'a DdrawSurface,
    size:usize,
    rects:Vec<TransferRect>,
}
impl DepthClearWriteback<'_> {
    fn commit(self,io:&mut dyn GuestIo)->Result<(),String>{
        let pitch=self.surface.pitch as usize;
        io.update_bytes(self.surface.pixels,self.size,&mut |bytes|{
            if bytes.len()!=self.size {return Err("depth clear backing size mismatch".into());}
            for r in &self.rects {
                let left=r.x as usize*2;
                let right=left+r.width as usize*2;
                for y in r.y as usize..(r.y+r.height) as usize {
                    bytes[y*pitch+left..y*pitch+right].fill(0xff);
                }
            }
            Ok(())
        })
    }
}
// Exact rasterized Z readback is optional on GLES2. The samples represent
// the transfer rectangle (bottom-up), not the entire target. Never overwrite
// padding or pixels outside the submitted region.
fn merge_depth16_region(bytes:&mut [u8],pitch:usize,width:u32,height:u32,
    rect:TransferRect,samples:&[u16])->Result<(),String>{
    rect.validate(width,height)?;
    if pitch<width as usize*2 || pitch.checked_mul(height as usize)!=Some(bytes.len()) ||
        (rect.width as usize).checked_mul(rect.height as usize)!=Some(samples.len()) {
        return Err("invalid depth16 readback backing or sample count".into());
    }
    for (row,source) in samples.chunks_exact(rect.width as usize).rev().enumerate(){
        let start=(rect.y as usize+row)*pitch+rect.x as usize*2;
        for (dst,&sample) in bytes[start..start+source.len()*2].chunks_exact_mut(2).zip(source){
            dst.copy_from_slice(&sample.to_le_bytes());
        }
    }
    Ok(())
}

// Inputs have already been validated against the target. Subtract the
// conservative later-write bounds as up to four non-overlapping strips.
fn append_known_depth_clear(out:&mut Vec<TransferRect>,rect:TransferRect,writes:Option<TransferRect>){
    let Some(w)=writes else{out.push(rect);return;};
    let (right,bottom)=(rect.x+rect.width,rect.y+rect.height);
    let (l,t,r,b)=(rect.x.max(w.x),rect.y.max(w.y),right.min(w.x+w.width),bottom.min(w.y+w.height));
    if l>=r || t>=b{out.push(rect);return;}
    if rect.y<t {out.push(TransferRect{x:rect.x,y:rect.y,width:rect.width,height:t-rect.y});}
    if b<bottom {out.push(TransferRect{x:rect.x,y:b,width:rect.width,height:bottom-b});}
    if rect.x<l {out.push(TransferRect{x:rect.x,y:t,width:l-rect.x,height:b-t});}
    if r<right {out.push(TransferRect{x:r,y:t,width:right-r,height:b-t});}
}
// Retain disjoint later viewport clips instead of treating their bounding
// box as rasterized. This preserves a precisely cleared gap between e.g.
// two small independent views, even on GLES2 without depth readback.
// Bound memory/work for pathological viewport streams: when the fixed
// clip list or fragment budget overflows, fall back to the old conservative
// bounding-box subtraction (unknown pixels are never published).
const MAX_DEPTH_WRITE_CLIPS:usize=8;
const MAX_DEPTH_CLEAR_FRAGMENTS:usize=64;

fn depth_rect_union(a:TransferRect,b:TransferRect)->TransferRect{
    let x=a.x.min(b.x);let y=a.y.min(b.y);
    TransferRect{x,y,width:(a.x+a.width).max(b.x+b.width)-x,
        height:(a.y+a.height).max(b.y+b.height)-y}
}
struct LaterDepthWrites{
    bounds:Option<TransferRect>,
    clips:[Option<TransferRect>;MAX_DEPTH_WRITE_CLIPS],
    collapsed:bool,
}
impl LaterDepthWrites{
    fn new()->Self{Self{bounds:None,clips:[None;MAX_DEPTH_WRITE_CLIPS],collapsed:false}}
    fn add(&mut self,clip:TransferRect){
        self.bounds=Some(self.bounds.map_or(clip,|r|depth_rect_union(r,clip)));
        if self.collapsed{return;}
        if self.clips.iter().flatten().any(|&r|clear_rect_contains(r,clip)){return;}
        for entry in &mut self.clips{
            if entry.is_some_and(|r|clear_rect_contains(clip,r)){*entry=None;}
        }
        if let Some(slot)=self.clips.iter_mut().find(|r|r.is_none()){*slot=Some(clip);}
        else{self.collapsed=true;}
    }
    fn covers(&self,rect:TransferRect)->bool{
        if self.collapsed{return self.bounds.is_some_and(|r|clear_rect_contains(r,rect));}
        self.clips.iter().flatten().any(|&r|clear_rect_contains(r,rect))
    }
    fn append_clear(&self,out:&mut Vec<TransferRect>,rect:TransferRect){
        if self.collapsed || self.clips.iter().flatten().count()<=1{
            append_known_depth_clear(out,rect,self.bounds);
            return;
        }
        let mut parts=vec![rect];
        let mut next=Vec::new();
        for &clip in self.clips.iter().flatten(){
            next.clear();
            for &part in &parts{
                append_known_depth_clear(&mut next,part,Some(clip));
                if next.len()>MAX_DEPTH_CLEAR_FRAGMENTS{
                    append_known_depth_clear(out,rect,self.bounds);
                    return;
                }
            }
            std::mem::swap(&mut parts,&mut next);
            if parts.is_empty(){break;}
        }
        out.extend(parts);
    }
}
fn depth_clear_writeback_plan<'a>(io:&dyn GuestIo,crt:&'a CrtState,target:&DdrawSurface,
    scene:&[SceneDraw],fallback:TransferRect,initial_flags:u32,initial_rect:Option<TransferRect>)
    ->Result<Option<DepthClearWriteback<'a>>,String> {
    let mut rects=Vec::new();
    // A normal full-viewport draw still terminates the scan immediately.
    let mut writes=LaterDepthWrites::new();
    let mut reached_start=true;
    fallback.validate(target.width,target.height)?;
    for entry in scene.iter().rev() {
        if let Some((flags,_))=entry.clear {
            if flags&2!=0 {
                let rect=entry.clip.unwrap_or(fallback);
                rect.validate(target.width,target.height)?;
                writes.append_clear(&mut rects,rect);
            }
        } else if entry.state.depth!=0 && entry.state.depth_write!=0 {
            let clip=entry.clip.unwrap_or(fallback);
            clip.validate(target.width,target.height)?;
            writes.add(clip);
            if writes.covers(fallback){
                reached_start=false;
                break;
            }
        }
    }
    if reached_start && initial_flags&2!=0 {
        let rect=initial_rect.unwrap_or(fallback);
        rect.validate(target.width,target.height)?;
        writes.append_clear(&mut rects,rect);
    }
    if rects.is_empty() {return Ok(None);}
    let Some((surface,size))=matching_guest_depth(crt,target)? else {return Ok(None);};
    for rect in &rects {rect.validate(surface.width,surface.height)?;}
    // Preflight before GPU/color mutation. Color and depth must not alias.
    let color_end=u64::from(target.pixels)+u64::from(target.pitch)*u64::from(target.height);
    let depth_end=u64::from(surface.pixels)+size as u64;
    if u64::from(target.pixels)<depth_end && u64::from(surface.pixels)<color_end {
        return Err("attached depth aliases render target".into());
    }
    if io.read_bytes_view(surface.pixels,size)?.len()!=size {
        return Err("unreadable attached depth for clear writeback".into());
    }
    Ok(Some(DepthClearWriteback{surface,size,rects}))
}
