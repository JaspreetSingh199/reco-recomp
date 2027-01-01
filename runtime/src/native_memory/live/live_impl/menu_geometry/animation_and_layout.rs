    impl LiveMemory {
        fn menu_anim_code(scale:u32,width:u32,height:u32,scratch:u32,draw:u32)->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {
                static recoil_menu_anim_start:u8;static recoil_menu_anim_end:u8;static recoil_menu_anim_bounds:u8;
                static recoil_menu_anim_scale:u8;static recoil_menu_anim_width:u8;static recoil_menu_anim_height:u8;
                static recoil_menu_anim_scratch:u8;static recoil_menu_anim_draw:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||scratch==0||draw==0{return Err("menu animation parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_anim_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_anim_end) as usize;
            let len=end.checked_sub(start).ok_or("menu animation thunk bounds")?;
            let bounds=(core::ptr::addr_of!(recoil_menu_anim_bounds) as usize).checked_sub(start).ok_or("menu animation bounds entry")?;
            if len==0||len>4096||bounds>=len{return Err("menu animation thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_anim_scale),scale),
                (core::ptr::addr_of!(recoil_menu_anim_width),width),(core::ptr::addr_of!(recoil_menu_anim_height),height),
                (core::ptr::addr_of!(recoil_menu_anim_scratch),scratch),(core::ptr::addr_of!(recoil_menu_anim_draw),draw)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu animation operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("menu animation operand overflow")?)
                    .ok_or("menu animation operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,bounds as u32))
        }
        pub(crate) fn install_menu_animation_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let draw_site=0x004bfeadu32;
            let bounds_site=0x004bff94u32;
            // 4bfead calls the shared image draw; 4bff94 passes the local
            // RECT to the virtual bounds setter. Both must be installed.
            for (site,expected) in [(draw_site,&[0xe8,0x4e,0xf6,0xfc,0xff][..]),
                (bounds_site,&[0x8d,0x44,0x24,0x0c,0x50,0x8b,0xce,0xff,0x52,0x1c][..])]{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu animation image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("menu animation signature mismatch".into());
                }
            }
            // The raster routine only accepts dimensions <=2048. One shared
            // scratch buffer serves the synchronous custom-screen draw path.
            let len=((width.min(2048) as usize)*(height.min(2048) as usize)*2+4095)&!4095;
            if len==0{return Err("empty menu animation scratch".into());}
            let p=unsafe{mmap(std::ptr::null_mut(),len,3,0x22,-1,0)};
            if p as usize==usize::MAX{eprintln!("NATIVE_MENU_ANIMATION_SCALE unavailable: scratch allocation failed");return Ok(());}
            let scratch=p as u32;
            if scratch==0||scratch.checked_add(len as u32).is_none(){
                unsafe{munmap(p,len);}eprintln!("NATIVE_MENU_ANIMATION_SCALE unavailable: scratch address");return Ok(());
            }
            self.images.insert(scratch,(len,vec![3;len/4096]));
            let (code,bounds)=Self::menu_anim_code(scale,width,height,scratch,0x0048f500)?;
            let thunk=self.map_thunks(&code)?;
            // Both callsites lie in the same verified executable page.
            let page=(draw_site&!4095) as *mut c_void;
            let mut draw_patch=[0xe8,0,0,0,0];
            draw_patch[1..].copy_from_slice(&thunk.wrapping_sub(draw_site+5).to_le_bytes());
            let mut bounds_patch=[0x8d,0x44,0x24,0x0c,0x50,0xe8,0,0,0,0];
            bounds_patch[6..].copy_from_slice(&thunk.wrapping_add(bounds).wrapping_sub(bounds_site+10).to_le_bytes());
            if unsafe{mprotect(page,4096,3)}!=0{return Err("menu animation code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(draw_patch.as_ptr(),draw_site as *mut u8,5);
                std::ptr::copy_nonoverlapping(bounds_patch.as_ptr(),bounds_site as *mut u8,10);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }


        fn menu_canvas_fits(scale:u32,width:u32,height:u32)->bool{
            (101..=300).contains(&scale) && width<=8192 && height<=8192 &&
                u64::from(width)*100>=640*u64::from(scale) &&
                u64::from(height)*100>=480*u64::from(scale)
        }

        fn menu_layout_code(scale:u32,width:u32,height:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_menu_layout_start:u8;static recoil_menu_layout_end:u8;
                static recoil_menu_layout_scale:u8;static recoil_menu_layout_center_sub:u8;
                static recoil_menu_layout_center_add:u8;
            }
            let start=core::ptr::addr_of!(recoil_menu_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("menu layout thunk bounds")?;
            if len==0||len>4096{return Err("menu layout thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let scale=if Self::menu_canvas_fits(scale,width,height){scale}else{100};
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_layout_scale),scale),
                (core::ptr::addr_of!(recoil_menu_layout_center_sub),height/2),
                (core::ptr::addr_of!(recoil_menu_layout_center_add),height/2)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu layout operand")?;
                code.get_mut(off..off+4).ok_or("menu layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }

        pub(crate) fn install_menu_layout_positions(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            unsafe extern "C" {
                static recoil_menu_position_start:u8;static recoil_menu_position_end:u8;
                static recoil_menu_position_layout:u8;
            }
            // The y argument is already pushed at these three sites;
            // retain the original x calculation and push before CALL.
            let sites:[(u32,&[u8],&[u8]);3]=[
                (0x004b9d08,&[0x8b,0xce,0x50,0xff,0x52,0x0c],&[0x50]),
                (0x004b9e14,&[0x03,0xc1,0x8b,0xce,0x50,0xff,0x52,0x0c],&[0x03,0xc1,0x50]),
                (0x004ba17a,&[0x51,0x8b,0xce,0xff,0x52,0x0c],&[0x51]),
            ];
            for (site,expected,_) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu layout image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("menu layout signature mismatch".into());
                }
            }
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let start=core::ptr::addr_of!(recoil_menu_position_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_position_end) as usize;
            let len=end.checked_sub(start).ok_or("menu position thunk bounds")?;
            if len==0||len>4096{return Err("menu position thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let off=(core::ptr::addr_of!(recoil_menu_position_layout) as usize).checked_sub(start).ok_or("menu position operand")?;
            code.get_mut(off..off+4).ok_or("menu position operand bounds")?.copy_from_slice(&layout.to_le_bytes());
            let thunk=self.map_thunks(&code)?;
            let pages=[0x004b9000u32,0x004ba000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p as *mut c_void,4096,5)}!=0{std::process::abort();}}
                    return Err("menu position protection failed".into());
                }
            }
            for (site,expected,prefix) in sites{
                let mut patch=prefix.to_vec();
                patch.push(0xe8);
                patch.extend_from_slice(&thunk.wrapping_sub(site+expected.len() as u32).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            for page in pages{if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}}
            self.install_text_only_layout(scale,width,height)
        }

        fn menu_button_code(scale:u32,width:u32,height:u32,group:u32,layout:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_menu_button_start:u8;static recoil_menu_button_end:u8;
                static recoil_menu_button_scale:u8;static recoil_menu_button_width:u8;
                static recoil_menu_button_height:u8;static recoil_menu_button_group:u8;static recoil_menu_button_layout:u8;
                static recoil_menu_preview_layout:u8;static recoil_menu_preview_width:u8;static recoil_menu_preview_height:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||group==0{return Err("menu button parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_button_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_button_end) as usize;
            let len=end.checked_sub(start).ok_or("menu button thunk bounds")?;
            if len==0||len>4096{return Err("menu button thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_button_scale),scale),
                (core::ptr::addr_of!(recoil_menu_button_width),width),
                (core::ptr::addr_of!(recoil_menu_button_height),height),
                (core::ptr::addr_of!(recoil_menu_button_group),group),
                (core::ptr::addr_of!(recoil_menu_button_layout),layout),
                (core::ptr::addr_of!(recoil_menu_preview_layout),layout),(core::ptr::addr_of!(recoil_menu_preview_width),width),
                (core::ptr::addr_of!(recoil_menu_preview_height),height)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu button operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("menu button operand overflow")?).ok_or("menu button operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        // RADIO groups construct each child through a separate virtual binder
        // rather than the top-level postbind callback. Replay both original
        // arguments, run the same owned-image transaction, and reproduce
        // the original load of [esi] before the parent sets selection data.
        fn menu_radio_child_code(button:u32)->Vec<u8>{
            let mut code=vec![0xff,0x74,0x24,0x08,0xff,0x74,0x24,0x08,
                0xff,0x52,0x7c,0x8b,0x0e,0xb8];
            code.extend_from_slice(&button.to_le_bytes());
            code.extend_from_slice(&[0xff,0xd0,0x8b,0x06,0xc2,0x08,0x00]);
            code
        }
        pub(crate) fn install_menu_button_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites=[(0x004ba0a6u32,&[0xff,0x90,0x80,0,0,0][..]),
                (0x004b8c9cu32,&[0xff,0x52,0x7c,0x8b,0x06][..])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu button image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("menu button/radio postbind signature mismatch".into());
                }
            }
            let group=self.map_thunks(&Self::ui_group_code(scale,21,0,[0,0],None)?)?;
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let thunk=self.map_thunks(&Self::menu_button_code(scale,width,height,group,layout)?)?;
            let radio=self.map_thunks(&Self::menu_radio_child_code(thunk))?;
            let pages=sites.map(|(site,_)|(site&!4095) as *mut c_void);
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p,4096,5)}!=0{std::process::abort();}}
                    return Err("menu button/radio code protection failed".into());
                }
            }
            for ((site,expected),target) in sites.into_iter().zip([thunk,radio]){
                let mut patch=[0xe8,0,0,0,0,0x90];
                patch[1..5].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,expected.len());}
            }
            for page in pages{if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn menu_list_code(scale:u32,width:u32,height:u32,group:u32,layout:u32)->Result<Vec<u8>,String>{
            unsafe extern "C"{
                static recoil_menu_list_start:u8;static recoil_menu_list_end:u8;
                static recoil_menu_list_layout:u8;static recoil_menu_list_scale:u8;
                static recoil_menu_list_width:u8;static recoil_menu_list_height:u8;
                static recoil_menu_list_art_width:u8;static recoil_menu_list_art_height:u8;
                static recoil_menu_list_group:u8;
            }
            if !Self::menu_canvas_fits(scale,width,height)||group==0||layout==0{return Err("menu list parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_list_start) as usize;
            let len=(core::ptr::addr_of!(recoil_menu_list_end) as usize).checked_sub(start).ok_or("menu list bounds")?;
            if len==0||len>4096{return Err("menu list length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_list_layout),layout),
                (core::ptr::addr_of!(recoil_menu_list_scale),scale),(core::ptr::addr_of!(recoil_menu_list_width),width),
                (core::ptr::addr_of!(recoil_menu_list_height),height),(core::ptr::addr_of!(recoil_menu_list_art_width),width),
                (core::ptr::addr_of!(recoil_menu_list_art_height),height),(core::ptr::addr_of!(recoil_menu_list_group),group)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu list operand")?;
                code.get_mut(off..off+4).ok_or("menu list operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_menu_list_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let site=0x004b8f54u32;
            let expected=[0xe8,0x87,0x01,0x00,0x00];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu list image missing")?;
            let off=(site-base) as usize;
            if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                return Err("menu list allocator signature mismatch".into());
            }
            let group=self.map_thunks(&Self::ui_group_code(scale,3,0,[0,0],None)?)?;
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let prepare=self.map_thunks(&Self::menu_list_code(scale,width,height,group,layout)?)?;
            // Keep the original allocator's stack arguments and return address.
            // Only the verified seven-row, two-above configuration is supported.
            let mut wrapper=vec![0x83,0x7c,0x24,0x04,0x07,0x75,0x13,0x83,0x7c,0x24,0x08,0x02,0x75,0x0c,
                0x51,0xb8];
            wrapper.extend_from_slice(&prepare.to_le_bytes());
            wrapper.extend_from_slice(&[0xff,0xd0,0x59,0x90,0x90,0x90,0xb8,0xe0,0x90,0x4b,0x00,0xff,0xe0]);
            let thunk=self.map_thunks(&wrapper)?;
            let mut patch=[0xe8,0,0,0,0];patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("menu list protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn text_button_code()->Result<(Vec<u8>,[u32;2]),String>{
            unsafe extern "C" {
                static recoil_text_button_start:u8;static recoil_text_button_end:u8;
                static recoil_text_button_getter:u8;static recoil_text_button_binder:u8;
            }
            let start=core::ptr::addr_of!(recoil_text_button_start) as usize;
            let end=core::ptr::addr_of!(recoil_text_button_end) as usize;
            let len=end.checked_sub(start).ok_or("text button thunk bounds")?;
            if len==0||len>4096{return Err("text button thunk size".into());}
            let mut offsets=[0;2];
            for (i,symbol) in [core::ptr::addr_of!(recoil_text_button_getter),core::ptr::addr_of!(recoil_text_button_binder)].into_iter().enumerate(){
                let off=(symbol as usize).checked_sub(start).ok_or("text button entry")?;
                if off>=len{return Err("text button entry bounds".into());}
                offsets[i]=off as u32;
            }
            Ok((unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec(),offsets))
        }

        pub(crate) fn install_text_button_bounds(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites=[(0x004b539fu32,[0x8b,0x8f,0x10,0x01,0,0]),
                (0x004b890eu32,[0x8b,0x86,0x10,0x01,0,0])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("text button image missing")?;
                let off=(site-base) as usize;
                if off+6>*len||off%4096>4090||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,6)}!=expected.as_slice(){
                    return Err("text button bounds signature mismatch".into());
                }
            }
            let (code,offsets)=Self::text_button_code()?;
            let thunk=self.map_thunks(&code)?;
            let pages=sites.map(|(site,_)|(site&!4095) as *mut c_void);
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p,4096,5)}!=0{std::process::abort();}}
                    return Err("text button code protection failed".into());
                }
            }
            for (i,(site,_)) in sites.into_iter().enumerate(){
                let mut patch=[0xe9,0,0,0,0,0x90];
                patch[1..5].copy_from_slice(&thunk.wrapping_add(offsets[i]).wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,6);}
            }
            for page in pages{if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

    }
