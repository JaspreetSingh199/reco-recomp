//! Checked guest-memory input for the optional Direct3D2 prototype.
//!
//! This module does not register COM interfaces or report GPU capabilities.
//! Its owned buffers provide a boundary for a future backend to consume.

#![allow(dead_code)]

use crate::dispatch::{ddraw_surface_to_bgra, CrtState, DdrawSurface, GuestIo};

const D3DVT_TLVERTEX: u32 = 3;
const D3DPT_TRIANGLELIST: u32 = 4;
const D3DPT_TRIANGLESTRIP: u32 = 5;
const D3DPT_TRIANGLEFAN: u32 = 6;
const TL_VERTEX_SIZE: usize = 32;
const MAX_VERTICES: u32 = 65_535;
// Internal shader selector, never a guest-visible D3DTEXTUREBLEND value.
const MODULATE_TEXTURE_ALPHA: i32 = 9;

#[derive(Debug, PartialEq)]
pub struct TlVertex {
    pub position: [f32; 3],
    pub rhw: f32,
    pub diffuse: u32,
    pub specular: u32,
    pub uv: [f32; 2],
}

#[derive(Debug, PartialEq)]
pub enum TriangleTopology {
    Points,
    Lines,
    LineStrip,
    List,
    Strip,
    Fan,
}

#[derive(Debug, PartialEq)]
pub struct TriangleDraw {
    pub topology: TriangleTopology,
    pub vertices: Vec<TlVertex>,
    pub indices: Option<Vec<u16>>,
}

// Host-side state only; guest D3D numeric values must be translated.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderState {
    depth: i32,
    depth_write: i32,
    depth_func: i32,
    blend: i32,
    src_blend: i32,
    dst_blend: i32,
    min_filter: i32,
    mag_filter: i32,
    cull: i32,
    alpha_test: i32,
    alpha_func: i32,
    alpha_ref: i32,
    fog: i32,
    fog_color: u32,
    address_u: i32,
    address_v: i32,
    color_key: i32,
    texture_blend: i32,
    dither: i32,
}
impl RenderState {
    fn opaque(depth: bool) -> Self {
        Self { depth: i32::from(depth), depth_write: 1, depth_func: 0x0201,
            blend: 0, src_blend: 1, dst_blend: 0, min_filter: 0x2600, mag_filter: 0x2600, cull: 0, alpha_test: 0, alpha_func: 8, alpha_ref: 0, fog: 0, fog_color: 0, address_u: 0x812f, address_v: 0x812f, color_key: 0, texture_blend: 4, dither: 0 }
    }
    fn alpha(depth: bool) -> Self {
        Self { blend: 1, src_blend: 0x0302, dst_blend: 0x0303, ..Self::opaque(depth) }
    }
}

const MAX_SCENE_BYTES: usize = 64 * 1024 * 1024;
const MAX_SCENE_DRAWS: usize = 4096;

fn bool_state(value: u32) -> Result<i32, String> {
    match value { 0 => Ok(0), 1 => Ok(1), _ => Err("unsupported boolean state".into()) }
}
fn blend_factor(value: u32) -> Result<i32, String> {
    match value {
        1 => Ok(0), 2 => Ok(1), 3 => Ok(0x0300), 4 => Ok(0x0301),
        5 => Ok(0x0302), 6 => Ok(0x0303), 7 => Ok(0x0304),
        8 => Ok(0x0305), 9 => Ok(0x0306), 10 => Ok(0x0307),
        _ => Err("unsupported blend factor".into()),
    }
}
fn address_mode(value: u32) -> Result<i32, String> {
    match value { 1 => Ok(0x2901), 2 => Ok(0x8370), 3 => Ok(0x812f), _ => Err("unsupported texture address mode".into()) }
}
fn filter_mode(value: u32) -> Result<i32, String> {
    match value { 1 => Ok(0x2600), 2 => Ok(0x2601), _ => Err("unsupported texture filter".into()) }
}

#[derive(Debug)]
pub struct OwnedTexture {
    id: u64,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}
#[derive(Debug)]
pub struct SceneDraw {
    draw: TriangleDraw,
    state: RenderState,
    texture: Option<std::sync::Arc<OwnedTexture>>,
    clip: Option<TransferRect>,
    clear: Option<(u32,u32)>,
}
const TEXTURE_CACHE_SLOTS: usize = 128;

#[derive(Debug, PartialEq, Eq)]
struct PackedTexture<'a> {
    width: u32,
    height: u32,
    pitch: u32,
    alpha: bool,
    key: Option<(u16, u16)>,
    raw: std::borrow::Cow<'a,[u8]>,
}

impl PackedTexture<'_> {
    fn decode(&self) -> Result<Vec<u8>, String> {
        decode_packed_texture(&self.raw, self.width, self.height, self.pitch, self.alpha, self.key)
    }
    // Nearest-sampled keyed ARGB1555 needs three distinct states: key,
    // non-key with native alpha zero, and non-key with native alpha one.
    // Encode the middle state as 1/255 only in GPU snapshots.
    fn decode_gpu(&self)->Result<Vec<u8>,String>{
        let mut rgba=self.decode()?;
        if self.alpha {
            if let Some((low,high))=self.key {
                for y in 0..self.height as usize {for x in 0..self.width as usize {
                    let at=y*self.pitch as usize+x*2;
                    let p=u16::from_le_bytes([self.raw[at],self.raw[at+1]]);
                    let alpha=&mut rgba[(y*self.width as usize+x)*4+3];
                    if *alpha==0 && !(p>=low && p<=high) {*alpha=1;}
                }}
            }
        }
        Ok(rgba)
    }
    fn same_pixels(&self, other:&PackedTexture<'_>)->bool {
        self.width==other.width && self.height==other.height && self.pitch==other.pitch &&
            self.alpha==other.alpha && self.key==other.key && self.raw.as_ref()==other.raw.as_ref()
    }
    fn into_owned(self)->PackedTexture<'static> {
        PackedTexture {width:self.width,height:self.height,pitch:self.pitch,alpha:self.alpha,
            key:self.key,raw:std::borrow::Cow::Owned(self.raw.into_owned())}
    }
}

#[derive(Debug, Default)]
struct TextureCache {
    decoded: std::collections::BTreeMap<(u32,bool), std::sync::Arc<OwnedTexture>>,
    snapshots: std::collections::BTreeMap<(u32, bool), (PackedTexture<'static>, std::sync::Arc<OwnedTexture>)>,
    packed_bytes: usize,
}

fn next_texture_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}
// GPU filtering of keyed RGB textures must interpolate coverage-weighted RGB.
// The raw decoder still returns original colors for non-rendering callers.
fn keyed_gpu_pixels(mut rgba:Vec<u8>, keyed:bool)->Vec<u8> {
    if keyed {
        for pixel in rgba.chunks_exact_mut(4) {
            if pixel[3]==0 { pixel[..3].fill(0); }
        }
    }
    rgba
}
impl TextureCache {
    // Compare exact decoded pixels, never just a surface address or hash.
    // Bound retained fallback payloads to 32 MiB (queued draws own their Arcs).
    fn decoded_snapshot(&mut self, key:(u32,bool), width:u32,height:u32,rgba:Vec<u8>)
        -> std::sync::Arc<OwnedTexture>
    {
        let rgba=keyed_gpu_pixels(rgba,key.1);
        self.decoded_snapshot_raw(key,width,height,rgba)
    }
    fn decoded_snapshot_raw(&mut self,key:(u32,bool),width:u32,height:u32,rgba:Vec<u8>)
        -> std::sync::Arc<OwnedTexture>
    {
        use std::sync::Arc;
        if rgba.len()>1024*1024 {
            return Arc::new(OwnedTexture{id:0,width,height,rgba});
        }
        if let Some(old)=self.decoded.get(&key) {
            if old.width==width && old.height==height && old.rgba==rgba {
                return Arc::clone(old);
            }
        }
        if !self.decoded.contains_key(&key) && self.decoded.len()>=32 {
            self.decoded.clear();
        }
        let texture=Arc::new(OwnedTexture{id:next_texture_id(),width,height,rgba});
        self.decoded.insert(key,Arc::clone(&texture));
        texture
    }
    fn snapshot(&mut self, io: &dyn GuestIo, crt: &CrtState, surface: u32, keyed: bool)
        -> Result<std::sync::Arc<OwnedTexture>, String>
    {
        use std::sync::Arc;
        let Some(packed) = common_packed_texture(io, crt, surface, keyed)? else {
            let (width, height, rgba) = surface_rgba_texture_with_key(io, crt, surface, keyed)?;
            return Ok(self.decoded_snapshot((surface,keyed),width,height,rgba));
        };
        // Larger packed HUD/atlas snapshots can also be compared before decoding.
        // Limit both individual payload and total retained packed+RGBA storage.
        let decoded_bytes=packed.width as usize*packed.height as usize*4;
        let cacheable = decoded_bytes <= 1024*1024 && packed.raw.len() <= 512*1024;
        if !cacheable {
            return Ok(self.decoded_snapshot((surface,keyed),packed.width,packed.height,packed.decode_gpu()?));
        }
        let key = (surface, keyed);
        if let Some((previous, texture)) = self.snapshots.get(&key) {
            if previous.same_pixels(&packed) {
                return Ok(Arc::clone(texture));
            }
        }
        let bytes=packed.raw.len()+decoded_bytes;
        let previous_bytes=self.snapshots.get(&key).map_or(0,|(p,t)|p.raw.len()+t.rgba.len());
        if (previous_bytes==0 && self.snapshots.len()>=TEXTURE_CACHE_SLOTS) ||
            self.packed_bytes-previous_bytes+bytes>32*1024*1024 {
            self.snapshots.clear();
            self.packed_bytes=0;
        }
        // Retain immutable pixels for queued draws even if this surface is
        // subsequently modified or reused by the guest.
        let texture = Arc::new(OwnedTexture {
            id: next_texture_id(),
            width: packed.width,
            height: packed.height,
            rgba: keyed_gpu_pixels(packed.decode_gpu()?,keyed),
        });
        if let Some((old,previous))=self.snapshots.insert(key, (packed.into_owned(), Arc::clone(&texture))) {
            self.packed_bytes-=old.raw.len()+previous.rgba.len();
        }
        self.packed_bytes+=bytes;
        Ok(texture)
    }
}

#[derive(Debug)]
pub struct DevicePrototype {
    state: RenderState,
    bound_texture: u32,
    shade_mode: u32,
    clear_color: u32,
    // Restore the prior implicit clear color if a pending explicit clear is aborted.
    saved_clear_color: Option<u32>,
    pending_clear_flags: u32,
    pending_clear_rect: Option<TransferRect>,
    preserve_guest_depth: bool,
    textures: std::collections::BTreeMap<u32, u32>,
    next_handle: u32,
    texture_cache: TextureCache,
    pending_rects: Vec<SceneDraw>,
    scene: Option<Vec<SceneDraw>>,
    scene_bytes: usize,
    completed: SubmissionStats,
}
/// Internal completed submission counters, not native D3DSTATS semantics.
#[derive(Debug,Default,Clone,Copy,PartialEq,Eq)]
pub struct SubmissionStats {
    pub scenes:u64,
    pub draws:u64,
    pub vertices:u64,
    pub triangles:u64,
}
impl SubmissionStats {
    /// Legacy six-DWORD D3DSTATS wire layout. These are completed
    /// submission counts, not measured post-clipping raster statistics.
    pub fn encode_legacy(self)->[u8;24] {
        let narrow=|n:u64| n.min(u64::from(u32::MAX)) as u32;
        let words=[24,narrow(self.triangles),0,0,0,narrow(self.vertices)];
        let mut bytes=[0;24];
        for (dst,word) in bytes.chunks_exact_mut(4).zip(words) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }
    fn record(&mut self,scene:&[SceneDraw]) {
        self.scenes=self.scenes.saturating_add(1);
        for item in scene {
            if item.clear.is_some(){continue;}
            let draw=&item.draw;
            let n=draw.indices.as_ref().map_or(draw.vertices.len(),Vec::len) as u64;
            let triangles=match draw.topology { TriangleTopology::List=>n/3,TriangleTopology::Points|TriangleTopology::Lines|TriangleTopology::LineStrip=>0,_=>n.saturating_sub(2) };
            self.draws=self.draws.saturating_add(1);
            self.vertices=self.vertices.saturating_add(draw.vertices.len() as u64);
            self.triangles=self.triangles.saturating_add(triangles);
        }
    }
}
impl Default for DevicePrototype {
    fn default() -> Self {
        Self { state: RenderState::opaque(false), bound_texture: 0, shade_mode: 2, clear_color: 0xff000000, saved_clear_color:None, pending_clear_flags: 0, pending_clear_rect:None, preserve_guest_depth:false,
            textures: Default::default(), next_handle: 1, texture_cache: Default::default(), pending_rects: Vec::new(), scene: None, scene_bytes: 0, completed: SubmissionStats::default() }
    }
}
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

// A previous pending or ordered depth reset can establish depth for a later
// color-only clear. Require full containment by a single known reset for
// each requested rectangle; do not assume that overlapping clears cover gaps.
fn clear_rect_contains(outer:TransferRect,inner:TransferRect)->bool {
    if inner.width==0 || inner.height==0 || inner.x<outer.x || inner.y<outer.y {return false;}
    match (outer.x.checked_add(outer.width),outer.y.checked_add(outer.height),
           inner.x.checked_add(inner.width),inner.y.checked_add(inner.height)) {
        (Some(or),Some(ob),Some(ir),Some(ib))=>ir<=or && ib<=ob,
        _=>false,
    }
}
fn clear_needs_preserved_depth(device:&DevicePrototype,rects:&[TransferRect],flags:u32)->bool {
    if flags!=1 {return false;}
    let scene=device.scene.as_ref().unwrap_or(&device.pending_rects);
    // Live geometry only establishes the existing render-depth path for
    // its own snapshotted viewport. A draw in the main view does not make
    // an untouched rear-view rectangle safe for an initial color clear.
    rects.iter().any(|&rect|{
        let live=scene.iter().any(|s|s.clear.is_none() &&
            s.clip.is_some_and(|r|clear_rect_contains(r,rect)));
        let pending=device.pending_clear_flags&2!=0 &&
            device.pending_clear_rect.is_some_and(|r|clear_rect_contains(r,rect));
        !live && !pending && !scene.iter().any(|draw|draw.clear.is_some_and(|(flags,_)|flags&2!=0)
            && draw.clip.is_some_and(|r|clear_rect_contains(r,rect)))
    })
}

