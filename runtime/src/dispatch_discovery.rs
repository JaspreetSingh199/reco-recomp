//! Fail-closed boundary between guest IAT calls and runtime-owned providers.
//!
//! Provider addresses are synthetic guest trampoline VAs. They are never host
//! pointers. A call is dispatched only when the exact import identity, IAT
//! value, provider registration, calling convention, and argument frame agree.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::compat::ImportSymbol;
#[path = "audio.rs"]
mod audio;
pub use audio::{dsound_method_provider_address,dsbuffer_method_provider_address,DSOUND_METHOD_COUNT,DSBUFFER_METHOD_COUNT};
include!("dispatch_discovery/providers_01_import_identity.rs");
include!("dispatch_discovery/providers_02_ddraw_pixel_format.rs");
include!("dispatch_discovery/providers_03_guest_call.rs");
include!("dispatch_discovery/providers_04_finish_modal_dialog.rs");
include!("dispatch_discovery/providers_05_format_message_inserts.rs");
include!("dispatch_discovery/providers_06_current_guest_directory.rs");
include!("dispatch_discovery/providers_07_find_first_entries.rs");
include!("dispatch_discovery/providers_08_ddraw_clipper_method_provider_address.rs");
include!("dispatch_discovery/providers_09_ddraw_encode_bgra.rs");
include!("dispatch_discovery/providers_10_ddraw_clipper_method.rs");
include!("dispatch_discovery/providers_11_retail_sprite_origin.rs");
include!("dispatch_discovery/providers_12_dinput_interface_method.rs");
include!("dispatch_discovery/providers_13_ddraw_default_pixel_format.rs");
include!("dispatch_discovery/providers_14_gdi_text_metrics.rs");
include!("dispatch_discovery/providers_15_gdi_layout_text.rs");
include!("dispatch_discovery/providers_16_gdi_blit.rs");
include!("dispatch_discovery/providers_17_resolve_avi_asset.rs");
include!("dispatch_discovery/providers_18_owner_draw.rs");
include!("dispatch_discovery/providers_19_owner_items.rs");
include!("dispatch_discovery/registry_01_guest_call_registry.rs");
include!("dispatch_discovery/registration_01_register_bootstrap_crt.rs");
include!("dispatch_discovery/registration_02_register_bootstrap_user32.rs");
include!("dispatch_discovery/registration_03_register_bootstrap_winmm.rs");
include!("dispatch_discovery/registration_04_register_bootstrap_msvcp50.rs");
include!("dispatch_discovery/registration_05_register_bootstrap_kernel32.rs");

#[cfg(test)]
mod tests {
    include!("dispatch_discovery/tests_01_registry.rs");
    include!("dispatch_discovery/tests_02_avi_test_strl.rs");
    include!("dispatch_discovery/tests_03_avi_stream_open_rejects_malformed_files_and_missing_paths.rs");
    include!("dispatch_discovery/tests_04_avi_stream_length_and_read_format_report_metadata.rs");
    include!("dispatch_discovery/tests_05_avi_stream_read_serves_variable_video_and_fixed_audio_samples.rs");
    include!("dispatch_discovery/tests_06_avi_stream_read_rejects_invalid_inputs_without_guest_writes.rs");
    include!("dispatch_discovery/tests_07_codec_system_palette_entries_use_live_primary_and_requested_range.rs");
    include!("dispatch_discovery/tests_08_startup_messages_include_process_and_nonclient_activation_before_focus.rs");
    include!("dispatch_discovery/tests_09_mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers.rs");
    include!("dispatch_discovery/tests_10_get_full_path_name_a_reports_capacity_and_returns_file_part.rs");
    include!("dispatch_discovery/tests_11_virtual_alloc_reserves_commits_and_releases_guest_ranges.rs");
    include!("dispatch_discovery/tests_12_wide_and_multibyte_conversions_round_trip_bootstrap_strings.rs");
    include!("dispatch_discovery/tests_13_lcmap_string_providers_case_map_and_size_strings.rs");
    include!("dispatch_discovery/tests_14_mouse_replay_waits_for_screen_and_preserves_button_transitions.rs");
    include!("dispatch_discovery/tests_15_controlfp_rejects_wrong_argument_count_without_changing_state.rs");
    include!("dispatch_discovery/tests_16_writable_asset_opens_are_redirected_to_runtime_filesystem.rs");
}

#[cfg(test)]
mod injected_command_tests {
    include!("dispatch_discovery/injected_tests_01_parses_decimal_and_hex_wm_command_ids.rs");
    include!("dispatch_discovery/injected_tests_02_surface_interface_versions_keep_independent_reference_counts.rs");
    include!("dispatch_discovery/injected_tests_03_directdraw_destination_keyed_blits_preserve_occluding_pixels.rs");
    include!("dispatch_discovery/injected_tests_04_directdraw_surface_status_reports_lost_and_busy_states.rs");
    include!("dispatch_discovery/injected_tests_05_draw_text_a_rejects_invalid_dc_without_changing_bounds.rs");
    include!("dispatch_discovery/injected_tests_06_gdi_solid_brush_retains_color_and_selected_brush_cannot_be_deleted.rs");
    include!("dispatch_discovery/injected_tests_07_msvfw32_synthetic_codec_registration_and_hic_lifecycle.rs");
}
