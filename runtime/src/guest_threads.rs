//! Win32 threads for the discovery runtime. Guest contexts share the mapped
//! process image and heap and are scheduled on one host thread.

use super::{Cpu, CpuState, CrtState, FpuState, MappedImage, PendingGuestCallbacks, SegmentCache};
use crate::dispatch::ThreadAction;
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

const QUANTUM: usize = 8_192;
const THREAD_RETURN: u32 = 0x7ffe_fff8;
const DEFAULT_STACK: u32 = 0x10_0000;
const PAGE_SIZE: u32 = 0x1000;

#[derive(Clone, Copy, Default)]
enum ThreadWait {
    #[default]
    Ready,
    SleepUntil(Instant),
    CriticalSection(u32),
}

struct ThreadContext {
    id: u32,
    allocation: Option<u32>,
    state: CpuState,
    segments: [SegmentCache; 6],
    fpu: FpuState,
    stack_words: Vec<u32>,
    callbacks: Vec<PendingGuestCallbacks>,
    previous_eip: Option<u32>,
    interrupt_shadow: u8,
    last_error: u32,
    wait: ThreadWait,
}

pub(super) struct ThreadScheduler {
    next_id: u32,
    running_allocation: Option<u32>,
    suspended: BTreeMap<u32, ThreadContext>,
    queued: VecDeque<ThreadContext>,
    critical_sections: BTreeMap<u32, (u32, u32)>,
    next_switch: usize,
    wait: ThreadWait,
    exit: Option<u32>,
}

impl Default for ThreadScheduler {
    fn default() -> Self {
        Self {
            next_id: 2,
            running_allocation: None,
            suspended: BTreeMap::new(),
            queued: VecDeque::new(),
            critical_sections: BTreeMap::new(),
            next_switch: usize::MAX,
            wait: ThreadWait::Ready,
            exit: None,
        }
    }
}

impl ThreadScheduler {
    fn ready(&self, wait: ThreadWait, now: Instant) -> bool {
        match wait {
            ThreadWait::Ready => true,
            ThreadWait::SleepUntil(deadline) => now >= deadline,
            ThreadWait::CriticalSection(pointer) => !self.critical_sections.contains_key(&pointer),
        }
    }

    fn acquire(&mut self, pointer: u32, id: u32) {
        let entry = self.critical_sections.entry(pointer).or_insert((id, 0));
        entry.1 += 1;
    }

    fn wake_running(&mut self, id: u32) {
        if let ThreadWait::CriticalSection(pointer) = self.wait {
            self.acquire(pointer, id);
        }
        self.wait = ThreadWait::Ready;
    }
}

impl Cpu {
    fn thread_segments(&self) -> [SegmentCache; 6] {
        [self.cs, self.ds, self.es, self.ss, self.fs, self.gs]
    }

    pub(super) fn execute_thread_api(
        &mut self,
        mapped: &mut MappedImage,
        crt: &mut CrtState,
        action: ThreadAction,
    ) -> Result<(), String> {
        match action {
            ThreadAction::Create {
                stack_size,
                entry,
                parameter,
                suspended,
                id_out,
            } => {
                self.validate_executable_va(mapped, entry)?;
                let stack_size = if stack_size == 0 {
                    DEFAULT_STACK
                } else {
                    stack_size
                };
                let extent = stack_size
                    .checked_add(PAGE_SIZE - 1)
                    .map(|value| value & !(PAGE_SIZE - 1))
                    .and_then(|value| value.checked_add(PAGE_SIZE));
                let Some(allocation) = extent.and_then(|size| {
                    self.memory
                        .allocate_aligned(size, PAGE_SIZE)
                        .ok()
                        .map(|base| (base, size))
                }) else {
                    crt.last_error = 8;
                    self.state.eax = 0;
                    return Ok(());
                };
                let (teb, extent) = allocation;
                let stack_top = teb + extent;
                self.write_mem(mapped, teb, 4, u32::MAX)?;
                self.write_mem(mapped, teb + 4, 4, stack_top)?;
                self.write_mem(mapped, teb + 8, 4, teb + PAGE_SIZE)?;
                self.write_mem(mapped, teb + 0x18, 4, teb)?;
                self.write_mem(mapped, stack_top - 8, 4, THREAD_RETURN)?;
                self.write_mem(mapped, stack_top - 4, 4, parameter)?;
                let id = self.threads.next_id;
                self.threads.next_id = id.checked_add(1).ok_or("guest thread ID exhausted")?;
                let handle = 0x7500_0000u32
                    .checked_add(id)
                    .ok_or("guest thread handle exhausted")?;
                if id_out != 0 {
                    self.write_mem(mapped, id_out, 4, id)?;
                }
                let mut state = CpuState::at_entrypoint(mapped, stack_top - 8);
                state.eip = entry;
                state.fs_base = teb;
                let mut segments = self.thread_segments();
                segments[4].descriptor.base = teb;
                let thread = ThreadContext {
                    id,
                    allocation: Some(teb),
                    state,
                    segments,
                    fpu: FpuState::default(),
                    stack_words: Vec::new(),
                    callbacks: Vec::new(),
                    previous_eip: None,
                    interrupt_shadow: 0,
                    last_error: 0,
                    wait: ThreadWait::Ready,
                };
                if suspended {
                    self.threads.suspended.insert(id, thread);
                } else {
                    self.threads.queued.push_back(thread);
                    self.threads.next_switch = 0;
                }
                crt.thread_handles.insert(handle, id);
                self.state.eax = handle;
                eprintln!("GUEST_THREAD_CREATED id={id} entry={entry:#010x} parameter={parameter:#010x} suspended={suspended}");
            }
            ThreadAction::Resume(handle) => {
                if let Some(&id) = crt.thread_handles.get(&handle) {
                    if let Some(thread) = self.threads.suspended.remove(&id) {
                        self.threads.queued.push_back(thread);
                        self.threads.next_switch = 0;
                        self.state.eax = 1;
                    } else {
                        self.state.eax = 0;
                    }
                } else {
                    crt.last_error = 6;
                    self.state.eax = u32::MAX;
                }
            }
            ThreadAction::Exit(code) => {
                self.threads.exit = Some(code);
                self.threads.next_switch = 0;
            }
            ThreadAction::Sleep(milliseconds) => {
                if milliseconds != 0 {
                    self.threads.wait = ThreadWait::SleepUntil(
                        Instant::now() + Duration::from_millis(milliseconds.into()),
                    );
                }
                self.threads.next_switch = 0;
            }
            ThreadAction::EnterCriticalSection(pointer) => {
                let scheduler = &mut self.threads;
                if scheduler
                    .critical_sections
                    .get(&pointer)
                    .is_some_and(|&(owner, _)| owner != crt.thread_id)
                {
                    scheduler.wait = ThreadWait::CriticalSection(pointer);
                    scheduler.next_switch = 0;
                } else {
                    scheduler.acquire(pointer, crt.thread_id);
                }
            }
            ThreadAction::LeaveCriticalSection(pointer) => {
                let Some((owner, depth)) = self.threads.critical_sections.get_mut(&pointer) else {
                    return Err(format!("LeaveCriticalSection on unowned {pointer:#010x}"));
                };
                if *owner != crt.thread_id {
                    return Err(format!(
                        "LeaveCriticalSection by non-owner of {pointer:#010x}"
                    ));
                }
                *depth -= 1;
                if *depth == 0 {
                    self.threads.critical_sections.remove(&pointer);
                }
            }
            ThreadAction::DeleteCriticalSection(pointer) => {
                if self.threads.critical_sections.contains_key(&pointer) {
                    return Err(format!("DeleteCriticalSection on held {pointer:#010x}"));
                }
            }
        }
        Ok(())
    }

