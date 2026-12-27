//! Bounded Linux x86-64 integer tier with guarded interpreter exits.
use super::{Cpu, ALU_FLAGS_MASK, FLAG_AF};
use crate::image::CodeStamp;
use crate::image::MappedImage;
use iced_x86::{
    Code, Decoder, DecoderOptions, Encoder, Instruction, MemoryOperand, Mnemonic, OpKind, Register,
};
use std::ffi::c_void;
use std::ptr::NonNull;

const MAX_INSTRUCTIONS: usize = 32;
const MAX_BYTES: usize = MAX_INSTRUCTIONS * 6;
const GUEST: [Register; 8] = [
    Register::EAX,
    Register::ECX,
    Register::EDX,
    Register::EBX,
    Register::ESP,
    Register::EBP,
    Register::ESI,
    Register::EDI,
];
// SysV caller-saved registers. RDI holds the state pointer. RSP is never guest ESP.
const HOST: [Register; 8] = [
    Register::EAX,
    Register::ECX,
    Register::EDX,
    Register::ESI,
    Register::R8D,
    Register::R9D,
    Register::R10D,
    Register::R11D,
];

#[derive(Clone, Copy)]
enum Source {
    Register(usize),
    Immediate(u32),
}

#[derive(Clone, Copy)]
enum Operation {
    Move,
    Add,
    Sub,
    And,
    Or,
    Xor,
    Cmp,
    Test,
    Inc,
    Dec,
}

impl Operation {
    #[cfg(test)]
    fn alu(self) -> Option<u8> {
        match self {
            Self::Move => None,
            Self::Add => Some(0),
            Self::Or => Some(1),
            Self::And => Some(4),
            Self::Sub => Some(5),
            Self::Xor => Some(6),
            Self::Cmp => Some(7),
            Self::Test => Some(4),
            Self::Inc => Some(0),
            Self::Dec => Some(5),
        }
    }

    fn codes(self) -> (Code, Code) {
        match self {
            Self::Move => (Code::Mov_rm32_r32, Code::Mov_r32_imm32),
            Self::Add => (Code::Add_rm32_r32, Code::Add_rm32_imm32),
            Self::Sub => (Code::Sub_rm32_r32, Code::Sub_rm32_imm32),
            Self::And => (Code::And_rm32_r32, Code::And_rm32_imm32),
            Self::Or => (Code::Or_rm32_r32, Code::Or_rm32_imm32),
            Self::Xor => (Code::Xor_rm32_r32, Code::Xor_rm32_imm32),
            Self::Cmp => (Code::Cmp_rm32_r32, Code::Cmp_rm32_imm32),
            Self::Test => (Code::Test_rm32_r32, Code::Test_rm32_imm32),
            Self::Inc | Self::Dec => unreachable!("unary operation"),
        }
    }
}

struct Instruction32 {
    operation: Operation,
    destination: usize,
    source: Source,
}

struct Block {
    guest_bytes: Vec<u8>,
    instructions: Vec<Instruction32>,
    last_offset: u32,
}

impl Block {
    fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Err("block size outside experiment bounds");
        }
        let mut decoder = Decoder::new(32, bytes, DecoderOptions::NONE);
        let mut instructions = Vec::new();
        let mut last_offset = 0;
        while decoder.can_decode() {
            if instructions.len() == MAX_INSTRUCTIONS {
                return Err("too many instructions in block");
            }
            last_offset = decoder.position() as u32;
            // Admit only unprefixed, two-operand integer opcodes. In
            // particular, no guest memory or control flow can reach the emitter.
            if !matches!(
                bytes[last_offset as usize],
                0x01 | 0x03
                    | 0x05
                    | 0x09
                    | 0x0b
                    | 0x0d
                    | 0x21
                    | 0x23
                    | 0x25
                    | 0x29
                    | 0x2b
                    | 0x2d
                    | 0x31
                    | 0x33
                    | 0x35
                    | 0x39
                    | 0x3b
                    | 0x3d
                    | 0x40..=0x4f
                    | 0x81
                    | 0x85
                    | 0x83
                    | 0x89
                    | 0x8b
                    | 0xb8..=0xbf | 0xc7
            ) {
                return Err("unsupported opcode or prefix");
            }
            let decoded = decoder.decode();
            let operation = match decoded.mnemonic() {
                Mnemonic::Mov => Operation::Move,
                Mnemonic::Add => Operation::Add,
                Mnemonic::Sub => Operation::Sub,
                Mnemonic::And => Operation::And,
                Mnemonic::Or => Operation::Or,
                Mnemonic::Xor => Operation::Xor,
                Mnemonic::Cmp => Operation::Cmp,
                Mnemonic::Test => Operation::Test,
                Mnemonic::Inc => Operation::Inc,
                Mnemonic::Dec => Operation::Dec,
                _ => return Err("unsupported operation"),
            };
            let unary = matches!(operation, Operation::Inc | Operation::Dec);
            if decoded.op_count() != if unary { 1 } else { 2 }
                || decoded.op0_kind() != OpKind::Register
            {
                return Err("unsupported destination operand");
            }
            let destination = register_index(decoded.op0_register())?;
            let source = if unary {
                Source::Immediate(1)
            } else {
                match decoded.op1_kind() {
                    OpKind::Register => Source::Register(register_index(decoded.op1_register())?),
                    OpKind::Immediate32 => Source::Immediate(decoded.immediate32()),
                    OpKind::Immediate8to32 => Source::Immediate(decoded.immediate8to32() as u32),
                    _ => return Err("unsupported source operand"),
                }
            };
            instructions.push(Instruction32 {
                operation,
                destination,
                source,
            });
        }
        Ok(Self {
            guest_bytes: bytes.to_vec(),
            instructions,
            last_offset,
        })
    }

    #[cfg(test)]
    fn run_decoded(&self, frame: &mut Frame) {
        for instruction in &self.instructions {
            let lhs = frame.registers[instruction.destination];
            let rhs = match instruction.source {
                Source::Register(index) => frame.registers[index],
                Source::Immediate(value) => value,
            };
            let result = if let Some(op) = instruction.operation.alu() {
                let (result, flags) = Cpu::compute_alu(op, lhs, rhs, 32, false);
                let mask = if matches!(instruction.operation, Operation::Inc | Operation::Dec) {
                    ALU_FLAGS_MASK & !super::FLAG_CF
                } else {
                    ALU_FLAGS_MASK
                };
                frame.flags = (frame.flags & !u64::from(mask)) | u64::from(flags & mask);
                result
            } else {
                rhs
            };
            if !matches!(instruction.operation, Operation::Cmp | Operation::Test) {
                frame.registers[instruction.destination] = result;
            }
        }
    }
}

