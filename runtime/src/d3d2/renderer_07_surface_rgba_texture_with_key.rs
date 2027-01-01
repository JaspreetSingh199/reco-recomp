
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

