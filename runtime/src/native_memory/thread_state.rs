#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy,Debug)]
enum NativeThreadState{Suspended,Ready,Running,Waiting(NativeWait),Finished(u32)}
 
#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy,Debug)]
enum NativeWait {
    Sleep(std::time::Instant),
    Join(u32,Option<std::time::Instant>),
    Critical(u32),
    Message,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeWait {
    fn ready(self,d:&NativeDispatch,now:std::time::Instant)->bool{
        match self{
            Self::Sleep(deadline)=>now>=deadline,
            Self::Join(id,deadline)=>matches!(d.threads.get(&id).map(|t|t.state),Some(NativeThreadState::Finished(_)))
                || deadline.is_some_and(|deadline|now>=deadline),
            Self::Critical(ptr)=>d.critical_sections.get(&ptr).is_none_or(|&(_,depth)|depth==0),
            Self::Message=>!d.crt.message_queue.is_empty(),
        }
    }
    fn timer(self)->bool{
        matches!(self,Self::Sleep(_)|Self::Join(_,Some(_)))
    }
}

#[cfg(all(target_os="linux",target_arch="x86"))]
#[repr(C,align(16))]
struct NativeFiberContext {
    // FXSAVE requires a 16-byte aligned 512-byte area. ESP is at byte 512.
    fx:[u8;512],
    esp:u32,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeFiberContext {
    fn new()->Self{
        let mut fx=[0;512];
        fx[..2].copy_from_slice(&0x037fu16.to_le_bytes());
        fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
        Self{fx,esp:0}
    }
}
#[cfg(all(target_os="linux",target_arch="x86"))]
struct NativeFiber {
    context:NativeFiberContext,
    stack:u32,
    teb:u32,
}

#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy)]
struct NativeThread{entry:u32,parameter:u32,stack_size:u32,state:NativeThreadState}

#[cfg(all(target_os="linux",target_arch="x86"))]
struct MovieSync {
    controller:u32,
    wall:u32,
    target:u32,
    audio:Option<u32>,
    had_audio:bool,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl MovieSync {
    fn select(state:&mut Option<Self>,controller:u32,wall:u32,previous:u32,audio:Option<u32>)->u32 {
        let valid=|v:u32|v<=i32::MAX as u32;
        let previous_valid=valid(previous);
        let wall=if valid(wall){wall}else{state.as_ref().filter(|s|s.controller==controller&&previous_valid).map_or(0,|s|s.wall)};
        let audio=audio.filter(|v|valid(*v));
        let reset=!previous_valid||state.as_ref().map_or(true,|s|s.controller!=controller);
        if reset {
            let target=audio.unwrap_or(wall).max(if previous_valid{previous}else{0});
            *state=Some(Self{controller,wall,target,audio,had_audio:audio.is_some()});
            return target;
        }
        let s=state.as_mut().unwrap();
        let base=s.target.max(previous);
        let target=match (s.audio,audio) {
            (Some(old),Some(now))=>base.saturating_add(now.saturating_sub(old)),
            (None,Some(now)) if !s.had_audio=>base.max(now),
            (None,Some(_))=>base,
            (_,None) if s.had_audio=>base.saturating_add(wall.saturating_sub(s.wall)),
            (_,None)=>base.max(wall),
        }.min(i32::MAX as u32);
        s.wall=wall;
        s.target=target;
        s.audio=audio;
        s.had_audio|=audio.is_some();
        target
    }
}
