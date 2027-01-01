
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
