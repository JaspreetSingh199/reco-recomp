    impl LiveMemory {
        // Three verified original movie error paths. All sites are checked
        // before any code page is modified; the caller also verifies the full
        // input image SHA-256 and explicit codec selection.
        fn movie_init_guard_code(begin:bool)->Vec<u8>{
            // On success, restore flags and execute the displaced MOVs.
            let site=if begin{0x004640eau32}else{0x0046409e};
            let original: [u8;6]=if begin{[0x8b,0x4d,0x68,0x8b,0x75,0x64]}else{[0x8b,0x3d,0xac,0xc4,0x4c,0]};
            let mut code=vec![0x9c,0x85,0xc0,if begin{0x75}else{0x74},13,0x9d];
            code.extend(original);code.push(0x68);code.extend((site+6).to_le_bytes());code.push(0xc3);
            // Failure: only fields allocated before this exact call are
            // released, using the same IAT functions as the retail destructor.
            code.push(0x9d);
            fn release_field(code:&mut Vec<u8>,field:u32,iat:u32,cdecl:bool){
                code.extend([0x8b,0x85]);code.extend(field.to_le_bytes());
                code.extend([0x85,0xc0,0x74,if cdecl{10}else{7},0x50,0xff,0x15]);
                code.extend(iat.to_le_bytes());
                if cdecl{code.extend([0x83,0xc4,4]);}
                code.extend([0xc7,0x85]);code.extend(field.to_le_bytes());code.extend(0u32.to_le_bytes());
            }
            if begin{release_field(&mut code,0xe0,0x004cc5f8,false);}
            else{code.extend([0xc7,0x85,0xe0,0,0,0,0,0,0,0]);}
            release_field(&mut code,0x44,0x004cc5b4,true);
            release_field(&mut code,0x48,0x004cc5b4,true);
            if begin{release_field(&mut code,0xe4,0x004cc5b4,true);}
            release_field(&mut code,0x40,0x004cc01c,false);
            code.extend([0xff,0x15,0x38,0xc0,0x4c,0,0xc7,0x45,0x3c,0,0,0,0]);
            // Existing error epilogue: pop EDI,ESI,EBP,EBX,ECX; RET.
            code.extend([0x68,0xcc,0x3f,0x46,0,0xc3]);
            code
        }

        // Retail's inactive destructor deliberately skips video allocations.
        // Clean up each partial initialization here, with END only after a
        // successful ICM_DECOMPRESS_BEGIN. EBP is the controller throughout.
        fn movie_allocation_cleanup_code(begun:bool)->Vec<u8>{
            let mut code=Vec::new();
            if begun {
                code.extend([0x6a,0,0x6a,0,0x68,0x0e,0x40,0,0,
                    0xff,0xb5,0xe0,0,0,0,0xff,0x15,0xf4,0xc5,0x4c,0]);
            }
            for (field,iat,cdecl) in [
                (0xe0u32,0x004cc5f8u32,false),(0x10,0x004cc5b4,true),
                (0xe4,0x004cc5b4,true),(0x44,0x004cc5b4,true),
                (0x48,0x004cc5b4,true),(0x40,0x004cc01c,false)
            ]{
                code.extend([0x8b,0x85]);code.extend(field.to_le_bytes());
                code.extend([0x85,0xc0,0x74,if cdecl{10}else{7},0x50,0xff,0x15]);
                code.extend(iat.to_le_bytes());
                if cdecl{code.extend([0x83,0xc4,4]);}
                code.extend([0xc7,0x85]);code.extend(field.to_le_bytes());code.extend(0u32.to_le_bytes());
            }
            code.extend([0xff,0x15,0x38,0xc0,0x4c,0,0xc7,0x45,0x3c,0,0,0,0,
                0x68,0xcc,0x3f,0x46,0,0xc3]);
            code
        }
        fn movie_allocation_guard_code(stage:usize,site:u32,original:&[u8])->Vec<u8>{
            let mut code=Vec::new();
            let jump=|code:&mut Vec<u8>,addr:u32|{code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);};
            if stage==0 {
                // Initialize fields not initialized by the original constructor.
                code.extend([0x89,0x5d,0x40,0x89,0x9d,0xe0,0,0,0]);
                code.extend(original);jump(&mut code,site+original.len() as u32);
                return code;
            }
            if stage==3 {return Self::movie_allocation_cleanup_code(false);}
            // Preserve flags on the original success path. For calloc
            // failures the two cdecl arguments are still on the stack.
            code.push(0x9c);
            let mut failures=Vec::new();
            if stage==1 {
                code.extend([0x8b,0x44,0x24,0x14,0x83,0xf8,40,0x72,0]);
                failures.push(code.len()-1);
                code.extend([0x3d,0,0,0x10,0,0x77,0]);failures.push(code.len()-1);
            }else{
                code.extend([0x85,0xc0,0x74,0]);failures.push(code.len()-1);
                if stage==2 {
                    code.extend([0x83,0x7d,0x44,0,0x74,0]);failures.push(code.len()-1);
                }
            }
            code.push(0x9d);code.extend(original);jump(&mut code,site+original.len() as u32);
            let failure=code.len();
            for off in failures{code[off]= (failure-off-1) as u8;}
            code.push(0x9d);
            if stage==2{
                // Keep a successful output-header allocation even if input
                // allocation failed, so cleanup can release either one.
                code.extend([0x89,0x45,0x48]);
            }
            if stage>=4{code.extend([0x83,0xc4,8]);}
            code.extend(Self::movie_allocation_cleanup_code(stage==5));
            code
        }
        const MOVIE_ALLOCATION_SITES:[(u32,&'static [u8]);6]=[
            (0x00463efa,&[0x89,0x9d,4,1,0,0]),
            (0x00463f41,&[0x8b,0x44,0x24,0x10,0x8b,0x3d,0xac,0xc4,0x4c,0]),
            (0x00463f6c,&[0x89,0x45,0x48,0x8b,0x55,0x44]),
            (0x00463fc7,&[0xe8,0xca,0x23,6,0]),
            (0x004640b5,&[0x89,0x85,0xe4,0,0,0,0x8b,0x45,0x48]),
            (0x0046413f,&[0x89,0x45,0x10,0x8b,0x45,0x48]),
        ];
        pub(crate) fn install_movie_allocation_guards(&mut self)->Result<(),String>{
            for (site,expected) in Self::MOVIE_ALLOCATION_SITES.into_iter().chain([
                (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3][..]),
                (0x004640b3,&[0xff,0xd7][..]),
                (0x0046413d,&[0xff,0xd7][..]),
                (0x00463d71,&[0x89,0x46,0x44,0x89,0x46,0x48,0x89,0x86,0xe4,0,0,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie allocation image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie allocation guard signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for (stage,(site,original)) in Self::MOVIE_ALLOCATION_SITES.into_iter().enumerate(){
                thunks.push(self.map_thunks(&Self::movie_allocation_guard_code(stage,site,original))?);
            }
            for ((site,original),thunk) in Self::MOVIE_ALLOCATION_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie allocation protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const MOVIE_OUTPUT_SITES:[(u32,&'static [u8]);7]=[
            (0x00463709,&[0x8b,0xe8,0x3b,0xef,0x74,0x6a]),
            (0x00463720,&[0x85,0xc0,0x75,4,0x89,0x44,0x24,0x10]),
            (0x0046374b,&[0x85,0xc0,0x75,4,0x89,0x44,0x24,0x10]),
            (0x00464628,&[0x8b,0x4c,0x24,0x14,0x33,0xd2,0x8b,0xc1]),
            (0x004644ba,&[0x8b,0x86,4,1,0,0]),
            (0x004644fb,&[0x8b,0x86,4,1,0,0]),
            (0x00464528,&[0x8b,0x86,4,1,0,0]),
        ];
        fn movie_output_guard_code(stage:usize)->Vec<u8>{
            fn jump(code:&mut Vec<u8>,addr:u32){code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);}
            let mut code=Vec::new();
            if stage>=4{
                // All original callers either test the result as BOOL or
                // ignore it. The internal next-frame cursor wraps to zero
                // on the last successful frame; never conflate that with a
                // failure. The elapsed-time EOF guard ends the scene.
                code.extend([0xb8,1,0,0,0]);
                jump(&mut code,Self::MOVIE_OUTPUT_SITES[stage].0+6);
                return code;
            }
            if stage==3{
                // ECX is still needed for the first length at Unlock;
                // EAX is the SECOND length used to advance the sample cursor.
                code.extend([0x8b,0x4c,0x24,0x14,0x8b,0x44,0x24,0x10,0x33,0xd2]);
                jump(&mut code,0x00464630);
                return code;
            }
            if stage==0{
                // Non-looping movie update: finish when the elapsed target
                // is outside the stream; never draw the old output at EOF.
                code.extend([0x8b,0xe8,0x85,0xed,0x78,0,0x3b,0x6b,0x4c,0x7d,0,
                    0x3b,0xef,0x74,6]);
                jump(&mut code,0x0046370f);
                jump(&mut code,0x00463779);
                let failure=code.len();
                code[5]=(failure-6) as u8;code[10]=(failure-11) as u8;
            }else{
                code.extend([0x85,0xc0,0x74,6]);
                jump(&mut code,if stage==1{0x00463728}else{0x00463753});
                if stage==2 {
                    // Matched unlock of the retail render surface, before
                    // abandoning the failed frame rather than presenting it.
                    code.extend([0xb8,0xd0,0x68,0x4a,0,0xff,0xd0]);
                }
            }
            code.extend([0xc7,0x44,0x24,0x10,0,0,0,0]);
            jump(&mut code,0x00463779);code
        }
        pub(crate) fn install_movie_output_guards(&mut self)->Result<(),String>{
            for (site,expected) in Self::MOVIE_OUTPUT_SITES.into_iter().chain([
                (0x0046371b,&[0xe8,0x80,0x0c,0,0][..]),
                (0x0046373d,&[0xe8,0xfe,0x30,4,0][..]),
                (0x00463746,&[0xe8,0x55,0x0c,0,0][..]),
                (0x00463753,&[0xe8,0x78,0x31,4,0][..]),
                (0x00463779,&[0x8b,0x44,0x24,0x10,0x5f,0x5e][..]),
                (0x00464603,&[0xe8,0xc4,0x1d,6,0][..]),
                (0x00464630,&[0xf7,0xb6,0x68,1,0,0][..]),
                (0x00464648,&[0x8b,0x54,0x24,4,0x50,0x51][..]),
                (0x004644c0,&[0x5f,0x5e,0xc2,4,0][..]),
                (0x00464501,&[0xc7,0x86,0xdc,1,0,0,0,0,0,0][..]),
                (0x0046452e,&[0x5f,0x5e,0xc2,4,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie output image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie output guard signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for stage in 0..Self::MOVIE_OUTPUT_SITES.len(){
                thunks.push(self.map_thunks(&Self::movie_output_guard_code(stage))?);
            }
            for ((site,original),thunk) in Self::MOVIE_OUTPUT_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie output protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const MOVIE_AUDIO_SITES:[(u32,&'static [u8]);13]=[
            (0x004641b7,&[0xc7,7,0,0,0,0,0x8b,0x46,0x38]),
            (0x00464209,&[0x89,0x86,0xc4,1,0,0]),
            (0x00464253,&[0x8b,0x86,0xe0,1,0,0]),
            (0x0046427e,&[0x89,0x86,0xcc,1,0,0]),
            (0x004642cc,&[0x89,0x86,0xd0,1,0,0]),
            (0x00464328,&[0x89,0x86,0xcc,1,0,0]),
            (0x0046435f,&[0x5f,0x5e,0x5b,0x59,0xc3]),
            (0x0046437c,&[0x89,0x86,0xd0,1,0,0]),
            (0x004a387f,&[0x8d,0x4c,0x24,0x0c,0x8b,0xf0]),
            (0x004641f1,&[0x8b,0x44,0x24,0x0c,0x8b,0x1d,0xac,0xc4,0x4c,0]),
            (0x00464261,&[0x8b,0x86,0x60,1,0,0]),
            (0x00464307,&[0x0f,0xaf,0x86,0x68,1,0,0]),
            (0x004642d2,&[0x8b,0x86,0xc8,1,0,0,0x33,0xd2,0xc7,0x86,0xdc,1,0,0,1,0,0,0]),
        ];
        fn movie_audio_cleanup_code()->Vec<u8>{
            let mut code=Vec::new();
            // The sound object, if ever published, owns the DirectSound
            // buffer but not the caller's PCM/format allocations.
            code.extend([0x8b,0x8e,0xd0,1,0,0,0x85,0xc9,0x74,7,
                0xb8,0x10,0x39,0x4a,0,0xff,0xd0,0xc7,0x86,0xd0,1,0,0,0,0,0,0]);
            for (field,iat,cdecl) in [(0x1ccu32,0x004cc5b4u32,true),
                (0x1c4,0x004cc5b4,true),(0x134,0x004cc01c,false)]{
                code.extend([0x8b,0x86]);code.extend(field.to_le_bytes());
                code.extend([0x85,0xc0,0x74,if cdecl{10}else{7},0x50,0xff,0x15]);
                code.extend(iat.to_le_bytes());
                if cdecl{code.extend([0x83,0xc4,4]);}
                code.extend([0xc7,0x86]);code.extend(field.to_le_bytes());code.extend(0u32.to_le_bytes());
            }
            code.extend([0xc7,0x86,0x30,1,0,0,0,0,0,0,0x5f,0x5e,0x5b,0x59,0xc3]);
            code
        }
        fn movie_audio_guard_code(stage:usize)->Vec<u8>{
            let (site,original)=Self::MOVIE_AUDIO_SITES[stage];
            if stage==6{return Self::movie_audio_cleanup_code();}
            if stage==12{
                // Both halves were primed before playback. Retain the half
                // extent in the object, but start the AVI sample cursor after
                // the complete ring. Refill the first half only after crossing.
                let mut code=vec![0x8b,0x86,0xc8,1,0,0,0x01,0xc0,0x33,0xd2,
                    0xc7,0x86,0xdc,1,0,0,0,0,0,0];
                code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
                return code;
            }
            if stage>=9{
                let mut code=Vec::new();
                let mut failure=Vec::new();
                let branch=|code:&mut Vec<u8>,failure:&mut Vec<usize>,op:u8|{
                    code.extend([op,0]);failure.push(code.len()-1);
                };
                match stage {
                    9=>{
                        // The PCM format read by DirectSound has at least
                        // 16 bytes. Bound allocation before calling calloc.
                        code.extend(&original[..4]);
                        code.extend([0x83,0xf8,16]);branch(&mut code,&mut failure,0x72);
                        code.extend([0x3d,0,0,1,0]);branch(&mut code,&mut failure,0x77);
                        code.extend(&original[4..]);
                    }
                    10=>{
                        // Two equal, sample-aligned halves must fit the
                        // existing 16 MiB DirectSound secondary-buffer limit.
                        code.extend(original);
                        code.extend([0x85,0xc0]);branch(&mut code,&mut failure,0x74);
                        code.extend([0x3d,0,0,0x80,0]);branch(&mut code,&mut failure,0x77);
                        code.extend([0x33,0xd2,0xf7,0xb6,0x68,1,0,0,0x85,0xd2]);
                        branch(&mut code,&mut failure,0x75);
                        code.extend(original);
                    }
                    11=>{
                        // Signed sample-count multiplication must not
                        // wrap or exceed the actual buffer provider limit.
                        code.extend(original);branch(&mut code,&mut failure,0x70);
                        code.extend([0x85,0xc0]);branch(&mut code,&mut failure,0x7e);
                        code.extend([0x3d,0,0,0,1]);branch(&mut code,&mut failure,0x77);
                    }
                    _=>unreachable!(),
                }
                code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
                for at in failure{code[at]=(code.len()-at-1) as u8;}
                code.extend(Self::movie_audio_cleanup_code());return code;
            }
            if stage==8{
                // The movie-only sound factory has not constructed its local
                // resource yet. On calloc failure return via its SEH epilogue.
                return vec![0x85,0xc0,0x74,12,0x8d,0x4c,0x24,0x0c,0x8b,0xf0,
                    0x68,0x85,0x38,0x4a,0,0xc3,0x33,0xf6,0x68,0xfa,0x38,0x4a,0,0xc3];
            }
            let mut code=Vec::new();
            if stage==0 {
                code.extend([0xc7,0x86,0xcc,1,0,0,0,0,0,0]);
            }else{
                code.push(0x9c);
                if stage==2{
                    // AVISTREAMINFO.dwSampleSize is the PCM divisor used
                    // by the constructor and all subsequent ring refills.
                    code.extend([0x83,0xbe,0x68,1,0,0,0,0x7e,0]);
                }else{code.extend([0x85,0xc0,0x74,0]);}
                let branch=code.len()-1;
                code.push(0x9d);code.extend(original);
                if stage==3{code.extend([0x01,0xc9]);} // initial read spans both halves
                code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
                code[branch]=(code.len()-branch-1) as u8;
                code.push(0x9d);code.extend(Self::movie_audio_cleanup_code());
                return code;
            }
            code.extend(original);code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_movie_audio_guards(&mut self)->Result<(),String>{
            for (site,expected) in Self::MOVIE_AUDIO_SITES.into_iter().chain([
                (0x00464202,&[0x83,0xc4,8][..]),
                (0x0046427b,&[0x83,0xc4,8][..]),
                (0x004642c7,&[0xe8,0x84,0xf5,3,0][..]),
                (0x00464284,&[0x33,0xd2,0x6a,0,0x6a,0,0x51,0x50,0x8b,0xc1,0xf7,0xb6,0x68,1,0,0][..]),
                (0x004642e4,&[0xf7,0xb6,0x68,1,0,0][..]),
                (0x00464325,&[0x83,0xc4,8][..]),
                (0x0046435c,&[0x83,0xc4,0x10][..]),
                (0x00464377,&[0xe8,0xd4,0xf4,3,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie audio image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie audio guard signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for stage in 0..Self::MOVIE_AUDIO_SITES.len(){
                thunks.push(self.map_thunks(&Self::movie_audio_guard_code(stage))?);
            }
            for ((site,original),thunk) in Self::MOVIE_AUDIO_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie audio protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
    }
