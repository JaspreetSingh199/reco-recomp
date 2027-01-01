    impl LiveMemory {
        fn sensor_edges_code(overrides:Option<[u32;3]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_sensor_edges_start:u8;static recoil_sensor_edges_end:u8;
                static recoil_sensor_edges_mode:u8;static recoil_sensor_edges_original:u8;static recoil_sensor_edges_rect:u8;
            }
            let start=core::ptr::addr_of!(recoil_sensor_edges_start) as usize;
            let end=core::ptr::addr_of!(recoil_sensor_edges_end) as usize;
            let len=end.checked_sub(start).ok_or("sensor edge thunk bounds")?;
            if len==0||len>4096{return Err("sensor edge thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let values=overrides.unwrap_or([0x00408380,0x00410d10,0x004e6ab0]);
            for (symbol,value) in [core::ptr::addr_of!(recoil_sensor_edges_mode),core::ptr::addr_of!(recoil_sensor_edges_original),core::ptr::addr_of!(recoil_sensor_edges_rect)].into_iter().zip(values){
                if value==0{return Err("sensor edge thunk target".into());}
                let off=(symbol as usize).checked_sub(start).ok_or("sensor edge operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("sensor edge operand overflow")?).ok_or("sensor edge operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_sensor_half_edges(&mut self)->Result<(),String>{
            // Both calls to 410d10 use full-resolution x/y/width/height.
            // The second one is the map-bounds rebuild, reached after
            // initial SENSOR setup; leaving it unpatched undoes the fix.
            let sites=[(0x004103ffu32,[0xe8,0x0c,0x09,0,0]),
                       (0x004100a9u32,[0xe8,0x62,0x0c,0,0])];
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sensor image missing")?;
                let off=(site-base) as usize;
                if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err(format!("sensor edge call signature mismatch at {site:#x}"));
                }
            }
            let thunk=self.map_thunks(&Self::sensor_edges_code(None)?)?;
            // The two checked call sites share the same executable page.
            let page=0x00410000usize as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("sensor edge code protection failed".into());}
            for (site,_) in sites {
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn sensor_layout_code(scale:u32,width:u32,height:u32,group:u32,edges:u32,binders:[u32;2])->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {
                static recoil_sensor_layout_start:u8;static recoil_sensor_layout_end:u8;
                static recoil_sensor_objective:u8;static recoil_sensor_layout_scale:u8;
                static recoil_sensor_layout_width:u8;static recoil_sensor_layout_height:u8;
                static recoil_sensor_layout_group:u8;static recoil_sensor_layout_edges:u8;
                static recoil_sensor_layout_bind:u8;static recoil_sensor_objective_scale:u8;
                static recoil_sensor_objective_bind:u8;
                static recoil_sensor_tab_height:u8;static recoil_sensor_tab_width:u8;static recoil_sensor_tab_group:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||group==0||edges==0||binders.contains(&0){return Err("sensor layout parameters".into());}
            let start=core::ptr::addr_of!(recoil_sensor_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_sensor_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("sensor layout bounds")?;
            let objective=(core::ptr::addr_of!(recoil_sensor_objective) as usize).checked_sub(start).ok_or("sensor objective entry")?;
            if len==0||len>4096||objective>=len{return Err("sensor layout thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_sensor_layout_scale),scale),
                (core::ptr::addr_of!(recoil_sensor_layout_width),width),(core::ptr::addr_of!(recoil_sensor_layout_height),height),
                (core::ptr::addr_of!(recoil_sensor_layout_group),group),(core::ptr::addr_of!(recoil_sensor_layout_edges),edges),
                (core::ptr::addr_of!(recoil_sensor_layout_bind),binders[0]),(core::ptr::addr_of!(recoil_sensor_objective_scale),scale),
                (core::ptr::addr_of!(recoil_sensor_objective_bind),binders[1]),
                (core::ptr::addr_of!(recoil_sensor_tab_height),height),(core::ptr::addr_of!(recoil_sensor_tab_width),width),
                (core::ptr::addr_of!(recoil_sensor_tab_group),group)]{
                let off=(symbol as usize).checked_sub(start).ok_or("sensor layout operand")?;
                code.get_mut(off..off+4).ok_or("sensor layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,objective as u32))
        }
        pub(crate) fn install_sensor_ui_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites=[(0x00410465u32,[0xe8,0xa6,0x37,0,0]),(0x00410512u32,[0xe8,0x19,0x38,0,0])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sensor layout image missing")?;
                let off=(site-base) as usize;
                if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err("sensor layout signature mismatch".into());
                }
            }
            let group=self.map_thunks(&Self::ui_group_code(scale,4,0,[0,0],None)?)?;
            let edges=self.map_thunks(&Self::sensor_edges_code(None)?)?;
            let (code,objective)=Self::sensor_layout_code(scale,width,height,group,edges,[0x00413c10,0x00413d30])?;
            let thunk=self.map_thunks(&code)?;
            let page=0x00410000usize as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("sensor layout code protection failed".into());}
            for ((site,_),target) in sites.into_iter().zip([thunk,thunk.wrapping_add(objective)]){
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn objective_layout_code(scale:u32,width:u32,binders:[u32;3])->Result<(Vec<u8>,[u32;5]),String>{
            unsafe extern "C" {
                static recoil_objective_layout_start:u8;
                static recoil_objective_layout_end:u8;
                static recoil_ol_panel:u8;
                static recoil_ol_title:u8;
                static recoil_ol_body:u8;
                static recoil_ol_primitive:u8;
                static recoil_ol_notice:u8;
                static recoil_ol_panel_bind:u8;
                static recoil_ol_title_bind:u8;
                static recoil_ol_body_bind:u8;
                static recoil_ol_primitive_bind:u8;
                static recoil_ol_notice_bind:u8;
                static recoil_ol_panel_0:u8;
                static recoil_ol_panel_1:u8;
                static recoil_ol_panel_2:u8;
                static recoil_ol_panel_3:u8;
                static recoil_ol_title_0:u8;
                static recoil_ol_title_1:u8;
                static recoil_ol_body_0:u8;
                static recoil_ol_body_1:u8;
                static recoil_ol_primitive_0:u8;
                static recoil_ol_primitive_1:u8;
                static recoil_ol_primitive_2:u8;
                static recoil_ol_primitive_3:u8;
                static recoil_ol_notice_0:u8;
                static recoil_ol_notice_1:u8;
                static recoil_ol_sensor_width:u8;
                static recoil_ol_total_width:u8;
                static recoil_ol_target_width:u8;
            }
            if !(101..=300).contains(&scale)||width==0||binders.contains(&0){return Err("objective layout parameters".into());}
            let start=core::ptr::addr_of!(recoil_objective_layout_start) as usize;
            let len=(core::ptr::addr_of!(recoil_objective_layout_end) as usize).checked_sub(start).ok_or("objective layout bounds")?;
            if len==0||len>4096{return Err("objective layout length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let round=|n:u32|(n*scale+50)/100;
            let entries=[core::ptr::addr_of!(recoil_ol_panel),core::ptr::addr_of!(recoil_ol_title),core::ptr::addr_of!(recoil_ol_body),core::ptr::addr_of!(recoil_ol_primitive),core::ptr::addr_of!(recoil_ol_notice)].map(|v|(v as usize-start) as u32);
            for (symbol,value) in [
                (core::ptr::addr_of!(recoil_ol_panel_bind),binders[0]),
                (core::ptr::addr_of!(recoil_ol_title_bind),binders[1]),
                (core::ptr::addr_of!(recoil_ol_body_bind),binders[1]),
                (core::ptr::addr_of!(recoil_ol_primitive_bind),binders[2]),
                (core::ptr::addr_of!(recoil_ol_notice_bind),binders[1]),
                (core::ptr::addr_of!(recoil_ol_panel_0),round(0)),
                (core::ptr::addr_of!(recoil_ol_panel_1),round(0)),
                (core::ptr::addr_of!(recoil_ol_panel_2),round(386)),
                (core::ptr::addr_of!(recoil_ol_panel_3),round(55)),
                (core::ptr::addr_of!(recoil_ol_title_0),round(3)),
                (core::ptr::addr_of!(recoil_ol_title_1),round(2)),
                (core::ptr::addr_of!(recoil_ol_body_0),round(3)),
                (core::ptr::addr_of!(recoil_ol_body_1),round(17)),
                (core::ptr::addr_of!(recoil_ol_primitive_0),round(5)),
                (core::ptr::addr_of!(recoil_ol_primitive_1),round(6)),
                (core::ptr::addr_of!(recoil_ol_primitive_2),round(11)-1),
                (core::ptr::addr_of!(recoil_ol_primitive_3),round(49)-1),
                (core::ptr::addr_of!(recoil_ol_notice_0),round(3)),
                (core::ptr::addr_of!(recoil_ol_notice_1),480-round(130)),
                (core::ptr::addr_of!(recoil_ol_sensor_width),round(134)),
                (core::ptr::addr_of!(recoil_ol_total_width),round(134)+round(386)),
                (core::ptr::addr_of!(recoil_ol_target_width),width)]{
                let off=(symbol as usize).checked_sub(start).ok_or("objective layout operand")?;
                code.get_mut(off..off+4).ok_or("objective layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,entries))
        }
        pub(crate) fn install_objective_layout(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites=[(0x0041054bu32,[0xe8,0xc0,0x35,0,0]),(0x004105a1,[0xe8,0x2a,0x35,0,0]),
                (0x004105d1,[0xe8,0xfa,0x34,0,0]),(0x0041063b,[0xe8,0xd0,0x35,0,0]),(0x00410698,[0xe8,0x33,0x34,0,0])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("objective layout image missing")?;
                let off=(site-base) as usize;
                if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err("objective layout signature mismatch".into());
                }
            }
            let (code,entries)=Self::objective_layout_code(scale,width,[0x00413b10,0x00413ad0,0x00413c10])?;
            let thunk=self.map_thunks(&code)?;
            let page=0x00410000usize as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("objective layout code protection failed".into());}
            for ((site,_),entry) in sites.into_iter().zip(entries){
                let mut patch=[0xe8,0,0,0,0];patch[1..].copy_from_slice(&thunk.wrapping_add(entry).wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn objective_motion_code(scale:u32,original:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_objective_motion_start:u8;static recoil_objective_motion_end:u8;
                static recoil_objective_motion_original:u8;static recoil_objective_motion_width:u8;
                static recoil_objective_motion_height:u8;static recoil_objective_motion_left_delta:u8;
                static recoil_objective_motion_right_delta:u8;
            }
            if !(101..=300).contains(&scale)||original==0{return Err("objective motion parameters".into());}
            let start=core::ptr::addr_of!(recoil_objective_motion_start) as usize;
            let len=(core::ptr::addr_of!(recoil_objective_motion_end) as usize).checked_sub(start).ok_or("objective motion bounds")?;
            if len==0||len>4096{return Err("objective motion length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let r=|n:u32|(n*scale+50)/100;
            for (symbol,value) in [(core::ptr::addr_of!(recoil_objective_motion_original),original),
                (core::ptr::addr_of!(recoil_objective_motion_width),r(11)-r(5)),
                (core::ptr::addr_of!(recoil_objective_motion_height),r(49)-r(6)),
                (core::ptr::addr_of!(recoil_objective_motion_left_delta),r(5)-5),
                (core::ptr::addr_of!(recoil_objective_motion_right_delta),r(12)-12)]{
                let off=(symbol as usize).checked_sub(start).ok_or("objective motion operand")?;
                code.get_mut(off..off+4).ok_or("objective motion operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_objective_motion_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let site=0x004118b0u32;
            let expected=[0x51,0xa1,0x7c,0x65,0x4e,0];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("objective motion image missing")?;
            let off=(site-base) as usize;
            if off+6>*len||off%4096>4090||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,6)}!=expected.as_slice(){
                return Err("objective motion signature mismatch".into());
            }
            // The original prefix contains no relative instruction.
            let original=self.map_thunks(&[0x51,0xa1,0x7c,0x65,0x4e,0,0x68,0xb6,0x18,0x41,0,0xc3])?;
            let thunk=self.map_thunks(&Self::objective_motion_code(scale,original)?)?;
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("objective motion protection failed".into());}
            let mut patch=[0xe9,0,0,0,0,0x90];patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,6);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn shield_parent_code(scale:u32,resize:u32,overrides:Option<[u32;2]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_shield_parent_start:u8; static recoil_shield_parent_end:u8;
                static recoil_shield_parent_scale:u8; static recoil_shield_parent_resize:u8;
                static recoil_shield_parent_bind:u8; static recoil_shield_parent_font:u8;
            }
            if !(101..=300).contains(&scale) || resize==0{return Err("shield parent parameters".into());}
            let start=core::ptr::addr_of!(recoil_shield_parent_start) as usize;
            let end=core::ptr::addr_of!(recoil_shield_parent_end) as usize;
            let len=end.checked_sub(start).ok_or("shield parent bounds")?;
            if len==0 || len>4096{return Err("shield parent length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let [bind,font]=overrides.unwrap_or([0x00413d30,0x004babb0]);
            if bind==0 || font==0{return Err("shield parent targets".into());}
            for (symbol,value) in [(core::ptr::addr_of!(recoil_shield_parent_scale),scale),
                                  (core::ptr::addr_of!(recoil_shield_parent_resize),resize),
                                  (core::ptr::addr_of!(recoil_shield_parent_bind),bind),
                                  (core::ptr::addr_of!(recoil_shield_parent_font),font)]{
                let off=(symbol as usize).checked_sub(start).ok_or("shield parent operand bounds")?;
                code.get_mut(off..off.checked_add(4).ok_or("shield parent operand overflow")?)
                    .ok_or("shield parent operand outside thunk")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }

        fn shield_child_code(gauge:bool,target:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_shield_child_start:u8; static recoil_shield_child_end:u8;
                static recoil_shield_child_gauge:u8; static recoil_shield_child_target:u8;
            }
            if target==0{return Err("shield child target".into());}
            let start=core::ptr::addr_of!(recoil_shield_child_start) as usize;
            let end=core::ptr::addr_of!(recoil_shield_child_end) as usize;
            let len=end.checked_sub(start).ok_or("shield child bounds")?;
            if len==0 || len>4096{return Err("shield child length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_shield_child_gauge),u32::from(gauge)),
                                  (core::ptr::addr_of!(recoil_shield_child_target),target)]{
                let off=(symbol as usize).checked_sub(start).ok_or("shield child operand bounds")?;
                code.get_mut(off..off.checked_add(4).ok_or("shield child operand overflow")?)
                    .ok_or("shield child operand outside thunk")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }

        pub(crate) fn install_shield_ui_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            if !(101..=300).contains(&scale){return Err("shield UI scale out of range".into());}
            let site=0x0040eb00u32;
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("shield initializer missing")?;
            let off=(site-base) as usize;
            // The entire initializer establishes the exact call ABI and
            // lifetime of the caller's last local dword.
            let size=0x18b;
            if off+size>*len || off%4096+size>4096 || pages[off/4096]!=5{
                return Err("shield initializer bounds".into());
            }
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,size)};
            let hash=bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
            if hash!=0xdbfa851d44b2196c{return Err("shield initializer fingerprint mismatch".into());}
            // Adapt the existing packed-image resize thunk to an already
            // loaded, exclusively owned image (identity loader, ECX -> EAX).
            let identity=self.map_thunks(&[0x89,0xc8,0xc3])?;
            let resize=self.map_thunks(&Self::font_atlas_code(scale,true,Some([identity,0x004cc5dc,0x004cc5b4]))?)?;
            let parent=self.map_thunks(&Self::shield_parent_code(scale,resize,None)?)?;
            let text=self.map_thunks(&Self::shield_child_code(false,0x00413990)?)?;
            let gauge=self.map_thunks(&Self::shield_child_code(true,0x00413c10)?)?;
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("shield code protection failed".into());}
            for (call,target) in [(0x0040eb2du32,parent),(0x0040eb72u32,text),(0x0040ec20u32,gauge)]{
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&target.wrapping_sub(call+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),call as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn timer_layout_code(scale:u32,anchor:u32,parser:Option<u32>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_timer_layout_start:u8; static recoil_timer_layout_end:u8;
                static recoil_timer_parser:u8; static recoil_timer_scale_x:u8; static recoil_timer_scale_y:u8;
                static recoil_timer_anchor_sub:u8; static recoil_timer_anchor_add:u8;
            }
            if !(101..=300).contains(&scale) || !matches!(anchor,320|640){return Err("stats UI scale or anchor out of range".into());}
            let start=core::ptr::addr_of!(recoil_timer_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_timer_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("timer thunk bounds")?;
            if len==0 || len>4096{return Err("timer thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut patch=|symbol:*const u8,value:u32| ->Result<(),String>{
                let off=(symbol as usize).checked_sub(start).ok_or("timer operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("timer operand overflow")?)
                    .ok_or("timer operand bounds")?.copy_from_slice(&value.to_le_bytes());
                Ok(())
            };
            patch(core::ptr::addr_of!(recoil_timer_scale_x),scale)?;
            patch(core::ptr::addr_of!(recoil_timer_scale_y),scale)?;
            patch(core::ptr::addr_of!(recoil_timer_anchor_sub),anchor)?;
            patch(core::ptr::addr_of!(recoil_timer_anchor_add),anchor)?;
            if let Some(parser)=parser{patch(core::ptr::addr_of!(recoil_timer_parser),parser)?;}
            Ok(code)
        }
        fn timer_bounds_code(scale:u32,continuation_slot:u32)->Result<Vec<u8>,String>{
            if !(101..=300).contains(&scale){return Err("timer UI scale out of range".into());}
            let w=(60*scale+50)/100;let h=(15*scale+50)/100;
            // Preserve EAX and flags; update only measured right/bottom using
            // the existing left/top. Tail call keeps the original argument.
            let mut code=vec![0x9c,0x50,0x8b,0x41,0x20,0x05];
            code.extend(w.to_le_bytes());
            code.extend([0x89,0x41,0x28,0x8b,0x41,0x24,0x05]);
            code.extend(h.to_le_bytes());
            code.extend([0x89,0x41,0x2c,0x58,0x9d,0xff,0x25]);
            code.extend(continuation_slot.to_le_bytes());
            Ok(code)
        }
        // The STATS initializer reuses its previous RECT, writing only
        // left/top for the timer before virtual slot 0x18 copies all four
        // fields (retail 0x4bcd40). Complete the rectangle before that call,
        // preserving the original thiscall stack layout and virtual target.
        fn timer_rect_code(scale:u32)->Result<Vec<u8>,String>{
            if !(101..=300).contains(&scale){return Err("timer UI scale out of range".into());}
            let w=(60*scale+50)/100;let h=(15*scale+50)/100;
            // EAX = caller RECT, EDX = original vtable; save EDX while
            // constructing the right/bottom from the already anchored origin.
            let mut code=vec![0x8b,0x44,0x24,0x04,0x52,0x8b,0x10,0x81,0xc2];
            code.extend(w.to_le_bytes());
            code.extend([0x89,0x50,0x08,0x8b,0x50,0x04,0x81,0xc2]);
            code.extend(h.to_le_bytes());
            code.extend([0x89,0x50,0x0c,0x5a,0x58,0x6a,0x00,0x50,0xff,0x62,0x18]);
            Ok(code)
        }
        pub(crate) fn install_timer_ui_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites:[(u32,&[u8]);3]=[(0x0041097c,&[0xe8,0x4f,0x31,0,0]),
                (0x0040f020,&[0xff,0x15,0x38,0xe8,0x4c,0]),
                (0x004109bf,&[0x6a,0x00,0xff,0x52,0x18])];
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("timer image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len || off%4096+expected.len()>4096 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err(format!("timer UI signature mismatch at {site:#x}"));
                }
            }
            let thunks=[self.map_thunks(&Self::timer_layout_code(scale,640,None)?)?,
                self.map_thunks(&Self::timer_bounds_code(scale,0x004ce838)?)?,
                self.map_thunks(&Self::timer_rect_code(scale)?)?];
            let pages=[0x00410000u32,0x0040f000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i]{
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("timer UI code protection failed".into());
                }
            }
            for ((site,expected),thunk) in sites.into_iter().zip(thunks){
                let mut patch=vec![0x90;expected.len()];
                patch[0]=0xe8;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            for page in pages{
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

    }
