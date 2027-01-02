
impl Window {
    pub fn open(fullscreen: bool) -> Result<Self, String> {
        let fps = match std::env::var("RECOIL_FPS") {
            Ok(value) => parse_fps(&value)?,
            Err(std::env::VarError::NotPresent) => 60,
            Err(_) => return Err("RECOIL_FPS is not valid UTF-8".into()),
        };
        if unsafe { recoil_window_open(fullscreen.into()) } < 0 {
            let error = window_error("Could not open Recoil's SDL2 window");
            unsafe { recoil_window_close() };
            return Err(error);
        }
        let settings=frontend::Settings::from_environment(fps,fullscreen);
        Ok(Self {
            refresh: FramePacer::new(fps),
            last_primary_present: None,
            guest_frames: FramePacer::new(fps),
            frontend_refresh: FramePacer::new(60),
            frontend: std::env::var_os("RECOIL_FRONTEND").map(|_| Frontend::with_settings(settings)),
            frontend_drawn: false,
            new_game: None,
            load_game: None,
            loading_until: None,
            loading_copy_baseline: None,
            auto_grab:settings.auto_grab,
            focused: true,
            captured: false,
            grabbed: false,
            opened: vec![],
            menu: 0,
            pointer: (0, 0),
            modal_active:false,
            modal_pressed:None,
            modal_combo:None,
            width: 640,
            height: 480,
        })
    }

