#[cfg(test)]
mod guest_memory_tests {
    use super::*;
    use crate::pe::Section;


    fn memory() -> MappedImage {
        MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes: vec![0; 0x3000],
            sections: vec![
                MappedSection {
                    name: ".data".into(),
                    rva: 0x1000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: true,
                    executable: false,
                },
                MappedSection {
                    name: ".text".into(),
                    rva: 0x2000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: true,
                },
            ],
        }
    }

    fn pe_with_section(virtual_size: u32, raw_size: u32) -> Pe<'static> {
        let mut file = vec![0u8; 0x400];
        for (index, byte) in file[0x200..0x200 + raw_size as usize]
            .iter_mut()
            .enumerate()
        {
            *byte = (index as u8).wrapping_add(1);
        }
        Pe {
            bytes: Box::leak(file.into_boxed_slice()),
            image_base: 0x0040_0000,
            entry_rva: 0x1000,
            size_image: 0x3000,
            size_headers: 0x200,
            stack_reserve: 0,
            stack_commit: 0,
            sections: vec![Section {
                name: ".data".into(),
                virtual_size,
                virtual_address: 0x1000,
                raw_size,
                raw_ptr: 0x200,
                characteristics: 0xc000_0040,
            }],
            directories: Vec::new(),
        }
    }

    #[test]
    fn maps_raw_data_and_zero_fills_virtual_tail_when_raw_is_smaller() {
        let pe = pe_with_section(0x100, 0x40);
        let mapped = MappedImage::from_pe(&pe).unwrap();
        assert_eq!(mapped.sections[0].mapped_size, 0x100);
        assert_eq!(
            &mapped.bytes[0x1000..0x1040],
            &(1u8..=0x40).collect::<Vec<_>>()
        );
        assert!(mapped.bytes[0x1040..0x1100].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn maps_exact_virtual_extent_when_raw_and_virtual_sizes_match() {
        let pe = pe_with_section(0x40, 0x40);
        let mapped = MappedImage::from_pe(&pe).unwrap();
        assert_eq!(mapped.sections[0].mapped_size, 0x40);
        assert_eq!(
            &mapped.bytes[0x1000..0x1040],
            &(1u8..=0x40).collect::<Vec<_>>()
        );
    }

    #[test]
    fn does_not_map_raw_file_padding_beyond_virtual_extent() {
        let pe = pe_with_section(0x40, 0x100);
        let mapped = MappedImage::from_pe(&pe).unwrap();
        assert_eq!(mapped.sections[0].mapped_size, 0x40);
        assert_eq!(
            &mapped.bytes[0x1000..0x1040],
            &(1u8..=0x40).collect::<Vec<_>>()
        );
        assert!(mapped.read_va(0x0040_1040, 1).is_err());
    }

    #[test]
    fn added_native_module_participates_in_checked_guest_memory() {
        let mut primary = memory();
        let mut module_bytes = vec![0; 0x2000];
        module_bytes[0x1000..0x1002].copy_from_slice(&[0xc3, 0x90]);
        let module = MappedImage {
            preferred_base: 0x5f40_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x5f40_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes: module_bytes,
            sections: vec![MappedSection {
                name: ".text".into(),
                rva: 0x1000,
                mapped_size: 0x1000,
                readable: true,
                writable: false,
                executable: true,
            }],
        };
        primary.add_module(module).unwrap();
        assert_eq!(primary.read_executable_va(0x5f40_1000, 1).unwrap(), &[0xc3]);
        assert!(primary.write_va(0x5f40_1000, &[0x90]).is_err());
        let overlap = MappedImage {
            preferred_base: 0x5f40_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x5f40_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            bytes: vec![0; 0x1000],
            sections: Vec::new(),
        };
        assert!(primary.add_module(overlap).is_err());
    }

    #[test]
    fn guest_virtual_address_reads_and_writes_are_checked() {
        let mut mapped = memory();
        mapped.write_u32_va(0x0040_1000, 0x1234_5678).unwrap();
        assert_eq!(mapped.read_u32_va(0x0040_1000).unwrap(), 0x1234_5678);
        assert!(mapped.read_u32_va(0x003f_ffff).is_err());
        assert!(mapped.read_u32_va(0x0040_3000).is_err());
    }

    #[test]
    fn guest_writes_obey_section_permissions() {
        let mut mapped = memory();
        assert!(mapped.write_u32_va(0x0040_2000, 0xdead_beef).is_err());
        assert_eq!(mapped.read_u32_va(0x0040_2000).unwrap(), 0);
    }

    #[test]
    fn loader_fixups_can_write_read_only_sections_without_changing_final_permissions() {
        let mut mapped = memory();
        assert!(mapped.write_u32_va(0x0040_2000, 0xdead_beef).is_err());
        mapped
            .write_loader_fixup_u32_va(0x0040_2000, 0x1234_5678)
            .unwrap();
        assert_eq!(mapped.read_u32_va(0x0040_2000).unwrap(), 0x1234_5678);
        assert!(!mapped.sections[1].writable);
        assert!(mapped.write_u32_va(0x0040_2000, 0xdead_beef).is_err());
    }

    #[test]
    fn guest_access_cannot_cross_section_boundaries() {
        let mapped = memory();
        assert!(mapped.read_va(0x0040_1ffe, 4).is_err());
    }
}
