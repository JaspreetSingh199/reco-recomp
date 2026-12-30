//! Bounded Video for Windows codec registry and HIC lifecycle foundation.
//!
//! Registration is explicit and opt-in: callers must provide a module base,
//! a direct `DriverProc` entrypoint, and an executable-mapping predicate.
//! This module never loads side DLLs, resolves imports, calls a proprietary
//! `DriverProc`, or decodes frames. It builds validated `DriverProc` call
//! requests and tracks handle lifecycle; the native bridge performs the
//! actual five-argument stdcall and commits state after a successful call.

use std::collections::{BTreeMap,BTreeSet};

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

impl VfwState {
    /// Explicit registration of a codec module whose direct `DriverProc`
    /// export has been recovered from an already-authorised local PE image.
    /// `is_executable` must use the existing guest image mapping permissions.
    pub fn register_codec(
        &mut self,
        stream_type: u32,
        handler: u32,
        driver_proc: u32,
        module_base: u32,
        is_executable: impl FnOnce(u32) -> bool,
    ) -> Result<(), VfwError> {
        if stream_type == 0 || handler == 0 || module_base == 0 {
            return Err(VfwError::InvalidCodec);
        }
        if driver_proc == 0 || !is_executable(driver_proc) {
            return Err(VfwError::DriverProcNotExecutable);
        }
        let key = (stream_type, handler);
        if self.codecs.contains_key(&key) {
            return Err(VfwError::DuplicateCodec);
        }
        if self.codecs.len() >= MAX_REGISTERED_CODECS {
            return Err(VfwError::RegistryFull);
        }
        self.codecs.insert(
            key,
            RegisteredCodec {
                stream_type,
                handler,
                driver_proc,
                module_base,
            },
        );
        Ok(())
    }

    pub fn codec(&self, stream_type: u32, handler: u32) -> Option<&RegisteredCodec> {
        self.codecs.get(&(stream_type, handler))
    }

    pub fn codec_count(&self) -> usize {
        self.codecs.len()
    }

    /// Validate an `ICLocate` decompression request and allocate one bounded
    /// synthetic HIC. No driver callback is executed.
    pub fn locate(
        &mut self,
        stream_type: u32,
        handler: u32,
        mode: u32,
        input_format: u32,
        output_format: u32,
    ) -> Option<u32> {
        if stream_type != FOURCC_VIDC
            || mode != ICMODE_DECOMPRESS
            || handler == 0
            || input_format == 0
            || output_format == 0
        {
            return None;
        }
        let codec = *self.codecs.get(&(stream_type, handler))?;
        if self.quarantined_modules.contains(&codec.module_base) { return None; }
        if self.handles.len() >= MAX_OPEN_HIC
            || self.handles.contains_key(&self.next_handle)
        {
            return None;
        }
        let handle = self.next_handle;
        self.next_handle = handle.checked_add(4)?;
        self.handles.insert(
            handle,
            VfwHandle {
                codec,
                driver_id: 0,
                input_format,
                output_format,
                state: VfwHandleState::Located,
                in_flight: None,
                lifecycle_busy: false,
                last_decoded_output:None,
                last_movie_position:None,
                decoder_dirty:false,
            },
        );
        Some(handle)
    }

    pub fn hic(&self, handle: u32) -> Option<&VfwHandle> {
        self.handles.get(&handle)
    }

    pub fn active_hic(&self) -> usize {
        self.handles.len()
    }

    pub fn release_hic(&mut self, handle: u32) -> bool {
        if self.handles.get(&handle).is_some_and(|e|e.in_flight.is_some()||e.lifecycle_busy||e.driver_id!=0) { return false; }
        self.handles.remove(&handle).is_some()
    }