    // Native modal dialogs share the existing SDL window, but own its input
    // until EndDialog. Only standard static labels and push buttons are
    // admitted by dispatch; no synthetic confirmation is generated.
    pub(crate) fn modal_step(&mut self,crt:&mut CrtState)->Result<Option<(u32,u32,u32)>,String>{
        let hwnd=crt.modal_dialog.as_ref().ok_or("missing modal dialog")?.hwnd;
        if !self.modal_active{
            self.modal_active=true;self.modal_pressed=None;self.modal_combo=None;
            self.capture(false);self.grabbed=false;self.opened.clear();
            if let Some(live)=crt.live.as_mut(){live.release(crt.time_origin.elapsed().as_millis() as u32);}
        }
        let (x0,y0,x1,y1)=crt.window_rect.get(&hwnd).copied().ok_or("modal geometry missing")?;
        let w=x1.checked_sub(x0).filter(|v|(1..=1024).contains(v)).ok_or("invalid modal width")?;
        let h=y1.checked_sub(y0).filter(|v|(1..=1024).contains(v)).ok_or("invalid modal height")?;
        const W:i32=640;const H:i32=480;
        let scale=if w<=300&&h<=215{2}else{1};
        let origin=((W-w*scale)/2,(H-h*scale)/2+12);
        let panel=Rect{x:origin.0,y:origin.1,w:w*scale,h:h*scale};
        let project=|(l,t,r,b):(i32,i32,i32,i32)|->Option<Rect>{
            // Bound host layout arithmetic even for malformed guest geometry.
            if [l,t,r,b].iter().any(|v|!(-32768..=32768).contains(v)){return None;}
            Some(Rect{x:origin.0+l*scale,y:origin.1+t*scale,w:(r-l)*scale,h:(b-t)*scale})
        };
        let mut controls=Vec::new();
        for &child in crt.window_parent.keys(){
            let Some((bounds,clip,enabled))=dispatch::modal_descendant_geometry(crt,hwnd,child) else{continue;};
            let (Some(mut rect),Some(mut clip))=(project(bounds),project(clip)) else{continue;};
            let class=crt.window_class.get(&child).map(String::as_str).unwrap_or("");
            let style=crt.window_style.get(&child).copied().unwrap_or(0);
            // Unknown styles remain noninteractive rather than masquerade
            // as push buttons. A modeless page still composites its canvas.
            let kind=match class{
                "button"=>match style&0xf{0|1=>1,3=>2,7=>3,4=>6,9=>7,0xb=>8,_=>0},
                "combobox" if dispatch::modal_standard_combo(style)=>4,
                "listbox" if dispatch::modal_owner_list_style(style)&&dispatch::has_owner_items(crt,child)=>9,
                "edit" if style&0x2000!=0&&style&4==0=>5,
                _=>0,
            };
            if kind==4{
                rect.h=rect.h.min(18*scale);
                clip.h=clip.h.min(rect.y+rect.h-clip.y);
                if clip.h<=0{continue;}
            }
            let id=crt.window_id.get(&child).copied().unwrap_or(0);
            let mut depth=0usize;
            let mut parent=child;
            while parent!=hwnd{parent=crt.window_parent[&parent];depth+=1;}
            controls.push((child,id,rect,kind,enabled,clip,depth));
        }
        // Parents first, group outlines behind sibling controls.
        controls.sort_by_key(|c|(c.6,c.3!=3,c.0));
        let mut pixels=vec![0u8;(W*H*4) as usize];
        fn fill_clipped(pixels:&mut [u8],rect:&Rect,shade:u8,clip:Rect){
            for y in rect.y.max(0).max(clip.y)..rect.y.saturating_add(rect.h).min(480).min(clip.y.saturating_add(clip.h)){
                for x in rect.x.max(0).max(clip.x)..rect.x.saturating_add(rect.w).min(640).min(clip.x.saturating_add(clip.w)){
                    let p=((y*640+x)*4) as usize;pixels[p..p+4].copy_from_slice(&[shade,shade,shade,255]);
                }
            }
        }
        fn label_clipped(pixels:&mut [u8],rect:&Rect,text:&str,align:u32,shade:u8,scale:i32,clip:Rect){
            let max=(rect.w/(6*scale)).max(0) as usize;
            let bytes:Vec<u8>=text.bytes().take(max).collect();
            let width=bytes.len() as i32*6*scale;
            let start=rect.x+match align{1=>(rect.w-width)/2,2=>rect.w-width,_=>0};
            let top=rect.y+((rect.h-7*scale)/2).max(0);
            for (i,byte) in bytes.into_iter().enumerate(){
                for (y,row) in dispatch::gdi_glyph_rows(byte).into_iter().enumerate(){
                    for x in 0..5{
                        if row&(1<<(4-x))!=0{fill_clipped(pixels,&Rect{x:start+(i as i32*6+x)*scale,y:top+y as i32*scale,w:scale,h:scale},shade,clip);}
                    }
                }
            }
        }
        let viewport=Rect{x:0,y:0,w:W,h:H};
        let fill=|pixels:&mut [u8],rect:&Rect,shade|fill_clipped(pixels,rect,shade,viewport);
        let label=|pixels:&mut [u8],rect:&Rect,text:&str,align,shade,scale|label_clipped(pixels,rect,text,align,shade,scale,viewport);
        fill(&mut pixels,&panel,205);
        let panel_clip=(panel.x,panel.y,panel.x.saturating_add(panel.w),panel.y.saturating_add(panel.h));
        dispatch::composite_modal_canvas(crt,hwnd,&mut pixels,(W,H),origin,scale,panel_clip);
        let title=Rect{x:panel.x,y:panel.y-20,w:panel.w,h:20};
        fill(&mut pixels,&title,65);
        if let Some(text)=crt.window_text.get(&hwnd){label(&mut pixels,&title,text,1,255,1);}
        // Draw parents before descendants and clip all pixels to the
        // ancestor client intersection, including built-in labels.
        for &(child,_,rect,kind,enabled,clip,_) in &controls{
            let fill=|pixels:&mut [u8],rect:&Rect,shade|fill_clipped(pixels,rect,shade,clip);
            let label=|pixels:&mut [u8],rect:&Rect,text:&str,align,shade,scale|label_clipped(pixels,rect,text,align,shade,scale,clip);
            if kind==3{
                fill(&mut pixels,&rect,120);
                fill(&mut pixels,&Rect{x:rect.x+1,y:rect.y+1,w:rect.w-2,h:rect.h-2},205);
                if let Some(text)=crt.window_text.get(&child){label(&mut pixels,&Rect{x:rect.x+4,y:rect.y-5*scale,w:rect.w-8,h:10*scale},text,0,0,scale);}
                dispatch::composite_modal_canvas(crt,child,&mut pixels,(W,H),(rect.x,rect.y),scale,
                    (clip.x,clip.y,clip.x.saturating_add(clip.w),clip.y.saturating_add(clip.h)));
                continue;
            }
            let style=crt.window_style.get(&child).copied().unwrap_or(0);
            if kind==9{
                fill(&mut pixels,&rect,if enabled{245}else{205});
                dispatch::composite_modal_canvas(crt,child,&mut pixels,(W,H),(rect.x,rect.y),scale,
                    (clip.x,clip.y,clip.x.saturating_add(clip.w),clip.y.saturating_add(clip.h)));
                continue;
            }
            if dispatch::modal_owner_draw_type(crt.window_class.get(&child).map(String::as_str).unwrap_or(""),style).is_some(){
                dispatch::composite_modal_canvas(crt,child,&mut pixels,(W,H),(rect.x,rect.y),scale,
                    (clip.x,clip.y,clip.x.saturating_add(clip.w),clip.y.saturating_add(clip.h)));
                continue;
            }
            let mut text_rect=rect;
            if matches!(kind,1|4|5){
                fill(&mut pixels,&rect,if crt.focused_window==child{40}else{100});
                fill(&mut pixels,&Rect{x:rect.x+1,y:rect.y+1,w:rect.w-2,h:rect.h-2},if !enabled{205}else if self.modal_pressed==Some(child){190}else{245});
                if kind!=1{text_rect.x+=3;text_rect.w-=6;}
                if kind==4{
                    let arrow=Rect{x:rect.x+rect.w-14*scale,y:rect.y+1,w:13*scale,h:rect.h-2};
                    fill(&mut pixels,&arrow,180);label(&mut pixels,&arrow,"V",1,0,scale);
                    text_rect.w-=14*scale;
                }
            }else if matches!(kind,2|6|7){
                let size=10*scale;
                let check=Rect{x:rect.x,y:rect.y+(rect.h-size)/2,w:size,h:size};
                fill(&mut pixels,&check,80);
                fill(&mut pixels,&Rect{x:check.x+1,y:check.y+1,w:size-2,h:size-2},245);
                if crt.window_button_checks.get(&child).copied().unwrap_or(0)!=0{label(&mut pixels,&check,if matches!(kind,6|7){"O"}else{"X"},1,0,scale);}
                text_rect.x+=size+3;text_rect.w-=size+3;
            }
            if let Some(text)=crt.window_text.get(&child).filter(|_|!(crt.window_class.get(&child).is_some_and(|s|s=="static")&&style&0x1f==0xe)){
                label(&mut pixels,&text_rect,text,if kind==1{1}else if kind==0{style&0x1f}else{0},if enabled{0}else{120},scale);
            }
            dispatch::composite_modal_canvas(crt,child,&mut pixels,(W,H),(rect.x,rect.y),scale,
                (clip.x,clip.y,clip.x.saturating_add(clip.w),clip.y.saturating_add(clip.h)));
        }
        let mut dropdown=Vec::new();
        if let Some(child)=self.modal_combo{
            if let Some(c)=controls.iter().find(|c|c.0==child&&c.3==4&&c.4){
                if let Some(items)=crt.window_combo_items.get(&child){
                    let row_h=16*scale;
                    let count=items.len().min(12);
                    let selected=crt.window_combo_selection.get(&child).copied().unwrap_or(0);
                    let first=selected.saturating_sub(count.saturating_sub(1)).min(items.len().saturating_sub(count));
                    let top=(c.2.y+c.2.h).min(H-row_h*count as i32);
                    for (row,index) in (first..first+count).enumerate(){
                        let rect=Rect{x:c.2.x,y:top+row as i32*row_h,w:c.2.w,h:row_h};
                        fill(&mut pixels,&rect,if index==selected{155}else{245});
                        label(&mut pixels,&rect,&items[index],0,0,scale);
                        dropdown.push((child,c.1,index,rect));
                    }
                }
            }else{self.modal_combo=None;}
        }
        self.width=W as u32;self.height=H as u32;
        if unsafe{recoil_window_present(pixels.as_ptr().cast(),W,H)}<0{return Err(window_error("Could not present modal dialog"));}
        let mut event=[0;5];
        loop{
            let kind=unsafe{recoil_window_poll(event.as_mut_ptr())};
            let command=|child,id,notification:u32|Some((0x111,id|(notification<<16),child));
            match kind{
                0=>{crt.audio.set_window_focus(self.focused);crt.audio.pump();return Ok(None);}
                1=>{
                    crt.quit_posted=true;
                    dispatch::push_guest_message(crt,0,0x12,0,0);
                    return Ok(Some((0x10,0,0)));
                }
                2=>{self.focused=false;self.modal_pressed=None;self.modal_combo=None;},
                3=>self.focused=true,
                4 if self.focused&&event[1]!=0&&event[2]==0=>{
                    let focusable:Vec<_>=controls.iter().filter(|c|matches!(c.3,1|2|4|5|6|7|8|9)&&c.4).collect();
                    let current=focusable.iter().find(|c|c.0==crt.focused_window).copied();
                    if event[0]==43&&!focusable.is_empty(){
                        let next=focusable.iter().position(|c|c.0==crt.focused_window).map_or(0,|i|(i+1)%focusable.len());
                        crt.focused_window=focusable[next].0;self.modal_combo=None;
                        if focusable[next].3==5{
                            let h=focusable[next].0;let len=crt.window_text.get(&h).map_or(0,|s|s.len());
                            crt.window_edit_selection.insert(h,(0,len));
                        }
                    }else if event[0]==41{
                        if self.modal_combo.take().is_some(){return Ok(None);}
                        if let Some(c)=focusable.iter().find(|c|c.1==2&&matches!(c.3,1|8)&&crt.window_parent.get(&c.0)==Some(&hwnd)){return Ok(command(c.0,c.1,0));}
                        return Ok(Some((0x10,0,0)));
                    }else if let Some(c)=current{
                        if c.3==9&&matches!(event[0],74|77|81|82){
                            if dispatch::modal_owner_list_key(crt,hwnd,c.0,event[0]){return Ok(command(c.0,c.1,1));}
                        }else if c.3==4&&matches!(event[0],79|80|81|82){
                            let len=crt.window_combo_items.get(&c.0).map_or(0,|v|v.len());
                            if len>0{
                                let old=crt.window_combo_selection.get(&c.0).copied();
                                let next=if matches!(event[0],79|81){old.map_or(0,|i|(i+1).min(len-1))}else{old.map_or(0,|i|i.saturating_sub(1))};
                                if dispatch::modal_combo_select(crt,c.0,next){return Ok(command(c.0,c.1,1));}
                            }
                        }else if c.3==4&&matches!(event[0],40|44){
                            self.modal_combo=if self.modal_combo==Some(c.0){None}else{Some(c.0)};return Ok(None);
                        }else if c.3==2&&event[0]==44{
                            let checked=crt.window_button_checks.entry(c.0).or_default();*checked=u32::from(*checked==0);
                            return Ok(command(c.0,c.1,0));
                        }else if matches!(c.3,1|6|7|8)&&matches!(event[0],40|44){
                            if c.3==7{dispatch::modal_auto_radio_select(crt,c.0);}
                            return Ok(command(c.0,c.1,0));
                        }else if c.3==5&&event[0]!=40{
                            if dispatch::modal_numeric_key(crt,c.0,event[0]){return Ok(command(c.0,c.1,0x300));}
                        }else if event[0]==40{
                            if let Some(ok)=focusable.iter().find(|c|c.1==1&&matches!(c.3,1|8)&&crt.window_parent.get(&c.0)==Some(&hwnd)){return Ok(command(ok.0,ok.1,0));}
                        }
                    }else if event[0]==40{
                        if let Some(c)=focusable.iter().find(|c|c.1==1&&matches!(c.3,1|8)&&crt.window_parent.get(&c.0)==Some(&hwnd)){return Ok(command(c.0,c.1,0));}
                    }
                    return Ok(None);
                }
                6 if self.focused&&event[2]==1=>{
                    let(mut x,mut y)=(event[0],event[1]);
                    let valid=unsafe{recoil_window_logical_coords(&mut x,&mut y,W,H)}!=0;
                    if self.modal_combo.is_some()&&event[3]==0{
                        self.modal_combo=None;
                        if let Some(&(child,id,index,_))=dropdown.iter().find(|c|valid&&c.3.contains(x,y)){
                            if dispatch::modal_combo_select(crt,child,index){return Ok(command(child,id,1));}
                            return Ok(None);
                        }
                    }
                    let hit=controls.iter().rev().find(|c|valid&&matches!(c.3,1|2|4|5|6|7|8|9)&&c.4&&c.2.contains(x,y)&&c.5.contains(x,y));
                    if event[3]!=0{
                        self.modal_pressed=hit.map(|c|c.0);
                        if let Some(c)=hit{crt.focused_window=c.0;}
                    }else{
                        let pressed=self.modal_pressed.take();
                        if let Some(c)=hit.filter(|c|Some(c.0)==pressed){
                            match c.3{
                                1|6|7|8=>{if c.3==7{dispatch::modal_auto_radio_select(crt,c.0);}return Ok(command(c.0,c.1,0));}
                                2=>{let checked=crt.window_button_checks.entry(c.0).or_default();*checked=u32::from(*checked==0);return Ok(command(c.0,c.1,0));}
                                4=>{self.modal_combo=Some(c.0);return Ok(None);}
                                9=>{
                                    let (gx,gy)=((x-origin.0).div_euclid(scale),(y-origin.1).div_euclid(scale));
                                    if let Some(index)=dispatch::modal_owner_list_hit(crt,hwnd,c.0,gx,gy){
                                        if dispatch::modal_owner_list_user_select(crt,hwnd,c.0,index){return Ok(command(c.0,c.1,1));}
                                    }
                                    return Ok(None);
                                }
                                5=>{let len=crt.window_text.get(&c.0).map_or(0,|s|s.len());crt.window_edit_selection.insert(c.0,(0,len));return Ok(None);}
                                _=>{}
                            }
                        }
                    }
                }
                _=>{}
            }
        }
    }
    pub(crate) fn modal_pressed_control(&self)->Option<u32>{self.modal_pressed}
    pub(crate) fn modal_finished(&mut self){
        self.modal_active=false;self.modal_pressed=None;self.modal_combo=None;
        self.last_primary_present=None;self.frontend_drawn=false;
    }
    fn capture(&mut self, enabled: bool) {
        if self.captured != enabled {
            unsafe { recoil_window_capture(enabled.into()) };
            self.captured = enabled;
        }
    }

