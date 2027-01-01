
pub fn register_bootstrap_kernel32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    for (name,address,count,implementation) in [("GetModuleHandleW",0x7ffe_3100,1,InternalProvider::KernelGetModuleHandleW),("GetProcessHeap",0x7ffe_3104,0,InternalProvider::KernelGetProcessHeap)]{
        registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),ProviderRegistration{address:GuestFunctionAddress(address),convention:CallingConvention::Stdcall{argument_count:count},implementation})?;
    }
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("WritePrivateProfileStringA".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e54),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::KernelWritePrivateProfileStringA})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("GetShortPathNameA".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e58),convention:CallingConvention::Stdcall{argument_count:3},implementation:InternalProvider::KernelGetShortPathNameA})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("GetLocaleInfoA".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e2c),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::KernelGetLocaleInfoA})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("GetLocaleInfoW".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e30),convention:CallingConvention::Stdcall{argument_count:4},implementation:InternalProvider::KernelGetLocaleInfoW})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("TerminateProcess".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e34),convention:CallingConvention::Stdcall{argument_count:2},implementation:InternalProvider::KernelTerminateProcess})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("LocalHandle".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e04),convention:CallingConvention::Stdcall{argument_count:1},implementation:InternalProvider::KernelLocalHandle})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("FreeResource".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e08),convention:CallingConvention::Stdcall{argument_count:1},implementation:InternalProvider::KernelFreeResource})?;
    registry.register_internal(ImportIdentity::new("kernel32.dll",ImportSymbol::Name("FlushFileBuffers".into())),ProviderRegistration{address:GuestFunctionAddress(0x7ffe_0e0c),convention:CallingConvention::Stdcall{argument_count:1},implementation:InternalProvider::KernelFlushFileBuffers})?;
    let providers = include!("kernel32_provider_table_01.rs").into_iter().chain(include!("kernel32_provider_table_02.rs"));
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into())),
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