// Draws retain the viewport active at submission, not EndScene. For a
// mixed scene transfer the bounding union once and seed untouched gaps.
// An initial clear also contributes to the union; mixed scenes replay
// it after importing the guest color, using a scissored command.
fn scene_draw_region(scene:&[SceneDraw],fallback:TransferRect,clear:Option<TransferRect>)->Result<(TransferRect,bool),String>{
    let first=clear.or_else(||scene.first().map(|s|s.clip.unwrap_or(fallback))).unwrap_or(fallback);
    let mut bounds=first;
    let mut mixed=false;
    for draw in scene {
        let r=draw.clip.unwrap_or(fallback);
        if r!=first {
            mixed=true;
            let right=bounds.x.checked_add(bounds.width).ok_or("viewport union overflow")?.max(r.x.checked_add(r.width).ok_or("viewport union overflow")?);
            let bottom=bounds.y.checked_add(bounds.height).ok_or("viewport union overflow")?.max(r.y.checked_add(r.height).ok_or("viewport union overflow")?);
            bounds.x=bounds.x.min(r.x);bounds.y=bounds.y.min(r.y);
            bounds.width=right-bounds.x;bounds.height=bottom-bounds.y;
        }
    }
    Ok((bounds,mixed))
}


fn scene_preserve_color(mode: &str, modern_resolution: bool, flags: u32) -> bool {
    if mode == "preserve" { return true; }
    if flags & 1 != 0 { return false; }
    if flags & 2 != 0 { return true; }
    mode == "compose" || (modern_resolution && mode.is_empty())
}

#[test]
fn composition_color_load_honors_explicit_clear_and_legacy_default() {
    assert!(!scene_preserve_color("", false, 0));
    assert!(scene_preserve_color("", true, 0));
    assert!(scene_preserve_color("compose", false, 0));
    assert!(!scene_preserve_color("compose", true, 3));
    assert!(!scene_preserve_color("", true, 3));
    assert!(scene_preserve_color("clear", false, 2));
    assert!(!scene_preserve_color("clear", true, 0));
    assert!(scene_preserve_color("preserve", false, 3));
    assert!(!modern_composition_resolution(true,640,480));
    assert!(!modern_composition_resolution(true,1024,768));
    assert!(modern_composition_resolution(true,1280,720));
    assert!(modern_composition_resolution(true,1920,1080));
    assert!(!modern_composition_resolution(false,1920,1080));
    assert!(scene_import_guest_depth(0));
    assert!(!scene_import_guest_depth(2));
    assert!(!scene_import_guest_depth(3));
}

#[test]
fn composition_clear_request_survives_begin_and_is_consumed_once() {
    let mut d = DevicePrototype::default();
    d.pending_clear_flags = 3;
    d.begin_scene().unwrap();
    assert_eq!(d.pending_clear_flags,3);
    d.end_scene().unwrap();
    assert_eq!(d.pending_clear_flags,0);
    d.pending_clear_flags = 2;
    d.begin_scene().unwrap();
    d.abort_scene();
    assert_eq!(d.pending_clear_flags,0);
}

#[test]
fn ordered_clear_dispatch_policy_preserves_initial_and_live_depth(){
    let mut d=DevicePrototype::default();
    let left=TransferRect{x:0,y:0,width:8,height:8};
    let right=TransferRect{x:8,y:0,width:8,height:8};
    assert_eq!(d.queue_viewport_clear(left,1,0xff00ff00,false),0x80004001);
    assert_eq!(d.queue_viewport_clear(left,2,0,false),0);
    assert_eq!(d.queue_viewport_clear(left,1,0xff00ff00,false),0);
    assert_eq!(d.pending_clear_flags,3);
    d.begin_scene().unwrap();
    assert_eq!(d.queue_viewport_clear(right,2,0,false),0);
    assert_eq!(d.scene.as_ref().unwrap()[0].clear,Some((2,0)));
    d.scene.as_mut().unwrap().push(SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,
        vertices:Vec::new(),indices:None},state:RenderState::opaque(true),texture:None,clip:Some(right),clear:None});
    assert_eq!(d.queue_viewport_clear(right,1,0xffff0000,false),0);
    let scene=d.end_scene().unwrap();
    assert_eq!(scene.len(),3);
    assert_eq!(scene[2].clear,Some((1,0xffff0000)));
    assert_eq!(d.submission_stats().draws,1);
    assert_eq!(d.pending_clear_flags,0);
}

fn clip_viewport_clear(v:TransferRect,[x,y,r,b]:[i32;4])->Result<Option<TransferRect>,()> {
    if r<=x || b<=y {return Err(());}
    let left=v.x.max(x.max(0) as u32);
    let top=v.y.max(y.max(0) as u32);
    let right=v.x.checked_add(v.width).ok_or(())?.min(r.max(0) as u32);
    let bottom=v.y.checked_add(v.height).ok_or(())?.min(b.max(0) as u32);
    if left>=right || top>=bottom {return Ok(None);}
    Ok(Some(TransferRect{x:left,y:top,width:right-left,height:bottom-top}))
}

#[test]
fn viewport_rectangle_clear_clips_signed_edges_without_overflow(){
    let vp=TransferRect{x:4,y:3,width:16,height:8};
    assert_eq!(clip_viewport_clear(vp,[i32::MIN,-1,i32::MAX,12]),Ok(Some(vp)));
    assert_eq!(clip_viewport_clear(vp,[10,6,24,14]),Ok(Some(TransferRect{x:10,y:6,width:10,height:5})));
    assert_eq!(clip_viewport_clear(vp,[-12,2,4,8]),Ok(None));
    assert_eq!(clip_viewport_clear(vp,[9,2,8,8]),Err(()));
}

#[test]
fn viewport_rectangle_clear_list_is_ordered_and_atomic(){
    let mut d=DevicePrototype::default();
    let vp=TransferRect{x:0,y:0,width:16,height:8};
    let l=TransferRect{x:1,y:1,width:3,height:3};
    let r=TransferRect{x:11,y:1,width:3,height:3};
    let outside=TransferRect{x:15,y:1,width:2,height:4};
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l,r],2,0,false),0);
    assert_eq!(d.queue_viewport_clear(vp,3,0xff112233,false),0);
    d.begin_scene().unwrap();
    let queued=d.end_scene().unwrap();
    assert_eq!(queued.len(),3);
    assert_eq!(queued[0].clip,Some(l));
    assert_eq!(queued[1].clip,Some(r));
    assert_eq!(queued[2].clear,Some((3,0xff112233)));
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l],3,0,false),0);
    d.abort_scene();
    assert!(d.pending_rects.is_empty());
    d.begin_scene().unwrap();
    assert_eq!(d.queue_viewport_clear(vp,3,0xff000000,false),0);
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l,outside],1,0xff000000,false),0x80070057);
    assert!(d.scene.as_ref().unwrap().is_empty());
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l,r],1,0xff00ff00,false),0);
    let scene=d.end_scene().unwrap();
    assert_eq!(scene.len(),2);
    assert_eq!(scene[0].clip,Some(l));
    assert_eq!(scene[1].clip,Some(r));
    assert!(scene.iter().all(|s|s.clear==Some((1,0xff00ff00))));
    assert_eq!(d.submission_stats().draws,0);
}

/// Internal object registry for the future guest COM adapter. IDs here are
/// logical tokens, never guest pointers or provider addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind { Direct3D, Device, Texture, Viewport, Material }

