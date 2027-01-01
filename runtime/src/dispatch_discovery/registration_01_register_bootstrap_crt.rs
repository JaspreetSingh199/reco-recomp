
/// Registers the observed bootstrap CRT functions and one imported data symbol.
/// Function addresses are synthetic guest trampolines; the data address is guest RAM.
pub fn register_bootstrap_crt(registry: &mut GuestCallRegistry) -> Result<(), String> {
    // _purecall is deliberately fail-closed. Returning from it would turn a
    // real pure-virtual dispatch failure into false application progress.
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_purecall".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_040c),
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::CrtPurecall,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__set_app_type".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0000),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__fmode".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0004),
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::CrtGetFmode,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__commode".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0008),
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::CrtGetCommode,
        },
    )?;
    registry.register_data(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_adjust_fdiv".into())),
        CRT_ADJUST_FDIV_GUEST_ADDRESS,
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__setusermatherr".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_000c),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetUserMathErr,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_controlfp".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0010),
            convention: CallingConvention::Cdecl { argument_count: 2 },
            implementation: InternalProvider::CrtControlFp,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_initterm".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0014),
            convention: CallingConvention::Cdecl { argument_count: 2 },
            implementation: InternalProvider::CrtInitTerm,
        },
    )?;
    registry.register_data(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_acmdln".into())),
        CRT_ACMDLN_GUEST_ADDRESS,
    )?;
    registry.register_data(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_iob".into())),
        CRT_IOB_GUEST_ADDRESS,
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__getmainargs".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0018),
            convention: CallingConvention::Cdecl { argument_count: 5 },
            implementation: InternalProvider::CrtGetMainArgs,
        },
    )?;
    for (name, address, arguments, implementation) in [
        (
            "memset",
            0x7ffe_0060u32,
            3usize,
            InternalProvider::CrtMemset,
        ),
        (
            "memcpy",
            0x7ffe_0064u32,
            3usize,
            InternalProvider::CrtMemcpy,
        ),
        (
            "memmove",
            0x7ffe_0068u32,
            3usize,
            InternalProvider::CrtMemmove,
        ),
        (
            "memcmp",
            0x7ffe_006cu32,
            3usize,
            InternalProvider::CrtMemcmp,
        ),
        (
            "strlen",
            0x7ffe_0070u32,
            1usize,
            InternalProvider::CrtStrlen,
        ),
        (
            "strcpy",
            0x7ffe_0074u32,
            2usize,
            InternalProvider::CrtStrcpy,
        ),
        (
            "strcmp",
            0x7ffe_0078u32,
            2usize,
            InternalProvider::CrtStrcmp,
        ),
        (
            "_EH_prolog",
            0x7ffe_007cu32,
            0usize,
            InternalProvider::CrtEhProlog,
        ),
        (
            "_setmbcp",
            0x7ffe_00c0u32,
            1usize,
            InternalProvider::CrtSetMbCp,
        ),
        (
            "_onexit",
            0x7ffe_00c4u32,
            1usize,
            InternalProvider::CrtOnexit,
        ),
        (
            "__dllonexit",
            0x7ffe_03f4u32,
            3usize,
            InternalProvider::CrtDllonexit,
        ),
        (
            "malloc",
            0x7ffe_00d4u32,
            1usize,
            InternalProvider::CrtMalloc,
        ),
        (
            "calloc",
            0x7ffe_00d8u32,
            2usize,
            InternalProvider::CrtCalloc,
        ),
        (
            "realloc",
            0x7ffe_00dcu32,
            2usize,
            InternalProvider::CrtRealloc,
        ),
        ("free", 0x7ffe_00e0u32, 1usize, InternalProvider::CrtFree),
        ("_msize", 0x7ffe_00e4u32, 1usize, InternalProvider::CrtMsize),
        (
            "_strdup",
            0x7ffe_0124u32,
            1usize,
            InternalProvider::CrtStrdup,
        ),
        (
            "_mbsrchr",
            0x7ffe_015cu32,
            2usize,
            InternalProvider::CrtMbsRchr,
        ),
        (
            "_mbschr",
            0x7ffe_0160u32,
            2usize,
            InternalProvider::CrtMbsChr,
        ),
        (
            "strrchr",
            0x7ffe_0164u32,
            2usize,
            InternalProvider::CrtStrRchr,
        ),
        (
            "strchr",
            0x7ffe_0168u32,
            2usize,
            InternalProvider::CrtStrChr,
        ),
        (
            "_mbsinc",
            0x7ffe_016cu32,
            1usize,
            InternalProvider::CrtMbsInc,
        ),
        (
            "freopen",
            0x7ffe_020cu32,
            3usize,
            InternalProvider::CrtFreopen,
        ),
        ("fopen", 0x7ffe_0210u32, 2usize, InternalProvider::CrtFopen),
        (
            "fclose",
            0x7ffe_0214u32,
            1usize,
            InternalProvider::CrtFclose,
        ),
        (
            "fwrite",
            0x7ffe_0218u32,
            4usize,
            InternalProvider::CrtFwrite,
        ),
        ("fread", 0x7ffe_021cu32, 4usize, InternalProvider::CrtFread),
        ("fgets", 0x7ffe_0220u32, 3usize, InternalProvider::CrtFgets),
        ("fputs", 0x7ffe_0224u32, 2usize, InternalProvider::CrtFputs),
        (
            "fflush",
            0x7ffe_0228u32,
            1usize,
            InternalProvider::CrtFflush,
        ),
        (
            "fprintf",
            0x7ffe_0230u32,
            2usize,
            InternalProvider::CrtFprintf,
        ),
        (
            "printf",
            0x7ffe_0234u32,
            1usize,
            InternalProvider::CrtPrintf,
        ),
        (
            "strncpy",
            0x7ffe_023cu32,
            3usize,
            InternalProvider::CrtStrncpy,
        ),
        (
            "sprintf",
            0x7ffe_024cu32,
            2usize,
            InternalProvider::CrtSprintf,
        ),
        (
            "strncat",
            0x7ffe_0240u32,
            3usize,
            InternalProvider::CrtStrncat,
        ),
        (
            "_strnicmp",
            0x7ffe_0244u32,
            3usize,
            InternalProvider::CrtStrnicmp,
        ),
        (
            "strtok",
            0x7ffe_0270u32,
            2usize,
            InternalProvider::CrtStrtok,
        ),
        (
            "strncmp",
            0x7ffe_0274u32,
            3usize,
            InternalProvider::CrtStrncmp,
        ),
        ("atoi", 0x7ffe_0288u32, 1usize, InternalProvider::CrtAtoi),
        ("atol", 0x7ffe_028cu32, 1usize, InternalProvider::CrtAtoi),
        (
            "_ismbcdigit",
            0x7ffe_0290u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Digit),
        ),
        (
            "_ismbcspace",
            0x7ffe_0294u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Space),
        ),
        (
            "_ismbcalpha",
            0x7ffe_0298u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Alpha),
        ),
        (
            "_ismbcupper",
            0x7ffe_029cu32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Upper),
        ),
        (
            "_ismbclower",
            0x7ffe_02a0u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Lower),
        ),
        (
            "vsprintf",
            0x7ffe_02a4u32,
            3usize,
            InternalProvider::CrtVsprintf,
        ),
        ("_stat", 0x7ffe_0378u32, 2usize, InternalProvider::CrtStat),
        (
            "_access",
            0x7ffe_0388u32,
            2usize,
            InternalProvider::CrtAccess,
        ),
        (
            "_stricmp",
            0x7ffe_03bcu32,
            2usize,
            InternalProvider::CrtStricmp,
        ),
        (
            "_splitpath",
            0x7ffe_03a4u32,
            5usize,
            InternalProvider::CrtSplitpath,
        ),
    ] {
        registry.register_internal(
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    let ctype_providers = [
        ("isprint", 0x7ffe_00e8u32, CtypeKind::Print),
        ("iscntrl", 0x7ffe_00ecu32, CtypeKind::Cntrl),
        ("isspace", 0x7ffe_00f0u32, CtypeKind::Space),
        ("isblank", 0x7ffe_00f4u32, CtypeKind::Blank),
        ("isgraph", 0x7ffe_00f8u32, CtypeKind::Graph),
        ("isalnum", 0x7ffe_00fcu32, CtypeKind::Alnum),
        ("isalpha", 0x7ffe_0100u32, CtypeKind::Alpha),
        ("isdigit", 0x7ffe_0104u32, CtypeKind::Digit),
        ("isxdigit", 0x7ffe_0108u32, CtypeKind::Xdigit),
        ("islower", 0x7ffe_010cu32, CtypeKind::Lower),
        ("isupper", 0x7ffe_0110u32, CtypeKind::Upper),
        ("ispunct", 0x7ffe_0114u32, CtypeKind::Punct),
        ("isascii", 0x7ffe_0118u32, CtypeKind::Ascii),
        ("tolower", 0x7ffe_011cu32, CtypeKind::ToLower),
        ("toupper", 0x7ffe_0120u32, CtypeKind::ToUpper),
    ];
    for (name, address, kind) in ctype_providers {
        registry.register_internal(
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl { argument_count: 1 },
                implementation: InternalProvider::CrtCtype(kind),
            },
        )?;
    }
    Ok(())
}
