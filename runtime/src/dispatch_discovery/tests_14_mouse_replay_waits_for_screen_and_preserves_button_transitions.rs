
    #[test]
    fn mouse_replay_waits_for_screen_and_preserves_button_transitions() {
        let mut io = MenuTestIo {
            bytes: vec![0u8; 0x004f_3df0],
        };
        io.bytes[0x004f_3d80..0x004f_3d84].copy_from_slice(&0x004e_dc58u32.to_le_bytes());
        io.bytes[0x004f_3dec] = 1;
        let mut device = DinputDevice::default();
        let mut state = [0; 16];
        let replay = "27,-124,0@0x004edc58;0,0,1@0x004edc58;0,0,0@0x004edc58";

        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(device.mouse_replay_step, 0);
        assert_eq!(state, [0; 16]);

        io.bytes[0x004f_3dec] = 0;
        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(&state[..4], &27i32.to_le_bytes());
        assert_eq!(&state[4..8], &(-124i32).to_le_bytes());
        assert_eq!(state[12], 0);
        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(state[12], 0x80);
        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(state, [0; 16]);
    }

    #[test]
    fn scheduled_command_waits_for_target_screen_and_pending_events() {
        let mut bytes = vec![0u8; 0x004f_3df0];
        bytes[0x004f_3d70..0x004f_3d74].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x004f_3dec..0x004f_3df0].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x004f_3d84..0x004f_3d88].copy_from_slice(&0x004f_3e48u32.to_le_bytes());
        let mut io = MenuTestIo { bytes };

        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.injected_commands.push_back(InjectedCommand {
            command_id: 0x9c55,
            after_screen_object: Some(0x004f_3e70),
        });

        assert!(!enqueue_next_injected_command(&mut crt, &io).unwrap());
        assert!(crt.message_queue.is_empty());
        assert_eq!(crt.injected_commands.len(), 1);

        io.bytes[0x004f_3dec..0x004f_3df0].copy_from_slice(&0u32.to_le_bytes());
        assert!(!enqueue_next_injected_command(&mut crt, &io).unwrap());
        assert!(crt.message_queue.is_empty());

        io.bytes[0x004f_3d84..0x004f_3d88].copy_from_slice(&0x004f_3e70u32.to_le_bytes());
        assert!(enqueue_next_injected_command(&mut crt, &io).unwrap());
        assert_eq!(crt.injected_commands.len(), 0);
        let message = crt.message_queue.pop_front().unwrap();
        assert_eq!(message.hwnd, hwnd);
        assert_eq!(message.message, 0x0111);
        assert_eq!(message.wparam, 0x9c55);
    }

    #[test]
    fn classic_menu_popup_uses_second_word_as_first_label_character() {
        let mut bytes = vec![0, 0, 0, 0]; // MENUITEMTEMPLATEHEADER
        append_menu_item(&mut bytes, MF_POPUP as u16, b'&' as u16, "Game");
        append_menu_item(&mut bytes, MF_END as u16, 0x68, "&Start");
        append_menu_item(
            &mut bytes,
            (MF_POPUP | MF_END) as u16,
            b'C' as u16,
            "ampaigns",
        );
        append_menu_item(&mut bytes, MF_END as u16, 0x9c55, "C1: Island Storm");

        let io = MenuTestIo { bytes };
        let mut cursor = 4;
        let mut menus = BTreeMap::new();
        let mut next_handle = 0x7000_0000;
        let items = parse_menu_level(
            &io,
            &mut cursor,
            io.bytes.len() as u32,
            &mut menus,
            &mut next_handle,
            0,
        )
        .unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, u32::MAX);
        assert_eq!(items[0].text, "&Game");
        let game = menus.get(&items[0].submenu.unwrap()).unwrap();
        assert_eq!(game.items[0].id, 0x68);
        assert_eq!(game.items[0].text, "&Start");

        assert_eq!(items[1].id, u32::MAX);
        assert_eq!(items[1].text, "Campaigns");
        let campaigns = menus.get(&items[1].submenu.unwrap()).unwrap();
        assert_eq!(campaigns.items[0].id, 0x9c55);
        assert_eq!(campaigns.items[0].text, "C1: Island Storm");
    }

    #[test]
    fn bootstrap_crt_provider_is_registered_under_exact_import_identity() {
        let registry = registry();
        let binding = registry
            .resolve_iat_target(&identity(), 0x7ffe_0000)
            .unwrap();
        assert_eq!(binding.address, GuestFunctionAddress(0x7ffe_0000));
        assert_eq!(
            binding.convention,
            CallingConvention::Cdecl { argument_count: 1 }
        );
    }

    #[test]
    fn unresolved_or_raw_on_disk_iat_values_are_rejected() {
        let registry = registry();
        assert!(matches!(
            registry.resolve_iat_target(&identity(), 0x000d_88a6),
            Err(DispatchError::IatTargetMismatch { .. })
        ));
        assert!(matches!(
            registry.resolve_iat_target(
                &ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("__set_app_type".into())),
                0x7ffe_0000
            ),
            Err(DispatchError::ProviderNotRegistered(_))
        ));
        assert_eq!(
            registry.resolve_iat_target(&identity(), 0),
            Err(DispatchError::NullIatTarget)
        );
    }

    #[test]
    fn cdecl_provider_reads_argument_and_updates_crt_state() {
        let registry = registry();
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x004c_6175,
            ecx: 0,
            argument_base: 0,
            arguments: vec![2],
        };
        assert_eq!(
            registry.invoke(&identity(), 0x7ffe_0000, &frame, &mut crt),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(crt.app_type, Some(CrtAppType::Gui));
    }

    #[test]
    fn provider_rejects_wrong_argument_count_and_invalid_app_type() {
        let registry = registry();
        let mut crt = CrtState::default();
        let no_args = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![],
        };
        assert!(matches!(
            registry.invoke(&identity(), 0x7ffe_0000, &no_args, &mut crt),
            Err(DispatchError::ArgumentCount { .. })
        ));
        let invalid = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![3],
        };
        assert!(matches!(
            registry.invoke(&identity(), 0x7ffe_0000, &invalid, &mut crt),
            Err(DispatchError::InvalidArgument { .. })
        ));
        assert_eq!(crt.app_type, None);
    }

    #[test]
    fn crt_mode_accessors_return_distinct_guest_storage_pointers() {
        let registry = registry();
        let mut crt = CrtState::default();
        let fmode = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__fmode".into()));
        let commode = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__commode".into()));
        let empty = |return_address| GuestCallFrame {
            return_address,
            ecx: 0,
            argument_base: 0,
            arguments: vec![],
        };

        assert_eq!(
            registry.invoke(&fmode, 0x7ffe_0004, &empty(0x1000), &mut crt),
            Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS))
        );
        assert_eq!(
            registry.invoke(&commode, 0x7ffe_0008, &empty(0x1004), &mut crt),
            Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS))
        );
        assert_ne!(CRT_FMODE_GUEST_ADDRESS, CRT_COMMODE_GUEST_ADDRESS);

        let with_argument = GuestCallFrame {
            return_address: 0x1008,
            ecx: 0,
            argument_base: 0,
            arguments: vec![1],
        };
        assert!(matches!(
            registry.invoke(&fmode, 0x7ffe_0004, &with_argument, &mut crt),
            Err(DispatchError::ArgumentCount {
                expected: 0,
                actual: 1
            })
        ));
    }

    #[test]
    fn crt_adjust_fdiv_is_bound_as_data_not_a_callable_provider() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_adjust_fdiv".into()));
        assert_eq!(
            registry.target_address(&identity),
            Some(CRT_ADJUST_FDIV_GUEST_ADDRESS)
        );
        assert!(matches!(
            registry.resolve_iat_target(&identity, CRT_ADJUST_FDIV_GUEST_ADDRESS),
            Err(DispatchError::ProviderNotRegistered(_))
        ));
    }

    #[test]
    fn crt_user_math_error_setter_records_guest_callback_pointer() {
        let registry = registry();
        let identity =
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__setusermatherr".into()));
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x0047_2d30],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_000c, &frame, &mut crt),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(crt.user_math_error_handler, Some(0x0047_2d30));
    }

    #[test]
    fn controlfp_applies_precision_mask_and_preserves_denormal_mask() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_controlfp".into()));
        let mut crt = CrtState::default();
        assert_eq!(crt.fp_control_word, 0x0009_001f);

        // Retail wrapper pushes 0x30000 then 0x10000, so cdecl receives
        // new=0x10000 and mask=0x30000.
        let frame = GuestCallFrame {
            return_address: 0x004c_635f,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x0001_0000, 0x0003_0000],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_0010, &frame, &mut crt),
            Ok(ProviderReturn::U32(0x0009_001f))
        );
        assert_eq!(crt.fp_control_word, 0x0009_001f);

        // The denormal exception mask is excluded even if the caller asks
        // to modify it; unrelated control-word bits must remain unchanged.
        let denormal = GuestCallFrame {
            return_address: 0x1004,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0, 0x0008_0000],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_0010, &denormal, &mut crt),
            Ok(ProviderReturn::U32(0x0009_001f))
        );
    }

    struct ComTestIo {
        bytes: Vec<u8>,
    }

    impl ComTestIo {
        fn new() -> Self {
            Self {
                bytes: vec![0; 0x400],
            }
        }

        fn put_guid(&mut self, address: u32, guid: [u8; 16]) {
            self.bytes[address as usize..address as usize + 16].copy_from_slice(&guid);
        }
    }

    impl GuestIo for ComTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let bytes = self.read_bytes(address, 4)?;
            Ok(u32::from_le_bytes(bytes.try_into().expect("four bytes")))
        }

        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }

        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let start = address as usize;
            let end = start.checked_add(bytes.len()).ok_or("write overflow")?;
            let target = self.bytes.get_mut(start..end).ok_or("write out of range")?;
            target.copy_from_slice(bytes);
            Ok(())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let start = address as usize;
            let end = start.checked_add(length).ok_or("read overflow")?;
            self.bytes
                .get(start..end)
                .map(|slice| slice.to_vec())
                .ok_or_else(|| "read out of range".into())
        }

        fn allocate(&mut self, _size: u32) -> Result<u32, String> {
            Err("allocation is not supported by this fixture".into())
        }

        fn allocate_aligned(&mut self, _size: u32, _alignment: u32) -> Result<u32, String> {
            Err("allocation is not supported by this fixture".into())
        }

        fn free(&mut self, _address: u32) -> Result<(), String> {
            Err("free is not supported by this fixture".into())
        }

        fn allocation_size(&self, _address: u32) -> Result<u32, String> {
            Err("allocation size is not supported by this fixture".into())
        }
    }

    fn com_frame(arguments: Vec<u32>) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        }
    }

    #[test]
    fn ole32_initialization_tracks_s_ok_s_false_and_uninitialize() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ole32(&mut registry).unwrap();
        let mut state = CrtState::default();
        let mut io = ComTestIo::new();
        let init = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into()));
        let uninit = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoUninitialize".into()));

        assert_eq!(
            registry.invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![0]), &mut state, &mut io),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(state.com_init_count, 1);
        assert_eq!(
            registry.invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![0]), &mut state, &mut io),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(state.com_init_count, 2);
        assert_eq!(
            registry.invoke_with_io(
                &uninit,
                0x7ffe_0404,
                &com_frame(vec![]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(state.com_init_count, 1);
        assert_eq!(
            registry.invoke_with_io(
                &uninit,
                0x7ffe_0404,
                &com_frame(vec![]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(state.com_init_count, 0);
        assert_eq!(
            registry.invoke_with_io(
                &uninit,
                0x7ffe_0404,
                &com_frame(vec![]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(state.com_init_count, 0);
    }

    #[test]
    fn ole32_cocreateinstance_fails_closed_and_clears_output() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ole32(&mut registry).unwrap();
        let mut state = CrtState::default();
        let mut io = ComTestIo::new();
        // Retail Recoil requests CLSID Chat (F5) and IID IChat (F4).
        io.put_guid(
            0x100,
            [
                0xf5, 0xba, 0xd3, 0x4d, 0x79, 0x75, 0xd1, 0x11, 0xb1, 0xc6, 0x00, 0x60, 0x97, 0x17,
                0x65, 0x56,
            ],
        );
        io.put_guid(
            0x120,
            [
                0xf4, 0xba, 0xd3, 0x4d, 0x79, 0x75, 0xd1, 0x11, 0xb1, 0xc6, 0x00, 0x60, 0x97, 0x17,
                0x65, 0x56,
            ],
        );
        io.write_u32(0x140, 0xdead_beef).unwrap();
        let create =
            ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoCreateInstance".into()));
        let args = vec![0x100, 0, 1, 0x120, 0x140];

        assert_eq!(
            registry.invoke_with_io(
                &create,
                0x7ffe_0408,
                &com_frame(args.clone()),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::U32(0x8004_01f0))
        );
        assert_eq!(io.read_u32(0x140).unwrap(), 0);

        let init = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into()));
        registry
            .invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![0]), &mut state, &mut io)
            .unwrap();
        io.write_u32(0x140, 0xdead_beef).unwrap();
        assert_eq!(
            registry.invoke_with_io(&create, 0x7ffe_0408, &com_frame(args), &mut state, &mut io),
            Ok(ProviderReturn::U32(0x8004_0154))
        );
        assert_eq!(io.read_u32(0x140).unwrap(), 0);
    }

    #[test]
    fn ole32_rejects_invalid_reserved_pointer_and_null_output() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ole32(&mut registry).unwrap();
        let mut state = CrtState::default();
        let mut io = ComTestIo::new();
        let init = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into()));
        let create =
            ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoCreateInstance".into()));

        assert_eq!(
            registry.invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![1]), &mut state, &mut io),
            Ok(ProviderReturn::U32(0x8007_0057))
        );
        assert_eq!(state.com_init_count, 0);
        assert_eq!(
            registry.invoke_with_io(
                &create,
                0x7ffe_0408,
                &com_frame(vec![0x100, 0, 1, 0x120, 0]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::U32(0x8000_4003))
        );
    }
