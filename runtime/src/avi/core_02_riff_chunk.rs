
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RiffChunk<'a> {
    pub id: [u8; 4],
    pub data: &'a [u8],
    /// Absolute offset of `data` from the start of the original input.
    pub data_offset: usize,
}

impl<'a> RiffChunk<'a> {
    /// Interpret this chunk as a LIST container. Non-LIST chunks return `None`.
    pub fn as_list(&self) -> Result<Option<ListChunk<'a>>, AviError> {
        if &self.id != b"LIST" {
            return Ok(None);
        }
        if self.data.len() < 4 {
            return Err(AviError::InvalidList);
        }
        let list_type = [self.data[0], self.data[1], self.data[2], self.data[3]];
        let data_offset = self
            .data_offset
            .checked_add(4)
            .ok_or(AviError::SizeOverflow)?;
        Ok(Some(ListChunk {
            list_type,
            data: &self.data[4..],
            data_offset,
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListChunk<'a> {
    pub list_type: [u8; 4],
    pub data: &'a [u8],
    pub data_offset: usize,
}

impl<'a> ListChunk<'a> {
    /// Iterate child chunks bounded by this LIST payload.
    pub fn chunks(&self) -> ChunkIter<'a> {
        ChunkIter::with_offset(self.data, self.data_offset)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiffFile<'a> {
    chunks: ChunkIter<'a>,
}

impl<'a> RiffFile<'a> {
    pub fn chunks(&self) -> ChunkIter<'a> {
        self.chunks.clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkIter<'a> {
    bytes: &'a [u8],
    position: usize,
    base_offset: usize,
}

impl<'a> ChunkIter<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self::with_offset(bytes, 0)
    }

    fn with_offset(bytes: &'a [u8], base_offset: usize) -> Self {
        Self {
            bytes,
            position: 0,
            base_offset,
        }
    }

    pub fn next_chunk(&mut self) -> Result<Option<RiffChunk<'a>>, AviError> {
        let remaining = self.bytes.len().saturating_sub(self.position);
        if remaining == 0 {
            return Ok(None);
        }
        let header_end =
            checked_end(self.position, CHUNK_HEADER_LEN, self.bytes.len())?;
        if remaining < CHUNK_HEADER_LEN {
            return Err(AviError::TruncatedChunk);
        }
        let header = &self.bytes[self.position..header_end];
        let id = [header[0], header[1], header[2], header[3]];
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        // Reject an external length before adding it to a usize offset.
        // On i686, a malformed u32 length can otherwise overflow first.
        if u64::from(size) > (self.bytes.len() - header_end) as u64 {
            return Err(AviError::TruncatedChunk);
        }
        let (payload_end, padded_end) =
            chunk_bounds(header_end, self.bytes.len(), size)?;
        let data = &self.bytes[header_end..payload_end];
        let data_offset = self
            .base_offset
            .checked_add(header_end)
            .ok_or(AviError::SizeOverflow)?;
        self.position = padded_end;
        Ok(Some(RiffChunk {
            id,
            data,
            data_offset,
        }))
    }
}

/// Validate and split the top-level RIFF `AVI ` envelope.
pub fn parse_avi(data: &[u8]) -> Result<RiffFile<'_>, AviError> {
    if data.len() < RIFF_HEADER_LEN {
        return Err(AviError::TooShort);
    }
    if &data[0..4] != b"RIFF" {
        return Err(AviError::InvalidRiffSignature);
    }
    let riff_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    if riff_size < 4 {
        return Err(AviError::InvalidRiffSize);
    }
    if u64::from(riff_size) > (data.len() - 8) as u64 {
        return Err(AviError::TruncatedChunk);
    }
    let end = checked_end(8, riff_size as usize, data.len())?;
    if &data[8..12] != b"AVI " {
        return Err(AviError::InvalidAviSignature);
    }
    Ok(RiffFile {
        chunks: ChunkIter::with_offset(&data[RIFF_HEADER_LEN..end], RIFF_HEADER_LEN),
    })
}

