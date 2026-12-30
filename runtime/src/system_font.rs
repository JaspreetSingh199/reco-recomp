//! Optional local Fontconfig/FreeType backend for GDI rasterization.
//! No guest pointers cross the C ABI; resolved faces are converted to owned glyphs.
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    pub family: String,
    pub height: i32,
    pub width: i32,
    pub weight: i32,
    pub italic: bool,
    pub charset: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Metrics {
    pub height: i32,
    pub ascent: i32,
    pub descent: i32,
    pub external_leading: i32,
    pub internal_leading: i32,
    pub average: i32,
    pub max_advance: i32,
}

#[derive(Debug)]
pub(crate) struct Glyph {
    pub advance: i32,
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub rows: usize,
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct Font {
    pub metrics: Metrics,
    pub resolved: String,
    glyphs: Vec<Option<Glyph>>,
}
impl Font {
    pub fn glyph(&self, byte: u8) -> Option<&Glyph> {
        self.glyphs[byte as usize].as_ref().or(self.glyphs[b'?' as usize].as_ref())
    }
    // The cell ascent is not a hard ink boundary (e.g. tall accents).
    // This upper bound lets the rasterizer stop after its last visible line
    // without dropping glyphs whose cells start below the clipped target.
    pub fn upper_overhang(&self) -> i32 {
        self.glyphs.iter().flatten().map(|g|g.top.saturating_sub(self.metrics.ascent))
            .max().unwrap_or(0).max(0)
    }
    #[cfg(test)]
    pub(crate) fn test_overhang_font() -> Self {
        let mut glyphs:Vec<Option<Glyph>>=(0..256).map(|_|None).collect();
        glyphs[b'A' as usize]=Some(Glyph{advance:2,left:0,top:5,width:1,rows:6,pixels:vec![255;6]});
        Self{metrics:Metrics{height:4,ascent:3,descent:1,external_leading:0,
            internal_leading:0,average:2,max_advance:2},resolved:"synthetic".into(),glyphs}
    }
    pub fn missing(&self, bytes: &[u8]) -> usize {
        bytes.iter().filter(|&&b| self.glyphs[b as usize].is_none()).count()
    }
    pub fn advance(&self, byte: u8) -> i32 {
        self.glyph(byte).map_or(self.metrics.average, |g| g.advance)
    }
    pub fn measure(&self, bytes: &[u8]) -> i32 {
        bytes.iter().fold(0i32, |sum, &byte| sum.saturating_add(self.advance(byte)))
    }
}

// Win32 ANSI (western CP1252). Other requested charsets use the prior backend.
fn ansi_codepoint(byte: u8) -> u32 {
    const EXT: [u16; 32] = [
        0x20ac,0x0081,0x201a,0x0192,0x201e,0x2026,0x2020,0x2021,
        0x02c6,0x2030,0x0160,0x2039,0x0152,0x008d,0x017d,0x008f,
        0x0090,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,
        0x02dc,0x2122,0x0161,0x203a,0x0153,0x009d,0x017e,0x0178,
    ];
    match byte { 0x80..=0x9f => u32::from(EXT[(byte-0x80) as usize]), _ => u32::from(byte) }
}

#[cfg(feature = "system-fonts")]
mod backend {
    use super::*;
    use std::ffi::{c_char, c_void, CStr, CString};
    extern "C" {
        fn recoil_font_open(family: *const c_char, height: i32, width: i32,
            weight: i32, italic: i32, metrics: *mut i32,
            resolved: *mut c_char, resolved_size: usize) -> *mut c_void;
        fn recoil_font_close(font: *mut c_void);
        fn recoil_font_glyph(font: *mut c_void, codepoint: u32, metrics: *mut i32,
            pixels: *mut u8, capacity: usize) -> i32;
    }
    struct Face(*mut c_void);
    impl Drop for Face {
        fn drop(&mut self) { unsafe { recoil_font_close(self.0) } }
    }
    pub(super) fn load(request: &Request) -> Option<Font> {
        if !matches!(request.charset, 0 | 1) || request.height == 0
            || request.height.unsigned_abs() > 128 || request.width.unsigned_abs() > 128 {
            return None;
        }
        let family = CString::new(request.family.as_str()).ok()?;
        let mut m = [0i32; 7];
        let mut resolved = [0 as c_char; 256];
        let ptr = unsafe { recoil_font_open(family.as_ptr(), request.height,
            request.width.abs(), request.weight, i32::from(request.italic), m.as_mut_ptr(),
            resolved.as_mut_ptr(), resolved.len()) };
        if ptr.is_null() { return None; }
        let face = Face(ptr);
        let resolved = unsafe { CStr::from_ptr(resolved.as_ptr()) }.to_string_lossy().into_owned();
        let metrics = Metrics { height:m[0], ascent:m[1], descent:m[2],
            external_leading:m[3], average:m[4], max_advance:m[5], internal_leading:m[6] };
        let mut scratch = vec![0u8; 256*256];
        let mut glyphs = Vec::with_capacity(256);
        let mut stored = 0usize;
        for byte in 0u16..256 {
            if byte < 32 || byte == 127 {
                glyphs.push(None);
                continue;
            }
            let mut m = [0i32;5];
            let ok = unsafe { recoil_font_glyph(face.0, ansi_codepoint(byte as u8),
                m.as_mut_ptr(), scratch.as_mut_ptr(), scratch.len()) };
            let len = usize::try_from(m[3]).ok().and_then(|w|
                usize::try_from(m[4]).ok().and_then(|h| w.checked_mul(h)));
            let Some(len) = len.filter(|&n| n <= scratch.len()) else { glyphs.push(None); continue; };
            if ok == 0 { glyphs.push(None); continue; }
            stored = stored.checked_add(len)?;
            if stored > 4*1024*1024 { return None; }
            glyphs.push(Some(Glyph { advance:m[0], left:m[1], top:m[2],
                width:m[3] as usize, rows:m[4] as usize, pixels:scratch[..len].to_vec() }));
        }
        // Reject unusable faces rather than filling the HUD with missing-character boxes.
        if glyphs[b'A' as usize].is_none() || glyphs[b' ' as usize].is_none()
            || glyphs[b'?' as usize].is_none() { return None; }
        Some(Font { metrics, resolved, glyphs })
    }
}
#[cfg(not(feature = "system-fonts"))]
mod backend {
    use super::*;
    pub(super) fn load(_: &Request) -> Option<Font> { None }
}

// Store successful and failed resolutions. Size and complete LOGFONT selection
// are part of the key, never guest handles. No dangling host FreeType objects.
thread_local! {
    static CACHE: RefCell<VecDeque<(Request, Option<Arc<Font>>)>> = RefCell::new(VecDeque::new());
}
pub(crate) fn cached(request: &Request) -> Option<Arc<Font>> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(index) = cache.iter().position(|(key, _)| key == request) {
            let entry = cache.remove(index).unwrap();
            let result = entry.1.clone();
            cache.push_back(entry);
            return result;
        }
        let result = backend::load(request).map(Arc::new);
        use std::sync::atomic::{AtomicUsize, Ordering};
        static LOGS: AtomicUsize = AtomicUsize::new(0);
        if std::env::var_os("RECOIL_HUD_TRACE").is_some() && LOGS.fetch_add(1,Ordering::Relaxed)<128 {
            eprintln!("HUD_FONT_RESOLVE request={request:?} result={:?} metrics={:?}",
                result.as_ref().map(|f| &f.resolved), result.as_ref().map(|f| f.metrics));
        }
        if cache.len() >= 16 { cache.pop_front(); }
        cache.push_back((request.clone(), result.clone()));
        result
    })
}
pub(crate) fn selected(request: &Request) -> Option<Arc<Font>> {
    if std::env::var_os("RECOIL_SYSTEM_FONTS").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return None;
    }
    if request.family.eq_ignore_ascii_case("eurostile") {
        if let Ok(family) = std::env::var("RECOIL_EUROSTILE_FAMILY") {
            if !family.trim().is_empty() {
                return cached(&Request { family, ..request.clone() });
            }
        }
    }
    cached(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_font_ansi_mapping() {
        assert_eq!(ansi_codepoint(b'A'), 65);
        assert_eq!(ansi_codepoint(0x80), 0x20ac);
        assert_eq!(ansi_codepoint(0xe9), 0xe9);
    }
    #[cfg(feature = "system-fonts")]
    #[test]
    fn system_font_raster_and_cache() {
        let req = Request { family:"Arial".into(), height:-10, width:6,
            weight:500, italic:false, charset:0 };
        // Run on a host with a usable local sans-serif font installed.
        let f = cached(&req).expect("Fontconfig must resolve a usable local font");
        assert!(Arc::ptr_eq(&f, &cached(&req).unwrap()));
        let h=f.glyph(b'H').unwrap();
        let o=f.glyph(b'O').unwrap();
        assert!(h.advance > 0 && o.advance > 0);
        assert!(o.pixels.contains(&0) && o.pixels.contains(&255));
        assert!(f.glyph(b' ').unwrap().pixels.iter().all(|&p|p==0));
        assert_eq!(f.measure(b"HO"),h.advance+o.advance);
        assert_eq!(f.metrics.height,f.metrics.ascent+f.metrics.descent);
        assert!(f.metrics.ascent>0);
        assert!(cached(&Request{charset:2,..req.clone()}).is_none());
        assert!(!Arc::ptr_eq(&f,&cached(&Request{height:-13,..req}).unwrap()));
    }
}