#[derive(Debug)]
enum ObjectPayload {
    Direct3D,
    Device { target: u32, device: DevicePrototype, viewports: Vec<u32>, current: Option<u32>, materials: Vec<u32> },
    Texture { surface: u32 },
    Viewport { parameters: Option<ViewportParameters>, background: u32 },
    Material { bytes: [u8;80] },
}
impl ObjectPayload {
    fn kind(&self) -> ObjectKind {
        match self {
            Self::Direct3D => ObjectKind::Direct3D,
            Self::Device { .. } => ObjectKind::Device,
            Self::Texture { .. } => ObjectKind::Texture,
            Self::Viewport { .. } => ObjectKind::Viewport,
            Self::Material { .. } => ObjectKind::Material,
        }
    }
}
#[derive(Debug)]
struct ObjectEntry {
    refs: u32,
    parent: Option<u32>,
    payload: ObjectPayload,
}
#[derive(Debug, Default)]
pub struct ObjectRegistry {
    next: u32,
    objects: std::collections::BTreeMap<u32, ObjectEntry>,
}
impl ObjectRegistry {
    fn insert(&mut self, parent: Option<u32>, payload: ObjectPayload) -> Result<u32, String> {
        if self.objects.len() >= 4096 { return Err("D3D object limit".into()); }
        let id = self.next.checked_add(1).ok_or("D3D object ID exhaustion")?;
        if let Some(p) = parent { self.add_ref(p)?; }
        self.next = id;
        self.objects.insert(id, ObjectEntry { refs: 1, parent, payload });
        Ok(id)
    }
    pub fn create_root(&mut self) -> Result<u32, String> {
        self.insert(None, ObjectPayload::Direct3D)
    }
    pub fn kind(&self, id: u32) -> Result<ObjectKind, String> {
        Ok(self.objects.get(&id).ok_or("unknown D3D object")?.payload.kind())
    }
    fn require_kind(&self, id: u32, kind: ObjectKind) -> Result<(), String> {
        if self.kind(id)? != kind { return Err("wrong D3D object type".into()); }
        Ok(())
    }
    pub fn create_device(&mut self, crt: &CrtState, root: u32, target: u32) -> Result<u32, String> {
        self.require_kind(root, ObjectKind::Direct3D)?;
        let surface = crt.ddraw.surfaces.get(&target).ok_or("unknown render target")?;
        if surface.lost || surface.locked || surface.dc_count != 0 || surface.bpp != 16 ||
            surface.pixel_format.bit_count != 16 || surface.pixel_format.flags & 0x40 == 0 ||
            (surface.pixel_format.red_mask,surface.pixel_format.green_mask,surface.pixel_format.blue_mask,surface.pixel_format.alpha_mask) != (0xf800,0x07e0,0x001f,0) ||
            surface.width == 0 || surface.height == 0 || surface.width > 4096 || surface.height > 4096 || surface.pitch < surface.width*2 {
            return Err("unsupported or unavailable render target".into());
        }
        self.insert(Some(root), ObjectPayload::Device { target, device: DevicePrototype::default(), viewports: Vec::new(), current: None, materials: Vec::new() })
    }
    pub fn create_texture(&mut self, crt: &CrtState, surface: u32) -> Result<u32, String> {
        if !crt.ddraw.surfaces.contains_key(&surface) { return Err("unknown texture surface".into()); }
        self.insert(None, ObjectPayload::Texture { surface })
    }
    pub fn create_viewport(&mut self, root: u32) -> Result<u32, String> {
        self.require_kind(root, ObjectKind::Direct3D)?;
        self.insert(Some(root), ObjectPayload::Viewport { parameters: None, background: 0 })
    }
    pub fn add_ref(&mut self, id: u32) -> Result<u32, String> {
        let entry = self.objects.get_mut(&id).ok_or("unknown D3D object")?;
        entry.refs = entry.refs.checked_add(1).ok_or("D3D reference overflow")?;
        Ok(entry.refs)
    }
    pub fn release(&mut self, id: u32) -> Result<u32, String> {
        let entry = self.objects.get_mut(&id).ok_or("unknown D3D object")?;
        entry.refs -= 1;
        let refs = entry.refs;
        if refs == 0 {
            let entry = self.objects.remove(&id).expect("registered object");
            match entry.payload {
                ObjectPayload::Device { viewports, materials, .. } => {
                    for viewport in viewports { self.release(viewport)?; }
                    for material in materials { self.release(material)?; }
                }
                ObjectPayload::Viewport { background, .. } if background != 0 => { self.release(background)?; }
                _ => {}
            }
            if let Some(parent) = entry.parent { self.release(parent)?; }
        }
        Ok(refs)
    }
    /// Same-interface identity only. Cross-interface QI belongs to the
    /// eventual guest adapter, including canonical IUnknown identity.
    pub fn query_same_kind(&mut self, id: u32, kind: ObjectKind) -> Result<u32, String> {
        self.require_kind(id,kind)?;
        self.add_ref(id)?;
        Ok(id)
    }
    pub fn device_mut(&mut self, id: u32) -> Result<&mut DevicePrototype, String> {
        match &mut self.objects.get_mut(&id).ok_or("unknown D3D object")?.payload {
            ObjectPayload::Device { device, .. } => Ok(device),
            _ => Err("not a D3D device".into()),
        }
    }
    pub fn target(&self, id: u32) -> Result<u32, String> {
        match &self.objects.get(&id).ok_or("unknown D3D object")?.payload {
            ObjectPayload::Device { target, .. } => Ok(*target),
            _ => Err("not a D3D device".into()),
        }
    }
    pub fn set_viewport_parameters(&mut self, id:u32, parameters:ViewportParameters) -> Result<(),String> {
        self.set_viewport_parameters_with_target(None,id,parameters)
    }
    fn set_viewport_parameters_with_target(&mut self,crt:Option<&CrtState>,id:u32,parameters:ViewportParameters)->Result<(),String>{
        parameters.validate()?;
        // Earlier TL submissions and clear commands own their rectangles.
        // A live update is safe if every affected active target can accept
        // the new parameters; never mutate on a failed preflight.
        for entry in self.objects.values() {
            if let ObjectPayload::Device{current:Some(v),device,target,..}=&entry.payload {
                if *v==id && device.scene.is_some() {
                    let surface=crt.and_then(|c|c.ddraw.surfaces.get(target)).ok_or("active viewport update requires a valid target")?;
                    parameters.validate_target(surface.width,surface.height)?;
                    if parameters.min_z!=0.0 || parameters.max_z!=1.0 {return Err("nondefault viewport depth range unsupported".into());}
                }
            }
        }
        match &mut self.objects.get_mut(&id).ok_or("unknown viewport")?.payload {
            ObjectPayload::Viewport { parameters: stored, .. } => { *stored = Some(parameters); Ok(()) }
            _ => Err("not a viewport".into()),
        }
    }
    pub fn viewport_parameters(&self,id:u32) -> Result<ViewportParameters,String> {
        match &self.objects.get(&id).ok_or("unknown viewport")?.payload {
            ObjectPayload::Viewport { parameters: Some(v), .. } => Ok(*v),
            _ => Err("viewport parameters unavailable".into()),
        }
    }
    /// Resolve the selected viewport to a transfer rectangle. An absent
    /// selection uses the full target; a selected but unset viewport fails.
    pub fn scene_transfer_rect(&self,crt:&CrtState,device:u32) -> Result<TransferRect,String> {
        let target = self.target(device)?;
        let surface = crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
        let current = match &self.objects.get(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { current,.. } => *current,
            _ => return Err("not a device".into()),
        };
        let rect = if let Some(id) = current {
            let v = self.viewport_parameters(id)?;
            v.validate_target(surface.width,surface.height)?;
            if v.min_z != 0.0 || v.max_z != 1.0 {
                return Err("nondefault viewport depth range unsupported".into());
            }
            TransferRect { x:v.x,y:v.y,width:v.width,height:v.height }
        } else {
            TransferRect { x:0,y:0,width:surface.width,height:surface.height }
        };
        rect.validate(surface.width,surface.height)?;
        Ok(rect)
    }
    // EndScene must not revalidate an unused selection in a clear-only
    // scene. When all submitted work has an explicit snapshot, it needs
    // only the actual render target and the recorded rectangles.
    fn scene_flush_region(&self,crt:&CrtState,id:u32)->Result<(TransferRect,bool),String>{
        let target=self.target(id)?;
        let surface=crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
        let device=match &self.objects.get(&id).ok_or("unknown device")?.payload{
            ObjectPayload::Device{device,..}=>device,
            _=>return Err("not a device".into()),
        };
        let scene=device.scene.as_ref().ok_or("no active scene")?;
        let recorded=device.pending_clear_rect.or_else(||scene.first().and_then(|s|s.clip));
        let fallback=match recorded{
            Some(rect) if scene.iter().all(|s|s.clip.is_some())=>rect,
            _=>self.scene_transfer_rect(crt,id)?,
        };
        let (region,mixed)=scene_draw_region(scene,fallback,device.pending_clear_rect)?;
        region.validate(surface.width,surface.height)?;
        Ok((region,mixed))
    }
    pub fn validate_current_viewport(&self,crt:&CrtState,device:u32) -> Result<(),String> {
        let target = self.target(device)?;
        let surface = crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
        let viewport = self.current_viewport(device)?;
        self.viewport_parameters(viewport)?.validate_target(surface.width,surface.height)
    }
    pub fn attach_viewport(&mut self, device: u32, viewport: u32) -> Result<(),String> {
        self.require_kind(device,ObjectKind::Device)?;
        self.require_kind(viewport,ObjectKind::Viewport)?;
        if self.objects[&device].parent != self.objects[&viewport].parent {
            return Err("viewport belongs to another root".into());
        }
        if let ObjectPayload::Device { viewports, .. } = &self.objects[&device].payload {
            if viewports.contains(&viewport) { return Err("viewport already attached".into()); }
        }
        self.add_ref(viewport)?;
        if let ObjectPayload::Device { viewports, .. } = &mut self.objects.get_mut(&device).unwrap().payload {
            viewports.push(viewport);
        }
        Ok(())
    }
    pub fn detach_viewport(&mut self, device: u32, viewport: u32) -> Result<(),String> {
        // Nonselected viewports can be released while queued draws retain
        // their independent clips. Do not implicitly select the full target.
        if matches!(&self.objects.get(&device).ok_or("unknown device")?.payload,
            ObjectPayload::Device{current:Some(v),device,..} if *v==viewport && device.scene.is_some()) {
            return Err("current viewport detach during scene unsupported".into());
        }
        match &mut self.objects.get_mut(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { viewports, current, .. } => {
                let index = viewports.iter().position(|&v| v == viewport).ok_or("viewport not attached")?;
                viewports.remove(index);
                if *current == Some(viewport) { *current = None; }
            }
            _ => return Err("not a device".into()),
        }
        self.release(viewport)?;
        Ok(())
    }
    pub fn set_current_viewport(&mut self, crt:&CrtState,device: u32, viewport: u32) -> Result<(),String> {
        // Submitted TL draws already own their clip rectangle. A valid
        // selection change does not reinterpret earlier queued commands.
        // Before selecting during a scene, reject unset/out-of-bounds or
        // unrepresentable depth ranges without changing the old selection.
        if self.device_mut(device)?.scene.is_some() {
            let v=self.viewport_parameters(viewport)?;
            let target=self.target(device)?;
            let surface=crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
            v.validate_target(surface.width,surface.height)?;
            if v.min_z!=0.0 || v.max_z!=1.0 {return Err("nondefault viewport depth range unsupported".into());}
        }
        match &mut self.objects.get_mut(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { viewports, current, .. } if viewports.contains(&viewport) => {
                *current = Some(viewport); Ok(())
            }
            _ => Err("viewport not attached".into()),
        }
    }
    pub fn next_viewport(&self,device:u32,reference:Option<u32>,flags:u32) -> Result<u32,String> {
        let viewports=match &self.objects.get(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { viewports,.. }=>viewports,
            _=>return Err("not a device".into()),
        };
        let result=match flags {
            2=>viewports.first(),
            4=>viewports.last(),
            1=>{
                let reference=reference.ok_or("missing reference viewport")?;
                let i=viewports.iter().position(|&v|v==reference).ok_or("reference viewport not attached")?;
                viewports.get(i+1)
            }
            _=>return Err("invalid viewport enumeration flag".into()),
        };
        result.copied().ok_or_else(||"no matching viewport".into())
    }
    pub fn current_viewport(&self, device: u32) -> Result<u32,String> {
        match &self.objects.get(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { current: Some(v), .. } => Ok(*v),
            _ => Err("no current viewport".into()),
        }
    }
    pub fn texture_surface(&self,id:u32) -> Result<u32,String> {
        match &self.objects.get(&id).ok_or("unknown texture")?.payload {
            ObjectPayload::Texture { surface } => Ok(*surface),
            _ => Err("not a texture".into()),
        }
    }
    /// Report surfaces that must remain alive while logical objects exist.
    /// The DirectDraw owner must consume this information before destroying
    /// any surface; this helper itself does not alter DirectDraw refcounts.
    /// Unique backing surfaces requiring a lifetime pin. A device may
    /// reference the same surface through its target and texture handles.
    pub fn required_surfaces(&self)->std::collections::BTreeSet<u32> {
        let mut surfaces=std::collections::BTreeSet::new();
        for entry in self.objects.values() {
            match &entry.payload {
                ObjectPayload::Texture { surface }=>{ surfaces.insert(*surface); }
                ObjectPayload::Device { target,device,.. }=>{
                    surfaces.insert(*target);
                    surfaces.extend(device.textures.values().copied());
                }
                _=>{}
            }
        }
        surfaces
    }
    pub fn surface_users(&self,surface:u32) -> usize {
        self.objects.values().filter(|entry| match &entry.payload {
            ObjectPayload::Texture { surface:s } => *s == surface,
            ObjectPayload::Device { target,device,.. } => *target == surface || device.textures.values().any(|&s| s == surface),
            _ => false,
        }).count()
    }
    pub fn texture_handle(&mut self, crt: &CrtState, texture: u32, device: u32) -> Result<u32, String> {
        let surface = match &self.objects.get(&texture).ok_or("unknown D3D object")?.payload {
            ObjectPayload::Texture { surface } => *surface,
            _ => return Err("not a D3D texture".into()),
        };
        self.device_mut(device)?.register_texture(crt,surface)
    }
}

// ABI facts cross-checked against Wine include/d3d.h (2026-12-27).
// https://github.com/wine-mirror/wine/blob/master/include/d3d.h
// Counts include the implicit this pointer and use 32-bit stack slots.
pub const IID_HAL_DEVICE: [u8;16] = [0xe0,0x3d,0xe6,0x84,0xaa,0x46,0xcf,0x11,0x81,0x6f,0,0,0xc0,0x20,0x15,0x6e];
pub const IID_UNKNOWN: [u8;16] = [0,0,0,0,0,0,0,0,0xc0,0,0,0,0,0,0,0x46];
pub const IID_D3D2: [u8;16] = [0xc1,0x1e,0xae,0x6a,0x2a,0x66,0xd0,0x11,0x88,0x9d,0,0xaa,0,0xbb,0xb7,0x6a];
const fn related_iid(first: u8) -> [u8;16] {
    [first,0x15,0x28,0x93,0xf8,0x8c,0xd0,0x11,0x89,0xab,0,0xa0,0xc9,0x05,0x41,0x29]
}
pub const IID_DEVICE2: [u8;16] = related_iid(1);
pub const IID_TEXTURE2: [u8;16] = related_iid(2);
pub const IID_VIEWPORT2: [u8;16] = related_iid(0);

impl ObjectKind {
    pub fn iid(self) -> [u8;16] {
        match self { Self::Direct3D => IID_D3D2, Self::Device => IID_DEVICE2,
            Self::Texture => IID_TEXTURE2, Self::Viewport => IID_VIEWPORT2, Self::Material => related_iid(3) }
    }
    pub fn argument_counts(self) -> &'static [u8] {
        match self {
            Self::Direct3D => &[3,1,1,3,3,3,3,3,4],
            Self::Device => &[3,1,1,3,3,2,2,2,4,3,1,1,2,2,2,3,2,4,6,2,2,2,3,3,3,3,3,3,3,6,8,2,2],
            Self::Texture => &[3,1,1,3,3,2],
            Self::Viewport => &[3,1,1,2,2,2,5,3,2,3,2,3,4,2,2,4,2,2],
            Self::Material => &[3,1,1,2,2,3],
        }
    }
    pub fn stack_bytes(self, slot: usize) -> Option<u32> {
        self.argument_counts().get(slot).map(|&n| u32::from(n)*4)
    }
}
impl ObjectRegistry {
    /// Logical same-interface QI. The guest adapter must still unify
    /// IUnknown with the underlying DirectDraw identity where appropriate.
    pub fn query_iid(&mut self, id: u32, iid: &[u8;16]) -> Result<u32,String> {
        let kind = self.kind(id)?;
        if *iid != kind.iid() && *iid != IID_UNKNOWN { return Err("unsupported D3D interface".into()); }
        self.add_ref(id)?;
        Ok(id)
    }
    /// Decode only methods whose effects can be represented without a guest
    /// output pointer, callback, or backend flush. Never fake other success.
    pub fn invoke_device_input(&mut self, io: &dyn GuestIo, crt: &CrtState, slot: usize, args: &[u32]) -> Result<(),String> {
        if ObjectKind::Device.argument_counts().get(slot).copied().map(usize::from) != Some(args.len()) {
            return Err("invalid D3D device argument count".into());
        }
        let clip=if matches!(slot,29|30) {Some(self.scene_transfer_rect(crt,args[0])?)}else{None};
        let device = self.device_mut(args[0])?;
        match slot {
            10 => device.begin_scene(),
            23 => device.set_render_state(args[1],args[2]),
            29 | 30 => {
                let flags = args[args.len()-1];
                // WAIT, DONOTCLIP, DONOTUPDATEEXTENTS, DONOTLIGHT only.
                if flags & !0x1d != 0 { return Err("unsupported draw flags".into()); }
                let indices = if slot == 30 { Some((args[5],args[6])) } else { None };
                let draw = read_triangle_draw(io,args[1],args[2],args[3],args[4],indices)?;
                device.submit(io,crt,draw)?;
                device.scene.as_mut().and_then(|s|s.last_mut()).ok_or("missing submitted draw")?.clip=clip;
                Ok(())
            }
            _ => Err("D3D method requires unimplemented guest adapter".into()),
        }
    }
}

