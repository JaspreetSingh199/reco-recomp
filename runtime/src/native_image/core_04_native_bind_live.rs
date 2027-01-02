
#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
pub(crate) fn native_bind_live(paths:&[String])->Result<(),String>{
    let (attach,paths)=match paths.first().map(String::as_str){Some("--probe-crt")=>(1,&paths[1..]),Some("--probe-mfc")=>(2,&paths[1..]),Some("--probe-game")=>(3,&paths[1..]),_=>(0,paths)};
    use crate::dispatch::*;
    use crate::pe::{Symbol,ExportResolution};
    use crate::native_memory::NativeDispatch;
    if paths.is_empty(){return Err("native-bind-live requires local PE paths".into());}
    let mut local_paths=paths.to_vec();
    if attach==3{append_local_messages(&mut local_paths)?;}
    let paths=&local_paths;
    let mut sources=std::collections::BTreeMap::new();
    for path in paths{
        let name=std::path::Path::new(path).file_name().and_then(|n|n.to_str()).ok_or("invalid filename")?.to_ascii_lowercase();
        if sources.insert(name,std::fs::read(path).map_err(|e|e.to_string())?).is_some(){return Err("duplicate module".into());}
    }
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry)?;
    register_bootstrap_user32(&mut registry)?;
    register_bootstrap_gdi32(&mut registry)?;
    register_bootstrap_winmm(&mut registry)?;
    register_bootstrap_dsound(&mut registry)?;
    register_bootstrap_ole32(&mut registry)?;
    register_bootstrap_ddraw(&mut registry)?;
    register_bootstrap_advapi32(&mut registry)?;
    register_bootstrap_avifil32(&mut registry)?;
    register_bootstrap_msvfw32(&mut registry)?;
    register_bootstrap_msvcp50(&mut registry)?;
    if sources.contains_key("iccvid.dll"){register_bootstrap_codec_crt(&mut registry)?;}
    crate::native_memory::register_native_game_providers(&mut registry)?;
    let mut d=NativeDispatch::new(registry);
    let main_path=std::fs::canonicalize(&paths[0]).map_err(|e|e.to_string())?;
    d.set_asset_root(main_path.parent().ok_or("game installation directory missing")?.to_path_buf());
    let main_name=main_path.file_name().and_then(|n|n.to_str()).ok_or("invalid game filename")?.to_owned();
    let sprite_fix=attach==3 && std::env::var("RECOIL_SPRITE_OFFSET_FIX").as_deref()==Ok("1");
    let render_resolution=if attach==3 {std::env::var("RECOIL_RENDER_RESOLUTION").ok()} else {None};
    let ui_requested = if attach == 3 {
        match std::env::var("RECOIL_UI_SCALE") {
            Ok(value) => Some(value.parse::<u32>().map_err(|_| "invalid UI scale percentage")?),
            Err(std::env::VarError::NotPresent) => None,
            Err(_) => return Err("invalid UI scale environment".into()),
        }
    } else { None };
    if let Some(requested) = ui_requested {
        ui_scale_percent(640, 480, requested)?;
        if render_resolution.is_none() {
            return Err("UI scale requires explicit render resolution".into());
        }
    }
    let hud_widen=attach==3 && std::env::var("RECOIL_HUD_WIDEN").as_deref()==Ok("1");
    if hud_widen && render_resolution.is_none(){return Err("HUD widening requires explicit render resolution".into());}
    let mut sprite_verified=false;
    #[cfg(feature="interactive")]
    if attach==3 && (std::env::var_os("RECOIL_FRONTEND").is_some() || std::env::var_os("RECOIL_MSVFW_CODEC").is_some() || sprite_fix || hud_widen || render_resolution.is_some()) {
        // Hash the already-read image bytes, not a second open of the path.
        // Missing sha256sum or a different build leaves normal Start available.
        use std::io::Write;
        let verified=(||->Option<bool>{
            let key=std::path::Path::new(&paths[0]).file_name()?.to_str()?.to_ascii_lowercase();
            let bytes=sources.get(&key)?;
            let mut child=std::process::Command::new("sha256sum")
                .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped())
                .spawn().ok()?;
            let written=child.stdin.take()?.write_all(bytes).is_ok();
            let output=child.wait_with_output().ok()?;
            Some(written && output.status.success() && output.stdout.starts_with(
                b"22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0 "))
        })().unwrap_or(false);
        sprite_verified=verified;
        d.set_frontend_image_verified(verified);
        eprintln!("FRONTEND retail image verified={verified}");
    }
    let guest_main=format!("C:\\{main_name}");
    let explicit_codecs=explicit_msvfw_codec_from_env()?;
    if explicit_codecs.iter().any(|(name,_,_)|name==&main_name.to_ascii_lowercase()){return Err("main game cannot be registered as codec".into());}
    let image_layout=sources.iter().map(|(name,data)|{let pe=Pe::parse(data)?;Ok((name.clone(),(pe.image_base,pe.size_image)))}).collect::<Result<std::collections::BTreeMap<_,_>,String>>()?;
    let mapped_bases=native_codec_base_plan(&image_layout,&explicit_codecs)?;
    d.prepare_com_thunks()?;
    for (name,data) in &sources{
        let pe=Pe::parse(data)?;
        let mut image=MappedImage::from_pe(&pe)?;
        let mapped=mapped_bases[name];
        if mapped!=pe.image_base{
            let (rva,size)=pe.directories.get(5).copied().unwrap_or((0,0));
            image.relocate_to(mapped,rva,size)?;
            eprintln!("NATIVE_CODEC_RELOCATED module={name} preferred={:#x} mapped={mapped:#x}",pe.image_base);
        }
        d.memory.map_image(image.preferred_base,image.bytes(),&plan(&image)?)?;
        let path=paths.iter().find(|p|std::path::Path::new(p).file_name().and_then(|n|n.to_str()).is_some_and(|n|n.eq_ignore_ascii_case(name))).ok_or("missing module path")?;
        let guest_path=if path==&paths[0]{guest_main.clone()}else{format!("C:\\{name}")};
        d.register_image(name,if attach==3{&guest_path}else{path},image.preferred_base,path==&paths[0]);
        for (symbol,rva) in pe.export_names()? {
            if rva!=0 && rva<pe.size_image && native_export_is_direct(&pe.export_named_entry(&symbol)?, pe.size_image){
                d.register_export(image.preferred_base,symbol,image.preferred_base.checked_add(rva).ok_or("export overflow")?);
            }
        }
        for (ordinal,rva) in pe.export_ordinals()? {
            if rva!=0 && rva<pe.size_image && native_export_is_direct(&pe.export_entry(ordinal)?, pe.size_image){
                d.register_export(image.preferred_base,format!("\0#{ordinal}"),image.preferred_base.checked_add(rva).ok_or("export overflow")?);
            }
        }
    }
    #[cfg(feature="interactive")]
    if sprite_verified{
        d.memory.install_difficulty_archive_lookup()?;
        d.memory.install_script_scroll_off_fix()?;
        d.memory.install_pickup_instance_parser()?;
        d.memory.install_scene_skip_input_fix()?;
        d.memory.install_finale_skip()?;
        d.memory.install_palette_attachment_fix()?;
        d.memory.install_paletted_uniform_alpha_fix()?;
        d.memory.install_alpha_bottom_clip_fix()?;
        d.memory.install_simulation_tick_precision_fix()?;
        d.memory.install_cd_selection_guard()?;
        d.memory.install_sound_snapshot_cleanup()?;
        d.install_sound_source_gain()?;
        d.install_retail_warnings()?;
        eprintln!("NATIVE_FINALE_SKIP enabled");
        eprintln!("NATIVE_SCENE_SKIP_INPUT_FIX enabled");
        eprintln!("NATIVE_PICKUP_INSTANCE_PARSER enabled");
        eprintln!("NATIVE_SCRIPT_SCROLL_OFF_FIX enabled");
        eprintln!("NATIVE_DIFFICULTY_ARCHIVE_LOOKUP enabled");
    }
    for (module,stream_type,handler) in &explicit_codecs{
        if !sources.contains_key(module){
            return Err("RECOIL_MSVFW_CODEC module must be explicitly supplied".into());
        }
        d.register_msvfw_codec_export(module,"DriverProc",*stream_type,*handler)?;
        println!("NATIVE_MSVFW_CODEC module={module} stream={stream_type:#010x} handler={handler:#010x} execution=deferred");
    }
    if !explicit_codecs.is_empty(){
        // Exact original image only, on explicit user-supplied codec runs.
        #[cfg(feature="interactive")]
        if sprite_verified{
            d.memory.install_movie_error_guards()?;
            d.memory.install_movie_allocation_guards()?;
            d.memory.install_movie_output_guards()?;
            d.install_movie_audio_clock()?;
            d.memory.install_movie_audio_guards()?;
            eprintln!("NATIVE_MSVFW_ERROR_GUARDS enabled");
        }
    }
    let mut hud_scale=100;
    let mut hud_height=480;
    if let Some(mode)=render_resolution {
        if !sprite_verified {return Err("render resolution requires verified retail image".into());}
        let (width,height)=match mode.as_str(){
            "800x600"=>(800,600),"1024x768"=>(1024,768),
            "1280x720"=>(1280,720),"1280x800"=>(1280,800),
            "1600x900"=>(1600,900),"1920x1080"=>(1920,1080),
            "2560x1440"=>(2560,1440),"3840x2160"=>(3840,2160),
            _=>return Err("unsupported render resolution".into()),
        };
        d.memory.install_render_resolution(width,height)?;
        d.memory.install_custom_screen_origin(width,height)?;
        if width>1024 || height>768 {
            d.memory.install_sensor_half_edges()?;
        }
        hud_height=height;
        if let Some(requested) = ui_requested {
            let effective = ui_scale_percent(width, height, requested)?;
            hud_scale=effective;
            // This call site is the atlas loader immediately before the
            // retail bitmap-font parser; unchanged at original/UI 100 modes.
            if effective>100 {
                d.memory.install_font_atlas_scale(effective)?;
                d.memory.install_ui_group_scale(effective)?;
                d.memory.install_nanite_ui_scale(effective)?;
                d.memory.install_sensor_ui_scale(effective,width,height)?;
                d.memory.install_objective_layout(effective,width,height)?;
                d.memory.install_objective_motion_scale(effective,width,height)?;
                d.memory.install_menu_layout_positions(effective,width,height)?;
                d.memory.install_menu_briefing_geometry(effective,width,height)?;
                d.memory.install_brief_picture_scale(effective,width,height)?;
                d.memory.install_menu_image_scale(effective,width,height)?;
                d.memory.install_menu_button_scale(effective,width,height)?;
                d.memory.install_menu_list_scale(effective,width,height)?;
                d.memory.install_text_button_bounds(effective)?;
                d.memory.install_menu_animation_scale(effective,width,height)?;
                d.memory.install_shield_ui_scale(effective)?;
                d.memory.install_timer_ui_scale(effective)?;
                d.memory.install_hud_stats_text_scale(effective)?;
                eprintln!("NATIVE_BITMAP_FONT_SCALE installed scale={effective}");
            }
            d.set_retail_ui_scale(effective);
            eprintln!("NATIVE_UI_SCALE requested={requested} effective={effective} render={width}x{height} retail_text_fonts=true");
        }
        eprintln!("NATIVE_RENDER_RESOLUTION {width}x{height}");
    }
    if sprite_fix {
        if !sprite_verified {return Err("sprite fix requires verified retail image and interactive build".into());}
        d.memory.install_sprite_offset_fix()?;
        eprintln!("NATIVE_SPRITE_OFFSET_FIX installed");
    }
    if hud_widen {
        if !sprite_verified {return Err("HUD widening requires verified retail image".into());}
        d.memory.install_hud_background_resize(hud_scale,hud_height)?;
        eprintln!("NATIVE_HUD_WIDEN installed scale={hud_scale}");
    }
    d.register_provider_modules()?;
    // Resolve forwarded dynamic exports only against supplied PE images or
    // explicitly admitted runtime providers. Never return interpreter addresses.
    for (name,data) in &sources{
        let pe=Pe::parse(data)?;
        for (symbol,_) in pe.export_names()?{
            if matches!(pe.export_named_entry(&symbol)?.resolution,ExportResolution::Forwarder(_)){
                if let Some(address)=resolve_native_export(&sources,&mapped_bases,&mut d,name,&Symbol::Name(symbol.clone()))?{
                    d.register_export(mapped_bases[name],symbol,address);
                }
            }
        }
        for (ordinal,_) in pe.export_ordinals()?{
            if matches!(pe.export_entry(ordinal)?.resolution,ExportResolution::Forwarder(_)){
                if let Some(address)=resolve_native_export(&sources,&mapped_bases,&mut d,name,&Symbol::Ordinal(ordinal))?{
                    d.register_export(mapped_bases[name],format!("\0#{ordinal}"),address);
                }
            }
        }
    }
    let (mut direct,mut provider,mut pending)=(0u32,0u32,0u32);
    let mut seen=std::collections::BTreeSet::new();
    let mut missing_modules=std::collections::BTreeMap::<String,u32>::new();
    let mut missing_images=std::collections::BTreeSet::new();
    for (name,data) in &sources{
        let pe=Pe::parse(data)?;
        let image=MappedImage::from_pe(&pe)?;
        for dll in pe.imports()?{
            let module=sources.get(&dll.name.to_ascii_lowercase()).map(|b|Pe::parse(b)).transpose()?;
            for (i,symbol) in dll.symbols.iter().enumerate(){
                let rva=dll.first_thunk_rva.checked_add(u32::try_from(i).map_err(|_|"IAT index overflow")?.checked_mul(4).ok_or("IAT overflow")?).ok_or("IAT overflow")?;
                let slot=mapped_bases[name].checked_add(rva).ok_or("IAT address overflow")?;
                image.validate_loader_fixup_va(pe.image_base.checked_add(rva).ok_or("preferred IAT address overflow")?,4)?;
                if slot%4!=0 || !seen.insert(slot){return Err("invalid or duplicate IAT slot".into());}
                let target=if module.is_some(){
                    resolve_native_export(&sources,&mapped_bases,&mut d,&dll.name,symbol)?
                }else{None};
                if let Some(target)=target{
                    d.memory.patch_iat(slot,target)?;
                    direct+=1;
                }else if module.is_none() && d.approved(&ImportIdentity::new(&dll.name,match symbol{Symbol::Name(n)=>crate::compat::ImportSymbol::Name(n.clone()),Symbol::Ordinal(n)=>crate::compat::ImportSymbol::Ordinal(*n)})){
                    let identity=ImportIdentity::new(&dll.name,match symbol{Symbol::Name(n)=>crate::compat::ImportSymbol::Name(n.clone()),Symbol::Ordinal(n)=>crate::compat::ImportSymbol::Ordinal(*n)});
                    let thunk=d.install(provider+1,identity,crate::native_memory::bridge_address(),slot)?;
                    println!("NATIVE_LIVE_PROVIDER image={name} slot={slot:08x} thunk={thunk:08x}");
                    provider+=1;
                }else{
                    missing_images.insert(name.clone());
                    let trap=d.install_missing(slot)?;
                    *missing_modules.entry(dll.name.to_ascii_lowercase()).or_default()+=1;
                    println!("NATIVE_MISSING image={name} dll={} symbol={symbol:?} slot={slot:08x} trap={trap:08x}",dll.name);
                    pending+=1;
                }
            }
        }
    }
    for (dll,count) in missing_modules{println!("NATIVE_MISSING_MODULE dll={dll} slots={count}");}
    if !explicit_codecs.is_empty(){
        let mut pending=explicit_codecs.iter().map(|(module,_,_)|module.clone()).collect::<Vec<_>>();
        let mut visited=std::collections::BTreeSet::new();
        while let Some(name)=pending.pop(){
            if !visited.insert(name.clone()){continue;}
            if missing_images.contains(&name){return Err(format!("VFW codec dependency {name} has unresolved imports; refusing process attach"));}
            if let Some(data)=sources.get(&name){
                let pe=Pe::parse(data)?;
                pending.extend(pe.imports()?.into_iter().map(|dll|dll.name.to_ascii_lowercase()).filter(|dep|sources.contains_key(dep)));
            }
        }
    }
    let main_bytes=std::fs::read(&paths[0]).map_err(|e|e.to_string())?;
    let main_pe=Pe::parse(&main_bytes)?;
    if attach==3{
        if !sources.contains_key("msvcrt.dll") || !sources.contains_key("mfc42.dll"){
            return Err("MSVCRT and MFC42 required for native game probe".into());
        }
        if main_pe.entry_rva==0{return Err("game has no entrypoint".into());}
        let mut graph=std::collections::BTreeMap::new();
        for (name,data) in &sources{
            let pe=Pe::parse(data)?;
            graph.insert(name.clone(),pe.imports()?.into_iter().map(|dll|dll.name.to_ascii_lowercase()).collect());
        }
        let main_key=std::path::Path::new(&paths[0]).file_name().and_then(|n|n.to_str()).ok_or("invalid game filename")?.to_ascii_lowercase();
        let mut entries=Vec::new();
        for name in native_attach_order(&graph,&main_key)?{
            let pe=Pe::parse(&sources[&name])?;
            if pe.entry_rva!=0{
                let base=mapped_bases[&name];
                entries.push((base,base.checked_add(pe.entry_rva).ok_or("DLL entry overflow")?));
            }
        }
        let entry=main_pe.image_base.checked_add(main_pe.entry_rva).ok_or("game entry overflow")?;
        if let Some(paths)=std::env::var_os("RECOIL_NATIVE_REGISTRY"){
            for path in std::env::split_paths(&paths){
                d.import_registry_file(&path)?;
            }
        }
        if std::env::var_os("RECOIL_NATIVE_WINDOW").is_some(){
            #[cfg(feature="interactive")]
            d.enable_window(std::env::var_os("RECOIL_FULLSCREEN").is_some())?;
            #[cfg(not(feature="interactive"))]
            return Err("RECOIL_NATIVE_WINDOW requires the interactive feature".into());
        }
        println!("NATIVE_PROBE execution=game-entry direct={direct} provider={provider} pending={pending}");
        d.probe_game_entry(main_pe.image_base,&guest_main,&entries,entry)?;
        return Ok(());
    }
    if attach!=0{
        let crt=Pe::parse(sources.get("msvcrt.dll").ok_or("MSVCRT required for attach probe")?)?;
        let entry=crt.image_base.checked_add(crt.entry_rva).ok_or("CRT entry overflow")?;
        if crt.entry_rva==0{return Err("CRT has no entrypoint".into());}
        if attach==2 {
            let mfc=Pe::parse(sources.get("mfc42.dll").ok_or("MFC42 required for attach probe")?)?;
            if mfc.entry_rva==0{return Err("MFC has no entrypoint".into());}
            let mfc_entry=mfc.image_base.checked_add(mfc.entry_rva).ok_or("MFC entry overflow")?;
            println!("NATIVE_PROBE execution=crt-mfc-attach");
            return d.probe_dll_sequence(main_pe.image_base,&paths[0],&[(crt.image_base,entry),(mfc.image_base,mfc_entry)]);
        }
        println!("NATIVE_PROBE execution=crt-attach-only");
        return d.probe_dll_attach(main_pe.image_base,&paths[0],crt.image_base,entry);
    }
    d.prepare_process(main_pe.image_base,&paths[0])?;
    println!("NATIVE_LIVE_BIND direct={direct} provider={provider} pending={pending} execution=disabled");
    Ok(())
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_supplied_codec_static_imports_are_admitted(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    register_bootstrap_winmm(&mut registry).unwrap();
    register_bootstrap_dsound(&mut registry).unwrap();
    register_bootstrap_ole32(&mut registry).unwrap();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_bootstrap_avifil32(&mut registry).unwrap();
    register_bootstrap_msvfw32(&mut registry).unwrap();
    register_bootstrap_msvcp50(&mut registry).unwrap();
    register_bootstrap_codec_crt(&mut registry).unwrap();
    crate::native_memory::register_native_game_providers(&mut registry).unwrap();
    let dispatch=crate::native_memory::NativeDispatch::new(registry);
    // PE import names only, not codec code or resources. Union of supplied
    // 32-bit Indeo and Cinepak direct named imports.
    let inventory:&[(&str,&[&str])]=&[
        ("winmm.dll",&["DefDriverProc","timeGetTime"]),
        ("kernel32.dll",&["GetSystemDirectoryA","GlobalUnlock","GlobalHandle","MapViewOfFile","CreateFileMappingA","OpenFileMappingA","GlobalReAlloc","UnmapViewOfFile","CloseHandle","CreateSemaphoreA","WaitForSingleObject","ReleaseSemaphore","OutputDebugStringA","Sleep","GetLastError","GetSystemInfo","FreeLibrary","GetProcAddress","LoadLibraryA","GetModuleHandleA","WritePrivateProfileStringA","GetVersion","GlobalAlloc","GlobalFree","GetModuleFileNameA","InitializeCriticalSection","DeleteCriticalSection","InterlockedIncrement","InterlockedDecrement","VirtualAlloc","VirtualFree","WideCharToMultiByte","GetACP","GetCurrentThreadId","GetVersionExA","DisableThreadLibraryCalls","lstrlenA","GetShortPathNameA","LocalHandle","RtlUnwind","GetCommandLineA","TlsSetValue","TlsAlloc","IsBadReadPtr","GlobalLock","TlsGetValue","RaiseException","ExitProcess","HeapFree","TerminateProcess","GetCurrentProcess","SetHandleCount","GetStdHandle","GetFileType","GetStartupInfoA","GetCPInfo","GetOEMCP","FreeEnvironmentStringsA","FreeEnvironmentStringsW","GetEnvironmentStrings","GetEnvironmentStringsW","HeapDestroy","HeapCreate","WriteFile","SetUnhandledExceptionFilter","IsBadWritePtr","IsBadCodePtr","LocalAlloc","LCMapStringA","LCMapStringW","GetStringTypeA","GetStringTypeW","GetLocaleInfoA","GetLocaleInfoW","FlushFileBuffers","SetStdHandle","SetFilePointer","LocalLock","MultiByteToWideChar","QueryPerformanceCounter","QueryPerformanceFrequency","FindResourceA","LoadResource","LockResource","FreeResource","EnterCriticalSection","LeaveCriticalSection","LocalUnlock","LocalFree","TlsFree","SetLastError","HeapAlloc","GetModuleHandleW","GetTickCount","HeapReAlloc"]),
        ("user32.dll",&["GetDesktopWindow","BeginPaint","PostMessageA","wsprintfA","SendMessageA","EnableWindow","GetDlgItem","SetWindowTextA","WinHelpA","ShowWindow","SetFocus","MessageBoxA","SetWindowPos","OffsetRect","MapWindowPoints","GetClientRect","CheckRadioButton","IsRectEmpty","CreateDialogParamA","MoveWindow","InvalidateRect","DestroyWindow","DefWindowProcA","LoadStringW","LoadBitmapA","GetWindowRect","EndPaint","SetDlgItemTextA","EndDialog","GetDC","ReleaseDC","SetDlgItemInt","CheckDlgButton","GetFocus","GetDlgCtrlID","IsDlgButtonChecked","GetDlgItemInt","GetWindowLongA","SetWindowLongA","wvsprintfA","DialogBoxParamA","LoadStringA"]),
        ("gdi32.dll",&["DeleteDC","SelectObject","CreateCompatibleDC","GetObjectA","GetSystemPaletteEntries","BitBlt"]),
        ("advapi32.dll",&["RegCreateKeyExA","RegSetValueA","RegCloseKey","RegOpenKeyExA","RegSetValueExA","RegDeleteKeyA","RegQueryValueExA","RegQueryValueA","RegOpenKeyA","RegCreateKeyA","RegDeleteValueA","RegEnumKeyExA"]),
        ("ole32.dll",&["CoCreateInstance","CoTaskMemAlloc","CoUninitialize","CoFreeUnusedLibraries","CoInitialize","CoTaskMemFree","StringFromGUID2"]),
        ("ntdll.dll",&["_vsnprintf"]),
        ("ucrtbase.dll",&["__acrt_iob_func","__stdio_common_vsprintf","_strdup","free","fwrite","getenv","isprint","malloc","memcmp","memcpy","memmove","strchr","strcmp","strcspn","strlen"]),
    ];
    for (dll,names) in inventory{
        for name in *names{
            let identity=ImportIdentity::new(dll,ImportSymbol::Name((*name).into()));
            assert!(dispatch.approved(&identity),"unadmitted codec import {dll}!{name}");
        }
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_image_explicit_codecs_plan_only_relocates_conflicts(){
    let codecs=parse_explicit_msvfw_codecs("Ir50_32.dll:vidc:IV50,iccvid.dll:vidc:cvid").unwrap();
    assert_eq!(codecs[0].0,"ir50_32.dll");assert_eq!(codecs.len(),2);
    assert!(parse_explicit_msvfw_codecs("x.dll:vidc:IV50,y.dll:vidc:IV50").is_err());
    assert!(parse_explicit_msvfw_codecs("a/x.dll:vidc:IV50").is_err());
    let images=std::collections::BTreeMap::from([
        ("game.exe".to_owned(),(0x00400000,0x00400000)),
        ("ir50_32.dll".to_owned(),(0x10000000,0xbe000)),
        ("iccvid.dll".to_owned(),(0x10000000,0x24000)),
        ("fixed.dll".to_owned(),(0x60000000,0x20000)),
    ]);
    let bases=native_codec_base_plan(&images,&codecs).unwrap();
    assert_eq!(bases["game.exe"],0x00400000);assert_eq!(bases["ir50_32.dll"],0x10000000);
    assert_eq!(bases["iccvid.dll"],0x60020000);assert_eq!(bases["fixed.dll"],0x60000000);
    assert!(native_codec_base_plan(&images,&[]).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_image_attach_order_is_dependency_first(){
    let graph=std::collections::BTreeMap::from([
        ("game.exe".to_owned(),vec!["mfc42.dll".to_owned(),"msvcp50.dll".to_owned()]),
        ("mfc42.dll".to_owned(),vec!["msvcrt.dll".to_owned(),"kernel32.dll".to_owned()]),
        ("msvcp50.dll".to_owned(),vec!["msvcrt.dll".to_owned()]),
        ("msvcrt.dll".to_owned(),vec![]),
    ]);
    assert_eq!(native_attach_order(&graph,"game.exe").unwrap(),vec!["msvcrt.dll","mfc42.dll","msvcp50.dll"]);
    let mut cyclic=graph;
    cyclic.get_mut("msvcrt.dll").unwrap().push("mfc42.dll".into());
    assert!(native_attach_order(&cyclic,"game.exe").is_err());
}

#[cfg(test)]
#[test]
fn native_image_forwarder_parses_names_ordinals_and_rejects_paths(){
    use crate::pe::Symbol;
    assert_eq!(parse_native_forwarder("KERNEL32.Sleep").unwrap(),("kernel32.dll".into(),Symbol::Name("Sleep".into())));
    assert_eq!(parse_native_forwarder("other.dll.#42").unwrap(),("other.dll".into(),Symbol::Ordinal(42)));
    assert!(parse_native_forwarder("other.#65536").is_err());
    assert!(parse_native_forwarder("other.").is_err());
    assert!(parse_native_forwarder("C:\\other.Func").is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_optional_module_discovery_uses_only_local_files(){
    let root=std::env::temp_dir().join(format!("recoil-native-module-{}",std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let game=root.join("fixture.exe");
    std::fs::write(&game,b"synthetic").unwrap();
    let mut paths=vec![game.to_str().unwrap().to_owned()];
    append_local_messages(&mut paths).unwrap();
    assert_eq!(paths.len(),1);
    let messages=root.join("MESSAGES.DLL");
    std::fs::write(&messages,b"synthetic").unwrap();
    append_local_messages(&mut paths).unwrap();
    assert_eq!(paths.len(),2);
    assert_eq!(std::path::Path::new(&paths[1]),messages.canonicalize().unwrap());
    append_local_messages(&mut paths).unwrap();
    assert_eq!(paths.len(),2);
    std::fs::write(root.join("messages.dll"),b"ambiguous").unwrap();
    paths.truncate(1);
    assert!(append_local_messages(&mut paths).is_err());
    std::fs::remove_dir_all(root).unwrap();
}


// UI scale policy, independent of host window size and 3D projection.
// Percentage is explicit; original video modes retain retail layout.
#[allow(dead_code)]
pub(crate) fn ui_scale_percent(width: u32, height: u32, requested: u32) -> Result<u32, String> {
    if !(100..=300).contains(&requested) {
        return Err("UI scale must be between 100 and 300 percent".into());
    }
    let cap = if width <= 1024 && height <= 768 {
        100
    } else if height < 900 {
        100
    } else if height < 1440 {
        200
    } else if height < 2160 {
        250
    } else {
        300
    };
    Ok(requested.min(cap))
}

#[test]
fn ui_scale_policy_preserves_retail_and_caps_high_resolution() {
    for (w, h, cap) in [(640,480,100), (1024,768,100),
        (1280,720,100), (1280,800,100), (1920,1080,200),
        (2560,1440,250), (3840,2160,300)] {
        assert_eq!(ui_scale_percent(w,h,300).unwrap(),cap);
        assert_eq!(ui_scale_percent(w,h,100).unwrap(),100);
    }
    assert_eq!(ui_scale_percent(1920,1080,150).unwrap(),150);
    assert!(ui_scale_percent(1920,1080,99).is_err());
    assert!(ui_scale_percent(1920,1080,301).is_err());
}


// Scale both rectangle endpoints about an explicit layout anchor.
// Signed coordinates are retained until the existing clipping stage.
#[allow(dead_code)]
pub(crate) fn ui_scale_axis(start: i32, end: i32, anchor: i32, percent: u32) -> Result<(i32, i32), String> {
    if start > end || !(100..=300).contains(&percent) {
        return Err("invalid UI scale rectangle".into());
    }
    let transform = |value: i32| -> Result<i32, String> {
        let delta = (i64::from(value) - i64::from(anchor)) * i64::from(percent);
        let rounded = if delta < 0 { (delta - 50) / 100 } else { (delta + 50) / 100 };
        i32::try_from(i64::from(anchor) + rounded).map_err(|_| "UI coordinate overflow".into())
    };
    Ok((transform(start)?, transform(end)?))
}

#[test]
fn ui_scale_axis_preserves_anchors_and_signed_clipping() {
    assert_eq!(ui_scale_axis(10,110,0,200).unwrap(), (20,220));
    assert_eq!(ui_scale_axis(1810,1910,1920,200).unwrap(), (1700,1900));
    assert_eq!(ui_scale_axis(910,1010,960,200).unwrap(), (860,1060));
    assert_eq!(ui_scale_axis(970,1070,1080,200).unwrap(), (860,1060));
    assert_eq!(ui_scale_axis(-10,10,0,150).unwrap(), (-15,15));
    assert_eq!(ui_scale_axis(-1,1,0,150).unwrap(), (-2,2));
    assert_eq!(ui_scale_axis(17,29,960,100).unwrap(), (17,29));
    assert!(ui_scale_axis(10,0,0,200).is_err());
    assert!(ui_scale_axis(i32::MAX,i32::MAX,0,300).is_err());
}
