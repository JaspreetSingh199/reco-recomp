    impl LiveMemory {
        fn font_atlas_code(scale:u32,allow_indexed:bool,overrides:Option<[u32;3]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_font_atlas_start:u8;
                static recoil_font_atlas_end:u8;
                static recoil_font_atlas_scale:u8;
                static recoil_font_atlas_indexed:u8;
                static recoil_font_atlas_loader:u8;
                static recoil_font_atlas_malloc:u8;
                static recoil_font_atlas_free:u8;
            }
            if !(100..=300).contains(&scale){return Err("font atlas scale out of range".into());}
            let start=core::ptr::addr_of!(recoil_font_atlas_start) as usize;
            let end=core::ptr::addr_of!(recoil_font_atlas_end) as usize;
            let len=end.checked_sub(start).ok_or("font atlas thunk bounds")?;
            if len==0 || len>4096{return Err("font atlas thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut patch=|symbol:*const u8,value:u32|->Result<(),String>{
                let off=(symbol as usize).checked_sub(start).ok_or("font atlas operand bounds")?;
                code.get_mut(off..off.checked_add(4).ok_or("font atlas operand overflow")?)
                    .ok_or("font atlas operand outside thunk")?.copy_from_slice(&value.to_le_bytes());
                Ok(())
            };
            patch(core::ptr::addr_of!(recoil_font_atlas_scale),scale)?;
            patch(core::ptr::addr_of!(recoil_font_atlas_indexed),u32::from(allow_indexed))?;
            if let Some([loader,malloc,release])=overrides {
                patch(core::ptr::addr_of!(recoil_font_atlas_loader),loader)?;
                patch(core::ptr::addr_of!(recoil_font_atlas_malloc),malloc)?;
                patch(core::ptr::addr_of!(recoil_font_atlas_free),release)?;
            }
            Ok(code)
        }

        // At the verified font loader site EBP is the private font record;
        // its +4 space advance is not read until the subsequent parser call.
        // Use that field to pass the resize result, avoiding shared scratch
        // state and leaving the old loader/reticle ABI unchanged elsewhere.
        fn font_record_load_code(loader:u32)->Vec<u8>{
            let mut code=vec![0xb8]; // mov eax, loader
            code.extend_from_slice(&loader.to_le_bytes());
            code.extend_from_slice(&[0xff,0xd0,0x89,0x55,0x04,0xc3]); // call eax; mov [ebp+4],edx; ret
            code
        }

        fn font_record_parse_code(parser:u32)->Vec<u8>{
            let mut code=vec![0x51,0xff,0x71,0x04,0xb8]; // push ecx; push [ecx+4]; mov eax,parser
            code.extend_from_slice(&parser.to_le_bytes());
            // Call the original parser. Restore only a successful scaled
            // advance and only if all 95 entries (space + 94 glyphs) parsed.
            code.extend_from_slice(&[0xff,0xd0,0x5a,0x59,0x83,0xf8,0x5f,0x75,0x07,
                0x85,0xd2,0x78,0x03,0x89,0x51,0x04,0xc3]);
            code
        }

        // Bitmap fonts, reticle states and the five TARGET markers use the
        // same owned image loader. The retail marker placement reads the
        // selected image's dimensions after binding, including edge clamps.
        pub(crate) fn install_font_atlas_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites=[
                (0x0046f0abu32,[0xe8,0x50,0xe8,0xff,0xff]),
                (0x0046f0c7u32,[0xe8,0x64,0x00,0x00,0x00]),
                (0x004107eeu32,[0xe8,0x0d,0xd1,0x05,0x00]),
                (0x004107feu32,[0xe8,0xfd,0xd0,0x05,0x00]),
                (0x0041080eu32,[0xe8,0xed,0xd0,0x05,0x00]),
                (0x00410b8au32,[0xe8,0x71,0xcd,0x05,0x00]),
                (0x00410b9au32,[0xe8,0x61,0xcd,0x05,0x00]),
                (0x00410baau32,[0xe8,0x51,0xcd,0x05,0x00]),
                (0x00410bbau32,[0xe8,0x41,0xcd,0x05,0x00]),
                (0x00410bcau32,[0xe8,0x31,0xcd,0x05,0x00]),
            ];
            // Preflight every call before touching any executable byte.
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("UI image missing")?;
                let off=(site-base) as usize;
                if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err(format!("UI image loader call signature mismatch at {site:#x}"));
                }
            }
            let atlas=self.map_thunks(&Self::font_atlas_code(scale,false,None)?)?;
            let font=self.map_thunks(&Self::font_record_load_code(atlas))?;
            let parser=self.map_thunks(&Self::font_record_parse_code(0x0046f130))?;
            let reticle=self.map_thunks(&Self::font_atlas_code(scale,true,None)?)?;
            let pages=[0x0046f000u32,0x00410000u32];
            for (i,page) in pages.into_iter().enumerate() {
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i] {
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("UI image loader protection failed".into());
                }
            }
            for (index,(site,_)) in sites.into_iter().enumerate() {
                let thunk=match index {0=>font,1=>parser,_=>reticle};
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            for page in pages {
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        fn ui_group_code(scale:u32,count:u32,anchor:u32,layouts:[u32;2],allocators:Option<[u32;2]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_ui_group_start:u8; static recoil_ui_group_end:u8;
                static recoil_ui_group_count:u8; static recoil_ui_group_scale:u8;
                static recoil_ui_group_anchor:u8; static recoil_ui_group_layout_original:u8;
                static recoil_ui_group_layout_scaled:u8;
                static recoil_ui_group_malloc:u8; static recoil_ui_group_free:u8;
            }
            if !(101..=300).contains(&scale) ||
                !(matches!((count,anchor),(3,0xd8)|(7,0x388)) && !layouts.contains(&0) ||
                  matches!((count,anchor),(3,0)|(4,0)|(21,0)) && layouts==[0,0]) {
                return Err("unsupported UI group configuration".into());
            }
            let start=core::ptr::addr_of!(recoil_ui_group_start) as usize;
            let end=core::ptr::addr_of!(recoil_ui_group_end) as usize;
            let len=end.checked_sub(start).ok_or("UI group bounds")?;
            if len==0 || len>4096{return Err("UI group size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut patch=|symbol:*const u8,value:u32| ->Result<(),String>{
                let off=(symbol as usize).checked_sub(start).ok_or("UI group operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("UI group operand overflow")?)
                    .ok_or("UI group operand bounds")?.copy_from_slice(&value.to_le_bytes());
                Ok(())
            };
            patch(core::ptr::addr_of!(recoil_ui_group_count),count)?;
            patch(core::ptr::addr_of!(recoil_ui_group_scale),scale)?;
            patch(core::ptr::addr_of!(recoil_ui_group_anchor),anchor)?;
            patch(core::ptr::addr_of!(recoil_ui_group_layout_original),layouts[0])?;
            patch(core::ptr::addr_of!(recoil_ui_group_layout_scaled),layouts[1])?;
            if let Some([malloc,free])=allocators {
                patch(core::ptr::addr_of!(recoil_ui_group_malloc),malloc)?;
                patch(core::ptr::addr_of!(recoil_ui_group_free),free)?;
            }
            Ok(code)
        }

        // This straight-line retail layout uses absolute data addresses and
        // indirect virtual calls only. Copy it from the user's verified
        // mapped image at startup, never from bundled executable bytes.
        // The original remains intact for an unsupported or failed group.
        fn weapon_layout_insets(scale:u32,code:&mut [u8])->Result<(),String>{
            if !(101..=300).contains(&scale) || code.len()!=0x10c{return Err("weapon layout bounds".into());}
            let sites:[(usize,&[u8],i32);5]=[
                (0x86,&[0x83,0xc7,0x03],3),
                (0x8d,&[0x8d,0x42,0xfe],-2),
                (0x90,&[0x8d,0x51,0x0c],12),
                (0xed,&[0x8d,0x44,0x05,0xff],-1),
                (0xfc,&[0x8d,0x44,0x03,0xff],-1),
            ];
            for (off,expected,_) in sites{
                if code.get(off..off+expected.len())!=Some(expected){return Err("weapon layout inset signature mismatch".into());}
            }
            for (off,expected,pixels) in sites{
                let mag=(pixels.unsigned_abs()*scale+50)/100;
                let value=if pixels<0{-(mag as i32)}else{mag as i32};
                code[off+expected.len()-1]=value as i8 as u8;
            }
            Ok(())
        }
        fn map_scaled_weapon_layout(&mut self,scale:u32)->Result<u32,String>{
            let site=0x00414070u32;
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("weapon layout image missing")?;
            let off=(site-base) as usize;
            if off+0x10c>*len || off%4096+0x10c>4096 || pages[off/4096]!=5{
                return Err("weapon layout image bounds".into());
            }
            let mut code=unsafe{std::slice::from_raw_parts(site as *const u8,0x10c)}.to_vec();
            // Full routine fingerprint in addition to the bootstrap's
            // SHA-256 gate: reject any unverified relocation/control flow.
            let hash=code.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
            if hash!=0xd8e26c5a7b13b755{return Err("weapon layout fingerprint mismatch".into());}
            Self::weapon_layout_insets(scale,&mut code)?;
            self.map_thunks(&code)
        }
        pub(crate) fn install_ui_group_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            // Initializers have already loaded all owned states and offsets.
            // The original layout routines consume those dimensions and
            // position the objects before any rendering or hit testing.
            let sites=[(0x0040f0c4u32,[0xe8,0x67,0,0,0],3,0xd8,0x0040f130),
                       (0x00413f4du32,[0xe8,0x1e,0x01,0,0],7,0x388,0x00414070)];
            for (site,expected,_,_,_) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("UI group image missing")?;
                let off=(site-base) as usize;
                if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err(format!("UI group call signature mismatch at {site:#x}"));
                }
            }
            let scaled_weapon=self.map_scaled_weapon_layout(scale)?;
            let mut thunks=Vec::with_capacity(sites.len());
            for (_,_,count,anchor,layout) in sites {
                let scaled=if count==7{scaled_weapon}else{layout};
                thunks.push(self.map_thunks(&Self::ui_group_code(scale,count,anchor,[layout,scaled],None)?)?);
            }
            let pages=[0x0040f000u32,0x00413000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i]{
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("UI group code protection failed".into());
                }
            }
            for ((site,_,_,_,_),thunk) in sites.into_iter().zip(thunks) {
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            for page in pages{
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        fn nanite_code(scale:u32,resize:u32,overrides:Option<[u32;2]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_nanite_start:u8;static recoil_nanite_end:u8;
                static recoil_nanite_init:u8;static recoil_nanite_delta:u8;
                static recoil_nanite_scale:u8;static recoil_nanite_resize:u8;
            }
            if !(101..=300).contains(&scale)||resize==0{return Err("nanite parameters".into());}
            let start=core::ptr::addr_of!(recoil_nanite_start) as usize;
            let end=core::ptr::addr_of!(recoil_nanite_end) as usize;
            let len=end.checked_sub(start).ok_or("nanite thunk bounds")?;
            if len==0||len>4096{return Err("nanite thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let [init,delta]=overrides.unwrap_or([0x0040f2e0,0x004e61f0]);
            if init==0||delta==0{return Err("nanite targets".into());}
            for (symbol,value) in [(core::ptr::addr_of!(recoil_nanite_init),init),
                (core::ptr::addr_of!(recoil_nanite_delta),delta),
                (core::ptr::addr_of!(recoil_nanite_scale),scale),
                (core::ptr::addr_of!(recoil_nanite_resize),resize)] {
                let offset=(symbol as usize).checked_sub(start).ok_or("nanite operand")?;
                code.get_mut(offset..offset.checked_add(4).ok_or("nanite operand overflow")?)
                    .ok_or("nanite operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_nanite_ui_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let site=0x00410331u32;
            let expected=[0xe8,0xaa,0xef,0xff,0xff];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("nanite image missing")?;
            let off=(site-base) as usize;
            if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                return Err("nanite call signature mismatch".into());
            }
            let identity=self.map_thunks(&[0x89,0xc8,0xc3])?;
            let resize=self.map_thunks(&Self::font_atlas_code(scale,true,Some([identity,0x004cc5dc,0x004cc5b4]))?)?;
            let thunk=self.map_thunks(&Self::nanite_code(scale,resize,None)?)?;
            let mut patch=[0xe8,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("nanite code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

    }
