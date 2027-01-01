    use super::*;

    fn put16(bytes: &mut [u8], offset: usize, value: u16) {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn put32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn fixture() -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ");
        put32(&mut b, 0x3c, 0x80);
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut b, 0x84, 0x014c);
        put16(&mut b, 0x86, 1);
        put16(&mut b, 0x94, 224);
        let o = 0x98;
        put16(&mut b, o, 0x010b);
        put32(&mut b, o + 16, 0x1000);
        put32(&mut b, o + 28, 0x0040_0000);
        put32(&mut b, o + 32, 0x1000);
        put32(&mut b, o + 36, 0x200);
        put32(&mut b, o + 56, 0x2000);
        put32(&mut b, o + 60, 0x200);
        put32(&mut b, o + 92, 16);
        let s = o + 224;
        b[s..s + 5].copy_from_slice(b".text");
        put32(&mut b, s + 8, 0x200);
        put32(&mut b, s + 12, 0x1000);
        put32(&mut b, s + 16, 0x200);
        put32(&mut b, s + 20, 0x200);
        put32(&mut b, s + 36, 0x6000_0020);
        b
    }

    #[test]
    fn accepts_minimal_valid_pe32_and_translates_only_file_backed_rvas() {
        let b = fixture();
        let pe = Pe::parse(&b).unwrap();
        assert_eq!(pe.image_base, 0x0040_0000);
        assert_eq!(pe.rva_to_va(Rva(0x1000)).unwrap(), Va(0x0040_1000));
        assert_eq!(
            pe.rva_to_file(Rva(0x1000), 0x200).unwrap(),
            FileOffset(0x200)
        );
        assert_eq!(pe.rva_range(0x1000, 0x200).unwrap(), 0x200);
        assert!(pe.rva_range(0x11ff, 2).is_err());
    }

    #[test]
    fn rejects_all_truncated_prefixes_without_panicking() {
        let b = fixture();
        for end in 0..b.len() {
            let result = std::panic::catch_unwind(|| Pe::parse(&b[..end]));
            match result {
                Ok(parsed) => assert!(parsed.is_err(), "accepted truncated prefix {end}"),
                Err(_) => panic!("parser panicked for prefix length {end}"),
            }
        }
    }

    #[test]
    fn rejects_directory_count_larger_than_optional_header_storage() {
        let mut b = fixture();
        put32(&mut b, 0x98 + 92, 17);
        assert!(Pe::parse(&b).err().unwrap().contains("NumberOfRvaAndSizes"));
    }

    #[test]
    fn rejects_overlapping_virtual_sections() {
        let mut b = fixture();
        b.resize(0x600, 0);
        put16(&mut b, 0x86, 2);
        let second = 0x98 + 224 + 40;
        b[second..second + 5].copy_from_slice(b".data");
        put32(&mut b, second + 8, 0x100);
        put32(&mut b, second + 12, 0x1000);
        put32(&mut b, second + 16, 0x200);
        put32(&mut b, second + 20, 0x400);
        put32(&mut b, second + 36, 0xc000_0040);
        assert!(Pe::parse(&b)
            .err()
            .unwrap()
            .contains("overlapping virtual sections"));
    }

    #[test]
    fn import_descriptor_walk_must_terminate_inside_directory_size() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 8, 0x1000);
        put32(&mut b, o + 96 + 12, 20);
        put32(&mut b, 0x200, 0x1040);
        put32(&mut b, 0x20c, 0x1030);
        put32(&mut b, 0x210, 0x1050);
        b[0x230..0x236].copy_from_slice(b"x.dll\0");
        assert!(Pe::parse(&b)
            .unwrap()
            .imports()
            .unwrap_err()
            .contains("no terminator"));
    }

    #[test]
    fn accepts_a_terminated_import_directory_and_reads_exact_identity() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 8, 0x1000);
        put32(&mut b, o + 96 + 12, 40);
        put32(&mut b, 0x200, 0x1040);
        put32(&mut b, 0x20c, 0x1030);
        put32(&mut b, 0x210, 0x1050);
        b[0x230..0x236].copy_from_slice(b"x.dll\0");
        let pe = Pe::parse(&b).unwrap();
        let imports = pe.imports().unwrap();
        assert_eq!(imports.len(), 1);
        assert_eq!(imports[0].name, "x.dll");
        assert!(imports[0].symbols.is_empty());
    }

    #[test]
    fn security_directory_uses_file_offset_not_rva() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 4 * 8, 0x300);
        put32(&mut b, o + 96 + 4 * 8 + 4, 0x10);
        assert!(Pe::parse(&b).is_ok());
    }

    #[test]
    fn arbitrary_input_never_panics() {
        for length in 0..2048usize {
            let mut b = vec![0u8; length];
            for (i, byte) in b.iter_mut().enumerate() {
                *byte = ((i.wrapping_mul(37) + length.wrapping_mul(13)) & 0xff) as u8;
            }
            let result = std::panic::catch_unwind(|| Pe::parse(&b));
            assert!(result.is_ok(), "parser panicked at input length {length}");
        }
    }

    #[test]
    fn export_name_table_and_ordinal_index_are_range_checked() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96, 0x1000);
        put32(&mut b, o + 100, 40);
        put32(&mut b, 0x200 + 16, 1);
        put32(&mut b, 0x200 + 20, 1);
        put32(&mut b, 0x200 + 24, 1);
        put32(&mut b, 0x200 + 28, 0x1040);
        put32(&mut b, 0x200 + 32, 0x1044);
        put32(&mut b, 0x200 + 36, 0x1048);
        put32(&mut b, 0x240, 0x1100);
        put32(&mut b, 0x244, 0x1050);
        put16(&mut b, 0x248, 0);
        b[0x250..0x255].copy_from_slice(b"Func\0");
        let pe = Pe::parse(&b).unwrap();
        assert!(
            matches!(pe.export_ordinal(1).unwrap(), ExportResolution::Named(name) if name == "Func")
        );
    }

    #[test]
    fn export_forwarder_string_is_bounded_by_export_directory() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96, 0x1000);
        put32(&mut b, o + 100, 40);
        put32(&mut b, 0x200 + 16, 1);
        put32(&mut b, 0x200 + 20, 1);
        put32(&mut b, 0x200 + 28, 0x1040);
        put32(&mut b, 0x240, 0x1020);
        b[0x220..0x228].copy_from_slice(b"X.Func\0\0");
        let pe = Pe::parse(&b).unwrap();
        assert!(
            matches!(pe.export_ordinal(1).unwrap(), ExportResolution::Forwarder(value) if value == "X.Func")
        );
    }

    #[test]
    fn rejects_unterminated_import_dll_name() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 8, 0x1000);
        put32(&mut b, o + 96 + 12, 40);
        put32(&mut b, 0x200, 0x1040);
        put32(&mut b, 0x20c, 0x1030);
        put32(&mut b, 0x210, 0x1050);
        // Fill the rest of the file-backed section so no implicit zero byte terminates the name.
        b[0x230..0x400].fill(b'X');
        let pe = Pe::parse(&b).unwrap();
        assert!(pe
            .imports()
            .unwrap_err()
            .contains("unterminated import DLL name"));
    }
