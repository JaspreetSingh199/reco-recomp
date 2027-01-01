    impl LiveMemory {

        // The two archive loaders attach a shared palette to a newly loaded
        // image. Its original embedded palette may have been allocated by
        // the image reader; release only owned storage, never shared palette
        // or the independent alpha mask. Preserve all other flags.
        // The original simulation clock has one private previous-time word.
        // Reset and update now store raw u32 milliseconds there; public
        // absolute/accumulated float fields and original scale/cap stay intact.
        const SIM_TICK_SITES:[(u32,&'static [u8]);3]=[
            (0x004a56aa,&[0x89,0x44,0x24,0,0xc7,0x44,0x24,4,0,0,0,0,
                0xdf,0x6c,0x24,0,0xd8,0x0d,0x50,0x2f,0x4d,0,0xd9,0x1d,0xb0,0x2f,0x4e,0]),
            (0x004a5713,&[0xd9,0xc0,0xd8,0x25,0xb0,0x2f,0x4e,0,0xd9,0x1d,0x2c,0xb4,0x56,0]),
            (0x004a576e,&[0xd9,0x1d,0xb0,0x2f,0x4e,0]),
        ];
        fn simulation_tick_delta_code(previous:u32,scale:u32,delta:u32,resume:u32)->Vec<u8>{
            // The original GetTickCount result is still in [ESP] and the
            // following word is zero. Preserve EFLAGS (the original TEST
            // selects the frame cap), EAX and the three existing x87 values.
            let mut code=vec![0x9c,0x8b,0x54,0x24,4,0x8b,0xca,0x2b,0x15];
            code.extend(previous.to_le_bytes());
            code.extend([0x89,0x0d]);code.extend(previous.to_le_bytes());
            code.extend([0x89,0x54,0x24,4,0xdf,0x6c,0x24,4,0xd8,0x0d]);
            code.extend(scale.to_le_bytes());
            code.extend([0xd9,0x1d]);code.extend(delta.to_le_bytes());
            code.extend([0x9d,0x68]);code.extend(resume.to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_simulation_tick_precision_fix(&mut self)->Result<(),String>{
            for (site,expected) in Self::SIM_TICK_SITES.into_iter().chain([
                (0x004a56a5,&[0xe8,0x26,3,0,0][..]),
                (0x004a56d3,&[0xe8,0xf8,2,0,0,0x89,0x44,0x24,0,0xc7,0x44,0x24,4,0,0,0,0,0xdf,0x6c,0x24,0][..]),
                (0x004a570b,&[0x85,0xc0,0xd9,0x15,0xb4,0x2f,0x4e,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("simulation clock image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||
                    off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("simulation clock signature mismatch".into());
                }
            }
            if self.read_bytes(0x004d2f50,4)?!=0.001f32.to_le_bytes()||
                !self.probe_data(0x004e2fb0,4,true)||!self.probe_data(0x0056b42c,4,true){
                return Err("simulation clock data signature mismatch".into());
            }
            let thunk=self.map_thunks(&Self::simulation_tick_delta_code(0x004e2fb0,0x004d2f50,0x0056b42c,0x004a5721))?;
            let page=0x004a5000 as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("simulation clock protection change failed".into());}
            for (index,(site,original)) in Self::SIM_TICK_SITES.into_iter().enumerate(){
                let mut patch=vec![0x90;original.len()];
                match index{
                    0=>patch[..5].copy_from_slice(&[0xa3,0xb0,0x2f,0x4e,0]), // reset raw tick
                    1=>{patch[0]=0xe9;patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());}
                    _=>patch[..2].copy_from_slice(&[0xdd,0xd8]), // pop old absolute x87 value
                }
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        // Verified RGB565 keyed indexed uniform-alpha spans: the partial
        // alpha branch discarded the texel index and indexed the palette
        // with the signed destination RGB565 word. Zero-extend the texel
        // into EAX and use it for the palette read; preserve color blending,
        // key rejection, alpha endpoints and original instruction extents.
        const PALETTED_ALPHA_PATCHES:[(u32,&'static [u8],&'static [u8]);4]=[
            (0x0049c070,&[0x66,0x0f,0xb6,0x04,0x01],&[0x0f,0xb6,0x04,0x01,0x90]),
            (0x0049c0a2,&[0x0f,0xbf,0x7d,0,0x33,0xc0,0x8b,0xcf,0x66,0x8b,0x04,0x7e],
                &[0x0f,0xbf,0x7d,0,0x8b,0xcf,0x0f,0xb7,0x04,0x46,0x90,0x90]),
            (0x0049c280,&[0x66,0x0f,0xb6,0x04,0x01],&[0x0f,0xb6,0x04,0x01,0x90]),
            (0x0049c2b2,&[0x0f,0xbf,0x7d,0,0x33,0xc0,0x8b,0xcf,0x66,0x8b,0x04,0x7e],
                &[0x0f,0xbf,0x7d,0,0x8b,0xcf,0x0f,0xb7,0x04,0x46,0x90,0x90]),
        ];
        pub(crate) fn install_paletted_uniform_alpha_fix(&mut self)->Result<(),String>{
            for (site,expected,replacement) in Self::PALETTED_ALPHA_PATCHES{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("paletted alpha image missing")?;
                let off=(site-base) as usize;
                if expected.len()!=replacement.len()||
                    off.checked_add(expected.len()).is_none_or(|end|end>*len)||
                    off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("paletted alpha signature mismatch".into());
                }
            }
            // All four replacements share this one executable page. Check
            // every signature before enabling writes or publishing a patch.
            let page=0x0049c000 as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("paletted alpha protection change failed".into());}
            for (site,_,replacement) in Self::PALETTED_ALPHA_PATCHES{
                unsafe{std::ptr::copy_nonoverlapping(replacement.as_ptr(),site as *mut u8,replacement.len());}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        const PALETTE_ATTACH_SITES:[(u32,&'static [u8]);2]=[
            (0x0046ddd0,&[0x8b,0x46,0x18,0x85,0xc0,0x74,0x19]),
            (0x0046d9ea,&[0xa1,0x7c,0xd7,0x53,0,0x8b,0x0c,0x90,0x89,0x4b,0x18]),
        ];
        fn palette_attach_code(fallback:bool)->Vec<u8>{
            let mut code=Vec::new();
            let reg=if fallback{3}else{6}; // EBX / ESI image descriptor
            let resume=if fallback{0x0046d9f5u32}else{0x0046de0c};
            if fallback{
                code.extend([0xa1,0x7c,0xd7,0x53,0,0x8b,0x0c,0x90]);
            }else{
                code.extend([0x8b,0x97,0xa0,0,0,0,0x8b,0x45,0x24,0x03,0xd0,
                    0xa1,0x7c,0xd7,0x53,0,0x8b,0x0c,0x90]);
            }
            code.extend([0x85,0xc0|(reg<<3)|reg,0x74,0]);let null=code.len()-1;
            code.extend([0x8b,0x40|reg,0x18,0x85,0xc0,0x74,0]);let mut retain=vec![code.len()-1];
            code.extend([0x39,0xc8,0x74,0]);retain.push(code.len()-1);
            code.extend([0xf6,0x40|reg,9,0x80,0x74,0]);retain.push(code.len()-1);
            code.extend([0xf6,0x40|reg,9,0x10,0x75,0]);retain.push(code.len()-1);
            code.extend([0x51,0x50,0xff,0x15,0xb4,0xc5,0x4c,0,0x83,0xc4,4,0x59]);
            let attach=code.len();
            for off in retain{code[off]=(attach-off-1) as u8;}
            code.extend([0x80,0x60|reg,9,0x7f,0x66,0xc7,0x40|reg,0x0e,0,1,
                0x89,0x48|reg,0x18]);
            code[null]=(code.len()-null-1) as u8;
            code.push(0x68);code.extend(resume.to_le_bytes());code.push(0xc3);code
        }
        pub(crate) fn install_palette_attachment_fix(&mut self)->Result<(),String>{
            for (site,expected) in Self::PALETTE_ATTACH_SITES.into_iter().chain([
                (0x0046ddc1,&[0xe8,0xaa,0x11,0,0][..]),
                (0x0046ddf0,&[0x66,0xc7,0x46,0x0e,0,1][..]),
                (0x0046de09,&[0x89,0x4e,0x18][..]),
                (0x0046d9d3,&[0xe8,0x98,0x15,0,0][..]),
                (0x0046ed23,&[0xf6,0x46,9,0x40][..]),
                (0x0046ed45,&[0x8a,0x4e,9,0xf6,0xc1,0x80,0x74,0x1a,0xf6,0xc1,0x10][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("palette attachment image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("palette attachment signature mismatch".into());
                }
            }
            let thunks=[self.map_thunks(&Self::palette_attach_code(false))?,self.map_thunks(&Self::palette_attach_code(true))?];
            for ((site,original),thunk) in Self::PALETTE_ATTACH_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("palette attachment protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        // Verified sound snapshots are lists owned by the caller. Stop and
        // resume traverse them; the original destructor frees only list nodes.
        const SOUND_SNAPSHOT_SITES:[(u32,&'static [u8]);8]=[
            (0x00417d94,&[0xe8,0x67,0x87,8,0]),
            (0x0042f73e,&[0xe8,0xbd,0x0d,7,0]),
            (0x0042f95a,&[0xe8,0xa1,0x0b,7,0]),
            (0x00463035,&[0xe8,0xc6,0xd4,3,0]),
            (0x00407098,&[0xe8,0xf3,0x94,9,0]),
            (0x00435f23,&[0xe8,0x68,0xa6,6,0]),
            (0x004a0733,&[0x8b,0x44,0x24,0x10,0x5b]),
            (0x004a0790,&[0x8b,0x44,0x24,0x10,0x5b]),
        ];
        fn sound_snapshot_code(stage:usize)->Vec<u8>{
            if stage>=6{
                let site=Self::SOUND_SNAPSHOT_SITES[stage].0;
                // The mute/unmute routine's EBX owns its temporary snapshot;
                // the return value is a separate local restored afterward.
                let mut code=vec![0x8b,0xcb,0xb8,0xf0,5,0x4a,0,0xff,0xd0,
                    0x8b,0x44,0x24,0x10,0x5b,0x68];
                code.extend((site+5).to_le_bytes());code.push(0xc3);return code;
            }
            let mut code=vec![0x85,0xc9,0x74,0,0x51,0xb8];
            let target=if stage<4{0x004a0500u32}else{0x004a0590};
            code.extend(target.to_le_bytes());
            code.extend([0xff,0xd0,0x59,0x50,0xb8,0xf0,5,0x4a,0,0xff,0xd0,0x58]);
            if stage>=4{
                code.extend([0xc7,0x46,if stage==4{0x0c}else{0x18},0,0,0,0]);
            }
            code.push(0xc3);
            code[3]=(code.len()-4) as u8;
            code.extend([0x33,0xc0,0xc3]);code
        }
        pub(crate) fn install_sound_snapshot_cleanup(&mut self)->Result<(),String>{
            for (site,expected) in Self::SOUND_SNAPSHOT_SITES.into_iter().chain([
                (0x00417d8d,&[0xe8,0x5e,0x82,8,0,0x8b,0xc8][..]),
                (0x0042f737,&[0xe8,0xb4,8,7,0,0x8b,0xc8][..]),
                (0x0042f953,&[0xe8,0x98,6,7,0,0x8b,0xc8][..]),
                (0x0046302e,&[0xe8,0xbd,0xcf,3,0,0x8b,0xc8][..]),
                (0x00406fa4,&[0x89,0x46,0x0c][..]),
                (0x00435d81,&[0x89,0x46,0x18][..]),
                (0x00407091,&[0x8b,0x4e,0x0c,0x85,0xc9,0x74,5][..]),
                (0x00435f1c,&[0x8b,0x4e,0x18,0x85,0xc9,0x74,5][..]),
                (0x004a05f0,&[0x57,0x8b,0xf9,0x85,0xff,0x74,0x6f][..]),
                (0x004a0641,&[0x8b,0x4f,4,0x51,0xe8,0x20,0x55,2,0][..]),
                (0x004a06b5,&[0xe8,0x36,0xf9,0xff,0xff,0x8b,0x0d,0xac,0xb2,0x56,0,0x8b,0xd8][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sound snapshot image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("sound snapshot signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for stage in 0..Self::SOUND_SNAPSHOT_SITES.len(){thunks.push(self.map_thunks(&Self::sound_snapshot_code(stage))?);}
            for (stage,((site,_),thunk)) in Self::SOUND_SNAPSHOT_SITES.into_iter().zip(thunks).enumerate(){
                let mut patch=[if stage<6{0xe8}else{0xe9},0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("sound snapshot protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const SOUND_RESUME_GAIN_SITES:[(u32,&'static [u8]);5]=[
            (0x004a059b,&[0xd9,2,0x8b,0x47,4,0x8b,8,0xd8,0x61,0x10]),
            (0x004a0408,&[0x85,0xc0,0x8b,0xf9,0x74,0x27,0x8b,0x4e,0x24,3,0xc8,0x8b,0x46,8,0x89,0x4e,0x24,0x51,0x8b,0x10]),
            (0x0049fd43,&[0xe8,0xc8,0xfc,0xff,0xff]),
            (0x0049fd97,&[0xe8,0x74,0xfc,0xff,0xff]),
            (0x004a122a,&[0x89,0x46,0x24,0xe8,0xfe,0x17,0,0]),
        ];
        fn sound_resume_gain_code()->Vec<u8>{
            let mut code=Vec::new();
            let jump=|code:&mut Vec<u8>,addr:u32|{code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);};
            code.extend([0x83,0x3d,0xac,0xb2,0x56,0,0,0x75,0]);
            let legacy=code.len()-1;
            // Snapshot list sentinel stores the pre-menu linear slider; use
            // the original gain-to-DirectSound conversion for both values.
            // The old path multiplies this float's value by 10000 before
            // adding it to the individual stored DirectSound volume.
            code.extend([0x8b,0x47,4,0x8b,8,0x50,0x51,0x52,
                0xff,0x32,0xb8,0xa0,0xf9,0x49,0,0xff,0xd0,0x50,
                0x8b,0x4c,0x24,8,0xff,0x71,0x10,
                0xb8,0xa0,0xf9,0x49,0,0xff,0xd0,
                0x5a,0x2b,0xd0,0x52,0xdb,4,0x24,0x83,0xc4,4,
                0xd8,0x35,0xc0,0x2e,0x4d,0,0x5a,0x59,0x58]);
            jump(&mut code,0x004a05a5);
            code[legacy]=(code.len()-legacy-1) as u8;
            code.extend(Self::SOUND_RESUME_GAIN_SITES[0].1);
            jump(&mut code,0x004a05a5);code
        }
        // Two retail callers pass ECX=source and retain the pre-slider
        // multiplier in their outer argument frame. Retain both operands
        // before the original call and publish only its returned voice.
        fn sound_capture_play_code(provider:u32,multiplier_offset:u8)->Vec<u8>{
            let mut code=vec![0x55,0x8b,0xec,0x83,0xec,8,
                0x8b,0x41,0x10,0x89,0x45,0xfc,0x8b,0x45,multiplier_offset,0x89,0x45,0xf8,
                0xff,0x75,0x10,0xff,0x75,0x0c,0xff,0x75,8,
                0xb8,0x10,0xfa,0x49,0,0xff,0xd0,
                0x9c,0x60,0xff,0x75,0xf8,0xff,0x75,0xfc,0x50,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x61,0x9d,0x8b,0xe5,0x5d,0xc2,0x0c,0]);
            code
        }
        fn sound_capture_set_code(provider:u32)->Vec<u8>{
            // Original setter argument at ESP+16, then flags/registers and
            // factor=1 add 40 bytes. Preserve the original call ABI.
            let mut code=vec![0x89,0x46,0x24,0x9c,0x60,0x68,0,0,0x80,0x3f,
                0xff,0x74,0x24,0x38,0x56,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x61,0x9d,0x68,0x32,0x12,0x4a,0,
                0x68,0x30,0x2a,0x4a,0,0xc3]);
            code
        }
        fn sound_resume_source_code(provider:u32)->Vec<u8>{
            let mut code=vec![0x8b,0xf9,0x9c,0x60,0x56,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x83,0xf8,0xff,0x74,0]);
            let fallback=code.len()-1;
            // Native helper performs retail's own volume conversion.
            // Restore its result into saved ECX before popad.
            code.extend([0x50,0xb8,0xa0,0xf9,0x49,0,0xff,0xd0,
                0x89,0x44,0x24,0x18,0x61,0x9d,0x8b,0x46,8,0xeb,0]);
            let clamp=code.len()-1;
            code[fallback]=(code.len()-fallback-1) as u8;
            code.extend([0x61,0x9d,0x85,0xc0,0x75,6,0x68,0x35,4,0x4a,0,0xc3,
                0x8b,0x4e,0x24,3,0xc8,0x8b,0x46,8]);
            code[clamp]=(code.len()-clamp-1) as u8;
            code.extend([0x85,0xc9,0x7e,2,0x33,0xc9,0x81,0xf9,0xf0,0xd8,0xff,0xff,
                0x7d,5,0xb9,0xf0,0xd8,0xff,0xff,0x89,0x4e,0x24,0x51,0x8b,0x10,
                0x68,0x1c,4,0x4a,0,0xc3]);
            code
        }
        pub(crate) fn install_sound_resume_gain(&mut self,capture:u32,resume:u32)->Result<(),String>{
            for (site,expected) in Self::SOUND_RESUME_GAIN_SITES.into_iter().chain([
                (0x0049f9a0,&[0x55,0x8b,0xec,0xd9,0x45,8,0xd8,0x1d,0xb0,0x2e,0x4d,0][..]),
                (0x0049f9d2,&[0xd9,5,4,0x22,0x4e,0,0xd9,0x45,8,0xd9,0xf1][..]),
                (0x004a04d1,&[0xd9,0x44,0x24,0x10,0xd8,0x0d,0xc0,0x2e,0x4d,0][..]),
                (0x004a040e,&[0x8b,0x4e,0x24,3,0xc8,0x8b,0x46,8][..]),
                (0x004a05c9,&[0xe8,0xc2,0xfe,0xff,0xff][..]),
                (0x0049fd29,&[0xd9,0x41,0x10,0xc7,0x41,0x30,0,0,0,0,0x50,0xa1,0xc4,0xb3,0x56,0,0x51,0xd8,8,0xd8,0x4c,0x24,0x10,0xd9,0x1c,0x24][..]),
                (0x0049fd80,&[0xd9,0x41,0x10,0xd8,0x4c,0x24,8,0xa1,0xc4,0xb3,0x56,0,0x56,0x6a,0,0x51,0xd8,8,0x33,0xd2,0xd9,0x1c,0x24][..]),
                (0x004a1213,&[0x51,0xd9,1,0xd8,0x4c,0x24,0x0c,0xd9,0x1c,0x24][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sound gain image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("sound resume gain signature mismatch".into());
                }
            }
            if self.read_bytes(0x004d2ec0,4)?!=10000f32.to_le_bytes(){return Err("sound resume gain constant mismatch".into());}
            let thunks=[self.map_thunks(&Self::sound_resume_gain_code())?,
                self.map_thunks(&Self::sound_resume_source_code(resume))?,
                self.map_thunks(&Self::sound_capture_play_code(capture,24))?,
                self.map_thunks(&Self::sound_capture_play_code(capture,28))?,
                self.map_thunks(&Self::sound_capture_set_code(capture))?];
            for (index,((site,original),thunk)) in Self::SOUND_RESUME_GAIN_SITES.into_iter().zip(thunks).enumerate(){
                let mut patch=vec![0x90;original.len()];patch[0]=if index==2||index==3{0xe8}else{0xe9};
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("sound gain protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const CD_SELECTION_SITES:[(u32,&'static [u8]);2]=[
            (0x0042f1ea,&[0x83,0xe9,2,0xf7,0xf9]),
            (0x0042f8c0,&[0x83,0xe9,2,0xf7,0xf9]),
        ];
        fn cd_selection_guard_code(site:u32)->Vec<u8>{
            let mut code=vec![0x83,0xf9,2,0x72,0,0x74,0,0x83,0xe9,2,0xf7,0xf9];
            let jump=|code:&mut Vec<u8>,addr:u32|{code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);};
            jump(&mut code,site+5);
            // A single audio track is track 2; keep the original caller's
            // subsequent +2. A data-only/no-device disc starts no playback.
            code[6]=(code.len()-7) as u8;
            code.extend([0x33,0xd2]);jump(&mut code,site+5);
            code[4]=(code.len()-5) as u8;
            jump(&mut code,if site==0x0042f1ea{0x0042f1fe}else{0x0042f8d4});
            code
        }
        pub(crate) fn install_cd_selection_guard(&mut self)->Result<(),String>{
            for (site,expected) in Self::CD_SELECTION_SITES.into_iter().chain([
                (0x0042f1e0,&[0xe8,0x4b,0x37,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
                (0x0042f8b6,&[0xe8,0x75,0x30,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
                (0x0042f1ef,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0xe2,0x33,7,0][..]),
                (0x0042f8c5,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0x0c,0x2d,7,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("CD selection image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("CD selection signature mismatch".into());
                }
            }
            let thunks=[self.map_thunks(&Self::cd_selection_guard_code(0x0042f1ea))?,
                self.map_thunks(&Self::cd_selection_guard_code(0x0042f8c0))?];
            for ((site,_),thunk) in Self::CD_SELECTION_SITES.into_iter().zip(thunks){
                let mut patch=[0xe9,0,0,0,0];patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("CD selection protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        pub(crate) fn install_retail_warning_thunk(&mut self,provider:u32)->Result<(),String>{
            let site=0x00404e80u32;
            let original=[0xc3,0x90,0x90,0x90,0x90];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("retail warning image missing")?;
            let off=(site-base) as usize;
            if off+original.len()>*len||off%4096+original.len()>4096||pages[off/4096]!=5||
               unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=original{
                return Err("retail warning signature mismatch".into());
            }
            // Preserve the no-op's GPRs, flags and cdecl caller stack.
            // pushfd; pushad; lea eax,[esp+36]; push eax; call provider.
            let mut code=vec![0x9c,0x60,0x8d,0x44,0x24,0x24,0x50,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x61,0x9d,0xc3]);
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe9,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("retail warning protection change failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        pub(crate) fn install_movie_audio_clock_thunk(&mut self,provider:u32)->Result<(),String>{
            let site=0x00463704u32;
            let original=[0xe8,0x9d,0x29,6,0];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie clock image missing")?;
            let off=(site-base) as usize;
            if off+original.len()>*len||off%4096+original.len()>4096||pages[off/4096]!=5||
               unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=original{
                return Err("movie audio clock signature mismatch".into());
            }
            // Retain the original x87 truncation and pass controller, wall
            // target and previous displayed frame to a stdcall provider.
            let mut code=vec![0xb8,0xa6,0x60,0x4c,0,0xff,0xd0,0x57,0x50,0x53,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x68,0x09,0x37,0x46,0,0xc3]);
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe9,0,0,0,0];patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("movie audio clock protection change failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Both retail movie update paths truncate dwRate/dwScale to integer
        // FPS. Use the original stream header fraction, and bypass playback
        // when initialization never published the active video controller.
        fn movie_clock_guard_code(looping:bool)->Vec<u8>{
            let mut code=if looping{vec![0x9c]}else{vec![0x8b,0x5e,0x10,0x9c]};
            let mut failures=Vec::new();
            if !looping{
                code.extend([0x85,0xdb,0x74,0]);failures.push(code.len()-1);
            }
            let reg=if looping{6}else{3};
            // Active flag, positive signed scale/rate, and (for the modulo
            // path) positive stream length. No x87 operation on failure.
            code.extend([0x83,0x78|reg,0x3c,1,0x75,0]);failures.push(code.len()-1);
            for field in [0x64,0x68].into_iter().chain(looping.then_some(0x4c)){
                code.extend([0x83,0x78|reg,field,0,0x7e,0]);failures.push(code.len()-1);
            }
            code.push(0x9d);
            if looping{
                code.extend([0xdb,0x46,0x68,0xda,0x76,0x64]); // FILD rate; FIDIV scale
            }else{
                code.extend([0xdd,0x44,0x24,0x18,0xdc,0x66,0x18,
                    0xda,0x4b,0x68,0xda,0x73,0x64]); // elapsed * rate / scale
            }
            let resume=if looping{0x004bfe5au32}else{0x00463704};
            code.push(0x68);code.extend(resume.to_le_bytes());code.push(0xc3);
            let failure=code.len();
            for off in failures{code[off]=(failure-off-1) as u8;}
            code.push(0x9d);
            if !looping{code.extend([0xc7,0x44,0x24,0x10,0,0,0,0]);}
            let skip=if looping{0x004bfe6eu32}else{0x00463779};
            code.push(0x68);code.extend(skip.to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_movie_error_guards(&mut self)->Result<(),String>{
            let sites:[(u32,&[u8]);5]=[
                (0x0046409e,&[0x8b,0x3d,0xac,0xc4,0x4c,0]),
                (0x004640ea,&[0x8b,0x4d,0x68,0x8b,0x75,0x64]),
                (0x0046445a,&[0x33,0xc0,0x5f,0x5e,0xc2,4,0]),
                (0x004636f4,&[0x8b,0x5e,0x10,0xdd,0x44,0x24,0x18,0xdc,0x66,0x18,0xda,0x8b,0xec,0,0,0]),
                (0x004bfe54,&[0xdb,0x86,0xec,0,0,0]),
            ];
            // Also verify the calls and the matching critical-section success
            // path rather than treating unrelated matching MOVs as patch sites.
            for (site,expected) in sites.iter().copied().chain([
                (0x00464099,&[0xe8,0x10,0x23,0x06,0][..]),
                (0x004640e5,&[0xe8,0xb8,0x22,0x06,0][..]),
                (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3][..]),
                (0x0046440f,&[0x57,0xff,0x15,0xd0,0xc0,0x4c,0][..]),
                (0x00464461,&[0x57,0xff,0x15,0xc4,0xc0,0x4c,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie code image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie error guard signature mismatch".into());
                }
            }
            let blocks=[Self::movie_init_guard_code(false),Self::movie_init_guard_code(true),
                // The decode failure epilogue omitted the matched leave.
                vec![0x57,0xff,0x15,0xc4,0xc0,0x4c,0,0x33,0xc0,0x5f,0x5e,0xc2,4,0],
                Self::movie_clock_guard_code(false),Self::movie_clock_guard_code(true)];
            let mut thunks=Vec::new();
            for code in &blocks{thunks.push(self.map_thunks(code)?);}
            for ((site,expected),thunk) in sites.into_iter().zip(thunks){
                let mut patch=vec![0x90;expected.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie guard code protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
    }
