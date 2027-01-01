    use super::*;
    #[repr(C)]
    struct UserDesc { entry:u32, base:u32, limit:u32, flags:u32 }
    unsafe extern "C" {fn syscall(number:i32,...)->i32;}
    pub(crate) struct Teb {pub base:u32, entry:u32}
    pub(super) fn allocate(memory:&mut live::LiveMemory,stack:u32,size:u32)->Result<u32,String>{
        let top=stack.checked_add(size).ok_or("stack overflow")?;
        if size==0 || memory.allocation_size(stack)?!=size{return Err("invalid TEB stack".into());}
        let base=memory.allocate_aligned(4096,4096)?;
        memory.write_u32(base,u32::MAX)?;
        memory.write_u32(base+4,top)?;
        memory.write_u32(base+8,stack)?;
        memory.write_u32(base+0x18,base)?;
        Ok(base)
    }
    pub(super) fn rebase(selector:u16,base:u32)->Result<(),String>{
        let mut desc=UserDesc{entry:u32::from(selector>>3),base,limit:4095,flags:0x41};
        if unsafe{syscall(243,&mut desc as *mut UserDesc)}!=0{return Err("native FS rebase failed".into());}
        unsafe{std::arch::asm!("mov fs, {sel:x}",sel=in(reg) u32::from(selector),options(nostack,preserves_flags));}
        Ok(())
    }
    impl Teb {
        pub(crate) fn new(memory:&mut live::LiveMemory,stack:u32,size:u32)->Result<Self,String>{
            let base=allocate(memory,stack,size)?;
            let mut desc=UserDesc{entry:u32::MAX,base,limit:4095,flags:0x41};
            if unsafe{syscall(243,&mut desc as *mut UserDesc)}!=0{
                memory.free(base)?;
                return Err("set_thread_area failed".into());
            }
            Ok(Self{base,entry:desc.entry})
        }
        pub(crate) fn attach_peb(&self,memory:&mut live::LiveMemory,image_base:u32)->Result<u32,String>{
            if image_base==0{return Err("invalid process image base".into());}
            let peb=memory.allocate_aligned(4096,4096)?;
            memory.write_u32(peb+8,image_base)?;
            memory.write_u32(self.base+0x30,peb)?;
            Ok(peb)
        }
        pub(crate) fn process_parameters(&self,memory:&mut live::LiveMemory,peb:u32,path:&str)->Result<u32,String>{
            let command=format!("\"{}\"",path);
            let params=memory.allocate_aligned(4096,4096)?;
            memory.write_u32(params,4096)?;
            memory.write_u32(params+4,0x90)?;
            memory.write_u32(params+8,1)?;
            for (offset,value) in [(0x38u32,path),(0x40u32,command.as_str())]{
                let wide:Vec<u8>=value.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let length=u16::try_from(wide.len()).map_err(|_|"process string too long")?;
                let max=length.checked_add(2).ok_or("process string overflow")?;
                let buffer=memory.allocate(max as u32)?;
                memory.write_bytes(buffer,&wide)?;
                memory.write_bytes(buffer+length as u32,&[0,0])?;
                memory.write_bytes(params+offset,&length.to_le_bytes())?;
                memory.write_bytes(params+offset+2,&max.to_le_bytes())?;
                memory.write_u32(params+offset+4,buffer)?;
            }
            memory.write_u32(peb+0x10,params)?;
            Ok(params)
        }
        pub(crate) fn selector(&self)->u16{((self.entry<<3)|3) as u16}
    }
    impl Drop for Teb {
        fn drop(&mut self){
            let mut desc=UserDesc{entry:self.entry,base:0,limit:0,flags:0x28};
            if unsafe{syscall(243,&mut desc as *mut UserDesc)}!=0{std::process::abort();}
        }
    }
    #[test]
    fn native_memory_teb_environment(){
        let mut memory=live::LiveMemory::default();
        let stack=memory.allocate(65536).unwrap();
        let teb=Teb::new(&mut memory,stack,65536).unwrap();
        let selector=teb.selector();
        let self_ptr:u32;
        let exception:u32;
        unsafe{std::arch::asm!(
            "push fs",
            "mov fs, {sel:x}",
            "mov eax, fs:[0x18]",
            "mov edx, fs:[0]",
            "pop fs",
            sel=in(reg) selector as u32,
            lateout("eax") self_ptr,
            lateout("edx") exception,
        );}
        assert_eq!(self_ptr,teb.base);
        assert_eq!(exception,u32::MAX);
        assert_eq!(memory.read_u32(teb.base+4).unwrap(),stack+65536);
        assert_eq!(memory.read_u32(teb.base+8).unwrap(),stack);
        let base=teb.base;
        drop(teb);
        memory.free(base).unwrap();
    }
