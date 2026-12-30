//! Bounded RIFF/AVI container primitives.
//!
//! This module validates the RIFF/AVI envelope, iterates bounded chunks
//! (including LIST children), parses `avih` plus `strl`/`strh`/`strf` stream
//! metadata, indexes `movi`/`rec ` sample locations and resolves optional
//! legacy `idx1` entries. It intentionally does not support OpenDML indexes,
//! decode samples or expose providers.

use std::collections::BTreeMap;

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
    MissingMainHeader,
    DuplicateMainHeader,
    MalformedMainHeader,
    InvalidMainHeader,
    ArithmeticOverflow,
    MissingStreamHeader,
    DuplicateStreamHeader,
    MissingStreamFormat,
    DuplicateStreamFormat,
    MalformedStreamHeader,
    InvalidStreamHeader,
    MalformedStreamFormat,
    InvalidVideoFormat,
    InvalidAudioFormat,
    StreamCountMismatch,
    MissingMoviList,
    DuplicateMoviList,
    NestingTooDeep,
    SampleIndexLimit,
    InvalidSampleChunkId,
    InvalidStreamIndex,
    InvalidSampleChunkType,
    DuplicateIdx1,
    MalformedIdx1,
    InvalidIndexOffset,
    AmbiguousIndexOffset,
    DuplicateIndexEntry,
    MismatchedIndexEntry,
    IndexEntryCountMismatch,
}

/// Maximum number of sample entries collected from a `movi` list.
pub const MAX_SAMPLE_INDEX_ENTRIES: usize = 1_000_000;
/// Maximum nesting depth of `LIST rec ` containers inside `LIST movi`.
pub const MAX_MOVI_NESTING_DEPTH: usize = 8;
/// Legacy `idx1` flag marking a keyframe.
pub const AVIIF_KEYFRAME: u32 = 0x0000_0010;

pub const AVIF_HASINDEX: u32 = 0x0000_0010;
pub const AVIF_MUSTUSEINDEX: u32 = 0x0000_0020;
pub const AVIF_ISINTERLEAVED: u32 = 0x0000_0100;
pub const AVIF_TRUSTCKTYPE: u32 = 0x0000_0800;

const AVI_MAIN_HEADER_LEN: usize = 56;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AviMainHeader {
    pub frame_duration_us: u32,
    pub total_frames: u32,
    pub stream_count: u32,
    pub width: u32,
    pub height: u32,
    pub flags: u32,
}

impl AviMainHeader {
    pub fn has_index(&self) -> bool {
        self.flags & AVIF_HASINDEX != 0
    }

    pub fn must_use_index(&self) -> bool {
        self.flags & AVIF_MUSTUSEINDEX != 0
    }

    pub fn is_interleaved(&self) -> bool {
        self.flags & AVIF_ISINTERLEAVED != 0
    }

    pub fn trusts_chunk_type(&self) -> bool {
        self.flags & AVIF_TRUSTCKTYPE != 0
    }

    pub fn duration_micros(&self) -> u64 {
        u64::from(self.frame_duration_us) * u64::from(self.total_frames)
    }
}

const AVI_STREAM_HEADER_LEN: usize = 64;
const BITMAP_INFO_HEADER_MIN_LEN: usize = 40;
const WAVE_FORMAT_MIN_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AviStreamHeader {
    pub stream_type: [u8; 4],
    pub codec: [u8; 4],
    pub flags: u32,
    pub priority:u16,
    pub language:u16,
    pub initial_frames:u32,
    pub scale: u32,
    pub rate: u32,
    pub start: u32,
    pub length: u32,
    pub suggested_buffer_size:u32,
    pub quality:u32,
    pub sample_size: u32,
}

