
pub fn ddraw_clipper_method_provider_address(index: usize) -> u32 {
    DDRAW_CLIPPER_PROVIDER_BASE + (index as u32) * 4
}

pub fn ddraw_surface_method_provider_address(index: usize) -> u32 {
    DDRAW_SURFACE_PROVIDER_BASE + (index as u32) * 4
}

pub const DDRAW2_METHOD_PROVIDER_BASE: u32 = 0x7ffe_0520;
pub const DDRAW_PALETTE_METHOD_COUNT: usize = 7;
pub const DDRAW_PALETTE_PROVIDER_BASE: u32 = 0x7ffe_0500;

pub fn ddraw2_method_provider_address(index: usize) -> u32 {
    DDRAW2_METHOD_PROVIDER_BASE + (index as u32) * 4
}

pub fn ddraw_palette_method_provider_address(index: usize) -> u32 {
    DDRAW_PALETTE_PROVIDER_BASE + (index as u32) * 4
}

const DD_OK: u32 = 0;
// The software emulation layer supports basic blits.
const DDCAPS_BLT: u32 = 0x0000_0040;
const DDCAPS_DX7_SIZE: usize = 0x17c;
const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
const DDERR_PRIMARYSURFACEALREADYEXISTS: u32 = 0x8876_0234;
const DDERR_SURFACEBUSY: u32 = 0x8876_01ae;
const DDERR_NOPALETTEATTACHED: u32 = 0x8876_023c;
const DDERR_SURFACELOST: u32 = 0x8876_01c2;
const DDERR_CANTPAGELOCK: u32 = 0x8876_0280;
const DDERR_NOTPAGELOCKED: u32 = 0x8876_02a8;
const DDERR_UNSUPPORTED: u32 = 0x8000_4001;
const DDERR_ALREADYINITIALIZED: u32 = 0x8876_0005;
const DDERR_NOCLIPPERATTACHED: u32 = 0x8876_0238;
const DDERR_NOCLIPLIST: u32 = 0x8876_00cd;
const DDERR_CLIPPERISUSINGHWND: u32 = 0x8876_0237;
const E_FAIL: u32 = 0x8000_4005;

const DDSD_CAPS: u32 = 0x0000_0001;
const DDSD_HEIGHT: u32 = 0x0000_0002;
const DDSD_WIDTH: u32 = 0x0000_0004;
const DDSD_PITCH: u32 = 0x0000_0008;
const DDSD_BACKBUFFERCOUNT: u32 = 0x0000_0020;
const DDSD_LPSURFACE: u32 = 0x0000_0800;
const DDSD_PIXELFORMAT: u32 = 0x0000_1000;
const DDSD_CKDESTBLT: u32 = 0x0000_4000;
const DDSD_CKSRCBLT: u32 = 0x0001_0000;

const DDSCAPS_BACKBUFFER: u32 = 0x0000_0004;
const DDSCAPS_COMPLEX: u32 = 0x0000_0008;
const DDSCAPS_FLIP: u32 = 0x0000_0010;
const DDSCAPS_FRONTBUFFER: u32 = 0x0000_0020;
const DDSCAPS_PRIMARYSURFACE: u32 = 0x0000_0200;
const DDSCAPS_SYSTEMMEMORY: u32 = 0x0000_0800;

const DDCKEY_DESTBLT: u32 = 0x0000_0002;
const DDCKEY_DESTOVERLAY: u32 = 0x0000_0004;
const DDCKEY_SRCBLT: u32 = 0x0000_0008;
const DDCKEY_SRCOVERLAY: u32 = 0x0000_0010;

const DDBLT_ASYNC: u32 = 0x0000_0200;
const DDBLT_COLORFILL: u32 = 0x0000_0400;
const DDBLT_KEYDEST: u32 = 0x0000_2000;
const DDBLT_KEYDESTOVERRIDE: u32 = 0x0000_4000;
const DDBLT_KEYSRC: u32 = 0x0000_8000;
const DDBLT_KEYSRCOVERRIDE: u32 = 0x0001_0000;
const DDERR_NOCOLORKEY: u32 = 0x8876_00d7;
const DDBLT_WAIT: u32 = 0x0100_0000;
const DDBLT_DEPTHFILL: u32 = 0x0200_0000;
const DDSCAPS_ZBUFFER: u32 = 0x0002_0000;
const DDBLT_DONOTWAIT: u32 = 0x0800_0000;

const DDBLTFAST_SRCCOLORKEY: u32 = 0x0000_0001;
const DDBLTFAST_DESTCOLORKEY: u32 = 0x0000_0002;
const DDBLTFAST_WAIT: u32 = 0x0000_0010;
const DDBLTFAST_DONOTWAIT: u32 = 0x0000_0020;

