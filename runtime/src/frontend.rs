//! Host-owned frontend navigation. Guest transitions are owned by the native bridge.
pub(crate) const START: u32 = 0x0068;
pub(crate) const EXIT: u32 = 0x0067;
pub(crate) const WIDTH: u32 = 640;
pub(crate) const HEIGHT: u32 = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub hwnd: u32,
    pub root: u32,
    pub start: bool,
    pub exit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    AwaitingMenu,
    Home,
    Settings,
    DisplaySettings,
    AudioSettings,
    Controls,
    Saves,
    Loading,
    Name,
    Difficulty,
    LaunchPending,
    GuestOwned,
    Legacy,
    ExitRequested,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    Command { hwnd: u32, id: u32 },
    Launch { hwnd: u32, request: NewGame },
    Load { hwnd: u32, request: LoadGame },
    ApplySettings(Settings),
    Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Difficulty { Easy, Normal, Hard }
impl Difficulty {
    pub(crate) fn value(self) -> u32 { match self { Self::Easy => 0, Self::Normal => 1, Self::Hard => 2 } }
    fn next(self) -> Self { match self { Self::Easy => Self::Normal, Self::Normal => Self::Hard, Self::Hard => Self::Easy } }
    fn label(self) -> &'static str { match self { Self::Easy => "EASY", Self::Normal => "NORMAL", Self::Hard => "HARD" } }
}

pub(crate) const NAME_MAX: usize = 20;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NewGame {
    pub name: [u8; NAME_MAX + 1],
    pub difficulty: Difficulty,
}
impl NewGame {
    pub(crate) fn name_bytes(&self) -> &[u8] {
        let len = self.name.iter().position(|&b| b == 0).unwrap_or(self.name.len());
        &self.name[..len]
    }
}

// Read-only save picker. Only user-owned files in the existing writable
// guest filesystem are offered; retail remains responsible for validation.
pub(crate) const SAVE_NAME_MAX: usize = 40;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadGame { name: [u8; SAVE_NAME_MAX + 1] }
impl LoadGame {
    fn new(name: &str) -> Option<Self> {
        if name.is_empty() || name.len()>SAVE_NAME_MAX || name.starts_with('.') ||
            (name.ends_with('.') || name.ends_with(' ')) ||
            !name.bytes().all(|b| b.is_ascii_alphanumeric() || b" _-.".contains(&b)) {
            return None;
        }
        let mut bytes=[0; SAVE_NAME_MAX+1];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        Some(Self{name:bytes})
    }
    pub(crate) fn name(&self) -> &str {
        std::str::from_utf8(&self.name[..self.name.iter().position(|&b|b==0).unwrap_or(self.name.len())]).unwrap()
    }
    pub(crate) fn guest_path(&self) -> Vec<u8> {
        let mut path=format!("SavedGames\\{}",self.name()).into_bytes();
        path.push(0);
        path
    }
}

fn save_directory(root: &std::path::Path) -> Option<std::path::PathBuf> {
    let exact=root.join("SavedGames");
    let dir=if exact.exists() {exact} else {
        let mut dirs=std::fs::read_dir(root).ok()?.flatten()
            .filter(|e|e.file_name().to_string_lossy().eq_ignore_ascii_case("SavedGames"));
        let dir=dirs.next()?.path();
        if dirs.next().is_some(){return None;}
        dir
    };
    std::fs::symlink_metadata(&dir).ok()?.file_type().is_dir().then_some(dir)
}

fn enumerate_saves(root: &std::path::Path) -> Vec<LoadGame> {
    let Some(dir)=save_directory(root) else{return vec![];};
    let Ok(entries)=std::fs::read_dir(dir) else{return vec![];};
    let mut candidates=std::collections::BTreeMap::<String,Option<LoadGame>>::new();
    for entry in entries.flatten() {
        let Some(name)=entry.file_name().to_str().and_then(LoadGame::new) else{continue;};
        let valid=std::fs::symlink_metadata(entry.path()).is_ok_and(|m|m.is_file() && m.len()>0);
        // Ambiguous case aliases are never offered.
        candidates.entry(name.name().to_ascii_lowercase())
            .and_modify(|e|*e=None).or_insert(valid.then_some(name));
    }
    candidates.into_values().flatten().collect()
}
fn save_root()->std::path::PathBuf {
    std::env::var_os("RECOIL_RUNTIME_FS").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::path::PathBuf::from("/tmp/recoil-runtime-fs"))
}
pub(crate) fn save_still_available(request: LoadGame)->bool {
    enumerate_saves(&save_root()).contains(&request)
}