    pub fn pump(&mut self, crt: &mut CrtState) -> Result<bool, String> {
        if self.new_game.is_some_and(|(_, deadline)| Instant::now() >= deadline) || self.load_game.is_some_and(|(_, deadline)| Instant::now() >= deadline) {
            self.finish_new_game("timeout waiting for verified manager state; original menus restored");
        }
        if self.loading_until.is_some_and(|deadline| Instant::now()>=deadline) {
            if self.frontend_visible(){self.finish_new_game("loading overlay timeout; revealing retail presentation");}
            else {self.loading_until=None;self.loading_copy_baseline=None;}
        }
        if crt.message_queue.is_empty() {
            let now = Instant::now();
            let live = crt.live.as_mut().unwrap();
            if let Some((&(hwnd, id), (due, interval))) =
                live.timers.iter_mut().filter(|(_, (due, _))| *due <= now)
                    .min_by_key(|(_, (due, _))| *due)
            {
                *due = next_timer_deadline(*due, *interval, now);
                crt.timer_message_count = crt.timer_message_count.wrapping_add(1);
                dispatch::push_guest_message(crt, hwnd, 0x0113, id, 0);
            }
        }
        let hwnd = dispatch::live_window(crt);
        let menu = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
        if menu != self.menu {
            self.menu = menu;
            self.opened.clear();
            crt.live
                .as_mut()
                .unwrap()
                .release(crt.time_origin.elapsed().as_millis() as u32);
            self.grabbed = false;
            if self.auto_grab && menu == 0 && crt.ddraw.primary != 0 {
                self.grabbed = true;
            }
        }
        if let Some(frontend)=self.frontend.as_mut() {
            let was=frontend.visible();
            frontend.observe(frontend_binding(crt,hwnd,menu));
            if was!=frontend.visible() {
                self.frontend_drawn=false;
                crt.live.as_mut().unwrap().release(crt.time_origin.elapsed().as_millis() as u32);
                eprintln!("FRONTEND visible={} hwnd={hwnd:08x} menu={menu:08x}",frontend.visible());
            }
        }
        self.capture(self.focused && self.grabbed && menu == 0 && !self.frontend_visible());
        let mut event = [0; 5];
        loop {
            let kind = unsafe { recoil_window_poll(event.as_mut_ptr()) };
            let time = crt.time_origin.elapsed().as_millis() as u32;
            match kind {
                0 => {
                    // Apply the latest SDL focus event before mixing a new
                    // queue chunk. Already queued samples remain untouched.
                    crt.audio.set_window_focus(self.focused);
                    crt.audio.pump();
                    for (target,status,device) in crt.audio.cd_notifications(){
                        dispatch::push_guest_message(crt,target,0x03b9,status,device);
                    }
                    return Ok(true);
                }
                1 => return Ok(false),
                2 => {
                    self.focused = false;
                    self.capture(false);
                    self.grabbed = false;
                    self.opened.clear();
                    if let Some(frontend)=self.frontend.as_mut(){frontend.cancel_input();}
                    crt.live.as_mut().unwrap().release(time);
                }
                3 => self.focused = true,
                4 if self.focused && self.frontend_visible() => {
                    let [scan,down,repeat,modifiers,_]=event;
                    if scan==41 && down!=0 && (self.new_game.is_some() || self.load_game.is_some()) {
                        self.finish_new_game("cancelled; original menus restored");
                        continue;
                    }
                    let effect=self.frontend.as_mut().unwrap().key_with_modifiers(scan,down!=0,repeat!=0,modifiers);
                    self.frontend_effect(crt,hwnd,menu,effect);
                }
                5 | 6 if self.focused && self.frontend_visible() => {
                    let [mut x,mut y,button,down,_]=event;
                    if !self.frontend_drawn {continue;}
                    if unsafe {recoil_window_logical_coords(&mut x,&mut y,frontend::WIDTH as i32,frontend::HEIGHT as i32)}==0 {x=-1;y=-1;}
                    let front=self.frontend.as_mut().unwrap();
                    if kind==5 {front.hover(x,y);}
                    else if button==1 {
                        let effect=front.click(x,y,down!=0);
                        self.frontend_effect(crt,hwnd,menu,effect);
                    }
                }
                7 if self.frontend_visible() => {}
                4 if self.focused => {
                    let [scan, down, repeat, modifiers, _] = event;
                    if scan == 68 || scan == 40 && modifiers & 0x0300 != 0 {
                        if down != 0 && repeat == 0 && unsafe { recoil_window_fullscreen() } < 0 {
                            eprintln!("{}", window_error("Could not toggle fullscreen"));
                        }
                    } else if let Some((code, vk)) = key_codes(scan) {
                        let input = crt.live.as_mut().unwrap();
                        input.key(code, down != 0, time);
                        if hwnd != 0 && menu != 0 {
                            let extended = (u32::from(code & 0x80 != 0)) << 24;
                            let released = if down == 0 { 0xc000_0000 } else { 0 };
                            dispatch::push_guest_message(
                                crt,
                                hwnd,
                                if down != 0 { 0x0100 } else { 0x0101 },
                                vk,
                                1 | (u32::from(code & 0x7f) << 16) | extended | released,
                            );
                            if scan == 41 && down != 0 {
                                self.opened.clear();
                            }
                        }
                    }
                }
                5 if self.focused => {
                    if menu == 0 && self.grabbed {
                        for (value, delta) in crt
                            .live
                            .as_mut()
                            .unwrap()
                            .motion
                            .iter_mut()
                            .zip([event[2], event[3]])
                        {
                            *value = value.saturating_add(delta);
                        }
                    } else {
                        let (mut x,mut y)=(event[0],event[1]);
                        let valid=unsafe {recoil_window_logical_coords(&mut x,&mut y,self.width as i32,self.height as i32)}!=0;
                        self.pointer=publish_mapped_pointer(crt,hwnd,x,y,valid);
                    }
                }
                6 if self.focused => {
                    let [mut x, mut y, button, down, _] = event;
                    // Relative game input is never transformed. Absolute
                    // menu/capture hit coordinates use the displayed frame.
                    let valid = if menu!=0 || !self.grabbed {
                        (unsafe {recoil_window_logical_coords(&mut x,&mut y,self.width as i32,self.height as i32)})!=0
                    } else { true };
                    if menu!=0 || !self.grabbed {
                        self.pointer=publish_mapped_pointer(crt,hwnd,x,y,valid);
                    }
                    if menu != 0 {
                        if button == 1 && down != 0 {
                            self.menu_click(crt, hwnd, self.pointer.0, self.pointer.1);
                        }
                    } else if crt.ddraw.primary != 0 {
                        if !self.grabbed && down != 0 && valid {
                            self.grabbed = true;
                            self.capture(true);
                        } else if self.grabbed {
                            if let Some(index) = [1, 3, 2, 4].iter().position(|&id| id == button) {
                                crt.live.as_mut().unwrap().button(index as u8, down != 0);
                            }
                        }
                    }
                }
                7 if self.captured => {
                    let wheel = &mut crt.live.as_mut().unwrap().motion[2];
                    *wheel = wheel.saturating_add(event[0]);
                }
                _ => {}
            }
        }
    }

}
