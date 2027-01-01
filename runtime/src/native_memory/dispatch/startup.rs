#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    pub(crate) fn new(registry:crate::dispatch::GuestCallRegistry)->Self{
        Self{registry,crt:Default::default(),memory:Default::default(),bindings:BTreeMap::new(),active_teb:None,critical_sections:BTreeMap::new(),command_lines:[0;2],global_blocks:BTreeMap::new(),local_blocks:BTreeMap::new(),
            provider_modules:BTreeMap::new(),provider_exports:BTreeMap::new(),next_dynamic_id:0x4000_0000,
            registry_keys:BTreeMap::new(),registry_handles:BTreeMap::new(),events:BTreeMap::new(),mapping_objects:BTreeMap::new(),mapping_handles:BTreeMap::new(),semaphore_objects:BTreeMap::new(),semaphore_handles:BTreeMap::new(),guest_cwd:b"C:\\".to_vec(),seh_search_active:false,dialog_counts:BTreeMap::new(),movie_sync:None,cooperative_threads:std::env::var_os("RECOIL_NATIVE_COOPERATIVE_THREADS").is_some(),threads:BTreeMap::new(),next_thread_id:2,
            fibers:BTreeMap::new(),main_context:std::ptr::null_mut(),main_teb:None,active_selector:None,last_worker:0,
            #[cfg(feature="interactive")] frontend_image_verified:false,
            #[cfg(feature="interactive")] frontend_seen_stack:None,
            #[cfg(feature="interactive")] window:None,
            #[cfg(feature="interactive")] next_window_pump:std::time::Instant::now(),
        }
    }
    #[cfg(feature="interactive")]
    pub(crate) fn set_frontend_image_verified(&mut self,verified:bool){self.frontend_image_verified=verified;}
    pub(crate) fn set_retail_ui_scale(&mut self,scale:u32){self.crt.retail_ui_scale=scale; }
    #[cfg(feature="interactive")]
    pub(crate) fn enable_window(&mut self,fullscreen:bool)->Result<(),String>{
        self.window=Some(crate::live::Window::open(fullscreen)?);
        self.crt.live=Some(crate::live::Input::default());
        self.next_window_pump=std::time::Instant::now();
        Ok(())
    }
    fn primary_frame(crt:&crate::dispatch::CrtState,memory:&live::LiveMemory)->Result<Option<(u32,u32,Vec<u8>)>,String>{
        let Some(surface)=crt.ddraw.surfaces.get(&crt.ddraw.primary) else{return Ok(None);};
        if surface.lost || surface.locked || surface.dc_count!=0{return Ok(None);}
        let palette=crt.ddraw.palettes.get(&surface.palette);
        #[cfg(feature="d3d2-gpu-test")]
        let _timing=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::Convert);
        let pixels=crate::dispatch::ddraw_surface_to_bgra(memory,surface,palette).map_err(|e|format!("native frame conversion: {e:?}"))?;
        Ok(Some((surface.width,surface.height,pixels)))
    }
    #[cfg(feature="interactive")]
    fn service_window(window:&mut Option<crate::live::Window>,crt:&mut crate::dispatch::CrtState,
        memory:&live::LiveMemory,next:&mut std::time::Instant)->Result<bool,String>{
        let Some(window)=window.as_mut() else{return Ok(true);};
        // Modal loop owns the SDL queue and presentation while callbacks run.
        if crt.modal_dialog.is_some(){return Ok(true);}
        let now=std::time::Instant::now();
        if now<*next{return Ok(true);}
        *next=now+std::time::Duration::from_millis(2);
        #[cfg(feature="d3d2-gpu-test")]
        let _timing=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::NativePump);
        if !window.pump(crt)?{return Ok(false);}
        if window.frame_due() && window.primary_refresh_needed(crt.ddraw.primary,crt.ddraw.primary_copies,now){
            // A fresh primary copy after the queued load is the presentation
            // signal; retail manager and save-pointer lifetimes are unrelated.
            let ready=window.load_frame_ready(crt.ddraw.primary_copies);
            let frame=if !window.frontend_visible() || ready {Self::primary_frame(crt,memory)?}else{None};
            if ready && frame.as_ref().is_some_and(|(_,_,pixels)|crate::frontend::nonuniform_frame(pixels) && !crate::frontend::green_loading_frame(pixels)){
                window.reveal_load_frame();
            }
            // Keep the previous displayed image during a guest surface lock.
            if window.frontend_visible() || frame.is_some() || crt.ddraw.primary==0{
                window.present(crt,frame)?;
                window.note_primary_present(crt.ddraw.primary,crt.ddraw.primary_copies);
            }
        }
        Ok(true)
    }
    pub(crate) fn bind(&mut self,id:u32,identity:crate::dispatch::ImportIdentity,dispatcher:u32)->Result<Vec<u8>,String>{
        if id==0 || self.bindings.contains_key(&id){return Err("duplicate or zero native binding".into());}
        let r=self.registry.registration(&identity).ok_or("not a callable provider")?;
        // Initially admit only the provider whose native behavior has been tested.
        if !self.approved(&identity) {
            return Err("provider not yet approved for native dispatch".into());
        }
        let code=if r.implementation==crate::dispatch::InternalProvider::KernelRaiseException && dispatcher==bridge_address(){
            emit_exception_thunk(id,bridge::exception_address())?
        }else if r.implementation==crate::dispatch::InternalProvider::KernelRtlUnwind && dispatcher==bridge_address(){
            let mut code=emit_exception_thunk(id,bridge::exception_address())?;
            // POPAD restores EAX, so publish the actual unwind return value
            // in its saved slot before restoring the remaining registers.
            let tail=code.len()-7;
            code.splice(tail..tail,[0x89,0x45,0x1c]);
            code
        }else{emit_provider_thunk(id,dispatcher,r.convention)?};
        self.bindings.insert(id,identity);
        Ok(code)
    }
    pub(crate) fn install_missing(&mut self,slot:u32)->Result<u32,String>{
        // UD2 is deliberately non-returning; the fault EIP identifies the import.
        let address=self.memory.map_thunks(&[0x0f,0x0b])?;
        self.memory.patch_iat(slot,address)?;
        Ok(address)
    }
    pub(crate) fn probe_dll_attach(&mut self,base:u32,path:&str,dll_base:u32,entry:u32)->Result<(),String>{
        self.probe_dll_sequence(base,path,&[(dll_base,entry)])
    }
    pub(crate) fn probe_dll_sequence(&mut self,base:u32,path:&str,entries:&[(u32,u32)])->Result<(),String>{
        self.probe_process_sequence(base,path,entries,None).map(|_|())
    }
    pub(crate) fn probe_game_entry(&mut self,base:u32,path:&str,entries:&[(u32,u32)],entry:u32)->Result<u32,String>{
        self.probe_process_sequence(base,path,entries,Some(entry))?.ok_or("game entry result missing".into())
    }
    fn probe_process_sequence(&mut self,base:u32,path:&str,entries:&[(u32,u32)],game_entry:Option<u32>)->Result<Option<u32>,String>{
        if entries.iter().any(|&(_,entry)|!self.memory.is_executable(entry))
            || game_entry.is_some_and(|entry|!self.memory.is_executable(entry)){
            return Err("native entry point is not executable".into());
        }
        let stack=self.memory.allocate(1024*1024)?;
        let teb=teb::Teb::new(&mut self.memory,stack,1024*1024)?;
        let peb=teb.attach_peb(&mut self.memory,base)?;
        self.publish_process_heap(peb)?;
        teb.process_parameters(&mut self.memory,peb,path)?;
        for &(dll_base,entry) in entries {
        // stdcall DllMain(hModule, DLL_PROCESS_ATTACH, NULL).
        // Reserve alignment padding, push arguments, call, restore padding, return.
        let mut code=vec![0x83,0xec,0x08,0x6a,0,0x6a,1,0x68];
        code.extend_from_slice(&dll_base.to_le_bytes());
        code.push(0xb8);
        code.extend_from_slice(&entry.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0,0x83,0xc4,0x08,0xc3]);
        let wrapper=self.memory.map_thunks(&code)?;
        println!("NATIVE_ATTACH_BEGIN base={dll_base:08x} entry={entry:08x} wrapper={wrapper:08x}");
        use std::io::Write;
        std::io::stdout().flush().map_err(|e|e.to_string())?;
        let result=unsafe{bridge::run_with_teb(self,wrapper,stack+1024*1024,&teb)}?;
        println!("NATIVE_ATTACH_RETURN eax={result:08x}");
        if result==0{return Err(format!("DLL process attach returned FALSE: {dll_base:08x}"));}
        self.crt.msvfw.mark_module_attached(dll_base);
        }
        let result=if let Some(entry)=game_entry{
            println!("NATIVE_GAME_ENTRY_BEGIN base={base:08x} entry={entry:08x}");
            use std::io::Write;
            std::io::stdout().flush().map_err(|e|e.to_string())?;
            let result=unsafe{bridge::run_with_teb(self,entry,stack+1024*1024,&teb)}?;
            println!("NATIVE_GAME_ENTRY_RETURN eax={result:08x}");
            Some(result)
        }else{None};
        drop(teb);
        Ok(result)
    }
    fn publish_process_heap(&mut self,peb:u32)->Result<(),String>{
        let heap=self.crt.ensure_process_heap().ok_or("native process heap handle exhausted")?;
        self.memory.write_u32(peb+0x18,heap)
    }
    pub(crate) fn prepare_process(&mut self,base:u32,path:&str)->Result<(),String>{
        let stack=self.memory.allocate(1024*1024)?;
        let teb=teb::Teb::new(&mut self.memory,stack,1024*1024)?;
        let peb=teb.attach_peb(&mut self.memory,base)?;
        self.publish_process_heap(peb)?;
        let params=teb.process_parameters(&mut self.memory,peb,path)?;
        println!("NATIVE_PROCESS teb={:08x} peb={peb:08x} params={params:08x} stack={stack:08x}",teb.base);
        drop(teb);
        Ok(())
    }
    pub(crate) fn set_asset_root(&mut self,root:std::path::PathBuf){self.crt.asset_root=Some(root);}
    pub(crate) fn import_registry_file(&mut self,path:&std::path::Path)->Result<(),String>{
        use std::io::Read;
        let mut bytes=Vec::new();
        std::fs::File::open(path).map_err(|e|format!("registry import: {e}"))?
            .take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|format!("registry import: {e}"))?;
        let keys=config::parse_registry(&bytes)?;
        for (key,values) in keys{self.registry_keys.entry(key).or_default().extend(values);}
        Ok(())
    }
    // Runtime-owned modules expose only explicitly approved function thunks.
    // Their handles are opaque tokens, not fabricated PE image headers.
    pub(crate) fn register_provider_modules(&mut self)->Result<(),String>{
        let mut names=vec!["kernel32.dll","user32.dll","gdi32.dll","ddraw.dll","dinput.dll","winmm.dll","dsound.dll","ole32.dll","advapi32.dll","avifil32.dll","msvfw32.dll","msvcp50.dll"];
        if self.registry.registration(&crate::dispatch::ImportIdentity::new("ucrtbase.dll",crate::compat::ImportSymbol::Name("malloc".into()))).is_some(){names.extend(["ucrtbase.dll","ntdll.dll"]);}
        for name in names{
            if self.crt.modules.contains_key(name){continue;}
            let token=self.memory.allocate(1)?;
            self.provider_modules.insert(token,name.to_owned());
            self.register_image(name,&format!("C:\\Windows\\System32\\{name}"),token,false);
        }
        Ok(())
    }
    pub(crate) fn provider_export_by_module(&mut self,name:&str,key:&str)->Result<u32,String>{
        let module=self.crt.modules.get(name).copied().unwrap_or(0);
        self.provider_export(module,key)
    }
    fn provider_export(&mut self,module:u32,key:&str)->Result<u32,String>{
        use crate::compat::ImportSymbol;
        let Some(name)=self.provider_modules.get(&module) else{return Ok(0);};
        let symbol=if let Some(ordinal)=key.strip_prefix("\0#"){
            let Ok(ordinal)=ordinal.parse::<u16>() else{return Ok(0);};
            ImportSymbol::Ordinal(ordinal)
        }else{
            if key.starts_with("__com_") || key.is_empty(){return Ok(0);}
            ImportSymbol::Name(key.to_owned())
        };
        let identity=crate::dispatch::ImportIdentity::new(name,symbol);
        if !self.approved(&identity){return Ok(0);}
        if let Some(&address)=self.provider_exports.get(&identity){return Ok(address);}
        let id=self.next_dynamic_id;
        if id>=0x8000_0000{return Err("dynamic provider ID space exhausted".into());}
        self.next_dynamic_id+=1;
        let code=self.bind(id,identity.clone(),bridge_address())?;
        let address=match self.memory.map_thunks(&code){
            Ok(address)=>address,
            Err(error)=>{self.bindings.remove(&id);return Err(error);}
        };
        self.provider_exports.insert(identity,address);
        Ok(address)
    }
    fn bounded_native_string(&self,ptr:u32)->Result<String,String>{
        if ptr==0{return Err("null native string".into());}
        let mut bytes=Vec::new();
        for i in 0..4096u32{
            let byte=self.memory.read_bytes(ptr.checked_add(i).ok_or("native string overflow")?,1)?[0];
            if byte==0{return Ok(String::from_utf8_lossy(&bytes).into_owned());}
            bytes.push(byte);
        }
        Err("unterminated native string".into())
    }
    pub(crate) fn register_export(&mut self,base:u32,name:String,address:u32){self.crt.module_exports.entry(base).or_default().insert(name,address);}
    pub(crate) fn register_image(&mut self,name:&str,path:&str,base:u32,main:bool){
        self.crt.modules.insert(name.to_ascii_lowercase(),base);
        self.crt.module_file_names.insert(base,path.to_owned());
        if main{self.crt.main_module_base=base;}
    }
    /// Explicit opt-in registration of an already-mapped codec module's
    /// direct DriverProc export. Never loads modules or invokes driver code.
    pub(crate) fn register_msvfw_codec_export(
        &mut self,
        module_name: &str,
        export_name: &str,
        stream_type: u32,
        handler: u32,
    ) -> Result<(), String> {
        let base = self
            .crt
            .modules
            .get(&module_name.to_ascii_lowercase())
            .copied()
            .ok_or("MSVFW32 codec module is not mapped")?;
        let address = self
            .crt
            .module_exports
            .get(&base)
            .and_then(|exports| exports.get(export_name))
            .copied()
            .ok_or("MSVFW32 codec DriverProc export is missing or not direct")?;
        if address == 0 || !self.memory.is_executable(address) {
            return Err("MSVFW32 codec DriverProc is not executable".into());
        }
        self.crt
            .msvfw
            .register_codec(stream_type, handler, address, base, |candidate| {
                candidate == address
            })
            .map_err(|error| format!("MSVFW32 codec registration rejected: {error:?}"))
    }
}
