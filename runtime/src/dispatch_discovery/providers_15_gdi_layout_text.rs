
fn gdi_layout_text(raw: &[u8], flags: u32, available: i32,
    advance: impl Fn(u8) -> i32) -> Vec<GdiTextLine> {
    const DT_WORDBREAK: u32 = 0x10;
    const DT_SINGLELINE: u32 = 0x20;
    const DT_NOPREFIX: u32 = 0x800;
    const DT_HIDEPREFIX: u32 = 0x0010_0000;
    let measure = |bytes: &[u8]| bytes.iter().fold(0i32, |sum, &b|
        sum.saturating_add(advance(b).max(0)));
    let mut lines = Vec::new();
    if raw.is_empty() { return lines; }
    // Treat CRLF as one break and lone CR/LF as breaks too.
    let mut normalized = Vec::with_capacity(raw.len());
    let mut prefixes=Vec::new();
    let mut at = 0;
    while at < raw.len() {
        let mut b = raw[at];
        at += 1;
        if b==b'&' && flags&DT_NOPREFIX==0 {
            let Some(&next)=raw.get(at) else {break;};
            if next==b'&' {at+=1;}
            else if next==b'\r' || next==b'\n' {continue;}
            else {
                if flags&DT_HIDEPREFIX==0 {prefixes.push(normalized.len());}
                b=next;
                at+=1;
            }
        }
        if b == b'\r' && raw.get(at) == Some(&b'\n') { at += 1; }
        normalized.push(if b == b'\r' || b == b'\n' { b'\n' } else { b });
    }
    if flags & DT_SINGLELINE != 0 {
        for b in &mut normalized { if *b == b'\n' { *b = b' '; } }
    }
    let mut emit=|start:usize,end:usize| {
        let bytes=&normalized[start..end];
        lines.push(GdiTextLine{bytes:bytes.to_vec(),width:measure(bytes),
            prefixes:prefixes[prefixes.partition_point(|&i|i<start)..prefixes.partition_point(|&i|i<end)].iter().map(|&i|i-start).collect()});
    };
    if flags & DT_SINGLELINE != 0 {
        emit(0,normalized.len());
        return lines;
    }
    let limit = available.max(0);
    let separator = |b: u8| b == b' ' || b == b'\t';
    let mut offset=0;
    for paragraph in normalized.split(|&b| b == b'\n') {
        let base=offset;
        offset+=paragraph.len()+1;
        if flags & DT_WORDBREAK == 0 {
            emit(base,base+paragraph.len());
            continue;
        }
        // Keep a long word intact (CALCRECT can grow to its width); discard
        // only separators at a soft break, not explicit blank lines/indent.
        let mut start = 0;
        let mut end = 0;
        let mut line_width = 0i32;
        let mut has_word = false;
        let mut cursor = 0;
        while cursor < paragraph.len() {
            let gap = cursor;
            while cursor < paragraph.len() && separator(paragraph[cursor]) { cursor += 1; }
            let word_start = cursor;
            while cursor < paragraph.len() && !separator(paragraph[cursor]) { cursor += 1; }
            if word_start == cursor { break; } // trailing whitespace
            let added = measure(&paragraph[gap..cursor]);
            if has_word && line_width.saturating_add(added) > limit {
                emit(base+start,base+end);
                start = word_start;
                line_width = measure(&paragraph[word_start..cursor]);
            } else {
                line_width = line_width.saturating_add(added);
            }
            has_word = true;
            end = cursor;
        }
        // Trailing separators must not inflate an otherwise fitting wrapped line.
        let tail_end = if has_word && line_width.saturating_add(measure(&paragraph[end..])) > limit { end } else { paragraph.len() };
        emit(base+start,base+tail_end);
    }
    lines
}

