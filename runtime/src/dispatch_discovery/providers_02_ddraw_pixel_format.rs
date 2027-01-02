
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DdrawPixelFormat {
    pub flags: u32,
    pub bit_count: u32,
    pub red_mask: u32,
    pub green_mask: u32,
    pub blue_mask: u32,
    pub alpha_mask: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdrawSurface {
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u32,
    pub pixel_format: DdrawPixelFormat,
    pub caps: u32,
    pub caps2: u32,
    pub pixels: u32,
    pub locked: bool,
    pub lost: bool,
    pub attached: Vec<u32>,
    pub palette: u32,
    pub src_color_key: Option<u32>,
    pub dest_color_key: Option<u32>,
    pub is_primary: bool,
    pub dc_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdrawPalette {
    pub entries: Vec<u32>,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdrawClipper {
    pub flags: u32,
    pub window: u32,
    pub initialized: bool,
    pub clip_rect: Option<(i32, i32, i32, i32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DdrawSurfaceDc {
    hdc: u32,
    bitmap: u32,
    staging_pixels: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DdrawSurfaceInterface {
    base: u32,
    version: u8,
}

#[derive(Debug)]
pub struct DdrawState {
    pub display_width: u32,
    pub display_height: u32,
    pub display_bpp: u32,
    pub cooperative_level: u32,
    pub surfaces: BTreeMap<u32, DdrawSurface>,
    pub palettes: BTreeMap<u32, DdrawPalette>,
    pub clippers: BTreeMap<u32, DdrawClipper>,
    pub next_palette_handle: u32,
    pub primary: u32,
    // Completed non-self copies to the primary surface, not offscreen draws.
    pub primary_copies: u64,
    pub views: BTreeMap<u32, u32>,
    surface_interfaces: BTreeMap<u32, DdrawSurfaceInterface>,
    surface_owners: BTreeMap<u32, u32>,
    surface_allocations: BTreeMap<u32, (u32, u32)>,
    palette_allocations: BTreeMap<u32, u32>,
    surface_clippers: BTreeMap<u32, u32>,
    overlay_positions: BTreeMap<u32, (i32, i32)>,
    surface_dcs: BTreeMap<u32, DdrawSurfaceDc>,
    surface_page_locks: BTreeMap<u32, u32>,
    d3d_surface_pins: BTreeSet<u32>,
    deferred_surface_destruction: BTreeSet<u32>,
}

impl Default for DdrawState {
    fn default() -> Self {
        Self {
            display_width: 1024,
            display_height: 768,
            display_bpp: 16,
            cooperative_level: 0,
            surfaces: BTreeMap::new(),
            palettes: BTreeMap::new(),
            clippers: BTreeMap::new(),
            next_palette_handle: 0x7300_0000,
            primary: 0,
            primary_copies: 0,
            views: BTreeMap::new(),
            surface_interfaces: BTreeMap::new(),
            surface_owners: BTreeMap::new(),
            surface_allocations: BTreeMap::new(),
            palette_allocations: BTreeMap::new(),
            surface_clippers: BTreeMap::new(),
            overlay_positions: BTreeMap::new(),
            surface_dcs: BTreeMap::new(),
            surface_page_locks: BTreeMap::new(),
            d3d_surface_pins: BTreeSet::new(),
            deferred_surface_destruction: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DinputDevice {
    pub guid: [u8; 16],
    pub data_size: u32,
    pub buffer_size: u32,
    pub acquired: bool,
    pub cooperative_window: u32,
    pub cooperative_flags: u32,
    mouse_replay_step: usize,
    key_replay_step: usize,
    traced_poll: bool,
}

#[derive(Debug, Default)]
pub struct DinputState {
    interface_vtable: u32,
    device_vtable: u32,
    interfaces: BTreeSet<u32>,
    pub devices: BTreeMap<u32, DinputDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GdiDc {
    pub bitmap: u32,
    pub hwnd: u32,
    pub is_window_dc: bool,
    pub font: u32,
    pub text_color: u32,
    pub bk_color: u32,
    pub bk_mode: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GdiBitmap {
    pub width: i32,
    pub height: i32,
    pub bpp: u32,
    pub pixels: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GdiFont {
    pub height: i32,
    pub width: i32,
    pub weight: i32,
    pub italic: bool,
    pub charset: u8,
    pub facename: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GdiObject {
    Dc(GdiDc),
    Bitmap(GdiBitmap),
    Font(GdiFont),
    Brush(u32),
    Other,
}

#[derive(Debug, Default)]
pub struct GuestHeap {
    pub allocations: BTreeMap<u32, u32>,
}

/// Explicit state for one VirtualAlloc reservation. `committed_pages` holds
/// the page-aligned guest addresses currently committed inside the reserved
/// range; pages absent from the set are reserved-but-uncommitted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VirtualRegion {
    pub reserved_size: u32,
    pub committed_pages: BTreeSet<u32>,
}

pub struct CrtState {
    pub audio: audio::AudioState,
    pub avi: crate::avi::AviState,
    pub msvfw: crate::vfw::VfwState,
    #[cfg(feature = "d3d2-prototype")]
    pub d3d2: Option<crate::d3d2::GuestAdapter>,
    /// Main-thread COM apartment initialization reference count.
    pub com_init_count: u32,
    com_task_allocations: BTreeSet<u32>,
    /// Stable guest storage for MFC42's process-local base AFX_MODULE_STATE.
    pub mfc_base_module_state: Option<u32>,
    pub app_type: Option<CrtAppType>,
    pub user_math_error_handler: Option<u32>,
    /// x87 control word used by the observed MSVCRT _controlfp path.
    pub fp_control_word: u32,
    /// Main-thread dynamic TLS slots. None means the index is free.
    pub tls_slots: Vec<Option<u32>>,
    pub thread_id: u32,
    pub thread_handles: BTreeMap<u32, u32>,
    pub thread_tls: BTreeMap<(u32, usize), u32>,
    /// Synthetic KERNEL32 heap handles and the guest pointers allocated from each heap.
    pub heaps: BTreeMap<u32, GuestHeap>,
    pub next_heap_handle: u32,
    pub process_heap:Option<u32>,
    /// Reserved VirtualAlloc regions keyed by 64 KiB-aligned base address.
    pub virtual_allocations: BTreeMap<u32, VirtualRegion>,
    /// Guest environment blocks returned by GetEnvironmentStrings{A,W}.
    pub environment_blocks: BTreeMap<u32, u32>,
    /// Synthetic handles for STD_INPUT(-10), STD_OUTPUT(-11), STD_ERROR(-12).
    pub std_handles: [u32; 3],
    /// Multibyte code page selected by _setmbcp.
    pub mb_codepage: i32,
    /// Cleanup callbacks registered through _onexit.
    pub onexit_callbacks: Vec<u32>,
    pub registered_messages: BTreeMap<String, u32>,
    pub next_registered_message: u32,
    pub registered_clipboard_formats: BTreeMap<String, u32>,
    pub next_clipboard_format: u32,
    pub system_color_brushes: BTreeMap<u32, u32>,
    /// Synthetic opaque GDI/USER object handles (never host pointers).
    pub next_object_handle: u32,
    pub stock_gdi_objects: BTreeMap<i32, u32>,
    /// Guest module bases keyed by normalized lowercase basename.
    pub modules: BTreeMap<String, u32>,
    pub main_module_base: u32,
    pub module_file_names: BTreeMap<u32, String>,
    pub module_exports: BTreeMap<u32, BTreeMap<String, u32>>,
    pub error_mode: u32,
    pub last_error: u32,
    pub unhandled_exception_filter: u32,
    pub perf_counter: u64,
    /// Monotonic host-time origin used by the guest multimedia clock.
    pub time_origin: std::time::Instant,
    pub resource_handles: BTreeMap<u32, ResourceHandle>,
    pub next_resource_handle: u32,
    pub hooks: BTreeMap<u32, (u32, u32, u32, u32)>,
    pub window_classes: BTreeMap<String, WindowClass>,
    pub next_class_atom: u32,
    pub file_handles: BTreeMap<u32, OpenGuestFile>,
    pub find_handles: BTreeMap<u32, FindSearch>,
    pub window_proc: BTreeMap<u32, u32>,
    pub window_class: BTreeMap<u32, String>,
    pub window_long: BTreeMap<(u32, i32), u32>,
    pub window_menu: BTreeMap<u32, u32>,
    pub window_text: BTreeMap<u32, String>,
    pub(crate) window_button_checks: BTreeMap<u32,u32>,
    pub(crate) window_combo_items:BTreeMap<u32,Vec<String>>,
    owner_items:BTreeMap<u32,OwnerItems>,
    pub(crate) window_combo_selection:BTreeMap<u32,usize>,
    pub(crate) window_edit_selection:BTreeMap<u32,(usize,usize)>,
    hidden_dialogs: BTreeSet<u32>,
    pub(crate) modal_dialog: Option<ModalDialog>,
    modal_owners:Vec<ModalDialog>,
    modal_canvases: BTreeMap<u32, ModalCanvas>,
    dialog_static_bitmaps: BTreeMap<u32, ModalCanvas>,
    modal_invalid: BTreeMap<u32, ModalInvalid>,
    modal_paint_clips: BTreeMap<u32,(i32,i32,i32,i32)>,
    pub window_rect: BTreeMap<u32, (i32, i32, i32, i32)>,
    pub screensaver_active: bool,
    pub window_parent: BTreeMap<u32, u32>,
    pub window_id: BTreeMap<u32, u32>,
    pub window_style: BTreeMap<u32, u32>,
    pub window_enabled: BTreeMap<u32, bool>,
    pub window_minimized: BTreeMap<u32, bool>,
    pub focused_window: u32,
    pub foreground_window: u32,
    pub cursor_show_count: i32,
    pub paint_contexts: BTreeMap<u32, u32>,
    pub gdi_objects: BTreeMap<u32, GdiObject>,
    // Set only after the native launcher's retail hash and explicit mode checks.
    pub(crate) retail_ui_scale: u32,
    /// Currently selected brush handles, keyed by HDC.
    pub gdi_dc_brushes: BTreeMap<u32, u32>,
    pub defer_positions: BTreeMap<u32, Vec<(u32, i32, i32, i32, i32, u32)>>,
    pub menus: BTreeMap<u32, Menu>,
    pub next_menu_handle: u32,
    pub message_queue: VecDeque<GuestMessage>,
    pub message_time: u32,
    pub last_message_pos: (i32, i32),
    pub last_message_time: u32,
    pub quit_posted: bool,
    pub synthetic_messages_sent: bool,
    pub synthetic_input_sent: bool,
    /// True after an explicit RECOIL_INJECT_COMMAND test message has been queued.
    pub synthetic_command_sent: bool,
    injected_commands: VecDeque<InjectedCommand>,
    injected_commands_initialized: bool,
    injected_command_hwnd: Option<u32>,
    pub timers: BTreeMap<u32, u32>,
    pub timer_message_count: u32,
    pub ddraw: DdrawState,
    pub dinput: DinputState,
    #[cfg(feature = "interactive")]
    pub live: Option<crate::live::Input>,
    #[cfg(feature = "interactive")]
    pub live_exit_code: Option<u32>,
    pub current_cursor: u32,
    /// Synthetic desktop cursor position in screen coordinates.
    pub cursor_position: (i32, i32),
    pub window_visible: BTreeMap<u32, bool>,
    pub asset_root: Option<PathBuf>,
    pub strtok_cursor: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub id: u32,
    pub flags: u32,
    pub submenu: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub items: Vec<MenuItem>,
}

#[derive(Debug)]
pub struct OpenGuestFile {
    pub file: File,
    pub path: PathBuf,
    pub readable: bool,
    pub writable: bool,
    pub eof: bool,
    pub error: bool,
}

#[derive(Debug, Clone)]
pub struct FindEntry {
    pub name: String,
    pub attributes: u32,
    pub size: u64,
    pub modified_unix_seconds: i64,
    pub modified_nanos: u32,
}

#[derive(Debug, Clone)]
pub struct FindSearch {
    pub entries: Vec<FindEntry>,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowClass {
    pub atom: u32,
    pub wnd_proc: u32,
    pub instance: u32,
    pub cursor: u32,
    pub icon: u32,
    pub background: u32,
    pub style: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceHandle {
    pub module_base: u32,
    pub data_rva: u32,
    pub size: u32,
}

impl CrtState {
    pub fn ensure_process_heap(&mut self)->Option<u32>{
        if let Some(handle)=self.process_heap{return Some(handle);}
        let handle=self.next_heap_handle;
        self.next_heap_handle=handle.checked_add(4)?;
        self.heaps.insert(handle,GuestHeap::default());self.process_heap=Some(handle);Some(handle)
    }
}

impl Default for CrtState {
    fn default() -> Self {
        Self {
            audio: audio::AudioState::default(),
            avi: crate::avi::AviState::default(),
            msvfw: crate::vfw::VfwState::default(),
            #[cfg(feature = "d3d2-prototype")]
            d3d2: None,
            com_init_count: 0,
            com_task_allocations: BTreeSet::new(),
            mfc_base_module_state: None,
            app_type: None,
            user_math_error_handler: None,
            fp_control_word: 0x0009_001f,
            tls_slots: Vec::new(),
            thread_id: 1,
            thread_handles: BTreeMap::new(),
            thread_tls: BTreeMap::new(),
            heaps: BTreeMap::new(),
            next_heap_handle: 0x7400_0000,
            process_heap:None,
            virtual_allocations: BTreeMap::new(),
            environment_blocks: BTreeMap::new(),
            std_handles: [0x7f00_0010, 0x7f00_0014, 0x7f00_0018],
            mb_codepage: 0,
            onexit_callbacks: Vec::new(),
            registered_messages: BTreeMap::new(),
            next_registered_message: 0xc000,
            registered_clipboard_formats: BTreeMap::new(),
            next_clipboard_format: 0xc000,
            system_color_brushes: BTreeMap::new(),
            next_object_handle: 0x7000_0000,
            stock_gdi_objects: BTreeMap::new(),
            modules: BTreeMap::new(),
            main_module_base: 0,
            module_file_names: BTreeMap::new(),
            module_exports: BTreeMap::new(),
            error_mode: 0,
            last_error: 0,
            unhandled_exception_filter: 0,
            perf_counter: 0,
            time_origin: std::time::Instant::now(),
            resource_handles: BTreeMap::new(),
            next_resource_handle: 0x7100_0000,
            hooks: BTreeMap::new(),
            window_classes: BTreeMap::new(),
            next_class_atom: 0xc001,
            file_handles: BTreeMap::new(),
            find_handles: BTreeMap::new(),
            window_proc: BTreeMap::new(),
            window_class: BTreeMap::new(),
            window_long: BTreeMap::new(),
            window_menu: BTreeMap::new(),
            window_text: BTreeMap::new(),
            window_button_checks:BTreeMap::new(),
            window_combo_items:BTreeMap::new(),
            owner_items:BTreeMap::new(),
            window_combo_selection:BTreeMap::new(),
            window_edit_selection:BTreeMap::new(),
            hidden_dialogs:BTreeSet::new(),
            modal_dialog:None,
            modal_owners:Vec::new(),
            modal_canvases:BTreeMap::new(),
            dialog_static_bitmaps:BTreeMap::new(),
            modal_invalid:BTreeMap::new(),
            modal_paint_clips:BTreeMap::new(),
            window_rect: BTreeMap::new(),
            screensaver_active: true,
            window_parent: BTreeMap::new(),
            window_id: BTreeMap::new(),
            window_style: BTreeMap::new(),
            window_enabled: BTreeMap::new(),
            window_minimized: BTreeMap::new(),
            focused_window: 0,
            foreground_window: 0,
            cursor_show_count: 0,
            paint_contexts: BTreeMap::new(),
            gdi_objects: BTreeMap::new(),
            retail_ui_scale: 100,
            gdi_dc_brushes: BTreeMap::new(),
            defer_positions: BTreeMap::new(),
            menus: BTreeMap::new(),
            next_menu_handle: 0x7200_0000,
            message_queue: VecDeque::new(),
            message_time: 0,
            last_message_pos: (0, 0),
            last_message_time: 0,
            quit_posted: false,
            synthetic_messages_sent: false,
            synthetic_input_sent: false,
            synthetic_command_sent: false,
            injected_commands: VecDeque::new(),
            injected_commands_initialized: false,
            injected_command_hwnd: None,
            timers: BTreeMap::new(),
            timer_message_count: 0,
            ddraw: DdrawState::default(),
            dinput: DinputState::default(),
            #[cfg(feature = "interactive")]
            live: None,
            #[cfg(feature = "interactive")]
            live_exit_code: None,
            current_cursor: 0,
            cursor_position: (0, 0),
            window_visible: BTreeMap::new(),
            asset_root: None,
            strtok_cursor: 0,
        }
    }
}

const TLS_MINIMUM_AVAILABLE: usize = 1088;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCallFrame {
    pub return_address: u32,
    /// ECX at entry (used by thiscall member functions).
    pub ecx: u32,
    /// Guest address of argument 0 in the synthetic calling frame.
    pub argument_base: u32,
    /// Arguments in x86 stack order: argument 0 is [ESP+4] at callee entry.
    pub arguments: Vec<u32>,
}
