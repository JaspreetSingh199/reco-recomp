
fn gdi_text_metrics(crt: &CrtState, hdc: u32) -> Option<[u8; 56]> {
    let GdiObject::Dc(dc) = crt.gdi_objects.get(&hdc)? else {
        return None;
    };
    let (height, width) = gdi_font_metrics(crt, hdc);
    let font = match crt.gdi_objects.get(&dc.font) {
        Some(GdiObject::Font(font)) => Some(font),
        _ => None,
    };
    let system = gdi_system_font(crt, hdc);
    let weight = font.map(|font| font.weight).unwrap_or(400);
    let italic = font.is_some_and(|font| font.italic);
    let mut raw = [0u8; 56];
    let mut fields: [(usize, i32); 8] = [
        (0, height),
        (4, height - (height / 4).max(1)),
        (8, (height / 4).max(1)),
        (12, 0),
        (16, 0),
        (20, width),
        (24, width),
        (28, weight),
    ];
    if let Some(f) = system {
        let m = f.metrics;
        fields = [(0,m.height),(4,m.ascent),(8,m.descent),(12,m.internal_leading),
            (16,m.external_leading),(20,m.average),(24,m.max_advance),(28,weight)];
    }
    for (offset, value) in fields {
        raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    raw[44] = 32;
    raw[45] = 255;
    raw[46] = b'?';
    raw[47] = b' ';
    raw[48] = u8::from(italic);
    raw[52] = font.map_or(0, |f| f.charset);
    Some(raw)
}

pub(crate) fn gdi_glyph_rows(byte: u8) -> [u8; 7] {
    let character = byte as char;
    match character {
        'a' => [0,0,14,1,15,17,15],
        'b' => [16,16,22,25,17,17,30],
        'c' => [0,0,14,16,16,17,14],
        'd' => [1,1,13,19,17,17,15],
        'e' => [0,0,14,17,31,16,14],
        'f' => [6,9,8,28,8,8,8],
        'g' => [0,0,15,17,15,1,14],
        'h' => [16,16,22,25,17,17,17],
        'i' => [4,0,12,4,4,4,14],
        'j' => [2,0,6,2,2,18,12],
        'k' => [16,16,18,20,24,20,18],
        'l' => [12,4,4,4,4,4,14],
        'm' => [0,0,26,21,21,21,21],
        'n' => [0,0,22,25,17,17,17],
        'o' => [0,0,14,17,17,17,14],
        'p' => [0,0,30,17,30,16,16],
        'q' => [0,0,15,17,15,1,1],
        'r' => [0,0,22,25,16,16,16],
        's' => [0,0,15,16,14,1,30],
        't' => [8,8,28,8,8,9,6],
        'u' => [0,0,17,17,17,19,13],
        'v' => [0,0,17,17,17,10,4],
        'w' => [0,0,17,17,21,21,10],
        'x' => [0,0,17,10,4,10,17],
        'y' => [0,0,17,17,15,1,14],
        'z' => [0,0,31,2,4,8,31],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01111, 0b10000, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110,
        ],
        '6' => [
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ',' => [0, 0, 0, 0, 0b01100, 0b01100, 0b01000],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        ';' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0b01000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '\\' => [
            0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '=' => [0, 0b11111, 0, 0b11111, 0, 0, 0],
        '\'' => [0b00100, 0b00100, 0b00010, 0, 0, 0, 0],
        '"' => [0b01010, 0b01010, 0b00100, 0, 0, 0, 0],
        ' ' => [0; 7],
        _ => [
            0b11111, 0b10001, 0b10101, 0b10101, 0b10101, 0b10001, 0b11111,
        ],
    }
}

fn gdi_character_width(byte: u8, nominal_width: i32) -> i32 {
    match byte {
        b' ' => (nominal_width / 2).max(1),
        b'i' | b'I' | b'l' | b'L' => ((i64::from(nominal_width) * 2 / 3) as i32).max(1),
        _ => nominal_width.max(1),
    }
}

fn gdi_measure_text(raw: &[u8], nominal_width: i32) -> i32 {
    raw.iter().fold(0i32, |width, byte| {
        width.saturating_add(gdi_character_width(*byte, nominal_width))
    })
}

fn gdi_color_bgra(color: u32) -> [u8; 4] {
    [
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
        0xff,
    ]
}

// Legacy Win32 menus use the same fixed-cell geometry for the framebuffer
// fallback and the host overlay. Only verified native UI scale is published
// in CrtState; original/small render modes retain 100 percent.
pub(crate) fn legacy_menu_scale(crt:&CrtState,width:u32,height:u32)->u32 {
    crate::native_image::ui_scale_percent(width,height,crt.retail_ui_scale).unwrap_or(100)
}
pub(crate) fn legacy_menu_px(value:i32,scale:u32)->i32 {
    ((i64::from(value)*i64::from(scale)+50)/100).clamp(0,i64::from(i32::MAX)) as i32
}
pub(crate) fn legacy_menu_label(text:&str)->(Vec<u8>,Vec<usize>) {
    let mut lines=gdi_layout_text(text.as_bytes(),0x20,i32::MAX,|_|8);
    lines.pop().map(|line|(line.bytes,line.prefixes)).unwrap_or_default()
}
pub(crate) fn legacy_menu_label_width(text:&str,scale:u32)->i32 {
    let (bytes,_)=legacy_menu_label(text);
    legacy_menu_px((bytes.len().min((i32::MAX/8) as usize) as i32)*8,scale)
}

fn draw_menu_bar_surface_original(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    hwnd: u32,
) -> Result<bool, DispatchError> {
    let menu_handle = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
    let Some(menu) = crt.menus.get(&menu_handle).cloned() else {
        return Ok(menu_handle == 0);
    };
    let Some(surface) = crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned() else {
        return Ok(true);
    };
    if surface.width == 0 || surface.height == 0 || surface.pixels == 0 {
        return Ok(true);
    }
    let hdc = gdi_next_handle(crt);
    crt.gdi_objects.insert(
        hdc,
        GdiObject::Dc(GdiDc {
            bitmap: 0,
            hwnd,
            is_window_dc: true,
            font: 0,
            text_color: 0x0000_0000,
            bk_color: 0x00c0_c0c0,
            bk_mode: 2,
        }),
    );
    let width = surface.width.min(i32::MAX as u32) as i32;
    let height = surface.height.min(24) as i32;
    let blank = vec![b' '; ((width.max(0) / 8).min(4096)) as usize];
    let mut result = Ok(());
    if !blank.is_empty() {
        if let Err(error) =
            gdi_draw_text(io, crt, hdc, &blank, (0, 0, width, height), 0, 0x20 | 0x100)
        {
            result = Err(error);
        }
    }
    if result.is_ok() {
        if let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() {
            dc.bk_mode = 1;
            crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
        }
        let mut x = 8i32;
        for item in &menu.items {
            if item.text.is_empty() || item.submenu.is_none() {
                continue;
            }
            let item_width = gdi_measure_text(item.text.as_bytes(), 8).saturating_add(20);
            let left = x;
            let right = left.saturating_add(item_width);
            if let Err(error) = gdi_draw_text(
                io,
                crt,
                hdc,
                item.text.as_bytes(),
                (left, 0, right, height),
                0,
                0x20 | 0x04,
            )
            .map(|_| ())
            {
                result = Err(error);
                break;
            }
            x = right;
        }
    }
    crt.gdi_objects.remove(&hdc);
    result?;
    if menu_trace_enabled() {
        eprintln!(
            "MENU_DRAW hwnd={hwnd:#010x} menu={menu_handle:#010x} captions={} width={width} height={height}",
            menu.items.iter().filter(|item| item.submenu.is_some()).count()
        );
    }
    Ok(true)
}

fn draw_menu_bar_surface(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    hwnd: u32,
) -> Result<bool, DispatchError> {
    let menu_handle = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
    let Some(menu) = crt.menus.get(&menu_handle).cloned() else {
        return Ok(menu_handle == 0);
    };
    let Some(surface) = crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned() else {
        return Ok(true);
    };
    if surface.width == 0 || surface.height == 0 || surface.pixels == 0 {
        return Ok(true);
    }
    let scale=legacy_menu_scale(crt,surface.width,surface.height);
    if scale==100 {return draw_menu_bar_surface_original(io,crt,hwnd);}
    let px=|v|legacy_menu_px(v,scale);
    let width=surface.width as i32;
    let height=(surface.height as i32).min(px(24));
    let palette=crt.ddraw.palettes.get(&surface.palette).cloned();
    let region=GdiTextRegion::read(io,surface,palette,(0,0,width,height))?;
    let mut pixels=region.original.clone();
    // Paint only the menu bar, never the rest of the frame. The shared
    // overlay uses these exact same cell advances and scaled bar height.
    let mut fill=|l:i32,t:i32,r:i32,b:i32,shade:u8| {
        for y in t.max(0)..b.min(height) {
            for x in l.max(0)..r.min(width) {
                let at=(y as usize*width as usize+x as usize)*4;
                pixels[at..at+4].copy_from_slice(&[shade,shade,shade,255]);
            }
        }
    };
    fill(0,0,width,height,192);
    let mut x=px(8);
    for item in &menu.items {
        let (bytes,prefixes)=legacy_menu_label(&item.text);
        let shade=if item.flags&3!=0 {120} else {0};
        if item.flags&0x800==0 {
            for (index,byte) in bytes.iter().copied().enumerate() {
                let cell=x.saturating_add(px(8)).saturating_add(px((index as i32).saturating_mul(8)));
                for (row,bits) in gdi_glyph_rows(byte).into_iter().enumerate() {
                    for col in 0..5 {
                        if bits&(1<<(4-col))!=0 {
                            fill(cell.saturating_add(px(col)),px(5+row as i32),cell.saturating_add(px(col+1)),px(6+row as i32),shade);
                        }
                    }
                }
                if prefixes.binary_search(&index).is_ok() {
                    fill(cell,px(13),cell.saturating_add(px(5)),px(14),shade);
                }
            }
        }
        x=x.saturating_add(legacy_menu_label_width(&item.text,scale)).saturating_add(px(20));
        if x>=width {break;}
    }
    region.write(io,&pixels)?;
    if menu_trace_enabled() {
        eprintln!("MENU_DRAW hwnd={hwnd:#010x} menu={menu_handle:#010x} width={width} height={height} scale={scale}");
    }
    Ok(true)
}

/// Rasterize monochrome host glyphs into the existing BGRA staging surface.
fn gdi_line_can_reach_clip(y:i32,clip_bottom:i32,upper_overhang:i32)->bool{
    y.saturating_sub(upper_overhang)<clip_bottom
}

fn gdi_raster_system_line(pixels: &mut [u8], width: usize, clip: (i32,i32,i32,i32),
    x: i32, y: i32, bytes: &[u8], font: &crate::system_font::Font,
    color: [u8;4], background: Option<[u8;4]>) {
    let (left, top, right, bottom) = clip;
    let mut put = |px: i32, py: i32, c: [u8;4]| {
        if px >= left && px < right && py >= top && py < bottom && px >= 0 && py >= 0 {
            let at = (py as usize).checked_mul(width).and_then(|v| v.checked_add(px as usize))
                .and_then(|v| v.checked_mul(4));
            if let Some(at) = at {
                if let Some(dst) = pixels.get_mut(at..at.saturating_add(4)) { dst.copy_from_slice(&c); }
            }
        }
    };
    if let Some(bg) = background {
        let end = x.saturating_add(font.measure(bytes));
        for py in y.max(top)..y.saturating_add(font.metrics.height).min(bottom) {
            for px in x.max(left)..end.min(right) { put(px,py,bg); }
        }
    }
    let baseline = y.saturating_add(font.metrics.ascent);
    let mut pen = x;
    for &byte in bytes {
        if let Some(g) = font.glyph(byte) {
            let gx = pen.saturating_add(g.left);
            let gy = baseline.saturating_sub(g.top);
            for row in 0..g.rows {
                for col in 0..g.width {
                    if g.pixels[row*g.width+col] != 0 {
                        put(gx.saturating_add(col as i32),gy.saturating_add(row as i32),color);
                    }
                }
            }
        }
        pen = pen.saturating_add(font.advance(byte));
        if pen > right.saturating_add(256) { break; }
    }
}

// Layout is independent of the destination pixels: CALCRECT and the shadow
// and foreground passes all consume exactly the same byte advances.
#[derive(Debug, PartialEq, Eq)]
struct GdiTextLine {
    bytes: Vec<u8>,
    width: i32,
    prefixes: Vec<usize>,
}
