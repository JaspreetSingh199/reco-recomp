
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
