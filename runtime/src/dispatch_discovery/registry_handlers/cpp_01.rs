#[inline]
fn dispatch_arm_cpp_lockit_ctor(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(frame.ecx)) }

#[inline]
fn dispatch_arm_cpp_lockit_dtor() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::Void) }
