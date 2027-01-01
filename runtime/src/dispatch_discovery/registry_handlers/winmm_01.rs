#[inline]
fn dispatch_arm_winmm_def_driver_proc(frame: &GuestCallFrame) -> Result<ProviderReturn, DispatchError> {
                // Default processing does not fabricate an opened driver or configuration dialog.
                Ok(ProviderReturn::U32(u32::from(matches!(frame.arguments[2],1|2|5|6|9|10))))
            }

#[inline]
fn dispatch_arm_winmm_time_get_time(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> { Ok(
                ProviderReturn::U32(crt.time_origin.elapsed().as_millis() as u32),
            ) }

#[inline]
fn dispatch_arm_winmm_aux_get_dev_caps_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
                #[cfg(feature="interactive")]
                let enabled=crt.live.is_some() && std::env::var_os("RECOIL_AUDIO").is_some();
                #[cfg(not(feature="interactive"))]
                let enabled=false;
                let method=match registration.implementation {
                    InternalProvider::WinmmAuxGetNumDevs=>0,
                    InternalProvider::WinmmAuxGetDevCapsA=>1,
                    InternalProvider::WinmmAuxGetVolume=>2,
                    _=>3,
                };
                audio::result(crt.audio.cd_aux(io,method,&frame.arguments,enabled))
            }

#[inline]
fn dispatch_arm_winmm_mci_send_command_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                #[cfg(feature="interactive")]
                let enabled=crt.live.is_some() && std::env::var_os("RECOIL_AUDIO").is_some();
                #[cfg(not(feature="interactive"))]
                let enabled=false;
                let result=crt.audio.mci(io,&frame.arguments,enabled);
                if std::env::var_os("RECOIL_MCI_TRACE").is_some(){
                    eprintln!("MCI device={:#x} command={:#x} flags={:#x} result={result:?}",frame.arguments[0],frame.arguments[1],frame.arguments[2]);
                }
                audio::result(result)
            }

#[inline]
fn dispatch_arm_winmm_mci_get_error_string_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let error = frame.arguments[0];
                let output = frame.arguments[1];
                let capacity = frame.arguments[2] as usize;
                if output == 0 || capacity == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let message = match error {
                    MCIERR_INVALID_DEVICE_ID => b"Invalid device ID.".as_slice(),
                    MCIERR_DEVICE_NOT_INSTALLED => b"The device is not installed.".as_slice(),
                    _ => b"Multimedia device unavailable.".as_slice(),
                };
                let count = message.len().min(capacity.saturating_sub(1));
                io.write_bytes(output, &message[..count])
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    output.checked_add(count as u32).ok_or_else(|| {
                        DispatchError::GuestIo("MCI error string address overflow".into())
                    })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
