    impl LiveMemory {
        fn menu_wrap_code(scale:u32,width:u32,height:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {static recoil_menu_wrap_start:u8;static recoil_menu_wrap_end:u8;
                static recoil_menu_wrap_scale:u8;static recoil_menu_wrap_width:u8;static recoil_menu_wrap_height:u8;}
            let start=core::ptr::addr_of!(recoil_menu_wrap_start) as usize;
            let len=(core::ptr::addr_of!(recoil_menu_wrap_end) as usize).checked_sub(start).ok_or("menu wrap bounds")?;
            if len==0||len>4096{return Err("menu wrap size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (sym,v) in [(core::ptr::addr_of!(recoil_menu_wrap_scale),scale),
                (core::ptr::addr_of!(recoil_menu_wrap_width),width),(core::ptr::addr_of!(recoil_menu_wrap_height),height)]{
                let off=(sym as usize).checked_sub(start).ok_or("menu wrap operand")?;
                code.get_mut(off..off+4).ok_or("menu wrap operand bounds")?.copy_from_slice(&v.to_le_bytes());
            }
            Ok(code)
        }
        fn locator_code(scale:u32,draw:u32)->Result<(Vec<u8>,[u32;2]),String>{
            unsafe extern "C" {static recoil_locator_start:u8;static recoil_locator_end:u8;
                static recoil_locator_bounds:u8;static recoil_locator_hit:u8;
                static recoil_locator_scale:u8;static recoil_locator_draw:u8;}
            let start=core::ptr::addr_of!(recoil_locator_start) as usize;
            let len=(core::ptr::addr_of!(recoil_locator_end) as usize).checked_sub(start).ok_or("locator bounds")?;
            if len==0||len>4096||!(101..=300).contains(&scale)||draw==0{return Err("locator parameters".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut entries=[0;2];
            for (i,sym) in [core::ptr::addr_of!(recoil_locator_bounds),core::ptr::addr_of!(recoil_locator_hit)].into_iter().enumerate(){
                let off=(sym as usize).checked_sub(start).ok_or("locator entry")?;
                if off>=len{return Err("locator entry bounds".into());}entries[i]=off as u32;
            }
            for (sym,v) in [(core::ptr::addr_of!(recoil_locator_scale),scale),(core::ptr::addr_of!(recoil_locator_draw),draw)]{
                let off=(sym as usize).checked_sub(start).ok_or("locator operand")?;
                code.get_mut(off..off+4).ok_or("locator operand bounds")?.copy_from_slice(&v.to_le_bytes());
            }
            Ok((code,entries))
        }
        pub(crate) fn install_menu_briefing_geometry(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites:[(u32,&[u8]);4]=[
                (0x004ba1ad,&[0x8d,0x44,0x24,0x10,0x50,0xff,0x52,0x6c]),
                (0x00403c80,&[0xe9,0x3b,0x88,0x0b,0]),
                (0x00403cc0,&[0x8b,0x16,0x57,0x8b,0x7e,0x34]),
                (0x00404e6a,&[0xe8,0x71,0x76,0x0b,0]),
            ];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("briefing geometry image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("briefing geometry signature mismatch".into());
                }
            }
            // Replace PUSH rect + virtual CALL using the already computed
            // caller-local pointer. The wrapper consumes the same argument.
            // The eight-byte site is too short for LEA+PUSH+CALL, so call
            // an adapter that reconstructs the pointer from the old frame.
            let wrap=self.map_thunks(&Self::menu_wrap_code(scale,width,height)?)?;
            let mut adapter=vec![0x8d,0x44,0x24,0x14,0x87,0x04,0x24,0x50,0xb8];
            // Entry stack: return, caller locals. XCHG places rect in the
            // argument slot; PUSH restores the original return on top.
            adapter.extend_from_slice(&wrap.to_le_bytes());adapter.extend_from_slice(&[0xff,0xe0]);
            let wrap_entry=self.map_thunks(&adapter)?;
            let (code,entries)=Self::locator_code(scale,0x004bc4c0)?;
            let locator=self.map_thunks(&code)?;
            let pages=[0x004ba000u32,0x00403000,0x00404000];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p as *mut c_void,4096,5)}!=0{std::process::abort();}}
                    return Err("briefing geometry protection failed".into());
                }
            }
            for (i,((site,expected),target)) in sites.into_iter().zip([wrap_entry,locator,locator.wrapping_add(entries[0]),locator.wrapping_add(entries[1])]).enumerate(){
                let mut patch=vec![0x90;expected.len()];patch[0]=if i==0||i==3{0xe8}else{0xe9};
                patch[1..5].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            for page in pages{if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn brief_picture_code(scale:u32,width:u32,height:u32,scratch:u32,draw:u32)->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {static recoil_brief_picture_start:u8;static recoil_brief_picture_end:u8;
                static recoil_brief_picture_bounds:u8;static recoil_brief_picture_scale:u8;
                static recoil_brief_picture_width:u8;static recoil_brief_picture_height:u8;
                static recoil_brief_picture_scratch:u8;static recoil_brief_picture_draw:u8;}
            let start=core::ptr::addr_of!(recoil_brief_picture_start) as usize;
            let len=(core::ptr::addr_of!(recoil_brief_picture_end) as usize).checked_sub(start).ok_or("brief picture bounds")?;
            let entry=(core::ptr::addr_of!(recoil_brief_picture_bounds) as usize).checked_sub(start).ok_or("brief picture entry")?;
            if len==0||len>4096||entry>=len||!(101..=300).contains(&scale)||scratch==0||draw==0{return Err("brief picture parameters".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (sym,v) in [(core::ptr::addr_of!(recoil_brief_picture_scale),scale),
                (core::ptr::addr_of!(recoil_brief_picture_width),width),(core::ptr::addr_of!(recoil_brief_picture_height),height),
                (core::ptr::addr_of!(recoil_brief_picture_scratch),scratch),(core::ptr::addr_of!(recoil_brief_picture_draw),draw)]{
                let off=(sym as usize).checked_sub(start).ok_or("brief picture operand")?;
                code.get_mut(off..off+4).ok_or("brief picture operand bounds")?.copy_from_slice(&v.to_le_bytes());
            }
            Ok((code,entry as u32))
        }
        pub(crate) fn install_brief_picture_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites:[(u32,&[u8]);2]=[(0x004038a0,&[0x83,0xec,0x10,0x56,0x8b,0xf1]),
                (0x00404977,&[0x8b,0x4e,0x08,0x8b,0x11,0xff,0x52,0x74])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("brief picture image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("brief picture signature mismatch".into());
                }
            }
            let len=((width.min(2048) as usize)*(height.min(2048) as usize)*2+4095)&!4095;
            let p=unsafe{mmap(std::ptr::null_mut(),len,3,0x22,-1,0)};
            if p as usize==usize::MAX{eprintln!("NATIVE_BRIEF_PICTURE_SCALE unavailable: scratch allocation failed");return Ok(());}
            let scratch=p as u32;
            if scratch==0||scratch.checked_add(len as u32).is_none(){unsafe{munmap(p,len);}return Ok(());}
            self.images.insert(scratch,(len,vec![3;len/4096]));
            // Preserve the exact retail prologue, then resume at its first
            // call. No copied relative instruction or bundled image.
            let original=self.map_thunks(&[0x83,0xec,0x10,0x56,0x8b,0xf1,0x68,0xa6,0x38,0x40,0,0xc3])?;
            let (code,bounds)=Self::brief_picture_code(scale,width,height,scratch,original)?;
            let thunk=self.map_thunks(&code)?;
            let pages=[0x00403000u32,0x00404000];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p as *mut c_void,4096,5)}!=0{std::process::abort();}}
                    return Err("brief picture protection failed".into());
                }
            }
            let mut draw_patch=[0xe9,0,0,0,0,0x90];
            draw_patch[1..5].copy_from_slice(&thunk.wrapping_sub(sites[0].0+5).to_le_bytes());
            let mut bounds_patch=[0x8b,0x4e,0x08,0xe8,0,0,0,0];
            bounds_patch[4..8].copy_from_slice(&thunk.wrapping_add(bounds).wrapping_sub(sites[1].0+8).to_le_bytes());
            unsafe{
                std::ptr::copy_nonoverlapping(draw_patch.as_ptr(),sites[0].0 as *mut u8,6);
                std::ptr::copy_nonoverlapping(bounds_patch.as_ptr(),sites[1].0 as *mut u8,8);
            }
            for page in pages{if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn text_layout_code(width:u32,height:u32,layout:u32)->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {
                static recoil_text_layout_start:u8;static recoil_text_layout_end:u8;
                static recoil_text_layout_entry:u8;static recoil_text_layout_coords:u8;
                static recoil_text_layout_width:u8;static recoil_text_layout_height:u8;
            }
            if width==0||height==0||layout==0{return Err("text layout parameters".into());}
            let start=core::ptr::addr_of!(recoil_text_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_text_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("text layout thunk bounds")?;
            let entry=(core::ptr::addr_of!(recoil_text_layout_entry) as usize).checked_sub(start).ok_or("text layout entry")?;
            if len==0||len>4096||entry>=len{return Err("text layout thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_text_layout_coords),layout),
                (core::ptr::addr_of!(recoil_text_layout_width),width),(core::ptr::addr_of!(recoil_text_layout_height),height)]{
                let off=(symbol as usize).checked_sub(start).ok_or("text layout operand")?;
                code.get_mut(off..off+4).ok_or("text layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,entry as u32))
        }
        fn install_text_only_layout(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let site=0x004b6fa1u32;
            let expected=[0x8b,0x4c,0x24,0x34,0x5b,0x5d,0x5f];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("text layout image missing")?;
            let off=(site-base) as usize;
            if off+7>*len||off%4096>4089||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,7)}!=expected.as_slice(){
                return Err("text layout binder signature mismatch".into());
            }
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let (code,entry)=Self::text_layout_code(width,height,layout)?;
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe9,0,0,0,0,0x90,0x90];
            patch[1..5].copy_from_slice(&thunk.wrapping_add(entry).wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("text layout code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,7);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn menu_image_code(scale:u32,width:u32,height:u32,resize:u32,layout:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_menu_image_start:u8;static recoil_menu_image_end:u8;
                static recoil_menu_image_scale:u8;static recoil_menu_image_width:u8;
                static recoil_menu_image_height:u8;static recoil_menu_image_resize:u8;
                static recoil_menu_image_layout:u8;static recoil_menu_image_strip_y:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||resize==0{return Err("menu image parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_image_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_image_end) as usize;
            let len=end.checked_sub(start).ok_or("menu image thunk bounds")?;
            if len==0||len>4096{return Err("menu image thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_image_scale),scale),
                (core::ptr::addr_of!(recoil_menu_image_width),width),
                (core::ptr::addr_of!(recoil_menu_image_height),height),
                (core::ptr::addr_of!(recoil_menu_image_resize),resize),
                (core::ptr::addr_of!(recoil_menu_image_layout),layout),
                (core::ptr::addr_of!(recoil_menu_image_strip_y),
                    if Self::menu_canvas_fits(scale,width,height){(height as i32/2-384) as u32}else{0x80000000})]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu image operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("menu image operand overflow")?).ok_or("menu image operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_menu_image_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let site=0x004b9c3cu32;
            let expected=[0x50,0x51,0x8b,0xce,0xff,0x52,0x0c];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu image missing")?;
            let off=(site-base) as usize;
            if off+7>*len||off%4096>4089||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,7)}!=expected.as_slice(){
                return Err("menu image position signature mismatch".into());
            }
            let identity=self.map_thunks(&[0x89,0xc8,0xc3])?;
            let resize=self.map_thunks(&Self::font_atlas_code(scale,true,Some([identity,0x004cc5dc,0x004cc5b4]))?)?;
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let thunk=self.map_thunks(&Self::menu_image_code(scale,width,height,resize,layout)?)?;
            let mut patch=[0x50,0x51,0xe8,0,0,0,0];
            patch[3..].copy_from_slice(&thunk.wrapping_sub(site+7).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("menu image code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,7);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

    }
