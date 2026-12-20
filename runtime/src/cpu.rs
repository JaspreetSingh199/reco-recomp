//! Deliberately small x86 bootstrap interpreter used to establish the guest
//! execution boundary. Unsupported instructions stop cleanly; this is not a
//! general-purpose 80386 emulator yet.

use super::{dispatch::{CrtState, DispatchError, GuestCallFrame, GuestCallRegistry, ImportIdentity, InternalProvider, ProviderReturn, CRT_FMODE_GUEST_ADDRESS, CRT_COMMODE_GUEST_ADDRESS, CRT_ADJUST_FDIV_GUEST_ADDRESS}, image::MappedImage, Pe};
use std::collections::BTreeMap;
use std::{fs, path::Path};

const STACK_SIZE: usize = 0x1_0000;
const TEB_BASE: u32 = 0x7ffd_e000;
const TEB_SIZE: usize = 0x1000;
const CRT_DATA_SIZE: usize = 0x1000;
const CRT_DATA_BASE: u32 = CRT_FMODE_GUEST_ADDRESS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    StepLimit,
    UnsupportedOpcode { address: u32, opcode: u8 },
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
    teb_base: u32,
    teb: Vec<u8>,
    crt_base: u32,
    crt: Vec<u8>,
}

impl GuestMemory {
    fn new(stack_top: u32) -> Result<Self, String> {
        let stack_size = u32::try_from(STACK_SIZE).map_err(|_| "stack size overflow")?;
        let stack_base = stack_top
            .checked_sub(stack_size)
            .ok_or("guest stack base underflow")?;
        let mut teb = vec![0; TEB_SIZE];
        teb[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        Ok(Self {
            stack_base,
            stack: vec![0; STACK_SIZE],
            teb_base: TEB_BASE,
            teb,
            crt_base: CRT_DATA_BASE,
            crt: vec![0; CRT_DATA_SIZE],
        })
    }

    fn region_offset(address: u32, base: u32, length: usize, access_size: usize) -> Option<usize> {
        let offset = usize::try_from(address.checked_sub(base)?).ok()?;
        let end = offset.checked_add(access_size)?;
        (end <= length).then_some(offset)
    }

    fn read_u32(&self, address: u32) -> Result<u32, String> {
        let bytes = if let Some(offset) =
            Self::region_offset(address, self.stack_base, self.stack.len(), 4)
        {
            &self.stack[offset..offset + 4]
        } else if let Some(offset) =
            Self::region_offset(address, self.teb_base, self.teb.len(), 4)
        {
            &self.teb[offset..offset + 4]
        } else if let Some(offset) =
            Self::region_offset(address, self.crt_base, self.crt.len(), 4)
        {
            &self.crt[offset..offset + 4]
        } else {
            return Err(format!("unmapped guest read at {address:#010x}"));
        };
        Ok(u32::from_le_bytes(bytes.try_into().expect("four-byte guest read")))
    }

    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
        if let Some(offset) = Self::region_offset(address, self.stack_base, self.stack.len(), 4) {
            self.stack[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            return Ok(());
        }
        if let Some(offset) = Self::region_offset(address, self.teb_base, self.teb.len(), 4) {
            self.teb[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            return Ok(());
        }
        if let Some(offset) = Self::region_offset(address, self.crt_base, self.crt.len(), 4) {
            self.crt[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            return Ok(());
        }
        Err(format!("guest write is not permitted at {address:#010x}"))
    }
}

#[derive(Debug)]
pub struct Cpu {
    pub state: CpuState,
    memory: GuestMemory,
    stack_words: Vec<u32>,
    pub instructions_executed: usize,
}

impl Cpu {
    pub fn new(mapped: &MappedImage, stack_top: u32) -> Result<Self, String> {
        mapped.read_executable_va(mapped.entrypoint_va, 1)?;
        Ok(Self {
            state: CpuState::at_entrypoint(mapped, stack_top),
            memory: GuestMemory::new(stack_top)?,
            stack_words: Vec::new(),
            instructions_executed: 0,
        })
    }

    fn fetch_u8(&self, mapped: &MappedImage, address: u32) -> Result<u8, String> {
        Ok(mapped.read_executable_va(address, 1)?[0])
    }

    fn fetch_u32(&self, mapped: &MappedImage, address: u32) -> Result<u32, String> {
        let bytes = mapped.read_executable_va(address, 4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("four-byte instruction read"),
        ))
    }

    fn push(&mut self, value: u32) -> Result<(), String> {
        let address = self
            .state
            .esp
            .checked_sub(4)
            .ok_or("guest stack underflow")?;
        self.memory.write_u32(address, value)?;
        self.state.esp = address;
        self.stack_words.push(value);
        Ok(())
    }

    fn adjust_esp(&mut self, displacement: i32) -> Result<(), String> {
        let next = if displacement >= 0 {
            self.state.esp.checked_add(displacement as u32)
        } else {
            self.state.esp.checked_sub(displacement.unsigned_abs())
        }
        .ok_or("guest ESP adjustment overflow")?;
        let stack_end = self.memory.stack_base + self.memory.stack.len() as u32;
        if next < self.memory.stack_base || next > stack_end {
            return Err(format!("guest ESP adjustment leaves stack region: {next:#010x}"));
        }
        self.state.esp = next;
        Ok(())
    }

    fn register_value(&self, index: u8) -> Result<u32, String> {
        match index {
            0 => Ok(self.state.eax),
            1 => Ok(self.state.ecx),
            2 => Ok(self.state.edx),
            3 => Ok(self.state.ebx),
            4 => Ok(self.state.esp),
            5 => Ok(self.state.ebp),
            6 => Ok(self.state.esi),
            7 => Ok(self.state.edi),
            _ => Err(format!("invalid x86 register index {index}")),
        }
    }

    /// Executes one instruction from the explicitly supported bootstrap subset.
    pub fn step(&mut self, mapped: &mut MappedImage) -> Result<Option<StopReason>, String> {
        self.step_inner(mapped, None)
    }

    fn step_inner(
        &mut self,
        mapped: &mut MappedImage,
        dispatch: Option<(&GuestCallRegistry, &BTreeMap<u32, ImportIdentity>, &mut CrtState)>,
    ) -> Result<Option<StopReason>, String> {
        let start = self.state.eip;
        let opcode = self.fetch_u8(mapped, start)?;
        let next = start.checked_add(1).ok_or("EIP overflow")?;
        match opcode {
            0x50..=0x57 => {
                // PUSH r32. Capture the source before changing ESP (notably PUSH ESP).
                let value = self.register_value(opcode - 0x50)?;
                self.push(value)?;
                self.state.eip = next;
            }
            0x8b => {
                let modrm = self.fetch_u8(mapped, next)?;
                match modrm {
                    0xec => {
                        // MOV EBP, ESP.
                        self.state.ebp = self.state.esp;
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x0d | 0x15 => {
                        // MOV ECX/EDX, DWORD PTR [absolute].
                        let address = self.fetch_u32(mapped, next.checked_add(1).ok_or("EIP overflow")?)?;
                        let value = mapped.read_u32_va(address)?;
                        if modrm == 0x0d { self.state.ecx = value; } else { self.state.edx = value; }
                        self.state.eip = next.checked_add(5).ok_or("EIP overflow")?;
                    }
                    0x08 => {
                        // MOV ECX, DWORD PTR [EAX]. EAX is a guest pointer.
                        self.state.ecx = self.memory.read_u32(self.state.eax)?;
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    _ => return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode })),
                }
            }
            0x6a => {
                let immediate = self.fetch_u8(mapped, next)? as i8 as i32 as u32;
                self.push(immediate)?;
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x68 => {
                let immediate = self.fetch_u32(mapped, next)?;
                self.push(immediate)?;
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0xc7 => {
                // MOV r/m32, imm32. Support the observed stack-local form and
                // the exact absolute-memory form used by the next retail startup instruction.
                let modrm = self.fetch_u8(mapped, next)?;
                match modrm {
                    0x45 => {
                        // C7 45 disp8 imm32: MOV DWORD PTR [EBP+disp8], imm32.
                        let displacement_byte = self.fetch_u8(
                            mapped,
                            next.checked_add(1).ok_or("EIP overflow")?,
                        )?;
                        let displacement = displacement_byte as i8 as i32;
                        let effective = if displacement >= 0 {
                            self.state.ebp.checked_add(displacement as u32)
                        } else {
                            self.state.ebp.checked_sub(displacement.unsigned_abs())
                        }
                        .ok_or("EBP-relative address overflow")?;
                        let immediate = self.fetch_u32(
                            mapped,
                            next.checked_add(2).ok_or("EIP overflow")?,
                        )?;
                        self.memory.write_u32(effective, immediate)?;
                        self.state.eip = next.checked_add(6).ok_or("EIP overflow")?;
                    }
                    0x05 => {
                        // C7 05 disp32 imm32: MOV DWORD PTR [absolute], imm32.
                        // Guest writes go through mapped PE section permissions.
                        let address = self.fetch_u32(
                            mapped,
                            next.checked_add(1).ok_or("EIP overflow")?,
                        )?;
                        let immediate = self.fetch_u32(
                            mapped,
                            next.checked_add(5).ok_or("EIP overflow")?,
                        )?;
                        mapped.write_u32_va(address, immediate)?;
                        self.state.eip = next.checked_add(9).ok_or("EIP overflow")?;
                    }
                    _ => return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode })),
                }
            }
            0x89 => {
                // MOV r/m32, r32. Support observed EBP-local and CRT pointer stores.
                let modrm = self.fetch_u8(mapped, next)?;
                match modrm {
                    0x65 => {
                        let displacement_byte = self.fetch_u8(mapped, next.checked_add(1).ok_or("EIP overflow")?)?;
                        let displacement = displacement_byte as i8 as i32;
                        let effective = if displacement >= 0 {
                            self.state.ebp.checked_add(displacement as u32)
                        } else {
                            self.state.ebp.checked_sub(displacement.unsigned_abs())
                        }.ok_or("EBP-relative address overflow")?;
                        self.memory.write_u32(effective, self.state.esp)?;
                        self.state.eip = next.checked_add(2).ok_or("EIP overflow")?;
                    }
                    0x08 => {
                        // MOV DWORD PTR [EAX], ECX. EAX must be a mapped guest pointer.
                        self.memory.write_u32(self.state.eax, self.state.ecx)?;
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x10 => {
                        // MOV DWORD PTR [EAX], EDX. EAX must be a mapped guest pointer.
                        self.memory.write_u32(self.state.eax, self.state.edx)?;
                        self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
                    }
                    0x0d => {
                        // MOV DWORD PTR [absolute], ECX. Enforce image section write permissions.
                        let address = self.fetch_u32(mapped, next.checked_add(1).ok_or("EIP overflow")?)?;
                        mapped.write_u32_va(address, self.state.ecx)?;
                        self.state.eip = next.checked_add(5).ok_or("EIP overflow")?;
                    }
                    _ => return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode })),
                }
            }
            0x83 => {
                // ADD r/m32, imm8. The observed retail form is ADD ESP, sign-extended imm8.
                let modrm = self.fetch_u8(mapped, next)?;
                if modrm != 0xc4 {
                    return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode }));
                }
                let immediate = self.fetch_u8(mapped, next.checked_add(1).ok_or("EIP overflow")?)?
                    as i8 as i32;
                self.adjust_esp(immediate)?;
                self.state.eip = next.checked_add(2).ok_or("EIP overflow")?;
            }
            0x90 => {
                self.state.eip = next;
            }
            0xe8 => {
                // CALL rel32. Validate both control-flow destinations before
                // pushing the return address onto the guest stack.
                let displacement = self.fetch_u32(mapped, next)? as i32;
                let return_address = next.checked_add(4).ok_or("EIP overflow")?;
                let target_i64 = i64::from(return_address) + i64::from(displacement);
                let target = u32::try_from(target_i64).map_err(|_| "relative CALL target outside PE32 address space")?;
                mapped.read_executable_va(return_address, 1)?;
                mapped.read_executable_va(target, 1)?;
                self.push(return_address)?;
                self.state.eip = target;
            }
            0xc3 => {
                // RET. Validate the popped target before changing ESP.
                let return_address = self.memory.read_u32(self.state.esp)?;
                mapped.read_executable_va(return_address, 1)?;
                self.adjust_esp(4)?;
                self.state.eip = return_address;
            }
            0x85 => {
                // TEST EAX,EAX. The bootstrap branch immediately following it
                // depends on ZF; clear CF/OF and set ZF from the zero result.
                let modrm = self.fetch_u8(mapped, next)?;
                if modrm != 0xc0 {
                    return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode }));
                }
                self.state.eflags &= !((1 << 0) | (1 << 6) | (1 << 11));
                if self.state.eax == 0 {
                    self.state.eflags |= 1 << 6;
                }
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x75 => {
                // JNZ rel8. Only the observed short form is supported.
                let displacement = self.fetch_u8(mapped, next)? as i8 as i32;
                let fallthrough = next.checked_add(1).ok_or("EIP overflow")?;
                let target = if self.state.eflags & (1 << 6) == 0 {
                    let value = i64::from(fallthrough) + i64::from(displacement);
                    u32::try_from(value).map_err(|_| "JNZ target outside PE32 address space")?
                } else {
                    fallthrough
                };
                mapped.read_executable_va(target, 1)?;
                self.state.eip = target;
            }
            0xa1 => {
                // MOV EAX, DWORD PTR [absolute] (moffs32).
                let address = self.fetch_u32(mapped, next)?;
                self.state.eax = mapped.read_u32_va(address)?;
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0xff => {
                // The retail bootstrap uses both CALL [IAT] (FF 15) and a
                // CALL-to-thunk followed by JMP [IAT] (FF 25). Dispatch is
                // authorized only by exact IAT-slot/import identity metadata.
                let modrm = self.fetch_u8(mapped, next)?;
                if modrm != 0x15 && modrm != 0x25 {
                    return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode }));
                }
                let is_indirect_jump = modrm == 0x25;
                let slot_address = self.fetch_u32(mapped, next.checked_add(1).ok_or("EIP overflow")?)?;
                let Some((registry, slots, crt)) = dispatch else {
                    return Err("indirect IAT dispatch blocked: no import dispatch context".into());
                };
                let identity = slots.get(&slot_address)
                    .ok_or_else(|| format!("indirect IAT dispatch blocked: {slot_address:#010x} is not a known IAT slot"))?;
                let target = mapped.read_u32_va(slot_address)?;

                // FF 15 returns to the instruction after itself; the caller's
                // stack is unchanged. FF 25 enters a function through an import
                // thunk, so emulate the provider's RET by consuming the caller's
                // return address before resuming at that address.
                let return_address = if is_indirect_jump {
                    self.memory.read_u32(self.state.esp)?
                } else {
                    next.checked_add(5).ok_or("EIP overflow")?
                };
                mapped.read_executable_va(return_address, 1)?;

                let registration = registry.resolve_iat_target(identity, target)
                    .map_err(|e| format!("import dispatch rejected {identity:?}: {e:?}"))?;
                let argument_count = match registration.convention {
                    super::dispatch::CallingConvention::Cdecl { argument_count } => argument_count,
                };
                let argument_base = if is_indirect_jump {
                    self.state.esp.checked_add(4).ok_or("call argument base overflow")?
                } else {
                    self.state.esp
                };
                let mut arguments = Vec::with_capacity(argument_count);
                for index in 0..argument_count {
                    let offset = u32::try_from(index).ok().and_then(|i| i.checked_mul(4))
                        .ok_or("call argument offset overflow")?;
                    let address = argument_base.checked_add(offset).ok_or("call argument address overflow")?;
                    arguments.push(self.memory.read_u32(address)?);
                }
                if registration.implementation == InternalProvider::CrtSetUserMathErr {
                    let handler = *arguments.first().ok_or("missing __setusermatherr callback argument")?;
                    if handler != 0 {
                        mapped.read_executable_va(handler, 1)
                            .map_err(|error| format!("__setusermatherr callback is not executable: {error}"))?;
                    }
                }
                let frame = GuestCallFrame { return_address, arguments };
                let result = registry.invoke(identity, target, &frame, crt)
                    .map_err(|e: DispatchError| format!("provider invocation failed: {e:?}"))?;
                match result {
                    ProviderReturn::Void => {}
                    ProviderReturn::GuestPointer(address) => {
                        self.memory.read_u32(address)?;
                        self.state.eax = address;
                    }
                    ProviderReturn::U32(value) => self.state.eax = value,
                }
                // A thunk JMP has no return address of its own: the provider
                // returns directly to the address pushed by the caller's CALL.
                // Consume that return address, but leave cdecl arguments for
                // the caller's subsequent stack cleanup (ADD ESP, imm).
                if is_indirect_jump {
                    self.adjust_esp(4)?;
                }
                self.state.eip = return_address;
            }
            0x64 => {
                // FS:[disp32] forms observed at the retail entrypoint.
                let following = self.fetch_u8(mapped, next)?;
                let displacement_address = match following {
                    0xa1 => next.checked_add(1).ok_or("EIP overflow")?,
                    0x89 => {
                        let modrm_address = next.checked_add(1).ok_or("EIP overflow")?;
                        if self.fetch_u8(mapped, modrm_address)? != 0x25 {
                            return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode }));
                        }
                        modrm_address.checked_add(1).ok_or("EIP overflow")?
                    }
                    _ => return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode })),
                };
                let displacement = self.fetch_u32(mapped, displacement_address)?;
                let effective = self.state.fs_base.checked_add(displacement)
                    .ok_or("FS address overflow")?;
                match following {
                    0xa1 => {
                        // MOV EAX, FS:[disp32]
                        self.state.eax = self.memory.read_u32(effective)?;
                    }
                    0x89 => {
                        // MOV FS:[disp32], ESP (the observed SEH-chain registration write).
                        self.memory.write_u32(effective, self.state.esp)?;
                    }
                    _ => unreachable!("FS opcode was validated above"),
                }
                self.state.eip = displacement_address.checked_add(4).ok_or("EIP overflow")?;
            }
            _ => return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode })),
        }
        self.instructions_executed += 1;
        Ok(None)
    }

    pub fn run(&mut self, mapped: &mut MappedImage, max_steps: usize) -> Result<StopReason, String> {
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
        for _ in 0..max_steps {
            if let Some(reason) = self.step_inner(mapped, Some((registry, slots, crt)))? {
                return Ok(reason);
            }
        }
        Ok(StopReason::StepLimit)
    }

    pub fn read_guest_u32(&self, address: u32) -> Result<u32, String> {
        self.memory.read_u32(address)
    }
}

