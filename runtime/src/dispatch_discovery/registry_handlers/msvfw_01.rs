#[inline]
fn dispatch_arm_msvfw_icclose(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let Some(entry)=crt.msvfw.hic(handle) else{return Ok(ProviderReturn::U32(crate::vfw::ICERR_BADHANDLE));};
                if entry.driver_id!=0{
                    crt.msvfw.clear_video_read();
                    return Ok(ProviderReturn::VfwClose(handle));
                }
                if !crt.msvfw.release_hic(handle) {
                    return Ok(ProviderReturn::U32(crate::vfw::ICERR_NOTREADY));
                }
                crt.msvfw.clear_video_read();
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_msvfw_icsend_message(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let message = frame.arguments[1];
                let first = frame.arguments[2];
                let second = frame.arguments[3];
                match message {
                    crate::vfw::ICM_DECOMPRESS_BEGIN if !validate_vfw_bitmap_header(io, first)? || !validate_vfw_bitmap_header(io, second)? => Ok(ProviderReturn::U32(crate::vfw::ICERR_BADPARAM)),
                    crate::vfw::ICM_DECOMPRESS_BEGIN => match crt
                        .msvfw
                        .begin_decompress_call(handle, first, second)
                    {
                        Ok(call) => Ok(ProviderReturn::VfwDriverCall(call)),
                        Err(error) => Ok(ProviderReturn::U32(msvfw_error_result(error))),
                    },
                    crate::vfw::ICM_DECOMPRESS_END => match crt.msvfw.end_decompress_call(handle)
                    {
                        Ok(call) => Ok(ProviderReturn::VfwDriverCall(call)),
                        Err(error) => Ok(ProviderReturn::U32(msvfw_error_result(error))),
                    },
                    _ if crt.msvfw.hic(handle).is_some() => {
                        Ok(ProviderReturn::U32(crate::vfw::ICERR_UNSUPPORTED))
                    }
                    _ => Ok(ProviderReturn::U32(crate::vfw::ICERR_BADHANDLE)),
                }
            }

#[inline]
fn dispatch_arm_msvfw_icdecompress(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let handle = frame.arguments[0];
                let flags = frame.arguments[1];
                let input_format = frame.arguments[2];
                let input_data = frame.arguments[3];
                let output_format = frame.arguments[4];
                let output_data = frame.arguments[5];
                let handler=crt.msvfw.hic(handle).map_or(0,|e|e.codec.handler);
                let result = match crt
                    .msvfw
                    .ready_to_decompress(handle, input_format, output_format)
                {
                    Err(error) => msvfw_error_result(error),
                    Ok(()) => {
                        if flags != 0
                            || input_data == 0
                            || output_data == 0
                            || !validate_vfw_bitmap_header(io, input_format)?
                            || !validate_vfw_bitmap_header(io, output_format)?
                        {
                            crate::vfw::ICERR_BADPARAM
                        } else {
                            // A synthetic or unopened HIC cannot authorize a frame.
                            if crt.msvfw.hic(handle).is_some_and(|e|e.driver_id!=0) {
                                // Consume the one-shot sample length only on
                                // a valid, opened decoder's frame attempt.
                                let recent=crt.msvfw.take_video_read_at(input_data,handler);
                                let recent_size=recent.map(|(size,_)|size);
                                let origin=recent.and_then(|(_,origin)|origin);
                                if let Some((input_size,output_size))=vfw_frame_sizes(io,input_format,output_format,recent_size) {
                                    return Ok(ProviderReturn::VfwFrame(crate::vfw::VfwFrameCall{
                                        handle,flags,input_format,input_data,input_size,input_size_override:recent_size.is_some(),movie_origin:origin,output_format,output_data,output_size,
                                    }));
                                }
                                crate::vfw::ICERR_BADPARAM
                            }else{crate::vfw::ICERR_UNSUPPORTED}
                        }
                    }
                };
                Ok(ProviderReturn::U32(result))
            }

#[inline]
fn dispatch_arm_msvfw_iclocate(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let stream_type = frame.arguments[0];
                let handler = frame.arguments[1];
                let input_format = frame.arguments[2];
                let output_format = frame.arguments[3];
                let mode = frame.arguments[4];
                if !validate_vfw_bitmap_header(io, input_format)?
                    || !validate_vfw_bitmap_header(io, output_format)?
                {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = crt
                    .msvfw
                    .locate(stream_type, handler, mode, input_format, output_format)
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(handle))
            }
