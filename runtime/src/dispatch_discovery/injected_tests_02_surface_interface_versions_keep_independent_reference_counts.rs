
    #[test]
    fn surface_interface_versions_keep_independent_reference_counts() {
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
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_surface,
                    create_surface_target,
                    &frame(vec![ddraw, 0x200, 0x300, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let surface = io.read_u32(0x300).unwrap();

        // Retail helper 0x004a88b0 creates a Surface, queries Surface3,
        // then releases the original Surface and requires Release to return
        // zero. Separate interface reference counts make that possible while
        // keeping the returned Surface3 interface alive.
        let iid_surface3: [u8; 16] = [
            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa, 0x00, 0xb8,
            0xdf, 0xbb,
        ];
        io.write_bytes(0x400, &iid_surface3).unwrap();
        let query_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_0".into()),
        );
        let query_target = registry.target_address(&query_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &query_identity,
                    query_target,
                    &frame(vec![surface, 0x400, 0x500]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let surface3 = io.read_u32(0x500).unwrap();
        assert_ne!(surface3, surface);
        assert_eq!(crt.ddraw.surface_interfaces[&surface].version, 1);
        assert_eq!(crt.ddraw.surface_interfaces[&surface3].version, 3);

        let release_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_2".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &frame(vec![surface]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.ddraw.primary, surface);

        let get_caps_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_14".into()),
        );
        let get_caps_target = registry.target_address(&get_caps_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &get_caps_identity,
                    get_caps_target,
                    &frame(vec![surface3, 0x600]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            io.read_u32(0x600).unwrap() & DDSCAPS_PRIMARYSURFACE,
            DDSCAPS_PRIMARYSURFACE
        );

        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &frame(vec![surface3]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.ddraw.primary, 0);
        assert!(crt.ddraw.surfaces.is_empty());
        assert!(crt.ddraw.surface_interfaces.is_empty());
    }

    #[derive(Default)]
    pub(super) struct DdrawTestIo {
        memory: Vec<u8>,
        next_allocation: u32,
        pub(super) allocations: BTreeMap<u32, u32>,
    }

    impl DdrawTestIo {
        pub(super) fn new(size: usize) -> Self {
            Self {
                memory: vec![0; size],
                next_allocation: size as u32,
                allocations: BTreeMap::new(),
            }
        }

        fn range(&self, address: u32, length: usize) -> Result<std::ops::Range<usize>, String> {
            let start = address as usize;
            let end = start
                .checked_add(length)
                .ok_or_else(|| "test memory range overflow".to_owned())?;
            if end > self.memory.len() {
                return Err("test memory access out of range".into());
            }
            Ok(start..end)
        }
    }

    impl GuestIo for DdrawTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let range = self.range(address, 4)?;
            Ok(u32::from_le_bytes(
                self.memory[range].try_into().expect("four bytes"),
            ))
        }

        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }

        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let range = self.range(address, bytes.len())?;
            self.memory[range].copy_from_slice(bytes);
            Ok(())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let range = self.range(address, length)?;
            Ok(self.memory[range].to_vec())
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
                .ok_or_else(|| "test allocation alignment overflow".to_owned())?;
            let end = address
                .checked_add(size)
                .ok_or_else(|| "test allocation overflow".to_owned())?;
            self.memory.resize(end as usize, 0);
            self.allocations.insert(address, size);
            self.next_allocation = end;
            Ok(address)
        }

        fn free(&mut self, address: u32) -> Result<(), String> {
            self.allocations
                .remove(&address)
                .map(|_| ())
                .ok_or_else(|| "test free of unknown allocation".into())
        }

        fn allocation_size(&self, address: u32) -> Result<u32, String> {
            self.allocations
                .get(&address)
                .copied()
                .ok_or_else(|| "test allocation not found".into())
        }
    }

    #[test]
    fn legacy_ddsurface_desc_stays_within_108_byte_boundary() {
        let pointer = 0x100;
        let mut io = DdrawTestIo::new(pointer as usize + 108);
        io.write_u32(pointer, 108).unwrap();
        io.write_u32(
            pointer + 4,
            DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT,
        )
        .unwrap();
        io.write_u32(pointer + 8, 480).unwrap();
        io.write_u32(pointer + 12, 640).unwrap();
        io.write_u32(pointer + 72, 32).unwrap();
        io.write_u32(pointer + 76, 0x40).unwrap();
        io.write_u32(pointer + 84, 16).unwrap();
        io.write_u32(pointer + 88, 0x7c00).unwrap();
        io.write_u32(pointer + 92, 0x03e0).unwrap();
        io.write_u32(pointer + 96, 0x001f).unwrap();
        io.write_u32(pointer + 100, 0x8000).unwrap();
        io.write_u32(pointer + 104, DDSCAPS_PRIMARYSURFACE).unwrap();

        let descriptor = ddraw_surface_descriptor(&io, pointer, 1024, 768, 16).unwrap();
        assert_eq!(descriptor.0, 640);
        assert_eq!(descriptor.1, 480);
        assert_eq!(
            descriptor.2,
            DdrawPixelFormat {
                flags: 0x40,
                bit_count: 16,
                red_mask: 0x7c00,
                green_mask: 0x03e0,
                blue_mask: 0x001f,
                alpha_mask: 0x8000,
            }
        );
        assert_eq!(descriptor.3, DDSCAPS_PRIMARYSURFACE);
        assert_eq!(descriptor.4, 0);
        assert_eq!(descriptor.5, 0);

        // GetSurfaceDesc may be given the same legacy-sized structure. Writing
        // its DDSCAPS field must not touch the first byte beyond the 108-byte
        // caller-owned buffer.
        ddraw_write_desc_fields(
            &mut io,
            pointer,
            108,
            DDSD_CAPS,
            0,
            0,
            0,
            ddraw_default_pixel_format(16),
            None,
            DDSCAPS_PRIMARYSURFACE,
            0xfeed_beef,
        )
        .unwrap();
        assert_eq!(io.read_u32(pointer + 104).unwrap(), DDSCAPS_PRIMARYSURFACE);

        ddraw_write_desc_fields(
            &mut io,
            pointer,
            108,
            DDSD_PIXELFORMAT,
            0,
            0,
            0,
            descriptor.2,
            None,
            0,
            0,
        )
        .unwrap();
        assert_eq!(io.read_u32(pointer + 88).unwrap(), 0x7c00);
        assert_eq!(io.read_u32(pointer + 92).unwrap(), 0x03e0);
        assert_eq!(io.read_u32(pointer + 96).unwrap(), 0x001f);
        assert_eq!(io.read_u32(pointer + 100).unwrap(), 0x8000);
    }

    #[test]
    fn extended_ddsurface_desc_reads_caps2_only_when_present() {
        let pointer = 0x100;
        let mut io = DdrawTestIo::new(pointer as usize + 124);
        io.write_u32(pointer, 124).unwrap();
        io.write_u32(pointer + 4, DDSD_CAPS).unwrap();
        io.write_u32(pointer + 104, DDSCAPS_PRIMARYSURFACE).unwrap();
        io.write_u32(pointer + 108, 0x1234_5678).unwrap();

        let descriptor = ddraw_surface_descriptor(&io, pointer, 1024, 768, 16).unwrap();
        assert_eq!(descriptor.3, DDSCAPS_PRIMARYSURFACE);
        assert_eq!(descriptor.4, 0x1234_5678);

        ddraw_write_desc_fields(
            &mut io,
            pointer,
            124,
            DDSD_CAPS,
            0,
            0,
            0,
            descriptor.2,
            None,
            DDSCAPS_PRIMARYSURFACE,
            0x8765_4321,
        )
        .unwrap();
        assert_eq!(io.read_u32(pointer + 108).unwrap(), 0x8765_4321);
    }

    #[test]
    fn directdraw_16_bit_channel_masks_roundtrip_argb1555_and_argb4444() {
        let mut io = DdrawTestIo::new(0x2000);
        let formats = [
            DdrawPixelFormat {
                flags: 0x40,
                bit_count: 16,
                red_mask: 0x7c00,
                green_mask: 0x03e0,
                blue_mask: 0x001f,
                alpha_mask: 0x8000,
            },
            DdrawPixelFormat {
                flags: 0x40,
                bit_count: 16,
                red_mask: 0x0f00,
                green_mask: 0x00f0,
                blue_mask: 0x000f,
                alpha_mask: 0xf000,
            },
        ];

        for (index, pixel_format) in formats.into_iter().enumerate() {
            let pixels = 0x1000 + index as u32 * 2;
            let surface = DdrawSurface {
                width: 1,
                height: 1,
                pitch: 2,
                bpp: 16,
                pixel_format,
                caps: 0,
                caps2: 0,
                pixels,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: false,
                dc_count: 0,
            };

            // Fully opaque red should decode as red regardless of the 16-bit
            // channel layout, then blue should encode back into that layout.
            let red = pixel_format.alpha_mask | pixel_format.red_mask;
            io.write_bytes(pixels, &(red as u16).to_le_bytes()).unwrap();
            assert_eq!(
                ddraw_surface_to_bgra(&io, &surface, None).unwrap(),
                [0, 0, 255, 255]
            );

            ddraw_bgra_to_surface(&mut io, &surface, &[255, 0, 0, 255], None).unwrap();
            let expected = (pixel_format.alpha_mask | pixel_format.blue_mask) as u16;
            assert_eq!(io.read_bytes(pixels, 2).unwrap(), expected.to_le_bytes());
        }
    }

    #[test]
    fn directdraw_page_lock_nests_and_requires_a_matching_unlock() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io = DdrawTestIo::new(0x1000);
        let mut crt = CrtState::default();
        let (handle, surface) = ddraw_create_surface_object(
            &mut io,
            2,
            2,
            ddraw_default_pixel_format(16),
            DDSCAPS_SYSTEMMEMORY,
            0,
            false,
        )
        .unwrap();
        crt.ddraw.surfaces.insert(handle, surface);
        let mut invoke = |method, flags| {
            let identity = ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{method}")),
            );
            let target = registry.target_address(&identity).unwrap();
            let frame = GuestCallFrame {
                return_address: 0x004a_7be2,
                ecx: 0,
                argument_base: 0,
                arguments: vec![handle, flags],
            };
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap()
        };

        assert_eq!(invoke(37, 1), ProviderReturn::U32(DDERR_INVALIDPARAMS));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DDERR_NOTPAGELOCKED));
        assert_eq!(invoke(37, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(37, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DDERR_NOTPAGELOCKED));
    }

    #[test]
    fn directdraw_hud_blit_clips_paired_coordinates_and_stretches_keyed_pixels() {
        let mut io=DdrawTestIo::new(0x2000);
        let fmt=ddraw_default_pixel_format(16);
        let (_,src)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        let (_,dst)=ddraw_create_surface_object(&mut io,5,1,fmt,0,0,false).unwrap();
        io.write_bytes(src.pixels,&[1,0,2,0,3,0,0xee,0xee]).unwrap();
        io.write_bytes(dst.pixels,&[9,0,9,0,9,0,9,0,9,0,0xaa,0xaa]).unwrap();
        ddraw_copy_rect(&mut io,&dst,(-1,0,2,1),&src,(0,0,3,1),Some(2),None).unwrap();
        assert_eq!(io.read_bytes(dst.pixels,12).unwrap(),[9,0,3,0,9,0,9,0,9,0,0xaa,0xaa]);
        ddraw_copy_rect(&mut io,&dst,(0,0,4,1),&src,(0,0,2,1),Some(2),None).unwrap();
        assert_eq!(io.read_bytes(dst.pixels,12).unwrap(),[1,0,1,0,9,0,9,0,9,0,0xaa,0xaa]);
    }

    #[test]
    fn directdraw_blt_effect_keys_are_temporary_inclusive_ranges(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (src,source)=ddraw_create_surface_object(&mut io,4,1,fmt,0,0,false).unwrap();
        let (dst,dest)=ddraw_create_surface_object(&mut io,4,1,fmt,0,0,false).unwrap();
        let (sp,dp)=(source.pixels,dest.pixels);
        crt.ddraw.surfaces.insert(src,source);
        crt.ddraw.surfaces.insert(dst,dest);
        io.write_bytes(sp,&[1,0,2,0,3,0,4,0]).unwrap();
        let before=[8,0,8,0,9,0,7,0];
        io.write_bytes(dp,&before).unwrap();
        for (off,value) in [(0,100),(84,8),(88,9),(92,2),(96,3)] {
            io.write_u32(0x100+off,value).unwrap();
        }
        let id=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_5".into()));
        let target=registry.target_address(&id).unwrap();
        let invoke=|flags:u32,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![dst,0,src,0,flags,0x100]};
            registry.invoke_with_io(&id,target,&frame,crt,io).unwrap()
        };
        let flags=DDBLT_KEYDESTOVERRIDE|DDBLT_KEYSRCOVERRIDE;
        assert_eq!(invoke(flags,&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_bytes(dp,8).unwrap(),[1,0,8,0,9,0,7,0]);
        assert_eq!(crt.ddraw.surfaces[&src].src_color_key,None);
        assert_eq!(crt.ddraw.surfaces[&dst].dest_color_key,None);
        io.write_bytes(dp,&before).unwrap();
        io.write_u32(0x100+96,1).unwrap(); // inverted source range
        assert_eq!(invoke(flags,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        assert_eq!(invoke(flags|DDBLT_KEYSRC,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        assert_eq!(io.read_bytes(dp,8).unwrap(),before);
    }
