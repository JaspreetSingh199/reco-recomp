
    #[test]
    fn startup_messages_include_process_and_nonclient_activation_before_focus() {
        let mut state = CrtState::default();
        let frame = 0x2000;
        state.window_proc.insert(frame, 0x0040_2000);
        state.window_style.insert(frame, 0x00cf_0000);
        state.window_visible.insert(frame, true);
        state.window_menu.insert(frame, 0x7200_0001);

        seed_synthetic_messages(&mut state);
        let messages = state
            .message_queue
            .iter()
            .map(|message| message.message)
            .collect::<Vec<_>>();
        assert_eq!(
            messages,
            [0x0018, 0x001c, 0x0086, 0x0006, 0x0007, 0x0005, 0x000f]
        );
    }

    #[test]
    fn winmm_time_get_time_uses_monotonic_guest_clock() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_winmm(&mut registry).unwrap();
        let identity = ImportIdentity::new("WINMM.dll", ImportSymbol::Name("timeGetTime".into()));
        let registration = registry.registration(&identity).unwrap();
        assert_eq!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 0 }
        );
        assert_eq!(
            registration.implementation,
            InternalProvider::WinmmTimeGetTime
        );
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        let mut state = CrtState::default();
        let first = registry
            .invoke(&identity, registration.address.0, &frame, &mut state)
            .unwrap();
        let second = registry
            .invoke(&identity, registration.address.0, &frame, &mut state)
            .unwrap();
        let (ProviderReturn::U32(first), ProviderReturn::U32(second)) = (first, second) else {
            panic!("timeGetTime must return DWORD values");
        };
        assert!(second >= first);
    }

    #[test]
    fn recoil_run_message_loop_imports_have_explicit_providers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();

        let expected = [
            (
                "KERNEL32.dll",
                "SetThreadPriority",
                InternalProvider::KernelSetThreadPriority,
            ),
            (
                "USER32.dll",
                "PeekMessageA",
                InternalProvider::UserPeekMessageA,
            ),
            (
                "USER32.dll",
                "WaitMessage",
                InternalProvider::UserWaitMessage,
            ),
            (
                "USER32.dll",
                "PostQuitMessage",
                InternalProvider::UserPostQuitMessage,
            ),
            (
                "USER32.dll",
                "GetMessageA",
                InternalProvider::UserGetMessageA,
            ),
            (
                "USER32.dll",
                "TranslateMessage",
                InternalProvider::UserTranslateMessage,
            ),
            (
                "USER32.dll",
                "DispatchMessageA",
                InternalProvider::UserDispatchMessageA,
            ),
        ];
        for (module, symbol, implementation) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(symbol.into()));
            let registration = registry
                .registration(&identity)
                .unwrap_or_else(|| panic!("missing Recoil Run provider: {module}!{symbol}"));
            assert_eq!(
                registration.implementation, implementation,
                "wrong Recoil Run provider for {module}!{symbol}"
            );
        }
    }

    #[test]
    fn crt_stat_resolves_windows_asset_paths_case_insensitively() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let asset_root = std::env::temp_dir().join(format!("recoil-case-path-{unique}"));
        let video_dir = asset_root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        let video_path = video_dir.join("intro_01.avi");
        std::fs::write(&video_path, b"retail-video").unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_stat".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let guest_path = b"D:\\video\\intro_01.avi\0";
        io.write_bytes(0x40, guest_path).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x40, 0x80],
        };
        let mut crt = CrtState::default();
        crt.asset_root = Some(asset_root.clone());

        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        let stat = io.read_bytes(0x80, 36).unwrap();
        assert_eq!(u16::from_le_bytes([stat[6], stat[7]]), 0x8000);
        assert_eq!(
            u32::from_le_bytes([stat[20], stat[21], stat[22], stat[23]]),
            b"retail-video".len() as u32
        );

        std::fs::remove_dir_all(asset_root).unwrap();
    }

    #[test]
    fn open_guest_path_reads_case_insensitive_retail_asset() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-case-open-{unique}"));
        let asset_root = root.join("assets");
        let temp_root = root.join("runtime");
        let video_dir = asset_root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("intro_01.avi"), b"retail-video").unwrap();

        let mut opened = open_guest_path_in_root(
            "D:\\video\\intro_01.avi",
            "rb",
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .unwrap();
        let mut contents = Vec::new();
        std::io::Read::read_to_end(&mut opened.file, &mut contents).unwrap();
        assert_eq!(contents, b"retail-video");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn archive_file_reader_supports_case_insensitive_open_and_end_relative_seek() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let asset_root = std::env::temp_dir().join(format!("recoil-archive-read-{unique}"));
        let archive_dir = asset_root.join("ZBD");
        std::fs::create_dir_all(&archive_dir).unwrap();
        let archive_path = archive_dir.join("zrdr.zbd");
        let archive_bytes: Vec<u8> = (0..64).map(|value| value as u8).collect();
        std::fs::write(&archive_path, &archive_bytes).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let create_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("CreateFileA".into()));
        let size_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetFileSize".into()));
        let seek_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("SetFilePointer".into()));
        let read_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("ReadFile".into()));
        let close_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("CloseHandle".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        let size_target = registry.target_address(&size_identity).unwrap();
        let seek_target = registry.target_address(&seek_identity).unwrap();
        let read_target = registry.target_address(&read_identity).unwrap();
        let close_target = registry.target_address(&close_identity).unwrap();

        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x40, b"C:\\zbd\\zrdr.zbd\0").unwrap();
        let mut crt = CrtState::default();
        crt.asset_root = Some(asset_root.clone());

        let create_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x40, 0x8000_0000, 1, 0, 3, 0x1000_0080, 0],
        };
        let handle = match registry
            .invoke_with_io(
                &create_identity,
                create_target,
                &create_frame,
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("unexpected CreateFileA result: {other:?}"),
        };
        assert_ne!(handle, u32::MAX);

        let size_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, 0],
        };
        assert_eq!(
            registry
                .invoke_with_io(&size_identity, size_target, &size_frame, &mut crt, &mut io,)
                .unwrap(),
            ProviderReturn::U32(archive_bytes.len() as u32)
        );

        let seek_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, (-8i32) as u32, 0, 2],
        };
        assert_eq!(
            registry
                .invoke_with_io(&seek_identity, seek_target, &seek_frame, &mut crt, &mut io,)
                .unwrap(),
            ProviderReturn::U32((archive_bytes.len() - 8) as u32)
        );

        let read_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, 0x80, 8, 0x90, 0],
        };
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &read_frame, &mut crt, &mut io,)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(io.read_u32(0x90).unwrap(), 8);
        assert_eq!(
            io.read_bytes(0x80, 8).unwrap(),
            archive_bytes[archive_bytes.len() - 8..]
        );

        let close_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle],
        };
        assert_eq!(
            registry
                .invoke_with_io(
                    &close_identity,
                    close_target,
                    &close_frame,
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );

        std::fs::remove_dir_all(asset_root).unwrap();
    }

    #[test]
    fn unregister_class_a_refuses_live_windows_then_removes_class() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("UnregisterClassA".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x1_0020],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x10000, b"RecoilClass\0").unwrap();
        let mut crt = CrtState::default();
        crt.window_classes.insert(
            "RecoilClass".into(),
            WindowClass {
                atom: 0xc001,
                wnd_proc: 0x0040_1000,
                instance: 0x0040_0000,
                cursor: 0,
                icon: 0,
                background: 0,
                style: 0,
            },
        );
        crt.window_class.insert(0x7000_0000, "RecoilClass".into());
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x10000, 0x0040_0000],
        };

        let live_result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(live_result, ProviderReturn::U32(0));
        assert!(crt.window_classes.contains_key("RecoilClass"));

        crt.window_class.remove(&0x7000_0000);
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(1));
        assert!(!crt.window_classes.contains_key("RecoilClass"));
    }

    #[test]
    fn exit_process_reports_guest_exit_code_without_exiting_host() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("ExitProcess".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x100],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x1234],
        };

        let mut crt = CrtState::default();
        let error = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap_err();
        assert_eq!(error, DispatchError::GuestProcessExit { exit_code: 0x1234 });
    }
