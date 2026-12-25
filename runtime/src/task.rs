//! Protected-mode task-gate, TSS descriptor, and 32-bit task-state models.
//!
//! This module owns the typed descriptor/TSS data structures and the pure
//! BUSY/NT/backlink effect model. CPU execution and task-switch sequencing
//! live in `cpu.rs`.

const TSS32_BYTE_LEN: usize = 104;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskGateDescriptor {
    pub selector: u16,
    pub dpl: u8,
    pub present: bool,
}

impl TaskGateDescriptor {
    pub(crate) fn decode(bytes: [u8; 8]) -> Result<Self, &'static str> {
        if bytes[4] != 0 || bytes[0] != 0 || bytes[1] != 0 || bytes[6] != 0 || bytes[7] != 0 {
            return Err("task gate reserved fields must be zero");
        }
        let attributes = bytes[5];
        if attributes & 0x10 != 0 || attributes & 0x0f != 0x05 {
            return Err("descriptor is not a task gate");
        }
        Ok(Self {
            selector: u16::from_le_bytes([bytes[2], bytes[3]]),
            dpl: (attributes >> 5) & 3,
            present: attributes & 0x80 != 0,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TssDescriptorKind {
    Available16,
    Busy16,
    Available32,
    Busy32,
}

impl Default for TssDescriptorKind {
    fn default() -> Self {
        Self::Busy32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TssDescriptor {
    pub selector: u16,
    pub base: u32,
    pub limit: u32,
    pub dpl: u8,
    pub present: bool,
    pub kind: TssDescriptorKind,
}

impl TssDescriptor {
    pub(crate) fn from_fields(
        selector: u16,
        base: u32,
        limit: u32,
        access: u8,
    ) -> Result<Self, &'static str> {
        if selector & 0xfffc == 0 || selector & 4 != 0 {
            return Err("TSS selector must be non-null and reference the GDT");
        }
        if access & 0x10 != 0 {
            return Err("TSS descriptor must be a system descriptor");
        }
        let kind = match access & 0x0f {
            0x01 => TssDescriptorKind::Available16,
            0x03 => TssDescriptorKind::Busy16,
            0x09 => TssDescriptorKind::Available32,
            0x0b => TssDescriptorKind::Busy32,
            _ => return Err("unsupported TSS descriptor type"),
        };
        Ok(Self {
            selector,
            base,
            limit,
            dpl: (access >> 5) & 3,
            present: access & 0x80 != 0,
            kind,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskSwitchReason {
    Jump,
    Call,
    Interrupt,
    Iret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BusyBitEffect {
    Set,
    Clear,
    Preserve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskLinkEffect {
    Preserve,
    SetToOutgoingTask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NestedTaskEffect {
    Preserve,
    Set,
    Clear,
}

/// The 80386 BUSY, NT and back-link effects for one task-switch cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskSwitchEffects {
    pub incoming_busy: BusyBitEffect,
    pub outgoing_busy: BusyBitEffect,
    pub incoming_backlink: TaskLinkEffect,
    pub incoming_nt: NestedTaskEffect,
    pub outgoing_nt: NestedTaskEffect,
    pub incoming_must_already_be_busy: bool,
}

impl TaskSwitchReason {
    pub(crate) fn effects(self) -> TaskSwitchEffects {
        match self {
            Self::Jump => TaskSwitchEffects {
                incoming_busy: BusyBitEffect::Set,
                outgoing_busy: BusyBitEffect::Clear,
                incoming_backlink: TaskLinkEffect::Preserve,
                incoming_nt: NestedTaskEffect::Clear,
                outgoing_nt: NestedTaskEffect::Preserve,
                incoming_must_already_be_busy: false,
            },
            Self::Call | Self::Interrupt => TaskSwitchEffects {
                incoming_busy: BusyBitEffect::Set,
                outgoing_busy: BusyBitEffect::Preserve,
                incoming_backlink: TaskLinkEffect::SetToOutgoingTask,
                incoming_nt: NestedTaskEffect::Set,
                outgoing_nt: NestedTaskEffect::Preserve,
                incoming_must_already_be_busy: false,
            },
            Self::Iret => TaskSwitchEffects {
                incoming_busy: BusyBitEffect::Preserve,
                outgoing_busy: BusyBitEffect::Clear,
                incoming_backlink: TaskLinkEffect::Preserve,
                incoming_nt: NestedTaskEffect::Preserve,
                outgoing_nt: NestedTaskEffect::Clear,
                incoming_must_already_be_busy: true,
            },
        }
    }
}

const TSS16_BYTE_LEN: usize = 44;

/// Raw 44-byte 16-bit TSS image. Privilege-stack fields are retained, while
/// processor-owned dynamic state includes the LDTR selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskState16 {
    bytes: [u8; TSS16_BYTE_LEN],
}

impl TaskState16 {
    pub(crate) const BYTE_LEN: usize = TSS16_BYTE_LEN;
    /// Minimum architectural 16-bit TSS segment limit (286/386 format).
    pub(crate) const MIN_LIMIT: u32 = (Self::BYTE_LEN - 1) as u32;

    pub(crate) fn from_slice(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < Self::BYTE_LEN {
            return Err("16-bit TSS image is shorter than 44 bytes");
        }
        let mut image = [0u8; Self::BYTE_LEN];
        image.copy_from_slice(&bytes[..Self::BYTE_LEN]);
        Ok(Self { bytes: image })
    }

    pub(crate) fn as_bytes(&self) -> &[u8; Self::BYTE_LEN] {
        &self.bytes
    }

    pub(crate) fn u16_at(&self, offset: usize) -> Result<u16, &'static str> {
        let end = offset.checked_add(2).ok_or("TSS offset overflow")?;
        let bytes = self
            .bytes
            .get(offset..end)
            .ok_or("16-bit TSS field is out of range")?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn set_u16(&mut self, offset: usize, value: u16) -> Result<(), &'static str> {
        let end = offset.checked_add(2).ok_or("TSS offset overflow")?;
        let bytes = self
            .bytes
            .get_mut(offset..end)
            .ok_or("16-bit TSS field is out of range")?;
        bytes.copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    pub(crate) fn privilege_stack(&self, cpl: u8) -> Result<(u16, u16), &'static str> {
        if cpl > 2 {
            return Err("16-bit TSS privilege stack index must be 0..=2");
        }
        let sp_offset = 2 + usize::from(cpl) * 4;
        Ok((self.u16_at(sp_offset)?, self.u16_at(sp_offset + 2)?))
    }

    pub(crate) fn set_privilege_stack(
        &mut self,
        cpl: u8,
        sp: u16,
        ss: u16,
    ) -> Result<(), &'static str> {
        if cpl > 2 {
            return Err("16-bit TSS privilege stack index must be 0..=2");
        }
        let sp_offset = 2 + usize::from(cpl) * 4;
        self.set_u16(sp_offset, sp)?;
        self.set_u16(sp_offset + 2, ss)
    }
}

/// Decoded dynamic state from a 16-bit TSS. The 286/386 16-bit TSS has no
/// CR3, FS/GS, debug-trap, or I/O-map-base fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IncomingTaskState16 {
    pub backlink: u16,
    pub ip: u16,
    pub flags: u16,
    pub ax: u16,
    pub cx: u16,
    pub dx: u16,
    pub bx: u16,
    pub sp: u16,
    pub bp: u16,
    pub si: u16,
    pub di: u16,
    pub es: u16,
    pub cs: u16,
    pub ss: u16,
    pub ds: u16,
    pub ldtr: u16,
}

impl IncomingTaskState16 {
    pub(crate) fn decode(task: &TaskState16) -> Result<Self, &'static str> {
        Ok(Self {
            backlink: task.u16_at(0)?,
            ip: task.u16_at(14)?,
            flags: task.u16_at(16)?,
            ax: task.u16_at(18)?,
            cx: task.u16_at(20)?,
            dx: task.u16_at(22)?,
            bx: task.u16_at(24)?,
            sp: task.u16_at(26)?,
            bp: task.u16_at(28)?,
            si: task.u16_at(30)?,
            di: task.u16_at(32)?,
            es: task.u16_at(34)?,
            cs: task.u16_at(36)?,
            ss: task.u16_at(38)?,
            ds: task.u16_at(40)?,
            ldtr: task.u16_at(42)?,
        })
    }
}

/// Raw 104-byte 32-bit TSS image. Reserved bytes are retained verbatim so
/// saving a task does not accidentally rewrite implementation-defined fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskState32 {
    bytes: [u8; TSS32_BYTE_LEN],
}

impl TaskState32 {
    pub(crate) const BYTE_LEN: usize = TSS32_BYTE_LEN;

    pub(crate) fn from_slice(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < Self::BYTE_LEN {
            return Err("32-bit TSS image is shorter than 104 bytes");
        }
        let mut image = [0u8; Self::BYTE_LEN];
        image.copy_from_slice(&bytes[..Self::BYTE_LEN]);
        Ok(Self { bytes: image })
    }

    pub(crate) fn as_bytes(&self) -> &[u8; Self::BYTE_LEN] {
        &self.bytes
    }

    pub(crate) fn u16_at(&self, offset: usize) -> Result<u16, &'static str> {
        let bytes = self
            .bytes
            .get(offset..offset.checked_add(2).ok_or("TSS offset overflow")?)
            .ok_or("TSS 16-bit field is out of range")?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn u32_at(&self, offset: usize) -> Result<u32, &'static str> {
        let bytes = self
            .bytes
            .get(offset..offset.checked_add(4).ok_or("TSS offset overflow")?)
            .ok_or("TSS 32-bit field is out of range")?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub(crate) fn set_u16(&mut self, offset: usize, value: u16) -> Result<(), &'static str> {
        let end = offset.checked_add(2).ok_or("TSS offset overflow")?;
        let bytes = self
            .bytes
            .get_mut(offset..end)
            .ok_or("TSS 16-bit field is out of range")?;
        bytes.copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    pub(crate) fn set_u32(&mut self, offset: usize, value: u32) -> Result<(), &'static str> {
        let end = offset.checked_add(4).ok_or("TSS offset overflow")?;
        let bytes = self
            .bytes
            .get_mut(offset..end)
            .ok_or("TSS 32-bit field is out of range")?;
        bytes.copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    pub(crate) fn privilege_stack(&self, cpl: u8) -> Result<(u32, u16), &'static str> {
        if cpl > 2 {
            return Err("32-bit TSS privilege stack index must be 0..=2");
        }
        let esp_offset = 4 + usize::from(cpl) * 8;
        Ok((self.u32_at(esp_offset)?, self.u16_at(esp_offset + 4)?))
    }

    pub(crate) fn set_privilege_stack(
        &mut self,
        cpl: u8,
        esp: u32,
        ss: u16,
    ) -> Result<(), &'static str> {
        if cpl > 2 {
            return Err("32-bit TSS privilege stack index must be 0..=2");
        }
        let esp_offset = 4 + usize::from(cpl) * 8;
        self.set_u32(esp_offset, esp)?;
        self.set_u16(esp_offset + 4, ss)
    }
}

/// Decoded architectural state carried by an incoming 32-bit TSS.
///
/// Decoding is a pure snapshot operation. The CPU applies it after task-switch
/// metadata commits, then validates and installs incoming selectors in the
/// new task context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IncomingTaskState32 {
    pub backlink: u16,
    pub cr3: u32,
    pub eip: u32,
    pub eflags: u32,
    pub eax: u32,
    pub ecx: u32,
    pub edx: u32,
    pub ebx: u32,
    pub esp: u32,
    pub ebp: u32,
    pub esi: u32,
    pub edi: u32,
    pub es: u16,
    pub cs: u16,
    pub ss: u16,
    pub ds: u16,
    pub fs: u16,
    pub gs: u16,
    pub ldtr: u16,
    pub debug_trap: bool,
    pub iomap_base: u16,
}

impl IncomingTaskState32 {
    pub(crate) fn decode(task: &TaskState32) -> Result<Self, &'static str> {
        let selector = |offset| task.u16_at(offset);
        let value = |offset| task.u32_at(offset);
        let state = Self {
            backlink: selector(0)?,
            cr3: value(28)?,
            eip: value(32)?,
            eflags: value(36)?,
            eax: value(40)?,
            ecx: value(44)?,
            edx: value(48)?,
            ebx: value(52)?,
            esp: value(56)?,
            ebp: value(60)?,
            esi: value(64)?,
            edi: value(68)?,
            es: selector(72)?,
            cs: selector(76)?,
            ss: selector(80)?,
            ds: selector(84)?,
            fs: selector(88)?,
            gs: selector(92)?,
            ldtr: selector(96)?,
            debug_trap: task.u16_at(100)? & 1 != 0,
            iomap_base: selector(102)?,
        };
        // Keep the raw selector here. LDTR validity is checked by the CPU
        // after incoming EIP/GPRs/selectors have entered the new task context.
        Ok(state)
    }
    pub(crate) fn page_directory_base(
        &self,
        paging_enabled: bool,
    ) -> Result<Option<u32>, &'static str> {
        if !paging_enabled {
            return Ok(None);
        }
        super::paging::page_directory_base(self.cr3)
            .map(Some)
            .map_err(|_| "incoming 32-bit TSS CR3 has reserved low bits set")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_state16_decodes_architectural_offsets_and_preserves_static_fields() {
        let mut raw = [0xa5u8; TaskState16::BYTE_LEN];
        for (offset, value) in [
            (0, 0x0018u16),
            (14, 0x1234),
            (16, 0x0202),
            (18, 0x1111),
            (20, 0x2222),
            (22, 0x3333),
            (24, 0x4444),
            (26, 0x5555),
            (28, 0x6666),
            (30, 0x7777),
            (32, 0x8888),
            (34, 0x0010),
            (36, 0x0008),
            (38, 0x0010),
            (40, 0x0010),
            (42, 0x0020),
        ] {
            raw[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        let mut task = TaskState16::from_slice(&raw).unwrap();
        let state = IncomingTaskState16::decode(&task).unwrap();
        assert_eq!(state.backlink, 0x0018);
        assert_eq!(state.ip, 0x1234);
        assert_eq!(state.flags, 0x0202);
        assert_eq!(
            (state.ax, state.cx, state.dx, state.bx),
            (0x1111, 0x2222, 0x3333, 0x4444)
        );
        assert_eq!(
            (state.sp, state.bp, state.si, state.di),
            (0x5555, 0x6666, 0x7777, 0x8888)
        );
        assert_eq!(
            (state.es, state.cs, state.ss, state.ds, state.ldtr),
            (0x0010, 0x0008, 0x0010, 0x0010, 0x0020)
        );

        task.set_u16(14, 0xabcd).unwrap();
        assert_eq!(task.u16_at(14).unwrap(), 0xabcd);
        task.set_privilege_stack(0, 0x1234, 0x0028).unwrap();
        task.set_privilege_stack(2, 0x5678, 0x0030).unwrap();
        assert_eq!(task.privilege_stack(0).unwrap(), (0x1234, 0x0028));
        assert_eq!(task.privilege_stack(2).unwrap(), (0x5678, 0x0030));
        assert!(task.privilege_stack(3).is_err());
        assert_eq!(task.as_bytes()[0], 0x18);
        assert_eq!(task.as_bytes()[1], 0x00);
    }

    #[test]
    fn task_state16_rejects_short_images_and_out_of_range_fields() {
        assert!(TaskState16::from_slice(&[0; 43]).is_err());
        let task = TaskState16::from_slice(&[0; TaskState16::BYTE_LEN]).unwrap();
        assert!(task.u16_at(43).is_err());
    }

    #[test]
    fn task_state32_preserves_reserved_bytes_and_round_trips_fields() {
        let mut raw = [0xa5u8; TaskState32::BYTE_LEN];
        raw[0..2].copy_from_slice(&0x1234u16.to_le_bytes());
        raw[28..32].copy_from_slice(&0x1122_3344u32.to_le_bytes());
        raw[32..36].copy_from_slice(&0x5566_7788u32.to_le_bytes());
        let mut task = TaskState32::from_slice(&raw).unwrap();
        assert_eq!(task.u16_at(0).unwrap(), 0x1234);
        assert_eq!(task.u32_at(28).unwrap(), 0x1122_3344);
        assert_eq!(task.u32_at(32).unwrap(), 0x5566_7788);
        task.set_u32(28, 0xaabb_ccdd).unwrap();
        assert_eq!(task.u32_at(28).unwrap(), 0xaabb_ccdd);
        assert_eq!(task.as_bytes()[10], 0xa5, "reserved byte must be preserved");
        assert_eq!(task.as_bytes()[104 - 1], 0xa5);
    }

    #[test]
    fn task_state32_reads_and_writes_ring_stack_pairs_at_architectural_offsets() {
        let mut task = TaskState32::from_slice(&[0; TaskState32::BYTE_LEN]).unwrap();
        for (cpl, esp, ss) in [
            (0, 0x1000_0000, 0x10),
            (1, 0x2000_0000, 0x19),
            (2, 0x3000_0000, 0x22),
        ] {
            task.set_privilege_stack(cpl, esp, ss).unwrap();
            assert_eq!(task.privilege_stack(cpl).unwrap(), (esp, ss));
        }
        assert!(task.privilege_stack(3).is_err());
        assert!(task.set_privilege_stack(3, 0, 0).is_err());
    }

    #[test]
    fn task_state32_rejects_truncated_images_and_out_of_range_fields() {
        assert!(TaskState32::from_slice(&[0; 103]).is_err());
        let task = TaskState32::from_slice(&[0; TaskState32::BYTE_LEN]).unwrap();
        assert!(task.u32_at(102).is_err());
        assert!(task.u16_at(103).is_err());
    }

    #[test]
    fn task_gate_decodes_selector_privilege_and_presence() {
        let gate = TaskGateDescriptor::decode([0, 0, 0x28, 0, 0, 0xe5, 0, 0]).unwrap();
        assert_eq!(gate.selector, 0x28);
        assert_eq!(gate.dpl, 3);
        assert!(gate.present);
    }

    #[test]
    fn task_gate_rejects_nonzero_reserved_fields_and_wrong_type() {
        assert_eq!(
            TaskGateDescriptor::decode([1, 0, 0x28, 0, 0, 0x85, 0, 0]),
            Err("task gate reserved fields must be zero")
        );
        assert_eq!(
            TaskGateDescriptor::decode([0, 0, 0x28, 0, 0, 0x8e, 0, 0]),
            Err("descriptor is not a task gate")
        );
    }

    #[test]
    fn tss_descriptor_classifies_16_and_32_bit_available_and_busy_types() {
        for (access, kind) in [
            (0x81, TssDescriptorKind::Available16),
            (0x83, TssDescriptorKind::Busy16),
            (0x89, TssDescriptorKind::Available32),
            (0x8b, TssDescriptorKind::Busy32),
        ] {
            let descriptor = TssDescriptor::from_fields(0x28, 0x1234_5000, 0x67, access).unwrap();
            assert_eq!(descriptor.kind, kind);
            assert_eq!(descriptor.base, 0x1234_5000);
            assert_eq!(descriptor.limit, 0x67);
            assert!(descriptor.present);
        }
    }

    #[test]
    fn tss_descriptor_rejects_null_ldt_and_non_tss_selectors() {
        assert!(TssDescriptor::from_fields(0, 0, 0x67, 0x89).is_err());
        assert!(TssDescriptor::from_fields(0x2c, 0, 0x67, 0x89).is_err());
        assert!(TssDescriptor::from_fields(0x28, 0, 0x67, 0x99).is_err());
    }
    #[test]
    fn task_switch_reason_effects_match_80386_busy_nt_and_backlink_table() {
        let jump = TaskSwitchReason::Jump.effects();
        assert_eq!(jump.incoming_busy, BusyBitEffect::Set);
        assert_eq!(jump.outgoing_busy, BusyBitEffect::Clear);
        assert_eq!(jump.incoming_backlink, TaskLinkEffect::Preserve);
        assert_eq!(jump.incoming_nt, NestedTaskEffect::Clear);
        assert_eq!(jump.outgoing_nt, NestedTaskEffect::Preserve);
        assert!(!jump.incoming_must_already_be_busy);

        for reason in [TaskSwitchReason::Call, TaskSwitchReason::Interrupt] {
            let effects = reason.effects();
            assert_eq!(effects.incoming_busy, BusyBitEffect::Set);
            assert_eq!(effects.outgoing_busy, BusyBitEffect::Preserve);
            assert_eq!(effects.incoming_backlink, TaskLinkEffect::SetToOutgoingTask);
            assert_eq!(effects.incoming_nt, NestedTaskEffect::Set);
            assert_eq!(effects.outgoing_nt, NestedTaskEffect::Preserve);
            assert!(!effects.incoming_must_already_be_busy);
        }

        let iret = TaskSwitchReason::Iret.effects();
        assert_eq!(iret.incoming_busy, BusyBitEffect::Preserve);
        assert_eq!(iret.outgoing_busy, BusyBitEffect::Clear);
        assert_eq!(iret.incoming_backlink, TaskLinkEffect::Preserve);
        assert_eq!(iret.incoming_nt, NestedTaskEffect::Preserve);
        assert_eq!(iret.outgoing_nt, NestedTaskEffect::Clear);
        assert!(iret.incoming_must_already_be_busy);
    }

    #[test]
    fn incoming_task_state32_decodes_architectural_register_and_selector_offsets() {
        let mut raw = [0u8; TaskState32::BYTE_LEN];
        for (offset, value) in [
            (0, 0x38u16),
            (72, 0x20),
            (76, 0x08),
            (80, 0x10),
            (84, 0x18),
            (88, 0x28),
            (92, 0x30),
            (96, 0x40),
            (100, 1),
            (102, 104),
        ] {
            raw[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        for (offset, value) in [
            (28, 0x1234_5000u32),
            (32, 0x0040_1234),
            (36, 0x0000_4202),
            (40, 1),
            (44, 2),
            (48, 3),
            (52, 4),
            (56, 5),
            (60, 6),
            (64, 7),
            (68, 8),
        ] {
            raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let task = TaskState32::from_slice(&raw).unwrap();
        let state = IncomingTaskState32::decode(&task).unwrap();
        assert_eq!(state.backlink, 0x38);
        assert_eq!(state.cr3, 0x1234_5000);
        assert_eq!((state.eip, state.eflags), (0x0040_1234, 0x4202));
        assert_eq!((state.eax, state.ecx, state.edx, state.ebx), (1, 2, 3, 4));
        assert_eq!((state.esp, state.ebp, state.esi, state.edi), (5, 6, 7, 8));
        assert_eq!(
            (state.es, state.cs, state.ss, state.ds, state.fs, state.gs),
            (0x20, 0x08, 0x10, 0x18, 0x28, 0x30)
        );
        assert_eq!(state.ldtr, 0x40);
        assert!(state.debug_trap);
        assert_eq!(state.iomap_base, 104);
    }

    #[test]
    fn incoming_task_state32_checks_cr3_reserved_bits_and_preserves_ldtr_for_cpu_validation() {
        let mut raw = [0u8; TaskState32::BYTE_LEN];
        raw[28..32].copy_from_slice(&0x1234_5001u32.to_le_bytes());
        let task = TaskState32::from_slice(&raw).unwrap();
        let state = IncomingTaskState32::decode(&task).unwrap();
        assert_eq!(state.page_directory_base(false).unwrap(), None);
        assert_eq!(
            state.page_directory_base(true),
            Err("incoming 32-bit TSS CR3 has reserved low bits set")
        );

        raw[28..32].copy_from_slice(&0x1234_5018u32.to_le_bytes());
        let with_cache_flags =
            IncomingTaskState32::decode(&TaskState32::from_slice(&raw).unwrap()).unwrap();
        assert_eq!(
            with_cache_flags.page_directory_base(true).unwrap(),
            Some(0x1234_5018)
        );

        raw[28..32].copy_from_slice(&0x1234_5000u32.to_le_bytes());
        let aligned = IncomingTaskState32::decode(&TaskState32::from_slice(&raw).unwrap()).unwrap();
        assert_eq!(
            aligned.page_directory_base(true).unwrap(),
            Some(0x1234_5000)
        );
        raw[96..98].copy_from_slice(&0x000cu16.to_le_bytes());
        let task = TaskState32::from_slice(&raw).unwrap();
        assert_eq!(IncomingTaskState32::decode(&task).unwrap().ldtr, 0x000c);
    }

    #[test]
    fn incoming_task_state32_accepts_null_ldtr_with_nonzero_rpl_bits() {
        let mut raw = [0u8; TaskState32::BYTE_LEN];
        raw[96..98].copy_from_slice(&3u16.to_le_bytes());
        let task = TaskState32::from_slice(&raw).unwrap();
        assert_eq!(IncomingTaskState32::decode(&task).unwrap().ldtr, 3);
    }
}