/// Locate `LIST hdrl` in a top-level AVI and parse its unique `avih` chunk.
pub fn parse_main_header(data: &[u8]) -> Result<AviMainHeader, AviError> {
    let file = parse_avi(data)?;
    parse_main_header_from_file(&file)
}

fn parse_main_header_from_file(file: &RiffFile<'_>) -> Result<AviMainHeader, AviError> {
    let mut chunks = file.chunks();
    let mut main = None;
    while let Some(chunk) = chunks.next_chunk()? {
        let Some(list) = chunk.as_list()? else {
            continue;
        };
        if &list.list_type != b"hdrl" {
            continue;
        }
        let mut children = list.chunks();
        while let Some(child) = children.next_chunk()? {
            if &child.id != b"avih" {
                continue;
            }
            if main.is_some() {
                return Err(AviError::DuplicateMainHeader);
            }
            main = Some(decode_main_header(child.data)?);
        }
    }
    main.ok_or(AviError::MissingMainHeader)
}

/// Parse every `LIST strl` under `LIST hdrl` and check the declared stream count.
pub fn parse_streams(data: &[u8]) -> Result<Vec<AviStream<'_>>, AviError> {
    let file = parse_avi(data)?;
    let main = parse_main_header_from_file(&file)?;
    let mut streams = Vec::new();
    let mut chunks = file.chunks();
    while let Some(chunk) = chunks.next_chunk()? {
        let Some(list) = chunk.as_list()? else {
            continue;
        };
        if &list.list_type != b"hdrl" {
            continue;
        }
        let mut children = list.chunks();
        while let Some(child) = children.next_chunk()? {
            let Some(strl) = child.as_list()? else {
                continue;
            };
            if &strl.list_type != b"strl" {
                continue;
            }
            let mut header = None;
            let mut format_data = None;
            let mut parts = strl.chunks();
            while let Some(part) = parts.next_chunk()? {
                if &part.id == b"strh" {
                    if header.is_some() {
                        return Err(AviError::DuplicateStreamHeader);
                    }
                    header = Some(decode_stream_header(part.data)?);
                } else if &part.id == b"strf" {
                    if format_data.is_some() {
                        return Err(AviError::DuplicateStreamFormat);
                    }
                    format_data = Some(part.data);
                }
            }
            let header = header.ok_or(AviError::MissingStreamHeader)?;
            let format_data = format_data.ok_or(AviError::MissingStreamFormat)?;
            let format = decode_stream_format(header.stream_type, format_data)?;
            streams.push(AviStream { header, format });
        }
    }
    if streams.len() != main.stream_count as usize {
        return Err(AviError::StreamCountMismatch);
    }
    Ok(streams)
}

/// Collect video/audio sample locations from `LIST movi` in file order.
///
/// Optional root-level `idx1` chunks must describe exactly these samples.
/// Index offsets are resolved relative to the `movi` list payload (at its
/// `movi` FourCC), relative to the first child chunk, or as absolute file
/// offsets. Ambiguous matches across these conventions are rejected.
pub fn parse_samples(data: &[u8]) -> Result<Vec<AviSample>, AviError> {
    let streams = parse_streams(data)?;
    let file = parse_avi(data)?;
    let mut samples = Vec::new();
    let mut found_movi = false;
    let mut movi_start = 0usize;
    let mut movi_children_start = 0usize;
    let mut idx1 = None;
    let mut chunks = file.chunks();
    while let Some(chunk) = chunks.next_chunk()? {
        if &chunk.id == b"idx1" {
            if idx1.is_some() {
                return Err(AviError::DuplicateIdx1);
            }
            idx1 = Some(chunk.data);
            continue;
        }
        let Some(list) = chunk.as_list()? else {
            continue;
        };
        if &list.list_type != b"movi" {
            continue;
        }
        if found_movi {
            return Err(AviError::DuplicateMoviList);
        }
        found_movi = true;
        movi_start = chunk.data_offset;
        movi_children_start = list.data_offset;
        collect_samples(&list, &streams, data.len(), &mut samples, 0)?;
    }
    if !found_movi {
        return Err(AviError::MissingMoviList);
    }
    if let Some(idx1) = idx1 {
        apply_idx1(&mut samples, idx1, movi_start, movi_children_start)?;
    }
    Ok(samples)
}