    pub fn clear_video_read(&mut self){self.last_video_read=None;}
    pub fn record_video_read(&mut self,buffer:u32,handler:u32,bytes:u32){
        self.record_video_read_at(buffer,handler,bytes,None);
    }
    pub fn take_video_read(&mut self,buffer:u32,handler:u32)->Option<u32>{
        self.take_video_read_at(buffer,handler).map(|(len,_)|len)
    }
    pub fn record_video_read_at(&mut self,buffer:u32,handler:u32,bytes:u32,origin:Option<VideoReadOrigin>){
        self.last_video_read=(buffer!=0).then_some((buffer,handler,bytes,origin));
    }
    pub fn take_video_read_at(&mut self,buffer:u32,handler:u32)->Option<(u32,Option<VideoReadOrigin>)>{
        let (b,h,len,origin)=self.last_video_read.take()?;
        (b==buffer&&h==handler).then_some((len,origin))
    }

    pub fn codec_available(&self,stream:u32,handler:u32)->bool{
        self.codec(stream,handler).is_some_and(|codec|self.attached_modules.contains(&codec.module_base)
            && !self.quarantined_modules.contains(&codec.module_base)
            && !self.handles.values().any(|e|e.codec.module_base==codec.module_base&&(e.lifecycle_busy||e.driver_id!=0)))
    }

    pub fn mark_module_attached(&mut self,module:u32){
        if self.codecs.values().any(|c|c.module_base==module){self.attached_modules.insert(module);}
    }
    /// A failed native lifecycle callback can leave module-global state unknown.
    /// Do not admit this module again within the same guest process.
    pub fn quarantine_module(&mut self,module:u32){
        self.quarantined_modules.insert(module);
    }
    // A single live or opening HIC per module prevents overlapping global
    // driver load/enable/free operations, including reentrant provider calls.
    pub fn reserve_open(&mut self,handle:u32)->Result<VfwHandle,VfwError>{
        let e=self.hic(handle).ok_or(VfwError::InvalidHandle)?;
        if e.state!=VfwHandleState::Located||!self.attached_modules.contains(&e.codec.module_base)||self.quarantined_modules.contains(&e.codec.module_base)||e.lifecycle_busy||e.driver_id!=0||e.in_flight.is_some()
            ||self.handles.iter().any(|(&other,v)|other!=handle&&v.codec.module_base==e.codec.module_base&&(v.lifecycle_busy||v.driver_id!=0)){
            return Err(VfwError::InvalidState);
        }
        let e=self.handles.get_mut(&handle).unwrap();e.lifecycle_busy=true;Ok(e.clone())
    }
    pub fn finish_open(&mut self,handle:u32,id:u32)->Result<(),VfwError>{
        let e=self.handles.get_mut(&handle).ok_or(VfwError::InvalidHandle)?;
        if !e.lifecycle_busy||e.driver_id!=0{return Err(VfwError::InvalidState);}
        if id==0{self.handles.remove(&handle);}else{e.driver_id=id;e.lifecycle_busy=false;}
        Ok(())
    }
    pub fn quarantine_open(&mut self,handle:u32,id:u32)->Result<(),VfwError>{
        if id==0{return Err(VfwError::InvalidState);}
        self.finish_open(handle,id)?;
        self.handles.get_mut(&handle).unwrap().state=VfwHandleState::Quarantined;
        Ok(())
    }
    pub fn reserve_close(&mut self,handle:u32)->Result<VfwHandle,VfwError>{
        let e=self.handles.get_mut(&handle).ok_or(VfwError::InvalidHandle)?;
        if self.quarantined_modules.contains(&e.codec.module_base)||e.lifecycle_busy||e.in_flight.is_some()||e.driver_id==0||matches!(e.state,VfwHandleState::Decompressing|VfwHandleState::Quarantined){return Err(VfwError::InvalidState);}
        e.lifecycle_busy=true;Ok(e.clone())
    }
    pub fn finish_close(&mut self,handle:u32,ended:bool,closed:bool)->Result<(),VfwError>{
        let e=self.handles.get_mut(&handle).ok_or(VfwError::InvalidHandle)?;
        if !e.lifecycle_busy||e.driver_id==0{return Err(VfwError::InvalidState);}
        if closed{self.handles.remove(&handle);}else{
            if ended{e.state=VfwHandleState::Located;e.last_decoded_output=None;e.last_movie_position=None;e.decoder_dirty=false;}
            e.lifecycle_busy=false;
        }
        Ok(())
    }