fn register_index(register: Register) -> Result<usize, &'static str> {
    GUEST
        .iter()
        .position(|&candidate| candidate == register)
        .ok_or("expected 32-bit GPR")
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Frame {
    registers: [u32; 8],
    flags: u64,
}

struct NativeBlock {
    code: Executable,
    flags_mask: u32,
}

impl NativeBlock {
    fn compile(block: &Block) -> Result<Self, String> {
        let (bytes, flags_mask) = Self::encode(block).map_err(|err| err.to_string())?;
        Ok(Self {
            code: Executable::new(&bytes)?,
            flags_mask,
        })
    }

    fn encode(block: &Block) -> Result<(Vec<u8>, u32), iced_x86::IcedError> {
        let mut encoder = Encoder::new(64);
        let mut emit = |instruction: Instruction| -> Result<(), iced_x86::IcedError> {
            encoder.encode(&instruction, 0)?;
            Ok(())
        };
        let field =
            |index: usize| MemoryOperand::with_base_displ(Register::RDI, (index * 4) as i64);
        emit(Instruction::with(Code::Endbr64))?;
        for (index, &register) in HOST.iter().enumerate() {
            emit(Instruction::with2(
                Code::Mov_r32_rm32,
                register,
                field(index),
            )?)?;
        }
        let flags = MemoryOperand::with_base_displ(
            Register::RDI,
            std::mem::offset_of!(Frame, flags) as i64,
        );
        if block
            .instructions
            .iter()
            .any(|i| matches!(i.operation, Operation::Inc | Operation::Dec))
        {
            emit(Instruction::with2(Code::Bt_rm64_imm8, flags, 0u32)?)?;
        }
        let mut flags_mask = 0;
        for instruction in &block.instructions {
            let destination = HOST[instruction.destination];
            let encoded = match instruction.operation {
                Operation::Inc => Instruction::with1(Code::Inc_rm32, destination)?,
                Operation::Dec => Instruction::with1(Code::Dec_rm32, destination)?,
                operation => {
                    let (register_code, immediate_code) = operation.codes();
                    match instruction.source {
                        Source::Register(index) => {
                            Instruction::with2(register_code, destination, HOST[index])?
                        }
                        Source::Immediate(value) => {
                            Instruction::with2(immediate_code, destination, value)?
                        }
                    }
                }
            };
            emit(encoded)?;
            match instruction.operation {
                Operation::Move => {}
                // AF is undefined on logical operations. The reference
                // interpreter deterministically clears it.
                Operation::And | Operation::Or | Operation::Xor | Operation::Test => {
                    flags_mask = ALU_FLAGS_MASK & !FLAG_AF
                }
                _ => flags_mask = ALU_FLAGS_MASK,
            }
        }
        if flags_mask != 0 {
            emit(Instruction::with(Code::Pushfq))?;
            emit(Instruction::with1(Code::Pop_rm64, flags)?)?;
        }
        for (index, &register) in HOST.iter().enumerate() {
            emit(Instruction::with2(
                Code::Mov_rm32_r32,
                field(index),
                register,
            )?)?;
        }
        emit(Instruction::with(Code::Retnq))?;

        Ok((encoder.take_buffer(), flags_mask))
    }

    fn run(&self, frame: &mut Frame) {
        let old_flags = frame.flags;
        self.code.call(frame);
        frame.flags = if self.flags_mask == 0 {
            old_flags
        } else {
            (old_flags & !u64::from(ALU_FLAGS_MASK)) | (frame.flags & u64::from(self.flags_mask))
        };
    }
}

// Linux x86-64 only. The encoder writes a private RW mapping, then changes
// it to RX before creating a callable pointer. There is no RWX interval.
struct Executable {
    address: NonNull<c_void>,
    len: usize,
}

impl Executable {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        const READ: i32 = 1;
        const WRITE: i32 = 2;
        const EXECUTE: i32 = 4;
        const PRIVATE_ANONYMOUS: i32 = 0x22;
        let len = bytes.len();
        let address = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                READ | WRITE,
                PRIVATE_ANONYMOUS,
                -1,
                0,
            )
        };
        if address as usize == usize::MAX {
            return Err(format!("mmap: {}", std::io::Error::last_os_error()));
        }
        let Some(address) = NonNull::new(address) else {
            unsafe { munmap(address, len) };
            return Err("mmap returned a null code address".into());
        };
        let region = Self { address, len };
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), address.as_ptr().cast(), len) };
        if unsafe { mprotect(address.as_ptr(), len, READ | EXECUTE) } != 0 {
            return Err(format!("mprotect: {}", std::io::Error::last_os_error()));
        }
        Ok(region)
    }

    fn call(&self, frame: &mut Frame) {
        // Only instructions emitted from checked operands above are callable.
        // The mapping remains RX and alive for the duration of the call.
        let entry: unsafe extern "C" fn(*mut Frame) =
            unsafe { std::mem::transmute(self.address.as_ptr()) };
        unsafe { entry(frame) };
    }
}

impl Drop for Executable {
    fn drop(&mut self) {
        unsafe { munmap(self.address.as_ptr(), self.len) };
    }
}

extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

// Cache is local to a single guest CPU. Entries specialize only in straight
// line register operations and an optional final relative conditional jump.
const SLOTS: usize = 4096;
const HOT: u8 = 12;
const MISSION_UPDATE: u32 = 0x0042_f82e;

#[derive(Default)]
struct Slot {
    key: u32,
    stamp: Option<CodeStamp>,
    visits: u8,
    compiled: Option<Translation>,
}

struct Compiled {
    block: NativeBlock,
    end: u32,
    last: u32,
    count: usize,
    branch: Option<(u8, u32)>,
}

impl Compiled {
    fn compile(bytes: &[u8], start: u32) -> Option<Self> {
        let mut decoder = Decoder::with_ip(32, bytes, u64::from(start), DecoderOptions::NONE);
        let mut operations = Vec::new();
        let mut end = start;
        let mut last = start;
        let mut branch = None;
        while decoder.can_decode() && operations.len() < MAX_INSTRUCTIONS {
            let offset = decoder.position();
            let instruction = decoder.decode();
            let next = instruction.next_ip32();
            if instruction.is_invalid()
                || next <= end
                || (end <= MISSION_UPDATE && next > MISSION_UPDATE)
            {
                break;
            }
            let raw = &bytes[offset..decoder.position()];
            // Short Jcc or unprefixed near Jcc. Direct targets are checked
            // against the live CS limit before any register is committed.
            if !operations.is_empty()
                && ((raw.len() == 2 && matches!(raw[0], 0x70..=0x7f))
                    || (raw.len() == 6 && raw[0] == 0x0f && matches!(raw[1], 0x80..=0x8f)))
            {
                branch = Some((
                    raw[usize::from(raw.len() == 6)] & 15,
                    instruction.near_branch32(),
                ));
                last = end;
                end = next;
                break;
            }
            let Ok(mut decoded) = Block::decode(raw) else {
                break;
            };
            operations.append(&mut decoded.instructions);
            last = end;
            end = next;
        }
        let count = operations.len() + usize::from(branch.is_some());
        if count < 2 {
            return None;
        }
        let block = NativeBlock::compile(&Block {
            guest_bytes: Vec::new(),
            instructions: operations,
            last_offset: 0,
        })
        .ok()?;
        Some(Self {
            block,
            end,
            last,
            count,
            branch,
        })
    }

