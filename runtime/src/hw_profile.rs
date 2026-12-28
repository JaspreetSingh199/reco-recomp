//! Opt-in timings for completed Mission 1 updates after a 12-update warm-up.
use std::cell::RefCell;
use std::time::Instant;

#[derive(Clone, Copy)]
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
    NativeIdle,
    NativeProvider,
    NativePump,
}
const N: usize = Phase::NativePump as usize + 1;
const WARMUP: usize = 12;
const FRAMES: usize = 12;

#[derive(Default)]
struct Profile {
    enabled: bool,
    native_mode: bool,
    native_checked: bool,
    providers: std::collections::BTreeMap<u32, ProviderStats>,
    scenes: usize,
    pending_flip: bool,
    copying_flip: bool,
    start: Option<(usize, usize, Instant)>,
    window_updates: usize,
    time: [u64; N],
    updates: usize,
    update_stamp: Option<(Instant, usize, usize, usize, usize)>,
    update_ms: Vec<f64>,
    instructions: usize,
    native: usize,
    entries: usize,
    keyed: usize,
    mix: Option<Mix>,
}

#[derive(Default)]
struct Mix {
    total: usize,
    x87: usize,
    memory: usize,
    branch: usize,
    register: usize,
    unknown: usize,
    addresses: std::collections::BTreeMap<u32, usize>,
}

pub fn gameplay_update(instructions: usize, native: usize, entries: usize, keyed: usize) {
    PROFILE.with_borrow_mut(|p| {
        if !p.enabled {
            return;
        }
        p.updates += 1;
        if (WARMUP..=WARMUP + p.window_updates).contains(&p.updates) {
            let now = Instant::now();
            if let Some((last, count, native_before, entries_before, keyed_before)) = p
                .update_stamp
                .replace((now, instructions, native, entries, keyed))
            {
                p.update_ms
                    .push(now.duration_since(last).as_secs_f64() * 1000.0);
                p.instructions += instructions - count;
                p.native += native - native_before;
                p.entries += entries - entries_before;
                p.keyed += keyed - keyed_before;
            }
        }
    });
}

pub fn sampling() -> bool {
    PROFILE.with_borrow(|p| p.mix.is_some() && p.start.is_some())
}

pub fn sample(address: u32, bytes: Option<&[u8]>) {
    use iced_x86::{Decoder, DecoderOptions, FlowControl, OpKind};
    PROFILE.with_borrow_mut(|p| {
        let Some(mix) = &mut p.mix else { return };
        mix.total += 1;
        let Some(bytes) = bytes else {
            mix.unknown += 1;
            return;
        };
        let instruction = Decoder::new(32, bytes, DecoderOptions::NONE).decode();
        if instruction.is_invalid() {
            mix.unknown += 1;
            return;
        }
        *mix.addresses.entry(address).or_default() += 1;
        let opcode = bytes.iter().take(instruction.len()).copied().find(|byte| {
            !matches!(
                byte,
                0x26 | 0x2e | 0x36 | 0x3e | 0x64..=0x67 | 0xf0 | 0xf2 | 0xf3
            )
        });
        if opcode.is_some_and(|byte| (0xd8..=0xdf).contains(&byte)) {
            mix.x87 += 1;
        } else if instruction.flow_control() != FlowControl::Next {
            mix.branch += 1;
        } else if instruction
            .op_kinds()
            .any(|kind| matches!(kind, OpKind::Memory))
        {
            mix.memory += 1;
        } else {
            mix.register += 1;
        }
    });
}

thread_local! {
    static PROFILE: RefCell<Profile> = RefCell::default();
}

