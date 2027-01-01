#[inline]
fn dispatch_arm_ddraw_enumerate_a(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let callback = frame.arguments[0];
                let context = frame.arguments[1];
                if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                    eprintln!(
                        "DDRAW_ENUMERATE callback={callback:#010x} context={context:#010x} description=Primary Display Driver name=display"
                    );
                }
                if callback == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let description = b"Primary Display Driver\0";
                let name = b"display\0";
                let description_pointer = io
                    .allocate(description.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(description_pointer, description)
                    .map_err(DispatchError::GuestIo)?;
                let name_pointer = io
                    .allocate(name.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(name_pointer, name)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: callback,
                        arguments: vec![0, description_pointer, name_pointer, context],
                    }],
                    final_eax: Some(0),
                })
            }

#[inline]
fn dispatch_arm_ddraw_create(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let object_out = frame.arguments[1];
                if object_out == 0 {
                    return Ok(ProviderReturn::U32(0x8007_0057));
                }
                let vtable = io
                    .allocate((DDRAW_METHOD_COUNT * 4) as u32)
                    .map_err(DispatchError::GuestIo)?;
                for index in 0..DDRAW_METHOD_COUNT {
                    let entry = vtable
                        .checked_add(index as u32 * 4)
                        .ok_or_else(|| DispatchError::GuestIo("vtable overflow".into()))?;
                    io.write_provider_pointer(entry, ddraw_method_provider_address(index))
                        .map_err(DispatchError::GuestIo)?;
                }
                let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(object, &[0u8; 8])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(object, vtable)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(object.checked_add(4).unwrap(), 1)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(object_out, object)
                    .map_err(DispatchError::GuestIo)?;
                if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                    eprintln!("DDRAW_CREATE object={object:#010x} vtable={vtable:#010x}");
                }
                Ok(ProviderReturn::U32(0))
            }
