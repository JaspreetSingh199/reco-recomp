//! Standalone native loader preflight. No executable mappings or guest calls yet.
use crate::{image::MappedImage, pe::Pe};
include!("native_image/core_01_mark.rs");
#[cfg(test)]
mod tests {
    include!("native_image/tests_02_native_export_registration_rejects_forwarders_and_invalid_rvas.rs");
}
include!("native_image/core_03_audit.rs");
include!("native_image/core_04_native_bind_live.rs");
include!("native_image/core_05_ui_axis_anchor.rs");
