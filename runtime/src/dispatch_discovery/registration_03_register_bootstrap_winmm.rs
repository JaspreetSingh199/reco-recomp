
pub fn register_bootstrap_winmm(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(ImportIdentity::new("winmm.dll",ImportSymbol::Name("DefDriverProc".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e00),convention:CallingConvention::Stdcall{argument_count:5},implementation:InternalProvider::WinmmDefDriverProc})?;
    let providers = [
        (
            "timeGetTime",
            0x7ffe_0810,
            0,
            InternalProvider::WinmmTimeGetTime,
        ),
        (
            "auxGetDevCapsA",
            0x7ffe_0814,
            3,
            InternalProvider::WinmmAuxGetDevCapsA,
        ),
        (
            "auxGetNumDevs",
            0x7ffe_0818,
            0,
            InternalProvider::WinmmAuxGetNumDevs,
        ),
        (
            "auxGetVolume",
            0x7ffe_081c,
            2,
            InternalProvider::WinmmAuxGetVolume,
        ),
        (
            "auxSetVolume",
            0x7ffe_0820,
            2,
            InternalProvider::WinmmAuxSetVolume,
        ),
        (
            "mciSendCommandA",
            0x7ffe_0824,
            4,
            InternalProvider::WinmmMciSendCommandA,
        ),
        (
            "mciGetErrorStringA",
            0x7ffe_0828,
            3,
            InternalProvider::WinmmMciGetErrorStringA,
        ),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("WINMM.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_avifil32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
        (
            "AVIFileInit",
            0x7ffe_0830,
            0,
            InternalProvider::AvifilAviFileInit,
        ),
        (
            "AVIFileExit",
            0x7ffe_0834,
            0,
            InternalProvider::AvifilAviFileExit,
        ),
        (
            "AVIStreamOpenFromFileA",
            0x7ffe_0838,
            6,
            InternalProvider::AvifilAviStreamOpenFromFileA,
        ),
        (
            "AVIStreamRelease",
            0x7ffe_083c,
            1,
            InternalProvider::AvifilAviStreamRelease,
        ),
        (
            "AVIStreamInfoA",
            0x7ffe_0840,
            3,
            InternalProvider::AvifilAviStreamInfoA,
        ),
        (
            "AVIStreamLength",
            0x7ffe_0844,
            1,
            InternalProvider::AvifilAviStreamLength,
        ),
        (
            "AVIStreamReadFormat",
            0x7ffe_0848,
            4,
            InternalProvider::AvifilAviStreamReadFormat,
        ),
        (
            "AVIStreamRead",
            0x7ffe_084c,
            7,
            InternalProvider::AvifilAviStreamRead,
        ),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_msvfw32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
        (
            "ICDecompress",
            0x7ffe_0850,
            6,
            InternalProvider::MsvfwICDecompress,
        ),
        ("ICLocate", 0x7ffe_0854, 5, InternalProvider::MsvfwICLocate),
        (
            "ICSendMessage",
            0x7ffe_0858,
            4,
            InternalProvider::MsvfwICSendMessage,
        ),
        ("ICClose", 0x7ffe_085c, 1, InternalProvider::MsvfwICClose),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("MSVFW32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                // Retail 0x464432 explicitly adds ESP,24 after ICDecompress.
                convention: if name=="ICDecompress"{CallingConvention::Cdecl{argument_count:arguments}}
                    else{CallingConvention::Stdcall{argument_count:arguments}},
                implementation,
            },
        )?;
    }
    Ok(())
}

fn msvfw_error_result(error: crate::vfw::VfwError) -> u32 {
    use crate::vfw::VfwError;
    match error {
        VfwError::InvalidHandle => crate::vfw::ICERR_BADHANDLE,
        VfwError::InvalidState => crate::vfw::ICERR_NOTREADY,
        VfwError::FormatMismatch => crate::vfw::ICERR_BADPARAM,
        VfwError::InvalidCodec
        | VfwError::DriverProcNotExecutable
        | VfwError::DuplicateCodec
        | VfwError::RegistryFull => crate::vfw::ICERR_UNSUPPORTED,
    }
}

