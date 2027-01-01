impl GuestAdapter {
    pub fn new(bases: [u32;5]) -> Result<Self,String> {
        let kinds = [ObjectKind::Direct3D,ObjectKind::Device,ObjectKind::Texture,ObjectKind::Viewport,ObjectKind::Material];
        for (i,&base) in bases.iter().enumerate() {
            let end = u64::from(base) + kinds[i].argument_counts().len() as u64 * 4;
            if base == 0 || base % 4 != 0 || end > u64::from(u32::MAX)+1 {
                return Err("invalid D3D provider range".into());
            }
            for j in 0..i {
                let other_end = u64::from(bases[j]) + kinds[j].argument_counts().len() as u64 * 4;
                if u64::from(base) < other_end && u64::from(bases[j]) < end {
                    return Err("overlapping D3D provider ranges".into());
                }
            }
        }
        Ok(Self { registry: Default::default(), pointers: Default::default(), reverse: Default::default(), bases, allocations: Default::default(), retirement_failures:0, surface_pins:Default::default(), roots:Default::default(), texture_views:Default::default(),
            #[cfg(feature = "d3d2-gpu-test")]
            gpu_target: None,
        })
    }
    /// Explicit synchronization boundary for the future live provider.
    /// Call before returning newly published objects to guest execution.
    pub fn reconcile_surface_pins(&mut self,crt:&mut CrtState,io:&mut dyn GuestIo)->Result<(),String> {
        let (acquire,release)=self.surface_pins.plan(&self.registry);
        for surface in acquire {
            let base=crate::dispatch::ddraw_pin_d3d_surface(crt,surface)
                .map_err(|e|format!("{e:?}"))?;
            if base!=surface {
                crate::dispatch::ddraw_unpin_d3d_surface(crt,io,base)
                    .map_err(|e|format!("{e:?}"))?;
                return Err("noncanonical D3D surface dependency".into());
            }
            self.surface_pins.acquired(surface)?;
        }
        for surface in release {
            crate::dispatch::ddraw_unpin_d3d_surface(crt,io,surface)
                .map_err(|e|format!("{e:?}"))?;
            self.surface_pins.released(surface)?;
        }
        Ok(())
    }
    pub fn decode_provider(&self, address: u32) -> Option<(ObjectKind,usize,u32)> {
        for kind in [ObjectKind::Direct3D,ObjectKind::Device,ObjectKind::Texture,ObjectKind::Viewport,ObjectKind::Material] {
            if let Some(offset) = address.checked_sub(self.bases[kind.ordinal()]) {
                if offset % 4 == 0 {
                    let slot = (offset/4) as usize;
                    if let Some(bytes) = kind.stack_bytes(slot) { return Some((kind,slot,bytes)); }
                }
            }
        }
        None
    }
    /// Publish one stable guest pointer for an existing logical object.
    /// Failed publication attempts release newly allocated blocks where safe.
    /// Successful publication records owned object and vtable allocations.
    pub fn publish(&mut self, io: &mut dyn GuestIo, id: u32) -> Result<u32,String> {
        let kind = self.registry.kind(id)?;
        if let Some(&ptr) = self.reverse.get(&id) { return Ok(ptr); }
        let count = kind.argument_counts().len();
        let vtable = io.allocate((count*4) as u32)?;
        if vtable == 0 { return Err("null guest vtable allocation".into()); }
        let ptr = match io.allocate(4) {
            Ok(ptr) => ptr,
            Err(e) => { let _ = io.free(vtable); return Err(e); }
        };
        if ptr == 0 || ptr == vtable || self.pointers.contains_key(&ptr) {
            let _ = io.free(vtable);
            return Err("invalid guest COM allocation".into());
        }
        let base = self.bases[kind.ordinal()];
        let publication = (|| {
            for slot in 0..count {
                io.write_provider_pointer(vtable+slot as u32*4,base+slot as u32*4)?;
            }
            io.write_u32(ptr,vtable)
        })();
        if let Err(e) = publication {
            let _ = io.free(ptr);
            let _ = io.free(vtable);
            return Err(e);
        }
        self.pointers.insert(ptr,id);
        self.reverse.insert(id,ptr);
        self.allocations.insert(id,(ptr,vtable));
        Ok(ptr)
    }
    pub fn resolve(&self, ptr: u32, kind: ObjectKind) -> Result<u32,String> {
        let id = *self.pointers.get(&ptr).ok_or("unknown guest D3D pointer")?;
        self.registry.require_kind(id,kind)?;
        Ok(id)
    }
    /// Remove stale identities before releasing guest storage. A failed
    /// allocator free is counted, not retried against potentially reused memory.
    pub fn prune(&mut self,io:&mut dyn GuestIo) {
        self.roots.retain(|_,id| self.registry.objects.contains_key(id));
        self.texture_views.retain(|_,id| self.registry.objects.contains_key(id));
        self.pointers.retain(|_,id| self.registry.objects.contains_key(id));
        self.reverse.retain(|id,_| self.registry.objects.contains_key(id));
        let dead:Vec<u32> = self.allocations.keys().copied()
            .filter(|id| !self.registry.objects.contains_key(id)).collect();
        for id in dead {
            if let Some((ptr,vtable))=self.allocations.remove(&id) {
                for address in [ptr,vtable] {
                    if io.free(address).is_err() {
                        self.retirement_failures=self.retirement_failures.saturating_add(1);
                    }
                }
            }
        }
    }
    pub fn retirement_failures(&self)->u64 { self.retirement_failures }
    pub fn published_objects(&self)->usize { self.allocations.len() }
    fn output_new(&mut self, io: &mut dyn GuestIo, id: u32, output: u32) -> Result<u32,String> {
        let result = self.publish(io,id).and_then(|ptr| io.write_u32(output,ptr));
        if let Err(e) = result {
            self.registry.release(id)?;
            self.prune(io);
            return Err(e);
        }
        Ok(0)
    }
    fn output_existing(&mut self, io: &mut dyn GuestIo, id: u32, output: u32) -> Result<u32,String> {
        if output == 0 { return Ok(0x80004003); }
        io.write_u32(output,0)?;
        self.registry.add_ref(id)?;
        self.output_new(io,id,output)
    }
    /// Detached IUnknown and input-method dispatch. Output writes happen
    /// before successful QI reference acquisition is committed.
    /// Live dispatch boundary: synchronize backing surfaces even when the
    /// logical call reports an error after changing registry state.
    pub fn invoke_live(&mut self,io:&mut dyn GuestIo,crt:&mut CrtState,address:u32,args:&[u32])->Result<u32,String> {
        // These inputs only mutate render state or append owned draw snapshots.
        // Neither changes the registry's target/texture dependencies or COM refs.
        // Keep full lifetime reconciliation on all other methods.
        if self.decode_provider(address).is_some_and(|(kind,slot,_)| lifetime_neutral_input(kind,slot)) {
            return self.invoke(io,crt,address,args);
        }
        self.reconcile_surface_pins(crt,io)?;
        let result=(|| {
            if self.decode_provider(address).map(|(kind,slot,_)|(kind,slot)) == Some((ObjectKind::Direct3D,8)) && args.len()==4 {
                if args[1]==0 || args[3]==0 { return Ok(0x80004003); }
                io.write_u32(args[3],0)?;
                if io.read_bytes(args[1],16)?.as_slice()!=IID_HAL_DEVICE.as_slice() { return Ok(0x80070057); }
                let target=crate::dispatch::ddraw_surface_base(crt,args[2]).ok_or("unknown render target")?;
                let root=self.resolve(args[0],ObjectKind::Direct3D)?;
                let id=self.registry.create_device(crt,root,target)?;
                if let Err(e)=self.reconcile_surface_pins(crt,io) {
                    self.registry.release(id)?;
                    return Err(e);
                }
                return self.output_new(io,id,args[3]);
            }
            self.invoke(io,crt,address,args)
        })();
        self.prune(io);
        let sync=self.reconcile_surface_pins(crt,io);
        match (result,sync) {
            (Ok(value),Ok(()))=>Ok(value),
            (Err(error),Ok(()))=>Err(error),
            (Ok(_),Err(error))=>Err(format!("D3D lifetime synchronization failed: {error}")),
            (Err(call),Err(sync))=>Err(format!("D3D call failed: {call}; lifetime synchronization failed: {sync}")),
        }
    }

    /// Publish a root for a verified DirectDraw QueryInterface route.
    pub fn create_root_output(&mut self,io:&mut dyn GuestIo,output:u32)->Result<u32,String> {
        if output==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
        io.write_u32(output,0)?;
        let root=self.registry.create_root()?;
        self.output_new(io,root,output)
    }

    pub fn root_view(&mut self,io:&mut dyn GuestIo,owner:u32,output:u32)->Result<u32,String> {
        if output==0 { return Ok(0x80004003); }
        self.prune(io);
        if let Some(&id)=self.roots.get(&owner) { return self.output_existing(io,id,output); }
        io.write_u32(output,0)?;
        let id=self.registry.create_root()?;
        let result=self.output_new(io,id,output)?;
        self.roots.insert(owner,id);
        Ok(result)
    }
    pub fn texture_view(&mut self,io:&mut dyn GuestIo,crt:&mut CrtState,surface:u32,output:u32)->Result<u32,String> {
        if output==0 { return Ok(0x80004003); }
        self.prune(io);
        if let Some(&id)=self.texture_views.get(&surface) { return self.output_existing(io,id,output); }
        io.write_u32(output,0)?;
        let id=self.registry.create_texture(crt,surface)?;
        if let Err(e)=self.reconcile_surface_pins(crt,io) {
            self.registry.release(id)?;
            return Err(e);
        }
        let result=self.output_new(io,id,output);
        self.reconcile_surface_pins(crt,io)?;
        if result.is_ok() { self.texture_views.insert(surface,id); }
        result
    }
    pub fn invoke(&mut self, io: &mut dyn GuestIo, crt: &CrtState, address: u32, args: &[u32]) -> Result<u32,String> {
        let (kind,slot,bytes) = self.decode_provider(address).ok_or("unknown D3D provider")?;
        if args.len() != (bytes/4) as usize { return Err("wrong D3D argument count".into()); }
        let id = self.resolve(args[0],kind)?;
        match slot {
            0 => {
                if args[1] == 0 || args[2] == 0 { return Ok(0x80004003); }
                let iid: [u8;16] = read_guest(io,args[1],1,16)?.try_into().map_err(|_| "short IID")?;
                io.write_u32(args[2],0)?;
                if iid != kind.iid() && iid != IID_UNKNOWN { return Ok(0x80004002); }
                self.registry.add_ref(id)?;
                if let Err(e) = io.write_u32(args[2],args[0]) {
                    self.registry.release(id)?;
                    return Err(e);
                }
                Ok(0)
            }
            1 => self.registry.add_ref(id),
            2 => { let refs = self.registry.release(id)?; self.prune(io); Ok(refs) }
            16 if kind == ObjectKind::Viewport => {
                if args[1] == 0 { return Ok(0x80004003); }
                if io.read_u32(args[1])? != 44 { return Ok(0x80070057); }
                let parameters = self.registry.viewport_parameters(id)?;
                io.write_bytes(args[1],&parameters.encode()?)?;
                Ok(0)
            }
            17 if kind == ObjectKind::Viewport => {
                if args[1] == 0 { return Ok(0x80004003); }
                let parameters = ViewportParameters::read(io,args[1])?;
                self.registry.set_viewport_parameters_with_target(Some(crt),id,parameters)?;
                Ok(0)
            }
            5 if kind == ObjectKind::Direct3D => {
                if args[1]==0 { return Ok(0x80004003); }
                io.write_u32(args[1],0)?;
                if args[2]!=0 { return Ok(0x80040110); }
                let mut bytes=[0u8;80];
                bytes[..4].copy_from_slice(&80u32.to_le_bytes());
                let material=self.registry.insert(Some(id),ObjectPayload::Material { bytes })?;
                self.output_new(io,material,args[1])
            }
            3 | 4 if kind == ObjectKind::Material => {
                if args[1]==0 { return Ok(0x80004003); }
                if io.read_u32(args[1])?!=80 { return Ok(0x80070057); }
                if let ObjectPayload::Material { bytes }=&mut self.registry.objects.get_mut(&id).unwrap().payload {
                    if slot==3 { *bytes=io.read_bytes(args[1],80)?.try_into().map_err(|_|"short material")?; }
                    else { io.write_bytes(args[1],bytes)?; }
                }
                Ok(0)
            }
            5 if kind == ObjectKind::Material => {
                if args[2]==0 { return Ok(0x80004003); }
                let device=self.resolve(args[1],ObjectKind::Device)?;
                if self.registry.objects[&device].parent!=self.registry.objects[&id].parent { return Ok(0x80070057); }
                io.write_u32(args[2],id)?;
                let registered=matches!(&self.registry.objects[&device].payload,ObjectPayload::Device { materials,.. } if materials.contains(&id));
                if !registered {
                    self.registry.add_ref(id)?;
                    if let ObjectPayload::Device { materials,.. }=&mut self.registry.objects.get_mut(&device).unwrap().payload { materials.push(id); }
                }
                Ok(0)
            }
            12 if kind == ObjectKind::Viewport => {
                let flags=args[3];
                if std::env::var_os("RECOIL_COMPOSITION_TRACE").is_some() {
                    eprintln!("COMPOSITION stage=VIEWPORT_CLEAR gen={} viewport={id:#010x} flags={flags:#x} count={} rect_ptr={:#010x}", crt.ddraw.primary_copies, args[1], args[2]);
                }
                if flags==0 || flags & !3 !=0 { return Ok(0x80070057); }
                let v=self.registry.viewport_parameters(id)?;
                let rect=TransferRect {x:v.x,y:v.y,width:v.width,height:v.height};
                // Intersect signed target coordinates before converting to unsigned extents.
                let mut rects=Vec::new();
                if args[1]==0 {rects.push(rect);} else {
                    if args[1] as usize>MAX_SCENE_DRAWS || args[2]==0 {return Ok(0x80070057);}
                    let len=args[1] as usize*16;
                    if args[2].checked_add(len as u32-1).is_none(){return Ok(0x80070057);}
                    let b=io.read_bytes(args[2],len)?;
                    if b.len()!=len{return Ok(0x80070057);}
                    for raw in b.chunks_exact(16) {
                        let word=|i:usize|i32::from_le_bytes(raw[i*4..i*4+4].try_into().unwrap());
                        let (x,y,r,b)=(word(0),word(1),word(2),word(3));
                        match clip_viewport_clear(rect,[x,y,r,b]) {
                            Ok(Some(part))=>rects.push(part),
                            Ok(None)=>continue,
                            Err(())=>return Ok(0x80070057),
                        }
                    }
                }
                if rects.is_empty(){return Ok(0);}
                let handle=match &self.registry.objects[&id].payload { ObjectPayload::Viewport {background,..}=>*background,_=>unreachable!() };
                let color=if flags&1==0 || handle==0 {0xff000000} else {
                    match &self.registry.objects.get(&handle).ok_or("missing background material")?.payload {
                        ObjectPayload::Material {bytes}=>material_clear_color(bytes)?,
                        _=>return Err("invalid background material".into()),
                    }
                };
                // Clear belongs to the viewport's device, not necessarily
                // the current drawing viewport. In a main/inset sequence a
                // caller can clear the inset before selecting it.
                let mut attached=self.registry.objects.iter().filter_map(|(&key,e)|match &e.payload {
                    ObjectPayload::Device {viewports,..} if viewports.contains(&id)=>Some(key),_=>None
                });
                let Some(first)=attached.next() else{return Ok(0x80004001);};
                let device_id=if attached.next().is_none(){first}else{
                    let mut selected=self.registry.objects.iter().filter_map(|(&key,e)|match &e.payload {
                        ObjectPayload::Device {current:Some(v),..} if *v==id=>Some(key),_=>None
                    });
                    let Some(selected_id)=selected.next() else{return Ok(0x80004001);};
                    if selected.next().is_some(){return Ok(0x80004001);}
                    selected_id
                };
                let target=self.registry.target(device_id)?;
                let surface=crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
                v.validate_target(surface.width,surface.height)?;
                if v.min_z!=0.0 || v.max_z!=1.0 {return Ok(0x80004001);}
                let depth_preservable={
                    let device=match &self.registry.objects.get(&device_id).ok_or("unknown D3D device")?.payload {
                        ObjectPayload::Device { device,.. }=>device,
                        _=>return Err("not a D3D device".into()),
                    };
                    if !clear_needs_preserved_depth(device,&rects,flags) {false} else {
                        let target=self.registry.target(device_id)?;
                        match crt.ddraw.surfaces.get(&target) {
                            Some(surface)=>!matches!(attached_guest_depth(io,crt,surface)?,
                                GuestDepthState::Unsupported),
                            None=>false,
                        }
                    }
                };
                let device=self.registry.device_mut(device_id)?;
                return Ok(device.queue_viewport_rect_clears(rect,&rects,flags,color,depth_preservable));
            }
            8 | 9 if kind == ObjectKind::Viewport => {
                if slot==8 {
                    let handle=args[1];
                    if handle!=0 && (self.registry.kind(handle).ok()!=Some(ObjectKind::Material) || self.registry.objects[&handle].parent!=self.registry.objects[&id].parent) { return Ok(0x80070057); }
                    let old=match &self.registry.objects[&id].payload { ObjectPayload::Viewport { background,.. }=>*background,_=>unreachable!() };
                    if old!=handle {
                        if handle!=0 { self.registry.add_ref(handle)?; }
                        if let ObjectPayload::Viewport { background,.. }=&mut self.registry.objects.get_mut(&id).unwrap().payload { *background=handle; }
                        if old!=0 { self.registry.release(old)?; }
                    }
                    return Ok(0);
                }
                if let ObjectPayload::Viewport { background,.. }=&mut self.registry.objects.get_mut(&id).unwrap().payload {
                    if slot==8 { *background=args[1]; }
                    else {
                        if args[1]==0 || args[2]==0 { return Ok(0x80004003); }
                        io.write_u32(args[1],*background)?;
                        io.write_u32(args[2],u32::from(*background!=0))?;
                    }
                }
                Ok(0)
            }
            6 if kind == ObjectKind::Direct3D => {
                if args[1] == 0 { return Ok(0x80004003); }
                io.write_u32(args[1],0)?;
                if args[2] != 0 { return Ok(0x80040110); }
                let viewport = self.registry.create_viewport(id)?;
                self.output_new(io,viewport,args[1])
            }
            5 if kind == ObjectKind::Texture => {
                let source = self.resolve(args[1],ObjectKind::Texture)?;
                let src = self.registry.texture_surface(source)?;
                let dst = self.registry.texture_surface(id)?;
                load_packed_surface(io,crt,src,dst)?;
                Ok(0)
            }
            3 if kind == ObjectKind::Texture => {
                if args[2] == 0 { return Ok(0x80004003); }
                io.write_u32(args[2],0)?;
                let device = self.resolve(args[1],ObjectKind::Device)?;
                let surface=self.registry.texture_surface(id)?;
                let existing=self.registry.device_mut(device)?.textures.values().any(|&s|s==surface);
                let handle = self.registry.texture_handle(crt,id,device)?;
                if let Err(e)=io.write_u32(args[2],handle) {
                    if !existing { self.registry.device_mut(device)?.release_texture(handle)?; }
                    return Err(e);
                }
                Ok(0)
            }
            6 | 7 | 13 if kind == ObjectKind::Device => {
                let viewport = self.resolve(args[1],ObjectKind::Viewport)?;
                match slot {
                    6 => self.registry.attach_viewport(id,viewport)?,
                    7 => self.registry.detach_viewport(id,viewport)?,
                    _ => self.registry.set_current_viewport(crt,id,viewport)?,
                }
                self.prune(io);
                Ok(0)
            }
            3 if kind == ObjectKind::Device => {
                if args[1]==0 || args[2]==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                let hardware_size=io.read_u32(args[1])?;
                let software_size=io.read_u32(args[2])?;
                if !matches!(hardware_size,172|204|252) || !matches!(software_size,172|204|252) {
                    return Ok(AdapterRejection::InvalidArgument.hresult());
                }
                // Candidate only: no hardware enumeration is enabled by this method.
                let hardware=PrototypeCapabilities::conservative().encode_device_desc(hardware_size)?;
                let mut software=vec![0u8;software_size as usize];
                software[..4].copy_from_slice(&software_size.to_le_bytes());
                io.write_bytes(args[1],&hardware)?;
                io.write_bytes(args[2],&software)?;
                Ok(0)
            }
            5 if kind == ObjectKind::Device => {
                if args[1]==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                if io.read_u32(args[1])?!=24 { return Ok(AdapterRejection::InvalidArgument.hresult()); }
                let stats=self.registry.device_mut(id)?.submission_stats().encode_legacy();
                io.write_bytes(args[1],&stats)?;
                Ok(0)
            }
            8 if kind == ObjectKind::Device => {
                if args[2]==0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                io.write_u32(args[2],0)?;
                if !matches!(args[3],1|2|4) { return Ok(AdapterRejection::InvalidArgument.hresult()); }
                let reference=if args[3]==1 {
                    if args[1]==0 { return Ok(AdapterRejection::InvalidArgument.hresult()); }
                    Some(self.resolve(args[1],ObjectKind::Viewport)?)
                } else { None };
                let viewport=self.registry.next_viewport(id,reference,args[3])?;
                self.output_existing(io,viewport,args[2])
            }
            12 if kind == ObjectKind::Device => {
                let root = self.registry.objects[&id].parent.ok_or("device has no root")?;
                self.output_existing(io,root,args[1])
            }
            14 if kind == ObjectKind::Device => {
                let viewport = self.registry.current_viewport(id)?;
                self.output_existing(io,viewport,args[1])
            }
            22 if kind == ObjectKind::Device => {
                if args[2] == 0 { return Ok(AdapterRejection::NullPointer.hresult()); }
                let value = self.registry.device_mut(id)?.get_render_state(args[1])?;
                io.write_u32(args[2],value)?;
                Ok(0)
            }
            11 if kind == ObjectKind::Device => {
                #[cfg(feature = "d3d2-gpu-test")]
                {
                    let target = self.registry.target(id)?;
                    let (rect,mixed)=self.registry.scene_flush_region(crt,id)?;
                    let device = self.registry.device_mut(id)?;
                    let scene = device.scene.as_ref().ok_or("no active scene")?;
                    gpu_test::flush_scene_region(&mut self.gpu_target,io,crt,target,scene,rect,device.clear_color,device.pending_clear_flags,device.pending_clear_rect,mixed,device.preserve_guest_depth)?;
                    device.end_scene()?;
                    Ok(0)
                }
                #[cfg(not(feature = "d3d2-gpu-test"))]
                { Ok(0x80004001) }
            }
            10 | 23 | 29 | 30 if kind == ObjectKind::Device => {
                let mut logical = args.to_vec();
                logical[0] = id;
                #[cfg(feature = "d3d2-gpu-test")]
                let submit_started = crate::hw_profile::start();
                self.registry.invoke_device_input(io,crt,slot,&logical)?;
                #[cfg(feature = "d3d2-gpu-test")]
                crate::hw_profile::end(crate::hw_profile::Phase::Submit, submit_started);
                if slot == 10 {
                    let gen = crt.ddraw.primary_copies;
                    if crate::dispatch::composition_trace_sample(gen, true) {
                        if let Ok(target) = self.registry.target(id) {
                            if let Some(surface) = crt.ddraw.surfaces.get(&target) {
                                let rect = self.registry.scene_transfer_rect(crt, id).ok()
                                    .map(|r| (r.x as i32, r.y as i32, (r.x + r.width) as i32, (r.y + r.height) as i32));
                                crate::dispatch::composition_trace_surface(io, "BEGINSCENE", gen, target, surface, rect);
                            }
                        }
                    }
                }
                Ok(0)
            }
            _ => Ok(0x80004001),
        }
    }
}

/// D3DVIEWPORT2 wire representation (44 bytes, little endian).
/// Kept independent of viewport object identity and backend state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportParameters {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub clip: [f32;4],
    pub min_z: f32,
    pub max_z: f32,
}
