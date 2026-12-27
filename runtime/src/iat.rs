//! IAT inspection and all-or-nothing binding transaction.

use super::{
    compat::ProviderAddress,
    dispatch::{GuestCallRegistry, ImportIdentity},
    import_key, ImportRegistry, MappedImage, Pe, Symbol,
};

#[derive(Debug, Clone)]
pub struct ResolvedIatSlot {
    pub slot_va: u32,
    pub identity: ImportIdentity,
    pub target: u32,
}

/// Returns every static IAT slot in the mapped image keyed by exact import
/// identity. Dispatch uses this complete map so unregistered slots fail with
/// the import identity rather than an opaque slot address.
pub fn all_import_slots(pe: &Pe<'_>, mapped: &MappedImage) -> Result<Vec<ResolvedIatSlot>, String> {
    let imports = pe.imports()?;
    let mut slots = Vec::new();
    for dll in &imports {
        if dll.first_thunk_rva == 0 {
            return Err(format!("{} has a zero FirstThunk RVA", dll.name));
        }
        for (index, symbol) in dll.symbols.iter().enumerate() {
            let offset = u32::try_from(index)
                .ok()
                .and_then(|i| i.checked_mul(4))
                .ok_or("IAT slot index overflow")?;
            let slot_rva = dll
                .first_thunk_rva
                .checked_add(offset)
                .ok_or("IAT slot RVA overflow")?;
            let slot_va = mapped
                .preferred_base
                .checked_add(slot_rva)
                .ok_or("IAT slot VA overflow")?;
            let identity = ImportIdentity::new(&dll.name, import_key(symbol));
            let target = mapped.read_u32_va(slot_va)?;
            slots.push(ResolvedIatSlot {
                slot_va,
                identity,
                target,
            });
        }
    }
    Ok(slots)
}

/// Binds only imports with an exact, explicitly registered guest target,
/// whether callable or data. Unimplemented imports remain untouched and
/// unresolved; they are not assigned guessed host addresses. Every selected
/// slot is preflighted before the first write.
pub fn bind_registered(
    pe: &Pe<'_>,
    mapped: &mut MappedImage,
    registry: &GuestCallRegistry,
) -> Result<Vec<ResolvedIatSlot>, String> {
    let imports = pe.imports()?;
    let mut staged = Vec::new();
    for dll in &imports {
        if dll.first_thunk_rva == 0 {
            return Err(format!("{} has a zero FirstThunk RVA", dll.name));
        }
        for (index, symbol) in dll.symbols.iter().enumerate() {
            let offset = u32::try_from(index)
                .ok()
                .and_then(|i| i.checked_mul(4))
                .ok_or("IAT slot index overflow")?;
            let slot_rva = dll
                .first_thunk_rva
                .checked_add(offset)
                .ok_or("IAT slot RVA overflow")?;
            let slot_va = mapped
                .preferred_base
                .checked_add(slot_rva)
                .ok_or("IAT slot VA overflow")?;
            let identity = ImportIdentity::new(&dll.name, import_key(symbol));
            if let Some(target) = registry.target_address(&identity) {
                mapped
                    .validate_loader_fixup_va(slot_va, 4)
                    .map_err(|e| format!("invalid IAT slot for {identity:?}: {e}"))?;
                staged.push(ResolvedIatSlot {
                    slot_va,
                    identity,
                    target,
                });
            }
        }
    }
    for slot in &staged {
        mapped.validate_loader_fixup_va(slot.slot_va, 4)?;
    }
    for slot in &staged {
        mapped.write_loader_fixup_u32_va(slot.slot_va, slot.target)?;
    }
    Ok(staged)
}

#[derive(Debug)]
pub struct IatPlanEntry {
    pub module: String,
    pub symbol: String,
    pub slot_rva: u32,
    pub slot_va: u32,
    pub provider_address: Option<ProviderAddress>,
    pub unresolved_reason: Option<String>,
}

#[derive(Debug)]
pub struct IatPlanReport {
    pub module_count: usize,
    pub slot_count: usize,
    pub resolved_count: usize,
    pub unresolved_count: usize,
    pub invalid_slot_count: usize,
    pub entries: Vec<IatPlanEntry>,
}

#[derive(Debug)]
pub struct IatBindResult {
    pub slots_written: usize,
}

pub fn inspect(
    pe: &Pe<'_>,
    mapped: &MappedImage,
    registry: &ImportRegistry,
) -> Result<IatPlanReport, String> {
    let imports = pe.imports()?;
    let mut report = IatPlanReport {
        module_count: imports.len(),
        slot_count: 0,
        resolved_count: 0,
        unresolved_count: 0,
        invalid_slot_count: 0,
        entries: Vec::new(),
    };

    for dll in &imports {
        if dll.first_thunk_rva == 0 {
            return Err(format!("{} has a zero FirstThunk RVA", dll.name));
        }
        for (index, symbol) in dll.symbols.iter().enumerate() {
            let offset = u32::try_from(index)
                .ok()
                .and_then(|i| i.checked_mul(4))
                .ok_or("IAT slot index overflow")?;
            let slot_rva = dll
                .first_thunk_rva
                .checked_add(offset)
                .ok_or_else(|| format!("{} IAT slot RVA overflow", dll.name))?;
            let slot_va = mapped
                .preferred_base
                .checked_add(slot_rva)
                .ok_or_else(|| format!("{} IAT slot VA overflow", dll.name))?;
            report.slot_count += 1;

            let slot_error = mapped.validate_loader_fixup_va(slot_va, 4).err();
            let (provider_address, unresolved_reason) = if let Some(error) = slot_error {
                report.invalid_slot_count += 1;
                (None, Some(error))
            } else {
                match registry.resolve(&dll.name, &import_key(symbol)) {
                    Ok(binding) if binding.address.0 != 0 => {
                        report.resolved_count += 1;
                        (Some(binding.address), None)
                    }
                    Ok(_) => {
                        report.unresolved_count += 1;
                        (None, Some("provider has a null guest address".to_owned()))
                    }
                    Err(error) => {
                        report.unresolved_count += 1;
                        (
                            None,
                            Some(match error {
                                super::ResolveError::ModuleNotRegistered { .. } => {
                                    "module has no explicitly registered provider".to_owned()
                                }
                                super::ResolveError::SymbolNotRegistered { .. } => {
                                    "symbol has no explicitly registered provider".to_owned()
                                }
                            }),
                        )
                    }
                }
            };

            let symbol_label = match symbol {
                Symbol::Name(name) => name.clone(),
                Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
            };
            report.entries.push(IatPlanEntry {
                module: dll.name.clone(),
                symbol: symbol_label,
                slot_rva,
                slot_va,
                provider_address,
                unresolved_reason,
            });
        }
    }
    Ok(report)
}