fn ddraw_method_argument_count(index: usize, second: bool) -> usize {
    match index {
        0 => 3,
        1 | 2 | 3 => 1,
        4 => 4,
        5 => 5,
        6 => 4,
        7 => 3,
        8 | 9 => 5,
        10 => 1,
        11 => 3,
        12 => 2,
        13 => 3,
        14 => 2,
        15 | 16 | 17 | 18 => 2,
        19 => 1,
        20 => 3,
        21 => {
            if second {
                6
            } else {
                4
            }
        }
        22 => 3,
        23 => 4,
        _ => 0,
    }
}

fn ddraw_surface_argument_count(index: usize) -> usize {
    match index {
        0 => 3,
        1 | 2 | 24 | 27 => 1,
        3 | 4 | 13 | 14 | 15 | 17 | 18 | 20 | 21 | 22 | 26 | 28 | 31 | 32 | 34 | 36 | 37 | 38 => 2,
        8 | 9 | 11 | 12 | 16 | 19 | 23 | 29 | 30 | 35 => 3,
        6 => 4,
        25 => 5,
        5 | 7 | 33 => 6,
        10 => 4,
        _ => 0,
    }
}

fn ddraw_clipper_argument_count(index: usize) -> usize {
    match index {
        0 => 3,
        1 | 2 => 1,
        3 => 4,
        4 | 6 => 2,
        5 => 3,
        7 | 8 => 3,
        _ => 0,
    }
}

fn ddraw_palette_argument_count(index: usize) -> usize {
    match index {
        0 => 3,
        1 | 2 => 1,
        3 => 2,
        4 => 5,
        5 => 4,
        6 => 5,
        _ => 0,
    }
}

fn ddraw_rect_bounds(
    io: &dyn GuestIo,
    pointer: u32,
) -> Result<Option<(i32, i32, i32, i32)>, DispatchError> {
    if pointer == 0 {
        return Ok(None);
    }
    let bytes = io.read_bytes(pointer, 16).map_err(DispatchError::GuestIo)?;
    let value = |offset: usize| {
        i32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    };
    Ok(Some((value(0), value(4), value(8), value(12))))
}

fn ddraw_bpp_bytes(bpp: u32) -> Result<u32, DispatchError> {
    match bpp {
        8 => Ok(1),
        16 => Ok(2),
        24 => Ok(3),
        32 => Ok(4),
        other => Err(DispatchError::GuestIo(format!(
            "unsupported DirectDraw pixel depth {other}"
        ))),
    }
}

fn ddraw_pitch(width: u32, bpp: u32) -> Result<u32, DispatchError> {
    let bits = width
        .checked_mul(bpp)
        .ok_or_else(|| DispatchError::GuestIo("surface pitch overflow".into()))?;
    Ok(bits
        .checked_add(31)
        .ok_or_else(|| DispatchError::GuestIo("surface pitch overflow".into()))?
        / 32
        * 4)
}

fn ddraw_unpack_channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let maximum = mask >> shift;
    let component = (value & mask) >> shift;
    ((u64::from(component) * 255 + u64::from(maximum) / 2) / u64::from(maximum)) as u8
}

fn ddraw_pack_channel(value: u8, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let maximum = mask >> shift;
    let component = (u64::from(value) * u64::from(maximum) + 127) / 255;
    ((component as u32) << shift) & mask
}

// Accepted wide RGB surface descriptors need not use byte-ordered BGR.
fn ddraw_wide_rgb_masks(format:DdrawPixelFormat,bpp:u32)->Result<[u32;4],DispatchError> {
    let masks=[format.red_mask,format.green_mask,format.blue_mask,format.alpha_mask];
    let limit=if bpp==24 {0x00ff_ffff} else {u32::MAX};
    let mut used=0;
    for (index,mask) in masks.into_iter().enumerate() {
        if mask==0 {
            if index<3 {return Err(DispatchError::GuestIo("missing RGB channel mask".into()));}
            continue;
        }
        let bits=mask>>mask.trailing_zeros();
        if mask&!limit!=0 || mask&used!=0 || bits&(bits.wrapping_add(1))!=0 {
            return Err(DispatchError::GuestIo("invalid wide RGB channel masks".into()));
        }
        used|=mask;
    }
    Ok(masks)
}
fn ddraw_read_packed_pixel(pixel:&[u8])->u32 {
    let mut bytes=[0;4];
    bytes[..pixel.len()].copy_from_slice(pixel);
    u32::from_le_bytes(bytes)
}

fn rgb565_bgra_scalar(source:&[u8],row:&mut [u8]) {
    for (packed,bgra) in source.chunks_exact(2).zip(row.chunks_exact_mut(4)) {
        let word=u32::from(u16::from_le_bytes([packed[0],packed[1]]));
        let blue=((word&31)*255+15)/31;
        let green=(((word>>5)&63)*255+31)/63;
        let red=((word>>11)*255+15)/31;
        bgra.copy_from_slice(&[blue as u8,green as u8,red as u8,255]);
    }
}