pub(crate) fn nonuniform_frame(pixels:&[u8])->bool {
    let mut chunks=pixels.chunks_exact(4);
    let Some(first)=chunks.next() else{return false;};
    chunks.any(|p|p[..3]!=first[..3])
}

// BGRA primary surface: only near-uniform green clears qualify, not terrain.
pub(crate) fn green_loading_frame(pixels:&[u8])->bool {
    let count=pixels.len()/4;
    if count==0{return false;}
    let mut samples=0usize;
    let mut green=0usize;
    let first=&pixels[..3];
    for p in pixels.chunks_exact(4).step_by((count/2048).max(1)){
        samples+=1;
        if p[1]>=64 && p[1].saturating_sub(p[0])>=32 &&
            p[1].saturating_sub(p[2])>=32 &&
            (0..3).all(|i|p[i].abs_diff(first[i])<=8){green+=1;}
    }
    green*100>=samples*99
}

#[cfg(test)]
#[test]
fn green_loading_frame_rejects_scene_and_black(){
    let green=[0,128,0,255].repeat(4096);
    assert!(green_loading_frame(&green));
    assert!(!green_loading_frame(&[0,0,0,255].repeat(4096)));
    let mut scene=green;
    for p in scene.chunks_exact_mut(4).take(512){p.copy_from_slice(&[80,90,100,255]);}
    assert!(!green_loading_frame(&scene));
}

// Pinned retail manager: only the natural shell -> main -> optional selection
// stack is eligible. A pending queue or an unknown screen is not permission.
pub(crate) fn new_game_pop_count(active: u32, pending: u32, stack: &[u32]) -> Option<usize> {
    if active != 1 || pending != 0 { return None; }
    match stack {
        [0x004f3e70, 0x004edc58] => Some(1),
        [0x004f3e70, 0x004edc58, 0x004f32c8] => Some(2),
        _ => None,
    }
}

// Same scalar configuration contract as play_recoil.fish. No guest state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FontPreference { Auto, LiberationSans, Bitmap }
impl FontPreference {
    fn token(self) -> &'static str { match self { Self::Auto => "auto", Self::LiberationSans => "liberation-sans", Self::Bitmap => "bitmap" } }
    fn next(self) -> Self { match self { Self::Auto => Self::LiberationSans, Self::LiberationSans => Self::Bitmap, Self::Bitmap => Self::Auto } }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub fullscreen: bool,
    pub hardware: bool,
    pub fps: u32,
    pub audio: bool,
    pub volume: u32,
    pub width: u32,
    pub height: u32,
    pub font: FontPreference,
    pub auto_grab: bool,
    pub internal_resolution: crate::native_resolution::RenderResolution,
}
impl Default for Settings {
    fn default() -> Self {
        Self { fullscreen:false, hardware:false, fps:60, audio:true, volume:100,
            width:640, height:480, font:FontPreference::Auto, auto_grab:true, internal_resolution:Default::default() }
    }
}
impl Settings {
    pub(crate) fn from_environment(fps: u32, fullscreen: bool) -> Self {
        fn bounded(key: &str, min: u32, max: u32, default: u32) -> u32 {
            std::env::var(key).ok().and_then(|v|v.parse().ok()).filter(|&v| (min..=max).contains(&v)).unwrap_or(default)
        }
        Self {
            fullscreen, fps,
            hardware:std::env::var_os("RECOIL_D3D2").is_some(),
            audio:std::env::var_os("RECOIL_AUDIO").is_some(),
            volume:bounded("RECOIL_AUDIO_VOLUME",0,100,100),
            width:bounded("RECOIL_WINDOW_WIDTH",320,7680,640),
            height:bounded("RECOIL_WINDOW_HEIGHT",240,4320,480),
            font:match std::env::var("RECOIL_FONT_PREFERENCE").as_deref() {
                Ok("liberation-sans")=>FontPreference::LiberationSans,
                Ok("bitmap")=>FontPreference::Bitmap,
                _=>FontPreference::Auto,
            },
            auto_grab:!matches!(std::env::var("RECOIL_AUTO_CAPTURE").as_deref(),Ok("0")),
            internal_resolution:crate::native_resolution::RenderResolution::from_env().unwrap_or_default(),
        }
    }
    fn encode(self) -> String {
        format!("{}\n{}\n{}\n{}\n{}\n{}x{}\n{}\n{}\n{}\n",
            if self.fullscreen {"fullscreen"} else {"windowed"},
            if self.hardware {"hardware"} else {"software"}, self.fps,
            u8::from(self.audio),self.volume,self.width,self.height,self.font.token(),u8::from(self.auto_grab),self.internal_resolution.token())
    }
    fn valid(self) -> bool {
        self.fps<=1000 && self.volume<=100 && (320..=7680).contains(&self.width) && (240..=4320).contains(&self.height) && self.internal_resolution.validate_backend(self.hardware).is_ok()
    }
    pub(crate) fn save(self, path: &std::path::Path) -> std::io::Result<()> {
        use std::{fs, io::{self, Write}};
        if !self.valid() { return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid settings")); }
        let parent=path.parent().filter(|p|!p.as_os_str().is_empty())
            .ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"settings path has no parent"))?;
        fs::create_dir_all(parent)?;
        // Exclusive creation and same-directory rename preserve the old file on failure.
        for serial in 0..64 {
            let tmp=parent.join(format!(".settings-{}-{serial}.tmp",std::process::id()));
            let mut options=fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
            let mut file=match options.open(&tmp) {
                Ok(f)=>f, Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>continue, Err(e)=>return Err(e),
            };
            let result=file.write_all(self.encode().as_bytes()).and_then(|_|file.sync_all());
            drop(file);
            let result=result.and_then(|_|fs::rename(&tmp,path));
            if result.is_err() { let _=fs::remove_file(&tmp); }
            return result;
        }
        Err(io::Error::new(io::ErrorKind::AlreadyExists,"no free settings temporary file"))
    }
    fn cycle_resolution(&mut self) {
        const SIZES: &[(u32,u32)] = &[(640,480),(800,600),(1024,768),(1280,720),(1280,960),(1920,1080),(2560,1440),(3840,2160)];
        let index=SIZES.iter().position(|&s|s==(self.width,self.height)).map_or(0,|i|(i+1)%SIZES.len());
        (self.width,self.height)=SIZES[index];
    }
}