/// Preflights every import and every destination before the first guest write.
/// If any provider or slot is invalid, memory remains byte-for-byte unchanged.
pub fn bind_all(
    pe: &Pe<'_>,
    mapped: &mut MappedImage,
    registry: &ImportRegistry,
) -> Result<IatBindResult, String> {
    let imports = pe.imports()?;
    let mut staged = Vec::new();

    for dll in &imports {
        if dll.first_thunk_rva == 0 {
            return Err(format!("{} has a zero FirstThunk RVA", dll.name));
        }
        for (index, symbol) in dll.symbols.iter().enumerate() {
            let offset = u32::try_from(index)
                .ok()
                .and_then(|i| i.checked_mul(4))
                .ok_or("IAT slot index overflow")?;
            let slot_rva = dll
                .first_thunk_rva
                .checked_add(offset)
                .ok_or_else(|| format!("{} IAT slot RVA overflow", dll.name))?;
            let slot_va = mapped
                .preferred_base
                .checked_add(slot_rva)
                .ok_or_else(|| format!("{} IAT slot VA overflow", dll.name))?;

            let binding = registry
                .resolve(&dll.name, &import_key(symbol))
                .map_err(|error| {
                    format!(
                        "unresolved import {}!{}: {error:?}",
                        dll.name,
                        symbol_label(symbol)
                    )
                })?;
            if binding.address.0 == 0 {
                return Err(format!(
                    "provider address is null for {}!{}",
                    dll.name,
                    symbol_label(symbol)
                ));
            }
            mapped
                .validate_loader_fixup_va(slot_va, 4)
                .map_err(|error| {
                    format!(
                        "invalid IAT destination for {}!{}: {error}",
                        dll.name,
                        symbol_label(symbol)
                    )
                })?;
            staged.push((slot_va, binding.address));
        }
    }

    commit_staged(mapped, &staged)?;
    Ok(IatBindResult {
        slots_written: staged.len(),
    })
}

fn commit_staged(
    mapped: &mut MappedImage,
    staged: &[(u32, ProviderAddress)],
) -> Result<(), String> {
    // Validate the entire write set before mutating the first byte.
    for (slot_va, _) in staged {
        mapped.validate_loader_fixup_va(*slot_va, 4)?;
    }
    for (slot_va, provider_address) in staged {
        mapped.write_loader_fixup_u32_va(*slot_va, provider_address.0)?;
    }
    Ok(())
}

fn symbol_label(symbol: &Symbol) -> String {
    match symbol {
        Symbol::Name(name) => name.clone(),
        Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::MappedSection;

    fn memory() -> MappedImage {
        MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            #[cfg(feature = "native-block-poc")]
            code_pages: Default::default(),
            bytes: vec![0; 0x3000],
            sections: vec![
                MappedSection {
                    name: ".data".into(),
                    rva: 0x1000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: true,
                    executable: false,
                },
                MappedSection {
                    name: ".text".into(),
                    rva: 0x2000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: true,
                },
            ],
        }
    }

    #[test]
    fn transaction_writes_all_staged_iat_slots() {
        let mut mapped = memory();
        let staged = [
            (0x0040_1000, ProviderAddress(0x7000_0000)),
            (0x0040_1004, ProviderAddress(0x7000_0004)),
        ];
        commit_staged(&mut mapped, &staged).unwrap();
        assert_eq!(mapped.read_u32_va(0x0040_1000).unwrap(), 0x7000_0000);
        assert_eq!(mapped.read_u32_va(0x0040_1004).unwrap(), 0x7000_0004);
    }

    #[test]
    fn transaction_preflights_every_slot_before_any_write() {
        let mut mapped = memory();
        let before = mapped.bytes.clone();
        // The second destination is outside the mapped image. A read-only
        // executable section is a valid loader-fixup target, so permissions
        // are not the right failure condition for this transaction test.
        let staged = [
            (0x0040_1000, ProviderAddress(0x7000_0000)),
            (0x0040_3000, ProviderAddress(0x7000_0004)),
        ];
        assert!(commit_staged(&mut mapped, &staged).is_err());
        assert_eq!(mapped.bytes, before);
    }

    #[test]
    fn loader_transaction_can_fix_up_read_only_iat_section() {
        let mut mapped = memory();
        let staged = [(0x0040_2000, ProviderAddress(0x7000_1234))];
        commit_staged(&mut mapped, &staged).unwrap();
        assert_eq!(mapped.read_u32_va(0x0040_2000).unwrap(), 0x7000_1234);
        assert!(!mapped.sections[1].writable);
        assert!(mapped.write_u32_va(0x0040_2000, 0x1111_1111).is_err());
    }
}
