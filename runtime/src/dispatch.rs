//! Fail-closed boundary between guest IAT calls and runtime-owned providers.
//!
//! Provider addresses are synthetic guest trampoline VAs. They are never host
//! pointers. A call is dispatched only when the exact import identity, IAT
//! value, provider registration, calling convention, and argument frame agree.

use std::collections::BTreeMap;

use crate::compat::ImportSymbol;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImportIdentity {
    pub module: String,
    pub symbol: ImportSymbol,
}

impl ImportIdentity {
    pub fn new(module: &str, symbol: ImportSymbol) -> Self {
        let basename = module.rsplit('/').next().unwrap_or(module);
        let module = if basename.rsplit_once('.').is_some() {
            basename.to_ascii_lowercase()
        } else {
            format!("{}.dll", basename.to_ascii_lowercase())
        };
        Self { module, symbol }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GuestFunctionAddress(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallingConvention {
    Cdecl { argument_count: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalProvider {
    CrtSetAppType,
    CrtGetFmode,
    CrtGetCommode,
    CrtSetUserMathErr,
    CrtControlFp,
}

/// Guest-owned CRT data slots returned by the pointer accessors.
/// These are guest virtual addresses, never host pointers.
pub const CRT_FMODE_GUEST_ADDRESS: u32 = 0x7ffd_c000;
pub const CRT_COMMODE_GUEST_ADDRESS: u32 = 0x7ffd_c004;
pub const CRT_ADJUST_FDIV_GUEST_ADDRESS: u32 = 0x7ffd_c008;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRegistration {
    pub address: GuestFunctionAddress,
    pub convention: CallingConvention,
    pub implementation: InternalProvider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrtAppType {
    Unknown,
    Console,
    Gui,
}

impl TryFrom<u32> for CrtAppType {
    type Error = DispatchError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::Console),
            2 => Ok(Self::Gui),
            other => Err(DispatchError::InvalidArgument {
                provider: "MSVCRT.dll!__set_app_type",
                argument: 0,
                value: other,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrtState {
    pub app_type: Option<CrtAppType>,
    pub user_math_error_handler: Option<u32>,
    /// x87 control word used by the observed MSVCRT _controlfp path.
    pub fp_control_word: u32,
}

impl Default for CrtState {
    fn default() -> Self {
        Self {
            app_type: None,
            user_math_error_handler: None,
            fp_control_word: 0x0009_001f,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCallFrame {
    pub return_address: u32,
    /// Arguments in x86 stack order: argument 0 is [ESP+4] at callee entry.
    pub arguments: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderReturn {
    Void,
    GuestPointer(u32),
    U32(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchError {
    ProviderNotRegistered(ImportIdentity),
    NullIatTarget,
    IatTargetMismatch {
        expected: GuestFunctionAddress,
        actual: u32,
    },
    InvalidReturnAddress,
    ArgumentCount {
        expected: usize,
        actual: usize,
    },
    InvalidArgument {
        provider: &'static str,
        argument: usize,
        value: u32,
    },
}

#[derive(Debug, Default)]
pub struct GuestCallRegistry {
    imports: BTreeMap<ImportIdentity, ProviderRegistration>,
    targets: BTreeMap<GuestFunctionAddress, ImportIdentity>,
    data: BTreeMap<ImportIdentity, u32>,
}

impl GuestCallRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_internal(
        &mut self,
        identity: ImportIdentity,
        registration: ProviderRegistration,
    ) -> Result<(), String> {
        if registration.address.0 == 0 {
            return Err("guest provider address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate provider registration: {identity:?}"));
        }
        if self.targets.contains_key(&registration.address)
            || self.data.values().any(|address| *address == registration.address.0)
        {
            return Err(format!(
                "guest provider address already assigned: {:#010x}",
                registration.address.0
            ));
        }
        self.targets.insert(registration.address, identity.clone());
        self.imports.insert(identity, registration);
        Ok(())
    }

    /// Registers an imported data symbol as a guest-owned storage address.
    /// Data bindings are deliberately not callable provider registrations.
    pub fn register_data(&mut self, identity: ImportIdentity, guest_address: u32) -> Result<(), String> {
        if guest_address == 0 {
            return Err("guest data address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate guest import registration: {identity:?}"));
        }
        if self.targets.keys().any(|address| address.0 == guest_address)
            || self.data.values().any(|address| *address == guest_address)
        {
            return Err(format!("guest data address already assigned: {guest_address:#010x}"));
        }
        self.data.insert(identity, guest_address);
        Ok(())
    }

    /// Returns the guest target for loader binding, whether callable or data.
    /// CPU CALL dispatch still resolves only callable providers.
    pub fn target_address(&self, identity: &ImportIdentity) -> Option<u32> {
        self.imports.get(identity).map(|provider| provider.address.0)
            .or_else(|| self.data.get(identity).copied())
    }

    /// Resolves a guest IAT call without trusting the IAT value by itself.
    /// The caller supplies identity from the PE import metadata for this slot.
    pub fn resolve_iat_target(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
    ) -> Result<&ProviderRegistration, DispatchError> {
        if iat_value == 0 {
            return Err(DispatchError::NullIatTarget);
        }
        let registration = self
            .imports
            .get(identity)
            .ok_or_else(|| DispatchError::ProviderNotRegistered(identity.clone()))?;
        if registration.address.0 != iat_value {
            return Err(DispatchError::IatTargetMismatch {
                expected: registration.address,
                actual: iat_value,
            });
        }
        if self.targets.get(&registration.address) != Some(identity) {
            return Err(DispatchError::ProviderNotRegistered(identity.clone()));
        }
        Ok(registration)
    }

    /// Invokes only a registered runtime-owned implementation. This is the
    /// provider side of the boundary; CPU stack extraction/RET remains a
    /// separate guest-execution responsibility.
    pub fn registration(&self, identity: &ImportIdentity) -> Option<&ProviderRegistration> {
        self.imports.get(identity)
    }

    pub fn invoke(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
        frame: &GuestCallFrame,
        crt: &mut CrtState,
    ) -> Result<ProviderReturn, DispatchError> {
        if frame.return_address == 0 {
            return Err(DispatchError::InvalidReturnAddress);
        }
        let registration = self.resolve_iat_target(identity, iat_value)?;
        let expected = match registration.convention {
            CallingConvention::Cdecl { argument_count } => argument_count,
        };
        if frame.arguments.len() != expected {
            return Err(DispatchError::ArgumentCount {
                expected,
                actual: frame.arguments.len(),
            });
        }

        match registration.implementation {
            InternalProvider::CrtSetAppType => {
                let value = *frame.arguments.first().ok_or(DispatchError::ArgumentCount {
                    expected: 1,
                    actual: 0,
                })?;
                crt.app_type = Some(CrtAppType::try_from(value)?);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtGetFmode => Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS)),
            InternalProvider::CrtGetCommode => Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS)),
            InternalProvider::CrtSetUserMathErr => {
                let handler = *frame.arguments.first().ok_or(DispatchError::ArgumentCount {
                    expected: 1,
                    actual: 0,
                })?;
                crt.user_math_error_handler = Some(handler);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtControlFp => {
                let new_value = frame.arguments[0];
                let mask = frame.arguments[1] & !0x0008_0000;
                crt.fp_control_word =
                    (crt.fp_control_word & !mask) | (new_value & mask);
                Ok(ProviderReturn::U32(crt.fp_control_word))
            }
        }
    }
}

/// Registers the observed bootstrap CRT functions and one imported data symbol.
/// Function addresses are synthetic guest trampolines; the data address is guest RAM.
pub fn register_bootstrap_crt(registry: &mut GuestCallRegistry) -> Result<(), String> {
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
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> GuestCallRegistry {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        registry
    }

    fn identity() -> ImportIdentity {
        ImportIdentity::new(
            "MSVCRT.DLL",
            ImportSymbol::Name("__set_app_type".into()),
        )
    }

    #[test]
    fn bootstrap_crt_provider_is_registered_under_exact_import_identity() {
        let registry = registry();
        let binding = registry.resolve_iat_target(&identity(), 0x7ffe_0000).unwrap();
        assert_eq!(binding.address, GuestFunctionAddress(0x7ffe_0000));
        assert_eq!(binding.convention, CallingConvention::Cdecl { argument_count: 1 });
    }

    #[test]
    fn unresolved_or_raw_on_disk_iat_values_are_rejected() {
        let registry = registry();
        assert!(matches!(
            registry.resolve_iat_target(&identity(), 0x000d_88a6),
            Err(DispatchError::IatTargetMismatch { .. })
        ));
        assert!(matches!(
            registry.resolve_iat_target(
                &ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("__set_app_type".into())),
                0x7ffe_0000
            ),
            Err(DispatchError::ProviderNotRegistered(_))
        ));
        assert_eq!(
            registry.resolve_iat_target(&identity(), 0),
            Err(DispatchError::NullIatTarget)
        );
    }

    #[test]
    fn cdecl_provider_reads_argument_and_updates_crt_state() {
        let registry = registry();
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x004c_6175,
            arguments: vec![2],
        };
        assert_eq!(
            registry.invoke(&identity(), 0x7ffe_0000, &frame, &mut crt),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(crt.app_type, Some(CrtAppType::Gui));
    }

    #[test]
    fn provider_rejects_wrong_argument_count_and_invalid_app_type() {
        let registry = registry();
        let mut crt = CrtState::default();
        let no_args = GuestCallFrame { return_address: 0x1000, arguments: vec![] };
        assert!(matches!(
            registry.invoke(&identity(), 0x7ffe_0000, &no_args, &mut crt),
            Err(DispatchError::ArgumentCount { .. })
        ));
        let invalid = GuestCallFrame { return_address: 0x1000, arguments: vec![3] };
        assert!(matches!(
            registry.invoke(&identity(), 0x7ffe_0000, &invalid, &mut crt),
            Err(DispatchError::InvalidArgument { .. })
        ));
        assert_eq!(crt.app_type, None);
    }

    #[test]
    fn crt_mode_accessors_return_distinct_guest_storage_pointers() {
        let registry = registry();
        let mut crt = CrtState::default();
        let fmode = ImportIdentity::new(
            "MSVCRT.dll",
            ImportSymbol::Name("__p__fmode".into()),
        );
        let commode = ImportIdentity::new(
            "MSVCRT.dll",
            ImportSymbol::Name("__p__commode".into()),
        );
        let empty = |return_address| GuestCallFrame {
            return_address,
            arguments: vec![],
        };

        assert_eq!(
            registry.invoke(&fmode, 0x7ffe_0004, &empty(0x1000), &mut crt),
            Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS))
        );
        assert_eq!(
            registry.invoke(&commode, 0x7ffe_0008, &empty(0x1004), &mut crt),
            Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS))
        );
        assert_ne!(CRT_FMODE_GUEST_ADDRESS, CRT_COMMODE_GUEST_ADDRESS);

        let with_argument = GuestCallFrame {
            return_address: 0x1008,
            arguments: vec![1],
        };
        assert!(matches!(
            registry.invoke(&fmode, 0x7ffe_0004, &with_argument, &mut crt),
            Err(DispatchError::ArgumentCount { expected: 0, actual: 1 })
        ));
    }

    #[test]
    fn crt_adjust_fdiv_is_bound_as_data_not_a_callable_provider() {
        let registry = registry();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            ImportSymbol::Name("_adjust_fdiv".into()),
        );
        assert_eq!(
            registry.target_address(&identity),
            Some(CRT_ADJUST_FDIV_GUEST_ADDRESS)
        );
        assert!(matches!(
            registry.resolve_iat_target(&identity, CRT_ADJUST_FDIV_GUEST_ADDRESS),
            Err(DispatchError::ProviderNotRegistered(_))
        ));
    }

    #[test]
    fn crt_user_math_error_setter_records_guest_callback_pointer() {
        let registry = registry();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            ImportSymbol::Name("__setusermatherr".into()),
        );
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x1000,
            arguments: vec![0x0047_2d30],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_000c, &frame, &mut crt),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(crt.user_math_error_handler, Some(0x0047_2d30));
    }

    #[test]
    fn controlfp_applies_precision_mask_and_preserves_denormal_mask() {
        let registry = registry();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            ImportSymbol::Name("_controlfp".into()),
        );
        let mut crt = CrtState::default();
        assert_eq!(crt.fp_control_word, 0x0009_001f);

        // Retail wrapper pushes 0x30000 then 0x10000, so cdecl receives
        // new=0x10000 and mask=0x30000.
        let frame = GuestCallFrame {
            return_address: 0x004c_635f,
            arguments: vec![0x0001_0000, 0x0003_0000],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_0010, &frame, &mut crt),
            Ok(ProviderReturn::U32(0x0009_001f))
        );
        assert_eq!(crt.fp_control_word, 0x0009_001f);