    fn run(&self, cpu: &mut Cpu, budget: usize) -> usize {
        if budget < self.count
            || !eligible(cpu, self.end)
            || self
                .branch
                .is_some_and(|(_, target)| target > cpu.cs.descriptor.effective_limit)
        {
            return 0;
        }
        let Some(executed) = cpu.instructions_executed.checked_add(self.count) else {
            return 0;
        };
        let mut frame = Frame {
            registers: std::array::from_fn(|index| cpu.read_reg32(index as u8)),
            flags: u64::from(cpu.state.eflags),
        };
        self.block.run(&mut frame);
        for (index, value) in frame.registers.into_iter().enumerate() {
            cpu.write_reg32(index as u8, value);
        }
        cpu.state.eflags = frame.flags as u32;
        cpu.state.eip = self
            .branch
            .filter(|&(condition, _)| cpu.condition(condition))
            .map_or(self.end, |(_, target)| target);
        cpu.instructions_executed = executed;
        cpu.last_completed_instruction_eip = Some(self.last);
        cpu.active_segment_override = None;
        self.count
    }
}

// Predecoded MOV with a live effective address. Restrict direct accesses
// to heap backing; other regions and faulting accesses use the interpreter.
struct HeapMove {
    end: u32,
    reg: usize,
    base: Option<usize>,
    index: Option<usize>,
    scale: u32,
    displacement: u32,
    store: bool,
    stack: bool,
}

impl HeapMove {
    fn recognize(bytes: &[u8], start: u32) -> Option<Self> {
        if !matches!(bytes.first(), Some(0x89 | 0x8b)) {
            return None;
        }
        let mut decoder = Decoder::with_ip(32, bytes, u64::from(start), DecoderOptions::NONE);
        let ins = decoder.decode();
        let store = match ins.code() {
            Code::Mov_rm32_r32 if ins.op0_kind() == OpKind::Memory => true,
            Code::Mov_r32_rm32 if ins.op1_kind() == OpKind::Memory => false,
            _ => return None,
        };
        let end = ins.next_ip32();
        if end <= start || (start <= MISSION_UPDATE && end > MISSION_UPDATE) {
            return None;
        }
        let base = ins.memory_base();
        let index = ins.memory_index();
        Some(Self {
            end,
            reg: register_index(if store { ins.op1_register() } else { ins.op0_register() }).ok()?,
            base: if base == Register::None { None } else { Some(register_index(base).ok()?) },
            index: if index == Register::None { None } else { Some(register_index(index).ok()?) },
            scale: ins.memory_index_scale(),
            displacement: ins.memory_displacement32(),
            store,
            stack: matches!(base, Register::ESP | Register::EBP),
        })
    }

    fn run(&self, cpu: &mut Cpu, budget: usize) -> usize {
        if budget == 0 || !eligible(cpu, self.end) || cpu.write_watch.is_some()
            || cpu.cam_probe_state.is_some() || !cpu.memory.stack_regions.is_empty() {
            return 0;
        }
        let Some(executed) = cpu.instructions_executed.checked_add(1) else { return 0; };
        let offset = self.displacement
            .wrapping_add(self.base.map_or(0, |r| cpu.read_reg32(r as u8)))
            .wrapping_add(self.index.map_or(0, |r| cpu.read_reg32(r as u8).wrapping_mul(self.scale)));
        let segment = if self.stack { &cpu.ss } else { &cpu.ds };
        let Ok(linear) = segment.check_guest(offset, 4, self.store, false, self.stack) else { return 0; };
        // The interpreter splits accesses at page boundaries. Keep those
        // cases on its path and use its backing precedence for the rest.
        if linear & 4095 > 4092 || cpu.cr0 & (1 << 31) != 0 {
            return 0;
        }
        let Some(bytes) = cpu.memory.backed_slice(linear, 4) else { return 0; };
        if self.store {
            let value = cpu.read_reg32(self.reg as u8).to_le_bytes();
            if cpu.memory.write_slice(linear, &value).is_err() { return 0; }
        } else {
            let value = u32::from_le_bytes(bytes.try_into().unwrap());
            cpu.write_reg32(self.reg as u8, value);
        }
        cpu.last_completed_instruction_eip = Some(cpu.state.eip);
        cpu.state.eip = self.end;
        cpu.instructions_executed = executed;
        cpu.active_segment_override = None;
        1
    }
}

struct HeapMoves {
    moves: Vec<HeapMove>,
}

impl HeapMoves {
    fn recognize(bytes: &[u8], start: u32) -> Option<Self> {
        let mut moves = Vec::new();
        let mut address = start;
        while moves.len() < MAX_INSTRUCTIONS && address != MISSION_UPDATE {
            let offset = (address - start) as usize;
            let Some(op) = HeapMove::recognize(bytes.get(offset..)?, address) else {
                break;
            };
            address = op.end;
            moves.push(op);
            if (address - start) as usize >= bytes.len() {
                break;
            }
        }
        if moves.is_empty() { None } else { Some(Self { moves }) }
    }

    fn run(&self, cpu: &mut Cpu, budget: usize) -> usize {
        let mut count = 0;
        for op in self.moves.iter().take(budget) {
            if op.run(cpu, budget - count) == 0 {
                break;
            }
            count += 1;
        }
        count
    }
}

enum Translation {
    HeapMove(HeapMoves),
    Native(Compiled),
    KeyedWords(KeyedWords),
}

fn memory_operand(instruction: &Instruction, base: Register, index: Register) -> bool {
    instruction.memory_base() == base
        && instruction.memory_index() == index
        && instruction.memory_index_scale() == 1
        && !instruction.has_segment_prefix()
}

// Translation of a counted RGB565 color-key loop. Match the operations and
// relative control flow, independent of guest address and color key value.
struct KeyedWords {
    start: u32,
    end: u32,
    last: u32,
    key_offset: u32,
}

