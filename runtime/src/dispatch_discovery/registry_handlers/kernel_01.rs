#[inline]
fn dispatch_arm_kernel_local_handle(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let p=frame.arguments[0];
                if p!=0&&io.allocation_size(p).is_ok(){Ok(ProviderReturn::U32(p))}
                else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }

#[inline]
fn dispatch_arm_kernel_free_resource() -> Result<ProviderReturn, DispatchError> {
                // Win32 resources are owned by the mapped image until unload.
                Ok(ProviderReturn::U32(0))
            }

#[inline]
fn dispatch_arm_kernel_flush_file_buffers(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let h=frame.arguments[0];
                let result=if h==crt.std_handles[1]{std::io::stdout().flush()}
                    else if h==crt.std_handles[2]{std::io::stderr().flush()}
                    else if let Some(file)=crt.file_handles.get_mut(&h){file.file.sync_all()}
                    else{crt.last_error=6;return Ok(ProviderReturn::U32(0));};
                if result.is_err(){crt.last_error=29;}
                Ok(ProviderReturn::U32(u32::from(result.is_ok())))
            }

#[inline]
fn dispatch_arm_kernel_tls_alloc(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_tls_get_value(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let index = frame.arguments[0] as usize;
                let value = if crt.thread_id == 1 {
                    crt.tls_slots.get(index).and_then(|slot| *slot)
                } else {
                    crt.thread_tls.get(&(crt.thread_id, index)).copied()
                };
                Ok(ProviderReturn::U32(value.unwrap_or(0)))
            }

#[inline]
fn dispatch_arm_kernel_tls_set_value(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_tls_free(frame: &GuestCallFrame, crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_initialize_critical_section(frame: &GuestCallFrame, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_delete_critical_section(frame: &GuestCallFrame, io: &mut dyn GuestIo, registration: &ProviderRegistration) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_get_process_heap(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                Ok(ProviderReturn::U32(crt.ensure_process_heap().unwrap_or(0)))
            }

#[inline]
fn dispatch_arm_kernel_heap_create(crt: &mut CrtState) -> Result<ProviderReturn, DispatchError> {
                let handle = crt.next_heap_handle;
                let Some(next_handle) = handle.checked_add(4) else {
                    crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                    return Ok(ProviderReturn::U32(0));
                };
                crt.next_heap_handle = next_handle;
                crt.heaps.insert(handle, GuestHeap::default());
                Ok(ProviderReturn::U32(handle))
            }

#[inline]
fn dispatch_arm_kernel_heap_destroy(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_heap_alloc(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_heap_re_alloc(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_heap_free(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_virtual_alloc(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_virtual_free(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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

#[inline]
fn dispatch_arm_kernel_get_environment_strings(crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
                let bytes = vec![0u8; 2];
                let pointer = io
                    .allocate(bytes.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.insert(pointer, bytes.len() as u32);
                Ok(ProviderReturn::U32(pointer))
            }
