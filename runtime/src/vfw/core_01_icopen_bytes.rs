
pub const fn fourcc(tag: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*tag)
}

pub const FOURCC_VIDC: u32 = fourcc(b"vidc");
#[allow(dead_code)]
pub const FOURCC_IV50: u32 = fourcc(b"IV50");
pub const ICMODE_DECOMPRESS: u32 = 2;
pub const ICM_DECOMPRESS_QUERY:u32=0x400b;
pub const ICM_DECOMPRESS_BEGIN: u32 = 0x400c;
pub const DRV_LOAD:u32=1;
pub const DRV_ENABLE:u32=2;
pub const DRV_OPEN:u32=3;
pub const DRV_CLOSE:u32=4;
pub const DRV_DISABLE:u32=5;
pub const DRV_FREE:u32=6;
pub const ICOPEN_SIZE:u32=36;
pub fn icopen_bytes(codec:RegisteredCodec)->[u8;36]{
    let mut bytes=[0;36];
    for (i,v) in [36,codec.stream_type,codec.handler,0x0104,ICMODE_DECOMPRESS,0,0,0,0].into_iter().enumerate(){
        bytes[i*4..i*4+4].copy_from_slice(&v.to_le_bytes());
    }
    bytes
}
pub const ICM_DECOMPRESS_END: u32 = 0x400e;
pub const ICM_DECOMPRESS:u32=0x400d;
pub const ICDECOMPRESS_SIZE:u32=24;
/// MSVFW32's direct DriverProc path pushes `1` as `hdrvr`.
pub const DRIVER_PROC_HDRVR: u32 = 1;
pub const DRIVER_PROC_ARGUMENT_COUNT: usize = 5;

pub const ICERR_OK: u32 = 0;
pub const ICERR_UNSUPPORTED: u32 = (-1i32) as u32;
pub const ICERR_BADHANDLE: u32 = (-8i32) as u32;
pub const ICERR_BADPARAM: u32 = (-6i32) as u32;
// Internal not-ready condition maps to the standard ICERR_ERROR.
pub const ICERR_NOTREADY: u32 = (-100i32) as u32;

const FIRST_HIC_HANDLE: u32 = 0x7600_0000;
const MAX_REGISTERED_CODECS: usize = 64;
const MAX_OPEN_HIC: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfwError {
    InvalidCodec,
    DriverProcNotExecutable,
    DuplicateCodec,
    RegistryFull,
    InvalidHandle,
    InvalidState,
    FormatMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredCodec {
    pub stream_type: u32,
    pub handler: u32,
    pub driver_proc: u32,
    pub module_base: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfwHandleState {
    Located,
    DecompressInitialized,
    Decompressing,
    /// Open returned an ID but query/rollback failed; never expose to guest.
    Quarantined,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfwHandle {
    pub codec: RegisteredCodec,
    /// HIC instance field passed as `dwDriverId` on the direct `DriverProc`
    /// path. Zero until a future driver-open initialization sequence exists.
    pub driver_id: u32,
    pub input_format: u32,
    pub output_format: u32,
    pub state: VfwHandleState,
    in_flight: Option<VfwDriverCall>,
    frame_in_flight: Option<VfwFrameCall>,
    lifecycle_busy: bool,
    last_decoded_output:Option<(u32,u32)>,
    last_movie_position:Option<VideoReadOrigin>,
    decoder_dirty:bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfwDriverOperation {
    BeginDecompress,
    EndDecompress,
}

/// Validated request for the verified 32-bit `DriverProc` stdcall ABI:
/// `(dwDriverId, hdrvr, msg, lParam1, lParam2)`, callee-pops 20 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VfwFrameCall {
    pub handle:u32,
    pub flags:u32,
    pub input_format:u32,
    pub input_data:u32,
    pub input_size:u32,
    pub input_size_override:bool,
    pub movie_origin:Option<VideoReadOrigin>,
    pub output_format:u32,
    pub output_data:u32,
    pub output_size:u32,
}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct VideoReadOrigin {pub stream:u32,pub index:usize}

impl VfwFrameCall {
    pub fn bytes(&self)->[u8;24]{
        let mut out=[0;24];
        for (i,v) in [self.flags,self.input_format,self.input_data,self.output_format,self.output_data,0].into_iter().enumerate(){
            out[i*4..i*4+4].copy_from_slice(&v.to_le_bytes());
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VfwDriverCall {
    pub driver_proc: u32,
    pub handle: u32,
    pub driver_id: u32,
    pub message: u32,
    pub operation: VfwDriverOperation,
    pub lparam1: u32,
    pub lparam2: u32,
}

impl VfwDriverCall {
    pub fn arguments(&self) -> [u32; DRIVER_PROC_ARGUMENT_COUNT] {
        [
            self.driver_id,
            DRIVER_PROC_HDRVR,
            self.message,
            self.lparam1,
            self.lparam2,
        ]
    }
}

/// Shared MSVFW32 compatibility state stored in `CrtState`.
#[derive(Debug)]
pub struct VfwState {
    codecs: BTreeMap<(u32, u32), RegisteredCodec>,
    handles: BTreeMap<u32, VfwHandle>,
    next_handle: u32,
    attached_modules: BTreeSet<u32>,
    quarantined_modules: BTreeSet<u32>,
    last_video_read:Option<(u32,u32,u32,Option<VideoReadOrigin>)>,
}

impl Default for VfwState {
    fn default() -> Self {
        Self {
            codecs: BTreeMap::new(),
            handles: BTreeMap::new(),
            next_handle: FIRST_HIC_HANDLE,
            attached_modules: BTreeSet::new(),
            quarantined_modules: BTreeSet::new(),
            last_video_read:None,
        }
    }
}
