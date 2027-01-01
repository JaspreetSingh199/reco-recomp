//! Host-owned frontend navigation. Guest transitions are owned by the native bridge.
include!("frontend/core_01_binding.rs");
include!("frontend/core_02_frontend.rs");
#[cfg(test)]
mod tests {
    include!("frontend/tests_03_binding.rs");
}
