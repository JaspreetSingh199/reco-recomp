
    #[test]
    fn avi_stream_open_rejects_malformed_files_and_missing_paths() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-invalid-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("broken.avi"), b"not an avi").unwrap();
        std::fs::write(video_dir.join("valid.avi"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"broken.avi\0").unwrap();
        io.write_u32(0x200, 0xdead_beef).unwrap();
        let broken_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &broken_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADFORMAT)
        );
        assert_eq!(io.read_u32(0x200).unwrap(), 0);
        assert!(state.avi.is_empty());

        io.write_bytes(0x140, b"missing.avi\0").unwrap();
        io.write_u32(0x208, 0xdead_beef).unwrap();
        let missing_frame = avi_test_open_frame(0x208, 0x140, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &missing_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_FILEOPEN)
        );
        assert_eq!(io.read_u32(0x208).unwrap(), 0);

        io.write_bytes(0x180, b"valid.avi\0").unwrap();
        let null_output_frame = avi_test_open_frame(0, 0x180, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &identity,
                    target,
                    &null_output_frame,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert!(state.avi.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn avi_stream_info_reports_video_and_audio_metadata() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-info-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("info.avi"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let info_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamInfoA".into()));
        let info_target = registry.target_address(&info_identity).unwrap();
        let release_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamRelease".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"info.avi\0").unwrap();
        io.write_u32(0x200, 0).unwrap();
        let video_open = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &video_open, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let video_handle = io.read_u32(0x200).unwrap();

        io.write_u32(0x204, 0).unwrap();
        let audio_open = avi_test_open_frame(0x204, 0x100, *b"auds", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &audio_open, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let audio_handle = io.read_u32(0x204).unwrap();
        assert_ne!(video_handle, audio_handle);

        let info_len = crate::avi::AVISTREAMINFOA_LEN;
        assert_eq!(info_len, 140);
        io.write_bytes(0x300, &[0xcc; crate::avi::AVISTREAMINFOA_LEN])
            .unwrap();
        let video_info_frame = avi_test_info_frame(video_handle, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &video_info_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let video_info = io.read_bytes(0x300, info_len).unwrap();
        assert_eq!(&video_info[0..4], b"vids");
        assert_eq!(&video_info[4..8], b"cvid");
        assert_eq!(avi_test_u32(&video_info, 8), 0x0001_0000);
        assert_eq!(&video_info[12..20], &[0,0,0,0,3,0,9,4]);
        assert_eq!(avi_test_u32(&video_info, 20), 1_001);
        assert_eq!(avi_test_u32(&video_info, 24), 30_000);
        assert_eq!(avi_test_u32(&video_info, 28), 2);
        assert_eq!(avi_test_u32(&video_info, 32), 10);
        assert_eq!(avi_test_u32(&video_info, 36), 2);
        assert_eq!(avi_test_u32(&video_info, 40), 230400);
        assert_eq!(avi_test_u32(&video_info, 44), 8500);
        assert_eq!(avi_test_u32(&video_info, 48), 0);
        assert_eq!(avi_test_u32(&video_info, 52), 0);
        assert_eq!(avi_test_u32(&video_info, 56), 0);
        assert_eq!(avi_test_u32(&video_info, 60), 320);
        assert_eq!(avi_test_u32(&video_info, 64), 240);
        assert!(video_info[68..].iter().all(|byte| *byte == 0));

        io.write_bytes(0x400, &[0xcc; crate::avi::AVISTREAMINFOA_LEN])
            .unwrap();
        let audio_info_frame = avi_test_info_frame(audio_handle, 0x400, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &audio_info_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let audio_info = io.read_bytes(0x400, info_len).unwrap();
        assert_eq!(&audio_info[0..4], b"auds");
        assert_eq!(&audio_info[4..8], b"PCM ");
        assert_eq!(avi_test_u32(&audio_info, 8), 1);
        assert_eq!(&audio_info[12..20], &[0,0,0,0,3,0,9,4]);
        assert_eq!(avi_test_u32(&audio_info, 20), 1);
        assert_eq!(avi_test_u32(&audio_info, 24), 22_050);
        assert_eq!(avi_test_u32(&audio_info, 28), 5);
        assert_eq!(avi_test_u32(&audio_info, 32), 44_100);
        assert_eq!(avi_test_u32(&audio_info, 36), 2);
        assert_eq!(avi_test_u32(&audio_info, 40), 44108);
        assert_eq!(avi_test_u32(&audio_info, 44), 8500);
        assert_eq!(avi_test_u32(&audio_info, 48), 4);
        assert!(audio_info[52..68].iter().all(|byte| *byte == 0));
        assert!(audio_info[68..].iter().all(|byte| *byte == 0));

        io.write_bytes(0x500, &[0xcc; crate::avi::AVISTREAMINFOA_LEN + 8])
            .unwrap();
        let large_frame = avi_test_info_frame(video_handle, 0x500, (info_len + 8) as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &large_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_bytes(0x500, info_len).unwrap(), video_info);
        assert_eq!(io.read_bytes(0x500 + info_len as u32, 8).unwrap(), [0xcc; 8]);

        for handle in [video_handle, audio_handle] {
            let release_frame = avi_test_release_frame(handle);
            assert_eq!(
                registry
                    .invoke_with_io(
                        &release_identity,
                        release_target,
                        &release_frame,
                        &mut state,
                        &mut io
                    )
                    .unwrap(),
                ProviderReturn::U32(0)
            );
        }
        assert!(state.avi.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn avi_stream_info_rejects_invalid_inputs_without_partial_writes() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-info-invalid-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("info.avi"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let info_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamInfoA".into()));
        let info_target = registry.target_address(&info_identity).unwrap();
        let release_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamRelease".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"info.avi\0").unwrap();
        io.write_u32(0x200, 0).unwrap();
        let open_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &open_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let handle = io.read_u32(0x200).unwrap();

        let info_len = crate::avi::AVISTREAMINFOA_LEN;
        let sentinel = vec![0x5a; info_len + 16];
        io.write_bytes(0x300, &sentinel).unwrap();

        let invalid_handle = avi_test_info_frame(0xdead_beef, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &invalid_handle, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        assert_eq!(
            io.read_bytes(0x300, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        let null_output = avi_test_info_frame(handle, 0, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &null_output, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(
            io.read_bytes(0x300, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        for size in [0, (info_len - 1) as u32, u32::MAX] {
            let short_frame = avi_test_info_frame(handle, 0x300, size);
            assert_eq!(
                registry
                    .invoke_with_io(&info_identity, info_target, &short_frame, &mut state, &mut io)
                    .unwrap(),
                ProviderReturn::U32(AVIERR_BADSIZE)
            );
            assert_eq!(
                io.read_bytes(0x300, sentinel.len()).unwrap().as_slice(),
                sentinel.as_slice()
            );
        }

        let valid_frame = avi_test_info_frame(handle, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &valid_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_bytes(0x300, 4).unwrap(), b"vids");

        let release_frame = avi_test_release_frame(handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_frame,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let released_frame = avi_test_info_frame(handle, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &released_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        std::fs::remove_dir_all(root).unwrap();
    }
