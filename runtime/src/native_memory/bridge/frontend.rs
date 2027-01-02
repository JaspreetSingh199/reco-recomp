    #[cfg(feature="interactive")]
    const FRONTEND_MANAGER:u32=0x004f3ca8;
    #[cfg(feature="interactive")]
    fn frontend_stack(memory:&live::LiveMemory)->Result<Vec<u32>,String>{
        let top=memory.read_u32(FRONTEND_MANAGER+0xc8)?;
        if top>=16{return Err("invalid manager stack index".into());}
        (0..=top).map(|i|memory.read_u32(FRONTEND_MANAGER+0xd8+4*i)).collect()
    }

    // Direct load follows the state-zero retail handler, excluding its dialog
    // selection/list ownership. The original loader and its second mission
    // restore remain retail-owned.
    #[cfg(feature="interactive")]
    unsafe fn maybe_frontend_load(p:*mut NativeDispatch,id:u32,frame:u32)->BridgeResult<()>{
        use crate::dispatch::{GuestCall,InternalProvider};
        let prepared=(||->Result<Option<_>,String>{
            let d=unsafe{&mut *p};
            let Some(request)=d.window.as_ref().and_then(|w|w.pending_load_game()) else{return Ok(None);};
            if d.crt.thread_id!=1 || d.active_teb.is_none(){return Ok(None);}
            if !d.frontend_image_verified || d.crt.main_module_base!=0x00400000{return Err("unrecognized retail image".into());}
            let is_peek=d.bindings.get(&id).and_then(|i|d.registry.registration(i))
                .is_some_and(|r|r.implementation==InternalProvider::UserPeekMessageA);
            if !is_peek || d.memory.read_u32(frame)?!=0x00442d4b ||
                d.memory.read_u32(frame+4)?!=FRONTEND_MANAGER+0x34{return Ok(None);}
            let m=&d.memory;
            // The manager pumps messages before its first queued screen is accepted.
            // -1 is the retail constructor's empty-stack sentinel, not corruption.
            if m.read_u32(FRONTEND_MANAGER+0xc8)?==u32::MAX{return Ok(None);}
            let stack=frontend_stack(m)?;
            if crate::frontend::new_game_pop_count(m.read_u32(FRONTEND_MANAGER+0xd0)?,
                m.read_u32(FRONTEND_MANAGER+0x144)?,&stack)!=Some(1){return Ok(None);}
            if !crate::frontend::save_still_available(request){return Err("save no longer available".into());}
            // No running mission, active retail load dialog, pending save path,
            // or uninitialized serialization manager may be reused.
            for addr in [0x004f3fc4,0x004f3fc8,0x004f3ea8,0x004f3ec4]{
                if m.read_u32(addr)?!=0{return Err(format!("non-idle load field {addr:08x}"));}
            }
            let serializer=m.read_u32(0x0056bf70)?;
            if serializer==0{return Ok(None);}
            m.check(serializer,0x34,false)?;
            for addr in [0x004f3ea8,0x004f3ec4,0x004edc6c] {m.check(addr,4,true)?;}
            for slot in [0x004e5d60,0x004e5d3c] {m.check(m.read_u32(slot)?,4,true)?;}
            let strdup=m.read_u32(0x004cc5e4)?;
            for target in [0x004a5c20,0x004c0050,0x00415630,0x004083c0,0x0042e170,0x00408390,
                0x00407eb0,0x00407e90,0x00407ef0,0x00407ec0,0x00407e50,0x00407e30,
                0x00407e80,0x00407e60,0x004434b0,0x00443160,strdup] {
                if !m.is_executable(target){return Err(format!("load target not executable {target:08x}"));}
            }
            for screen in stack.iter().copied().chain([0x004f3e80,0x004f3eb0]){
                let vt=m.read_u32(screen)?;
                for offset in [8u32,0xc,0x14,0x18,0x20]{
                    let target=m.read_u32(vt.checked_add(offset).ok_or("load screen vtable overflow")?)?;
                    if !m.is_executable(target){return Err("load screen vtable not executable".into());}
                }
            }
            Ok(Some((request,stack,strdup)))
        })();
        let (request,stack,strdup)=match prepared {
            Ok(Some(plan))=>plan,
            Ok(None)=>return Ok(()),
            Err(reason)=>{
                if let Some(w)=unsafe{(&mut *p).window.as_mut()}{w.finish_new_game(&format!("load preflight refused: {reason}; original menu restored"));}
                return Ok(());
            }
        };
        let bytes=request.guest_path();
        let scratch=match unsafe{(&mut *p).memory.allocate(bytes.len() as u32)}{
            Ok(addr)=>addr,
            Err(reason)=>{unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("load allocation refused: {reason}"));}return Ok(());}
        };
        if let Err(reason)=unsafe{(&mut *p).memory.write_bytes(scratch,&bytes)}{
            unsafe{(&mut *p).memory.free(scratch)}?;
            unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("load staging refused: {reason}"));}
            return Ok(());
        }
        // Consume before invoking guest code so imported providers cannot
        // reenter this transition. The loading overlay cannot cancel a mutation.
        unsafe{(&mut *p).window.as_mut().unwrap().begin_load_game();}
        let invoke=|target,abi,args:Vec<u32>|unsafe{call_guest_abi(p,&GuestCall{target,arguments:args},abi)};
        let result=(||->BridgeResult<bool>{
            if invoke(0x004a5c20,GuestCallAbi::Thiscall(scratch),vec![])?==0{return Ok(false);}
            if invoke(0x004c0050,GuestCallAbi::Thiscall(scratch),vec![])?==0 {
                return Err("retail save loader returned failure after entry".into());
            }
            invoke(0x00415630,GuestCallAbi::Cdecl0,vec![])?;
            // Reapply the values restored by the initial retail read, exactly
            // as the state-zero load handler does before queuing the mission.
            for (getter,transform,setter) in [
                (0x004083c0,Some(0x0042e170),0x00408390),
                (0x00407eb0,None,0x00407e90),(0x00407ef0,None,0x00407ec0),
                (0x00407e50,None,0x00407e30),(0x00407e80,None,0x00407e60)
            ]{
                let mut value=invoke(getter,GuestCallAbi::Cdecl0,vec![])?;
                if let Some(target)=transform {value=invoke(target,GuestCallAbi::Thiscall(value),vec![])?;}
                invoke(setter,GuestCallAbi::Thiscall(value),vec![])?;
            }
            let check_queue=|count:u32,event:Option<[u32;3]>|->Result<(),String>{
                let m=unsafe{&(*p).memory};
                if frontend_stack(m)?!=stack || m.read_u32(FRONTEND_MANAGER+0x144)?!=count{
                    return Err("load manager changed unexpectedly".into());
                }
                if let Some(expected)=event{
                    let tail=m.read_u32(FRONTEND_MANAGER+0x134)?;
                    let node=m.read_u32(tail.checked_sub(4).ok_or("invalid load queue tail")?)?;
                    let words=m.read_bytes(node,16)?;
                    for (word,value) in words[4..].chunks_exact(4).zip(expected){
                        if u32::from_le_bytes(word.try_into().unwrap())!=value{return Err("load event readback mismatch".into());}
                    }
                }
                Ok(())
            };
            check_queue(0,None)?;
            {
                let m=unsafe{&(*p).memory};
                if m.read_u32(0x004f3ec4)?!=0 || m.read_u32(0x004f3fc4)?!=0 || m.read_u32(0x004f3fc8)?!=0 {
                    return Err("load state changed during initial restore".into());
                }
            }
            // The retail game frees this path after its second load. Use the
            // same CRT allocator, never an address from the host scratch heap.
            let path=invoke(strdup,GuestCallAbi::Cdecl1,vec![scratch])?;
            if path==0{return Err("retail strdup failed".into());}
            {
                let m=unsafe{&mut (*p).memory};
                if m.read_bytes(path,bytes.len())?!=bytes{return Err("load path readback mismatch".into());}
                m.write_u32(0x004f3ec4,path)?;
                m.write_u32(0x004f3ea8,1)?;
            }
            invoke(0x004434b0,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![1])?;
            check_queue(1,Some([1,0,1]))?;
            invoke(0x00443160,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![0x004f3e80,0])?;
            check_queue(2,Some([3,0x004f3e80,0]))?;
            Ok(true)
        })();
        let freed=unsafe{(&mut *p).memory.free(scratch)};
        let result=finish_bridge_cleanup(result,freed);
        match result?{
            true=>{
                let d=unsafe{&mut *p};
                let copies=d.crt.ddraw.primary_copies;
                d.window.as_mut().unwrap().arm_load_presentation(copies);
                eprintln!("FRONTEND save loaded and campaign queued; waiting for retail game frame (primary copies={copies})");
            },
            false=>unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game("retail save access refused; original menu restored")},
        }
        Ok(())
    }

    // Called only after the real manager's empty PeekMessageA return. Never
    // call retail code from a Window::pump borrow or a worker callback.
    #[cfg(feature="interactive")]
    unsafe fn maybe_frontend_launch(p:*mut NativeDispatch,id:u32,frame:u32)->BridgeResult<()>{
        use crate::frontend::{new_game_pop_count,NAME_MAX};
        use crate::dispatch::{GuestCall,InternalProvider};
        let prepared=(||->Result<Option<_>,String>{
            let d=unsafe{&mut *p};
            let Some(request)=d.window.as_ref().and_then(|w|w.pending_new_game()) else{return Ok(None);};
            if d.crt.thread_id!=1 || d.active_teb.is_none(){return Ok(None);}
            if !d.frontend_image_verified || d.crt.main_module_base!=0x00400000 {
                return Err("unrecognized retail image; original menus restored".into());
            }
            let is_peek=d.bindings.get(&id).and_then(|i|d.registry.registration(i))
                .is_some_and(|r|r.implementation==InternalProvider::UserPeekMessageA);
            if !is_peek || d.memory.read_u32(frame)?!=0x00442d4b ||
                d.memory.read_u32(frame+4)?!=FRONTEND_MANAGER+0x34 {return Ok(None);}
            let m=&d.memory;
            if m.read_u32(FRONTEND_MANAGER+0xd0)?!=1 || m.read_u32(FRONTEND_MANAGER+0x144)?!=0{return Ok(None);}
            let stack=frontend_stack(m)?;
            if d.frontend_seen_stack.as_ref()!=Some(&stack){
                eprintln!("FRONTEND manager idle stack={stack:08x?}");
                d.frontend_seen_stack=Some(stack.clone());
            }
            let Some(pops)=new_game_pop_count(1,0,&stack) else{return Ok(None);};
            let name=request.name_bytes();
            if name.is_empty() || name.len()>NAME_MAX || !name.iter().all(|b|b.is_ascii_graphic() || *b==b' '){
                return Err("invalid player name; original menus restored".into());
            }
            let descriptor=m.read_u32(0x004e5d4c)?;
            let buffer=m.read_u32(descriptor)?;
            let capacity=m.read_u32(descriptor.checked_add(12).ok_or("name descriptor overflow")?)?;
            if capacity<=name.len() as u32{return Err("retail name capacity too small; original menus restored".into());}
            m.check(buffer,name.len()+1,true)?;
            let difficulty=m.read_u32(0x004e5d48)?;
            m.check(difficulty,4,true)?;
            let reset=m.read_u32(0x004f3a88)?;
            if reset!=0 {
                let inner=m.read_u32(reset.checked_add(4).ok_or("reset pointer overflow")?)?;
                let marker=inner.checked_add(0xf38).ok_or("reset marker overflow")?;
                m.check(marker,4,true)?;
            }
            m.check(0x004f3e84,4,true)?;
            for target in [0x00406cf0,0x00408120,0x00407f10,0x0042ee40,0x004434b0,0x00443160]{
                if !m.is_executable(target){return Err("retail frontend target not executable".into());}
            }
            // Manager queue/acceptance invokes virtual methods on these live
            // objects. Check the slots used by the known transition first.
            for screen in stack.iter().copied().chain([0x004f3e80]){
                let vt=m.read_u32(screen)?;
                for offset in [8u32,0xc,0x14,0x18,0x20]{
                    let target=m.read_u32(vt.checked_add(offset).ok_or("screen vtable overflow")?)?;
                    if !m.is_executable(target){return Err("retail screen vtable not executable".into());}
                }
            }
            Ok(Some((request,stack,pops,buffer,difficulty)))
        })();
        let (request,stack,pops,buffer,difficulty)=match prepared{
            Ok(Some(plan))=>plan,
            Ok(None)=>return Ok(()),
            Err(reason)=>{
                if let Some(w)=unsafe{(&mut *p).window.as_mut()}{w.finish_new_game(&format!("preflight refused: {reason}"));}
                return Ok(());
            }
        };
        // Allocate only temporary input; no direct writes to retail state.
        let scratch=match unsafe{(&mut *p).memory.allocate(request.name.len() as u32)}{
            Ok(addr)=>addr,
            Err(reason)=>{
                unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("name allocation refused: {reason}")); }
                return Ok(());
            }
        };
        if let Err(reason)=unsafe{(&mut *p).memory.write_bytes(scratch,&request.name)}{
            unsafe{(&mut *p).memory.free(scratch)}?;
            unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("name staging refused: {reason}")); }
            return Ok(());
        }
        // Consume before any reentrant callback. After the first mutating call,
        // an error is fatal rather than replaying against partially changed state.
        unsafe{(&mut *p).window.as_mut().unwrap().take_new_game();}
        eprintln!("FRONTEND manager plan stack={stack:08x?} pops={pops} difficulty={}",request.difficulty.value());
        let invoke=|target,abi,args:Vec<u32>| unsafe{call_guest_abi(p,&GuestCall{target,arguments:args},abi)};
        let result=(||->BridgeResult<()>{
            invoke(0x00406cf0,GuestCallAbi::Cdecl0,vec![])?;
            invoke(0x00408120,GuestCallAbi::Thiscall(scratch),vec![])?;
            invoke(0x00407f10,GuestCallAbi::Thiscall(request.difficulty.value()),vec![])?;
            {
                let m=unsafe{&(*p).memory};
                let name=request.name_bytes();
                if m.read_bytes(buffer,name.len()+1)?.as_slice()!=&request.name[..name.len()+1] ||
                    m.read_u32(difficulty)?!=request.difficulty.value(){return Err("retail selection readback mismatch".into());}
                let actual = m.read_u32(difficulty)?;
                eprintln!("RETAIL_DIFFICULTY verified={} value={} stage=selection-readback", match actual { 0 => "Easy", 1 => "Normal", 2 => "Hard", _ => "Unknown" }, actual);
            }
            invoke(0x0042ee40,GuestCallAbi::Thiscall(0x004f3e80),vec![1])?;
            let check_queue=|expected:u32,event:Option<(u32,u32,u32)>|->Result<(),String>{
                let m=unsafe{&(*p).memory};
                if frontend_stack(m)?!=stack || m.read_u32(FRONTEND_MANAGER+0x144)?!=expected {
                    return Err("retail manager changed unexpectedly during event submission".into());
                }
                if let Some((kind,screen,param))=event {
                    let tail=m.read_u32(FRONTEND_MANAGER+0x134)?;
                    let node=m.read_u32(tail.checked_sub(4).ok_or("invalid manager queue tail")?)?;
                    let words=m.read_bytes(node,16)?;
                    let expected=[kind,screen,param];
                    for (word,value) in words[4..].chunks_exact(4).zip(expected){
                        if u32::from_le_bytes(word.try_into().unwrap())!=value {return Err("retail manager event readback mismatch".into());}
                    }
                }
                Ok(())
            };
            check_queue(0,None)?;
            for i in 0..pops{
                invoke(0x004434b0,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![1])?;
                check_queue((i+1) as u32,Some((1,0,1)))?;
            }
            invoke(0x00443160,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![0x004f3e80,0])?;
            check_queue((pops+1) as u32,Some((3,0x004f3e80,0)))?;
            Ok(())
        })();
        let freed=unsafe{(&mut *p).memory.free(scratch)};
        finish_bridge_cleanup(result,freed)?;
        unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game("new game queued; retail briefing/loading owns transition");}
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn frontend_guest_call_abi_ecx_and_callee_cleanup(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Synthetic leaf routines: return ECX + stack args, then callee cleans.
        let zero=d.memory.map_thunks(&[0x89,0xc8,0xc3]).unwrap();
        let one=d.memory.map_thunks(&[0x89,0xc8,0x03,0x44,0x24,0x04,0xc2,0x04,0x00]).unwrap();
        let two=d.memory.map_thunks(&[0x89,0xc8,0x03,0x44,0x24,0x04,0x03,0x44,0x24,0x08,0xc2,0x08,0x00]).unwrap();
        let reset=d.memory.map_thunks(&[0xb8,7,0,0,0,0xc3]).unwrap();
        let cdecl_one=d.memory.map_thunks(&[0x8b,0x44,0x24,0x04,0xc3]).unwrap();
        let p=&mut d as *mut NativeDispatch;
        for (target,arguments,expected) in [(zero,vec![],10),(one,vec![20],30),(two,vec![20,30],60)]{
            let call=crate::dispatch::GuestCall{target,arguments};
            assert_eq!(unsafe{call_guest_abi(p,&call,GuestCallAbi::Thiscall(10))}.unwrap(),expected);
        }
        let call=crate::dispatch::GuestCall{target:reset,arguments:vec![]};
        assert_eq!(unsafe{call_guest_abi(p,&call,GuestCallAbi::Cdecl0)}.unwrap(),7);
        for value in [123,456] {
            let call=crate::dispatch::GuestCall{target:cdecl_one,arguments:vec![value]};
            assert_eq!(unsafe{call_guest_abi(p,&call,GuestCallAbi::Cdecl1)}.unwrap(),value);
        }
    }