/// Detached guest adapter. Provider bases must be supplied by the CPU
/// dispatcher after checking its reserved address ranges. Not registered yet.
#[derive(Debug)]
pub struct GuestAdapter {
    pub registry: ObjectRegistry,
    pointers: std::collections::BTreeMap<u32,u32>,
    reverse: std::collections::BTreeMap<u32,u32>,
    bases: [u32;5],
    allocations: std::collections::BTreeMap<u32,(u32,u32)>,
    retirement_failures: u64,
    surface_pins: SurfacePins,
    roots: std::collections::BTreeMap<u32,u32>,
    texture_views: std::collections::BTreeMap<u32,u32>,
    #[cfg(feature = "d3d2-gpu-test")]
    gpu_target: Option<gpu_test::Target>,
}
impl ObjectKind {
    fn ordinal(self) -> usize {
        match self { Self::Direct3D => 0, Self::Device => 1, Self::Texture => 2, Self::Viewport => 3, Self::Material => 4 }
    }
}
impl GuestAdapter {
    pub fn new(bases: [u32;5]) -> Result<Self,String> {
        let kinds = [ObjectKind::Direct3D,ObjectKind::Device,ObjectKind::Texture,ObjectKind::Viewport,ObjectKind::Material];
        for (i,&base) in bases.iter().enumerate() {
            let end = u64::from(base) + kinds[i].argument_counts().len() as u64 * 4;
            if base == 0 || base % 4 != 0 || end > u64::from(u32::MAX)+1 {
                return Err("invalid D3D provider range".into());
            }
            for j in 0..i {
                let other_end = u64::from(bases[j]) + kinds[j].argument_counts().len() as u64 * 4;
                if u64::from(base) < other_end && u64::from(bases[j]) < end {
                    return Err("overlapping D3D provider ranges".into());
                }
            }
        }
        Ok(Self { registry: Default::default(), pointers: Default::default(), reverse: Default::default(), bases, allocations: Default::default(), retirement_failures:0, surface_pins:Default::default(), roots:Default::default(), texture_views:Default::default(),
            #[cfg(feature = "d3d2-gpu-test")]
            gpu_target: None,
        })
    }
    /// Explicit synchronization boundary for the future live provider.
    /// Call before returning newly published objects to guest execution.
    pub fn reconcile_surface_pins(&mut self,crt:&mut CrtState,io:&mut dyn GuestIo)->Result<(),String> {
        let (acquire,release)=self.surface_pins.plan(&self.registry);
        for surface in acquire {
            let base=crate::dispatch::ddraw_pin_d3d_surface(crt,surface)
                .map_err(|e|format!("{e:?}"))?;
            if base!=surface {
                crate::dispatch::ddraw_unpin_d3d_surface(crt,io,base)
                    .map_err(|e|format!("{e:?}"))?;
                return Err("noncanonical D3D surface dependency".into());
            }
            self.surface_pins.acquired(surface)?;
        }
        for surface in release {
            crate::dispatch::ddraw_unpin_d3d_surface(crt,io,surface)
                .map_err(|e|format!("{e:?}"))?;
            self.surface_pins.released(surface)?;
        }
        Ok(())
    }
    pub fn decode_provider(&self, address: u32) -> Option<(ObjectKind,usize,u32)> {
        for kind in [ObjectKind::Direct3D,ObjectKind::Device,ObjectKind::Texture,ObjectKind::Viewport,ObjectKind::Material] {
            if let Some(offset) = address.checked_sub(self.bases[kind.ordinal()]) {
                if offset % 4 == 0 {
                    let slot = (offset/4) as usize;
                    if let Some(bytes) = kind.stack_bytes(slot) { return Some((kind,slot,bytes)); }
                }
            }
        }
        None
    }
    /// Publish one stable guest pointer for an existing logical object.
    /// Failed publication attempts release newly allocated blocks where safe.
    /// Successful publication records owned object and vtable allocations.
    pub fn publish(&mut self, io: &mut dyn GuestIo, id: u32) -> Result<u32,String> {
        let kind = self.registry.kind(id)?;
        if let Some(&ptr) = self.reverse.get(&id) { return Ok(ptr); }
        let count = kind.argument_counts().len();
        let vtable = io.allocate((count*4) as u32)?;
        if vtable == 0 { return Err("null guest vtable allocation".into()); }
        let ptr = match io.allocate(4) {
            Ok(ptr) => ptr,
            Err(e) => { let _ = io.free(vtable); return Err(e); }
        };
        if ptr == 0 || ptr == vtable || self.pointers.contains_key(&ptr) {
            let _ = io.free(vtable);
            return Err("invalid guest COM allocation".into());
        }
        let base = self.bases[kind.ordinal()];
        let publication = (|| {
            for slot in 0..count {
                io.write_provider_pointer(vtable+slot as u32*4,base+slot as u32*4)?;
            }
            io.write_u32(ptr,vtable)
        })();
        if let Err(e) = publication {
            let _ = io.free(ptr);
            let _ = io.free(vtable);
            return Err(e);
        }
        self.pointers.insert(ptr,id);
        self.reverse.insert(id,ptr);
        self.allocations.insert(id,(ptr,vtable));
        Ok(ptr)
    }
    pub fn resolve(&self, ptr: u32, kind: ObjectKind) -> Result<u32,String> {
        let id = *self.pointers.get(&ptr).ok_or("unknown guest D3D pointer")?;
        self.registry.require_kind(id,kind)?;
        Ok(id)
    }
    /// Remove stale identities before releasing guest storage. A failed
    /// allocator free is counted, not retried against potentially reused memory.
    pub fn prune(&mut self,io:&mut dyn GuestIo) {
        self.roots.retain(|_,id| self.registry.objects.contains_key(id));
        self.texture_views.retain(|_,id| self.registry.objects.contains_key(id));
        self.pointers.retain(|_,id| self.registry.objects.contains_key(id));
        self.reverse.retain(|id,_| self.registry.objects.contains_key(id));
        let dead:Vec<u32> = self.allocations.keys().copied()
            .filter(|id| !self.registry.objects.contains_key(id)).collect();
        for id in dead {
            if let Some((ptr,vtable))=self.allocations.remove(&id) {
                for address in [ptr,vtable] {
                    if io.free(address).is_err() {
                        self.retirement_failures=self.retirement_failures.saturating_add(1);
                    }
                }
            }
        }
    }
    pub fn retirement_failures(&self)->u64 { self.retirement_failures }
    pub fn published_objects(&self)->usize { self.allocations.len() }
    fn output_new(&mut self, io: &mut dyn GuestIo, id: u32, output: u32) -> Result<u32,String> {
        let result = self.publish(io,id).and_then(|ptr| io.write_u32(output,ptr));
        if let Err(e) = result {
            self.registry.release(id)?;
            self.prune(io);
            return Err(e);
        }
        Ok(0)
    }
    fn output_existing(&mut self, io: &mut dyn GuestIo, id: u32, output: u32) -> Result<u32,String> {
        if output == 0 { return Ok(0x80004003); }
        io.write_u32(output,0)?;
        self.registry.add_ref(id)?;
        self.output_new(io,id,output)
    }
    /// Detached IUnknown and input-method dispatch. Output writes happen
    /// before successful QI reference acquisition is committed.
    /// Live dispatch boundary: synchronize backing surfaces even when the
    /// logical call reports an error after changing registry state.
    pub fn invoke_live(&mut self,io:&mut dyn GuestIo,crt:&mut CrtState,address:u32,args:&[u32])->Result<u32,String> {
        // These inputs only mutate render state or append owned draw snapshots.
        // Neither changes the registry's target/texture dependencies or COM refs.
        // Keep full lifetime reconciliation on all other methods.
        if self.decode_provider(address).is_some_and(|(kind,slot,_)| lifetime_neutral_input(kind,slot)) {
            return self.invoke(io,crt,address,args);
        }
        self.reconcile_surface_pins(crt,io)?;
        let result=(|| {
            if self.decode_provider(address).map(|(kind,slot,_)|(kind,slot)) == Some((ObjectKind::Direct3D,8)) && args.len()==4 {
                if args[1]==0 || args[3]==0 { return Ok(0x80004003); }
                io.write_u32(args[3],0)?;
                if io.read_bytes(args[1],16)?.as_slice()!=IID_HAL_DEVICE.as_slice() { return Ok(0x80070057); }
                let target=crate::dispatch::ddraw_surface_base(crt,args[2]).ok_or("unknown render target")?;
                let root=self.resolve(args[0],ObjectKind::Direct3D)?;
                let id=self.registry.create_device(crt,root,target)?;
                if let Err(e)=self.reconcile_surface_pins(crt,io) {
                    self.registry.release(id)?;
                    return Err(e);
                }
                return self.output_new(io,id,args[3]);
            }
            self.invoke(io,crt,address,args)
        })();
        self.prune(io);
        let sync=self.reconcile_surface_pins(crt,io);
        match (result,sync) {
            (Ok(value),Ok(()))=>Ok(value),
            (Err(error),Ok(()))=>Err(error),
            (Ok(_),Err(error))=>Err(format!("D3D lifetime synchronization failed: {error}")),
            (Err(call),Err(sync))=>Err(format!("D3D call failed: {call}; lifetime synchronization failed: {sync}")),
        }
    }

    /// Publish a root for a verified DirectDraw QueryInterface route.
    pub fn create_root_output(&mut self,io:&mut dyn GuestIo,output:u32)->Result<u32,String> {
        if output==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
        io.write_u32(output,0)?;
        let root=self.registry.create_root()?;
        self.output_new(io,root,output)
    }

