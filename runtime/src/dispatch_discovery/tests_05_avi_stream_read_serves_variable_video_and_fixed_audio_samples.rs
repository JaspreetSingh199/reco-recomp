
    #[test]
    fn avi_stream_read_serves_variable_video_and_fixed_audio_samples() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-read-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("read.avi"), avi_test_read_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let read_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamRead".into()));
        let read_target = registry.target_address(&read_identity).unwrap();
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

        io.write_bytes(0x100, b"read.avi\0").unwrap();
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

        let sentinel = [0xcc; 64];
        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_first = avi_test_read_frame(video_handle, 2, 1, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &video_first, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 3);
        assert_eq!(io.read_u32(0x344).unwrap(), 1);
        assert_eq!(io.read_bytes(0x400, 3).unwrap(), [0x10, 0x11, 0x12]);
        assert_eq!(
            io.read_bytes(0x403, sentinel.len() - 3).unwrap().as_slice(),
            &sentinel[3..]
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_second = avi_test_read_frame(video_handle, 3, 5, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &video_second, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 4);
        assert_eq!(io.read_u32(0x344).unwrap(), 1);
        assert_eq!(io.read_bytes(0x400, 4).unwrap(), [0x20, 0x21, 0x22, 0x23]);
        assert_eq!(
            io.read_bytes(0x404, sentinel.len() - 4).unwrap().as_slice(),
            &sentinel[4..]
        );

        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_query = avi_test_read_frame(video_handle, 2, 1, 0, 0, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &video_query, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 3);
        assert_eq!(io.read_u32(0x344).unwrap(), 1);

        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_convenient_query =
            avi_test_read_frame(video_handle, 2, -1, 0, 0, 0x340, 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &video_convenient_query,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 3);

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_convenient =
            avi_test_read_frame(video_handle, 2, -1, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &video_convenient,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 3);
        assert_eq!(io.read_u32(0x344).unwrap(), 1);
        assert_eq!(io.read_bytes(0x400, 3).unwrap(), [0x10, 0x11, 0x12]);

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_short = avi_test_read_frame(video_handle, 2, 1, 0x400, 2, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &video_short, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BUFFERTOOSMALL)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_end = avi_test_read_frame(video_handle, 4, 1, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &video_end, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let video_zero = avi_test_read_frame(video_handle, 2, 0, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &video_zero, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_one = avi_test_read_frame(audio_handle, 5, 1, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &audio_one, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 4);
        assert_eq!(io.read_u32(0x344).unwrap(), 1);
        assert_eq!(
            io.read_bytes(0x400, 4).unwrap(),
            [0xa0, 0xa1, 0xa2, 0xa3]
        );
        assert_eq!(
            io.read_bytes(0x404, sentinel.len() - 4).unwrap().as_slice(),
            &sentinel[4..]
        );

        let audio_expected = [
            0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xb0, 0xb1, 0xb2, 0xb3,
        ];
        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_three = avi_test_read_frame(audio_handle, 5, 3, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &audio_three, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 12);
        assert_eq!(io.read_u32(0x344).unwrap(), 3);
        assert_eq!(
            io.read_bytes(0x400, audio_expected.len()).unwrap(),
            audio_expected
        );
        assert_eq!(
            io.read_bytes(0x400 + audio_expected.len() as u32, sentinel.len() - audio_expected.len())
                .unwrap()
                .as_slice(),
            &sentinel[audio_expected.len()..]
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_clamped = avi_test_read_frame(audio_handle, 6, 5, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &audio_clamped, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 12);
        assert_eq!(io.read_u32(0x344).unwrap(), 3);
        assert_eq!(
            io.read_bytes(0x400, 12).unwrap(),
            [
                0xa4, 0xa5, 0xa6, 0xa7, 0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7
            ]
        );

        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_query = avi_test_read_frame(audio_handle, 5, 2, 0, 0, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &audio_query, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 8);
        assert_eq!(io.read_u32(0x344).unwrap(), 2);

        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_convenient_query =
            avi_test_read_frame(audio_handle, 5, -1, 0, 8, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &audio_convenient_query,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 8);
        assert_eq!(io.read_u32(0x344).unwrap(), 2);

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_convenient =
            avi_test_read_frame(audio_handle, 5, -1, 0x400, 10, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &audio_convenient,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 8);
        assert_eq!(io.read_u32(0x344).unwrap(), 2);
        assert_eq!(
            io.read_bytes(0x400, 8).unwrap(),
            [0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7]
        );
        assert_eq!(
            io.read_bytes(0x408, sentinel.len() - 8).unwrap().as_slice(),
            &sentinel[8..]
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_short = avi_test_read_frame(audio_handle, 5, 3, 0x400, 10, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &audio_short, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 8);
        assert_eq!(io.read_u32(0x344).unwrap(), 2);
        assert_eq!(
            io.read_bytes(0x400, 8).unwrap(),
            [
                0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7
            ]
        );
        assert_eq!(
            io.read_bytes(0x408, sentinel.len() - 8).unwrap().as_slice(),
            &sentinel[8..]
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_short_partial =
            avi_test_read_frame(audio_handle, 5, 2, 0x400, 6, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &audio_short_partial,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 4);
        assert_eq!(io.read_u32(0x344).unwrap(), 1);
        assert_eq!(
            io.read_bytes(0x400, 4).unwrap(),
            [0xa0, 0xa1, 0xa2, 0xa3 ]
        );
        assert_eq!(
            io.read_bytes(0x404, sentinel.len() - 4).unwrap().as_slice(),
            &sentinel[4..]
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_end = avi_test_read_frame(audio_handle, 9, 2, 0x400, 64, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &audio_end, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        io.write_bytes(0x400, &sentinel).unwrap();
        io.write_u32(0x340, 0xdead_beef).unwrap();
        io.write_u32(0x344, 0xdead_beef).unwrap();
        let audio_tiny_convenient =
            avi_test_read_frame(audio_handle, 5, -1, 0x400, 2, 0x340, 0x344);
        assert_eq!(
            registry
                .invoke_with_io(
                    &read_identity,
                    read_target,
                    &audio_tiny_convenient,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BUFFERTOOSMALL)
        );
        assert_eq!(io.read_u32(0x340).unwrap(), 0);
        assert_eq!(io.read_u32(0x344).unwrap(), 0);
        assert_eq!(
            io.read_bytes(0x400, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        let audio_tiny_explicit=avi_test_read_frame(audio_handle,5,1,0x400,3,0x340,0x344);
        assert_eq!(registry.invoke_with_io(&read_identity,read_target,&audio_tiny_explicit,&mut state,&mut io).unwrap(),ProviderReturn::U32(AVIERR_BUFFERTOOSMALL));
        assert_eq!(io.read_u32(0x340).unwrap(),0);
        assert_eq!(io.read_u32(0x344).unwrap(),0);
        assert_eq!(io.read_bytes(0x400,sentinel.len()).unwrap(),sentinel);

        // Retail's count-less ring-buffer refill pads only the unread
        // tail with format-correct silence, including after end of stream.
        io.write_bytes(0x400,&sentinel).unwrap();
        assert_eq!(retail_movie_pcm_read(&mut state,&mut io,&[audio_handle,8,3,0x400,12,0,0]),Some(0));
        assert_eq!(io.read_bytes(0x400,12).unwrap(),[0xb4,0xb5,0xb6,0xb7,0,0,0,0,0,0,0,0]);
        assert_eq!(io.read_bytes(0x40c,sentinel.len()-12).unwrap().as_slice(),&sentinel[12..]);
        io.write_bytes(0x400,&sentinel).unwrap();
        assert_eq!(retail_movie_pcm_read(&mut state,&mut io,&[audio_handle,20,2,0x400,8,0,0]),Some(0));
        assert_eq!(io.read_bytes(0x400,8).unwrap(),[0;8]);
        assert_eq!(retail_movie_pcm_read(&mut state,&mut io,&[audio_handle,5,2,0x400,8,0x340,0]),None);
        assert_eq!(retail_movie_pcm_read(&mut state,&mut io,&[video_handle,2,1,0x400,4,0,0]),None);

        for handle in [video_handle, audio_handle] {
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