impl KeyedWords {
    fn recognize(bytes: &[u8], start: u32) -> Option<Self> {
        let mut decoder = Decoder::with_ip(32, bytes, u64::from(start), DecoderOptions::NONE);
        let [load, compare, skip, store, advance, dec, repeat] =
            std::array::from_fn(|_| decoder.decode());
        if load.code() != Code::Mov_r16_rm16 || load.op0_register() != Register::DX
            || !memory_operand(&load, Register::ECX, Register::None)
            || load.memory_displacement32() != 0
            || compare.code() != Code::Cmp_r16_rm16 || compare.op0_register() != Register::DX
            || !memory_operand(&compare, Register::EBP, Register::None)
            || skip.code() != Code::Je_rel8_32 || skip.near_branch32() != advance.ip32()
            || store.code() != Code::Mov_rm16_r16 || store.op1_register() != Register::DX
            || !memory_operand(&store, Register::ECX, Register::ESI)
            || store.memory_displacement32() != 0
            || advance.code() != Code::Add_rm32_imm8 || advance.op0_register() != Register::ECX
            || advance.immediate8to32() != 2
            || dec.code() != Code::Dec_r32 || dec.op0_register() != Register::EDI
            || repeat.code() != Code::Jne_rel8_32 || repeat.near_branch32() != start
            // Require the ordinary encodings, without redundant prefixes.
            || [load.len(), compare.len(), skip.len(), store.len(), advance.len(), dec.len(), repeat.len()]
                != [3, 4, 2, 4, 3, 1, 2]
        {
            return None;
        }
        if start <= MISSION_UPDATE && repeat.next_ip32() > MISSION_UPDATE {
            return None;
        }
        Some(Self {
            start,
            end: repeat.next_ip32(),
            last: repeat.ip32(),
            key_offset: compare.memory_displacement32(),
        })
    }

    fn execute(&self, cpu: &mut Cpu, budget: usize) -> Option<usize> {
        if !eligible(cpu, self.end) || cpu.write_watch.is_some() || cpu.cam_probe_state.is_some() {
            return None;
        }
        // Max one store per iteration. Leave any residual budget to the
        // interpreter so a slice never advances past a scheduler boundary.
        let count = (cpu.state.edi as usize).min(budget / 7).min(4096);
        if count == 0 {
            return None;
        }
        cpu.instructions_executed.checked_add(count * 7)?;
        let size = count * 2;
        let source = cpu.state.ecx;
        let destination = source.wrapping_add(cpu.state.esi);
        let key_at = cpu.state.ebp.wrapping_add(self.key_offset);
        let source_linear = cpu.ds.check_guest(source, size, false, false, false).ok()?;
        let dest_linear = cpu
            .ds
            .check_guest(destination, size, true, false, false)
            .ok()?;
        let key_linear = cpu.ss.check_guest(key_at, 2, false, false, true).ok()?;
        let memory = &mut cpu.memory;
        // Use only directly backed heap spans. Prove the key cannot be
        // changed by the store, then preserve forward read/write ordering
        // even when source and destination overlap.
        let base = memory.heap_base;
        let src = super::GuestMemory::region_offset(source_linear, base, memory.heap.len(), size)?;
        let dst = super::GuestMemory::region_offset(dest_linear, base, memory.heap.len(), size)?;
        if u64::from(key_linear) < u64::from(dest_linear) + size as u64
            && u64::from(key_linear) + 2 > u64::from(dest_linear)
        {
            return None;
        }
        let key: [u8; 2] = memory.backed_slice(key_linear, 2)?.try_into().ok()?;
        let mut word = [0; 2];
        let mut writes = 0;
        for offset in (0..size).step_by(2) {
            word.copy_from_slice(&memory.heap[src + offset..src + offset + 2]);
            if word != key {
                memory.heap[dst + offset..dst + offset + 2].copy_from_slice(&word);
                writes += 1;
            }
        }
        let last_source = source.wrapping_add(size as u32 - 2);
        let (_, add_flags) = Cpu::compute_alu(0, last_source, 2, 32, false);
        let before_dec = cpu.state.edi - count as u32 + 1;
        let (left, dec_flags) = Cpu::compute_alu(5, before_dec, 1, 32, false);
        cpu.apply_flags((dec_flags & !super::FLAG_CF) | (add_flags & super::FLAG_CF));
        cpu.state.edx = (cpu.state.edx & !0xffff) | u32::from(u16::from_le_bytes(word));
        cpu.state.ecx = source.wrapping_add(size as u32);
        cpu.state.edi = left;
        cpu.state.eip = if left == 0 { self.end } else { self.start };
        cpu.last_completed_instruction_eip = Some(self.last);
        cpu.active_segment_override = None;
        let executed = count * 6 + writes;
        cpu.instructions_executed += executed;
        Some(executed)
    }
}

fn eligible(cpu: &Cpu, end: u32) -> bool {
    let code = cpu.cs.descriptor;
    cpu.cs.valid
        && code.present()
        && code.executable()
        && code.default_32_bit()
        && code.base == 0
        && end - 1 <= code.effective_limit
        && cpu.state.eflags & ((1 << 8) | (1 << 16) | (1 << 17)) == 0
        && cpu.debug_registers[7] & 0xff == 0
        && !cpu.halted
        && cpu.interrupt_shadow == 0
        && cpu.pending_external_interrupt.is_none()
        && !cpu.pending_task_debug_trap
        && cpu.pending_guest_fault.is_none()
        && cpu.instruction_start.is_none()
        && cpu.pending_callbacks.is_empty()
}

pub(super) struct Cache {
    active: bool,
    compile: bool,
    slots: Vec<Slot>,
    last_fetch_page: Option<u32>,
    pub(super) instructions: usize,
    pub(super) entries: usize,
    pub(super) keyed: usize,
}

impl Cache {
    pub(super) fn new(compile: bool) -> Box<Self> {
        Box::new(Self {
            active: false,
            compile,
            slots: Vec::new(),
            last_fetch_page: None,
            instructions: 0,
            entries: 0,
            keyed: 0,
        })
    }

    pub(super) fn activate(&mut self) {
        if !self.active {
            if self.compile {
                self.slots.resize_with(SLOTS, Slot::default);
            }
            self.active = true;
        }
    }

    // Amortize the outer interpreter/scheduler dispatch over already-hot
    // register blocks. Do not cross the gameplay instrumentation boundary,
    // compile new blocks, or enter memory translations on a chained edge.
    pub(super) fn step_chain(&mut self, cpu: &mut Cpu, mapped: &mut MappedImage, budget: usize) -> usize {
        let mut total = self.step(cpu, mapped, budget);
        if total == 0 {
            return 0;
        }
        for _ in 0..15 {
            let address = cpu.state.eip;
            if total >= budget || address == MISSION_UPDATE {
                break;
            }
            let index = ((address ^ (address >> 12)) as usize) & (SLOTS - 1);
            let Some(stamp) = cpu.code_stamp(mapped, address) else { break; };
            self.last_fetch_page = Some(address & !4095);
            let slot = &self.slots[index];
            if slot.stamp != Some(stamp) { break; }
            if slot.key != address || !slot.stamp.is_some_and(|stamp| mapped.code_stamp_current(stamp)) {
                break;
            }
            let advanced = match &slot.compiled {
                Some(Translation::Native(block)) => block.run(cpu, budget - total),
                Some(Translation::HeapMove(block)) => block.run(cpu, budget - total),
                _ => break,
            };
            if advanced == 0 {
                break;
            }
            total += advanced;
            self.instructions += advanced;
            self.entries += 1;
        }
        total
    }