#[cfg(any(target_arch="x86",target_arch="x86_64"))]
#[target_feature(enable="sse2")]
unsafe fn rgb565_bgra_sse2(source:&[u8],row:&mut [u8]) {
    #[cfg(target_arch="x86")]
    use std::arch::x86::*;
    #[cfg(target_arch="x86_64")]
    use std::arch::x86_64::*;
    let count=source.len()/16;
    debug_assert_eq!(source.len()*2,row.len());
    // These multiply/shift expansions are exactly round(n*255/31 or /63)
    // over their respective channel domains (not bit replication).
    let mask5=_mm_set1_epi16(31);
    let mask6=_mm_set1_epi16(63);
    let m5=_mm_set1_epi16(527);
    let m6=_mm_set1_epi16(259);
    let b5=_mm_set1_epi16(23);
    let b6=_mm_set1_epi16(33);
    let zero=_mm_setzero_si128();
    let alpha=_mm_set1_epi8(-1);
    for i in 0..count {
        // Each unaligned load covers 8 packed pixels; each store covers 4.
        unsafe {
            let words=_mm_loadu_si128(source.as_ptr().add(i*16).cast());
            let blue=_mm_srli_epi16::<6>(_mm_add_epi16(_mm_mullo_epi16(_mm_and_si128(words,mask5),m5),b5));
            let green=_mm_srli_epi16::<6>(_mm_add_epi16(_mm_mullo_epi16(_mm_and_si128(_mm_srli_epi16::<5>(words),mask6),m6),b6));
            let red=_mm_srli_epi16::<6>(_mm_add_epi16(_mm_mullo_epi16(_mm_srli_epi16::<11>(words),m5),b5));
            let bg=_mm_unpacklo_epi8(_mm_packus_epi16(blue,zero),_mm_packus_epi16(green,zero));
            let ra=_mm_unpacklo_epi8(_mm_packus_epi16(red,zero),alpha);
            _mm_storeu_si128(row.as_mut_ptr().add(i*32).cast(),_mm_unpacklo_epi16(bg,ra));
            _mm_storeu_si128(row.as_mut_ptr().add(i*32+16).cast(),_mm_unpackhi_epi16(bg,ra));
        }
    }
    rgb565_bgra_scalar(&source[count*16..],&mut row[count*32..]);
}

fn rgb565_to_bgra(raw: &[u8], pitch: usize, width: usize, output: &mut [u8]) {
    if width == 0 { return; }
    #[cfg(any(target_arch="x86",target_arch="x86_64"))]
    let simd=std::is_x86_feature_detected!("sse2");
    for (source,row) in raw.chunks_exact(pitch).zip(output.chunks_exact_mut(width*4)) {
        let source=&source[..width*2];
        #[cfg(any(target_arch="x86",target_arch="x86_64"))]
        if simd {
            // Runtime feature detection and row slicing establish the prerequisites.
            unsafe {rgb565_bgra_sse2(source,row);}
            continue;
        }
        rgb565_bgra_scalar(source,row);
    }
}

#[test]
fn rgb565_bgra_simd_matches_scalar_for_every_word_and_pitched_tail() {
    let raw:Vec<u8>=(0..=u16::MAX).flat_map(u16::to_le_bytes).collect();
    let mut expected=vec![0;raw.len()*2];
    let mut actual=expected.clone();
    rgb565_bgra_scalar(&raw,&mut expected);
    rgb565_to_bgra(&raw,raw.len(),raw.len()/2,&mut actual);
    assert_eq!(actual,expected);
    let width=19;
    let pitch=width*2+6;
    let mut actual=vec![0;2*width*4];
    let mut expected=actual.clone();
    for y in 0..2 {
        rgb565_bgra_scalar(&raw[y*pitch..y*pitch+width*2],&mut expected[y*width*4..(y+1)*width*4]);
    }
    rgb565_to_bgra(&raw[..2*pitch],pitch,width,&mut actual);
    assert_eq!(actual,expected);
}

pub(crate) fn ddraw_surface_to_bgra(
    io: &dyn GuestIo,
    surface: &DdrawSurface,
    palette: Option<&DdrawPalette>,
) -> Result<Vec<u8>, DispatchError> {
    let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)? as usize;
    let row_bytes = (surface.width as usize)
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| DispatchError::GuestIo("surface row size overflow".into()))?;
    let pitch = if surface.pitch == 0 {
        ddraw_pitch(surface.width, surface.bpp)? as usize
    } else {
        surface.pitch as usize
    };
    if pitch < row_bytes || surface.pixels == 0 {
        return Err(DispatchError::GuestIo(
            "invalid DirectDraw surface backing store".into(),
        ));
    }
    let raw_len = pitch
        .checked_mul(surface.height as usize)
        .ok_or_else(|| DispatchError::GuestIo("surface buffer size overflow".into()))?;
    let raw = io
        .read_bytes_view(surface.pixels, raw_len)
        .map_err(DispatchError::GuestIo)?;
    ddraw_decode_bgra(surface, palette, pitch, bytes_per_pixel, &raw)
}

