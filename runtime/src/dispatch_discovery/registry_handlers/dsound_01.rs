#[inline]
fn dispatch_arm_dsound_create(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                #[cfg(feature="interactive")]
                let enabled=crt.live.is_some() && std::env::var_os("RECOIL_AUDIO").is_some();
                #[cfg(not(feature="interactive"))]
                let enabled=false;
                audio::result(crt.audio.create(io,&frame.arguments,enabled))
            }

#[inline]
fn dispatch_arm_dsound_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> { audio::result(crt.audio.device(io,index,&frame.arguments)) }

#[inline]
fn dispatch_arm_dsound_buffer_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> { audio::result(crt.audio.buffer(io,index,&frame.arguments)) }
