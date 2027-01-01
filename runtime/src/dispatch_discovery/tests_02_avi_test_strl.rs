
    fn avi_test_strl(
        stream_type: &[u8; 4],
        codec: &[u8; 4],
        flags: u32,
        scale: u32,
        rate: u32,
        start: u32,
        length: u32,
        sample_size: u32,
        format: &[u8],
    ) -> Vec<u8> {
        let mut strh = vec![0u8; 64];
        strh[0..4].copy_from_slice(stream_type);
        strh[4..8].copy_from_slice(codec);
        strh[8..12].copy_from_slice(&flags.to_le_bytes());
        strh[12..14].copy_from_slice(&3u16.to_le_bytes());
        strh[14..16].copy_from_slice(&0x0409u16.to_le_bytes());
        strh[16..20].copy_from_slice(&2u32.to_le_bytes());
        let suggested:u32=if stream_type==b"auds"{44_108}else{230_400};
        strh[36..40].copy_from_slice(&suggested.to_le_bytes());
        strh[40..44].copy_from_slice(&8500u32.to_le_bytes());
        strh[20..24].copy_from_slice(&scale.to_le_bytes());
        strh[24..28].copy_from_slice(&rate.to_le_bytes());
        strh[28..32].copy_from_slice(&start.to_le_bytes());
        strh[32..36].copy_from_slice(&length.to_le_bytes());
        strh[44..48].copy_from_slice(&sample_size.to_le_bytes());
        let mut body = Vec::new();
        avi_test_push_chunk(&mut body, b"strh", &strh);
        avi_test_push_chunk(&mut body, b"strf", format);
        let mut list = Vec::new();
        list.extend_from_slice(b"strl");
        list.extend_from_slice(&body);
        let mut chunk = Vec::new();
        avi_test_push_chunk(&mut chunk, b"LIST", &list);
        chunk
    }

    fn avi_test_video_format() -> Vec<u8> {
        let mut video_format = vec![0u8; 44];
        video_format[0..4].copy_from_slice(&40u32.to_le_bytes());
        video_format[4..8].copy_from_slice(&320i32.to_le_bytes());
        video_format[8..12].copy_from_slice(&240i32.to_le_bytes());
        video_format[12..14].copy_from_slice(&1u16.to_le_bytes());
        video_format[14..16].copy_from_slice(&24u16.to_le_bytes());
        video_format[16..20].copy_from_slice(b"cvid");
        video_format[40..44].copy_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
        video_format
    }

    fn avi_test_audio_format() -> Vec<u8> {
        let mut audio_format = vec![0u8; 22];
        audio_format[0..2].copy_from_slice(&1u16.to_le_bytes());
        audio_format[2..4].copy_from_slice(&2u16.to_le_bytes());
        audio_format[4..8].copy_from_slice(&22_050u32.to_le_bytes());
        audio_format[8..12].copy_from_slice(&88_200u32.to_le_bytes());
        audio_format[12..14].copy_from_slice(&4u16.to_le_bytes());
        audio_format[14..16].copy_from_slice(&16u16.to_le_bytes());
        audio_format[16..18].copy_from_slice(&4u16.to_le_bytes());
        audio_format[18..22].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
        audio_format
    }

    fn avi_test_fixture() -> Vec<u8> {
        avi_test_fixture_with_video_length(10)
    }

    fn avi_test_fixture_with_video_length(video_length: u32) -> Vec<u8> {
        let mut avih = vec![0u8; 56];
        avih[0..4].copy_from_slice(&33_333u32.to_le_bytes());
        avih[16..20].copy_from_slice(&10u32.to_le_bytes());
        avih[24..28].copy_from_slice(&2u32.to_le_bytes());
        avih[32..36].copy_from_slice(&320u32.to_le_bytes());
        avih[36..40].copy_from_slice(&240u32.to_le_bytes());

        let video_format = avi_test_video_format();
        let audio_format = avi_test_audio_format();

        let mut hdrl_body = Vec::new();
        avi_test_push_chunk(&mut hdrl_body, b"avih", &avih);
        hdrl_body.extend_from_slice(&avi_test_strl(
            b"vids",
            b"cvid",
            0x0001_0000,
            1_001,
            30_000,
            2,
            video_length,
            0,
            &video_format,
        ));
        hdrl_body.extend_from_slice(&avi_test_strl(
            b"auds",
            b"PCM ",
            0x0000_0001,
            1,
            22_050,
            5,
            44_100,
            4,
            &audio_format,
        ));
        let mut hdrl = Vec::new();
        hdrl.extend_from_slice(b"hdrl");
        hdrl.extend_from_slice(&hdrl_body);
        let mut hdrl_chunk = Vec::new();
        avi_test_push_chunk(&mut hdrl_chunk, b"LIST", &hdrl);

        let mut movi = Vec::new();
        movi.extend_from_slice(b"movi");
        avi_test_push_chunk(&mut movi, b"00dc", b"V0");
        avi_test_push_chunk(
            &mut movi,
            b"01wb",
            &[0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7],
        );
        let mut movi_chunk = Vec::new();
        avi_test_push_chunk(&mut movi_chunk, b"LIST", &movi);

        let mut body = Vec::new();
        body.extend_from_slice(&hdrl_chunk);
        body.extend_from_slice(&movi_chunk);
        let mut file = Vec::new();
        file.extend_from_slice(b"RIFF");
        file.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        file.extend_from_slice(b"AVI ");
        file.extend_from_slice(&body);
        file
    }

    fn avi_test_read_fixture() -> Vec<u8> {
        avi_test_read_fixture_with_second_video(&[0x20, 0x21, 0x22, 0x23])
    }

    fn avi_test_read_fixture_with_second_video(second:&[u8]) -> Vec<u8> {
        let mut avih = vec![0u8; 56];
        avih[0..4].copy_from_slice(&33_333u32.to_le_bytes());
        avih[16..20].copy_from_slice(&4u32.to_le_bytes());
        avih[24..28].copy_from_slice(&2u32.to_le_bytes());
        avih[32..36].copy_from_slice(&320u32.to_le_bytes());
        avih[36..40].copy_from_slice(&240u32.to_le_bytes());

        let video_format = avi_test_video_format();
        let audio_format = avi_test_audio_format();
        let mut hdrl_body = Vec::new();
        avi_test_push_chunk(&mut hdrl_body, b"avih", &avih);
        hdrl_body.extend_from_slice(&avi_test_strl(
            b"vids",
            b"cvid",
            0x0001_0000,
            1,
            30,
            2,
            2,
            0,
            &video_format,
        ));
        hdrl_body.extend_from_slice(&avi_test_strl(
            b"auds",
            b"PCM ",
            0x0000_0001,
            1,
            22_050,
            5,
            4,
            4,
            &audio_format,
        ));
        let mut hdrl = Vec::new();
        hdrl.extend_from_slice(b"hdrl");
        hdrl.extend_from_slice(&hdrl_body);
        let mut hdrl_chunk = Vec::new();
        avi_test_push_chunk(&mut hdrl_chunk, b"LIST", &hdrl);

        let mut movi = Vec::new();
        movi.extend_from_slice(b"movi");
        avi_test_push_chunk(&mut movi, b"00dc", &[0x10, 0x11, 0x12]);
        avi_test_push_chunk(
            &mut movi,
            b"01wb",
            &[0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7],
        );
        avi_test_push_chunk(&mut movi, b"00dc", second);
        avi_test_push_chunk(
            &mut movi,
            b"01wb",
            &[0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7],
        );
        let mut movi_chunk = Vec::new();
        avi_test_push_chunk(&mut movi_chunk, b"LIST", &movi);

        let mut body = Vec::new();
        body.extend_from_slice(&hdrl_chunk);
        body.extend_from_slice(&movi_chunk);
        let mut file = Vec::new();
        file.extend_from_slice(b"RIFF");
        file.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        file.extend_from_slice(b"AVI ");
        file.extend_from_slice(&body);
        file
    }

    fn avi_test_open_frame(
        output: u32,
        path: u32,
        stream_type: [u8; 4],
        index: u32,
    ) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![
                output,
                path,
                u32::from_le_bytes(stream_type),
                index,
                0x10,
                0,
            ],
        }
    }

    fn avi_test_release_frame(handle: u32) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle],
        }
    }

    fn avi_test_info_frame(handle: u32, output: u32, size: u32) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, output, size],
        }
    }

    fn avi_test_length_frame(handle: u32) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle],
        }
    }

    fn avi_test_read_format_frame(
        handle: u32,
        position: i32,
        format: u32,
        size: u32,
    ) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, position as u32, format, size],
        }
    }

    fn avi_test_read_frame(
        handle: u32,
        start: i32,
        samples: i32,
        buffer: u32,
        buffer_size: i32,
        bytes_output: u32,
        samples_output: u32,
    ) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![
                handle,
                start as u32,
                samples as u32,
                buffer,
                buffer_size as u32,
                bytes_output,
                samples_output,
            ],
        }
    }

    fn avi_test_u32(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn avi_stream_open_selects_streams_and_release_cleans_handles() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-lifecycle-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("Intro_01.AvI"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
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

        io.write_bytes(0x100, b"intro_01.avi\0").unwrap();
        io.write_u32(0x200, 0xdead_beef).unwrap();
        let video_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &video_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let video_handle = io.read_u32(0x200).unwrap();
        assert_ne!(video_handle, 0);
        assert_eq!(state.avi.stream(video_handle).unwrap().stream_index(), 0);

        io.write_bytes(0x400, b"C:\\Recoil\\Video\\INTRO_01.AVI\0")
            .unwrap();
        io.write_u32(0x208, 0xdead_beef).unwrap();
        let audio_frame = avi_test_open_frame(0x208, 0x400, *b"auds", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &audio_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let audio_handle = io.read_u32(0x208).unwrap();
        assert_ne!(audio_handle, 0);
        assert_ne!(audio_handle, video_handle);
        assert_eq!(state.avi.stream(audio_handle).unwrap().stream_index(), 1);

        io.write_u32(0x210, 0xdead_beef).unwrap();
        let first_frame = avi_test_open_frame(0x210, 0x100, [0; 4], 7);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &first_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let first_handle = io.read_u32(0x210).unwrap();
        assert_eq!(state.avi.stream(first_handle).unwrap().stream_index(), 0);

        io.write_u32(0x218, 0xdead_beef).unwrap();
        let bad_index_frame = avi_test_open_frame(0x218, 0x100, *b"auds", 1);
        assert_eq!(
            registry
                .invoke_with_io(
                    &open_identity,
                    open_target,
                    &bad_index_frame,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(io.read_u32(0x218).unwrap(), 0);
        assert_eq!(state.avi.active_streams(), 3);

        let release_video = avi_test_release_frame(video_handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_video,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert!(state.avi.stream(video_handle).is_none());
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_video,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let invalid_release = avi_test_release_frame(0xdead_beef);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &invalid_release,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(state.avi.active_streams(), 2);
        assert!(state.avi.stream(audio_handle).is_some());
        assert!(state.avi.stream(first_handle).is_some());

        let release_audio = avi_test_release_frame(audio_handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_audio,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let release_first = avi_test_release_frame(first_handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_first,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert!(state.avi.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
