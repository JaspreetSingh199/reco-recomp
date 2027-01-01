    use super::{ExportResolution, Pe};

    fn put16(bytes: &mut [u8], offset: usize, value: u16) {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn export_fixture() -> Vec<u8> {
        let mut bytes = vec![0u8; 0x600];
        bytes[0..2].copy_from_slice(b"MZ");
        put32(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut bytes, 0x84, 0x014c);
        put16(&mut bytes, 0x86, 1);
        put16(&mut bytes, 0x94, 224);
        let opt = 0x98;
        put16(&mut bytes, opt, 0x010b);
        put32(&mut bytes, opt + 16, 0x1100);
        put32(&mut bytes, opt + 28, 0x0040_0000);
        put32(&mut bytes, opt + 32, 0x1000);
        put32(&mut bytes, opt + 36, 0x200);
        put32(&mut bytes, opt + 56, 0x2000);
        put32(&mut bytes, opt + 60, 0x200);
        put32(&mut bytes, opt + 92, 16);
        put32(&mut bytes, opt + 96, 0x1000);
        put32(&mut bytes, opt + 100, 0x100);
        let section = opt + 224;
        bytes[section..section + 8].copy_from_slice(b".rdata\0\0");
        put32(&mut bytes, section + 8, 0x400);
        put32(&mut bytes, section + 12, 0x1000);
        put32(&mut bytes, section + 16, 0x400);
        put32(&mut bytes, section + 20, 0x200);
        put32(&mut bytes, section + 36, 0x4000_0040);

        let file = |rva: usize| 0x200 + rva - 0x1000;
        let export = file(0x1000);
        put32(&mut bytes, export + 16, 1); // ordinal base
        put32(&mut bytes, export + 20, 2); // function count
        put32(&mut bytes, export + 24, 1); // named count
        put32(&mut bytes, export + 28, 0x1040);
        put32(&mut bytes, export + 32, 0x1048);
        put32(&mut bytes, export + 36, 0x104c);
        put32(&mut bytes, file(0x1040), 0x1100);
        put32(&mut bytes, file(0x1044), 0x1080);
        put32(&mut bytes, file(0x1048), 0x1050);
        put16(&mut bytes, file(0x104c), 1); // Alias is ordinal 2
        bytes[file(0x1050)..file(0x1056)].copy_from_slice(b"Alias\0");
        bytes[file(0x1080)..file(0x1080 + 12)].copy_from_slice(b"TARGET.Func\0");
        bytes
    }

    #[test]
    fn ordinal_export_key_is_nul_prefixed_and_stable() {
        assert_eq!(Pe::export_ordinal_key(1576), "\0#1576");
        assert_ne!(Pe::export_ordinal_key(1576), "#1576");
    }

    #[test]
    fn named_and_ordinal_export_enumeration_preserves_forwarders() {
        let bytes = export_fixture();
        let pe = Pe::parse(&bytes).unwrap();
        let named = pe.export_named_entries().unwrap();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].0, "Alias");
        assert!(matches!(
            &named[0].1.resolution,
            ExportResolution::Forwarder(value) if value == "TARGET.Func"
        ));
        let ordinals = pe.export_all_ordinal_entries().unwrap();
        assert_eq!(ordinals.len(), 2);
        assert!(matches!(
            &ordinals[1].1.resolution,
            ExportResolution::Forwarder(value) if value == "TARGET.Func"
        ));
    }

    #[test]
    fn named_export_lookup_returns_forwarder_entry() {
        let bytes = export_fixture();
        let pe = Pe::parse(&bytes).unwrap();
        let entry = pe.export_named_entry("Alias").unwrap();
        assert!(matches!(
            entry.resolution,
            ExportResolution::Forwarder(value) if value == "TARGET.Func"
        ));
        assert!(pe.export_named_entry("Missing").is_err());
    }
