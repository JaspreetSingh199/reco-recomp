//! 32-bit non-PAE paging translation for the guest CPU.
//!
//! The walker deliberately has no TLB: every access observes current guest
//! page tables, making INVLPG a no-op until a cache is introduced.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PagingContext {
    pub cr0: u32,
    pub cr3: u32,
    pub cr4: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageAccess {
    pub write: bool,
    pub user: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageFault {
    pub linear: u32,
    pub error_code: u32,
}

pub(crate) trait PhysicalMemory {
    fn read_u32(&mut self, physical: u32) -> Result<u32, String>;
    fn write_u32(&mut self, physical: u32, value: u32) -> Result<(), String>;
}

/// Validate and normalize a 32-bit non-PAE page-directory base.
///
/// Bits 3 and 4 are the PWT/PCD cache controls. The other low twelve bits
/// are reserved in this execution profile and must be zero.
pub(crate) fn page_directory_base(cr3: u32) -> Result<u32, &'static str> {
    if cr3 & 0x0000_0fe7 != 0 {
        return Err("CR3 has reserved low bits set");
    }
    Ok(cr3 & 0xffff_f018)
}

/// Translate a linear address through 32-bit non-PAE paging, including
/// ordinary 4 KiB pages and CR4.PSE 4 MiB pages.
///
/// CR0.PG=0 is identity translation. The non-PAE 4 MiB PSE format is
/// supported when CR4.PSE is set; PAE remains rejected. Permission checks
/// combine PDE/PTE U/S and R/W bits and update accessed/dirty state.
pub(crate) fn translate<M: PhysicalMemory>(
    memory: &mut M,
    context: PagingContext,
    linear: u32,
    access: PageAccess,
) -> Result<u32, PageFault> {
    if context.cr0 & (1 << 31) == 0 {
        return Ok(linear);
    }

    let mut error =
        (if access.write { 1 << 1 } else { 0 }) | (if access.user { 1 << 2 } else { 0 });
    // PAE changes the paging structure format and is unsupported.
    // CR4.PSE is handled below for PS=1 4 MiB PDEs; it does not invalidate
    // ordinary 4 KiB PDEs.
    if context.cr4 & (1 << 5) != 0 {
        return Err(PageFault {
            linear,
            error_code: error | 1 | (1 << 3),
        });
    }

    let directory_base = context.cr3 & 0xffff_f000;
    let directory_index = (linear >> 22) & 0x3ff;
    let table_index = (linear >> 12) & 0x3ff;
    let Some(directory_entry_address) = directory_base.checked_add(directory_index * 4) else {
        return Err(PageFault {
            linear,
            error_code: error,
        });
    };
    let mut directory_entry = memory
        .read_u32(directory_entry_address)
        .map_err(|_| PageFault {
            linear,
            error_code: error,
        })?;

    if directory_entry & 1 == 0 {
        return Err(PageFault {
            linear,
            error_code: error,
        });
    }
    let large_page = directory_entry & (1 << 7) != 0;
    if large_page {
        if context.cr4 & (1 << 4) == 0 || directory_entry & ((1 << 8) | 0x003f_f000) != 0 {
            return Err(PageFault {
                linear,
                error_code: error | 1 | (1 << 3),
            });
        }
        if directory_entry & (1 << 5) == 0 {
            directory_entry |= 1 << 5;
            memory
                .write_u32(directory_entry_address, directory_entry)
                .map_err(|_| PageFault {
                    linear,
                    error_code: error,
                })?;
        }
        let user_page = directory_entry & (1 << 2) != 0;
        let writable_page = directory_entry & (1 << 1) != 0;
        let denied_user = access.user && !user_page;
        let denied_write =
            access.write && !writable_page && (access.user || context.cr0 & (1 << 16) != 0);
        if denied_user || denied_write {
            error |= 1;
            return Err(PageFault {
                linear,
                error_code: error,
            });
        }
        if access.write && directory_entry & (1 << 6) == 0 {
            directory_entry |= 1 << 6;
            memory
                .write_u32(directory_entry_address, directory_entry)
                .map_err(|_| PageFault {
                    linear,
                    error_code: error,
                })?;
        }
        return Ok((directory_entry & 0xffc0_0000) | (linear & 0x003f_ffff));
    }

    // In a 4 KiB PDE, bits 6-8 are reserved.
    if directory_entry & ((1 << 6) | (1 << 8)) != 0 {
        return Err(PageFault {
            linear,
            error_code: error | 1 | (1 << 3),
        });
    }
    if directory_entry & (1 << 5) == 0 {
        directory_entry |= 1 << 5;
        memory
            .write_u32(directory_entry_address, directory_entry)
            .map_err(|_| PageFault {
                linear,
                error_code: error,
            })?;
    }

    let table_base = directory_entry & 0xffff_f000;
    let Some(table_entry_address) = table_base.checked_add(table_index * 4) else {
        return Err(PageFault {
            linear,
            error_code: error,
        });
    };
    let mut table_entry = memory
        .read_u32(table_entry_address)
        .map_err(|_| PageFault {
            linear,
            error_code: error,
        })?;
    if table_entry & 1 == 0 {
        return Err(PageFault {
            linear,
            error_code: error,
        });
    }
    // PTE bits 7 and 8 are reserved in the 80386 paging format.
    if table_entry & ((1 << 7) | (1 << 8)) != 0 {
        return Err(PageFault {
            linear,
            error_code: error | 1 | (1 << 3),
        });
    }

    if table_entry & (1 << 5) == 0 {
        table_entry |= 1 << 5;
        memory
            .write_u32(table_entry_address, table_entry)
            .map_err(|_| PageFault {
                linear,
                error_code: error,
            })?;
    }

    let user_page = directory_entry & table_entry & (1 << 2) != 0;
    let writable_page = directory_entry & table_entry & (1 << 1) != 0;
    let denied_user = access.user && !user_page;
    let denied_write =
        access.write && !writable_page && (access.user || context.cr0 & (1 << 16) != 0);
    if denied_user || denied_write {
        error |= 1;
        return Err(PageFault {
            linear,
            error_code: error,
        });
    }

    if access.write && table_entry & (1 << 6) == 0 {
        table_entry |= 1 << 6;
        memory
            .write_u32(table_entry_address, table_entry)
            .map_err(|_| PageFault {
                linear,
                error_code: error,
            })?;
    }

    Ok((table_entry & 0xffff_f000) | (linear & 0x0fff))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Ram(BTreeMap<u32, u32>);

    impl PhysicalMemory for Ram {
        fn read_u32(&mut self, physical: u32) -> Result<u32, String> {
            self.0
                .get(&physical)
                .copied()
                .ok_or_else(|| format!("unmapped {physical:#x}"))
        }

        fn write_u32(&mut self, physical: u32, value: u32) -> Result<(), String> {
            self.0.insert(physical, value);
            Ok(())
        }
    }

    fn mapped_ram(pde_flags: u32, pte_flags: u32) -> (Ram, PagingContext, u32) {
        let mut ram = Ram::default();
        let linear = 0x0040_1234;
        let cr3 = 0x1000;
        let pde_address = cr3 + ((linear >> 22) & 0x3ff) * 4;
        let pte_address = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        ram.0.insert(pde_address, 0x2000 | 1 | pde_flags);
        ram.0.insert(pte_address, 0x9000 | 1 | pte_flags);
        let context = PagingContext {
            cr0: (1 << 31) | (1 << 16),
            cr3,
            cr4: 0,
        };
        (ram, context, linear)
    }

    #[test]
    fn translates_non_identity_linear_address_and_sets_accessed_dirty() {
        let (mut ram, context, linear) = mapped_ram(0x6, 0x6);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Ok(0x9234)
        );
        let pte_address = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        assert_eq!(ram.0[&pte_address] & 0x60, 0x60);
        let pde_address = context.cr3 + ((linear >> 22) & 0x3ff) * 4;
        assert_ne!(ram.0[&pde_address] & 0x20, 0);
    }

    #[test]
    fn absent_pde_and_pte_report_non_present_faults() {
        let (mut ram, context, linear) = mapped_ram(0x6, 0x6);
        let pde_address = context.cr3 + ((linear >> 22) & 0x3ff) * 4;
        ram.0.insert(pde_address, 0x2000);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0
            })
        );
        ram.0.insert(pde_address, 0x2007);
        let pte_address = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        ram.0.insert(pte_address, 0x9006);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0
            })
        );
    }

    #[test]
    fn enforces_user_and_write_protection_with_386_wp_semantics() {
        let (mut ram, mut context, linear) = mapped_ram(0x2, 0x2);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: true
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b111
            })
        );
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: true
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b101
            })
        );
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Ok(0x9234)
        );
        context.cr0 &= !(1 << 16);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Ok(0x9234)
        );
    }

    #[test]
    fn supervisor_write_protection_and_reserved_large_page_faults() {
        let (mut ram, mut context, linear) = mapped_ram(0x0, 0x0);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b011
            })
        );
        let pte_address = 0x2000 + ((linear >> 12) & 0x3ff) * 4;
        assert_ne!(
            ram.0[&pte_address] & (1 << 5),
            0,
            "PTE accessed bit is set on protection fault"
        );
        assert_eq!(
            ram.0[&pte_address] & (1 << 6),
            0,
            "PTE dirty bit is not set on denied write"
        );
        context.cr0 &= !(1 << 16);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Ok(0x9234)
        );
        let pde_address = context.cr3 + ((linear >> 22) & 0x3ff) * 4;
        ram.0.insert(pde_address, 0x2087);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            })
        );
    }

    #[test]
    fn reserved_386_pde_and_pte_bits_raise_rsvd_page_faults() {
        let (mut ram, context, linear) = mapped_ram(0x6, 0x6);
        let pde_address = context.cr3 + ((linear >> 22) & 0x3ff) * 4;
        let pte_address = 0x2000 + ((linear >> 12) & 0x3ff) * 4;

        ram.0.insert(pde_address, 0x2047); // Reserved PDE bit 6.
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            })
        );

        ram.0.insert(pde_address, 0x2007);
        ram.0.insert(pte_address, 0x9087); // Reserved PTE bit 7.
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            })
        );

        ram.0.insert(pte_address, 0x9107); // Reserved PTE bit 8.
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            })
        );
    }

    #[test]
    fn pse_mode_allows_4k_pages_but_rejects_large_pdes() {
        let (mut ram, mut context, linear) = mapped_ram(0x6, 0x6);
        context.cr4 = 1 << 4;
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Ok(0x9234),
            "PSE does not invalidate ordinary 4 KiB page tables"
        );
        let pde_address = context.cr3 + ((linear >> 22) & 0x3ff) * 4;
        ram.0.insert(pde_address, 0x2087);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            }),
            "unimplemented 4 MiB page raises a reserved-bit page fault"
        );
    }

    #[test]
    fn pse_large_page_translates_and_sets_accessed_dirty() {
        let mut ram = Ram::default();
        let linear = 0x0052_3456;
        let cr3 = 0x1000;
        let pde_address = cr3 + ((linear >> 22) & 0x3ff) * 4;
        ram.0.insert(pde_address, 0x0080_0080 | 0x7);
        let context = PagingContext {
            cr0: (1 << 31) | (1 << 16),
            cr3,
            cr4: 1 << 4,
        };

        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: true
                }
            ),
            Ok(0x0080_0000 | (linear & 0x003f_ffff)),
        );
        assert_eq!(ram.0[&pde_address] & 0x60, 0x60);
    }

    #[test]
    fn pse_large_page_enforces_permissions_and_reserved_bits() {
        let mut ram = Ram::default();
        let linear = 0x0052_3456;
        let cr3 = 0x1000;
        let pde_address = cr3 + ((linear >> 22) & 0x3ff) * 4;
        let mut context = PagingContext {
            cr0: (1 << 31) | (1 << 16),
            cr3,
            cr4: 1 << 4,
        };
        ram.0.insert(pde_address, 0x0080_0081); // supervisor, read-only large page
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: true
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b0101
            }),
        );
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b0011
            }),
        );
        assert_eq!(
            ram.0[&pde_address] & (1 << 6),
            0,
            "denied writes do not set dirty"
        );

        ram.0.insert(pde_address, 0x0080_0081 | (1 << 13));
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            }),
        );
        context.cr4 = 0;
        ram.0.insert(pde_address, 0x0080_0081);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            }),
        );
    }

    #[test]
    fn pse_large_page_sets_accessed_but_not_dirty_on_protection_fault() {
        let mut ram = Ram::default();
        let linear = 0x0052_3456;
        let cr3 = 0x1000;
        let pde_address = cr3 + ((linear >> 22) & 0x3ff) * 4;
        ram.0.insert(pde_address, 0x0080_0081); // supervisor, read-only 4 MiB page
        let context = PagingContext {
            cr0: (1 << 31) | (1 << 16),
            cr3,
            cr4: 1 << 4,
        };

        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b0011
            })
        );
        assert_ne!(
            ram.0[&pde_address] & (1 << 5),
            0,
            "PDE accessed bit is set before protection fault"
        );
        assert_eq!(
            ram.0[&pde_address] & (1 << 6),
            0,
            "denied write must not set dirty"
        );

        let mut supervisor_write_allowed = context;
        supervisor_write_allowed.cr0 &= !(1 << 16); // CR0.WP=0
        assert_eq!(
            translate(
                &mut ram,
                supervisor_write_allowed,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Ok(0x0080_0000 | (linear & 0x003f_ffff))
        );
        assert_ne!(
            ram.0[&pde_address] & (1 << 6),
            0,
            "successful write sets large-page dirty bit"
        );
    }

    #[test]
    fn page_walk_sets_directory_accessed_before_missing_or_reserved_pte_fault() {
        let (mut ram, context, linear) = mapped_ram(0x6, 0x6);
        let pde_address = context.cr3 + ((linear >> 22) & 0x3ff) * 4;
        let pte_address = 0x2000 + ((linear >> 12) & 0x3ff) * 4;

        // A non-present PTE is reached only after the PDE has been read.
        ram.0.insert(pte_address, 0x9006);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0
            })
        );
        assert_ne!(
            ram.0[&pde_address] & (1 << 5),
            0,
            "PDE accessed bit survives a later PTE fault"
        );
        assert_eq!(
            ram.0[&pte_address] & (1 << 5),
            0,
            "non-present PTE is not marked accessed"
        );

        // A present but reserved PTE is also rejected after the PDE access.
        ram.0.insert(pte_address, 0x9087);
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: true,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1011
            })
        );
        assert_ne!(ram.0[&pde_address] & (1 << 5), 0);
        assert_eq!(
            ram.0[&pte_address] & (1 << 5),
            0,
            "reserved PTE is not marked accessed"
        );
    }

    #[test]
    fn pae_mode_is_rejected_as_reserved_page_fault() {
        let (mut ram, mut context, linear) = mapped_ram(0x6, 0x6);
        context.cr4 = 1 << 5;
        assert_eq!(
            translate(
                &mut ram,
                context,
                linear,
                PageAccess {
                    write: false,
                    user: false
                }
            ),
            Err(PageFault {
                linear,
                error_code: 0b1001
            })
        );
    }
}
