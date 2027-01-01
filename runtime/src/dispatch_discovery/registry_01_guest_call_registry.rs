impl GuestCallRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves a unique synthetic guest trap for an otherwise unresolved
    /// import. The trap never executes guest code; invoking it fails with the
    /// exact import identity.
    pub fn ensure_unimplemented_trap(&mut self, identity: ImportIdentity) -> Result<(), String> {
        if self.target_address(&identity).is_some() {
            return Ok(());
        }
        let address = self.next_trap_address;
        self.next_trap_address = address
            .checked_add(4)
            .ok_or("synthetic trap address overflow")?;
        self.register_internal(
            identity,
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl { argument_count: 0 },
                implementation: InternalProvider::UnimplementedTrap,
            },
        )
    }

    /// Registers an exported function inside a mapped native PE32 guest module.
    pub fn register_native_guest(
        &mut self,
        identity: ImportIdentity,
        address: GuestFunctionAddress,
    ) -> Result<(), String> {
        if address.0 == 0 {
            return Err("native guest export address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate native guest export: {identity:?}"));
        }
        if self.data.values().any(|existing| *existing == address.0) {
            return Err(format!(
                "native guest export address {:#010x} is already registered as data",
                address.0
            ));
        }

        let registration = ProviderRegistration {
            address,
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::NativeGuest,
        };
        if let Some(existing_identity) = self.targets.get(&address) {
            let existing = self.imports.get(existing_identity).ok_or_else(|| {
                format!(
                    "native guest export address {:#010x} has no provider registration",
                    address.0
                )
            })?;
            if existing.implementation != InternalProvider::NativeGuest
                || existing.address != address
            {
                return Err(format!(
                    "native guest export address {:#010x} is already assigned to a non-native provider",
                    address.0
                ));
            }
            // PE export tables may intentionally publish several names or
            // ordinals for the same function RVA. Keep one reverse lookup
            // identity for direct calls, but retain every IAT identity.
        } else {
            self.targets.insert(address, identity.clone());
        }
        self.imports.insert(identity, registration);
        Ok(())
    }

    pub fn register_internal(
        &mut self,
        identity: ImportIdentity,
        registration: ProviderRegistration,
    ) -> Result<(), String> {
        if registration.address.0 == 0 {
            return Err("guest provider address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate provider registration: {identity:?}"));
        }
        if self.targets.contains_key(&registration.address)
            || self
                .data
                .values()
                .any(|address| *address == registration.address.0)
        {
            return Err(format!(
                "guest provider address already assigned: {:#010x}",
                registration.address.0
            ));
        }
        self.targets.insert(registration.address, identity.clone());
        self.imports.insert(identity, registration);
        Ok(())
    }

    /// Registers an imported data symbol as a guest-owned storage address.
    /// Data bindings are deliberately not callable provider registrations.
    pub fn register_data(
        &mut self,
        identity: ImportIdentity,
        guest_address: u32,
    ) -> Result<(), String> {
        if guest_address == 0 {
            return Err("guest data address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate guest import registration: {identity:?}"));
        }
        if self
            .targets
            .keys()
            .any(|address| address.0 == guest_address)
        {
            return Err(format!(
                "guest data address {guest_address:#010x} is already assigned to a callable provider"
            ));
        }
        // PE export tables may publish multiple names/ordinals for the same
        // data object. Data aliases are safe because IAT binding is keyed by
        // ImportIdentity and data addresses are never reverse-dispatched.
        self.data.insert(identity, guest_address);
        Ok(())
    }

    /// Returns the guest target for loader binding, whether callable or data.
    /// CPU CALL dispatch still resolves only callable providers.
    pub fn target_address(&self, identity: &ImportIdentity) -> Option<u32> {
        self.imports
            .get(identity)
            .map(|provider| provider.address.0)
            .or_else(|| self.data.get(identity).copied())
    }

    /// Resolves a guest IAT call without trusting the IAT value by itself.
    /// The caller supplies identity from the PE import metadata for this slot.
    pub fn resolve_iat_target(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
    ) -> Result<&ProviderRegistration, DispatchError> {
        if iat_value == 0 {
            return Err(DispatchError::NullIatTarget);
        }
        let registration = self
            .imports
            .get(identity)
            .ok_or_else(|| DispatchError::ProviderNotRegistered(identity.clone()))?;
        if registration.address.0 != iat_value {
            return Err(DispatchError::IatTargetMismatch {
                expected: registration.address,
                actual: iat_value,
            });
        }
        let target_identity = self.targets.get(&registration.address);
        let target_matches = target_identity == Some(identity);
        let native_alias_matches = registration.implementation == InternalProvider::NativeGuest
            && target_identity
                .and_then(|target_identity| self.imports.get(target_identity))
                .is_some_and(|target_registration| {
                    target_registration.implementation == InternalProvider::NativeGuest
                        && target_registration.address == registration.address
                });
        if !target_matches && !native_alias_matches {
            return Err(DispatchError::ProviderNotRegistered(identity.clone()));
        }
        Ok(registration)
    }

    /// Resolves a direct guest call/jump target that lies in the synthetic
    /// provider range. One guest address maps to exactly one provider identity.
    pub fn resolve_by_target(
        &self,
        target: GuestFunctionAddress,
    ) -> Result<(&ProviderRegistration, ImportIdentity), DispatchError> {
        let identity = self
            .targets
            .get(&target)
            .ok_or(DispatchError::UnknownProviderTarget(target.0))?;
        let registration = self
            .imports
            .get(identity)
            .ok_or_else(|| DispatchError::UnknownProviderTarget(target.0))?;
        Ok((registration, identity.clone()))
    }

    /// Invokes only a registered runtime-owned implementation. This is the
    /// provider side of the boundary; CPU stack extraction/RET remains a
    /// separate guest-execution responsibility.
    pub fn registration(&self, identity: &ImportIdentity) -> Option<&ProviderRegistration> {
        self.imports.get(identity)
    }

    pub fn invoke(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
        frame: &GuestCallFrame,
        crt: &mut CrtState,
    ) -> Result<ProviderReturn, DispatchError> {
        self.invoke_with_io(identity, iat_value, frame, crt, &mut NoGuestIo)
    }

    pub fn invoke_with_io(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
        frame: &GuestCallFrame,
        crt: &mut CrtState,
        io: &mut dyn GuestIo,
    ) -> Result<ProviderReturn, DispatchError> {
        if frame.return_address == 0 {
            return Err(DispatchError::InvalidReturnAddress);
        }
        let registration = self.resolve_iat_target(identity, iat_value)?;
        let expected = registration.convention.argument_count();
        if frame.arguments.len() != expected {
            return Err(DispatchError::ArgumentCount {
                expected,
                actual: frame.arguments.len(),
            });
        }

        match registration.implementation {
            InternalProvider::CrtPurecall => Err(DispatchError::PureVirtualCall {
                return_address: frame.return_address,
            }),
            InternalProvider::WinmmDefDriverProc => {
                // Default processing does not fabricate an opened driver or configuration dialog.
                Ok(ProviderReturn::U32(u32::from(matches!(frame.arguments[2],1|2|5|6|9|10))))
            }
            InternalProvider::KernelLocalHandle => {
                let p=frame.arguments[0];
                if p!=0&&io.allocation_size(p).is_ok(){Ok(ProviderReturn::U32(p))}
                else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }
            InternalProvider::KernelFreeResource => {
                // Win32 resources are owned by the mapped image until unload.
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelFlushFileBuffers => {
                let h=frame.arguments[0];
                let result=if h==crt.std_handles[1]{std::io::stdout().flush()}
                    else if h==crt.std_handles[2]{std::io::stderr().flush()}
                    else if let Some(file)=crt.file_handles.get_mut(&h){file.file.sync_all()}
                    else{crt.last_error=6;return Ok(ProviderReturn::U32(0));};
                if result.is_err(){crt.last_error=29;}
                Ok(ProviderReturn::U32(u32::from(result.is_ok())))
            }
            InternalProvider::OleCoTaskMemAlloc => {
                let p=io.allocate(frame.arguments[0].max(1)).unwrap_or(0);
                if p!=0{crt.com_task_allocations.insert(p);}
                Ok(ProviderReturn::U32(p))
            }
            InternalProvider::OleCoTaskMemFree => {
                let p=frame.arguments[0];
                if crt.com_task_allocations.contains(&p){
                    io.free(p).map_err(DispatchError::GuestIo)?;
                    crt.com_task_allocations.remove(&p);
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::OleCoFreeUnusedLibraries => {
                // No COM class server is loaded by this compatibility provider.
                Ok(ProviderReturn::Void)
            }
            InternalProvider::OleStringFromGUID2 => {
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
            InternalProvider::UserIsRectEmpty => {
                let p=frame.arguments[0];
                if p==0{return Ok(ProviderReturn::U32(1));}
                let b=io.read_bytes(p,16).map_err(DispatchError::GuestIo)?;
                let at=|i:usize|i32::from_le_bytes(b[i..i+4].try_into().unwrap());
                Ok(ProviderReturn::U32(u32::from(at(0)>=at(8)||at(4)>=at(12))))
            }
            InternalProvider::UserMapWindowPoints => {
                let [from,to,p,count]=frame.arguments[..4] else{unreachable!()};
                let origin=|h|if h==0||h==DESKTOP_WINDOW_HANDLE{Some((0,0))}else{window_screen_origin(crt,h)};
                let (Some((fx,fy)),Some((tx,ty)))=(origin(from),origin(to))else{
                    crt.last_error=1400;return Ok(ProviderReturn::U32(0));
                };
                if count>65536||p==0&&count!=0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let dx=fx.wrapping_sub(tx);let dy=fy.wrapping_sub(ty);
                if count!=0{
                    let mut update=|b:&mut [u8]|{
                        for point in b.chunks_exact_mut(8){
                            let x=i32::from_le_bytes(point[..4].try_into().unwrap()).wrapping_add(dx);
                            let y=i32::from_le_bytes(point[4..].try_into().unwrap()).wrapping_add(dy);
                            point[..4].copy_from_slice(&x.to_le_bytes());point[4..].copy_from_slice(&y.to_le_bytes());
                        }Ok(())
                    };
                    io.update_bytes(p,count as usize*8,&mut update).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32((dx as u32&65535)|((dy as u32&65535)<<16)))
            }
            InternalProvider::OleCoInitialize => {
                if frame.arguments[0] != 0 {
                    return Ok(ProviderReturn::U32(0x8007_0057)); // E_INVALIDARG
                }
                let was_initialized = crt.com_init_count != 0;
                crt.com_init_count = crt.com_init_count.saturating_add(1);
                Ok(ProviderReturn::U32(if was_initialized { 1 } else { 0 })) // S_FALSE / S_OK
            }
            InternalProvider::OleCoUninitialize => {
                crt.com_init_count = crt.com_init_count.saturating_sub(1);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::OleCoCreateInstanceUnregistered => {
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
            InternalProvider::MfcGetModuleState => {
                // MFC42's AfxGetModuleState returns the active thread override,
                // falling back to its process-local _afxBaseModuleState. The
                // bootstrap currently models the single-thread base state.
                // This is deliberately an overallocated guest backing store,
                // not a claim about sizeof(AFX_MODULE_STATE).
                const STORAGE_BYTES: u32 = 0x1100;
                let state = match crt.mfc_base_module_state {
                    Some(address) => address,
                    None => {
                        let address = io
                            .allocate_aligned(STORAGE_BYTES, 4)
                            .map_err(DispatchError::GuestIo)?;
                        // MFC42's shared base-state constructor starts as a DLL
                        // module, sets the linked MFC version, and enables user
                        // control. The Recoil global initializer subsequently
                        // writes m_bDLL=FALSE and m_dwVersion=0x421 itself.
                        io.write_u32(address + 0x14, 1)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(address + 0x38, 1)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(address + 0x1040, 0x421)
                            .map_err(DispatchError::GuestIo)?;
                        crt.mfc_base_module_state = Some(address);
                        address
                    }
                };
                Ok(ProviderReturn::GuestPointer(state))
            }
            InternalProvider::CrtSetAppType => {
                let value = *frame
                    .arguments
                    .first()
                    .ok_or(DispatchError::ArgumentCount {
                        expected: 1,
                        actual: 0,
                    })?;
                crt.app_type = Some(CrtAppType::try_from(value)?);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtGetFmode => {
                Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS))
            }
            InternalProvider::CrtGetCommode => {
                Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS))
            }
            InternalProvider::CrtSetUserMathErr => {
                let handler = *frame
                    .arguments
                    .first()
                    .ok_or(DispatchError::ArgumentCount {
                        expected: 1,
                        actual: 0,
                    })?;
                crt.user_math_error_handler = Some(handler);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtControlFp => {
                let new_value = frame.arguments[0];
                let mask = frame.arguments[1] & !0x0008_0000;
                crt.fp_control_word = (crt.fp_control_word & !mask) | (new_value & mask);
                Ok(ProviderReturn::U32(crt.fp_control_word))
            }
            // The CPU reads the guest callback table and schedules each
            // non-null initializer through the normal guest execution loop.
            InternalProvider::CrtInitTerm => Ok(ProviderReturn::Void),
            InternalProvider::CrtGetMainArgs => {
                let argc_ptr = frame.arguments[0];
                let argv_ptr = frame.arguments[1];
                let env_ptr = frame.arguments[2];
                io.write_u32(argc_ptr, 1).map_err(DispatchError::GuestIo)?;
                io.write_u32(argv_ptr, CRT_ARGV_GUEST_ADDRESS)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(env_ptr, CRT_ENV_GUEST_ADDRESS)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelTlsAlloc => {
                let index = crt.tls_slots.iter().position(Option::is_none).or_else(|| {
                    (crt.tls_slots.len() < TLS_MINIMUM_AVAILABLE).then(|| crt.tls_slots.len())
                });
                match index {
                    Some(index) => {
                        if index == crt.tls_slots.len() {
                            crt.tls_slots.push(Some(0));
                        } else {
                            crt.tls_slots[index] = Some(0);
                        }
                        Ok(ProviderReturn::U32(index as u32))
                    }
                    None => Ok(ProviderReturn::U32(ICERR_UNSUPPORTED)),
                }
            }
            InternalProvider::KernelTlsGetValue => {
                let index = frame.arguments[0] as usize;
                let value = if crt.thread_id == 1 {
                    crt.tls_slots.get(index).and_then(|slot| *slot)
                } else {
                    crt.thread_tls.get(&(crt.thread_id, index)).copied()
                };
                Ok(ProviderReturn::U32(value.unwrap_or(0)))
            }
            InternalProvider::KernelTlsSetValue => {
                let index = frame.arguments[0] as usize;
                let value = frame.arguments[1];
                match crt.tls_slots.get_mut(index) {
                    Some(slot @ Some(_)) => {
                        if crt.thread_id == 1 {
                            *slot = Some(value);
                        } else {
                            crt.thread_tls.insert((crt.thread_id, index), value);
                        }
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::KernelTlsFree => {
                let index = frame.arguments[0] as usize;
                match crt.tls_slots.get_mut(index) {
                    Some(slot) if slot.is_some() => {
                        *slot = None;
                        crt.thread_tls.retain(|&(_, slot), _| slot != index);
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::KernelInitializeCriticalSection => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "KERNEL32.dll!InitializeCriticalSection",
                        argument: 0,
                        value: 0,
                    });
                }
                io.write_bytes(pointer, &[0u8; 24])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(
                    pointer.checked_add(4).ok_or_else(|| {
                        DispatchError::GuestIo("critical section pointer overflow".into())
                    })?,
                    u32::MAX,
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelDeleteCriticalSection
            | InternalProvider::KernelEnterCriticalSection
            | InternalProvider::KernelLeaveCriticalSection => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "KERNEL32.dll!CriticalSection",
                        argument: 0,
                        value: 0,
                    });
                }
                io.read_u32(pointer).map_err(DispatchError::GuestIo)?;
                let action = match registration.implementation {
                    InternalProvider::KernelEnterCriticalSection => {
                        ThreadAction::EnterCriticalSection(pointer)
                    }
                    InternalProvider::KernelLeaveCriticalSection => {
                        ThreadAction::LeaveCriticalSection(pointer)
                    }
                    _ => ThreadAction::DeleteCriticalSection(pointer),
                };
                Ok(ProviderReturn::Thread(action))
            }
            InternalProvider::KernelGetProcessHeap => {
                Ok(ProviderReturn::U32(crt.ensure_process_heap().unwrap_or(0)))
            }
            InternalProvider::KernelHeapCreate => {
                let handle = crt.next_heap_handle;
                let Some(next_handle) = handle.checked_add(4) else {
                    crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                    return Ok(ProviderReturn::U32(0));
                };
                crt.next_heap_handle = next_handle;
                crt.heaps.insert(handle, GuestHeap::default());
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::KernelHeapDestroy => {
                let handle = frame.arguments[0];
                if crt.process_heap==Some(handle){crt.last_error=6;return Ok(ProviderReturn::U32(0));}
                let Some(heap) = crt.heaps.remove(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                for pointer in heap.allocations.into_keys() {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelHeapAlloc => {
                let handle = frame.arguments[0];
                let flags = frame.arguments[1];
                let size = frame.arguments[2];
                if !crt.heaps.contains_key(&handle) {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                let pointer = match io.allocate(size) {
                    Ok(pointer) => pointer,
                    Err(_) => {
                        crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                        return Ok(ProviderReturn::U32(0));
                    }
                };
                if flags & 0x8 != 0 {
                    // HEAP_ZERO_MEMORY; fresh guest heap allocations are zero-filled.
                    let bytes = vec![0u8; size as usize];
                    io.write_bytes(pointer, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                }
                crt.heaps
                    .get_mut(&handle)
                    .expect("validated heap handle")
                    .allocations
                    .insert(pointer, size);
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelHeapReAlloc => {
                const ZERO_MEMORY: u32 = 0x8;
                const IN_PLACE_ONLY: u32 = 0x10;
                let [heap, flags, pointer, size] = frame
                    .arguments
                    .as_slice()
                    .try_into()
                    .expect("HeapReAlloc ABI");
                let Some(old_size) = crt
                    .heaps
                    .get(&heap)
                    .and_then(|heap| heap.allocations.get(&pointer))
                    .copied()
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                let in_place = io
                    .resize_allocation_in_place(pointer, size)
                    .map_err(DispatchError::GuestIo)?;
                let replacement = if in_place {
                    pointer
                } else if flags & IN_PLACE_ONLY != 0 {
                    return Ok(ProviderReturn::U32(0));
                } else {
                    let Ok(replacement) = io.allocate(size) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    replacement
                };
                let retain = old_size.min(size);
                let transfer = (|| -> Result<(), String> {
                    const CHUNK: u32 = 0x10000;
                    if !in_place {
                        for offset in (0..retain).step_by(CHUNK as usize) {
                            let data = io.read_bytes(
                                pointer + offset,
                                (retain - offset).min(CHUNK) as usize,
                            )?;
                            io.write_bytes(replacement + offset, &data)?;
                        }
                    }
                    if flags & ZERO_MEMORY != 0 && size > retain {
                        let zeros = vec![0; (size - retain).min(CHUNK) as usize];
                        for offset in (retain..size).step_by(CHUNK as usize) {
                            io.write_bytes(
                                replacement + offset,
                                &zeros[..(size - offset).min(CHUNK) as usize],
                            )?;
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = transfer {
                    if !in_place {
                        let _ = io.free(replacement);
                    }
                    return Err(DispatchError::GuestIo(error));
                }
                if !in_place {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                let allocations = &mut crt
                    .heaps
                    .get_mut(&heap)
                    .expect("validated heap")
                    .allocations;
                allocations.remove(&pointer);
                allocations.insert(replacement, size);
                Ok(ProviderReturn::U32(replacement))
            }
            InternalProvider::KernelHeapFree => {
                let handle = frame.arguments[0];
                let pointer = frame.arguments[2];
                let Some(heap) = crt.heaps.get_mut(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(1));
                }
                if heap.allocations.remove(&pointer).is_none() {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                io.free(pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelVirtualAlloc => {
                const MEM_COMMIT: u32 = 0x1000;
                const MEM_RESERVE: u32 = 0x2000;
                let requested_address = frame.arguments[0];
                let requested_size = frame.arguments[1];
                let allocation_type = frame.arguments[2];
                if requested_size == 0
                    || allocation_type & (MEM_COMMIT | MEM_RESERVE) == 0
                    || allocation_type & !(MEM_COMMIT | MEM_RESERVE) != 0
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                if requested_address == 0 {
                    // A new VirtualAlloc region has a 64 KiB allocation-granularity
                    // aligned base while its byte size is rounded to 4 KiB pages.
                    let Some(reserved_size) = round_up_u32(requested_size, VIRTUAL_PAGE_SIZE)
                    else {
                        crt.last_error = 87;
                        return Ok(ProviderReturn::U32(0));
                    };
                    let pointer =
                        match io.allocate_aligned(reserved_size, VIRTUAL_ALLOCATION_GRANULARITY) {
                            Ok(pointer) => pointer,
                            Err(_) => {
                                crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                                return Ok(ProviderReturn::U32(0));
                            }
                        };
                    let mut committed_pages = BTreeSet::new();
                    if allocation_type & MEM_COMMIT != 0 {
                        let Some(end) = pointer.checked_add(reserved_size) else {
                            let _ = io.free(pointer);
                            crt.last_error = 87;
                            return Ok(ProviderReturn::U32(0));
                        };
                        let mut page = pointer;
                        while page < end {
                            committed_pages.insert(page);
                            let Some(next) = page.checked_add(VIRTUAL_PAGE_SIZE) else {
                                break;
                            };
                            page = next;
                        }
                    }
                    crt.virtual_allocations.insert(
                        pointer,
                        VirtualRegion {
                            reserved_size,
                            committed_pages,
                        },
                    );
                    return Ok(ProviderReturn::U32(pointer));
                }
                if allocation_type & MEM_RESERVE != 0 {
                    // Reserving a specific address outside the synthetic heap is
                    // not supported; fail closed instead of aliasing memory.
                    crt.last_error = 487; // ERROR_INVALID_ADDRESS
                    return Ok(ProviderReturn::U32(0));
                }
                // MEM_COMMIT on an existing reservation: the address is rounded
                // down to the page boundary and the extent rounded up to pages,
                // matching VirtualAlloc's commit-range contract.
                let page_offset = requested_address & (VIRTUAL_PAGE_SIZE - 1);
                let aligned_address = requested_address - page_offset;
                let Some(span) = page_offset.checked_add(requested_size) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(commit_size) = round_up_u32(span, VIRTUAL_PAGE_SIZE) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(base) = virtual_region_base_for_range(crt, aligned_address, commit_size)
                else {
                    crt.last_error = 487; // ERROR_INVALID_ADDRESS
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(end) = aligned_address.checked_add(commit_size) else {
                    crt.last_error = 487;
                    return Ok(ProviderReturn::U32(0));
                };
                let region = crt
                    .virtual_allocations
                    .get_mut(&base)
                    .expect("validated virtual region");
                let mut page = aligned_address;
                while page < end {
                    region.committed_pages.insert(page);
                    page = page
                        .checked_add(VIRTUAL_PAGE_SIZE)
                        .expect("page address overflow after validated range");
                }
                Ok(ProviderReturn::U32(aligned_address))
            }
            InternalProvider::KernelVirtualFree => {
                const MEM_DECOMMIT: u32 = 0x4000;
                const MEM_RELEASE: u32 = 0x8000;
                let address = frame.arguments[0];
                let size = frame.arguments[1];
                let free_type = frame.arguments[2];
                if free_type == MEM_RELEASE {
                    if size != 0 {
                        crt.last_error = 87; // ERROR_INVALID_PARAMETER
                        return Ok(ProviderReturn::U32(0));
                    }
                    if !crt.virtual_allocations.contains_key(&address) {
                        crt.last_error = 487; // ERROR_INVALID_ADDRESS
                        return Ok(ProviderReturn::U32(0));
                    }
                    io.free(address).map_err(DispatchError::GuestIo)?;
                    crt.virtual_allocations.remove(&address);
                    return Ok(ProviderReturn::U32(1));
                }
                if free_type == MEM_DECOMMIT {
                    if address == 0 {
                        crt.last_error = 487; // ERROR_INVALID_ADDRESS
                        return Ok(ProviderReturn::U32(0));
                    }
                    // Windows decommits every page containing at least one byte
                    // in [address, address + size). A zero size is the special
                    // base-address form that decommits the entire reservation.
                    let (range_start, range_end) = if size == 0 {
                        let Some(region) = crt.virtual_allocations.get(&address) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        let Some(end) = address.checked_add(region.reserved_size) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        (address, end)
                    } else {
                        let Some(raw_end) = address.checked_add(size) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        let range_start = address & !(VIRTUAL_PAGE_SIZE - 1);
                        let Some(range_end) = round_up_u32(raw_end, VIRTUAL_PAGE_SIZE) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        (range_start, range_end)
                    };
                    let Some(range_size) = range_end.checked_sub(range_start) else {
                        crt.last_error = 487;
                        return Ok(ProviderReturn::U32(0));
                    };
                    let Some(base) = virtual_region_base_for_range(crt, range_start, range_size)
                    else {
                        crt.last_error = 487;
                        return Ok(ProviderReturn::U32(0));
                    };
                    let mut committed_pages = Vec::new();
                    {
                        let region = crt
                            .virtual_allocations
                            .get(&base)
                            .expect("validated virtual region");
                        let mut page = range_start;
                        while page < range_end {
                            if region.committed_pages.contains(&page) {
                                committed_pages.push(page);
                            }
                            let Some(next) = page.checked_add(VIRTUAL_PAGE_SIZE) else {
                                break;
                            };
                            page = next;
                        }
                    }
                    // Decommitted pages lose their contents; a later commit sees
                    // zero-filled memory, matching fresh Windows pages.
                    for page in &committed_pages {
                        io.write_bytes(*page, &[0u8; VIRTUAL_PAGE_SIZE as usize])
                            .map_err(DispatchError::GuestIo)?;
                    }
                    let region = crt
                        .virtual_allocations
                        .get_mut(&base)
                        .expect("validated virtual region");
                    for page in &committed_pages {
                        region.committed_pages.remove(page);
                    }
                    return Ok(ProviderReturn::U32(1));
                }
                crt.last_error = 87; // ERROR_INVALID_PARAMETER
                Ok(ProviderReturn::U32(0))
            }
            // Bootstrap process environment is intentionally empty. Each call
            // returns a separate writable double-NUL block, and Free consumes a
            // returned pointer at most once.
            InternalProvider::KernelGetEnvironmentStrings => {
                let bytes = vec![0u8; 2];
                let pointer = io
                    .allocate(bytes.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.insert(pointer, bytes.len() as u32);
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelGetEnvironmentStringsW => {
                let bytes = vec![0u8; 4];
                let pointer = io
                    .allocate(bytes.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.insert(pointer, bytes.len() as u32);
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelFreeEnvironmentStringsA
            | InternalProvider::KernelFreeEnvironmentStringsW => {
                let pointer = frame.arguments[0];
                if !crt.environment_blocks.contains_key(&pointer) {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                io.free(pointer).map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.remove(&pointer);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelGetLocaleInfoA | InternalProvider::KernelGetLocaleInfoW=>{
                let locale=frame.arguments[0];let kind=frame.arguments[1];let out=frame.arguments[2];let capacity=frame.arguments[3] as i32;
                let wide=registration.implementation==InternalProvider::KernelGetLocaleInfoW;
                // Match the fixed US-English/CP1252 guest locale, not host locale.
                if !matches!(locale,0|0x400|0x800|0x409)||capacity<0||kind&0x1fff0000!=0{
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                }
                let Some(value)=codec_locale_info(kind&0xffff)else{crt.last_error=1004;return Ok(ProviderReturn::U32(0));};
                let unit=if wide{2}else{1};
                let bytes:Vec<u8>=if kind&0x2000_0000!=0{
                    let Ok(number)=value.parse::<u32>()else{crt.last_error=1004;return Ok(ProviderReturn::U32(0));};
                    number.to_le_bytes().to_vec()
                }else if wide{value.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()}
                else{value.bytes().chain(std::iter::once(0)).collect()};
                let required=(bytes.len()/unit) as u32;
                if capacity==0{return Ok(ProviderReturn::U32(required));}
                if out==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                if (capacity as u32)<required{crt.last_error=122;return Ok(ProviderReturn::U32(0));}
                io.write_bytes(out,&bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelTerminateProcess=>{
                if frame.arguments[0]==u32::MAX{
                    Err(DispatchError::GuestProcessExit{exit_code:frame.arguments[1]})
                }else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }
            InternalProvider::KernelGetACP => Ok(ProviderReturn::U32(1252)),
            InternalProvider::KernelWideCharToMultiByte => {
                let code_page = frame.arguments[0];
                let Some(used_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                };
                let source = frame.arguments[2];
                let wide_count = frame.arguments[3] as i32;
                if source == 0 || wide_count < -1 || wide_count == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let destination = frame.arguments[4];
                let destination_capacity = frame.arguments[5] as i32;
                if destination_capacity < 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let default_pointer = frame.arguments[6];
                let used_default_pointer = frame.arguments[7];
                let default_byte = if default_pointer != 0 {
                    io.read_bytes(default_pointer, 1)
                        .map_err(DispatchError::GuestIo)?[0]
                } else {
                    b'?'
                };
                let units = read_wide_input(io, source, wide_count)?;
                let mut converted = Vec::new();
                let mut used_default = false;
                for scalar in utf16_units_to_scalars(&units) {
                    match scalar.and_then(|value| encode_scalar_to_ansi(value, used_code_page)) {
                        Some(bytes) => converted.extend_from_slice(&bytes),
                        None => {
                            used_default = true;
                            converted.push(default_byte);
                        }
                    }
                }
                let required = u32::try_from(converted.len())
                    .map_err(|_| DispatchError::GuestIo("converted string size overflow".into()))?;
                if destination_capacity == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if destination == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                if required > destination_capacity as u32 {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                io.write_bytes(destination, &converted)
                    .map_err(DispatchError::GuestIo)?;
                if used_default_pointer != 0 {
                    io.write_u32(used_default_pointer, u32::from(used_default))
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelMultiByteToWideChar => {
                let code_page = frame.arguments[0];
                let Some(used_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                };
                let source = frame.arguments[2];
                let byte_count = frame.arguments[3] as i32;
                if source == 0 || byte_count < -1 || byte_count == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let destination = frame.arguments[4];
                let destination_capacity = frame.arguments[5] as i32;
                if destination_capacity < 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = if byte_count == -1 {
                    let mut bytes = Vec::new();
                    let mut cursor = source;
                    loop {
                        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                        bytes.push(byte);
                        cursor = cursor
                            .checked_add(1)
                            .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                        if byte == 0 {
                            break;
                        }
                        if bytes.len() > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                    }
                    bytes
                } else {
                    let count = usize::try_from(byte_count)
                        .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                    if count > 8 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo("string too long".into()));
                    }
                    io.read_bytes(source, count)
                        .map_err(DispatchError::GuestIo)?
                };
                let mut units = Vec::new();
                if used_code_page == 65001 {
                    for ch in String::from_utf8_lossy(&bytes).chars() {
                        let mut buffer = [0u16; 2];
                        units.extend_from_slice(ch.encode_utf16(&mut buffer));
                    }
                } else {
                    for byte in bytes {
                        let ch = decode_bootstrap_ansi(byte, used_code_page).ok_or_else(|| {
                            DispatchError::GuestIo("unsupported code page".into())
                        })?;
                        let mut buffer = [0u16; 2];
                        units.extend_from_slice(ch.encode_utf16(&mut buffer));
                    }
                }
                let required = u32::try_from(units.len())
                    .map_err(|_| DispatchError::GuestIo("wide string size overflow".into()))?;
                if destination_capacity == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if destination == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                if units.len() > destination_capacity as usize {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                let mut wide = Vec::with_capacity(units.len() * 2);
                for unit in units {
                    wide.extend_from_slice(&unit.to_le_bytes());
                }
                io.write_bytes(destination, &wide)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelGetStdHandle => {
                let identifier = frame.arguments[0];
                match standard_handle_index(identifier) {
                    Some(index) => Ok(ProviderReturn::U32(crt.std_handles[index])),
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                }
            }
            InternalProvider::KernelSetStdHandle => {
                let identifier = frame.arguments[0];
                let handle = frame.arguments[1];
                match standard_handle_index(identifier) {
                    Some(index) => {
                        crt.std_handles[index] = handle;
                        Ok(ProviderReturn::U32(1))
                    }
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }
            InternalProvider::KernelGetFileType => {
                let handle = frame.arguments[0];
                if crt.std_handles.contains(&handle) {
                    Ok(ProviderReturn::U32(2)) // FILE_TYPE_CHAR
                } else if crt.file_handles.contains_key(&handle) {
                    Ok(ProviderReturn::U32(1)) // FILE_TYPE_DISK
                } else {
                    Ok(ProviderReturn::U32(0)) // FILE_TYPE_UNKNOWN
                }
            }
            InternalProvider::KernelSetHandleCount => Ok(ProviderReturn::U32(frame.arguments[0])),
            InternalProvider::KernelGetStringTypeA | InternalProvider::KernelGetStringTypeW => {
                let is_wide = frame.arguments.len() == 4;
                let (info_type, source, source_count, output) = if is_wide {
                    (
                        frame.arguments[0],
                        frame.arguments[1],
                        frame.arguments[2] as i32,
                        frame.arguments[3],
                    )
                } else {
                    (
                        frame.arguments[1],
                        frame.arguments[2],
                        frame.arguments[3] as i32,
                        frame.arguments[4],
                    )
                };
                if info_type != 1
                    || source == 0
                    || output == 0
                    || source_count == 0
                    || source_count < -1
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                let code_points: Vec<Option<u32>> = if is_wide {
                    let units = read_wide_input(io, source, source_count)?;
                    units
                        .into_iter()
                        .map(|unit| {
                            if (0xd800..=0xdfff).contains(&unit) {
                                None
                            } else {
                                Some(u32::from(unit))
                            }
                        })
                        .collect()
                } else {
                    let bytes = if source_count == -1 {
                        let mut bytes = Vec::new();
                        let mut cursor = source;
                        loop {
                            let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                            bytes.push(byte);
                            cursor = cursor
                                .checked_add(1)
                                .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                            if byte == 0 {
                                break;
                            }
                            if bytes.len() > 8 * 1024 * 1024 {
                                return Err(DispatchError::GuestIo("string too long".into()));
                            }
                        }
                        bytes
                    } else {
                        let count = usize::try_from(source_count)
                            .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                        if count > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                        io.read_bytes(source, count)
                            .map_err(DispatchError::GuestIo)?
                    };
                    bytes
                        .into_iter()
                        .map(|byte| Some(u32::from(byte)))
                        .collect()
                };
                let mut output_bytes = Vec::with_capacity(code_points.len() * 2);
                for code_point in code_points {
                    let bits = ctype1_bits(code_point.and_then(char::from_u32));
                    output_bytes.extend_from_slice(&bits.to_le_bytes());
                }
                io.write_bytes(output, &output_bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLCMapStringA | InternalProvider::KernelLCMapStringW => {
                let is_wide = matches!(
                    registration.implementation,
                    InternalProvider::KernelLCMapStringW
                );
                let flags = frame.arguments[1];
                let source = frame.arguments[2];
                let source_count = frame.arguments[3] as i32;
                let destination = frame.arguments[4];
                let destination_count = frame.arguments[5] as i32;
                const LCMAP_LOWERCASE: u32 = 0x0000_0100;
                const LCMAP_UPPERCASE: u32 = 0x0000_0200;
                const LCMAP_LINGUISTIC_CASING: u32 = 0x0100_0000;
                let casing = flags & (LCMAP_LOWERCASE | LCMAP_UPPERCASE);
                if source == 0
                    || source_count == 0
                    || source_count < -1
                    || destination_count < 0
                    || (destination_count > 0 && destination == 0)
                    || casing == 0
                    || casing == (LCMAP_LOWERCASE | LCMAP_UPPERCASE)
                    || flags & !(LCMAP_LOWERCASE | LCMAP_UPPERCASE | LCMAP_LINGUISTIC_CASING) != 0
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                let lowercase = casing == LCMAP_LOWERCASE;
                let (encoded, required) = if is_wide {
                    let units = read_wide_input(io, source, source_count)?;
                    // Legacy NLS casing uses simple, width-preserving mappings.
                    // Do not expand sharp-s or ligatures into multiple characters.
                    let mut mapped = Vec::with_capacity(units.len());
                    for item in char::decode_utf16(units.iter().copied()) {
                        match item {
                            Ok(ch) => {
                                let candidates: Vec<char> = if lowercase {
                                    ch.to_lowercase().collect()
                                } else {
                                    ch.to_uppercase().collect()
                                };
                                let chosen = if candidates.len() == 1 && candidates[0].len_utf16() == ch.len_utf16() {
                                    candidates[0]
                                } else { ch };
                                let mut buffer = [0u16; 2];
                                mapped.extend_from_slice(chosen.encode_utf16(&mut buffer));
                            }
                            Err(e) => mapped.push(e.unpaired_surrogate()),
                        }
                    }
                    let required = u32::try_from(mapped.len())
                        .map_err(|_| DispatchError::GuestIo("mapped string too long".into()))?;
                    let mut encoded = Vec::with_capacity(mapped.len() * 2);
                    for unit in mapped {
                        encoded.extend_from_slice(&unit.to_le_bytes());
                    }
                    (encoded, required)
                } else {
                    let bytes = if source_count == -1 {
                        let mut bytes = Vec::new();
                        let mut cursor = source;
                        loop {
                            let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                            bytes.push(byte);
                            cursor = cursor
                                .checked_add(1)
                                .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                            if byte == 0 {
                                break;
                            }
                            if bytes.len() > 8 * 1024 * 1024 {
                                return Err(DispatchError::GuestIo("string too long".into()));
                            }
                        }
                        bytes
                    } else {
                        let count = usize::try_from(source_count)
                            .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                        if count > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                        io.read_bytes(source, count)
                            .map_err(DispatchError::GuestIo)?
                    };
                    let mapped: Vec<u8> = bytes
                        .into_iter()
                        .map(|byte| {
                            if byte == 0 {
                                0
                            } else if lowercase {
                                byte.to_ascii_lowercase()
                            } else {
                                byte.to_ascii_uppercase()
                            }
                        })
                        .collect();
                    let required = u32::try_from(mapped.len())
                        .map_err(|_| DispatchError::GuestIo("mapped string too long".into()))?;
                    (mapped, required)
                };
                if destination_count == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if required > destination_count as u32 {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                io.write_bytes(destination, &encoded)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelGlobalAlloc => {
                let size = frame.arguments[1];
                let pointer = io.allocate(size).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelGlobalFree => {
                io.free(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelGlobalLock => {
                let pointer = frame.arguments[0];
                io.allocation_size(pointer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelGlobalUnlock => {
                io.allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelRtlUnwind => {
                return Err(DispatchError::GuestIo("RtlUnwind requires native SEH boundary".into()));
            }
            InternalProvider::KernelRaiseException => {
                return Err(DispatchError::InvalidArgument {provider:"KERNEL32.dll!RaiseException",argument:0,value:frame.arguments[0]});
            }
            InternalProvider::KernelGlobalHandle => {
                let p=frame.arguments[0];
                if p!=0 && io.allocation_size(p).is_ok(){Ok(ProviderReturn::U32(p))}
                else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }
            InternalProvider::KernelGlobalSize => {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::CrtMemset => {
                let destination = frame.arguments[0];
                let value = frame.arguments[1] as u8;
                let count = frame.arguments[2] as usize;
                if count > 256 * 1024 * 1024 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!memset",
                        argument: 2,
                        value: frame.arguments[2],
                    });
                }
                let bytes = vec![value; count];
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtMemcpy | InternalProvider::CrtMemmove => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if count > 256 * 1024 * 1024 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!memcpy",
                        argument: 2,
                        value: frame.arguments[2],
                    });
                }
                let bytes = io
                    .read_bytes(source, count)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtMemcmp => {
                let first = frame.arguments[0];
                let second = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let left = io
                    .read_bytes(first, count)
                    .map_err(DispatchError::GuestIo)?;
                let right = io
                    .read_bytes(second, count)
                    .map_err(DispatchError::GuestIo)?;
                let mut result = 0i32;
                for (a, b) in left.iter().zip(right.iter()) {
                    if a != b {
                        result = i32::from(*a) - i32::from(*b);
                        break;
                    }
                }
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::CrtStrlen => {
                let mut address = frame.arguments[0];
                let mut length = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    length = length
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strlen length overflow".into()))?;
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strlen address overflow".into()))?;
                    if length > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strlen exceeded safety bound".into(),
                        ));
                    }
                }
                Ok(ProviderReturn::U32(length))
            }
            InternalProvider::CrtStrcpy => {
                let destination = frame.arguments[0];
                let mut source = frame.arguments[1];
                let mut offset = 0u32;
                loop {
                    let byte = io.read_bytes(source, 1).map_err(DispatchError::GuestIo)?[0];
                    let target = destination.checked_add(offset).ok_or_else(|| {
                        DispatchError::GuestIo("strcpy destination overflow".into())
                    })?;
                    io.write_bytes(target, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    offset = offset
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcpy offset overflow".into()))?;
                    if byte == 0 {
                        break;
                    }
                    source = source
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcpy source overflow".into()))?;
                    if offset > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strcpy exceeded safety bound".into(),
                        ));
                    }
                }
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtStrcmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let result = loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        break i32::from(a) - i32::from(b);
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp left overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp right overflow".into()))?;
                };
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::CrtEhProlog => Ok(ProviderReturn::Void),
            InternalProvider::CrtSetMbCp => {
                let previous = crt.mb_codepage;
                crt.mb_codepage = frame.arguments[0] as i32;
                Ok(ProviderReturn::U32(previous as u32))
            }
            InternalProvider::CrtOnexit => {
                let callback = frame.arguments[0];
                if callback == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.onexit_callbacks.push(callback);
                Ok(ProviderReturn::U32(callback))
            }
            InternalProvider::CrtDllonexit => {
                let callback = frame.arguments[0];
                let begin_pointer = frame.arguments[1];
                let end_pointer = frame.arguments[2];
                if callback == 0 || begin_pointer == 0 || end_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let begin = io.read_u32(begin_pointer).map_err(DispatchError::GuestIo)?;
                let mut end = io.read_u32(end_pointer).map_err(DispatchError::GuestIo)?;
                // The retail CRT accepts an initially empty DLL onexit table:
                // both pointers are null until the first callback is registered.
                // A half-initialized pair is malformed and must not be repaired
                // by guessing which pointer the caller intended.
                if (begin == 0) != (end == 0) || end < begin || (end - begin) % 4 != 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let used = end - begin;
                let capacity = if begin == 0 {
                    0
                } else {
                    io.allocation_size(begin).map_err(DispatchError::GuestIo)?
                };
                if used > capacity {
                    return Ok(ProviderReturn::U32(0));
                }
                let required = used.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("__dllonexit table size overflow".into())
                })?;
                if required > capacity {
                    // Retail MSVCRT grows this table by 0x10 bytes per
                    // expansion: _msize(begin) + 0x10, followed by realloc.
                    // GuestIo exposes allocate/copy/free rather than host
                    // realloc, so preserve the guest-visible capacity policy
                    // while keeping the old table intact until allocation and
                    // copy have succeeded.
                    let new_capacity = capacity.checked_add(0x10).ok_or_else(|| {
                        DispatchError::GuestIo("__dllonexit table growth overflow".into())
                    })?;
                    if new_capacity < required || new_capacity > 0x0100_0000 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let new_begin = io.allocate(new_capacity).map_err(DispatchError::GuestIo)?;
                    if new_begin == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let old_callbacks = if used == 0 {
                        Vec::new()
                    } else {
                        io.read_bytes(begin, used as usize)
                            .map_err(DispatchError::GuestIo)?
                    };
                    io.write_bytes(new_begin, &old_callbacks)
                        .map_err(DispatchError::GuestIo)?;
                    let new_end = new_begin.checked_add(used).ok_or_else(|| {
                        DispatchError::GuestIo("__dllonexit end pointer overflow".into())
                    })?;
                    io.write_u32(begin_pointer, new_begin)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(end_pointer, new_end)
                        .map_err(DispatchError::GuestIo)?;
                    if begin != 0 {
                        io.free(begin).map_err(DispatchError::GuestIo)?;
                    }
                    end = new_end;
                }
                io.write_u32(end, callback)
                    .map_err(DispatchError::GuestIo)?;
                let next_end = end.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("__dllonexit end pointer overflow".into())
                })?;
                io.write_u32(end_pointer, next_end)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(callback))
            }
            InternalProvider::KernelLocalAlloc => {
                let size = frame.arguments[1];
                let pointer = io.allocate(size).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelLocalFree => {
                io.free(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelLocalLock => {
                let pointer = frame.arguments[0];
                io.allocation_size(pointer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelLocalUnlock => {
                io.allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLocalSize => {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::KernelGetVersion => {
                // Compatibility profile: Windows 2000 (5.0, build 2195).
                Ok(ProviderReturn::U32(0x0893_0005))
            }
            InternalProvider::KernelGetSystemInfo => {
                // NT-compatible 32-bit guest profile, not the host's 64-bit
                // address space or host CPU count. One cooperative guest CPU;
                // allocator granularity matches the existing VirtualAlloc model.
                let out=frame.arguments[0];
                let words=[0u32,VIRTUAL_PAGE_SIZE,0x00010000,0x7ffeffff,1,1,586,VIRTUAL_ALLOCATION_GRANULARITY,6];
                let data:Vec<u8>=words.into_iter().flat_map(u32::to_le_bytes).collect();
                io.write_bytes(out,&data).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetOEMCP => Ok(ProviderReturn::U32(437)),
            InternalProvider::KernelGetCPInfo => {
                let code_page = frame.arguments[0];
                let output = frame.arguments[1];
                if output == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(resolved_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let max_char_size: u32 = if resolved_code_page == 65001 { 4 } else { 1 };
                let mut info = [0u8; 20];
                info[..4].copy_from_slice(&max_char_size.to_le_bytes());
                info[4] = b'?';
                io.write_bytes(output, &info)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelGetProcessVersion => {
                let process_id = frame.arguments[0];
                Ok(ProviderReturn::U32(if process_id == 0 || process_id == 1 {
                    0x0004_0000
                } else {
                    0
                }))
            }
            InternalProvider::KernelGetCurrentProcessId => Ok(ProviderReturn::U32(1)),
            InternalProvider::KernelGetCurrentThreadId => Ok(ProviderReturn::U32(crt.thread_id)),
            InternalProvider::KernelCreateThread => {
                let [security, stack_size, entry, parameter, flags, id_out] = frame
                    .arguments
                    .as_slice()
                    .try_into()
                    .expect("CreateThread ABI");
                if security != 0 || flags & !4 != 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported CreateThread security={security:#x} flags={flags:#x}"
                    )));
                }
                Ok(ProviderReturn::Thread(ThreadAction::Create {
                    stack_size,
                    entry,
                    parameter,
                    suspended: flags & 4 != 0,
                    id_out,
                }))
            }
            InternalProvider::KernelResumeThread => Ok(ProviderReturn::Thread(
                ThreadAction::Resume(frame.arguments[0]),
            )),
            InternalProvider::KernelExitThread => Ok(ProviderReturn::Thread(ThreadAction::Exit(
                frame.arguments[0],
            ))),
            InternalProvider::KernelGetCurrentProcess => Ok(ProviderReturn::U32(u32::MAX)),
            InternalProvider::KernelGetCurrentThread => Ok(ProviderReturn::U32(u32::MAX - 1)),
            InternalProvider::GdiGetStockObject => {
                let index = frame.arguments[0] as i32;
                let handle = if let Some(handle) = crt.stock_gdi_objects.get(&index).copied() {
                    handle
                } else {
                    let handle = gdi_next_handle(crt);
                    crt.stock_gdi_objects.insert(index, handle);
                    let object = match index {
                        0 => GdiObject::Brush(0x00ff_ffff), // WHITE_BRUSH
                        1 => GdiObject::Brush(0x00c0_c0c0), // LTGRAY_BRUSH
                        2 => GdiObject::Brush(0x0080_8080), // GRAY_BRUSH
                        3 => GdiObject::Brush(0x0040_4040), // DKGRAY_BRUSH
                        4 => GdiObject::Brush(0x0000_0000), // BLACK_BRUSH
                        5 => GdiObject::Brush(u32::MAX),    // NULL_BRUSH / HOLLOW_BRUSH
                        10 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "Terminal".into(),
                        }), // OEM_FIXED_FONT
                        11 | 16 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "Courier New".into(),
                        }), // ANSI_FIXED_FONT / SYSTEM_FIXED_FONT
                        12 | 13 | 14 | 17 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "MS Sans Serif".into(),
                        }), // ANSI_VAR_FONT / SYSTEM_FONT / DEVICE_DEFAULT_FONT / DEFAULT_GUI_FONT
                        _ => GdiObject::Other,
                    };
                    crt.gdi_objects.insert(handle, object);
                    handle
                };
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiCreateSolidBrush => {
                let color = frame.arguments[0] & 0x00ff_ffff;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(handle, GdiObject::Brush(color));
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::CrtMalloc => {
                let pointer = io
                    .allocate(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CrtCalloc => {
                let total = frame.arguments[0].checked_mul(frame.arguments[1]).ok_or(
                    DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!calloc",
                        argument: 1,
                        value: frame.arguments[1],
                    },
                )?;
                let pointer = io.allocate(total).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CrtRealloc => {
                let old_pointer = frame.arguments[0];
                let new_size = frame.arguments[1];
                if old_pointer == 0 {
                    let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(pointer));
                }
                let old_size = io
                    .allocation_size(old_pointer)
                    .map_err(DispatchError::GuestIo)?;
                let keep = old_size.min(new_size) as usize;
                let bytes = io
                    .read_bytes(old_pointer, keep)
                    .map_err(DispatchError::GuestIo)?;
                let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.free(old_pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CrtFree => {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtMsize => {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::CrtCtype(kind) => {
                let value = frame.arguments[0] as i32;
                let byte = (value & 0xff) as u8;
                let result = match kind {
                    CtypeKind::Print => (0x20..=0x7e).contains(&byte),
                    CtypeKind::Cntrl => byte < 0x20 || byte == 0x7f,
                    CtypeKind::Space => {
                        matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
                    }
                    CtypeKind::Blank => byte == b' ' || byte == b'\t',
                    CtypeKind::Graph => (0x21..=0x7e).contains(&byte),
                    CtypeKind::Alnum => byte.is_ascii_alphanumeric(),
                    CtypeKind::Alpha => byte.is_ascii_alphabetic(),
                    CtypeKind::Digit => byte.is_ascii_digit(),
                    CtypeKind::Xdigit => byte.is_ascii_hexdigit(),
                    CtypeKind::Lower => byte.is_ascii_lowercase(),
                    CtypeKind::Upper => byte.is_ascii_uppercase(),
                    CtypeKind::Punct => byte.is_ascii_punctuation(),
                    CtypeKind::Ascii => byte < 0x80,
                    CtypeKind::ToLower => byte.is_ascii_uppercase(),
                    CtypeKind::ToUpper => byte.is_ascii_lowercase(),
                };
                match kind {
                    CtypeKind::ToLower => {
                        let converted = if result {
                            byte.to_ascii_lowercase()
                        } else {
                            byte
                        };
                        Ok(ProviderReturn::U32(u32::from(converted)))
                    }
                    CtypeKind::ToUpper => {
                        let converted = if result {
                            byte.to_ascii_uppercase()
                        } else {
                            byte
                        };
                        Ok(ProviderReturn::U32(u32::from(converted)))
                    }
                    _ => Ok(ProviderReturn::U32(u32::from(result))),
                }
            }
            InternalProvider::CrtStrdup => {
                let source = frame.arguments[0];
                let mut bytes = Vec::new();
                let mut address = source;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    bytes.push(byte);
                    if byte == 0 {
                        break;
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strdup address overflow".into()))?;
                    if bytes.len() > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strdup exceeded safety bound".into(),
                        ));
                    }
                }
                let length = u32::try_from(bytes.len())
                    .map_err(|_| DispatchError::GuestIo("strdup size overflow".into()))?;
                let destination = io.allocate(length).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::KernelLstrlenA => {
                let mut address = frame.arguments[0];
                if address == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut length = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    length = length.saturating_add(1);
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrlenA overflow".into()))?;
                }
                Ok(ProviderReturn::U32(length))
            }
            InternalProvider::UserGetCursorPos => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&crt.cursor_position.0.to_le_bytes());
                bytes.extend_from_slice(&crt.cursor_position.1.to_le_bytes());
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetCursorPos => {
                crt.cursor_position = (frame.arguments[0] as i32, frame.arguments[1] as i32);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLocalReAlloc | InternalProvider::KernelGlobalReAlloc => {
                let old_pointer = frame.arguments[0];
                let new_size = frame.arguments[1];
                if old_pointer == 0 {
                    let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(pointer));
                }
                let old_size = io
                    .allocation_size(old_pointer)
                    .map_err(DispatchError::GuestIo)?;
                let keep = old_size.min(new_size) as usize;
                let bytes = io
                    .read_bytes(old_pointer, keep)
                    .map_err(DispatchError::GuestIo)?;
                let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.free(old_pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CppLockitCtor => Ok(ProviderReturn::U32(frame.ecx)),
            InternalProvider::CppLockitDtor => Ok(ProviderReturn::Void),
            InternalProvider::KernelGetStartupInfoA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let mut buffer = [0u8; 68];
                buffer[0..4].copy_from_slice(&68u32.to_le_bytes());
                io.write_bytes(pointer, &buffer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetModuleHandleW => {
                let pointer=frame.arguments[0];
                if pointer==0{return Ok(ProviderReturn::U32(crt.main_module_base));}
                let mut units=Vec::new();
                for index in 0..4096u32{
                    let at=pointer.checked_add(index*2).ok_or_else(||DispatchError::GuestIo("module name overflow".into()))?;
                    let bytes=io.read_bytes(at,2).map_err(DispatchError::GuestIo)?;
                    let unit=u16::from_le_bytes([bytes[0],bytes[1]]);
                    if unit==0{break;}
                    units.push(unit);
                }
                if units.len()==4096{crt.last_error=126;return Ok(ProviderReturn::U32(0));}
                let Ok(name)=String::from_utf16(&units)else{crt.last_error=126;return Ok(ProviderReturn::U32(0));};
                let name=name.to_ascii_lowercase();
                let basename=name.rsplit(['/', '\\']).next().unwrap_or("");
                let result=crt.modules.get(basename).or_else(||crt.modules.get(&format!("{basename}.dll"))).or_else(||crt.modules.get(&format!("{basename}.exe"))).copied().unwrap_or(0);
                if result==0{crt.last_error=126;}
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::KernelGetModuleHandleA => {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(crt.main_module_base));
                }
                let mut bytes = Vec::new();
                let mut address = name_pointer;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    bytes.push(byte.to_ascii_lowercase());
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("module name overflow".into()))?;
                    if bytes.len() > 4096 {
                        return Err(DispatchError::GuestIo("module name too long".into()));
                    }
                }
                let raw = String::from_utf8_lossy(&bytes);
                let basename = raw.rsplit(['/', '\\']).next().unwrap_or(&raw).to_owned();
                let mut candidates = vec![basename.clone()];
                if !basename.contains('.') {
                    candidates.push(format!("{basename}.dll"));
                    candidates.push(format!("{basename}.exe"));
                }
                let mut result = candidates
                    .iter()
                    .find_map(|candidate| crt.modules.get(candidate).copied())
                    .unwrap_or(0);
                if result == 0 {
                    if basename == "ddraw.dll" {
                        result = 0x7300_0000;
                        crt.modules.insert(basename.to_owned(), result);
                    } else if basename == "dinput.dll" {
                        result = 0x7300_1000;
                        crt.modules.insert(basename.to_owned(), result);
                    }
                }
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::KernelSetErrorMode => {
                let previous = crt.error_mode;
                crt.error_mode = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::KernelExitProcess => Err(DispatchError::GuestProcessExit {
                exit_code: frame.arguments[0],
            }),
            InternalProvider::KernelGetModuleFileNameA => {
                let module = frame.arguments[0];
                let buffer = frame.arguments[1];
                let size = frame.arguments[2] as usize;
                if buffer == 0 || size == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let Some(path) = crt.module_file_names.get(&base) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let bytes = path.as_bytes();
                let copy = bytes.len().min(size.saturating_sub(1));
                io.write_bytes(buffer, &bytes[..copy])
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer
                        .checked_add(copy as u32)
                        .ok_or_else(|| DispatchError::GuestIo("filename buffer overflow".into()))?,
                    &[0u8],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(copy as u32))
            }
            InternalProvider::KernelGetSystemDirectoryA => {
                const SYSTEM_DIRECTORY: &[u8] = b"C:\\Windows\\System32";
                let buffer = frame.arguments[0];
                let size = frame.arguments[1] as usize;
                let required = SYSTEM_DIRECTORY.len() + 1;
                if buffer == 0 || size < required {
                    return Ok(ProviderReturn::U32(required as u32));
                }
                io.write_bytes(buffer, SYSTEM_DIRECTORY)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer
                        .checked_add(SYSTEM_DIRECTORY.len() as u32)
                        .ok_or_else(|| {
                            DispatchError::GuestIo("system directory buffer overflow".into())
                        })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(SYSTEM_DIRECTORY.len() as u32))
            }
            InternalProvider::KernelGetCurrentDirectoryA => {
                let size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let directory = current_guest_directory(crt);
                let required = directory.len() + 1;
                if buffer == 0 || size < required {
                    return Ok(ProviderReturn::U32(required as u32));
                }
                io.write_bytes(buffer, directory.as_bytes())
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer.checked_add(directory.len() as u32).ok_or_else(|| {
                        DispatchError::GuestIo("current directory buffer overflow".into())
                    })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(directory.len() as u32))
            }
            InternalProvider::KernelGetShortPathNameA=>{
                // Our guest volume has no generated 8.3 aliases. The API
                // returns the existing long spelling on such volumes.
                let input=frame.arguments[0];let out=frame.arguments[1];let cap=frame.arguments[2];
                if input==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let raw=read_guest_c_string_bytes(io,input)?;
                let dir=current_guest_directory(crt);
                let Some(path)=full_guest_path(&raw,dir.as_bytes())else{crt.last_error=123;return Ok(ProviderReturn::U32(0));};
                if !path.starts_with(b"C:\\")&&!path.starts_with(b"D:\\"){crt.last_error=123;return Ok(ProviderReturn::U32(0));}
                let path_text=String::from_utf8_lossy(&path);
                let known=crt.module_file_names.values().any(|name|name.eq_ignore_ascii_case(&path_text));
                if !known&&guest_file_attributes(&path_text,crt.asset_root.as_deref())==u32::MAX{
                    crt.last_error=2;return Ok(ProviderReturn::U32(0));
                }
                let len=raw.len() as u32;
                if cap<=len{return Ok(ProviderReturn::U32(len+1));}
                if out==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let mut bytes=raw;bytes.push(0);
                io.write_bytes(out,&bytes).map_err(DispatchError::GuestIo)?;Ok(ProviderReturn::U32(len))
            }
            InternalProvider::KernelWritePrivateProfileStringA=>{
                let [section,key,value,filename]=frame.arguments[..4]else{unreachable!()};
                if filename==0||section==0{crt.last_error=87;return Ok(ProviderReturn::U32(0));}
                let filename=read_guest_string_raw(io,filename)?;
                if !filename.eq_ignore_ascii_case("system.ini")&&!filename.eq_ignore_ascii_case("C:\\Windows\\system.ini"){
                    crt.last_error=50;return Ok(ProviderReturn::U32(0));
                }
                let section=read_guest_string_raw(io,section)?;
                let key=if key==0{None}else{Some(read_guest_string_raw(io,key)?)};
                let value=if value==0{None}else{Some(read_guest_string_raw(io,value)?)};
                let root=std::env::var("RECOIL_RUNTIME_FS").map(PathBuf::from).unwrap_or_else(|_|PathBuf::from("/tmp/recoil-runtime-fs"));
                let result=write_codec_profile(&root,&section,key.as_deref(),value.as_deref());
                if let Err(error)=result{crt.last_error=error;return Ok(ProviderReturn::U32(0));}
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserWinHelpA=>{
                // The optional Windows Help viewer is not provided. Do not
                // launch a host process or claim that a help window opened.
                crt.last_error=120;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelGetFullPathNameA => {
                let directory = current_guest_directory(crt);
                guest_full_path_name_a(io, &mut crt.last_error, &frame.arguments, directory.as_bytes())
            }
            InternalProvider::KernelGetCommandLineA => {
                Ok(ProviderReturn::U32(CRT_CMDLINE_GUEST_ADDRESS))
            }
            InternalProvider::KernelGetCommandLineW => {
                Ok(ProviderReturn::U32(CRT_WCMDLINE_GUEST_ADDRESS))
            }
            InternalProvider::KernelGetTimeZoneInformation => {
                const TIME_ZONE_ID_UNKNOWN: u32 = 0;
                const TIME_ZONE_INFORMATION_SIZE: usize = 172;
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    io.write_bytes(pointer, &[0u8; TIME_ZONE_INFORMATION_SIZE])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(TIME_ZONE_ID_UNKNOWN))
            }
            InternalProvider::KernelGetLocalTime | InternalProvider::KernelGetSystemTime => {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    let (seconds, millis) = current_unix_time();
                    write_system_time(io, pointer, seconds, millis)?;
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelFileTimeToSystemTime => {
                let file_time_pointer = frame.arguments[0];
                let system_time_pointer = frame.arguments[1];
                if file_time_pointer == 0 || system_time_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let low = io
                    .read_u32(file_time_pointer)
                    .map_err(DispatchError::GuestIo)? as u64;
                let high = io
                    .read_u32(file_time_pointer.wrapping_add(4))
                    .map_err(DispatchError::GuestIo)? as u64;
                let file_time = low | (high << 32);
                let seconds_since_1601 = (file_time / 10_000_000) as i64;
                let millis = ((file_time % 10_000_000) / 10_000) as u16;
                let unix_seconds = seconds_since_1601 - 116_444_736_000;
                write_system_time(io, system_time_pointer, unix_seconds, millis)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelFileTimeToLocalFileTime
            | InternalProvider::KernelLocalFileTimeToFileTime => {
                let source = frame.arguments[0];
                let destination = frame.arguments[1];
                if source == 0 || destination == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = io.read_bytes(source, 8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelSetUnhandledExceptionFilter => {
                let previous = crt.unhandled_exception_filter;
                crt.unhandled_exception_filter = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::KernelSystemTimeToFileTime => {
                let system_time_pointer = frame.arguments[0];
                let file_time_pointer = frame.arguments[1];
                if system_time_pointer == 0 || file_time_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = io
                    .read_bytes(system_time_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                let mut fields = [0u16; 8];
                for (index, field) in fields.iter_mut().enumerate() {
                    *field = u16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]]);
                }
                let year = i64::from(fields[0]);
                if year < 1601 {
                    return Ok(ProviderReturn::U32(0));
                }
                let unix_seconds = system_time_fields_to_unix(&fields);
                let file_time = (unix_seconds + 116_444_736_000) as u64 * 10_000_000
                    + u64::from(fields[7]) * 10_000;
                io.write_u32(file_time_pointer, file_time as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(file_time_pointer.wrapping_add(4), (file_time >> 32) as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::CrtMbsRchr | InternalProvider::CrtStrRchr => {
                let string = frame.arguments[0];
                let needle = (frame.arguments[1] & 0xff) as u8;
                let mut address = string;
                let mut found = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == needle {
                        found = address;
                    }
                    if byte == 0 {
                        break;
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strrchr overflow".into()))?;
                }
                Ok(ProviderReturn::U32(found))
            }
            InternalProvider::CrtMbsChr | InternalProvider::CrtStrChr => {
                let string = frame.arguments[0];
                let needle = (frame.arguments[1] & 0xff) as u8;
                let mut address = string;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == needle {
                        return Ok(ProviderReturn::U32(address));
                    }
                    if byte == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strchr overflow".into()))?;
                }
            }
            InternalProvider::CrtMbsInc => {
                let pointer = frame.arguments[0];
                io.read_bytes(pointer, 1).map_err(DispatchError::GuestIo)?;
                let next = pointer
                    .checked_add(1)
                    .ok_or_else(|| DispatchError::GuestIo("_mbsinc overflow".into()))?;
                Ok(ProviderReturn::U32(next))
            }
            InternalProvider::KernelLstrcpynA => {
                let destination = frame.arguments[0];
                let mut source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if destination == 0 || count == 0 {
                    return Ok(ProviderReturn::U32(destination));
                }
                let mut written = 0usize;
                while written + 1 < count {
                    let byte = io.read_bytes(source, 1).map_err(DispatchError::GuestIo)?[0];
                    let target = destination
                        .checked_add(written as u32)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcpynA overflow".into()))?;
                    io.write_bytes(target, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    written += 1;
                    if byte == 0 {
                        return Ok(ProviderReturn::U32(destination));
                    }
                    source = source.checked_add(1).ok_or_else(|| {
                        DispatchError::GuestIo("lstrcpynA source overflow".into())
                    })?;
                }
                let target = destination
                    .checked_add(written as u32)
                    .ok_or_else(|| DispatchError::GuestIo("lstrcpynA overflow".into()))?;
                io.write_bytes(target, &[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::KernelFindResourceA => {
                let module = frame.arguments[0];
                let name = ResourceKey::from_guest(io, frame.arguments[1])?;
                let kind = ResourceKey::from_guest(io, frame.arguments[2])?;
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let Some((data_rva, size)) = find_pe_resource(io, base, &kind, &name)? else {
                    return Ok(ProviderReturn::U32(0));
                };
                let handle = crt.next_resource_handle;
                crt.next_resource_handle = crt.next_resource_handle.saturating_add(1);
                crt.resource_handles.insert(
                    handle,
                    ResourceHandle {
                        module_base: base,
                        data_rva,
                        size,
                    },
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::KernelLoadResource => {
                let handle = frame.arguments[1];
                if crt.resource_handles.contains_key(&handle) {
                    Ok(ProviderReturn::U32(handle))
                } else {
                    Ok(ProviderReturn::U32(0))
                }
            }
            InternalProvider::KernelLockResource => {
                let handle = frame.arguments[0];
                let Some(resource) = crt.resource_handles.get(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let pointer = resource
                    .module_base
                    .checked_add(resource.data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("resource pointer overflow".into()))?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelSizeofResource => {
                let handle = frame.arguments[1];
                let size = crt
                    .resource_handles
                    .get(&handle)
                    .map(|resource| resource.size)
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::UserLoadStringA | InternalProvider::UserLoadStringW => {
                let wide=matches!(registration.implementation,InternalProvider::UserLoadStringW);
                let module = frame.arguments[0];
                let string_id = frame.arguments[1];
                let buffer = frame.arguments[2];
                let max_chars = frame.arguments[3] as usize;
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let block_id = (string_id / 16) + 1;
                let index = (string_id % 16) as usize;
                let Some((data_rva, data_size)) =
                    find_pe_resource(io, base, &ResourceKey::Id(6), &ResourceKey::Id(block_id))?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                let data_va = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                let end=data_va.checked_add(data_size).ok_or_else(||DispatchError::GuestIo("string resource overflow".into()))?;
                let mut cursor = data_va;
                let mut found: Option<(u32, usize)> = None;
                for current in 0..16usize {
                    if cursor.checked_add(2).is_none_or(|p|p>end){return Ok(ProviderReturn::U32(0));}
                    let length = io_u16(io, cursor)? as usize;
                    let text_va = cursor
                        .checked_add(2)
                        .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                    if text_va.checked_add((length*2) as u32).is_none_or(|p|p>end){return Ok(ProviderReturn::U32(0));}
                    if current == index {
                        found = Some((text_va, length));
                        break;
                    }
                    cursor = text_va
                        .checked_add((length * 2) as u32)
                        .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                }
                let Some((text_va, length)) = found else {
                    return Ok(ProviderReturn::U32(0));
                };
                if wide{
                    if buffer==0||(frame.arguments[3] as i32)<0{return Ok(ProviderReturn::U32(0));}
                    if max_chars==0{io.write_u32(buffer,text_va).map_err(DispatchError::GuestIo)?;return Ok(ProviderReturn::U32(length as u32));}
                    let count=length.min(max_chars-1);
                    let mut bytes=io.read_bytes(text_va,count*2).map_err(DispatchError::GuestIo)?;
                    bytes.extend_from_slice(&[0,0]);io.write_bytes(buffer,&bytes).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(count as u32));
                }
                if buffer == 0 || max_chars == 0 {
                    return Ok(ProviderReturn::U32(length.min(0xffff) as u32));
                }
                let utf16 = io
                    .read_bytes(text_va, length * 2)
                    .map_err(DispatchError::GuestIo)?;
                let mut output = Vec::new();
                for pair in utf16.chunks_exact(2) {
                    let unit = u16::from_le_bytes([pair[0], pair[1]]);
                    let byte = if unit <= 0xff { unit as u8 } else { b'?' };
                    output.push(byte);
                    if output.len() + 1 >= max_chars {
                        break;
                    }
                }
                let written = output.len();
                if hud_text_trace(2) {
                    eprintln!("HUD_RESOURCE caller={:#x} module={module:#x} id={string_id:#x} dest={buffer:#x} utf16_len={length} output_len={written} text=\"{}\"",frame.return_address,hud_ansi_preview(&output));
                }
                output.push(0);
                io.write_bytes(buffer, &output)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(written as u32))
            }
            InternalProvider::KernelLstrcatA => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let mut cursor = destination;
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                }
                let mut source_cursor = source;
                loop {
                    let byte = io
                        .read_bytes(source_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    io.write_bytes(cursor, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                    if byte == 0 {
                        break;
                    }
                    source_cursor = source_cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                }
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::KernelLstrcmpiA => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        let result = i32::from(a) - i32::from(b);
                        return Ok(ProviderReturn::U32(result as u32));
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcmpiA overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcmpiA overflow".into()))?;
                }
            }
            InternalProvider::UserSetWindowsHookExA => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.hooks.insert(
                    handle,
                    (
                        frame.arguments[0],
                        frame.arguments[1],
                        frame.arguments[2],
                        frame.arguments[3],
                    ),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserUnhookWindowsHookEx => {
                let removed = crt.hooks.remove(&frame.arguments[0]).is_some();
                Ok(ProviderReturn::U32(u32::from(removed)))
            }
            InternalProvider::UserFindWindowA => {
                let class_pointer = frame.arguments[0];
                let title_pointer = frame.arguments[1];
                let class_name = if class_pointer == 0 {
                    "<null>".to_owned()
                } else if class_pointer < 0x1_0000 {
                    format!("#ATOM:{class_pointer:#06x}")
                } else {
                    read_guest_ascii(io, class_pointer)?
                };
                let title = if title_pointer == 0 {
                    "<null>".to_owned()
                } else if title_pointer < 0x1_0000 {
                    format!("#ATOM:{title_pointer:#06x}")
                } else {
                    read_guest_ascii(io, title_pointer)?
                };
                let hwnd = find_window_a(crt, io, class_pointer, title_pointer)?;
                eprintln!(
                    "FINDWINDOWA class={class_name:?} title={title:?} class_ptr={class_pointer:#010x} title_ptr={title_pointer:#010x} result={hwnd:#010x}",
                );
                Ok(ProviderReturn::U32(hwnd))
            }
            InternalProvider::UserLoadIconA | InternalProvider::UserLoadCursorA => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiLoadBitmapA => {
                let module = frame.arguments[0];
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let key = ResourceKey::from_guest(io, frame.arguments[1])?;
                let Some((data_rva, size)) = find_pe_resource(io, base, &ResourceKey::Id(2), &key)?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                if !(40..=64*1024*1024).contains(&size) {
                    crt.last_error=13;return Ok(ProviderReturn::U32(0));
                }
                let data = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("bitmap resource overflow".into()))?;
                let raw = io
                    .read_bytes(data, size as usize)
                    .map_err(DispatchError::GuestIo)?;
                let (width,height,output)=match gdi_decode_bitmap_resource(&raw){
                    Ok(v)=>v,Err(_)=>{crt.last_error=13;return Ok(ProviderReturn::U32(0));}
                };
                let pixels=io.allocate(output.len() as u32).map_err(DispatchError::GuestIo)?;
                if let Err(error)=io.write_bytes(pixels,&output){
                    io.free(pixels).map_err(DispatchError::GuestIo)?;
                    return Err(DispatchError::GuestIo(error));
                }
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Bitmap(GdiBitmap {
                        width,
                        height,
                        bpp: 32,
                        pixels,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserGetSystemMetrics => {
                let value = match frame.arguments[0] {
                    0 => 1024,
                    1 => 768,
                    2 | 3 => 17,
                    4 => 19,
                    5 | 6 => 1,
                    7 | 8 => 3,
                    9 | 10 => 17,
                    11 | 12 | 13 | 14 => 32,
                    15 => 19,
                    16 => 1024,
                    17 => 768,
                    _ => 0,
                };
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::GdiCreateObject => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiSelectObject => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiDeleteObject => {
                let handle = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(gdi_delete_object(
                    io, crt, handle,
                )?)))
            }
            InternalProvider::GdiDeleteDC => {
                let handle = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(gdi_delete_dc(crt, handle))))
            }
            InternalProvider::GdiCreateCompatibleDC => {
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd: 0,
                        is_window_dc: false,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiCreateCompatibleBitmap => {
                let width = frame.arguments[1] as i32;
                let height = frame.arguments[2] as i32;
                if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
                    return Ok(ProviderReturn::U32(0));
                }
                let size = (width as u32) * (height as u32) * 4;
                let pixels = io.allocate(size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pixels, &vec![0u8; size as usize])
                    .map_err(DispatchError::GuestIo)?;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Bitmap(GdiBitmap {
                        width,
                        height,
                        bpp: 32,
                        pixels,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiCreateFont => {
                let is_indirect = frame.arguments.len() == 1;
                let (mut height, mut width, mut weight, italic, charset, face) = if is_indirect {
                    let pointer = frame.arguments[0];
                    if pointer == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let raw = io.read_bytes(pointer, 60).map_err(DispatchError::GuestIo)?;
                    let height = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                    let width = i32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
                    let weight = i32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
                    let italic = raw[20] != 0;
                    let end = raw[28..60].iter().position(|b| *b == 0).unwrap_or(32);
                    let face = String::from_utf8_lossy(&raw[28..28 + end]).into_owned();
                    (height, width, weight, italic, raw[23], face)
                } else {
                    let face_pointer = frame.arguments[13];
                    let face = if face_pointer != 0 {
                        read_guest_ascii(io, face_pointer)?
                    } else {
                        String::new()
                    };
                    (
                        frame.arguments[0] as i32,
                        frame.arguments[1] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5] != 0,
                        frame.arguments[8] as u8,
                        face,
                    )
                };
                if height == 0 {
                    height = 16;
                }
                if weight == 0 {
                    weight = 400;
                }
                let original=(height,width);
                let font_scale=retail_text_effective_scale(io,frame,is_indirect,crt.retail_ui_scale);
                let font_scale=retail_explicit_text_wrap_scale(io,crt,frame,is_indirect,font_scale,original);
                (height,width)=retail_text_font_dimensions(frame.return_address,is_indirect,font_scale,height,width);
                if (original!=(height,width) || font_scale!=crt.retail_ui_scale) && gdi_font_trace() {
                    eprintln!("UI_FONT_SCALE caller={:#x} scale={} original={original:?} effective=({height},{width})",frame.return_address,font_scale);
                }
                let handle = gdi_next_handle(crt);
                if gdi_font_trace() {
                    eprintln!("HUD_FONT_CREATE caller={:#x} font={handle:#x} face={face:?} height={height} width={width} weight={weight} italic={italic} charset={charset}",frame.return_address);
                }
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Font(GdiFont {
                        height,
                        width,
                        weight,
                        italic,
                        charset,
                        facename: face,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiGetObject | InternalProvider::GdiGetObjectA => {
                Ok(ProviderReturn::U32(gdi_get_object(io,crt,frame.arguments[0],frame.arguments[1],frame.arguments[2])?))
            }
            InternalProvider::GdiSelectObjectSemantic => {
                let hdc = frame.arguments[0];
                let object = frame.arguments[1];
                let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0));
                };
                let mut updated = dc;
                let old = match crt.gdi_objects.get(&object) {
                    Some(GdiObject::Bitmap(_)) => {
                        let previous = updated.bitmap;
                        updated.bitmap = object;
                        previous
                    }
                    Some(GdiObject::Font(_)) => {
                        let previous = updated.font;
                        updated.font = object;
                        if gdi_font_trace() {
                            eprintln!("HUD_FONT_SELECT caller={:#x} hdc={hdc:#x} font={object:#x}",frame.return_address);
                        }
                        previous
                    }
                    Some(GdiObject::Brush(_)) => {
                        crt.gdi_dc_brushes.insert(hdc, object).unwrap_or(0)
                    }
                    Some(GdiObject::Other) => 0,
                    _ => return Ok(ProviderReturn::U32(0)),
                };
                crt.gdi_objects.insert(hdc, GdiObject::Dc(updated));
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::GdiGetDeviceCaps => {
                let hdc = frame.arguments[0];
                if !matches!(crt.gdi_objects.get(&hdc), Some(GdiObject::Dc(_))) {
                    return Ok(ProviderReturn::U32(0));
                }
                let index = frame.arguments[1];
                let value = match index {
                    8 | 10 => 1024, // HORZRES/VERTRES
                    12 => 32,       // BITSPIXEL
                    14 => 1,        // PLANES
                    30 => 256,      // PALETTESIZE
                    38 => if gdi_system_palette(crt,hdc).is_some(){0x100}else{0}, // RC_PALETTE
                    104 => gdi_system_palette(crt,hdc).map_or(0,|p|p.len() as u32), // SIZEPALETTE
                    88 | 90 => 96,  // LOGPIXELSX/Y
                    _ => 0,
                };
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::GdiGetSystemPaletteEntries => {
                let count=gdi_get_system_palette_entries(io,crt,frame.arguments[0],
                    frame.arguments[1],frame.arguments[2],frame.arguments[3])?;
                Ok(ProviderReturn::U32(count))
            }
            InternalProvider::GdiBitBlt | InternalProvider::GdiStretchBlt => {
                let is_stretch = registration.implementation == InternalProvider::GdiStretchBlt;
                let rop = if is_stretch {
                    frame.arguments[10]
                } else {
                    frame.arguments[8]
                };
                if rop & 0x00ff_ffff != 0x00cc_0020 {
                    return Err(DispatchError::GuestIo(format!(
                        "unimplemented GDI blit rop {rop:#010x}"
                    )));
                }
                if is_stretch {
                    gdi_blit(
                        io,
                        crt,
                        frame.arguments[0],
                        frame.arguments[1] as i32,
                        frame.arguments[2] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5],
                        frame.arguments[6] as i32,
                        frame.arguments[7] as i32,
                        frame.arguments[8] as i32,
                        frame.arguments[9] as i32,
                    )?;
                } else {
                    gdi_blit(
                        io,
                        crt,
                        frame.arguments[0],
                        frame.arguments[1] as i32,
                        frame.arguments[2] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5],
                        frame.arguments[6] as i32,
                        frame.arguments[7] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                    )?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::GdiSetTextColor => {
                let hdc = frame.arguments[0];
                let color = frame.arguments[1];
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0xffff_ffff));
                };
                let previous = dc.text_color;
                dc.text_color = color;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::GdiSetBkColor => {
                let hdc = frame.arguments[0];
                let color = frame.arguments[1];
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0xffff_ffff));
                };
                let previous = dc.bk_color;
                dc.bk_color = color;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::GdiSetBkMode => {
                let hdc = frame.arguments[0];
                let mode = frame.arguments[1] as i32;
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0));
                };
                let previous = dc.bk_mode;
                dc.bk_mode = mode;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous as u32))
            }
            InternalProvider::GdiGetTextMetricsA => {
                let hdc = frame.arguments[0];
                let pointer = frame.arguments[1];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(raw) = gdi_text_metrics(crt, hdc) else {
                    return Ok(ProviderReturn::U32(0));
                };
                io.write_bytes(pointer, &raw)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::GdiGetTextExtentPoint32A => {
                let hdc = frame.arguments[0];
                let text = frame.arguments[1];
                let count = frame.arguments[2] as i32;
                let size_pointer = frame.arguments[3];
                if size_pointer == 0
                    || count < 0
                    || (count > 0 && text == 0)
                    || !matches!(crt.gdi_objects.get(&hdc), Some(GdiObject::Dc(_)))
                {
                    return Ok(ProviderReturn::U32(0));
                }
                size_pointer.checked_add(8).ok_or_else(|| {
                    DispatchError::GuestIo("GetTextExtentPoint32A SIZE address overflow".into())
                })?;
                let raw = io
                    .read_bytes(text, count as usize)
                    .map_err(DispatchError::GuestIo)?;
                let (mut height, nominal_width) = gdi_font_metrics(crt, hdc);
                let total_width = if let Some(f) = gdi_system_font(crt, hdc) {
                    height = f.metrics.height;
                    f.measure(&raw)
                } else { gdi_measure_text(&raw, nominal_width) };
                io.write_u32(size_pointer, total_width as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(size_pointer + 4, height as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserDrawTextA => {
                let hdc = frame.arguments[0];
                let text = frame.arguments[1];
                let count = frame.arguments[2] as i32;
                let rect_pointer = frame.arguments[3];
                let flags = frame.arguments[4];
                if rect_pointer == 0 || text == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                if count > 1024 * 1024 || count < -1 { return Ok(ProviderReturn::U32(0)); }
                let raw = if count < 0 {
                    let mut bytes = Vec::new();
                    let mut cursor = text;
                    loop {
                        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                        if byte == 0 {
                            break;
                        }
                        bytes.push(byte);
                        cursor = cursor.checked_add(1).ok_or_else(|| {
                            DispatchError::GuestIo("DrawTextA string address overflow".into())
                        })?;
                        if bytes.len() > 1024 * 1024 {
                            return Err(DispatchError::GuestIo(
                                "DrawTextA string exceeds 1 MiB".into(),
                            ));
                        }
                    }
                    bytes
                } else {
                    io.read_bytes(text, count as usize)
                        .map_err(DispatchError::GuestIo)?
                };
                let bounds = ddraw_rect_bounds(io, rect_pointer)?.ok_or_else(|| {
                    DispatchError::GuestIo("DrawTextA received a null RECT".into())
                })?;
                if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
                    let dc = crt.gdi_objects.get(&hdc);
                    eprintln!("HUD_DRAWTEXT return={:#x} hdc={hdc:#x} bytes={} flags={flags:#x} bounds={bounds:?} dc={dc:?}", frame.return_address, raw.len());
                }
                let trace = hud_draw_trace(frame.return_address, flags, &raw);
                if trace {
                    eprintln!("HUD_ANSI caller={:#x} ptr={text:#x} hdc={hdc:#x} count={count} bytes={} flags={flags:#x} rect={bounds:?} text=\"{}\"",frame.return_address,raw.len(),hud_ansi_preview(&raw));
                }
                let height = gdi_draw_text(io, crt, hdc, &raw, bounds, rect_pointer, flags)?;
                if trace {
                    eprintln!("HUD_LAYOUT caller={:#x} ptr={text:#x} height={height} rect_after={:?}",frame.return_address,ddraw_rect_bounds(io,rect_pointer).ok().flatten());
                }
                Ok(ProviderReturn::U32(height))
            }
            InternalProvider::UserGetClassInfoA => {
                let instance = frame.arguments[0];
                let selector = frame.arguments[1];
                let out = frame.arguments[2];
                if selector == 0 || out == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let requested = if selector > 0xffff { Some(read_guest_ascii(io, selector)?) } else { None };
                let Some(class) = crt.window_classes.iter().find_map(|(name, class)| {
                    let matches = requested.as_ref().map_or(class.atom == selector, |value| name.eq_ignore_ascii_case(value));
                    (matches && (instance == class.instance || (instance == 0 && class.style & 0x4000 != 0))).then_some(class)
                }) else {
                    crt.last_error = 1411;
                    return Ok(ProviderReturn::U32(0));
                };
                let is_ex = identity.symbol == ImportSymbol::Name("GetClassInfoExA".into());
                let mut words = vec![class.style, class.wnd_proc, 0, 0, class.instance, class.icon, class.cursor, class.background, 0, selector];
                if is_ex {
                    words.insert(0, 48);
                    words.push(class.icon);
                }
                let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
                io.write_bytes(out, &bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            },
            InternalProvider::UserRegisterClassA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let is_ex = identity.symbol == ImportSymbol::Name("RegisterClassExA".into());
                let base = if is_ex { 4 } else { 0 };
                let style = io_u32(io, pointer.checked_add(base).unwrap())?;
                let wnd_proc = io_u32(io, pointer.checked_add(base + 4).unwrap())?;
                let instance = io_u32(io, pointer.checked_add(base + 16).unwrap())?;
                let icon = io_u32(io, pointer.checked_add(base + 20).unwrap())?;
                let cursor = io_u32(io, pointer.checked_add(base + 24).unwrap())?;
                let background = io_u32(io, pointer.checked_add(base + 28).unwrap())?;
                let name_pointer = io_u32(io, pointer.checked_add(base + 36).unwrap())?;
                if name_pointer == 0 || wnd_proc == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                eprintln!("REGCLASS name={name:?} wndproc={wnd_proc:#x} style={style:#x} bg={background:#x}");
                let atom = if let Some(existing) = crt.window_classes.get(&name) {
                    existing.atom
                } else {
                    let atom = crt.next_class_atom;
                    crt.next_class_atom += 1;
                    crt.window_classes.insert(
                        name,
                        WindowClass {
                            atom,
                            wnd_proc,
                            instance,
                            cursor,
                            icon,
                            background,
                            style,
                        },
                    );
                    atom
                };
                Ok(ProviderReturn::U32(atom))
            }
            InternalProvider::UserUnregisterClassA => {
                let class_pointer = frame.arguments[0];
                let instance = frame.arguments[1];
                if class_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let class_name = if class_pointer <= 0xffff {
                    crt.window_classes.iter().find_map(|(name, class)| {
                        (class.atom == class_pointer && class.instance == instance)
                            .then(|| name.clone())
                    })
                } else {
                    let requested = read_guest_ascii(io, class_pointer)?;
                    crt.window_classes
                        .keys()
                        .find(|name| name.eq_ignore_ascii_case(&requested))
                        .cloned()
                };
                let Some(class_name) = class_name else {
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(class) = crt.window_classes.get(&class_name) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if class.instance != instance
                    || crt
                        .window_class
                        .values()
                        .any(|active| active.eq_ignore_ascii_case(&class_name))
                {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_classes.remove(&class_name);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLoadLibraryA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let raw = read_guest_ascii(io, pointer)?;
                let basename = raw.rsplit(['/', '\\']).next().unwrap_or(&raw);
                let mut candidates = vec![basename.to_owned()];
                if !basename.contains('.') {
                    candidates.push(format!("{basename}.dll"));
                }
                let mut result = candidates
                    .iter()
                    .find_map(|candidate| crt.modules.get(candidate).copied())
                    .unwrap_or(0);
                if result == 0 {
                    if basename == "ddraw.dll" {
                        result = 0x7300_0000;
                        crt.modules.insert(basename.to_owned(), result);
                    } else if basename == "dinput.dll" {
                        result = 0x7300_1000;
                        crt.modules.insert(basename.to_owned(), result);
                    }
                }
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSetRectEmpty => {
                let rect = frame.arguments[0];
                io.write_bytes(rect, &[0u8; 16])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetRect => {
                let rect = frame.arguments[0];
                let mut bytes = Vec::with_capacity(16);
                for value in &frame.arguments[1..5] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(rect, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserCopyRect => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let rect = io.read_bytes(source, 16).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &rect)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserOffsetRect => {
                let rect = frame.arguments[0];
                let dx = frame.arguments[1] as i32;
                let dy = frame.arguments[2] as i32;
                let mut values = [
                    io_u32(io, rect)? as i32,
                    io_u32(io, rect.checked_add(4).unwrap())? as i32,
                    io_u32(io, rect.checked_add(8).unwrap())? as i32,
                    io_u32(io, rect.checked_add(12).unwrap())? as i32,
                ];
                values[0] = values[0].wrapping_add(dx);
                values[2] = values[2].wrapping_add(dx);
                values[1] = values[1].wrapping_add(dy);
                values[3] = values[3].wrapping_add(dy);
                for (index, value) in values.iter().enumerate() {
                    io.write_bytes(
                        rect.checked_add(index as u32 * 4).unwrap(),
                        &value.to_le_bytes(),
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserInflateRect => {
                let rect = frame.arguments[0];
                let dx = frame.arguments[1] as i32;
                let dy = frame.arguments[2] as i32;
                let mut values = [
                    io_u32(io, rect)? as i32,
                    io_u32(io, rect.checked_add(4).unwrap())? as i32,
                    io_u32(io, rect.checked_add(8).unwrap())? as i32,
                    io_u32(io, rect.checked_add(12).unwrap())? as i32,
                ];
                values[0] = values[0].wrapping_sub(dx);
                values[2] = values[2].wrapping_add(dx);
                values[1] = values[1].wrapping_sub(dy);
                values[3] = values[3].wrapping_add(dy);
                for (index, value) in values.iter().enumerate() {
                    io.write_bytes(
                        rect.checked_add(index as u32 * 4).unwrap(),
                        &value.to_le_bytes(),
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserEqualRect => {
                let left = io
                    .read_bytes(frame.arguments[0], 16)
                    .map_err(DispatchError::GuestIo)?;
                let right = io
                    .read_bytes(frame.arguments[1], 16)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(u32::from(left == right)))
            }
            InternalProvider::KernelGetTempPathA => {
                let buffer_size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let path = b"C:\\Temp\\";
                if buffer != 0 && buffer_size > path.len() {
                    io.write_bytes(buffer, path)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_bytes(buffer.checked_add(path.len() as u32).unwrap(), &[0])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(path.len() as u32))
            }
            InternalProvider::CrtFreopen => {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                let stream = frame.arguments[2];
                if stream == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                if filename == 0 {
                    crt.file_handles.remove(&stream);
                    return Ok(ProviderReturn::U32(0));
                }
                let guest_path = read_guest_string_raw(io, filename)?;
                let mode_text = if mode == 0 {
                    "<null>".to_owned()
                } else {
                    read_guest_string_raw(io, mode)?
                };
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "CRT_FREOPEN path={guest_path:?} mode={mode_text:?} resolved={}",
                                file.path.display()
                            );
                        }
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!("CRT_FREOPEN_MISSING path={guest_path:?} mode={mode_text:?}");
                        }
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }
            InternalProvider::CrtFopen => {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                let guest_path = read_guest_string_raw(io, filename)?;
                let mode_text = if mode == 0 {
                    "<null>".to_owned()
                } else {
                    read_guest_string_raw(io, mode)?
                };
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "CRT_FOPEN path={guest_path:?} mode={mode_text:?} resolved={}",
                                file.path.display()
                            );
                        }
                        let stream = io.allocate(0x40).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(stream, &[0u8; 0x40])
                            .map_err(DispatchError::GuestIo)?;
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!("CRT_FOPEN_MISSING path={guest_path:?} mode={mode_text:?}");
                        }
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }
            InternalProvider::CrtFclose => {
                let stream = frame.arguments[0];
                match crt.file_handles.remove(&stream) {
                    Some(mut file) => {
                        let result = file.file.flush();
                        Ok(ProviderReturn::U32(if result.is_ok() { 0 } else { u32::MAX }))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::CrtFwrite => {
                let pointer = frame.arguments[0];
                let item_size = frame.arguments[1] as usize;
                let count = frame.arguments[2] as usize;
                let stream = frame.arguments[3];
                let total = item_size
                    .checked_mul(count)
                    .ok_or_else(|| DispatchError::GuestIo("fwrite size overflow".into()))?;
                if total == 0 { return Ok(ProviderReturn::U32(0)); }
                let bytes = io.read_bytes(pointer, total).map_err(DispatchError::GuestIo)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        let mut written = 0;
                        while written < bytes.len() {
                            match handle.file.write(&bytes[written..]) {
                                Ok(n) if n != 0 => written += n,
                                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                _ => { handle.error = true; break; }
                            }
                        }
                        Ok(ProviderReturn::U32((written / item_size) as u32))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(0))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::CrtFread => {
                let pointer = frame.arguments[0];
                let item_size = frame.arguments[1] as usize;
                let count = frame.arguments[2] as usize;
                let stream = frame.arguments[3];
                let total = item_size
                    .checked_mul(count)
                    .ok_or_else(|| DispatchError::GuestIo("fread size overflow".into()))?;
                if total == 0 { return Ok(ProviderReturn::U32(0)); }
                let mut buffer = vec![0u8; total];
                let mut read = 0;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.readable => {
                        while read < total {
                            match handle.file.read(&mut buffer[read..]) {
                                Ok(0) => { handle.eof = true; break; }
                                Ok(n) => read += n,
                                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                Err(_) => { handle.error = true; break; }
                            }
                        }
                    }
                    Some(handle) => { handle.error = true; }
                    None => {}
                }
                io.write_bytes(pointer, &buffer[..read])
                    .map_err(DispatchError::GuestIo)?;
                let items = if item_size == 0 { 0 } else { read / item_size };
                Ok(ProviderReturn::U32(items as u32))
            }
            InternalProvider::CrtFgets => {
                let buffer = frame.arguments[0];
                let count = frame.arguments[1] as usize;
                let stream = frame.arguments[2];
                if count == 0 || buffer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut output = Vec::new();
                let mut hit_eof = false;
                if let Some(handle) = crt.file_handles.get_mut(&stream) {
                    if !handle.readable {
                        handle.error = true;
                        return Ok(ProviderReturn::U32(0));
                    }
                    while output.len() + 1 < count {
                        let mut byte = [0u8; 1];
                        match handle.file.read(&mut byte) {
                            Ok(0) => {
                                hit_eof = true;
                                handle.eof = true;
                                break;
                            }
                            Ok(_) => {
                                output.push(byte[0]);
                                if byte[0] == b'\n' {
                                    break;
                                }
                            }
                            Err(error) => {
                                handle.error = true;
                                return Err(DispatchError::GuestIo(format!(
                                    "fgets failed: {error}"
                                )));
                            }
                        }
                    }
                } else {
                    return Ok(ProviderReturn::U32(0));
                }
                if output.is_empty() && hit_eof {
                    return Ok(ProviderReturn::U32(0));
                }
                output.push(0);
                io.write_bytes(buffer, &output)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(buffer))
            }
            InternalProvider::CrtFputs => {
                let string_pointer = frame.arguments[0];
                let stream = frame.arguments[1];
                let text = read_guest_string_raw(io, string_pointer)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        handle.file.write_all(text.as_bytes()).map_err(|error| {
                            handle.error = true;
                            DispatchError::GuestIo(format!("fputs failed: {error}"))
                        })?;
                        Ok(ProviderReturn::U32(0))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::CrtFflush => {
                let stream = frame.arguments[0];
                if stream == 0 {
                    for handle in crt.file_handles.values_mut() {
                        let _ = handle.file.flush();
                    }
                } else if let Some(handle) = crt.file_handles.get_mut(&stream) {
                    let _ = handle.file.flush();
                }
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::CrtFprintf => {
                let stream = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let format = trace_guest_format(io, frame, registration.implementation, stream, format_pointer, frame.argument_base, 2)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        handle.file.write_all(format.as_bytes()).map_err(|error| {
                            handle.error = true;
                            DispatchError::GuestIo(format!("fprintf failed: {error}"))
                        })?;
                        Ok(ProviderReturn::U32(format.len() as u32))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::CrtPrintf => {
                let format_pointer = frame.arguments[0];
                let format = trace_guest_format(io, frame, registration.implementation, 0, format_pointer, frame.argument_base, 1)?;
                print!("{format}");
                let _ = std::io::stdout().flush();
                Ok(ProviderReturn::U32(format.len() as u32))
            }
            InternalProvider::DdrawEnumerateA => {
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
            InternalProvider::CrtStrncpy => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if count > 16 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("strncpy length too large".into()));
                }
                let mut saw_nul = false;
                for index in 0..count {
                    let byte = if saw_nul {
                        0
                    } else {
                        let value = io
                            .read_bytes(
                                source.checked_add(index as u32).ok_or_else(|| {
                                    DispatchError::GuestIo("strncpy source overflow".into())
                                })?,
                                1,
                            )
                            .map_err(DispatchError::GuestIo)?[0];
                        if value == 0 {
                            saw_nul = true;
                        }
                        value
                    };
                    io.write_bytes(
                        destination.checked_add(index as u32).ok_or_else(|| {
                            DispatchError::GuestIo("strncpy destination overflow".into())
                        })?,
                        &[byte],
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtStrncat => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let max_append = frame.arguments[2] as usize;
                let mut cursor = destination;
                while io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0] != 0 {
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                }
                let mut source_cursor = source;
                let mut appended = 0usize;
                while appended < max_append {
                    let byte = io
                        .read_bytes(source_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    io.write_bytes(cursor, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                    source_cursor = source_cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                    appended += 1;
                }
                io.write_bytes(cursor, &[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtStrnicmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let mut remaining = frame.arguments[2] as usize;
                let mut result = 0i32;
                while remaining > 0 {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_strnicmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_strnicmp overflow".into()))?;
                    remaining -= 1;
                }
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::DdrawCreate => {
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
            #[cfg(feature = "d3d2-prototype")]
            InternalProvider::D3d2Method => {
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
            InternalProvider::DdrawMethod(index) => {
                if std::env::var_os("RECOIL_DDRAW_METHOD_TRACE").is_some() {
                    let name = DDRAW_METHOD_NAMES
                        .get(index as usize)
                        .copied()
                        .unwrap_or("<invalid>");
                    eprintln!(
                        "DDRAW_METHOD_ENTER index={index} name={name} args={:?}",
                        frame.arguments
                    );
                }
                match index {
                    0 => {
                        let this = frame.arguments[0];
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_QUERY_INTERFACE this={this:#010x} iid={riid:02x?} output={output:#010x}"
                            );
                        }
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_ddraw1: [u8; 16] = [
                            0x80, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        let iid_ddraw2: [u8; 16] = [
                            0xe0, 0xf3, 0xa6, 0xb3, 0x43, 0x2b, 0xcf, 0x11, 0xa2, 0xde, 0x00, 0xaa,
                            0x00, 0xb9, 0x33, 0x56,
                        ];
                        #[cfg(feature = "d3d2-prototype")]
                        if cfg!(feature = "d3d2-gpu-test") && std::env::var_os("RECOIL_D3D2").is_some()
                            && riid.as_slice() == crate::d3d2::IID_D3D2.as_slice() {
                            let owner = crt.ddraw.views.get(&this).copied().unwrap_or(this);
                            let mut adapter = match crt.d3d2.take() {
                                Some(adapter) => adapter,
                                None => crate::d3d2::GuestAdapter::new(D3D2_PROVIDER_BASES).map_err(DispatchError::GuestIo)?,
                            };
                            let result = adapter.root_view(io, owner, output);
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!("D3D2_QUERY_INTERFACE owner={owner:#010x} output={output:#010x} result={result:?}");
                            }
                            crt.d3d2 = Some(adapter);
                            return result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo);
                        }
                        if riid.as_slice() == iid_ddraw2.as_slice() {
                            let existing = crt
                                .ddraw
                                .views
                                .iter()
                                .find(|(_, base)| **base == this)
                                .map(|(view, _)| *view);
                            let view = if let Some(view) = existing {
                                let count =
                                    io.read_u32(view + 4).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view + 4, count.saturating_add(1))
                                    .map_err(DispatchError::GuestIo)?;
                                view
                            } else {
                                let entries: Vec<u32> = (0..DDRAW_METHOD_COUNT)
                                    .map(ddraw2_method_provider_address)
                                    .collect();
                                let vtable = ddraw_create_vtable(io, &entries)?;
                                let view = io.allocate(8).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view, vtable).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view + 4, 1).map_err(DispatchError::GuestIo)?;
                                let base_count =
                                    io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                                io.write_u32(this + 4, base_count.saturating_add(1))
                                    .map_err(DispatchError::GuestIo)?;
                                crt.ddraw.views.insert(view, this);
                                view
                            };
                            io.write_u32(output, view).map_err(DispatchError::GuestIo)?;
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=IDirectDraw2 view={view:#010x} result=DD_OK"
                                );
                            }
                            Ok(ProviderReturn::U32(DD_OK))
                        } else if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_ddraw1.as_slice()
                        {
                            let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(this + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                            io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=IUnknown-or-IDirectDraw view={this:#010x} result=DD_OK"
                                );
                            }
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=false result=E_NOINTERFACE"
                                );
                            }
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let this = frame.arguments[0];
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_add(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(next))
                    }
                    2 => {
                        let this = frame.arguments[0];
                        let base = crt.ddraw.views.get(&this).copied();
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_sub(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        if next == 0 {
                            if let Some(base) = base {
                                crt.ddraw.views.remove(&this);
                                let _ = io.free(this);
                                let base_count =
                                    io.read_u32(base + 4).map_err(DispatchError::GuestIo)?;
                                let base_next = base_count.saturating_sub(1);
                                io.write_u32(base + 4, base_next)
                                    .map_err(DispatchError::GuestIo)?;
                                if base_next == 0 {
                                    let _ = io.free(base);
                                    ddraw_release_owned_surfaces(crt, io, base)?;
                                }
                            } else {
                                let _ = io.free(this);
                                ddraw_release_owned_surfaces(crt, io, this)?;
                            }
                        }
                        Ok(ProviderReturn::U32(next))
                    }
                    3 => Ok(ProviderReturn::U32(DD_OK)),
                    4 => {
                        let flags = frame.arguments[1];
                        let clipper_out = frame.arguments[2];
                        let outer = frame.arguments[3];
                        if outer != 0 {
                            return Ok(ProviderReturn::U32(CLASS_E_NOAGGREGATION));
                        }
                        if clipper_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let entries: Vec<u32> = (0..DDRAW_CLIPPER_METHOD_COUNT)
                            .map(ddraw_clipper_method_provider_address)
                            .collect();
                        let vtable = ddraw_create_vtable(io, &entries)?;
                        let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                        io.write_u32(object, vtable)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(object + 4, 1)
                            .map_err(DispatchError::GuestIo)?;
                        crt.ddraw.clippers.insert(
                            object,
                            DdrawClipper {
                                flags,
                                window: 0,
                                initialized: false,
                                clip_rect: None,
                            },
                        );
                        io.write_u32(clipper_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let flags = frame.arguments[1];
                        let entries_pointer = frame.arguments[2];
                        let palette_out = frame.arguments[3];
                        if entries_pointer == 0 || palette_out == 0 {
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
                        let addresses: Vec<u32> = (0..DDRAW_PALETTE_METHOD_COUNT)
                            .map(ddraw_palette_method_provider_address)
                            .collect();
                        let vtable = ddraw_create_vtable(io, &addresses)?;
                        let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                        io.write_u32(object, vtable)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(object + 4, 1)
                            .map_err(DispatchError::GuestIo)?;
                        crt.ddraw
                            .palettes
                            .insert(object, DdrawPalette { entries, flags });
                        crt.ddraw.palette_allocations.insert(object, vtable);
                        io.write_u32(palette_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    6 => {
                        let description = frame.arguments[1];
                        let surface_out = frame.arguments[2];
                        if description == 0 || surface_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let (width, height, pixel_format, caps, caps2, back_buffer_count) =
                            ddraw_surface_descriptor(
                                io,
                                description,
                                crt.ddraw.display_width,
                                crt.ddraw.display_height,
                                crt.ddraw.display_bpp,
                            )?;
                        let owner = crt
                            .ddraw
                            .views
                            .get(&frame.arguments[0])
                            .copied()
                            .unwrap_or(frame.arguments[0]);
                        let flags = io
                            .read_u32(description + 4)
                            .map_err(DispatchError::GuestIo)?;
                        let source_key = if flags & DDSD_CKSRCBLT != 0 {
                            Some(ddraw_read_single_color_key(io, description + 64)?)
                        } else {
                            None
                        };
                        let dest_key=if flags&DDSD_CKDESTBLT!=0 {
                            Some(ddraw_read_single_color_key(io,description+48)?)
                        } else {None};
                        let is_primary = caps & DDSCAPS_PRIMARYSURFACE != 0;
                        if is_primary && crt.ddraw.primary != 0 {
                            return Ok(ProviderReturn::U32(DDERR_PRIMARYSURFACEALREADYEXISTS));
                        }
                        let mut surface_caps = caps;
                        if is_primary && back_buffer_count > 0 {
                            surface_caps |= DDSCAPS_COMPLEX | DDSCAPS_FLIP;
                        }
                        let (object, mut surface) = ddraw_create_surface_object(
                            io,
                            width,
                            height,
                            pixel_format,
                            surface_caps,
                            caps2,
                            is_primary,
                        )?;
                        surface.src_color_key = source_key;
                        surface.dest_color_key = dest_key;
                        if is_primary && back_buffer_count > 0 {
                            let back_caps = DDSCAPS_BACKBUFFER | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
                            for _ in 0..back_buffer_count {
                                let (back_object, back_surface) = ddraw_create_surface_object(
                                    io,
                                    width,
                                    height,
                                    pixel_format,
                                    back_caps,
                                    caps2,
                                    false,
                                )?;
                                crt.ddraw.surface_allocations.insert(back_object,(back_surface.pixels,io.read_u32(back_object).map_err(DispatchError::GuestIo)?));
                                ddraw_register_surface_interface(crt, back_object);
                                crt.ddraw.surfaces.insert(back_object, back_surface);
                                crt.ddraw.surface_owners.insert(back_object, owner);
                                surface.attached.push(back_object);
                            }
                        }
                        crt.ddraw.surface_allocations.insert(object,(surface.pixels,io.read_u32(object).map_err(DispatchError::GuestIo)?));
                        ddraw_register_surface_interface(crt, object);
                        crt.ddraw.surfaces.insert(object, surface);
                        crt.ddraw.surface_owners.insert(object, owner);
                        if is_primary {
                            crt.ddraw.primary = object;
                            // A frame may have attached its menu before DirectDraw
                            // created the primary surface. Redraw those menus now
                            // that their framebuffer target exists.
                            let menu_windows = crt.window_menu.keys().copied().collect::<Vec<_>>();
                            for hwnd in menu_windows {
                                let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                            }
                        }
                        io.write_u32(surface_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    10 => Ok(ProviderReturn::U32(DD_OK)),
                    11 => {
                        let driver_caps = frame.arguments[1];
                        let hel_caps = frame.arguments[2];
                        if driver_caps == 0 && hel_caps == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let mut outputs = [(driver_caps, 0, 0), (hel_caps, DDCAPS_BLT, 0)];
                        for (address, _, size) in &mut outputs {
                            if *address != 0 {
                                *size = io.read_u32(*address).map_err(DispatchError::GuestIo)?;
                                // DX3, DX5, and DX6/DX7 DDCAPS layouts.
                                if !matches!(*size, 0x13c | 0x16c | 0x17c) {
                                    return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                                }
                            }
                        }
                        for (address, caps, size) in outputs {
                            if address != 0 {
                                let mut bytes = [0; DDCAPS_DX7_SIZE];
                                bytes[..4].copy_from_slice(&size.to_le_bytes());
                                bytes[4..8].copy_from_slice(&caps.to_le_bytes());
                                io.write_bytes(address, &bytes[..size as usize])
                                    .map_err(DispatchError::GuestIo)?;
                            }
                        }
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_GETCAPS driver_caps={driver_caps:#010x} hel_caps={hel_caps:#010x} driver_flags=0 hel_flags={DDCAPS_BLT:#x}"
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    13 | 18 => {
                        let this = frame.arguments[0];
                        let result = ddraw_surface_ready_status(crt, this);
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_SURFACE_STATUS method={index} surface={this:#010x} result={result:#010x}"
                            );
                        }
                        Ok(ProviderReturn::U32(result))
                    }
                    12 => {
                        let description = frame.arguments[1];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 108 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let (width, height, bpp) = (
                            crt.ddraw.display_width,
                            crt.ddraw.display_height,
                            crt.ddraw.display_bpp,
                        );
                        let pitch = ddraw_pitch(width, bpp)?;
                        ddraw_write_desc_fields(
                            io,
                            description,
                            size,
                            DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH | DDSD_PIXELFORMAT,
                            height,
                            width,
                            pitch,
                            ddraw_default_pixel_format(bpp),
                            None,
                            0,
                            0,
                        )?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    13 => {
                        let number = frame.arguments[1];
                        if number != 0 {
                            io.write_u32(number, 0).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    15 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 60).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    16 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    17 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 1).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    19 => {
                        crt.ddraw.display_width = 1024;
                        crt.ddraw.display_height = 768;
                        crt.ddraw.display_bpp = 16;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    20 => {
                        crt.ddraw.cooperative_level = frame.arguments[2];
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    21 => {
                        let (width, height, bpp) =
                            (frame.arguments[1], frame.arguments[2], frame.arguments[3]);
                        if width == 0
                            || height == 0
                            || width > 4096
                            || height > 4096
                            || !matches!(bpp, 8 | 16 | 24 | 32)
                        {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        crt.ddraw.display_width = width;
                        crt.ddraw.display_height = height;
                        crt.ddraw.display_bpp = bpp;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    22 => Ok(ProviderReturn::U32(DD_OK)),
                    23 => {
                        let total = frame.arguments[2];
                        let free = frame.arguments[3];
                        let memory = 16 * 1024 * 1024u32;
                        if total != 0 {
                            io.write_u32(total, memory)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        if free != 0 {
                            io.write_u32(free, memory).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => {
                        let name = DDRAW_METHOD_NAMES
                            .get(index as usize)
                            .copied()
                            .unwrap_or("<invalid>");
                        Err(DispatchError::GuestIo(format!(
                            "unimplemented IDirectDraw method #{index} ({name})"
                        )))
                    }
                }
            }
            InternalProvider::CodecCrtGetenv=>{
                // The compatibility guest's environment blocks are empty;
                // do not leak host WINEDEBUG or unrelated environment data.
                let _=read_guest_c_string_bytes(io,frame.arguments[0])?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::CodecCrtIob=>{
                Ok(ProviderReturn::U32(crt.std_handles.get(frame.arguments[0] as usize).copied().unwrap_or(0)))
            }
            InternalProvider::CodecCrtFwrite=>{
                let [pointer,size,count,stream]=<[u32;4]>::try_from(frame.arguments.as_slice()).unwrap();
                if size==0||count==0{return Ok(ProviderReturn::U32(0));}
                let Some(total)=size.checked_mul(count).filter(|size|*size<=1024*1024)else{return Ok(ProviderReturn::U32(0));};
                if stream!=crt.std_handles[1]&&stream!=crt.std_handles[2]{return Ok(ProviderReturn::U32(0));}
                let bytes=io.read_bytes(pointer,total as usize).map_err(DispatchError::GuestIo)?;
                use std::io::Write as _;
                let wrote=if stream==crt.std_handles[2]{std::io::stderr().lock().write_all(&bytes)}else{std::io::stdout().lock().write_all(&bytes)};
                Ok(ProviderReturn::U32(if wrote.is_ok(){count}else{0}))
            }
            InternalProvider::CodecCrtStrcspn=>{
                let source=read_guest_c_string_bytes(io,frame.arguments[0])?;
                let reject=read_guest_c_string_bytes(io,frame.arguments[1])?;
                Ok(ProviderReturn::U32(source.iter().position(|b|reject.contains(b)).unwrap_or(source.len()) as u32))
            }
            InternalProvider::CodecCrtVsnprintf|InternalProvider::CodecCrtCommonVsprintf=>{
                let common=registration.implementation==InternalProvider::CodecCrtCommonVsprintf;
                let (buffer,capacity,format,va)=if common{
                    // Supplied Cinepak uses option 6 (standard snprintf,
                    // legacy wide specifiers), NULL locale, x86 va_list.
                    if frame.arguments[0]!=6||frame.arguments[1]!=0||frame.arguments[5]!=0{return Ok(ProviderReturn::U32(u32::MAX));}
                    (frame.arguments[2],frame.arguments[3],frame.arguments[4],frame.arguments[6])
                }else{(frame.arguments[0],frame.arguments[1],frame.arguments[2],frame.arguments[3])};
                if capacity>1024*1024||format==0||(capacity!=0&&buffer==0){return Ok(ProviderReturn::U32(u32::MAX));}
                let raw=read_guest_c_string_bytes(io,format)?;
                let fmt=String::from_utf8_lossy(&raw);
                // Actual Wine debug format uses pointer-width %Id on x86.
                let mut normalized=String::new();
                let mut chars=fmt.chars().peekable();
                while let Some(ch)=chars.next(){
                    normalized.push(ch);
                    if ch=='%'&&chars.peek()==Some(&'%'){normalized.push(chars.next().unwrap());}
                    else if ch=='%'&&chars.peek()==Some(&'I'){
                        let mut look=chars.clone();look.next();
                        if look.peek()==Some(&'d'){chars.next();}
                    }
                }
                let Ok(output)=format_guest_string(io,va,0,&normalized,None)else{return Ok(ProviderReturn::U32(u32::MAX));};
                let output=output.as_bytes();
                if output.len()>1024*1024{return Ok(ProviderReturn::U32(u32::MAX));}
                let cap=capacity as usize;
                if cap!=0{
                    let copy=output.len().min(if common{cap-1}else{cap});
                    let mut bytes=output[..copy].to_vec();
                    if common||copy<cap{bytes.push(0);}
                    io.write_bytes(buffer,&bytes).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(if !common&&output.len()>=cap{u32::MAX}else{output.len() as u32}))
            }
            InternalProvider::UserWvsprintfA=>{
                let buffer=frame.arguments[0];let format=frame.arguments[1];let va=frame.arguments[2];
                if buffer==0||format==0{return Ok(ProviderReturn::U32(0));}
                let formatted=trace_guest_format(io,frame,registration.implementation,buffer,format,va,0)?;
                if !formatted.is_ascii()||formatted.len()>=1024{return Err(DispatchError::GuestIo("wvsprintfA output exceeds supported ASCII buffer".into()));}
                let len=formatted.len() as u32;let mut bytes=formatted.into_bytes();bytes.push(0);
                io.write_bytes(buffer,&bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(len))
            }
            InternalProvider::CrtSprintf | InternalProvider::UserWsprintfA => {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let formatted = trace_guest_format(io, frame, registration.implementation, buffer, format_pointer, frame.argument_base, 2)?;
                if registration.implementation == InternalProvider::UserWsprintfA
                    && (!formatted.is_ascii() || formatted.len() >= 1024)
                {
                    return Err(DispatchError::GuestIo(
                        "wsprintfA output exceeds supported ASCII buffer".into(),
                    ));
                }
                if buffer != 0 {
                    io.write_bytes(buffer, formatted.as_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    let end = buffer
                        .checked_add(formatted.len() as u32)
                        .ok_or_else(|| DispatchError::GuestIo("sprintf overflow".into()))?;
                    io.write_bytes(end, &[0]).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(formatted.len() as u32))
            }
            InternalProvider::UserCreateWindowExA => {
                let class_selector = frame.arguments[1];
                let class_name = if class_selector < 0x1_0000 {
                    crt.window_classes
                        .iter()
                        .find(|(_, class)| class.atom == class_selector)
                        .map(|(name, _)| name.clone())
                } else {
                    Some(read_guest_ascii(io, class_selector)?)
                };
                let Some(class_name) = class_name else {
                    return Err(DispatchError::GuestIo(format!(
                        "CreateWindowExA unknown class atom {class_selector:#x}"
                    )));
                };
                let Some(class) = crt.window_classes.get(&class_name).cloned() else {
                    return Err(DispatchError::GuestIo(format!(
                        "CreateWindowExA class not registered: {class_name}"
                    )));
                };
                if class.wnd_proc == 0 {
                    return Err(DispatchError::GuestIo(
                        "CreateWindowExA class has null WndProc".into(),
                    ));
                }
                let hwnd = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                let title = read_guest_ascii(io, frame.arguments[2]).unwrap_or_default();
                eprintln!("CREATEWINDOW class={class_name:?} title={title:?} proc={:#x} style={:#x} rect={:?},{:?},{:?},{:?}", class.wnd_proc, frame.arguments[3], frame.arguments[4] as i32, frame.arguments[5] as i32, frame.arguments[6] as i32, frame.arguments[7] as i32);
                crt.window_proc.insert(hwnd, class.wnd_proc);
                crt.window_class.insert(hwnd, class_name.clone());
                crt.window_text.insert(hwnd, title);
                let x = if frame.arguments[4] == 0x8000_0000 {
                    0
                } else {
                    frame.arguments[4] as i32
                };
                let y = if frame.arguments[5] == 0x8000_0000 {
                    0
                } else {
                    frame.arguments[5] as i32
                };
                let width = frame.arguments[6] as i32;
                let height = frame.arguments[7] as i32;
                crt.window_rect
                    .insert(hwnd, (x, y, x.wrapping_add(width), y.wrapping_add(height)));
                let style = frame.arguments[3];
                crt.window_style.insert(hwnd, style);
                crt.window_long.insert((hwnd, -20), frame.arguments[0]);
                crt.window_long.insert((hwnd, -6), frame.arguments[10]);
                let parent = frame.arguments[8];
                if parent != 0 {
                    crt.window_parent.insert(hwnd, parent);
                }
                if style & 0x4000_0000 != 0 {
                    crt.window_id.insert(hwnd, frame.arguments[9]);
                }
                crt.window_enabled.insert(hwnd, true);
                crt.window_minimized.insert(hwnd, false);
                let create_struct = io.allocate(48).map_err(DispatchError::GuestIo)?;
                io.write_bytes(create_struct, &[0u8; 48])
                    .map_err(DispatchError::GuestIo)?;
                let fields = [
                    frame.arguments[11],
                    frame.arguments[10],
                    frame.arguments[9],
                    frame.arguments[8],
                    frame.arguments[7],
                    frame.arguments[6],
                    frame.arguments[5],
                    frame.arguments[4],
                    frame.arguments[3],
                    frame.arguments[2],
                    class_selector,
                    frame.arguments[0],
                ];
                let mut struct_bytes = Vec::with_capacity(48);
                for value in fields {
                    struct_bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(create_struct, &struct_bytes)
                    .map_err(DispatchError::GuestIo)?;
                let cbt_struct = io.allocate(8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(cbt_struct, &[0u8; 8])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(cbt_struct, create_struct)
                    .map_err(DispatchError::GuestIo)?;
                let hook_call = crt
                    .hooks
                    .values()
                    .find(|(id_hook, ..)| *id_hook == 5)
                    .filter(|(_, lpfn, ..)| *lpfn != 0)
                    .map(|(_, lpfn, ..)| GuestCall {
                        target: *lpfn,
                        arguments: vec![3, hwnd, cbt_struct],
                    });
                Ok(ProviderReturn::WindowCreation(WindowCreation {
                    hwnd,
                    create_struct,
                    hook_call,
                }))
            }
            InternalProvider::UserDefWindowProcA => {
                let message = frame.arguments[1];
                let result = if message == 0x81 { 1 } else { 0 };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserGetParent => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    crt.window_parent.get(&hwnd).copied().unwrap_or(0),
                ))
            }
            InternalProvider::UserSetWindowLongA => {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                let value = frame.arguments[2];
                if !crt.window_proc.contains_key(&hwnd) {
                    crt.last_error = 1400;
                    return Ok(ProviderReturn::U32(0));
                }
                let old = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else if index == -12 {
                    crt.window_id.get(&hwnd).copied().unwrap_or(0)
                } else if index == -16 {
                    crt.window_style.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                if index == -4 {
                    crt.window_proc.insert(hwnd, value);
                } else if index == -12 {
                    crt.window_id.insert(hwnd, value);
                } else if index == -16 {
                    crt.window_style.insert(hwnd, value);
                } else {
                    crt.window_long.insert((hwnd, index), value);
                }
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::UserGetWindowLongA => {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                if !crt.window_proc.contains_key(&hwnd) {
                    crt.last_error = 1400;
                    return Ok(ProviderReturn::U32(0));
                }
                let value = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else if index == -12 {
                    crt.window_id.get(&hwnd).copied().unwrap_or(0)
                } else if index == -16 {
                    crt.window_style.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::UserCallNextHookEx => Ok(ProviderReturn::U32(0)),
            InternalProvider::KernelInterlockedIncrement
            | InternalProvider::KernelInterlockedDecrement => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                let new = if registration.implementation
                    == InternalProvider::KernelInterlockedIncrement
                {
                    old.wrapping_add(1)
                } else {
                    old.wrapping_sub(1)
                };
                io.write_u32(pointer, new).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(new))
            }
            InternalProvider::KernelInterlockedExchange => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                io.write_u32(pointer, frame.arguments[1])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::KernelInterlockedCompareExchange => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                if old == frame.arguments[2] {
                    io.write_u32(pointer, frame.arguments[1])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::KernelInterlockedExchangeAdd => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                io.write_u32(pointer, old.wrapping_add(frame.arguments[1]))
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::KernelSleep => Ok(ProviderReturn::Thread(ThreadAction::Sleep(
                frame.arguments[0],
            ))),
            InternalProvider::KernelIsBadPtr => Ok(ProviderReturn::U32(0)),
            InternalProvider::KernelDisableThreadLibraryCalls => Ok(ProviderReturn::U32(1)),
            InternalProvider::CrtStrtok => {
                let mut cursor = if frame.arguments[0] != 0 {
                    frame.arguments[0]
                } else {
                    crt.strtok_cursor
                };
                if cursor == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let delimiter_pointer = frame.arguments[1];
                let mut delimiters = Vec::new();
                let mut delimiter_cursor = delimiter_pointer;
                loop {
                    let byte = io
                        .read_bytes(delimiter_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    delimiters.push(byte);
                    delimiter_cursor = delimiter_cursor.checked_add(1).ok_or_else(|| {
                        DispatchError::GuestIo("strtok delimiter overflow".into())
                    })?;
                }
                while delimiters
                    .contains(&io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0])
                {
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strtok cursor overflow".into()))?;
                }
                if io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0] == 0 {
                    crt.strtok_cursor = 0;
                    return Ok(ProviderReturn::U32(0));
                }
                let token = cursor;
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        crt.strtok_cursor = 0;
                        break;
                    }
                    if delimiters.contains(&byte) {
                        io.write_bytes(cursor, &[0])
                            .map_err(DispatchError::GuestIo)?;
                        crt.strtok_cursor = cursor.checked_add(1).ok_or_else(|| {
                            DispatchError::GuestIo("strtok cursor overflow".into())
                        })?;
                        break;
                    }
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strtok cursor overflow".into()))?;
                }
                Ok(ProviderReturn::U32(token))
            }
            InternalProvider::CrtStrncmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let mut remaining = frame.arguments[2] as usize;
                let mut result = 0i32;
                while remaining > 0 {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncmp overflow".into()))?;
                    remaining -= 1;
                }
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::UserLoadMenuA => {
                let module = frame.arguments[0];
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let key = ResourceKey::from_guest(io, frame.arguments[1])?;
                let Some((data_rva, size)) = find_pe_resource(io, base, &ResourceKey::Id(4), &key)?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                if size < 4 {
                    return Err(DispatchError::GuestIo("menu resource too small".into()));
                }
                let data = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("menu resource overflow".into()))?;
                let end = data
                    .checked_add(size)
                    .ok_or_else(|| DispatchError::GuestIo("menu resource overflow".into()))?;
                let _version = io_u16(io, data)?;
                let header_size = u32::from(io_u16(io, data + 2)?);
                let mut cursor = data
                    .checked_add(4)
                    .and_then(|value| value.checked_add(header_size))
                    .ok_or_else(|| DispatchError::GuestIo("menu header overflow".into()))?;
                let items = parse_menu_level(
                    io,
                    &mut cursor,
                    end,
                    &mut crt.menus,
                    &mut crt.next_menu_handle,
                    0,
                )?;
                let handle = crt.next_menu_handle;
                crt.next_menu_handle = crt.next_menu_handle.saturating_add(4);
                let menu = Menu { items };
                if menu_trace_enabled() {
                    eprintln!(
                        "MENU_LOAD handle={handle:#010x} module={base:#010x} resource={key:?} items={}",
                        menu_snapshot(&menu)
                    );
                }
                crt.menus.insert(handle, menu);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserSetMenu => {
                let hwnd = frame.arguments[0];
                let menu = frame.arguments[1];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                if menu != 0 && !crt.menus.contains_key(&menu) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_menu.insert(hwnd, menu);
                // SetMenu changes the non-client menu immediately on Win32.
                let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                if menu_trace_enabled() {
                    let snapshot = crt.menus.get(&menu).map(menu_snapshot).unwrap_or_default();
                    eprintln!("MENU_SET hwnd={hwnd:#010x} menu={menu:#010x} items={snapshot}");
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserDrawMenuBar => {
                let hwnd = frame.arguments[0];
                let drawn = draw_menu_bar_surface(io, crt, hwnd)?;
                Ok(ProviderReturn::U32(u32::from(drawn)))
            }
            InternalProvider::UserRemoveMenu => {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let flags = frame.arguments[2];
                let (removed_item, remaining) = {
                    let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    let removed_item = if flags & MF_BYPOSITION != 0 {
                        let index = item as usize;
                        (index < menu.items.len()).then(|| menu.items.remove(index))
                    } else if let Some(index) = menu.items.iter().position(|entry| entry.id == item)
                    {
                        Some(menu.items.remove(index))
                    } else {
                        None
                    };
                    (removed_item, menu_snapshot(menu))
                };
                let changed = removed_item.is_some();
                if changed {
                    if let Some(hwnd) = crt
                        .window_menu
                        .iter()
                        .find_map(|(hwnd, attached)| (*attached == menu_handle).then_some(*hwnd))
                    {
                        let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                    }
                }
                if menu_trace_enabled() {
                    eprintln!(
                        "MENU_REMOVE caller={:#010x} menu={menu_handle:#010x} item={item:#010x} flags={flags:#010x} removed={removed_item:?} remaining={}",
                        frame.return_address,
                        remaining
                    );
                }
                Ok(ProviderReturn::U32(u32::from(changed)))
            }
            InternalProvider::UserGetSubMenu => {
                let menu_handle = frame.arguments[0];
                let position = frame.arguments[1] as usize;
                let selected = crt
                    .menus
                    .get(&menu_handle)
                    .and_then(|menu| menu.items.get(position))
                    .cloned();
                let result = selected
                    .as_ref()
                    .and_then(|item| item.submenu)
                    .filter(|submenu| crt.menus.contains_key(submenu))
                    .unwrap_or(0);
                if menu_trace_enabled() {
                    let submenu = crt
                        .menus
                        .get(&result)
                        .map(menu_snapshot)
                        .unwrap_or_default();
                    eprintln!(
                        "MENU_GET_SUBMENU caller={:#010x} menu={menu_handle:#010x} position={position} selected={selected:?} result={result:#010x} submenu_items={submenu}",
                        frame.return_address
                    );
                }
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserCheckMenuItem => {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let check = frame.arguments[2];
                let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let index = if check & MF_BYPOSITION != 0 {
                    let index = item as usize;
                    (index < menu.items.len()).then_some(index)
                } else {
                    menu.items.iter().position(|entry| entry.id == item)
                };
                let Some(index) = index else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let old = menu.items[index].flags & MF_CHECKED;
                if check & MF_CHECKED != 0 {
                    menu.items[index].flags |= MF_CHECKED;
                } else {
                    menu.items[index].flags &= !MF_CHECKED;
                }
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::CrtAtoi => {
                let mut cursor = frame.arguments[0];
                let mut bytes = Vec::new();
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    bytes.push(byte);
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("atoi overflow".into()))?;
                    if bytes.len() > 4096 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&bytes);
                let trimmed = text.trim_start();
                let mut value = 0i64;
                let mut sign = 1i64;
                let mut chars = trimmed.chars().peekable();
                if let Some(&ch) = chars.peek() {
                    if ch == '-' {
                        sign = -1;
                        chars.next();
                    } else if ch == '+' {
                        chars.next();
                    }
                }
                for ch in chars {
                    if !ch.is_ascii_digit() {
                        break;
                    }
                    value = value
                        .saturating_mul(10)
                        .saturating_add(i64::from(ch as u8 - b'0'));
                }
                let result = (value * sign) as i32;
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::CrtVsprintf => {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let vararg_base = frame.arguments[2];
                let formatted = trace_guest_format(io, frame, registration.implementation, buffer, format_pointer, vararg_base, 0)?;
                if buffer != 0 {
                    io.write_bytes(buffer, formatted.as_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    let end = buffer
                        .checked_add(formatted.len() as u32)
                        .ok_or_else(|| DispatchError::GuestIo("vsprintf overflow".into()))?;
                    io.write_bytes(end, &[0]).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(formatted.len() as u32))
            }
            InternalProvider::UserSetWindowTextA => {
                let hwnd = frame.arguments[0];
                let text_pointer = frame.arguments[1];
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let text = if text_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, text_pointer)?
                };
                crt.window_text.insert(hwnd, text);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserCallWindowProcA => {
                let previous = frame.arguments[0];
                let message = frame.arguments[2];
                if (0x7ffe_0000..0x7fff_0000).contains(&previous) {
                    let result = if message == 0x81 { 1 } else { 0 };
                    Ok(ProviderReturn::U32(result))
                } else {
                    Ok(ProviderReturn::GuestCallSequence {
                        calls: vec![GuestCall { target: previous, arguments: frame.arguments[1..5].to_vec() }],
                        final_eax: None,
                    })
                }
            }
            InternalProvider::UserPostMessageA => {
                let hwnd = frame.arguments[0];
                if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.message_time = crt.message_time.wrapping_add(1);
                let time = crt.message_time;
                crt.message_queue.push_back(GuestMessage {
                    hwnd,
                    message: frame.arguments[1],
                    wparam: frame.arguments[2],
                    lparam: frame.arguments[3],
                    time,
                    pt_x: crt.last_message_pos.0,
                    pt_y: crt.last_message_pos.1,
                });
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetClientRect | InternalProvider::UserGetWindowRect => {
                let hwnd = frame.arguments[0];
                let output = frame.arguments[1];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let rect = if hwnd == DESKTOP_WINDOW_HANDLE {
                    match (i32::try_from(crt.ddraw.display_width), i32::try_from(crt.ddraw.display_height)) {
                        (Ok(w), Ok(h)) if w > 0 && h > 0 => Some((0, 0, w, h)),
                        _ => None,
                    }
                } else { crt.window_rect.get(&hwnd).copied() };
                let Some((left, top, right, bottom)) = rect else {
                    return Ok(ProviderReturn::U32(0));
                };
                let (l, t, r, b) = if matches!(identity.symbol, ImportSymbol::Name(ref name) if name == "GetClientRect")
                {
                    (0, 0, right.wrapping_sub(left), bottom.wrapping_sub(top))
                } else {
                    let Some((x, y)) = window_screen_origin(crt, hwnd) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    (x, y, x.wrapping_add(right.wrapping_sub(left)), y.wrapping_add(bottom.wrapping_sub(top)))
                };
                let mut bytes = Vec::with_capacity(16);
                for value in [l, t, r, b] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserBeginDeferWindowPos => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.defer_positions.insert(handle, Vec::new());
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserDeferWindowPos => {
                let handle = frame.arguments[0];
                let hwnd = frame.arguments[1];
                if !crt.defer_positions.contains_key(&handle)
                    || !crt.window_rect.contains_key(&hwnd)
                {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.defer_positions.entry(handle).or_default().push((
                    hwnd,
                    frame.arguments[3] as i32,
                    frame.arguments[4] as i32,
                    frame.arguments[5] as i32,
                    frame.arguments[6] as i32,
                    frame.arguments[7],
                ));
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserEndDeferWindowPos => {
                let handle = frame.arguments[0];
                let Some(entries) = crt.defer_positions.remove(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                for (hwnd, x, y, cx, cy, flags) in entries {
                    let Some(&(left, top, right, bottom)) = crt.window_rect.get(&hwnd) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    let (x, y) = if flags & 2 != 0 { (left, top) } else { (x, y) };
                    let (cx, cy) = if flags & 1 != 0 { (right.wrapping_sub(left), bottom.wrapping_sub(top)) } else { (cx, cy) };
                    crt.window_rect.insert(hwnd, (x, y, x.wrapping_add(cx), y.wrapping_add(cy)));
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetTopWindow => {
                let parent = frame.arguments[0];
                let result = crt
                    .window_proc
                    .keys()
                    .copied()
                    .find(|candidate| {
                        crt.window_parent.get(candidate).copied().unwrap_or(0) == parent
                    })
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::AdvapiRegOpenKeyExA => {
                // No guest registry hive is modeled yet; report key-not-found.
                Ok(ProviderReturn::U32(2))
            }
            InternalProvider::AdvapiRegCloseKey => Ok(ProviderReturn::U32(0)),
            InternalProvider::UserGetWindow => {
                let hwnd = frame.arguments[0];
                let command = frame.arguments[1];
                let parent_of =
                    |candidate: u32| crt.window_parent.get(&candidate).copied().unwrap_or(0);
                if hwnd == DESKTOP_WINDOW_HANDLE && command == 5 {
                    let first = crt
                        .window_proc
                        .keys()
                        .copied()
                        .find(|candidate| parent_of(*candidate) == 0)
                        .unwrap_or(0);
                    return Ok(ProviderReturn::U32(first));
                }
                let windows: Vec<u32> = crt
                    .window_proc
                    .keys()
                    .copied()
                    .filter(|candidate| parent_of(*candidate) == 0)
                    .collect();
                let result = match command {
                    0 => windows.first().copied().unwrap_or(0), // GW_HWNDFIRST
                    1 => windows.last().copied().unwrap_or(0),  // GW_HWNDLAST
                    2 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                        .collect::<Vec<_>>()
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| {
                            crt.window_proc
                                .keys()
                                .copied()
                                .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                                .nth(index + 1)
                        })
                        .unwrap_or(0), // GW_HWNDNEXT
                    3 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                        .collect::<Vec<_>>()
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| {
                            let siblings: Vec<u32> = crt
                                .window_proc
                                .keys()
                                .copied()
                                .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                                .collect();
                            index.checked_sub(1).and_then(|i| siblings.get(i).copied())
                        })
                        .unwrap_or(0), // GW_HWNDPREV
                    4 => 0,                                     // GW_OWNER
                    5 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .find(|candidate| parent_of(*candidate) == hwnd)
                        .unwrap_or(0), // GW_CHILD
                    _ => 0,
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSystemParametersInfoA => {
                let action = frame.arguments[0];
                let output = frame.arguments[2];
                match action {
                    0x10 => {
                        // SPI_GETSCREENSAVEACTIVE: guest-local BOOL.
                        if output == 0 { return Ok(ProviderReturn::U32(0)); }
                        io.write_u32(output,u32::from(crt.screensaver_active)).map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(1))
                    }
                    0x11 | 0x61 => {
                        // 0x11 is SETSCREENSAVEACTIVE; 0x61 is SETSCREENSAVERRUNNING.
                        // Running state is separate from the enabled preference.
                        if action==0x11 { crt.screensaver_active=frame.arguments[1]!=0; }
                        Ok(ProviderReturn::U32(1))
                    }
                    0x30 => {
                        // SPI_GETWORKAREA writes a RECT in guest memory.
                        if output == 0 {
                            return Ok(ProviderReturn::U32(0));
                        }
                        let mut bytes = Vec::with_capacity(16);
                        for value in [0i32, 0i32, 1024i32, 768i32] {
                            bytes.extend_from_slice(&value.to_le_bytes());
                        }
                        io.write_bytes(output, &bytes)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "SystemParametersInfoA action {action:#x} is not implemented"
                    ))),
                }
            }
            InternalProvider::UserMoveWindow=>{
                let hwnd=frame.arguments[0];
                let Some(&old)=crt.window_rect.get(&hwnd) else{return Ok(ProviderReturn::U32(0));};
                let (x,y,w,h)=(frame.arguments[1] as i32,frame.arguments[2] as i32,frame.arguments[3] as i32,frame.arguments[4] as i32);
                let (Some(r),Some(b))=(x.checked_add(w),y.checked_add(h))else{return Ok(ProviderReturn::U32(0));};
                if w<0||h<0{return Ok(ProviderReturn::U32(0));}
                crt.window_rect.insert(hwnd,(x,y,r,b));
                let repaint=frame.arguments[5]!=0;
                if modal_owns_window(crt,hwnd){
                    modal_geometry_changed(crt,hwnd,old,repaint);
                    if repaint{if let Some(result)=modal_update_paint(crt,hwnd){return Ok(result);}}
                }else if repaint{push_guest_message(crt,hwnd,0x000f,0,0);}
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetWindowPos => {
                let hwnd=frame.arguments[0];
                let Some(&(left,top,right,bottom))=crt.window_rect.get(&hwnd) else{return Ok(ProviderReturn::U32(0));};
                let flags=frame.arguments[6];
                let (x,y)=if flags&2!=0{(left,top)}else{(frame.arguments[2] as i32,frame.arguments[3] as i32)};
                let (w,h)=if flags&1!=0{
                    let (Some(w),Some(h))=(right.checked_sub(left),bottom.checked_sub(top))else{return Ok(ProviderReturn::U32(0));};
                    (w,h)
                }else{(frame.arguments[4] as i32,frame.arguments[5] as i32)};
                let (Some(r),Some(b))=(x.checked_add(w),y.checked_add(h))else{return Ok(ProviderReturn::U32(0));};
                if w<0||h<0{return Ok(ProviderReturn::U32(0));}
                crt.window_rect.insert(hwnd,(x,y,r,b));
                if modal_owns_window(crt,hwnd){
                    if flags&0x40!=0{crt.window_visible.insert(hwnd,true);}
                    if flags&0x80!=0{crt.window_visible.insert(hwnd,false);}
                    modal_geometry_changed(crt,hwnd,(left,top,right,bottom),flags&8==0);
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetCursor => {
                let previous = crt.current_cursor;
                crt.current_cursor = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::UserShowWindow => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let command = frame.arguments[1] as i32;
                let was_visible = crt.window_visible.get(&hwnd).copied().unwrap_or(false);
                crt.window_visible.insert(hwnd, command != 0);
                let minimized = matches!(command, 2 | 6 | 7 | 11);
                crt.window_minimized.insert(hwnd, minimized);
                Ok(ProviderReturn::U32(u32::from(was_visible)))
            }
            InternalProvider::UserDialogBoxParamA => {
                // Interpreter/headless mode has no modal presentation source.
                crt.last_error=50;Ok(ProviderReturn::U32(u32::MAX))
            }
            InternalProvider::UserEndDialog => {
                let hwnd=frame.arguments[0];
                let Some(modal)=crt.modal_dialog.as_mut().filter(|m|m.hwnd==hwnd&&m.result.is_none()) else{
                    crt.last_error=1400;return Ok(ProviderReturn::U32(0));
                };
                modal.result=Some(frame.arguments[1]);
                crt.window_visible.insert(hwnd,false);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserCreateDialogParamA => {
                let module=if frame.arguments[0]==0{crt.main_module_base}else{frame.arguments[0]};
                if module==0||frame.arguments[3]==0||!crt.window_proc.contains_key(&frame.arguments[2]){
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                }
                let Ok(resource)=ResourceKey::from_guest(io,frame.arguments[1]) else{
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                };
                let Ok(Some((rva,size)))=find_pe_resource(io,module,&ResourceKey::Id(5),&resource) else{
                    crt.last_error=1814;return Ok(ProviderReturn::U32(0));
                };
                if size>65536{crt.last_error=13;return Ok(ProviderReturn::U32(0));}
                let address=module.checked_add(rva).ok_or_else(||DispatchError::GuestIo("dialog resource overflow".into()))?;
                let bytes=io.read_bytes(address,size as usize).map_err(DispatchError::GuestIo)?;
                let Some(template)=parse_hidden_dialog_template(&bytes) else{
                    crt.last_error=50;return Ok(ProviderReturn::U32(0));
                };
                let Some((hwnd,call))=create_hidden_dialog(crt,io,template,frame.arguments[2],module,frame.arguments[3],frame.arguments[4]) else{
                    crt.last_error=87;return Ok(ProviderReturn::U32(0));
                };
                Ok(ProviderReturn::GuestCallSequence{calls:vec![call],final_eax:Some(hwnd)})
            }
            InternalProvider::UserGetDlgItem => {
                let hwnd = frame.arguments[0];
                let id = frame.arguments[1];
                if hwnd == 0 || id == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let result = crt
                    .window_proc
                    .keys()
                    .copied()
                    .find(|candidate| {
                        crt.window_parent.get(candidate).copied() == Some(hwnd)
                            && crt.window_id.get(candidate).copied() == Some(id)
                    })
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserGetDlgCtrlID => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    crt.window_id.get(&hwnd).copied().unwrap_or(0),
                ))
            }
            InternalProvider::UserGetFocus => Ok(ProviderReturn::U32(crt.focused_window)),
            InternalProvider::UserSetFocus => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let previous = crt.focused_window;
                crt.focused_window = hwnd;
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::UserGetForegroundWindow => {
                let result = if crt.window_proc.contains_key(&crt.foreground_window) {
                    crt.foreground_window
                } else if crt.window_proc.contains_key(&crt.focused_window) {
                    crt.focused_window
                } else {
                    crt.window_proc.keys().next().copied().unwrap_or(0)
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSetForegroundWindow => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.foreground_window = hwnd;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserEnableWindow => {
                let hwnd = frame.arguments[0];
                let enable = frame.arguments[1] != 0;
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let previous = crt.window_enabled.get(&hwnd).copied().unwrap_or(true);
                crt.window_enabled.insert(hwnd, enable);
                Ok(ProviderReturn::U32(u32::from(previous)))
            }
            InternalProvider::UserIsWindowEnabled => {
                let hwnd = frame.arguments[0];
                let enabled = crt.window_enabled.get(&hwnd).copied().unwrap_or(false);
                Ok(ProviderReturn::U32(u32::from(enabled)))
            }
            InternalProvider::UserShowCursor => {
                let show = frame.arguments[0] as i32;
                if show != 0 {
                    crt.cursor_show_count += 1;
                } else {
                    crt.cursor_show_count -= 1;
                }
                Ok(ProviderReturn::U32(crt.cursor_show_count as u32))
            }
            InternalProvider::UserGetLastActivePopup => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    if crt.window_proc.contains_key(&hwnd) {
                        hwnd
                    } else {
                        0
                    },
                ))
            }
            InternalProvider::UserIsIconic => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(
                    crt.window_minimized.get(&hwnd).copied().unwrap_or(false),
                )))
            }
            InternalProvider::UserDestroyWindow => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                // Do not destroy a suspended modal while a synchronous
                // child procedure is executing against its owner state.
                if crt.modal_owners.iter().any(|m|m.hwnd==hwnd||m.parent==hwnd){
                    crt.last_error=5;return Ok(ProviderReturn::U32(0));
                }
                // Remove hidden dialog roots owned by this window, including
                // their controls, before removing the original parent.
                let mut dialogs:Vec<u32>=crt.window_parent.iter().filter_map(|(&child,&parent)|
                    (parent==hwnd&&crt.hidden_dialogs.contains(&child)).then_some(child)).collect();
                if crt.hidden_dialogs.contains(&hwnd){dialogs.push(hwnd);}
                for dialog in dialogs{destroy_dialog_subtree(crt,dialog);}
                if crt.window_proc.contains_key(&hwnd){destroy_window_state(crt,hwnd);}
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetDC => {
                let hwnd = frame.arguments[0];
                if hwnd != 0 && hwnd != DESKTOP_WINDOW_HANDLE && !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd,
                        is_window_dc: true,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserReleaseDC => {
                let hdc = frame.arguments[1];
                // BeginPaint DCs are exclusively retired by EndPaint.
                if crt.paint_contexts.contains_key(&hdc) {return Ok(ProviderReturn::U32(0));}
                // Only GetDC-owned window/screen contexts may be released here.
                // A mismatched HWND, memory DC, bitmap, or stale handle is not ours.
                if !matches!(crt.gdi_objects.get(&hdc),
                    Some(GdiObject::Dc(dc)) if dc.is_window_dc && dc.hwnd == frame.arguments[0])
                    || crt.ddraw.surface_dcs.values().any(|dc| dc.hdc == hdc) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.gdi_objects.remove(&hdc);
                crt.gdi_dc_brushes.remove(&hdc);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetSysColor => {
                let index = frame.arguments[0];
                let color = match index {
                    0 => 0x00c8_c8c8, // COLOR_SCROLLBAR
                    1 => 0x0000_0080, // COLOR_BACKGROUND
                    2 => 0x00a6_caf0, // COLOR_ACTIVECAPTION
                    3 => 0x0080_8080, // COLOR_INACTIVECAPTION
                    4 => 0x00c0_c0c0, // COLOR_MENU
                    5 => 0x00ff_ffff, // COLOR_WINDOW
                    6 | 7 | 8 | 19 | 23 => 0x0000_0000,
                    9 | 20 | 28 => 0x00ff_ffff,
                    10 | 11 | 14 | 15 | 26 | 29 | 31 => 0x00c0_c0c0,
                    12 | 13 | 16 | 17 | 18 | 27 | 30 => 0x0080_8080,
                    21 => 0x0040_4040,
                    22 => 0x00e3_e3e3,
                    24 => 0x00e1_ffff,
                    _ => 0,
                };
                Ok(ProviderReturn::U32(color))
            }
            InternalProvider::UserGetSysColorBrush => {
                let index = frame.arguments[0];
                if index > 31 {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = if let Some(handle) = crt.system_color_brushes.get(&index).copied() {
                    handle
                } else {
                    let color = match index {
                        0 => 0x00c8_c8c8,
                        1 => 0x0000_0080,
                        2 => 0x00a6_caf0,
                        3 => 0x0080_8080,
                        4 | 10 | 11 | 14 | 15 | 26 | 29 | 31 => 0x00c0_c0c0,
                        5 | 9 | 20 | 28 => 0x00ff_ffff,
                        6 | 7 | 8 | 19 | 23 => 0x0000_0000,
                        12 | 13 | 16 | 17 | 18 | 27 | 30 => 0x0080_8080,
                        21 => 0x0040_4040,
                        22 => 0x00e3_e3e3,
                        24 => 0x00e1_ffff,
                        _ => 0,
                    };
                    let handle = gdi_next_handle(crt);
                    crt.gdi_objects.insert(handle, GdiObject::Brush(color));
                    crt.system_color_brushes.insert(index, handle);
                    handle
                };
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserRegisterWindowMessageA => {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                if name.is_empty() {
                    return Ok(ProviderReturn::U32(0));
                }
                if let Some(id) = crt.registered_messages.get(&name).copied() {
                    return Ok(ProviderReturn::U32(id));
                }
                if crt.next_registered_message > 0xffff {
                    return Ok(ProviderReturn::U32(0));
                }
                let id = crt.next_registered_message;
                crt.next_registered_message += 1;
                crt.registered_messages.insert(name, id);
                Ok(ProviderReturn::U32(id))
            }
            InternalProvider::UserRegisterClipboardFormatA => {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                if name.is_empty() {
                    return Ok(ProviderReturn::U32(0));
                }
                if let Some(id) = crt.registered_clipboard_formats.get(&name).copied() {
                    return Ok(ProviderReturn::U32(id));
                }
                if crt.next_clipboard_format > 0xffff {
                    return Ok(ProviderReturn::U32(0));
                }
                let id = crt.next_clipboard_format;
                crt.next_clipboard_format += 1;
                crt.registered_clipboard_formats.insert(name, id);
                Ok(ProviderReturn::U32(id))
            }
            InternalProvider::UserClientToScreen | InternalProvider::UserScreenToClient => {
                let hwnd = frame.arguments[0];
                let point = frame.arguments[1];
                if point == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some((left, top)) = window_screen_origin(crt, hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let x = io.read_u32(point).map_err(DispatchError::GuestIo)? as i32;
                let y = io.read_u32(point + 4).map_err(DispatchError::GuestIo)? as i32;
                let (new_x, new_y) =
                    if registration.implementation == InternalProvider::UserClientToScreen {
                        (x.wrapping_add(left), y.wrapping_add(top))
                    } else {
                        (x.wrapping_sub(left), y.wrapping_sub(top))
                    };
                io.write_u32(point, new_x as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(point + 4, new_y as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserIntersectRect => {
                let destination = frame.arguments[0];
                let first = frame.arguments[1];
                let second = frame.arguments[2];
                if destination == 0 || first == 0 || second == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let a = ddraw_rect_bounds(io, first)?.unwrap_or((0, 0, 0, 0));
                let b = ddraw_rect_bounds(io, second)?.unwrap_or((0, 0, 0, 0));
                let left = a.0.max(b.0);
                let top = a.1.max(b.1);
                let right = a.2.min(b.2);
                let bottom = a.3.min(b.3);
                if right <= left || bottom <= top {
                    let mut bytes = Vec::with_capacity(16);
                    for value in [0i32, 0, 0, 0] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    io.write_bytes(destination, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = Vec::with_capacity(16);
                for value in [left, top, right, bottom] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetDlgItemInt | InternalProvider::UserGetDlgItemInt |
            InternalProvider::UserCheckDlgButton | InternalProvider::UserIsDlgButtonChecked | InternalProvider::UserCheckRadioButton=>{
                let parent=frame.arguments[0];let id=frame.arguments[1];
                let op=&registration.implementation;
                let control=|id|crt.window_proc.keys().copied().find(|h|crt.window_parent.get(h)==Some(&parent)&&crt.window_id.get(h)==Some(&id));
                if *op==InternalProvider::UserCheckRadioButton{
                    let last=frame.arguments[2];let selected=frame.arguments[3];
                    if id>last||selected<id||selected>last||control(selected).is_none(){return Ok(ProviderReturn::U32(0));}
                    let buttons:Vec<_>=crt.window_parent.iter().filter_map(|(&h,&p)|{
                        let cid=*crt.window_id.get(&h)?;
                        (p==parent&&cid>=id&&cid<=last&&crt.window_class.get(&h).is_some_and(|s|s.eq_ignore_ascii_case("button"))).then_some((h,cid))
                    }).collect();
                    if !buttons.iter().any(|(_,cid)|*cid==selected){return Ok(ProviderReturn::U32(0));}
                    for (h,cid) in buttons{crt.window_button_checks.insert(h,u32::from(cid==selected));}
                    return Ok(ProviderReturn::U32(1));
                }
                let h=control(id);
                if *op==InternalProvider::UserGetDlgItemInt{
                    let translated=frame.arguments[2];let signed=frame.arguments[3]!=0;
                    let parsed=h.and_then(|h|crt.window_text.get(&h)).and_then(|s|parse_dialog_integer(s,signed));
                    if translated!=0{io.write_u32(translated,u32::from(parsed.is_some())).map_err(DispatchError::GuestIo)?;}
                    return Ok(ProviderReturn::U32(parsed.unwrap_or(0)));
                }
                let Some(h)=h else{return Ok(ProviderReturn::U32(0));};
                if *op==InternalProvider::UserSetDlgItemInt{
                    let v=frame.arguments[2];
                    crt.window_text.insert(h,if frame.arguments[3]!=0{(v as i32).to_string()}else{v.to_string()});
                    return Ok(ProviderReturn::U32(1));
                }
                if !crt.window_class.get(&h).is_some_and(|s|s.eq_ignore_ascii_case("button")){return Ok(ProviderReturn::U32(0));}
                if *op==InternalProvider::UserIsDlgButtonChecked{return Ok(ProviderReturn::U32(crt.window_button_checks.get(&h).copied().unwrap_or(0)));}
                let state=frame.arguments[2];if state>2{return Ok(ProviderReturn::U32(0));}
                crt.window_button_checks.insert(h,state);Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetDlgItemTextA => {
                let hwnd = frame.arguments[0];
                let id = frame.arguments[1];
                let text_pointer = frame.arguments[2];
                if hwnd == 0 || text_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let _text = read_guest_string_raw(io, text_pointer)?;
                let control = crt.window_proc.keys().copied().find(|candidate| {
                    crt.window_parent.get(candidate).copied() == Some(hwnd)
                        && crt.window_id.get(candidate).copied() == Some(id)
                });
                match control {
                    Some(control) => {
                        let text = read_guest_string_raw(io, text_pointer)?;
                        crt.window_text.insert(control, text);
                        Ok(ProviderReturn::U32(1))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::UserGetDesktopWindow => {
                Ok(ProviderReturn::U32(DESKTOP_WINDOW_HANDLE))
            }
            InternalProvider::UserGetActiveWindow => Ok(ProviderReturn::U32(crt.focused_window)),
            InternalProvider::UserIsWindowVisible => {
                let hwnd = frame.arguments[0];
                let visible = if hwnd == DESKTOP_WINDOW_HANDLE {
                    true
                } else {
                    let own=crt.window_visible.get(&hwnd).copied().unwrap_or(false);
                    let hidden_parent=crt.window_parent.get(&hwnd).is_some_and(|parent|
                        crt.hidden_dialogs.contains(parent)&&!crt.window_visible.get(parent).copied().unwrap_or(false));
                    own&&!hidden_parent
                };
                Ok(ProviderReturn::U32(u32::from(visible)))
            }
            InternalProvider::UserGetWindowThreadProcessId => {
                let process_pointer = frame.arguments[1];
                if process_pointer != 0 {
                    io.write_u32(process_pointer, 1)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserBeginPaint => {
                let hwnd = frame.arguments[0];
                let paint_struct = frame.arguments[1];
                if paint_struct == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let (left, top, right, bottom) =
                    crt.window_rect.get(&hwnd).copied().unwrap_or((0, 0, 0, 0));
                let hdc = gdi_next_handle(crt);
                let modal=modal_owns_window(crt,hwnd);
                let paint=if modal {
                    crt.modal_invalid.get(&hwnd).copied().unwrap_or(ModalInvalid{rect:(0,0,0,0),erase:false})
                } else {ModalInvalid{rect:(0,0,right.saturating_sub(left).max(0),bottom.saturating_sub(top).max(0)),erase:true}};
                let mut bytes=[0u8;64];
                for (i,value) in [hdc,u32::from(paint.erase),paint.rect.0 as u32,paint.rect.1 as u32,paint.rect.2 as u32,paint.rect.3 as u32].into_iter().enumerate(){
                    bytes[i*4..i*4+4].copy_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(paint_struct,&bytes).map_err(DispatchError::GuestIo)?;
                if modal {modal_validate(crt,hwnd);crt.modal_paint_clips.insert(hdc,paint.rect);}
                crt.paint_contexts.insert(hdc,hwnd);
                crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc{
                    bitmap:0,hwnd,is_window_dc:true,font:0,text_color:0,bk_color:0x00ff_ffff,bk_mode:2,
                }));
                Ok(ProviderReturn::U32(hdc))
            }
            InternalProvider::UserEndPaint => {
                let paint_struct = frame.arguments[1];
                let hdc = if paint_struct != 0 {
                    io.read_u32(paint_struct).map_err(DispatchError::GuestIo)?
                } else {
                    0
                };
                let hwnd=frame.arguments[0];
                if hdc==0||crt.paint_contexts.get(&hdc)!=Some(&hwnd)||!matches!(crt.gdi_objects.get(&hdc),Some(GdiObject::Dc(dc)) if dc.is_window_dc&&dc.hwnd==hwnd){
                    return Ok(ProviderReturn::U32(0));
                }
                crt.paint_contexts.remove(&hdc);
                crt.modal_paint_clips.remove(&hdc);
                crt.gdi_dc_brushes.remove(&hdc);
                crt.gdi_objects.remove(&hdc);
                if hwnd != 0 && crt.window_menu.contains_key(&hwnd) {
                    let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserUpdateWindow => {
                let hwnd=frame.arguments[0];
                Ok(modal_update_paint(crt,hwnd).unwrap_or(ProviderReturn::U32(1)))
            },
            InternalProvider::KernelOutputDebugStringA => {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    let _ = read_guest_string_raw(io, pointer)?;
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetLastError => Ok(ProviderReturn::U32(crt.last_error)),
            InternalProvider::KernelSetLastError => {
                crt.last_error = frame.arguments[0];
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetProcAddress => {
                let module = frame.arguments[0];
                let name_pointer = frame.arguments[1];
                if module == 0 || name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let result = if name_pointer < 0x1_0000 {
                    // Win32 encodes an ordinal MAKEINTRESOURCEA value directly
                    // in the low pointer word; it is not a guest string.
                    let key = format!("\0#{}", name_pointer as u16);
                    crt.module_exports
                        .get(&module)
                        .and_then(|exports| exports.get(&key).copied())
                        .unwrap_or(0)
                } else {
                    let name = read_guest_string_raw(io, name_pointer)?;
                    if module == 0x7300_0000 && name == "DirectDrawCreate" {
                        0x7ffe_0248
                    } else if module == 0x7300_1000 && name == "DirectInputCreateA" {
                        0x7ffe_0380
                    } else {
                        crt.module_exports
                            .get(&module)
                            .and_then(|exports| exports.get(&name).copied())
                            .unwrap_or(0)
                    }
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::KernelFormatMessageA => {
                let flags = frame.arguments[0];
                let source = frame.arguments[1];
                let message_id = frame.arguments[2];
                let buffer_out = frame.arguments[4];
                let buffer_size = frame.arguments[5] as usize;
                let arguments = frame.arguments[6];
                if flags & 0x1000 != 0 && source == 0 {
                    let message = match message_id {
                        2 => "The system cannot find the file specified.",
                        5 => "Access is denied.",
                        87 => "The parameter is incorrect.",
                        126 => "The specified module could not be found.",
                        127 => "The specified procedure could not be found.",
                        _ => {
                            crt.last_error = 317;
                            return Ok(ProviderReturn::U32(0));
                        }
                    };
                    let bytes = message.as_bytes();
                    if buffer_out == 0 { return Ok(ProviderReturn::U32(0)); }
                    let mut terminated = bytes.to_vec();
                    terminated.push(0);
                    if flags & 0x100 != 0 {
                        let allocated = io.allocate((terminated.len().max(buffer_size)) as u32).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(allocated, &terminated).map_err(DispatchError::GuestIo)?;
                        io.write_u32(buffer_out, allocated).map_err(DispatchError::GuestIo)?;
                    } else {
                        if buffer_size < terminated.len() {
                            crt.last_error = 122;
                            return Ok(ProviderReturn::U32(0));
                        }
                        io.write_bytes(buffer_out, &terminated).map_err(DispatchError::GuestIo)?;
                    }
                    return Ok(ProviderReturn::U32(bytes.len() as u32));
                }
                if flags & 0x800 == 0 || source == 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "FormatMessageA flags {flags:#x} source {source:#x} unsupported"
                    )));
                }
                let Some((data_rva,size)) =
                    find_pe_resource(io, source, &ResourceKey::Id(11), &ResourceKey::Id(1))?
                else {
                    crt.last_error=317; // ERROR_MR_MID_NOT_FOUND
                    return Ok(ProviderReturn::U32(0));
                };
                let data=source.checked_add(data_rva)
                    .ok_or_else(||DispatchError::GuestIo("message table overflow".into()))?;
                let text=match read_message_table_entry(io,data,size,message_id){
                    Ok(Some(text))=>text,
                    Ok(None)=>{crt.last_error=317;return Ok(ProviderReturn::U32(0));},
                    Err(_)=>{crt.last_error=13;return Ok(ProviderReturn::U32(0));},
                };
                let bytes = format_message_inserts(&text, flags, |index, spec| {
            if arguments == 0 {
                return Err(DispatchError::GuestIo("missing FormatMessage arguments".into()));
            }
            let base = if flags & 0x2000 != 0 { arguments } else { io_u32(io, arguments)? };
            let slot = base.checked_add((index - 1) * 4)
                .ok_or_else(|| DispatchError::GuestIo("FormatMessage argument overflow".into()))?;
            let value = io_u32(io, slot)?;
            if spec.is_empty() || spec == b"s" {
                if value == 0 { Ok(b"(null)".to_vec()) }
                else { read_guest_c_string_bytes(io, value) }
            } else {
                format_message_number(value, spec)
            }
        })?;
                if buffer_out==0 {
                    crt.last_error=87;
                    return Ok(ProviderReturn::U32(0));
                }
                if flags&0x100!=0 {
                    publish_format_message_buffer(io,buffer_out,buffer_size,&bytes)?;
                }else{
                    if buffer_size<=bytes.len(){
                        crt.last_error=122;
                        return Ok(ProviderReturn::U32(0));
                    }
                    let mut terminated=bytes.clone();
                    terminated.push(0);
                    io.write_bytes(buffer_out,&terminated).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(bytes.len() as u32))
            }
            InternalProvider::KernelGetLogicalDriveStringsA => {
                let size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let drives = b"C:\\\0D:\\\0\0";
                if buffer != 0 && size > 0 {
                    let copy = drives.len().min(size);
                    io.write_bytes(buffer, &drives[..copy])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32((drives.len() - 1) as u32))
            }
            InternalProvider::KernelGetDriveTypeA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let path = read_guest_string_raw(io, pointer)?;
                let kind = if path.to_ascii_uppercase().starts_with("D:") {
                    5
                } else {
                    3
                };
                Ok(ProviderReturn::U32(kind))
            }
            InternalProvider::UserMessageBeep => Ok(ProviderReturn::U32(1)),
            InternalProvider::UserMessageBoxA | InternalProvider::UserMessageBoxExA => {
                let text_pointer = frame.arguments[1];
                let caption_pointer = frame.arguments[2];
                let text = if text_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, text_pointer)?
                };
                let caption = if caption_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, caption_pointer)?
                };
                eprintln!("MessageBoxA [{caption}]: {text}");
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::CrtStat => {
                let path_pointer = frame.arguments[0];
                let output = frame.arguments[1];
                if path_pointer == 0 || output == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(relative) = guest_relative_path(&path) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let mut found: Option<std::fs::Metadata> = None;
                if let Some(root) = &crt.asset_root {
                    if let Ok(metadata) =
                        std::fs::metadata(resolve_case_insensitive_path(root, &relative))
                    {
                        found = Some(metadata);
                    }
                }
                if found.is_none() {
                    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                    if let Ok(metadata) =
                        std::fs::metadata(resolve_case_insensitive_path(&temp_root, &relative))
                    {
                        found = Some(metadata);
                    }
                }
                let Some(metadata) = found else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let mut bytes = vec![0u8; 36];
                let size = u32::try_from(metadata.len()).unwrap_or(u32::MAX);
                bytes[20..24].copy_from_slice(&size.to_le_bytes());
                let mode = if metadata.is_dir() { 0x10 } else { 0x8000 };
                bytes[6..8].copy_from_slice(&(mode as u16).to_le_bytes());
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelGetVersionExA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let size = io_u32(io, pointer)?;
                let mut bytes = vec![0u8; 148];
                bytes[0..4].copy_from_slice(&size.to_le_bytes());
                bytes[4..8].copy_from_slice(&5u32.to_le_bytes());
                bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
                bytes[12..16].copy_from_slice(&2195u32.to_le_bytes());
                bytes[16..20].copy_from_slice(&2u32.to_le_bytes());
                let copy_len = (size as usize).clamp(20, 148);
                io.write_bytes(pointer, &bytes[..copy_len])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelFreeLibrary => Ok(ProviderReturn::U32(1)),
            InternalProvider::DinputCreateA => dinput_create_a(frame, crt, io),
            InternalProvider::DinputInterfaceMethod(index) => {
                dinput_interface_method(index as usize, frame, crt, io)
            }
            InternalProvider::DinputDeviceMethod(index) => {
                dinput_device_method(index as usize, frame, crt, io)
            }
            InternalProvider::DdrawClipperMethod(index) => {
                ddraw_clipper_method(index as usize, frame, crt, io)
            }
            InternalProvider::DdrawSurfaceMethod(index) => {
                if std::env::var_os("RECOIL_DDRAW_METHOD_TRACE").is_some() {
                    eprintln!(
                        "DDRAW_SURFACE_METHOD_ENTER index={index} args={:?}",
                        frame.arguments
                    );
                }
                let this = frame.arguments[0];
                let base = ddraw_surface_base_or_self(crt, this);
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
                        let iid_surface1: [u8; 16] = [
                            0x81, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        let iid_surface2: [u8; 16] = [
                            0x85, 0x58, 0x80, 0x57, 0xec, 0x6e, 0xcf, 0x11, 0x94, 0x41, 0xa8, 0x23,
                            0x03, 0xc1, 0x0e, 0x27,
                        ];
                        let iid_surface3: [u8; 16] = [
                            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa,
                            0x00, 0xb8, 0xdf, 0xbb,
                        ];
                        let iid_surface4: [u8; 16] = [
                            0x30, 0x86, 0x2b, 0x0b, 0x35, 0xad, 0xd0, 0x11, 0x8e, 0xa6, 0x00, 0x60,
                            0x97, 0x97, 0xea, 0x5b,
                        ];
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        #[cfg(feature = "d3d2-prototype")]
                        if riid.as_slice() == crate::d3d2::IID_TEXTURE2.as_slice() && crt.d3d2.is_some() {
                            let mut adapter = crt.d3d2.take().unwrap();
                            let result = adapter.texture_view(io, crt, base, output);
                            crt.d3d2 = Some(adapter);
                            return result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo);
                        }
                        let version = if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_surface1.as_slice()
                        {
                            Some(1)
                        } else if riid.as_slice() == iid_surface2.as_slice() {
                            Some(2)
                        } else if riid.as_slice() == iid_surface3.as_slice() {
                            Some(3)
                        } else if riid.as_slice() == iid_surface4.as_slice() {
                            Some(4)
                        } else {
                            None
                        };
                        if let Some(version) = version {
                            let interface = ddraw_surface_interface_handle(crt, io, base, version)?;
                            ddraw_surface_addref_interface(io, interface)?;
                            io.write_u32(output, interface)
                                .map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let count = ddraw_surface_addref_interface(io, this)?;
                        Ok(ProviderReturn::U32(count))
                    }
                    2 => {
                        let count = ddraw_surface_release_interface(crt, io, this)?;
                        Ok(ProviderReturn::U32(count))
                    }
                    3 => {
                        let attachment = frame.arguments[1];
                        let attachment_base = ddraw_surface_base_or_self(crt, attachment);
                        if !crt.ddraw.surfaces.contains_key(&base)
                            || !crt.ddraw.surfaces.contains_key(&attachment_base)
                        {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        if let Some(surface) = crt.ddraw.surfaces.get_mut(&base) {
                            if !surface.attached.contains(&attachment_base) {
                                surface.attached.push(attachment_base);
                            }
                        }
                        ddraw_surface_addref_interface(io, attachment)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let dest_rect_pointer = frame.arguments[1];
                        let src_handle = frame.arguments[2];
                        let src_handle = ddraw_surface_base_or_self(crt, src_handle);
                        let src_rect_pointer = frame.arguments[3];
                        let flags = frame.arguments[4];
                        let fx_pointer = frame.arguments[5];
                        if frame.return_address == 0x004a_6b0d
                            && std::env::var_os("RECOIL_HUD_TRACE").is_some()
                        {
                            let src_rect = ddraw_rect_bounds(io, src_rect_pointer);
                            let dest_rect = ddraw_rect_bounds(io, dest_rect_pointer);
                            let key = crt
                                .ddraw
                                .surfaces
                                .get(&src_handle)
                                .and_then(|src| src.src_color_key);
                            eprintln!("HUD_BLT_REQUEST src={src_handle:#x} dest={base:#x} flags={flags:#x} configured_key={key:x?} src_rect={src_rect:?} dest_rect={dest_rect:?}");
                        }

                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let allowed_flags = DDBLT_WAIT
                            | DDBLT_DONOTWAIT
                            | DDBLT_ASYNC
                            | DDBLT_COLORFILL
                            | DDBLT_DEPTHFILL
                            | DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE;
                        if flags & !allowed_flags != 0 {
                            return Err(DispatchError::GuestIo(format!(
                                "unimplemented DDBLT flags {flags:#010x}"
                            )));
                        }
                        if (flags & DDBLT_KEYSRC != 0 && flags & DDBLT_KEYSRCOVERRIDE !=0)
                            || (flags & DDBLT_KEYDEST !=0 && flags & DDBLT_KEYDESTOVERRIDE !=0) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw_dest = ddraw_rect_bounds(io, dest_rect_pointer)?;
                        let dest_rect = ddraw_clamp_rect(
                            raw_dest.unwrap_or((0, 0, dest.width as i32, dest.height as i32)),
                            &dest,
                        );
                        if dest_rect.2 <= dest_rect.0 || dest_rect.3 <= dest_rect.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if flags & DDBLT_DEPTHFILL != 0 {
                            if fx_pointer == 0 || src_handle != 0 || flags & (DDBLT_COLORFILL | DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE) != 0 || dest.caps & DDSCAPS_ZBUFFER == 0 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let size=io.read_u32(fx_pointer).map_err(DispatchError::GuestIo)?;
                            if size < 84 { return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)); }
                            let depth=io.read_u32(fx_pointer+80).map_err(DispatchError::GuestIo)?;
                            ddraw_fill_rect(io,&dest,dest_rect,depth)?;
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if flags & DDBLT_COLORFILL != 0 {
                            if fx_pointer == 0 || src_handle != 0 || flags & (DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE) != 0 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let fx_size =
                                io.read_u32(fx_pointer).map_err(DispatchError::GuestIo)?;
                            // PE32 DDBLTFX shares the DWORD at +80 between
                            // dwFillColor and dwFillDepth. +48 is the Z-source
                            // union, not a color (and retail leaves it unset).
                            if fx_size < 84 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let Some(fill_pointer)=fx_pointer.checked_add(80) else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            let color = io
                                .read_u32(fill_pointer)
                                .map_err(DispatchError::GuestIo)?;
                            let gen = crt.ddraw.primary_copies;
                            let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                            if trace {
                                eprintln!("COMPOSITION stage=COLORFILL gen={gen} color={color:#x} caller={:#010x}", frame.return_address);
                                composition_trace_surface(io, "COLORFILL_BEFORE", gen, base, &dest, Some(dest_rect));
                            }
                            ddraw_fill_rect(io, &dest, dest_rect, color)?;
                            if trace {
                                composition_trace_surface(io, "COLORFILL_AFTER", gen, base, &dest, Some(dest_rect));
                            }
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if src_handle == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(src) = crt.ddraw.surfaces.get(&src_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&src);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let raw_src = ddraw_rect_bounds(io, src_rect_pointer)?;
                        let src_rect = ddraw_clamp_rect(
                            raw_src.unwrap_or((0, 0, src.width as i32, src.height as i32)),
                            &src,
                        );
                        if src_rect.2 <= src_rect.0 || src_rect.3 <= src_rect.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        let source_key = if flags & DDBLT_KEYSRCOVERRIDE !=0 {
                            let Some(key)=ddraw_effect_key(io,fx_pointer,92,src.bpp)? else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            Some(key)
                        } else if flags & DDBLT_KEYSRC != 0 {
                            let Some(key) = src.src_color_key else {
                                return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));
                            };
                            Some(BltColorKey::single(key))
                        } else {
                            None
                        };
                        let dest_key=if flags&DDBLT_KEYDESTOVERRIDE!=0 {
                            let Some(key)=ddraw_effect_key(io,fx_pointer,84,dest.bpp)? else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            Some(key)
                        } else if flags&DDBLT_KEYDEST!=0 {
                            let Some(key)=dest.dest_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(BltColorKey::single(key))
                        } else {None};
                        if std::env::var_os("RECOIL_HUD_TRACE").is_some()
                            && (frame.return_address == 0x004a_6b0d || src.width <= 256 && src.height <= 64 || source_key.is_some() || (src.width >= 320 && src.height <= 160))
                        {
                            eprintln!("HUD_BLT gen={} return={:#x} src={src_handle:#x} src_size={}x{} src_pixels={:#x} src_pitch={} dest={base:#x} dst_size={}x{} dest_pixels={:#x} dest_pitch={} flags={flags:#x} key={source_key:x?} src_rect={src_rect:?} dest_rect={dest_rect:?}", crt.ddraw.primary_copies, frame.return_address, src.width, src.height, src.pixels, src.pitch, dest.width, dest.height, dest.pixels, dest.pitch);
                        }
                        // Reuse the verified wrapper owner for text-sprite
                        // exclusion and diagnostics, without stack reads at
                        // retail/default scale on the normal hot path.
                        let trace_ui=frame.return_address==0x004a_6b0d && composition_trace_screen(&dest)
                            && std::env::var_os("RECOIL_UI_TRACE").is_some();
                        let (parent,origin)=if frame.return_address==0x004a_6b0d
                            && composition_trace_screen(&dest) && (trace_ui || crt.retail_ui_scale>100)
                        {
                            retail_sprite_origin(io,frame)
                        } else {(None,None)};
                        if frame.return_address==0x004a_6b0d && trace_ui && composition_trace_screen(&dest) {
                            static UI_ORIGIN_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_ORIGIN_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<512 {
                                eprintln!("UI_SPRITE_ORIGIN gen={} parent={parent:x?} origin={origin:x?} src_size={}x{} src={src_rect:?} dst={raw_dest:?}",crt.ddraw.primary_copies,src.width,src.height);
                            }
                        }
                        // Experimental sprite-only scaling: never scale fills, world vertices,
                        // offscreen targets or already-clipped source rectangles.
                        let mut raw_dest = raw_dest;
                        if let Some(rect) = raw_dest {
                            let transformed = retail_fallback_sprite_rect(
                                crt.retail_ui_scale, frame.return_address, origin,
                                base == src_handle, &src, &dest, raw_src, rect,
                            );
                            if let Some(scaled) = transformed {
                                raw_dest = Some(scaled);
                                if trace_ui {
                                    eprintln!("UI_SCALE_BLT scale={} old={rect:?} new={raw_dest:?}",crt.retail_ui_scale);
                                }
                            }
                        }
                        let dest_rect = ddraw_clamp_rect(raw_dest.unwrap_or((0,0,dest.width as i32,dest.height as i32)), &dest);
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                        if trace {
                            eprintln!("COMPOSITION stage=BLT gen={gen} src={src_handle:#010x} dst={base:#010x} flags={flags:#x} key={source_key:x?} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "BLT_SOURCE", gen, src_handle, &src, Some(src_rect));
                            composition_trace_surface(io, "BLT_BEFORE", gen, base, &dest, Some(dest_rect));
                        }
                        ddraw_copy_rect_keys(io, &dest,
                            raw_dest.unwrap_or((0,0,dest.width as i32,dest.height as i32)),
                            &src,raw_src.unwrap_or((0,0,src.width as i32,src.height as i32)),source_key,dest_key)?;
                        if trace {
                            composition_trace_surface(io, "BLT_AFTER", gen, base, &dest, Some(dest_rect));
                        }
                        if base == crt.ddraw.primary && base != src_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    7 => {
                        let x = frame.arguments[1] as i32;
                        let y = frame.arguments[2] as i32;
                        let src_handle = frame.arguments[3];
                        let src_handle = ddraw_surface_base_or_self(crt, src_handle);
                        let src_rect_pointer = frame.arguments[4];
                        let flags = frame.arguments[5];
                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        if flags & !(DDBLTFAST_WAIT | DDBLTFAST_DONOTWAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
                            return Err(DispatchError::GuestIo(format!(
                                "unimplemented BltFast flags {flags:#010x}"
                            )));
                        }
                        if src_handle == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(src) = crt.ddraw.surfaces.get(&src_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&src);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let raw_src = ddraw_rect_bounds(io, src_rect_pointer)?;
                        let src_rect=raw_src.unwrap_or((0,0,src.width as i32,src.height as i32));
                        let width=i64::from(src_rect.2)-i64::from(src_rect.0);
                        let height=i64::from(src_rect.3)-i64::from(src_rect.1);
                        if width<=0 || height<=0 {return Ok(ProviderReturn::U32(DD_OK));}
                        let (Ok(right),Ok(bottom))=(i32::try_from(i64::from(x)+width),i32::try_from(i64::from(y)+height)) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let dest_rect=(x,y,right,bottom);
                        if std::env::var_os("RECOIL_UI_TRACE").is_some()
                            && composition_trace_screen(&dest) && base != src_handle
                        {
                            static UI_FAST_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_FAST_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 1024 {
                                eprintln!("UI_FAST_CANDIDATE gen={} caller={:#x} src_size={}x{} dst_size={}x{} src={src_rect:?} dst={dest_rect:?}",crt.ddraw.primary_copies,frame.return_address,src.width,src.height,dest.width,dest.height);
                            }
                        }
                        let clipped=ddraw_clamp_rect(dest_rect,&dest);
                        let clipped_src=ddraw_clamp_rect(src_rect,&src);
                        if clipped.2<=clipped.0 || clipped.3<=clipped.1 || clipped_src.2<=clipped_src.0 || clipped_src.3<=clipped_src.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        let source_key=if flags&DDBLTFAST_SRCCOLORKEY!=0 {
                            let Some(key)=src.src_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(key)
                        } else {None};
                        let dest_key=if flags&DDBLTFAST_DESTCOLORKEY!=0 {
                            let Some(key)=dest.dest_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(key)
                        } else {None};
                        if std::env::var_os("RECOIL_HUD_TRACE").is_some()
                            && (frame.return_address == 0x004a_6b0d || source_key.is_some() || src.height <= 160)
                        {
                            eprintln!("HUD_BLTFAST caller={:#x} src_size={}x{} dst_size={}x{} src_rect={src_rect:?} dest_rect={dest_rect:?} key={source_key:x?}", frame.return_address, src.width, src.height, dest.width, dest.height);
                        }
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                        if trace {
                            eprintln!("COMPOSITION stage=BLTFAST gen={gen} src={src_handle:#010x} dst={base:#010x} flags={flags:#x} key={source_key:x?} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "BLTFAST_SOURCE", gen, src_handle, &src, Some(clipped_src));
                            composition_trace_surface(io, "BLTFAST_BEFORE", gen, base, &dest, Some(clipped));
                        }
                        ddraw_copy_rect(io, &dest, dest_rect, &src, src_rect, source_key,dest_key)?;
                        if trace {
                            composition_trace_surface(io, "BLTFAST_AFTER", gen, base, &dest, Some(clipped));
                        }
                        if base == crt.ddraw.primary && base != src_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    11 => {
                        let target = frame.arguments[1];
                        let target = ddraw_surface_base_or_self(crt, target);
                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let source_handle = if target != 0 {
                            if target == base {
                                return Ok(ProviderReturn::U32(DD_OK));
                            }
                            if !dest.attached.contains(&target) {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            target
                        } else if let Some(&first) = dest.attached.first() {
                            first
                        } else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let Some(source) = crt.ddraw.surfaces.get(&source_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&source);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let dest_rect = (0, 0, dest.width as i32, dest.height as i32);
                        let src_rect = (0, 0, source.width as i32, source.height as i32);
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_sample(gen, true);
                        if trace {
                            eprintln!("COMPOSITION stage=FLIP gen={gen} src={source_handle:#010x} dst={base:#010x} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "FLIP_SOURCE", gen, source_handle, &source, Some(src_rect));
                            composition_trace_surface(io, "FLIP_BEFORE", gen, base, &dest, Some(dest_rect));
                        }
                        #[cfg(feature = "d3d2-gpu-test")]
                        crate::hw_profile::begin_flip();
                        ddraw_copy_rect(io, &dest, dest_rect, &source, src_rect, None,None)?;
                        if base == crt.ddraw.primary && base != source_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        #[cfg(feature = "d3d2-gpu-test")]
                        crate::hw_profile::finish_flip(base == crt.ddraw.primary);
                        if trace {
                            composition_trace_surface(io, "FLIP_AFTER", gen, base, &dest, Some(dest_rect));
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    12 => {
                        let caps_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if caps_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let required = io.read_u32(caps_pointer).map_err(DispatchError::GuestIo)?;
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let found = surface.attached.iter().copied().find(|handle| {
                            crt.ddraw
                                .surfaces
                                .get(handle)
                                .is_some_and(|candidate| (candidate.caps & required) == required)
                        });
                        match found {
                            Some(handle) => {
                                let version = ddraw_surface_interface_version(crt, this);
                                let interface =
                                    ddraw_surface_interface_handle(crt, io, handle, version)?;
                                ddraw_surface_addref_interface(io, interface)?;
                                io.write_u32(output, interface)
                                    .map_err(DispatchError::GuestIo)?;
                                Ok(ProviderReturn::U32(DD_OK))
                            }
                            None => Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)),
                        }
                    }
                    14 => {
                        let caps_pointer = frame.arguments[1];
                        if caps_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        // Surface versions 1–3 take a one-DWORD DDSCAPS;
                        // version 4 takes a four-DWORD DDSCAPS2. Writing caps2
                        // through the old ABI corrupts the caller's next word.
                        let mut caps=[0u8;16];
                        caps[..4].copy_from_slice(&surface.caps.to_le_bytes());
                        caps[4..8].copy_from_slice(&surface.caps2.to_le_bytes());
                        let size=if ddraw_surface_interface_version(crt,this)>=4 {16}else{4};
                        io.write_bytes(caps_pointer,&caps[..size])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    15 => {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let clipper = crt.ddraw.surface_clippers.get(&base).copied().unwrap_or(0);
                        io.write_u32(output, clipper)
                            .map_err(DispatchError::GuestIo)?;
                        if clipper == 0 {
                            return Ok(ProviderReturn::U32(DDERR_NOCLIPPERATTACHED));
                        }
                        ddraw_clipper_addref(io, clipper)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_SURFACE_GETCLIPPER surface={this:#010x} clipper={clipper:#010x}"
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    16 => {
                        let flags = frame.arguments[1];
                        let key_pointer = frame.arguments[2];
                        if key_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let key = if flags & (DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY) != 0 {
                            surface.src_color_key
                        } else if flags & (DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY) != 0 {
                            surface.dest_color_key
                        } else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let Some(key) = key else {
                            return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));
                        };
                        io.write_u32(key_pointer, key)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(key_pointer + 4, key)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    17 => {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.lost {
                            return Ok(ProviderReturn::U32(DDERR_SURFACELOST));
                        }
                        if surface.locked {
                            return Ok(ProviderReturn::U32(DDERR_SURFACEBUSY));
                        }
                        let hdc = ddraw_surface_get_dc(crt, io, base)?;
                        io.write_u32(output, hdc).map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            let surface = &crt.ddraw.surfaces[&base];
                            eprintln!(
                                "DDRAW_SURFACE_GETDC surface={this:#010x} hdc={hdc:#010x} width={} height={} bpp={} pitch={} refs={}",
                                surface.width,
                                surface.height,
                                surface.bpp,
                                surface.pitch,
                                surface.dc_count
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    19 => {
                        let x_output = frame.arguments[1];
                        let y_output = frame.arguments[2];
                        if x_output == 0 || y_output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let (x, y) = crt
                            .ddraw
                            .overlay_positions
                            .get(&this)
                            .copied()
                            .unwrap_or((0, 0));
                        io.write_u32(x_output, x as u32)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(y_output, y as u32)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    20 => {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.palette == 0 {
                            return Ok(ProviderReturn::U32(DDERR_NOPALETTEATTACHED));
                        }
                        let count = io
                            .read_u32(surface.palette + 4)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(surface.palette + 4, count.saturating_add(1))
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(output, surface.palette)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    21 => {
                        let format_pointer = frame.arguments[1];
                        if format_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let size = io
                            .read_u32(format_pointer)
                            .map_err(DispatchError::GuestIo)?;
                        if size < 32 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let format = ddraw_pixel_format(surface.pixel_format);
                        for (index, value) in format.iter().enumerate() {
                            io.write_u32(format_pointer + 4 + index as u32 * 4, *value)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    22 => {
                        let description = frame.arguments[1];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 108 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        ddraw_write_desc_fields(
                            io,
                            description,
                            size,
                            DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PITCH | DDSD_PIXELFORMAT
                                | if surface.src_color_key.is_some() {DDSD_CKSRCBLT} else {0}
                                | if surface.dest_color_key.is_some() {DDSD_CKDESTBLT} else {0},
                            surface.height,
                            surface.width,
                            surface.pitch,
                            surface.pixel_format,
                            None,
                            surface.caps,
                            surface.caps2,
                        )?;
                        for (offset,key) in [(48,surface.dest_color_key),(64,surface.src_color_key)] {
                            if let Some(key)=key {
                                io.write_u32(description+offset,key).map_err(DispatchError::GuestIo)?;
                                io.write_u32(description+offset+4,key).map_err(DispatchError::GuestIo)?;
                            }
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    24 => match crt.ddraw.surfaces.get(&base) {
                        None => Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT)),
                        Some(surface) if surface.lost => Ok(ProviderReturn::U32(DDERR_SURFACELOST)),
                        Some(_) => Ok(ProviderReturn::U32(DD_OK)),
                    },
                    25 => {
                        let rect_pointer = frame.arguments[1];
                        let description = frame.arguments[2];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.locked {
                            return Ok(ProviderReturn::U32(DDERR_SURFACEBUSY));
                        }
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 40 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)?;
                        let (left, top) = match ddraw_rect_bounds(io, rect_pointer)? {
                            Some((l, t, r, b)) => {
                                if l < 0
                                    || t < 0
                                    || r > surface.width as i32
                                    || b > surface.height as i32
                                    || r <= l
                                    || b <= t
                                {
                                    return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                                }
                                (l as u32, t as u32)
                            }
                            None => (0, 0),
                        };
                        let offset = top
                            .checked_mul(surface.pitch)
                            .and_then(|value| value.checked_add(left.checked_mul(bytes_per_pixel)?))
                            .ok_or_else(|| {
                                DispatchError::GuestIo("Lock surface offset overflow".into())
                            })?;
                        let pixels = surface.pixels.checked_add(offset).ok_or_else(|| {
                            DispatchError::GuestIo("Lock surface address overflow".into())
                        })?;
                        let flags = io
                            .read_u32(description + 4)
                            .map_err(DispatchError::GuestIo)?
                            | DDSD_PITCH
                            | DDSD_LPSURFACE
                            | DDSD_HEIGHT
                            | DDSD_WIDTH;
                        io.write_u32(description + 4, flags)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 8, surface.height)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 12, surface.width)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 16, surface.pitch)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 36, pixels)
                            .map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_UI_TRACE").is_some() && composition_trace_screen(&surface) {
                            static UI_LOCK_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_LOCK_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 512 {
                                let gen = crt.ddraw.primary_copies;
                                let parent = if frame.return_address == 0x4a8085 {
                                    frame.argument_base.checked_add(0x20).and_then(|a| io.read_u32(a).ok())
                                } else { None };
                                eprintln!("UI_SURFACE_LOCK gen={gen} caller={:#x} parent={parent:x?} surface={base:#x} size={}x{} pitch={} pixels={:#x}",frame.return_address,surface.width,surface.height,surface.pitch,surface.pixels);
                                composition_trace_surface(io,"UI_LOCK",gen,base,&surface,None);
                            }
                        }
                        surface.locked = true;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    26 => {
                        let hdc = frame.arguments[1];
                        let result = ddraw_surface_release_dc(crt, io, base, hdc)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            let refs = crt
                                .ddraw
                                .surfaces
                                .get(&this)
                                .map(|surface| surface.dc_count)
                                .unwrap_or(0);
                            eprintln!(
                                "DDRAW_SURFACE_RELEASEDC surface={this:#010x} hdc={hdc:#010x} result={result:#010x} refs={refs}"
                            );
                        }
                        Ok(ProviderReturn::U32(result))
                    }
                    27 => {
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        surface.lost = false;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    28 => {
                        let clipper = frame.arguments[1];
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let old_clipper = crt.ddraw.surface_clippers.get(&base).copied();
                        if clipper != 0 && !crt.ddraw.clippers.contains_key(&clipper) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if old_clipper == Some(clipper) && clipper != 0 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if clipper == 0 {
                            crt.ddraw.surface_clippers.remove(&base);
                        } else {
                            ddraw_clipper_addref(io, clipper)?;
                            crt.ddraw.surface_clippers.insert(base, clipper);
                        }
                        if let Some(old_clipper) = old_clipper {
                            ddraw_clipper_release(crt, io, old_clipper)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    29 => {
                        let flags = frame.arguments[1];
                        let key_pointer = frame.arguments[2];
                        let key = if key_pointer == 0 { None } else {
                            Some(ddraw_read_single_color_key(io, key_pointer)?)
                        };
                        let key_flags =
                            DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY | DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY;
                        if flags & key_flags == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if flags & (DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY) != 0 {
                            surface.src_color_key = key;
                        }
                        if flags & (DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY) != 0 {
                            surface.dest_color_key = key;
                        }
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    30 => {
                        let x = frame.arguments[1] as i32;
                        let y = frame.arguments[2] as i32;
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        crt.ddraw.overlay_positions.insert(base, (x, y));
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    31 => {
                        let palette = frame.arguments[1];
                        if palette != 0 && !crt.ddraw.palettes.contains_key(&palette) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let old = surface.palette;
                        if old == palette {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if palette != 0 {
                            let count = io.read_u32(palette + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(palette + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                        }
                        surface.palette = palette;
                        crt.ddraw.surfaces.insert(base, surface);
                        if old != 0 {
                            ddraw_palette_release(crt, io, old)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    32 => {
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if std::env::var_os("RECOIL_UI_TRACE").is_some() && composition_trace_screen(&surface) {
                            static UI_LOCK_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_LOCK_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 512 {
                                let gen = crt.ddraw.primary_copies;
                                let parent = if frame.return_address == 0x4a80ce {
                                    frame.argument_base.checked_add(0xc).and_then(|a| io.read_u32(a).ok())
                                } else { None };
                                eprintln!("UI_SURFACE_UNLOCK gen={gen} caller={:#x} parent={parent:x?} surface={base:#x} size={}x{} pitch={} pixels={:#x}",frame.return_address,surface.width,surface.height,surface.pitch,surface.pixels);
                                composition_trace_surface(io,"UI_UNLOCK",gen,base,&surface,None);
                            }
                        }
                        surface.locked = false;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    33 | 34 | 35 => {
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        // Overlay composition is not used by the software GameZ
                        // path. Preserve a successful no-op for these legacy calls.
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    37 | 38 => {
                        if frame.arguments[1] != 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.lost {
                            return Ok(ProviderReturn::U32(DDERR_SURFACELOST));
                        }
                        if surface.caps & DDSCAPS_SYSTEMMEMORY == 0 || surface.is_primary {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        // The software backing remains resident in guest RAM.
                        // Track nested locks which affect PageUnlock results.
                        let locks = &mut crt.ddraw.surface_page_locks;
                        if index == 37 {
                            let count = locks.entry(base).or_default();
                            let Some(next) = count.checked_add(1) else {
                                return Ok(ProviderReturn::U32(DDERR_CANTPAGELOCK));
                            };
                            *count = next;
                        } else {
                            let Some(count) = locks.get_mut(&base) else {
                                return Ok(ProviderReturn::U32(DDERR_NOTPAGELOCKED));
                            };
                            *count -= 1;
                            if *count == 0 {
                                locks.remove(&base);
                            }
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "unimplemented IDirectDrawSurface method #{index}"
                    ))),
                }
            }
            InternalProvider::DdrawPaletteMethod(index) => {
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
            InternalProvider::CrtAccess => {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(relative) = guest_relative_path(&path) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let exists = crt
                    .asset_root
                    .as_ref()
                    .is_some_and(|root| resolve_case_insensitive_path(root, &relative).exists());
                if exists {
                    Ok(ProviderReturn::U32(0))
                } else {
                    Ok(ProviderReturn::U32(u32::MAX))
                }
            }
            InternalProvider::KernelQueryPerformanceFrequency
            | InternalProvider::KernelQueryPerformanceCounter => {
                let output = frame.arguments[0];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                #[cfg(feature = "interactive")]
                if crt.live.is_some()
                    && registration.implementation
                        == InternalProvider::KernelQueryPerformanceCounter
                {
                    let ticks = (crt.time_origin.elapsed().as_nanos() / 100) as u64;
                    io.write_bytes(output, &ticks.to_le_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(1));
                }
                let value = if registration.implementation
                    == InternalProvider::KernelQueryPerformanceFrequency
                {
                    10_000_000u64
                } else {
                    crt.perf_counter = crt.perf_counter.wrapping_add(1000);
                    crt.perf_counter
                };
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&(value as u32).to_le_bytes());
                bytes.extend_from_slice(&((value >> 32) as u32).to_le_bytes());
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelGetThreadPriority => Ok(ProviderReturn::U32(0)),
            InternalProvider::KernelSetThreadPriority => Ok(ProviderReturn::U32(1)),
            InternalProvider::KernelGlobalMemoryStatus => {
                let output = frame.arguments[0];
                if output == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let values = [
                    32u32,
                    25,
                    128 * 1024 * 1024,
                    96 * 1024 * 1024,
                    256 * 1024 * 1024,
                    160 * 1024 * 1024,
                    0x7fff_0000,
                    0x6000_0000,
                ];
                let mut bytes = Vec::with_capacity(32);
                for value in values {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::DsoundCreate => {
                #[cfg(feature="interactive")]
                let enabled=crt.live.is_some() && std::env::var_os("RECOIL_AUDIO").is_some();
                #[cfg(not(feature="interactive"))]
                let enabled=false;
                audio::result(crt.audio.create(io,&frame.arguments,enabled))
            }
            InternalProvider::DsoundMethod(index) => audio::result(crt.audio.device(io,index,&frame.arguments)),
            InternalProvider::DsoundBufferMethod(index) => audio::result(crt.audio.buffer(io,index,&frame.arguments)),
            InternalProvider::WinmmTimeGetTime | InternalProvider::KernelGetTickCount => Ok(
                ProviderReturn::U32(crt.time_origin.elapsed().as_millis() as u32),
            ),
            InternalProvider::WinmmAuxGetDevCapsA | InternalProvider::WinmmAuxGetVolume |
            InternalProvider::WinmmAuxSetVolume | InternalProvider::WinmmAuxGetNumDevs => {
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
            InternalProvider::WinmmMciSendCommandA => {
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
            InternalProvider::WinmmMciGetErrorStringA => {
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
            InternalProvider::AvifilAviFileInit | InternalProvider::AvifilAviFileExit => {
                Ok(ProviderReturn::Void)
            }
            InternalProvider::AvifilAviStreamOpenFromFileA => {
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
            InternalProvider::AvifilAviStreamRelease => {
                let references = crt.avi.release_stream(frame.arguments[0]);
                Ok(ProviderReturn::U32(references))
            }
            InternalProvider::AvifilAviStreamInfoA => {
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
            InternalProvider::AvifilAviStreamLength => {
                let length = crt
                    .avi
                    .stream(frame.arguments[0])
                    .and_then(crate::avi::AviStreamHandle::length_samples)
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(length as u32))
            }
            InternalProvider::AvifilAviStreamReadFormat => {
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
            InternalProvider::AvifilAviStreamRead => {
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
            InternalProvider::MsvfwICClose => {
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
            InternalProvider::MsvfwICSendMessage => {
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
            InternalProvider::MsvfwICDecompress => {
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
            InternalProvider::MsvfwICLocate => {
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
            InternalProvider::CrtSplitpath => {
                let path_pointer = frame.arguments[0];
                let drive_out = frame.arguments[1];
                let dir_out = frame.arguments[2];
                let name_out = frame.arguments[3];
                let ext_out = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let bytes = path.as_bytes();
                let mut cursor = 0usize;
                let mut drive = &b""[..];
                if bytes.len() >= 2 && bytes[1] == b':' {
                    drive = &bytes[..2];
                    cursor = 2;
                }
                let rest = &bytes[cursor..];
                let last_slash = rest
                    .iter()
                    .rposition(|byte| *byte == b'\\' || *byte == b'/');
                let (dir, file_part) = match last_slash {
                    Some(index) => (&rest[..index + 1], &rest[index + 1..]),
                    None => (&b""[..], rest),
                };
                let last_dot = file_part.iter().rposition(|byte| *byte == b'.');
                let (name, ext) = match last_dot {
                    Some(index) if index != 0 => (&file_part[..index], &file_part[index..]),
                    _ => (file_part, &b""[..]),
                };
                for (pointer, part) in [
                    (drive_out, drive),
                    (dir_out, dir),
                    (name_out, name),
                    (ext_out, ext),
                ] {
                    if pointer != 0 {
                        let mut out = part.to_vec();
                        out.push(0);
                        io.write_bytes(pointer, &out)
                            .map_err(DispatchError::GuestIo)?;
                    }
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelCreateDirectoryA => {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    crt.last_error = 123;
                    return Ok(ProviderReturn::U32(0));
                }
                if frame.arguments[1] != 0 {
                    return Err(DispatchError::GuestIo(
                        "CreateDirectoryA security attributes are unsupported".into(),
                    ));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(host_path) = (!path.is_empty()).then(|| map_guest_path(&path)).flatten()
                else {
                    crt.last_error = 123;
                    return Ok(ProviderReturn::U32(0));
                };
                let result = if guest_file_attributes(&path, crt.asset_root.as_deref()) != u32::MAX
                {
                    Err(183)
                } else {
                    create_guest_directory(&host_path)
                };
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!("KERNEL_CREATE_DIRECTORY path={path:?} result={result:?}");
                }
                if let Err(code) = result {
                    crt.last_error = code;
                    return Ok(ProviderReturn::U32(0));
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelCreateFileA => {
                let path_pointer = frame.arguments[0];
                let desired = frame.arguments[1];
                let disposition = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                // The retail CRT uses CREATE_NEW with DELETE access for tmpfile().
                // Keep temporary files in the writable overlay and never unlink retail assets.
                let delete_on_close = frame.arguments[5] & 0x0400_0000 != 0;
                let root = std::env::var("RECOIL_RUNTIME_FS")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                if delete_on_close && (disposition != 1 || desired & 0x0001_0000 == 0) {
                    crt.last_error = 5;
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                match open_create_file_in_root(&path, desired, disposition, crt.asset_root.as_deref(), &root)? {
                    Some(file) => {
                        // POSIX unlink keeps the open descriptor usable and also cleans up on abort.
                        if delete_on_close {
                            if std::fs::remove_file(&file.path).is_err() {
                                crt.last_error = 5;
                                return Ok(ProviderReturn::U32(u32::MAX));
                            }
                        }
                        crt.last_error = 0;
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "KERNEL_CREATE_FILE path={path:?} desired={desired:#010x} disposition={disposition} resolved={}",
                                file.path.display()
                            );
                        }
                        let handle = crt.next_object_handle;
                        crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                        crt.file_handles.insert(handle, file);
                        Ok(ProviderReturn::U32(handle))
                    }
                    None => {
                        let collision = disposition == 1 && guest_relative_path(&path).is_some_and(|relative| {
                            resolve_case_insensitive_path(&root, &relative).exists()
                                || crt.asset_root.as_deref().is_some_and(|asset| resolve_case_insensitive_path(asset, &relative).exists())
                        });
                        crt.last_error = if collision { 80 } else { 2 };
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "KERNEL_CREATE_FILE_MISSING path={path:?} desired={desired:#010x} disposition={disposition}"
                            );
                        }
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                }
            }
            InternalProvider::KernelReadFile => {
                let handle = frame.arguments[0];
                let buffer = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let bytes_read_out = frame.arguments[3];
                if count > 64 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("ReadFile size too large".into()));
                }
                if bytes_read_out != 0 { io.write_u32(bytes_read_out, 0).map_err(DispatchError::GuestIo)?; }
                let mut data = vec![0u8; count];
                let read = match crt.file_handles.get_mut(&handle) {
                    Some(file) if file.readable => match file.file.read(&mut data) {
                        Ok(read) => { if count != 0 && read == 0 { file.eof = true; } read }
                        Err(_) => {
                            file.error = true;
                            crt.last_error = 30; // ERROR_READ_FAULT
                            return Ok(ProviderReturn::U32(0));
                        }
                    },
                    Some(file) => {
                        file.error = true;
                        crt.last_error = 5;
                        return Ok(ProviderReturn::U32(0));
                    }
                    None => { crt.last_error = 6; return Ok(ProviderReturn::U32(0)); }
                };
                io.write_bytes(buffer, &data[..read])
                    .map_err(DispatchError::GuestIo)?;
                if bytes_read_out != 0 {
                    io.write_u32(bytes_read_out, read as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelWriteFile => {
                let handle = frame.arguments[0];
                let buffer = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let bytes_written_out = frame.arguments[3];
                if count > 64 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("WriteFile size too large".into()));
                }
                if bytes_written_out != 0 { io.write_u32(bytes_written_out, 0).map_err(DispatchError::GuestIo)?; }
                let data = if count == 0 { Vec::new() } else { io.read_bytes(buffer, count).map_err(DispatchError::GuestIo)? };
                let written = match crt.file_handles.get_mut(&handle) {
                    Some(file) if file.writable => match file.file.write(&data) {
                        Ok(written) => written,
                        Err(error) => {
                            file.error = true;
                            crt.last_error = if error.raw_os_error() == Some(28) { 112 } else { 29 }; // disk full or write fault
                            return Ok(ProviderReturn::U32(0));
                        }
                    },
                    Some(file) => {
                        file.error = true;
                        crt.last_error = 5; // ERROR_ACCESS_DENIED
                        return Ok(ProviderReturn::U32(0));
                    }
                    None if crt.std_handles.contains(&handle) => data.len(),
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        return Ok(ProviderReturn::U32(0));
                    }
                };
                if bytes_written_out != 0 {
                    io.write_u32(bytes_written_out, written as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelCloseHandle => {
                let handle = frame.arguments[0];
                if crt.thread_handles.remove(&handle).is_some() {
                    return Ok(ProviderReturn::U32(1));
                }
                if let Some(mut file) = crt.file_handles.remove(&handle) {
                    let _ = file.file.flush();
                    Ok(ProviderReturn::U32(1))
                } else {
                    Ok(ProviderReturn::U32(1))
                }
            }
            InternalProvider::KernelSetFilePointer => {
                let handle = frame.arguments[0];
                let low = frame.arguments[1] as i32 as i64;
                let high_pointer = frame.arguments[2];
                let method = frame.arguments[3];
                let distance = if high_pointer != 0 {
                    let high = io_u32(io, high_pointer)? as i32 as i64;
                    (high << 32) | (low as u32 as i64)
                } else {
                    low
                };
                let Some(file) = crt.file_handles.get_mut(&handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let from = match method {
                    0 => SeekFrom::Start(distance.max(0) as u64),
                    1 => SeekFrom::Current(distance),
                    2 => SeekFrom::End(distance),
                    _ => return Ok(ProviderReturn::U32(u32::MAX)),
                };
                match file.file.seek(from) {
                    Ok(position) => {
                        if high_pointer != 0 {
                            io.write_u32(high_pointer, (position >> 32) as u32)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(position as u32))
                    }
                    Err(_) => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::KernelGetFileSize => {
                let handle = frame.arguments[0];
                let high_pointer = frame.arguments[1];
                let Some(file) = crt.file_handles.get(&handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let length = file
                    .file
                    .metadata()
                    .map(|metadata| metadata.len())
                    .unwrap_or(0);
                if high_pointer != 0 {
                    io.write_u32(high_pointer, (length >> 32) as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(length as u32))
            }
            InternalProvider::KernelFindFirstFileA => {
                let path_pointer = frame.arguments[0];
                let data_pointer = frame.arguments[1];
                if path_pointer == 0 || data_pointer == 0 {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let entries = find_first_entries(&path, crt.asset_root.as_deref());
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!(
                        "KERNEL_FIND_FIRST_FILE path={path:?} matches={}",
                        entries.len()
                    );
                }
                if entries.is_empty() {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                write_find_data(io, data_pointer, &entries[0])?;
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.find_handles
                    .insert(handle, FindSearch { entries, index: 1 });
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::KernelFindNextFileA => {
                let handle = frame.arguments[0];
                let data_pointer = frame.arguments[1];
                if data_pointer == 0 {
                    crt.last_error = 2;
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(search) = crt.find_handles.get_mut(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                if search.index >= search.entries.len() {
                    crt.last_error = 18; // ERROR_NO_MORE_FILES
                    return Ok(ProviderReturn::U32(0));
                }
                let entry = search.entries[search.index].clone();
                search.index += 1;
                write_find_data(io, data_pointer, &entry)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelFindClose => {
                let handle = frame.arguments[0];
                if crt.find_handles.remove(&handle).is_some() {
                    Ok(ProviderReturn::U32(1))
                } else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    Ok(ProviderReturn::U32(0))
                }
            }
            InternalProvider::KernelGetFileAttributesA => {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    crt.last_error = 123; // ERROR_INVALID_NAME
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let attributes = guest_file_attributes(&path, crt.asset_root.as_deref());
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!("KERNEL_GET_FILE_ATTRIBUTES path={path:?} result={attributes:#010x}");
                }
                if attributes == u32::MAX {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                }
                Ok(ProviderReturn::U32(attributes))
            }
            InternalProvider::CrtStricmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        let result = i32::from(a) - i32::from(b);
                        return Ok(ProviderReturn::U32(result as u32));
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_stricmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_stricmp overflow".into()))?;
                }
            }
            InternalProvider::AdvapiGetUserNameA => {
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
            InternalProvider::UserPeekMessageA | InternalProvider::UserGetMessageA => {
                let message_pointer = frame.arguments[0];
                let hwnd_filter = frame.arguments[1];
                let minimum = frame.arguments[2];
                let maximum = frame.arguments[3];
                let is_peek = registration.implementation == InternalProvider::UserPeekMessageA;
                let removing = if is_peek {
                    frame.arguments[4] & 1 != 0
                } else {
                    true
                };
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                seed_synthetic_messages(crt);
                if crt.message_queue.is_empty()
                    && crt.synthetic_messages_sent
                    && !crt.synthetic_input_sent
                {
                    if let Ok(kind) = std::env::var("RECOIL_INJECT_INPUT") {
                        crt.synthetic_input_sent = true;
                        let hwnd = crt.focused_window;
                        let key = |crt: &mut CrtState, message: u32, wparam: u32, lparam: u32| {
                            crt.message_time = crt.message_time.wrapping_add(1);
                            crt.message_queue.push_back(GuestMessage {
                                hwnd,
                                message,
                                wparam,
                                lparam,
                                time: crt.message_time,
                                pt_x: 0,
                                pt_y: 0,
                            });
                        };
                        match kind.as_str() {
                            "space" => {
                                key(crt, 0x0100, 0x20, 0x0039_0001);
                                key(crt, 0x0101, 0x20, 0xc039_0001);
                            }
                            "enter" => {
                                key(crt, 0x0100, 0x0d, 0x001c_0001);
                                key(crt, 0x0101, 0x0d, 0xc01c_0001);
                            }
                            "esc" => {
                                key(crt, 0x0100, 0x1b, 0x0001_0001);
                                key(crt, 0x0101, 0x1b, 0xc001_0001);
                            }
                            "mouse" => {
                                key(crt, 0x0200, 0, (240 << 16) | 320);
                                key(crt, 0x0201, 1, (240 << 16) | 320);
                                key(crt, 0x0202, 0, (240 << 16) | 320);
                            }
                            _ => {}
                        }
                    }
                }
                if crt.message_queue.is_empty() && crt.synthetic_messages_sent {
                    enqueue_next_injected_command(crt, io)?;
                }
                #[cfg(feature = "interactive")]
                let use_headless_timers = crt.live.is_none();
                #[cfg(not(feature = "interactive"))]
                let use_headless_timers = true;
                if use_headless_timers && crt.message_queue.is_empty() && !crt.timers.is_empty() {
                    let id = *crt.timers.keys().next().unwrap();
                    let hwnd = crt.window_proc.keys().next().copied().unwrap_or(0);
                    crt.timer_message_count = crt.timer_message_count.wrapping_add(1);
                    push_guest_message(crt, hwnd, 0x0113, id, 0);
                }
                let all = minimum == 0 && maximum == 0;
                let index = crt.message_queue.iter().position(|message| {
                    (hwnd_filter == 0 || message.hwnd == hwnd_filter)
                        && (all || (message.message >= minimum && message.message <= maximum))
                });
                let Some(index) = index else {
                    if !is_peek {
                        #[cfg(feature = "interactive")]
                        if crt.live.is_some() {
                            return Err(DispatchError::GuestIo(
                                "GetMessageA blocked on an empty message queue".into(),
                            ));
                        }
                        let reason = if crt.message_queue.is_empty() {
                            "GetMessageA blocked on an empty message queue"
                        } else {
                            "GetMessageA found no message matching the requested filter"
                        };
                        return Err(DispatchError::GuestIo(reason.into()));
                    }
                    return Ok(ProviderReturn::U32(0));
                };
                let message = if removing {
                    crt.message_queue.remove(index).unwrap()
                } else {
                    crt.message_queue[index].clone()
                };
                guest_message_pointer_write(io, message_pointer, &message)?;
                crt.last_message_pos = (message.pt_x, message.pt_y);
                crt.last_message_time = message.time;
                // Win32 GetMessage returns zero for WM_QUIT, nonzero for all
                // ordinary messages. The quit record is still removed and
                // copied to the caller's MSG structure.
                Ok(ProviderReturn::U32(u32::from(
                    is_peek || message.message != 0x0012,
                )))
            }
            InternalProvider::UserTranslateMessage => {
                let message_pointer = frame.arguments[0];
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let (hwnd, message, wparam, lparam) = guest_message_read(io, message_pointer)?;
                // This headless profile has no keyboard-layout/IME service.
                // Translate the ASCII-compatible virtual-key subset only;
                // non-printable keys and non-keydown messages are left alone.
                if !matches!(message, 0x0100 | 0x0104) {
                    return Ok(ProviderReturn::U32(0));
                }
                let character = match wparam {
                    0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a => wparam,
                    0x20 => 0x20,
                    0x08 => 0x08,
                    0x09 => 0x09,
                    0x0d => 0x0d,
                    0x1b => 0x1b,
                    _ => return Ok(ProviderReturn::U32(0)),
                };
                push_guest_message(crt, hwnd, 0x0102, character, lparam);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserDispatchMessageA => {
                let message_pointer = frame.arguments[0];
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let (hwnd, message, wparam, lparam) = guest_message_read(io, message_pointer)?;
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&proc_address) = crt.window_proc.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if window_trace_enabled() {
                    eprintln!(
                        "WINDOW_DISPATCH hwnd={hwnd:#010x} msg={message:#06x} wparam={wparam:#010x} lparam={lparam:#010x} wndproc={proc_address:#010x}"
                    );
                }
                if (0x7ffe_0000..0x7fff_0000).contains(&proc_address) {
                    return Err(DispatchError::GuestIo(format!(
                        "DispatchMessageA window procedure {proc_address:#010x} is synthetic"
                    )));
                }
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: proc_address,
                        arguments: vec![hwnd, message, wparam, lparam],
                    }],
                    final_eax: None,
                })
            }
            InternalProvider::UserSendMessageA => {
                let hwnd = frame.arguments[0];
                let message = frame.arguments[1];
                let wparam = frame.arguments[2];
                let lparam = frame.arguments[3];
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&proc_address) = crt.window_proc.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if crt.window_class.get(&hwnd).is_some_and(|s|s.eq_ignore_ascii_case("button")){
                    if message==0xf0{return Ok(ProviderReturn::U32(crt.window_button_checks.get(&hwnd).copied().unwrap_or(0)));}
                    if message==0xf1&&wparam<=2{crt.window_button_checks.insert(hwnd,wparam);return Ok(ProviderReturn::U32(0));}
                }
                // The supplied Indeo dialog builds its two dropdown lists
                // with CB_ADDSTRING, selects via CB_SETCURSEL and reads
                // CB_GETCURSEL. These are synchronous control operations,
                // not callbacks into the synthetic window procedure.
                let dialog_child=crt.window_parent.get(&hwnd).is_some_and(|p|crt.hidden_dialogs.contains(p));
                if dialog_child&&crt.window_class.get(&hwnd).is_some_and(|s|s=="combobox"){
                    let ret=match message{
                        0x143=>{
                            let text=read_guest_string_raw(io,lparam)?;
                            let items=crt.window_combo_items.entry(hwnd).or_default();
                            if text.len()>1024||items.len()>=1024{u32::MAX-1}else{
                                let index=items.len();items.push(text);index as u32
                            }
                        }
                        0x146=>crt.window_combo_items.get(&hwnd).map_or(0,|v|v.len() as u32),
                        0x147=>crt.window_combo_selection.get(&hwnd).map_or(u32::MAX,|v|*v as u32),
                        0x14e=>{
                            if let Some(text)=crt.window_combo_items.get(&hwnd).and_then(|v|v.get(wparam as usize)).cloned(){
                                crt.window_combo_selection.insert(hwnd,wparam as usize);
                                crt.window_text.insert(hwnd,text);wparam
                            }else{
                                crt.window_combo_selection.remove(&hwnd);crt.window_text.insert(hwnd,String::new());u32::MAX
                            }
                        }
                        0x14b=>{
                            crt.window_combo_items.remove(&hwnd);crt.window_combo_selection.remove(&hwnd);
                            crt.window_text.insert(hwnd,String::new());0
                        }
                        _=>return Err(DispatchError::GuestIo(format!("unsupported dialog combo message {message:#x}"))),
                    };
                    return Ok(ProviderReturn::U32(ret));
                }
                if dialog_child&&crt.window_class.get(&hwnd).is_some_and(|s|s=="edit")&&message==0xb1{
                    let len=crt.window_text.get(&hwnd).map_or(0,|s|s.chars().count());
                    let start=if wparam==u32::MAX{len}else{(wparam as usize).min(len)};
                    let end=if wparam==u32::MAX||lparam==u32::MAX{len}else{(lparam as usize).min(len)};
                    crt.window_edit_selection.insert(hwnd,(start.min(end),start.max(end)));
                    return Ok(ProviderReturn::U32(0));
                }
                if (0x7ffe_0000..0x7fff_0000).contains(&proc_address) {
                    return Err(DispatchError::GuestIo(format!(
                        "SendMessageA window procedure {proc_address:#010x} is synthetic"
                    )));
                }
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: proc_address,
                        arguments: vec![hwnd, message, wparam, lparam],
                    }],
                    final_eax: None,
                })
            }
            InternalProvider::UserPostQuitMessage => {
                let code = frame.arguments[0];
                crt.quit_posted = true;
                push_guest_message(crt, 0, 0x0012, code, 0);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::UserWaitMessage => {
                #[cfg(feature = "interactive")]
                if crt.live.is_some() && !crt.message_queue.is_empty() {
                    return Ok(ProviderReturn::U32(1));
                }
                Err(DispatchError::GuestIo(
                    "WaitMessage cannot block: no asynchronous event source in the headless runtime".into(),
                ))
            }
            InternalProvider::UserGetMessagePos => {
                let x = (crt.last_message_pos.0 as u32) & 0xffff;
                let y = (crt.last_message_pos.1 as u32) & 0xffff;
                Ok(ProviderReturn::U32((y << 16) | x))
            }
            InternalProvider::UserGetMessageTime => Ok(ProviderReturn::U32(crt.last_message_time)),
            InternalProvider::UserInvalidateRect => {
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
            InternalProvider::UserSetTimer => {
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
            InternalProvider::UserKillTimer => {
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
            InternalProvider::UnimplementedTrap => {
                Err(DispatchError::UnimplementedProvider(identity.clone()))
            }
            InternalProvider::NativeGuest => Err(DispatchError::GuestIo(
                "native guest provider cannot run through host invocation".into(),
            )),
        }
    }
}
