    #[test]
    fn native_export_registration_rejects_forwarders_and_invalid_rvas() {
        use crate::pe::{ExportEntry, ExportResolution};
        let named = ExportEntry { rva: 0x1000, resolution: ExportResolution::Named("Func".into()) };
        let ordinal = ExportEntry { rva: 0x1000, resolution: ExportResolution::OrdinalOnly { ordinal: 7, rva: 0x1000 } };
        let forwarded = ExportEntry { rva: 0x1000, resolution: ExportResolution::Forwarder("OTHER.Func".into()) };
        assert!(native_export_is_direct(&named, 0x2000));
        assert!(native_export_is_direct(&ordinal, 0x2000));
        assert!(!native_export_is_direct(&forwarded, 0x2000));
        assert!(!native_export_is_direct(&named, 0x1000));
        assert!(!native_export_is_direct(&ExportEntry { rva: 0, ..named }, 0x2000));
    }

    use super::*;
    #[test]
    fn native_page_plan_merges_shared_pages_and_rejects_out_of_range() {
        let mut pages = [0; 2];
        mark(&mut pages, 0, 4097, R).unwrap();
        mark(&mut pages, 4096, 1, X).unwrap();
        assert_eq!(pages, [R, R | X]);
        assert!(mark(&mut pages, 8191, 2, W).is_err());
        assert_eq!(pages, [R, R | X]);
    }
