    impl GuestIo for LiveMemory {
        fn read_u32(&self,a:u32)->Result<u32,String>{
            self.check(a,4,false)?;
            Ok(u32::from_le(unsafe { std::ptr::read_unaligned(a as *const u32) }))
        }
        fn write_u32(&mut self,a:u32,v:u32)->Result<(),String>{self.write_bytes(a,&v.to_le_bytes())}
        fn write_provider_pointer(&mut self,a:u32,provider:u32)->Result<(),String>{
            let target=self.provider_pointers.get(&provider).copied().ok_or("native COM provider thunk missing")?;
            self.write_u32(a,target)
        }
        fn read_bytes(&self,a:u32,n:usize)->Result<Vec<u8>,String>{
            self.check(a,n,false)?;
            let mut out=vec![0;n];
            unsafe {std::ptr::copy_nonoverlapping(a as *const u8,out.as_mut_ptr(),n);}
            Ok(out)
        }
        fn read_bytes_view(&self,a:u32,n:usize)->Result<std::borrow::Cow<'_,[u8]>,String>{
            self.check(a,n,false)?;
            if n==0 {return Ok(std::borrow::Cow::Borrowed(&[]));}
            // Native guest workers are cooperative on this same host thread.
            // No guest code executes while a synchronous provider holds this view.
            if n>isize::MAX as usize{return self.read_bytes(a,n).map(std::borrow::Cow::Owned);}
            Ok(std::borrow::Cow::Borrowed(unsafe{std::slice::from_raw_parts(a as *const u8,n)}))
        }
        fn update_bytes(&mut self,a:u32,n:usize,update:&mut dyn FnMut(&mut [u8])->Result<(),String>)->Result<(),String>{
            self.check(a,n,false)?;
            self.check(a,n,true)?;
            if n==0{return update(&mut []);}
            if n>isize::MAX as usize{return Err("native update span too large".into());}
            // All bounds and permissions are checked before mutation. Callers must
            // not reenter guest code and must validate before modifying the span.
            update(unsafe{std::slice::from_raw_parts_mut(a as *mut u8,n)})
        }
        fn write_bytes(&mut self,a:u32,v:&[u8])->Result<(),String>{
            self.check(a,v.len(),true)?;
            unsafe {std::ptr::copy_nonoverlapping(v.as_ptr(),a as *mut u8,v.len());}
            Ok(())
        }
        fn copy_rows(&mut self,source:u32,destination:u32,source_pitch:usize,destination_pitch:usize,row_bytes:usize,rows:usize)->Result<(),String>{
            if rows==0 || row_bytes==0 {return Ok(());}
            if row_bytes>source_pitch || row_bytes>destination_pitch{return Err("invalid native row copy pitch".into());}
            let span=|pitch:usize| (rows-1).checked_mul(pitch).and_then(|n|n.checked_add(row_bytes))
                .filter(|&n|n<=isize::MAX as usize).ok_or("native row copy span overflow");
            let source_span=span(source_pitch)?;
            let destination_span=span(destination_pitch)?;
            let source_end=u64::from(source)+source_span as u64;
            let destination_end=u64::from(destination)+destination_span as u64;
            if u64::from(source)<destination_end && u64::from(destination)<source_end {
                return Err("overlapping native row copy".into());
            }
            self.check(source,source_span,false)?;
            self.check(destination,destination_span,true)?;
            // Full-surface flips typically have identical tight pitch. One checked
            // memcpy replaces hundreds of per-row allocations and lookups.
            unsafe {
                if source_pitch==row_bytes && destination_pitch==row_bytes {
                    std::ptr::copy_nonoverlapping(source as *const u8,destination as *mut u8,source_span);
                }else{
                    for y in 0..rows {
                        std::ptr::copy_nonoverlapping((source as *const u8).add(y*source_pitch),
                            (destination as *mut u8).add(y*destination_pitch),row_bytes);
                    }
                }
            }
            Ok(())
        }
        fn allocate(&mut self,size:u32)->Result<u32,String>{self.allocate_aligned(size,16)}
        fn allocate_aligned(&mut self,size:u32,alignment:u32)->Result<u32,String>{
            if size==0 || !alignment.is_power_of_two() || alignment>65536 {return Err("unsupported native allocation layout".into());}
            let len=size.checked_add(4095).ok_or("allocation overflow")? as usize & !4095;
            let align=alignment.max(4096) as usize;
            let total=len.checked_add(align-4096).ok_or("allocation overflow")?;
            let raw=unsafe{mmap(std::ptr::null_mut(),total,3,0x22,-1,0)};
            if raw as usize==usize::MAX{return Err("native mmap failed".into());}
            let start=raw as usize;
            let Some(aligned)=start.checked_add(align-1).map(|v|v & !(align-1)) else{
                unsafe{munmap(raw,total);}return Err("alignment overflow".into());
            };
            let prefix=aligned-start;
            let suffix=total-prefix-len;
            if prefix!=0 && unsafe{munmap(raw,prefix)}!=0{std::process::abort();}
            if suffix!=0 && unsafe{munmap((aligned+len) as *mut c_void,suffix)}!=0{std::process::abort();}
            let p=aligned as *mut c_void;
            let a=p as u32;
            if a==0 || a.checked_add(size).is_none(){
                unsafe{munmap(p,len);}
                return Err("native allocation address overflow".into());
            }
            self.regions.insert(a,(len,size));
            Ok(a)
        }
        fn free(&mut self,a:u32)->Result<(),String>{
            let &(len,_)=self.regions.get(&a).ok_or("unknown native allocation")?;
            if unsafe{munmap(a as *mut c_void,len)}!=0{return Err("native munmap failed".into());}
            self.regions.remove(&a);
            Ok(())
        }
        fn allocation_size(&self,a:u32)->Result<u32,String>{self.regions.get(&a).map(|r|r.1).ok_or("unknown native allocation".into())}
    }
    impl Drop for LiveMemory {
        fn drop(&mut self){for (&a,&(len,_)) in &self.regions{unsafe{munmap(a as *mut c_void,len);}} for (&a,(len,_)) in &self.images{unsafe{munmap(a as *mut c_void,*len);}}}
    }