// Draw the accelerator at the measured character cell, clipped exactly
// like the text itself. Use the actual font advances rather than byte count.
fn gdi_raster_prefixes(pixels:&mut [u8], width:usize, clip:(i32,i32,i32,i32),
    x:i32, y:i32, line:&GdiTextLine, advance:impl Fn(u8)->i32, color:[u8;4]) {
    if line.prefixes.is_empty() || y<clip.1 || y>=clip.3 || y<0 {return;}
    let mut pen=x;
    for (index,&byte) in line.bytes.iter().enumerate() {
        let end=pen.saturating_add(advance(byte).max(0));
        if line.prefixes.binary_search(&index).is_ok() {
            for px in pen.max(clip.0).max(0)..end.min(clip.2) {
                let at=(y as usize).checked_mul(width).and_then(|v|v.checked_add(px as usize)).and_then(|v|v.checked_mul(4));
                if let Some(at)=at {
                    if let Some(dst)=pixels.get_mut(at..at.saturating_add(4)){dst.copy_from_slice(&color);}
                }
            }
        }
        pen=end;
    }
}

fn gdi_layout_height(lines: usize, cell_height: i32, external_leading: i32, flags: u32) -> i32 {
    let step = cell_height.saturating_add(if flags & 0x200 != 0 { external_leading } else { 0 }).max(1);
    step.saturating_mul(i32::try_from(lines).unwrap_or(i32::MAX))
}

// Keep the raw ANSI input legible without UTF-8 loss or embedded terminal escapes.
fn hud_ansi_preview(bytes: &[u8]) -> String {
    bytes.iter().take(512).flat_map(|&b| std::ascii::escape_default(b)).map(char::from).collect()
}

fn hud_draw_trace(caller: u32, flags: u32, raw: &[u8]) -> bool {
    use std::hash::{Hash, Hasher};
    if std::env::var_os("RECOIL_TEXT_TRACE").is_none() { return false; }
    // Avoid consuming the entire trace budget on repeated menu/HUD frames.
    thread_local! {
        static SEEN: std::cell::RefCell<BTreeSet<(u32,u32,u64)>> = std::cell::RefCell::new(BTreeSet::new());
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    raw.hash(&mut hash);
    let key = (caller,flags,hash.finish());
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        seen.len() < 2048 && seen.insert(key)
    })
}

fn hud_text_trace(kind: u8) -> bool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static FORMAT: AtomicUsize = AtomicUsize::new(0);
    static RESOURCE: AtomicUsize = AtomicUsize::new(0);
    if std::env::var_os("RECOIL_TEXT_TRACE").is_none() { return false; }
    let counter = match kind { 1 => &FORMAT, _ => &RESOURCE };
    counter.fetch_add(1, Ordering::Relaxed) < 2048
}

// The same signed origins are used by rasterization and by the tight
// window-DC staging region. NOCLIP disables the requested RECT, not the
// actual surface bounds. Signed alignment also handles a too-small cell.
fn gdi_text_start_y(bounds:(i32,i32,i32,i32),flags:u32,height:i32)->i32 {
    if flags&0x20==0{return bounds.1;}
    let spare=bounds.3.saturating_sub(bounds.1).saturating_sub(height);
    bounds.1.saturating_add(if flags&4!=0 {spare/2} else if flags&8!=0 {spare} else {0})
}
fn gdi_text_line_x(bounds:(i32,i32,i32,i32),flags:u32,width:i32)->i32{
    if flags&1!=0 {bounds.0.saturating_add(bounds.2.saturating_sub(bounds.0).saturating_sub(width)/2)}
    else if flags&2!=0 {bounds.2.saturating_sub(width)} else {bounds.0}
}
fn gdi_unclipped_text_bounds(lines:&[GdiTextLine],bounds:(i32,i32,i32,i32),flags:u32,
    font_height:i32,line_height:i32,font:Option<&crate::system_font::Font>)->Option<(i32,i32,i32,i32)>{
    let start=gdi_text_start_y(bounds,flags,font_height);
    let mut region:Option<(i32,i32,i32,i32)>=None;
    let mut include=|r:(i32,i32,i32,i32)| {
        if r.2<=r.0||r.3<=r.1{return;}
        region=Some(match region {
            Some(old)=>(old.0.min(r.0),old.1.min(r.1),old.2.max(r.2),old.3.max(r.3)),
            None=>r,
        });
    };
    for (index,line) in lines.iter().enumerate(){
        let x=gdi_text_line_x(bounds,flags,line.width);
        let y=start.saturating_add((index as i32).saturating_mul(line_height));
        // Includes opaque cell backgrounds and accelerator underlines.
        include((x,y,x.saturating_add(line.width),y.saturating_add(font_height)));
        if let Some(font)=font{
            let baseline=y.saturating_add(font.metrics.ascent);
            let mut pen=x;
            for &byte in &line.bytes {
                if let Some(g)=font.glyph(byte){
                    let gx=pen.saturating_add(g.left);
                    let gy=baseline.saturating_sub(g.top);
                    include((gx,gy,gx.saturating_add(g.width as i32),gy.saturating_add(g.rows as i32)));
                }
                pen=pen.saturating_add(font.advance(byte));
            }
        }
    }
    region
}

