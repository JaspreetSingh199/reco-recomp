use crate::dispatch::{self, CrtState, MenuItem};
use crate::frontend::{self, Binding, Effect, Frontend};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::{c_char, c_int, c_void, CStr},
    time::{Duration, Instant},
};

extern "C" {
    fn recoil_window_open(fullscreen: c_int) -> c_int;
    fn recoil_window_close();
    fn recoil_window_present(pixels: *const c_void, width: c_int, height: c_int) -> c_int;
    fn recoil_window_error() -> *const c_char;
    fn recoil_window_capture(capture: c_int);
    fn recoil_window_fullscreen() -> c_int;
    fn recoil_window_apply_display(fullscreen: c_int, width: c_int, height: c_int) -> c_int;
    fn recoil_window_poll(event: *mut c_int) -> c_int;
    fn recoil_window_logical_coords(x: *mut c_int, y: *mut c_int, width:c_int,height:c_int) -> c_int;
    #[cfg(test)]
    fn recoil_window_map_coords(x: *mut c_int, y: *mut c_int, ww:c_int,wh:c_int,sw:c_int,sh:c_int,fw:c_int,fh:c_int) -> c_int;
}

fn window_error(action: &str) -> String {
    // SDL owns the NUL-terminated error string until the next SDL call.
    let error = unsafe { CStr::from_ptr(recoil_window_error()) }.to_string_lossy();
    format!("{action}: {error}")
}

#[derive(Debug)]
pub struct Input {
    pub keys: [u8; 256],
    key_events: VecDeque<(u8, u8, u32, u32)>,
    sequence: u32,
    motion: [i32; 3],
    buttons: u8,
    button_events: VecDeque<u8>,
    pub timers: BTreeMap<(u32, u32), (Instant, Duration)>,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            keys: [0; 256],
            key_events: VecDeque::new(),
            sequence: 0,
            motion: [0; 3],
            buttons: 0,
            button_events: VecDeque::new(),
            timers: BTreeMap::new(),
        }
    }
}

impl Input {
    fn key(&mut self, code: u8, down: bool, time: u32) {
        let value = if down { 0x80 } else { 0 };
        if self.keys[usize::from(code)] == value {
            return;
        }
        self.keys[usize::from(code)] = value;
        self.queue_key(code,value,time);
    }

    fn queue_key(&mut self, code:u8, value:u8, time:u32) {
        self.sequence = self.sequence.wrapping_add(1);
        if self.key_events.len() == 256 {
            self.key_events.pop_front();
        }
        self.key_events
            .push_back((code, value, time, self.sequence));
        if std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static EVENTS: AtomicUsize = AtomicUsize::new(0);
            if EVENTS.fetch_add(1, Ordering::Relaxed) < 1024 {
                eprintln!("INPUT_KEY code={code:#x} value={value:#x} time={time} seq={} queued={}", self.sequence, self.key_events.len());
            }
        }
    }

    pub fn keyboard_data(&mut self, size: usize, count: usize, peek: bool) -> Vec<u8> {
        let count = count.min(self.key_events.len());
        let mut bytes = Vec::with_capacity(count * size);
        for &(code, value, time, sequence) in self.key_events.iter().take(count) {
            for field in [u32::from(code), u32::from(value), time, sequence] {
                bytes.extend_from_slice(&field.to_le_bytes());
            }
            if size == 20 {
                bytes.extend_from_slice(&0u32.to_le_bytes());
            }
        }
        if !peek {
            self.key_events.drain(..count);
        }
        bytes
    }

    fn button(&mut self, index: u8, down: bool) {
        let bit = 1 << index;
        self.buttons = (self.buttons & !bit) | if down { bit } else { 0 };
        if self.button_events.len() == 32 {
            self.button_events.pop_front();
        }
        self.button_events.push_back(self.buttons);
    }

    pub fn mouse_state(&mut self, output: &mut [u8]) {
        for (bytes, value) in output[..12].chunks_exact_mut(4).zip(self.motion) {
            bytes.copy_from_slice(&value.to_le_bytes());
        }
        self.motion = [0; 3];
        let buttons = self.button_events.pop_front().unwrap_or(self.buttons);
        for (index, value) in output[12..].iter_mut().enumerate() {
            *value = if buttons & (1 << index) != 0 { 0x80 } else { 0 };
        }
    }

    fn release(&mut self, time: u32) {
        // Never replay pre-focus-loss presses on the next Acquire/poll.
        // Preserve a release for keys with queued transitions as well as
        // held keys: the guest may already have consumed an earlier press.
        let mut dirty = [false;256];
        for &(code,_,_,_) in &self.key_events { dirty[usize::from(code)] = true; }
        self.key_events.clear();
        for code in 0..=255u8 {
            let index=usize::from(code);
            if self.keys[index]!=0 || dirty[index] {
                self.keys[index]=0;
                self.queue_key(code,0,time);
            }
        }
        self.motion = [0; 3];
        self.buttons = 0;
        self.button_events.clear();
    }
}

