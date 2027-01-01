    impl LiveMemory {
        // Resize a live allocation without changing its address, within reserved pages.
        pub(crate) fn register_provider_pointer(&mut self, provider:u32, address:u32)->Result<(),String>{
            if !self.is_executable(address) || self.provider_pointers.contains_key(&provider){
                return Err("invalid or duplicate native provider pointer".into());
            }
            self.provider_pointers.insert(provider,address);
            Ok(())
        }
        // Windows pointer probes must not touch bytes or mutate protection.
        pub(crate) fn probe_data(&self, address:u32, size:u32, write:bool)->bool {
            size==0 || (address!=0 && address.checked_add(size-1).is_some()
                && self.check(address,size as usize,write).is_ok())
        }
        pub(crate) fn is_executable(&self, address: u32) -> bool {
            self.images.range(..=address).next_back().is_some_and(|(&base,(len,pages))|{
                let offset=(address-base) as usize;
                offset<*len && pages[offset/4096]&4!=0
            })
        }
        pub(crate) fn resize_in_place(&mut self, address: u32, size: u32) -> bool {
            let Some((capacity, old_size)) = self.regions.get_mut(&address) else {
                return false;
            };
            if size == 0 || size as usize > *capacity || address.checked_add(size).is_none() {
                return false;
            }
            if size > *old_size {
                // Previously truncated bytes must not become visible again.
                unsafe {
                    std::ptr::write_bytes((address + *old_size) as *mut u8, 0, (size - *old_size) as usize);
                }
            }
            *old_size = size;
            true
        }
        pub(crate) fn map_thunks(&mut self,code:&[u8])->Result<u32,String>{
            if code.is_empty() || code.len()>1024*1024{return Err("invalid thunk arena size".into());}
            let len=(code.len()+4095)&!4095;
            let p=unsafe{mmap(std::ptr::null_mut(),len,3,0x22,-1,0)};
            if p as usize==usize::MAX{return Err("thunk mmap failed".into());}
            let base=p as u32;
            if base==0 || base.checked_add(len as u32).is_none(){
                unsafe{munmap(p,len);}return Err("thunk address overflow".into());
            }
            unsafe{std::ptr::write_bytes(p.cast::<u8>(),0xcc,len);
                std::ptr::copy_nonoverlapping(code.as_ptr(),p.cast::<u8>(),code.len());}
            if unsafe{mprotect(p,len,5)}!=0{
                unsafe{munmap(p,len);}return Err("thunk protection failed".into());
            }
            self.images.insert(base,(len,vec![5;len/4096]));
            Ok(base)
        }
    }
