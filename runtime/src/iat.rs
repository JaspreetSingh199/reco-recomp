//! IAT inspection and all-or-nothing binding transaction.

use super::{
    compat::ProviderAddress, import_key, ImportRegistry, MappedImage, Pe, Symbol,
};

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
            let slot_rva = dll.first_thunk_rva
                .checked_add(offset)
                .ok_or_else(|| format!("{} IAT slot RVA overflow", dll.name))?;
            let slot_va = mapped.preferred_base.checked_add(slot_rva)
                .ok_or_else(|| format!("{} IAT slot VA overflow", dll.name))?;
            report.slot_count += 1;

            let slot_error = mapped.validate_write_va(slot_va, 4).err();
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
                        (None, Some(match error {
                            super::ResolveError::ModuleNotRegistered { .. } =>
                                "module has no explicitly registered provider".to_owned(),
                            super::ResolveError::SymbolNotRegistered { .. } =>
                                "symbol has no explicitly registered provider".to_owned(),
                        }))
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
            let slot_rva = dll.first_thunk_rva.checked_add(offset)
                .ok_or_else(|| format!("{} IAT slot RVA overflow", dll.name))?;
            let slot_va = mapped.preferred_base.checked_add(slot_rva)
                .ok_or_else(|| format!("{} IAT slot VA overflow", dll.name))?;

            let binding = registry.resolve(&dll.name, &import_key(symbol))
                .map_err(|error| format!("unresolved import {}!{}: {error:?}", dll.name, symbol_label(symbol)))?;
            if binding.address.0 == 0 {
                return Err(format!("provider address is null for {}!{}", dll.name, symbol_label(symbol)));
            }
            mapped.validate_write_va(slot_va, 4)
                .map_err(|error| format!("invalid IAT destination for {}!{}: {error}", dll.name, symbol_label(symbol)))?;
            staged.push((slot_va, binding.address));
        }
    }

    // No fallible resolution or permission checks remain beyond this point.
    for (slot_va, provider_address) in &staged {
        mapped.write_u32_va(*slot_va, provider_address.0)
            .expect("IAT transaction destinations were prevalidated");
    }
    Ok(IatBindResult { slots_written: staged.len() })
}

fn symbol_label(symbol: &Symbol) -> String {
    match symbol {
        Symbol::Name(name) => name.clone(),
        Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
    }
}
