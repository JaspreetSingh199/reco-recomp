//! Read-only IAT binding planner. It validates slot locations and reports
//! exact provider resolution without modifying guest memory.

use super::{import_key, ImportRegistry, MappedImage, Pe, Symbol};

#[derive(Debug)]
pub struct IatPlanEntry {
    pub module: String,
    pub symbol: String,
    pub slot_rva: u32,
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
            let slot_end = slot_rva.checked_add(4)
                .ok_or_else(|| format!("{} IAT slot end overflow", dll.name))?;
            report.slot_count += 1;

            let slot_valid = slot_end as usize <= mapped.bytes.len();
            let unresolved_reason = if !slot_valid {
                report.invalid_slot_count += 1;
                Some("IAT slot lies outside mapped image".to_owned())
            } else {
                match registry.resolve(&dll.name, &import_key(symbol)) {
                    Ok(_) => {
                        report.resolved_count += 1;
                        None
                    }
                    Err(error) => {
                        report.unresolved_count += 1;
                        Some(match error {
                            super::ResolveError::ModuleNotRegistered { .. } =>
                                "module has no explicitly registered provider".to_owned(),
                            super::ResolveError::SymbolNotRegistered { .. } =>
                                "symbol has no explicitly registered provider".to_owned(),
                        })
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
                unresolved_reason,
            });
        }
    }
    Ok(report)
}
