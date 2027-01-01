mod avi;
mod vfw;
mod compat;
mod frontend;
mod system_font;
#[cfg(feature = "d3d2-prototype")]
mod d3d2;
#[cfg(feature = "d3d2-gpu-test")]
mod hw_profile;
#[path = "dispatch_discovery.rs"]
mod dispatch;
mod iat;
mod image;
mod native_image;
#[cfg(feature = "discovery-dispatch")]
mod native_memory;
#[cfg(feature = "interactive")]
mod live;
mod pe;


use compat::{ExportBinding, ImportRegistry, ImportSymbol, ProviderKind, ResolveError};
use image::MappedImage;
use pe::{ExportResolution, Pe, Symbol};
#[cfg(test)]
use pe::{FileOffset, Rva, Va};
include!("main/core_01_subsystem.rs");
#[cfg(test)]
mod tests {
    include!("main/tests_02_import_registry_audit_distinguishes_missing_module_and_symbol.rs");
}

#[cfg(test)]
mod pe_hardening_tests {
    include!("main/pe_hardening_tests_03_put16.rs");
}