impl AviStreamHeader {
    pub fn duration_micros(&self) -> Option<u64> {
        u64::from(self.length)
            .checked_mul(u64::from(self.scale))?
            .checked_mul(1_000_000)?
            .checked_div(u64::from(self.rate))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitmapInfoHeader<'a> {
    pub header_size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bit_count: u16,
    pub compression: [u8; 4],
    pub image_size: u32,
    /// Bytes after the declared BITMAPINFOHEADER, preserving codec extras.
    pub extra: &'a [u8],
    /// Complete `strf` payload.
    pub raw: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaveFormat<'a> {
    pub format_tag: u16,
    pub channels: u16,
    pub samples_per_second: u32,
    pub avg_bytes_per_second: u32,
    pub block_align: u16,
    pub extra_size: u16,
    /// Codec-specific bytes after WAVEFORMAT/WAVEFORMATEX header.
    pub extra: &'a [u8],
    /// Complete `strf` payload.
    pub raw: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamFormat<'a> {
    Video(BitmapInfoHeader<'a>),
    Audio(WaveFormat<'a>),
    Other(&'a [u8]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AviStream<'a> {
    pub header: AviStreamHeader,
    pub format: StreamFormat<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AviSample {
    pub stream_index: u32,
    pub kind: SampleKind,
    pub chunk_id: [u8; 4],
    /// Absolute offset of the sample payload from the start of the input.
    pub offset: usize,
    pub size: u32,
    /// Matching legacy `idx1` flags, if an index is present.
    pub index_flags: Option<u32>,
}

impl AviSample {
    /// True when a video sample's matching `idx1` entry has `AVIIF_KEYFRAME`.
    pub fn is_keyframe(&self) -> bool {
        self.kind == SampleKind::Video
            && matches!(self.index_flags, Some(flags) if flags & AVIIF_KEYFRAME != 0)
    }
}

/// Size of the 32-bit `AVISTREAMINFOA` structure in bytes.
pub const AVISTREAMINFOA_LEN: usize = 140;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedAviStream {
    pub header: AviStreamHeader,
    /// Complete `strf` payload, including codec-specific bytes.
    pub format_bytes: Vec<u8>,
    /// Parsed video frame dimensions `(width, height)`, absent for non-video streams.
    pub video_dimensions: Option<(i32, i32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedAviFile {
    pub main_header: AviMainHeader,
    pub streams: Vec<OwnedAviStream>,
    pub samples: Vec<AviSample>,
    bytes: Vec<u8>,
}

impl OwnedAviFile {
    /// Validate and take ownership of the complete AVI bytes.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, AviError> {
        let main_header = parse_main_header(&bytes)?;
        let streams = parse_streams(&bytes)?
            .into_iter()
            .map(|stream| {
                let (format_bytes, video_dimensions) = match stream.format {
                    StreamFormat::Video(format) => (
                        format.raw.to_vec(),
                        Some((format.width, format.height)),
                    ),
                    StreamFormat::Audio(format) => (format.raw.to_vec(), None),
                    StreamFormat::Other(raw) => (raw.to_vec(), None),
                };
                OwnedAviStream {
                    header: stream.header,
                    format_bytes,
                    video_dimensions,
                }
            })
            .collect();
        let samples = parse_samples(&bytes)?;
        Ok(Self {
            main_header,
            streams,
            samples,
            bytes,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Select the first stream, or the zero-based index among streams of a type.
    pub fn select_stream(&self, stream_type: [u8; 4], index: u32) -> Option<usize> {
        if stream_type == [0; 4] {
            return (!self.streams.is_empty()).then_some(0);
        }
        let index = usize::try_from(index).ok()?;
        self.streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| stream.header.stream_type == stream_type)
            .nth(index)
            .map(|(stream_index, _)| stream_index)
    }
}

#[derive(Debug)]
pub struct AviStreamHandle {
    file: OwnedAviFile,
    stream_index: usize,
    references: u32,
}

impl AviStreamHandle {
    pub fn file(&self) -> &OwnedAviFile {
        &self.file
    }

    pub fn stream_index(&self) -> usize {
        self.stream_index
    }

    pub fn references(&self) -> u32 {
        self.references
    }

    pub fn header(&self) -> Option<&AviStreamHeader> {
        self.file.streams.get(self.stream_index).map(|stream| &stream.header)
    }

    /// Stream length in samples as a signed 32-bit `LONG`.
    pub fn length_samples(&self) -> Option<i32> {
        let stream = self.file.streams.get(self.stream_index)?;
        Some(stream.header.length as i32)
    }

    /// True when `position` lies within this stream's declared sample range.
    pub fn contains_sample_position(&self, position: i32) -> bool {
        let Some(stream) = self.file.streams.get(self.stream_index) else {
            return false;
        };
        let start = i64::from(stream.header.start);
        let end = start + i64::from(stream.header.length);
        let position = i64::from(position);
        position >= start && position < end
    }

    /// Preserved raw `strf` payload, including codec-specific extras.
    pub fn format_bytes(&self) -> Option<&[u8]> {
        self.file
            .streams
            .get(self.stream_index)
            .map(|stream| stream.format_bytes.as_slice())
    }

    /// Raw payload of a variable-sized sample, indexed within this stream.
    pub fn variable_sample_bytes(&self, relative_index: usize) -> Option<&[u8]> {
        let sample = self
            .file
            .samples
            .iter()
            .filter(|sample| sample.stream_index as usize == self.stream_index)
            .nth(relative_index)?;
        let start = sample.offset;
        let end = start.checked_add(usize::try_from(sample.size).ok()?)?;
        self.file.bytes.get(start..end)
    }

    /// Bounded decode start for retail IV50/Cinepak seeking. Sequential playback
    /// needs no reset; a backward/large seek restarts at an indexed keyframe
    /// (or the beginning of a stream without an index).
    pub fn movie_replay_start(&self,target:usize,previous:Option<usize>)->Option<(usize,bool)>{
        const MAX_REPLAY:usize=256;
        let header=self.header()?;
        if header.stream_type!=*b"vids"||!matches!(&header.codec,b"IV50"|b"cvid")||target>=header.length as usize{return None;}
        if let Some(last)=previous{
            if target>last&&target-last<=MAX_REPLAY&&self.variable_sample_bytes(target).is_some(){return Some((last+1,false));}
        }
        let mut keyframe=0;
        let mut found=false;
        for (index,sample) in self.file.samples.iter().filter(|s|s.stream_index as usize==self.stream_index).enumerate().take(target+1){
            if sample.is_keyframe()&&sample.size!=0{keyframe=index;}
            if index==target{found=true;}
        }
        if !found||target-keyframe>=MAX_REPLAY{return None;}
        Some((keyframe,true))
    }

    /// Total indexed byte length across all chunks for this stream.
    pub fn stream_byte_len(&self) -> Option<u64> {
        let mut total = 0u64;
        for sample in self
            .file
            .samples
            .iter()
            .filter(|sample| sample.stream_index as usize == self.stream_index)
        {
            total = total.checked_add(u64::from(sample.size))?;
        }
        Some(total)
    }

    /// Copy a byte range from the concatenated indexed chunks of this stream.
    pub fn stream_bytes(&self, offset: u64, length: usize) -> Option<Vec<u8>> {
        if length == 0 {
            return Some(Vec::new());
        }
        let mut out = Vec::with_capacity(length);
        let mut cursor = 0u64;
        let mut wanted = offset;
        for sample in self
            .file
            .samples
            .iter()
            .filter(|sample| sample.stream_index as usize == self.stream_index)
        {
            let size = u64::from(sample.size);
            let next = cursor.checked_add(size)?;
            if wanted >= next {
                cursor = next;
                continue;
            }
            let local = usize::try_from(wanted.checked_sub(cursor)?).ok()?;
            let remaining_in_sample = usize::try_from(size).ok()?.checked_sub(local)?;
            let take = remaining_in_sample.min(length.checked_sub(out.len())?);
            let start = sample.offset.checked_add(local)?;
            let end = start.checked_add(take)?;
            out.extend_from_slice(self.file.bytes.get(start..end)?);
            if out.len() == length {
                return Some(out);
            }
            wanted = next;
            cursor = next;
        }
        None
    }

    /// Serialize this stream's metadata in the 32-bit `AVISTREAMINFOA` layout.
    pub fn info_a_bytes(&self) -> Option<[u8; AVISTREAMINFOA_LEN]> {
        let stream = self.file.streams.get(self.stream_index)?;
        let header = stream.header;
        let mut out = [0u8; AVISTREAMINFOA_LEN];
        put_u32(&mut out, 0, u32::from_le_bytes(header.stream_type));
        put_u32(&mut out, 4, u32::from_le_bytes(header.codec));
        put_u32(&mut out, 8, header.flags);
        out[16..18].copy_from_slice(&header.priority.to_le_bytes());
        out[18..20].copy_from_slice(&header.language.to_le_bytes());
        put_u32(&mut out, 20, header.scale);
        put_u32(&mut out, 24, header.rate);
        put_u32(&mut out, 28, header.start);
        put_u32(&mut out, 32, header.length);
        put_u32(&mut out,36,header.initial_frames);
        put_u32(&mut out,40,header.suggested_buffer_size);
        put_u32(&mut out,44,header.quality);
        put_u32(&mut out, 48, header.sample_size);
        if let Some((width, height)) = stream.video_dimensions {
            // RECT is four 32-bit LONGs in AVISTREAMINFOA: left, top, right, bottom.
            put_u32(&mut out, 52, 0);
            put_u32(&mut out, 56, 0);
            put_u32(&mut out, 60, width as u32);
            put_u32(&mut out, 64, height as u32);
        }
        Some(out)
    }
}

fn put_u32(out: &mut [u8], offset: usize, value: u32) {
    out[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

const FIRST_AVI_STREAM_HANDLE: u32 = 0x7500_0000;
const MAX_OPEN_AVI_STREAMS: usize = 1024;

/// Owned AVI file/stream lifetime storage held in the shared compatibility state.
#[derive(Debug)]
pub struct AviState {
    streams: BTreeMap<u32, AviStreamHandle>,
    next_handle: u32,
}

impl Default for AviState {
    fn default() -> Self {
        Self {
            streams: BTreeMap::new(),
            next_handle: FIRST_AVI_STREAM_HANDLE,
        }
    }
}

impl AviState {
    pub fn open_stream(
        &mut self,
        file: OwnedAviFile,
        stream_index: usize,
    ) -> Option<u32> {
        if self.streams.len() >= MAX_OPEN_AVI_STREAMS
            || stream_index >= file.streams.len()
            || self.streams.contains_key(&self.next_handle)
        {
            return None;
        }
        let handle = self.next_handle;
        self.next_handle = handle.checked_add(4)?;
        self.streams.insert(
            handle,
            AviStreamHandle {
                file,
                stream_index,
                references: 1,
            },
        );
        Some(handle)
    }

    pub fn stream(&self, handle: u32) -> Option<&AviStreamHandle> {
        self.streams.get(&handle)
    }

    pub fn retain_stream(&mut self, handle: u32) -> Option<u32> {
        let entry = self.streams.get_mut(&handle)?;
        entry.references = entry.references.checked_add(1)?;
        Some(entry.references)
    }

    pub fn release_stream(&mut self, handle: u32) -> u32 {
        let Some(entry) = self.streams.get_mut(&handle) else {
            return 0;
        };
        entry.references = entry.references.saturating_sub(1);
        let references = entry.references;
        if references == 0 {
            self.streams.remove(&handle);
        }
        references
    }

    pub fn active_streams(&self) -> usize {
        self.streams.len()
    }

    pub fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }
}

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
        let hdrl = hdrl_body(&[(b"avih", avih)]);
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
}