fn gdi_draw_text(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    hdc: u32,
    raw: &[u8],
    mut bounds: (i32, i32, i32, i32),
    rect_pointer: u32,
    flags: u32,
) -> Result<u32, DispatchError> {
    const DT_NOCLIP: u32 = 0x0000_0100;
    const DT_CALCRECT: u32 = 0x0000_0400;

    let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get(&hdc).cloned() else {
        return Ok(0);
    };
    let (fallback_height, nominal_width) = gdi_font_metrics(crt, hdc);
    let system_font = gdi_system_font(crt, hdc);
    let font_height = system_font.as_ref().map_or(fallback_height, |f| f.metrics.height);
    let external_leading = system_font.as_ref().map_or(0, |f| f.metrics.external_leading);
    let line_height = gdi_layout_height(1, font_height, external_leading, flags);
    if gdi_font_trace() {
        eprintln!("HUD_FONT_DRAW hdc={hdc:#x} font={:#x} backend={} text={:?} height={font_height} line_height={line_height} missing={:?}",
            dc.font, system_font.as_ref().map_or("bitmap", |f| f.resolved.as_str()),
            &raw[..raw.len().min(64)], system_font.as_ref().map(|f| f.missing(raw)));
    }
    let lines = gdi_layout_text(raw, flags, bounds.2.saturating_sub(bounds.0),
        |byte| system_font.as_ref().map_or_else(|| gdi_character_width(byte, nominal_width), |f| f.advance(byte)));
    let max_width = lines.iter().map(|line| line.width).max().unwrap_or(0);
    let total_height = gdi_layout_height(lines.len(), font_height, external_leading, flags);

    if flags & DT_CALCRECT != 0 {
        rect_pointer.checked_add(16).ok_or_else(|| DispatchError::GuestIo("DrawTextA RECT overflow".into()))?;
        bounds.2 = bounds.0.saturating_add(max_width);
        bounds.3 = bounds.1.saturating_add(total_height);
        for (offset, value) in [bounds.0, bounds.1, bounds.2, bounds.3]
            .into_iter()
            .enumerate()
        {
            io.write_u32(rect_pointer + offset as u32 * 4, value as u32)
                .map_err(DispatchError::GuestIo)?;
        }
        return Ok(total_height as u32);
    }

    if lines.is_empty() { return Ok(0); }

    // Memory DCs draw into their selected 32-bit bitmap. Window DCs use the
    // guest's primary DirectDraw surface as their backing store, converted to
    // BGRA for rasterization and packed back through the surface's real masks.
    let modal_target=dc.is_window_dc && modal_owns_window(crt,dc.hwnd);
    let (target_width, target_height, mut pixels, bitmap_pixels, primary_region) =
        if modal_target {
            let Some(canvas)=modal_canvas(crt,dc.hwnd) else {return Ok(0);};
            (canvas.width,canvas.height,canvas.pixels.clone(),None,None)
        } else if let Some(GdiObject::Bitmap(bitmap)) = crt.gdi_objects.get(&dc.bitmap) {
            if bitmap.bpp != 32 || bitmap.width <= 0 || bitmap.height <= 0 {
                return Err(DispatchError::GuestIo(
                    "DrawTextA memory DC requires a 32-bit GDI bitmap".into(),
                ));
            }
            let byte_len = (bitmap.width as usize)
                .checked_mul(bitmap.height as usize)
                .and_then(|value| value.checked_mul(4))
                .ok_or_else(|| DispatchError::GuestIo("GDI bitmap size overflow".into()))?;
            let pixels = io
                .read_bytes(bitmap.pixels, byte_len)
                .map_err(DispatchError::GuestIo)?;
            (
                bitmap.width,
                bitmap.height,
                pixels,
                Some(bitmap.pixels),
                None,
            )
        } else if dc.is_window_dc {
            let Some(surface) = crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned() else {
                return Ok(total_height as u32);
            };
            if surface.width == 0 || surface.height == 0 || surface.pixels == 0 {
                return Ok(total_height as u32);
            }
            let palette = crt.ddraw.palettes.get(&surface.palette).cloned();
            let (width,height)=(surface.width as i32,surface.height as i32);
            let requested=if flags&DT_NOCLIP!=0{
                let Some(r)=gdi_unclipped_text_bounds(&lines,bounds,flags,font_height,line_height,system_font.as_deref())
                    else{return Ok(total_height as u32);};
                r
            }else{bounds};
            let rect=(requested.0.max(0),requested.1.max(0),requested.2.min(width),requested.3.min(height));
            if rect==(0,0,width,height) {
                // Keep the bulk path for full-surface paint.
                let pixels=ddraw_surface_to_bgra(io,&surface,palette.as_ref())?;
                (width,height,pixels,None,Some(GdiWindowTextTarget::Full(surface,palette)))
            } else {
                if rect.2<=rect.0 || rect.3<=rect.1 {return Ok(total_height as u32);}
                let region=GdiTextRegion::read(io,surface,palette,rect)?;
                // Translate the original (not clipped) layout origin. Alignment
                // and word wrapping are independent of the staging area.
                bounds=(bounds.0.saturating_sub(rect.0),bounds.1.saturating_sub(rect.1),
                    bounds.2.saturating_sub(rect.0),bounds.3.saturating_sub(rect.1));
                (rect.2-rect.0,rect.3-rect.1,region.original.clone(),None,Some(GdiWindowTextTarget::Region(region)))
            }
        } else {
            return Ok(total_height as u32);
        };

    let clip = flags & DT_NOCLIP == 0;
    let mut clip_left = if clip { bounds.0.max(0) } else { 0 };
    let mut clip_right = if clip {
        bounds.2.min(target_width)
    } else {
        target_width
    };
    let mut clip_top = if clip { bounds.1.max(0) } else { 0 };
    let mut clip_bottom = if clip {
        bounds.3.min(target_height)
    } else {
        target_height
    };
    if modal_target {
        if let Some(&(l,t,r,b))=crt.modal_paint_clips.get(&hdc){
            clip_left=clip_left.max(l);clip_top=clip_top.max(t);
            clip_right=clip_right.min(r);clip_bottom=clip_bottom.min(b);
        }
    }
    if clip_right <= clip_left || clip_bottom <= clip_top {
        return Ok(total_height as u32);
    }

    let start_y=gdi_text_start_y(bounds,flags,font_height);

    let text_color = gdi_color_bgra(dc.text_color);
    let background_color = gdi_color_bgra(dc.bk_color);
    let opaque = dc.bk_mode == 2;
    let bold =
        matches!(crt.gdi_objects.get(&dc.font), Some(GdiObject::Font(font)) if font.weight >= 600);
    let target_width = target_width as usize;
    let upper_overhang=system_font.as_ref().map_or(0,|f|f.upper_overhang());

    for (line_index, layout_line) in lines.iter().enumerate() {
        let line = &layout_line.bytes;
        let line_x=gdi_text_line_x(bounds,flags,layout_line.width);
        let y = start_y.saturating_add((line_index as i32).saturating_mul(line_height));
        if !gdi_line_can_reach_clip(y,clip_bottom,upper_overhang) { break; }
        if let Some(f) = system_font.as_ref() {
            gdi_raster_system_line(&mut pixels, target_width, (clip_left,clip_top,clip_right,clip_bottom),
                line_x, y, line, f, text_color, opaque.then_some(background_color));
            let underline=y.saturating_add(f.metrics.ascent.max(0).min((font_height-1).max(0)));
            gdi_raster_prefixes(&mut pixels,target_width,(clip_left,clip_top,clip_right,clip_bottom),
                line_x,underline,layout_line,|b|f.advance(b),text_color);
            continue;
        }
        let y0 = y.max(clip_top).max(0);
        let y1 = y
            .saturating_add(font_height)
            .min(clip_bottom)
            .min(target_height);
        if y1 <= y0 {
            continue;
        }
        for pixel_y in y0..y1 {
            let mut x = line_x;
            let glyph_y = pixel_y - y;
            let row_start = (pixel_y as usize)
                .checked_mul(target_width)
                .and_then(|value| value.checked_mul(4))
                .ok_or_else(|| DispatchError::GuestIo("GDI row offset overflow".into()))?;
            for byte in line {
                let char_width = gdi_character_width(*byte, nominal_width);
                let cell_left = x;
                let cell_right = x.saturating_add(char_width);
                if opaque {
                    let fill_left = cell_left.max(clip_left);
                    let fill_right = cell_right.min(clip_right);
                    for px in fill_left..fill_right {
                        let offset = row_start + (px as usize) * 4;
                        pixels[offset..offset + 4].copy_from_slice(&background_color);
                    }
                }

                let glyph = gdi_glyph_rows(*byte);
                for glyph_row in 0..7 {
                    let glyph_top = (glyph_row as i32 * font_height) / 7;
                    let glyph_bottom = ((glyph_row as i32 + 1) * font_height) / 7;
                    if glyph_y < glyph_top || glyph_y >= glyph_bottom {
                        continue;
                    }
                    for glyph_col in 0..5 {
                        if glyph[glyph_row] & (1 << (4 - glyph_col)) == 0 {
                            continue;
                        }
                        // The measured advance includes a bearing. Drawing ink
                        // across all six columns joins adjacent small HUD glyphs.
                        let ink_width = if char_width >= 6 { char_width - 1 } else { char_width };
                        let glyph_left = cell_left + (glyph_col as i32 * ink_width) / 5;
                        let glyph_right = cell_left + ((glyph_col as i32 + 1) * ink_width) / 5;
                        if glyph_right <= glyph_left { continue; }
                        let pixel_left = glyph_left.max(clip_left);
                        // At small sizes synthetic bold closes one-pixel counters.
                        let pixel_right = (glyph_right + if bold && ink_width >= 8 { 1 } else { 0 })
                            .min(cell_left + ink_width).min(clip_right);
                        for px in pixel_left..pixel_right {
                            let offset = row_start + (px as usize) * 4;
                            pixels[offset..offset + 4].copy_from_slice(&text_color);
                        }
                    }
                }
                x = cell_right;
            }
        }
        gdi_raster_prefixes(&mut pixels,target_width,(clip_left,clip_top,clip_right,clip_bottom),
            line_x,y.saturating_add((font_height-1).max(0)),layout_line,
            |b|gdi_character_width(b,nominal_width),text_color);
    }

    if modal_target {
        if let Some(canvas)=modal_canvas(crt,dc.hwnd) {canvas.pixels=pixels;}
    } else if let Some(pixel_address) = bitmap_pixels {
        io.write_bytes(pixel_address, &pixels)
            .map_err(DispatchError::GuestIo)?;
    } else if let Some(target) = primary_region {
        match target {
            GdiWindowTextTarget::Region(region)=>region.write(io,&pixels)?,
            GdiWindowTextTarget::Full(surface,palette)=>ddraw_bgra_to_surface(io,&surface,&pixels,palette.as_ref())?,
        }
    }
    Ok(total_height as u32)
}