fn ddraw_decode_bgra(surface: &DdrawSurface, palette: Option<&DdrawPalette>,
    pitch: usize, bytes_per_pixel: usize, raw: &[u8]) -> Result<Vec<u8>, DispatchError> {
    let output_len = (surface.width as usize)
        .checked_mul(surface.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("GDI staging buffer size overflow".into()))?;
    let mut output = vec![0u8; output_len];
    let format = &surface.pixel_format;
    let wide_masks=if matches!(surface.bpp,24|32) {Some(ddraw_wide_rgb_masks(*format,surface.bpp)?)}else{None};
    if surface.bpp == 16 && (format.red_mask, format.green_mask, format.blue_mask) == (0xf800, 0x07e0, 0x001f) {
        rgb565_to_bgra(&raw, pitch, surface.width as usize, &mut output);
        return Ok(output);
    }
    for y in 0..surface.height as usize {
        for x in 0..surface.width as usize {
            let src = y * pitch + x * bytes_per_pixel;
            let (b, g, r) = match surface.bpp {
                8 => {
                    let index = raw[src] as usize;
                    let entry = palette
                        .and_then(|palette| palette.entries.get(index))
                        .copied()
                        .unwrap_or_else(|| {
                            let value = raw[src] as u32;
                            value | (value << 8) | (value << 16)
                        });
                    (
                        ((entry >> 16) & 0xff) as u8,
                        ((entry >> 8) & 0xff) as u8,
                        (entry & 0xff) as u8,
                    )
                }
                16 => {
                    let value = u16::from_le_bytes([raw[src], raw[src + 1]]) as u32;
                    (
                        ddraw_unpack_channel(value, surface.pixel_format.blue_mask),
                        ddraw_unpack_channel(value, surface.pixel_format.green_mask),
                        ddraw_unpack_channel(value, surface.pixel_format.red_mask),
                    )
                }
                24 | 32 => {
                    let [r,g,b,_]=wide_masks.unwrap();
                    if [r,g,b]==[0x00ff0000,0x0000ff00,0x000000ff] {(raw[src],raw[src+1],raw[src+2])}
                    else {
                        let word=ddraw_read_packed_pixel(&raw[src..src+bytes_per_pixel]);
                        (ddraw_unpack_channel(word,b),ddraw_unpack_channel(word,g),ddraw_unpack_channel(word,r))
                    }
                },
                other => {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported DirectDraw GetDC depth {other}"
                    )))
                }
            };
            let dst = (y * surface.width as usize + x) * 4;
            output[dst..dst + 4].copy_from_slice(&[b, g, r, 0xff]);
        }
    }
    Ok(output)
}

fn ddraw_bgra_to_surface(
    io: &mut dyn GuestIo,
    surface: &DdrawSurface,
    bgra: &[u8],
    palette: Option<&DdrawPalette>,
) -> Result<(), DispatchError> {
    let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)? as usize;
    let row_bytes = (surface.width as usize)
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| DispatchError::GuestIo("surface row size overflow".into()))?;
    let pitch = if surface.pitch == 0 {
        ddraw_pitch(surface.width, surface.bpp)? as usize
    } else {
        surface.pitch as usize
    };
    if pitch < row_bytes || surface.pixels == 0 {
        return Err(DispatchError::GuestIo(
            "invalid DirectDraw surface backing store".into(),
        ));
    }
    let expected = (surface.width as usize)
        .checked_mul(surface.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("GDI staging buffer size overflow".into()))?;
    if bgra.len() < expected {
        return Err(DispatchError::GuestIo(
            "GDI staging buffer is shorter than the DirectDraw surface".into(),
        ));
    }
    let output_len = pitch
        .checked_mul(surface.height as usize)
        .ok_or_else(|| DispatchError::GuestIo("surface buffer size overflow".into()))?;
    // GDI staging exposes color, not raw palette indices/unused bits. Preserve
    // the original packed bytes for any unchanged pixel and all row padding.
    let original_bgra = ddraw_surface_to_bgra(io, surface, palette)?;
    let mut output = io.read_bytes(surface.pixels, output_len).map_err(DispatchError::GuestIo)?;
    ddraw_encode_bgra(surface, palette, pitch, bytes_per_pixel, &original_bgra, bgra, &mut output)?;
    io.write_bytes(surface.pixels, &output).map_err(DispatchError::GuestIo)
}
