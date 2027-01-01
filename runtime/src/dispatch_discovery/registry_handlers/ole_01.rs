#[inline]
fn dispatch_arm_ole_co_task_mem_alloc(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let p=io.allocate(frame.arguments[0].max(1)).unwrap_or(0);
                if p!=0{crt.com_task_allocations.insert(p);}
                Ok(ProviderReturn::U32(p))
            }

#[inline]
fn dispatch_arm_ole_co_task_mem_free(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let p=frame.arguments[0];
                if crt.com_task_allocations.contains(&p){
                    io.free(p).map_err(DispatchError::GuestIo)?;
                    crt.com_task_allocations.remove(&p);
                }
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_ole_co_free_unused_libraries() -> Result<ProviderReturn, DispatchError> {
                // No COM class server is loaded by this compatibility provider.
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_ole_string_from_guid2(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let [p,out,capacity]=frame.arguments[..3] else{unreachable!()};
                if p==0||out==0||(capacity as i32)<39{return Ok(ProviderReturn::U32(0));}
                let b=io.read_bytes(p,16).map_err(DispatchError::GuestIo)?;
                let id=format!("{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
                    u32::from_le_bytes(b[0..4].try_into().unwrap()),
                    u16::from_le_bytes(b[4..6].try_into().unwrap()),
                    u16::from_le_bytes(b[6..8].try_into().unwrap()),b[8],b[9],b[10],b[11],b[12],b[13],b[14],b[15]);
                let bytes:Vec<u8>=id.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect();
                io.write_bytes(out,&bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(39))
            }

#[inline]
fn dispatch_arm_ole_co_initialize(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                if frame.arguments[0] != 0 {
                    return Ok(ProviderReturn::U32(0x8007_0057)); // E_INVALIDARG
                }
                let was_initialized = crt.com_init_count != 0;
                crt.com_init_count = crt.com_init_count.saturating_add(1);
                Ok(ProviderReturn::U32(if was_initialized { 1 } else { 0 })) // S_FALSE / S_OK
            }

#[inline]
fn dispatch_arm_ole_co_uninitialize(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                crt.com_init_count = crt.com_init_count.saturating_sub(1);
                Ok(ProviderReturn::Void)
            }

#[inline]
fn dispatch_arm_ole_co_create_instance_unregistered(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let clsid = frame.arguments[0];
                let output = frame.arguments[4];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0x8000_4003)); // E_POINTER
                }
                io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                if clsid == 0 || frame.arguments[3] == 0 {
                    return Ok(ProviderReturn::U32(0x8000_4003)); // E_POINTER
                }
                // Validate both GUID references before reporting that no COM
                // class server is registered. This provider deliberately does
                // not fabricate an IChat object or return S_OK.
                io.read_bytes(clsid, 16).map_err(DispatchError::GuestIo)?;
                io.read_bytes(frame.arguments[3], 16)
                    .map_err(DispatchError::GuestIo)?;
                if crt.com_init_count == 0 {
                    return Ok(ProviderReturn::U32(0x8004_01f0)); // CO_E_NOTINITIALIZED
                }
                Ok(ProviderReturn::U32(0x8004_0154)) // REGDB_E_CLASSNOTREG
            }
