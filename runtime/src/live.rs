use crate::dispatch::{self, CrtState, MenuItem};
use crate::frontend::{self, Binding, Effect, Frontend};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::{c_char, c_int, c_void, CStr},
    time::{Duration, Instant},
};
include!("live/core_01_recoil_window_open.rs");
include!("live/core_02_window.rs");
include!("live/core_02_window_part2.rs");
include!("live/core_03_drop.rs");
#[cfg(test)]
mod tests {
    include!("live/tests_04_absolute_pointer_leaving_canvas_invalidates_guest_cursor.rs");
}
include!("live/core_05_primary_refresh_needed.rs");
