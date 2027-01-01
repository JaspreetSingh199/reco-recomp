
    #[test]
    fn mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();

        let expected = [
            (
                "KERNEL32.dll",
                "SetErrorMode",
                InternalProvider::KernelSetErrorMode,
            ),
            (
                "KERNEL32.dll",
                "GetVersion",
                InternalProvider::KernelGetVersion,
            ),
            (
                "KERNEL32.dll",
                "GetCPInfo",
                InternalProvider::KernelGetCPInfo,
            ),
            ("KERNEL32.dll", "GetOEMCP", InternalProvider::KernelGetOEMCP),
            (
                "KERNEL32.dll",
                "GetProcessVersion",
                InternalProvider::KernelGetProcessVersion,
            ),
            (
                "KERNEL32.dll",
                "GetCurrentThread",
                InternalProvider::KernelGetCurrentThread,
            ),
            (
                "KERNEL32.dll",
                "GetModuleFileNameA",
                InternalProvider::KernelGetModuleFileNameA,
            ),
            (
                "KERNEL32.dll",
                "GetSystemDirectoryA",
                InternalProvider::KernelGetSystemDirectoryA,
            ),
            (
                "KERNEL32.dll",
                "LoadLibraryA",
                InternalProvider::KernelLoadLibraryA,
            ),
            (
                "KERNEL32.dll",
                "InitializeCriticalSection",
                InternalProvider::KernelInitializeCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "EnterCriticalSection",
                InternalProvider::KernelEnterCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "LeaveCriticalSection",
                InternalProvider::KernelLeaveCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "DeleteCriticalSection",
                InternalProvider::KernelDeleteCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "LocalAlloc",
                InternalProvider::KernelLocalAlloc,
            ),
            (
                "KERNEL32.dll",
                "LocalFree",
                InternalProvider::KernelLocalFree,
            ),
            ("KERNEL32.dll", "TlsAlloc", InternalProvider::KernelTlsAlloc),
            (
                "KERNEL32.dll",
                "TlsGetValue",
                InternalProvider::KernelTlsGetValue,
            ),
            (
                "KERNEL32.dll",
                "TlsSetValue",
                InternalProvider::KernelTlsSetValue,
            ),
            ("KERNEL32.dll", "TlsFree", InternalProvider::KernelTlsFree),
            ("KERNEL32.dll", "lstrcatA", InternalProvider::KernelLstrcatA),
            ("KERNEL32.dll", "lstrcpyA", InternalProvider::CrtStrcpy),
            (
                "KERNEL32.dll",
                "FindResourceA",
                InternalProvider::KernelFindResourceA,
            ),
            (
                "KERNEL32.dll",
                "GetCurrentThreadId",
                InternalProvider::KernelGetCurrentThreadId,
            ),
            ("MSVCRT.dll", "_EH_prolog", InternalProvider::CrtEhProlog),
            ("MSVCRT.dll", "_mbsrchr", InternalProvider::CrtMbsRchr),
            ("MSVCRT.dll", "_strdup", InternalProvider::CrtStrdup),
            ("MSVCRT.dll", "_initterm", InternalProvider::CrtInitTerm),
            ("MSVCRT.dll", "__dllonexit", InternalProvider::CrtDllonexit),
            ("MSVCRT.dll", "malloc", InternalProvider::CrtMalloc),
            ("MSVCRT.dll", "free", InternalProvider::CrtFree),
            ("MSVCRT.dll", "memcmp", InternalProvider::CrtMemcmp),
            (
                "GDI32.dll",
                "GetDeviceCaps",
                InternalProvider::GdiGetDeviceCaps,
            ),
            (
                "USER32.dll",
                "LoadStringA",
                InternalProvider::UserLoadStringA,
            ),
            (
                "USER32.dll",
                "RegisterWindowMessageA",
                InternalProvider::UserRegisterWindowMessageA,
            ),
            (
                "USER32.dll",
                "GetSysColor",
                InternalProvider::UserGetSysColor,
            ),
            (
                "USER32.dll",
                "GetSysColorBrush",
                InternalProvider::UserGetSysColorBrush,
            ),
            (
                "USER32.dll",
                "RegisterClipboardFormatA",
                InternalProvider::UserRegisterClipboardFormatA,
            ),
            ("USER32.dll", "GetDC", InternalProvider::UserGetDC),
            ("USER32.dll", "ReleaseDC", InternalProvider::UserReleaseDC),
            (
                "USER32.dll",
                "GetSystemMetrics",
                InternalProvider::UserGetSystemMetrics,
            ),
            (
                "USER32.dll",
                "LoadCursorA",
                InternalProvider::UserLoadCursorA,
            ),
            (
                "USER32.dll",
                "GetCursorPos",
                InternalProvider::UserGetCursorPos,
            ),
            (
                "USER32.dll",
                "SetWindowsHookExA",
                InternalProvider::UserSetWindowsHookExA,
            ),
        ];

        for (module, symbol, implementation) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(symbol.into()));
            let registration = registry
                .registration(&identity)
                .unwrap_or_else(|| panic!("missing MFC startup provider: {module}!{symbol}"));
            assert_eq!(
                registration.implementation, implementation,
                "wrong MFC startup provider for {module}!{symbol}"
            );
        }
    }

    struct WritableTestIo {
        bytes: Vec<u8>,
        allocations: BTreeMap<u32, u32>,
        next_allocation: u32,
    }

    impl GuestIo for WritableTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let bytes = self.read_bytes(address, 4)?;
            Ok(u32::from_le_bytes(
                bytes.try_into().expect("four-byte read"),
            ))
        }

        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }

        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let start = address as usize;
            let end = start
                .checked_add(bytes.len())
                .ok_or_else(|| "test write overflow".to_string())?;
            let destination = self
                .bytes
                .get_mut(start..end)
                .ok_or_else(|| "test write outside fixture".to_string())?;
            destination.copy_from_slice(bytes);
            Ok(())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let start = address as usize;
            let end = start
                .checked_add(length)
                .ok_or_else(|| "test read overflow".to_string())?;
            self.bytes
                .get(start..end)
                .map(|bytes| bytes.to_vec())
                .ok_or_else(|| "test read outside fixture".into())
        }

        fn allocate(&mut self, size: u32) -> Result<u32, String> {
            self.allocate_aligned(size, 8)
        }

        fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String> {
            if alignment == 0 || !alignment.is_power_of_two() {
                return Err(format!("invalid test allocation alignment {alignment:#x}"));
            }
            let size = size.max(1);
            let mask = alignment - 1;
            let address = self
                .next_allocation
                .checked_add(mask)
                .map(|value| value & !mask)
                .ok_or_else(|| "test allocation alignment overflow".to_string())?;
            let end = address
                .checked_add(size)
                .ok_or_else(|| "test allocation overflow".to_string())?;
            if end as usize > self.bytes.len() {
                self.bytes.resize(end as usize, 0);
            }
            self.allocations.insert(address, size);
            self.next_allocation = end
                .checked_add(0x10)
                .ok_or_else(|| "test allocation cursor overflow".to_string())?;
            Ok(address)
        }

        fn free(&mut self, address: u32) -> Result<(), String> {
            self.allocations
                .remove(&address)
                .map(|_| ())
                .ok_or_else(|| "free of unknown test allocation".into())
        }

        fn allocation_size(&self, address: u32) -> Result<u32, String> {
            self.allocations
                .get(&address)
                .copied()
                .ok_or_else(|| "unknown test allocation".into())
        }
    }

    #[test]
    fn wsprintf_a_formats_mfc_window_class_with_cdecl_varargs() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new("USER32.dll", ImportSymbol::Name("wsprintfA".into()));
        let target = registry.target_address(&identity).unwrap();
        assert_eq!(
            registry
                .resolve_iat_target(&identity, target)
                .unwrap()
                .convention,
            CallingConvention::Cdecl { argument_count: 2 }
        );
        let mut io = WritableTestIo {
            bytes: vec![0; 0x100],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x40, b"Afx:%x:%x\0").unwrap();
        io.write_u32(0x28, 0x0040_0000).unwrap();
        io.write_u32(0x2c, 0x83).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x5f40_9d18,
            ecx: 0,
            argument_base: 0x20,
            arguments: vec![0x60, 0x40],
        };

        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
                .unwrap(),
            ProviderReturn::U32(13)
        );
        assert_eq!(io.read_bytes(0x60, 14).unwrap(), b"Afx:400000:83\0");
    }

    #[test]
    fn live_cursor_and_nested_guest_hitboxes_use_the_same_screen_origin() {
        let mut crt=CrtState::default();
        crt.window_rect.insert(1,(-30,50,610,530));
        crt.window_rect.insert(2,(20,10,220,110));
        crt.window_rect.insert(3,(5,7,45,27));
        crt.window_rect.insert(4,(200,250,300,350));
        crt.window_style.insert(2,0x4000_0000);
        crt.window_style.insert(3,0x4000_0000);
        crt.window_style.insert(4,0x8000_0000);
        crt.window_parent.insert(2,1);
        crt.window_parent.insert(3,2);
        crt.window_parent.insert(4,1); // owned popup, not a child
        assert_eq!(window_screen_origin(&crt,3),Some((-5,67)));
        assert_eq!(window_screen_origin(&crt,4),Some((200,250)));
        update_live_client_cursor(&mut crt,1,(26,20));
        assert_eq!(crt.cursor_position,(-4,70));
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io=WritableTestIo { bytes:vec![0;0x200],allocations:BTreeMap::new(),next_allocation:0x1000 };
        for (name,args,expected) in [
            ("GetCursorPos",vec![0x100],vec![-4,70]),
            ("ScreenToClient",vec![3,0x100],vec![1,3]),
            ("ClientToScreen",vec![3,0x100],vec![-4,70]),
            ("GetWindowRect",vec![3,0x100],vec![-5,67,35,87]),
            ("GetClientRect",vec![3,0x100],vec![0,0,40,20]),
        ] {
            let identity=ImportIdentity::new("USER32.dll",ImportSymbol::Name(name.into()));
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame {return_address:0x00401000,ecx:0,argument_base:0,arguments:args};
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(1));
            let bytes=expected.into_iter().flat_map(i32::to_le_bytes).collect::<Vec<_>>();
            assert_eq!(io.read_bytes(0x100,bytes.len()).unwrap(),bytes);
        }
        crt.window_parent.insert(2,3);
        assert_eq!(window_screen_origin(&crt,3),None);
        crt.window_parent.remove(&2);
        assert_eq!(window_screen_origin(&crt,3),None);
    }

    #[test]
    fn set_cursor_pos_updates_position_returned_by_get_cursor_pos() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let set_identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetCursorPos".into()));
        let get_identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetCursorPos".into()));
        let set_target = registry.target_address(&set_identity).unwrap();
        let get_target = registry.target_address(&get_identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let set_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![640, 360],
        };

        assert_eq!(
            registry
                .invoke_with_io(&set_identity, set_target, &set_frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(crt.cursor_position, (640, 360));

        let get_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x100],
        };
        assert_eq!(
            registry
                .invoke_with_io(&get_identity, get_target, &get_frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            io.read_bytes(0x100, 8).unwrap(),
            [640i32.to_le_bytes(), 360i32.to_le_bytes()].concat()
        );
    }

    #[test]
    fn mfc42_get_module_state_returns_stable_initialized_guest_storage() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_mfc42(&mut registry).unwrap();
        let identity = ImportIdentity::new("MFC42.dll", ImportSymbol::Ordinal(1168));
        let target = registry.target_address(&identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };

        let first = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        let ProviderReturn::GuestPointer(state) = first else {
            panic!("AfxGetModuleState must return a guest pointer");
        };
        assert_eq!(io.read_u32(state + 0x04).unwrap(), 0);
        assert_eq!(io.read_u32(state + 0x08).unwrap(), 0);
        assert_eq!(io.read_u32(state + 0x0c).unwrap(), 0);
        assert_eq!(io.read_u32(state + 0x14).unwrap(), 1);
        assert_eq!(io.read_u32(state + 0x38).unwrap(), 1);
        assert_eq!(io.read_u32(state + 0x1040).unwrap(), 0x421);
        assert_eq!(io.allocation_size(state).unwrap(), 0x1100);

        let second = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(second, ProviderReturn::GuestPointer(state));
        assert_eq!(crt.mfc_base_module_state, Some(state));
    }

    #[test]
    fn get_system_directory_a_writes_windows_system_path_and_reports_required_size() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetSystemDirectoryA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let buffer = 0x100u32;
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![buffer, 64],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(19));
        assert_eq!(
            io.read_bytes(buffer, 20).unwrap(),
            b"C:\\Windows\\System32\0"
        );

        let short_frame = GuestCallFrame {
            arguments: vec![buffer, 4],
            ..frame
        };
        let result = registry
            .invoke_with_io(
                &identity,
                target,
                &short_frame,
                &mut CrtState::default(),
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(20));
    }
