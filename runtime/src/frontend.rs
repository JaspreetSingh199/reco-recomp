//! Host-owned frontend navigation. No guest addresses, writes or synthetic
//! mission-completion events: the bridge only dispatches a live menu command.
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
    Campaign,
    StartRequested,
    GuestOwned,
    Legacy,
    ExitRequested,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    Command { hwnd: u32, id: u32 },
    SetFps(u32),
    Fullscreen,
    Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Difficulty { Easy, Normal, Hard }
impl Difficulty {
    fn next(self) -> Self { match self { Self::Easy => Self::Normal, Self::Normal => Self::Hard, Self::Hard => Self::Easy } }
    fn label(self) -> &'static str { match self { Self::Easy => "EASY", Self::Normal => "NORMAL", Self::Hard => "HARD" } }
}

pub(crate) struct Frontend {
    phase: Phase,
    binding: Option<Binding>,
    selected: usize,
    fps: u32,
    campaign: u8,
    difficulty: Difficulty,
    enter_down: bool,
    mouse_down: Option<usize>,
}

impl Frontend {
    pub fn new(fps: u32) -> Self {
        Self { phase: Phase::AwaitingMenu, binding: None, selected: 0, fps, campaign: 1, difficulty: Difficulty::Normal,
            enter_down: false, mouse_down: None }
    }
    pub fn visible(&self) -> bool {
        matches!(self.phase, Phase::Home | Phase::Settings | Phase::Campaign)
    }
    pub fn observe(&mut self, binding: Option<Binding>) {
        // A disappeared menu is NOT evidence of a loaded mission.
        if self.visible() && (binding.is_none() ||
            self.binding.map(|b| (b.hwnd,b.root)) != binding.map(|b| (b.hwnd,b.root))) {
            self.phase = Phase::GuestOwned;
            self.cancel_input();
        } else if self.phase == Phase::AwaitingMenu && binding.is_some_and(|b| b.start) {
            self.phase = Phase::Home;
            self.selected = 0;
            self.cancel_input();
        } else if self.phase == Phase::StartRequested && binding.is_none() {
            self.phase = Phase::GuestOwned;
        }
        self.binding = binding;
    }
    pub fn cancel_input(&mut self) {
        self.enter_down = false;
        self.mouse_down = None;
    }
    fn count(&self) -> usize {
        match self.phase { Phase::Home | Phase::Campaign => 4, Phase::Settings => 3, _ => 0 }
    }
    fn enabled(&self, index: usize) -> bool {
        match (self.phase,index) {
            (Phase::Home,0) | (Phase::Campaign,2) => self.binding.is_some_and(|b| b.start),
            (Phase::Home,3) => self.binding.is_some_and(|b| b.exit),
            (Phase::Home,1 | 2) | (Phase::Campaign,0 | 1 | 3) | (Phase::Settings,0..=2) => true,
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
            (Phase::Home,0) => { self.change_screen(Phase::Campaign); Effect::None }
            (Phase::Campaign,0) => { self.campaign = self.campaign % 6 + 1; Effect::None }
            (Phase::Campaign,1) => { self.difficulty = self.difficulty.next(); Effect::None }
            (Phase::Campaign,3) => { self.change_screen(Phase::Home); Effect::None }
            (Phase::Campaign,2) => {
                // Selection remains host-side until a verified graphical transition exists.
                // Only the existing Start command is legal here.
                eprintln!("FRONTEND campaign_draft={} difficulty_draft={} applied=false", self.campaign, self.difficulty.label());
                let b=self.binding.unwrap();
                self.change_screen(Phase::StartRequested);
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
        if !self.visible() {return Effect::None;}
        match (scan,down,repeat) {
            (82,true,false)=>self.move_selection(-1),
            (81,true,false)=>self.move_selection(1),
            (40|88,true,false)=>self.enter_down=true,
            (40|88,false,_) if self.enter_down=>{
                self.enter_down=false; return self.activate();
            }
            (41,true,false) if matches!(self.phase, Phase::Settings | Phase::Campaign)=>self.change_screen(Phase::Home),
            _=>{}
        }
        Effect::None
    }
    fn hit(&self,x:i32,y:i32)->Option<usize> {
        let i=(y-160).div_euclid(54);
        if (54..586).contains(&x) && i>=0 && (i as usize)<self.count() &&
            (y-160).rem_euclid(54)<46 {Some(i as usize)} else {None}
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
        text(&mut frame,54,84,match self.phase { Phase::Settings => "SESSION SETTINGS", Phase::Campaign => "CAMPAIGN SETUP (DRAFT)", _ => "NATIVE FRONTEND" },2,[178,192,166,255]);
        let labels=if self.phase==Phase::Settings {
            vec![format!("FPS LIMIT: {}",if self.fps==0 {"UNCAPPED".into()} else {self.fps.to_string()}),
                "TOGGLE FULLSCREEN".into(),"BACK".into()]
        } else if self.phase==Phase::Campaign {
            vec![format!("CAMPAIGN: {}",self.campaign),format!("DIFFICULTY: {}",self.difficulty.label()),"CONTINUE ORIGINAL FLOW".into(),"BACK".into()]
        } else {
            vec!["START GAME".into(),"SETTINGS".into(),"ORIGINAL MENU".into(),"EXIT GAME".into()]
        };
        for (i,label) in labels.iter().enumerate() {
            let y=160+54*i as i32;
            let enabled=self.enabled(i);
            let selected=enabled && self.selected==i;
            fill(&mut frame,54,y,532,46,if selected {[80,90,34,255]} else {[42,35,26,255]});
            if selected {fill(&mut frame,54,y,5,46,[174,176,39,255]);}
            text(&mut frame,74,y+15,label,2,if enabled {[232,232,232,255]} else {[97,97,97,255]});
        }
        let footer=match self.phase { Phase::Settings => "CHANGES APPLY TO THIS SESSION", Phase::Campaign => "DRAFT ONLY - CHOOSE AGAIN IN GAME", _ => "START USES ORIGINAL CAMPAIGN FLOW" };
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
    fn frontend_start_requires_live_binding_and_is_one_shot() {
        let mut f=Frontend::new(60);
        assert_eq!(enter(&mut f),Effect::None);
        f.observe(Some(binding()));
        assert!(f.visible());
        assert_eq!(f.key(40,false,false),Effect::None);
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(f.phase,Phase::Campaign);
        f.key(81,true,false); f.key(81,true,false);
        assert_eq!(enter(&mut f),Effect::Command{hwnd:4,id:START});
        assert!(!f.visible());
        f.observe(Some(binding()));
        assert_eq!(enter(&mut f),Effect::None);
        f.observe(None);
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
    fn frontend_campaign_draft_never_dispatches_unverified_commands() {
        let mut f=Frontend::new(60);
        f.observe(Some(binding()));
        assert_eq!(enter(&mut f),Effect::None);
        for _ in 0..6 { assert_eq!(enter(&mut f),Effect::None); }
        assert_eq!(f.campaign,1);
        f.key(81,true,false);
        assert_eq!(enter(&mut f),Effect::None);
        assert_eq!(f.difficulty,Difficulty::Hard);
        f.key(81,true,false);
        f.observe(Some(Binding{start:false,..binding()}));
        assert_eq!(enter(&mut f),Effect::None);
        f.key(41,true,false);
        assert_eq!(f.phase,Phase::Home);
        assert_eq!(f.difficulty,Difficulty::Hard);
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
        assert_eq!(f.phase,Phase::Campaign);
        f.click(80,275,true);
        assert_eq!(f.click(80,275,false),Effect::Command{hwnd:4,id:START});
    }
}