    pub(super) fn step(&mut self, cpu: &mut Cpu, mapped: &mut MappedImage, budget: usize) -> usize {
        if !self.active || cpu.cr0 & (1 << 31) != 0 || budget == 0 {
            return 0;
        }
        let address = cpu.state.eip;
        let page = address & !4095;
        if self.last_fetch_page != Some(page) || cpu.executable_page.is_none() {
            self.last_fetch_page = Some(page);
            cpu.executable_page = cpu.code_stamp(mapped, address);
        }
        if !self.compile || !cpu.memory.stack_regions.is_empty() {
            return 0;
        }
        let Some(hint) = cpu.executable_page else {
            return 0;
        };
        // A rejected hot candidate remains rejected until its code changes.
        // This is a fallback-only shortcut: it never authorizes execution,
        // and therefore does not replace the live eligibility checks below.
        let index = ((address ^ (address >> 12)) as usize) & (SLOTS - 1);
        let rejected = &self.slots[index];
        if rejected.key == address
            && rejected.visits == HOT
            && rejected.compiled.is_none()
            && rejected.stamp.is_some_and(|stamp| mapped.code_stamp_current(stamp))
        {
            return 0;
        }
        let bytes_left = (4096 - (address & 4095) as usize).min(MAX_BYTES);
        // A previously accepted candidate on the same live code generation
        // does not need another opcode classification. Still acquire the
        // CPU's live stamp below before using any compiled translation.
        let known_candidate = rejected.key == address
            && rejected.visits != 0
            && rejected.stamp.is_some_and(|stamp| mapped.code_stamp_current(stamp));
        if !known_candidate {
            let Some(bytes) = mapped.tracked_page_bytes(hint, address, bytes_left.min(2)) else {
                return 0;
            };
            let candidate = match bytes {
                [0x89 | 0x8b, modrm, ..] if *modrm < 0xc0 => true,
                [0x66, 0x8b, ..] => true, // Possible keyed word loop.
                [0x01 | 0x03 | 0x09 | 0x0b | 0x21 | 0x23 | 0x29 | 0x2b | 0x31 | 0x33 | 0x39 | 0x3b
                | 0x81 | 0x83 | 0x85 | 0x89 | 0x8b | 0xc7, modrm, ..] => *modrm >= 0xc0,
                [0x05 | 0x0d | 0x25 | 0x2d | 0x35 | 0x3d | 0x40..=0x4f | 0xb8..=0xbf, ..] => true,
                _ => false,
            };
            if !candidate {
                return 0;
            }
        }

        let Some(stamp) = cpu.code_stamp(mapped, address) else {
            return 0;
        };
        let slot = &mut self.slots[index];
        if slot.key != address || slot.stamp != Some(stamp) {
            *slot = Slot {
                key: address,
                stamp: Some(stamp),
                ..Slot::default()
            };
        }
        if slot.visits < HOT {
            slot.visits += 1;
            if slot.visits == HOT {
                slot.compiled = mapped
                    .stamped_code(stamp, address, bytes_left)
                    .and_then(|bytes| {
                        KeyedWords::recognize(bytes, address)
                            .map(Translation::KeyedWords)
                            .or_else(|| Compiled::compile(bytes, address).map(Translation::Native))
                            .or_else(|| HeapMoves::recognize(bytes, address).map(Translation::HeapMove))
                    });
            }
        }
        let advanced = match &slot.compiled {
            Some(Translation::Native(block)) => block.run(cpu, budget),
            Some(Translation::HeapMove(block)) => block.run(cpu, budget),
            Some(Translation::KeyedWords(block)) => {
                let count = block.execute(cpu, budget).unwrap_or(0);
                self.keyed += count;
                count
            }
            None => 0,
        };
        if advanced != 0 {
            self.instructions += advanced;
            self.entries += 1;
        }
        advanced
    }
}

#[derive(Clone, Copy)]
#[cfg(test)]
enum Backend {
    Decoded,
    Native,
}

#[cfg(test)]
struct Experiment {
    block: Block,
    native: NativeBlock,
}

#[cfg(test)]
impl Experiment {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        let block = Block::decode(bytes)?;
        let native = NativeBlock::compile(&block)?;
        Ok(Self { block, native })
    }

    // Models a guarded side entry from the standalone interpreter. Thread
    // scheduling, provider traps and the interactive loop belong to a future
    // integration. A rejected guard leaves the interpreter state untouched.
    fn try_step(
        &self,
        cpu: &mut Cpu,
        image: &MappedImage,
        budget: usize,
        backend: Backend,
    ) -> bool {
        let start = cpu.state.eip;
        let Some(end) = start.checked_add(self.block.guest_bytes.len() as u32) else {
            return false;
        };
        let Some(executed) = cpu
            .instructions_executed
            .checked_add(self.block.instructions.len())
        else {
            return false;
        };
        let code = cpu.cs.descriptor;
        if budget < self.block.instructions.len()
            || cpu.cr0 & (1 << 31) != 0
            || cpu.state.eflags & ((1 << 8) | (1 << 16) | (1 << 17)) != 0
            || !cpu.cs.valid
            || !code.present()
            || !code.executable()
            || !code.default_32_bit()
            || code.base != 0
            || end - 1 > code.effective_limit
            || cpu.debug_registers[7] & 0xff != 0
            || cpu.halted
            || cpu.interrupt_shadow != 0
            || cpu.pending_external_interrupt.is_some()
            || cpu.pending_task_debug_trap
            || cpu.pending_guest_fault.is_some()
            || cpu.instruction_start.is_some()
            || !cpu.pending_callbacks.is_empty()
        {
            return false;
        }
        for (address, &expected) in (start..end).zip(&self.block.guest_bytes) {
            if !cpu
                .read_backing(image, address, 1, true)
                .is_ok_and(|bytes| bytes[0] == expected)
            {
                return false;
            }
        }
        let mut frame = Frame {
            registers: std::array::from_fn(|index| cpu.read_reg32(index as u8)),
            flags: u64::from(cpu.state.eflags),
        };
        match backend {
            Backend::Decoded => self.block.run_decoded(&mut frame),
            Backend::Native => self.native.run(&mut frame),
        }
        for (index, value) in frame.registers.into_iter().enumerate() {
            cpu.write_reg32(index as u8, value);
        }
        cpu.state.eflags = frame.flags as u32;
        cpu.state.eip = end;
        cpu.instructions_executed = executed;
        cpu.last_completed_instruction_eip = Some(start + self.block.last_offset);
        cpu.active_segment_override = None;
        true
    }
}

