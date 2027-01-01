    impl LiveMemory {
        // Loader-only fixup: temporarily remove execute permission and restore original protection.
        pub(crate) fn patch_iat(&mut self,address:u32,target:u32)->Result<(),String>{
            if address%4!=0 || target==0{return Err("invalid native IAT fixup".into());}
            self.write_iat(address,target)
        }
        pub(crate) fn clear_iat(&mut self,address:u32)->Result<(),String>{self.write_iat(address,0)}
        fn write_iat(&mut self,address:u32,target:u32)->Result<(),String>{
            if address%4!=0{return Err("unaligned IAT slot".into());}
            let (&base,(len,pages))=self.images.range(..=address).next_back().ok_or("IAT image missing")?;
            let off=(address-base) as usize;
            if off.checked_add(4).is_none_or(|end|end>*len){return Err("IAT slot outside image".into());}
            let flags=pages[off/4096];
            if flags&1==0 || flags&4!=0{return Err("IAT must be readable non-code memory".into());}
            let page=(address & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("IAT protection change failed".into());}
            unsafe{(address as *mut u32).write(target);}
            if unsafe{mprotect(page,4096,flags as i32)}!=0{
                // A failed restore must never leave an executable worker running.
                std::process::abort();
            }
            Ok(())
        }
        pub(crate) fn map_image(&mut self,base:u32,bytes:&[u8],pages:&[u8])->Result<(),String>{
            let len=bytes.len();
            if base==0 || base%4096!=0 || len==0 || len%4096!=0 || len>512*1024*1024 ||
                base.checked_add(len as u32).is_none() || pages.len()!=len/4096 ||
                pages.iter().any(|p|*p>7 || p&6==6) {return Err("invalid native image layout".into());}
            let p=unsafe{mmap(base as *mut c_void,len,3,0x100022,-1,0)};
            if p as usize==usize::MAX{return Err("fixed native image mapping failed".into());}
            if p as u32!=base {unsafe{munmap(p,len);}return Err("unexpected image address".into());}
            unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),p.cast::<u8>(),len);}
            let mut first=0;
            while first<pages.len(){
                let flags=pages[first];
                let mut end=first+1;
                while end<pages.len() && pages[end]==flags{end+=1;}
                if unsafe{mprotect(p.cast::<u8>().add(first*4096).cast(),(end-first)*4096,flags as i32)}!=0{
                    unsafe{munmap(p,len);}return Err("image protection failed".into());
                }
                first=end;
            }
            self.images.insert(base,(len,pages.to_vec()));
            Ok(())
        }
        pub(super) fn check(&self,a:u32,n:usize,write:bool)->Result<(),String>{
            if let Some((&b,(len,pages)))=self.images.range(..=a).next_back(){
                let off=(a-b) as usize;
                if off<*len {
                    let end=off.checked_add(n).ok_or("image access overflow")?;
                    if end>*len{return Err("image access bounds".into());}
                    let required=if write{2}else{1};
                    if n!=0 && pages[off/4096..=(end-1)/4096].iter().any(|p|p&required==0){return Err("image permission denied".into());}
                    return Ok(());
                }
            }
            let (&b,&(_,size))=self.regions.range(..=a).next_back().ok_or("unmapped native address")?;
            if ((a-b) as usize).checked_add(n).is_none_or(|end|end>size as usize){
                return Err("native allocation bounds".into());
            }
            Ok(())
        }
    }
