//! Protected-mode task-gate and TSS descriptor decoding.
//!
//! This module owns descriptor-shape validation shared by LTR and the
//! forthcoming hardware task-switch path. It does not perform a task switch.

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

#[cfg(test)]
mod tests {
    use super::*;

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
