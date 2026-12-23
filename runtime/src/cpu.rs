//! Deliberately small x86 bootstrap interpreter used to establish the guest
//! execution boundary. Unsupported instructions stop cleanly; this is not a
//! general-purpose 80386 emulator yet.

use super::{
    dispatch::{
        CrtState, DispatchError, GuestCallFrame, GuestCallRegistry, GuestIo, ImportIdentity,
        InternalProvider, ProviderReturn, CRT_ACMDLN_GUEST_ADDRESS, CRT_ADJUST_FDIV_GUEST_ADDRESS,
        CRT_ARGV_GUEST_ADDRESS, CRT_CMDLINE_GUEST_ADDRESS, CRT_COMMODE_GUEST_ADDRESS,
        CRT_ENV_GUEST_ADDRESS, CRT_FMODE_GUEST_ADDRESS, CRT_WCMDLINE_GUEST_ADDRESS,
    },
    image::{MappedImage, MappedSection},
    paging::{self, PageAccess, PagingContext, PhysicalMemory},
    Pe,
};
use iced_x86::{Decoder, DecoderOptions, Formatter, IntelFormatter};
use std::cell::RefCell;
use std::collections::BTreeMap;
use super::task::{IncomingTaskState16, IncomingTaskState32, TaskGateDescriptor, TaskState16, TaskState32, TaskSwitchReason, TssDescriptor, TssDescriptorKind};
use std::{fs, path::Path};

const STACK_SIZE: usize = 0x1_0000;
const TEB_BASE: u32 = 0x7ffd_e000;
const TEB_SIZE: usize = 0x1000;
const CRT_DATA_SIZE: usize = 0x1000;
const CRT_DATA_BASE: u32 = CRT_FMODE_GUEST_ADDRESS;
const GUEST_CALL_RETURN_SENTINEL: u32 = 0x7ffe_fffc;
const HEAP_BASE: u32 = 0x6000_0000;
const HEAP_INITIAL_CAPACITY: usize = 0x10_0000;
const HEAP_MAX_CAPACITY: usize = 0x1000_0000;

fn control_flow_trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("RECOIL_CF_TRACE").is_some())
}

fn remaining_guest_steps(limit: usize, executed: usize) -> Result<usize, String> {
    limit
        .checked_sub(executed)
        .filter(|remaining| *remaining > 0)
        .ok_or_else(|| {
            format!(
                "guest instruction budget exhausted: limit {limit}, already executed {executed}"
            )
        })
}

fn describe_instruction(mapped: &MappedImage, address: u32) -> String {
    let Some(bytes) = (1..=15)
        .rev()
        .find_map(|length| mapped.read_executable_va(address, length).ok())
    else {
        return "<instruction bytes unavailable>".into();
    };

    let mut decoder = Decoder::with_ip(32, bytes, u64::from(address), DecoderOptions::NONE);
    let instruction = decoder.decode();
    if instruction.is_invalid() {
        return format!(".byte {:#04x}", bytes[0]);
    }

    let mut formatter = IntelFormatter::new();
    let mut output = String::new();
    formatter.format(&instruction, &mut output);
    output
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    StepLimit,
    MessageQueueEmpty,
    WaitMessageIdle,
    UnsupportedOpcode { address: u32, opcode: u8 },
    GuestCallReturned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuState {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esi: u32,
    pub edi: u32,
    pub ebp: u32,
    pub esp: u32,
    pub eip: u32,
    pub eflags: u32,
    pub fs_base: u32,
}

impl CpuState {
    pub fn at_entrypoint(mapped: &MappedImage, stack_top: u32) -> Self {
        Self {
            eax: 0,
            ebx: 0,
            ecx: 0,
            edx: 0,
            esi: 0,
            edi: 0,
            ebp: 0,
            esp: stack_top,
            eip: mapped.entrypoint_va,
            eflags: 0x2,
            fs_base: TEB_BASE,
        }
    }
}

/// Minimal guest RAM regions needed by the initial Windows x86 entrypoint.
/// The stack is writable; the TEB exposes the initial SEH chain head at FS:[0].
#[derive(Debug)]
struct GuestMemory {
    stack_base: u32,
    stack: Vec<u8>,
    /// Additional independently bounded guest stacks for privilege transitions.
    stack_regions: BTreeMap<u32, Vec<u8>>,
    teb_base: u32,
    teb: Vec<u8>,
    crt_base: u32,
    crt: Vec<u8>,
    heap_base: u32,
    heap: Vec<u8>,
    heap_cursor: u32,
    allocations: BTreeMap<u32, u32>,
}

impl GuestMemory {
    fn new(stack_top: u32, command_line: &str) -> Result<Self, String> {
        let stack_size = u32::try_from(STACK_SIZE).map_err(|_| "stack size overflow")?;
        let stack_base = stack_top
            .checked_sub(stack_size)
            .ok_or("guest stack base underflow")?;
        let mut teb = vec![0; TEB_SIZE];
        teb[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut crt = vec![0; CRT_DATA_SIZE];
        let command_line_bytes = command_line.as_bytes();
        if command_line_bytes.contains(&0) {
            return Err("guest command line contains an embedded NUL".into());
        }
        let cmdline_offset = usize::try_from(CRT_CMDLINE_GUEST_ADDRESS - CRT_DATA_BASE)
            .map_err(|_| "CRT command line offset overflow")?;
        let cmdline_end = cmdline_offset
            .checked_add(command_line_bytes.len())
            .ok_or("CRT command line length overflow")?;
        let argv_offset = usize::try_from(CRT_ARGV_GUEST_ADDRESS - CRT_DATA_BASE)
            .map_err(|_| "CRT argv offset overflow")?;
        if cmdline_end >= argv_offset {
            return Err("guest command line overlaps the CRT argv table".into());
        }
        crt[cmdline_offset..cmdline_end].copy_from_slice(command_line_bytes);
        let wcmdline_offset = usize::try_from(CRT_WCMDLINE_GUEST_ADDRESS - CRT_DATA_BASE)
            .map_err(|_| "CRT wide command line offset overflow")?;
        let wide_units: Vec<u16> = command_line.encode_utf16().collect();
        let wcmdline_end = wcmdline_offset
            .checked_add(wide_units.len().saturating_add(1).saturating_mul(2))
            .ok_or("CRT wide command line length overflow")?;
        if wcmdline_end > crt.len() {
            return Err("guest command line is too long for the CRT wide buffer".into());
        }
        for (index, unit) in wide_units.iter().enumerate() {
            let offset = wcmdline_offset + index * 2;
            crt[offset..offset + 2].copy_from_slice(&unit.to_le_bytes());
        }
        let wcmdline_terminator = wcmdline_offset + wide_units.len() * 2;
        crt[wcmdline_terminator..wcmdline_terminator + 2].copy_from_slice(&0u16.to_le_bytes());
        let acmdln_offset = usize::try_from(CRT_ACMDLN_GUEST_ADDRESS - CRT_DATA_BASE)
            .map_err(|_| "CRT _acmdln offset overflow")?;
        crt[acmdln_offset..acmdln_offset + 4]
            .copy_from_slice(&CRT_CMDLINE_GUEST_ADDRESS.to_le_bytes());
        crt[argv_offset..argv_offset + 4].copy_from_slice(&CRT_CMDLINE_GUEST_ADDRESS.to_le_bytes());
        let env_offset = usize::try_from(CRT_ENV_GUEST_ADDRESS - CRT_DATA_BASE)
            .map_err(|_| "CRT env offset overflow")?;
        crt[env_offset..env_offset + 4].copy_from_slice(&0u32.to_le_bytes());
        Ok(Self {
            stack_base,
            stack: vec![0; STACK_SIZE],
            stack_regions: BTreeMap::new(),
            teb_base: TEB_BASE,
            teb,
            crt_base: CRT_DATA_BASE,
            crt,
            heap_base: HEAP_BASE,
            heap: vec![0; HEAP_INITIAL_CAPACITY],
            heap_cursor: 0,
            allocations: BTreeMap::new(),
        })
    }

    fn region_offset(address: u32, base: u32, length: usize, access_size: usize) -> Option<usize> {
        let offset = usize::try_from(address.checked_sub(base)?).ok()?;
        let end = offset.checked_add(access_size)?;
        (end <= length).then_some(offset)
    }

    /// Map an additional writable stack without weakening region bounds.
    fn map_stack_region(&mut self, base: u32, size: usize) -> Result<u32, String> {
        if size == 0 {
            return Err("guest stack region cannot be empty".into());
        }
        if base & 0x0fff != 0 || size & 0x0fff != 0 {
            return Err("guest stack region base and size must be 4 KiB aligned".into());
        }
        let size_u64 = u64::try_from(size).map_err(|_| "guest stack size overflow")?;
        let end = u64::from(base).checked_add(size_u64).ok_or("guest stack address overflow")?;
        if end > u64::from(u32::MAX) + 1 {
            return Err("guest stack region exceeds the 32-bit address space".into());
        }
        let overlaps = |other_base: u32, other_size: usize| -> Result<bool, String> {
            let other_end = u64::from(other_base)
                .checked_add(u64::try_from(other_size).map_err(|_| "guest region size overflow")?)
                .ok_or("guest region address overflow")?;
            Ok(u64::from(base) < other_end && u64::from(other_base) < end)
        };
        for (other_base, other_size) in [
            (self.stack_base, self.stack.len()),
            (self.teb_base, self.teb.len()),
            (self.crt_base, self.crt.len()),
            (self.heap_base, HEAP_MAX_CAPACITY),
        ] {
            if overlaps(other_base, other_size)? {
                return Err(format!("guest stack region {base:#010x}+{size:#x} overlaps mapped region {other_base:#010x}+{other_size:#x}"));
            }
        }
        for (&other_base, bytes) in &self.stack_regions {
            if overlaps(other_base, bytes.len())? {
                return Err(format!("guest stack region {base:#010x}+{size:#x} overlaps stack region {other_base:#010x}+{:#x}", bytes.len()));
            }
        }
        self.stack_regions.insert(base, vec![0; size]);
        Ok(base)
    }

    fn contains(&self, address: u32, length: usize) -> bool {
        Self::region_offset(address, self.stack_base, self.stack.len(), length).is_some()
            || self.stack_regions.iter().any(|(&base, bytes)| {
                Self::region_offset(address, base, bytes.len(), length).is_some()
            })
            || Self::region_offset(address, self.teb_base, self.teb.len(), length).is_some()
            || Self::region_offset(address, self.crt_base, self.crt.len(), length).is_some()
            || Self::region_offset(address, self.heap_base, self.heap.len(), length).is_some()
    }

    fn read_slice(&self, address: u32, length: usize) -> Result<&[u8], String> {
        let end = || format!("unmapped guest read at {address:#010x}+{length:#x}");
        if let Some(offset) =
            Self::region_offset(address, self.stack_base, self.stack.len(), length)
        {
            return Ok(&self.stack[offset..offset + length]);
        }
        for (&base, bytes) in &self.stack_regions {
            if let Some(offset) = Self::region_offset(address, base, bytes.len(), length) {
                return Ok(&bytes[offset..offset + length]);
            }
        }
        if let Some(offset) = Self::region_offset(address, self.teb_base, self.teb.len(), length) {
            return Ok(&self.teb[offset..offset + length]);
        }
        if let Some(offset) = Self::region_offset(address, self.crt_base, self.crt.len(), length) {
            return Ok(&self.crt[offset..offset + length]);
        }
        if let Some(offset) = Self::region_offset(address, self.heap_base, self.heap.len(), length)
        {
            return Ok(&self.heap[offset..offset + length]);
        }
        Err(end())
    }

    fn write_slice(&mut self, address: u32, data: &[u8]) -> Result<(), String> {
        let length = data.len();
        if let Some(offset) =
            Self::region_offset(address, self.stack_base, self.stack.len(), length)
        {
            self.stack[offset..offset + length].copy_from_slice(data);
            return Ok(());
        }
        for (&base, bytes) in &mut self.stack_regions {
            if let Some(offset) = Self::region_offset(address, base, bytes.len(), length) {
                bytes[offset..offset + length].copy_from_slice(data);
                return Ok(());
            }
        }
        if let Some(offset) = Self::region_offset(address, self.teb_base, self.teb.len(), length) {
            self.teb[offset..offset + length].copy_from_slice(data);
            return Ok(());
        }
        if let Some(offset) = Self::region_offset(address, self.crt_base, self.crt.len(), length) {
            self.crt[offset..offset + length].copy_from_slice(data);
            return Ok(());
        }
        if let Some(offset) = Self::region_offset(address, self.heap_base, self.heap.len(), length)
        {
            self.heap[offset..offset + length].copy_from_slice(data);
            return Ok(());
        }
        Err(format!("guest write is not permitted at {address:#010x}"))
    }

    fn allocate(&mut self, size: u32) -> Result<u32, String> {
        self.allocate_aligned(size, 8)
    }

    fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String> {
        if alignment == 0 || !alignment.is_power_of_two() {
            return Err(format!("invalid guest heap alignment {alignment:#x}"));
        }
        if self.heap_base & (alignment - 1) != 0 {
            return Err(format!(
                "guest heap base {:#010x} is not aligned to {alignment:#x}",
                self.heap_base
            ));
        }
        let size = size.max(1);
        let mask = alignment - 1;
        let aligned = self
            .heap_cursor
            .checked_add(mask)
            .map(|value| value & !mask)
            .ok_or("heap alignment overflow")?;
        let end = aligned
            .checked_add(size)
            .ok_or_else(|| format!("heap allocation size overflow: {size:#x}"))?;
        let end_usize = usize::try_from(end).map_err(|_| "heap size does not fit host")?;
        if end_usize > HEAP_MAX_CAPACITY {
            return Err(format!(
                "guest heap exhausted requesting {size:#x} bytes at cursor {aligned:#x}"
            ));
        }
        if end_usize > self.heap.len() {
            let new_size = (self.heap.len() * 2).max(end_usize).min(HEAP_MAX_CAPACITY);
            self.heap.resize(new_size, 0);
        }
        self.heap_cursor = end;
        let pointer = self
            .heap_base
            .checked_add(aligned)
            .ok_or("heap guest address overflow")?;
        self.allocations.insert(pointer, size);
        Ok(pointer)
    }

    fn free(&mut self, address: u32) -> Result<(), String> {
        self.allocations
            .remove(&address)
            .map(|_| ())
            .ok_or_else(|| format!("unknown guest heap allocation at {address:#010x}"))
    }

    fn allocation_size(&self, address: u32) -> Result<u32, String> {
        self.allocations
            .get(&address)
            .copied()
            .ok_or_else(|| format!("unknown guest heap allocation at {address:#010x}"))
    }

    fn read_u32(&self, address: u32) -> Result<u32, String> {
        let bytes = self.read_slice(address, 4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("four-byte guest read"),
        ))
    }

    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
        self.write_slice(address, &value.to_le_bytes())
    }
}

struct CpuPhysicalMemory<'a> {
    guest: &'a mut GuestMemory,
    mapped: &'a mut MappedImage,
}

impl PhysicalMemory for CpuPhysicalMemory<'_> {
    fn read_u32(&mut self, physical: u32) -> Result<u32, String> {
        if self.guest.contains(physical, 4) {
            self.guest.read_u32(physical)
        } else {
            let bytes = self.mapped.read_va(physical, 4)?;
            Ok(u32::from_le_bytes(bytes.try_into().expect("four-byte physical read")))
        }
    }

    fn write_u32(&mut self, physical: u32, value: u32) -> Result<(), String> {
        if self.guest.contains(physical, 4) {
            self.guest.write_u32(physical, value)
        } else {
            self.mapped.write_va(physical, &value.to_le_bytes())
        }
    }
}

/// Decoded 80386 8-byte code/data segment descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SegmentDescriptor {
    base: u32,
    effective_limit: u32,
    access: u8,
    flags: u8,
}

impl SegmentDescriptor {
    fn decode(bytes: [u8; 8]) -> Self {
        let raw_limit = u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
            | (u32::from(bytes[6] & 0x0f) << 16);
        let base = u32::from(u16::from_le_bytes([bytes[2], bytes[3]]))
            | (u32::from(bytes[4]) << 16)
            | (u32::from(bytes[7]) << 24);
        let flags = bytes[6] >> 4;
        let effective_limit = if flags & 0x08 != 0 {
            (raw_limit << 12) | 0x0fff
        } else {
            raw_limit
        };
        Self { base, effective_limit, access: bytes[5], flags }
    }

    fn present(self) -> bool { self.access & 0x80 != 0 }
    fn dpl(self) -> u8 { (self.access >> 5) & 3 }
    fn is_code_or_data(self) -> bool { self.access & 0x10 != 0 }
    fn executable(self) -> bool { self.is_code_or_data() && self.access & 0x08 != 0 }
    fn readable(self) -> bool { self.executable() && self.access & 0x02 != 0 }
    fn writable(self) -> bool { self.is_code_or_data() && !self.executable() && self.access & 0x02 != 0 }
    fn default_32_bit(self) -> bool { self.flags & 0x04 != 0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SegmentCache {
    selector: u16,
    descriptor: SegmentDescriptor,
    valid: bool,
}

impl SegmentCache {
    fn flat_code() -> Self {
        Self {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode([0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]),
            valid: true,
        }
    }

    fn flat_data(selector: u16) -> Self {
        Self {
            selector,
            descriptor: SegmentDescriptor::decode([0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]),
            valid: true,
        }
    }

    fn check(self, offset: u32, width: usize, write: bool, execute: bool) -> Result<u32, String> {
        if !self.valid || !self.descriptor.present() {
            return Err("invalid or not-present segment cache".into());
        }
        if execute && !self.descriptor.executable() {
            return Err("instruction fetch through non-code segment".into());
        }
        if write && !self.descriptor.writable() {
            return Err("write through non-writable segment".into());
        }
        let last = offset.checked_add(u32::try_from(width.saturating_sub(1)).map_err(|_| "segment access width overflow")?)
            .ok_or("segment offset overflow")?;
        let expand_down = !self.descriptor.executable()
            && self.descriptor.access & 0x04 != 0;
        if expand_down {
            let upper = if self.descriptor.default_32_bit() { u32::MAX } else { 0xffff };
            if offset <= self.descriptor.effective_limit || last > upper {
                return Err(format!("expand-down segment limit violation: offset={offset:#x} width={width:#x} lower={:#x} upper={upper:#x}", self.descriptor.effective_limit));
            }
        } else if last > self.descriptor.effective_limit {
            return Err(format!("segment limit violation: offset={offset:#x} width={width:#x} limit={:#x}", self.descriptor.effective_limit));
        }
        self.descriptor.base.checked_add(offset).ok_or_else(|| "segment linear address overflow".into())
    }

    fn check_guest(
        self,
        offset: u32,
        width: usize,
        write: bool,
        execute: bool,
        stack: bool,
    ) -> Result<u32, GuestFault> {
        let selector_error = u32::from(self.selector & 0xfffc);
        if !self.valid {
            return Err(if stack {
                GuestFault::StackSegment(selector_error)
            } else {
                GuestFault::GeneralProtection(selector_error)
            });
        }
        if !self.descriptor.present() {
            return Err(if stack {
                GuestFault::StackSegment(selector_error)
            } else {
                GuestFault::SegmentNotPresent(selector_error)
            });
        }
        if execute && !self.descriptor.executable() {
            return Err(GuestFault::GeneralProtection(selector_error));
        }
        if !write && !execute && self.descriptor.executable() && !self.descriptor.readable() {
            return Err(GuestFault::GeneralProtection(selector_error));
        }
        if write && !self.descriptor.writable() {
            return Err(if stack {
                GuestFault::StackSegment(0)
            } else {
                GuestFault::GeneralProtection(selector_error)
            });
        }
        let width = u32::try_from(width.saturating_sub(1))
            .map_err(|_| if stack { GuestFault::StackSegment(0) } else { GuestFault::GeneralProtection(0) })?;
        let last = offset.checked_add(width)
            .ok_or(if stack { GuestFault::StackSegment(0) } else { GuestFault::GeneralProtection(0) })?;
        let expand_down = !self.descriptor.executable()
            && self.descriptor.access & 0x04 != 0;
        if expand_down {
            let upper = if self.descriptor.default_32_bit() { u32::MAX } else { 0xffff };
            if offset <= self.descriptor.effective_limit || last > upper {
                return Err(if stack { GuestFault::StackSegment(0) } else { GuestFault::GeneralProtection(0) });
            }
        } else if last > self.descriptor.effective_limit {
            return Err(if stack { GuestFault::StackSegment(0) } else { GuestFault::GeneralProtection(0) });
        }
        let linear = self.descriptor.base.checked_add(offset)
            .ok_or(if stack { GuestFault::StackSegment(0) } else { GuestFault::GeneralProtection(0) })?;
        self.descriptor.base.checked_add(last)
            .ok_or(if stack { GuestFault::StackSegment(0) } else { GuestFault::GeneralProtection(0) })?;
        Ok(linear)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegmentLoadKind {
    Data,
    Stack,
    Code,
}

fn validate_segment_load(
    selector: u16,
    descriptor: SegmentDescriptor,
    cpl: u8,
    kind: SegmentLoadKind,
) -> Result<(), String> {
    if selector & 0xfffc == 0 {
        return match kind {
            SegmentLoadKind::Data => Ok(()),
            SegmentLoadKind::Stack => Err("null selector cannot be loaded into SS".into()),
            SegmentLoadKind::Code => Err("null selector cannot be loaded into CS".into()),
        };
    }
    if !descriptor.present() {
        return Err("segment not present (#NP/#SS)".into());
    }
    if !descriptor.is_code_or_data() {
        return Err("system descriptor cannot be loaded as a segment".into());
    }
    let rpl = (selector & 3) as u8;
    match kind {
        SegmentLoadKind::Stack => {
            if descriptor.executable() || !descriptor.writable() {
                return Err("SS requires writable data segment".into());
            }
            if descriptor.dpl() != cpl || rpl != cpl {
                return Err("SS selector RPL and descriptor DPL must equal CPL".into());
            }
        }
        SegmentLoadKind::Data => {
            if descriptor.executable() && !descriptor.readable() {
                return Err("unreadable code segment cannot be loaded as data".into());
            }
            let conforming_code = descriptor.executable() && descriptor.access & 0x04 != 0;
            if (conforming_code && descriptor.dpl() > cpl)
                || (!conforming_code && cpl.max(rpl) > descriptor.dpl())
            {
                return Err("data segment privilege check failed (#GP)".into());
            }
        }
        SegmentLoadKind::Code => {
            if !descriptor.executable() {
                return Err("CS requires executable code segment".into());
            }
            let conforming = descriptor.access & 0x04 != 0;
            if conforming {
                if descriptor.dpl() > cpl {
                    return Err("conforming code DPL exceeds CPL".into());
                }
            } else if descriptor.dpl() != cpl || rpl > cpl {
                return Err("non-conforming code privilege check failed (#GP)".into());
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TaskRegister {
    selector: u16,
    base: u32,
    limit: u32,
    kind: TssDescriptorKind,
    valid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct LocalDescriptorTableRegister {
    selector: u16,
    base: u32,
    limit: u32,
    valid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TaskSwitchPlan {
    reason: TaskSwitchReason,
    outgoing_descriptor: TssDescriptor,
    outgoing_state: TaskState32,
    outgoing_state16: Option<TaskState16>,
    incoming_descriptor: TssDescriptor,
}

struct IncomingTaskSegments {
    ldtr: LocalDescriptorTableRegister,
    es: SegmentCache,
    cs: SegmentCache,
    ss: SegmentCache,
    ds: SegmentCache,
    fs: SegmentCache,
    gs: SegmentCache,
    cpl: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct DescriptorTableRegister {
    base: u32,
    limit: u16,
}

impl DescriptorTableRegister {
    fn decode(bytes: [u8; 6]) -> Self {
        Self {
            limit: u16::from_le_bytes([bytes[0], bytes[1]]),
            base: u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]),
        }
    }

    fn encode(self) -> [u8; 6] {
        let mut bytes = [0; 6];
        bytes[..2].copy_from_slice(&self.limit.to_le_bytes());
        bytes[2..].copy_from_slice(&self.base.to_le_bytes());
        bytes
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FpuTag {
    Valid = 0,
    Zero = 1,
    Special = 2,
    Empty = 3,
}

impl FpuTag {
    fn classify(value: f64) -> Self {
        if value == 0.0 {
            Self::Zero
        } else if value.is_finite() {
            Self::Valid
        } else {
            Self::Special
        }
    }
}

struct FpuState {
    regs: [f64; 8],
    tags: [FpuTag; 8],
    top: u8,
    depth: u8,
    control_word: u16,
    status_word: u16,
    instruction_pointer: u32,
    instruction_selector: u16,
    opcode: u16,
    data_pointer: u32,
    data_selector: u16,
}

impl Default for FpuState {
    fn default() -> Self {
        Self {
            regs: [0.0; 8],
            tags: [FpuTag::Empty; 8],
            top: 0,
            depth: 0,
            control_word: 0x037f,
            status_word: 0,
            instruction_pointer: 0,
            instruction_selector: 0,
            opcode: 0,
            data_pointer: 0,
            data_selector: 0,
        }
    }
}

impl FpuState {
    fn st_index(&self, index: u8) -> Result<usize, String> {
        if index >= self.depth {
            return Err(format!(
                "x87 stack underflow reading ST({index}), depth {}",
                self.depth
            ));
        }
        Ok((usize::from(self.top) + usize::from(index)) & 7)
    }

    fn get(&self, index: u8) -> Result<f64, String> {
        let physical = self.st_index(index)?;
        if self.tags[physical] == FpuTag::Empty {
            return Err(format!("x87 stack underflow reading empty physical register {physical}"));
        }
        Ok(self.regs[physical])
    }

    fn set(&mut self, index: u8, value: f64) -> Result<(), String> {
        let physical = self.st_index(index)?;
        self.regs[physical] = value;
        self.tags[physical] = FpuTag::classify(value);
        Ok(())
    }

    fn raise_stack_fault(&mut self, overflow: bool) {
        // x87 invalid-operation and stack-fault status bits. C1 distinguishes
        // overflow (1) from underflow (0); ES/B are set when invalid is unmasked.
        self.status_word |= 1 << 0;
        self.status_word |= 1 << 6;
        if overflow {
            self.status_word |= 1 << 9;
        } else {
            self.status_word &= !(1 << 9);
        }
        if self.control_word & 1 == 0 {
            self.status_word |= (1 << 7) | (1 << 15);
        }
    }

    fn push(&mut self, value: f64) -> Result<(), String> {
        if self.depth >= 8 {
            self.raise_stack_fault(true);
            return Err("x87 stack overflow".into());
        }
        self.top = (self.top + 7) & 7;
        self.regs[usize::from(self.top)] = value;
        self.tags[usize::from(self.top)] = FpuTag::classify(value);
        self.depth += 1;
        self.update_top();
        Ok(())
    }

    fn pop(&mut self) -> Result<f64, String> {
        if self.depth == 0 {
            self.raise_stack_fault(false);
            return Err("x87 stack underflow".into());
        }
        let value = self.regs[usize::from(self.top)];
        self.tags[usize::from(self.top)] = FpuTag::Empty;
        self.depth -= 1;
        self.top = (self.top + 1) & 7;
        self.update_top();
        Ok(value)
    }

    // Convert between the x87 80-bit memory encoding and the current
    // host-side f64 register representation. This preserves the full 80-bit
    // payload on stores only to the extent representable by f64; it is not an
    // 80-bit internal arithmetic implementation.
    fn decode_packed_bcd(bytes: [u8; 10]) -> Result<f64, String> {
        let mut value = 0.0f64;
        let mut place = 1.0f64;
        for byte in bytes.iter().take(9) {
            let low = byte & 0x0f;
            let high = byte >> 4;
            if low > 9 || high > 9 {
                return Err("invalid packed-BCD digit: x87 invalid-operation required".into());
            }
            value += f64::from(low) * place;
            place *= 10.0;
            value += f64::from(high) * place;
            place *= 10.0;
        }
        if bytes[9] & 0x7f != 0 {
            return Err("invalid packed-BCD sign/reserved bits: x87 invalid-operation required".into());
        }
        Ok(if bytes[9] & 0x80 != 0 { -value } else { value })
    }

    fn encode_packed_bcd(value: f64) -> Result<[u8; 10], String> {
        let rounded = value.abs().round_ties_even();
        if !rounded.is_finite() || rounded >= 1.0e18 {
            return Err("packed-BCD store overflow/indefinite result requires x87 exception handling".into());
        }
        let mut bytes = [0u8; 10];
        let mut digits = rounded as u64;
        for byte in bytes.iter_mut().take(9) {
            let low = (digits % 10) as u8;
            digits /= 10;
            let high = (digits % 10) as u8;
            digits /= 10;
            *byte = low | (high << 4);
        }
        if value.is_sign_negative() { bytes[9] = 0x80; }
        Ok(bytes)
    }

    fn decode_extended80(bytes: [u8; 10]) -> f64 {
        let significand = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
        let sign_exp = u16::from_le_bytes([bytes[8], bytes[9]]);
        let negative = sign_exp & 0x8000 != 0;
        let exponent = sign_exp & 0x7fff;
        let sign = if negative { -1.0 } else { 1.0 };
        if exponent == 0x7fff {
            return if significand == 0x8000_0000_0000_0000 {
                sign * f64::INFINITY
            } else {
                f64::NAN
            };
        }
        if exponent == 0 && significand == 0 {
            return if negative { -0.0 } else { 0.0 };
        }
        let unbiased = if exponent == 0 { 1 - 16383 } else { i32::from(exponent) - 16383 };
        let fraction = significand as f64 / 9_223_372_036_854_775_808.0;
        sign * fraction * 2.0_f64.powi(unbiased)
    }

    fn encode_extended80(value: f64) -> [u8; 10] {
        let negative = value.is_sign_negative();
        let sign_bit = if negative { 0x8000u16 } else { 0 };
        let abs = value.abs();
        let (significand, exponent) = if abs.is_nan() {
            (0xc000_0000_0000_0000u64, 0x7fff)
        } else if abs.is_infinite() {
            (0x8000_0000_0000_0000u64, 0x7fff)
        } else if abs == 0.0 {
            (0, 0)
        } else {
            let bits = abs.to_bits();
            let exp64 = ((bits >> 52) & 0x7ff) as i32;
            let frac = bits & ((1u64 << 52) - 1);
            if exp64 == 0 {
                let scaled = abs * 2.0_f64.powi(16382);
                let sig = (scaled * 9_223_372_036_854_775_808.0) as u64;
                (sig, 0)
            } else {
                let unbiased = exp64 - 1023;
                let sig = (1u64 << 63) | (frac << 11);
                (sig, (unbiased + 16383) as u16)
            }
        };
        let mut bytes = [0u8; 10];
        bytes[..8].copy_from_slice(&significand.to_le_bytes());
        bytes[8..10].copy_from_slice(&(sign_bit | exponent).to_le_bytes());
        bytes
    }

    fn load_tag_word(&mut self, word: u16) {
        for index in 0..8 {
            let tag = (word >> (index * 2)) & 3;
            self.tags[index] = match tag {
                0 => FpuTag::Valid,
                1 => FpuTag::Zero,
                2 => FpuTag::Special,
                _ => FpuTag::Empty,
            };
        }
        self.depth = self.tags.iter().filter(|tag| **tag != FpuTag::Empty).count() as u8;
    }

    fn environment_size(operand_override: bool) -> usize {
        if operand_override { 14 } else { 28 }
    }

    fn encode_environment(&self, operand_override: bool) -> Vec<u8> {
        let mut bytes = vec![0u8; Self::environment_size(operand_override)];
        if operand_override {
            bytes[0..2].copy_from_slice(&self.control_word.to_le_bytes());
            bytes[2..4].copy_from_slice(&self.status_word.to_le_bytes());
            bytes[4..6].copy_from_slice(&self.tag_word().to_le_bytes());
            bytes[6..8].copy_from_slice(&(self.instruction_pointer as u16).to_le_bytes());
            bytes[8..10].copy_from_slice(&self.instruction_selector.to_le_bytes());
            bytes[10..12].copy_from_slice(&(self.data_pointer as u16).to_le_bytes());
            bytes[12..14].copy_from_slice(&self.data_selector.to_le_bytes());
        } else {
            bytes[0..4].copy_from_slice(&u32::from(self.control_word).to_le_bytes());
            bytes[4..8].copy_from_slice(&u32::from(self.status_word).to_le_bytes());
            bytes[8..12].copy_from_slice(&u32::from(self.tag_word()).to_le_bytes());
            bytes[12..16].copy_from_slice(&self.instruction_pointer.to_le_bytes());
            bytes[16..20].copy_from_slice(&(u32::from(self.instruction_selector) | (u32::from(self.opcode & 0x07ff) << 16)).to_le_bytes());
            bytes[20..24].copy_from_slice(&self.data_pointer.to_le_bytes());
            bytes[24..28].copy_from_slice(&u32::from(self.data_selector).to_le_bytes());
        }
        bytes
    }

    fn decode_environment(&mut self, bytes: &[u8], operand_override: bool) -> Result<(), String> {
        let expected = Self::environment_size(operand_override);
        if bytes.len() != expected {
            return Err("invalid x87 environment size".into());
        }
        if operand_override {
            self.control_word = u16::from_le_bytes([bytes[0], bytes[1]]);
            self.status_word = u16::from_le_bytes([bytes[2], bytes[3]]);
            self.load_tag_word(u16::from_le_bytes([bytes[4], bytes[5]]));
            self.instruction_pointer = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
            self.instruction_selector = u16::from_le_bytes([bytes[8], bytes[9]]);
            self.opcode = 0;
            self.data_pointer = u32::from(u16::from_le_bytes([bytes[10], bytes[11]]));
            self.data_selector = u16::from_le_bytes([bytes[12], bytes[13]]);
        } else {
            self.control_word = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as u16;
            self.status_word = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as u16;
            self.load_tag_word(u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as u16);
            self.instruction_pointer = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
            let selector_opcode = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
            self.instruction_selector = selector_opcode as u16;
            self.opcode = (selector_opcode >> 16) as u16;
            self.data_pointer = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
            self.data_selector = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as u16;
        }
        self.top = ((self.status_word >> 11) & 7) as u8;
        Ok(())
    }

    fn tag_word(&self) -> u16 {
        self.tags.iter().enumerate().fold(0u16, |word, (index, tag)| {
            word | ((*tag as u16) << (index * 2))
        })
    }

    fn update_top(&mut self) {
        self.status_word = (self.status_word & !(7 << 11)) | (u16::from(self.top & 7) << 11);
    }

    fn set_compare(&mut self, ordering: Option<std::cmp::Ordering>) {
        let mut status = self.status_word & !((1 << 8) | (1 << 9) | (1 << 10) | (1 << 14));
        match ordering {
            None => {
                status |= (1 << 8) | (1 << 10) | (1 << 14);
            }
            Some(std::cmp::Ordering::Greater) => {}
            Some(std::cmp::Ordering::Less) => status |= 1 << 8,
            Some(std::cmp::Ordering::Equal) => status |= 1 << 14,
        }
        self.status_word = status;
    }

    fn round_for_store(&self, value: f64) -> i64 {
        let rounded = match (self.control_word >> 10) & 3 {
            0 => value.round_ties_even(),
            1 => value.floor(),
            2 => value.ceil(),
            _ => value.trunc(),
        };
        rounded as i64
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowPhase {
    Start,
    AfterHook,
    AfterNcCreate,
    AfterCreate,
}

#[derive(Debug)]
struct WindowCreationState {
    hwnd: u32,
    create_struct: u32,
    phase: WindowPhase,
    hook: Option<(u32, Vec<u32>)>,
}

#[derive(Debug)]
struct PendingGuestCallbacks {
    return_address: u32,
    cleanup_bytes: u32,
    callbacks: Vec<(u32, Vec<u32>)>,
    next_index: usize,
    final_eax: Option<u32>,
    window_creation: Option<WindowCreationState>,
}

/// Typed architectural faults raised by guest instruction semantics.
/// Kept separate from host/runtime failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuestFault {
    DivideError,
    BoundRange,
    InvalidOpcode,
    GeneralProtection(u32),
    InvalidTss(u32),
    SegmentNotPresent(u32),
    StackSegment(u32),
    DeviceNotAvailable,
    PageFault(u32),
    DoubleFault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuestFaultClass {
    Benign,
    Contributory,
    PageFault,
    DoubleFault,
}

impl GuestFault {
    fn vector(self) -> u8 {
        match self {
            Self::DivideError => 0,
            Self::BoundRange => 5,
            Self::InvalidOpcode => 6,
            Self::GeneralProtection(_) => 13,
            Self::InvalidTss(_) => 10,
            Self::SegmentNotPresent(_) => 11,
            Self::StackSegment(_) => 12,
            Self::DeviceNotAvailable => 7,
            Self::PageFault(_) => 14,
            Self::DoubleFault => 8,
        }
    }

    fn error_code(self) -> Option<u32> {
        match self {
            Self::GeneralProtection(code)
            | Self::InvalidTss(code)
            | Self::SegmentNotPresent(code)
            | Self::StackSegment(code)
            | Self::PageFault(code) => Some(code),
            Self::DoubleFault => Some(0),
            Self::DivideError | Self::BoundRange | Self::InvalidOpcode | Self::DeviceNotAvailable => None,
        }
    }

    fn class(self) -> GuestFaultClass {
        match self {
            Self::GeneralProtection(_)
            | Self::InvalidTss(_)
            | Self::SegmentNotPresent(_)
            | Self::StackSegment(_) => GuestFaultClass::Contributory,
            Self::PageFault(_) => GuestFaultClass::PageFault,
            Self::DoubleFault => GuestFaultClass::DoubleFault,
            Self::DivideError | Self::BoundRange | Self::InvalidOpcode | Self::DeviceNotAvailable => GuestFaultClass::Benign,
        }
    }

    fn requires_double_fault(first: Self, second: Self) -> bool {
        use GuestFaultClass::{Contributory, PageFault};
        matches!(
            (first.class(), second.class()),
            (Contributory, Contributory | PageFault) | (PageFault, Contributory | PageFault)
        )
    }
}

struct Cpu {
    pub state: CpuState,
    pending_guest_fault: Option<GuestFault>,
    pending_task_debug_trap: bool,
    /// Number of following instructions protected by STI/MOV-SS interrupt shadow.
    interrupt_shadow: u8,
    /// One queued maskable external interrupt vector.
    pending_external_interrupt: Option<u8>,
    debug_registers: [u32; 8],
    debug_access_active: bool,
    pending_data_debug_hits: u8,
    io_ports: Vec<u8>,
    memory: GuestMemory,
    stack_words: Vec<u32>,
    pending_callbacks: Vec<PendingGuestCallbacks>,
    fpu: FpuState,
    /// Flat-model CS base. Kept explicit so 16-bit near IP wraps within CS,
    /// rather than incorrectly truncating a linear EIP.
    cs_base: u32,
    gdtr: DescriptorTableRegister,
    idtr: DescriptorTableRegister,
    ldtr: LocalDescriptorTableRegister,
    tr: TaskRegister,
    cr0: u32,
    cr2: u32,
    cr3: u32,
    cr4: u32,
    cs: SegmentCache,
    ds: SegmentCache,
    es: SegmentCache,
    ss: SegmentCache,
    fs: SegmentCache,
    gs: SegmentCache,
    active_segment_override: Option<u8>,
    tsc: u64,
    pub instructions_executed: usize,
}

impl Cpu {
    pub fn new(mapped: &MappedImage, stack_top: u32) -> Result<Self, String> {
        Self::new_with_command_line(mapped, stack_top, r"C:\Recoil\Recoil.exe")
    }

    pub fn new_with_command_line(
        mapped: &MappedImage,
        stack_top: u32,
        command_line: &str,
    ) -> Result<Self, String> {
        mapped.read_executable_va(mapped.entrypoint_va, 1)?;
        Ok(Self {
            state: CpuState::at_entrypoint(mapped, stack_top),
            pending_guest_fault: None,
            pending_task_debug_trap: false,
            interrupt_shadow: 0,
            pending_external_interrupt: None,
            debug_registers: [0, 0, 0, 0, 0, 0, 0xffff_0ff0, 0x0000_0400],
            debug_access_active: false,
            pending_data_debug_hits: 0,
            io_ports: vec![0; 0x1_0000],
            memory: GuestMemory::new(stack_top, command_line)?,
            stack_words: Vec::new(),
            pending_callbacks: Vec::new(),
            fpu: FpuState::default(),
            cs_base: 0,
            gdtr: DescriptorTableRegister::default(),
            idtr: DescriptorTableRegister::default(),
            ldtr: LocalDescriptorTableRegister::default(),
            tr: TaskRegister::default(),
            // Enter protected mode with paging disabled; CR3 is not initialized yet.
            cr0: 0x0000_0011,
            cr2: 0,
            cr3: 0,
            cr4: 0,
            cs: SegmentCache::flat_code(),
            ds: SegmentCache::flat_data(0x10),
            es: SegmentCache::flat_data(0x10),
            ss: SegmentCache::flat_data(0x10),
            fs: {
                let mut cache = SegmentCache::flat_data(0x30);
                cache.descriptor.base = TEB_BASE;
                cache
            },
            gs: SegmentCache::flat_data(0x38),
            active_segment_override: None,
            tsc: 0,
            instructions_executed: 0,
        })
    }

    fn vm86_segment_cache(selector: u16, executable: bool) -> SegmentCache {
        SegmentCache {
            selector,
            descriptor: SegmentDescriptor {
                base: u32::from(selector) << 4,
                effective_limit: 0xffff,
                access: if executable { 0xfb } else { 0xf3 },
                flags: 0,
            },
            valid: true,
        }
    }

    fn current_cpl(&self) -> u8 {
        if self.state.eflags & (1 << 17) != 0 {
            3 // VM86 always executes at virtual CPL 3.
        } else {
            (self.cs.selector & 3) as u8
        }
    }

    fn segment_selector(&self, index: u8) -> Result<u16, String> {
        match index {
            0 => Ok(self.es.selector),
            1 => Ok(self.cs.selector),
            2 => Ok(self.ss.selector),
            3 => Ok(self.ds.selector),
            4 => Ok(self.fs.selector),
            5 => Ok(self.gs.selector),
            _ => Err(format!("invalid segment register index {index}")),
        }
    }

    fn mark_descriptor_accessed(
        &mut self,
        mapped: &mut MappedImage,
        descriptor_address: u32,
        descriptor: &mut SegmentDescriptor,
    ) -> Result<(), String> {
        if descriptor.access & 1 == 0 {
            descriptor.access |= 1;
            let access_address = descriptor_address.checked_add(5).ok_or("descriptor access-byte address overflow")?;
            self.write_system_mem(mapped, access_address, 1, u32::from(descriptor.access))?;
        }
        Ok(())
    }

    fn read_selector_descriptor(
        &mut self,
        selector: u16,
        mapped: &mut MappedImage,
    ) -> Result<(SegmentDescriptor, u32), String> {
        if selector & 0xfffc == 0 {
            return Err("null selector has no descriptor".into());
        }
        let offset = u32::from(selector & 0xfff8);
        let (base, limit, table_name) = if selector & 4 == 0 {
            (self.gdtr.base, u32::from(self.gdtr.limit), "GDT")
        } else {
            if !self.ldtr.valid {
                return Err("LDT selector used while LDTR is invalid (#GP)".into());
            }
            (self.ldtr.base, self.ldtr.limit, "LDT")
        };
        if offset.checked_add(7).ok_or("selector descriptor offset overflow")? > limit {
            return Err(format!("{table_name} selector exceeds table limit (#GP)"));
        }
        let address = base.checked_add(offset).ok_or("selector descriptor address overflow")?;
        address.checked_add(7).ok_or("selector descriptor address overflow")?;
        let high_address = address.checked_add(4).ok_or("selector descriptor address overflow")?;
        let low = self.read_system_mem(mapped, address, 4)?.to_le_bytes();
        let high = self.read_system_mem(mapped, high_address, 4)?.to_le_bytes();
        Ok((SegmentDescriptor::decode([
            low[0], low[1], low[2], low[3], high[0], high[1], high[2], high[3],
        ]), address))
    }

    fn read_task_selector_descriptor(
        &mut self,
        selector: u16,
        mapped: &mut MappedImage,
        incoming_ldtr: LocalDescriptorTableRegister,
        invalid_fault: GuestFault,
    ) -> Result<(SegmentDescriptor, u32), String> {
        if selector & 0xfffc == 0 {
            return self.raise_guest_fault(
                invalid_fault,
                "null selector has no incoming task descriptor (#TS)",
            );
        }
        let offset = u32::from(selector & 0xfff8);
        let (base, limit) = if selector & 4 == 0 {
            (self.gdtr.base, u32::from(self.gdtr.limit))
        } else if incoming_ldtr.valid {
            (incoming_ldtr.base, incoming_ldtr.limit)
        } else {
            return self.raise_guest_fault(
                invalid_fault,
                "incoming selector references an invalid LDT (#TS)",
            );
        };
        if offset.checked_add(7).is_none_or(|end| end > limit) {
            return self.raise_guest_fault(
                invalid_fault,
                "incoming selector exceeds descriptor-table limit (#TS)",
            );
        }
        let address = match base.checked_add(offset) {
            Some(address) if address.checked_add(7).is_some() => address,
            _ => return self.raise_guest_fault(
                invalid_fault,
                "incoming selector descriptor address overflows (#TS)",
            ),
        };
        let low = match self.read_system_mem(mapped, address, 4) {
            Ok(value) => value.to_le_bytes(),
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(invalid_fault);
                }
                return Err(error);
            }
        };
        let high = match self.read_system_mem(mapped, address + 4, 4) {
            Ok(value) => value.to_le_bytes(),
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(invalid_fault);
                }
                return Err(error);
            }
        };
        Ok((SegmentDescriptor::decode([
            low[0], low[1], low[2], low[3], high[0], high[1], high[2], high[3],
        ]), address))
    }

    fn validate_incoming_data_segment(
        &mut self,
        mapped: &mut MappedImage,
        selector: u16,
        incoming_ldtr: LocalDescriptorTableRegister,
        cpl: u8,
    ) -> Result<SegmentCache, String> {
        if selector & 0xfffc == 0 {
            return Ok(SegmentCache {
                selector,
                descriptor: SegmentDescriptor::decode([0; 8]),
                valid: false,
            });
        }
        let error_code = u32::from(selector & 0xfffc);
        let (mut descriptor, descriptor_address) = self.read_task_selector_descriptor(
            selector, mapped, incoming_ldtr, GuestFault::GeneralProtection(error_code),
        )?;
        if !descriptor.is_code_or_data()
            || (descriptor.executable() && descriptor.access & 0x02 == 0)
        {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(error_code),
                "incoming data segment is not readable (#GP)",
            );
        }
        if !descriptor.present() {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(error_code),
                "incoming data segment is not present (#NP)",
            );
        }
        let conforming_code = descriptor.executable() && descriptor.access & 0x04 != 0;
        if (!conforming_code && descriptor.dpl() < cpl)
            || (conforming_code && descriptor.dpl() > cpl)
        {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(error_code),
                "incoming data segment privilege check failed (#GP)",
            );
        }
        self.mark_descriptor_accessed(mapped, descriptor_address, &mut descriptor)?;
        Ok(SegmentCache { selector, descriptor, valid: true })
    }

    /// Validate incoming task selectors after the architectural task-switch
    /// commit point; faults from this phase belong to the incoming task.
    fn validate_incoming_task_segments(
        &mut self,
        mapped: &mut MappedImage,
        task: IncomingTaskState32,
    ) -> Result<IncomingTaskSegments, String> {
        let ldtr_selector = task.ldtr;
        let incoming_ldtr = if ldtr_selector & 0xfffc == 0 {
            LocalDescriptorTableRegister::default()
        } else {
            let error_code = u32::from(ldtr_selector & 0xfffc);
            if ldtr_selector & 4 != 0 {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(error_code),
                    "incoming LDTR selector must reference the GDT (#TS)",
                );
            }
            let offset = u32::from(ldtr_selector & 0xfff8);
            if offset.checked_add(7).is_none_or(|end| end > u32::from(self.gdtr.limit)) {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(error_code),
                    "incoming LDTR selector exceeds GDTR limit (#TS)",
                );
            }
            let (descriptor, _) = match self.read_selector_descriptor(ldtr_selector, mapped) {
                Ok(value) => value,
                Err(error) => {
                    if self.pending_guest_fault.is_none() {
                        self.pending_guest_fault = Some(GuestFault::InvalidTss(error_code));
                    }
                    return Err(error);
                }
            };
            if descriptor.is_code_or_data() || descriptor.access & 0x0f != 0x02 {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(error_code),
                    "incoming LDTR does not reference an LDT descriptor (#TS)",
                );
            }
            if !descriptor.present() {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(error_code),
                    "incoming LDT descriptor is not present (#TS)",
                );
            }
            LocalDescriptorTableRegister {
                selector: ldtr_selector,
                base: descriptor.base,
                limit: descriptor.effective_limit,
                valid: true,
            }
        };
        // The incoming LDTR is established before validating incoming segments.
        self.ldtr = incoming_ldtr;

        if task.eflags & (1 << 17) != 0 {
            // In a VM86 task the TSS segment selectors are real-mode segment
            // values, not protected-mode descriptor selectors.
            let es = Self::vm86_segment_cache(task.es, false);
            let cs = Self::vm86_segment_cache(task.cs, true);
            let ss = Self::vm86_segment_cache(task.ss, false);
            let ds = Self::vm86_segment_cache(task.ds, false);
            let fs = Self::vm86_segment_cache(task.fs, false);
            let gs = Self::vm86_segment_cache(task.gs, false);
            self.es = es;
            self.cs = cs;
            self.ss = ss;
            self.ds = ds;
            self.fs = fs;
            self.gs = gs;
            return Ok(IncomingTaskSegments {
                ldtr: incoming_ldtr, es, cs, ss, ds, fs, gs, cpl: 3,
            });
        }

        let cs_error = u32::from(task.cs & 0xfffc);
        let (mut cs_descriptor, cs_address) = self.read_task_selector_descriptor(
            task.cs, mapped, incoming_ldtr, GuestFault::InvalidTss(cs_error),
        )?;
        let cpl = (task.cs & 3) as u8;
        if !cs_descriptor.is_code_or_data() || !cs_descriptor.executable() {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(cs_error),
                "incoming CS is not a code-segment descriptor (#TS)",
            );
        }
        if !cs_descriptor.present() {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(cs_error),
                "incoming CS is not present (#NP)",
            );
        }
        let conforming = cs_descriptor.access & 0x04 != 0;
        if (conforming && cs_descriptor.dpl() > cpl)
            || (!conforming && cs_descriptor.dpl() != cpl)
        {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(cs_error),
                "incoming CS privilege does not match task CPL (#TS)",
            );
        }
        self.mark_descriptor_accessed(mapped, cs_address, &mut cs_descriptor)?;
        let cs_cache = SegmentCache { selector: task.cs, descriptor: cs_descriptor, valid: true };
        self.cs = cs_cache;
        self.cs_base = cs_cache.descriptor.base;

        let ss_error = u32::from(task.ss & 0xfffc);
        let (mut ss_descriptor, ss_address) = self.read_task_selector_descriptor(
            task.ss, mapped, incoming_ldtr, GuestFault::GeneralProtection(ss_error),
        )?;
        if !ss_descriptor.is_code_or_data() || ss_descriptor.executable() || !ss_descriptor.writable() {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(ss_error),
                "incoming SS is not a writable data segment (#GP)",
            );
        }
        if !ss_descriptor.present() {
            return self.raise_guest_fault(
                GuestFault::StackSegment(ss_error),
                "incoming SS is not present (#SS)",
            );
        }
        if ss_descriptor.dpl() != cpl {
            return self.raise_guest_fault(
                GuestFault::StackSegment(ss_error),
                "incoming SS DPL does not match the new CPL (#SS)",
            );
        }
        if (task.ss & 3) as u8 != cpl {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(ss_error),
                "incoming SS selector RPL does not match the new CPL (#GP)",
            );
        }
        self.mark_descriptor_accessed(mapped, ss_address, &mut ss_descriptor)?;
        let ss_cache = SegmentCache { selector: task.ss, descriptor: ss_descriptor, valid: true };
        self.ss = ss_cache;

        let ds = self.validate_incoming_data_segment(mapped, task.ds, incoming_ldtr, cpl)?;
        self.ds = ds;
        let es = self.validate_incoming_data_segment(mapped, task.es, incoming_ldtr, cpl)?;
        self.es = es;
        let fs = self.validate_incoming_data_segment(mapped, task.fs, incoming_ldtr, cpl)?;
        self.fs = fs;
        self.state.fs_base = if fs.valid { fs.descriptor.base } else { 0 };
        let gs = self.validate_incoming_data_segment(mapped, task.gs, incoming_ldtr, cpl)?;
        self.gs = gs;

        Ok(IncomingTaskSegments {
            ldtr: incoming_ldtr,
            es,
            cs: SegmentCache { selector: task.cs, descriptor: cs_descriptor, valid: true },
            ss: SegmentCache { selector: task.ss, descriptor: ss_descriptor, valid: true },
            ds,
            fs,
            gs,
            cpl,
        })
    }

    /// Read the ring-specific stack pair from the active 16-bit or 32-bit TSS.
    /// The caller still validates SS and preflights the complete frame.
    fn tss_privilege_stack(
        &mut self,
        mapped: &mut MappedImage,
        target_cpl: u8,
    ) -> Result<(u32, u16), String> {
        if target_cpl > 2 {
            return Err(format!("invalid TSS privilege stack level {target_cpl}"));
        }
        if !self.tr.valid {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
            return Err("privilege transition requires a valid task register (#TS)".into());
        }
        if self.tr.kind == TssDescriptorKind::Busy16 {
            let sp_offset = 2u32 + u32::from(target_cpl) * 4;
            let ss_offset = sp_offset + 2;
            if self.tr.limit < ss_offset + 1 {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                return Err(format!(
                    "active 16-bit TSS limit {:#x} does not cover SP{target_cpl}/SS{target_cpl} (#TS)",
                    self.tr.limit
                ));
            }
            let sp_address = self.tr.base.checked_add(sp_offset).ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                "TSS SP field address overflow (#TS)".to_string()
            })?;
            let ss_address = self.tr.base.checked_add(ss_offset).ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                "TSS SS field address overflow (#TS)".to_string()
            })?;
            let sp = match self.read_system_mem(mapped, sp_address, 2) {
                Ok(value) => value as u16,
                Err(error) => {
                    if self.pending_guest_fault.is_none() {
                        self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                    }
                    return Err(error);
                }
            };
            let ss = match self.read_system_mem(mapped, ss_address, 2) {
                Ok(value) => value as u16,
                Err(error) => {
                    if self.pending_guest_fault.is_none() {
                        self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                    }
                    return Err(error);
                }
            };
            return Ok((u32::from(sp), ss));
        }
        if self.tr.kind != TssDescriptorKind::Busy32 {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
            return Err("active task register does not reference a busy TSS (#TS)".into());
        }
        let esp_offset = 4u32 + u32::from(target_cpl) * 8;
        let ss_offset = esp_offset + 4;
        if self.tr.limit < ss_offset + 1 {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
            return Err(format!(
                "active 32-bit TSS limit {:#x} does not cover ESP{target_cpl}/SS{target_cpl} (#TS)",
                self.tr.limit
            ));
        }
        let esp_address = match self.tr.base.checked_add(esp_offset) {
            Some(address) => address,
            None => {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                return Err("TSS ESP field address overflow (#TS)".into());
            }
        };
        let ss_address = match self.tr.base.checked_add(ss_offset) {
            Some(address) => address,
            None => {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                return Err("TSS SS field address overflow (#TS)".into());
            }
        };
        let esp = match self.read_system_mem(mapped, esp_address, 4) {
            Ok(value) => value,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                }
                return Err(error);
            }
        };
        let ss = match self.read_system_mem(mapped, ss_address, 2) {
            Ok(value) => value as u16,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)));
                }
                return Err(error);
            }
        };
        Ok((esp, ss))
    }

    /// Probe the first dynamic field and final byte of an incoming 16-bit
    /// or 32-bit TSS after the outgoing save but before the TR/BUSY commit
    /// point. For a 32-bit TSS the first probe is the CR3 field.
    fn check_incoming_task_tss_readability(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
    ) -> Result<(), String> {
        let selector_error = u32::from(descriptor.selector & 0xfffc);
        let (first_offset, last_offset) = match descriptor.kind {
            TssDescriptorKind::Available16 | TssDescriptorKind::Busy16 =>
                (14u32, TaskState16::MIN_LIMIT),
            TssDescriptorKind::Available32 | TssDescriptorKind::Busy32 =>
                (28u32, (TaskState32::BYTE_LEN - 1) as u32),
        };
        let first = descriptor.base.checked_add(first_offset).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(selector_error));
            "incoming TSS first dynamic field address overflows (#TS)".to_string()
        })?;
        let last = descriptor.base.checked_add(last_offset).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(selector_error));
            "incoming TSS last-byte address overflows (#TS)".to_string()
        })?;
        for address in [first, last] {
            if let Err(error) = self.read_linear_bytes_for_access(mapped, address, 1, false, false) {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(selector_error));
                }
                return Err(error);
            }
        }
        Ok(())
    }

    /// Read incoming dynamic TSS fields after metadata commit, applying each
    /// successful register/selector load immediately. A later field fault is
    /// delivered in the partially loaded incoming task context.
    fn read_incoming_tss_field32(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        offset: u32,
        width: usize,
    ) -> Result<Vec<u8>, String> {
        let selector_error = u32::from(descriptor.selector & 0xfffc);
        let end = offset.checked_add(width.saturating_sub(1) as u32).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(selector_error));
            "incoming TSS field offset overflows (#TS)".to_string()
        })?;
        if end > descriptor.limit {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming TSS field exceeds the descriptor limit (#TS)",
            );
        }
        let address = descriptor.base.checked_add(offset).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(selector_error));
            "incoming TSS field address overflows (#TS)".to_string()
        })?;
        match self.read_linear_bytes_for_access(mapped, address, width, false, false) {
            Ok(bytes) => Ok(bytes),
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(selector_error));
                }
                Err(error)
            }
        }
    }

    fn read_incoming_tss_u16(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        offset: u32,
    ) -> Result<u16, String> {
        let bytes = self.read_incoming_tss_field32(mapped, descriptor, offset, 2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_incoming_tss_u32(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        offset: u32,
    ) -> Result<u32, String> {
        let bytes = self.read_incoming_tss_field32(mapped, descriptor, offset, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_incoming_task_state32(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        reason: TaskSwitchReason,
    ) -> Result<IncomingTaskState32, String> {
        let selector_error = u32::from(descriptor.selector & 0xfffc);
        if descriptor.kind != TssDescriptorKind::Busy32 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming TSS must be busy after task-switch commit (#TS)",
            );
        }
        if !descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(selector_error),
                "incoming TSS is not present (#NP)",
            );
        }
        if descriptor.limit < (TaskState32::BYTE_LEN - 1) as u32 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming 32-bit TSS limit is shorter than 104 bytes (#TS)",
            );
        }

        // Read only the dynamic fields, in architectural order. Do not fetch
        // CR3 until after incoming segment validation: a fault in a later
        // field must retain the register/selector loads already completed.
        let mut task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0,
            ebp: 0, esi: 0, edi: 0,
            es: 0, cs: 0, ss: 0, ds: 0, fs: 0, gs: 0,
            ldtr: 0, debug_trap: false, iomap_base: 104,
        };

        task.eip = self.read_incoming_tss_u32(mapped, descriptor, 32)?;
        self.state.eip = task.eip;
        task.eflags = self.read_incoming_tss_u32(mapped, descriptor, 36)?;
        self.state.eflags = Self::incoming_task_eflags(task.eflags, reason) | 0x2;

        task.eax = self.read_incoming_tss_u32(mapped, descriptor, 40)?;
        self.state.eax = task.eax;
        task.ecx = self.read_incoming_tss_u32(mapped, descriptor, 44)?;
        self.state.ecx = task.ecx;
        task.edx = self.read_incoming_tss_u32(mapped, descriptor, 48)?;
        self.state.edx = task.edx;
        task.ebx = self.read_incoming_tss_u32(mapped, descriptor, 52)?;
        self.state.ebx = task.ebx;
        task.esp = self.read_incoming_tss_u32(mapped, descriptor, 56)?;
        self.state.esp = task.esp;
        task.ebp = self.read_incoming_tss_u32(mapped, descriptor, 60)?;
        self.state.ebp = task.ebp;
        task.esi = self.read_incoming_tss_u32(mapped, descriptor, 64)?;
        self.state.esi = task.esi;
        task.edi = self.read_incoming_tss_u32(mapped, descriptor, 68)?;
        self.state.edi = task.edi;

        let invalid_cache = |selector| SegmentCache {
            selector,
            descriptor: SegmentDescriptor::decode([0; 8]),
            valid: false,
        };
        task.es = self.read_incoming_tss_u16(mapped, descriptor, 72)?;
        self.es = invalid_cache(task.es);
        task.cs = self.read_incoming_tss_u16(mapped, descriptor, 76)?;
        self.cs = invalid_cache(task.cs);
        self.cs_base = 0;
        task.ss = self.read_incoming_tss_u16(mapped, descriptor, 80)?;
        self.ss = invalid_cache(task.ss);
        task.ds = self.read_incoming_tss_u16(mapped, descriptor, 84)?;
        self.ds = invalid_cache(task.ds);
        task.fs = self.read_incoming_tss_u16(mapped, descriptor, 88)?;
        self.fs = invalid_cache(task.fs);
        self.state.fs_base = 0;
        task.gs = self.read_incoming_tss_u16(mapped, descriptor, 92)?;
        self.gs = invalid_cache(task.gs);
        task.ldtr = self.read_incoming_tss_u16(mapped, descriptor, 96)?;
        self.ldtr = LocalDescriptorTableRegister {
            selector: task.ldtr,
            ..LocalDescriptorTableRegister::default()
        };
        Ok(task)
    }

    fn write_task_state32(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        task: &TaskState32,
    ) -> Result<(), String> {
        if descriptor.kind != TssDescriptorKind::Busy32 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)),
                "saving a task requires the current busy 32-bit TSS (#TS)",
            );
        }
        if !descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(u32::from(descriptor.selector & 0xfffc)),
                "current task TSS is not present (#NP)",
            );
        }
        if descriptor.limit < (TaskState32::BYTE_LEN - 1) as u32 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)),
                "current 32-bit TSS limit does not cover the complete task image (#TS)",
            );
        }
        descriptor.base.checked_add((TaskState32::BYTE_LEN - 1) as u32)
            .ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)));
                "current 32-bit TSS image address overflows linear address space (#TS)".to_string()
            })?;
        // Save architecturally dynamic fields, including the LDTR selector,
        // in ascending TSS offset order. CR3, the I/O-map base, and reserved
        // bytes remain owned by the task image and must stay untouched.
        for (offset, width) in [
            (32usize, 4usize), // EIP
            (36, 4),           // EFLAGS
            (40, 4), (44, 4), (48, 4), (52, 4),
            (56, 4), (60, 4), (64, 4), (68, 4), // GPRs
            (72, 2), (76, 2), (80, 2), (84, 2), (88, 2), (92, 2), // segments
            (96, 2), // LDTR selector
        ] {
            let address = descriptor.base.checked_add(offset as u32).ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)));
                "outgoing TSS field address overflows (#TS)".to_string()
            })?;
            let bytes = &task.as_bytes()[offset..offset + width];
            if let Err(error) = self.write_linear_bytes_for_access(mapped, address, bytes, false) {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)));
                }
                return Err(error);
            }
        }
        Ok(())
    }

    fn write_task_state16(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        task: &TaskState16,
    ) -> Result<(), String> {
        if descriptor.kind != TssDescriptorKind::Busy16 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)),
                "saving a task requires the current busy 16-bit TSS (#TS)",
            );
        }
        if !descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(u32::from(descriptor.selector & 0xfffc)),
                "current 16-bit TSS is not present (#NP)",
            );
        }
        if descriptor.limit < TaskState16::MIN_LIMIT {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)),
                "current 16-bit TSS limit does not cover the complete task image (#TS)",
            );
        }
        descriptor.base.checked_add(TaskState16::MIN_LIMIT)
            .ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)));
                "current 16-bit TSS image address overflows linear address space (#TS)".to_string()
            })?;
        // Store the dynamic 16-bit task state, including the LDTR selector.
        // Backlink and privilege-stack pointers remain owned by the task image.
        for offset in [14usize, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42] {
            let address = descriptor.base.checked_add(offset as u32).ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)));
                "outgoing 16-bit TSS field address overflows (#TS)".to_string()
            })?;
            let bytes = &task.as_bytes()[offset..offset + 2];
            if let Err(error) = self.write_linear_bytes_for_access(mapped, address, bytes, false) {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(u32::from(descriptor.selector & 0xfffc)));
                }
                return Err(error);
            }
        }
        Ok(())
    }

    fn stage_current_task_state(
        &mut self,
        mapped: &mut MappedImage,
        saved_eip: u32,
    ) -> Result<(TssDescriptor, TaskState32, Option<TaskState16>), String> {
        if !self.tr.valid {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)),
                "cannot stage task state without a valid TR (#TS)",
            );
        }
        match self.tr.kind {
            TssDescriptorKind::Busy16 => {
                if self.tr.limit < TaskState16::MIN_LIMIT {
                    return self.raise_guest_fault(
                        GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)),
                        "current 16-bit TSS limit is below 0x2c (#TS)",
                    );
                }
                let descriptor = TssDescriptor {
                    selector: self.tr.selector, base: self.tr.base, limit: self.tr.limit,
                    dpl: 0, present: true, kind: TssDescriptorKind::Busy16,
                };
                let mut task = TaskState16::from_slice(&[0; TaskState16::BYTE_LEN])
                    .map_err(|error| error.to_string())?;
                for (offset, value) in [
                    (14, saved_eip as u16),
                    (16, self.state.eflags as u16 | 0x2),
                    (18, self.state.eax as u16),
                    (20, self.state.ecx as u16),
                    (22, self.state.edx as u16),
                    (24, self.state.ebx as u16),
                    (26, self.state.esp as u16),
                    (28, self.state.ebp as u16),
                    (30, self.state.esi as u16),
                    (32, self.state.edi as u16),
                    (34, self.es.selector),
                    (36, self.cs.selector),
                    (38, self.ss.selector),
                    (40, self.ds.selector),
                    (42, self.ldtr.selector),
                ] {
                    task.set_u16(offset, value).map_err(|error| error.to_string())?;
                }
                let placeholder = TaskState32::from_slice(&[0; TaskState32::BYTE_LEN])
                    .map_err(|error| error.to_string())?;
                Ok((descriptor, placeholder, Some(task)))
            }
            TssDescriptorKind::Busy32 => {
                let descriptor = TssDescriptor {
                    selector: self.tr.selector,
                    base: self.tr.base,
                    limit: self.tr.limit,
                    dpl: 0,
                    present: true,
                    kind: TssDescriptorKind::Busy32,
                };
                let mut task = TaskState32::from_slice(&[0; TaskState32::BYTE_LEN])
                    .map_err(|error| error.to_string())?;
                for (offset, value) in [
                    (28, self.cr3),
                    (32, saved_eip),
                    (36, self.state.eflags | 0x2),
                    (40, self.state.eax),
                    (44, self.state.ecx),
                    (48, self.state.edx),
                    (52, self.state.ebx),
                    (56, self.state.esp),
                    (60, self.state.ebp),
                    (64, self.state.esi),
                    (68, self.state.edi),
                ] {
                    task.set_u32(offset, value).map_err(|error| error.to_string())?;
                }
                for (offset, selector) in [
                    (72, self.es.selector),
                    (76, self.cs.selector),
                    (80, self.ss.selector),
                    (84, self.ds.selector),
                    (88, self.fs.selector),
                    (92, self.gs.selector),
                    (96, self.ldtr.selector),
                ] {
                    task.set_u16(offset, selector).map_err(|error| error.to_string())?;
                }
                Ok((descriptor, task, None))
            }
            _ => self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)),
                "current task register does not reference a busy TSS (#TS)",
            ),
        }
    }

    /// Stage the outgoing half of a mixed-width task switch. This performs
    /// only outgoing-context checks and stages the active TSS image; it
    /// deliberately does not read the incoming TSS or mutate architectural
    /// state, because incoming-state faults occur after the switch commit.
    fn task_return_iret(
        &mut self,
        mapped: &mut MappedImage,
        return_eip: u32,
    ) -> Result<(), String> {
        if !self.tr.valid {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)),
                "NT IRET requires a valid current task register (#TS)",
            );
        }
        if self.tr.limit < 1 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(self.tr.selector & 0xfffc)),
                "current TSS limit does not cover its backlink selector (#TS)",
            );
        }
        let backlink = self.read_system_mem(mapped, self.tr.base, 2)? as u16;
        let backlink_error = u32::from(backlink & 0xfffc);
        if backlink & 0xfffc == 0 || backlink & 4 != 0 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(backlink_error),
                "NT IRET backlink must be a non-null GDT selector (#TS)",
            );
        }
        let (descriptor, _) = match self.read_selector_descriptor(backlink, mapped) {
            Ok(value) => value,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::InvalidTss(backlink_error));
                }
                return Err(error);
            }
        };
        let target = TssDescriptor::from_fields(
            backlink, descriptor.base, descriptor.effective_limit, descriptor.access,
        ).map_err(|error| {
            self.pending_guest_fault = Some(GuestFault::InvalidTss(backlink_error));
            format!("NT IRET backlink does not identify a TSS: {error} (#TS)")
        })?;
        if !matches!(target.kind, TssDescriptorKind::Busy16 | TssDescriptorKind::Busy32) {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(backlink_error),
                "NT IRET backlink target is not a busy TSS (#TS)",
            );
        }
        let plan = self.prepare_task_switch(mapped, target, TaskSwitchReason::Iret, return_eip)?;
        self.commit_task_switch_metadata(mapped, &plan)?;
        self.load_incoming_task_state(mapped, &plan)?;
        self.check_incoming_task_eip()
    }

    fn try_task_switch_selector(
        &mut self,
        mapped: &mut MappedImage,
        selector: u16,
        reason: TaskSwitchReason,
        return_eip: u32,
    ) -> Result<bool, String> {
        let selector_error = u32::from(selector & 0xfffc);
        if selector & 0xfffc == 0 {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(0),
                "far task/code transfer has a null selector (#GP(0))",
            );
        }
        let (descriptor, address) = match self.read_selector_descriptor(selector, mapped) {
            Ok(value) => value,
            Err(error) => {
                if self.pending_guest_fault.is_none() && error.contains("#GP") {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(selector_error));
                }
                return Err(error);
            }
        };
        if descriptor.is_code_or_data() {
            return Ok(false);
        }
        let target_tss = if descriptor.access & 0x0f == 0x05 {
            let low = self.read_system_mem(mapped, address, 4)?.to_le_bytes();
            let high = self.read_system_mem(mapped, address + 4, 4)?.to_le_bytes();
            let bytes = [low[0], low[1], low[2], low[3], high[0], high[1], high[2], high[3]];
            let gate = TaskGateDescriptor::decode(bytes).map_err(|error| {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(selector_error));
                format!("malformed task gate descriptor: {error} (#GP)")
            })?;
            let cpl = self.current_cpl();
            let rpl = (selector & 3) as u8;
            if cpl.max(rpl) > gate.dpl {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(selector_error),
                    "task gate DPL check failed for far transfer (#GP)",
                );
            }
            if !gate.present {
                return self.raise_guest_fault(
                    GuestFault::SegmentNotPresent(selector_error),
                    "far task gate is not present (#NP)",
                );
            }
            let target_error = u32::from(gate.selector & 0xfffc);
            if gate.selector & 0xfffc == 0 || gate.selector & 4 != 0 {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(target_error),
                    "far task gate must reference a non-null GDT TSS selector (#GP)",
                );
            }
            let (target_descriptor, _) = match self.read_selector_descriptor(gate.selector, mapped) {
                Ok(value) => value,
                Err(error) => {
                    if self.pending_guest_fault.is_none() {
                        self.pending_guest_fault = Some(GuestFault::GeneralProtection(target_error));
                    }
                    return Err(error);
                }
            };
            TssDescriptor::from_fields(
                gate.selector,
                target_descriptor.base,
                target_descriptor.effective_limit,
                target_descriptor.access,
            ).map_err(|error| {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(target_error));
                format!("far task gate target is not a TSS descriptor: {error} (#GP)")
            })?
        } else if matches!(descriptor.access & 0x0f, 0x01 | 0x03 | 0x09 | 0x0b) {
            let tss = TssDescriptor::from_fields(
                selector, descriptor.base, descriptor.effective_limit, descriptor.access,
            ).map_err(|error| {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(selector_error));
                format!("far task selector is not a TSS descriptor: {error} (#GP)")
            })?;
            let cpl = self.current_cpl();
            let rpl = (selector & 3) as u8;
            if cpl.max(rpl) > tss.dpl {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(selector_error),
                    "TSS descriptor DPL check failed for far transfer (#GP)",
                );
            }
            tss
        } else {
            return Ok(false);
        };

        let plan = self.prepare_task_switch(mapped, target_tss, reason, return_eip)?;
        self.commit_task_switch_metadata(mapped, &plan)?;
        self.load_incoming_task_state(mapped, &plan)?;
        self.check_incoming_task_eip()?;
        Ok(true)
    }

    fn prepare_task_switch(
        &mut self,
        mapped: &mut MappedImage,
        incoming_descriptor: TssDescriptor,
        reason: TaskSwitchReason,
        return_eip: u32,
    ) -> Result<TaskSwitchPlan, String> {
        let selector_error = u32::from(incoming_descriptor.selector & 0xfffc);
        if incoming_descriptor.selector & 0xfffc == 0 || incoming_descriptor.selector & 4 != 0 {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(selector_error),
                "task switch target must be a non-null GDT TSS selector (#GP)",
            );
        }
        let effects = reason.effects();
        if effects.incoming_must_already_be_busy {
            if !matches!(incoming_descriptor.kind, TssDescriptorKind::Busy16 | TssDescriptorKind::Busy32) {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(selector_error),
                    "NT IRET backlink must select a busy 16-bit or 32-bit TSS (#TS)",
                );
            }
        } else if matches!(incoming_descriptor.kind, TssDescriptorKind::Busy16 | TssDescriptorKind::Busy32) {
            let fault = if reason == TaskSwitchReason::Interrupt {
                GuestFault::InvalidTss(selector_error)
            } else {
                GuestFault::GeneralProtection(selector_error)
            };
            return self.raise_guest_fault(
                fault,
                "incoming task TSS is already busy (#GP/#TS by transfer type)",
            );
        } else if !matches!(incoming_descriptor.kind, TssDescriptorKind::Available16 | TssDescriptorKind::Available32) {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming task selector is not an available TSS (#TS)",
            );
        }
        if !incoming_descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(selector_error),
                "incoming task TSS is not present (#NP)",
            );
        }
        let required_tss_limit = match incoming_descriptor.kind {
            TssDescriptorKind::Available16 | TssDescriptorKind::Busy16 => TaskState16::MIN_LIMIT,
            TssDescriptorKind::Available32 | TssDescriptorKind::Busy32 =>
                (TaskState32::BYTE_LEN - 1) as u32,
        };
        if incoming_descriptor.limit < required_tss_limit {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                format!("incoming TSS limit is below the architectural minimum {required_tss_limit:#x} (#TS)"),
            );
        }
        if incoming_descriptor.base.checked_add(required_tss_limit).is_none() {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming TSS image address overflows (#TS)",
            );
        }
        let (outgoing_descriptor, mut outgoing_state, mut outgoing_state16) =
            self.stage_current_task_state(mapped, return_eip)?;
        if effects.outgoing_nt == super::task::NestedTaskEffect::Clear {
            if let Some(task16) = outgoing_state16.as_mut() {
                let saved_flags = task16.u16_at(16).map_err(|error| error.to_string())?;
                task16.set_u16(16, saved_flags & !(1 << 14))
                    .map_err(|error| error.to_string())?;
            } else {
                let saved_flags = outgoing_state.u32_at(36).map_err(|error| error.to_string())?;
                outgoing_state.set_u32(36, saved_flags & !(1 << 14))
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(TaskSwitchPlan {
            reason,
            outgoing_descriptor,
            outgoing_state,
            outgoing_state16,
            incoming_descriptor,
        })
    }

    fn update_tss_descriptor_busy_state(
        &mut self,
        mapped: &mut MappedImage,
        selector: u16,
        expected_kind: TssDescriptorKind,
        new_kind: TssDescriptorKind,
    ) -> Result<TssDescriptor, String> {
        let error_code = u32::from(selector & 0xfffc);
        if selector & 0xfffc == 0 || selector & 4 != 0 {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(error_code),
                "TSS busy-bit update requires a non-null GDT selector (#GP)",
            );
        }
        let type_bits = match (expected_kind, new_kind) {
            (TssDescriptorKind::Available16, TssDescriptorKind::Busy16) => 0x03,
            (TssDescriptorKind::Busy16, TssDescriptorKind::Available16) => 0x01,
            (TssDescriptorKind::Available32, TssDescriptorKind::Busy32) => 0x0b,
            (TssDescriptorKind::Busy32, TssDescriptorKind::Available32) => 0x09,
            _ => {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(error_code),
                    "TSS busy-bit update must preserve descriptor width and toggle BUSY (#GP)",
                );
            }
        };
        let (mut raw, address) = match self.read_selector_descriptor(selector, mapped) {
            Ok(value) => value,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
                }
                return Err(error);
            }
        };
        let mut descriptor = match TssDescriptor::from_fields(
            selector, raw.base, raw.effective_limit, raw.access,
        ) {
            Ok(descriptor) => descriptor,
            Err(error) => return self.raise_guest_fault(
                GuestFault::GeneralProtection(error_code),
                format!("busy-bit update target is not a TSS descriptor: {error} (#GP)"),
            ),
        };
        if !descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(error_code),
                "TSS descriptor is not present during busy-bit update (#NP)",
            );
        }
        if descriptor.kind != expected_kind {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(error_code),
                "TSS descriptor busy state does not match the task-switch phase (#GP)",
            );
        }
        raw.access = (raw.access & 0xf0) | type_bits;
        let access_address = address.checked_add(5).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            "TSS descriptor access-byte address overflow (#GP)".to_string()
        })?;
        if let Err(error) = self.write_system_mem(mapped, access_address, 1, u32::from(raw.access)) {
            if self.pending_guest_fault.is_none() {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            }
            return Err(error);
        }
        descriptor.kind = new_kind;
        Ok(descriptor)
    }

    fn read_incoming_task_state16(
        &mut self,
        mapped: &mut MappedImage,
        descriptor: TssDescriptor,
        reason: TaskSwitchReason,
    ) -> Result<IncomingTaskState16, String> {
        let selector_error = u32::from(descriptor.selector & 0xfffc);
        if descriptor.kind != TssDescriptorKind::Busy16 {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming 16-bit TSS must be busy after task-switch commit (#TS)",
            );
        }
        if !descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(selector_error),
                "incoming 16-bit TSS is not present (#NP)",
            );
        }
        if descriptor.limit < TaskState16::MIN_LIMIT {
            return self.raise_guest_fault(
                GuestFault::InvalidTss(selector_error),
                "incoming 16-bit TSS limit is below 0x2c (#TS)",
            );
        }
        let mut task = IncomingTaskState16 {
            backlink: 0, ip: 0, flags: 2, ax: 0, cx: 0, dx: 0, bx: 0,
            sp: 0, bp: 0, si: 0, di: 0, es: 0, cs: 0, ss: 0, ds: 0, ldtr: 0,
        };
        task.ip = self.read_incoming_tss_u16(mapped, descriptor, 14)?;
        self.state.eip = u32::from(task.ip);
        task.flags = self.read_incoming_tss_u16(mapped, descriptor, 16)?;
        self.state.eflags = Self::incoming_task_eflags(u32::from(task.flags), reason) | 0x2;
        // The 80386 does not preserve the upper halves of GPRs when loading
        // a 286-format TSS; model the documented modified halves as 0xffff.
        task.ax = self.read_incoming_tss_u16(mapped, descriptor, 18)?;
        self.state.eax = 0xffff_0000 | u32::from(task.ax);
        task.cx = self.read_incoming_tss_u16(mapped, descriptor, 20)?;
        self.state.ecx = 0xffff_0000 | u32::from(task.cx);
        task.dx = self.read_incoming_tss_u16(mapped, descriptor, 22)?;
        self.state.edx = 0xffff_0000 | u32::from(task.dx);
        task.bx = self.read_incoming_tss_u16(mapped, descriptor, 24)?;
        self.state.ebx = 0xffff_0000 | u32::from(task.bx);
        task.sp = self.read_incoming_tss_u16(mapped, descriptor, 26)?;
        self.state.esp = 0xffff_0000 | u32::from(task.sp);
        task.bp = self.read_incoming_tss_u16(mapped, descriptor, 28)?;
        self.state.ebp = 0xffff_0000 | u32::from(task.bp);
        task.si = self.read_incoming_tss_u16(mapped, descriptor, 30)?;
        self.state.esi = 0xffff_0000 | u32::from(task.si);
        task.di = self.read_incoming_tss_u16(mapped, descriptor, 32)?;
        self.state.edi = 0xffff_0000 | u32::from(task.di);

        let invalid_cache = |selector| SegmentCache {
            selector,
            descriptor: SegmentDescriptor::decode([0; 8]),
            valid: false,
        };
        task.es = self.read_incoming_tss_u16(mapped, descriptor, 34)?;
        self.es = invalid_cache(task.es);
        task.cs = self.read_incoming_tss_u16(mapped, descriptor, 36)?;
        self.cs = invalid_cache(task.cs);
        self.cs_base = 0;
        task.ss = self.read_incoming_tss_u16(mapped, descriptor, 38)?;
        self.ss = invalid_cache(task.ss);
        task.ds = self.read_incoming_tss_u16(mapped, descriptor, 40)?;
        self.ds = invalid_cache(task.ds);
        self.fs = invalid_cache(0);
        self.gs = invalid_cache(0);
        self.state.fs_base = 0;
        task.ldtr = self.read_incoming_tss_u16(mapped, descriptor, 42)?;
        self.ldtr = LocalDescriptorTableRegister {
            selector: task.ldtr,
            ..LocalDescriptorTableRegister::default()
        };
        Ok(task)
    }

    fn load_incoming_task_state16(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        let incoming_descriptor = TssDescriptor {
            kind: TssDescriptorKind::Busy16,
            ..plan.incoming_descriptor
        };
        let task = self.read_incoming_task_state16(mapped, incoming_descriptor, plan.reason)?;
        let protected_task = IncomingTaskState32 {
            backlink: task.backlink,
            cr3: 0,
            eip: u32::from(task.ip),
            eflags: u32::from(task.flags),
            eax: u32::from(task.ax),
            ecx: u32::from(task.cx),
            edx: u32::from(task.dx),
            ebx: u32::from(task.bx),
            esp: u32::from(task.sp),
            ebp: u32::from(task.bp),
            esi: u32::from(task.si),
            edi: u32::from(task.di),
            es: task.es,
            cs: task.cs,
            ss: task.ss,
            ds: task.ds,
            fs: 0,
            gs: 0,
            ldtr: task.ldtr,
            debug_trap: false,
            iomap_base: 0xffff,
        };
        let segments = self.validate_incoming_task_segments(mapped, protected_task)?;
        self.ldtr = segments.ldtr;
        self.es = segments.es;
        self.cs = segments.cs;
        self.ss = segments.ss;
        self.ds = segments.ds;
        self.fs = segments.fs;
        self.gs = segments.gs;
        self.cs_base = segments.cs.descriptor.base;
        self.state.fs_base = 0;
        Ok(())
    }

    /// Load the incoming 16-bit or 32-bit task after metadata commit. Faults from this phase
    /// are raised with the incoming TR/CR3/state context, matching the 80386
    /// task-switch boundary.
    fn load_incoming_task_state(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        if matches!(plan.incoming_descriptor.kind, TssDescriptorKind::Available16 | TssDescriptorKind::Busy16) {
            return self.load_incoming_task_state16(mapped, plan);
        }
        let incoming_descriptor = TssDescriptor {
            kind: TssDescriptorKind::Busy32,
            ..plan.incoming_descriptor
        };
        let mut task = self.read_incoming_task_state32(mapped, incoming_descriptor, plan.reason)?;
        let segments = self.validate_incoming_task_segments(mapped, task)?;
        self.ldtr = segments.ldtr;
        self.es = segments.es;
        self.cs = segments.cs;
        self.ss = segments.ss;
        self.ds = segments.ds;
        self.fs = segments.fs;
        self.gs = segments.gs;
        self.cs_base = segments.cs.descriptor.base;
        self.state.fs_base = if segments.fs.valid {
            segments.fs.descriptor.base
        } else {
            0
        };
        // The 80386 loads the incoming PDBR after the segment registers,
        // and reads it only when paging is enabled.
        if self.cr0 & (1 << 31) != 0 {
            task.cr3 = self.read_incoming_tss_u32(mapped, incoming_descriptor, 28)?;
            if let Some(cr3) = task.page_directory_base(true).map_err(|error| {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                format!("{error} (#GP(0))")
            })? {
                self.cr3 = cr3;
            }
        }
        task.debug_trap = self.read_incoming_tss_u16(mapped, incoming_descriptor, 100)? & 1 != 0;
        if task.debug_trap {
            // TSS.T schedules a debug trap after the task switch, not before
            // a task-gate error code has been pushed on the incoming stack.
            self.debug_registers[6] |= 1 << 15; // DR6.BT
            self.pending_task_debug_trap = true;
        }
        Ok(())
    }

    fn check_incoming_task_eip(&mut self) -> Result<(), String> {
        if self.state.eip > self.cs.descriptor.effective_limit {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(0),
                "incoming EIP exceeds the incoming CS limit (#GP(0))",
            );
        }
        Ok(())
    }

    fn commit_task_switch_metadata(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        self.commit_outgoing_task_state(mapped, plan)?;
        // The 80386 saves the outgoing task before checking incoming TSS
        // readability. A fault here leaves that TSS save visible but has not
        // yet changed BUSY state, TR, or CR0.TS.
        self.check_incoming_task_tss_readability(mapped, plan.incoming_descriptor)?;
        let effects = plan.reason.effects();
        if effects.incoming_busy == super::task::BusyBitEffect::Set {
            self.preflight_tss_descriptor_busy_write(\n                mapped, plan.incoming_descriptor.selector, plan.incoming_descriptor.kind,\n            )?;
        }
        if effects.outgoing_busy == super::task::BusyBitEffect::Clear {
            self.preflight_tss_descriptor_busy_write(\n                mapped, plan.outgoing_descriptor.selector, plan.outgoing_descriptor.kind,\n            )?;
        }
        // CALL/interrupt backlink is written before the TR/BUSY commit point.
        self.commit_task_switch_backlink(mapped, plan)?;
        self.commit_incoming_task_busy_state(mapped, plan)?;
        self.tr = TaskRegister {
            selector: plan.incoming_descriptor.selector,
            base: plan.incoming_descriptor.base,
            limit: plan.incoming_descriptor.limit,
            kind: match plan.incoming_descriptor.kind {
                TssDescriptorKind::Available16 => TssDescriptorKind::Busy16,
                TssDescriptorKind::Available32 => TssDescriptorKind::Busy32,
                other => other,
            },
            valid: true,
        };
        self.cr0 |= 1 << 3; // CR0.TS: task switched.
        // A task switch clears local breakpoint enables and LE in DR7.
        self.debug_registers[7] &= !0x0000_0155;
        self.commit_outgoing_task_busy_state(mapped, plan)?;
        Ok(())
    }

    fn commit_task_switch_backlink(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        if plan.reason.effects().incoming_backlink
            != super::task::TaskLinkEffect::SetToOutgoingTask
        {
            return Ok(());
        }
        let address = match plan.incoming_descriptor.base.checked_add(1) {
            Some(_) => plan.incoming_descriptor.base,
            None => return self.raise_guest_fault(
                GuestFault::InvalidTss(u32::from(plan.incoming_descriptor.selector & 0xfffc)),
                "incoming TSS backlink address overflows (#TS)",
            ),
        };
        if let Err(error) = self.write_system_mem(
            mapped, address, 2, u32::from(plan.outgoing_descriptor.selector),
        ) {
            if self.pending_guest_fault.is_none() {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(
                    u32::from(plan.incoming_descriptor.selector & 0xfffc),
                ));
            }
            return Err(error);
        }
        Ok(())
    }

    fn incoming_task_eflags(flags: u32, reason: TaskSwitchReason) -> u32 {
        match reason.effects().incoming_nt {
            super::task::NestedTaskEffect::Set => flags | (1 << 14),
            super::task::NestedTaskEffect::Clear => flags & !(1 << 14),
            super::task::NestedTaskEffect::Preserve => flags,
        }
    }

    fn preflight_tss_descriptor_busy_write(
        &mut self,
        mapped: &mut MappedImage,
        selector: u16,
        expected_kind: TssDescriptorKind,
    ) -> Result<(), String> {
        let selector_error = u32::from(selector & 0xfffc);
        if selector & 0xfffc == 0 || selector & 4 != 0 {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(selector_error),
                "TSS BUSY preflight requires a non-null GDT selector (#GP)",
            );
        }
        let (raw, descriptor_address) = match self.read_selector_descriptor(selector, mapped) {
            Ok(value) => value,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(selector_error));
                }
                return Err(error);
            }
        };
        let descriptor = match TssDescriptor::from_fields(
            selector, raw.base, raw.effective_limit, raw.access,
        ) {
            Ok(descriptor) => descriptor,
            Err(error) => return self.raise_guest_fault(
                GuestFault::GeneralProtection(selector_error),
                format!("BUSY preflight target is not a TSS descriptor: {error} (#GP)"),
            ),
        };
        if !descriptor.present {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(selector_error),
                "TSS descriptor is not present during BUSY preflight (#NP)",
            );
        }
        if descriptor.kind != expected_kind {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(selector_error),
                format!(
                    "TSS descriptor type changed before BUSY commit: expected {expected_kind:?}, found {:?} (#GP)",
                    descriptor.kind,
                ),
            );
        }
        let access_address = descriptor_address.checked_add(5).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(selector_error));
            "TSS descriptor access-byte address overflow (#GP)".to_string()
        })?;
        let physical = self.translate_linear_for_access(mapped, access_address, true, false, false)?;
        if !self.memory.contains(physical, 1) {
            if let Err(error) = mapped.validate_write_va(physical, 1) {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(selector_error));
                return Err(format!("TSS descriptor is not writable: {error} (#GP)"));
            }
        }
        Ok(())
    }

    fn commit_incoming_task_busy_state(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        if plan.reason.effects().incoming_busy == super::task::BusyBitEffect::Set {
            let (available, busy) = match plan.incoming_descriptor.kind {
                TssDescriptorKind::Available16 => (TssDescriptorKind::Available16, TssDescriptorKind::Busy16),
                TssDescriptorKind::Available32 => (TssDescriptorKind::Available32, TssDescriptorKind::Busy32),
                TssDescriptorKind::Busy16 | TssDescriptorKind::Busy32 => {
                    return self.raise_guest_fault(
                        GuestFault::GeneralProtection(u32::from(plan.incoming_descriptor.selector & 0xfffc)),
                        "incoming TSS is already busy at BUSY commit (#GP)",
                    );
                }
            };
            self.update_tss_descriptor_busy_state(
                mapped, plan.incoming_descriptor.selector, available, busy,
            )?;
        }
        Ok(())
    }

    fn commit_outgoing_task_busy_state(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        if plan.reason.effects().outgoing_busy == super::task::BusyBitEffect::Clear {
            let (busy, available) = match plan.outgoing_descriptor.kind {
                TssDescriptorKind::Busy16 => (TssDescriptorKind::Busy16, TssDescriptorKind::Available16),
                TssDescriptorKind::Busy32 => (TssDescriptorKind::Busy32, TssDescriptorKind::Available32),
                TssDescriptorKind::Available16 | TssDescriptorKind::Available32 => {
                    return self.raise_guest_fault(
                        GuestFault::GeneralProtection(u32::from(plan.outgoing_descriptor.selector & 0xfffc)),
                        "outgoing TSS is not busy at BUSY clear commit (#GP)",
                    );
                }
            };
            self.update_tss_descriptor_busy_state(
                mapped, plan.outgoing_descriptor.selector, busy, available,
            )?;
        }
        Ok(())
    }

    fn commit_task_switch_busy_states(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        self.commit_incoming_task_busy_state(mapped, plan)?;
        self.commit_outgoing_task_busy_state(mapped, plan)
    }

    fn commit_outgoing_task_state(
        &mut self,
        mapped: &mut MappedImage,
        plan: &TaskSwitchPlan,
    ) -> Result<(), String> {
        if let Some(task16) = plan.outgoing_state16.as_ref() {
            self.write_task_state16(mapped, plan.outgoing_descriptor, task16)
        } else {
            self.write_task_state32(mapped, plan.outgoing_descriptor, &plan.outgoing_state)
        }
    }

    fn save_current_task_state(&mut self, mapped: &mut MappedImage) -> Result<(), String> {
        let (descriptor, task32, task16) = self.stage_current_task_state(mapped, self.state.eip)?;
        if let Some(task16) = task16.as_ref() {
            self.write_task_state16(mapped, descriptor, task16)
        } else {
            self.write_task_state32(mapped, descriptor, &task32)
        }
    }

    fn load_ldtr(&mut self, selector: u16, mapped: &mut MappedImage) -> Result<(), String> {
        if self.current_cpl() != 0 {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
            return Err("LLDT outside CPL 0 would raise #GP".into());
        }
        if selector & 0xfffc == 0 {
            self.ldtr = LocalDescriptorTableRegister::default();
            return Ok(());
        }
        let error_code = u32::from(selector & 0xfffc);
        if selector & 4 != 0 {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            return Err("LLDT selector must reference the GDT (#GP)".into());
        }
        let offset = u32::from(selector & 0xfff8);
        if offset.checked_add(7).ok_or("LDT descriptor offset overflow")? > u32::from(self.gdtr.limit) {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            return Err("LLDT selector exceeds GDTR limit (#GP)".into());
        }
        let address = match self.gdtr.base.checked_add(offset) {
            Some(address) => address,
            None => return self.raise_guest_fault(GuestFault::GeneralProtection(error_code), "LDT descriptor address overflow (#GP)"),
        };
        if address.checked_add(7).is_none() {
            return self.raise_guest_fault(GuestFault::GeneralProtection(error_code), "LDT descriptor address overflow (#GP)");
        }
        let high_address = address + 4;
        let low = match self.read_system_mem(mapped, address, 4) {
            Ok(value) => value.to_le_bytes(),
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
                }
                return Err(error);
            }
        };
        let high = match self.read_system_mem(mapped, high_address, 4) {
            Ok(value) => value.to_le_bytes(),
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
                }
                return Err(error);
            }
        };
        let bytes = [low[0], low[1], low[2], low[3], high[0], high[1], high[2], high[3]];
        let descriptor = SegmentDescriptor::decode(bytes);
        let system = descriptor.access & 0x10 == 0;
        let descriptor_type = descriptor.access & 0x0f;
        if !system || descriptor_type != 0x02 {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            return Err("LLDT requires an LDT system descriptor (#GP)".into());
        }
        if !descriptor.present() {
            self.pending_guest_fault = Some(GuestFault::SegmentNotPresent(error_code));
            return Err("LDT descriptor not present (#NP)".into());
        }
        self.ldtr = LocalDescriptorTableRegister {
            selector,
            base: descriptor.base,
            limit: descriptor.effective_limit,
            valid: true,
        };
        Ok(())
    }

    fn load_task_register(&mut self, selector: u16, mapped: &mut MappedImage) -> Result<(), String> {
        if self.current_cpl() != 0 {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
            return Err("LTR outside CPL 0 would raise #GP".into());
        }
        let error_code = u32::from(selector & 0xfffc);
        if selector & 0xfffc == 0 || selector & 4 != 0 {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            return Err("LTR requires a non-null GDT selector (#GP)".into());
        }
        let offset = u32::from(selector & 0xfff8);
        if offset.checked_add(7).ok_or("TSS descriptor offset overflow")? > u32::from(self.gdtr.limit) {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            return Err("LTR selector exceeds GDTR limit (#GP)".into());
        }
        let (mut descriptor, address) = match self.read_selector_descriptor(selector, mapped) {
            Ok(result) => result,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
                }
                return Err(error);
            }
        };
        let task_descriptor = match TssDescriptor::from_fields(
            selector,
            descriptor.base,
            descriptor.effective_limit,
            descriptor.access,
        ) {
            Ok(task_descriptor) => task_descriptor,
            Err(error) => {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
                return Err(format!("LTR requires a valid TSS descriptor: {error} (#GP)"));
            }
        };
        let busy_kind = match task_descriptor.kind {
            TssDescriptorKind::Available16 => TssDescriptorKind::Busy16,
            TssDescriptorKind::Available32 => TssDescriptorKind::Busy32,
            TssDescriptorKind::Busy16 | TssDescriptorKind::Busy32 => {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
                return Err("LTR requires an available TSS descriptor (#GP)".into());
            }
        };
        if !task_descriptor.present {
            self.pending_guest_fault = Some(GuestFault::SegmentNotPresent(error_code));
            return Err("LTR TSS descriptor is not present (#NP)".into());
        }
        let access_address = match address.checked_add(5) {
            Some(address) => address,
            None => return self.raise_guest_fault(GuestFault::GeneralProtection(error_code), "TSS access-byte address overflow (#GP)"),
        };
        let busy_type = match busy_kind {
            TssDescriptorKind::Busy16 => 0x03,
            TssDescriptorKind::Busy32 => 0x0b,
            _ => unreachable!(),
        };
        descriptor.access = (descriptor.access & 0xf0) | busy_type;
        if let Err(error) = self.write_system_mem(mapped, access_address, 1, u32::from(descriptor.access)) {
            if self.pending_guest_fault.is_none() {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(error_code));
            }
            return Err(error);
        }
        self.tr = TaskRegister {
            selector,
            base: descriptor.base,
            limit: descriptor.effective_limit,
            kind: busy_kind, valid: true,
        };
        Ok(())
    }

    fn raise_guest_fault<T>(
        &mut self,
        fault: GuestFault,
        message: impl Into<String>,
    ) -> Result<T, String> {
        self.pending_guest_fault = Some(fault);
        Err(message.into())
    }

    fn deliver_software_interrupt(
        &mut self,
        mapped: &mut MappedImage,
        vector: u8,
        return_eip: u32,
        software: bool,
        error_code: Option<u32>,
    ) -> Result<(), String> {
        let idt_error = (u32::from(vector) << 3) | 2;
        let gate_offset = u32::from(vector) * 8;
        if gate_offset.checked_add(7).is_none_or(|end| end > u32::from(self.idtr.limit)) {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(idt_error),
                format!("IDT vector {vector:#04x} exceeds IDTR limit (#GP)"),
            );
        }
        let Some(gate_address) = self.idtr.base.checked_add(gate_offset) else {
            return self.raise_guest_fault(GuestFault::GeneralProtection(idt_error), "IDT address overflow (#GP)");
        };
        if gate_address.checked_add(7).is_none() {
            return self.raise_guest_fault(GuestFault::GeneralProtection(idt_error), "IDT gate address overflow (#GP)");
        }
        let high_address = gate_address + 4;
        let low = self.read_system_mem(mapped, gate_address, 4)?.to_le_bytes();
        let high = self.read_system_mem(mapped, high_address, 4)?.to_le_bytes();
        let gate = [low[0], low[1], low[2], low[3], high[0], high[1], high[2], high[3]];
        let selector = u16::from_le_bytes([gate[2], gate[3]]);
        let attributes = gate[5];
        let gate_type = attributes & 0x0f;
        let gate_dpl = (attributes >> 5) & 3;
        if gate_type == 0x05 {
            let task_gate = match TaskGateDescriptor::decode(gate) {
                Ok(task_gate) => task_gate,
                Err(error) => return self.raise_guest_fault(
                    GuestFault::GeneralProtection(idt_error),
                    format!("IDT vector {vector:#04x} has malformed task gate: {error} (#GP)"),
                ),
            };
            if task_gate.selector & 0xfffc == 0 {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(0),
                    format!("IDT vector {vector:#04x} task gate has a null TSS selector (#TS)"),
                );
            }
            if software && self.current_cpl() > task_gate.dpl {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(idt_error),
                    format!("software INT {vector:#04x} violates task-gate DPL (#GP)"),
                );
            }
            if !task_gate.present {
                return self.raise_guest_fault(
                    GuestFault::SegmentNotPresent(idt_error),
                    format!("IDT vector {vector:#04x} task gate not present (#NP)"),
                );
            }
            let tss_error = u32::from(task_gate.selector & 0xfffc);
            if task_gate.selector & 4 != 0 {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(tss_error),
                    "task gate TSS selector must reference the GDT (#TS)",
                );
            }
            let (tss_descriptor, _) = match self.read_selector_descriptor(task_gate.selector, mapped) {
                Ok(result) => result,
                Err(error) => {
                    if self.pending_guest_fault.is_none() {
                        self.pending_guest_fault = Some(GuestFault::InvalidTss(tss_error));
                    }
                    return Err(error);
                }
            };
            let tss_descriptor = match TssDescriptor::from_fields(
                task_gate.selector,
                tss_descriptor.base,
                tss_descriptor.effective_limit,
                tss_descriptor.access,
            ) {
                Ok(descriptor) => descriptor,
                Err(error) => return self.raise_guest_fault(
                    GuestFault::InvalidTss(tss_error),
                    format!("task gate target is not a valid TSS descriptor: {error} (#TS)"),
                ),
            };
            if !matches!(tss_descriptor.kind, TssDescriptorKind::Available16 | TssDescriptorKind::Available32) {
                return self.raise_guest_fault(
                    GuestFault::InvalidTss(tss_error),
                    "task gate target must be an available 16-bit or 32-bit TSS (#TS)",
                );
            }
            if !tss_descriptor.present {
                return self.raise_guest_fault(
                    GuestFault::SegmentNotPresent(tss_error),
                    "task gate target TSS is not present (#NP)",
                );
            }
            let plan = self.prepare_task_switch(
                mapped,
                tss_descriptor,
                TaskSwitchReason::Interrupt,
                return_eip,
            )?;
            self.commit_task_switch_metadata(mapped, &plan)?;
            self.load_incoming_task_state(mapped, &plan)?;
            if let Some(code) = error_code {
                if matches!(tss_descriptor.kind, TssDescriptorKind::Available16 | TssDescriptorKind::Busy16) {
                    self.push16_mapped(mapped, code as u16)?;
                } else {
                    self.push_mapped(mapped, code)?;
                }
            }
            self.check_incoming_task_eip()?;
            return Ok(());
        }
        if gate[4] != 0 {
            return self.raise_guest_fault(GuestFault::GeneralProtection(idt_error), format!("IDT vector {vector:#04x} has nonzero reserved byte (#GP)"));
        }
        // IDT interrupt/trap gates are system descriptors (S=0).
        if attributes & 0x10 != 0 {
            return self.raise_guest_fault(GuestFault::GeneralProtection(idt_error), format!("IDT vector {vector:#04x} has invalid gate S bit (#GP)"));
        }
        if selector & !3 == 0 {
            return self.raise_guest_fault(GuestFault::GeneralProtection(0), format!("IDT vector {vector:#04x} has a null code selector (#GP)"));
        }
        if attributes & 0x80 == 0 {
            return self.raise_guest_fault(GuestFault::SegmentNotPresent(idt_error), format!("IDT vector {vector:#04x} gate not present (#NP)"));
        }
        if software && self.current_cpl() > gate_dpl {
            return self.raise_guest_fault(GuestFault::GeneralProtection(idt_error), format!("software INT {vector:#04x} violates gate DPL (#GP)"));
        }
        if !matches!(gate_type, 0x0e | 0x0f) {
            return self.raise_guest_fault(GuestFault::GeneralProtection(idt_error), format!("IDT vector {vector:#04x} is not a 32-bit interrupt/trap gate (#GP)"));
        }
        let target_offset = u32::from(u16::from_le_bytes([gate[0], gate[1]]))
            | (u32::from(u16::from_le_bytes([gate[6], gate[7]])) << 16);
        let (mut code_descriptor, code_address) = match self.read_selector_descriptor(selector, mapped) {
            Ok(result) => result,
            Err(error) => {
                if self.pending_guest_fault.is_none() {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
                }
                return Err(error);
            }
        };
        if !code_descriptor.present() {
            return self.raise_guest_fault(
                GuestFault::SegmentNotPresent(u32::from(selector & 0xfffc)),
                format!("IDT vector {vector:#04x} target code segment not present (#NP)"),
            );
        }
        if !code_descriptor.executable() {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(u32::from(selector & 0xfffc)),
                format!("IDT vector {vector:#04x} target is not a code segment (#GP)"),
            );
        }
        let old_cpl = self.current_cpl();
        let from_vm86 = self.state.eflags & (1 << 17) != 0;
        let conforming = code_descriptor.access & 0x04 != 0;
        if from_vm86 && (conforming || code_descriptor.dpl() != 0) {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(u32::from(selector & 0xfffc)),
                "VM86 interrupt/trap gate must target nonconforming CPL0 code (#GP)",
            );
        }
        let target_cpl = if conforming {
            if code_descriptor.dpl() > old_cpl {
                return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), format!("IDT vector {vector:#04x} conforming code DPL exceeds CPL (#GP)"));
            }
            old_cpl
        } else {
            if code_descriptor.dpl() > old_cpl {
                return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), format!("IDT vector {vector:#04x} target code is less privileged than caller (#GP)"));
            }
            code_descriptor.dpl()
        };
        let target_selector = (selector & !3) | u16::from(target_cpl);
        let target_cs = SegmentCache { selector: target_selector, descriptor: code_descriptor, valid: true };
        let target = match target_cs.check(target_offset, 1, false, true) {
            Ok(target) => target,
            Err(error) => return self.raise_guest_fault(GuestFault::GeneralProtection(0), format!("{error} (#GP)")),
        };
        let old_flags = self.state.eflags | 0x2;
        let old_cs = self.cs.selector;
        let old_ss = self.ss.selector;
        let old_esp = self.state.esp;

        if target_cpl < old_cpl {
            let (new_esp, new_ss_selector) = self.tss_privilege_stack(mapped, target_cpl)?;
            if new_ss_selector & 0xfffc == 0 {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(0));
                return Err(format!("TSS supplied null SS{target_cpl} selector (#TS)"));
            }
            let tss_ss_error = u32::from(new_ss_selector & 0xfffc);
            let (mut stack_descriptor, stack_address) =
                match self.read_selector_descriptor(new_ss_selector, mapped) {
                    Ok(result) => result,
                    Err(error) => {
                        if self.pending_guest_fault.is_none() {
                            self.pending_guest_fault = Some(GuestFault::InvalidTss(tss_ss_error));
                        }
                        return Err(error);
                    }
                };
            if !stack_descriptor.present() {
                self.pending_guest_fault = Some(GuestFault::StackSegment(tss_ss_error));
                return Err(format!("TSS SS{target_cpl} segment not present (#SS)"));
            }
            // The TSS-provided selector's RPL is architecturally
            // checked; do not silently repair it before validating SS.
            if let Err(error) = validate_segment_load(
                new_ss_selector,
                stack_descriptor,
                target_cpl,
                SegmentLoadKind::Stack,
            ) {
                self.pending_guest_fault = Some(GuestFault::InvalidTss(tss_ss_error));
                return Err(error);
            }
            let new_ss_selector = (new_ss_selector & !3) | u16::from(target_cpl);
            let new_ss = SegmentCache {
                selector: new_ss_selector,
                descriptor: stack_descriptor,
                valid: true,
            };
            let frame_words = (if from_vm86 { 9 } else { 5 })
                + if error_code.is_some() { 1 } else { 0 };
            let frame_bytes = frame_words.checked_mul(4).ok_or("interrupt frame size overflow")?;
            let mut frame = Vec::with_capacity(frame_bytes);
            if let Some(code) = error_code {
                frame.extend_from_slice(&code.to_le_bytes());
            }
            for value in [return_eip, u32::from(old_cs), old_flags, old_esp, u32::from(old_ss)] {
                frame.extend_from_slice(&value.to_le_bytes());
            }
            if from_vm86 {
                for selector in [self.es.selector, self.ds.selector, self.fs.selector, self.gs.selector] {
                    frame.extend_from_slice(&u32::from(selector).to_le_bytes());
                }
            }
            // Resolve descriptor accessed-bit writes before committing the
            // stack frame. The frame writer then preflights every wrapped stack
            // range/page before changing any destination-stack byte.
            self.mark_descriptor_accessed(mapped, stack_address, &mut stack_descriptor)?;
            self.mark_descriptor_accessed(mapped, code_address, &mut code_descriptor)?;
            let new_stack_esp = self.write_stack_frame(mapped, new_ss, new_esp, &frame, target_cpl == 3)?;
            self.ss = SegmentCache { selector: new_ss_selector, descriptor: stack_descriptor, valid: true };
            self.state.esp = new_stack_esp;
            if from_vm86 {
                let null_cache = SegmentCache {
                    selector: 0,
                    descriptor: SegmentDescriptor::decode([0; 8]),
                    valid: false,
                };
                self.es = null_cache;
                self.ds = null_cache;
                self.fs = null_cache;
                self.gs = null_cache;
                self.state.fs_base = 0;
            }
        } else {
            let frame_words = 3 + if error_code.is_some() { 1 } else { 0 };
            let frame_bytes = frame_words.checked_mul(4).ok_or("interrupt frame size overflow")?;
            let mut frame = Vec::with_capacity(frame_bytes);
            if let Some(code) = error_code {
                frame.extend_from_slice(&code.to_le_bytes());
            }
            for value in [return_eip, u32::from(old_cs), old_flags] {
                frame.extend_from_slice(&value.to_le_bytes());
            }
            self.mark_descriptor_accessed(mapped, code_address, &mut code_descriptor)?;
            let new_stack_esp = self.write_stack_frame(
                mapped,
                self.ss,
                old_esp,
                &frame,
                old_cpl == 3,
            )?;
            self.state.esp = new_stack_esp;
        }
        self.cs = SegmentCache { selector: target_selector, descriptor: code_descriptor, valid: true };
        self.cs_base = self.cs.descriptor.base;
        self.state.eip = target_offset;
        // Interrupt/trap entry clears TF, NT and RF. A VM86 transition
        // additionally clears VM after preserving its original value on stack.
        self.state.eflags &= !((1 << 8) | (1 << 14) | (1 << 16));
        if from_vm86 {
            self.state.eflags &= !(1 << 17);
        }
        if gate_type == 0x0e {
            self.state.eflags &= !(1 << 9);
        }
        Ok(())
    }

    fn resolve_code_segment(&mut self, selector: u16, mapped: &mut MappedImage) -> Result<SegmentCache, String> {
        if selector & 0xfffc == 0 {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
            return Err("far transfer through null CS selector (#GP)".into());
        }
        let (mut descriptor, address) = match self.read_selector_descriptor(selector, mapped) {
            Ok(result) => result,
            Err(error) => {
                if self.pending_guest_fault.is_none() && error.contains("#GP") {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
                }
                return Err(error);
            }
        };
        let cpl = self.current_cpl();
        if !descriptor.present() {
            self.pending_guest_fault = Some(GuestFault::SegmentNotPresent(u32::from(selector & 0xfffc)));
            return Err("far transfer target code segment not present (#NP)".into());
        }
        if let Err(error) = validate_segment_load(selector, descriptor, cpl, SegmentLoadKind::Code) {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
            return Err(error);
        }
        self.mark_descriptor_accessed(mapped, address, &mut descriptor)?;
        Ok(SegmentCache { selector, descriptor, valid: true })
    }

    fn load_segment(&mut self, index: u8, selector: u16, mapped: &mut MappedImage) -> Result<(), String> {
        if index == 1 {
            return Err("MOV cannot load CS; use a far control transfer".into());
        }
        let cpl = self.current_cpl();
        let kind = if index == 2 { SegmentLoadKind::Stack } else { SegmentLoadKind::Data };
        let cache = if selector & 0xfffc == 0 {
            if index == 2 {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                return Err("null selector cannot be loaded into SS (#GP)".into());
            }
            SegmentCache { selector, descriptor: SegmentDescriptor::decode([0; 8]), valid: false }
        } else {
            let (mut descriptor, address) = match self.read_selector_descriptor(selector, mapped) {
                Ok(result) => result,
                Err(error) => {
                    if self.pending_guest_fault.is_none() && error.contains("#GP") {
                        self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
                    }
                    return Err(error);
                }
            };
            if !descriptor.present() {
                let error_code = u32::from(selector & 0xfffc);
                self.pending_guest_fault = Some(if index == 2 {
                    GuestFault::StackSegment(error_code)
                } else {
                    GuestFault::SegmentNotPresent(error_code)
                });
                return Err(if index == 2 {
                    "SS segment not present (#SS)".into()
                } else {
                    "data segment not present (#NP)".into()
                });
            }
            if let Err(error) = validate_segment_load(selector, descriptor, cpl, kind) {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
                return Err(error);
            }
            self.mark_descriptor_accessed(mapped, address, &mut descriptor)?;
            SegmentCache { selector, descriptor, valid: true }
        };
        match index {
            0 => self.es = cache,
            2 => {
                self.ss = cache;
                self.interrupt_shadow = 2;
            }
            3 => self.ds = cache,
            4 => self.fs = cache,
            5 => self.gs = cache,
            _ => return Err(format!("unsupported segment register index {index}")),
        }
        Ok(())
    }

    fn restore_iret_flags(&self, popped: u32, operand_override: bool, old_cpl: u8) -> u32 {
        let current = self.state.eflags;
        let mut restored = if operand_override {
            // A 16-bit IRET restores only FLAGS and clears RF.
            (current & 0xffff_0000 & !(1 << 16)) | (popped & 0xffff)
        } else {
            popped
        };
        let iopl = ((current >> 12) & 3) as u8;
        if old_cpl != 0 {
            restored = (restored & !(3 << 12)) | (current & (3 << 12));
        }
        if old_cpl > iopl {
            restored = (restored & !(1 << 9)) | (current & (1 << 9));
        }
        restored | 0x2
    }

    fn near_target(&self, fallthrough: u32, displacement: i32, operand_override: bool) -> Result<u32, String> {
        // EIP is stored as a segment offset. Segment base is applied only
        // when translating the fetch, never folded into the architectural IP.
        if operand_override {
            let ip = fallthrough as u16;
            let target_ip = ip.wrapping_add(displacement as i16 as u16);
            Ok(u32::from(target_ip))
        } else {
            u32::try_from(i64::from(fallthrough) + i64::from(displacement))
                .map_err(|_| "relative near target outside 32-bit EIP range".into())
        }
    }

    fn validate_executable_va(
        &mut self,
        mapped: &mut MappedImage,
        linear: u32,
    ) -> Result<(), String> {
        self.read_linear_bytes(mapped, linear, 1, true).map(|_| ())
    }

    fn validate_code_offset(
        &mut self,
        mapped: &mut MappedImage,
        segment: SegmentCache,
        offset: u32,
    ) -> Result<(), String> {
        let linear = self.check_segment_access(segment, offset, 1, false, true, false)?;
        self.validate_executable_va(mapped, linear)
    }

    fn fetch_u8(&mut self, mapped: &mut MappedImage, address: u32) -> Result<u8, String> {
        let linear = self.check_segment_access(self.cs, address, 1, false, true, false)?;
        Ok(self.read_linear_bytes(mapped, linear, 1, true)?[0])
    }

    fn fetch_u32(&mut self, mapped: &mut MappedImage, address: u32) -> Result<u32, String> {
        let linear = self.check_segment_access(self.cs, address, 4, false, true, false)?;
        let bytes = self.read_linear_bytes(mapped, linear, 4, true)?;
        Ok(u32::from_le_bytes(bytes.try_into().expect("four-byte instruction read")))
    }

    fn fetch_u16(&mut self, mapped: &mut MappedImage, address: u32) -> Result<u16, String> {
        let linear = self.check_segment_access(self.cs, address, 2, false, true, false)?;
        let bytes = self.read_linear_bytes(mapped, linear, 2, true)?;
        Ok(u16::from_le_bytes(bytes.try_into().expect("two-byte instruction read")))
    }

    fn stack_offset_for_segment(segment: SegmentCache, esp: u32) -> u32 {
        if segment.descriptor.default_32_bit() { esp } else { esp & 0xffff }
    }

    fn adjusted_stack_pointer_for_segment(
        segment: SegmentCache,
        esp: u32,
        displacement: i64,
    ) -> Result<u32, String> {
        if segment.descriptor.default_32_bit() {
            let delta = if displacement >= 0 {
                u32::try_from(displacement).map_err(|_| "guest stack adjustment overflow")?
            } else {
                u32::try_from(displacement.unsigned_abs())
                    .map_err(|_| "guest stack adjustment overflow")?
                    .wrapping_neg()
            };
            // A 32-bit stack pointer is an architectural 32-bit register;
            // arithmetic wraps before SS limit checking and memory access.
            Ok(esp.wrapping_add(delta))
        } else {
            let sp = (esp as u16).wrapping_add(displacement as u16);
            Ok((esp & 0xffff_0000) | u32::from(sp))
        }
    }

    fn stack_offset_for_esp(&self, esp: u32) -> u32 {
        Self::stack_offset_for_segment(self.ss, esp)
    }

    fn adjusted_stack_pointer(&self, esp: u32, displacement: i64) -> Result<u32, String> {
        Self::adjusted_stack_pointer_for_segment(self.ss, esp, displacement)
    }

    fn invalidate_data_segments_for_cpl(&mut self, new_cpl: u8) {
        for cache in [&mut self.ds, &mut self.es, &mut self.fs, &mut self.gs] {
            if !cache.valid
                || cache.selector & 0xfffc == 0
                || validate_segment_load(cache.selector, cache.descriptor, new_cpl, SegmentLoadKind::Data).is_err()
            {
                cache.selector = 0;
                cache.valid = false;
            }
        }
    }

    fn check_segment_access(
        &mut self,
        cache: SegmentCache,
        offset: u32,
        width: usize,
        write: bool,
        execute: bool,
        stack: bool,
    ) -> Result<u32, String> {
        match cache.check_guest(offset, width, write, execute, stack) {
            Ok(linear) => Ok(linear),
            Err(fault) => self.raise_guest_fault(
                fault,
                format!("protected-mode segment access fault: {fault:?}"),
            ),
        }
    }

    fn check_stack_access(
        &mut self,
        offset: u32,
        width: usize,
        write: bool,
    ) -> Result<u32, String> {
        self.check_segment_access(self.ss, offset, width, write, false, true)
    }

    fn push(&mut self, value: u32) -> Result<(), String> {
        let new_esp = self.adjusted_stack_pointer(self.state.esp, -4)?;
        let offset = self.stack_offset_for_esp(new_esp);
        let linear = self.check_stack_access(offset, 4, true)?;
        self.memory.write_u32(linear, value)?;
        self.state.esp = new_esp;
        self.stack_words.push(value);
        Ok(())
    }

    fn push_mapped(&mut self, mapped: &mut MappedImage, value: u32) -> Result<(), String> {
        let new_esp = self.adjusted_stack_pointer(self.state.esp, -4)?;
        let offset = self.stack_offset_for_esp(new_esp);
        let linear = self.check_stack_access(offset, 4, true)?;
        self.write_mem(mapped, linear, 4, value)?;
        self.state.esp = new_esp;
        self.stack_words.push(value);
        Ok(())
    }

    fn push_guest_call_frame(
        &mut self,
        mapped: &mut MappedImage,
        arguments: &[u32],
    ) -> Result<(), String> {
        let argument_bytes = u32::try_from(arguments.len())
            .ok()
            .and_then(|count| count.checked_mul(4))
            .ok_or("guest callback argument frame overflow")?;
        let frame_bytes = 4u32.checked_add(argument_bytes)
            .ok_or("guest callback frame overflow")?;
        let mut frame = Vec::with_capacity(frame_bytes as usize);
        frame.extend_from_slice(&GUEST_CALL_RETURN_SENTINEL.to_le_bytes());
        for argument in arguments {
            frame.extend_from_slice(&argument.to_le_bytes());
        }
        // The entire callback frame, including 16-bit SP wrap, is translated
        // and preflighted before ESP or any stack byte is committed.
        let new_esp = self.write_stack_frame(
            mapped,
            self.ss,
            self.state.esp,
            &frame,
            self.current_cpl() == 3,
        )?;
        self.state.esp = new_esp;
        for argument in arguments.iter().rev() {
            self.stack_words.push(*argument);
        }
        self.stack_words.push(GUEST_CALL_RETURN_SENTINEL);
        Ok(())
    }

    fn pop32_mapped(&mut self, mapped: &mut MappedImage) -> Result<u32, String> {
        let offset = self.stack_offset_for_esp(self.state.esp);
        let linear = self.check_stack_access(offset, 4, false)?;
        let value = self.read_mem(mapped, linear, 4)?;
        self.adjust_esp(4)?;
        Ok(value)
    }

    fn push16_mapped(&mut self, mapped: &mut MappedImage, value: u16) -> Result<(), String> {
        let new_esp = self.adjusted_stack_pointer(self.state.esp, -2)?;
        let offset = self.stack_offset_for_esp(new_esp);
        let linear = self.check_stack_access(offset, 2, true)?;
        self.write_mem(mapped, linear, 2, u32::from(value))?;
        self.state.esp = new_esp;
        Ok(())
    }

    fn pop16_mapped(&mut self, mapped: &mut MappedImage) -> Result<u16, String> {
        let offset = self.stack_offset_for_esp(self.state.esp);
        let linear = self.check_stack_access(offset, 2, false)?;
        let value = self.read_mem(mapped, linear, 2)? as u16;
        self.adjust_esp(2)?;
        Ok(value)
    }

    fn pop32(&mut self) -> Result<u32, String> {
        let offset = self.stack_offset_for_esp(self.state.esp);
        let linear = self.check_stack_access(offset, 4, false)?;
        let value = self.memory.read_u32(linear)?;
        self.adjust_esp(4)?;
        Ok(value)
    }

    /// Pushes an operand-size-selected 16-bit value without changing upper ESP.
    fn push16(&mut self, value: u16) -> Result<(), String> {
        let new_esp = self.adjusted_stack_pointer(self.state.esp, -2)?;
        let offset = self.stack_offset_for_esp(new_esp);
        let linear = self.check_stack_access(offset, 2, true)?;
        self.memory.write_slice(linear, &value.to_le_bytes())?;
        self.state.esp = new_esp;
        Ok(())
    }

    /// Pops a 16-bit stack value using the active SS stack-address size.
    fn pop16(&mut self) -> Result<u16, String> {
        let offset = self.stack_offset_for_esp(self.state.esp);
        let linear = self.check_stack_access(offset, 2, false)?;
        let value = u16::from_le_bytes(
            self.memory
                .read_slice(linear, 2)?
                .try_into()
                .expect("two-byte stack read"),
        );
        self.adjust_esp(2)?;
        Ok(value)
    }

    fn adjust_esp(&mut self, displacement: i32) -> Result<(), String> {
        self.state.esp = self.adjusted_stack_pointer(self.state.esp, i64::from(displacement))?;
        Ok(())
    }

    fn trace_control_transfer(
        &self,
        kind: &str,
        instruction_address: u32,
        new_eip: u32,
        esp_before: u32,
        esp_after: u32,
        target: Option<u32>,
        return_address: Option<u32>,
    ) {
        if !control_flow_trace_enabled() {
            return;
        }
        let target = target.map_or_else(|| "none".to_string(), |value| format!("{value:#010x}"));
        let return_address =
            return_address.map_or_else(|| "none".to_string(), |value| format!("{value:#010x}"));
        eprintln!(
            "CF_TRANSFER kind={kind} instruction={instruction_address:#010x} old_eip={instruction_address:#010x} new_eip={new_eip:#010x} esp_before={esp_before:#010x} esp_after={esp_after:#010x} target={target} return_address={return_address}"
        );
    }

    fn collect_initterm_callbacks(
        &mut self,
        mapped: &mut MappedImage,
        start: u32,
        end: u32,
    ) -> Result<Vec<u32>, String> {
        if end < start {
            return Err(format!(
                "_initterm range is inverted: start {start:#010x} > end {end:#010x}"
            ));
        }
        if (end - start) % 4 != 0 {
            return Err(format!(
                "_initterm range is not dword-aligned: start {start:#010x}, end {end:#010x}"
            ));
        }
        let count = (end - start) / 4;
        if count > 1_000_000 {
            return Err(format!("_initterm range is too large: {count} entries"));
        }
        let mut callbacks = Vec::new();
        for index in 0..count {
            let slot = start
                .checked_add(index * 4)
                .ok_or("_initterm table address overflow")?;
            let target = self.read_mem(mapped, slot, 4)?;
            if target == 0 {
                continue;
            }
            self.validate_executable_va(mapped, target).map_err(|error| {
                format!("_initterm callback {target:#010x} is not executable: {error}")
            })?;
            callbacks.push(target);
        }
        Ok(callbacks)
    }

    fn start_pending_guest_call(
        &mut self,
        mapped: &mut MappedImage,
        target: u32,
        arguments: &[u32],
    ) -> Result<(), String> {
        self.validate_executable_va(mapped, target)?;
        let instruction_address = self.state.eip;
        let esp_before = self.state.esp;
        self.push_guest_call_frame(mapped, arguments)?;
        self.state.eip = target;
        self.trace_control_transfer(
            "pending_guest_call",
            instruction_address,
            target,
            esp_before,
            self.state.esp,
            Some(target),
            Some(GUEST_CALL_RETURN_SENTINEL),
        );
        Ok(())
    }

    fn finish_pending_frame(
        &mut self,
        mapped: &mut MappedImage,
        frame: PendingGuestCallbacks,
        final_eax: u32,
    ) -> Result<(), String> {
        let instruction_address = self.state.eip;
        let esp_before = self.state.esp;
        self.state.eax = final_eax;
        if frame.cleanup_bytes != 0 {
            let cleanup = i32::try_from(frame.cleanup_bytes)
                .map_err(|_| "provider callback stack cleanup overflow")?;
            self.adjust_esp(cleanup)?;
        }
        self.validate_executable_va(mapped, frame.return_address)?;
        self.state.eip = frame.return_address;
        self.trace_control_transfer(
            "pending_guest_return",
            instruction_address,
            frame.return_address,
            esp_before,
            self.state.esp,
            None,
            Some(frame.return_address),
        );
        Ok(())
    }

    fn invoke_synthetic_provider_sync(
        &mut self,
        mapped: &mut MappedImage,
        registry: &GuestCallRegistry,
        crt: &mut CrtState,
        target: u32,
        arguments: &[u32],
    ) -> Result<u32, String> {
        let (registration, identity) = registry
            .resolve_by_target(super::dispatch::GuestFunctionAddress(target))
            .map_err(|e| format!("pending provider target {target:#010x} rejected: {e:?}"))?;
        if registration.implementation == InternalProvider::NativeGuest {
            return Err(format!(
                "pending provider target {target:#010x} is native guest code"
            ));
        }
        let frame = GuestCallFrame {
            return_address: GUEST_CALL_RETURN_SENTINEL,
            ecx: self.state.ecx,
            argument_base: 0,
            arguments: arguments.to_vec(),
        };
        let result = {
            let mut io = CpuGuestIo { cpu: RefCell::new(self), mapped: RefCell::new(mapped) };
            registry
                .invoke_with_io(&identity, target, &frame, crt, &mut io)
                .map_err(|e| format!("pending provider invocation failed: {e:?}"))?
        };
        match result {
            ProviderReturn::U32(value) => Ok(value),
            ProviderReturn::Void => Ok(self.state.eax),
            ProviderReturn::GuestPointer(address) => Ok(address),
            other => Err(format!(
                "pending provider {target:#010x} returned unsupported action {other:?}"
            )),
        }
    }

    fn advance_window_creation(
        &mut self,
        mapped: &mut MappedImage,
        registry: &GuestCallRegistry,
        crt: &mut CrtState,
        mut frame: PendingGuestCallbacks,
    ) -> Result<(), String> {
        let mut state = frame
            .window_creation
            .take()
            .ok_or("missing window creation state")?;
        loop {
            match state.phase {
                WindowPhase::Start => {
                    state.phase = WindowPhase::AfterHook;
                    if let Some((target, arguments)) = state.hook.take() {
                        frame.window_creation = Some(state);
                        self.pending_callbacks.push(frame);
                        return self.start_pending_guest_call(mapped, target, &arguments);
                    }
                }
                WindowPhase::AfterHook => {
                    let target = crt.window_proc.get(&state.hwnd).copied().unwrap_or(0);
                    if target == 0 {
                        crt.window_proc.remove(&state.hwnd);
                        crt.window_long.retain(|(hwnd, _), _| *hwnd != state.hwnd);
                        crt.window_menu.remove(&state.hwnd);
                        crt.window_text.remove(&state.hwnd);
                        return self.finish_pending_frame(mapped, frame, 0);
                    }
                    state.phase = WindowPhase::AfterNcCreate;
                    let arguments = [state.hwnd, 0x81, 0, state.create_struct];
                    if (0x7ffe_0000..0x7fff_0000).contains(&target) {
                        let result = self.invoke_synthetic_provider_sync(
                            mapped, registry, crt, target, &arguments,
                        )?;
                        self.state.eax = result;
                        continue;
                    }
                    frame.window_creation = Some(state);
                    self.pending_callbacks.push(frame);
                    return self.start_pending_guest_call(mapped, target, &arguments);
                }
                WindowPhase::AfterNcCreate => {
                    if self.state.eax == 0 {
                        crt.window_proc.remove(&state.hwnd);
                        crt.window_long.retain(|(hwnd, _), _| *hwnd != state.hwnd);
                        crt.window_menu.remove(&state.hwnd);
                        crt.window_text.remove(&state.hwnd);
                        return self.finish_pending_frame(mapped, frame, 0);
                    }
                    let target = crt.window_proc.get(&state.hwnd).copied().unwrap_or(0);
                    if target == 0 {
                        crt.window_proc.remove(&state.hwnd);
                        crt.window_long.retain(|(hwnd, _), _| *hwnd != state.hwnd);
                        crt.window_menu.remove(&state.hwnd);
                        crt.window_text.remove(&state.hwnd);
                        return self.finish_pending_frame(mapped, frame, 0);
                    }
                    state.phase = WindowPhase::AfterCreate;
                    let arguments = [state.hwnd, 1, 0, state.create_struct];
                    if (0x7ffe_0000..0x7fff_0000).contains(&target) {
                        let result = self.invoke_synthetic_provider_sync(
                            mapped, registry, crt, target, &arguments,
                        )?;
                        self.state.eax = result;
                        continue;
                    }
                    frame.window_creation = Some(state);
                    self.pending_callbacks.push(frame);
                    return self.start_pending_guest_call(mapped, target, &arguments);
                }
                WindowPhase::AfterCreate => {
                    // WM_CREATE: nonzero (except -1) means success; -1 means failure.
                    if self.state.eax == u32::MAX {
                        crt.window_proc.remove(&state.hwnd);
                        crt.window_long.retain(|(hwnd, _), _| *hwnd != state.hwnd);
                        crt.window_menu.remove(&state.hwnd);
                        crt.window_text.remove(&state.hwnd);
                        return self.finish_pending_frame(mapped, frame, 0);
                    }
                    return self.finish_pending_frame(mapped, frame, state.hwnd);
                }
            }
        }
    }

    fn continue_pending_callbacks(
        &mut self,
        mapped: &mut MappedImage,
        registry: Option<&GuestCallRegistry>,
        crt: Option<&mut CrtState>,
    ) -> Result<(), String> {
        let mut frame = self
            .pending_callbacks
            .pop()
            .ok_or("pending callback frame disappeared")?;
        if frame.window_creation.is_some() {
            let (Some(registry), Some(crt)) = (registry, crt) else {
                return Err("window creation continuation requires dispatch context".into());
            };
            return self.advance_window_creation(mapped, registry, crt, frame);
        }
        let next_call = if frame.next_index < frame.callbacks.len() {
            let call = frame.callbacks[frame.next_index].clone();
            frame.next_index += 1;
            Some(call)
        } else {
            None
        };
        if let Some((target, arguments)) = next_call {
            self.pending_callbacks.push(frame);
            return self.start_pending_guest_call(mapped, target, &arguments);
        }
        let final_eax = frame.final_eax.unwrap_or(self.state.eax);
        self.finish_pending_frame(mapped, frame, final_eax)
    }

    fn read_reg32(&self, index: u8) -> u32 {
        match index & 7 {
            0 => self.state.eax,
            1 => self.state.ecx,
            2 => self.state.edx,
            3 => self.state.ebx,
            4 => self.state.esp,
            5 => self.state.ebp,
            6 => self.state.esi,
            7 => self.state.edi,
            _ => unreachable!(),
        }
    }

    fn write_reg32(&mut self, index: u8, value: u32) {
        match index & 7 {
            0 => self.state.eax = value,
            1 => self.state.ecx = value,
            2 => self.state.edx = value,
            3 => self.state.ebx = value,
            4 => self.state.esp = value,
            5 => self.state.ebp = value,
            6 => self.state.esi = value,
            7 => self.state.edi = value,
            _ => unreachable!(),
        }
    }

    fn read_reg8(&self, index: u8) -> u8 {
        match index & 7 {
            0..=3 => (self.read_reg32(index) & 0xff) as u8,
            high => ((self.read_reg32(high - 4) >> 8) & 0xff) as u8,
        }
    }

    fn write_reg8(&mut self, index: u8, value: u8) {
        match index & 7 {
            0..=3 => {
                let old = self.read_reg32(index);
                self.write_reg32(index, (old & !0xff) | u32::from(value));
            }
            high => {
                let old = self.read_reg32(high - 4);
                self.write_reg32(high - 4, (old & !0xff00) | (u32::from(value) << 8));
            }
        }
    }

    fn read_reg16(&self, index: u8) -> u16 {
        (self.read_reg32(index) & 0xffff) as u16
    }

    fn write_reg16(&mut self, index: u8, value: u16) {
        let old = self.read_reg32(index);
        self.write_reg32(index, (old & 0xffff_0000) | u32::from(value));
    }

    fn read_rm16(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
    ) -> Result<u16, String> {
        if rm.is_reg {
            Ok(self.read_reg16(rm.rm_reg))
        } else {
            Ok(self.read_mem(mapped, self.checked_effective_address(rm, fs_override, 2, false)?, 2)? as u16)
        }
    }

    fn write_rm16(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        value: u16,
    ) -> Result<(), String> {
        if rm.is_reg {
            self.write_reg16(rm.rm_reg, value);
            Ok(())
        } else {
            self.write_mem(
                mapped,
                self.checked_effective_address(rm, fs_override, 2, true)?,
                2,
                u32::from(value),
            )
        }
    }

    fn translate_linear(
        &mut self,
        mapped: &mut MappedImage,
        linear: u32,
        write: bool,
        execute: bool,
    ) -> Result<u32, String> {
        let user_access = self.current_cpl() == 3;
        self.translate_linear_for_access(mapped, linear, write, execute, user_access)
    }

    fn translate_linear_for_access(
        &mut self,
        mapped: &mut MappedImage,
        linear: u32,
        write: bool,
        _execute: bool,
        user_access: bool,
    ) -> Result<u32, String> {
        if self.cr0 & (1 << 31) == 0 {
            return Ok(linear);
        }
        let context = PagingContext {
            cr0: self.cr0,
            cr3: self.cr3,
            cr4: self.cr4,
        };
        let result = {
            let mut physical = CpuPhysicalMemory { guest: &mut self.memory, mapped };
            paging::translate(
                &mut physical,
                context,
                linear,
                PageAccess { write, user: user_access },
            )
        };
        match result {
            Ok(physical) => Ok(physical),
            Err(fault) => {
                self.cr2 = fault.linear;
                self.pending_guest_fault = Some(GuestFault::PageFault(fault.error_code));
                Err(format!(
                    "guest linear page fault at {:#010x} (error {:#x}, #PF)",
                    fault.linear, fault.error_code
                ))
            }
        }
    }

    fn read_linear_bytes(
        &mut self,
        mapped: &mut MappedImage,
        address: u32,
        width: usize,
        execute: bool,
    ) -> Result<Vec<u8>, String> {
        let user_access = self.current_cpl() == 3;
        self.read_linear_bytes_for_access(mapped, address, width, execute, user_access)
    }

    fn read_linear_bytes_for_access(
        &mut self,
        mapped: &mut MappedImage,
        address: u32,
        width: usize,
        execute: bool,
        user_access: bool,
    ) -> Result<Vec<u8>, String> {
        let mut output = Vec::with_capacity(width);
        let mut offset = 0usize;
        while offset < width {
            let linear = address.checked_add(u32::try_from(offset).map_err(|_| "linear read offset overflow")?)
                .ok_or("linear read address overflow")?;
            let page_remaining = 0x1000usize - (linear as usize & 0x0fff);
            let chunk = (width - offset).min(page_remaining);
            let physical = self.translate_linear_for_access(mapped, linear, false, execute, user_access)?;
            if self.memory.contains(physical, chunk) {
                // The 80386 paging format has no NX bit. Guest RAM remains
                // executable when its linear page is present; PE section
                // execute metadata applies only to mapped-image backing.
                output.extend_from_slice(self.memory.read_slice(physical, chunk)?);
            } else if execute {
                output.extend_from_slice(mapped.read_executable_va(physical, chunk)?);
            } else {
                output.extend_from_slice(mapped.read_va(physical, chunk)?);
            }
            offset += chunk;
        }
        Ok(output)
    }

    fn write_linear_bytes(
        &mut self,
        mapped: &mut MappedImage,
        address: u32,
        data: &[u8],
    ) -> Result<(), String> {
        let user_access = self.current_cpl() == 3;
        self.write_linear_bytes_for_access(mapped, address, data, user_access)
    }

    fn write_linear_regions_for_access(
        &mut self,
        mapped: &mut MappedImage,
        regions: &[(u32, &[u8])],
        user_access: bool,
    ) -> Result<(), String> {
        let mut chunks = Vec::new();
        for (region_index, (address, data)) in regions.iter().enumerate() {
            let mut offset = 0usize;
            while offset < data.len() {
                let linear = address.checked_add(u32::try_from(offset).map_err(|_| "linear write offset overflow")?)
                    .ok_or("linear write address overflow")?;
                let page_remaining = 0x1000usize - (linear as usize & 0x0fff);
                let length = (data.len() - offset).min(page_remaining);
                let physical = self.translate_linear_for_access(mapped, linear, true, false, user_access)?;
                let guest_memory = self.memory.contains(physical, length);
                if !guest_memory {
                    mapped.validate_write_va(physical, length)?;
                }
                chunks.push((physical, region_index, offset, length, guest_memory));
                offset += length;
            }
        }
        // All page translations and backing ranges across every region have
        // succeeded. Only now commit the first byte.
        for (physical, region_index, offset, length, guest_memory) in chunks {
            let data = regions[region_index].1;
            if guest_memory {
                self.memory.write_slice(physical, &data[offset..offset + length])?;
            } else {
                mapped.write_va(physical, &data[offset..offset + length])?;
            }
        }
        Ok(())
    }

    fn write_linear_bytes_for_access(
        &mut self,
        mapped: &mut MappedImage,
        address: u32,
        data: &[u8],
        user_access: bool,
    ) -> Result<(), String> {
        self.write_linear_regions_for_access(mapped, &[(address, data)], user_access)
    }

    fn read_stack_frame(
        &mut self,
        mapped: &mut MappedImage,
        stack: SegmentCache,
        esp: u32,
        length: usize,
        slot_size: usize,
        user_access: bool,
    ) -> Result<Vec<u8>, String> {
        if slot_size == 0 || length % slot_size != 0 {
            return self.raise_guest_fault(GuestFault::StackSegment(0), "invalid stack frame slot layout (#SS)");
        }
        let start = Self::stack_offset_for_segment(stack, esp);
        if stack.descriptor.default_32_bit() {
            let linear = self.check_segment_access(stack, start, length, false, false, true)?;
            return self.read_linear_bytes_for_access(mapped, linear, length, false, user_access);
        }
        if length > 0x1_0000 {
            return self.raise_guest_fault(GuestFault::StackSegment(0), "16-bit guest stack frame exceeds one stack address space (#SS)");
        }
        for offset in (0..length).step_by(slot_size) {
            let slot_start = (start as usize + offset) & 0xffff;
            if slot_start + slot_size > 0x1_0000 {
                return self.raise_guest_fault(GuestFault::StackSegment(0), "stack slot crosses 16-bit SS limit (#SS)");
            }
        }
        let first_len = length.min(0x1_0000usize - start as usize);
        let first_linear = self.check_segment_access(stack, start, first_len, false, false, true)?;
        let mut output = self.read_linear_bytes_for_access(mapped, first_linear, first_len, false, user_access)?;
        if first_len < length {
            let second_len = length - first_len;
            let second_linear = self.check_segment_access(stack, 0, second_len, false, false, true)?;
            output.extend_from_slice(
                &self.read_linear_bytes_for_access(mapped, second_linear, second_len, false, user_access)?,
            );
        }
        Ok(output)
    }

    fn write_stack_frame(
        &mut self,
        mapped: &mut MappedImage,
        stack: SegmentCache,
        old_esp: u32,
        frame: &[u8],
        user_access: bool,
    ) -> Result<u32, String> {
        let new_esp = Self::adjusted_stack_pointer_for_segment(
            stack,
            old_esp,
            -i64::try_from(frame.len()).map_err(|_| "guest stack frame too large")?,
        )?;
        let start = Self::stack_offset_for_segment(stack, new_esp);
        if frame.len() % 4 != 0 {
            return self.raise_guest_fault(GuestFault::StackSegment(0), "invalid dword stack frame layout (#SS)");
        }
        if stack.descriptor.default_32_bit() {
            let linear = self.check_segment_access(stack, start, frame.len(), true, false, true)?;
            self.write_linear_bytes_for_access(mapped, linear, frame, user_access)?;
        } else {
            if frame.len() > 0x1_0000 {
                return self.raise_guest_fault(GuestFault::StackSegment(0), "16-bit guest stack frame exceeds one stack address space (#SS)");
            }
            for offset in (0..frame.len()).step_by(4) {
                let slot_start = (start as usize + offset) & 0xffff;
                if slot_start + 4 > 0x1_0000 {
                    return self.raise_guest_fault(GuestFault::StackSegment(0), "dword stack slot crosses 16-bit SS limit (#SS)");
                }
            }
            let first_len = frame.len().min(0x1_0000usize - start as usize);
            let first_linear = self.check_segment_access(stack, start, first_len, true, false, true)?;
            if first_len == frame.len() {
                self.write_linear_bytes_for_access(mapped, first_linear, frame, user_access)?;
            } else {
                let second = &frame[first_len..];
                let second_linear = self.check_segment_access(stack, 0, second.len(), true, false, true)?;
                self.write_linear_regions_for_access(
                    mapped,
                    &[(first_linear, &frame[..first_len]), (second_linear, second)],
                    user_access,
                )?;
            }
        }
        Ok(new_esp)
    }

    fn read_mem(&mut self, mapped: &mut MappedImage, address: u32, width: usize) -> Result<u32, String> {
        if width > 4 {
            return Err(format!("unsupported scalar guest read width {width}"));
        }
        let bytes = self.read_linear_bytes(mapped, address, width, false).map_err(|error| {
            format!(
                "guest data read failed: EIP={:#010x}, address={:#010x}, width={:#x}, ESP={:#010x}, EBP={:#010x}, EAX={:#010x}, EBX={:#010x}, ECX={:#010x}, EDX={:#010x}, ESI={:#010x}, EDI={:#010x}: {}",
                self.state.eip, address, width, self.state.esp, self.state.ebp,
                self.state.eax, self.state.ebx, self.state.ecx, self.state.edx,
                self.state.esi, self.state.edi, error
            )
        })?;
        let mut buf = [0u8; 4];
        buf[..width].copy_from_slice(&bytes);
        if self.debug_access_active {
            self.record_data_breakpoint_hits(address, width, false);
        }
        Ok(u32::from_le_bytes(buf))
    }

    fn write_mem(
        &mut self,
        mapped: &mut MappedImage,
        address: u32,
        width: usize,
        value: u32,
    ) -> Result<(), String> {
        if width > 4 {
            return Err(format!("unsupported scalar guest write width {width}"));
        }
        self.write_linear_bytes(mapped, address, &value.to_le_bytes()[..width])?;
        if self.debug_access_active {
            self.record_data_breakpoint_hits(address, width, true);
        }
        Ok(())
    }

    fn read_system_mem(&mut self, mapped: &mut MappedImage, address: u32, width: usize) -> Result<u32, String> {
        if width > 4 {
            return Err(format!("unsupported scalar system read width {width}"));
        }
        let bytes = self.read_linear_bytes_for_access(mapped, address, width, false, false)?;
        let mut buf = [0u8; 4];
        buf[..width].copy_from_slice(&bytes);
        Ok(u32::from_le_bytes(buf))
    }

    fn write_system_mem(
        &mut self,
        mapped: &mut MappedImage,
        address: u32,
        width: usize,
        value: u32,
    ) -> Result<(), String> {
        if width > 4 {
            return Err(format!("unsupported scalar system write width {width}"));
        }
        self.write_linear_bytes_for_access(mapped, address, &value.to_le_bytes()[..width], false)
    }

    fn decode_modrm(&mut self, mapped: &mut MappedImage, start: u32, address_override: bool) -> Result<DecodedRm, String> {
        let mut cursor = start;
        let modrm = self.fetch_u8(mapped, cursor)?;
        cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
        let mode = modrm >> 6;
        let reg_field = (modrm >> 3) & 7;
        let rm = modrm & 7;
        if mode == 3 {
            return Ok(DecodedRm {
                reg_field,
                is_reg: true,
                rm_reg: rm,
                offset: 0,
                consumed: cursor - start,
                default_ss: false,
            });
        }
        let mut offset: u32 = 0;
        let mut default_ss = false;
        if address_override {
            let bx = u32::from(self.read_reg16(3));
            let bp = u32::from(self.read_reg16(5));
            let si = u32::from(self.read_reg16(6));
            let di = u32::from(self.read_reg16(7));
            let base = match rm {
                0 => bx.wrapping_add(si),
                1 => bx.wrapping_add(di),
                2 => bp.wrapping_add(si),
                3 => bp.wrapping_add(di),
                4 => si,
                5 => di,
                6 if mode == 0 => 0,
                6 => bp,
                7 => bx,
                _ => unreachable!(),
            };
            default_ss = matches!(rm, 2 | 3) || (rm == 6 && mode != 0);
            offset = match mode {
                0 if rm == 6 => {
                    let disp = self.fetch_u16(mapped, cursor)?;
                    cursor = cursor.checked_add(2).ok_or("EIP overflow")?;
                    u32::from(disp)
                }
                0 => base,
                1 => {
                    let disp = self.fetch_u8(mapped, cursor)? as i8 as i16 as u16;
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                    base.wrapping_add(u32::from(disp))
                }
                2 => {
                    let disp = self.fetch_u16(mapped, cursor)? as i16 as i32 as u16;
                    cursor = cursor.checked_add(2).ok_or("EIP overflow")?;
                    base.wrapping_add(u32::from(disp))
                }
                _ => unreachable!(),
            } & 0xffff;
        } else if rm == 4 {
            let sib = self.fetch_u8(mapped, cursor)?;
            cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
            let scale = sib >> 6;
            let index = (sib >> 3) & 7;
            let base = sib & 7;
            default_ss = !(mode == 0 && base == 5) && (base == 4 || base == 5);
            if !(mode == 0 && base == 5) {
                offset = offset.wrapping_add(self.read_reg32(base));
            }
            if index != 4 {
                let index_value = self.read_reg32(index).wrapping_shl(scale as u32);
                offset = offset.wrapping_add(index_value);
            }
            match mode {
                0 if base == 5 => {
                    let disp = self.fetch_u32(mapped, cursor)?;
                    cursor = cursor.checked_add(4).ok_or("EIP overflow")?;
                    offset = offset.wrapping_add(disp);
                }
                1 => {
                    let disp = self.fetch_u8(mapped, cursor)? as i8 as i32 as u32;
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                    offset = offset.wrapping_add(disp);
                }
                2 => {
                    let disp = self.fetch_u32(mapped, cursor)?;
                    cursor = cursor.checked_add(4).ok_or("EIP overflow")?;
                    offset = offset.wrapping_add(disp);
                }
                _ => {}
            }
        } else if mode == 0 && rm == 5 {
            offset = self.fetch_u32(mapped, cursor)?;
            cursor = cursor.checked_add(4).ok_or("EIP overflow")?;
        } else {
            default_ss = rm == 4 || rm == 5;
            offset = self.read_reg32(rm);
            match mode {
                0 => {}
                1 => {
                    let disp = self.fetch_u8(mapped, cursor)? as i8 as i32 as u32;
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                    offset = offset.wrapping_add(disp);
                }
                2 => {
                    let disp = self.fetch_u32(mapped, cursor)?;
                    cursor = cursor.checked_add(4).ok_or("EIP overflow")?;
                    offset = offset.wrapping_add(disp);
                }
                _ => unreachable!(),
            }
        }
        Ok(DecodedRm {
            reg_field,
            is_reg: false,
            rm_reg: rm,
            offset,
            consumed: cursor - start,
            default_ss,
        })
    }

    fn checked_moffs_address(&mut self, offset: u32, _fs_override: bool, width: usize, write: bool) -> Result<u32, String> {
        let (cache, stack) = match self.active_segment_override {
            Some(0) => (self.es, false),
            Some(1) => (self.cs, false),
            Some(2) => (self.ss, true),
            Some(3) => (self.ds, false),
            Some(4) => (self.fs, false),
            Some(5) => (self.gs, false),
            _ => (self.ds, false),
        };
        self.check_segment_access(cache, offset, width, write, false, stack)
    }

    fn checked_effective_address(
        &mut self,
        rm: &DecodedRm,
        _fs_override: bool,
        width: usize,
        write: bool,
    ) -> Result<u32, String> {
        let (cache, stack) = match self.active_segment_override {
            Some(0) => (self.es, false),
            Some(1) => (self.cs, false),
            Some(2) => (self.ss, true),
            Some(3) => (self.ds, false),
            Some(4) => (self.fs, false),
            Some(5) => (self.gs, false),
            _ if rm.default_ss => (self.ss, true),
            _ => (self.ds, false),
        };
        self.check_segment_access(cache, rm.offset, width, write, false, stack)
    }

    fn read_rm32(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
    ) -> Result<u32, String> {
        if rm.is_reg {
            Ok(self.read_reg32(rm.rm_reg))
        } else {
            self.read_mem(mapped, self.checked_effective_address(rm, fs_override, 4, false)?, 4)
        }
    }

    fn write_rm32(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        value: u32,
    ) -> Result<(), String> {
        if rm.is_reg {
            self.write_reg32(rm.rm_reg, value);
            Ok(())
        } else {
            self.write_mem(mapped, self.checked_effective_address(rm, fs_override, 4, true)?, 4, value)
        }
    }

    fn read_rm8(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
    ) -> Result<u8, String> {
        if rm.is_reg {
            Ok(self.read_reg8(rm.rm_reg))
        } else {
            Ok(self.read_mem(mapped, self.checked_effective_address(rm, fs_override, 1, false)?, 1)? as u8)
        }
    }

    fn write_rm8(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        value: u8,
    ) -> Result<(), String> {
        if rm.is_reg {
            self.write_reg8(rm.rm_reg, value);
            Ok(())
        } else {
            self.write_mem(
                mapped,
                self.checked_effective_address(rm, fs_override, 1, true)?,
                1,
                u32::from(value),
            )
        }
    }
}

struct DecodedRm {
    reg_field: u8,
    is_reg: bool,
    rm_reg: u8,
    offset: u32,
    consumed: u32,
    default_ss: bool,
}

struct CpuGuestIo<'a> {
    // GuestIo exposes read methods through shared references. RefCell keeps
    // that provider API stable while allowing the paging-aware CPU read path
    // to update accessed bits and CR2/fault state.
    cpu: RefCell<&'a mut Cpu>,
    mapped: RefCell<&'a mut MappedImage>,
}

impl GuestIo for CpuGuestIo<'_> {
    fn read_u32(&self, address: u32) -> Result<u32, String> {
        let mut cpu = self.cpu.borrow_mut();
        let mut mapped = self.mapped.borrow_mut();
        cpu.read_mem(&mut **mapped, address, 4)
    }
    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
        let mut cpu = self.cpu.borrow_mut();
        let mut mapped = self.mapped.borrow_mut();
        cpu.write_mem(&mut **mapped, address, 4, value)
    }
    fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
        let mut cpu = self.cpu.borrow_mut();
        let mut mapped = self.mapped.borrow_mut();
        cpu.write_linear_bytes(&mut **mapped, address, bytes)
    }
    fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
        let mut cpu = self.cpu.borrow_mut();
        let mut mapped = self.mapped.borrow_mut();
        cpu.read_linear_bytes(&mut **mapped, address, length, false)
    }
    fn allocate(&mut self, size: u32) -> Result<u32, String> {
        self.cpu.borrow_mut().memory.allocate(size)
    }
    fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String> {
        self.cpu.borrow_mut().memory.allocate_aligned(size, alignment)
    }
    fn free(&mut self, address: u32) -> Result<(), String> {
        self.cpu.borrow_mut().memory.free(address)
    }
    fn allocation_size(&self, address: u32) -> Result<u32, String> {
        self.cpu.borrow().memory.allocation_size(address)
    }
}

const FLAG_CF: u32 = 1 << 0;
const FLAG_PF: u32 = 1 << 2;
const FLAG_AF: u32 = 1 << 4;
const FLAG_ZF: u32 = 1 << 6;
const FLAG_SF: u32 = 1 << 7;
const FLAG_OF: u32 = 1 << 11;
const ALU_FLAGS_MASK: u32 = FLAG_CF | FLAG_PF | FLAG_AF | FLAG_ZF | FLAG_SF | FLAG_OF;

impl Cpu {
    fn sign_extend(value: u32, bits: u32) -> i128 {
        let shift = 128 - bits;
        ((value as i128) << shift) >> shift
    }

    fn parity(value: u32) -> bool {
        (value as u8).count_ones() % 2 == 0
    }

    fn result_flags(result: u32, bits: u32) -> u32 {
        let mut flags = 0;
        if result == 0 {
            flags |= FLAG_ZF;
        }
        if (result & (1u32 << (bits - 1))) != 0 {
            flags |= FLAG_SF;
        }
        if Self::parity(result) {
            flags |= FLAG_PF;
        }
        flags
    }

    /// Computes an ALU operation and the modified flag bits without mutating
    /// CPU state. `op` matches x86 group-1 extensions: ADD, OR, ADC, SBB,
    /// AND, SUB, XOR, CMP. Width is 8 or 32.
    fn compute_alu(op: u8, a: u32, b: u32, bits: u32, carry_in: bool) -> (u32, u32) {
        let mask: u64 = if bits == 32 {
            u64::from(u32::MAX)
        } else {
            (1u64 << bits) - 1
        };
        let a64 = u64::from(a) & mask;
        let b64 = u64::from(b) & mask;
        match op {
            0 | 2 => {
                let cin = if op == 2 && carry_in { 1 } else { 0 };
                let sum = a64 + b64 + cin;
                let result = (sum & mask) as u32;
                let cf = sum > mask;
                let signed =
                    Self::sign_extend(a, bits) + Self::sign_extend(b, bits) + i128::from(cin);
                let limit = 1i128 << (bits - 1);
                let of = signed < -limit || signed >= limit;
                let af = ((a64 ^ b64 ^ u64::from(result)) & 0x10) != 0;
                let mut flags = Self::result_flags(result, bits);
                if cf {
                    flags |= FLAG_CF;
                }
                if of {
                    flags |= FLAG_OF;
                }
                if af {
                    flags |= FLAG_AF;
                }
                (result, flags)
            }
            3 | 5 | 7 => {
                let borrow = if op == 3 && carry_in { 1 } else { 0 };
                let cf = a64 < b64 + borrow;
                let result = (a64.wrapping_sub(b64).wrapping_sub(borrow) & mask) as u32;
                let signed =
                    Self::sign_extend(a, bits) - Self::sign_extend(b, bits) - i128::from(borrow);
                let limit = 1i128 << (bits - 1);
                let of = signed < -limit || signed >= limit;
                let af = ((a64 ^ b64 ^ u64::from(result)) & 0x10) != 0;
                let mut flags = Self::result_flags(result, bits);
                if cf {
                    flags |= FLAG_CF;
                }
                if of {
                    flags |= FLAG_OF;
                }
                if af {
                    flags |= FLAG_AF;
                }
                (result, flags)
            }
            1 | 4 | 6 => {
                let result = match op {
                    1 => a64 | b64,
                    4 => a64 & b64,
                    6 => a64 ^ b64,
                    _ => unreachable!(),
                } as u32
                    & mask as u32;
                let flags = Self::result_flags(result, bits);
                (result, flags)
            }
            _ => unreachable!("invalid ALU operation {op}"),
        }
    }

    fn apply_flags(&mut self, flags: u32) {
        self.state.eflags = (self.state.eflags & !ALU_FLAGS_MASK) | (flags & ALU_FLAGS_MASK);
    }

    fn condition(&self, code: u8) -> bool {
        let cf = self.state.eflags & FLAG_CF != 0;
        let pf = self.state.eflags & FLAG_PF != 0;
        let zf = self.state.eflags & FLAG_ZF != 0;
        let sf = self.state.eflags & FLAG_SF != 0;
        let of = self.state.eflags & FLAG_OF != 0;
        match code & 0x0f {
            0x0 => of,
            0x1 => !of,
            0x2 => cf,
            0x3 => !cf,
            0x4 => zf,
            0x5 => !zf,
            0x6 => cf || zf,
            0x7 => !cf && !zf,
            0x8 => sf,
            0x9 => !sf,
            0xa => pf,
            0xb => !pf,
            0xc => sf != of,
            0xd => sf == of,
            0xe => zf || (sf != of),
            0xf => !zf && (sf == of),
            _ => unreachable!(),
        }
    }

    fn alu_rm32(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        op: u8,
        rhs: u32,
    ) -> Result<(), String> {
        let lhs = self.read_rm32(mapped, rm, fs_override)?;
        let carry = self.state.eflags & FLAG_CF != 0;
        let (result, flags) = Self::compute_alu(op, lhs, rhs, 32, carry);
        if op != 7 {
            self.write_rm32(mapped, rm, fs_override, result)?;
        }
        self.apply_flags(flags);
        Ok(())
    }

    fn alu_rm16(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        op: u8,
        rhs: u16,
    ) -> Result<(), String> {
        let lhs = u32::from(self.read_rm16(mapped, rm, fs_override)?);
        let carry = self.state.eflags & FLAG_CF != 0;
        let (result, flags) = Self::compute_alu(op, lhs, u32::from(rhs), 16, carry);
        if op != 7 {
            self.write_rm16(mapped, rm, fs_override, result as u16)?;
        }
        self.apply_flags(flags);
        Ok(())
    }

    fn alu_rm8(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        op: u8,
        rhs: u8,
    ) -> Result<(), String> {
        let lhs = u32::from(self.read_rm8(mapped, rm, fs_override)?);
        let carry = self.state.eflags & FLAG_CF != 0;
        let (result, flags) = Self::compute_alu(op, lhs, u32::from(rhs), 8, carry);
        if op != 7 {
            self.write_rm8(mapped, rm, fs_override, result as u8)?;
        }
        self.apply_flags(flags);
        Ok(())
    }

    fn compute_shift(op: u8, value: u32, count: u32, bits: u32, carry_in: bool) -> (u32, u32) {
        let mask: u64 = if bits == 32 {
            u64::from(u32::MAX)
        } else {
            (1u64 << bits) - 1
        };
        let count = count & 0x1f;
        if count == 0 {
            return (value & mask as u32, 0);
        }
        let val = u64::from(value) & mask;
        let sign_mask = 1u64 << (bits - 1);
        let mut flags = 0u32;
        let result: u64;
        match op {
            0 => {
                // ROL
                let amount = count % bits;
                result = ((val << amount) | (val >> (bits - amount) % bits)) & mask;
                let cf = (result & 1) != 0;
                if cf {
                    flags |= FLAG_CF;
                }
                if count == 1 && (((result & sign_mask) != 0) != cf) {
                    flags |= FLAG_OF;
                }
                let r = result as u32;
                return (r, flags | Self::result_flags(r, bits));
            }
            1 => {
                // ROR
                let amount = count % bits;
                result = ((val >> amount) | (val << (bits - amount) % bits)) & mask;
                let cf = (result & sign_mask) != 0;
                if cf {
                    flags |= FLAG_CF;
                }
                let msb = (result & sign_mask) != 0;
                let next = (result & (sign_mask >> 1)) != 0;
                if count == 1 && (msb ^ next) {
                    flags |= FLAG_OF;
                }
                let r = result as u32;
                return (r, flags | Self::result_flags(r, bits));
            }
            2 | 3 => {
                // RCL / RCR through carry.
                let total = bits + 1;
                let amount = count % total;
                let mut combined = val | (u64::from(carry_in) << bits);
                if op == 2 {
                    for _ in 0..amount {
                        let top = (combined & (1u64 << bits)) != 0;
                        combined = ((combined << 1) & ((1u64 << total) - 1)) | u64::from(top);
                    }
                } else {
                    for _ in 0..amount {
                        let low = (combined & 1) != 0;
                        combined = (combined >> 1) | (u64::from(low) << bits);
                    }
                }
                let cf = (combined & (1u64 << bits)) != 0;
                if cf {
                    flags |= FLAG_CF;
                }
                result = combined & mask;
                let r = result as u32;
                return (r, flags | Self::result_flags(r, bits));
            }
            4 | 6 => {
                // SHL/SAL
                let cf = if count <= bits {
                    ((val >> (bits - count.min(bits))) & 1) != 0 && count <= bits
                } else {
                    false
                };
                result = if count >= bits {
                    0
                } else {
                    (val << count) & mask
                };
                if cf {
                    flags |= FLAG_CF;
                }
                let r = result as u32;
                if count == 1 && (((r as u64 & sign_mask) != 0) != cf) {
                    flags |= FLAG_OF;
                }
                flags |= Self::result_flags(r, bits);
                return (r, flags);
            }
            5 => {
                // SHR
                let cf = if count <= bits {
                    ((val >> (count - 1)) & 1) != 0
                } else {
                    false
                };
                result = if count >= bits { 0 } else { val >> count };
                if cf {
                    flags |= FLAG_CF;
                }
                if count == 1 && (val & sign_mask) != 0 {
                    flags |= FLAG_OF;
                }
                let r = result as u32;
                flags |= Self::result_flags(r, bits);
                return (r, flags);
            }
            7 => {
                // SAR
                let negative = (val & sign_mask) != 0;
                let signed = Self::sign_extend(value, bits);
                let shifted = if count >= bits {
                    if negative {
                        -1
                    } else {
                        0
                    }
                } else {
                    signed >> count
                };
                result = (shifted as u64) & mask;
                let cf = if count <= bits {
                    ((val >> (count - 1).min(bits - 1)) & 1) != 0
                } else {
                    negative
                };
                if cf {
                    flags |= FLAG_CF;
                }
                let r = result as u32;
                flags |= Self::result_flags(r, bits);
                return (r, flags);
            }
            _ => unreachable!("invalid shift operation {op}"),
        }
    }

    fn exec_shift(
        &mut self,
        mapped: &mut MappedImage,
        rm: &DecodedRm,
        fs_override: bool,
        op: u8,
        count: u8,
        bits: u32,
    ) -> Result<(), String> {
        let width = (bits / 8) as usize;
        let value = if bits == 8 {
            u32::from(self.read_rm8(mapped, rm, fs_override)?)
        } else {
            self.read_rm32(mapped, rm, fs_override)?
        };
        let carry = self.state.eflags & FLAG_CF != 0;
        let (result, flags) = Self::compute_shift(op, value, u32::from(count), bits, carry);
        if count & 0x1f != 0 {
            if bits == 8 {
                self.write_rm8(mapped, rm, fs_override, result as u8)?;
            } else {
                self.write_rm32(mapped, rm, fs_override, result)?;
            }
            let keep_af = self.state.eflags & FLAG_AF;
            self.apply_flags(flags);
            self.state.eflags = (self.state.eflags & !FLAG_AF) | keep_af;
        }
        let _ = width;
        Ok(())
    }

    fn inc_dec32(&mut self, index: u8, decrement: bool) -> Result<(), String> {
        let old_cf = self.state.eflags & FLAG_CF;
        let value = self.read_reg32(index);
        let carry = self.state.eflags & FLAG_CF != 0;
        let (result, mut flags) =
            Self::compute_alu(if decrement { 5 } else { 0 }, value, 1, 32, carry);
        flags = (flags & !FLAG_CF) | old_cf;
        self.write_reg32(index, result);
        self.apply_flags(flags);
        Ok(())
    }

    fn inc_dec16(&mut self, index: u8, decrement: bool) {
        let old_cf = self.state.eflags & FLAG_CF;
        let value = u32::from(self.read_reg16(index));
        let carry = self.state.eflags & FLAG_CF != 0;
        let (result, mut flags) =
            Self::compute_alu(if decrement { 5 } else { 0 }, value, 1, 16, carry);
        flags = (flags & !FLAG_CF) | old_cf;
        self.write_reg16(index, result as u16);
        self.apply_flags(flags);
    }

    fn exec_eh_prolog(
        &mut self,
        mapped: &mut MappedImage,
        is_tail_jump: bool,
        fallthrough_return: u32,
        start: u32,
    ) -> Result<(), String> {
        let return_address = if is_tail_jump {
            self.pop32_mapped(mapped)?
        } else {
            fallthrough_return
        };
        self.validate_executable_va(mapped, return_address)?;
        let s0 = if is_tail_jump {
            self.state.esp
        } else {
            self.adjusted_stack_pointer(self.state.esp, -4)?
        };
        let frame_top = self.adjusted_stack_pointer(s0, 4)?;
        let old_fs0 = self.read_mem(mapped, self.state.fs_base, 4)?;
        let handler = self.state.eax;
        let mut frame = Vec::with_capacity(16);
        for value in [old_fs0, handler, u32::MAX, self.state.ebp] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        let new_frame = self.write_stack_frame(
            mapped,
            self.ss,
            frame_top,
            &frame,
            self.current_cpl() == 3,
        )?;
        self.write_mem(mapped, self.state.fs_base, 4, new_frame)?;
        self.state.ebp = s0;
        self.state.esp = new_frame;
        // The retail MSVCRT helper loads the CALL return address into EAX
        // before pushing it again for its final RET. The handler address is
        // preserved only in the SEH registration record at [EBP-8].
        self.state.eax = return_address;
        self.state.eip = return_address;
        let _ = start;
        Ok(())
    }

    fn invoke_provider_boundary(
        &mut self,
        mapped: &mut MappedImage,
        registry: &GuestCallRegistry,
        crt: &mut CrtState,
        identity: Option<&ImportIdentity>,
        target: u32,
        is_tail_jump: bool,
        fallthrough_return: u32,
        start: u32,
    ) -> Result<(), String> {
        let (registration, identity_owned) = match identity {
            Some(identity) => {
                let registration = registry.resolve_iat_target(identity, target).map_err(|e| {
                    format!("import dispatch at {start:#010x} rejected {identity:?}: {e:?}")
                })?;
                (registration, identity.clone())
            }
            None => {
                let (registration, identity) = registry
                    .resolve_by_target(super::dispatch::GuestFunctionAddress(target))
                    .map_err(|e| {
                        format!(
                            "provider dispatch at {start:#010x} rejected target {target:#010x}: {e:?}"
                        )
                    })?;
                (registration, identity)
            }
        };
        if registration.implementation == InternalProvider::NativeGuest {
            self.validate_executable_va(mapped, target).map_err(|error| {
                format!(
                    "native guest target {target:#010x} for {identity_owned:?} is not executable: {error}"
                )
            })?;
            if !is_tail_jump {
                self.push_mapped(mapped, fallthrough_return)?;
            }
            self.state.eip = target;
            return Ok(());
        }
        if registration.implementation == InternalProvider::CrtEhProlog {
            return self.exec_eh_prolog(mapped, is_tail_jump, fallthrough_return, start);
        }
        let argument_count = registration.convention.argument_count();
        let callee_pops_arguments = registration.convention.callee_pops_arguments();
        let return_address = if is_tail_jump {
            self.pop32_mapped(mapped)?
        } else {
            fallthrough_return
        };
        self.validate_executable_va(mapped, return_address)?;
        let argument_base = if is_tail_jump {
            self.state
                .esp
                .checked_add(4)
                .ok_or("call argument base overflow")?
        } else {
            self.state.esp
        };
        let mut arguments = Vec::with_capacity(argument_count);
        for index in 0..argument_count {
            let offset = u32::try_from(index)
                .ok()
                .and_then(|i| i.checked_mul(4))
                .ok_or("call argument offset overflow")?;
            let address = argument_base
                .checked_add(offset)
                .ok_or("call argument address overflow")?;
            arguments.push(self.read_mem(mapped, address, 4)?);
        }
        if registration.implementation == InternalProvider::CrtSetUserMathErr {
            let handler = *arguments
                .first()
                .ok_or("missing __setusermatherr callback argument")?;
            if handler != 0 {
                self.validate_executable_va(mapped, handler).map_err(|error| {
                    format!("__setusermatherr callback is not executable: {error}")
                })?;
            }
        }
        let initterm_range = if registration.implementation == InternalProvider::CrtInitTerm {
            Some((arguments[0], arguments[1]))
        } else {
            None
        };
        if std::env::var_os("RECOIL_API_TRACE").is_some() {
            eprintln!("API {identity_owned:?} ret={return_address:#010x} args={arguments:?}");
        }
        let frame = GuestCallFrame {
            return_address,
            ecx: self.state.ecx,
            argument_base,
            arguments,
        };
        let result = {
            let mut io = CpuGuestIo { cpu: RefCell::new(self), mapped: RefCell::new(mapped) };
            registry
                .invoke_with_io(&identity_owned, target, &frame, crt, &mut io)
                .map_err(|e: DispatchError| {
                    format!(
                        "provider invocation at {start:#010x} failed for {identity_owned:?}: {e:?}"
                    )
                })?
        };
        let mut cleanup_bytes = 0u32;
        if is_tail_jump {
            cleanup_bytes = cleanup_bytes
                .checked_add(4)
                .ok_or("provider return cleanup overflow")?;
        }
        if callee_pops_arguments {
            let argument_bytes = u32::try_from(argument_count)
                .ok()
                .and_then(|count| count.checked_mul(4))
                .ok_or("callee stack cleanup overflow")?;
            cleanup_bytes = cleanup_bytes
                .checked_add(argument_bytes)
                .ok_or("provider return cleanup overflow")?;
        }
        if let ProviderReturn::WindowCreation(window) = result {
            let frame = PendingGuestCallbacks {
                return_address,
                cleanup_bytes,
                callbacks: Vec::new(),
                next_index: 0,
                final_eax: None,
                window_creation: Some(WindowCreationState {
                    hwnd: window.hwnd,
                    create_struct: window.create_struct,
                    phase: WindowPhase::Start,
                    hook: window.hook_call.map(|call| (call.target, call.arguments)),
                }),
            };
            return self.advance_window_creation(mapped, registry, crt, frame);
        }
        let (scheduled_callbacks, final_eax, result) = match result {
            ProviderReturn::GuestCallSequence { calls, final_eax } => (
                calls
                    .into_iter()
                    .map(|call| (call.target, call.arguments))
                    .collect(),
                final_eax,
                if let Some(value) = final_eax {
                    ProviderReturn::U32(value)
                } else {
                    ProviderReturn::Void
                },
            ),
            other => {
                if let Some((start_range, end_range)) = initterm_range {
                    let callbacks =
                        self.collect_initterm_callbacks(mapped, start_range, end_range)?
                            .into_iter()
                            .map(|target| (target, Vec::new()))
                            .collect();
                    (callbacks, None, other)
                } else {
                    (Vec::new(), None, other)
                }
            }
        };
        if !scheduled_callbacks.is_empty() {
            let (first_target, first_arguments) = scheduled_callbacks[0].clone();
            self.validate_executable_va(mapped, first_target)?;
            self.push_guest_call_frame(mapped, &first_arguments)?;
            self.pending_callbacks.push(PendingGuestCallbacks {
                return_address,
                cleanup_bytes,
                callbacks: scheduled_callbacks,
                next_index: 1,
                final_eax,
                window_creation: None,
            });
            self.state.eip = first_target;
            return Ok(());
        }
        match result {
            ProviderReturn::Void => {}
            ProviderReturn::GuestPointer(address) => {
                self.read_mem(mapped, address, 4)?;
                self.state.eax = address;
            }
            ProviderReturn::U32(value) => self.state.eax = value,
            ProviderReturn::GuestCallSequence { .. } => unreachable!(),
            ProviderReturn::WindowCreation(_) => unreachable!(),
        }
        if cleanup_bytes != 0 {
            let cleanup =
                i32::try_from(cleanup_bytes).map_err(|_| "provider stack cleanup overflow")?;
            self.adjust_esp(cleanup)?;
        }
        self.state.eip = return_address;
        Ok(())
    }

    fn exec_fpu(
        &mut self,
        mapped: &mut MappedImage,
        opcode: u8,
        next: u32,
        fs_override: bool,
        start: u32,
        address_override: bool,
    ) -> Result<u32, String> {
        let rm = self.decode_modrm(mapped, next, address_override)?;
        let end = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
        let extension = rm.reg_field;
        let is_mem = !rm.is_reg;
        self.fpu.instruction_pointer = start.wrapping_sub(self.cs_base);
        self.fpu.instruction_selector = self.cs.selector;
        self.fpu.opcode = (u16::from(opcode & 7) << 8) | u16::from(rm.reg_field << 3 | rm.rm_reg);
        self.fpu.data_pointer = if is_mem { rm.offset } else { 0 };
        self.fpu.data_selector = if is_mem {
            match self.active_segment_override {
                Some(0) => self.es.selector,
                Some(1) => self.cs.selector,
                Some(2) => self.ss.selector,
                Some(3) => self.ds.selector,
                Some(4) => self.fs.selector,
                Some(5) => self.gs.selector,
                _ if rm.default_ss => self.ss.selector,
                _ => self.ds.selector,
            }
        } else { 0 };
        let ea = self.checked_effective_address(&rm, fs_override, 1, false)?;
        let read_f32 = |cpu: &mut Self, mapped: &mut MappedImage| -> Result<f64, String> {
            let bits = cpu.read_mem(mapped, ea, 4)?;
            Ok(f64::from(f32::from_bits(bits)))
        };
        let read_f64 = |cpu: &Self, mapped: &MappedImage| -> Result<f64, String> {
            let lo = cpu.read_mem(mapped, ea, 4)? as u64;
            let hi = cpu.read_mem(mapped, ea.wrapping_add(4), 4)? as u64;
            Ok(f64::from_bits(lo | (hi << 32)))
        };
        let write_f32 =
            |cpu: &mut Self, mapped: &mut MappedImage, value: f64| -> Result<(), String> {
                cpu.write_mem(mapped, ea, 4, (value as f32).to_bits())
            };
        let write_f64 =
            |cpu: &mut Self, mapped: &mut MappedImage, value: f64| -> Result<(), String> {
                let bits = value.to_bits();
                cpu.write_mem(mapped, ea, 4, bits as u32)?;
                cpu.write_mem(mapped, ea.wrapping_add(4), 4, (bits >> 32) as u32)
            };
        match opcode {
            0xd8 | 0xdc => {
                let operand = if is_mem {
                    if opcode == 0xd8 {
                        read_f32(self, mapped)?
                    } else {
                        read_f64(self, mapped)?
                    }
                } else {
                    self.fpu.get(rm.rm_reg)?
                };
                let st0 = self.fpu.get(0)?;
                match extension {
                    0 => self.fpu.set(0, st0 + operand)?,
                    1 => self.fpu.set(0, st0 * operand)?,
                    2 | 3 => {
                        let ordering = if st0.is_nan() || operand.is_nan() {
                            None
                        } else {
                            Some(st0.partial_cmp(&operand).unwrap())
                        };
                        self.fpu.set_compare(ordering);
                        if extension == 3 {
                            self.fpu.pop()?;
                        }
                    }
                    4 => self.fpu.set(0, st0 - operand)?,
                    5 => self.fpu.set(0, operand - st0)?,
                    6 => self.fpu.set(0, st0 / operand)?,
                    7 => self.fpu.set(0, operand / st0)?,
                    _ => unreachable!(),
                }
                let _ = start;
                Ok(end)
            }
            0xd9 => {
                if is_mem {
                    match extension {
                        0 => {
                            let value = read_f32(self, mapped)?;
                            self.fpu.push(value)?;
                        }
                        2 => {
                            let value = self.fpu.get(0)?;
                            write_f32(self, mapped, value)?;
                        }
                        3 => {
                            let value = self.fpu.pop()?;
                            write_f32(self, mapped, value)?;
                        }
                        4 => {
                            let size = FpuState::environment_size(operand_override);
                            let mut bytes = Vec::with_capacity(size);
                            for offset in (0..size).step_by(4) {
                                let width = (size - offset).min(4);
                                let value = self.read_mem(mapped, ea.wrapping_add(offset as u32), width)?;
                                bytes.extend_from_slice(&value.to_le_bytes()[..width]);
                            }
                            self.fpu.decode_environment(&bytes, operand_override)?;
                        }
                        5 => {
                            let word = self.read_mem(mapped, ea, 2)? as u16;
                            self.fpu.control_word = word;
                        }
                        6 => {
                            let bytes = self.fpu.encode_environment(operand_override);
                            for (offset, chunk) in bytes.chunks(4).enumerate() {
                                let mut word = [0u8; 4];
                                word[..chunk.len()].copy_from_slice(chunk);
                                self.write_mem(mapped, ea.wrapping_add((offset * 4) as u32), chunk.len(), u32::from_le_bytes(word))?;
                            }
                            self.fpu.control_word |= 0x003f;
                        }
                        7 => {
                            let word = self.fpu.control_word;
                            self.write_mem(mapped, ea, 2, u32::from(word))?;
                        }
                        _ => {
                            return Err(format!("unsupported x87 D9 /{extension} at {start:#010x}"))
                        }
                    }
                } else {
                    let modrm_byte = self.fetch_u8(mapped, next)?;
                    match modrm_byte {
                        0xc0..=0xc7 => {
                            // FLD ST(i)
                            let index = modrm_byte & 7;
                            let value = self.fpu.get(index)?;
                            self.fpu.push(value)?;
                        }
                        0xc8..=0xcf => {
                            // FXCH ST(i)
                            let index = modrm_byte & 7;
                            let physical0 = self.fpu.st_index(0)?;
                            let physicali = self.fpu.st_index(index)?;
                            self.fpu.regs.swap(physical0, physicali);
                            self.fpu.tags.swap(physical0, physicali);
                        }
                        0xd0 => { /* FNOP */ }
                        0xe0 => self.fpu.set(0, -self.fpu.get(0)?)?,
                        0xe1 => self.fpu.set(0, self.fpu.get(0)?.abs())?,
                        0xe4 => {
                            let value = self.fpu.get(0)?;
                            let ordering = if value.is_nan() {
                                None
                            } else if value == 0.0 {
                                Some(std::cmp::Ordering::Equal)
                            } else if value > 0.0 {
                                Some(std::cmp::Ordering::Greater)
                            } else {
                                Some(std::cmp::Ordering::Less)
                            };
                            self.fpu.set_compare(ordering);
                        }
                        0xe8 => self.fpu.push(1.0)?,
                        0xe9 => self.fpu.push(std::f64::consts::LOG2_10)?,
                        0xea => self.fpu.push(std::f64::consts::LOG2_E)?,
                        0xeb => self.fpu.push(std::f64::consts::PI)?,
                        0xec => self.fpu.push(std::f64::consts::LOG10_2)?,
                        0xed => self.fpu.push(std::f64::consts::LN_2)?,
                        0xee => self.fpu.push(0.0)?,
                        0xe5 => {
                            // FXAM: classify ST(0) into C3/C2/C0.
                            let value = self.fpu.get(0)?;
                            self.fpu.status_word &= !((1 << 8) | (1 << 9) | (1 << 10) | (1 << 14));
                            let tag = FpuTag::classify(value);
                            match tag {
                                FpuTag::Zero => self.fpu.status_word |= 1 << 14,
                                FpuTag::Special => self.fpu.status_word |= (1 << 8) | (1 << 10),
                                FpuTag::Valid => self.fpu.status_word |= 1 << 8,
                                FpuTag::Empty => self.fpu.status_word |= (1 << 8) | (1 << 9),
                            }
                            if value.is_sign_negative() {
                                self.fpu.status_word |= 1 << 9;
                            }
                        }
                        0xf0 => {
                            let x = self.fpu.get(0)?;
                            self.fpu.set(0, (2.0_f64).powf(x) - 1.0)?;
                        }
                        0xf1 => {
                            let y = self.fpu.get(0)?;
                            let x = self.fpu.get(1)?;
                            self.fpu.set(1, y * x.log2())?;
                            self.fpu.pop()?;
                        }
                        0xf2 | 0xf3 => {
                            let x = self.fpu.get(0)?;
                            let (sin, cos) = x.sin_cos();
                            if modrm_byte == 0xf2 {
                                self.fpu.set(0, sin / cos)?;
                                self.fpu.push(1.0)?;
                            } else {
                                self.fpu.set(0, sin.atan2(cos))?;
                            }
                        }
                        0xf4 => {
                            let x = self.fpu.get(0)?;
                            let exponent = if x == 0.0 {
                                f64::NEG_INFINITY
                            } else {
                                x.abs().log2().floor()
                            };
                            let mantissa = if x == 0.0 {
                                0.0
                            } else {
                                x / 2.0_f64.powf(x.abs().log2().floor())
                            };
                            self.fpu.set(0, exponent)?;
                            self.fpu.push(mantissa)?;
                        }
                        0xf5 | 0xf8 => {
                            let st0 = self.fpu.get(0)?;
                            let st1 = self.fpu.get(1)?;
                            let q = (st0 / st1).trunc();
                            self.fpu.set(0, st0 - q * st1)?;
                        }
                        0xf6 => {
                            self.fpu.top = (self.fpu.top + 7) & 7;
                            self.fpu.update_top();
                        }
                        0xf7 => {
                            self.fpu.top = (self.fpu.top + 1) & 7;
                            self.fpu.update_top();
                        }
                        0xf9 => {
                            let x = self.fpu.get(0)?;
                            let y = self.fpu.get(1)?;
                            self.fpu.set(1, y * (1.0 + x).ln())?;
                            self.fpu.pop()?;
                        }
                        0xfa => self.fpu.set(0, self.fpu.get(0)?.sqrt())?,
                        0xfc => self.fpu.set(0, self.fpu.get(0)?.round_ties_even())?,
                        0xfe => self.fpu.set(0, self.fpu.get(0)?.sin())?,
                        0xff => self.fpu.set(0, self.fpu.get(0)?.cos())?,
                        _ => {
                            return Err(format!(
                                "unsupported x87 D9 modrm {modrm_byte:#04x} at {start:#010x}"
                            ))
                        }
                    }
                }
                Ok(end)
            }
            0xda | 0xde => {
                if is_mem {
                    let integer_operand = if opcode == 0xda {
                        self.read_mem(mapped, ea, 4)? as i32 as f64
                    } else {
                        self.read_mem(mapped, ea, 2)? as i16 as f64
                    };
                    let st0 = self.fpu.get(0)?;
                    match extension {
                        0 => self.fpu.set(0, st0 + integer_operand)?,
                        1 => self.fpu.set(0, st0 * integer_operand)?,
                        2 | 3 => {
                            let ordering = if st0.is_nan() {
                                None
                            } else {
                                Some(st0.partial_cmp(&integer_operand).unwrap())
                            };
                            self.fpu.set_compare(ordering);
                            if extension == 3 {
                                self.fpu.pop()?;
                            }
                        }
                        4 => self.fpu.set(0, st0 - integer_operand)?,
                        5 => self.fpu.set(0, integer_operand - st0)?,
                        6 => self.fpu.set(0, st0 / integer_operand)?,
                        7 => self.fpu.set(0, integer_operand / st0)?,
                        _ => unreachable!(),
                    }
                    Ok(end)
                } else if opcode == 0xde {
                    match rm.reg_field {
                        0 | 1 | 4 | 5 | 6 | 7 => {
                            let source = self.fpu.get(0)?;
                            let target_physical = self.fpu.st_index(rm.rm_reg)?;
                            let target = self.fpu.regs[target_physical];
                            let result = match rm.reg_field {
                                0 => target + source,
                                1 => target * source,
                                4 => target - source,
                                5 => source - target,
                                6 => target / source,
                                7 => source / target,
                                _ => unreachable!(),
                            };
                            self.fpu.regs[target_physical] = result;
                            self.fpu.pop()?;
                        }
                        2 => {
                            if rm.rm_reg != 0 {
                                return Err(format!("unsupported x87 DE form at {start:#010x}"));
                            }
                            let st0 = self.fpu.get(0)?;
                            let st1 = self.fpu.get(1)?;
                            let ordering = if st0.is_nan() || st1.is_nan() {
                                None
                            } else {
                                Some(st0.partial_cmp(&st1).unwrap())
                            };
                            self.fpu.set_compare(ordering);
                        }
                        3 => {
                            // FCOMPP
                            let st0 = self.fpu.get(0)?;
                            let st1 = self.fpu.get(1)?;
                            let ordering = if st0.is_nan() || st1.is_nan() {
                                None
                            } else {
                                Some(st0.partial_cmp(&st1).unwrap())
                            };
                            self.fpu.set_compare(ordering);
                            self.fpu.pop()?;
                            self.fpu.pop()?;
                        }
                        _ => return Err(format!("unsupported x87 DE modrm at {start:#010x}")),
                    }
                    Ok(end)
                } else {
                    return Err(format!("unsupported x87 DA register form at {start:#010x}"));
                }
            }
            0xdb | 0xdf => {
                if !is_mem && opcode == 0xdb && rm.reg_field == 4 && rm.rm_reg == 3 {
                    // FNINIT resets x87 state without waiting for pending exceptions.
                    self.fpu = FpuState::default();
                    Ok(end)
                } else if !is_mem && opcode == 0xdb && rm.reg_field == 4 && rm.rm_reg == 2 {
                    // FNCLEX clears exception flags and summary status.
                    self.fpu.status_word &= !0x80ff;
                    Ok(end)
                } else if !is_mem && opcode == 0xdf && rm.reg_field == 4 && rm.rm_reg == 0 {
                    // FNSTSW AX
                    self.state.eax = (self.state.eax & 0xffff_0000) | u32::from(self.fpu.status_word);
                    Ok(end)
                } else if is_mem {
                    match extension {
                        0 => {
                            let value = if opcode == 0xdb {
                                self.read_mem(mapped, ea, 4)? as i32 as f64
                            } else {
                                self.read_mem(mapped, ea, 2)? as i16 as f64
                            };
                            self.fpu.push(value)?;
                        }
                        2 => {
                            let value = self.fpu.round_for_store(self.fpu.get(0)?);
                            let width = if opcode == 0xdb { 4 } else { 2 };
                            self.write_mem(mapped, ea, width, value as u32)?;
                        }
                        3 => {
                            let value = self.fpu.round_for_store(self.fpu.get(0)?);
                            self.write_mem(mapped, ea, if opcode == 0xdb { 4 } else { 2 }, value as u32)?;
                            self.fpu.pop()?;
                        }
                        5 if opcode == 0xdb => {
                            let mut bytes = [0u8; 10];
                            for offset in (0..10).step_by(4) {
                                let width = (10 - offset).min(4);
                                let word = self.read_mem(mapped, ea.wrapping_add(offset as u32), width)?;
                                bytes[offset..offset + width].copy_from_slice(&word.to_le_bytes()[..width]);
                            }
                            self.fpu.push(FpuState::decode_extended80(bytes))?;
                        }
                        7 if opcode == 0xdb => {
                            let value = self.fpu.get(0)?;
                            let bytes = FpuState::encode_extended80(value);
                            for offset in (0..10).step_by(4) {
                                let width = (10 - offset).min(4);
                                let mut word = [0u8; 4];
                                word[..width].copy_from_slice(&bytes[offset..offset + width]);
                                self.write_mem(mapped, ea.wrapping_add(offset as u32), width, u32::from_le_bytes(word))?;
                            }
                            self.fpu.pop()?;
                        }
                        4 if opcode == 0xdf => {
                            let mut bytes = [0u8; 10];
                            for offset in (0..10).step_by(4) {
                                let width = (10 - offset).min(4);
                                let word = self.read_mem(mapped, ea.wrapping_add(offset as u32), width)?;
                                bytes[offset..offset + width].copy_from_slice(&word.to_le_bytes()[..width]);
                            }
                            self.fpu.push(FpuState::decode_packed_bcd(bytes)?)?;
                        }
                        6 if opcode == 0xdf => {
                            let value = self.fpu.get(0)?;
                            let bytes = FpuState::encode_packed_bcd(value)?;
                            for offset in (0..10).step_by(4) {
                                let width = (10 - offset).min(4);
                                let mut word = [0u8; 4];
                                word[..width].copy_from_slice(&bytes[offset..offset + width]);
                                self.write_mem(mapped, ea.wrapping_add(offset as u32), width, u32::from_le_bytes(word))?;
                            }
                            self.fpu.pop()?;
                        }
                        5 if opcode == 0xdf => {
                            let lo = self.read_mem(mapped, ea, 4)? as u64;
                            let hi = self.read_mem(mapped, ea.wrapping_add(4), 4)? as u64;
                            self.fpu.push(f64::from_bits(lo | (hi << 32)))?;
                        }
                        7 if opcode == 0xdf => {
                            let value = self.fpu.round_for_store(self.fpu.get(0)?);
                            self.fpu.pop()?;
                            let bits = value as u64;
                            self.write_mem(mapped, ea, 4, bits as u32)?;
                            self.write_mem(mapped, ea.wrapping_add(4), 4, (bits >> 32) as u32)?;
                        }
                        _ => {
                            return Err(format!(
                                "unsupported x87 {opcode:#04x} /{extension} at {start:#010x}"
                            ))
                        }
                    }
                } else {
                    if opcode == 0xdf && rm.reg_field == 4 && rm.rm_reg == 0 {
                        // FNSTSW AX
                        self.state.eax =
                            (self.state.eax & 0xffff_0000) | u32::from(self.fpu.status_word);
                    } else if opcode == 0xdb && rm.reg_field == 4 && rm.rm_reg == 2 {
                        // FNCLEX clears the exception flags and condition codes,
                        // preserving TOP.
                        self.fpu.status_word &= 7 << 11;
                    } else if opcode == 0xdb && rm.reg_field == 4 && rm.rm_reg == 3 {
                        // FNINIT resets the x87 state to the architectural default.
                        self.fpu = FpuState::default();
                    } else {
                        return Err(format!(
                            "unsupported x87 {opcode:#04x} register form at {start:#010x}"
                        ));
                    }
                }
                Ok(end)
            }
            0xdd => {
                if is_mem {
                    match extension {
                        0 => {
                            let value = read_f64(self, mapped)?;
                            self.fpu.push(value)?;
                        }
                        2 => {
                            let value = self.fpu.get(0)?;
                            write_f64(self, mapped, value)?;
                        }
                        3 => {
                            let value = self.fpu.pop()?;
                            write_f64(self, mapped, value)?;
                        }
                        7 => {
                            let word = self.fpu.status_word;
                            self.write_mem(mapped, ea, 2, u32::from(word))?;
                        }
                        _ => {
                            return Err(format!("unsupported x87 DD /{extension} at {start:#010x}"))
                        }
                    }
                } else if rm.reg_field == 3 {
                    // FSTP ST(i)
                    let value = self.fpu.get(0)?;
                    self.fpu.set(rm.rm_reg, value)?;
                    self.fpu.pop()?;
                } else {
                    return Err(format!("unsupported x87 DD register form at {start:#010x}"));
                }
                Ok(end)
            }
            _ => Err(format!(
                "unsupported x87 opcode {opcode:#04x} at {start:#010x}"
            )),
        }
    }

    fn exec_string_io(
        &mut self,
        mapped: &mut MappedImage,
        opcode: u8,
        operand_override: bool,
        address_override: bool,
        rep_prefix: Option<u8>,
        fs_override: bool,
    ) -> Result<bool, String> {
        let width = if matches!(opcode, 0x6c | 0x6e) {
            1usize
        } else if operand_override {
            2
        } else {
            4
        };
        let delta = width as u32;
        let decrement = self.state.eflags & (1 << 10) != 0;
        let repeat = rep_prefix.is_some();
        let count = if address_override {
            self.state.ecx as u16 as u32
        } else {
            self.state.ecx
        };
        if repeat && count == 0 {
            return Ok(true);
        }
        let mut remaining = if repeat { count } else { 1 };
        while remaining != 0 {
            let port = self.state.edx as u16;
            self.check_io_permission32(mapped, port, width)?;
            if opcode == 0x6c || opcode == 0x6d {
                let offset = if address_override {
                    self.state.edi as u16 as u32
                } else {
                    self.state.edi
                };
                let linear = self.check_segment_access(self.es, offset, width, true, false, false)?;
                let value = self.read_io_port(port, width);
                self.record_io_breakpoint_hits(port, width);
                self.write_mem(mapped, linear, width, value)?;
                let next = if decrement { offset.wrapping_sub(delta) } else { offset.wrapping_add(delta) };
                if address_override {
                    self.state.edi = (self.state.edi & 0xffff_0000) | (next & 0xffff);
                } else {
                    self.state.edi = next;
                }
            } else {
                let offset = if address_override {
                    self.state.esi as u16 as u32
                } else {
                    self.state.esi
                };
                let (source_cache, source_is_stack) = match self.active_segment_override {
                    Some(0) => (self.es, false),
                    Some(1) => (self.cs, false),
                    Some(2) => (self.ss, true),
                    Some(3) => (self.ds, false),
                    Some(4) => (self.fs, false),
                    Some(5) => (self.gs, false),
                    _ => (self.ds, false),
                };
                let linear = self.check_segment_access(source_cache, offset, width, false, false, source_is_stack)?;
                let value = self.read_mem(mapped, linear, width)?;
                self.write_io_port(port, width, value);
                self.record_io_breakpoint_hits(port, width);
                let next = if decrement { offset.wrapping_sub(delta) } else { offset.wrapping_add(delta) };
                if address_override {
                    self.state.esi = (self.state.esi & 0xffff_0000) | (next & 0xffff);
                } else {
                    self.state.esi = next;
                }
            }
            if !repeat {
                break;
            }
            if address_override {
                let next = (self.state.ecx as u16).wrapping_sub(1);
                self.state.ecx = (self.state.ecx & 0xffff_0000) | u32::from(next);
                remaining = u32::from(next);
            } else {
                self.state.ecx = self.state.ecx.wrapping_sub(1);
                remaining = self.state.ecx;
            }
            if remaining != 0 && self.pending_data_debug_hits != 0 {
                let _ = fs_override;
                return Ok(false);
            }
        }
        let _ = fs_override;
        Ok(true)
    }

    fn exec_string_op(
        &mut self,
        mapped: &mut MappedImage,
        opcode: u8,
        operand_override: bool,
        address_override: bool,
        rep_prefix: Option<u8>,
        start: u32,
        _fs_override: bool,
    ) -> Result<bool, String> {
        let width = match opcode {
            0xa4 | 0xaa | 0xac | 0xae | 0xa6 => 1usize,
            0xa5 | 0xab | 0xad | 0xaf | 0xa7 => {
                if operand_override {
                    2
                } else {
                    4
                }
            }
            _ => unreachable!(),
        };
        let bits = (width * 8) as u32;
        let delta = i32::try_from(width).map_err(|_| "string width overflow")?;
        let decrement = self.state.eflags & (1 << 10) != 0;
        let step_pointer = |pointer: u32, decrement: bool| -> u32 {
            if decrement {
                pointer.wrapping_sub(delta as u32)
            } else {
                pointer.wrapping_add(delta as u32)
            }
        };
        let repeat = rep_prefix.is_some();
        let is_compare = opcode == 0xa6 || opcode == 0xa7 || opcode == 0xae || opcode == 0xaf;
        let initial_count = if address_override { self.state.ecx as u16 as u32 } else { self.state.ecx };
        if repeat && initial_count == 0 {
            return Ok(true);
        }
        loop {
            match opcode {
                0xaa | 0xab => {
                    let value = if width == 1 {
                        self.state.eax & 0xff
                    } else if width == 2 {
                        self.state.eax & 0xffff
                    } else {
                        self.state.eax
                    };
                    let destination = if address_override { self.state.edi & 0xffff } else { self.state.edi };
                    let linear = self.check_segment_access(self.es, destination, width, true, false, false)?;
                    self.write_mem(mapped, linear, width, value)?;
                    let updated = step_pointer(destination, decrement);
                    self.state.edi = if address_override {
                        (self.state.edi & 0xffff_0000) | (updated & 0xffff)
                    } else { updated };
                }
                0xa4 | 0xa5 => {
                    let source = if address_override { self.state.esi & 0xffff } else { self.state.esi };
                    let (source_cache, source_is_stack) = match self.active_segment_override {
                        Some(0) => (self.es, false),
                        Some(1) => (self.cs, false),
                        Some(2) => (self.ss, true),
                        Some(3) => (self.ds, false),
                        Some(4) => (self.fs, false),
                        Some(5) => (self.gs, false),
                        _ => (self.ds, false),
                    };
                    let source_linear = self.check_segment_access(source_cache, source, width, false, false, source_is_stack)?;
                    let value = self.read_mem(mapped, source_linear, width)?;
                    let destination = if address_override { self.state.edi & 0xffff } else { self.state.edi };
                    let destination_linear = self.check_segment_access(self.es, destination, width, true, false, false)?;
                    self.write_mem(mapped, destination_linear, width, value)?;
                    let next_source = step_pointer(source, decrement);
                    let next_destination = step_pointer(destination, decrement);
                    self.state.esi = if address_override { (self.state.esi & 0xffff_0000) | (next_source & 0xffff) } else { next_source };
                    self.state.edi = if address_override { (self.state.edi & 0xffff_0000) | (next_destination & 0xffff) } else { next_destination };
                }
                0xac | 0xad => {
                    let source = if address_override { self.state.esi & 0xffff } else { self.state.esi };
                    let (source_cache, source_is_stack) = match self.active_segment_override {
                        Some(0) => (self.es, false),
                        Some(1) => (self.cs, false),
                        Some(2) => (self.ss, true),
                        Some(3) => (self.ds, false),
                        Some(4) => (self.fs, false),
                        Some(5) => (self.gs, false),
                        _ => (self.ds, false),
                    };
                    let source_linear = self.check_segment_access(source_cache, source, width, false, false, source_is_stack)?;
                    let value = self.read_mem(mapped, source_linear, width)?;
                    match width {
                        1 => self.state.eax = (self.state.eax & !0xff) | (value & 0xff),
                        2 => self.state.eax = (self.state.eax & !0xffff) | (value & 0xffff),
                        _ => self.state.eax = value,
                    }
                    let updated = step_pointer(source, decrement);
                    self.state.esi = if address_override {
                        (self.state.esi & 0xffff_0000) | (updated & 0xffff)
                    } else { updated };
                }
                0xae | 0xaf => {
                    let lhs = match width {
                        1 => self.state.eax & 0xff,
                        2 => self.state.eax & 0xffff,
                        _ => self.state.eax,
                    };
                    let destination = if address_override { self.state.edi & 0xffff } else { self.state.edi };
                    let destination_linear = self.check_segment_access(self.es, destination, width, false, false, false)?;
                    let rhs = self.read_mem(mapped, destination_linear, width)?;
                    let carry = self.state.eflags & FLAG_CF != 0;
                    let (_, flags) = Self::compute_alu(5, lhs, rhs, bits, carry);
                    self.apply_flags(flags);
                    let updated = step_pointer(destination, decrement);
                    self.state.edi = if address_override {
                        (self.state.edi & 0xffff_0000) | (updated & 0xffff)
                    } else { updated };
                }
                0xa6 | 0xa7 => {
                    let source = if address_override { self.state.esi & 0xffff } else { self.state.esi };
                    let (source_cache, source_is_stack) = match self.active_segment_override {
                        Some(0) => (self.es, false),
                        Some(1) => (self.cs, false),
                        Some(2) => (self.ss, true),
                        Some(3) => (self.ds, false),
                        Some(4) => (self.fs, false),
                        Some(5) => (self.gs, false),
                        _ => (self.ds, false),
                    };
                    let source_linear = self.check_segment_access(source_cache, source, width, false, false, source_is_stack)?;
                    let destination = if address_override { self.state.edi & 0xffff } else { self.state.edi };
                    let destination_linear = self.check_segment_access(self.es, destination, width, false, false, false)?;
                    let lhs = self.read_mem(mapped, source_linear, width)?;
                    let rhs = self.read_mem(mapped, destination_linear, width)?;
                    let carry = self.state.eflags & FLAG_CF != 0;
                    let (_, flags) = Self::compute_alu(5, lhs, rhs, bits, carry);
                    self.apply_flags(flags);
                    let next_source = step_pointer(source, decrement);
                    let next_destination = step_pointer(destination, decrement);
                    self.state.esi = if address_override { (self.state.esi & 0xffff_0000) | (next_source & 0xffff) } else { next_source };
                    self.state.edi = if address_override { (self.state.edi & 0xffff_0000) | (next_destination & 0xffff) } else { next_destination };
                }
                _ => unreachable!(),
            }
            if !repeat {
                break;
            }
            if address_override {
                let count = (self.state.ecx as u16).wrapping_sub(1);
                self.state.ecx = (self.state.ecx & 0xffff_0000) | u32::from(count);
                if count == 0 {
                    break;
                }
            } else {
                self.state.ecx = self.state.ecx.wrapping_sub(1);
                if self.state.ecx == 0 {
                    break;
                }
            }
            if is_compare {
                let zf = self.state.eflags & FLAG_ZF != 0;
                match rep_prefix {
                    Some(0xf3) if !zf => break,
                    Some(0xf2) if zf => break,
                    _ => {}
                }
            }
            if self.pending_data_debug_hits != 0 {
                let _ = start;
                return Ok(false);
            }
        }
        let _ = start;
        Ok(true)
    }

    /// Executes one instruction from the explicitly supported bootstrap subset.
    /// Queue a maskable external interrupt for delivery at the next eligible boundary.
    pub fn request_external_interrupt(&mut self, vector: u8) -> Result<(), String> {
        if self.pending_external_interrupt.is_some() {
            return Err("an external interrupt is already pending".into());
        }
        self.pending_external_interrupt = Some(vector);
        Ok(())
    }

    pub fn interrupt_shadow_remaining(&self) -> u8 {
        self.interrupt_shadow
    }

    pub fn step(&mut self, mapped: &mut MappedImage) -> Result<Option<StopReason>, String> {
        self.step_inner(mapped, None)
    }

    fn step_inner(
        &mut self,
        mapped: &mut MappedImage,
        dispatch: Option<(
            &GuestCallRegistry,
            &BTreeMap<u32, ImportIdentity>,
            &mut CrtState,
        )>,
    ) -> Result<Option<StopReason>, String> {
        let instructions_before = self.instructions_executed;
        match self.step_inner_unchecked(mapped, dispatch) {
            Ok(result) => {
                if self.instructions_executed != instructions_before && self.interrupt_shadow != 0 {
                    self.interrupt_shadow -= 1;
                }
                Ok(result)
            }
            Err(error) => {
                let Some(mut fault) = self.pending_guest_fault.take() else {
                    return Err(error);
                };
                self.interrupt_shadow = 0;
                let fault_eip = self.state.eip;
                let mut previous_delivery_error = error;
                loop {
                    match self.deliver_software_interrupt(
                        mapped, fault.vector(), fault_eip, false, fault.error_code()
                    ) {
                        Ok(()) => return Ok(None),
                        Err(delivery) => {
                            let second_fault = self.pending_guest_fault.take();
                            if fault == GuestFault::DoubleFault {
                                self.pending_guest_fault = None;
                                return Err(format!(
                                    "triple fault while delivering #DF at {fault_eip:#010x}: {delivery}; prior fault: {previous_delivery_error}"
                                ));
                            }
                            let Some(second) = second_fault else {
                                return Err(format!(
                                    "guest exception #{:02x} at {fault_eip:#010x} could not be delivered: {delivery}; prior fault: {previous_delivery_error}",
                                    fault.vector()
                                ));
                            };
                            // A contributory/page fault pair escalates to #DF.
                            // Otherwise the exception raised during delivery
                            // replaces the original event and must itself be
                            // delivered; simply returning a host error here
                            // would drop a guest-visible architectural fault.
                            fault = if GuestFault::requires_double_fault(fault, second) {
                                GuestFault::DoubleFault
                            } else {
                                second
                            };
                            previous_delivery_error = delivery;
                        }
                    }
                }
            }
        }
    }

    fn check_instruction_breakpoints(
        &mut self,
        mapped: &mut MappedImage,
    ) -> Result<bool, String> {
        // RF suppresses execution breakpoints for this instruction and is
        // consumed when the instruction begins execution.
        if self.state.eflags & (1 << 16) != 0 {
            self.state.eflags &= !(1 << 16);
            return Ok(false);
        }
        let linear_eip = self.cs_base.wrapping_add(self.state.eip);
        let mut hit_mask = 0u32;
        for index in 0..4 {
            let enable = (self.debug_registers[7] >> (index * 2)) & 0x3;
            let rw = (self.debug_registers[7] >> (16 + index * 4)) & 0x3;
            if enable != 0 && rw == 0 && self.debug_registers[index] == linear_eip {
                hit_mask |= 1 << index;
            }
        }
        if hit_mask == 0 {
            return Ok(false);
        }
        self.debug_registers[6] |= hit_mask;
        let fault_eip = self.state.eip;
        self.deliver_software_interrupt(mapped, 1, fault_eip, false, None)?;
        Ok(true)
    }

    fn check_io_permission32(
        &mut self,
        mapped: &mut MappedImage,
        port: u16,
        width: usize,
    ) -> Result<(), String> {
        let cpl = self.current_cpl();
        let iopl = ((self.state.eflags >> 12) & 3) as u8;
        let in_vm86 = self.state.eflags & (1 << 17) != 0;
        if (!in_vm86 && cpl <= iopl) || (in_vm86 && iopl == 3) {
            return Ok(());
        }
        if !self.tr.valid || self.tr.limit < 103 {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(0),
                "I/O permission check requires a valid TSS I/O-map base (#GP(0))",
            );
        }
        if self.tr.kind != TssDescriptorKind::Busy32 {
            return self.raise_guest_fault(
                GuestFault::GeneralProtection(0),
                "16-bit TSS has no I/O permission bitmap; privileged I/O is denied (#GP(0))",
            );
        }
        let iomap_address = self.tr.base.checked_add(102).ok_or_else(|| {
            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
            "TSS I/O-map base address overflows (#GP(0))".to_string()
        })?;
        let iomap_base = self.read_system_mem(mapped, iomap_address, 2)? as u16;
        let tss_limit_end = u64::from(self.tr.base) + u64::from(self.tr.limit);
        for byte_index in 0..width {
            let current_port = port.wrapping_add(byte_index as u16);
            let bitmap_byte_offset = u32::from(iomap_base)
                .checked_add(u32::from(current_port >> 3))
                .ok_or_else(|| {
                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                    "I/O permission bitmap offset overflows (#GP(0))".to_string()
                })?;
            let bitmap_address = self.tr.base.checked_add(bitmap_byte_offset).ok_or_else(|| {
                self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                "I/O permission bitmap address overflows (#GP(0))".to_string()
            })?;
            if u64::from(bitmap_address) > tss_limit_end {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(0),
                    "I/O permission bitmap extends beyond the TSS limit (#GP(0))",
                );
            }
            let permissions = self.read_system_mem(mapped, bitmap_address, 1)? as u8;
            if permissions & (1 << (current_port & 7)) != 0 {
                return self.raise_guest_fault(
                    GuestFault::GeneralProtection(0),
                    format!("I/O port {current_port:#06x} is denied by the TSS bitmap (#GP(0))"),
                );
            }
        }
        Ok(())
    }

    fn record_io_breakpoint_hits(&mut self, port: u16, width: usize) {
        if self.cr4 & (1 << 3) == 0 {
            return;
        }
        for index in 0..4 {
            let enable = (self.debug_registers[7] >> (index * 2)) & 0x3;
            let rw = (self.debug_registers[7] >> (16 + index * 4)) & 0x3;
            let len_code = (self.debug_registers[7] >> (18 + index * 4)) & 0x3;
            let breakpoint_len = match len_code {
                0 => 1u16,
                1 => 2,
                3 => 4,
                _ => continue,
            };
            if enable == 0 || rw != 2 {
                continue;
            }
            let breakpoint_start = self.debug_registers[index] as u16;
            for byte_index in 0..width {
                let current_port = port.wrapping_add(byte_index as u16);
                let distance = current_port.wrapping_sub(breakpoint_start);
                if distance < breakpoint_len {
                    self.pending_data_debug_hits |= 1 << index;
                    break;
                }
            }
        }
    }

    fn read_io_port(&mut self, port: u16, width: usize) -> u32 {
        let mut bytes = [0u8; 4];
        for (index, byte) in bytes.iter_mut().take(width).enumerate() {
            *byte = self.io_ports[usize::from(port.wrapping_add(index as u16))];
        }
        u32::from_le_bytes(bytes)
    }

    fn write_io_port(&mut self, port: u16, width: usize, value: u32) {
        let bytes = value.to_le_bytes();
        for (index, byte) in bytes.iter().take(width).enumerate() {
            let address = usize::from(port.wrapping_add(index as u16));
            self.io_ports[address] = *byte;
        }
    }

    fn record_data_breakpoint_hits(&mut self, address: u32, width: usize, is_write: bool) {
        let access_end = u64::from(address) + width as u64;
        for index in 0..4 {
            let enable = (self.debug_registers[7] >> (index * 2)) & 0x3;
            let rw = (self.debug_registers[7] >> (16 + index * 4)) & 0x3;
            let len_code = (self.debug_registers[7] >> (18 + index * 4)) & 0x3;
            let breakpoint_len = match len_code {
                0 => 1u64,
                1 => 2,
                3 => 4,
                _ => continue,
            };
            let watches_access = match rw {
                1 => is_write,
                3 => true,
                _ => false,
            };
            if enable == 0 || !watches_access {
                continue;
            }
            let breakpoint_start = u64::from(self.debug_registers[index]);
            let breakpoint_end = breakpoint_start + breakpoint_len;
            if u64::from(address) < breakpoint_end && breakpoint_start < access_end {
                self.pending_data_debug_hits |= 1 << index;
            }
        }
    }

    fn step_inner_unchecked(
        &mut self,
        mapped: &mut MappedImage,
        dispatch: Option<(
            &GuestCallRegistry,
            &BTreeMap<u32, ImportIdentity>,
            &mut CrtState,
        )>,
    ) -> Result<Option<StopReason>, String> {
        self.debug_access_active = true;
        self.pending_data_debug_hits = 0;
        let result = self.step_inner_unchecked_body(mapped, dispatch);
        self.debug_access_active = false;
        if result.is_ok() && self.pending_data_debug_hits != 0 {
            self.debug_registers[6] |= u32::from(self.pending_data_debug_hits);
            self.pending_data_debug_hits = 0;
            let trap_eip = self.state.eip;
            self.deliver_software_interrupt(mapped, 1, trap_eip, false, None)?;
            return Ok(None);
        }
        self.pending_data_debug_hits = 0;
        result
    }

    fn step_inner_unchecked_body(
        &mut self,
        mapped: &mut MappedImage,
        dispatch: Option<(
            &GuestCallRegistry,
            &BTreeMap<u32, ImportIdentity>,
            &mut CrtState,
        )>,
    ) -> Result<Option<StopReason>, String> {
        if self.pending_task_debug_trap {
            self.pending_task_debug_trap = false;
            let trap_eip = self.state.eip;
            self.deliver_software_interrupt(mapped, 1, trap_eip, false, None)?;
            return Ok(None);
        }
        if self.check_instruction_breakpoints(mapped)? {
            return Ok(None);
        }
        if self.pending_external_interrupt.is_some()
            && self.state.eflags & (1 << 9) != 0
            && self.interrupt_shadow == 0
        {
            let vector = self.pending_external_interrupt.take().unwrap();
            let return_eip = self.state.eip;
            self.deliver_software_interrupt(mapped, vector, return_eip, false, None)?;
            return Ok(None);
        }
        let start = self.state.eip;
        let mut cursor = start;
        self.active_segment_override = None;
        let mut fs_override = false;
        // Operand/address size defaults come from CS.D/B. In VM86 and
        // 16-bit protected code segments, the default is 16 bits.
        let default_32_bit_code = !self.cs.valid || self.cs.descriptor.default_32_bit();
        let mut operand_override = !default_32_bit_code;
        let mut rep_prefix: Option<u8> = None;
        let mut address_override = !default_32_bit_code;
        let mut last_prefix: Option<u8> = None;
        for _ in 0..8 {
            let byte = self.fetch_u8(mapped, cursor)?;
            match byte {
                0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 => {
                    self.active_segment_override = Some(match byte {
                        0x26 => 0, // ES
                        0x2e => 1, // CS
                        0x36 => 2, // SS
                        0x3e => 3, // DS
                        0x64 => 4, // FS
                        0x65 => 5, // GS
                        _ => unreachable!(),
                    });
                    fs_override = byte == 0x64;
                    last_prefix = Some(byte);
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                }
                0x67 => {
                    address_override = default_32_bit_code;
                    last_prefix = Some(byte);
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                }
                0x66 => {
                    operand_override = default_32_bit_code;
                    last_prefix = Some(byte);
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                }
                0xf2 | 0xf3 => {
                    rep_prefix = Some(byte);
                    last_prefix = Some(byte);
                    cursor = cursor.checked_add(1).ok_or("EIP overflow")?;
                }
                _ => break,
            }
        }
        let opcode = self.fetch_u8(mapped, cursor)?;
        if rep_prefix.is_some()
            && !matches!(
                opcode,
                0x6c | 0x6d | 0x6e | 0x6f |
                0xa4 | 0xa5 | 0xa6 | 0xa7 | 0xaa | 0xab | 0xac | 0xad | 0xae | 0xaf
            )
        {
            return Ok(Some(StopReason::UnsupportedOpcode {
                address: start,
                opcode: last_prefix.unwrap_or(opcode),
            }));
        }
        let next = cursor.checked_add(1).ok_or("EIP overflow")?;
        let unsupported =
            |address: u32, opcode: u8| Ok(Some(StopReason::UnsupportedOpcode { address, opcode }));
        match opcode {
            0xe4 | 0xe5 | 0xec | 0xed => {
                let port = if matches!(opcode, 0xe4 | 0xe5) {
                    u16::from(self.fetch_u8(mapped, next)?)
                } else {
                    self.state.edx as u16
                };
                let width = if matches!(opcode, 0xe4 | 0xec) {
                    1
                } else if operand_override {
                    2
                } else {
                    4
                };
                self.check_io_permission32(mapped, port, width)?;
                let value = self.read_io_port(port, width);
                self.record_io_breakpoint_hits(port, width);
                match width {
                    1 => self.write_reg8(0, value as u8),
                    2 => self.write_reg16(0, value as u16),
                    _ => self.state.eax = value,
                }
                self.state.eip = if matches!(opcode, 0xe4 | 0xe5) {
                    next.checked_add(1).ok_or("EIP overflow")?
                } else {
                    next
                };
            }
            0xe6 | 0xe7 | 0xee | 0xef => {
                let port = if matches!(opcode, 0xe6 | 0xe7) {
                    u16::from(self.fetch_u8(mapped, next)?)
                } else {
                    self.state.edx as u16
                };
                let width = if matches!(opcode, 0xe6 | 0xee) {
                    1
                } else if operand_override {
                    2
                } else {
                    4
                };
                self.check_io_permission32(mapped, port, width)?;
                let value = match width {
                    1 => u32::from(self.read_reg8(0)),
                    2 => u32::from(self.read_reg16(0)),
                    _ => self.state.eax,
                };
                self.write_io_port(port, width, value);
                self.record_io_breakpoint_hits(port, width);
                self.state.eip = if matches!(opcode, 0xe6 | 0xe7) {
                    next.checked_add(1).ok_or("EIP overflow")?
                } else {
                    next
                };
            }
            0x60 => {
                // PUSHA/PUSHAD stores the original SP/ESP between BX/EBX and BP/EBP.
                if operand_override {
                    let original_sp = self.state.esp as u16;
                    for value in [
                        self.read_reg16(0),
                        self.read_reg16(1),
                        self.read_reg16(2),
                        self.read_reg16(3),
                        original_sp,
                        self.read_reg16(5),
                        self.read_reg16(6),
                        self.read_reg16(7),
                    ] {
                        self.push16_mapped(mapped, value)?;
                    }
                } else {
                    let original_esp = self.state.esp;
                    for value in [
                        self.state.eax,
                        self.state.ecx,
                        self.state.edx,
                        self.state.ebx,
                        original_esp,
                        self.state.ebp,
                        self.state.esi,
                        self.state.edi,
                    ] {
                        self.push_mapped(mapped, value)?;
                    }
                }
                self.state.eip = next;
            }
            0x61 => {
                // POPA/POPAD consumes the saved SP/ESP slot without restoring it.
                if operand_override {
                    for register in [7, 6, 5] {
                        let value = self.pop16_mapped(mapped)?;
                        self.write_reg16(register, value);
                    }
                    self.adjust_esp(2)?; // discard saved SP
                    for register in [3, 2, 1, 0] {
                        let value = self.pop16_mapped(mapped)?;
                        self.write_reg16(register, value);
                    }
                } else {
                    self.state.edi = self.pop32_mapped(mapped)?;
                    self.state.esi = self.pop32_mapped(mapped)?;
                    self.state.ebp = self.pop32_mapped(mapped)?;
                    self.adjust_esp(4)?; // discard saved ESP
                    self.state.ebx = self.pop32_mapped(mapped)?;
                    self.state.edx = self.pop32_mapped(mapped)?;
                    self.state.ecx = self.pop32_mapped(mapped)?;
                    self.state.eax = self.pop32_mapped(mapped)?;
                }
                self.state.eip = next;
            }
            0x50..=0x57 => {
                let register = opcode - 0x50;
                if operand_override {
                    self.push16_mapped(mapped, self.read_reg16(register))?;
                } else {
                    self.push_mapped(mapped, self.read_reg32(register))?;
                }
                self.state.eip = next;
            }
            0x58..=0x5f => {
                let register = opcode - 0x58;
                if operand_override {
                    let value = self.pop16_mapped(mapped)?;
                    self.write_reg16(register, value);
                } else {
                    let value = self.pop32_mapped(mapped)?;
                    self.write_reg32(register, value);
                }
                self.state.eip = next;
            }
            0x27 | 0x2f => {
                // DAA/DAS: adjust the packed-BCD value in AL after ADD/SUB.
                let old_al = self.state.eax as u8;
                let old_cf = self.state.eflags & FLAG_CF != 0;
                let old_af = self.state.eflags & FLAG_AF != 0;
                let low_adjust = (old_al & 0x0f) > 9 || old_af;
                let high_adjust = old_al > 0x99 || old_cf;
                let mut al = old_al;
                if low_adjust {
                    al = if opcode == 0x27 { al.wrapping_add(6) } else { al.wrapping_sub(6) };
                }
                if high_adjust {
                    al = if opcode == 0x27 { al.wrapping_add(0x60) } else { al.wrapping_sub(0x60) };
                }
                self.state.eax = (self.state.eax & !0xff) | u32::from(al);
                let mut flags = self.state.eflags & !(FLAG_CF | FLAG_AF | FLAG_PF | FLAG_ZF | FLAG_SF);
                if high_adjust { flags |= FLAG_CF; }
                if low_adjust { flags |= FLAG_AF; }
                flags |= Self::result_flags(u32::from(al), 8) & (FLAG_PF | FLAG_ZF | FLAG_SF);
                self.state.eflags = flags;
                self.state.eip = next;
            }
            0x37 | 0x3f => {
                // AAA/AAS adjust AX after unpacked-BCD arithmetic.
                let al = self.state.eax as u8;
                let adjust = (al & 0x0f) > 9 || self.state.eflags & FLAG_AF != 0;
                let ax = self.state.eax as u16;
                let adjusted = if adjust {
                    if opcode == 0x37 { ax.wrapping_add(0x0106) } else { ax.wrapping_sub(0x0106) }
                } else {
                    ax
                };
                let al = (adjusted as u8) & 0x0f;
                self.state.eax = (self.state.eax & 0xffff_0000) | (adjusted & 0xff00) | u16::from(al) as u32;
                self.state.eflags &= !(FLAG_CF | FLAG_AF);
                if adjust { self.state.eflags |= FLAG_CF | FLAG_AF; }
                self.state.eip = next;
            }
            0xd4 | 0xd5 => {
                // AAM/AAD use the encoded radix; radix zero on AAM raises #DE.
                let radix = self.fetch_u8(mapped, next)?;
                if opcode == 0xd4 {
                    if radix == 0 {
                        self.pending_guest_fault = Some(GuestFault::DivideError);
                        return Err(format!("AAM radix zero raised #DE at {start:#010x}"));
                    }
                    let al = self.state.eax as u8;
                    let quotient = al / radix;
                    let remainder = al % radix;
                    self.state.eax = (self.state.eax & 0xffff_0000)
                        | (u32::from(quotient) << 8)
                        | u32::from(remainder);
                    let flags = Self::result_flags(u32::from(remainder), 8);
                    self.state.eflags = (self.state.eflags & !(FLAG_PF | FLAG_ZF | FLAG_SF)) | flags;
                } else {
                    let ax = self.state.eax as u16;
                    let value = ((u32::from((ax >> 8) as u8) * u32::from(radix))
                        + u32::from(ax as u8)) as u8;
                    self.state.eax = (self.state.eax & 0xffff_0000) | u32::from(value);
                    let flags = Self::result_flags(u32::from(value), 8);
                    self.state.eflags = (self.state.eflags & !(FLAG_PF | FLAG_ZF | FLAG_SF)) | flags;
                }
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x60 => {
                // PUSHA/PUSHAD stores the original SP/ESP in the fifth slot.
                if operand_override {
                    let original_sp = self.state.esp as u16;
                    for value in [
                        self.read_reg16(0), self.read_reg16(1), self.read_reg16(2),
                        self.read_reg16(3), original_sp, self.read_reg16(5),
                        self.read_reg16(6), self.read_reg16(7),
                    ] {
                        self.push16_mapped(mapped, value)?;
                    }
                } else {
                    let original_esp = self.state.esp;
                    for value in [
                        self.state.eax, self.state.ecx, self.state.edx, self.state.ebx,
                        original_esp, self.state.ebp, self.state.esi, self.state.edi,
                    ] {
                        self.push_mapped(mapped, value)?;
                    }
                }
                self.state.eip = next;
            }
            0x61 => {
                // POPA/POPAD discards the saved SP/ESP slot rather than loading it.
                if operand_override {
                    for register in [7u8, 6, 5] {
                        let value = self.pop16_mapped(mapped)?;
                        self.write_reg16(register, value);
                    }
                    let _discarded_sp = self.pop16_mapped(mapped)?;
                    for register in [3u8, 2, 1, 0] {
                        let value = self.pop16_mapped(mapped)?;
                        self.write_reg16(register, value);
                    }
                } else {
                    for register in [7u8, 6, 5] {
                        let value = self.pop32_mapped(mapped)?;
                        self.write_reg32(register, value);
                    }
                    let _discarded_esp = self.pop32_mapped(mapped)?;
                    for register in [3u8, 2, 1, 0] {
                        let value = self.pop32_mapped(mapped)?;
                        self.write_reg32(register, value);
                    }
                }
                self.state.eip = next;
            }
            0x06 | 0x0e | 0x16 | 0x1e => {
                // PUSH ES, CS, SS, DS.
                let selector = match opcode {
                    0x06 => self.es.selector,
                    0x0e => self.cs.selector,
                    0x16 => self.ss.selector,
                    0x1e => self.ds.selector,
                    _ => unreachable!(),
                };
                if operand_override {
                    self.push16_mapped(mapped, selector)?;
                } else {
                    self.push_mapped(mapped, u32::from(selector))?;
                }
                self.state.eip = next;
            }
            0x07 | 0x17 | 0x1f => {
                // POP ES, SS, DS. CS has no POP encoding.
                let selector = if operand_override {
                    self.pop16_mapped(mapped)?
                } else {
                    self.pop32_mapped(mapped)? as u16
                };
                let segment = match opcode {
                    0x07 => 0,
                    0x17 => 2,
                    0x1f => 3,
                    _ => unreachable!(),
                };
                self.load_segment(segment, selector, mapped)?;
                self.state.eip = next;
            }
            0x40..=0x47 => {
                if operand_override {
                    self.inc_dec16(opcode - 0x40, false);
                } else {
                    self.inc_dec32(opcode - 0x40, false)?;
                }
                self.state.eip = next;
            }
            0x48..=0x4f => {
                if operand_override {
                    self.inc_dec16(opcode - 0x48, true);
                } else {
                    self.inc_dec32(opcode - 0x48, true)?;
                }
                self.state.eip = next;
            }
            0x88 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let value = self.read_reg8(rm.reg_field);
                self.write_rm8(mapped, &rm, fs_override, value)?;
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x89 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if operand_override {
                    let value = self.read_reg16(rm.reg_field);
                    self.write_rm16(mapped, &rm, fs_override, value)?;
                } else {
                    let value = self.read_reg32(rm.reg_field);
                    self.write_rm32(mapped, &rm, fs_override, value)?;
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x8a => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let value = self.read_rm8(mapped, &rm, fs_override)?;
                self.write_reg8(rm.reg_field, value);
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x8b => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if operand_override {
                    let value = self.read_rm16(mapped, &rm, fs_override)?;
                    self.write_reg16(rm.reg_field, value);
                } else {
                    let value = self.read_rm32(mapped, &rm, fs_override)?;
                    self.write_reg32(rm.reg_field, value);
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x8c => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if rm.reg_field > 5 {
                    return unsupported(start, opcode);
                }
                self.write_rm16(mapped, &rm, fs_override, self.segment_selector(rm.reg_field)?)?;
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x8e => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if rm.is_reg && rm.reg_field == 1 {
                    self.pending_guest_fault = Some(GuestFault::InvalidOpcode);
                    return Err(format!("MOV CS encoding raises #UD at {start:#010x}"));
                }
                if rm.reg_field > 5 || rm.reg_field == 1 {
                    return unsupported(start, opcode);
                }
                let selector = self.read_rm16(mapped, &rm, fs_override)?;
                self.load_segment(rm.reg_field, selector, mapped)?;
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x8d => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if rm.is_reg {
                    return unsupported(start, opcode);
                }
                if operand_override {
                    self.write_reg16(rm.reg_field, rm.offset as u16);
                } else {
                    self.write_reg32(rm.reg_field, rm.offset);
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x6c | 0x6d | 0x6e | 0x6f => {
                let completed = self.exec_string_io(
                    mapped, opcode, operand_override, address_override, rep_prefix, fs_override,
                )?;
                if completed {
                    self.state.eip = next;
                }
            }
            0xa4 | 0xa5 | 0xa6 | 0xa7 | 0xaa | 0xab | 0xac | 0xad | 0xae | 0xaf => {
                let completed = self.exec_string_op(mapped, opcode, operand_override, address_override, rep_prefix, start, fs_override)?;
                if completed {
                    self.state.eip = next;
                }
            }
            0x90 => {
                // Segment-override prefixes are ignored by instructions that
                // do not access memory; they do not make NOP unsupported.
                self.state.eip = next;
            }
            0x91..=0x97 => {
                let register = opcode - 0x90;
                if operand_override {
                    let eax = self.read_reg16(0);
                    let other = self.read_reg16(register);
                    self.write_reg16(0, other);
                    self.write_reg16(register, eax);
                } else {
                    let eax = self.read_reg32(0);
                    let other = self.read_reg32(register);
                    self.write_reg32(0, other);
                    self.write_reg32(register, eax);
                }
                self.state.eip = next;
            }
            0x6a => {
                let immediate = self.fetch_u8(mapped, next)? as i8;
                if operand_override {
                    self.push16_mapped(mapped, immediate as i16 as u16)?;
                } else {
                    self.push_mapped(mapped, immediate as i32 as u32)?;
                }
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x68 => {
                if operand_override {
                    let immediate = self.fetch_u16(mapped, next)?;
                    self.push16_mapped(mapped, immediate)?;
                    self.state.eip = next.checked_add(2).ok_or("EIP overflow")?;
                } else {
                    let immediate = self.fetch_u32(mapped, next)?;
                    self.push_mapped(mapped, immediate)?;
                    self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
                }
            }
            0xa8 | 0xa9 => {
                let bits = if opcode == 0xa8 {
                    8
                } else if operand_override {
                    16
                } else {
                    32
                };
                let immediate = if bits == 8 {
                    u32::from(self.fetch_u8(mapped, next)?)
                } else if bits == 16 {
                    u32::from(self.fetch_u16(mapped, next)?)
                } else {
                    self.fetch_u32(mapped, next)?
                };
                let lhs = if bits == 8 {
                    self.state.eax & 0xff
                } else if bits == 16 {
                    self.state.eax & 0xffff
                } else {
                    self.state.eax
                };
                let (_, flags) = Self::compute_alu(4, lhs, immediate, bits, false);
                self.apply_flags(flags);
                self.state.eip = next
                    .checked_add(match bits {
                        8 => 1,
                        16 => 2,
                        _ => 4,
                    })
                    .ok_or("EIP overflow")?;
            }
            0xa0 => {
                let address = self.fetch_u32(mapped, next)?;
                let effective = self.checked_moffs_address(address, fs_override, 1, false)?;
                self.state.eax = (self.state.eax & !0xff)
                    | u32::from(self.read_mem(mapped, effective, 1)? as u8);
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0xa1 => {
                let address = self.fetch_u32(mapped, next)?;
                let effective = self.checked_moffs_address(address, fs_override, if operand_override { 2 } else { 4 }, false)?;
                if operand_override {
                    let value = self.read_mem(mapped, effective, 2)? as u16;
                    self.write_reg16(0, value);
                } else {
                    self.state.eax = self.read_mem(mapped, effective, 4)?;
                }
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0xa2 => {
                let address = self.fetch_u32(mapped, next)?;
                let effective = self.checked_moffs_address(address, fs_override, 1, true)?;
                let value = self.state.eax & 0xff;
                self.write_mem(mapped, effective, 1, value)?;
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0xa3 => {
                let address = self.fetch_u32(mapped, next)?;
                let effective = self.checked_moffs_address(address, fs_override, if operand_override { 2 } else { 4 }, true)?;
                if operand_override {
                    self.write_mem(mapped, effective, 2, u32::from(self.read_reg16(0)))?;
                } else {
                    self.write_mem(mapped, effective, 4, self.state.eax)?;
                }
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0xb8..=0xbf => {
                let register = opcode - 0xb8;
                if operand_override {
                    let immediate = self.fetch_u16(mapped, next)?;
                    self.write_reg16(register, immediate);
                    self.state.eip = next.checked_add(2).ok_or("EIP overflow")?;
                } else {
                    let immediate = self.fetch_u32(mapped, next)?;
                    self.write_reg32(register, immediate);
                    self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
                }
            }
            0xb0..=0xb7 => {
                let immediate = self.fetch_u8(mapped, next)?;
                self.write_reg8(opcode - 0xb0, immediate);
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0xc6 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if rm.reg_field != 0 {
                    return unsupported(start, opcode);
                }
                let immediate_address = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                let immediate = self.fetch_u8(mapped, immediate_address)?;
                self.write_rm8(mapped, &rm, fs_override, immediate)?;
                self.state.eip = immediate_address.checked_add(1).ok_or("EIP overflow")?;
            }
            0xc7 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if rm.reg_field != 0 {
                    return unsupported(start, opcode);
                }
                let immediate_address = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                if operand_override {
                    let immediate = self.fetch_u16(mapped, immediate_address)?;
                    self.write_rm16(mapped, &rm, fs_override, immediate)?;
                    self.state.eip = immediate_address.checked_add(2).ok_or("EIP overflow")?;
                } else {
                    let immediate = self.fetch_u32(mapped, immediate_address)?;
                    self.write_rm32(mapped, &rm, fs_override, immediate)?;
                    self.state.eip = immediate_address.checked_add(4).ok_or("EIP overflow")?;
                }
            }
            0xc0 | 0xc1 | 0xd0 | 0xd1 | 0xd2 | 0xd3 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let bits = if opcode == 0xc0 || opcode == 0xd0 || opcode == 0xd2 {
                    8
                } else if operand_override {
                    16
                } else {
                    32
                };
                let (count, end) = match opcode {
                    0xc0 | 0xc1 => {
                        let at = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                        (
                            self.fetch_u8(mapped, at)?,
                            at.checked_add(1).ok_or("EIP overflow")?,
                        )
                    }
                    0xd0 | 0xd1 => (1, next.checked_add(rm.consumed).ok_or("EIP overflow")?),
                    0xd2 | 0xd3 => (
                        (self.state.ecx & 0xff) as u8,
                        next.checked_add(rm.consumed).ok_or("EIP overflow")?,
                    ),
                    _ => unreachable!(),
                };
                let op = rm.reg_field;
                self.exec_shift(mapped, &rm, fs_override, op, count, bits)?;
                self.state.eip = end;
            }
            0x69 | 0x6b => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let immediate_at = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                if operand_override {
                    let (immediate, end) = if opcode == 0x69 {
                        (
                            self.fetch_u16(mapped, immediate_at)? as i16 as i32,
                            immediate_at.checked_add(2).ok_or("EIP overflow")?,
                        )
                    } else {
                        (
                            self.fetch_u8(mapped, immediate_at)? as i8 as i32,
                            immediate_at.checked_add(1).ok_or("EIP overflow")?,
                        )
                    };
                    let source = self.read_rm16(mapped, &rm, fs_override)? as i16 as i32;
                    let product = source * immediate;
                    let result = product as u16;
                    self.write_reg16(rm.reg_field, result);
                    let overflow = i32::from(result as i16) != product;
                    let mut flags = self.state.eflags & !(FLAG_CF | FLAG_OF | FLAG_AF);
                    if overflow {
                        flags |= FLAG_CF | FLAG_OF;
                    }
                    self.state.eflags = flags;
                    self.state.eip = end;
                } else {
                    let (immediate, end) = if opcode == 0x69 {
                        (
                            self.fetch_u32(mapped, immediate_at)? as i32,
                            immediate_at.checked_add(4).ok_or("EIP overflow")?,
                        )
                    } else {
                        (
                            self.fetch_u8(mapped, immediate_at)? as i8 as i32,
                            immediate_at.checked_add(1).ok_or("EIP overflow")?,
                        )
                    };
                    let source = self.read_rm32(mapped, &rm, fs_override)?;
                    let product = i64::from(source as i32) * i64::from(immediate);
                    let result = product as u32;
                    self.write_reg32(rm.reg_field, result);
                    let overflow = i64::from(result as i32) != product;
                    let mut flags = self.state.eflags & !(FLAG_CF | FLAG_OF | FLAG_AF);
                    if overflow {
                        flags |= FLAG_CF | FLAG_OF;
                    }
                    self.state.eflags = flags;
                    self.state.eip = end;
                }
            }
            0xf6 | 0xf7 => {
                let bits = if opcode == 0xf6 {
                    8
                } else if operand_override {
                    16
                } else {
                    32
                };
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let extension = rm.reg_field;
                let end = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                match extension {
                    0 => {
                        // TEST r/m, immediate. The immediate is the operand width,
                        // not the host register width.
                        let (lhs, immediate, width, immediate_size) = match bits {
                            8 => (
                                u32::from(self.read_rm8(mapped, &rm, fs_override)?),
                                u32::from(self.fetch_u8(mapped, end)?),
                                8,
                                1,
                            ),
                            16 => (
                                u32::from(self.read_rm16(mapped, &rm, fs_override)?),
                                u32::from(self.fetch_u16(mapped, end)?),
                                16,
                                2,
                            ),
                            _ => (
                                self.read_rm32(mapped, &rm, fs_override)?,
                                self.fetch_u32(mapped, end)?,
                                32,
                                4,
                            ),
                        };
                        let (_, flags) = Self::compute_alu(4, lhs, immediate, width, false);
                        self.apply_flags(flags);
                        self.state.eip = end
                            .checked_add(immediate_size)
                            .ok_or("EIP overflow")?;
                    }
                    2 => {
                        // NOT does not modify flags.
                        match bits {
                            8 => {
                                let value = self.read_rm8(mapped, &rm, fs_override)?;
                                self.write_rm8(mapped, &rm, fs_override, !value)?;
                            }
                            16 => {
                                let value = self.read_rm16(mapped, &rm, fs_override)?;
                                self.write_rm16(mapped, &rm, fs_override, !value)?;
                            }
                            _ => {
                                let value = self.read_rm32(mapped, &rm, fs_override)?;
                                self.write_rm32(mapped, &rm, fs_override, !value)?;
                            }
                        }
                        self.state.eip = end;
                    }
                    3 => {
                        // NEG computes zero minus the selected operand width.
                        match bits {
                            8 => {
                                let value = u32::from(self.read_rm8(mapped, &rm, fs_override)?);
                                let (result, flags) = Self::compute_alu(5, 0, value, 8, false);
                                self.write_rm8(mapped, &rm, fs_override, result as u8)?;
                                self.apply_flags(flags);
                            }
                            16 => {
                                let value = u32::from(self.read_rm16(mapped, &rm, fs_override)?);
                                let (result, flags) = Self::compute_alu(5, 0, value, 16, false);
                                self.write_rm16(mapped, &rm, fs_override, result as u16)?;
                                self.apply_flags(flags);
                            }
                            _ => {
                                let value = self.read_rm32(mapped, &rm, fs_override)?;
                                let (result, flags) = Self::compute_alu(5, 0, value, 32, false);
                                self.write_rm32(mapped, &rm, fs_override, result)?;
                                self.apply_flags(flags);
                            }
                        }
                        self.state.eip = end;
                    }
                    4 | 5 => {
                        // One-operand MUL/IMUL. Byte forms produce AX; word forms
                        // produce DX:AX; dword forms produce EDX:EAX.
                        if bits == 8 {
                            let operand = u32::from(self.read_rm8(mapped, &rm, fs_override)?);
                            let al = self.state.eax & 0xff;
                            let product = if extension == 4 {
                                al * operand
                            } else {
                                (al as i8 as i32 * operand as u8 as i8 as i32) as u32
                            };
                            self.state.eax = (self.state.eax & 0xffff_0000) | (product & 0xffff);
                            let overflow = if extension == 4 {
                                product > 0xff
                            } else {
                                (product as i16 as i32) != product as i32
                            };
                            self.state.eflags &= !(FLAG_CF | FLAG_OF | FLAG_AF);
                            if overflow {
                                self.state.eflags |= FLAG_CF | FLAG_OF;
                            }
                        } else if bits == 16 {
                            let operand = self.read_rm16(mapped, &rm, fs_override)?;
                            let ax = self.state.eax as u16;
                            if extension == 4 {
                                let product = u32::from(ax) * u32::from(operand);
                                self.write_reg16(0, product as u16);
                                self.write_reg16(2, (product >> 16) as u16);
                                let overflow = (product >> 16) != 0;
                                self.state.eflags &= !(FLAG_CF | FLAG_OF | FLAG_AF);
                                if overflow {
                                    self.state.eflags |= FLAG_CF | FLAG_OF;
                                }
                            } else {
                                let product = i32::from(ax as i16) * i32::from(operand as i16);
                                self.write_reg16(0, product as u16);
                                self.write_reg16(2, (product >> 16) as u16);
                                let overflow = i32::from(product as i16) != product;
                                self.state.eflags &= !(FLAG_CF | FLAG_OF | FLAG_AF);
                                if overflow {
                                    self.state.eflags |= FLAG_CF | FLAG_OF;
                                }
                            }
                        } else {
                            let operand = self.read_rm32(mapped, &rm, fs_override)?;
                            if extension == 4 {
                                let product = u64::from(self.state.eax) * u64::from(operand);
                                self.state.eax = product as u32;
                                self.state.edx = (product >> 32) as u32;
                                let overflow = self.state.edx != 0;
                                self.state.eflags &= !(FLAG_CF | FLAG_OF | FLAG_AF);
                                if overflow {
                                    self.state.eflags |= FLAG_CF | FLAG_OF;
                                }
                            } else {
                                let product =
                                    i64::from(self.state.eax as i32) * i64::from(operand as i32);
                                self.state.eax = product as u32;
                                self.state.edx = (product >> 32) as u32;
                                let overflow = i64::from(self.state.eax as i32) != product;
                                self.state.eflags &= !(FLAG_CF | FLAG_OF | FLAG_AF);
                                if overflow {
                                    self.state.eflags |= FLAG_CF | FLAG_OF;
                                }
                            }
                        }
                        self.state.eip = end;
                    }
                    6 | 7 => {
                        // DIV/IDIV. Division faults are surfaced as guest divide
                        // errors rather than allowing host integer panics.
                        if bits == 8 {
                            let divisor_raw = self.read_rm8(mapped, &rm, fs_override)?;
                            if divisor_raw == 0 {
                                self.pending_guest_fault = Some(GuestFault::DivideError);
                                return Err(format!("divide error at {start:#010x}"));
                            }
                            let dividend = self.state.eax as u16;
                            if extension == 6 {
                                let divisor = u16::from(divisor_raw);
                                let quotient = dividend / divisor;
                                let remainder = dividend % divisor;
                                if quotient > u16::from(u8::MAX) {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("divide overflow at {start:#010x}"));
                                }
                                self.state.eax = (self.state.eax & 0xffff_0000)
                                    | (u32::from(remainder) << 8)
                                    | u32::from(quotient);
                            } else {
                                let dividend = i32::from(dividend as i16);
                                let divisor = i32::from(divisor_raw as i8);
                                let quotient = dividend / divisor;
                                let remainder = dividend % divisor;
                                if !(-128..=127).contains(&quotient) {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("signed divide overflow at {start:#010x}"));
                                }
                                self.state.eax = (self.state.eax & 0xffff_0000)
                                    | (((remainder as u32) & 0xff) << 8)
                                    | ((quotient as u32) & 0xff);
                            }
                        } else if bits == 16 {
                            let divisor_raw = self.read_rm16(mapped, &rm, fs_override)?;
                            if divisor_raw == 0 {
                                self.pending_guest_fault = Some(GuestFault::DivideError);
                                return Err(format!("divide error at {start:#010x}"));
                            }
                            let dividend =
                                (u32::from(self.state.edx as u16) << 16) | u32::from(self.state.eax as u16);
                            if extension == 6 {
                                let divisor = u32::from(divisor_raw);
                                let quotient = dividend / divisor;
                                let remainder = dividend % divisor;
                                if quotient > u32::from(u16::MAX) {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("divide overflow at {start:#010x}"));
                                }
                                self.write_reg16(0, quotient as u16);
                                self.write_reg16(2, remainder as u16);
                            } else {
                                let dividend = dividend as i32;
                                let divisor = i32::from(divisor_raw as i16);
                                if dividend == i32::MIN && divisor == -1 {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("signed divide overflow at {start:#010x}"));
                                }
                                let quotient = dividend / divisor;
                                let remainder = dividend % divisor;
                                if !(-32768..=32767).contains(&quotient) {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("signed divide overflow at {start:#010x}"));
                                }
                                self.write_reg16(0, quotient as u16);
                                self.write_reg16(2, remainder as u16);
                            }
                        } else {
                            let divisor = self.read_rm32(mapped, &rm, fs_override)?;
                            if divisor == 0 {
                                self.pending_guest_fault = Some(GuestFault::DivideError);
                                return Err(format!("divide error at {start:#010x}"));
                            }
                            let dividend =
                                (u64::from(self.state.edx) << 32) | u64::from(self.state.eax);
                            if extension == 6 {
                                let quotient = dividend / u64::from(divisor);
                                let remainder = dividend % u64::from(divisor);
                                if quotient > u64::from(u32::MAX) {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("divide overflow at {start:#010x}"));
                                }
                                self.state.eax = quotient as u32;
                                self.state.edx = remainder as u32;
                            } else {
                                let dividend = dividend as i64;
                                let divisor = divisor as i32 as i64;
                                if dividend == i64::MIN && divisor == -1 {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("signed divide overflow at {start:#010x}"));
                                }
                                let quotient = dividend / divisor;
                                let remainder = dividend % divisor;
                                if quotient < i64::from(i32::MIN) || quotient > i64::from(i32::MAX) {
                                    self.pending_guest_fault = Some(GuestFault::DivideError);
                                    return Err(format!("signed divide overflow at {start:#010x}"));
                                }
                                self.state.eax = quotient as u32;
                                self.state.edx = remainder as u32;
                            }
                        }
                        self.state.eip = end;
                    }
                    _ => return unsupported(start, opcode),
                }
            }
            0x98 | 0x99 => {
                if opcode == 0x98 {
                    if operand_override {
                        // 66 98 = CBW: sign-extend AL into AX, preserving upper 16 bits.
                        let ax = (self.state.eax as u8 as i8 as i16) as u16;
                        self.state.eax = (self.state.eax & 0xffff_0000) | u32::from(ax);
                    } else {
                        // 98 = CWDE: sign-extend AX into EAX.
                        self.state.eax = self.state.eax as i16 as i32 as u32;
                    }
                } else if operand_override {
                    let sign = if self.state.eax & 0x8000 != 0 {
                        0xffff
                    } else {
                        0
                    };
                    self.write_reg16(2, sign);
                } else {
                    self.state.edx = if self.state.eax & 0x8000_0000 != 0 {
                        u32::MAX
                    } else {
                        0
                    };
                }
                self.state.eip = next;
            }
            0xcc => {
                self.deliver_software_interrupt(mapped, 3, next, true, None)?;
            }
            0xcd => {
                let vector = self.fetch_u8(mapped, next)?;
                let return_eip = next.checked_add(1).ok_or("EIP overflow")?;
                self.deliver_software_interrupt(mapped, vector, return_eip, true, None)?;
            }
            0xce => {
                // INTO is a one-byte conditional trap. Its return address is
                // the following instruction, and the IDT gate is not subject
                // to the software-INT DPL check.
                if self.state.eflags & FLAG_OF != 0 {
                    self.deliver_software_interrupt(mapped, 4, next, false, None)?;
                } else {
                    self.state.eip = next;
                }
            }
            0xcf => {
                if self.state.eflags & (1 << 14) != 0 {
                    self.task_return_iret(mapped, next)?;
                } else {
                    if self.state.eflags & (1 << 17) != 0 {
                        let iopl = ((self.state.eflags >> 12) & 3) as u8;
                        if iopl != 3 {
                            return self.raise_guest_fault(
                                GuestFault::GeneralProtection(0),
                                "VM86 IRET requires IOPL=3 (#GP(0))",
                            );
                        }
                        let old_esp = self.state.esp;
                        let old_cpl = self.current_cpl();
                        let width = if operand_override { 2usize } else { 4usize };
                        let frame = self.read_stack_frame(
                            mapped, self.ss, old_esp, width * 3, width, true,
                        )?;
                        let (return_eip, selector, flags) = if operand_override {
                            (
                                u32::from(u16::from_le_bytes([frame[0], frame[1]])),
                                u16::from_le_bytes([frame[2], frame[3]]),
                                u32::from(u16::from_le_bytes([frame[4], frame[5]])),
                            )
                        } else {
                            (
                                u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]),
                                u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as u16,
                                u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]),
                            )
                        };
                        if return_eip > 0xffff {
                            return self.raise_guest_fault(
                                GuestFault::GeneralProtection(0),
                                "VM86 IRET target IP exceeds 16-bit range (#GP(0))",
                            );
                        }
                        self.cs = Self::vm86_segment_cache(selector, true);
                        self.cs_base = self.cs.descriptor.base;
                        self.state.eip = return_eip;
                        self.state.esp = Self::adjusted_stack_pointer_for_segment(
                            self.ss, old_esp, (width * 3) as u32,
                        )?;
                        self.state.eflags =
                            self.restore_iret_flags(flags, operand_override, old_cpl) | (1 << 17);
                    } else if operand_override {
                    let old_cpl = self.current_cpl();
                    let old_esp = self.state.esp;
                    let frame = self.read_stack_frame(mapped, self.ss, old_esp, 6, 2, old_cpl == 3)?;
                    let return_eip = u16::from_le_bytes([frame[0], frame[1]]);
                    let selector = u16::from_le_bytes([frame[2], frame[3]]);
                    let flags = u16::from_le_bytes([frame[4], frame[5]]) as u32;
                    if selector & 0xfffc == 0 {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(0), "16-bit IRET through null CS selector (#GP)");
                    }
                    let new_cpl = (selector & 3) as u8;
                    if new_cpl < old_cpl {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), "16-bit IRET cannot return to a more privileged level (#GP)");
                    }
                    let (mut code_descriptor, code_address) = match self.read_selector_descriptor(selector, mapped) {
                        Ok(result) => result,
                        Err(error) => {
                            if self.pending_guest_fault.is_none() {
                                self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
                            }
                            return Err(error);
                        }
                    };
                    if !code_descriptor.present() {
                        return self.raise_guest_fault(GuestFault::SegmentNotPresent(u32::from(selector & 0xfffc)), "16-bit IRET target code segment not present (#NP)");
                    }
                    if !code_descriptor.executable() {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), "16-bit IRET target is not an executable segment (#GP)");
                    }
                    let conforming = code_descriptor.access & 0x04 != 0;
                    if (conforming && (new_cpl != old_cpl || code_descriptor.dpl() > old_cpl))
                        || (!conforming && code_descriptor.dpl() != new_cpl)
                    {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), "16-bit IRET target code privilege check failed (#GP)");
                    }
                    let target_cs = SegmentCache {
                        selector: (selector & !3) | u16::from(new_cpl),
                        descriptor: code_descriptor,
                        valid: true,
                    };
                    let target = match target_cs.check(u32::from(return_eip), 1, false, true) {
                        Ok(target) => target,
                        Err(error) => return self.raise_guest_fault(GuestFault::GeneralProtection(0), format!("{error} (#GP)")),
                    };
                    let outer_stack = if new_cpl > old_cpl {
                        let outer_frame = self.read_stack_frame(mapped, self.ss, old_esp, 10, 2, old_cpl == 3)?;
                        let new_sp = u16::from_le_bytes([outer_frame[6], outer_frame[7]]);
                        // A 16-bit IRET pops SP, not the full ESP register.
                        let new_esp = (old_esp & 0xffff_0000) | u32::from(new_sp);
                        let new_ss_selector = u16::from_le_bytes([outer_frame[8], outer_frame[9]]);
                        if new_ss_selector & 0xfffc == 0 {
                            return self.raise_guest_fault(GuestFault::GeneralProtection(0), "16-bit IRET outer return has null SS selector (#GP)");
                        }
                        let ss_error = u32::from(new_ss_selector & 0xfffc);
                        let (mut stack_descriptor, stack_address) = match self.read_selector_descriptor(new_ss_selector, mapped) {
                            Ok(result) => result,
                            Err(error) => {
                                if self.pending_guest_fault.is_none() {
                                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(ss_error));
                                }
                                return Err(error);
                            }
                        };
                        if !stack_descriptor.present() {
                            return self.raise_guest_fault(GuestFault::StackSegment(ss_error), "16-bit IRET outer SS not present (#SS)");
                        }
                        if let Err(error) = validate_segment_load(new_ss_selector, stack_descriptor, new_cpl, SegmentLoadKind::Stack) {
                            return self.raise_guest_fault(GuestFault::GeneralProtection(ss_error), error);
                        }
                        let stack = SegmentCache {
                            selector: (new_ss_selector & !3) | u16::from(new_cpl),
                            descriptor: stack_descriptor,
                            valid: true,
                        };
                         Some((u32::from(new_esp), stack, stack_address, stack_descriptor))
                    } else {
                        None
                    };
                    let outer_stack = if let Some((new_esp, stack, stack_address, mut stack_descriptor)) = outer_stack {
                        self.mark_descriptor_accessed(mapped, stack_address, &mut stack_descriptor)?;
                        Some((new_esp, SegmentCache { descriptor: stack_descriptor, ..stack }))
                    } else {
                        None
                    };
                    self.mark_descriptor_accessed(mapped, code_address, &mut code_descriptor)?;
                    if outer_stack.is_some() {
                        self.invalidate_data_segments_for_cpl(new_cpl);
                    }
                    self.cs = SegmentCache {
                        selector: target_cs.selector,
                        descriptor: code_descriptor,
                        valid: true,
                    };
                    self.cs_base = self.cs.descriptor.base;
                    if let Some((new_esp, stack)) = outer_stack {
                        self.ss = stack;
                        self.state.esp = new_esp;
                    } else {
                        self.state.esp = Self::adjusted_stack_pointer_for_segment(self.ss, old_esp, 6)?;
                    }
                    self.state.eflags = self.restore_iret_flags(flags, true, old_cpl);
                    self.state.eip = u32::from(return_eip);
                } else {
                    // Read the complete candidate frame without changing ESP.
                    // An outer-privilege return has two additional stack slots.
                    let old_esp = self.state.esp;
                    let old_cpl = self.current_cpl();
                    let frame = self.read_stack_frame(mapped, self.ss, old_esp, 12, 4, old_cpl == 3)?;
                    let return_eip = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
                    let selector = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as u16;
                    let flags = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]);
                    if flags & (1 << 17) != 0 {
                        if old_cpl != 0 {
                            return self.raise_guest_fault(
                                GuestFault::GeneralProtection(0),
                                "only CPL0 may IRET into VM86 mode (#GP(0))",
                            );
                        }
                        let vm_frame = self.read_stack_frame(
                            mapped, self.ss, old_esp, 36, 4, false,
                        )?;
                        let vm_eip = u32::from_le_bytes([
                            vm_frame[0], vm_frame[1], vm_frame[2], vm_frame[3],
                        ]);
                        if vm_eip > 0xffff {
                            return self.raise_guest_fault(
                                GuestFault::GeneralProtection(0),
                                "VM86 IRET EIP exceeds 16-bit IP range (#GP(0))",
                            );
                        }
                        let vm_cs = u32::from_le_bytes([
                            vm_frame[4], vm_frame[5], vm_frame[6], vm_frame[7],
                        ]) as u16;
                        let vm_flags = u32::from_le_bytes([
                            vm_frame[8], vm_frame[9], vm_frame[10], vm_frame[11],
                        ]);
                        let vm_esp = u32::from_le_bytes([
                            vm_frame[12], vm_frame[13], vm_frame[14], vm_frame[15],
                        ]);
                        let vm_ss = u32::from_le_bytes([
                            vm_frame[16], vm_frame[17], vm_frame[18], vm_frame[19],
                        ]) as u16;
                        let vm_es = u32::from_le_bytes([
                            vm_frame[20], vm_frame[21], vm_frame[22], vm_frame[23],
                        ]) as u16;
                        let vm_ds = u32::from_le_bytes([
                            vm_frame[24], vm_frame[25], vm_frame[26], vm_frame[27],
                        ]) as u16;
                        let vm_fs = u32::from_le_bytes([
                            vm_frame[28], vm_frame[29], vm_frame[30], vm_frame[31],
                        ]) as u16;
                        let vm_gs = u32::from_le_bytes([
                            vm_frame[32], vm_frame[33], vm_frame[34], vm_frame[35],
                        ]) as u16;
                        self.cs = Self::vm86_segment_cache(vm_cs, true);
                        self.ss = Self::vm86_segment_cache(vm_ss, false);
                        self.es = Self::vm86_segment_cache(vm_es, false);
                        self.ds = Self::vm86_segment_cache(vm_ds, false);
                        self.fs = Self::vm86_segment_cache(vm_fs, false);
                        self.gs = Self::vm86_segment_cache(vm_gs, false);
                        self.cs_base = self.cs.descriptor.base;
                        self.state.fs_base = self.fs.descriptor.base;
                        self.state.eip = vm_eip;
                        self.state.esp = vm_esp;
                        self.state.eflags = self.restore_iret_flags(vm_flags, false, old_cpl) | (1 << 17);
                        self.instructions_executed += 1;
                        return Ok(None);
                    }
                    let new_cpl = (selector & 3) as u8;
                    if selector & 0xfffc == 0 {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(0), "IRET through null CS selector (#GP)");
                    }
                    if new_cpl < old_cpl {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), "IRET cannot return to a more privileged level (#GP)");
                    }
                    let (mut code_descriptor, code_address) = match self.read_selector_descriptor(selector, mapped) {
                        Ok(result) => result,
                        Err(error) => {
                            if self.pending_guest_fault.is_none() {
                                self.pending_guest_fault = Some(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)));
                            }
                            return Err(error);
                        }
                    };
                    if !code_descriptor.present() {
                        return self.raise_guest_fault(GuestFault::SegmentNotPresent(u32::from(selector & 0xfffc)), "IRET target code segment not present (#NP)");
                    }
                    if !code_descriptor.executable() {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), "IRET target is not an executable segment (#GP)");
                    }
                    let conforming = code_descriptor.access & 0x04 != 0;
                    if (conforming && (new_cpl != old_cpl || code_descriptor.dpl() > old_cpl))
                        || (!conforming && code_descriptor.dpl() != new_cpl)
                    {
                        return self.raise_guest_fault(GuestFault::GeneralProtection(u32::from(selector & 0xfffc)), "IRET target code privilege check failed (#GP)");
                    }
                    let target_cs = SegmentCache {
                        selector: (selector & !3) | u16::from(new_cpl),
                        descriptor: code_descriptor,
                        valid: true,
                    };
                    let target = match target_cs.check(return_eip, 1, false, true) {
                        Ok(target) => target,
                        Err(error) => return self.raise_guest_fault(GuestFault::GeneralProtection(0), format!("{error} (#GP)")),
                    };
                    let outer_stack = if new_cpl > old_cpl {
                        let outer_frame = self.read_stack_frame(mapped, self.ss, old_esp, 20, 4, old_cpl == 3)?;
                        let new_esp = u32::from_le_bytes([
                            outer_frame[12], outer_frame[13], outer_frame[14], outer_frame[15],
                        ]);
                        let new_ss_selector = u32::from_le_bytes([
                            outer_frame[16], outer_frame[17], outer_frame[18], outer_frame[19],
                        ]) as u16;
                        if new_ss_selector & 0xfffc == 0 {
                            return self.raise_guest_fault(GuestFault::GeneralProtection(0), "IRET outer return has null SS selector (#GP)");
                        }
                        let ss_error = u32::from(new_ss_selector & 0xfffc);
                        let (mut stack_descriptor, stack_address) = match self.read_selector_descriptor(new_ss_selector, mapped) {
                            Ok(result) => result,
                            Err(error) => {
                                if self.pending_guest_fault.is_none() {
                                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(ss_error));
                                }
                                return Err(error);
                            }
                        };
                        if !stack_descriptor.present() {
                            return self.raise_guest_fault(GuestFault::StackSegment(ss_error), "IRET outer SS not present (#SS)");
                        }
                        if let Err(error) = validate_segment_load(new_ss_selector, stack_descriptor, new_cpl, SegmentLoadKind::Stack) {
                            return self.raise_guest_fault(GuestFault::GeneralProtection(ss_error), error);
                        }
                        let stack = SegmentCache {
                            selector: (new_ss_selector & !3) | u16::from(new_cpl),
                            descriptor: stack_descriptor,
                            valid: true,
                        };
                        Some((new_esp, stack, stack_address, stack_descriptor))
                    } else {
                        None
                    };
                    let outer_stack = if let Some((new_esp, stack, stack_address, mut stack_descriptor)) = outer_stack {
                        self.mark_descriptor_accessed(mapped, stack_address, &mut stack_descriptor)?;
                        Some((new_esp, SegmentCache { descriptor: stack_descriptor, ..stack }))
                    } else {
                        None
                    };
                    self.mark_descriptor_accessed(mapped, code_address, &mut code_descriptor)?;
                    if outer_stack.is_some() {
                        self.invalidate_data_segments_for_cpl(new_cpl);
                    }
                    self.cs = SegmentCache {
                        selector: target_cs.selector,
                        descriptor: code_descriptor,
                        valid: true,
                    };
                    self.cs_base = self.cs.descriptor.base;
                    if let Some((new_esp, stack)) = outer_stack {
                        self.ss = stack;
                        self.state.esp = new_esp;
                    } else {
                        self.state.esp = Self::adjusted_stack_pointer_for_segment(self.ss, old_esp, 12)?;
                    }
                    self.state.eflags = self.restore_iret_flags(flags, false, old_cpl);
                    self.state.eip = return_eip;
                    }
                }
            }
            0xf5 => {
                // CMC complements the carry flag and leaves all other flags alone.
                self.state.eflags ^= FLAG_CF;
                self.state.eip = next;
            }
            0xf8 => {
                self.state.eflags &= !FLAG_CF; // CLC
                self.state.eip = next;
            }
            0xf9 => {
                self.state.eflags |= FLAG_CF; // STC
                self.state.eip = next;
            }
            0xfa | 0xfb => {
                // CLI/STI are privileged when CPL exceeds IOPL, including VM86.
                let iopl = ((self.state.eflags >> 12) & 3) as u8;
                if self.current_cpl() > iopl {
                    return self.raise_guest_fault(
                        GuestFault::GeneralProtection(0),
                        if opcode == 0xfa {
                            "CLI with insufficient IOPL raises #GP(0)"
                        } else {
                            "STI with insufficient IOPL raises #GP(0)"
                        },
                    );
                }
                if opcode == 0xfa {
                    self.state.eflags &= !(1 << 9);
                } else {
                    self.state.eflags |= 1 << 9;
                    self.interrupt_shadow = 2;
                }
                self.state.eip = next;
            }
            0xfc => {
                self.state.eflags &= !(1 << 10); // CLD
                self.state.eip = next;
            }
            0xfd => {
                self.state.eflags |= 1 << 10; // STD
                self.state.eip = next;
            }
            0x9c => {
                // PUSHF/PUSHFD always reports VM=0, including from VM86 mode.
                let flags = (self.state.eflags & !(1 << 17)) | 0x2;
                if operand_override {
                    self.push16_mapped(mapped, flags as u16)?;
                } else {
                    self.push_mapped(mapped, flags)?;
                }
                self.state.eip = next;
            }
            0x9d => {
                let old_cpl = self.current_cpl();
                let current_vm = self.state.eflags & (1 << 17);
                let iopl = ((self.state.eflags >> 12) & 3) as u8;
                if current_vm != 0 && iopl != 3 {
                    return self.raise_guest_fault(
                        GuestFault::GeneralProtection(0),
                        "POPF/POPFD in VM86 requires IOPL=3 (#GP(0))",
                    );
                }
                let value = if operand_override {
                    u32::from(self.pop16_mapped(mapped)?)
                } else {
                    self.pop32_mapped(mapped)?
                };
                let restored = self.restore_iret_flags(value, operand_override, old_cpl);
                self.state.eflags = (restored & !(1 << 17)) | current_vm;
                self.state.eip = next;
            }
            0x9e => {
                // SAHF copies SF, ZF, AF, PF and CF from AH.
                const STATUS_MASK: u32 = FLAG_SF | FLAG_ZF | FLAG_AF | FLAG_PF | FLAG_CF;
                self.state.eflags =
                    (self.state.eflags & !STATUS_MASK) | (self.state.eax >> 8 & 0xd5);
                self.state.eip = next;
            }
            0x9f => {
                // LAHF copies SF, ZF, AF, PF and CF into AH; bit 1 is always set.
                let status = (self.state.eflags as u8 & 0xd5) | 0x02;
                self.state.eax = (self.state.eax & !0xff00) | (u32::from(status) << 8);
                self.state.eip = next;
            }
            0xfe => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let instruction_end = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                match rm.reg_field {
                    0 | 1 => {
                        let value = u32::from(self.read_rm8(mapped, &rm, fs_override)?);
                        let old_cf = self.state.eflags & FLAG_CF;
                        let (result, mut flags) = Self::compute_alu(
                            if rm.reg_field == 0 { 0 } else { 5 },
                            value,
                            1,
                            8,
                            self.state.eflags & FLAG_CF != 0,
                        );
                        flags = (flags & !FLAG_CF) | old_cf;
                        self.write_rm8(mapped, &rm, fs_override, result as u8)?;
                        self.apply_flags(flags);
                        self.state.eip = instruction_end;
                    }
                    _ => return self.raise_guest_fault(
                        GuestFault::InvalidOpcode,
                        "invalid FE group-4 extension (#UD)",
                    ),
                }
            }
            0xff => {

                let rm = self.decode_modrm(mapped, next, address_override)?;
                let instruction_end = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                match rm.reg_field {
                    0 | 1 => {
                        let old_cf = self.state.eflags & FLAG_CF;
                        let carry = self.state.eflags & FLAG_CF != 0;
                        if operand_override {
                            let value = u32::from(self.read_rm16(mapped, &rm, fs_override)?);
                            let (result, mut flags) = Self::compute_alu(
                                if rm.reg_field == 0 { 0 } else { 5 }, value, 1, 16, carry,
                            );
                            flags = (flags & !FLAG_CF) | old_cf;
                            self.write_rm16(mapped, &rm, fs_override, result as u16)?;
                            self.apply_flags(flags);
                        } else {
                            let value = self.read_rm32(mapped, &rm, fs_override)?;
                            let (result, mut flags) = Self::compute_alu(
                                if rm.reg_field == 0 { 0 } else { 5 }, value, 1, 32, carry,
                            );
                            flags = (flags & !FLAG_CF) | old_cf;
                            self.write_rm32(mapped, &rm, fs_override, result)?;
                            self.apply_flags(flags);
                        }
                        self.state.eip = instruction_end;
                    }
                    2 | 4 => {
                        let is_tail_jump = rm.reg_field == 4;
                        let modrm_byte = self.fetch_u8(mapped, next)?;
                        let raw_operand = (modrm_byte == 0x15 || modrm_byte == 0x25) && !rm.is_reg;
                        if raw_operand {
                            let slot_address = rm.offset;
                            let target = self.read_mem(mapped, slot_address, 4)?;
                            let slot_identity = match &dispatch {
                                Some((_, slots, _)) => slots.get(&slot_address).cloned(),
                                None => None,
                            };
                            let is_provider = slot_identity.is_some()
                                || match &dispatch {
                                    Some((registry, _, _)) => registry
                                        .resolve_by_target(super::dispatch::GuestFunctionAddress(
                                            target,
                                        ))
                                        .is_ok(),
                                    None => false,
                                };
                            if is_provider {
                                let Some((registry, _, crt)) = dispatch else {
                                    return Err(format!(
                                        "indirect IAT dispatch at {start:#010x} blocked: no import dispatch context"
                                    ));
                                };
                                self.invoke_provider_boundary(
                                    mapped,
                                    registry,
                                    crt,
                                    slot_identity.as_ref(),
                                    target,
                                    is_tail_jump,
                                    instruction_end,
                                    start,
                                )?;
                            } else {
                                self.validate_code_offset(mapped, self.cs, target)?;
                                let esp_before = self.state.esp;
                                if !is_tail_jump {
                                    self.push_mapped(mapped, instruction_end)?;
                                }
                                self.state.eip = target;
                                self.trace_control_transfer(
                                    if is_tail_jump {
                                        "jmp_mem_ptr"
                                    } else {
                                        "call_mem_ptr"
                                    },
                                    start,
                                    target,
                                    esp_before,
                                    self.state.esp,
                                    Some(target),
                                    if is_tail_jump {
                                        None
                                    } else {
                                        Some(instruction_end)
                                    },
                                );
                            }
                        } else {
                            let target_offset = if operand_override {
                                u32::from(self.read_rm16(mapped, &rm, fs_override)?)
                            } else {
                                self.read_rm32(mapped, &rm, fs_override)?
                            };
                            let target_linear = self.cs_base.checked_add(target_offset)
                                .ok_or("indirect near target linear address overflow")?;
                            let is_provider = match &dispatch {
                                Some((registry, _, _)) => registry
                                    .resolve_by_target(super::dispatch::GuestFunctionAddress(
                                        target_linear,
                                    ))
                                    .is_ok(),
                                None => false,
                            };
                            if is_provider {
                                let Some((registry, _, crt)) = dispatch else {
                                    unreachable!("is_provider required dispatch");
                                };
                                self.invoke_provider_boundary(
                                    mapped,
                                    registry,
                                    crt,
                                    None,
                                    target_linear,
                                    is_tail_jump,
                                    instruction_end,
                                    start,
                                )?;
                            } else {
                                self.validate_code_offset(mapped, self.cs, target_offset)?;
                                let esp_before = self.state.esp;
                                if !is_tail_jump {
                                    if operand_override {
                                        self.push16_mapped(mapped, instruction_end as u16)?;
                                    } else {
                                        self.push_mapped(mapped, instruction_end)?;
                                    }
                                }
                                self.state.eip = target_offset;
                                self.trace_control_transfer(
                                    if operand_override {
                                        if is_tail_jump { "jmp_rm16" } else { "call_rm16" }
                                    } else if is_tail_jump { "jmp_rm" } else { "call_rm" },
                                    start,
                                    target,
                                    esp_before,
                                    self.state.esp,
                                    Some(target),
                                    if is_tail_jump {
                                        None
                                    } else {
                                        Some(instruction_end)
                                    },
                                );
                            }
                        }
                    }
                    3 | 5 => {
                        if rm.is_reg {
                            return self.raise_guest_fault(
                                GuestFault::InvalidOpcode,
                                "far indirect CALL/JMP requires a memory far pointer (#UD)",
                            );
                        }
                        let offset_width = if operand_override { 2u32 } else { 4u32 };
                        let target_offset = if operand_override {
                            u32::from(self.read_rm16(mapped, &rm, fs_override)?)
                        } else {
                            self.read_rm32(mapped, &rm, fs_override)?
                        };
                        let mut selector_operand = rm;
                        selector_operand.offset = if address_override {
                            selector_operand.offset.wrapping_add(offset_width) & 0xffff
                        } else {
                            selector_operand.offset.checked_add(offset_width)
                                .ok_or("far pointer selector address overflow")?
                        };
                        let selector = self.read_rm16(mapped, &selector_operand, fs_override)?;
                        let reason = if rm.reg_field == 3 {
                            TaskSwitchReason::Call
                        } else {
                            TaskSwitchReason::Jump
                        };
                        if self.state.eflags & (1 << 17) != 0 {
                            let target_cache = Self::vm86_segment_cache(selector, true);
                            self.validate_code_offset(mapped, target_cache, target_offset)?;
                            if rm.reg_field == 3 {
                                if operand_override {
                                    self.push16_mapped(mapped, self.cs.selector)?;
                                    self.push16_mapped(mapped, instruction_end as u16)?;
                                } else {
                                    self.push_mapped(mapped, u32::from(self.cs.selector))?;
                                    self.push_mapped(mapped, instruction_end)?;
                                }
                            }
                            self.cs = target_cache;
                            self.cs_base = self.cs.descriptor.base;
                            self.state.eip = target_offset;
                        } else if !self.try_task_switch_selector(mapped, selector, reason, instruction_end)? {
                            let target_cache = self.resolve_code_segment(selector, mapped)?;
                            self.validate_code_offset(mapped, target_cache, target_offset)?;
                            if rm.reg_field == 3 {
                                if operand_override {
                                    self.push16_mapped(mapped, self.cs.selector)?;
                                    self.push16_mapped(mapped, instruction_end as u16)?;
                                } else {
                                    self.push_mapped(mapped, u32::from(self.cs.selector))?;
                                    self.push_mapped(mapped, instruction_end)?;
                                }
                            }
                            self.cs = target_cache;
                            self.cs_base = self.cs.descriptor.base;
                            self.state.eip = target_offset;
                        }
                    }
                    6 => {
                        if operand_override {
                            let value = self.read_rm16(mapped, &rm, fs_override)?;
                            self.push16_mapped(mapped, value)?;
                        } else {
                            let value = self.read_rm32(mapped, &rm, fs_override)?;
                            self.push_mapped(mapped, value)?;
                        }
                        self.state.eip = instruction_end;
                    }
                    _ => return unsupported(start, opcode),
                }
            }

                let (target_offset, selector, end) = if operand_override {
                    let offset = u32::from(self.fetch_u16(mapped, next)?);
                    let selector = self.fetch_u16(mapped, next + 2)?;
                    (offset, selector, next + 4)
                } else {
                    let offset = self.fetch_u32(mapped, next)?;
                    let selector = self.fetch_u16(mapped, next + 4)?;
                    (offset, selector, next + 6)
                };
                let reason = if opcode == 0x9a {
                    TaskSwitchReason::Call
                } else {
                    TaskSwitchReason::Jump
                };
                if self.state.eflags & (1 << 17) != 0 {
                    let target_cache = Self::vm86_segment_cache(selector, true);
                    self.validate_code_offset(mapped, target_cache, target_offset)?;
                    if opcode == 0x9a {
                        if operand_override {
                            self.push16_mapped(mapped, self.cs.selector)?;
                            self.push16_mapped(mapped, end as u16)?;
                        } else {
                            self.push_mapped(mapped, u32::from(self.cs.selector))?;
                            self.push_mapped(mapped, end)?;
                        }
                    }
                    self.cs = target_cache;
                    self.cs_base = self.cs.descriptor.base;
                    self.state.eip = target_offset;
                } else if !self.try_task_switch_selector(mapped, selector, reason, end)? {
                    let target_cache = self.resolve_code_segment(selector, mapped)?;
                    self.validate_code_offset(mapped, target_cache, target_offset)?;
                    if opcode == 0x9a {
                        if operand_override {
                            self.push16_mapped(mapped, self.cs.selector)?;
                            self.push16_mapped(mapped, end as u16)?;
                        } else {
                            self.push_mapped(mapped, u32::from(self.cs.selector))?;
                            self.push_mapped(mapped, end)?;
                        }
                    }
                    self.cs = target_cache;
                    self.cs_base = self.cs.descriptor.base;
                    self.state.eip = target_offset;
                }
            }
            0xcb | 0xca => {
                let (target_offset, selector) = if operand_override {
                    let offset = u32::from(self.pop16_mapped(mapped)?);
                    let selector = self.pop16_mapped(mapped)?;
                    (offset, selector)
                } else {
                    let offset = self.pop32_mapped(mapped)?;
                    let selector = self.pop16_mapped(mapped)?;
                    (offset, selector)
                };
                let target_cache = if self.state.eflags & (1 << 17) != 0 {
                    Self::vm86_segment_cache(selector, true)
                } else {
                    self.resolve_code_segment(selector, mapped)?
                };
                self.validate_code_offset(mapped, target_cache, target_offset)?;
                if opcode == 0xca {
                    let extra = self.fetch_u16(mapped, next)?;
                    self.adjust_esp(i32::from(extra))?;
                }
                self.cs = target_cache;
                self.cs_base = self.cs.descriptor.base;
                self.state.eip = target_offset;
            }
            0x9b => {
                self.state.eip = next;
            }
            0xd8..=0xdf => {
                // x87 instructions raise #NM when CR0.EM or CR0.TS is set.
                // The current bootstrap runtime surfaces architectural faults
                // as errors; do not mutate FPU state or advance EIP on this path.
                if self.cr0 & ((1 << 2) | (1 << 3)) != 0 {
                    self.pending_guest_fault = Some(GuestFault::DeviceNotAvailable);
                    return Err(format!("x87 instruction raised #NM at {start:#010x} (CR0={:#010x})", self.cr0));
                }
                let end = self.exec_fpu(mapped, opcode, next, fs_override, start, address_override)?;
                self.state.eip = end;
            }
            0x80 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let immediate_address = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                let immediate = self.fetch_u8(mapped, immediate_address)?;
                self.alu_rm8(mapped, &rm, fs_override, rm.reg_field, immediate)?;
                self.state.eip = immediate_address.checked_add(1).ok_or("EIP overflow")?;
            }
            0x81 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let immediate_address = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                let op = rm.reg_field;
                if operand_override {
                    let immediate = self.fetch_u16(mapped, immediate_address)?;
                    self.alu_rm16(mapped, &rm, fs_override, op, immediate)?;
                    self.state.eip = immediate_address.checked_add(2).ok_or("EIP overflow")?;
                } else {
                    let immediate = self.fetch_u32(mapped, immediate_address)?;
                    self.alu_rm32(mapped, &rm, fs_override, op, immediate)?;
                    self.state.eip = immediate_address.checked_add(4).ok_or("EIP overflow")?;
                }
            }
            0x83 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let immediate_address = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
                let immediate = self.fetch_u8(mapped, immediate_address)?;
                let op = rm.reg_field;
                if operand_override {
                    let immediate = immediate as i8 as i16 as u16;
                    self.alu_rm16(mapped, &rm, fs_override, op, immediate)?;
                } else {
                    self.alu_rm32(mapped, &rm, fs_override, op, immediate as i8 as i32 as u32)?;
                }
                self.state.eip = immediate_address.checked_add(1).ok_or("EIP overflow")?;
            }
            0x84 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let lhs = u32::from(self.read_rm8(mapped, &rm, fs_override)?);
                let rhs = u32::from(self.read_reg8(rm.reg_field));
                let (_, flags) = Self::compute_alu(4, lhs, rhs, 8, false);
                self.apply_flags(flags);
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x85 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let (lhs, rhs, bits) = if operand_override {
                    (
                        u32::from(self.read_rm16(mapped, &rm, fs_override)?),
                        u32::from(self.read_reg16(rm.reg_field)),
                        16,
                    )
                } else {
                    (
                        self.read_rm32(mapped, &rm, fs_override)?,
                        self.read_reg32(rm.reg_field),
                        32,
                    )
                };
                let (_, flags) = Self::compute_alu(4, lhs, rhs, bits, false);
                self.apply_flags(flags);
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x86 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let register_value = self.read_reg8(rm.reg_field);
                let memory_value = self.read_rm8(mapped, &rm, fs_override)?;
                self.write_rm8(mapped, &rm, fs_override, register_value)?;
                self.write_reg8(rm.reg_field, memory_value);
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x87 => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if operand_override {
                    let register_value = self.read_reg16(rm.reg_field);
                    let memory_value = self.read_rm16(mapped, &rm, fs_override)?;
                    self.write_rm16(mapped, &rm, fs_override, register_value)?;
                    self.write_reg16(rm.reg_field, memory_value);
                } else {
                    let register_value = self.read_reg32(rm.reg_field);
                    let memory_value = self.read_rm32(mapped, &rm, fs_override)?;
                    self.write_rm32(mapped, &rm, fs_override, register_value)?;
                    self.write_reg32(rm.reg_field, memory_value);
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x34 | 0x3c => {
                let immediate = self.fetch_u8(mapped, next)?;
                let op = match opcode {
                    0x04 | 0x14 => {
                        if opcode == 0x04 {
                            0
                        } else {
                            2
                        }
                    }
                    0x0c => 1,
                    0x1c => 3,
                    0x24 => 4,
                    0x2c => 5,
                    0x34 => 6,
                    0x3c => 7,
                    _ => unreachable!(),
                };
                let lhs = self.state.eax & 0xff;
                let carry = self.state.eflags & FLAG_CF != 0;
                let (result, flags) = Self::compute_alu(op, lhs, u32::from(immediate), 8, carry);
                if op != 7 {
                    self.state.eax = (self.state.eax & !0xff) | (result & 0xff);
                }
                self.apply_flags(flags);
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x35 | 0x3d => {
                let bits = if operand_override { 16 } else { 32 };
                let (immediate, end) = if operand_override {
                    (
                        u32::from(self.fetch_u16(mapped, next)?),
                        next.checked_add(2).ok_or("EIP overflow")?,
                    )
                } else {
                    (
                        self.fetch_u32(mapped, next)?,
                        next.checked_add(4).ok_or("EIP overflow")?,
                    )
                };
                let op = match opcode {
                    0x05 | 0x15 => {
                        if opcode == 0x05 {
                            0
                        } else {
                            2
                        }
                    }
                    0x0d => 1,
                    0x1d => 3,
                    0x25 => 4,
                    0x2d => 5,
                    0x35 => 6,
                    0x3d => 7,
                    _ => unreachable!(),
                };
                let lhs = if operand_override {
                    self.state.eax & 0xffff
                } else {
                    self.state.eax
                };
                let carry = self.state.eflags & FLAG_CF != 0;
                let (result, flags) = Self::compute_alu(op, lhs, immediate, bits, carry);
                if op != 7 {
                    if operand_override {
                        self.state.eax = (self.state.eax & 0xffff_0000) | (result & 0xffff);
                    } else {
                        self.state.eax = result;
                    }
                }
                self.apply_flags(flags);
                self.state.eip = end;
            }
            0x00 | 0x02 | 0x08 | 0x0a | 0x10 | 0x12 | 0x18 | 0x1a | 0x20 | 0x22 | 0x28 | 0x2a
            | 0x30 | 0x32 | 0x38 | 0x3a => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let op = match opcode {
                    0x00 | 0x02 => 0,
                    0x08 | 0x0a => 1,
                    0x10 | 0x12 => 2,
                    0x18 | 0x1a => 3,
                    0x20 | 0x22 => 4,
                    0x28 | 0x2a => 5,
                    0x30 | 0x32 => 6,
                    0x38 | 0x3a => 7,
                    _ => unreachable!(),
                };
                if opcode & 2 == 0 {
                    let rhs = self.read_reg8(rm.reg_field);
                    self.alu_rm8(mapped, &rm, fs_override, op, rhs)?;
                } else {
                    let lhs = self.read_reg8(rm.reg_field);
                    let rhs = self.read_rm8(mapped, &rm, fs_override)?;
                    let carry = self.state.eflags & FLAG_CF != 0;
                    let (result, flags) =
                        Self::compute_alu(op, u32::from(lhs), u32::from(rhs), 8, carry);
                    if op != 7 {
                        self.write_reg8(rm.reg_field, result as u8);
                    }
                    self.apply_flags(flags);
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x01 | 0x03 | 0x09 | 0x0b | 0x11 | 0x13 | 0x19 | 0x1b | 0x21 | 0x23 | 0x29 | 0x2b
            | 0x31 | 0x33 | 0x39 | 0x3b => {
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let op = match opcode {
                    0x01 | 0x03 => 0,
                    0x09 | 0x0b => 1,
                    0x11 | 0x13 => 2,
                    0x19 | 0x1b => 3,
                    0x21 | 0x23 => 4,
                    0x29 | 0x2b => 5,
                    0x31 | 0x33 => 6,
                    0x39 | 0x3b => 7,
                    _ => unreachable!(),
                };
                if operand_override {
                    if opcode & 2 == 0 {
                        let rhs = self.read_reg16(rm.reg_field);
                        self.alu_rm16(mapped, &rm, fs_override, op, rhs)?;
                    } else {
                        let lhs = self.read_reg16(rm.reg_field);
                        let rhs = self.read_rm16(mapped, &rm, fs_override)?;
                        let carry = self.state.eflags & FLAG_CF != 0;
                        let (result, flags) =
                            Self::compute_alu(op, u32::from(lhs), u32::from(rhs), 16, carry);
                        if op != 7 {
                            self.write_reg16(rm.reg_field, result as u16);
                        }
                        self.apply_flags(flags);
                    }
                } else if opcode & 2 == 0 {
                    let rhs = self.read_reg32(rm.reg_field);
                    self.alu_rm32(mapped, &rm, fs_override, op, rhs)?;
                } else {
                    let lhs = self.read_reg32(rm.reg_field);
                    let rhs = self.read_rm32(mapped, &rm, fs_override)?;
                    let carry = self.state.eflags & FLAG_CF != 0;
                    let (result, flags) = Self::compute_alu(op, lhs, rhs, 32, carry);
                    if op != 7 {
                        self.write_reg32(rm.reg_field, result);
                    }
                    self.apply_flags(flags);
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0xe8 => {
                let (displacement, return_address) = if operand_override {
                    let displacement = self.fetch_u16(mapped, next)? as i16 as i32;
                    (displacement, next.checked_add(2).ok_or("EIP overflow")?)
                } else {
                    let displacement = self.fetch_u32(mapped, next)? as i32;
                    (displacement, next.checked_add(4).ok_or("EIP overflow")?)
                };
                let target = self.near_target(return_address, displacement, operand_override)?;
                self.validate_code_offset(mapped, self.cs, return_address)?;
                self.validate_code_offset(mapped, self.cs, target)?;
                let esp_before = self.state.esp;
                if operand_override {
                    self.push16_mapped(mapped, return_address as u16)?;
                } else {
                    self.push_mapped(mapped, return_address)?;
                }
                self.state.eip = target;
                self.trace_control_transfer(
                    if operand_override { "call_rel16" } else { "call_rel32" },
                    start, target, esp_before, self.state.esp, Some(target), Some(return_address),
                );
            }
            0xe9 => {
                let (displacement, fallthrough) = if operand_override {
                    (self.fetch_u16(mapped, next)? as i16 as i32, next.checked_add(2).ok_or("EIP overflow")?)
                } else {
                    (self.fetch_u32(mapped, next)? as i32, next.checked_add(4).ok_or("EIP overflow")?)
                };
                let target = self.near_target(fallthrough, displacement, operand_override)?;
                self.validate_code_offset(mapped, self.cs, target)?;
                let esp = self.state.esp;
                self.state.eip = target;
                self.trace_control_transfer(
                    if operand_override { "jmp_rel16" } else { "jmp_rel32" },
                    start, target, esp, esp, Some(target), None,
                );
            }
            0xeb => {
                let displacement = self.fetch_u8(mapped, next)? as i8 as i32;
                let fallthrough = next.checked_add(1).ok_or("EIP overflow")?;
                let target = self.near_target(fallthrough, displacement, operand_override)?;
                self.validate_code_offset(mapped, self.cs, target)?;
                let esp = self.state.esp;
                self.state.eip = target;
                self.trace_control_transfer(
                    "jmp_rel8",
                    start,
                    target,
                    esp,
                    esp,
                    Some(target),
                    None,
                );
            }
            0xc8 => {
                let allocation = self.fetch_u16(mapped, next)?;
                let nesting = self.fetch_u8(mapped, next.checked_add(2).ok_or("EIP overflow")?)? & 0x1f;
                let end = next.checked_add(3).ok_or("EIP overflow")?;
                let width = if operand_override { 2u32 } else { 4u32 };
                let old_frame = if operand_override {
                    u32::from(self.read_reg16(5))
                } else {
                    self.state.ebp
                };
                if operand_override {
                    self.push16_mapped(mapped, old_frame as u16)?;
                } else {
                    self.push_mapped(mapped, old_frame)?;
                }
                // ENTER's frame temporary follows the SS stack-address
                // size, while the saved frame register follows operand size.
                let frame_temp = self.stack_offset_for_esp(self.state.esp);
                if nesting != 0 {
                    let mut chain = old_frame;
                    for _ in 1..nesting {
                        chain = if operand_override {
                            chain.wrapping_sub(width) & 0xffff
                        } else {
                            chain.wrapping_sub(width)
                        };
                        let linear = self.check_stack_access(chain, width as usize, false)?;
                        let value = self.read_mem(mapped, linear, width as usize)?;
                        if operand_override {
                            self.push16_mapped(mapped, value as u16)?;
                        } else {
                            self.push_mapped(mapped, value)?;
                        }
                    }
                    if operand_override {
                        self.push16_mapped(mapped, frame_temp as u16)?;
                    } else {
                        self.push_mapped(mapped, frame_temp)?;
                    }
                }
                if operand_override {
                    self.write_reg16(5, frame_temp as u16);
                    let new_sp = self.adjusted_stack_pointer(self.state.esp, -i64::from(allocation))?;
                    self.state.esp = new_sp;
                } else {
                    self.state.ebp = frame_temp;
                    let new_esp = self.adjusted_stack_pointer(self.state.esp, -i64::from(allocation))?;
                    self.state.esp = new_esp;
                }
                self.state.eip = end;
            }
            0x62 => {
                // BOUND r16/r32, m16&16/m32&32. The bounds pair is one
                // contiguous memory operand; #BR leaves EIP at the opcode.
                let rm = self.decode_modrm(mapped, next, address_override)?;
                if rm.is_reg {
                    self.pending_guest_fault = Some(GuestFault::InvalidOpcode);
                    return Err(format!("BOUND requires a memory operand (#UD) at {start:#010x}"));
                }
                let width = if operand_override { 2usize } else { 4usize };
                let address = self.checked_effective_address(&rm, fs_override, width * 2, false)?;
                let (value, lower, upper) = if operand_override {
                    (
                        self.read_reg16(rm.reg_field) as i16 as i32,
                        self.read_mem(mapped, address, 2)? as u16 as i16 as i32,
                        self.read_mem(mapped, address + 2, 2)? as u16 as i16 as i32,
                    )
                } else {
                    (
                        self.read_reg32(rm.reg_field) as i32 as i64,
                        self.read_mem(mapped, address, 4)? as i32 as i64,
                        self.read_mem(mapped, address + 4, 4)? as i32 as i64,
                    )
                };
                if value < lower || value > upper {
                    self.pending_guest_fault = Some(GuestFault::BoundRange);
                    return Err(format!("BOUND range exceeded; #BR at {start:#010x}"));
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0x63 => {
                // ARPL is valid only in protected mode outside virtual-8086 mode.
                if self.cr0 & 1 == 0 || self.state.eflags & (1 << 17) != 0 {
                    self.pending_guest_fault = Some(GuestFault::InvalidOpcode);
                    return Err(format!("ARPL outside protected non-VM86 mode raised #UD at {start:#010x}"));
                }
                let rm = self.decode_modrm(mapped, next, address_override)?;
                let source_rpl = self.read_reg16(rm.reg_field) & 3;
                let destination = self.read_rm16(mapped, &rm, fs_override)?;
                let destination_rpl = destination & 3;
                if destination_rpl < source_rpl {
                    self.write_rm16(mapped, &rm, fs_override, (destination & !3) | source_rpl)?;
                    self.state.eflags |= FLAG_ZF;
                } else {
                    self.state.eflags &= !FLAG_ZF;
                }
                self.state.eip = next.checked_add(rm.consumed).ok_or("EIP overflow")?;
            }
            0xc9 => {
                if operand_override {
                    self.state.esp = (self.state.esp & 0xffff_0000) | u32::from(self.read_reg16(5));
                    let value = self.pop16_mapped(mapped)?;
                    self.write_reg16(5, value);
                } else {
                    let old_ebp = self.state.ebp;
                    let linear = self.check_stack_access(self.stack_offset_for_esp(old_ebp), 4, false)?;
                    let saved_ebp = self.read_mem(mapped, linear, 4)?;
                    let new_esp = self.adjusted_stack_pointer(old_ebp, 4)?;
                    // LEAVE derives ESP from EBP; the SS access above validates
                    // the actual memory read. Do not restrict architectural ESP
                    // to the bootstrap allocation (ring stacks are independent).
                    self.state.ebp = saved_ebp;
                    self.state.esp = new_esp;
                }
                self.state.eip = next;
            }
            0xc3 => {
                if operand_override {
                    let return_ip = self.pop16_mapped(mapped)?;
                    self.validate_code_offset(mapped, self.cs, u32::from(return_ip))?;
                    let esp_before = self.state.esp.wrapping_sub(2);
                    self.state.eip = u32::from(return_ip);
                    self.trace_control_transfer("ret16", start, u32::from(return_ip), esp_before, self.state.esp, None, Some(u32::from(return_ip)));
                } else {
                let return_address = self.pop32_mapped(mapped)?;
                let esp_before = self.state.esp;
                if return_address == GUEST_CALL_RETURN_SENTINEL {
                                        let result = match dispatch {
                        Some((registry, _slots, crt)) => {
                            self.continue_pending_callbacks(mapped, Some(registry), Some(crt))
                        }
                        None => self.continue_pending_callbacks(mapped, None, None),
                    };
                    result?;
                    self.trace_control_transfer(
                        "ret_pending_call_sentinel",
                        start,
                        self.state.eip,
                        esp_before,
                        self.state.esp,
                        None,
                        Some(return_address),
                    );
                } else {
                    self.fetch_u8(mapped, return_address)?;
                    self.state.eip = return_address;
                    self.trace_control_transfer(
                        "ret",
                        start,
                        return_address,
                        esp_before,
                        self.state.esp,
                        None,
                        Some(return_address),
                    );
                }
                }
            }
            0xc2 => {
                let pop_bytes = self.fetch_u16(mapped, next)?;
                if operand_override {
                    let return_ip = self.pop16_mapped(mapped)?;
                    self.adjust_esp(i32::from(pop_bytes))?;
                    self.validate_code_offset(mapped, self.cs, u32::from(return_ip))?;
                    self.state.eip = u32::from(return_ip);
                } else {
                let esp_before = self.state.esp;
                let return_address = self.pop32_mapped(mapped)?;
                if return_address == GUEST_CALL_RETURN_SENTINEL {
                    self.adjust_esp(i32::from(pop_bytes))?;
                    let result = match dispatch {
                        Some((registry, _slots, crt)) => {
                            self.continue_pending_callbacks(mapped, Some(registry), Some(crt))
                        }
                        None => self.continue_pending_callbacks(mapped, None, None),
                    };
                    result?;
                    self.trace_control_transfer(
                        "ret_pending_call_sentinel",
                        start,
                        self.state.eip,
                        esp_before,
                        self.state.esp,
                        None,
                        Some(return_address),
                    );
                } else {
                    self.fetch_u8(mapped, return_address)?;
                    self.adjust_esp(i32::from(pop_bytes))?;
                    self.state.eip = return_address;
                    self.trace_control_transfer(
                        "ret_imm16",
                        start,
                        return_address,
                        esp_before,
                        self.state.esp,
                        None,
                        Some(return_address),
                    );
                }
                }
            }
            0xe0..=0xe3 => {
                let displacement = self.fetch_u8(mapped, next)? as i8 as i32;
                let fallthrough = next.checked_add(1).ok_or("EIP overflow")?;
                let zf = self.state.eflags & FLAG_ZF != 0;
                let take = if opcode == 0xe3 {
                    if address_override {
                        self.state.ecx & 0xffff == 0
                    } else {
                        self.state.ecx == 0
                    }
                } else {
                    let counter = if address_override {
                        let next_counter = (self.state.ecx as u16).wrapping_sub(1);
                        self.state.ecx = (self.state.ecx & 0xffff_0000) | u32::from(next_counter);
                        u32::from(next_counter)
                    } else {
                        self.state.ecx = self.state.ecx.wrapping_sub(1);
                        self.state.ecx
                    };
                    let nonzero = counter != 0;
                    match opcode {
                        0xe0 => nonzero && !zf,
                        0xe1 => nonzero && zf,
                        0xe2 => nonzero,
                        _ => unreachable!(),
                    }
                };
                let target = if take {
                    self.near_target(fallthrough, displacement, operand_override)?
                } else {
                    fallthrough
                };
                self.validate_code_offset(mapped, self.cs, target)?;
                self.state.eip = target;
            }
            0x70..=0x7f => {
                let displacement = self.fetch_u8(mapped, next)? as i8 as i32;
                let fallthrough = next.checked_add(1).ok_or("EIP overflow")?;
                let target = if self.condition(opcode & 0x0f) {
                    self.near_target(fallthrough, displacement, operand_override)?
                } else {
                    fallthrough
                };
                self.validate_code_offset(mapped, self.cs, target)?;
                self.state.eip = target;
            }
            0x0f => {
                let second = self.fetch_u8(mapped, next)?;
                match second {
                    0xa0 | 0xa8 => {
                        let selector = if second == 0xa0 { self.fs.selector } else { self.gs.selector };
                        if operand_override {
                            self.push16_mapped(mapped, selector)?;
                        } else {
                            self.push_mapped(mapped, u32::from(selector))?;
                        }
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0xa1 | 0xa9 => {
                        let selector = if operand_override {
                            self.pop16_mapped(mapped)?
                        } else {
                            self.pop32_mapped(mapped)? as u16
                        };
                        self.load_segment(if second == 0xa1 { 4 } else { 5 }, selector, mapped)?;
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x90..=0x9f => {
                        // SETcc writes a byte result without modifying flags.
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let value = u8::from(self.condition(second & 0x0f));
                        self.write_rm8(mapped, &rm, fs_override, value)?;
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0xa4 | 0xa5 | 0xac | 0xad => {
                        // SHLD/SHRD use a 5-bit masked count. The result for
                        // counts greater than operand width is architecturally
                        // undefined; this implementation gives a deterministic
                        // concatenated-shift result while retaining CF from the
                        // shifted-out destination bit stream.
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let bits = if operand_override { 16u32 } else { 32u32 };
                        let count_at = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                        let raw_count = if second == 0xa4 || second == 0xac {
                            self.fetch_u8(mapped, count_at)?
                        } else {
                            self.state.ecx as u8
                        };
                        let count = u32::from(raw_count & 0x1f);
                        let end = if second == 0xa4 || second == 0xac {
                            count_at.checked_add(1).ok_or("EIP overflow")?
                        } else {
                            count_at
                        };
                        if count != 0 {
                            let mask = if bits == 16 { 0xffffu64 } else { 0xffff_ffffu64 };
                            let destination = if bits == 16 {
                                u64::from(self.read_rm16(mapped, &rm, fs_override)?)
                            } else {
                                u64::from(self.read_rm32(mapped, &rm, fs_override)?)
                            };
                            let source = if bits == 16 {
                                u64::from(self.read_reg16(rm.reg_field))
                            } else {
                                u64::from(self.read_reg32(rm.reg_field))
                            };
                            let result = if second == 0xa4 || second == 0xa5 {
                                let combined = (destination << bits) | source;
                                (combined << count) >> bits & mask
                            } else {
                                let combined = (source << bits) | destination;
                                (combined >> count) & mask
                            };
                            let carry = if second == 0xa4 || second == 0xa5 {
                                (destination >> (bits - count.min(bits))) & 1
                            } else {
                                (destination >> (count.min(bits) - 1)) & 1
                            };
                            let mut flags = self.state.eflags
                                & !(FLAG_CF | FLAG_OF | FLAG_SF | FLAG_ZF | FLAG_PF);
                            if carry != 0 { flags |= FLAG_CF; }
                            flags |= Self::result_flags(result as u32, bits) & (FLAG_SF | FLAG_ZF | FLAG_PF);
                            if count == 1 {
                                let old_msb = (destination >> (bits - 1)) & 1;
                                let new_msb = (result >> (bits - 1)) & 1;
                                let overflow = if second == 0xa4 || second == 0xa5 {
                                    new_msb ^ carry
                                } else {
                                    old_msb ^ new_msb
                                };
                                if overflow != 0 { flags |= FLAG_OF; }
                            }
                            self.state.eflags = flags;
                            if bits == 16 {
                                self.write_rm16(mapped, &rm, fs_override, result as u16)?;
                            } else {
                                self.write_rm32(mapped, &rm, fs_override, result as u32)?;
                            }
                        }
                        self.state.eip = end;
                    }
                    0x0b => {
                        self.pending_guest_fault = Some(GuestFault::InvalidOpcode);
                        return Err(format!("UD2 raised #UD at {start:#010x}"));
                    }
                    0x00 => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let selector = if rm.is_reg {
                            self.read_reg16(rm.rm_reg)
                        } else {
                            self.read_mem(mapped, self.checked_effective_address(&rm, fs_override, 2, false)?, 2)? as u16
                        };
                        match rm.reg_field {
                            0 => {
                                if rm.is_reg {
                                    self.write_reg16(rm.rm_reg, self.ldtr.selector);
                                } else {
                                    let address = self.checked_effective_address(&rm, fs_override, 2, true)?;
                                    self.write_mem(mapped, address, 2, u32::from(self.ldtr.selector))?;
                                }
                            }
                            1 => {
                                if rm.is_reg {
                                    self.write_reg16(rm.rm_reg, self.tr.selector);
                                } else {
                                    let address = self.checked_effective_address(&rm, fs_override, 2, true)?;
                                    self.write_mem(mapped, address, 2, u32::from(self.tr.selector))?;
                                }
                            },
                            2 => self.load_ldtr(selector, mapped)?,
                            3 => self.load_task_register(selector, mapped)?,
                            4 | 5 => {
                                let accessible = self.read_selector_descriptor(selector, mapped).ok()
                                    .map(|(descriptor, _)| {
                                        let cpl = self.current_cpl();
                                        let rpl = (selector & 3) as u8;
                                        let privilege = cpl.max(rpl);
                                        if !descriptor.present() || !descriptor.is_code_or_data() {
                                            return false;
                                        }
                                        let conforming = descriptor.executable() && descriptor.access & 0x04 != 0;
                                        let privilege_ok = if conforming {
                                            cpl >= descriptor.dpl()
                                        } else {
                                            privilege <= descriptor.dpl()
                                        };
                                        let type_ok = if rm.reg_field == 4 {
                                            !descriptor.executable() || descriptor.readable()
                                        } else {
                                            descriptor.writable()
                                        };
                                        privilege_ok && type_ok
                                    }).unwrap_or(false);
                                if accessible {
                                    self.state.eflags |= FLAG_ZF;
                                } else {
                                    self.state.eflags &= !FLAG_ZF;
                                }
                            }
                            _ => return unsupported(start, opcode),
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0x31 => {
                        self.tsc = self.tsc.wrapping_add(1000);
                        self.state.eax = self.tsc as u32;
                        self.state.edx = (self.tsc >> 32) as u32;
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x21 | 0x23 => {
                        if self.debug_registers[7] & (1 << 13) != 0 {
                            self.debug_registers[7] &= !(1 << 13);
                            self.debug_registers[6] |= 1 << 13; // DR6.BD
                            self.deliver_software_interrupt(mapped, 1, start, false, None)?;
                            return Ok(None);
                        }
                        if self.current_cpl() != 0 {
                            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                            return Err(format!("privileged MOV DR raised #GP at {start:#010x}"));
                        }
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if !rm.is_reg {
                            self.pending_guest_fault = Some(GuestFault::InvalidOpcode);
                            return Err(format!("MOV DR requires register-direct ModRM (#UD) at {start:#010x}"));
                        }
                        let raw_index = rm.reg_field;
                        if matches!(raw_index, 4 | 5) && self.cr4 & (1 << 3) != 0 {
                            self.pending_guest_fault = Some(GuestFault::InvalidOpcode);
                            return Err(format!("MOV DR4/DR5 with CR4.DE set raises #UD at {start:#010x}"));
                        }
                        let index = match raw_index {
                            4 => 6,
                            5 => 7,
                            value => value as usize,
                        };
                        if second == 0x21 {
                            let value = self.debug_registers[index];
                            self.write_reg32(rm.rm_reg, value);
                        } else {
                            let value = self.read_reg32(rm.rm_reg);
                            self.debug_registers[index] = match index {
                                // DR6 reserved bits read as ones; BT/BS/BD/B0-B3 remain writable.
                                6 => value | 0xffff_0ff0,
                                // DR7 bit 10 is fixed to one.
                                7 => value | 0x0000_0400,
                                _ => value,
                            };
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0x1f => {
                        // Multi-byte NOP uses a ModRM/SIB/displacement encoding but has no side effects.
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if rm.reg_field != 0 {
                            return unsupported(start, opcode);
                        }
                        self.state.eip = operand_start
                            .checked_add(rm.consumed)
                            .ok_or("EIP overflow")?;
                    }
                    0x01 => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let address = if matches!(rm.reg_field, 0 | 1 | 2 | 3) && !rm.is_reg {
                            self.checked_effective_address(&rm, fs_override, 6, rm.reg_field <= 1)?
                        } else if rm.reg_field == 6 && !rm.is_reg {
                            self.checked_effective_address(&rm, fs_override, 2, false)?
                        } else {
                            0
                        };
                        match rm.reg_field {
                            0 | 1 if !rm.is_reg => {
                                let table = if rm.reg_field == 0 { self.gdtr } else { self.idtr };
                                self.write_mem(mapped, address, 2, u32::from(table.limit))?;
                                // In a 16-bit operand-size environment the legacy
                                // pseudo-descriptor carries only a 24-bit base.
                                if operand_override {
                                    self.write_mem(mapped, address.wrapping_add(2), 3, table.base & 0x00ff_ffff)?;
                                } else {
                                    self.write_mem(mapped, address.wrapping_add(2), 4, table.base)?;
                                }
                            }
                            2 | 3 => {
                                if self.current_cpl() != 0 {
                                    return Err(format!(
                                        "privileged {} would raise #GP at {start:#010x}",
                                        if rm.reg_field == 2 { "LGDT" } else { "LIDT" }
                                    ));
                                }
                                if rm.is_reg {
                                    return Err(format!(
                                        "{} requires a memory pseudo-descriptor at {start:#010x}",
                                        if rm.reg_field == 2 { "LGDT" } else { "LIDT" }
                                    ));
                                }
                                let limit = self.read_mem(mapped, address, 2)? as u16;
                                let base = if operand_override {
                                    self.read_mem(mapped, address.wrapping_add(2), 3)? & 0x00ff_ffff
                                } else {
                                    self.read_mem(mapped, address.wrapping_add(2), 4)?
                                };
                                let table = DescriptorTableRegister { base, limit };
                                if rm.reg_field == 2 {
                                    self.gdtr = table;
                                } else {
                                    self.idtr = table;
                                }
                            }
                            4 => {
                                let value = self.cr0 as u16;
                                if rm.is_reg {
                                    self.write_reg16(rm.rm_reg, value);
                                } else {
                                    self.write_mem(mapped, address, 2, u32::from(value))?;
                                }
                            }
                            6 => {
                                if self.current_cpl() != 0 {
                                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                                    return Err(format!("privileged LMSW raised #GP at {start:#010x}"));
                                }
                                let source = if rm.is_reg {
                                    u32::from(self.read_reg16(rm.rm_reg))
                                } else {
                                    self.read_mem(mapped, address, 2)?
                                };
                                // LMSW loads CR0[3:0]. Once PE (bit 0) is
                                // set, LMSW cannot clear it; it may still set PE.
                                let old_pe = self.cr0 & 1;
                                self.cr0 = (self.cr0 & !0x0f)
                                    | (source & 0x0f)
                                    | old_pe;
                            }
                            7 => {
                                if self.current_cpl() != 0 {
                                    self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                                    return Err(format!("privileged INVLPG raised #GP at {start:#010x}"));
                                }
                                if rm.is_reg {
                                    return Err(format!("INVLPG requires a memory operand at {start:#010x}"));
                                }
                                // This interpreter has no translation lookaside buffer.
                                // Evaluate the segmented effective address (including
                                // segment-limit checks), then treat invalidation as a
                                // no-op because every guest access is resolved directly.
                                let _linear_address =
                                    self.checked_effective_address(&rm, fs_override, 1, false)?;
                            }
                            _ => return unsupported(start, opcode),
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0xc8..=0xcf => {
                        let register = second - 0xc8;
                        self.write_reg32(register, self.read_reg32(register).swap_bytes());
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x20 | 0x22 => {
                        // MOV r32, CRn / MOV CRn, r32. Only register-direct
                        // ModRM is architecturally valid for control registers.
                        if self.current_cpl() != 0 {
                            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                            return Err(format!("privileged MOV CR raised #GP at {start:#010x}"));
                        }
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if !rm.is_reg {
                            return Err(format!("MOV CR requires register-direct ModRM at {start:#010x}"));
                        }
                        if second == 0x20 {
                            let value = match rm.reg_field {
                                0 => self.cr0,
                                2 => self.cr2,
                                3 => self.cr3,
                                4 => self.cr4,
                                index => return Err(format!("unsupported control register CR{index} at {start:#010x}")),
                            };
                            self.write_reg32(rm.rm_reg, value);
                        } else {
                            let value = self.read_reg32(rm.rm_reg);
                            match rm.reg_field {
                                0 => {
                                    if value & (1 << 31) != 0 && value & 1 == 0 {
                                        self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                                        return Err(format!("MOV CR0 would set PG while PE is clear (#GP) at {start:#010x}"));
                                    }
                                    self.cr0 = value;
                                }
                                2 => self.cr2 = value,
                                3 => {
                                    // CR3 is page-directory aligned. PWT/PCD
                                    // (bits 3-4) are retained; all other low
                                    // twelve bits are reserved in this profile.
                                    self.cr3 = match paging::page_directory_base(value) {
                                        Ok(base) => base,
                                        Err(_) => {
                                            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                                            return Err(format!("reserved CR3 bits set at {start:#010x}"));
                                        }
                                    };
                                }
                                4 => {
                                    // The walker supports ordinary 4 KiB pages with
                                    // PSE set; it faults reserved if a PDE requests a
                                    // 4 MiB page. PAE changes the table format and is
                                    // not implemented by this execution profile.
                                    if value & (1 << 5) != 0 {
                                        self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                                        return Err(format!("unsupported CR4.PAE at {start:#010x}"));
                                    }
                                    // This runtime models CR4.PSE and CR4.DE.
                                    // DE gates DR4/DR5 alias behavior and I/O
                                    // breakpoint RW=10; other CR4 features remain
                                    // unsupported by this execution profile.
                                    let unsupported = value & !((1 << 4) | (1 << 3));
                                    if unsupported != 0 {
                                        self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                                        return Err(format!(
                                            "unsupported CR4 bits {unsupported:#010x} at {start:#010x}"
                                        ));
                                    }
                                    self.cr4 = value;
                                }
                                index => return Err(format!("unsupported control register CR{index} at {start:#010x}")),
                            }
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0x06 => {
                        // CLTS clears CR0.TS. It is privileged and faults outside CPL 0.
                        if self.current_cpl() != 0 {
                            self.pending_guest_fault = Some(GuestFault::GeneralProtection(0));
                            return Err(format!("privileged CLTS raised #GP at {start:#010x}"));
                        }
                        self.cr0 &= !(1 << 3);
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0xb0 | 0xb1 => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if second == 0xb0 {
                            let source = self.read_reg8(rm.reg_field);
                            let destination = self.read_rm8(mapped, &rm, fs_override)?;
                            let (_, flags) = Self::compute_alu(
                                7,
                                u32::from(self.read_reg8(0)),
                                u32::from(destination),
                                8,
                                false,
                            );
                            self.apply_flags(flags);
                            if self.read_reg8(0) == destination {
                                self.write_rm8(mapped, &rm, fs_override, source)?;
                            } else {
                                self.write_reg8(0, destination);
                            }
                        } else if operand_override {
                            let source = self.read_reg16(rm.reg_field);
                            let destination = self.read_rm16(mapped, &rm, fs_override)?;
                            let accumulator = self.read_reg16(0);
                            let (_, flags) = Self::compute_alu(
                                7,
                                u32::from(accumulator),
                                u32::from(destination),
                                16,
                                false,
                            );
                            self.apply_flags(flags);
                            if accumulator == destination {
                                self.write_rm16(mapped, &rm, fs_override, source)?;
                            } else {
                                self.write_reg16(0, destination);
                            }
                        } else {
                            let source = self.read_reg32(rm.reg_field);
                            let destination = self.read_rm32(mapped, &rm, fs_override)?;
                            let accumulator = self.state.eax;
                            let (_, flags) =
                                Self::compute_alu(7, accumulator, destination, 32, false);
                            self.apply_flags(flags);
                            if accumulator == destination {
                                self.write_rm32(mapped, &rm, fs_override, source)?;
                            } else {
                                self.state.eax = destination;
                            }
                        }
                        self.state.eip = operand_start
                            .checked_add(rm.consumed)
                            .ok_or("EIP overflow")?;
                    }
                    0xc1 => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if operand_override {
                            let source = self.read_reg16(rm.reg_field);
                            let destination = self.read_rm16(mapped, &rm, fs_override)?;
                            let (result, flags) = Self::compute_alu(
                                0,
                                u32::from(destination),
                                u32::from(source),
                                16,
                                false,
                            );
                            self.write_rm16(mapped, &rm, fs_override, result as u16)?;
                            self.write_reg16(rm.reg_field, destination);
                            self.apply_flags(flags);
                        } else {
                            let source = self.read_reg32(rm.reg_field);
                            let destination = self.read_rm32(mapped, &rm, fs_override)?;
                            let (result, flags) =
                                Self::compute_alu(0, destination, source, 32, false);
                            self.write_rm32(mapped, &rm, fs_override, result)?;
                            self.write_reg32(rm.reg_field, destination);
                            self.apply_flags(flags);
                        }
                        self.state.eip = operand_start
                            .checked_add(rm.consumed)
                            .ok_or("EIP overflow")?;
                    }
                    0xa2 => {
                        match self.state.eax {
                            0 => {
                                self.state.eax = 1;
                                self.state.ebx = 0x756e_6547;
                                self.state.edx = 0x4965_6e69;
                                self.state.ecx = 0x6c65_746e;
                            }
                            1 => {
                                self.state.eax = 0x0000_0683;
                                self.state.ebx = 0;
                                self.state.ecx = 0;
                                self.state.edx = 0x0383_8111;
                            }
                            0x8000_0000 => {
                                self.state.eax = 0x8000_0000;
                                self.state.ebx = 0;
                                self.state.ecx = 0;
                                self.state.edx = 0;
                            }
                            _ => {
                                self.state.eax = 0;
                                self.state.ebx = 0;
                                self.state.ecx = 0;
                                self.state.edx = 0;
                            }
                        }
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x90..=0x9f => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let value = u8::from(self.condition(second & 0x0f));
                        self.write_rm8(mapped, &rm, fs_override, value)?;
                        self.state.eip = operand_start
                            .checked_add(rm.consumed)
                            .ok_or("EIP overflow")?;
                    }
                    0x02 | 0x03 => {
                        // LAR/LSL: invalid or privilege-inaccessible selectors
                        // clear ZF and leave the destination unchanged.
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let selector = if rm.is_reg {
                            self.read_reg16(rm.rm_reg)
                        } else {
                            self.read_rm16(mapped, &rm, fs_override)?
                        };
                        let resolved = self.read_selector_descriptor(selector, mapped);
                        let value = resolved.ok().and_then(|(descriptor, _)| {
                            let rpl = (selector & 3) as u8;
                            let privilege = self.current_cpl().max(rpl);
                            let allowed_type = if descriptor.is_code_or_data() {
                                true
                            } else {
                                matches!(descriptor.access & 0x0f, 0x01 | 0x02 | 0x03 | 0x09 | 0x0b | 0x0c)
                            };
                            if !allowed_type || !descriptor.present() || privilege > descriptor.dpl() {
                                return None;
                            }
                            Some(if second == 0x02 {
                                (u32::from(descriptor.access) << 8) | (u32::from(descriptor.flags) << 20)
                            } else {
                                descriptor.effective_limit
                            })
                        });
                        if let Some(value) = value {
                            self.state.eflags |= FLAG_ZF;
                            if operand_override {
                                self.write_reg16(rm.reg_field, value as u16);
                            } else {
                                self.write_reg32(rm.reg_field, value);
                            }
                        } else {
                            self.state.eflags &= !FLAG_ZF;
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0xb2 | 0xb4 | 0xb5 => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if rm.is_reg {
                            return Err(format!("LSS/LFS/LGS require a memory far pointer at {start:#010x}"));
                        }
                        let width = if operand_override { 2 } else { 4 };
                        let address = self.checked_effective_address(&rm, fs_override, width + 2, false)?;
                        let offset = self.read_mem(mapped, address, width)?;
                        let selector = self.read_mem(mapped, address.wrapping_add(width as u32), 2)? as u16;
                        let segment_index = match second {
                            0xb2 => 2, // LSS
                            0xb4 => 4, // LFS
                            0xb5 => 5, // LGS
                            _ => unreachable!(),
                        };
                        self.load_segment(segment_index, selector, mapped)?;
                        if operand_override {
                            self.write_reg16(rm.reg_field, offset as u16);
                        } else {
                            self.write_reg32(rm.reg_field, offset);
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0xbc | 0xbd => {
                        // BSF/BSR leave the destination unchanged and set ZF
                        // when the source operand is zero.
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let source = if operand_override {
                            u32::from(self.read_rm16(mapped, &rm, fs_override)?)
                        } else {
                            self.read_rm32(mapped, &rm, fs_override)?
                        };
                        if source == 0 {
                            self.state.eflags |= FLAG_ZF;
                        } else {
                            self.state.eflags &= !FLAG_ZF;
                            let index = if second == 0xbc {
                                source.trailing_zeros()
                            } else {
                                31 - source.leading_zeros()
                            };
                            if operand_override {
                                self.write_reg16(rm.reg_field, index as u16);
                            } else {
                                self.write_reg32(rm.reg_field, index);
                            }
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0xb6 | 0xb7 | 0xbe | 0xbf => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        let source = match second {
                            0xb6 => u32::from(self.read_rm8(mapped, &rm, fs_override)?),
                            0xb7 => u32::from(self.read_rm16(mapped, &rm, fs_override)?),
                            0xbe => (self.read_rm8(mapped, &rm, fs_override)? as i8 as i32) as u32,
                            0xbf => (self.read_rm16(mapped, &rm, fs_override)? as i16 as i32) as u32,
                            _ => unreachable!(),
                        };
                        if operand_override {
                            self.write_reg16(rm.reg_field, source as u16);
                        } else {
                            self.write_reg32(rm.reg_field, source);
                        }
                        self.state.eip = operand_start.checked_add(rm.consumed).ok_or("EIP overflow")?;
                    }
                    0xaf => {
                        let operand_start = next.checked_add(1).ok_or("EIP overflow")?;
                        let rm = self.decode_modrm(mapped, operand_start, address_override)?;
                        if operand_override {
                            let source = self.read_rm16(mapped, &rm, fs_override)? as i16 as i32;
                            let destination = self.read_reg16(rm.reg_field) as i16 as i32;
                            let product = source * destination;
                            let result = product as u16;
                            self.write_reg16(rm.reg_field, result);
                            let overflow = i32::from(result as i16) != product;
                            let mut flags = self.state.eflags & !(FLAG_CF | FLAG_OF | FLAG_AF);
                            if overflow {
                                flags |= FLAG_CF | FLAG_OF;
                            }
                            self.state.eflags = flags;
                        } else {
                            let source = self.read_rm32(mapped, &rm, fs_override)?;
                            let destination = self.read_reg32(rm.reg_field);
                            let product = i64::from(destination as i32) * i64::from(source as i32);
                            let result = product as u32;
                            self.write_reg32(rm.reg_field, result);
                            let overflow = i64::from(result as i32) != product;
                            let mut flags = self.state.eflags & !(FLAG_CF | FLAG_OF | FLAG_AF);
                            if overflow {
                                flags |= FLAG_CF | FLAG_OF;
                            }
                            self.state.eflags = flags;
                        }
                        self.state.eip = operand_start
                            .checked_add(rm.consumed)
                            .ok_or("EIP overflow")?;
                    }
                    0x80..=0x8f => {
                        let displacement_address = next.checked_add(1).ok_or("EIP overflow")?;
                        let (displacement, fallthrough) = if operand_override {
                            (self.fetch_u16(mapped, displacement_address)? as i16 as i32,
                             displacement_address.checked_add(2).ok_or("EIP overflow")?)
                        } else {
                            (self.fetch_u32(mapped, displacement_address)? as i32,
                             displacement_address.checked_add(4).ok_or("EIP overflow")?)
                        };
                        let target = if self.condition(second & 0x0f) {
                            self.near_target(fallthrough, displacement, operand_override)?
                        } else {
                            fallthrough
                        };
                        self.validate_code_offset(mapped, self.cs, target)?;
                        self.state.eip = target;
                    }
                    _ => return unsupported(start, opcode),
                }
            }
            0xfe | 0xff => return unsupported(start, opcode),
            _ => {
                return unsupported(
                    if fs_override { start } else { cursor },
                    if fs_override { 0x64 } else { opcode },
                )
            }
        }
        self.instructions_executed += 1;
        Ok(None)
    }

    pub fn run(
        &mut self,
        mapped: &mut MappedImage,
        max_steps: usize,
    ) -> Result<StopReason, String> {
        for _ in 0..max_steps {
            if let Some(reason) = self.step(mapped)? {
                return Ok(reason);
            }
        }
        Ok(StopReason::StepLimit)
    }

    pub fn run_with_dispatch(
        &mut self,
        mapped: &mut MappedImage,
        max_steps: usize,
        registry: &GuestCallRegistry,
        slots: &BTreeMap<u32, ImportIdentity>,
        crt: &mut CrtState,
    ) -> Result<StopReason, String> {
        self.run_with_dispatch_until(mapped, max_steps, registry, slots, crt, None)
    }

    pub fn run_with_dispatch_until(
        &mut self,
        mapped: &mut MappedImage,
        max_steps: usize,
        registry: &GuestCallRegistry,
        slots: &BTreeMap<u32, ImportIdentity>,
        crt: &mut CrtState,
        stop_at_eip: Option<u32>,
    ) -> Result<StopReason, String> {
        let trace = std::env::var_os("RECOIL_EIP_TRACE").is_some();
        // Retail MFC42 AfxWinMain calls CWinApp::InitApplication (+0x8c),
        // InitInstance (+0x58), then Run (+0x5c). Resolve each target from the
        // live application's vtable and trace its actual entry/return.
        let mfc_trace = std::env::var_os("RECOIL_MFC_TRACE").is_some();
        let manager_trace = std::env::var_os("RECOIL_MANAGER_TRACE").is_some();
        let mut manager_trace_counts: std::collections::BTreeMap<u32, u64> =
            std::collections::BTreeMap::new();
        let mut mfc_app_callback: Option<(u32, u32, u32, &'static str)> = None;
        let mut mfc_app_callback_entered = false;
        let mut trace_counts: std::collections::BTreeMap<u32, u64> =
            std::collections::BTreeMap::new();
        let mut last_screen = self.read_mem(mapped, 0x004f_3d70, 4).unwrap_or(0);
        let mut last_pending = self.read_mem(mapped, 0x004f_3dec, 4).unwrap_or(0);
        let mut last_manager_event = self.read_mem(mapped, 0x004f_3d6c, 4).unwrap_or(0);
        let mut initial_screen_object = 0u32;
        let mut initial_animation_controller_before = 0u32;
        let mut last_com_create_hresult = 0u32;
        for _ in 0..max_steps {
            if stop_at_eip == Some(self.state.eip) {
                return Ok(StopReason::GuestCallReturned);
            }
            let before_eip = self.state.eip;
            if mfc_trace {
                if matches!(before_eip, 0x0044_29dc | 0x0044_2a2c) {
                    let object = self.state.ecx;
                    let eax_vtable = self.state.eax;
                    let object_vtable = self.read_mem(mapped, object, 4)?;
                    let target = self.read_mem(mapped, object_vtable.wrapping_add(0xb8), 4)?;
                    let (iat_slot, iat_target) = if matches!(target, 0x004c_62f0 | 0x004c_9a60) {
                        let slot = self.read_mem(mapped, target.wrapping_add(2), 4)?;
                        (slot, self.read_mem(mapped, slot, 4)?)
                    } else {
                        (0, 0)
                    };
                    let target_kind = if iat_slot != 0 {
                        "MSVCRT!_purecall import thunk"
                    } else {
                        "guest virtual target"
                    };
                    eprintln!(
                        "RECOIL_APP_VCALL call_site={before_eip:#010x} object={object:#010x} eax_vtable={eax_vtable:#010x} object_vtable={object_vtable:#010x} slot=+0xb8 target={target:#010x} iat_slot={iat_slot:#010x} iat_target={iat_target:#010x} kind={target_kind}"
                    );
                }
                match before_eip {
                    0x5f40_8743 => eprintln!(
                        "MFC_AFXWINMAIN_ENTER eip={before_eip:#010x} (retail MFC42 ordinal #1576)"
                    ),
                    0x5f40_8751 => {
                        let app_state = self.state.eax;
                        let app_object = self.read_mem(mapped, app_state.wrapping_add(4), 4)?;
                        eprintln!(
                            "MFC_CURRENT_APP_STATE state={app_state:#010x} app_object={app_object:#010x}"
                        );
                    }
                    0x5f40_876d => {
                        let object = self.state.ecx;
                        let vtable = self.state.eax;
                        let callback = self.read_mem(mapped, vtable.wrapping_add(0x8c), 4)?;
                        let opcode = self.read_mem(mapped, callback, 1).unwrap_or(0) as u8;
                        let modrm = self
                            .read_mem(mapped, callback.wrapping_add(1), 1)
                            .unwrap_or(0) as u8;
                        let thunk_slot = if opcode == 0xff && modrm == 0x25 {
                            self.read_mem(mapped, callback.wrapping_add(2), 4)
                                .unwrap_or(0)
                        } else {
                            0
                        };
                        let resolved_callback = if thunk_slot != 0 {
                            self.read_mem(mapped, thunk_slot, 4).unwrap_or(callback)
                        } else {
                            callback
                        };
                        let callback_image = match resolved_callback {
                            0x0040_0000..=0x007c_8fff => "Recoil.exe",
                            0x5f40_0000..=0x5f4e_cfff => "MFC42.dll",
                            _ => "other",
                        };
                        mfc_app_callback = Some((object, callback, 0x5f40_8773, "InitApplication"));
                        mfc_app_callback_entered = false;
                        eprintln!(
                            "MFC_APP_CALLBACK_DISPATCH name=InitApplication image={callback_image} object={object:#010x} vtable={vtable:#010x} callback={callback:#010x} resolved={resolved_callback:#010x} thunk_slot={thunk_slot:#010x} slot=+0x8c"
                        );
                    }
                    0x5f40_877b => {
                        let object = self.state.ecx;
                        let vtable = self.state.eax;
                        let callback = self.read_mem(mapped, vtable.wrapping_add(0x58), 4)?;
                        let callback_image = match callback {
                            0x0040_0000..=0x007c_8fff => "Recoil.exe",
                            0x5f40_0000..=0x5f4e_cfff => "MFC42.dll",
                            _ => "other",
                        };
                        mfc_app_callback = Some((object, callback, 0x5f40_877e, "InitInstance"));
                        mfc_app_callback_entered = false;
                        eprintln!(
                            "MFC_APP_CALLBACK_DISPATCH name=InitInstance image={callback_image} object={object:#010x} vtable={vtable:#010x} callback={callback:#010x} slot=+0x58"
                        );
                    }
                    0x5f40_8786 => {
                        let object = self.state.ecx;
                        let vtable = self.state.eax;
                        let callback = self.read_mem(mapped, vtable.wrapping_add(0x5c), 4)?;
                        let callback_image = match callback {
                            0x0040_0000..=0x007c_8fff => "Recoil.exe",
                            0x5f40_0000..=0x5f4e_cfff => "MFC42.dll",
                            _ => "other",
                        };
                        mfc_app_callback = Some((object, callback, 0x5f40_8789, "Run"));
                        mfc_app_callback_entered = false;
                        eprintln!(
                            "MFC_APP_CALLBACK_DISPATCH name=Run image={callback_image} object={object:#010x} vtable={vtable:#010x} callback={callback:#010x} slot=+0x5c"
                        );
                    }
                    _ => {}
                }
                if let Some((object, callback, return_eip, phase)) = mfc_app_callback {
                    if !mfc_app_callback_entered && callback != 0 && before_eip == callback {
                        mfc_app_callback_entered = true;
                        let vtable = self.read_mem(mapped, object, 4).unwrap_or(0);
                        // Recoil's MFC vtable often points at a tiny import
                        // thunk (FF 25 [IAT]) rather than the implementation.
                        // Resolve that one-hop thunk for truthful module labels.
                        let opcode = self.read_mem(mapped, callback, 1).unwrap_or(0) as u8;
                        let modrm = self
                            .read_mem(mapped, callback.wrapping_add(1), 1)
                            .unwrap_or(0) as u8;
                        let thunk_slot = if opcode == 0xff && modrm == 0x25 {
                            self.read_mem(mapped, callback.wrapping_add(2), 4)
                                .unwrap_or(0)
                        } else {
                            0
                        };
                        let resolved_callback = if thunk_slot != 0 {
                            self.read_mem(mapped, thunk_slot, 4).unwrap_or(callback)
                        } else {
                            callback
                        };
                        let callback_image = match resolved_callback {
                            0x0040_0000..=0x007c_8fff => "Recoil.exe",
                            0x5f40_0000..=0x5f4e_cfff => "MFC42.dll",
                            _ => "other",
                        };
                        eprintln!(
                            "MFC_APP_CALLBACK_ENTER name={phase} image={callback_image} object={object:#010x} vtable={vtable:#010x} callback={callback:#010x} resolved={resolved_callback:#010x} thunk_slot={thunk_slot:#010x}"
                        );
                    } else if mfc_app_callback_entered && before_eip == return_eip {
                        eprintln!(
                            "MFC_APP_CALLBACK_RETURN name={phase} object={object:#010x} callback={callback:#010x} eax={:#010x}",
                            self.state.eax
                        );
                        mfc_app_callback = None;
                        mfc_app_callback_entered = false;
                    }
                }
            }
            if manager_trace {
                let watched = matches!(
                    before_eip,
                    0x0044_2d3d | 0x0044_2d49 | 0x0044_2d4b | 0x0044_2d53
                        | 0x0044_2d56 | 0x0044_2d72 | 0x0044_2d7c | 0x0044_2d81
                );
                if watched {
                    let count = manager_trace_counts.entry(before_eip).or_default();
                    *count += 1;
                    if *count <= 12 || *count % 50_000 == 0 {
                        let read = |address: u32| self.read_mem(mapped, address, 4).unwrap_or(0);
                        let vtable = read(self.state.esi);
                        let slot64 = read(vtable.wrapping_add(0x64));
                        let import_target = read(0x004c_c64c);
                        eprintln!(
                            "MANAGER_CALLBACK_TRACE eip={before_eip:#010x} occurrence={} eax={:#010x} ecx={:#010x} edx={:#010x} esi={:#010x} ebx={:#010x} stack0={:#010x} stack4={:#010x} import_fn={import_target:#010x} manager_vtable={vtable:#010x} slot64={slot64:#010x} d0={:#010x} event={:#010x} global_56aa28={:#010x}",
                            *count,
                            self.state.eax,
                            self.state.ecx,
                            self.state.edx,
                            self.state.esi,
                            self.state.ebx,
                            read(self.state.esp),
                            read(self.state.esp.wrapping_add(4)),
                            read(self.state.esi.wrapping_add(0xd0)),
                            read(self.state.esi.wrapping_add(0xc4)),
                            read(0x0056_aa28),
                        );
                    }
                }
            }
            if trace {
                let eip = before_eip;
                let rd = |a: u32| self.read_mem(mapped, a, 4).unwrap_or(0);
                let guest_c_string = |address: u32| {
                    let mut bytes = Vec::new();
                    for offset in 0..128u32 {
                        let byte = self
                            .read_mem(mapped, address.wrapping_add(offset), 1)
                            .unwrap_or(0) as u8;
                        if byte == 0 {
                            break;
                        }
                        bytes.push(byte);
                    }
                    String::from_utf8_lossy(&bytes).into_owned()
                };
                let event_object = self.state.ecx;
                let callback_match = if [
                    0x004f_3e48,
                    0x004f_3e70,
                    0x004f_3e78,
                    0x004f_3e80,
                    0x004f_3eb0,
                    0x004f_3ec8,
                ]
                .contains(&event_object)
                {
                    let vtable = rd(event_object);
                    let callback = rd(vtable.wrapping_add(8));
                    (callback != 0 && callback == eip).then_some((event_object, vtable, callback))
                } else {
                    None
                };
                if let Some((object, vtable, callback)) = callback_match {
                    eprintln!("EVENT_CALLBACK_ENTER eip={eip:#010x} object={object:#010x} vtable={vtable:#010x} callback={callback:#010x} manager_event={:#010x} pending={:#010x} screen={:#010x}",
                        rd(0x004f_3d6c), rd(0x004f_3dec), rd(0x004f_3d70));
                }
                let screen_accept_match = if [
                    0x004f_3e48,
                    0x004f_3e70,
                    0x004f_3e78,
                    0x004f_3e80,
                    0x004f_3eb0,
                    0x004f_3ec8,
                ]
                .contains(&event_object)
                {
                    let vtable = rd(event_object);
                    let callback = rd(vtable.wrapping_add(0x0c));
                    (callback != 0 && callback == eip).then_some((event_object, vtable, callback))
                } else {
                    None
                };
                if let Some((object, vtable, callback)) = screen_accept_match {
                    eprintln!(
                        "SCREEN_ACCEPT_CALLBACK_ENTER eip={eip:#010x} object={object:#010x} vtable={vtable:#010x} callback={callback:#010x} pending={:#010x} screen_index={:#010x}",
                        rd(0x004f_3dec),
                        rd(0x004f_3d70)
                    );
                }
                // The global manager's parent constructor initializes an
                // embedded event object at manager +0x220.
                if matches!(
                    eip,
                    0x0043_1270
                        | 0x0043_1290
                        | 0x0043_12b0
                        | 0x0043_12d0
                        | 0x0043_12f0
                        | 0x0043_1310
                ) {
                    let campaign = match eip {
                        0x0043_1270 => 1,
                        0x0043_1290 => 2,
                        0x0043_12b0 => 3,
                        0x0043_12d0 => 4,
                        0x0043_12f0 => 5,
                        _ => 6,
                    };
                    eprintln!(
                        "CAMPAIGN_MENU_COMMAND_ENTER campaign={campaign} handler={eip:#010x} window={:#010x}",
                        self.state.ecx
                    );
                }
                if matches!(
                    eip,
                    0x0043_1282
                        | 0x0043_12a2
                        | 0x0043_12c2
                        | 0x0043_12e2
                        | 0x0043_1302
                        | 0x0043_1322
                ) {
                    let esp = self.state.esp;
                    let object = rd(esp.wrapping_add(16));
                    eprintln!(
                        "CAMPAIGN_MENU_COMMAND_DISPATCH callsite={eip:#010x} manager={:#010x} arg1={:#010x} arg2={:#010x} arg3={:#010x} event_object={object:#010x} event_vtable={:#010x}",
                        self.state.ecx,
                        rd(esp.wrapping_add(4)),
                        rd(esp.wrapping_add(8)),
                        rd(esp.wrapping_add(12)),
                        rd(object)
                    );
                }
                if eip == 0x0044_3160 {
                    let esp = self.state.esp;
                    let stack = (0..8)
                        .map(|index| rd(esp.wrapping_add(index * 4)))
                        .collect::<Vec<_>>();
                    let manager = self.state.ecx;
                    let event_slot = rd(manager.wrapping_add(0xc4));
                    eprintln!(
                        "SCREEN_EVENT_ENQUEUE_ENTER manager={manager:#010x} eax={:#010x} edx={:#010x} esi={:#010x} edi={:#010x} event_slot={event_slot:#010x} event_slot_vtable={:#010x} stack={stack:?} screen_index={:#010x} pending={:#010x}",
                        self.state.eax,
                        self.state.edx,
                        self.state.esi,
                        self.state.edi,
                        rd(event_slot),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0044_2d00 {
                    eprintln!(
                        "SCREEN_EVENT_DISPATCH_ENTRY eax={:#010x} ecx={:#010x} edx={:#010x} ebx={:#010x} esi={:#010x} edi={:#010x} esp={:#010x}",
                        self.state.eax,
                        self.state.ecx,
                        self.state.edx,
                        self.state.ebx,
                        self.state.esi,
                        self.state.edi,
                        self.state.esp
                    );
                }
                if eip == 0x0042_e4d0 {
                    let esp = self.state.esp;
                    let object = rd(esp.wrapping_add(16));
                    eprintln!(
                        "SCREEN_EVENT_REQUEST manager={:#010x} arg1={:#010x} arg2={:#010x} arg3={:#010x} event_object={object:#010x} event_vtable={:#010x} event_callback={:#010x} screen_index={:#010x} pending={:#010x}",
                        self.state.ecx,
                        rd(esp.wrapping_add(4)),
                        rd(esp.wrapping_add(8)),
                        rd(esp.wrapping_add(12)),
                        rd(object),
                        rd(rd(object).wrapping_add(8)),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_e4d8 {
                    let esp = self.state.esp;
                    eprintln!(
                        "SCREEN_EVENT_MANAGER_REFRESH_RETURN manager={:#010x} event_slot={:#010x} screen_index={:#010x} pending={:#010x} arg1={:#010x} arg2={:#010x} arg3={:#010x} arg4={:#010x}",
                        self.state.esi,
                        rd(self.state.esi.wrapping_add(0xc4)),
                        rd(self.state.esi.wrapping_add(0xc8)),
                        rd(self.state.esi.wrapping_add(0x144)),
                        rd(esp.wrapping_add(8)),
                        rd(esp.wrapping_add(12)),
                        rd(esp.wrapping_add(16)),
                        rd(esp.wrapping_add(20))
                    );
                }
                if eip == 0x0042_eaa5 {
                    eprintln!(
                        "INITIAL_SCREEN_ATTRACT_RESOURCE_LOOKUP result={:#010x} child_state={:#010x} resource_object={:#010x}",
                        self.state.eax,
                        self.state.esi,
                        rd(self.state.esi)
                    );
                }
                if eip == 0x0042_eaac {
                    eprintln!(
                        "INITIAL_SCREEN_ANIMATION_INIT_CALL child_state={:#010x} resource_object={:#010x} controller_before={:#010x}",
                        self.state.esi,
                        rd(self.state.esi),
                        rd(self.state.esi.wrapping_add(0x1c))
                    );
                }
                if eip == 0x0042_eab1 {
                    eprintln!(
                        "INITIAL_SCREEN_ANIMATION_INIT_RETURN child_state={:#010x} controller={:#010x} controller_state={:#010x}",
                        self.state.esi,
                        rd(self.state.esi.wrapping_add(0x1c)),
                        rd(rd(self.state.esi.wrapping_add(0x1c)).wrapping_add(4))
                    );
                }
                if eip == 0x0042_eac0 {
                    initial_screen_object = self.state.ecx;
                    initial_animation_controller_before =
                        rd(initial_screen_object.wrapping_add(0x24));
                    eprintln!(
                        "INITIAL_SCREEN_NEXT_STATE object={:#010x} screen_route_flag={:#010x} campaign_screen={:#010x} fallback_screen={:#010x} manager_screen={:#010x} pending={:#010x} animation_controller={initial_animation_controller_before:#010x}",
                        self.state.ecx,
                        rd(0x004f_3df4),
                        0x004f_3e80,
                        0x004f_3e70,
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_eae5 {
                    let controller_after = rd(initial_screen_object.wrapping_add(0x24));
                    eprintln!(
                        "INITIAL_SCREEN_ANIMATION_GATE result={:#010x} route_flag={:#010x} next_campaign_screen={:#010x} fallback_screen={:#010x} object={initial_screen_object:#010x} controller_before={initial_animation_controller_before:#010x} controller_after={controller_after:#010x}",
                        self.state.eax,
                        rd(0x004f_3df4),
                        0x004f_3e80,
                        0x004f_3e70
                    );
                }
                if eip == 0x0042_ec80 {
                    eprintln!(
                        "SECONDARY_SCREEN_ANIMATION_CHECK object={:#010x} timer_state={:#010x}",
                        self.state.ecx,
                        rd(self.state.ecx.wrapping_add(0x28))
                    );
                }
                if eip == 0x0042_ec88 {
                    eprintln!(
                        "SECONDARY_SCREEN_ANIMATION_GATE result={:#010x} next_screen={:#010x} pending={:#010x}",
                        self.state.eax,
                        0x004f_3e70,
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_ee7f {
                    eprintln!(
                        "CAMPAIGN_TO_GAME_ANIMATION_GATE result={:#010x} game_screen={:#010x} campaign_selector={:#010x} pending={:#010x}",
                        self.state.eax,
                        0x004f_3eb0,
                        rd(0x004f_0d9c),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_eada || eip == 0x0042_eaf9 {
                    eprintln!(
                        "INITIAL_SCREEN_NEXT_STATE_RETURN after={eip:#010x} screen_route_flag={:#010x} manager_screen={:#010x} pending={:#010x}",
                        rd(0x004f_3df4),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_eb20 {
                    eprintln!(
                        "SINGLE_PLAYER_SCREEN_ACCEPT_ENTER object={:#010x} campaign_selector={:#010x} campaign_object={:#010x}",
                        self.state.ecx,
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0)
                    );
                }
                if eip == 0x0042_edb0 {
                    eprintln!(
                        "CAMPAIGN_SCREEN_ACCEPT_ENTER object={:#010x} selected_campaign={:#010x} campaign_event_object={:#010x} object_state={:#010x}",
                        self.state.ecx,
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        rd(self.state.ecx.wrapping_add(4))
                    );
                }
                if eip == 0x0042_ee70 {
                    eprintln!(
                        "CAMPAIGN_SCREEN_TRANSITION_CHECK object={:#010x} object_state={:#010x} campaign_selector={:#010x} campaign_object={:#010x} manager_screen={:#010x} pending={:#010x}",
                        self.state.ecx,
                        rd(self.state.ecx.wrapping_add(0x28)),
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_ee8f {
                    let esp = self.state.esp;
                    eprintln!(
                        "GAME_SCREEN_EVENT_ENQUEUE manager={:#010x} event_object={:#010x} event_vtable={:#010x} selector={:#010x} pending_before={:#010x}",
                        self.state.ecx,
                        rd(esp.wrapping_add(4)),
                        rd(rd(esp.wrapping_add(4))),
                        rd(0x004f_0d9c),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0043_1730 {
                    let frame = self.state.ecx;
                    eprintln!(
                        "GRAPHICS_MODE_INIT_ENTER frame={frame:#010x} d3d_driver_record={:#010x} d3d_interface={:#010x} mode_state={:#010x} selected={:#010x} slots=[{:#010x},{:#010x},{:#010x},{:#010x}]",
                        rd(0x0063_2f98),
                        rd(0x0063_33d8),
                        rd(frame.wrapping_add(0x1f0)),
                        rd(frame.wrapping_add(0x1f4)),
                        rd(frame.wrapping_add(0x1fc)),
                        rd(frame.wrapping_add(0x200)),
                        rd(frame.wrapping_add(0x204)),
                        rd(frame.wrapping_add(0x208))
                    );
                }
                if eip == 0x0043_178b {
                    let frame = self.state.esi;
                    eprintln!(
                        "GRAPHICS_MODE_INIT_RETURN frame={frame:#010x} d3d_driver_record={:#010x} d3d_interface={:#010x} mode_state={:#010x} selected={:#010x} slots=[{:#010x},{:#010x},{:#010x},{:#010x}] mode_object={:#010x}",
                        rd(0x0063_2f98),
                        rd(0x0063_33d8),
                        rd(frame.wrapping_add(0x1f0)),
                        rd(frame.wrapping_add(0x1f4)),
                        rd(frame.wrapping_add(0x1fc)),
                        rd(frame.wrapping_add(0x200)),
                        rd(frame.wrapping_add(0x204)),
                        rd(frame.wrapping_add(0x208)),
                        rd(frame.wrapping_add(0x220))
                    );
                }
                if matches!(eip, 0x0043_1790 | 0x0043_17a0 | 0x0043_17b0 | 0x0043_17c0) {
                    let requested = match eip {
                        0x0043_1790 => 0,
                        0x0043_17a0 => 1,
                        0x0043_17b0 => 2,
                        _ => 3,
                    };
                    eprintln!(
                        "GRAPHICS_MODE_COMMAND eip={eip:#010x} requested_index={requested} d3d_driver_record={:#010x} d3d_interface={:#010x}",
                        rd(0x0063_2f98),
                        rd(0x0063_33d8)
                    );
                }
                if eip == 0x0043_04eb {
                    eprintln!(
                        "ZBD_FILES_DEFAULT this={:#010x} mode={:#010x}",
                        self.state.esi,
                        rd(self.state.esi.wrapping_add(0x1d8))
                    );
                }
                if eip == 0x0043_0532 {
                    eprintln!("ZBD_TEXTURES_DEFAULT mode={:#010x}", rd(0x004e_073c));
                }
                if eip == 0x0043_0563 {
                    eprintln!("ZBD_FILES_MODE_GLOBAL mode={:#010x}", rd(0x004f_0da0));
                }
                if eip == 0x0042_eed0 {
                    eprintln!(
                        "GAME_SCREEN_ACCEPT_CALLBACK_ENTER object={:#010x} selector={:#010x} zbd_files_mode={:#010x} zbd_texture_mode={:#010x}",
                        self.state.ecx,
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        rd(0x004e_073c)
                    );
                }
                if eip == 0x0041_7810 {
                    eprintln!(
                        "CAMPAIGN_RESOURCE_INIT_ENTER state={:#010x} selector={:#010x} zbd_files_mode={:#010x} state_mode={:#010x} zbd_texture_mode={:#010x}",
                        self.state.ecx,
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        rd(self.state.ecx.wrapping_add(0xe0)),
                        rd(0x004e_073c)
                    );
                }
                if eip == 0x0041_7883 {
                    let path = guest_c_string(self.state.edx);
                    eprintln!(
                        "CAMPAIGN_INIT_SCRIPT_LOOKUP path={path:?} path_ptr={:#010x} resource_object={:#010x} selector={:#010x}",
                        self.state.edx,
                        self.state.ecx,
                        rd(0x004f_0d9c)
                    );
                }
                if eip == 0x004c_1500 {
                    let path_pointer = rd(self.state.esp.wrapping_add(4));
                    let path = guest_c_string(path_pointer);
                    eprintln!(
                        "CAMPAIGN_INIT_SCRIPT_RESOURCE_OPEN path={path:?} path_ptr={path_pointer:#010x} resource_object={:#010x}",
                        self.state.ecx
                    );
                }
                if eip == 0x004c_1567 {
                    let path = guest_c_string(self.state.ebp);
                    eprintln!(
                        "CAMPAIGN_INIT_SCRIPT_FOPEN_FALLBACK path={path:?} path_ptr={:#010x} mode_ptr={:#010x}",
                        self.state.ebp,
                        0x004d_f81c
                    );
                }
                if eip == 0x0041_79fc {
                    eprintln!(
                        "CAMPAIGN_RESOURCE_INIT_RETURN eax={:#010x} selector={:#010x} zbd_files_mode={:#010x} state_mode={:#010x}",
                        self.state.eax,
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        rd(self.state.esi.wrapping_add(0xe0))
                    );
                }
                if eip == 0x0042_e512 {
                    let manager_event = rd(0x004f_3d6c);
                    eprintln!(
                        "CAMPAIGN_STATE_UPDATED selector={:#010x} zbd_files_mode={:#010x} campaign_screen_object={:#010x} campaign_screen_vtable={:#010x} manager_event={manager_event:#010x} manager_event_vtable={:#010x} manager_screen={:#010x} pending={:#010x}",
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        0x004f_3e80,
                        rd(0x004f_3e80),
                        rd(manager_event),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0043_0740 {
                    eprintln!(
                        "SINGLE_PLAYER_START_COMMAND_ENTER command_id={:#06x} manager={:#010x} manager_event={:#010x} screen_index={:#010x} pending={:#010x}",
                        0x0068,
                        0x004f_3ca8,
                        rd(0x004f_3d6c),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                // Every static write to the retail screen-route flag is
                // observed after the store, so command paths cannot be
                // mistaken for one another when the intro screen advances.
                if matches!(
                    eip,
                    0x0041_a6b8 | 0x0043_074c | 0x0043_0769 | 0x0043_0dfb | 0x0043_1a3f
                ) {
                    eprintln!(
                        "SCREEN_ROUTE_FLAG_WRITE after={eip:#010x} route_flag={:#010x} secondary_flag={:#010x} campaign_selector={:#010x} zbd_files_mode={:#010x} manager_event={:#010x} screen_index={:#010x} pending={:#010x}",
                        rd(0x004f_3df4),
                        rd(0x004f_3ea8),
                        rd(0x004f_0d9c),
                        rd(0x004f_0da0),
                        rd(0x004f_3d6c),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0043_0751 {
                    eprintln!(
                        "SINGLE_PLAYER_START_COMMAND_DISPATCH manager={:#010x} manager_event={:#010x} screen_index={:#010x} pending={:#010x}",
                        self.state.ecx,
                        rd(0x004f_3d6c),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0043_d31d {
                    eprintln!(
                        "WOLAPI_CHAT_INIT_GATE result={:#010x} chat_object={:#010x} chat_vtable={:#010x}",
                        self.state.eax,
                        rd(0x0053_8574),
                        rd(rd(0x0053_8574))
                    );
                }
                if eip == 0x0043_d325 {
                    eprintln!(
                        "WOLAPI_CHAT_INIT_CONTINUE chat_object={:#010x} chat_vtable={:#010x}",
                        rd(0x0053_8574),
                        rd(rd(0x0053_8574))
                    );
                }
                if eip == 0x0043_d626 {
                    eprintln!(
                        "WOLAPI_CHAT_INIT_ABORT_RETURN chat_object={:#010x} chat_vtable={:#010x}",
                        rd(0x0053_8574),
                        rd(rd(0x0053_8574))
                    );
                }
                if eip == 0x0043_d180 {
                    eprintln!(
                        "WOLAPI_CHAT_COM_CREATE_CALL clsid_ptr={:#010x} clsid_first_dword={:#010x} iid_ptr={:#010x} iid_first_dword={:#010x} context={:#010x} output_ptr={:#010x}",
                        rd(self.state.esp),
                        rd(rd(self.state.esp)),
                        rd(self.state.esp.wrapping_add(12)),
                        rd(rd(self.state.esp.wrapping_add(12))),
                        rd(self.state.esp.wrapping_add(8)),
                        rd(self.state.esp.wrapping_add(16))
                    );
                }
                if eip == 0x0043_d186 {
                    last_com_create_hresult = self.state.eax;
                    let object = rd(0x0053_8574);
                    let vtable = rd(object);
                    eprintln!(
                        "WOLAPI_CHAT_COM_CREATE_RETURN hresult={last_com_create_hresult:#010x} object={object:#010x} vtable={vtable:#010x} is_manager_global={} manager_global={:#010x} manager_vtable={:#010x}",
                        object == 0x004f_3ca8,
                        0x004f_3ca8,
                        rd(0x004f_3ca8)
                    );
                }
                if eip == 0x0044_1cea {
                    eprintln!(
                        "WOL_CHAT_LOGIN_DIALOG_RESULT modal_result={:#010x} dialog_resource={:#010x}",
                        self.state.eax,
                        0x9c
                    );
                }
                if eip == 0x0044_1cf3 {
                    eprintln!(
                        "WOL_CHAT_LOGIN_DIALOG_ACCEPTED modal_result={:#010x}",
                        self.state.eax
                    );
                }
                if eip == 0x0044_1e48 {
                    eprintln!(
                        "WOL_CHAT_LOGIN_DIALOG_REJECTED modal_result={:#010x}",
                        self.state.eax
                    );
                }
                if eip == 0x0043_d24f {
                    let object = self.state.edx;
                    let event_sink = self.state.eax;
                    eprintln!(
                        "WOLAPI_CHAT_EVENT_SINK_ADVISE_CALL object={object:#010x} object_vtable={:#010x} event_iid={:#010x} event_sink={event_sink:#010x} event_sink_vtable={:#010x} connection_point_out={:#010x}",
                        rd(object),
                        0x004d_1848,
                        rd(event_sink),
                        0x0053_8570
                    );
                }
                if eip == 0x0043_d255 {
                    eprintln!(
                        "WOLAPI_CHAT_EVENT_SINK_ADVISE_RETURN hresult={:#010x} connection_point={:#010x}",
                        self.state.eax,
                        rd(0x0053_8570)
                    );
                }
                if eip == 0x0043_d25a {
                    eprintln!(
                        "WOLAPI_CHAT_CORE_INIT_RESULT result={:#010x} chat_object={:#010x} connection_point={:#010x}",
                        self.state.eax,
                        rd(0x0053_8574),
                        rd(0x0053_8570)
                    );
                }
                if eip == 0x0043_d193 {
                    eprintln!(
                        "WOLAPI_CHAT_COM_FALLBACK hresult={last_com_create_hresult:#010x} output_object={:#010x}",
                        rd(0x0053_8574)
                    );
                }
                if eip == 0x0043_d21d {
                    let object = rd(0x0053_8574);
                    eprintln!(
                        "WOLAPI_CHAT_COM_SUCCESS hresult={last_com_create_hresult:#010x} object={object:#010x} vtable={:#010x}",
                        rd(object)
                    );
                }
                if eip == 0x0044_0123 {
                    let object = self.state.eax;
                    let vtable = self.state.ecx;
                    eprintln!(
                        "WOLAPI_CHAT_SLOT18_CALL object={object:#010x} vtable={vtable:#010x} target={:#010x} callback={:#010x} flag={:#010x}",
                        rd(vtable.wrapping_add(0x18)),
                        self.state.edx,
                        rd(self.state.esp.wrapping_add(4))
                    );
                }
                if eip == 0x0044_0126 {
                    eprintln!(
                        "WOLAPI_CHAT_SLOT18_RETURN eax={:#010x} object={:#010x}",
                        self.state.eax,
                        rd(0x0053_8574)
                    );
                }
                if eip == 0x0044_01b8 {
                    let object = self.state.eax;
                    let vtable = self.state.ecx;
                    eprintln!(
                        "WOLAPI_CHAT_VCALL object={object:#010x} vtable={vtable:#010x} slot_58_target={:#010x} is_manager_global={} manager_global={:#010x}",
                        rd(vtable.wrapping_add(0x58)),
                        object == 0x004f_3ca8,
                        0x004f_3ca8
                    );
                }
                if eip == 0x0044_01bb {
                    eprintln!(
                        "WOLAPI_CHAT_VCALL_RETURN eax={:#010x} object={:#010x}",
                        self.state.eax,
                        rd(0x0053_8574)
                    );
                }
                if eip == 0x0042_e520 {
                    let manager = self.state.ecx;
                    eprintln!(
                        "DEFAULT_SCREEN_INIT_ENTER manager={manager:#010x} event_slot={:#010x} event_object={:#010x} object_vtable={:#010x} screen_index={:#010x} pending={:#010x}",
                        manager.wrapping_add(0xc4),
                        rd(manager.wrapping_add(0xc4)),
                        rd(manager.wrapping_add(0x1a0)),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0042_e535 {
                    eprintln!(
                        "DEFAULT_SCREEN_INSTANCE_GUARD result={:#010x} manager={:#010x}",
                        self.state.eax, self.state.esi
                    );
                }
                if eip == 0x0042_e5cb {
                    let wndclass = self.state.esp.wrapping_add(0x1c);
                    let class_name = rd(wndclass.wrapping_add(0x24));
                    eprintln!(
                        "DEFAULT_SCREEN_CLASS_REGISTER result={:#010x} manager={:#010x} wndclass={wndclass:#010x} style={:#010x} wndproc={:#010x} instance={:#010x} icon={:#010x} cursor={:#010x} background={:#010x} class_name_ptr={class_name:#010x} class_name_word={:#010x} candidate={:#010x} candidate_vtable={:#010x}",
                        self.state.eax,
                        self.state.esi,
                        rd(wndclass),
                        rd(wndclass.wrapping_add(4)),
                        rd(wndclass.wrapping_add(16)),
                        rd(wndclass.wrapping_add(20)),
                        rd(wndclass.wrapping_add(24)),
                        rd(wndclass.wrapping_add(28)),
                        rd(class_name),
                        self.state.esi.wrapping_add(0x1a0),
                        rd(self.state.esi.wrapping_add(0x1a0))
                    );
                }
                if eip == 0x0042_e5da {
                    eprintln!(
                        "DEFAULT_SCREEN_INIT_READY manager={:#010x} event_slot_before={:#010x} candidate={:#010x} candidate_vtable={:#010x}",
                        self.state.esi,
                        rd(self.state.esi.wrapping_add(0xc4)),
                        self.state.esi.wrapping_add(0x1a0),
                        rd(self.state.esi.wrapping_add(0x1a0))
                    );
                }
                if eip == 0x0042_e602 {
                    eprintln!(
                        "DEFAULT_SCREEN_EVENT_SLOT_STORED manager={:#010x} event_slot={:#010x} candidate={:#010x} candidate_vtable={:#010x}",
                        self.state.esi,
                        rd(self.state.esi.wrapping_add(0xc4)),
                        self.state.esi.wrapping_add(0x1a0),
                        rd(self.state.esi.wrapping_add(0x1a0))
                    );
                }
                if eip == 0x0042_e039 {
                    let manager = self.state.esi;
                    eprintln!(
                        "MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE manager={manager:#010x} object={:#010x} previous_vtable={:#010x} constructor_vtable={:#010x}",
                        manager.wrapping_add(0x220),
                        rd(manager.wrapping_add(0x220)),
                        0x004d_0aa0
                    );
                }
                if eip == 0x0042_e043 {
                    let manager = self.state.esi;
                    eprintln!(
                        "MANAGER_EMBEDDED_EVENT_OBJECT_VTABLE_STORED manager={manager:#010x} object={:#010x} vtable={:#010x}",
                        manager.wrapping_add(0x220),
                        rd(manager.wrapping_add(0x220))
                    );
                }
                // 0x443160 first notifies the current screen through vtable
                // slot +0x14, then invokes the queued event object's +0x8
                // callback. Capture both indirect targets and their returns.
                if eip == 0x0044_32f7 {
                    let screen_object = self.state.ecx;
                    let vtable = self.state.eax;
                    eprintln!(
                        "SCREEN_VTABLE_CALL screen={screen_object:#010x} vtable={vtable:#010x} target={:#010x} pending={:#010x} screen_index={:#010x}",
                        rd(vtable.wrapping_add(0x14)),
                        rd(0x004f_3dec),
                        rd(0x004f_3d70)
                    );
                }
                if eip == 0x0044_32fa {
                    eprintln!(
                        "SCREEN_VTABLE_RETURN eax={:#010x} pending={:#010x} screen_index={:#010x}",
                        self.state.eax,
                        rd(0x004f_3dec),
                        rd(0x004f_3d70)
                    );
                }
                if eip == 0x0044_3300 {
                    let event_object = self.state.ecx;
                    let vtable = self.state.edx;
                    eprintln!(
                        "EVENT_CALLBACK_CALL object={event_object:#010x} vtable={vtable:#010x} target={:#010x} pending={:#010x} screen_index={:#010x}",
                        rd(vtable.wrapping_add(8)),
                        rd(0x004f_3dec),
                        rd(0x004f_3d70)
                    );
                }
                if eip == 0x0044_3303 {
                    eprintln!(
                        "EVENT_CALLBACK_RETURN object={:#010x} vtable={:#010x} eax={:#010x} pending={:#010x} screen_index={:#010x}",
                        self.state.ecx,
                        self.state.edx,
                        self.state.eax,
                        rd(0x004f_3dec),
                        rd(0x004f_3d70)
                    );
                }
                // Type-3 events select a screen only if the payload object's
                // vtable +0x0c method accepts it (returns nonzero).
                if eip == 0x0044_2dc9 {
                    let event_record = self.state.ebx;
                    eprintln!(
                        "SCREEN_DISPATCH_EVENT manager={:#010x} record={event_record:#010x} event_type={:#010x} candidate={:#010x} argument={:#010x} current_index={:#010x} pending={:#010x}",
                        self.state.esi,
                        rd(event_record.wrapping_add(4)),
                        rd(event_record.wrapping_add(8)),
                        rd(event_record.wrapping_add(12)),
                        rd(self.state.esi.wrapping_add(0xc8)),
                        rd(self.state.esi.wrapping_add(0x144))
                    );
                }
                if eip == 0x0044_2e60 {
                    let event_record = self.state.ebx;
                    let object = rd(event_record.wrapping_add(8));
                    let vtable = rd(object);
                    eprintln!(
                        "SCREEN_PUSH_CALLBACK_CALL object={object:#010x} vtable={vtable:#010x} target={:#010x} current_index={:#010x} pending={:#010x}",
                        rd(vtable.wrapping_add(0x0c)),
                        rd(self.state.esi.wrapping_add(0xc8)),
                        rd(self.state.esi.wrapping_add(0x144))
                    );
                }
                if eip == 0x0044_2e63 {
                    eprintln!(
                        "SCREEN_PUSH_CALLBACK_RETURN eax={:#010x} current_index={:#010x} pending={:#010x}",
                        self.state.eax,
                        rd(self.state.esi.wrapping_add(0xc8)),
                        rd(self.state.esi.wrapping_add(0x144))
                    );
                }
                if eip == 0x0044_2e58 {
                    let manager = self.state.esi;
                    let index = rd(manager.wrapping_add(0xc8));
                    let current = rd(manager
                        .wrapping_add(0xd8)
                        .wrapping_add(index.wrapping_mul(4)));
                    let vtable = rd(current);
                    eprintln!(
                        "SCREEN_PUSH_CURRENT_PREPARE_CALL current={current:#010x} vtable={vtable:#010x} target={:#010x} candidate={:#010x} argument={:#010x} index={index:#010x}",
                        rd(vtable.wrapping_add(0x1c)),
                        rd(self.state.ebx.wrapping_add(8)),
                        rd(self.state.ebx.wrapping_add(12))
                    );
                }
                if eip == 0x0044_2e5b {
                    eprintln!(
                        "SCREEN_PUSH_CURRENT_PREPARE_RETURN eax={:#010x} candidate={:#010x} index={:#010x}",
                        self.state.eax,
                        rd(self.state.ebx.wrapping_add(8)),
                        rd(self.state.esi.wrapping_add(0xc8))
                    );
                }
                if eip == 0x0044_2df0 {
                    let current = self.state.edi;
                    let vtable = rd(current);
                    eprintln!(
                        "SCREEN_REPLACE_CURRENT_DEACTIVATE_CALL current={current:#010x} vtable={vtable:#010x} target={:#010x} candidate={:#010x} index={:#010x}",
                        rd(vtable.wrapping_add(0x18)),
                        rd(self.state.ebx.wrapping_add(8)),
                        rd(self.state.esi.wrapping_add(0xc8))
                    );
                }
                if eip == 0x0044_2df3 {
                    eprintln!(
                        "SCREEN_REPLACE_CURRENT_DEACTIVATE_RETURN eax={:#010x} current={:#010x} candidate={:#010x}",
                        self.state.eax,
                        self.state.edi,
                        rd(self.state.ebx.wrapping_add(8))
                    );
                }
                if eip == 0x0044_2e32 {
                    let current = self.state.edi;
                    let vtable = rd(current);
                    eprintln!(
                        "SCREEN_REPLACE_REJECT_RESUME_CALL current={current:#010x} vtable={vtable:#010x} target={:#010x} rejected_candidate={:#010x}",
                        rd(vtable.wrapping_add(0x0c)),
                        rd(self.state.ebx.wrapping_add(8))
                    );
                }
                if eip == 0x0044_2e35 {
                    eprintln!(
                        "SCREEN_REPLACE_REJECT_RESUME_RETURN eax={:#010x} current={:#010x} rejected_candidate={:#010x}",
                        self.state.eax,
                        self.state.edi,
                        rd(self.state.ebx.wrapping_add(8))
                    );
                }
                if eip == 0x0044_2e97 {
                    eprintln!(
                        "SCREEN_POP_BEGIN current_index={:#010x} current_screen={:#010x} pending={:#010x}",
                        rd(self.state.esi.wrapping_add(0xc8)),
                        rd(self.state.esi.wrapping_add(0xd8).wrapping_add(rd(self.state.esi.wrapping_add(0xc8)).wrapping_mul(4))),
                        rd(self.state.esi.wrapping_add(0x144))
                    );
                }
                if eip == 0x0044_2e9f {
                    let current = self.state.edi;
                    let vtable = rd(current);
                    eprintln!(
                        "SCREEN_POP_CURRENT_DEACTIVATE_CALL current={current:#010x} vtable={vtable:#010x} target={:#010x}",
                        rd(vtable.wrapping_add(0x18))
                    );
                }
                if eip == 0x0044_2ea2 {
                    eprintln!(
                        "SCREEN_POP_CURRENT_DEACTIVATE_RETURN eax={:#010x} current={:#010x}",
                        self.state.eax, self.state.edi
                    );
                }
                if eip == 0x0044_2ebe {
                    eprintln!(
                        "SCREEN_POP_INDEX_UPDATED current_index={:#010x} pending={:#010x}",
                        rd(self.state.esi.wrapping_add(0xc8)),
                        rd(self.state.esi.wrapping_add(0x144))
                    );
                }
                if eip == 0x0044_2ed9 {
                    let object = rd(self
                        .state
                        .esi
                        .wrapping_add(0xd8)
                        .wrapping_add(rd(self.state.esi.wrapping_add(0xc8)).wrapping_mul(4)));
                    let vtable = rd(object);
                    eprintln!(
                        "SCREEN_POP_RESUME_CALLBACK object={object:#010x} vtable={vtable:#010x} target={:#010x} argument={:#010x}",
                        rd(vtable.wrapping_add(0x20)),
                        rd(self.state.ebx.wrapping_add(12))
                    );
                }
                if eip == 0x0044_2efc {
                    eprintln!(
                        "SCREEN_EVENT_CONSUMED pending={:#010x} queue_head={:#010x} current_index={:#010x}",
                        rd(self.state.esi.wrapping_add(0x144)),
                        rd(self.state.esi.wrapping_add(0x124)),
                        rd(self.state.esi.wrapping_add(0xc8))
                    );
                }
                if eip == 0x0044_2e1a {
                    let event_record = self.state.ebx;
                    let screen_object = rd(event_record.wrapping_add(8));
                    let vtable = rd(screen_object);
                    eprintln!(
                        "SCREEN_ACCEPT_CALLBACK_CALL event_record={event_record:#010x} object={screen_object:#010x} vtable={vtable:#010x} target={:#010x} screen_index={:#010x} pending={:#010x}",
                        rd(vtable.wrapping_add(0x0c)),
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0044_2e22 {
                    let event_record = self.state.ebx;
                    let screen_object = rd(event_record.wrapping_add(8));
                    let vtable = rd(screen_object);
                    eprintln!(
                        "SCREEN_ACCEPT_CALLBACK_RETURN object={screen_object:#010x} vtable={vtable:#010x} target={:#010x} eax={:#010x} screen_index={:#010x} pending={:#010x}",
                        rd(vtable.wrapping_add(0x0c)),
                        self.state.eax,
                        rd(0x004f_3d70),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0044_2e85 {
                    let event_record = self.state.ebx;
                    let screen_object = rd(event_record.wrapping_add(8));
                    let manager = self.state.esi;
                    eprintln!(
                        "SCREEN_SELECTION_ACCEPTED event_type={:#010x} callback_result={:#010x} candidate_index={:#010x} object={screen_object:#010x} pending={:#010x}",
                        rd(event_record.wrapping_add(4)),
                        self.state.eax,
                        rd(manager.wrapping_add(0xc8)),
                        rd(0x004f_3dec)
                    );
                }
                if eip == 0x0044_2e95 {
                    eprintln!(
                        "SCREEN_SELECTION_STORED index={:#010x} object={:#010x} pending={:#010x}",
                        self.state.eax,
                        self.state.ecx,
                        rd(0x004f_3dec)
                    );
                }
                if matches!(
                    eip,
                    0x409080
                        | 0x40913b
                        | 0x409160
                        | 0x409180
                        | 0x4091a5
                        | 0x42dfa0
                        | 0x42e039
                        | 0x42e043
                        | 0x42e220
                        | 0x42e520
                        | 0x42e530
                        | 0x42e535
                        | 0x42e5cb
                        | 0x43d180
                        | 0x43d186
                        | 0x43d193
                        | 0x43d21d
                        | 0x43d24f
                        | 0x43d255
                        | 0x43d25a
                        | 0x43d31d
                        | 0x43d325
                        | 0x43d626
                        | 0x441cea
                        | 0x441cf3
                        | 0x441e48
                        | 0x440123
                        | 0x440126
                        | 0x4401b8
                        | 0x4401bb
                        | 0x42e5da
                        | 0x42e602
                        | 0x42e4ad
                        | 0x42e4d0
                        | 0x42eaa5
                        | 0x42eaac
                        | 0x42eab1
                        | 0x42eac0
                        | 0x42eada
                        | 0x42eadd
                        | 0x42eae5
                        | 0x42eaf9
                        | 0x42eb20
                        | 0x42ec80
                        | 0x42ec88
                        | 0x42edb0
                        | 0x42ee70
                        | 0x42ee7f
                        | 0x42ee8f
                        | 0x42eed0
                        | 0x42f006
                        | 0x42f019
                        | 0x417810
                        | 0x4179fc
                        | 0x417a00
                        | 0x42e490
                        | 0x42e4d8
                        | 0x42e4e2
                        | 0x42e4e8
                        | 0x42e4fe
                        | 0x42e512
                        | 0x42e520
                        | 0x42e5da
                        | 0x430250
                        | 0x430277
                        | 0x4302a0
                        | 0x430740
                        | 0x430751
                        | 0x431270
                        | 0x431282
                        | 0x431290
                        | 0x4312a2
                        | 0x4312b0
                        | 0x4312c2
                        | 0x4312d0
                        | 0x4312e2
                        | 0x4312f0
                        | 0x431302
                        | 0x431310
                        | 0x431322
                        | 0x430e77
                        | 0x430e83
                        | 0x431730
                        | 0x43178b
                        | 0x431790
                        | 0x4317a0
                        | 0x4317b0
                        | 0x4317c0
                        | 0x4304eb
                        | 0x430532
                        | 0x430563
                        | 0x43074c
                        | 0x430769
                        | 0x430dfb
                        | 0x431a3f
                        | 0x41a6b8
                        | 0x4303d1
                        | 0x4303ef
                        | 0x43045b
                        | 0x430466
                        | 0x430478
                        | 0x43052b
                        | 0x430551
                        | 0x43055d
                        | 0x4308c0
                        | 0x430d80
                        | 0x430da2
                        | 0x430dde
                        | 0x430ee3
                        | 0x431730
                        | 0x4429d0
                        | 0x4429dc
                        | 0x4429e2
                        | 0x4429e7
                        | 0x442a10
                        | 0x442a30
                        | 0x442a50
                        | 0x442c00
                        | 0x442c10
                        | 0x442c3f
                        | 0x442c4a
                        | 0x442ce8
                        | 0x442d00
                        | 0x442d3d
                        | 0x442d72
                        | 0x442d7c
                        | 0x442d83
                        | 0x442d91
                        | 0x442d9b
                        | 0x442da6
                        | 0x442dc9
                        | 0x442ddd
                        | 0x442de8
                        | 0x442df0
                        | 0x442df3
                        | 0x442e1a
                        | 0x442e1f
                        | 0x442e22
                        | 0x442e32
                        | 0x442e35
                        | 0x442e58
                        | 0x442e5b
                        | 0x442e60
                        | 0x442e63
                        | 0x442e85
                        | 0x442e8e
                        | 0x442e95
                        | 0x442e97
                        | 0x442e9f
                        | 0x442ea2
                        | 0x442ebe
                        | 0x442ec6
                        | 0x442ed9
                        | 0x442ef6
                        | 0x442efc
                        | 0x442eb1
                        | 0x442edc
                        | 0x415740
                        | 0x419010
                        | 0x419035
                        | 0x419740
                        | 0x4198d0
                        | 0x419800
                        | 0x419830
                        | 0x42ee70
                        | 0x42ee8f
                        | 0x4332fa
                        | 0x4334d5
                        | 0x434504
                        | 0x43451a
                        | 0x435c32
                        | 0x435c59
                        | 0x442fbc
                        | 0x442fea
                        | 0x443140
                        | 0x443160
                        | 0x4432e8
                        | 0x4432f7
                        | 0x4432fa
                        | 0x443300
                        | 0x443303
                        | 0x4434b0
                        | 0x4437d0
                        | 0x4437dc
                        | 0x443900
                        | 0x443ae0
                        | 0x443b50
                        | 0x417883
                        | 0x4c1500
                        | 0x4c1567
                        | 0x489d00
                        | 0x489d32
                        | 0x489d3f
                        | 0x489e10
                        | 0x48ae70
                        | 0x48b730
                ) {
                    let count = trace_counts.entry(eip).or_insert(0);
                    *count += 1;
                    if *count <= 12 {
                        let ecx = self.state.ecx;
                        let esi = self.state.esi;
                        let eax = self.state.eax;
                        let edx = self.state.edx;
                        let edi = self.state.edi;
                        let ebp = self.state.ebp;
                        let esp = self.state.esp;
                        let rd = |a: u32| self.read_mem(mapped, a, 4).unwrap_or(0);
                        let a1 = rd(esp.wrapping_add(4));
                        let a2 = rd(esp.wrapping_add(8));
                        let a3 = rd(esp.wrapping_add(12));
                        let c4 = rd(ecx.wrapping_add(0xc4));
                        let si_vt = rd(esi);
                        let c8 = rd(esi.wrapping_add(0xc8));
                        let d0 = rd(esi.wrapping_add(0xd0));
                        let d4 = rd(esi.wrapping_add(0xd4));
                        let d8 = rd(esi.wrapping_add(0xd8));
                        let e118 = rd(esi.wrapping_add(0x118));
                        let e120 = rd(esi.wrapping_add(0x120));
                        let e124 = rd(esi.wrapping_add(0x124));
                        let e128 = rd(esi.wrapping_add(0x128));
                        let e12c = rd(esi.wrapping_add(0x12c));
                        let e140 = rd(esi.wrapping_add(0x140));
                        let e144 = rd(esi.wrapping_add(0x144));
                        let e14c = rd(esi.wrapping_add(0x14c));
                        let dplay_flag = rd(0x0056_aa28);
                        let dplay_object = rd(0x0056_aaf0);
                        let screen_event_gate = rd(0x004f_3d7c);
                        let screen_event_object = rd(0x004f_3e78);
                        let event_obj_48 = rd(0x004f_3e48);
                        let event_obj_70 = rd(0x004f_3e70);
                        let event_obj_78 = rd(0x004f_3e78);
                        let event_obj_80 = rd(0x004f_3e80);
                        let event_obj_b0 = rd(0x004f_3eb0);
                        let event_obj_c8 = rd(0x004f_3ec8);
                        let manager_c4 = rd(0x004f_3d6c);
                        let manager_c8 = rd(0x004f_3d70);
                        let manager_d0 = rd(0x004f_3d78);
                        let manager_d4 = rd(0x004f_3d7c);
                        let manager_e144 = rd(0x004f_3dec);
                        let c4_vtable = rd(c4);
                        let c4_callback = rd(c4_vtable.wrapping_add(8));
                        let c8_vtable = rd(event_obj_c8);
                        let c8_callback = rd(c8_vtable.wrapping_add(8));
                        let edx_vtable = rd(edx);
                        let edx_callback = rd(edx_vtable.wrapping_add(8));
                        let a1_vtable = rd(a1);
                        let a1_callback = rd(a1_vtable.wrapping_add(8));
                        let a2_vtable = rd(a2);
                        let a2_callback = rd(a2_vtable.wrapping_add(8));
                        eprintln!(
                            "TRACE {eip:#010x} #{count} ecx={ecx:#010x} eax={eax:#010x} edx={edx:#010x} esi={esi:#010x} edi={edi:#010x} ebp={ebp:#010x} esp={esp:#010x} a1={a1:#010x} a2={a2:#010x} a3={a3:#010x} vt_esi={si_vt:#010x} [ecx+c4]={c4:#010x} c8={c8:#010x} d0={d0:#010x} d4={d4:#010x} d8_0={d8:#010x} e118={e118:#010x} e120={e120:#010x} e124={e124:#010x} e128={e128:#010x} e12c={e12c:#010x} e140={e140:#010x} e144={e144:#010x} e14c={e14c:#010x} manager_c4={manager_c4:#010x} manager_c8={manager_c8:#010x} manager_d0={manager_d0:#010x} manager_d4={manager_d4:#010x} manager_e144={manager_e144:#010x} c4_vtable={c4_vtable:#010x} c4_callback={c4_callback:#010x} eventc8={event_obj_c8:#010x} c8_vtable={c8_vtable:#010x} c8_callback={c8_callback:#010x} edx_vtable={edx_vtable:#010x} edx_callback={edx_callback:#010x} a1_vtable={a1_vtable:#010x} a1_callback={a1_callback:#010x} a2_vtable={a2_vtable:#010x} a2_callback={a2_callback:#010x} dplay_flag={dplay_flag:#010x} dplay_object={dplay_object:#010x} screen_event_gate={screen_event_gate:#010x} screen_event_object={screen_event_object:#010x} event48={event_obj_48:#010x} event70={event_obj_70:#010x} event78={event_obj_78:#010x} event80={event_obj_80:#010x} eventb0={event_obj_b0:#010x} eventc8={event_obj_c8:#010x}"
                        );
                    }
                }
            }
            let result = match self.step_inner(mapped, Some((registry, slots, crt))) {
                Ok(result) => result,
                Err(error) if error.contains("GetMessageA blocked on an empty message queue") => {
                    if trace {
                        eprintln!(
                            "MESSAGE_QUEUE_IDLE eip={before_eip:#010x} instructions={} pending_messages={}",
                            self.instructions_executed,
                            crt.message_queue.len()
                        );
                    }
                    return Ok(StopReason::MessageQueueEmpty);
                }
                Err(error)
                    if error.contains(
                        "WaitMessage cannot block: no asynchronous event source in the headless runtime",
                    ) =>
                {
                    if trace {
                        let screen_index = self.read_mem(mapped, 0x004f_3d70, 4).unwrap_or(u32::MAX);
                        let pending_events = self.read_mem(mapped, 0x004f_3dec, 4).unwrap_or(u32::MAX);
                        let manager_event = self.read_mem(mapped, 0x004f_3d6c, 4).unwrap_or(0);
                        let current_screen = if screen_index < 64 {
                            self.read_mem(mapped, 0x004f_3d80 + screen_index * 4, 4).unwrap_or(0)
                        } else {
                            0
                        };
                        let route_flag = self.read_mem(mapped, 0x004f_3df4, 4).unwrap_or(0);
                        let init_flag = self.read_mem(mapped, 0x004f_3ed0, 4).unwrap_or(0);
                        let selected_context = self.read_mem(mapped, 0x0056_b2a8, 4).unwrap_or(0);
                        eprintln!(
                            "WAIT_MESSAGE_IDLE eip={before_eip:#010x} instructions={} pending_messages={} timers={} windows={} menu_windows={} screen_index={screen_index:#010x} current_screen={current_screen:#010x} pending_events={pending_events:#010x} manager_event={manager_event:#010x} route_flag={route_flag:#010x} init_flag={init_flag:#010x} selected_context={selected_context:#010x}",
                            self.instructions_executed,
                            crt.message_queue.len(),
                            crt.timers.len(),
                            crt.window_proc.len(),
                            crt.window_menu.len(),
                        );
                    }
                    return Ok(StopReason::WaitMessageIdle);
                }
                Err(error) => return Err(error),
            };
            if trace {
                let screen = self.read_mem(mapped, 0x004f_3d70, 4).unwrap_or(0);
                let pending = self.read_mem(mapped, 0x004f_3dec, 4).unwrap_or(0);
                let manager_event = self.read_mem(mapped, 0x004f_3d6c, 4).unwrap_or(0);
                if screen != last_screen
                    || pending != last_pending
                    || manager_event != last_manager_event
                {
                    eprintln!("SCREEN_MANAGER_STATE after={before_eip:#010x} next_eip={:#010x} screen={last_screen:#010x}->{screen:#010x} pending={last_pending:#010x}->{pending:#010x} manager_event={last_manager_event:#010x}->{manager_event:#010x}",
                        self.state.eip);
                    last_screen = screen;
                    last_pending = pending;
                    last_manager_event = manager_event;
                }
            }
            if let Some(reason) = result {
                return Ok(reason);
            }
        }
        if stop_at_eip == Some(self.state.eip) {
            return Ok(StopReason::GuestCallReturned);
        }
        if trace {
            eprintln!("TRACE_COUNTS {trace_counts:?}");
        }
        Ok(StopReason::StepLimit)
    }

    fn call_guest_stdcall(
        &mut self,
        mapped: &mut MappedImage,
        target: u32,
        arguments: &[u32],
        max_steps: usize,
        registry: &GuestCallRegistry,
        slots: &BTreeMap<u32, ImportIdentity>,
        crt: &mut CrtState,
    ) -> Result<u32, String> {
        let original_state = self.state;
        let original_stack_words_len = self.stack_words.len();
        let return_address = self.state.eip;
        self.validate_executable_va(mapped, target).map_err(|error| {
            format!("guest DLL entrypoint {target:#010x} is not executable: {error}")
        })?;
        mapped
            .read_executable_va(return_address, 1)
            .map_err(|error| {
                format!(
                    "guest DLL return boundary {return_address:#010x} is not executable: {error}"
                )
            })?;
        let original_esp = self.state.esp;
        for argument in arguments.iter().rev() {
            self.push_mapped(mapped, *argument)?;
        }
        self.push_mapped(mapped, return_address)?;
        self.state.eip = target;
        let stop = self.run_with_dispatch_until(
            mapped,
            max_steps,
            registry,
            slots,
            crt,
            Some(return_address),
        )?;
        if stop != StopReason::GuestCallReturned {
            return Err(format!(
                "guest DLL entrypoint {target:#010x} did not return normally: {stop:?} at {:#010x}",
                self.state.eip
            ));
        }
        if self.state.esp != original_esp {
            return Err(format!(
                "guest DLL entrypoint {target:#010x} violated stdcall stack cleanup: ESP {:#010x}, expected {original_esp:#010x}",
                self.state.esp
            ));
        }
        if !self.pending_callbacks.is_empty() {
            return Err(format!(
                "guest DLL entrypoint {target:#010x} returned with {} pending guest callback frame(s)",
                self.pending_callbacks.len()
            ));
        }
        let result = self.state.eax;
        self.state = original_state;
        self.stack_words.truncate(original_stack_words_len);
        Ok(result)
    }

    pub fn read_guest_u32(&self, address: u32) -> Result<u32, String> {
        self.memory.read_u32(address)
    }
}

/// Run pinned, one-instruction CPU-state reference vectors from a pipe-delimited file.
pub fn run_differential_vectors(path: &str) -> Result<(usize, usize), String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read differential vectors {path}: {error}"))?;
    run_differential_vectors_text(&text)
}

fn parse_reference_word(value: &str, field: &str) -> Result<u32, String> {
    let value = value.trim().strip_prefix("0x").unwrap_or(value.trim());
    u32::from_str_radix(value, 16)
        .map_err(|error| format!("invalid {field} reference value {value:?}: {error}"))
}

fn decode_reference_bytes(value: &str, id: &str) -> Result<Vec<u8>, String> {
    let value = value.trim();
    if value.is_empty() || !value.is_ascii() || value.len() % 2 != 0 {
        return Err(format!(
            "vector {id}: instruction hex must be non-empty, ASCII, and have an even length"
        ));
    }
    (0..value.len())
        .step_by(2)
        .map(|offset| {
            u8::from_str_radix(&value[offset..offset + 2], 16)
                .map_err(|error| format!("vector {id}: invalid instruction hex: {error}"))
        })
        .collect()
}

fn run_differential_vectors_text(text: &str) -> Result<(usize, usize), String> {
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut saw_version = false;
    let mut seen_ids = BTreeMap::new();
    for (line_index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !saw_version {
            if line != "recoil-diff-v1" {
                return Err("differential vector file must start with recoil-diff-v1".into());
            }
            saw_version = true;
            continue;
        }
        let fields: Vec<&str> = line.split('|').collect();
        if fields.len() != 26 {
            return Err(format!(
                "differential vector line {} has {} fields; expected 26",
                line_index + 1,
                fields.len()
            ));
        }
        let id = fields[0].trim();
        if id.is_empty() {
            return Err(format!("differential vector line {} has an empty id", line_index + 1));
        }
        if seen_ids.insert(id.to_owned(), line_index + 1).is_some() {
            return Err(format!("differential vector line {} repeats vector id {id:?}", line_index + 1));
        }
        let code = decode_reference_bytes(fields[1], id)?;
        if code.len() > 0x1000 {
            return Err(format!("vector {id}: instruction payload exceeds synthetic text page"));
        }
        let mut initial = [0u32; 8];
        let mut expected = [0u32; 8];
        for index in 0..8 {
            initial[index] = parse_reference_word(fields[index + 2], "initial register/flags")?;
            expected[index] = parse_reference_word(fields[index + 10], "expected register/flags")?;
        }
        let eip_delta = u32::from_str_radix(fields[18].trim(), 10)
            .map_err(|error| format!("vector {id}: invalid EIP delta: {error}"))?;
        let esp_delta = fields[19].trim().parse::<i32>()
            .map_err(|error| format!("vector {id}: invalid ESP delta: {error}"))?;
        let memory = if fields[20].trim() == "-" {
            if fields[21].trim() != "-" || fields[22].trim() != "-" {
                return Err(format!("vector {id}: memory before/after values require a memory address"));
            }
            None
        } else {
            Some((
                parse_reference_word(fields[20], "memory address")?,
                parse_reference_word(fields[21], "initial memory")?,
                parse_reference_word(fields[22], "expected memory")?,
            ))
        };
        let initial_cpl = fields[25].trim().parse::<u8>()
            .map_err(|error| format!("vector {id}: invalid initial CPL: {error}"))?;
        if initial_cpl > 3 {
            return Err(format!("vector {id}: CPL must be in 0..=3"));
        }
        let expected_fault = if fields[23].trim() == "-" {
            if fields[24].trim() != "-" {
                return Err(format!("vector {id}: fault error code requires a fault vector"));
            }
            None
        } else {
            let vector = fields[23].trim().parse::<u8>()
                .map_err(|error| format!("vector {id}: invalid fault vector: {error}"))?;
            if vector > 31 {
                return Err(format!("vector {id}: expected architectural exception vector 0..=31"));
            }
            let error_code = if fields[24].trim() == "-" {
                None
            } else {
                Some(parse_reference_word(fields[24], "fault error code")?)
            };
            Some((vector, error_code))
        };
        let base = 0x0040_0000u32;
        let entry_rva = 0x1000u32;
        let stack_top = 0x7fff_f000u32;
        let mut bytes = vec![0; 0x2000];
        bytes[entry_rva as usize..entry_rva as usize + code.len()].copy_from_slice(&code);
        let mut mapped = MappedImage {
            preferred_base: base,
            entry_rva,
            entrypoint_va: base + entry_rva,
            headers_size: 0x400,
            bytes,
            sections: vec![MappedSection {
                name: ".text".into(),
                rva: entry_rva,
                mapped_size: 0x1000,
                readable: true,
                writable: false,
                executable: true,
            }],
            modules: Vec::new(),
        };
        let mut cpu = Cpu::new(&mapped, stack_top)?;
        let privilege_bits = u16::from(initial_cpl);
        cpu.cs.selector = (cpu.cs.selector & !3) | privilege_bits;
        cpu.cs.descriptor.access = (cpu.cs.descriptor.access & !0x60) | (initial_cpl << 5);
        for segment in [&mut cpu.ds, &mut cpu.es, &mut cpu.ss, &mut cpu.fs, &mut cpu.gs] {
            segment.selector = (segment.selector & !3) | privilege_bits;
            segment.descriptor.access = (segment.descriptor.access & !0x60) | (initial_cpl << 5);
        }
        if let Some((address, before, _)) = memory {
            let region_base = address & !0x0fff;
            let region_size = if (address & 0x0fff) > 0x0ffc { 0x2000 } else { 0x1000 };
            cpu.memory.map_stack_region(region_base, region_size)?;
            cpu.memory.write_u32(address, before)?;
        }
        cpu.state.eax = initial[0];
        cpu.state.ebx = initial[1];
        cpu.state.ecx = initial[2];
        cpu.state.edx = initial[3];
        cpu.state.esi = initial[4];
        cpu.state.edi = initial[5];
        cpu.state.ebp = initial[6];
        cpu.state.eflags = initial[7] | 0x2;
        let result = cpu.step_inner_unchecked(&mut mapped, None);
        let expected_esp = stack_top.wrapping_add(esp_delta as u32);
        let expected_eip = base + entry_rva + eip_delta;
        let fault_matches = match expected_fault {
            None => result.as_ref().map_or(false, |stop| stop.is_none())
                && cpu.pending_guest_fault.is_none(),
            Some((vector, error_code)) => {
                result.is_err()
                    && cpu.pending_guest_fault.map(|fault| (fault.vector(), fault.error_code()))
                        == Some((vector, error_code))
            }
        };
        let matches = fault_matches
            && cpu.state.eax == expected[0]
            && cpu.state.ebx == expected[1]
            && cpu.state.ecx == expected[2]
            && cpu.state.edx == expected[3]
            && cpu.state.esi == expected[4]
            && cpu.state.edi == expected[5]
            && cpu.state.ebp == expected[6]
            && cpu.state.eflags == (expected[7] | 0x2)
            && cpu.state.esp == expected_esp
            && cpu.state.eip == expected_eip
            && memory.map_or(true, |(address, _, after)| cpu.memory.read_u32(address).ok() == Some(after));
        if matches {
            passed += 1;
        } else {
            failed += 1;
            eprintln!(
                "FAIL {id}: result={result:?}, EAX={:#010x} EBX={:#010x} ECX={:#010x} EDX={:#010x} ESI={:#010x} EDI={:#010x} EBP={:#010x} ESP={:#010x} EIP={:#010x} EFLAGS={:#010x}",
                cpu.state.eax, cpu.state.ebx, cpu.state.ecx, cpu.state.edx,
                cpu.state.esi, cpu.state.edi, cpu.state.ebp, cpu.state.esp,
                cpu.state.eip, cpu.state.eflags
            );
        }
    }
    if !saw_version || passed + failed == 0 {
        return Err("differential vector file is empty or missing its version header/vectors".into());
    }
    Ok((passed, failed))
}

#[cfg(test)]
mod differential_tests {
    use super::run_differential_vectors_text;

    #[test]
    fn reference_runner_rejects_non_ascii_instruction_hex_without_panicking() {
        let vectors = "recoil-diff-v1\nnon-ascii|é0|0|0|0|0|0|0|0|2|0|0|0|0|0|0|0|2|0|0|-|-|-|-|-|0\n";
        assert!(run_differential_vectors_text(vectors).unwrap_err().contains("ASCII"));
    }

    #[test]
    fn reference_runner_rejects_duplicate_vector_ids() {
        let vectors = include_str!("../tests/reference_vectors.tsv");
        let first = vectors.lines().find(|line| line.starts_with("mov-eax-imm32|")).unwrap();
        let duplicated = format!("{vectors}\n{first}\n");
        assert!(run_differential_vectors_text(&duplicated).unwrap_err().contains("repeats vector id"));
    }

    #[test]
    fn pinned_reference_vectors_match_guest_cpu() {
        let vectors = include_str!("../tests/reference_vectors.tsv");
        assert_eq!(run_differential_vectors_text(vectors).unwrap(), (13, 0));
    }
}

fn import_identity(module: &str, symbol: &super::Symbol) -> ImportIdentity {
    let symbol = match symbol {
        super::Symbol::Name(name) => super::compat::ImportSymbol::Name(name.clone()),
        super::Symbol::Ordinal(ordinal) => super::compat::ImportSymbol::Ordinal(*ordinal),
    };
    ImportIdentity::new(module, symbol)
}

fn native_module_order_from_dependencies(
    names: &[String],
    dependencies: &[Vec<usize>],
) -> Result<Vec<usize>, String> {
    if names.len() != dependencies.len() {
        return Err("native module dependency table length mismatch".into());
    }
    if names.len() > 256 {
        return Err(format!(
            "native module count {} exceeds safety limit 256",
            names.len()
        ));
    }

    fn visit(
        index: usize,
        names: &[String],
        dependencies: &[Vec<usize>],
        states: &mut [u8],
        stack: &mut Vec<usize>,
        order: &mut Vec<usize>,
    ) -> Result<(), String> {
        match states[index] {
            2 => return Ok(()),
            1 => {
                let cycle_start = stack.iter().position(|item| *item == index).unwrap_or(0);
                let mut cycle: Vec<&str> = stack[cycle_start..]
                    .iter()
                    .map(|item| names[*item].as_str())
                    .collect();
                cycle.push(names[index].as_str());
                return Err(format!(
                    "native module dependency cycle: {}",
                    cycle.join(" -> ")
                ));
            }
            _ => {}
        }

        states[index] = 1;
        stack.push(index);
        for &dependency in &dependencies[index] {
            if dependency >= names.len() {
                return Err(format!(
                    "native module {} has out-of-range dependency index {dependency}",
                    names[index]
                ));
            }
            visit(dependency, names, dependencies, states, stack, order)?;
        }
        stack.pop();
        states[index] = 2;
        order.push(index);
        Ok(())
    }

    let mut states = vec![0; names.len()];
    let mut stack = Vec::new();
    let mut order = Vec::with_capacity(names.len());
    for index in 0..names.len() {
        visit(
            index,
            names,
            dependencies,
            &mut states,
            &mut stack,
            &mut order,
        )?;
    }
    Ok(order)
}

fn native_module_load_order(
    native_modules: &[(String, String)],
) -> Result<Vec<(String, String)>, String> {
    if native_modules.len() > 256 {
        return Err(format!(
            "native module count {} exceeds safety limit 256",
            native_modules.len()
        ));
    }

    let names: Vec<String> = native_modules
        .iter()
        .map(|(name, _)| import_identity(name, &super::Symbol::Name(String::new())).module)
        .collect();
    let mut name_indices = BTreeMap::new();
    for (index, name) in names.iter().enumerate() {
        if name_indices.insert(name.clone(), index).is_some() {
            return Err(format!("duplicate native module configuration: {name}"));
        }
    }

    let mut dependencies = vec![Vec::new(); native_modules.len()];
    for (index, (name, path)) in native_modules.iter().enumerate() {
        let bytes =
            fs::read(path).map_err(|error| format!("cannot read native module {path}: {error}"))?;
        let pe = Pe::parse(&bytes)
            .map_err(|error| format!("cannot inspect dependencies of {name}: {error}"))?;
        for import in pe.imports()? {
            let dependency =
                import_identity(&import.name, &super::Symbol::Name(String::new())).module;
            if dependency == names[index] {
                continue;
            }
            if let Some(&dependency_index) = name_indices.get(&dependency) {
                if !dependencies[index].contains(&dependency_index) {
                    dependencies[index].push(dependency_index);
                }
            }
        }
    }

    let order = native_module_order_from_dependencies(&names, &dependencies)?;
    Ok(order
        .into_iter()
        .map(|index| native_modules[index].clone())
        .collect())
}

fn symbol_name(symbol: &super::Symbol) -> String {
    match symbol {
        super::Symbol::Name(name) => name.clone(),
        super::Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
    }
}

fn parse_native_export_forwarder(forwarder: &str) -> Result<(String, super::Symbol), String> {
    let (target_module, target_symbol) = forwarder
        .rsplit_once('.')
        .ok_or_else(|| format!("malformed export forwarder {forwarder}"))?;
    if target_module.is_empty() || target_symbol.is_empty() {
        return Err(format!("malformed export forwarder {forwarder}"));
    }
    let symbol = if let Some(ordinal) = target_symbol.strip_prefix('#') {
        super::Symbol::Ordinal(
            ordinal
                .parse::<u16>()
                .map_err(|_| format!("invalid ordinal in export forwarder {forwarder}"))?,
        )
    } else {
        super::Symbol::Name(target_symbol.to_owned())
    };
    Ok((target_module.to_owned(), symbol))
}

fn resolve_native_export_va(
    pe: &Pe<'_>,
    module_name: &str,
    module_base: u32,
    symbol: &super::Symbol,
    loaded_module_bytes: &BTreeMap<String, Vec<u8>>,
    loaded_module_bases: &BTreeMap<String, u32>,
    visited: &mut std::collections::BTreeSet<(String, String)>,
    depth: usize,
) -> Result<u32, String> {
    if depth >= 16 {
        return Err(format!(
            "native export forwarder depth exceeded while resolving {module_name}"
        ));
    }
    let symbol_key = match symbol {
        super::Symbol::Name(name) => name.clone(),
        super::Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
    };
    let visit_key = (module_name.to_ascii_lowercase(), symbol_key.clone());
    if !visited.insert(visit_key.clone()) {
        return Err(format!(
            "native export forwarder cycle at {module_name}!{symbol_key}"
        ));
    }
    let entry = match symbol {
        super::Symbol::Ordinal(ordinal) => pe
            .export_entry(*ordinal)
            .map_err(|error| format!("cannot resolve {module_name}!#{ordinal}: {error}"))?,
        super::Symbol::Name(name) => pe
            .export_named_entry(name)
            .map_err(|error| format!("cannot resolve {module_name}!{name}: {error}"))?,
    };
    let result = match entry.resolution {
        super::ExportResolution::Forwarder(forwarder) => {
            let (target_module, target) = parse_native_export_forwarder(&forwarder)
                .map_err(|error| format!("{module_name}!{symbol_key}: {error}"))?;
            let target_name =
                import_identity(&target_module, &super::Symbol::Name(String::new())).module;
            let target_bytes = loaded_module_bytes.get(&target_name).ok_or_else(|| {
                format!(
                    "forwarder {module_name}!{symbol_key} targets unloaded module {target_name}"
                )
            })?;
            let target_base = *loaded_module_bases.get(&target_name).ok_or_else(|| {
                format!("forwarder target {target_name} has no mapped guest base")
            })?;
            let target_pe = Pe::parse(target_bytes)?;
            resolve_native_export_va(
                &target_pe,
                &target_name,
                target_base,
                &target,
                loaded_module_bytes,
                loaded_module_bases,
                visited,
                depth + 1,
            )?
        }
        _ => module_base
            .checked_add(entry.rva)
            .ok_or("native export VA overflow")?,
    };
    visited.remove(&visit_key);
    Ok(result)
}

fn register_native_export(
    providers: &mut GuestCallRegistry,
    identity: ImportIdentity,
    address: u32,
    image: &MappedImage,
) -> Result<(), String> {
    if let Some(existing) = providers.target_address(&identity) {
        if existing == address {
            return Ok(());
        }
        return Err(format!(
            "native export {identity:?} already bound to {existing:#010x}, not {address:#010x}"
        ));
    }

    if image.read_executable_va(address, 1).is_ok() {
        providers.register_native_guest(identity, super::dispatch::GuestFunctionAddress(address))
    } else {
        image.read_va(address, 1).map_err(|error| {
            format!(
                "native export {identity:?} at {address:#010x} is neither executable nor readable: {error}"
            )
        })?;
        providers.register_data(identity, address)
    }
}

fn load_native_module(
    configured_name: &str,
    path: &str,
    primary_pe: &Pe<'_>,
    mapped: &mut MappedImage,
    providers: &mut GuestCallRegistry,
    slot_map: &mut BTreeMap<u32, ImportIdentity>,
    module_exports: &mut BTreeMap<u32, BTreeMap<String, u32>>,
    loaded_module_bytes: &mut BTreeMap<String, Vec<u8>>,
    loaded_module_bases: &mut BTreeMap<String, u32>,
    process_attach_reserved: u32,
) -> Result<(String, u32, usize, u32, u32), String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read native module {path}: {error}"))?;
    let module_pe = Pe::parse(&bytes)?;
    let mut module_mapped = MappedImage::from_pe(&module_pe)?;
    // Keep the preferred base when available; otherwise rebase colliding modules.
    let preferred = module_mapped.preferred_base;
    let mut candidate = 0x6000_0000u32
        .checked_add((loaded_module_bases.len() as u32).saturating_mul(0x0100_0000))
        .ok_or("native module base allocation overflow")?;
    let overlaps = |base: u32, size: usize| {
        let end = u64::from(base) + size as u64;
        let primary_end = u64::from(mapped.preferred_base) + mapped.bytes.len() as u64;
        (u64::from(base) < primary_end && u64::from(mapped.preferred_base) < end)
            || mapped.modules.iter().any(|module| {
                let module_end = u64::from(module.preferred_base) + module.bytes.len() as u64;
                u64::from(base) < module_end && u64::from(module.preferred_base) < end
            })
    };
    if overlaps(preferred, module_mapped.bytes.len()) {
        while overlaps(candidate, module_mapped.bytes.len()) {
            candidate = candidate
                .checked_add(0x0100_0000)
                .ok_or("native module address space exhausted")?;
        }
        let (reloc_rva, reloc_size) = module_pe.directories.get(5).copied().unwrap_or((0, 0));
        module_mapped
            .relocate_to(candidate, reloc_rva, reloc_size)
            .map_err(|error| format!("cannot rebase native module {configured_name}: {error}"))?;
    }
    let module_name = import_identity(configured_name, &super::Symbol::Name(String::new())).module;
    let module_imports = module_pe.imports()?;
    let mut module_symbol_count = 0usize;

    // Resolve imports from native modules that were mapped earlier. The
    // dependency sorter guarantees those images are available before this
    // module is bound, so their exports can be registered by exact name or
    // ordinal instead of leaving a permanent synthetic trap in the IAT.
    for dll in &module_imports {
        let dependency_name =
            import_identity(&dll.name, &super::Symbol::Name(String::new())).module;
        let (Some(dependency_bytes), Some(&dependency_base)) = (
            loaded_module_bytes.get(&dependency_name),
            loaded_module_bases.get(&dependency_name),
        ) else {
            continue;
        };
        let dependency_pe = Pe::parse(dependency_bytes)?;
        for symbol in &dll.symbols {
            let rva = resolve_native_export_va(
                &dependency_pe,
                &dependency_name,
                dependency_base,
                symbol,
                loaded_module_bytes,
                loaded_module_bases,
                &mut std::collections::BTreeSet::new(),
                0,
            )?;
            let address = rva;
            register_native_export(
                providers,
                import_identity(&dll.name, symbol),
                address,
                mapped,
            )?;
        }
    }

    for dll in &module_imports {
        for symbol in &dll.symbols {
            module_symbol_count += 1;
            providers.ensure_unimplemented_trap(import_identity(&dll.name, symbol))?;
        }
    }
    let bound = super::iat::bind_registered(&module_pe, &mut module_mapped, providers)?;
    for slot in &bound {
        if slot_map
            .insert(slot.slot_va, slot.identity.clone())
            .is_some()
        {
            return Err(format!(
                "duplicate IAT slot mapping at {:#010x}",
                slot.slot_va
            ));
        }
    }

    let base = module_mapped.preferred_base;
    // Register exactly the exports imported by the primary executable. The
    // export address is the module's actual guest VA, never a host pointer.
    for dll in primary_pe.imports()? {
        let normalized = import_identity(&dll.name, &super::Symbol::Name(String::new())).module;
        if normalized != module_name {
            continue;
        }
        for symbol in &dll.symbols {
            let rva = resolve_native_export_va(
                &module_pe,
                &module_name,
                base,
                symbol,
                loaded_module_bytes,
                loaded_module_bases,
                &mut std::collections::BTreeSet::new(),
                0,
            )?;
            let address = rva;
            let export_image = if module_mapped.read_va(address, 1).is_ok() {
                &module_mapped
            } else {
                &*mapped
            };
            register_native_export(
                providers,
                import_identity(&dll.name, symbol),
                address,
                export_image,
            )?;
        }
    }
    let base = module_mapped.preferred_base;
    // GetProcAddress must see forwarded exports too, not only direct RVAs.
    // Include the module being loaded in a temporary resolver view so self
    // forwarders are diagnosed as cycles rather than as missing modules.
    let mut resolver_bytes = loaded_module_bytes.clone();
    resolver_bytes.insert(module_name.clone(), bytes.clone());
    let mut resolver_bases = loaded_module_bases.clone();
    resolver_bases.insert(module_name.clone(), base);
    let mut exports = BTreeMap::new();
    for (name, entry) in module_pe.export_named_entries()? {
        let symbol = super::Symbol::Name(name.clone());
        match resolve_native_export_va(
            &module_pe,
            &module_name,
            base,
            &symbol,
            &resolver_bytes,
            &resolver_bases,
            &mut std::collections::BTreeSet::new(),
            0,
        ) {
            Ok(address) => {
                exports.insert(name, address);
            }
            Err(error) if matches!(&entry.resolution, super::ExportResolution::Forwarder(_)) => {
                // An unrequested forwarder may target an OS/API-set DLL that
                // is intentionally not mapped as guest code. Keep loading the
                // source DLL; GetProcAddress returns NULL for that unavailable
                // forwarded export, while static imports still fail closed.
                eprintln!(
                    "UNRESOLVED_GETPROC_FORWARDER {module_name}!{}: {error}",
                    symbol_name(&symbol)
                );
            }
            Err(error) => return Err(error),
        }
    }
    for (ordinal, entry) in module_pe.export_all_ordinal_entries()? {
        let symbol = super::Symbol::Ordinal(ordinal);
        match resolve_native_export_va(
            &module_pe,
            &module_name,
            base,
            &symbol,
            &resolver_bytes,
            &resolver_bases,
            &mut std::collections::BTreeSet::new(),
            0,
        ) {
            Ok(address) => {
                exports.insert(Pe::export_ordinal_key(ordinal), address);
            }
            Err(error) if matches!(&entry.resolution, super::ExportResolution::Forwarder(_)) => {
                eprintln!("UNRESOLVED_GETPROC_FORWARDER {module_name}!#{ordinal}: {error}");
            }
            Err(error) => return Err(error),
        }
    }
    module_exports.insert(base, exports);
    let entrypoint = module_mapped.entrypoint_va;
    mapped.add_module(module_mapped)?;
    loaded_module_bytes.insert(module_name.clone(), bytes);
    loaded_module_bases.insert(module_name.clone(), base);
    Ok((
        module_name,
        base,
        module_symbol_count,
        entrypoint,
        process_attach_reserved,
    ))
}

pub fn probe_file(
    path: &str,
    max_steps: usize,
    native_modules: &[(String, String)],
    guest_module_path: Option<&str>,
) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let pe = Pe::parse(&bytes)?;
    let mut mapped = MappedImage::from_pe(&pe)?;
    let mut providers = GuestCallRegistry::new();
    let has_native_module = |wanted: &str| {
        native_modules.iter().any(|(name, _)| {
            import_identity(name, &super::Symbol::Name(String::new())).module == wanted
        })
    };
    if !has_native_module("msvcrt.dll") {
        super::dispatch::register_bootstrap_crt(&mut providers)?;
    }
    super::dispatch::register_bootstrap_kernel32(&mut providers)?;
    super::dispatch::register_bootstrap_gdi32(&mut providers)?;
    super::dispatch::register_bootstrap_user32(&mut providers)?;
    if !has_native_module("msvcp50.dll") {
        super::dispatch::register_bootstrap_msvcp50(&mut providers)?;
    }
    super::dispatch::register_bootstrap_ddraw(&mut providers)?;
    super::dispatch::register_bootstrap_advapi32(&mut providers)?;
    super::dispatch::register_bootstrap_ole32(&mut providers)?;
    super::dispatch::register_bootstrap_dsound(&mut providers)?;
    if !has_native_module("winmm.dll") {
        super::dispatch::register_bootstrap_winmm(&mut providers)?;
    }
    if !has_native_module("avifil32.dll") {
        super::dispatch::register_bootstrap_avifil32(&mut providers)?;
    }
    if !has_native_module("msvfw32.dll") {
        super::dispatch::register_bootstrap_msvfw32(&mut providers)?;
    }
    // Prefer an explicitly supplied native MFC42 image when present; otherwise
    // provide the narrow, evidence-backed AfxGetModuleState bootstrap export.
    if !has_native_module("mfc42.dll") {
        super::dispatch::register_bootstrap_mfc42(&mut providers)?;
    }
    let all_slots = super::iat::all_import_slots(&pe, &mapped)?;
    let mut slot_map: BTreeMap<u32, ImportIdentity> = all_slots
        .iter()
        .map(|slot| (slot.slot_va, slot.identity.clone()))
        .collect();
    let mut loaded_native = Vec::new();
    let mut module_exports = BTreeMap::new();
    let mut loaded_module_bytes = BTreeMap::new();
    let mut loaded_module_bases = BTreeMap::new();
    let main_module_base = mapped.preferred_base;
    // A native module must be mapped and have its exports registered before
    // dependent modules bind their import tables. Derive the dependency order
    // from each PE import directory rather than relying on CLI argument order.
    let ordered_native_modules = native_module_load_order(native_modules)?;
    for (name, module_path) in &ordered_native_modules {
        loaded_native.push(load_native_module(
            name,
            module_path,
            &pe,
            &mut mapped,
            &mut providers,
            &mut slot_map,
            &mut module_exports,
            &mut loaded_module_bytes,
            &mut loaded_module_bases,
            main_module_base,
        )?);
    }
    if let Some(directory) = Path::new(path).parent() {
        let messages = directory.join("messages.dll");
        if messages.is_file()
            && !native_modules
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("messages.dll"))
        {
            let messages_path = messages.to_string_lossy().into_owned();
            loaded_native.push(load_native_module(
                "MESSAGES.DLL",
                &messages_path,
                &pe,
                &mut mapped,
                &mut providers,
                &mut slot_map,
                &mut module_exports,
                &mut loaded_module_bytes,
                &mut loaded_module_bases,
                0,
            )?);
        }
    }
    let bound_slots = super::iat::bind_registered(&pe, &mut mapped, &providers)?;
    let mut crt = CrtState::default();
    crt.module_exports = module_exports;
    crt.asset_root = Path::new(path).parent().map(|value| value.to_path_buf());
    if let Some(name) = Path::new(path).file_name().and_then(|value| value.to_str()) {
        crt.modules
            .insert(name.to_ascii_lowercase(), mapped.preferred_base);
    }
    crt.modules
        .insert("recoil.exe".into(), mapped.preferred_base);
    crt.main_module_base = mapped.preferred_base;
    let default_guest_file_name = Path::new(path)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("Recoil.exe");
    let guest_module_path = guest_module_path
        .map(str::to_owned)
        .unwrap_or_else(|| format!("C:\\Recoil\\{default_guest_file_name}"));
    crt.module_file_names
        .insert(mapped.preferred_base, guest_module_path.clone());
    for (name, base, _, _, _) in &loaded_native {
        crt.modules.insert(name.to_ascii_lowercase(), *base);
        crt.module_file_names.insert(
            *base,
            format!("C:\\Windows\\System32\\{}", name.to_ascii_uppercase()),
        );
        if let Some(stem) = name.strip_suffix(".dll") {
            crt.modules.insert(stem.to_owned(), *base);
        } else {
            crt.modules.insert(format!("{name}.dll"), *base);
        }
    }
    let mut cpu = Cpu::new_with_command_line(&mapped, 0x7fff_f000, &guest_module_path)?;
    // Native PE32 modules receive DLL_PROCESS_ATTACH before the primary
    // executable entrypoint, in the same order they were loaded. Explicit
    // dependencies receive a non-null process-startup reserved marker; the
    // optional messages.dll side-load is treated as a dynamic load.
    for (name, base, _, entrypoint, reserved) in &loaded_native {
        let remaining_steps = remaining_guest_steps(max_steps, cpu.instructions_executed)?;
        let result = cpu.call_guest_stdcall(
            &mut mapped,
            *entrypoint,
            &[*base, 1, *reserved],
            remaining_steps,
            &providers,
            &slot_map,
            &mut crt,
        )?;
        println!(
            "Native DLL process attach: {name} entrypoint={entrypoint:#010x} reserved={reserved:#010x} result={result:#010x}"
        );
        if result == 0 {
            return Err(format!(
                "native DLL {name} rejected DLL_PROCESS_ATTACH at {entrypoint:#010x}"
            ));
        }
    }
    let remaining_steps = remaining_guest_steps(max_steps, cpu.instructions_executed)?;
    let stop_result = cpu.run_with_dispatch(
        &mut mapped,
        remaining_steps,
        &providers,
        &slot_map,
        &mut crt,
    );
    println!("RECOIL GUEST EXECUTION PROBE");
    println!("Source: {}", Path::new(path).display());
    println!("Entry point: {:#010x}", mapped.entrypoint_va);
    println!("Guest module path: {guest_module_path}");
    for (name, base, count, entrypoint, _) in &loaded_native {
        println!(
            "Native module: {name} base={base:#010x} entrypoint={entrypoint:#010x} imports={count}"
        );
    }
    println!("Instructions executed: {}", cpu.instructions_executed);
    println!("EIP: {:#010x}", cpu.state.eip);
    println!("EAX: {:#010x}", cpu.state.eax);
    println!("ESP: {:#010x}", cpu.state.esp);
    println!("EBP: {:#010x}", cpu.state.ebp);
    println!("FS base: {:#010x}", cpu.state.fs_base);
    println!("Bootstrap stack values: {}", cpu.stack_words.len());
    let callable_bound = bound_slots
        .iter()
        .filter(|slot| providers.registration(&slot.identity).is_some())
        .count();
    let data_bound = bound_slots.len() - callable_bound;
    println!(
        "Approved guest imports bound: {} ({} callable, {} data)",
        bound_slots.len(),
        callable_bound,
        data_bound
    );
    println!("CRT app type: {:?}", crt.app_type);
    println!(
        "CRT user math-error handler: {:?}",
        crt.user_math_error_handler
    );
    println!("CRT x87 control word: {:#010x}", crt.fp_control_word);
    for (name, address) in [
        ("_fmode", CRT_FMODE_GUEST_ADDRESS),
        ("_commode", CRT_COMMODE_GUEST_ADDRESS),
        ("_adjust_fdiv", CRT_ADJUST_FDIV_GUEST_ADDRESS),
    ] {
        match cpu.read_guest_u32(address) {
            Ok(value) => println!("CRT guest {name} [{address:#010x}] = {value:#010x}"),
            Err(error) => println!("CRT guest {name} unavailable: {error}"),
        }
    }
    // These two retail startup globals are the destinations of the observed
    // C7 05 stores immediately after __set_app_type. Report their actual
    // post-execution values so the retail probe verifies writes, not only EIP.
    for address in [0x0077_9ab8, 0x0077_9abc] {
        match mapped.read_u32_va(address) {
            Ok(value) => println!("Retail data [{address:#010x}] = {value:#010x}"),
            Err(error) => println!("Retail data [{address:#010x}] unavailable: {error}"),
        }
    }
    match stop_result {
        Ok(StopReason::StepLimit) => {
            println!("Stop: instruction budget exhausted ({max_steps}).")
        }
        Ok(StopReason::MessageQueueEmpty) => {
            println!("Stop: guest message queue empty; returned at an idle message-pump boundary.")
        }
        Ok(StopReason::WaitMessageIdle) => {
            println!(
                "Stop: WaitMessage reached; headless runtime has no asynchronous event source."
            )
        }
        Ok(StopReason::UnsupportedOpcode { address, opcode }) => println!(
            "Stop: unsupported opcode {opcode:#04x} at {address:#010x} ({}); guest state preserved.",
            describe_instruction(&mapped, address)
        ),
        Ok(StopReason::GuestCallReturned) => {
            println!("Stop: unexpected guest-call return boundary in main execution.");
        }
        Err(error) => {
            println!("Stop: error: {error}");
            println!(
                "Boundary: state captured at failure before mutation of the failing instruction."
            );
            return Err(error);
        }
    }
    println!(
        "DirectDraw state: mode {}x{}x{} surfaces={} primary={:#x} palettes={}",
        crt.ddraw.display_width,
        crt.ddraw.display_height,
        crt.ddraw.display_bpp,
        crt.ddraw.surfaces.len(),
        crt.ddraw.primary,
        crt.ddraw.palettes.len()
    );
    for (handle, surface) in &crt.ddraw.surfaces {
        println!(
            "DirectDraw surface {handle:#010x}: {}x{} {}bpp pitch={} pixels={:#x} caps={:#x} attached={:?} locked={}",
            surface.width,
            surface.height,
            surface.bpp,
            surface.pitch,
            surface.pixels,
            surface.caps,
            surface.attached,
            surface.locked
        );
    }
    if let Some(primary) = crt.ddraw.surfaces.get(&crt.ddraw.primary) {
        let raw = cpu
            .memory
            .read_slice(primary.pixels, (primary.pitch * primary.height) as usize)
            .map(|slice| slice.to_vec());
        match raw {
            Ok(raw) => {
                let palette: Option<Vec<[u8; 3]>> = if primary.bpp == 8 {
                    crt.ddraw.palettes.get(&primary.palette).map(|palette| {
                        palette
                            .entries
                            .iter()
                            .map(|entry| {
                                [
                                    ((entry >> 16) & 0xff) as u8,
                                    ((entry >> 8) & 0xff) as u8,
                                    (entry & 0xff) as u8,
                                ]
                            })
                            .collect()
                    })
                } else {
                    None
                };
                let mut ppm =
                    Vec::with_capacity((primary.width * primary.height * 3) as usize + 32);
                ppm.extend_from_slice(
                    format!("P6\n{} {}\n255\n", primary.width, primary.height).as_bytes(),
                );
                let mut nonblack = 0usize;
                for y in 0..primary.height {
                    for x in 0..primary.width {
                        let (r, g, b) = match primary.bpp {
                            32 => {
                                let offset = (y * primary.pitch + x * 4) as usize;
                                (raw[offset + 2], raw[offset + 1], raw[offset])
                            }
                            24 => {
                                let offset = (y * primary.pitch + x * 3) as usize;
                                (raw[offset + 2], raw[offset + 1], raw[offset])
                            }
                            16 => {
                                let offset = (y * primary.pitch + x * 2) as usize;
                                let value = u16::from_le_bytes([raw[offset], raw[offset + 1]]);
                                let r5 = ((value >> 11) & 0x1f) as u8;
                                let g6 = ((value >> 5) & 0x3f) as u8;
                                let b5 = (value & 0x1f) as u8;
                                (
                                    (r5 << 3) | (r5 >> 2),
                                    (g6 << 2) | (g6 >> 4),
                                    (b5 << 3) | (b5 >> 2),
                                )
                            }
                            _ => {
                                let offset = (y * primary.pitch + x) as usize;
                                let index = raw[offset] as usize;
                                if let Some(ref palette) = palette {
                                    let entry = palette.get(index).copied().unwrap_or([0, 0, 0]);
                                    (entry[0], entry[1], entry[2])
                                } else {
                                    let value = raw[offset];
                                    (value, value, value)
                                }
                            }
                        };
                        if r != 0 || g != 0 || b != 0 {
                            nonblack += 1;
                        }
                        ppm.push(r);
                        ppm.push(g);
                        ppm.push(b);
                    }
                }
                let path = std::env::var_os("RECOIL_FRAMEBUFFER_OUT")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from("/tmp/recoil-frame.ppm"));
                match std::fs::write(&path, &ppm) {
                    Ok(()) => println!(
                        "Framebuffer: wrote {} ({}x{}, non-black pixels={nonblack})",
                        path.display(),
                        primary.width,
                        primary.height
                    ),
                    Err(error) => {
                        println!("Framebuffer: failed to write {}: {error}", path.display())
                    }
                }
            }
            Err(error) => println!("Framebuffer: primary surface read failed: {error}"),
        }
    } else {
        println!("Framebuffer: no primary surface");
    }
    println!("Boundary: executable-section fetch, guest stack RAM, initial TEB/FS:[0], exact IAT identity, registered CRT call/data providers, generic 32-bit ModRM addressing, _initterm callbacks, FF 15 CALL and FF 25 thunk-JMP dispatch; remaining imports and full SEH/API coverage are not implemented.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::MappedSection;

    fn image(code: &[u8]) -> MappedImage {
        let mut bytes = vec![0; 0x2000];
        bytes[0x1000..0x1000 + code.len()].copy_from_slice(code);
        MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes,
            sections: vec![MappedSection {
                name: ".text".into(),
                rva: 0x1000,
                mapped_size: 0x1000,
                readable: true,
                writable: false,
                executable: true,
            }],
        }
    }

    #[test]
    fn native_export_forwarder_parser_accepts_named_and_ordinal_targets() {
        assert_eq!(
            parse_native_export_forwarder("KERNEL32.Sleep").unwrap(),
            (
                "KERNEL32".into(),
                super::super::Symbol::Name("Sleep".into())
            )
        );
        assert_eq!(
            parse_native_export_forwarder("NTDLL.#123").unwrap(),
            ("NTDLL".into(), super::super::Symbol::Ordinal(123))
        );
    }

    #[test]
    fn native_export_forwarder_parser_rejects_malformed_targets() {
        assert!(parse_native_export_forwarder("NoSeparator").is_err());
        assert!(parse_native_export_forwarder(".Sleep").is_err());
        assert!(parse_native_export_forwarder("KERNEL32.").is_err());
        assert!(parse_native_export_forwarder("NTDLL.#not-an-ordinal").is_err());
        assert!(parse_native_export_forwarder("NTDLL.#65536").is_err());
    }

    #[test]
    fn pushad_popad_preserve_registers_and_skip_saved_esp() {
        let mut mapped = image(&[0x60, 0x61]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1111_1111;
        cpu.state.ecx = 0x2222_2222;
        cpu.state.edx = 0x3333_3333;
        cpu.state.ebx = 0x4444_4444;
        cpu.state.ebp = 0x5555_5555;
        cpu.state.esi = 0x6666_6666;
        cpu.state.edi = 0x7777_7777;
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp - 32);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0x7777_7777);
        assert_eq!(
            cpu.memory.read_u32(cpu.state.esp + 12).unwrap(),
            original_esp
        );
        assert_eq!(
            cpu.memory.read_u32(cpu.state.esp + 28).unwrap(),
            0x1111_1111
        );

        // Corrupt the saved ESP slot: POPAD must skip it, not load it into ESP.
        cpu.memory
            .write_u32(cpu.state.esp + 12, 0xdead_beef)
            .unwrap();
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eax, 0x1111_1111);
        assert_eq!(cpu.state.ecx, 0x2222_2222);
        assert_eq!(cpu.state.edx, 0x3333_3333);
        assert_eq!(cpu.state.ebx, 0x4444_4444);
        assert_eq!(cpu.state.ebp, 0x5555_5555);
        assert_eq!(cpu.state.esi, 0x6666_6666);
        assert_eq!(cpu.state.edi, 0x7777_7777);
    }

    #[test]
    fn operand_override_selects_16_bit_pusha_popa() {
        let mut mapped = image(&[0x66, 0x60, 0x66, 0x61]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_1111;
        cpu.state.ecx = 0xbbbb_2222;
        cpu.state.edx = 0xcccc_3333;
        cpu.state.ebx = 0xdddd_4444;
        cpu.state.ebp = 0xeeee_5555;
        cpu.state.esi = 0xffff_6666;
        cpu.state.edi = 0x9999_7777;
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp - 16);
        assert_eq!(
            u16::from_le_bytes(
                cpu.memory
                    .read_slice(cpu.state.esp + 6, 2)
                    .unwrap()
                    .try_into()
                    .unwrap()
            ),
            original_esp as u16
        );
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eax, 0xaaaa_1111);
        assert_eq!(cpu.state.ecx, 0xbbbb_2222);
        assert_eq!(cpu.state.edx, 0xcccc_3333);
        assert_eq!(cpu.state.ebx, 0xdddd_4444);
        assert_eq!(cpu.state.ebp, 0xeeee_5555);
        assert_eq!(cpu.state.esi, 0xffff_6666);
        assert_eq!(cpu.state.edi, 0x9999_7777);
    }

    #[test]
    fn operand_override_selects_16_bit_push_pop_and_preserves_upper_register_bits() {
        let mut mapped = image(&[
            0x66, 0x50, // push ax
            0x66, 0x58, // pop ax
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_abcd;
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp - 2);
        assert_eq!(
            u16::from_le_bytes(
                cpu.memory.read_slice(cpu.state.esp, 2).unwrap().try_into().unwrap()
            ),
            0xabcd
        );
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eax, 0x1234_abcd);
    }

    #[test]
    fn operand_override_selects_16_bit_push_immediates_and_mov_register_immediate() {
        let mut mapped = image(&[
            0x66, 0x68, 0x34, 0x12, // push word 0x1234
            0x66, 0x6a, 0x80, // push word sign-extended from -128
            0x66, 0xb8, 0xef, 0xbe, // mov ax, 0xbeef
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_1111;
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp - 2);
        assert_eq!(cpu.memory.read_slice(cpu.state.esp, 2).unwrap(), &[0x34, 0x12]);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp - 4);
        assert_eq!(cpu.memory.read_slice(cpu.state.esp, 2).unwrap(), &[0x80, 0xff]);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_beef);
        assert_eq!(cpu.state.eip, 0x0040_100b);
    }

    #[test]
    fn operand_override_selects_16_bit_pushf_popf_and_preserves_upper_eflags() {
        let mut mapped = image(&[
            0x66, 0x9c, // pushfw
            0x66, 0x9d, // popfw
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags = 0xa5a5_08d7;
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp - 2);
        assert_eq!(
            cpu.memory.read_slice(cpu.state.esp, 2).unwrap(),
            &[0xd7, 0x08]
        );

        cpu.state.eflags = 0x5a5a_0000;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eflags, 0x5a5a_08d7);
    }

    #[test]
    fn operand_override_selects_16_bit_shift_width_for_immediate_and_one_counts() {
        let mut mapped = image(&[
            0x66, 0xc1, 0xe0, 0x04, // shl ax, 4
            0x66, 0xd1, 0xe8, // shr ax, 1
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_8001;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_0010);
        assert_eq!(cpu.state.eip, 0x0040_1004);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_0008);
        assert_eq!(cpu.state.eip, 0x0040_1007);
    }

    #[test]
    fn operand_override_selects_16_bit_immediate_imul() {
        let mut mapped = image(&[
            0x66, 0x6b, 0xc8, 0x04, // imul cx, ax, 4
            0x66, 0x69, 0xd0, 0x00, 0x80, // imul dx, ax, -32768
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_1000;
        cpu.state.ecx = 0xbbbb_0000;
        cpu.state.edx = 0xcccc_0000;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.ecx, 0xbbbb_4000);
        assert_eq!(cpu.state.eip, 0x0040_1004);
        assert_eq!(cpu.state.eflags & (FLAG_CF | FLAG_OF), 0);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.edx, 0xcccc_0000);
        assert_eq!(cpu.state.eip, 0x0040_1009);
        assert_eq!(cpu.state.eflags & (FLAG_CF | FLAG_OF), FLAG_CF | FLAG_OF);
    }

    #[test]
    fn operand_override_selects_16_bit_two_operand_imul() {
        let mut mapped = image(&[
            0x66, 0x0f, 0xaf, 0xc8, // imul cx, ax
            0x66, 0x0f, 0xaf, 0xd0, // imul dx, ax
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_1000;
        cpu.state.ecx = 0xbbbb_0003;
        cpu.state.edx = 0xcccc_8000;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.ecx, 0xbbbb_4000);
        assert_eq!(cpu.state.eip, 0x0040_1004);
        assert_eq!(cpu.state.eflags & (FLAG_CF | FLAG_OF), 0);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.edx, 0xcccc_0000);
        assert_eq!(cpu.state.eip, 0x0040_1008);
        assert_eq!(cpu.state.eflags & (FLAG_CF | FLAG_OF), FLAG_CF | FLAG_OF);
    }

    #[test]
    fn operand_override_selects_16_bit_f7_test_not_neg_mul_and_div() {
        let mut mapped = image(&[
            0x66, 0xf7, 0xc0, 0x00, 0x80, // test ax, 0x8000
            0x66, 0xf7, 0xd0, // not ax
            0x66, 0xf7, 0xd8, // neg ax
            0x66, 0xf7, 0xe1, // mul cx
            0x66, 0xf7, 0xf3, // div bx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_0003;
        cpu.state.ecx = 0xbbbb_0004;
        cpu.state.ebx = 0xcccc_0003;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eip, 0x0040_1005);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_fffc);
        assert_eq!(cpu.state.eip, 0x0040_1008);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0004);
        assert_eq!(cpu.state.eip, 0x0040_100b);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_000c);
        assert_eq!(cpu.state.edx as u16, 0);
        assert_eq!(cpu.state.eip, 0x0040_100e);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0004);
        assert_eq!(cpu.state.edx as u16, 0);
        assert_eq!(cpu.state.eip, 0x0040_1011);
    }

    #[test]
    fn operand_override_selects_signed_word_imul_and_idiv() {
        let mut mapped = image(&[
            0x66, 0xf7, 0xe9, // imul cx (AX * CX -> DX:AX)
            0x66, 0xf7, 0xf9, // idiv cx (DX:AX / CX -> AX, DX)
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_fffe; // AX = -2
        cpu.state.ecx = 0xbbbb_0003; // CX = 3

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_fffa); // AX = -6
        assert_eq!(cpu.state.edx as u16, 0xffff); // DX = -1
        assert_eq!(cpu.state.eflags & (FLAG_CF | FLAG_OF), 0);
        assert_eq!(cpu.state.eip, 0x0040_1003);

        cpu.state.eax = (cpu.state.eax & 0xffff_0000) | 0xfff4; // AX = -12
        cpu.state.edx = (cpu.state.edx & 0xffff_0000) | 0xffff; // DX:AX = -12
        cpu.state.ecx = (cpu.state.ecx & 0xffff_0000) | 0xfffd; // CX = -3

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax as u16, 4); // quotient
        assert_eq!(cpu.state.edx as u16, 0); // remainder
        assert_eq!(cpu.state.eip, 0x0040_1006);
    }

    #[test]
    fn operand_override_word_divide_by_zero_is_reported_without_host_panic() {
        let mut mapped = image(&[0x66, 0xf7, 0xf1]); // idiv cx
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5678;
        cpu.state.edx = 0x9abc_def0;
        cpu.state.ecx = 0;

        let error = cpu.run(&mut mapped, 1).unwrap_err();
        assert!(error.contains("divide error"));
        assert_eq!(cpu.state.eip, 0x0040_1000);
    }

    #[test]
    fn operand_override_word_divide_reports_unsigned_and_signed_quotient_overflow() {
        let mut mapped = image(&[
            0x66, 0xf7, 0xf1, // div cx
            0x66, 0xf7, 0xf1, // div cx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ecx = 1;
        cpu.state.edx = 1;
        cpu.state.eax = 0;

        let unsigned_error = cpu.run(&mut mapped, 1).unwrap_err();
        assert!(unsigned_error.contains("divide overflow"));
        assert_eq!(cpu.state.eip, 0x0040_1000);

        // Signed dividend +32768 cannot fit in a signed 16-bit quotient.
        cpu.state.edx = 0;
        cpu.state.eax = 0x0000_8000;
        let signed_error = cpu.run(&mut mapped, 1).unwrap_err();
        assert!(signed_error.contains("signed divide overflow"));
        assert_eq!(cpu.state.eip, 0x0040_1000);
    }

    #[test]
    fn operand_override_selects_16_bit_inc_dec_and_preserves_carry() {
        let mut mapped = image(&[
            0x66, 0x40, // inc ax
            0x66, 0x48, // dec ax
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_ffff;
        cpu.state.eflags |= FLAG_CF;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_0000);
        assert_ne!(cpu.state.eflags & FLAG_CF, 0);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eip, 0x0040_1002);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_ffff);
        assert_ne!(cpu.state.eflags & FLAG_CF, 0);
        assert_eq!(cpu.state.eip, 0x0040_1004);
    }

    #[test]
    fn operand_override_selects_16_bit_lea_destination() {
        let mut mapped = image(&[
            0x66, 0x8d, 0x43, 0x10, // lea ax, [ebx + 0x10]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_5555;
        cpu.state.ebx = 0x1234_0000;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0010);
        assert_eq!(cpu.state.eip, 0x0040_1004);
    }

    #[test]
    fn operand_override_selects_16_bit_register_memory_alu_forms() {
        let mut mapped = image(&[
            0x66, 0x01, 0xc8, // add ax, cx
            0x66, 0x29, 0xd0, // sub ax, dx
            0x66, 0x39, 0xc8, // cmp ax, cx
            0x66, 0x03, 0xc3, // add ax, bx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_0005;
        cpu.state.ecx = 0xbbbb_0003;
        cpu.state.edx = 0xcccc_0002;
        cpu.state.ebx = 0xdddd_0004;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0008);
        assert_eq!(cpu.state.eip, 0x0040_1003);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0006);
        assert_eq!(cpu.state.eip, 0x0040_1006);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0006);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eip, 0x0040_1009);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_000a);
        assert_eq!(cpu.state.eip, 0x0040_100c);
    }

    #[test]
    fn operand_override_selects_16_bit_moffs_load_and_store() {
        let mut mapped = image(&[
            0x66, 0xa1, 0x00, 0x01, 0x00, 0x60, // mov ax, [0x60000100]
            0x66, 0xa3, 0x02, 0x01, 0x00, 0x60, // mov [0x60000102], ax
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.write_slice(0x6000_0100, &[0x34, 0x12, 0x78, 0x56]).unwrap();
        cpu.state.eax = 0xaaaa_beef;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_1234);
        assert_eq!(cpu.state.eip, 0x0040_1006);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_slice(0x6000_0102, 2).unwrap(), &[0x34, 0x12]);
        assert_eq!(cpu.state.eip, 0x0040_100c);
    }

    #[test]
    fn sahf_lahf_and_direction_flag_instructions_match_x86_semantics() {
        let mut mapped = image(&[0x9e, 0x9f, 0xfc, 0xfd]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x0000_d500;
        cpu.state.eflags = 0x0000_0802;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eflags & 0xd5, 0xd5);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!((cpu.state.eax >> 8) & 0xff, 0xd7);

        cpu.state.eflags |= 1 << 10;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eflags & (1 << 10), 0);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_ne!(cpu.state.eflags & (1 << 10), 0);
    }

    #[test]
    fn configured_guest_path_is_used_as_the_crt_command_line() {
        let mapped = image(&[0x90]);
        let guest_path = r"Z:\Games\Recoil\release\recoil.dat";
        let cpu = Cpu::new_with_command_line(&mapped, 0x7fff_f000, guest_path).unwrap();
        let command_line = cpu
            .memory
            .read_slice(CRT_CMDLINE_GUEST_ADDRESS, guest_path.len() + 1)
            .unwrap();

        assert_eq!(&command_line[..guest_path.len()], guest_path.as_bytes());
        assert_eq!(command_line[guest_path.len()], 0);
        assert_eq!(
            cpu.read_guest_u32(CRT_ACMDLN_GUEST_ADDRESS).unwrap(),
            CRT_CMDLINE_GUEST_ADDRESS
        );
        assert_eq!(
            cpu.read_guest_u32(CRT_ARGV_GUEST_ADDRESS).unwrap(),
            CRT_CMDLINE_GUEST_ADDRESS
        );
        assert_eq!(cpu.read_guest_u32(CRT_ARGV_GUEST_ADDRESS + 4).unwrap(), 0);
        assert_eq!(cpu.read_guest_u32(CRT_ENV_GUEST_ADDRESS).unwrap(), 0);
    }

    #[test]
    fn guest_command_line_cannot_overlap_the_crt_argv_table() {
        let mapped = image(&[0x90]);
        let too_long = "x"
            .repeat(usize::try_from(CRT_ARGV_GUEST_ADDRESS - CRT_CMDLINE_GUEST_ADDRESS).unwrap());

        let error = Cpu::new_with_command_line(&mapped, 0x7fff_f000, &too_long).unwrap_err();
        assert!(error.contains("overlaps the CRT argv table"));
    }

    fn dispatch_image(iat_target: u32) -> MappedImage {
        let code = [0xff, 0x15, 0x00, 0x20, 0x40, 0x00];
        let mut bytes = vec![0; 0x3000];
        bytes[0x1000..0x1000 + code.len()].copy_from_slice(&code);
        bytes[0x2000..0x2004].copy_from_slice(&iat_target.to_le_bytes());
        MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes,
            sections: vec![
                MappedSection {
                    name: ".text".into(),
                    rva: 0x1000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: true,
                },
                MappedSection {
                    name: ".idata".into(),
                    rva: 0x2000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: false,
                },
            ],
        }
    }

    #[test]
    fn indirect_iat_call_dispatches_exact_crt_provider_and_returns_cdecl() {
        let mut mapped = dispatch_image(0x7ffe_0000);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("__set_app_type".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.push(2).unwrap();
        let original_esp = cpu.state.esp;

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.instructions_executed, 1);
        assert_eq!(crt.app_type, Some(super::super::dispatch::CrtAppType::Gui));

        // The caller, not this cdecl provider, removes its argument.
        cpu.adjust_esp(4).unwrap();
        assert_eq!(cpu.state.esp, 0x7fff_f000);
    }

    #[test]
    fn wait_message_stops_headless_probe_at_idle_boundary() {
        let mut mapped = dispatch_image(0x7ffe_03d8);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "USER32.dll",
            super::super::compat::ImportSymbol::Name("WaitMessage".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::WaitMessageIdle
        );
    }

    #[test]
    fn indirect_iat_jump_dispatches_controlfp_and_consumes_return_address() {
        let mut mapped = dispatch_image(0x7ffe_0010);
        // FF 25 disp32: the import thunk tail-jumps through the IAT.
        mapped.bytes[0x1001] = 0x25;
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("_controlfp".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        // Simulate the caller's CALL into the thunk:
        // [ESP] = return VA, [ESP+4] = new, [ESP+8] = mask.
        cpu.push(0x0003_0000).unwrap();
        cpu.push(0x0001_0000).unwrap();
        cpu.push(0x0040_1006).unwrap();
        let original_esp = cpu.state.esp;

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.esp, original_esp + 4);
        assert_eq!(cpu.state.eax, 0x0009_001f);
        assert_eq!(crt.fp_control_word, 0x0009_001f);
        assert_eq!(cpu.instructions_executed, 1);
    }

    #[test]
    fn indirect_iat_call_to_purecall_fails_closed_without_mutation() {
        let mut mapped = dispatch_image(0x7ffe_040c);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("_purecall".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let original_esp = cpu.state.esp;

        let error = cpu
            .run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .unwrap_err();
        assert!(error.contains("PureVirtualCall"));
        assert!(error.contains(&format!("return_address: {}", 0x0040_1006)));
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.instructions_executed, 0);
    }

    #[test]
    fn indirect_iat_jump_rejects_unregistered_target_without_mutation() {
        let mut mapped = dispatch_image(0x0040_1234);
        mapped.bytes[0x1001] = 0x25;
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("_controlfp".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.push(0x0003_0000).unwrap();
        cpu.push(0x0001_0000).unwrap();
        cpu.push(0x0040_1006).unwrap();
        let original_esp = cpu.state.esp;

        assert!(cpu
            .run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .is_err());
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(crt.fp_control_word, 0x0009_001f);
        assert_eq!(cpu.instructions_executed, 0);
    }

    #[test]
    fn indirect_iat_call_rejects_unresolved_disk_thunk_without_mutation() {
        let mut mapped = dispatch_image(0x000d_88a6);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("__set_app_type".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.push(2).unwrap();
        let before_esp = cpu.state.esp;

        assert!(cpu
            .run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .is_err());
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.state.esp, before_esp);
        assert_eq!(cpu.instructions_executed, 0);
        assert_eq!(crt.app_type, None);
    }

    #[test]
    fn executes_retail_crt_mode_global_copies_through_guest_pointers() {
        // MOV ECX,[0x00402000]; MOV [EAX],ECX;
        // MOV EDX,[0x00402004]; MOV [EAX],EDX.
        let code = [
            0x8b, 0x0d, 0x00, 0x20, 0x40, 0x00, 0x89, 0x08, 0x8b, 0x15, 0x04, 0x20, 0x40, 0x00,
            0x89, 0x10, 0xa1, 0x08, 0x20, 0x40, 0x00, 0x8b, 0x08, 0x89, 0x0d, 0x0c, 0x20, 0x40,
            0x00,
        ];
        let mut mapped = image(&code);
        mapped.bytes.resize(0x3000, 0);
        mapped.bytes[0x2000..0x2004].copy_from_slice(&0x4000u32.to_le_bytes());
        mapped.bytes[0x2004..0x2008].copy_from_slice(&0x1234u32.to_le_bytes());
        mapped.bytes[0x2008..0x200c].copy_from_slice(&CRT_ADJUST_FDIV_GUEST_ADDRESS.to_le_bytes());
        mapped.sections.push(MappedSection {
            name: ".data".into(),
            rva: 0x2000,
            mapped_size: 0x1000,
            readable: true,
            writable: true,
            executable: false,
        });

        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = CRT_FMODE_GUEST_ADDRESS;
        assert_eq!(cpu.run(&mut mapped, 2).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.read_guest_u32(CRT_FMODE_GUEST_ADDRESS).unwrap(), 0x4000);

        cpu.state.eax = CRT_COMMODE_GUEST_ADDRESS;
        assert_eq!(cpu.run(&mut mapped, 2).unwrap(), StopReason::StepLimit);
        assert_eq!(
            cpu.read_guest_u32(CRT_COMMODE_GUEST_ADDRESS).unwrap(),
            0x1234
        );

        cpu.memory
            .write_u32(CRT_ADJUST_FDIV_GUEST_ADDRESS, 1)
            .unwrap();
        assert_eq!(cpu.run(&mut mapped, 3).unwrap(), StopReason::StepLimit);
        assert_eq!(mapped.read_u32_va(0x0040_200c).unwrap(), 1);
        assert_eq!(cpu.state.eip, 0x0040_101d);
    }

    #[test]
    fn test_eax_and_jnz_short_follow_zero_flag() {
        let mut zero_image = image(&[0x85, 0xc0, 0x75, 0x02, 0x90, 0x90, 0x90]);
        let mut zero_cpu = Cpu::new(&zero_image, 0x7fff_f000).unwrap();
        zero_cpu.state.eax = 0;
        assert_eq!(
            zero_cpu.run(&mut zero_image, 3).unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(zero_cpu.state.eip, 0x0040_1005);
        assert_ne!(zero_cpu.state.eflags & (1 << 6), 0);

        let mut nonzero_image = image(&[0x85, 0xc0, 0x75, 0x02, 0x90, 0x90, 0x90]);
        let mut nonzero_cpu = Cpu::new(&nonzero_image, 0x7fff_f000).unwrap();
        nonzero_cpu.state.eax = 1;
        assert_eq!(
            nonzero_cpu.run(&mut nonzero_image, 2).unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(nonzero_cpu.state.eip, 0x0040_1006);
        assert_eq!(nonzero_cpu.state.eflags & (1 << 6), 0);
    }

    #[test]
    fn direct_relative_call_and_ret_use_guest_stack() {
        // CALL +1; NOP (return site); RET at the call target.
        let mut mapped = image(&[0xe8, 0x01, 0x00, 0x00, 0x00, 0x90, 0xc3]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.run(&mut mapped, 2).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.instructions_executed, 2);
        assert_eq!(cpu.state.eip, 0x0040_1005);
        assert_eq!(cpu.state.esp, original_esp);
    }

    #[test]
    fn executes_recoil_entrypoint_prologue_with_real_guest_stack() {
        let mut mapped = image(&[0x55, 0x8b, 0xec, 0x6a, 0xff, 0x68, 0x48, 0x43, 0x4d, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.run(&mut mapped, 4).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.instructions_executed, 4);
        assert_eq!(cpu.state.ebp, 0x7fff_effc);
        assert_eq!(cpu.state.esp, 0x7fff_eff4);
        assert_eq!(cpu.read_guest_u32(0x7fff_effc).unwrap(), 0);
        assert_eq!(cpu.read_guest_u32(0x7fff_eff8).unwrap(), u32::MAX);
        assert_eq!(cpu.read_guest_u32(0x7fff_eff4).unwrap(), 0x004d_4348);
    }

    #[test]
    fn native_guest_export_registration_keeps_guest_va_and_import_identity() {
        let mapped = image(&[0x90]);
        let mut providers = GuestCallRegistry::new();
        let identity = ImportIdentity::new(
            "MFC42.DLL",
            super::super::compat::ImportSymbol::Ordinal(1576),
        );

        register_native_export(
            &mut providers,
            identity.clone(),
            mapped.entrypoint_va,
            &mapped,
        )
        .unwrap();

        assert_eq!(
            providers.target_address(&identity),
            Some(mapped.entrypoint_va)
        );
        assert_eq!(
            providers.registration(&identity).unwrap().implementation,
            InternalProvider::NativeGuest
        );
    }

    #[test]
    fn native_module_dependency_order_loads_dependencies_first() {
        let names = vec![
            "mfc42.dll".to_owned(),
            "msvcp50.dll".to_owned(),
            "msvcrt.dll".to_owned(),
        ];
        let dependencies = vec![vec![2], vec![2], vec![]];

        let order = native_module_order_from_dependencies(&names, &dependencies).unwrap();

        assert_eq!(order, vec![2, 0, 1]);
        assert_eq!(names[order[0]], "msvcrt.dll");
    }

    #[test]
    fn native_module_dependency_order_rejects_cycles() {
        let names = vec!["a.dll".to_owned(), "b.dll".to_owned()];
        let dependencies = vec![vec![1], vec![0]];

        let error = native_module_order_from_dependencies(&names, &dependencies).unwrap_err();

        assert!(error.contains("native module dependency cycle"));
        assert!(error.contains("a.dll"));
        assert!(error.contains("b.dll"));
    }

    #[test]
    fn native_module_dependency_order_rejects_invalid_dependency_indices() {
        let names = vec!["a.dll".to_owned()];
        let dependencies = vec![vec![1]];

        let error = native_module_order_from_dependencies(&names, &dependencies).unwrap_err();

        assert!(error.contains("out-of-range dependency index 1"));
    }

    #[test]
    fn remaining_guest_steps_accounts_for_prior_native_execution() {
        assert_eq!(remaining_guest_steps(100, 0).unwrap(), 100);
        assert_eq!(remaining_guest_steps(100, 40).unwrap(), 60);
    }

    #[test]
    fn remaining_guest_steps_rejects_exhausted_or_exceeded_budget() {
        assert!(remaining_guest_steps(100, 100).is_err());
        assert!(remaining_guest_steps(100, 101).is_err());
    }

    #[test]
    fn bounded_guest_stdcall_restores_loader_state_after_dll_return() {
        let mut code = vec![0x90; 0x10];
        code.extend_from_slice(&[0xb8, 0x01, 0x00, 0x00, 0x00, 0xc2, 0x0c, 0x00]);
        let mut mapped = image(&code);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let original_state = cpu.state;
        let registry = GuestCallRegistry::new();
        let slots = BTreeMap::new();
        let mut crt = CrtState::default();

        let result = cpu
            .call_guest_stdcall(
                &mut mapped,
                0x0040_1010,
                &[0x0040_0000, 1, 0],
                2,
                &registry,
                &slots,
                &mut crt,
            )
            .unwrap();

        assert_eq!(result, 1);
        assert_eq!(cpu.state, original_state);
        assert!(cpu.pending_callbacks.is_empty());
    }

    #[test]
    fn executes_push_register_opcodes_using_guest_stack_ram() {
        let mut mapped = image(&[0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_0000;
        cpu.state.ecx = 0xbbbb_0001;
        cpu.state.edx = 0xcccc_0002;
        cpu.state.ebx = 0xdddd_0003;
        cpu.state.esi = 0xeeee_0006;
        cpu.state.edi = 0xffff_0007;

        assert_eq!(cpu.run(&mut mapped, 8).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.instructions_executed, 8);
        assert_eq!(cpu.state.esp, 0x7fff_efe0);
        assert_eq!(cpu.read_guest_u32(0x7fff_effc).unwrap(), 0xaaaa_0000);
        assert_eq!(cpu.read_guest_u32(0x7fff_eff8).unwrap(), 0xbbbb_0001);
        assert_eq!(cpu.read_guest_u32(0x7fff_eff4).unwrap(), 0xcccc_0002);
        assert_eq!(cpu.read_guest_u32(0x7fff_eff0).unwrap(), 0xdddd_0003);
        // PUSH ESP stores the pre-decrement ESP value.
        assert_eq!(cpu.read_guest_u32(0x7fff_efec).unwrap(), 0x7fff_eff0);
        assert_eq!(cpu.read_guest_u32(0x7fff_efe8).unwrap(), 0);
        assert_eq!(cpu.read_guest_u32(0x7fff_efe4).unwrap(), 0xeeee_0006);
        assert_eq!(cpu.read_guest_u32(0x7fff_efe0).unwrap(), 0xffff_0007);
    }

    #[test]
    fn stores_imm32_to_ebp_relative_stack_local() {
        let mut mapped = image(&[0xc7, 0x45, 0xfc, 0x00, 0x00, 0x00, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ebp = 0x7fff_effc;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.read_guest_u32(0x7fff_eff8).unwrap(), 0);
        assert_eq!(cpu.state.eip, 0x0040_1007);
        assert_eq!(cpu.instructions_executed, 1);
    }

    #[test]
    fn rejects_imm32_ebp_relative_store_outside_guest_memory() {
        let mut mapped = image(&[0xc7, 0x45, 0xfc, 0x00, 0x00, 0x00, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ebp = 0x1234_0000;
        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.instructions_executed, 0);
    }

    #[test]
    fn stores_imm32_to_absolute_writable_image_data() {
        // C7 05 00402000 12345678: MOV DWORD PTR [0x00402000], 0x12345678.
        let code = [0xc7, 0x05, 0x00, 0x20, 0x40, 0x00, 0x78, 0x56, 0x34, 0x12];
        let mut bytes = vec![0; 0x3000];
        bytes[0x1000..0x1000 + code.len()].copy_from_slice(&code);
        let mut mapped = MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes,
            sections: vec![
                MappedSection {
                    name: ".text".into(),
                    rva: 0x1000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: true,
                },
                MappedSection {
                    name: ".data".into(),
                    rva: 0x2000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: true,
                    executable: false,
                },
            ],
        };
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(mapped.read_u32_va(0x0040_2000).unwrap(), 0x1234_5678);
        assert_eq!(cpu.state.eip, 0x0040_100a);
        assert_eq!(cpu.instructions_executed, 1);
    }

    #[test]
    fn rejects_absolute_store_to_read_only_image_section_without_mutation() {
        // Same instruction, but its absolute destination is the read-only .text section.
        let code = [0xc7, 0x05, 0x00, 0x10, 0x40, 0x00, 0x78, 0x56, 0x34, 0x12];
        let mut mapped = image(&code);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(
            mapped.read_executable_va(0x0040_1000, 4).unwrap(),
            &code[..4]
        );
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.instructions_executed, 0);
    }

    #[test]
    fn stores_esp_to_ebp_relative_stack_local() {
        let mut mapped = image(&[0x89, 0x65, 0xe8]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ebp = 0x7fff_effc;
        cpu.state.esp = 0x7fff_ef80;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.read_guest_u32(0x7fff_efe4).unwrap(), 0x7fff_ef80);
        assert_eq!(cpu.state.eip, 0x0040_1003);
    }

    #[test]
    fn rejects_ebp_relative_store_outside_guest_memory() {
        let mut mapped = image(&[0x89, 0x65, 0xe8]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ebp = 0x1234_0000;
        cpu.state.esp = 0x7fff_ef80;
        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.instructions_executed, 0);
    }

    #[test]
    fn writes_esp_to_fs_zero_for_retail_seh_registration() {
        let mut mapped = image(&[0x64, 0x89, 0x25, 0x00, 0x00, 0x00, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.esp = 0x7fff_efec;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.read_guest_u32(TEB_BASE).unwrap(), 0x7fff_efec);
        assert_eq!(cpu.state.eip, 0x0040_1007);
    }

    #[test]
    fn adds_sign_extended_imm8_to_esp_within_guest_stack() {
        let mut mapped = image(&[0x83, 0xc4, 0x98]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, 0x7fff_ef98);
        assert_eq!(cpu.state.eip, 0x0040_1003);
    }

    #[test]
    fn executes_fs_mov_eax_from_initial_teb_exception_chain() {
        let mut mapped = image(&[0x64, 0xa1, 0x00, 0x00, 0x00, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, u32::MAX);
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.instructions_executed, 1);
    }

    #[test]
    fn cmpxchg_and_xadd_update_operands_and_arithmetic_flags() {
        let mut mapped = image(&[
            0x0f, 0xb1, 0xd9, // cmpxchg ecx, ebx
            0x0f, 0xc1, 0xd8, // xadd eax, ebx
            0x0f, 0xb0, 0xd8, // cmpxchg al, bl
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 5;
        cpu.state.ecx = 7;
        cpu.state.ebx = 9;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 7);
        assert_eq!(cpu.state.ecx, 7);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 16);
        assert_eq!(cpu.state.ebx, 7);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax & 0xff, 7);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
    }

    #[test]
    fn cmpxchg_success_writes_source_and_xadd_16_bit_preserves_upper_halves() {
        let mut mapped = image(&[
            0x66, 0x0f, 0xb1, 0xd9, // cmpxchg cx, bx
            0x66, 0x0f, 0xc1, 0xd8, // xadd ax, bx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xaaaa_0007;
        cpu.state.ecx = 0xcccc_0007;
        cpu.state.ebx = 0xbbbb_0009;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.ecx, 0xcccc_0009);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_0010);
        assert_eq!(cpu.state.ebx, 0xbbbb_0007);
    }

    #[test]
    fn multi_byte_nop_consumes_modrm_sib_and_displacement_without_side_effects() {
        let mut mapped = image(&[0x0f, 0x1f, 0x44, 0x00, 0x00, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5678;
        cpu.state.eflags = 0x8d7;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 0x0040_1005);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.state.eflags, 0x8d7);
    }

    #[test]
    fn bswap_reverses_bytes_in_each_general_purpose_register() {
        let mut mapped = image(&[0x0f, 0xc8, 0x0f, 0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5678;
        cpu.state.edi = 0x89ab_cdef;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x7856_3412);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.edi, 0xefcd_ab89);
    }

    #[test]
    fn iced_x86_decoder_describes_guest_instruction() {
        let mapped = image(&[0x55]);
        assert_eq!(describe_instruction(&mapped, 0x0040_1000), "push ebp");
    }

    #[test]
    fn stops_at_first_unsupported_instruction_without_advancing_eip() {
        let mut mapped = image(&[0x55, 0x64, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(
            cpu.run(&mut mapped, 8).unwrap(),
            StopReason::UnsupportedOpcode {
                address: 0x0040_1001,
                opcode: 0x64,
            }
        );
        assert_eq!(cpu.instructions_executed, 1);
        assert_eq!(cpu.state.eip, 0x0040_1001);
    }

    fn initterm_dispatch(
        iat_target: u32,
    ) -> (
        MappedImage,
        GuestCallRegistry,
        BTreeMap<u32, ImportIdentity>,
        CrtState,
    ) {
        let mut bytes = vec![0; 0x4000];
        // CALL [0x00402100]; NOP.
        let code = [0xff, 0x15, 0x00, 0x21, 0x40, 0x00, 0x90];
        bytes[0x1000..0x1000 + code.len()].copy_from_slice(&code);
        bytes[0x2100..0x2104].copy_from_slice(&iat_target.to_le_bytes());
        // Callback table at RVA 0x2000: callback 1, null, callback 2.
        let table = [0x0040_1020u32, 0, 0x0040_1030];
        for (i, value) in table.iter().enumerate() {
            bytes[0x2000 + i * 4..0x2004 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        // Callback 1 at RVA 0x1020: MOV DWORD PTR [0x00402010], 1; RET.
        let cb1 = [
            0xc7, 0x05, 0x10, 0x20, 0x40, 0x00, 0x01, 0x00, 0x00, 0x00, 0xc3,
        ];
        bytes[0x1020..0x1020 + cb1.len()].copy_from_slice(&cb1);
        // Callback 2 at RVA 0x1030: MOV DWORD PTR [0x00402010], 2; RET.
        let cb2 = [
            0xc7, 0x05, 0x10, 0x20, 0x40, 0x00, 0x02, 0x00, 0x00, 0x00, 0xc3,
        ];
        bytes[0x1030..0x1030 + cb2.len()].copy_from_slice(&cb2);
        let mapped = MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes,
            sections: vec![
                MappedSection {
                    name: ".text".into(),
                    rva: 0x1000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: true,
                },
                MappedSection {
                    name: ".data".into(),
                    rva: 0x2000,
                    mapped_size: 0x2000,
                    readable: true,
                    writable: true,
                    executable: false,
                },
            ],
        };
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("_initterm".into()),
        );
        let slots = BTreeMap::from([(0x0040_2100, identity)]);
        (mapped, registry, slots, CrtState::default())
    }

    #[test]
    fn initterm_invokes_non_null_callbacks_in_order_before_returning() {
        let (mut mapped, registry, slots, mut crt) = initterm_dispatch(0x7ffe_0014);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.push(0x0040_200c).unwrap(); // end
        cpu.push(0x0040_2000).unwrap(); // start
        let args_esp = cpu.state.esp;

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 5, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.esp, args_esp);
        assert_eq!(mapped.read_u32_va(0x0040_2010).unwrap(), 2);
        assert!(cpu.pending_callbacks.is_empty());
    }

    #[test]
    fn initterm_empty_table_returns_without_scheduling_callbacks() {
        let (mut mapped, registry, slots, mut crt) = initterm_dispatch(0x7ffe_0014);
        for i in 0..3 {
            mapped.write_u32_va(0x0040_2000 + i * 4, 0).unwrap();
        }
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.push(0x0040_200c).unwrap();
        cpu.push(0x0040_2000).unwrap();
        let args_esp = cpu.state.esp;

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.esp, args_esp);
        assert!(cpu.pending_callbacks.is_empty());
    }

    #[test]
    fn initterm_rejects_non_executable_callback_without_mutation() {
        let (mut mapped, registry, slots, mut crt) = initterm_dispatch(0x7ffe_0014);
        mapped.write_u32_va(0x0040_2004, 0x0040_2010).unwrap();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.push(0x0040_200c).unwrap();
        cpu.push(0x0040_2000).unwrap();
        let args_esp = cpu.state.esp;

        assert!(cpu
            .run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .is_err());
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.state.esp, args_esp);
        assert!(cpu.pending_callbacks.is_empty());
    }

    #[test]
    fn executes_mfc_inc_byte_with_carry_preserved() {
        // Retail MFC42 at 0x5f4085c0: FE 46 46 = INC byte ptr [esi+0x46].
        let mut mapped = image(&[0xfe, 0x46, 0x46]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let object = 0x7fff_ee00u32;
        cpu.state.esi = object;
        cpu.memory.write_slice(object + 0x46, &[0x7f]).unwrap();
        cpu.state.eflags = FLAG_CF;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_slice(object + 0x46, 1).unwrap(), &[0x80]);
        assert_eq!(cpu.state.eip, 0x0040_1003);
        assert_eq!(cpu.state.eflags & FLAG_CF, FLAG_CF);
        assert_ne!(cpu.state.eflags & FLAG_OF, 0);
        assert_ne!(cpu.state.eflags & FLAG_SF, 0);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
    }

    #[test]
    fn executes_fe_dec_byte_memory_and_register_forms() {
        // FE 4e 10 = DEC byte ptr [esi+0x10]; FE C8 = DEC AL.
        let mut mapped = image(&[0xfe, 0x4e, 0x10, 0xfe, 0xc8]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let object = 0x7fff_ee00u32;
        cpu.state.esi = object;
        cpu.state.eax = 0xdead_be00;
        cpu.memory.write_slice(object + 0x10, &[0x00]).unwrap();
        cpu.state.eflags = 0;
        assert_eq!(cpu.run(&mut mapped, 2).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_slice(object + 0x10, 1).unwrap(), &[0xff]);
        assert_eq!(cpu.state.eax, 0xdead_beff);
        assert_eq!(cpu.state.eip, 0x0040_1005);
        assert_eq!(cpu.state.eflags & FLAG_CF, 0);
        assert_ne!(cpu.state.eflags & FLAG_SF, 0);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
    }

    #[test]
    fn executes_word_immediate_store_with_operand_override_and_two_byte_immediate() {
        // 66 C7 05 <addr32> 0A 00: MOV word ptr [addr], 0x000A.
        let target = 0x7fff_ee00u32;
        let mut code = vec![0x66, 0xc7, 0x05];
        code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0x0a, 0x00]);
        let mut mapped = image(&code);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.write_u32(target, 0x1234_5678).unwrap();
        let original_esp = cpu.state.esp;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_u32(target).unwrap(), 0x1234_000a);
        assert_eq!(cpu.state.eip, 0x0040_1000 + code.len() as u32);
        assert_eq!(cpu.state.esp, original_esp);
    }

    #[test]
    fn mfc_initterm_word_store_keeps_following_dword_store_aligned() {
        // Retail MFC42 at 0x5f4081cc:
        //   66 C7 05 <addr32> 0A 00           mov word ptr [addr], 0xA
        //   C7 05 <addr32> 04 00 02 80        mov dword ptr [addr], 0x80020004
        //   C3                                ret
        // Redirect the absolute data targets into guest stack RAM.
        let word_target = 0x7fff_ee00u32;
        let dword_target = 0x7fff_ee10u32;
        let mut code = vec![0x66, 0xc7, 0x05];
        code.extend_from_slice(&word_target.to_le_bytes());
        code.extend_from_slice(&[0x0a, 0x00]);
        code.extend_from_slice(&[0xc7, 0x05]);
        code.extend_from_slice(&dword_target.to_le_bytes());
        code.extend_from_slice(&0x8002_0004u32.to_le_bytes());
        code.push(0xc3);
        let mut mapped = image(&code);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.write_u32(word_target, 0xaaaa_bbbb).unwrap();
        cpu.memory.write_u32(dword_target, 0xcccc_dddd).unwrap();
        let original_esp = cpu.state.esp;
        assert_eq!(cpu.run(&mut mapped, 2).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_u32(word_target).unwrap(), 0xaaaa_000a);
        assert_eq!(cpu.memory.read_u32(dword_target).unwrap(), 0x8002_0004);
        assert_eq!(cpu.state.eip, 0x0040_1000 + code.len() as u32 - 1);
        assert_eq!(cpu.state.esp, original_esp);
    }

    #[test]
    fn word_immediate_store_register_form_preserves_upper_half() {
        // 66 C7 C0 34 12: MOV AX, 0x1234.
        let mut mapped = image(&[0x66, 0xc7, 0xc0, 0x34, 0x12]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xdead_beef;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xdead_1234);
        assert_eq!(cpu.state.eip, 0x0040_1005);
    }

    #[test]
    fn executes_word_store_preserving_adjacent_bytes() {
        // 66 89 50 18: MOV word ptr [eax+0x18], DX.
        let mut mapped = image(&[0x66, 0x89, 0x50, 0x18]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let address = 0x7fff_ee00u32;
        cpu.state.eax = address - 0x18;
        cpu.state.edx = 0x1234_5678;
        cpu.memory.write_u32(address, 0xaaaa_aaaa).unwrap();
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_u32(address).unwrap(), 0xaaaa_5678);
        assert_eq!(cpu.state.eip, 0x0040_1004);
    }

    #[test]
    fn repeats_stosd_until_ecx_is_exhausted() {
        // F3 AB: REP STOSD.
        let mut mapped = image(&[0xf3, 0xab]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let address = 0x7fff_ee00u32;
        cpu.state.eax = 0x1234_5678;
        cpu.state.ecx = 4;
        cpu.state.edi = address;
        cpu.memory.write_slice(address, &[0xff; 16]).unwrap();
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        for offset in (0..16).step_by(4) {
            assert_eq!(cpu.memory.read_u32(address + offset).unwrap(), 0x1234_5678);
        }
        assert_eq!(cpu.state.ecx, 0);
        assert_eq!(cpu.state.edi, address + 16);
        assert_eq!(cpu.state.eip, 0x0040_1002);
    }

    #[test]
    fn x87_single_precision_multiply_round_trips_through_guest_memory() {
        // FLD m32 [EAX]; FMUL m32 [EAX]; FSTP m32 [EAX].
        let mut mapped = image(&[0xd9, 0x00, 0xd8, 0x08, 0xd9, 0x18]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let address = 0x7fff_ee00u32;
        cpu.state.eax = address;
        cpu.memory.write_u32(address, 2.0f32.to_bits()).unwrap();
        assert_eq!(cpu.run(&mut mapped, 3).unwrap(), StopReason::StepLimit);
        assert_eq!(f32::from_bits(cpu.memory.read_u32(address).unwrap()), 4.0);
        assert_eq!(cpu.state.eip, 0x0040_1006);
    }

    #[test]
    fn fs_override_applies_to_movs_source_but_not_es_destination() {
        let mut mapped = image(&[0x64, 0xa4]); // movsb fs:[esi] -> es:[edi]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let source_offset = 0x120u32;
        let destination = 0x7fff_ee00u32;
        cpu.memory
            .write_slice(cpu.state.fs_base + source_offset, &[0x5a])
            .unwrap();
        cpu.memory.write_slice(destination, &[0]).unwrap();
        cpu.state.esi = source_offset;
        cpu.state.edi = destination;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_slice(destination, 1).unwrap(), &[0x5a]);
        assert_eq!(cpu.state.esi, source_offset + 1);
        assert_eq!(cpu.state.edi, destination + 1);
        assert_eq!(cpu.state.eip, 0x0040_1002);
    }

    #[test]
    fn x87_fimul_dword_integer_uses_signed_memory_operand() {
        // FLD m32real; FIMUL m32int; FSTP m32real.
        let mut mapped = image(&[0xd9, 0x00, 0xda, 0x08, 0xd9, 0x18]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let address = 0x7fff_ee00u32;
        cpu.state.eax = address;
        cpu.memory.write_u32(address, 1.5f32.to_bits()).unwrap();
        cpu.memory.write_u32(address + 4, 4).unwrap();

        assert_eq!(cpu.run(&mut mapped, 3).unwrap(), StopReason::StepLimit);
        assert_eq!(f32::from_bits(cpu.memory.read_u32(address).unwrap()), 6.0);
        assert_eq!(cpu.state.eip, 0x0040_1006);
    }

    #[test]
    fn x87_fistp_obeys_control_word_rounding_mode() {
        // FLD m32real; FISTP m32int.
        let mut mapped = image(&[0xd9, 0x00, 0xdb, 0x18]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let address = 0x7fff_ee00u32;
        cpu.state.eax = address;
        cpu.memory.write_u32(address, 1.5f32.to_bits()).unwrap();
        cpu.memory.write_u32(address + 4, 0).unwrap();

        // RC=01: round toward -infinity. 1.5 becomes 1.
        cpu.fpu.control_word = (cpu.fpu.control_word & !(3 << 10)) | (1 << 10);
        assert_eq!(cpu.run(&mut mapped, 2).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_u32(address).unwrap(), 1);
        assert_eq!(cpu.fpu.depth, 0);
        assert_eq!(cpu.state.eip, 0x0040_1004);
    }

    #[test]
    fn operand_override_near_call_and_ret_use_cs_relative_ip_words() {
        let mut mapped = image(&[
            0x66, 0xe8, 0x01, 0x00, // call rel16 to offset 0x1005
            0x90,                   // return address at 0x1004
            0x66, 0xc3,             // ret16 at 0x1005
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs_base = 0x0040_0000;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 0x0040_1005);
        assert_eq!(cpu.state.esp, 0x7fff_effe);
        assert_eq!(cpu.memory.read_slice(cpu.state.esp, 2).unwrap(), &[0x04, 0x10]);

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 0x0040_1004);
        assert_eq!(cpu.state.esp, 0x7fff_f000);
    }

    #[test]
    fn operand_override_near_jcc_uses_16_bit_ip_wrap_with_cs_base() {
        let mut mapped = image(&[
            0x66, 0x0f, 0x84, 0x01, 0x00, // jz rel16 +1
            0x90,                         // fallthrough
            0x90,                         // branch target
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs_base = 0x0040_0000;
        cpu.state.eflags |= FLAG_ZF;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 0x0040_1006);
    }

    #[test]
    fn x87_tag_word_tracks_valid_zero_special_and_empty_registers() {
        let mut fpu = FpuState::default();
        assert_eq!(fpu.tag_word(), 0xffff);
        fpu.push(0.0).unwrap();
        fpu.push(1.25).unwrap();
        fpu.push(f64::INFINITY).unwrap();
        let expected = (FpuTag::Special as u16) << 10
            | (FpuTag::Valid as u16) << 12
            | (FpuTag::Zero as u16) << 14
            | 0x03ff;
        assert_eq!(fpu.tag_word(), expected);
        assert_eq!(fpu.pop().unwrap(), f64::INFINITY);
        assert_eq!(fpu.tags[usize::from((fpu.top + 7) & 7)], FpuTag::Empty);
        assert_eq!(fpu.tag_word() & 3, FpuTag::Empty as u16);
    }

    #[test]
    fn x86_reference_vectors_match_guest_state() {
        const VECTORS: &str = include_str!("../tests/x86_reference_vectors.tsv");
        for (line_number, line) in VECTORS.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<_> = line.split('|').collect();
            assert_eq!(fields.len(), 10, "bad vector at line {}", line_number + 1);
            let parse = |index: usize| {
                u32::from_str_radix(fields[index], 16)
                    .unwrap_or_else(|_| panic!("bad hex field {} on vector line {}", index, line_number + 1))
            };
            assert!(
                !fields[1].is_empty() && fields[1].is_ascii() && fields[1].len() % 2 == 0,
                "instruction bytes must be non-empty, ASCII and even-length on vector line {}",
                line_number + 1
            );
            let bytes: Vec<u8> = fields[1]
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| {
                    let hex = std::str::from_utf8(pair).expect("ASCII hex");
                    u8::from_str_radix(hex, 16)
                        .unwrap_or_else(|_| panic!("bad instruction byte on vector line {}", line_number + 1))
                })
                .collect();
            assert!(!bytes.is_empty(), "empty instruction vector {}", fields[0]);
            let mut mapped = image(&bytes);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            cpu.state.eax = parse(2);
            cpu.state.ecx = parse(3);
            cpu.state.edx = parse(4);
            cpu.state.eflags = parse(5) | 0x2;
            assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit, "{}", fields[0]);
            assert_eq!(cpu.state.eax, parse(6), "{}: EAX", fields[0]);
            assert_eq!(cpu.state.eip, parse(7), "{}: EIP", fields[0]);
            assert_eq!(cpu.state.eflags & parse(8), parse(9), "{}: EFLAGS", fields[0]);
        }
    }

    #[test]
    fn descriptor_decode_honours_base_limit_granularity_and_access() {
        let descriptor = SegmentDescriptor::decode([
            0xff, 0xff, 0x00, 0x00, 0x34, 0x9a, 0xcf, 0x12,
        ]);
        assert_eq!(descriptor.base, 0x1234_0000);
        assert_eq!(descriptor.effective_limit, 0xffff_ffff);
        assert!(descriptor.present());
        assert_eq!(descriptor.dpl(), 0);
        assert!(descriptor.is_code_or_data());
        assert!(descriptor.executable());
        assert!(descriptor.readable());
        assert!(descriptor.default_32_bit());
    }

    #[test]
    fn descriptor_table_register_round_trips_six_byte_pseudodescriptor() {
        let register = DescriptorTableRegister { base: 0x1234_5678, limit: 0x03ff };
        assert_eq!(
            DescriptorTableRegister::decode(register.encode()),
            register
        );
    }

    #[test]
    fn x87_stack_fault_sets_invalid_and_stack_fault_status_bits() {
        let mut fpu = FpuState::default();
        for value in 0..8 {
            fpu.push(value as f64).unwrap();
        }
        assert!(fpu.push(9.0).is_err());
        assert_ne!(fpu.status_word & (1 << 0), 0);
        assert_ne!(fpu.status_word & (1 << 6), 0);
        assert_ne!(fpu.status_word & (1 << 9), 0);

        let mut empty = FpuState::default();
        assert!(empty.pop().is_err());
        assert_ne!(empty.status_word & (1 << 0), 0);
        assert_ne!(empty.status_word & (1 << 6), 0);
        assert_eq!(empty.status_word & (1 << 9), 0);
    }

    #[test]
    fn x87_fninit_resets_control_status_top_and_tags() {
        let mut mapped = image(&[0xdb, 0xe3]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.fpu.push(2.0).unwrap();
        cpu.fpu.control_word = 0x027f;
        cpu.fpu.status_word |= 0x00ff;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.fpu.control_word, 0x037f);
        assert_eq!(cpu.fpu.status_word, 0);
        assert_eq!(cpu.fpu.depth, 0);
        assert_eq!(cpu.fpu.tag_word(), 0xffff);
    }

    #[test]
    fn x87_fnstsw_ax_and_fnclex_update_expected_state() {
        let mut mapped = image(&[0xdf, 0xe0, 0xdb, 0xe2]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_0000;
        cpu.fpu.status_word = 0x00ff;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_00ff);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.fpu.status_word & 0x00ff, 0);
    }

    #[test]
    fn sgdt_and_sidt_store_six_byte_table_registers() {
        let mut mapped = image(&[
            0x0f, 0x01, 0x00, // sgdt [eax]
            0x0f, 0x01, 0x08, // sidt [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let address = 0x7fff_ee00u32;
        cpu.state.eax = address;
        cpu.gdtr = DescriptorTableRegister { base: 0x1234_5678, limit: 0x03ff };
        cpu.idtr = DescriptorTableRegister { base: 0x8765_4321, limit: 0x07ff };

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_slice(address, 6).unwrap(), &[0xff, 0x03, 0x78, 0x56, 0x34, 0x12]);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_slice(address, 6).unwrap(), &[0xff, 0x07, 0x21, 0x43, 0x65, 0x87]);
    }

    #[test]
    fn lgdt_and_lidt_fail_closed_as_privileged_operations() {
        let mut mapped = image(&[0x0f, 0x01, 0x10]); // lgdt [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("#GP"));
        assert!(error.contains("LGDT"));
    }

    #[test]
    fn smsw_reports_low_cr0_word() {
        let mut mapped = image(&[0x0f, 0x01, 0xe0]); // smsw eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xabcd_0000;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xabcd_0011);
    }

    #[test]
    fn segment_load_validation_checks_null_present_type_and_privilege() {
        let data = SegmentDescriptor::decode([0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        let ring3_data = SegmentDescriptor::decode([0xff, 0xff, 0, 0, 0, 0xf2, 0xcf, 0]);
        let code = SegmentDescriptor::decode([0xff, 0xff, 0, 0, 0, 0xfa, 0xcf, 0]);

        assert!(validate_segment_load(0, data, 3, SegmentLoadKind::Data).is_ok());
        assert!(validate_segment_load(0, data, 3, SegmentLoadKind::Stack).is_err());
        assert!(validate_segment_load(0x23, ring3_data, 3, SegmentLoadKind::Stack).is_ok());
        assert!(validate_segment_load(0x1b, ring3_data, 3, SegmentLoadKind::Data).is_ok());
        assert!(validate_segment_load(0x1b, code, 3, SegmentLoadKind::Code).is_ok());
        assert!(validate_segment_load(0x0b, data, 3, SegmentLoadKind::Code).is_err());
    }

    #[test]
    fn segment_cache_checks_limit_permissions_and_linear_base() {
        let mut cache = SegmentCache::flat_data(0x10);
        cache.descriptor.base = 0x1000;
        cache.descriptor.effective_limit = 0x0fff;
        assert_eq!(cache.check(0x20, 4, false, false).unwrap(), 0x1020);
        assert!(cache.check(0x0fff, 2, false, false).is_err());
        assert!(cache.check(0x20, 1, true, false).is_ok());

        let code = SegmentCache::flat_code();
        assert!(code.check(0, 1, true, false).is_err());
        assert!(code.check(0, 1, false, true).is_ok());
    }

    #[test]
    fn modrm_memory_reads_and_writes_use_segment_cache_limits() {
        let mut mapped = image(&[
            0x8b, 0x00, // mov eax,[eax]
            0x89, 0x08, // mov [eax],ecx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ds.descriptor.effective_limit = 0x0fff;
        cpu.state.eax = 0x7fff_ee00;
        cpu.state.ecx = 0x1234_5678;
        let error = cpu.run(&mut mapped, 1).unwrap_err();
        assert!(error.contains("segment limit violation"));
        assert_eq!(cpu.state.eip, 0x0040_1000);
    }

    #[test]
    fn mov_ds_from_gdt_selector_loads_descriptor_cache() {
        let mut mapped = image(&[0x8e, 0xd8]); // mov ds,ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt = 0x7fff_e000u32;
        cpu.gdtr = DescriptorTableRegister { base: gdt, limit: 0x17 };
        // Ring-0 flat writable data descriptor at GDT index 2, selector 0x10.
        cpu.memory.write_slice(gdt + 0x10, &[0xff, 0xff, 0x00, 0x20, 0, 0x92, 0xcf, 0]).unwrap();
        cpu.state.eax = 0x10;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.ds.selector, 0x10);
        assert!(cpu.ds.valid);
        assert_eq!(cpu.ds.descriptor.base, 0x2000);
    }

    #[test]
    fn mov_ds_rejects_selector_outside_gdt_limit() {
        let mut mapped = image(&[0x8e, 0xd8]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_e000, limit: 0x0f };
        cpu.state.eax = 0x10;
        let error = cpu.run(&mut mapped, 1).unwrap_err();
        assert!(error.contains("GDT selector exceeds GDTR limit"));
    }

    #[test]
    fn push_and_pop16_obey_ss_segment_limit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ss.descriptor.effective_limit = 0x100;
        cpu.state.esp = 0x7fff_f000;
        let error = cpu.push16(0x1234).unwrap_err();
        assert!(error.contains("segment limit violation"));
        cpu.state.esp = 0x80;
        assert!(cpu.pop16().is_err());
    }

    #[test]
    fn accumulator_sign_extension_instructions_cover_16_and_32_bit_forms() {
        let mut mapped = image(&[
            0x98,             // CWDE
            0x66, 0x98,       // CBW
            0x99,             // CDQ
            0x66, 0x99,       // CWD
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x0000_8001;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0xffff_8001);
        cpu.state.eax = 0x1234_0080;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_ff80);
        cpu.state.eax = 0x8000_0000;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.edx, u32::MAX);
        cpu.state.eax = 0x0000_8000;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(2), 0xffff);
        assert_eq!(cpu.state.eip, 6);
    }

    #[test]
    fn sahf_lahf_transfer_only_documented_status_flags() {
        let mut mapped = image(&[0x9e, 0x9f]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let preserved = (1 << 9) | (1 << 11) | (1 << 18);
        cpu.state.eflags = 0x2 | preserved;
        cpu.state.eax = 0x0000_d500; // AH = SF|ZF|AF|PF|CF
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eflags & 0xd5, 0xd5);
        assert_eq!(cpu.state.eflags & preserved, preserved);
        cpu.state.eflags = (cpu.state.eflags & !0xd5) | 0x85;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!((cpu.state.eax >> 8) as u8, 0x87); // status bits plus fixed bit 1
        assert_eq!(cpu.state.eip, 2);
    }

    #[test]
    fn shld_shrd_cover_16_and_32_bit_immediate_and_cl_counts() {
        let mut mapped = image(&[
            0x0f, 0xa4, 0xc8, 0x04, // SHLD EAX, ECX, 4
            0x0f, 0xac, 0xd0, 0x04, // SHRD EAX, EDX, 4
            0x66, 0x0f, 0xa5, 0xc8, // SHLD AX, CX, CL
            0x66, 0x0f, 0xad, 0xd0, // SHRD AX, DX, CL
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5678;
        cpu.state.ecx = 0x0000_0004;
        cpu.state.edx = 0x89ab_cdef;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x2345_6788);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0xf234_5678);
        cpu.state.eax = 0x0000_1234;
        cpu.state.ecx = 0x0000_0004;
        cpu.state.edx = 0x0000_abcd;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(0), 0x2340);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(0), 0xd234);
        assert_eq!(cpu.state.eip, 16);
    }

    #[test]
    fn shld_shrd_zero_count_preserves_destination_and_flags() {
        let mut mapped = image(&[0x0f, 0xa4, 0xc8, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5678;
        cpu.state.ecx = 0x8765_4321;
        cpu.state.eflags = 0x202 | FLAG_CF | FLAG_OF | FLAG_ZF;
        let before = cpu.state.eflags;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.state.eflags, before);
    }

    #[test]
    fn setcc_covers_all_conditions_and_preserves_eflags() {
        let mut code = Vec::new();
        for condition in 0u8..16 {
            code.extend_from_slice(&[0x0f, 0x90 + condition, 0xc0]);
        }
        let mut mapped = image(&code);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        for condition in 0u8..16 {
            cpu.state.eflags = 0x202 | FLAG_CF | FLAG_ZF | FLAG_SF | FLAG_OF | FLAG_PF;
            let before = cpu.state.eflags;
            let expected = u8::from(cpu.condition(condition));
            assert_eq!(cpu.step(&mut mapped).unwrap(), None);
            assert_eq!(cpu.read_reg8(0), expected);
            assert_eq!(cpu.state.eflags, before);
        }
        assert_eq!(cpu.state.eip, 48);
    }

    #[test]
    fn bsf_bsr_find_bit_indices_and_preserve_destination_on_zero() {
        let mut mapped = image(&[
            0x0f, 0xbc, 0xc1, // BSF EAX, ECX
            0x0f, 0xbd, 0xc2, // BSR EAX, EDX
            0x66, 0x0f, 0xbc, 0xc3, // BSF AX, BX
            0x0f, 0xbd, 0xc1, // BSR EAX, ECX (zero)
            0x66, 0x0f, 0xbd, 0xc3, // BSR AX, BX
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0xdead_beef;
        cpu.state.ecx = 0x0000_0080;
        cpu.state.edx = 0x8000_0001;
        cpu.state.ebx = 0x0100;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 7);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 31);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(0), 8);
        cpu.state.eax = 0x1234_5678;
        cpu.state.ecx = 0;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(0), 8);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eip, 17);
    }

    #[test]
    fn decimal_adjust_instructions_update_accumulator_and_documented_flags() {
        let mut mapped = image(&[
            0x27,       // DAA
            0x2f,       // DAS
            0x37,       // AAA
            0x3f,       // AAS
            0xd4, 0x0a, // AAM 10
            0xd5, 0x0a, // AAD 10
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        cpu.state.eax = 0x0000_0009;
        cpu.state.eflags = 0x202;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u8, 0x09);
        assert_eq!(cpu.state.eflags & FLAG_AF, 0);
        assert_eq!(cpu.state.eflags & FLAG_CF, 0);

        cpu.state.eax = 0x0000_0010;
        cpu.state.eflags = 0x202 | FLAG_AF;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u8, 0x0a);
        assert_eq!(cpu.state.eflags & FLAG_AF, FLAG_AF);

        cpu.state.eax = 0x0000_000a;
        cpu.state.eflags = 0x202;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u16, 0x0100);
        assert_eq!(cpu.state.eflags & (FLAG_AF | FLAG_CF), FLAG_AF | FLAG_CF);

        cpu.state.eax = 0x0000_0100;
        cpu.state.eflags = 0x202 | FLAG_AF;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u16, 0xff0a);

        cpu.state.eax = 0x0000_0063;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u16, 0x0909);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u16, 0x0063);
        assert_eq!(cpu.state.eip, 8);
    }

    #[test]
    fn daa_das_apply_high_digit_adjust_and_carry() {
        let mut mapped = image(&[0x27, 0x2f]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        cpu.state.eax = 0x9a;
        cpu.state.eflags = 0x202;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u8, 0x00);
        assert_ne!(cpu.state.eflags & FLAG_CF, 0);
        assert_ne!(cpu.state.eflags & FLAG_AF, 0);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);

        cpu.state.eax = 0x00;
        cpu.state.eflags = 0x202 | FLAG_CF | FLAG_AF;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u8, 0x9a);
        assert_ne!(cpu.state.eflags & FLAG_CF, 0);
        assert_ne!(cpu.state.eflags & FLAG_AF, 0);
    }

    #[test]
    fn aam_zero_radix_raises_guest_divide_error() {
        let mut mapped = image(&[0xd4, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::DivideError));
        assert_eq!(cpu.state.eip, 0);
    }

    #[test]
    fn pusha_popa_round_trip_16_and_32_bit_register_sets() {
        let mut mapped = image(&[
            0x60,       // PUSHAD
            0x61,       // POPAD
            0x66, 0x60, // PUSHA
            0x66, 0x61, // POPA
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1111_0001;
        cpu.state.ecx = 0x2222_0002;
        cpu.state.edx = 0x3333_0003;
        cpu.state.ebx = 0x4444_0004;
        cpu.state.ebp = 0x5555_0005;
        cpu.state.esi = 0x6666_0006;
        cpu.state.edi = 0x7777_0007;
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp - 32);
        cpu.state.eax = 0;
        cpu.state.ecx = 0;
        cpu.state.edx = 0;
        cpu.state.ebx = 0;
        cpu.state.ebp = 0;
        cpu.state.esi = 0;
        cpu.state.edi = 0;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eax, 0x1111_0001);
        assert_eq!(cpu.state.ecx, 0x2222_0002);
        assert_eq!(cpu.state.edx, 0x3333_0003);
        assert_eq!(cpu.state.ebx, 0x4444_0004);
        assert_eq!(cpu.state.ebp, 0x5555_0005);
        assert_eq!(cpu.state.esi, 0x6666_0006);
        assert_eq!(cpu.state.edi, 0x7777_0007);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp - 16);
        cpu.write_reg16(0, 0);
        cpu.write_reg16(1, 0);
        cpu.write_reg16(2, 0);
        cpu.write_reg16(3, 0);
        cpu.write_reg16(5, 0);
        cpu.write_reg16(6, 0);
        cpu.write_reg16(7, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.read_reg16(0), 0x0001);
        assert_eq!(cpu.read_reg16(1), 0x0002);
        assert_eq!(cpu.read_reg16(2), 0x0003);
        assert_eq!(cpu.read_reg16(3), 0x0004);
        assert_eq!(cpu.read_reg16(5), 0x0005);
        assert_eq!(cpu.read_reg16(6), 0x0006);
        assert_eq!(cpu.read_reg16(7), 0x0007);
        assert_eq!(cpu.state.eip, 6);
    }

    #[test]
    fn legacy_segment_push_pop_supports_operand_size_and_ss_load() {
        let mut mapped = image(&[
            0x06,             // push es (dword)
            0x07,             // pop es (dword)
            0x66, 0x16,       // push ss (word)
            0x66, 0x17,       // pop ss (word)
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let data_descriptor = [0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0];
        cpu.memory.write_slice(gdt_base + 0x10, &data_descriptor).unwrap();
        let original_esp = cpu.state.esp;
        cpu.es.selector = 0x10;
        cpu.ss.selector = 0x10;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp - 4);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0x10);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.es.selector, 0x10);
        assert_eq!(cpu.state.esp, original_esp);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp - 2);
        assert_eq!(cpu.memory.read_u16(cpu.state.esp).unwrap(), 0x10);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.ss.selector, 0x10);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eip, 6);
    }

    #[test]
    fn push_pop_fs_gs_honor_operand_size_and_restore_stack() {
        let mut mapped = image(&[
            0x0f, 0xa0,       // push fs (dword)
            0x0f, 0xa9,       // pop gs (dword)
            0x66, 0x0f, 0xa8, // push gs (word)
            0x66, 0x0f, 0xa1, // pop fs (word)
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x17 };
        cpu.memory.write_slice(0x7fff_ec10, &[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]).unwrap();
        let data = SegmentDescriptor::decode([0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cpu.fs = SegmentCache { selector: 0x10, descriptor: data, valid: true };
        cpu.gs = SegmentCache { selector: 0, descriptor: SegmentDescriptor::decode([0; 8]), valid: false };
        let original_esp = cpu.state.esp;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp - 4);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0x10);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.gs.selector, 0x10);
        assert_eq!(cpu.state.esp, original_esp);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, original_esp - 2);
        assert_eq!(cpu.memory.read_u16(cpu.state.esp).unwrap(), 0x10);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.fs.selector, 0x10);
        assert_eq!(cpu.state.esp, original_esp);
        assert_eq!(cpu.state.eip, 10);
    }

    #[test]
    fn carry_and_direction_flag_instructions_update_only_their_flag() {
        let mut mapped = image(&[0xf5, 0xf8, 0xf9, 0xfc, 0xfd]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags = 0x0020_0002 | FLAG_CF | (1 << 9) | (1 << 10);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // CMC
        assert_eq!(cpu.state.eflags & FLAG_CF, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // CLC
        assert_eq!(cpu.state.eflags & FLAG_CF, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // STC
        assert_ne!(cpu.state.eflags & FLAG_CF, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // CLD
        assert_eq!(cpu.state.eflags & (1 << 10), 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // STD
        assert_ne!(cpu.state.eflags & (1 << 10), 0);
    }

    #[test]
    fn cli_and_sti_require_cpl_not_to_exceed_iopl() {
        let mut mapped = image(&[0xfa, 0xfb]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags = 0x2 | (1 << 9); // CPL 0, IOPL 0
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // CLI
        assert_eq!(cpu.state.eflags & (1 << 9), 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // STI
        assert_ne!(cpu.state.eflags & (1 << 9), 0);

        let mut mapped = image(&[0xfa]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = 3;
        cpu.cs.descriptor.access = (cpu.cs.descriptor.access & !0x60) | 0x60;
        cpu.ss.selector = 3;
        cpu.ss.descriptor.access = (cpu.ss.descriptor.access & !0x60) | 0x60;
        cpu.state.eflags = 0x2 | (1 << 9); // CPL 3, IOPL 0
        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(cpu.state.eflags & (1 << 9), 1 << 9);
    }

    #[test]
    fn segment_override_prefix_is_ignored_by_nop() {
        let mut mapped = image(&[0x64, 0x90]); // FS: NOP
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, 2);
    }

    #[test]
    fn unsupported_segment_override_is_not_silently_ignored() {
        let mut mapped = image(&[0x26, 0x8b, 0x00]); // ES override MOV EAX,[EAX]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment override"));
    }

    #[test]
    fn popad_and_ret_imm_use_segment_checked_stack_reads() {
        let mut mapped = image(&[0x61, 0xc2, 0x04, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ss.descriptor.effective_limit = 0x100;
        cpu.state.esp = 0x7fff_f000;
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment limit violation"));

        let mut mapped = image(&[0xc2, 0x04, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ss.descriptor.effective_limit = 0x100;
        cpu.state.esp = 0x7fff_f000;
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment limit violation"));
    }

    #[test]
    fn ret16_target_uses_cs_cache_limit_and_base() {
        let mut mapped = image(&[0x66, 0xc3]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.descriptor.base = 0x0040_0000;
        cpu.cs.descriptor.effective_limit = 0x100;
        cpu.state.esp = 0x7fff_e000;
        cpu.memory.write_slice(0x7fff_e000, &0x200u16.to_le_bytes()).unwrap();
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment limit violation"));
    }

    #[test]
    fn segment_override_selects_es_cache_for_modrm_access() {
        let mut mapped = image(&[0x26, 0x8b, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.es.descriptor.effective_limit = 0x10;
        cpu.ds.descriptor.effective_limit = 0xffff;
        cpu.state.eax = 0x20;
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment limit violation"));
    }

    #[test]
    fn ebp_based_modrm_defaults_to_ss_segment() {
        let mut mapped = image(&[0x8b, 0x45, 0x00]); // mov eax,[ebp]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ss.descriptor.effective_limit = 0x10;
        cpu.ds.descriptor.effective_limit = 0xffff;
        cpu.state.ebp = 0x20;
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment limit violation"));
    }

    #[test]
    fn address_size_override_decodes_16_bit_bx_si_and_bp_forms() {
        let mut mapped = image(&[0x67, 0x8b, 0x00]); // mov eax,[bx+si]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.write_reg16(3, 0x100);
        cpu.write_reg16(6, 0x20);
        cpu.memory.write_u32(0x120, 0x1234_5678).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_5678);

        let mut mapped = image(&[0x67, 0x8b, 0x46, 0x00]); // mov eax,[bp+0]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ss.descriptor.effective_limit = 0x100;
        cpu.ds.descriptor.effective_limit = 0xffff;
        cpu.write_reg16(5, 0x120);
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("segment limit violation"));
    }

    #[test]
    fn address_size_override_direct_disp16_uses_ds_not_ss() {
        let mut mapped = image(&[0x67, 0x8b, 0x06, 0x20, 0x00]); // mov eax,[0x20]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ds.descriptor.effective_limit = 0x100;
        cpu.ss.descriptor.effective_limit = 0x10;
        cpu.memory.write_u32(0x20, 0xaabb_ccdd).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0xaabb_ccdd);
    }

    #[test]
    fn far_code_selector_resolution_checks_gdt_and_code_type() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt = 0x7fff_e000;
        cpu.gdtr = DescriptorTableRegister { base: gdt, limit: 0x17 };
        cpu.memory.write_slice(gdt + 0x10, &[0xff, 0xff, 0x00, 0x20, 0, 0x9a, 0xcf, 0]).unwrap();
        let cache = cpu.resolve_code_segment(0x10, &mut mapped).unwrap();
        assert_eq!(cache.selector, 0x10);
        assert!(cache.descriptor.executable());

        let data = [0xff, 0xff, 0x00, 0x20, 0, 0x92, 0xcf, 0];
        cpu.memory.write_slice(gdt + 0x10, &data).unwrap();
        assert!(cpu.resolve_code_segment(0x10, &mut mapped).is_err());
    }

    #[test]
    fn far_jmp_and_call_load_validated_code_segment() {
        let gdt = 0x7fff_e000;
        let descriptor = [0xff, 0xff, 0x00, 0x20, 0, 0x9a, 0xcf, 0];

        let mut mapped = image(&[0xea, 0x20, 0x00, 0x00, 0x00, 0x10, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt, limit: 0x17 };
        cpu.memory.write_slice(gdt + 0x10, &descriptor).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x10);
        assert_eq!(cpu.state.eip, 0x2020);

        let mut mapped = image(&[0x9a, 0x20, 0x00, 0x00, 0x00, 0x10, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt, limit: 0x17 };
        cpu.memory.write_slice(gdt + 0x10, &descriptor).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x10);
        assert_eq!(cpu.state.eip, 0x2020);
        assert_eq!(cpu.pop32().unwrap(), 0x0040_1007);
        assert_eq!(cpu.pop16().unwrap(), 0x08);
    }

    #[test]
    fn far_return_rejects_non_code_selector() {
        let mut mapped = image(&[0xcb]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt = 0x7fff_e000;
        cpu.gdtr = DescriptorTableRegister { base: gdt, limit: 0x17 };
        cpu.memory.write_slice(gdt + 0x10, &[0xff, 0xff, 0x00, 0x20, 0, 0x92, 0xcf, 0]).unwrap();
        cpu.memory.write_u32(cpu.state.esp, 0x20).unwrap();
        cpu.memory.write_slice(cpu.state.esp + 4, &0x10u16.to_le_bytes()).unwrap();
        let error = cpu.step(&mut mapped).unwrap_err();
        assert!(error.contains("CS requires executable code segment"));
    }

    #[test]
    fn expand_down_data_segment_rejects_lower_bound_and_accepts_upper_range() {
        let descriptor = SegmentDescriptor::decode([0xff, 0x0f, 0, 0, 0, 0x96, 0x00, 0]);
        let cache = SegmentCache { selector: 0x10, descriptor, valid: true };
        assert!(cache.check(0x0fff, 1, false, false).is_err());
        assert!(cache.check(0x1000, 1, false, false).is_ok());
        assert!(cache.check(0x1_0000, 1, false, false).is_err());
    }

    #[test]
    fn segment_load_sets_descriptor_accessed_bit_in_gdt() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt = 0x7fff_e000;
        cpu.gdtr = DescriptorTableRegister { base: gdt, limit: 0x17 };
        cpu.memory.write_slice(gdt + 0x10, &[0xff, 0xff, 0, 0x20, 0, 0x92, 0xcf, 0]).unwrap();
        cpu.load_segment(3, 0x10, &mut mapped).unwrap();
        assert_eq!(cpu.memory.read_slice(gdt + 0x15, 1).unwrap()[0] & 1, 1);
    }

    #[test]
    fn x87_environment_store_and_load_preserve_control_status_and_tags() {
        let mut mapped = image(&[
            0xd9, 0x30, // fnstenv [eax]
            0xd9, 0x20, // fldenv [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.fpu.control_word = 0x027f;
        cpu.fpu.status_word = 0x3800;
        cpu.fpu.push(2.5).unwrap();
        let expected_tag = cpu.fpu.tag_word();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.fpu.control_word & 0x003f, 0x003f);
        cpu.fpu.control_word = 0;
        cpu.fpu.status_word = 0;
        cpu.fpu.tags = [FpuTag::Empty; 8];
        cpu.fpu.depth = 0;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.fpu.control_word, 0x027f);
        assert_eq!(cpu.fpu.status_word, 0x3800);
        assert_eq!(cpu.fpu.tag_word(), expected_tag);
    }

    #[test]
    fn x87_environment_16_bit_layout_is_fourteen_bytes() {
        let mut fpu = FpuState::default();
        fpu.control_word = 0x027f;
        fpu.status_word = 0x1800;
        fpu.push(1.0).unwrap();
        let bytes = fpu.encode_environment(true);
        assert_eq!(bytes.len(), 14);
        let mut restored = FpuState::default();
        restored.decode_environment(&bytes, true).unwrap();
        assert_eq!(restored.control_word, fpu.control_word);
        assert_eq!(restored.status_word, fpu.status_word);
        assert_eq!(restored.tag_word(), fpu.tag_word());
    }

    #[test]
    fn x87_extended80_round_trips_representable_values() {
        for value in [0.0, -0.0, 1.0, -2.5, 12345.125, f64::INFINITY] {
            let encoded = FpuState::encode_extended80(value);
            let decoded = FpuState::decode_extended80(encoded);
            assert_eq!(decoded, value);
        }
    }

    #[test]
    fn x87_fld_fstp_extended80_memory_forms() {
        let mut mapped = image(&[
            0xdb, 0x28, // fld tbyte [eax]
            0xdb, 0x38, // fstp tbyte [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        let encoded = FpuState::encode_extended80(3.25);
        cpu.memory.write_slice(0x7fff_ee00, &encoded).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.fpu.get(0).unwrap(), 3.25);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.memory.read_slice(0x7fff_ee00, 10).unwrap(), &encoded);
        assert_eq!(cpu.fpu.depth, 0);
    }

    #[test]
    fn x87_environment_round_trips_instruction_and_data_pointers() {
        let mut fpu = FpuState::default();
        fpu.instruction_pointer = 0x1234_5678;
        fpu.instruction_selector = 0x08;
        fpu.opcode = 0x0234;
        fpu.data_pointer = 0x8765_4321;
        fpu.data_selector = 0x10;
        let bytes = fpu.encode_environment(false);
        let mut restored = FpuState::default();
        restored.decode_environment(&bytes, false).unwrap();
        assert_eq!(restored.instruction_pointer, fpu.instruction_pointer);
        assert_eq!(restored.instruction_selector, fpu.instruction_selector);
        assert_eq!(restored.opcode, fpu.opcode);
        assert_eq!(restored.data_pointer, fpu.data_pointer);
        assert_eq!(restored.data_selector, fpu.data_selector);
    }

    #[test]
    fn x87_environment_16_bit_layout_preserves_full_code_selector() {
        let mut fpu = FpuState::default();
        fpu.instruction_selector = 0x002b;
        fpu.opcode = 0x0234;
        let bytes = fpu.encode_environment(true);
        let mut restored = FpuState::default();
        restored.decode_environment(&bytes, true).unwrap();
        assert_eq!(restored.instruction_selector, 0x002b);
        assert_eq!(restored.opcode, 0);
    }

    #[test]
    fn x87_packed_bcd_load_store_round_trips_signed_value() {
        let mut mapped = image(&[0xdf, 0x20, 0xdf, 0x30]); // fbld [eax]; fbstp [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        let encoded = FpuState::encode_packed_bcd(-123_456_789.0);
        cpu.memory.write_slice(0x7fff_ee00, &encoded).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.fpu.get(0).unwrap(), -123_456_789.0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.memory.read_slice(0x7fff_ee00, 10).unwrap(), &encoded);
        assert_eq!(cpu.fpu.depth, 0);
    }

    #[test]
    fn x87_packed_bcd_rejects_invalid_digits_instead_of_silently_coercing() {
        let mut bytes = [0u8; 10];
        bytes[0] = 0xfa;
        assert!(FpuState::decode_packed_bcd(bytes).unwrap_err().contains("invalid packed-BCD digit"));
    }

    #[test]
    fn x87_packed_bcd_rejects_overflow_and_non_finite_store() {
        assert!(FpuState::encode_packed_bcd(1.0e18).unwrap_err().contains("overflow"));
        assert!(FpuState::encode_packed_bcd(f64::INFINITY).is_err());
        assert!(FpuState::encode_packed_bcd(f64::NAN).is_err());
    }

    #[test]
    fn movzx_and_movsx_extend_byte_and_word_operands() {
        let mut mapped = image(&[
            0x0f, 0xb6, 0xc1, // movzx eax, cl
            0x0f, 0xbe, 0xc1, // movsx eax, cl
            0x66, 0x0f, 0xb7, 0xc2, // movzx ax, dx
            0x66, 0x0f, 0xbf, 0xc2, // movsx ax, dx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ecx = 0x0000_0080;
        cpu.state.edx = 0x0000_8001;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x80);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0xffff_ff80);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax & 0xffff, 0x8001);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax & 0xffff, 0xffff_8001);
    }

    #[test]
    fn movzx_and_movsx_read_memory_operands() {
        let mut mapped = image(&[
            0x0f, 0xb6, 0x00, // movzx eax, byte [eax]
            0x0f, 0xbf, 0x08, // movsx ecx, word [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.memory.write_slice(0x7fff_ee00, &[0x80, 0x80]).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x80);
        cpu.state.eax = 0x7fff_ee00;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ecx, 0xffff_8080);
    }

    #[test]
    fn lfs_and_lgs_load_offset_and_segment_selector() {
        let mut mapped = image(&[
            0x0f, 0xb4, 0x08, // lfs ecx, [eax]
            0x0f, 0xb5, 0x10, // lgs edx, [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        // GDT descriptor at selector 0x18: present writable data segment, base 0, 4GiB.
        let descriptor = [0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0];
        cpu.memory.write_slice(0x7fff_ee20, &[0x78, 0x56, 0x34, 0x12, 0x18, 0x00]).unwrap();
        cpu.memory.write_slice(0x7fff_ee28, &[0xef, 0xcd, 0xab, 0x90, 0x18, 0x00]).unwrap();
        // Point GDTR at a mapped guest buffer containing selector 0x18 descriptor.
        cpu.gdtr = DescriptorTableRegister { limit: 0x27, base: 0x7fff_ed00 };
        cpu.memory.write_slice(0x7fff_ed18, &descriptor).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ecx, 0x1234_5678);
        assert_eq!(cpu.fs.selector, 0x18);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.edx, 0x90ab_cdef);
        assert_eq!(cpu.gs.selector, 0x18);
    }

    #[test]
    fn lss_loads_stack_pointer_and_stack_segment_from_far_pointer() {
        let mut mapped = image(&[0x0f, 0xb2, 0x18]); // lss ebx, [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.gdtr = DescriptorTableRegister { limit: 0x27, base: 0x7fff_ed00 };
        cpu.memory.write_slice(0x7fff_ed18, &[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]).unwrap();
        cpu.memory.write_slice(0x7fff_ee00, &[0x00, 0xf0, 0xff, 0x7f, 0x18, 0x00]).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ebx, 0x7fff_f000);
        assert_eq!(cpu.ss.selector, 0x18);
    }

    #[test]
    fn sgdt_sidt_store_24_bit_base_with_operand_override() {
        let mut mapped = image(&[
            0x66, 0x0f, 0x01, 0x00, // sgdt [eax]
            0x66, 0x0f, 0x01, 0x08, // sidt [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.gdtr = DescriptorTableRegister { limit: 0x1234, base: 0xabcd_5678 };
        cpu.idtr = DescriptorTableRegister { limit: 0x4321, base: 0x9876_5432 };
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.memory.read_slice(0x7fff_ee00, 5).unwrap(), &[0x34, 0x12, 0x78, 0x56, 0xcd]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.memory.read_slice(0x7fff_ee00, 5).unwrap(), &[0x21, 0x43, 0x32, 0x54, 0x76]);
    }

    #[test]
    fn lldt_loads_gdt_ldt_descriptor_and_sldt_stores_selector() {
        let mut mapped = image(&[
            0x0f, 0x00, 0xd0, // lldt ax
            0x0f, 0x00, 0xc0, // sldt ax
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        // LDT descriptor: base=0x7fff_e000, limit=0x00ff, type=2, S=0, present.
        cpu.memory.write_slice(0x7fff_ed18, &[0xff, 0x00, 0x00, 0xe0, 0xff, 0x82, 0x00, 0x7f]).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert!(cpu.ldtr.valid);
        assert_eq!(cpu.ldtr.selector, 0x18);
        assert_eq!(cpu.ldtr.base, 0x7fff_e000);
        assert_eq!(cpu.ldtr.limit, 0x00ff);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u16, 0x18);
    }

    #[test]
    fn lldt_preserves_granular_20_bit_limit() {
        let mut mapped = image(&[0x0f, 0x00, 0xd0]); // lldt ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        // Granularity=1, raw limit=0x12345 => effective limit 0x12345fff.
        cpu.memory.write_slice(0x7fff_ed18, &[0x45, 0x23, 0x00, 0xe0, 0xff, 0x82, 0x91, 0x7f]).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.ldtr.limit, 0x1234_5fff);
    }

    #[test]
    fn lldt_null_selector_invalidates_ldtr() {
        let mut mapped = image(&[0x0f, 0x00, 0xd0]); // lldt ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ldtr = LocalDescriptorTableRegister { selector: 0x18, base: 0x1234, limit: 0xff, valid: true };
        cpu.state.eax = 0;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert!(!cpu.ldtr.valid);
        assert_eq!(cpu.ldtr.selector, 0);
    }

    #[test]
    fn data_segment_load_resolves_descriptor_from_ldt() {
        let mut mapped = image(&[0x8e, 0xd8]); // mov ds, ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x000c; // TI=1, RPL=0, LDT index 1
        cpu.ldtr = LocalDescriptorTableRegister { selector: 0x18, base: 0x7fff_ed00, limit: 0x0f, valid: true };
        cpu.memory.write_slice(0x7fff_ed08, &[0xff, 0xff, 0, 0xe0, 0xff, 0x92, 0xcf, 0x7f]).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.ds.selector, 0x000c);
        assert!(cpu.ds.valid);
        assert_eq!(cpu.ds.descriptor.base, 0x7fff_e000);
    }

    #[test]
    fn ltr_loads_available_16_bit_tss_and_marks_descriptor_busy() {
        let mut mapped = image(&[0x0f, 0x00, 0xd8]); // ltr ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0x2c, 0, 0, 0, 0, 0x81, 0, 0x71],
        ).unwrap();
        cpu.state.eax = 0x08;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.tr.selector, 0x08);
        assert_eq!(cpu.tr.base, 0x7100_0000);
        assert_eq!(cpu.tr.limit, 0x2c);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
        assert_eq!(cpu.memory.read_slice(gdt_base + 13, 1).unwrap(), &[0x83]);
    }

    #[test]
    fn ltr_loads_available_32_bit_tss_and_marks_descriptor_busy() {
        let mut mapped = image(&[0x0f, 0x00, 0xd8]); // ltr ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        // Available 32-bit TSS descriptor, base 0x7fff_e000, limit 0x67.
        cpu.memory.write_slice(0x7fff_ed18, &[0x67, 0x00, 0x00, 0xe0, 0xff, 0x89, 0x00, 0x7f]).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert!(cpu.tr.valid);
        assert_eq!(cpu.tr.selector, 0x18);
        assert_eq!(cpu.tr.base, 0x7fff_e000);
        assert_eq!(cpu.tr.limit, 0x67);
        assert_eq!(cpu.memory.read_slice(0x7fff_ed1d, 1).unwrap()[0] & 0x0f, 0x0b);
    }

    #[test]
    fn str_stores_task_register_selector() {
        let mut mapped = image(&[0x0f, 0x00, 0xc0]); // str ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax as u16, 0x28);
    }

    #[test]
    fn lldt_non_present_descriptor_raises_np_and_privileged_checks_raise_gp() {
        let mut mapped = image(&[0x0f, 0x00, 0xd0]); // lldt ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x1f };
        cpu.state.eax = 0x10;
        // LDT system descriptor, present bit clear.
        cpu.memory.write_slice(0x7fff_ed10, &[0xff,0x00,0x00,0xe0,0xff,0x02,0x00,0x7f]).unwrap();
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x10)));
        assert!(!cpu.ldtr.valid);

        let mut user_image = image(&[0x0f, 0x00, 0xd8]); // ltr ax
        let mut user_cpu = Cpu::new(&user_image, 0x7fff_f000).unwrap();
        user_cpu.cs.selector = 0x1b;
        user_cpu.state.eax = 0x18;
        assert!(user_cpu.step_inner_unchecked(&mut user_image, None).is_err());
        assert_eq!(user_cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
        assert!(!user_cpu.tr.valid);
    }

    #[test]
    fn ltr_non_present_tss_raises_np_without_loading_tr() {
        let mut mapped = image(&[0x0f, 0x00, 0xd8]); // ltr ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        // Available 32-bit TSS descriptor with P=0.
        cpu.memory.write_slice(0x7fff_ed18, &[0x67,0x00,0x00,0xe0,0xff,0x09,0x00,0x7f]).unwrap();
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x18)));
        assert!(!cpu.tr.valid);
        assert_eq!(cpu.memory.read_slice(0x7fff_ed1d, 1).unwrap()[0] & 0x0f, 0x09);
    }

    #[test]
    fn ltr_rejects_non_available_tss_descriptor() {
        let mut mapped = image(&[0x0f, 0x00, 0xd8]); // ltr ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ed18, &[0x67, 0x00, 0x00, 0xe0, 0xff, 0x8b, 0x00, 0x7f]).unwrap();
        assert!(cpu.step(&mut mapped).unwrap_err().contains("available"));
    }

    #[test]
    fn lmsw_updates_cr0_protection_bits_without_clearing_pe() {
        let mut mapped = image(&[
            0x0f, 0x01, 0xf0, // lmsw ax
            0x0f, 0x01, 0xf0, // lmsw ax again
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x000e;
        cpu.cr0 = 0x0000_0001;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr0 & 0x0f, 0x0f);
        cpu.state.eax = 0;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr0 & 0x0f, 1);
    }

    #[test]
    fn lmsw_memory_operand_updates_cr0() {
        let mut mapped = image(&[0x0f, 0x01, 0x30]); // lmsw word [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.memory.write_slice(0x7fff_ee00, &[0x06, 0x00]).unwrap();
        cpu.cr0 = 0x0000_0011;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr0 & 0x0f, 0x07);
    }

    #[test]
    fn lar_lsl_load_access_rights_and_effective_limit_from_gdt() {
        let mut mapped = image(&[
            0x0f, 0x02, 0xc1, // lar eax, ecx
            0x0f, 0x03, 0xc2, // lsl eax, edx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ecx = 0x18;
        cpu.state.edx = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        // Present ring-0 writable data descriptor, base 0, granular limit 0x12345fff.
        cpu.memory.write_slice(0x7fff_ed18, &[0x45, 0x23, 0, 0, 0, 0x93, 0xc1, 0]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eax, (0x93 << 8) | (0x0c << 20));
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eax, 0x1234_5fff);
    }

    #[test]
    fn lar_lsl_clear_zf_and_preserve_destination_for_inaccessible_selector() {
        let mut mapped = image(&[0x0f, 0x02, 0xc1]); // lar eax, ecx
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ecx = 0x1b; // RPL 3 against DPL 0
        cpu.state.eax = 0xfeed_beef;
        cpu.state.eflags |= FLAG_ZF;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ed18, &[0xff, 0xff, 0, 0, 0, 0x93, 0xcf, 0]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eax, 0xfeed_beef);
    }

    #[test]
    fn verr_accepts_readable_data_segment_and_verw_requires_writable_data() {
        let mut mapped = image(&[
            0x0f, 0x00, 0xe1, // verr cx
            0x0f, 0x00, 0xe9, // verw cx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ecx = 0x18;
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ed18, &[0xff, 0xff, 0, 0, 0, 0x93, 0xcf, 0]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
    }

    #[test]
    fn verr_verw_clear_zf_for_inaccessible_and_read_only_selectors() {
        let mut mapped = image(&[
            0x0f, 0x00, 0xe1, // verr cx
            0x0f, 0x00, 0xe9, // verw cx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.ecx = 0x1b; // RPL3, descriptor DPL0
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ed18, &[0xff, 0xff, 0, 0, 0, 0x91, 0xcf, 0]); // read-only data
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
        cpu.state.ecx = 0x18;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
    }

    #[test]
    fn clts_clears_task_switched_bit_at_ring_zero() {
        let mut mapped = image(&[0x0f, 0x06]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 |= 1 << 3;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr0 & (1 << 3), 0);
    }

    #[test]
    fn clts_rejects_nonzero_privilege_level() {
        let mut mapped = image(&[0x0f, 0x06]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        cpu.cr0 |= 1 << 3;
        assert!(cpu.step(&mut mapped).unwrap_err().contains("#GP"));
        assert_ne!(cpu.cr0 & (1 << 3), 0);
    }

    #[test]
    fn ud2_enters_invalid_opcode_handler_with_restart_eip() {
        let mut mapped = image(&[0x0f, 0x0b, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 6 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0]);
        let target = mapped.entrypoint_va + 2;
        let gate = [target as u8, (target >> 8) as u8, 8, 0, 0, 0x8e, (target >> 16) as u8, (target >> 24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 6 * 8, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let fault_eip = mapped.entrypoint_va;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 12);
        assert_eq!(cpu.memory.read_u32(old_esp - 4).unwrap(), fault_eip);
    }

    #[test]
    fn privileged_mov_cr_at_cpl3_enters_general_protection_handler() {
        let mut mapped = image(&[0x0f, 0x22, 0xc0]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 13 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff, 0xff, 0, 0, 0, 0xfb, 0xcf, 0]);
        let target = mapped.entrypoint_va + 2;
        let gate = [target as u8, (target >> 8) as u8, 0x0b, 0, 0, 0x8e, (target >> 16) as u8, (target >> 24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 13 * 8, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let fault_eip = mapped.entrypoint_va;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 16);
        assert_eq!(cpu.memory.read_u32(old_esp - 4).unwrap(), 0); // #GP(0)
        assert_eq!(cpu.memory.read_u32(old_esp - 8).unwrap(), fault_eip);
    }

    #[test]
    fn x87_nm_fault_enters_idt_handler_and_preserves_restart_eip() {
        let mut mapped = image(&[0xd9, 0xe8, 0x90]); // fld1; next instruction
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 |= 1 << 3;
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 7 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0]);
        let target = mapped.entrypoint_va + 2;
        let gate = [
            target as u8, (target >> 8) as u8, 0x08, 0,
            0, 0x8e, (target >> 16) as u8, (target >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed00 + 7 * 8, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let fault_eip = mapped.entrypoint_va;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 12);
        assert_eq!(cpu.memory.read_u32(old_esp - 4).unwrap(), fault_eip);
    }

    #[test]
    fn x87_instruction_raises_nm_when_cr0_ts_is_set() {
        let mut mapped = image(&[0xd9, 0xe8]); // fld1
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 |= 1 << 3;
        let before = cpu.fpu.clone();
        assert!(cpu.step(&mut mapped).unwrap_err().contains("#NM"));
        assert_eq!(cpu.fpu, before);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va);
    }

    #[test]
    fn x87_instruction_raises_nm_when_cr0_em_is_set() {
        let mut mapped = image(&[0xd9, 0xe8]); // fld1
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 |= 1 << 2;
        let before = cpu.fpu.clone();
        assert!(cpu.step(&mut mapped).unwrap_err().contains("#NM"));
        assert_eq!(cpu.fpu, before);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va);
    }

    #[test]
    fn lmsw_can_set_protected_mode_enable() {
        let mut mapped = image(&[0x0f, 0x01, 0xf0]); // lmsw ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 &= !1;
        cpu.state.eax = 1;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.cr0 & 1, 0);
    }

    #[test]
    fn lmsw_cannot_clear_protected_mode_enable() {
        let mut mapped = image(&[0x0f, 0x01, 0xf0]); // lmsw ax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 |= 1;
        cpu.state.eax = 0;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.cr0 & 1, 0);
    }

    #[test]
    fn lgdt_and_lidt_load_32_bit_pseudo_descriptors() {
        let mut mapped = image(&[
            0x0f, 0x01, 0x10, // lgdt [eax]
            0x0f, 0x01, 0x18, // lidt [eax]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.memory.write_slice(0x7fff_ee00, &[0x34, 0x12, 0x78, 0x56, 0x34, 0x12]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.gdtr, DescriptorTableRegister { limit: 0x1234, base: 0x1234_5678 });
        cpu.memory.write_slice(0x7fff_ee00, &[0x21, 0x43, 0xef, 0xcd, 0xab, 0x90]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.idtr, DescriptorTableRegister { limit: 0x4321, base: 0x90ab_cdef });
    }

    #[test]
    fn lgdt_loads_24_bit_base_with_operand_override() {
        let mut mapped = image(&[0x66, 0x0f, 0x01, 0x10]); // lgdt [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_ee00;
        cpu.memory.write_slice(0x7fff_ee00, &[0x34, 0x12, 0x78, 0x56, 0xab]);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.gdtr, DescriptorTableRegister { limit: 0x1234, base: 0x00ab_5678 });
    }

    #[test]
    fn lgdt_and_lidt_reject_nonzero_privilege_level() {
        let mut mapped = image(&[0x0f, 0x01, 0x10]); // lgdt [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        let before = cpu.gdtr;
        assert!(cpu.step(&mut mapped).unwrap_err().contains("#GP"));
        assert_eq!(cpu.gdtr, before);
    }

    #[test]
    fn invlpg_is_accepted_at_ring_zero_with_memory_operand() {
        let mut mapped = image(&[0x0f, 0x01, 0x38]); // invlpg [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x7fff_e000;
        let before = cpu.state.eflags;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eflags, before);
    }

    #[test]
    fn invlpg_rejects_nonzero_privilege_level() {
        let mut mapped = image(&[0x0f, 0x01, 0x38]); // invlpg [eax]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        cpu.state.eax = 0x7fff_e000;
        assert!(cpu.step(&mut mapped).unwrap_err().contains("#GP"));
    }

    #[test]
    fn invlpg_rejects_register_operand() {
        let mut mapped = image(&[0x0f, 0x01, 0xf8]); // invalid invlpg eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert!(cpu.step(&mut mapped).unwrap_err().contains("memory operand"));
    }

    #[test]
    fn mov_from_and_to_control_registers_round_trip_cr0_cr2_cr3_cr4() {
        let mut mapped = image(&[
            0x0f, 0x20, 0xc0, // mov eax, cr0
            0x0f, 0x22, 0xd0, // mov cr2, eax
            0x0f, 0x20, 0xd9, // mov ebx, cr3
            0x0f, 0x22, 0xe3, // mov cr4, ebx
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 = 0x0001_003b;
        cpu.cr3 = 0x1234_5000;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x0001_003b);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr2, 0x0001_003b);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ebx, 0x1234_5000);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr4, 0x1234_5000);
    }

    #[test]
    fn mov_to_control_register_rejects_nonzero_privilege_level() {
        let mut mapped = image(&[0x0f, 0x22, 0xc0]); // mov cr0, eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        let before = cpu.cr0;
        assert!(cpu.step(&mut mapped).unwrap_err().contains("#GP"));
        assert_eq!(cpu.cr0, before);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va);
    }

    #[test]
    fn mov_control_register_rejects_memory_operand() {
        let mut mapped = image(&[0x0f, 0x20, 0x00]); // invalid mov eax, cr0 with memory operand
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert!(cpu.step(&mut mapped).unwrap_err().contains("register-direct"));
    }

    #[test]
    fn mov_cr3_preserves_cache_bits_and_rejects_reserved_bits() {
        let mut mapped = image(&[0x0f, 0x22, 0xd8]); // mov cr3, eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5018; // page-directory base plus PWT/PCD
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr3, 0x1234_5018);

        let mut mapped = image(&[0x0f, 0x22, 0xd8]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5020; // reserved CR3 bit 5
        assert!(cpu.step(&mut mapped).unwrap_err().contains("reserved CR3 bits"));
        assert_eq!(cpu.cr3, 0);
    }

    #[test]
    fn mov_cr0_rejects_paging_without_protected_mode() {
        let mut mapped = image(&[0x0f, 0x22, 0xc0]); // mov cr0, eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 &= !1;
        cpu.state.eax = 1 << 31;
        let before = cpu.cr0;
        assert!(cpu.step(&mut mapped).unwrap_err().contains("PG while PE is clear"));
        assert_eq!(cpu.cr0, before);
    }

    #[test]
    fn mov_cr0_can_enable_paging_after_protected_mode() {
        let mut mapped = image(&[0x0f, 0x22, 0xc0]); // mov cr0, eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.cr0 & (1 << 31), 0);
        cpu.state.eax = cpu.cr0 | (1 << 31);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.cr0 & (1 << 31), 0);
    }

    #[test]
    fn paging_translation_is_used_by_cpu_and_sets_cr2_on_fault() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0040_1234;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        assert_eq!(cpu.translate_linear(&mut mapped, linear, false, false).unwrap(), 0x3234);
        cpu.memory.write_u32(0x3234, 0xfeed_beef).unwrap();
        assert_eq!(cpu.read_mem(&mut mapped, linear, 4).unwrap(), 0xfeed_beef);
        cpu.memory.write_u32(pte, 0x3006).unwrap();
        assert!(cpu.translate_linear(&mut mapped, linear, false, false).is_err());
        assert_eq!(cpu.cr2, linear);
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
    }

    #[test]
    fn system_table_accesses_use_supervisor_page_permissions() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_1234;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2003).unwrap();
        cpu.memory.write_u32(pte, 0x3003).unwrap();
        cpu.memory.write_u32(0x3234, 0x1234_5678).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        assert_eq!(cpu.read_system_mem(&mut mapped, linear, 4).unwrap(), 0x1234_5678);
        assert!(cpu.read_mem(&mut mapped, linear, 4).is_err());
        assert_eq!(cpu.cr2, linear);
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0b101)));
    }

    #[test]
    fn provider_guest_io_reads_use_the_cpu_paging_translation() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_1234;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.memory.write_u32(0x3234, 0xfeed_beef).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        let io = CpuGuestIo {
            cpu: RefCell::new(&mut cpu),
            mapped: RefCell::new(&mut mapped),
        };
        assert_eq!(io.read_u32(linear).unwrap(), 0xfeed_beef);
    }

    #[test]
    fn provider_guest_io_byte_write_is_atomic_across_page_faults() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_0fff;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        let result = {
            let mut io = CpuGuestIo {
                cpu: RefCell::new(&mut cpu),
                mapped: RefCell::new(&mut mapped),
            };
            io.write_bytes(linear, &[0xaa, 0xbb])
        };
        assert!(result.is_err());
        assert_eq!(cpu.memory.read_slice(0x3fff, 1).unwrap(), &[0]);
        assert_eq!(cpu.cr2, linear + 1);
    }

    #[test]
    fn scalar_guest_read_spans_two_translated_pages() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_0fff;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.memory.write_u32(pte + 4, 0x4007).unwrap();
        cpu.memory.write_slice(0x3fff, &[0xaa]).unwrap();
        cpu.memory.write_slice(0x4000, &[0xbb]).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        assert_eq!(cpu.read_mem(&mut mapped, linear, 2).unwrap(), 0xbbaa);
    }

    #[test]
    fn cross_page_guest_write_preflights_all_translations_before_mutation() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_0fff;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        assert!(cpu.write_linear_bytes(&mut mapped, linear, &[0xaa, 0xbb]).is_err());
        assert_eq!(cpu.memory.read_slice(0x3fff, 1).unwrap(), &[0]);
        assert_eq!(cpu.cr2, linear + 1);
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
    }

    #[test]
    fn mov_cr4_allows_pse_for_4k_pages_but_rejects_pae() {
        let mut pse_image = image(&[0x0f,0x22,0xe3]); // mov cr4, ebx
        let mut pse_cpu = Cpu::new(&pse_image, 0x7fff_f000).unwrap();
        pse_cpu.state.ebx = 1 << 4;
        assert_eq!(pse_cpu.step(&mut pse_image).unwrap(), None);
        assert_eq!(pse_cpu.cr4, 1 << 4);

        let mut pae_image = image(&[0x0f,0x22,0xe3]);
        let mut pae_cpu = Cpu::new(&pae_image, 0x7fff_f000).unwrap();
        pae_cpu.state.ebx = 1 << 5;
        assert!(pae_cpu.step_inner_unchecked(&mut pae_image, None).is_err());
        assert_eq!(pae_cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
        assert_eq!(pae_cpu.cr4, 0);
    }

    #[test]
    fn mov_cr4_rejects_unimplemented_and_reserved_feature_bits() {
        for value in [(1 << 0), (1 << 7), (1 << 9), (1 << 31)] {
            let mut mapped = image(&[0x0f, 0x22, 0xe3]); // mov cr4, ebx
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            cpu.state.ebx = value;
            assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
            assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
            assert_eq!(cpu.cr4, 0, "CR4 must remain unchanged for {value:#010x}");
            assert_eq!(cpu.state.eip, mapped.entrypoint_va);
        }
    }

    #[test]
    fn instruction_fetch_from_guest_ram_is_executable_without_nx() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let code_physical = 0x7000_0000;
        cpu.memory.map_stack_region(code_physical, 0x1000).unwrap();
        cpu.memory.write_slice(code_physical, &[0xb8,0x78,0x56,0x34,0x12]).unwrap();
        let page_directory = 0x7fff_0000;
        let page_table = 0x7fff_1000;
        cpu.memory.write_u32(page_directory + 4, page_table | 0x7).unwrap();
        cpu.memory.write_u32(page_table + 4, code_physical | 0x7).unwrap();
        cpu.cr3 = page_directory;
        cpu.cr0 |= 1 << 31;
        cpu.state.eip = mapped.entrypoint_va;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 5);
    }

    #[test]
    fn paging_translation_is_used_for_non_identity_instruction_fetch() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x3000).unwrap();
        let linear = 0x0080_1234;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x0040_1007).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        cpu.state.eip = linear;
        assert_eq!(cpu.fetch_u8(&mut mapped, linear).unwrap(), 0x90);
    }

    #[test]
    fn sixteen_bit_iret_restores_outer_sp_and_ss() {
        let mut mapped = image(&[0x66, 0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.cs = SegmentCache { selector: 0x08, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x9a,0xcf,0]), valid: true };
        cpu.ss = SegmentCache { selector: 0x10, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x92,0xcf,0]), valid: true };
        cpu.push16(0x23).unwrap();
        cpu.push16(0x9000).unwrap();
        cpu.push16(0x0202).unwrap();
        cpu.push16(0x1b).unwrap();
        cpu.push16(0x1002).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x1b);
        assert_eq!(cpu.ss.selector, 0x23);
        assert_eq!(cpu.state.eip, 0x1002);
        assert_eq!(cpu.state.esp & 0xffff, 0x9000);
        assert_eq!(cpu.state.esp >> 16, 0x7fff);
    }

    #[test]
    fn non_present_tss_stack_segment_raises_ss_without_transition() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x12,0xcf,0]).unwrap(); // SS0 not present.
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.cs = SegmentCache { selector: 0x1b, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]), valid: true };
        cpu.ss = SegmentCache { selector: 0x23, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]), valid: true };
        let ring0_stack = 0x7000_0000;
        cpu.memory.map_stack_region(ring0_stack, 0x4000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0x7fff_eb00, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.memory.write_u32(0x7fff_eb04, ring0_stack + 0x4000).unwrap();
        cpu.memory.write_slice(0x7fff_eb08, &0x10u16.to_le_bytes()).unwrap();
        let target = mapped.entrypoint_va;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let before = (cpu.state.eip, cpu.state.esp, cpu.cs, cpu.ss);
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, before.0, false, None)
            .unwrap_err().contains("not present"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::StackSegment(0x10)));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.cs, cpu.ss), before);
        assert_eq!(cpu.memory.read_slice(ring0_stack + 0x4000 - 20, 20).unwrap(), &[0;20]);
    }

    #[test]
    fn tss_stack_selector_with_wrong_rpl_raises_ts_without_transition() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.cs = SegmentCache { selector: 0x1b, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]), valid: true };
        cpu.ss = SegmentCache { selector: 0x23, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]), valid: true };
        let ring0_stack = 0x7000_0000;
        cpu.memory.map_stack_region(ring0_stack, 0x4000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0x7fff_eb00, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.memory.write_u32(0x7fff_eb04, ring0_stack + 0x4000).unwrap();
        cpu.memory.write_slice(0x7fff_eb08, &0x13u16.to_le_bytes()).unwrap(); // SS0 with invalid RPL=3.
        let target = mapped.entrypoint_va;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let before = (cpu.state.eip, cpu.state.esp, cpu.cs.selector, cpu.ss.selector);
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, before.0, false, None)
            .unwrap_err().contains("RPL and descriptor DPL"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x10)));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.cs.selector, cpu.ss.selector), before);
        assert_eq!(cpu.memory.read_slice(ring0_stack + 0x4000 - 20, 20).unwrap(), &[0;20]);
    }

    #[test]
    fn invalid_tss_stack_selector_leaves_ring3_state_and_stack_unchanged() {
        let mut mapped = image(&[0xcf]); // handler: iret
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.cs = SegmentCache { selector: 0x1b, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]), valid: true };
        cpu.ss = SegmentCache { selector: 0x23, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]), valid: true };
        let ring0_stack = 0x7000_0000;
        cpu.memory.map_stack_region(ring0_stack, 0x4000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0x7fff_eb00, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.memory.write_u32(0x7fff_eb04, ring0_stack + 0x4000).unwrap();
        cpu.memory.write_slice(0x7fff_eb08, &0u16.to_le_bytes()).unwrap();
        let target = mapped.entrypoint_va;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0xee,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let before_esp = cpu.state.esp;
        let before_eip = cpu.state.eip;
        let before_flags = cpu.state.eflags;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, before_eip, true, None)
            .unwrap_err().contains("null SS0"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0)));
        assert_eq!(cpu.cs.selector, 0x1b);
        assert_eq!(cpu.ss.selector, 0x23);
        assert_eq!(cpu.state.esp, before_esp);
        assert_eq!(cpu.state.eip, before_eip);
        assert_eq!(cpu.state.eflags, before_flags);
        assert_eq!(cpu.memory.read_slice(ring0_stack + 0x4000 - 20, 20).unwrap(), &[0;20]);
    }

    #[test]
    fn vm86_pushfd_hides_vm_and_popfd_preserves_vm_and_iopl() {
        let mut mapped = image(&[0x66, 0x9c, 0x66, 0x9d]); // pushfd; popfd
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x20000, 0x1000).unwrap();
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.ss = Cpu::vm86_segment_cache(0x2000, false);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0;
        cpu.state.esp = 0x0100;
        cpu.state.eflags = (1 << 17) | (3 << 12) | 2;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.esp, 0x00fc);
        let pushed = cpu.memory.read_u32(0x200fc).unwrap();
        assert_eq!(pushed & (1 << 17), 0);

        cpu.memory.write_u32(0x200fc, (1 << 9) | (1 << 17) | 2).unwrap();
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_ne!(cpu.state.eflags & (1 << 17), 0);
        assert_ne!(cpu.state.eflags & (1 << 9), 0);
        assert_eq!(cpu.state.eflags & (3 << 12), 3 << 12);
        assert_eq!(cpu.state.esp, 0x0100);
    }

    #[test]
    fn vm86_popf_below_iopl_three_faults_without_popping_stack() {
        let mut mapped = image(&[0x9d]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.ss = Cpu::vm86_segment_cache(0x2000, false);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0;
        cpu.state.esp = 0x0100;
        cpu.state.eflags = (1 << 17) | (2 << 12) | 2;
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
        assert_eq!(cpu.state.esp, 0x0100);
    }

    #[test]
    fn vm86_mode_iret_restores_ip_cs_flags_at_iopl_three() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x10000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0x20000, 0x1000).unwrap();
        cpu.memory.write_slice(0x10000, &[0xcf]).unwrap();
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.ss = Cpu::vm86_segment_cache(0x2000, false);
        cpu.es = Cpu::vm86_segment_cache(0x3000, false);
        cpu.ds = Cpu::vm86_segment_cache(0x4000, false);
        cpu.fs = Cpu::vm86_segment_cache(0x5000, false);
        cpu.gs = Cpu::vm86_segment_cache(0x6000, false);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0;
        cpu.state.esp = 0x0100;
        cpu.state.eflags = (1 << 17) | (3 << 12) | 2;
        let mut frame = Vec::new();
        for value in [0x2222u16, 0x3333, 0x0202] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(0x20100, &frame).unwrap();

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.state.eflags & (1 << 17), 0);
        assert_eq!(cpu.state.eip, 0x2222);
        assert_eq!(cpu.cs.selector, 0x3333);
        assert_eq!(cpu.cs_base, 0x33330);
        assert_eq!(cpu.state.esp, 0x0106);
        assert_eq!(cpu.state.eflags & (3 << 12), 3 << 12);
        assert_eq!(cpu.instructions_executed, 1);
    }

    #[test]
    fn protected_mode_iret_restores_full_vm86_frame() {
        let mut mapped = image(&[0xcf, 0x90]); // iretd
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let frame_base = 0x7fff_ef00;
        let mut frame = Vec::new();
        for value in [
            0x1234u32, 0x1234, (1 << 17) | 0x202, 0x0100, 0x2000,
            0x3000, 0x4000, 0x5000, 0x6000,
        ] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(frame_base, &frame).unwrap();
        cpu.state.esp = frame_base;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_ne!(cpu.state.eflags & (1 << 17), 0);
        assert_eq!(cpu.current_cpl(), 3);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.state.esp, 0x0100);
        assert_eq!(cpu.instructions_executed, 1);
        assert_eq!(cpu.cs.selector, 0x1234);
        assert_eq!(cpu.cs_base, 0x12340);
        assert_eq!(cpu.ss.descriptor.base, 0x20000);
        assert_eq!(cpu.es.descriptor.base, 0x30000);
        assert_eq!(cpu.ds.descriptor.base, 0x40000);
        assert_eq!(cpu.fs.descriptor.base, 0x50000);
        assert_eq!(cpu.gs.descriptor.base, 0x60000);
    }

    #[test]
    fn vm86_exception_gate_pushes_full_real_mode_frame_and_clears_segments() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        let tss_base = 0x7000_0000;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: (13 * 8 + 7) as u16 };
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        let mut tss = [0u8; TaskState32::BYTE_LEN];
        tss[4..8].copy_from_slice(&0x7fff_ef00u32.to_le_bytes());
        tss[8..10].copy_from_slice(&0x10u16.to_le_bytes());
        cpu.memory.write_slice(tss_base, &tss).unwrap();
        cpu.tr = TaskRegister { selector: 0x20, base: tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };

        let mut gdt = [0u8; 24];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 13 * 8, &gate).unwrap();

        let vm_cache = |selector: u16, executable: bool| SegmentCache {
            selector,
            descriptor: SegmentDescriptor {
                base: u32::from(selector) << 4,
                effective_limit: 0xffff,
                access: if executable { 0xfb } else { 0xf3 },
                flags: 0,
            },
            valid: true,
        };
        cpu.cs = vm_cache(0x1234, true);
        cpu.ss = vm_cache(0x2000, false);
        cpu.es = vm_cache(0x3000, false);
        cpu.ds = vm_cache(0x4000, false);
        cpu.fs = vm_cache(0x5000, false);
        cpu.gs = vm_cache(0x6000, false);
        cpu.cs_base = 0x12340;
        cpu.state.eip = 0x1234;
        cpu.state.esp = 0x0100;
        cpu.state.eflags = (1 << 17) | (1 << 9) | (1 << 8) | 2;

        cpu.deliver_software_interrupt(
            &mut mapped, 13, 0x1234, false, Some(0xdead_beef),
        ).unwrap();

        let frame = 0x7fff_ef00 - 40;
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.state.esp, frame);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.ss.selector, 0x10);
        assert_eq!(cpu.state.eflags & (1 << 17), 0);
        assert_eq!(cpu.state.eflags & (1 << 8), 0);
        assert_eq!(cpu.state.eflags & (1 << 9), 0);
        for cache in [cpu.es, cpu.ds, cpu.fs, cpu.gs] {
            assert_eq!(cache.selector, 0);
            assert!(!cache.valid);
        }
        assert_eq!(cpu.read_guest_u32(frame).unwrap(), 0xdead_beef);
        assert_eq!(cpu.read_guest_u32(frame + 4).unwrap(), 0x1234);
        assert_eq!(cpu.read_guest_u32(frame + 8).unwrap(), 0x1234);
        assert_ne!(cpu.read_guest_u32(frame + 12).unwrap() & (1 << 17), 0);
        assert_eq!(cpu.read_guest_u32(frame + 16).unwrap(), 0x0100);
        assert_eq!(cpu.read_guest_u32(frame + 20).unwrap(), 0x2000);
        assert_eq!(cpu.read_guest_u32(frame + 24).unwrap(), 0x3000);
        assert_eq!(cpu.read_guest_u32(frame + 28).unwrap(), 0x4000);
        assert_eq!(cpu.read_guest_u32(frame + 32).unwrap(), 0x5000);
        assert_eq!(cpu.read_guest_u32(frame + 36).unwrap(), 0x6000);
    }

    #[test]
    fn ring3_iret_cannot_raise_iopl_or_enable_if() {
        let mut mapped = image(&[0xcf, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x1f };
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.cs = SegmentCache {
            selector: 0x1b,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]),
            valid: true,
        };
        cpu.ss = SegmentCache {
            selector: 0x23,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]),
            valid: true,
        };
        cpu.state.eflags = 0x2;
        cpu.push(0x3202).unwrap(); // Requested IOPL=3 and IF=1.
        cpu.push(0x1b).unwrap();
        cpu.push(mapped.entrypoint_va + 1).unwrap();
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
        assert_eq!(cpu.state.eflags, 0x2);
    }

    #[test]
    fn ring3_interrupt_gate_switches_to_tss_ring0_stack_atomically() {
        let mut mapped = image(&[0xcc, 0x90, 0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        // GDT: ring-0 code/data, then ring-3 code/data.
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.cs = SegmentCache { selector: 0x1b, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]), valid: true };
        cpu.ss = SegmentCache { selector: 0x23, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]), valid: true };
        cpu.state.eflags = 0x202;
        let ring0_stack = 0x7000_0000;
        cpu.memory.map_stack_region(ring0_stack, 0x4000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0x7fff_eb00, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.memory.write_u32(0x7fff_eb04, ring0_stack + 0x4000).unwrap();
        cpu.memory.write_slice(0x7fff_eb08, &0x10u16.to_le_bytes()).unwrap();
        let target = mapped.entrypoint_va + 2;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0xee,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let old_flags = cpu.state.eflags;
        let return_eip = mapped.entrypoint_va + 1;
        cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, true, None).unwrap();
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.ss.selector, 0x10);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, ring0_stack + 0x4000 - 20);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), return_eip);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x1b);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), old_flags);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 12).unwrap(), old_esp);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 16).unwrap(), 0x23);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x1b);
        assert_eq!(cpu.ss.selector, 0x23);
        assert_eq!(cpu.state.eip, return_eip);
        assert_eq!(cpu.state.esp, old_esp);
    }

    #[test]
    fn int3_delivers_through_present_32_bit_interrupt_gate_and_iret_returns() {
        let mut mapped = image(&[
            0xcc, // int3
            0x90, // return site
            0xcf, // handler: iret
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        // Ring-0 flat executable code descriptor at GDT index 1.
        cpu.memory.write_slice(0x7fff_ec08, &[0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0]);
        // Vector 3: 32-bit interrupt gate, selector 0x08, target entrypoint+2.
        let target = mapped.entrypoint_va + 2;
        let gate = [
            target as u8, (target >> 8) as u8, 0x08, 0x00,
            0x00, 0x8e, (target >> 16) as u8, (target >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let original_esp = cpu.state.esp;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, original_esp - 12);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
        assert_eq!(cpu.state.esp, original_esp);
    }

    #[test]
    fn narrow_divide_quotient_overflow_raises_typed_de() {
        let cases: [(&[u8], u32, u32, u32); 2] = [
            (&[0xf6, 0xf9], 0x0000_8000, 0x0000_00ff, 0), // idiv cl: -32768 / -1
            (&[0x66, 0xf7, 0xf1], 0, 1, 1), // div cx: 0x0001_0000 / 1
        ];
        for (code, eax, ecx, edx) in cases {
            let mut mapped = image(code);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            cpu.state.eax = eax;
            cpu.state.ecx = ecx;
            cpu.state.edx = edx;
            let before = (cpu.state.eax, cpu.state.ecx, cpu.state.edx, cpu.state.esp, cpu.state.eip);
            assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
            assert_eq!(cpu.pending_guest_fault, Some(GuestFault::DivideError));
            assert_eq!((cpu.state.eax, cpu.state.ecx, cpu.state.edx, cpu.state.esp, cpu.state.eip), before);
        }
    }

    #[test]
    fn segment_cache_typed_access_faults_distinguish_gp_np_and_ss() {
        let null_data = SegmentCache { selector: 0, descriptor: SegmentCache::flat_data(0x10).descriptor, valid: false };
        assert_eq!(
            null_data.check_guest(0, 1, false, false, false),
            Err(GuestFault::GeneralProtection(0))
        );

        let not_present_data = SegmentCache {
            selector: 0x18,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x12,0xcf,0]),
            valid: true,
        };
        assert_eq!(
            not_present_data.check_guest(0, 1, false, false, false),
            Err(GuestFault::SegmentNotPresent(0x18))
        );

        let not_present_stack = SegmentCache {
            selector: 0x10,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x12,0xcf,0]),
            valid: true,
        };
        assert_eq!(
            not_present_stack.check_guest(0, 1, false, false, true),
            Err(GuestFault::StackSegment(0x10))
        );

        let read_only_data = SegmentCache {
            selector: 0x18,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x90,0xcf,0]),
            valid: true,
        };
        assert_eq!(
            read_only_data.check_guest(0, 1, true, false, false),
            Err(GuestFault::GeneralProtection(0x18))
        );

        let mut limited_stack = SegmentCache::flat_data(0x10);
        limited_stack.descriptor.effective_limit = 0x0f;
        assert_eq!(
            limited_stack.check_guest(0x20, 1, true, false, true),
            Err(GuestFault::StackSegment(0))
        );

        let execute_only_code = SegmentCache {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x98,0xcf,0]),
            valid: true,
        };
        assert_eq!(
            execute_only_code.check_guest(0, 1, false, false, false),
            Err(GuestFault::GeneralProtection(0x08))
        );

        let mut wrapping_segment = SegmentCache::flat_data(0x10);
        wrapping_segment.descriptor.base = 0xffff_fff0;
        assert_eq!(
            wrapping_segment.check_guest(0x0c, 8, false, false, false),
            Err(GuestFault::GeneralProtection(0))
        );
    }

    #[test]
    fn data_segment_not_present_faults_as_np_on_memory_operand() {
        let mut mapped = image(&[0x8b,0x03]); // mov eax,[ebx]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ds = SegmentCache {
            selector: 0x18,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x12,0xcf,0]),
            valid: true,
        };
        cpu.state.ebx = 0x7fff_ee00;
        cpu.state.eax = 0xfeed_beef;
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x18)));
        assert_eq!(cpu.state.eax, 0xfeed_beef);
    }

    #[test]
    fn instruction_fetch_segment_limit_faults_as_gp_zero() {
        let mut mapped = image(&[0xb8,0x78,0x56,0x34,0x12]); // mov eax,12345678h
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.descriptor.effective_limit = 2;
        cpu.state.eax = 0xfeed_beef;
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
        assert_eq!(cpu.state.eax, 0xfeed_beef);
    }

    #[test]
    fn push_stack_limit_violation_raises_typed_ss_without_committing_esp() {
        let mut mapped = image(&[0x50]); // push eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.ss.descriptor.effective_limit = 0x0f;
        cpu.state.esp = 0x20;
        let before_esp = cpu.state.esp;
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::StackSegment(0)));
        assert_eq!(cpu.state.esp, before_esp);
    }

    #[test]
    fn push_and_pop_wrap_32_bit_esp_at_address_space_boundary() {
        let mut mapped = image(&[0x50, 0x58]); // push eax; pop eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0xffff_f000, 0x1000).unwrap();
        cpu.state.esp = 0;
        cpu.state.eax = 0xdead_beef;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, 0xffff_fffc);
        assert_eq!(cpu.memory.read_u32(0xffff_fffc).unwrap(), 0xdead_beef);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, 0);
        assert_eq!(cpu.state.eax, 0xdead_beef);
    }

    #[test]
    fn push_and_pop_use_16_bit_ss_stack_pointer_without_clobbering_upper_esp() {
        let mut mapped = image(&[0x50, 0x58]); // push eax; pop eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x7000_0000, 0x10000).unwrap();
        cpu.ss = SegmentCache {
            selector: 0x10,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x92,0,0x70]),
            valid: true,
        };
        cpu.state.esp = 0x1234_0100;
        cpu.state.eax = 0xdead_beef;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, 0x1234_00fc);
        assert_eq!(cpu.memory.read_u32(0x7000_00fc).unwrap(), 0xdead_beef);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, 0x1234_0100);
        assert_eq!(cpu.state.eax, 0xdead_beef);

        cpu.state.eip = mapped.entrypoint_va;
        cpu.state.esp = 0x1234_0000;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, 0x1234_fffc);
        assert_eq!(cpu.memory.read_u32(0x7000_fffc).unwrap(), 0xdead_beef);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, 0x1234_0000);
    }

    #[test]
    fn privilege_interrupt_switch_preserves_upper_esp_for_16_bit_ring0_stack() {
        let mut mapped = image(&[0xcf]); // handler: iret
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0,0x70]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.cs = SegmentCache { selector: 0x1b, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]), valid: true };
        cpu.ss = SegmentCache { selector: 0x23, descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]), valid: true };
        let ring0_stack = 0x7000_0000;
        cpu.memory.map_stack_region(ring0_stack, 0x10000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0x7fff_eb00, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.memory.write_u32(0x7fff_eb04, 0x1234_0008).unwrap();
        cpu.memory.write_slice(0x7fff_eb08, &0x10u16.to_le_bytes()).unwrap();
        let target = mapped.entrypoint_va;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let return_eip = mapped.entrypoint_va;
        cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, false, None).unwrap();
        assert_eq!(cpu.ss.selector, 0x10);
        assert_eq!(cpu.state.esp, 0x1234_fff4);
        assert_eq!(cpu.memory.read_u32(ring0_stack + 0xfff4).unwrap(), mapped.entrypoint_va);
        assert_eq!(cpu.memory.read_u32(ring0_stack + 0xfff8).unwrap(), 0x1b);
        assert_eq!(cpu.memory.read_u32(ring0_stack).unwrap(), old_esp);
        assert_eq!(cpu.memory.read_u32(ring0_stack + 4).unwrap(), 0x23);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x1b);
        assert_eq!(cpu.ss.selector, 0x23);
        assert_eq!(cpu.state.esp, old_esp);
        assert_eq!(cpu.state.eip, return_eip);
    }

    #[test]
    fn guest_callback_frame_uses_active_mapped_stack_and_is_atomic() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let stack_base = 0x7000_0000;
        let stack_top = stack_base + 0x4000;
        cpu.memory.map_stack_region(stack_base, 0x4000).unwrap();
        cpu.state.esp = stack_top;
        cpu.push_guest_call_frame(&mut mapped, &[0x1111_1111, 0x2222_2222]).unwrap();
        assert_eq!(cpu.state.esp, stack_top - 12);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), GUEST_CALL_RETURN_SENTINEL);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x1111_1111);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), 0x2222_2222);

        let mut wrapped_cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let wrapped_base = 0x7100_0000;
        wrapped_cpu.memory.map_stack_region(wrapped_base, 0x10000).unwrap();
        wrapped_cpu.ss = SegmentCache {
            selector: 0x10,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x92,0,0x71]),
            valid: true,
        };
        wrapped_cpu.state.esp = 0x1234_0004;
        wrapped_cpu.push_guest_call_frame(&mut mapped, &[0xaaaa_0001, 0xbbbb_0002]).unwrap();
        assert_eq!(wrapped_cpu.state.esp, 0x1234_fff8);
        assert_eq!(wrapped_cpu.memory.read_u32(wrapped_base + 0xfff8).unwrap(), GUEST_CALL_RETURN_SENTINEL);
        assert_eq!(wrapped_cpu.memory.read_u32(wrapped_base + 0xfffc).unwrap(), 0xaaaa_0001);
        assert_eq!(wrapped_cpu.memory.read_u32(wrapped_base).unwrap(), 0xbbbb_0002);

        wrapped_cpu.state.esp = 0x1234_0002;
        let before_tail = wrapped_cpu.memory.read_slice(wrapped_base + 0xfff6, 10).unwrap().to_vec();
        let before_head = wrapped_cpu.memory.read_slice(wrapped_base, 2).unwrap().to_vec();
        let before_words = wrapped_cpu.stack_words.len();
        assert!(wrapped_cpu.push_guest_call_frame(&mut mapped, &[0xaaaa_0001, 0xbbbb_0002]).is_err());
        assert_eq!(wrapped_cpu.pending_guest_fault, Some(GuestFault::StackSegment(0)));
        assert_eq!(wrapped_cpu.state.esp, 0x1234_0002);
        assert_eq!(wrapped_cpu.stack_words.len(), before_words);
        assert_eq!(wrapped_cpu.memory.read_slice(wrapped_base + 0xfff6, 10).unwrap(), before_tail.as_slice());
        assert_eq!(wrapped_cpu.memory.read_slice(wrapped_base, 2).unwrap(), before_head.as_slice());

        let mut failed_cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let unmapped_top = 0x7100_4000;
        failed_cpu.state.esp = unmapped_top;
        let before_words = failed_cpu.stack_words.len();
        assert!(failed_cpu.push_guest_call_frame(&mut mapped, &[0x3333_3333]).is_err());
        assert_eq!(failed_cpu.state.esp, unmapped_top);
        assert_eq!(failed_cpu.stack_words.len(), before_words);
    }

    #[test]
    fn bound_checks_signed_16_and_32_bit_ranges_and_raises_br() {
        let mut mapped = image(&[
            0x62, 0x05, 0x00, 0x70, 0x00, 0x00, // BOUND EAX, [0x7000]
            0x66, 0x62, 0x0d, 0x10, 0x70, 0x00, 0x00, // BOUND CX, [0x7010]
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.write_slice(0x7000, &(-10i32).to_le_bytes()).unwrap();
        cpu.memory.write_slice(0x7004, &(10i32).to_le_bytes()).unwrap();
        cpu.memory.write_slice(0x7010, &(-5i16).to_le_bytes()).unwrap();
        cpu.memory.write_slice(0x7012, &(5i16).to_le_bytes()).unwrap();

        cpu.state.eax = (-10i32) as u32;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, 6);

        cpu.state.eax = 11;
        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::BoundRange));
        assert_eq!(cpu.state.eip, 6);

        cpu.pending_guest_fault = None;
        cpu.state.eip = 6;
        cpu.write_reg16(1, 6);
        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::BoundRange));
        assert_eq!(cpu.state.eip, 4);
    }

    #[test]
    fn sti_interrupt_shadow_allows_one_instruction_before_external_delivery() {
        let mut mapped = image(&[0xfb, 0x90, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        cpu.memory.write_slice(gdt_base + 8, &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]).unwrap();
        cpu.memory.write_slice(gdt_base + 16, &[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]).unwrap();
        let idt_base = 0x7fff_ed00;
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 0x20 * 8 + 7 };
        let handler = mapped.entrypoint_va + 2;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 0x20 * 8, &gate).unwrap();
        cpu.request_external_interrupt(0x20).unwrap();

        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // STI
        assert_eq!(cpu.interrupt_shadow_remaining(), 1);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // protected NOP
        assert_eq!(cpu.interrupt_shadow_remaining(), 0);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 2);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // external interrupt
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.pending_external_interrupt, None);
        assert_eq!(cpu.state.eflags & (1 << 9), 0);
        assert_eq!(cpu.instructions_executed, 2);
    }

    #[test]
    fn external_interrupt_waits_for_if_and_rejects_second_pending_vector() {
        let mut mapped = image(&[0x90, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.memory.write_slice(gdt_base + 8, &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]).unwrap();
        let idt_base = 0x7fff_ed00;
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 0x20 * 8 + 7 };
        let handler = mapped.entrypoint_va + 1;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 0x20 * 8, &gate).unwrap();
        cpu.request_external_interrupt(0x20).unwrap();
        assert!(cpu.request_external_interrupt(0x21).is_err());

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
        assert_eq!(cpu.pending_external_interrupt, Some(0x20));
        cpu.state.eflags |= 1 << 9;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.pending_external_interrupt, None);
    }

    #[test]
    fn mov_ss_interrupt_shadow_allows_following_instruction() {
        let mut mapped = image(&[0x8e, 0xd0, 0x90, 0x90]); // MOV SS, AX; NOP; NOP
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let idt_base = 0x7fff_ed00;
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 0x20 * 8 + 7 };
        let handler = mapped.entrypoint_va + 3;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 0x20 * 8, &gate).unwrap();
        cpu.state.eflags |= 1 << 9;
        cpu.state.eax = 0x10;
        cpu.request_external_interrupt(0x20).unwrap();

        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // MOV SS
        assert_eq!(cpu.interrupt_shadow_remaining(), 1);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // protected NOP
        assert_eq!(cpu.interrupt_shadow_remaining(), 0);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 3);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // external interrupt
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.pending_external_interrupt, None);
    }

    #[test]
    fn bound_register_operand_and_arpl_real_mode_raise_invalid_opcode() {
        let mut bound_image = image(&[0x62, 0xc0]);
        let mut bound_cpu = Cpu::new(&bound_image, 0x7fff_f000).unwrap();
        assert!(bound_cpu.step(&mut bound_image).is_err());
        assert_eq!(bound_cpu.pending_guest_fault, Some(GuestFault::InvalidOpcode));
        assert_eq!(bound_cpu.state.eip, 0);

        let mut arpl_image = image(&[0x63, 0xc8]);
        let mut arpl_cpu = Cpu::new(&arpl_image, 0x7fff_f000).unwrap();
        assert!(arpl_cpu.step(&mut arpl_image).is_err());
        assert_eq!(arpl_cpu.pending_guest_fault, Some(GuestFault::InvalidOpcode));
        assert_eq!(arpl_cpu.state.eip, 0);
    }

    #[test]
    fn arpl_raises_destination_rpl_only_when_source_is_higher() {
        let mut mapped = image(&[
            0x63, 0xc8, // ARPL AX, CX
            0x63, 0xc8, // ARPL AX, CX again
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cr0 |= 1;
        cpu.write_reg16(0, 0x28);
        cpu.write_reg16(1, 3);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(0), 0x2b);
        assert_ne!(cpu.state.eflags & FLAG_ZF, 0);
        cpu.write_reg16(1, 1);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(0), 0x2b);
        assert_eq!(cpu.state.eflags & FLAG_ZF, 0);
        assert_eq!(cpu.state.eip, 4);
    }

    #[test]
    fn enter_leave_support_16_and_32_bit_frames_and_nesting() {
        let mut mapped = image(&[
            0xc8, 0x10, 0x00, 0x00, // ENTER 16, 0
            0xc9,                   // LEAVE
            0x66, 0xc8, 0x08, 0x00, 0x02, // ENTER 8, 2
            0x66, 0xc9,             // LEAVE
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let original_esp = cpu.state.esp;
        cpu.state.ebp = 0x1234_5678;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ebp, original_esp - 4);
        assert_eq!(cpu.state.esp, original_esp - 20);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ebp, 0x1234_5678);
        assert_eq!(cpu.state.esp, original_esp);

        // Exercise 16-bit stack-address wrapping for the 16-bit frame.
        cpu.ss.descriptor.flags &= !0x04;
        cpu.write_reg16(5, 0x7f00);
        cpu.memory.write_slice(0x7efe, &0x2222u16.to_le_bytes()).unwrap();
        let before = cpu.state.esp;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.read_reg16(5), (before as u16).wrapping_sub(2));
        assert_eq!(cpu.state.esp, before.wrapping_sub(8 + 6));
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.esp, before);
        assert_eq!(cpu.read_reg16(5), 0x7f00);
        assert_eq!(cpu.state.eip, 12);
    }

    #[test]
    fn leave_uses_an_independent_mapped_privilege_stack() {
        let mut mapped = image(&[0xc9]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let stack_base = 0x7000_0000;
        cpu.memory.map_stack_region(stack_base, 0x4000).unwrap();
        let frame = stack_base + 0x1000;
        cpu.memory.write_u32(frame, 0x1234_5678).unwrap();
        cpu.state.ebp = frame;
        cpu.state.esp = stack_base + 0x2000;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.ebp, 0x1234_5678);
        assert_eq!(cpu.state.esp, frame + 4);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
    }

    #[test]
    fn far_call_32_bit_uses_mapped_stack_and_retf_restores_it() {
        let mut mapped = image(&[0x9a,0x08,0x10,0x40,0x00,0x08,0x00,0x90,0xcb]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        let old_esp = cpu.state.esp;
        let return_eip = mapped.entrypoint_va + 7;
        let target = mapped.entrypoint_va + 8;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 8);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), return_eip);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x08);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, return_eip);
        assert_eq!(cpu.state.esp, old_esp);
    }

    #[test]
    fn selector_table_limit_violations_raise_typed_gp() {
        let mut data_image = image(&[0x8e, 0xd8]); // mov ds, ax
        let mut data_cpu = Cpu::new(&data_image, 0x7fff_f000).unwrap();
        data_cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        data_cpu.state.eax = 0x10;
        assert!(data_cpu.step_inner_unchecked(&mut data_image, None).is_err());
        assert_eq!(data_cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x10)));

        let mut far_image = image(&[0x9a,0x08,0x10,0x40,0x00,0x10,0x00]);
        let mut far_cpu = Cpu::new(&far_image, 0x7fff_f000).unwrap();
        far_cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        assert!(far_cpu.step_inner_unchecked(&mut far_image, None).is_err());
        assert_eq!(far_cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x10)));
        assert_eq!(far_cpu.state.esp, 0x7fff_efec);
    }

    #[test]
    fn not_present_data_segment_fault_enters_np_idt_gate() {
        let mut mapped = image(&[0x8e, 0xd8, 0x90, 0xcf]); // mov ds,ax; nop; iret
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x1f };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 11 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9b,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x12,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 3;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 11 * 8, &gate).unwrap();
        cpu.state.eax = 0x10;
        let old_esp = cpu.state.esp;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 12);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), mapped.entrypoint_va);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x08);
    }

    #[test]
    fn absent_data_and_stack_segments_raise_distinct_typed_faults() {
        let mut data_image = image(&[0x8e, 0xd8]); // mov ds, ax
        let mut data_cpu = Cpu::new(&data_image, 0x7fff_f000).unwrap();
        data_cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x1f };
        data_cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x12,0xcf,0]).unwrap();
        data_cpu.state.eax = 0x10;
        assert!(data_cpu.step_inner_unchecked(&mut data_image, None).is_err());
        assert_eq!(data_cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x10)));

        let mut stack_image = image(&[0x8e, 0xd0]); // mov ss, ax
        let mut stack_cpu = Cpu::new(&stack_image, 0x7fff_f000).unwrap();
        stack_cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x1f };
        stack_cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x12,0xcf,0]).unwrap();
        stack_cpu.state.eax = 0x10;
        assert!(stack_cpu.step_inner_unchecked(&mut stack_image, None).is_err());
        assert_eq!(stack_cpu.pending_guest_fault, Some(GuestFault::StackSegment(0x10)));
    }

    #[test]
    fn into_traps_on_overflow_and_skips_interrupt_when_of_is_clear() {
        let mut mapped = image(&[0xce, 0x90, 0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 4 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9b,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 2;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 4 * 8, &gate).unwrap();

        let old_esp = cpu.state.esp;
        cpu.state.eflags = 0x802; // OF=1.
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 12);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), mapped.entrypoint_va + 1);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // IRET.
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
        assert_eq!(cpu.state.esp, old_esp);

        cpu.state.eip = mapped.entrypoint_va;
        cpu.state.eflags &= !FLAG_OF;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 1);
        assert_eq!(cpu.state.esp, old_esp);
    }

    #[test]
    fn divide_error_is_delivered_through_vector_zero_gate() {
        let mut mapped = image(&[0xf7, 0xf1, 0x90, 0xcf]); // div ecx; nop; iret
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9b,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 3;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed00, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let old_eax = cpu.state.eax;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 12);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), mapped.entrypoint_va);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x08);
        assert_eq!(cpu.state.eax, old_eax);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 2);
        assert_eq!(cpu.state.esp, old_esp);
    }

    #[test]
    fn exception_gate_entry_pushes_error_code_after_return_frame() {
        let mut mapped = image(&[0x90, 0x90, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 13 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0]);
        let target = mapped.entrypoint_va + 1;
        let gate = [
            target as u8, (target >> 8) as u8, 0x08, 0x00,
            0x00, 0x8e, (target >> 16) as u8, (target >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed00 + 13 * 8, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let return_eip = mapped.entrypoint_va;
        cpu.deliver_software_interrupt(&mut mapped, 13, return_eip, false, Some(0x1234)).unwrap();
        assert_eq!(cpu.state.esp, old_esp - 16);
        assert_eq!(cpu.memory.read_u32(old_esp - 16).unwrap(), 0x1234);
        assert_eq!(cpu.memory.read_u32(old_esp - 12).unwrap(), mapped.entrypoint_va);
        assert_eq!(cpu.memory.read_u32(old_esp - 8).unwrap(), 0x08);
    }

    #[test]
    fn page_fault_guest_exception_uses_vector_14_and_error_code() {
        let mut mapped = image(&[0x90, 0x90, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 14 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9b,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 2;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 14 * 8, &gate).unwrap();
        let fault = GuestFault::PageFault(0x5);
        let old_esp = cpu.state.esp;
        let return_eip = mapped.entrypoint_va;
        cpu.deliver_software_interrupt(
            &mut mapped,
            fault.vector(),
            return_eip,
            false,
            fault.error_code(),
        ).unwrap();
        assert_eq!(cpu.state.esp, old_esp - 16);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0x5);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), mapped.entrypoint_va);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), 0x08);
    }

    #[test]
    fn software_interrupt_rejects_nonzero_reserved_gate_byte() {
        let mut mapped = image(&[0xcc, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9b,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 1;
        let gate = [target as u8,(target>>8) as u8,0x08,0,1,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let before = (cpu.state.eip, cpu.state.esp, cpu.state.eflags);
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, true, None)
            .unwrap_err().contains("reserved byte"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x1a)));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.state.eflags), before);
    }

    #[test]
    fn software_interrupt_rejects_null_gate_selector() {
        let mut mapped = image(&[0xcc]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        let target = mapped.entrypoint_va;
        let gate = [
            target as u8, (target >> 8) as u8, 0, 0,
            0, 0x8e, (target >> 16) as u8, (target >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, true, None)
            .unwrap_err().contains("null code selector"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
    }

    #[test]
    fn software_interrupt_rejects_gate_with_system_bit_set() {
        let mut mapped = image(&[0xcc]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        let target = mapped.entrypoint_va;
        let gate = [
            target as u8, (target >> 8) as u8, 0x08, 0,
            0, 0x9e, (target >> 16) as u8, (target >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, true, None)
            .unwrap_err().contains("gate S bit"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x1a)));
    }

    #[test]
    fn software_interrupt_rejects_gate_dpl_violation() {
        let mut mapped = image(&[0xcd, 0x80]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = (cpu.cs.selector & !3) | 3;
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x80 * 8 + 7 };
        let gate = [0, 0, 0x08, 0, 0, 0x8e, 0, 0];
        cpu.memory.write_slice(0x7fff_ed00 + 0x80 * 8, &gate).unwrap();
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 0x80, return_eip, true, None)
            .unwrap_err().contains("gate DPL"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x402)));
    }

    #[test]
    fn trap_gate_entry_clears_tf_nt_and_rf_but_preserves_if() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va;
        let trap_gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8f,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &trap_gate).unwrap();
        cpu.state.eflags = 0x2 | (1 << 9) | (1 << 8) | (1 << 14) | (1 << 16);
        cpu.deliver_software_interrupt(&mut mapped, 3, target, false, None).unwrap();
        assert_eq!(cpu.state.eflags & (1 << 9), 1 << 9);
        assert_eq!(cpu.state.eflags & ((1 << 8) | (1 << 14) | (1 << 16)), 0);
    }

    #[test]
    fn iret_from_vm86_mode_fails_closed_without_state_change() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags |= 1 << 17;
        let before = (cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss);
        assert!(cpu.step_inner_unchecked(&mut mapped, None).unwrap_err()
            .contains("IRET executed in VM86 mode"));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss), before);
    }

    #[test]
    fn iret_to_vm86_mode_fails_closed_without_state_change() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        let frame = 0x7fff_ee00;
        let mut bytes = Vec::new();
        for value in [mapped.entrypoint_va, 0x1bu32, (1 << 17) | 0x202, 0x7fff_ee80, 0x23] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(frame, &bytes).unwrap();
        cpu.state.esp = frame;
        let before = (cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss);
        assert!(cpu.step_inner_unchecked(&mut mapped, None).unwrap_err()
            .contains("IRET to VM86 mode"));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss), before);
    }

    #[test]
    fn outer_iret_invalidates_inaccessible_data_segments_for_new_cpl() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.fs = SegmentCache {
            selector: 0x23,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]),
            valid: true,
        };
        let frame = 0x7fff_ee00;
        let mut bytes = Vec::new();
        for value in [mapped.entrypoint_va, 0x1bu32, 0x202, 0x7fff_ee80, 0x23] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(frame, &bytes).unwrap();
        cpu.state.esp = frame;
        assert_eq!(cpu.step_inner_unchecked(&mut mapped, None).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x1b);
        assert_eq!(cpu.ss.selector, 0x23);
        assert!(!cpu.ds.valid);
        assert!(!cpu.es.valid);
        assert!(!cpu.gs.valid);
        assert_eq!(cpu.ds.selector, 0);
        assert_eq!(cpu.es.selector, 0);
        assert_eq!(cpu.gs.selector, 0);
        assert!(cpu.fs.valid);
        assert_eq!(cpu.fs.selector, 0x23);
    }

    #[test]
    fn outer_iret_rejects_mismatched_ss_rpl_without_state_change() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        let frame = 0x7fff_ee00;
        let return_eip = mapped.entrypoint_va;
        let mut bytes = Vec::new();
        for value in [return_eip, 0x1bu32, 0x202, 0x7fff_ee80, 0x20] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(frame, &bytes).unwrap();
        cpu.state.esp = frame;
        let before = (cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss);
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x20)));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss), before);
    }

    #[test]
    fn iret_with_nt_set_does_not_masquerade_as_stack_return() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags |= 1 << 14;
        let before = (cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss);
        assert!(cpu.step_inner_unchecked(&mut mapped, None).unwrap_err()
            .contains("unimplemented hardware task return"));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss), before);
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn vm86_interrupt_rejects_non_ring_zero_gate_target_without_state_change() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x1f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 3 * 8 + 7 };
        // Present, readable, nonconforming CPL3 code segment.
        cpu.memory.write_slice(gdt_base + 0x18, &[0xff, 0xff, 0, 0, 0, 0xfa, 0xcf, 0]).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x18, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 3 * 8, &gate).unwrap();
        cpu.state.eflags |= 1 << 17;
        let before = (cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss);
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, false, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x18)));
        assert_eq!((cpu.state.eip, cpu.state.esp, cpu.state.eflags, cpu.cs, cpu.ss), before);
    }

    #[test]
    fn guest_fault_classes_follow_386_double_fault_pairing() {
        assert!(GuestFault::requires_double_fault(
            GuestFault::GeneralProtection(0),
            GuestFault::StackSegment(0),
        ));
        assert!(GuestFault::requires_double_fault(
            GuestFault::GeneralProtection(0),
            GuestFault::PageFault(0),
        ));
        assert!(GuestFault::requires_double_fault(
            GuestFault::PageFault(0),
            GuestFault::GeneralProtection(0),
        ));
        assert!(GuestFault::requires_double_fault(
            GuestFault::PageFault(0),
            GuestFault::PageFault(0),
        ));
        assert!(!GuestFault::requires_double_fault(
            GuestFault::DivideError,
            GuestFault::GeneralProtection(0),
        ));
        assert!(!GuestFault::requires_double_fault(
            GuestFault::InvalidOpcode,
            GuestFault::PageFault(0),
        ));
        assert_eq!(GuestFault::BoundRange.vector(), 5);
        assert_eq!(GuestFault::BoundRange.error_code(), None);
        assert_eq!(GuestFault::BoundRange.class(), GuestFaultClass::Benign);
        assert_eq!(GuestFault::DoubleFault.vector(), 8);
        assert_eq!(GuestFault::DoubleFault.error_code(), Some(0));
    }

    #[test]
    fn contributory_fault_during_gp_delivery_enters_double_fault_gate() {
        let mut mapped = image(&[0x8e, 0xd8, 0x90, 0xcf]); // mov ds,ax; nop; iret
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 13 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 3;
        let bad_gp_gate = [target as u8,(target>>8) as u8,0x08,0,1,0x8e,(target>>16) as u8,(target>>24) as u8];
        let df_gate = [target as u8,(target>>8) as u8,0x08,0,0,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 13 * 8, &bad_gp_gate).unwrap();
        cpu.memory.write_slice(0x7fff_ed00 + 8 * 8, &df_gate).unwrap();
        cpu.state.eax = 0x10;
        let old_esp = cpu.state.esp;
        let old_eip = cpu.state.eip;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, old_esp - 16);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), old_eip);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn failed_double_fault_delivery_reports_triple_fault() {
        let mut mapped = image(&[0x8e, 0xd8, 0x90, 0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 13 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        let target = mapped.entrypoint_va + 3;
        let bad_gate = [target as u8,(target>>8) as u8,0x08,0,1,0x8e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed00 + 13 * 8, &bad_gate).unwrap();
        cpu.memory.write_slice(0x7fff_ed00 + 8 * 8, &bad_gate).unwrap();
        cpu.state.eax = 0x10;
        assert!(cpu.step(&mut mapped).unwrap_err().contains("triple fault"));
        assert_eq!(cpu.pending_guest_fault, None);
    }



    #[test]
    fn nested_task_iret_restores_backlink_task_and_clears_abandoned_busy_nt() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let old_tss_base = 0x7000_0000;
        let new_tss_base = 0x7000_1000;
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
        cpu.memory.map_stack_region(old_tss_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(new_tss_base, 0x1000).unwrap();
        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x28];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[24..32].copy_from_slice(&encode_tss(new_tss_base, 0x89));
        gdt[32..40].copy_from_slice(&encode_tss(old_tss_base, 0x8b));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(old_tss_base, &[0; TaskState32::BYTE_LEN]).unwrap();

        let mut new_tss = [0u8; TaskState32::BYTE_LEN];
        new_tss[32..36].copy_from_slice(&mapped.entrypoint_va.to_le_bytes());
        new_tss[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        new_tss[56..60].copy_from_slice(&0x7fff_ef00u32.to_le_bytes());
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
            new_tss[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        new_tss[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(new_tss_base, &new_tss).unwrap();
        cpu.memory.write_slice(0x7fff_ed18, &[0, 0, 0x18, 0, 0, 0x85, 0, 0]).unwrap();
        cpu.tr = TaskRegister { selector: 0x20, base: old_tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };

        let old_return_eip = mapped.entrypoint_va + 1;
        cpu.deliver_software_interrupt(&mut mapped, 3, old_return_eip, true, None).unwrap();
        assert_eq!(cpu.tr.selector, 0x18);
        assert_ne!(cpu.state.eflags & (1 << 14), 0);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.tr.selector, 0x20);
        assert_eq!(cpu.state.eip, old_return_eip);
        assert_eq!(cpu.state.eflags & (1 << 14), 0);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x1d, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x25, 1).unwrap(), &[0x8b]);
        assert_eq!(cpu.memory.read_u32(new_tss_base + 32).unwrap(), mapped.entrypoint_va + 1);
        assert_eq!(cpu.memory.read_u32(new_tss_base + 36).unwrap() & (1 << 14), 0);
        assert_eq!(
            u16::from_le_bytes(cpu.memory.read_slice(new_tss_base, 2).unwrap().try_into().unwrap()),
            0x20
        );
    }

    #[test]
    fn far_call_and_jump_to_tss_descriptors_switch_tasks() {
        for (is_call, old_initial, old_final, backlink, nt_set) in [
            (true, 0x8bu8, 0x8b, 0x20u16, true),
            (false, 0x8bu8, 0x89, 0xaaaau16, false),
        ] {
            let bytes = if is_call {
                vec![0x9a, 0x34, 0x12, 0, 0, 0x18, 0]
            } else {
                vec![0xea, 0x34, 0x12, 0, 0, 0x18, 0]
            };
            let mut mapped = image(&bytes);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let gdt_base = 0x7fff_ec00;
            let old_tss_base = 0x7000_0000;
            let new_tss_base = 0x7000_1000;
            cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
            cpu.memory.map_stack_region(old_tss_base, 0x1000).unwrap();
            cpu.memory.map_stack_region(new_tss_base, 0x1000).unwrap();
            let encode_tss = |base: u32, access: u8| [
                0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
                access, 0, (base >> 24) as u8,
            ];
            let mut gdt = [0u8; 0x28];
            gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
            gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
            gdt[24..32].copy_from_slice(&encode_tss(new_tss_base, 0x89));
            gdt[32..40].copy_from_slice(&encode_tss(old_tss_base, old_initial));
            cpu.memory.write_slice(gdt_base, &gdt).unwrap();
            cpu.memory.write_slice(old_tss_base, &[0; TaskState32::BYTE_LEN]).unwrap();
            let mut new_tss = [0u8; TaskState32::BYTE_LEN];
            new_tss[0..2].copy_from_slice(&0xaaaau16.to_le_bytes());
            new_tss[28..32].copy_from_slice(&0u32.to_le_bytes());
            new_tss[32..36].copy_from_slice(&0x0040_2000u32.to_le_bytes());
            new_tss[36..40].copy_from_slice(&0x202u32.to_le_bytes());
            new_tss[56..60].copy_from_slice(&0x7fff_ef00u32.to_le_bytes());
            for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
                new_tss[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
            }
            new_tss[102..104].copy_from_slice(&104u16.to_le_bytes());
            cpu.memory.write_slice(new_tss_base, &new_tss).unwrap();
            cpu.tr = TaskRegister { selector: 0x20, base: old_tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };

            assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
            assert_eq!(cpu.tr.selector, 0x18);
            assert_eq!(cpu.state.eip, 0x0040_2000);
            assert_eq!(cpu.state.eflags & (1 << 14) != 0, nt_set);
            assert_eq!(
                u16::from_le_bytes(cpu.memory.read_slice(new_tss_base, 2).unwrap().try_into().unwrap()),
                backlink
            );
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x1d, 1).unwrap(), &[0x8b]);
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x25, 1).unwrap(), &[old_final]);
            assert_eq!(cpu.memory.read_u32(old_tss_base + 32).unwrap(), mapped.entrypoint_va + 7);
        }
    }

    #[test]
    fn far_indirect_call_and_jump_to_tss_descriptors_switch_tasks() {
        for (extension, old_final, backlink, nt_set) in [
            (3u8, 0x8bu8, 0x20u16, true),
            (5u8, 0x89u8, 0xaaaau16, false),
        ] {
            let pointer = 0x7fff_ee00u32;
            let mut bytes = vec![0xff, (extension << 3) | 0x05];
            bytes.extend_from_slice(&pointer.to_le_bytes());
            let mut mapped = image(&bytes);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let gdt_base = 0x7fff_ec00;
            let old_tss_base = 0x7000_0000;
            let new_tss_base = 0x7000_1000;
            cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
            cpu.memory.map_stack_region(old_tss_base, 0x1000).unwrap();
            cpu.memory.map_stack_region(new_tss_base, 0x1000).unwrap();
            let encode_tss = |base: u32, access: u8| [
                0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
                access, 0, (base >> 24) as u8,
            ];
            let mut gdt = [0u8; 0x28];
            gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
            gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
            gdt[24..32].copy_from_slice(&encode_tss(new_tss_base, 0x89));
            gdt[32..40].copy_from_slice(&encode_tss(old_tss_base, 0x8b));
            cpu.memory.write_slice(gdt_base, &gdt).unwrap();
            cpu.memory.write_slice(old_tss_base, &[0; TaskState32::BYTE_LEN]).unwrap();
            cpu.memory.write_slice(pointer, &[0x34, 0x12, 0, 0, 0x18, 0]).unwrap();

            let mut new_tss = [0u8; TaskState32::BYTE_LEN];
            new_tss[0..2].copy_from_slice(&0xaaaau16.to_le_bytes());
            new_tss[28..32].copy_from_slice(&0u32.to_le_bytes());
            new_tss[32..36].copy_from_slice(&0x0040_2000u32.to_le_bytes());
            new_tss[36..40].copy_from_slice(&0x202u32.to_le_bytes());
            new_tss[56..60].copy_from_slice(&0x7fff_ef00u32.to_le_bytes());
            for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
                new_tss[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
            }
            new_tss[102..104].copy_from_slice(&104u16.to_le_bytes());
            cpu.memory.write_slice(new_tss_base, &new_tss).unwrap();
            cpu.tr = TaskRegister { selector: 0x20, base: old_tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };

            assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
            assert_eq!(cpu.tr.selector, 0x18);
            assert_eq!(cpu.state.eip, 0x0040_2000);
            assert_eq!(cpu.state.eflags & (1 << 14) != 0, nt_set);
            assert_eq!(
                u16::from_le_bytes(cpu.memory.read_slice(new_tss_base, 2).unwrap().try_into().unwrap()),
                backlink
            );
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x1d, 1).unwrap(), &[0x8b]);
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x25, 1).unwrap(), &[old_final]);
            assert_eq!(cpu.memory.read_u32(old_tss_base + 32).unwrap(), mapped.entrypoint_va + 6);
        }
    }

    #[test]
    fn far_indirect_call_and_jump_to_code_segments_keep_ordinary_semantics() {
        for (extension, expect_call) in [(3u8, true), (5u8, false)] {
            let pointer = 0x7fff_ee00u32;
            let mut bytes = vec![0xff, (extension << 3) | 0x05];
            bytes.extend_from_slice(&pointer.to_le_bytes());
            bytes.push(0x90);
            let mut mapped = image(&bytes);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let gdt_base = 0x7fff_ec00;
            cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
            cpu.memory.write_slice(
                gdt_base + 8,
                &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
            ).unwrap();
            let target = mapped.entrypoint_va + 6;
            let mut far_pointer = Vec::new();
            far_pointer.extend_from_slice(&target.to_le_bytes());
            far_pointer.extend_from_slice(&0x08u16.to_le_bytes());
            cpu.memory.write_slice(pointer, &far_pointer).unwrap();
            let old_esp = cpu.state.esp;
            let return_eip = mapped.entrypoint_va + 6;

            assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
            assert_eq!(cpu.state.eip, target);
            assert_eq!(cpu.cs.selector, 0x08);
            if expect_call {
                assert_eq!(cpu.state.esp, old_esp - 8);
                assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), return_eip);
                assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x08);
            } else {
                assert_eq!(cpu.state.esp, old_esp);
            }
        }
    }

    #[test]
    fn far_indirect_pointer_selector_wraps_with_16_bit_address_size() {
        let mut mapped = image(&[0x67, 0xff, 0x2f, 0x90]); // jmp far [bx]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        cpu.memory.map_stack_region(0, 0x1000).unwrap();
        cpu.memory.map_stack_region(0xf000, 0x1000).unwrap();
        let target = mapped.entrypoint_va + 3;
        cpu.memory.write_slice(0xfffc, &target.to_le_bytes()).unwrap();
        cpu.memory.write_slice(0, &0x08u16.to_le_bytes()).unwrap();
        cpu.state.ebx = 0xfffc;

        let old_esp = cpu.state.esp;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.state.esp, old_esp);
    }

    #[test]
    fn valid_task_gate_switches_to_incoming_32_bit_task() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let old_tss_base = 0x7000_0000;
        let new_tss_base = 0x7000_1000;
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
        cpu.memory.map_stack_region(old_tss_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(new_tss_base, 0x1000).unwrap();

        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x28];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[24..32].copy_from_slice(&encode_tss(new_tss_base, 0x89));
        gdt[32..40].copy_from_slice(&encode_tss(old_tss_base, 0x8b));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(old_tss_base, &[0; TaskState32::BYTE_LEN]).unwrap();

        let mut new_tss = [0u8; TaskState32::BYTE_LEN];
        for (offset, value) in [
            (28, 0u32), (32, 0x0040_1234), (36, 0x0000_0202),
            (40, 0x1111_1111), (44, 0x2222_2222), (48, 0x3333_3333),
            (52, 0x4444_4444), (56, 0x7fff_ef00), (60, 0x5555_5555),
            (64, 0x6666_6666), (68, 0x7777_7777),
        ] {
            new_tss[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
            new_tss[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        new_tss[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(new_tss_base, &new_tss).unwrap();
        cpu.memory.write_slice(0x7fff_ed18, &[0, 0, 0x18, 0, 0, 0x85, 0, 0]).unwrap();
        cpu.tr = TaskRegister { selector: 0x20, base: old_tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };

        let return_eip = mapped.entrypoint_va;
        cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, false, Some(0xdead_beef)).unwrap();
        assert_eq!(cpu.pending_guest_fault, None);
        assert_eq!(cpu.state.esp, 0x7fff_eefc);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), 0xdead_beef);
        assert_eq!(cpu.tr.selector, 0x18);
        assert_eq!(cpu.state.eip, 0x0040_1234);
        assert_eq!(cpu.state.eax, 0x1111_1111);
        assert_ne!(cpu.state.eflags & (1 << 14), 0);
        assert_ne!(cpu.cr0 & (1 << 3), 0);
        assert_eq!(
            u16::from_le_bytes(cpu.memory.read_slice(new_tss_base, 2).unwrap().try_into().unwrap()),
            0x20
        );
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x1d, 1).unwrap(), &[0x8b]);
        assert!(cpu.cs.valid && cpu.ss.valid && cpu.ds.valid);
    }

    #[test]
    fn word_dword_port_io_and_port_number_wrap_are_little_endian() {
        let mut mapped = image(&[
            0x66, 0xe5, 0x80, // in ax,80h
            0x66, 0xe7, 0x82, // out 82h,ax
            0xe5, 0x84,       // in eax,84h
            0xe7, 0x88,       // out 88h,eax
            0x66, 0xe5, 0xff, // in ax,ffffh (second byte wraps to port 0)
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.io_ports[0x80] = 0x34;
        cpu.io_ports[0x81] = 0x12;
        cpu.io_ports[0x84..0x88].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        cpu.io_ports[0xffff] = 0x78;
        cpu.io_ports[0] = 0x56;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax as u16, 0x1234);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(&cpu.io_ports[0x82..0x84], &[0x34, 0x12]);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x7856_3412);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(&cpu.io_ports[0x88..0x8c], &[0x12, 0x34, 0x56, 0x78]);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax as u16, 0x5678);
    }

    #[test]
    fn rep_insb_writes_virtual_port_value_to_es_memory() {
        let mut mapped = image(&[0xf3, 0x6c, 0x90]); // rep insb
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x1000).unwrap();
        cpu.state.edx = 0x80;
        cpu.state.edi = 0x1000;
        cpu.state.ecx = 2;
        cpu.io_ports[0x80] = 0x5a;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_u8(0x1000).unwrap(), 0x5a);
        assert_eq!(cpu.memory.read_u8(0x1001).unwrap(), 0x5a);
        assert_eq!(cpu.state.edi, 0x1002);
        assert_eq!(cpu.state.ecx, 0);
    }

    #[test]
    fn rep_outsb_reads_ds_memory_and_writes_virtual_port() {
        let mut mapped = image(&[0xf3, 0x6e, 0x90]); // rep outsb
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x2000, 0x1000).unwrap();
        cpu.memory.write_slice(0x2000, &[0x11, 0x22]).unwrap();
        cpu.state.edx = 0x81;
        cpu.state.esi = 0x2000;
        cpu.state.ecx = 2;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.io_ports[0x81], 0x22);
        assert_eq!(cpu.state.esi, 0x2002);
        assert_eq!(cpu.state.ecx, 0);
    }

    #[test]
    fn immediate_and_dx_port_io_use_virtual_port_bus() {
        let mut mapped = image(&[
            0xe4, 0x80, // in al,80h
            0xe6, 0x81, // out 81h,al
            0xba, 0x82, 0x00, 0x00, 0x00, // mov edx,82h
            0xec, // in al,dx
            0xee, // out dx,al
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.io_ports[0x80] = 0x42;
        cpu.io_ports[0x82] = 0x73;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.read_reg8(0), 0x42);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.io_ports[0x81], 0x42);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.read_reg8(0), 0x73);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.io_ports[0x82], 0x73);
    }

    #[test]
    fn vm86_loop_uses_cx_for_default_16_bit_address_size() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x10000, 0x1000).unwrap();
        cpu.memory.write_slice(0x10000, &[0xe2, 0xfe, 0x90]).unwrap(); // loop $-2
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0;
        cpu.state.ecx = 0xabcd_0002;
        cpu.state.eflags = (1 << 17) | (3 << 12) | 2;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 0);
        assert_eq!(cpu.state.ecx, 0xabcd_0001);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 2);
        assert_eq!(cpu.state.ecx, 0xabcd_0000);
    }

    #[test]
    fn vm86_far_call_and_return_use_real_mode_segment_values() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        for base in [0x10000, 0x20000, 0x30000] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.memory.write_slice(0x10000, &[0x9a, 0, 0, 0, 0x20, 0x90]).unwrap();
        cpu.memory.write_slice(0x20000, &[0xcb]).unwrap();
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.ss = Cpu::vm86_segment_cache(0x3000, false);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0;
        cpu.state.esp = 0x0100;
        cpu.state.eflags = (1 << 17) | (3 << 12) | 2;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x2000);
        assert_eq!(cpu.cs_base, 0x20000);
        assert_eq!(cpu.state.eip, 0);
        assert_eq!(cpu.state.esp, 0x00fc);
        assert_eq!(cpu.memory.read_u16(0x300fc).unwrap(), 5);
        assert_eq!(cpu.memory.read_u16(0x300fe).unwrap(), 0x1000);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x1000);
        assert_eq!(cpu.cs_base, 0x10000);
        assert_eq!(cpu.state.eip, 5);
        assert_eq!(cpu.state.esp, 0x0100);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None); // Return-site NOP.
    }

    #[test]
    fn vm86_far_jump_immediate_loads_real_mode_segment_cache() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x10000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0x21230, 0x1000).unwrap();
        cpu.memory.write_slice(0x10000, &[0xea, 0x34, 0x12, 0x00, 0x20]).unwrap();
        cpu.memory.write_slice(0x21234, &[0x90]).unwrap();
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0;
        cpu.state.eflags = (1 << 17) | (3 << 12) | 2;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x2000);
        assert_eq!(cpu.cs_base, 0x20000);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, 0x1235);
    }

    #[test]
    fn vm86_relative_branch_uses_ip_offset_not_linear_address() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x11000, 0x1000).unwrap();
        cpu.memory.write_slice(
            0x11000,
            &[0xeb, 0x02, 0x90, 0x90, 0xb8, 0x34, 0x12],
        ).unwrap();
        cpu.cs = Cpu::vm86_segment_cache(0x1000, true);
        cpu.cs_base = 0x10000;
        cpu.state.eip = 0x1000;
        cpu.state.eflags = (1 << 17) | (3 << 12) | 2;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eip, 0x1004);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax as u16, 0x1234);
    }

    #[test]
    fn code_segment_default_size_controls_operand_and_address_overrides() {
        let mut mapped = image(&[
            0xb8, 0x34, 0x12,             // mov ax,1234h (default 16-bit)
            0x66, 0xb8, 0x78, 0x56, 0x34, 0x12, // mov eax,12345678h
            0xa1, 0x00, 0x10,             // mov ax,[1000h] (16-bit address)
            0x67, 0xa1, 0x00, 0x10, 0x01, 0x00, // mov ax,[00011000h] (32-bit address)
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.descriptor.flags &= !0x04; // Clear D/B: 16-bit code segment.
        cpu.state.eax = 0xaaaa_0000;
        cpu.memory.map_stack_region(0x1000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0x11000, 0x1000).unwrap();
        cpu.memory.write_slice(0x1000, &0x1111u16.to_le_bytes()).unwrap();
        cpu.memory.write_slice(0x11000, &0x2222u16.to_le_bytes()).unwrap();

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xaaaa_1234);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_1111);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x1234_2222);
    }

    #[test]
    fn address_override_rep_movsb_wraps_si_di_and_cx_at_16_bits() {
        let mut mapped = image(&[0x67, 0xf3, 0xa4, 0x90]); // addr16 rep movsb
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x0000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0xf000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0x10000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0x1f000, 0x1000).unwrap();
        cpu.es.descriptor.base = 0x10000;
        cpu.memory.write_slice(0xffff, &[0xaa]).unwrap();
        cpu.memory.write_slice(0x0000, &[0xbb]).unwrap();
        cpu.state.esi = 0x1234_ffff;
        cpu.state.edi = 0x5678_ffff;
        cpu.state.ecx = 0xabcd_0002;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.memory.read_u8(0x1ffff).unwrap(), 0xaa);
        assert_eq!(cpu.memory.read_u8(0x10000).unwrap(), 0xbb);
        assert_eq!(cpu.state.esi, 0x1234_0001);
        assert_eq!(cpu.state.edi, 0x5678_0001);
        assert_eq!(cpu.state.ecx, 0xabcd_0000);
    }

    #[test]
    fn rep_movsb_data_breakpoint_preserves_remaining_count_and_restart_eip() {
        let mut mapped = image(&[0xf3, 0xa4, 0x90]); // rep movsb
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.memory.map_stack_region(0x2000, 0x1000).unwrap();
        cpu.memory.map_stack_region(0x3000, 0x1000).unwrap();
        cpu.memory.write_slice(0x2000, &[0x41, 0x42]).unwrap();
        cpu.state.esi = 0x2000;
        cpu.state.edi = 0x3000;
        cpu.state.ecx = 2;
        cpu.debug_registers[0] = 0x2000;
        cpu.debug_registers[7] = 1 | (3 << 16);
        let instruction_eip = cpu.state.eip;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.memory.read_u8(0x3000).unwrap(), 0x41);
        assert_eq!(cpu.memory.read_u8(0x3001).unwrap(), 0);
        assert_eq!(cpu.state.esi, 0x2001);
        assert_eq!(cpu.state.edi, 0x3001);
        assert_eq!(cpu.state.ecx, 1);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), instruction_eip);
        assert_eq!(cpu.debug_registers[6] & 1, 1);
    }

    #[test]
    fn data_write_breakpoint_traps_after_store_and_sets_dr6() {
        let mut mapped = image(&[0xa3, 0x00, 0x10, 0x00, 0x00, 0x90]); // mov [0x1000],eax
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x1000).unwrap();
        cpu.state.eax = 0x1234_5678;
        cpu.debug_registers[0] = 0x1000;
        cpu.debug_registers[7] = 1 | (1 << 16); // L0, write-only data breakpoint.
        let return_eip = mapped.entrypoint_va + 5;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.memory.read_u32(0x1000).unwrap(), 0x1234_5678);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.debug_registers[6] & 1, 1);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), return_eip);
    }

    #[test]
    fn io_breakpoint_traps_after_port_read_when_cr4_de_is_enabled() {
        let mut mapped = image(&[0xed, 0x90]); // in eax,dx
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.state.edx = 0x80;
        cpu.io_ports[0x80] = 0x1234_5678;
        cpu.cr4 |= 1 << 3; // CR4.DE enables I/O breakpoints.
        cpu.debug_registers[0] = 0x80;
        cpu.debug_registers[7] = 1 | (2 << 16); // L0, I/O breakpoint.
        let return_eip = mapped.entrypoint_va + 1;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.debug_registers[6] & 1, 1);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), return_eip);
    }

    #[test]
    fn io_permission_denies_privileged_io_for_16_bit_tss_without_bitmap() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = 3; // CPL 3
        cpu.state.eflags &= !(3 << 12); // IOPL 0
        cpu.tr = TaskRegister {
            selector: 0x28, base: 0x7000_0000, limit: 0x2c,
            kind: TssDescriptorKind::Busy16, valid: true,
        };

        assert!(cpu.check_io_permission32(&mut mapped, 0x80, 1).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));

        cpu.state.eflags |= 3 << 12;
        cpu.pending_guest_fault = None;
        assert!(cpu.check_io_permission32(&mut mapped, 0x80, 1).is_ok());
    }

    #[test]
    fn io_privilege_level_three_bypasses_tss_bitmap() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.cs.selector = 0x1b;
        cpu.state.eflags |= 3 << 12; // IOPL=3.
        assert!(cpu.check_io_permission32(&mut mapped, 0xffff, 4).is_ok());
        assert!(cpu.pending_guest_fault.is_none());
    }

    #[test]
    fn tss_io_bitmap_denies_set_bits_and_allows_clear_bits() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0; 0x100]).unwrap();
        cpu.memory.write_slice(tss_base + 102, &104u16.to_le_bytes()).unwrap();
        cpu.memory.write_slice(tss_base + 120, &[0x01]).unwrap(); // port 0x80 denied
        cpu.tr = TaskRegister { selector: 0x28, base: tss_base, limit: 0xff, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.cs.selector = 0x1b; // CPL3, IOPL0.

        assert!(cpu.check_io_permission32(&mut mapped, 0x80, 1).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
        cpu.pending_guest_fault = None;
        assert!(cpu.check_io_permission32(&mut mapped, 0x81, 1).is_ok());
    }

    #[test]
    fn tss_io_bitmap_checks_every_port_bit_in_multi_byte_access() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0; 0x100]).unwrap();
        cpu.memory.write_slice(tss_base + 102, &104u16.to_le_bytes()).unwrap();
        cpu.memory.write_slice(tss_base + 121, &[0x01]).unwrap(); // port 0x88 denied
        cpu.tr = TaskRegister { selector: 0x28, base: tss_base, limit: 0xff, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.cs.selector = 0x1b;

        assert!(cpu.check_io_permission32(&mut mapped, 0x87, 2).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
    }

    #[test]
    fn vm86_io_bypasses_bitmap_only_at_iopl_three() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags |= (1 << 17) | (3 << 12);
        assert!(cpu.check_io_permission32(&mut mapped, 0x80, 1).is_ok());
        cpu.state.eflags = (cpu.state.eflags & !(3 << 12)) | (2 << 12);
        assert!(cpu.check_io_permission32(&mut mapped, 0x80, 1).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
    }

    #[test]
    fn tss_io_bitmap_limit_overrun_denies_port_access() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0; 0x100]).unwrap();
        cpu.memory.write_slice(tss_base + 102, &104u16.to_le_bytes()).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: tss_base, limit: 119, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.cs.selector = 0x1b;

        assert!(cpu.check_io_permission32(&mut mapped, 0x80, 1).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0)));
    }

    #[test]
    fn execution_breakpoint_stops_before_instruction_and_sets_dr6() {
        let mut mapped = image(&[0xb8, 0x78, 0x56, 0x34, 0x12, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.debug_registers[0] = mapped.entrypoint_va;
        cpu.debug_registers[7] = 1; // L0, execution breakpoint.
        let instruction_eip = cpu.state.eip;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.debug_registers[6] & 1, 1);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), instruction_eip);
    }

    #[test]
    fn cr4_de_enables_io_breakpoints_and_disables_dr4_dr5_aliases() {
        let mut mapped = image(&[
            0x0f, 0x22, 0xe0, // mov cr4,eax
            0x0f, 0x21, 0xe0, // mov eax,dr4 -> #UD when DE=1
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 1 << 3;
        assert_eq!(cpu.step_inner_unchecked(&mut mapped, None).unwrap(), None);
        assert_eq!(cpu.cr4 & (1 << 3), 1 << 3);
        assert!(cpu.step_inner_unchecked(&mut mapped, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidOpcode));
    }

    #[test]
    fn debug_register_general_detect_traps_mov_dr_and_clears_gd() {
        let mut mapped = image(&[0x0f, 0x21, 0xf0, 0x90]); // mov eax, dr6
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.debug_registers[7] |= 1 << 13; // GD
        let instruction_eip = cpu.state.eip;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.debug_registers[7] & (1 << 13), 0);
        assert_ne!(cpu.debug_registers[6] & (1 << 13), 0); // DR6.BD
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), instruction_eip);
    }

    #[test]
    fn data_read_breakpoint_traps_after_instruction_and_sets_dr6() {
        let mut mapped = image(&[0xa1, 0x00, 0x10, 0x00, 0x00, 0x90]); // mov eax,[0x1000]
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x1000).unwrap();
        cpu.memory.write_u32(0x1000, 0xdec0_adde).unwrap();
        cpu.debug_registers[0] = 0x1000;
        cpu.debug_registers[7] = 1 | (3 << 16);
        let return_eip = mapped.entrypoint_va + 5;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0xdec0_adde);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.debug_registers[6] & 1, 1);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), return_eip);
    }

    #[test]
    fn resume_flag_suppresses_one_execution_breakpoint() {
        let mut mapped = image(&[0xb8, 0x78, 0x56, 0x34, 0x12, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 15 };
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0],
        ).unwrap();
        let handler = 0x0040_3000u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &gate).unwrap();
        cpu.debug_registers[0] = mapped.entrypoint_va;
        cpu.debug_registers[7] = 1;
        cpu.state.eflags |= 1 << 16; // RF suppresses the matching execution breakpoint.

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.state.eip, mapped.entrypoint_va + 5);
        assert_eq!(cpu.debug_registers[6] & 1, 0);
        assert_eq!(cpu.state.eflags & (1 << 16), 0);
    }

    #[test]
    fn mov_debug_registers_round_trip_dr6_and_dr7() {
        let mut mapped = image(&[
            0x0f, 0x23, 0xf0, // mov dr6, eax
            0x0f, 0x21, 0xf0, // mov eax, dr6
            0x0f, 0x23, 0xf8, // mov dr7, eax
            0x0f, 0x21, 0xf8, // mov eax, dr7
        ]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x0000_8001;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.debug_registers[6], 0xffff_8ff1);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0xffff_8ff1);

        cpu.state.eax = 0x0000_03ff;
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.debug_registers[7], 0x0000_07ff);
        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.state.eax, 0x0000_07ff);
    }

    #[test]
    fn incoming_tss_debug_trap_is_delivered_after_task_gate_error_code_push() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7fff_ec00;
        let idt_base = 0x7fff_ed00;
        let old_tss_base = 0x7000_0000;
        let new_tss_base = 0x7000_1000;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 3 * 8 + 7 };
        cpu.memory.map_stack_region(old_tss_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(new_tss_base, 0x1000).unwrap();

        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x28];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[24..32].copy_from_slice(&encode_tss(new_tss_base, 0x89));
        gdt[32..40].copy_from_slice(&encode_tss(old_tss_base, 0x8b));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(old_tss_base, &[0; TaskState32::BYTE_LEN]).unwrap();

        let handler = 0x0040_3000u32;
        let debug_gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0, 0, 0x8e,
            (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(idt_base + 8, &debug_gate).unwrap();
        cpu.memory.write_slice(idt_base + 24, &[0, 0, 0x18, 0, 0, 0x85, 0, 0]).unwrap();

        let mut new_tss = [0u8; TaskState32::BYTE_LEN];
        new_tss[32..36].copy_from_slice(&0x0040_2000u32.to_le_bytes());
        new_tss[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        new_tss[56..60].copy_from_slice(&0x7fff_ef00u32.to_le_bytes());
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
            new_tss[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        new_tss[100] = 1; // TSS.T: request a task-switch debug trap.
        new_tss[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(new_tss_base, &new_tss).unwrap();
        cpu.tr = TaskRegister { selector: 0x20, base: old_tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };

        let return_eip = mapped.entrypoint_va;
        cpu.deliver_software_interrupt(
            &mut mapped, 3, return_eip, false, Some(0xdead_beef),
        ).unwrap();
        assert!(cpu.pending_task_debug_trap);
        assert_ne!(cpu.debug_registers[6] & (1 << 15), 0); // DR6.BT
        assert_eq!(cpu.state.eip, 0x0040_2000);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp).unwrap(), 0xdead_beef);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert!(!cpu.pending_task_debug_trap);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp + 12).unwrap(), 0xdead_beef);
    }

    #[test]
    fn idt_task_gate_enters_16_bit_tss_and_pushes_error_code() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let idt_base = 0x7000_1000;
        let old_tss = 0x7100_0000;
        let new_tss = 0x7200_0000;
        for base in [gdt_base, idt_base, old_tss, new_tss] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.memory.map_stack_region(0x5000, 0x1000).unwrap();
        cpu.memory.write_slice(0x5ffc, &[0x5a, 0xa5]).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        cpu.idtr = DescriptorTableRegister { base: idt_base, limit: 3 * 8 + 7 };
        let encode_tss = |base: u32, limit: u16, access: u8| [
            limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
            (base >> 16) as u8, access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0x8f, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0x8f, 0]);
        gdt[0x28..0x30].copy_from_slice(&encode_tss(old_tss, 0x67, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(new_tss, 0x2c, 0x81));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(old_tss, &[0; TaskState32::BYTE_LEN]).unwrap();
        let mut incoming = [0u8; TaskState16::BYTE_LEN];
        for (offset, value) in [
            (14, 0x2345u16), (16, 0x0202), (18, 0x1111), (26, 0x6000),
            (34, 0x10), (36, 0x08), (38, 0x10), (40, 0x10), (42, 0),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(new_tss, &incoming).unwrap();
        let task_gate = [0, 0, 0x30, 0, 0, 0x85, 0, 0];
        cpu.memory.write_slice(idt_base + 3 * 8, &task_gate).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: old_tss, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };

        let return_eip = mapped.entrypoint_va;
        cpu.deliver_software_interrupt(
            &mut mapped, 3, return_eip, false, Some(0xdead_beef),
        ).unwrap();
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
        assert_eq!(cpu.state.eip, 0x2345);
        assert_ne!(cpu.state.eflags & (1 << 14), 0);
        assert_eq!(cpu.state.esp, 0xffff_5ffe);
        assert_eq!(cpu.memory.read_u16(0x5ffe).unwrap(), 0xbeef);
        assert_eq!(cpu.memory.read_slice(0x5ffc, 2).unwrap(), &[0x5a, 0xa5]);
        assert_eq!(cpu.memory.read_u16(new_tss).unwrap(), 0x28);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x8b]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x83]);

        // Execute NT IRET from the newly entered 16-bit task. The task gate
        // must have created a backlink to the original 32-bit task, and IRET
        // must unwind that nested task relationship.
        cpu.state.eip = mapped.entrypoint_va;
        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.tr.selector, 0x28);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy32);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.state.eflags & (1 << 14), 0);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x81]);
        assert_eq!(cpu.memory.read_u16(new_tss).unwrap(), 0x28);
    }

    #[test]
    fn task_gate_validation_reports_idt_and_target_tss_faults() {
        let mut malformed = image(&[0x90]);
        let mut malformed_cpu = Cpu::new(&malformed, 0x7fff_f000).unwrap();
        malformed_cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        malformed_cpu.memory.write_slice(0x7fff_ed18, &[0,0,0x18,0,0,0x85,1,0]).unwrap();
        let return_eip = malformed.entrypoint_va;
        assert!(malformed_cpu.deliver_software_interrupt(&mut malformed, 3, return_eip, false, None).is_err());
        assert_eq!(malformed_cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x1a)));

        let mut absent = image(&[0x90]);
        let mut absent_cpu = Cpu::new(&absent, 0x7fff_f000).unwrap();
        absent_cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        absent_cpu.memory.write_slice(0x7fff_ed18, &[0,0,0x18,0,0,0x05,0,0]).unwrap();
        assert!(absent_cpu.deliver_software_interrupt(&mut absent, 3, return_eip, false, None).is_err());
        assert_eq!(absent_cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x1a)));

        let mut busy = image(&[0x90]);
        let mut busy_cpu = Cpu::new(&busy, 0x7fff_f000).unwrap();
        busy_cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        busy_cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x1f };
        busy_cpu.memory.write_slice(0x7fff_ec18, &[0x67,0,0,0xe0,0xff,0x8b,0,0x7f]).unwrap();
        busy_cpu.memory.write_slice(0x7fff_ed18, &[0,0,0x18,0,0,0x85,0,0]).unwrap();
        assert!(busy_cpu.deliver_software_interrupt(&mut busy, 3, return_eip, false, None).is_err());
        assert_eq!(busy_cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x18)));

        let mut not_present_tss = image(&[0x90]);
        let mut not_present_cpu = Cpu::new(&not_present_tss, 0x7fff_f000).unwrap();
        not_present_cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        not_present_cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x1f };
        not_present_cpu.memory.write_slice(0x7fff_ec18, &[0x67,0,0,0xe0,0xff,0x09,0,0x7f]).unwrap();
        not_present_cpu.memory.write_slice(0x7fff_ed18, &[0,0,0x18,0,0,0x85,0,0]).unwrap();
        assert!(not_present_cpu.deliver_software_interrupt(&mut not_present_tss, 3, return_eip, false, None).is_err());
        assert_eq!(not_present_cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x18)));
    }

    #[test]
    fn task_gate_software_interrupt_enforces_gate_dpl() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.cs.selector = 0x1b;
        cpu.memory.write_slice(0x7fff_ed18, &[0,0,0x18,0,0,0x85,0,0]).unwrap();
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, true, None).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x1a)));
    }

    #[test]
    fn absent_idt_gate_raises_typed_np_with_idt_error_code() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        let target = mapped.entrypoint_va;
        let gate = [target as u8,(target>>8) as u8,0x08,0,0,0x0e,(target>>16) as u8,(target>>24) as u8];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, false, None)
            .unwrap_err().contains("gate not present"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x1a)));
    }

    #[test]
    fn idt_limit_violation_raises_typed_gp_with_idt_error_code() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 0x17 };
        let return_eip = mapped.entrypoint_va;
        assert!(cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, false, None)
            .unwrap_err().contains("exceeds IDTR limit"));
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x1a)));
    }

    #[test]
    fn stdcall_provider_cleans_its_stack_arguments() {
        let mut mapped = dispatch_image(0x7ffe_0128);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            super::super::compat::ImportSymbol::Name("lstrlenA".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let string_address = 0x7fff_ee00u32;
        cpu.memory.write_slice(string_address, b"abc\0").unwrap();
        cpu.push(string_address).unwrap();
        let original_esp = cpu.state.esp;
        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eax, 3);
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.esp, original_esp + 4);
    }

    #[test]
    fn directdraw_create_populates_guest_com_object_and_returns_ddraw_ok() {
        let mut mapped = dispatch_image(0x7ffe_0248);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_ddraw(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "DDRAW.dll",
            super::super::compat::ImportSymbol::Name("DirectDrawCreate".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let storage = 0x7fff_ee00u32;
        cpu.memory.write_u32(storage, 0).unwrap();
        cpu.push(0).unwrap(); // pUnkOuter
        cpu.push(storage).unwrap(); // lplpDD
        cpu.push(0).unwrap(); // lpGUID
        let original_esp = cpu.state.esp;
        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.eax, 0);
        assert_eq!(cpu.state.esp, original_esp + 12);
        let object = cpu.read_guest_u32(storage).unwrap();
        assert_ne!(object, 0);
        let vtable = cpu.read_guest_u32(object).unwrap();
        assert_eq!(cpu.read_guest_u32(object + 4).unwrap(), 1);
        for index in [0usize, 11, 20, 23] {
            assert_eq!(
                cpu.read_guest_u32(vtable + index as u32 * 4).unwrap(),
                super::super::dispatch::ddraw_method_provider_address(index)
            );
        }
    }

    #[test]
    fn refuses_instruction_fetch_from_non_executable_section() {
        let mut mapped = image(&[0x90]);
        mapped.sections[0].executable = false;
        assert!(Cpu::new(&mapped, 0x7fff_f000).is_err());
    }

    #[test]
    fn window_creation_reevaluates_wndproc_and_honors_nccreate_failure() {
        let mut mapped = image(&[0x90; 0x60]);
        let registry = GuestCallRegistry::new();
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000u32;
        let hook = 0x0040_1020u32;
        let old_proc = 0x0040_1030u32;
        let new_proc = 0x0040_1040u32;
        let return_address = 0x0040_1050u32;
        crt.window_proc.insert(hwnd, old_proc);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let make_frame =
            |phase: WindowPhase, hook_state: Option<(u32, Vec<u32>)>| PendingGuestCallbacks {
                return_address,
                cleanup_bytes: 0,
                callbacks: Vec::new(),
                next_index: 0,
                final_eax: None,
                window_creation: Some(WindowCreationState {
                    hwnd,
                    create_struct: 0x1234_0000,
                    phase,
                    hook: hook_state,
                }),
            };
        let frame = make_frame(WindowPhase::Start, Some((hook, vec![3, hwnd, 0x1234])));
        cpu.advance_window_creation(&mut mapped, &registry, &mut crt, frame)
            .unwrap();
        assert_eq!(cpu.state.eip, hook);
        assert_eq!(cpu.pending_callbacks.len(), 1);
        // The hook subclasses the window before returning.
        crt.window_proc.insert(hwnd, new_proc);
        let frame = cpu.pending_callbacks.pop().unwrap();
        cpu.advance_window_creation(&mut mapped, &registry, &mut crt, frame)
            .unwrap();
        assert_eq!(cpu.state.eip, new_proc);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp + 4).unwrap(), hwnd);
        assert_eq!(cpu.read_guest_u32(cpu.state.esp + 8).unwrap(), 0x81);
        // WM_NCCREATE returning FALSE destroys the window and returns NULL.
        let frame = cpu.pending_callbacks.pop().unwrap();
        cpu.state.eax = 0;
        cpu.advance_window_creation(&mut mapped, &registry, &mut crt, frame)
            .unwrap();
        assert_eq!(cpu.state.eip, return_address);
        assert_eq!(cpu.state.eax, 0);
        assert!(!crt.window_proc.contains_key(&hwnd));
        assert!(cpu.pending_callbacks.is_empty());
        // WM_CREATE returning zero succeeds and returns the HWND.
        crt.window_proc.insert(hwnd, new_proc);
        let frame = make_frame(WindowPhase::AfterCreate, None);
        cpu.state.eax = 0;
        cpu.advance_window_creation(&mut mapped, &registry, &mut crt, frame)
            .unwrap();
        assert_eq!(cpu.state.eip, return_address);
        assert_eq!(cpu.state.eax, hwnd);
        // WM_CREATE returning -1 fails and destroys the window.
        crt.window_proc.insert(hwnd, new_proc);
        let frame = make_frame(WindowPhase::AfterCreate, None);
        cpu.state.eax = u32::MAX;
        cpu.advance_window_creation(&mut mapped, &registry, &mut crt, frame)
            .unwrap();
        assert_eq!(cpu.state.eip, return_address);
        assert_eq!(cpu.state.eax, 0);
        assert!(!crt.window_proc.contains_key(&hwnd));
    }

    #[test]
    fn cbw_sign_extends_al_into_ax_only() {
        let mut mapped = image(&[0x66, 0x98, 0x66, 0x98, 0x98]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eax = 0x1234_5680;
        cpu.run(&mut mapped, 1).unwrap();
        assert_eq!(cpu.state.eax, 0x1234_ff80);
        cpu.state.eax = 0xdead_007f;
        cpu.state.eip = 0x0040_1002;
        cpu.run(&mut mapped, 1).unwrap();
        assert_eq!(cpu.state.eax, 0xdead_007f);
        cpu.state.eax = 0x0000_8001;
        cpu.state.eip = 0x0040_1004;
        cpu.run(&mut mapped, 1).unwrap();
        assert_eq!(cpu.state.eax, 0xffff_8001);
    }

    #[test]
    fn get_username_reports_required_size_and_writes_guest_buffer() {
        let mut mapped = dispatch_image(0x7ffe_03c0);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_advapi32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "ADVAPI32.dll",
            super::super::compat::ImportSymbol::Name("GetUserNameA".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let buffer = 0x7fff_ee00u32;
        let size_ptr = 0x7fff_eef0u32;
        cpu.memory.write_u32(size_ptr, 32).unwrap();
        cpu.push(size_ptr).unwrap();
        cpu.push(buffer).unwrap();
        cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .unwrap();
        assert_eq!(cpu.state.eax, 1);
        assert_eq!(cpu.memory.read_u32(size_ptr).unwrap(), 7);
        assert_eq!(&cpu.memory.read_slice(buffer, 7).unwrap(), b"Recoil\0");

        let mut small_mapped = dispatch_image(0x7ffe_03c0);
        let mut small_cpu = Cpu::new(&small_mapped, 0x7fff_f000).unwrap();
        let small_buffer = 0x7fff_ed00u32;
        let small_size = 0x7fff_edf0u32;
        small_cpu.memory.write_u32(small_size, 3).unwrap();
        small_cpu.push(small_size).unwrap();
        small_cpu.push(small_buffer).unwrap();
        let mut small_crt = CrtState::default();
        small_cpu
            .run_with_dispatch(&mut small_mapped, 1, &registry, &slots, &mut small_crt)
            .unwrap();
        assert_eq!(small_cpu.state.eax, 0);
        assert_eq!(small_cpu.memory.read_u32(small_size).unwrap(), 7);
        assert_eq!(small_crt.last_error, 122);
    }

    #[test]
    fn system_parameters_info_writes_work_area_rect() {
        let mut mapped = dispatch_image(0x7ffe_02e0);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "USER32.dll",
            super::super::compat::ImportSymbol::Name("SystemParametersInfoA".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let rect = 0x7fff_ee00u32;
        cpu.push(0).unwrap();
        cpu.push(rect).unwrap();
        cpu.push(0).unwrap();
        cpu.push(0x30).unwrap();
        let original_esp = cpu.state.esp;
        cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .unwrap();
        assert_eq!(cpu.state.eax, 1);
        assert_eq!(cpu.state.esp, original_esp + 16);
        assert_eq!(cpu.memory.read_u32(rect).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(rect + 4).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(rect + 8).unwrap(), 1024);
        assert_eq!(cpu.memory.read_u32(rect + 12).unwrap(), 768);
    }

    #[test]
    fn directdraw_create_surface_creates_guest_surface_object() {
        let target = super::super::dispatch::ddraw_method_provider_address(6);
        let mut mapped = dispatch_image(target);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_ddraw(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "DDRAW.dll",
            super::super::compat::ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        let mut crt = CrtState::default();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let description = 0x7fff_ee00u32;
        let output = 0x7fff_eef0u32;
        // DDSURFACEDESC: 640x480 16-bit offscreen plain surface.
        cpu.memory.write_u32(description, 120).unwrap();
        cpu.memory
            .write_u32(description + 4, 0x0001 | 0x0002 | 0x0004 | 0x1000)
            .unwrap();
        cpu.memory.write_u32(description + 72, 32).unwrap();
        cpu.memory.write_u32(description + 8, 480).unwrap();
        cpu.memory.write_u32(description + 12, 640).unwrap();
        cpu.memory.write_u32(description + 76, 0x40).unwrap();
        cpu.memory.write_u32(description + 84, 16).unwrap();
        cpu.memory.write_u32(description + 104, 0x40).unwrap();
        cpu.memory.write_u32(output, 0).unwrap();
        cpu.push(0).unwrap();
        cpu.push(output).unwrap();
        cpu.push(description).unwrap();
        cpu.push(0x7000_0000).unwrap();
        let original_esp = cpu.state.esp;
        cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
            .unwrap();
        assert_eq!(cpu.state.eax, 0);
        assert_eq!(cpu.state.esp, original_esp + 16);
        let surface = cpu.read_guest_u32(output).unwrap();
        assert_ne!(surface, 0);
        let vtable = cpu.read_guest_u32(surface).unwrap();
        assert_eq!(cpu.read_guest_u32(surface + 4).unwrap(), 1);
        assert_eq!(
            cpu.read_guest_u32(vtable).unwrap(),
            super::super::dispatch::ddraw_surface_method_provider_address(0)
        );
        let created = crt.ddraw.surfaces.get(&surface).unwrap();
        assert_eq!((created.width, created.height, created.bpp), (640, 480, 16));
        assert_eq!(created.pitch, 1280);
        assert_ne!(created.pixels, 0);
    }

    fn eh_prolog_dispatch() -> (
        MappedImage,
        GuestCallRegistry,
        BTreeMap<u32, ImportIdentity>,
        CrtState,
    ) {
        let mapped = dispatch_image(0x7ffe_007c);
        let mut registry = GuestCallRegistry::new();
        super::super::dispatch::register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            super::super::compat::ImportSymbol::Name("_EH_prolog".into()),
        );
        let slots = BTreeMap::from([(0x0040_2000, identity)]);
        (mapped, registry, slots, CrtState::default())
    }

    #[test]
    fn eh_prolog_call_builds_retail_seh_frame_and_returns_to_callsite() {
        let (mut mapped, registry, slots, mut crt) = eh_prolog_dispatch();
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let outer_return = 0x0040_1080u32;
        cpu.push(outer_return).unwrap();
        let entry_esp = cpu.state.esp;
        let old_ebp = 0x1122_3344u32;
        let old_fs0 = 0x5566_7788u32;
        let handler = 0x0040_1040u32;
        cpu.state.ebp = old_ebp;
        cpu.state.eax = handler;
        cpu.memory.write_u32(TEB_BASE, old_fs0).unwrap();

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );

        let frame = entry_esp - 16;
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.eax, 0x0040_1006);
        assert_eq!(cpu.state.ebp, entry_esp - 4);
        assert_eq!(cpu.state.esp, frame);
        assert_eq!(cpu.read_guest_u32(TEB_BASE).unwrap(), frame);
        assert_eq!(cpu.read_guest_u32(frame).unwrap(), old_fs0);
        assert_eq!(cpu.read_guest_u32(frame + 4).unwrap(), handler);
        assert_eq!(cpu.read_guest_u32(frame + 8).unwrap(), u32::MAX);
        assert_eq!(cpu.read_guest_u32(frame + 12).unwrap(), old_ebp);
        assert_eq!(cpu.read_guest_u32(entry_esp).unwrap(), outer_return);
    }

    #[test]
    fn eh_prolog_tail_jump_builds_same_seh_frame_and_returns_to_thunk_caller() {
        let (mut mapped, registry, slots, mut crt) = eh_prolog_dispatch();
        mapped.bytes[0x1001] = 0x25; // FF 25 disp32: import thunk tail jump.
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let return_address = 0x0040_1060u32;
        cpu.push(return_address).unwrap();
        let entry_esp = cpu.state.esp;
        let old_ebp = 0x2233_4455u32;
        let old_fs0 = 0x6677_8899u32;
        let handler = 0x0040_1070u32;
        cpu.state.ebp = old_ebp;
        cpu.state.eax = handler;
        cpu.memory.write_u32(TEB_BASE, old_fs0).unwrap();

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );

        let frame = entry_esp - 12;
        assert_eq!(cpu.state.eip, return_address);
        assert_eq!(cpu.state.eax, return_address);
        assert_eq!(cpu.state.ebp, entry_esp);
        assert_eq!(cpu.state.esp, frame);
        assert_eq!(cpu.read_guest_u32(TEB_BASE).unwrap(), frame);
        assert_eq!(cpu.read_guest_u32(frame).unwrap(), old_fs0);
        assert_eq!(cpu.read_guest_u32(frame + 4).unwrap(), handler);
        assert_eq!(cpu.read_guest_u32(frame + 8).unwrap(), u32::MAX);
        assert_eq!(cpu.read_guest_u32(frame + 12).unwrap(), old_ebp);
    }

    #[test]
    fn eh_prolog_rejects_guest_stack_boundary_without_mutation() {
        for tail_jump in [false, true] {
            let (mut mapped, registry, slots, mut crt) = eh_prolog_dispatch();
            if tail_jump {
                mapped.bytes[0x1001] = 0x25;
            }
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let stack_base = cpu.memory.stack_base;
            if tail_jump {
                cpu.memory.write_u32(stack_base + 8, 0x0040_1060).unwrap();
                cpu.state.esp = stack_base + 8;
            } else {
                cpu.state.esp = stack_base + 12;
            }
            let old_ebp = 0x1234_5678u32;
            let old_fs0 = 0x9abc_def0u32;
            let handler = 0x0040_1040u32;
            let start_eip = cpu.state.eip;
            cpu.state.ebp = old_ebp;
            cpu.state.eax = handler;
            cpu.memory.write_u32(TEB_BASE, old_fs0).unwrap();
            let stack_before = cpu.memory.read_slice(stack_base, 32).unwrap().to_vec();

            let error = cpu
                .run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt)
                .unwrap_err();
            assert!(
                error.contains("leaves guest stack"),
                "tail={tail_jump}: {error}"
            );
            assert_eq!(cpu.state.eip, start_eip);
            assert_eq!(cpu.state.eax, handler);
            assert_eq!(cpu.state.ebp, old_ebp);
            assert_eq!(
                cpu.state.esp,
                if tail_jump {
                    stack_base + 8
                } else {
                    stack_base + 12
                }
            );
            assert_eq!(cpu.read_guest_u32(TEB_BASE).unwrap(), old_fs0);
            assert_eq!(cpu.memory.read_slice(stack_base, 32).unwrap(), stack_before);
            assert_eq!(cpu.instructions_executed, 0);
        }
    }

    #[test]
    fn eh_prolog_epilogue_restores_fs0_ebp_and_esp() {
        let (mut mapped, registry, slots, mut crt) = eh_prolog_dispatch();
        let epilogue = [
            0x8b, 0x4d, 0xf4, // mov ecx, [ebp-0xc]
            0x64, 0x89, 0x0d, 0x00, 0x00, 0x00, 0x00, // mov fs:[0], ecx
            0x8b, 0xe5, // mov esp, ebp
            0x5d, // pop ebp
            0xc3, // ret
        ];
        mapped.bytes[0x1006..0x1006 + epilogue.len()].copy_from_slice(&epilogue);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let outer_return = 0x0040_1080u32;
        cpu.push(outer_return).unwrap();
        let entry_esp = cpu.state.esp;
        let old_ebp = 0x1122_3344u32;
        let old_fs0 = 0x5566_7788u32;
        let handler = 0x0040_1040u32;
        cpu.state.ebp = old_ebp;
        cpu.state.eax = handler;
        cpu.memory.write_u32(TEB_BASE, old_fs0).unwrap();

        assert_eq!(
            cpu.run_with_dispatch(&mut mapped, 6, &registry, &slots, &mut crt)
                .unwrap(),
            StopReason::StepLimit
        );

        assert_eq!(cpu.instructions_executed, 6);
        assert_eq!(cpu.state.eip, outer_return);
        assert_eq!(cpu.state.eax, 0x0040_1006);
        assert_eq!(cpu.state.ecx, old_fs0);
        assert_eq!(cpu.state.ebp, old_ebp);
        assert_eq!(cpu.state.esp, entry_esp + 4);
        assert_eq!(cpu.read_guest_u32(TEB_BASE).unwrap(), old_fs0);
    }

    #[test]
    fn guest_heap_aligned_allocations_honor_64k_granularity() {
        let mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let first = cpu.memory.allocate(0x18).unwrap();
        assert_eq!(first, 0x6000_0000);
        assert_eq!(cpu.memory.allocation_size(first).unwrap(), 0x18);

        let aligned = cpu.memory.allocate_aligned(0x2001, 0x10000).unwrap();
        assert_eq!(aligned, 0x6001_0000);
        assert_eq!(aligned & 0xffff, 0);
        assert_eq!(cpu.memory.allocation_size(aligned).unwrap(), 0x2001);
        cpu.memory.write_u32(aligned + 0x1ffd, 0xdead_beef).unwrap();
        assert_eq!(cpu.memory.read_u32(aligned + 0x1ffd).unwrap(), 0xdead_beef);

        let second = cpu.memory.allocate_aligned(0x1000, 0x10000).unwrap();
        assert_eq!(second, 0x6002_0000);
        assert!(second >= aligned + 0x2001);
        assert_eq!(
            cpu.memory.allocate_aligned(0x1000, 0).unwrap_err(),
            "invalid guest heap alignment 0x0"
        );
        assert_eq!(
            cpu.memory.allocate_aligned(0x1000, 3).unwrap_err(),
            "invalid guest heap alignment 0x3"
        );
        cpu.memory.free(aligned).unwrap();
        assert_eq!(
            cpu.memory.allocation_size(aligned).unwrap_err(),
            format!("unknown guest heap allocation at {aligned:#010x}")
        );
    }

    #[test]
    fn stack_pointer_adjustment_supports_independent_privilege_stack_regions() {
        let mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let base = 0x7000_0000;
        let top = base + 0x4000;
        cpu.memory.map_stack_region(base, 0x4000).unwrap();
        cpu.state.esp = top - 4;
        cpu.adjust_esp(4).unwrap();
        assert_eq!(cpu.state.esp, top);
        cpu.adjust_esp(-4).unwrap();
        assert_eq!(cpu.state.esp, top - 4);
        // Pointer arithmetic itself is legal; dereferencing unmapped memory is not.
        cpu.state.esp = 0x7100_0000;
        cpu.adjust_esp(-4).unwrap();
        assert_eq!(cpu.state.esp, 0x70ff_fffc);
        assert!(cpu.memory.read_u32(cpu.state.esp).is_err());
    }

    #[test]
    fn guest_memory_maps_independent_bounded_stack_regions() {
        let mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let base = 0x7000_0000;
        let top = base + 0x4000;
        assert_eq!(cpu.memory.map_stack_region(base, 0x4000).unwrap(), base);
        cpu.memory.write_u32(top - 4, 0xfeed_beef).unwrap();
        assert_eq!(cpu.memory.read_u32(top - 4).unwrap(), 0xfeed_beef);
        assert!(cpu.memory.contains(top - 4, 4));
        assert!(!cpu.memory.contains(top - 2, 4));
        assert!(cpu.memory.read_u32(top - 2).is_err());
        assert!(cpu.memory.map_stack_region(base + 0x1000, 0x2000).is_err());
        assert!(cpu.memory.map_stack_region(TEB_BASE, 0x1000).is_err());
        assert!(cpu.memory.map_stack_region(0xffff_f000, 0x2000).is_err());
        assert!(cpu.memory.map_stack_region(0x7100_0000, 0).is_err());
        assert!(cpu.memory.map_stack_region(0x7100_0001, 0x1000).is_err());
        assert!(cpu.memory.map_stack_region(0x7100_0000, 0x1001).is_err());
        let second = 0x7100_0000;
        cpu.memory.map_stack_region(second, 0x2000).unwrap();
        cpu.memory.write_u32(second, 0x1234_5678).unwrap();
        assert_eq!(cpu.memory.read_u32(second).unwrap(), 0x1234_5678);
    }



    #[test]
    fn task_switch_preparation_stages_outgoing_state_and_validates_target_without_mutation() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let outgoing_base = 0x7000_0000;
        let incoming_base = 0x7100_0000;
        cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(incoming_base, 0x1000).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(incoming_base, &[0; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.state.eip = 0x0040_1000;
        cpu.state.eax = 0x1234_5678;
        let before = cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap().to_vec();
        let target = TssDescriptor {
            selector: 0x30, base: incoming_base, limit: 0x67,
            dpl: 0, present: true, kind: TssDescriptorKind::Available32,
        };
        let plan = cpu.prepare_task_switch(&mut mapped, target, TaskSwitchReason::Call, 0x0040_1005).unwrap();
        assert_eq!(plan.reason, TaskSwitchReason::Call);
        assert_eq!(plan.outgoing_descriptor.selector, 0x28);
        assert_eq!(plan.incoming_descriptor.selector, 0x30);
        assert_eq!(plan.outgoing_state.u32_at(32).unwrap(), 0x0040_1005);
        assert_eq!(plan.outgoing_state.u32_at(40).unwrap(), 0x1234_5678);
        assert_eq!(cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap(), before);
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.tr.selector, 0x28);
    }







    #[test]
    fn committed_task_switch_loads_incoming_registers_cr3_and_segment_caches() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let incoming_base = 0x7200_0000;
        for base in [gdt_base, outgoing_base, incoming_base] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        gdt[0x28..0x30].copy_from_slice(&encode_tss(outgoing_base, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(incoming_base, 0x89));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();

        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        for (offset, value) in [
            (28, 0u32), (32, 0x0040_1234), (36, 0x0000_0202),
            (40, 0x1111_1111), (44, 0x2222_2222), (48, 0x3333_3333),
            (52, 0x4444_4444), (56, 0x7200_0f00), (60, 0x5555_5555),
            (64, 0x6666_6666), (68, 0x7777_7777),
        ] {
            incoming[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(incoming_base, &incoming).unwrap();

        cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.debug_registers[7] = 0x0000_07ff;
        let target = TssDescriptor::from_fields(0x30, incoming_base, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(&mut mapped, target, TaskSwitchReason::Call, 0x0040_1005).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        cpu.load_incoming_task_state(&mut mapped, &plan).unwrap();

        assert_eq!(cpu.cr3, 0);
        assert_eq!(cpu.state.eip, 0x0040_1234);
        assert_eq!(cpu.state.eflags & (1 << 14), 1 << 14);
        assert_eq!((cpu.state.eax, cpu.state.ecx, cpu.state.edx, cpu.state.ebx),
            (0x1111_1111, 0x2222_2222, 0x3333_3333, 0x4444_4444));
        assert_eq!((cpu.state.esp, cpu.state.ebp, cpu.state.esi, cpu.state.edi),
            (0x7200_0f00, 0x5555_5555, 0x6666_6666, 0x7777_7777));
        assert_eq!((cpu.cs.selector, cpu.ss.selector, cpu.ds.selector, cpu.es.selector),
            (0x08, 0x10, 0x10, 0x10));
        assert!(cpu.cs.valid && cpu.ss.valid && cpu.ds.valid && cpu.es.valid);
        assert_eq!(cpu.cs_base, 0);
        assert_eq!(cpu.state.fs_base, 0);
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.debug_registers[7], 0x0000_06aa);
    }

    #[test]
    fn task_switch_metadata_commit_saves_old_task_and_installs_new_tr_and_ts() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let incoming_base = 0x7200_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(incoming_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let mut gdt = [0u8; 0x38];
        gdt[0x28..0x30].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x8b, 0, 0]);
        gdt[0x30..0x38].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x89, 0, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(incoming_base, &[0x5a; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.state.eip = 0x0040_1000;
        let incoming = TssDescriptor::from_fields(0x30, incoming_base, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(&mut mapped, incoming, TaskSwitchReason::Call, 0x0040_1005).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.tr.base, incoming_base);
        assert!(cpu.tr.valid);
        assert_ne!(cpu.cr0 & (1 << 3), 0);
        assert_eq!(cpu.memory.read_u32(outgoing_base + 32).unwrap(), 0x0040_1005);
        assert_eq!(cpu.memory.read_u32(outgoing_base + 28).unwrap(), 0xa5a5_a5a5); // Static CR3 preserved.
        assert_eq!(cpu.memory.read_slice(outgoing_base + 96, 2).unwrap(), &[0xa5, 0xa5]); // Static LDTR preserved.
        assert_eq!(cpu.memory.read_slice(outgoing_base + 102, 2).unwrap(), &[0xa5, 0xa5]); // I/O map base preserved.
        assert_eq!(
            u16::from_le_bytes(cpu.memory.read_slice(incoming_base, 2).unwrap().try_into().unwrap()),
            0x28
        );
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x8b]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x8b]);
    }

    #[test]
    fn task_switch_backlink_is_written_only_for_call_and_interrupt_reasons() {
        for (reason, expected) in [
            (TaskSwitchReason::Call, 0x28u16),
            (TaskSwitchReason::Interrupt, 0x28u16),
            (TaskSwitchReason::Jump, 0xa5a5u16),
            (TaskSwitchReason::Iret, 0xa5a5u16),
        ] {
            let mut mapped = image(&[0x90]);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let outgoing_base = 0x7000_0000;
            let incoming_base = 0x7100_0000;
            cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
            cpu.memory.map_stack_region(incoming_base, 0x1000).unwrap();
            cpu.memory.write_slice(outgoing_base, &[0; TaskState32::BYTE_LEN]).unwrap();
            cpu.memory.write_slice(incoming_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
            cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
            let target = TssDescriptor {
                selector: 0x30, base: incoming_base, limit: 0x67,
                dpl: 0, present: true,
                kind: if reason == TaskSwitchReason::Iret {
                    TssDescriptorKind::Busy32
                } else {
                    TssDescriptorKind::Available32
                },
            };
            let plan = cpu.prepare_task_switch(&mut mapped, target, reason, 0x1005).unwrap();
            cpu.commit_task_switch_backlink(&mut mapped, &plan).unwrap();
            assert_eq!(
                u16::from_le_bytes(cpu.memory.read_slice(incoming_base, 2).unwrap().try_into().unwrap()),
                expected,
                "{reason:?}"
            );
        }
    }

    #[test]
    fn incoming_task_nt_flag_follows_task_switch_reason_table() {
        let original = 0x0000_0202u32;
        assert_eq!(Cpu::incoming_task_eflags(original, TaskSwitchReason::Jump), original);
        assert_eq!(Cpu::incoming_task_eflags(original, TaskSwitchReason::Call), original | (1 << 14));
        assert_eq!(Cpu::incoming_task_eflags(original, TaskSwitchReason::Interrupt), original | (1 << 14));
        let with_nt = original | (1 << 14);
        assert_eq!(Cpu::incoming_task_eflags(with_nt, TaskSwitchReason::Jump), original);
        assert_eq!(Cpu::incoming_task_eflags(with_nt, TaskSwitchReason::Iret), with_nt);
    }

    #[test]
    fn task_switch_busy_commit_applies_call_jump_and_iret_effects() {
        for (reason, incoming_initial, incoming_final, outgoing_final) in [
            (TaskSwitchReason::Call, 0x89u8, 0x8b, 0x8b),
            (TaskSwitchReason::Jump, 0x89u8, 0x8b, 0x89),
            (TaskSwitchReason::Iret, 0x8bu8, 0x8b, 0x89),
        ] {
            let mut mapped = image(&[0x90]);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let gdt_base = 0x7000_0000;
            cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
            cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
            let mut gdt = [0u8; 0x38];
            gdt[0x28..0x30].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x8b, 0, 0]);
            gdt[0x30..0x38].copy_from_slice(&[0x67, 0, 0, 0, 0, incoming_initial, 0, 0]);
            cpu.memory.write_slice(gdt_base, &gdt).unwrap();
            let outgoing_base = 0x7100_0000;
            let incoming_base = 0x7200_0000;
            cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
            cpu.memory.map_stack_region(incoming_base, 0x1000).unwrap();
            cpu.memory.write_slice(outgoing_base, &[0; TaskState32::BYTE_LEN]).unwrap();
            cpu.memory.write_slice(incoming_base, &[0; TaskState32::BYTE_LEN]).unwrap();
            cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
            let incoming = TssDescriptor::from_fields(
                0x30, incoming_base, 0x67, incoming_initial,
            ).unwrap();
            let plan = cpu.prepare_task_switch(&mut mapped, incoming, reason, 0x1005).unwrap();
            cpu.commit_task_switch_busy_states(&mut mapped, &plan).unwrap();
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[outgoing_final], "{reason:?}");
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[incoming_final], "{reason:?}");
        }
    }

    #[test]
    fn tss_busy_state_update_preserves_16_bit_descriptor_type() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x0f };
        // Available 16-bit TSS descriptor, base=0x71000000, limit=0x2c.
        cpu.memory.write_slice(
            gdt_base + 8,
            &[0x2c, 0, 0, 0, 0, 0x81, 0, 0x71],
        ).unwrap();

        let busy = cpu.update_tss_descriptor_busy_state(
            &mut mapped, 0x08,
            TssDescriptorKind::Available16, TssDescriptorKind::Busy16,
        ).unwrap();
        assert_eq!(busy.kind, TssDescriptorKind::Busy16);
        assert_eq!(cpu.memory.read_slice(gdt_base + 13, 1).unwrap(), &[0x83]);

        let available = cpu.update_tss_descriptor_busy_state(
            &mut mapped, 0x08,
            TssDescriptorKind::Busy16, TssDescriptorKind::Available16,
        ).unwrap();
        assert_eq!(available.kind, TssDescriptorKind::Available16);
        assert_eq!(cpu.memory.read_slice(gdt_base + 13, 1).unwrap(), &[0x81]);
    }

    #[test]
    fn tss_busy_state_update_changes_only_the_descriptor_type_nibble() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x2f };
        let mut gdt = [0u8; 0x30];
        gdt[0x28..0x30].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x89, 0, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let busy = cpu.update_tss_descriptor_busy_state(
            &mut mapped, 0x28, TssDescriptorKind::Available32, TssDescriptorKind::Busy32,
        ).unwrap();
        assert_eq!(busy.kind, TssDescriptorKind::Busy32);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x8b]);
        let available = cpu.update_tss_descriptor_busy_state(
            &mut mapped, 0x28, TssDescriptorKind::Busy32, TssDescriptorKind::Available32,
        ).unwrap();
        assert_eq!(available.kind, TssDescriptorKind::Available32);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x89]);
    }

    #[test]
    fn tss_busy_state_update_rejects_unexpected_busy_state_without_mutation() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x2f };
        let mut gdt = [0u8; 0x30];
        gdt[0x28..0x30].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x8b, 0, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let before = cpu.memory.read_slice(gdt_base + 0x28, 8).unwrap().to_vec();
        assert!(cpu.update_tss_descriptor_busy_state(
            &mut mapped, 0x28, TssDescriptorKind::Available32, TssDescriptorKind::Busy32,
        ).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x28)));
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x28, 8).unwrap(), before);
    }

    #[test]
    fn outgoing_16_bit_task_save_writes_dynamic_fields_only() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0xa5; 44]).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: tss_base, limit: 0x2c,
            kind: TssDescriptorKind::Busy16, valid: true,
        };
        cpu.state.eax = 0x1234_5678;
        cpu.state.esp = 0x8765_4321;
        cpu.state.eip = 0x0040_1234;
        cpu.cs.selector = 0x08;
        cpu.es.selector = 0x10;
        cpu.ss.selector = 0x10;
        cpu.ds.selector = 0x10;
        cpu.ldtr.selector = 0x38;
        let static_before = [
            cpu.memory.read_slice(tss_base, 14).unwrap().to_vec(),
        ];

        cpu.save_current_task_state(&mut mapped).unwrap();
        assert_eq!(cpu.memory.read_u16(tss_base + 14).unwrap(), 0x1234);
        assert_eq!(cpu.memory.read_u16(tss_base + 18).unwrap(), 0x5678);
        assert_eq!(cpu.memory.read_u16(tss_base + 26).unwrap(), 0x4321);
        assert_eq!(cpu.memory.read_slice(tss_base, 14).unwrap(), static_before[0]);
        assert_eq!(cpu.memory.read_u16(tss_base + 42).unwrap(), 0x38);
    }

    #[test]
    fn far_call_from_32_bit_task_switches_into_16_bit_tss() {
        let mut mapped = image(&[0x9a, 0, 0, 0, 0, 0x30, 0]); // CALL far 0x30:0
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let old_tss = 0x7100_0000;
        let new_tss = 0x7200_0000;
        for base in [gdt_base, old_tss, new_tss] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, limit: u16, access: u8| [
            limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
            (base >> 16) as u8, access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0x8f, 0]); // 16-bit code
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0x8f, 0]); // 16-bit data
        gdt[0x28..0x30].copy_from_slice(&encode_tss(old_tss, 0x67, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(new_tss, 0x2c, 0x81));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(old_tss, &[0; TaskState32::BYTE_LEN]).unwrap();
        let mut incoming = [0u8; TaskState16::BYTE_LEN];
        for (offset, value) in [
            (14, 0x1234u16), (16, 0x0202), (18, 0x1111), (20, 0x2222),
            (22, 0x3333), (24, 0x4444), (26, 0x5000), (28, 0x6666),
            (30, 0x7777), (32, 0x8888), (34, 0x10), (36, 0x08),
            (38, 0x10), (40, 0x10), (42, 0),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(new_tss, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: old_tss, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eax = 0xdead_beef;
        cpu.cr3 = 0x1234_5000;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);

        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.state.eax, 0xffff_1111);
        assert_eq!(cpu.state.ecx, 0xffff_2222);
        assert_eq!(cpu.state.edx, 0xffff_3333);
        assert_eq!(cpu.state.ebx, 0xffff_4444);
        assert_eq!(cpu.state.esp, 0xffff_5000);
        assert_eq!(cpu.state.ebp, 0xffff_6666);
        assert_eq!(cpu.state.esi, 0xffff_7777);
        assert_eq!(cpu.state.edi, 0xffff_8888);
        assert_eq!(cpu.state.eflags & 0xffff_0000, 0);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.cs.descriptor.flags & 0x04, 0); // CS.D/B = 0
        assert_eq!(cpu.fs.selector, 0);
        assert_eq!(cpu.gs.selector, 0);
        assert_eq!(cpu.cr3, 0x1234_5000); // 16-bit TSS does not load CR3.
        assert_eq!(cpu.memory.read_u16(new_tss).unwrap(), 0x28); // backlink
        assert_eq!(cpu.memory.read_u32(old_tss + 32).unwrap(), mapped.entrypoint_va + 7);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x83]);
    }

    #[test]
    fn far_jump_from_32_bit_task_switches_into_16_bit_tss_without_nested_link() {
        let mut mapped = image(&[0xea, 0, 0, 0, 0, 0x30, 0]); // JMP far 0x30:0
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let old_tss = 0x7100_0000;
        let new_tss = 0x7200_0000;
        for base in [gdt_base, old_tss, new_tss] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, limit: u16, access: u8| [
            limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
            (base >> 16) as u8, access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0x8f, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0x8f, 0]);
        gdt[0x28..0x30].copy_from_slice(&encode_tss(old_tss, 0x67, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(new_tss, 0x2c, 0x81));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(old_tss, &[0; TaskState32::BYTE_LEN]).unwrap();

        let mut incoming = [0u8; TaskState16::BYTE_LEN];
        incoming[0..2].copy_from_slice(&0xaaaau16.to_le_bytes());
        for (offset, value) in [
            (14, 0x1234u16), (16, 0x0002), (18, 0x1111), (20, 0x2222),
            (22, 0x3333), (24, 0x4444), (26, 0x5000), (28, 0x6666),
            (30, 0x7777), (32, 0x8888), (34, 0x10), (36, 0x08),
            (38, 0x10), (40, 0x10), (42, 0),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(new_tss, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: old_tss, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eax = 0xdead_beef;

        assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);

        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.state.eax, 0xffff_1111);
        assert_eq!(cpu.state.esp, 0xffff_5000);
        assert_eq!(cpu.state.eflags & (1 << 14), 0);
        assert_eq!(cpu.memory.read_u16(new_tss).unwrap(), 0xaaaa); // JMP preserves backlink.
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x89]); // old BUSY cleared.
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x83]); // new BUSY set.
        assert_eq!(cpu.memory.read_u32(old_tss + 32).unwrap(), mapped.entrypoint_va + 7);
    }

    #[test]
    fn far_indirect_call_and_jump_from_32_bit_task_switch_into_16_bit_tss() {
        for (extension, old_access, expected_backlink, expected_old_access) in [
            (3u8, 0x8bu8, 0x28u16, 0x8bu8),
            (5u8, 0x8bu8, 0xaaaau16, 0x89u8),
        ] {
            let pointer = 0x7fff_ee00u32;
            let mut bytes = vec![0xff, (extension << 3) | 0x05];
            bytes.extend_from_slice(&pointer.to_le_bytes());
            let mut mapped = image(&bytes);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let gdt_base = 0x7000_0000;
            let old_tss = 0x7100_0000;
            let new_tss = 0x7200_0000;
            for base in [gdt_base, old_tss, new_tss] {
                cpu.memory.map_stack_region(base, 0x1000).unwrap();
            }
            cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
            let encode_tss = |base: u32, limit: u16, access: u8| [
                limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
                (base >> 16) as u8, access, 0, (base >> 24) as u8,
            ];
            let mut gdt = [0u8; 0x38];
            gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0x8f, 0]);
            gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0x8f, 0]);
            gdt[0x28..0x30].copy_from_slice(&encode_tss(old_tss, 0x67, old_access));
            gdt[0x30..0x38].copy_from_slice(&encode_tss(new_tss, 0x2c, 0x81));
            cpu.memory.write_slice(gdt_base, &gdt).unwrap();
            cpu.memory.write_slice(old_tss, &[0; TaskState32::BYTE_LEN]).unwrap();

            let mut far_pointer = Vec::new();
            far_pointer.extend_from_slice(&0u32.to_le_bytes());
            far_pointer.extend_from_slice(&0x30u16.to_le_bytes());
            cpu.memory.write_slice(pointer, &far_pointer).unwrap();

            let mut incoming = [0u8; TaskState16::BYTE_LEN];
            incoming[0..2].copy_from_slice(&0xaaaau16.to_le_bytes());
            for (offset, value) in [
                (14, 0x1234u16), (16, 0x0002), (18, 0x1111), (20, 0x2222),
                (22, 0x3333), (24, 0x4444), (26, 0x5000), (28, 0x6666),
                (30, 0x7777), (32, 0x8888), (34, 0x10), (36, 0x08),
                (38, 0x10), (40, 0x10), (42, 0),
            ] {
                incoming[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
            }
            cpu.memory.write_slice(new_tss, &incoming).unwrap();
            cpu.tr = TaskRegister {
                selector: 0x28, base: old_tss, limit: 0x67,
                kind: TssDescriptorKind::Busy32, valid: true,
            };

            assert_eq!(cpu.run(&mut mapped, 1).unwrap(), StopReason::StepLimit);
            assert_eq!(cpu.tr.selector, 0x30);
            assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
            assert_eq!(cpu.state.eip, 0x1234);
            assert_eq!(cpu.state.eax, 0xffff_1111);
            assert_eq!(cpu.memory.read_u16(new_tss).unwrap(), expected_backlink);
            assert_eq!(
                cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(),
                &[expected_old_access],
            );
            assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x83]);
            assert_eq!(cpu.memory.read_u32(old_tss + 32).unwrap(), mapped.entrypoint_va + 6);
        }
    }

    #[test]
    fn task_switch_from_16_bit_to_32_bit_tss_saves_16_bit_dynamic_state() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let old_tss = 0x7100_0000;
        let new_tss = 0x7200_0000;
        for base in [gdt_base, old_tss, new_tss] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, limit: u16, access: u8| [
            limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
            (base >> 16) as u8, access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]); // 32-bit code
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]); // 32-bit data
        gdt[0x28..0x30].copy_from_slice(&encode_tss(old_tss, 0x2c, 0x83));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(new_tss, 0x67, 0x89));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let mut old_image = [0xa5u8; TaskState16::BYTE_LEN];
        old_image[2..14].copy_from_slice(&[0x11; 12]); // static SPn/SSn
        cpu.memory.write_slice(old_tss, &old_image).unwrap();
        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        incoming[32..36].copy_from_slice(&0x0040_2000u32.to_le_bytes());
        incoming[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        incoming[40..44].copy_from_slice(&0x1122_3344u32.to_le_bytes());
        incoming[56..60].copy_from_slice(&0x7200_0f00u32.to_le_bytes());
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0), (92, 0), (96, 0)] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(new_tss, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: old_tss, limit: 0x2c,
            kind: TssDescriptorKind::Busy16, valid: true,
        };
        cpu.state.eip = 0x1234;
        cpu.state.eax = 0x5678_9abc;
        cpu.state.esp = 0x7654_3210;
        cpu.cs.selector = 0x08;
        cpu.ss.selector = 0x10;
        cpu.ds.selector = 0x10;
        cpu.es.selector = 0x10;

        let target = TssDescriptor::from_fields(0x30, new_tss, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(
            &mut mapped, target, TaskSwitchReason::Call, 0x1235,
        ).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        cpu.load_incoming_task_state(&mut mapped, &plan).unwrap();
        cpu.check_incoming_task_eip().unwrap();

        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy32);
        assert_eq!(cpu.state.eip, 0x0040_2000);
        assert_eq!(cpu.state.eax, 0x1122_3344);
        assert_eq!(cpu.memory.read_u16(old_tss + 14).unwrap(), 0x1235);
        assert_eq!(cpu.memory.read_u16(old_tss + 18).unwrap(), 0x9abc);
        assert_eq!(cpu.memory.read_u16(old_tss + 26).unwrap(), 0x3210);
        assert_eq!(cpu.memory.read_slice(old_tss + 2, 12).unwrap(), &[0x11; 12]);
        assert_eq!(cpu.memory.read_slice(old_tss + 42, 2).unwrap(), &[0xa5; 2]);
        assert_eq!(cpu.memory.read_u16(new_tss).unwrap(), 0x28);
    }

    #[test]
    fn nt_iret_from_16_bit_task_returns_to_busy_32_bit_backlink_task() {
        let mut mapped = image(&[0xcf]); // IRET
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let current16 = 0x7100_0000;
        let previous32 = 0x7200_0000;
        for base in [gdt_base, current16, previous32] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, limit: u16, access: u8| [
            limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
            (base >> 16) as u8, access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[0x28..0x30].copy_from_slice(&encode_tss(current16, 0x2c, 0x83));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(previous32, 0x67, 0x8b));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();

        let mut current_image = [0xa5u8; TaskState16::BYTE_LEN];
        current_image[0..2].copy_from_slice(&0x30u16.to_le_bytes());
        cpu.memory.write_slice(current16, &current_image).unwrap();
        let mut previous_image = [0u8; TaskState32::BYTE_LEN];
        previous_image[32..36].copy_from_slice(&0x0040_3000u32.to_le_bytes());
        previous_image[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        previous_image[40..44].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        previous_image[56..60].copy_from_slice(&0x7200_0f00u32.to_le_bytes());
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0), (92, 0), (96, 0)] {
            previous_image[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        previous_image[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(previous32, &previous_image).unwrap();

        cpu.tr = TaskRegister {
            selector: 0x28, base: current16, limit: 0x2c,
            kind: TssDescriptorKind::Busy16, valid: true,
        };
        cpu.state.eflags |= 1 << 14; // NT requests task return.

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy32);
        assert_eq!(cpu.state.eip, 0x0040_3000);
        assert_eq!(cpu.state.eax, 0x1234_5678);
        assert_eq!(cpu.memory.read_u16(current16 + 14).unwrap(), (mapped.entrypoint_va + 1) as u16);
        assert_eq!(cpu.memory.read_u16(current16 + 16).unwrap() & (1 << 14), 0);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x81]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x8b]);
    }

    #[test]
    fn nt_iret_from_32_bit_task_returns_to_busy_16_bit_backlink_task() {
        let mut mapped = image(&[0xcf]); // IRET
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let current32 = 0x7100_0000;
        let previous16 = 0x7200_0000;
        for base in [gdt_base, current32, previous16] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, limit: u16, access: u8| [
            limit as u8, (limit >> 8) as u8, base as u8, (base >> 8) as u8,
            (base >> 16) as u8, access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0x8f, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0x8f, 0]);
        gdt[0x28..0x30].copy_from_slice(&encode_tss(current32, 0x67, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(previous16, 0x2c, 0x83));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();

        let mut current_image = [0u8; TaskState32::BYTE_LEN];
        current_image[0..2].copy_from_slice(&0x30u16.to_le_bytes());
        cpu.memory.write_slice(current32, &current_image).unwrap();
        let mut previous_image = [0u8; TaskState16::BYTE_LEN];
        for (offset, value) in [
            (14, 0x3456u16), (16, 0x0202), (18, 0x1234), (20, 0x2345),
            (26, 0x6000), (34, 0x10), (36, 0x08), (38, 0x10),
            (40, 0x10), (42, 0),
        ] {
            previous_image[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        cpu.memory.write_slice(previous16, &previous_image).unwrap();

        cpu.tr = TaskRegister {
            selector: 0x28, base: current32, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eflags |= 1 << 14;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
        assert_eq!(cpu.state.eip, 0x3456);
        assert_eq!(cpu.state.eax, 0xffff_1234);
        assert_eq!(cpu.state.ecx, 0xffff_2345);
        assert_eq!(cpu.state.esp, 0xffff_6000);
        assert_eq!(cpu.fs.selector, 0);
        assert_eq!(cpu.gs.selector, 0);
        assert_eq!(cpu.memory.read_u32(current32 + 32).unwrap(), mapped.entrypoint_va + 1);
        assert_eq!(cpu.memory.read_u32(current32 + 36).unwrap() & (1 << 14), 0);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x83]);
    }

    #[test]
    fn task_switch_outgoing_commit_writes_the_staged_post_instruction_state() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let outgoing_base = 0x7000_0000;
        let incoming_base = 0x7100_0000;
        cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(incoming_base, 0x1000).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(incoming_base, &[0; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.state.eip = 0x0040_1000;
        cpu.state.eax = 0x1234_5678;
        let target = TssDescriptor {
            selector: 0x30, base: incoming_base, limit: 0x67,
            dpl: 0, present: true, kind: TssDescriptorKind::Available32,
        };
        let plan = cpu.prepare_task_switch(&mut mapped, target, TaskSwitchReason::Jump, 0x0040_1005).unwrap();
        cpu.commit_outgoing_task_state(&mut mapped, &plan).unwrap();
        assert_eq!(cpu.read_guest_u32(outgoing_base + 32).unwrap(), 0x0040_1005);
        assert_eq!(cpu.read_guest_u32(outgoing_base + 40).unwrap(), 0x1234_5678);
        assert_eq!(cpu.state.eip, 0x0040_1000);
        assert_eq!(cpu.tr.selector, 0x28);
    }

    #[test]
    fn incoming_tss_page_fault_occurs_after_outgoing_save_but_before_switch_commit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x3000).unwrap();
        // Map only the first page of the incoming TSS's two-page span.
        cpu.memory.write_u32(0x1008, 0x2007).unwrap(); // PDE for 0x0080_0000
        cpu.memory.write_u32(0x2000, 0x3007).unwrap(); // first TSS page
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        let outgoing_tss = 0x0080_0000;
        cpu.memory.write_slice(0x3000, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_tss, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eip = 0x0040_1000;
        cpu.state.eax = 0x1234_5678;
        let before = cpu.memory.read_slice(0x3000, TaskState32::BYTE_LEN).unwrap().to_vec();
        let incoming = TssDescriptor {
            selector: 0x30,
            base: outgoing_tss + 0x0fc0,
            limit: 0x67,
            dpl: 0,
            present: true,
            kind: TssDescriptorKind::Available32,
        };
        let old_state = cpu.state;
        let old_cr0 = cpu.cr0;
        let old_tr = cpu.tr;

        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Call, 0x0040_1005,
        ).unwrap();
        assert!(cpu.commit_task_switch_metadata(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
        assert_eq!(cpu.cr2, incoming.base + (TaskState32::BYTE_LEN as u32 - 1));
        let saved = TaskState32::from_slice(
            cpu.memory.read_slice(0x3000, TaskState32::BYTE_LEN).unwrap(),
        ).unwrap();
        assert_ne!(cpu.memory.read_slice(0x3000, TaskState32::BYTE_LEN).unwrap(), before);
        assert_eq!(saved.u32_at(32).unwrap(), 0x0040_1005);
        assert_eq!(saved.u32_at(40).unwrap(), 0x1234_5678);
        assert_eq!(cpu.state, old_state);
        assert_eq!(cpu.cr0, old_cr0);
        assert_eq!(cpu.tr, old_tr);
    }

    #[test]
    fn incoming_tss_descriptor_write_fault_precedes_backlink_and_tr_commit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x5000).unwrap();
        cpu.memory.write_u32(0x1008, 0x2007).unwrap();
        cpu.memory.write_u32(0x2000, 0x3007).unwrap(); // outgoing TSS, writable
        cpu.memory.write_u32(0x2004, 0x4007).unwrap(); // incoming TSS, writable
        cpu.memory.write_u32(0x2008, 0x5001).unwrap(); // GDT page, supervisor read-only
        cpu.cr3 = 0x1000;
        cpu.cr0 |= (1 << 31) | (1 << 16); // PG + WP

        let gdt_base = 0x0080_2000;
        let outgoing_base = 0x0080_0000;
        let incoming_base = 0x0080_1000;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[0x28..0x30].copy_from_slice(&encode_tss(outgoing_base, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(incoming_base, 0x89));
        cpu.memory.write_slice(0x5000, &gdt).unwrap();
        cpu.memory.write_slice(0x3000, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        incoming[0..2].copy_from_slice(&0xa5a5u16.to_le_bytes());
        incoming[32..36].copy_from_slice(&0x0040_2000u32.to_le_bytes());
        incoming[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        incoming[56..60].copy_from_slice(&0x0080_0f00u32.to_le_bytes());
        for (offset, selector) in [(72, 0x10u16), (76, 0x08), (80, 0x10), (84, 0x10), (88, 0x10), (92, 0x10)] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(0x4000, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eip = 0x0040_1000;
        let old_cr0 = cpu.cr0;
        let target = TssDescriptor::from_fields(0x30, incoming_base, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(&mut mapped, target, TaskSwitchReason::Call, 0x0040_1005).unwrap();

        assert!(cpu.commit_task_switch_metadata(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0b011)));
        assert_eq!(cpu.cr2, gdt_base + 0x35);
        assert_eq!(cpu.tr.selector, 0x28);
        assert_eq!(cpu.cr0 & (1 << 3), old_cr0 & (1 << 3));
        assert_eq!(cpu.memory.read_slice(0x5000 + 0x2d, 1).unwrap(), &[0x8b]);
        assert_eq!(cpu.memory.read_slice(0x5000 + 0x35, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(0x4000, 2).unwrap(), &0xa5a5u16.to_le_bytes());
        assert_eq!(cpu.memory.read_u32(0x3000 + 32).unwrap(), 0x0040_1005);
    }

    #[test]
    fn outgoing_tss_partial_save_fault_keeps_earlier_dynamic_fields_only() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x3000).unwrap();
        cpu.memory.write_u32(0x1008, 0x2007).unwrap(); // PDE for 0x0080_0000
        cpu.memory.write_u32(0x2000, 0x3007).unwrap(); // only first TSS page
        cpu.memory.write_slice(0x3000, &[0xa5; 0x1000]).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        let outgoing_base = 0x0080_0fc0;
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eip = 0x0040_1000;
        cpu.state.eflags = 0x202;
        cpu.state.eax = 0x1111_1111;
        cpu.state.ecx = 0x2222_2222;
        cpu.state.edx = 0x3333_3333;
        cpu.state.ebx = 0x4444_4444;
        cpu.state.esp = 0x5555_5555;
        cpu.state.ebp = 0x6666_6666;
        cpu.state.esi = 0x7777_7777;
        let incoming = TssDescriptor {
            selector: 0x30, base: 0x7100_0000, limit: 0x67,
            dpl: 0, present: true, kind: TssDescriptorKind::Available32,
        };
        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Jump, 0x0040_1005,
        ).unwrap();

        assert!(cpu.commit_outgoing_task_state(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(2)));
        assert_eq!(cpu.memory.read_u32(0x3fe0).unwrap(), 0x0040_1005);
        assert_eq!(cpu.memory.read_u32(0x3fe4).unwrap(), 0x202);
        assert_eq!(cpu.memory.read_u32(0x3fe8).unwrap(), 0x1111_1111);
        assert_eq!(cpu.memory.read_u32(0x3ffc).unwrap(), 0x5555_5555);
        assert_eq!(cpu.memory.read_u32(0x3000 + 64).unwrap(), 0xa5a5_a5a5);
        assert_eq!(cpu.memory.read_u16(0x3000 + 72).unwrap(), 0xa5a5);
    }

    #[test]
    fn task_switch_preparation_checks_busy_present_and_limit_faults_before_outgoing_save() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let outgoing_base = 0x7000_0000;
        cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        let before = cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap().to_vec();
        let base = TssDescriptor {
            selector: 0x30, base: 0x7100_0000, limit: 0x67,
            dpl: 0, present: true, kind: TssDescriptorKind::Busy32,
        };
        assert!(cpu.prepare_task_switch(&mut mapped, base, TaskSwitchReason::Call, 0x1005).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x30)));
        assert_eq!(cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap(), before);

        cpu.pending_guest_fault = None;
        let absent = TssDescriptor { present: false, kind: TssDescriptorKind::Available32, ..base };
        assert!(cpu.prepare_task_switch(&mut mapped, absent, TaskSwitchReason::Call, 0x1005).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x30)));

        cpu.pending_guest_fault = None;
        let short = TssDescriptor { present: true, kind: TssDescriptorKind::Available32, limit: 0x66, ..base };
        assert!(cpu.prepare_task_switch(&mut mapped, short, TaskSwitchReason::Call, 0x1005).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x30)));

        cpu.pending_guest_fault = None;
        let available_backlink = TssDescriptor { kind: TssDescriptorKind::Available32, ..base };
        assert!(cpu.prepare_task_switch(&mut mapped, available_backlink, TaskSwitchReason::Iret, 0x1005).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x30)));
        assert_eq!(cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap(), before);
    }

    #[test]
    fn task_switch_rejects_short_16_bit_tss_limit_before_outgoing_save() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let outgoing_base = 0x7000_0000;
        cpu.memory.map_stack_region(outgoing_base, 0x1000).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        let before = cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap().to_vec();
        let short_16_bit = TssDescriptor {
            selector: 0x30, base: 0x7100_0000, limit: 0x2a,
            dpl: 0, present: true, kind: TssDescriptorKind::Available16,
        };

        assert!(cpu.prepare_task_switch(
            &mut mapped, short_16_bit, TaskSwitchReason::Call, 0x1005,
        ).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x30)));
        assert_eq!(
            cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap(),
            before,
        );
        assert_eq!(cpu.tr.selector, 0x28);
        assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy32);
    }

    #[test]
    fn incoming_16_bit_tss_accepts_exact_minimum_inclusive_limit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7100_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0; TaskState16::BYTE_LEN]).unwrap();
        let descriptor = TssDescriptor {
            selector: 0x30,
            base: tss_base,
            limit: (TaskState16::BYTE_LEN - 1) as u32,
            dpl: 0,
            present: true,
            kind: TssDescriptorKind::Available16,
        };

        assert_eq!(descriptor.limit, 0x2b);
        assert!(cpu.check_incoming_task_tss_readability(&mut mapped, descriptor).is_ok());
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn staged_current_task_state_uses_supplied_return_eip_without_writing_tss() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.cr3 = 0x1234_5000;
        cpu.state.eip = 0x0040_1000;
        cpu.state.eax = 0x1111_2222;
        let before = cpu.memory.read_slice(tss_base, TaskState32::BYTE_LEN).unwrap().to_vec();
        let (descriptor, staged, staged16) = cpu.stage_current_task_state(&mut mapped, 0x0040_1005).unwrap();
        assert!(staged16.is_none());
        assert_eq!(descriptor.selector, 0x28);
        assert_eq!(staged.u32_at(28).unwrap(), 0x1234_5000);
        assert_eq!(staged.u32_at(32).unwrap(), 0x0040_1005);
        assert_eq!(staged.u32_at(40).unwrap(), 0x1111_2222);
        assert_eq!(cpu.memory.read_slice(tss_base, TaskState32::BYTE_LEN).unwrap(), before);
        assert_eq!(cpu.state.eip, 0x0040_1000);
    }

    #[test]
    fn current_task_save_writes_architectural_state_and_preserves_reserved_bytes() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.cr3 = 0x1234_5000;
        cpu.state.eip = 0x0040_1234;
        cpu.state.eflags = 0x0000_0246;
        cpu.state.eax = 0x1111_1111;
        cpu.state.ecx = 0x2222_2222;
        cpu.state.edx = 0x3333_3333;
        cpu.state.ebx = 0x4444_4444;
        cpu.state.esp = 0x5555_5555;
        cpu.state.ebp = 0x6666_6666;
        cpu.state.esi = 0x7777_7777;
        cpu.state.edi = 0x8888_8888;
        cpu.cs.selector = 0x08;
        cpu.ss.selector = 0x10;
        cpu.ds.selector = 0x18;
        cpu.es.selector = 0x20;
        cpu.fs.selector = 0x28;
        cpu.gs.selector = 0x30;
        cpu.ldtr.selector = 0x38;
        cpu.save_current_task_state(&mut mapped).unwrap();
        let saved = TaskState32::from_slice(cpu.memory.read_slice(tss_base, TaskState32::BYTE_LEN).unwrap()).unwrap();
        assert_eq!(saved.u32_at(28).unwrap(), 0x1234_5000);
        assert_eq!(saved.u32_at(32).unwrap(), 0x0040_1234);
        assert_eq!(saved.u32_at(36).unwrap(), 0x0000_0246);
        assert_eq!(saved.u32_at(40).unwrap(), 0x1111_1111);
        assert_eq!(saved.u32_at(56).unwrap(), 0x5555_5555);
        assert_eq!(saved.u32_at(68).unwrap(), 0x8888_8888);
        assert_eq!(saved.u16_at(72).unwrap(), 0x20);
        assert_eq!(saved.u16_at(76).unwrap(), 0x08);
        assert_eq!(saved.u16_at(80).unwrap(), 0x10);
        assert_eq!(saved.u16_at(96).unwrap(), 0x38);
        assert_eq!(saved.as_bytes()[2], 0xa5);
        assert_eq!(saved.as_bytes()[100], 0xa5);
    }

    #[test]
    fn task_state_write_preflights_all_pages_before_mutating_first_page() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x3000).unwrap();
        let linear_base = 0x0080_0fc0;
        let pde = 0x1000 + ((linear_base >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear_base >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        let descriptor = TssDescriptor {
            selector: 0x28,
            base: linear_base,
            limit: 0x67,
            dpl: 0,
            present: true,
            kind: TssDescriptorKind::Busy32,
        };
        let task = TaskState32::from_slice(&[0x5a; TaskState32::BYTE_LEN]).unwrap();
        assert!(cpu.write_task_state32(&mut mapped, descriptor, &task).is_err());
        assert_eq!(cpu.memory.read_slice(0x3fc0, 64).unwrap(), &[0; 64]);
        assert_eq!(cpu.cr2, linear_base + 64);
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0b010)));
    }



    #[test]
    fn vm86_incoming_task_uses_real_mode_segment_bases_and_cpl_three() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.state.eflags |= 1 << 17;
        let task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1234, eflags: (1 << 17) | 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x0100,
            ebp: 0, esi: 0, edi: 0,
            es: 0x4000, cs: 0x1234, ss: 0x2000, ds: 0x3000,
            fs: 0x5000, gs: 0x6000, ldtr: 0,
            debug_trap: false, iomap_base: 104,
        };

        let segments = cpu.validate_incoming_task_segments(&mut mapped, task).unwrap();
        assert_eq!(segments.cpl, 3);
        assert_eq!(cpu.current_cpl(), 3);
        assert_eq!(segments.cs.selector, 0x1234);
        assert_eq!(segments.cs.descriptor.base, 0x12340);
        assert_eq!(segments.cs.descriptor.effective_limit, 0xffff);
        assert!(segments.cs.descriptor.executable());
        assert_eq!(segments.ss.descriptor.base, 0x20000);
        assert!(segments.ss.descriptor.writable());
        assert_eq!(segments.es.descriptor.base, 0x40000);
        assert_eq!(segments.fs.descriptor.base, 0x50000);
        assert_eq!(segments.gs.descriptor.base, 0x60000);
        assert_eq!(cpu.check_segment_access(segments.cs, 0xffff, 1, false, true, false).unwrap(), 0x2233f);
    }

    #[test]
    fn incoming_task_segment_validation_loads_ldtr_cs_and_ss_in_order() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let mut gdt = [0u8; 24];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let task = IncomingTaskState32 {
            backlink: 0,
            cr3: 0,
            eip: 0x0040_1000,
            eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0,
            esp: 0x7000_3000, ebp: 0, esi: 0, edi: 0,
            es: 0, cs: 0x08, ss: 0x10, ds: 0, fs: 0, gs: 0,
            ldtr: 0,
            debug_trap: false,
            iomap_base: 104,
        };
        let before = cpu.state;
        let segments = cpu.validate_incoming_task_segments(&mut mapped, task).unwrap();
        assert_eq!(segments.cpl, 0);
        assert!(segments.cs.valid);
        assert!(segments.ss.valid);
        assert!(!segments.ldtr.valid);
        assert_eq!(cpu.state.eip, before.eip);
        assert_eq!(cpu.state.esp, before.esp);
        assert!(!cpu.ldtr.valid); // The test uses a null LDTR selector.
        assert!(cpu.cs.valid);
        assert!(cpu.ss.valid);
    }


    #[test]
    fn integrated_task_switch_enters_vm86_from_32_bit_tss() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let incoming_base = 0x7200_0000;
        for base in [gdt_base, outgoing_base, incoming_base] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[0x28..0x30].copy_from_slice(&encode_tss(outgoing_base, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(incoming_base, 0x89));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0; TaskState32::BYTE_LEN]).unwrap();

        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        incoming[32..36].copy_from_slice(&0x1234u32.to_le_bytes());
        incoming[36..40].copy_from_slice(&((1 << 17) | 0x202u32).to_le_bytes());
        incoming[56..60].copy_from_slice(&0x0100u32.to_le_bytes());
        for (offset, selector) in [
            (72, 0x4000u16), (76, 0x1234), (80, 0x2000),
            (84, 0x3000), (88, 0x5000), (92, 0x6000),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(incoming_base, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true,
        };
        let target = TssDescriptor::from_fields(0x30, incoming_base, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(
            &mut mapped, target, TaskSwitchReason::Jump, 0x0040_1005,
        ).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        cpu.load_incoming_task_state(&mut mapped, &plan).unwrap();
        cpu.check_incoming_task_eip().unwrap();

        assert_ne!(cpu.state.eflags & (1 << 17), 0);
        assert_eq!(cpu.current_cpl(), 3);
        assert_eq!(cpu.cs.selector, 0x1234);
        assert_eq!(cpu.cs_base, 0x12340);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.state.esp, 0x0100);
        assert_eq!(cpu.ss.descriptor.base, 0x20000);
        assert_eq!(cpu.ds.descriptor.base, 0x30000);
        assert_eq!(cpu.es.descriptor.base, 0x40000);
    }

    #[test]
    fn invalid_incoming_ldtr_faults_after_new_task_registers_are_loaded() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let incoming_base = 0x7200_0000;
        for base in [gdt_base, outgoing_base, incoming_base] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x28];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[24..32].copy_from_slice(&encode_tss(incoming_base, 0x89));
        gdt[32..40].copy_from_slice(&encode_tss(outgoing_base, 0x8b));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0; TaskState32::BYTE_LEN]).unwrap();

        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        incoming[32..36].copy_from_slice(&0x0040_2345u32.to_le_bytes());
        incoming[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        incoming[40..44].copy_from_slice(&0x1122_3344u32.to_le_bytes());
        incoming[56..60].copy_from_slice(&0x7200_0f00u32.to_le_bytes());
        for (offset, selector) in [
            (72, 0x10u16), (76, 0x08), (80, 0x10),
            (84, 0x10), (88, 0x10), (92, 0x10), (96, 0x1c),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(incoming_base, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x20, base: outgoing_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true,
        };

        let target = TssDescriptor::from_fields(0x18, incoming_base, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(&mut mapped, target, TaskSwitchReason::Call, 0x0040_1005).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        assert!(cpu.load_incoming_task_state(&mut mapped, &plan).is_err());

        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x1c)));
        assert_eq!(cpu.tr.selector, 0x18);
        assert_eq!(cpu.state.eip, 0x0040_2345);
        assert_eq!(cpu.state.eax, 0x1122_3344);
        assert_eq!(cpu.ldtr.selector, 0x1c);
        assert!(!cpu.ldtr.valid);
        assert_eq!(cpu.cs.selector, 0x08);
        assert!(!cpu.cs.valid);
    }

    #[test]
    fn incoming_task_segment_validation_reports_missing_ldt_as_invalid_tss() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x1f };
        let mut gdt = [0u8; 32];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[24..32].copy_from_slice(&[0x0f, 0, 0, 0, 0, 0x02, 0, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1000, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x7000_3000,
            ebp: 0, esi: 0, edi: 0, es: 0, cs: 0x08, ss: 0x10,
            ds: 0, fs: 0, gs: 0, ldtr: 0x18, debug_trap: false, iomap_base: 104,
        };
        assert!(cpu.validate_incoming_task_segments(&mut mapped, task).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x18)));
    }

    #[test]
    fn incoming_task_segment_validation_rejects_execute_only_data_segment() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let mut gdt = [0u8; 24];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x98, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1000, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x7000_3000,
            ebp: 0, esi: 0, edi: 0, es: 0, cs: 0x08, ss: 0x10,
            ds: 0x08, fs: 0, gs: 0, ldtr: 0, debug_trap: false, iomap_base: 104,
        };
        assert!(cpu.validate_incoming_task_segments(&mut mapped, task).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x08)));
        // CS and SS were already validated and loaded before the DS fault.
        assert!(cpu.cs.valid);
        assert!(cpu.ss.valid);
    }

    #[test]
    fn incoming_task_data_selector_fault_order_checks_ds_before_es() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x27 };
        let mut gdt = [0u8; 0x28];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        gdt[24..32].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x98, 0xcf, 0]); // DS execute-only
        gdt[32..40].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x98, 0xcf, 0]); // ES execute-only
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1000, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x7000_3000,
            ebp: 0, esi: 0, edi: 0,
            es: 0x20, cs: 0x08, ss: 0x10, ds: 0x18,
            fs: 0, gs: 0, ldtr: 0, debug_trap: false, iomap_base: 104,
        };

        assert!(cpu.validate_incoming_task_segments(&mut mapped, task).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x18)));
        assert_eq!(cpu.ds.selector, 0x18);
        assert!(!cpu.ds.valid);
        assert_eq!(cpu.es.selector, 0x20);
        assert!(!cpu.es.valid);
    }

    #[test]
    fn incoming_task_segment_validation_types_absent_cs_and_invalid_ss() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let mut gdt = [0u8; 24];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x1a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1000, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x7000_3000,
            ebp: 0, esi: 0, edi: 0, es: 0, cs: 0x08, ss: 0x10,
            ds: 0, fs: 0, gs: 0, ldtr: 0, debug_trap: false, iomap_base: 104,
        };
        assert!(cpu.validate_incoming_task_segments(&mut mapped, task).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x08)));
        assert!(!cpu.ldtr.valid);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.ss.selector, 0x10);
    }


    #[test]
    fn incoming_task_segment_fault_precedence_checks_presence_before_privilege() {
        // CS presence (#NP) precedes the task-switch CS DPL check (#TS).
        let mut cs_mapped = image(&[0x90]);
        let mut cs_cpu = Cpu::new(&cs_mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        cs_cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cs_cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let mut gdt = [0u8; 24];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x1a, 0xcf, 0]); // non-present DPL0 code
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cs_cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let cs_task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1000, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x7000_3000,
            ebp: 0, esi: 0, edi: 0, es: 0, cs: 0x0b, ss: 0x10,
            ds: 0, fs: 0, gs: 0, ldtr: 0, debug_trap: false, iomap_base: 104,
        };
        assert!(cs_cpu.validate_incoming_task_segments(&mut cs_mapped, cs_task).is_err());
        assert_eq!(cs_cpu.pending_guest_fault, Some(GuestFault::SegmentNotPresent(0x08)));

        // SS presence (#SS) precedes both SS DPL (#SS) and RPL (#GP) checks.
        let mut ss_mapped = image(&[0x90]);
        let mut ss_cpu = Cpu::new(&ss_mapped, 0x7fff_f000).unwrap();
        ss_cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        ss_cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let mut ss_gdt = [0u8; 24];
        ss_gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0xfa, 0xcf, 0]); // present DPL3 code
        ss_gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x12, 0xcf, 0]); // non-present DPL0 writable data
        ss_cpu.memory.write_slice(gdt_base, &ss_gdt).unwrap();
        let ss_task = IncomingTaskState32 {
            backlink: 0, cr3: 0, eip: 0x1000, eflags: 2,
            eax: 0, ecx: 0, edx: 0, ebx: 0, esp: 0x7000_3000,
            ebp: 0, esi: 0, edi: 0, es: 0, cs: 0x0b, ss: 0x10,
            ds: 0, fs: 0, gs: 0, ldtr: 0, debug_trap: false, iomap_base: 104,
        };
        assert!(ss_cpu.validate_incoming_task_segments(&mut ss_mapped, ss_task).is_err());
        assert_eq!(ss_cpu.pending_guest_fault, Some(GuestFault::StackSegment(0x10)));
    }

    #[test]
    fn incoming_task_state_read_requires_busy_descriptor_after_commit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let descriptor = TssDescriptor {
            selector: 0x30, base: 0x7000_0000, limit: 0x67,
            dpl: 0, present: true, kind: TssDescriptorKind::Available32,
        };
        assert!(cpu.read_incoming_task_state32(&mut mapped, descriptor, TaskSwitchReason::Call).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x30)));
        assert!(!cpu.tr.valid);
    }

    #[test]
    fn incoming_task_load_ignores_tss_cr3_when_paging_is_disabled() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        let gdt_base = 0x7100_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x17 };
        let mut gdt = [0u8; 24];
        gdt[8..16].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x9a, 0xcf, 0]);
        gdt[16..24].copy_from_slice(&[0xff, 0xff, 0, 0, 0, 0x92, 0xcf, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        let mut raw = [0u8; TaskState32::BYTE_LEN];
        raw[28..32].copy_from_slice(&0x1234_5001u32.to_le_bytes());
        raw[32..36].copy_from_slice(&0x0040_1000u32.to_le_bytes());
        raw[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        raw[76..78].copy_from_slice(&0x08u16.to_le_bytes());
        raw[80..82].copy_from_slice(&0x10u16.to_le_bytes());
        cpu.memory.write_slice(tss_base, &raw).unwrap();
        let plan = TaskSwitchPlan {
            reason: TaskSwitchReason::Jump,
            outgoing_descriptor: TssDescriptor {
                selector: 0x28, base: 0x7000_1000, limit: 0x67, dpl: 0,
                present: true, kind: TssDescriptorKind::Busy32,
            },
            outgoing_state: TaskState32::from_slice(&[0; TaskState32::BYTE_LEN]).unwrap(),
            outgoing_state16: None,
            incoming_descriptor: TssDescriptor {
                selector: 0x30, base: tss_base, limit: 0x67, dpl: 0,
                present: true, kind: TssDescriptorKind::Available32,
            },
        };
        cpu.tr = TaskRegister { selector: 0x30, base: tss_base, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.load_incoming_task_state(&mut mapped, &plan).unwrap();
        assert_eq!(cpu.cr3, 0);
    }

    #[test]
    fn incoming_tss_field_fault_preserves_earlier_register_loads() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let mapped_page = 0x7000_0000;
        let tss_base = mapped_page + 0xfc0;
        cpu.memory.map_stack_region(mapped_page, 0x1000).unwrap();
        cpu.state.eip = 0x1111;
        cpu.state.eax = 0x2222;
        cpu.state.ebp = 0x3333;
        cpu.state.esi = 0x4444;
        cpu.state.edi = 0x5555;

        let mut prefix = [0u8; 64];
        prefix[0..4].copy_from_slice(&0x0040_1234u32.to_le_bytes()); // EIP at TSS+32
        prefix[4..8].copy_from_slice(&0x0000_0202u32.to_le_bytes()); // EFLAGS
        prefix[8..12].copy_from_slice(&0xaaaa_0001u32.to_le_bytes()); // EAX
        prefix[12..16].copy_from_slice(&0xbbbb_0002u32.to_le_bytes()); // ECX
        prefix[16..20].copy_from_slice(&0xcccc_0003u32.to_le_bytes()); // EDX
        prefix[20..24].copy_from_slice(&0xdddd_0004u32.to_le_bytes()); // EBX
        prefix[24..28].copy_from_slice(&0x7000_0f00u32.to_le_bytes()); // ESP
        prefix[28..32].copy_from_slice(&0xeeee_0005u32.to_le_bytes()); // EBP
        prefix[32..36].copy_from_slice(&0xffff_0006u32.to_le_bytes()); // ESI
        // The TSS begins at page offset 0xfc0. The ESI field starts at the
        // first byte of the unmapped next page, after EIP..EBP were loaded.
        cpu.memory.write_slice(tss_base + 32, &prefix[..32]).unwrap();

        let descriptor = TssDescriptor {
            selector: 0x30, base: tss_base, limit: 0x67,
            dpl: 0, present: true, kind: TssDescriptorKind::Busy32,
        };
        assert!(cpu.read_incoming_task_state32(
            &mut mapped, descriptor, TaskSwitchReason::Call,
        ).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
        assert_eq!(cpu.state.eip, 0x0040_1234);
        assert_eq!(cpu.state.eax, 0xaaaa_0001);
        assert_eq!(cpu.state.ebp, 0xeeee_0005);
        assert_eq!(cpu.state.esi, 0x4444);
        assert_eq!(cpu.state.edi, 0x5555);
    }

    #[test]
    fn incoming_task_state_reads_dynamic_fields_without_early_cr3_access() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_u32(tss_base + 28, 0x1234_5001).unwrap();
        cpu.memory.write_u32(tss_base + 32, 0x0040_1234).unwrap();
        cpu.memory.write_u32(tss_base + 56, 0x7000_0f00).unwrap();
        let descriptor = TssDescriptor {
            selector: 0x30,
            base: tss_base,
            limit: 0x67,
            dpl: 0,
            present: true,
            kind: TssDescriptorKind::Busy32,
        };
        let state = cpu.read_incoming_task_state32(
            &mut mapped, descriptor, TaskSwitchReason::Call,
        ).unwrap();
        assert_eq!(state.cr3, 0);
        assert_eq!(state.page_directory_base(false).unwrap(), None);
        assert_eq!(cpu.state.eip, 0x0040_1234);
        assert_eq!(cpu.state.esp, 0x7000_0f00);
        assert_eq!(cpu.cr3, 0);
        assert!(!cpu.tr.valid);
    }

    #[test]
    fn current_task_save_rejects_short_tss_without_writing_memory() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7000_0000;
        cpu.memory.map_stack_region(tss_base, 0x1000).unwrap();
        cpu.memory.write_slice(tss_base, &[0xa5; 0x100]).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: tss_base, limit: 0x66, kind: TssDescriptorKind::Busy32, valid: true };
        assert!(cpu.save_current_task_state(&mut mapped).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x28)));
        assert_eq!(cpu.memory.read_slice(tss_base, 0x100).unwrap(), &[0xa5; 0x100]);
    }

    #[test]
    fn tss_privilege_stack_limit_fault_is_typed_ts() {
        let mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.tr = TaskRegister { selector: 0x28, base: 0x7fff_eb00, limit: 8, kind: TssDescriptorKind::Busy32, valid: true };
        let mut mapped = mapped;
        assert!(cpu.tss_privilege_stack(&mut mapped, 0).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x28)));
    }

    #[test]
    fn tss_privilege_stack_reads_sp_ss_pairs_from_16_bit_tss() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let tss_base = 0x7fff_ed00;
        cpu.memory.write_slice(tss_base, &[0; 44]).unwrap();
        cpu.memory.write_slice(tss_base + 2, &0x1000u16.to_le_bytes()).unwrap();
        cpu.memory.write_slice(tss_base + 4, &0x20u16.to_le_bytes()).unwrap();
        cpu.memory.write_slice(tss_base + 6, &0x2000u16.to_le_bytes()).unwrap();
        cpu.memory.write_slice(tss_base + 8, &0x28u16.to_le_bytes()).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x18, base: tss_base, limit: 0x2c,
            kind: TssDescriptorKind::Busy16, valid: true,
        };

        assert_eq!(cpu.tss_privilege_stack(&mut mapped, 0).unwrap(), (0x1000, 0x20));
        assert_eq!(cpu.tss_privilege_stack(&mut mapped, 1).unwrap(), (0x2000, 0x28));
        assert!(cpu.tss_privilege_stack(&mut mapped, 3).is_err());
        cpu.tr.limit = 0x07;
        assert!(cpu.tss_privilege_stack(&mut mapped, 1).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::InvalidTss(0x18)));
    }

    #[test]
    fn tss_privilege_stack_reads_esp0_ss0_and_checks_limit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.tr = TaskRegister { selector: 0x18, base: 0x7fff_ed00, limit: 0x67, kind: TssDescriptorKind::Busy32, valid: true };
        cpu.memory.write_u32(0x7fff_ed04, 0x7000_4000).unwrap();
        cpu.memory.write_slice(0x7fff_ed08, &0x20u16.to_le_bytes()).unwrap();
        cpu.memory.write_u32(0x7fff_ed0c, 0x7100_4000).unwrap();
        cpu.memory.write_slice(0x7fff_ed10, &0x28u16.to_le_bytes()).unwrap();
        assert_eq!(cpu.tss_privilege_stack(&mut mapped, 0).unwrap(), (0x7000_4000, 0x20));
        assert_eq!(cpu.tss_privilege_stack(&mut mapped, 1).unwrap(), (0x7100_4000, 0x28));
        assert!(cpu.tss_privilege_stack(&mut mapped, 3).is_err());
        cpu.tr.limit = 0x09;
        assert!(cpu.tss_privilege_stack(&mut mapped, 0).unwrap_err().contains("does not cover"));
        cpu.tr.valid = false;
        assert!(cpu.tss_privilege_stack(&mut mapped, 0).unwrap_err().contains("valid task register"));
    }

    #[test]
    fn nt_iret_backlink_validation_reports_exact_faults_before_outgoing_save() {
        for (backlink, target_access, expected_fault) in [
            (0x0000u16, None, GuestFault::InvalidTss(0)),
            (0x002cu16, None, GuestFault::InvalidTss(0x2c)), // TI=1: LDT selector.
            (0x0030u16, Some(0x0b), GuestFault::SegmentNotPresent(0x30)),
            (0x0030u16, Some(0x92), GuestFault::InvalidTss(0x30)), // Data, not TSS.
            (0x0030u16, Some(0x09), GuestFault::InvalidTss(0x30)), // Available, not busy.
        ] {
            let mut mapped = image(&[0x90]);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let gdt_base = 0x7000_0000;
            let current_tss = 0x7100_0000;
            let target_tss = 0x7200_0000;
            cpu.memory.map_stack_region(gdt_base, 0x1000).unwrap();
            cpu.memory.map_stack_region(current_tss, 0x1000).unwrap();
            cpu.memory.map_stack_region(target_tss, 0x1000).unwrap();
            cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };

            if let Some(access) = target_access {
                let encode_tss = |base: u32, access: u8| [
                    0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
                    access, 0, (base >> 24) as u8,
                ];
                let mut gdt = [0u8; 0x38];
                gdt[0x30..0x38].copy_from_slice(&encode_tss(target_tss, access));
                cpu.memory.write_slice(gdt_base, &gdt).unwrap();
            }

            let mut current_image = [0xa5u8; TaskState16::BYTE_LEN];
            current_image[0..2].copy_from_slice(&backlink.to_le_bytes());
            cpu.memory.write_slice(current_tss, &current_image).unwrap();
            cpu.tr = TaskRegister {
                selector: 0x28,
                base: current_tss,
                limit: TaskState16::MIN_LIMIT,
                kind: TssDescriptorKind::Busy16,
                valid: true,
            };
            cpu.state.eax = 0x1234_5678;
            cpu.state.esp = 0x7654_3210;
            cpu.state.eflags = 0x202 | (1 << 14);
            let state_before = cpu.state;
            let tr_before = cpu.tr;
            let tss_before = cpu.memory.read_slice(current_tss, TaskState16::BYTE_LEN).unwrap().to_vec();
            let return_eip = mapped.entrypoint_va;

            assert!(cpu.task_return_iret(&mut mapped, return_eip).is_err(),
                "backlink {backlink:#06x}, target access {target_access:?}");
            assert_eq!(cpu.pending_guest_fault, Some(expected_fault),
                "backlink {backlink:#06x}, target access {target_access:?}");
            assert_eq!(cpu.state, state_before);
            assert_eq!(cpu.tr, tr_before);
            assert_eq!(
                cpu.memory.read_slice(current_tss, TaskState16::BYTE_LEN).unwrap(),
                tss_before,
                "invalid backlink must not save or mutate the outgoing TSS",
            );
        }
    }

    #[test]
    fn task_switch_busy_and_presence_fault_precedence_matches_transfer_reason() {
        for (reason, kind, present, expected_fault) in [
            (TaskSwitchReason::Call, TssDescriptorKind::Busy32, true, GuestFault::GeneralProtection(0x30)),
            (TaskSwitchReason::Jump, TssDescriptorKind::Busy16, true, GuestFault::GeneralProtection(0x30)),
            (TaskSwitchReason::Interrupt, TssDescriptorKind::Busy32, true, GuestFault::InvalidTss(0x30)),
            (TaskSwitchReason::Iret, TssDescriptorKind::Busy16, false, GuestFault::SegmentNotPresent(0x30)),
            (TaskSwitchReason::Iret, TssDescriptorKind::Available32, true, GuestFault::InvalidTss(0x30)),
        ] {
            let mut mapped = image(&[0x90]);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let outgoing_tss = 0x7000_0000;
            cpu.memory.map_stack_region(outgoing_tss, 0x1000).unwrap();
            cpu.memory.write_slice(outgoing_tss, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
            cpu.tr = TaskRegister {
                selector: 0x28,
                base: outgoing_tss,
                limit: (TaskState32::BYTE_LEN - 1) as u32,
                kind: TssDescriptorKind::Busy32,
                valid: true,
            };
            let before = cpu.memory.read_slice(outgoing_tss, TaskState32::BYTE_LEN).unwrap().to_vec();
            let incoming = TssDescriptor {
                selector: 0x30,
                base: 0x7100_0000,
                limit: (TaskState32::BYTE_LEN - 1) as u32,
                dpl: 0,
                present,
                kind,
            };

            assert!(cpu.prepare_task_switch(
                &mut mapped, incoming, reason, 0x0040_1005,
            ).is_err(), "{reason:?} with {kind:?}, present={present}");
            assert_eq!(cpu.pending_guest_fault, Some(expected_fault),
                "{reason:?} with {kind:?}, present={present}");
            assert_eq!(
                cpu.memory.read_slice(outgoing_tss, TaskState32::BYTE_LEN).unwrap(),
                before,
                "descriptor validation must precede outgoing TSS save",
            );
            assert_eq!(cpu.tr.selector, 0x28);
            assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy32);
        }
    }

    #[test]
    fn ring3_interrupt_gate_uses_16_bit_tss_sp0_ss0_and_iret_returns() {
        let mut mapped = image(&[0xcc, 0x90, 0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x7fff_ec00, limit: 0x27 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        cpu.memory.write_slice(0x7fff_ec08, &[0xff,0xff,0,0,0,0x9a,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec10, &[0xff,0xff,0,0,0,0x92,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec18, &[0xff,0xff,0,0,0,0xfa,0xcf,0]).unwrap();
        cpu.memory.write_slice(0x7fff_ec20, &[0xff,0xff,0,0,0,0xf2,0xcf,0]).unwrap();
        cpu.cs = SegmentCache {
            selector: 0x1b,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xfa,0xcf,0]),
            valid: true,
        };
        cpu.ss = SegmentCache {
            selector: 0x23,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0xf2,0xcf,0]),
            valid: true,
        };
        cpu.state.eflags = 0x202;

        let ring0_stack_top = 0x4000u16;
        cpu.memory.map_stack_region(0x3000, 0x2000).unwrap();
        let tss_base = 0x7fff_eb00;
        cpu.memory.write_slice(tss_base, &[0; TaskState16::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(tss_base + 2, &ring0_stack_top.to_le_bytes()).unwrap();
        cpu.memory.write_slice(tss_base + 4, &0x10u16.to_le_bytes()).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28,
            base: tss_base,
            limit: TaskState16::MIN_LIMIT,
            kind: TssDescriptorKind::Busy16,
            valid: true,
        };

        let target = mapped.entrypoint_va + 2;
        let gate = [
            target as u8, (target >> 8) as u8, 0x08, 0,
            0, 0xee, (target >> 16) as u8, (target >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed18, &gate).unwrap();
        let old_esp = cpu.state.esp;
        let old_flags = cpu.state.eflags;
        let return_eip = mapped.entrypoint_va + 1;

        cpu.deliver_software_interrupt(&mut mapped, 3, return_eip, true, None).unwrap();
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.ss.selector, 0x10);
        assert_eq!(cpu.state.eip, target);
        assert_eq!(cpu.state.esp, u32::from(ring0_stack_top) - 20);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), return_eip);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x1b);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), old_flags);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 12).unwrap(), old_esp);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 16).unwrap(), 0x23);

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cs.selector, 0x1b);
        assert_eq!(cpu.ss.selector, 0x23);
        assert_eq!(cpu.state.eip, return_eip);
        assert_eq!(cpu.state.esp, old_esp);
    }

    #[test]
    fn real_paged_memory_access_fault_is_delivered_through_page_fault_idt_gate() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x7000).unwrap();

        // Identity-map the low eight pages. The data target at 0x8000 is
        // deliberately absent; code, GDT, IDT and the exception stack remain
        // accessible while the guest instruction triggers #PF.
        cpu.memory.write_u32(0x1000, 0x2007).unwrap();
        for page in 0u32..8 {
            cpu.memory.write_u32(0x2000 + page * 4, page * 0x1000 | 0x7).unwrap();
        }

        let code_selector = [
            0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0,
        ];
        cpu.memory.write_slice(0x6008, &code_selector).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x6000, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x5000, limit: 14 * 8 + 7 };

        let handler = 0x4100u32;
        let page_fault_gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0,
            0, 0x8e, (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(0x5000 + 14 * 8, &page_fault_gate).unwrap();
        cpu.memory.write_slice(0x4000, &[0xa1, 0x00, 0x80, 0x00, 0x00]).unwrap(); // mov eax, [0x8000]
        cpu.memory.write_slice(handler, &[0x90]).unwrap();

        cpu.cs = SegmentCache {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode(code_selector),
            valid: true,
        };
        cpu.cs_base = 0;
        cpu.state.eip = 0x4000;
        cpu.state.esp = 0x7ff0;
        cpu.state.eflags = 0x202;
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr2, 0x8000);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.state.esp, 0x7fe0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x4000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), 0x08);
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn task_switch_cr3_change_selects_the_incoming_page_directory() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0xb000).unwrap();

        let old_cr3 = 0x1000u32;
        let new_cr3 = 0x5000u32;
        let old_page_table = 0x2000u32;
        let new_page_table = 0x6000u32;
        cpu.memory.write_u32(old_cr3, old_page_table | 0x7).unwrap();
        cpu.memory.write_u32(new_cr3, new_page_table | 0x7).unwrap();
        for page in 0u32..9 {
            let entry = page * 0x1000 | 0x7;
            cpu.memory.write_u32(old_page_table + page * 4, entry).unwrap();
            cpu.memory.write_u32(new_page_table + page * 4, entry).unwrap();
        }
        cpu.memory.write_u32(old_page_table + 9 * 4, 0xa000 | 0x7).unwrap();
        cpu.memory.write_u32(new_page_table + 9 * 4, 0xb000 | 0x7).unwrap();
        cpu.memory.write_u32(0xa000, 0xaaaa_1111).unwrap();
        cpu.memory.write_u32(0xb000, 0xbbbb_2222).unwrap();

        let gdt_base = 0x7000u32;
        let outgoing_tss = 0x7100u32;
        let incoming_tss = 0x7200u32;
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let encode_tss = |base: u32, access: u8| [
            0x67, 0, base as u8, (base >> 8) as u8, (base >> 16) as u8,
            access, 0, (base >> 24) as u8,
        ];
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff,0xff,0,0,0,0x9b,0xcf,0]);
        gdt[16..24].copy_from_slice(&[0xff,0xff,0,0,0,0x93,0xcf,0]);
        gdt[0x28..0x30].copy_from_slice(&encode_tss(outgoing_tss, 0x8b));
        gdt[0x30..0x38].copy_from_slice(&encode_tss(incoming_tss, 0x89));
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();

        cpu.memory.write_slice(outgoing_tss, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        incoming[28..32].copy_from_slice(&new_cr3.to_le_bytes());
        incoming[32..36].copy_from_slice(&0x1234u32.to_le_bytes());
        incoming[36..40].copy_from_slice(&0x202u32.to_le_bytes());
        incoming[56..60].copy_from_slice(&0x8000u32.to_le_bytes());
        for (offset, selector) in [
            (72, 0x10u16), (76, 0x08), (80, 0x10),
            (84, 0x10), (88, 0x10), (92, 0x10),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(incoming_tss, &incoming).unwrap();

        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_tss, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.cr3 = old_cr3;
        cpu.cr0 |= (1 << 31) | (1 << 16);
        cpu.state.eip = 0x1000;
        cpu.state.esp = 0x8000;
        cpu.cs = SegmentCache {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x9b,0xcf,0]),
            valid: true,
        };
        cpu.ss = SegmentCache {
            selector: 0x10,
            descriptor: SegmentDescriptor::decode([0xff,0xff,0,0,0,0x93,0xcf,0]),
            valid: true,
        };
        cpu.ds = cpu.ss;
        cpu.es = cpu.ss;
        cpu.fs = cpu.ss;
        cpu.gs = cpu.ss;

        assert_eq!(cpu.translate_linear(&mut mapped, 0x9000, false, false).unwrap(), 0xa000);
        let target = TssDescriptor::from_fields(0x30, incoming_tss, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(&mut mapped, target, TaskSwitchReason::Jump, 0x1005).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        cpu.load_incoming_task_state(&mut mapped, &plan).unwrap();
        cpu.check_incoming_task_eip().unwrap();

        assert_eq!(cpu.cr3, new_cr3);
        assert_eq!(cpu.tr.selector, 0x30);
        assert_eq!(cpu.translate_linear(&mut mapped, 0x9000, false, false).unwrap(), 0xb000);
        assert_eq!(cpu.read_mem(&mut mapped, 0x9000, 4).unwrap(), 0xbbbb_2222);
    }

    #[test]
    fn mixed_width_switch_limit_faults_preserve_16_bit_outgoing_tss() {
        for (outgoing_limit, incoming_limit, expected_fault) in [
            (0x2au32, 0x67u32, GuestFault::InvalidTss(0x28)),
            (0x2bu32, 0x66u32, GuestFault::InvalidTss(0x30)),
        ] {
            let mut mapped = image(&[0x90]);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            let outgoing_tss = 0x7100_0000;
            let incoming_tss = 0x7200_0000;
            cpu.memory.map_stack_region(outgoing_tss, 0x1000).unwrap();
            cpu.memory.map_stack_region(incoming_tss, 0x1000).unwrap();
            cpu.memory.write_slice(outgoing_tss, &[0xa5; TaskState16::BYTE_LEN]).unwrap();
            cpu.tr = TaskRegister {
                selector: 0x28,
                base: outgoing_tss,
                limit: outgoing_limit,
                kind: TssDescriptorKind::Busy16,
                valid: true,
            };
            let before = cpu.memory.read_slice(outgoing_tss, TaskState16::BYTE_LEN).unwrap().to_vec();
            let incoming = TssDescriptor {
                selector: 0x30,
                base: incoming_tss,
                limit: incoming_limit,
                dpl: 0,
                present: true,
                kind: TssDescriptorKind::Available32,
            };

            assert!(cpu.prepare_task_switch(
                &mut mapped, incoming, TaskSwitchReason::Call, 0x0040_1005,
            ).is_err());
            assert_eq!(cpu.pending_guest_fault, Some(expected_fault));
            assert_eq!(
                cpu.memory.read_slice(outgoing_tss, TaskState16::BYTE_LEN).unwrap(),
                before,
            );
            assert_eq!(cpu.tr.selector, 0x28);
            assert_eq!(cpu.tr.kind, TssDescriptorKind::Busy16);
        }
    }

    #[test]
    fn scalar_dword_read_and_write_span_two_translated_pages() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_0ffe;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        cpu.memory.write_u32(pte + 4, 0x4007).unwrap();
        cpu.memory.write_slice(0x3ffe, &[0x11, 0x22]).unwrap();
        cpu.memory.write_slice(0x4000, &[0x33, 0x44]).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        assert_eq!(cpu.read_mem(&mut mapped, linear, 4).unwrap(), 0x4433_2211);
        cpu.write_linear_bytes(&mut mapped, linear, &[0xaa, 0xbb, 0xcc, 0xdd]).unwrap();
        assert_eq!(cpu.memory.read_slice(0x3ffe, 2).unwrap(), &[0xaa, 0xbb]);
        assert_eq!(cpu.memory.read_slice(0x4000, 2).unwrap(), &[0xcc, 0xdd]);
    }

    #[test]
    fn task_switch_clears_local_debug_enables_but_preserves_global_controls() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let incoming_base = 0x7200_0000;
        for base in [gdt_base, outgoing_base, incoming_base] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let mut gdt = [0u8; 0x38];
        gdt[0x28..0x30].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x8b, 0, 0]);
        gdt[0x30..0x38].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x89, 0, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(incoming_base, &[0; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };

        // Local enable bits L0/L1/L2/L3 and LE must clear. Global enables,
        // GD, and the RW/LEN control fields must survive the task switch.
        let initial_dr7 = 0x0001_23ff;
        cpu.debug_registers[7] = initial_dr7;
        let incoming = TssDescriptor::from_fields(
            0x30, incoming_base, 0x67, 0x89,
        ).unwrap();
        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Jump, 0x0040_1005,
        ).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();

        assert_eq!(cpu.debug_registers[7], initial_dr7 & !0x0000_0155);
        assert_eq!(cpu.debug_registers[7] & 0x0000_02aa, 0x0000_02aa);
        assert_ne!(cpu.debug_registers[7] & (1 << 13), 0); // GD preserved.
        assert_ne!(cpu.debug_registers[7] & 0x0001_0000, 0); // RW/LEN preserved.
    }

    #[test]
    fn mixed_width_incoming_16_bit_tss_page_fault_follows_outgoing_save() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x3000).unwrap();
        // Map the first page of linear 0x0080_0000 only.
        cpu.memory.write_u32(0x1008, 0x2007).unwrap();
        cpu.memory.write_u32(0x2000, 0x3007).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        let outgoing_tss = 0x0080_0000;
        cpu.memory.write_slice(0x3000, &[0xa5; 0x1000]).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28,
            base: outgoing_tss,
            limit: TaskState16::MIN_LIMIT,
            kind: TssDescriptorKind::Busy16,
            valid: true,
        };
        cpu.state.eip = 0x0040_1000;
        cpu.state.eax = 0x1234_5678;
        cpu.state.esp = 0x0000_4567;
        let incoming = TssDescriptor {
            selector: 0x30,
            base: outgoing_tss + 0x0ff0,
            limit: TaskState16::MIN_LIMIT,
            dpl: 0,
            present: true,
            kind: TssDescriptorKind::Available16,
        };
        let old_state = cpu.state;
        let old_cr0 = cpu.cr0;
        let old_tr = cpu.tr;

        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Call, 0x0040_1005,
        ).unwrap();
        assert!(cpu.commit_task_switch_metadata(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
        assert_eq!(cpu.cr2, incoming.base + TaskState16::MIN_LIMIT);
        assert_eq!(cpu.memory.read_u16(0x3000 + 14).unwrap(), 0x1005);
        assert_eq!(cpu.memory.read_u16(0x3000 + 18).unwrap(), 0x5678);
        assert_eq!(cpu.memory.read_u16(0x3000 + 26).unwrap(), 0x4567);
        assert_eq!(cpu.state, old_state);
        assert_eq!(cpu.cr0, old_cr0);
        assert_eq!(cpu.tr, old_tr);
    }

    #[test]
    fn cross_page_dword_write_is_atomic_when_wp_rejects_second_page() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x4000).unwrap();
        let linear = 0x0080_0ffe;
        let pde = 0x1000 + ((linear >> 22) & 0x3ff) * 4;
        let pte = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        cpu.memory.write_u32(pde, 0x2007).unwrap();
        cpu.memory.write_u32(pte, 0x3007).unwrap();
        // Present, supervisor-visible, read-only second page.
        cpu.memory.write_u32(pte + 4, 0x4005).unwrap();
        cpu.memory.write_slice(0x3ffe, &[0x11, 0x22]).unwrap();
        cpu.memory.write_slice(0x4000, &[0x33, 0x44]).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= (1 << 31) | (1 << 16); // PG + WP.

        assert!(cpu.write_linear_bytes(&mut mapped, linear, &[0xaa, 0xbb, 0xcc, 0xdd]).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0b011)));
        assert_eq!(cpu.cr2, linear + 2);
        assert_eq!(cpu.memory.read_slice(0x3ffe, 2).unwrap(), &[0x11, 0x22]);
        assert_eq!(cpu.memory.read_slice(0x4000, 2).unwrap(), &[0x33, 0x44]);
    }

    #[test]
    fn outgoing_tss_busy_type_mismatch_faults_before_incoming_busy_commit() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let incoming_base = 0x7200_0000;
        for base in [gdt_base, outgoing_base, incoming_base] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let mut gdt = [0u8; 0x38];
        // The GDT says Available32 while TR still represents the active
        // task as Busy32. Reject this stale descriptor before commit.
        gdt[0x28..0x30].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x89, 0, 0]);
        gdt[0x30..0x38].copy_from_slice(&[0x67, 0, 0, 0, 0, 0x89, 0, 0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(incoming_base, &[0; TaskState32::BYTE_LEN]).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eip = 0x0040_1000;
        let old_state = cpu.state;
        let old_tr = cpu.tr;
        let old_cr0 = cpu.cr0;
        let incoming = TssDescriptor::from_fields(
            0x30, incoming_base, 0x67, 0x89,
        ).unwrap();
        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Jump, 0x0040_1005,
        ).unwrap();

        assert!(cpu.commit_task_switch_metadata(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x28)));
        assert_eq!(cpu.tr, old_tr);
        assert_eq!(cpu.state, old_state);
        assert_eq!(cpu.cr0 & (1 << 3), old_cr0 & (1 << 3));
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(incoming_base, 2).unwrap(), &[0, 0]);
        // The outgoing task image is saved before BUSY preflight, as required
        // by task-switch fault ordering.
        assert_ne!(cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap(), &[0xa5; TaskState32::BYTE_LEN]);
    }

    #[test]
    fn benign_exception_delivery_fault_replaces_original_with_second_exception() {
        let mut mapped = image(&[0xf7, 0xf1]); // DIV ECX; ECX=0 raises #DE.
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x6000, 0x1000).unwrap();
        let code_descriptor = [0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0];
        cpu.memory.write_slice(0x6008, &code_descriptor).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x6000, limit: 0x0f };

        let make_gate = |selector: u16, offset: u32| [
            offset as u8, (offset >> 8) as u8,
            selector as u8, (selector >> 8) as u8,
            0, 0x8e, (offset >> 16) as u8, (offset >> 24) as u8,
        ];
        let mut idt = vec![0u8; 14 * 8];
        // The #DE gate points outside the GDT limit, so its attempted
        // delivery raises #GP(0x10). The #GP gate itself is valid.
        idt[0..8].copy_from_slice(&make_gate(0x10, 0x1111));
        idt[13 * 8..14 * 8].copy_from_slice(&make_gate(0x08, 0x1234));
        cpu.memory.write_slice(0x5000, &idt).unwrap();
        cpu.idtr = DescriptorTableRegister { base: 0x5000, limit: (idt.len() - 1) as u16 };
        cpu.cs = SegmentCache {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode(code_descriptor),
            valid: true,
        };
        cpu.cs_base = 0;
        cpu.state.eax = 1;
        cpu.state.ecx = 0;
        cpu.state.eflags = 0x202;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0x10);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), 0x08);
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn real_page_fault_during_page_fault_gate_fetch_escalates_to_double_fault() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x7000).unwrap();

        // Identity-map pages 0..4 and 6..7. Page 5, containing the #PF
        // gate descriptor, is intentionally absent. The #DF descriptor
        // straddles the end of page 4 but remains entirely mapped.
        cpu.memory.write_u32(0x1000, 0x2007).unwrap();
        for page in [0u32, 1, 2, 3, 4, 6, 7] {
            cpu.memory.write_u32(0x2000 + page * 4, page * 0x1000 | 0x7).unwrap();
        }

        let code_selector = [0xff, 0xff, 0, 0, 0, 0x9b, 0xcf, 0];
        cpu.memory.write_slice(0x6008, &code_selector).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x6000, limit: 0x0f };

        // #DF (vector 8) lives at 0x4ff8; #PF (vector 14) lives at
        // 0x5028, in the deliberately unmapped next page.
        cpu.idtr = DescriptorTableRegister { base: 0x4fb8, limit: 14 * 8 + 7 };
        let handler = 0x4100u32;
        let double_fault_gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0,
            0, 0x8e, (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(0x4ff8, &double_fault_gate).unwrap();
        cpu.memory.write_slice(0x4000, &[0xa1, 0x00, 0x80, 0x00, 0x00]).unwrap();
        cpu.memory.write_slice(handler, &[0x90]).unwrap();

        cpu.cs = SegmentCache {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode(code_selector),
            valid: true,
        };
        cpu.cs_base = 0;
        cpu.state.eip = 0x4000;
        cpu.state.esp = 0x7ff0;
        cpu.state.eflags = 0x202;
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr2, 0x5028);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.state.esp, 0x7fe0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x4000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), 0x08);
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn vm86_task_debug_trap_enters_ring_zero_with_full_vm86_frame() {
        let mut mapped = image(&[0x90, 0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_tss = 0x7100_0000;
        let incoming_tss = 0x7200_0000;
        let ring0_stack = 0x7300_0000;
        for base in [gdt_base, outgoing_tss, incoming_tss, ring0_stack] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        cpu.idtr = DescriptorTableRegister { base: 0x7fff_ed00, limit: 3 * 8 + 7 };
        let mut gdt = [0u8; 0x38];
        gdt[8..16].copy_from_slice(&[0xff,0xff,0,0,0,0x9a,0xcf,0]);
        gdt[16..24].copy_from_slice(&[0xff,0xff,0,0,0,0x92,0xcf,0]);
        gdt[0x28..0x30].copy_from_slice(&[0x67,0,0,0,0,0x89,0,0]); // incoming Available32
        gdt[0x30..0x38].copy_from_slice(&[0x67,0,0,0,0,0x8b,0,0]); // outgoing Busy32
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_tss, &[0; TaskState32::BYTE_LEN]).unwrap();

        let handler = mapped.entrypoint_va + 1;
        let debug_gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0,
            0, 0x8e, (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(0x7fff_ed08, &debug_gate).unwrap();

        let mut incoming = [0u8; TaskState32::BYTE_LEN];
        incoming[4..8].copy_from_slice(&(ring0_stack + 0x1000).to_le_bytes()); // ESP0
        incoming[8..10].copy_from_slice(&0x10u16.to_le_bytes()); // SS0
        incoming[32..36].copy_from_slice(&0x1234u32.to_le_bytes()); // EIP
        incoming[36..40].copy_from_slice(&((1 << 17) | 0x202u32).to_le_bytes()); // VM + IF
        incoming[56..60].copy_from_slice(&0x0100u32.to_le_bytes()); // VM86 ESP
        for (offset, selector) in [
            (72, 0x4000u16), (76, 0x1234), (80, 0x2000),
            (84, 0x3000), (88, 0x5000), (92, 0x6000),
        ] {
            incoming[offset..offset + 2].copy_from_slice(&selector.to_le_bytes());
        }
        incoming[100..102].copy_from_slice(&1u16.to_le_bytes()); // TSS.T
        incoming[102..104].copy_from_slice(&104u16.to_le_bytes());
        cpu.memory.write_slice(incoming_tss, &incoming).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x30, base: outgoing_tss, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };

        let target = TssDescriptor::from_fields(0x28, incoming_tss, 0x67, 0x89).unwrap();
        let plan = cpu.prepare_task_switch(
            &mut mapped, target, TaskSwitchReason::Jump, 0x0040_1005,
        ).unwrap();
        cpu.commit_task_switch_metadata(&mut mapped, &plan).unwrap();
        cpu.load_incoming_task_state(&mut mapped, &plan).unwrap();
        cpu.check_incoming_task_eip().unwrap();

        assert_ne!(cpu.state.eflags & (1 << 17), 0);
        assert!(cpu.pending_task_debug_trap);
        assert_ne!(cpu.debug_registers[6] & (1 << 15), 0);
        let vm86_flags = cpu.state.eflags;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert!(!cpu.pending_task_debug_trap);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.current_cpl(), 0);
        assert_eq!(cpu.cs.selector, 0x08);
        assert_eq!(cpu.ss.selector, 0x10);
        assert_eq!(cpu.state.esp, ring0_stack + 0x1000 - 36);
        assert_eq!(cpu.state.eflags & (1 << 17), 0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0x1234);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x1234);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), vm86_flags);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 12).unwrap(), 0x0100);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 16).unwrap(), 0x2000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 20).unwrap(), 0x4000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 24).unwrap(), 0x3000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 28).unwrap(), 0x5000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 32).unwrap(), 0x6000);
        assert_ne!(cpu.debug_registers[6] & (1 << 15), 0); // DR6.BT survives delivery.
    }

    #[test]
    fn nt_iret_backlink_descriptor_page_fault_precedes_outgoing_tss_save() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x7000).unwrap();
        cpu.memory.write_u32(0x1000, 0x2007).unwrap();
        for page in 0u32..8 {
            cpu.memory.write_u32(0x2000 + page * 4, page * 0x1000 | 0x7).unwrap();
        }
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        cpu.gdtr = DescriptorTableRegister { base: 0x8000, limit: 0x37 };
        cpu.tr = TaskRegister {
            selector: 0x28,
            base: 0x7000,
            limit: (TaskState32::BYTE_LEN - 1) as u32,
            kind: TssDescriptorKind::Busy32,
            valid: true,
        };
        cpu.memory.write_slice(0x7000, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        cpu.memory.write_slice(0x7000, &0x30u16.to_le_bytes()).unwrap();
        cpu.state.eip = 0x1234;
        cpu.state.eflags |= 1 << 14; // NT selects nested-task IRET.
        let old_state = cpu.state;
        let old_tr = cpu.tr;

        assert!(cpu.task_return_iret(&mut mapped, 0x1235).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
        assert_eq!(cpu.cr2, 0x8030);
        assert_eq!(cpu.state, old_state);
        assert_eq!(cpu.tr, old_tr);
        assert_eq!(cpu.cr0 & (1 << 3), 0);
        assert_eq!(
            cpu.memory.read_slice(0x7000 + 32, TaskState32::BYTE_LEN - 32).unwrap(),
            &[0xa5; TaskState32::BYTE_LEN - 32],
            "outgoing task state must not be saved before backlink descriptor lookup"
        );
    }

    #[test]
    fn nt_iret_backlink_page_fault_precedes_outgoing_tss_save() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x7000).unwrap();
        // Map the page directory and the first eight identity pages. The
        // current TSS starts on the deliberately absent ninth page.
        cpu.memory.write_u32(0x1000, 0x2007).unwrap();
        for page in 0u32..8 {
            cpu.memory.write_u32(0x2000 + page * 4, page * 0x1000 | 0x7).unwrap();
        }
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;
        cpu.tr = TaskRegister {
            selector: 0x28,
            base: 0x8000,
            limit: (TaskState32::BYTE_LEN - 1) as u32,
            kind: TssDescriptorKind::Busy32,
            valid: true,
        };
        cpu.state.eip = 0x1234;
        cpu.state.eflags |= 1 << 14; // NT selects nested-task IRET.
        let old_state = cpu.state;
        let old_tr = cpu.tr;

        assert!(cpu.task_return_iret(&mut mapped, 0x1235).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0)));
        assert_eq!(cpu.cr2, 0x8000);
        assert_eq!(cpu.state, old_state);
        assert_eq!(cpu.tr, old_tr);
        assert_eq!(cpu.cr0 & (1 << 3), 0);
    }

    #[test]
    fn nt_iret_outgoing_busy_mismatch_faults_before_return_task_commit() {
        let mut mapped = image(&[0xcf]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let gdt_base = 0x7000_0000;
        let outgoing_base = 0x7100_0000;
        let backlink_base = 0x7200_0000;
        for base in [gdt_base, outgoing_base, backlink_base] {
            cpu.memory.map_stack_region(base, 0x1000).unwrap();
        }
        cpu.gdtr = DescriptorTableRegister { base: gdt_base, limit: 0x37 };
        let mut gdt = [0u8; 0x38];
        // Current TR claims Busy32 but the descriptor was changed to Available32.
        gdt[0x28..0x30].copy_from_slice(&[0x67,0,0,0,0,0x89,0,0]);
        gdt[0x30..0x38].copy_from_slice(&[0x67,0,0,0,0,0x8b,0,0]);
        cpu.memory.write_slice(gdt_base, &gdt).unwrap();
        cpu.memory.write_slice(outgoing_base, &[0xa5; TaskState32::BYTE_LEN]).unwrap();
        let mut backlink_task = [0u8; TaskState32::BYTE_LEN];
        backlink_task[0..2].copy_from_slice(&0x30u16.to_le_bytes());
        cpu.memory.write_slice(backlink_base, &backlink_task).unwrap();
        cpu.tr = TaskRegister {
            selector: 0x28, base: outgoing_base, limit: 0x67,
            kind: TssDescriptorKind::Busy32, valid: true,
        };
        cpu.state.eip = 0x0040_2000;
        cpu.state.eflags |= 1 << 14; // NT selects nested-task IRET.
        let old_state = cpu.state;
        let old_tr = cpu.tr;
        let old_cr0 = cpu.cr0;
        let incoming = TssDescriptor::from_fields(
            0x30, backlink_base, 0x67, 0x8b,
        ).unwrap();
        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Iret, 0x0040_2001,
        ).unwrap();

        assert!(cpu.commit_task_switch_metadata(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::GeneralProtection(0x28)));
        assert_eq!(cpu.tr, old_tr);
        assert_eq!(cpu.state, old_state);
        assert_eq!(cpu.cr0 & (1 << 3), old_cr0 & (1 << 3));
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x2d, 1).unwrap(), &[0x89]);
        assert_eq!(cpu.memory.read_slice(gdt_base + 0x35, 1).unwrap(), &[0x8b]);
        assert_eq!(cpu.memory.read_slice(backlink_base, 2).unwrap(), &0x30u16.to_le_bytes());
        assert_ne!(cpu.memory.read_slice(outgoing_base, TaskState32::BYTE_LEN).unwrap(), &[0xa5; TaskState32::BYTE_LEN]);
    }

    #[test]
    fn instruction_fetch_page_fault_uses_read_error_code_and_faulting_eip() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x7000).unwrap();
        cpu.memory.write_u32(0x1000, 0x2007).unwrap();
        for page in 0u32..8 {
            cpu.memory.write_u32(0x2000 + page * 4, page * 0x1000 | 0x7).unwrap();
        }
        // Page 8 (linear 0x8000), where EIP points, is intentionally absent.
        let code_selector = [0xff,0xff,0,0,0,0x9b,0xcf,0];
        cpu.memory.write_slice(0x6008, &code_selector).unwrap();
        cpu.gdtr = DescriptorTableRegister { base: 0x6000, limit: 0x0f };
        cpu.idtr = DescriptorTableRegister { base: 0x5000, limit: 14 * 8 + 7 };
        let handler = 0x4100u32;
        let gate = [
            handler as u8, (handler >> 8) as u8, 0x08, 0,
            0, 0x8e, (handler >> 16) as u8, (handler >> 24) as u8,
        ];
        cpu.memory.write_slice(0x5000 + 14 * 8, &gate).unwrap();
        cpu.memory.write_slice(handler, &[0x90]).unwrap();
        cpu.cs = SegmentCache {
            selector: 0x08,
            descriptor: SegmentDescriptor::decode(code_selector),
            valid: true,
        };
        cpu.cs_base = 0;
        cpu.state.eip = 0x8000;
        cpu.state.esp = 0x7ff0;
        cpu.state.eflags = 0x202;
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        assert_eq!(cpu.step(&mut mapped).unwrap(), None);
        assert_eq!(cpu.cr2, 0x8000);
        assert_eq!(cpu.state.eip, handler);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp).unwrap(), 0);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 4).unwrap(), 0x8000);
        assert_eq!(cpu.memory.read_u32(cpu.state.esp + 8).unwrap(), 0x08);
        assert_eq!(cpu.pending_guest_fault, None);
    }

    #[test]
    fn outgoing_16_bit_tss_partial_save_fault_keeps_earlier_field() {
        let mut mapped = image(&[0x90]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        cpu.memory.map_stack_region(0x1000, 0x3000).unwrap();
        cpu.memory.write_u32(0x1008, 0x2007).unwrap();
        cpu.memory.write_u32(0x2000, 0x3007).unwrap(); // Only first TSS page mapped.
        cpu.memory.write_slice(0x3000, &[0xa5; 0x1000]).unwrap();
        cpu.cr3 = 0x1000;
        cpu.cr0 |= 1 << 31;

        let outgoing_base = 0x0080_0ff0;
        cpu.tr = TaskRegister {
            selector: 0x28,
            base: outgoing_base,
            limit: TaskState16::MIN_LIMIT,
            kind: TssDescriptorKind::Busy16,
            valid: true,
        };
        cpu.state.eip = 0x1234;
        cpu.state.eflags = 0x0202;
        cpu.state.eax = 0x5678;
        let incoming = TssDescriptor {
            selector: 0x30,
            base: 0x7100_0000,
            limit: (TaskState32::BYTE_LEN - 1) as u32,
            dpl: 0,
            present: true,
            kind: TssDescriptorKind::Available32,
        };
        let plan = cpu.prepare_task_switch(
            &mut mapped, incoming, TaskSwitchReason::Call, 0x1235,
        ).unwrap();

        assert!(cpu.commit_outgoing_task_state(&mut mapped, &plan).is_err());
        assert_eq!(cpu.pending_guest_fault, Some(GuestFault::PageFault(0b010)));
        assert_eq!(cpu.cr2, outgoing_base + 16);
        assert_eq!(cpu.memory.read_slice(0x3ffe, 2).unwrap(), &0x1235u16.to_le_bytes());
        assert_eq!(cpu.memory.read_slice(0x3ffc, 2).unwrap(), &[0xa5, 0xa5]);
        assert_eq!(cpu.state.eip, 0x1234);
        assert_eq!(cpu.tr.selector, 0x28);
    }
}
