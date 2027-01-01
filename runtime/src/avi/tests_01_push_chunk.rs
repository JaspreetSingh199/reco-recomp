    use super::*;

    fn push_chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() & 1 == 1 {
            out.push(0);
        }
    }

    fn riff_avi(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        out.extend_from_slice(b"AVI ");
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn avi_parser_iterates_chunks_and_padded_list_children() {
        let mut hdrl = Vec::new();
        push_chunk(&mut hdrl, b"strh", b"x");
        push_chunk(&mut hdrl, b"strf", b"ab");
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        list.extend_from_slice(&hdrl);

        let mut body = Vec::new();
        push_chunk(&mut body, b"JUNK", b"abc");
        push_chunk(&mut body, b"LIST", &list);
        push_chunk(&mut body, b"avih", b"");
        let file = riff_avi(&body);
        let parsed = parse_avi(&file).unwrap();
        let chunks: Vec<_> = {
            let mut iter = parsed.chunks();
            let mut chunks = Vec::new();
            while let Some(chunk) = iter.next_chunk().unwrap() {
                chunks.push(chunk);
            }
            chunks
        };
        assert_eq!(chunks.len(), 3);
        assert_eq!(&chunks[0].id, b"JUNK");
        assert_eq!(chunks[0].data, b"abc");
        assert_eq!(&chunks[2].id, b"avih");
        assert!(chunks[2].data.is_empty());

        let container = chunks[1].as_list().unwrap().unwrap();
        assert_eq!(&container.list_type, b"hdrl");
        let children: Vec<_> = {
            let mut iter = container.chunks();
            let mut children = Vec::new();
            while let Some(chunk) = iter.next_chunk().unwrap() {
                children.push(chunk);
            }
            children
        };
        assert_eq!(children.len(), 2);
        assert_eq!(&children[0].id, b"strh");
        assert_eq!(children[0].data, b"x");
        assert_eq!(&children[1].id, b"strf");
        assert_eq!(children[1].data, b"ab");
        assert!(chunks[0].as_list().unwrap().is_none());
    }

    #[test]
    fn avi_parser_rejects_short_and_mismatched_signatures() {
        assert_eq!(parse_avi(b""), Err(AviError::TooShort));
        assert_eq!(parse_avi(b"RIFF"), Err(AviError::TooShort));
        let mut bad_riff = riff_avi(&[]);
        bad_riff[0..4].copy_from_slice(b"RIFX");
        assert_eq!(parse_avi(&bad_riff), Err(AviError::InvalidRiffSignature));
        let mut bad_avi = riff_avi(&[]);
        bad_avi[8..12].copy_from_slice(b"WAVE");
        assert_eq!(parse_avi(&bad_avi), Err(AviError::InvalidAviSignature));
        let mut tiny_riff = riff_avi(&[]);
        tiny_riff[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(parse_avi(&tiny_riff), Err(AviError::InvalidRiffSize));
    }

    #[test]
    fn avi_parser_rejects_truncated_and_invalid_sizes() {
        let mut declared_too_large = riff_avi(&[]);
        declared_too_large[4..8].copy_from_slice(&100u32.to_le_bytes());
        assert_eq!(parse_avi(&declared_too_large), Err(AviError::TruncatedChunk));

        let file = riff_avi(b"JUNK\x02\x00\x00\x00ab");
        let parsed = parse_avi(&file).unwrap();
        let mut iter = parsed.chunks();
        assert_eq!(iter.next_chunk().unwrap().unwrap().data, b"ab");
        assert_eq!(iter.next_chunk().unwrap(), None);

        let missing_pad = riff_avi(b"JUNK\x01\x00\x00\x00x");
        let parsed = parse_avi(&missing_pad).unwrap();
        assert_eq!(
            parsed.chunks().next_chunk(),
            Err(AviError::TruncatedChunk)
        );

        let truncated_payload = riff_avi(b"JUNK\x04\x00\x00\x00ab");
        let parsed = parse_avi(&truncated_payload).unwrap();
        assert_eq!(
            parsed.chunks().next_chunk(),
            Err(AviError::TruncatedChunk)
        );

        let truncated_header = riff_avi(b"JUNK\x00\x00\x00");
        let parsed = parse_avi(&truncated_header).unwrap();
        assert_eq!(
            parsed.chunks().next_chunk(),
            Err(AviError::TruncatedChunk)
        );

        let huge_size = riff_avi(b"JUNK\xff\xff\xff\xff");
        let parsed = parse_avi(&huge_size).unwrap();
        assert_eq!(
            parsed.chunks().next_chunk(),
            Err(AviError::TruncatedChunk)
        );

        let short_list = RiffChunk {
            id: *b"LIST",
            data: b"ab",
            data_offset: 0,
        };
        assert_eq!(short_list.as_list(), Err(AviError::InvalidList));
        assert_eq!(
            chunk_bounds(usize::MAX - 2, usize::MAX, u32::MAX),
            Err(AviError::SizeOverflow)
        );
    }

    fn main_header_bytes(
        frame_duration: u32,
        flags: u32,
        total_frames: u32,
        streams: u32,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let mut out = vec![0u8; AVI_MAIN_HEADER_LEN];
        out[0..4].copy_from_slice(&frame_duration.to_le_bytes());
        out[12..16].copy_from_slice(&flags.to_le_bytes());
        out[16..20].copy_from_slice(&total_frames.to_le_bytes());
        out[24..28].copy_from_slice(&streams.to_le_bytes());
        out[32..36].copy_from_slice(&width.to_le_bytes());
        out[36..40].copy_from_slice(&height.to_le_bytes());
        out
    }

    fn hdrl_body(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, data) in chunks {
            push_chunk(&mut body, id, data);
        }
        body
    }

    fn avi_from_hdrl_parts(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut body = Vec::new();
        for part in parts {
            body.extend_from_slice(part);
        }
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        list.extend_from_slice(&body);
        let mut root = Vec::new();
        push_chunk(&mut root, b"JUNK", b"pad");
        push_chunk(&mut root, b"LIST", &list);
        riff_avi(&root)
    }

    fn single_avih_file(avih: &[u8]) -> Vec<u8> {
        let mut hdrl = Vec::new();
        hdrl.extend_from_slice(b"hdrl");
        hdrl.extend_from_slice(&hdrl_body(&[(b"avih", avih)]));
        let mut body = Vec::new();
        push_chunk(&mut body, b"LIST", &hdrl);
        riff_avi(&body)
    }

    #[test]
    fn avi_main_header_extracts_hdrl_fields_and_flags() {
        let flags = AVIF_HASINDEX | AVIF_MUSTUSEINDEX | AVIF_ISINTERLEAVED | AVIF_TRUSTCKTYPE;
        let avih = main_header_bytes(33_333, flags, 2_151, 2, 320, 240);
        let avih_chunk = {
            let mut chunk = Vec::new();
            push_chunk(&mut chunk, b"avih", &avih);
            chunk
        };
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        push_chunk(&mut list, b"strh", b"xx");
        list.extend_from_slice(&avih_chunk);
        let mut root = Vec::new();
        push_chunk(&mut root, b"JUNK", b"outer");
        push_chunk(&mut root, b"LIST", &list);
        let file = riff_avi(&root);

        let header = parse_main_header(&file).unwrap();
        assert_eq!(header.frame_duration_us, 33_333);
        assert_eq!(header.total_frames, 2_151);
        assert_eq!(header.stream_count, 2);
        assert_eq!(header.width, 320);
        assert_eq!(header.height, 240);
        assert_eq!(header.flags, flags);
        assert!(header.has_index());
        assert!(header.must_use_index());
        assert!(header.is_interleaved());
        assert!(header.trusts_chunk_type());
        assert_eq!(header.duration_micros(), 33_333u64 * 2_151u64);
    }

    #[test]
    fn avi_main_header_rejects_missing_or_duplicate_headers() {
        assert_eq!(parse_main_header(&riff_avi(&[])), Err(AviError::MissingMainHeader));

        let mut no_avih = Vec::new();
        let list = hdrl_body(&[(b"strh", b"data")]);
        let mut list_chunk = Vec::new();
        list_chunk.extend_from_slice(b"hdrl");
        list_chunk.extend_from_slice(&list);
        push_chunk(&mut no_avih, b"LIST", &list_chunk);
        assert_eq!(
            parse_main_header(&riff_avi(&no_avih)),
            Err(AviError::MissingMainHeader)
        );

        let avih = main_header_bytes(40_000, 0, 10, 1, 160, 120);
        let mut first = Vec::new();
        push_chunk(&mut first, b"avih", &avih);
        let mut body = Vec::new();
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        list.extend_from_slice(&first);
        push_chunk(&mut body, b"LIST", &list);
        assert_eq!(parse_main_header(&riff_avi(&body)).unwrap().width, 160);

        let mut duplicate = Vec::new();
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        push_chunk(&mut list, b"avih", &avih);
        push_chunk(&mut list, b"avih", &avih);
        push_chunk(&mut duplicate, b"LIST", &list);
        assert_eq!(
            parse_main_header(&riff_avi(&duplicate)),
            Err(AviError::DuplicateMainHeader)
        );
    }

    #[test]
    fn avi_main_header_rejects_malformed_length_dimensions_and_overflow() {
        let avih = main_header_bytes(33_333, 0, 100, 1, 320, 240);
        for length in [0usize, 40, 55, 57, 64] {
            let mut malformed = avih.clone();
            malformed.resize(length, 0);
            let file = single_avih_file(&malformed);
            assert_eq!(
                parse_main_header(&file),
                Err(AviError::MalformedMainHeader),
                "length {length}"
            );
        }

        for offset in [0usize, 16, 24, 32, 36] {
            let mut malformed = avih.clone();
            malformed[offset..offset + 4].copy_from_slice(&0u32.to_le_bytes());
            assert_eq!(
                parse_main_header(&single_avih_file(&malformed)),
                Err(AviError::InvalidMainHeader),
                "zero field at {offset}"
            );
        }

        let overflow = main_header_bytes(33_333, 0, 100, 1, u32::MAX, 2);
        assert_eq!(
            parse_main_header(&single_avih_file(&overflow)),
            Err(AviError::ArithmeticOverflow)
        );
    }

    fn stream_header_bytes(
        stream_type: &[u8; 4],
        codec: &[u8; 4],
        scale: u32,
        rate: u32,
        start: u32,
        length: u32,
        sample_size: u32,
    ) -> Vec<u8> {
        let mut out = vec![0u8; AVI_STREAM_HEADER_LEN];
        out[0..4].copy_from_slice(stream_type);
        out[4..8].copy_from_slice(codec);
        out[20..24].copy_from_slice(&scale.to_le_bytes());
        out[24..28].copy_from_slice(&rate.to_le_bytes());
        out[28..32].copy_from_slice(&start.to_le_bytes());
        out[32..36].copy_from_slice(&length.to_le_bytes());
        out[44..48].copy_from_slice(&sample_size.to_le_bytes());
        out
    }

    fn strl_chunk(parts: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, data) in parts {
            push_chunk(&mut body, id, data);
        }
        let mut list = Vec::new();
        list.extend_from_slice(b"strl");
        list.extend_from_slice(&body);
        let mut chunk = Vec::new();
        push_chunk(&mut chunk, b"LIST", &list);
        chunk
    }

    fn avi_with_strls(stream_count: u32, strls: &[Vec<u8>]) -> Vec<u8> {
        let avih = main_header_bytes(33_333, 0, 10, stream_count, 320, 240);
        let mut hdrl = Vec::new();
        push_chunk(&mut hdrl, b"avih", &avih);
        for strl in strls {
            hdrl.extend_from_slice(strl);
        }
        let mut list = Vec::new();
        list.extend_from_slice(b"hdrl");
        list.extend_from_slice(&hdrl);
        let mut root = Vec::new();
        push_chunk(&mut root, b"LIST", &list);
        riff_avi(&root)
    }

    fn video_format_bytes(width: i32, height: i32, compression: &[u8; 4], extra: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; BITMAP_INFO_HEADER_MIN_LEN];
        out[0..4].copy_from_slice(&(BITMAP_INFO_HEADER_MIN_LEN as u32).to_le_bytes());
        out[4..8].copy_from_slice(&width.to_le_bytes());
        out[8..12].copy_from_slice(&height.to_le_bytes());
        out[12..14].copy_from_slice(&1u16.to_le_bytes());
        out[14..16].copy_from_slice(&24u16.to_le_bytes());
        out[16..20].copy_from_slice(compression);
        out[20..24].copy_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(extra);
        out
    }

    fn audio_format_ex_bytes(
        format_tag: u16,
        channels: u16,
        rate: u32,
        avg_bytes: u32,
        block_align: u16,
        extra_size: u16,
        extra: &[u8],
    ) -> Vec<u8> {
        let mut out = vec![0u8; WAVE_FORMAT_MIN_LEN + 2];
        out[0..2].copy_from_slice(&format_tag.to_le_bytes());
        out[2..4].copy_from_slice(&channels.to_le_bytes());
        out[4..8].copy_from_slice(&rate.to_le_bytes());
        out[8..12].copy_from_slice(&avg_bytes.to_le_bytes());
        out[12..14].copy_from_slice(&block_align.to_le_bytes());
        out[16..18].copy_from_slice(&extra_size.to_le_bytes());
        out.extend_from_slice(extra);
        out
    }

    fn single_stream_file(
        stream_type: &[u8; 4],
        codec: &[u8; 4],
        scale: u32,
        rate: u32,
        start: u32,
        length: u32,
        sample_size: u32,
        strf: &[u8],
    ) -> Vec<u8> {
        let strh = stream_header_bytes(stream_type, codec, scale, rate, start, length, sample_size);
        let strl = strl_chunk(&[(b"strh", &strh), (b"strf", strf)]);
        avi_with_strls(1, &[strl])
    }

    #[test]
    fn avi_streams_parse_video_audio_and_preserve_format_extras() {
        let video_strh = stream_header_bytes(b"vids", b"cvid", 1_001, 30_000, 0, 150, 0);
        let video_strf = video_format_bytes(320, 240, b"cvid", b"codec-extra");
        let video_strl = strl_chunk(&[(b"strh", &video_strh), (b"strf", &video_strf)]);

        let audio_strh = stream_header_bytes(b"auds", b"PCM ", 1, 22_050, 5, 44_100, 4);
        let audio_strf = audio_format_ex_bytes(1, 2, 22_050, 88_200, 4, 2, &[0xaa, 0xbb]);
        let audio_strl = strl_chunk(&[(b"strh", &audio_strh), (b"strf", &audio_strf)]);

        let mut old_wave = vec![0u8; WAVE_FORMAT_MIN_LEN];
        old_wave[0..2].copy_from_slice(&1u16.to_le_bytes());
        old_wave[2..4].copy_from_slice(&1u16.to_le_bytes());
        old_wave[4..8].copy_from_slice(&8_000u32.to_le_bytes());
        old_wave[8..12].copy_from_slice(&8_000u32.to_le_bytes());
        old_wave[12..14].copy_from_slice(&1u16.to_le_bytes());
        let audio2_strh = stream_header_bytes(b"auds", b"\0\0\0\0", 1, 8_000, 0, 8_000, 1);
        let audio2_strl = strl_chunk(&[(b"strh", &audio2_strh), (b"strf", &old_wave)]);

        let file = avi_with_strls(3, &[video_strl, audio_strl, audio2_strl]);
        let streams = parse_streams(&file).unwrap();
        assert_eq!(streams.len(), 3);

        let video = &streams[0];
        assert_eq!(video.header.stream_type, *b"vids");
        assert_eq!(video.header.codec, *b"cvid");
        assert_eq!(video.header.scale, 1_001);
        assert_eq!(video.header.rate, 30_000);
        assert_eq!(video.header.start, 0);
        assert_eq!(video.header.length, 150);
        assert_eq!(video.header.sample_size, 0);
        assert_eq!(video.header.duration_micros(), Some(5_005_000));
        match &video.format {
            StreamFormat::Video(format) => {
                assert_eq!(format.header_size, 40);
                assert_eq!(format.width, 320);
                assert_eq!(format.height, 240);
                assert_eq!(format.planes, 1);
                assert_eq!(format.bit_count, 24);
                assert_eq!(format.compression, *b"cvid");
                assert_eq!(format.extra, b"codec-extra");
                assert_eq!(format.raw.len(), 40 + b"codec-extra".len());
            }
            _ => panic!("expected video format"),
        }

        let audio = &streams[1];
        assert_eq!(audio.header.codec, *b"PCM ");
        assert_eq!(audio.header.scale, 1);
        assert_eq!(audio.header.rate, 22_050);
        assert_eq!(audio.header.start, 5);
        assert_eq!(audio.header.length, 44_100);
        assert_eq!(audio.header.sample_size, 4);
        assert_eq!(audio.header.duration_micros(), Some(2_000_000));
        match &audio.format {
            StreamFormat::Audio(format) => {
                assert_eq!(format.format_tag, 1);
                assert_eq!(format.channels, 2);
                assert_eq!(format.samples_per_second, 22_050);
                assert_eq!(format.avg_bytes_per_second, 88_200);
                assert_eq!(format.block_align, 4);
                assert_eq!(format.extra_size, 2);
                assert_eq!(format.extra, &[0xaa, 0xbb]);
                assert_eq!(format.raw.len(), 20);
            }
            _ => panic!("expected audio format"),
        }

        match &streams[2].format {
            StreamFormat::Audio(format) => {
                assert_eq!(format.extra_size, 0);
                assert!(format.extra.is_empty());
                assert_eq!(format.samples_per_second, 8_000);
            }
            _ => panic!("expected second audio format"),
        }
    }

    #[test]
    fn avi_streams_reject_missing_duplicate_and_count_mismatch() {
        let strh = stream_header_bytes(b"vids", b"DIB ", 1, 30_000, 0, 10, 0);
        let strf = video_format_bytes(32, 32, b"DIB ", &[]);

        let missing_strh = strl_chunk(&[(b"strf", &strf)]);
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[missing_strh])),
            Err(AviError::MissingStreamHeader)
        );
        let missing_strf = strl_chunk(&[(b"strh", &strh)]);
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[missing_strf])),
            Err(AviError::MissingStreamFormat)
        );
        let duplicate_strh = strl_chunk(&[(b"strh", &strh), (b"strh", &strh), (b"strf", &strf)]);
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[duplicate_strh])),
            Err(AviError::DuplicateStreamHeader)
        );
        let duplicate_strf = strl_chunk(&[(b"strh", &strh), (b"strf", &strf), (b"strf", &strf)]);
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[duplicate_strf])),
            Err(AviError::DuplicateStreamFormat)
        );

        let valid = strl_chunk(&[(b"strh", &strh), (b"strf", &strf)]);
        assert_eq!(
            parse_streams(&avi_with_strls(2, &[valid.clone()])),
            Err(AviError::StreamCountMismatch)
        );
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[])),
            Err(AviError::StreamCountMismatch)
        );
        assert_eq!(
            parse_streams(&avi_with_strls(1, &[valid.clone(), valid])),
            Err(AviError::StreamCountMismatch)
        );
    }
