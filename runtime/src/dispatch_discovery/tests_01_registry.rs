    use super::injected_command_tests::DdrawTestIo;
    use super::*;

    fn registry() -> GuestCallRegistry {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        registry
    }

    fn identity() -> ImportIdentity {
        ImportIdentity::new("MSVCRT.DLL", ImportSymbol::Name("__set_app_type".into()))
    }

    #[cfg(feature = "d3d2-prototype")]
    #[test]
    fn directdraw_rgb565_fast_path_matches_mask_expansion() {
        let mut raw: Vec<_> = (0..=u16::MAX).flat_map(u16::to_le_bytes).collect();
        let pitch = raw.len() + 2;
        raw.extend_from_slice(&[0xff; 2]);
        raw.extend_from_within(..);
        let mut output = vec![0; 2 * 65536 * 4];
        rgb565_to_bgra(&raw, pitch, 65536, &mut output);
        for (index, pixel) in output.chunks_exact(4).enumerate() {
            let word = (index as u16) as u32;
            assert_eq!(pixel, &[
                ddraw_unpack_channel(word, 0x001f),
                ddraw_unpack_channel(word, 0x07e0),
                ddraw_unpack_channel(word, 0xf800),
                255,
            ]);
        }
    }

    #[cfg(feature = "d3d2-prototype")]
    #[test]
    fn d3d2_registered_slots_match_adapter_abi() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let adapter = crate::d3d2::GuestAdapter::new(D3D2_PROVIDER_BASES).unwrap();
        assert!(registry.next_trap_address >= 0x7ffe_1600);
        assert!(D3D2_PROVIDER_BASES.iter().all(|&base| (0x7ffe_1100..0x7ffe_1600).contains(&base)));
        for (kind,base) in [crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,
            crate::d3d2::ObjectKind::Texture,crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material].into_iter().zip(D3D2_PROVIDER_BASES) {
            for (slot,&count) in kind.argument_counts().iter().enumerate() {
                let address=base+slot as u32*4;
                let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_D3D2_{kind:?}_{slot}")));
                let registration=registry.resolve_iat_target(&identity,address).unwrap();
                assert_eq!(registration.convention.argument_count(),usize::from(count));
                assert_eq!(adapter.decode_provider(address),Some((kind,slot,u32::from(count)*4)));
            }
        }
    }

    #[test]
    fn bootstrap_provider_registries_have_disjoint_addresses() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_msvcp50(&mut registry).unwrap();
        register_bootstrap_ddraw(&mut registry).unwrap();
        register_bootstrap_advapi32(&mut registry).unwrap();
        register_bootstrap_ole32(&mut registry).unwrap();
        register_bootstrap_dsound(&mut registry).unwrap();
        register_bootstrap_mfc42(&mut registry).unwrap();
        assert!(!registry.targets.is_empty());
    }

    #[test]
    fn get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetTickCount".into()));
        let registration = registry.resolve_iat_target(&identity, 0x7ffe_0f38).unwrap();
        assert_eq!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 0 }
        );
        assert_eq!(
            registration.implementation,
            InternalProvider::KernelGetTickCount
        );
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x0040_0000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![],
        };
        let first = registry
            .invoke(&identity, 0x7ffe_0f38, &frame, &mut crt)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = registry
            .invoke(&identity, 0x7ffe_0f38, &frame, &mut crt)
            .unwrap();
        let (ProviderReturn::U32(a), ProviderReturn::U32(b)) = (first, second) else {
            panic!("unexpected return type")
        };
        assert!(b >= a);
    }

    #[test]
    fn message_box_ex_a_has_five_argument_stdcall_registration() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("MessageBoxExA".into()));
        let registration = registry.resolve_iat_target(&identity, 0x7ffe_0430).unwrap();
        assert_eq!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 5 }
        );
        assert_eq!(
            registration.implementation,
            InternalProvider::UserMessageBoxExA
        );
    }

    #[test]
    fn get_message_returns_zero_for_wm_quit_and_removes_the_record() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetMessageA".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut crt = CrtState::default();
        crt.message_queue.push_back(GuestMessage {
            hwnd: 0,
            message: 0x0012,
            wparam: 7,
            lparam: 0,
            time: 1,
            pt_x: 0,
            pt_y: 0,
        });
        let mut io = DdrawTestIo::new(0x400);
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x100, 0, 0, 0],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        assert!(crt.message_queue.is_empty());
        assert_eq!(io.read_u32(0x104).unwrap(), 0x0012);
        assert_eq!(io.read_u32(0x108).unwrap(), 7);
    }

    #[test]
    fn translate_message_posts_ascii_wm_char_for_keydown() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("TranslateMessage".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x400);
        for (offset, value) in [
            (0x100, 0x7000),
            (0x104, 0x0100),
            (0x108, 0x0041),
            (0x10c, 0x001e_0001),
            (0x110, 0),
            (0x114, 0),
            (0x118, 0),
        ] {
            io.write_u32(offset, value).unwrap();
        }
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x100],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(1));
        let message = crt.message_queue.front().unwrap();
        assert_eq!(
            (
                message.hwnd,
                message.message,
                message.wparam,
                message.lparam
            ),
            (0x7000, 0x0102, 0x0041, 0x001e_0001)
        );
    }

    #[test]
    fn native_guest_export_aliases_share_an_address_but_keep_iat_identity() {
        let mut registry = GuestCallRegistry::new();
        let first = ImportIdentity::new("MFC42.dll", ImportSymbol::Name("AfxFirst".into()));
        let second = ImportIdentity::new("MFC42.dll", ImportSymbol::Ordinal(1576));
        let address = GuestFunctionAddress(0x6200_1234);

        registry
            .register_native_guest(first.clone(), address)
            .unwrap();
        registry
            .register_native_guest(second.clone(), address)
            .unwrap();

        assert_eq!(registry.target_address(&first), Some(address.0));
        assert_eq!(registry.target_address(&second), Some(address.0));
        assert_eq!(
            registry
                .resolve_iat_target(&first, address.0)
                .unwrap()
                .implementation,
            InternalProvider::NativeGuest
        );
        assert_eq!(
            registry
                .resolve_iat_target(&second, address.0)
                .unwrap()
                .implementation,
            InternalProvider::NativeGuest
        );
        assert_eq!(registry.resolve_by_target(address).unwrap().1, first);
    }

    #[test]
    fn native_guest_data_export_aliases_share_storage_address() {
        let mut registry = GuestCallRegistry::new();
        let first = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_fmode".into()));
        let second = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__fmode".into()));

        registry.register_data(first.clone(), 0x6200_2000).unwrap();
        registry.register_data(second.clone(), 0x6200_2000).unwrap();

        assert_eq!(registry.target_address(&first), Some(0x6200_2000));
        assert_eq!(registry.target_address(&second), Some(0x6200_2000));
    }

    #[test]
    fn get_proc_address_resolves_guest_export_ordinals() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetProcAddress".into()));
        let target = registry.target_address(&identity).unwrap();
        let module = 0x6200_0000;
        let mut exports = BTreeMap::new();
        exports.insert("\0#1576".to_owned(), 0x6200_1234);
        exports.insert("AfxGetModuleState".to_owned(), 0x6200_1234);
        let mut crt = CrtState::default();
        crt.module_exports.insert(module, exports);
        let frame = |name_pointer| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![module, name_pointer],
        };

        assert_eq!(
            registry
                .invoke(&identity, target, &frame(1576), &mut crt)
                .unwrap(),
            ProviderReturn::U32(0x6200_1234)
        );
    }

    #[test]
    fn purecall_fails_closed_with_the_guest_return_site() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_purecall".into()));
        let frame = GuestCallFrame {
            return_address: 0x0044_29e2,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        let error = registry
            .invoke(&identity, 0x7ffe_040c, &frame, &mut CrtState::default())
            .unwrap_err();
        assert_eq!(
            error,
            DispatchError::PureVirtualCall {
                return_address: 0x0044_29e2,
            }
        );
    }

    #[test]
    fn recoil_initinstance_imports_have_explicit_providers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();

        let expected = [
            ("USER32.dll", "LoadIconA", InternalProvider::UserLoadIconA),
            (
                "USER32.dll",
                "LoadCursorA",
                InternalProvider::UserLoadCursorA,
            ),
            (
                "USER32.dll",
                "UnregisterClassA",
                InternalProvider::UserUnregisterClassA,
            ),
            (
                "GDI32.dll",
                "CreateSolidBrush",
                InternalProvider::GdiCreateSolidBrush,
            ),
            ("MSVCRT.dll", "sprintf", InternalProvider::CrtSprintf),
            (
                "KERNEL32.dll",
                "OutputDebugStringA",
                InternalProvider::KernelOutputDebugStringA,
            ),
            (
                "KERNEL32.dll",
                "GetLastError",
                InternalProvider::KernelGetLastError,
            ),
            (
                "KERNEL32.dll",
                "FormatMessageA",
                InternalProvider::KernelFormatMessageA,
            ),
            (
                "KERNEL32.dll",
                "LocalFree",
                InternalProvider::KernelLocalFree,
            ),
            (
                "KERNEL32.dll",
                "ExitProcess",
                InternalProvider::KernelExitProcess,
            ),
            (
                "KERNEL32.dll",
                "LoadLibraryA",
                InternalProvider::KernelLoadLibraryA,
            ),
            (
                "KERNEL32.dll",
                "GetProcAddress",
                InternalProvider::KernelGetProcAddress,
            ),
            (
                "KERNEL32.dll",
                "GetLogicalDriveStringsA",
                InternalProvider::KernelGetLogicalDriveStringsA,
            ),
            (
                "KERNEL32.dll",
                "GetDriveTypeA",
                InternalProvider::KernelGetDriveTypeA,
            ),
            ("MSVCRT.dll", "_stat", InternalProvider::CrtStat),
            ("MSVCRT.dll", "strncpy", InternalProvider::CrtStrncpy),
            (
                "USER32.dll",
                "MessageBeep",
                InternalProvider::UserMessageBeep,
            ),
            (
                "USER32.dll",
                "MessageBoxA",
                InternalProvider::UserMessageBoxA,
            ),
            (
                "KERNEL32.dll",
                "GetVersionExA",
                InternalProvider::KernelGetVersionExA,
            ),
            (
                "KERNEL32.dll",
                "LocalAlloc",
                InternalProvider::KernelLocalAlloc,
            ),
            (
                "KERNEL32.dll",
                "FreeLibrary",
                InternalProvider::KernelFreeLibrary,
            ),
            (
                "KERNEL32.dll",
                "CreateFileA",
                InternalProvider::KernelCreateFileA,
            ),
            ("KERNEL32.dll", "ReadFile", InternalProvider::KernelReadFile),
            (
                "KERNEL32.dll",
                "CloseHandle",
                InternalProvider::KernelCloseHandle,
            ),
            (
                "KERNEL32.dll",
                "SetFilePointer",
                InternalProvider::KernelSetFilePointer,
            ),
            (
                "KERNEL32.dll",
                "GetFileSize",
                InternalProvider::KernelGetFileSize,
            ),
            ("MSVCRT.dll", "_splitpath", InternalProvider::CrtSplitpath),
            ("MSVCRT.dll", "_strdup", InternalProvider::CrtStrdup),
            ("MSVCRT.dll", "strtok", InternalProvider::CrtStrtok),
            ("MSVCRT.dll", "realloc", InternalProvider::CrtRealloc),
            ("MSVCRT.dll", "malloc", InternalProvider::CrtMalloc),
            ("MSVCRT.dll", "free", InternalProvider::CrtFree),
        ];
        for (module, symbol, implementation) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(symbol.into()));
            let registration = registry.registration(&identity).unwrap_or_else(|| {
                panic!("missing Recoil InitInstance provider: {module}!{symbol}")
            });
            assert_eq!(
                registration.implementation, implementation,
                "wrong Recoil InitInstance provider for {module}!{symbol}"
            );
        }
    }

    #[test]
    fn recoil_video_and_optional_audio_imports_have_explicit_fallbacks() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_winmm(&mut registry).unwrap();
        register_bootstrap_avifil32(&mut registry).unwrap();
        register_bootstrap_msvfw32(&mut registry).unwrap();
        let expected = [
            ("WINMM.dll", "timeGetTime"),
            ("WINMM.dll", "auxGetDevCapsA"),
            ("WINMM.dll", "auxGetNumDevs"),
            ("WINMM.dll", "auxGetVolume"),
            ("WINMM.dll", "auxSetVolume"),
            ("WINMM.dll", "mciSendCommandA"),
            ("WINMM.dll", "mciGetErrorStringA"),
            ("AVIFIL32.dll", "AVIFileInit"),
            ("AVIFIL32.dll", "AVIFileExit"),
            ("AVIFIL32.dll", "AVIStreamOpenFromFileA"),
            ("AVIFIL32.dll", "AVIStreamRelease"),
            ("AVIFIL32.dll", "AVIStreamInfoA"),
            ("AVIFIL32.dll", "AVIStreamLength"),
            ("AVIFIL32.dll", "AVIStreamReadFormat"),
            ("AVIFIL32.dll", "AVIStreamRead"),
            ("MSVFW32.dll", "ICDecompress"),
            ("MSVFW32.dll", "ICLocate"),
            ("MSVFW32.dll", "ICSendMessage"),
            ("MSVFW32.dll", "ICClose"),
        ];
        for (module, name) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(name.into()));
            assert!(
                registry.registration(&identity).is_some(),
                "missing startup fallback provider for {module}!{name}"
            );
        }
    }

    fn avi_test_push_chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() & 1 == 1 {
            out.push(0);
        }
    }