fn validate_vfw_bitmap_header(
    io: &dyn GuestIo,
    pointer: u32,
) -> Result<bool, DispatchError> {
    if pointer == 0 {
        return Ok(false);
    }
    let Ok(header) = io.read_bytes(pointer, 40) else { return Ok(false); };
    let size = u32::from_le_bytes(header[0..4].try_into().unwrap());
    let width = i32::from_le_bytes(header[4..8].try_into().unwrap());
    let height = i32::from_le_bytes(header[8..12].try_into().unwrap());
    let planes = u16::from_le_bytes(header[12..14].try_into().unwrap());
    let bit_count = u16::from_le_bytes(header[14..16].try_into().unwrap());
    Ok((40..=4096).contains(&size)
        && io.read_bytes_view(pointer,size as usize).is_ok()
        && width > 0
        && height != 0
        && planes == 1
        && matches!(bit_count, 1 | 4 | 8 | 16 | 24 | 32))
}

// Restrict frame calls to explicitly sized compressed input and unpacked
// RGB/bitfield output. Never infer compressed length from width*height.
// The verified retail PCM refill calls omit both output counts, then
// advance by the entire locked segment. A short read must not replay old
// ring-buffer bytes. This special consumer path is never used for generic
// AVIStreamRead calls or compressed/non-PCM audio.
pub(crate) fn retail_movie_pcm_read(crt:&mut CrtState,io:&mut dyn GuestIo,args:&[u32])->Option<u32>{
    if args.len()!=7||args[5]!=0||args[6]!=0||args[3]==0||args[2]==0||args[2]>i32::MAX as u32{return None;}
    let stream=crt.avi.stream(args[0])?;
    let header=stream.header()?;
    let format=stream.format_bytes()?;
    if header.stream_type!=*b"auds"||format.len()<16{return None;}
    let word=|at|u16::from_le_bytes([format[at],format[at+1]]);
    let(channels,bits,align)=(u32::from(word(2)),u32::from(word(14)),u32::from(word(12)));
    if word(0)!=1||!matches!(channels,1|2)||!matches!(bits,8|16)||
        align!=channels*(bits/8)||align!=header.sample_size{return None;}
    let start=args[1];
    if start>i32::MAX as u32||start<header.start{return None;}
    let size=args[2].checked_mul(align)?;
    if size!=args[4]||size>64*1024*1024{return None;}
    let relative=u64::from(start-header.start);
    let declared=u64::from(header.length);
    let units=match stream.stream_byte_len(){Some(n)=>n/u64::from(align),None=>return Some(AVIERR_NODATA)};
    let copy_units=declared.min(units).saturating_sub(relative).min(u64::from(args[2]));
    let copy_len=(copy_units*u64::from(align)) as usize;
    let offset=relative*u64::from(align);
    let Some(data)=stream.stream_bytes(offset,copy_len) else{return Some(AVIERR_NODATA);};
    let silence=if bits==8{0x80}else{0};
    let result=io.update_bytes(args[3],size as usize,&mut |out|{
        out[..copy_len].copy_from_slice(&data);
        out[copy_len..].fill(silence);
        Ok(())
    });
    // Keep the generic conservative one-shot video-token invalidation.
    crt.msvfw.clear_video_read();
    Some(if result.is_ok(){0}else{AVIERR_BADPARAM})
}

fn vfw_frame_sizes(io:&dyn GuestIo,input:u32,output:u32,recent_size:Option<u32>)->Option<(u32,u32)>{
    let src=io.read_bytes_view(input,40).ok()?;
    let dst=io.read_bytes_view(output,40).ok()?;
    let u32at=|b:&[u8],i:usize|u32::from_le_bytes(b[i..i+4].try_into().unwrap());
    let src_size=recent_size.unwrap_or_else(||u32at(&src,20));
    let w=u32at(&dst,4) as i32;
    let h=(u32at(&dst,8) as i32).checked_abs()?;
    let bits=u16::from_le_bytes(dst[14..16].try_into().unwrap()) as u32;
    let compression=u32at(&dst,16);
    const LIMIT:u32=64*1024*1024;
    if (src_size==0&&recent_size.is_none())||src_size>LIMIT||w<=0||h==0||!matches!(bits,16|24|32)||
       !(compression==0||(compression==3&&matches!(bits,16|32))){return None;}
    if compression==3 {
        let header_size=u32at(&dst,0);
        // Masks are appended to a 40-byte header or contained in >=52.
        if header_size!=40&&header_size<52{return None;}
        io.read_bytes_view(output,52).ok()?;
    }
    let pitch=(w as u32).checked_mul(bits)?.checked_add(31)?/32*4;
    let needed=pitch.checked_mul(h as u32)?;
    let declared=u32at(&dst,20);
    if needed==0||needed>LIMIT||(declared!=0&&(declared<needed||declared>LIMIT)){return None;}
    Some((src_size,needed.max(declared)))
}

