
    #[test]
    fn gdi_solid_brush_retains_color_and_selected_brush_cannot_be_deleted() {
        let mut crt = CrtState::default();
        let brush = 0x7800;
        let hdc = 0x7810;
        crt.gdi_objects.insert(brush, GdiObject::Brush(0x0012_3456));
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0,
                is_window_dc: false,
                font: 0,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );
        assert_eq!(
            crt.gdi_objects.get(&brush),
            Some(&GdiObject::Brush(0x0012_3456))
        );
        crt.gdi_dc_brushes.insert(hdc, brush);
        let mut io = DdrawTestIo::new(0x1000);
        assert!(!gdi_delete_object(&mut io, &mut crt, brush).unwrap());
        crt.gdi_dc_brushes.remove(&hdc);
        assert!(gdi_delete_object(&mut io, &mut crt, brush).unwrap());
    }

    #[test]
    fn gdi_fallback_preserves_lowercase_shapes() {
        assert_ne!(gdi_glyph_rows(b'a'), gdi_glyph_rows(b'A'));
        assert_ne!(gdi_glyph_rows(b'g'), gdi_glyph_rows(b'G'));
        assert_eq!(gdi_glyph_rows(b' '), [0; 7]);
    }

    #[test]
    fn gdi_text_metrics_reflect_selected_font_weight_and_italic_state() {
        let mut crt = CrtState::default();
        let hdc = 0x7900;
        let font = 0x7910;
        crt.gdi_objects.insert(
            font,
            GdiObject::Font(GdiFont {
                height: 18,
                width: 11,
                weight: 700,
                italic: true,
                charset: 2,
                facename: "Arial".into(),
            }),
        );
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0,
                is_window_dc: false,
                font,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );
        let metrics = gdi_text_metrics(&crt, hdc).unwrap();
        assert_eq!(i32::from_le_bytes(metrics[0..4].try_into().unwrap()), 18);
        assert_eq!(gdi_font_metrics(&crt, hdc), (18, 11));
        assert_eq!(gdi_measure_text(b"AB", 11), 22);
        assert_eq!(i32::from_le_bytes(metrics[28..32].try_into().unwrap()), 700);
        assert_eq!(metrics[48], 1);
        assert_eq!(metrics[52], 2);
        assert!(gdi_text_metrics(&crt, 0xdead).is_none());
    }
    #[test]
    fn directinput_provider_registration_uses_retail_stack_arity() {
        let mut registry = GuestCallRegistry::default();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "DINPUT.dll",
            ImportSymbol::Name("DirectInputCreateA".into()),
        );
        let registration = registry.resolve_iat_target(&identity, 0x7ffe_0380).unwrap();
        assert!(matches!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 4 }
        ));
        for index in 0..DINPUT_INTERFACE_METHOD_COUNT {
            let (registration, _) = registry
                .resolve_by_target(GuestFunctionAddress(
                    dinput_interface_method_provider_address(index),
                ))
                .unwrap();
            assert_eq!(
                registration.convention,
                CallingConvention::Stdcall {
                    argument_count: dinput_interface_method_argument_count(index)
                }
            );
        }
        for index in 0..DINPUT_DEVICE_METHOD_COUNT {
            let (registration, _) = registry
                .resolve_by_target(GuestFunctionAddress(dinput_device_method_provider_address(
                    index,
                )))
                .unwrap();
            assert_eq!(
                registration.convention,
                CallingConvention::Stdcall {
                    argument_count: dinput_device_method_argument_count(index)
                }
            );
        }
    }

    #[test]
    fn directinput_headless_keyboard_mouse_and_empty_poll_are_supported() {
        let mut io = DdrawTestIo::new(0x1000);
        let mut crt = CrtState::default();
        let create_frame = GuestCallFrame {
            return_address:0x00401000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x0040_0000, 0x0500, 0x100, 0],
        };
        assert_eq!(
            dinput_create_a(&create_frame, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        let interface = io.read_u32(0x100).unwrap();
        assert!(crt.dinput.interfaces.contains(&interface));

        io.write_bytes(0x200, &GUID_SYS_KEYBOARD_BYTES).unwrap();
        let keyboard_create = GuestCallFrame {
            return_address:0x00401000,
            ecx: interface,
            argument_base: 0,
            arguments: vec![interface, 0x200, 0x104, 0],
        };
        assert_eq!(
            dinput_interface_method(3, &keyboard_create, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        let keyboard = io.read_u32(0x104).unwrap();
        assert_eq!(io.read_u32(keyboard).unwrap(), crt.dinput.device_vtable);

        let format = 0x300;
        let mut format_bytes = [0u8; 24];
        format_bytes[0..4].copy_from_slice(&24u32.to_le_bytes());
        format_bytes[4..8].copy_from_slice(&16u32.to_le_bytes());
        format_bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        format_bytes[12..16].copy_from_slice(&0x100u32.to_le_bytes());
        format_bytes[16..20].copy_from_slice(&0x100u32.to_le_bytes());
        format_bytes[20..24].copy_from_slice(&0x400u32.to_le_bytes());
        io.write_bytes(format, &format_bytes).unwrap();
        let set_format = GuestCallFrame {
            return_address:0x00401000,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, format],
        };
        assert_eq!(
            dinput_device_method(11, &set_format, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(crt.dinput.devices[&keyboard].data_size, 0x100);

        let mut property_bytes = [0u8; 20];
        property_bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
        property_bytes[4..8].copy_from_slice(&16u32.to_le_bytes());
        property_bytes[16..20].copy_from_slice(&16u32.to_le_bytes());
        io.write_bytes(0x480, &property_bytes).unwrap();
        let set_buffer_size = GuestCallFrame {
            return_address:0x00401000,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 1, 0x480],
        };
        assert_eq!(
            dinput_device_method(6, &set_buffer_size, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(crt.dinput.devices[&keyboard].buffer_size, 16);

        let set_cooperative = GuestCallFrame {
            return_address:0x00401000,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 0x1234, 0x0a],
        };
        assert_eq!(
            dinput_device_method(13, &set_cooperative, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(crt.dinput.devices[&keyboard].cooperative_window, 0x1234);
        assert_eq!(crt.dinput.devices[&keyboard].cooperative_flags, 0x0a);

        let count_pointer = 0x500;
        io.write_u32(count_pointer, 12).unwrap();
        let get_data_before_acquire = GuestCallFrame {
            return_address:0x00401000,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 16, 0x600, count_pointer, 0],
        };
        assert_eq!(
            dinput_device_method(10, &get_data_before_acquire, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DIERR_NOTACQUIRED)
        );
        assert_eq!(io.read_u32(count_pointer).unwrap(), 12);

        let acquire = GuestCallFrame {
            return_address:0x00401000,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard],
        };
        assert_eq!(
            dinput_device_method(7, &acquire, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert!(crt.dinput.devices[&keyboard].acquired);

        let get_data = GuestCallFrame {
            return_address:0x00401000,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 16, 0x600, count_pointer, 0],
        };
        assert_eq!(
            dinput_device_method(10, &get_data, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(io.read_u32(count_pointer).unwrap(), 0);

        io.write_bytes(0x700, &GUID_SYS_MOUSE_BYTES).unwrap();
        let mouse_create = GuestCallFrame {
            return_address:0x00401000,
            ecx: interface,
            argument_base: 0,
            arguments: vec![interface, 0x700, 0x704, 0],
        };
        assert_eq!(
            dinput_interface_method(3, &mouse_create, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        let mouse = io.read_u32(0x704).unwrap();
        io.write_bytes(0x720, &IID_IDIRECTINPUTDEVICE2A_BYTES)
            .unwrap();
        let query_device2 = GuestCallFrame {
            return_address:0x00401000,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse, 0x720, 0x724],
        };
        assert_eq!(
            dinput_device_method(0, &query_device2, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(io.read_u32(0x724).unwrap(), mouse);
        assert_eq!(io.read_u32(mouse + 4).unwrap(), 2);

        io.write_bytes(0x740, &[0xaa; 16]).unwrap();
        let get_state = GuestCallFrame {
            return_address:0x00401000,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse, 16, 0x740],
        };
        assert_eq!(
            dinput_device_method(9, &get_state, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DIERR_NOTACQUIRED)
        );
        assert_eq!(io.read_bytes(0x740, 16).unwrap(), vec![0xaa; 16]);

        let poll = GuestCallFrame {
            return_address:0x00401000,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse],
        };
        assert_eq!(
            dinput_device_method(25, &poll, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DIERR_NOTACQUIRED)
        );

        let acquire_mouse = GuestCallFrame {
            return_address:0x00401000,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse],
        };
        assert_eq!(
            dinput_device_method(7, &acquire_mouse, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );

        assert_eq!(
            dinput_device_method(9, &get_state, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(io.read_bytes(0x740, 16).unwrap(), vec![0; 16]);

        let poll = GuestCallFrame {
            return_address:0x00401000,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse],
        };
        assert_eq!(
            dinput_device_method(25, &poll, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
    }

    fn msvfw_test_header(
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
    ) -> [u8; 40] {
        let mut header = [0u8; 40];
        header[0..4].copy_from_slice(&size.to_le_bytes());
        header[4..8].copy_from_slice(&width.to_le_bytes());
        header[8..12].copy_from_slice(&height.to_le_bytes());
        header[12..14].copy_from_slice(&planes.to_le_bytes());
        header[14..16].copy_from_slice(&bit_count.to_le_bytes());
        header
    }

    fn msvfw_test_frame(arguments: Vec<u32>) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        }
    }

    #[test]
    fn msvfw32_fails_closed_without_registered_codec_and_rejects_invalid_inputs() {
        use crate::vfw::{
            FOURCC_IV50, FOURCC_VIDC, ICERR_BADHANDLE, ICMODE_DECOMPRESS,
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
        let close_target = registry.target_address(&close_id).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x1000);
        io.write_bytes(0x100, &msvfw_test_header(40, 320, 240, 1, 24))
            .unwrap();
        io.write_bytes(0x200, &msvfw_test_header(40, 320, 240, 1, 24))
            .unwrap();
        let locate = msvfw_test_frame(vec![
            FOURCC_VIDC,
            FOURCC_IV50,
            0x100,
            0x200,
            ICMODE_DECOMPRESS,
        ]);
        assert_eq!(
            registry
                .invoke_with_io(&locate_id, locate_target, &locate, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.msvfw.codec_count(), 0);
        assert_eq!(crt.msvfw.active_hic(), 0);

        let send = msvfw_test_frame(vec![0, 0, 0, 0]);
        assert_eq!(
            registry
                .invoke_with_io(&send_id, send_target, &send, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(ICERR_BADHANDLE)
        );
        let decompress =
            msvfw_test_frame(vec![0, 0, 0x100, 0x300, 0x200, 0x400]);
        assert_eq!(
            registry
                .invoke_with_io(
                    &decompress_id,
                    decompress_target,
                    &decompress,
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(ICERR_BADHANDLE)
        );
        let close = msvfw_test_frame(vec![0]);
        assert_eq!(
            registry
                .invoke_with_io(&close_id, close_target, &close, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(ICERR_BADHANDLE)
        );

        crt.msvfw
            .register_codec(
                FOURCC_VIDC,
                FOURCC_IV50,
                0x1000_1000,
                0x1000_0000,
                |address| address == 0x1000_1000,
            )
            .unwrap();
        let invalid_headers = [
            (0x300, msvfw_test_header(32, 320, 240, 1, 24)),
            (0x340, msvfw_test_header(40, 0, 240, 1, 24)),
            (0x380, msvfw_test_header(40, 320, 240, 2, 24)),
            (0x3c0, msvfw_test_header(40, 320, 240, 1, 7)),
        ];
        for (pointer, header) in invalid_headers {
            io.write_bytes(pointer, &header).unwrap();
            for arguments in [
                vec![FOURCC_VIDC, FOURCC_IV50, pointer, 0x200, ICMODE_DECOMPRESS],
                vec![FOURCC_VIDC, FOURCC_IV50, 0x100, pointer, ICMODE_DECOMPRESS],
            ] {
                let frame = msvfw_test_frame(arguments);
                assert_eq!(
                    registry
                        .invoke_with_io(
                            &locate_id,
                            locate_target,
                            &frame,
                            &mut crt,
                            &mut io,
                        )
                        .unwrap(),
                    ProviderReturn::U32(0)
                );
            }
        }
        io.write_bytes(0x400, &msvfw_test_header(40, 320, 240, 1, 24))
            .unwrap();
        for arguments in [
            vec![FOURCC_VIDC, FOURCC_IV50, 0, 0x400, ICMODE_DECOMPRESS],
            vec![FOURCC_VIDC, FOURCC_IV50, 0x100, 0, ICMODE_DECOMPRESS],
            vec![FOURCC_VIDC, FOURCC_IV50, 0x100, 0x400, 1],
            vec![crate::vfw::fourcc(b"vids"), FOURCC_IV50, 0x100, 0x400, ICMODE_DECOMPRESS],
            vec![FOURCC_VIDC, crate::vfw::fourcc(b"cvid"), 0x100, 0x400, ICMODE_DECOMPRESS],
        ] {
            let frame = msvfw_test_frame(arguments);
            assert_eq!(
                registry
                    .invoke_with_io(&locate_id, locate_target, &frame, &mut crt, &mut io)
                    .unwrap(),
                ProviderReturn::U32(0)
            );
        }
        assert_eq!(crt.msvfw.active_hic(), 0);
    }

    #[test]
    fn vfw_frame_sizes_reject_unknown_input_and_undersized_output(){
        let mut io=DdrawTestIo::new(0x1000);
        let mut input=msvfw_test_header(40,320,240,1,24);
        let mut output=msvfw_test_header(40,320,240,1,24);
        io.write_bytes(0x100,&input).unwrap();
        io.write_bytes(0x200,&output).unwrap();
        assert_eq!(vfw_frame_sizes(&io,0x100,0x200,None),None);
        assert_eq!(vfw_frame_sizes(&io,0x100,0x200,Some(23)),Some((23,230400)));
        assert_eq!(vfw_frame_sizes(&io,0x100,0x200,Some(0)),Some((0,230400)));
        input[20..24].copy_from_slice(&64u32.to_le_bytes());
        io.write_bytes(0x100,&input).unwrap();
        assert_eq!(vfw_frame_sizes(&io,0x100,0x200,None),Some((64,230400)));
        output[20..24].copy_from_slice(&32u32.to_le_bytes());
        io.write_bytes(0x200,&output).unwrap();
        assert_eq!(vfw_frame_sizes(&io,0x100,0x200,None),None);
        output[20..24].copy_from_slice(&0u32.to_le_bytes());
        output[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
        io.write_bytes(0x200,&output).unwrap();
        assert_eq!(vfw_frame_sizes(&io,0x100,0x200,None),None);
    }
