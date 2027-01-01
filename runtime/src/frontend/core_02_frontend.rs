
impl Frontend {
    #[cfg(test)]
    pub fn new(fps: u32) -> Self { Self::with_settings(Settings {fps,..Settings::default()}) }
    pub(crate) fn with_settings(settings: Settings) -> Self {
        let mut name = [0; NAME_MAX + 1];
        name[..6].copy_from_slice(b"Recoil");
        Self { phase: Phase::AwaitingMenu, binding: None, selected: 0, settings, applied:settings, settings_status:"", saves:vec![], save_index:0, loading_save:false, name, difficulty: Difficulty::Normal,
            enter_down: false, mouse_down: None }
    }
    pub(crate) fn settings_result(&mut self, saved: bool, display_ok: bool) {
        if saved { self.applied=self.settings; }
        self.settings_status=if !saved {"SAVE FAILED - SEE LOG"} else if !display_ok {"SAVED - DISPLAY APPLIES ON RESTART"} else {"SAVED - AUDIO / FONT / RENDERER ON RESTART"};
    }
    fn leave_settings(&mut self) {
        self.settings=self.applied;
        self.settings_status="";
        self.change_screen(Phase::Home);
    }
    pub fn visible(&self) -> bool {
        matches!(self.phase, Phase::Home | Phase::Settings | Phase::DisplaySettings | Phase::AudioSettings | Phase::Controls | Phase::Saves | Phase::Name | Phase::Difficulty | Phase::LaunchPending | Phase::Loading)
    }
    pub fn observe(&mut self, binding: Option<Binding>) {
        // A disappeared menu is NOT evidence of a loaded mission.
        if self.visible() && !matches!(self.phase,Phase::LaunchPending | Phase::Loading) && (binding.is_none() ||
            self.binding.map(|b| (b.hwnd,b.root)) != binding.map(|b| (b.hwnd,b.root))) {
            self.phase = Phase::GuestOwned;
            self.cancel_input();
        } else if self.phase == Phase::AwaitingMenu && binding.is_some_and(|b| b.start) {
            self.phase = Phase::Home;
            self.selected = 0;
            self.cancel_input();
        }
        self.binding = binding;
    }
    pub(crate) fn begin_loading(&mut self) { self.change_screen(Phase::Loading); }
    pub(crate) fn finish_launch(&mut self) { self.change_screen(Phase::GuestOwned); }
    pub fn cancel_input(&mut self) {
        self.enter_down = false;
        self.mouse_down = None;
    }
    fn count(&self) -> usize {
        match self.phase { Phase::Home => 5, Phase::Difficulty | Phase::Saves => 4, Phase::Settings => 7, Phase::DisplaySettings => 5, Phase::AudioSettings => 3, Phase::Controls => 2, Phase::Name => 3, _ => 0 }
    }
    fn enabled(&self, index: usize) -> bool {
        match (self.phase,index) {
            (Phase::Home,0 | 4) | (Phase::Difficulty,1) => self.binding.is_some_and(|b| b.start),
            (Phase::Name,0) => self.name[0] != 0,
            (Phase::Home,3) => self.binding.is_some_and(|b| b.exit),
            (Phase::Home,1 | 2) | (Phase::Difficulty,0 | 2 | 3) | (Phase::Name,1 | 2) | (Phase::Settings,0..=6) | (Phase::DisplaySettings,0..=4) | (Phase::AudioSettings,0..=2) | (Phase::Controls,0..=1) | (Phase::Saves,2) => true,
            (Phase::Saves,3) => self.binding.is_some_and(|b|b.start),
            (Phase::Saves,0 | 1) => !self.saves.is_empty() && self.binding.is_some_and(|b|b.start),
            _ => false,
        }
    }
    fn move_selection(&mut self, delta: isize) {
        let count=self.count();
        if count == 0 { return; }
        for _ in 0..count {
            self.selected=(self.selected as isize+delta).rem_euclid(count as isize) as usize;
            if self.enabled(self.selected) {break;}
        }
    }
    fn change_screen(&mut self, phase: Phase) {
        self.phase=phase;
        self.selected=0;
        self.cancel_input();
    }
    fn activate(&mut self) -> Effect {
        if !self.enabled(self.selected) {return Effect::None;}
        match (self.phase,self.selected) {
            (Phase::Home,0) => { self.change_screen(Phase::Name); Effect::None }
            (Phase::Name,0) => { self.change_screen(Phase::Difficulty); Effect::None }
            (Phase::Name,1) => { self.name.fill(0); Effect::None }
            (Phase::Name,2) => { self.change_screen(Phase::Home); Effect::None }
            (Phase::Difficulty,0) => { self.difficulty = self.difficulty.next(); Effect::None }
            (Phase::Difficulty,2) => { self.change_screen(Phase::Name); Effect::None }
            (Phase::Difficulty,3) => { self.change_screen(Phase::Legacy); Effect::Legacy }
            (Phase::Difficulty,1) => {
                let b=self.binding.unwrap();
                let request=NewGame { name:self.name, difficulty:self.difficulty };
                self.loading_save=false;
                self.change_screen(Phase::LaunchPending);
                Effect::Launch {hwnd:b.hwnd,request}
            }
            (Phase::Home,4) => {
                self.saves=enumerate_saves(&save_root());
                self.save_index=0;
                self.change_screen(Phase::Saves);
                if self.saves.is_empty(){self.selected=2;}
                Effect::None
            }
            (Phase::Saves,0) => {self.save_index=(self.save_index+1)%self.saves.len();Effect::None}
            (Phase::Saves,1) => {
                let request=self.saves[self.save_index];
                let hwnd=self.binding.unwrap().hwnd;
                self.loading_save=true;
                self.change_screen(Phase::LaunchPending);
                Effect::Load{hwnd,request}
            }
            (Phase::Saves,2) => {self.change_screen(Phase::Home);Effect::None}
            (Phase::Saves,3) => {
                let hwnd=self.binding.unwrap().hwnd;
                self.change_screen(Phase::Legacy);
                Effect::Command{hwnd,id:START}
            }
            (Phase::Home,1) => {self.change_screen(Phase::Settings); Effect::None}
            (Phase::Home,2) => {self.change_screen(Phase::Legacy); Effect::Legacy}
            (Phase::Home,3) => {
                let b=self.binding.unwrap();
                self.change_screen(Phase::ExitRequested);
                Effect::Command {hwnd:b.hwnd,id:EXIT}
            }
            (Phase::Settings,0) => {self.change_screen(Phase::DisplaySettings);Effect::None}
            (Phase::Settings,1) => {self.change_screen(Phase::AudioSettings);Effect::None}
            (Phase::Settings,2) => {self.settings.font=self.settings.font.next();self.settings_status="";Effect::None}
            (Phase::Settings,3) => {self.change_screen(Phase::Controls);Effect::None}
            (Phase::Settings,4) => Effect::ApplySettings(self.settings),
            (Phase::Settings,5) => {self.settings=Settings::default();self.settings_status="DEFAULTS STAGED - APPLY & SAVE";Effect::None}
            (Phase::Settings,6) => {self.leave_settings();Effect::None}
            (Phase::DisplaySettings,0) => {self.settings.fullscreen=!self.settings.fullscreen;self.settings_status="";Effect::None}
            (Phase::DisplaySettings,1) => {self.settings.cycle_resolution();self.settings_status="";Effect::None}
            (Phase::DisplaySettings,2) => {
                self.settings.fps=match self.settings.fps {0=>30,30=>60,60=>120,120=>144,144=>0,_=>60};
                self.settings_status="";Effect::None
            }
            (Phase::DisplaySettings,3) => {self.settings.hardware=!self.settings.hardware;self.settings_status="";Effect::None}
            (Phase::DisplaySettings,4) | (Phase::AudioSettings,2) | (Phase::Controls,1) => {self.change_screen(Phase::Settings);Effect::None}
            (Phase::AudioSettings,0) => {self.settings.audio=!self.settings.audio;self.settings_status="";Effect::None}
            (Phase::AudioSettings,1) => {self.settings.volume=if self.settings.volume>=100 {0}else{(self.settings.volume+10).min(100)};self.settings_status="";Effect::None}
            (Phase::Controls,0) => {self.settings.auto_grab=!self.settings.auto_grab;self.settings_status="";Effect::None}
            _=>Effect::None,
        }
    }
    pub fn key(&mut self, scan:i32, down:bool, repeat:bool) -> Effect {
        self.key_with_modifiers(scan, down, repeat, 0)
    }
    pub fn key_with_modifiers(&mut self, scan:i32, down:bool, repeat:bool, modifiers:i32) -> Effect {
        if !self.visible() || matches!(self.phase,Phase::LaunchPending | Phase::Loading) {return Effect::None;}
        if self.phase == Phase::Name && down {
            let len=self.name.iter().position(|&b|b==0).unwrap_or(NAME_MAX);
            let shift=modifiers & 3 != 0;
            if scan==42 { if len>0 { self.name[len-1]=0; } return Effect::None; }
            let byte=match scan {
                4..=29 => Some((if shift {b'A'} else {b'a'}) + (scan-4) as u8),
                30..=38 => Some(b'1'+(scan-30) as u8),
                39 => Some(b'0'),
                44 => Some(b' '),
                45 => Some(if shift {b'_'} else {b'-'}),
                _ => None,
            };
            if let Some(byte)=byte {
                if len<NAME_MAX {self.name[len]=byte;}
                if self.selected==1 {self.selected=0;}
                return Effect::None;
            }
        }
        match (scan,down,repeat) {
            (80,true,false) if self.phase==Phase::Saves && !self.saves.is_empty()=>self.save_index=(self.save_index+self.saves.len()-1)%self.saves.len(),
            (79,true,false) if self.phase==Phase::Saves && !self.saves.is_empty()=>self.save_index=(self.save_index+1)%self.saves.len(),
            (82,true,false)=>self.move_selection(-1),
            (81,true,false)=>self.move_selection(1),
            (40|88,true,false)=>self.enter_down=true,
            (40|88,false,_) if self.enter_down=>{
                self.enter_down=false; return self.activate();
            }
            (41,true,false) if self.phase==Phase::Settings=>self.leave_settings(),
            (41,true,false) if matches!(self.phase, Phase::Name | Phase::Saves)=>self.change_screen(Phase::Home),
            (41,true,false) if matches!(self.phase, Phase::Controls | Phase::DisplaySettings | Phase::AudioSettings)=>self.change_screen(Phase::Settings),
            (41,true,false) if self.phase==Phase::Difficulty=>self.change_screen(Phase::Name),
            _=>{}
        }
        Effect::None
    }
    fn row_geometry(&self)->(i32,i32,i32) {
        match self.phase { Phase::Settings => (133,38,34), Phase::Home | Phase::DisplaySettings => (160,48,46), _=>(160,54,46) }
    }
    fn hit(&self,x:i32,y:i32)->Option<usize> {
        let (start,step,height)=self.row_geometry();
        let i=(y-start).div_euclid(step);
        if (54..586).contains(&x) && i>=0 && (i as usize)<self.count() &&
            (y-start).rem_euclid(step)<height {Some(i as usize)} else {None}
    }
    pub fn hover(&mut self,x:i32,y:i32) {
        if let Some(i)=self.hit(x,y).filter(|&i|self.enabled(i)) {self.selected=i;}
    }
    pub fn click(&mut self,x:i32,y:i32,down:bool)->Effect {
        let hit=self.hit(x,y).filter(|&i|self.enabled(i));
        if down {
            self.mouse_down=hit;
            if let Some(i)=hit {self.selected=i;}
        } else {
            let pressed=self.mouse_down.take();
            if pressed.is_some() && pressed==hit {
                self.selected=pressed.unwrap(); return self.activate();
            }
        }
        Effect::None
    }
    /// An original, asset-free host menu. No retail art or menu resource copied.
    pub fn render(&self)->Vec<u8> {
        let mut frame=vec![0; WIDTH as usize*HEIGHT as usize*4];
        fill(&mut frame,0,0,640,480,[24,19,13,255]);
        fill(&mut frame,0,0,12,480,[174,176,39,255]);
        fill(&mut frame,54,118,532,2,[174,176,39,255]);
        text(&mut frame,54,36,"RECOIL",4,[235,235,235,255]);
        text(&mut frame,54,84,match self.phase { Phase::Settings => "NATIVE SETTINGS", Phase::DisplaySettings => "DISPLAY SETTINGS", Phase::AudioSettings => "AUDIO SETTINGS", Phase::Controls => "INPUT SETTINGS", Phase::Saves => "LOAD GAME", Phase::Loading => "LOADING SAVE", Phase::Name => "PLAYER NAME", Phase::Difficulty => "DIFFICULTY", Phase::LaunchPending => if self.loading_save {"STARTING LOAD"}else{"STARTING GAME"}, _ => "NATIVE FRONTEND" },2,[178,192,166,255]);
        let labels=if self.phase==Phase::Settings {
            vec!["DISPLAY".into(),"AUDIO".into(),format!("FONT: {}",self.settings.font.token().to_ascii_uppercase()),
                "CONTROLS".into(),"APPLY & SAVE".into(),"RESET DEFAULTS".into(),"BACK (DISCARD UNSAVED)".into()]
        } else if self.phase==Phase::DisplaySettings {
            vec![format!("MODE: {}",if self.settings.fullscreen {"FULLSCREEN"}else{"WINDOWED"}),
                format!("WINDOW: {}x{}",self.settings.width,self.settings.height),
                format!("FPS LIMIT: {}",if self.settings.fps==0 {"UNCAPPED".into()}else{self.settings.fps.to_string()}),
                format!("RENDERER: {}",if self.settings.hardware {"HARDWARE"}else{"SOFTWARE"}),"BACK".into()]
        } else if self.phase==Phase::AudioSettings {
            vec![format!("AUDIO: {}",if self.settings.audio {"ON"}else{"OFF"}),format!("VOLUME: {}%",self.settings.volume),"BACK".into()]
        } else if self.phase==Phase::Controls {
            text(&mut frame,54,128,"F11 / ALT+ENTER: FULLSCREEN",1,[235,235,235,255]);
            text(&mut frame,54,300,"CLICK GAME WINDOW TO CAPTURE MOUSE",2,[235,235,235,255]);
            text(&mut frame,54,330,"GAME KEY BINDINGS UNCHANGED",2,[235,235,235,255]);
            vec![format!("AUTO MOUSE CAPTURE: {}",if self.settings.auto_grab {"ON"}else{"OFF"}),"BACK".into()]
        } else if self.phase==Phase::Saves {
            let label=self.saves.get(self.save_index).map(|s|format!("{}: {}",self.save_index+1,s.name())).unwrap_or_else(||"NO SAVES IN RUNTIME STORAGE".into());
            text(&mut frame,54,133,&format!("{} SAVE FILE(S) - LEFT/RIGHT TO CYCLE",self.saves.len()),1,[235,235,235,255]);
            vec![label,"LOAD SELECTED SAVE".into(),"BACK".into(),"ORIGINAL LOAD MENU".into()]
        } else if self.phase==Phase::Loading {
            text(&mut frame,54,180,"RESTORING SAVED GAME",2,[235,235,235,255]);
            vec![]
        } else if self.phase==Phase::Name {
            let request=NewGame{name:self.name,difficulty:self.difficulty};
            text(&mut frame,54,137,&format!("NAME: {}",String::from_utf8_lossy(request.name_bytes())),2,[235,235,235,255]);
            vec!["NEXT".into(),"CLEAR NAME".into(),"BACK".into()]
        } else if self.phase==Phase::Difficulty {
            vec![format!("DIFFICULTY: {}",self.difficulty.label()),"LAUNCH".into(),"BACK".into(),"ORIGINAL MENU".into()]
        } else if self.phase==Phase::LaunchPending {
            text(&mut frame,54,180,"WAITING FOR GAME INITIALIZATION",2,[235,235,235,255]);
            vec![]
        } else {
            vec!["PLAY".into(),"SETTINGS".into(),"ORIGINAL MENU".into(),"EXIT GAME".into(),"LOAD GAME".into()]
        };
        for (i,label) in labels.iter().enumerate() {
            let (start,step,height)=self.row_geometry();
            let y=start+step*i as i32;
            let enabled=self.enabled(i);
            let selected=enabled && self.selected==i;
            fill(&mut frame,54,y,532,height,if selected {[80,90,34,255]} else {[42,35,26,255]});
            if selected {fill(&mut frame,54,y,5,height,[174,176,39,255]);}
            text(&mut frame,74,y+(height-14)/2,label,2,if enabled {[232,232,232,255]} else {[97,97,97,255]});
        }
        let footer=match self.phase { Phase::Settings => if self.settings_status.is_empty() {"APPLY & SAVE TO KEEP CHANGES"}else{self.settings_status}, Phase::DisplaySettings => "HOST SIZE ONLY - RENDERER ON RESTART", Phase::AudioSettings => "AUDIO SWITCH ON RESTART - VOLUME LIVE AFTER SAVE", Phase::Name => "TYPE A NAME - BACKSPACE TO EDIT", Phase::Difficulty => "ORIGINAL CAMPAIGN WITH SELECTED DIFFICULTY", Phase::LaunchPending => "ORIGINAL MENUS AVAILABLE IF TRANSITION IS UNSAFE", Phase::Loading => "WAITING FOR GAME PRESENTATION", _ => "PLAY USES ORIGINAL GAME INITIALIZATION" };
        text(&mut frame,54,410,footer,1,[160,170,160,255]);
        text(&mut frame,54,437,"UP/DOWN + ENTER OR MOUSE",1,[160,170,160,255]);
        frame
    }
}

fn fill(frame:&mut [u8],x:i32,y:i32,w:i32,h:i32,color:[u8;4]) {
    for row in y.max(0)..(y+h).min(HEIGHT as i32) {
        for col in x.max(0)..(x+w).min(WIDTH as i32) {
            let at=(row as usize*WIDTH as usize+col as usize)*4;
            frame[at..at+4].copy_from_slice(&color);
        }
    }
}
fn text(frame:&mut [u8],x:i32,y:i32,label:&str,scale:i32,color:[u8;4]) {
    for (i,byte) in label.bytes().enumerate() {
        for (row,bits) in crate::dispatch::gdi_glyph_rows(byte).into_iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4-col)) != 0 {
                    fill(frame,x+(i as i32*6+col)*scale,y+row as i32*scale,scale,scale,color);
                }
            }
        }
    }
}

