
    #[test]
    fn avi_streams_reject_malformed_headers_and_formats() {
        let strf = video_format_bytes(32, 32, b"DIB ", &[]);
        let valid_strh = stream_header_bytes(b"vids", b"DIB ", 1, 30_000, 0, 10, 0);

        for length in [63usize, 65] {
            let mut bad = valid_strh.clone();
            bad.resize(length, 0);
            let strl = strl_chunk(&[(b"strh", &bad), (b"strf", &strf)]);
            assert_eq!(
                parse_streams(&avi_with_strls(1, &[strl])),
                Err(AviError::MalformedStreamHeader)
            );
        }

        for bad in [
            stream_header_bytes(b"\0\0\0\0", b"DIB ", 1, 30_000, 0, 10, 0),
            stream_header_bytes(b"vids", b"DIB ", 0, 30_000, 0, 10, 0),
            stream_header_bytes(b"vids", b"DIB ", 1, 0, 0, 10, 0),
            stream_header_bytes(b"vids", b"DIB ", 1, 30_000, 0, 0, 0),
        ] {
            let strl = strl_chunk(&[(b"strh", &bad), (b"strf", &strf)]);
            assert_eq!(
                parse_streams(&avi_with_strls(1, &[strl])),
                Err(AviError::InvalidStreamHeader)
            );
        }

        let start_overflow = stream_header_bytes(b"vids", b"DIB ", 1, 30_000, u32::MAX, 1, 0);
        let strl = strl_chunk(&[(b"strh", &start_overflow), (b"strf", &strf)]);
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[strl])),
            Err(AviError::ArithmeticOverflow)
        );
        let duration_overflow =
            stream_header_bytes(b"vids", b"DIB ", u32::MAX, 1, 0, u32::MAX, 0);
        let strl = strl_chunk(&[(b"strh", &duration_overflow), (b"strf", &strf)]);
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[strl])),
            Err(AviError::ArithmeticOverflow)
        );

        for bad_strf in [vec![0u8; 39], {
            let mut bad = video_format_bytes(32, 32, b"DIB ", &[]);
            bad[0..4].copy_from_slice(&39u32.to_le_bytes());
            bad
        }, {
            let mut bad = video_format_bytes(32, 32, b"DIB ", &[]);
            bad[0..4].copy_from_slice(&41u32.to_le_bytes());
            bad
        }] {
            let file = single_stream_file(b"vids", b"DIB ", 1, 30_000, 0, 10, 0, &bad_strf);
            assert_eq!(parse_streams(&file), Err(AviError::MalformedStreamFormat));
        }

        for (width, height, planes) in [(0, 32, 1), (32, 0, 1), (32, 32, 0)] {
            let mut bad = video_format_bytes(width, height, b"DIB ", &[]);
            bad[12..14].copy_from_slice(&(planes as u16).to_le_bytes());
            let file = single_stream_file(b"vids", b"DIB ", 1, 30_000, 0, 10, 0, &bad);
            assert_eq!(parse_streams(&file), Err(AviError::InvalidVideoFormat));
        }

        for bad_audio in [
            vec![0u8; 15],
            vec![0u8; 17],
            audio_format_ex_bytes(1, 2, 22_050, 88_200, 4, 3, &[0, 0]),
        ] {
            let file = single_stream_file(b"auds", b"PCM ", 1, 22_050, 0, 100, 4, &bad_audio);
            assert_eq!(parse_streams(&file), Err(AviError::MalformedStreamFormat));
        }

        for bad_audio in [
            audio_format_ex_bytes(0, 2, 22_050, 88_200, 4, 0, &[]),
            audio_format_ex_bytes(1, 0, 22_050, 88_200, 4, 0, &[]),
            audio_format_ex_bytes(1, 2, 0, 88_200, 4, 0, &[]),
            audio_format_ex_bytes(1, 2, 22_050, 0, 4, 0, &[]),
            audio_format_ex_bytes(1, 2, 22_050, 88_200, 0, 0, &[]),
        ] {
            let file = single_stream_file(b"auds", b"PCM ", 1, 22_050, 0, 100, 4, &bad_audio);
            assert_eq!(parse_streams(&file), Err(AviError::InvalidAudioFormat));
        }
    }

    pub(super) fn synthetic_iv50_movie()->OwnedAviFile{
        let vh=stream_header_bytes(b"vids",b"IV50",1,30,0,3,0);
        let vf=video_format_bytes(320,240,b"IV50",&[]);
        let strl=strl_chunk(&[(b"strh",&vh),(b"strf",&vf)]);
        OwnedAviFile::parse(avi_from_chunks(&[hdrl_list_chunk(&[strl]),movi_list_chunk(&[
            sample_chunk(b"00dc",b"A"),sample_chunk(b"00dc",b"BB"),sample_chunk(b"00dc",b"CCC")])])).unwrap()
    }

    fn standard_video_audio_strls() -> Vec<Vec<u8>> {
        let vh = stream_header_bytes(b"vids", b"cvid", 1_001, 30_000, 0, 10, 0);
        let vf = video_format_bytes(320, 240, b"cvid", &[]);
        let video = strl_chunk(&[(b"strh", &vh), (b"strf", &vf)]);
        let ah = stream_header_bytes(b"auds", b"PCM ", 1, 22_050, 0, 100, 4);
        let af = audio_format_ex_bytes(1, 2, 22_050, 88_200, 4, 0, &[]);
        let audio = strl_chunk(&[(b"strh", &ah), (b"strf", &af)]);
        vec![video, audio]
    }

    fn hdrl_list_chunk(strls: &[Vec<u8>]) -> Vec<u8> {
        let avih = main_header_bytes(33_333, 0, 10, strls.len() as u32, 320, 240);
        let mut body = Vec::new();
        push_chunk(&mut body, b"avih", &avih);
        for strl in strls {
            body.extend_from_slice(strl);
        }
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        list.extend_from_slice(&body);
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, b"LIST", &list);
        chunk
    }

    fn movi_list_chunk(children: &[Vec<u8>]) -> Vec<u8> {
        let mut body = Vec::new();
        for child in children {
            body.extend_from_slice(child);
        }
        let mut list = Vec::new();
        list.extend_from_slice(b"movi");
        list.extend_from_slice(&body);
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, b"LIST", &list);
        chunk
    }

    fn rec_list_chunk(children: &[Vec<u8>]) -> Vec<u8> {
        let mut body = Vec::new();
        for child in children {
            body.extend_from_slice(child);
        }
        let mut list = Vec::new();
        list.extend_from_slice(b"rec ");
        list.extend_from_slice(&body);
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, b"LIST", &list);
        chunk
    }

    fn sample_chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, id, data);
        chunk
    }

    fn avi_from_chunks(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut body = Vec::new();
        for part in parts {
            body.extend_from_slice(part);
        }
        riff_avi(&body)
    }

    #[test]
    fn avi_samples_index_interleaved_video_audio_and_nested_records() {
        let strls = standard_video_audio_strls();
        let movi = movi_list_chunk(&[
            sample_chunk(b"00dc", b"V0"),
            sample_chunk(b"01wb", b"aud0"),
            sample_chunk(b"00db", b"vid1"),
            rec_list_chunk(&[
                sample_chunk(b"01wb", b"a"),
                rec_list_chunk(&[sample_chunk(b"00dc", b"nested")]),
            ]),
            sample_chunk(b"JUNK", b"ignored"),
            sample_chunk(b"01wb", b"\x01\x02\x03"),
        ]);
        let file = avi_from_chunks(&[hdrl_list_chunk(&strls), movi]);

        let samples = parse_samples(&file).unwrap();
        let expected: [([u8; 4], u32, SampleKind, &[u8]); 6] = [
            (*b"00dc", 0, SampleKind::Video, &b"V0"[..]),
            (*b"01wb", 1, SampleKind::Audio, &b"aud0"[..]),
            (*b"00db", 0, SampleKind::Video, &b"vid1"[..]),
            (*b"01wb", 1, SampleKind::Audio, &b"a"[..]),
            (*b"00dc", 0, SampleKind::Video, &b"nested"[..]),
            (*b"01wb", 1, SampleKind::Audio, &b"\x01\x02\x03"[..]),
        ];
        assert_eq!(samples.len(), expected.len());
        for (sample, (id, stream, kind, payload)) in samples.iter().zip(expected) {
            assert_eq!(sample.chunk_id, id);
            assert_eq!(sample.stream_index, stream);
            assert_eq!(sample.kind, kind);
            assert_eq!(sample.size as usize, payload.len());
            assert_eq!(&file[sample.offset..sample.offset + sample.size as usize], payload);
        }
        assert!(samples.windows(2).all(|pair| pair[0].offset < pair[1].offset));
        assert!(samples.iter().all(|sample| sample.index_flags.is_none()));
        assert!(!samples[0].is_keyframe());
    }

    #[test]
    fn avi_samples_bound_record_nesting_depth() {
        let strls = standard_video_audio_strls();
        let mut allowed = sample_chunk(b"00dc", b"deep");
        for _ in 0..MAX_MOVI_NESTING_DEPTH {
            allowed = rec_list_chunk(&[allowed]);
        }
        let file = avi_from_chunks(&[hdrl_list_chunk(&strls), movi_list_chunk(&[allowed])]);
        let samples = parse_samples(&file).unwrap();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].offset, file.len() - 4);

        let mut too_deep = sample_chunk(b"00dc", b"deep");
        for _ in 0..=MAX_MOVI_NESTING_DEPTH {
            too_deep = rec_list_chunk(&[too_deep]);
        }
        let file = avi_from_chunks(&[hdrl_list_chunk(&strls), movi_list_chunk(&[too_deep])]);
        assert_eq!(parse_samples(&file), Err(AviError::NestingTooDeep));
    }

    #[test]
    fn avi_samples_reject_malformed_movi_and_chunk_ids() {
        let strls = standard_video_audio_strls();
        let hdrl = hdrl_list_chunk(&strls);
        assert_eq!(
            parse_samples(&avi_from_chunks(&[hdrl.clone()])),
            Err(AviError::MissingMoviList)
        );

        let empty_movi = movi_list_chunk(&[]);
        assert_eq!(
            parse_samples(&avi_from_chunks(&[hdrl.clone(), empty_movi.clone(), empty_movi])),
            Err(AviError::DuplicateMoviList)
        );

        for (chunk, expected) in [
            (sample_chunk(b"02dc", b"x"), AviError::InvalidStreamIndex),
            (sample_chunk(b"99wb", b"x"), AviError::InvalidStreamIndex),
            (sample_chunk(b"ZZdc", b"x"), AviError::InvalidSampleChunkId),
            (sample_chunk(b"00wb", b"x"), AviError::InvalidSampleChunkType),
            (sample_chunk(b"01dc", b"x"), AviError::InvalidSampleChunkType),
        ] {
            let file = avi_from_chunks(&[hdrl.clone(), movi_list_chunk(&[chunk])]);
            assert_eq!(parse_samples(&file), Err(expected));
        }

        let mut malformed_movi = Vec::new();
        malformed_movi.extend_from_slice(b"movi");
        malformed_movi.extend_from_slice(b"00dc\x0a\x00\x00\x00abc");
        let mut body = hdrl;
        push_chunk(&mut body, b"LIST", &malformed_movi);
        assert_eq!(
            parse_samples(&riff_avi(&body)),
            Err(AviError::TruncatedChunk)
        );

        assert_eq!(
            ensure_sample_capacity(MAX_SAMPLE_INDEX_ENTRIES),
            Err(AviError::SampleIndexLimit)
        );
        assert_eq!(ensure_sample_capacity(MAX_SAMPLE_INDEX_ENTRIES - 1), Ok(()));
    }

    fn idx1_chunk(entries: &[([u8; 4], u32, u32, u32)]) -> Vec<u8> {
        let mut data = Vec::new();
        for (id, flags, offset, size) in entries {
            data.extend_from_slice(id);
            data.extend_from_slice(&flags.to_le_bytes());
            data.extend_from_slice(&offset.to_le_bytes());
            data.extend_from_slice(&size.to_le_bytes());
        }
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, b"idx1", &data);
        chunk
    }

    fn movi_with_offsets(samples: &[([u8; 4], &[u8])]) -> (Vec<u8>, Vec<u32>) {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"movi");
        let mut offsets = Vec::new();
        for (id, data) in samples {
            offsets.push(payload.len() as u32);
            push_chunk(&mut payload, id, data);
        }
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, b"LIST", &payload);
        (chunk, offsets)
    }

    #[test]
    fn avi_idx1_resolves_offsets_and_marks_video_keyframes() {
        let strls = standard_video_audio_strls();
        let hdrl = hdrl_list_chunk(&strls);
        let specs: [([u8; 4], &[u8]); 4] = [
            (*b"00dc", &b"V0"[..]),
            (*b"01wb", &b"A0"[..]),
            (*b"00db", &b"V1"[..]),
            (*b"01wb", &b"A1"[..]),
        ];
        let (movi, offsets) = movi_with_offsets(&specs);
        // Set the keyframe bit on an audio entry too to verify that only
        // video samples report it as a decoded keyframe.
        let flags = [AVIIF_KEYFRAME, AVIIF_KEYFRAME, 0, 0];
        let mut entries: Vec<_> = specs
            .iter()
            .enumerate()
            .map(|(i, (id, data))| (*id, flags[i], offsets[i], data.len() as u32))
            .collect();
        entries.reverse();
        let file = avi_from_chunks(&[hdrl.clone(), movi.clone(), idx1_chunk(&entries)]);
        let samples = parse_samples(&file).unwrap();
        assert_eq!(samples.len(), 4);
        assert_eq!(samples[0].chunk_id, *b"00dc");
        assert_eq!(samples[0].index_flags, Some(AVIIF_KEYFRAME));
        assert!(samples[0].is_keyframe());
        assert_eq!(samples[1].index_flags, Some(AVIIF_KEYFRAME));
        assert!(!samples[1].is_keyframe());
        assert_eq!(samples[2].index_flags, Some(0));
        assert!(!samples[2].is_keyframe());
        assert_eq!(samples[3].index_flags, Some(0));
        assert!(!samples[3].is_keyframe());
        let mut owned=OwnedAviFile::parse(file).unwrap();
        owned.streams[0].header.codec=*b"IV50";
        let mut state=AviState::default();
        let handle=state.open_stream(owned,0).unwrap();
        let stream=state.stream(handle).unwrap();
        assert_eq!(stream.movie_replay_start(1,Some(0)),Some((1,false)));
        assert_eq!(stream.movie_replay_start(1,None),Some((0,true)));
        assert_eq!(stream.movie_replay_start(0,Some(1)),Some((0,true)));
    }

    #[test]
    fn avi_samples_without_idx1_keep_sequential_index() {
        let strls = standard_video_audio_strls();
        let file = avi_from_chunks(&[
            hdrl_list_chunk(&strls),
            movi_list_chunk(&[
                sample_chunk(b"00dc", b"V0"),
                sample_chunk(b"01wb", b"A0"),
            ]),
        ]);
        let samples = parse_samples(&file).unwrap();
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].stream_index, 0);
        assert_eq!(samples[1].stream_index, 1);
        assert!(samples.iter().all(|sample| sample.index_flags.is_none()));
        assert!(samples.iter().all(|sample| !sample.is_keyframe()));
    }

    #[test]
    fn avi_idx1_accepts_first_child_and_absolute_offset_conventions() {
        let strls = standard_video_audio_strls();
        let hdrl = hdrl_list_chunk(&strls);
        let specs: [([u8; 4], &[u8]); 2] = [
            (*b"00dc", &b"V0"[..]),
            (*b"01wb", &b"A0"[..]),
        ];
        let (movi, offsets) = movi_with_offsets(&specs);

        let first_child_entries: Vec<_> = specs
            .iter()
            .enumerate()
            .map(|(i, (id, data))| {
                (
                    *id,
                    if i == 0 { AVIIF_KEYFRAME } else { 0 },
                    offsets[i] - 4,
                    data.len() as u32,
                )
            })
            .collect();
        let file = avi_from_chunks(&[
            hdrl.clone(),
            movi.clone(),
            idx1_chunk(&first_child_entries),
        ]);
        let samples = parse_samples(&file).unwrap();
        assert_eq!(samples[0].index_flags, Some(AVIIF_KEYFRAME));
        assert_eq!(samples[1].index_flags, Some(0));

        let movi_absolute = RIFF_HEADER_LEN + hdrl.len() + CHUNK_HEADER_LEN;
        let absolute_entries: Vec<_> = specs
            .iter()
            .enumerate()
            .map(|(i, (id, data))| {
                (
                    *id,
                    0,
                    (movi_absolute as u32) + offsets[i],
                    data.len() as u32,
                )
            })
            .collect();
        let file = avi_from_chunks(&[
            hdrl,
            movi,
            idx1_chunk(&absolute_entries),
        ]);
        let samples = parse_samples(&file).unwrap();
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].index_flags, Some(0));
        assert_eq!(samples[1].index_flags, Some(0));
    }

    #[test]
    fn avi_idx1_ignores_false_alternate_offset_with_wrong_chunk_size(){
        let hdrl=hdrl_list_chunk(&standard_video_audio_strls());
        let movi_start=RIFF_HEADER_LEN+hdrl.len()+CHUNK_HEADER_LEN;
        let mut payload=b"movi".to_vec();
        push_chunk(&mut payload,b"00dc",b"V0");
        push_chunk(&mut payload,b"JUNK",&vec![0;movi_start-18]);
        push_chunk(&mut payload,b"00dc",b"V1x");
        let mut movi=Vec::new();push_chunk(&mut movi,b"LIST",&payload);
        let entries=[(*b"00dc",AVIIF_KEYFRAME,(movi_start+4) as u32,3),(*b"00dc",0,4,2)];
        let samples=parse_samples(&avi_from_chunks(&[hdrl,movi,idx1_chunk(&entries)])).unwrap();
        assert_eq!(samples.len(),2);
        assert_eq!(samples[0].index_flags,Some(0));
        assert_eq!(samples[1].index_flags,Some(AVIIF_KEYFRAME));
    }
