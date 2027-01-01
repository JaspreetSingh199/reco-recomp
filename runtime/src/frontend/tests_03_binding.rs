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
        let settings=Settings{fullscreen:true,hardware:true,fps:45,audio:false,volume:35,width:1280,height:960,font:FontPreference::LiberationSans,auto_grab:false};
        settings.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(),"fullscreen\nhardware\n45\n0\n35\n1280x960\nliberation-sans\n0\n");
        assert!(Settings{fps:1001,..settings}.save(&path).is_err());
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
