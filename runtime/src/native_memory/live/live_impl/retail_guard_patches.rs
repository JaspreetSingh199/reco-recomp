    impl LiveMemory {
        // Inclusive bottom coordinate must be strictly below framebuffer height.
        // Core: y=463, height=18, limit=480; the old JBE admitted row 480.
        const ALPHA_BOTTOM_CLIP: [u8; 5] = [0x76, 0x03, 0x8d, 0x42, 0xff];
        pub(crate) fn install_alpha_bottom_clip_fix(&mut self) -> Result<(), String> {
            let site = 0x0048f61fu32;
            let expected = Self::ALPHA_BOTTOM_CLIP;
            let (&base, (len, pages)) = self.images.range(..=site).next_back()
                .ok_or("alpha clip image missing")?;
            let off = (site - base) as usize;
            if off.checked_add(expected.len()).is_none_or(|end| end > *len)
                || off % 4096 + expected.len() > 4096
                || pages[off / 4096] != 5
                || unsafe { std::slice::from_raw_parts(site as *const u8, expected.len()) } != expected
            {
                return Err("alpha bottom clip signature mismatch".into());
            }
            let page = (site & !4095) as *mut c_void;
            if unsafe { mprotect(page, 4096, 3) } != 0 {
                return Err("alpha clip code protection failed".into());
            }
            unsafe { *(site as *mut u8) = 0x72; } // JB instead of JBE
            if unsafe { mprotect(page, 4096, 5) } != 0 { std::process::abort(); }
            Ok(())
        }

        // Both difficulty filename selectors checked a different archive
        // collection than their immediate loader. Use the loader's own
        // mounted-archive search and translate its -1 miss sentinel to BOOL.
        fn difficulty_archive_lookup_code()->[u8;17]{
            [0xb8,0xc0,0xd1,0x48,0,0xff,0xd0,0x83,0xf8,0xff,0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xc3]
        }
        pub(crate) fn install_difficulty_archive_lookup(&mut self)->Result<(),String>{
            let sites:[(u32,[u8;5]);2]=[
                (0x0041de1a,[0xe8,0x21,0xef,0x06,0]),
                (0x0041fe7a,[0xe8,0xc1,0xce,0x06,0]),
            ];
            for (site,expected) in sites.iter().map(|(site,bytes)|(*site,bytes.as_slice())).chain([
                (0x0041df59,&[0xe8,0x62,0xee,0x06,0][..]),
                (0x0042054c,&[0xe8,0x6f,0xc8,0x06,0][..]),
                (0x0048ce0d,&[0xe8,0xae,0x03,0,0][..]),
                (0x0048d1c0,&[0x56,0x57,0x8b,0xf9,0x8b,0x0d,0x84,0xb1,0x56,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("difficulty archive image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("difficulty archive lookup signature mismatch".into());
                }
            }
            let thunk=self.map_thunks(&Self::difficulty_archive_lookup_code())?;
            for (site,_) in sites{
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("difficulty archive code protection failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
        // The script's scroll-off routine passed NULL as the output of the
        // node-to-model getter. Use the verified model field and setter's
        // scroll bit/rate fields instead, without changing unrelated flags.
        const SCROLL_OFF_ORIGINAL:[u8;32]=[
            0x8b,0x4c,0x24,0x04,0x85,0xc9,0x74,0x07,0x33,0xd2,0xe8,0x31,0x26,0xf8,0xff,
            0x32,0xc0,0xc2,0x04,0x00,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90];
        const SCROLL_SETTER_SIGNATURE:[u8;32]=[
            0x8b,0x41,0x04,0x83,0xe2,0x01,0xc1,0xe2,0x05,0x24,0xdf,0x0b,0xd0,0x8b,0x44,0x24,
            0x08,0x89,0x51,0x04,0x8b,0x54,0x24,0x04,0x89,0x41,0x28,0x89,0x51,0x24,0x33,0xc0];
        const SCROLL_OFF_REPLACEMENT:[u8;32]=[
            0x8b,0x4c,0x24,0x04, // mov ecx,[esp+4]
            0x85,0xc9,0x74,0x13, // skip null node
            0x8b,0x49,0x3c,0x85,0xc9,0x74,0x0c, // skip null model
            0x80,0x61,0x04,0xdf, // clear only scroll-enable bit
            0x31,0xc0,0x89,0x41,0x24,0x89,0x41,0x28, // zero both rates
            0x31,0xc0,0xc2,0x04,0x00]; // original callee cleanup
        pub(crate) fn install_script_scroll_off_fix(&mut self)->Result<(),String>{
            let site=0x004c58c0u32;
            for (addr,expected) in [
                (site,Self::SCROLL_OFF_ORIGINAL.as_slice()),
                (0x004760f8,Self::SCROLL_SETTER_SIGNATURE.as_slice()),
                (0x00447f26,&[0x8b,0x41,0x3c,0x89,0x02,0x33,0xc0,0xc3][..]),
                (0x004c4009,&[0xe8,0xb2,0x18,0,0][..]),
                (0x004c40d8,&[0xe8,0xe3,0x17,0,0][..]),
            ]{
                let (&base,(len,pages))=self.images.range(..=addr).next_back().ok_or("script scroll image missing")?;
                let off=(addr-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(addr as *const u8,expected.len())}!=expected{
                    return Err("script scroll-off signature mismatch".into());
                }
            }
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("script scroll code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(Self::SCROLL_OFF_REPLACEMENT.as_ptr(),site as *mut u8,32);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Names are pu + three type digits + a variable decimal instance.
        // Decode the two fields independently instead of atoi(name+2)/100.
        fn pickup_name_parser_code()->[u8;119]{
            [0x53,0x56,0x57,0x89,0xce,0x89,0xd7,0x31,0xdb,0x85,0xf6,0x74,0x61,0x66,0x81,0x3e,0x70,0x75,0x75,0x5a,0x8d,0x4e,0x02,0xba,0x03,0x00,0x00,0x00,0x0f,0xb6,0x01,0x83,0xe8,0x30,0x83,0xf8,0x09,0x77,0x47,0x6b,0xdb,0x0a,0x01,0xc3,0x41,0x4a,0x75,0xec,0x83,0xfb,0x28,0x73,0x39,0x31,0xc0,0x8d,0x56,0x18,0x80,0x39,0x00,0x74,0x2f,0x39,0xd1,0x73,0x2b,0x0f,0xb6,0x31,0x85,0xf6,0x74,0x20,0x83,0xee,0x30,0x83,0xfe,0x09,0x77,0x1c,0x3d,0xcc,0xcc,0xcc,0x0c,0x77,0x15,0x6b,0xc0,0x0a,0x01,0xf0,0x70,0x0e,0x3d,0xff,0xff,0xff,0x7f,0x74,0x07,0x41,0xeb,0xd5,0x89,0x1f,0xeb,0x05,0xb8,0xff,0xff,0xff,0xff,0x5f,0x5e,0x5b,0xc3]
        }
        pub(crate) fn install_pickup_instance_parser(&mut self)->Result<(),String>{
            let site=0x0041db98u32;
            let expected=[
                0x8d,0x46,0x02,0x50,0xff,0x15,0xd8,0xc4,0x4c,0x00,0x8b,0xf8,0xb8,0x1f,0x85,0xeb,0x51,
                0xf7,0xef,0xc1,0xfa,0x05,0x8b,0xca,0x83,0xc4,0x04,0xc1,0xe9,0x1f,0x03,0xd1,0x8b,0xca,0x8b,
                0xc1,0xf7,0xd8,0xc1,0xe0,0x02,0x2b,0xc1,0x83,0xf9,0x28,0x8d,0x14,0x80,0x8d,0x3c,0x97,0x7e,
                0x06,0x33,0xc0,0x5f,0x5e,0x5b,0xc3];
            for (addr,signature) in [(site,expected.as_slice()),
                (0x0041dae8,&[0x68,0xe0,0xc1,0x4d,0,0x52,0xff,0x15,0xc4,0xc5,0x4c,0][..]),
                (0x0041dbd4,&[0x89,0x4e,0x1c,0xa1,0x30,0x33,0x4f,0][..]),
                (0x0041dbf5,&[0x8b,0x50,0x14,0x8d,0x4f,0x01,0x3b,0xca,0x7e,0x03,0x89,0x48,0x14][..]) ]{
                let (&base,(len,pages))=self.images.range(..=addr).next_back().ok_or("pickup parser image missing")?;
                let off=(addr-base) as usize;
                if off.checked_add(signature.len()).is_none_or(|end|end>*len)||off%4096+signature.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(addr as *const u8,signature.len())}!=signature{
                    return Err("pickup instance parser signature mismatch".into());
                }
            }
            // Guard the original generator format too; never change stored names.
            if self.read_bytes(0x004dc1e0,11)?!=b"pu%03d%02d\0"{return Err("pickup name format mismatch".into());}
            let parser=self.map_thunks(&Self::pickup_name_parser_code())?;
            // ESI is the node, ECX type and EDI instance at the original
            // success continuation; retain original object/id/counter logic.
            let mut adapter=vec![0x6a,0,0x89,0xe2,0x89,0xf1,0xb8];
            adapter.extend(parser.to_le_bytes());
            adapter.extend([0xff,0xd0,0x59,0x89,0xc7,0x83,0xf8,0xff,0x75,0x06,0x68]);
            adapter.extend(0x0041dbceu32.to_le_bytes());adapter.push(0xc3);
            adapter.push(0x68);adapter.extend(0x0041dbd4u32.to_le_bytes());adapter.push(0xc3);
            let thunk=self.map_thunks(&adapter)?;
            let mut patch=[0xe9,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("pickup parser code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // 46fa10 reads one buffered event; the scene controller then drains
        // the rest through normal gameplay input. Retry non-key events only
        // for that exact caller, stopping immediately at an empty queue.
        fn scene_skip_retry_code(caller:u32,done:u32,retry:u32)->Vec<u8>{
            let mut code=vec![0x85,0xf6,0x75,0x1e, // nonzero key -> done
                0x83,0x7c,0x24,0x14,0,0x75,0x11, // original blocking mode -> retry
                0x81,0x7c,0x24,0x18];
            code.extend(caller.to_le_bytes());
            code.extend([0x75,0x0d,0x83,0x7c,0x24,0x10,0,0x74,0x06,0x68]);
            code.extend(retry.to_le_bytes());code.push(0xc3);
            code.push(0x68);code.extend(done.to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_scene_skip_input_fix(&mut self)->Result<(),String>{
            let sites:[(u32,&[u8]);2]=[
                (0x0046fb5b,&[0x85,0xf6,0x75,0x28,0x8b,0x44,0x24,0x14,0x85,0xc0,0x74,0x20,0xe9,0xc5,0xfe,0xff,0xff]),
                (0x00463026,&[0x8b,0x4e,0x1c,0x8b,0x01,0xff,0x50,0x0c]),
            ];
            for (addr,expected) in sites.iter().copied().chain([
                (0x0046301b,&[0x33,0xc9,0xe8,0xee,0xc9,0,0,0x85,0xc0,0x74,0x23][..]),
                (0x0046fa10,&[0x83,0xec,0x08,0x53,0x55,0x56,0x57,0x89,0x4c,0x24,0x14,0xc7,0x44,0x24,0x10,1,0,0,0][..]),
                (0x0046f59c,&[0xb8,0xd4,0x1c,0x56,0,0xc7,0,0,0,0,0,0x83,0xc0,0x08,0x3d,0xc4,0x5b,0x56,0,0x72,0xf0][..])
            ]){
                let (&base,(len,pages))=self.images.range(..=addr).next_back().ok_or("scene skip image missing")?;
                let off=(addr-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(addr as *const u8,expected.len())}!=expected{
                    return Err("scene skip signature mismatch".into());
                }
            }
            let retry=self.map_thunks(&Self::scene_skip_retry_code(0x00463022,0x0046fb87,0x0046fa31))?;
            // Consume the scene's skip press/release through the original
            // keyboard reset routine, then perform the original scene cleanup.
            let cleanup=self.map_thunks(&[0xb8,0x50,0xf4,0x46,0,0xff,0xd0,
                0x8b,0x4e,0x1c,0x8b,0x01,0xff,0x50,0x0c,0x68,0x2e,0x30,0x46,0,0xc3])?;
            for ((site,expected),target) in sites.into_iter().zip([retry,cleanup]){
                let mut patch=vec![0x90;expected.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("scene skip code protection failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
        const FINALE_SKIP_SITE:[u8;40]=[
            0x6a,0,0x68,0xb0,0xcc,0x4d,0,0x68,0xd0,0xcb,0x4d,0,0x8d,0x4c,0x24,0x24,
            0xe8,0x83,0x2e,0x03,0,0x6a,0,0x8d,0x4c,0x24,0x1c,0xc7,0x44,0x24,0x74,0,0,0,0,
            0xe8,0xe0,0x37,0x03,0];
        pub(crate) fn install_finale_skip(&mut self)->Result<(),String>{
            let site=0x0042f748u32;
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("finale image missing")?;
            let off=(site-base) as usize;
            if off.checked_add(Self::FINALE_SKIP_SITE.len()).is_none_or(|end|end>*len)||
                off%4096+Self::FINALE_SKIP_SITE.len()>4096||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,Self::FINALE_SKIP_SITE.len())}!=Self::FINALE_SKIP_SITE||
                self.read_bytes(0x004dccb0,11)?!=b"GRANDPRIZE\0"||
                self.read_bytes(0x004dcbd0,8)?!=b"fmv.zrd\0"{
                return Err("finale scene signature mismatch".into());
            }
            // Only the skip flag of the GRANDPRIZE controller is changed.
            // Its caller proceeds directly into the existing credits sequence.
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("finale code protection failed".into());}
            unsafe{*((site+22) as *mut u8)=1;}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Startup-only code fixup, before any guest thread executes.
        pub(crate) fn install_sprite_offset_fix(&mut self)->Result<(),String>{
            let site=0x004b9911u32;
            let expected=[0xe8,0x2a,0xcf,0xfe,0xff];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sprite image missing")?;
            let off=(site-base) as usize;
            if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                return Err("sprite call signature mismatch".into());
            }
            // MOV preserves flags and registers. Tail transfer preserves the
            // original CALL return address and the callee's stack layout.
            let code=[0xc7,0x85,0x44,0xa9,0,0,0,0,0,0,
                      0xc7,0x85,0x48,0xa9,0,0,0,0,0,0,
                      0x68,0x40,0x68,0x4a,0,0xc3];
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe8,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("sprite code protection change failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
    }