// SDL USB scancodes to DirectInput's PC set-1 offsets and Win32 virtual keys.
fn key_codes(scan: i32) -> Option<(u8, u32)> {
    const LETTERS: [u8; 26] = [
        0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18,
        0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c,
    ];
    Some(match scan {
        4..=29 => (
            LETTERS[(scan - 4) as usize],
            b'A' as u32 + (scan - 4) as u32,
        ),
        30..=39 => ((scan - 28) as u8, b'0' as u32 + ((scan - 29) % 10) as u32),
        40 => (0x1c, 0x0d),
        41 => (1, 0x1b),
        42 => (0x0e, 8),
        43 => (0x0f, 9),
        44 => (0x39, 0x20),
        45 => (0x0c, 0xbd),
        46 => (0x0d, 0xbb),
        47 => (0x1a, 0xdb),
        48 => (0x1b, 0xdd),
        49 => (0x2b, 0xdc),
        51 => (0x27, 0xba),
        52 => (0x28, 0xde),
        53 => (0x29, 0xc0),
        54 => (0x33, 0xbc),
        55 => (0x34, 0xbe),
        56 => (0x35, 0xbf),
        57 => (0x3a, 0x14),
        58..=67 => ((scan + 1) as u8, 0x70 + (scan - 58) as u32),
        68 => (0x57, 0x7a),
        69 => (0x58, 0x7b),
        73 => (0xd2, 0x2d),
        74 => (0xc7, 0x24),
        75 => (0xc9, 0x21),
        76 => (0xd3, 0x2e),
        77 => (0xcf, 0x23),
        78 => (0xd1, 0x22),
        79 => (0xcd, 0x27),
        80 => (0xcb, 0x25),
        81 => (0xd0, 0x28),
        82 => (0xc8, 0x26),
        83 => (0x45, 0x90),
        84 => (0xb5, 0x6f),
        85 => (0x37, 0x6a),
        86 => (0x4a, 0x6d),
        87 => (0x4e, 0x6b),
        88 => (0x9c, 0x0d),
        89..=98 => (
            [0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49, 0x52][(scan - 89) as usize],
            0x60 + ((scan - 88) % 10) as u32,
        ),
        99 => (0x53, 0x6e),
        224 => (0x1d, 0x11),
        225 => (0x2a, 0x10),
        226 => (0x38, 0x12),
        228 => (0x9d, 0x11),
        229 => (0x36, 0x10),
        230 => (0xb8, 0x12),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn contains(self, x: i32, y: i32) -> bool {
        (self.x..self.x.saturating_add(self.w)).contains(&x) && (self.y..self.y.saturating_add(self.h)).contains(&y)
    }
}

struct MenuRow<'a> {
    item: &'a MenuItem,
    rect: Rect,
    depth: usize,
}

// Outside the presented image is outside the guest client as well. Publish
// that state even when no click is delivered, so polling GetCursorPos cannot
// report the last in-canvas control after moving into a letterbox bar.
fn publish_mapped_pointer(crt:&mut CrtState,hwnd:u32,x:i32,y:i32,valid:bool)->(i32,i32){
    let point=if valid{(x,y)}else{(-1,-1)};
    dispatch::update_live_client_cursor(crt,hwnd,point);
    point
}

fn menu_rows<'a>(crt: &'a CrtState, menu: u32, opened: &[u32], width: i32,height:i32) -> Vec<MenuRow<'a>> {
    if width<=0 || height<=0 {return Vec::new();}
    let scale=dispatch::legacy_menu_scale(crt,width as u32,height as u32);
    let px=|v|dispatch::legacy_menu_px(v,scale);
    let mut output = Vec::new();
    let mut parent:Option<Rect>=None;
    let bar=px(24);
    for (depth, handle) in std::iter::once(menu).chain(opened.iter().copied()).enumerate() {
        let Some(items) = crt.menus.get(&handle).map(|menu| &menu.items) else {break;};
        let top = depth == 0;
        let popup_width=items.iter().map(|item|dispatch::legacy_menu_label_width(&item.text,scale).saturating_add(px(28)))
            .max().unwrap_or(0).max(px(100)).min(width);
        let row_height=|item:&MenuItem|if top {bar} else if item.flags&0x800!=0 {px(8)} else {px(20)};
        let popup_height=items.iter().fold(0i32,|sum,item|sum.saturating_add(row_height(item)));
        let (mut x,mut y)=if let Some(p)=parent {
            let left=if depth==1 {p.x} else if p.x.saturating_add(p.w).saturating_add(popup_width)<=width {
                p.x.saturating_add(p.w)
            }else{p.x.saturating_sub(popup_width)};
            let top_y=if depth==1 {bar} else {p.y};
            (left.clamp(0,(width-popup_width).max(0)),top_y.min((height-popup_height).max(bar)).max(bar))
        }else{(px(8),0)};
        let mut next=None;
        for item in items {
            let w=if top {dispatch::legacy_menu_label_width(&item.text,scale).saturating_add(px(20))} else {popup_width};
            let rect=Rect{x,y,w,h:row_height(item)};
            // An open path can become stale when the guest disables or
            // removes a menu item. Never render or activate its descendants.
            if item.flags&0x803==0 && opened.get(depth).is_some_and(|selected| item.submenu==Some(*selected)) {next=Some(rect);}
            output.push(MenuRow{item,rect,depth});
            if top {x=x.saturating_add(w);}else{y=y.saturating_add(rect.h);}
        }
        let Some(next)=next else {break;};
        parent=Some(next);
    }
    output
}

// Selecting a sibling must replace the submenu path at that depth, not
// append an unrelated popup to the previous branch.
fn select_menu_path(opened:&mut Vec<u32>,depth:usize,submenu:u32) {
    if opened.get(depth)==Some(&submenu) {opened.truncate(depth);}
    else {opened.truncate(depth);opened.push(submenu);}
}

// WM_TIMER is coalesced, not a queue of elapsed ticks. Maintain the
// original interval phase when the message pump runs late, without a burst
// of stale messages or cumulative drift from scheduling jitter.
fn next_timer_deadline(due: Instant, interval: Duration, now: Instant) -> Instant {
    if interval.is_zero() || due > now { return due; }
    let remainder=now.duration_since(due).as_nanos()%interval.as_nanos();
    let remainder=Duration::new((remainder/1_000_000_000) as u64,(remainder%1_000_000_000) as u32);
    now+(interval-remainder)
}

// Independent deadlines for host refresh and guest frame completion.
struct FramePacer {
    period: Option<Duration>,
    next: Option<Instant>,
}
fn parse_fps(value: &str) -> Result<u32, String> {
    value.parse::<u32>().ok().filter(|&fps| fps <= 1000)
        .ok_or_else(|| "RECOIL_FPS must be an integer from 0 to 1000 (0 = uncapped)".into())
}
impl FramePacer {
    fn new(fps: u32) -> Self {
        let period = (fps != 0).then(|| Duration::from_nanos(1_000_000_000u64.div_ceil(u64::from(fps))));
        Self { period, next: None }
    }
    fn reserve(&mut self, now: Instant) -> Option<Instant> {
        let period = self.period?;
        let slot = self.next.map_or(now, |next| next.max(now));
        // Restart from now after a long stall; no catch-up bursts.
        self.next = Some(slot + period);
        (slot > now).then_some(slot)
    }
    fn due(&mut self, now: Instant) -> bool {
        if self.next.is_some_and(|deadline| now < deadline) {
            return false;
        }
        self.reserve(now);
        true
    }
}
// Only the actual, enabled leaf in the attached guest menu may authorize a
// command. The names/IDs come from the documented MYMENU/AFX message map.
fn frontend_command(crt: &CrtState, root:u32, id:u32, name:&str)->bool {
    let mut pending=vec![root];
    let mut seen=std::collections::BTreeSet::new();
    while let Some(handle)=pending.pop() {
        if seen.len()>=64 {return false;}
        if !seen.insert(handle) {continue;}
        if let Some(menu)=crt.menus.get(&handle) {
            for item in &menu.items {
                if item.flags & 0x803 != 0 {continue;}
                if let Some(child)=item.submenu {
                    pending.push(child);
                } else if item.id==id && item.text.replace('&',"").trim().eq_ignore_ascii_case(name) {
                    return true;
                }
            }
        }
    }
    false
}

fn frontend_binding(crt:&CrtState, hwnd:u32, root:u32)->Option<Binding> {
    if hwnd==0 || root==0 || crt.window_menu.get(&hwnd).copied()!=Some(root)
        || !crt.window_proc.contains_key(&hwnd)
        || !crt.window_visible.get(&hwnd).copied().unwrap_or(false)
        || !crt.window_enabled.get(&hwnd).copied().unwrap_or(true) {return None;}
    let start=frontend_command(crt,root,frontend::START,"Start");
    let exit=frontend_command(crt,root,frontend::EXIT,"Exit");
    // Do not take over an unrelated dialog or a menu lacking the verified Start.
    start.then_some(Binding{hwnd,root,start,exit})
}

pub struct Window {
    refresh: FramePacer,
    last_primary_present: Option<(u32,u64,Instant)>,
    guest_frames: FramePacer,
    frontend_refresh: FramePacer,
    frontend: Option<Frontend>,
    frontend_drawn: bool,
    new_game: Option<(frontend::NewGame, Instant)>,
    load_game: Option<(frontend::LoadGame, Instant)>,
    loading_until: Option<Instant>,
    loading_copy_baseline: Option<u64>,
    auto_grab: bool,
    focused: bool,
    captured: bool,
    grabbed: bool,
    opened: Vec<u32>,
    menu: u32,
    pointer: (i32, i32),
    modal_active:bool,
    modal_pressed:Option<u32>,
    modal_combo:Option<u32>,
    width: u32,
    height: u32,
}

