#[inline]
fn dispatch_arm_unimplemented_trap(identity: &ImportIdentity) -> Result<ProviderReturn, DispatchError> {
                Err(DispatchError::UnimplementedProvider(identity.clone()))
            }

#[inline]
fn dispatch_arm_native_guest() -> Result<ProviderReturn, DispatchError> { Err(DispatchError::GuestIo(
                "native guest provider cannot run through host invocation".into(),
            )) }
