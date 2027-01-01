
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
