//! Opt-in timings for 12 hardware scenes after 12 warm-up scenes.
use std::cell::RefCell;
use std::time::Instant;

#[repr(usize)]
pub enum Phase {
    Guest,
    Submit,
    Target,
    Upload,
    Draw,
    Readback,
    Transfer,
    Copy,
    Flip,
    Convert,
    Present,
}
const N: usize = Phase::Present as usize + 1;
const WARMUP: usize = 12;
const FRAMES: usize = 12;

#[derive(Default)]
struct Profile {
    enabled: bool,
    scenes: usize,
    pending_flip: bool,
    copying_flip: bool,
    start: Option<(usize, Instant)>,
    time: [u64; N],
}

thread_local! {
    static PROFILE: RefCell<Profile> = RefCell::default();
}

pub fn enable() {
    PROFILE.with_borrow_mut(|p| p.enabled = true);
}

pub fn start() -> Option<Instant> {
    PROFILE.with_borrow(|p| p.start.map(|_| Instant::now()))
}

pub fn end(phase: Phase, start: Option<Instant>) {
    if let Some(start) = start {
        add(phase, start.elapsed().as_nanos() as u64);
    }
}

pub fn add(phase: Phase, ns: u64) {
    PROFILE.with_borrow_mut(|p| {
        if p.start.is_some() {
            p.time[phase as usize] += ns;
        }
    });
}

pub fn begin_flip() {
    PROFILE.with_borrow_mut(|p| p.copying_flip = p.start.is_some());
}

pub fn copy_done(start: Option<Instant>) {
    if let Some(start) = start {
        let time = start.elapsed().as_nanos() as u64;
        PROFILE.with_borrow_mut(|p| {
            p.time[Phase::Copy as usize] += time;
            if p.copying_flip {
                p.time[Phase::Flip as usize] += time;
                p.copying_flip = false;
            }
        });
    }
}

pub fn scene() {
    PROFILE.with_borrow_mut(|p| p.pending_flip = p.enabled);
}

pub fn finish_flip(primary: bool) {
    PROFILE.with_borrow_mut(|p| {
        p.copying_flip = false;
        if primary && p.pending_flip {
            p.pending_flip = false;
            p.scenes += 1;
        }
    });
}

pub fn finish_slice() {
    PROFILE.with_borrow_mut(|p| {
        if !p.enabled { return; }
        let Some((start_scene, started)) = p.start else {
            if p.scenes >= WARMUP {
                p.start = Some((p.scenes, Instant::now()));
            }
            return;
        };
        let frames = p.scenes - start_scene;
        if frames < FRAMES { return; }

        let elapsed = started.elapsed().as_secs_f64();
        let ms = p.time.map(|ns| ns as f64 / 1e6 / frames as f64);
        // D3D2 and Flip timings are nested inside the guest dispatch slice.
        let guest = ms[0] - ms[1..=Phase::Copy as usize].iter().sum::<f64>();
        let blit = ms[Phase::Copy as usize] - ms[Phase::Flip as usize];
        eprintln!("HW_PROFILE frames={frames} fps={:.3} frame_ms={:.2} guest_ms={guest:.2} submit_ms={:.2} target_ms={:.2} upload_ms={:.2} draw_ms={:.2} readback_ms={:.2} transfer_ms={:.2} blit_ms={blit:.2} flip_ms={:.2} convert_ms={:.2} present_ms={:.2}",
            frames as f64 / elapsed, elapsed * 1000.0 / frames as f64,
            ms[1], ms[2], ms[3], ms[4], ms[5], ms[6], ms[8], ms[9], ms[10]);
        p.enabled = false;
        p.start = None;
    });
}
