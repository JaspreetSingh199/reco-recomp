impl GuestCallRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves a unique synthetic guest trap for an otherwise unresolved
    /// import. The trap never executes guest code; invoking it fails with the
    /// exact import identity.
    pub fn ensure_unimplemented_trap(&mut self, identity: ImportIdentity) -> Result<(), String> {
        if self.target_address(&identity).is_some() {
            return Ok(());
        }
        let address = self.next_trap_address;
        self.next_trap_address = address
            .checked_add(4)
            .ok_or("synthetic trap address overflow")?;
        self.register_internal(
            identity,
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl { argument_count: 0 },
                implementation: InternalProvider::UnimplementedTrap,
            },
        )
    }

    /// Registers an exported function inside a mapped native PE32 guest module.
    pub fn register_native_guest(
        &mut self,
        identity: ImportIdentity,
        address: GuestFunctionAddress,
    ) -> Result<(), String> {
        if address.0 == 0 {
            return Err("native guest export address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate native guest export: {identity:?}"));
        }
        if self.data.values().any(|existing| *existing == address.0) {
            return Err(format!(
                "native guest export address {:#010x} is already registered as data",
                address.0
            ));
        }

        let registration = ProviderRegistration {
            address,
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::NativeGuest,
        };
        if let Some(existing_identity) = self.targets.get(&address) {
            let existing = self.imports.get(existing_identity).ok_or_else(|| {
                format!(
                    "native guest export address {:#010x} has no provider registration",
                    address.0
                )
            })?;
            if existing.implementation != InternalProvider::NativeGuest
                || existing.address != address
            {
                return Err(format!(
                    "native guest export address {:#010x} is already assigned to a non-native provider",
                    address.0
                ));
            }
            // PE export tables may intentionally publish several names or
            // ordinals for the same function RVA. Keep one reverse lookup
            // identity for direct calls, but retain every IAT identity.
        } else {
            self.targets.insert(address, identity.clone());
        }
        self.imports.insert(identity, registration);
        Ok(())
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
            || self
                .data
                .values()
                .any(|address| *address == registration.address.0)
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
    pub fn register_data(
        &mut self,
        identity: ImportIdentity,
        guest_address: u32,
    ) -> Result<(), String> {
        if guest_address == 0 {
            return Err("guest data address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate guest import registration: {identity:?}"));
        }
        if self
            .targets
            .keys()
            .any(|address| address.0 == guest_address)
        {
            return Err(format!(
                "guest data address {guest_address:#010x} is already assigned to a callable provider"
            ));
        }
        // PE export tables may publish multiple names/ordinals for the same
        // data object. Data aliases are safe because IAT binding is keyed by
        // ImportIdentity and data addresses are never reverse-dispatched.
        self.data.insert(identity, guest_address);
        Ok(())
    }

    /// Returns the guest target for loader binding, whether callable or data.
    /// CPU CALL dispatch still resolves only callable providers.
    pub fn target_address(&self, identity: &ImportIdentity) -> Option<u32> {
        self.imports
            .get(identity)
            .map(|provider| provider.address.0)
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
        let target_identity = self.targets.get(&registration.address);
        let target_matches = target_identity == Some(identity);
        let native_alias_matches = registration.implementation == InternalProvider::NativeGuest
            && target_identity
                .and_then(|target_identity| self.imports.get(target_identity))
                .is_some_and(|target_registration| {
                    target_registration.implementation == InternalProvider::NativeGuest
                        && target_registration.address == registration.address
                });
        if !target_matches && !native_alias_matches {
            return Err(DispatchError::ProviderNotRegistered(identity.clone()));
        }
        Ok(registration)
    }

    /// Resolves a direct guest call/jump target that lies in the synthetic
    /// provider range. One guest address maps to exactly one provider identity.
    pub fn resolve_by_target(
        &self,
        target: GuestFunctionAddress,
    ) -> Result<(&ProviderRegistration, ImportIdentity), DispatchError> {
        let identity = self
            .targets
            .get(&target)
            .ok_or(DispatchError::UnknownProviderTarget(target.0))?;
        let registration = self
            .imports
            .get(identity)
            .ok_or_else(|| DispatchError::UnknownProviderTarget(target.0))?;
        Ok((registration, identity.clone()))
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
        self.invoke_with_io(identity, iat_value, frame, crt, &mut NoGuestIo)
    }

}
include!("registry_invoke.rs");
include!("registry_handlers/crt_01.rs");
include!("registry_handlers/crt_02.rs");
include!("registry_handlers/crt_03.rs");
include!("registry_handlers/winmm_01.rs");
include!("registry_handlers/kernel_01.rs");
include!("registry_handlers/kernel_02.rs");
include!("registry_handlers/kernel_03.rs");
include!("registry_handlers/kernel_04.rs");
include!("registry_handlers/kernel_05.rs");
include!("registry_handlers/ole_01.rs");
include!("registry_handlers/user_01.rs");
include!("registry_handlers/user_02.rs");
include!("registry_handlers/user_03.rs");
include!("registry_handlers/user_04.rs");
include!("registry_handlers/user_05.rs");
include!("registry_handlers/mfc_01.rs");
include!("registry_handlers/gdi_01.rs");
include!("registry_handlers/cpp_01.rs");
include!("registry_handlers/ddraw_01.rs");
include!("registry_handlers/ddraw_02.rs");
include!("registry_handlers/ddraw_03.rs");
include!("registry_handlers/d3d2_01.rs");
include!("registry_handlers/codeccrt_01.rs");
include!("registry_handlers/advapi_01.rs");
include!("registry_handlers/dinput_01.rs");
include!("registry_handlers/surface_01.rs");
include!("registry_handlers/surface_02.rs");
include!("registry_handlers/ddrawsurface_01.rs");
include!("registry_handlers/dsound_01.rs");
include!("registry_handlers/avi_01.rs");
include!("registry_handlers/msvfw_01.rs");
include!("registry_handlers/misc_01.rs");
