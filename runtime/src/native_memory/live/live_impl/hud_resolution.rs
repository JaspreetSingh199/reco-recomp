    impl LiveMemory {
        pub(crate) fn install_hud_stats_text_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            if !(101..=300).contains(&scale){return Err("stats UI scale out of range".into());}
            // First STATS label is centered by adding half of the existing
            // width delta. Its text rectangle has fixed +/-20 and +10.
            // Weapon count and icon insets now belong to the successful
            // seven-state image transaction, not these independent stats.
            let sites:[(u32,&[u8],i32);4]=[
                (0x004108c4,&[0xe8,0x07,0x32,0,0],0),
                (0x004108fe,&[0x8d,0x47,0xec],-20),
                (0x00410901,&[0x83,0xc7,0x14],20),
                (0x0041091d,&[0x83,0xc0,0x0a],10),
            ];
            for (site,expected,_) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("stats image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len || off%4096+expected.len()>4096 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err(format!("stats text signature mismatch at {site:#x}"));
                }
            }
            let thunk=self.map_thunks(&Self::timer_layout_code(scale,320,None)?)?;
            let pages=[0x00410000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i]{
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("stats code protection failed".into());
                }
            }
            for (site,expected,pixels) in sites {
                if pixels==0 {
                    let mut patch=[0xe8,0,0,0,0];
                    patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                    unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                } else {
                    let mag=(pixels.unsigned_abs()*scale+50)/100;
                    let value=if pixels<0{-(mag as i32)}else{mag as i32};
                    // Max magnitude 60 at 300%, fits signed imm8.
                    unsafe{*((site+expected.len() as u32-1) as *mut u8)=value as i8 as u8;}
                }
            }
            for page in pages{
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        // Startup-only interception of the verified named-image loader CALL.
        // The supplied guest thunk must implement the original fastcall ABI.
        #[allow(dead_code)]
        fn install_hud_loader_thunks(&mut self,code:&[u8],loader_offset:usize)->Result<(),String>{
            // The shared retail loader first tries the archive, then its
            // other registered source. Preserve the original order and null
            // result behavior; widen successful owned images on either path.
            let sites=[(0x0046d904u32,[0xe8,0x27,0x04,0x00,0x00]),
                (0x0046d911u32,[0xe8,0x2a,0x00,0x00,0x00])];
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("HUD loader image missing")?;
                let off=(site-base) as usize;
                if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err("HUD loader call signature mismatch".into());
                }
            }
            let mut fallback=code.to_vec();
            let operand=fallback.get_mut(loader_offset..loader_offset.checked_add(4).ok_or("HUD operand overflow")?)
                .ok_or("HUD fallback loader operand bounds")?;
            if &*operand!=0x0046dd30u32.to_le_bytes().as_slice(){
                return Err("HUD loader thunk operand mismatch".into());
            }
            operand.copy_from_slice(&0x0046d940u32.to_le_bytes());
            let targets=[self.map_thunks(code)?,self.map_thunks(&fallback)?];
            // Both checked sites occupy the same retail code page.
            let page=(sites[0].0 & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("HUD loader protection change failed".into());}
            for ((site,_),thunk) in sites.into_iter().zip(targets) {
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Guest-only fastcall wrapper: both original loaders, exact
        // case-insensitive asset names, owned packed 8/16-bit pixels,
        // nearest-neighbor rows and the same guest CRT allocator.
        #[allow(dead_code)]
        pub(crate) fn install_hud_background_resize(&mut self,scale:u32,height:u32)->Result<(),String>{
            unsafe extern "C" {
                static recoil_hud_resize_start: u8;
                static recoil_hud_resize_end: u8;
                static recoil_hud_loader_operand: u8;
            }
            let start=core::ptr::addr_of!(recoil_hud_resize_start);
            let end=core::ptr::addr_of!(recoil_hud_resize_end);
            let len=(end as usize).checked_sub(start as usize).ok_or("HUD thunk bounds")?;
            if len==0 || len>4096{return Err("HUD thunk size".into());}
            let operand=(core::ptr::addr_of!(recoil_hud_loader_operand) as usize)
                .checked_sub(start as usize).ok_or("HUD loader operand bounds")?;
            let mut code=unsafe{core::slice::from_raw_parts(start,len)}.to_vec();
            Self::patch_hud_background_scale(&mut code,start as usize,scale,height)?;
            self.install_hud_loader_thunks(&code,operand)
        }

        fn patch_hud_background_scale(code:&mut [u8],start:usize,scale:u32,height:u32)->Result<(),String>{
            if !(100..=300).contains(&scale) || !(480..=4096).contains(&height) {return Err("HUD scale/height bounds".into());}
            unsafe extern "C" {static recoil_hud_scale_operand:u8; static recoil_hud_height_limit:u8;}
            for (operand,expected,value) in [(core::ptr::addr_of!(recoil_hud_scale_operand),100u32,scale),(core::ptr::addr_of!(recoil_hud_height_limit),4096u32,height)] {
                let offset=(operand as usize).checked_sub(start).ok_or("HUD scale operand bounds")?;
                let bytes=code.get_mut(offset..offset+4).ok_or("HUD scale operand bounds")?;
                if &*bytes!=expected.to_le_bytes().as_slice(){return Err("HUD scale operand mismatch".into());}
                bytes.copy_from_slice(&value.to_le_bytes());
            }
            Ok(())
        }

        #[cfg(test)]
        fn hud_test_thunk(&mut self, values:[u32;4],scale:u32,height:u32)->Result<u32,String>{
            unsafe extern "C" {
                static recoil_hud_resize_start:u8;
                static recoil_hud_resize_end:u8;
                static recoil_hud_loader_operand:u8;
                static recoil_hud_width_operand:u8;
                static recoil_hud_malloc_operand:u8;
                static recoil_hud_free_operand:u8;
            }
            let start=core::ptr::addr_of!(recoil_hud_resize_start) as usize;
            let end=core::ptr::addr_of!(recoil_hud_resize_end) as usize;
            let mut code=unsafe{core::slice::from_raw_parts(start as *const u8,end-start)}.to_vec();
            let operands=[core::ptr::addr_of!(recoil_hud_loader_operand),core::ptr::addr_of!(recoil_hud_width_operand),core::ptr::addr_of!(recoil_hud_malloc_operand),core::ptr::addr_of!(recoil_hud_free_operand)];
            for (operand,value) in operands.into_iter().zip(values){
                let off=(operand as usize).checked_sub(start).ok_or("HUD operand bounds")?;
                code.get_mut(off..off+4).ok_or("HUD operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Self::patch_hud_background_scale(&mut code,start,scale,height)?;
            self.map_thunks(&code)
        }
        // Selector 7 initializes the shared origin (0,144); graphics,
        // animated buttons, text and nested controls all consume both
        // fields before positioning. Keep left anchoring (also the
        // reference compatibility changelog's stated intent) and center
        // the original 480-high layout vertically. Verify the adjacent
        // x store as well before modifying only the y immediate.
        pub(crate) fn install_custom_screen_origin(&mut self,width:u32,height:u32)->Result<(),String>{
            let (_,extended)=render_mode_plan(width,height).ok_or("unsupported custom screen mode")?;
            if !extended{return Ok(());}
            let site=0x004b96c6u32;
            let expected=[0x89,0xbe,0x44,0xa9,0,0,0xc7,0x86,0x48,0xa9,0,0,0x90,0,0,0];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("custom screen image missing")?;
            let off=(site-base) as usize;
            if off+expected.len()>*len || off%4096+expected.len()>4096 || pages[off/4096]!=5 ||
                unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected.as_slice(){
                return Err("custom screen origin signature mismatch".into());
            }
            let origin=(height-480)/2;
            let page=(site & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("custom screen origin protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(origin.to_le_bytes().as_ptr(),(site+12) as *mut u8,4);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        // Verified retail image only; replace video parameter initialization.
        pub(crate) fn install_render_resolution(&mut self,width:u32,height:u32)->Result<(),String>{
            let (mode,extended)=render_mode_plan(width,height).ok_or("unsupported video mode")?;
            // Both retail setters dispatch only IDs 2..7. A synthetic ID
            // falls through the layout setter and clears the selection.
            // Intercept the second setter as well for extended modes, or
            // retail's valid mode-7 path would restore its 1024x768 geometry.
            let sites:&[u32]=if extended {&[0x004a7990,0x00408720]} else {&[0x004a7990]};
            let (&base,_)=self.images.range(..=sites[0]).next_back().ok_or("video image missing")?;
            for &site in sites {
                let (&b,(len,pages))=self.images.range(..=site).next_back().ok_or("video image missing")?;
                let off=(site-b) as usize;
                if b!=base || off+6>*len || off%4096>4090 || pages[off/4096]!=5 {
                    return Err("video hook outside executable image".into());
                }
                let signature=unsafe{std::slice::from_raw_parts(site as *const u8,6)};
                if signature!=[0x8d,0x41,0xfe,0x83,0xf8,0x05] {
                    return Err(format!("unexpected retail video setter at {site:#x}"));
                }
            }
            let values=[(0x00632200u32,width),(0x00632204,height),
                (0x00632220,width),(0x00632224,height),(0x00632240,width),
                (0x00632244,height),(0x00632128,0),(0x00632150,16)];
            let mut code=Vec::new();
            for (address,value) in values {
                let (&b,(n,p))=self.images.range(..=address).next_back().ok_or("video global missing")?;
                let o=(address-b) as usize;
                if b!=base || o+4>*n || p[o/4096]&2==0 {
                    return Err("video global not writable".into());
                }
                code.extend_from_slice(&[0xc7,0x05]);
                code.extend_from_slice(&address.to_le_bytes());
                code.extend_from_slice(&value.to_le_bytes());
            }
            // The retail mode identifier is a pointer to the selected option.
            // Preserve EAX and flags; update the selection when initialized.
            code.extend_from_slice(&[0x9c,0x50,0xa1,0x30,0x5d,0x4e,0x00,
                0x85,0xc0,0x74,0x06,0xc7,0x00]);
            code.extend_from_slice(&mode.to_le_bytes());
            code.extend_from_slice(&[0x58,0x9d]);
            // Retail fastcall setters maintain derived dimensions and origins.
            // Save caller registers and flags around the complete sequence.
            code.extend_from_slice(&[0x9c,0x60]);
            for (target,x,y) in [(0x00408530u32,0u32,0u32),
                (0x00408500,width,height),(0x00408700,0,0),
                (0x004086e0,width,height),(0x004085e0,0,0),
                (0x00408620,width,height),(0x00408680,16,0),
                (0x00408300,0,0)] {
                code.push(0xb9);
                code.extend_from_slice(&x.to_le_bytes());
                code.push(0xba);
                code.extend_from_slice(&y.to_le_bytes());
                code.push(0xb8);
                code.extend_from_slice(&target.to_le_bytes());
                code.extend_from_slice(&[0xff,0xd0]);
            }
            code.extend_from_slice(&[0x61,0x9d,0xc3]);
            let thunk=self.map_thunks(&code)?;
            for &site in sites {
                let mut patch=[0xe9,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site & !4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("video code protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
    }
