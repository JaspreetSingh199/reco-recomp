#[inline]
fn dispatch_arm_avifil_avi_file_init() -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_avifil_avi_stream_open_from_file_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let output_stream = frame.arguments[0];
                let path_pointer = frame.arguments[1];
                let stream_type = frame.arguments[2];
                let stream_index = frame.arguments[3];
                let path = if path_pointer != 0 {
                    read_guest_string_raw(io, path_pointer)?
                } else {
                    String::new()
                };
                if output_stream != 0 {
                    io.write_u32(output_stream, 0)
                        .map_err(DispatchError::GuestIo)?;
                }
                let guest_module_path = crt
                    .module_file_names
                    .get(&crt.main_module_base)
                    .map(String::as_str);
                let resolved_path = crt
                    .asset_root
                    .as_ref()
                    .and_then(|root| resolve_avi_asset(root, &path, guest_module_path));
                let mut opened_handle = 0u32;
                let error = if output_stream == 0 {
                    AVIERR_BADPARAM
                } else if let Some(resolved_path) = resolved_path.as_ref() {
                    match std::fs::read(resolved_path) {
                        Err(_) => AVIERR_FILEOPEN,
                        Ok(bytes) => match crate::avi::OwnedAviFile::parse(bytes) {
                            Err(_) => AVIERR_BADFORMAT,
                            Ok(file) => match file.select_stream(
                                stream_type.to_le_bytes(),
                                stream_index,
                            ) {
                                None => AVIERR_BADPARAM,
                                Some(selected) => match crt.avi.open_stream(file, selected) {
                                    None => AVIERR_MEMORY,
                                    Some(handle) => {
                                        if let Err(error) = io.write_u32(output_stream, handle) {
                                            crt.avi.release_stream(handle);
                                            return Err(DispatchError::GuestIo(error));
                                        }
                                        opened_handle = handle;
                                        0
                                    }
                                },
                            },
                        },
                    }
                } else {
                    AVIERR_FILEOPEN
                };
                if std::env::var_os("RECOIL_AVI_TRACE").is_some() {
                    let stream_type_bytes = stream_type.to_le_bytes();
                    let fourcc = String::from_utf8_lossy(&stream_type_bytes);
                    eprintln!(
                        "AVI_STREAM_OPEN path={path:?} resolved={:?} type={fourcc:?} index={} mode={:#x} handle={:#x} result={error:#010x}",
                        resolved_path.as_ref().map(|resolved| resolved.display().to_string()),
                        stream_index,
                        frame.arguments[4],
                        opened_handle,
                    );
                }
                // The retail AVI controller checks for a null stream on any
                // failed open and leaves its playback-active flag clear. This
                // allows its own null-controller fallback path to run; it is
                // preferable to trapping on an absent host codec or inventing
                // decoded frames.
                Ok(ProviderReturn::U32(error))
            }

#[inline]
fn dispatch_arm_avifil_avi_stream_release(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let references = crt.avi.release_stream(frame.arguments[0]);
                Ok(ProviderReturn::U32(references))
            }

#[inline]
fn dispatch_arm_avifil_avi_stream_info_a(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let stream_handle = frame.arguments[0];
                let output = frame.arguments[1];
                let output_size = frame.arguments[2] as i32;
                let Some(info) = crt
                    .avi
                    .stream(stream_handle)
                    .and_then(crate::avi::AviStreamHandle::info_a_bytes)
                else {
                    return Ok(ProviderReturn::U32(AVIERR_BADHANDLE));
                };
                if output == 0 {
                    return Ok(ProviderReturn::U32(AVIERR_BADPARAM));
                }
                if output_size < crate::avi::AVISTREAMINFOA_LEN as i32 {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                }
                io.write_bytes(output, &info)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_avifil_avi_stream_length(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let length = crt
                    .avi
                    .stream(frame.arguments[0])
                    .and_then(crate::avi::AviStreamHandle::length_samples)
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(length as u32))
            }

