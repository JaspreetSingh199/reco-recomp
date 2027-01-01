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
}
impl Default for Settings {
    fn default() -> Self {
        Self { fullscreen:false, hardware:false, fps:60, audio:true, volume:100,
            width:640, height:480, font:FontPreference::Auto, auto_grab:true }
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
        }
    }
    fn encode(self) -> String {
        format!("{}\n{}\n{}\n{}\n{}\n{}x{}\n{}\n{}\n",
            if self.fullscreen {"fullscreen"} else {"windowed"},
            if self.hardware {"hardware"} else {"software"}, self.fps,
            u8::from(self.audio),self.volume,self.width,self.height,self.font.token(),u8::from(self.auto_grab))
    }
    fn valid(self) -> bool {
        self.fps<=1000 && self.volume<=100 && (320..=7680).contains(&self.width) && (240..=4320).contains(&self.height)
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
