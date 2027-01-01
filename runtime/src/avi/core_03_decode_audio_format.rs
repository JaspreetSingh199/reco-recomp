
fn decode_audio_format(data: &[u8]) -> Result<WaveFormat, AviError> {
    if data.len() < WAVE_FORMAT_MIN_LEN || data.len() == WAVE_FORMAT_MIN_LEN + 1 {
        return Err(AviError::MalformedStreamFormat);
    }
    let format_tag = u16_at(data, 0);
    let channels = u16_at(data, 2);
    let samples_per_second = word_at(data, 4);
    let avg_bytes_per_second = word_at(data, 8);
    let block_align = u16_at(data, 12);
    if format_tag == 0
        || channels == 0
        || samples_per_second == 0
        || avg_bytes_per_second == 0
        || block_align == 0
    {
        return Err(AviError::InvalidAudioFormat);
    }
    let (extra_size, extra) = if data.len() == WAVE_FORMAT_MIN_LEN {
        (0, &data[WAVE_FORMAT_MIN_LEN..])
    } else {
        let extra_size = u16_at(data, 16);
        let end = WAVE_FORMAT_MIN_LEN
            .checked_add(2)
            .and_then(|base| base.checked_add(extra_size as usize))
            .ok_or(AviError::SizeOverflow)?;
        if end > data.len() {
            return Err(AviError::MalformedStreamFormat);
        }
        (extra_size, &data[WAVE_FORMAT_MIN_LEN + 2..])
    };
    Ok(WaveFormat {
        format_tag,
        channels,
        samples_per_second,
        avg_bytes_per_second,
        block_align,
        extra_size,
        extra,
        raw: data,
    })
}

fn u16_at(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn word_at(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn decode_main_header(data: &[u8]) -> Result<AviMainHeader, AviError> {
    if data.len() != AVI_MAIN_HEADER_LEN {
        return Err(AviError::MalformedMainHeader);
    }
    let word = |offset: usize| {
        u32::from_le_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ])
    };
    let header = AviMainHeader {
        frame_duration_us: word(0),
        flags: word(12),
        total_frames: word(16),
        stream_count: word(24),
        width: word(32),
        height: word(36),
    };
    if header.frame_duration_us == 0
        || header.total_frames == 0
        || header.stream_count == 0
        || header.width == 0
        || header.height == 0
    {
        return Err(AviError::InvalidMainHeader);
    }
    header
        .width
        .checked_mul(header.height)
        .ok_or(AviError::ArithmeticOverflow)?;
    Ok(header)
}

fn checked_end(offset: usize, length: usize, limit: usize) -> Result<usize, AviError> {
    let end = offset
        .checked_add(length)
        .ok_or(AviError::SizeOverflow)?;
    if end > limit {
        return Err(AviError::TruncatedChunk);
    }
    Ok(end)
}

fn chunk_bounds(
    payload_start: usize,
    limit: usize,
    size: u32,
) -> Result<(usize, usize), AviError> {
    let size = usize::try_from(size).map_err(|_| AviError::SizeOverflow)?;
    let payload_end = checked_end(payload_start, size, limit)?;
    let padded_end = checked_end(payload_end, size & 1, limit)?;
    Ok((payload_end, padded_end))
}

#[cfg(test)]
pub(crate) fn synthetic_iv50_movie()->OwnedAviFile{tests::synthetic_iv50_movie()}

