    use super::*;

    #[test]
    fn parses_decimal_and_hex_wm_command_ids() {
        assert_eq!(parse_injected_command("104").unwrap(), 104);
        assert_eq!(parse_injected_command("0x68").unwrap(), 0x68);
        assert_eq!(parse_injected_command("0X9c55").unwrap(), 0x9c55);
        assert!(parse_injected_command("0").is_err());
        assert!(parse_injected_command("0x10000").is_err());
        assert!(parse_injected_command("not-a-command").is_err());
    }

    #[test]
    fn injected_command_targets_the_focused_window_root() {
        let mut crt = CrtState::default();
        crt.window_proc.insert(0x7000_0000, 0x0040_1000);
        crt.window_proc.insert(0x7000_0004, 0x0040_2000);
        crt.window_parent.insert(0x7000_0004, 0x7000_0000);
        crt.focused_window = 0x7000_0004;

        let hwnd = enqueue_injected_command(&mut crt, 0x68, None).unwrap();
        assert_eq!(hwnd, 0x7000_0000);
        assert!(crt.synthetic_command_sent);
        let message = crt.message_queue.pop_front().unwrap();
        assert_eq!(message.hwnd, hwnd);
        assert_eq!(message.message, 0x0111); // WM_COMMAND
        assert_eq!(message.wparam, 0x68);
        assert_eq!(message.lparam, 0);
    }

    #[test]
    fn injected_command_prefers_a_top_level_window_with_a_menu() {
        let mut crt = CrtState::default();
        let main = 0x7000_0000;
        let splash = 0x7000_0004;
        let child = 0x7000_0008;
        crt.window_proc.insert(main, 0x0040_1000);
        crt.window_proc.insert(splash, 0x0040_2000);
        crt.window_proc.insert(child, 0x0040_3000);
        crt.window_parent.insert(child, splash);
        crt.window_menu.insert(main, 0x7200_0000);
        crt.focused_window = child;

        let hwnd = enqueue_injected_command(&mut crt, 0x68, None).unwrap();
        assert_eq!(hwnd, main);
        assert_eq!(crt.message_queue.front().unwrap().hwnd, main);
    }

    #[test]
    fn explicit_command_window_must_be_registered() {
        let mut crt = CrtState::default();
        crt.window_proc.insert(0x7000_0000, 0x0040_1000);
        assert!(enqueue_injected_command(&mut crt, 0x68, Some(0x7000_0004)).is_err());
        assert!(!crt.synthetic_command_sent);
        assert!(crt.message_queue.is_empty());
    }
    #[test]
    fn directdraw_getcaps_preserves_size_and_reports_software_blits() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_GetCaps".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let frame = GuestCallFrame {
            arguments: vec![0, 0x200, 0x400],
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
        };
        for (ptr, size) in [(0x200, 0x17c), (0x400, 0x13c)] {
            io.write_bytes(ptr, &vec![0xff; size + 4]).unwrap();
            io.write_u32(ptr, size as u32).unwrap();
        }
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        for (ptr, size, caps) in [(0x200, 0x17c, 0), (0x400, 0x13c, 0x40)] {
            assert_eq!(io.read_u32(ptr).unwrap(), size);
            assert_eq!(io.read_u32(ptr + 4).unwrap(), caps);
            assert_eq!(
                io.read_bytes(ptr + 8, size as usize - 8).unwrap(),
                vec![0; size as usize - 8]
            );
            assert_eq!(io.read_u32(ptr + size).unwrap(), u32::MAX);
        }
        io.write_u32(0x400, 8).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DDERR_INVALIDPARAMS)
        );
    }

    #[test]
    fn releasing_directdraw_base_destroys_retained_primary_surface() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let create_identity =
            ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        let create_result = registry
            .invoke_with_io(
                &create_identity,
                create_target,
                &frame(vec![0, 0x100, 0]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(create_result, ProviderReturn::U32(DD_OK));
        let ddraw = io.read_u32(0x100).unwrap();

        io.write_u32(0x200, 108).unwrap();
        io.write_u32(0x204, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT)
            .unwrap();
        io.write_u32(0x208, 480).unwrap();
        io.write_u32(0x20c, 640).unwrap();
        io.write_u32(0x268, DDSCAPS_PRIMARYSURFACE).unwrap();
        let create_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let create_surface_target = registry.target_address(&create_surface).unwrap();
        let surface_result = registry
            .invoke_with_io(
                &create_surface,
                create_surface_target,
                &frame(vec![ddraw, 0x200, 0x300, 0]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(surface_result, ProviderReturn::U32(DD_OK));
        let surface = io.read_u32(0x300).unwrap();

        let iid_surface3: [u8; 16] = [
            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa, 0x00, 0xb8,
            0xdf, 0xbb,
        ];
        let iid_surface4: [u8; 16] = [
            0x30, 0x86, 0x2b, 0x0b, 0x35, 0xad, 0xd0, 0x11, 0x8e, 0xa6, 0x00, 0x60, 0x97, 0x97,
            0xea, 0x5b,
        ];
        io.write_bytes(0x400, &iid_surface3).unwrap();
        io.write_bytes(0x410, &iid_surface4).unwrap();
        let query_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_0".into()),
        );
        let query_target = registry.target_address(&query_identity).unwrap();
        let mut queried = Vec::new();
        for output in [0x500, 0x504] {
            let iid_pointer = if output == 0x500 { 0x400 } else { 0x410 };
            let result = registry
                .invoke_with_io(
                    &query_identity,
                    query_target,
                    &frame(vec![surface, iid_pointer, output]),
                    &mut crt,
                    &mut io,
                )
                .unwrap();
            assert_eq!(result, ProviderReturn::U32(DD_OK));
            let interface = io.read_u32(output).unwrap();
            assert_ne!(interface, surface);
            queried.push(interface);
        }
        assert_ne!(queried[0], queried[1]);

        let release_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_2".into()),
        );
        let release_surface_target = registry.target_address(&release_surface).unwrap();
        let result = registry
            .invoke_with_io(
                &release_surface,
                release_surface_target,
                &frame(vec![surface]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        assert_eq!(crt.ddraw.primary, surface);
        assert_eq!(crt.ddraw.surfaces.len(), 1);

        let release_ddraw = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_Release".into()),
        );
        let release_ddraw_target = registry.target_address(&release_ddraw).unwrap();
        let result = registry
            .invoke_with_io(
                &release_ddraw,
                release_ddraw_target,
                &frame(vec![ddraw]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        assert_eq!(crt.ddraw.primary, 0);
        assert!(crt.ddraw.surfaces.is_empty());
        assert!(crt.ddraw.surface_interfaces.is_empty());
        for interface in queried {
            assert!(!io.allocations.contains_key(&interface));
        }
    }

    #[test]
    fn clipper_create_sethwnd_and_surface_attachment_follow_interface_reference_counts() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let create_identity =
            ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_identity,
                    create_target,
                    &frame(vec![0, 0x100, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let ddraw = io.read_u32(0x100).unwrap();

        let create_clipper = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw2_CreateClipper".into()),
        );
        let create_clipper_target = registry.target_address(&create_clipper).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_clipper,
                    create_clipper_target,
                    &frame(vec![ddraw, 0, 0x300, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let clipper = io.read_u32(0x300).unwrap();
        assert!(crt.ddraw.clippers.contains_key(&clipper));
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 1);

        let clipper_method = |index: usize| {
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawClipper_{index}")),
            )
        };
        let invoke_clipper = |registry: &GuestCallRegistry,
                              crt: &mut CrtState,
                              io: &mut DdrawTestIo,
                              index: usize,
                              arguments: Vec<u32>| {
            let identity = clipper_method(index);
            let target = registry.target_address(&identity).unwrap();
            registry
                .invoke_with_io(&identity, target, &frame(arguments), crt, io)
                .unwrap()
        };

        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 4, vec![clipper, 0x400]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x400).unwrap(), 0);
        assert_eq!(
            invoke_clipper(
                &registry,
                &mut crt,
                &mut io,
                8,
                vec![clipper, 0, 0x7000_0034]
            ),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 4, vec![clipper, 0x400]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x400).unwrap(), 0x7000_0034);
        assert_eq!(
            invoke_clipper(
                &registry,
                &mut crt,
                &mut io,
                8,
                vec![clipper, 1, 0x7000_0034]
            ),
            ProviderReturn::U32(DDERR_INVALIDPARAMS)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 7, vec![clipper, 0, 0]),
            ProviderReturn::U32(DDERR_CLIPPERISUSINGHWND)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 5, vec![clipper, ddraw, 0]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 5, vec![clipper, ddraw, 0]),
            ProviderReturn::U32(DDERR_ALREADYINITIALIZED)
        );

        let iid_clipper: [u8; 16] = [
            0x85, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b,
            0xe5, 0x60,
        ];
        io.write_bytes(0x500, &iid_clipper).unwrap();
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 0, vec![clipper, 0x500, 0x510]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x510).unwrap(), clipper);
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 2);
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 0, vec![clipper, 0x520, 0x530]),
            ProviderReturn::U32(0x8000_4002)
        );
        assert_eq!(io.read_u32(0x530).unwrap(), 0);

        // Retain one reference through surface SetClipper so releasing the
        // caller's clipper does not free the attached clipper storage.
        io.write_u32(0x600, 108).unwrap();
        io.write_u32(0x604, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT)
            .unwrap();
        io.write_u32(0x608, 480).unwrap();
        io.write_u32(0x60c, 640).unwrap();
        io.write_u32(0x668, DDSCAPS_PRIMARYSURFACE).unwrap();
        let create_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let create_surface_target = registry.target_address(&create_surface).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_surface,
                    create_surface_target,
                    &frame(vec![ddraw, 0x600, 0x700, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let surface = io.read_u32(0x700).unwrap();
        let surface_method = |index: usize| {
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")),
            )
        };
        let invoke_surface = |registry: &GuestCallRegistry,
                              crt: &mut CrtState,
                              io: &mut DdrawTestIo,
                              index: usize,
                              arguments: Vec<u32>| {
            let identity = surface_method(index);
            let target = registry.target_address(&identity).unwrap();
            registry
                .invoke_with_io(&identity, target, &frame(arguments), crt, io)
                .unwrap()
        };
        assert_eq!(
            invoke_surface(&registry, &mut crt, &mut io, 28, vec![surface, clipper]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 3);
        assert_eq!(
            invoke_surface(&registry, &mut crt, &mut io, 15, vec![surface, 0x400]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x400).unwrap(), clipper);
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 4);

        for _ in 0..3 {
            invoke_clipper(&registry, &mut crt, &mut io, 2, vec![clipper]);
        }
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 1);
        assert!(crt.ddraw.clippers.contains_key(&clipper));

        let release_ddraw = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_Release".into()),
        );
        let release_ddraw_target = registry.target_address(&release_ddraw).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_ddraw,
                    release_ddraw_target,
                    &frame(vec![ddraw]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert!(crt.ddraw.clippers.is_empty());
        assert!(!io.allocations.contains_key(&clipper));
    }