impl Window {
    pub fn open(fullscreen: bool) -> Result<Self, String> {
        let fps = match std::env::var("RECOIL_FPS") {
            Ok(value) => parse_fps(&value)?,
            Err(std::env::VarError::NotPresent) => 60,
            Err(_) => return Err("RECOIL_FPS is not valid UTF-8".into()),
        };
        if unsafe { recoil_window_open(fullscreen.into()) } < 0 {
            let error = window_error("Could not open Recoil's SDL2 window");
            unsafe { recoil_window_close() };
            return Err(error);
        }
        let settings=frontend::Settings::from_environment(fps,fullscreen);
        Ok(Self {
            refresh: FramePacer::new(fps),
            last_primary_present: None,
            guest_frames: FramePacer::new(fps),
            frontend_refresh: FramePacer::new(60),
            frontend: std::env::var_os("RECOIL_FRONTEND").map(|_| Frontend::with_settings(settings)),
            frontend_drawn: false,
            new_game: None,
            load_game: None,
            loading_until: None,
            loading_copy_baseline: None,
            auto_grab:settings.auto_grab,
            focused: true,
            captured: false,
            grabbed: false,
            opened: vec![],
            menu: 0,
            pointer: (0, 0),
            modal_active:false,
            modal_pressed:None,
            modal_combo:None,
            width: 640,
            height: 480,
        })
    }

