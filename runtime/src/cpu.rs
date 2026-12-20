//! Deliberately small x86 bootstrap interpreter used to establish the guest
//! execution boundary. Unsupported instructions stop cleanly; this is not a
//! general-purpose 80386 emulator yet.

use super::{image::MappedImage, Pe};
use std::{fs, path::Path};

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
}

impl CpuState {
    pub fn at_entrypoint(mapped: &MappedImage, stack_top: u32) -> Self {
        Self {
            eax: 0, ebx: 0, ecx: 0, edx: 0, esi: 0, edi: 0, ebp: 0,
            esp: stack_top, eip: mapped.entrypoint_va, eflags: 0x2,
        }
    }
}

#[derive(Debug)]
pub struct Cpu {
    pub state: CpuState,
    stack_words: Vec<u32>,
    pub instructions_executed: usize,
}

impl Cpu {
    pub fn new(mapped: &MappedImage, stack_top: u32) -> Result<Self, String> {
        mapped.read_executable_va(mapped.entrypoint_va, 1)?;
        Ok(Self {
            state: CpuState::at_entrypoint(mapped, stack_top),
            stack_words: Vec::new(),
            instructions_executed: 0,
        })
    }

    fn fetch_u8(&self, mapped: &MappedImage, address: u32) -> Result<u8, String> {
        Ok(mapped.read_executable_va(address, 1)?[0])
    }

    fn fetch_u32(&self, mapped: &MappedImage, address: u32) -> Result<u32, String> {
        let bytes = mapped.read_executable_va(address, 4)?;
        Ok(u32::from_le_bytes(bytes.try_into().expect("four-byte instruction read")))
    }

    fn push(&mut self, value: u32) -> Result<(), String> {
        self.state.esp = self.state.esp.checked_sub(4).ok_or("guest stack underflow")?;
        self.stack_words.push(value);
        Ok(())
    }

    /// Executes one instruction from the explicitly supported bootstrap subset.
    pub fn step(&mut self, mapped: &MappedImage) -> Result<Option<StopReason>, String> {
        let start = self.state.eip;
        let opcode = self.fetch_u8(mapped, start)?;
        let next = start.checked_add(1).ok_or("EIP overflow")?;
        match opcode {
            0x55 => { // PUSH EBP
                self.push(self.state.ebp)?;
                self.state.eip = next;
            }
            0x8b => { // MOV EBP, ESP (ModRM EC)
                let modrm = self.fetch_u8(mapped, next)?;
                if modrm != 0xec {
                    return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode }));
                }
                self.state.ebp = self.state.esp;
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x6a => { // PUSH sign-extended imm8
                let immediate = self.fetch_u8(mapped, next)? as i8 as i32 as u32;
                self.push(immediate)?;
                self.state.eip = next.checked_add(1).ok_or("EIP overflow")?;
            }
            0x68 => { // PUSH imm32
                let immediate = self.fetch_u32(mapped, next)?;
                self.push(immediate)?;
                self.state.eip = next.checked_add(4).ok_or("EIP overflow")?;
            }
            0x90 => { // NOP
                self.state.eip = next;
            }
            _ => return Ok(Some(StopReason::UnsupportedOpcode { address: start, opcode })),
        }
        self.instructions_executed += 1;
        Ok(None)
    }

    pub fn run(&mut self, mapped: &MappedImage, max_steps: usize) -> Result<StopReason, String> {
        for _ in 0..max_steps {
            if let Some(reason) = self.step(mapped)? {
                return Ok(reason);
            }
        }
        Ok(StopReason::StepLimit)
    }
}

pub fn probe_file(path: &str, max_steps: usize) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let pe = Pe::parse(&bytes)?;
    let mapped = MappedImage::from_pe(&pe)?;
    let mut cpu = Cpu::new(&mapped, 0x7fff_f000)?;
    let stop = cpu.run(&mapped, max_steps)?;
    println!("RECOIL GUEST EXECUTION PROBE");
    println!("Source: {}", Path::new(path).display());
    println!("Entry point: {:#010x}", mapped.entrypoint_va);
    println!("Instructions executed: {}", cpu.instructions_executed);
    println!("EIP: {:#010x}", cpu.state.eip);
    println!("ESP: {:#010x}", cpu.state.esp);
    println!("EBP: {:#010x}", cpu.state.ebp);
    println!("Bootstrap stack values: {}", cpu.stack_words.len());
    match stop {
        StopReason::StepLimit => println!("Stop: instruction budget exhausted ({max_steps})."),
        StopReason::UnsupportedOpcode { address, opcode } => println!(
            "Stop: unsupported opcode {opcode:#04x} at {address:#010x}; guest state preserved."
        ),
    }
    println!("Boundary: executable-section fetch + limited 32-bit instruction semantics; no imports, guest RAM stack, FS/SEH, or API calls.");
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
                name: ".text".into(), rva: 0x1000, mapped_size: 0x1000,
                readable: true, writable: false, executable: true,
            }],
        }
    }

    #[test]
    fn executes_recoil_entrypoint_prologue_subset() {
        let mapped = image(&[0x55, 0x8b, 0xec, 0x6a, 0xff, 0x68, 0x48, 0x43, 0x4d, 0x00]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.run(&mapped, 8).unwrap(), StopReason::StepLimit);
        assert_eq!(cpu.instructions_executed, 4);
        assert_eq!(cpu.state.ebp, 0x7fff_effc);
        assert_eq!(cpu.state.esp, 0x7fff_eff4);
        assert_eq!(cpu.stack_words, vec![0, u32::MAX, 0x004d_4348]);
    }

    #[test]
    fn stops_at_first_unsupported_instruction_without_advancing_eip() {
        let mapped = image(&[0x55, 0x64, 0xa1, 0, 0, 0, 0]);
        let mut cpu = Cpu::new(&mapped, 0x7fff_f000).unwrap();
        assert_eq!(cpu.run(&mapped, 8).unwrap(), StopReason::UnsupportedOpcode {
            address: 0x0040_1001, opcode: 0x64,
        });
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