pub fn register_bootstrap_dsound(registry: &mut GuestCallRegistry) -> Result<(), String> {
    for (symbol,address) in [(ImportSymbol::Ordinal(1),0x7ffe_0800),
        (ImportSymbol::Name("DirectSoundCreate".into()),0x7ffe_0804)]{
        registry.register_internal(ImportIdentity::new("DSOUND.dll",symbol),ProviderRegistration{
            address:GuestFunctionAddress(address),convention:CallingConvention::Stdcall{argument_count:3},
            implementation:InternalProvider::DsoundCreate,
        })?;
    }
    for (index,&count) in audio::DSOUND_ARGS.iter().enumerate(){
        registry.register_internal(ImportIdentity::new("DSOUND.dll",ImportSymbol::Name(format!("__com_IDirectSound_{index}"))),
            ProviderRegistration{address:GuestFunctionAddress(dsound_method_provider_address(index)),
                convention:CallingConvention::Stdcall{argument_count:count},implementation:InternalProvider::DsoundMethod(index as u8)})?;
    }
    for (index,&count) in audio::DSBUFFER_ARGS.iter().enumerate(){
        registry.register_internal(ImportIdentity::new("DSOUND.dll",ImportSymbol::Name(format!("__com_IDirectSoundBuffer_{index}"))),
            ProviderRegistration{address:GuestFunctionAddress(dsbuffer_method_provider_address(index)),
                convention:CallingConvention::Stdcall{argument_count:count},implementation:InternalProvider::DsoundBufferMethod(index as u8)})?;
    }
    Ok(())
}

/// Minimal OLE32 apartment lifecycle plus an explicit fail-closed
/// CoCreateInstance provider. No COM class is fabricated or activated.
pub fn register_bootstrap_ole32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(ImportIdentity::new("ole32.dll",ImportSymbol::Name("CoTaskMemAlloc".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e10),convention:CallingConvention::Stdcall{argument_count:1},implementation:InternalProvider::OleCoTaskMemAlloc})?;
    registry.register_internal(ImportIdentity::new("ole32.dll",ImportSymbol::Name("CoTaskMemFree".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e14),convention:CallingConvention::Stdcall{argument_count:1},implementation:InternalProvider::OleCoTaskMemFree})?;
    registry.register_internal(ImportIdentity::new("ole32.dll",ImportSymbol::Name("CoFreeUnusedLibraries".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e18),convention:CallingConvention::Stdcall{argument_count:0},implementation:InternalProvider::OleCoFreeUnusedLibraries})?;
    registry.register_internal(ImportIdentity::new("ole32.dll",ImportSymbol::Name("StringFromGUID2".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e1c),convention:CallingConvention::Stdcall{argument_count:3},implementation:InternalProvider::OleStringFromGUID2})?;
    registry.register_internal(
        ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0400),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::OleCoInitialize,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoUninitialize".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0404),
            convention: CallingConvention::Stdcall { argument_count: 0 },
            implementation: InternalProvider::OleCoUninitialize,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoCreateInstance".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0408),
            convention: CallingConvention::Stdcall { argument_count: 5 },
            implementation: InternalProvider::OleCoCreateInstanceUnregistered,
        },
    )
}

