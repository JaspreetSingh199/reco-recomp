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
    SetFps(u32),
    Fullscreen,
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

pub(crate) struct Frontend {
    phase: Phase,
    binding: Option<Binding>,
    selected: usize,
    fps: u32,
    name: [u8; NAME_MAX + 1],
    difficulty: Difficulty,
    enter_down: bool,
    mouse_down: Option<usize>,
}

impl Frontend {
    pub fn new(fps: u32) -> Self {
        let mut name = [0; NAME_MAX + 1];
        name[..6].copy_from_slice(b"Recoil");
        Self { phase: Phase::AwaitingMenu, binding: None, selected: 0, fps, name, difficulty: Difficulty::Normal,
            enter_down: false, mouse_down: None }
    }
    pub fn visible(&self) -> bool {
        matches!(self.phase, Phase::Home | Phase::Settings | Phase::Name | Phase::Difficulty | Phase::LaunchPending)
    }
    pub fn observe(&mut self, binding: Option<Binding>) {
        // A disappeared menu is NOT evidence of a loaded mission.
        if self.visible() && self.phase != Phase::LaunchPending && (binding.is_none() ||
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
    pub(crate) fn finish_launch(&mut self) { self.change_screen(Phase::GuestOwned); }
    pub fn cancel_input(&mut self) {
        self.enter_down = false;
        self.mouse_down = None;
    }
    fn count(&self) -> usize {
        match self.phase { Phase::Home => 5, Phase::Difficulty => 4, Phase::Settings | Phase::Name => 3, _ => 0 }
    }
    fn enabled(&self, index: usize) -> bool {
        match (self.phase,index) {
            (Phase::Home,0 | 4) | (Phase::Difficulty,1) => self.binding.is_some_and(|b| b.start),
            (Phase::Name,0) => self.name[0] != 0,
            (Phase::Home,3) => self.binding.is_some_and(|b| b.exit),
            (Phase::Home,1 | 2) | (Phase::Difficulty,0 | 2 | 3) | (Phase::Name,1 | 2) | (Phase::Settings,0..=2) => true,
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
                self.change_screen(Phase::LaunchPending);
                Effect::Launch {hwnd:b.hwnd,request}
            }
            (Phase::Home,4) => {
                let b=self.binding.unwrap();
                self.change_screen(Phase::Legacy);
                Effect::Command {hwnd:b.hwnd,id:START}
            }
            (Phase::Home,1) => {self.change_screen(Phase::Settings); Effect::None}
            (Phase::Home,2) => {self.change_screen(Phase::Legacy); Effect::Legacy}
            (Phase::Home,3) => {
                let b=self.binding.unwrap();
                self.change_screen(Phase::ExitRequested);
                Effect::Command {hwnd:b.hwnd,id:EXIT}
            }
            (Phase::Settings,0) => {
                self.fps=match self.fps { 0=>30,30=>60,60=>120,120=>144,144=>0,_=>60 };
                Effect::SetFps(self.fps)
            }
            (Phase::Settings,1) => Effect::Fullscreen,
            (Phase::Settings,2) => {self.change_screen(Phase::Home); Effect::None}
            _=>Effect::None,
        }
    }
    pub fn key(&mut self, scan:i32, down:bool, repeat:bool) -> Effect {
        self.key_with_modifiers(scan, down, repeat, 0)
    }
    pub fn key_with_modifiers(&mut self, scan:i32, down:bool, repeat:bool, modifiers:i32) -> Effect {
        if !self.visible() || self.phase == Phase::LaunchPending {return Effect::None;}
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
            (82,true,false)=>self.move_selection(-1),
            (81,true,false)=>self.move_selection(1),
            (40|88,true,false)=>self.enter_down=true,
            (40|88,false,_) if self.enter_down=>{
                self.enter_down=false; return self.activate();
            }
            (41,true,false) if matches!(self.phase, Phase::Settings | Phase::Name)=>self.change_screen(Phase::Home),
            (41,true,false) if self.phase==Phase::Difficulty=>self.change_screen(Phase::Name),
            _=>{}
        }
        Effect::None
    }
    fn hit(&self,x:i32,y:i32)->Option<usize> {
        let step=if self.phase==Phase::Home {48} else {54};
        let i=(y-160).div_euclid(step);
        if (54..586).contains(&x) && i>=0 && (i as usize)<self.count() &&
            (y-160).rem_euclid(step)<46 {Some(i as usize)} else {None}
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
        text(&mut frame,54,84,match self.phase { Phase::Settings => "SESSION SETTINGS", Phase::Name => "PLAYER NAME", Phase::Difficulty => "DIFFICULTY", Phase::LaunchPending => "STARTING GAME", _ => "NATIVE FRONTEND" },2,[178,192,166,255]);
        let labels=if self.phase==Phase::Settings {
            vec![format!("FPS LIMIT: {}",if self.fps==0 {"UNCAPPED".into()} else {self.fps.to_string()}),
                "TOGGLE FULLSCREEN".into(),"BACK".into()]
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
            vec!["PLAY".into(),"SETTINGS".into(),"ORIGINAL MENU".into(),"EXIT GAME".into(),"LOAD GAME (RETAIL MENU)".into()]
        };
        for (i,label) in labels.iter().enumerate() {
            let y=160+(if self.phase==Phase::Home {48} else {54})*i as i32;
            let enabled=self.enabled(i);
            let selected=enabled && self.selected==i;
            fill(&mut frame,54,y,532,46,if selected {[80,90,34,255]} else {[42,35,26,255]});
            if selected {fill(&mut frame,54,y,5,46,[174,176,39,255]);}
            text(&mut frame,74,y+15,label,2,if enabled {[232,232,232,255]} else {[97,97,97,255]});
        }
        let footer=match self.phase { Phase::Settings => "CHANGES APPLY TO THIS SESSION", Phase::Name => "TYPE A NAME - BACKSPACE TO EDIT", Phase::Difficulty => "ORIGINAL CAMPAIGN WITH SELECTED DIFFICULTY", Phase::LaunchPending => "ORIGINAL MENUS AVAILABLE IF TRANSITION IS UNSAFE", _ => "PLAY USES ORIGINAL GAME INITIALIZATION" };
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
        assert_eq!(enter(&mut f),Effect::Command{hwnd:4,id:START});
        assert!(!f.visible());
        assert_eq!(enter(&mut f),Effect::None);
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
    fn frontend_settings_and_fallback_never_dispatch_guest_commands() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        f.key(81,true,false);
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(enter(&mut f),Effect::SetFps(120));
        f.key(81,true,false);
        assert_eq!(enter(&mut f),Effect::Fullscreen);
        f.key(41,true,false);
        f.key(81,true,false);
        f.key(81,true,false);
        assert_eq!(enter(&mut f),Effect::Legacy);
        f.observe(Some(binding()));
        assert!(!f.visible());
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
