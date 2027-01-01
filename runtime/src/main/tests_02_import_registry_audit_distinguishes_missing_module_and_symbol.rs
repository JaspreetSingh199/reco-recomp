    use super::*;

    #[test]
    fn import_registry_audit_distinguishes_missing_module_and_symbol() {
        let mut registry = ImportRegistry::new();
        registry.register(
            "KERNEL32.DLL",
            ImportSymbol::Name("CreateFileA".into()),
            ExportBinding {
                address: compat::ProviderAddress(0x1000_0000),
                provider: ProviderKind::InternalShim {
                    component: "win32/files".into(),
                },
                provider_symbol: ImportSymbol::Name("CreateFileA".into()),
                resolved_name: None,
            },
        );

        let resolved = audited_symbol_json(
            &Symbol::Name("CreateFileA".into()),
            None,
            registry.resolve("KERNEL32.DLL", &ImportSymbol::Name("CreateFileA".into())),
        );
        assert!(resolved.contains("\"resolution\":\"resolved\""));
        assert!(resolved.contains("\"provider_class\":\"internal-shim\""));
        assert!(resolved.contains("\"provider_component\":\"win32/files\""));

        let missing_symbol = audited_symbol_json(
            &Symbol::Name("CreateFileW".into()),
            None,
            registry.resolve("KERNEL32.DLL", &ImportSymbol::Name("CreateFileW".into())),
        );
        assert!(missing_symbol.contains("\"reason\":\"symbol_not_registered\""));

        let missing_module = audited_symbol_json(
            &Symbol::Ordinal(5300),
            None,
            registry.resolve("MFC42.DLL", &ImportSymbol::Ordinal(5300)),
        );
        assert!(missing_module.contains("\"reason\":\"module_not_registered\""));
        assert!(missing_module.contains("\"ordinal\":5300"));
    }

    #[test]
    fn preserves_ordinal_imports_as_ordinals() {
        let value = json_symbol(&Symbol::Ordinal(5300), None);
        assert!(value.contains("\"kind\":\"ordinal\""));
        assert!(value.contains("\"ordinal\":5300"));
        assert!(value.contains("\"display\":\"#5300\""));
        assert!(!value.contains("resolved_name"));
    }

    #[test]
    fn emits_resolved_export_name_without_discarding_ordinal() {
        let value = json_symbol(
            &Symbol::Ordinal(42),
            Some(&ExportResolution::Named("ExampleExport".into())),
        );
        assert!(value.contains("\"ordinal\":42"));
        assert!(value.contains("\"resolved_name\":\"ExampleExport\""));
    }

    #[test]
    fn classifies_graphics_and_runtime_modules() {
        assert_eq!(subsystem("DDRAW.dll").0, "graphics");
        assert_eq!(subsystem("MFC42.DLL").0, "framework");
        assert_eq!(subsystem("MSVCRT.dll").0, "runtime");
        assert_eq!(subsystem("KERNEL32.dll").0, "win32-core");
    }

    #[test]
    fn json_escaping_handles_quotes_and_control_characters() {
        assert_eq!(esc("a\"b\\c\n"), "a\\\"b\\\\c\\n");
    }