    // Native modal dialogs share the existing SDL window, but own its input
    // until EndDialog. Only standard static labels and push buttons are
    // admitted by dispatch; no synthetic confirmation is generated.
    pub(crate) fn modal_step(&mut self,crt:&mut CrtState)->Result<Option<(u32,u32,u32)>,String>{
        let hwnd=crt.modal_dialog.as_ref().ok_or("missing modal dialog")?.hwnd;
        if !self.modal_active{
            self.modal_active=true;self.modal_pressed=None;self.modal_combo=None;
            self.capture(false);self.grabbed=false;self.opened.clear();
            if let Some(live)=crt.live.as_mut(){live.release(crt.time_origin.elapsed().as_millis() as u32);}
        }
        let (x0,y0,x1,y1)=crt.window_rect.get(&hwnd).copied().ok_or("modal geometry missing")?;
        let w=x1.checked_sub(x0).filter(|v|(1..=1024).contains(v)).ok_or("invalid modal width")?;
        let h=y1.checked_sub(y0).filter(|v|(1..=1024).contains(v)).ok_or("invalid modal height")?;
        const W:i32=640;const H:i32=480;
        let scale=if w<=300&&h<=215{2}else{1};
        let origin=((W-w*scale)/2,(H-h*scale)/2+12);
        let panel=Rect{x:origin.0,y:origin.1,w:w*scale,h:h*scale};
        let project=|(l,t,r,b):(i32,i32,i32,i32)|->Option<Rect>{
            // Bound host layout arithmetic even for malformed guest geometry.
            if [l,t,r,b].iter().any(|v|!(-32768..=32768).contains(v)){return None;}
            Some(Rect{x:origin.0+l*scale,y:origin.1+t*scale,w:(r-l)*scale,h:(b-t)*scale})
        };
        let mut controls=Vec::new();
        for &child in crt.window_parent.keys(){
            let Some((bounds,clip,enabled))=dispatch::modal_descendant_geometry(crt,hwnd,child) else{continue;};
            let (Some(mut rect),Some(mut clip))=(project(bounds),project(clip)) else{continue;};
            let class=crt.window_class.get(&child).map(String::as_str).unwrap_or("");
            let style=crt.window_style.get(&child).copied().unwrap_or(0);
            // Unknown styles remain noninteractive rather than masquerade
            // as push buttons. A modeless page still composites its canvas.
            let kind=match class{
                "button"=>match style&0xf{0|1=>1,3=>2,7=>3,4=>6,9=>7,_=>0},
                "combobox" if style&3==2&&style&0x100==0=>4,
                "edit" if style&0x2000!=0&&style&4==0=>5,
                _=>0,
            };
            if kind==4{
                rect.h=rect.h.min(18*scale);
                clip.h=clip.h.min(rect.y+rect.h-clip.y);
                if clip.h<=0{continue;}
            }
            let id=crt.window_id.get(&child).copied().unwrap_or(0);
            let mut depth=0usize;
            let mut parent=child;
            while parent!=hwnd{parent=crt.window_parent[&parent];depth+=1;}
            controls.push((child,id,rect,kind,enabled,clip,depth));
        }
        // Parents first, group outlines behind sibling controls.
        controls.sort_by_key(|c|(c.6,c.3!=3,c.0));
        let mut pixels=vec![0u8;(W*H*4) as usize];
        fn fill_clipped(pixels:&mut [u8],rect:&Rect,shade:u8,clip:Rect){
            for y in rect.y.max(0).max(clip.y)..rect.y.saturating_add(rect.h).min(480).min(clip.y.saturating_add(clip.h)){
                for x in rect.x.max(0).max(clip.x)..rect.x.saturating_add(rect.w).min(640).min(clip.x.saturating_add(clip.w)){
                    let p=((y*640+x)*4) as usize;pixels[p..p+4].copy_from_slice(&[shade,shade,shade,255]);
                }
            }
        }
        fn label_clipped(pixels:&mut [u8],rect:&Rect,text:&str,align:u32,shade:u8,scale:i32,clip:Rect){
            let max=(rect.w/(6*scale)).max(0) as usize;
            let bytes:Vec<u8>=text.bytes().take(max).collect();
            let width=bytes.len() as i32*6*scale;
            let start=rect.x+match align{1=>(rect.w-width)/2,2=>rect.w-width,_=>0};
            let top=rect.y+((rect.h-7*scale)/2).max(0);
            for (i,byte) in bytes.into_iter().enumerate(){
                for (y,row) in dispatch::gdi_glyph_rows(byte).into_iter().enumerate(){
                    for x in 0..5{
                        if row&(1<<(4-x))!=0{fill_clipped(pixels,&Rect{x:start+(i as i32*6+x)*scale,y:top+y as i32*scale,w:scale,h:scale},shade,clip);}
                    }
                }
            }
        }
        let viewport=Rect{x:0,y:0,w:W,h:H};
        let fill=|pixels:&mut [u8],rect:&Rect,shade|fill_clipped(pixels,rect,shade,viewport);
        let label=|pixels:&mut [u8],rect:&Rect,text:&str,align,shade,scale|label_clipped(pixels,rect,text,align,shade,scale,viewport);
        fill(&mut pixels,&panel,205);
        let panel_clip=(panel.x,panel.y,panel.x.saturating_add(panel.w),panel.y.saturating_add(panel.h));
        dispatch::composite_modal_canvas(crt,hwnd,&mut pixels,(W,H),origin,scale,panel_clip);
        let title=Rect{x:panel.x,y:panel.y-20,w:panel.w,h:20};
        fill(&mut pixels,&title,65);
        if let Some(text)=crt.window_text.get(&hwnd){label(&mut pixels,&title,text,1,255,1);}
        // Draw parents before descendants and clip all pixels to the
        // ancestor client intersection, including built-in labels.
        for &(child,_,rect,kind,enabled,clip,_) in &controls{
            let fill=|pixels:&mut [u8],rect:&Rect,shade|fill_clipped(pixels,rect,shade,clip);
            let label=|pixels:&mut [u8],rect:&Rect,text:&str,align,shade,scale|label_clipped(pixels,rect,text,align,shade,scale,clip);
            if kind==3{
                fill(&mut pixels,&rect,120);
                fill(&mut pixels,&Rect{x:rect.x+1,y:rect.y+1,w:rect.w-2,h:rect.h-2},205);
                if let Some(text)=crt.window_text.get(&child){label(&mut pixels,&Rect{x:rect.x+4,y:rect.y-5*scale,w:rect.w-8,h:10*scale},text,0,0,scale);}
                dispatch::composite_modal_canvas(crt,child,&mut pixels,(W,H),(rect.x,rect.y),scale,
                    (clip.x,clip.y,clip.x.saturating_add(clip.w),clip.y.saturating_add(clip.h)));
                continue;
            }
            let style=crt.window_style.get(&child).copied().unwrap_or(0);
            let mut text_rect=rect;
            if matches!(kind,1|4|5){
                fill(&mut pixels,&rect,if crt.focused_window==child{40}else{100});
                fill(&mut pixels,&Rect{x:rect.x+1,y:rect.y+1,w:rect.w-2,h:rect.h-2},if !enabled{205}else if self.modal_pressed==Some(child){190}else{245});
                if kind!=1{text_rect.x+=3;text_rect.w-=6;}
                if kind==4{
                    let arrow=Rect{x:rect.x+rect.w-14*scale,y:rect.y+1,w:13*scale,h:rect.h-2};
                    fill(&mut pixels,&arrow,180);label(&mut pixels,&arrow,"V",1,0,scale);
                    text_rect.w-=14*scale;
                }
            }else if matches!(kind,2|6|7){
                let size=10*scale;
                let check=Rect{x:rect.x,y:rect.y+(rect.h-size)/2,w:size,h:size};
                fill(&mut pixels,&check,80);
                fill(&mut pixels,&Rect{x:check.x+1,y:check.y+1,w:size-2,h:size-2},245);
                if crt.window_button_checks.get(&child).copied().unwrap_or(0)!=0{label(&mut pixels,&check,if matches!(kind,6|7){"O"}else{"X"},1,0,scale);}
                text_rect.x+=size+3;text_rect.w-=size+3;
            }
            if let Some(text)=crt.window_text.get(&child).filter(|_|!(crt.window_class.get(&child).is_some_and(|s|s=="static")&&style&0x1f==0xe)){
                label(&mut pixels,&text_rect,text,if kind==1{1}else if kind==0{style&0x1f}else{0},if enabled{0}else{120},scale);
            }
            dispatch::composite_modal_canvas(crt,child,&mut pixels,(W,H),(rect.x,rect.y),scale,
                (clip.x,clip.y,clip.x.saturating_add(clip.w),clip.y.saturating_add(clip.h)));
        }
        let mut dropdown=Vec::new();
        if let Some(child)=self.modal_combo{
            if let Some(c)=controls.iter().find(|c|c.0==child&&c.3==4&&c.4){
                if let Some(items)=crt.window_combo_items.get(&child){
                    let row_h=16*scale;
                    let count=items.len().min(12);
                    let selected=crt.window_combo_selection.get(&child).copied().unwrap_or(0);
                    let first=selected.saturating_sub(count.saturating_sub(1)).min(items.len().saturating_sub(count));
                    let top=(c.2.y+c.2.h).min(H-row_h*count as i32);
                    for (row,index) in (first..first+count).enumerate(){
                        let rect=Rect{x:c.2.x,y:top+row as i32*row_h,w:c.2.w,h:row_h};
                        fill(&mut pixels,&rect,if index==selected{155}else{245});
                        label(&mut pixels,&rect,&items[index],0,0,scale);
                        dropdown.push((child,c.1,index,rect));
                    }
                }
            }else{self.modal_combo=None;}
        }
        self.width=W as u32;self.height=H as u32;
        if unsafe{recoil_window_present(pixels.as_ptr().cast(),W,H)}<0{return Err(window_error("Could not present modal dialog"));}
        let mut event=[0;5];
        loop{
            let kind=unsafe{recoil_window_poll(event.as_mut_ptr())};
            let command=|child,id,notification:u32|Some((0x111,id|(notification<<16),child));
            match kind{
                0=>{crt.audio.set_window_focus(self.focused);crt.audio.pump();return Ok(None);}
                1=>{
                    crt.quit_posted=true;
                    dispatch::push_guest_message(crt,0,0x12,0,0);
                    return Ok(Some((0x10,0,0)));
                }
                2=>{self.focused=false;self.modal_pressed=None;self.modal_combo=None;},
                3=>self.focused=true,
                4 if self.focused&&event[1]!=0&&event[2]==0=>{
                    let focusable:Vec<_>=controls.iter().filter(|c|matches!(c.3,1|2|4|5|6|7)&&c.4).collect();
                    let current=focusable.iter().find(|c|c.0==crt.focused_window).copied();
                    if event[0]==43&&!focusable.is_empty(){
                        let next=focusable.iter().position(|c|c.0==crt.focused_window).map_or(0,|i|(i+1)%focusable.len());
                        crt.focused_window=focusable[next].0;self.modal_combo=None;
                        if focusable[next].3==5{
                            let h=focusable[next].0;let len=crt.window_text.get(&h).map_or(0,|s|s.len());
                            crt.window_edit_selection.insert(h,(0,len));
                        }
                    }else if event[0]==41{
                        if self.modal_combo.take().is_some(){return Ok(None);}
                        if let Some(c)=focusable.iter().find(|c|c.1==2&&c.3==1&&crt.window_parent.get(&c.0)==Some(&hwnd)){return Ok(command(c.0,c.1,0));}
                        return Ok(Some((0x10,0,0)));
                    }else if let Some(c)=current{
                        if c.3==4&&matches!(event[0],79|80|81|82){
                            let len=crt.window_combo_items.get(&c.0).map_or(0,|v|v.len());
                            if len>0{
                                let old=crt.window_combo_selection.get(&c.0).copied();
                                let next=if matches!(event[0],79|81){old.map_or(0,|i|(i+1).min(len-1))}else{old.map_or(0,|i|i.saturating_sub(1))};
                                if dispatch::modal_combo_select(crt,c.0,next){return Ok(command(c.0,c.1,1));}
                            }
                        }else if c.3==4&&matches!(event[0],40|44){
                            self.modal_combo=if self.modal_combo==Some(c.0){None}else{Some(c.0)};return Ok(None);
                        }else if c.3==2&&event[0]==44{
                            let checked=crt.window_button_checks.entry(c.0).or_default();*checked=u32::from(*checked==0);
                            return Ok(command(c.0,c.1,0));
                        }else if matches!(c.3,1|6|7)&&matches!(event[0],40|44){
                            if c.3==7{dispatch::modal_auto_radio_select(crt,c.0);}
                            return Ok(command(c.0,c.1,0));
                        }else if c.3==5&&event[0]!=40{
                            if dispatch::modal_numeric_key(crt,c.0,event[0]){return Ok(command(c.0,c.1,0x300));}
                        }else if event[0]==40{
                            if let Some(ok)=focusable.iter().find(|c|c.1==1&&c.3==1&&crt.window_parent.get(&c.0)==Some(&hwnd)){return Ok(command(ok.0,ok.1,0));}
                        }
                    }else if event[0]==40{
                        if let Some(c)=focusable.iter().find(|c|c.1==1&&c.3==1&&crt.window_parent.get(&c.0)==Some(&hwnd)){return Ok(command(c.0,c.1,0));}
                    }
                    return Ok(None);
                }
                6 if self.focused&&event[2]==1=>{
                    let(mut x,mut y)=(event[0],event[1]);
                    let valid=unsafe{recoil_window_logical_coords(&mut x,&mut y,W,H)}!=0;
                    if self.modal_combo.is_some()&&event[3]==0{
                        self.modal_combo=None;
                        if let Some(&(child,id,index,_))=dropdown.iter().find(|c|valid&&c.3.contains(x,y)){
                            if dispatch::modal_combo_select(crt,child,index){return Ok(command(child,id,1));}
                            return Ok(None);
                        }
                    }
                    let hit=controls.iter().rev().find(|c|valid&&matches!(c.3,1|2|4|5|6|7)&&c.4&&c.2.contains(x,y)&&c.5.contains(x,y));
                    if event[3]!=0{
                        self.modal_pressed=hit.map(|c|c.0);
                        if let Some(c)=hit{crt.focused_window=c.0;}
                    }else{
                        let pressed=self.modal_pressed.take();
                        if let Some(c)=hit.filter(|c|Some(c.0)==pressed){
                            match c.3{
                                1|6|7=>{if c.3==7{dispatch::modal_auto_radio_select(crt,c.0);}return Ok(command(c.0,c.1,0));}
                                2=>{let checked=crt.window_button_checks.entry(c.0).or_default();*checked=u32::from(*checked==0);return Ok(command(c.0,c.1,0));}
                                4=>{self.modal_combo=Some(c.0);return Ok(None);}
                                5=>{let len=crt.window_text.get(&c.0).map_or(0,|s|s.len());crt.window_edit_selection.insert(c.0,(0,len));return Ok(None);}
                                _=>{}
                            }
                        }
                    }
                }
                _=>{}
            }
        }
    }
    pub(crate) fn modal_finished(&mut self){
        self.modal_active=false;self.modal_pressed=None;self.modal_combo=None;
        self.last_primary_present=None;self.frontend_drawn=false;
    }
    fn capture(&mut self, enabled: bool) {
        if self.captured != enabled {
            unsafe { recoil_window_capture(enabled.into()) };
            self.captured = enabled;
        }
    }