    #[cfg(all(feature = "native-block-poc", target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn native_scheduler_budget(&self, remaining: usize) -> usize {
        remaining.min(self.threads.next_switch.saturating_sub(self.instructions_executed))
    }

    pub(super) fn schedule_threads(&mut self, crt: &mut CrtState) -> Result<bool, String> {
        if self.state.eip == THREAD_RETURN {
            self.threads.exit = Some(self.state.eax);
        } else if self.instructions_executed < self.threads.next_switch {
            return Ok(false);
        }
        let exiting = self.threads.exit;
        if let Some(code) = exiting {
            eprintln!("GUEST_THREAD_EXIT id={} code={code:#010x}", crt.thread_id);
            if let Some(base) = self.threads.running_allocation.take() {
                self.memory.free(base)?;
            }
            crt.thread_tls.retain(|&(id, _), _| id != crt.thread_id);
        }
        loop {
            let now = Instant::now();
            let position = self
                .threads
                .queued
                .iter()
                .position(|thread| self.threads.ready(thread.wait, now));
            if let Some(position) = position {
                let mut next = self.threads.queued.remove(position).unwrap();
                std::mem::swap(&mut next.id, &mut crt.thread_id);
                std::mem::swap(&mut next.allocation, &mut self.threads.running_allocation);
                std::mem::swap(&mut next.state, &mut self.state);
                let old_segments = self.thread_segments();
                [self.cs, self.ds, self.es, self.ss, self.fs, self.gs] = next.segments;
                next.segments = old_segments;
                self.cs_base = self.cs.descriptor.base;
                std::mem::swap(&mut next.fpu, &mut self.fpu);
                std::mem::swap(&mut next.stack_words, &mut self.stack_words);
                std::mem::swap(&mut next.callbacks, &mut self.pending_callbacks);
                std::mem::swap(
                    &mut next.previous_eip,
                    &mut self.last_completed_instruction_eip,
                );
                std::mem::swap(&mut next.interrupt_shadow, &mut self.interrupt_shadow);
                std::mem::swap(&mut next.last_error, &mut crt.last_error);
                std::mem::swap(&mut next.wait, &mut self.threads.wait);
                if exiting.is_none() {
                    self.threads.queued.push_back(next);
                }
                self.threads.exit = None;
            } else if exiting.is_some() || !self.threads.ready(self.threads.wait, now) {
                if exiting.is_some()
                    && self.threads.queued.is_empty()
                    && self.threads.suspended.is_empty()
                {
                    return Ok(true);
                }
                let deadline = self
                    .threads
                    .queued
                    .iter()
                    .map(|thread| thread.wait)
                    .chain(exiting.is_none().then_some(self.threads.wait))
                    .filter_map(|wait| match wait {
                        ThreadWait::SleepUntil(deadline) => Some(deadline),
                        _ => None,
                    })
                    .min()
                    .ok_or("no runnable guest thread or pending timer")?;
                std::thread::sleep(deadline.saturating_duration_since(now));
                continue;
            }
            self.threads.wake_running(crt.thread_id);
            self.threads.next_switch = if self.threads.queued.is_empty() {
                usize::MAX
            } else {
                self.instructions_executed.saturating_add(QUANTUM)
            };
            return Ok(false);
        }
    }
}