#[cfg(test)]
use super::tests::image;

#[cfg(test)]
use std::hint::black_box;
#[cfg(test)]
use std::time::Instant;

// Common operand forms: register shuffles, signed imm8s, accumulator
// immediates, register ALU operations and carry/overflow-producing compares.
#[cfg(test)]
const MOVES: &[u8] = &[
    0x89, 0xc3, 0x89, 0xce, 0x89, 0xd7, 0x89, 0xeb, 0x89, 0xfc, 0x89, 0xf9, 0xb8, 9, 0, 0, 0, 0xbf,
    6, 0, 0, 0, 0x8b, 0xea, 0x89, 0xd8,
];
#[cfg(test)]
const INTEGER: &[u8] = &[
    0x03, 0xc3, 0x2b, 0xca, 0x31, 0xd6, 0x83, 0xeb, 0xff, 0x83, 0xc4, 4, 0x83, 0xe5, 0x0f, 0x0b,
    0xfe, 0x25, 0xff, 0xff, 0x00, 0x80, 0x05, 0x01, 0, 0, 0x80, 0x3b, 0xc1,
];
#[cfg(test)]
const FLAGS: &[&[u8]] = &[
    &[0x83, 0xc0, 1],
    &[0x83, 0xe8, 1],
    &[0x83, 0xf8, 0xff],
    &[0x33, 0xc0],
    &[0x83, 0xe0, 0xff],
    &[0x83, 0xc8, 1],
];

#[cfg(test)]
fn seed(cpu: &mut Cpu, seed: u32) {
    let mut value = seed;
    for index in 0..8 {
        cpu.write_reg32(index, value);
        value = value.wrapping_mul(1664525).wrapping_add(1013904223);
    }
    // Include non-ALU flag bits to catch accidental propagation of host flags.
    cpu.state.eflags = 0x602 | (value & ALU_FLAGS_MASK);
}

#[cfg(test)]
fn interpret(cpu: &mut Cpu, mapped: &mut MappedImage, count: usize) {
    for _ in 0..count {
        assert_eq!(cpu.step(mapped).unwrap(), None);
    }
}

#[test]
fn native_block_differential_integer_and_flags() {
    for bytes in [MOVES, INTEGER].into_iter().chain(FLAGS.iter().copied()) {
        let experiment = Experiment::new(bytes).unwrap();
        let count = experiment.block.instructions.len();
        let mut mapped = image(bytes);
        let mut expected = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        let mut observed = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        for value in [0, 1, 0x0f, 0x10, 0x7fff_ffff, 0x8000_0000, u32::MAX]
            .into_iter()
            .chain(0..256)
        {
            seed(&mut expected, value);
            expected.state.eip = mapped.entrypoint_va;
            interpret(&mut expected, &mut mapped, count);
            for backend in [Backend::Decoded, Backend::Native] {
                seed(&mut observed, value);
                observed.state.eip = mapped.entrypoint_va;
                observed.instructions_executed = expected.instructions_executed - count;
                assert!(experiment.try_step(&mut observed, &mapped, count, backend));
                assert_eq!(observed.state, expected.state);
                assert_eq!(
                    observed.instructions_executed,
                    expected.instructions_executed
                );
                assert_eq!(
                    observed.last_completed_instruction_eip,
                    expected.last_completed_instruction_eip
                );
            }
        }
    }
}

#[test]
fn native_block_refuses_unsafe_operands_and_live_state() {
    for bytes in [
        &[][..],
        &[0x83, 0xc0],
        &[0x01, 0x00],
        &[0x8b, 0x03],
        &[0x66, 0x01, 0xc0],
        &[0xf0, 0x01, 0xc0],
        &[0xe8, 0, 0, 0, 0],
        &[0xd9, 0xe8],
        &[0x83, 0xd0, 0],
        &[0x75, 0],
        &[0xcf],
    ] {
        assert!(Block::decode(bytes).is_err(), "{bytes:02x?}");
    }
    assert!(Block::decode(&[0x01, 0xc0].repeat(MAX_INSTRUCTIONS + 1)).is_err());

    let experiment = Experiment::new(FLAGS[0]).unwrap();
    let mut mapped = image(FLAGS[0]);
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let original = cpu.state;
    let entry = (cpu.state.eip - mapped.preferred_base) as usize;

    assert!(!experiment.try_step(&mut cpu, &mapped, 0, Backend::Native));
    mapped.bytes[entry + 2] = 4;
    assert!(!experiment.try_step(&mut cpu, &mapped, 1, Backend::Native));
    assert_eq!(cpu.state, original);
    interpret(&mut cpu, &mut mapped, 1);
    assert_eq!(cpu.state.eax, 4);

    cpu.state = original;
    mapped.bytes[entry + 2] = 1;
    mapped.sections[0].executable = false;
    assert!(!experiment.try_step(&mut cpu, &mapped, 1, Backend::Native));
    mapped.sections[0].executable = true;
    let old_limit = cpu.cs.descriptor.effective_limit;
    cpu.cs.descriptor.effective_limit = original.eip + 1;
    assert!(!experiment.try_step(&mut cpu, &mapped, 1, Backend::Native));
    cpu.cs.descriptor.effective_limit = old_limit;
    cpu.cr0 |= 1 << 31;
    assert!(!experiment.try_step(&mut cpu, &mapped, 1, Backend::Native));
    cpu.cr0 &= !(1 << 31);
    cpu.interrupt_shadow = 1;
    assert!(!experiment.try_step(&mut cpu, &mapped, 1, Backend::Native));
    cpu.interrupt_shadow = 0;
    cpu.debug_registers[7] |= 1;
    assert!(!experiment.try_step(&mut cpu, &mapped, 1, Backend::Native));
    assert_eq!(cpu.state, original);
    assert_eq!(cpu.instructions_executed, 1);
}

// Memory access and conditional flow remain interpreter-owned. The
// writable fixture is in the existing private guest stack mapping.
#[cfg(test)]
const CELL: u32 = 0x7fff_e000;
#[cfg(test)]
fn mixed() -> Vec<u8> {
    let mut bytes = vec![0xa1];
    bytes.extend(CELL.to_le_bytes()); // mov eax, [CELL]
    bytes.extend(INTEGER);
    bytes.push(0xa3); // mov [CELL], eax
    bytes.extend(CELL.to_le_bytes());
    bytes.extend([0x75, 0x02, 0x40, 0x90]); // jne over inc eax; nop
    bytes
}

