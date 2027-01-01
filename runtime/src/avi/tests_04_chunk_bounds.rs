    #[test]
    fn avi_parser_rejects_external_sizes_before_offset_overflow() {
        let mut oversized_riff = riff_avi(&[]);
        oversized_riff[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse_avi(&oversized_riff), Err(AviError::TruncatedChunk));

        let mut body = Vec::new();
        push_chunk(&mut body, b"JUNK", b"x");
        body.extend_from_slice(b"JUNK\xff\xff\xff\xff");
        let file = riff_avi(&body);
        let parsed = parse_avi(&file).unwrap();
        let mut chunks = parsed.chunks();
        assert_eq!(chunks.next_chunk().unwrap().unwrap().data, b"x");
        assert_eq!(chunks.next_chunk(), Err(AviError::TruncatedChunk));
        assert_eq!(chunks.next_chunk(), Err(AviError::TruncatedChunk));

        let mut nested = Vec::new();
        push_chunk(&mut nested, b"LIST", b"hdrlJUNK\xff\xff\xff\xff");
        let file = riff_avi(&nested);
        let parsed = parse_avi(&file).unwrap();
        let list = parsed.chunks().next_chunk().unwrap().unwrap().as_list().unwrap().unwrap();
        assert_eq!(list.chunks().next_chunk(), Err(AviError::TruncatedChunk));
    }