    /// Validate an `ICM_DECOMPRESS_BEGIN` request and build its five-argument
    /// `DriverProc` call without changing lifecycle state.
    pub fn begin_decompress_call(
        &self,
        handle: u32,
        input_format: u32,
        output_format: u32,
    ) -> Result<VfwDriverCall, VfwError> {
        let entry = self.handles.get(&handle).ok_or(VfwError::InvalidHandle)?;
        if entry.state != VfwHandleState::Located || entry.in_flight.is_some() || entry.lifecycle_busy {
            return Err(VfwError::InvalidState);
        }
        if input_format != entry.input_format || output_format != entry.output_format {
            return Err(VfwError::FormatMismatch);
        }
        let call = VfwDriverCall {
            driver_proc: entry.codec.driver_proc,
            handle,
            driver_id: entry.driver_id,
            message: ICM_DECOMPRESS_BEGIN,
            operation: VfwDriverOperation::BeginDecompress,
            lparam1: input_format,
            lparam2: output_format,
        };
        self.validate_driver_call(&call)?;
        Ok(call)
    }

    /// `ICM_DECOMPRESS_BEGIN` lifecycle transition after a successful driver
    /// return. Format pointers must be the ones accepted by `ICLocate`.
    pub fn begin_decompress(
        &mut self,
        handle: u32,
        input_format: u32,
        output_format: u32,
    ) -> Result<(), VfwError> {
        let call = self.begin_decompress_call(handle, input_format, output_format)?;
        self.complete_driver_call(&call, ICERR_OK)
    }

    /// Validate an `ICM_DECOMPRESS_END` request and build its `DriverProc`
    /// call without changing lifecycle state.
    pub fn end_decompress_call(&self, handle: u32) -> Result<VfwDriverCall, VfwError> {
        let entry = self.handles.get(&handle).ok_or(VfwError::InvalidHandle)?;
        if entry.state != VfwHandleState::DecompressInitialized || entry.in_flight.is_some() || entry.lifecycle_busy {
            return Err(VfwError::InvalidState);
        }
        let call = VfwDriverCall {
            driver_proc: entry.codec.driver_proc,
            handle,
            driver_id: entry.driver_id,
            message: ICM_DECOMPRESS_END,
            operation: VfwDriverOperation::EndDecompress,
            lparam1: 0,
            lparam2: 0,
        };
        self.validate_driver_call(&call)?;
        Ok(call)
    }

    /// `ICM_DECOMPRESS_END` lifecycle transition after a successful driver
    /// return. Returns the HIC to the located state.
    pub fn end_decompress(&mut self, handle: u32) -> Result<(), VfwError> {
        let call = self.end_decompress_call(handle)?;
        self.complete_driver_call(&call, ICERR_OK)
    }

    /// Revalidate a `DriverProc` request against the current HIC and codec
    /// before dispatching or committing it.
    pub fn validate_driver_call(&self, call: &VfwDriverCall) -> Result<(), VfwError> {
        let entry = self.handles.get(&call.handle).ok_or(VfwError::InvalidHandle)?;
        if self.quarantined_modules.contains(&entry.codec.module_base) { return Err(VfwError::InvalidState); }
        if entry.codec.driver_proc != call.driver_proc || entry.driver_id != call.driver_id {
            return Err(VfwError::InvalidCodec);
        }
        match call.operation {
            VfwDriverOperation::BeginDecompress => {
                if call.message != ICM_DECOMPRESS_BEGIN {
                    return Err(VfwError::InvalidCodec);
                }
                if entry.state != VfwHandleState::Located {
                    return Err(VfwError::InvalidState);
                }
                if call.lparam1 != entry.input_format || call.lparam2 != entry.output_format {
                    return Err(VfwError::FormatMismatch);
                }
            }
            VfwDriverOperation::EndDecompress => {
                if call.message != ICM_DECOMPRESS_END {
                    return Err(VfwError::InvalidCodec);
                }
                if entry.state != VfwHandleState::DecompressInitialized {
                    return Err(VfwError::InvalidState);
                }
                if call.lparam1 != 0 || call.lparam2 != 0 {
                    return Err(VfwError::FormatMismatch);
                }
            }
        }
        Ok(())
    }