    pub fn root_view(&mut self,io:&mut dyn GuestIo,owner:u32,output:u32)->Result<u32,String> {
        if output==0 { return Ok(0x80004003); }
        self.prune(io);
        if let Some(&id)=self.roots.get(&owner) { return self.output_existing(io,id,output); }
        io.write_u32(output,0)?;
        let id=self.registry.create_root()?;
        let result=self.output_new(io,id,output)?;
        self.roots.insert(owner,id);
        Ok(result)
    }
    pub fn texture_view(&mut self,io:&mut dyn GuestIo,crt:&mut CrtState,surface:u32,output:u32)->Result<u32,String> {
        if output==0 { return Ok(0x80004003); }
        self.prune(io);
        if let Some(&id)=self.texture_views.get(&surface) { return self.output_existing(io,id,output); }
        io.write_u32(output,0)?;
        let id=self.registry.create_texture(crt,surface)?;
        if let Err(e)=self.reconcile_surface_pins(crt,io) {
            self.registry.release(id)?;
            return Err(e);
        }
        let result=self.output_new(io,id,output);
        self.reconcile_surface_pins(crt,io)?;
        if result.is_ok() { self.texture_views.insert(surface,id); }
        result
    }
    pub fn invoke(&mut self, io: &mut dyn GuestIo, crt: &CrtState, address: u32, args: &[u32]) -> Result<u32,String> {
        let (kind,slot,bytes) = self.decode_provider(address).ok_or("unknown D3D provider")?;
        if args.len() != (bytes/4) as usize { return Err("wrong D3D argument count".into()); }
        let id = self.resolve(args[0],kind)?;
        match slot {
            0 => {
                if args[1] == 0 || args[2] == 0 { return Ok(0x80004003); }
                let iid: [u8;16] = read_guest(io,args[1],1,16)?.try_into().map_err(|_| "short IID")?;
                io.write_u32(args[2],0)?;
                if iid != kind.iid() && iid != IID_UNKNOWN { return Ok(0x80004002); }
                self.registry.add_ref(id)?;
                if let Err(e) = io.write_u32(args[2],args[0]) {
                    self.registry.release(id)?;
                    return Err(e);
                }
                Ok(0)
            }
            1 => self.registry.add_ref(id),
            2 => { let refs = self.registry.release(id)?; self.prune(io); Ok(refs) }
            16 if kind == ObjectKind::Viewport => {
                if args[1] == 0 { return Ok(0x80004003); }
                if io.read_u32(args[1])? != 44 { return Ok(0x80070057); }
                let parameters = self.registry.viewport_parameters(id)?;
                io.write_bytes(args[1],&parameters.encode()?)?;
                Ok(0)
            }
            17 if kind == ObjectKind::Viewport => {
                if args[1] == 0 { return Ok(0x80004003); }
                let parameters = ViewportParameters::read(io,args[1])?;
                self.registry.set_viewport_parameters_with_target(Some(crt),id,parameters)?;
                Ok(0)
            }
            5 if kind == ObjectKind::Direct3D => {
                if args[1]==0 { return Ok(0x80004003); }
                io.write_u32(args[1],0)?;
                if args[2]!=0 { return Ok(0x80040110); }
                let mut bytes=[0u8;80];
                bytes[..4].copy_from_slice(&80u32.to_le_bytes());
                let material=self.registry.insert(Some(id),ObjectPayload::Material { bytes })?;
                self.output_new(io,material,args[1])
            }
            3 | 4 if kind == ObjectKind::Material => {
                if args[1]==0 { return Ok(0x80004003); }
                if io.read_u32(args[1])?!=80 { return Ok(0x80070057); }
                if let ObjectPayload::Material { bytes }=&mut self.registry.objects.get_mut(&id).unwrap().payload {
                    if slot==3 { *bytes=io.read_bytes(args[1],80)?.try_into().map_err(|_|"short material")?; }
                    else { io.write_bytes(args[1],bytes)?; }
                }
                Ok(0)
            }
            5 if kind == ObjectKind::Material => {
                if args[2]==0 { return Ok(0x80004003); }
                let device=self.resolve(args[1],ObjectKind::Device)?;
                if self.registry.objects[&device].parent!=self.registry.objects[&id].parent { return Ok(0x80070057); }
                io.write_u32(args[2],id)?;
                let registered=matches!(&self.registry.objects[&device].payload,ObjectPayload::Device { materials,.. } if materials.contains(&id));
                if !registered {
                    self.registry.add_ref(id)?;
                    if let ObjectPayload::Device { materials,.. }=&mut self.registry.objects.get_mut(&device).unwrap().payload { materials.push(id); }
                }
                Ok(0)
            }
            12 if kind == ObjectKind::Viewport => {
                let flags=args[3];
                if std::env::var_os("RECOIL_COMPOSITION_TRACE").is_some() {
                    eprintln!("COMPOSITION stage=VIEWPORT_CLEAR gen={} viewport={id:#010x} flags={flags:#x} count={} rect_ptr={:#010x}", crt.ddraw.primary_copies, args[1], args[2]);
                }
                if flags==0 || flags & !3 !=0 { return Ok(0x80070057); }
                let v=self.registry.viewport_parameters(id)?;
                let rect=TransferRect {x:v.x,y:v.y,width:v.width,height:v.height};
                // Intersect signed target coordinates before converting to unsigned extents.
                let mut rects=Vec::new();
                if args[1]==0 {rects.push(rect);} else {
                    if args[1] as usize>MAX_SCENE_DRAWS || args[2]==0 {return Ok(0x80070057);}
                    let len=args[1] as usize*16;
                    if args[2].checked_add(len as u32-1).is_none(){return Ok(0x80070057);}
                    let b=io.read_bytes(args[2],len)?;
                    if b.len()!=len{return Ok(0x80070057);}
                    for raw in b.chunks_exact(16) {
                        let word=|i:usize|i32::from_le_bytes(raw[i*4..i*4+4].try_into().unwrap());
                        let (x,y,r,b)=(word(0),word(1),word(2),word(3));
                        match clip_viewport_clear(rect,[x,y,r,b]) {
                            Ok(Some(part))=>rects.push(part),
                            Ok(None)=>continue,
                            Err(())=>return Ok(0x80070057),
                        }
                    }
                }
                if rects.is_empty(){return Ok(0);}
                let handle=match &self.registry.objects[&id].payload { ObjectPayload::Viewport {background,..}=>*background,_=>unreachable!() };
                let color=if flags&1==0 || handle==0 {0xff000000} else {
                    match &self.registry.objects.get(&handle).ok_or("missing background material")?.payload {
                        ObjectPayload::Material {bytes}=>material_clear_color(bytes)?,
                        _=>return Err("invalid background material".into()),
                    }
                };
                // Clear belongs to the viewport's device, not necessarily
                // the current drawing viewport. In a main/inset sequence a
                // caller can clear the inset before selecting it.
                let mut attached=self.registry.objects.iter().filter_map(|(&key,e)|match &e.payload {
                    ObjectPayload::Device {viewports,..} if viewports.contains(&id)=>Some(key),_=>None
                });
                let Some(first)=attached.next() else{return Ok(0x80004001);};
                let device_id=if attached.next().is_none(){first}else{
                    let mut selected=self.registry.objects.iter().filter_map(|(&key,e)|match &e.payload {
                        ObjectPayload::Device {current:Some(v),..} if *v==id=>Some(key),_=>None
                    });
                    let Some(selected_id)=selected.next() else{return Ok(0x80004001);};
                    if selected.next().is_some(){return Ok(0x80004001);}
                    selected_id
                };
                let target=self.registry.target(device_id)?;
                let surface=crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
                v.validate_target(surface.width,surface.height)?;
                if v.min_z!=0.0 || v.max_z!=1.0 {return Ok(0x80004001);}
                let depth_preservable={
                    let device=match &self.registry.objects.get(&device_id).ok_or("unknown D3D device")?.payload {
                        ObjectPayload::Device { device,.. }=>device,
                        _=>return Err("not a D3D device".into()),
                    };
                    if !clear_needs_preserved_depth(device,&rects,flags) {false} else {
                        let target=self.registry.target(device_id)?;
                        match crt.ddraw.surfaces.get(&target) {
                            Some(surface)=>!matches!(attached_guest_depth(io,crt,surface)?,
                                GuestDepthState::Unsupported),
                            None=>false,
                        }
                    }
                };
                let device=self.registry.device_mut(device_id)?;
                return Ok(device.queue_viewport_rect_clears(rect,&rects,flags,color,depth_preservable));
            }
            8 | 9 if kind == ObjectKind::Viewport => {
                if slot==8 {
                    let handle=args[1];
                    if handle!=0 && (self.registry.kind(handle).ok()!=Some(ObjectKind::Material) || self.registry.objects[&handle].parent!=self.registry.objects[&id].parent) { return Ok(0x80070057); }
                    let old=match &self.registry.objects[&id].payload { ObjectPayload::Viewport { background,.. }=>*background,_=>unreachable!() };
                    if old!=handle {
                        if handle!=0 { self.registry.add_ref(handle)?; }
                        if let ObjectPayload::Viewport { background,.. }=&mut self.registry.objects.get_mut(&id).unwrap().payload { *background=handle; }
                        if old!=0 { self.registry.release(old)?; }
                    }
                    return Ok(0);
                }
                if let ObjectPayload::Viewport { background,.. }=&mut self.registry.objects.get_mut(&id).unwrap().payload {
                    if slot==8 { *background=args[1]; }
                    else {
                        if args[1]==0 || args[2]==0 { return Ok(0x80004003); }
                        io.write_u32(args[1],*background)?;
                        io.write_u32(args[2],u32::from(*background!=0))?;
                    }
                }
                Ok(0)
            }
            6 if kind == ObjectKind::Direct3D => {
                if args[1] == 0 { return Ok(0x80004003); }
                io.write_u32(args[1],0)?;
                if args[2] != 0 { return Ok(0x80040110); }
                let viewport = self.registry.create_viewport(id)?;
                self.output_new(io,viewport,args[1])
            }
            5 if kind == ObjectKind::Texture => {
                let source = self.resolve(args[1],ObjectKind::Texture)?;
                let src = self.registry.texture_surface(source)?;
                let dst = self.registry.texture_surface(id)?;
                load_packed_surface(io,crt,src,dst)?;
                Ok(0)
            }
            3 if kind == ObjectKind::Texture => {
                if args[2] == 0 { return Ok(0x80004003); }
                io.write_u32(args[2],0)?;
                let device = self.resolve(args[1],ObjectKind::Device)?;
                let surface=self.registry.texture_surface(id)?;
                let existing=self.registry.device_mut(device)?.textures.values().any(|&s|s==surface);
                let handle = self.registry.texture_handle(crt,id,device)?;
                if let Err(e)=io.write_u32(args[2],handle) {
                    if !existing { self.registry.device_mut(device)?.release_texture(handle)?; }
                    return Err(e);
                }
                Ok(0)
            }
            6 | 7 | 13 if kind == ObjectKind::Device => {
                let viewport = self.resolve(args[1],ObjectKind::Viewport)?;
                match slot {
                    6 => self.registry.attach_viewport(id,viewport)?,
                    7 => self.registry.detach_viewport(id,viewport)?,
                    _ => self.registry.set_current_viewport(crt,id,viewport)?,
                }
                self.prune(io);
                Ok(0)
            }
            3 if kind == ObjectKind::Device => {
                if args[1]==0 || args[2]==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                let hardware_size=io.read_u32(args[1])?;
                let software_size=io.read_u32(args[2])?;
                if !matches!(hardware_size,172|204|252) || !matches!(software_size,172|204|252) {
                    return Ok(AdapterRejection::InvalidArgument.hresult());
                }
                // Candidate only: no hardware enumeration is enabled by this method.
                let hardware=PrototypeCapabilities::conservative().encode_device_desc(hardware_size)?;
                let mut software=vec![0u8;software_size as usize];
                software[..4].copy_from_slice(&software_size.to_le_bytes());
                io.write_bytes(args[1],&hardware)?;
                io.write_bytes(args[2],&software)?;
                Ok(0)
            }
            5 if kind == ObjectKind::Device => {
                if args[1]==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                if io.read_u32(args[1])?!=24 { return Ok(AdapterRejection::InvalidArgument.hresult()); }
                let stats=self.registry.device_mut(id)?.submission_stats().encode_legacy();
                io.write_bytes(args[1],&stats)?;
                Ok(0)
            }
            8 if kind == ObjectKind::Device => {
                if args[2]==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                io.write_u32(args[2],0)?;
                if !matches!(args[3],1|2|4) { return Ok(AdapterRejection::InvalidArgument.hresult()); }
                let reference=if args[3]==1 {
                    if args[1]==0 { return Ok(AdapterRejection::InvalidArgument.hresult()); }
                    Some(self.resolve(args[1],ObjectKind::Viewport)?)
                } else { None };
                let viewport=self.registry.next_viewport(id,reference,args[3])?;
                self.output_existing(io,viewport,args[2])
            }
            12 if kind == ObjectKind::Device => {
                let root = self.registry.objects[&id].parent.ok_or("device has no root")?;
                self.output_existing(io,root,args[1])
            }
            14 if kind == ObjectKind::Device => {
                let viewport = self.registry.current_viewport(id)?;
                self.output_existing(io,viewport,args[1])
            }
            22 if kind == ObjectKind::Device => {
                if args[2] == 0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                let value = self.registry.device_mut(id)?.get_render_state(args[1])?;
                io.write_u32(args[2],value)?;
                Ok(0)
            }
            11 if kind == ObjectKind::Device => {
                #[cfg(feature = "d3d2-gpu-test")]
                {
                    let target = self.registry.target(id)?;
                    let (rect,mixed)=self.registry.scene_flush_region(crt,id)?;
                    let device = self.registry.device_mut(id)?;
                    let scene = device.scene.as_ref().ok_or("no active scene")?;
                    gpu_test::flush_scene_region(&mut self.gpu_target,io,crt,target,scene,rect,device.clear_color,device.pending_clear_flags,device.pending_clear_rect,mixed,device.preserve_guest_depth)?;
                    device.end_scene()?;
                    Ok(0)
                }
                #[cfg(not(feature = "d3d2-gpu-test"))]
                { Ok(0x80004001) }
            }
            10 | 23 | 29 | 30 if kind == ObjectKind::Device => {
                let mut logical = args.to_vec();
                logical[0] = id;
                #[cfg(feature = "d3d2-gpu-test")]
                let submit_started = crate::hw_profile::start();
                self.registry.invoke_device_input(io,crt,slot,&logical)?;
                #[cfg(feature = "d3d2-gpu-test")]
                crate::hw_profile::end(crate::hw_profile::Phase::Submit, submit_started);
                if slot == 10 {
                    let gen = crt.ddraw.primary_copies;
                    if crate::dispatch::composition_trace_sample(gen, true) {
                        if let Ok(target) = self.registry.target(id) {
                            if let Some(surface) = crt.ddraw.surfaces.get(&target) {
                                let rect = self.registry.scene_transfer_rect(crt, id).ok()
                                    .map(|r| (r.x as i32, r.y as i32, (r.x + r.width) as i32, (r.y + r.height) as i32));
                                crate::dispatch::composition_trace_surface(io, "BEGINSCENE", gen, target, surface, rect);
                            }
                        }
                    }
                }
                Ok(0)
            }
            _ => Ok(0x80004001),
        }
    }
}

