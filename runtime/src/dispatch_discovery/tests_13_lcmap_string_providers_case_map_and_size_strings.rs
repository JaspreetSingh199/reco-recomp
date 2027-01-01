
    #[test]
    fn lcmap_string_providers_case_map_and_size_strings() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let ansi = identity("LCMapStringA");
        let wide = identity("LCMapStringW");
        let ansi_target = registry.target_address(&ansi).unwrap();
        let wide_target = registry.target_address(&wide).unwrap();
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
        io.write_bytes(0x80, b"AbC\0").unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0x100, 0x80, u32::MAX, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0x100, 0x80, u32::MAX, 0x100, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x100, 4).unwrap(), b"abc\0");
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0x200, 0x100, 3, 0x140, 2]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 122);
        io.write_bytes(0x180, &[b'A', 0, b'b', 0, 0, 0]).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide,
                    wide_target,
                    &frame(vec![0, 0x200, 0x180, u32::MAX, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide,
                    wide_target,
                    &frame(vec![0, 0x200, 0x180, u32::MAX, 0x200, 3]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            io.read_bytes(0x200, 6).unwrap(),
            vec![b'A', 0, b'B', 0, 0, 0]
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0, 0x80, 4, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
        // CP1252 sharp-s must not expand in the legacy CRT case table.
        io.write_bytes(0x180, &[0xdf, 0, b'a', 0]).unwrap();
        assert_eq!(registry.invoke_with_io(&wide, wide_target,
            &frame(vec![0, 0x200, 0x180, 2, 0x200, 2]), &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(2));
        assert_eq!(io.read_bytes(0x200, 4).unwrap(), vec![0xdf, 0, b'A', 0]);

    }

    #[test]
    fn registered_window_messages_and_clipboard_formats_are_stable() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let message = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("RegisterWindowMessageA".into()),
        );
        let clipboard = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("RegisterClipboardFormatA".into()),
        );
        let message_target = registry.target_address(&message).unwrap();
        let clipboard_target = registry.target_address(&clipboard).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x80, b"AfxWndProc\\0").unwrap();
        io.write_bytes(0xa0, b"AfxSendMsg\\0").unwrap();
        io.write_bytes(0xc0, b"Rich Text Format\\0").unwrap();
        let mut crt = CrtState::default();
        let call = |pointer| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![pointer],
        };
        let first = registry
            .invoke_with_io(&message, message_target, &call(0x80), &mut crt, &mut io)
            .unwrap();
        let same = registry
            .invoke_with_io(&message, message_target, &call(0x80), &mut crt, &mut io)
            .unwrap();
        let second = registry
            .invoke_with_io(&message, message_target, &call(0xa0), &mut crt, &mut io)
            .unwrap();
        assert_eq!(first, same);
        assert_eq!(first, ProviderReturn::U32(0xc000));
        assert_eq!(second, ProviderReturn::U32(0xc001));

        let format = registry
            .invoke_with_io(&clipboard, clipboard_target, &call(0xc0), &mut crt, &mut io)
            .unwrap();
        assert_eq!(format, ProviderReturn::U32(0xc000));
    }

    #[test]
    fn mfc_system_colors_and_desktop_dc_are_available() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let color = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSysColor".into()));
        let brush =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSysColorBrush".into()));
        let get_dc = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetDC".into()));
        let get_caps = ImportIdentity::new("GDI32.dll", ImportSymbol::Name("GetDeviceCaps".into()));
        let release_dc = ImportIdentity::new("USER32.dll", ImportSymbol::Name("ReleaseDC".into()));
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        assert_eq!(
            registry
                .invoke(
                    &color,
                    registry.target_address(&color).unwrap(),
                    &frame(vec![15]),
                    &mut crt
                )
                .unwrap(),
            ProviderReturn::U32(0x00c0_c0c0)
        );
        let brush_handle = match registry
            .invoke(
                &brush,
                registry.target_address(&brush).unwrap(),
                &frame(vec![15]),
                &mut crt,
            )
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("unexpected brush result: {other:?}"),
        };
        assert_eq!(
            crt.gdi_objects.get(&brush_handle),
            Some(&GdiObject::Brush(0x00c0_c0c0))
        );

        let hdc = match registry
            .invoke(
                &get_dc,
                registry.target_address(&get_dc).unwrap(),
                &frame(vec![0]),
                &mut crt,
            )
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("unexpected GetDC result: {other:?}"),
        };
        assert_ne!(hdc, 0);
        assert!(matches!(
            crt.gdi_objects.get(&hdc),
            Some(GdiObject::Dc(GdiDc {
                hwnd: 0,
                is_window_dc: true,
                ..
            }))
        ));
        assert_eq!(
            registry
                .invoke(
                    &get_caps,
                    registry.target_address(&get_caps).unwrap(),
                    &frame(vec![hdc, 88]),
                    &mut crt
                )
                .unwrap(),
            ProviderReturn::U32(96)
        );
        assert_eq!(
            registry
                .invoke(
                    &release_dc,
                    registry.target_address(&release_dc).unwrap(),
                    &frame(vec![0, hdc]),
                    &mut crt
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(!crt.gdi_objects.contains_key(&hdc));
        let release = |crt: &mut CrtState, hwnd, hdc| {
            registry.invoke(&release_dc, registry.target_address(&release_dc).unwrap(),
                &frame(vec![hwnd, hdc]), crt).unwrap()
        };
        assert_eq!(release(&mut crt, 0, hdc), ProviderReturn::U32(0)); // stale
        assert_eq!(release(&mut crt, 0, brush_handle), ProviderReturn::U32(0));
        assert!(crt.gdi_objects.contains_key(&brush_handle));
        let desktop_dc = match registry.invoke(&get_dc, registry.target_address(&get_dc).unwrap(),
            &frame(vec![DESKTOP_WINDOW_HANDLE]), &mut crt).unwrap() {
            ProviderReturn::U32(handle) if handle != 0 => handle,
            other => panic!("unexpected desktop DC: {other:?}"),
        };
        assert_eq!(release(&mut crt, 0, desktop_dc), ProviderReturn::U32(0));
        assert!(crt.gdi_objects.contains_key(&desktop_dc));
        assert!(!gdi_delete_dc(&mut crt, desktop_dc));
        assert_eq!(release(&mut crt, DESKTOP_WINDOW_HANDLE, desktop_dc), ProviderReturn::U32(1));
        let memory_dc = gdi_next_handle(&mut crt);
        crt.gdi_objects.insert(memory_dc, GdiObject::Dc(GdiDc {
            bitmap:0, hwnd:0, is_window_dc:false, font:0, text_color:0, bk_color:0, bk_mode:2,
        }));
        assert_eq!(release(&mut crt, 0, memory_dc), ProviderReturn::U32(0));
        assert!(gdi_delete_dc(&mut crt, memory_dc));

    }

    struct MenuTestIo {
        bytes: Vec<u8>,
    }

    impl GuestIo for MenuTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let bytes = self.read_bytes(address, 4)?;
            Ok(u32::from_le_bytes(
                bytes.try_into().expect("four-byte read"),
            ))
        }

        fn write_u32(&mut self, _address: u32, _value: u32) -> Result<(), String> {
            Err("menu test memory is read-only".into())
        }

        fn write_bytes(&mut self, _address: u32, _bytes: &[u8]) -> Result<(), String> {
            Err("menu test memory is read-only".into())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let start = address as usize;
            let end = start
                .checked_add(length)
                .ok_or_else(|| "menu test read overflow".to_string())?;
            self.bytes
                .get(start..end)
                .map(|bytes| bytes.to_vec())
                .ok_or_else(|| "menu test read outside fixture".into())
        }

        fn allocate(&mut self, _size: u32) -> Result<u32, String> {
            Err("menu test memory is read-only".into())
        }

        fn allocate_aligned(&mut self, _size: u32, _alignment: u32) -> Result<u32, String> {
            Err("menu test memory is read-only".into())
        }

        fn free(&mut self, _address: u32) -> Result<(), String> {
            Err("menu test memory is read-only".into())
        }

        fn allocation_size(&self, _address: u32) -> Result<u32, String> {
            Err("menu test memory is read-only".into())
        }
    }

    fn append_menu_word(bytes: &mut Vec<u8>, value: u16) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn append_menu_item(bytes: &mut Vec<u8>, flags: u16, id: u16, text: &str) {
        append_menu_word(bytes, flags);
        append_menu_word(bytes, id);
        for unit in text.encode_utf16() {
            append_menu_word(bytes, unit);
        }
        append_menu_word(bytes, 0);
    }

    #[test]
    fn find_window_a_matches_registered_top_level_class() {
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.window_class.insert(hwnd, "recoilclass".into());
        crt.window_text.insert(hwnd, "recoil".into());

        let mut bytes = vec![0u8; 0x1_0140];
        bytes[0x1_0100..0x1_010c].copy_from_slice(b"RecoilClass\0");
        let io = MenuTestIo { bytes };

        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0), Ok(hwnd));
        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0120), Ok(0));
    }

    #[test]
    fn find_window_a_honors_title_and_ignores_child_windows() {
        let mut crt = CrtState::default();
        let main = 0x7000_0000;
        let child = 0x7000_0004;
        crt.window_proc.insert(main, 0x0040_1000);
        crt.window_proc.insert(child, 0x0040_2000);
        crt.window_class.insert(main, "recoilclass".into());
        crt.window_class.insert(child, "recoilclass".into());
        crt.window_text.insert(main, "Recoil".into());
        crt.window_text.insert(child, "Recoil".into());
        crt.window_parent.insert(child, main);
        crt.window_style.insert(child, 0x4000_0000); // WS_CHILD
        let owned = 0x7000_0008;
        crt.window_proc.insert(owned, 0x0040_3000);
        crt.window_class.insert(owned, "recoilclass".into());
        crt.window_text.insert(owned, "Owned".into());
        crt.window_parent.insert(owned, main); // owner, not WS_CHILD

        let mut bytes = vec![0u8; 0x1_0150];
        bytes[0x1_0100..0x1_010c].copy_from_slice(b"RECOILCLASS\0");
        bytes[0x1_0120..0x1_0127].copy_from_slice(b"recoil\0");
        bytes[0x1_0130..0x1_0136].copy_from_slice(b"other\0");
        bytes[0x1_0140..0x1_0146].copy_from_slice(b"owned\0");
        let io = MenuTestIo { bytes };

        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0120), Ok(main));
        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0130), Ok(0));
        assert_eq!(find_window_a(&crt, &io, 0, 0x1_0120), Ok(main));
        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0140), Ok(owned));
    }

    #[test]
    fn find_window_a_supports_registered_class_atoms() {
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.window_class.insert(hwnd, "recoilclass".into());
        crt.window_classes.insert(
            "recoilclass".into(),
            WindowClass {
                atom: 0xc001,
                wnd_proc: 0x0040_1000,
                instance: 0,
                cursor: 0,
                icon: 0,
                background: 0,
                style: 0,
            },
        );
        let io = MenuTestIo {
            bytes: vec![0; 0x140],
        };

        assert_eq!(find_window_a(&crt, &io, 0xc001, 0), Ok(hwnd));
        assert_eq!(find_window_a(&crt, &io, 0xc002, 0), Ok(0));
    }

    #[test]
    fn injected_command_sequence_parses_screen_gated_steps() {
        let commands = parse_injected_command_sequence("0x68,0x9c55@0x004f3e70,104").unwrap();
        assert_eq!(
            commands,
            VecDeque::from([
                InjectedCommand {
                    command_id: 0x68,
                    after_screen_object: None,
                },
                InjectedCommand {
                    command_id: 0x9c55,
                    after_screen_object: Some(0x004f_3e70),
                },
                InjectedCommand {
                    command_id: 104,
                    after_screen_object: None,
                },
            ])
        );
        assert!(parse_injected_command_sequence("0x68,,0x69").is_err());
        assert!(parse_injected_command_sequence("0x68@").is_err());
        assert!(parse_injected_command_sequence("0x68@0").is_err());
    }

    #[test]
    fn active_screen_object_requires_drained_queue_and_reads_top_stack_entry() {
        let mut bytes = vec![0u8; 0x004f_3df0];
        bytes[0x004f_3d70..0x004f_3d74].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x004f_3dec..0x004f_3df0].copy_from_slice(&0u32.to_le_bytes());
        bytes[0x004f_3d84..0x004f_3d88].copy_from_slice(&0x004f_3e70u32.to_le_bytes());
        let io = MenuTestIo { bytes };

        assert_eq!(active_screen_object(&io).unwrap(), Some(0x004f_3e70));
    }

    #[test]
    fn keyboard_replay_serializes_partial_buffer_reads() {
        let mut io = MenuTestIo {
            bytes: vec![0u8; 0x004f_3df0],
        };
        io.bytes[0x004f_3d80..0x004f_3d84].copy_from_slice(&0x004f_32c8u32.to_le_bytes());
        let replay = "0x13@0x004f32c8/0x46fa4b";
        assert!(replay_keyboard(replay, 0, 1, 16, 41, 0x46f6c3, &io)
            .unwrap()
            .is_empty());
        let press = replay_keyboard(replay, 0, 1, 16, 42, 0x46fa4b, &io).unwrap();
        let release = replay_keyboard(replay, 1, 1, 20, 43, 0x46f6c3, &io).unwrap();
        assert_eq!(
            press,
            [0x13, 0, 0, 0, 0x80, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            release,
            [0x13, 0, 0, 0, 0, 0, 0, 0, 43, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
        );
        assert!(replay_keyboard(replay, 2, 1, 16, 43, 0x46f6c3, &io)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn keyboard_replay_keeps_explicit_press_and_release_separate() {
        let mut io = MenuTestIo {
            bytes: vec![0u8; 0x004f_3df0],
        };
        io.bytes[0x004f_3d80..0x004f_3d84].copy_from_slice(&0x004f_32c8u32.to_le_bytes());
        let replay = "+0xc8@0x004f32c8/0x46fa4b;-0xc8@0x004f32c8/0x46f6c3";
        let press = replay_keyboard(replay, 0, 8, 16, 42, 0x46fa4b, &io).unwrap();
        assert_eq!(press.len(), 16);
        assert_eq!([press[0], press[4], press[12]], [0xc8, 0x80, 0]);
        let release = replay_keyboard(replay, 1, 8, 16, 43, 0x46f6c3, &io).unwrap();
        assert_eq!(release.len(), 16);
        assert_eq!([release[0], release[4], release[12]], [0xc8, 0, 1]);
    }
