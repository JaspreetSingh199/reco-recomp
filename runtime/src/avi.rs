//! Bounded RIFF/AVI container primitives.
//!
//! This module only validates the RIFF/AVI envelope and iterates bounded
//! chunks (including LIST children). It intentionally does not interpret AVI
//! stream headers, index sample tables, decode frames or expose providers.

const RIFF_HEADER_LEN: usize = 12;
const CHUNK_HEADER_LEN: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AviError {
    TooShort,
    InvalidRiffSignature,
    InvalidAviSignature,
    InvalidRiffSize,
    SizeOverflow,
    TruncatedChunk,
    InvalidList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RiffChunk<'a> {
    pub id: [u8; 4],
    pub data: &'a [u8],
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
        Ok(Some(ListChunk {
            list_type,
            data: &self.data[4..],
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListChunk<'a> {
    pub list_type: [u8; 4],
    pub data: &'a [u8],
}

impl<'a> ListChunk<'a> {
    /// Iterate child chunks bounded by this LIST payload.
    pub fn chunks(&self) -> ChunkIter<'a> {
        ChunkIter::new(self.data)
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
}

impl<'a> ChunkIter<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            position: 0,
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
        let (payload_end, padded_end) =
            chunk_bounds(header_end, self.bytes.len(), size)?;
        let data = &self.bytes[header_end..payload_end];
        self.position = padded_end;
        Ok(Some(RiffChunk { id, data }))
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
    let end = checked_end(8, riff_size as usize, data.len())?;
    if &data[8..12] != b"AVI " {
        return Err(AviError::InvalidAviSignature);
    }
    Ok(RiffFile {
        chunks: ChunkIter::new(&data[RIFF_HEADER_LEN..end]),
    })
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
mod tests {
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
        };
        assert_eq!(short_list.as_list(), Err(AviError::InvalidList));
        assert_eq!(
            chunk_bounds(usize::MAX - 2, usize::MAX, u32::MAX),
            Err(AviError::SizeOverflow)
        );
    }
}
