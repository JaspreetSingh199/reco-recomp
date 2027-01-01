
    #[test]
    fn wide_and_multibyte_conversions_round_trip_bootstrap_strings() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let acp = identity("GetACP");
        let wide_to_ansi = identity("WideCharToMultiByte");
        let ansi_to_wide = identity("MultiByteToWideChar");
        let acp_target = registry.target_address(&acp).unwrap();
        let wide_target = registry.target_address(&wide_to_ansi).unwrap();
        let ansi_target = registry.target_address(&ansi_to_wide).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        assert_eq!(
            registry
                .invoke(&acp, acp_target, &frame(vec![]), &mut crt)
                .unwrap(),
            ProviderReturn::U32(1252)
        );
        io.write_bytes(0x80, b"A\0b\0\0\0").unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![0, 0, 0x80, u32::MAX, 0, 0, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![0, 0, 0x80, u32::MAX, 0x100, 3, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(io.read_bytes(0x100, 3).unwrap(), vec![b'A', b'b', 0]);
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![0, 0, 0x80, u32::MAX, 0x100, 2, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 122);
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![65001, 0, 0x80, u32::MAX, 0, 0, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![0, 0, 0x100, u32::MAX, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![0, 0, 0x100, u32::MAX, 0x180, 3]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            io.read_bytes(0x180, 6).unwrap(),
            vec![b'A', 0, b'b', 0, 0, 0]
        );
    }

    #[test]
    fn codepage_conversion_uses_cp1252_and_cp437_tables_and_reports_defaults() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let wide_to_ansi = identity("WideCharToMultiByte");
        let ansi_to_wide = identity("MultiByteToWideChar");
        let wide_target = registry.target_address(&wide_to_ansi).unwrap();
        let ansi_target = registry.target_address(&ansi_to_wide).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };

        // UTF-16: Euro, U+00E9, unrepresentable U+0100, NUL.
        let wide_source = [0x20acu16, 0x00e9, 0x0100, 0x0000];
        let mut wide_bytes = Vec::new();
        for unit in wide_source {
            wide_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        io.write_bytes(0x80, &wide_bytes).unwrap();
        io.write_bytes(0x60, b"!").unwrap();
        io.write_u32(0x200, 0).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![1252, 0, 0x80, 4, 0x100, 8, 0x60, 0x200]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x100, 4).unwrap(), vec![0x80, 0xe9, b'!', 0]);
        assert_eq!(io.read_u32(0x200).unwrap(), 1);

        // CP1252 undefined byte 0x81 round-trips through the private-use C1 value.
        io.write_bytes(0x120, &[0x80, 0xe9, 0x81, 0x00]).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![1252, 0, 0x120, 4, 0x180, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(
            io.read_bytes(0x180, 8).unwrap(),
            [0xac, 0x20, 0xe9, 0x00, 0x81, 0x00, 0x00, 0x00].to_vec()
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![1252, 0, 0x180, 4, 0x1c0, 8, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x1c0, 4).unwrap(), vec![0x80, 0xe9, 0x81, 0]);

        // CP437: 0x82 -> U+00E9, 0xA0 -> U+00E1, 0xFF -> U+00A0.
        io.write_bytes(0x140, &[0x82, 0xa0, 0xff, 0x00]).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![1, 0, 0x140, 4, 0x1e0, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(
            io.read_bytes(0x1e0, 8).unwrap(),
            [0xe9, 0x00, 0xe1, 0x00, 0xa0, 0x00, 0x00, 0x00].to_vec()
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![437, 0, 0x1e0, 4, 0x220, 8, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x220, 4).unwrap(), vec![0x82, 0xa0, 0xff, 0]);

        // Unsupported legacy code pages fail closed.
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![932, 0, 0x80, 4, 0x100, 8, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![932, 0, 0x120, 4, 0x180, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
    }

    #[test]
    fn standard_handle_providers_report_character_devices() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let get_std = identity("GetStdHandle");
        let set_std = identity("SetStdHandle");
        let get_type = identity("GetFileType");
        let set_count = identity("SetHandleCount");
        let get_std_target = registry.target_address(&get_std).unwrap();
        let set_std_target = registry.target_address(&set_std).unwrap();
        let get_type_target = registry.target_address(&get_type).unwrap();
        let set_count_target = registry.target_address(&set_count).unwrap();
        let mut crt = CrtState::default();
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let mut handles = Vec::new();
        for identifier in [0xffff_fff6u32, 0xffff_fff5, 0xffff_fff4] {
            let handle = match registry
                .invoke(&get_std, get_std_target, &frame(vec![identifier]), &mut crt)
                .unwrap()
            {
                ProviderReturn::U32(handle) if handle != u32::MAX => handle,
                other => panic!("unexpected GetStdHandle result: {other:?}"),
            };
            assert_eq!(
                registry
                    .invoke(&get_type, get_type_target, &frame(vec![handle]), &mut crt,)
                    .unwrap(),
                ProviderReturn::U32(2)
            );
            handles.push(handle);
        }
        assert_eq!(handles[0], handles[1].wrapping_sub(4));
        assert_eq!(
            registry
                .invoke(&get_std, get_std_target, &frame(vec![0x1234]), &mut crt,)
                .unwrap(),
            ProviderReturn::U32(u32::MAX)
        );
        assert_eq!(crt.last_error, 6);
        assert_eq!(
            registry
                .invoke(
                    &set_std,
                    set_std_target,
                    &frame(vec![0xffff_fff5, 0x2222]),
                    &mut crt,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            registry
                .invoke(
                    &get_std,
                    get_std_target,
                    &frame(vec![0xffff_fff5]),
                    &mut crt,
                )
                .unwrap(),
            ProviderReturn::U32(0x2222)
        );
        assert_eq!(
            registry
                .invoke(&get_type, get_type_target, &frame(vec![0x2222]), &mut crt,)
                .unwrap(),
            ProviderReturn::U32(2)
        );
        assert_eq!(
            registry
                .invoke(&set_count, set_count_target, &frame(vec![32]), &mut crt,)
                .unwrap(),
            ProviderReturn::U32(32)
        );
    }

    #[test]
    fn get_string_type_providers_classify_bootstrap_characters() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let wide = identity("GetStringTypeW");
        let ansi = identity("GetStringTypeA");
        let wide_target = registry.target_address(&wide).unwrap();
        let ansi_target = registry.target_address(&ansi).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let wide_text = "A1 !\n";
        let mut wide_bytes = Vec::new();
        for unit in wide_text.encode_utf16() {
            wide_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        wide_bytes.extend_from_slice(&[0, 0]);
        io.write_bytes(0x80, &wide_bytes).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide,
                    wide_target,
                    &frame(vec![1, 0x80, u32::MAX, 0x100]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        let wide_result = io
            .read_bytes(0x100, wide_text.encode_utf16().count() * 2 + 2)
            .unwrap();
        let words: Vec<u16> = wide_result
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        assert_eq!(words[0], 0x0381); // A: upper | xdigit | alpha | defined
        assert_eq!(words[1], 0x0284); // 1: digit | xdigit | defined
        assert_eq!(words[2], 0x0248); // space: space | blank | defined
        assert_eq!(words[3], 0x0210); // !: punct | defined
        assert_eq!(words[4], 0x0228); // newline: space | cntrl | defined
        io.write_bytes(0x180, b"A1 \0").unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0x0409, 1, 0x180, u32::MAX, 0x200]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            io.read_bytes(0x200, 8).unwrap(),
            vec![0x81, 0x03, 0x84, 0x02, 0x48, 0x02, 0x20, 0x02]
        );
    }
