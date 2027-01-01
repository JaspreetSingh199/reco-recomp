//! Bounded Video for Windows codec registry and HIC lifecycle foundation.
//!
//! Registration is explicit and opt-in: callers must provide a module base,
//! a direct `DriverProc` entrypoint, and an executable-mapping predicate.
//! This module never loads side DLLs, resolves imports, calls a proprietary
//! `DriverProc`, or decodes frames. It builds validated `DriverProc` call
//! requests and tracks handle lifecycle; the native bridge performs the
//! actual five-argument stdcall and commits state after a successful call.

use std::collections::{BTreeMap,BTreeSet};
include!("vfw/core_01_icopen_bytes.rs");
include!("vfw/core_02_vfw_state.rs");
#[cfg(test)]
mod tests {
    include!("vfw/tests_01_failed_open_quarantine_cannot_decode_close_or_reopen_module.rs");
}
