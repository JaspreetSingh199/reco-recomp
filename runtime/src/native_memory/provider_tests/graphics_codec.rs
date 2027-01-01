#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_primary_frame_uses_existing_rgb565_conversion(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let pixels=d.memory.allocate(4).unwrap();
    d.memory.write_bytes(pixels,&[0,0xf8,0x1f,0]).unwrap();
    let handle=0x1234;
    d.crt.ddraw.primary=handle;
    d.crt.ddraw.surfaces.insert(handle,DdrawSurface{
        width:2,height:1,pitch:4,bpp:16,
        pixel_format:DdrawPixelFormat{flags:0x40,bit_count:16,red_mask:0xf800,green_mask:0x07e0,blue_mask:0x001f,alpha_mask:0},
        caps:0,caps2:0,pixels,locked:false,lost:false,attached:vec![],palette:0,
        src_color_key:None,dest_color_key:None,is_primary:true,dc_count:0,
    });
    let (width,height,frame)=NativeDispatch::primary_frame(&d.crt,&d.memory).unwrap().unwrap();
    assert_eq!((width,height),(2,1));
    assert_eq!(frame,vec![0,0,255,255,255,0,0,255]);
    d.crt.ddraw.surfaces.get_mut(&handle).unwrap().locked=true;
    assert!(NativeDispatch::primary_frame(&d.crt,&d.memory).unwrap().is_none());
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn installed_indeo_static_import_inventory_is_admitted(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    register_bootstrap_winmm(&mut registry).unwrap();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_bootstrap_ole32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let d=NativeDispatch::new(registry);
    // API-name metadata only, from user-supplied installer codec PE imports.
    // No DLL, executable fixture or copied resources are needed for this test.
    let modules:&[(&str,&[&str])]=&[
        ("WINMM.dll",&[
            "DefDriverProc","timeGetTime",
        ]),
        ("KERNEL32.dll",&[
            "GetSystemDirectoryA","GlobalUnlock","GlobalHandle","MapViewOfFile","CreateFileMappingA",
            "OpenFileMappingA","GlobalReAlloc","UnmapViewOfFile","CloseHandle","CreateSemaphoreA",
            "WaitForSingleObject","ReleaseSemaphore","OutputDebugStringA","Sleep","GetLastError",
            "GetSystemInfo","FreeLibrary","GetProcAddress","LoadLibraryA","GetModuleHandleA",
            "WritePrivateProfileStringA","GetVersion","GlobalAlloc","GlobalFree","GetModuleFileNameA",
            "InitializeCriticalSection","DeleteCriticalSection","InterlockedIncrement","InterlockedDecrement",
            "VirtualAlloc","VirtualFree","WideCharToMultiByte","GetACP","GetCurrentThreadId","GetVersionExA",
            "DisableThreadLibraryCalls","lstrlenA","GetShortPathNameA","LocalHandle","RtlUnwind",
            "GetCommandLineA","TlsSetValue","TlsAlloc","IsBadReadPtr","GlobalLock","TlsGetValue",
            "RaiseException","ExitProcess","HeapFree","TerminateProcess","GetCurrentProcess","SetHandleCount",
            "GetStdHandle","GetFileType","GetStartupInfoA","GetCPInfo","GetOEMCP","FreeEnvironmentStringsA",
            "FreeEnvironmentStringsW","GetEnvironmentStrings","GetEnvironmentStringsW","HeapDestroy",
            "HeapCreate","WriteFile","SetUnhandledExceptionFilter","IsBadWritePtr","IsBadCodePtr","LocalAlloc",
            "LCMapStringA","LCMapStringW","GetStringTypeA","GetStringTypeW","GetLocaleInfoA","GetLocaleInfoW",
            "FlushFileBuffers","SetStdHandle","SetFilePointer","LocalLock","MultiByteToWideChar",
            "QueryPerformanceCounter","QueryPerformanceFrequency","FindResourceA","LoadResource",
            "LockResource","FreeResource","EnterCriticalSection","LeaveCriticalSection","LocalUnlock",
            "LocalFree","TlsFree","SetLastError","HeapAlloc",
        ]),
        ("USER32.dll",&[
            "GetDesktopWindow","BeginPaint","PostMessageA","wsprintfA","SendMessageA","EnableWindow",
            "GetDlgItem","SetWindowTextA","WinHelpA","ShowWindow","SetFocus","MessageBoxA","SetWindowPos",
            "OffsetRect","MapWindowPoints","GetClientRect","CheckRadioButton","IsRectEmpty",
            "CreateDialogParamA","MoveWindow","InvalidateRect","DestroyWindow","DefWindowProcA","LoadStringW",
            "LoadBitmapA","GetWindowRect","EndPaint","SetDlgItemTextA","EndDialog","GetDC","ReleaseDC",
            "SetDlgItemInt","CheckDlgButton","GetFocus","GetDlgCtrlID","IsDlgButtonChecked","GetDlgItemInt",
            "GetWindowLongA","SetWindowLongA","wvsprintfA","DialogBoxParamA","LoadStringA",
        ]),
        ("GDI32.dll",&[
            "DeleteDC","SelectObject","CreateCompatibleDC","GetObjectA","GetSystemPaletteEntries","BitBlt",
        ]),
        ("ADVAPI32.dll",&[
            "RegCreateKeyExA","RegSetValueA","RegCloseKey","RegOpenKeyExA","RegSetValueExA","RegDeleteKeyA",
            "RegQueryValueExA","RegQueryValueA","RegOpenKeyA","RegCreateKeyA","RegDeleteValueA",
            "RegEnumKeyExA",
        ]),
        ("ole32.dll",&[
            "CoCreateInstance","CoTaskMemAlloc","CoUninitialize","CoFreeUnusedLibraries","CoInitialize",
            "CoTaskMemFree","StringFromGUID2",
        ]),
    ];
    assert_eq!(modules.iter().map(|(_,names)|names.len()).sum::<usize>(),161);
    for &(module,names) in modules{
        for &name in names{
            let identity=ImportIdentity::new(module,ImportSymbol::Name(name.into()));
            assert!(d.approved(&identity),"missing native Indeo provider: {module}!{name}");
        }
    }
}
