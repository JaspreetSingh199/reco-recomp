use super::*;
// Opt-in host-boundary diagnostics only. No guest memory reads or pacing edits.
use std::sync::{OnceLock, atomic::{AtomicU32, Ordering}};
#[cfg(feature="interactive")]
use std::time::Instant;

static P1_ENABLED: OnceLock<bool> = OnceLock::new();
static P1_CLOCKS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
#[cfg(feature="interactive")]
static P1_COPIES: AtomicU32 = AtomicU32::new(0);
#[cfg(feature="interactive")]
static P1_PACES: AtomicU32 = AtomicU32::new(0);

fn p1_enabled() -> bool {
    *P1_ENABLED.get_or_init(|| std::env::var_os("RECOIL_P1_TIMING").is_some_and(|v| v != "0"))
}

// Separate budgets prevent frequent clock queries exhausting presentation samples.
// First 32 events, then every 128th event; at most 4096 lines per channel.
fn p1_sample(counter: &AtomicU32) -> Option<u32> {
    let n = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed,
        |n| (n < 520_192).then_some(n.saturating_add(1))).ok()? + 1;
    (n <= 32 || n % 128 == 0).then_some(n)
}

fn p1_clock(provider: &crate::dispatch::InternalProvider) -> Option<(usize, &'static str)> {
    use crate::dispatch::InternalProvider::*;
    match provider {
        KernelQueryPerformanceCounter => Some((0, "qpc")),
        KernelQueryPerformanceFrequency => Some((1, "qpf")),
        KernelGetTickCount => Some((2, "tick_count")),
        WinmmTimeGetTime => Some((3, "time_get_time")),
        _ => None,
    }
}

pub(super) struct P1Timing {
    clock: Option<(usize, &'static str)>,
    #[cfg(feature="interactive")]
    copies: u64,
}

impl P1Timing {
    pub(super) fn begin(d: &NativeDispatch, id: u32) -> Option<Self> {
        if !p1_enabled() { return None; }
        let clock = d.bindings.get(&id)
            .and_then(|identity| d.registry.registration(identity))
            .and_then(|registration| p1_clock(&registration.implementation));
        Some(Self {
            clock,
            #[cfg(feature="interactive")]
            copies: d.crt.ddraw.primary_copies as u64,
        })
    }

    pub(super) fn finish(self, d: &NativeDispatch, result: &Result<NativeBoundaryResult, String>) {
        if let Some((index, kind)) = self.clock {
            if let Some(seq) = p1_sample(&P1_CLOCKS[index]) {
                if let Ok(NativeBoundaryResult::Value(value)) = result {
                    // QPC/QPF return success, not the counter written to guest memory.
                    eprintln!("P1_TIMING kind={kind} seq={seq} elapsed_us={} return_u32={value}",
                        d.crt.time_origin.elapsed().as_micros());
                }
            }
        }
        #[cfg(feature="interactive")]
        {
            let copies = d.crt.ddraw.primary_copies as u64;
            if copies != self.copies {
                if let Some(seq) = p1_sample(&P1_COPIES) {
                    eprintln!("P1_TIMING kind=primary_copy seq={seq} elapsed_us={} copies={copies}",
                        d.crt.time_origin.elapsed().as_micros());
                }
            }
        }
    }
}

#[cfg(feature="interactive")]
pub(super) fn p1_pace_start(deadline: Instant) -> Option<(u32, Instant, u128)> {
    if !p1_enabled() { return None; }
    let seq = p1_sample(&P1_PACES)?;
    let now = Instant::now();
    Some((seq, now, deadline.saturating_duration_since(now).as_micros()))
}

#[cfg(feature="interactive")]
pub(super) fn p1_pace_finish(sample: Option<(u32, Instant, u128)>) {
    if let Some((seq, start, requested_us)) = sample {
        eprintln!("P1_TIMING kind=frame_pace seq={seq} requested_us={requested_us} waited_us={}",
            start.elapsed().as_micros());
    }
}

#[cfg(test)]
mod p1_timing_tests {
    use super::*;
    #[test]
    fn sampling_has_independent_counters_and_fixed_budget() {
        let a = AtomicU32::new(0);
        let b = AtomicU32::new(0);
        for n in 1..=130 {
            assert_eq!(p1_sample(&a), (n <= 32 || n == 128).then_some(n));
        }
        assert_eq!(p1_sample(&b), Some(1));
        a.store(520_191, Ordering::Relaxed);
        assert_eq!(p1_sample(&a), Some(520_192));
        assert_eq!(p1_sample(&a), None);
    }
}