/// D3DVIEWPORT2 wire representation (44 bytes, little endian).
/// Kept independent of viewport object identity and backend state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportParameters {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub clip: [f32;4],
    pub min_z: f32,
    pub max_z: f32,
}
impl ViewportParameters {
    pub fn decode(bytes: &[u8]) -> Result<Self,String> {
        if bytes.len() != 44 { return Err("invalid viewport record length".into()); }
        let word = |i: usize| u32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap());
        if word(0) != 44 { return Err("invalid viewport structure size".into()); }
        let result = Self { x: word(1), y: word(2), width: word(3), height: word(4),
            clip: [5,6,7,8].map(|i| f32::from_bits(word(i))),
            min_z: f32::from_bits(word(9)), max_z: f32::from_bits(word(10)) };
        result.validate()?;
        Ok(result)
    }
    pub fn validate(&self) -> Result<(),String> {
        if self.width == 0 || self.height == 0 ||
            self.x.checked_add(self.width).is_none() || self.y.checked_add(self.height).is_none() ||
            self.clip.iter().any(|v| !v.is_finite()) ||
            self.clip[2] <= 0.0 || self.clip[3] <= 0.0 ||
            !self.min_z.is_finite() || !self.max_z.is_finite() ||
            self.min_z < 0.0 || self.max_z > 1.0 || self.min_z > self.max_z {
            return Err("invalid viewport parameters".into());
        }
        Ok(())
    }
    pub fn validate_target(&self,width:u32,height:u32) -> Result<(),String> {
        self.validate()?;
        if self.x+self.width > width || self.y+self.height > height {
            return Err("viewport outside render target".into());
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<[u8;44],String> {
        self.validate()?;
        let words = [44,self.x,self.y,self.width,self.height,self.clip[0].to_bits(),
            self.clip[1].to_bits(),self.clip[2].to_bits(),self.clip[3].to_bits(),
            self.min_z.to_bits(),self.max_z.to_bits()];
        let mut bytes = [0;44];
        for (dst,word) in bytes.chunks_exact_mut(4).zip(words) { dst.copy_from_slice(&word.to_le_bytes()); }
        Ok(bytes)
    }
    pub fn read(io:&dyn GuestIo,address:u32) -> Result<Self,String> {
        Self::decode(&read_guest(io,address,1,44)?)
    }
}

/// Decode pitched RGB565 or ARGB1555 texture storage. Color keys compare
/// original packed words, before channel expansion. No guest memory mutation.
pub fn decode_packed_texture(
    source:&[u8], width:u32,height:u32,pitch:u32,argb1555:bool,
    color_key:Option<(u16,u16)>,
) -> Result<Vec<u8>,String> {
    if width == 0 || height == 0 || width > 4096 || height > 4096 || pitch < width*2 {
        return Err("invalid packed texture dimensions".into());
    }
    if color_key.is_some_and(|(low,high)| low > high) { return Err("invalid color key range".into()); }
    let span = u64::from(height-1)*u64::from(pitch)+u64::from(width)*2;
    if span > source.len() as u64 { return Err("short packed texture storage".into()); }
    let mut rgba = Vec::with_capacity(width as usize*height as usize*4);
    let expand5 = |v:u16| ((v<<3)|(v>>2)) as u8;
    let expand6 = |v:u16| ((v<<2)|(v>>4)) as u8;
    for y in 0..height as usize {
        for x in 0..width as usize {
            let i = y*pitch as usize+x*2;
            let p = u16::from_le_bytes([source[i],source[i+1]]);
            let (r,g,b,mut a) = if argb1555 {
                (expand5((p>>10)&31),expand5((p>>5)&31),expand5(p&31),if p&0x8000 != 0 {255} else {0})
            } else {
                (expand5((p>>11)&31),expand6((p>>5)&63),expand5(p&31),255)
            };
            if color_key.is_some_and(|(low,high)| p>=low && p<=high) { a=0; }
            rgba.extend_from_slice(&[r,g,b,a]);
        }
    }
    Ok(rgba)
}

/// Copy a complete packed texture between equal-format surfaces.
/// Stage all source rows before changing destination storage, including
/// when the underlying allocations overlap. Preserve destination padding.
// Contiguous, disjoint packed RGB channels, optionally with alpha.
fn packed_masks_valid(m:[u32;4])->bool {rgb_masks_fit(m,0xffff)}
fn rgb_masks_fit(m:[u32;4],max_word:u32)->bool {
    let mut used=0;
    for (i,mask) in m.into_iter().enumerate() {
        if mask==0 { if i<3 {return false;} continue; }
        let shifted=mask>>mask.trailing_zeros();
        if mask>max_word || shifted & shifted.wrapping_add(1)!=0 || used&mask!=0 {return false;}
        used|=mask;
    }
    true
}
fn unpack_wide_rgb(word:u32,m:[u32;4])->[u8;4] {
    m.map(|mask| if mask==0 {255} else {
        let shift=mask.trailing_zeros();
        let max=u64::from(mask>>shift);
        ((u64::from((word&mask)>>shift)*255+max/2)/max) as u8
    })
}
fn unpack_rgb_word(word:u16,m:[u32;4])->[u8;4] {
    m.map(|mask| if mask==0 {255} else {
        let shift=mask.trailing_zeros(); let max=mask>>shift;
        ((((u32::from(word)&mask)>>shift)*255+max/2)/max) as u8
    })
}
fn pack_rgb_word(rgba:[u8;4],m:[u32;4])->u16 {
    rgba.into_iter().zip(m).fold(0u32,|out,(c,mask)| {
        if mask==0 {out} else {let shift=mask.trailing_zeros();out|(((u32::from(c)*(mask>>shift)+127)/255)<<shift)}
    }) as u16
}
pub fn load_packed_surface(io:&mut dyn GuestIo,crt:&CrtState,source:u32,destination:u32) -> Result<(),String> {
    let src = crt.ddraw.surfaces.get(&source).ok_or("unknown source texture")?;
    let dst = crt.ddraw.surfaces.get(&destination).ok_or("unknown destination texture")?;
    let masks = |s:&DdrawSurface| {
        let f = &s.pixel_format;
        [f.red_mask,f.green_mask,f.blue_mask,f.alpha_mask]
    };
    for (role,s) in [("source",src),("destination",dst)] {
        if s.lost || s.locked || s.dc_count != 0 || s.bpp != 16 ||
            s.pixel_format.bit_count != 16 || s.pixel_format.flags & 0x40 == 0 ||
            !packed_masks_valid(masks(s)) ||
            s.width == 0 || s.height == 0 || s.width > 4096 || s.height > 4096 ||
            s.pitch < s.width*2 {
            return Err(format!("unsupported packed texture layout {role}: {}x{} pitch={} bpp={} flags={:#x} masks={:x?} lost={} locked={} dc={}",s.width,s.height,s.pitch,s.bpp,s.pixel_format.flags,masks(s),s.lost,s.locked,s.dc_count));
        }
    }
    if src.width != dst.width || src.height != dst.height {
        return Err(format!("texture resizing unsupported: {}x{} -> {}x{}",src.width,src.height,dst.width,dst.height));
    }
    let span = |s:&DdrawSurface| -> Result<usize,String> {
        let n = u64::from(s.height-1)*u64::from(s.pitch)+u64::from(s.width)*2;
        if n > 128*1024*1024 || s.pixels == 0 || u64::from(s.pixels)+n > u64::from(u32::MAX)+1 {
            return Err("invalid texture allocation range".into());
        }
        Ok(n as usize)
    };
    let source_bytes = io.read_bytes(src.pixels,span(src)?)?;
    let mut output = io.read_bytes(dst.pixels,span(dst)?)?;
    if masks(src)==masks(dst) {
        copy_packed_rows(&source_bytes,src.pitch as usize,&mut output,dst.pitch as usize,src.width as usize*2,src.height as usize)?;
    } else {
        for y in 0..src.height as usize { for x in 0..src.width as usize {
            let a=y*src.pitch as usize+x*2; let b=y*dst.pitch as usize+x*2;
            let word=u16::from_le_bytes(source_bytes[a..a+2].try_into().unwrap());
            output[b..b+2].copy_from_slice(&pack_rgb_word(unpack_rgb_word(word,masks(src)),masks(dst)).to_le_bytes());
        }}
    }
    io.write_bytes(dst.pixels,&output)
}
#[test]
fn packed_rgb_conversion_supports_4444_and_555() {
    let m=[0x0f00,0x00f0,0x000f,0xf000];
    assert!(packed_masks_valid(m));
    assert_eq!(unpack_rgb_word(0x8f00,m),[255,0,0,136]);
    assert_eq!(pack_rgb_word([255,0,0,136],m),0x8f00);
    assert_eq!(unpack_rgb_word(0x7c00,[0x7c00,0x03e0,0x001f,0]),[255,0,0,255]);
    assert!(!packed_masks_valid([0xf800,0x07e0,0x001f,0x8000]));
}
fn copy_packed_rows(source:&[u8],src_pitch:usize,destination:&mut [u8],dst_pitch:usize,row:usize,height:usize) -> Result<(),String> {
    if row == 0 || height == 0 || src_pitch < row || dst_pitch < row { return Err("invalid row layout".into()); }
    let span = |pitch:usize| pitch.checked_mul(height-1).and_then(|n| n.checked_add(row));
    if span(src_pitch).is_none_or(|n| n > source.len()) || span(dst_pitch).is_none_or(|n| n > destination.len()) {
        return Err("short texture storage".into());
    }
    for y in 0..height {
        destination[y*dst_pitch..y*dst_pitch+row].copy_from_slice(&source[y*src_pitch..y*src_pitch+row]);
    }
    Ok(())
}

/// Internal capability contract, deliberately not a D3DDEVICEDESC wire
/// structure. Enumeration must translate this only after ABI verification.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct PrototypeCapabilities {
    pub max_texture_width:u32,
    pub max_texture_height:u32,
    pub max_vertices:u32,
    pub rgb565_target:bool,
    pub argb1555_texture:bool,
    pub transformed_vertices:bool,
    pub depth_test:bool,
    pub alpha_test:bool,
    pub alpha_blend:bool,
    pub vertex_fog:bool,
    pub mipmaps:bool,
    pub paletted_textures:bool,
    pub hardware_enumeration:bool,
}
impl PrototypeCapabilities {
    pub const fn conservative() -> Self {
        Self { max_texture_width:4096,max_texture_height:4096,max_vertices:65535,
            rgb565_target:true,argb1555_texture:true,transformed_vertices:true,
            depth_test:true,alpha_test:true,alpha_blend:true,vertex_fog:true,
            mipmaps:false,paletted_textures:false,hardware_enumeration:false }
    }
    /// Detached descriptor candidate, using the original 172-byte
    /// D3DDEVICEDESC prefix or the later 204/252-byte layouts.
    /// Do not advertise this through EnumDevices until host validation.
    pub fn encode_device_desc(&self,size:u32)->Result<Vec<u8>,String> {
        if !matches!(size,172|204|252) { return Err("unsupported device descriptor size".into()); }
        let mut words=vec![0u32;size as usize/4];
        words[0]=size;
        // Valid fields: device caps, render/depth bit depths, max vertices.
        words[1]=0x482;
        if self.depth_test { words[1]|=0x100; }
        if self.transformed_vertices { words[3]=0x440; }
        words[4]=8; // transform caps size
        words[7]=16; // lighting caps size
        words[11]=56; // line caps size; no line support advertised
        words[25]=56; // triangle caps size; flags not advertised yet
        words[39]=if self.rgb565_target {0x400} else {0};
        words[40]=if self.depth_test {0x400} else {0};
        words[42]=self.max_vertices;
        if size>=204 {
            words[43]=1;
            words[44]=1;
            words[45]=self.max_texture_width;
            words[46]=self.max_texture_height;
        }
        Ok(words.into_iter().flat_map(u32::to_le_bytes).collect())
    }
    /// Host limits can narrow but never expand the implementation contract.
    pub fn constrain_texture_size(mut self,host_limit:u32) -> Result<Self,String> {
        if host_limit == 0 { return Err("invalid host texture limit".into()); }
        self.max_texture_width = self.max_texture_width.min(host_limit);
        self.max_texture_height = self.max_texture_height.min(host_limit);
        Ok(self)
    }
    pub fn validate_texture(&self,width:u32,height:u32) -> Result<(),String> {
        if width == 0 || height == 0 || width > self.max_texture_width || height > self.max_texture_height {
            return Err("texture exceeds prototype capability".into());
        }
        Ok(())
    }
}

/// Detached reconciliation plan for a future DirectDraw lifetime owner.
/// Acquire new pins before releasing obsolete pins. The caller must
/// acknowledge each successful operation; failed operations stay pending.
#[derive(Debug,Default)]
pub struct SurfacePins {
    held:std::collections::BTreeSet<u32>,
}
impl SurfacePins {
    pub fn plan(&self,registry:&ObjectRegistry)->(Vec<u32>,Vec<u32>) {
        let required=registry.required_surfaces();
        (required.difference(&self.held).copied().collect(),
         self.held.difference(&required).copied().collect())
    }
    pub fn acquired(&mut self,surface:u32)->Result<(),String> {
        if surface==0 || !self.held.insert(surface) { return Err("invalid or duplicate surface pin".into()); }
        Ok(())
    }
    pub fn released(&mut self,surface:u32)->Result<(),String> {
        if !self.held.remove(&surface) { return Err("surface pin not held".into()); }
        Ok(())
    }
    pub fn contains(&self,surface:u32)->bool { self.held.contains(&surface) }
}

/// HRESULT translation for explicitly classified adapter errors. Guest
/// memory faults and unexpected internal failures must remain diagnostic
/// errors, not be silently converted into a successful COM return.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum AdapterRejection {
    InvalidArgument,
    NullPointer,
    NoInterface,
    NotImplemented,
    NoAggregation,
    OutOfMemory,
}
impl AdapterRejection {
    pub const fn hresult(self) -> u32 {
        match self {
            Self::InvalidArgument => 0x80070057,
            Self::NullPointer => 0x80004003,
            Self::NoInterface => 0x80004002,
            Self::NotImplemented => 0x80004001,
            Self::NoAggregation => 0x80040110,
            Self::OutOfMemory => 0x8007000e,
        }
    }
}

impl GuestAdapter {
    /// Creation helper for a future verified CreateDevice provider. The
    /// caller must first resolve the requested device GUID and retain the
    /// DirectDraw surface. This does not expose hardware enumeration.
    pub fn create_device_output(&mut self,io:&mut dyn GuestIo,crt:&CrtState,root_pointer:u32,target:u32,output:u32) -> Result<u32,String> {
        if output == 0 { return Ok(AdapterRejection::NullPointer.hresult()); }
        io.write_u32(output,0)?;
        let root = self.resolve(root_pointer,ObjectKind::Direct3D)?;
        let id = self.registry.create_device(crt,root,target)?;
        self.output_new(io,id,output)
    }
    /// Report live dependencies to the DirectDraw lifetime manager.
    pub fn surface_users(&self,surface:u32) -> usize {
        self.registry.surface_users(surface)
    }
}

fn read_guest(
    io: &dyn GuestIo,
    address: u32,
    count: u32,
    stride: usize,
) -> Result<Vec<u8>, String> {
    read_guest_view(io,address,count,stride).map(std::borrow::Cow::into_owned)
}

fn read_guest_view(
    io: &dyn GuestIo,
    address: u32,
    count: u32,
    stride: usize,
) -> Result<std::borrow::Cow<'_,[u8]>, String> {
    let length = (count as usize)
        .checked_mul(stride)
        .ok_or("guest buffer size overflow")?;
    if length != 0 && address == 0 {
        return Err("null guest buffer".into());
    }
    if length > 0 && u64::from(address) + length as u64 > u64::from(u32::MAX) + 1 {
        return Err("guest buffer wraps address space".into());
    }
    if length == 0 {
        Ok(std::borrow::Cow::Borrowed(&[]))
    } else {
        io.read_bytes_view(address, length)
    }
}

pub fn read_triangle_draw(
    io: &dyn GuestIo,
    primitive: u32,
    vertex_type: u32,
    vertices: u32,
    vertex_count: u32,
    indices: Option<(u32, u32)>,
) -> Result<TriangleDraw, String> {
    if vertex_type != D3DVT_TLVERTEX {
        return Err(format!("unsupported Direct3D2 vertex type {vertex_type}"));
    }
    let topology = match primitive {
        1 => TriangleTopology::Points,
        2 => TriangleTopology::Lines,
        3 => TriangleTopology::LineStrip,
        D3DPT_TRIANGLELIST => TriangleTopology::List,
        D3DPT_TRIANGLESTRIP => TriangleTopology::Strip,
        D3DPT_TRIANGLEFAN => TriangleTopology::Fan,
        _ => return Err(format!("unsupported Direct3D2 primitive type {primitive}")),
    };
    if vertex_count > MAX_VERTICES {
        return Err("Direct3D2 vertex count exceeds prototype limit".into());
    }
    let raw = read_guest_view(io, vertices, vertex_count, TL_VERTEX_SIZE)?;
    let vertices = raw
        .chunks_exact(TL_VERTEX_SIZE)
        .map(|record| {
            let word = |offset| u32::from_le_bytes(record[offset..offset + 4].try_into().unwrap());
            TlVertex {
                position: [
                    f32::from_bits(word(0)),
                    f32::from_bits(word(4)),
                    f32::from_bits(word(8)),
                ],
                rhw: f32::from_bits(word(12)),
                diffuse: word(16),
                specular: word(20),
                uv: [f32::from_bits(word(24)), f32::from_bits(word(28))],
            }
        })
        .collect();
    let indices = if let Some((address, count)) = indices {
        if count > MAX_VERTICES {
            return Err("Direct3D2 index count exceeds prototype limit".into());
        }
        let raw = read_guest_view(io, address, count, 2)?;
        let values: Vec<_> = raw
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect();
        if values.iter().any(|&index| u32::from(index) >= vertex_count) {
            return Err("Direct3D2 index exceeds vertex count".into());
        }
        Some(values)
    } else {
        None
    };
    Ok(TriangleDraw {
        topology,
        vertices,
        indices,
    })
}

/// Snapshot a guest surface using the same pitch, palette and mask conversion
/// as the DirectDraw/GetDC path. The caller supplies a registered surface.
pub fn surface_bgra(
    io: &dyn GuestIo,
    crt: &CrtState,
    handle: u32,
) -> Result<(u32, u32, Vec<u8>), String> {
    let surface = crt
        .ddraw
        .surfaces
        .get(&handle)
        .ok_or("unknown DirectDraw surface")?;
    if surface.lost || surface.locked {
        return Err("DirectDraw surface is lost or locked".into());
    }
    let pixels = ddraw_surface_to_bgra(io, surface, crt.ddraw.palettes.get(&surface.palette))
        .map_err(|error| format!("cannot read DirectDraw surface: {error:?}"))?;
    Ok((surface.width, surface.height, pixels))
}

