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
