#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) struct NativeDispatch {
    registry:crate::dispatch::GuestCallRegistry,
    crt:crate::dispatch::CrtState,
    pub(crate) memory:live::LiveMemory,
    bindings: BTreeMap<u32,crate::dispatch::ImportIdentity>,
    active_teb:Option<u32>,
    critical_sections:BTreeMap<u32,(u32,u32)>,
    command_lines:[u32;2],
    global_blocks:BTreeMap<u32,(u32,u32,u32,bool)>,
    local_blocks:BTreeMap<u32,(u32,u32,u32,bool)>,
    provider_modules:BTreeMap<u32,String>,
    provider_exports:BTreeMap<crate::dispatch::ImportIdentity,u32>,
    next_dynamic_id:u32,
    registry_keys:BTreeMap<(u32,String),BTreeMap<String,(u32,Vec<u8>)>>,
    registry_handles:BTreeMap<u32,(u32,String)>,
    events:BTreeMap<u32,(bool,bool)>,
    // Named objects are confined to this guest process, never host-global.
    mapping_objects:BTreeMap<u32,(Option<String>,u32,u32)>, // backing VA -> (name, size, view refs)
    mapping_handles:BTreeMap<u32,u32>, // handle -> backing VA
    semaphore_objects:BTreeMap<u32,(Option<String>,u32,u32)>, // object -> (name, count, maximum)
    semaphore_handles:BTreeMap<u32,u32>,
    guest_cwd:Vec<u8>,
    seh_search_active:bool,
    dialog_counts:BTreeMap<(String,String,u32),u32>,
    movie_sync:Option<MovieSync>,
    cooperative_threads:bool,
    threads:BTreeMap<u32,NativeThread>,
    next_thread_id:u32,
    fibers:BTreeMap<u32,Box<NativeFiber>>,
    main_context:*mut NativeFiberContext,
    main_teb:Option<u32>,
    active_selector:Option<u16>,
    last_worker:u32,
    #[cfg(feature="interactive")]
    frontend_image_verified:bool,
    #[cfg(feature="interactive")]
    frontend_seen_stack:Option<Vec<u32>>,
    #[cfg(feature="interactive")]
    window:Option<crate::live::Window>,
    #[cfg(feature="interactive")]
    next_window_pump:std::time::Instant,
}
include!("dispatch/startup.rs");
include!("dispatch/admission.rs");
include!("dispatch/com_seh.rs");
include!("dispatch/codec_registry_mapping.rs");
include!("dispatch/audio_movie.rs");
include!("dispatch/sync.rs");
include!("dispatch/boundary.rs");