/// Snapshot a registered surface into tightly packed top-down RGBA texels.
/// Color keys are not applied here; their semantics belong to render state.
pub fn surface_rgba_texture(
    io: &dyn GuestIo,
    crt: &CrtState,
    handle: u32,
) -> Result<(u32, u32, Vec<u8>), String> {
    surface_rgba_texture_with_key(io,crt,handle,false)
}

fn common_packed_texture<'a>(io: &'a dyn GuestIo, crt: &CrtState, handle: u32, keyed: bool) -> Result<Option<PackedTexture<'a>>, String> {
    let surface = crt.ddraw.surfaces.get(&handle).ok_or("unknown DirectDraw surface")?;
    if surface.dc_count != 0 || surface.width == 0 || surface.height == 0
        || surface.width > 4096 || surface.height > 4096
    {
        return Err("invalid or CPU-owned texture surface".into());
    }
    let fmt = &surface.pixel_format;
    let masks = (fmt.red_mask,fmt.green_mask,fmt.blue_mask,fmt.alpha_mask);
    if surface.bpp == 16 && fmt.bit_count == 16 && fmt.flags & 0x40 != 0 &&
        (masks == (0xf800,0x07e0,0x001f,0) || masks == (0x7c00,0x03e0,0x001f,0x8000)) {
        if surface.lost || surface.locked || surface.pitch < surface.width*2 {
            return Err("packed texture unavailable".into());
        }
        let span = u64::from(surface.height-1)*u64::from(surface.pitch)+u64::from(surface.width)*2;
        if span > 128*1024*1024 || surface.pixels == 0 || u64::from(surface.pixels)+span > u64::from(u32::MAX)+1 {
            return Err("invalid packed texture range".into());
        }
        let raw = io.read_bytes_view(surface.pixels,span as usize)?;
        // RGB565 has no native alpha. Keyed ARGB1555 uses a distinct
        // three-state GPU snapshot for either nearest or filtered sampling.
        let key = if keyed {
            let value = surface.src_color_key.ok_or("missing source color key")?;
            let value = u16::try_from(value).map_err(|_| "color key exceeds packed word")?;
            Some((value,value))
        } else { None };
        return Ok(Some(PackedTexture {
            width: surface.width, height: surface.height, pitch: surface.pitch,
            alpha: masks.3 != 0, key, raw,
        }));
    }
    Ok(None)
}

// Mode 4 immutable storage: tightly packed coverage RGBA followed by
// one byte of original material alpha per texel. Compare the complete
// original packed key before expansion, including alpha and unused bits.
fn keyed_alpha_planes(io:&dyn GuestIo,surface:&DdrawSurface)->Result<Vec<u8>,String>{
    let fmt=&surface.pixel_format;
    let masks=[fmt.red_mask,fmt.green_mask,fmt.blue_mask,fmt.alpha_mask];
    let bpp=match surface.bpp{16=>2usize,24=>3,32=>4,_=>return Err("unsupported keyed alpha texture bit depth".into())};
    let max_word=if bpp==4{u32::MAX}else{(1u32<<(bpp*8))-1};
    if fmt.bit_count!=surface.bpp || fmt.flags&0x40==0 || masks[3]==0 || !rgb_masks_fit(masks,max_word) ||
        surface.lost || surface.locked || surface.dc_count!=0 || surface.pixels==0 ||
        surface.width==0 || surface.height==0 || surface.width>4096 || surface.height>4096 ||
        u64::from(surface.pitch)<u64::from(surface.width)*bpp as u64{
        return Err("invalid keyed alpha texture".into());
    }
    let key=surface.src_color_key.ok_or("missing source color key")?;
    if key>max_word{return Err("color key exceeds packed word".into());}
    let span=u64::from(surface.height-1)*u64::from(surface.pitch)+u64::from(surface.width)*bpp as u64;
    if span>128*1024*1024 || u64::from(surface.pixels)+span>u64::from(u32::MAX)+1 {
        return Err("invalid keyed alpha texture range".into());
    }
    let raw=io.read_bytes_view(surface.pixels,span as usize)?;
    if raw.len()!=span as usize{return Err("short keyed alpha texture storage".into());}
    let texels=surface.width as usize*surface.height as usize;
    if texels>MAX_SCENE_BYTES/5{return Err("texture exceeds scene budget".into());}
    let mut planes=Vec::new();
    planes.try_reserve_exact(texels*5).map_err(|_|"keyed alpha snapshot allocation failed")?;
    planes.resize(texels*5,0);
    for y in 0..surface.height as usize{for x in 0..surface.width as usize{
        let i=y*surface.pitch as usize+x*bpp;
        let mut bytes=[0u8;4];bytes[..bpp].copy_from_slice(&raw[i..i+bpp]);
        let word=u32::from_le_bytes(bytes);
        if word==key{continue;}
        let [r,g,b,a]=unpack_wide_rgb(word,masks);
        let j=y*surface.width as usize+x;
        planes[j*4..j*4+4].copy_from_slice(&[r,g,b,255]);
        planes[texels*4+j]=a;
    }}
    Ok(planes)
}

fn surface_rgba_texture_with_key(io:&dyn GuestIo,crt:&CrtState,handle:u32,keyed:bool) -> Result<(u32,u32,Vec<u8>),String> {
    if let Some(packed) = common_packed_texture(io, crt, handle, keyed)? {
        return Ok((packed.width, packed.height, packed.decode()?));
    }
    let surface = crt.ddraw.surfaces.get(&handle).ok_or("unknown DirectDraw surface")?;
    let fmt = &surface.pixel_format;
    let masks = (fmt.red_mask,fmt.green_mask,fmt.blue_mask,fmt.alpha_mask);
    let channels=[masks.0,masks.1,masks.2,masks.3];
    if surface.bpp==16 && fmt.bit_count==16 && fmt.flags&0x40!=0 && packed_masks_valid(channels) {
        if surface.lost || surface.locked || surface.pitch<surface.width*2 {return Err("packed texture unavailable".into());}
        let span=u64::from(surface.height-1)*u64::from(surface.pitch)+u64::from(surface.width)*2;
        if span>128*1024*1024 || surface.pixels==0 || u64::from(surface.pixels)+span>u64::from(u32::MAX)+1 {return Err("invalid packed texture range".into());}
        let key=if keyed {if channels[3]!=0 {return Err("keyed alpha textures unsupported".into());} Some(surface.src_color_key.ok_or("missing source color key")?)} else {None};
        let raw=io.read_bytes(surface.pixels,span as usize)?;
        let mut pixels=Vec::with_capacity(surface.width as usize*surface.height as usize*4);
        for y in 0..surface.height as usize {for x in 0..surface.width as usize {
            let i=y*surface.pitch as usize+x*2;
            let word=u16::from_le_bytes(raw[i..i+2].try_into().unwrap());
            let mut rgba=unpack_rgb_word(word,channels);
            if key==Some(u32::from(word)) {rgba[3]=0;}
            pixels.extend_from_slice(&rgba);
        }}
        return Ok((surface.width,surface.height,pixels));
    }
    // GDI staging deliberately returns opaque pixels, but texture sampling
    // must retain declared alpha and honor channel masks. Keep the common
    // RGB565/ARGB1555 upload fast path above untouched.
    if matches!(surface.bpp,24|32) && fmt.bit_count==surface.bpp && fmt.flags&0x40!=0 {
        let bytes_per_pixel=(surface.bpp/8) as usize;
        let max_word=if surface.bpp==24 {0x00ff_ffff} else {u32::MAX};
        if !rgb_masks_fit(channels,max_word) {
            return Err("invalid wide texture channel masks".into());
        }
        if surface.lost || surface.locked || surface.pixels==0 ||
            u64::from(surface.pitch)<u64::from(surface.width)*bytes_per_pixel as u64 {
            return Err("wide texture unavailable".into());
        }
        let span=u64::from(surface.height-1)*u64::from(surface.pitch)+u64::from(surface.width)*bytes_per_pixel as u64;
        if span>128*1024*1024 || u64::from(surface.pixels)+span>u64::from(u32::MAX)+1 {
            return Err("invalid wide texture range".into());
        }
        let key=if keyed {
            if channels[3]!=0 {return Err("keyed alpha textures unsupported".into());}
            let key=surface.src_color_key.ok_or("missing source color key")?;
            if key>max_word {return Err("color key exceeds wide pixel".into());}
            Some(key)
        } else {None};
        let raw=io.read_bytes_view(surface.pixels,span as usize)?;
        let row_bytes=surface.width as usize*bytes_per_pixel;
        let mut rgba=Vec::with_capacity(surface.width as usize*surface.height as usize*4);
        for y in 0..surface.height as usize {
            for pixel in raw[y*surface.pitch as usize..y*surface.pitch as usize+row_bytes].chunks_exact(bytes_per_pixel) {
                let mut packed=[0u8;4];
                packed[..bytes_per_pixel].copy_from_slice(pixel);
                let word=u32::from_le_bytes(packed);
                let mut color=unpack_wide_rgb(word,channels);
                if key==Some(word) {color[3]=0;}
                rgba.extend_from_slice(&color);
            }
        }
        return Ok((surface.width,surface.height,rgba));
    }
    // Indexed texture keys refer to the original palette index, not the
    // expanded RGB color. Distinct indices may intentionally share an RGB
    // entry while only one is transparent.
    if keyed && surface.bpp==8 && fmt.bit_count==8 && fmt.flags&0x20!=0 {
        if surface.lost || surface.locked || surface.pixels==0 || surface.pitch<surface.width {
            return Err("indexed texture unavailable".into());
        }
        let key=u8::try_from(surface.src_color_key.ok_or("missing source color key")?)
            .map_err(|_| "color key exceeds palette index")?;
        let span=u64::from(surface.height-1)*u64::from(surface.pitch)+u64::from(surface.width);
        if span>128*1024*1024 || u64::from(surface.pixels)+span>u64::from(u32::MAX)+1 {
            return Err("invalid indexed texture range".into());
        }
        let raw=io.read_bytes_view(surface.pixels,span as usize)?;
        let palette=crt.ddraw.palettes.get(&surface.palette);
        let mut rgba=Vec::with_capacity(surface.width as usize*surface.height as usize*4);
        for y in 0..surface.height as usize {
            for &index in &raw[y*surface.pitch as usize..y*surface.pitch as usize+surface.width as usize] {
                let entry=palette.and_then(|p|p.entries.get(index as usize)).copied()
                    .unwrap_or_else(||u32::from(index)*0x010101);
                rgba.extend_from_slice(&[entry as u8,(entry>>8) as u8,(entry>>16) as u8,
                    if index==key {0} else {255}]);
            }
        }
        return Ok((surface.width,surface.height,rgba));
    }
    if keyed { return Err("unsupported keyed texture format".into()); }
    let (width, height, mut pixels) = surface_bgra(io, crt, handle)?;
    if pixels.len() != width as usize * height as usize * 4 {
        return Err("invalid texture snapshot length".into());
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Ok((width, height, pixels))
}

/// Top-down destination rectangle. Readback remains bottom-up RGBA.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct TransferRect {
    pub x:u32, pub y:u32, pub width:u32, pub height:u32,
}
impl TransferRect {
    pub fn validate(self,width:u32,height:u32) -> Result<(),String> {
        if self.width == 0 || self.height == 0 ||
            self.x.checked_add(self.width).map_or(true,|n| n>width) ||
            self.y.checked_add(self.height).map_or(true,|n| n>height) {
            return Err("invalid transfer rectangle".into());
        }
        Ok(())
    }
}
fn rgba_rgb565_scalar(rgba:&[u8],output:&mut [u8]) {
    for (pixel,word) in rgba.chunks_exact(4).zip(output.chunks_exact_mut(2)) {
        let value=(u16::from(pixel[0]>>3)<<11)|(u16::from(pixel[1]>>2)<<5)|u16::from(pixel[2]>>3);
        word.copy_from_slice(&value.to_le_bytes());
    }
}

#[cfg(any(target_arch="x86",target_arch="x86_64"))]
#[target_feature(enable="sse2")]
unsafe fn rgba_rgb565_sse2(rgba:&[u8],output:&mut [u8]) {
    #[cfg(target_arch="x86")]
    use std::arch::x86::*;
    #[cfg(target_arch="x86_64")]
    use std::arch::x86_64::*;
    debug_assert_eq!(rgba.len()/2,output.len());
    let count=rgba.len()/32;
    let rmask=_mm_set1_epi32(0xf800);
    let gmask=_mm_set1_epi32(0x07e0);
    let bmask=_mm_set1_epi32(0x001f);
    let bias=_mm_set1_epi32(0x8000);
    let sign=_mm_set1_epi16(i16::MIN);
    for i in 0..count {
        unsafe {
            let a=_mm_loadu_si128(rgba.as_ptr().add(i*32).cast());
            let b=_mm_loadu_si128(rgba.as_ptr().add(i*32+16).cast());
            let ar=_mm_and_si128(_mm_slli_epi32::<8>(a),rmask);
            let ag=_mm_and_si128(_mm_srli_epi32::<5>(a),gmask);
            let ab=_mm_and_si128(_mm_srli_epi32::<19>(a),bmask);
            let br=_mm_and_si128(_mm_slli_epi32::<8>(b),rmask);
            let bg=_mm_and_si128(_mm_srli_epi32::<5>(b),gmask);
            let bb=_mm_and_si128(_mm_srli_epi32::<19>(b),bmask);
            // SSE2 has signed 32-to-16 packing only; bias to its signed range,
            // pack without saturation, then undo the bias on the 16-bit words.
            let av=_mm_sub_epi32(_mm_or_si128(ar,_mm_or_si128(ag,ab)),bias);
            let bv=_mm_sub_epi32(_mm_or_si128(br,_mm_or_si128(bg,bb)),bias);
            _mm_storeu_si128(output.as_mut_ptr().add(i*16).cast(),_mm_xor_si128(_mm_packs_epi32(av,bv),sign));
        }
    }
    rgba_rgb565_scalar(&rgba[count*32..],&mut output[count*16..]);
}