pub fn enable() {
    PROFILE.with_borrow_mut(|p| {
        p.enabled = true;
        p.window_updates = std::env::var("RECOIL_HW_FRAMES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(FRAMES)
            .clamp(FRAMES, 120);
        if std::env::var_os("RECOIL_HW_MIX").is_some() {
            p.mix = Some(Mix::default());
        }
    });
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
    PROFILE.with_borrow_mut(|p| {
        if !p.native_checked {
            p.native_checked = true;
            if !p.enabled && std::env::var_os("RECOIL_HW_PROFILE").is_some() {
                p.enabled = true;
                p.native_mode = true;
                p.window_updates = std::env::var("RECOIL_HW_FRAMES").ok()
                    .and_then(|v| v.parse::<usize>().ok()).unwrap_or(120).clamp(12,120);
            }
        }
        p.pending_flip = p.enabled;
    });
}

pub fn finish_flip(primary: bool) {
    let native_frame = PROFILE.with_borrow_mut(|p| {
        p.copying_flip = false;
        if primary && p.pending_flip {
            p.pending_flip = false;
            p.scenes += 1;
            if p.native_mode { p.updates += 1; return true; }
        }
        false
    });
    if native_frame { finish_slice(); }
}

pub fn finish_slice() {
    PROFILE.with_borrow_mut(|p| {
        if !p.enabled { return; }
        let Some((start_update, start_scene, started)) = p.start else {
            if p.updates >= WARMUP {
                p.start = Some((p.updates, p.scenes, Instant::now()));
            }
            return;
        };
        let frames = p.updates - start_update;
        if frames < p.window_updates { return; }

        let elapsed = started.elapsed().as_secs_f64();
        let ms = p.time.map(|ns| ns as f64 / 1e6 / frames as f64);
        // D3D2 and Flip timings are nested inside the guest dispatch slice.
        let guest = if p.native_mode { f64::NAN } else { ms[0] - ms[1..=Phase::Copy as usize].iter().sum::<f64>() };
        if p.native_mode { eprintln!("HW_PROFILE_NATIVE unit=scene_followed_by_primary_flip guest_and_window_timing=unavailable"); }
        let blit = ms[Phase::Copy as usize] - ms[Phase::Flip as usize];
        eprintln!("HW_PROFILE frames={frames} scenes={} fps={:.3} frame_ms={:.2} guest_ms={guest:.2} submit_ms={:.2} target_ms={:.2} upload_ms={:.2} draw_ms={:.2} readback_ms={:.2} transfer_ms={:.2} blit_ms={blit:.2} flip_ms={:.2} convert_ms={:.2} present_ms={:.2}",
            p.scenes - start_scene, frames as f64 / elapsed, elapsed * 1000.0 / frames as f64,
            ms[1], ms[2], ms[3], ms[4], ms[5], ms[6], ms[8], ms[9], ms[10]);
        if p.native_mode {
            let mut ranked: Vec<_> = p.providers.iter().collect();
            ranked.sort_unstable_by_key(|(id, stats)| (std::cmp::Reverse(stats.total), **id));
            for (id, stats) in ranked.into_iter().take(20) {
                eprintln!("HW_PROVIDER id={id} api={} calls={} calls_per_frame={:.2} total_ms={:.3} ms_per_frame={:.3} avg_us={:.3} max_us={:.3}", stats.name, stats.calls, stats.calls as f64/frames as f64, stats.total as f64/1e6, stats.total as f64/1e6/frames as f64, stats.total as f64/1e3/stats.calls as f64, stats.max as f64/1e3);
            }
            eprintln!("HW_NATIVE_TIMING idle_ms={:.2} provider_inclusive_ms={:.2} pump_inclusive_ms={:.2} convert_ms={:.2} present_ms={:.2}", ms[Phase::NativeIdle as usize], ms[Phase::NativeProvider as usize], ms[Phase::NativePump as usize], ms[Phase::Convert as usize], ms[Phase::Present as usize]);
        }
        if !p.update_ms.is_empty() {
            let elapsed_ms = p.update_ms.iter().sum::<f64>();
            let updates = p.update_ms.len();
            p.update_ms.sort_by(f64::total_cmp);
            let percentile = |n: usize| p.update_ms[(n * updates).div_ceil(100) - 1];
            eprintln!("HW_UPDATES count={updates} fps={:.3} p50_ms={:.2} p95_ms={:.2} p99_ms={:.2} instructions={} native_instructions={} native_entries={} keyed_instructions={}",
                updates as f64 * 1000.0 / elapsed_ms, percentile(50), percentile(95), percentile(99), p.instructions, p.native, p.entries, p.keyed);
        }
        if let Some(mix) = p.mix.take() {
            eprintln!("HW_MIX samples={} x87={} memory={} control={} other={} unknown={}",
                mix.total, mix.x87, mix.memory, mix.branch, mix.register, mix.unknown);
            let mut addresses: Vec<_> = mix.addresses.into_iter().collect();
            addresses.sort_unstable_by_key(|&(address, count)| (std::cmp::Reverse(count), address));
            for (address, count) in addresses.into_iter().take(24) {
                eprintln!("HW_HOT eip={address:#010x} samples={count}");
            }
        }
        p.enabled = false;
        p.start = None;
    });
}

#[cfg(test)]
mod native_tests {
    use super::*;
    #[test]
    fn native_profile_counts_only_scene_followed_by_primary_flip() {
        PROFILE.with_borrow_mut(|p| { *p=Profile::default(); p.enabled=true; p.native_mode=true; p.native_checked=true; p.window_updates=120; });
        finish_flip(true);
        scene(); finish_flip(false); finish_flip(true); finish_flip(true);
        PROFILE.with_borrow(|p| assert_eq!(p.updates,1));
        for _ in 1..WARMUP { scene(); finish_flip(true); }
        PROFILE.with_borrow_mut(|p| { assert!(p.start.is_some()); *p=Profile::default(); });
    }
}

// Native timings are inclusive; do not sum nested provider/pump phases.
pub struct NativeTimer { phase: Phase, started: Option<Instant> }
impl NativeTimer {
    pub fn new(phase: Phase) -> Self { Self { phase, started: start() } }
}
impl Drop for NativeTimer {
    fn drop(&mut self) { if let Some(t)=self.started { add_phase(&self.phase,t.elapsed().as_nanos() as u64); } }
}
fn add_phase(phase: &Phase, ns:u64) {
    PROFILE.with_borrow_mut(|p| { if p.start.is_some() { p.time[*phase as usize]+=ns; } });
}

#[derive(Default)]
struct ProviderStats { name:String, calls:u64, total:u64, max:u64 }
impl ProviderStats {
    fn record(&mut self, ns:u64) { self.calls+=1; self.total+=ns; self.max=self.max.max(ns); }
}
pub fn provider_done(id:u32, started:Option<Instant>, name:impl FnOnce()->String) {
    let Some(t)=started else{return};
    let ns=t.elapsed().as_nanos() as u64;
    PROFILE.with_borrow_mut(|p| {
        if !p.native_mode || p.start.is_none(){return;}
        let stats=p.providers.entry(id).or_insert_with(||ProviderStats{name:name(),..Default::default()});
        stats.record(ns);
    });
}
#[cfg(test)]
#[test]
fn provider_stats_accumulate_calls_total_and_max() {
    let mut s=ProviderStats::default();
    s.record(10); s.record(30); s.record(20);
    assert_eq!((s.calls,s.total,s.max),(3,60,30));
}
