
    #[test]
    fn writable_asset_opens_are_redirected_to_runtime_filesystem() {
        let unique = format!(
            "recoil_asset_write_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let asset_root = std::env::temp_dir().join(format!("{unique}_assets"));
        let temp_root = std::env::temp_dir().join(format!("{unique}_runtime"));
        let guest_path = format!("C:\\{unique}\\asset.bin");
        let relative = guest_relative_path(&guest_path).unwrap();
        let asset_path = asset_root.join(&relative);
        let runtime_path = temp_root.join(&relative);
        std::fs::create_dir_all(asset_path.parent().unwrap()).unwrap();
        std::fs::write(&asset_path, b"retail-original").unwrap();

        // Plain reads may use the immutable retail asset directly.
        let read = open_guest_path_in_root(&guest_path, "r", Some(&asset_root), &temp_root)
            .unwrap()
            .expect("read-only asset open should succeed");
        assert_eq!(read.path, asset_path);
        drop(read);
        assert!(!runtime_path.exists());

        // r+ must copy first and never expose the retail file as writable.
        let mut update = open_guest_path_in_root(&guest_path, "r+", Some(&asset_root), &temp_root)
            .unwrap()
            .expect("read/write asset open should succeed");
        assert_eq!(update.path, runtime_path);
        update.file.seek(SeekFrom::Start(0)).unwrap();
        update.file.write_all(b"runtime-change").unwrap();
        drop(update);
        assert_eq!(std::fs::read(&asset_path).unwrap(), b"retail-original");
        assert_eq!(
            &std::fs::read(&runtime_path).unwrap()[..14],
            b"runtime-change"
        );

        // Append modes must preserve the retail asset contents in a private copy.
        let append_guest_path = format!("C:\\{unique}\\append.bin");
        let append_relative = guest_relative_path(&append_guest_path).unwrap();
        let append_asset = asset_root.join(&append_relative);
        let append_runtime = temp_root.join(&append_relative);
        std::fs::write(&append_asset, b"before").unwrap();
        let mut append =
            open_guest_path_in_root(&append_guest_path, "a", Some(&asset_root), &temp_root)
                .unwrap()
                .expect("append asset open should succeed");
        assert_eq!(append.path, append_runtime);
        append.file.write_all(b"-after").unwrap();
        drop(append);
        assert_eq!(std::fs::read(&append_asset).unwrap(), b"before");
        assert_eq!(std::fs::read(&append_runtime).unwrap(), b"before-after");

        // Win32 OPEN_EXISTING with write access must copy before opening.
        let second_guest_path = format!("C:\\{unique}\\second.bin");
        let second_relative = guest_relative_path(&second_guest_path).unwrap();
        let second_asset = asset_root.join(&second_relative);
        let second_runtime = temp_root.join(&second_relative);
        std::fs::write(&second_asset, b"second-original").unwrap();
        let opened = open_create_file_in_root(
            &second_guest_path,
            0xc000_0000,
            3,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("writable OPEN_EXISTING should succeed");
        assert_eq!(opened.path, second_runtime);
        drop(opened);
        assert_eq!(std::fs::read(&second_asset).unwrap(), b"second-original");

        // FILE_APPEND_DATA alone is still a write request and must be isolated.
        let append_only_guest_path = format!("C:\\{unique}\\append-only.bin");
        let append_only_relative = guest_relative_path(&append_only_guest_path).unwrap();
        let append_only_asset = asset_root.join(&append_only_relative);
        let append_only_runtime = temp_root.join(&append_only_relative);
        std::fs::write(&append_only_asset, b"append-original").unwrap();
        let mut append_only = open_create_file_in_root(
            &append_only_guest_path,
            0x4,
            3,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("FILE_APPEND_DATA OPEN_EXISTING should succeed");
        assert_eq!(append_only.path, append_only_runtime);
        append_only.file.write_all(b"-tail").unwrap();
        drop(append_only);
        assert_eq!(
            std::fs::read(&append_only_asset).unwrap(),
            b"append-original"
        );
        assert_eq!(
            std::fs::read(&append_only_runtime).unwrap(),
            b"append-original-tail"
        );

        // OPEN_ALWAYS with write access must copy existing retail contents.
        let open_always_guest_path = format!("C:\\{unique}\\open-always.bin");
        let open_always_relative = guest_relative_path(&open_always_guest_path).unwrap();
        let open_always_asset = asset_root.join(&open_always_relative);
        let open_always_runtime = temp_root.join(&open_always_relative);
        std::fs::write(&open_always_asset, b"open-always-original").unwrap();
        let opened = open_create_file_in_root(
            &open_always_guest_path,
            0x4000_0000,
            4,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("writable OPEN_ALWAYS should succeed");
        assert_eq!(opened.path, open_always_runtime);
        drop(opened);
        assert_eq!(
            std::fs::read(&open_always_asset).unwrap(),
            b"open-always-original"
        );
        assert_eq!(
            std::fs::read(&open_always_runtime).unwrap(),
            b"open-always-original"
        );

        // GENERIC_ALL is write-capable and must never open the retail source.
        let generic_all_guest_path = format!("C:\\{unique}\\generic-all.bin");
        let generic_all_relative = guest_relative_path(&generic_all_guest_path).unwrap();
        let generic_all_asset = asset_root.join(&generic_all_relative);
        let generic_all_runtime = temp_root.join(&generic_all_relative);
        std::fs::write(&generic_all_asset, b"generic-all-original").unwrap();
        let mut generic_all = open_create_file_in_root(
            &generic_all_guest_path,
            0x1000_0000,
            3,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("GENERIC_ALL OPEN_EXISTING should succeed");
        assert_eq!(generic_all.path, generic_all_runtime);
        assert!(generic_all.readable);
        generic_all.file.write_all(b"runtime").unwrap();
        drop(generic_all);
        assert_eq!(
            std::fs::read(&generic_all_asset).unwrap(),
            b"generic-all-original"
        );
        assert_eq!(
            std::fs::read(&generic_all_runtime).unwrap(),
            b"runtime-all-original"
        );

        // TRUNCATE_EXISTING must truncate the runtime copy, not the asset.
        let third_guest_path = format!("C:\\{unique}\\third.bin");
        let third_relative = guest_relative_path(&third_guest_path).unwrap();
        let third_asset = asset_root.join(&third_relative);
        let third_runtime = temp_root.join(&third_relative);
        std::fs::write(&third_asset, b"third-original").unwrap();
        let truncated = open_create_file_in_root(
            &third_guest_path,
            0x4000_0000,
            5,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("TRUNCATE_EXISTING on asset should succeed through a copy");
        assert_eq!(truncated.path, third_runtime);
        drop(truncated);
        assert_eq!(std::fs::read(&third_asset).unwrap(), b"third-original");
        assert_eq!(std::fs::metadata(&third_runtime).unwrap().len(), 0);

        let _ = std::fs::remove_dir_all(asset_root);
        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn retail_file_io_errors_return_guest_failure_without_dispatch_abort() {
        let mut registry = registry();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x1000);
        io.write_bytes(0x100, b"test").unwrap();
        crt.file_handles.insert(0x1234, OpenGuestFile {
            file: std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap(),
            path: PathBuf::from("/dev/full"), readable: false, writable: true, eof: false, error: false,
        });
        let frame = |arguments| GuestCallFrame { return_address:0x00401000, ecx: 0, argument_base: 0, arguments };
        let write = ImportIdentity::new("kernel32.dll", ImportSymbol::Name("WriteFile".into()));
        io.write_u32(0x200, 99).unwrap();
        assert_eq!(registry.invoke_with_io(&write, registry.target_address(&write).unwrap(), &frame(vec![0x1234,0x100,4,0x200,0]), &mut crt, &mut io).unwrap(), ProviderReturn::U32(0));
        assert_eq!(io.read_u32(0x200).unwrap(), 0);
        assert_eq!(crt.last_error, 112);
        assert!(crt.file_handles[&0x1234].error);
        assert!(!crt.file_handles[&0x1234].eof);
        let fwrite = ImportIdentity::new("msvcrt.dll", ImportSymbol::Name("fwrite".into()));
        assert_eq!(registry.invoke_with_io(&fwrite, registry.target_address(&fwrite).unwrap(), &frame(vec![0x100,2,2,0x1234]), &mut crt, &mut io).unwrap(), ProviderReturn::U32(0));
        let read = ImportIdentity::new("kernel32.dll", ImportSymbol::Name("ReadFile".into()));
        io.write_u32(0x200, 99).unwrap();
        assert_eq!(registry.invoke_with_io(&read, registry.target_address(&read).unwrap(), &frame(vec![0x1234,0x100,4,0x200,0]), &mut crt, &mut io).unwrap(), ProviderReturn::U32(0));
        assert_eq!(crt.last_error, 5);
        assert_eq!(io.read_u32(0x200).unwrap(), 0);
        assert!(!crt.file_handles[&0x1234].eof);
        let fread = ImportIdentity::new("msvcrt.dll", ImportSymbol::Name("fread".into()));
        assert_eq!(registry.invoke_with_io(&fread, registry.target_address(&fread).unwrap(), &frame(vec![0,0,2,0x1234]), &mut crt, &mut io).unwrap(), ProviderReturn::U32(0));
        assert!(!crt.file_handles[&0x1234].eof);
    }

    #[test]
    fn retail_warning_formats_checked_guest_varargs_and_falls_back(){
        let mut io=DdrawTestIo::new(0x1000);
        io.write_bytes(0x100,b"save.c\0").unwrap();
        io.write_bytes(0x200,b"Failed item %d: %s\0").unwrap();
        io.write_bytes(0x300,b"fixture\0").unwrap();
        for (i,value) in [0,0x200,0x100,42,0x200,7,0x300].into_iter().enumerate(){
            io.write_u32(0x400+i as u32*4,value).unwrap();
        }
        let result=retail_warning_message(&io,0x400).unwrap();
        assert!(result.contains("Failed item 7: fixture"));
        assert!(result.contains("save.c"));
        io.write_bytes(0x200,b"unsupported %n\0").unwrap();
        assert!(retail_warning_message(&io,0x400).unwrap().contains("unsupported %n"));
        assert!(retail_warning_message(&io,u32::MAX).is_err());
    }

    #[test]
    fn create_file_dispositions_follow_win32_semantics() {
        let unique = format!(
            "recoil_cf_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let guest_path = format!("C:\\{unique}\\file.txt");
        let host_path = PathBuf::from("/tmp/recoil-runtime-fs")
            .join(&unique)
            .join("file.txt");
        let cleanup_root = host_path.parent().unwrap().to_path_buf();
        let _ = std::fs::remove_dir_all(&cleanup_root);
        // CREATE_NEW: absent succeeds, second attempt fails.
        let created = open_create_file(&guest_path, 0x4000_0000, 1, None)
            .unwrap()
            .expect("CREATE_NEW should create absent file");
        drop(created);
        assert!(host_path.is_file());
        assert!(open_create_file(&guest_path, 0x4000_0000, 1, None)
            .unwrap()
            .is_none());
        // OPEN_EXISTING + TRUNCATE_EXISTING.
        std::fs::write(&host_path, b"hello").unwrap();
        assert!(open_create_file(&guest_path, 0x8000_0000, 3, None)
            .unwrap()
            .is_some());
        let truncated = open_create_file(&guest_path, 0x4000_0000, 5, None)
            .unwrap()
            .expect("TRUNCATE_EXISTING should open existing file");
        drop(truncated);
        assert_eq!(std::fs::metadata(&host_path).unwrap().len(), 0);
        // CREATE_ALWAYS truncates existing contents.
        std::fs::write(&host_path, b"content").unwrap();
        let truncated = open_create_file(&guest_path, 0x4000_0000, 2, None)
            .unwrap()
            .expect("CREATE_ALWAYS should open/truncate");
        drop(truncated);
        assert_eq!(std::fs::metadata(&host_path).unwrap().len(), 0);
        // OPEN_ALWAYS preserves existing contents.
        std::fs::write(&host_path, b"keep").unwrap();
        let opened = open_create_file(&guest_path, 0x8000_0000 | 0x4000_0000, 4, None)
            .unwrap()
            .expect("OPEN_ALWAYS should preserve existing file");
        drop(opened);
        assert_eq!(std::fs::read(&host_path).unwrap(), b"keep");
        // Missing-file failures and OPEN_ALWAYS creation.
        let missing = format!("C:\\{unique}\\missing.txt");
        assert!(open_create_file(&missing, 0x8000_0000, 3, None)
            .unwrap()
            .is_none());
        assert!(open_create_file(&missing, 0x4000_0000, 5, None)
            .unwrap()
            .is_none());
        assert!(
            open_create_file(&missing, 0x8000_0000 | 0x4000_0000, 4, None)
                .unwrap()
                .is_some()
        );
        let _ = std::fs::remove_dir_all(&cleanup_root);
    }
