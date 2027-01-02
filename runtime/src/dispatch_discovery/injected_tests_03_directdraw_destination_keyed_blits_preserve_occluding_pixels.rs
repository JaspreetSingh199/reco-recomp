
    #[test]
    fn directdraw_destination_keyed_blits_preserve_occluding_pixels() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (src_handle,mut src)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        let (dst_handle,dst)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        let src_pixels=src.pixels;
        let dst_pixels=dst.pixels;
        src.src_color_key=Some(2);
        let before=[9,0,9,0,8,0,0xaa,0xaa];
        io.write_bytes(src_pixels,&[1,0,2,0,3,0,0xbb,0xbb]).unwrap();
        io.write_bytes(dst_pixels,&before).unwrap();
        crt.ddraw.surfaces.insert(src_handle,src);
        crt.ddraw.surfaces.insert(dst_handle,dst);
        let blt=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_5".into()));
        let fast=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_7".into()));
        for (identity,args) in [
            (blt,vec![dst_handle,0,src_handle,0,DDBLT_KEYSRC|DDBLT_KEYDEST,0]),
            (fast,vec![dst_handle,0,0,src_handle,0,DDBLTFAST_SRCCOLORKEY|DDBLTFAST_DESTCOLORKEY]),
        ] {
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args};
            crt.ddraw.surfaces.get_mut(&dst_handle).unwrap().dest_color_key=None;
            io.write_bytes(dst_pixels,&before).unwrap();
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(DDERR_NOCOLORKEY));
            assert_eq!(io.read_bytes(dst_pixels,8).unwrap(),before);
            crt.ddraw.surfaces.get_mut(&dst_handle).unwrap().dest_color_key=Some(9);
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(DD_OK));
            assert_eq!(io.read_bytes(dst_pixels,8).unwrap(),[1,0,9,0,8,0,0xaa,0xaa]);
        }
        let src=&crt.ddraw.surfaces[&src_handle];
        let dst=&crt.ddraw.surfaces[&dst_handle];
        // Clipping preserves the original stretch mapping: the first
        // destination pixel samples opaque source, the next two sample key 2.
        io.write_bytes(dst_pixels,&[9,0,8,0,9,0,0xaa,0xaa]).unwrap();
        ddraw_copy_rect(&mut io,dst,(-1,0,5,1),src,(0,0,3,1),Some(2),Some(9)).unwrap();
        assert_eq!(io.read_bytes(dst_pixels,8).unwrap(),[1,0,8,0,9,0,0xaa,0xaa]);
    }

    #[test]
    fn directdraw_hud_self_blit_snapshots_vertical_overlap() {
        let mut io=DdrawTestIo::new(0x2000);
        let (_,s)=ddraw_create_surface_object(&mut io,1,3,ddraw_default_pixel_format(16),0,0,false).unwrap();
        io.write_bytes(s.pixels,&[1,0,0,0,2,0,0,0,3,0,0,0]).unwrap();
        ddraw_copy_rect(&mut io,&s,(0,1,1,3),&s,(0,0,1,2),None,None).unwrap();
        assert_eq!(io.read_bytes(s.pixels,12).unwrap(),[1,0,0,0,1,0,0,0,2,0,0,0]);
    }

    #[test]
    fn directdraw_wide_dc_honors_masks_and_preserves_padding_and_unused_bits() {
        let mut io=DdrawTestIo::new(0x2000);
        for bpp in [24,32] {
            let mut fmt=ddraw_default_pixel_format(bpp);
            // In this valid RGB ordering the red byte is lowest, not highest.
            fmt.red_mask=0x000000ff;
            fmt.blue_mask=0x00ff0000;
            let (_,surface)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
            let before=if bpp==24 {vec![0x11,0x22,0x33,0x44,0x55,0x66,0xab,0xcd]}
                else {vec![0x11,0x22,0x33,0x7a,0x44,0x55,0x66,0x8b]};
            io.write_bytes(surface.pixels,&before).unwrap();
            let mut bgra=ddraw_surface_to_bgra(&io,&surface,None).unwrap();
            assert_eq!(bgra,[0x33,0x22,0x11,255,0x66,0x55,0x44,255]);
            bgra[4..8].copy_from_slice(&[0xdd,0xcc,0xbb,255]);
            ddraw_bgra_to_surface(&mut io,&surface,&bgra,None).unwrap();
            let mut expected=before.clone();
            let at=if bpp==24 {3}else{4};
            expected[at..at+3].copy_from_slice(&[0xbb,0xcc,0xdd]);
            assert_eq!(io.read_bytes(surface.pixels,8).unwrap(),expected);
        }
        let mut fmt=ddraw_default_pixel_format(32);
        fmt.red_mask=0x3ff0_0000;fmt.green_mask=0x000f_fc00;fmt.blue_mask=0x0000_03ff;fmt.alpha_mask=0xc000_0000;
        let (_,surface)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
        let before=[0x3ff0_0000u32,0x8000_03ffu32];
        let bytes=before.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
        io.write_bytes(surface.pixels,&bytes).unwrap();
        let mut bgra=ddraw_surface_to_bgra(&io,&surface,None).unwrap();
        assert_eq!(bgra,[0,0,255,255,255,0,0,255]);
        bgra[4..8].copy_from_slice(&[0,255,0,255]);
        ddraw_bgra_to_surface(&mut io,&surface,&bgra,None).unwrap();
        assert_eq!(io.read_u32(surface.pixels).unwrap(),before[0]); // unchanged native alpha
        assert_eq!(io.read_u32(surface.pixels+4).unwrap(),0xc00f_fc00);
        fmt.blue_mask=fmt.red_mask;
        assert!(ddraw_wide_rgb_masks(fmt,32).is_err());
        fmt.blue_mask=0x8000_0001;
        assert!(ddraw_wide_rgb_masks(fmt,32).is_err());
    }

    #[test]
    fn directdraw_hud_dc_preserves_untouched_alpha_word_and_padding() {
        let mut io=DdrawTestIo::new(0x2000);
        let mut fmt=ddraw_default_pixel_format(16);
        fmt.red_mask=0x7c00; fmt.green_mask=0x03e0; fmt.blue_mask=0x001f; fmt.alpha_mask=0x8000;
        let (_,s)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        io.write_bytes(s.pixels,&[0,0,0,0,0,0,0xab,0xcd]).unwrap();
        let mut bgra=ddraw_surface_to_bgra(&io,&s,None).unwrap();
        bgra[4..8].copy_from_slice(&[0,255,0,255]);
        ddraw_bgra_to_surface(&mut io,&s,&bgra,None).unwrap();
        assert_eq!(io.read_bytes(s.pixels,8).unwrap(),[0,0,0xe0,0x83,0,0,0xab,0xcd]);
        // RGB555 has an unused high bit rather than an alpha channel.
        fmt.alpha_mask=0;
        let (_,s)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        io.write_bytes(s.pixels,&[0,0,0,0x80,0,0,0xab,0xcd]).unwrap();
        let mut bgra=ddraw_surface_to_bgra(&io,&s,None).unwrap();
        bgra[4..8].copy_from_slice(&[0,255,0,255]);
        ddraw_bgra_to_surface(&mut io,&s,&bgra,None).unwrap();
        assert_eq!(io.read_bytes(s.pixels,8).unwrap(),[0,0,0xe0,0x83,0,0,0xab,0xcd]);
    }

    #[test]
    fn retail_fallback_sprite_uses_effective_scale_and_excludes_measured_draws() {
        let mut io=DdrawTestIo::new(0x1000);
        let format=ddraw_default_pixel_format(16);
        let (_,src)=ddraw_create_surface_object(&mut io,16,8,format,0,0,false).unwrap();
        // This is a geometry-only test: do not allocate a full framebuffer.
        let mut dest=src.clone();
        dest.width=1920; dest.height=1080;
        let rect=(10,10,26,18);
        let raw=Some((0,0,16,8));
        let transform=|scale,origin,self_copy| retail_fallback_sprite_rect(scale,0x004a_6b0d,origin,self_copy,&src,&dest,raw,rect);
        assert_eq!(transform(100,None,false),None);
        assert_eq!(transform(200,None,false),Some((20,20,52,36)));
        assert_eq!(transform(200,Some(0x004b_b4fe),false),None);
        assert_eq!(transform(200,Some(0x004b_3fe5),false),None);
        assert_eq!(transform(200,None,true),None);
        let mut retail=dest.clone();retail.width=640;retail.height=480;
        assert_eq!(retail_fallback_sprite_rect(200,0x004a_6b0d,None,false,&src,&retail,raw,rect),None);
    }

    #[test]
    fn directdraw_blt_source_key_preserves_matching_destination_pixels() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io = DdrawTestIo::new(0x1000);
        let mut crt = CrtState::default();
        let format = ddraw_default_pixel_format(16);
        let (source, src) =
            ddraw_create_surface_object(&mut io, 2, 1, format, 0, 0, false).unwrap();
        let (destination, dst) =
            ddraw_create_surface_object(&mut io, 2, 1, format, 0, 0, false).unwrap();
        io.write_bytes(src.pixels, &[0x1f, 0, 0xe0, 7]).unwrap();
        io.write_bytes(dst.pixels, &[0, 0xf8, 0, 0xf8]).unwrap();
        let destination_pixels = dst.pixels;
        crt.ddraw.surfaces.insert(destination, dst);
        crt.ddraw.surfaces.insert(source, src);
        let identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_5".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x004a_6b0d,
            ecx: 0,
            argument_base: 0,
            arguments: vec![
                destination,
                0,
                source,
                0,
                DDBLT_WAIT | DDBLT_ASYNC | DDBLT_KEYSRC,
                0,
            ],
        };

        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DDERR_NOCOLORKEY)
        );
        let desc = 0x100;
        io.write_u32(desc, 108).unwrap();
        io.write_u32(
            desc + 4,
            DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_CKSRCBLT | DDSD_CKDESTBLT,
        )
        .unwrap();
        io.write_u32(desc+48,0xf800).unwrap();
        io.write_u32(desc+52,0xf800).unwrap();
        io.write_u32(desc + 8, 1).unwrap();
        io.write_u32(desc + 12, 2).unwrap();
        io.write_u32(desc + 104, DDSCAPS_SYSTEMMEMORY).unwrap();
        let create = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let result = registry
            .invoke_with_io(
                &create,
                registry.target_address(&create).unwrap(),
                &GuestCallFrame {
                    return_address: 0x004a_8462,
                    ecx: 0,
                    argument_base: 0,
                    arguments: vec![0, desc, 0x200, 0],
                },
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(DD_OK));
        let keyed_source = io.read_u32(0x200).unwrap();
        let keyed = &crt.ddraw.surfaces[&keyed_source];
        assert_eq!(keyed.src_color_key, Some(0));
        assert_eq!(keyed.dest_color_key, Some(0xf800));
        io.write_bytes(keyed.pixels, &[0, 0, 0xe0, 7]).unwrap();
        let get_desc=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_22".into()));
        let output=0x300;
        io.write_u32(output,108).unwrap();
        assert_eq!(registry.invoke_with_io(&get_desc,registry.target_address(&get_desc).unwrap(),
            &GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![keyed_source,output]},
            &mut crt,&mut io).unwrap(),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_u32(output+4).unwrap()&(DDSD_CKDESTBLT|DDSD_CKSRCBLT),DDSD_CKDESTBLT|DDSD_CKSRCBLT);
        assert_eq!(io.read_u32(output+48).unwrap(),0xf800);
        assert_eq!(io.read_u32(output+52).unwrap(),0xf800);
        assert_eq!(io.read_u32(output+64).unwrap(),0);
        assert_eq!(io.read_u32(output+68).unwrap(),0);
        let mut frame = frame;
        frame.arguments[2] = keyed_source;
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            io.read_bytes(destination_pixels, 4).unwrap(),
            [0, 0xf8, 0xe0, 7]
        );
        assert_eq!(crt.ddraw.primary_copies, 0); // offscreen
        crt.ddraw.primary = destination;
        assert_eq!(registry.invoke_with_io(&identity, target, &frame, &mut crt, &mut io).unwrap(), ProviderReturn::U32(DD_OK));
        assert_eq!(crt.ddraw.primary_copies, 1);
        frame.arguments[2] = source; // no source key: rejected
        assert_eq!(registry.invoke_with_io(&identity, target, &frame, &mut crt, &mut io).unwrap(), ProviderReturn::U32(DDERR_NOCOLORKEY));
        assert_eq!(crt.ddraw.primary_copies, 1);
    }

    #[test]
    fn directdraw_surface_getdc_stages_rgb565_and_releases_back_to_surface() {
        let mut crt = CrtState::default();
        let surface_handle = 0x7100;
        let surface = DdrawSurface {
            width: 1,
            height: 1,
            pitch: 2,
            bpp: 16,
            pixel_format: ddraw_default_pixel_format(16),
            caps: 0,
            caps2: 0,
            pixels: 0x1000,
            locked: false,
            lost: false,
            attached: Vec::new(),
            palette: 0,
            src_color_key: None,
            dest_color_key: None,
            is_primary: false,
            dc_count: 0,
        };
        crt.ddraw.surfaces.insert(surface_handle, surface);
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &0xf800u16.to_le_bytes()).unwrap();

        let hdc = ddraw_surface_get_dc(&mut crt, &mut io, surface_handle).unwrap();
        let dc = match crt.gdi_objects.get(&hdc).unwrap() {
            GdiObject::Dc(dc) => dc,
            other => panic!("expected GDI DC, got {other:?}"),
        };
        let bitmap = match crt.gdi_objects.get(&dc.bitmap).unwrap() {
            GdiObject::Bitmap(bitmap) => bitmap,
            other => panic!("expected GDI bitmap, got {other:?}"),
        };
        assert_eq!(bitmap.bpp, 32);
        assert_eq!(io.read_bytes(bitmap.pixels, 4).unwrap(), [0, 0, 255, 255]);

        // Simulate GDI drawing a blue pixel into the staging bitmap.
        io.write_bytes(bitmap.pixels, &[255, 0, 0, 255]).unwrap();
        assert_eq!(
            ddraw_surface_release_dc(&mut crt, &mut io, surface_handle, hdc).unwrap(),
            DD_OK
        );
        assert_eq!(io.read_bytes(0x1000, 2).unwrap(), 0x001fu16.to_le_bytes());
        assert_eq!(crt.ddraw.surfaces[&surface_handle].dc_count, 0);
        assert!(!crt.ddraw.surface_dcs.contains_key(&surface_handle));
        assert!(!crt.gdi_objects.contains_key(&hdc));
        assert!(io.allocations.is_empty());
    }
    #[test]
    fn directdraw_dc_teardown_reclaims_staging_and_rejects_generic_deletion() {
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x2000);
        for destroy in [false,true] {
            let (handle,surface)=ddraw_create_surface_object(&mut io,2,1,ddraw_default_pixel_format(16),0,0,false).unwrap();
            let pixels=surface.pixels;
            let vtable=io.read_u32(handle).unwrap();
            crt.ddraw.surface_allocations.insert(handle,(pixels,vtable));
            crt.ddraw.surfaces.insert(handle,surface);
            let hdc=ddraw_surface_get_dc(&mut crt,&mut io,handle).unwrap();
            let dc=crt.ddraw.surface_dcs[&handle].clone();
            crt.gdi_dc_brushes.insert(hdc,0x1234);
            // Generic GDI deletion cannot invalidate a DirectDraw-owned DC.
            assert!(!gdi_delete_dc(&mut crt,hdc));
            assert!(!gdi_delete_object(&mut io,&mut crt,dc.bitmap).unwrap());
            io.write_bytes(dc.staging_pixels,&[255,0,0,255]).unwrap();
            if destroy {
                ddraw_destroy_surface_object(&mut crt,&mut io,handle).unwrap();
                // The backing no longer exists: destruction does not write.
                assert_eq!(io.read_bytes(pixels,2).unwrap(),[0,0]);
            } else {
                assert_eq!(ddraw_surface_release_dc(&mut crt,&mut io,handle,hdc).unwrap(),DD_OK);
                assert_eq!(io.read_bytes(pixels,2).unwrap(),0x001fu16.to_le_bytes());
                ddraw_destroy_surface_object(&mut crt,&mut io,handle).unwrap();
            }
            assert!(!crt.gdi_objects.contains_key(&hdc));
            assert!(!crt.gdi_objects.contains_key(&dc.bitmap));
            assert!(!crt.gdi_dc_brushes.contains_key(&hdc));
            assert!(!crt.ddraw.surface_dcs.contains_key(&handle));
            assert!(io.allocations.is_empty());
        }
    }

    #[test]
    fn directdraw_palette_attachment_balances_references_and_allocations() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let invoke=|name:&str,args:Vec<u32>,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(name.into()));
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args};
            registry.invoke_with_io(&identity,target,&frame,crt,io).unwrap()
        };
        assert_eq!(invoke("DirectDrawCreate",vec![0,0x100,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        let dd=io.read_u32(0x100).unwrap();
        for out in [0x104,0x108] {
            assert_eq!(invoke("__com_IDirectDraw_CreatePalette",vec![dd,4,0x400,out,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        }
        let p=io.read_u32(0x104).unwrap();
        let q=io.read_u32(0x108).unwrap();
        let pv=io.read_u32(p).unwrap();
        let qv=io.read_u32(q).unwrap();
        let (handle,surface)=ddraw_create_surface_object(&mut io,2,2,ddraw_default_pixel_format(8),0,0,false).unwrap();
        crt.ddraw.surfaces.insert(handle,surface);
        let set="__com_IDirectDrawSurface_31";
        let release="__com_IDirectDrawPalette_2";
        for _ in 0..2 {
            assert_eq!(invoke(set,vec![handle,p],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
            assert_eq!(io.read_u32(p+4).unwrap(),2);
        }
        assert_eq!(invoke(release,vec![p],&mut crt,&mut io),ProviderReturn::U32(1));
        assert_eq!(invoke(set,vec![handle,q],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert!(!crt.ddraw.palettes.contains_key(&p));
        assert!(!io.allocations.contains_key(&p));
        assert!(!io.allocations.contains_key(&pv));
        assert_eq!(io.read_u32(q+4).unwrap(),2);
        assert_eq!(invoke(set,vec![handle,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_u32(q+4).unwrap(),1);
        assert_eq!(invoke(set,vec![handle,q],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(release,vec![q],&mut crt,&mut io),ProviderReturn::U32(1));
        ddraw_destroy_surface_object(&mut crt,&mut io,handle).unwrap();
        assert!(!crt.ddraw.palettes.contains_key(&q));
        assert!(!io.allocations.contains_key(&q));
        assert!(!io.allocations.contains_key(&qv));
    }

    #[test]
    fn directdraw_surface_getcaps_respects_interface_structure_size() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (base,surface)=ddraw_create_surface_object(&mut io,2,2,fmt,0x40,0x100,false).unwrap();
        crt.ddraw.surfaces.insert(base,surface);
        let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_14".into()));
        let target=registry.target_address(&identity).unwrap();
        for version in 1..=4 {
            let view=ddraw_surface_interface_handle(&mut crt,&mut io,base,version).unwrap();
            io.write_bytes(0x100,&[0xaa;20]).unwrap();
            let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:vec![view,0x100]};
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(DD_OK));
            assert_eq!(io.read_u32(0x100).unwrap(),0x40);
            if version<4 {
                assert_eq!(io.read_bytes(0x104,16).unwrap(),[0xaa;16]);
            } else {
                assert_eq!(io.read_u32(0x104).unwrap(),0x100);
                assert_eq!(io.read_bytes(0x108,8).unwrap(),[0;8]);
                assert_eq!(io.read_u32(0x110).unwrap(),0xaaaaaaaa);
            }
        }
    }

    #[test]
    fn directdraw_colorfill_uses_actual_pe32_ddbltfx_fill_union() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (dst,dest)=ddraw_create_surface_object(&mut io,2,2,fmt,0,0,false).unwrap();
        let pixels=dest.pixels;
        let pitch=dest.pitch;
        crt.ddraw.surfaces.insert(dst,dest);
        let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_5".into()));
        let target=registry.target_address(&identity).unwrap();
        let fill=|source:u32,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let frame=GuestCallFrame{return_address:0x004a825b,ecx:0,argument_base:0,
                arguments:vec![dst,0,source,0,DDBLT_WAIT|DDBLT_COLORFILL,0x100]};
            registry.invoke_with_io(&identity,target,&frame,crt,io).unwrap()
        };
        io.write_u32(0x100,100).unwrap();
        io.write_u32(0x100+48,0x780014d6).unwrap(); // unrelated Z-source union
        io.write_u32(0x100+80,0x000007e0).unwrap();
        assert_eq!(fill(0,&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        for y in 0..2 {
            assert_eq!(io.read_bytes(pixels+y*pitch,4).unwrap(),[0xe0,0x07,0xe0,0x07]);
        }
        io.write_u32(0x100,83).unwrap();
        io.write_u32(0x100+80,0xf800).unwrap();
        assert_eq!(fill(0,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        io.write_u32(0x100,100).unwrap();
        assert_eq!(fill(dst,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        for y in 0..2 {
            assert_eq!(io.read_bytes(pixels+y*pitch,4).unwrap(),[0xe0,0x07,0xe0,0x07]);
        }
    }

    #[test]
    fn directdraw_blits_respect_busy_lost_and_removed_keys() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (src,source)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
        let (dst,mut dest)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
        let pixels=dest.pixels;
        dest.attached.push(src);
        crt.ddraw.surfaces.insert(src,source);
        crt.ddraw.surfaces.insert(dst,dest);
        let invoke=|index:usize,args:Vec<u32>,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")));
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame{return_address:0x00401000,ecx:0,argument_base:0,arguments:args};
            registry.invoke_with_io(&identity,target,&frame,crt,io).unwrap()
        };
        io.write_u32(0x100,5).unwrap(); io.write_u32(0x104,5).unwrap();
        assert_eq!(invoke(29,vec![src,DDCKEY_SRCBLT,0x100],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(29,vec![src,DDCKEY_SRCBLT,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(16,vec![src,DDCKEY_SRCBLT,0x100],&mut crt,&mut io),ProviderReturn::U32(DDERR_NOCOLORKEY));
        assert_eq!(invoke(5,vec![dst,0,src,0,DDBLT_KEYSRC,0],&mut crt,&mut io),ProviderReturn::U32(DDERR_NOCOLORKEY));
        io.write_u32(pixels,0x1234_5678).unwrap();
        for (method,args) in [(5,vec![dst,0,src,0,0,0]),(7,vec![dst,0,0,src,0,0]),(11,vec![dst,src,0])] {
            crt.ddraw.surfaces.get_mut(&src).unwrap().locked=true;
            assert_eq!(invoke(method,args.clone(),&mut crt,&mut io),ProviderReturn::U32(DDERR_SURFACEBUSY));
            crt.ddraw.surfaces.get_mut(&src).unwrap().locked=false;
            crt.ddraw.surfaces.get_mut(&dst).unwrap().dc_count=1;
            assert_eq!(invoke(method,args.clone(),&mut crt,&mut io),ProviderReturn::U32(DDERR_SURFACEBUSY));
            crt.ddraw.surfaces.get_mut(&dst).unwrap().dc_count=0;
            crt.ddraw.surfaces.get_mut(&src).unwrap().lost=true;
            assert_eq!(invoke(method,args.clone(),&mut crt,&mut io),ProviderReturn::U32(DDERR_SURFACELOST));
            crt.ddraw.surfaces.get_mut(&src).unwrap().lost=false;
            assert_eq!(io.read_u32(pixels).unwrap(),0x1234_5678);
        }
        assert_eq!(invoke(5,vec![dst,0,src,0,0,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_u32(pixels).unwrap(),0);
    }