    /// Reserve a live, initialized instance before leaving the provider boundary.
    /// Registration or synthetic HIC allocation alone never authorizes execution.
    pub fn start_driver_call(&mut self, call: &VfwDriverCall) -> Result<(), VfwError> {
        self.validate_driver_call(call)?;
        let entry = self.handles.get_mut(&call.handle).ok_or(VfwError::InvalidHandle)?;
        if entry.driver_id == 0 || entry.in_flight.is_some() || entry.lifecycle_busy {
            return Err(VfwError::InvalidState);
        }
        entry.in_flight = Some(*call);
        Ok(())
    }

    /// Always clear the reservation, including a failed call, without publishing
    /// the requested transition unless the actual signed driver result is zero.
    pub fn finish_driver_call(&mut self, call: &VfwDriverCall, result: u32) -> Result<(), VfwError> {
        let entry = self.handles.get_mut(&call.handle).ok_or(VfwError::InvalidHandle)?;
        if entry.in_flight != Some(*call) {
            return Err(VfwError::InvalidState);
        }
        entry.in_flight = None;
        self.complete_driver_call(call, result)
    }

    #[cfg(test)]
    pub(crate) fn test_set_open_driver_id(&mut self, handle: u32, id: u32) {
        self.handles.get_mut(&handle).unwrap().driver_id = id;
    }

    /// Commit the lifecycle transition associated with a validated driver call
    /// only after `DriverProc` returned `ICERR_OK`. Error returns are preserved
    /// by the caller and leave the handle state unchanged.
    pub fn complete_driver_call(
        &mut self,
        call: &VfwDriverCall,
        result: u32,
    ) -> Result<(), VfwError> {
        if result != ICERR_OK {
            return Ok(());
        }
        self.validate_driver_call(call)?;
        let entry = self
            .handles
            .get_mut(&call.handle)
            .ok_or(VfwError::InvalidHandle)?;
        entry.last_decoded_output=None;
        entry.last_movie_position=None;
        entry.decoder_dirty=false;
        match call.operation {
            VfwDriverOperation::BeginDecompress => {
                entry.state = VfwHandleState::DecompressInitialized;
            }
            VfwDriverOperation::EndDecompress => {
                entry.state = VfwHandleState::Located;
            }
        }
        Ok(())
    }

    /// Check whether one decompression call could be dispatched.
    pub fn ready_to_decompress(
        &self,
        handle: u32,
        input_format: u32,
        output_format: u32,
    ) -> Result<(), VfwError> {
        let entry = self.hic(handle).ok_or(VfwError::InvalidHandle)?;
        if self.quarantined_modules.contains(&entry.codec.module_base)||entry.state != VfwHandleState::DecompressInitialized {
            return Err(VfwError::InvalidState);
        }
        if input_format != entry.input_format || output_format != entry.output_format {
            return Err(VfwError::FormatMismatch);
        }
        Ok(())
    }

    pub fn reserve_frame(&mut self,request:&VfwFrameCall)->Result<VfwHandle,VfwError>{
        self.ready_to_decompress(request.handle,request.input_format,request.output_format)?;
        let e=self.hic(request.handle).ok_or(VfwError::InvalidHandle)?;
        if e.driver_id==0||e.lifecycle_busy||e.in_flight.is_some(){return Err(VfwError::InvalidState);}
        let e=e.clone();
        self.begin_frame(request.handle)?;
        let live=self.handles.get_mut(&request.handle).unwrap();
        live.last_decoded_output=None;live.last_movie_position=None;live.decoder_dirty=true;
        Ok(e)
    }

