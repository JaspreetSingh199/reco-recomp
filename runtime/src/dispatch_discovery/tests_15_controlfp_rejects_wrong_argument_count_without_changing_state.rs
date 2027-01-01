
    #[test]
    fn controlfp_rejects_wrong_argument_count_without_changing_state() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_controlfp".into()));
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x10000],
        };
        assert!(matches!(
            registry.invoke(&identity, 0x7ffe_0010, &frame, &mut crt),
            Err(DispatchError::ArgumentCount {
                expected: 2,
                actual: 1
            })
        ));
        assert_eq!(crt.fp_control_word, 0x0009_001f);
    }

    #[test]
    fn rejects_duplicate_guest_targets_and_zero_provider_addresses() {
        let mut registry = registry();
        let duplicate = ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0000),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        };
        assert!(registry.register_internal(identity(), duplicate).is_err());
        let zero = ProviderRegistration {
            address: GuestFunctionAddress(0),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        };
        assert!(registry
            .register_internal(
                ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("other".into())),
                zero
            )
            .is_err());
    }

    #[test]
    fn user32_existing_instance_restore_and_foreground_path() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.window_visible.insert(hwnd, true);
        crt.window_minimized.insert(hwnd, true);

        let make_frame = |args: Vec<u32>| GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: args,
        };
        let iconic = ImportIdentity::new("USER32.dll", ImportSymbol::Name("IsIconic".into()));
        assert_eq!(
            registry.invoke(&iconic, 0x7ffe_0628, &make_frame(vec![hwnd]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );

        let show = ImportIdentity::new("USER32.dll", ImportSymbol::Name("ShowWindow".into()));
        assert_eq!(
            registry.invoke(&show, 0x7ffe_02ec, &make_frame(vec![hwnd, 9]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&iconic, 0x7ffe_0628, &make_frame(vec![hwnd]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );

        let set_foreground = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("SetForegroundWindow".into()),
        );
        assert_eq!(
            registry.invoke(
                &set_foreground,
                0x7ffe_0614,
                &make_frame(vec![hwnd]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(1))
        );
        let get_foreground = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("GetForegroundWindow".into()),
        );
        assert_eq!(
            registry.invoke(&get_foreground, 0x7ffe_0610, &make_frame(vec![]), &mut crt),
            Ok(ProviderReturn::U32(hwnd))
        );
    }

    #[test]
    fn user32_defwindowproc_and_window_long_common_paths() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let defproc =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("DefWindowProcA".into()));
        let make_frame = |args: Vec<u32>| GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: args,
        };
        assert_eq!(
            registry.invoke(
                &defproc,
                0x7ffe_0254,
                &make_frame(vec![0, 0x81, 0, 0]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(
                &defproc,
                0x7ffe_0254,
                &make_frame(vec![0, 1, 0, 0]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0))
        );
        let set_long =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetWindowLongA".into()));
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0);
        assert_eq!(
            registry.invoke(
                &set_long,
                0x7ffe_025c,
                &make_frame(vec![hwnd, (-4i32) as u32, 0x5f40_219d]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(
            registry.invoke(
                &set_long,
                0x7ffe_025c,
                &make_frame(vec![hwnd, (-4i32) as u32, 0x1234]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0x5f40_219d))
        );
    }

    #[test]
    fn codec_window_long_control_id_matches_dialog_lookup() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let parent = 0x7000_0000;
        let child = 0x7000_0004;
        crt.window_proc.insert(parent, 0x0040_1000);
        crt.window_proc.insert(child, 0x0040_2000);
        crt.window_parent.insert(child, parent);
        crt.window_id.insert(child, 101);
        let call = |crt: &mut CrtState, name: &str, address: u32, args: Vec<u32>| {
            registry.invoke(
                &ImportIdentity::new("USER32.dll", ImportSymbol::Name(name.into())),
                address,
                &GuestCallFrame { return_address: 0x1000, ecx: 0, argument_base: 0, arguments: args },
                crt,
            )
        };
        let id = (-12i32) as u32;
        assert_eq!(call(&mut crt, "GetWindowLongA", 0x7ffe_0260, vec![child, id]), Ok(ProviderReturn::U32(101)));
        assert_eq!(call(&mut crt, "SetWindowLongA", 0x7ffe_025c, vec![child, id, 202]), Ok(ProviderReturn::U32(101)));
        assert_eq!(call(&mut crt, "GetDlgCtrlID", 0x7ffe_0604, vec![child]), Ok(ProviderReturn::U32(202)));
        assert_eq!(call(&mut crt, "GetDlgItem", 0x7ffe_0600, vec![parent, 101]), Ok(ProviderReturn::U32(0)));
        assert_eq!(call(&mut crt, "GetDlgItem", 0x7ffe_0600, vec![parent, 202]), Ok(ProviderReturn::U32(child)));
        let stale = 0x7000_0008;
        assert_eq!(call(&mut crt, "SetWindowLongA", 0x7ffe_025c, vec![stale, (-4i32) as u32, 0x0040_3000]), Ok(ProviderReturn::U32(0)));
        assert_eq!(crt.last_error, 1400);
        assert!(!crt.window_proc.contains_key(&stale));
        assert_eq!(call(&mut crt, "GetWindowLongA", 0x7ffe_0260, vec![stale, id]), Ok(ProviderReturn::U32(0)));
        assert_eq!(crt.last_error, 1400);
    }

    #[test]
    fn menu_object_model_preserves_relationships_and_checked_state() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let root = 0x7200_0000u32;
        let submenu = 0x7200_0004u32;
        let hwnd = 0x7000_0000u32;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.menus.insert(
            submenu,
            Menu {
                items: vec![MenuItem {
                    id: 1000,
                    flags: 0,
                    submenu: None,
                    text: "Child".into(),
                }],
            },
        );
        crt.menus.insert(
            root,
            Menu {
                items: vec![
                    MenuItem {
                        id: 100,
                        flags: 0,
                        submenu: Some(submenu),
                        text: "Game".into(),
                    },
                    MenuItem {
                        id: 200,
                        flags: 0,
                        submenu: None,
                        text: "Exit".into(),
                    },
                ],
            },
        );
        let frame = |args: Vec<u32>| GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: args,
        };
        let get_sub = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSubMenu".into()));
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 0]), &mut crt),
            Ok(ProviderReturn::U32(submenu))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 1]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
        let check = ImportIdentity::new("USER32.dll", ImportSymbol::Name("CheckMenuItem".into()));
        assert_eq!(
            registry.invoke(
                &check,
                0x7ffe_02ac,
                &frame(vec![submenu, 1000, 8]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(
            registry.invoke(
                &check,
                0x7ffe_02ac,
                &frame(vec![submenu, 1000, 0]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(8))
        );
        assert_eq!(
            registry.invoke(&check, 0x7ffe_02ac, &frame(vec![submenu, 999, 8]), &mut crt),
            Ok(ProviderReturn::U32(u32::MAX))
        );
        let set_menu = ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetMenu".into()));
        assert_eq!(
            registry.invoke(&set_menu, 0x7ffe_027c, &frame(vec![hwnd, root]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&set_menu, 0x7ffe_027c, &frame(vec![0xdead, root]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(
            registry.invoke(&set_menu, 0x7ffe_027c, &frame(vec![hwnd, 0xdead]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
        let remove = ImportIdentity::new("USER32.dll", ImportSymbol::Name("RemoveMenu".into()));
        assert_eq!(
            registry.invoke(&remove, 0x7ffe_0280, &frame(vec![root, 100, 0]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 0]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
    }

    #[test]
    fn remove_menu_by_position_shifts_later_submenu_indices_without_destroying_handles() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let root = 0x7200_0100;
        let game = 0x7200_0104;
        let campaigns = 0x7200_0108;
        let options = 0x7200_010c;
        let help = 0x7200_0110;
        for handle in [game, campaigns, options, help] {
            crt.menus.insert(handle, Menu { items: Vec::new() });
        }
        crt.menus.insert(
            root,
            Menu {
                items: vec![
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(game),
                        text: "Game".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(campaigns),
                        text: "Campaigns".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(options),
                        text: "Options".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(help),
                        text: "Help".into(),
                    },
                ],
            },
        );
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_3040,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let remove = ImportIdentity::new("USER32.dll", ImportSymbol::Name("RemoveMenu".into()));
        let get_sub = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSubMenu".into()));

        assert_eq!(
            registry.invoke(
                &remove,
                0x7ffe_0280,
                &frame(vec![root, 1, MF_BYPOSITION]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 1]), &mut crt),
            Ok(ProviderReturn::U32(options))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 2]), &mut crt),
            Ok(ProviderReturn::U32(help))
        );
        assert!(crt.menus.contains_key(&campaigns));
    }
