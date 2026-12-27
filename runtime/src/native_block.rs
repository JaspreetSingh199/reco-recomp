//! Opt-in Linux x86-64 experiment. The game dispatch loop never calls this.
use super::{Cpu, ALU_FLAGS_MASK, FLAG_AF};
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
}

impl Operation {
    fn alu(self) -> Option<u8> {
        match self {
            Self::Move => None,
            Self::Add => Some(0),
            Self::Or => Some(1),
            Self::And => Some(4),
            Self::Sub => Some(5),
            Self::Xor => Some(6),
            Self::Cmp => Some(7),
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
                    | 0x81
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
                _ => return Err("unsupported operation"),
            };
            if decoded.op_count() != 2 || decoded.op0_kind() != OpKind::Register {
                return Err("unsupported destination operand");
            }
            let destination = register_index(decoded.op0_register())?;
            let source = match decoded.op1_kind() {
                OpKind::Register => Source::Register(register_index(decoded.op1_register())?),
                OpKind::Immediate32 => Source::Immediate(decoded.immediate32()),
                OpKind::Immediate8to32 => Source::Immediate(decoded.immediate8to32() as u32),
                _ => return Err("unsupported source operand"),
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

    fn run_decoded(&self, frame: &mut Frame) {
        for instruction in &self.instructions {
            let lhs = frame.registers[instruction.destination];
            let rhs = match instruction.source {
                Source::Register(index) => frame.registers[index],
                Source::Immediate(value) => value,
            };
            let result = if let Some(op) = instruction.operation.alu() {
                let (result, flags) = Cpu::compute_alu(op, lhs, rhs, 32, false);
                frame.flags = (frame.flags & !u64::from(ALU_FLAGS_MASK)) | u64::from(flags);
                result
            } else {
                rhs
            };
            if !matches!(instruction.operation, Operation::Cmp) {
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
        let mut flags_mask = 0;
        for instruction in &block.instructions {
            let destination = HOST[instruction.destination];
            let (register_code, immediate_code) = instruction.operation.codes();
            let encoded = match instruction.source {
                Source::Register(index) => {
                    Instruction::with2(register_code, destination, HOST[index])?
                }
                Source::Immediate(value) => Instruction::with2(immediate_code, destination, value)?,
            };
            emit(encoded)?;
            match instruction.operation {
                Operation::Move => {}
                // AF is undefined on logical operations. The reference
                // interpreter deterministically clears it.
                Operation::And | Operation::Or | Operation::Xor => {
                    flags_mask = ALU_FLAGS_MASK & !FLAG_AF
                }
                _ => flags_mask = ALU_FLAGS_MASK,
            }
        }
        if flags_mask != 0 {
            emit(Instruction::with(Code::Pushfq))?;
            let flags = MemoryOperand::with_base_displ(
                Register::RDI,
                std::mem::offset_of!(Frame, flags) as i64,
            );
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

#[derive(Clone, Copy)]
enum Backend {
    Decoded,
    Native,
}

struct Experiment {
    block: Block,
    native: NativeBlock,
}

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

use super::tests::image;
use std::hint::black_box;
use std::time::Instant;

// Common operand forms: register shuffles, signed imm8s, accumulator
// immediates, register ALU operations and carry/overflow-producing compares.
const MOVES: &[u8] = &[
    0x89, 0xc3, 0x89, 0xce, 0x89, 0xd7, 0x89, 0xeb, 0x89, 0xfc, 0x89, 0xf9, 0xb8, 9, 0, 0, 0, 0xbf,
    6, 0, 0, 0, 0x8b, 0xea, 0x89, 0xd8,
];
const INTEGER: &[u8] = &[
    0x03, 0xc3, 0x2b, 0xca, 0x31, 0xd6, 0x83, 0xeb, 0xff, 0x83, 0xc4, 4, 0x83, 0xe5, 0x0f, 0x0b,
    0xfe, 0x25, 0xff, 0xff, 0x00, 0x80, 0x05, 0x01, 0, 0, 0x80, 0x3b, 0xc1,
];
const FLAGS: &[&[u8]] = &[
    &[0x83, 0xc0, 1],
    &[0x83, 0xe8, 1],
    &[0x83, 0xf8, 0xff],
    &[0x33, 0xc0],
    &[0x83, 0xe0, 0xff],
    &[0x83, 0xc8, 1],
];

fn seed(cpu: &mut Cpu, seed: u32) {
    let mut value = seed;
    for index in 0..8 {
        cpu.write_reg32(index, value);
        value = value.wrapping_mul(1664525).wrapping_add(1013904223);
    }
    // Include non-ALU flag bits to catch accidental propagation of host flags.
    cpu.state.eflags = 0x602 | (value & ALU_FLAGS_MASK);
}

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
const CELL: u32 = 0x7fff_e000;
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
