#[inline]
fn dispatch_arm_dinput_create_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> { dinput_create_a(frame, crt, io) }

#[inline]
fn dispatch_arm_dinput_interface_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> {
                dinput_interface_method(index as usize, frame, crt, io)
            }

#[inline]
fn dispatch_arm_dinput_device_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> {
                dinput_device_method(index as usize, frame, crt, io)
            }
