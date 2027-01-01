
    #[test]
    fn avi_idx1_rejects_malformed_offsets_duplicates_and_ambiguity() {
        let strls = standard_video_audio_strls();
        let hdrl = hdrl_list_chunk(&strls);
        let specs: [([u8; 4], &[u8]); 2] = [
            (*b"00dc", &b"V0"[..]),
            (*b"01wb", &b"A0"[..]),
        ];
        let (movi, offsets) = movi_with_offsets(&specs);
        let valid_entries: Vec<_> = specs
            .iter()
            .enumerate()
            .map(|(i, (id, data))| (*id, 0u32, offsets[i], data.len() as u32))
            .collect();

        let mut bad_idx = Vec::new();
        push_chunk(&mut bad_idx, b"idx1", &[0u8; 15]);
        assert_eq!(
            parse_samples(&avi_from_chunks(&[hdrl.clone(), movi.clone(), bad_idx])),
            Err(AviError::MalformedIdx1)
        );

        let valid_idx = idx1_chunk(&valid_entries);
        assert_eq!(
            parse_samples(&avi_from_chunks(&[
                hdrl.clone(),
                movi.clone(),
                valid_idx.clone(),
                valid_idx
            ])),
            Err(AviError::DuplicateIdx1)
        );

        let mut bad_offset = valid_entries.clone();
        bad_offset[0].2 += 1;
        let mut bad_id = valid_entries.clone();
        bad_id[0].0 = *b"01wb";
        let mut bad_size = valid_entries.clone();
        bad_size[0].3 += 1;

        for (entries, expected) in [
            (bad_offset, AviError::InvalidIndexOffset),
            (bad_id, AviError::MismatchedIndexEntry),
            (bad_size, AviError::MismatchedIndexEntry),
            (vec![valid_entries[0]], AviError::IndexEntryCountMismatch),
            (
                vec![valid_entries[0], valid_entries[0], valid_entries[1]],
                AviError::DuplicateIndexEntry,
            ),
            (
                vec![(*b"00dc", 0u32, u32::MAX, 1u32)],
                AviError::ArithmeticOverflow,
            ),
        ] {
            assert_eq!(
                parse_samples(&avi_from_chunks(&[
                    hdrl.clone(),
                    movi.clone(),
                    idx1_chunk(&entries)
                ])),
                Err(expected)
            );
        }

        let hdrl_half = hdrl_list_chunk(&strls);
        let movi_start = RIFF_HEADER_LEN + hdrl_half.len() + CHUNK_HEADER_LEN;
        let mut ambiguous_movi = Vec::new();
        ambiguous_movi.extend_from_slice(b"movi");
        push_chunk(&mut ambiguous_movi, b"00dc", b"V0");
        let junk_payload = movi_start - 18;
        push_chunk(&mut ambiguous_movi, b"JUNK", &vec![0u8; junk_payload]);
        push_chunk(&mut ambiguous_movi, b"00dc", b"V1");
        let mut ambiguous_chunk = Vec::new();
        push_chunk(&mut ambiguous_chunk, b"LIST", &ambiguous_movi);
        let first_child_absolute = (movi_start + 4) as u32;
        let entries = [
            (*b"00dc", 0u32, first_child_absolute, 2u32),
            (*b"00dc", 0u32, 4u32, 2u32),
        ];
        assert_eq!(
            parse_samples(&avi_from_chunks(&[
                hdrl_half,
                ambiguous_chunk,
                idx1_chunk(&entries),
            ])),
            Err(AviError::AmbiguousIndexOffset)
        );
    }

    #[test]
    fn avi_owned_file_and_stream_state_manage_lifecycle() {
        let fixture = avi_from_chunks(&[
            hdrl_list_chunk(&standard_video_audio_strls()),
            movi_list_chunk(&[
                sample_chunk(b"00dc", b"V0"),
                sample_chunk(b"01wb", b"A0"),
            ]),
        ]);
        let file = OwnedAviFile::parse(fixture.clone()).unwrap();
        assert_eq!(file.bytes(), fixture.as_slice());
        assert_eq!(file.main_header.stream_count, 2);
        assert_eq!(file.streams.len(), 2);
        assert_eq!(file.streams[0].header.stream_type, *b"vids");
        assert_eq!(file.streams[0].format_bytes.len(), 40);
        assert_eq!(file.streams[0].video_dimensions, Some((320, 240)));
        assert_eq!(file.streams[1].header.stream_type, *b"auds");
        assert_eq!(file.streams[1].format_bytes.len(), 18);
        assert_eq!(file.streams[1].video_dimensions, None);
        assert_eq!(file.samples.len(), 2);
        assert_eq!(file.select_stream(*b"vids", 0), Some(0));
        assert_eq!(file.select_stream(*b"auds", 0), Some(1));
        assert_eq!(file.select_stream(*b"auds", 1), None);
        assert_eq!(file.select_stream([0; 4], 99), Some(0));

        let mut state = AviState::default();
        let video = state.open_stream(file.clone(), 0).unwrap();
        let audio = state.open_stream(file.clone(), 1).unwrap();
        assert_ne!(video, audio);
        assert_eq!(state.active_streams(), 2);
        assert_eq!(state.open_stream(file, 2), None);
        assert_eq!(state.stream(video).unwrap().stream_index(), 0);
        assert_eq!(state.stream(audio).unwrap().stream_index(), 1);
        assert_eq!(state.retain_stream(audio), Some(2));
        assert_eq!(state.release_stream(audio), 1);
        assert_eq!(state.active_streams(), 2);
        assert_eq!(state.release_stream(audio), 0);
        assert!(state.stream(audio).is_none());
        assert_eq!(state.release_stream(video), 0);
        assert!(state.is_empty());
        assert_eq!(state.release_stream(video), 0);
        assert_eq!(state.retain_stream(video), None);
        assert!(OwnedAviFile::parse(b"RIFF".to_vec()).is_err());
    }
