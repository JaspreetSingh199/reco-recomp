    use super::*;
    use std::ffi::c_void;
    unsafe extern "C" {
        fn mmap(addr:*mut c_void,len:usize,prot:i32,flags:i32,fd:i32,offset:i32)->*mut c_void;
        fn munmap(addr:*mut c_void,len:usize)->i32;
        fn mprotect(addr:*mut c_void,len:usize,prot:i32)->i32;
    }
    #[derive(Default)]
    pub(crate) struct LiveMemory {
        regions:BTreeMap<u32,(usize,u32)>,
        images:BTreeMap<u32,(usize,Vec<u8>)>,
        provider_pointers:BTreeMap<u32,u32>,
    }
include!("live/asm_hud_menu_buttons.rs");
include!("live/asm_menu_layout.rs");
include!("live/asm_hud_objectives.rs");
include!("live/mapping_and_patches.rs");
include!("live/guest_io.rs");
include!("live/regression_guards.rs");
include!("live/regression_ui_layout.rs");
include!("live/regression_menu.rs");
include!("live/regression_hud.rs");
