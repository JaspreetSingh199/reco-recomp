#[inline]
fn dispatch_arm_mfc_get_module_state(crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<ProviderReturn, DispatchError> {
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
