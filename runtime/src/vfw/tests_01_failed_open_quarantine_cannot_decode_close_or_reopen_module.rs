    use super::*;

    const FOURCC_VIDS: u32 = fourcc(b"vids");

    #[test]
    fn failed_open_quarantine_cannot_decode_close_or_reopen_module(){
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x1000,0x2000,|_|true).unwrap();
        state.mark_module_attached(0x2000);
        let handle=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.reserve_open(handle).unwrap();
        state.quarantine_open(handle,7).unwrap();
        assert_eq!(state.hic(handle).unwrap().state,VfwHandleState::Quarantined);
        assert!(state.begin_decompress_call(handle,0x100,0x200).is_err());
        assert!(state.reserve_close(handle).is_err());
        assert!(!state.release_hic(handle));
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        let second=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        assert!(state.reserve_open(second).is_err());
        assert!(state.release_hic(second));
        assert_eq!(state.active_hic(),1);
    }

    #[test]
    fn video_read_length_is_single_use_and_matches_handler_and_buffer(){
        let mut s=VfwState::default();
        s.record_video_read(0x100,FOURCC_IV50,37);
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),Some(37));
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),None);
        s.record_video_read(0x100,FOURCC_IV50,37);
        assert_eq!(s.take_video_read(0x200,FOURCC_IV50),None);
        s.record_video_read(0x100,FOURCC_IV50,0);
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),Some(0));
        s.record_video_read(0x100,FOURCC_IV50,37);s.clear_video_read();
        assert_eq!(s.take_video_read(0x100,FOURCC_IV50),None);
    }

    #[test]
    fn codec_registration_validates_driverproc_and_bounds_registry() {
        let mut state = VfwState::default();
        assert_eq!(state.codec_count(), 0);
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0, 0x1000_0000, |_| true),
            Err(VfwError::DriverProcNotExecutable)
        );
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| false),
            Err(VfwError::DriverProcNotExecutable)
        );
        assert_eq!(
            state.register_codec(0, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true),
            Err(VfwError::InvalidCodec)
        );
        assert_eq!(
            state.register_codec(FOURCC_VIDC, 0, 0x1000_1000, 0x1000_0000, |_| true),
            Err(VfwError::InvalidCodec)
        );
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0, |_| true),
            Err(VfwError::InvalidCodec)
        );
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |address| {
                address == 0x1000_1000
            })
            .unwrap();
        assert_eq!(state.codec_count(), 1);
        assert_eq!(state.codec(FOURCC_VIDC, FOURCC_IV50).unwrap().driver_proc, 0x1000_1000);
        assert_eq!(
            state.register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true),
            Err(VfwError::DuplicateCodec)
        );
        for index in state.codec_count()..MAX_REGISTERED_CODECS {
            state
                .register_codec(
                    FOURCC_VIDC,
                    0x0100_0000 + index as u32,
                    0x1000_2000 + index as u32,
                    0x1000_0000,
                    |_| true,
                )
                .unwrap();
        }
        assert_eq!(state.codec_count(), MAX_REGISTERED_CODECS);
        assert_eq!(
            state.register_codec(FOURCC_VIDC, 0x0200_0000, 0x2000_0000, 0x1000_0000, |_| true),
            Err(VfwError::RegistryFull)
        );
    }

    #[test]
    fn locate_tracks_bounded_hic_lifecycle_and_release() {
        let mut state = VfwState::default();
        assert_eq!(
            state.locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200),
            None
        );
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true)
            .unwrap();
        for (stream, handler, mode, input, output) in [
            (FOURCC_VIDC, FOURCC_IV50, 1, 0x100, 0x200),
            (FOURCC_VIDS, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200),
            (FOURCC_VIDC, 0, ICMODE_DECOMPRESS, 0x100, 0x200),
            (FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0, 0x200),
            (FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0),
        ] {
            assert_eq!(state.locate(stream, handler, mode, input, output), None);
        }
        assert_eq!(state.active_hic(), 0);
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        state.mark_module_attached(0x1000_0000);
        assert!(state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        let handle = state
            .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
            .unwrap();
        assert_eq!(handle, FIRST_HIC_HANDLE);
        assert_eq!(state.active_hic(), 1);
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);

        assert_eq!(
            state.begin_decompress(handle, 0x200, 0x100),
            Err(VfwError::FormatMismatch)
        );
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        state.begin_decompress(handle, 0x100, 0x200).unwrap();
        assert_eq!(
            state.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        assert_eq!(
            state.begin_decompress(handle, 0x100, 0x200),
            Err(VfwError::InvalidState)
        );
        state.ready_to_decompress(handle, 0x100, 0x200).unwrap();
        assert_eq!(
            state.ready_to_decompress(handle, 0x100, 0x300),
            Err(VfwError::FormatMismatch)
        );
        state.begin_frame(handle).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Decompressing);
        assert_eq!(
            state.begin_frame(handle),
            Err(VfwError::InvalidState)
        );
        assert_eq!(
            state.ready_to_decompress(handle, 0x100, 0x200),
            Err(VfwError::InvalidState)
        );
        state.end_frame(handle).unwrap();
        assert_eq!(
            state.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        state.end_decompress(handle).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        assert_eq!(
            state.end_decompress(handle),
            Err(VfwError::InvalidState)
        );
        assert!(state.release_hic(handle));
        assert!(!state.release_hic(handle));
        assert_eq!(state.active_hic(), 0);
        assert_eq!(
            state.ready_to_decompress(handle, 0x100, 0x200),
            Err(VfwError::InvalidHandle)
        );
        for method in [0u8, 1, 2, 3, 4] {
            let result = match method {
                0 => state.begin_decompress(handle, 0x100, 0x200),
                1 => state.end_decompress(handle),
                2 => state.ready_to_decompress(handle, 0x100, 0x200),
                3 => state.begin_frame(handle),
                _ => state.end_frame(handle),
            };
            assert_eq!(result, Err(VfwError::InvalidHandle));
        }
    }

    #[test]
    fn locate_enforces_bounded_hic_capacity() {
        let mut state = VfwState::default();
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_1000, 0x1000_0000, |_| true)
            .unwrap();
        for _ in 0..MAX_OPEN_HIC {
            assert!(state
                .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
                .is_some());
        }
        assert_eq!(state.active_hic(), MAX_OPEN_HIC);
        assert_eq!(
            state.locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200),
            None
        );
        let first = FIRST_HIC_HANDLE;
        assert!(state.release_hic(first));
        assert!(state
            .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
            .is_some());
        assert_eq!(state.active_hic(), MAX_OPEN_HIC);
    }

    #[test]
    fn module_quarantine_blocks_existing_initialized_decoder(){
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x10002000,0x10000000,|_|true).unwrap();
        state.mark_module_attached(0x10000000);
        let h=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.reserve_open(h).unwrap();
        state.finish_open(h,1).unwrap();
        state.begin_decompress(h,0x100,0x200).unwrap();
        let frame=VfwFrameCall{handle:h,flags:0,input_format:0x100,input_data:0x300,input_size:16,input_size_override:false,movie_origin:None,
            output_format:0x200,output_data:0x400,output_size:16};
        state.reserve_frame(&frame).unwrap();
        state.complete_frame(&frame,false).unwrap();
        state.quarantine_module(0x10000000);
        assert!(state.reserve_frame(&frame).is_err());
        assert!(state.end_decompress_call(h).is_err());
        assert!(state.reserve_close(h).is_err());
        assert!(!state.release_hic(h));
    }

    #[test]
    fn module_quarantine_rejects_existing_and_future_locate_requests() {
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x10002000,0x10000000,|_|true).unwrap();
        state.mark_module_attached(0x10000000);
        let h=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.quarantine_module(0x10000000);
        state.mark_module_attached(0x10000000);
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        assert!(state.reserve_open(h).is_err());
        assert!(state.release_hic(h));
        assert!(state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).is_none());
    }

    #[test]
    fn driver_calls_validate_five_arguments_and_error_returns() {
        let mut state = VfwState::default();
        state
            .register_codec(FOURCC_VIDC, FOURCC_IV50, 0x1000_2000, 0x1000_0000, |_| true)
            .unwrap();
        let handle = state
            .locate(FOURCC_VIDC, FOURCC_IV50, ICMODE_DECOMPRESS, 0x100, 0x200)
            .unwrap();
        let begin = state.begin_decompress_call(handle, 0x100, 0x200).unwrap();
        assert_eq!(begin.arguments(), [0, DRIVER_PROC_HDRVR, ICM_DECOMPRESS_BEGIN, 0x100, 0x200]);
        assert_eq!(
            state.validate_driver_call(&begin),
            Ok(())
        );
        let mut wrong_driver = begin;
        wrong_driver.driver_proc = 0x1000_3000;
        assert_eq!(
            state.validate_driver_call(&wrong_driver),
            Err(VfwError::InvalidCodec)
        );
        let error = (-2i32) as u32;
        state.complete_driver_call(&begin, error).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        state.complete_driver_call(&begin, ICERR_OK).unwrap();
        assert_eq!(
            state.hic(handle).unwrap().state,
            VfwHandleState::DecompressInitialized
        );
        let end = state.end_decompress_call(handle).unwrap();
        assert_eq!(end.arguments(), [0, DRIVER_PROC_HDRVR, ICM_DECOMPRESS_END, 0, 0]);
        state.complete_driver_call(&end, ICERR_OK).unwrap();
        assert_eq!(state.hic(handle).unwrap().state, VfwHandleState::Located);
        assert_eq!(state.validate_driver_call(&begin), Ok(()));
        assert_eq!(
            state.validate_driver_call(&end),
            Err(VfwError::InvalidState)
        );
    }

    #[test]
    fn frame_completion_requires_exact_reserved_request_and_live_module(){
        let mut state=VfwState::default();
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,0x10002000,0x10000000,|_|true).unwrap();
        state.mark_module_attached(0x10000000);
        let h=state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        state.reserve_open(h).unwrap();state.finish_open(h,1).unwrap();
        state.begin_decompress(h,0x100,0x200).unwrap();
        let frame=VfwFrameCall{handle:h,flags:0,input_format:0x100,input_data:0x300,input_size:16,input_size_override:false,
            movie_origin:Some(VideoReadOrigin{stream:1,index:0}),output_format:0x200,output_data:0x400,output_size:16};
        state.reserve_frame(&frame).unwrap();
        let wrong=VfwFrameCall{output_data:0x500,..frame};
        assert_eq!(state.complete_frame(&wrong,true),Err(VfwError::InvalidState));
        assert_eq!(state.hic(h).unwrap().state,VfwHandleState::Decompressing);
        state.complete_frame(&frame,true).unwrap();
        assert_eq!(state.movie_cursor(&frame).0,frame.movie_origin);
        assert_eq!(state.complete_frame(&frame,true),Err(VfwError::InvalidState));
        state.reserve_frame(&frame).unwrap();
        state.quarantine_module(0x10000000);
        assert_eq!(state.complete_frame(&frame,true),Err(VfwError::InvalidState));
        assert_eq!(state.movie_cursor(&frame).0,None);
        assert_eq!(state.hic(h).unwrap().state,VfwHandleState::DecompressInitialized);
        assert!(!state.release_hic(h));
    }
