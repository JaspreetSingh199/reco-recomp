#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    // Publish one RX arena for COM methods. IDs are separate from IAT bindings;
    // registry identities remain synthetic only inside the Rust dispatcher.
    pub(crate) fn prepare_com_thunks(&mut self)->Result<(),String>{
        use crate::dispatch::*;
        let families:[(usize,fn(usize)->u32);7]=[
            (DDRAW_METHOD_COUNT,ddraw_method_provider_address),
            (DDRAW_METHOD_COUNT,ddraw2_method_provider_address),
            (DDRAW_SURFACE_METHOD_COUNT,ddraw_surface_method_provider_address),
            (DDRAW_PALETTE_METHOD_COUNT,ddraw_palette_method_provider_address),
            (DDRAW_CLIPPER_METHOD_COUNT,ddraw_clipper_method_provider_address),
            (DINPUT_INTERFACE_METHOD_COUNT,dinput_interface_method_provider_address),
            (DINPUT_DEVICE_METHOD_COUNT,dinput_device_method_provider_address),
        ];
        let mut providers=Vec::new();
        for (count,address) in families{
            providers.extend((0..count).map(address));
        }
        // Older synthetic fixtures may omit the audio registry entirely.
        if self.registry.resolve_by_target(GuestFunctionAddress(dsound_method_provider_address(0))).is_ok(){
            providers.extend((0..DSOUND_METHOD_COUNT).map(dsound_method_provider_address));
            providers.extend((0..DSBUFFER_METHOD_COUNT).map(dsbuffer_method_provider_address));
        }
        #[cfg(feature="d3d2-prototype")]
        for kind in [crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,
            crate::d3d2::ObjectKind::Texture,crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material]{
            for slot in 0..kind.argument_counts().len(){
                let identity=ImportIdentity::new("DDRAW.dll",crate::compat::ImportSymbol::Name(format!("__com_D3D2_{kind:?}_{slot}")));
                providers.push(self.registry.target_address(&identity).ok_or("D3D2 provider registration missing")?);
            }
        }
        let mut code=Vec::new();
        let mut offsets=Vec::new();
        for provider in providers{

                let (_,identity)=self.registry.resolve_by_target(GuestFunctionAddress(provider))
                    .map_err(|e|format!("COM provider lookup: {e:?}"))?;
                let id=0x8000_0000u32+offsets.len() as u32;
                let thunk=self.bind(id,identity,bridge_address())?;
                while code.len()%16!=0{code.push(0xcc);}
                offsets.push((provider,code.len() as u32));
                code.extend_from_slice(&thunk);
        }
        let base=self.memory.map_thunks(&code)?;
        for (provider,offset) in offsets{
            self.memory.register_provider_pointer(provider,base.checked_add(offset).ok_or("COM thunk address overflow")?)?;
        }
        Ok(())
    }
    pub(crate) fn install(&mut self,id:u32,identity:crate::dispatch::ImportIdentity,dispatcher:u32,slot:u32)->Result<u32,String>{
        let code=self.bind(id,identity.clone(),dispatcher)?;
        let result=self.memory.map_thunks(&code).and_then(|address|{
            self.memory.patch_iat(slot,address)?;
            Ok(address)
        });
        if let Ok(address)=&result{self.provider_exports.entry(identity).or_insert(*address);}
        else{self.bindings.remove(&id);}
        result
    }
    // Read the guest registration chain without invoking unvalidated handlers.
    fn seh_chain(&self,teb:u32)->Result<Vec<(u32,u32)>,String>{
        let top=self.memory.read_u32(teb.checked_add(4).ok_or("TEB overflow")?)?;
        let low=self.memory.read_u32(teb.checked_add(8).ok_or("TEB overflow")?)?;
        if low>=top{return Err("invalid SEH stack bounds".into());}
        let mut p=self.memory.read_u32(teb)?;
        let mut frames=Vec::new();
        while p!=u32::MAX{
            if p%4!=0 || p<low || p.checked_add(8).map_or(true,|end|end>top) || frames.len()>=1024{
                return Err("invalid SEH registration chain".into());
            }
            let next=self.memory.read_u32(p)?;
            let handler=self.memory.read_u32(p+4)?;
            if handler==0 || (next!=u32::MAX && next<p+8){return Err("invalid SEH registration link".into());}
            frames.push((p,handler));
            p=next;
        }
        Ok(frames)
    }
    // The supplied x86 CRT calls with TargetIp equal to the stdcall
    // continuation. Other context transfers and exit unwind are not supported.
    fn seh_unwind_prefix(&self,teb:u32,target:u32)->Result<Vec<(u32,u32)>,String>{
        if target==0||target==u32::MAX{return Err("native exit unwind unsupported".into());}
        let mut chain=self.seh_chain(teb)?;
        let index=chain.iter().position(|&(frame,_)|frame==target).ok_or("unwind target absent from SEH chain")?;
        chain.truncate(index);
        if chain.iter().any(|&(_,handler)|!self.memory.is_executable(handler)){
            return Err("native unwind handler not executable".into());
        }
        Ok(chain)
    }
    fn cpp_exception_types(&self,info:u32)->Result<Vec<String>,String>{
        let read=|p:u32,o:u32|self.memory.read_u32(p.checked_add(o).ok_or("metadata overflow")?);
        let array=read(info,12)?;
        let count=read(array,0)?;
        if count==0 || count>64{return Err("invalid catchable type count".into());}
        let mut names=Vec::new();
        for i in 0..count{
            let entry=read(array,4+i*4)?;
            let descriptor=read(entry,4)?;
            let mut name=Vec::new();
            for j in 0..256u32{
                let p=descriptor.checked_add(8+j).ok_or("type name overflow")?;
                let b=self.memory.read_bytes(p,1)?[0];
                if b==0{break;}
                name.push(b);
            }
            if name.len()==256{return Err("unterminated type name".into());}
            names.push(String::from_utf8_lossy(&name).into_owned());
        }
        Ok(names)
    }
    fn exception_record(&self,code:u32,flags:u32,address:u32,count:u32,args:u32)->Result<[u32;20],String>{
        let mut record=[0u32;20];
        record[0]=code;record[1]=flags&1;record[3]=address;record[4]=count.min(15);
        for i in 0..record[4]{
            record[5+i as usize]=self.memory.read_u32(args.checked_add(i*4).ok_or("exception argument overflow")?)?;
        }
        Ok(record)
    }
}