        // The denormal exception mask is excluded even if the caller asks
        // to modify it; unrelated control-word bits must remain unchanged.
        let denormal = GuestCallFrame {
            return_address: 0x1004,
            arguments: vec![0, 0x0008_0000],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_0010, &denormal, &mut crt),
            Ok(ProviderReturn::U32(0x0009_001f))
        );
    }

    #[test]
    fn controlfp_rejects_wrong_argument_count_without_changing_state() {
        let registry = registry();
        let identity = ImportIdentity::new(
            "MSVCRT.dll",
            ImportSymbol::Name("_controlfp".into()),
        );
        let mut crt = CrtState::default();
        let frame = GuestCallFrame { return_address: 0x1000, arguments: vec![0x10000] };
        assert!(matches!(
            registry.invoke(&identity, 0x7ffe_0010, &frame, &mut crt),
            Err(DispatchError::ArgumentCount { expected: 2, actual: 1 })
        ));
        assert_eq!(crt.fp_control_word, 0x0009_001f);
    }

    #[test]
    fn rejects_duplicate_guest_targets_and_zero_provider_addresses() {
        let mut registry = registry();
        let duplicate = ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0000),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        };
        assert!(registry.register_internal(identity(), duplicate).is_err());
        let zero = ProviderRegistration {
            address: GuestFunctionAddress(0),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        };
        assert!(registry.register_internal(
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("other".into())),
            zero
        ).is_err());
    }
}