pub fn probe_file(path: &str, max_steps: usize) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let pe = Pe::parse(&bytes)?;
    let mut mapped = MappedImage::from_pe(&pe)?;
    let mut providers = GuestCallRegistry::new();
    super::dispatch::register_bootstrap_crt(&mut providers)?;
    let bound_slots = super::iat::bind_registered(&pe, &mut mapped, &providers)?;
    let slot_map: BTreeMap<u32, ImportIdentity> = bound_slots.iter()
        .map(|slot| (slot.slot_va, slot.identity.clone())).collect();
    let mut crt = CrtState::default();
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000)?;
    let stop = cpu.run_with_dispatch(&mut mapped, max_steps, &providers, &slot_map, &mut crt)?;
    println!("RECOIL GUEST EXECUTION PROBE");
    println!("Source: {}", Path::new(path).display());
    println!("Entry point: {:#010x}", mapped.entrypoint_va);
    println!("Instructions executed: {}", cpu.instructions_executed);
    println!("EIP: {:#010x}", cpu.state.eip);
    println!("EAX: {:#010x}", cpu.state.eax);
    println!("ESP: {:#010x}", cpu.state.esp);
    println!("EBP: {:#010x}", cpu.state.ebp);
    println!("FS base: {:#010x}", cpu.state.fs_base);
    println!("Bootstrap stack values: {}", cpu.stack_words.len());
    let callable_bound = bound_slots.iter()
        .filter(|slot| providers.registration(&slot.identity).is_some())
        .count();
    let data_bound = bound_slots.len() - callable_bound;
    println!(
        "Approved guest imports bound: {} ({} callable, {} data)",
        bound_slots.len(), callable_bound, data_bound
    );
    println!("CRT app type: {:?}", crt.app_type);
    println!("CRT user math-error handler: {:?}", crt.user_math_error_handler);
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
    match stop {
        StopReason::StepLimit => println!("Stop: instruction budget exhausted ({max_steps})."),
        StopReason::UnsupportedOpcode { address, opcode } => println!(
            "Stop: unsupported opcode {opcode:#04x} at {address:#010x}; guest state preserved."
        ),
    }
    println!("Boundary: executable-section fetch, guest stack RAM, initial TEB/FS:[0], exact IAT identity, five CRT call providers, one typed CRT data import, FF 15 CALL and FF 25 thunk-JMP dispatch; remaining imports and full SEH/API coverage are not implemented.");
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
            bytes,
            sections: vec![
                MappedSection {
                    name: ".text".into(), rva: 0x1000, mapped_size: 0x1000,
                    readable: true, writable: false, executable: true,
                },
                MappedSection {
                    name: ".idata".into(), rva: 0x2000, mapped_size: 0x1000,
                    readable: true, writable: false, executable: false,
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
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt).unwrap(),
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
            cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt).unwrap(),
            StopReason::StepLimit
        );
        assert_eq!(cpu.state.eip, 0x0040_1006);
        assert_eq!(cpu.state.esp, original_esp + 4);
        assert_eq!(cpu.state.eax, 0x0009_001f);
        assert_eq!(crt.fp_control_word, 0x0009_001f);
        assert_eq!(cpu.instructions_executed, 1);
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

        assert!(cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt).is_err());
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

        assert!(cpu.run_with_dispatch(&mut mapped, 1, &registry, &slots, &mut crt).is_err());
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
            0x8b, 0x0d, 0x00, 0x20, 0x40, 0x00, 0x89, 0x08,
            0x8b, 0x15, 0x04, 0x20, 0x40, 0x00, 0x89, 0x10,
            0xa1, 0x08, 0x20, 0x40, 0x00, 0x8b, 0x08,
            0x89, 0x0d, 0x0c, 0x20, 0x40, 0x00,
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
        assert_eq!(cpu.read_guest_u32(CRT_COMMODE_GUEST_ADDRESS).unwrap(), 0x1234);

        cpu.memory.write_u32(CRT_ADJUST_FDIV_GUEST_ADDRESS, 1).unwrap();
        assert_eq!(cpu.run(&mut mapped, 3).unwrap(), StopReason::StepLimit);
        assert_eq!(mapped.read_u32_va(0x0040_200c).unwrap(), 1);
        assert_eq!(cpu.state.eip, 0x0040_101d);
    }

    #[test]
    fn test_eax_and_jnz_short_follow_zero_flag() {
        let mut zero_image = image(&[0x85, 0xc0, 0x75, 0x02, 0x90, 0x90, 0x90]);
        let mut zero_cpu = Cpu::new(&zero_image, 0x7fff_f000).unwrap();
        zero_cpu.state.eax = 0;
        assert_eq!(zero_cpu.run(&mut zero_image, 3).unwrap(), StopReason::StepLimit);
        assert_eq!(zero_cpu.state.eip, 0x0040_1005);
        assert_ne!(zero_cpu.state.eflags & (1 << 6), 0);

        let mut nonzero_image = image(&[0x85, 0xc0, 0x75, 0x02, 0x90, 0x90, 0x90]);
        let mut nonzero_cpu = Cpu::new(&nonzero_image, 0x7fff_f000).unwrap();
        nonzero_cpu.state.eax = 1;
        assert_eq!(nonzero_cpu.run(&mut nonzero_image, 2).unwrap(), StopReason::StepLimit);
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
        let code = [
            0xc7, 0x05, 0x00, 0x20, 0x40, 0x00, 0x78, 0x56, 0x34, 0x12,
        ];
        let mut bytes = vec![0; 0x3000];
        bytes[0x1000..0x1000 + code.len()].copy_from_slice(&code);
        let mut mapped = MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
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
        let code = [
            0xc7, 0x05, 0x00, 0x10, 0x40, 0x00, 0x78, 0x56, 0x34, 0x12,
        ];
        let mut mapped = image(&code);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();

        assert!(cpu.step(&mut mapped).is_err());
        assert_eq!(mapped.read_executable_va(0x0040_1000, 4).unwrap(), &code[..4]);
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

    #[test]
    fn refuses_instruction_fetch_from_non_executable_section() {
        let mut mapped = image(&[0x90]);
        mapped.sections[0].executable = false;
        assert!(Cpu::new(&mapped, 0x7fff_f000).is_err());
    }
}
