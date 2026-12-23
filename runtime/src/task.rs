//! Protected-mode task-gate and TSS descriptor decoding.
//!
//! This module owns descriptor-shape validation shared by LTR and the
//! forthcoming hardware task-switch path. It does not perform a task switch.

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
        let bytes = self.bytes.get(offset..offset.checked_add(2).ok_or("TSS offset overflow")?)
            .ok_or("TSS 16-bit field is out of range")?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn u32_at(&self, offset: usize) -> Result<u32, &'static str> {
        let bytes = self.bytes.get(offset..offset.checked_add(4).ok_or("TSS offset overflow")?)
            .ok_or("TSS 32-bit field is out of range")?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub(crate) fn set_u16(&mut self, offset: usize, value: u16) -> Result<(), &'static str> {
        let end = offset.checked_add(2).ok_or("TSS offset overflow")?;
        let bytes = self.bytes.get_mut(offset..end).ok_or("TSS 16-bit field is out of range")?;
        bytes.copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    pub(crate) fn set_u32(&mut self, offset: usize, value: u32) -> Result<(), &'static str> {
        let end = offset.checked_add(4).ok_or("TSS offset overflow")?;
        let bytes = self.bytes.get_mut(offset..end).ok_or("TSS 32-bit field is out of range")?;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
