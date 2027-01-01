//! Bounded RIFF/AVI container primitives.
//!
//! This module validates the RIFF/AVI envelope, iterates bounded chunks
//! (including LIST children), parses `avih` plus `strl`/`strh`/`strf` stream
//! metadata, indexes `movi`/`rec ` sample locations and resolves optional
//! legacy `idx1` entries. It intentionally does not support OpenDML indexes,
//! decode samples or expose providers.

use std::collections::BTreeMap;
include!("avi/core_01_avi_error.rs");
include!("avi/core_02_riff_chunk.rs");
include!("avi/core_03_decode_audio_format.rs");
#[cfg(test)]
mod tests {
    include!("avi/tests_01_push_chunk.rs");
    include!("avi/tests_02_avi_streams_reject_malformed_headers_and_formats.rs");
    include!("avi/tests_03_avi_idx1_rejects_malformed_offsets_duplicates_and_ambiguity.rs");
    include!("avi/tests_04_chunk_bounds.rs");
}
