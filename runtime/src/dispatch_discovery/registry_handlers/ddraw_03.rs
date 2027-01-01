#[inline]
fn dispatch_arm_ddraw_palette_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> {
                let this = frame.arguments[0];
                match index {
                    0 => {
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_palette: [u8; 16] = [
                            0x84, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        if !crt.ddraw.palettes.contains_key(&this) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_palette.as_slice()
                        {
                            let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(this + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                            io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_add(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(next))
                    }
                    2 => {
                        Ok(ProviderReturn::U32(ddraw_palette_release(crt, io, this)?))
                    }
                    3 => {
                        let output = frame.arguments[1];
                        let Some(palette) = crt.ddraw.palettes.get(&this).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if output != 0 {
                            io.write_u32(output, palette.flags)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    4 => {
                        let base = frame.arguments[2] as usize;
                        let count = frame.arguments[3] as usize;
                        let entries_pointer = frame.arguments[4];
                        if entries_pointer == 0 || base.saturating_add(count) > 256 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(palette) = crt.ddraw.palettes.get(&this).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let mut bytes = Vec::with_capacity(count * 4);
                        for entry in &palette.entries[base..base + count] {
                            bytes.extend_from_slice(&entry.to_le_bytes());
                        }
                        io.write_bytes(entries_pointer, &bytes)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let entries_pointer = frame.arguments[3];
                        if entries_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw = io
                            .read_bytes(entries_pointer, 256 * 4)
                            .map_err(DispatchError::GuestIo)?;
                        let entries: Vec<u32> = raw
                            .chunks_exact(4)
                            .map(|chunk| {
                                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                            })
                            .collect();
                        let Some(palette) = crt.ddraw.palettes.get_mut(&this) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        palette.entries = entries;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    6 => {
                        let start = frame.arguments[2] as usize;
                        let count = frame.arguments[3] as usize;
                        let entries_pointer = frame.arguments[4];
                        if entries_pointer == 0 || start.saturating_add(count) > 256 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw = io
                            .read_bytes(entries_pointer, count * 4)
                            .map_err(DispatchError::GuestIo)?;
                        let Some(palette) = crt.ddraw.palettes.get_mut(&this) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        for (index, chunk) in raw.chunks_exact(4).enumerate() {
                            palette.entries[start + index] =
                                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "unimplemented IDirectDrawPalette method #{index}"
                    ))),
                }
            }
