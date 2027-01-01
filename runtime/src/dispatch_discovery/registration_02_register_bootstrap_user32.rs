
pub fn register_bootstrap_user32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("WinHelpA".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e5c),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::UserWinHelpA})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("wvsprintfA".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e38),convention:CallingConvention::Stdcall{argument_count:3},implementation:InternalProvider::UserWvsprintfA})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("MoveWindow".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e3c),convention:CallingConvention::Stdcall{argument_count:6},implementation:InternalProvider::UserMoveWindow})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("SetDlgItemInt".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e40),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::UserSetDlgItemInt})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("GetDlgItemInt".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e44),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::UserGetDlgItemInt})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("CheckDlgButton".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e48),convention:CallingConvention::Stdcall{argument_count:3},implementation:InternalProvider::UserCheckDlgButton})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("IsDlgButtonChecked".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e4c),convention:CallingConvention::Stdcall{argument_count:2},implementation:InternalProvider::UserIsDlgButtonChecked})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("CheckRadioButton".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e50),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::UserCheckRadioButton})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("IsRectEmpty".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e20),convention:CallingConvention::Stdcall{argument_count:1},implementation:InternalProvider::UserIsRectEmpty})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("MapWindowPoints".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e24),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::UserMapWindowPoints})?;
    registry.register_internal(ImportIdentity::new("user32.dll",ImportSymbol::Name("LoadStringW".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e28),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::UserLoadStringW})?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("wsprintfA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0438),
            convention: CallingConvention::Cdecl { argument_count: 2 },
            implementation: InternalProvider::UserWsprintfA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetCursorPos".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0134),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::UserGetCursorPos,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetCursorPos".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_08fc),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::UserSetCursorPos,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("LoadStringA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0184),
            convention: CallingConvention::Stdcall { argument_count: 4 },
            implementation: InternalProvider::UserLoadStringA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetWindowsHookExA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0190),
            convention: CallingConvention::Stdcall { argument_count: 4 },
            implementation: InternalProvider::UserSetWindowsHookExA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("UnhookWindowsHookEx".into()),
        ),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0194),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::UserUnhookWindowsHookEx,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("FindWindowA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0198),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::UserFindWindowA,
        },
    )?;
    for (name, address, arguments, implementation) in include!("user32_provider_table_01.rs").into_iter().chain(include!("user32_provider_table_02.rs")) {
        registry.register_internal(
            ImportIdentity::new("USER32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    registry.register_internal(
        ImportIdentity::new(
            "DINPUT.dll",
            ImportSymbol::Name("DirectInputCreateA".into()),
        ),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0380),
            convention: CallingConvention::Stdcall { argument_count: 4 },
            implementation: InternalProvider::DinputCreateA,
        },
    )?;
    for (index, name) in DINPUT_INTERFACE_METHOD_NAMES.iter().enumerate() {
        registry.register_internal(
            ImportIdentity::new(
                "DINPUT.dll",
                ImportSymbol::Name(format!("__com_IDirectInputA_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(dinput_interface_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: dinput_interface_method_argument_count(index),
                },
                implementation: InternalProvider::DinputInterfaceMethod(index as u8),
            },
        )?;
    }
    for (index, name) in DINPUT_DEVICE_METHOD_NAMES.iter().enumerate() {
        registry.register_internal(
            ImportIdentity::new(
                "DINPUT.dll",
                ImportSymbol::Name(format!("__com_IDirectInputDeviceA_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(dinput_device_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: dinput_device_method_argument_count(index),
                },
                implementation: InternalProvider::DinputDeviceMethod(index as u8),
            },
        )?;
    }
    Ok(())
}
