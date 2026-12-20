//! Deterministic import-provider registry for the from-scratch guest runtime.
//!
//! This is deliberately metadata-only at bootstrap: it decides which exact
//! provider is allowed to satisfy an imported symbol. It does not execute host
//! code, load arbitrary DLLs, or guess ordinal names.

use std::collections::BTreeMap;

/// The identity of an import as encoded by the PE import table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImportSymbol {
    Name(String),
    Ordinal(u16),
}

/// The implementation boundary that supplies an imported symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderKind {
    /// Implemented by our Rust runtime; no external DLL is required.
    InternalShim { component: String },
    /// Supplied by a separately validated PE32 DLL loaded in the guest.
    NativePe32 { path: String, sha256: String },
    /// Supplied by an explicitly approved host facility.
    HostModule { module: String },
}

/// A guest virtual address is the callable target written into the guest IAT.
/// It is deliberately separate from descriptive provider metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderAddress(pub u32);

/// A binding records an executable target separately from provider metadata.
/// Ordinal imports retain their ordinal even when an export name is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportBinding {
    pub address: ProviderAddress,
    pub provider: ProviderKind,
    pub provider_symbol: ImportSymbol,
    pub resolved_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    ModuleNotRegistered {
        module: String,
    },
    SymbolNotRegistered {
        module: String,
        symbol: ImportSymbol,
    },
}

/// Exact, deterministic import registry. Module names are case-insensitive;
/// symbols are exact (including ordinal identity). There is no fallback from
/// an ordinal to a similarly numbered name or from one DLL to another.
#[derive(Debug, Default)]
pub struct ImportRegistry {
    entries: BTreeMap<(String, ImportSymbol), ExportBinding>,
}

impl ImportRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        module: &str,
        imported_symbol: ImportSymbol,
        binding: ExportBinding,
    ) -> Option<ExportBinding> {
        self.entries
            .insert((normalize_module(module), imported_symbol), binding)
    }

    pub fn resolve(
        &self,
        module: &str,
        symbol: &ImportSymbol,
    ) -> Result<&ExportBinding, ResolveError> {
        let module_key = normalize_module(module);
        if let Some(binding) = self.entries.get(&(module_key.clone(), symbol.clone())) {
            return Ok(binding);
        }

        let module_registered = self.entries.keys().any(|(name, _)| name == &module_key);
        if !module_registered {
            return Err(ResolveError::ModuleNotRegistered { module: module_key });
        }

        Err(ResolveError::SymbolNotRegistered {
            module: module_key,
            symbol: symbol.clone(),
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn normalize_module(module: &str) -> String {
    let name = module.rsplit(['/', '\\']).next().unwrap_or(module);
    let with_extension = if name.rsplit_once('.').is_some() {
        name.to_owned()
    } else {
        format!("{name}.dll")
    };
    with_extension.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shim(component: &str, provider_symbol: ImportSymbol) -> ExportBinding {
        ExportBinding {
            address: ProviderAddress(0x1000_0000),
            provider: ProviderKind::InternalShim {
                component: component.into(),
            },
            provider_symbol,
            resolved_name: None,
        }
    }

    #[test]
    fn module_matching_is_case_insensitive_and_adds_dll_extension() {
        let mut registry = ImportRegistry::new();
        registry.register(
            "KERNEL32",
            ImportSymbol::Name("CreateFileA".into()),
            shim("win32/files", ImportSymbol::Name("CreateFileA".into())),
        );

        assert!(registry
            .resolve("kernel32.dll", &ImportSymbol::Name("CreateFileA".into()))
            .is_ok());
    }

    #[test]
    fn ordinal_identity_is_preserved_without_name_guessing() {
        let mut registry = ImportRegistry::new();
        registry.register(
            "MFC42.DLL",
            ImportSymbol::Ordinal(5300),
            ExportBinding {
                address: ProviderAddress(0x1000_0000),
                provider: ProviderKind::InternalShim {
                    component: "mfc42".into(),
                },
                provider_symbol: ImportSymbol::Ordinal(5300),
                resolved_name: Some("AfxGetApp".into()),
            },
        );

        let binding = registry
            .resolve("MFC42.dll", &ImportSymbol::Ordinal(5300))
            .unwrap();
        assert_eq!(binding.provider_symbol, ImportSymbol::Ordinal(5300));
        assert_eq!(binding.resolved_name.as_deref(), Some("AfxGetApp"));
        assert!(registry
            .resolve("MFC42.dll", &ImportSymbol::Name("AfxGetApp".into()))
            .is_err());
    }

    #[test]
    fn missing_symbol_does_not_fall_back_to_another_module() {
        let mut registry = ImportRegistry::new();
        registry.register(
            "MFC42.DLL",
            ImportSymbol::Ordinal(1),
            shim("mfc42", ImportSymbol::Ordinal(1)),
        );

        assert!(matches!(
            registry.resolve("MSVCRT.DLL", &ImportSymbol::Ordinal(1)),
            Err(ResolveError::ModuleNotRegistered { .. })
        ));
        assert!(matches!(
            registry.resolve("MFC42.DLL", &ImportSymbol::Ordinal(2)),
            Err(ResolveError::SymbolNotRegistered { .. })
        ));
    }
}
