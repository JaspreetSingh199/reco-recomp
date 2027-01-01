#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    fn native_sync(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "CreateFileMappingA"|"OpenFileMappingA"|"MapViewOfFile"|"UnmapViewOfFile"=>self.codec_mapping(name,args),
            "CreateSemaphoreA"=>{
                if args[0]!=0||(args[1] as i32)<0||(args[2] as i32)<=0||args[1]>args[2]{self.crt.last_error=87;return Ok(0);}
                let name=self.codec_object_name(args[3])?;
                if name.is_some()&&self.mapping_objects.values().any(|m|m.0==name){self.crt.last_error=6;return Ok(0);}
                let existing=self.semaphore_objects.iter().find_map(|(&id,s)|(name.is_some()&&s.0==name).then_some(id));
                let h=self.next_object_handle()?;
                let id=if let Some(id)=existing{self.crt.last_error=183;id}else{
                    self.semaphore_objects.insert(h,(name,args[1],args[2]));self.crt.last_error=0;h
                };
                self.semaphore_handles.insert(h,id);Ok(h)
            }
            "ReleaseSemaphore"=>{
                let Some(&id)=self.semaphore_handles.get(&args[0])else{self.crt.last_error=6;return Ok(0);};
                let s=self.semaphore_objects.get_mut(&id).unwrap();
                if args[1]==0||args[1]>s.2-s.1{self.crt.last_error=298;return Ok(0);}
                if args[2]!=0{self.memory.write_u32(args[2],s.1)?;}
                s.1+=args[1];Ok(1)
            }
            "CreateEventA"=>{
                // Named cross-process events and security descriptors are not modeled.
                if args[0]!=0 || args[3]!=0{self.crt.last_error=87;return Ok(0);}
                let handle=self.next_object_handle()?;
                self.events.insert(handle,(args[1]!=0,args[2]!=0));
                Ok(handle)
            }
            "SetEvent" | "ResetEvent"=>{
                if let Some(event)=self.events.get_mut(&args[0]){event.1=name=="SetEvent";Ok(1)}
                else{self.crt.last_error=6;Ok(0)}
            }
            "WaitForSingleObject" | "WaitForMultipleObjects"=>{
                let Some((handles,all,ms))=self.event_wait_args(name,args)? else{return Ok(u32::MAX);};
                let value=self.poll_events(&handles,all)?;
                if value!=258{return Ok(value);}
                if ms==u32::MAX{return Err("native infinite event wait requires worker thread scheduling".into());}
                if ms!=0{std::thread::sleep(std::time::Duration::from_millis(ms.into()));}
                Ok(258)
            }
            "GetExitCodeThread"=>{
                let Some(thread)=self.crt.thread_handles.get(&args[0]).and_then(|id|self.threads.get(id))else{
                    self.crt.last_error=6;return Ok(0);
                };
                if args[1]==0{self.crt.last_error=87;return Ok(0);}
                let code=match thread.state{NativeThreadState::Finished(code)=>code,_=>259};
                self.memory.write_u32(args[1],code)?;
                Ok(1)
            }
            "CompareFileTime"=>{
                let a=u64::from_le_bytes(self.memory.read_bytes(args[0],8)?.try_into().unwrap());
                let b=u64::from_le_bytes(self.memory.read_bytes(args[1],8)?.try_into().unwrap());
                Ok(if a<b{u32::MAX}else if a>b{1}else{0})
            }
            "GetSystemDefaultLangID"=>Ok(0x0409),
            _=>Err("unknown native synchronization API".into()),
        }
    }
    fn event_wait_args(&mut self,name:&str,args:&[u32])->Result<Option<(Vec<u32>,bool,u32)>,String>{
        let (handles,all,ms)=if name=="WaitForSingleObject"{(vec![args[0]],false,args[1])}
            else{
                if args[0]==0 || args[0]>64 || args[1]==0{self.crt.last_error=87;return Ok(None);}
                let bytes=self.memory.read_bytes(args[1],args[0] as usize*4)?;
                (bytes.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect(),args[2]!=0,args[3])
            };
        if handles.iter().any(|h|!self.events.contains_key(h)&&!self.semaphore_handles.contains_key(h)){
            self.crt.last_error=6;return Ok(None);
        }
        if all && handles.iter().map(|h|self.semaphore_handles.get(h).copied().unwrap_or(*h)).collect::<std::collections::BTreeSet<_>>().len()!=handles.len(){
            self.crt.last_error=87;return Ok(None);
        }
        Ok(Some((handles,all,ms)))
    }
    fn wait_object_ready(&self,h:u32)->bool{
        if let Some(event)=self.events.get(&h){event.1}
        else{self.semaphore_handles.get(&h).and_then(|id|self.semaphore_objects.get(id)).is_some_and(|s|s.1!=0)}
    }
    fn consume_wait_object(&mut self,h:u32){
        if let Some(event)=self.events.get_mut(&h){if !event.0{event.1=false;}}
        else if let Some(id)=self.semaphore_handles.get(&h){self.semaphore_objects.get_mut(id).unwrap().1-=1;}
    }
    // Shared by the synchronous probe and cooperative bridge. Consume auto
    // reset events and semaphore counts only on a successful wait.
    fn poll_events(&mut self,handles:&[u32],all:bool)->Result<u32,String>{
        if handles.iter().any(|h|!self.events.contains_key(h)&&!self.semaphore_handles.contains_key(h)){
            self.crt.last_error=6;
            if let Some(teb)=self.active_teb{self.memory.write_u32(teb+0x34,6)?;}
            return Ok(u32::MAX);
        }
        if all && handles.iter().all(|&h|self.wait_object_ready(h)){
            for &handle in handles{self.consume_wait_object(handle);}
            return Ok(0);
        }
        if !all{
            if let Some(i)=handles.iter().position(|&h|self.wait_object_ready(h)){
                self.consume_wait_object(handles[i]);
                return Ok(i as u32);
            }
        }
        Ok(258)
    }
    fn acquire_critical(&mut self,p:u32)->Result<(),String>{
        let (owner,depth)=*self.critical_sections.get(&p).ok_or("uninitialized critical section")?;
        if depth!=0 && owner!=self.crt.thread_id{return Err("critical section owned by another thread".into());}
        let next=depth.checked_add(1).ok_or("critical section overflow")?;
        self.memory.write_u32(p+4,next-1)?;
        self.memory.write_u32(p+8,next)?;
        self.memory.write_u32(p+12,self.crt.thread_id)?;
        self.critical_sections.insert(p,(self.crt.thread_id,next));
        Ok(())
    }
    fn mirror_tls_from_teb(&mut self,teb:u32)->Result<(),String>{
        let count=self.crt.tls_slots.len().min(64);
        if count==0{return Ok(());}
        let bytes=self.memory.read_bytes_view(teb+0xe10,count*4)?;
        for (i,slot) in self.crt.tls_slots.iter_mut().take(count).enumerate(){
            if slot.is_some(){
                let value=u32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap());
                if self.crt.thread_id==1{*slot=Some(value);}
                else{self.crt.thread_tls.insert((self.crt.thread_id,i),value);}
            }
        }
        Ok(())
    }
    fn mirror_tls_to_teb(&mut self,teb:u32)->Result<(),String>{
        let count=self.crt.tls_slots.len().min(64);
        if count==0{return Ok(());}
        let mut bytes=[0u8;256];
        for (i,slot) in self.crt.tls_slots.iter().take(count).enumerate(){
            let value=if self.crt.thread_id==1{slot.unwrap_or(0)}
                else if slot.is_some(){self.crt.thread_tls.get(&(self.crt.thread_id,i)).copied().unwrap_or(0)}
                else{0};
            bytes[i*4..i*4+4].copy_from_slice(&value.to_le_bytes());
        }
        self.memory.write_bytes(teb+0xe10,&bytes[..count*4])
    }
    fn is_retail_movie_video_open(&self,caller:u32)->bool{
        caller==0x00463f15 && self.crt.main_module_base==0x00400000
            && self.memory.read_bytes(0x00463f09,12).is_ok_and(|b|b==[0x68,0x76,0x69,0x64,0x73,0x50,0x56,0xe8,0xb1,0x24,0x06,0x00])
    }
    fn is_retail_movie_pcm_read(&self,caller:u32)->bool{
        if self.crt.main_module_base!=0x00400000{return false;}
        let expected=match caller{
            0x0046429f=>[0xe8,0x2d,0x21,0x06,0,0x85,0xc0],
            0x0046433f=>[0xe8,0x8d,0x20,0x06,0,0x85,0xc0],
            0x004645a6=>[0xe8,0x26,0x1e,0x06,0,0x85,0xc0],
            0x00464608=>[0xe8,0xc4,0x1d,0x06,0,0x85,0xc0],
            _=>return false,
        };
        self.memory.read_bytes(caller-5,7).is_ok_and(|b|b==expected)
    }
}