fn collect_samples(
    list: &ListChunk<'_>,
    streams: &[AviStream<'_>],
    data_len: usize,
    samples: &mut Vec<AviSample>,
    depth: usize,
) -> Result<(), AviError> {
    if depth > MAX_MOVI_NESTING_DEPTH {
        return Err(AviError::NestingTooDeep);
    }
    let mut chunks = list.chunks();
    while let Some(chunk) = chunks.next_chunk()? {
        if let Some(child_list) = chunk.as_list()? {
            if &child_list.list_type == b"rec " {
                collect_samples(&child_list, streams, data_len, samples, depth + 1)?;
            }
            continue;
        }
        if &chunk.id == b"JUNK" {
            continue;
        }
        if !chunk.id[0].is_ascii_digit() || !chunk.id[1].is_ascii_digit() {
            return Err(AviError::InvalidSampleChunkId);
        }
        let stream_index =
            u32::from(chunk.id[0] - b'0') * 10 + u32::from(chunk.id[1] - b'0');
        let Some(stream) = streams.get(stream_index as usize) else {
            return Err(AviError::InvalidStreamIndex);
        };
        let suffix = [chunk.id[2], chunk.id[3]];
        let kind = if &stream.header.stream_type == b"vids" {
            if suffix == *b"dc" || suffix == *b"db" {
                SampleKind::Video
            } else {
                return Err(AviError::InvalidSampleChunkType);
            }
        } else if &stream.header.stream_type == b"auds" {
            if suffix == *b"wb" {
                SampleKind::Audio
            } else {
                return Err(AviError::InvalidSampleChunkType);
            }
        } else {
            continue;
        };
        let size = u32::try_from(chunk.data.len()).map_err(|_| AviError::SizeOverflow)?;
        let end = chunk
            .data_offset
            .checked_add(chunk.data.len())
            .ok_or(AviError::ArithmeticOverflow)?;
        if end > data_len {
            return Err(AviError::TruncatedChunk);
        }
        ensure_sample_capacity(samples.len())?;
        samples.push(AviSample {
            stream_index,
            kind,
            chunk_id: chunk.id,
            offset: chunk.data_offset,
            size,
            index_flags: None,
        });
    }
    Ok(())
}

fn ensure_sample_capacity(current: usize) -> Result<(), AviError> {
    if current >= MAX_SAMPLE_INDEX_ENTRIES {
        Err(AviError::SampleIndexLimit)
    } else {
        Ok(())
    }
}

fn apply_idx1(
    samples: &mut [AviSample],
    data: &[u8],
    movi_start: usize,
    movi_children_start: usize,
) -> Result<(), AviError> {
    if data.len() % 16 != 0 {
        return Err(AviError::MalformedIdx1);
    }
    if data.len() / 16 > MAX_SAMPLE_INDEX_ENTRIES {
        return Err(AviError::SampleIndexLimit);
    }
    let mut by_header = BTreeMap::new();
    for (sample_index, sample) in samples.iter().enumerate() {
        let header_offset = sample
            .offset
            .checked_sub(CHUNK_HEADER_LEN)
            .ok_or(AviError::ArithmeticOverflow)?;
        by_header.insert(header_offset, sample_index);
    }
    for entry in data.chunks_exact(16) {
        let id = [entry[0], entry[1], entry[2], entry[3]];
        let flags = word_at(entry, 4);
        let index_offset = word_at(entry, 8);
        let index_size = word_at(entry, 12);
        index_offset
            .checked_add(index_size)
            .ok_or(AviError::ArithmeticOverflow)?;
        let offset =
            usize::try_from(index_offset).map_err(|_| AviError::ArithmeticOverflow)?;
        let mut overflow = false;
        let mut header_found=false;
        let mut matched = None;
        for candidate in [
            movi_start.checked_add(offset),
            movi_children_start.checked_add(offset),
            Some(offset),
        ] {
            let Some(candidate) = candidate else {
                overflow = true;
                continue;
            };
            let Some(&sample_index) = by_header.get(&candidate) else {
                continue;
            };
            header_found=true;
            // A coincidental address match under another convention is not
            // a valid candidate unless the chunk identity AND size agree.
            let sample=&samples[sample_index];
            if sample.chunk_id!=id||sample.size!=index_size{continue;}
            if let Some(previous) = matched {
                if previous != sample_index {
                    return Err(AviError::AmbiguousIndexOffset);
                }
            } else {
                matched = Some(sample_index);
            }
        }
        let Some(sample_index) = matched else {
            return Err(if header_found{
                AviError::MismatchedIndexEntry
            }else if overflow {
                AviError::ArithmeticOverflow
            } else {
                AviError::InvalidIndexOffset
            });
        };
        let sample = &mut samples[sample_index];
        if sample.index_flags.is_some() {
            return Err(AviError::DuplicateIndexEntry);
        }
        if id != sample.chunk_id || index_size != sample.size {
            return Err(AviError::MismatchedIndexEntry);
        }
        sample.index_flags = Some(flags);
    }
    if samples.iter().any(|sample| sample.index_flags.is_none()) {
        return Err(AviError::IndexEntryCountMismatch);
    }
    Ok(())
}

fn decode_stream_header(data: &[u8]) -> Result<AviStreamHeader, AviError> {
    if data.len() != AVI_STREAM_HEADER_LEN {
        return Err(AviError::MalformedStreamHeader);
    }
    let header = AviStreamHeader {
        stream_type: [data[0], data[1], data[2], data[3]],
        codec: [data[4], data[5], data[6], data[7]],
        flags: word_at(data, 8),
        priority:u16::from_le_bytes(data[12..14].try_into().unwrap()),
        language:u16::from_le_bytes(data[14..16].try_into().unwrap()),
        initial_frames:word_at(data,16),
        scale: word_at(data, 20),
        rate: word_at(data, 24),
        start: word_at(data, 28),
        length: word_at(data, 32),
        suggested_buffer_size:word_at(data,36),
        quality:word_at(data,40),
        sample_size: word_at(data, 44),
    };
    if header.stream_type == [0; 4]
        || header.scale == 0
        || header.rate == 0
        || header.length == 0
        || header.suggested_buffer_size > 64*1024*1024
    {
        return Err(AviError::InvalidStreamHeader);
    }
    header
        .start
        .checked_add(header.length)
        .ok_or(AviError::ArithmeticOverflow)?;
    header
        .duration_micros()
        .ok_or(AviError::ArithmeticOverflow)?;
    Ok(header)
}

fn decode_stream_format<'a>(
    stream_type: [u8; 4],
    data: &'a [u8],
) -> Result<StreamFormat<'a>, AviError> {
    if &stream_type == b"vids" {
        Ok(StreamFormat::Video(decode_video_format(data)?))
    } else if &stream_type == b"auds" {
        Ok(StreamFormat::Audio(decode_audio_format(data)?))
    } else {
        Ok(StreamFormat::Other(data))
    }
}

fn decode_video_format<'a>(data: &'a [u8]) -> Result<BitmapInfoHeader<'a>, AviError> {
    if data.len() < BITMAP_INFO_HEADER_MIN_LEN {
        return Err(AviError::MalformedStreamFormat);
    }
    let header_size = word_at(data, 0);
    if header_size < BITMAP_INFO_HEADER_MIN_LEN as u32 || header_size as usize > data.len() {
        return Err(AviError::MalformedStreamFormat);
    }
    let width = word_at(data, 4) as i32;
    let height = word_at(data, 8) as i32;
    let planes = u16_at(data, 12);
    let bit_count = u16_at(data, 14);
    let compression = [data[16], data[17], data[18], data[19]];
    let image_size = word_at(data, 20);
    if width <= 0 || height == 0 || planes != 1 {
        return Err(AviError::InvalidVideoFormat);
    }
    Ok(BitmapInfoHeader {
        header_size,
        width,
        height,
        planes,
        bit_count,
        compression,
        image_size,
        extra: &data[header_size as usize..],
        raw: data,
    })
}