    /// Mark the start of a future frame decompression lifecycle. The current
    /// batch has no driver-call or decode path, so providers do not advance
    /// this state without executing an actual frame.
    pub fn begin_frame(&mut self, handle: u32) -> Result<(), VfwError> {
        let entry = self
            .handles
            .get_mut(&handle)
            .ok_or(VfwError::InvalidHandle)?;
        if entry.state != VfwHandleState::DecompressInitialized {
            return Err(VfwError::InvalidState);
        }
        entry.state = VfwHandleState::Decompressing;
        Ok(())
    }

    /// A zero-byte AVI video sample repeats the previous decoded image.
    /// No stale compressed bytes may reach the driver. Only the same
    /// persistent output buffer in the current decode lifecycle is accepted.
    pub fn repeat_frame(&self,request:&VfwFrameCall)->Result<(),VfwError>{
        self.ready_to_decompress(request.handle,request.input_format,request.output_format)?;
        let e=self.hic(request.handle).ok_or(VfwError::InvalidHandle)?;
        if !request.input_size_override||request.input_size!=0||e.driver_id==0||
            e.lifecycle_busy||e.in_flight.is_some()||
            e.last_decoded_output!=Some((request.output_data,request.output_size)){
            return Err(VfwError::InvalidState);
        }
        Ok(())
    }
    pub fn movie_cursor(&self,request:&VfwFrameCall)->(Option<VideoReadOrigin>,bool){
        let Some(entry)=self.hic(request.handle) else{return (None,false);};
        let matches=entry.last_decoded_output==Some((request.output_data,request.output_size));
        (if matches{entry.last_movie_position}else{None},entry.decoder_dirty)
    }
    pub fn note_repeat(&mut self,request:&VfwFrameCall)->Result<(),VfwError>{
        self.repeat_frame(request)?;
        self.handles.get_mut(&request.handle).unwrap().last_movie_position=request.movie_origin;
        Ok(())
    }
    pub fn complete_frame(&mut self,request:&VfwFrameCall,success:bool)->Result<(),VfwError>{
        self.end_frame(request.handle)?;
        let entry=self.handles.get_mut(&request.handle).unwrap();
        entry.last_decoded_output=success.then_some((request.output_data,request.output_size));
        entry.last_movie_position=if success{request.movie_origin}else{None};
        Ok(())
    }

    pub fn end_frame(&mut self, handle: u32) -> Result<(), VfwError> {
        let entry = self
            .handles
            .get_mut(&handle)
            .ok_or(VfwError::InvalidHandle)?;
        if entry.state != VfwHandleState::Decompressing {
            return Err(VfwError::InvalidState);
        }
        entry.state = VfwHandleState::DecompressInitialized;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOURCC_VIDS: u32 = fourcc(b"vids");

    #[test]
    fn failed_open_quarantine_cannot_decode_close_or_reopen_module(){
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x1000,0x2000,|_|true).unwrap();
        state.mark_module_attached(0x2000);
        let handle=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.reserve_open(handle).unwrap();
        state.quarantine_open(handle,7).unwrap();
        assert_eq!(state.hic(handle).unwrap().state,VfwHandleState::Quarantined);
        assert!(state.begin_decompress_call(handle,0x100,0x200).is_err());
        assert!(state.reserve_close(handle).is_err());
        assert!(!state.release_hic(handle));
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        let second=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        assert!(state.reserve_open(second).is_err());
        assert!(state.release_hic(second));
        assert_eq!(state.active_hic(),1);
    }