#[allow(clippy::too_many_arguments)]
// Serialize only the GDI objects whose layout and backing storage we
// actually implement. A NULL output is a size query, not an invalid handle.
fn gdi_get_object(io:&mut dyn GuestIo,crt:&CrtState,object:u32,size:u32,buffer:u32)->Result<u32,DispatchError>{
    let raw=match crt.gdi_objects.get(&object){
        Some(GdiObject::Bitmap(bitmap))=>{
            let mut raw=vec![0u8;24];
            raw[4..8].copy_from_slice(&bitmap.width.to_le_bytes());
            raw[8..12].copy_from_slice(&bitmap.height.to_le_bytes());
            let Some(pitch)=bitmap.width.checked_mul(4) else{return Ok(0);};
            raw[12..16].copy_from_slice(&pitch.to_le_bytes());
            raw[16..18].copy_from_slice(&1u16.to_le_bytes());
            raw[18..20].copy_from_slice(&(bitmap.bpp as u16).to_le_bytes());
            raw[20..24].copy_from_slice(&bitmap.pixels.to_le_bytes());
            raw
        }
        Some(GdiObject::Font(font))=>{
            let mut raw=vec![0u8;60];
            raw[0..4].copy_from_slice(&font.height.to_le_bytes());
            raw[4..8].copy_from_slice(&font.width.to_le_bytes());
            raw[16..20].copy_from_slice(&font.weight.to_le_bytes());
            raw[20]=u8::from(font.italic);
            raw[23]=font.charset;
            let bytes=font.facename.as_bytes();
            let count=bytes.len().min(31);
            raw[28..28+count].copy_from_slice(&bytes[..count]);
            raw
        }
        Some(GdiObject::Brush(color))=>{
            let mut raw=vec![0u8;12];
            if *color==u32::MAX{raw[..4].copy_from_slice(&1u32.to_le_bytes());}
            else{raw[4..8].copy_from_slice(&color.to_le_bytes());}
            raw
        }
        _=>return Ok(0),
    };
    let required=raw.len() as u32;
    if buffer==0{return Ok(required);}
    if size<required{return Ok(0);}
    io.write_bytes(buffer,&raw).map_err(DispatchError::GuestIo)?;
    Ok(required)
}

