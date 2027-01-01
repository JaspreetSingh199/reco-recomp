 // Resize tightly packed HUD rows without changing their height or pixel format.
 // The caller retains ownership of both the source and the returned host buffer.
 #[allow(dead_code)]
 fn resize_hud_rows(src: &[u8], width: usize, height: usize, target: usize, bpp: usize) -> Result<Vec<u8>, String> {
     if width == 0 || height == 0 || target == 0 || !matches!(bpp, 1 | 2 | 4)
         || width > 4096 || target > 4096 || height > 4096 {
         return Err("invalid HUD image dimensions or format".into());
     }
     let input_len = width * height * bpp;
     if src.len() != input_len { return Err("invalid HUD source length".into()); }
     let mut out = vec![0; target * height * bpp];
     for y in 0..height {
         for x in 0..target {
             let edge=if target>=width {width/4}else{0};
             let sx=if x<edge{x}else if x>=target-edge{width-(target-x)}else{edge+(x-edge)*(width-2*edge)/(target-2*edge)};
             let from = (y * width + sx) * bpp;
             let to = (y * target + x) * bpp;
             out[to..to+bpp].copy_from_slice(&src[from..from+bpp]);
         }
     }
     Ok(out)
 }

 #[test]
 fn hud_resize_preserves_indexed_rows_and_direct_color_words() {
     assert_eq!(resize_hud_rows(&[0, 7, 9, 2], 2, 2, 4, 1).unwrap(),
         vec![0, 0, 7, 7, 9, 9, 2, 2]);
     assert_eq!(resize_hud_rows(&[0x34, 0x12, 0, 0], 2, 1, 4, 2).unwrap(),
         vec![0x34, 0x12, 0x34, 0x12, 0, 0, 0, 0]);
     assert_eq!(resize_hud_rows(&[1, 2, 3], 3, 1, 3, 1).unwrap(), vec![1, 2, 3]);
     assert_eq!(resize_hud_rows(&[0,1,2,3,4,5,6,7],8,1,12,1).unwrap(),vec![0,1,2,2,3,3,4,4,5,5,6,7]);
     assert!(resize_hud_rows(&[1], 2, 1, 4, 1).is_err());
     assert!(resize_hud_rows(&[], 0, 1, 4, 1).is_err());
 }


 // Retail image layout: dimension setter 0x46ec90, byte count 0x46ec40,
 // destructor 0x46ecf0. Only accept owned, tightly packed, unattached pixels.
 #[allow(dead_code)]
 fn hud_image_metadata(header: &[u8; 56], target: u16, new_pixels: u32) -> Result<([u8; 56], usize, usize, usize), String> {
     let word = |i: usize| u16::from_le_bytes([header[i], header[i+1]]);
     let dword = |i: usize| u32::from_le_bytes(header[i..i+4].try_into().unwrap());
     let width = usize::from(word(4));
     let height = usize::from(word(6));
     let flags = header[9];
     let bpp = if word(14) != 0 { 1 } else { 1 + usize::from(flags & 1) };
     if width == 0 || height == 0 || width > 4096 || height > 4096
         || target == 0 || target > 4096 || new_pixels == 0
         || dword(16) == 0 || flags & 0x20 == 0 || flags & 2 != 0
         || dword(20) != 0 || dword(48) != 0
         || dword(0) as usize != width * height || dword(52) as usize != width {
         return Err("unsupported HUD image layout".into());
     }
     let mut next = *header;
     next[0..4].copy_from_slice(&(u32::from(target) * height as u32).to_le_bytes());
     next[4..6].copy_from_slice(&target.to_le_bytes());
     next[16..20].copy_from_slice(&new_pixels.to_le_bytes());
     next[52..56].copy_from_slice(&u32::from(target).to_le_bytes());
     Ok((next, width, height, bpp))
 }

 #[test]
 fn hud_metadata_preserves_palette_and_rejects_auxiliary_buffers() {
     let mut h = [0u8; 56];
     h[0..4].copy_from_slice(&6u32.to_le_bytes());
     h[4..6].copy_from_slice(&3u16.to_le_bytes());
     h[6..8].copy_from_slice(&2u16.to_le_bytes());
     h[9] = 0xa1;
     h[14..16].copy_from_slice(&256u16.to_le_bytes());
     h[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
     h[24..28].copy_from_slice(&0x2000u32.to_le_bytes());
     h[52..56].copy_from_slice(&3u32.to_le_bytes());
     let (next,w,height,bpp) = hud_image_metadata(&h, 9, 0x3000).unwrap();
     assert_eq!((w,height,bpp),(3,2,1));
     assert_eq!(&next[0..4], &18u32.to_le_bytes());
     assert_eq!(&next[4..6], &9u16.to_le_bytes());
     assert_eq!(&next[16..20], &0x3000u32.to_le_bytes());
     assert_eq!(&next[52..56], &9u32.to_le_bytes());
     assert_eq!(&next[20..52], &h[20..52]);
     assert_eq!(&next[6..16], &h[6..16]);
     h[14..16].fill(0);
     assert_eq!(hud_image_metadata(&h,9,0x3000).unwrap().3,2);
     h[20] = 1;
     assert!(hud_image_metadata(&h,9,0x3000).is_err());
 }


 // The adapter must use the same guest allocator as the retail image destructor.
 // Header publication must be atomic on failure; no guest pointer may refer to host Vec storage.
 #[allow(dead_code)]
 trait HudGuestImageIo {
     fn read_pixels(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String>;
     fn allocate_pixels(&mut self, len: usize) -> Result<u32, String>;
     fn write_pixels(&mut self, address: u32, pixels: &[u8]) -> Result<(), String>;
     fn publish_header(&mut self, address: u32, header: &[u8; 56]) -> Result<(), String>;
     fn free_pixels(&mut self, address: u32);
 }

 #[allow(dead_code)]
 fn replace_hud_image(io: &mut impl HudGuestImageIo, image: u32, header: &[u8; 56], target: u16) -> Result<bool, String> {
     let old = u32::from_le_bytes(header[16..20].try_into().unwrap());
     let (_, width, height, bpp) = hud_image_metadata(header, target, old)?;
     if width == usize::from(target) { return Ok(false); }
     let pixels = io.read_pixels(old, width * height * bpp)?;
     let resized = resize_hud_rows(&pixels, width, height, usize::from(target), bpp)?;
     let new = io.allocate_pixels(resized.len())?;
     if new == 0 || new == old { return Err("invalid replacement allocation".into()); }
     let result = (|| {
         let (next, _, _, _) = hud_image_metadata(header, target, new)?;
         io.write_pixels(new, &resized)?;
         io.publish_header(image, &next)
     })();
     if let Err(error) = result {
         io.free_pixels(new);
         return Err(error);
     }
     io.free_pixels(old);
     Ok(true)
 }

 #[test]
 fn hud_replacement_publishes_before_free_and_rolls_back_failed_write() {
     #[derive(Default)]
     struct Mock { events: Vec<&'static str>, freed: Vec<u32>, fail: bool }
     impl HudGuestImageIo for Mock {
         fn read_pixels(&mut self, _: u32, len: usize) -> Result<Vec<u8>, String> { Ok(vec![7; len]) }
         fn allocate_pixels(&mut self, len: usize) -> Result<u32, String> { assert_eq!(len, 8); self.events.push("alloc"); Ok(0x3000) }
         fn write_pixels(&mut self, _: u32, p: &[u8]) -> Result<(), String> {
             assert_eq!(p, &[7;8]); self.events.push("write");
             if self.fail { Err("write failure".into()) } else { Ok(()) }
         }
         fn publish_header(&mut self, _: u32, h: &[u8;56]) -> Result<(), String> {
             assert_eq!(&h[16..20], &0x3000u32.to_le_bytes()); self.events.push("publish"); Ok(())
         }
         fn free_pixels(&mut self, a: u32) { self.events.push("free"); self.freed.push(a); }
     }
     let mut h = [0u8;56];
     h[0..4].copy_from_slice(&4u32.to_le_bytes());
     h[4..6].copy_from_slice(&2u16.to_le_bytes());
     h[6..8].copy_from_slice(&2u16.to_le_bytes());
     h[9]=0x20;
     h[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
     h[52..56].copy_from_slice(&2u32.to_le_bytes());
     let mut ok=Mock::default();
     assert!(replace_hud_image(&mut ok,0x2000,&h,4).unwrap());
     assert_eq!(ok.events,vec!["alloc","write","publish","free"]);
     assert_eq!(ok.freed,vec![0x1000]);
     let mut bad=Mock{fail:true,..Mock::default()};
     assert!(replace_hud_image(&mut bad,0x2000,&h,4).is_err());
     assert_eq!(bad.events,vec!["alloc","write","free"]);
     assert_eq!(bad.freed,vec![0x3000]);
 }


 // Allocation callbacks are deliberately separate from GuestIo::allocate:
 // the retail CRT must own the replacement buffer and its heap bookkeeping.
 #[allow(dead_code)]
 struct HudImageAdapter<'a, M, A, F> {
     memory: &'a mut M,
     allocate: A,
     release: F,
 }
 impl<M, A, F> HudGuestImageIo for HudImageAdapter<'_, M, A, F>
 where
     M: GuestIo,
     A: FnMut(&mut M, u32) -> Result<u32, String>,
     F: FnMut(&mut M, u32) -> Result<(), String>,
 {
     fn read_pixels(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String> {
         self.memory.read_bytes(address, len)
     }
     fn allocate_pixels(&mut self, len: usize) -> Result<u32, String> {
         let len = u32::try_from(len).map_err(|_| "HUD allocation size overflow")?;
         (self.allocate)(self.memory, len)
     }
     fn write_pixels(&mut self, address: u32, pixels: &[u8]) -> Result<(), String> {
         self.memory.write_bytes(address, pixels)
     }
     fn publish_header(&mut self, address: u32, header: &[u8; 56]) -> Result<(), String> {
         // LiveMemory::write_bytes validates the entire destination before copying.
         self.memory.write_bytes(address, header)
     }
     fn free_pixels(&mut self, address: u32) {
         if let Err(error) = (self.release)(self.memory, address) {
             eprintln!("HUD_IMAGE release failed address={address:#x}: {error}");
         }
     }
 }

 #[test]
 fn hud_adapter_uses_explicit_allocator_and_checked_header_publication() {
     let mut memory = NativeMemory::default();
     memory.insert(0x1000, vec![1,2,3,4], true).unwrap();
     memory.insert(0x2000, vec![0;56], true).unwrap();
     memory.insert(0x3000, vec![0;8], true).unwrap();
     let mut freed = Vec::new();
     let mut h = [0u8;56];
     h[0..4].copy_from_slice(&4u32.to_le_bytes());
     h[4..6].copy_from_slice(&2u16.to_le_bytes());
     h[6..8].copy_from_slice(&2u16.to_le_bytes());
     h[9]=0x20;
     h[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
     h[52..56].copy_from_slice(&2u32.to_le_bytes());
     memory.write_bytes(0x2000,&h).unwrap();
     {
         let mut adapter = HudImageAdapter {
             memory: &mut memory,
             allocate: |_: &mut NativeMemory, len| { assert_eq!(len,8); Ok(0x3000) },
             release: |_: &mut NativeMemory, address| { freed.push(address); Ok(()) },
         };
         assert!(replace_hud_image(&mut adapter,0x2000,&h,4).unwrap());
     }
     assert_eq!(freed,vec![0x1000]);
     assert_eq!(memory.read_bytes(0x3000,8).unwrap(),vec![1,1,2,2,3,3,4,4]);
     assert_eq!(memory.read_u32(0x2010).unwrap(),0x3000);
 }


 #[allow(dead_code)]
 fn hud_background_target(name: &[u8], render_width: u32, render_height: u32) -> Option<u16> {
     if render_width <= 1024 || render_width > 4096 || render_height < 480 || render_height > 4096 {
         return None;
     }
     let name = name.strip_suffix(&[0]).unwrap_or(name);
     if name.eq_ignore_ascii_case(b"topstrip") || name.eq_ignore_ascii_case(b"iconback") {
         Some(render_width as u16)
     } else {
         None
     }
 }

 #[test]
 fn hud_background_selection_is_exact_and_preserves_original_mode() {
     assert_eq!(hud_background_target(b"topstrip",1920,1080),Some(1920));
     assert_eq!(hud_background_target(b"ICONBACK\0",2560,1440),Some(2560));
     assert_eq!(hud_background_target(b"topstrip",640,480),None);
     assert_eq!(hud_background_target(b"topstrip",800,600),None);
     assert_eq!(hud_background_target(b"iconback",1024,768),None);
     assert_eq!(hud_background_target(b"topstrip_extra",1920,1080),None);
     assert_eq!(hud_background_target(b"mission1",1920,1080),None);
     assert_eq!(hud_background_target(b"iconback",65536,1080),None);
 }
