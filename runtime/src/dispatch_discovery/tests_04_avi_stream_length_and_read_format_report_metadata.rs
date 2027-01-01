
    #[test]
    fn avi_stream_length_and_read_format_report_metadata() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-format-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("info.avi"), avi_test_fixture()).unwrap();
        std::fs::write(
            video_dir.join("signed.avi"),
            avi_test_fixture_with_video_length(0x8000_0001),
        )
        .unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let length_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamLength".into()));
        let length_target = registry.target_address(&length_identity).unwrap();
        let read_format_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamReadFormat".into()),
        );
        let read_format_target = registry.target_address(&read_format_identity).unwrap();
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

        let video_length = avi_test_length_frame(video_handle);
        assert_eq!(
            registry
                .invoke_with_io(&length_identity, length_target, &video_length, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(10)
        );
        let audio_length = avi_test_length_frame(audio_handle);
        assert_eq!(
            registry
                .invoke_with_io(&length_identity, length_target, &audio_length, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(44_100)
        );
        let invalid_length = avi_test_length_frame(0xdead_beef);
        assert_eq!(
            registry
                .invoke_with_io(&length_identity, length_target, &invalid_length, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );

        io.write_bytes(0x120, b"signed.avi\0").unwrap();
        io.write_u32(0x208, 0).unwrap();
        let signed_open = avi_test_open_frame(0x208, 0x120, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &signed_open, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let signed_handle = io.read_u32(0x208).unwrap();
        let signed_length = avi_test_length_frame(signed_handle);
        assert_eq!(
            registry
                .invoke_with_io(&length_identity, length_target, &signed_length, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0x8000_0001)
        );

        let video_format = avi_test_video_format();
        let audio_format = avi_test_audio_format();
        let video_required = video_format.len() as u32;
        let audio_required = audio_format.len() as u32;

        io.write_u32(0x340, 0).unwrap();
        let video_query = avi_test_read_format_frame(video_handle, 2, 0, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &video_query,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), video_required);

        io.write_u32(0x340, 0).unwrap();
        let audio_query = avi_test_read_format_frame(audio_handle, 5, 0, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &audio_query,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), audio_required);

        let sentinel = [0xcc; 64];
        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0).unwrap();
        let non_null_query = avi_test_read_format_frame(video_handle, 2, 0x400, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &non_null_query,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), video_required);
        assert_eq!(io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(), sentinel.as_slice());

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, video_required).unwrap();
        let video_read = avi_test_read_format_frame(video_handle, 2, 0x400, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &video_read,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), video_required);
        assert_eq!(
            io.read_bytes(0x400, video_format.len()).unwrap(),
            video_format
        );
        assert_eq!(
            io.read_bytes(
                0x400 + video_required,
                sentinel.len() - video_format.len()
            )
            .unwrap()
            .as_slice(),
            &sentinel[video_format.len()..]
        );

        io.write_bytes(0x500, &sentinel).unwrap();
        io.write_u32(0x340, sentinel.len() as u32).unwrap();
        let audio_read = avi_test_read_format_frame(audio_handle, 5, 0x500, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &audio_read,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), audio_required);
        assert_eq!(
            io.read_bytes(0x500, audio_format.len()).unwrap(),
            audio_format
        );
        assert_eq!(
            io.read_bytes(0x500 + audio_required, sentinel.len() - audio_format.len())
                .unwrap()
                .as_slice(),
            &sentinel[audio_format.len()..]
        );

        for handle in [video_handle, audio_handle, signed_handle] {
            let release = avi_test_release_frame(handle);
            assert_eq!(
                registry
                    .invoke_with_io(
                        &release_identity,
                        release_target,
                        &release,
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
    fn avi_stream_read_format_validates_inputs_without_unintended_writes() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-format-invalid-{unique}"));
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
        let length_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamLength".into()));
        let length_target = registry.target_address(&length_identity).unwrap();
        let read_format_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamReadFormat".into()),
        );
        let read_format_target = registry.target_address(&read_format_identity).unwrap();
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
        let video_format = avi_test_video_format();
        let required = video_format.len() as u32;
        let sentinel = [0x5a; 64];

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, required).unwrap();
        let invalid_handle = avi_test_read_format_frame(0xdead_beef, 2, 0x400, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &invalid_handle,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        assert_eq!(io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(), sentinel.as_slice());
        assert_eq!(io.read_u32(0x340).unwrap(), required);

        for position in [-1, 1, 12, i32::MAX] {
            let bad_position =
                avi_test_read_format_frame(handle, position, 0x400, 0x340);
            assert_eq!(
                registry
                    .invoke_with_io(
                        &read_format_identity,
                        read_format_target,
                        &bad_position,
                        &mut state,
                        &mut io
                    )
                    .unwrap(),
                ProviderReturn::U32(AVIERR_BADPARAM)
            );
            assert_eq!(io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(), sentinel.as_slice());
            assert_eq!(io.read_u32(0x340).unwrap(), required);
        }

        let null_size = avi_test_read_format_frame(handle, 2, 0x400, 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &null_size,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(), sentinel.as_slice());

        for requested in [1u32, required - 1] {
            io.write_bytes(0x400, &sentinel).unwrap();
            io.write_u32(0x340, requested).unwrap();
            let short_buffer = avi_test_read_format_frame(handle, 2, 0x400, 0x340);
            assert_eq!(
                registry
                    .invoke_with_io(
                        &read_format_identity,
                        read_format_target,
                        &short_buffer,
                        &mut state,
                        &mut io
                    )
                    .unwrap(),
                ProviderReturn::U32(AVIERR_BUFFERTOOSMALL)
            );
            assert_eq!(
                io.read_bytes(0x400, requested as usize).unwrap(),
                video_format[..requested as usize]
            );
            assert_eq!(
                io.read_bytes(0x400 + requested, sentinel.len() - requested as usize)
                    .unwrap()
                    .as_slice(),
                &sentinel[requested as usize..]
            );
            assert_eq!(io.read_u32(0x340).unwrap(), required);
        }

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, (-1i32) as u32).unwrap();
        let negative_size = avi_test_read_format_frame(handle, 2, 0x400, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &negative_size,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), required);
        assert_eq!(io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(), sentinel.as_slice());

        let release = avi_test_release_frame(handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let released_length = avi_test_length_frame(handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &length_identity,
                    length_target,
                    &released_length,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, required).unwrap();
        let released_format = avi_test_read_format_frame(handle, 2, 0x400, 0x340);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_format_identity,
                    read_format_target,
                    &released_format,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        assert_eq!(io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(), sentinel.as_slice());
        assert_eq!(io.read_u32(0x340).unwrap(), required);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn avi_empty_video_sample_reports_zero_bytes_and_one_frame_without_overwriting_input(){
        let file=crate::avi::OwnedAviFile::parse(avi_test_read_fixture_with_second_video(&[])).unwrap();
        let mut state=CrtState::default();
        let handle=state.avi.open_stream(file,0).unwrap();
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let identity=ImportIdentity::new("AVIFIL32.dll",ImportSymbol::Name("AVIStreamRead".into()));
        let target=registry.target_address(&identity).unwrap();
        let mut io=DdrawTestIo::new(0x1000);
        io.write_bytes(0x400,&[0xde,0xad,0xbe,0xef]).unwrap();
        let read=avi_test_read_frame(handle,3,1,0x400,4,0x340,0x344);
        assert_eq!(registry.invoke_with_io(&identity,target,&read,&mut state,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(io.read_u32(0x340).unwrap(),0);
        assert_eq!(io.read_u32(0x344).unwrap(),1);
        assert_eq!(io.read_bytes(0x400,4).unwrap(),[0xde,0xad,0xbe,0xef]);
        assert_eq!(state.msvfw.take_video_read(0x400,crate::vfw::fourcc(b"cvid")),Some(0));
    }