#[inline]
fn dispatch_arm_avifil_avi_stream_read_format(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let stream_handle = frame.arguments[0];
                let position = frame.arguments[1] as i32;
                let format_output = frame.arguments[2];
                let size_output = frame.arguments[3];
                let Some((format, valid_position)) = crt
                    .avi
                    .stream(stream_handle)
                    .and_then(|stream| {
                        stream.format_bytes().map(|format| {
                            (format, stream.contains_sample_position(position))
                        })
                    })
                else {
                    return Ok(ProviderReturn::U32(AVIERR_BADHANDLE));
                };
                if size_output == 0 {
                    return Ok(ProviderReturn::U32(AVIERR_BADPARAM));
                }
                if !valid_position {
                    return Ok(ProviderReturn::U32(AVIERR_BADPARAM));
                }
                let Ok(required_size) = i32::try_from(format.len()) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                let requested_size =
                    io.read_u32(size_output).map_err(DispatchError::GuestIo)? as i32;
                if format_output == 0 || requested_size <= 0 {
                    io.write_u32(size_output, required_size as u32)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(0));
                }
                let copy_len = (requested_size as usize).min(format.len());
                io.write_bytes(format_output, &format[..copy_len])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(size_output, required_size as u32)
                    .map_err(DispatchError::GuestIo)?;
                if requested_size < required_size {
                    return Ok(ProviderReturn::U32(AVIERR_BUFFERTOOSMALL));
                }
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_avifil_avi_stream_read(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let stream_handle = frame.arguments[0];
                let start = frame.arguments[1] as i32;
                let requested_samples = frame.arguments[2] as i32;
                let buffer = frame.arguments[3];
                let buffer_size = frame.arguments[4] as i32;
                if buffer!=0 {crt.msvfw.clear_video_read();}
                let bytes_output = frame.arguments[5];
                let samples_output = frame.arguments[6];
                let Some(stream) = crt.avi.stream(stream_handle) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADHANDLE));
                };

                if bytes_output != 0 {
                    io.write_u32(bytes_output, 0)
                        .map_err(DispatchError::GuestIo)?;
                }
                if samples_output != 0 {
                    io.write_u32(samples_output, 0)
                        .map_err(DispatchError::GuestIo)?;
                }
                if buffer_size < 0 {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                }
                if requested_samples < AVISTREAMREAD_CONVENIENT {
                    return Ok(ProviderReturn::U32(AVIERR_BADPARAM));
                }
                if requested_samples == AVISTREAMREAD_CONVENIENT
                    && bytes_output == 0
                    && samples_output == 0
                {
                    return Ok(ProviderReturn::U32(AVIERR_BADPARAM));
                }
                let Some(header) = stream.header() else {
                    return Ok(ProviderReturn::U32(AVIERR_BADHANDLE));
                };
                let range_start = i64::from(header.start);
                let range_end = range_start + i64::from(header.length);
                let start_position = i64::from(start);
                if start_position < range_start || start_position > range_end {
                    return Ok(ProviderReturn::U32(AVIERR_NODATA));
                }
                if start_position == range_end || requested_samples == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let relative_position = (start_position - range_start) as u64;
                let remaining_declared = (range_end - start_position) as u64;
                let sample_size = u64::from(header.sample_size);
                if sample_size == 0 {
                    let mut samples_to_read = if requested_samples == AVISTREAMREAD_CONVENIENT {
                        1
                    } else {
                        requested_samples as u64
                    };
                    samples_to_read = samples_to_read.min(remaining_declared).min(1);
                    if samples_to_read == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let Ok(relative_index) = usize::try_from(relative_position) else {
                        return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                    };
                    let Some(sample_bytes) = stream.variable_sample_bytes(relative_index) else {
                        return Ok(ProviderReturn::U32(AVIERR_NODATA));
                    };
                    let Ok(byte_count) = i32::try_from(sample_bytes.len()) else {
                        return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                    };
                    if buffer != 0 && (buffer_size as usize) < sample_bytes.len() {
                        return Ok(ProviderReturn::U32(AVIERR_BUFFERTOOSMALL));
                    }
                    if buffer != 0 && !sample_bytes.is_empty() {
                        io.write_bytes(buffer, sample_bytes)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    if bytes_output != 0 {
                        io.write_u32(bytes_output, byte_count as u32)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    if samples_output != 0 {
                        io.write_u32(samples_output, samples_to_read as u32)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    if buffer!=0 && header.stream_type==*b"vids"{
                        let origin=(matches!(&header.codec,b"IV50"|b"cvid") && frame.return_address==0x004643e2 &&
                            io.read_bytes(0x004643dd,7).is_ok_and(|b|b==[0xe8,0xea,0x1f,0x06,0,0x85,0xc0]))
                            .then_some(crate::vfw::VideoReadOrigin{stream:stream_handle,index:relative_index});
                        crt.msvfw.record_video_read_at(buffer,u32::from_le_bytes(header.codec),byte_count as u32,origin);
                    }
                    return Ok(ProviderReturn::U32(0));
                }

                let Some(total_bytes) = stream.stream_byte_len() else {
                    return Ok(ProviderReturn::U32(AVIERR_NODATA));
                };
                let total_units = total_bytes / sample_size;
                if relative_position >= total_units {
                    return Ok(ProviderReturn::U32(AVIERR_NODATA));
                }
                let available_units = total_units - relative_position;
                let remaining_units = remaining_declared.min(available_units);
                let requested_units = if requested_samples == AVISTREAMREAD_CONVENIENT {
                    (buffer_size as u64) / sample_size
                } else {
                    requested_samples as u64
                };
                // Fixed-size PCM samples must never be split across reads.
                // AVIStreamRead reports a short successful read when whole
                // samples fit, BUFFERTOOSMALL only if none fits.
                let capacity=(buffer_size as u64)/sample_size;
                if buffer!=0&&capacity==0&&remaining_units!=0{
                    return Ok(ProviderReturn::U32(AVIERR_BUFFERTOOSMALL));
                }
                let mut samples_to_read = requested_units.min(remaining_units);
                if buffer!=0{samples_to_read=samples_to_read.min(capacity);}
                if samples_to_read == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(byte_total) = samples_to_read.checked_mul(sample_size) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                let Ok(byte_total_signed) = i32::try_from(byte_total) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                if buffer == 0 {
                    if bytes_output != 0 {
                        io.write_u32(bytes_output, byte_total_signed as u32)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    if samples_output != 0 {
                        io.write_u32(samples_output, samples_to_read as u32)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    return Ok(ProviderReturn::U32(0));
                }

                let copy_bytes = byte_total;
                let Ok(copy_len) = usize::try_from(copy_bytes) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                let Some(byte_offset) = relative_position.checked_mul(sample_size) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                let Some(data) = stream.stream_bytes(byte_offset, copy_len) else {
                    return Ok(ProviderReturn::U32(AVIERR_NODATA));
                };
                if !data.is_empty() {
                    io.write_bytes(buffer, &data)
                        .map_err(DispatchError::GuestIo)?;
                }
                let Ok(bytes_read) = i32::try_from(copy_bytes) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                let samples_read = copy_bytes / sample_size;
                let Ok(samples_read) = i32::try_from(samples_read) else {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                };
                if bytes_output != 0 {
                    io.write_u32(bytes_output, bytes_read as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                if samples_output != 0 {
                    io.write_u32(samples_output, samples_read as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(0))
            }
