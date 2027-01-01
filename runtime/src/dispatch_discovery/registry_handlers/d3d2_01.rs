#[cfg(feature = "d3d2-prototype")]
#[inline]
fn dispatch_arm_d3d2_method(iat_value: u32, frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let mut adapter = crt.d3d2.take().ok_or_else(|| DispatchError::GuestIo("D3D2 adapter not initialized".into()))?;
                let decoded = adapter.decode_provider(iat_value);
                let verbose = std::env::var_os("RECOIL_DDRAW_TRACE").is_some();
                if verbose {
                    eprintln!("D3D2_ENTER address={iat_value:#010x} method={decoded:?} args={:?}", frame.arguments);
                }
                let enumeration = match decoded {
                    Some((crate::d3d2::ObjectKind::Direct3D, 3, _)) => Some(false),
                    Some((crate::d3d2::ObjectKind::Device, 9, _)) => Some(true),
                    _ => None,
                };
                if let Some(texture) = enumeration {
                    let valid = adapter.resolve(frame.arguments[0], if texture { crate::d3d2::ObjectKind::Device } else { crate::d3d2::ObjectKind::Direct3D });
                    crt.d3d2 = Some(adapter);
                    valid.map_err(DispatchError::GuestIo)?;
                    let callback = frame.arguments[1];
                    let context = frame.arguments[2];
                    if callback == 0 { return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)); }
                    let mut publish = |bytes: &[u8]| -> Result<u32, DispatchError> {
                        let ptr = io.allocate(bytes.len() as u32).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(ptr, bytes).map_err(DispatchError::GuestIo)?;
                        Ok(ptr)
                    };
                    let arguments = if texture {
                        // DDSURFACEDESC (108 bytes), DDPF_RGB, RGB565.
                        let mut desc = vec![0u8;108];
                        for (offset,value) in [(0,108u32),(4,0x1000),(72,32),(76,0x40),(84,16),(88,0xf800),(92,0x07e0),(96,0x001f)] {
                            desc[offset..offset+4].copy_from_slice(&value.to_le_bytes());
                        }
                        vec![publish(&desc)?,context]
                    } else {
                        let hardware = crate::d3d2::PrototypeCapabilities::conservative().encode_device_desc(252).map_err(DispatchError::GuestIo)?;
                        let mut software = vec![0u8;252];
                        software[..4].copy_from_slice(&252u32.to_le_bytes());
                        vec![publish(&crate::d3d2::IID_HAL_DEVICE)?,publish(b"Recoil prototype HAL\0")?,publish(b"Recoil D3D2\0")?,publish(&hardware)?,publish(&software)?,context]
                    };
                    return Ok(ProviderReturn::GuestCallSequence { calls: vec![GuestCall { target: callback, arguments }], final_eax: Some(0) });
                }
                let result = adapter.invoke_live(io, crt, iat_value, &frame.arguments);
                if verbose || result.is_err() {
                    eprintln!("D3D2_RESULT method={decoded:?} result={result:?}");
                }
                crt.d3d2 = Some(adapter);
                result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo)
            }
