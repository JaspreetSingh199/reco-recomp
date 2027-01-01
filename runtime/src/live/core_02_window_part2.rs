impl Window {
    fn frontend_effect(&mut self,crt:&mut CrtState,hwnd:u32,menu:u32,effect:Effect) {
        match effect {
            Effect::None=>{}
            Effect::Command{hwnd:target,id}=>{
                let valid=target==hwnd && frontend_binding(crt,hwnd,menu).is_some_and(|b|
                    match id {frontend::START=>b.start,frontend::EXIT=>b.exit,_=>false});
                if valid {
                    // Same real WM_COMMAND delivery as the existing Win32 menu.
                    // No direct call to a retail method or forced screen/mission.
                    dispatch::push_guest_message(crt,target,0x0111,id,0);
                    eprintln!("FRONTEND command hwnd={target:08x} id={id:04x}");
                } else {
                    eprintln!("FRONTEND command refused: stale or disabled menu");
                }
                self.frontend_drawn=false;
                self.opened.clear();
            }
            Effect::Launch{hwnd:target,request}=>{
                if target==hwnd && frontend_binding(crt,hwnd,menu).is_some_and(|b|b.start) {
                    self.new_game=Some((request,Instant::now()+std::time::Duration::from_secs(20)));
                    dispatch::push_guest_message(crt,target,0x0111,frontend::START,0);
                    eprintln!("FRONTEND launch requested difficulty={} hwnd={target:08x}",request.difficulty.value());
                } else {
                    self.finish_new_game("stale or disabled Start; original menus restored");
                }
                self.frontend_drawn=false;
                self.opened.clear();
            }
            Effect::Load{hwnd:target,request}=>{
                if target==hwnd && frontend_binding(crt,hwnd,menu).is_some_and(|b|b.start) && frontend::save_still_available(request) {
                    self.load_game=Some((request,Instant::now()+Duration::from_secs(20)));
                    dispatch::push_guest_message(crt,target,0x0111,frontend::START,0);
                    eprintln!("FRONTEND load requested");
                } else {self.finish_new_game("save disappeared or Start unavailable; original menu restored");}
                self.frontend_drawn=false;
                self.opened.clear();
            }
            Effect::ApplySettings(settings)=>{
                // Only the launcher-provided host settings path is writable here.
                let saved=std::env::var_os("RECOIL_SETTINGS_PATH")
                    .ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotFound,"launcher settings path unavailable"))
                    .and_then(|path|settings.save(std::path::Path::new(&path)));
                let mut display_ok=false;
                if let Err(error)=&saved {
                    eprintln!("FRONTEND settings save failed: {error}");
                } else {
                    self.refresh=FramePacer::new(settings.fps);
                    self.guest_frames=FramePacer::new(settings.fps);
                    crt.audio.set_host_volume(settings.volume);
                    self.auto_grab=settings.auto_grab;
                    display_ok=unsafe {recoil_window_apply_display(settings.fullscreen.into(),settings.width as c_int,settings.height as c_int)}>=0;
                    if !display_ok { eprintln!("{}",window_error("Saved display settings; could not apply live")); }
                    eprintln!("FRONTEND settings saved; audio enable, font and renderer apply on restart");
                }
                if let Some(frontend)=self.frontend.as_mut() {frontend.settings_result(saved.is_ok(),display_ok);}
                self.frontend_drawn=false;
            }
            Effect::Legacy=>{
                self.frontend_drawn=false;
                self.opened.clear();
                eprintln!("FRONTEND legacy menu selected");
            }
        }
    }

    pub(crate) fn pending_new_game(&self)->Option<frontend::NewGame> {
        self.new_game.map(|(request,_)|request)
    }
    pub(crate) fn pending_load_game(&self)->Option<frontend::LoadGame> { self.load_game.map(|(request,_)|request) }
    pub(crate) fn begin_load_game(&mut self) {
        self.load_game=None;
        self.loading_copy_baseline=None;
        self.loading_until=Some(Instant::now()+Duration::from_secs(90));
        if let Some(frontend)=self.frontend.as_mut(){frontend.begin_loading();}
    }
    pub(crate) fn arm_load_presentation(&mut self,copies:u64) {self.loading_copy_baseline=Some(copies);}
    pub(crate) fn load_frame_ready(&self,copies:u64)->bool {
        self.loading_until.is_some() && self.loading_copy_baseline.is_some_and(|baseline|copies!=baseline)
    }
    pub(crate) fn reveal_load_frame(&mut self) {
        if self.frontend_visible(){
            if let Some(frontend)=self.frontend.as_mut(){frontend.finish_launch();}
            self.frontend_drawn=false;
            self.opened.clear();
            eprintln!("FRONTEND retail frame revealed; green masking remains armed");
        }
    }
    pub(crate) fn take_new_game(&mut self) { self.new_game=None; }
    pub(crate) fn finish_new_game(&mut self,reason:&str) {
        self.new_game=None;
        self.load_game=None;
        self.loading_until=None;
        self.loading_copy_baseline=None;
        if let Some(frontend)=self.frontend.as_mut(){frontend.finish_launch();}
        self.frontend_drawn=false;
        self.opened.clear();
        eprintln!("FRONTEND {reason}");
    }
    pub(crate) fn frontend_visible(&self)->bool {
        self.frontend.as_ref().is_some_and(Frontend::visible)
    }

    fn menu_click(&mut self, crt: &mut CrtState, hwnd: u32, x: i32, y: i32) {
        if x<0 || y<0 || x as u32>=self.width || y as u32>=self.height {
            self.opened.clear();
            return;
        }
        let rows = menu_rows(crt, self.menu, &self.opened, self.width as i32,self.height as i32);
        let Some(row) = rows.iter().rev().find(|row| row.rect.contains(x, y)) else {
            self.opened.clear();
            return;
        };
        if row.item.flags & 0x803 != 0 {
            return;
        }
        if let Some(submenu) = row.item.submenu {
            select_menu_path(&mut self.opened,row.depth,submenu);
        } else {
            let id = row.item.id;
            self.opened.clear();
            dispatch::push_guest_message(crt, hwnd, 0x0111, id, 0);
        }
    }

    // Only coalesce uncapped gameplay refreshes. Periodic fallback covers
    // direct primary writes, palette changes and other non-copy updates.
    pub(crate) fn primary_refresh_needed(&self, primary:u32,copies:u64,now:Instant)->bool {
        if self.refresh.period.is_some() || self.frontend_visible() || self.menu!=0
            || self.loading_until.is_some() || primary==0 {
            return true;
        }
        primary_refresh_needed(self.last_primary_present,primary,copies,now)
    }
    pub(crate) fn note_primary_present(&mut self,primary:u32,copies:u64) {
        self.last_primary_present=Some((primary,copies,Instant::now()));
    }
    pub fn frame_due(&mut self) -> bool {
        if self.frontend_visible() {self.frontend_refresh.due(Instant::now())}
        else {self.refresh.due(Instant::now())}
    }

    // Wait outside the provider borrow so workers and input can progress.
    pub(crate) fn primary_copy_deadline(&mut self) -> Option<Instant> {
        self.guest_frames.reserve(Instant::now())
    }

    pub fn present(
        &mut self,
        crt: &CrtState,
        frame: Option<(u32, u32, Vec<u8>)>,
    ) -> Result<(), String> {
        let mask_green=self.loading_until.is_some() && frame.as_ref()
            .is_some_and(|(_,_,pixels)|frontend::green_loading_frame(pixels));
        if self.frontend_visible() || mask_green {
            let frontend=self.frontend.as_mut().unwrap();
            let pixels=if mask_green && !frontend.visible(){
                frontend.begin_loading();
                let pixels=frontend.render();
                frontend.finish_launch();
                pixels
            }else{frontend.render()};
            self.width=frontend::WIDTH;
            self.height=frontend::HEIGHT;
            if unsafe {recoil_window_present(pixels.as_ptr().cast(),self.width as i32,self.height as i32)}<0 {
                return Err(window_error("Could not present native frontend"));
            }
            self.frontend_drawn=true;
            return Ok(());
        }
        let (width, height, mut pixels) =
            frame.unwrap_or_else(|| (640, 480, vec![0; 640 * 480 * 4]));
        self.width = width;
        self.height = height;
        if self.menu != 0 {
            let scale=dispatch::legacy_menu_scale(crt,width,height);
            let px=|v|dispatch::legacy_menu_px(v,scale);
            let mut fill = |rect: Rect, shade: u8| {
                for y in rect.y.max(0)..(rect.y.saturating_add(rect.h)).min(height as i32) {
                    for x in rect.x.max(0)..(rect.x.saturating_add(rect.w)).min(width as i32) {
                        let at = (y as usize * width as usize + x as usize) * 4;
                        pixels[at..at + 4].copy_from_slice(&[shade, shade, shade, 255]);
                    }
                }
            };
            fill(
                Rect {
                    x: 0,
                    y: 0,
                    w: width as i32,
                    h: px(24),
                },
                212,
            );
            for row in menu_rows(crt, self.menu, &self.opened, width as i32,height as i32) {
                let disabled = row.item.flags & 3 != 0;
                let shade = if !disabled && row.rect.contains(self.pointer.0, self.pointer.1) {
                    245
                } else {
                    212
                };
                fill(row.rect, shade);
                if row.item.flags & 0x800 != 0 {
                    fill(
                        Rect {
                            x: row.rect.x.saturating_add(px(4)),
                            y: row.rect.y.saturating_add(px(3)),
                            w: row.rect.w.saturating_sub(px(8)),
                            h: px(1),
                        },
                        120,
                    );
                    continue;
                }
                let (text,prefixes)=dispatch::legacy_menu_label(&row.item.text);
                let shade=if disabled {120} else {0};
                for (index,byte) in text.into_iter().enumerate() {
                    let cell=row.rect.x.saturating_add(px(8)).saturating_add(px((index as i32).saturating_mul(8)));
                    for (y,bits) in dispatch::gdi_glyph_rows(byte).into_iter().enumerate() {
                        for x in 0..5 {
                            if bits&(1<<(4-x))!=0 {
                                fill(Rect{x:cell.saturating_add(px(x)),y:row.rect.y.saturating_add(px(5+y as i32)),
                                    w:px(x+1)-px(x),h:px(6+y as i32)-px(5+y as i32)},shade);
                            }
                        }
                    }
                    if prefixes.binary_search(&index).is_ok() {
                        fill(Rect{x:cell,y:row.rect.y.saturating_add(px(13)),w:px(5),h:px(14)-px(13)},shade);
                    }
                }
            }
        }
        if let Some(dir) = std::env::var_os("RECOIL_CAPTURE_DIR") {
            static FRAME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n % 60 == 0 {
                let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
                for p in pixels.chunks_exact(4) { ppm.extend_from_slice(&[p[2],p[1],p[0]]); }
                let path = std::path::PathBuf::from(dir).join(format!("window-{n:06}.ppm"));
                if let Err(e) = std::fs::write(path, ppm) { eprintln!("WINDOW_CAPTURE failed: {e}"); }
            }
        }
        #[cfg(feature="d3d2-gpu-test")]
        let _timing=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::Present);
        if unsafe {
            recoil_window_present(
                pixels.as_ptr().cast(),
                self.width as i32,
                self.height as i32,
            )
        } < 0
        {
            return Err(window_error("Could not present Recoil's framebuffer"));
        }
        Ok(())
    }
}