#[test]
fn native_block_interpreter_memory_and_branch_boundary() {
    let experiment = Experiment::new(INTEGER).unwrap();
    let count = experiment.block.instructions.len();
    let mut mapped = image(&mixed());
    let mut expected = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut observed = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    for take_branch in [false, true] {
        for cpu in [&mut expected, &mut observed] {
            cpu.state.eip = mapped.entrypoint_va;
            cpu.memory.write_u32(CELL, 17).unwrap();
            seed(cpu, 7);
            cpu.state.ecx = if take_branch { 7 } else { 0x8000_0019 };
            cpu.state.edx = 0;
            cpu.state.ebx = 7;
        }
        interpret(&mut expected, &mut mapped, count + 3);
        interpret(&mut observed, &mut mapped, 1);
        assert!(experiment.try_step(&mut observed, &mapped, count, Backend::Native));
        interpret(&mut observed, &mut mapped, 2);
        assert_eq!(observed.state, expected.state);
        assert_eq!(
            observed.memory.read_u32(CELL).unwrap(),
            expected.memory.read_u32(CELL).unwrap()
        );
        assert_eq!(
            observed.instructions_executed,
            expected.instructions_executed
        );
        let skip = if take_branch { 2 } else { 0 };
        assert_eq!(
            observed.state.eip,
            mapped.entrypoint_va + 12 + INTEGER.len() as u32 + skip
        );
    }
}

#[test]
fn native_cache_tracks_guest_writes_and_scheduler_budget() {
    let bytes = [0x83, 0xc0, 1, 0x43, 0x72, 0x02, 0x90, 0x90]; // ADD, INC, JB
    let mut mapped = image(&bytes);
    mapped.sections[0].writable = true;
    let start = mapped.entrypoint_va;
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut expected = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut cache = Cache::new(true);
    cache.activate();

    for (value, changed) in [(u32::MAX, false), (0, false), (u32::MAX, true)] {
        if changed {
            mapped.write_va(start + 2, &[0]).unwrap();
        }
        expected.state.eip = start;
        expected.state.eax = value;
        expected.state.ebx = 0x7fff_ffff;
        interpret(&mut expected, &mut mapped, 3);

        cpu.state.eip = start;
        cpu.state.eax = value;
        cpu.state.ebx = 0x7fff_ffff;
        let before = cpu.state;
        for _ in 0..HOT {
            assert_eq!(cache.step(&mut cpu, &mut mapped, 2), 0);
        }
        assert_eq!(cpu.state, before);
        assert_eq!(cache.step(&mut cpu, &mut mapped, 3), 3);
        assert_eq!(cpu.state, expected.state);
        assert_eq!(
            cpu.last_completed_instruction_eip,
            expected.last_completed_instruction_eip
        );
        assert_eq!(cpu.instructions_executed, expected.instructions_executed);
    }
    assert_eq!(cache.instructions, 9);

    // Newly mapped guest RAM overrides the PE bytes at the same address.
    cpu.memory.map_stack_region(start, 4096).unwrap();
    cpu.memory.write_slice(start, &[0xb8, 7, 0, 0, 0]).unwrap();
    cpu.state.eip = start;
    assert_eq!(cache.step(&mut cpu, &mut mapped, 3), 0);
    interpret(&mut cpu, &mut mapped, 1);
    assert_eq!(cpu.state.eax, 7);
}

#[test]
fn heap_move_stack_and_cross_page_fallback() {
    let code = [0x89, 0x45, 0xfc, 0x8b, 0x55, 0xfc];
    let mut mapped = image(&code);
    let start = mapped.entrypoint_va;
    let block = HeapMoves::recognize(&code, start).unwrap();
    let mut reference = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut native = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    for cpu in [&mut reference, &mut native] {
        cpu.state.ebp = 0x7fff_e010;
        cpu.state.eax = 0xdeadbeef;
    }
    assert_eq!(block.run(&mut native, 2), 2);
    interpret(&mut reference, &mut mapped, 2);
    assert_eq!(native.state, reference.state);
    assert_eq!(native.memory.stack, reference.memory.stack);
    native.state.eip = start;
    native.state.ebp = 0x7fff_e002;
    let before = native.state;
    assert_eq!(block.run(&mut native, 2), 0);
    assert_eq!(native.state, before);
}

#[test]
fn heap_move_batch_preserves_partial_exit() {
    // MOV EAX,[EBX]; MOV EDX,[EAX] -- second address depends on first.
    let code = [0x8b, 0x03, 0x8b, 0x10];
    let mapped = image(&code);
    let start = mapped.entrypoint_va;
    let block = HeapMoves::recognize(&code, start).unwrap();
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    cpu.memory.allocate(128).unwrap();
    cpu.state.ebx = cpu.memory.heap_base;
    cpu.memory.write_u32(cpu.state.ebx, 0x5000_0000).unwrap();
    assert_eq!(block.run(&mut cpu, 2), 1);
    assert_eq!(cpu.state.eax, 0x5000_0000);
    assert_eq!(cpu.state.eip, start + 2);
    cpu.state.eip = start;
    cpu.memory.write_u32(cpu.state.ebx, cpu.state.ebx + 4).unwrap();
    cpu.memory.write_u32(cpu.state.ebx + 4, 123).unwrap();
    assert_eq!(block.run(&mut cpu, 1), 1);
    assert_eq!(cpu.state.eip, start + 2);
    cpu.state.eip = start;
    assert_eq!(block.run(&mut cpu, 2), 2);
    assert_eq!(cpu.state.edx, 123);
    assert_eq!(cpu.state.eip, start + 4);
}

#[test]
fn heap_move_matches_interpreter_and_rejects_unbacked_address() {
    let code = [0x89, 0x44, 0x8b, 0x04, 0x8b, 0x54, 0x8b, 0x04];
    let mut mapped = image(&code);
    let start = mapped.entrypoint_va;
    let store = HeapMove::recognize(&code, start).unwrap();
    let load = HeapMove::recognize(&code[4..], start + 4).unwrap();
    let mut reference = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut native = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    for cpu in [&mut reference, &mut native] {
        cpu.memory.allocate(128).unwrap();
        cpu.state.ebx = cpu.memory.heap_base;
        cpu.state.ecx = 3;
        cpu.state.eax = 0x1234abcd;
    }
    assert_eq!(store.run(&mut native, 1), 1);
    assert_eq!(load.run(&mut native, 1), 1);
    interpret(&mut reference, &mut mapped, 2);
    assert_eq!(native.state, reference.state);
    assert_eq!(native.memory.heap, reference.memory.heap);
    native.state.ebx = 0x5000_0000;
    native.state.eip = start;
    let before = native.state;
    assert_eq!(store.run(&mut native, 1), 0);
    assert_eq!(native.state, before);
}

