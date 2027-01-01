
    #[test]
    fn get_full_path_name_a_reports_capacity_and_returns_file_part() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetFullPathNameA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x20, b"zbd/m1/../interp.zbd\0").unwrap();
        let mut crt = CrtState::default();
        let mut frame = GuestCallFrame {
            return_address: 0x7801_db18,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x20, 0, 0x100, 0x40],
        };
        let expected = b"C:\\Recoil\\zbd\\interp.zbd\0";
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(expected.len() as u32)
        );
        assert_eq!(io.read_u32(0x100).unwrap(), 0);

        frame.arguments[1] = expected.len() as u32;
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(expected.len() as u32 - 1)
        );
        assert_eq!(io.read_bytes(0x100, expected.len()).unwrap(), expected);
        assert_eq!(io.read_u32(0x40).unwrap(), 0x100 + 14);
        assert_eq!(
            full_guest_path(b"D:foo", b"C:\\Recoil"),
            Some(b"D:\\foo".to_vec())
        );
        assert_eq!(
            full_guest_path(b"\\..\\zbd", b"C:\\Recoil"),
            Some(b"C:\\zbd".to_vec())
        );
    }

    #[test]
    fn get_current_directory_a_uses_guest_module_parent_and_reports_required_size() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetCurrentDirectoryA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let buffer = 0x100u32;
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let mut crt = CrtState::default();
        crt.main_module_base = 0x0040_0000;
        crt.module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![64, buffer],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(9));
        assert_eq!(io.read_bytes(buffer, 10).unwrap(), b"C:\\Recoil\0");

        let short_frame = GuestCallFrame {
            arguments: vec![4, buffer],
            ..frame
        };
        let result = registry
            .invoke_with_io(&identity, target, &short_frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(10));

        let null_frame = GuestCallFrame {
            arguments: vec![64, 0],
            ..frame
        };
        let result = registry
            .invoke_with_io(&identity, target, &null_frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(10));
    }

    #[test]
    fn dllonexit_appends_callback_and_grows_guest_table() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let old_begin = io.allocate(0x10).unwrap();
        for (index, callback) in [0x0040_1234, 0x0040_5678, 0x0040_9abc, 0x0040_def0]
            .into_iter()
            .enumerate()
        {
            io.write_u32(old_begin + (index as u32 * 4), callback)
                .unwrap();
        }
        let begin_pointer = 0x40;
        let end_pointer = 0x44;
        io.write_u32(begin_pointer, old_begin).unwrap();
        io.write_u32(end_pointer, old_begin + 0x10).unwrap();
        let callback = 0x0040_7890;
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![callback, begin_pointer, end_pointer],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(callback));
        let new_begin = io.read_u32(begin_pointer).unwrap();
        let new_end = io.read_u32(end_pointer).unwrap();
        assert_ne!(new_begin, old_begin);
        assert_eq!(new_end, new_begin + 0x14);
        assert_eq!(io.read_u32(new_begin).unwrap(), 0x0040_1234);
        assert_eq!(io.read_u32(new_begin + 4).unwrap(), 0x0040_5678);
        assert_eq!(io.read_u32(new_begin + 8).unwrap(), 0x0040_9abc);
        assert_eq!(io.read_u32(new_begin + 12).unwrap(), 0x0040_def0);
        assert_eq!(io.read_u32(new_begin + 16).unwrap(), callback);
        assert_eq!(io.allocation_size(new_begin).unwrap(), 0x20);
        assert!(io.allocation_size(old_begin).is_err());
    }

    #[test]
    fn dllonexit_appends_to_preallocated_mfc_dll_table() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let malloc_identity =
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("malloc".into()));
        let dllonexit_identity =
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let malloc_target = registry.target_address(&malloc_identity).unwrap();
        let dllonexit_target = registry.target_address(&dllonexit_identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };

        // Retail MFC42's CRT attach helper calls malloc(0x80), stores the
        // returned base in both globals, then invokes _initterm callbacks.
        let mut crt = CrtState::default();
        let malloc_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x80],
        };
        let table = registry
            .invoke_with_io(
                &malloc_identity,
                malloc_target,
                &malloc_frame,
                &mut crt,
                &mut io,
            )
            .unwrap();
        let table = match table {
            ProviderReturn::U32(pointer) => pointer,
            other => panic!("malloc returned unexpected value: {other:?}"),
        };

        let begin_pointer = 0x40;
        let end_pointer = 0x44;
        io.write_u32(begin_pointer, table).unwrap();
        io.write_u32(end_pointer, table).unwrap();
        let callback = 0x0040_7890;
        let dllonexit_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![callback, begin_pointer, end_pointer],
        };

        let result = registry
            .invoke_with_io(
                &dllonexit_identity,
                dllonexit_target,
                &dllonexit_frame,
                &mut crt,
                &mut io,
            )
            .unwrap();

        assert_eq!(result, ProviderReturn::U32(callback));
        assert_eq!(io.read_u32(begin_pointer).unwrap(), table);
        assert_eq!(io.read_u32(end_pointer).unwrap(), table + 4);
        assert_eq!(io.read_u32(table).unwrap(), callback);
        assert_eq!(io.allocation_size(table).unwrap(), 0x80);
    }

    #[test]
    fn dllonexit_initializes_null_table_before_appending_callback() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let begin_pointer = 0x40;
        let end_pointer = 0x44;
        io.write_u32(begin_pointer, 0).unwrap();
        io.write_u32(end_pointer, 0).unwrap();
        let callback = 0x0040_7890;
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![callback, begin_pointer, end_pointer],
        };

        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
            .unwrap();

        assert_eq!(result, ProviderReturn::U32(callback));
        let begin = io.read_u32(begin_pointer).unwrap();
        let end = io.read_u32(end_pointer).unwrap();
        assert_ne!(begin, 0);
        assert_eq!(end, begin + 4);
        assert_eq!(io.read_u32(begin).unwrap(), callback);
        assert_eq!(io.allocation_size(begin).unwrap(), 0x10);
    }

    #[test]
    fn dllonexit_rejects_half_initialized_table_without_mutating_pointers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let target = registry.target_address(&identity).unwrap();

        for (begin, end) in [(0, 0x1000), (0x1000, 0)] {
            let mut io = WritableTestIo {
                bytes: vec![0; 0x200],
                allocations: BTreeMap::new(),
                next_allocation: 0x1000,
            };
            io.write_u32(0x40, begin).unwrap();
            io.write_u32(0x44, end).unwrap();
            let frame = GuestCallFrame {
                return_address: 0x0040_1000,
                ecx: 0,
                argument_base: 0,
                arguments: vec![0x0040_7890, 0x40, 0x44],
            };

            let result = registry
                .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
                .unwrap();

            assert_eq!(result, ProviderReturn::U32(0));
            assert_eq!(io.read_u32(0x40).unwrap(), begin);
            assert_eq!(io.read_u32(0x44).unwrap(), end);
            assert!(io.allocations.is_empty());
        }
    }

    #[test]
    fn mfc_codepage_and_process_version_providers_match_retail_expectations() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let cp_info = ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetCPInfo".into()));
        let cp_target = registry.target_address(&cp_info).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![437, 0x80],
        };
        let result = registry
            .invoke_with_io(
                &cp_info,
                cp_target,
                &frame,
                &mut CrtState::default(),
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(1));
        let info = io.read_bytes(0x80, 20).unwrap();
        assert_eq!(u32::from_le_bytes(info[..4].try_into().unwrap()), 1);
        assert_eq!(&info[4..6], &[b'?', 0]);
        assert!(info[6..].iter().all(|byte| *byte == 0));

        let oem = ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetOEMCP".into()));
        let oem_frame = GuestCallFrame {
            arguments: Vec::new(),
            ..frame.clone()
        };
        assert_eq!(
            registry
                .invoke(
                    &oem,
                    registry.target_address(&oem).unwrap(),
                    &oem_frame,
                    &mut CrtState::default()
                )
                .unwrap(),
            ProviderReturn::U32(437)
        );

        let process_version = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetProcessVersion".into()),
        );
        let version_frame = GuestCallFrame {
            arguments: vec![0],
            ..frame
        };
        assert_eq!(
            registry
                .invoke(
                    &process_version,
                    registry.target_address(&process_version).unwrap(),
                    &version_frame,
                    &mut CrtState::default(),
                )
                .unwrap(),
            ProviderReturn::U32(0x0004_0000)
        );
    }

    #[test]
    fn kernel_heap_providers_allocate_free_and_destroy_guest_memory() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let heap_create = identity("HeapCreate");
        let heap_alloc = identity("HeapAlloc");
        let heap_realloc = identity("HeapReAlloc");
        let heap_free = identity("HeapFree");
        let heap_destroy = identity("HeapDestroy");
        let target = |identity: &ImportIdentity| registry.target_address(identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let heap = match registry
            .invoke_with_io(
                &heap_create,
                target(&heap_create),
                &frame(vec![0, 0x1000, 0]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(heap) if heap != 0 => heap,
            other => panic!("unexpected HeapCreate result: {other:?}"),
        };
        let pointer = match registry
            .invoke_with_io(
                &heap_alloc,
                target(&heap_alloc),
                &frame(vec![heap, 0, 0x20]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(pointer) if pointer != 0 => pointer,
            other => panic!("unexpected HeapAlloc result: {other:?}"),
        };
        assert_eq!(io.allocation_size(pointer).unwrap(), 0x20);
        io.write_bytes(pointer, &[0xa5; 0x20]).unwrap();
        let realloc = |flags, input, size, crt: &mut CrtState, io: &mut WritableTestIo| {
            registry
                .invoke_with_io(
                    &heap_realloc,
                    target(&heap_realloc),
                    &frame(vec![heap, flags, input, size]),
                    crt,
                    io,
                )
                .unwrap()
        };
        assert_eq!(
            realloc(0x10, pointer, 0x40, &mut crt, &mut io),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.allocation_size(pointer).unwrap(), 0x20);
        let replacement = match realloc(0x8, pointer, 0x40, &mut crt, &mut io) {
            ProviderReturn::U32(new) if new != 0 && new != pointer => new,
            other => panic!("unexpected HeapReAlloc result: {other:?}"),
        };
        assert!(io.allocation_size(pointer).is_err());
        assert_eq!(io.read_bytes(replacement, 0x20).unwrap(), [0xa5; 0x20]);
        assert_eq!(io.read_bytes(replacement + 0x20, 0x20).unwrap(), [0; 0x20]);
        let pointer = replacement;
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_free,
                    target(&heap_free),
                    &frame(vec![heap, 0, pointer]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_free,
                    target(&heap_free),
                    &frame(vec![heap, 0, pointer]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_destroy,
                    target(&heap_destroy),
                    &frame(vec![heap]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_alloc,
                    target(&heap_alloc),
                    &frame(vec![heap, 0, 8]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 6);
    }
