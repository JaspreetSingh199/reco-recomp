#[inline]
fn dispatch_arm_advapi_reg_open_key_ex_a() -> Result<ProviderReturn, DispatchError> {
                // No guest registry hive is modeled yet; report key-not-found.
                Ok(ProviderReturn::U32(2))
            }

#[inline]
fn dispatch_arm_advapi_reg_close_key() -> Result<ProviderReturn, DispatchError> { Ok(ProviderReturn::U32(0)) }

#[inline]
fn dispatch_arm_advapi_get_user_name_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let buffer = frame.arguments[0];
                let size_pointer = frame.arguments[1];
                if size_pointer == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let capacity = io_u32(io, size_pointer)? as usize;
                let name = b"Recoil";
                let required = name.len() + 1;
                if buffer == 0 || capacity < required {
                    io.write_u32(size_pointer, required as u32)
                        .map_err(DispatchError::GuestIo)?;
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = name.to_vec();
                bytes.push(0);
                io.write_bytes(buffer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(size_pointer, required as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
