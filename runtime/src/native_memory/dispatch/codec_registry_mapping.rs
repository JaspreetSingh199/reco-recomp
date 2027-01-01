#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    fn next_object_handle(&mut self)->Result<u32,String>{
        let handle=self.crt.next_object_handle;
        self.crt.next_object_handle=handle.checked_add(4).ok_or("native object handle exhaustion")?;
        Ok(handle)
    }
    fn registry_key(&self,handle:u32)->Option<(u32,String)>{
        if matches!(handle,0x80000000..=0x80000003){Some((handle,String::new()))}
        else{self.registry_handles.get(&handle).filter(|key|key.1.is_empty()||self.registry_keys.contains_key(*key)).cloned()}
    }
    fn registry_child(&self,handle:u32,child:u32)->Result<Option<(u32,String)>,String>{
        let Some((root,parent))=self.registry_key(handle)else{return Ok(None);};
        let child=if child==0{String::new()}else{self.bounded_native_string(child)?.to_ascii_lowercase()};
        let path=child.split('\\').filter(|p|!p.is_empty()).fold(parent,|mut path,part|{
            if !path.is_empty(){path.push('\\');}path.push_str(part);path
        });
        Ok(Some((root,path)))
    }
    fn registry_create_path(&mut self,key:&(u32,String)){
        let mut path=String::new();
        self.registry_keys.entry((key.0,path.clone())).or_default();
        for component in key.1.split('\\').filter(|p|!p.is_empty()){
            if !path.is_empty(){path.push('\\');}
            path.push_str(component);self.registry_keys.entry((key.0,path.clone())).or_default();
        }
    }
    fn native_registry(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "RegCloseKey"=>{
                if self.registry_handles.remove(&args[0]).is_some() || matches!(args[0],0x80000000..=0x80000003){Ok(0)}else{Ok(6)}
            }
            "RegOpenKeyA"=>self.native_registry("RegOpenKeyExA",&[args[0],args[1],0,0,args[2]]),
            "RegCreateKeyA"=>self.native_registry("RegCreateKeyExA",&[args[0],args[1],0,0,0,0,0,args[2],0]),
            "RegSetValueA"=>{
                if args[2]!=1||args[3]==0{return Ok(87);}
                let Some(key)=self.registry_child(args[0],args[1])?else{return Ok(6);};
                // REG_SZ: the legacy API uses the NUL terminator rather than cbData.
                let mut bytes=Vec::new();
                for i in 0..4096u32{
                    let byte=self.memory.read_bytes(args[3].checked_add(i).ok_or("registry string overflow")?,1)?[0];
                    bytes.push(byte);if byte==0{break;}
                }
                if bytes.last()!=Some(&0){return Ok(87);}
                self.registry_create_path(&key);
                self.registry_keys.get_mut(&key).unwrap().insert(String::new(),(1,bytes));
                Ok(0)
            }
            "RegQueryValueA"=>{
                if args[3]==0{return Ok(87);}
                let Some(key)=self.registry_child(args[0],args[1])?else{return Ok(6);};
                if !key.1.is_empty()&&!self.registry_keys.contains_key(&key){return Ok(2);}
                let mut bytes=match self.registry_keys.get(&key).and_then(|values|values.get("")){
                    Some((1,bytes))=>bytes.clone(),
                    Some(_)=>return Ok(13),
                    None=>vec![0],
                };
                if bytes.last()!=Some(&0){bytes.push(0);}
                let cap=if args[2]!=0{self.memory.read_u32(args[3])?}else{0};
                self.memory.write_u32(args[3],bytes.len() as u32)?;
                if args[2]==0{return Ok(0);}
                if cap<bytes.len() as u32{return Ok(234);}
                self.memory.write_bytes(args[2],&bytes)?;Ok(0)
            }
            "RegDeleteValueA"=>{
                let Some(key)=self.registry_key(args[0])else{return Ok(6);};
                let value=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                Ok(if self.registry_keys.get_mut(&key).and_then(|values|values.remove(&value)).is_some(){0}else{2})
            }
            "RegDeleteKeyA"=>{
                if args[1]==0{return Ok(87);}
                let Some(key)=self.registry_child(args[0],args[1])?else{return Ok(6);};
                if self.registry_key(args[0]).as_ref()==Some(&key){return Ok(87);}
                let prefix=format!("{}\\",key.1);
                if self.registry_keys.keys().any(|(root,path)|*root==key.0&&path.starts_with(&prefix)){return Ok(5);}
                if self.registry_keys.remove(&key).is_none(){return Ok(2);}
                // Deleted handles must not bind a later recreation of this path.
                self.registry_handles.retain(|_,open|open!=&key);
                Ok(0)
            }
            "RegEnumKeyExA"=>{
                if args[2]==0||args[3]==0||args[4]!=0||args[5]!=0&&args[6]==0{return Ok(87);}
                let Some((root,path))=self.registry_key(args[0])else{return Ok(6);};
                let prefix=if path.is_empty(){String::new()}else{format!("{path}\\")};
                let child=self.registry_keys.keys().filter_map(|(r,key)|{
                    if *r!=root{return None;}
                    key.strip_prefix(&prefix).filter(|s|!s.is_empty()&&!s.contains('\\'))
                }).nth(args[1] as usize).map(str::to_owned);
                let Some(child)=child else{return Ok(259);};
                let capacity=self.memory.read_u32(args[3])?;
                if capacity<=child.len() as u32{return Ok(234);}
                if args[5]!=0&&self.memory.read_u32(args[6])?==0{return Ok(234);}
                let mut bytes=child.into_bytes();bytes.push(0);
                self.memory.write_bytes(args[2],&bytes)?;
                self.memory.write_u32(args[3],bytes.len() as u32-1)?;
                if args[5]!=0{self.memory.write_bytes(args[5],&[0])?;}
                if args[6]!=0{self.memory.write_u32(args[6],0)?;}
                if args[7]!=0{self.memory.write_bytes(args[7],&[0;8])?;}
                Ok(0)
            }
            "RegOpenKeyExA" | "RegCreateKeyExA"=>{
                let create=name=="RegCreateKeyExA";
                let output=if create{args[7]}else{args[4]};
                if output==0{return Ok(87);}
                self.memory.write_u32(output,0)?;
                let Some((root,parent))=self.registry_key(args[0])else{return Ok(6);};
                let child=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                let mut path=parent;
                let full=child.split('\\').filter(|p|!p.is_empty()).fold(path.clone(),|mut p,part|{
                    if !p.is_empty(){p.push('\\');}p.push_str(part);p
                });
                let existed=full.is_empty() || self.registry_keys.contains_key(&(root,full));
                for component in child.split('\\').filter(|p|!p.is_empty()){
                    if !path.is_empty(){path.push('\\');}
                    path.push_str(component);
                    if create{self.registry_keys.entry((root,path.clone())).or_default();}
                }
                let key=(root,path);
                // Empty root keys always exist.
                if key.1.is_empty(){self.registry_keys.entry(key.clone()).or_default();}
                if !self.registry_keys.contains_key(&key){return Ok(2);}
                let handle=self.next_object_handle()?;
                self.registry_handles.insert(handle,key);
                self.memory.write_u32(output,handle)?;
                if create && args[8]!=0{
                    self.memory.write_u32(args[8],if existed{2}else{1})?;
                }
                Ok(0)
            }
            "RegSetValueExA"=>{
                if args[2]!=0 || args[5]>16*1024*1024{return Ok(87);}
                let Some(key)=self.registry_key(args[0])else{return Ok(6);};
                let value=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                let bytes=if args[5]==0{vec![]}else if args[4]==0{return Ok(87);}else{self.memory.read_bytes(args[4],args[5] as usize)?};
                self.registry_keys.entry(key).or_default().insert(value,(args[3],bytes));
                Ok(0)
            }
            "RegQueryValueExA"=>{
                if args[2]!=0 || args[5]==0{return Ok(87);}
                let Some(key)=self.registry_key(args[0])else{return Ok(6);};
                let value=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                let Some((kind,bytes))=self.registry_keys.get(&key).and_then(|v|v.get(&value)).cloned()else{return Ok(2);};
                let capacity=if args[4]==0{0}else{self.memory.read_u32(args[5])?};
                self.memory.write_u32(args[5],bytes.len() as u32)?;
                if args[3]!=0{self.memory.write_u32(args[3],kind)?;}
                if args[4]==0{return Ok(0);}
                if capacity<bytes.len() as u32{return Ok(234);}
                self.memory.write_bytes(args[4],&bytes)?;
                Ok(0)
            }
            _=>Err("unknown native registry API".into()),
        }
    }
    fn native_path(&self,ptr:u32)->Result<Option<Vec<u8>>,String>{
        if ptr==0{return Ok(None);}
        let raw=self.bounded_native_string(ptr)?;
        let normalized=crate::dispatch::full_guest_path(raw.as_bytes(),&self.guest_cwd);
        let allowed=normalized.as_ref().is_some_and(|path|path.starts_with(b"C:\\") || path.starts_with(b"D:\\"));
        if std::env::var_os("RECOIL_FILE_TRACE").is_some(){
            eprintln!("NATIVE_FILE_PATH input={raw:?} normalized={:?} allowed={allowed}",
                normalized.as_ref().map(|path|String::from_utf8_lossy(path)));
        }
        // C and D are the existing guest installation/media namespaces.
        // Shared providers resolve actual files under configured storage roots.
        Ok(normalized.filter(|_|allowed))
    }
    fn native_directory(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "SetCurrentDirectoryA"=>{
                let Some(path)=self.native_path(args[0])? else{self.crt.last_error=123;return Ok(0);};
                let path_text=String::from_utf8_lossy(&path);
                let attrs=crate::dispatch::guest_file_attributes(&path_text,self.crt.asset_root.as_deref());
                if attrs==u32::MAX || attrs&0x10==0{
                    self.crt.last_error=3;return Ok(0);
                }
                self.guest_cwd=path;
                Ok(1)
            }
            "GetCurrentDirectoryA"=>{
                let capacity=args[0] as usize;
                let mut bytes=self.guest_cwd.clone();
                let len=bytes.len();
                if capacity<=len{return Ok(len as u32+1);}
                if args[1]==0{self.crt.last_error=87;return Ok(0);}
                bytes.push(0);
                self.memory.write_bytes(args[1],&bytes)?;
                Ok(len as u32)
            }
            "GetFullPathNameA"=>{
                match crate::dispatch::guest_full_path_name_a(
                    &mut self.memory,&mut self.crt.last_error,args,&self.guest_cwd
                ).map_err(|error|format!("native full path: {error:?}"))?{
                    crate::dispatch::ProviderReturn::U32(value)=>Ok(value),
                    _=>Err("unexpected full path provider return".into()),
                }
            }
            _=>Err("unknown native directory API".into()),
        }
    }
    fn codec_object_name(&self,p:u32)->Result<Option<String>,String>{
        if p==0{Ok(None)}else{self.bounded_native_string(p).map(|s|if s.is_empty(){None}else{Some(s)})}
    }
    fn release_mapping_if_unused(&mut self,base:u32)->Result<(),String>{
        if self.mapping_objects.get(&base).is_some_and(|m|m.2==0)&&!self.mapping_handles.values().any(|&p|p==base){
            self.memory.free(base)?;
            self.mapping_objects.remove(&base);
        }
        Ok(())
    }
    fn close_codec_object(&mut self,h:u32)->Result<bool,String>{
        if let Some(base)=self.mapping_handles.remove(&h){
            self.release_mapping_if_unused(base)?;return Ok(true);
        }
        if let Some(id)=self.semaphore_handles.remove(&h){
            if !self.semaphore_handles.values().any(|&other|other==id){self.semaphore_objects.remove(&id);}
            return Ok(true);
        }
        Ok(false)
    }
    fn codec_mapping(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "CreateFileMappingA"=>{
                // Verified codec path: pagefile-backed PAGE_READWRITE, 32-bit size.
                if args[0]!=u32::MAX||args[1]!=0||args[2]!=4||args[3]!=0||args[4]==0||args[4]>64*1024*1024{
                    self.crt.last_error=87;return Ok(0);
                }
                let name=self.codec_object_name(args[5])?;
                if name.is_some()&&self.semaphore_objects.values().any(|s|s.0==name){self.crt.last_error=6;return Ok(0);}
                let existing=self.mapping_objects.iter().find_map(|(&p,m)|(name.is_some()&&m.0==name).then_some(p));
                let handle=self.next_object_handle()?;
                let base=if let Some(p)=existing{self.crt.last_error=183;p}else{
                    if self.mapping_objects.values().map(|m|u64::from(m.1)).sum::<u64>()+u64::from(args[4])>128*1024*1024{
                        self.crt.last_error=8;return Ok(0);
                    }
                    let p=match self.memory.allocate_aligned(args[4],65536){Ok(p)=>p,Err(_)=>{self.crt.last_error=8;return Ok(0);}};
                    // Anonymous native allocations are freshly zeroed by mmap.
                    self.mapping_objects.insert(p,(name,args[4],0));self.crt.last_error=0;p
                };
                self.mapping_handles.insert(handle,base);Ok(handle)
            }
            "OpenFileMappingA"=>{
                if args[0]!=2||args[2]==0{self.crt.last_error=87;return Ok(0);}
                let name=self.codec_object_name(args[2])?;
                let Some(base)=self.mapping_objects.iter().find_map(|(&p,m)|(name.is_some()&&m.0==name).then_some(p))else{
                    self.crt.last_error=2;return Ok(0);
                };
                let h=self.next_object_handle()?;self.mapping_handles.insert(h,base);Ok(h)
            }
            "MapViewOfFile"=>{
                let Some(&base)=self.mapping_handles.get(&args[0])else{self.crt.last_error=6;return Ok(0);};
                let m=self.mapping_objects.get_mut(&base).unwrap();
                // Whole writable views share the exact same backing address.
                // Partial, offset, read-only and copy-on-write views are not advertised.
                if args[1]!=2||args[2]!=0||args[3]!=0||args[4]!=0&&args[4]!=m.1{
                    self.crt.last_error=87;return Ok(0);
                }
                let Some(views)=m.2.checked_add(1)else{self.crt.last_error=8;return Ok(0);};
                m.2=views;Ok(base)
            }
            "UnmapViewOfFile"=>{
                let p=args[0];
                let Some(m)=self.mapping_objects.get_mut(&p).filter(|m|m.2!=0)else{self.crt.last_error=487;return Ok(0);};
                m.2-=1;self.release_mapping_if_unused(p)?;Ok(1)
            }
            _=>Err("unknown native codec mapping operation".into())
        }
    }

}
