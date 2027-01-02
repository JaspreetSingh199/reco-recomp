#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    fn owner_item_boundary(&self, op:&crate::dispatch::InternalProvider,
        args:&[u32])->Result<Option<NativeBoundaryResult>,String>{
        use crate::dispatch::*;
        if op==&InternalProvider::UserSendMessageA && has_owner_items(&self.crt,args[0]){
            return Ok(Some(NativeBoundaryResult::OwnerItemMessage(
                args.try_into().map_err(|_|"invalid owner-item message frame")?)));
        }
        if op==&InternalProvider::UserDestroyWindow && !owner_destroy_controls(&self.crt,args[0]).is_empty(){
            return Ok(Some(NativeBoundaryResult::DestroyOwnerWindow(args[0])));
        }
        Ok(None)
    }
}