    pub fn pump(&mut self, crt: &mut CrtState) -> Result<bool, String> {
        if self.new_game.is_some_and(|(_, deadline)| Instant::now() >= deadline) || self.load_game.is_some_and(|(_, deadline)| Instant::now() >= deadline) {
            self.finish_new_game("timeout waiting for verified manager state; original menus restored");
        }
        if self.loading_until.is_some_and(|deadline| Instant::now()>=deadline) {
            if self.frontend_visible(){self.finish_new_game("loading overlay timeout; revealing retail presentation");}
            else {self.loading_until=None;self.loading_copy_baseline=None;}
        }
        if crt.message_queue.is_empty() {
            let now = Instant::now();
            let live = crt.live.as_mut().unwrap();
            if let Some((&(hwnd, id), (due, interval))) =
                live.timers.iter_mut().filter(|(_, (due, _))| *due <= now)
                    .min_by_key(|(_, (due, _))| *due)
            {
                *due = next_timer_deadline(*due, *interval, now);
                crt.timer_message_count = crt.timer_message_count.wrapping_add(1);
                dispatch::push_guest_message(crt, hwnd, 0x0113, id, 0);
            }
        }
        let hwnd = dispatch::live_window(crt);
        let menu = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
        if menu != self.menu {
            self.menu = menu;
            self.opened.clear();
            crt.live
                .as_mut()
                .unwrap()
                .release(crt.time_origin.elapsed().as_millis() as u32);
            self.grabbed = false;
            if self.auto_grab && menu == 0 && crt.ddraw.primary != 0 {
                self.grabbed = true;
            }
        }
        if let Some(frontend)=self.frontend.as_mut() {
            let was=frontend.visible();
            frontend.observe(frontend_binding(crt,hwnd,menu));
            if was!=frontend.visible() {
                self.frontend_drawn=false;
                crt.live.as_mut().unwrap().release(crt.time_origin.elapsed().as_millis() as u32);
                eprintln!("FRONTEND visible={} hwnd={hwnd:08x} menu={menu:08x}",frontend.visible());
            }
        }
        self.capture(self.focused && self.grabbed && menu == 0 && !self.frontend_visible());
        let mut event = [0; 5];
        loop {
            let kind = unsafe { recoil_window_poll(event.as_mut_ptr()) };
            let time = crt.time_origin.elapsed().as_millis() as u32;
            match kind {
                0 => {
                    // Apply the latest SDL focus event before mixing a new
                    // queue chunk. Already queued samples remain untouched.
                    crt.audio.set_window_focus(self.focused);
                    crt.audio.pump();
                    for (target,status,device) in crt.audio.cd_notifications(){
                        dispatch::push_guest_message(crt,target,0x03b9,status,device);
                    }
                    return Ok(true);
                }
                1 => return Ok(false),
                2 => {
                    self.focused = false;
                    self.capture(false);
                    self.grabbed = false;
                    self.opened.clear();
                    if let Some(frontend)=self.frontend.as_mut(){frontend.cancel_input();}
                    crt.live.as_mut().unwrap().release(time);
                }
                3 => self.focused = true,
                4 if self.focused && self.frontend_visible() => {
                    let [scan,down,repeat,modifiers,_]=event;
                    if scan==41 && down!=0 && (self.new_game.is_some() || self.load_game.is_some()) {
                        self.finish_new_game("cancelled; original menus restored");
                        continue;
                    }
                    let effect=self.frontend.as_mut().unwrap().key_with_modifiers(scan,down!=0,repeat!=0,modifiers);
                    self.frontend_effect(crt,hwnd,menu,effect);
                }
                5 | 6 if self.focused && self.frontend_visible() => {
                    let [mut x,mut y,button,down,_]=event;
                    if !self.frontend_drawn {continue;}
                    if unsafe {recoil_window_logical_coords(&mut x,&mut y,frontend::WIDTH as i32,frontend::HEIGHT as i32)}==0 {x=-1;y=-1;}
                    let front=self.frontend.as_mut().unwrap();
                    if kind==5 {front.hover(x,y);}
                    else if button==1 {
                        let effect=front.click(x,y,down!=0);
                        self.frontend_effect(crt,hwnd,menu,effect);
                    }
                }
                7 if self.frontend_visible() => {}
                4 if self.focused => {
                    let [scan, down, repeat, modifiers, _] = event;
                    if scan == 68 || scan == 40 && modifiers & 0x0300 != 0 {
                        if down != 0 && repeat == 0 && unsafe { recoil_window_fullscreen() } < 0 {
                            eprintln!("{}", window_error("Could not toggle fullscreen"));
                        }
                    } else if let Some((code, vk)) = key_codes(scan) {
                        let input = crt.live.as_mut().unwrap();
                        input.key(code, down != 0, time);
                        if hwnd != 0 && menu != 0 {
                            let extended = (u32::from(code & 0x80 != 0)) << 24;
                            let released = if down == 0 { 0xc000_0000 } else { 0 };
                            dispatch::push_guest_message(
                                crt,
                                hwnd,
                                if down != 0 { 0x0100 } else { 0x0101 },
                                vk,
                                1 | (u32::from(code & 0x7f) << 16) | extended | released,
                            );
                            if scan == 41 && down != 0 {
                                self.opened.clear();
                            }
                        }
                    }
                }
                5 if self.focused => {
                    if menu == 0 && self.grabbed {
                        for (value, delta) in crt
                            .live
                            .as_mut()
                            .unwrap()
                            .motion
                            .iter_mut()
                            .zip([event[2], event[3]])
                        {
                            *value = value.saturating_add(delta);
                        }
                    } else {
                        let (mut x,mut y)=(event[0],event[1]);
                        let valid=unsafe {recoil_window_logical_coords(&mut x,&mut y,self.width as i32,self.height as i32)}!=0;
                        self.pointer=publish_mapped_pointer(crt,hwnd,x,y,valid);
                    }
                }
                6 if self.focused => {
                    let [mut x, mut y, button, down, _] = event;
                    // Relative game input is never transformed. Absolute
                    // menu/capture hit coordinates use the displayed frame.
                    let valid = if menu!=0 || !self.grabbed {
                        (unsafe {recoil_window_logical_coords(&mut x,&mut y,self.width as i32,self.height as i32)})!=0
                    } else { true };
                    if menu!=0 || !self.grabbed {
                        self.pointer=publish_mapped_pointer(crt,hwnd,x,y,valid);
                    }
                    if menu != 0 {
                        if button == 1 && down != 0 {
                            self.menu_click(crt, hwnd, self.pointer.0, self.pointer.1);
                        }
                    } else if crt.ddraw.primary != 0 {
                        if !self.grabbed && down != 0 && valid {
                            self.grabbed = true;
                            self.capture(true);
                        } else if self.grabbed {
                            if let Some(index) = [1, 3, 2, 4].iter().position(|&id| id == button) {
                                crt.live.as_mut().unwrap().button(index as u8, down != 0);
                            }
                        }
                    }
                }
                7 if self.captured => {
                    let wheel = &mut crt.live.as_mut().unwrap().motion[2];
                    *wheel = wheel.saturating_add(event[0]);
                }
                _ => {}
            }
        }
    }

