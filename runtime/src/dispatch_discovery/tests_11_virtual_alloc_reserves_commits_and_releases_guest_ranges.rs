
    #[test]
    fn virtual_alloc_reserves_commits_and_releases_guest_ranges() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let virtual_alloc = identity("VirtualAlloc");
        let virtual_free = identity("VirtualFree");
        let target = |identity: &ImportIdentity| registry.target_address(identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x10000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let base = match registry
            .invoke_with_io(
                &virtual_alloc,
                target(&virtual_alloc),
                &frame(vec![0, 0x2001, 0x2000, 4]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(base) if base != 0 => base,
            other => panic!("unexpected VirtualAlloc reserve result: {other:?}"),
        };
        assert_eq!(base & 0xffff, 0);
        assert_eq!(base, 0x10000);
        assert_eq!(io.allocation_size(base).unwrap(), 0x3000);
        assert_eq!(
            crt.virtual_allocations.get(&base),
            Some(&VirtualRegion {
                reserved_size: 0x3000,
                committed_pages: BTreeSet::new(),
            })
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    target(&virtual_alloc),
                    &frame(vec![base + 0x1000, 0x1000, 0x1000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(base + 0x1000)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::from([base + 0x1000])
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    target(&virtual_alloc),
                    &frame(vec![base + 0x2000, 0x2000, 0x1000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 487);
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::from([base + 0x1000])
        );
        io.write_u32(base + 0x1000, 0xdead_beef).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    target(&virtual_free),
                    &frame(vec![base + 0x1000, 0x1000, 0x4000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::new()
        );
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    target(&virtual_free),
                    &frame(vec![base, 0x3000, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    target(&virtual_free),
                    &frame(vec![base, 0, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(crt.virtual_allocations.is_empty());
        assert_eq!(
            io.allocation_size(base).unwrap_err(),
            "unknown test allocation"
        );
    }

    #[test]
    fn virtual_alloc_aligns_reservations_and_tracks_commit_and_decommit_pages() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let virtual_alloc = identity("VirtualAlloc");
        let virtual_free = identity("VirtualFree");
        let virtual_alloc_target = registry.target_address(&virtual_alloc).unwrap();
        let virtual_free_target = registry.target_address(&virtual_free).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x50000],
            allocations: BTreeMap::new(),
            next_allocation: 0x10010,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };

        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    virtual_alloc_target,
                    &frame(vec![0, 0x2001, 0x2000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0x20000)
        );
        let base = 0x20000u32;
        assert_eq!(base & 0xffff, 0);
        assert_eq!(io.allocation_size(base).unwrap(), 0x3000);
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::new()
        );
        for offset in [0x1000, 0x2000] {
            assert_eq!(
                registry
                    .invoke_with_io(
                        &virtual_alloc,
                        virtual_alloc_target,
                        &frame(vec![base + offset, 0x1000, 0x1000, 4]),
                        &mut crt,
                        &mut io,
                    )
                    .unwrap(),
                ProviderReturn::U32(base + offset)
            );
        }
        let both = BTreeSet::from([base + 0x1000, base + 0x2000]);
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            both
        );
        io.write_u32(base + 0x1000, 0x1122_3344).unwrap();
        io.write_u32(base + 0x2000, 0x5566_7788).unwrap();

        // An unaligned two-byte range crossing a page boundary decommits both
        // pages that contain bytes in the requested range.
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![base + 0x1fff, 2, 0x4000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::new()
        );
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(io.read_u32(base + 0x2000).unwrap(), 0);

        // Recommit pages and verify the decommitted contents stay zero.
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    virtual_alloc_target,
                    &frame(vec![base + 0x1000, 0x2000, 0x1000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(base + 0x1000)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            both
        );
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(io.read_u32(base + 0x2000).unwrap(), 0);

        // A zero-size decommit at the reservation base decommits the whole
        // reservation, including every currently committed page.
        io.write_u32(base + 0x1000, 0x1122_3344).unwrap();
        io.write_u32(base + 0x2000, 0x5566_7788).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![base, 0, 0x4000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(crt
            .virtual_allocations
            .get(&base)
            .unwrap()
            .committed_pages
            .is_empty());
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(io.read_u32(base + 0x2000).unwrap(), 0);

        // A reserve+commit allocation also receives a 64 KiB aligned base and commits each page.
        let second = match registry
            .invoke_with_io(
                &virtual_alloc,
                virtual_alloc_target,
                &frame(vec![0, 0x100, 0x3000, 4]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(pointer) => pointer,
            other => panic!("unexpected reserve+commit result: {other:?}"),
        };
        assert_eq!(second, 0x30000);
        assert_eq!(second & 0xffff, 0);
        assert_eq!(io.allocation_size(second).unwrap(), 0x1000);
        assert_eq!(
            crt.virtual_allocations
                .get(&second)
                .unwrap()
                .committed_pages,
            BTreeSet::from([second])
        );

        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![second, 0x1000, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
        assert!(crt.virtual_allocations.contains_key(&second));
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![second, 0, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(!crt.virtual_allocations.contains_key(&second));
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![base, 0, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(crt.virtual_allocations.is_empty());
    }

    #[test]
    fn cinepak_crt_imports_and_process_heap_are_bounded(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_codec_crt(&mut registry).unwrap();
        let mut crt=CrtState::default();
        crt.modules.insert("ntdll.dll".into(),0x7000);
        let mut io=WritableTestIo{bytes:vec![0;0x800],allocations:BTreeMap::new(),next_allocation:0x1000};
        let wide:Vec<u8>="NTDLL.DLL".encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        io.write_bytes(0x100,&wide).unwrap();
        io.write_bytes(0x200,b"%Id\0").unwrap();
        io.write_u32(0x300,12345).unwrap();
        io.write_bytes(0x400,&[0xaa;8]).unwrap();
        let mut call=|module:&str,name:&str,args:Vec<u32>|{
            let identity=ImportIdentity::new(module,ImportSymbol::Name(name.into()));
            let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args};
            registry.invoke_with_io(&identity,registry.target_address(&identity).unwrap(),&frame,&mut crt,&mut io).unwrap()
        };
        assert_eq!(call("kernel32.dll","GetModuleHandleW",vec![0x100]),ProviderReturn::U32(0x7000));
        let heap=match call("kernel32.dll","GetProcessHeap",vec![]){ProviderReturn::U32(h)=>h,_=>panic!("heap result")};
        assert_ne!(heap,0);
        assert_eq!(call("kernel32.dll","GetProcessHeap",vec![]),ProviderReturn::U32(heap));
        assert_eq!(call("kernel32.dll","HeapDestroy",vec![heap]),ProviderReturn::U32(0));
        assert_eq!(call("ucrtbase.dll","__stdio_common_vsprintf",vec![6,0,0x400,4,0x200,0,0x300]),ProviderReturn::U32(5));
        assert_eq!(call("ntdll.dll","_vsnprintf",vec![0x410,4,0x200,0x300]),ProviderReturn::U32(u32::MAX));
        assert_eq!(call("ucrtbase.dll","__stdio_common_vsprintf",vec![0,0,0x420,4,0x200,0,0x300]),ProviderReturn::U32(u32::MAX));
        drop(call);
        assert_eq!(io.read_bytes(0x400,8).unwrap(),[b'1',b'2',b'3',0,0xaa,0xaa,0xaa,0xaa]);
        assert_eq!(io.read_bytes(0x410,4).unwrap(),b"1234");
        assert!(crt.heaps.contains_key(&heap));
    }

    #[test]
    fn environment_string_blocks_are_double_nul_and_freed_once() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let empty_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        for (get_name, free_name, width) in [
            ("GetEnvironmentStrings", "FreeEnvironmentStringsA", 2usize),
            ("GetEnvironmentStringsW", "FreeEnvironmentStringsW", 4usize),
        ] {
            let get = identity(get_name);
            let free = identity(free_name);
            let get_target = registry.target_address(&get).unwrap();
            let free_target = registry.target_address(&free).unwrap();
            let pointer = match registry
                .invoke_with_io(&get, get_target, &empty_frame, &mut crt, &mut io)
                .unwrap()
            {
                ProviderReturn::U32(pointer) if pointer != 0 => pointer,
                other => panic!("unexpected {get_name} result: {other:?}"),
            };
            assert_eq!(io.read_bytes(pointer, width).unwrap(), vec![0u8; width]);
            let free_frame = GuestCallFrame {
                arguments: vec![pointer],
                ..empty_frame.clone()
            };
            assert_eq!(
                registry
                    .invoke_with_io(&free, free_target, &free_frame, &mut crt, &mut io)
                    .unwrap(),
                ProviderReturn::U32(1)
            );
            assert_eq!(
                registry
                    .invoke_with_io(&free, free_target, &free_frame, &mut crt, &mut io)
                    .unwrap(),
                ProviderReturn::U32(0)
            );
            assert_eq!(crt.last_error, 6);
        }
        assert!(crt.environment_blocks.is_empty());
        assert!(io.allocations.is_empty());
    }
