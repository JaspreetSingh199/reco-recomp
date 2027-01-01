#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    pub(crate) fn invoke(&mut self,id:u32,stack:u32,ecx:u32)->Result<u32,String>{
        match self.invoke_boundary(id,stack,ecx)?{
            NativeBoundaryResult::Value(value)=>Ok(value),
            NativeBoundaryResult::Vfw(_)|NativeBoundaryResult::VfwClose(_)|NativeBoundaryResult::VfwFrame(_)=>Ok(crate::vfw::ICERR_UNSUPPORTED),
            NativeBoundaryResult::VfwOpen(handle)=>{self.crt.msvfw.release_hic(handle);Ok(0)},
            _=>Err("native guest callback requires active bridge".into()),
        }
    }
    fn invoke_boundary(&mut self,id:u32,stack:u32,ecx:u32)->Result<NativeBoundaryResult,String>{
        self.invoke_boundary_captured(id,stack,ecx,None)
    }
}