    fn frontend_effect(&mut self,crt:&mut CrtState,hwnd:u32,menu:u32,effect:Effect) {
        match effect {
            Effect::None=>{}
            Effect::Command{hwnd:target,id}=>{
                let valid=target==hwnd && frontend_binding(crt,hwnd,menu).is_some_and(|b|
                    match id {frontend::START=>b.start,frontend::EXIT=>b.exit,_=>false});
                if valid {
                    // Same real WM_COMMAND delivery as the existing Win32 menu.
                    // No direct call to a retail method or forced screen/mission.
                    dispatch::push_guest_message(crt,target,0x0111,id,0);
                    eprintln!("FRONTEND command hwnd={target:08x} id={id:04x}");
                } else {
                    eprintln!("FRONTEND command refused: stale or disabled menu");
                }
                self.frontend_drawn=false;
                self.opened.clear();
            }
            Effect::Launch{hwnd:target,request}=>{
                if target==hwnd && frontend_binding(crt,hwnd,menu).is_some_and(|b|b.start) {
                    self.new_game=Some((request,Instant::now()+std::time::Duration::from_secs(20)));
                    dispatch::push_guest_message(crt,target,0x0111,frontend::START,0);
                    eprintln!("FRONTEND launch requested difficulty={} hwnd={target:08x}",request.difficulty.value());
                } else {
                    self.finish_new_game("stale or disabled Start; original menus restored");
                }
                self.frontend_drawn=false;
                self.opened.clear();
            }
            Effect::Load{hwnd:target,request}=>{
                if target==hwnd && frontend_binding(crt,hwnd,menu).is_some_and(|b|b.start) && frontend::save_still_available(request) {
                    self.load_game=Some((request,Instant::now()+Duration::from_secs(20)));
                    dispatch::push_guest_message(crt,target,0x0111,frontend::START,0);
                    eprintln!("FRONTEND load requested");
                } else {self.finish_new_game("save disappeared or Start unavailable; original menu restored");}
                self.frontend_drawn=false;
                self.opened.clear();
            }
            Effect::ApplySettings(settings)=>{
                // Only the launcher-provided host settings path is writable here.
                let saved=std::env::var_os("RECOIL_SETTINGS_PATH")
                    .ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotFound,"launcher settings path unavailable"))
                    .and_then(|path|settings.save(std::path::Path::new(&path)));
                let mut display_ok=false;
                if let Err(error)=&saved {
                    eprintln!("FRONTEND settings save failed: {error}");
                } else {
                    self.refresh=FramePacer::new(settings.fps);
                    self.guest_frames=FramePacer::new(settings.fps);
                    crt.audio.set_host_volume(settings.volume);
                    self.auto_grab=settings.auto_grab;
                    display_ok=unsafe {recoil_window_apply_display(settings.fullscreen.into(),settings.width as c_int,settings.height as c_int)}>=0;
                    if !display_ok { eprintln!("{}",window_error("Saved display settings; could not apply live")); }
                    eprintln!("FRONTEND settings saved; audio enable, font and renderer apply on restart");
                }
                if let Some(frontend)=self.frontend.as_mut() {frontend.settings_result(saved.is_ok(),display_ok);}
                self.frontend_drawn=false;
            }
            Effect::Legacy=>{
                self.frontend_drawn=false;
                self.opened.clear();
                eprintln!("FRONTEND legacy menu selected");
            }
        }
    }

    pub(crate) fn pending_new_game(&self)->Option<frontend::NewGame> {
        self.new_game.map(|(request,_)|request)
    }
    pub(crate) fn pending_load_game(&self)->Option<frontend::LoadGame> { self.load_game.map(|(request,_)|request) }
    pub(crate) fn begin_load_game(&mut self) {
        self.load_game=None;
        self.loading_copy_baseline=None;
        self.loading_until=Some(Instant::now()+Duration::from_secs(90));
        if let Some(frontend)=self.frontend.as_mut(){frontend.begin_loading();}
    }
    pub(crate) fn arm_load_presentation(&mut self,copies:u64) {self.loading_copy_baseline=Some(copies);}
    pub(crate) fn load_frame_ready(&self,copies:u64)->bool {
        self.loading_until.is_some() && self.loading_copy_baseline.is_some_and(|baseline|copies!=baseline)
    }
    pub(crate) fn reveal_load_frame(&mut self) {
        if self.frontend_visible(){
            if let Some(frontend)=self.frontend.as_mut(){frontend.finish_launch();}
            self.frontend_drawn=false;
            self.opened.clear();
            eprintln!("FRONTEND retail frame revealed; green masking remains armed");
        }
    }
    pub(crate) fn take_new_game(&mut self) { self.new_game=None; }
    pub(crate) fn finish_new_game(&mut self,reason:&str) {
        self.new_game=None;
        self.load_game=None;
        self.loading_until=None;
        self.loading_copy_baseline=None;
        if let Some(frontend)=self.frontend.as_mut(){frontend.finish_launch();}
        self.frontend_drawn=false;
        self.opened.clear();
        eprintln!("FRONTEND {reason}");
    }
    pub(crate) fn frontend_visible(&self)->bool {
        self.frontend.as_ref().is_some_and(Frontend::visible)
    }

    fn menu_click(&mut self, crt: &mut CrtState, hwnd: u32, x: i32, y: i32) {
        if x<0 || y<0 || x as u32>=self.width || y as u32>=self.height {
            self.opened.clear();
            return;
        }
        let rows = menu_rows(crt, self.menu, &self.opened, self.width as i32,self.height as i32);
        let Some(row) = rows.iter().rev().find(|row| row.rect.contains(x, y)) else {
            self.opened.clear();
            return;
        };
        if row.item.flags & 0x803 != 0 {
            return;
        }
        if let Some(submenu) = row.item.submenu {
            select_menu_path(&mut self.opened,row.depth,submenu);
        } else {
            let id = row.item.id;
            self.opened.clear();
            dispatch::push_guest_message(crt, hwnd, 0x0111, id, 0);
        }
    }

    // Only coalesce uncapped gameplay refreshes. Periodic fallback covers
    // direct primary writes, palette changes and other non-copy updates.
    pub(crate) fn primary_refresh_needed(&self, primary:u32,copies:u64,now:Instant)->bool {
        if self.refresh.period.is_some() || self.frontend_visible() || self.menu!=0
            || self.loading_until.is_some() || primary==0 {
            return true;
        }
        primary_refresh_needed(self.last_primary_present,primary,copies,now)
    }
    pub(crate) fn note_primary_present(&mut self,primary:u32,copies:u64) {
        self.last_primary_present=Some((primary,copies,Instant::now()));
    }
    pub fn frame_due(&mut self) -> bool {
        if self.frontend_visible() {self.frontend_refresh.due(Instant::now())}
        else {self.refresh.due(Instant::now())}
    }

    // Wait outside the provider borrow so workers and input can progress.
    pub(crate) fn primary_copy_deadline(&mut self) -> Option<Instant> {
        self.guest_frames.reserve(Instant::now())
    }

    pub fn present(
        &mut self,
        crt: &CrtState,
        frame: Option<(u32, u32, Vec<u8>)>,
    ) -> Result<(), String> {
        let mask_green=self.loading_until.is_some() && frame.as_ref()
            .is_some_and(|(_,_,pixels)|frontend::green_loading_frame(pixels));
        if self.frontend_visible() || mask_green {
            let frontend=self.frontend.as_mut().unwrap();
            let pixels=if mask_green && !frontend.visible(){
                frontend.begin_loading();
                let pixels=frontend.render();
                frontend.finish_launch();
                pixels
            }else{frontend.render()};
            self.width=frontend::WIDTH;
            self.height=frontend::HEIGHT;
            if unsafe {recoil_window_present(pixels.as_ptr().cast(),self.width as i32,self.height as i32)}<0 {
                return Err(window_error("Could not present native frontend"));
            }
            self.frontend_drawn=true;
            return Ok(());
        }
        let (width, height, mut pixels) =
            frame.unwrap_or_else(|| (640, 480, vec![0; 640 * 480 * 4]));
        self.width = width;
        self.height = height;
        if self.menu != 0 {
            let scale=dispatch::legacy_menu_scale(crt,width,height);
            let px=|v|dispatch::legacy_menu_px(v,scale);
            let mut fill = |rect: Rect, shade: u8| {
                for y in rect.y.max(0)..(rect.y.saturating_add(rect.h)).min(height as i32) {
                    for x in rect.x.max(0)..(rect.x.saturating_add(rect.w)).min(width as i32) {
                        let at = (y as usize * width as usize + x as usize) * 4;
                        pixels[at..at + 4].copy_from_slice(&[shade, shade, shade, 255]);
                    }
                }
            };
            fill(
                Rect {
                    x: 0,
                    y: 0,
                    w: width as i32,
                    h: px(24),
                },
                212,
            );
            for row in menu_rows(crt, self.menu, &self.opened, width as i32,height as i32) {
                let disabled = row.item.flags & 3 != 0;
                let shade = if !disabled && row.rect.contains(self.pointer.0, self.pointer.1) {
                    245
                } else {
                    212
                };
                fill(row.rect, shade);
                if row.item.flags & 0x800 != 0 {
                    fill(
                        Rect {
                            x: row.rect.x.saturating_add(px(4)),
                            y: row.rect.y.saturating_add(px(3)),
                            w: row.rect.w.saturating_sub(px(8)),
                            h: px(1),
                        },
                        120,
                    );
                    continue;
                }
                let (text,prefixes)=dispatch::legacy_menu_label(&row.item.text);
                let shade=if disabled {120} else {0};
                for (index,byte) in text.into_iter().enumerate() {
                    let cell=row.rect.x.saturating_add(px(8)).saturating_add(px((index as i32).saturating_mul(8)));
                    for (y,bits) in dispatch::gdi_glyph_rows(byte).into_iter().enumerate() {
                        for x in 0..5 {
                            if bits&(1<<(4-x))!=0 {
                                fill(Rect{x:cell.saturating_add(px(x)),y:row.rect.y.saturating_add(px(5+y as i32)),
                                    w:px(x+1)-px(x),h:px(6+y as i32)-px(5+y as i32)},shade);
                            }
                        }
                    }
                    if prefixes.binary_search(&index).is_ok() {
                        fill(Rect{x:cell,y:row.rect.y.saturating_add(px(13)),w:px(5),h:px(14)-px(13)},shade);
                    }
                }
            }
        }
        if let Some(dir) = std::env::var_os("RECOIL_CAPTURE_DIR") {
            static FRAME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n % 60 == 0 {
                let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
                for p in pixels.chunks_exact(4) { ppm.extend_from_slice(&[p[2],p[1],p[0]]); }
                let path = std::path::PathBuf::from(dir).join(format!("window-{n:06}.ppm"));
                if let Err(e) = std::fs::write(path, ppm) { eprintln!("WINDOW_CAPTURE failed: {e}"); }
            }
        }
        #[cfg(feature="d3d2-gpu-test")]
        let _timing=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::Present);
        if unsafe {
            recoil_window_present(
                pixels.as_ptr().cast(),
                self.width as i32,
                self.height as i32,
            )
        } < 0
        {
            return Err(window_error("Could not present Recoil's framebuffer"));
        }
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { recoil_window_close() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_pointer_leaving_canvas_invalidates_guest_cursor(){
        let mut crt=CrtState::default();
        assert_eq!(publish_mapped_pointer(&mut crt,0,60,70,true),(60,70));
        assert_eq!(crt.cursor_position,(60,70));
        assert_eq!(publish_mapped_pointer(&mut crt,0,60,70,false),(-1,-1));
        assert_eq!(crt.cursor_position,(-1,-1));
        assert_eq!(publish_mapped_pointer(&mut crt,0,12,34,true),(12,34));
        assert_eq!(crt.cursor_position,(12,34));
    }

    #[test]
    fn legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path() {
        let mut crt=CrtState::default();
        let item=|id,submenu,text:&str|MenuItem{id,flags:0,submenu,text:text.into()};
        crt.menus.insert(1,dispatch::Menu{items:vec![item(0,Some(2),"&Game"),item(0,Some(3),"A&&B")]});
        crt.menus.insert(2,dispatch::Menu{items:vec![item(0,Some(4),"&Options"),item(0,Some(5),"&Other")]});
        crt.menus.insert(4,dispatch::Menu{items:vec![item(100,None,"&Start")]});
        crt.menus.insert(5,dispatch::Menu{items:vec![item(101,None,"&Quit")]});
        crt.retail_ui_scale=200;
        let rows=menu_rows(&crt,1,&[2,4],1920,1080);
        assert_eq!(rows.len(),5);
        assert_eq!((rows[0].rect.x,rows[0].rect.y,rows[0].rect.w,rows[0].rect.h),(16,0,104,48));
        assert_eq!(rows[1].rect.x,120);
        assert_eq!(rows[1].rect.w,88); // literal escaped ampersand occupies a cell
        assert!(rows[0].rect.contains(119,47));
        assert!(!rows[0].rect.contains(120,47));
        assert_eq!(rows[2].rect.y,48);
        assert_eq!(rows[4].depth,2);
        assert_eq!(rows[4].rect.y,48);
        assert!(rows[4].rect.x>=rows[2].rect.x+rows[2].rect.w);
        // Disable an ancestor while its popup is open: its descendants
        // must disappear from both rendering and reverse-order hit testing.
        crt.menus.get_mut(&2).unwrap().items[0].flags=1;
        assert_eq!(menu_rows(&crt,1,&[2,4],1920,1080).len(),4);
        crt.menus.get_mut(&1).unwrap().items[0].flags=2;
        assert_eq!(menu_rows(&crt,1,&[2,4],1920,1080).len(),2);
        crt.menus.get_mut(&1).unwrap().items[0].flags=0;
        crt.menus.get_mut(&2).unwrap().items[0].flags=0;
        let original=menu_rows(&crt,1,&[2],1024,768);
        assert_eq!((original[0].rect.x,original[0].rect.w,original[0].rect.h),(8,52,24));
        let mut path=vec![2,4];
        select_menu_path(&mut path,1,5);
        assert_eq!(path,vec![2,5]);
        select_menu_path(&mut path,1,5);
        assert_eq!(path,vec![2]);
        select_menu_path(&mut path,0,3);
        assert_eq!(path,vec![3]);
        select_menu_path(&mut path,0,3);
        assert!(path.is_empty());
    }

    #[test]
    fn frontend_binding_checks_live_window_and_enabled_ancestors() {
        use crate::dispatch::Menu;
        let mut crt=CrtState::default();
        let hwnd=10;
        let root=20;
        let popup=30;
        crt.window_proc.insert(hwnd,0x401000);
        crt.window_visible.insert(hwnd,true);
        crt.window_menu.insert(hwnd,root);
        crt.menus.insert(root,Menu{items:vec![MenuItem{id:u32::MAX,flags:0x10,submenu:Some(popup),text:"&Game".into()}]});
        crt.menus.insert(popup,Menu{items:vec![
            MenuItem{id:frontend::START,flags:0,submenu:None,text:"&Start".into()},
            MenuItem{id:frontend::EXIT,flags:0,submenu:None,text:"E&xit".into()},
        ]});
        assert_eq!(frontend_binding(&crt,hwnd,root),Some(Binding{hwnd,root,start:true,exit:true}));
        assert_eq!(frontend_binding(&crt,hwnd+1,root),None);
        crt.menus.get_mut(&popup).unwrap().items[0].flags=1;
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
        crt.menus.get_mut(&popup).unwrap().items[0].flags=0;
        crt.menus.get_mut(&root).unwrap().items[0].flags|=2;
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
        crt.menus.get_mut(&root).unwrap().items[0].flags=0x10;
        crt.window_enabled.insert(hwnd,false);
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
        crt.window_enabled.insert(hwnd,true);
        crt.window_menu.remove(&hwnd);
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
    }

    #[test]
    fn live_timer_coalesces_missed_ticks_without_deadline_drift() {
        let start=Instant::now();
        let period=Duration::from_millis(10);
        let due=start+period;
        assert_eq!(next_timer_deadline(due,period,start),due);
        assert_eq!(next_timer_deadline(due,period,due),start+period*2);
        assert_eq!(next_timer_deadline(due,period,start+Duration::from_millis(13)),start+period*2);
        assert_eq!(next_timer_deadline(due,period,start+Duration::from_millis(99)),start+period*10);
        assert_eq!(next_timer_deadline(due,period,start+Duration::from_secs(100)),start+Duration::from_secs(100)+period);
    }

    #[test]
    fn live_fps_pacer_caps_and_recovers_without_catchup() {
        let now = Instant::now();
        let period = Duration::from_nanos(16_666_667);
        let mut pace = FramePacer::new(60);
        assert_eq!(pace.reserve(now), None);
        assert_eq!(pace.reserve(now), Some(now + period));
        assert_eq!(pace.reserve(now + period), Some(now + period * 2));
        let late = now + Duration::from_secs(10);
        assert_eq!(pace.reserve(late), None);
        assert_eq!(pace.reserve(late), Some(late + period));
        let mut refresh = FramePacer::new(30);
        assert!(refresh.due(now));
        assert!(!refresh.due(now + Duration::from_millis(33)));
        assert!(refresh.due(now + Duration::from_nanos(33_333_334)));
        let mut uncapped = FramePacer::new(0);
        assert_eq!(uncapped.reserve(now), None);
        assert!(uncapped.due(now));
        assert!(uncapped.due(now));
        for valid in ["0", "30", "60", "1000"] { assert!(parse_fps(valid).is_ok()); }
        for invalid in ["", "-1", "1.5", "1001", "fast"] { assert!(parse_fps(invalid).is_err()); }
    }

    #[test]
    fn live_input_aspect_fit_matches_direct_presentation() {
        let map=|x:i32,y:i32,ww:i32,wh:i32,sw:i32,sh:i32,fw:i32,fh:i32| {
            let (mut x,mut y)=(x,y);
            let valid=unsafe {recoil_window_map_coords(&mut x,&mut y,ww,wh,sw,sh,fw,fh)};
            (valid!=0).then_some((x,y))
        };
        assert_eq!(map(320,240,640,480,640,480,640,480),Some((320,240)));
        assert_eq!(map(960,540,1920,1080,1920,1080,640,480),Some((320,240)));
        assert_eq!(map(239,540,1920,1080,1920,1080,640,480),None);
        assert_eq!(map(240,0,1920,1080,1920,1080,640,480),Some((0,0)));
        assert_eq!(map(1679,1079,1920,1080,1920,1080,640,480),Some((639,479)));
        assert_eq!(map(1680,540,1920,1080,1920,1080,640,480),None);
        assert_eq!(map(480,270,960,540,1920,1080,640,480),Some((320,240)));
        assert_eq!(map(512,384,1024,768,1024,768,1920,1080),Some((960,540)));
        assert_eq!(map(512,95,1024,768,1024,768,1920,1080),None);
        assert_eq!(map(0,0,0,0,0,0,640,480),None);
    }

    #[test]
    fn live_input_focus_release_drops_stale_presses_but_keeps_releases() {
        let mut input=Input::default();
        input.key(0x1e,true,1);
        let _=input.keyboard_data(16,1,false);
        input.key(0x1e,false,2);
        input.key(0x2a,true,3);
        input.button(0,true);
        input.motion=[7,8,120];
        input.release(4);
        assert_eq!(input.keys,[0;256]);
        let queued=input.keyboard_data(16,10,false);
        assert_eq!(queued.len(),32);
        assert_eq!(&queued[..8],&[0x1e,0,0,0,0,0,0,0]);
        assert_eq!(&queued[16..24],&[0x2a,0,0,0,0,0,0,0]);
        let mut mouse=[0;16];
        input.mouse_state(&mut mouse);
        assert_eq!(mouse,[0;16]);
        input.key(0x1e,true,5);
        assert_eq!(input.keyboard_data(16,1,false)[4],0x80);
    }

    #[test]
    fn live_input_buffers_keys_and_preserves_fast_mouse_clicks() {
        let mut input = Input::default();
        let (up, vk) = key_codes(82).unwrap();
        assert_eq!((up, vk), (0xc8, 0x26));
        input.key(up, true, 10);
        input.key(up, true, 11);
        input.key(up, false, 12);
        let press = input.keyboard_data(16, 1, true);
        assert_eq!(press, input.keyboard_data(16, 1, false));
        assert_eq!(&press[..8], &[0xc8, 0, 0, 0, 0x80, 0, 0, 0]);
        let release = input.keyboard_data(20, 8, false);
        assert_eq!(release.len(), 20);
        assert_eq!(&release[..8], &[0xc8, 0, 0, 0, 0, 0, 0, 0]);
        input.motion = [-3, 5, 120];
        input.button(0, true);
        input.button(0, false);
        let mut state = [0; 16];
        input.mouse_state(&mut state);
        assert_eq!(&state[..4], &(-3i32).to_le_bytes());
        assert_eq!(state[12], 0x80);
        input.mouse_state(&mut state);
        assert_eq!(state, [0; 16]);
    }
}

fn primary_refresh_needed(last:Option<(u32,u64,Instant)>,primary:u32,copies:u64,now:Instant)->bool {
    last.is_none_or(|(p,c,t)| p!=primary || c!=copies || now.saturating_duration_since(t)>=Duration::from_millis(16))
}
#[test]
fn uncapped_refresh_coalesces_only_unchanged_copy_generation() {
    let now=Instant::now();
    let last=Some((1,10,now));
    assert!(!primary_refresh_needed(last,1,10,now+Duration::from_millis(2)));
    assert!(primary_refresh_needed(last,1,11,now));
    assert!(primary_refresh_needed(last,2,10,now));
    assert!(primary_refresh_needed(last,1,10,now+Duration::from_millis(16)));
    assert!(primary_refresh_needed(None,1,10,now));
}