pub(crate) struct Frontend {
    phase: Phase,
    binding: Option<Binding>,
    selected: usize,
    settings: Settings,
    applied: Settings,
    settings_status: &'static str,
    saves: Vec<LoadGame>,
    save_index: usize,
    loading_save: bool,
    name: [u8; NAME_MAX + 1],
    difficulty: Difficulty,
    enter_down: bool,
    mouse_down: Option<usize>,
}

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
        self.settings_status=if !saved {"SAVE FAILED - SEE LOG"} else if !display_ok {"SAVED - DISPLAY APPLIES ON RESTART"} else {"SAVED - AUDIO / FONT / RENDERER / INTERNAL ON RESTART"};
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
        match self.phase { Phase::Home => 5, Phase::Difficulty | Phase::Saves => 4, Phase::Settings => 7, Phase::DisplaySettings => 6, Phase::AudioSettings => 3, Phase::Controls => 2, Phase::Name => 3, _ => 0 }
    }
    fn enabled(&self, index: usize) -> bool {
        match (self.phase,index) {
            (Phase::Home,0 | 4) | (Phase::Difficulty,1) => self.binding.is_some_and(|b| b.start),
            (Phase::Name,0) => self.name[0] != 0,
            (Phase::Home,3) => self.binding.is_some_and(|b| b.exit),
            (Phase::Home,1 | 2) | (Phase::Difficulty,0 | 2 | 3) | (Phase::Name,1 | 2) | (Phase::Settings,0..=6) | (Phase::DisplaySettings,0..=5) | (Phase::AudioSettings,0..=2) | (Phase::Controls,0..=1) | (Phase::Saves,2) => true,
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
            (Phase::DisplaySettings,3) => {self.settings.hardware=!self.settings.hardware;if !self.settings.hardware {self.settings.internal_resolution=Default::default();}self.settings_status="";Effect::None}
            (Phase::DisplaySettings,4) => {if self.settings.hardware {self.settings.internal_resolution=self.settings.internal_resolution.next();}self.settings_status="";Effect::None}
            (Phase::DisplaySettings,5) | (Phase::AudioSettings,2) | (Phase::Controls,1) => {self.change_screen(Phase::Settings);Effect::None}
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
        match self.phase { Phase::Settings => (133,38,34), Phase::Home => (160,48,46), Phase::DisplaySettings => (133,46,42), _=>(160,54,46) }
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
                format!("RENDERER: {}",if self.settings.hardware {"HARDWARE"}else{"SOFTWARE"}),
                format!("INTERNAL: {}",if self.settings.hardware {self.settings.internal_resolution.token().to_ascii_uppercase()}else{"RETAIL (HW ONLY)".into()}),"BACK".into()]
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
        let footer=match self.phase { Phase::Settings => if self.settings_status.is_empty() {"APPLY & SAVE TO KEEP CHANGES"}else{self.settings_status}, Phase::DisplaySettings => "INTERNAL SIZE EXPERIMENTAL - RESTART REQUIRED", Phase::AudioSettings => "AUDIO SWITCH ON RESTART - VOLUME LIVE AFTER SAVE", Phase::Name => "TYPE A NAME - BACKSPACE TO EDIT", Phase::Difficulty => "ORIGINAL CAMPAIGN WITH SELECTED DIFFICULTY", Phase::LaunchPending => "ORIGINAL MENUS AVAILABLE IF TRANSITION IS UNSAFE", Phase::Loading => "WAITING FOR GAME PRESENTATION", _ => "PLAY USES ORIGINAL GAME INITIALIZATION" };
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

#[cfg(test)]
mod tests {
    use super::*;
    fn binding()->Binding {Binding{hwnd:4,root:8,start:true,exit:true}}
    fn enter(f:&mut Frontend)->Effect {f.key(40,true,false);f.key(40,false,false)}
    #[test]
    fn frontend_load_hands_off_to_retail_start_without_new_game_request() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        f.key(82,true,false);
        assert_eq!(enter(&mut f),Effect::None);
        f.selected=3;
        assert_eq!(enter(&mut f),Effect::Command{hwnd:4,id:START});
        assert!(!f.visible());
        assert_eq!(enter(&mut f),Effect::None);
    }
    #[test]
    fn frontend_save_request_and_loading_are_one_shot() {
        assert!(!nonuniform_frame(&[0,255,0,255,0,255,0,255]));
        assert!(nonuniform_frame(&[0,255,0,255,1,255,0,255]));
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        f.phase=Phase::Saves;
        f.saves=vec![LoadGame::new("as").unwrap()];
        f.selected=1;
        let request=f.saves[0];
        assert_eq!(request.guest_path(),b"SavedGames\\as\0");
        assert_eq!(enter(&mut f),Effect::Load{hwnd:4,request});
        assert_eq!(enter(&mut f),Effect::None);
        f.begin_loading();
        f.observe(None);
        assert!(f.visible());
        assert_eq!(enter(&mut f),Effect::None);
        f.finish_launch();
        assert!(!f.visible());
    }
    #[test]
    fn frontend_save_enumeration_excludes_bad_entries() {
        use std::fs;
        let root=std::env::temp_dir().join(format!("recoil-menu-saves-{}",std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir=root.join("savedgames");
        fs::create_dir(&dir).unwrap();
        for name in ["as","Bravo","BRAVO","bad:name"] {fs::write(dir.join(name),b"x").unwrap();}
        fs::write(dir.join("empty"),b"").unwrap();
        fs::create_dir(dir.join("folder")).unwrap();
        #[cfg(unix)] std::os::unix::fs::symlink(dir.join("as"),dir.join("alias")).unwrap();
        assert_eq!(enumerate_saves(&root),vec![LoadGame::new("as").unwrap()]);
        assert!(LoadGame::new("../as").is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn frontend_pop_plan_requires_exact_drained_menu_stack() {
        let shell=0x004f3e70; let main=0x004edc58; let selection=0x004f32c8;
        assert_eq!(new_game_pop_count(1,0,&[shell,main]),Some(1));
        assert_eq!(new_game_pop_count(1,0,&[shell,main,selection]),Some(2));
        for stack in [&[][..], &[main][..], &[shell,selection][..], &[shell,main,0x004f3eb0][..], &[0,shell,main][..]] {
            assert_eq!(new_game_pop_count(1,0,stack),None);
        }
        assert_eq!(new_game_pop_count(0,0,&[shell,main]),None);
        assert_eq!(new_game_pop_count(1,1,&[shell,main]),None);
    }
    #[test]
    fn frontend_start_requires_live_binding_and_is_one_shot() {
        let mut f=Frontend::new(60);
        assert_eq!(enter(&mut f),Effect::None);
        f.observe(Some(binding()));
        assert!(f.visible());
        assert_eq!(f.key(40,false,false),Effect::None);
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(f.phase,Phase::Name);
        assert_eq!(enter(&mut f),Effect::None);
        f.key(81,true,false);
        assert!(matches!(enter(&mut f),Effect::Launch{hwnd:4,..}));
        assert!(f.visible());
        f.observe(Some(binding()));
        assert_eq!(enter(&mut f),Effect::None);
        f.observe(None);
        assert!(f.visible());
        f.finish_launch();
        assert_eq!(f.phase,Phase::GuestOwned); // not Playing
    }
    #[test]
    fn frontend_rejects_stale_and_disabled_commands() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        f.key(40,true,false);
        f.observe(Some(Binding{start:false,..binding()}));
        assert_eq!(f.key(40,false,false),Effect::None);
        f.observe(Some(Binding{root:9,..binding()}));
        assert_eq!(enter(&mut f),Effect::None);
        assert!(!f.visible());
    }
    #[test]
    fn frontend_settings_stage_save_reset_and_discard() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        f.selected=1;
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(enter(&mut f),Effect::None); // Display page
        assert_eq!(enter(&mut f),Effect::None); // fullscreen staged
        f.selected=2;
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(f.settings.fps,120);
        f.selected=3;
        assert_eq!(enter(&mut f),Effect::None); // hardware
        f.selected=4;
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(f.settings.internal_resolution,crate::native_resolution::RenderResolution::Wide720);
        f.key(41,true,false);
        f.selected=4;
        let draft=f.settings;
        assert_eq!(enter(&mut f),Effect::ApplySettings(draft));
        f.settings_result(false,false);
        assert_eq!(f.applied,Settings::default());
        f.settings_result(true,true);
        assert_eq!(f.applied,draft);
        f.selected=5;
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(f.settings,Settings::default());
        f.key(41,true,false);
        assert_eq!(f.settings,draft); // discard reset
        f.selected=2;
        assert_eq!(enter(&mut f),Effect::Legacy);
    }
    #[test]
    fn native_settings_atomic_file_contract() {
        let dir=std::env::temp_dir().join(format!("recoil-settings-test-{}",std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path=dir.join("settings");
        let settings=Settings{fullscreen:true,hardware:true,fps:45,audio:false,volume:35,width:1280,height:960,font:FontPreference::LiberationSans,auto_grab:false,internal_resolution:crate::native_resolution::RenderResolution::Wide720};
        settings.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(),"fullscreen\nhardware\n45\n0\n35\n1280x960\nliberation-sans\n0\n1280x720\n");
        assert!(Settings{fps:1001,..settings}.save(&path).is_err());
        assert!(Settings{hardware:false,..settings}.save(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(),settings.encode());
        Settings::default().save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(),Settings::default().encode());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(),1);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn frontend_name_and_difficulty_are_bounded_and_verified() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        enter(&mut f);
        f.key(81,true,false);
        enter(&mut f); // clear
        for _ in 0..25 { f.key(4,true,false); }
        assert_eq!(f.name[NAME_MAX],0);
        assert_eq!(&f.name[..NAME_MAX], &[b'a';NAME_MAX]);
        f.key(42,true,false);
        f.key_with_modifiers(5,true,false,1);
        assert_eq!(f.name[NAME_MAX-1],b'B');
        enter(&mut f);
        assert_eq!(f.phase,Phase::Difficulty);
        assert_eq!(Difficulty::Easy.value(),0);
        assert_eq!(Difficulty::Normal.value(),1);
        assert_eq!(Difficulty::Hard.value(),2);
        enter(&mut f);
        assert_eq!(f.difficulty,Difficulty::Hard);
        f.key(81,true,false);
        f.observe(Some(Binding{start:false,..binding()}));
        assert_eq!(enter(&mut f),Effect::None);
        f.key(41,true,false);
        assert_eq!(f.phase,Phase::Name);
    }
    #[test]
    fn frontend_mouse_requires_matched_press_and_release_and_renders_opaque() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        assert_eq!(f.click(80,170,false),Effect::None);
        f.click(80,170,true);
        assert_eq!(f.click(80,230,false),Effect::None);
        let pixels=f.render();
        assert_eq!(pixels.len(),640*480*4);
        assert!(pixels.chunks_exact(4).all(|p|p[3]==255));
        f.click(80,170,true);
        assert_eq!(f.click(80,170,false),Effect::None);
        assert_eq!(f.phase,Phase::Name);
        f.click(80,170,true); f.click(80,170,false);
        assert_eq!(f.phase,Phase::Difficulty);
        f.click(80,225,true);
        assert!(matches!(f.click(80,225,false),Effect::Launch{hwnd:4,..}));
    }
}
