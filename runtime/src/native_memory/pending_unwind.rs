#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct NativeUnwindRequest {
    target:u32,
    target_ip:u32,
    record_ptr:u32,
    value:u32,
    caller:u32,
    stack:u32,
    teb:Option<u32>,
    search_active:bool,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeUnwindRequest {
    fn same_stack_teb(self)->Result<u32,String>{
        if self.search_active{return Err("unwind during native SEH search unsupported".into());}
        if self.target_ip!=self.caller{return Err("native unwind context transfer unsupported".into());}
        self.teb.ok_or_else(||"native unwind requires active TEB".into())
    }
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_unwind_request_rejects_unsupported_transfers(){
    let request=NativeUnwindRequest{target:1,target_ip:2,record_ptr:0,value:3,caller:2,stack:4,teb:Some(5),search_active:false};
    assert_eq!(request.same_stack_teb().unwrap(),5);
    assert!(NativeUnwindRequest{target_ip:6,..request}.same_stack_teb().is_err());
    assert!(NativeUnwindRequest{search_active:true,..request}.same_stack_teb().is_err());
    assert!(NativeUnwindRequest{teb:None,..request}.same_stack_teb().is_err());
}
// Owned, single-consumption transfer state carried across the provider boundary.
#[cfg(all(target_os="linux",target_arch="x86"))]
struct PendingNativeUnwind {
    request:NativeUnwindRequest,
    context:Vec<u8>,
    chain:Vec<(u32,u32)>,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl PendingNativeUnwind {
    fn validate_stack(&self,low:u32,top:u32)->Result<(),String>{
        let frame=self.request.stack;
        let resume=frame.checked_add(20).ok_or("native unwind stack overflow")?;
        let capture=frame.checked_sub(36).ok_or("native unwind capture underflow")?;
        if low>=top||frame%4!=0||capture<low||resume>top{
            return Err("native unwind stack outside TEB bounds".into());
        }
        if self.context.len()!=716||self.context[196..200]!=resume.to_le_bytes(){
            return Err("native unwind context stack mismatch".into());
        }
        Ok(())
    }
    fn validate_owner(&self,active_teb:Option<u32>)->Result<u32,String>{
        let teb=self.request.same_stack_teb()?;
        if active_teb!=Some(teb){return Err("pending native unwind TEB changed".into());}
        Ok(teb)
    }
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn pending_native_unwind_checks_stack_bounds(){
    let mut pending=PendingNativeUnwind{
        request:NativeUnwindRequest{target:0x1800,target_ip:2,record_ptr:0,value:3,caller:2,stack:0x1100,teb:Some(5),search_active:false},
        context:vec![0;716],chain:vec![],
    };
    pending.context[196..200].copy_from_slice(&0x1114u32.to_le_bytes());
    assert!(pending.validate_stack(0x1000,0x2000).is_ok());
    assert!(pending.validate_stack(0x1100,0x2000).is_err());
    assert!(pending.validate_stack(0x1000,0x1110).is_err());
    assert!(pending.validate_stack(0x2000,0x1000).is_err());
    pending.context[196]=0;
    assert!(pending.validate_stack(0x1000,0x2000).is_err());
    pending.request.stack=u32::MAX-3;
    assert!(pending.validate_stack(0,u32::MAX).is_err());
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn pending_native_unwind_rejects_changed_owner(){
    let pending=PendingNativeUnwind{
        request:NativeUnwindRequest{target:1,target_ip:2,record_ptr:0,value:3,caller:2,stack:4,teb:Some(5),search_active:false},
        context:vec![0;716],chain:vec![],
    };
    assert_eq!(pending.validate_owner(Some(5)).unwrap(),5);
    assert!(pending.validate_owner(Some(6)).is_err());
    assert!(pending.validate_owner(None).is_err());
}
#[cfg(all(target_os="linux",target_arch="x86"))]
enum NativeBoundaryResult {
    Value(u32),
    #[cfg(feature="interactive")]
    FramePace(u32,std::time::Instant),
    Calls(Vec<crate::dispatch::GuestCall>,Option<u32>),
    DialogInit(crate::dispatch::GuestCall,u32),
    #[cfg(feature="interactive")]
    Modal(crate::dispatch::GuestCall),
    Vfw(crate::vfw::VfwDriverCall),
    VfwOpen(u32),
    VfwClose(u32),
    VfwFrame(crate::vfw::VfwFrameCall),
    Window(crate::dispatch::WindowCreation),
    Exit(u32),
    Exception{record:[u32;20],context:Vec<u8>,chain:Vec<(u32,u32)>},
    Unwind(PendingNativeUnwind),
    Sleep(u32),
    Join(u32,u32),
    Acquire(u32),
    ThreadExit(u32),
    WaitMessage,
    WaitEvents(Vec<u32>,bool,u32),
}

