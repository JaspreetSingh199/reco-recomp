
    #[test]
    fn msvfw32_synthetic_codec_registration_and_hic_lifecycle() {
        use crate::vfw::{
            FOURCC_IV50, FOURCC_VIDC, ICERR_BADHANDLE, ICERR_BADPARAM, ICERR_NOTREADY,
            ICERR_OK, ICERR_UNSUPPORTED, ICM_DECOMPRESS_BEGIN, ICM_DECOMPRESS_END,
            ICMODE_DECOMPRESS, VfwHandleState,
        };
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_msvfw32(&mut registry).unwrap();
        let locate_id =
            ImportIdentity::new("MSVFW32.dll", ImportSymbol::Name("ICLocate".into()));
        let send_id =
            ImportIdentity::new("MSVFW32.dll", ImportSymbol::Name("ICSendMessage".into()));
        let decompress_id =
            ImportIdentity::new("MSVFW32.dll", ImportSymbol::Name("ICDecompress".into()));
        let close_id =
            ImportIdentity::new("MSVFW32.dll", ImportSymbol::Name("ICClose".into()));
        let locate_target = registry.target_address(&locate_id).unwrap();
        let send_target = registry.target_address(&send_id).unwrap();
        let decompress_target = registry.target_address(&decompress_id).unwrap();
        assert_eq!(registry.registration(&decompress_id).unwrap().convention,CallingConvention::Cdecl{argument_count:6});
        let close_target = registry.target_address(&close_id).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x1000);
        io.write_bytes(0x100, &msvfw_test_header(40, 320, 240, 1, 24))
            .unwrap();
        io.write_bytes(0x200, &msvfw_test_header(40, 320, 240, 1, 24))
            .unwrap();
        crt.msvfw
            .register_codec(
                FOURCC_VIDC,
                FOURCC_IV50,
                0x1000_2000,
                0x1000_0000,
                |address| address == 0x1000_2000,
            )
            .unwrap();

        let locate = msvfw_test_frame(vec![
            FOURCC_VIDC,
            FOURCC_IV50,
            0x100,
            0x200,
            ICMODE_DECOMPRESS,
        ]);
        let handle = match registry
            .invoke_with_io(&locate_id, locate_target, &locate, &mut crt, &mut io)
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("ICLocate returned unexpected value: {other:?}"),
        };
        assert_ne!(handle, 0);
        assert_eq!(crt.msvfw.active_hic(), 1);
        assert_eq!(
            crt.msvfw.hic(handle).unwrap().state,
            VfwHandleState::Located
        );
        assert_eq!(crt.msvfw.hic(handle).unwrap().codec.driver_proc, 0x1000_2000);

        let send = |hic, message, first, second| {
            msvfw_test_frame(vec![hic, message, first, second])
        };
        let decompress = |hic, flags, input_format, input_data, output_format, output_data| {
            msvfw_test_frame(vec![
                hic,
                flags,
                input_format,
                input_data,
                output_format,
                output_data,
            ])
        };
        assert_eq!(
            registry
                .invoke_with_io(
                    &send_id,
                    send_target,
                    &send(handle, 0x1234, 0, 0),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_UNSUPPORTED)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &send_id,
                    send_target,
                    &send(handle, ICM_DECOMPRESS_BEGIN, 0x200, 0x100),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADPARAM)
        );
        let begin_call = match registry
            .invoke_with_io(
                &send_id,
                send_target,
                &send(handle, ICM_DECOMPRESS_BEGIN, 0x100, 0x200),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::VfwDriverCall(call) => call,
            other => panic!("ICM_DECOMPRESS_BEGIN returned unexpected value: {other:?}"),
        };
        assert_eq!(
            begin_call.arguments(),
            [
                0,
                crate::vfw::DRIVER_PROC_HDRVR,
                ICM_DECOMPRESS_BEGIN,
                0x100,
                0x200,
            ]
        );
        assert_eq!(
            crt.msvfw.hic(handle).unwrap().state,
            VfwHandleState::Located
        );
        crt.msvfw
            .complete_driver_call(&begin_call, ICERR_OK)
            .unwrap();
        assert_eq!(
            crt.msvfw.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &send_id,
                    send_target,
                    &send(handle, ICM_DECOMPRESS_BEGIN, 0x100, 0x200),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_NOTREADY)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress(handle, 0, 0x200, 0x300, 0x100, 0x400),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADPARAM)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress(handle, 1, 0x100, 0x300, 0x200, 0x400),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADPARAM)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress(handle, 0, 0x100, 0, 0x200, 0x400),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADPARAM)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress(handle, 0, 0x100, 0x300, 0x200, 0x400),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_UNSUPPORTED)
        );
        assert_eq!(
            crt.msvfw.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        let end_call = match registry
            .invoke_with_io(
                &send_id,
                send_target,
                &send(handle, ICM_DECOMPRESS_END, 0, 0),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::VfwDriverCall(call) => call,
            other => panic!("ICM_DECOMPRESS_END returned unexpected value: {other:?}"),
        };
        assert_eq!(
            end_call.arguments(),
            [
                0,
                crate::vfw::DRIVER_PROC_HDRVR,
                ICM_DECOMPRESS_END,
                0,
                0,
            ]
        );
        assert_eq!(
            crt.msvfw.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        crt.msvfw
            .complete_driver_call(&end_call, ICERR_OK)
            .unwrap();
        assert_eq!(
            crt.msvfw.hic(handle).unwrap().state,
            VfwHandleState::Located
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &send_id,
                    send_target,
                    &send(handle, ICM_DECOMPRESS_END, 0, 0),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_NOTREADY)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress(handle, 0, 0x100, 0x300, 0x200, 0x400),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_NOTREADY)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &send_id,
                    send_target,
                    &send(0x7600_1234, ICM_DECOMPRESS_BEGIN, 0x100, 0x200),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADHANDLE)
        );
        // Invalid HIC calls must not consume an unrelated AVI read token.
        crt.msvfw.record_video_read(0x300,FOURCC_IV50,37);
        let bad=decompress(0x7600_1234,0,0x100,0x300,0x200,0x400);
        assert_eq!(registry.invoke_with_io(&decompress_id,decompress_target,&bad,&mut crt,&mut io).unwrap(),ProviderReturn::U32(ICERR_BADHANDLE));
        assert_eq!(crt.msvfw.take_video_read(0x300,FOURCC_IV50),Some(37));
        crt.msvfw.record_video_read(0x300,FOURCC_IV50,37);
        let close = msvfw_test_frame(vec![handle]);
        assert_eq!(
            registry
                .invoke_with_io(&close_id, close_target, &close, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.msvfw.active_hic(), 0);
        assert!(crt.msvfw.hic(handle).is_none());
        assert_eq!(crt.msvfw.take_video_read(0x300,FOURCC_IV50),None);
        assert_eq!(registry.invoke_with_io(&close_id,close_target,&close,&mut crt,&mut io).unwrap(),ProviderReturn::U32(ICERR_BADHANDLE));
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress(handle, 0, 0x100, 0x300, 0x200, 0x400),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADHANDLE)
        );
    }