#[test]
fn rgba_to_rgb565_simd_matches_scalar_with_tails_and_padding() {
    let width=19u32;
    let height=17u32;
    let pitch=width as usize*2+6;
    let rgba:Vec<u8>=(0..width*height*4).map(|i|i.wrapping_mul(73).wrapping_add(i/7) as u8).collect();
    let rect=TransferRect{x:1,y:2,width:17,height:13};
    let mut actual=vec![0xa5;pitch*height as usize];
    let mut expected=actual.clone();
    for y in rect.y as usize..(rect.y+rect.height) as usize {
        let src=((height as usize-1-y)*width as usize+rect.x as usize)*4;
        let dst=y*pitch+rect.x as usize*2;
        rgba_rgb565_scalar(&rgba[src..src+rect.width as usize*4],&mut expected[dst..dst+rect.width as usize*2]);
    }
    merge_rgb565_region(&mut actual,pitch,width,height,&rgba,rect).unwrap();
    assert_eq!(actual,expected);
}

#[test]
fn composition_readback_quantization_matches_top_down_guest_words() {
    // glReadPixels is bottom-up. Alpha is not part of guest RGB565.
    let rgba = [0, 0, 255, 255, 0, 0, 0, 255, 255, 0, 0, 0, 0, 255, 0, 128];
    let mut packed = [0u8; 8];
    merge_rgb565_region(&mut packed, 4, 2, 2, &rgba,
        TransferRect { x: 0, y: 0, width: 2, height: 2 }).unwrap();
    assert_eq!(packed, [0x00, 0xf8, 0xe0, 0x07, 0x1f, 0x00, 0x00, 0x00]);
}

/// Merge a region of a full-size readback into pitched RGB565 storage.
/// Pixels outside the rectangle and all row padding remain untouched.
/// This is not coverage masking: black pixels inside the region are copied.
pub fn merge_rgb565_region(output:&mut [u8],pitch:usize,width:u32,height:u32,rgba:&[u8],rect:TransferRect) -> Result<(),String> {
    rect.validate(width,height)?;
    if width>4096 || height>4096 { return Err("transfer dimensions exceed limit".into()); }
    let row = width as usize*2;
    let span = pitch.checked_mul(height as usize-1).and_then(|n| n.checked_add(row)).ok_or("transfer overflow")?;
    if pitch<row || output.len()<span || rgba.len()!=width as usize*height as usize*4 {
        return Err("invalid transfer storage".into());
    }
    let x=rect.x as usize;
    let count=rect.width as usize;
    #[cfg(any(target_arch="x86",target_arch="x86_64"))]
    let simd=std::is_x86_feature_detected!("sse2");
    for y in rect.y as usize..(rect.y+rect.height) as usize {
        let src=((height as usize-1-y)*width as usize+x)*4;
        let dst=y*pitch+x*2;
        let source=&rgba[src..src+count*4];
        let destination=&mut output[dst..dst+count*2];
        #[cfg(any(target_arch="x86",target_arch="x86_64"))]
        if simd {
            unsafe {rgba_rgb565_sse2(source,destination);}
            continue;
        }
        rgba_rgb565_scalar(source,destination);
    }
    Ok(())
}

/// Copy a bottom-up RGBA GPU readback into a registered top-down RGB565
/// surface. This is an explicit full-target transfer, not implicit COM sync.
/// Preserve row padding and reject unsupported formats or active CPU access.
pub fn write_rgb565_readback(
    io: &mut dyn GuestIo,
    crt: &CrtState,
    handle: u32,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    write_rgb565_region(io,crt,handle,width,height,rgba,TransferRect { x:0,y:0,width,height })
}

/// Explicit region writeback; the caller supplies a full-size GPU readback.
pub fn write_rgb565_region(
    io:&mut dyn GuestIo,crt:&CrtState,handle:u32,width:u32,height:u32,
    rgba:&[u8],rect:TransferRect,
) -> Result<(),String> {
    rect.validate(width,height)?;
    let surface = crt.ddraw.surfaces.get(&handle).ok_or("unknown DirectDraw surface")?;
    if surface.lost || surface.locked || surface.dc_count != 0 {
        return Err("DirectDraw surface unavailable for GPU writeback".into());
    }
    let fmt = &surface.pixel_format;
    if surface.bpp != 16 || fmt.bit_count != 16 || fmt.flags & 0x40 == 0
        || (fmt.red_mask, fmt.green_mask, fmt.blue_mask, fmt.alpha_mask)
            != (0xf800, 0x07e0, 0x001f, 0)
    {
        return Err("GPU writeback requires RGB565".into());
    }
    if width == 0 || height == 0 || width > 4096 || height > 4096
        || surface.width != width || surface.height != height
    {
        return Err("GPU readback dimensions mismatch".into());
    }
    let row = width as usize * 2;
    let pitch = surface.pitch as usize;
    if pitch < row || rgba.len() != width as usize * height as usize * 4 {
        return Err("invalid GPU readback layout".into());
    }
    let span = pitch.checked_mul(height as usize - 1)
        .and_then(|n| n.checked_add(row)).ok_or("surface size overflow")?;
    if span > 128 * 1024 * 1024 || surface.pixels == 0
        || u64::from(surface.pixels) + span as u64 > u64::from(u32::MAX) + 1
    {
        return Err("invalid GPU destination range".into());
    }
    // Keep guest visibility and padding; native checked mappings can merge
    // directly, while other adapters retain their owned read/modify/write.
    io.update_bytes(surface.pixels,span,&mut |output|
        merge_rgb565_region(output,pitch,width,height,rgba,rect))
}

#[cfg(test)]
mod tests {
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
}

#[cfg(feature = "d3d2-gpu-test")]
mod gpu_test {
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
}

#[cfg(test)]
#[test]
fn retail_background_abi_and_disabled_specular() {
    assert_eq!(ObjectKind::Viewport.stack_bytes(8),Some(8));
    assert_eq!(ObjectKind::Viewport.stack_bytes(9),Some(12));
    let mut device=DevicePrototype::default();
    assert!(device.set_render_state(29,0).is_ok());
    assert_eq!(device.get_render_state(29).unwrap(),0);
    assert!(device.set_render_state(29,1).is_err());
}

fn flat_shaded(draw: TriangleDraw) -> Result<TriangleDraw,String> {
    if matches!(draw.topology,TriangleTopology::Points) {return Ok(draw);}
    if matches!(draw.topology,TriangleTopology::Lines|TriangleTopology::LineStrip) {
        let count=draw.indices.as_ref().map_or(draw.vertices.len(),Vec::len);
        let strip=matches!(draw.topology,TriangleTopology::LineStrip);
        let segments=if strip {count.saturating_sub(1)} else {count/2};
        if segments*2>MAX_VERTICES as usize {return Err("flat line vertex limit".into());}
        let vertex=|i:usize| &draw.vertices[draw.indices.as_ref().map_or(i,|v|usize::from(v[i]))];
        let mut vertices=Vec::with_capacity(segments*2);
        for i in 0..segments {let j=if strip {i} else {i*2}; let a=vertex(j);let b=vertex(j+1);for v in [a,b] {vertices.push(TlVertex {position:v.position,rhw:v.rhw,diffuse:a.diffuse,specular:v.specular,uv:v.uv});}}
        return Ok(TriangleDraw {topology:TriangleTopology::Lines,vertices,indices:None});
    }
    let count=draw.indices.as_ref().map_or(draw.vertices.len(),Vec::len);
    let triangles=match draw.topology { TriangleTopology::List=>count/3,_=>count.saturating_sub(2) };
    if triangles*3>MAX_VERTICES as usize { return Err("flat shaded draw exceeds vertex limit".into()); }
    let vertex=|i:usize| &draw.vertices[draw.indices.as_ref().map_or(i,|v|usize::from(v[i]))];
    let mut vertices=Vec::with_capacity(triangles*3);
    for i in 0..triangles {
        let ids=match draw.topology {
            TriangleTopology::List=>[i*3,i*3+1,i*3+2],
            TriangleTopology::Strip if i%2==1=>[i+1,i,i+2],
            TriangleTopology::Strip=>[i,i+1,i+2],
            TriangleTopology::Fan=>[0,i+1,i+2],
            _=>unreachable!(),
        };
        let first=vertex(match draw.topology { TriangleTopology::Strip=>i,_=>ids[0] });
        for j in ids {
            let v=vertex(j);
            vertices.push(TlVertex { position:v.position,rhw:v.rhw,diffuse:first.diffuse,specular:first.specular,uv:v.uv });
        }
    }
    Ok(TriangleDraw { topology:TriangleTopology::List,vertices,indices:None })
}

#[test]
fn flat_shade_preserves_geometry_and_uses_first_color() {
    let mut d=DevicePrototype::default();
    assert_eq!(d.get_render_state(9).unwrap(),2);
    d.set_render_state(9,1).unwrap();
    assert_eq!(d.get_render_state(9).unwrap(),1);
    assert!(d.set_render_state(9,3).is_err());
    let draw=TriangleDraw { topology:TriangleTopology::Strip,indices:None,vertices:(0..4).map(|i|TlVertex {position:[i as f32,0.,0.],rhw:1.,diffuse:i,specular:0,uv:[0.,0.]}).collect() };
    let flat=flat_shaded(draw).unwrap();
    assert_eq!(flat.vertices.iter().map(|v|v.diffuse).collect::<Vec<_>>(),vec![0,0,0,1,1,1]);
    assert_eq!(flat.vertices.iter().map(|v|v.position[0] as u32).collect::<Vec<_>>(),vec![0,1,2,2,1,3]);
}

#[test]
fn texture_blend_state_roundtrip() {
    let mut d=DevicePrototype::default();
    for mode in [1,2,3,4,7,8] { d.set_render_state(21,mode).unwrap(); assert_eq!(d.get_render_state(21).unwrap(),mode); }
    assert!(d.set_render_state(21,5).is_err());
    assert_eq!(d.get_render_state(21).unwrap(),8);
}

fn material_clear_color(bytes:&[u8;80])->Result<u32,String> {
    let mut channels=[0u32;4];
    for (i,c) in channels.iter_mut().enumerate() {
        let v=f32::from_le_bytes(bytes[4+i*4..8+i*4].try_into().unwrap());
        if !v.is_finite() { return Err("nonfinite material color".into()); }
        *c=(v.clamp(0.,1.)*255.).round() as u32;
    }
    Ok((channels[3]<<24)|(channels[0]<<16)|(channels[1]<<8)|channels[2])
}
#[test]
fn material_background_color_conversion() {
    let mut b=[0u8;80];
    for (i,v) in [1.0f32,0.5,0.0,1.0].iter().enumerate() { b[4+i*4..8+i*4].copy_from_slice(&v.to_le_bytes()); }
    assert_eq!(material_clear_color(&b).unwrap(),0xffff8000);
}

#[test]
fn neutral_legacy_states_and_dither_roundtrip() {
    let mut d=DevicePrototype::default();
    for (k,v) in [(2,0),(5,0),(6,0),(11,0),(30,0),(33,0),(39,0),(40,0),(4,1),(16,1),(8,3),(12,13),(13,u32::MAX)] {
        d.set_render_state(k,v).unwrap(); assert_eq!(d.get_render_state(k).unwrap(),v);
        assert!(d.set_render_state(k,v^1).is_err());
    }
    d.set_render_state(26,1).unwrap(); assert_eq!(d.get_render_state(26).unwrap(),1);
}

#[test]
fn flat_points_preserve_single_vertex() {
    let draw=TriangleDraw {topology:TriangleTopology::Points,vertices:vec![TlVertex {position:[1.,2.,0.5],rhw:1.,diffuse:0xff123456,specular:0,uv:[0.,0.]}],indices:None};
    let out=flat_shaded(draw).unwrap();assert_eq!(out.vertices.len(),1);assert_eq!(out.vertices[0].diffuse,0xff123456);
}

fn lifetime_neutral_input(kind:ObjectKind,slot:usize)->bool {
    kind == ObjectKind::Device && matches!(slot,23|29|30)
}

#[test]
fn lifetime_neutral_dispatch_is_restricted_to_device_inputs() {
    for kind in [ObjectKind::Direct3D,ObjectKind::Device,ObjectKind::Texture,ObjectKind::Viewport,ObjectKind::Material] {
        for slot in 0..40 {
            assert_eq!(lifetime_neutral_input(kind,slot),kind==ObjectKind::Device && [23,29,30].contains(&slot));
        }
    }
}

#[test]
fn decoded_texture_snapshots_reuse_only_identical_pixels() {
    let mut cache=TextureCache::default();
    let a=cache.decoded_snapshot((1,false),1,1,vec![1,2,3,4]);
    let b=cache.decoded_snapshot((1,false),1,1,vec![1,2,3,4]);
    assert!(std::sync::Arc::ptr_eq(&a,&b));
    let c=cache.decoded_snapshot((1,false),1,1,vec![1,2,3,5]);
    assert_ne!(a.id,c.id);
    assert_eq!(a.rgba,vec![1,2,3,4]);
    assert_ne!(c.id,cache.decoded_snapshot((1,true),1,1,vec![1,2,3,5]).id);
    assert_eq!(cache.decoded_snapshot((2,false),1024,1024,vec![0;4*1024*1024]).id,0);
}

#[test]
fn packed_texture_view_compares_metadata_and_owns_queued_bytes() {
    use std::borrow::Cow;
    let mut raw=vec![0u8;8];
    let old=PackedTexture{width:2,height:2,pitch:4,alpha:false,key:None,raw:Cow::Borrowed(&raw)}.into_owned();
    assert!(old.same_pixels(&PackedTexture{width:2,height:2,pitch:4,alpha:false,key:None,raw:Cow::Borrowed(&raw)}));
    raw[0]=1;
    assert!(!old.same_pixels(&PackedTexture{width:2,height:2,pitch:4,alpha:false,key:None,raw:Cow::Borrowed(&raw)}));
    raw[0]=0;
    assert!(!old.same_pixels(&PackedTexture{width:2,height:2,pitch:4,alpha:false,key:Some((0,0)),raw:Cow::Borrowed(&raw)}));
    assert_eq!(old.raw.as_ref(),&[0u8;8]);
}