#[test]
fn native_cache_chain_respects_budget_and_live_code() {
    let mut mapped = image(&[0x40, 0x43, 0x75, 0xfc]);
    mapped.sections[0].writable = true;
    let start = mapped.entrypoint_va;
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    cpu.state.eax = 0;
    cpu.state.ebx = 0;
    let mut cache = Cache::new(true);
    cache.activate();
    for _ in 1..HOT {
        assert_eq!(cache.step(&mut cpu, &mut mapped, 3), 0);
    }
    assert_eq!(cache.step_chain(&mut cpu, &mut mapped, 10), 9);
    assert_eq!(cpu.state.eip, start);
    assert_eq!(cpu.state.eax, 3);
    assert_eq!(cpu.state.ebx, 3);
    mapped.write_va(start, &[0x48]).unwrap();
    assert_eq!(cache.step_chain(&mut cpu, &mut mapped, 10), 0);
    assert_eq!(cpu.state.eax, 3);
}

#[test]
fn native_cache_rejected_candidate_retries_after_code_write() {
    // A register MOV followed by NOP is too short for native compilation.
    let mut mapped = image(&[0xb8, 1, 0, 0, 0, 0x90, 0x90, 0x90]);
    mapped.sections[0].writable = true;
    let start = mapped.entrypoint_va;
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut cache = Cache::new(true);
    cache.activate();
    for _ in 0..HOT + 1 {
        assert_eq!(cache.step(&mut cpu, &mut mapped, 2), 0);
    }
    assert_eq!(cpu.state.eip, start);
    // Replace the first NOP with INC EBX, making a two-operation block.
    mapped.write_va(start + 5, &[0x43]).unwrap();
    for _ in 1..HOT {
        assert_eq!(cache.step(&mut cpu, &mut mapped, 2), 0);
    }
    assert_eq!(cache.step(&mut cpu, &mut mapped, 2), 2);
    assert_eq!(cpu.state.eax, 1);
    assert_eq!(cpu.state.eip, start + 6);
}

#[test]
fn keyed_word_translation_matches_copy_overlap_and_partial_exits() {
    // Synthetic framed loop with its key at [EBP-4].
    let code = [
        0x66, 0x8b, 0x11, 0x66, 0x3b, 0x55, 0xfc, 0x74, 0x04, 0x66, 0x89, 0x14, 0x31, 0x83, 0xc1,
        2, 0x4f, 0x75, 0xed,
    ];
    let mut mapped = image(&code);
    let start = mapped.entrypoint_va;
    let block = KeyedWords::recognize(&code, start).unwrap();
    let mut reference = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    let mut native = Cpu::new(&mapped, 0x7fff_f000).unwrap();
    for delta in [1, 2, 48] {
        for cpu in [&mut reference, &mut native] {
            if cpu.memory.heap.is_empty() {
                cpu.memory.allocate(128).unwrap();
            }
            let heap = cpu.memory.heap_base;
            let data: Vec<_> = (0u8..64).map(|x| x % 7).collect();
            cpu.memory.write_slice(heap, &data).unwrap();
            cpu.memory.write_u16(0x7fff_e000, 0x0100).unwrap();
            cpu.state.ebp = 0x7fff_e004;
            cpu.state.ecx = heap;
            cpu.state.esi = delta;
            cpu.state.edi = 12;
            cpu.state.edx = 0xbeef_0000;
            cpu.state.eip = start;
        }
        let before = native.state;
        assert!(block.execute(&mut native, 6).is_none());
        assert_eq!(native.state, before);
        for budget in [21, 500] {
            let count = block.execute(&mut native, budget).unwrap();
            interpret(&mut reference, &mut mapped, count);
            assert_eq!(native.state, reference.state);
            assert_eq!(native.memory.heap, reference.memory.heap);
            assert_eq!(
                native.instructions_executed,
                reference.instructions_executed
            );
            assert_eq!(
                native.last_completed_instruction_eip,
                reference.last_completed_instruction_eip
            );
        }
        assert_eq!(native.state.eip, start + code.len() as u32);
    }
}

#[cfg(test)]
fn median_ns(iterations: u32, mut run: impl FnMut()) -> f64 {
    for _ in 0..256 {
        run();
    }
    let mut samples = [0.0; 5];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..iterations {
            run();
        }
        *sample = start.elapsed().as_secs_f64() * 1e9 / f64::from(iterations);
    }
    samples.sort_by(f64::total_cmp);
    samples[2]
}

#[test]
#[ignore = "run explicitly in release mode for timing"]
fn native_block_benchmark() {
    const RUNS: u32 = 60_000;
    for (name, bytes, memory) in [
        ("moves", MOVES, false),
        ("integer", INTEGER, false),
        ("memory_and_branch", INTEGER, true),
    ] {
        let experiment = Experiment::new(bytes).unwrap();
        let count = experiment.block.instructions.len();
        let guest = if memory { mixed() } else { bytes.to_vec() };
        let benchmark = |backend: Option<Backend>| {
            let mut mapped = image(&guest);
            let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
            seed(&mut cpu, 7);
            cpu.memory.write_u32(CELL, 17).unwrap();
            median_ns(RUNS, || {
                cpu.state.eip = mapped.entrypoint_va;
                if memory {
                    interpret(&mut cpu, &mut mapped, 1);
                }
                if let Some(backend) = backend {
                    assert!(black_box(&experiment).try_step(&mut cpu, &mapped, count, backend));
                } else {
                    interpret(&mut cpu, &mut mapped, count);
                }
                if memory {
                    interpret(&mut cpu, &mut mapped, 2);
                }
                black_box(cpu.state.eax);
            })
        };
        let interpreter = benchmark(None);
        let decoded = benchmark(Some(Backend::Decoded));
        let native = benchmark(Some(Backend::Native));
        let mut frame = Frame {
            registers: [7; 8],
            flags: 0x202,
        };
        let decoded_core = median_ns(RUNS, || {
            black_box(&experiment.block).run_decoded(black_box(&mut frame));
        });
        let native_core = median_ns(RUNS, || {
            black_box(&experiment.native).run(black_box(&mut frame));
        });
        let compile = median_ns(100, || {
            black_box(Experiment::new(black_box(bytes)).unwrap());
        });
        println!("BLOCK_BENCH {name} guest_ops={} interpreter_ns={interpreter:.1} decoded_guarded_ns={decoded:.1} native_guarded_ns={native:.1} decoded_core_ns={decoded_core:.1} native_core_ns={native_core:.1} compile_and_drop_us={:.2}",
        count + if memory { 3 } else { 0 }, compile / 1000.0);
    }
}