// The shared DirectDraw primary owns the active indexed display palette.
// A true-color display has no system palette; do not synthesize black
// entries or expose an unrelated offscreen texture palette to a codec.
fn gdi_system_palette(crt:&CrtState,hdc:u32)->Option<&[u32]>{
    if !matches!(crt.gdi_objects.get(&hdc),Some(GdiObject::Dc(_))){return None;}
    let surface=crt.ddraw.surfaces.get(&crt.ddraw.primary)?;
    if surface.bpp!=8||surface.lost{return None;}
    let entries=&crt.ddraw.palettes.get(&surface.palette)?.entries;
    Some(&entries[..entries.len().min(256)])
}
fn gdi_get_system_palette_entries(io:&mut dyn GuestIo,crt:&CrtState,hdc:u32,
    start:u32,count:u32,destination:u32)->Result<u32,DispatchError>{
    let Some(entries)=gdi_system_palette(crt,hdc) else{return Ok(0);};
    if destination==0{return Ok(entries.len() as u32);}
    let start=start as usize;
    if start>=entries.len(){return Ok(0);}
    let count=(count as usize).min(entries.len()-start);
    if count==0{return Ok(0);}
    let mut raw=Vec::with_capacity(count*4);
    for entry in &entries[start..start+count]{raw.extend(entry.to_le_bytes());}
    io.write_bytes(destination,&raw).map_err(DispatchError::GuestIo)?;
    Ok(count as u32)
}