pub fn register_bootstrap_advapi32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("ADVAPI32.dll", ImportSymbol::Name("RegOpenKeyExA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_02d4),
            convention: CallingConvention::Stdcall { argument_count: 5 },
            implementation: InternalProvider::AdvapiRegOpenKeyExA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("ADVAPI32.dll", ImportSymbol::Name("RegCloseKey".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_02d8),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::AdvapiRegCloseKey,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("ADVAPI32.dll", ImportSymbol::Name("GetUserNameA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_03c0),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::AdvapiGetUserNameA,
        },
    )
}

#[cfg(feature = "d3d2-prototype")]
const D3D2_PROVIDER_BASES: [u32; 5] = [0x7ffe_1100, 0x7ffe_1200, 0x7ffe_1300, 0x7ffe_1400, 0x7ffe_1500];

pub fn register_bootstrap_ddraw(registry: &mut GuestCallRegistry) -> Result<(), String> {
    #[cfg(feature = "d3d2-prototype")]
    for (kind, base) in [crate::d3d2::ObjectKind::Direct3D, crate::d3d2::ObjectKind::Device,
        crate::d3d2::ObjectKind::Texture, crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material].into_iter().zip(D3D2_PROVIDER_BASES) {
        for (slot, &count) in kind.argument_counts().iter().enumerate() {
            registry.register_internal(
                ImportIdentity::new("DDRAW.dll", ImportSymbol::Name(format!("__com_D3D2_{kind:?}_{slot}"))),
                ProviderRegistration {
                    address: GuestFunctionAddress(base + slot as u32 * 4),
                    convention: CallingConvention::Stdcall { argument_count: count.into() },
                    implementation: InternalProvider::D3d2Method,
                },
            )?;
        }
    }
    registry.register_internal(
        ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("DirectDrawEnumerateA".into()),
        ),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0238),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::DdrawEnumerateA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0248),
            convention: CallingConvention::Stdcall { argument_count: 3 },
            implementation: InternalProvider::DdrawCreate,
        },
    )?;
    for (index, name) in DDRAW_METHOD_NAMES.iter().enumerate() {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDraw_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_method_argument_count(index, false),
                },
                implementation: InternalProvider::DdrawMethod(index as u8),
            },
        )?;
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDraw2_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw2_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_method_argument_count(index, true),
                },
                implementation: InternalProvider::DdrawMethod(index as u8),
            },
        )?;
    }
    for index in 0..DDRAW_PALETTE_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawPalette_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_palette_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_palette_argument_count(index),
                },
                implementation: InternalProvider::DdrawPaletteMethod(index as u8),
            },
        )?;
    }
    for index in 0..DDRAW_CLIPPER_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawClipper_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_clipper_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_clipper_argument_count(index),
                },
                implementation: InternalProvider::DdrawClipperMethod(index as u8),
            },
        )?;
    }
    for index in 0..DDRAW_SURFACE_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_surface_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_surface_argument_count(index),
                },
                implementation: InternalProvider::DdrawSurfaceMethod(index as u8),
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_mfc42(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("MFC42.dll", ImportSymbol::Ordinal(1168)),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_09b0),
            convention: CallingConvention::Stdcall { argument_count: 0 },
            implementation: InternalProvider::MfcGetModuleState,
        },
    )
}

// Exact imported CRT surface of the supplied, locally sourced Cinepak DLL.
// No UCRT PE image or host CRT pointer is substituted for a guest pointer.
pub fn register_bootstrap_codec_crt(registry:&mut GuestCallRegistry)->Result<(),String>{
    use InternalProvider::*;
    let functions=[
        ("ucrtbase.dll","__acrt_iob_func",1,CodecCrtIob),
        ("ucrtbase.dll","__stdio_common_vsprintf",7,CodecCrtCommonVsprintf),
        ("ucrtbase.dll","_strdup",1,CrtStrdup),
        ("ucrtbase.dll","free",1,CrtFree),
        ("ucrtbase.dll","fwrite",4,CodecCrtFwrite),
        ("ucrtbase.dll","getenv",1,CodecCrtGetenv),
        ("ucrtbase.dll","isprint",1,CrtCtype(CtypeKind::Print)),
        ("ucrtbase.dll","malloc",1,CrtMalloc),
        ("ucrtbase.dll","memcmp",3,CrtMemcmp),
        ("ucrtbase.dll","memcpy",3,CrtMemcpy),
        ("ucrtbase.dll","memmove",3,CrtMemmove),
        ("ucrtbase.dll","strchr",2,CrtStrChr),
        ("ucrtbase.dll","strcmp",2,CrtStrcmp),
        ("ucrtbase.dll","strcspn",2,CodecCrtStrcspn),
        ("ucrtbase.dll","strlen",1,CrtStrlen),
        ("ntdll.dll","_vsnprintf",4,CodecCrtVsnprintf),
    ];
    for (index,(module,name,count,implementation)) in functions.into_iter().enumerate(){
        registry.register_internal(ImportIdentity::new(module,ImportSymbol::Name(name.into())),ProviderRegistration{
            address:GuestFunctionAddress(0x7ffe_3110+index as u32*4),convention:CallingConvention::Cdecl{argument_count:count},implementation})?;
    }
    Ok(())
}