    #[test]
    fn video_read_length_is_single_use_and_matches_handler_and_buffer(){
        let mut s=VfwState::default();
        s.record_video_read(0x100,FOURCC_IV50,37);
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),Some(37));
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),None);
        s.record_video_read(0x100,FOURCC_IV50,37);
        assert_eq!(s.take_video_read(0x200,FOURCC_IV50),None);
        s.record_video_read(0x100,FOURCC_IV50,0);
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),Some(0));
        s.record_video_read(0x100,FOURCC_IV50,37);s.clear_video_read();
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),None);
    }

    #[test]
    fn codec_registration_validates_driverproc_and_bounds_registry() {
        let mut state = VfwState::default();
        assert_eq!(state.codec_count(), 0);
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0, 0x1000_0000, |_| true),
            Err(VfwError::DriverProcNotExecutable)
        );
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| false),
            Err(VfwError::DriverProcNotExecutable)
        );
        assert_eq!(
            state.register_codec(0, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true),
            Err(VfwError::InvalidCodec)
        );
        assert_eq!(
            state.register_codec(FOURCC_VIDC, 0, 0x1000_1000, 0x1000_0000, |_| true),
            Err(VfwError::InvalidCodec)
        );
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0, |_| true),
            Err(VfwError::InvalidCodec)
        );
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |address| {
                address == 0x1000_1000
            })
            .unwrap();
        assert_eq!(state.codec_count(), 1);
        assert_eq!(state.codec(FOURCC_VIDC, FOURCC_IV50).unwrap().driver_proc, 0x1000_1000);
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true),
            Err(VfwError::DuplicateCodec)
        );
        for index in state.codec_count()..MAX_REGISTERED_CODECS {
            state
                .register_codec(
                    FOURCC_VIDC,
                    0x0100_0000 + index as u32,
                    0x1000_2000 + index as u32,
                    0x1000_0000,
                    |_| true,
                )
                .unwrap();
        }
        assert_eq!(state.codec_count(), MAX_REGISTERED_CODECS);
        assert_eq!(
            state.register_codec(FOURCC_VIDC, 0x0200_0000, 0x2000_0000, 0x1000_0000, |_| true),
            Err(VfwError::RegistryFull)
        );
    }

    #[test]
    fn locate_tracks_bounded_hic_lifecycle_and_release() {
        let mut state = VfwState::default();
        assert_eq!(
            state.locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200),
            None
        );
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true)
            .unwrap();
        for (stream, handler, mode, input, output) in [
            (FOURCC_VIDC, FOURCC_IV50, 1, 0x100, 0x200),
            (FOURCC_VIDS, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200),
            (FOURCC_VIDC, 0, ICMODE_DECOMPRESS, 0x100, 0x200),
            (FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0, 0x200),
            (FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0),
        ] {
            assert_eq!(state.locate(stream, handler, mode, input, output), None);
        }
        assert_eq!(state.active_hic(), 0);
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        state.mark_module_attached(0x1000_0000);
        assert!(state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        let handle = state
            .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
            .unwrap();
        assert_eq!(handle, FIRST_HIC_HANDLE);
        assert_eq!(state.active_hic(), 1);
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);

        assert_eq!(
            state.begin_decompress(handle, 0x200, 0x100),
            Err(VfwError::FormatMismatch)
        );
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        state.begin_decompress(handle, 0x100, 0x200).unwrap();
        assert_eq!(
            state.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        assert_eq!(
            state.begin_decompress(handle, 0x100, 0x200),
            Err(VfwError::InvalidState)
        );
        state.ready_to_decompress(handle, 0x100, 0x200).unwrap();
        assert_eq!(
            state.ready_to_decompress(handle, 0x100, 0x300),
            Err(VfwError::FormatMismatch)
        );
        state.begin_frame(handle).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Decompressing);
        assert_eq!(
            state.begin_frame(handle),
            Err(VfwError::InvalidState)
        );
        assert_eq!(
            state.ready_to_decompress(handle, 0x100, 0x200),
            Err(VfwError::InvalidState)
        );
        state.end_frame(handle).unwrap();
        assert_eq!(
            state.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        state.end_decompress(handle).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        assert_eq!(
            state.end_decompress(handle),
            Err(VfwError::InvalidState)
        );
        assert!(state.release_hic(handle));
        assert!(!state.release_hic(handle));
        assert_eq!(state.active_hic(), 0);
        assert_eq!(
            state.ready_to_decompress(handle, 0x100, 0x200),
            Err(VfwError::InvalidHandle)
        );
        for method in [0u8, 1, 2, 3, 4] {
            let result = match method {
                0 => state.begin_decompress(handle, 0x100, 0x200),
                1 => state.end_decompress(handle),
                2 => state.ready_to_decompress(handle, 0x100, 0x200),
                3 => state.begin_frame(handle),
                _ => state.end_frame(handle),
            };
            assert_eq!(result, Err(VfwError::InvalidHandle));
        }
    }

    #[test]
    fn locate_enforces_bounded_hic_capacity() {
        let mut state = VfwState::default();
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true)
            .unwrap();
        for _ in 0..MAX_OPEN_HIC {
            assert!(state
                .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
                .is_some());
        }
        assert_eq!(state.active_hic(), MAX_OPEN_HIC);
        assert_eq!(
            state.locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200),
            None
        );
        let first = FIRST_HIC_HANDLE;
        assert!(state.release_hic(first));
        assert!(state
            .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
            .is_some());
        assert_eq!(state.active_hic(), MAX_OPEN_HIC);
    }

    #[test]
    fn module_quarantine_blocks_existing_initialized_decoder(){
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x10002000,0x10000000,|_|true).unwrap();
        state.mark_module_attached(0x10000000);
        let h=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.reserve_open(h).unwrap();
        state.finish_open(h,1).unwrap();
        state.begin_decompress(h,0x100,0x200).unwrap();
        let frame=VfwFrameCall{handle:h,flags:0,input_format:0x100,input_data:0x300,input_size:16,input_size_override:false,movie_origin:None,
            output_format:0x200,output_data:0x400,output_size:16};
        state.reserve_frame(&frame).unwrap();
        state.complete_frame(&frame,false).unwrap();
        state.quarantine_module(0x10000000);
        assert!(state.reserve_frame(&frame).is_err());
        assert!(state.end_decompress_call(h).is_err());
        assert!(state.reserve_close(h).is_err());
        assert!(!state.release_hic(h));
    }

    #[test]
    fn module_quarantine_rejects_existing_and_future_locate_requests() {
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x10002000,0x10000000,|_|true).unwrap();
        state.mark_module_attached(0x10000000);
        let h=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.quarantine_module(0x10000000);
        state.mark_module_attached(0x10000000);
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        assert!(state.reserve_open(h).is_err());
        assert!(state.release_hic(h));
        assert!(state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).is_none());
    }

    #[test]
    fn driver_calls_validate_five_arguments_and_error_returns() {
        let mut state = VfwState::default();
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_2000, 0x1000_0000, |_| true)
            .unwrap();
        let handle = state
            .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
            .unwrap();
        let begin = state.begin_decompress_call(handle, 0x100, 0x200).unwrap();
        assert_eq!(begin.arguments(), [0, DRIVER_PROC_HDRVR, ICM_DECOMPRESS_BEGIN, 0x100, 0x200]);
        assert_eq!(
            state.validate_driver_call(&begin),
            Ok(())
        );
        let mut wrong_driver = begin;
        wrong_driver.driver_proc = 0x1000_3000;
        assert_eq!(
            state.validate_driver_call(&wrong_driver),
            Err(VfwError::InvalidCodec)
        );
        let error = (-2i32) as u32;
        state.complete_driver_call(&begin, error).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        state.complete_driver_call(&begin, ICERR_OK).unwrap();
        assert_eq!(
            state.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        let end = state.end_decompress_call(handle).unwrap();
        assert_eq!(end.arguments(), [0, DRIVER_PROC_HDRVR, ICM_DECOMPRESS_END, 0, 0]);
        state.complete_driver_call(&end, ICERR_OK).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        assert_eq!(state.validate_driver_call(&begin), Ok(()));
        assert_eq!(
            state.validate_driver_call(&end),
            Err(VfwError::InvalidState)
        );
    }
}
