    use super::*;

    #[test]
    fn absolute_pointer_leaving_canvas_invalidates_guest_cursor(){
        let mut crt=CrtState::default();
        assert_eq!(publish_mapped_pointer(&mut crt,0,60,70,true),(60,70));
        assert_eq!(crt.cursor_position,(60,70));
        assert_eq!(publish_mapped_pointer(&mut crt,0,60,70,false),(-1,-1));
        assert_eq!(crt.cursor_position,(-1,-1));
        assert_eq!(publish_mapped_pointer(&mut crt,0,12,34,true),(12,34));
        assert_eq!(crt.cursor_position,(12,34));
    }

    #[test]
    fn legacy_menu_dpi_rows_match_hitboxes_and_replace_sibling_path() {
        let mut crt=CrtState::default();
        let item=|id,submenu,text:&str|MenuItem{id,flags:0,submenu,text:text.into()};
        crt.menus.insert(1,dispatch::Menu{items:vec![item(0,Some(2),"&Game"),item(0,Some(3),"A&&B")]});
        crt.menus.insert(2,dispatch::Menu{items:vec![item(0,Some(4),"&Options"),item(0,Some(5),"&Other")]});
        crt.menus.insert(4,dispatch::Menu{items:vec![item(100,None,"&Start")]});
        crt.menus.insert(5,dispatch::Menu{items:vec![item(101,None,"&Quit")]});
        crt.retail_ui_scale=200;
        let rows=menu_rows(&crt,1,&[2,4],1920,1080);
        assert_eq!(rows.len(),5);
        assert_eq!((rows[0].rect.x,rows[0].rect.y,rows[0].rect.w,rows[0].rect.h),(16,0,104,48));
        assert_eq!(rows[1].rect.x,120);
        assert_eq!(rows[1].rect.w,88); // literal escaped ampersand occupies a cell
        assert!(rows[0].rect.contains(119,47));
        assert!(!rows[0].rect.contains(120,47));
        assert_eq!(rows[2].rect.y,48);
        assert_eq!(rows[4].depth,2);
        assert_eq!(rows[4].rect.y,48);
        assert!(rows[4].rect.x>=rows[2].rect.x+rows[2].rect.w);
        // Disable an ancestor while its popup is open: its descendants
        // must disappear from both rendering and reverse-order hit testing.
        crt.menus.get_mut(&2).unwrap().items[0].flags=1;
        assert_eq!(menu_rows(&crt,1,&[2,4],1920,1080).len(),4);
        crt.menus.get_mut(&1).unwrap().items[0].flags=2;
        assert_eq!(menu_rows(&crt,1,&[2,4],1920,1080).len(),2);
        crt.menus.get_mut(&1).unwrap().items[0].flags=0;
        crt.menus.get_mut(&2).unwrap().items[0].flags=0;
        let original=menu_rows(&crt,1,&[2],1024,768);
        assert_eq!((original[0].rect.x,original[0].rect.w,original[0].rect.h),(8,52,24));
        let mut path=vec![2,4];
        select_menu_path(&mut path,1,5);
        assert_eq!(path,vec![2,5]);
        select_menu_path(&mut path,1,5);
        assert_eq!(path,vec![2]);
        select_menu_path(&mut path,0,3);
        assert_eq!(path,vec![3]);
        select_menu_path(&mut path,0,3);
        assert!(path.is_empty());
    }

    #[test]
    fn frontend_binding_checks_live_window_and_enabled_ancestors() {
        use crate::dispatch::Menu;
        let mut crt=CrtState::default();
        let hwnd=10;
        let root=20;
        let popup=30;
        crt.window_proc.insert(hwnd,0x401000);
        crt.window_visible.insert(hwnd,true);
        crt.window_menu.insert(hwnd,root);
        crt.menus.insert(root,Menu{items:vec![MenuItem{id:u32::MAX,flags:0x10,submenu:Some(popup),text:"&Game".into()}]});
        crt.menus.insert(popup,Menu{items:vec![
            MenuItem{id:frontend::START,flags:0,submenu:None,text:"&Start".into()},
            MenuItem{id:frontend::EXIT,flags:0,submenu:None,text:"E&xit".into()},
        ]});
        assert_eq!(frontend_binding(&crt,hwnd,root),Some(Binding{hwnd,root,start:true,exit:true}));
        assert_eq!(frontend_binding(&crt,hwnd+1,root),None);
        crt.menus.get_mut(&popup).unwrap().items[0].flags=1;
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
        crt.menus.get_mut(&popup).unwrap().items[0].flags=0;
        crt.menus.get_mut(&root).unwrap().items[0].flags|=2;
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
        crt.menus.get_mut(&root).unwrap().items[0].flags=0x10;
        crt.window_enabled.insert(hwnd,false);
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
        crt.window_enabled.insert(hwnd,true);
        crt.window_menu.remove(&hwnd);
        assert_eq!(frontend_binding(&crt,hwnd,root),None);
    }

    #[test]
    fn live_timer_coalesces_missed_ticks_without_deadline_drift() {
        let start=Instant::now();
        let period=Duration::from_millis(10);
        let due=start+period;
        assert_eq!(next_timer_deadline(due,period,start),due);
        assert_eq!(next_timer_deadline(due,period,due),start+period*2);
        assert_eq!(next_timer_deadline(due,period,start+Duration::from_millis(13)),start+period*2);
        assert_eq!(next_timer_deadline(due,period,start+Duration::from_millis(99)),start+period*10);
        assert_eq!(next_timer_deadline(due,period,start+Duration::from_secs(100)),start+Duration::from_secs(100)+period);
    }

    #[test]
    fn live_fps_pacer_caps_and_recovers_without_catchup() {
        let now = Instant::now();
        let period = Duration::from_nanos(16_666_667);
        let mut pace = FramePacer::new(60);
        assert_eq!(pace.reserve(now), None);
        assert_eq!(pace.reserve(now), Some(now + period));
        assert_eq!(pace.reserve(now + period), Some(now + period * 2));
        let late = now + Duration::from_secs(10);
        assert_eq!(pace.reserve(late), None);
        assert_eq!(pace.reserve(late), Some(late + period));
        let mut refresh = FramePacer::new(30);
        assert!(refresh.due(now));
        assert!(!refresh.due(now + Duration::from_millis(33)));
        assert!(refresh.due(now + Duration::from_nanos(33_333_334)));
        let mut uncapped = FramePacer::new(0);
        assert_eq!(uncapped.reserve(now), None);
        assert!(uncapped.due(now));
        assert!(uncapped.due(now));
        for valid in ["0", "30", "60", "1000"] { assert!(parse_fps(valid).is_ok()); }
        for invalid in ["", "-1", "1.5", "1001", "fast"] { assert!(parse_fps(invalid).is_err()); }
    }

    #[test]
    fn live_input_aspect_fit_matches_direct_presentation() {
        let map=|x:i32,y:i32,ww:i32,wh:i32,sw:i32,sh:i32,fw:i32,fh:i32| {
            let (mut x,mut y)=(x,y);
            let valid=unsafe {recoil_window_map_coords(&mut x,&mut y,ww,wh,sw,sh,fw,fh)};
            (valid!=0).then_some((x,y))
        };
        assert_eq!(map(320,240,640,480,640,480,640,480),Some((320,240)));
        assert_eq!(map(960,540,1920,1080,1920,1080,640,480),Some((320,240)));
        assert_eq!(map(239,540,1920,1080,1920,1080,640,480),None);
        assert_eq!(map(240,0,1920,1080,1920,1080,640,480),Some((0,0)));
        assert_eq!(map(1679,1079,1920,1080,1920,1080,640,480),Some((639,479)));
        assert_eq!(map(1680,540,1920,1080,1920,1080,640,480),None);
        assert_eq!(map(480,270,960,540,1920,1080,640,480),Some((320,240)));
        assert_eq!(map(512,384,1024,768,1024,768,1920,1080),Some((960,540)));
        assert_eq!(map(512,95,1024,768,1024,768,1920,1080),None);
        assert_eq!(map(0,0,0,0,0,0,640,480),None);
    }

    #[test]
    fn live_input_focus_release_drops_stale_presses_but_keeps_releases() {
        let mut input=Input::default();
        input.key(0x1e,true,1);
        let _=input.keyboard_data(16,1,false);
        input.key(0x1e,false,2);
        input.key(0x2a,true,3);
        input.button(0,true);
        input.motion=[7,8,120];
        input.release(4);
        assert_eq!(input.keys,[0;256]);
        let queued=input.keyboard_data(16,10,false);
        assert_eq!(queued.len(),32);
        assert_eq!(&queued[..8],&[0x1e,0,0,0,0,0,0,0]);
        assert_eq!(&queued[16..24],&[0x2a,0,0,0,0,0,0,0]);
        let mut mouse=[0;16];
        input.mouse_state(&mut mouse);
        assert_eq!(mouse,[0;16]);
        input.key(0x1e,true,5);
        assert_eq!(input.keyboard_data(16,1,false)[4],0x80);
    }

    #[test]
    fn live_input_buffers_keys_and_preserves_fast_mouse_clicks() {
        let mut input = Input::default();
        let (up, vk) = key_codes(82).unwrap();
        assert_eq!((up, vk), (0xc8, 0x26));
        input.key(up, true, 10);
        input.key(up, true, 11);
        input.key(up, false, 12);
        let press = input.keyboard_data(16, 1, true);
        assert_eq!(press, input.keyboard_data(16, 1, false));
        assert_eq!(&press[..8], &[0xc8, 0, 0, 0, 0x80, 0, 0, 0]);
        let release = input.keyboard_data(20, 8, false);
        assert_eq!(release.len(), 20);
        assert_eq!(&release[..8], &[0xc8, 0, 0, 0, 0, 0, 0, 0]);
        input.motion = [-3, 5, 120];
        input.button(0, true);
        input.button(0, false);
        let mut state = [0; 16];
        input.mouse_state(&mut state);
        assert_eq!(&state[..4], &(-3i32).to_le_bytes());
        assert_eq!(state[12], 0x80);
        input.mouse_state(&mut state);
        assert_eq!(state, [0; 16]);
    }
