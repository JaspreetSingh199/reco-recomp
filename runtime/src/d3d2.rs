//! Checked guest-memory input for the optional Direct3D2 prototype.
//!
//! This module does not register COM interfaces or report GPU capabilities.
//! Its owned buffers provide a boundary for a future backend to consume.

#![allow(dead_code)]

use crate::dispatch::{ddraw_surface_to_bgra, CrtState, DdrawSurface, GuestIo};
include!("d3d2/renderer_01_tl_vertex.rs");
include!("d3d2/renderer_02_device_prototype.rs");
include!("d3d2/renderer_03_clear_rect_contains.rs");
include!("d3d2/renderer_04_object_kind.rs");
include!("d3d2/renderer_05_guest_adapter.rs");
include!("d3d2/renderer_06_viewport_parameters.rs");
include!("d3d2/renderer_07_surface_rgba_texture_with_key.rs");
#[cfg(test)]
mod tests {
    include!("d3d2/tests_01_memory.rs");
    include!("d3d2/tests_02_nonuniform_depth_seed_preserves_per_pixel_occlusion_and_clear_order.rs");
    include!("d3d2/tests_03_active_viewport_switch_preserves_submitted_clip_and_clear_order.rs");
    include!("d3d2/tests_04_keyed_masked_alpha_formats_keep_all_alpha_values_and_exact_keys.rs");
}

#[cfg(feature = "d3d2-gpu-test")]
mod gpu_test {
    include!("d3d2/gpu_01_vertex.rs");
    include!("d3d2/gpu_02_flush_scene_region.rs");
    include!("d3d2/gpu_03_keyed_argb1555_filtered_shader_keeps_coverage_and_material_alpha_independent.rs");
}

include!("d3d2/tail_01_retail_background_abi_and_disabled_specular.rs");
