#[inline]
fn dispatch_arm_user_invalidate_rect(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let hwnd = frame.arguments[0];
                if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                if modal_owns_window(crt,hwnd){
                    let rect=ddraw_rect_bounds(io,frame.arguments[1])?;
                    modal_invalidate(crt,hwnd,rect,frame.arguments[2]!=0);
                    return Ok(ProviderReturn::U32(1));
                }
                let has_paint = crt
                    .message_queue
                    .iter()
                    .any(|message| message.hwnd == hwnd && message.message == 0x000f);
                if !has_paint {
                    push_guest_message(crt, hwnd, 0x000f, 0, 0);
                }
                Ok(ProviderReturn::U32(1))
            }

#[inline]
fn dispatch_arm_user_set_timer(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let id = frame.arguments[1];
                let elapse = frame.arguments[2];
                let callback = frame.arguments[3];
                if callback != 0 {
                    return Err(DispatchError::GuestIo(
                        "SetTimer timer callbacks are not supported".into(),
                    ));
                }
                let id = if id == 0 {
                    crt.timers
                        .keys()
                        .next_back()
                        .copied()
                        .unwrap_or(0)
                        .wrapping_add(1)
                        .max(1)
                } else {
                    id
                };
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    let interval = std::time::Duration::from_millis(u64::from(elapse.max(10)));
                    live.timers.insert(
                        (frame.arguments[0], id),
                        (std::time::Instant::now() + interval, interval),
                    );
                }
                crt.timers.insert(id, elapse);
                Ok(ProviderReturn::U32(id))
            }

#[inline]
fn dispatch_arm_user_kill_timer(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let id = frame.arguments[1];
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    return Ok(ProviderReturn::U32(u32::from(
                        live.timers.remove(&(frame.arguments[0], id)).is_some(),
                    )));
                }
                Ok(ProviderReturn::U32(u32::from(
                    crt.timers.remove(&id).is_some(),
                )))
            }
