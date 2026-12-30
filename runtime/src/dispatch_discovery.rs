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

const MMSYSERR_BADDEVICEID: u32 = 2;
const MCIERR_INVALID_DEVICE_ID: u32 = 257;
const MCIERR_DEVICE_NOT_INSTALLED: u32 = 306;
const AVIERR_UNSUPPORTED: u32 = 0x8004_4065;
const AVIERR_BADFORMAT: u32 = 0x8004_4066;
const AVIERR_MEMORY: u32 = 0x8004_4067;
const AVIERR_BADPARAM: u32 = 0x8004_406a;
const AVIERR_BADSIZE: u32 = 0x8004_406b;
const AVIERR_BADHANDLE: u32 = 0x8004_406c;
const AVIERR_FILEOPEN: u32 = 0x8004_406f;
const ICERR_UNSUPPORTED: u32 = u32::MAX;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImportIdentity {
    pub module: String,
    pub symbol: ImportSymbol,
}

impl ImportIdentity {
    pub fn new(module: &str, symbol: ImportSymbol) -> Self {
        let basename = module.rsplit('/').next().unwrap_or(module);
        let module = if basename.rsplit_once('.').is_some() {
            basename.to_ascii_lowercase()
        } else {
            format!("{}.dll", basename.to_ascii_lowercase())
        };
        Self { module, symbol }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GuestFunctionAddress(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallingConvention {
    Cdecl { argument_count: usize },
    Stdcall { argument_count: usize },
}

impl CallingConvention {
    pub fn argument_count(self) -> usize {
        match self {
            CallingConvention::Cdecl { argument_count }
            | CallingConvention::Stdcall { argument_count } => argument_count,
        }
    }

    pub fn callee_pops_arguments(self) -> bool {
        matches!(self, CallingConvention::Stdcall { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CtypeKind {
    Print,
    Cntrl,
    Space,
    Blank,
    Graph,
    Alnum,
    Alpha,
    Digit,
    Xdigit,
    Lower,
    Upper,
    Punct,
    Ascii,
    ToLower,
    ToUpper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalProvider {
    CrtPurecall,
    CrtSetAppType,
    CrtGetFmode,
    CrtGetCommode,
    CrtSetUserMathErr,
    CrtControlFp,
    CrtInitTerm,
    CrtGetMainArgs,
    MfcGetModuleState,
    NativeGuest,
    UnimplementedTrap,
    KernelTlsAlloc,
    KernelTlsGetValue,
    KernelTlsSetValue,
    KernelTlsFree,
    KernelInitializeCriticalSection,
    KernelDeleteCriticalSection,
    KernelEnterCriticalSection,
    KernelLeaveCriticalSection,
    KernelGlobalAlloc,
    KernelGlobalFree,
    KernelGlobalLock,
    KernelGlobalUnlock,
    KernelGlobalSize,
    KernelGlobalHandle,
    KernelRaiseException,
    KernelHeapCreate,
    KernelHeapDestroy,
    KernelHeapAlloc,
    KernelHeapReAlloc,
    KernelHeapFree,
    KernelVirtualAlloc,
    KernelVirtualFree,
    KernelGetEnvironmentStrings,
    KernelGetEnvironmentStringsW,
    KernelFreeEnvironmentStringsA,
    KernelFreeEnvironmentStringsW,
    KernelGetACP,
    KernelWideCharToMultiByte,
    KernelMultiByteToWideChar,
    KernelGetStdHandle,
    KernelSetStdHandle,
    KernelGetFileType,
    KernelSetHandleCount,
    KernelGetStringTypeA,
    KernelGetStringTypeW,
    KernelLCMapStringA,
    KernelLCMapStringW,
    KernelLocalAlloc,
    KernelLocalFree,
    KernelLocalLock,
    KernelLocalUnlock,
    KernelLocalSize,
    KernelLocalReAlloc,
    KernelGlobalReAlloc,
    KernelGetVersion,
    KernelGetCPInfo,
    KernelGetOEMCP,
    KernelGetProcessVersion,
    KernelGetCurrentProcessId,
    KernelGetCurrentThreadId,
    KernelCreateThread,
    KernelResumeThread,
    KernelExitThread,
    KernelGetCurrentProcess,
    KernelGetCurrentThread,
    KernelLstrlenA,
    KernelGetStartupInfoA,
    KernelGetModuleHandleA,
    KernelSetErrorMode,
    KernelExitProcess,
    KernelGetModuleFileNameA,
    KernelGetSystemDirectoryA,
    KernelGetCurrentDirectoryA,
    KernelGetFullPathNameA,
    KernelGetCommandLineA,
    KernelGetCommandLineW,
    KernelGetTimeZoneInformation,
    KernelGetLocalTime,
    KernelGetSystemTime,
    KernelFileTimeToSystemTime,
    KernelFileTimeToLocalFileTime,
    KernelLocalFileTimeToFileTime,
    KernelSystemTimeToFileTime,
    KernelSetUnhandledExceptionFilter,
    KernelLstrcpynA,
    KernelLstrcatA,
    KernelLstrcmpiA,
    KernelFindResourceA,
    KernelLoadResource,
    KernelLockResource,
    KernelSizeofResource,
    KernelLoadLibraryA,
    KernelGetTempPathA,
    KernelOutputDebugStringA,
    KernelGetLastError,
    KernelSetLastError,
    KernelGetProcAddress,
    KernelFormatMessageA,
    KernelFreeLibrary,
    KernelGetLogicalDriveStringsA,
    KernelGetDriveTypeA,
    KernelGetVersionExA,
    KernelQueryPerformanceFrequency,
    KernelQueryPerformanceCounter,
    KernelGetThreadPriority,
    KernelSetThreadPriority,
    KernelGlobalMemoryStatus,
    KernelCreateFileA,
    KernelCreateDirectoryA,
    KernelReadFile,
    KernelWriteFile,
    KernelCloseHandle,
    KernelSetFilePointer,
    KernelGetFileSize,
    KernelFindFirstFileA,
    KernelFindNextFileA,
    KernelFindClose,
    KernelGetFileAttributesA,
    KernelInterlockedIncrement,
    KernelInterlockedDecrement,
    KernelInterlockedExchange,
    KernelInterlockedCompareExchange,
    KernelInterlockedExchangeAdd,
    KernelSleep,
    KernelIsBadPtr,
    KernelDisableThreadLibraryCalls,
    KernelGetTickCount,
    CrtFreopen,
    CrtFopen,
    CrtFclose,
    CrtFwrite,
    CrtFread,
    CrtFgets,
    CrtFputs,
    CrtFflush,
    CrtFprintf,
    CrtPrintf,
    CrtStrncpy,
    CrtSprintf,
    CrtStrncat,
    CrtStrnicmp,
    CrtStrtok,
    CrtStrncmp,
    CrtAtoi,
    CrtVsprintf,
    CrtStat,
    CrtAccess,
    CrtSplitpath,
    CrtStricmp,
    DdrawEnumerateA,
    DdrawCreate,
    DdrawMethod(u8),
    #[cfg(feature = "d3d2-prototype")]
    D3d2Method,
    DdrawSurfaceMethod(u8),
    DdrawClipperMethod(u8),
    DinputCreateA,
    DinputInterfaceMethod(u8),
    DinputDeviceMethod(u8),
    DsoundCreate,
    DsoundMethod(u8),
    DsoundBufferMethod(u8),
    WinmmTimeGetTime,
    WinmmAuxGetDevCapsA,
    WinmmAuxGetNumDevs,
    WinmmAuxGetVolume,
    WinmmAuxSetVolume,
    WinmmMciSendCommandA,
    WinmmMciGetErrorStringA,
    AvifilAviFileInit,
    AvifilAviFileExit,
    AvifilAviStreamOpenFromFileA,
    AvifilAviStreamRelease,
    AvifilAviStreamInfoA,
    AvifilAviStreamLength,
    AvifilAviStreamReadFormat,
    AvifilAviStreamRead,
    MsvfwICLocate,
    MsvfwICSendMessage,
    MsvfwICDecompress,
    MsvfwICClose,
    UserLoadStringA,
    UserCreateWindowExA,
    UserDefWindowProcA,
    UserGetParent,
    UserSetWindowLongA,
    UserGetWindowLongA,
    UserCallNextHookEx,
    UserCallWindowProcA,
    UserLoadMenuA,
    UserSetMenu,
    UserDrawMenuBar,
    UserRemoveMenu,
    UserGetSubMenu,
    UserCheckMenuItem,
    UserSetWindowTextA,
    UserPostMessageA,
    UserPeekMessageA,
    UserGetMessageA,
    UserTranslateMessage,
    UserDispatchMessageA,
    UserPostQuitMessage,
    UserWaitMessage,
    UserGetMessagePos,
    UserGetMessageTime,
    UserSendMessageA,
    UserInvalidateRect,
    UserSetTimer,
    UserKillTimer,
    UserGetDlgItem,
    UserGetDlgCtrlID,
    UserGetFocus,
    UserSetFocus,
    UserGetForegroundWindow,
    UserSetForegroundWindow,
    UserEnableWindow,
    UserIsWindowEnabled,
    UserShowCursor,
    UserGetLastActivePopup,
    UserIsIconic,
    UserDestroyWindow,
    UserGetDC,
    UserReleaseDC,
    UserGetSysColor,
    UserGetSysColorBrush,
    UserRegisterWindowMessageA,
    UserRegisterClipboardFormatA,
    UserClientToScreen,
    UserScreenToClient,
    UserIntersectRect,
    UserSetDlgItemTextA,
    UserGetDesktopWindow,
    UserGetActiveWindow,
    UserIsWindowVisible,
    UserGetWindowThreadProcessId,
    UserBeginPaint,
    UserEndPaint,
    DdrawPaletteMethod(u8),
    AdvapiRegOpenKeyExA,
    AdvapiGetUserNameA,
    AdvapiRegCloseKey,
    UserGetClientRect,
    UserGetWindowRect,
    UserBeginDeferWindowPos,
    UserDeferWindowPos,
    UserEndDeferWindowPos,
    UserGetTopWindow,
    UserGetWindow,
    UserSystemParametersInfoA,
    UserSetWindowPos,
    UserSetCursor,
    UserShowWindow,
    UserUpdateWindow,
    UserMessageBeep,
    UserMessageBoxA,
    UserWsprintfA,
    UserMessageBoxExA,
    UserSetWindowsHookExA,
    UserUnhookWindowsHookEx,
    UserFindWindowA,
    UserLoadIconA,
    UserLoadCursorA,
    UserGetSystemMetrics,
    UserGetClassInfoA,
    UserRegisterClassA,
    UserUnregisterClassA,
    UserSetRectEmpty,
    UserSetRect,
    UserCopyRect,
    UserOffsetRect,
    UserInflateRect,
    UserEqualRect,
    GdiLoadBitmapA,
    GdiCreateObject,
    GdiCreateSolidBrush,
    GdiSelectObject,
    GdiDeleteObject,
    GdiDeleteDC,
    GdiGetObjectA,
    UserGetCursorPos,
    UserSetCursorPos,
    CppLockitCtor,
    CppLockitDtor,
    CrtMemset,
    CrtMemcpy,
    CrtMemmove,
    CrtMemcmp,
    CrtStrlen,
    CrtStrcpy,
    CrtStrcmp,
    CrtEhProlog,
    CrtSetMbCp,
    CrtOnexit,
    CrtDllonexit,
    GdiGetStockObject,
    GdiCreateCompatibleDC,
    GdiCreateCompatibleBitmap,
    GdiCreateFont,
    GdiGetObject,
    GdiSelectObjectSemantic,
    GdiGetDeviceCaps,
    GdiGetSystemPaletteEntries,
    GdiBitBlt,
    GdiStretchBlt,
    GdiSetTextColor,
    GdiSetBkMode,
    GdiSetBkColor,
    GdiGetTextMetricsA,
    GdiGetTextExtentPoint32A,
    UserDrawTextA,
    CrtMalloc,
    CrtCalloc,
    CrtRealloc,
    CrtFree,
    CrtMsize,
    CrtCtype(CtypeKind),
    CrtStrdup,
    CrtMbsRchr,
    CrtMbsChr,
    CrtStrRchr,
    CrtStrChr,
    CrtMbsInc,
    OleCoInitialize,
    OleCoUninitialize,
    OleCoCreateInstanceUnregistered,
}

/// Guest-owned CRT data slots returned by the pointer accessors.
/// These are guest virtual addresses, never host pointers.
pub const CRT_FMODE_GUEST_ADDRESS: u32 = 0x7ffd_c000;
pub const CRT_COMMODE_GUEST_ADDRESS: u32 = 0x7ffd_c004;
pub const CRT_ADJUST_FDIV_GUEST_ADDRESS: u32 = 0x7ffd_c008;
pub const CRT_IOB_GUEST_ADDRESS: u32 = 0x7ffd_c400;
pub const CRT_ACMDLN_GUEST_ADDRESS: u32 = 0x7ffd_c020;
pub const CRT_CMDLINE_GUEST_ADDRESS: u32 = 0x7ffd_c100;
pub const CRT_WCMDLINE_GUEST_ADDRESS: u32 = 0x7ffd_c800;
pub const CRT_ARGV_GUEST_ADDRESS: u32 = 0x7ffd_c300;
pub const CRT_ENV_GUEST_ADDRESS: u32 = 0x7ffd_c320;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRegistration {
    pub address: GuestFunctionAddress,
    pub convention: CallingConvention,
    pub implementation: InternalProvider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrtAppType {
    Unknown,
    Console,
    Gui,
}

impl TryFrom<u32> for CrtAppType {
    type Error = DispatchError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::Console),
            2 => Ok(Self::Gui),
            other => Err(DispatchError::InvalidArgument {
                provider: "MSVCRT.dll!__set_app_type",
                argument: 0,
                value: other,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestMessage {
    pub hwnd: u32,
    pub message: u32,
    pub wparam: u32,
    pub lparam: u32,
    pub time: u32,
    pub pt_x: i32,
    pub pt_y: i32,
}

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
    #[cfg(feature = "d3d2-prototype")]
    pub d3d2: Option<crate::d3d2::GuestAdapter>,
    /// Main-thread COM apartment initialization reference count.
    pub com_init_count: u32,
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

impl Default for CrtState {
    fn default() -> Self {
        Self {
            audio: audio::AudioState::default(),
            avi: crate::avi::AviState::default(),
            #[cfg(feature = "d3d2-prototype")]
            d3d2: None,
            com_init_count: 0,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCall {
    pub target: u32,
    pub arguments: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCreation {
    pub hwnd: u32,
    pub create_struct: u32,
    pub hook_call: Option<GuestCall>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderReturn {
    Void,
    GuestPointer(u32),
    U32(u32),
    GuestCallSequence {
        calls: Vec<GuestCall>,
        final_eax: Option<u32>,
    },
    WindowCreation(WindowCreation),
    Thread(ThreadAction),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadAction {
    Create {
        stack_size: u32,
        entry: u32,
        parameter: u32,
        suspended: bool,
        id_out: u32,
    },
    Resume(u32),
    Exit(u32),
    Sleep(u32),
    EnterCriticalSection(u32),
    LeaveCriticalSection(u32),
    DeleteCriticalSection(u32),
}

fn standard_handle_index(identifier: u32) -> Option<usize> {
    match identifier as i32 {
        -10 => Some(0),
        -11 => Some(1),
        -12 => Some(2),
        _ => None,
    }
}

const VIRTUAL_PAGE_SIZE: u32 = 0x1000;
const VIRTUAL_ALLOCATION_GRANULARITY: u32 = 0x10000;

fn round_up_u32(value: u32, alignment: u32) -> Option<u32> {
    debug_assert!(alignment.is_power_of_two());
    value
        .checked_add(alignment.checked_sub(1)?)
        .map(|rounded| rounded & !(alignment - 1))
}

fn virtual_region_base_for_range(crt: &CrtState, address: u32, size: u32) -> Option<u32> {
    let end = address.checked_add(size)?;
    crt.virtual_allocations.iter().find_map(|(base, region)| {
        let reserved_end = base.checked_add(region.reserved_size)?;
        (address >= *base && end <= reserved_end).then_some(*base)
    })
}

fn io_u16(io: &dyn GuestIo, address: u32) -> Result<u16, DispatchError> {
    let bytes = io.read_bytes(address, 2).map_err(DispatchError::GuestIo)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn io_u32(io: &dyn GuestIo, address: u32) -> Result<u32, DispatchError> {
    let bytes = io.read_bytes(address, 4).map_err(DispatchError::GuestIo)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_guest_ascii(io: &dyn GuestIo, address: u32) -> Result<String, DispatchError> {
    let mut bytes = Vec::new();
    let mut cursor = address;
    loop {
        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
        if byte == 0 {
            break;
        }
        bytes.push(byte.to_ascii_lowercase());
        cursor = cursor
            .checked_add(1)
            .ok_or_else(|| DispatchError::GuestIo("guest string overflow".into()))?;
        if bytes.len() > 1024 {
            return Err(DispatchError::GuestIo("guest string too long".into()));
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Implements FindWindowA over the guest-owned USER32 window registry.
/// Only top-level windows participate; null class/title arguments are wildcards.
fn find_window_a(
    crt: &CrtState,
    io: &dyn GuestIo,
    class_pointer: u32,
    title_pointer: u32,
) -> Result<u32, DispatchError> {
    let class_name = if class_pointer == 0 {
        None
    } else if class_pointer < 0x1_0000 {
        match crt
            .window_classes
            .iter()
            .find(|(_, class)| class.atom == class_pointer)
        {
            Some((name, _)) => Some(name.clone()),
            None => return Ok(0),
        }
    } else {
        Some(read_guest_ascii(io, class_pointer)?)
    };
    let title = if title_pointer == 0 {
        None
    } else {
        Some(read_guest_ascii(io, title_pointer)?)
    };

    Ok(crt
        .window_proc
        .keys()
        .copied()
        .find(|hwnd| {
            // FindWindow searches top-level windows. An owned top-level
            // window may have an owner handle; only WS_CHILD excludes it.
            if crt.window_style.get(hwnd).copied().unwrap_or(0) & 0x4000_0000 != 0 {
                return false;
            }
            if let Some(expected) = &class_name {
                if !crt
                    .window_class
                    .get(hwnd)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
                {
                    return false;
                }
            }
            if let Some(expected) = &title {
                if !crt
                    .window_text
                    .get(hwnd)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
                {
                    return false;
                }
            }
            true
        })
        .unwrap_or(0))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ResourceKey {
    Id(u32),
    Name(String),
}

impl ResourceKey {
    fn from_guest(io: &dyn GuestIo, value: u32) -> Result<Self, DispatchError> {
        if value < 0x1_0000 {
            Ok(ResourceKey::Id(value))
        } else {
            Ok(ResourceKey::Name(read_guest_ascii(io, value)?))
        }
    }
}

fn resource_entry_matches(
    io: &dyn GuestIo,
    root_va: u32,
    name_field: u32,
    key: &ResourceKey,
) -> Result<bool, DispatchError> {
    let is_named = name_field & 0x8000_0000 != 0;
    match key {
        ResourceKey::Id(id) => Ok(!is_named && (name_field & 0xffff) == (*id & 0xffff)),
        ResourceKey::Name(expected) => {
            if !is_named {
                return Ok(false);
            }
            let name_offset = name_field & 0x7fff_ffff;
            let name_va = root_va
                .checked_add(name_offset)
                .ok_or_else(|| DispatchError::GuestIo("resource name VA overflow".into()))?;
            let length = io_u16(io, name_va)? as usize;
            if length > 512 {
                return Err(DispatchError::GuestIo("resource name too long".into()));
            }
            let bytes = io
                .read_bytes(
                    name_va
                        .checked_add(2)
                        .ok_or_else(|| DispatchError::GuestIo("resource name overflow".into()))?,
                    length * 2,
                )
                .map_err(DispatchError::GuestIo)?;
            let mut decoded = String::new();
            for pair in bytes.chunks_exact(2) {
                let unit = u16::from_le_bytes([pair[0], pair[1]]);
                if unit > 0x7f {
                    return Ok(false);
                }
                decoded.push((unit as u8).to_ascii_lowercase() as char);
            }
            Ok(decoded == *expected)
        }
    }
}

fn find_resource_directory_entry(
    io: &dyn GuestIo,
    root_va: u32,
    directory_va: u32,
    key: &ResourceKey,
) -> Result<Option<u32>, DispatchError> {
    let header = io
        .read_bytes(directory_va, 16)
        .map_err(DispatchError::GuestIo)?;
    let named = u16::from_le_bytes([header[12], header[13]]) as usize;
    let id_entries = u16::from_le_bytes([header[14], header[15]]) as usize;
    let total = named
        .checked_add(id_entries)
        .ok_or_else(|| DispatchError::GuestIo("resource entry count overflow".into()))?;
    if total > 65536 {
        return Err(DispatchError::GuestIo(
            "resource directory too large".into(),
        ));
    }
    for index in 0..total {
        let entry_va = directory_va
            .checked_add(16)
            .and_then(|value| value.checked_add((index * 8) as u32))
            .ok_or_else(|| DispatchError::GuestIo("resource entry address overflow".into()))?;
        let name_field = io_u32(io, entry_va)?;
        if resource_entry_matches(io, root_va, name_field, key)? {
            return Ok(Some(io_u32(
                io,
                entry_va
                    .checked_add(4)
                    .ok_or_else(|| DispatchError::GuestIo("resource entry overflow".into()))?,
            )?));
        }
    }
    Ok(None)
}

fn first_resource_leaf(
    io: &dyn GuestIo,
    root_va: u32,
    directory_va: u32,
    depth: u32,
) -> Result<Option<u32>, DispatchError> {
    if depth > 4 {
        return Err(DispatchError::GuestIo("resource tree too deep".into()));
    }
    let header = io
        .read_bytes(directory_va, 16)
        .map_err(DispatchError::GuestIo)?;
    let named = u16::from_le_bytes([header[12], header[13]]) as usize;
    let id_entries = u16::from_le_bytes([header[14], header[15]]) as usize;
    if named + id_entries == 0 {
        return Ok(None);
    }
    let offset_field = io_u32(
        io,
        directory_va
            .checked_add(16 + 4)
            .ok_or_else(|| DispatchError::GuestIo("resource entry overflow".into()))?,
    )?;
    if offset_field & 0x8000_0000 != 0 {
        let child = root_va
            .checked_add(offset_field & 0x7fff_ffff)
            .ok_or_else(|| DispatchError::GuestIo("resource child overflow".into()))?;
        first_resource_leaf(io, root_va, child, depth + 1)
    } else {
        Ok(Some(root_va.checked_add(offset_field).ok_or_else(
            || DispatchError::GuestIo("resource leaf overflow".into()),
        )?))
    }
}

fn find_pe_resource(
    io: &dyn GuestIo,
    module_base: u32,
    resource_type: &ResourceKey,
    resource_name: &ResourceKey,
) -> Result<Option<(u32, u32)>, DispatchError> {
    let pe_offset = io_u32(
        io,
        module_base
            .checked_add(0x3c)
            .ok_or_else(|| DispatchError::GuestIo("module base overflow".into()))?,
    )?;
    let optional = pe_offset
        .checked_add(module_base)
        .and_then(|value| value.checked_add(24))
        .ok_or_else(|| DispatchError::GuestIo("optional header overflow".into()))?;
    let magic = io_u16(io, optional)?;
    if magic != 0x10b {
        return Ok(None);
    }
    let resource_dir = optional
        .checked_add(96 + 2 * 8)
        .ok_or_else(|| DispatchError::GuestIo("data directory overflow".into()))?;
    let resource_rva = io_u32(io, resource_dir)?;
    if resource_rva == 0 {
        return Ok(None);
    }
    let root_va = module_base
        .checked_add(resource_rva)
        .ok_or_else(|| DispatchError::GuestIo("resource root overflow".into()))?;
    let Some(type_offset) = find_resource_directory_entry(io, root_va, root_va, resource_type)?
    else {
        return Ok(None);
    };
    if type_offset & 0x8000_0000 == 0 {
        return Ok(None);
    }
    let type_dir = root_va
        .checked_add(type_offset & 0x7fff_ffff)
        .ok_or_else(|| DispatchError::GuestIo("resource type overflow".into()))?;
    let Some(name_offset) = find_resource_directory_entry(io, root_va, type_dir, resource_name)?
    else {
        return Ok(None);
    };
    let name_dir = if name_offset & 0x8000_0000 != 0 {
        root_va
            .checked_add(name_offset & 0x7fff_ffff)
            .ok_or_else(|| DispatchError::GuestIo("resource name dir overflow".into()))?
    } else {
        root_va
            .checked_add(name_offset)
            .ok_or_else(|| DispatchError::GuestIo("resource leaf overflow".into()))?
    };
    let data_entry_va = if name_offset & 0x8000_0000 == 0 {
        name_dir
    } else {
        match first_resource_leaf(io, root_va, name_dir, 0)? {
            Some(value) => value,
            None => return Ok(None),
        }
    };
    let data_rva = io_u32(io, data_entry_va)?;
    let size = io_u32(
        io,
        data_entry_va
            .checked_add(4)
            .ok_or_else(|| DispatchError::GuestIo("resource data entry overflow".into()))?,
    )?;
    Ok(Some((data_rva, size)))
}

/// Narrow guest-memory interface exposed to runtime providers. Providers never
/// receive host pointers; all addresses are guest virtual addresses and are
/// checked by the CPU's unified memory accessors.
pub trait GuestIo {
    fn read_u32(&self, address: u32) -> Result<u32, String>;
    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String>;
    /// Publish an interpreter provider identity as a callable guest pointer.
    /// The interpreter uses synthetic addresses unchanged; native adapters
    /// must translate them to executable ABI thunks before publication.
    fn write_provider_pointer(&mut self, address: u32, provider: u32) -> Result<(), String> {
        self.write_u32(address, provider)
    }
    fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String>;
    fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String>;
    /// Synchronous read view; adapters without stable contiguous mappings retain
    /// the checked owned-copy implementation. Never retain across guest execution.
    fn read_bytes_view(&self, address: u32, length: usize) -> Result<std::borrow::Cow<'_, [u8]>, String> {
        self.read_bytes(address, length).map(std::borrow::Cow::Owned)
    }
    /// Checked read/modify/write for a synchronous, non-reentrant operation.
    /// The operation must validate its layout before changing any byte.
    fn update_bytes(&mut self, address: u32, length: usize,
        update: &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String> {
        let mut bytes = self.read_bytes(address, length)?;
        update(&mut bytes)?;
        self.write_bytes(address, &bytes)
    }
    /// Copy non-overlapping rows. Default adapters preserve checked row-by-row
    /// access; native can preflight the contiguous surface spans and avoid allocations.
    fn copy_rows(&mut self,source:u32,destination:u32,source_pitch:usize,destination_pitch:usize,row_bytes:usize,rows:usize)->Result<(),String>{
        for y in 0..rows {
            let address=|base:u32,pitch:usize| y.checked_mul(pitch).and_then(|n|u32::try_from(n).ok())
                .and_then(|n|base.checked_add(n)).ok_or("row copy address overflow");
            let bytes=self.read_bytes(address(source,source_pitch)?,row_bytes)?;
            self.write_bytes(address(destination,destination_pitch)?,&bytes)?;
        }
        Ok(())
    }
    fn allocate(&mut self, size: u32) -> Result<u32, String>;
    fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String>;
    fn free(&mut self, address: u32) -> Result<(), String>;
    fn resize_allocation_in_place(&mut self, _address: u32, _size: u32) -> Result<bool, String> {
        Ok(false)
    }
    fn allocation_size(&self, address: u32) -> Result<u32, String>;
}

const MF_POPUP: u32 = 0x10;
const MF_CHECKED: u32 = 0x8;
const MF_END: u32 = 0x80;
const MF_BYPOSITION: u32 = 0x400;

fn parse_menu_level(
    io: &dyn GuestIo,
    cursor: &mut u32,
    end: u32,
    menus: &mut BTreeMap<u32, Menu>,
    next_handle: &mut u32,
    depth: u32,
) -> Result<Vec<MenuItem>, DispatchError> {
    if depth > 16 {
        return Err(DispatchError::GuestIo(
            "menu template nesting too deep".into(),
        ));
    }
    let mut items = Vec::new();
    while *cursor < end {
        if items.len() > 4096 {
            return Err(DispatchError::GuestIo("menu template too large".into()));
        }
        let flags = u32::from(io_u16(io, *cursor)?);
        let encoded_id_or_first_char = u32::from(io_u16(
            io,
            cursor
                .checked_add(2)
                .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?,
        )?);
        *cursor = cursor
            .checked_add(4)
            .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?;
        let is_popup = flags & MF_POPUP != 0;
        // In the classic MENU resource format, popup items have no command ID:
        // the second WORD is the first UTF-16 character of the popup label.
        let id = if is_popup {
            u32::MAX
        } else {
            encoded_id_or_first_char
        };
        let mut text = String::new();
        if is_popup {
            let first = encoded_id_or_first_char as u16;
            text.push(if first <= 0x7f {
                first as u8 as char
            } else {
                '?'
            });
        }
        loop {
            if *cursor + 1 >= end {
                return Err(DispatchError::GuestIo("unterminated menu string".into()));
            }
            let unit = io_u16(io, *cursor)?;
            *cursor = cursor
                .checked_add(2)
                .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?;
            if unit == 0 {
                break;
            }
            let ch = if unit <= 0x7f {
                unit as u8 as char
            } else {
                '?'
            };
            text.push(ch);
            if text.len() > 512 {
                return Err(DispatchError::GuestIo("menu string too long".into()));
            }
        }
        let submenu = if flags & MF_POPUP != 0 {
            let children = parse_menu_level(io, cursor, end, menus, next_handle, depth + 1)?;
            let handle = *next_handle;
            *next_handle = next_handle
                .checked_add(4)
                .ok_or_else(|| DispatchError::GuestIo("menu handle overflow".into()))?;
            menus.insert(handle, Menu { items: children });
            Some(handle)
        } else {
            None
        };
        items.push(MenuItem {
            id,
            flags: flags & !(MF_POPUP | MF_END),
            submenu,
            text,
        });
        if flags & MF_END != 0 {
            break;
        }
    }
    Ok(items)
}

fn read_guest_string_raw(io: &dyn GuestIo, address: u32) -> Result<String, DispatchError> {
    Ok(String::from_utf8_lossy(&read_guest_c_string_bytes(io, address)?).into_owned())
}

// MESSAGE_RESOURCE_DATA offsets and lengths are confined to the resource
// directory's reported size, including entries preceding the desired ID.
fn read_message_table_entry(io:&dyn GuestIo,data:u32,size:u32,id:u32)
    ->Result<Option<Vec<u8>>,DispatchError>{
    let invalid=||DispatchError::GuestIo("invalid message resource bounds".into());
    let addr=|offset:u32,length:u32|->Result<u32,DispatchError>{
        if offset.checked_add(length).is_none_or(|end|end>size){return Err(invalid());}
        let p=data.checked_add(offset).ok_or_else(invalid)?;
        p.checked_add(length).ok_or_else(invalid)?;
        Ok(p)
    };
    let count=io_u32(io,addr(0,4)?)?;
    if count>65536{return Err(invalid());}
    let table_end=4+count*12;
    addr(0,table_end)?;
    for index in 0..count{
        let block=addr(4+index*12,12)?;
        let low=io_u32(io,block)?;
        let high=io_u32(io,block+4)?;
        if low>high{return Err(invalid());}
        if id<low || id>high{continue;}
        let mut offset=io_u32(io,block+8)?;
        if offset<table_end{return Err(invalid());}
        for current in low..=id{
            let entry=addr(offset,4)?;
            let length=u32::from(io_u16(io,entry)?);
            let flags=io_u16(io,entry+2)?;
            if length<4{return Err(invalid());}
            addr(offset,length)?;
            if current==id{
                let bytes=io.read_bytes(entry+4,(length-4) as usize).map_err(DispatchError::GuestIo)?;
                if bytes.len()!=(length-4) as usize{return Err(invalid());}
                let text=if flags&1!=0{
                    if bytes.len()%2!=0{return Err(invalid());}
                    bytes.chunks_exact(2).map(|p|u16::from_le_bytes([p[0],p[1]]))
                        .take_while(|&u|u!=0).map(|u|if u<=0x7f{u as u8}else{b'?'}).collect()
                }else{bytes.into_iter().take_while(|&b|b!=0).collect()};
                return Ok(Some(text));
            }
            offset=offset.checked_add(length).ok_or_else(invalid)?;
        }
    }
    Ok(None)
}

fn format_message_inserts(
    text: &[u8], flags: u32,
    mut insert: impl FnMut(u32, &[u8]) -> Result<Vec<u8>, DispatchError>,
) -> Result<Vec<u8>, DispatchError> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if text[i] != b'%' || i + 1 == text.len() {
            out.push(text[i]); i += 1; continue;
        }
        let start = i;
        i += 1;
        match text[i] {
            b'%' => { out.push(b'%'); i += 1; }
            b'n' => { out.extend_from_slice(b"\r\n"); i += 1; }
            b'r' => { out.push(b'\r'); i += 1; }
            b't' => { out.push(b'\t'); i += 1; }
            b'0' => break,
            b'1'..=b'9' => {
                let mut index = u32::from(text[i] - b'0');
                i += 1;
                if i < text.len() && text[i].is_ascii_digit() {
                    index = index * 10 + u32::from(text[i] - b'0'); i += 1;
                }
                let mut spec = &text[0..0];
                if i < text.len() && text[i] == b'!' {
                    let begin = i + 1;
                    let Some(end) = text[begin..].iter().position(|&b| b == b'!') else {
                        return Err(DispatchError::GuestIo("unterminated FormatMessage insert".into()));
                    };
                    spec = &text[begin..begin + end]; i = begin + end + 1;
                }
                if flags & 0x200 != 0 { out.extend_from_slice(&text[start..i]); }
                else { out.extend(insert(index, spec)?); }
            }
            _ => { out.push(text[i]); i += 1; }
        }
    }
    Ok(out)
}

// FORMAT_MESSAGE_ALLOCATE_BUFFER's nSize is the minimum allocation in
// characters, not the number of bytes in the formatted message. Retail's
// message lookup (including briefing message 0x110) requests 256 even for
// short messages, then copies and LocalFree's the returned guest buffer.
fn publish_format_message_buffer(io:&mut dyn GuestIo,buffer_out:u32,min_size:usize,bytes:&[u8])
    ->Result<(),DispatchError>{
    let length=bytes.len().checked_add(1).ok_or_else(||DispatchError::GuestIo("message size overflow".into()))?;
    let capacity=u32::try_from(length.max(min_size)).map_err(|_|DispatchError::GuestIo("message allocation size overflow".into()))?;
    if buffer_out==0{return Err(DispatchError::GuestIo("null FormatMessage output pointer".into()));}
    // Preflight the output address; release a new allocation if either
    // guest write fails. Never expose a pointer to an unterminated string.
    io.read_u32(buffer_out).map_err(DispatchError::GuestIo)?;
    let allocated=io.allocate(capacity).map_err(DispatchError::GuestIo)?;
    let mut terminated=bytes.to_vec();
    terminated.push(0);
    if let Err(e)=io.write_bytes(allocated,&terminated).and_then(|_|io.write_u32(buffer_out,allocated)){
        let _=io.free(allocated);
        return Err(DispatchError::GuestIo(e));
    }
    Ok(())
}

fn format_message_number(value: u32, spec: &[u8]) -> Result<Vec<u8>, DispatchError> {
    let Some((&kind, prefix)) = spec.split_last() else { return Ok(Vec::new()); };
    let left = prefix.contains(&b'-');
    let zero = prefix.first() == Some(&b'0') && !left;
    let width = prefix.iter().filter(|b| b.is_ascii_digit()).fold(0usize, |n, b| (n * 10 + usize::from(*b - b'0')).min(1024));
    let mut result = match kind {
        b'd' | b'i' => (value as i32).to_string(),
        b'u' => value.to_string(),
        b'x' => format!("{value:x}"),
        b'X' => format!("{value:X}"),
        b'o' => format!("{value:o}"),
        b'c' => return Ok(vec![value as u8]),
        _ => return Err(DispatchError::GuestIo("unsupported FormatMessage insert format".into())),
    };
    if matches!(kind, b'd' | b'i') && value as i32 >= 0 {
        if prefix.contains(&b'+') { result.insert(0, '+'); }
        else if prefix.contains(&b' ') { result.insert(0, ' '); }
    }
    let pad = width.saturating_sub(result.len());
    if left { result.push_str(&" ".repeat(pad)); }
    else if zero && (result.starts_with('-') || result.starts_with('+') || result.starts_with(' ')) {
        result.insert_str(1, &"0".repeat(pad));
    } else { result.insert_str(0, &if zero { "0".repeat(pad) } else { " ".repeat(pad) }); }
    Ok(result.into_bytes())
}

#[test]
fn format_message_retail_insert_templates() {
    let render = |text: &[u8]| format_message_inserts(text, 0x900, |index, spec| {
        if spec.is_empty() { Ok(b"Shells".to_vec()) }
        else { format_message_number(if index == 1 { 30 } else { 2 }, spec) }
    }).unwrap();
    assert_eq!(render(b"1 Round Of %1\r\n"), b"1 Round Of Shells\r\n");
    assert_eq!(render(b"%1!d! Rounds Of %2\r\n"), b"30 Rounds Of Shells\r\n");
    assert_eq!(render(b"MISSION %1!d!"), b"MISSION 30");
    assert_eq!(render(b"%2!02d!%n%%%0ignored"), b"02\r\n%");
    assert_eq!(format_message_inserts(b"%1!d!", 0x200, |_, _| panic!("ignored insert")).unwrap(), b"%1!d!");
}

fn read_guest_c_string_bytes(io: &dyn GuestIo, address: u32) -> Result<Vec<u8>, DispatchError> {
    let mut bytes = Vec::new();
    let mut cursor = address;
    loop {
        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
        if byte == 0 {
            break;
        }
        bytes.push(byte);
        cursor = cursor
            .checked_add(1)
            .ok_or_else(|| DispatchError::GuestIo("guest string overflow".into()))?;
        if bytes.len() > 4096 {
            return Err(DispatchError::GuestIo("guest string too long".into()));
        }
    }
    Ok(bytes)
}

fn utf16_units_to_scalars(units: &[u16]) -> Vec<Option<u32>> {
    let mut scalars = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        if (0xd800..=0xdbff).contains(&unit)
            && index + 1 < units.len()
            && (0xdc00..=0xdfff).contains(&units[index + 1])
        {
            let high = u32::from(unit - 0xd800);
            let low = u32::from(units[index + 1] - 0xdc00);
            scalars.push(Some(0x1_0000 + (high << 10) + low));
            index += 2;
        } else if (0xd800..=0xdfff).contains(&unit) {
            scalars.push(None);
            index += 1;
        } else {
            scalars.push(Some(u32::from(unit)));
            index += 1;
        }
    }
    scalars
}

fn read_wide_input(io: &dyn GuestIo, address: u32, count: i32) -> Result<Vec<u16>, DispatchError> {
    let bytes = if count == -1 {
        let mut bytes = Vec::new();
        let mut cursor = address;
        loop {
            let unit = io.read_bytes(cursor, 2).map_err(DispatchError::GuestIo)?;
            bytes.extend_from_slice(&unit);
            cursor = cursor
                .checked_add(2)
                .ok_or_else(|| DispatchError::GuestIo("wide string overflow".into()))?;
            if unit == [0, 0] {
                break;
            }
            if bytes.len() > 8 * 1024 * 1024 {
                return Err(DispatchError::GuestIo("wide string too long".into()));
            }
        }
        bytes
    } else {
        let count = usize::try_from(count)
            .map_err(|_| DispatchError::GuestIo("invalid wide character count".into()))?;
        let length = count
            .checked_mul(2)
            .ok_or_else(|| DispatchError::GuestIo("wide string size overflow".into()))?;
        if length > 8 * 1024 * 1024 {
            return Err(DispatchError::GuestIo("wide string too long".into()));
        }
        io.read_bytes(address, length)
            .map_err(DispatchError::GuestIo)?
    };
    if bytes.len() % 2 != 0 {
        return Err(DispatchError::GuestIo(
            "wide character buffer has odd length".into(),
        ));
    }
    Ok(bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect())
}

fn ctype1_bits(ch: Option<char>) -> u16 {
    let Some(ch) = ch else {
        return 0;
    };
    let mut bits = 0x0200u16; // C1_DEFINED
    if ch.is_uppercase() {
        bits |= 0x0001; // C1_UPPER
    }
    if ch.is_lowercase() {
        bits |= 0x0002; // C1_LOWER
    }
    if ch.is_numeric() {
        bits |= 0x0004; // C1_DIGIT
    }
    if ch.is_whitespace() {
        bits |= 0x0008; // C1_SPACE
    }
    if !ch.is_control() && !ch.is_whitespace() && !ch.is_alphanumeric() {
        bits |= 0x0010; // C1_PUNCT
    }
    if ch.is_control() {
        bits |= 0x0020; // C1_CNTRL
    }
    if matches!(ch, ' ' | '\t') {
        bits |= 0x0040; // C1_BLANK
    }
    if ch.is_ascii_hexdigit() {
        bits |= 0x0080; // C1_XDIGIT
    }
    if ch.is_alphabetic() {
        bits |= 0x0100; // C1_ALPHA
    }
    bits
}

/// Deliberately narrow bootstrap NLS subset: CP_ACP/CP_THREAD_ACP map to
/// Windows-1252, CP_OEMCP maps to CP437, and UTF-8 (65001) is accepted. Other
/// code pages fail closed instead of pretending to convert.
fn resolve_bootstrap_code_page(code_page: u32) -> Option<u32> {
    match code_page {
        0 | 3 | 1252 => Some(1252),
        1 | 437 => Some(437),
        65001 => Some(65001),
        _ => None,
    }
}

// CP1252 high-byte mapping (0x80..=0x9f). The five undefined bytes retain
// their C1 code point so byte<->UTF-16 round trips stay one-to-one.
const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

// CP437 high-byte mapping (0x80..=0xff).
const CP437_HIGH: [u16; 128] = [
    0x00C7, 0x00FC, 0x00E9, 0x00E2, 0x00E4, 0x00E0, 0x00E5, 0x00E7, 0x00EA, 0x00EB, 0x00E8, 0x00EF,
    0x00EE, 0x00EC, 0x00C4, 0x00C5, 0x00C9, 0x00E6, 0x00C6, 0x00F4, 0x00F6, 0x00F2, 0x00FB, 0x00F9,
    0x00FF, 0x00D6, 0x00DC, 0x00A2, 0x00A3, 0x00A5, 0x20A7, 0x0192, 0x00E1, 0x00ED, 0x00F3, 0x00FA,
    0x00F1, 0x00D1, 0x00AA, 0x00BA, 0x00BF, 0x2310, 0x00AC, 0x00BD, 0x00BC, 0x00A1, 0x00AB, 0x00BB,
    0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0x2561, 0x2562, 0x2556, 0x2555, 0x2563, 0x2551, 0x2557,
    0x255D, 0x255C, 0x255B, 0x2510, 0x2514, 0x2534, 0x252C, 0x251C, 0x2500, 0x253C, 0x255E, 0x255F,
    0x255A, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256C, 0x2567, 0x2568, 0x2564, 0x2565, 0x2559,
    0x2558, 0x2552, 0x2553, 0x256B, 0x256A, 0x2518, 0x250C, 0x2588, 0x2584, 0x258C, 0x2590, 0x2580,
    0x03B1, 0x00DF, 0x0393, 0x03C0, 0x03A3, 0x03C3, 0x00B5, 0x03C4, 0x03A6, 0x0398, 0x03A9, 0x03B4,
    0x221E, 0x03C6, 0x03B5, 0x2229, 0x2261, 0x00B1, 0x2265, 0x2264, 0x2320, 0x2321, 0x00F7, 0x2248,
    0x00B0, 0x2219, 0x00B7, 0x221A, 0x207F, 0x00B2, 0x25A0, 0x00A0,
];

fn decode_bootstrap_ansi(byte: u8, code_page: u32) -> Option<char> {
    let scalar = match code_page {
        1252 => match byte {
            0x80..=0x9f => u32::from(CP1252_HIGH[usize::from(byte - 0x80)]),
            _ => u32::from(byte),
        },
        437 => match byte {
            0x80..=0xff => u32::from(CP437_HIGH[usize::from(byte - 0x80)]),
            _ => u32::from(byte),
        },
        _ => return None,
    };
    char::from_u32(scalar)
}

fn encode_scalar_to_ansi(scalar: u32, code_page: u32) -> Option<Vec<u8>> {
    match code_page {
        65001 => {
            let ch = char::from_u32(scalar)?;
            let mut buf = [0u8; 4];
            let encoded = ch.encode_utf8(&mut buf);
            Some(encoded.as_bytes().to_vec())
        }
        1252 => {
            if scalar <= 0x7f || (0xa0..=0xff).contains(&scalar) {
                return Some(vec![scalar as u8]);
            }
            let scalar = u16::try_from(scalar).ok()?;
            CP1252_HIGH
                .iter()
                .position(|mapped| *mapped == scalar)
                .map(|index| vec![0x80 + index as u8])
        }
        437 => {
            if scalar <= 0x7f {
                return Some(vec![scalar as u8]);
            }
            let scalar = u16::try_from(scalar).ok()?;
            CP437_HIGH
                .iter()
                .position(|mapped| *mapped == scalar)
                .map(|index| vec![0x80 + index as u8])
        }
        _ => None,
    }
}

pub(crate) fn full_guest_path(path: &[u8], directory: &[u8]) -> Option<Vec<u8>> {
    let mut path = path.to_vec();
    for byte in &mut path {
        if *byte == b'/' {
            *byte = b'\\';
        }
    }
    if path.is_empty() {
        return None;
    }
    let drive = |bytes: &[u8]| {
        (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
            .then(|| bytes[0].to_ascii_uppercase())
    };
    let current_drive = drive(directory)?;
    let mut full;
    let mut tail = path.as_slice();
    if let Some(unc) = tail.strip_prefix(b"\\\\") {
        let mut components = unc.splitn(3, |&byte| byte == b'\\');
        let server = components.next()?;
        let share = components.next()?;
        if server.is_empty() || share.is_empty() || matches!(server, b"?" | b".") {
            return None;
        }
        full = b"\\\\".to_vec();
        full.extend_from_slice(server);
        full.push(b'\\');
        full.extend_from_slice(share);
        full.push(b'\\');
        tail = components.next().unwrap_or_default();
    } else {
        let explicit_drive = drive(tail);
        let selected_drive = explicit_drive.unwrap_or(current_drive);
        if explicit_drive.is_some() {
            tail = &tail[2..];
        }
        full = vec![selected_drive, b':', b'\\'];
        if !tail.starts_with(b"\\") && selected_drive == current_drive {
            full.extend(directory.get(3..).unwrap_or_default().iter().map(|&byte| {
                if byte == b'/' {
                    b'\\'
                } else {
                    byte
                }
            }));
            if !full.ends_with(b"\\") {
                full.push(b'\\');
            }
        }
    }
    let root_end = if full.starts_with(b"\\\\") {
        full.len()
    } else {
        3
    };
    for component in tail.split(|&byte| byte == b'\\') {
        match component {
            b"" | b"." => {}
            b".." => {
                if full.len() > root_end {
                    full.truncate(full.len() - usize::from(full.ends_with(b"\\")));
                    let separator = full.iter().rposition(|&byte| byte == b'\\')?;
                    full.truncate((separator + 1).max(root_end));
                }
            }
            name => {
                if !full.ends_with(b"\\") {
                    full.push(b'\\');
                }
                full.extend_from_slice(name);
            }
        }
    }
    if path.ends_with(b"\\") && !full.ends_with(b"\\") {
        full.push(b'\\');
    } else if !path.ends_with(b"\\") && full.len() > root_end && full.ends_with(b"\\") {
        full.pop();
    }
    Some(full)
}

// Path syntax resolution is independent of filesystem access authorization.
// The native bridge uses this same ABI implementation with its process CWD.
pub(crate) fn guest_full_path_name_a(
    io: &mut dyn GuestIo,
    last_error: &mut u32,
    arguments: &[u32],
    directory: &[u8],
) -> Result<ProviderReturn, DispatchError> {
    let [input, capacity, output, file_part]: [u32; 4] = arguments
        .try_into()
        .expect("GetFullPathNameA ABI");
    if input == 0 {
        *last_error = 87;
        return Ok(ProviderReturn::U32(0));
    }
    let path = read_guest_c_string_bytes(io, input)?;
    let Some(mut full) = full_guest_path(&path, directory) else {
        *last_error = 123;
        return Ok(ProviderReturn::U32(0));
    };
    let len = full.len() as u32;
    if capacity <= len {
        return Ok(ProviderReturn::U32(len + 1));
    }
    if output == 0 {
        *last_error = 87;
        return Ok(ProviderReturn::U32(0));
    }
    let part = if full.ends_with(b"\\") {
        0
    } else {
        let offset = full.iter().rposition(|&byte| byte == b'\\').unwrap() + 1;
        output.checked_add(offset as u32).ok_or_else(|| {
            DispatchError::GuestIo("full path file-part pointer overflow".into())
        })?
    };
    if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
        eprintln!(
            "KERNEL_FULL_PATH input={:?} full={:?}",
            String::from_utf8_lossy(&path),
            String::from_utf8_lossy(&full)
        );
    }
    full.push(0);
    io.write_bytes(output, &full)
        .map_err(DispatchError::GuestIo)?;
    if file_part != 0 {
        io.write_u32(file_part, part)
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(ProviderReturn::U32(len))
}

fn guest_relative_path(path: &str) -> Option<PathBuf> {
    let normalized = path.replace('\\', "/");
    let stripped = if let Some(index) = normalized.find(':') {
        &normalized[index + 1..]
    } else {
        normalized.as_str()
    };
    let mut relative = PathBuf::new();
    for component in stripped.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." {
            return None;
        }
        let safe: String = component
            .chars()
            .map(|ch| {
                if matches!(ch, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        relative.push(safe);
    }
    Some(relative)
}

fn resolve_case_insensitive_path(root: &Path, relative: &Path) -> PathBuf {
    let mut resolved = root.to_path_buf();
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            continue;
        };
        let exact = resolved.join(name);
        if exact.exists() {
            resolved = exact;
            continue;
        }
        let wanted = name.to_string_lossy();
        let matched = std::fs::read_dir(&resolved).ok().and_then(|entries| {
            entries
                .filter_map(Result::ok)
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&wanted)
                })
                .map(|entry| entry.path())
        });
        resolved = matched.unwrap_or(exact);
    }
    resolved
}

fn current_guest_directory(crt: &CrtState) -> String {
    let Some(path) = crt.module_file_names.get(&crt.main_module_base) else {
        return "C:\\Recoil".to_owned();
    };
    let trimmed = path.trim_end_matches(['\\', '/']);
    let Some(separator) = trimmed.rfind(['\\', '/']) else {
        return "C:\\Recoil".to_owned();
    };
    let parent = &trimmed[..separator];
    if parent.len() == 2 && parent.as_bytes()[1] == b':' {
        return format!("{parent}\\");
    }
    if parent.is_empty() {
        return "\\".to_owned();
    }
    parent.to_owned()
}

fn map_guest_path(path: &str) -> Option<PathBuf> {
    let root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    Some(resolve_case_insensitive_path(
        &root,
        &guest_relative_path(path)?,
    ))
}

fn create_guest_directory(path: &Path) -> Result<(), u32> {
    use std::io::ErrorKind;
    std::fs::create_dir(path).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => 183,
        ErrorKind::NotFound | ErrorKind::NotADirectory => 3,
        ErrorKind::PermissionDenied => 5,
        ErrorKind::InvalidInput => 123,
        ErrorKind::StorageFull => 112,
        _ => 31,
    })
}

fn open_guest_path(
    path: &str,
    mode_string: &str,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    open_guest_path_in_root(path, mode_string, asset_root, &temp_root)
}

fn open_guest_path_in_root(
    path: &str,
    mode_string: &str,
    asset_root: Option<&Path>,
    temp_root: &Path,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let Some(relative) = guest_relative_path(path) else {
        return Ok(None);
    };
    let temp_path = resolve_case_insensitive_path(temp_root, &relative);
    let mut host_path = temp_path.clone();
    let write_intent =
        mode_string.contains('w') || mode_string.contains('a') || mode_string.contains('+');
    // Read and append modes consume existing asset contents. Writable modes
    // must first create a private runtime copy; only plain reads may open the
    // retail asset directly.
    if (mode_string.contains('r') || mode_string.contains('a')) && !temp_path.exists() {
        if let Some(root) = asset_root {
            let candidate = resolve_case_insensitive_path(root, &relative);
            if candidate.is_file() {
                if write_intent {
                    if let Some(parent) = temp_path.parent() {
                        std::fs::create_dir_all(parent).map_err(|error| {
                            DispatchError::GuestIo(format!(
                                "cannot create runtime copy parent directory: {error}"
                            ))
                        })?;
                    }
                    std::fs::copy(&candidate, &temp_path).map_err(|error| {
                        DispatchError::GuestIo(format!(
                            "cannot copy asset into runtime filesystem for writing: {error}"
                        ))
                    })?;
                } else {
                    host_path = candidate;
                }
            }
        }
    }
    if let Some(parent) = host_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            DispatchError::GuestIo(format!("cannot create file parent directory: {error}"))
        })?;
    }
    let mut options = OpenOptions::new();
    let readable = mode_string.contains('r') || mode_string.contains('+');
    let writable =
        mode_string.contains('w') || mode_string.contains('a') || mode_string.contains('+');
    if mode_string.contains('r') {
        options.read(true);
    }
    if mode_string.contains('w') {
        options.write(true).create(true).truncate(true);
    }
    if mode_string.contains('a') {
        options.write(true).create(true).append(true);
    }
    if mode_string.contains('+') {
        options.read(true).write(true);
    }
    match options.open(&host_path) {
        Ok(file) => Ok(Some(OpenGuestFile {
            file,
            path: host_path,
            readable,
            writable,
            eof: false,
            error: false,
        })),
        Err(_) => Ok(None),
    }
}

fn open_guest_file(
    io: &dyn GuestIo,
    filename: u32,
    mode: u32,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let path = read_guest_string_raw(io, filename)?;
    let mode_string = read_guest_string_raw(io, mode)?;
    open_guest_path(&path, &mode_string, asset_root)
}

fn open_create_file(
    path: &str,
    desired_access: u32,
    disposition: u32,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    open_create_file_in_root(path, desired_access, disposition, asset_root, &temp_root)
}

fn open_create_file_in_root(
    path: &str,
    desired_access: u32,
    disposition: u32,
    asset_root: Option<&Path>,
    temp_root: &Path,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let Some(relative) = guest_relative_path(path) else {
        return Ok(None);
    };
    let temp_path = resolve_case_insensitive_path(temp_root, &relative);
    let asset_path = asset_root.map(|root| resolve_case_insensitive_path(root, &relative));
    let temp_exists = temp_path.is_file();
    let asset_exists = asset_path
        .as_ref()
        .is_some_and(|candidate| candidate.is_file());
    let exists = temp_exists || asset_exists;
    const FILE_APPEND_DATA: u32 = 0x0000_0004;
    const WRITE_ACCESS_MASK: u32 = 0x4000_0000 // GENERIC_WRITE
        | 0x1000_0000 // GENERIC_ALL
        | 0x0200_0000 // MAXIMUM_ALLOWED (conservatively writable)
        | 0x0000_0002 // FILE_WRITE_DATA
        | FILE_APPEND_DATA;
    let want_read = desired_access & 0x8000_0000 != 0
        || desired_access & 0x1 != 0
        || desired_access & (0x1000_0000 | 0x0200_0000) != 0;
    let append_only = desired_access & FILE_APPEND_DATA != 0
        && desired_access & (WRITE_ACCESS_MASK & !FILE_APPEND_DATA) == 0;
    let want_write = desired_access & WRITE_ACCESS_MASK != 0;
    let create_parent = |target: &Path| -> Result<(), DispatchError> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                DispatchError::GuestIo(format!("cannot create parent directory: {error}"))
            })?;
        }
        Ok(())
    };
    match disposition {
        1 => {
            // CREATE_NEW
            if exists {
                return Ok(None);
            }
            create_parent(&temp_path)?;
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            if want_read {
                options.read(true);
            }
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: true,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        2 => {
            // CREATE_ALWAYS: create or truncate at temp path.
            create_parent(&temp_path)?;
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(true);
            if want_read {
                options.read(true);
            }
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: true,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        3 => {
            // OPEN_EXISTING
            if !exists {
                return Ok(None);
            }
            let target = if temp_exists {
                temp_path
            } else if want_write {
                let source = asset_path.as_ref().unwrap();
                create_parent(&temp_path)?;
                std::fs::copy(source, &temp_path).map_err(|error| {
                    DispatchError::GuestIo(format!(
                        "cannot copy asset into runtime filesystem for writing: {error}"
                    ))
                })?;
                temp_path
            } else {
                asset_path.unwrap()
            };
            let mut options = OpenOptions::new();
            options.read(want_read || !want_write);
            if want_write {
                options.write(true);
            }
            options.append(append_only);
            match options.open(&target) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: target,
                    readable: want_read || !want_write,
                    writable: want_write,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        4 => {
            // OPEN_ALWAYS: preserve existing contents or create.
            if !temp_exists && asset_exists {
                let source = asset_path.unwrap();
                create_parent(&temp_path)?;
                if want_write {
                    std::fs::copy(&source, &temp_path).map_err(|error| {
                        DispatchError::GuestIo(format!("cannot copy asset for write: {error}"))
                    })?;
                } else {
                    let file = std::fs::File::open(&source).map_err(|error| {
                        DispatchError::GuestIo(format!("cannot open asset: {error}"))
                    })?;
                    return Ok(Some(OpenGuestFile {
                        file,
                        path: source,
                        readable: true,
                        writable: false,
                        eof: false,
                        error: false,
                    }));
                }
            } else if !temp_exists {
                create_parent(&temp_path)?;
            } else if !want_write {
                let file = std::fs::File::open(&temp_path).map_err(|error| {
                    DispatchError::GuestIo(format!("cannot open file: {error}"))
                })?;
                return Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: true,
                    writable: false,
                    eof: false,
                    error: false,
                }));
            }
            let mut options = OpenOptions::new();
            options
                .read(want_read)
                .write(want_write)
                .append(append_only)
                .create(true);
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: want_write,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        5 => {
            // TRUNCATE_EXISTING: require an existing logical file, but truncate
            // only a runtime-owned copy when the source is a retail asset.
            if !exists {
                return Ok(None);
            }
            if !temp_exists && asset_exists {
                let source = asset_path.as_ref().unwrap();
                create_parent(&temp_path)?;
                std::fs::copy(source, &temp_path).map_err(|error| {
                    DispatchError::GuestIo(format!(
                        "cannot copy asset into runtime filesystem for truncation: {error}"
                    ))
                })?;
            } else {
                create_parent(&temp_path)?;
            }
            let mut options = OpenOptions::new();
            options.write(true).truncate(true);
            if want_read {
                options.read(true);
            }
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: true,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern = if pattern == "*.*" { "*" } else { pattern };
    let pattern_bytes = pattern.to_ascii_lowercase().into_bytes();
    let name_bytes = name.to_ascii_lowercase().into_bytes();
    let mut dp = vec![false; name_bytes.len() + 1];
    dp[0] = true;
    for &pc in &pattern_bytes {
        let mut next = vec![false; name_bytes.len() + 1];
        if pc == b'*' {
            next[0] = dp[0];
            for j in 1..=name_bytes.len() {
                next[j] = dp[j] || next[j - 1];
            }
        } else {
            for j in 1..=name_bytes.len() {
                next[j] = dp[j - 1] && (pc == b'?' || pc == name_bytes[j - 1]);
            }
        }
        dp = next;
    }
    dp[name_bytes.len()]
}

pub(crate) fn guest_file_attributes(path: &str, asset_root: Option<&Path>) -> u32 {
    const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
    let Some(relative) = guest_relative_path(path) else {
        return INVALID_FILE_ATTRIBUTES;
    };
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    let mut candidates = vec![resolve_case_insensitive_path(&temp_root, &relative)];
    if let Some(root) = asset_root {
        candidates.push(resolve_case_insensitive_path(root, &relative));
    }
    for candidate in candidates {
        if let Ok(metadata) = std::fs::metadata(&candidate) {
            return if metadata.is_dir() { 0x10 } else { 0x20 };
        }
    }
    INVALID_FILE_ATTRIBUTES
}

fn find_first_entries(path: &str, asset_root: Option<&Path>) -> Vec<FindEntry> {
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    let normalized = path.replace('\\', "/");
    let stripped = if let Some(index) = normalized.find(':') {
        &normalized[index + 1..]
    } else {
        normalized.as_str()
    };
    let trimmed = stripped.trim_matches('/');
    let (parent_text, pattern) = match trimmed.rsplit_once('/') {
        Some((parent, pattern)) => (parent, pattern),
        None => ("", trimmed),
    };
    if pattern.is_empty() {
        return Vec::new();
    }
    let parent_relative = guest_relative_path(parent_text).unwrap_or_default();
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    let mut roots = vec![temp_root];
    if let Some(root) = asset_root {
        roots.push(root.to_path_buf());
    }
    for root in roots {
        let directory = resolve_case_insensitive_path(&root, &parent_relative);
        let Ok(read_dir) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !seen.insert(name.to_ascii_lowercase()) {
                continue;
            }
            if !wildcard_match(pattern, &name) {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let (modified_unix_seconds, modified_nanos) = metadata
                .modified()
                .ok()
                .and_then(|time| {
                    time.duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|duration| (duration.as_secs() as i64, duration.subsec_nanos()))
                })
                .unwrap_or((0, 0));
            entries.push(FindEntry {
                name,
                attributes: if metadata.is_dir() { 0x10 } else { 0x20 },
                size: metadata.len(),
                modified_unix_seconds,
                modified_nanos,
            });
        }
    }
    entries.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
    });
    entries
}

fn write_find_data(
    io: &mut dyn GuestIo,
    pointer: u32,
    entry: &FindEntry,
) -> Result<(), DispatchError> {
    let mut buffer = [0u8; 320];
    buffer[0..4].copy_from_slice(&entry.attributes.to_le_bytes());
    let file_time = ((entry.modified_unix_seconds + 116_444_736_000).max(0) as u64)
        .wrapping_mul(10_000_000)
        .wrapping_add(u64::from(entry.modified_nanos / 100));
    for offset in [4usize, 12, 20] {
        buffer[offset..offset + 8].copy_from_slice(&file_time.to_le_bytes());
    }
    buffer[28..32].copy_from_slice(&((entry.size >> 32) as u32).to_le_bytes());
    buffer[32..36].copy_from_slice(&(entry.size as u32).to_le_bytes());
    let name_bytes = entry.name.as_bytes();
    let name_length = name_bytes.len().min(259);
    buffer[44..44 + name_length].copy_from_slice(&name_bytes[..name_length]);
    let alternate_length = name_bytes.len().min(13);
    buffer[304..304 + alternate_length].copy_from_slice(&name_bytes[..alternate_length]);
    io.write_bytes(pointer, &buffer)
        .map_err(DispatchError::GuestIo)
}

fn read_vararg_u32(io: &dyn GuestIo, vararg_base: u32, index: usize) -> Result<u32, DispatchError> {
    if index > 256 {
        return Err(DispatchError::GuestIo(
            "format argument index exceeds safety limit".into(),
        ));
    }
    let offset = u32::try_from(index)
        .ok()
        .and_then(|value| value.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("format argument offset overflow".into()))?;
    let address = vararg_base
        .checked_add(offset)
        .ok_or_else(|| DispatchError::GuestIo("format argument address overflow".into()))?;
    io_u32(io, address)
}

fn read_format_arg(io: &dyn GuestIo, base: u32, index: usize,
    trace: &mut Option<&mut Vec<(usize,u32,Option<String>)>>) -> Result<u32, DispatchError> {
    let value = read_vararg_u32(io, base, index)?;
    if let Some(entries) = trace.as_deref_mut() {
        entries.push((index,value,None));
    }
    Ok(value)
}

fn trace_guest_format(io: &dyn GuestIo, frame: &GuestCallFrame, provider: InternalProvider,
    dest: u32, format_pointer: u32, base: u32, first: usize) -> Result<String, DispatchError> {
    let raw = read_guest_c_string_bytes(io, format_pointer)?;
    // Preserve existing formatter semantics. This records evidence, not a
    // speculative rewrite of the variadic ABI or ANSI conversion.
    let format = String::from_utf8_lossy(&raw);
    let enabled = hud_text_trace(1);
    let mut args = Vec::new();
    let result = format_guest_string(io, base, first, &format, enabled.then_some(&mut args));
    if enabled {
        eprintln!("HUD_FORMAT provider={provider:?} caller={:#x} dest={dest:#x} fmt_ptr={format_pointer:#x} varargs={base:#x} first={first} fmt_len={} fmt=\"{}\" args={args:?} result={:?} output_len={:?}",
            frame.return_address, raw.len(), hud_ansi_preview(&raw),
            result.as_ref().map(|value| hud_ansi_preview(value.as_bytes())), result.as_ref().ok().map(|value| value.len()));
    }
    result
}

fn format_guest_string(
    io: &dyn GuestIo,
    vararg_base: u32,
    first_vararg_index: usize,
    format: &str,
    mut trace: Option<&mut Vec<(usize,u32,Option<String>)>>,
) -> Result<String, DispatchError> {
    let bytes = format.as_bytes();
    let mut output = String::new();
    let mut index = 0usize;
    let mut vararg = first_vararg_index;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            output.push(bytes[index] as char);
            index += 1;
            continue;
        }
        index += 1;
        if index >= bytes.len() {
            return Err(DispatchError::GuestIo("truncated format specifier".into()));
        }
        if bytes[index] == b'%' {
            output.push('%');
            index += 1;
            continue;
        }
        let mut left = false;
        let mut zero_pad = false;
        let mut plus = false;
        let mut space = false;
        while index < bytes.len() {
            match bytes[index] {
                b'-' => left = true,
                b'0' => zero_pad = true,
                b'+' => plus = true,
                b' ' => space = true,
                _ => break,
            }
            index += 1;
        }
        let mut width = 0usize;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            width = width
                .saturating_mul(10)
                .saturating_add((bytes[index] - b'0') as usize);
            index += 1;
            if width > 4096 {
                return Err(DispatchError::GuestIo("format width too large".into()));
            }
        }
        let mut precision: Option<usize> = None;
        if index < bytes.len() && bytes[index] == b'.' {
            index += 1;
            let mut value = 0usize;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                value = value
                    .saturating_mul(10)
                    .saturating_add((bytes[index] - b'0') as usize);
                index += 1;
                if value > 4096 {
                    return Err(DispatchError::GuestIo("format precision too large".into()));
                }
            }
            precision = Some(value);
        }
        while index < bytes.len() && matches!(bytes[index], b'h' | b'l' | b'L') {
            index += 1;
        }
        if index >= bytes.len() {
            return Err(DispatchError::GuestIo("truncated format conversion".into()));
        }
        let conversion = bytes[index] as char;
        index += 1;
        let pad = |text: String, width: usize, left: bool, zero: bool, numeric: bool| -> String {
            if text.len() >= width {
                return text;
            }
            let fill = if zero && numeric && !left { '0' } else { ' ' };
            if left {
                format!("{text:<width$}", width = width)
            } else if fill == '0' && numeric {
                let (sign, rest) = if text.starts_with('-') || text.starts_with('+') {
                    text.split_at(1)
                } else {
                    ("", text.as_str())
                };
                format!("{sign}{rest:0>width$}", width = width - sign.len())
            } else {
                format!("{text:>width$}", width = width)
            }
        };
        let piece = match conversion {
            's' => {
                let pointer = read_format_arg(io, vararg_base, vararg, &mut trace)?;
                vararg += 1;
                let mut value = if pointer == 0 {
                    "(null)".to_owned()
                } else {
                    let raw = read_guest_c_string_bytes(io, pointer)?;
                    if let Some(entry) = trace.as_deref_mut().and_then(|entries| entries.last_mut()) {
                        entry.2 = Some(hud_ansi_preview(&raw));
                    }
                    String::from_utf8_lossy(&raw).into_owned()
                };
                if let Some(limit) = precision {
                    if value.chars().count() > limit {
                        value = value.chars().take(limit).collect();
                    }
                }
                pad(value, width, left, false, false)
            }
            'c' => {
                let value = read_format_arg(io, vararg_base, vararg, &mut trace)?;
                vararg += 1;
                let ch = (value as u8) as char;
                pad(ch.to_string(), width, left, false, false)
            }
            'd' | 'i' => {
                let value = read_format_arg(io, vararg_base, vararg, &mut trace)? as i32;
                vararg += 1;
                let mut text = value.to_string();
                if value >= 0 {
                    if plus {
                        text.insert(0, '+');
                    } else if space {
                        text.insert(0, ' ');
                    }
                }
                pad(text, width, left, zero_pad, true)
            }
            'u' | 'x' | 'X' | 'p' => {
                let value = read_format_arg(io, vararg_base, vararg, &mut trace)?;
                vararg += 1;
                let text = match conversion {
                    'x' => format!("{value:x}"),
                    'X' => format!("{value:X}"),
                    'p' => format!("0x{value:08x}"),
                    _ => value.to_string(),
                };
                pad(text, width, left, zero_pad, true)
            }
            'f' | 'g' => {
                let low = read_format_arg(io, vararg_base, vararg, &mut trace)? as u64;
                let high = read_format_arg(io, vararg_base, vararg + 1, &mut trace)? as u64;
                vararg += 2;
                let value = f64::from_bits(low | (high << 32));
                let digits = precision.unwrap_or(6);
                let text = if conversion == 'f' {
                    format!("{value:.digits$}")
                } else {
                    format!("{value:.digits$}")
                };
                pad(text, width, left, zero_pad, true)
            }
            other => {
                return Err(DispatchError::GuestIo(format!(
                    "unsupported printf conversion %{other}"
                )));
            }
        };
        output.push_str(&piece);
        if output.len() > 1024 * 1024 {
            return Err(DispatchError::GuestIo("formatted output too long".into()));
        }
    }
    Ok(output)
}

pub const DDRAW_METHOD_COUNT: usize = 24;
pub const DDRAW_METHOD_PROVIDER_BASE: u32 = 0x7ffe_0300;
pub const DDRAW_METHOD_NAMES: [&str; DDRAW_METHOD_COUNT] = [
    "QueryInterface",
    "AddRef",
    "Release",
    "Compact",
    "CreateClipper",
    "CreatePalette",
    "CreateSurface",
    "DuplicateSurface",
    "EnumDisplayModes",
    "EnumSurfaces",
    "FlipToGDISurface",
    "GetCaps",
    "GetDisplayMode",
    "GetFourCCCodes",
    "GetGDISurface",
    "GetMonitorFrequency",
    "GetScanLine",
    "GetVerticalBlankStatus",
    "Initialize",
    "RestoreDisplayMode",
    "SetCooperativeLevel",
    "SetDisplayMode",
    "WaitForVerticalBlank",
    "GetAvailableVidMem",
];

pub fn ddraw_method_provider_address(index: usize) -> u32 {
    DDRAW_METHOD_PROVIDER_BASE + (index as u32) * 4
}

pub const DINPUT_INTERFACE_METHOD_COUNT: usize = 10;
pub const DINPUT_INTERFACE_METHOD_PROVIDER_BASE: u32 = 0x7ffe_0900;
pub const DINPUT_INTERFACE_METHOD_NAMES: [&str; DINPUT_INTERFACE_METHOD_COUNT] = [
    "QueryInterface",
    "AddRef",
    "Release",
    "CreateDevice",
    "EnumDevices",
    "GetDeviceStatus",
    "RunControlPanel",
    "Initialize",
    "FindDevice",
    "CreateDeviceEx",
];

pub const DINPUT_DEVICE_METHOD_COUNT: usize = 27;
pub const DINPUT_DEVICE_METHOD_PROVIDER_BASE: u32 = 0x7ffe_0940;
pub const DINPUT_DEVICE_METHOD_NAMES: [&str; DINPUT_DEVICE_METHOD_COUNT] = [
    "QueryInterface",
    "AddRef",
    "Release",
    "GetCapabilities",
    "EnumObjects",
    "GetProperty",
    "SetProperty",
    "Acquire",
    "Unacquire",
    "GetDeviceState",
    "GetDeviceData",
    "SetDataFormat",
    "SetEventNotification",
    "SetCooperativeLevel",
    "GetObjectInfo",
    "GetDeviceInfo",
    "RunControlPanel",
    "Initialize",
    "CreateEffect",
    "EnumEffects",
    "GetEffectInfo",
    "GetForceFeedbackState",
    "SendForceFeedbackCommand",
    "EnumCreatedEffectObjects",
    "Escape",
    "Poll",
    "SendDeviceData",
];

pub fn dinput_interface_method_provider_address(index: usize) -> u32 {
    DINPUT_INTERFACE_METHOD_PROVIDER_BASE + index as u32 * 4
}

pub fn dinput_device_method_provider_address(index: usize) -> u32 {
    DINPUT_DEVICE_METHOD_PROVIDER_BASE + index as u32 * 4
}

fn dinput_interface_method_argument_count(index: usize) -> usize {
    [3, 1, 1, 4, 5, 2, 3, 3, 4, 5]
        .get(index)
        .copied()
        .unwrap_or(1)
}

fn dinput_device_method_argument_count(index: usize) -> usize {
    [
        3, 1, 1, 2, 4, 3, 3, 1, 1, 3, 5, 2, 2, 3, 4, 2, 3, 4, 5, 4, 3, 2, 2, 4, 2, 1, 5,
    ]
    .get(index)
    .copied()
    .unwrap_or(1)
}

const DI_OK: u32 = 0;
const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
const DIERR_NOTACQUIRED: u32 = 0x8007_000c;
const DIERR_UNSUPPORTED: u32 = 0x8000_4001;
const DIERR_NOINTERFACE: u32 = 0x8000_4002;
const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;

const IID_IUNKNOWN_BYTES: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
const IID_IDIRECTINPUTA_BYTES: [u8; 16] = [
    0x60, 0x13, 0x52, 0x89, 0x8a, 0xaa, 0xcf, 0x11, 0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0, 0,
];
const IID_IDIRECTINPUTDEVICEA_BYTES: [u8; 16] = [
    0x80, 0xe6, 0x44, 0x59, 0x2e, 0xc9, 0xcf, 0x11, 0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0, 0,
];
const IID_IDIRECTINPUTDEVICE2A_BYTES: [u8; 16] = [
    0x82, 0xe6, 0x44, 0x59, 0x2e, 0xc9, 0xcf, 0x11, 0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0, 0,
];
const GUID_SYS_MOUSE_BYTES: [u8; 16] = [
    0x60, 0x2b, 0x1d, 0x6f, 0xa0, 0xd5, 0xcf, 0x11, 0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0, 0,
];
const GUID_SYS_KEYBOARD_BYTES: [u8; 16] = [
    0x61, 0x2b, 0x1d, 0x6f, 0xa0, 0xd5, 0xcf, 0x11, 0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0, 0,
];

pub const DDRAW_SURFACE_METHOD_COUNT: usize = 64;
const DESKTOP_WINDOW_HANDLE: u32 = 0x7ffe_1000;
pub const DDRAW_SURFACE_PROVIDER_BASE: u32 = 0x7ffe_0700;

pub const DDRAW_CLIPPER_METHOD_COUNT: usize = 9;
pub const DDRAW_CLIPPER_PROVIDER_BASE: u32 = 0x7ffe_0580;
pub const DDRAW_CLIPPER_METHOD_NAMES: [&str; DDRAW_CLIPPER_METHOD_COUNT] = [
    "QueryInterface",
    "AddRef",
    "Release",
    "GetClipList",
    "GetHWnd",
    "Initialize",
    "IsClipListChanged",
    "SetClipList",
    "SetHWnd",
];

pub fn ddraw_clipper_method_provider_address(index: usize) -> u32 {
    DDRAW_CLIPPER_PROVIDER_BASE + (index as u32) * 4
}

pub fn ddraw_surface_method_provider_address(index: usize) -> u32 {
    DDRAW_SURFACE_PROVIDER_BASE + (index as u32) * 4
}

pub const DDRAW2_METHOD_PROVIDER_BASE: u32 = 0x7ffe_0520;
pub const DDRAW_PALETTE_METHOD_COUNT: usize = 7;
pub const DDRAW_PALETTE_PROVIDER_BASE: u32 = 0x7ffe_0500;

pub fn ddraw2_method_provider_address(index: usize) -> u32 {
    DDRAW2_METHOD_PROVIDER_BASE + (index as u32) * 4
}

pub fn ddraw_palette_method_provider_address(index: usize) -> u32 {
    DDRAW_PALETTE_PROVIDER_BASE + (index as u32) * 4
}

const DD_OK: u32 = 0;
// The software emulation layer supports basic blits.
const DDCAPS_BLT: u32 = 0x0000_0040;
const DDCAPS_DX7_SIZE: usize = 0x17c;
const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
const DDERR_PRIMARYSURFACEALREADYEXISTS: u32 = 0x8876_0234;
const DDERR_SURFACEBUSY: u32 = 0x8876_01ae;
const DDERR_NOPALETTEATTACHED: u32 = 0x8876_023c;
const DDERR_SURFACELOST: u32 = 0x8876_01c2;
const DDERR_CANTPAGELOCK: u32 = 0x8876_0280;
const DDERR_NOTPAGELOCKED: u32 = 0x8876_02a8;
const DDERR_UNSUPPORTED: u32 = 0x8000_4001;
const DDERR_ALREADYINITIALIZED: u32 = 0x8876_0005;
const DDERR_NOCLIPPERATTACHED: u32 = 0x8876_0238;
const DDERR_NOCLIPLIST: u32 = 0x8876_00cd;
const DDERR_CLIPPERISUSINGHWND: u32 = 0x8876_0237;
const E_FAIL: u32 = 0x8000_4005;

const DDSD_CAPS: u32 = 0x0000_0001;
const DDSD_HEIGHT: u32 = 0x0000_0002;
const DDSD_WIDTH: u32 = 0x0000_0004;
const DDSD_PITCH: u32 = 0x0000_0008;
const DDSD_BACKBUFFERCOUNT: u32 = 0x0000_0020;
const DDSD_LPSURFACE: u32 = 0x0000_0800;
const DDSD_PIXELFORMAT: u32 = 0x0000_1000;
const DDSD_CKDESTBLT: u32 = 0x0000_4000;
const DDSD_CKSRCBLT: u32 = 0x0001_0000;

const DDSCAPS_BACKBUFFER: u32 = 0x0000_0004;
const DDSCAPS_COMPLEX: u32 = 0x0000_0008;
const DDSCAPS_FLIP: u32 = 0x0000_0010;
const DDSCAPS_FRONTBUFFER: u32 = 0x0000_0020;
const DDSCAPS_PRIMARYSURFACE: u32 = 0x0000_0200;
const DDSCAPS_SYSTEMMEMORY: u32 = 0x0000_0800;

const DDCKEY_DESTBLT: u32 = 0x0000_0002;
const DDCKEY_DESTOVERLAY: u32 = 0x0000_0004;
const DDCKEY_SRCBLT: u32 = 0x0000_0008;
const DDCKEY_SRCOVERLAY: u32 = 0x0000_0010;

const DDBLT_ASYNC: u32 = 0x0000_0200;
const DDBLT_COLORFILL: u32 = 0x0000_0400;
const DDBLT_KEYDEST: u32 = 0x0000_2000;
const DDBLT_KEYDESTOVERRIDE: u32 = 0x0000_4000;
const DDBLT_KEYSRC: u32 = 0x0000_8000;
const DDBLT_KEYSRCOVERRIDE: u32 = 0x0001_0000;
const DDERR_NOCOLORKEY: u32 = 0x8876_00d7;
const DDBLT_WAIT: u32 = 0x0100_0000;
const DDBLT_DEPTHFILL: u32 = 0x0200_0000;
const DDSCAPS_ZBUFFER: u32 = 0x0002_0000;
const DDBLT_DONOTWAIT: u32 = 0x0800_0000;

const DDBLTFAST_SRCCOLORKEY: u32 = 0x0000_0001;
const DDBLTFAST_DESTCOLORKEY: u32 = 0x0000_0002;
const DDBLTFAST_WAIT: u32 = 0x0000_0010;
const DDBLTFAST_DONOTWAIT: u32 = 0x0000_0020;

fn ddraw_method_argument_count(index: usize, second: bool) -> usize {
    match index {
        0 => 3,
        1 | 2 | 3 => 1,
        4 => 4,
        5 => 5,
        6 => 4,
        7 => 3,
        8 | 9 => 5,
        10 => 1,
        11 => 3,
        12 => 2,
        13 => 3,
        14 => 2,
        15 | 16 | 17 | 18 => 2,
        19 => 1,
        20 => 3,
        21 => {
            if second {
                6
            } else {
                4
            }
        }
        22 => 3,
        23 => 4,
        _ => 0,
    }
}

fn ddraw_surface_argument_count(index: usize) -> usize {
    match index {
        0 => 3,
        1 | 2 | 24 | 27 => 1,
        3 | 4 | 13 | 14 | 15 | 17 | 18 | 20 | 21 | 22 | 26 | 28 | 31 | 32 | 34 | 36 | 37 | 38 => 2,
        8 | 9 | 11 | 12 | 16 | 19 | 23 | 29 | 30 | 35 => 3,
        6 => 4,
        25 => 5,
        5 | 7 | 33 => 6,
        10 => 4,
        _ => 0,
    }
}

fn ddraw_clipper_argument_count(index: usize) -> usize {
    match index {
        0 => 3,
        1 | 2 => 1,
        3 => 4,
        4 | 6 => 2,
        5 => 3,
        7 | 8 => 3,
        _ => 0,
    }
}

fn ddraw_palette_argument_count(index: usize) -> usize {
    match index {
        0 => 3,
        1 | 2 => 1,
        3 => 2,
        4 => 5,
        5 => 4,
        6 => 5,
        _ => 0,
    }
}

fn ddraw_rect_bounds(
    io: &dyn GuestIo,
    pointer: u32,
) -> Result<Option<(i32, i32, i32, i32)>, DispatchError> {
    if pointer == 0 {
        return Ok(None);
    }
    let bytes = io.read_bytes(pointer, 16).map_err(DispatchError::GuestIo)?;
    let value = |offset: usize| {
        i32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    };
    Ok(Some((value(0), value(4), value(8), value(12))))
}

fn ddraw_bpp_bytes(bpp: u32) -> Result<u32, DispatchError> {
    match bpp {
        8 => Ok(1),
        16 => Ok(2),
        24 => Ok(3),
        32 => Ok(4),
        other => Err(DispatchError::GuestIo(format!(
            "unsupported DirectDraw pixel depth {other}"
        ))),
    }
}

fn ddraw_pitch(width: u32, bpp: u32) -> Result<u32, DispatchError> {
    let bits = width
        .checked_mul(bpp)
        .ok_or_else(|| DispatchError::GuestIo("surface pitch overflow".into()))?;
    Ok(bits
        .checked_add(31)
        .ok_or_else(|| DispatchError::GuestIo("surface pitch overflow".into()))?
        / 32
        * 4)
}

fn ddraw_unpack_channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let maximum = mask >> shift;
    let component = (value & mask) >> shift;
    ((u64::from(component) * 255 + u64::from(maximum) / 2) / u64::from(maximum)) as u8
}

fn ddraw_pack_channel(value: u8, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let maximum = mask >> shift;
    let component = (u64::from(value) * u64::from(maximum) + 127) / 255;
    ((component as u32) << shift) & mask
}

// Accepted wide RGB surface descriptors need not use byte-ordered BGR.
fn ddraw_wide_rgb_masks(format:DdrawPixelFormat,bpp:u32)->Result<[u32;4],DispatchError> {
    let masks=[format.red_mask,format.green_mask,format.blue_mask,format.alpha_mask];
    let limit=if bpp==24 {0x00ff_ffff} else {u32::MAX};
    let mut used=0;
    for (index,mask) in masks.into_iter().enumerate() {
        if mask==0 {
            if index<3 {return Err(DispatchError::GuestIo("missing RGB channel mask".into()));}
            continue;
        }
        let bits=mask>>mask.trailing_zeros();
        if mask&!limit!=0 || mask&used!=0 || bits&(bits.wrapping_add(1))!=0 {
            return Err(DispatchError::GuestIo("invalid wide RGB channel masks".into()));
        }
        used|=mask;
    }
    Ok(masks)
}
fn ddraw_read_packed_pixel(pixel:&[u8])->u32 {
    let mut bytes=[0;4];
    bytes[..pixel.len()].copy_from_slice(pixel);
    u32::from_le_bytes(bytes)
}

fn rgb565_bgra_scalar(source:&[u8],row:&mut [u8]) {
    for (packed,bgra) in source.chunks_exact(2).zip(row.chunks_exact_mut(4)) {
        let word=u32::from(u16::from_le_bytes([packed[0],packed[1]]));
        let blue=((word&31)*255+15)/31;
        let green=(((word>>5)&63)*255+31)/63;
        let red=((word>>11)*255+15)/31;
        bgra.copy_from_slice(&[blue as u8,green as u8,red as u8,255]);
    }
}

#[cfg(any(target_arch="x86",target_arch="x86_64"))]
#[target_feature(enable="sse2")]
unsafe fn rgb565_bgra_sse2(source:&[u8],row:&mut [u8]) {
    #[cfg(target_arch="x86")]
    use std::arch::x86::*;
    #[cfg(target_arch="x86_64")]
    use std::arch::x86_64::*;
    let count=source.len()/16;
    debug_assert_eq!(source.len()*2,row.len());
    // These multiply/shift expansions are exactly round(n*255/31 or /63)
    // over their respective channel domains (not bit replication).
    let mask5=_mm_set1_epi16(31);
    let mask6=_mm_set1_epi16(63);
    let m5=_mm_set1_epi16(527);
    let m6=_mm_set1_epi16(259);
    let b5=_mm_set1_epi16(23);
    let b6=_mm_set1_epi16(33);
    let zero=_mm_setzero_si128();
    let alpha=_mm_set1_epi8(-1);
    for i in 0..count {
        // Each unaligned load covers 8 packed pixels; each store covers 4.
        unsafe {
            let words=_mm_loadu_si128(source.as_ptr().add(i*16).cast());
            let blue=_mm_srli_epi16::<6>(_mm_add_epi16(_mm_mullo_epi16(_mm_and_si128(words,mask5),m5),b5));
            let green=_mm_srli_epi16::<6>(_mm_add_epi16(_mm_mullo_epi16(_mm_and_si128(_mm_srli_epi16::<5>(words),mask6),m6),b6));
            let red=_mm_srli_epi16::<6>(_mm_add_epi16(_mm_mullo_epi16(_mm_srli_epi16::<11>(words),m5),b5));
            let bg=_mm_unpacklo_epi8(_mm_packus_epi16(blue,zero),_mm_packus_epi16(green,zero));
            let ra=_mm_unpacklo_epi8(_mm_packus_epi16(red,zero),alpha);
            _mm_storeu_si128(row.as_mut_ptr().add(i*32).cast(),_mm_unpacklo_epi16(bg,ra));
            _mm_storeu_si128(row.as_mut_ptr().add(i*32+16).cast(),_mm_unpackhi_epi16(bg,ra));
        }
    }
    rgb565_bgra_scalar(&source[count*16..],&mut row[count*32..]);
}

fn rgb565_to_bgra(raw: &[u8], pitch: usize, width: usize, output: &mut [u8]) {
    if width == 0 { return; }
    #[cfg(any(target_arch="x86",target_arch="x86_64"))]
    let simd=std::is_x86_feature_detected!("sse2");
    for (source,row) in raw.chunks_exact(pitch).zip(output.chunks_exact_mut(width*4)) {
        let source=&source[..width*2];
        #[cfg(any(target_arch="x86",target_arch="x86_64"))]
        if simd {
            // Runtime feature detection and row slicing establish the prerequisites.
            unsafe {rgb565_bgra_sse2(source,row);}
            continue;
        }
        rgb565_bgra_scalar(source,row);
    }
}

#[test]
fn rgb565_bgra_simd_matches_scalar_for_every_word_and_pitched_tail() {
    let raw:Vec<u8>=(0..=u16::MAX).flat_map(u16::to_le_bytes).collect();
    let mut expected=vec![0;raw.len()*2];
    let mut actual=expected.clone();
    rgb565_bgra_scalar(&raw,&mut expected);
    rgb565_to_bgra(&raw,raw.len(),raw.len()/2,&mut actual);
    assert_eq!(actual,expected);
    let width=19;
    let pitch=width*2+6;
    let mut actual=vec![0;2*width*4];
    let mut expected=actual.clone();
    for y in 0..2 {
        rgb565_bgra_scalar(&raw[y*pitch..y*pitch+width*2],&mut expected[y*width*4..(y+1)*width*4]);
    }
    rgb565_to_bgra(&raw[..2*pitch],pitch,width,&mut actual);
    assert_eq!(actual,expected);
}

pub(crate) fn ddraw_surface_to_bgra(
    io: &dyn GuestIo,
    surface: &DdrawSurface,
    palette: Option<&DdrawPalette>,
) -> Result<Vec<u8>, DispatchError> {
    let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)? as usize;
    let row_bytes = (surface.width as usize)
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| DispatchError::GuestIo("surface row size overflow".into()))?;
    let pitch = if surface.pitch == 0 {
        ddraw_pitch(surface.width, surface.bpp)? as usize
    } else {
        surface.pitch as usize
    };
    if pitch < row_bytes || surface.pixels == 0 {
        return Err(DispatchError::GuestIo(
            "invalid DirectDraw surface backing store".into(),
        ));
    }
    let raw_len = pitch
        .checked_mul(surface.height as usize)
        .ok_or_else(|| DispatchError::GuestIo("surface buffer size overflow".into()))?;
    let raw = io
        .read_bytes_view(surface.pixels, raw_len)
        .map_err(DispatchError::GuestIo)?;
    ddraw_decode_bgra(surface, palette, pitch, bytes_per_pixel, &raw)
}

fn ddraw_decode_bgra(surface: &DdrawSurface, palette: Option<&DdrawPalette>,
    pitch: usize, bytes_per_pixel: usize, raw: &[u8]) -> Result<Vec<u8>, DispatchError> {
    let output_len = (surface.width as usize)
        .checked_mul(surface.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("GDI staging buffer size overflow".into()))?;
    let mut output = vec![0u8; output_len];
    let format = &surface.pixel_format;
    let wide_masks=if matches!(surface.bpp,24|32) {Some(ddraw_wide_rgb_masks(*format,surface.bpp)?)}else{None};
    if surface.bpp == 16 && (format.red_mask, format.green_mask, format.blue_mask) == (0xf800, 0x07e0, 0x001f) {
        rgb565_to_bgra(&raw, pitch, surface.width as usize, &mut output);
        return Ok(output);
    }
    for y in 0..surface.height as usize {
        for x in 0..surface.width as usize {
            let src = y * pitch + x * bytes_per_pixel;
            let (b, g, r) = match surface.bpp {
                8 => {
                    let index = raw[src] as usize;
                    let entry = palette
                        .and_then(|palette| palette.entries.get(index))
                        .copied()
                        .unwrap_or_else(|| {
                            let value = raw[src] as u32;
                            value | (value << 8) | (value << 16)
                        });
                    (
                        ((entry >> 16) & 0xff) as u8,
                        ((entry >> 8) & 0xff) as u8,
                        (entry & 0xff) as u8,
                    )
                }
                16 => {
                    let value = u16::from_le_bytes([raw[src], raw[src + 1]]) as u32;
                    (
                        ddraw_unpack_channel(value, surface.pixel_format.blue_mask),
                        ddraw_unpack_channel(value, surface.pixel_format.green_mask),
                        ddraw_unpack_channel(value, surface.pixel_format.red_mask),
                    )
                }
                24 | 32 => {
                    let [r,g,b,_]=wide_masks.unwrap();
                    if [r,g,b]==[0x00ff0000,0x0000ff00,0x000000ff] {(raw[src],raw[src+1],raw[src+2])}
                    else {
                        let word=ddraw_read_packed_pixel(&raw[src..src+bytes_per_pixel]);
                        (ddraw_unpack_channel(word,b),ddraw_unpack_channel(word,g),ddraw_unpack_channel(word,r))
                    }
                },
                other => {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported DirectDraw GetDC depth {other}"
                    )))
                }
            };
            let dst = (y * surface.width as usize + x) * 4;
            output[dst..dst + 4].copy_from_slice(&[b, g, r, 0xff]);
        }
    }
    Ok(output)
}

fn ddraw_bgra_to_surface(
    io: &mut dyn GuestIo,
    surface: &DdrawSurface,
    bgra: &[u8],
    palette: Option<&DdrawPalette>,
) -> Result<(), DispatchError> {
    let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)? as usize;
    let row_bytes = (surface.width as usize)
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| DispatchError::GuestIo("surface row size overflow".into()))?;
    let pitch = if surface.pitch == 0 {
        ddraw_pitch(surface.width, surface.bpp)? as usize
    } else {
        surface.pitch as usize
    };
    if pitch < row_bytes || surface.pixels == 0 {
        return Err(DispatchError::GuestIo(
            "invalid DirectDraw surface backing store".into(),
        ));
    }
    let expected = (surface.width as usize)
        .checked_mul(surface.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("GDI staging buffer size overflow".into()))?;
    if bgra.len() < expected {
        return Err(DispatchError::GuestIo(
            "GDI staging buffer is shorter than the DirectDraw surface".into(),
        ));
    }
    let output_len = pitch
        .checked_mul(surface.height as usize)
        .ok_or_else(|| DispatchError::GuestIo("surface buffer size overflow".into()))?;
    // GDI staging exposes color, not raw palette indices/unused bits. Preserve
    // the original packed bytes for any unchanged pixel and all row padding.
    let original_bgra = ddraw_surface_to_bgra(io, surface, palette)?;
    let mut output = io.read_bytes(surface.pixels, output_len).map_err(DispatchError::GuestIo)?;
    ddraw_encode_bgra(surface, palette, pitch, bytes_per_pixel, &original_bgra, bgra, &mut output)?;
    io.write_bytes(surface.pixels, &output).map_err(DispatchError::GuestIo)
}

fn ddraw_encode_bgra(surface: &DdrawSurface, palette: Option<&DdrawPalette>,
    pitch: usize, bytes_per_pixel: usize, original_bgra: &[u8], bgra: &[u8],
    output: &mut [u8]) -> Result<(), DispatchError> {
    let wide_masks=if matches!(surface.bpp,24|32) {Some(ddraw_wide_rgb_masks(surface.pixel_format,surface.bpp)?)}else{None};
    for y in 0..surface.height as usize {
        for x in 0..surface.width as usize {
            let src = (y * surface.width as usize + x) * 4;
            let b = bgra[src];
            let g = bgra[src + 1];
            let r = bgra[src + 2];
            let dst = y * pitch + x * bytes_per_pixel;
            if bgra[src..src + 4] == original_bgra[src..src + 4] { continue; }
            match surface.bpp {
                8 => {
                    let index = if let Some(palette) = palette {
                        palette
                            .entries
                            .iter()
                            .enumerate()
                            .min_by_key(|(_, entry)| {
                                let pr = (**entry & 0xff) as i32;
                                let pg = ((**entry >> 8) & 0xff) as i32;
                                let pb = ((**entry >> 16) & 0xff) as i32;
                                let dr = pr - r as i32;
                                let dg = pg - g as i32;
                                let db = pb - b as i32;
                                dr * dr + dg * dg + db * db
                            })
                            .map(|(index, _)| index)
                            .unwrap_or(0)
                    } else {
                        ((r as u16 + g as u16 + b as u16) / 3) as usize
                    };
                    output[dst] = index.min(255) as u8;
                }
                16 => {
                    let format = surface.pixel_format;
                    let old = ddraw_read_packed_pixel(&output[dst..dst+2]);
                    let value = (old & !(format.red_mask | format.green_mask | format.blue_mask | format.alpha_mask))
                        | ddraw_pack_channel(r, surface.pixel_format.red_mask)
                        | ddraw_pack_channel(g, surface.pixel_format.green_mask)
                        | ddraw_pack_channel(b, surface.pixel_format.blue_mask)
                        | ddraw_pack_channel(bgra[src + 3], surface.pixel_format.alpha_mask);
                    output[dst..dst + 2].copy_from_slice(&(value as u16).to_le_bytes());
                }
                24 | 32 => {
                    let [rm,gm,bm,am]=wide_masks.unwrap();
                    // GDI draws opaque color, not a raw four-byte assignment.
                    // Preserve bits not described by any channel mask.
                    let old=ddraw_read_packed_pixel(&output[dst..dst+bytes_per_pixel]);
                    let value=(old&!(rm|gm|bm|am))|ddraw_pack_channel(r,rm)
                        |ddraw_pack_channel(g,gm)|ddraw_pack_channel(b,bm)
                        |ddraw_pack_channel(bgra[src+3],am);
                    output[dst..dst+bytes_per_pixel].copy_from_slice(&value.to_le_bytes()[..bytes_per_pixel]);
                },
                other => {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported DirectDraw ReleaseDC depth {other}"
                    )))
                }
            }
        }
    }
    Ok(())
}

// Stage only a clipped window-DC text rectangle. The compact shadow surface
// uses the same pixel decoder/encoder as GetDC/ReleaseDC, without touching
// other pixels, duplicate palette indices or padding in the backing surface.
enum GdiWindowTextTarget {
    Region(GdiTextRegion),
    Full(DdrawSurface,Option<DdrawPalette>),
}
struct GdiTextRegion {
    surface: DdrawSurface,
    palette: Option<DdrawPalette>,
    rows: Vec<u32>,
    packed: Vec<u8>,
    original: Vec<u8>,
    bytes_per_pixel: usize,
}
impl GdiTextRegion {
    fn read(io: &dyn GuestIo, mut surface: DdrawSurface, palette: Option<DdrawPalette>,
        rect: (i32,i32,i32,i32)) -> Result<Self, DispatchError> {
        let (left,top,right,bottom)=rect;
        let bpp=ddraw_bpp_bytes(surface.bpp)? as usize;
        let pitch=if surface.pitch==0 {ddraw_pitch(surface.width,surface.bpp)? as usize}
            else {surface.pitch as usize};
        let row_size=(surface.width as usize).checked_mul(bpp)
            .ok_or_else(||DispatchError::GuestIo("GDI text row overflow".into()))?;
        if pitch<row_size || surface.pixels==0 || left<0 || top<0 || right<=left || bottom<=top
            || right as u32>surface.width || bottom as u32>surface.height {
            return Err(DispatchError::GuestIo("invalid GDI text region".into()));
        }
        let span=(right-left) as usize*bpp;
        let length=span.checked_mul((bottom-top) as usize)
            .ok_or_else(||DispatchError::GuestIo("GDI text region overflow".into()))?;
        let mut packed=Vec::with_capacity(length);
        let mut rows=Vec::with_capacity((bottom-top) as usize);
        for y in top..bottom {
            let offset=(y as usize).checked_mul(pitch).and_then(|n|n.checked_add(left as usize*bpp))
                .and_then(|n|u32::try_from(n).ok())
                .and_then(|n|surface.pixels.checked_add(n))
                .ok_or_else(||DispatchError::GuestIo("GDI text region address overflow".into()))?;
            let end=u32::try_from(span).ok().and_then(|n|offset.checked_add(n))
                .ok_or_else(||DispatchError::GuestIo("GDI text region end overflow".into()))?;
            debug_assert!(end>offset);
            packed.extend_from_slice(&io.read_bytes_view(offset,span).map_err(DispatchError::GuestIo)?);
            rows.push(offset);
        }
        surface.width=(right-left) as u32;
        surface.height=(bottom-top) as u32;
        surface.pitch=u32::try_from(span).map_err(|_|DispatchError::GuestIo("GDI text region pitch overflow".into()))?;
        let original=ddraw_decode_bgra(&surface,palette.as_ref(),span,bpp,&packed)?;
        Ok(Self {surface,palette,rows,packed,original,bytes_per_pixel:bpp})
    }
    fn write(mut self, io: &mut dyn GuestIo, pixels: &[u8]) -> Result<(), DispatchError> {
        let pitch=self.surface.pitch as usize;
        ddraw_encode_bgra(&self.surface,self.palette.as_ref(),pitch,self.bytes_per_pixel,
            &self.original,pixels,&mut self.packed)?;
        let bgra_pitch=self.surface.width as usize*4;
        for (row,&address) in self.rows.iter().enumerate() {
            let color=row*bgra_pitch..(row+1)*bgra_pitch;
            if self.original[color.clone()]!=pixels[color] {
                io.write_bytes(address,&self.packed[row*pitch..(row+1)*pitch])
                    .map_err(DispatchError::GuestIo)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn ddraw_surface_base(crt: &CrtState, handle: u32) -> Option<u32> {
    if crt.ddraw.surfaces.contains_key(&handle) {
        return Some(handle);
    }
    crt.ddraw
        .surface_interfaces
        .get(&handle)
        .map(|interface| interface.base)
        .filter(|base| crt.ddraw.surfaces.contains_key(base))
}

fn ddraw_surface_base_or_self(crt: &CrtState, handle: u32) -> u32 {
    ddraw_surface_base(crt, handle).unwrap_or(handle)
}

fn ddraw_surface_interface_version(crt: &CrtState, handle: u32) -> u8 {
    crt.ddraw
        .surface_interfaces
        .get(&handle)
        .map(|interface| interface.version)
        .unwrap_or(1)
}

fn ddraw_register_surface_interface(crt: &mut CrtState, base: u32) {
    crt.ddraw
        .surface_interfaces
        .insert(base, DdrawSurfaceInterface { base, version: 1 });
}

fn ddraw_surface_interface_handle(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    base: u32,
    version: u8,
) -> Result<u32, DispatchError> {
    if version == 1 {
        crt.ddraw
            .surface_interfaces
            .entry(base)
            .or_insert(DdrawSurfaceInterface { base, version: 1 });
        return Ok(base);
    }
    let existing = crt
        .ddraw
        .surface_interfaces
        .iter()
        .find(|(_, interface)| interface.base == base && interface.version == version)
        .map(|(handle, _)| *handle);
    if let Some(handle) = existing {
        return Ok(handle);
    }
    let vtable = io.read_u32(base).map_err(DispatchError::GuestIo)?;
    let view = io.allocate(8).map_err(DispatchError::GuestIo)?;
    io.write_u32(view, vtable).map_err(DispatchError::GuestIo)?;
    io.write_u32(view + 4, 0).map_err(DispatchError::GuestIo)?;
    crt.ddraw
        .surface_interfaces
        .insert(view, DdrawSurfaceInterface { base, version });
    Ok(view)
}

fn ddraw_surface_addref_interface(io: &mut dyn GuestIo, handle: u32) -> Result<u32, DispatchError> {
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_add(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    Ok(next)
}

fn ddraw_surface_release_interface(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    handle: u32,
) -> Result<u32, DispatchError> {
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_sub(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    if next == 0 {
        let interface = crt
            .ddraw
            .surface_interfaces
            .get(&handle)
            .copied()
            .or_else(|| {
                crt.ddraw
                    .surfaces
                    .contains_key(&handle)
                    .then_some(DdrawSurfaceInterface {
                        base: handle,
                        version: 1,
                    })
            });
        if let Some(interface) = interface {
            let interfaces: Vec<(u32, DdrawSurfaceInterface)> = crt
                .ddraw
                .surface_interfaces
                .iter()
                .map(|(candidate, info)| (*candidate, *info))
                .collect();
            let mut active = false;
            for (candidate, info) in interfaces {
                if info.base != interface.base {
                    continue;
                }
                let current = if candidate == handle {
                    next
                } else {
                    io.read_u32(candidate + 4).map_err(DispatchError::GuestIo)?
                };
                if current != 0 {
                    active = true;
                    break;
                }
            }
            if !active && crt.ddraw.surfaces.contains_key(&interface.base) {
                ddraw_destroy_surface_object(crt, io, interface.base)?;
            }
        }
    }
    Ok(next)
}

/// Internal lifetime pin, deliberately separate from guest COM counts.
#[cfg(feature = "d3d2-prototype")]
pub(crate) fn ddraw_pin_d3d_surface(crt:&mut CrtState,handle:u32)->Result<u32,DispatchError> {
    let base=ddraw_surface_base(crt,handle)
        .ok_or_else(||DispatchError::GuestIo("unknown D3D backing surface".into()))?;
    if !crt.ddraw.d3d_surface_pins.insert(base) {
        return Err(DispatchError::GuestIo("duplicate D3D surface pin".into()));
    }
    Ok(base)
}

#[cfg(feature = "d3d2-prototype")]
pub(crate) fn ddraw_unpin_d3d_surface(crt:&mut CrtState,io:&mut dyn GuestIo,base:u32)->Result<(),DispatchError> {
    if !crt.ddraw.d3d_surface_pins.contains(&base) {
        return Err(DispatchError::GuestIo("unknown D3D surface pin".into()));
    }
    if crt.ddraw.deferred_surface_destruction.contains(&base) {
        // Owner destruction follows existing semantics; a final interface
        // release may instead have been followed by a new AddRef.
        let owner_alive=crt.ddraw.surface_owners.contains_key(&base);
        let mut active=false;
        if owner_alive {
            for (&handle,info) in &crt.ddraw.surface_interfaces {
                if info.base==base && io.read_u32(handle+4).map_err(DispatchError::GuestIo)?!=0 {
                    active=true;
                    break;
                }
            }
        }
        crt.ddraw.d3d_surface_pins.remove(&base);
        if !active { ddraw_destroy_surface_object(crt,io,base)?; }
        else { crt.ddraw.deferred_surface_destruction.remove(&base); }
    } else {
        crt.ddraw.d3d_surface_pins.remove(&base);
    }
    Ok(())
}

fn ddraw_destroy_surface_object(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    base: u32,
) -> Result<(), DispatchError> {
    if crt.ddraw.d3d_surface_pins.contains(&base) {
        crt.ddraw.deferred_surface_destruction.insert(base);
        return Ok(());
    }
    crt.ddraw.deferred_surface_destruction.remove(&base);
    let handles: Vec<u32> = crt
        .ddraw
        .surface_interfaces
        .iter()
        .filter_map(|(handle, interface)| (interface.base == base).then_some(*handle))
        .collect();
    let had_base_interface = crt.ddraw.surface_interfaces.contains_key(&base);
    // Only reclaim allocations recorded by successful creation, never a
    // guest-modifiable vtable pointer or externally supplied test backing.
    let owned=crt.ddraw.surface_allocations.remove(&base);
    if let Some(surface) = crt.ddraw.surfaces.remove(&base) {
        if surface.palette != 0 {
            ddraw_palette_release(crt, io, surface.palette)?;
        }
    }
    crt.ddraw.surface_owners.remove(&base);
    if let Some(clipper) = crt.ddraw.surface_clippers.remove(&base) {
        ddraw_clipper_release(crt, io, clipper)?;
    }
    crt.ddraw.overlay_positions.remove(&base);
    if let Some(dc) = crt.ddraw.surface_dcs.remove(&base) {
        // A surface being destroyed has no destination for writeback.
        // Dispose of its staging handles and memory without rasterizing.
        ddraw_dispose_surface_dc(crt, io, dc)?;
    }
    crt.ddraw.surface_page_locks.remove(&base);
    if crt.ddraw.primary == base {
        crt.ddraw.primary = 0;
    }
    for handle in handles {
        crt.ddraw.surface_interfaces.remove(&handle);
        let _ = io.free(handle);
    }
    if !had_base_interface {
        let _ = io.free(base);
    }
    // Fixtures may use externally provided backing memory. Reclaim only
    // allocations owned by GuestIo, and only after the final backing release.
    if let Some((pixels,vtable))=owned{
        for address in [pixels,vtable]{
            io.free(address).map_err(DispatchError::GuestIo)?;
        }
    }
    for surface in crt.ddraw.surfaces.values_mut() {
        surface.attached.retain(|handle| *handle != base);
    }
    Ok(())
}

fn ddraw_palette_release(
    crt: &mut CrtState, io: &mut dyn GuestIo, handle: u32,
) -> Result<u32, DispatchError> {
    if !crt.ddraw.palettes.contains_key(&handle) {
        return Ok(0);
    }
    let next = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?.saturating_sub(1);
    io.write_u32(handle + 4, next).map_err(DispatchError::GuestIo)?;
    if next == 0 {
        crt.ddraw.palettes.remove(&handle);
        if let Some(vtable) = crt.ddraw.palette_allocations.remove(&handle) {
            io.free(vtable).map_err(DispatchError::GuestIo)?;
            io.free(handle).map_err(DispatchError::GuestIo)?;
        }
    }
    Ok(next)
}

fn ddraw_clipper_addref(io: &mut dyn GuestIo, handle: u32) -> Result<u32, DispatchError> {
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_add(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    Ok(next)
}

fn ddraw_clipper_release(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    handle: u32,
) -> Result<u32, DispatchError> {
    if !crt.ddraw.clippers.contains_key(&handle) {
        return Ok(0);
    }
    let count = io.read_u32(handle + 4).map_err(DispatchError::GuestIo)?;
    let next = count.saturating_sub(1);
    io.write_u32(handle + 4, next)
        .map_err(DispatchError::GuestIo)?;
    if next == 0 {
        crt.ddraw.clippers.remove(&handle);
        let _ = io.free(handle);
    }
    Ok(next)
}

fn ddraw_clipper_method(
    index: usize,
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let this = frame.arguments[0];
    match index {
        0 => {
            let riid_pointer = frame.arguments[1];
            let output = frame.arguments[2];
            if riid_pointer == 0 || output == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            if !crt.ddraw.clippers.contains_key(&this) {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            let riid = io
                .read_bytes(riid_pointer, 16)
                .map_err(DispatchError::GuestIo)?;
            let iid_unknown: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
            let iid_clipper: [u8; 16] = [
                0x85, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b,
                0xe5, 0x60,
            ];
            if riid.as_slice() == iid_unknown.as_slice()
                || riid.as_slice() == iid_clipper.as_slice()
            {
                ddraw_clipper_addref(io, this)?;
                io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(DD_OK))
            } else {
                io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0x8000_4002))
            }
        }
        1 => {
            if !crt.ddraw.clippers.contains_key(&this) {
                return Ok(ProviderReturn::U32(0));
            }
            let count = ddraw_clipper_addref(io, this)?;
            Ok(ProviderReturn::U32(count))
        }
        2 => {
            let count = ddraw_clipper_release(crt, io, this)?;
            Ok(ProviderReturn::U32(count))
        }
        3 => {
            let rect_pointer = frame.arguments[1];
            let clip_list_pointer = frame.arguments[2];
            let size_pointer = frame.arguments[3];
            if size_pointer == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            let Some(clipper) = crt.ddraw.clippers.get(&this).cloned() else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if clipper.window == 0 && clipper.clip_rect.is_none() {
                return Ok(ProviderReturn::U32(DDERR_NOCLIPLIST));
            }
            let bounds = match ddraw_rect_bounds(io, rect_pointer)? {
                Some(rect) => rect,
                None => clipper.clip_rect.unwrap_or((
                    0,
                    0,
                    crt.ddraw.display_width as i32,
                    crt.ddraw.display_height as i32,
                )),
            };
            let capacity = io.read_u32(size_pointer).map_err(DispatchError::GuestIo)?;
            let required = 48u32;
            io.write_u32(size_pointer, required)
                .map_err(DispatchError::GuestIo)?;
            if clip_list_pointer != 0 && capacity >= required {
                let mut data = Vec::with_capacity(required as usize);
                data.extend_from_slice(&32u32.to_le_bytes());
                data.extend_from_slice(&1u32.to_le_bytes());
                data.extend_from_slice(&1u32.to_le_bytes());
                data.extend_from_slice(&16u32.to_le_bytes());
                for value in [bounds.0, bounds.1, bounds.2, bounds.3] {
                    data.extend_from_slice(&value.to_le_bytes());
                }
                for value in [bounds.0, bounds.1, bounds.2, bounds.3] {
                    data.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(clip_list_pointer, &data)
                    .map_err(DispatchError::GuestIo)?;
            }
            Ok(ProviderReturn::U32(DD_OK))
        }
        4 => {
            let output = frame.arguments[1];
            if output == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            let Some(clipper) = crt.ddraw.clippers.get(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            io.write_u32(output, clipper.window)
                .map_err(DispatchError::GuestIo)?;
            Ok(ProviderReturn::U32(DD_OK))
        }
        5 => {
            let Some(clipper) = crt.ddraw.clippers.get_mut(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if clipper.initialized {
                return Ok(ProviderReturn::U32(DDERR_ALREADYINITIALIZED));
            }
            clipper.initialized = true;
            Ok(ProviderReturn::U32(DD_OK))
        }
        6 => {
            let output = frame.arguments[1];
            if output == 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            if !crt.ddraw.clippers.contains_key(&this) {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
            Ok(ProviderReturn::U32(DD_OK))
        }
        7 => {
            let region_pointer = frame.arguments[1];
            let Some(clipper) = crt.ddraw.clippers.get_mut(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if clipper.window != 0 {
                return Ok(ProviderReturn::U32(DDERR_CLIPPERISUSINGHWND));
            }
            if region_pointer == 0 {
                clipper.clip_rect = None;
                return Ok(ProviderReturn::U32(DD_OK));
            }
            let header = io
                .read_bytes(region_pointer, 32)
                .map_err(DispatchError::GuestIo)?;
            let bounds = (
                i32::from_le_bytes([header[16], header[17], header[18], header[19]]),
                i32::from_le_bytes([header[20], header[21], header[22], header[23]]),
                i32::from_le_bytes([header[24], header[25], header[26], header[27]]),
                i32::from_le_bytes([header[28], header[29], header[30], header[31]]),
            );
            clipper.clip_rect = Some(bounds);
            Ok(ProviderReturn::U32(DD_OK))
        }
        8 => {
            let flags = frame.arguments[1];
            let window = frame.arguments[2];
            let Some(clipper) = crt.ddraw.clippers.get_mut(&this) else {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            };
            if flags != 0 {
                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
            }
            clipper.window = window;
            Ok(ProviderReturn::U32(DD_OK))
        }
        _ => Err(DispatchError::GuestIo(format!(
            "unimplemented IDirectDrawClipper method #{index}"
        ))),
    }
}

fn ddraw_surface_get_dc(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    surface_handle: u32,
) -> Result<u32, DispatchError> {
    let surface_handle = ddraw_surface_base_or_self(crt, surface_handle);
    if let Some(existing) = crt.ddraw.surface_dcs.get(&surface_handle).cloned() {
        let Some(mut surface) = crt.ddraw.surfaces.get(&surface_handle).cloned() else {
            return Err(DispatchError::GuestIo(
                "DirectDraw surface DC refers to a missing surface".into(),
            ));
        };
        surface.dc_count = surface.dc_count.saturating_add(1);
        crt.ddraw.surfaces.insert(surface_handle, surface);
        return Ok(existing.hdc);
    }
    let Some(surface) = crt.ddraw.surfaces.get(&surface_handle).cloned() else {
        return Err(DispatchError::GuestIo("invalid DirectDraw surface".into()));
    };
    let palette = crt.ddraw.palettes.get(&surface.palette).cloned();
    let bgra = ddraw_surface_to_bgra(io, &surface, palette.as_ref())?;
    let staging_size = u32::try_from(bgra.len())
        .map_err(|_| DispatchError::GuestIo("GDI staging buffer exceeds 4 GiB".into()))?;
    let staging_pixels = io.allocate(staging_size).map_err(DispatchError::GuestIo)?;
    if let Err(error) = io.write_bytes(staging_pixels, &bgra) {
        let _ = io.free(staging_pixels);
        return Err(DispatchError::GuestIo(error));
    }
    let bitmap = gdi_next_handle(crt);
    let hdc = gdi_next_handle(crt);
    crt.gdi_objects.insert(
        bitmap,
        GdiObject::Bitmap(GdiBitmap {
            width: surface.width as i32,
            height: surface.height as i32,
            bpp: 32,
            pixels: staging_pixels,
        }),
    );
    crt.gdi_objects.insert(
        hdc,
        GdiObject::Dc(GdiDc {
            bitmap,
            hwnd: 0,
            is_window_dc: false,
            font: 0,
            text_color: 0,
            bk_color: 0x00ff_ffff,
            bk_mode: 2,
        }),
    );
    if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
        eprintln!("HUD_GETDC surface={surface_handle:#x} hdc={hdc:#x} pixels={:#x} size={}x{} pitch={} format={:?}", surface.pixels, surface.width, surface.height, surface.pitch, surface.pixel_format);
    }
    crt.ddraw.surface_dcs.insert(
        surface_handle,
        DdrawSurfaceDc {
            hdc,
            bitmap,
            staging_pixels,
        },
    );
    let mut surface = surface;
    surface.dc_count = 1;
    crt.ddraw.surfaces.insert(surface_handle, surface);
    Ok(hdc)
}

fn ddraw_surface_ready_status(crt: &CrtState, surface_handle: u32) -> u32 {
    let surface_handle = ddraw_surface_base_or_self(crt, surface_handle);
    crt.ddraw.surfaces.get(&surface_handle)
        .map_or(DDERR_INVALIDOBJECT, ddraw_backing_ready_status)
}

fn ddraw_backing_ready_status(surface: &DdrawSurface) -> u32 {
    if surface.lost { DDERR_SURFACELOST }
    else if surface.locked || surface.dc_count != 0 { DDERR_SURFACEBUSY }
    else { DD_OK }
}

fn ddraw_dispose_surface_dc(
    crt: &mut CrtState, io: &mut dyn GuestIo, dc: DdrawSurfaceDc,
) -> Result<(), DispatchError> {
    crt.gdi_objects.remove(&dc.hdc);
    crt.gdi_objects.remove(&dc.bitmap);
    crt.gdi_dc_brushes.remove(&dc.hdc);
    // A guest may have selected the staging bitmap into another memory DC.
    // Do not leave a reference to freed backing storage in its selection.
    for object in crt.gdi_objects.values_mut() {
        if let GdiObject::Dc(other) = object {
            if other.bitmap == dc.bitmap { other.bitmap = 0; }
        }
    }
    io.free(dc.staging_pixels).map_err(DispatchError::GuestIo)
}

fn ddraw_surface_release_dc(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    surface_handle: u32,
    hdc: u32,
) -> Result<u32, DispatchError> {
    let surface_handle = ddraw_surface_base_or_self(crt, surface_handle);
    let Some(mut surface) = crt.ddraw.surfaces.get(&surface_handle).cloned() else {
        return Ok(DDERR_INVALIDOBJECT);
    };
    let Some(dc) = crt.ddraw.surface_dcs.get(&surface_handle).cloned() else {
        return Ok(DDERR_INVALIDPARAMS);
    };
    if dc.hdc != hdc || surface.dc_count == 0 {
        return Ok(DDERR_INVALIDPARAMS);
    }
    let next_count = surface.dc_count - 1;
    if next_count == 0 {
        let size = (surface.width as usize)
            .checked_mul(surface.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| DispatchError::GuestIo("GDI staging buffer size overflow".into()))?;
        let bgra = io
            .read_bytes(dc.staging_pixels, size)
            .map_err(DispatchError::GuestIo)?;
        let palette = crt.ddraw.palettes.get(&surface.palette).cloned();
        ddraw_bgra_to_surface(io, &surface, &bgra, palette.as_ref())?;
        if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
            let mut colors = BTreeMap::new();
            for pixel in bgra.chunks_exact(4) {
                *colors
                    .entry([pixel[0], pixel[1], pixel[2]])
                    .or_insert(0usize) += 1;
            }
            let mut colors = colors.into_iter().collect::<Vec<_>>();
            colors.sort_unstable_by_key(|&(_, count)| std::cmp::Reverse(count));
            let packed = io.read_u32(surface.pixels).ok();
            eprintln!("HUD_RELEASEDC surface={surface_handle:#x} hdc={hdc:#x} dominant_bgr={:?} first_packed={packed:x?}", &colors[..colors.len().min(4)]);
        }
        crt.ddraw.surface_dcs.remove(&surface_handle);
        ddraw_dispose_surface_dc(crt, io, dc)?;
    }
    surface.dc_count = next_count;
    crt.ddraw.surfaces.insert(surface_handle, surface);
    Ok(DD_OK)
}

fn ddraw_pixel_format(format: DdrawPixelFormat) -> [u32; 7] {
    // [dwFlags, dwFourCC, dwRGBBitCount, dwRBitMask, dwGBitMask, dwBBitMask, dwABitMask]
    [
        format.flags,
        0,
        format.bit_count,
        format.red_mask,
        format.green_mask,
        format.blue_mask,
        format.alpha_mask,
    ]
}

fn ddraw_write_desc_fields(
    io: &mut dyn GuestIo,
    pointer: u32,
    size: u32,
    flags: u32,
    height: u32,
    width: u32,
    pitch: u32,
    pixel_format: DdrawPixelFormat,
    pixels: Option<u32>,
    caps: u32,
    caps2: u32,
) -> Result<(), DispatchError> {
    io.write_u32(pointer + 4, flags)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(pointer + 8, height)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(pointer + 12, width)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(pointer + 16, pitch)
        .map_err(DispatchError::GuestIo)?;
    if flags & DDSD_LPSURFACE != 0 {
        if let Some(pixels) = pixels {
            io.write_u32(pointer + 36, pixels)
                .map_err(DispatchError::GuestIo)?;
        }
    }
    if flags & DDSD_PIXELFORMAT != 0 {
        io.write_u32(pointer + 72, 32)
            .map_err(DispatchError::GuestIo)?;
        let format = ddraw_pixel_format(pixel_format);
        for (index, value) in format.iter().enumerate() {
            io.write_u32(pointer + 76 + index as u32 * 4, *value)
                .map_err(DispatchError::GuestIo)?;
        }
    }
    if flags & DDSD_CAPS != 0 {
        io.write_u32(pointer + 104, caps)
            .map_err(DispatchError::GuestIo)?;
        if size >= 124 {
            io.write_u32(pointer + 108, caps2)
                .map_err(DispatchError::GuestIo)?;
        }
    }
    Ok(())
}

fn ddraw_clamp_rect(rect: (i32, i32, i32, i32), surface: &DdrawSurface) -> (i32, i32, i32, i32) {
    let max_x = surface.width as i32;
    let max_y = surface.height as i32;
    (
        rect.0.clamp(0, max_x),
        rect.1.clamp(0, max_y),
        rect.2.clamp(0, max_x),
        rect.3.clamp(0, max_y),
    )
}


/* Optional, read-only composition diagnostics. A primary-copy generation
 * groups the scene, overlay blits and flip; sample two generations per 120.
 * Cap operations per generation even if the guest never reaches a flip. */
pub(crate) fn composition_trace_sample(generation: u64, boundary: bool) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("RECOIL_COMPOSITION_TRACE")
        .is_some_and(|value| value != "0")) || generation % 120 >= 2 {
        return false;
    }
    thread_local! {
        static BUDGET: std::cell::Cell<(u64, u32, u32)> = const { std::cell::Cell::new((u64::MAX, 0, 0)) };
    }
    BUDGET.with(|budget| {
        let (last, blits, boundaries) = budget.get();
        let (blits, boundaries) = if last == generation { (blits, boundaries) } else { (0, 0) };
        if boundary {
            if boundaries >= 32 { return false; }
            budget.set((generation, blits, boundaries + 1));
        } else {
            if blits >= 128 { return false; }
            budget.set((generation, blits + 1, boundaries));
        }
        true
    })
}

pub(crate) type CompositionRect = (i32, i32, i32, i32);

/// FNV-1a over packed pixel bytes, excluding pitch padding. Nonzero counts
/// pixels, not bytes. Coordinates are top-down, including GPU readback.
fn composition_signature(bytes: &[u8], pitch: usize, width: u32, height: u32,
    bpp: u32, rect: CompositionRect) -> Option<(u32, usize)> {
    let pixel = ddraw_bpp_bytes(bpp).ok()? as usize;
    let (x0, y0, x1, y1) = rect;
    if x0 < 0 || y0 < 0 || x1 <= x0 || y1 <= y0
        || x1 as u32 > width || y1 as u32 > height
        || pitch < (width as usize).checked_mul(pixel)? {
        return None;
    }
    let mut hash = 2166136261u32;
    let mut nonzero = 0;
    for y in y0 as usize..y1 as usize {
        let row = y.checked_mul(pitch)?;
        let start = row.checked_add((x0 as usize).checked_mul(pixel)?)?;
        let end = row.checked_add((x1 as usize).checked_mul(pixel)?)?;
        for p in bytes.get(start..end)?.chunks_exact(pixel) {
            if p.iter().any(|&b| b != 0) { nonzero += 1; }
            for &b in p { hash = (hash ^ u32::from(b)).wrapping_mul(16777619); }
        }
    }
    Some((hash, nonzero))
}

pub(crate) fn composition_trace_pixels(stage: &str, generation: u64, handle: u32,
    bytes: &[u8], pitch: usize, width: u32, height: u32, bpp: u32,
    region: Option<CompositionRect>) {
    let w = width as i32;
    let h = height as i32;
    let band = (h / 4).max(1);
    let sig = |rect| composition_signature(bytes, pitch, width, height, bpp, rect);
    let fmt = |signature: Option<(u32, usize)>| match signature {
        Some((hash, count)) => format!("{hash:08x}/{count}"),
        None => "unavailable".to_string(),
    };
    let top = fmt(sig((0, 0, w, band)));
    let middle = fmt(sig((0, band, w, h - band)));
    let bottom = fmt(sig((0, h - band, w, h)));
    let selected = fmt(region.and_then(sig));
    eprintln!("COMPOSITION stage={stage} gen={generation} surface={handle:#010x} size={width}x{height} bpp={bpp} pitch={pitch} top={top} middle={middle} bottom={bottom} rect={region:?} selected={selected}");
}

pub(crate) fn composition_trace_surface(io: &dyn GuestIo, stage: &str, generation: u64,
    handle: u32, surface: &DdrawSurface, region: Option<CompositionRect>) {
    let result = (|| {
        if surface.lost || surface.pixels == 0 || surface.width == 0
            || surface.height == 0 || surface.width > 4096 || surface.height > 4096 {
            return None;
        }
        let pitch = surface.pitch as usize;
        let row = (surface.width as usize).checked_mul(ddraw_bpp_bytes(surface.bpp).ok()? as usize)?;
        if pitch < row { return None; }
        let span = pitch.checked_mul(surface.height as usize - 1)?.checked_add(row)?;
        if span > 128 * 1024 * 1024 { return None; }
        io.read_bytes_view(surface.pixels, span).ok()
    })();
    if let Some(bytes) = result {
        composition_trace_pixels(stage, generation, handle, &bytes, surface.pitch as usize,
            surface.width, surface.height, surface.bpp, region);
    } else {
        eprintln!("COMPOSITION stage={stage} gen={generation} surface={handle:#010x} unavailable");
    }
}

fn composition_trace_screen(surface: &DdrawSurface) -> bool {
    surface.caps & DDSCAPS_ZBUFFER == 0 && surface.width >= 320 && surface.height >= 200
}

#[test]
fn composition_signature_ignores_padding_and_counts_pixels() {
    let pitched = [0, 0, 1, 2, 99, 99, 3, 0, 0, 0, 88, 88];
    let tight = [0, 0, 1, 2, 3, 0, 0, 0];
    let rect = (0, 0, 2, 2);
    let signature = composition_signature(&pitched, 6, 2, 2, 16, rect).unwrap();
    assert_eq!(signature.1, 2);
    assert_eq!(Some(signature), composition_signature(&tight, 4, 2, 2, 16, rect));
    assert_ne!(Some(signature), composition_signature(&pitched, 6, 2, 2, 16, (0, 0, 1, 2)));
    assert_eq!(composition_signature(&pitched, 6, 2, 2, 16, (1, 0, 2, 2)).unwrap().1, 1);
    assert!(composition_signature(&pitched[..9], 6, 2, 2, 16, rect).is_none());
    assert!(composition_signature(&pitched, 3, 2, 2, 16, rect).is_none());
    assert!(composition_signature(&pitched, 6, 2, 2, 16, (-1, 0, 2, 2)).is_none());
}

// Recover only an audited direct call above the retail generic sprite
// wrapper. Unknown or indirect return addresses remain unclassified.
fn retail_sprite_origin(io:&dyn GuestIo, frame:&GuestCallFrame)->(Option<u32>,Option<u32>) {
    let parent=frame.argument_base.checked_add(0x44).and_then(|a|io.read_u32(a).ok());
    let origin=if parent==Some(0x0048_f538) {
        frame.argument_base.checked_add(0x5c).and_then(|a|io.read_u32(a).ok())
            .filter(|&ret| {
                let Some(call)=ret.checked_sub(5) else {return false;};
                let Ok(bytes)=io.read_bytes(call,5) else {return false;};
                bytes.len()==5 && bytes[0]==0xe8 &&
                    ret.wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()))==0x0048_f500
            })
    } else {None};
    (parent,origin)
}
fn retail_text_sprite_origin(origin:Option<u32>)->bool {
    matches!(origin,Some(0x004b_b4fe|0x004b_b527))
}
// These render paths already consume object/atlas dimensions. A generic
// post-layout stretch would move their measured bounds (or reticle center).
fn retail_measured_sprite_origin(origin:Option<u32>)->bool {
    retail_text_sprite_origin(origin) || matches!(origin,Some(0x004b_3fe5|0x004b_4023|0x004c_7f9b))
}


 // Only the native launcher-approved effective scale may enable this
 // experimental fallback. In particular a trace flag or environment request
 // alone must never change compatibility-provider drawing semantics.
fn retail_fallback_sprite_rect(
    effective_scale:u32, caller:u32, origin:Option<u32>, self_copy:bool,
    src:&DdrawSurface,dest:&DdrawSurface,raw_src:Option<(i32,i32,i32,i32)>,
    rect:(i32,i32,i32,i32),
)->Option<(i32,i32,i32,i32)> {
    if effective_scale<=100 || caller!=0x004a_6b0d || self_copy
        || retail_measured_sprite_origin(origin) || !composition_trace_screen(dest)
        || src.width>256 || src.height>64
        || raw_src!=Some((0,0,src.width as i32,src.height as i32))
        || rect.0<0 || rect.1<0 || rect.2>dest.width as i32 || rect.3>dest.height as i32
        || rect.2.checked_sub(rect.0)!=Some(src.width as i32)
        || rect.3.checked_sub(rect.1)!=Some(src.height as i32)
    {return None;}
    let scale=crate::native_image::ui_scale_percent(dest.width,dest.height,effective_scale).ok()?;
    if scale<=100 {return None;}
    crate::native_image::ui_sprite_rect(rect,dest.width as i32,dest.height as i32,scale).ok()
}

#[derive(Clone,Copy,Debug)]
struct BltColorKey { low:u32, high:u32 }
impl BltColorKey {
    fn single(value:u32)->Self {Self{low:value,high:value}}
    fn matches(self,pixel:&[u8])->bool {
        if self.low==self.high {return pixel==&self.low.to_le_bytes()[..pixel.len()];}
        let mut packed=[0u8;4];
        packed[..pixel.len()].copy_from_slice(pixel);
        let value=u32::from_le_bytes(packed);
        value>=self.low && value<=self.high
    }
}
fn ddraw_effect_key(io:&dyn GuestIo,fx:u32,offset:u32,bpp:u32)->Result<Option<BltColorKey>,DispatchError> {
    if fx==0 {return Ok(None);}
    let size=io.read_u32(fx).map_err(DispatchError::GuestIo)?;
    if size<offset+8 {return Ok(None);}
    let Some(address)=fx.checked_add(offset) else {return Ok(None);};
    let Some(high_address)=address.checked_add(4) else {return Ok(None);};
    let low=io.read_u32(address).map_err(DispatchError::GuestIo)?;
    let high=io.read_u32(high_address).map_err(DispatchError::GuestIo)?;
    let bits=ddraw_bpp_bytes(bpp)?*8;
    let max=u32::MAX>>(32-bits);
    if low>high || high>max {return Ok(None);}
    Ok(Some(BltColorKey{low,high}))
}
fn ddraw_copy_rect(
    io: &mut dyn GuestIo,
    dest: &DdrawSurface,
    dest_rect: (i32, i32, i32, i32),
    src: &DdrawSurface,
    src_rect: (i32, i32, i32, i32),
    source_key: Option<u32>,
    dest_key: Option<u32>,
) -> Result<(), DispatchError> {
    ddraw_copy_rect_keys(io,dest,dest_rect,src,src_rect,
        source_key.map(BltColorKey::single),dest_key.map(BltColorKey::single))
}
fn ddraw_copy_rect_keys(
    io: &mut dyn GuestIo,
    dest: &DdrawSurface,
    dest_rect: (i32, i32, i32, i32),
    src: &DdrawSurface,
    src_rect: (i32, i32, i32, i32),
    key: Option<BltColorKey>,
    dest_key: Option<BltColorKey>,
) -> Result<(), DispatchError> {
    if dest.bpp != src.bpp {
        return Err(DispatchError::GuestIo(format!(
            "DirectDraw blit between mismatched pixel depths {} -> {}",
            src.bpp, dest.bpp
        )));
    }
    let pixel = ddraw_bpp_bytes(dest.bpp)? as usize;
    let dw = i64::from(dest_rect.2)-i64::from(dest_rect.0);
    let dh = i64::from(dest_rect.3)-i64::from(dest_rect.1);
    let sw = i64::from(src_rect.2)-i64::from(src_rect.0);
    let sh = i64::from(src_rect.3)-i64::from(src_rect.1);
    if dw<=0 || dh<=0 || sw<=0 || sh<=0 {return Ok(());}
    let (dx0,dy0,dx1,dy1)=ddraw_clamp_rect(dest_rect,dest);
    if dx1<=dx0 || dy1<=dy0 {return Ok(());}
    let (sx0,sy0,sx1,sy1)=ddraw_clamp_rect(src_rect,src);
    if sx1<=sx0 || sy1<=sy0 {return Ok(());}
    let address = |surface:&DdrawSurface,x:i32,y:i32| -> Result<u32,DispatchError> {
        let offset=(y as u32).checked_mul(surface.pitch)
            .and_then(|v|v.checked_add((x as u32).checked_mul(pixel as u32)?))
            .ok_or_else(||DispatchError::GuestIo("blit offset overflow".into()))?;
        surface.pixels.checked_add(offset)
            .ok_or_else(||DispatchError::GuestIo("blit address overflow".into()))
    };
    if u64::from(src.pitch)<u64::from(src.width)*pixel as u64
        || u64::from(dest.pitch)<u64::from(dest.width)*pixel as u64 {
        return Err(DispatchError::GuestIo("blit pitch smaller than row".into()));
    }
    let span=|s:&DdrawSurface|u64::from(s.pitch)*u64::from(s.height);
    let overlap=u64::from(src.pixels)<u64::from(dest.pixels)+span(dest)
        && u64::from(dest.pixels)<u64::from(src.pixels)+span(src);
    #[cfg(feature = "d3d2-gpu-test")]
    let copy_started = crate::hw_profile::start();
    let map=|p:i32,d0:i32,s0:i32,ds:i64,ss:i64| -> i64 {
        i64::from(s0)+(((i128::from(p)-i128::from(d0))*i128::from(ss))/i128::from(ds)) as i64
    };
    // Freeze source pixels for overlapping blits, including vertical scrolls.
    let source_row_bytes=(sx1-sx0) as usize*pixel;
    let snapshot=if overlap {
        let mut bytes=Vec::new();
        for y in sy0..sy1 {
            bytes.extend_from_slice(&io.read_bytes(address(src,sx0,y)?,source_row_bytes).map_err(DispatchError::GuestIo)?);
        }
        Some(bytes)
    } else {None};
    // Same-size blits dominate gameplay. Clip paired coordinates and copy
    // contiguous rows without resampling or reading unrelated atlas pixels.
    if dw==sw && dh==sh {
        let left=i64::from(dx0).max(i64::from(dest_rect.0)+i64::from(sx0)-i64::from(src_rect.0));
        let right=i64::from(dx1).min(i64::from(dest_rect.0)+i64::from(sx1)-i64::from(src_rect.0));
        let top=i64::from(dy0).max(i64::from(dest_rect.1)+i64::from(sy0)-i64::from(src_rect.1));
        let bottom=i64::from(dy1).min(i64::from(dest_rect.1)+i64::from(sy1)-i64::from(src_rect.1));
        if left<right && top<bottom {
            let row_bytes=(right-left) as usize*pixel;
            let x=(left-i64::from(dest_rect.0)+i64::from(src_rect.0)) as i32;
            if key.is_none() && dest_key.is_none() && !overlap {
                let sy=(top-i64::from(dest_rect.1)+i64::from(src_rect.1)) as i32;
                io.copy_rows(address(src,x,sy)?,address(dest,left as i32,top as i32)?,
                    src.pitch as usize,dest.pitch as usize,row_bytes,(bottom-top) as usize)
                    .map_err(DispatchError::GuestIo)?;
            } else {
            for y in top..bottom {
                let sy=(y-i64::from(dest_rect.1)+i64::from(src_rect.1)) as i32;
                let mut row=if let Some(bytes)=&snapshot {
                    let start=(sy-sy0) as usize*source_row_bytes+(x-sx0) as usize*pixel;
                    bytes[start..start+row_bytes].to_vec()
                } else {io.read_bytes(address(src,x,sy)?,row_bytes).map_err(DispatchError::GuestIo)?};
                let out=address(dest,left as i32,y as i32)?;
                if key.is_some() || dest_key.is_some() {
                    let before=io.read_bytes(out,row_bytes).map_err(DispatchError::GuestIo)?;
                    for (p,old) in row.chunks_exact_mut(pixel).zip(before.chunks_exact(pixel)) {
                        if key.is_some_and(|k| k.matches(p))
                            || dest_key.is_some_and(|k| !k.matches(old)) {p.copy_from_slice(old);}
                    }
                }
                io.write_bytes(out,&row).map_err(DispatchError::GuestIo)?;
            }
            }
        }
    } else {
        // Preserve the original mapping when clipping either rectangle; never
        // stretch the truncated rectangle or sample pitch padding.
        let row_bytes=(dx1-dx0) as usize*pixel;
        let columns:Vec<_>=(dx0..dx1).map(|x|map(x,dest_rect.0,src_rect.0,dw,sw)).collect();
        let mut cached:Option<(i32,Vec<u8>)>=None;
        for y in dy0..dy1 {
            let sy=map(y,dest_rect.1,src_rect.1,dh,sh);
            if sy<i64::from(sy0) || sy>=i64::from(sy1) {continue;}
            let sy=sy as i32;
            if cached.as_ref().map(|(v,_)|*v)!=Some(sy) {
                let bytes=if let Some(all)=&snapshot {
                    let start=(sy-sy0) as usize*source_row_bytes;
                    all[start..start+source_row_bytes].to_vec()
                } else {io.read_bytes(address(src,sx0,sy)?,source_row_bytes).map_err(DispatchError::GuestIo)?};
                cached=Some((sy,bytes));
            }
            let source=&cached.as_ref().unwrap().1;
            let out=address(dest,dx0,y)?;
            let mut row=io.read_bytes(out,row_bytes).map_err(DispatchError::GuestIo)?;
            for (p,&sx) in row.chunks_exact_mut(pixel).zip(&columns) {
                if sx<i64::from(sx0) || sx>=i64::from(sx1) {continue;}
                let at=(sx-i64::from(sx0)) as usize*pixel;
                let sample=&source[at..at+pixel];
                if key.is_some_and(|k|k.matches(sample)) || dest_key.is_some_and(|k| !k.matches(p)) {continue;}
                p.copy_from_slice(sample);
            }
            io.write_bytes(out,&row).map_err(DispatchError::GuestIo)?;
        }
    }
    #[cfg(feature = "d3d2-gpu-test")]
    crate::hw_profile::copy_done(copy_started);
    Ok(())
}

fn ddraw_fill_rect(
    io: &mut dyn GuestIo,
    dest: &DdrawSurface,
    dest_rect: (i32, i32, i32, i32),
    color: u32,
) -> Result<(), DispatchError> {
    let bytes_per_pixel = ddraw_bpp_bytes(dest.bpp)? as usize;
    let width = (dest_rect.2 - dest_rect.0) as u32;
    let height = (dest_rect.3 - dest_rect.1) as u32;
    if width == 0 || height == 0 {
        return Ok(());
    }
    let pixel = color.to_le_bytes();
    let mut row_data = Vec::with_capacity(width as usize * bytes_per_pixel);
    for _ in 0..width {
        row_data.extend_from_slice(&pixel[..bytes_per_pixel]);
    }
    for row in 0..height {
        let dst_row = (dest_rect.1 as u32)
            .checked_add(row)
            .ok_or_else(|| DispatchError::GuestIo("fill row overflow".into()))?;
        let offset = dst_row
            .checked_mul(dest.pitch)
            .and_then(|value| {
                value.checked_add((dest_rect.0 as u32).checked_mul(bytes_per_pixel as u32)?)
            })
            .ok_or_else(|| DispatchError::GuestIo("fill offset overflow".into()))?;
        let address = dest
            .pixels
            .checked_add(offset)
            .ok_or_else(|| DispatchError::GuestIo("fill address overflow".into()))?;
        io.write_bytes(address, &row_data)
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(())
}

fn ddraw_create_surface_object(
    io: &mut dyn GuestIo,
    width: u32,
    height: u32,
    pixel_format: DdrawPixelFormat,
    caps: u32,
    caps2: u32,
    is_primary: bool,
) -> Result<(u32, DdrawSurface), DispatchError> {
    let bpp = pixel_format.bit_count;
    let pitch = ddraw_pitch(width, bpp)?;
    let size = pitch
        .checked_mul(height)
        .ok_or_else(|| DispatchError::GuestIo("surface allocation overflow".into()))?;
    if size > 64 * 1024 * 1024 {
        return Err(DispatchError::GuestIo(format!(
            "surface allocation too large: {width}x{height}x{bpp}"
        )));
    }
    let pixels = io.allocate(size).map_err(DispatchError::GuestIo)?;
    let zeros = vec![0u8; size as usize];
    io.write_bytes(pixels, &zeros)
        .map_err(DispatchError::GuestIo)?;
    let vtable = io
        .allocate((DDRAW_SURFACE_METHOD_COUNT * 4) as u32)
        .map_err(DispatchError::GuestIo)?;
    for index in 0..DDRAW_SURFACE_METHOD_COUNT {
        let entry = vtable
            .checked_add(index as u32 * 4)
            .ok_or_else(|| DispatchError::GuestIo("surface vtable overflow".into()))?;
        io.write_provider_pointer(entry, ddraw_surface_method_provider_address(index))
            .map_err(DispatchError::GuestIo)?;
    }
    let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
    io.write_u32(object, vtable)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(object.checked_add(4).unwrap(), 1)
        .map_err(DispatchError::GuestIo)?;
    Ok((
        object,
        DdrawSurface {
            width,
            height,
            pitch,
            bpp,
            pixel_format,
            caps,
            caps2,
            pixels,
            locked: false,
            lost: false,
            attached: Vec::new(),
            palette: 0,
            src_color_key: None,
            dest_color_key: None,
            is_primary,
            dc_count: 0,
        },
    ))
}

fn ddraw_release_owned_surfaces(
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
    owner: u32,
) -> Result<(), DispatchError> {
    let surfaces: Vec<u32> = crt
        .ddraw
        .surface_owners
        .iter()
        .filter_map(|(surface, base)| (*base == owner).then_some(*surface))
        .collect();
    for surface in surfaces {
        if crt.ddraw.surfaces.contains_key(&surface) {
            ddraw_destroy_surface_object(crt, io, surface)?;
            if crt.ddraw.d3d_surface_pins.contains(&surface) {
                crt.ddraw.surface_owners.remove(&surface);
            }
        }
    }
    Ok(())
}

fn ensure_dinput_vtables(crt: &mut CrtState, io: &mut dyn GuestIo) -> Result<(), DispatchError> {
    if crt.dinput.interface_vtable == 0 {
        let vtable = io
            .allocate((DINPUT_INTERFACE_METHOD_COUNT * 4) as u32)
            .map_err(DispatchError::GuestIo)?;
        for index in 0..DINPUT_INTERFACE_METHOD_COUNT {
            io.write_provider_pointer(
                vtable
                    .checked_add(index as u32 * 4)
                    .ok_or_else(|| DispatchError::GuestIo("DirectInput vtable overflow".into()))?,
                dinput_interface_method_provider_address(index),
            )
            .map_err(DispatchError::GuestIo)?;
        }
        crt.dinput.interface_vtable = vtable;
    }
    if crt.dinput.device_vtable == 0 {
        let vtable = io
            .allocate((DINPUT_DEVICE_METHOD_COUNT * 4) as u32)
            .map_err(DispatchError::GuestIo)?;
        for index in 0..DINPUT_DEVICE_METHOD_COUNT {
            io.write_provider_pointer(
                vtable.checked_add(index as u32 * 4).ok_or_else(|| {
                    DispatchError::GuestIo("DirectInput device vtable overflow".into())
                })?,
                dinput_device_method_provider_address(index),
            )
            .map_err(DispatchError::GuestIo)?;
        }
        crt.dinput.device_vtable = vtable;
    }
    Ok(())
}

fn dinput_create_a(
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let output = frame.arguments.get(2).copied().unwrap_or(0);
    let version = frame.arguments.get(1).copied().unwrap_or(0);
    let outer = frame.arguments.get(3).copied().unwrap_or(0);
    if output == 0 {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    if outer != 0 {
        return Ok(ProviderReturn::U32(CLASS_E_NOAGGREGATION));
    }
    if !(0x0300..=0x0700).contains(&version) {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    ensure_dinput_vtables(crt, io)?;
    let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
    io.write_u32(object, crt.dinput.interface_vtable)
        .map_err(DispatchError::GuestIo)?;
    io.write_u32(
        object.checked_add(4).ok_or_else(|| {
            DispatchError::GuestIo("DirectInput refcount address overflow".into())
        })?,
        1,
    )
    .map_err(DispatchError::GuestIo)?;
    io.write_u32(output, object)
        .map_err(DispatchError::GuestIo)?;
    crt.dinput.interfaces.insert(object);
    if std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
        eprintln!(
            "DINPUT_CREATEA hinst={:#010x} version={version:#x} object={object:#010x}",
            frame.arguments.first().copied().unwrap_or(0)
        );
    }
    Ok(ProviderReturn::U32(DI_OK))
}

fn dinput_refcount(this: u32, delta: i32, io: &mut dyn GuestIo) -> Result<u32, DispatchError> {
    let count_address = this
        .checked_add(4)
        .ok_or_else(|| DispatchError::GuestIo("DirectInput refcount address overflow".into()))?;
    let count = io.read_u32(count_address).map_err(DispatchError::GuestIo)?;
    let next = if delta >= 0 {
        count.saturating_add(delta as u32)
    } else {
        count.saturating_sub(delta.unsigned_abs())
    };
    io.write_u32(count_address, next)
        .map_err(DispatchError::GuestIo)?;
    Ok(next)
}

fn dinput_interface_method(
    index: usize,
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let this = frame.arguments.first().copied().unwrap_or(0);
    if !crt.dinput.interfaces.contains(&this) {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    let result = match index {
        0 => {
            let iid_pointer = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            if iid_pointer == 0 || output == 0 {
                DIERR_INVALIDPARAM
            } else {
                let iid = io
                    .read_bytes(iid_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                if iid.as_slice() != IID_IUNKNOWN_BYTES && iid.as_slice() != IID_IDIRECTINPUTA_BYTES
                {
                    DIERR_NOINTERFACE
                } else {
                    dinput_refcount(this, 1, io)?;
                    io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                    DI_OK
                }
            }
        }
        1 => return Ok(ProviderReturn::U32(dinput_refcount(this, 1, io)?)),
        2 => {
            let count = dinput_refcount(this, -1, io)?;
            if count == 0 {
                crt.dinput.interfaces.remove(&this);
                io.free(this).map_err(DispatchError::GuestIo)?;
            }
            return Ok(ProviderReturn::U32(count));
        }
        3 => {
            let guid_pointer = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            let outer = frame.arguments.get(3).copied().unwrap_or(0);
            if guid_pointer == 0 || output == 0 {
                DIERR_INVALIDPARAM
            } else if outer != 0 {
                CLASS_E_NOAGGREGATION
            } else {
                let guid_bytes = io
                    .read_bytes(guid_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                let guid: [u8; 16] = guid_bytes
                    .try_into()
                    .map_err(|_| DispatchError::GuestIo("DirectInput GUID size mismatch".into()))?;
                if guid != GUID_SYS_KEYBOARD_BYTES && guid != GUID_SYS_MOUSE_BYTES {
                    DIERR_UNSUPPORTED
                } else {
                    ensure_dinput_vtables(crt, io)?;
                    let device = io.allocate(8).map_err(DispatchError::GuestIo)?;
                    io.write_u32(device, crt.dinput.device_vtable)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(
                        device.checked_add(4).ok_or_else(|| {
                            DispatchError::GuestIo("DirectInput device refcount overflow".into())
                        })?,
                        1,
                    )
                    .map_err(DispatchError::GuestIo)?;
                    io.write_u32(output, device)
                        .map_err(DispatchError::GuestIo)?;
                    crt.dinput.devices.insert(
                        device,
                        DinputDevice {
                            guid,
                            ..DinputDevice::default()
                        },
                    );
                    if std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
                        eprintln!("DINPUT_CREATE_DEVICE guid={guid:02x?} device={device:#010x}");
                    }
                    DI_OK
                }
            }
        }
        4 | 5 | 7 => DI_OK,
        _ => DIERR_UNSUPPORTED,
    };
    Ok(ProviderReturn::U32(result))
}

// Replay relative mouse motion and button transitions through DIMOUSESTATE.
fn replay_mouse(
    replay: &str,
    device: &mut DinputDevice,
    io: &dyn GuestIo,
    bytes: &mut [u8],
) -> Result<(), DispatchError> {
    let Some(event) = replay.split(';').nth(device.mouse_replay_step) else {
        return Ok(());
    };
    let invalid = || DispatchError::GuestIo("expected mouse replay dx,dy,button@screen".into());
    let (fields, screen) = event.split_once('@').ok_or_else(invalid)?;
    let screen =
        parse_injected_u32(screen, "mouse replay screen").map_err(DispatchError::GuestIo)?;
    if active_screen_object(io)? != Some(screen) {
        return Ok(());
    }
    let mut fields = fields.split(',');
    let dx: i32 = fields
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid)?;
    let dy: i32 = fields
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid)?;
    let button = match (fields.next(), fields.next()) {
        (Some("0"), None) => 0,
        (Some("1"), None) => 0x80,
        _ => return Err(invalid()),
    };
    bytes[..4].copy_from_slice(&dx.to_le_bytes());
    bytes[4..8].copy_from_slice(&dy.to_le_bytes());
    bytes[12] = button;
    device.mouse_replay_step += 1;
    eprintln!(
        "DINPUT_MOUSE_REPLAY screen={screen:#010x} dx={dx} dy={dy} left={}",
        button != 0
    );
    Ok(())
}

fn replay_keyboard(
    replay: &str,
    step: usize,
    requested: u32,
    stride: usize,
    time: u32,
    return_address: u32,
    io: &dyn GuestIo,
) -> Result<Vec<u8>, DispatchError> {
    let mut bytes = Vec::new();
    let mut sequence = 0;
    for key in replay.split(';') {
        let invalid = || {
            DispatchError::GuestIo(
                "expected keyboard replay [+|-]scancode@screen with optional /return-address"
                    .into(),
            )
        };
        let (code, target) = key.split_once('@').ok_or_else(invalid)?;
        let (code, transitions): (&str, &[u32]) = if let Some(code) = code.strip_prefix('+') {
            (code, &[0x80])
        } else if let Some(code) = code.strip_prefix('-') {
            (code, &[0])
        } else {
            (code, &[0x80, 0])
        };
        let entry_start = sequence;
        sequence += transitions.len();
        if sequence <= step {
            continue;
        }
        let (screen, caller) = target
            .split_once('/')
            .map_or((target, None), |(screen, caller)| (screen, Some(caller)));
        let screen =
            parse_injected_u32(screen, "keyboard replay screen").map_err(DispatchError::GuestIo)?;
        if active_screen_object(io)? != Some(screen) {
            break;
        }
        if let Some(caller) = caller.filter(|_| step <= entry_start) {
            let expected = parse_injected_u32(caller, "keyboard replay return address")
                .map_err(DispatchError::GuestIo)?;
            if return_address != expected {
                break;
            }
        }
        let code =
            parse_injected_u32(code, "keyboard scan code").map_err(DispatchError::GuestIo)?;
        if code > u8::MAX.into() {
            return Err(invalid());
        }
        for (event, value) in transitions.iter().enumerate() {
            let sequence = entry_start + event;
            if sequence < step || bytes.len() / stride == requested as usize {
                continue;
            }
            bytes.extend_from_slice(&code.to_le_bytes());
            bytes.extend_from_slice(&value.to_le_bytes());
            bytes.extend_from_slice(&time.to_le_bytes());
            bytes.extend_from_slice(&(sequence as u32).to_le_bytes());
            bytes.resize(bytes.len() + stride - 16, 0);
        }
        if bytes.len() / stride == requested as usize {
            break;
        }
    }
    Ok(bytes)
}

fn dinput_device_method(
    index: usize,
    frame: &GuestCallFrame,
    crt: &mut CrtState,
    io: &mut dyn GuestIo,
) -> Result<ProviderReturn, DispatchError> {
    let this = frame.arguments.first().copied().unwrap_or(0);
    if !crt.dinput.devices.contains_key(&this) {
        return Ok(ProviderReturn::U32(DIERR_INVALIDPARAM));
    }
    let result = match index {
        0 => {
            let iid_pointer = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            if iid_pointer == 0 || output == 0 {
                DIERR_INVALIDPARAM
            } else {
                let iid = io
                    .read_bytes(iid_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                if iid.as_slice() != IID_IUNKNOWN_BYTES
                    && iid.as_slice() != IID_IDIRECTINPUTDEVICEA_BYTES
                    && iid.as_slice() != IID_IDIRECTINPUTDEVICE2A_BYTES
                {
                    DIERR_NOINTERFACE
                } else {
                    dinput_refcount(this, 1, io)?;
                    io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                    DI_OK
                }
            }
        }
        1 => return Ok(ProviderReturn::U32(dinput_refcount(this, 1, io)?)),
        2 => {
            let count = dinput_refcount(this, -1, io)?;
            if count == 0 {
                crt.dinput.devices.remove(&this);
                io.free(this).map_err(DispatchError::GuestIo)?;
            }
            return Ok(ProviderReturn::U32(count));
        }
        3 => {
            let output = frame.arguments.get(1).copied().unwrap_or(0);
            if output == 0 {
                DIERR_INVALIDPARAM
            } else {
                let size = io.read_u32(output).map_err(DispatchError::GuestIo)?;
                if size < 4 {
                    DIERR_INVALIDPARAM
                } else {
                    let mut bytes = vec![0; size.min(0x100) as usize];
                    bytes[..4].copy_from_slice(&size.to_le_bytes());
                    io.write_bytes(output, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    DI_OK
                }
            }
        }
        6 => {
            let property = frame.arguments.get(1).copied().unwrap_or(0);
            let header = frame.arguments.get(2).copied().unwrap_or(0);
            if property != 1 || header == 0 {
                DIERR_UNSUPPORTED
            } else {
                let header_size_address = header.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("DirectInput property header address overflow".into())
                })?;
                let data_address = header.checked_add(16).ok_or_else(|| {
                    DispatchError::GuestIo("DirectInput property data address overflow".into())
                })?;
                let size = io.read_u32(header).map_err(DispatchError::GuestIo)?;
                let header_size = io
                    .read_u32(header_size_address)
                    .map_err(DispatchError::GuestIo)?;
                if size < 20 || header_size < 16 {
                    DIERR_INVALIDPARAM
                } else {
                    let buffer_size = io.read_u32(data_address).map_err(DispatchError::GuestIo)?;
                    if let Some(device) = crt.dinput.devices.get_mut(&this) {
                        device.buffer_size = buffer_size;
                    }
                    DI_OK
                }
            }
        }
        7 => {
            crt.dinput.devices.get_mut(&this).unwrap().acquired = true;
            DI_OK
        }
        8 => {
            crt.dinput.devices.get_mut(&this).unwrap().acquired = false;
            DI_OK
        }
        9 => {
            let size = frame.arguments.get(1).copied().unwrap_or(0);
            let output = frame.arguments.get(2).copied().unwrap_or(0);
            if size > 0x10000 || (size != 0 && output == 0) {
                DIERR_INVALIDPARAM
            } else if !crt
                .dinput
                .devices
                .get(&this)
                .is_some_and(|device| device.acquired)
            {
                DIERR_NOTACQUIRED
            } else if size != 0 {
                let device = crt.dinput.devices.get_mut(&this).unwrap();
                let mut bytes = vec![0; size as usize];
                if !device.traced_poll && std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
                    device.traced_poll = true;
                    eprintln!(
                        "DINPUT_FIRST_STATE guid={:02x?} bytes={size} return={:#010x}",
                        device.guid, frame.return_address
                    );
                }
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    if device.guid == GUID_SYS_MOUSE_BYTES && matches!(size, 16 | 20) {
                        live.mouse_state(&mut bytes[..16]);
                    } else if device.guid == GUID_SYS_KEYBOARD_BYTES && size == 256 {
                        bytes.copy_from_slice(&live.keys);
                    }
                    io.write_bytes(output, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(DI_OK));
                }
                if device.guid == GUID_SYS_MOUSE_BYTES && size == 16 {
                    if let Ok(replay) = std::env::var("RECOIL_REPLAY_MOUSE") {
                        replay_mouse(&replay, device, io, &mut bytes)?;
                    }
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                DI_OK
            } else {
                DI_OK
            }
        }
        10 => {
            let object_size = frame.arguments.get(1).copied().unwrap_or(0);
            let count_pointer = frame.arguments.get(3).copied().unwrap_or(0);
            if object_size < 16 || count_pointer == 0 {
                DIERR_INVALIDPARAM
            } else if !crt
                .dinput
                .devices
                .get(&this)
                .is_some_and(|device| device.acquired)
            {
                DIERR_NOTACQUIRED
            } else {
                let device = crt.dinput.devices.get_mut(&this).unwrap();
                let mut count = 0;
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    if device.guid == GUID_SYS_KEYBOARD_BYTES && matches!(object_size, 16 | 20) {
                        let requested =
                            io.read_u32(count_pointer).map_err(DispatchError::GuestIo)?;
                        let bytes = live.keyboard_data(
                            object_size as usize,
                            requested.min(device.buffer_size) as usize,
                            frame.arguments[4] & 1 != 0,
                        );
                        count = bytes.len() as u32 / object_size;
                        if count != 0 && std::env::var_os("RECOIL_DINPUT_TRACE").is_some() {
                            use std::sync::atomic::{AtomicUsize, Ordering};
                            static EVENTS: AtomicUsize = AtomicUsize::new(0);
                            for event in bytes.chunks_exact(object_size as usize) {
                                if EVENTS.fetch_add(1, Ordering::Relaxed) >= 1024 { break; }
                                let field = |offset: usize| u32::from_le_bytes(event[offset..offset+4].try_into().unwrap());
                                eprintln!("DINPUT_KEY caller={:#x} device={this:#x} peek={} code={:#x} value={:#x} time={} seq={}", frame.return_address, frame.arguments[4] & 1 != 0, field(0), field(4), field(8), field(12));
                            }
                        }
                        let output = frame.arguments[2];
                        if output != 0 && count != 0 {
                            io.write_bytes(output, &bytes)
                                .map_err(DispatchError::GuestIo)?;
                        }
                    }
                    io.write_u32(count_pointer, count)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(DI_OK));
                }
                if device.guid == GUID_SYS_KEYBOARD_BYTES && matches!(object_size, 16 | 20) {
                    if let Ok(replay) = std::env::var("RECOIL_REPLAY_KEYS") {
                        let requested =
                            io.read_u32(count_pointer).map_err(DispatchError::GuestIo)?;
                        let bytes = replay_keyboard(
                            &replay,
                            device.key_replay_step,
                            requested.min(device.buffer_size),
                            object_size as usize,
                            crt.message_time,
                            frame.return_address,
                            io,
                        )?;
                        count = bytes.len() as u32 / object_size;
                        let output = frame.arguments[2];
                        if output != 0 && count > 0 {
                            io.write_bytes(output, &bytes)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        if frame.arguments[4] & 1 == 0 {
                            device.key_replay_step += count as usize;
                            if count > 0 {
                                eprintln!("DINPUT_KEYS_REPLAY events={count}");
                            }
                        }
                    }
                }
                io.write_u32(count_pointer, count)
                    .map_err(DispatchError::GuestIo)?;
                DI_OK
            }
        }
        11 => {
            let format = frame.arguments.get(1).copied().unwrap_or(0);
            if format == 0 {
                DIERR_INVALIDPARAM
            } else {
                let header = io.read_bytes(format, 24).map_err(DispatchError::GuestIo)?;
                let size = u32::from_le_bytes(header[0..4].try_into().unwrap());
                let object_size = u32::from_le_bytes(header[4..8].try_into().unwrap());
                let data_size = u32::from_le_bytes(header[12..16].try_into().unwrap());
                let object_count = u32::from_le_bytes(header[16..20].try_into().unwrap());
                let object_array = u32::from_le_bytes(header[20..24].try_into().unwrap());
                if size < 24
                    || object_size < 16
                    || data_size > 0x10000
                    || object_count > 0x1000
                    || (object_count != 0 && object_array == 0)
                {
                    DIERR_INVALIDPARAM
                } else {
                    crt.dinput.devices.get_mut(&this).unwrap().data_size = data_size;
                    DI_OK
                }
            }
        }
        12 => DI_OK,
        13 => {
            let hwnd = frame.arguments.get(1).copied().unwrap_or(0);
            let flags = frame.arguments.get(2).copied().unwrap_or(0);
            let device = crt.dinput.devices.get_mut(&this).unwrap();
            device.cooperative_window = hwnd;
            device.cooperative_flags = flags;
            DI_OK
        }
        15 | 17 => DI_OK,
        25 => {
            if crt
                .dinput
                .devices
                .get(&this)
                .is_some_and(|device| device.acquired)
            {
                DI_OK
            } else {
                DIERR_NOTACQUIRED
            }
        }
        _ => DIERR_UNSUPPORTED,
    };
    Ok(ProviderReturn::U32(result))
}

fn ddraw_create_vtable(io: &mut dyn GuestIo, entries: &[u32]) -> Result<u32, DispatchError> {
    let vtable = io
        .allocate((entries.len() * 4) as u32)
        .map_err(DispatchError::GuestIo)?;
    for (index, address) in entries.iter().enumerate() {
        io.write_provider_pointer(vtable + index as u32 * 4, *address)
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(vtable)
}

fn ddraw_default_pixel_format(bit_count: u32) -> DdrawPixelFormat {
    match bit_count {
        8 => DdrawPixelFormat {
            flags: 0x20,
            bit_count,
            red_mask: 0,
            green_mask: 0,
            blue_mask: 0,
            alpha_mask: 0,
        },
        16 => DdrawPixelFormat {
            flags: 0x40,
            bit_count,
            red_mask: 0xf800,
            green_mask: 0x07e0,
            blue_mask: 0x001f,
            alpha_mask: 0,
        },
        24 => DdrawPixelFormat {
            flags: 0x40,
            bit_count,
            red_mask: 0x00ff_0000,
            green_mask: 0x0000_ff00,
            blue_mask: 0x0000_00ff,
            alpha_mask: 0,
        },
        _ => DdrawPixelFormat {
            flags: 0x40,
            bit_count: 32,
            red_mask: 0x00ff_0000,
            green_mask: 0x0000_ff00,
            blue_mask: 0x0000_00ff,
            alpha_mask: 0,
        },
    }
}

fn ddraw_read_single_color_key(io: &dyn GuestIo, pointer: u32) -> Result<u32, DispatchError> {
    let low = io.read_u32(pointer).map_err(DispatchError::GuestIo)?;
    let high = io.read_u32(pointer + 4).map_err(DispatchError::GuestIo)?;
    if low != high {
        return Err(DispatchError::GuestIo(format!(
            "DirectDraw color-key ranges are not supported (low={low:#x}, high={high:#x})"
        )));
    }
    Ok(low)
}

fn ddraw_surface_descriptor(
    io: &dyn GuestIo,
    pointer: u32,
    display_width: u32,
    display_height: u32,
    display_bpp: u32,
) -> Result<(u32, u32, DdrawPixelFormat, u32, u32, u32), DispatchError> {
    let size = io.read_u32(pointer).map_err(DispatchError::GuestIo)?;
    if size < 108 {
        return Err(DispatchError::GuestIo(format!(
            "DDSURFACEDESC dwSize {size} is smaller than 108"
        )));
    }
    let flags = io.read_u32(pointer + 4).map_err(DispatchError::GuestIo)?;
    let caps = io.read_u32(pointer + 104).map_err(DispatchError::GuestIo)?;
    // DDSURFACEDESC is 108 bytes and ends after the legacy DDSCAPS field.
    // DDSURFACEDESC2 is 124 bytes and extends the capability structure.
    let caps2 = if size >= 124 {
        io.read_u32(pointer + 108).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let back_buffer_count = if flags & DDSD_BACKBUFFERCOUNT != 0 {
        io.read_u32(pointer + 20).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let mut width = if flags & DDSD_WIDTH != 0 {
        io.read_u32(pointer + 12).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let mut height = if flags & DDSD_HEIGHT != 0 {
        io.read_u32(pointer + 8).map_err(DispatchError::GuestIo)?
    } else {
        0
    };
    let mut pixel_format = ddraw_default_pixel_format(display_bpp);
    if flags & DDSD_PIXELFORMAT != 0 {
        let pf_size = io.read_u32(pointer + 72).map_err(DispatchError::GuestIo)?;
        let pf_flags = io.read_u32(pointer + 76).map_err(DispatchError::GuestIo)?;
        let bit_count = io.read_u32(pointer + 84).map_err(DispatchError::GuestIo)?;
        if pf_size < 32 {
            return Err(DispatchError::GuestIo(format!(
                "DDPIXELFORMAT dwSize {pf_size} is smaller than 32"
            )));
        }
        if pf_flags & 0x60 != 0 && matches!(bit_count, 8 | 16 | 24 | 32) {
            let defaults = ddraw_default_pixel_format(bit_count);
            let red_mask = io.read_u32(pointer + 88).map_err(DispatchError::GuestIo)?;
            let green_mask = io.read_u32(pointer + 92).map_err(DispatchError::GuestIo)?;
            let blue_mask = io.read_u32(pointer + 96).map_err(DispatchError::GuestIo)?;
            let alpha_mask = io.read_u32(pointer + 100).map_err(DispatchError::GuestIo)?;
            let use_default_rgb_masks = red_mask == 0 && green_mask == 0 && blue_mask == 0;
            pixel_format = DdrawPixelFormat {
                flags: pf_flags,
                bit_count,
                red_mask: if use_default_rgb_masks {
                    defaults.red_mask
                } else {
                    red_mask
                },
                green_mask: if use_default_rgb_masks {
                    defaults.green_mask
                } else {
                    green_mask
                },
                blue_mask: if use_default_rgb_masks {
                    defaults.blue_mask
                } else {
                    blue_mask
                },
                alpha_mask,
            };
        }
    }
    let bpp = pixel_format.bit_count;
    let is_primary = caps & DDSCAPS_PRIMARYSURFACE != 0;
    if is_primary {
        if width == 0 {
            width = display_width;
        }
        if height == 0 {
            height = display_height;
        }
    } else {
        if width == 0 || height == 0 {
            return Err(DispatchError::GuestIo(format!(
                "CreateSurface offscreen description missing dimensions: {width}x{height}"
            )));
        }
    }
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || !matches!(bpp, 8 | 16 | 24 | 32)
    {
        return Err(DispatchError::GuestIo(format!(
            "CreateSurface invalid geometry {width}x{height}x{bpp}"
        )));
    }
    if back_buffer_count > 8 {
        return Err(DispatchError::GuestIo(format!(
            "CreateSurface back buffer count {back_buffer_count} exceeds limit"
        )));
    }
    Ok((width, height, pixel_format, caps, caps2, back_buffer_count))
}

pub(crate) fn push_guest_message(
    crt: &mut CrtState,
    hwnd: u32,
    message: u32,
    wparam: u32,
    lparam: u32,
) {
    crt.message_time = crt.message_time.wrapping_add(1);
    let time = crt.message_time;
    let (pt_x, pt_y) = crt.last_message_pos;
    crt.message_queue.push_back(GuestMessage {
        hwnd,
        message,
        wparam,
        lparam,
        time,
        pt_x,
        pt_y,
    });
}

fn gdi_next_handle(crt: &mut CrtState) -> u32 {
    let handle = crt.next_object_handle;
    crt.next_object_handle = crt.next_object_handle.saturating_add(4);
    handle
}

fn gdi_delete_object(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    handle: u32,
) -> Result<bool, DispatchError> {
    if handle == 0 || crt.stock_gdi_objects.values().any(|stock| *stock == handle)
        || crt.ddraw.surface_dcs.values().any(|dc| dc.bitmap == handle) {
        return Ok(false);
    }
    if crt.gdi_objects.values().any(|object| match object {
        GdiObject::Dc(dc) => dc.bitmap == handle || dc.font == handle,
        _ => false,
    }) || crt.gdi_dc_brushes.values().any(|brush| *brush == handle)
    {
        return Ok(false);
    }
    match crt.gdi_objects.get(&handle) {
        Some(GdiObject::Bitmap(bitmap)) => {
            if io.allocation_size(bitmap.pixels).is_ok() {
                io.free(bitmap.pixels).map_err(DispatchError::GuestIo)?;
            }
        }
        Some(GdiObject::Font(_)) | Some(GdiObject::Brush(_)) | Some(GdiObject::Other) => {}
        Some(GdiObject::Dc(_)) | None => return Ok(false),
    }
    crt.gdi_objects.remove(&handle);
    Ok(true)
}

fn gdi_delete_dc(crt: &mut CrtState, handle: u32) -> bool {
    // DirectDraw's GetDC owns the staging lifetime until ReleaseDC.
    if crt.ddraw.surface_dcs.values().any(|dc| dc.hdc == handle) { return false; }
    match crt.gdi_objects.get(&handle) {
        Some(GdiObject::Dc(dc)) if !dc.is_window_dc => {
            crt.gdi_objects.remove(&handle);
            crt.gdi_dc_brushes.remove(&handle);
            true
        }
        _ => false,
    }
}

// The verified retail text object creates a fresh LOGFONT at this return
// site. Its two CreateFontIndirectA sites copy an existing LOGFONT via
// GetObjectA, so multiplying those would scale the same font twice.
// The weapon panel publishes a resized seven-image group and its text rectangle
// transactionally. Its subsequent font creation must follow that same decision,
// not the requested global DPI when allocation or layout publication failed.
fn retail_text_effective_scale(io: &dyn GuestIo, frame: &GuestCallFrame, indirect: bool, requested: u32) -> u32 {
    if indirect || frame.return_address != 0x004b_abf9 || !(101..=300).contains(&requested) {
        return requested;
    }
    let read_at = |base: u32, offset: u32| base.checked_add(offset).and_then(|address| io.read_u32(address).ok());
    // CreateFontA's fourteen stack arguments are followed by the saved ESI
    // (the weapon parent) and the outer return from the text virtual method.
    let outer=read_at(frame.argument_base, 60);
    // SHIELD creates its font before loading/validating the panel image.
    // The guarded native parent binder recreates it only after committing
    // the resized background, so failed resize keeps the retail font.
    if outer==Some(0x0040_f642) {
        return 100;
    }
    if outer!=Some(0x0041_3fbd) {
        return requested;
    }
    let Some(parent) = read_at(frame.argument_base, 56).filter(|&p| p != 0) else { return 100; };
    let Some(text) = parent.checked_add(0xe0) else { return 100; };
    if read_at(text, 0) != Some(0x004d_3a88) {
        return 100;
    }
    // The verified weapon layout sets the embedded text object's RECT height
    // to 12 at retail scale and rounds that extent once at effective DPI.
    let (Some(top), Some(bottom)) = (read_at(text, 0x24), read_at(text, 0x2c)) else { return 100; };
    let height = (bottom as i32).checked_sub(top as i32);
    let scaled = (12 * requested + 50) / 100;
    if scaled != 12 && height == Some(scaled as i32) { requested } else { 100 }
}

// The verified briefing binder passes WORDWRAP as a zero-origin RECT to
// the text object's virtual +0x6c (40bec0), then calls its CreateFontA
// method. Scale the local wrap extent together with the font so the
// original line capacity does not shrink solely due to DPI. Keep the
// retail position, and decline the paired resize if it cannot fit within
// the actual render area. Only the verified explicit text binder is used.
fn retail_explicit_text_wrap_scale(io:&mut dyn GuestIo,crt:&CrtState,frame:&GuestCallFrame,
    indirect:bool,requested:u32,original:(i32,i32))->u32 {
    if indirect || frame.return_address!=0x004b_abf9 || !(101..=300).contains(&requested) {
        return requested;
    }
    let read=|io:&dyn GuestIo,base:u32,off:u32|base.checked_add(off).and_then(|p|io.read_u32(p).ok());
    let stack=frame.argument_base;
    // 4ba0e0 reserves 32 bytes and saves four registers. Its seven font
    // arguments plus saved ESI and fourteen GDI arguments put the binder
    // return at +140, the object argument at +148 and the local wrap RECT
    // at +108. These return addresses are the direct CALL sites to 4ba0e0
    // in the supplied retail executable, including menus and briefing.
    // The object identity and plain-text vtable are verified below.
    if read(io,stack,60)!=Some(0x004b_a20e) ||
        !matches!(read(io,stack,140),Some(0x0040_3abd|0x0040_3ad1|0x0040_3ae5|0x0040_3af9|
            0x0040_3b0d|0x0040_3b21|0x0040_3b35|0x0040_3b49|
            0x0040_3b5d|0x0040_3b71|0x0040_3b85|0x0040_3b99|
            0x0040_a874|0x0040_a888|0x0041_9d4b|0x0041_9d5f|
            0x0043_4876|0x0043_4d86|0x004b_f18a|0x004b_f19e)) {
        return requested;
    }
    let Some(object)=read(io,stack,148).filter(|&p|p!=0) else{return 100;};
    if read(io,stack,56)!=Some(object) || read(io,object,0)!=Some(0x004d_3a88) {
        return 100;
    }
    if read(io,object,0x278)==Some(0){return requested;}
    if read(io,object,0x278)!=Some(1){return 100;}
    // Use the fresh local RECT as the reference; if the same object
    // already contains that exact scaled extent, keep it without scaling
    // twice. Do not modify a different or repurposed object rectangle.
    let Some(address)=object.checked_add(0x27c) else{return 100;};
    let Some(local)=stack.checked_add(108) else{return 100;};
    let Ok(raw)=io.read_bytes(address,16) else{return 100;};
    let Ok(reference)=io.read_bytes(local,16) else{return 100;};
    if raw.len()!=16 || reference.len()!=16 {return 100;}
    let word=|i:usize|i32::from_le_bytes(reference[i..i+4].try_into().unwrap());
    let (w,h)=(word(8),word(12));
    if word(0)!=0 || word(4)!=0 || w<=0 || h<=0 || w>4096 || h>4096 {return 100;}
    if retail_text_font_dimensions(frame.return_address,false,requested,original.0,original.1)==original{
        return 100;
    }
    let (Some(x),Some(y))=(read(io,object,0x14),read(io,object,0x18)) else{return 100;};
    let (x,y)=(x as i32,y as i32);
    let (width,height)=crt.ddraw.surfaces.get(&crt.ddraw.primary)
        .map_or((crt.ddraw.display_width,crt.ddraw.display_height),|s|(s.width,s.height));
    let extent=|n:i32|((i64::from(n)*i64::from(requested)+50)/100) as i32;
    let (sw,sh)=(extent(w),extent(h));
    if x<0 || y<0 || sw>4096 || sh>4096 ||
        i64::from(x)+i64::from(sw)>i64::from(width) ||
        i64::from(y)+i64::from(sh)>i64::from(height) {
        return 100;
    }
    let mut scaled=reference.clone();
    scaled[8..12].copy_from_slice(&sw.to_le_bytes());
    scaled[12..16].copy_from_slice(&sh.to_le_bytes());
    if raw==scaled{return requested;}
    if raw!=reference{return 100;}
    if io.update_bytes(address,16,&mut |bytes|{
        if &*bytes!=raw.as_slice(){return Err("briefing WORDWRAP changed before DPI publication".into());}
        bytes.copy_from_slice(&scaled);
        Ok(())
    }).is_err(){return 100;}
    requested
}

fn retail_text_font_dimensions(caller:u32, indirect:bool, scale:u32, height:i32, width:i32)->(i32,i32) {
    if caller!=0x004b_abf9 || indirect || !(101..=300).contains(&scale) {
        return (height,width);
    }
    let scaled=|value:i32| {
        let n=i64::from(value)*i64::from(scale);
        let rounded=if n<0 {(n-50)/100} else {(n+50)/100};
        i32::try_from(rounded).ok()
    };
    // Bound the opt-in path to the existing system-font backend's size
    // limit, leave an unusually large guest font unchanged.
    match (scaled(height),scaled(width)) {
        (Some(h),Some(w)) if h.unsigned_abs()<=128 && w.unsigned_abs()<=128 => (h,w),
        _=>(height,width),
    }
}

fn gdi_font_metrics(crt: &CrtState, dc: u32) -> (i32, i32) {
    if let Some(GdiObject::Dc(state)) = crt.gdi_objects.get(&dc) {
        if let Some(GdiObject::Font(font)) = crt.gdi_objects.get(&state.font) {
            let height = font.height.saturating_abs().clamp(8, 4096);
            let width = if font.width == 0 {
                (height / 2).max(4)
            } else {
                font.width.saturating_abs().clamp(1, 4096)
            };
            return (height, width);
        }
    }
    (16, 8)
}

// Bound diagnostics independently of the broad native API trace.
fn gdi_font_trace() -> bool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    std::env::var_os("RECOIL_HUD_TRACE").is_some() && COUNT.fetch_add(1, Ordering::Relaxed) < 512
}

fn gdi_system_font(crt: &CrtState, hdc: u32) -> Option<std::sync::Arc<crate::system_font::Font>> {
    let GdiObject::Dc(dc) = crt.gdi_objects.get(&hdc)? else { return None; };
    let GdiObject::Font(font) = crt.gdi_objects.get(&dc.font)? else { return None; };
    crate::system_font::selected(&crate::system_font::Request {
        family:font.facename.clone(), height:font.height, width:font.width,
        weight:font.weight, italic:font.italic, charset:font.charset,
    })
}

fn gdi_text_metrics(crt: &CrtState, hdc: u32) -> Option<[u8; 56]> {
    let GdiObject::Dc(dc) = crt.gdi_objects.get(&hdc)? else {
        return None;
    };
    let (height, width) = gdi_font_metrics(crt, hdc);
    let font = match crt.gdi_objects.get(&dc.font) {
        Some(GdiObject::Font(font)) => Some(font),
        _ => None,
    };
    let system = gdi_system_font(crt, hdc);
    let weight = font.map(|font| font.weight).unwrap_or(400);
    let italic = font.is_some_and(|font| font.italic);
    let mut raw = [0u8; 56];
    let mut fields: [(usize, i32); 8] = [
        (0, height),
        (4, height - (height / 4).max(1)),
        (8, (height / 4).max(1)),
        (12, 0),
        (16, 0),
        (20, width),
        (24, width),
        (28, weight),
    ];
    if let Some(f) = system {
        let m = f.metrics;
        fields = [(0,m.height),(4,m.ascent),(8,m.descent),(12,m.internal_leading),
            (16,m.external_leading),(20,m.average),(24,m.max_advance),(28,weight)];
    }
    for (offset, value) in fields {
        raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    raw[44] = 32;
    raw[45] = 255;
    raw[46] = b'?';
    raw[47] = b' ';
    raw[48] = u8::from(italic);
    raw[52] = font.map_or(0, |f| f.charset);
    Some(raw)
}

pub(crate) fn gdi_glyph_rows(byte: u8) -> [u8; 7] {
    let character = byte as char;
    match character {
        'a' => [0,0,14,1,15,17,15],
        'b' => [16,16,22,25,17,17,30],
        'c' => [0,0,14,16,16,17,14],
        'd' => [1,1,13,19,17,17,15],
        'e' => [0,0,14,17,31,16,14],
        'f' => [6,9,8,28,8,8,8],
        'g' => [0,0,15,17,15,1,14],
        'h' => [16,16,22,25,17,17,17],
        'i' => [4,0,12,4,4,4,14],
        'j' => [2,0,6,2,2,18,12],
        'k' => [16,16,18,20,24,20,18],
        'l' => [12,4,4,4,4,4,14],
        'm' => [0,0,26,21,21,21,21],
        'n' => [0,0,22,25,17,17,17],
        'o' => [0,0,14,17,17,17,14],
        'p' => [0,0,30,17,30,16,16],
        'q' => [0,0,15,17,15,1,1],
        'r' => [0,0,22,25,16,16,16],
        's' => [0,0,15,16,14,1,30],
        't' => [8,8,28,8,8,9,6],
        'u' => [0,0,17,17,17,19,13],
        'v' => [0,0,17,17,17,10,4],
        'w' => [0,0,17,17,21,21,10],
        'x' => [0,0,17,10,4,10,17],
        'y' => [0,0,17,17,15,1,14],
        'z' => [0,0,31,2,4,8,31],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01111, 0b10000, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110,
        ],
        '6' => [
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ',' => [0, 0, 0, 0, 0b01100, 0b01100, 0b01000],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        ';' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0b01000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '\\' => [
            0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '=' => [0, 0b11111, 0, 0b11111, 0, 0, 0],
        '\'' => [0b00100, 0b00100, 0b00010, 0, 0, 0, 0],
        '"' => [0b01010, 0b01010, 0b00100, 0, 0, 0, 0],
        ' ' => [0; 7],
        _ => [
            0b11111, 0b10001, 0b10101, 0b10101, 0b10101, 0b10001, 0b11111,
        ],
    }
}

fn gdi_character_width(byte: u8, nominal_width: i32) -> i32 {
    match byte {
        b' ' => (nominal_width / 2).max(1),
        b'i' | b'I' | b'l' | b'L' => ((i64::from(nominal_width) * 2 / 3) as i32).max(1),
        _ => nominal_width.max(1),
    }
}

fn gdi_measure_text(raw: &[u8], nominal_width: i32) -> i32 {
    raw.iter().fold(0i32, |width, byte| {
        width.saturating_add(gdi_character_width(*byte, nominal_width))
    })
}

fn gdi_color_bgra(color: u32) -> [u8; 4] {
    [
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
        0xff,
    ]
}

// Legacy Win32 menus use the same fixed-cell geometry for the framebuffer
// fallback and the host overlay. Only verified native UI scale is published
// in CrtState; original/small render modes retain 100 percent.
pub(crate) fn legacy_menu_scale(crt:&CrtState,width:u32,height:u32)->u32 {
    crate::native_image::ui_scale_percent(width,height,crt.retail_ui_scale).unwrap_or(100)
}
pub(crate) fn legacy_menu_px(value:i32,scale:u32)->i32 {
    ((i64::from(value)*i64::from(scale)+50)/100).clamp(0,i64::from(i32::MAX)) as i32
}
pub(crate) fn legacy_menu_label(text:&str)->(Vec<u8>,Vec<usize>) {
    let mut lines=gdi_layout_text(text.as_bytes(),0x20,i32::MAX,|_|8);
    lines.pop().map(|line|(line.bytes,line.prefixes)).unwrap_or_default()
}
pub(crate) fn legacy_menu_label_width(text:&str,scale:u32)->i32 {
    let (bytes,_)=legacy_menu_label(text);
    legacy_menu_px((bytes.len().min((i32::MAX/8) as usize) as i32)*8,scale)
}

fn draw_menu_bar_surface_original(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    hwnd: u32,
) -> Result<bool, DispatchError> {
    let menu_handle = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
    let Some(menu) = crt.menus.get(&menu_handle).cloned() else {
        return Ok(menu_handle == 0);
    };
    let Some(surface) = crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned() else {
        return Ok(true);
    };
    if surface.width == 0 || surface.height == 0 || surface.pixels == 0 {
        return Ok(true);
    }
    let hdc = gdi_next_handle(crt);
    crt.gdi_objects.insert(
        hdc,
        GdiObject::Dc(GdiDc {
            bitmap: 0,
            hwnd,
            is_window_dc: true,
            font: 0,
            text_color: 0x0000_0000,
            bk_color: 0x00c0_c0c0,
            bk_mode: 2,
        }),
    );
    let width = surface.width.min(i32::MAX as u32) as i32;
    let height = surface.height.min(24) as i32;
    let blank = vec![b' '; ((width.max(0) / 8).min(4096)) as usize];
    let mut result = Ok(());
    if !blank.is_empty() {
        if let Err(error) =
            gdi_draw_text(io, crt, hdc, &blank, (0, 0, width, height), 0, 0x20 | 0x100)
        {
            result = Err(error);
        }
    }
    if result.is_ok() {
        if let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() {
            dc.bk_mode = 1;
            crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
        }
        let mut x = 8i32;
        for item in &menu.items {
            if item.text.is_empty() || item.submenu.is_none() {
                continue;
            }
            let item_width = gdi_measure_text(item.text.as_bytes(), 8).saturating_add(20);
            let left = x;
            let right = left.saturating_add(item_width);
            if let Err(error) = gdi_draw_text(
                io,
                crt,
                hdc,
                item.text.as_bytes(),
                (left, 0, right, height),
                0,
                0x20 | 0x04,
            )
            .map(|_| ())
            {
                result = Err(error);
                break;
            }
            x = right;
        }
    }
    crt.gdi_objects.remove(&hdc);
    result?;
    if menu_trace_enabled() {
        eprintln!(
            "MENU_DRAW hwnd={hwnd:#010x} menu={menu_handle:#010x} captions={} width={width} height={height}",
            menu.items.iter().filter(|item| item.submenu.is_some()).count()
        );
    }
    Ok(true)
}

fn draw_menu_bar_surface(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    hwnd: u32,
) -> Result<bool, DispatchError> {
    let menu_handle = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
    let Some(menu) = crt.menus.get(&menu_handle).cloned() else {
        return Ok(menu_handle == 0);
    };
    let Some(surface) = crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned() else {
        return Ok(true);
    };
    if surface.width == 0 || surface.height == 0 || surface.pixels == 0 {
        return Ok(true);
    }
    let scale=legacy_menu_scale(crt,surface.width,surface.height);
    if scale==100 {return draw_menu_bar_surface_original(io,crt,hwnd);}
    let px=|v|legacy_menu_px(v,scale);
    let width=surface.width as i32;
    let height=(surface.height as i32).min(px(24));
    let palette=crt.ddraw.palettes.get(&surface.palette).cloned();
    let region=GdiTextRegion::read(io,surface,palette,(0,0,width,height))?;
    let mut pixels=region.original.clone();
    // Paint only the menu bar, never the rest of the frame. The shared
    // overlay uses these exact same cell advances and scaled bar height.
    let mut fill=|l:i32,t:i32,r:i32,b:i32,shade:u8| {
        for y in t.max(0)..b.min(height) {
            for x in l.max(0)..r.min(width) {
                let at=(y as usize*width as usize+x as usize)*4;
                pixels[at..at+4].copy_from_slice(&[shade,shade,shade,255]);
            }
        }
    };
    fill(0,0,width,height,192);
    let mut x=px(8);
    for item in &menu.items {
        let (bytes,prefixes)=legacy_menu_label(&item.text);
        let shade=if item.flags&3!=0 {120} else {0};
        if item.flags&0x800==0 {
            for (index,byte) in bytes.iter().copied().enumerate() {
                let cell=x.saturating_add(px(8)).saturating_add(px((index as i32).saturating_mul(8)));
                for (row,bits) in gdi_glyph_rows(byte).into_iter().enumerate() {
                    for col in 0..5 {
                        if bits&(1<<(4-col))!=0 {
                            fill(cell.saturating_add(px(col)),px(5+row as i32),cell.saturating_add(px(col+1)),px(6+row as i32),shade);
                        }
                    }
                }
                if prefixes.binary_search(&index).is_ok() {
                    fill(cell,px(13),cell.saturating_add(px(5)),px(14),shade);
                }
            }
        }
        x=x.saturating_add(legacy_menu_label_width(&item.text,scale)).saturating_add(px(20));
        if x>=width {break;}
    }
    region.write(io,&pixels)?;
    if menu_trace_enabled() {
        eprintln!("MENU_DRAW hwnd={hwnd:#010x} menu={menu_handle:#010x} width={width} height={height} scale={scale}");
    }
    Ok(true)
}

/// Rasterize monochrome host glyphs into the existing BGRA staging surface.
fn gdi_line_can_reach_clip(y:i32,clip_bottom:i32,upper_overhang:i32)->bool{
    y.saturating_sub(upper_overhang)<clip_bottom
}

fn gdi_raster_system_line(pixels: &mut [u8], width: usize, clip: (i32,i32,i32,i32),
    x: i32, y: i32, bytes: &[u8], font: &crate::system_font::Font,
    color: [u8;4], background: Option<[u8;4]>) {
    let (left, top, right, bottom) = clip;
    let mut put = |px: i32, py: i32, c: [u8;4]| {
        if px >= left && px < right && py >= top && py < bottom && px >= 0 && py >= 0 {
            let at = (py as usize).checked_mul(width).and_then(|v| v.checked_add(px as usize))
                .and_then(|v| v.checked_mul(4));
            if let Some(at) = at {
                if let Some(dst) = pixels.get_mut(at..at.saturating_add(4)) { dst.copy_from_slice(&c); }
            }
        }
    };
    if let Some(bg) = background {
        let end = x.saturating_add(font.measure(bytes));
        for py in y.max(top)..y.saturating_add(font.metrics.height).min(bottom) {
            for px in x.max(left)..end.min(right) { put(px,py,bg); }
        }
    }
    let baseline = y.saturating_add(font.metrics.ascent);
    let mut pen = x;
    for &byte in bytes {
        if let Some(g) = font.glyph(byte) {
            let gx = pen.saturating_add(g.left);
            let gy = baseline.saturating_sub(g.top);
            for row in 0..g.rows {
                for col in 0..g.width {
                    if g.pixels[row*g.width+col] != 0 {
                        put(gx.saturating_add(col as i32),gy.saturating_add(row as i32),color);
                    }
                }
            }
        }
        pen = pen.saturating_add(font.advance(byte));
        if pen > right.saturating_add(256) { break; }
    }
}

// Layout is independent of the destination pixels: CALCRECT and the shadow
// and foreground passes all consume exactly the same byte advances.
#[derive(Debug, PartialEq, Eq)]
struct GdiTextLine {
    bytes: Vec<u8>,
    width: i32,
    prefixes: Vec<usize>,
}

fn gdi_layout_text(raw: &[u8], flags: u32, available: i32,
    advance: impl Fn(u8) -> i32) -> Vec<GdiTextLine> {
    const DT_WORDBREAK: u32 = 0x10;
    const DT_SINGLELINE: u32 = 0x20;
    const DT_NOPREFIX: u32 = 0x800;
    const DT_HIDEPREFIX: u32 = 0x0010_0000;
    let measure = |bytes: &[u8]| bytes.iter().fold(0i32, |sum, &b|
        sum.saturating_add(advance(b).max(0)));
    let mut lines = Vec::new();
    if raw.is_empty() { return lines; }
    // Treat CRLF as one break and lone CR/LF as breaks too.
    let mut normalized = Vec::with_capacity(raw.len());
    let mut prefixes=Vec::new();
    let mut at = 0;
    while at < raw.len() {
        let mut b = raw[at];
        at += 1;
        if b==b'&' && flags&DT_NOPREFIX==0 {
            let Some(&next)=raw.get(at) else {break;};
            if next==b'&' {at+=1;}
            else if next==b'\r' || next==b'\n' {continue;}
            else {
                if flags&DT_HIDEPREFIX==0 {prefixes.push(normalized.len());}
                b=next;
                at+=1;
            }
        }
        if b == b'\r' && raw.get(at) == Some(&b'\n') { at += 1; }
        normalized.push(if b == b'\r' || b == b'\n' { b'\n' } else { b });
    }
    if flags & DT_SINGLELINE != 0 {
        for b in &mut normalized { if *b == b'\n' { *b = b' '; } }
    }
    let mut emit=|start:usize,end:usize| {
        let bytes=&normalized[start..end];
        lines.push(GdiTextLine{bytes:bytes.to_vec(),width:measure(bytes),
            prefixes:prefixes[prefixes.partition_point(|&i|i<start)..prefixes.partition_point(|&i|i<end)].iter().map(|&i|i-start).collect()});
    };
    if flags & DT_SINGLELINE != 0 {
        emit(0,normalized.len());
        return lines;
    }
    let limit = available.max(0);
    let separator = |b: u8| b == b' ' || b == b'\t';
    let mut offset=0;
    for paragraph in normalized.split(|&b| b == b'\n') {
        let base=offset;
        offset+=paragraph.len()+1;
        if flags & DT_WORDBREAK == 0 {
            emit(base,base+paragraph.len());
            continue;
        }
        // Keep a long word intact (CALCRECT can grow to its width); discard
        // only separators at a soft break, not explicit blank lines/indent.
        let mut start = 0;
        let mut end = 0;
        let mut line_width = 0i32;
        let mut has_word = false;
        let mut cursor = 0;
        while cursor < paragraph.len() {
            let gap = cursor;
            while cursor < paragraph.len() && separator(paragraph[cursor]) { cursor += 1; }
            let word_start = cursor;
            while cursor < paragraph.len() && !separator(paragraph[cursor]) { cursor += 1; }
            if word_start == cursor { break; } // trailing whitespace
            let added = measure(&paragraph[gap..cursor]);
            if has_word && line_width.saturating_add(added) > limit {
                emit(base+start,base+end);
                start = word_start;
                line_width = measure(&paragraph[word_start..cursor]);
            } else {
                line_width = line_width.saturating_add(added);
            }
            has_word = true;
            end = cursor;
        }
        // Trailing separators must not inflate an otherwise fitting wrapped line.
        let tail_end = if has_word && line_width.saturating_add(measure(&paragraph[end..])) > limit { end } else { paragraph.len() };
        emit(base+start,base+tail_end);
    }
    lines
}

// Draw the accelerator at the measured character cell, clipped exactly
// like the text itself. Use the actual font advances rather than byte count.
fn gdi_raster_prefixes(pixels:&mut [u8], width:usize, clip:(i32,i32,i32,i32),
    x:i32, y:i32, line:&GdiTextLine, advance:impl Fn(u8)->i32, color:[u8;4]) {
    if line.prefixes.is_empty() || y<clip.1 || y>=clip.3 || y<0 {return;}
    let mut pen=x;
    for (index,&byte) in line.bytes.iter().enumerate() {
        let end=pen.saturating_add(advance(byte).max(0));
        if line.prefixes.binary_search(&index).is_ok() {
            for px in pen.max(clip.0).max(0)..end.min(clip.2) {
                let at=(y as usize).checked_mul(width).and_then(|v|v.checked_add(px as usize)).and_then(|v|v.checked_mul(4));
                if let Some(at)=at {
                    if let Some(dst)=pixels.get_mut(at..at.saturating_add(4)){dst.copy_from_slice(&color);}
                }
            }
        }
        pen=end;
    }
}

fn gdi_layout_height(lines: usize, cell_height: i32, external_leading: i32, flags: u32) -> i32 {
    let step = cell_height.saturating_add(if flags & 0x200 != 0 { external_leading } else { 0 }).max(1);
    step.saturating_mul(i32::try_from(lines).unwrap_or(i32::MAX))
}

// Keep the raw ANSI input legible without UTF-8 loss or embedded terminal escapes.
fn hud_ansi_preview(bytes: &[u8]) -> String {
    bytes.iter().take(512).flat_map(|&b| std::ascii::escape_default(b)).map(char::from).collect()
}

fn hud_draw_trace(caller: u32, flags: u32, raw: &[u8]) -> bool {
    use std::hash::{Hash, Hasher};
    if std::env::var_os("RECOIL_TEXT_TRACE").is_none() { return false; }
    // Avoid consuming the entire trace budget on repeated menu/HUD frames.
    thread_local! {
        static SEEN: std::cell::RefCell<BTreeSet<(u32,u32,u64)>> = std::cell::RefCell::new(BTreeSet::new());
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    raw.hash(&mut hash);
    let key = (caller,flags,hash.finish());
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        seen.len() < 2048 && seen.insert(key)
    })
}

fn hud_text_trace(kind: u8) -> bool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static FORMAT: AtomicUsize = AtomicUsize::new(0);
    static RESOURCE: AtomicUsize = AtomicUsize::new(0);
    if std::env::var_os("RECOIL_TEXT_TRACE").is_none() { return false; }
    let counter = match kind { 1 => &FORMAT, _ => &RESOURCE };
    counter.fetch_add(1, Ordering::Relaxed) < 2048
}

// The same signed origins are used by rasterization and by the tight
// window-DC staging region. NOCLIP disables the requested RECT, not the
// actual surface bounds. Signed alignment also handles a too-small cell.
fn gdi_text_start_y(bounds:(i32,i32,i32,i32),flags:u32,height:i32)->i32 {
    if flags&0x20==0{return bounds.1;}
    let spare=bounds.3.saturating_sub(bounds.1).saturating_sub(height);
    bounds.1.saturating_add(if flags&4!=0 {spare/2} else if flags&8!=0 {spare} else {0})
}
fn gdi_text_line_x(bounds:(i32,i32,i32,i32),flags:u32,width:i32)->i32{
    if flags&1!=0 {bounds.0.saturating_add(bounds.2.saturating_sub(bounds.0).saturating_sub(width)/2)}
    else if flags&2!=0 {bounds.2.saturating_sub(width)} else {bounds.0}
}
fn gdi_unclipped_text_bounds(lines:&[GdiTextLine],bounds:(i32,i32,i32,i32),flags:u32,
    font_height:i32,line_height:i32,font:Option<&crate::system_font::Font>)->Option<(i32,i32,i32,i32)>{
    let start=gdi_text_start_y(bounds,flags,font_height);
    let mut region:Option<(i32,i32,i32,i32)>=None;
    let mut include=|r:(i32,i32,i32,i32)| {
        if r.2<=r.0||r.3<=r.1{return;}
        region=Some(match region {
            Some(old)=>(old.0.min(r.0),old.1.min(r.1),old.2.max(r.2),old.3.max(r.3)),
            None=>r,
        });
    };
    for (index,line) in lines.iter().enumerate(){
        let x=gdi_text_line_x(bounds,flags,line.width);
        let y=start.saturating_add((index as i32).saturating_mul(line_height));
        // Includes opaque cell backgrounds and accelerator underlines.
        include((x,y,x.saturating_add(line.width),y.saturating_add(font_height)));
        if let Some(font)=font{
            let baseline=y.saturating_add(font.metrics.ascent);
            let mut pen=x;
            for &byte in &line.bytes {
                if let Some(g)=font.glyph(byte){
                    let gx=pen.saturating_add(g.left);
                    let gy=baseline.saturating_sub(g.top);
                    include((gx,gy,gx.saturating_add(g.width as i32),gy.saturating_add(g.rows as i32)));
                }
                pen=pen.saturating_add(font.advance(byte));
            }
        }
    }
    region
}

fn gdi_draw_text(
    io: &mut dyn GuestIo,
    crt: &CrtState,
    hdc: u32,
    raw: &[u8],
    mut bounds: (i32, i32, i32, i32),
    rect_pointer: u32,
    flags: u32,
) -> Result<u32, DispatchError> {
    const DT_NOCLIP: u32 = 0x0000_0100;
    const DT_CALCRECT: u32 = 0x0000_0400;

    let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get(&hdc) else {
        return Ok(0);
    };
    let (fallback_height, nominal_width) = gdi_font_metrics(crt, hdc);
    let system_font = gdi_system_font(crt, hdc);
    let font_height = system_font.as_ref().map_or(fallback_height, |f| f.metrics.height);
    let external_leading = system_font.as_ref().map_or(0, |f| f.metrics.external_leading);
    let line_height = gdi_layout_height(1, font_height, external_leading, flags);
    if gdi_font_trace() {
        eprintln!("HUD_FONT_DRAW hdc={hdc:#x} font={:#x} backend={} text={:?} height={font_height} line_height={line_height} missing={:?}",
            dc.font, system_font.as_ref().map_or("bitmap", |f| f.resolved.as_str()),
            &raw[..raw.len().min(64)], system_font.as_ref().map(|f| f.missing(raw)));
    }
    let lines = gdi_layout_text(raw, flags, bounds.2.saturating_sub(bounds.0),
        |byte| system_font.as_ref().map_or_else(|| gdi_character_width(byte, nominal_width), |f| f.advance(byte)));
    let max_width = lines.iter().map(|line| line.width).max().unwrap_or(0);
    let total_height = gdi_layout_height(lines.len(), font_height, external_leading, flags);

    if flags & DT_CALCRECT != 0 {
        rect_pointer.checked_add(16).ok_or_else(|| DispatchError::GuestIo("DrawTextA RECT overflow".into()))?;
        bounds.2 = bounds.0.saturating_add(max_width);
        bounds.3 = bounds.1.saturating_add(total_height);
        for (offset, value) in [bounds.0, bounds.1, bounds.2, bounds.3]
            .into_iter()
            .enumerate()
        {
            io.write_u32(rect_pointer + offset as u32 * 4, value as u32)
                .map_err(DispatchError::GuestIo)?;
        }
        return Ok(total_height as u32);
    }

    if lines.is_empty() { return Ok(0); }

    // Memory DCs draw into their selected 32-bit bitmap. Window DCs use the
    // guest's primary DirectDraw surface as their backing store, converted to
    // BGRA for rasterization and packed back through the surface's real masks.
    let (target_width, target_height, mut pixels, bitmap_pixels, primary_region) =
        if let Some(GdiObject::Bitmap(bitmap)) = crt.gdi_objects.get(&dc.bitmap) {
            if bitmap.bpp != 32 || bitmap.width <= 0 || bitmap.height <= 0 {
                return Err(DispatchError::GuestIo(
                    "DrawTextA memory DC requires a 32-bit GDI bitmap".into(),
                ));
            }
            let byte_len = (bitmap.width as usize)
                .checked_mul(bitmap.height as usize)
                .and_then(|value| value.checked_mul(4))
                .ok_or_else(|| DispatchError::GuestIo("GDI bitmap size overflow".into()))?;
            let pixels = io
                .read_bytes(bitmap.pixels, byte_len)
                .map_err(DispatchError::GuestIo)?;
            (
                bitmap.width,
                bitmap.height,
                pixels,
                Some(bitmap.pixels),
                None,
            )
        } else if dc.is_window_dc {
            let Some(surface) = crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned() else {
                return Ok(total_height as u32);
            };
            if surface.width == 0 || surface.height == 0 || surface.pixels == 0 {
                return Ok(total_height as u32);
            }
            let palette = crt.ddraw.palettes.get(&surface.palette).cloned();
            let (width,height)=(surface.width as i32,surface.height as i32);
            let requested=if flags&DT_NOCLIP!=0{
                let Some(r)=gdi_unclipped_text_bounds(&lines,bounds,flags,font_height,line_height,system_font.as_deref())
                    else{return Ok(total_height as u32);};
                r
            }else{bounds};
            let rect=(requested.0.max(0),requested.1.max(0),requested.2.min(width),requested.3.min(height));
            if rect==(0,0,width,height) {
                // Keep the bulk path for full-surface paint.
                let pixels=ddraw_surface_to_bgra(io,&surface,palette.as_ref())?;
                (width,height,pixels,None,Some(GdiWindowTextTarget::Full(surface,palette)))
            } else {
                if rect.2<=rect.0 || rect.3<=rect.1 {return Ok(total_height as u32);}
                let region=GdiTextRegion::read(io,surface,palette,rect)?;
                // Translate the original (not clipped) layout origin. Alignment
                // and word wrapping are independent of the staging area.
                bounds=(bounds.0.saturating_sub(rect.0),bounds.1.saturating_sub(rect.1),
                    bounds.2.saturating_sub(rect.0),bounds.3.saturating_sub(rect.1));
                (rect.2-rect.0,rect.3-rect.1,region.original.clone(),None,Some(GdiWindowTextTarget::Region(region)))
            }
        } else {
            return Ok(total_height as u32);
        };

    let clip = flags & DT_NOCLIP == 0;
    let clip_left = if clip { bounds.0.max(0) } else { 0 };
    let clip_right = if clip {
        bounds.2.min(target_width)
    } else {
        target_width
    };
    let clip_top = if clip { bounds.1.max(0) } else { 0 };
    let clip_bottom = if clip {
        bounds.3.min(target_height)
    } else {
        target_height
    };
    if clip_right <= clip_left || clip_bottom <= clip_top {
        return Ok(total_height as u32);
    }

    let start_y=gdi_text_start_y(bounds,flags,font_height);

    let text_color = gdi_color_bgra(dc.text_color);
    let background_color = gdi_color_bgra(dc.bk_color);
    let opaque = dc.bk_mode == 2;
    let bold =
        matches!(crt.gdi_objects.get(&dc.font), Some(GdiObject::Font(font)) if font.weight >= 600);
    let target_width = target_width as usize;
    let upper_overhang=system_font.as_ref().map_or(0,|f|f.upper_overhang());

    for (line_index, layout_line) in lines.iter().enumerate() {
        let line = &layout_line.bytes;
        let line_x=gdi_text_line_x(bounds,flags,layout_line.width);
        let y = start_y.saturating_add((line_index as i32).saturating_mul(line_height));
        if !gdi_line_can_reach_clip(y,clip_bottom,upper_overhang) { break; }
        if let Some(f) = system_font.as_ref() {
            gdi_raster_system_line(&mut pixels, target_width, (clip_left,clip_top,clip_right,clip_bottom),
                line_x, y, line, f, text_color, opaque.then_some(background_color));
            let underline=y.saturating_add(f.metrics.ascent.max(0).min((font_height-1).max(0)));
            gdi_raster_prefixes(&mut pixels,target_width,(clip_left,clip_top,clip_right,clip_bottom),
                line_x,underline,layout_line,|b|f.advance(b),text_color);
            continue;
        }
        let y0 = y.max(clip_top).max(0);
        let y1 = y
            .saturating_add(font_height)
            .min(clip_bottom)
            .min(target_height);
        if y1 <= y0 {
            continue;
        }
        for pixel_y in y0..y1 {
            let mut x = line_x;
            let glyph_y = pixel_y - y;
            let row_start = (pixel_y as usize)
                .checked_mul(target_width)
                .and_then(|value| value.checked_mul(4))
                .ok_or_else(|| DispatchError::GuestIo("GDI row offset overflow".into()))?;
            for byte in line {
                let char_width = gdi_character_width(*byte, nominal_width);
                let cell_left = x;
                let cell_right = x.saturating_add(char_width);
                if opaque {
                    let fill_left = cell_left.max(clip_left);
                    let fill_right = cell_right.min(clip_right);
                    for px in fill_left..fill_right {
                        let offset = row_start + (px as usize) * 4;
                        pixels[offset..offset + 4].copy_from_slice(&background_color);
                    }
                }

                let glyph = gdi_glyph_rows(*byte);
                for glyph_row in 0..7 {
                    let glyph_top = (glyph_row as i32 * font_height) / 7;
                    let glyph_bottom = ((glyph_row as i32 + 1) * font_height) / 7;
                    if glyph_y < glyph_top || glyph_y >= glyph_bottom {
                        continue;
                    }
                    for glyph_col in 0..5 {
                        if glyph[glyph_row] & (1 << (4 - glyph_col)) == 0 {
                            continue;
                        }
                        // The measured advance includes a bearing. Drawing ink
                        // across all six columns joins adjacent small HUD glyphs.
                        let ink_width = if char_width >= 6 { char_width - 1 } else { char_width };
                        let glyph_left = cell_left + (glyph_col as i32 * ink_width) / 5;
                        let glyph_right = cell_left + ((glyph_col as i32 + 1) * ink_width) / 5;
                        if glyph_right <= glyph_left { continue; }
                        let pixel_left = glyph_left.max(clip_left);
                        // At small sizes synthetic bold closes one-pixel counters.
                        let pixel_right = (glyph_right + if bold && ink_width >= 8 { 1 } else { 0 })
                            .min(cell_left + ink_width).min(clip_right);
                        for px in pixel_left..pixel_right {
                            let offset = row_start + (px as usize) * 4;
                            pixels[offset..offset + 4].copy_from_slice(&text_color);
                        }
                    }
                }
                x = cell_right;
            }
        }
        gdi_raster_prefixes(&mut pixels,target_width,(clip_left,clip_top,clip_right,clip_bottom),
            line_x,y.saturating_add((font_height-1).max(0)),layout_line,
            |b|gdi_character_width(b,nominal_width),text_color);
    }

    if let Some(pixel_address) = bitmap_pixels {
        io.write_bytes(pixel_address, &pixels)
            .map_err(DispatchError::GuestIo)?;
    } else if let Some(target) = primary_region {
        match target {
            GdiWindowTextTarget::Region(region)=>region.write(io,&pixels)?,
            GdiWindowTextTarget::Full(surface,palette)=>ddraw_bgra_to_surface(io,&surface,&pixels,palette.as_ref())?,
        }
    }
    Ok(total_height as u32)
}

#[allow(clippy::too_many_arguments)]
fn gdi_blit(
    io: &mut dyn GuestIo,
    crt: &mut CrtState,
    dest_hdc: u32,
    dx: i32,
    dy: i32,
    dw: i32,
    dh: i32,
    src_hdc: u32,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
) -> Result<(), DispatchError> {
    if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
        return Ok(());
    }
    let dest_dc = match crt.gdi_objects.get(&dest_hdc) {
        Some(GdiObject::Dc(dc)) => dc.clone(),
        _ => {
            return Err(DispatchError::GuestIo(format!(
                "blit destination {dest_hdc:#x} is not a DC"
            )))
        }
    };
    let src_dc = match crt.gdi_objects.get(&src_hdc) {
        Some(GdiObject::Dc(dc)) => dc.clone(),
        _ => {
            return Err(DispatchError::GuestIo(format!(
                "blit source {src_hdc:#x} is not a DC"
            )))
        }
    };
    let src_bitmap = match crt.gdi_objects.get(&src_dc.bitmap) {
        Some(GdiObject::Bitmap(bitmap)) => bitmap.clone(),
        _ => {
            return Err(DispatchError::GuestIo(format!(
                "blit source DC has no bitmap"
            )))
        }
    };
    if src_bitmap.bpp != 32 || src_bitmap.width <= 0 || src_bitmap.height <= 0 {
        return Err(DispatchError::GuestIo("GDI blit requires a valid 32-bit source bitmap".into()));
    }
    let src_len = (src_bitmap.width as usize)
        .checked_mul(src_bitmap.height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| DispatchError::GuestIo("GDI blit source size overflow".into()))?;
    let src_bytes = io.read_bytes(src_bitmap.pixels, src_len).map_err(DispatchError::GuestIo)?;
    let dest_bitmap = match crt.gdi_objects.get(&dest_dc.bitmap) {
        Some(GdiObject::Bitmap(bitmap)) => Some(bitmap.clone()),
        _ => None,
    };
    let primary = if dest_dc.is_window_dc {
        crt.ddraw.surfaces.get(&crt.ddraw.primary).cloned()
    } else {
        None
    };
    // Clip to destination bounds.
    let (dest_w, dest_h) = if let Some(bitmap) = &dest_bitmap {
        (bitmap.width, bitmap.height)
    } else if let Some(surface) = &primary {
        (surface.width as i32, surface.height as i32)
    } else {
        return Ok(());
    };
    let x0 = dx.max(0);
    let y0 = dy.max(0);
    let x1 = dx.saturating_add(dw).min(dest_w);
    let y1 = dy.saturating_add(dh).min(dest_h);
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let sample = |x: i32, y: i32| -> [u8; 4] {
        let px = (i64::from(sx) + (i64::from(x) - i64::from(dx)) * i64::from(sw) / i64::from(dw))
            .clamp(0, i64::from(src_bitmap.width - 1)) as usize;
        let py = (i64::from(sy) + (i64::from(y) - i64::from(dy)) * i64::from(sh) / i64::from(dh))
            .clamp(0, i64::from(src_bitmap.height - 1)) as usize;
        let offset = (py * src_bitmap.width as usize + px) * 4;
        [
            src_bytes[offset],
            src_bytes[offset + 1],
            src_bytes[offset + 2],
            src_bytes[offset + 3],
        ]
    };
    if let Some(bitmap) = dest_bitmap {
        let mut rows = Vec::new();
        for y in y0..y1 {
            let mut row = Vec::with_capacity(((x1 - x0) * 4) as usize);
            for x in x0..x1 {
                row.extend_from_slice(&sample(x, y));
            }
            rows.push((y, row));
        }
        for (y, row) in rows {
            let offset = (y * bitmap.width + x0) * 4;
            io.write_bytes(bitmap.pixels + offset as u32, &row)
                .map_err(DispatchError::GuestIo)?;
        }
    } else if let Some(surface) = primary {
        let bpp_bytes = ddraw_bpp_bytes(surface.bpp)? as usize;
        let pitch = if surface.pitch == 0 {
            ddraw_pitch(surface.width, surface.bpp)? as usize
        } else {
            surface.pitch as usize
        };
        let row_bytes = (surface.width as usize)
            .checked_mul(bpp_bytes)
            .ok_or_else(|| DispatchError::GuestIo("GDI blit row size overflow".into()))?;
        if surface.pixels == 0 || pitch < row_bytes {
            return Err(DispatchError::GuestIo(
                "GDI blit destination surface has invalid backing storage".into(),
            ));
        }
        let palette = crt.ddraw.palettes.get(&surface.palette);
        let masks = match surface.bpp {
            8 => None,
            16 => Some([surface.pixel_format.red_mask, surface.pixel_format.green_mask,
                        surface.pixel_format.blue_mask, surface.pixel_format.alpha_mask]),
            24 | 32 => Some(ddraw_wide_rgb_masks(surface.pixel_format, surface.bpp)?),
            other => return Err(DispatchError::GuestIo(format!("unsupported GDI window blit depth {other}"))),
        };
        let unused = masks.map_or(0, |m| {
            let limit = match surface.bpp { 16 => 0xffff, 24 => 0x00ff_ffff, _ => u32::MAX };
            limit & !(m[0] | m[1] | m[2] | m[3])
        });
        let mut rows = Vec::new();
        let span = ((x1 - x0) as usize) * bpp_bytes;
        for y in y0..y1 {
            let offset = (y as usize).checked_mul(pitch)
                .and_then(|n| n.checked_add(x0 as usize * bpp_bytes))
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| DispatchError::GuestIo("GDI blit destination offset overflow".into()))?;
            let address = surface.pixels.checked_add(offset)
                .ok_or_else(|| DispatchError::GuestIo("GDI blit destination address overflow".into()))?;
            // Only the clipped span is read, and only for formats with unused bits.
            let old = if unused != 0 {
                Some(io.read_bytes(address, span).map_err(DispatchError::GuestIo)?)
            } else { None };
            let mut row = Vec::with_capacity(span);
            for x in x0..x1 {
                let [b, g, r, a] = sample(x, y);
                match surface.bpp {
                    8 => {
                        let index = if let Some(palette) = palette {
                            palette
                                .entries
                                .iter()
                                .enumerate()
                                .min_by_key(|(_, entry)| {
                                    let pr = (**entry & 0xff) as i32;
                                    let pg = ((**entry >> 8) & 0xff) as i32;
                                    let pb = ((**entry >> 16) & 0xff) as i32;
                                    let dr = pr - r as i32;
                                    let dg = pg - g as i32;
                                    let db = pb - b as i32;
                                    dr * dr + dg * dg + db * db
                                })
                                .map(|(index, _)| index)
                                .unwrap_or(0)
                        } else {
                            ((r as u16 + g as u16 + b as u16) / 3) as usize
                        };
                        row.push(index.min(255) as u8);
                    }
                    16 | 24 | 32 => {
                        let [rm, gm, bm, am] = masks.unwrap();
                        let preserved = old.as_ref().map_or(0, |bytes| {
                            let at = (x - x0) as usize * bpp_bytes;
                            ddraw_read_packed_pixel(&bytes[at..at+bpp_bytes]) & unused
                        });
                        let value = preserved | ddraw_pack_channel(r, rm) | ddraw_pack_channel(g, gm)
                            | ddraw_pack_channel(b, bm) | ddraw_pack_channel(a, am);
                        row.extend_from_slice(&value.to_le_bytes()[..bpp_bytes]);
                    }
                    _ => unreachable!("format checked before staging"),
                }
            }
            rows.push((address, row));
        }
        for (address, row) in rows {
            io.write_bytes(address, &row).map_err(DispatchError::GuestIo)?;
        }
    }
    Ok(())
}

fn parse_injected_command(value: &str) -> Result<u32, String> {
    let parsed = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse::<u32>()
    }
    .map_err(|_| format!("invalid RECOIL_INJECT_COMMAND value {value:?}"))?;
    if parsed == 0 || parsed > u16::MAX as u32 {
        return Err(format!(
            "RECOIL_INJECT_COMMAND must be a nonzero WM_COMMAND ID <= 0xffff, got {parsed:#x}"
        ));
    }
    Ok(parsed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InjectedCommand {
    command_id: u32,
    after_screen_object: Option<u32>,
}

fn parse_injected_u32(value: &str, context: &str) -> Result<u32, String> {
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse::<u32>()
    }
    .map_err(|_| format!("invalid {context} value {value:?}"))
}

/// Sequence syntax: "0x68,0x9c55@0x004f3e70". A command with an
/// @screen-object suffix is held until that object is the active top screen
/// and the manager's pending-event queue has drained.
fn parse_injected_command_sequence(value: &str) -> Result<VecDeque<InjectedCommand>, String> {
    let mut commands = VecDeque::new();
    for token in value.split(',') {
        let token = token.trim();
        if token.is_empty() {
            return Err("RECOIL_INJECT_COMMAND_SEQUENCE contains an empty command".into());
        }
        let (command, screen) = match token.split_once('@') {
            Some((command, screen)) if !screen.trim().is_empty() => {
                (command.trim(), Some(screen.trim()))
            }
            Some(_) => {
                return Err(format!(
                    "invalid command sequence token {token:?}: missing screen object after @"
                ))
            }
            None => (token, None),
        };
        let command_id = parse_injected_command(command)?;
        let after_screen_object = screen
            .map(|value| parse_injected_u32(value, "screen object"))
            .transpose()?;
        if after_screen_object == Some(0) {
            return Err("screen object address must be nonzero".into());
        }
        commands.push_back(InjectedCommand {
            command_id,
            after_screen_object,
        });
        if commands.len() > 16 {
            return Err("RECOIL_INJECT_COMMAND_SEQUENCE is limited to 16 commands".into());
        }
    }
    Ok(commands)
}

fn active_screen_object(io: &dyn GuestIo) -> Result<Option<u32>, DispatchError> {
    let index = io.read_u32(0x004f_3d70).map_err(DispatchError::GuestIo)?;
    if index == u32::MAX || index > 31 {
        return Ok(None);
    }
    let pending = io.read_u32(0x004f_3dec).map_err(DispatchError::GuestIo)?;
    if pending != 0 {
        return Ok(None);
    }
    let slot = 0x004f_3d80u32
        .checked_add(
            index
                .checked_mul(4)
                .ok_or_else(|| DispatchError::GuestIo("active screen index overflow".into()))?,
        )
        .ok_or_else(|| DispatchError::GuestIo("active screen slot overflow".into()))?;
    let object = io.read_u32(slot).map_err(DispatchError::GuestIo)?;
    Ok((object != 0).then_some(object))
}

fn initialize_injected_commands(crt: &mut CrtState) -> Result<(), DispatchError> {
    if crt.injected_commands_initialized {
        return Ok(());
    }
    crt.injected_commands_initialized = true;
    let sequence = std::env::var("RECOIL_INJECT_COMMAND_SEQUENCE").ok();
    let single = std::env::var("RECOIL_INJECT_COMMAND").ok();
    if sequence.is_some() && single.is_some() {
        return Err(DispatchError::GuestIo(
            "set either RECOIL_INJECT_COMMAND_SEQUENCE or RECOIL_INJECT_COMMAND, not both".into(),
        ));
    }
    if let Some(value) = sequence {
        crt.injected_commands =
            parse_injected_command_sequence(&value).map_err(DispatchError::GuestIo)?;
    } else if let Some(value) = single {
        crt.injected_commands.push_back(InjectedCommand {
            command_id: parse_injected_command(&value).map_err(DispatchError::GuestIo)?,
            after_screen_object: None,
        });
    }
    if !crt.injected_commands.is_empty() {
        crt.injected_command_hwnd = std::env::var("RECOIL_INJECT_COMMAND_HWND")
            .ok()
            .map(|value| parse_injected_u32(&value, "RECOIL_INJECT_COMMAND_HWND"))
            .transpose()
            .map_err(DispatchError::GuestIo)?;
    }
    Ok(())
}

fn enqueue_next_injected_command(
    crt: &mut CrtState,
    io: &dyn GuestIo,
) -> Result<bool, DispatchError> {
    initialize_injected_commands(crt)?;
    let Some(command) = crt.injected_commands.front().copied() else {
        return Ok(false);
    };
    if let Some(expected) = command.after_screen_object {
        if active_screen_object(io)? != Some(expected) {
            return Ok(false);
        }
    }
    let requested_hwnd = crt.injected_command_hwnd;
    enqueue_injected_command(crt, command.command_id, requested_hwnd)
        .map_err(DispatchError::GuestIo)?;
    crt.injected_commands.pop_front();
    Ok(true)
}

fn root_window(crt: &CrtState, hwnd: u32) -> Option<u32> {
    if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
        return None;
    }
    let mut current = hwnd;
    for _ in 0..=crt.window_parent.len() {
        match crt.window_parent.get(&current).copied() {
            Some(parent) if parent != 0 && crt.window_proc.contains_key(&parent) => {
                current = parent;
            }
            _ => return Some(current),
        }
    }
    None
}

fn enqueue_injected_command(
    crt: &mut CrtState,
    command_id: u32,
    requested_hwnd: Option<u32>,
) -> Result<u32, String> {
    if command_id == 0 || command_id > u16::MAX as u32 {
        return Err(format!(
            "WM_COMMAND ID must be in 1..=0xffff, got {command_id:#x}"
        ));
    }
    let hwnd = match requested_hwnd {
        Some(value) => root_window(crt, value).ok_or_else(|| {
            format!(
                "cannot inject WM_COMMAND: requested guest window {value:#010x} is not registered"
            )
        })?,
        None => {
            let focused_root = root_window(crt, crt.focused_window);
            let focused_menu_root =
                focused_root.filter(|candidate| crt.window_menu.contains_key(candidate));
            let any_menu_root = crt
                .window_menu
                .keys()
                .copied()
                .find_map(|candidate| root_window(crt, candidate))
                .filter(|candidate| crt.window_menu.contains_key(candidate));
            focused_menu_root
                .or(any_menu_root)
                .or(focused_root)
                .or_else(|| {
                    crt.window_proc
                        .keys()
                        .copied()
                        .find_map(|candidate| root_window(crt, candidate))
                })
                .ok_or_else(|| {
                    "cannot inject WM_COMMAND: no registered top-level guest window".to_owned()
                })?
        }
    };
    push_guest_message(crt, hwnd, 0x0111, command_id, 0);
    crt.synthetic_command_sent = true;
    eprintln!(
        "INJECT_WM_COMMAND hwnd={hwnd:#010x} command_id={command_id:#06x} wparam={command_id:#010x} lparam=0"
    );
    Ok(hwnd)
}

#[cfg(feature = "interactive")]
// The compatibility window model does not decorate nonclient borders. A
// WS_CHILD rectangle is stored relative to its parent's client origin;
// top-level and owned popup rectangles are already in screen coordinates.
fn window_screen_origin(crt: &CrtState, mut hwnd: u32) -> Option<(i32, i32)> {
    let (mut x, mut y) = (0i32, 0i32);
    for _ in 0..=crt.window_rect.len() {
        let &(left, top, _, _) = crt.window_rect.get(&hwnd)?;
        x = x.checked_add(left)?;
        y = y.checked_add(top)?;
        if crt.window_style.get(&hwnd).copied().unwrap_or(0) & 0x4000_0000 == 0 {
            return Some((x, y));
        }
        hwnd = *crt.window_parent.get(&hwnd)?;
    }
    None // invalid parent cycle
}

pub(crate) fn update_live_client_cursor(crt: &mut CrtState, hwnd: u32, point: (i32, i32)) {
    let (left, top) = window_screen_origin(crt, hwnd).unwrap_or((0, 0));
    crt.cursor_position = (point.0.wrapping_add(left), point.1.wrapping_add(top));
}

pub(crate) fn live_window(crt: &CrtState) -> u32 {
    root_window(crt, crt.focused_window)
        .or_else(|| initial_message_window(crt))
        .unwrap_or(0)
}
fn initial_message_window(crt: &CrtState) -> Option<u32> {
    let mut top_level = crt
        .window_proc
        .keys()
        .copied()
        .filter(|hwnd| {
            crt.window_style
                .get(hwnd)
                .is_none_or(|style| *style & 0x4000_0000 == 0)
        })
        .collect::<Vec<_>>();
    if top_level.is_empty() {
        return None;
    }
    let rank = |hwnd: &u32| {
        let visible = crt.window_visible.get(hwnd).copied().unwrap_or(false);
        let has_menu = crt.window_menu.get(hwnd).copied().unwrap_or(0) != 0;
        match (visible, has_menu) {
            (true, true) => 0,
            (false, true) => 1,
            (true, false) => 2,
            (false, false) => 3,
        }
    };
    top_level.sort_by_key(rank);
    top_level.first().copied()
}

fn resolve_avi_asset(
    root: &Path,
    guest_path: &str,
    guest_module_path: Option<&str>,
) -> Option<PathBuf> {
    let mut relative = guest_relative_path(guest_path)?;
    if let Some(module_path) = guest_module_path {
        let components = module_path
            .split(|character| character == '\\' || character == '/')
            .filter(|component| !component.is_empty())
            .collect::<Vec<_>>();
        let drive_prefix = if components
            .first()
            .is_some_and(|component| component.ends_with(':'))
        {
            1
        } else {
            0
        };
        if components.len() > drive_prefix + 1 {
            let install_prefix =
                PathBuf::from_iter(components[drive_prefix..components.len() - 1].iter());
            if let Ok(stripped) = relative.strip_prefix(&install_prefix) {
                relative = stripped.to_path_buf();
            }
        }
    }
    let direct = resolve_case_insensitive_path(root, &relative);
    if direct.is_file() {
        return Some(direct);
    }
    // fmv.zrd stores bare clip names (for example, zipperlogo.avi); the
    // installed game keeps those files under the Video directory.
    if relative.components().count() == 1 {
        let video_relative = Path::new("Video").join(&relative);
        let video_path = resolve_case_insensitive_path(root, &video_relative);
        if video_path.is_file() {
            return Some(video_path);
        }
    }
    None
}

fn menu_trace_enabled() -> bool {
    std::env::var_os("RECOIL_MENU_TRACE").is_some()
}

fn menu_snapshot(menu: &Menu) -> String {
    menu.items
        .iter()
        .map(|item| {
            format!(
                "id={:#06x},flags={:#06x},submenu={:?},text={:?}",
                item.id, item.flags, item.submenu, item.text
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn window_trace_enabled() -> bool {
    std::env::var_os("RECOIL_WINDOW_TRACE").is_some()
}

fn seed_synthetic_messages(crt: &mut CrtState) {
    if crt.synthetic_messages_sent {
        return;
    }
    let Some(hwnd) = initial_message_window(crt) else {
        // MFC may poll the queue before creating its main frame. Do not
        // consume the one-shot startup sequence until an actual HWND exists.
        return;
    };
    crt.synthetic_messages_sent = true;
    if window_trace_enabled() {
        let style = crt.window_style.get(&hwnd).copied().unwrap_or(0);
        let menu = crt.window_menu.get(&hwnd).copied().unwrap_or(0);
        let visible = crt.window_visible.get(&hwnd).copied().unwrap_or(false);
        let proc = crt.window_proc.get(&hwnd).copied().unwrap_or(0);
        eprintln!(
            "STARTUP_WINDOW_TARGET hwnd={hwnd:#010x} wndproc={proc:#010x} style={style:#010x} visible={} menu={menu:#010x}",
            visible as u8
        );
    }
    let visible = crt.window_visible.get(&hwnd).copied().unwrap_or(false);
    let (left, top, right, bottom) = crt
        .window_rect
        .get(&hwnd)
        .copied()
        .unwrap_or((0, 0, 1024, 768));
    let width = (right - left).max(0) as u32;
    let height = (bottom - top).max(0) as u32;
    if visible {
        push_guest_message(crt, hwnd, 0x0018, 1, 0); // WM_SHOWWINDOW
    }
    // Windows notifies the process before activating the frame, then sends
    // nonclient and client activation messages to the selected top-level HWND.
    push_guest_message(crt, hwnd, 0x001c, 1, 0); // WM_ACTIVATEAPP(TRUE)
    push_guest_message(crt, hwnd, 0x0086, 1, 0); // WM_NCACTIVATE(TRUE)
    push_guest_message(crt, hwnd, 0x0006, 1, 0); // WM_ACTIVATE (WA_ACTIVE)
    crt.focused_window = hwnd;
    push_guest_message(crt, hwnd, 0x0007, 0, 0); // WM_SETFOCUS
    push_guest_message(
        crt,
        hwnd,
        0x0005,
        0,
        (width & 0xffff) | ((height & 0xffff) << 16),
    ); // WM_SIZE
    push_guest_message(crt, hwnd, 0x000f, 0, 0); // WM_PAINT
}

fn guest_message_pointer_write(
    io: &mut dyn GuestIo,
    pointer: u32,
    message: &GuestMessage,
) -> Result<(), DispatchError> {
    let mut bytes = Vec::with_capacity(28);
    for value in [
        message.hwnd,
        message.message,
        message.wparam,
        message.lparam,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&message.time.to_le_bytes());
    bytes.extend_from_slice(&message.pt_x.to_le_bytes());
    bytes.extend_from_slice(&message.pt_y.to_le_bytes());
    io.write_bytes(pointer, &bytes)
        .map_err(DispatchError::GuestIo)
}

fn guest_message_read(
    io: &dyn GuestIo,
    pointer: u32,
) -> Result<(u32, u32, u32, u32), DispatchError> {
    let bytes = io.read_bytes(pointer, 16).map_err(DispatchError::GuestIo)?;
    let value = |offset: usize| {
        u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    };
    Ok((value(0), value(4), value(8), value(12)))
}

pub struct NoGuestIo;

impl GuestIo for NoGuestIo {
    fn read_u32(&self, _address: u32) -> Result<u32, String> {
        Err("provider requires guest memory access".into())
    }
    fn write_u32(&mut self, _address: u32, _value: u32) -> Result<(), String> {
        Err("provider requires guest memory access".into())
    }
    fn write_bytes(&mut self, _address: u32, _bytes: &[u8]) -> Result<(), String> {
        Err("provider requires guest memory access".into())
    }
    fn read_bytes(&self, _address: u32, _length: usize) -> Result<Vec<u8>, String> {
        Err("provider requires guest memory access".into())
    }
    fn allocate(&mut self, _size: u32) -> Result<u32, String> {
        Err("provider requires guest memory access".into())
    }
    fn allocate_aligned(&mut self, _size: u32, _alignment: u32) -> Result<u32, String> {
        Err("provider requires guest memory access".into())
    }
    fn free(&mut self, _address: u32) -> Result<(), String> {
        Err("provider requires guest memory access".into())
    }
    fn allocation_size(&self, _address: u32) -> Result<u32, String> {
        Err("provider requires guest memory access".into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchError {
    ProviderNotRegistered(ImportIdentity),
    NullIatTarget,
    IatTargetMismatch {
        expected: GuestFunctionAddress,
        actual: u32,
    },
    InvalidReturnAddress,
    ArgumentCount {
        expected: usize,
        actual: usize,
    },
    InvalidArgument {
        provider: &'static str,
        argument: usize,
        value: u32,
    },
    PureVirtualCall {
        return_address: u32,
    },
    GuestProcessExit {
        exit_code: u32,
    },
    GuestIo(String),
    UnimplementedProvider(ImportIdentity),
    UnknownProviderTarget(u32),
}

#[derive(Debug)]
pub struct GuestCallRegistry {
    imports: BTreeMap<ImportIdentity, ProviderRegistration>,
    targets: BTreeMap<GuestFunctionAddress, ImportIdentity>,
    data: BTreeMap<ImportIdentity, u32>,
    next_trap_address: u32,
}

impl Default for GuestCallRegistry {
    fn default() -> Self {
        Self {
            imports: BTreeMap::new(),
            targets: BTreeMap::new(),
            data: BTreeMap::new(),
            next_trap_address: if cfg!(feature = "d3d2-prototype") { 0x7ffe_1600 } else { 0x7ffe_1000 },
        }
    }
}

impl GuestCallRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves a unique synthetic guest trap for an otherwise unresolved
    /// import. The trap never executes guest code; invoking it fails with the
    /// exact import identity.
    pub fn ensure_unimplemented_trap(&mut self, identity: ImportIdentity) -> Result<(), String> {
        if self.target_address(&identity).is_some() {
            return Ok(());
        }
        let address = self.next_trap_address;
        self.next_trap_address = address
            .checked_add(4)
            .ok_or("synthetic trap address overflow")?;
        self.register_internal(
            identity,
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl { argument_count: 0 },
                implementation: InternalProvider::UnimplementedTrap,
            },
        )
    }

    /// Registers an exported function inside a mapped native PE32 guest module.
    pub fn register_native_guest(
        &mut self,
        identity: ImportIdentity,
        address: GuestFunctionAddress,
    ) -> Result<(), String> {
        if address.0 == 0 {
            return Err("native guest export address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate native guest export: {identity:?}"));
        }
        if self.data.values().any(|existing| *existing == address.0) {
            return Err(format!(
                "native guest export address {:#010x} is already registered as data",
                address.0
            ));
        }

        let registration = ProviderRegistration {
            address,
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::NativeGuest,
        };
        if let Some(existing_identity) = self.targets.get(&address) {
            let existing = self.imports.get(existing_identity).ok_or_else(|| {
                format!(
                    "native guest export address {:#010x} has no provider registration",
                    address.0
                )
            })?;
            if existing.implementation != InternalProvider::NativeGuest
                || existing.address != address
            {
                return Err(format!(
                    "native guest export address {:#010x} is already assigned to a non-native provider",
                    address.0
                ));
            }
            // PE export tables may intentionally publish several names or
            // ordinals for the same function RVA. Keep one reverse lookup
            // identity for direct calls, but retain every IAT identity.
        } else {
            self.targets.insert(address, identity.clone());
        }
        self.imports.insert(identity, registration);
        Ok(())
    }

    pub fn register_internal(
        &mut self,
        identity: ImportIdentity,
        registration: ProviderRegistration,
    ) -> Result<(), String> {
        if registration.address.0 == 0 {
            return Err("guest provider address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate provider registration: {identity:?}"));
        }
        if self.targets.contains_key(&registration.address)
            || self
                .data
                .values()
                .any(|address| *address == registration.address.0)
        {
            return Err(format!(
                "guest provider address already assigned: {:#010x}",
                registration.address.0
            ));
        }
        self.targets.insert(registration.address, identity.clone());
        self.imports.insert(identity, registration);
        Ok(())
    }

    /// Registers an imported data symbol as a guest-owned storage address.
    /// Data bindings are deliberately not callable provider registrations.
    pub fn register_data(
        &mut self,
        identity: ImportIdentity,
        guest_address: u32,
    ) -> Result<(), String> {
        if guest_address == 0 {
            return Err("guest data address must be non-zero".into());
        }
        if self.imports.contains_key(&identity) || self.data.contains_key(&identity) {
            return Err(format!("duplicate guest import registration: {identity:?}"));
        }
        if self
            .targets
            .keys()
            .any(|address| address.0 == guest_address)
        {
            return Err(format!(
                "guest data address {guest_address:#010x} is already assigned to a callable provider"
            ));
        }
        // PE export tables may publish multiple names/ordinals for the same
        // data object. Data aliases are safe because IAT binding is keyed by
        // ImportIdentity and data addresses are never reverse-dispatched.
        self.data.insert(identity, guest_address);
        Ok(())
    }

    /// Returns the guest target for loader binding, whether callable or data.
    /// CPU CALL dispatch still resolves only callable providers.
    pub fn target_address(&self, identity: &ImportIdentity) -> Option<u32> {
        self.imports
            .get(identity)
            .map(|provider| provider.address.0)
            .or_else(|| self.data.get(identity).copied())
    }

    /// Resolves a guest IAT call without trusting the IAT value by itself.
    /// The caller supplies identity from the PE import metadata for this slot.
    pub fn resolve_iat_target(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
    ) -> Result<&ProviderRegistration, DispatchError> {
        if iat_value == 0 {
            return Err(DispatchError::NullIatTarget);
        }
        let registration = self
            .imports
            .get(identity)
            .ok_or_else(|| DispatchError::ProviderNotRegistered(identity.clone()))?;
        if registration.address.0 != iat_value {
            return Err(DispatchError::IatTargetMismatch {
                expected: registration.address,
                actual: iat_value,
            });
        }
        let target_identity = self.targets.get(&registration.address);
        let target_matches = target_identity == Some(identity);
        let native_alias_matches = registration.implementation == InternalProvider::NativeGuest
            && target_identity
                .and_then(|target_identity| self.imports.get(target_identity))
                .is_some_and(|target_registration| {
                    target_registration.implementation == InternalProvider::NativeGuest
                        && target_registration.address == registration.address
                });
        if !target_matches && !native_alias_matches {
            return Err(DispatchError::ProviderNotRegistered(identity.clone()));
        }
        Ok(registration)
    }

    /// Resolves a direct guest call/jump target that lies in the synthetic
    /// provider range. One guest address maps to exactly one provider identity.
    pub fn resolve_by_target(
        &self,
        target: GuestFunctionAddress,
    ) -> Result<(&ProviderRegistration, ImportIdentity), DispatchError> {
        let identity = self
            .targets
            .get(&target)
            .ok_or(DispatchError::UnknownProviderTarget(target.0))?;
        let registration = self
            .imports
            .get(identity)
            .ok_or_else(|| DispatchError::UnknownProviderTarget(target.0))?;
        Ok((registration, identity.clone()))
    }

    /// Invokes only a registered runtime-owned implementation. This is the
    /// provider side of the boundary; CPU stack extraction/RET remains a
    /// separate guest-execution responsibility.
    pub fn registration(&self, identity: &ImportIdentity) -> Option<&ProviderRegistration> {
        self.imports.get(identity)
    }

    pub fn invoke(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
        frame: &GuestCallFrame,
        crt: &mut CrtState,
    ) -> Result<ProviderReturn, DispatchError> {
        self.invoke_with_io(identity, iat_value, frame, crt, &mut NoGuestIo)
    }

    pub fn invoke_with_io(
        &self,
        identity: &ImportIdentity,
        iat_value: u32,
        frame: &GuestCallFrame,
        crt: &mut CrtState,
        io: &mut dyn GuestIo,
    ) -> Result<ProviderReturn, DispatchError> {
        if frame.return_address == 0 {
            return Err(DispatchError::InvalidReturnAddress);
        }
        let registration = self.resolve_iat_target(identity, iat_value)?;
        let expected = registration.convention.argument_count();
        if frame.arguments.len() != expected {
            return Err(DispatchError::ArgumentCount {
                expected,
                actual: frame.arguments.len(),
            });
        }

        match registration.implementation {
            InternalProvider::CrtPurecall => Err(DispatchError::PureVirtualCall {
                return_address: frame.return_address,
            }),
            InternalProvider::OleCoInitialize => {
                if frame.arguments[0] != 0 {
                    return Ok(ProviderReturn::U32(0x8007_0057)); // E_INVALIDARG
                }
                let was_initialized = crt.com_init_count != 0;
                crt.com_init_count = crt.com_init_count.saturating_add(1);
                Ok(ProviderReturn::U32(if was_initialized { 1 } else { 0 })) // S_FALSE / S_OK
            }
            InternalProvider::OleCoUninitialize => {
                crt.com_init_count = crt.com_init_count.saturating_sub(1);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::OleCoCreateInstanceUnregistered => {
                let clsid = frame.arguments[0];
                let output = frame.arguments[4];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0x8000_4003)); // E_POINTER
                }
                io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                if clsid == 0 || frame.arguments[3] == 0 {
                    return Ok(ProviderReturn::U32(0x8000_4003)); // E_POINTER
                }
                // Validate both GUID references before reporting that no COM
                // class server is registered. This provider deliberately does
                // not fabricate an IChat object or return S_OK.
                io.read_bytes(clsid, 16).map_err(DispatchError::GuestIo)?;
                io.read_bytes(frame.arguments[3], 16)
                    .map_err(DispatchError::GuestIo)?;
                if crt.com_init_count == 0 {
                    return Ok(ProviderReturn::U32(0x8004_01f0)); // CO_E_NOTINITIALIZED
                }
                Ok(ProviderReturn::U32(0x8004_0154)) // REGDB_E_CLASSNOTREG
            }
            InternalProvider::MfcGetModuleState => {
                // MFC42's AfxGetModuleState returns the active thread override,
                // falling back to its process-local _afxBaseModuleState. The
                // bootstrap currently models the single-thread base state.
                // This is deliberately an overallocated guest backing store,
                // not a claim about sizeof(AFX_MODULE_STATE).
                const STORAGE_BYTES: u32 = 0x1100;
                let state = match crt.mfc_base_module_state {
                    Some(address) => address,
                    None => {
                        let address = io
                            .allocate_aligned(STORAGE_BYTES, 4)
                            .map_err(DispatchError::GuestIo)?;
                        // MFC42's shared base-state constructor starts as a DLL
                        // module, sets the linked MFC version, and enables user
                        // control. The Recoil global initializer subsequently
                        // writes m_bDLL=FALSE and m_dwVersion=0x421 itself.
                        io.write_u32(address + 0x14, 1)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(address + 0x38, 1)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(address + 0x1040, 0x421)
                            .map_err(DispatchError::GuestIo)?;
                        crt.mfc_base_module_state = Some(address);
                        address
                    }
                };
                Ok(ProviderReturn::GuestPointer(state))
            }
            InternalProvider::CrtSetAppType => {
                let value = *frame
                    .arguments
                    .first()
                    .ok_or(DispatchError::ArgumentCount {
                        expected: 1,
                        actual: 0,
                    })?;
                crt.app_type = Some(CrtAppType::try_from(value)?);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtGetFmode => {
                Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS))
            }
            InternalProvider::CrtGetCommode => {
                Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS))
            }
            InternalProvider::CrtSetUserMathErr => {
                let handler = *frame
                    .arguments
                    .first()
                    .ok_or(DispatchError::ArgumentCount {
                        expected: 1,
                        actual: 0,
                    })?;
                crt.user_math_error_handler = Some(handler);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtControlFp => {
                let new_value = frame.arguments[0];
                let mask = frame.arguments[1] & !0x0008_0000;
                crt.fp_control_word = (crt.fp_control_word & !mask) | (new_value & mask);
                Ok(ProviderReturn::U32(crt.fp_control_word))
            }
            // The CPU reads the guest callback table and schedules each
            // non-null initializer through the normal guest execution loop.
            InternalProvider::CrtInitTerm => Ok(ProviderReturn::Void),
            InternalProvider::CrtGetMainArgs => {
                let argc_ptr = frame.arguments[0];
                let argv_ptr = frame.arguments[1];
                let env_ptr = frame.arguments[2];
                io.write_u32(argc_ptr, 1).map_err(DispatchError::GuestIo)?;
                io.write_u32(argv_ptr, CRT_ARGV_GUEST_ADDRESS)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(env_ptr, CRT_ENV_GUEST_ADDRESS)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelTlsAlloc => {
                let index = crt.tls_slots.iter().position(Option::is_none).or_else(|| {
                    (crt.tls_slots.len() < TLS_MINIMUM_AVAILABLE).then(|| crt.tls_slots.len())
                });
                match index {
                    Some(index) => {
                        if index == crt.tls_slots.len() {
                            crt.tls_slots.push(Some(0));
                        } else {
                            crt.tls_slots[index] = Some(0);
                        }
                        Ok(ProviderReturn::U32(index as u32))
                    }
                    None => Ok(ProviderReturn::U32(ICERR_UNSUPPORTED)),
                }
            }
            InternalProvider::KernelTlsGetValue => {
                let index = frame.arguments[0] as usize;
                let value = if crt.thread_id == 1 {
                    crt.tls_slots.get(index).and_then(|slot| *slot)
                } else {
                    crt.thread_tls.get(&(crt.thread_id, index)).copied()
                };
                Ok(ProviderReturn::U32(value.unwrap_or(0)))
            }
            InternalProvider::KernelTlsSetValue => {
                let index = frame.arguments[0] as usize;
                let value = frame.arguments[1];
                match crt.tls_slots.get_mut(index) {
                    Some(slot @ Some(_)) => {
                        if crt.thread_id == 1 {
                            *slot = Some(value);
                        } else {
                            crt.thread_tls.insert((crt.thread_id, index), value);
                        }
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::KernelTlsFree => {
                let index = frame.arguments[0] as usize;
                match crt.tls_slots.get_mut(index) {
                    Some(slot) if slot.is_some() => {
                        *slot = None;
                        crt.thread_tls.retain(|&(_, slot), _| slot != index);
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::KernelInitializeCriticalSection => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "KERNEL32.dll!InitializeCriticalSection",
                        argument: 0,
                        value: 0,
                    });
                }
                io.write_bytes(pointer, &[0u8; 24])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(
                    pointer.checked_add(4).ok_or_else(|| {
                        DispatchError::GuestIo("critical section pointer overflow".into())
                    })?,
                    u32::MAX,
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelDeleteCriticalSection
            | InternalProvider::KernelEnterCriticalSection
            | InternalProvider::KernelLeaveCriticalSection => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "KERNEL32.dll!CriticalSection",
                        argument: 0,
                        value: 0,
                    });
                }
                io.read_u32(pointer).map_err(DispatchError::GuestIo)?;
                let action = match registration.implementation {
                    InternalProvider::KernelEnterCriticalSection => {
                        ThreadAction::EnterCriticalSection(pointer)
                    }
                    InternalProvider::KernelLeaveCriticalSection => {
                        ThreadAction::LeaveCriticalSection(pointer)
                    }
                    _ => ThreadAction::DeleteCriticalSection(pointer),
                };
                Ok(ProviderReturn::Thread(action))
            }
            InternalProvider::KernelHeapCreate => {
                let handle = crt.next_heap_handle;
                let Some(next_handle) = handle.checked_add(4) else {
                    crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                    return Ok(ProviderReturn::U32(0));
                };
                crt.next_heap_handle = next_handle;
                crt.heaps.insert(handle, GuestHeap::default());
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::KernelHeapDestroy => {
                let handle = frame.arguments[0];
                let Some(heap) = crt.heaps.remove(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                for pointer in heap.allocations.into_keys() {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelHeapAlloc => {
                let handle = frame.arguments[0];
                let flags = frame.arguments[1];
                let size = frame.arguments[2];
                if !crt.heaps.contains_key(&handle) {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                let pointer = match io.allocate(size) {
                    Ok(pointer) => pointer,
                    Err(_) => {
                        crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                        return Ok(ProviderReturn::U32(0));
                    }
                };
                if flags & 0x8 != 0 {
                    // HEAP_ZERO_MEMORY; fresh guest heap allocations are zero-filled.
                    let bytes = vec![0u8; size as usize];
                    io.write_bytes(pointer, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                }
                crt.heaps
                    .get_mut(&handle)
                    .expect("validated heap handle")
                    .allocations
                    .insert(pointer, size);
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelHeapReAlloc => {
                const ZERO_MEMORY: u32 = 0x8;
                const IN_PLACE_ONLY: u32 = 0x10;
                let [heap, flags, pointer, size] = frame
                    .arguments
                    .as_slice()
                    .try_into()
                    .expect("HeapReAlloc ABI");
                let Some(old_size) = crt
                    .heaps
                    .get(&heap)
                    .and_then(|heap| heap.allocations.get(&pointer))
                    .copied()
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                let in_place = io
                    .resize_allocation_in_place(pointer, size)
                    .map_err(DispatchError::GuestIo)?;
                let replacement = if in_place {
                    pointer
                } else if flags & IN_PLACE_ONLY != 0 {
                    return Ok(ProviderReturn::U32(0));
                } else {
                    let Ok(replacement) = io.allocate(size) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    replacement
                };
                let retain = old_size.min(size);
                let transfer = (|| -> Result<(), String> {
                    const CHUNK: u32 = 0x10000;
                    if !in_place {
                        for offset in (0..retain).step_by(CHUNK as usize) {
                            let data = io.read_bytes(
                                pointer + offset,
                                (retain - offset).min(CHUNK) as usize,
                            )?;
                            io.write_bytes(replacement + offset, &data)?;
                        }
                    }
                    if flags & ZERO_MEMORY != 0 && size > retain {
                        let zeros = vec![0; (size - retain).min(CHUNK) as usize];
                        for offset in (retain..size).step_by(CHUNK as usize) {
                            io.write_bytes(
                                replacement + offset,
                                &zeros[..(size - offset).min(CHUNK) as usize],
                            )?;
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = transfer {
                    if !in_place {
                        let _ = io.free(replacement);
                    }
                    return Err(DispatchError::GuestIo(error));
                }
                if !in_place {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                let allocations = &mut crt
                    .heaps
                    .get_mut(&heap)
                    .expect("validated heap")
                    .allocations;
                allocations.remove(&pointer);
                allocations.insert(replacement, size);
                Ok(ProviderReturn::U32(replacement))
            }
            InternalProvider::KernelHeapFree => {
                let handle = frame.arguments[0];
                let pointer = frame.arguments[2];
                let Some(heap) = crt.heaps.get_mut(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(1));
                }
                if heap.allocations.remove(&pointer).is_none() {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                io.free(pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelVirtualAlloc => {
                const MEM_COMMIT: u32 = 0x1000;
                const MEM_RESERVE: u32 = 0x2000;
                let requested_address = frame.arguments[0];
                let requested_size = frame.arguments[1];
                let allocation_type = frame.arguments[2];
                if requested_size == 0
                    || allocation_type & (MEM_COMMIT | MEM_RESERVE) == 0
                    || allocation_type & !(MEM_COMMIT | MEM_RESERVE) != 0
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                if requested_address == 0 {
                    // A new VirtualAlloc region has a 64 KiB allocation-granularity
                    // aligned base while its byte size is rounded to 4 KiB pages.
                    let Some(reserved_size) = round_up_u32(requested_size, VIRTUAL_PAGE_SIZE)
                    else {
                        crt.last_error = 87;
                        return Ok(ProviderReturn::U32(0));
                    };
                    let pointer =
                        match io.allocate_aligned(reserved_size, VIRTUAL_ALLOCATION_GRANULARITY) {
                            Ok(pointer) => pointer,
                            Err(_) => {
                                crt.last_error = 8; // ERROR_NOT_ENOUGH_MEMORY
                                return Ok(ProviderReturn::U32(0));
                            }
                        };
                    let mut committed_pages = BTreeSet::new();
                    if allocation_type & MEM_COMMIT != 0 {
                        let Some(end) = pointer.checked_add(reserved_size) else {
                            let _ = io.free(pointer);
                            crt.last_error = 87;
                            return Ok(ProviderReturn::U32(0));
                        };
                        let mut page = pointer;
                        while page < end {
                            committed_pages.insert(page);
                            let Some(next) = page.checked_add(VIRTUAL_PAGE_SIZE) else {
                                break;
                            };
                            page = next;
                        }
                    }
                    crt.virtual_allocations.insert(
                        pointer,
                        VirtualRegion {
                            reserved_size,
                            committed_pages,
                        },
                    );
                    return Ok(ProviderReturn::U32(pointer));
                }
                if allocation_type & MEM_RESERVE != 0 {
                    // Reserving a specific address outside the synthetic heap is
                    // not supported; fail closed instead of aliasing memory.
                    crt.last_error = 487; // ERROR_INVALID_ADDRESS
                    return Ok(ProviderReturn::U32(0));
                }
                // MEM_COMMIT on an existing reservation: the address is rounded
                // down to the page boundary and the extent rounded up to pages,
                // matching VirtualAlloc's commit-range contract.
                let page_offset = requested_address & (VIRTUAL_PAGE_SIZE - 1);
                let aligned_address = requested_address - page_offset;
                let Some(span) = page_offset.checked_add(requested_size) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(commit_size) = round_up_u32(span, VIRTUAL_PAGE_SIZE) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(base) = virtual_region_base_for_range(crt, aligned_address, commit_size)
                else {
                    crt.last_error = 487; // ERROR_INVALID_ADDRESS
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(end) = aligned_address.checked_add(commit_size) else {
                    crt.last_error = 487;
                    return Ok(ProviderReturn::U32(0));
                };
                let region = crt
                    .virtual_allocations
                    .get_mut(&base)
                    .expect("validated virtual region");
                let mut page = aligned_address;
                while page < end {
                    region.committed_pages.insert(page);
                    page = page
                        .checked_add(VIRTUAL_PAGE_SIZE)
                        .expect("page address overflow after validated range");
                }
                Ok(ProviderReturn::U32(aligned_address))
            }
            InternalProvider::KernelVirtualFree => {
                const MEM_DECOMMIT: u32 = 0x4000;
                const MEM_RELEASE: u32 = 0x8000;
                let address = frame.arguments[0];
                let size = frame.arguments[1];
                let free_type = frame.arguments[2];
                if free_type == MEM_RELEASE {
                    if size != 0 {
                        crt.last_error = 87; // ERROR_INVALID_PARAMETER
                        return Ok(ProviderReturn::U32(0));
                    }
                    if !crt.virtual_allocations.contains_key(&address) {
                        crt.last_error = 487; // ERROR_INVALID_ADDRESS
                        return Ok(ProviderReturn::U32(0));
                    }
                    io.free(address).map_err(DispatchError::GuestIo)?;
                    crt.virtual_allocations.remove(&address);
                    return Ok(ProviderReturn::U32(1));
                }
                if free_type == MEM_DECOMMIT {
                    if address == 0 {
                        crt.last_error = 487; // ERROR_INVALID_ADDRESS
                        return Ok(ProviderReturn::U32(0));
                    }
                    // Windows decommits every page containing at least one byte
                    // in [address, address + size). A zero size is the special
                    // base-address form that decommits the entire reservation.
                    let (range_start, range_end) = if size == 0 {
                        let Some(region) = crt.virtual_allocations.get(&address) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        let Some(end) = address.checked_add(region.reserved_size) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        (address, end)
                    } else {
                        let Some(raw_end) = address.checked_add(size) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        let range_start = address & !(VIRTUAL_PAGE_SIZE - 1);
                        let Some(range_end) = round_up_u32(raw_end, VIRTUAL_PAGE_SIZE) else {
                            crt.last_error = 487;
                            return Ok(ProviderReturn::U32(0));
                        };
                        (range_start, range_end)
                    };
                    let Some(range_size) = range_end.checked_sub(range_start) else {
                        crt.last_error = 487;
                        return Ok(ProviderReturn::U32(0));
                    };
                    let Some(base) = virtual_region_base_for_range(crt, range_start, range_size)
                    else {
                        crt.last_error = 487;
                        return Ok(ProviderReturn::U32(0));
                    };
                    let mut committed_pages = Vec::new();
                    {
                        let region = crt
                            .virtual_allocations
                            .get(&base)
                            .expect("validated virtual region");
                        let mut page = range_start;
                        while page < range_end {
                            if region.committed_pages.contains(&page) {
                                committed_pages.push(page);
                            }
                            let Some(next) = page.checked_add(VIRTUAL_PAGE_SIZE) else {
                                break;
                            };
                            page = next;
                        }
                    }
                    // Decommitted pages lose their contents; a later commit sees
                    // zero-filled memory, matching fresh Windows pages.
                    for page in &committed_pages {
                        io.write_bytes(*page, &[0u8; VIRTUAL_PAGE_SIZE as usize])
                            .map_err(DispatchError::GuestIo)?;
                    }
                    let region = crt
                        .virtual_allocations
                        .get_mut(&base)
                        .expect("validated virtual region");
                    for page in &committed_pages {
                        region.committed_pages.remove(page);
                    }
                    return Ok(ProviderReturn::U32(1));
                }
                crt.last_error = 87; // ERROR_INVALID_PARAMETER
                Ok(ProviderReturn::U32(0))
            }
            // Bootstrap process environment is intentionally empty. Each call
            // returns a separate writable double-NUL block, and Free consumes a
            // returned pointer at most once.
            InternalProvider::KernelGetEnvironmentStrings => {
                let bytes = vec![0u8; 2];
                let pointer = io
                    .allocate(bytes.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.insert(pointer, bytes.len() as u32);
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelGetEnvironmentStringsW => {
                let bytes = vec![0u8; 4];
                let pointer = io
                    .allocate(bytes.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.insert(pointer, bytes.len() as u32);
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelFreeEnvironmentStringsA
            | InternalProvider::KernelFreeEnvironmentStringsW => {
                let pointer = frame.arguments[0];
                if !crt.environment_blocks.contains_key(&pointer) {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                }
                io.free(pointer).map_err(DispatchError::GuestIo)?;
                crt.environment_blocks.remove(&pointer);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelGetACP => Ok(ProviderReturn::U32(1252)),
            InternalProvider::KernelWideCharToMultiByte => {
                let code_page = frame.arguments[0];
                let Some(used_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                };
                let source = frame.arguments[2];
                let wide_count = frame.arguments[3] as i32;
                if source == 0 || wide_count < -1 || wide_count == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let destination = frame.arguments[4];
                let destination_capacity = frame.arguments[5] as i32;
                if destination_capacity < 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let default_pointer = frame.arguments[6];
                let used_default_pointer = frame.arguments[7];
                let default_byte = if default_pointer != 0 {
                    io.read_bytes(default_pointer, 1)
                        .map_err(DispatchError::GuestIo)?[0]
                } else {
                    b'?'
                };
                let units = read_wide_input(io, source, wide_count)?;
                let mut converted = Vec::new();
                let mut used_default = false;
                for scalar in utf16_units_to_scalars(&units) {
                    match scalar.and_then(|value| encode_scalar_to_ansi(value, used_code_page)) {
                        Some(bytes) => converted.extend_from_slice(&bytes),
                        None => {
                            used_default = true;
                            converted.push(default_byte);
                        }
                    }
                }
                let required = u32::try_from(converted.len())
                    .map_err(|_| DispatchError::GuestIo("converted string size overflow".into()))?;
                if destination_capacity == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if destination == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                if required > destination_capacity as u32 {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                io.write_bytes(destination, &converted)
                    .map_err(DispatchError::GuestIo)?;
                if used_default_pointer != 0 {
                    io.write_u32(used_default_pointer, u32::from(used_default))
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelMultiByteToWideChar => {
                let code_page = frame.arguments[0];
                let Some(used_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                };
                let source = frame.arguments[2];
                let byte_count = frame.arguments[3] as i32;
                if source == 0 || byte_count < -1 || byte_count == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let destination = frame.arguments[4];
                let destination_capacity = frame.arguments[5] as i32;
                if destination_capacity < 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = if byte_count == -1 {
                    let mut bytes = Vec::new();
                    let mut cursor = source;
                    loop {
                        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                        bytes.push(byte);
                        cursor = cursor
                            .checked_add(1)
                            .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                        if byte == 0 {
                            break;
                        }
                        if bytes.len() > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                    }
                    bytes
                } else {
                    let count = usize::try_from(byte_count)
                        .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                    if count > 8 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo("string too long".into()));
                    }
                    io.read_bytes(source, count)
                        .map_err(DispatchError::GuestIo)?
                };
                let mut units = Vec::new();
                if used_code_page == 65001 {
                    for ch in String::from_utf8_lossy(&bytes).chars() {
                        let mut buffer = [0u16; 2];
                        units.extend_from_slice(ch.encode_utf16(&mut buffer));
                    }
                } else {
                    for byte in bytes {
                        let ch = decode_bootstrap_ansi(byte, used_code_page).ok_or_else(|| {
                            DispatchError::GuestIo("unsupported code page".into())
                        })?;
                        let mut buffer = [0u16; 2];
                        units.extend_from_slice(ch.encode_utf16(&mut buffer));
                    }
                }
                let required = u32::try_from(units.len())
                    .map_err(|_| DispatchError::GuestIo("wide string size overflow".into()))?;
                if destination_capacity == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if destination == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                if units.len() > destination_capacity as usize {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                let mut wide = Vec::with_capacity(units.len() * 2);
                for unit in units {
                    wide.extend_from_slice(&unit.to_le_bytes());
                }
                io.write_bytes(destination, &wide)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelGetStdHandle => {
                let identifier = frame.arguments[0];
                match standard_handle_index(identifier) {
                    Some(index) => Ok(ProviderReturn::U32(crt.std_handles[index])),
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                }
            }
            InternalProvider::KernelSetStdHandle => {
                let identifier = frame.arguments[0];
                let handle = frame.arguments[1];
                match standard_handle_index(identifier) {
                    Some(index) => {
                        crt.std_handles[index] = handle;
                        Ok(ProviderReturn::U32(1))
                    }
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }
            InternalProvider::KernelGetFileType => {
                let handle = frame.arguments[0];
                if crt.std_handles.contains(&handle) {
                    Ok(ProviderReturn::U32(2)) // FILE_TYPE_CHAR
                } else if crt.file_handles.contains_key(&handle) {
                    Ok(ProviderReturn::U32(1)) // FILE_TYPE_DISK
                } else {
                    Ok(ProviderReturn::U32(0)) // FILE_TYPE_UNKNOWN
                }
            }
            InternalProvider::KernelSetHandleCount => Ok(ProviderReturn::U32(frame.arguments[0])),
            InternalProvider::KernelGetStringTypeA | InternalProvider::KernelGetStringTypeW => {
                let is_wide = frame.arguments.len() == 4;
                let (info_type, source, source_count, output) = if is_wide {
                    (
                        frame.arguments[0],
                        frame.arguments[1],
                        frame.arguments[2] as i32,
                        frame.arguments[3],
                    )
                } else {
                    (
                        frame.arguments[1],
                        frame.arguments[2],
                        frame.arguments[3] as i32,
                        frame.arguments[4],
                    )
                };
                if info_type != 1
                    || source == 0
                    || output == 0
                    || source_count == 0
                    || source_count < -1
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                let code_points: Vec<Option<u32>> = if is_wide {
                    let units = read_wide_input(io, source, source_count)?;
                    units
                        .into_iter()
                        .map(|unit| {
                            if (0xd800..=0xdfff).contains(&unit) {
                                None
                            } else {
                                Some(u32::from(unit))
                            }
                        })
                        .collect()
                } else {
                    let bytes = if source_count == -1 {
                        let mut bytes = Vec::new();
                        let mut cursor = source;
                        loop {
                            let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                            bytes.push(byte);
                            cursor = cursor
                                .checked_add(1)
                                .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                            if byte == 0 {
                                break;
                            }
                            if bytes.len() > 8 * 1024 * 1024 {
                                return Err(DispatchError::GuestIo("string too long".into()));
                            }
                        }
                        bytes
                    } else {
                        let count = usize::try_from(source_count)
                            .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                        if count > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                        io.read_bytes(source, count)
                            .map_err(DispatchError::GuestIo)?
                    };
                    bytes
                        .into_iter()
                        .map(|byte| Some(u32::from(byte)))
                        .collect()
                };
                let mut output_bytes = Vec::with_capacity(code_points.len() * 2);
                for code_point in code_points {
                    let bits = ctype1_bits(code_point.and_then(char::from_u32));
                    output_bytes.extend_from_slice(&bits.to_le_bytes());
                }
                io.write_bytes(output, &output_bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLCMapStringA | InternalProvider::KernelLCMapStringW => {
                let is_wide = matches!(
                    registration.implementation,
                    InternalProvider::KernelLCMapStringW
                );
                let flags = frame.arguments[1];
                let source = frame.arguments[2];
                let source_count = frame.arguments[3] as i32;
                let destination = frame.arguments[4];
                let destination_count = frame.arguments[5] as i32;
                const LCMAP_LOWERCASE: u32 = 0x0000_0100;
                const LCMAP_UPPERCASE: u32 = 0x0000_0200;
                const LCMAP_LINGUISTIC_CASING: u32 = 0x0100_0000;
                let casing = flags & (LCMAP_LOWERCASE | LCMAP_UPPERCASE);
                if source == 0
                    || source_count == 0
                    || source_count < -1
                    || destination_count < 0
                    || (destination_count > 0 && destination == 0)
                    || casing == 0
                    || casing == (LCMAP_LOWERCASE | LCMAP_UPPERCASE)
                    || flags & !(LCMAP_LOWERCASE | LCMAP_UPPERCASE | LCMAP_LINGUISTIC_CASING) != 0
                {
                    crt.last_error = 87; // ERROR_INVALID_PARAMETER
                    return Ok(ProviderReturn::U32(0));
                }
                let lowercase = casing == LCMAP_LOWERCASE;
                let (encoded, required) = if is_wide {
                    let units = read_wide_input(io, source, source_count)?;
                    // Legacy NLS casing uses simple, width-preserving mappings.
                    // Do not expand sharp-s or ligatures into multiple characters.
                    let mut mapped = Vec::with_capacity(units.len());
                    for item in char::decode_utf16(units.iter().copied()) {
                        match item {
                            Ok(ch) => {
                                let candidates: Vec<char> = if lowercase {
                                    ch.to_lowercase().collect()
                                } else {
                                    ch.to_uppercase().collect()
                                };
                                let chosen = if candidates.len() == 1 && candidates[0].len_utf16() == ch.len_utf16() {
                                    candidates[0]
                                } else { ch };
                                let mut buffer = [0u16; 2];
                                mapped.extend_from_slice(chosen.encode_utf16(&mut buffer));
                            }
                            Err(e) => mapped.push(e.unpaired_surrogate()),
                        }
                    }
                    let required = u32::try_from(mapped.len())
                        .map_err(|_| DispatchError::GuestIo("mapped string too long".into()))?;
                    let mut encoded = Vec::with_capacity(mapped.len() * 2);
                    for unit in mapped {
                        encoded.extend_from_slice(&unit.to_le_bytes());
                    }
                    (encoded, required)
                } else {
                    let bytes = if source_count == -1 {
                        let mut bytes = Vec::new();
                        let mut cursor = source;
                        loop {
                            let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                            bytes.push(byte);
                            cursor = cursor
                                .checked_add(1)
                                .ok_or_else(|| DispatchError::GuestIo("string overflow".into()))?;
                            if byte == 0 {
                                break;
                            }
                            if bytes.len() > 8 * 1024 * 1024 {
                                return Err(DispatchError::GuestIo("string too long".into()));
                            }
                        }
                        bytes
                    } else {
                        let count = usize::try_from(source_count)
                            .map_err(|_| DispatchError::GuestIo("invalid byte count".into()))?;
                        if count > 8 * 1024 * 1024 {
                            return Err(DispatchError::GuestIo("string too long".into()));
                        }
                        io.read_bytes(source, count)
                            .map_err(DispatchError::GuestIo)?
                    };
                    let mapped: Vec<u8> = bytes
                        .into_iter()
                        .map(|byte| {
                            if byte == 0 {
                                0
                            } else if lowercase {
                                byte.to_ascii_lowercase()
                            } else {
                                byte.to_ascii_uppercase()
                            }
                        })
                        .collect();
                    let required = u32::try_from(mapped.len())
                        .map_err(|_| DispatchError::GuestIo("mapped string too long".into()))?;
                    (mapped, required)
                };
                if destination_count == 0 {
                    return Ok(ProviderReturn::U32(required));
                }
                if required > destination_count as u32 {
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                io.write_bytes(destination, &encoded)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(required))
            }
            InternalProvider::KernelGlobalAlloc => {
                let size = frame.arguments[1];
                let pointer = io.allocate(size).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelGlobalFree => {
                io.free(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelGlobalLock => {
                let pointer = frame.arguments[0];
                io.allocation_size(pointer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelGlobalUnlock => {
                io.allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelRaiseException => {
                return Err(DispatchError::InvalidArgument {provider:"KERNEL32.dll!RaiseException",argument:0,value:frame.arguments[0]});
            }
            InternalProvider::KernelGlobalHandle => {
                let p=frame.arguments[0];
                if p!=0 && io.allocation_size(p).is_ok(){Ok(ProviderReturn::U32(p))}
                else{crt.last_error=6;Ok(ProviderReturn::U32(0))}
            }
            InternalProvider::KernelGlobalSize => {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::CrtMemset => {
                let destination = frame.arguments[0];
                let value = frame.arguments[1] as u8;
                let count = frame.arguments[2] as usize;
                if count > 256 * 1024 * 1024 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!memset",
                        argument: 2,
                        value: frame.arguments[2],
                    });
                }
                let bytes = vec![value; count];
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtMemcpy | InternalProvider::CrtMemmove => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if count > 256 * 1024 * 1024 {
                    return Err(DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!memcpy",
                        argument: 2,
                        value: frame.arguments[2],
                    });
                }
                let bytes = io
                    .read_bytes(source, count)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtMemcmp => {
                let first = frame.arguments[0];
                let second = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let left = io
                    .read_bytes(first, count)
                    .map_err(DispatchError::GuestIo)?;
                let right = io
                    .read_bytes(second, count)
                    .map_err(DispatchError::GuestIo)?;
                let mut result = 0i32;
                for (a, b) in left.iter().zip(right.iter()) {
                    if a != b {
                        result = i32::from(*a) - i32::from(*b);
                        break;
                    }
                }
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::CrtStrlen => {
                let mut address = frame.arguments[0];
                let mut length = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    length = length
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strlen length overflow".into()))?;
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strlen address overflow".into()))?;
                    if length > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strlen exceeded safety bound".into(),
                        ));
                    }
                }
                Ok(ProviderReturn::U32(length))
            }
            InternalProvider::CrtStrcpy => {
                let destination = frame.arguments[0];
                let mut source = frame.arguments[1];
                let mut offset = 0u32;
                loop {
                    let byte = io.read_bytes(source, 1).map_err(DispatchError::GuestIo)?[0];
                    let target = destination.checked_add(offset).ok_or_else(|| {
                        DispatchError::GuestIo("strcpy destination overflow".into())
                    })?;
                    io.write_bytes(target, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    offset = offset
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcpy offset overflow".into()))?;
                    if byte == 0 {
                        break;
                    }
                    source = source
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcpy source overflow".into()))?;
                    if offset > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strcpy exceeded safety bound".into(),
                        ));
                    }
                }
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtStrcmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let result = loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        break i32::from(a) - i32::from(b);
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp left overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp right overflow".into()))?;
                };
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::CrtEhProlog => Ok(ProviderReturn::Void),
            InternalProvider::CrtSetMbCp => {
                let previous = crt.mb_codepage;
                crt.mb_codepage = frame.arguments[0] as i32;
                Ok(ProviderReturn::U32(previous as u32))
            }
            InternalProvider::CrtOnexit => {
                let callback = frame.arguments[0];
                if callback == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.onexit_callbacks.push(callback);
                Ok(ProviderReturn::U32(callback))
            }
            InternalProvider::CrtDllonexit => {
                let callback = frame.arguments[0];
                let begin_pointer = frame.arguments[1];
                let end_pointer = frame.arguments[2];
                if callback == 0 || begin_pointer == 0 || end_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let begin = io.read_u32(begin_pointer).map_err(DispatchError::GuestIo)?;
                let mut end = io.read_u32(end_pointer).map_err(DispatchError::GuestIo)?;
                // The retail CRT accepts an initially empty DLL onexit table:
                // both pointers are null until the first callback is registered.
                // A half-initialized pair is malformed and must not be repaired
                // by guessing which pointer the caller intended.
                if (begin == 0) != (end == 0) || end < begin || (end - begin) % 4 != 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let used = end - begin;
                let capacity = if begin == 0 {
                    0
                } else {
                    io.allocation_size(begin).map_err(DispatchError::GuestIo)?
                };
                if used > capacity {
                    return Ok(ProviderReturn::U32(0));
                }
                let required = used.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("__dllonexit table size overflow".into())
                })?;
                if required > capacity {
                    // Retail MSVCRT grows this table by 0x10 bytes per
                    // expansion: _msize(begin) + 0x10, followed by realloc.
                    // GuestIo exposes allocate/copy/free rather than host
                    // realloc, so preserve the guest-visible capacity policy
                    // while keeping the old table intact until allocation and
                    // copy have succeeded.
                    let new_capacity = capacity.checked_add(0x10).ok_or_else(|| {
                        DispatchError::GuestIo("__dllonexit table growth overflow".into())
                    })?;
                    if new_capacity < required || new_capacity > 0x0100_0000 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let new_begin = io.allocate(new_capacity).map_err(DispatchError::GuestIo)?;
                    if new_begin == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let old_callbacks = if used == 0 {
                        Vec::new()
                    } else {
                        io.read_bytes(begin, used as usize)
                            .map_err(DispatchError::GuestIo)?
                    };
                    io.write_bytes(new_begin, &old_callbacks)
                        .map_err(DispatchError::GuestIo)?;
                    let new_end = new_begin.checked_add(used).ok_or_else(|| {
                        DispatchError::GuestIo("__dllonexit end pointer overflow".into())
                    })?;
                    io.write_u32(begin_pointer, new_begin)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(end_pointer, new_end)
                        .map_err(DispatchError::GuestIo)?;
                    if begin != 0 {
                        io.free(begin).map_err(DispatchError::GuestIo)?;
                    }
                    end = new_end;
                }
                io.write_u32(end, callback)
                    .map_err(DispatchError::GuestIo)?;
                let next_end = end.checked_add(4).ok_or_else(|| {
                    DispatchError::GuestIo("__dllonexit end pointer overflow".into())
                })?;
                io.write_u32(end_pointer, next_end)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(callback))
            }
            InternalProvider::KernelLocalAlloc => {
                let size = frame.arguments[1];
                let pointer = io.allocate(size).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelLocalFree => {
                io.free(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelLocalLock => {
                let pointer = frame.arguments[0];
                io.allocation_size(pointer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelLocalUnlock => {
                io.allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLocalSize => {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::KernelGetVersion => {
                // Compatibility profile: Windows 2000 (5.0, build 2195).
                Ok(ProviderReturn::U32(0x0893_0005))
            }
            InternalProvider::KernelGetOEMCP => Ok(ProviderReturn::U32(437)),
            InternalProvider::KernelGetCPInfo => {
                let code_page = frame.arguments[0];
                let output = frame.arguments[1];
                if output == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(resolved_code_page) = resolve_bootstrap_code_page(code_page) else {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                };
                let max_char_size: u32 = if resolved_code_page == 65001 { 4 } else { 1 };
                let mut info = [0u8; 20];
                info[..4].copy_from_slice(&max_char_size.to_le_bytes());
                info[4] = b'?';
                io.write_bytes(output, &info)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelGetProcessVersion => {
                let process_id = frame.arguments[0];
                Ok(ProviderReturn::U32(if process_id == 0 || process_id == 1 {
                    0x0004_0000
                } else {
                    0
                }))
            }
            InternalProvider::KernelGetCurrentProcessId => Ok(ProviderReturn::U32(1)),
            InternalProvider::KernelGetCurrentThreadId => Ok(ProviderReturn::U32(crt.thread_id)),
            InternalProvider::KernelCreateThread => {
                let [security, stack_size, entry, parameter, flags, id_out] = frame
                    .arguments
                    .as_slice()
                    .try_into()
                    .expect("CreateThread ABI");
                if security != 0 || flags & !4 != 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported CreateThread security={security:#x} flags={flags:#x}"
                    )));
                }
                Ok(ProviderReturn::Thread(ThreadAction::Create {
                    stack_size,
                    entry,
                    parameter,
                    suspended: flags & 4 != 0,
                    id_out,
                }))
            }
            InternalProvider::KernelResumeThread => Ok(ProviderReturn::Thread(
                ThreadAction::Resume(frame.arguments[0]),
            )),
            InternalProvider::KernelExitThread => Ok(ProviderReturn::Thread(ThreadAction::Exit(
                frame.arguments[0],
            ))),
            InternalProvider::KernelGetCurrentProcess => Ok(ProviderReturn::U32(u32::MAX)),
            InternalProvider::KernelGetCurrentThread => Ok(ProviderReturn::U32(u32::MAX - 1)),
            InternalProvider::GdiGetStockObject => {
                let index = frame.arguments[0] as i32;
                let handle = if let Some(handle) = crt.stock_gdi_objects.get(&index).copied() {
                    handle
                } else {
                    let handle = gdi_next_handle(crt);
                    crt.stock_gdi_objects.insert(index, handle);
                    let object = match index {
                        0 => GdiObject::Brush(0x00ff_ffff), // WHITE_BRUSH
                        1 => GdiObject::Brush(0x00c0_c0c0), // LTGRAY_BRUSH
                        2 => GdiObject::Brush(0x0080_8080), // GRAY_BRUSH
                        3 => GdiObject::Brush(0x0040_4040), // DKGRAY_BRUSH
                        4 => GdiObject::Brush(0x0000_0000), // BLACK_BRUSH
                        5 => GdiObject::Brush(u32::MAX),    // NULL_BRUSH / HOLLOW_BRUSH
                        10 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "Terminal".into(),
                        }), // OEM_FIXED_FONT
                        11 | 16 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "Courier New".into(),
                        }), // ANSI_FIXED_FONT / SYSTEM_FIXED_FONT
                        12 | 13 | 14 | 17 => GdiObject::Font(GdiFont {
                            height: 16,
                            width: 0,
                            weight: 400,
                            italic: false,
                            charset: 0,
                            facename: "MS Sans Serif".into(),
                        }), // ANSI_VAR_FONT / SYSTEM_FONT / DEVICE_DEFAULT_FONT / DEFAULT_GUI_FONT
                        _ => GdiObject::Other,
                    };
                    crt.gdi_objects.insert(handle, object);
                    handle
                };
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiCreateSolidBrush => {
                let color = frame.arguments[0] & 0x00ff_ffff;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(handle, GdiObject::Brush(color));
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::CrtMalloc => {
                let pointer = io
                    .allocate(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CrtCalloc => {
                let total = frame.arguments[0].checked_mul(frame.arguments[1]).ok_or(
                    DispatchError::InvalidArgument {
                        provider: "MSVCRT.dll!calloc",
                        argument: 1,
                        value: frame.arguments[1],
                    },
                )?;
                let pointer = io.allocate(total).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CrtRealloc => {
                let old_pointer = frame.arguments[0];
                let new_size = frame.arguments[1];
                if old_pointer == 0 {
                    let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(pointer));
                }
                let old_size = io
                    .allocation_size(old_pointer)
                    .map_err(DispatchError::GuestIo)?;
                let keep = old_size.min(new_size) as usize;
                let bytes = io
                    .read_bytes(old_pointer, keep)
                    .map_err(DispatchError::GuestIo)?;
                let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.free(old_pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CrtFree => {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    io.free(pointer).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::CrtMsize => {
                let size = io
                    .allocation_size(frame.arguments[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::CrtCtype(kind) => {
                let value = frame.arguments[0] as i32;
                let byte = (value & 0xff) as u8;
                let result = match kind {
                    CtypeKind::Print => (0x20..=0x7e).contains(&byte),
                    CtypeKind::Cntrl => byte < 0x20 || byte == 0x7f,
                    CtypeKind::Space => {
                        matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
                    }
                    CtypeKind::Blank => byte == b' ' || byte == b'\t',
                    CtypeKind::Graph => (0x21..=0x7e).contains(&byte),
                    CtypeKind::Alnum => byte.is_ascii_alphanumeric(),
                    CtypeKind::Alpha => byte.is_ascii_alphabetic(),
                    CtypeKind::Digit => byte.is_ascii_digit(),
                    CtypeKind::Xdigit => byte.is_ascii_hexdigit(),
                    CtypeKind::Lower => byte.is_ascii_lowercase(),
                    CtypeKind::Upper => byte.is_ascii_uppercase(),
                    CtypeKind::Punct => byte.is_ascii_punctuation(),
                    CtypeKind::Ascii => byte < 0x80,
                    CtypeKind::ToLower => byte.is_ascii_uppercase(),
                    CtypeKind::ToUpper => byte.is_ascii_lowercase(),
                };
                match kind {
                    CtypeKind::ToLower => {
                        let converted = if result {
                            byte.to_ascii_lowercase()
                        } else {
                            byte
                        };
                        Ok(ProviderReturn::U32(u32::from(converted)))
                    }
                    CtypeKind::ToUpper => {
                        let converted = if result {
                            byte.to_ascii_uppercase()
                        } else {
                            byte
                        };
                        Ok(ProviderReturn::U32(u32::from(converted)))
                    }
                    _ => Ok(ProviderReturn::U32(u32::from(result))),
                }
            }
            InternalProvider::CrtStrdup => {
                let source = frame.arguments[0];
                let mut bytes = Vec::new();
                let mut address = source;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    bytes.push(byte);
                    if byte == 0 {
                        break;
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strdup address overflow".into()))?;
                    if bytes.len() > 16 * 1024 * 1024 {
                        return Err(DispatchError::GuestIo(
                            "strdup exceeded safety bound".into(),
                        ));
                    }
                }
                let length = u32::try_from(bytes.len())
                    .map_err(|_| DispatchError::GuestIo("strdup size overflow".into()))?;
                let destination = io.allocate(length).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::KernelLstrlenA => {
                let mut address = frame.arguments[0];
                if address == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut length = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    length = length.saturating_add(1);
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrlenA overflow".into()))?;
                }
                Ok(ProviderReturn::U32(length))
            }
            InternalProvider::UserGetCursorPos => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&crt.cursor_position.0.to_le_bytes());
                bytes.extend_from_slice(&crt.cursor_position.1.to_le_bytes());
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetCursorPos => {
                crt.cursor_position = (frame.arguments[0] as i32, frame.arguments[1] as i32);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLocalReAlloc | InternalProvider::KernelGlobalReAlloc => {
                let old_pointer = frame.arguments[0];
                let new_size = frame.arguments[1];
                if old_pointer == 0 {
                    let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(pointer));
                }
                let old_size = io
                    .allocation_size(old_pointer)
                    .map_err(DispatchError::GuestIo)?;
                let keep = old_size.min(new_size) as usize;
                let bytes = io
                    .read_bytes(old_pointer, keep)
                    .map_err(DispatchError::GuestIo)?;
                let pointer = io.allocate(new_size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pointer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.free(old_pointer).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::CppLockitCtor => Ok(ProviderReturn::U32(frame.ecx)),
            InternalProvider::CppLockitDtor => Ok(ProviderReturn::Void),
            InternalProvider::KernelGetStartupInfoA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let mut buffer = [0u8; 68];
                buffer[0..4].copy_from_slice(&68u32.to_le_bytes());
                io.write_bytes(pointer, &buffer)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetModuleHandleA => {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(crt.main_module_base));
                }
                let mut bytes = Vec::new();
                let mut address = name_pointer;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    bytes.push(byte.to_ascii_lowercase());
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("module name overflow".into()))?;
                    if bytes.len() > 4096 {
                        return Err(DispatchError::GuestIo("module name too long".into()));
                    }
                }
                let raw = String::from_utf8_lossy(&bytes);
                let basename = raw.rsplit(['/', '\\']).next().unwrap_or(&raw).to_owned();
                let mut candidates = vec![basename.clone()];
                if !basename.contains('.') {
                    candidates.push(format!("{basename}.dll"));
                    candidates.push(format!("{basename}.exe"));
                }
                let mut result = candidates
                    .iter()
                    .find_map(|candidate| crt.modules.get(candidate).copied())
                    .unwrap_or(0);
                if result == 0 {
                    if basename == "ddraw.dll" {
                        result = 0x7300_0000;
                        crt.modules.insert(basename.to_owned(), result);
                    } else if basename == "dinput.dll" {
                        result = 0x7300_1000;
                        crt.modules.insert(basename.to_owned(), result);
                    }
                }
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::KernelSetErrorMode => {
                let previous = crt.error_mode;
                crt.error_mode = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::KernelExitProcess => Err(DispatchError::GuestProcessExit {
                exit_code: frame.arguments[0],
            }),
            InternalProvider::KernelGetModuleFileNameA => {
                let module = frame.arguments[0];
                let buffer = frame.arguments[1];
                let size = frame.arguments[2] as usize;
                if buffer == 0 || size == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let Some(path) = crt.module_file_names.get(&base) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let bytes = path.as_bytes();
                let copy = bytes.len().min(size.saturating_sub(1));
                io.write_bytes(buffer, &bytes[..copy])
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer
                        .checked_add(copy as u32)
                        .ok_or_else(|| DispatchError::GuestIo("filename buffer overflow".into()))?,
                    &[0u8],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(copy as u32))
            }
            InternalProvider::KernelGetSystemDirectoryA => {
                const SYSTEM_DIRECTORY: &[u8] = b"C:\\Windows\\System32";
                let buffer = frame.arguments[0];
                let size = frame.arguments[1] as usize;
                let required = SYSTEM_DIRECTORY.len() + 1;
                if buffer == 0 || size < required {
                    return Ok(ProviderReturn::U32(required as u32));
                }
                io.write_bytes(buffer, SYSTEM_DIRECTORY)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer
                        .checked_add(SYSTEM_DIRECTORY.len() as u32)
                        .ok_or_else(|| {
                            DispatchError::GuestIo("system directory buffer overflow".into())
                        })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(SYSTEM_DIRECTORY.len() as u32))
            }
            InternalProvider::KernelGetCurrentDirectoryA => {
                let size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let directory = current_guest_directory(crt);
                let required = directory.len() + 1;
                if buffer == 0 || size < required {
                    return Ok(ProviderReturn::U32(required as u32));
                }
                io.write_bytes(buffer, directory.as_bytes())
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    buffer.checked_add(directory.len() as u32).ok_or_else(|| {
                        DispatchError::GuestIo("current directory buffer overflow".into())
                    })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(directory.len() as u32))
            }
            InternalProvider::KernelGetFullPathNameA => {
                let directory = current_guest_directory(crt);
                guest_full_path_name_a(io, &mut crt.last_error, &frame.arguments, directory.as_bytes())
            }
            InternalProvider::KernelGetCommandLineA => {
                Ok(ProviderReturn::U32(CRT_CMDLINE_GUEST_ADDRESS))
            }
            InternalProvider::KernelGetCommandLineW => {
                Ok(ProviderReturn::U32(CRT_WCMDLINE_GUEST_ADDRESS))
            }
            InternalProvider::KernelGetTimeZoneInformation => {
                const TIME_ZONE_ID_UNKNOWN: u32 = 0;
                const TIME_ZONE_INFORMATION_SIZE: usize = 172;
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    io.write_bytes(pointer, &[0u8; TIME_ZONE_INFORMATION_SIZE])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(TIME_ZONE_ID_UNKNOWN))
            }
            InternalProvider::KernelGetLocalTime | InternalProvider::KernelGetSystemTime => {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    let (seconds, millis) = current_unix_time();
                    write_system_time(io, pointer, seconds, millis)?;
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelFileTimeToSystemTime => {
                let file_time_pointer = frame.arguments[0];
                let system_time_pointer = frame.arguments[1];
                if file_time_pointer == 0 || system_time_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let low = io
                    .read_u32(file_time_pointer)
                    .map_err(DispatchError::GuestIo)? as u64;
                let high = io
                    .read_u32(file_time_pointer.wrapping_add(4))
                    .map_err(DispatchError::GuestIo)? as u64;
                let file_time = low | (high << 32);
                let seconds_since_1601 = (file_time / 10_000_000) as i64;
                let millis = ((file_time % 10_000_000) / 10_000) as u16;
                let unix_seconds = seconds_since_1601 - 116_444_736_000;
                write_system_time(io, system_time_pointer, unix_seconds, millis)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelFileTimeToLocalFileTime
            | InternalProvider::KernelLocalFileTimeToFileTime => {
                let source = frame.arguments[0];
                let destination = frame.arguments[1];
                if source == 0 || destination == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = io.read_bytes(source, 8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelSetUnhandledExceptionFilter => {
                let previous = crt.unhandled_exception_filter;
                crt.unhandled_exception_filter = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::KernelSystemTimeToFileTime => {
                let system_time_pointer = frame.arguments[0];
                let file_time_pointer = frame.arguments[1];
                if system_time_pointer == 0 || file_time_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let bytes = io
                    .read_bytes(system_time_pointer, 16)
                    .map_err(DispatchError::GuestIo)?;
                let mut fields = [0u16; 8];
                for (index, field) in fields.iter_mut().enumerate() {
                    *field = u16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]]);
                }
                let year = i64::from(fields[0]);
                if year < 1601 {
                    return Ok(ProviderReturn::U32(0));
                }
                let unix_seconds = system_time_fields_to_unix(&fields);
                let file_time = (unix_seconds + 116_444_736_000) as u64 * 10_000_000
                    + u64::from(fields[7]) * 10_000;
                io.write_u32(file_time_pointer, file_time as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(file_time_pointer.wrapping_add(4), (file_time >> 32) as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::CrtMbsRchr | InternalProvider::CrtStrRchr => {
                let string = frame.arguments[0];
                let needle = (frame.arguments[1] & 0xff) as u8;
                let mut address = string;
                let mut found = 0u32;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == needle {
                        found = address;
                    }
                    if byte == 0 {
                        break;
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strrchr overflow".into()))?;
                }
                Ok(ProviderReturn::U32(found))
            }
            InternalProvider::CrtMbsChr | InternalProvider::CrtStrChr => {
                let string = frame.arguments[0];
                let needle = (frame.arguments[1] & 0xff) as u8;
                let mut address = string;
                loop {
                    let byte = io.read_bytes(address, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == needle {
                        return Ok(ProviderReturn::U32(address));
                    }
                    if byte == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    address = address
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strchr overflow".into()))?;
                }
            }
            InternalProvider::CrtMbsInc => {
                let pointer = frame.arguments[0];
                io.read_bytes(pointer, 1).map_err(DispatchError::GuestIo)?;
                let next = pointer
                    .checked_add(1)
                    .ok_or_else(|| DispatchError::GuestIo("_mbsinc overflow".into()))?;
                Ok(ProviderReturn::U32(next))
            }
            InternalProvider::KernelLstrcpynA => {
                let destination = frame.arguments[0];
                let mut source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if destination == 0 || count == 0 {
                    return Ok(ProviderReturn::U32(destination));
                }
                let mut written = 0usize;
                while written + 1 < count {
                    let byte = io.read_bytes(source, 1).map_err(DispatchError::GuestIo)?[0];
                    let target = destination
                        .checked_add(written as u32)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcpynA overflow".into()))?;
                    io.write_bytes(target, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    written += 1;
                    if byte == 0 {
                        return Ok(ProviderReturn::U32(destination));
                    }
                    source = source.checked_add(1).ok_or_else(|| {
                        DispatchError::GuestIo("lstrcpynA source overflow".into())
                    })?;
                }
                let target = destination
                    .checked_add(written as u32)
                    .ok_or_else(|| DispatchError::GuestIo("lstrcpynA overflow".into()))?;
                io.write_bytes(target, &[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::KernelFindResourceA => {
                let module = frame.arguments[0];
                let name = ResourceKey::from_guest(io, frame.arguments[1])?;
                let kind = ResourceKey::from_guest(io, frame.arguments[2])?;
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let Some((data_rva, size)) = find_pe_resource(io, base, &kind, &name)? else {
                    return Ok(ProviderReturn::U32(0));
                };
                let handle = crt.next_resource_handle;
                crt.next_resource_handle = crt.next_resource_handle.saturating_add(1);
                crt.resource_handles.insert(
                    handle,
                    ResourceHandle {
                        module_base: base,
                        data_rva,
                        size,
                    },
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::KernelLoadResource => {
                let handle = frame.arguments[1];
                if crt.resource_handles.contains_key(&handle) {
                    Ok(ProviderReturn::U32(handle))
                } else {
                    Ok(ProviderReturn::U32(0))
                }
            }
            InternalProvider::KernelLockResource => {
                let handle = frame.arguments[0];
                let Some(resource) = crt.resource_handles.get(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let pointer = resource
                    .module_base
                    .checked_add(resource.data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("resource pointer overflow".into()))?;
                Ok(ProviderReturn::U32(pointer))
            }
            InternalProvider::KernelSizeofResource => {
                let handle = frame.arguments[1];
                let size = crt
                    .resource_handles
                    .get(&handle)
                    .map(|resource| resource.size)
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(size))
            }
            InternalProvider::UserLoadStringA => {
                let module = frame.arguments[0];
                let string_id = frame.arguments[1];
                let buffer = frame.arguments[2];
                let max_chars = frame.arguments[3] as usize;
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let block_id = (string_id / 16) + 1;
                let index = (string_id % 16) as usize;
                let Some((data_rva, _)) =
                    find_pe_resource(io, base, &ResourceKey::Id(6), &ResourceKey::Id(block_id))?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                let data_va = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                let mut cursor = data_va;
                let mut found: Option<(u32, usize)> = None;
                for current in 0..16usize {
                    let length = io_u16(io, cursor)? as usize;
                    let text_va = cursor
                        .checked_add(2)
                        .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                    if current == index {
                        found = Some((text_va, length));
                        break;
                    }
                    cursor = text_va
                        .checked_add((length * 2) as u32)
                        .ok_or_else(|| DispatchError::GuestIo("string resource overflow".into()))?;
                }
                let Some((text_va, length)) = found else {
                    return Ok(ProviderReturn::U32(0));
                };
                if buffer == 0 || max_chars == 0 {
                    return Ok(ProviderReturn::U32(length.min(0xffff) as u32));
                }
                let utf16 = io
                    .read_bytes(text_va, length * 2)
                    .map_err(DispatchError::GuestIo)?;
                let mut output = Vec::new();
                for pair in utf16.chunks_exact(2) {
                    let unit = u16::from_le_bytes([pair[0], pair[1]]);
                    let byte = if unit <= 0xff { unit as u8 } else { b'?' };
                    output.push(byte);
                    if output.len() + 1 >= max_chars {
                        break;
                    }
                }
                let written = output.len();
                if hud_text_trace(2) {
                    eprintln!("HUD_RESOURCE caller={:#x} module={module:#x} id={string_id:#x} dest={buffer:#x} utf16_len={length} output_len={written} text=\"{}\"",frame.return_address,hud_ansi_preview(&output));
                }
                output.push(0);
                io.write_bytes(buffer, &output)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(written as u32))
            }
            InternalProvider::KernelLstrcatA => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let mut cursor = destination;
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                }
                let mut source_cursor = source;
                loop {
                    let byte = io
                        .read_bytes(source_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    io.write_bytes(cursor, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                    if byte == 0 {
                        break;
                    }
                    source_cursor = source_cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcatA overflow".into()))?;
                }
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::KernelLstrcmpiA => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        let result = i32::from(a) - i32::from(b);
                        return Ok(ProviderReturn::U32(result as u32));
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcmpiA overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("lstrcmpiA overflow".into()))?;
                }
            }
            InternalProvider::UserSetWindowsHookExA => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.hooks.insert(
                    handle,
                    (
                        frame.arguments[0],
                        frame.arguments[1],
                        frame.arguments[2],
                        frame.arguments[3],
                    ),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserUnhookWindowsHookEx => {
                let removed = crt.hooks.remove(&frame.arguments[0]).is_some();
                Ok(ProviderReturn::U32(u32::from(removed)))
            }
            InternalProvider::UserFindWindowA => {
                let class_pointer = frame.arguments[0];
                let title_pointer = frame.arguments[1];
                let class_name = if class_pointer == 0 {
                    "<null>".to_owned()
                } else if class_pointer < 0x1_0000 {
                    format!("#ATOM:{class_pointer:#06x}")
                } else {
                    read_guest_ascii(io, class_pointer)?
                };
                let title = if title_pointer == 0 {
                    "<null>".to_owned()
                } else if title_pointer < 0x1_0000 {
                    format!("#ATOM:{title_pointer:#06x}")
                } else {
                    read_guest_ascii(io, title_pointer)?
                };
                let hwnd = find_window_a(crt, io, class_pointer, title_pointer)?;
                eprintln!(
                    "FINDWINDOWA class={class_name:?} title={title:?} class_ptr={class_pointer:#010x} title_ptr={title_pointer:#010x} result={hwnd:#010x}",
                );
                Ok(ProviderReturn::U32(hwnd))
            }
            InternalProvider::UserLoadIconA | InternalProvider::UserLoadCursorA => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiLoadBitmapA => {
                let module = frame.arguments[0];
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let key = ResourceKey::from_guest(io, frame.arguments[1])?;
                let Some((data_rva, size)) = find_pe_resource(io, base, &ResourceKey::Id(2), &key)?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                if size < 40 {
                    return Err(DispatchError::GuestIo("bitmap resource too small".into()));
                }
                let data = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("bitmap resource overflow".into()))?;
                let raw = io
                    .read_bytes(data, size as usize)
                    .map_err(DispatchError::GuestIo)?;
                let width = i32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
                let raw_height = i32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
                let bit_count = u16::from_le_bytes([raw[14], raw[15]]) as u32;
                let compression = u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
                let colors_used = u32::from_le_bytes([raw[32], raw[33], raw[34], raw[35]]);
                if width <= 0
                    || raw_height == 0
                    || compression != 0
                    || !matches!(bit_count, 1 | 4 | 8 | 16 | 24 | 32)
                {
                    return Err(DispatchError::GuestIo(format!(
                        "unsupported bitmap resource {width}x{raw_height} {bit_count}bpp compression={compression}"
                    )));
                }
                let height = raw_height.abs();
                let bottom_up = raw_height > 0;
                let header_size = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
                let palette_count = if bit_count <= 8 {
                    if colors_used == 0 {
                        1usize << bit_count
                    } else {
                        colors_used as usize
                    }
                } else if colors_used > 0 {
                    colors_used as usize
                } else {
                    0
                };
                let palette_offset = header_size;
                let pixel_offset = palette_offset + palette_count * 4;
                let row_stride = (((width as usize) * bit_count as usize + 31) / 32) * 4;
                if pixel_offset + row_stride * height as usize > raw.len() {
                    return Err(DispatchError::GuestIo("truncated bitmap resource".into()));
                }
                let total = (width as u32) * (height as u32) * 4;
                let pixels = io.allocate(total).map_err(DispatchError::GuestIo)?;
                let mut output = vec![0u8; total as usize];
                for y in 0..height as usize {
                    let src_y = if bottom_up {
                        height as usize - 1 - y
                    } else {
                        y
                    };
                    let row = &raw[pixel_offset + src_y * row_stride..];
                    for x in 0..width as usize {
                        let out = (y * width as usize + x) * 4;
                        let (b, g, r) = match bit_count {
                            32 => (row[x * 4], row[x * 4 + 1], row[x * 4 + 2]),
                            24 => (row[x * 3], row[x * 3 + 1], row[x * 3 + 2]),
                            16 => {
                                let value = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                                let r5 = ((value >> 10) & 0x1f) as u8;
                                let g5 = ((value >> 5) & 0x1f) as u8;
                                let b5 = (value & 0x1f) as u8;
                                (
                                    (b5 << 3) | (b5 >> 2),
                                    (g5 << 3) | (g5 >> 2),
                                    (r5 << 3) | (r5 >> 2),
                                )
                            }
                            8 | 4 | 1 => {
                                let index = match bit_count {
                                    8 => row[x] as usize,
                                    4 => {
                                        let byte = row[x / 2];
                                        if x % 2 == 0 {
                                            (byte >> 4) as usize
                                        } else {
                                            (byte & 0xf) as usize
                                        }
                                    }
                                    _ => {
                                        let byte = row[x / 8];
                                        if byte & (0x80 >> (x % 8)) != 0 {
                                            1
                                        } else {
                                            0
                                        }
                                    }
                                };
                                let entry =
                                    palette_offset + index.min(palette_count.saturating_sub(1)) * 4;
                                (raw[entry], raw[entry + 1], raw[entry + 2])
                            }
                            _ => (0, 0, 0),
                        };
                        output[out] = b;
                        output[out + 1] = g;
                        output[out + 2] = r;
                        output[out + 3] = 0xff;
                    }
                }
                io.write_bytes(pixels, &output)
                    .map_err(DispatchError::GuestIo)?;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Bitmap(GdiBitmap {
                        width,
                        height,
                        bpp: 32,
                        pixels,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserGetSystemMetrics => {
                let value = match frame.arguments[0] {
                    0 => 1024,
                    1 => 768,
                    2 | 3 => 17,
                    4 => 19,
                    5 | 6 => 1,
                    7 | 8 => 3,
                    9 | 10 => 17,
                    11 | 12 | 13 | 14 => 32,
                    15 => 19,
                    16 => 1024,
                    17 => 768,
                    _ => 0,
                };
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::GdiCreateObject => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiSelectObject => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiDeleteObject => {
                let handle = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(gdi_delete_object(
                    io, crt, handle,
                )?)))
            }
            InternalProvider::GdiDeleteDC => {
                let handle = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(gdi_delete_dc(crt, handle))))
            }
            InternalProvider::GdiCreateCompatibleDC => {
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd: 0,
                        is_window_dc: false,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiCreateCompatibleBitmap => {
                let width = frame.arguments[1] as i32;
                let height = frame.arguments[2] as i32;
                if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
                    return Ok(ProviderReturn::U32(0));
                }
                let size = (width as u32) * (height as u32) * 4;
                let pixels = io.allocate(size).map_err(DispatchError::GuestIo)?;
                io.write_bytes(pixels, &vec![0u8; size as usize])
                    .map_err(DispatchError::GuestIo)?;
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Bitmap(GdiBitmap {
                        width,
                        height,
                        bpp: 32,
                        pixels,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiCreateFont => {
                let is_indirect = frame.arguments.len() == 1;
                let (mut height, mut width, mut weight, italic, charset, face) = if is_indirect {
                    let pointer = frame.arguments[0];
                    if pointer == 0 {
                        return Ok(ProviderReturn::U32(0));
                    }
                    let raw = io.read_bytes(pointer, 60).map_err(DispatchError::GuestIo)?;
                    let height = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                    let width = i32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
                    let weight = i32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
                    let italic = raw[20] != 0;
                    let end = raw[28..60].iter().position(|b| *b == 0).unwrap_or(32);
                    let face = String::from_utf8_lossy(&raw[28..28 + end]).into_owned();
                    (height, width, weight, italic, raw[23], face)
                } else {
                    let face_pointer = frame.arguments[13];
                    let face = if face_pointer != 0 {
                        read_guest_ascii(io, face_pointer)?
                    } else {
                        String::new()
                    };
                    (
                        frame.arguments[0] as i32,
                        frame.arguments[1] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5] != 0,
                        frame.arguments[8] as u8,
                        face,
                    )
                };
                if height == 0 {
                    height = 16;
                }
                if weight == 0 {
                    weight = 400;
                }
                let original=(height,width);
                let font_scale=retail_text_effective_scale(io,frame,is_indirect,crt.retail_ui_scale);
                let font_scale=retail_explicit_text_wrap_scale(io,crt,frame,is_indirect,font_scale,original);
                (height,width)=retail_text_font_dimensions(frame.return_address,is_indirect,font_scale,height,width);
                if (original!=(height,width) || font_scale!=crt.retail_ui_scale) && gdi_font_trace() {
                    eprintln!("UI_FONT_SCALE caller={:#x} scale={} original={original:?} effective=({height},{width})",frame.return_address,font_scale);
                }
                let handle = gdi_next_handle(crt);
                if gdi_font_trace() {
                    eprintln!("HUD_FONT_CREATE caller={:#x} font={handle:#x} face={face:?} height={height} width={width} weight={weight} italic={italic} charset={charset}",frame.return_address);
                }
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Font(GdiFont {
                        height,
                        width,
                        weight,
                        italic,
                        charset,
                        facename: face,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::GdiGetObject | InternalProvider::GdiGetObjectA => {
                let object = frame.arguments[0];
                let size = frame.arguments[1] as usize;
                let buffer = frame.arguments[2];
                if object == 0 || buffer == 0 || size == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                match crt.gdi_objects.get(&object).cloned() {
                    Some(GdiObject::Bitmap(bitmap)) => {
                        let mut raw = vec![0u8; 24];
                        raw[4..8].copy_from_slice(&bitmap.width.to_le_bytes());
                        raw[8..12].copy_from_slice(&bitmap.height.to_le_bytes());
                        raw[12..16].copy_from_slice(&(bitmap.width * 4).to_le_bytes());
                        raw[16..18].copy_from_slice(&1u16.to_le_bytes());
                        raw[18..20].copy_from_slice(&(bitmap.bpp as u16).to_le_bytes());
                        raw[20..24].copy_from_slice(&bitmap.pixels.to_le_bytes());
                        let count = size.min(24);
                        io.write_bytes(buffer, &raw[..count])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(count as u32))
                    }
                    Some(GdiObject::Font(font)) => {
                        let mut raw = vec![0u8; 60];
                        raw[0..4].copy_from_slice(&font.height.to_le_bytes());
                        raw[4..8].copy_from_slice(&font.width.to_le_bytes());
                        raw[16..20].copy_from_slice(&font.weight.to_le_bytes());
                        raw[20] = u8::from(font.italic);
                        raw[23] = font.charset;
                        let bytes = font.facename.as_bytes();
                        let count = bytes.len().min(31);
                        raw[28..28 + count].copy_from_slice(&bytes[..count]);
                        let count = size.min(60);
                        io.write_bytes(buffer, &raw[..count])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(count as u32))
                    }
                    _ => {
                        io.write_bytes(buffer, &vec![0u8; size.min(64)])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(size.min(64) as u32))
                    }
                }
            }
            InternalProvider::GdiSelectObjectSemantic => {
                let hdc = frame.arguments[0];
                let object = frame.arguments[1];
                let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0));
                };
                let mut updated = dc;
                let old = match crt.gdi_objects.get(&object) {
                    Some(GdiObject::Bitmap(_)) => {
                        let previous = updated.bitmap;
                        updated.bitmap = object;
                        previous
                    }
                    Some(GdiObject::Font(_)) => {
                        let previous = updated.font;
                        updated.font = object;
                        if gdi_font_trace() {
                            eprintln!("HUD_FONT_SELECT caller={:#x} hdc={hdc:#x} font={object:#x}",frame.return_address);
                        }
                        previous
                    }
                    Some(GdiObject::Brush(_)) => {
                        crt.gdi_dc_brushes.insert(hdc, object).unwrap_or(0)
                    }
                    Some(GdiObject::Other) => 0,
                    _ => return Ok(ProviderReturn::U32(0)),
                };
                crt.gdi_objects.insert(hdc, GdiObject::Dc(updated));
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::GdiGetDeviceCaps => {
                let hdc = frame.arguments[0];
                if !matches!(crt.gdi_objects.get(&hdc), Some(GdiObject::Dc(_))) {
                    return Ok(ProviderReturn::U32(0));
                }
                let index = frame.arguments[1];
                let value = match index {
                    8 | 10 => 1024, // HORZRES/VERTRES
                    12 => 32,       // BITSPIXEL
                    14 => 1,        // PLANES
                    30 => 256,      // PALETTESIZE
                    38 => 0,        // RASTERCAPS
                    88 | 90 => 96,  // LOGPIXELSX/Y
                    _ => 0,
                };
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::GdiGetSystemPaletteEntries => {
                let entries = frame.arguments[2] as usize;
                let pointer = frame.arguments[3];
                let count = entries.min(256);
                if pointer != 0 {
                    io.write_bytes(pointer, &vec![0u8; count * 4])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(count as u32))
            }
            InternalProvider::GdiBitBlt | InternalProvider::GdiStretchBlt => {
                let is_stretch = registration.implementation == InternalProvider::GdiStretchBlt;
                let rop = if is_stretch {
                    frame.arguments[10]
                } else {
                    frame.arguments[8]
                };
                if rop & 0x00ff_ffff != 0x00cc_0020 {
                    return Err(DispatchError::GuestIo(format!(
                        "unimplemented GDI blit rop {rop:#010x}"
                    )));
                }
                if is_stretch {
                    gdi_blit(
                        io,
                        crt,
                        frame.arguments[0],
                        frame.arguments[1] as i32,
                        frame.arguments[2] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5],
                        frame.arguments[6] as i32,
                        frame.arguments[7] as i32,
                        frame.arguments[8] as i32,
                        frame.arguments[9] as i32,
                    )?;
                } else {
                    gdi_blit(
                        io,
                        crt,
                        frame.arguments[0],
                        frame.arguments[1] as i32,
                        frame.arguments[2] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                        frame.arguments[5],
                        frame.arguments[6] as i32,
                        frame.arguments[7] as i32,
                        frame.arguments[3] as i32,
                        frame.arguments[4] as i32,
                    )?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::GdiSetTextColor => {
                let hdc = frame.arguments[0];
                let color = frame.arguments[1];
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0xffff_ffff));
                };
                let previous = dc.text_color;
                dc.text_color = color;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::GdiSetBkColor => {
                let hdc = frame.arguments[0];
                let color = frame.arguments[1];
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0xffff_ffff));
                };
                let previous = dc.bk_color;
                dc.bk_color = color;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::GdiSetBkMode => {
                let hdc = frame.arguments[0];
                let mode = frame.arguments[1] as i32;
                let Some(GdiObject::Dc(mut dc)) = crt.gdi_objects.get(&hdc).cloned() else {
                    return Ok(ProviderReturn::U32(0));
                };
                let previous = dc.bk_mode;
                dc.bk_mode = mode;
                crt.gdi_objects.insert(hdc, GdiObject::Dc(dc));
                Ok(ProviderReturn::U32(previous as u32))
            }
            InternalProvider::GdiGetTextMetricsA => {
                let hdc = frame.arguments[0];
                let pointer = frame.arguments[1];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(raw) = gdi_text_metrics(crt, hdc) else {
                    return Ok(ProviderReturn::U32(0));
                };
                io.write_bytes(pointer, &raw)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::GdiGetTextExtentPoint32A => {
                let hdc = frame.arguments[0];
                let text = frame.arguments[1];
                let count = frame.arguments[2] as i32;
                let size_pointer = frame.arguments[3];
                if size_pointer == 0
                    || count < 0
                    || (count > 0 && text == 0)
                    || !matches!(crt.gdi_objects.get(&hdc), Some(GdiObject::Dc(_)))
                {
                    return Ok(ProviderReturn::U32(0));
                }
                size_pointer.checked_add(8).ok_or_else(|| {
                    DispatchError::GuestIo("GetTextExtentPoint32A SIZE address overflow".into())
                })?;
                let raw = io
                    .read_bytes(text, count as usize)
                    .map_err(DispatchError::GuestIo)?;
                let (mut height, nominal_width) = gdi_font_metrics(crt, hdc);
                let total_width = if let Some(f) = gdi_system_font(crt, hdc) {
                    height = f.metrics.height;
                    f.measure(&raw)
                } else { gdi_measure_text(&raw, nominal_width) };
                io.write_u32(size_pointer, total_width as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(size_pointer + 4, height as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserDrawTextA => {
                let hdc = frame.arguments[0];
                let text = frame.arguments[1];
                let count = frame.arguments[2] as i32;
                let rect_pointer = frame.arguments[3];
                let flags = frame.arguments[4];
                if rect_pointer == 0 || text == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                if count > 1024 * 1024 || count < -1 { return Ok(ProviderReturn::U32(0)); }
                let raw = if count < 0 {
                    let mut bytes = Vec::new();
                    let mut cursor = text;
                    loop {
                        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                        if byte == 0 {
                            break;
                        }
                        bytes.push(byte);
                        cursor = cursor.checked_add(1).ok_or_else(|| {
                            DispatchError::GuestIo("DrawTextA string address overflow".into())
                        })?;
                        if bytes.len() > 1024 * 1024 {
                            return Err(DispatchError::GuestIo(
                                "DrawTextA string exceeds 1 MiB".into(),
                            ));
                        }
                    }
                    bytes
                } else {
                    io.read_bytes(text, count as usize)
                        .map_err(DispatchError::GuestIo)?
                };
                let bounds = ddraw_rect_bounds(io, rect_pointer)?.ok_or_else(|| {
                    DispatchError::GuestIo("DrawTextA received a null RECT".into())
                })?;
                if std::env::var_os("RECOIL_HUD_TRACE").is_some() {
                    let dc = crt.gdi_objects.get(&hdc);
                    eprintln!("HUD_DRAWTEXT return={:#x} hdc={hdc:#x} bytes={} flags={flags:#x} bounds={bounds:?} dc={dc:?}", frame.return_address, raw.len());
                }
                let trace = hud_draw_trace(frame.return_address, flags, &raw);
                if trace {
                    eprintln!("HUD_ANSI caller={:#x} ptr={text:#x} hdc={hdc:#x} count={count} bytes={} flags={flags:#x} rect={bounds:?} text=\"{}\"",frame.return_address,raw.len(),hud_ansi_preview(&raw));
                }
                let height = gdi_draw_text(io, crt, hdc, &raw, bounds, rect_pointer, flags)?;
                if trace {
                    eprintln!("HUD_LAYOUT caller={:#x} ptr={text:#x} height={height} rect_after={:?}",frame.return_address,ddraw_rect_bounds(io,rect_pointer).ok().flatten());
                }
                Ok(ProviderReturn::U32(height))
            }
            InternalProvider::UserGetClassInfoA => {
                let instance = frame.arguments[0];
                let selector = frame.arguments[1];
                let out = frame.arguments[2];
                if selector == 0 || out == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let requested = if selector > 0xffff { Some(read_guest_ascii(io, selector)?) } else { None };
                let Some(class) = crt.window_classes.iter().find_map(|(name, class)| {
                    let matches = requested.as_ref().map_or(class.atom == selector, |value| name.eq_ignore_ascii_case(value));
                    (matches && (instance == class.instance || (instance == 0 && class.style & 0x4000 != 0))).then_some(class)
                }) else {
                    crt.last_error = 1411;
                    return Ok(ProviderReturn::U32(0));
                };
                let is_ex = identity.symbol == ImportSymbol::Name("GetClassInfoExA".into());
                let mut words = vec![class.style, class.wnd_proc, 0, 0, class.instance, class.icon, class.cursor, class.background, 0, selector];
                if is_ex {
                    words.insert(0, 48);
                    words.push(class.icon);
                }
                let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
                io.write_bytes(out, &bytes).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            },
            InternalProvider::UserRegisterClassA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let is_ex = identity.symbol == ImportSymbol::Name("RegisterClassExA".into());
                let base = if is_ex { 4 } else { 0 };
                let style = io_u32(io, pointer.checked_add(base).unwrap())?;
                let wnd_proc = io_u32(io, pointer.checked_add(base + 4).unwrap())?;
                let instance = io_u32(io, pointer.checked_add(base + 16).unwrap())?;
                let icon = io_u32(io, pointer.checked_add(base + 20).unwrap())?;
                let cursor = io_u32(io, pointer.checked_add(base + 24).unwrap())?;
                let background = io_u32(io, pointer.checked_add(base + 28).unwrap())?;
                let name_pointer = io_u32(io, pointer.checked_add(base + 36).unwrap())?;
                if name_pointer == 0 || wnd_proc == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                eprintln!("REGCLASS name={name:?} wndproc={wnd_proc:#x} style={style:#x} bg={background:#x}");
                let atom = if let Some(existing) = crt.window_classes.get(&name) {
                    existing.atom
                } else {
                    let atom = crt.next_class_atom;
                    crt.next_class_atom += 1;
                    crt.window_classes.insert(
                        name,
                        WindowClass {
                            atom,
                            wnd_proc,
                            instance,
                            cursor,
                            icon,
                            background,
                            style,
                        },
                    );
                    atom
                };
                Ok(ProviderReturn::U32(atom))
            }
            InternalProvider::UserUnregisterClassA => {
                let class_pointer = frame.arguments[0];
                let instance = frame.arguments[1];
                if class_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let class_name = if class_pointer <= 0xffff {
                    crt.window_classes.iter().find_map(|(name, class)| {
                        (class.atom == class_pointer && class.instance == instance)
                            .then(|| name.clone())
                    })
                } else {
                    let requested = read_guest_ascii(io, class_pointer)?;
                    crt.window_classes
                        .keys()
                        .find(|name| name.eq_ignore_ascii_case(&requested))
                        .cloned()
                };
                let Some(class_name) = class_name else {
                    return Ok(ProviderReturn::U32(0));
                };
                let Some(class) = crt.window_classes.get(&class_name) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if class.instance != instance
                    || crt
                        .window_class
                        .values()
                        .any(|active| active.eq_ignore_ascii_case(&class_name))
                {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_classes.remove(&class_name);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelLoadLibraryA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let raw = read_guest_ascii(io, pointer)?;
                let basename = raw.rsplit(['/', '\\']).next().unwrap_or(&raw);
                let mut candidates = vec![basename.to_owned()];
                if !basename.contains('.') {
                    candidates.push(format!("{basename}.dll"));
                }
                let mut result = candidates
                    .iter()
                    .find_map(|candidate| crt.modules.get(candidate).copied())
                    .unwrap_or(0);
                if result == 0 {
                    if basename == "ddraw.dll" {
                        result = 0x7300_0000;
                        crt.modules.insert(basename.to_owned(), result);
                    } else if basename == "dinput.dll" {
                        result = 0x7300_1000;
                        crt.modules.insert(basename.to_owned(), result);
                    }
                }
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSetRectEmpty => {
                let rect = frame.arguments[0];
                io.write_bytes(rect, &[0u8; 16])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetRect => {
                let rect = frame.arguments[0];
                let mut bytes = Vec::with_capacity(16);
                for value in &frame.arguments[1..5] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(rect, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserCopyRect => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let rect = io.read_bytes(source, 16).map_err(DispatchError::GuestIo)?;
                io.write_bytes(destination, &rect)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserOffsetRect => {
                let rect = frame.arguments[0];
                let dx = frame.arguments[1] as i32;
                let dy = frame.arguments[2] as i32;
                let mut values = [
                    io_u32(io, rect)? as i32,
                    io_u32(io, rect.checked_add(4).unwrap())? as i32,
                    io_u32(io, rect.checked_add(8).unwrap())? as i32,
                    io_u32(io, rect.checked_add(12).unwrap())? as i32,
                ];
                values[0] = values[0].wrapping_add(dx);
                values[2] = values[2].wrapping_add(dx);
                values[1] = values[1].wrapping_add(dy);
                values[3] = values[3].wrapping_add(dy);
                for (index, value) in values.iter().enumerate() {
                    io.write_bytes(
                        rect.checked_add(index as u32 * 4).unwrap(),
                        &value.to_le_bytes(),
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserInflateRect => {
                let rect = frame.arguments[0];
                let dx = frame.arguments[1] as i32;
                let dy = frame.arguments[2] as i32;
                let mut values = [
                    io_u32(io, rect)? as i32,
                    io_u32(io, rect.checked_add(4).unwrap())? as i32,
                    io_u32(io, rect.checked_add(8).unwrap())? as i32,
                    io_u32(io, rect.checked_add(12).unwrap())? as i32,
                ];
                values[0] = values[0].wrapping_sub(dx);
                values[2] = values[2].wrapping_add(dx);
                values[1] = values[1].wrapping_sub(dy);
                values[3] = values[3].wrapping_add(dy);
                for (index, value) in values.iter().enumerate() {
                    io.write_bytes(
                        rect.checked_add(index as u32 * 4).unwrap(),
                        &value.to_le_bytes(),
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserEqualRect => {
                let left = io
                    .read_bytes(frame.arguments[0], 16)
                    .map_err(DispatchError::GuestIo)?;
                let right = io
                    .read_bytes(frame.arguments[1], 16)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(u32::from(left == right)))
            }
            InternalProvider::KernelGetTempPathA => {
                let buffer_size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let path = b"C:\\Temp\\";
                if buffer != 0 && buffer_size > path.len() {
                    io.write_bytes(buffer, path)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_bytes(buffer.checked_add(path.len() as u32).unwrap(), &[0])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(path.len() as u32))
            }
            InternalProvider::CrtFreopen => {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                let stream = frame.arguments[2];
                if stream == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                if filename == 0 {
                    crt.file_handles.remove(&stream);
                    return Ok(ProviderReturn::U32(0));
                }
                let guest_path = read_guest_string_raw(io, filename)?;
                let mode_text = if mode == 0 {
                    "<null>".to_owned()
                } else {
                    read_guest_string_raw(io, mode)?
                };
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "CRT_FREOPEN path={guest_path:?} mode={mode_text:?} resolved={}",
                                file.path.display()
                            );
                        }
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!("CRT_FREOPEN_MISSING path={guest_path:?} mode={mode_text:?}");
                        }
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }
            InternalProvider::CrtFopen => {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                let guest_path = read_guest_string_raw(io, filename)?;
                let mode_text = if mode == 0 {
                    "<null>".to_owned()
                } else {
                    read_guest_string_raw(io, mode)?
                };
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "CRT_FOPEN path={guest_path:?} mode={mode_text:?} resolved={}",
                                file.path.display()
                            );
                        }
                        let stream = io.allocate(0x40).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(stream, &[0u8; 0x40])
                            .map_err(DispatchError::GuestIo)?;
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => {
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!("CRT_FOPEN_MISSING path={guest_path:?} mode={mode_text:?}");
                        }
                        Ok(ProviderReturn::U32(0))
                    }
                }
            }
            InternalProvider::CrtFclose => {
                let stream = frame.arguments[0];
                match crt.file_handles.remove(&stream) {
                    Some(mut file) => {
                        let _ = file.file.flush();
                        Ok(ProviderReturn::U32(0))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::CrtFwrite => {
                let pointer = frame.arguments[0];
                let item_size = frame.arguments[1] as usize;
                let count = frame.arguments[2] as usize;
                let stream = frame.arguments[3];
                let total = item_size
                    .checked_mul(count)
                    .ok_or_else(|| DispatchError::GuestIo("fwrite size overflow".into()))?;
                let bytes = io
                    .read_bytes(pointer, total)
                    .map_err(DispatchError::GuestIo)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        if let Err(error) = handle.file.write_all(&bytes) {
                            handle.error = true;
                            return Err(DispatchError::GuestIo(format!("fwrite failed: {error}")));
                        }
                        Ok(ProviderReturn::U32(count as u32))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(0))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::CrtFread => {
                let pointer = frame.arguments[0];
                let item_size = frame.arguments[1] as usize;
                let count = frame.arguments[2] as usize;
                let stream = frame.arguments[3];
                let total = item_size
                    .checked_mul(count)
                    .ok_or_else(|| DispatchError::GuestIo("fread size overflow".into()))?;
                let mut buffer = vec![0u8; total];
                let read = match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.readable => match handle.file.read(&mut buffer) {
                        Ok(read) => read,
                        Err(error) => {
                            handle.error = true;
                            return Err(DispatchError::GuestIo(format!("fread failed: {error}")));
                        }
                    },
                    Some(handle) => {
                        handle.error = true;
                        0
                    }
                    None => 0,
                };
                if read == 0 {
                    if let Some(handle) = crt.file_handles.get_mut(&stream) {
                        handle.eof = true;
                    }
                }
                io.write_bytes(pointer, &buffer[..read])
                    .map_err(DispatchError::GuestIo)?;
                let items = if item_size == 0 { 0 } else { read / item_size };
                Ok(ProviderReturn::U32(items as u32))
            }
            InternalProvider::CrtFgets => {
                let buffer = frame.arguments[0];
                let count = frame.arguments[1] as usize;
                let stream = frame.arguments[2];
                if count == 0 || buffer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let mut output = Vec::new();
                let mut hit_eof = false;
                if let Some(handle) = crt.file_handles.get_mut(&stream) {
                    if !handle.readable {
                        handle.error = true;
                        return Ok(ProviderReturn::U32(0));
                    }
                    while output.len() + 1 < count {
                        let mut byte = [0u8; 1];
                        match handle.file.read(&mut byte) {
                            Ok(0) => {
                                hit_eof = true;
                                handle.eof = true;
                                break;
                            }
                            Ok(_) => {
                                output.push(byte[0]);
                                if byte[0] == b'\n' {
                                    break;
                                }
                            }
                            Err(error) => {
                                handle.error = true;
                                return Err(DispatchError::GuestIo(format!(
                                    "fgets failed: {error}"
                                )));
                            }
                        }
                    }
                } else {
                    return Ok(ProviderReturn::U32(0));
                }
                if output.is_empty() && hit_eof {
                    return Ok(ProviderReturn::U32(0));
                }
                output.push(0);
                io.write_bytes(buffer, &output)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(buffer))
            }
            InternalProvider::CrtFputs => {
                let string_pointer = frame.arguments[0];
                let stream = frame.arguments[1];
                let text = read_guest_string_raw(io, string_pointer)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        handle.file.write_all(text.as_bytes()).map_err(|error| {
                            handle.error = true;
                            DispatchError::GuestIo(format!("fputs failed: {error}"))
                        })?;
                        Ok(ProviderReturn::U32(0))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::CrtFflush => {
                let stream = frame.arguments[0];
                if stream == 0 {
                    for handle in crt.file_handles.values_mut() {
                        let _ = handle.file.flush();
                    }
                } else if let Some(handle) = crt.file_handles.get_mut(&stream) {
                    let _ = handle.file.flush();
                }
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::CrtFprintf => {
                let stream = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let format = trace_guest_format(io, frame, registration.implementation, stream, format_pointer, frame.argument_base, 2)?;
                match crt.file_handles.get_mut(&stream) {
                    Some(handle) if handle.writable => {
                        handle.file.write_all(format.as_bytes()).map_err(|error| {
                            handle.error = true;
                            DispatchError::GuestIo(format!("fprintf failed: {error}"))
                        })?;
                        Ok(ProviderReturn::U32(format.len() as u32))
                    }
                    Some(handle) => {
                        handle.error = true;
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::CrtPrintf => {
                let format_pointer = frame.arguments[0];
                let format = trace_guest_format(io, frame, registration.implementation, 0, format_pointer, frame.argument_base, 1)?;
                print!("{format}");
                let _ = std::io::stdout().flush();
                Ok(ProviderReturn::U32(format.len() as u32))
            }
            InternalProvider::DdrawEnumerateA => {
                let callback = frame.arguments[0];
                let context = frame.arguments[1];
                if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                    eprintln!(
                        "DDRAW_ENUMERATE callback={callback:#010x} context={context:#010x} description=Primary Display Driver name=display"
                    );
                }
                if callback == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let description = b"Primary Display Driver\0";
                let name = b"display\0";
                let description_pointer = io
                    .allocate(description.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(description_pointer, description)
                    .map_err(DispatchError::GuestIo)?;
                let name_pointer = io
                    .allocate(name.len() as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(name_pointer, name)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: callback,
                        arguments: vec![0, description_pointer, name_pointer, context],
                    }],
                    final_eax: Some(0),
                })
            }
            InternalProvider::CrtStrncpy => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                if count > 16 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("strncpy length too large".into()));
                }
                let mut saw_nul = false;
                for index in 0..count {
                    let byte = if saw_nul {
                        0
                    } else {
                        let value = io
                            .read_bytes(
                                source.checked_add(index as u32).ok_or_else(|| {
                                    DispatchError::GuestIo("strncpy source overflow".into())
                                })?,
                                1,
                            )
                            .map_err(DispatchError::GuestIo)?[0];
                        if value == 0 {
                            saw_nul = true;
                        }
                        value
                    };
                    io.write_bytes(
                        destination.checked_add(index as u32).ok_or_else(|| {
                            DispatchError::GuestIo("strncpy destination overflow".into())
                        })?,
                        &[byte],
                    )
                    .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtStrncat => {
                let destination = frame.arguments[0];
                let source = frame.arguments[1];
                let max_append = frame.arguments[2] as usize;
                let mut cursor = destination;
                while io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0] != 0 {
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                }
                let mut source_cursor = source;
                let mut appended = 0usize;
                while appended < max_append {
                    let byte = io
                        .read_bytes(source_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    io.write_bytes(cursor, &[byte])
                        .map_err(DispatchError::GuestIo)?;
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                    source_cursor = source_cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncat overflow".into()))?;
                    appended += 1;
                }
                io.write_bytes(cursor, &[0])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(destination))
            }
            InternalProvider::CrtStrnicmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let mut remaining = frame.arguments[2] as usize;
                let mut result = 0i32;
                while remaining > 0 {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_strnicmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_strnicmp overflow".into()))?;
                    remaining -= 1;
                }
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::DdrawCreate => {
                let object_out = frame.arguments[1];
                if object_out == 0 {
                    return Ok(ProviderReturn::U32(0x8007_0057));
                }
                let vtable = io
                    .allocate((DDRAW_METHOD_COUNT * 4) as u32)
                    .map_err(DispatchError::GuestIo)?;
                for index in 0..DDRAW_METHOD_COUNT {
                    let entry = vtable
                        .checked_add(index as u32 * 4)
                        .ok_or_else(|| DispatchError::GuestIo("vtable overflow".into()))?;
                    io.write_provider_pointer(entry, ddraw_method_provider_address(index))
                        .map_err(DispatchError::GuestIo)?;
                }
                let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(object, &[0u8; 8])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(object, vtable)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(object.checked_add(4).unwrap(), 1)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(object_out, object)
                    .map_err(DispatchError::GuestIo)?;
                if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                    eprintln!("DDRAW_CREATE object={object:#010x} vtable={vtable:#010x}");
                }
                Ok(ProviderReturn::U32(0))
            }
            #[cfg(feature = "d3d2-prototype")]
            InternalProvider::D3d2Method => {
                let mut adapter = crt.d3d2.take().ok_or_else(|| DispatchError::GuestIo("D3D2 adapter not initialized".into()))?;
                let decoded = adapter.decode_provider(iat_value);
                let verbose = std::env::var_os("RECOIL_DDRAW_TRACE").is_some();
                if verbose {
                    eprintln!("D3D2_ENTER address={iat_value:#010x} method={decoded:?} args={:?}", frame.arguments);
                }
                let enumeration = match decoded {
                    Some((crate::d3d2::ObjectKind::Direct3D, 3, _)) => Some(false),
                    Some((crate::d3d2::ObjectKind::Device, 9, _)) => Some(true),
                    _ => None,
                };
                if let Some(texture) = enumeration {
                    let valid = adapter.resolve(frame.arguments[0], if texture { crate::d3d2::ObjectKind::Device } else { crate::d3d2::ObjectKind::Direct3D });
                    crt.d3d2 = Some(adapter);
                    valid.map_err(DispatchError::GuestIo)?;
                    let callback = frame.arguments[1];
                    let context = frame.arguments[2];
                    if callback == 0 { return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)); }
                    let mut publish = |bytes: &[u8]| -> Result<u32, DispatchError> {
                        let ptr = io.allocate(bytes.len() as u32).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(ptr, bytes).map_err(DispatchError::GuestIo)?;
                        Ok(ptr)
                    };
                    let arguments = if texture {
                        // DDSURFACEDESC (108 bytes), DDPF_RGB, RGB565.
                        let mut desc = vec![0u8;108];
                        for (offset,value) in [(0,108u32),(4,0x1000),(72,32),(76,0x40),(84,16),(88,0xf800),(92,0x07e0),(96,0x001f)] {
                            desc[offset..offset+4].copy_from_slice(&value.to_le_bytes());
                        }
                        vec![publish(&desc)?,context]
                    } else {
                        let hardware = crate::d3d2::PrototypeCapabilities::conservative().encode_device_desc(252).map_err(DispatchError::GuestIo)?;
                        let mut software = vec![0u8;252];
                        software[..4].copy_from_slice(&252u32.to_le_bytes());
                        vec![publish(&crate::d3d2::IID_HAL_DEVICE)?,publish(b"Recoil prototype HAL\0")?,publish(b"Recoil D3D2\0")?,publish(&hardware)?,publish(&software)?,context]
                    };
                    return Ok(ProviderReturn::GuestCallSequence { calls: vec![GuestCall { target: callback, arguments }], final_eax: Some(0) });
                }
                let result = adapter.invoke_live(io, crt, iat_value, &frame.arguments);
                if verbose || result.is_err() {
                    eprintln!("D3D2_RESULT method={decoded:?} result={result:?}");
                }
                crt.d3d2 = Some(adapter);
                result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo)
            }
            InternalProvider::DdrawMethod(index) => {
                if std::env::var_os("RECOIL_DDRAW_METHOD_TRACE").is_some() {
                    let name = DDRAW_METHOD_NAMES
                        .get(index as usize)
                        .copied()
                        .unwrap_or("<invalid>");
                    eprintln!(
                        "DDRAW_METHOD_ENTER index={index} name={name} args={:?}",
                        frame.arguments
                    );
                }
                match index {
                    0 => {
                        let this = frame.arguments[0];
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_QUERY_INTERFACE this={this:#010x} iid={riid:02x?} output={output:#010x}"
                            );
                        }
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_ddraw1: [u8; 16] = [
                            0x80, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        let iid_ddraw2: [u8; 16] = [
                            0xe0, 0xf3, 0xa6, 0xb3, 0x43, 0x2b, 0xcf, 0x11, 0xa2, 0xde, 0x00, 0xaa,
                            0x00, 0xb9, 0x33, 0x56,
                        ];
                        #[cfg(feature = "d3d2-prototype")]
                        if cfg!(feature = "d3d2-gpu-test") && std::env::var_os("RECOIL_D3D2").is_some()
                            && riid.as_slice() == crate::d3d2::IID_D3D2.as_slice() {
                            let owner = crt.ddraw.views.get(&this).copied().unwrap_or(this);
                            let mut adapter = match crt.d3d2.take() {
                                Some(adapter) => adapter,
                                None => crate::d3d2::GuestAdapter::new(D3D2_PROVIDER_BASES).map_err(DispatchError::GuestIo)?,
                            };
                            let result = adapter.root_view(io, owner, output);
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!("D3D2_QUERY_INTERFACE owner={owner:#010x} output={output:#010x} result={result:?}");
                            }
                            crt.d3d2 = Some(adapter);
                            return result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo);
                        }
                        if riid.as_slice() == iid_ddraw2.as_slice() {
                            let existing = crt
                                .ddraw
                                .views
                                .iter()
                                .find(|(_, base)| **base == this)
                                .map(|(view, _)| *view);
                            let view = if let Some(view) = existing {
                                let count =
                                    io.read_u32(view + 4).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view + 4, count.saturating_add(1))
                                    .map_err(DispatchError::GuestIo)?;
                                view
                            } else {
                                let entries: Vec<u32> = (0..DDRAW_METHOD_COUNT)
                                    .map(ddraw2_method_provider_address)
                                    .collect();
                                let vtable = ddraw_create_vtable(io, &entries)?;
                                let view = io.allocate(8).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view, vtable).map_err(DispatchError::GuestIo)?;
                                io.write_u32(view + 4, 1).map_err(DispatchError::GuestIo)?;
                                let base_count =
                                    io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                                io.write_u32(this + 4, base_count.saturating_add(1))
                                    .map_err(DispatchError::GuestIo)?;
                                crt.ddraw.views.insert(view, this);
                                view
                            };
                            io.write_u32(output, view).map_err(DispatchError::GuestIo)?;
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=IDirectDraw2 view={view:#010x} result=DD_OK"
                                );
                            }
                            Ok(ProviderReturn::U32(DD_OK))
                        } else if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_ddraw1.as_slice()
                        {
                            let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(this + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                            io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=IUnknown-or-IDirectDraw view={this:#010x} result=DD_OK"
                                );
                            }
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                                eprintln!(
                                    "DDRAW_QUERY_INTERFACE_RESULT iid={riid:02x?} supported=false result=E_NOINTERFACE"
                                );
                            }
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let this = frame.arguments[0];
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_add(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(next))
                    }
                    2 => {
                        let this = frame.arguments[0];
                        let base = crt.ddraw.views.get(&this).copied();
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_sub(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        if next == 0 {
                            if let Some(base) = base {
                                crt.ddraw.views.remove(&this);
                                let _ = io.free(this);
                                let base_count =
                                    io.read_u32(base + 4).map_err(DispatchError::GuestIo)?;
                                let base_next = base_count.saturating_sub(1);
                                io.write_u32(base + 4, base_next)
                                    .map_err(DispatchError::GuestIo)?;
                                if base_next == 0 {
                                    let _ = io.free(base);
                                    ddraw_release_owned_surfaces(crt, io, base)?;
                                }
                            } else {
                                let _ = io.free(this);
                                ddraw_release_owned_surfaces(crt, io, this)?;
                            }
                        }
                        Ok(ProviderReturn::U32(next))
                    }
                    3 => Ok(ProviderReturn::U32(DD_OK)),
                    4 => {
                        let flags = frame.arguments[1];
                        let clipper_out = frame.arguments[2];
                        let outer = frame.arguments[3];
                        if outer != 0 {
                            return Ok(ProviderReturn::U32(CLASS_E_NOAGGREGATION));
                        }
                        if clipper_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let entries: Vec<u32> = (0..DDRAW_CLIPPER_METHOD_COUNT)
                            .map(ddraw_clipper_method_provider_address)
                            .collect();
                        let vtable = ddraw_create_vtable(io, &entries)?;
                        let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                        io.write_u32(object, vtable)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(object + 4, 1)
                            .map_err(DispatchError::GuestIo)?;
                        crt.ddraw.clippers.insert(
                            object,
                            DdrawClipper {
                                flags,
                                window: 0,
                                initialized: false,
                                clip_rect: None,
                            },
                        );
                        io.write_u32(clipper_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let flags = frame.arguments[1];
                        let entries_pointer = frame.arguments[2];
                        let palette_out = frame.arguments[3];
                        if entries_pointer == 0 || palette_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw = io
                            .read_bytes(entries_pointer, 256 * 4)
                            .map_err(DispatchError::GuestIo)?;
                        let entries: Vec<u32> = raw
                            .chunks_exact(4)
                            .map(|chunk| {
                                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                            })
                            .collect();
                        let addresses: Vec<u32> = (0..DDRAW_PALETTE_METHOD_COUNT)
                            .map(ddraw_palette_method_provider_address)
                            .collect();
                        let vtable = ddraw_create_vtable(io, &addresses)?;
                        let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                        io.write_u32(object, vtable)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(object + 4, 1)
                            .map_err(DispatchError::GuestIo)?;
                        crt.ddraw
                            .palettes
                            .insert(object, DdrawPalette { entries, flags });
                        crt.ddraw.palette_allocations.insert(object, vtable);
                        io.write_u32(palette_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    6 => {
                        let description = frame.arguments[1];
                        let surface_out = frame.arguments[2];
                        if description == 0 || surface_out == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let (width, height, pixel_format, caps, caps2, back_buffer_count) =
                            ddraw_surface_descriptor(
                                io,
                                description,
                                crt.ddraw.display_width,
                                crt.ddraw.display_height,
                                crt.ddraw.display_bpp,
                            )?;
                        let owner = crt
                            .ddraw
                            .views
                            .get(&frame.arguments[0])
                            .copied()
                            .unwrap_or(frame.arguments[0]);
                        let flags = io
                            .read_u32(description + 4)
                            .map_err(DispatchError::GuestIo)?;
                        let source_key = if flags & DDSD_CKSRCBLT != 0 {
                            Some(ddraw_read_single_color_key(io, description + 64)?)
                        } else {
                            None
                        };
                        let dest_key=if flags&DDSD_CKDESTBLT!=0 {
                            Some(ddraw_read_single_color_key(io,description+48)?)
                        } else {None};
                        let is_primary = caps & DDSCAPS_PRIMARYSURFACE != 0;
                        if is_primary && crt.ddraw.primary != 0 {
                            return Ok(ProviderReturn::U32(DDERR_PRIMARYSURFACEALREADYEXISTS));
                        }
                        let mut surface_caps = caps;
                        if is_primary && back_buffer_count > 0 {
                            surface_caps |= DDSCAPS_COMPLEX | DDSCAPS_FLIP;
                        }
                        let (object, mut surface) = ddraw_create_surface_object(
                            io,
                            width,
                            height,
                            pixel_format,
                            surface_caps,
                            caps2,
                            is_primary,
                        )?;
                        surface.src_color_key = source_key;
                        surface.dest_color_key = dest_key;
                        if is_primary && back_buffer_count > 0 {
                            let back_caps = DDSCAPS_BACKBUFFER | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
                            for _ in 0..back_buffer_count {
                                let (back_object, back_surface) = ddraw_create_surface_object(
                                    io,
                                    width,
                                    height,
                                    pixel_format,
                                    back_caps,
                                    caps2,
                                    false,
                                )?;
                                crt.ddraw.surface_allocations.insert(back_object,(back_surface.pixels,io.read_u32(back_object).map_err(DispatchError::GuestIo)?));
                                ddraw_register_surface_interface(crt, back_object);
                                crt.ddraw.surfaces.insert(back_object, back_surface);
                                crt.ddraw.surface_owners.insert(back_object, owner);
                                surface.attached.push(back_object);
                            }
                        }
                        crt.ddraw.surface_allocations.insert(object,(surface.pixels,io.read_u32(object).map_err(DispatchError::GuestIo)?));
                        ddraw_register_surface_interface(crt, object);
                        crt.ddraw.surfaces.insert(object, surface);
                        crt.ddraw.surface_owners.insert(object, owner);
                        if is_primary {
                            crt.ddraw.primary = object;
                            // A frame may have attached its menu before DirectDraw
                            // created the primary surface. Redraw those menus now
                            // that their framebuffer target exists.
                            let menu_windows = crt.window_menu.keys().copied().collect::<Vec<_>>();
                            for hwnd in menu_windows {
                                let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                            }
                        }
                        io.write_u32(surface_out, object)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    10 => Ok(ProviderReturn::U32(DD_OK)),
                    11 => {
                        let driver_caps = frame.arguments[1];
                        let hel_caps = frame.arguments[2];
                        if driver_caps == 0 && hel_caps == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let mut outputs = [(driver_caps, 0, 0), (hel_caps, DDCAPS_BLT, 0)];
                        for (address, _, size) in &mut outputs {
                            if *address != 0 {
                                *size = io.read_u32(*address).map_err(DispatchError::GuestIo)?;
                                // DX3, DX5, and DX6/DX7 DDCAPS layouts.
                                if !matches!(*size, 0x13c | 0x16c | 0x17c) {
                                    return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                                }
                            }
                        }
                        for (address, caps, size) in outputs {
                            if address != 0 {
                                let mut bytes = [0; DDCAPS_DX7_SIZE];
                                bytes[..4].copy_from_slice(&size.to_le_bytes());
                                bytes[4..8].copy_from_slice(&caps.to_le_bytes());
                                io.write_bytes(address, &bytes[..size as usize])
                                    .map_err(DispatchError::GuestIo)?;
                            }
                        }
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_GETCAPS driver_caps={driver_caps:#010x} hel_caps={hel_caps:#010x} driver_flags=0 hel_flags={DDCAPS_BLT:#x}"
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    13 | 18 => {
                        let this = frame.arguments[0];
                        let result = ddraw_surface_ready_status(crt, this);
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_SURFACE_STATUS method={index} surface={this:#010x} result={result:#010x}"
                            );
                        }
                        Ok(ProviderReturn::U32(result))
                    }
                    12 => {
                        let description = frame.arguments[1];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 108 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let (width, height, bpp) = (
                            crt.ddraw.display_width,
                            crt.ddraw.display_height,
                            crt.ddraw.display_bpp,
                        );
                        let pitch = ddraw_pitch(width, bpp)?;
                        ddraw_write_desc_fields(
                            io,
                            description,
                            size,
                            DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH | DDSD_PIXELFORMAT,
                            height,
                            width,
                            pitch,
                            ddraw_default_pixel_format(bpp),
                            None,
                            0,
                            0,
                        )?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    13 => {
                        let number = frame.arguments[1];
                        if number != 0 {
                            io.write_u32(number, 0).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    15 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 60).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    16 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    17 => {
                        let output = frame.arguments[1];
                        if output != 0 {
                            io.write_u32(output, 1).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    19 => {
                        crt.ddraw.display_width = 1024;
                        crt.ddraw.display_height = 768;
                        crt.ddraw.display_bpp = 16;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    20 => {
                        crt.ddraw.cooperative_level = frame.arguments[2];
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    21 => {
                        let (width, height, bpp) =
                            (frame.arguments[1], frame.arguments[2], frame.arguments[3]);
                        if width == 0
                            || height == 0
                            || width > 4096
                            || height > 4096
                            || !matches!(bpp, 8 | 16 | 24 | 32)
                        {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        crt.ddraw.display_width = width;
                        crt.ddraw.display_height = height;
                        crt.ddraw.display_bpp = bpp;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    22 => Ok(ProviderReturn::U32(DD_OK)),
                    23 => {
                        let total = frame.arguments[2];
                        let free = frame.arguments[3];
                        let memory = 16 * 1024 * 1024u32;
                        if total != 0 {
                            io.write_u32(total, memory)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        if free != 0 {
                            io.write_u32(free, memory).map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => {
                        let name = DDRAW_METHOD_NAMES
                            .get(index as usize)
                            .copied()
                            .unwrap_or("<invalid>");
                        Err(DispatchError::GuestIo(format!(
                            "unimplemented IDirectDraw method #{index} ({name})"
                        )))
                    }
                }
            }
            InternalProvider::CrtSprintf | InternalProvider::UserWsprintfA => {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let formatted = trace_guest_format(io, frame, registration.implementation, buffer, format_pointer, frame.argument_base, 2)?;
                if registration.implementation == InternalProvider::UserWsprintfA
                    && (!formatted.is_ascii() || formatted.len() >= 1024)
                {
                    return Err(DispatchError::GuestIo(
                        "wsprintfA output exceeds supported ASCII buffer".into(),
                    ));
                }
                if buffer != 0 {
                    io.write_bytes(buffer, formatted.as_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    let end = buffer
                        .checked_add(formatted.len() as u32)
                        .ok_or_else(|| DispatchError::GuestIo("sprintf overflow".into()))?;
                    io.write_bytes(end, &[0]).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(formatted.len() as u32))
            }
            InternalProvider::UserCreateWindowExA => {
                let class_selector = frame.arguments[1];
                let class_name = if class_selector < 0x1_0000 {
                    crt.window_classes
                        .iter()
                        .find(|(_, class)| class.atom == class_selector)
                        .map(|(name, _)| name.clone())
                } else {
                    Some(read_guest_ascii(io, class_selector)?)
                };
                let Some(class_name) = class_name else {
                    return Err(DispatchError::GuestIo(format!(
                        "CreateWindowExA unknown class atom {class_selector:#x}"
                    )));
                };
                let Some(class) = crt.window_classes.get(&class_name).cloned() else {
                    return Err(DispatchError::GuestIo(format!(
                        "CreateWindowExA class not registered: {class_name}"
                    )));
                };
                if class.wnd_proc == 0 {
                    return Err(DispatchError::GuestIo(
                        "CreateWindowExA class has null WndProc".into(),
                    ));
                }
                let hwnd = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                let title = read_guest_ascii(io, frame.arguments[2]).unwrap_or_default();
                eprintln!("CREATEWINDOW class={class_name:?} title={title:?} proc={:#x} style={:#x} rect={:?},{:?},{:?},{:?}", class.wnd_proc, frame.arguments[3], frame.arguments[4] as i32, frame.arguments[5] as i32, frame.arguments[6] as i32, frame.arguments[7] as i32);
                crt.window_proc.insert(hwnd, class.wnd_proc);
                crt.window_class.insert(hwnd, class_name.clone());
                crt.window_text.insert(hwnd, title);
                let x = if frame.arguments[4] == 0x8000_0000 {
                    0
                } else {
                    frame.arguments[4] as i32
                };
                let y = if frame.arguments[5] == 0x8000_0000 {
                    0
                } else {
                    frame.arguments[5] as i32
                };
                let width = frame.arguments[6] as i32;
                let height = frame.arguments[7] as i32;
                crt.window_rect
                    .insert(hwnd, (x, y, x.wrapping_add(width), y.wrapping_add(height)));
                let style = frame.arguments[3];
                crt.window_style.insert(hwnd, style);
                crt.window_long.insert((hwnd, -20), frame.arguments[0]);
                crt.window_long.insert((hwnd, -6), frame.arguments[10]);
                let parent = frame.arguments[8];
                if parent != 0 {
                    crt.window_parent.insert(hwnd, parent);
                }
                if style & 0x4000_0000 != 0 {
                    crt.window_id.insert(hwnd, frame.arguments[9]);
                }
                crt.window_enabled.insert(hwnd, true);
                crt.window_minimized.insert(hwnd, false);
                let create_struct = io.allocate(48).map_err(DispatchError::GuestIo)?;
                io.write_bytes(create_struct, &[0u8; 48])
                    .map_err(DispatchError::GuestIo)?;
                let fields = [
                    frame.arguments[11],
                    frame.arguments[10],
                    frame.arguments[9],
                    frame.arguments[8],
                    frame.arguments[7],
                    frame.arguments[6],
                    frame.arguments[5],
                    frame.arguments[4],
                    frame.arguments[3],
                    frame.arguments[2],
                    class_selector,
                    frame.arguments[0],
                ];
                let mut struct_bytes = Vec::with_capacity(48);
                for value in fields {
                    struct_bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(create_struct, &struct_bytes)
                    .map_err(DispatchError::GuestIo)?;
                let cbt_struct = io.allocate(8).map_err(DispatchError::GuestIo)?;
                io.write_bytes(cbt_struct, &[0u8; 8])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(cbt_struct, create_struct)
                    .map_err(DispatchError::GuestIo)?;
                let hook_call = crt
                    .hooks
                    .values()
                    .find(|(id_hook, ..)| *id_hook == 5)
                    .filter(|(_, lpfn, ..)| *lpfn != 0)
                    .map(|(_, lpfn, ..)| GuestCall {
                        target: *lpfn,
                        arguments: vec![3, hwnd, cbt_struct],
                    });
                Ok(ProviderReturn::WindowCreation(WindowCreation {
                    hwnd,
                    create_struct,
                    hook_call,
                }))
            }
            InternalProvider::UserDefWindowProcA => {
                let message = frame.arguments[1];
                let result = if message == 0x81 { 1 } else { 0 };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserGetParent => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    crt.window_parent.get(&hwnd).copied().unwrap_or(0),
                ))
            }
            InternalProvider::UserSetWindowLongA => {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                let value = frame.arguments[2];
                let old = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else if index == -16 {
                    crt.window_style.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                if index == -4 {
                    crt.window_proc.insert(hwnd, value);
                } else if index == -16 {
                    crt.window_style.insert(hwnd, value);
                } else {
                    crt.window_long.insert((hwnd, index), value);
                }
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::UserGetWindowLongA => {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                let value = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else if index == -16 {
                    crt.window_style.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::UserCallNextHookEx => Ok(ProviderReturn::U32(0)),
            InternalProvider::KernelInterlockedIncrement
            | InternalProvider::KernelInterlockedDecrement => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                let new = if registration.implementation
                    == InternalProvider::KernelInterlockedIncrement
                {
                    old.wrapping_add(1)
                } else {
                    old.wrapping_sub(1)
                };
                io.write_u32(pointer, new).map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(new))
            }
            InternalProvider::KernelInterlockedExchange => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                io.write_u32(pointer, frame.arguments[1])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::KernelInterlockedCompareExchange => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                if old == frame.arguments[2] {
                    io.write_u32(pointer, frame.arguments[1])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::KernelInterlockedExchangeAdd => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Err(DispatchError::GuestIo("interlocked null pointer".into()));
                }
                let old = io_u32(io, pointer)?;
                io.write_u32(pointer, old.wrapping_add(frame.arguments[1]))
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::KernelSleep => Ok(ProviderReturn::Thread(ThreadAction::Sleep(
                frame.arguments[0],
            ))),
            InternalProvider::KernelIsBadPtr => Ok(ProviderReturn::U32(0)),
            InternalProvider::KernelDisableThreadLibraryCalls => Ok(ProviderReturn::U32(1)),
            InternalProvider::CrtStrtok => {
                let mut cursor = if frame.arguments[0] != 0 {
                    frame.arguments[0]
                } else {
                    crt.strtok_cursor
                };
                if cursor == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let delimiter_pointer = frame.arguments[1];
                let mut delimiters = Vec::new();
                let mut delimiter_cursor = delimiter_pointer;
                loop {
                    let byte = io
                        .read_bytes(delimiter_cursor, 1)
                        .map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    delimiters.push(byte);
                    delimiter_cursor = delimiter_cursor.checked_add(1).ok_or_else(|| {
                        DispatchError::GuestIo("strtok delimiter overflow".into())
                    })?;
                }
                while delimiters
                    .contains(&io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0])
                {
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strtok cursor overflow".into()))?;
                }
                if io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0] == 0 {
                    crt.strtok_cursor = 0;
                    return Ok(ProviderReturn::U32(0));
                }
                let token = cursor;
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        crt.strtok_cursor = 0;
                        break;
                    }
                    if delimiters.contains(&byte) {
                        io.write_bytes(cursor, &[0])
                            .map_err(DispatchError::GuestIo)?;
                        crt.strtok_cursor = cursor.checked_add(1).ok_or_else(|| {
                            DispatchError::GuestIo("strtok cursor overflow".into())
                        })?;
                        break;
                    }
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strtok cursor overflow".into()))?;
                }
                Ok(ProviderReturn::U32(token))
            }
            InternalProvider::CrtStrncmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                let mut remaining = frame.arguments[2] as usize;
                let mut result = 0i32;
                while remaining > 0 {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strncmp overflow".into()))?;
                    remaining -= 1;
                }
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::UserLoadMenuA => {
                let module = frame.arguments[0];
                let base = if module == 0 {
                    crt.main_module_base
                } else {
                    module
                };
                let key = ResourceKey::from_guest(io, frame.arguments[1])?;
                let Some((data_rva, size)) = find_pe_resource(io, base, &ResourceKey::Id(4), &key)?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                if size < 4 {
                    return Err(DispatchError::GuestIo("menu resource too small".into()));
                }
                let data = base
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("menu resource overflow".into()))?;
                let end = data
                    .checked_add(size)
                    .ok_or_else(|| DispatchError::GuestIo("menu resource overflow".into()))?;
                let _version = io_u16(io, data)?;
                let header_size = u32::from(io_u16(io, data + 2)?);
                let mut cursor = data
                    .checked_add(4)
                    .and_then(|value| value.checked_add(header_size))
                    .ok_or_else(|| DispatchError::GuestIo("menu header overflow".into()))?;
                let items = parse_menu_level(
                    io,
                    &mut cursor,
                    end,
                    &mut crt.menus,
                    &mut crt.next_menu_handle,
                    0,
                )?;
                let handle = crt.next_menu_handle;
                crt.next_menu_handle = crt.next_menu_handle.saturating_add(4);
                let menu = Menu { items };
                if menu_trace_enabled() {
                    eprintln!(
                        "MENU_LOAD handle={handle:#010x} module={base:#010x} resource={key:?} items={}",
                        menu_snapshot(&menu)
                    );
                }
                crt.menus.insert(handle, menu);
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserSetMenu => {
                let hwnd = frame.arguments[0];
                let menu = frame.arguments[1];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                if menu != 0 && !crt.menus.contains_key(&menu) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_menu.insert(hwnd, menu);
                // SetMenu changes the non-client menu immediately on Win32.
                let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                if menu_trace_enabled() {
                    let snapshot = crt.menus.get(&menu).map(menu_snapshot).unwrap_or_default();
                    eprintln!("MENU_SET hwnd={hwnd:#010x} menu={menu:#010x} items={snapshot}");
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserDrawMenuBar => {
                let hwnd = frame.arguments[0];
                let drawn = draw_menu_bar_surface(io, crt, hwnd)?;
                Ok(ProviderReturn::U32(u32::from(drawn)))
            }
            InternalProvider::UserRemoveMenu => {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let flags = frame.arguments[2];
                let (removed_item, remaining) = {
                    let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    let removed_item = if flags & MF_BYPOSITION != 0 {
                        let index = item as usize;
                        (index < menu.items.len()).then(|| menu.items.remove(index))
                    } else if let Some(index) = menu.items.iter().position(|entry| entry.id == item)
                    {
                        Some(menu.items.remove(index))
                    } else {
                        None
                    };
                    (removed_item, menu_snapshot(menu))
                };
                let changed = removed_item.is_some();
                if changed {
                    if let Some(hwnd) = crt
                        .window_menu
                        .iter()
                        .find_map(|(hwnd, attached)| (*attached == menu_handle).then_some(*hwnd))
                    {
                        let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                    }
                }
                if menu_trace_enabled() {
                    eprintln!(
                        "MENU_REMOVE caller={:#010x} menu={menu_handle:#010x} item={item:#010x} flags={flags:#010x} removed={removed_item:?} remaining={}",
                        frame.return_address,
                        remaining
                    );
                }
                Ok(ProviderReturn::U32(u32::from(changed)))
            }
            InternalProvider::UserGetSubMenu => {
                let menu_handle = frame.arguments[0];
                let position = frame.arguments[1] as usize;
                let selected = crt
                    .menus
                    .get(&menu_handle)
                    .and_then(|menu| menu.items.get(position))
                    .cloned();
                let result = selected
                    .as_ref()
                    .and_then(|item| item.submenu)
                    .filter(|submenu| crt.menus.contains_key(submenu))
                    .unwrap_or(0);
                if menu_trace_enabled() {
                    let submenu = crt
                        .menus
                        .get(&result)
                        .map(menu_snapshot)
                        .unwrap_or_default();
                    eprintln!(
                        "MENU_GET_SUBMENU caller={:#010x} menu={menu_handle:#010x} position={position} selected={selected:?} result={result:#010x} submenu_items={submenu}",
                        frame.return_address
                    );
                }
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserCheckMenuItem => {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let check = frame.arguments[2];
                let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let index = if check & MF_BYPOSITION != 0 {
                    let index = item as usize;
                    (index < menu.items.len()).then_some(index)
                } else {
                    menu.items.iter().position(|entry| entry.id == item)
                };
                let Some(index) = index else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let old = menu.items[index].flags & MF_CHECKED;
                if check & MF_CHECKED != 0 {
                    menu.items[index].flags |= MF_CHECKED;
                } else {
                    menu.items[index].flags &= !MF_CHECKED;
                }
                Ok(ProviderReturn::U32(old))
            }
            InternalProvider::CrtAtoi => {
                let mut cursor = frame.arguments[0];
                let mut bytes = Vec::new();
                loop {
                    let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
                    if byte == 0 {
                        break;
                    }
                    bytes.push(byte);
                    cursor = cursor
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("atoi overflow".into()))?;
                    if bytes.len() > 4096 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&bytes);
                let trimmed = text.trim_start();
                let mut value = 0i64;
                let mut sign = 1i64;
                let mut chars = trimmed.chars().peekable();
                if let Some(&ch) = chars.peek() {
                    if ch == '-' {
                        sign = -1;
                        chars.next();
                    } else if ch == '+' {
                        chars.next();
                    }
                }
                for ch in chars {
                    if !ch.is_ascii_digit() {
                        break;
                    }
                    value = value
                        .saturating_mul(10)
                        .saturating_add(i64::from(ch as u8 - b'0'));
                }
                let result = (value * sign) as i32;
                Ok(ProviderReturn::U32(result as u32))
            }
            InternalProvider::CrtVsprintf => {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let vararg_base = frame.arguments[2];
                let formatted = trace_guest_format(io, frame, registration.implementation, buffer, format_pointer, vararg_base, 0)?;
                if buffer != 0 {
                    io.write_bytes(buffer, formatted.as_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    let end = buffer
                        .checked_add(formatted.len() as u32)
                        .ok_or_else(|| DispatchError::GuestIo("vsprintf overflow".into()))?;
                    io.write_bytes(end, &[0]).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(formatted.len() as u32))
            }
            InternalProvider::UserSetWindowTextA => {
                let hwnd = frame.arguments[0];
                let text_pointer = frame.arguments[1];
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let text = if text_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, text_pointer)?
                };
                crt.window_text.insert(hwnd, text);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserCallWindowProcA => {
                let previous = frame.arguments[0];
                let message = frame.arguments[2];
                if (0x7ffe_0000..0x7fff_0000).contains(&previous) {
                    let result = if message == 0x81 { 1 } else { 0 };
                    Ok(ProviderReturn::U32(result))
                } else {
                    Ok(ProviderReturn::GuestCallSequence {
                        calls: vec![GuestCall { target: previous, arguments: frame.arguments[1..5].to_vec() }],
                        final_eax: None,
                    })
                }
            }
            InternalProvider::UserPostMessageA => {
                let hwnd = frame.arguments[0];
                if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.message_time = crt.message_time.wrapping_add(1);
                let time = crt.message_time;
                crt.message_queue.push_back(GuestMessage {
                    hwnd,
                    message: frame.arguments[1],
                    wparam: frame.arguments[2],
                    lparam: frame.arguments[3],
                    time,
                    pt_x: crt.last_message_pos.0,
                    pt_y: crt.last_message_pos.1,
                });
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetClientRect | InternalProvider::UserGetWindowRect => {
                let hwnd = frame.arguments[0];
                let output = frame.arguments[1];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&(left, top, right, bottom)) = crt.window_rect.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let (l, t, r, b) = if matches!(identity.symbol, ImportSymbol::Name(ref name) if name == "GetClientRect")
                {
                    (0, 0, right.wrapping_sub(left), bottom.wrapping_sub(top))
                } else {
                    let Some((x, y)) = window_screen_origin(crt, hwnd) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    (x, y, x.wrapping_add(right.wrapping_sub(left)), y.wrapping_add(bottom.wrapping_sub(top)))
                };
                let mut bytes = Vec::with_capacity(16);
                for value in [l, t, r, b] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserBeginDeferWindowPos => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.defer_positions.insert(handle, Vec::new());
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserDeferWindowPos => {
                let handle = frame.arguments[0];
                let hwnd = frame.arguments[1];
                if !crt.defer_positions.contains_key(&handle)
                    || !crt.window_rect.contains_key(&hwnd)
                {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.defer_positions.entry(handle).or_default().push((
                    hwnd,
                    frame.arguments[3] as i32,
                    frame.arguments[4] as i32,
                    frame.arguments[5] as i32,
                    frame.arguments[6] as i32,
                    frame.arguments[7],
                ));
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserEndDeferWindowPos => {
                let handle = frame.arguments[0];
                let Some(entries) = crt.defer_positions.remove(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                for (hwnd, x, y, cx, cy, flags) in entries {
                    let Some(&(left, top, right, bottom)) = crt.window_rect.get(&hwnd) else {
                        return Ok(ProviderReturn::U32(0));
                    };
                    let (x, y) = if flags & 2 != 0 { (left, top) } else { (x, y) };
                    let (cx, cy) = if flags & 1 != 0 { (right.wrapping_sub(left), bottom.wrapping_sub(top)) } else { (cx, cy) };
                    crt.window_rect.insert(hwnd, (x, y, x.wrapping_add(cx), y.wrapping_add(cy)));
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetTopWindow => {
                let parent = frame.arguments[0];
                let result = crt
                    .window_proc
                    .keys()
                    .copied()
                    .find(|candidate| {
                        crt.window_parent.get(candidate).copied().unwrap_or(0) == parent
                    })
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::AdvapiRegOpenKeyExA => {
                // No guest registry hive is modeled yet; report key-not-found.
                Ok(ProviderReturn::U32(2))
            }
            InternalProvider::AdvapiRegCloseKey => Ok(ProviderReturn::U32(0)),
            InternalProvider::UserGetWindow => {
                let hwnd = frame.arguments[0];
                let command = frame.arguments[1];
                let parent_of =
                    |candidate: u32| crt.window_parent.get(&candidate).copied().unwrap_or(0);
                if hwnd == DESKTOP_WINDOW_HANDLE && command == 5 {
                    let first = crt
                        .window_proc
                        .keys()
                        .copied()
                        .find(|candidate| parent_of(*candidate) == 0)
                        .unwrap_or(0);
                    return Ok(ProviderReturn::U32(first));
                }
                let windows: Vec<u32> = crt
                    .window_proc
                    .keys()
                    .copied()
                    .filter(|candidate| parent_of(*candidate) == 0)
                    .collect();
                let result = match command {
                    0 => windows.first().copied().unwrap_or(0), // GW_HWNDFIRST
                    1 => windows.last().copied().unwrap_or(0),  // GW_HWNDLAST
                    2 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                        .collect::<Vec<_>>()
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| {
                            crt.window_proc
                                .keys()
                                .copied()
                                .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                                .nth(index + 1)
                        })
                        .unwrap_or(0), // GW_HWNDNEXT
                    3 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                        .collect::<Vec<_>>()
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| {
                            let siblings: Vec<u32> = crt
                                .window_proc
                                .keys()
                                .copied()
                                .filter(|candidate| parent_of(*candidate) == parent_of(hwnd))
                                .collect();
                            index.checked_sub(1).and_then(|i| siblings.get(i).copied())
                        })
                        .unwrap_or(0), // GW_HWNDPREV
                    4 => 0,                                     // GW_OWNER
                    5 => crt
                        .window_proc
                        .keys()
                        .copied()
                        .find(|candidate| parent_of(*candidate) == hwnd)
                        .unwrap_or(0), // GW_CHILD
                    _ => 0,
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSystemParametersInfoA => {
                let action = frame.arguments[0];
                let output = frame.arguments[2];
                match action {
                    0x10 => {
                        // SPI_GETSCREENSAVEACTIVE: guest-local BOOL.
                        if output == 0 { return Ok(ProviderReturn::U32(0)); }
                        io.write_u32(output,u32::from(crt.screensaver_active)).map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(1))
                    }
                    0x11 | 0x61 => {
                        // 0x11 is SETSCREENSAVEACTIVE; 0x61 is SETSCREENSAVERRUNNING.
                        // Running state is separate from the enabled preference.
                        if action==0x11 { crt.screensaver_active=frame.arguments[1]!=0; }
                        Ok(ProviderReturn::U32(1))
                    }
                    0x30 => {
                        // SPI_GETWORKAREA writes a RECT in guest memory.
                        if output == 0 {
                            return Ok(ProviderReturn::U32(0));
                        }
                        let mut bytes = Vec::with_capacity(16);
                        for value in [0i32, 0i32, 1024i32, 768i32] {
                            bytes.extend_from_slice(&value.to_le_bytes());
                        }
                        io.write_bytes(output, &bytes)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(1))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "SystemParametersInfoA action {action:#x} is not implemented"
                    ))),
                }
            }
            InternalProvider::UserSetWindowPos => {
                let hwnd = frame.arguments[0];
                let Some(&(left, top, right, bottom)) = crt.window_rect.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let flags = frame.arguments[6];
                let mut new_left = left;
                let mut new_top = top;
                let mut new_right = right;
                let mut new_bottom = bottom;
                if flags & 0x0002 == 0 {
                    new_left = frame.arguments[2] as i32;
                    new_top = frame.arguments[3] as i32;
                    new_right = new_left.wrapping_add(right - left);
                    new_bottom = new_top.wrapping_add(bottom - top);
                }
                if flags & 0x0001 == 0 {
                    new_right = new_left.wrapping_add(frame.arguments[4] as i32);
                    new_bottom = new_top.wrapping_add(frame.arguments[5] as i32);
                }
                crt.window_rect
                    .insert(hwnd, (new_left, new_top, new_right, new_bottom));
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetCursor => {
                let previous = crt.current_cursor;
                crt.current_cursor = frame.arguments[0];
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::UserShowWindow => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let command = frame.arguments[1] as i32;
                let was_visible = crt.window_visible.get(&hwnd).copied().unwrap_or(false);
                crt.window_visible.insert(hwnd, command != 0);
                let minimized = matches!(command, 2 | 6 | 7 | 11);
                crt.window_minimized.insert(hwnd, minimized);
                Ok(ProviderReturn::U32(u32::from(was_visible)))
            }
            InternalProvider::UserGetDlgItem => {
                let hwnd = frame.arguments[0];
                let id = frame.arguments[1];
                if hwnd == 0 || id == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let result = crt
                    .window_proc
                    .keys()
                    .copied()
                    .find(|candidate| {
                        crt.window_parent.get(candidate).copied() == Some(hwnd)
                            && crt.window_id.get(candidate).copied() == Some(id)
                    })
                    .unwrap_or(0);
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserGetDlgCtrlID => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    crt.window_id.get(&hwnd).copied().unwrap_or(0),
                ))
            }
            InternalProvider::UserGetFocus => Ok(ProviderReturn::U32(crt.focused_window)),
            InternalProvider::UserSetFocus => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let previous = crt.focused_window;
                crt.focused_window = hwnd;
                Ok(ProviderReturn::U32(previous))
            }
            InternalProvider::UserGetForegroundWindow => {
                let result = if crt.window_proc.contains_key(&crt.foreground_window) {
                    crt.foreground_window
                } else if crt.window_proc.contains_key(&crt.focused_window) {
                    crt.focused_window
                } else {
                    crt.window_proc.keys().next().copied().unwrap_or(0)
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSetForegroundWindow => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.foreground_window = hwnd;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserEnableWindow => {
                let hwnd = frame.arguments[0];
                let enable = frame.arguments[1] != 0;
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let previous = crt.window_enabled.get(&hwnd).copied().unwrap_or(true);
                crt.window_enabled.insert(hwnd, enable);
                Ok(ProviderReturn::U32(u32::from(previous)))
            }
            InternalProvider::UserIsWindowEnabled => {
                let hwnd = frame.arguments[0];
                let enabled = crt.window_enabled.get(&hwnd).copied().unwrap_or(false);
                Ok(ProviderReturn::U32(u32::from(enabled)))
            }
            InternalProvider::UserShowCursor => {
                let show = frame.arguments[0] as i32;
                if show != 0 {
                    crt.cursor_show_count += 1;
                } else {
                    crt.cursor_show_count -= 1;
                }
                Ok(ProviderReturn::U32(crt.cursor_show_count as u32))
            }
            InternalProvider::UserGetLastActivePopup => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(
                    if crt.window_proc.contains_key(&hwnd) {
                        hwnd
                    } else {
                        0
                    },
                ))
            }
            InternalProvider::UserIsIconic => {
                let hwnd = frame.arguments[0];
                Ok(ProviderReturn::U32(u32::from(
                    crt.window_minimized.get(&hwnd).copied().unwrap_or(false),
                )))
            }
            InternalProvider::UserDestroyWindow => {
                let hwnd = frame.arguments[0];
                if !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.window_proc.remove(&hwnd);
                crt.window_class.remove(&hwnd);
                crt.window_long
                    .retain(|(candidate, _), _| *candidate != hwnd);
                crt.window_menu.remove(&hwnd);
                crt.window_text.remove(&hwnd);
                crt.window_rect.remove(&hwnd);
                crt.window_parent.remove(&hwnd);
                crt.window_id.remove(&hwnd);
                crt.window_style.remove(&hwnd);
                crt.window_enabled.remove(&hwnd);
                crt.window_minimized.remove(&hwnd);
                if crt.focused_window == hwnd {
                    crt.focused_window = 0;
                }
                if crt.foreground_window == hwnd {
                    crt.foreground_window = 0;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetDC => {
                let hwnd = frame.arguments[0];
                if hwnd != 0 && !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = gdi_next_handle(crt);
                crt.gdi_objects.insert(
                    handle,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd,
                        is_window_dc: hwnd != 0,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserReleaseDC => {
                let hdc = frame.arguments[1];
                crt.gdi_objects.remove(&hdc);
                crt.gdi_dc_brushes.remove(&hdc);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetSysColor => {
                let index = frame.arguments[0];
                let color = match index {
                    0 => 0x00c8_c8c8, // COLOR_SCROLLBAR
                    1 => 0x0000_0080, // COLOR_BACKGROUND
                    2 => 0x00a6_caf0, // COLOR_ACTIVECAPTION
                    3 => 0x0080_8080, // COLOR_INACTIVECAPTION
                    4 => 0x00c0_c0c0, // COLOR_MENU
                    5 => 0x00ff_ffff, // COLOR_WINDOW
                    6 | 7 | 8 | 19 | 23 => 0x0000_0000,
                    9 | 20 | 28 => 0x00ff_ffff,
                    10 | 11 | 14 | 15 | 26 | 29 | 31 => 0x00c0_c0c0,
                    12 | 13 | 16 | 17 | 18 | 27 | 30 => 0x0080_8080,
                    21 => 0x0040_4040,
                    22 => 0x00e3_e3e3,
                    24 => 0x00e1_ffff,
                    _ => 0,
                };
                Ok(ProviderReturn::U32(color))
            }
            InternalProvider::UserGetSysColorBrush => {
                let index = frame.arguments[0];
                if index > 31 {
                    return Ok(ProviderReturn::U32(0));
                }
                let handle = if let Some(handle) = crt.system_color_brushes.get(&index).copied() {
                    handle
                } else {
                    let color = match index {
                        0 => 0x00c8_c8c8,
                        1 => 0x0000_0080,
                        2 => 0x00a6_caf0,
                        3 => 0x0080_8080,
                        4 | 10 | 11 | 14 | 15 | 26 | 29 | 31 => 0x00c0_c0c0,
                        5 | 9 | 20 | 28 => 0x00ff_ffff,
                        6 | 7 | 8 | 19 | 23 => 0x0000_0000,
                        12 | 13 | 16 | 17 | 18 | 27 | 30 => 0x0080_8080,
                        21 => 0x0040_4040,
                        22 => 0x00e3_e3e3,
                        24 => 0x00e1_ffff,
                        _ => 0,
                    };
                    let handle = gdi_next_handle(crt);
                    crt.gdi_objects.insert(handle, GdiObject::Brush(color));
                    crt.system_color_brushes.insert(index, handle);
                    handle
                };
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserRegisterWindowMessageA => {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                if name.is_empty() {
                    return Ok(ProviderReturn::U32(0));
                }
                if let Some(id) = crt.registered_messages.get(&name).copied() {
                    return Ok(ProviderReturn::U32(id));
                }
                if crt.next_registered_message > 0xffff {
                    return Ok(ProviderReturn::U32(0));
                }
                let id = crt.next_registered_message;
                crt.next_registered_message += 1;
                crt.registered_messages.insert(name, id);
                Ok(ProviderReturn::U32(id))
            }
            InternalProvider::UserRegisterClipboardFormatA => {
                let name_pointer = frame.arguments[0];
                if name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_ascii(io, name_pointer)?;
                if name.is_empty() {
                    return Ok(ProviderReturn::U32(0));
                }
                if let Some(id) = crt.registered_clipboard_formats.get(&name).copied() {
                    return Ok(ProviderReturn::U32(id));
                }
                if crt.next_clipboard_format > 0xffff {
                    return Ok(ProviderReturn::U32(0));
                }
                let id = crt.next_clipboard_format;
                crt.next_clipboard_format += 1;
                crt.registered_clipboard_formats.insert(name, id);
                Ok(ProviderReturn::U32(id))
            }
            InternalProvider::UserClientToScreen | InternalProvider::UserScreenToClient => {
                let hwnd = frame.arguments[0];
                let point = frame.arguments[1];
                if point == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some((left, top)) = window_screen_origin(crt, hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let x = io.read_u32(point).map_err(DispatchError::GuestIo)? as i32;
                let y = io.read_u32(point + 4).map_err(DispatchError::GuestIo)? as i32;
                let (new_x, new_y) =
                    if registration.implementation == InternalProvider::UserClientToScreen {
                        (x.wrapping_add(left), y.wrapping_add(top))
                    } else {
                        (x.wrapping_sub(left), y.wrapping_sub(top))
                    };
                io.write_u32(point, new_x as u32)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(point + 4, new_y as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserIntersectRect => {
                let destination = frame.arguments[0];
                let first = frame.arguments[1];
                let second = frame.arguments[2];
                if destination == 0 || first == 0 || second == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let a = ddraw_rect_bounds(io, first)?.unwrap_or((0, 0, 0, 0));
                let b = ddraw_rect_bounds(io, second)?.unwrap_or((0, 0, 0, 0));
                let left = a.0.max(b.0);
                let top = a.1.max(b.1);
                let right = a.2.min(b.2);
                let bottom = a.3.min(b.3);
                if right <= left || bottom <= top {
                    let mut bytes = Vec::with_capacity(16);
                    for value in [0i32, 0, 0, 0] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    io.write_bytes(destination, &bytes)
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = Vec::with_capacity(16);
                for value in [left, top, right, bottom] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(destination, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetDlgItemTextA => {
                let hwnd = frame.arguments[0];
                let id = frame.arguments[1];
                let text_pointer = frame.arguments[2];
                if hwnd == 0 || text_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let _text = read_guest_string_raw(io, text_pointer)?;
                let control = crt.window_proc.keys().copied().find(|candidate| {
                    crt.window_parent.get(candidate).copied() == Some(hwnd)
                        && crt.window_id.get(candidate).copied() == Some(id)
                });
                match control {
                    Some(control) => {
                        let text = read_guest_string_raw(io, text_pointer)?;
                        crt.window_text.insert(control, text);
                        Ok(ProviderReturn::U32(1))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::UserGetDesktopWindow => {
                Ok(ProviderReturn::U32(DESKTOP_WINDOW_HANDLE))
            }
            InternalProvider::UserGetActiveWindow => Ok(ProviderReturn::U32(crt.focused_window)),
            InternalProvider::UserIsWindowVisible => {
                let hwnd = frame.arguments[0];
                let visible = if hwnd == DESKTOP_WINDOW_HANDLE {
                    true
                } else {
                    crt.window_visible.get(&hwnd).copied().unwrap_or(false)
                };
                Ok(ProviderReturn::U32(u32::from(visible)))
            }
            InternalProvider::UserGetWindowThreadProcessId => {
                let process_pointer = frame.arguments[1];
                if process_pointer != 0 {
                    io.write_u32(process_pointer, 1)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserBeginPaint => {
                let hwnd = frame.arguments[0];
                let paint_struct = frame.arguments[1];
                if paint_struct == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let (left, top, right, bottom) =
                    crt.window_rect.get(&hwnd).copied().unwrap_or((0, 0, 0, 0));
                let hdc = gdi_next_handle(crt);
                crt.paint_contexts.insert(hdc, hwnd);
                crt.gdi_objects.insert(
                    hdc,
                    GdiObject::Dc(GdiDc {
                        bitmap: 0,
                        hwnd,
                        is_window_dc: true,
                        font: 0,
                        text_color: 0,
                        bk_color: 0x00ff_ffff,
                        bk_mode: 2,
                    }),
                );
                io.write_bytes(paint_struct, &vec![0u8; 64])
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(paint_struct, hdc)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(paint_struct + 4, 1)
                    .map_err(DispatchError::GuestIo)?;
                for (offset, value) in [0i32, 0, right - left, bottom - top]
                    .into_iter()
                    .enumerate()
                {
                    io.write_u32(paint_struct + 8 + offset as u32 * 4, value as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(hdc))
            }
            InternalProvider::UserEndPaint => {
                let paint_struct = frame.arguments[1];
                let hdc = if paint_struct != 0 {
                    io.read_u32(paint_struct).map_err(DispatchError::GuestIo)?
                } else {
                    0
                };
                let hwnd = if hdc != 0 {
                    let hwnd = crt.paint_contexts.remove(&hdc).unwrap_or(0);
                    crt.gdi_objects.remove(&hdc);
                    hwnd
                } else if let Some((first, hwnd)) = crt
                    .paint_contexts
                    .iter()
                    .next()
                    .map(|(hdc, hwnd)| (*hdc, *hwnd))
                {
                    crt.paint_contexts.remove(&first);
                    crt.gdi_objects.remove(&first);
                    hwnd
                } else {
                    0
                };
                if hwnd != 0 && crt.window_menu.contains_key(&hwnd) {
                    let _ = draw_menu_bar_surface(io, crt, hwnd)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserUpdateWindow => Ok(ProviderReturn::U32(1)),
            InternalProvider::KernelOutputDebugStringA => {
                let pointer = frame.arguments[0];
                if pointer != 0 {
                    let _ = read_guest_string_raw(io, pointer)?;
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetLastError => Ok(ProviderReturn::U32(crt.last_error)),
            InternalProvider::KernelSetLastError => {
                crt.last_error = frame.arguments[0];
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelGetProcAddress => {
                let module = frame.arguments[0];
                let name_pointer = frame.arguments[1];
                if module == 0 || name_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let result = if name_pointer < 0x1_0000 {
                    // Win32 encodes an ordinal MAKEINTRESOURCEA value directly
                    // in the low pointer word; it is not a guest string.
                    let key = format!("\0#{}", name_pointer as u16);
                    crt.module_exports
                        .get(&module)
                        .and_then(|exports| exports.get(&key).copied())
                        .unwrap_or(0)
                } else {
                    let name = read_guest_string_raw(io, name_pointer)?;
                    if module == 0x7300_0000 && name == "DirectDrawCreate" {
                        0x7ffe_0248
                    } else if module == 0x7300_1000 && name == "DirectInputCreateA" {
                        0x7ffe_0380
                    } else {
                        crt.module_exports
                            .get(&module)
                            .and_then(|exports| exports.get(&name).copied())
                            .unwrap_or(0)
                    }
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::KernelFormatMessageA => {
                let flags = frame.arguments[0];
                let source = frame.arguments[1];
                let message_id = frame.arguments[2];
                let buffer_out = frame.arguments[4];
                let buffer_size = frame.arguments[5] as usize;
                let arguments = frame.arguments[6];
                if flags & 0x1000 != 0 && source == 0 {
                    let message = match message_id {
                        2 => "The system cannot find the file specified.",
                        5 => "Access is denied.",
                        87 => "The parameter is incorrect.",
                        126 => "The specified module could not be found.",
                        127 => "The specified procedure could not be found.",
                        _ => {
                            crt.last_error = 317;
                            return Ok(ProviderReturn::U32(0));
                        }
                    };
                    let bytes = message.as_bytes();
                    if buffer_out == 0 { return Ok(ProviderReturn::U32(0)); }
                    let mut terminated = bytes.to_vec();
                    terminated.push(0);
                    if flags & 0x100 != 0 {
                        let allocated = io.allocate((terminated.len().max(buffer_size)) as u32).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(allocated, &terminated).map_err(DispatchError::GuestIo)?;
                        io.write_u32(buffer_out, allocated).map_err(DispatchError::GuestIo)?;
                    } else {
                        if buffer_size < terminated.len() {
                            crt.last_error = 122;
                            return Ok(ProviderReturn::U32(0));
                        }
                        io.write_bytes(buffer_out, &terminated).map_err(DispatchError::GuestIo)?;
                    }
                    return Ok(ProviderReturn::U32(bytes.len() as u32));
                }
                if flags & 0x800 == 0 || source == 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "FormatMessageA flags {flags:#x} source {source:#x} unsupported"
                    )));
                }
                let Some((data_rva,size)) =
                    find_pe_resource(io, source, &ResourceKey::Id(11), &ResourceKey::Id(1))?
                else {
                    crt.last_error=317; // ERROR_MR_MID_NOT_FOUND
                    return Ok(ProviderReturn::U32(0));
                };
                let data=source.checked_add(data_rva)
                    .ok_or_else(||DispatchError::GuestIo("message table overflow".into()))?;
                let text=match read_message_table_entry(io,data,size,message_id){
                    Ok(Some(text))=>text,
                    Ok(None)=>{crt.last_error=317;return Ok(ProviderReturn::U32(0));},
                    Err(_)=>{crt.last_error=13;return Ok(ProviderReturn::U32(0));},
                };
                let bytes = format_message_inserts(&text, flags, |index, spec| {
            if arguments == 0 {
                return Err(DispatchError::GuestIo("missing FormatMessage arguments".into()));
            }
            let base = if flags & 0x2000 != 0 { arguments } else { io_u32(io, arguments)? };
            let slot = base.checked_add((index - 1) * 4)
                .ok_or_else(|| DispatchError::GuestIo("FormatMessage argument overflow".into()))?;
            let value = io_u32(io, slot)?;
            if spec.is_empty() || spec == b"s" {
                if value == 0 { Ok(b"(null)".to_vec()) }
                else { read_guest_c_string_bytes(io, value) }
            } else {
                format_message_number(value, spec)
            }
        })?;
                if buffer_out==0 {
                    crt.last_error=87;
                    return Ok(ProviderReturn::U32(0));
                }
                if flags&0x100!=0 {
                    publish_format_message_buffer(io,buffer_out,buffer_size,&bytes)?;
                }else{
                    if buffer_size<=bytes.len(){
                        crt.last_error=122;
                        return Ok(ProviderReturn::U32(0));
                    }
                    let mut terminated=bytes.clone();
                    terminated.push(0);
                    io.write_bytes(buffer_out,&terminated).map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(bytes.len() as u32))
            }
            InternalProvider::KernelGetLogicalDriveStringsA => {
                let size = frame.arguments[0] as usize;
                let buffer = frame.arguments[1];
                let drives = b"C:\\\0D:\\\0\0";
                if buffer != 0 && size > 0 {
                    let copy = drives.len().min(size);
                    io.write_bytes(buffer, &drives[..copy])
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32((drives.len() - 1) as u32))
            }
            InternalProvider::KernelGetDriveTypeA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let path = read_guest_string_raw(io, pointer)?;
                let kind = if path.to_ascii_uppercase().starts_with("D:") {
                    5
                } else {
                    3
                };
                Ok(ProviderReturn::U32(kind))
            }
            InternalProvider::UserMessageBeep => Ok(ProviderReturn::U32(1)),
            InternalProvider::UserMessageBoxA | InternalProvider::UserMessageBoxExA => {
                let text_pointer = frame.arguments[1];
                let caption_pointer = frame.arguments[2];
                let text = if text_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, text_pointer)?
                };
                let caption = if caption_pointer == 0 {
                    String::new()
                } else {
                    read_guest_string_raw(io, caption_pointer)?
                };
                eprintln!("MessageBoxA [{caption}]: {text}");
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::CrtStat => {
                let path_pointer = frame.arguments[0];
                let output = frame.arguments[1];
                if path_pointer == 0 || output == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(relative) = guest_relative_path(&path) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let mut found: Option<std::fs::Metadata> = None;
                if let Some(root) = &crt.asset_root {
                    if let Ok(metadata) =
                        std::fs::metadata(resolve_case_insensitive_path(root, &relative))
                    {
                        found = Some(metadata);
                    }
                }
                if found.is_none() {
                    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                    if let Ok(metadata) =
                        std::fs::metadata(resolve_case_insensitive_path(&temp_root, &relative))
                    {
                        found = Some(metadata);
                    }
                }
                let Some(metadata) = found else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let mut bytes = vec![0u8; 36];
                let size = u32::try_from(metadata.len()).unwrap_or(u32::MAX);
                bytes[20..24].copy_from_slice(&size.to_le_bytes());
                let mode = if metadata.is_dir() { 0x10 } else { 0x8000 };
                bytes[6..8].copy_from_slice(&(mode as u16).to_le_bytes());
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::KernelGetVersionExA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let size = io_u32(io, pointer)?;
                let mut bytes = vec![0u8; 148];
                bytes[0..4].copy_from_slice(&size.to_le_bytes());
                bytes[4..8].copy_from_slice(&5u32.to_le_bytes());
                bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
                bytes[12..16].copy_from_slice(&2195u32.to_le_bytes());
                bytes[16..20].copy_from_slice(&2u32.to_le_bytes());
                let copy_len = (size as usize).clamp(20, 148);
                io.write_bytes(pointer, &bytes[..copy_len])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelFreeLibrary => Ok(ProviderReturn::U32(1)),
            InternalProvider::DinputCreateA => dinput_create_a(frame, crt, io),
            InternalProvider::DinputInterfaceMethod(index) => {
                dinput_interface_method(index as usize, frame, crt, io)
            }
            InternalProvider::DinputDeviceMethod(index) => {
                dinput_device_method(index as usize, frame, crt, io)
            }
            InternalProvider::DdrawClipperMethod(index) => {
                ddraw_clipper_method(index as usize, frame, crt, io)
            }
            InternalProvider::DdrawSurfaceMethod(index) => {
                if std::env::var_os("RECOIL_DDRAW_METHOD_TRACE").is_some() {
                    eprintln!(
                        "DDRAW_SURFACE_METHOD_ENTER index={index} args={:?}",
                        frame.arguments
                    );
                }
                let this = frame.arguments[0];
                let base = ddraw_surface_base_or_self(crt, this);
                match index {
                    0 => {
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_surface1: [u8; 16] = [
                            0x81, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        let iid_surface2: [u8; 16] = [
                            0x85, 0x58, 0x80, 0x57, 0xec, 0x6e, 0xcf, 0x11, 0x94, 0x41, 0xa8, 0x23,
                            0x03, 0xc1, 0x0e, 0x27,
                        ];
                        let iid_surface3: [u8; 16] = [
                            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa,
                            0x00, 0xb8, 0xdf, 0xbb,
                        ];
                        let iid_surface4: [u8; 16] = [
                            0x30, 0x86, 0x2b, 0x0b, 0x35, 0xad, 0xd0, 0x11, 0x8e, 0xa6, 0x00, 0x60,
                            0x97, 0x97, 0xea, 0x5b,
                        ];
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        #[cfg(feature = "d3d2-prototype")]
                        if riid.as_slice() == crate::d3d2::IID_TEXTURE2.as_slice() && crt.d3d2.is_some() {
                            let mut adapter = crt.d3d2.take().unwrap();
                            let result = adapter.texture_view(io, crt, base, output);
                            crt.d3d2 = Some(adapter);
                            return result.map(ProviderReturn::U32).map_err(DispatchError::GuestIo);
                        }
                        let version = if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_surface1.as_slice()
                        {
                            Some(1)
                        } else if riid.as_slice() == iid_surface2.as_slice() {
                            Some(2)
                        } else if riid.as_slice() == iid_surface3.as_slice() {
                            Some(3)
                        } else if riid.as_slice() == iid_surface4.as_slice() {
                            Some(4)
                        } else {
                            None
                        };
                        if let Some(version) = version {
                            let interface = ddraw_surface_interface_handle(crt, io, base, version)?;
                            ddraw_surface_addref_interface(io, interface)?;
                            io.write_u32(output, interface)
                                .map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            io.write_u32(output, 0).map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let count = ddraw_surface_addref_interface(io, this)?;
                        Ok(ProviderReturn::U32(count))
                    }
                    2 => {
                        let count = ddraw_surface_release_interface(crt, io, this)?;
                        Ok(ProviderReturn::U32(count))
                    }
                    3 => {
                        let attachment = frame.arguments[1];
                        let attachment_base = ddraw_surface_base_or_self(crt, attachment);
                        if !crt.ddraw.surfaces.contains_key(&base)
                            || !crt.ddraw.surfaces.contains_key(&attachment_base)
                        {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        if let Some(surface) = crt.ddraw.surfaces.get_mut(&base) {
                            if !surface.attached.contains(&attachment_base) {
                                surface.attached.push(attachment_base);
                            }
                        }
                        ddraw_surface_addref_interface(io, attachment)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let dest_rect_pointer = frame.arguments[1];
                        let src_handle = frame.arguments[2];
                        let src_handle = ddraw_surface_base_or_self(crt, src_handle);
                        let src_rect_pointer = frame.arguments[3];
                        let flags = frame.arguments[4];
                        let fx_pointer = frame.arguments[5];
                        if frame.return_address == 0x004a_6b0d
                            && std::env::var_os("RECOIL_HUD_TRACE").is_some()
                        {
                            let src_rect = ddraw_rect_bounds(io, src_rect_pointer);
                            let dest_rect = ddraw_rect_bounds(io, dest_rect_pointer);
                            let key = crt
                                .ddraw
                                .surfaces
                                .get(&src_handle)
                                .and_then(|src| src.src_color_key);
                            eprintln!("HUD_BLT_REQUEST src={src_handle:#x} dest={base:#x} flags={flags:#x} configured_key={key:x?} src_rect={src_rect:?} dest_rect={dest_rect:?}");
                        }

                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let allowed_flags = DDBLT_WAIT
                            | DDBLT_DONOTWAIT
                            | DDBLT_ASYNC
                            | DDBLT_COLORFILL
                            | DDBLT_DEPTHFILL
                            | DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE;
                        if flags & !allowed_flags != 0 {
                            return Err(DispatchError::GuestIo(format!(
                                "unimplemented DDBLT flags {flags:#010x}"
                            )));
                        }
                        if (flags & DDBLT_KEYSRC != 0 && flags & DDBLT_KEYSRCOVERRIDE !=0)
                            || (flags & DDBLT_KEYDEST !=0 && flags & DDBLT_KEYDESTOVERRIDE !=0) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw_dest = ddraw_rect_bounds(io, dest_rect_pointer)?;
                        let dest_rect = ddraw_clamp_rect(
                            raw_dest.unwrap_or((0, 0, dest.width as i32, dest.height as i32)),
                            &dest,
                        );
                        if dest_rect.2 <= dest_rect.0 || dest_rect.3 <= dest_rect.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if flags & DDBLT_DEPTHFILL != 0 {
                            if fx_pointer == 0 || src_handle != 0 || flags & (DDBLT_COLORFILL | DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE) != 0 || dest.caps & DDSCAPS_ZBUFFER == 0 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let size=io.read_u32(fx_pointer).map_err(DispatchError::GuestIo)?;
                            if size < 84 { return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)); }
                            let depth=io.read_u32(fx_pointer+80).map_err(DispatchError::GuestIo)?;
                            ddraw_fill_rect(io,&dest,dest_rect,depth)?;
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if flags & DDBLT_COLORFILL != 0 {
                            if fx_pointer == 0 || src_handle != 0 || flags & (DDBLT_KEYSRC | DDBLT_KEYDEST | DDBLT_KEYSRCOVERRIDE | DDBLT_KEYDESTOVERRIDE) != 0 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let fx_size =
                                io.read_u32(fx_pointer).map_err(DispatchError::GuestIo)?;
                            // PE32 DDBLTFX shares the DWORD at +80 between
                            // dwFillColor and dwFillDepth. +48 is the Z-source
                            // union, not a color (and retail leaves it unset).
                            if fx_size < 84 {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            let Some(fill_pointer)=fx_pointer.checked_add(80) else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            let color = io
                                .read_u32(fill_pointer)
                                .map_err(DispatchError::GuestIo)?;
                            let gen = crt.ddraw.primary_copies;
                            let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                            if trace {
                                eprintln!("COMPOSITION stage=COLORFILL gen={gen} color={color:#x} caller={:#010x}", frame.return_address);
                                composition_trace_surface(io, "COLORFILL_BEFORE", gen, base, &dest, Some(dest_rect));
                            }
                            ddraw_fill_rect(io, &dest, dest_rect, color)?;
                            if trace {
                                composition_trace_surface(io, "COLORFILL_AFTER", gen, base, &dest, Some(dest_rect));
                            }
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if src_handle == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(src) = crt.ddraw.surfaces.get(&src_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&src);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let raw_src = ddraw_rect_bounds(io, src_rect_pointer)?;
                        let src_rect = ddraw_clamp_rect(
                            raw_src.unwrap_or((0, 0, src.width as i32, src.height as i32)),
                            &src,
                        );
                        if src_rect.2 <= src_rect.0 || src_rect.3 <= src_rect.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        let source_key = if flags & DDBLT_KEYSRCOVERRIDE !=0 {
                            let Some(key)=ddraw_effect_key(io,fx_pointer,92,src.bpp)? else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            Some(key)
                        } else if flags & DDBLT_KEYSRC != 0 {
                            let Some(key) = src.src_color_key else {
                                return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));
                            };
                            Some(BltColorKey::single(key))
                        } else {
                            None
                        };
                        let dest_key=if flags&DDBLT_KEYDESTOVERRIDE!=0 {
                            let Some(key)=ddraw_effect_key(io,fx_pointer,84,dest.bpp)? else {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            };
                            Some(key)
                        } else if flags&DDBLT_KEYDEST!=0 {
                            let Some(key)=dest.dest_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(BltColorKey::single(key))
                        } else {None};
                        if std::env::var_os("RECOIL_HUD_TRACE").is_some()
                            && (frame.return_address == 0x004a_6b0d || src.width <= 256 && src.height <= 64 || source_key.is_some() || (src.width >= 320 && src.height <= 160))
                        {
                            eprintln!("HUD_BLT gen={} return={:#x} src={src_handle:#x} src_size={}x{} src_pixels={:#x} src_pitch={} dest={base:#x} dst_size={}x{} dest_pixels={:#x} dest_pitch={} flags={flags:#x} key={source_key:x?} src_rect={src_rect:?} dest_rect={dest_rect:?}", crt.ddraw.primary_copies, frame.return_address, src.width, src.height, src.pixels, src.pitch, dest.width, dest.height, dest.pixels, dest.pitch);
                        }
                        // Reuse the verified wrapper owner for text-sprite
                        // exclusion and diagnostics, without stack reads at
                        // retail/default scale on the normal hot path.
                        let trace_ui=frame.return_address==0x004a_6b0d && composition_trace_screen(&dest)
                            && std::env::var_os("RECOIL_UI_TRACE").is_some();
                        let (parent,origin)=if frame.return_address==0x004a_6b0d
                            && composition_trace_screen(&dest) && (trace_ui || crt.retail_ui_scale>100)
                        {
                            retail_sprite_origin(io,frame)
                        } else {(None,None)};
                        if frame.return_address==0x004a_6b0d && trace_ui && composition_trace_screen(&dest) {
                            static UI_ORIGIN_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_ORIGIN_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<512 {
                                eprintln!("UI_SPRITE_ORIGIN gen={} parent={parent:x?} origin={origin:x?} src_size={}x{} src={src_rect:?} dst={raw_dest:?}",crt.ddraw.primary_copies,src.width,src.height);
                            }
                        }
                        // Experimental sprite-only scaling: never scale fills, world vertices,
                        // offscreen targets or already-clipped source rectangles.
                        let mut raw_dest = raw_dest;
                        if let Some(rect) = raw_dest {
                            let transformed = retail_fallback_sprite_rect(
                                crt.retail_ui_scale, frame.return_address, origin,
                                base == src_handle, &src, &dest, raw_src, rect,
                            );
                            if let Some(scaled) = transformed {
                                raw_dest = Some(scaled);
                                if trace_ui {
                                    eprintln!("UI_SCALE_BLT scale={} old={rect:?} new={raw_dest:?}",crt.retail_ui_scale);
                                }
                            }
                        }
                        let dest_rect = ddraw_clamp_rect(raw_dest.unwrap_or((0,0,dest.width as i32,dest.height as i32)), &dest);
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                        if trace {
                            eprintln!("COMPOSITION stage=BLT gen={gen} src={src_handle:#010x} dst={base:#010x} flags={flags:#x} key={source_key:x?} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "BLT_SOURCE", gen, src_handle, &src, Some(src_rect));
                            composition_trace_surface(io, "BLT_BEFORE", gen, base, &dest, Some(dest_rect));
                        }
                        ddraw_copy_rect_keys(io, &dest,
                            raw_dest.unwrap_or((0,0,dest.width as i32,dest.height as i32)),
                            &src,raw_src.unwrap_or((0,0,src.width as i32,src.height as i32)),source_key,dest_key)?;
                        if trace {
                            composition_trace_surface(io, "BLT_AFTER", gen, base, &dest, Some(dest_rect));
                        }
                        if base == crt.ddraw.primary && base != src_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    7 => {
                        let x = frame.arguments[1] as i32;
                        let y = frame.arguments[2] as i32;
                        let src_handle = frame.arguments[3];
                        let src_handle = ddraw_surface_base_or_self(crt, src_handle);
                        let src_rect_pointer = frame.arguments[4];
                        let flags = frame.arguments[5];
                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        if flags & !(DDBLTFAST_WAIT | DDBLTFAST_DONOTWAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
                            return Err(DispatchError::GuestIo(format!(
                                "unimplemented BltFast flags {flags:#010x}"
                            )));
                        }
                        if src_handle == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(src) = crt.ddraw.surfaces.get(&src_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&src);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let raw_src = ddraw_rect_bounds(io, src_rect_pointer)?;
                        let src_rect=raw_src.unwrap_or((0,0,src.width as i32,src.height as i32));
                        let width=i64::from(src_rect.2)-i64::from(src_rect.0);
                        let height=i64::from(src_rect.3)-i64::from(src_rect.1);
                        if width<=0 || height<=0 {return Ok(ProviderReturn::U32(DD_OK));}
                        let (Ok(right),Ok(bottom))=(i32::try_from(i64::from(x)+width),i32::try_from(i64::from(y)+height)) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let dest_rect=(x,y,right,bottom);
                        if std::env::var_os("RECOIL_UI_TRACE").is_some()
                            && composition_trace_screen(&dest) && base != src_handle
                        {
                            static UI_FAST_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_FAST_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 1024 {
                                eprintln!("UI_FAST_CANDIDATE gen={} caller={:#x} src_size={}x{} dst_size={}x{} src={src_rect:?} dst={dest_rect:?}",crt.ddraw.primary_copies,frame.return_address,src.width,src.height,dest.width,dest.height);
                            }
                        }
                        let clipped=ddraw_clamp_rect(dest_rect,&dest);
                        let clipped_src=ddraw_clamp_rect(src_rect,&src);
                        if clipped.2<=clipped.0 || clipped.3<=clipped.1 || clipped_src.2<=clipped_src.0 || clipped_src.3<=clipped_src.1 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        let source_key=if flags&DDBLTFAST_SRCCOLORKEY!=0 {
                            let Some(key)=src.src_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(key)
                        } else {None};
                        let dest_key=if flags&DDBLTFAST_DESTCOLORKEY!=0 {
                            let Some(key)=dest.dest_color_key else {return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));};
                            Some(key)
                        } else {None};
                        if std::env::var_os("RECOIL_HUD_TRACE").is_some()
                            && (frame.return_address == 0x004a_6b0d || source_key.is_some() || src.height <= 160)
                        {
                            eprintln!("HUD_BLTFAST caller={:#x} src_size={}x{} dst_size={}x{} src_rect={src_rect:?} dest_rect={dest_rect:?} key={source_key:x?}", frame.return_address, src.width, src.height, dest.width, dest.height);
                        }
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_screen(&dest) && composition_trace_sample(gen, false);
                        if trace {
                            eprintln!("COMPOSITION stage=BLTFAST gen={gen} src={src_handle:#010x} dst={base:#010x} flags={flags:#x} key={source_key:x?} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "BLTFAST_SOURCE", gen, src_handle, &src, Some(clipped_src));
                            composition_trace_surface(io, "BLTFAST_BEFORE", gen, base, &dest, Some(clipped));
                        }
                        ddraw_copy_rect(io, &dest, dest_rect, &src, src_rect, source_key,dest_key)?;
                        if trace {
                            composition_trace_surface(io, "BLTFAST_AFTER", gen, base, &dest, Some(clipped));
                        }
                        if base == crt.ddraw.primary && base != src_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    11 => {
                        let target = frame.arguments[1];
                        let target = ddraw_surface_base_or_self(crt, target);
                        let Some(dest) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&dest);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let source_handle = if target != 0 {
                            if target == base {
                                return Ok(ProviderReturn::U32(DD_OK));
                            }
                            if !dest.attached.contains(&target) {
                                return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                            }
                            target
                        } else if let Some(&first) = dest.attached.first() {
                            first
                        } else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let Some(source) = crt.ddraw.surfaces.get(&source_handle).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let status = ddraw_backing_ready_status(&source);
                        if status != DD_OK { return Ok(ProviderReturn::U32(status)); }
                        let dest_rect = (0, 0, dest.width as i32, dest.height as i32);
                        let src_rect = (0, 0, source.width as i32, source.height as i32);
                        let gen = crt.ddraw.primary_copies;
                        let trace = composition_trace_sample(gen, true);
                        if trace {
                            eprintln!("COMPOSITION stage=FLIP gen={gen} src={source_handle:#010x} dst={base:#010x} caller={:#010x}", frame.return_address);
                            composition_trace_surface(io, "FLIP_SOURCE", gen, source_handle, &source, Some(src_rect));
                            composition_trace_surface(io, "FLIP_BEFORE", gen, base, &dest, Some(dest_rect));
                        }
                        #[cfg(feature = "d3d2-gpu-test")]
                        crate::hw_profile::begin_flip();
                        ddraw_copy_rect(io, &dest, dest_rect, &source, src_rect, None,None)?;
                        if base == crt.ddraw.primary && base != source_handle {
                            crt.ddraw.primary_copies = crt.ddraw.primary_copies.wrapping_add(1);
                        }
                        #[cfg(feature = "d3d2-gpu-test")]
                        crate::hw_profile::finish_flip(base == crt.ddraw.primary);
                        if trace {
                            composition_trace_surface(io, "FLIP_AFTER", gen, base, &dest, Some(dest_rect));
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    12 => {
                        let caps_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if caps_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let required = io.read_u32(caps_pointer).map_err(DispatchError::GuestIo)?;
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let found = surface.attached.iter().copied().find(|handle| {
                            crt.ddraw
                                .surfaces
                                .get(handle)
                                .is_some_and(|candidate| (candidate.caps & required) == required)
                        });
                        match found {
                            Some(handle) => {
                                let version = ddraw_surface_interface_version(crt, this);
                                let interface =
                                    ddraw_surface_interface_handle(crt, io, handle, version)?;
                                ddraw_surface_addref_interface(io, interface)?;
                                io.write_u32(output, interface)
                                    .map_err(DispatchError::GuestIo)?;
                                Ok(ProviderReturn::U32(DD_OK))
                            }
                            None => Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS)),
                        }
                    }
                    14 => {
                        let caps_pointer = frame.arguments[1];
                        if caps_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        // Surface versions 1–3 take a one-DWORD DDSCAPS;
                        // version 4 takes a four-DWORD DDSCAPS2. Writing caps2
                        // through the old ABI corrupts the caller's next word.
                        let mut caps=[0u8;16];
                        caps[..4].copy_from_slice(&surface.caps.to_le_bytes());
                        caps[4..8].copy_from_slice(&surface.caps2.to_le_bytes());
                        let size=if ddraw_surface_interface_version(crt,this)>=4 {16}else{4};
                        io.write_bytes(caps_pointer,&caps[..size])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    15 => {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let clipper = crt.ddraw.surface_clippers.get(&base).copied().unwrap_or(0);
                        io.write_u32(output, clipper)
                            .map_err(DispatchError::GuestIo)?;
                        if clipper == 0 {
                            return Ok(ProviderReturn::U32(DDERR_NOCLIPPERATTACHED));
                        }
                        ddraw_clipper_addref(io, clipper)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            eprintln!(
                                "DDRAW_SURFACE_GETCLIPPER surface={this:#010x} clipper={clipper:#010x}"
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    16 => {
                        let flags = frame.arguments[1];
                        let key_pointer = frame.arguments[2];
                        if key_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let key = if flags & (DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY) != 0 {
                            surface.src_color_key
                        } else if flags & (DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY) != 0 {
                            surface.dest_color_key
                        } else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        };
                        let Some(key) = key else {
                            return Ok(ProviderReturn::U32(DDERR_NOCOLORKEY));
                        };
                        io.write_u32(key_pointer, key)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(key_pointer + 4, key)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    17 => {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.lost {
                            return Ok(ProviderReturn::U32(DDERR_SURFACELOST));
                        }
                        if surface.locked {
                            return Ok(ProviderReturn::U32(DDERR_SURFACEBUSY));
                        }
                        let hdc = ddraw_surface_get_dc(crt, io, base)?;
                        io.write_u32(output, hdc).map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            let surface = &crt.ddraw.surfaces[&base];
                            eprintln!(
                                "DDRAW_SURFACE_GETDC surface={this:#010x} hdc={hdc:#010x} width={} height={} bpp={} pitch={} refs={}",
                                surface.width,
                                surface.height,
                                surface.bpp,
                                surface.pitch,
                                surface.dc_count
                            );
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    19 => {
                        let x_output = frame.arguments[1];
                        let y_output = frame.arguments[2];
                        if x_output == 0 || y_output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let (x, y) = crt
                            .ddraw
                            .overlay_positions
                            .get(&this)
                            .copied()
                            .unwrap_or((0, 0));
                        io.write_u32(x_output, x as u32)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(y_output, y as u32)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    20 => {
                        let output = frame.arguments[1];
                        if output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.palette == 0 {
                            return Ok(ProviderReturn::U32(DDERR_NOPALETTEATTACHED));
                        }
                        let count = io
                            .read_u32(surface.palette + 4)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(surface.palette + 4, count.saturating_add(1))
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(output, surface.palette)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    21 => {
                        let format_pointer = frame.arguments[1];
                        if format_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let size = io
                            .read_u32(format_pointer)
                            .map_err(DispatchError::GuestIo)?;
                        if size < 32 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let format = ddraw_pixel_format(surface.pixel_format);
                        for (index, value) in format.iter().enumerate() {
                            io.write_u32(format_pointer + 4 + index as u32 * 4, *value)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    22 => {
                        let description = frame.arguments[1];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 108 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        ddraw_write_desc_fields(
                            io,
                            description,
                            size,
                            DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PITCH | DDSD_PIXELFORMAT
                                | if surface.src_color_key.is_some() {DDSD_CKSRCBLT} else {0}
                                | if surface.dest_color_key.is_some() {DDSD_CKDESTBLT} else {0},
                            surface.height,
                            surface.width,
                            surface.pitch,
                            surface.pixel_format,
                            None,
                            surface.caps,
                            surface.caps2,
                        )?;
                        for (offset,key) in [(48,surface.dest_color_key),(64,surface.src_color_key)] {
                            if let Some(key)=key {
                                io.write_u32(description+offset,key).map_err(DispatchError::GuestIo)?;
                                io.write_u32(description+offset+4,key).map_err(DispatchError::GuestIo)?;
                            }
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    24 => match crt.ddraw.surfaces.get(&base) {
                        None => Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT)),
                        Some(surface) if surface.lost => Ok(ProviderReturn::U32(DDERR_SURFACELOST)),
                        Some(_) => Ok(ProviderReturn::U32(DD_OK)),
                    },
                    25 => {
                        let rect_pointer = frame.arguments[1];
                        let description = frame.arguments[2];
                        if description == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.locked {
                            return Ok(ProviderReturn::U32(DDERR_SURFACEBUSY));
                        }
                        let size = io.read_u32(description).map_err(DispatchError::GuestIo)?;
                        if size < 40 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let bytes_per_pixel = ddraw_bpp_bytes(surface.bpp)?;
                        let (left, top) = match ddraw_rect_bounds(io, rect_pointer)? {
                            Some((l, t, r, b)) => {
                                if l < 0
                                    || t < 0
                                    || r > surface.width as i32
                                    || b > surface.height as i32
                                    || r <= l
                                    || b <= t
                                {
                                    return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                                }
                                (l as u32, t as u32)
                            }
                            None => (0, 0),
                        };
                        let offset = top
                            .checked_mul(surface.pitch)
                            .and_then(|value| value.checked_add(left.checked_mul(bytes_per_pixel)?))
                            .ok_or_else(|| {
                                DispatchError::GuestIo("Lock surface offset overflow".into())
                            })?;
                        let pixels = surface.pixels.checked_add(offset).ok_or_else(|| {
                            DispatchError::GuestIo("Lock surface address overflow".into())
                        })?;
                        let flags = io
                            .read_u32(description + 4)
                            .map_err(DispatchError::GuestIo)?
                            | DDSD_PITCH
                            | DDSD_LPSURFACE
                            | DDSD_HEIGHT
                            | DDSD_WIDTH;
                        io.write_u32(description + 4, flags)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 8, surface.height)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 12, surface.width)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 16, surface.pitch)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(description + 36, pixels)
                            .map_err(DispatchError::GuestIo)?;
                        if std::env::var_os("RECOIL_UI_TRACE").is_some() && composition_trace_screen(&surface) {
                            static UI_LOCK_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_LOCK_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 512 {
                                let gen = crt.ddraw.primary_copies;
                                let parent = if frame.return_address == 0x4a8085 {
                                    frame.argument_base.checked_add(0x20).and_then(|a| io.read_u32(a).ok())
                                } else { None };
                                eprintln!("UI_SURFACE_LOCK gen={gen} caller={:#x} parent={parent:x?} surface={base:#x} size={}x{} pitch={} pixels={:#x}",frame.return_address,surface.width,surface.height,surface.pitch,surface.pixels);
                                composition_trace_surface(io,"UI_LOCK",gen,base,&surface,None);
                            }
                        }
                        surface.locked = true;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    26 => {
                        let hdc = frame.arguments[1];
                        let result = ddraw_surface_release_dc(crt, io, base, hdc)?;
                        if std::env::var_os("RECOIL_DDRAW_TRACE").is_some() {
                            let refs = crt
                                .ddraw
                                .surfaces
                                .get(&this)
                                .map(|surface| surface.dc_count)
                                .unwrap_or(0);
                            eprintln!(
                                "DDRAW_SURFACE_RELEASEDC surface={this:#010x} hdc={hdc:#010x} result={result:#010x} refs={refs}"
                            );
                        }
                        Ok(ProviderReturn::U32(result))
                    }
                    27 => {
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        surface.lost = false;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    28 => {
                        let clipper = frame.arguments[1];
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let old_clipper = crt.ddraw.surface_clippers.get(&base).copied();
                        if clipper != 0 && !crt.ddraw.clippers.contains_key(&clipper) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        if old_clipper == Some(clipper) && clipper != 0 {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if clipper == 0 {
                            crt.ddraw.surface_clippers.remove(&base);
                        } else {
                            ddraw_clipper_addref(io, clipper)?;
                            crt.ddraw.surface_clippers.insert(base, clipper);
                        }
                        if let Some(old_clipper) = old_clipper {
                            ddraw_clipper_release(crt, io, old_clipper)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    29 => {
                        let flags = frame.arguments[1];
                        let key_pointer = frame.arguments[2];
                        let key = if key_pointer == 0 { None } else {
                            Some(ddraw_read_single_color_key(io, key_pointer)?)
                        };
                        let key_flags =
                            DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY | DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY;
                        if flags & key_flags == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if flags & (DDCKEY_SRCBLT | DDCKEY_SRCOVERLAY) != 0 {
                            surface.src_color_key = key;
                        }
                        if flags & (DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY) != 0 {
                            surface.dest_color_key = key;
                        }
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    30 => {
                        let x = frame.arguments[1] as i32;
                        let y = frame.arguments[2] as i32;
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        crt.ddraw.overlay_positions.insert(base, (x, y));
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    31 => {
                        let palette = frame.arguments[1];
                        if palette != 0 && !crt.ddraw.palettes.contains_key(&palette) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let old = surface.palette;
                        if old == palette {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        if palette != 0 {
                            let count = io.read_u32(palette + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(palette + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                        }
                        surface.palette = palette;
                        crt.ddraw.surfaces.insert(base, surface);
                        if old != 0 {
                            ddraw_palette_release(crt, io, old)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    32 => {
                        let Some(mut surface) = crt.ddraw.surfaces.get(&base).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if std::env::var_os("RECOIL_UI_TRACE").is_some() && composition_trace_screen(&surface) {
                            static UI_LOCK_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                            if UI_LOCK_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed) < 512 {
                                let gen = crt.ddraw.primary_copies;
                                let parent = if frame.return_address == 0x4a80ce {
                                    frame.argument_base.checked_add(0xc).and_then(|a| io.read_u32(a).ok())
                                } else { None };
                                eprintln!("UI_SURFACE_UNLOCK gen={gen} caller={:#x} parent={parent:x?} surface={base:#x} size={}x{} pitch={} pixels={:#x}",frame.return_address,surface.width,surface.height,surface.pitch,surface.pixels);
                                composition_trace_surface(io,"UI_UNLOCK",gen,base,&surface,None);
                            }
                        }
                        surface.locked = false;
                        crt.ddraw.surfaces.insert(base, surface);
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    33 | 34 | 35 => {
                        if !crt.ddraw.surfaces.contains_key(&base) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        // Overlay composition is not used by the software GameZ
                        // path. Preserve a successful no-op for these legacy calls.
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    37 | 38 => {
                        if frame.arguments[1] != 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(surface) = crt.ddraw.surfaces.get(&base) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if surface.lost {
                            return Ok(ProviderReturn::U32(DDERR_SURFACELOST));
                        }
                        if surface.caps & DDSCAPS_SYSTEMMEMORY == 0 || surface.is_primary {
                            return Ok(ProviderReturn::U32(DD_OK));
                        }
                        // The software backing remains resident in guest RAM.
                        // Track nested locks which affect PageUnlock results.
                        let locks = &mut crt.ddraw.surface_page_locks;
                        if index == 37 {
                            let count = locks.entry(base).or_default();
                            let Some(next) = count.checked_add(1) else {
                                return Ok(ProviderReturn::U32(DDERR_CANTPAGELOCK));
                            };
                            *count = next;
                        } else {
                            let Some(count) = locks.get_mut(&base) else {
                                return Ok(ProviderReturn::U32(DDERR_NOTPAGELOCKED));
                            };
                            *count -= 1;
                            if *count == 0 {
                                locks.remove(&base);
                            }
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "unimplemented IDirectDrawSurface method #{index}"
                    ))),
                }
            }
            InternalProvider::DdrawPaletteMethod(index) => {
                let this = frame.arguments[0];
                match index {
                    0 => {
                        let riid_pointer = frame.arguments[1];
                        let output = frame.arguments[2];
                        if riid_pointer == 0 || output == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let riid = io
                            .read_bytes(riid_pointer, 16)
                            .map_err(DispatchError::GuestIo)?;
                        let iid_unknown: [u8; 16] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
                        let iid_palette: [u8; 16] = [
                            0x84, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ];
                        if !crt.ddraw.palettes.contains_key(&this) {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        }
                        if riid.as_slice() == iid_unknown.as_slice()
                            || riid.as_slice() == iid_palette.as_slice()
                        {
                            let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                            io.write_u32(this + 4, count.saturating_add(1))
                                .map_err(DispatchError::GuestIo)?;
                            io.write_u32(output, this).map_err(DispatchError::GuestIo)?;
                            Ok(ProviderReturn::U32(DD_OK))
                        } else {
                            Ok(ProviderReturn::U32(0x8000_4002))
                        }
                    }
                    1 => {
                        let count = io.read_u32(this + 4).map_err(DispatchError::GuestIo)?;
                        let next = count.saturating_add(1);
                        io.write_u32(this + 4, next)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(next))
                    }
                    2 => {
                        Ok(ProviderReturn::U32(ddraw_palette_release(crt, io, this)?))
                    }
                    3 => {
                        let output = frame.arguments[1];
                        let Some(palette) = crt.ddraw.palettes.get(&this).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        if output != 0 {
                            io.write_u32(output, palette.flags)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    4 => {
                        let base = frame.arguments[2] as usize;
                        let count = frame.arguments[3] as usize;
                        let entries_pointer = frame.arguments[4];
                        if entries_pointer == 0 || base.saturating_add(count) > 256 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let Some(palette) = crt.ddraw.palettes.get(&this).cloned() else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        let mut bytes = Vec::with_capacity(count * 4);
                        for entry in &palette.entries[base..base + count] {
                            bytes.extend_from_slice(&entry.to_le_bytes());
                        }
                        io.write_bytes(entries_pointer, &bytes)
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    5 => {
                        let entries_pointer = frame.arguments[3];
                        if entries_pointer == 0 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw = io
                            .read_bytes(entries_pointer, 256 * 4)
                            .map_err(DispatchError::GuestIo)?;
                        let entries: Vec<u32> = raw
                            .chunks_exact(4)
                            .map(|chunk| {
                                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                            })
                            .collect();
                        let Some(palette) = crt.ddraw.palettes.get_mut(&this) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        palette.entries = entries;
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    6 => {
                        let start = frame.arguments[2] as usize;
                        let count = frame.arguments[3] as usize;
                        let entries_pointer = frame.arguments[4];
                        if entries_pointer == 0 || start.saturating_add(count) > 256 {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDPARAMS));
                        }
                        let raw = io
                            .read_bytes(entries_pointer, count * 4)
                            .map_err(DispatchError::GuestIo)?;
                        let Some(palette) = crt.ddraw.palettes.get_mut(&this) else {
                            return Ok(ProviderReturn::U32(DDERR_INVALIDOBJECT));
                        };
                        for (index, chunk) in raw.chunks_exact(4).enumerate() {
                            palette.entries[start + index] =
                                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        }
                        Ok(ProviderReturn::U32(DD_OK))
                    }
                    _ => Err(DispatchError::GuestIo(format!(
                        "unimplemented IDirectDrawPalette method #{index}"
                    ))),
                }
            }
            InternalProvider::CrtAccess => {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(relative) = guest_relative_path(&path) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let exists = crt
                    .asset_root
                    .as_ref()
                    .is_some_and(|root| resolve_case_insensitive_path(root, &relative).exists());
                if exists {
                    Ok(ProviderReturn::U32(0))
                } else {
                    Ok(ProviderReturn::U32(u32::MAX))
                }
            }
            InternalProvider::KernelQueryPerformanceFrequency
            | InternalProvider::KernelQueryPerformanceCounter => {
                let output = frame.arguments[0];
                if output == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                #[cfg(feature = "interactive")]
                if crt.live.is_some()
                    && registration.implementation
                        == InternalProvider::KernelQueryPerformanceCounter
                {
                    let ticks = (crt.time_origin.elapsed().as_nanos() / 100) as u64;
                    io.write_bytes(output, &ticks.to_le_bytes())
                        .map_err(DispatchError::GuestIo)?;
                    return Ok(ProviderReturn::U32(1));
                }
                let value = if registration.implementation
                    == InternalProvider::KernelQueryPerformanceFrequency
                {
                    10_000_000u64
                } else {
                    crt.perf_counter = crt.perf_counter.wrapping_add(1000);
                    crt.perf_counter
                };
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&(value as u32).to_le_bytes());
                bytes.extend_from_slice(&((value >> 32) as u32).to_le_bytes());
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelGetThreadPriority => Ok(ProviderReturn::U32(0)),
            InternalProvider::KernelSetThreadPriority => Ok(ProviderReturn::U32(1)),
            InternalProvider::KernelGlobalMemoryStatus => {
                let output = frame.arguments[0];
                if output == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let values = [
                    32u32,
                    25,
                    128 * 1024 * 1024,
                    96 * 1024 * 1024,
                    256 * 1024 * 1024,
                    160 * 1024 * 1024,
                    0x7fff_0000,
                    0x6000_0000,
                ];
                let mut bytes = Vec::with_capacity(32);
                for value in values {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                io.write_bytes(output, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::Void)
            }
            InternalProvider::DsoundCreate => {
                #[cfg(feature="interactive")]
                let enabled=crt.live.is_some() && std::env::var_os("RECOIL_AUDIO").is_some();
                #[cfg(not(feature="interactive"))]
                let enabled=false;
                audio::result(crt.audio.create(io,&frame.arguments,enabled))
            }
            InternalProvider::DsoundMethod(index) => audio::result(crt.audio.device(io,index,&frame.arguments)),
            InternalProvider::DsoundBufferMethod(index) => audio::result(crt.audio.buffer(io,index,&frame.arguments)),
            InternalProvider::WinmmTimeGetTime | InternalProvider::KernelGetTickCount => Ok(
                ProviderReturn::U32(crt.time_origin.elapsed().as_millis() as u32),
            ),
            InternalProvider::WinmmAuxGetDevCapsA
            | InternalProvider::WinmmAuxGetVolume
            | InternalProvider::WinmmAuxSetVolume => Ok(ProviderReturn::U32(MMSYSERR_BADDEVICEID)),
            InternalProvider::WinmmAuxGetNumDevs => Ok(ProviderReturn::U32(0)),
            InternalProvider::WinmmMciSendCommandA => {
                let device = frame.arguments[0];
                let command = frame.arguments[1];
                if std::env::var_os("RECOIL_MCI_TRACE").is_some() {
                    eprintln!(
                        "MCI_UNAVAILABLE device={device:#010x} command={command:#06x} flags={:#010x}",
                        frame.arguments[2]
                    );
                }
                // The retail path uses MCI for optional CD-audio control. No
                // host MCI device is exposed; report the normal invalid-device
                // result so the guest's own error path can disable CD audio.
                Ok(ProviderReturn::U32(MCIERR_INVALID_DEVICE_ID))
            }
            InternalProvider::WinmmMciGetErrorStringA => {
                let error = frame.arguments[0];
                let output = frame.arguments[1];
                let capacity = frame.arguments[2] as usize;
                if output == 0 || capacity == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let message = match error {
                    MCIERR_INVALID_DEVICE_ID => b"Invalid device ID.".as_slice(),
                    MCIERR_DEVICE_NOT_INSTALLED => b"The device is not installed.".as_slice(),
                    _ => b"Multimedia device unavailable.".as_slice(),
                };
                let count = message.len().min(capacity.saturating_sub(1));
                io.write_bytes(output, &message[..count])
                    .map_err(DispatchError::GuestIo)?;
                io.write_bytes(
                    output.checked_add(count as u32).ok_or_else(|| {
                        DispatchError::GuestIo("MCI error string address overflow".into())
                    })?,
                    &[0],
                )
                .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::AvifilAviFileInit | InternalProvider::AvifilAviFileExit => {
                Ok(ProviderReturn::Void)
            }
            InternalProvider::AvifilAviStreamOpenFromFileA => {
                let output_stream = frame.arguments[0];
                let path_pointer = frame.arguments[1];
                let stream_type = frame.arguments[2];
                let stream_index = frame.arguments[3];
                let path = if path_pointer != 0 {
                    read_guest_string_raw(io, path_pointer)?
                } else {
                    String::new()
                };
                if output_stream != 0 {
                    io.write_u32(output_stream, 0)
                        .map_err(DispatchError::GuestIo)?;
                }
                let guest_module_path = crt
                    .module_file_names
                    .get(&crt.main_module_base)
                    .map(String::as_str);
                let resolved_path = crt
                    .asset_root
                    .as_ref()
                    .and_then(|root| resolve_avi_asset(root, &path, guest_module_path));
                let mut opened_handle = 0u32;
                let error = if output_stream == 0 {
                    AVIERR_BADPARAM
                } else if let Some(resolved_path) = resolved_path.as_ref() {
                    match std::fs::read(resolved_path) {
                        Err(_) => AVIERR_FILEOPEN,
                        Ok(bytes) => match crate::avi::OwnedAviFile::parse(bytes) {
                            Err(_) => AVIERR_BADFORMAT,
                            Ok(file) => match file.select_stream(
                                stream_type.to_le_bytes(),
                                stream_index,
                            ) {
                                None => AVIERR_BADPARAM,
                                Some(selected) => match crt.avi.open_stream(file, selected) {
                                    None => AVIERR_MEMORY,
                                    Some(handle) => {
                                        if let Err(error) = io.write_u32(output_stream, handle) {
                                            crt.avi.release_stream(handle);
                                            return Err(DispatchError::GuestIo(error));
                                        }
                                        opened_handle = handle;
                                        0
                                    }
                                },
                            },
                        },
                    }
                } else {
                    AVIERR_FILEOPEN
                };
                if std::env::var_os("RECOIL_AVI_TRACE").is_some() {
                    let stream_type_bytes = stream_type.to_le_bytes();
                    let fourcc = String::from_utf8_lossy(&stream_type_bytes);
                    eprintln!(
                        "AVI_STREAM_OPEN path={path:?} resolved={:?} type={fourcc:?} index={} mode={:#x} handle={:#x} result={error:#010x}",
                        resolved_path.as_ref().map(|resolved| resolved.display().to_string()),
                        stream_index,
                        frame.arguments[4],
                        opened_handle,
                    );
                }
                // The retail AVI controller checks for a null stream on any
                // failed open and leaves its playback-active flag clear. This
                // allows its own null-controller fallback path to run; it is
                // preferable to trapping on an absent host codec or inventing
                // decoded frames.
                Ok(ProviderReturn::U32(error))
            }
            InternalProvider::AvifilAviStreamRelease => {
                let references = crt.avi.release_stream(frame.arguments[0]);
                Ok(ProviderReturn::U32(references))
            }
            InternalProvider::AvifilAviStreamInfoA => {
                let stream_handle = frame.arguments[0];
                let output = frame.arguments[1];
                let output_size = frame.arguments[2] as i32;
                let Some(info) = crt
                    .avi
                    .stream(stream_handle)
                    .and_then(crate::avi::AviStreamHandle::info_a_bytes)
                else {
                    return Ok(ProviderReturn::U32(AVIERR_BADHANDLE));
                };
                if output == 0 {
                    return Ok(ProviderReturn::U32(AVIERR_BADPARAM));
                }
                if output_size < crate::avi::AVISTREAMINFOA_LEN as i32 {
                    return Ok(ProviderReturn::U32(AVIERR_BADSIZE));
                }
                io.write_bytes(output, &info)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::MsvfwICClose => Ok(ProviderReturn::U32(0)),
            InternalProvider::AvifilAviStreamReadFormat
            | InternalProvider::AvifilAviStreamRead => Ok(ProviderReturn::U32(AVIERR_UNSUPPORTED)),
            InternalProvider::MsvfwICSendMessage | InternalProvider::MsvfwICDecompress => {
                Ok(ProviderReturn::U32(ICERR_UNSUPPORTED))
            }
            InternalProvider::AvifilAviStreamLength => Ok(ProviderReturn::U32(u32::MAX)),
            InternalProvider::MsvfwICLocate => Ok(ProviderReturn::U32(0)),
            InternalProvider::CrtSplitpath => {
                let path_pointer = frame.arguments[0];
                let drive_out = frame.arguments[1];
                let dir_out = frame.arguments[2];
                let name_out = frame.arguments[3];
                let ext_out = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::Void);
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let bytes = path.as_bytes();
                let mut cursor = 0usize;
                let mut drive = &b""[..];
                if bytes.len() >= 2 && bytes[1] == b':' {
                    drive = &bytes[..2];
                    cursor = 2;
                }
                let rest = &bytes[cursor..];
                let last_slash = rest
                    .iter()
                    .rposition(|byte| *byte == b'\\' || *byte == b'/');
                let (dir, file_part) = match last_slash {
                    Some(index) => (&rest[..index + 1], &rest[index + 1..]),
                    None => (&b""[..], rest),
                };
                let last_dot = file_part.iter().rposition(|byte| *byte == b'.');
                let (name, ext) = match last_dot {
                    Some(index) if index != 0 => (&file_part[..index], &file_part[index..]),
                    _ => (file_part, &b""[..]),
                };
                for (pointer, part) in [
                    (drive_out, drive),
                    (dir_out, dir),
                    (name_out, name),
                    (ext_out, ext),
                ] {
                    if pointer != 0 {
                        let mut out = part.to_vec();
                        out.push(0);
                        io.write_bytes(pointer, &out)
                            .map_err(DispatchError::GuestIo)?;
                    }
                }
                Ok(ProviderReturn::Void)
            }
            InternalProvider::KernelCreateDirectoryA => {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    crt.last_error = 123;
                    return Ok(ProviderReturn::U32(0));
                }
                if frame.arguments[1] != 0 {
                    return Err(DispatchError::GuestIo(
                        "CreateDirectoryA security attributes are unsupported".into(),
                    ));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let Some(host_path) = (!path.is_empty()).then(|| map_guest_path(&path)).flatten()
                else {
                    crt.last_error = 123;
                    return Ok(ProviderReturn::U32(0));
                };
                let result = if guest_file_attributes(&path, crt.asset_root.as_deref()) != u32::MAX
                {
                    Err(183)
                } else {
                    create_guest_directory(&host_path)
                };
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!("KERNEL_CREATE_DIRECTORY path={path:?} result={result:?}");
                }
                if let Err(code) = result {
                    crt.last_error = code;
                    return Ok(ProviderReturn::U32(0));
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelCreateFileA => {
                let path_pointer = frame.arguments[0];
                let desired = frame.arguments[1];
                let disposition = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                // The retail CRT uses CREATE_NEW with DELETE access for tmpfile().
                // Keep temporary files in the writable overlay and never unlink retail assets.
                let delete_on_close = frame.arguments[5] & 0x0400_0000 != 0;
                let root = std::env::var("RECOIL_RUNTIME_FS")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                if delete_on_close && (disposition != 1 || desired & 0x0001_0000 == 0) {
                    crt.last_error = 5;
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                match open_create_file_in_root(&path, desired, disposition, crt.asset_root.as_deref(), &root)? {
                    Some(file) => {
                        // POSIX unlink keeps the open descriptor usable and also cleans up on abort.
                        if delete_on_close {
                            if std::fs::remove_file(&file.path).is_err() {
                                crt.last_error = 5;
                                return Ok(ProviderReturn::U32(u32::MAX));
                            }
                        }
                        crt.last_error = 0;
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "KERNEL_CREATE_FILE path={path:?} desired={desired:#010x} disposition={disposition} resolved={}",
                                file.path.display()
                            );
                        }
                        let handle = crt.next_object_handle;
                        crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                        crt.file_handles.insert(handle, file);
                        Ok(ProviderReturn::U32(handle))
                    }
                    None => {
                        let collision = disposition == 1 && guest_relative_path(&path).is_some_and(|relative| {
                            resolve_case_insensitive_path(&root, &relative).exists()
                                || crt.asset_root.as_deref().is_some_and(|asset| resolve_case_insensitive_path(asset, &relative).exists())
                        });
                        crt.last_error = if collision { 80 } else { 2 };
                        if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                            eprintln!(
                                "KERNEL_CREATE_FILE_MISSING path={path:?} desired={desired:#010x} disposition={disposition}"
                            );
                        }
                        Ok(ProviderReturn::U32(u32::MAX))
                    }
                }
            }
            InternalProvider::KernelReadFile => {
                let handle = frame.arguments[0];
                let buffer = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let bytes_read_out = frame.arguments[3];
                if count > 64 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("ReadFile size too large".into()));
                }
                let mut data = vec![0u8; count];
                let read = match crt.file_handles.get_mut(&handle) {
                    Some(file) if file.readable => match file.file.read(&mut data) {
                        Ok(read) => read,
                        Err(error) => {
                            file.error = true;
                            return Err(DispatchError::GuestIo(format!(
                                "ReadFile failed: {error}"
                            )));
                        }
                    },
                    Some(file) => {
                        file.error = true;
                        0
                    }
                    None => return Ok(ProviderReturn::U32(0)),
                };
                if read == 0 {
                    if let Some(file) = crt.file_handles.get_mut(&handle) {
                        file.eof = true;
                    }
                }
                io.write_bytes(buffer, &data[..read])
                    .map_err(DispatchError::GuestIo)?;
                if bytes_read_out != 0 {
                    io.write_u32(bytes_read_out, read as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelWriteFile => {
                let handle = frame.arguments[0];
                let buffer = frame.arguments[1];
                let count = frame.arguments[2] as usize;
                let bytes_written_out = frame.arguments[3];
                if count > 64 * 1024 * 1024 {
                    return Err(DispatchError::GuestIo("WriteFile size too large".into()));
                }
                let data = io
                    .read_bytes(buffer, count)
                    .map_err(DispatchError::GuestIo)?;
                let written = match crt.file_handles.get_mut(&handle) {
                    Some(file) if file.writable => match file.file.write(&data) {
                        Ok(written) => written,
                        Err(error) => {
                            file.error = true;
                            return Err(DispatchError::GuestIo(format!(
                                "WriteFile failed: {error}"
                            )));
                        }
                    },
                    Some(file) => {
                        file.error = true;
                        crt.last_error = 5; // ERROR_ACCESS_DENIED
                        return Ok(ProviderReturn::U32(0));
                    }
                    None if crt.std_handles.contains(&handle) => data.len(),
                    None => {
                        crt.last_error = 6; // ERROR_INVALID_HANDLE
                        return Ok(ProviderReturn::U32(0));
                    }
                };
                if bytes_written_out != 0 {
                    io.write_u32(bytes_written_out, written as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelCloseHandle => {
                let handle = frame.arguments[0];
                if crt.thread_handles.remove(&handle).is_some() {
                    return Ok(ProviderReturn::U32(1));
                }
                if let Some(mut file) = crt.file_handles.remove(&handle) {
                    let _ = file.file.flush();
                    Ok(ProviderReturn::U32(1))
                } else {
                    Ok(ProviderReturn::U32(1))
                }
            }
            InternalProvider::KernelSetFilePointer => {
                let handle = frame.arguments[0];
                let low = frame.arguments[1] as i32 as i64;
                let high_pointer = frame.arguments[2];
                let method = frame.arguments[3];
                let distance = if high_pointer != 0 {
                    let high = io_u32(io, high_pointer)? as i32 as i64;
                    (high << 32) | (low as u32 as i64)
                } else {
                    low
                };
                let Some(file) = crt.file_handles.get_mut(&handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let from = match method {
                    0 => SeekFrom::Start(distance.max(0) as u64),
                    1 => SeekFrom::Current(distance),
                    2 => SeekFrom::End(distance),
                    _ => return Ok(ProviderReturn::U32(u32::MAX)),
                };
                match file.file.seek(from) {
                    Ok(position) => {
                        if high_pointer != 0 {
                            io.write_u32(high_pointer, (position >> 32) as u32)
                                .map_err(DispatchError::GuestIo)?;
                        }
                        Ok(ProviderReturn::U32(position as u32))
                    }
                    Err(_) => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::KernelGetFileSize => {
                let handle = frame.arguments[0];
                let high_pointer = frame.arguments[1];
                let Some(file) = crt.file_handles.get(&handle) else {
                    return Ok(ProviderReturn::U32(u32::MAX));
                };
                let length = file
                    .file
                    .metadata()
                    .map(|metadata| metadata.len())
                    .unwrap_or(0);
                if high_pointer != 0 {
                    io.write_u32(high_pointer, (length >> 32) as u32)
                        .map_err(DispatchError::GuestIo)?;
                }
                Ok(ProviderReturn::U32(length as u32))
            }
            InternalProvider::KernelFindFirstFileA => {
                let path_pointer = frame.arguments[0];
                let data_pointer = frame.arguments[1];
                if path_pointer == 0 || data_pointer == 0 {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let entries = find_first_entries(&path, crt.asset_root.as_deref());
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!(
                        "KERNEL_FIND_FIRST_FILE path={path:?} matches={}",
                        entries.len()
                    );
                }
                if entries.is_empty() {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                write_find_data(io, data_pointer, &entries[0])?;
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                crt.find_handles
                    .insert(handle, FindSearch { entries, index: 1 });
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::KernelFindNextFileA => {
                let handle = frame.arguments[0];
                let data_pointer = frame.arguments[1];
                if data_pointer == 0 {
                    crt.last_error = 2;
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(search) = crt.find_handles.get_mut(&handle) else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    return Ok(ProviderReturn::U32(0));
                };
                if search.index >= search.entries.len() {
                    crt.last_error = 18; // ERROR_NO_MORE_FILES
                    return Ok(ProviderReturn::U32(0));
                }
                let entry = search.entries[search.index].clone();
                search.index += 1;
                write_find_data(io, data_pointer, &entry)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::KernelFindClose => {
                let handle = frame.arguments[0];
                if crt.find_handles.remove(&handle).is_some() {
                    Ok(ProviderReturn::U32(1))
                } else {
                    crt.last_error = 6; // ERROR_INVALID_HANDLE
                    Ok(ProviderReturn::U32(0))
                }
            }
            InternalProvider::KernelGetFileAttributesA => {
                let path_pointer = frame.arguments[0];
                if path_pointer == 0 {
                    crt.last_error = 123; // ERROR_INVALID_NAME
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let attributes = guest_file_attributes(&path, crt.asset_root.as_deref());
                if std::env::var_os("RECOIL_FILE_TRACE").is_some() {
                    eprintln!("KERNEL_GET_FILE_ATTRIBUTES path={path:?} result={attributes:#010x}");
                }
                if attributes == u32::MAX {
                    crt.last_error = 2; // ERROR_FILE_NOT_FOUND
                }
                Ok(ProviderReturn::U32(attributes))
            }
            InternalProvider::CrtStricmp => {
                let mut left = frame.arguments[0];
                let mut right = frame.arguments[1];
                loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0]
                        .to_ascii_lowercase();
                    if a != b || a == 0 {
                        let result = i32::from(a) - i32::from(b);
                        return Ok(ProviderReturn::U32(result as u32));
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_stricmp overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("_stricmp overflow".into()))?;
                }
            }
            InternalProvider::AdvapiGetUserNameA => {
                let buffer = frame.arguments[0];
                let size_pointer = frame.arguments[1];
                if size_pointer == 0 {
                    crt.last_error = 87;
                    return Ok(ProviderReturn::U32(0));
                }
                let capacity = io_u32(io, size_pointer)? as usize;
                let name = b"Recoil";
                let required = name.len() + 1;
                if buffer == 0 || capacity < required {
                    io.write_u32(size_pointer, required as u32)
                        .map_err(DispatchError::GuestIo)?;
                    crt.last_error = 122; // ERROR_INSUFFICIENT_BUFFER
                    return Ok(ProviderReturn::U32(0));
                }
                let mut bytes = name.to_vec();
                bytes.push(0);
                io.write_bytes(buffer, &bytes)
                    .map_err(DispatchError::GuestIo)?;
                io.write_u32(size_pointer, required as u32)
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserPeekMessageA | InternalProvider::UserGetMessageA => {
                let message_pointer = frame.arguments[0];
                let hwnd_filter = frame.arguments[1];
                let minimum = frame.arguments[2];
                let maximum = frame.arguments[3];
                let is_peek = registration.implementation == InternalProvider::UserPeekMessageA;
                let removing = if is_peek {
                    frame.arguments[4] & 1 != 0
                } else {
                    true
                };
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                seed_synthetic_messages(crt);
                if crt.message_queue.is_empty()
                    && crt.synthetic_messages_sent
                    && !crt.synthetic_input_sent
                {
                    if let Ok(kind) = std::env::var("RECOIL_INJECT_INPUT") {
                        crt.synthetic_input_sent = true;
                        let hwnd = crt.focused_window;
                        let key = |crt: &mut CrtState, message: u32, wparam: u32, lparam: u32| {
                            crt.message_time = crt.message_time.wrapping_add(1);
                            crt.message_queue.push_back(GuestMessage {
                                hwnd,
                                message,
                                wparam,
                                lparam,
                                time: crt.message_time,
                                pt_x: 0,
                                pt_y: 0,
                            });
                        };
                        match kind.as_str() {
                            "space" => {
                                key(crt, 0x0100, 0x20, 0x0039_0001);
                                key(crt, 0x0101, 0x20, 0xc039_0001);
                            }
                            "enter" => {
                                key(crt, 0x0100, 0x0d, 0x001c_0001);
                                key(crt, 0x0101, 0x0d, 0xc01c_0001);
                            }
                            "esc" => {
                                key(crt, 0x0100, 0x1b, 0x0001_0001);
                                key(crt, 0x0101, 0x1b, 0xc001_0001);
                            }
                            "mouse" => {
                                key(crt, 0x0200, 0, (240 << 16) | 320);
                                key(crt, 0x0201, 1, (240 << 16) | 320);
                                key(crt, 0x0202, 0, (240 << 16) | 320);
                            }
                            _ => {}
                        }
                    }
                }
                if crt.message_queue.is_empty() && crt.synthetic_messages_sent {
                    enqueue_next_injected_command(crt, io)?;
                }
                #[cfg(feature = "interactive")]
                let use_headless_timers = crt.live.is_none();
                #[cfg(not(feature = "interactive"))]
                let use_headless_timers = true;
                if use_headless_timers && crt.message_queue.is_empty() && !crt.timers.is_empty() {
                    let id = *crt.timers.keys().next().unwrap();
                    let hwnd = crt.window_proc.keys().next().copied().unwrap_or(0);
                    crt.timer_message_count = crt.timer_message_count.wrapping_add(1);
                    push_guest_message(crt, hwnd, 0x0113, id, 0);
                }
                let all = minimum == 0 && maximum == 0;
                let index = crt.message_queue.iter().position(|message| {
                    (hwnd_filter == 0 || message.hwnd == hwnd_filter)
                        && (all || (message.message >= minimum && message.message <= maximum))
                });
                let Some(index) = index else {
                    if !is_peek {
                        #[cfg(feature = "interactive")]
                        if crt.live.is_some() {
                            return Err(DispatchError::GuestIo(
                                "GetMessageA blocked on an empty message queue".into(),
                            ));
                        }
                        let reason = if crt.message_queue.is_empty() {
                            "GetMessageA blocked on an empty message queue"
                        } else {
                            "GetMessageA found no message matching the requested filter"
                        };
                        return Err(DispatchError::GuestIo(reason.into()));
                    }
                    return Ok(ProviderReturn::U32(0));
                };
                let message = if removing {
                    crt.message_queue.remove(index).unwrap()
                } else {
                    crt.message_queue[index].clone()
                };
                guest_message_pointer_write(io, message_pointer, &message)?;
                crt.last_message_pos = (message.pt_x, message.pt_y);
                crt.last_message_time = message.time;
                // Win32 GetMessage returns zero for WM_QUIT, nonzero for all
                // ordinary messages. The quit record is still removed and
                // copied to the caller's MSG structure.
                Ok(ProviderReturn::U32(u32::from(
                    is_peek || message.message != 0x0012,
                )))
            }
            InternalProvider::UserTranslateMessage => {
                let message_pointer = frame.arguments[0];
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let (hwnd, message, wparam, lparam) = guest_message_read(io, message_pointer)?;
                // This headless profile has no keyboard-layout/IME service.
                // Translate the ASCII-compatible virtual-key subset only;
                // non-printable keys and non-keydown messages are left alone.
                if !matches!(message, 0x0100 | 0x0104) {
                    return Ok(ProviderReturn::U32(0));
                }
                let character = match wparam {
                    0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a => wparam,
                    0x20 => 0x20,
                    0x08 => 0x08,
                    0x09 => 0x09,
                    0x0d => 0x0d,
                    0x1b => 0x1b,
                    _ => return Ok(ProviderReturn::U32(0)),
                };
                push_guest_message(crt, hwnd, 0x0102, character, lparam);
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserDispatchMessageA => {
                let message_pointer = frame.arguments[0];
                if message_pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let (hwnd, message, wparam, lparam) = guest_message_read(io, message_pointer)?;
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&proc_address) = crt.window_proc.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if window_trace_enabled() {
                    eprintln!(
                        "WINDOW_DISPATCH hwnd={hwnd:#010x} msg={message:#06x} wparam={wparam:#010x} lparam={lparam:#010x} wndproc={proc_address:#010x}"
                    );
                }
                if (0x7ffe_0000..0x7fff_0000).contains(&proc_address) {
                    return Err(DispatchError::GuestIo(format!(
                        "DispatchMessageA window procedure {proc_address:#010x} is synthetic"
                    )));
                }
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: proc_address,
                        arguments: vec![hwnd, message, wparam, lparam],
                    }],
                    final_eax: None,
                })
            }
            InternalProvider::UserSendMessageA => {
                let hwnd = frame.arguments[0];
                let message = frame.arguments[1];
                let wparam = frame.arguments[2];
                let lparam = frame.arguments[3];
                if hwnd == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let Some(&proc_address) = crt.window_proc.get(&hwnd) else {
                    return Ok(ProviderReturn::U32(0));
                };
                if (0x7ffe_0000..0x7fff_0000).contains(&proc_address) {
                    return Err(DispatchError::GuestIo(format!(
                        "SendMessageA window procedure {proc_address:#010x} is synthetic"
                    )));
                }
                Ok(ProviderReturn::GuestCallSequence {
                    calls: vec![GuestCall {
                        target: proc_address,
                        arguments: vec![hwnd, message, wparam, lparam],
                    }],
                    final_eax: None,
                })
            }
            InternalProvider::UserPostQuitMessage => {
                let code = frame.arguments[0];
                crt.quit_posted = true;
                push_guest_message(crt, 0, 0x0012, code, 0);
                Ok(ProviderReturn::Void)
            }
            InternalProvider::UserWaitMessage => {
                #[cfg(feature = "interactive")]
                if crt.live.is_some() && !crt.message_queue.is_empty() {
                    return Ok(ProviderReturn::U32(1));
                }
                Err(DispatchError::GuestIo(
                    "WaitMessage cannot block: no asynchronous event source in the headless runtime".into(),
                ))
            }
            InternalProvider::UserGetMessagePos => {
                let x = (crt.last_message_pos.0 as u32) & 0xffff;
                let y = (crt.last_message_pos.1 as u32) & 0xffff;
                Ok(ProviderReturn::U32((y << 16) | x))
            }
            InternalProvider::UserGetMessageTime => Ok(ProviderReturn::U32(crt.last_message_time)),
            InternalProvider::UserInvalidateRect => {
                let hwnd = frame.arguments[0];
                if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                let has_paint = crt
                    .message_queue
                    .iter()
                    .any(|message| message.hwnd == hwnd && message.message == 0x000f);
                if !has_paint {
                    push_guest_message(crt, hwnd, 0x000f, 0, 0);
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserSetTimer => {
                let id = frame.arguments[1];
                let elapse = frame.arguments[2];
                let callback = frame.arguments[3];
                if callback != 0 {
                    return Err(DispatchError::GuestIo(
                        "SetTimer timer callbacks are not supported".into(),
                    ));
                }
                let id = if id == 0 {
                    crt.timers
                        .keys()
                        .next_back()
                        .copied()
                        .unwrap_or(0)
                        .wrapping_add(1)
                        .max(1)
                } else {
                    id
                };
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    let interval = std::time::Duration::from_millis(u64::from(elapse.max(10)));
                    live.timers.insert(
                        (frame.arguments[0], id),
                        (std::time::Instant::now() + interval, interval),
                    );
                }
                crt.timers.insert(id, elapse);
                Ok(ProviderReturn::U32(id))
            }
            InternalProvider::UserKillTimer => {
                let id = frame.arguments[1];
                #[cfg(feature = "interactive")]
                if let Some(live) = crt.live.as_mut() {
                    return Ok(ProviderReturn::U32(u32::from(
                        live.timers.remove(&(frame.arguments[0], id)).is_some(),
                    )));
                }
                Ok(ProviderReturn::U32(u32::from(
                    crt.timers.remove(&id).is_some(),
                )))
            }
            InternalProvider::UnimplementedTrap => {
                Err(DispatchError::UnimplementedProvider(identity.clone()))
            }
            InternalProvider::NativeGuest => Err(DispatchError::GuestIo(
                "native guest provider cannot run through host invocation".into(),
            )),
        }
    }
}

/// Registers the observed bootstrap CRT functions and one imported data symbol.
/// Function addresses are synthetic guest trampolines; the data address is guest RAM.
pub fn register_bootstrap_crt(registry: &mut GuestCallRegistry) -> Result<(), String> {
    // _purecall is deliberately fail-closed. Returning from it would turn a
    // real pure-virtual dispatch failure into false application progress.
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_purecall".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_040c),
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::CrtPurecall,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__set_app_type".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0000),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__fmode".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0004),
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::CrtGetFmode,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__commode".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0008),
            convention: CallingConvention::Cdecl { argument_count: 0 },
            implementation: InternalProvider::CrtGetCommode,
        },
    )?;
    registry.register_data(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_adjust_fdiv".into())),
        CRT_ADJUST_FDIV_GUEST_ADDRESS,
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__setusermatherr".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_000c),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetUserMathErr,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_controlfp".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0010),
            convention: CallingConvention::Cdecl { argument_count: 2 },
            implementation: InternalProvider::CrtControlFp,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_initterm".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0014),
            convention: CallingConvention::Cdecl { argument_count: 2 },
            implementation: InternalProvider::CrtInitTerm,
        },
    )?;
    registry.register_data(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_acmdln".into())),
        CRT_ACMDLN_GUEST_ADDRESS,
    )?;
    registry.register_data(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_iob".into())),
        CRT_IOB_GUEST_ADDRESS,
    )?;
    registry.register_internal(
        ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__getmainargs".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0018),
            convention: CallingConvention::Cdecl { argument_count: 5 },
            implementation: InternalProvider::CrtGetMainArgs,
        },
    )?;
    for (name, address, arguments, implementation) in [
        (
            "memset",
            0x7ffe_0060u32,
            3usize,
            InternalProvider::CrtMemset,
        ),
        (
            "memcpy",
            0x7ffe_0064u32,
            3usize,
            InternalProvider::CrtMemcpy,
        ),
        (
            "memmove",
            0x7ffe_0068u32,
            3usize,
            InternalProvider::CrtMemmove,
        ),
        (
            "memcmp",
            0x7ffe_006cu32,
            3usize,
            InternalProvider::CrtMemcmp,
        ),
        (
            "strlen",
            0x7ffe_0070u32,
            1usize,
            InternalProvider::CrtStrlen,
        ),
        (
            "strcpy",
            0x7ffe_0074u32,
            2usize,
            InternalProvider::CrtStrcpy,
        ),
        (
            "strcmp",
            0x7ffe_0078u32,
            2usize,
            InternalProvider::CrtStrcmp,
        ),
        (
            "_EH_prolog",
            0x7ffe_007cu32,
            0usize,
            InternalProvider::CrtEhProlog,
        ),
        (
            "_setmbcp",
            0x7ffe_00c0u32,
            1usize,
            InternalProvider::CrtSetMbCp,
        ),
        (
            "_onexit",
            0x7ffe_00c4u32,
            1usize,
            InternalProvider::CrtOnexit,
        ),
        (
            "__dllonexit",
            0x7ffe_03f4u32,
            3usize,
            InternalProvider::CrtDllonexit,
        ),
        (
            "malloc",
            0x7ffe_00d4u32,
            1usize,
            InternalProvider::CrtMalloc,
        ),
        (
            "calloc",
            0x7ffe_00d8u32,
            2usize,
            InternalProvider::CrtCalloc,
        ),
        (
            "realloc",
            0x7ffe_00dcu32,
            2usize,
            InternalProvider::CrtRealloc,
        ),
        ("free", 0x7ffe_00e0u32, 1usize, InternalProvider::CrtFree),
        ("_msize", 0x7ffe_00e4u32, 1usize, InternalProvider::CrtMsize),
        (
            "_strdup",
            0x7ffe_0124u32,
            1usize,
            InternalProvider::CrtStrdup,
        ),
        (
            "_mbsrchr",
            0x7ffe_015cu32,
            2usize,
            InternalProvider::CrtMbsRchr,
        ),
        (
            "_mbschr",
            0x7ffe_0160u32,
            2usize,
            InternalProvider::CrtMbsChr,
        ),
        (
            "strrchr",
            0x7ffe_0164u32,
            2usize,
            InternalProvider::CrtStrRchr,
        ),
        (
            "strchr",
            0x7ffe_0168u32,
            2usize,
            InternalProvider::CrtStrChr,
        ),
        (
            "_mbsinc",
            0x7ffe_016cu32,
            1usize,
            InternalProvider::CrtMbsInc,
        ),
        (
            "freopen",
            0x7ffe_020cu32,
            3usize,
            InternalProvider::CrtFreopen,
        ),
        ("fopen", 0x7ffe_0210u32, 2usize, InternalProvider::CrtFopen),
        (
            "fclose",
            0x7ffe_0214u32,
            1usize,
            InternalProvider::CrtFclose,
        ),
        (
            "fwrite",
            0x7ffe_0218u32,
            4usize,
            InternalProvider::CrtFwrite,
        ),
        ("fread", 0x7ffe_021cu32, 4usize, InternalProvider::CrtFread),
        ("fgets", 0x7ffe_0220u32, 3usize, InternalProvider::CrtFgets),
        ("fputs", 0x7ffe_0224u32, 2usize, InternalProvider::CrtFputs),
        (
            "fflush",
            0x7ffe_0228u32,
            1usize,
            InternalProvider::CrtFflush,
        ),
        (
            "fprintf",
            0x7ffe_0230u32,
            2usize,
            InternalProvider::CrtFprintf,
        ),
        (
            "printf",
            0x7ffe_0234u32,
            1usize,
            InternalProvider::CrtPrintf,
        ),
        (
            "strncpy",
            0x7ffe_023cu32,
            3usize,
            InternalProvider::CrtStrncpy,
        ),
        (
            "sprintf",
            0x7ffe_024cu32,
            2usize,
            InternalProvider::CrtSprintf,
        ),
        (
            "strncat",
            0x7ffe_0240u32,
            3usize,
            InternalProvider::CrtStrncat,
        ),
        (
            "_strnicmp",
            0x7ffe_0244u32,
            3usize,
            InternalProvider::CrtStrnicmp,
        ),
        (
            "strtok",
            0x7ffe_0270u32,
            2usize,
            InternalProvider::CrtStrtok,
        ),
        (
            "strncmp",
            0x7ffe_0274u32,
            3usize,
            InternalProvider::CrtStrncmp,
        ),
        ("atoi", 0x7ffe_0288u32, 1usize, InternalProvider::CrtAtoi),
        ("atol", 0x7ffe_028cu32, 1usize, InternalProvider::CrtAtoi),
        (
            "_ismbcdigit",
            0x7ffe_0290u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Digit),
        ),
        (
            "_ismbcspace",
            0x7ffe_0294u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Space),
        ),
        (
            "_ismbcalpha",
            0x7ffe_0298u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Alpha),
        ),
        (
            "_ismbcupper",
            0x7ffe_029cu32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Upper),
        ),
        (
            "_ismbclower",
            0x7ffe_02a0u32,
            1usize,
            InternalProvider::CrtCtype(CtypeKind::Lower),
        ),
        (
            "vsprintf",
            0x7ffe_02a4u32,
            3usize,
            InternalProvider::CrtVsprintf,
        ),
        ("_stat", 0x7ffe_0378u32, 2usize, InternalProvider::CrtStat),
        (
            "_access",
            0x7ffe_0388u32,
            2usize,
            InternalProvider::CrtAccess,
        ),
        (
            "_stricmp",
            0x7ffe_03bcu32,
            2usize,
            InternalProvider::CrtStricmp,
        ),
        (
            "_splitpath",
            0x7ffe_03a4u32,
            5usize,
            InternalProvider::CrtSplitpath,
        ),
    ] {
        registry.register_internal(
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    let ctype_providers = [
        ("isprint", 0x7ffe_00e8u32, CtypeKind::Print),
        ("iscntrl", 0x7ffe_00ecu32, CtypeKind::Cntrl),
        ("isspace", 0x7ffe_00f0u32, CtypeKind::Space),
        ("isblank", 0x7ffe_00f4u32, CtypeKind::Blank),
        ("isgraph", 0x7ffe_00f8u32, CtypeKind::Graph),
        ("isalnum", 0x7ffe_00fcu32, CtypeKind::Alnum),
        ("isalpha", 0x7ffe_0100u32, CtypeKind::Alpha),
        ("isdigit", 0x7ffe_0104u32, CtypeKind::Digit),
        ("isxdigit", 0x7ffe_0108u32, CtypeKind::Xdigit),
        ("islower", 0x7ffe_010cu32, CtypeKind::Lower),
        ("isupper", 0x7ffe_0110u32, CtypeKind::Upper),
        ("ispunct", 0x7ffe_0114u32, CtypeKind::Punct),
        ("isascii", 0x7ffe_0118u32, CtypeKind::Ascii),
        ("tolower", 0x7ffe_011cu32, CtypeKind::ToLower),
        ("toupper", 0x7ffe_0120u32, CtypeKind::ToUpper),
    ];
    for (name, address, kind) in ctype_providers {
        registry.register_internal(
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Cdecl { argument_count: 1 },
                implementation: InternalProvider::CrtCtype(kind),
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_user32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("wsprintfA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0438),
            convention: CallingConvention::Cdecl { argument_count: 2 },
            implementation: InternalProvider::UserWsprintfA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetCursorPos".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0134),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::UserGetCursorPos,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetCursorPos".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_08fc),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::UserSetCursorPos,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("LoadStringA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0184),
            convention: CallingConvention::Stdcall { argument_count: 4 },
            implementation: InternalProvider::UserLoadStringA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetWindowsHookExA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0190),
            convention: CallingConvention::Stdcall { argument_count: 4 },
            implementation: InternalProvider::UserSetWindowsHookExA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("UnhookWindowsHookEx".into()),
        ),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0194),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::UserUnhookWindowsHookEx,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("FindWindowA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0198),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::UserFindWindowA,
        },
    )?;
    for (name, address, arguments, implementation) in [
        (
            "LoadIconA",
            0x7ffe_019cu32,
            2usize,
            InternalProvider::UserLoadIconA,
        ),
        (
            "LoadCursorA",
            0x7ffe_01a0u32,
            2usize,
            InternalProvider::UserLoadCursorA,
        ),
        (
            "GetSystemMetrics",
            0x7ffe_01a4u32,
            1usize,
            InternalProvider::UserGetSystemMetrics,
        ),
        (
            "RegisterWindowMessageA",
            0x7ffe_0414u32,
            1usize,
            InternalProvider::UserRegisterWindowMessageA,
        ),
        (
            "GetSysColor",
            0x7ffe_0418u32,
            1usize,
            InternalProvider::UserGetSysColor,
        ),
        (
            "GetSysColorBrush",
            0x7ffe_041cu32,
            1usize,
            InternalProvider::UserGetSysColorBrush,
        ),
        (
            "RegisterClipboardFormatA",
            0x7ffe_0420u32,
            1usize,
            InternalProvider::UserRegisterClipboardFormatA,
        ),
        (
            "GetClassInfoA",
            0x7ffe_01e0u32,
            3usize,
            InternalProvider::UserGetClassInfoA,
        ),
        (
            "GetClassInfoExA",
            0x7ffe_01e4u32,
            3usize,
            InternalProvider::UserGetClassInfoA,
        ),
        (
            "CreateWindowExA",
            0x7ffe_0250u32,
            12usize,
            InternalProvider::UserCreateWindowExA,
        ),
        (
            "DefWindowProcA",
            0x7ffe_0254u32,
            4usize,
            InternalProvider::UserDefWindowProcA,
        ),
        (
            "GetParent",
            0x7ffe_0258u32,
            1usize,
            InternalProvider::UserGetParent,
        ),
        (
            "SetWindowLongA",
            0x7ffe_025cu32,
            3usize,
            InternalProvider::UserSetWindowLongA,
        ),
        (
            "GetWindowLongA",
            0x7ffe_0260u32,
            2usize,
            InternalProvider::UserGetWindowLongA,
        ),
        (
            "CallNextHookEx",
            0x7ffe_0264u32,
            4usize,
            InternalProvider::UserCallNextHookEx,
        ),
        (
            "CallWindowProcA",
            0x7ffe_02b0u32,
            5usize,
            InternalProvider::UserCallWindowProcA,
        ),
        (
            "LoadMenuA",
            0x7ffe_0278u32,
            2usize,
            InternalProvider::UserLoadMenuA,
        ),
        (
            "SetMenu",
            0x7ffe_027cu32,
            2usize,
            InternalProvider::UserSetMenu,
        ),
        (
            "DrawMenuBar",
            0x7ffe_06dcu32,
            1usize,
            InternalProvider::UserDrawMenuBar,
        ),
        (
            "RemoveMenu",
            0x7ffe_0280u32,
            3usize,
            InternalProvider::UserRemoveMenu,
        ),
        (
            "GetSubMenu",
            0x7ffe_0284u32,
            2usize,
            InternalProvider::UserGetSubMenu,
        ),
        (
            "CheckMenuItem",
            0x7ffe_02acu32,
            3usize,
            InternalProvider::UserCheckMenuItem,
        ),
        (
            "SetWindowTextA",
            0x7ffe_02a8u32,
            2usize,
            InternalProvider::UserSetWindowTextA,
        ),
        (
            "PostMessageA",
            0x7ffe_02b4u32,
            4usize,
            InternalProvider::UserPostMessageA,
        ),
        (
            "GetClientRect",
            0x7ffe_02b8u32,
            2usize,
            InternalProvider::UserGetClientRect,
        ),
        (
            "GetWindowRect",
            0x7ffe_02bcu32,
            2usize,
            InternalProvider::UserGetWindowRect,
        ),
        (
            "BeginDeferWindowPos",
            0x7ffe_02c0u32,
            1usize,
            InternalProvider::UserBeginDeferWindowPos,
        ),
        (
            "DeferWindowPos",
            0x7ffe_02c4u32,
            8usize,
            InternalProvider::UserDeferWindowPos,
        ),
        (
            "EndDeferWindowPos",
            0x7ffe_02c8u32,
            1usize,
            InternalProvider::UserEndDeferWindowPos,
        ),
        (
            "GetTopWindow",
            0x7ffe_02ccu32,
            1usize,
            InternalProvider::UserGetTopWindow,
        ),
        (
            "GetWindow",
            0x7ffe_02dcu32,
            2usize,
            InternalProvider::UserGetWindow,
        ),
        (
            "SystemParametersInfoA",
            0x7ffe_02e0u32,
            4usize,
            InternalProvider::UserSystemParametersInfoA,
        ),
        (
            "SetWindowPos",
            0x7ffe_02e4u32,
            7usize,
            InternalProvider::UserSetWindowPos,
        ),
        (
            "SetCursor",
            0x7ffe_02e8u32,
            1usize,
            InternalProvider::UserSetCursor,
        ),
        (
            "ShowWindow",
            0x7ffe_02ecu32,
            2usize,
            InternalProvider::UserShowWindow,
        ),
        (
            "UpdateWindow",
            0x7ffe_02f0u32,
            1usize,
            InternalProvider::UserUpdateWindow,
        ),
        (
            "MessageBeep",
            0x7ffe_0370u32,
            1usize,
            InternalProvider::UserMessageBeep,
        ),
        (
            "MessageBoxA",
            0x7ffe_0374u32,
            4usize,
            InternalProvider::UserMessageBoxA,
        ),
        (
            "MessageBoxExA",
            0x7ffe_0430u32,
            5usize,
            InternalProvider::UserMessageBoxExA,
        ),
        (
            "LoadBitmapA",
            0x7ffe_02d0u32,
            2usize,
            InternalProvider::GdiLoadBitmapA,
        ),
        (
            "RegisterClassA",
            0x7ffe_01e8u32,
            1usize,
            InternalProvider::UserRegisterClassA,
        ),
        (
            "RegisterClassExA",
            0x7ffe_01ecu32,
            1usize,
            InternalProvider::UserRegisterClassA,
        ),
        (
            "UnregisterClassA",
            0x7ffe_0428u32,
            2usize,
            InternalProvider::UserUnregisterClassA,
        ),
        (
            "SetRectEmpty",
            0x7ffe_01f4u32,
            1usize,
            InternalProvider::UserSetRectEmpty,
        ),
        (
            "SetRect",
            0x7ffe_01f8u32,
            5usize,
            InternalProvider::UserSetRect,
        ),
        (
            "CopyRect",
            0x7ffe_01fcu32,
            2usize,
            InternalProvider::UserCopyRect,
        ),
        (
            "OffsetRect",
            0x7ffe_0200u32,
            3usize,
            InternalProvider::UserOffsetRect,
        ),
        (
            "InflateRect",
            0x7ffe_0204u32,
            3usize,
            InternalProvider::UserInflateRect,
        ),
        (
            "EqualRect",
            0x7ffe_0208u32,
            2usize,
            InternalProvider::UserEqualRect,
        ),
        (
            "PeekMessageA",
            0x7ffe_03c4u32,
            5usize,
            InternalProvider::UserPeekMessageA,
        ),
        (
            "GetMessageA",
            0x7ffe_03c8u32,
            4usize,
            InternalProvider::UserGetMessageA,
        ),
        (
            "TranslateMessage",
            0x7ffe_03ccu32,
            1usize,
            InternalProvider::UserTranslateMessage,
        ),
        (
            "DispatchMessageA",
            0x7ffe_03d0u32,
            1usize,
            InternalProvider::UserDispatchMessageA,
        ),
        (
            "PostQuitMessage",
            0x7ffe_03d4u32,
            1usize,
            InternalProvider::UserPostQuitMessage,
        ),
        (
            "WaitMessage",
            0x7ffe_03d8u32,
            0usize,
            InternalProvider::UserWaitMessage,
        ),
        (
            "GetMessagePos",
            0x7ffe_03dcu32,
            0usize,
            InternalProvider::UserGetMessagePos,
        ),
        (
            "GetMessageTime",
            0x7ffe_03e0u32,
            0usize,
            InternalProvider::UserGetMessageTime,
        ),
        (
            "SendMessageA",
            0x7ffe_03e4u32,
            4usize,
            InternalProvider::UserSendMessageA,
        ),
        (
            "InvalidateRect",
            0x7ffe_03e8u32,
            3usize,
            InternalProvider::UserInvalidateRect,
        ),
        (
            "SetTimer",
            0x7ffe_03ecu32,
            4usize,
            InternalProvider::UserSetTimer,
        ),
        (
            "KillTimer",
            0x7ffe_03f0u32,
            2usize,
            InternalProvider::UserKillTimer,
        ),
        (
            "GetDlgItem",
            0x7ffe_0600u32,
            2usize,
            InternalProvider::UserGetDlgItem,
        ),
        (
            "GetDlgCtrlID",
            0x7ffe_0604u32,
            1usize,
            InternalProvider::UserGetDlgCtrlID,
        ),
        (
            "GetFocus",
            0x7ffe_0608u32,
            0usize,
            InternalProvider::UserGetFocus,
        ),
        (
            "SetFocus",
            0x7ffe_060cu32,
            1usize,
            InternalProvider::UserSetFocus,
        ),
        (
            "GetForegroundWindow",
            0x7ffe_0610u32,
            0usize,
            InternalProvider::UserGetForegroundWindow,
        ),
        (
            "SetForegroundWindow",
            0x7ffe_0614u32,
            1usize,
            InternalProvider::UserSetForegroundWindow,
        ),
        (
            "EnableWindow",
            0x7ffe_0618u32,
            2usize,
            InternalProvider::UserEnableWindow,
        ),
        (
            "IsWindowEnabled",
            0x7ffe_061cu32,
            1usize,
            InternalProvider::UserIsWindowEnabled,
        ),
        (
            "ShowCursor",
            0x7ffe_0620u32,
            1usize,
            InternalProvider::UserShowCursor,
        ),
        (
            "GetLastActivePopup",
            0x7ffe_0624u32,
            1usize,
            InternalProvider::UserGetLastActivePopup,
        ),
        (
            "IsIconic",
            0x7ffe_0628u32,
            1usize,
            InternalProvider::UserIsIconic,
        ),
        (
            "DestroyWindow",
            0x7ffe_062cu32,
            1usize,
            InternalProvider::UserDestroyWindow,
        ),
        ("GetDC", 0x7ffe_0630u32, 1usize, InternalProvider::UserGetDC),
        (
            "ReleaseDC",
            0x7ffe_0634u32,
            2usize,
            InternalProvider::UserReleaseDC,
        ),
        (
            "ClientToScreen",
            0x7ffe_0638u32,
            2usize,
            InternalProvider::UserClientToScreen,
        ),
        (
            "ScreenToClient",
            0x7ffe_063cu32,
            2usize,
            InternalProvider::UserScreenToClient,
        ),
        (
            "IntersectRect",
            0x7ffe_0640u32,
            3usize,
            InternalProvider::UserIntersectRect,
        ),
        (
            "SetDlgItemTextA",
            0x7ffe_0644u32,
            3usize,
            InternalProvider::UserSetDlgItemTextA,
        ),
        (
            "GetDesktopWindow",
            0x7ffe_0648u32,
            0usize,
            InternalProvider::UserGetDesktopWindow,
        ),
        (
            "GetActiveWindow",
            0x7ffe_064cu32,
            0usize,
            InternalProvider::UserGetActiveWindow,
        ),
        (
            "IsWindowVisible",
            0x7ffe_0650u32,
            1usize,
            InternalProvider::UserIsWindowVisible,
        ),
        (
            "GetWindowThreadProcessId",
            0x7ffe_0654u32,
            2usize,
            InternalProvider::UserGetWindowThreadProcessId,
        ),
        (
            "BeginPaint",
            0x7ffe_0658u32,
            2usize,
            InternalProvider::UserBeginPaint,
        ),
        (
            "EndPaint",
            0x7ffe_065cu32,
            2usize,
            InternalProvider::UserEndPaint,
        ),
        (
            "DrawTextA",
            0x7ffe_0684u32,
            5usize,
            InternalProvider::UserDrawTextA,
        ),
    ] {
        registry.register_internal(
            ImportIdentity::new("USER32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    registry.register_internal(
        ImportIdentity::new(
            "DINPUT.dll",
            ImportSymbol::Name("DirectInputCreateA".into()),
        ),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0380),
            convention: CallingConvention::Stdcall { argument_count: 4 },
            implementation: InternalProvider::DinputCreateA,
        },
    )?;
    for (index, name) in DINPUT_INTERFACE_METHOD_NAMES.iter().enumerate() {
        registry.register_internal(
            ImportIdentity::new(
                "DINPUT.dll",
                ImportSymbol::Name(format!("__com_IDirectInputA_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(dinput_interface_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: dinput_interface_method_argument_count(index),
                },
                implementation: InternalProvider::DinputInterfaceMethod(index as u8),
            },
        )?;
    }
    for (index, name) in DINPUT_DEVICE_METHOD_NAMES.iter().enumerate() {
        registry.register_internal(
            ImportIdentity::new(
                "DINPUT.dll",
                ImportSymbol::Name(format!("__com_IDirectInputDeviceA_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(dinput_device_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: dinput_device_method_argument_count(index),
                },
                implementation: InternalProvider::DinputDeviceMethod(index as u8),
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_winmm(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
        (
            "timeGetTime",
            0x7ffe_0810,
            0,
            InternalProvider::WinmmTimeGetTime,
        ),
        (
            "auxGetDevCapsA",
            0x7ffe_0814,
            3,
            InternalProvider::WinmmAuxGetDevCapsA,
        ),
        (
            "auxGetNumDevs",
            0x7ffe_0818,
            0,
            InternalProvider::WinmmAuxGetNumDevs,
        ),
        (
            "auxGetVolume",
            0x7ffe_081c,
            2,
            InternalProvider::WinmmAuxGetVolume,
        ),
        (
            "auxSetVolume",
            0x7ffe_0820,
            2,
            InternalProvider::WinmmAuxSetVolume,
        ),
        (
            "mciSendCommandA",
            0x7ffe_0824,
            4,
            InternalProvider::WinmmMciSendCommandA,
        ),
        (
            "mciGetErrorStringA",
            0x7ffe_0828,
            3,
            InternalProvider::WinmmMciGetErrorStringA,
        ),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("WINMM.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_avifil32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
        (
            "AVIFileInit",
            0x7ffe_0830,
            0,
            InternalProvider::AvifilAviFileInit,
        ),
        (
            "AVIFileExit",
            0x7ffe_0834,
            0,
            InternalProvider::AvifilAviFileExit,
        ),
        (
            "AVIStreamOpenFromFileA",
            0x7ffe_0838,
            6,
            InternalProvider::AvifilAviStreamOpenFromFileA,
        ),
        (
            "AVIStreamRelease",
            0x7ffe_083c,
            1,
            InternalProvider::AvifilAviStreamRelease,
        ),
        (
            "AVIStreamInfoA",
            0x7ffe_0840,
            3,
            InternalProvider::AvifilAviStreamInfoA,
        ),
        (
            "AVIStreamLength",
            0x7ffe_0844,
            1,
            InternalProvider::AvifilAviStreamLength,
        ),
        (
            "AVIStreamReadFormat",
            0x7ffe_0848,
            4,
            InternalProvider::AvifilAviStreamReadFormat,
        ),
        (
            "AVIStreamRead",
            0x7ffe_084c,
            7,
            InternalProvider::AvifilAviStreamRead,
        ),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_msvfw32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
        (
            "ICDecompress",
            0x7ffe_0850,
            6,
            InternalProvider::MsvfwICDecompress,
        ),
        ("ICLocate", 0x7ffe_0854, 5, InternalProvider::MsvfwICLocate),
        (
            "ICSendMessage",
            0x7ffe_0858,
            4,
            InternalProvider::MsvfwICSendMessage,
        ),
        ("ICClose", 0x7ffe_085c, 1, InternalProvider::MsvfwICClose),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("MSVFW32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_dsound(registry: &mut GuestCallRegistry) -> Result<(), String> {
    for (symbol,address) in [(ImportSymbol::Ordinal(1),0x7ffe_0800),
        (ImportSymbol::Name("DirectSoundCreate".into()),0x7ffe_0804)]{
        registry.register_internal(ImportIdentity::new("DSOUND.dll",symbol),ProviderRegistration{
            address:GuestFunctionAddress(address),convention:CallingConvention::Stdcall{argument_count:3},
            implementation:InternalProvider::DsoundCreate,
        })?;
    }
    for (index,&count) in audio::DSOUND_ARGS.iter().enumerate(){
        registry.register_internal(ImportIdentity::new("DSOUND.dll",ImportSymbol::Name(format!("__com_IDirectSound_{index}"))),
            ProviderRegistration{address:GuestFunctionAddress(dsound_method_provider_address(index)),
                convention:CallingConvention::Stdcall{argument_count:count},implementation:InternalProvider::DsoundMethod(index as u8)})?;
    }
    for (index,&count) in audio::DSBUFFER_ARGS.iter().enumerate(){
        registry.register_internal(ImportIdentity::new("DSOUND.dll",ImportSymbol::Name(format!("__com_IDirectSoundBuffer_{index}"))),
            ProviderRegistration{address:GuestFunctionAddress(dsbuffer_method_provider_address(index)),
                convention:CallingConvention::Stdcall{argument_count:count},implementation:InternalProvider::DsoundBufferMethod(index as u8)})?;
    }
    Ok(())
}

/// Minimal OLE32 apartment lifecycle plus an explicit fail-closed
/// CoCreateInstance provider. No COM class is fabricated or activated.
pub fn register_bootstrap_ole32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0400),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::OleCoInitialize,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoUninitialize".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0404),
            convention: CallingConvention::Stdcall { argument_count: 0 },
            implementation: InternalProvider::OleCoUninitialize,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoCreateInstance".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0408),
            convention: CallingConvention::Stdcall { argument_count: 5 },
            implementation: InternalProvider::OleCoCreateInstanceUnregistered,
        },
    )
}

pub fn register_bootstrap_advapi32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("ADVAPI32.dll", ImportSymbol::Name("RegOpenKeyExA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_02d4),
            convention: CallingConvention::Stdcall { argument_count: 5 },
            implementation: InternalProvider::AdvapiRegOpenKeyExA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("ADVAPI32.dll", ImportSymbol::Name("RegCloseKey".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_02d8),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::AdvapiRegCloseKey,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("ADVAPI32.dll", ImportSymbol::Name("GetUserNameA".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_03c0),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::AdvapiGetUserNameA,
        },
    )
}

#[cfg(feature = "d3d2-prototype")]
const D3D2_PROVIDER_BASES: [u32; 5] = [0x7ffe_1100, 0x7ffe_1200, 0x7ffe_1300, 0x7ffe_1400, 0x7ffe_1500];

pub fn register_bootstrap_ddraw(registry: &mut GuestCallRegistry) -> Result<(), String> {
    #[cfg(feature = "d3d2-prototype")]
    for (kind, base) in [crate::d3d2::ObjectKind::Direct3D, crate::d3d2::ObjectKind::Device,
        crate::d3d2::ObjectKind::Texture, crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material].into_iter().zip(D3D2_PROVIDER_BASES) {
        for (slot, &count) in kind.argument_counts().iter().enumerate() {
            registry.register_internal(
                ImportIdentity::new("DDRAW.dll", ImportSymbol::Name(format!("__com_D3D2_{kind:?}_{slot}"))),
                ProviderRegistration {
                    address: GuestFunctionAddress(base + slot as u32 * 4),
                    convention: CallingConvention::Stdcall { argument_count: count.into() },
                    implementation: InternalProvider::D3d2Method,
                },
            )?;
        }
    }
    registry.register_internal(
        ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("DirectDrawEnumerateA".into()),
        ),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0238),
            convention: CallingConvention::Stdcall { argument_count: 2 },
            implementation: InternalProvider::DdrawEnumerateA,
        },
    )?;
    registry.register_internal(
        ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0248),
            convention: CallingConvention::Stdcall { argument_count: 3 },
            implementation: InternalProvider::DdrawCreate,
        },
    )?;
    for (index, name) in DDRAW_METHOD_NAMES.iter().enumerate() {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDraw_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_method_argument_count(index, false),
                },
                implementation: InternalProvider::DdrawMethod(index as u8),
            },
        )?;
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDraw2_{name}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw2_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_method_argument_count(index, true),
                },
                implementation: InternalProvider::DdrawMethod(index as u8),
            },
        )?;
    }
    for index in 0..DDRAW_PALETTE_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawPalette_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_palette_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_palette_argument_count(index),
                },
                implementation: InternalProvider::DdrawPaletteMethod(index as u8),
            },
        )?;
    }
    for index in 0..DDRAW_CLIPPER_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawClipper_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_clipper_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_clipper_argument_count(index),
                },
                implementation: InternalProvider::DdrawClipperMethod(index as u8),
            },
        )?;
    }
    for index in 0..DDRAW_SURFACE_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_surface_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: ddraw_surface_argument_count(index),
                },
                implementation: InternalProvider::DdrawSurfaceMethod(index as u8),
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_mfc42(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("MFC42.dll", ImportSymbol::Ordinal(1168)),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_09b0),
            convention: CallingConvention::Stdcall { argument_count: 0 },
            implementation: InternalProvider::MfcGetModuleState,
        },
    )
}

pub fn register_bootstrap_msvcp50(registry: &mut GuestCallRegistry) -> Result<(), String> {
    for (name, address, implementation) in [
        (
            "??0_Lockit@std@@QAE@XZ",
            0x7ffe_0140u32,
            InternalProvider::CppLockitCtor,
        ),
        (
            "??1_Lockit@std@@QAE@XZ",
            0x7ffe_0144u32,
            InternalProvider::CppLockitDtor,
        ),
    ] {
        registry.register_internal(
            ImportIdentity::new("MSVCP50.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall { argument_count: 0 },
                implementation,
            },
        )?;
    }
    Ok(())
}

pub fn register_bootstrap_gdi32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("GDI32.dll", ImportSymbol::Name("GetStockObject".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_00d0),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::GdiGetStockObject,
        },
    )?;
    let functions = [
        (
            "LoadBitmapA",
            0x7ffe_01a8u32,
            2usize,
            InternalProvider::GdiLoadBitmapA,
        ),
        (
            "CreateSolidBrush",
            0x7ffe_01acu32,
            1usize,
            InternalProvider::GdiCreateSolidBrush,
        ),
        (
            "CreateHatchBrush",
            0x7ffe_01b0u32,
            2usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreatePen",
            0x7ffe_01b4u32,
            3usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreatePenIndirect",
            0x7ffe_01b8u32,
            1usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreateBrushIndirect",
            0x7ffe_01bcu32,
            1usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreateFontA",
            0x7ffe_01c0u32,
            14usize,
            InternalProvider::GdiCreateFont,
        ),
        (
            "CreateFontIndirectA",
            0x7ffe_01c4u32,
            1usize,
            InternalProvider::GdiCreateFont,
        ),
        (
            "CreateCompatibleDC",
            0x7ffe_01c8u32,
            1usize,
            InternalProvider::GdiCreateCompatibleDC,
        ),
        (
            "CreateCompatibleBitmap",
            0x7ffe_01ccu32,
            3usize,
            InternalProvider::GdiCreateCompatibleBitmap,
        ),
        (
            "SelectObject",
            0x7ffe_01d0u32,
            2usize,
            InternalProvider::GdiSelectObjectSemantic,
        ),
        (
            "DeleteObject",
            0x7ffe_01d4u32,
            1usize,
            InternalProvider::GdiDeleteObject,
        ),
        (
            "DeleteDC",
            0x7ffe_01d8u32,
            1usize,
            InternalProvider::GdiDeleteDC,
        ),
        (
            "GetObjectA",
            0x7ffe_01dcu32,
            3usize,
            InternalProvider::GdiGetObject,
        ),
        (
            "BitBlt",
            0x7ffe_0660u32,
            9usize,
            InternalProvider::GdiBitBlt,
        ),
        (
            "StretchBlt",
            0x7ffe_0664u32,
            11usize,
            InternalProvider::GdiStretchBlt,
        ),
        (
            "GetDeviceCaps",
            0x7ffe_0668u32,
            2usize,
            InternalProvider::GdiGetDeviceCaps,
        ),
        (
            "GetSystemPaletteEntries",
            0x7ffe_066cu32,
            4usize,
            InternalProvider::GdiGetSystemPaletteEntries,
        ),
        (
            "SetTextColor",
            0x7ffe_0670u32,
            2usize,
            InternalProvider::GdiSetTextColor,
        ),
        (
            "SetBkMode",
            0x7ffe_0674u32,
            2usize,
            InternalProvider::GdiSetBkMode,
        ),
        (
            "SetBkColor",
            0x7ffe_0678u32,
            2usize,
            InternalProvider::GdiSetBkColor,
        ),
        (
            "GetTextMetricsA",
            0x7ffe_067cu32,
            2usize,
            InternalProvider::GdiGetTextMetricsA,
        ),
        (
            "GetTextExtentPoint32A",
            0x7ffe_0680u32,
            4usize,
            InternalProvider::GdiGetTextExtentPoint32A,
        ),
    ];
    for (name, address, arguments, implementation) in functions {
        registry.register_internal(
            ImportIdentity::new("GDI32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

fn current_unix_time() -> (i64, u16) {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => (duration.as_secs() as i64, duration.subsec_millis() as u16),
        Err(_) => (0, 0),
    }
}

fn write_system_time(
    io: &mut dyn GuestIo,
    pointer: u32,
    unix_seconds: i64,
    millis: u16,
) -> Result<(), DispatchError> {
    let days = unix_seconds.div_euclid(86_400);
    let day_seconds = unix_seconds.rem_euclid(86_400);
    let hour = (day_seconds / 3_600) as u16;
    let minute = ((day_seconds % 3_600) / 60) as u16;
    let second = (day_seconds % 60) as u16;
    let day_of_week = (days + 4).rem_euclid(7) as u16;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    let fields = [
        year as u16,
        month as u16,
        day_of_week,
        day as u16,
        hour,
        minute,
        second,
        millis,
    ];
    let mut bytes = [0u8; 16];
    for (index, field) in fields.iter().enumerate() {
        bytes[index * 2..index * 2 + 2].copy_from_slice(&field.to_le_bytes());
    }
    io.write_bytes(pointer, &bytes)
        .map_err(DispatchError::GuestIo)
}

fn system_time_fields_to_unix(fields: &[u16; 8]) -> i64 {
    let mut year = i64::from(fields[0]);
    let month = i64::from(fields[1]);
    let day = i64::from(fields[3]);
    year -= i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let adjusted_month = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * adjusted_month + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * 86_400 + i64::from(fields[4]) * 3_600 + i64::from(fields[5]) * 60 + i64::from(fields[6])
}

pub fn register_bootstrap_kernel32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
        (
            "CreateThread",
            0x7ffe_09b4,
            6,
            InternalProvider::KernelCreateThread,
        ),
        (
            "ResumeThread",
            0x7ffe_09b8,
            1,
            InternalProvider::KernelResumeThread,
        ),
        (
            "ExitThread",
            0x7ffe_09bc,
            1,
            InternalProvider::KernelExitThread,
        ),
        (
            "TlsAlloc",
            0x7ffe_0020u32,
            0usize,
            InternalProvider::KernelTlsAlloc,
        ),
        (
            "TlsGetValue",
            0x7ffe_0024u32,
            1usize,
            InternalProvider::KernelTlsGetValue,
        ),
        (
            "TlsSetValue",
            0x7ffe_0028u32,
            2usize,
            InternalProvider::KernelTlsSetValue,
        ),
        (
            "TlsFree",
            0x7ffe_002cu32,
            1usize,
            InternalProvider::KernelTlsFree,
        ),
        (
            "InitializeCriticalSection",
            0x7ffe_0030u32,
            1usize,
            InternalProvider::KernelInitializeCriticalSection,
        ),
        (
            "DeleteCriticalSection",
            0x7ffe_0034u32,
            1usize,
            InternalProvider::KernelDeleteCriticalSection,
        ),
        (
            "EnterCriticalSection",
            0x7ffe_0038u32,
            1usize,
            InternalProvider::KernelEnterCriticalSection,
        ),
        (
            "LeaveCriticalSection",
            0x7ffe_003cu32,
            1usize,
            InternalProvider::KernelLeaveCriticalSection,
        ),
        (
            "GlobalAlloc",
            0x7ffe_0040u32,
            2usize,
            InternalProvider::KernelGlobalAlloc,
        ),
        (
            "GlobalFree",
            0x7ffe_0044u32,
            1usize,
            InternalProvider::KernelGlobalFree,
        ),
        (
            "GlobalLock",
            0x7ffe_0048u32,
            1usize,
            InternalProvider::KernelGlobalLock,
        ),
        (
            "GlobalUnlock",
            0x7ffe_004cu32,
            1usize,
            InternalProvider::KernelGlobalUnlock,
        ),
        (
            "RaiseException",
            0x7ffe_3004u32,
            4usize,
            InternalProvider::KernelRaiseException,
        ),
        (
            "GlobalHandle",
            0x7ffe_3000u32,
            1usize,
            InternalProvider::KernelGlobalHandle,
        ),
        (
            "GlobalSize",
            0x7ffe_0050u32,
            1usize,
            InternalProvider::KernelGlobalSize,
        ),
        (
            "HeapCreate",
            0x7ffe_0688u32,
            3usize,
            InternalProvider::KernelHeapCreate,
        ),
        (
            "HeapDestroy",
            0x7ffe_068cu32,
            1usize,
            InternalProvider::KernelHeapDestroy,
        ),
        (
            "HeapAlloc",
            0x7ffe_0690u32,
            3usize,
            InternalProvider::KernelHeapAlloc,
        ),
        (
            "HeapReAlloc",
            0x7ffe_09c8u32,
            4usize,
            InternalProvider::KernelHeapReAlloc,
        ),
        (
            "HeapFree",
            0x7ffe_0694u32,
            3usize,
            InternalProvider::KernelHeapFree,
        ),
        (
            "VirtualAlloc",
            0x7ffe_0698u32,
            4usize,
            InternalProvider::KernelVirtualAlloc,
        ),
        (
            "VirtualFree",
            0x7ffe_069cu32,
            3usize,
            InternalProvider::KernelVirtualFree,
        ),
        (
            "GetEnvironmentStrings",
            0x7ffe_06a0u32,
            0usize,
            InternalProvider::KernelGetEnvironmentStrings,
        ),
        (
            "GetEnvironmentStringsW",
            0x7ffe_06a4u32,
            0usize,
            InternalProvider::KernelGetEnvironmentStringsW,
        ),
        (
            "FreeEnvironmentStringsA",
            0x7ffe_06a8u32,
            1usize,
            InternalProvider::KernelFreeEnvironmentStringsA,
        ),
        (
            "FreeEnvironmentStringsW",
            0x7ffe_06acu32,
            1usize,
            InternalProvider::KernelFreeEnvironmentStringsW,
        ),
        (
            "GetACP",
            0x7ffe_06b0u32,
            0usize,
            InternalProvider::KernelGetACP,
        ),
        (
            "WideCharToMultiByte",
            0x7ffe_06b4u32,
            8usize,
            InternalProvider::KernelWideCharToMultiByte,
        ),
        (
            "MultiByteToWideChar",
            0x7ffe_06b8u32,
            6usize,
            InternalProvider::KernelMultiByteToWideChar,
        ),
        (
            "GetStdHandle",
            0x7ffe_06bcu32,
            1usize,
            InternalProvider::KernelGetStdHandle,
        ),
        (
            "SetStdHandle",
            0x7ffe_06c0u32,
            2usize,
            InternalProvider::KernelSetStdHandle,
        ),
        (
            "GetFileType",
            0x7ffe_06c4u32,
            1usize,
            InternalProvider::KernelGetFileType,
        ),
        (
            "SetHandleCount",
            0x7ffe_06c8u32,
            1usize,
            InternalProvider::KernelSetHandleCount,
        ),
        (
            "GetStringTypeA",
            0x7ffe_06ccu32,
            5usize,
            InternalProvider::KernelGetStringTypeA,
        ),
        (
            "GetStringTypeW",
            0x7ffe_06d0u32,
            4usize,
            InternalProvider::KernelGetStringTypeW,
        ),
        (
            "LCMapStringA",
            0x7ffe_06d4u32,
            6usize,
            InternalProvider::KernelLCMapStringA,
        ),
        (
            "LCMapStringW",
            0x7ffe_06d8u32,
            6usize,
            InternalProvider::KernelLCMapStringW,
        ),
        (
            "LocalAlloc",
            0x7ffe_0080u32,
            2usize,
            InternalProvider::KernelLocalAlloc,
        ),
        (
            "LocalFree",
            0x7ffe_0084u32,
            1usize,
            InternalProvider::KernelLocalFree,
        ),
        (
            "LocalLock",
            0x7ffe_0088u32,
            1usize,
            InternalProvider::KernelLocalLock,
        ),
        (
            "LocalUnlock",
            0x7ffe_008cu32,
            1usize,
            InternalProvider::KernelLocalUnlock,
        ),
        (
            "LocalSize",
            0x7ffe_0090u32,
            1usize,
            InternalProvider::KernelLocalSize,
        ),
        (
            "LocalReAlloc",
            0x7ffe_0138u32,
            3usize,
            InternalProvider::KernelLocalReAlloc,
        ),
        (
            "GlobalReAlloc",
            0x7ffe_013cu32,
            3usize,
            InternalProvider::KernelGlobalReAlloc,
        ),
        (
            "GetVersion",
            0x7ffe_00a0u32,
            0usize,
            InternalProvider::KernelGetVersion,
        ),
        (
            "GetCPInfo",
            0x7ffe_03f8u32,
            2usize,
            InternalProvider::KernelGetCPInfo,
        ),
        (
            "GetOEMCP",
            0x7ffe_03fcu32,
            0usize,
            InternalProvider::KernelGetOEMCP,
        ),
        (
            "GetProcessVersion",
            0x7ffe_0410u32,
            1usize,
            InternalProvider::KernelGetProcessVersion,
        ),
        (
            "GetCurrentProcessId",
            0x7ffe_00a4u32,
            0usize,
            InternalProvider::KernelGetCurrentProcessId,
        ),
        (
            "GetCurrentThreadId",
            0x7ffe_00a8u32,
            0usize,
            InternalProvider::KernelGetCurrentThreadId,
        ),
        (
            "GetCurrentProcess",
            0x7ffe_00acu32,
            0usize,
            InternalProvider::KernelGetCurrentProcess,
        ),
        (
            "GetCurrentThread",
            0x7ffe_00b0u32,
            0usize,
            InternalProvider::KernelGetCurrentThread,
        ),
        (
            "lstrlenA",
            0x7ffe_0128u32,
            1usize,
            InternalProvider::KernelLstrlenA,
        ),
        (
            "lstrcpyA",
            0x7ffe_012cu32,
            2usize,
            InternalProvider::CrtStrcpy,
        ),
        (
            "lstrcmpA",
            0x7ffe_0130u32,
            2usize,
            InternalProvider::CrtStrcmp,
        ),
        (
            "GetStartupInfoA",
            0x7ffe_0148u32,
            1usize,
            InternalProvider::KernelGetStartupInfoA,
        ),
        (
            "GetModuleHandleA",
            0x7ffe_014cu32,
            1usize,
            InternalProvider::KernelGetModuleHandleA,
        ),
        (
            "SetErrorMode",
            0x7ffe_0150u32,
            1usize,
            InternalProvider::KernelSetErrorMode,
        ),
        (
            "ExitProcess",
            0x7ffe_0424u32,
            1usize,
            InternalProvider::KernelExitProcess,
        ),
        (
            "GetModuleFileNameA",
            0x7ffe_0154u32,
            3usize,
            InternalProvider::KernelGetModuleFileNameA,
        ),
        (
            "GetSystemDirectoryA",
            0x7ffe_03a0u32,
            2usize,
            InternalProvider::KernelGetSystemDirectoryA,
        ),
        (
            "GetCurrentDirectoryA",
            0x7ffe_0434u32,
            2usize,
            InternalProvider::KernelGetCurrentDirectoryA,
        ),
        (
            "GetFullPathNameA",
            0x7ffe_09c0u32,
            4usize,
            InternalProvider::KernelGetFullPathNameA,
        ),
        (
            "GetCommandLineA",
            0x7ffe_0158u32,
            0usize,
            InternalProvider::KernelGetCommandLineA,
        ),
        (
            "GetCommandLineW",
            0x7ffe_06e0u32,
            0usize,
            InternalProvider::KernelGetCommandLineW,
        ),
        (
            "GetTimeZoneInformation",
            0x7ffe_06e4u32,
            1usize,
            InternalProvider::KernelGetTimeZoneInformation,
        ),
        (
            "GetLocalTime",
            0x7ffe_06e8u32,
            1usize,
            InternalProvider::KernelGetLocalTime,
        ),
        (
            "GetSystemTime",
            0x7ffe_06ecu32,
            1usize,
            InternalProvider::KernelGetSystemTime,
        ),
        (
            "FileTimeToSystemTime",
            0x7ffe_06f0u32,
            2usize,
            InternalProvider::KernelFileTimeToSystemTime,
        ),
        (
            "FileTimeToLocalFileTime",
            0x7ffe_06f4u32,
            2usize,
            InternalProvider::KernelFileTimeToLocalFileTime,
        ),
        (
            "LocalFileTimeToFileTime",
            0x7ffe_06f8u32,
            2usize,
            InternalProvider::KernelLocalFileTimeToFileTime,
        ),
        (
            "SystemTimeToFileTime",
            0x7ffe_06fcu32,
            2usize,
            InternalProvider::KernelSystemTimeToFileTime,
        ),
        (
            "SetUnhandledExceptionFilter",
            0x7ffe_0f00u32,
            1usize,
            InternalProvider::KernelSetUnhandledExceptionFilter,
        ),
        (
            "lstrcpynA",
            0x7ffe_0170u32,
            3usize,
            InternalProvider::KernelLstrcpynA,
        ),
        (
            "FindResourceA",
            0x7ffe_0174u32,
            3usize,
            InternalProvider::KernelFindResourceA,
        ),
        (
            "LoadResource",
            0x7ffe_0178u32,
            2usize,
            InternalProvider::KernelLoadResource,
        ),
        (
            "LockResource",
            0x7ffe_017cu32,
            1usize,
            InternalProvider::KernelLockResource,
        ),
        (
            "SizeofResource",
            0x7ffe_0180u32,
            2usize,
            InternalProvider::KernelSizeofResource,
        ),
        (
            "lstrcatA",
            0x7ffe_0188u32,
            2usize,
            InternalProvider::KernelLstrcatA,
        ),
        (
            "lstrcmpiA",
            0x7ffe_018cu32,
            2usize,
            InternalProvider::KernelLstrcmpiA,
        ),
        (
            "LoadLibraryA",
            0x7ffe_01f0u32,
            1usize,
            InternalProvider::KernelLoadLibraryA,
        ),
        (
            "GetTempPathA",
            0x7ffe_022cu32,
            2usize,
            InternalProvider::KernelGetTempPathA,
        ),
        (
            "OutputDebugStringA",
            0x7ffe_02f4u32,
            1usize,
            InternalProvider::KernelOutputDebugStringA,
        ),
        (
            "GetLastError",
            0x7ffe_02f8u32,
            0usize,
            InternalProvider::KernelGetLastError,
        ),
        (
            "GetProcAddress",
            0x7ffe_0360u32,
            2usize,
            InternalProvider::KernelGetProcAddress,
        ),
        (
            "FreeLibrary",
            0x7ffe_0384u32,
            1usize,
            InternalProvider::KernelFreeLibrary,
        ),
        (
            "FormatMessageA",
            0x7ffe_0364u32,
            7usize,
            InternalProvider::KernelFormatMessageA,
        ),
        (
            "GetLogicalDriveStringsA",
            0x7ffe_0368u32,
            2usize,
            InternalProvider::KernelGetLogicalDriveStringsA,
        ),
        (
            "GetDriveTypeA",
            0x7ffe_036cu32,
            1usize,
            InternalProvider::KernelGetDriveTypeA,
        ),
        (
            "GetVersionExA",
            0x7ffe_037cu32,
            1usize,
            InternalProvider::KernelGetVersionExA,
        ),
        (
            "QueryPerformanceFrequency",
            0x7ffe_038cu32,
            1usize,
            InternalProvider::KernelQueryPerformanceFrequency,
        ),
        (
            "QueryPerformanceCounter",
            0x7ffe_0390u32,
            1usize,
            InternalProvider::KernelQueryPerformanceCounter,
        ),
        (
            "GetThreadPriority",
            0x7ffe_0394u32,
            1usize,
            InternalProvider::KernelGetThreadPriority,
        ),
        (
            "SetThreadPriority",
            0x7ffe_0398u32,
            2usize,
            InternalProvider::KernelSetThreadPriority,
        ),
        (
            "GlobalMemoryStatus",
            0x7ffe_039cu32,
            1usize,
            InternalProvider::KernelGlobalMemoryStatus,
        ),
        (
            "CreateDirectoryA",
            0x7ffe_09c4u32,
            2usize,
            InternalProvider::KernelCreateDirectoryA,
        ),
        (
            "CreateFileA",
            0x7ffe_03a8u32,
            7usize,
            InternalProvider::KernelCreateFileA,
        ),
        (
            "ReadFile",
            0x7ffe_03acu32,
            5usize,
            InternalProvider::KernelReadFile,
        ),
        (
            "WriteFile",
            0x7ffe_0f24u32,
            5usize,
            InternalProvider::KernelWriteFile,
        ),
        (
            "FindFirstFileA",
            0x7ffe_0f28u32,
            2usize,
            InternalProvider::KernelFindFirstFileA,
        ),
        (
            "FindNextFileA",
            0x7ffe_0f2cu32,
            2usize,
            InternalProvider::KernelFindNextFileA,
        ),
        (
            "FindClose",
            0x7ffe_0f30u32,
            1usize,
            InternalProvider::KernelFindClose,
        ),
        (
            "GetFileAttributesA",
            0x7ffe_0f34u32,
            1usize,
            InternalProvider::KernelGetFileAttributesA,
        ),
        (
            "CloseHandle",
            0x7ffe_03b0u32,
            1usize,
            InternalProvider::KernelCloseHandle,
        ),
        (
            "SetFilePointer",
            0x7ffe_03b4u32,
            4usize,
            InternalProvider::KernelSetFilePointer,
        ),
        (
            "GetFileSize",
            0x7ffe_03b8u32,
            2usize,
            InternalProvider::KernelGetFileSize,
        ),
        (
            "SetLastError",
            0x7ffe_02fcu32,
            1usize,
            InternalProvider::KernelSetLastError,
        ),
        (
            "InterlockedIncrement",
            0x7ffe_0268u32,
            1usize,
            InternalProvider::KernelInterlockedIncrement,
        ),
        (
            "InterlockedDecrement",
            0x7ffe_026cu32,
            1usize,
            InternalProvider::KernelInterlockedDecrement,
        ),
        (
            "InterlockedExchange",
            0x7ffe_0f04u32,
            2usize,
            InternalProvider::KernelInterlockedExchange,
        ),
        (
            "InterlockedCompareExchange",
            0x7ffe_0f08u32,
            3usize,
            InternalProvider::KernelInterlockedCompareExchange,
        ),
        (
            "InterlockedExchangeAdd",
            0x7ffe_0f0cu32,
            2usize,
            InternalProvider::KernelInterlockedExchangeAdd,
        ),
        (
            "Sleep",
            0x7ffe_0f10u32,
            1usize,
            InternalProvider::KernelSleep,
        ),
        (
            "IsBadReadPtr",
            0x7ffe_0f14u32,
            2usize,
            InternalProvider::KernelIsBadPtr,
        ),
        (
            "IsBadWritePtr",
            0x7ffe_0f18u32,
            2usize,
            InternalProvider::KernelIsBadPtr,
        ),
        (
            "IsBadCodePtr",
            0x7ffe_0f1cu32,
            1usize,
            InternalProvider::KernelIsBadPtr,
        ),
        (
            "DisableThreadLibraryCalls",
            0x7ffe_0f20u32,
            1usize,
            InternalProvider::KernelDisableThreadLibraryCalls,
        ),
        (
            "GetTickCount",
            0x7ffe_0f38u32,
            0usize,
            InternalProvider::KernelGetTickCount,
        ),
    ];
    for (name, address, arguments, implementation) in providers {
        registry.register_internal(
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into())),
            ProviderRegistration {
                address: GuestFunctionAddress(address),
                convention: CallingConvention::Stdcall {
                    argument_count: arguments,
                },
                implementation,
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::injected_command_tests::DdrawTestIo;
    use super::*;

    fn registry() -> GuestCallRegistry {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        registry
    }

    fn identity() -> ImportIdentity {
        ImportIdentity::new("MSVCRT.DLL", ImportSymbol::Name("__set_app_type".into()))
    }

    #[cfg(feature = "d3d2-prototype")]
    #[test]
    fn directdraw_rgb565_fast_path_matches_mask_expansion() {
        let mut raw: Vec<_> = (0..=u16::MAX).flat_map(u16::to_le_bytes).collect();
        let pitch = raw.len() + 2;
        raw.extend_from_slice(&[0xff; 2]);
        raw.extend_from_within(..);
        let mut output = vec![0; 2 * 65536 * 4];
        rgb565_to_bgra(&raw, pitch, 65536, &mut output);
        for (index, pixel) in output.chunks_exact(4).enumerate() {
            let word = (index as u16) as u32;
            assert_eq!(pixel, &[
                ddraw_unpack_channel(word, 0x001f),
                ddraw_unpack_channel(word, 0x07e0),
                ddraw_unpack_channel(word, 0xf800),
                255,
            ]);
        }
    }

    #[cfg(feature = "d3d2-prototype")]
    #[test]
    fn d3d2_registered_slots_match_adapter_abi() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let adapter = crate::d3d2::GuestAdapter::new(D3D2_PROVIDER_BASES).unwrap();
        assert!(registry.next_trap_address >= 0x7ffe_1600);
        assert!(D3D2_PROVIDER_BASES.iter().all(|&base| (0x7ffe_1100..0x7ffe_1600).contains(&base)));
        for (kind,base) in [crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,
            crate::d3d2::ObjectKind::Texture,crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material].into_iter().zip(D3D2_PROVIDER_BASES) {
            for (slot,&count) in kind.argument_counts().iter().enumerate() {
                let address=base+slot as u32*4;
                let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_D3D2_{kind:?}_{slot}")));
                let registration=registry.resolve_iat_target(&identity,address).unwrap();
                assert_eq!(registration.convention.argument_count(),usize::from(count));
                assert_eq!(adapter.decode_provider(address),Some((kind,slot,u32::from(count)*4)));
            }
        }
    }

    #[test]
    fn bootstrap_provider_registries_have_disjoint_addresses() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_msvcp50(&mut registry).unwrap();
        register_bootstrap_ddraw(&mut registry).unwrap();
        register_bootstrap_advapi32(&mut registry).unwrap();
        register_bootstrap_ole32(&mut registry).unwrap();
        register_bootstrap_dsound(&mut registry).unwrap();
        register_bootstrap_mfc42(&mut registry).unwrap();
        assert!(!registry.targets.is_empty());
    }

    #[test]
    fn get_tick_count_uses_monotonic_runtime_clock_and_zero_arg_stdcall() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetTickCount".into()));
        let registration = registry.resolve_iat_target(&identity, 0x7ffe_0f38).unwrap();
        assert_eq!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 0 }
        );
        assert_eq!(
            registration.implementation,
            InternalProvider::KernelGetTickCount
        );
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x0040_0000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![],
        };
        let first = registry
            .invoke(&identity, 0x7ffe_0f38, &frame, &mut crt)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = registry
            .invoke(&identity, 0x7ffe_0f38, &frame, &mut crt)
            .unwrap();
        let (ProviderReturn::U32(a), ProviderReturn::U32(b)) = (first, second) else {
            panic!("unexpected return type")
        };
        assert!(b >= a);
    }

    #[test]
    fn message_box_ex_a_has_five_argument_stdcall_registration() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("MessageBoxExA".into()));
        let registration = registry.resolve_iat_target(&identity, 0x7ffe_0430).unwrap();
        assert_eq!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 5 }
        );
        assert_eq!(
            registration.implementation,
            InternalProvider::UserMessageBoxExA
        );
    }

    #[test]
    fn get_message_returns_zero_for_wm_quit_and_removes_the_record() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetMessageA".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut crt = CrtState::default();
        crt.message_queue.push_back(GuestMessage {
            hwnd: 0,
            message: 0x0012,
            wparam: 7,
            lparam: 0,
            time: 1,
            pt_x: 0,
            pt_y: 0,
        });
        let mut io = DdrawTestIo::new(0x400);
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x100, 0, 0, 0],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        assert!(crt.message_queue.is_empty());
        assert_eq!(io.read_u32(0x104).unwrap(), 0x0012);
        assert_eq!(io.read_u32(0x108).unwrap(), 7);
    }

    #[test]
    fn translate_message_posts_ascii_wm_char_for_keydown() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("TranslateMessage".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x400);
        for (offset, value) in [
            (0x100, 0x7000),
            (0x104, 0x0100),
            (0x108, 0x0041),
            (0x10c, 0x001e_0001),
            (0x110, 0),
            (0x114, 0),
            (0x118, 0),
        ] {
            io.write_u32(offset, value).unwrap();
        }
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x100],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(1));
        let message = crt.message_queue.front().unwrap();
        assert_eq!(
            (
                message.hwnd,
                message.message,
                message.wparam,
                message.lparam
            ),
            (0x7000, 0x0102, 0x0041, 0x001e_0001)
        );
    }

    #[test]
    fn native_guest_export_aliases_share_an_address_but_keep_iat_identity() {
        let mut registry = GuestCallRegistry::new();
        let first = ImportIdentity::new("MFC42.dll", ImportSymbol::Name("AfxFirst".into()));
        let second = ImportIdentity::new("MFC42.dll", ImportSymbol::Ordinal(1576));
        let address = GuestFunctionAddress(0x6200_1234);

        registry
            .register_native_guest(first.clone(), address)
            .unwrap();
        registry
            .register_native_guest(second.clone(), address)
            .unwrap();

        assert_eq!(registry.target_address(&first), Some(address.0));
        assert_eq!(registry.target_address(&second), Some(address.0));
        assert_eq!(
            registry
                .resolve_iat_target(&first, address.0)
                .unwrap()
                .implementation,
            InternalProvider::NativeGuest
        );
        assert_eq!(
            registry
                .resolve_iat_target(&second, address.0)
                .unwrap()
                .implementation,
            InternalProvider::NativeGuest
        );
        assert_eq!(registry.resolve_by_target(address).unwrap().1, first);
    }

    #[test]
    fn native_guest_data_export_aliases_share_storage_address() {
        let mut registry = GuestCallRegistry::new();
        let first = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_fmode".into()));
        let second = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__fmode".into()));

        registry.register_data(first.clone(), 0x6200_2000).unwrap();
        registry.register_data(second.clone(), 0x6200_2000).unwrap();

        assert_eq!(registry.target_address(&first), Some(0x6200_2000));
        assert_eq!(registry.target_address(&second), Some(0x6200_2000));
    }

    #[test]
    fn get_proc_address_resolves_guest_export_ordinals() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetProcAddress".into()));
        let target = registry.target_address(&identity).unwrap();
        let module = 0x6200_0000;
        let mut exports = BTreeMap::new();
        exports.insert("\0#1576".to_owned(), 0x6200_1234);
        exports.insert("AfxGetModuleState".to_owned(), 0x6200_1234);
        let mut crt = CrtState::default();
        crt.module_exports.insert(module, exports);
        let frame = |name_pointer| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![module, name_pointer],
        };

        assert_eq!(
            registry
                .invoke(&identity, target, &frame(1576), &mut crt)
                .unwrap(),
            ProviderReturn::U32(0x6200_1234)
        );
    }

    #[test]
    fn purecall_fails_closed_with_the_guest_return_site() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_purecall".into()));
        let frame = GuestCallFrame {
            return_address: 0x0044_29e2,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        let error = registry
            .invoke(&identity, 0x7ffe_040c, &frame, &mut CrtState::default())
            .unwrap_err();
        assert_eq!(
            error,
            DispatchError::PureVirtualCall {
                return_address: 0x0044_29e2,
            }
        );
    }

    #[test]
    fn recoil_initinstance_imports_have_explicit_providers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();

        let expected = [
            ("USER32.dll", "LoadIconA", InternalProvider::UserLoadIconA),
            (
                "USER32.dll",
                "LoadCursorA",
                InternalProvider::UserLoadCursorA,
            ),
            (
                "USER32.dll",
                "UnregisterClassA",
                InternalProvider::UserUnregisterClassA,
            ),
            (
                "GDI32.dll",
                "CreateSolidBrush",
                InternalProvider::GdiCreateSolidBrush,
            ),
            ("MSVCRT.dll", "sprintf", InternalProvider::CrtSprintf),
            (
                "KERNEL32.dll",
                "OutputDebugStringA",
                InternalProvider::KernelOutputDebugStringA,
            ),
            (
                "KERNEL32.dll",
                "GetLastError",
                InternalProvider::KernelGetLastError,
            ),
            (
                "KERNEL32.dll",
                "FormatMessageA",
                InternalProvider::KernelFormatMessageA,
            ),
            (
                "KERNEL32.dll",
                "LocalFree",
                InternalProvider::KernelLocalFree,
            ),
            (
                "KERNEL32.dll",
                "ExitProcess",
                InternalProvider::KernelExitProcess,
            ),
            (
                "KERNEL32.dll",
                "LoadLibraryA",
                InternalProvider::KernelLoadLibraryA,
            ),
            (
                "KERNEL32.dll",
                "GetProcAddress",
                InternalProvider::KernelGetProcAddress,
            ),
            (
                "KERNEL32.dll",
                "GetLogicalDriveStringsA",
                InternalProvider::KernelGetLogicalDriveStringsA,
            ),
            (
                "KERNEL32.dll",
                "GetDriveTypeA",
                InternalProvider::KernelGetDriveTypeA,
            ),
            ("MSVCRT.dll", "_stat", InternalProvider::CrtStat),
            ("MSVCRT.dll", "strncpy", InternalProvider::CrtStrncpy),
            (
                "USER32.dll",
                "MessageBeep",
                InternalProvider::UserMessageBeep,
            ),
            (
                "USER32.dll",
                "MessageBoxA",
                InternalProvider::UserMessageBoxA,
            ),
            (
                "KERNEL32.dll",
                "GetVersionExA",
                InternalProvider::KernelGetVersionExA,
            ),
            (
                "KERNEL32.dll",
                "LocalAlloc",
                InternalProvider::KernelLocalAlloc,
            ),
            (
                "KERNEL32.dll",
                "FreeLibrary",
                InternalProvider::KernelFreeLibrary,
            ),
            (
                "KERNEL32.dll",
                "CreateFileA",
                InternalProvider::KernelCreateFileA,
            ),
            ("KERNEL32.dll", "ReadFile", InternalProvider::KernelReadFile),
            (
                "KERNEL32.dll",
                "CloseHandle",
                InternalProvider::KernelCloseHandle,
            ),
            (
                "KERNEL32.dll",
                "SetFilePointer",
                InternalProvider::KernelSetFilePointer,
            ),
            (
                "KERNEL32.dll",
                "GetFileSize",
                InternalProvider::KernelGetFileSize,
            ),
            ("MSVCRT.dll", "_splitpath", InternalProvider::CrtSplitpath),
            ("MSVCRT.dll", "_strdup", InternalProvider::CrtStrdup),
            ("MSVCRT.dll", "strtok", InternalProvider::CrtStrtok),
            ("MSVCRT.dll", "realloc", InternalProvider::CrtRealloc),
            ("MSVCRT.dll", "malloc", InternalProvider::CrtMalloc),
            ("MSVCRT.dll", "free", InternalProvider::CrtFree),
        ];
        for (module, symbol, implementation) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(symbol.into()));
            let registration = registry.registration(&identity).unwrap_or_else(|| {
                panic!("missing Recoil InitInstance provider: {module}!{symbol}")
            });
            assert_eq!(
                registration.implementation, implementation,
                "wrong Recoil InitInstance provider for {module}!{symbol}"
            );
        }
    }

    #[test]
    fn recoil_video_and_optional_audio_imports_have_explicit_fallbacks() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_winmm(&mut registry).unwrap();
        register_bootstrap_avifil32(&mut registry).unwrap();
        register_bootstrap_msvfw32(&mut registry).unwrap();
        let expected = [
            ("WINMM.dll", "timeGetTime"),
            ("WINMM.dll", "auxGetDevCapsA"),
            ("WINMM.dll", "auxGetNumDevs"),
            ("WINMM.dll", "auxGetVolume"),
            ("WINMM.dll", "auxSetVolume"),
            ("WINMM.dll", "mciSendCommandA"),
            ("WINMM.dll", "mciGetErrorStringA"),
            ("AVIFIL32.dll", "AVIFileInit"),
            ("AVIFIL32.dll", "AVIFileExit"),
            ("AVIFIL32.dll", "AVIStreamOpenFromFileA"),
            ("AVIFIL32.dll", "AVIStreamRelease"),
            ("AVIFIL32.dll", "AVIStreamInfoA"),
            ("AVIFIL32.dll", "AVIStreamLength"),
            ("AVIFIL32.dll", "AVIStreamReadFormat"),
            ("AVIFIL32.dll", "AVIStreamRead"),
            ("MSVFW32.dll", "ICDecompress"),
            ("MSVFW32.dll", "ICLocate"),
            ("MSVFW32.dll", "ICSendMessage"),
            ("MSVFW32.dll", "ICClose"),
        ];
        for (module, name) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(name.into()));
            assert!(
                registry.registration(&identity).is_some(),
                "missing startup fallback provider for {module}!{name}"
            );
        }
    }

    fn avi_test_push_chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() & 1 == 1 {
            out.push(0);
        }
    }

    fn avi_test_strl(
        stream_type: &[u8; 4],
        codec: &[u8; 4],
        flags: u32,
        scale: u32,
        rate: u32,
        start: u32,
        length: u32,
        sample_size: u32,
        format: &[u8],
    ) -> Vec<u8> {
        let mut strh = vec![0u8; 64];
        strh[0..4].copy_from_slice(stream_type);
        strh[4..8].copy_from_slice(codec);
        strh[8..12].copy_from_slice(&flags.to_le_bytes());
        strh[20..24].copy_from_slice(&scale.to_le_bytes());
        strh[24..28].copy_from_slice(&rate.to_le_bytes());
        strh[28..32].copy_from_slice(&start.to_le_bytes());
        strh[32..36].copy_from_slice(&length.to_le_bytes());
        strh[44..48].copy_from_slice(&sample_size.to_le_bytes());
        let mut body = Vec::new();
        avi_test_push_chunk(&mut body, b"strh", &strh);
        avi_test_push_chunk(&mut body, b"strf", format);
        let mut list = Vec::new();
        list.extend_from_slice(b"strl");
        list.extend_from_slice(&body);
        let mut chunk = Vec::new();
        avi_test_push_chunk(&mut chunk, b"LIST", &list);
        chunk
    }

    fn avi_test_fixture() -> Vec<u8> {
        let mut avih = vec![0u8; 56];
        avih[0..4].copy_from_slice(&33_333u32.to_le_bytes());
        avih[16..20].copy_from_slice(&10u32.to_le_bytes());
        avih[24..28].copy_from_slice(&2u32.to_le_bytes());
        avih[32..36].copy_from_slice(&320u32.to_le_bytes());
        avih[36..40].copy_from_slice(&240u32.to_le_bytes());

        let mut video_format = vec![0u8; 40];
        video_format[0..4].copy_from_slice(&40u32.to_le_bytes());
        video_format[4..8].copy_from_slice(&320i32.to_le_bytes());
        video_format[8..12].copy_from_slice(&240i32.to_le_bytes());
        video_format[12..14].copy_from_slice(&1u16.to_le_bytes());
        video_format[14..16].copy_from_slice(&24u16.to_le_bytes());
        video_format[16..20].copy_from_slice(b"cvid");

        let mut audio_format = vec![0u8; 18];
        audio_format[0..2].copy_from_slice(&1u16.to_le_bytes());
        audio_format[2..4].copy_from_slice(&2u16.to_le_bytes());
        audio_format[4..8].copy_from_slice(&22_050u32.to_le_bytes());
        audio_format[8..12].copy_from_slice(&88_200u32.to_le_bytes());
        audio_format[12..14].copy_from_slice(&4u16.to_le_bytes());

        let mut hdrl_body = Vec::new();
        avi_test_push_chunk(&mut hdrl_body, b"avih", &avih);
        hdrl_body.extend_from_slice(&avi_test_strl(
            b"vids",
            b"cvid",
            0x0001_0000,
            1_001,
            30_000,
            2,
            10,
            0,
            &video_format,
        ));
        hdrl_body.extend_from_slice(&avi_test_strl(
            b"auds",
            b"PCM ",
            0x0000_0001,
            1,
            22_050,
            5,
            44_100,
            4,
            &audio_format,
        ));
        let mut hdrl = Vec::new();
        hdrl.extend_from_slice(b"hdrl");
        hdrl.extend_from_slice(&hdrl_body);
        let mut hdrl_chunk = Vec::new();
        avi_test_push_chunk(&mut hdrl_chunk, b"LIST", &hdrl);

        let mut movi = Vec::new();
        movi.extend_from_slice(b"movi");
        avi_test_push_chunk(&mut movi, b"00dc", b"V0");
        avi_test_push_chunk(&mut movi, b"01wb", b"A0");
        let mut movi_chunk = Vec::new();
        avi_test_push_chunk(&mut movi_chunk, b"LIST", &movi);

        let mut body = Vec::new();
        body.extend_from_slice(&hdrl_chunk);
        body.extend_from_slice(&movi_chunk);
        let mut file = Vec::new();
        file.extend_from_slice(b"RIFF");
        file.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        file.extend_from_slice(b"AVI ");
        file.extend_from_slice(&body);
        file
    }

    fn avi_test_open_frame(
        output: u32,
        path: u32,
        stream_type: [u8; 4],
        index: u32,
    ) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![
                output,
                path,
                u32::from_le_bytes(stream_type),
                index,
                0x10,
                0,
            ],
        }
    }

    fn avi_test_release_frame(handle: u32) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle],
        }
    }

    fn avi_test_info_frame(handle: u32, output: u32, size: u32) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, output, size],
        }
    }

    fn avi_test_u32(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn avi_stream_open_selects_streams_and_release_cleans_handles() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-lifecycle-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("Intro_01.AvI"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let release_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamRelease".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"intro_01.avi\0").unwrap();
        io.write_u32(0x200, 0xdead_beef).unwrap();
        let video_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &video_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let video_handle = io.read_u32(0x200).unwrap();
        assert_ne!(video_handle, 0);
        assert_eq!(state.avi.stream(video_handle).unwrap().stream_index(), 0);

        io.write_bytes(0x400, b"C:\\Recoil\\Video\\INTRO_01.AVI\0")
            .unwrap();
        io.write_u32(0x208, 0xdead_beef).unwrap();
        let audio_frame = avi_test_open_frame(0x208, 0x400, *b"auds", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &audio_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let audio_handle = io.read_u32(0x208).unwrap();
        assert_ne!(audio_handle, 0);
        assert_ne!(audio_handle, video_handle);
        assert_eq!(state.avi.stream(audio_handle).unwrap().stream_index(), 1);

        io.write_u32(0x210, 0xdead_beef).unwrap();
        let first_frame = avi_test_open_frame(0x210, 0x100, [0; 4], 7);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &first_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let first_handle = io.read_u32(0x210).unwrap();
        assert_eq!(state.avi.stream(first_handle).unwrap().stream_index(), 0);

        io.write_u32(0x218, 0xdead_beef).unwrap();
        let bad_index_frame = avi_test_open_frame(0x218, 0x100, *b"auds", 1);
        assert_eq!(
            registry
                .invoke_with_io(
                    &open_identity,
                    open_target,
                    &bad_index_frame,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(io.read_u32(0x218).unwrap(), 0);
        assert_eq!(state.avi.active_streams(), 3);

        let release_video = avi_test_release_frame(video_handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_video,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert!(state.avi.stream(video_handle).is_none());
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_video,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let invalid_release = avi_test_release_frame(0xdead_beef);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &invalid_release,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(state.avi.active_streams(), 2);
        assert!(state.avi.stream(audio_handle).is_some());
        assert!(state.avi.stream(first_handle).is_some());

        let release_audio = avi_test_release_frame(audio_handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_audio,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let release_first = avi_test_release_frame(first_handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_first,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert!(state.avi.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn avi_stream_open_rejects_malformed_files_and_missing_paths() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-invalid-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("broken.avi"), b"not an avi").unwrap();
        std::fs::write(video_dir.join("valid.avi"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"broken.avi\0").unwrap();
        io.write_u32(0x200, 0xdead_beef).unwrap();
        let broken_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &broken_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADFORMAT)
        );
        assert_eq!(io.read_u32(0x200).unwrap(), 0);
        assert!(state.avi.is_empty());

        io.write_bytes(0x140, b"missing.avi\0").unwrap();
        io.write_u32(0x208, 0xdead_beef).unwrap();
        let missing_frame = avi_test_open_frame(0x208, 0x140, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &missing_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_FILEOPEN)
        );
        assert_eq!(io.read_u32(0x208).unwrap(), 0);

        io.write_bytes(0x180, b"valid.avi\0").unwrap();
        let null_output_frame = avi_test_open_frame(0, 0x180, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &identity,
                    target,
                    &null_output_frame,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert!(state.avi.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn avi_stream_info_reports_video_and_audio_metadata() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-info-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("info.avi"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let info_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamInfoA".into()));
        let info_target = registry.target_address(&info_identity).unwrap();
        let release_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamRelease".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"info.avi\0").unwrap();
        io.write_u32(0x200, 0).unwrap();
        let video_open = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &video_open, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let video_handle = io.read_u32(0x200).unwrap();

        io.write_u32(0x204, 0).unwrap();
        let audio_open = avi_test_open_frame(0x204, 0x100, *b"auds", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &audio_open, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let audio_handle = io.read_u32(0x204).unwrap();
        assert_ne!(video_handle, audio_handle);

        let info_len = crate::avi::AVISTREAMINFOA_LEN;
        assert_eq!(info_len, 140);
        io.write_bytes(0x300, &[0xcc; crate::avi::AVISTREAMINFOA_LEN])
            .unwrap();
        let video_info_frame = avi_test_info_frame(video_handle, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &video_info_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let video_info = io.read_bytes(0x300, info_len).unwrap();
        assert_eq!(&video_info[0..4], b"vids");
        assert_eq!(&video_info[4..8], b"cvid");
        assert_eq!(avi_test_u32(&video_info, 8), 0x0001_0000);
        assert_eq!(&video_info[12..20], &[0u8; 8]);
        assert_eq!(avi_test_u32(&video_info, 20), 1_001);
        assert_eq!(avi_test_u32(&video_info, 24), 30_000);
        assert_eq!(avi_test_u32(&video_info, 28), 2);
        assert_eq!(avi_test_u32(&video_info, 32), 10);
        assert_eq!(avi_test_u32(&video_info, 36), 0);
        assert_eq!(avi_test_u32(&video_info, 40), 0);
        assert_eq!(avi_test_u32(&video_info, 44), 0);
        assert_eq!(avi_test_u32(&video_info, 48), 0);
        assert_eq!(avi_test_u32(&video_info, 52), 0);
        assert_eq!(avi_test_u32(&video_info, 56), 0);
        assert_eq!(avi_test_u32(&video_info, 60), 320);
        assert_eq!(avi_test_u32(&video_info, 64), 240);
        assert!(video_info[68..].iter().all(|byte| *byte == 0));

        io.write_bytes(0x400, &[0xcc; crate::avi::AVISTREAMINFOA_LEN])
            .unwrap();
        let audio_info_frame = avi_test_info_frame(audio_handle, 0x400, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &audio_info_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let audio_info = io.read_bytes(0x400, info_len).unwrap();
        assert_eq!(&audio_info[0..4], b"auds");
        assert_eq!(&audio_info[4..8], b"PCM ");
        assert_eq!(avi_test_u32(&audio_info, 8), 1);
        assert_eq!(&audio_info[12..20], &[0u8; 8]);
        assert_eq!(avi_test_u32(&audio_info, 20), 1);
        assert_eq!(avi_test_u32(&audio_info, 24), 22_050);
        assert_eq!(avi_test_u32(&audio_info, 28), 5);
        assert_eq!(avi_test_u32(&audio_info, 32), 44_100);
        assert_eq!(avi_test_u32(&audio_info, 36), 0);
        assert_eq!(avi_test_u32(&audio_info, 40), 0);
        assert_eq!(avi_test_u32(&audio_info, 44), 0);
        assert_eq!(avi_test_u32(&audio_info, 48), 4);
        assert!(audio_info[52..68].iter().all(|byte| *byte == 0));
        assert!(audio_info[68..].iter().all(|byte| *byte == 0));

        io.write_bytes(0x500, &[0xcc; crate::avi::AVISTREAMINFOA_LEN + 8])
            .unwrap();
        let large_frame = avi_test_info_frame(video_handle, 0x500, (info_len + 8) as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &large_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_bytes(0x500, info_len).unwrap(), video_info);
        assert_eq!(io.read_bytes(0x500 + info_len as u32, 8).unwrap(), [0xcc; 8]);

        for handle in [video_handle, audio_handle] {
            let release_frame = avi_test_release_frame(handle);
            assert_eq!(
                registry
                    .invoke_with_io(
                        &release_identity,
                        release_target,
                        &release_frame,
                        &mut state,
                        &mut io
                    )
                    .unwrap(),
                ProviderReturn::U32(0)
            );
        }
        assert!(state.avi.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn avi_stream_info_rejects_invalid_inputs_without_partial_writes() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-avi-info-invalid-{unique}"));
        let video_dir = root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("info.avi"), avi_test_fixture()).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_avifil32(&mut registry).unwrap();
        let open_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamOpenFromFileA".into()),
        );
        let open_target = registry.target_address(&open_identity).unwrap();
        let info_identity =
            ImportIdentity::new("AVIFIL32.dll", ImportSymbol::Name("AVIStreamInfoA".into()));
        let info_target = registry.target_address(&info_identity).unwrap();
        let release_identity = ImportIdentity::new(
            "AVIFIL32.dll",
            ImportSymbol::Name("AVIStreamRelease".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        let mut state = CrtState::default();
        state.asset_root = Some(root.clone());
        state.main_module_base = 0x0040_0000;
        state
            .module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let mut io = DdrawTestIo::new(0x1000);

        io.write_bytes(0x100, b"info.avi\0").unwrap();
        io.write_u32(0x200, 0).unwrap();
        let open_frame = avi_test_open_frame(0x200, 0x100, *b"vids", 0);
        assert_eq!(
            registry
                .invoke_with_io(&open_identity, open_target, &open_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let handle = io.read_u32(0x200).unwrap();

        let info_len = crate::avi::AVISTREAMINFOA_LEN;
        let sentinel = vec![0x5a; info_len + 16];
        io.write_bytes(0x300, &sentinel).unwrap();

        let invalid_handle = avi_test_info_frame(0xdead_beef, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &invalid_handle, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        assert_eq!(
            io.read_bytes(0x300, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        let null_output = avi_test_info_frame(handle, 0, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &null_output, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADPARAM)
        );
        assert_eq!(
            io.read_bytes(0x300, sentinel.len()).unwrap().as_slice(),
            sentinel.as_slice()
        );

        for size in [0, (info_len - 1) as u32, u32::MAX] {
            let short_frame = avi_test_info_frame(handle, 0x300, size);
            assert_eq!(
                registry
                    .invoke_with_io(&info_identity, info_target, &short_frame, &mut state, &mut io)
                    .unwrap(),
                ProviderReturn::U32(AVIERR_BADSIZE)
            );
            assert_eq!(
                io.read_bytes(0x300, sentinel.len()).unwrap().as_slice(),
                sentinel.as_slice()
            );
        }

        let valid_frame = avi_test_info_frame(handle, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &valid_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.read_bytes(0x300, 4).unwrap(), b"vids");

        let release_frame = avi_test_release_frame(handle);
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &release_frame,
                    &mut state,
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        let released_frame = avi_test_info_frame(handle, 0x300, info_len as u32);
        assert_eq!(
            registry
                .invoke_with_io(&info_identity, info_target, &released_frame, &mut state, &mut io)
                .unwrap(),
            ProviderReturn::U32(AVIERR_BADHANDLE)
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn winmm_optional_audio_devices_fail_without_trapping_guest_startup() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_winmm(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("WINMM.dll", ImportSymbol::Name("mciSendCommandA".into()));
        let target = registry.target_address(&identity).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0, 0x0806, 0x0d, 0x100],
        };
        assert_eq!(
            registry
                .invoke(&identity, target, &frame, &mut CrtState::default())
                .unwrap(),
            ProviderReturn::U32(257)
        );

        let error_string =
            ImportIdentity::new("WINMM.dll", ImportSymbol::Name("mciGetErrorStringA".into()));
        let error_target = registry.target_address(&error_string).unwrap();
        let mut io = DdrawTestIo::new(0x1000);
        let error_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![257, 0x200, 64],
        };
        assert_eq!(
            registry
                .invoke_with_io(
                    &error_string,
                    error_target,
                    &error_frame,
                    &mut CrtState::default(),
                    &mut io
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            io.read_bytes(0x200, b"Invalid device ID.".len() + 1)
                .unwrap(),
            b"Invalid device ID.\0"
        );

        let num_devs = ImportIdentity::new("WINMM.dll", ImportSymbol::Name("auxGetNumDevs".into()));
        let num_target = registry.target_address(&num_devs).unwrap();
        let empty = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        assert_eq!(
            registry
                .invoke(&num_devs, num_target, &empty, &mut CrtState::default())
                .unwrap(),
            ProviderReturn::U32(0)
        );
    }

    #[test]
    fn initial_synthetic_messages_target_visible_top_level_menu_window() {
        let mut state = CrtState::default();
        let child = 0x1000;
        let frame = 0x2000;
        state.window_proc.insert(child, 0x0040_1000);
        state.window_style.insert(child, 0x4000_0000);
        state.window_parent.insert(child, frame);
        state.window_proc.insert(frame, 0x0040_2000);
        state.window_style.insert(frame, 0x00cf_0000);
        state.window_visible.insert(frame, true);
        state.window_menu.insert(frame, 0x7200_0001);

        assert_eq!(initial_message_window(&state), Some(frame));
    }

    #[test]
    fn startup_message_target_waits_for_top_level_instead_of_child_only() {
        let mut state = CrtState::default();
        let child = 0x1000;
        state.window_proc.insert(child, 0x0040_1000);
        state.window_style.insert(child, 0x4000_0000);
        state.window_parent.insert(child, 0x2000);

        assert_eq!(initial_message_window(&state), None);
        seed_synthetic_messages(&mut state);
        assert!(!state.synthetic_messages_sent);
        assert!(state.message_queue.is_empty());
    }

    #[test]
    fn startup_messages_are_not_consumed_before_any_window_exists() {
        let mut state = CrtState::default();
        seed_synthetic_messages(&mut state);
        assert!(!state.synthetic_messages_sent);
        assert!(state.message_queue.is_empty());

        let frame = 0x2000;
        state.window_proc.insert(frame, 0x0040_2000);
        state.window_style.insert(frame, 0x00cf_0000);
        state.window_visible.insert(frame, true);
        state.window_menu.insert(frame, 0x7200_0001);
        seed_synthetic_messages(&mut state);

        assert!(state.synthetic_messages_sent);
        assert_eq!(
            state.message_queue.front().map(|message| message.message),
            Some(0x0018)
        );
    }

    #[test]
    fn startup_messages_include_process_and_nonclient_activation_before_focus() {
        let mut state = CrtState::default();
        let frame = 0x2000;
        state.window_proc.insert(frame, 0x0040_2000);
        state.window_style.insert(frame, 0x00cf_0000);
        state.window_visible.insert(frame, true);
        state.window_menu.insert(frame, 0x7200_0001);

        seed_synthetic_messages(&mut state);
        let messages = state
            .message_queue
            .iter()
            .map(|message| message.message)
            .collect::<Vec<_>>();
        assert_eq!(
            messages,
            [0x0018, 0x001c, 0x0086, 0x0006, 0x0007, 0x0005, 0x000f]
        );
    }

    #[test]
    fn winmm_time_get_time_uses_monotonic_guest_clock() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_winmm(&mut registry).unwrap();
        let identity = ImportIdentity::new("WINMM.dll", ImportSymbol::Name("timeGetTime".into()));
        let registration = registry.registration(&identity).unwrap();
        assert_eq!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 0 }
        );
        assert_eq!(
            registration.implementation,
            InternalProvider::WinmmTimeGetTime
        );
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        let mut state = CrtState::default();
        let first = registry
            .invoke(&identity, registration.address.0, &frame, &mut state)
            .unwrap();
        let second = registry
            .invoke(&identity, registration.address.0, &frame, &mut state)
            .unwrap();
        let (ProviderReturn::U32(first), ProviderReturn::U32(second)) = (first, second) else {
            panic!("timeGetTime must return DWORD values");
        };
        assert!(second >= first);
    }

    #[test]
    fn recoil_run_message_loop_imports_have_explicit_providers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();

        let expected = [
            (
                "KERNEL32.dll",
                "SetThreadPriority",
                InternalProvider::KernelSetThreadPriority,
            ),
            (
                "USER32.dll",
                "PeekMessageA",
                InternalProvider::UserPeekMessageA,
            ),
            (
                "USER32.dll",
                "WaitMessage",
                InternalProvider::UserWaitMessage,
            ),
            (
                "USER32.dll",
                "PostQuitMessage",
                InternalProvider::UserPostQuitMessage,
            ),
            (
                "USER32.dll",
                "GetMessageA",
                InternalProvider::UserGetMessageA,
            ),
            (
                "USER32.dll",
                "TranslateMessage",
                InternalProvider::UserTranslateMessage,
            ),
            (
                "USER32.dll",
                "DispatchMessageA",
                InternalProvider::UserDispatchMessageA,
            ),
        ];
        for (module, symbol, implementation) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(symbol.into()));
            let registration = registry
                .registration(&identity)
                .unwrap_or_else(|| panic!("missing Recoil Run provider: {module}!{symbol}"));
            assert_eq!(
                registration.implementation, implementation,
                "wrong Recoil Run provider for {module}!{symbol}"
            );
        }
    }

    #[test]
    fn crt_stat_resolves_windows_asset_paths_case_insensitively() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let asset_root = std::env::temp_dir().join(format!("recoil-case-path-{unique}"));
        let video_dir = asset_root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        let video_path = video_dir.join("intro_01.avi");
        std::fs::write(&video_path, b"retail-video").unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_stat".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let guest_path = b"D:\\video\\intro_01.avi\0";
        io.write_bytes(0x40, guest_path).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x40, 0x80],
        };
        let mut crt = CrtState::default();
        crt.asset_root = Some(asset_root.clone());

        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        let stat = io.read_bytes(0x80, 36).unwrap();
        assert_eq!(u16::from_le_bytes([stat[6], stat[7]]), 0x8000);
        assert_eq!(
            u32::from_le_bytes([stat[20], stat[21], stat[22], stat[23]]),
            b"retail-video".len() as u32
        );

        std::fs::remove_dir_all(asset_root).unwrap();
    }

    #[test]
    fn open_guest_path_reads_case_insensitive_retail_asset() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("recoil-case-open-{unique}"));
        let asset_root = root.join("assets");
        let temp_root = root.join("runtime");
        let video_dir = asset_root.join("Video");
        std::fs::create_dir_all(&video_dir).unwrap();
        std::fs::write(video_dir.join("intro_01.avi"), b"retail-video").unwrap();

        let mut opened = open_guest_path_in_root(
            "D:\\video\\intro_01.avi",
            "rb",
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .unwrap();
        let mut contents = Vec::new();
        std::io::Read::read_to_end(&mut opened.file, &mut contents).unwrap();
        assert_eq!(contents, b"retail-video");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn archive_file_reader_supports_case_insensitive_open_and_end_relative_seek() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let asset_root = std::env::temp_dir().join(format!("recoil-archive-read-{unique}"));
        let archive_dir = asset_root.join("ZBD");
        std::fs::create_dir_all(&archive_dir).unwrap();
        let archive_path = archive_dir.join("zrdr.zbd");
        let archive_bytes: Vec<u8> = (0..64).map(|value| value as u8).collect();
        std::fs::write(&archive_path, &archive_bytes).unwrap();

        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let create_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("CreateFileA".into()));
        let size_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetFileSize".into()));
        let seek_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("SetFilePointer".into()));
        let read_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("ReadFile".into()));
        let close_identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("CloseHandle".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        let size_target = registry.target_address(&size_identity).unwrap();
        let seek_target = registry.target_address(&seek_identity).unwrap();
        let read_target = registry.target_address(&read_identity).unwrap();
        let close_target = registry.target_address(&close_identity).unwrap();

        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x40, b"C:\\zbd\\zrdr.zbd\0").unwrap();
        let mut crt = CrtState::default();
        crt.asset_root = Some(asset_root.clone());

        let create_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x40, 0x8000_0000, 1, 0, 3, 0x1000_0080, 0],
        };
        let handle = match registry
            .invoke_with_io(
                &create_identity,
                create_target,
                &create_frame,
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("unexpected CreateFileA result: {other:?}"),
        };
        assert_ne!(handle, u32::MAX);

        let size_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, 0],
        };
        assert_eq!(
            registry
                .invoke_with_io(&size_identity, size_target, &size_frame, &mut crt, &mut io,)
                .unwrap(),
            ProviderReturn::U32(archive_bytes.len() as u32)
        );

        let seek_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, (-8i32) as u32, 0, 2],
        };
        assert_eq!(
            registry
                .invoke_with_io(&seek_identity, seek_target, &seek_frame, &mut crt, &mut io,)
                .unwrap(),
            ProviderReturn::U32((archive_bytes.len() - 8) as u32)
        );

        let read_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle, 0x80, 8, 0x90, 0],
        };
        assert_eq!(
            registry
                .invoke_with_io(&read_identity, read_target, &read_frame, &mut crt, &mut io,)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(io.read_u32(0x90).unwrap(), 8);
        assert_eq!(
            io.read_bytes(0x80, 8).unwrap(),
            archive_bytes[archive_bytes.len() - 8..]
        );

        let close_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![handle],
        };
        assert_eq!(
            registry
                .invoke_with_io(
                    &close_identity,
                    close_target,
                    &close_frame,
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );

        std::fs::remove_dir_all(asset_root).unwrap();
    }

    #[test]
    fn unregister_class_a_refuses_live_windows_then_removes_class() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("UnregisterClassA".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x1_0020],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x10000, b"RecoilClass\0").unwrap();
        let mut crt = CrtState::default();
        crt.window_classes.insert(
            "RecoilClass".into(),
            WindowClass {
                atom: 0xc001,
                wnd_proc: 0x0040_1000,
                instance: 0x0040_0000,
                cursor: 0,
                icon: 0,
                background: 0,
                style: 0,
            },
        );
        crt.window_class.insert(0x7000_0000, "RecoilClass".into());
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x10000, 0x0040_0000],
        };

        let live_result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(live_result, ProviderReturn::U32(0));
        assert!(crt.window_classes.contains_key("RecoilClass"));

        crt.window_class.remove(&0x7000_0000);
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(1));
        assert!(!crt.window_classes.contains_key("RecoilClass"));
    }

    #[test]
    fn exit_process_reports_guest_exit_code_without_exiting_host() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("ExitProcess".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x100],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x1234],
        };

        let mut crt = CrtState::default();
        let error = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap_err();
        assert_eq!(error, DispatchError::GuestProcessExit { exit_code: 0x1234 });
    }

    #[test]
    fn mfc_dll_attach_and_pre_initapplication_imports_have_explicit_providers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        register_bootstrap_kernel32(&mut registry).unwrap();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();

        let expected = [
            (
                "KERNEL32.dll",
                "SetErrorMode",
                InternalProvider::KernelSetErrorMode,
            ),
            (
                "KERNEL32.dll",
                "GetVersion",
                InternalProvider::KernelGetVersion,
            ),
            (
                "KERNEL32.dll",
                "GetCPInfo",
                InternalProvider::KernelGetCPInfo,
            ),
            ("KERNEL32.dll", "GetOEMCP", InternalProvider::KernelGetOEMCP),
            (
                "KERNEL32.dll",
                "GetProcessVersion",
                InternalProvider::KernelGetProcessVersion,
            ),
            (
                "KERNEL32.dll",
                "GetCurrentThread",
                InternalProvider::KernelGetCurrentThread,
            ),
            (
                "KERNEL32.dll",
                "GetModuleFileNameA",
                InternalProvider::KernelGetModuleFileNameA,
            ),
            (
                "KERNEL32.dll",
                "GetSystemDirectoryA",
                InternalProvider::KernelGetSystemDirectoryA,
            ),
            (
                "KERNEL32.dll",
                "LoadLibraryA",
                InternalProvider::KernelLoadLibraryA,
            ),
            (
                "KERNEL32.dll",
                "InitializeCriticalSection",
                InternalProvider::KernelInitializeCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "EnterCriticalSection",
                InternalProvider::KernelEnterCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "LeaveCriticalSection",
                InternalProvider::KernelLeaveCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "DeleteCriticalSection",
                InternalProvider::KernelDeleteCriticalSection,
            ),
            (
                "KERNEL32.dll",
                "LocalAlloc",
                InternalProvider::KernelLocalAlloc,
            ),
            (
                "KERNEL32.dll",
                "LocalFree",
                InternalProvider::KernelLocalFree,
            ),
            ("KERNEL32.dll", "TlsAlloc", InternalProvider::KernelTlsAlloc),
            (
                "KERNEL32.dll",
                "TlsGetValue",
                InternalProvider::KernelTlsGetValue,
            ),
            (
                "KERNEL32.dll",
                "TlsSetValue",
                InternalProvider::KernelTlsSetValue,
            ),
            ("KERNEL32.dll", "TlsFree", InternalProvider::KernelTlsFree),
            ("KERNEL32.dll", "lstrcatA", InternalProvider::KernelLstrcatA),
            ("KERNEL32.dll", "lstrcpyA", InternalProvider::CrtStrcpy),
            (
                "KERNEL32.dll",
                "FindResourceA",
                InternalProvider::KernelFindResourceA,
            ),
            (
                "KERNEL32.dll",
                "GetCurrentThreadId",
                InternalProvider::KernelGetCurrentThreadId,
            ),
            ("MSVCRT.dll", "_EH_prolog", InternalProvider::CrtEhProlog),
            ("MSVCRT.dll", "_mbsrchr", InternalProvider::CrtMbsRchr),
            ("MSVCRT.dll", "_strdup", InternalProvider::CrtStrdup),
            ("MSVCRT.dll", "_initterm", InternalProvider::CrtInitTerm),
            ("MSVCRT.dll", "__dllonexit", InternalProvider::CrtDllonexit),
            ("MSVCRT.dll", "malloc", InternalProvider::CrtMalloc),
            ("MSVCRT.dll", "free", InternalProvider::CrtFree),
            ("MSVCRT.dll", "memcmp", InternalProvider::CrtMemcmp),
            (
                "GDI32.dll",
                "GetDeviceCaps",
                InternalProvider::GdiGetDeviceCaps,
            ),
            (
                "USER32.dll",
                "LoadStringA",
                InternalProvider::UserLoadStringA,
            ),
            (
                "USER32.dll",
                "RegisterWindowMessageA",
                InternalProvider::UserRegisterWindowMessageA,
            ),
            (
                "USER32.dll",
                "GetSysColor",
                InternalProvider::UserGetSysColor,
            ),
            (
                "USER32.dll",
                "GetSysColorBrush",
                InternalProvider::UserGetSysColorBrush,
            ),
            (
                "USER32.dll",
                "RegisterClipboardFormatA",
                InternalProvider::UserRegisterClipboardFormatA,
            ),
            ("USER32.dll", "GetDC", InternalProvider::UserGetDC),
            ("USER32.dll", "ReleaseDC", InternalProvider::UserReleaseDC),
            (
                "USER32.dll",
                "GetSystemMetrics",
                InternalProvider::UserGetSystemMetrics,
            ),
            (
                "USER32.dll",
                "LoadCursorA",
                InternalProvider::UserLoadCursorA,
            ),
            (
                "USER32.dll",
                "GetCursorPos",
                InternalProvider::UserGetCursorPos,
            ),
            (
                "USER32.dll",
                "SetWindowsHookExA",
                InternalProvider::UserSetWindowsHookExA,
            ),
        ];

        for (module, symbol, implementation) in expected {
            let identity = ImportIdentity::new(module, ImportSymbol::Name(symbol.into()));
            let registration = registry
                .registration(&identity)
                .unwrap_or_else(|| panic!("missing MFC startup provider: {module}!{symbol}"));
            assert_eq!(
                registration.implementation, implementation,
                "wrong MFC startup provider for {module}!{symbol}"
            );
        }
    }

    struct WritableTestIo {
        bytes: Vec<u8>,
        allocations: BTreeMap<u32, u32>,
        next_allocation: u32,
    }

    impl GuestIo for WritableTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let bytes = self.read_bytes(address, 4)?;
            Ok(u32::from_le_bytes(
                bytes.try_into().expect("four-byte read"),
            ))
        }

        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }

        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let start = address as usize;
            let end = start
                .checked_add(bytes.len())
                .ok_or_else(|| "test write overflow".to_string())?;
            let destination = self
                .bytes
                .get_mut(start..end)
                .ok_or_else(|| "test write outside fixture".to_string())?;
            destination.copy_from_slice(bytes);
            Ok(())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let start = address as usize;
            let end = start
                .checked_add(length)
                .ok_or_else(|| "test read overflow".to_string())?;
            self.bytes
                .get(start..end)
                .map(|bytes| bytes.to_vec())
                .ok_or_else(|| "test read outside fixture".into())
        }

        fn allocate(&mut self, size: u32) -> Result<u32, String> {
            self.allocate_aligned(size, 8)
        }

        fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String> {
            if alignment == 0 || !alignment.is_power_of_two() {
                return Err(format!("invalid test allocation alignment {alignment:#x}"));
            }
            let size = size.max(1);
            let mask = alignment - 1;
            let address = self
                .next_allocation
                .checked_add(mask)
                .map(|value| value & !mask)
                .ok_or_else(|| "test allocation alignment overflow".to_string())?;
            let end = address
                .checked_add(size)
                .ok_or_else(|| "test allocation overflow".to_string())?;
            if end as usize > self.bytes.len() {
                self.bytes.resize(end as usize, 0);
            }
            self.allocations.insert(address, size);
            self.next_allocation = end
                .checked_add(0x10)
                .ok_or_else(|| "test allocation cursor overflow".to_string())?;
            Ok(address)
        }

        fn free(&mut self, address: u32) -> Result<(), String> {
            self.allocations
                .remove(&address)
                .map(|_| ())
                .ok_or_else(|| "free of unknown test allocation".into())
        }

        fn allocation_size(&self, address: u32) -> Result<u32, String> {
            self.allocations
                .get(&address)
                .copied()
                .ok_or_else(|| "unknown test allocation".into())
        }
    }

    #[test]
    fn wsprintf_a_formats_mfc_window_class_with_cdecl_varargs() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new("USER32.dll", ImportSymbol::Name("wsprintfA".into()));
        let target = registry.target_address(&identity).unwrap();
        assert_eq!(
            registry
                .resolve_iat_target(&identity, target)
                .unwrap()
                .convention,
            CallingConvention::Cdecl { argument_count: 2 }
        );
        let mut io = WritableTestIo {
            bytes: vec![0; 0x100],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x40, b"Afx:%x:%x\0").unwrap();
        io.write_u32(0x28, 0x0040_0000).unwrap();
        io.write_u32(0x2c, 0x83).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x5f40_9d18,
            ecx: 0,
            argument_base: 0x20,
            arguments: vec![0x60, 0x40],
        };

        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
                .unwrap(),
            ProviderReturn::U32(13)
        );
        assert_eq!(io.read_bytes(0x60, 14).unwrap(), b"Afx:400000:83\0");
    }

    #[test]
    fn live_cursor_and_nested_guest_hitboxes_use_the_same_screen_origin() {
        let mut crt=CrtState::default();
        crt.window_rect.insert(1,(-30,50,610,530));
        crt.window_rect.insert(2,(20,10,220,110));
        crt.window_rect.insert(3,(5,7,45,27));
        crt.window_rect.insert(4,(200,250,300,350));
        crt.window_style.insert(2,0x4000_0000);
        crt.window_style.insert(3,0x4000_0000);
        crt.window_style.insert(4,0x8000_0000);
        crt.window_parent.insert(2,1);
        crt.window_parent.insert(3,2);
        crt.window_parent.insert(4,1); // owned popup, not a child
        assert_eq!(window_screen_origin(&crt,3),Some((-5,67)));
        assert_eq!(window_screen_origin(&crt,4),Some((200,250)));
        update_live_client_cursor(&mut crt,1,(26,20));
        assert_eq!(crt.cursor_position,(-4,70));
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut io=WritableTestIo { bytes:vec![0;0x200],allocations:BTreeMap::new(),next_allocation:0x1000 };
        for (name,args,expected) in [
            ("GetCursorPos",vec![0x100],vec![-4,70]),
            ("ScreenToClient",vec![3,0x100],vec![1,3]),
            ("ClientToScreen",vec![3,0x100],vec![-4,70]),
            ("GetWindowRect",vec![3,0x100],vec![-5,67,35,87]),
            ("GetClientRect",vec![3,0x100],vec![0,0,40,20]),
        ] {
            let identity=ImportIdentity::new("USER32.dll",ImportSymbol::Name(name.into()));
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame {return_address:0x00401000,ecx:0,argument_base:0,arguments:args};
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(1));
            let bytes=expected.into_iter().flat_map(i32::to_le_bytes).collect::<Vec<_>>();
            assert_eq!(io.read_bytes(0x100,bytes.len()).unwrap(),bytes);
        }
        crt.window_parent.insert(2,3);
        assert_eq!(window_screen_origin(&crt,3),None);
        crt.window_parent.remove(&2);
        assert_eq!(window_screen_origin(&crt,3),None);
    }

    #[test]
    fn set_cursor_pos_updates_position_returned_by_get_cursor_pos() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let set_identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetCursorPos".into()));
        let get_identity =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetCursorPos".into()));
        let set_target = registry.target_address(&set_identity).unwrap();
        let get_target = registry.target_address(&get_identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let set_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![640, 360],
        };

        assert_eq!(
            registry
                .invoke_with_io(&set_identity, set_target, &set_frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(crt.cursor_position, (640, 360));

        let get_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x100],
        };
        assert_eq!(
            registry
                .invoke_with_io(&get_identity, get_target, &get_frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            io.read_bytes(0x100, 8).unwrap(),
            [640i32.to_le_bytes(), 360i32.to_le_bytes()].concat()
        );
    }

    #[test]
    fn mfc42_get_module_state_returns_stable_initialized_guest_storage() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_mfc42(&mut registry).unwrap();
        let identity = ImportIdentity::new("MFC42.dll", ImportSymbol::Ordinal(1168));
        let target = registry.target_address(&identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };

        let first = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        let ProviderReturn::GuestPointer(state) = first else {
            panic!("AfxGetModuleState must return a guest pointer");
        };
        assert_eq!(io.read_u32(state + 0x04).unwrap(), 0);
        assert_eq!(io.read_u32(state + 0x08).unwrap(), 0);
        assert_eq!(io.read_u32(state + 0x0c).unwrap(), 0);
        assert_eq!(io.read_u32(state + 0x14).unwrap(), 1);
        assert_eq!(io.read_u32(state + 0x38).unwrap(), 1);
        assert_eq!(io.read_u32(state + 0x1040).unwrap(), 0x421);
        assert_eq!(io.allocation_size(state).unwrap(), 0x1100);

        let second = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(second, ProviderReturn::GuestPointer(state));
        assert_eq!(crt.mfc_base_module_state, Some(state));
    }

    #[test]
    fn get_system_directory_a_writes_windows_system_path_and_reports_required_size() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetSystemDirectoryA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let buffer = 0x100u32;
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![buffer, 64],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(19));
        assert_eq!(
            io.read_bytes(buffer, 20).unwrap(),
            b"C:\\Windows\\System32\0"
        );

        let short_frame = GuestCallFrame {
            arguments: vec![buffer, 4],
            ..frame
        };
        let result = registry
            .invoke_with_io(
                &identity,
                target,
                &short_frame,
                &mut CrtState::default(),
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(20));
    }

    #[test]
    fn get_full_path_name_a_reports_capacity_and_returns_file_part() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetFullPathNameA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x20, b"zbd/m1/../interp.zbd\0").unwrap();
        let mut crt = CrtState::default();
        let mut frame = GuestCallFrame {
            return_address: 0x7801_db18,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x20, 0, 0x100, 0x40],
        };
        let expected = b"C:\\Recoil\\zbd\\interp.zbd\0";
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(expected.len() as u32)
        );
        assert_eq!(io.read_u32(0x100).unwrap(), 0);

        frame.arguments[1] = expected.len() as u32;
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(expected.len() as u32 - 1)
        );
        assert_eq!(io.read_bytes(0x100, expected.len()).unwrap(), expected);
        assert_eq!(io.read_u32(0x40).unwrap(), 0x100 + 14);
        assert_eq!(
            full_guest_path(b"D:foo", b"C:\\Recoil"),
            Some(b"D:\\foo".to_vec())
        );
        assert_eq!(
            full_guest_path(b"\\..\\zbd", b"C:\\Recoil"),
            Some(b"C:\\zbd".to_vec())
        );
    }

    #[test]
    fn get_current_directory_a_uses_guest_module_parent_and_reports_required_size() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetCurrentDirectoryA".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let buffer = 0x100u32;
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let mut crt = CrtState::default();
        crt.main_module_base = 0x0040_0000;
        crt.module_file_names
            .insert(0x0040_0000, "C:\\Recoil\\Recoil.exe".into());
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![64, buffer],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(9));
        assert_eq!(io.read_bytes(buffer, 10).unwrap(), b"C:\\Recoil\0");

        let short_frame = GuestCallFrame {
            arguments: vec![4, buffer],
            ..frame
        };
        let result = registry
            .invoke_with_io(&identity, target, &short_frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(10));

        let null_frame = GuestCallFrame {
            arguments: vec![64, 0],
            ..frame
        };
        let result = registry
            .invoke_with_io(&identity, target, &null_frame, &mut crt, &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(10));
    }

    #[test]
    fn dllonexit_appends_callback_and_grows_guest_table() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let old_begin = io.allocate(0x10).unwrap();
        for (index, callback) in [0x0040_1234, 0x0040_5678, 0x0040_9abc, 0x0040_def0]
            .into_iter()
            .enumerate()
        {
            io.write_u32(old_begin + (index as u32 * 4), callback)
                .unwrap();
        }
        let begin_pointer = 0x40;
        let end_pointer = 0x44;
        io.write_u32(begin_pointer, old_begin).unwrap();
        io.write_u32(end_pointer, old_begin + 0x10).unwrap();
        let callback = 0x0040_7890;
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![callback, begin_pointer, end_pointer],
        };
        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(callback));
        let new_begin = io.read_u32(begin_pointer).unwrap();
        let new_end = io.read_u32(end_pointer).unwrap();
        assert_ne!(new_begin, old_begin);
        assert_eq!(new_end, new_begin + 0x14);
        assert_eq!(io.read_u32(new_begin).unwrap(), 0x0040_1234);
        assert_eq!(io.read_u32(new_begin + 4).unwrap(), 0x0040_5678);
        assert_eq!(io.read_u32(new_begin + 8).unwrap(), 0x0040_9abc);
        assert_eq!(io.read_u32(new_begin + 12).unwrap(), 0x0040_def0);
        assert_eq!(io.read_u32(new_begin + 16).unwrap(), callback);
        assert_eq!(io.allocation_size(new_begin).unwrap(), 0x20);
        assert!(io.allocation_size(old_begin).is_err());
    }

    #[test]
    fn dllonexit_appends_to_preallocated_mfc_dll_table() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let malloc_identity =
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("malloc".into()));
        let dllonexit_identity =
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let malloc_target = registry.target_address(&malloc_identity).unwrap();
        let dllonexit_target = registry.target_address(&dllonexit_identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };

        // Retail MFC42's CRT attach helper calls malloc(0x80), stores the
        // returned base in both globals, then invokes _initterm callbacks.
        let mut crt = CrtState::default();
        let malloc_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x80],
        };
        let table = registry
            .invoke_with_io(
                &malloc_identity,
                malloc_target,
                &malloc_frame,
                &mut crt,
                &mut io,
            )
            .unwrap();
        let table = match table {
            ProviderReturn::U32(pointer) => pointer,
            other => panic!("malloc returned unexpected value: {other:?}"),
        };

        let begin_pointer = 0x40;
        let end_pointer = 0x44;
        io.write_u32(begin_pointer, table).unwrap();
        io.write_u32(end_pointer, table).unwrap();
        let callback = 0x0040_7890;
        let dllonexit_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![callback, begin_pointer, end_pointer],
        };

        let result = registry
            .invoke_with_io(
                &dllonexit_identity,
                dllonexit_target,
                &dllonexit_frame,
                &mut crt,
                &mut io,
            )
            .unwrap();

        assert_eq!(result, ProviderReturn::U32(callback));
        assert_eq!(io.read_u32(begin_pointer).unwrap(), table);
        assert_eq!(io.read_u32(end_pointer).unwrap(), table + 4);
        assert_eq!(io.read_u32(table).unwrap(), callback);
        assert_eq!(io.allocation_size(table).unwrap(), 0x80);
    }

    #[test]
    fn dllonexit_initializes_null_table_before_appending_callback() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let target = registry.target_address(&identity).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let begin_pointer = 0x40;
        let end_pointer = 0x44;
        io.write_u32(begin_pointer, 0).unwrap();
        io.write_u32(end_pointer, 0).unwrap();
        let callback = 0x0040_7890;
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![callback, begin_pointer, end_pointer],
        };

        let result = registry
            .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
            .unwrap();

        assert_eq!(result, ProviderReturn::U32(callback));
        let begin = io.read_u32(begin_pointer).unwrap();
        let end = io.read_u32(end_pointer).unwrap();
        assert_ne!(begin, 0);
        assert_eq!(end, begin + 4);
        assert_eq!(io.read_u32(begin).unwrap(), callback);
        assert_eq!(io.allocation_size(begin).unwrap(), 0x10);
    }

    #[test]
    fn dllonexit_rejects_half_initialized_table_without_mutating_pointers() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__dllonexit".into()));
        let target = registry.target_address(&identity).unwrap();

        for (begin, end) in [(0, 0x1000), (0x1000, 0)] {
            let mut io = WritableTestIo {
                bytes: vec![0; 0x200],
                allocations: BTreeMap::new(),
                next_allocation: 0x1000,
            };
            io.write_u32(0x40, begin).unwrap();
            io.write_u32(0x44, end).unwrap();
            let frame = GuestCallFrame {
                return_address: 0x0040_1000,
                ecx: 0,
                argument_base: 0,
                arguments: vec![0x0040_7890, 0x40, 0x44],
            };

            let result = registry
                .invoke_with_io(&identity, target, &frame, &mut CrtState::default(), &mut io)
                .unwrap();

            assert_eq!(result, ProviderReturn::U32(0));
            assert_eq!(io.read_u32(0x40).unwrap(), begin);
            assert_eq!(io.read_u32(0x44).unwrap(), end);
            assert!(io.allocations.is_empty());
        }
    }

    #[test]
    fn mfc_codepage_and_process_version_providers_match_retail_expectations() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let cp_info = ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetCPInfo".into()));
        let cp_target = registry.target_address(&cp_info).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![437, 0x80],
        };
        let result = registry
            .invoke_with_io(
                &cp_info,
                cp_target,
                &frame,
                &mut CrtState::default(),
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(1));
        let info = io.read_bytes(0x80, 20).unwrap();
        assert_eq!(u32::from_le_bytes(info[..4].try_into().unwrap()), 1);
        assert_eq!(&info[4..6], &[b'?', 0]);
        assert!(info[6..].iter().all(|byte| *byte == 0));

        let oem = ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("GetOEMCP".into()));
        let oem_frame = GuestCallFrame {
            arguments: Vec::new(),
            ..frame.clone()
        };
        assert_eq!(
            registry
                .invoke(
                    &oem,
                    registry.target_address(&oem).unwrap(),
                    &oem_frame,
                    &mut CrtState::default()
                )
                .unwrap(),
            ProviderReturn::U32(437)
        );

        let process_version = ImportIdentity::new(
            "KERNEL32.dll",
            ImportSymbol::Name("GetProcessVersion".into()),
        );
        let version_frame = GuestCallFrame {
            arguments: vec![0],
            ..frame
        };
        assert_eq!(
            registry
                .invoke(
                    &process_version,
                    registry.target_address(&process_version).unwrap(),
                    &version_frame,
                    &mut CrtState::default(),
                )
                .unwrap(),
            ProviderReturn::U32(0x0004_0000)
        );
    }

    #[test]
    fn kernel_heap_providers_allocate_free_and_destroy_guest_memory() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let heap_create = identity("HeapCreate");
        let heap_alloc = identity("HeapAlloc");
        let heap_realloc = identity("HeapReAlloc");
        let heap_free = identity("HeapFree");
        let heap_destroy = identity("HeapDestroy");
        let target = |identity: &ImportIdentity| registry.target_address(identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let heap = match registry
            .invoke_with_io(
                &heap_create,
                target(&heap_create),
                &frame(vec![0, 0x1000, 0]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(heap) if heap != 0 => heap,
            other => panic!("unexpected HeapCreate result: {other:?}"),
        };
        let pointer = match registry
            .invoke_with_io(
                &heap_alloc,
                target(&heap_alloc),
                &frame(vec![heap, 0, 0x20]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(pointer) if pointer != 0 => pointer,
            other => panic!("unexpected HeapAlloc result: {other:?}"),
        };
        assert_eq!(io.allocation_size(pointer).unwrap(), 0x20);
        io.write_bytes(pointer, &[0xa5; 0x20]).unwrap();
        let realloc = |flags, input, size, crt: &mut CrtState, io: &mut WritableTestIo| {
            registry
                .invoke_with_io(
                    &heap_realloc,
                    target(&heap_realloc),
                    &frame(vec![heap, flags, input, size]),
                    crt,
                    io,
                )
                .unwrap()
        };
        assert_eq!(
            realloc(0x10, pointer, 0x40, &mut crt, &mut io),
            ProviderReturn::U32(0)
        );
        assert_eq!(io.allocation_size(pointer).unwrap(), 0x20);
        let replacement = match realloc(0x8, pointer, 0x40, &mut crt, &mut io) {
            ProviderReturn::U32(new) if new != 0 && new != pointer => new,
            other => panic!("unexpected HeapReAlloc result: {other:?}"),
        };
        assert!(io.allocation_size(pointer).is_err());
        assert_eq!(io.read_bytes(replacement, 0x20).unwrap(), [0xa5; 0x20]);
        assert_eq!(io.read_bytes(replacement + 0x20, 0x20).unwrap(), [0; 0x20]);
        let pointer = replacement;
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_free,
                    target(&heap_free),
                    &frame(vec![heap, 0, pointer]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_free,
                    target(&heap_free),
                    &frame(vec![heap, 0, pointer]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_destroy,
                    target(&heap_destroy),
                    &frame(vec![heap]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &heap_alloc,
                    target(&heap_alloc),
                    &frame(vec![heap, 0, 8]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 6);
    }

    #[test]
    fn virtual_alloc_reserves_commits_and_releases_guest_ranges() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let virtual_alloc = identity("VirtualAlloc");
        let virtual_free = identity("VirtualFree");
        let target = |identity: &ImportIdentity| registry.target_address(identity).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x10000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let base = match registry
            .invoke_with_io(
                &virtual_alloc,
                target(&virtual_alloc),
                &frame(vec![0, 0x2001, 0x2000, 4]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(base) if base != 0 => base,
            other => panic!("unexpected VirtualAlloc reserve result: {other:?}"),
        };
        assert_eq!(base & 0xffff, 0);
        assert_eq!(base, 0x10000);
        assert_eq!(io.allocation_size(base).unwrap(), 0x3000);
        assert_eq!(
            crt.virtual_allocations.get(&base),
            Some(&VirtualRegion {
                reserved_size: 0x3000,
                committed_pages: BTreeSet::new(),
            })
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    target(&virtual_alloc),
                    &frame(vec![base + 0x1000, 0x1000, 0x1000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(base + 0x1000)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::from([base + 0x1000])
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    target(&virtual_alloc),
                    &frame(vec![base + 0x2000, 0x2000, 0x1000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 487);
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::from([base + 0x1000])
        );
        io.write_u32(base + 0x1000, 0xdead_beef).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    target(&virtual_free),
                    &frame(vec![base + 0x1000, 0x1000, 0x4000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::new()
        );
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    target(&virtual_free),
                    &frame(vec![base, 0x3000, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    target(&virtual_free),
                    &frame(vec![base, 0, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(crt.virtual_allocations.is_empty());
        assert_eq!(
            io.allocation_size(base).unwrap_err(),
            "unknown test allocation"
        );
    }

    #[test]
    fn virtual_alloc_aligns_reservations_and_tracks_commit_and_decommit_pages() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let virtual_alloc = identity("VirtualAlloc");
        let virtual_free = identity("VirtualFree");
        let virtual_alloc_target = registry.target_address(&virtual_alloc).unwrap();
        let virtual_free_target = registry.target_address(&virtual_free).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x50000],
            allocations: BTreeMap::new(),
            next_allocation: 0x10010,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };

        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    virtual_alloc_target,
                    &frame(vec![0, 0x2001, 0x2000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0x20000)
        );
        let base = 0x20000u32;
        assert_eq!(base & 0xffff, 0);
        assert_eq!(io.allocation_size(base).unwrap(), 0x3000);
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::new()
        );
        for offset in [0x1000, 0x2000] {
            assert_eq!(
                registry
                    .invoke_with_io(
                        &virtual_alloc,
                        virtual_alloc_target,
                        &frame(vec![base + offset, 0x1000, 0x1000, 4]),
                        &mut crt,
                        &mut io,
                    )
                    .unwrap(),
                ProviderReturn::U32(base + offset)
            );
        }
        let both = BTreeSet::from([base + 0x1000, base + 0x2000]);
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            both
        );
        io.write_u32(base + 0x1000, 0x1122_3344).unwrap();
        io.write_u32(base + 0x2000, 0x5566_7788).unwrap();

        // An unaligned two-byte range crossing a page boundary decommits both
        // pages that contain bytes in the requested range.
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![base + 0x1fff, 2, 0x4000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            BTreeSet::new()
        );
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(io.read_u32(base + 0x2000).unwrap(), 0);

        // Recommit pages and verify the decommitted contents stay zero.
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_alloc,
                    virtual_alloc_target,
                    &frame(vec![base + 0x1000, 0x2000, 0x1000, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(base + 0x1000)
        );
        assert_eq!(
            crt.virtual_allocations.get(&base).unwrap().committed_pages,
            both
        );
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(io.read_u32(base + 0x2000).unwrap(), 0);

        // A zero-size decommit at the reservation base decommits the whole
        // reservation, including every currently committed page.
        io.write_u32(base + 0x1000, 0x1122_3344).unwrap();
        io.write_u32(base + 0x2000, 0x5566_7788).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![base, 0, 0x4000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(crt
            .virtual_allocations
            .get(&base)
            .unwrap()
            .committed_pages
            .is_empty());
        assert_eq!(io.read_u32(base + 0x1000).unwrap(), 0);
        assert_eq!(io.read_u32(base + 0x2000).unwrap(), 0);

        // A reserve+commit allocation also receives a 64 KiB aligned base and commits each page.
        let second = match registry
            .invoke_with_io(
                &virtual_alloc,
                virtual_alloc_target,
                &frame(vec![0, 0x100, 0x3000, 4]),
                &mut crt,
                &mut io,
            )
            .unwrap()
        {
            ProviderReturn::U32(pointer) => pointer,
            other => panic!("unexpected reserve+commit result: {other:?}"),
        };
        assert_eq!(second, 0x30000);
        assert_eq!(second & 0xffff, 0);
        assert_eq!(io.allocation_size(second).unwrap(), 0x1000);
        assert_eq!(
            crt.virtual_allocations
                .get(&second)
                .unwrap()
                .committed_pages,
            BTreeSet::from([second])
        );

        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![second, 0x1000, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
        assert!(crt.virtual_allocations.contains_key(&second));
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![second, 0, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(!crt.virtual_allocations.contains_key(&second));
        assert_eq!(
            registry
                .invoke_with_io(
                    &virtual_free,
                    virtual_free_target,
                    &frame(vec![base, 0, 0x8000]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(crt.virtual_allocations.is_empty());
    }

    #[test]
    fn environment_string_blocks_are_double_nul_and_freed_once() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let empty_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: Vec::new(),
        };
        for (get_name, free_name, width) in [
            ("GetEnvironmentStrings", "FreeEnvironmentStringsA", 2usize),
            ("GetEnvironmentStringsW", "FreeEnvironmentStringsW", 4usize),
        ] {
            let get = identity(get_name);
            let free = identity(free_name);
            let get_target = registry.target_address(&get).unwrap();
            let free_target = registry.target_address(&free).unwrap();
            let pointer = match registry
                .invoke_with_io(&get, get_target, &empty_frame, &mut crt, &mut io)
                .unwrap()
            {
                ProviderReturn::U32(pointer) if pointer != 0 => pointer,
                other => panic!("unexpected {get_name} result: {other:?}"),
            };
            assert_eq!(io.read_bytes(pointer, width).unwrap(), vec![0u8; width]);
            let free_frame = GuestCallFrame {
                arguments: vec![pointer],
                ..empty_frame.clone()
            };
            assert_eq!(
                registry
                    .invoke_with_io(&free, free_target, &free_frame, &mut crt, &mut io)
                    .unwrap(),
                ProviderReturn::U32(1)
            );
            assert_eq!(
                registry
                    .invoke_with_io(&free, free_target, &free_frame, &mut crt, &mut io)
                    .unwrap(),
                ProviderReturn::U32(0)
            );
            assert_eq!(crt.last_error, 6);
        }
        assert!(crt.environment_blocks.is_empty());
        assert!(io.allocations.is_empty());
    }

    #[test]
    fn wide_and_multibyte_conversions_round_trip_bootstrap_strings() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let acp = identity("GetACP");
        let wide_to_ansi = identity("WideCharToMultiByte");
        let ansi_to_wide = identity("MultiByteToWideChar");
        let acp_target = registry.target_address(&acp).unwrap();
        let wide_target = registry.target_address(&wide_to_ansi).unwrap();
        let ansi_target = registry.target_address(&ansi_to_wide).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        assert_eq!(
            registry
                .invoke(&acp, acp_target, &frame(vec![]), &mut crt)
                .unwrap(),
            ProviderReturn::U32(1252)
        );
        io.write_bytes(0x80, b"A\0b\0\0\0").unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![0, 0, 0x80, u32::MAX, 0, 0, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![0, 0, 0x80, u32::MAX, 0x100, 3, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(io.read_bytes(0x100, 3).unwrap(), vec![b'A', b'b', 0]);
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![0, 0, 0x80, u32::MAX, 0x100, 2, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 122);
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![65001, 0, 0x80, u32::MAX, 0, 0, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![0, 0, 0x100, u32::MAX, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![0, 0, 0x100, u32::MAX, 0x180, 3]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            io.read_bytes(0x180, 6).unwrap(),
            vec![b'A', 0, b'b', 0, 0, 0]
        );
    }

    #[test]
    fn codepage_conversion_uses_cp1252_and_cp437_tables_and_reports_defaults() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let wide_to_ansi = identity("WideCharToMultiByte");
        let ansi_to_wide = identity("MultiByteToWideChar");
        let wide_target = registry.target_address(&wide_to_ansi).unwrap();
        let ansi_target = registry.target_address(&ansi_to_wide).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };

        // UTF-16: Euro, U+00E9, unrepresentable U+0100, NUL.
        let wide_source = [0x20acu16, 0x00e9, 0x0100, 0x0000];
        let mut wide_bytes = Vec::new();
        for unit in wide_source {
            wide_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        io.write_bytes(0x80, &wide_bytes).unwrap();
        io.write_bytes(0x60, b"!").unwrap();
        io.write_u32(0x200, 0).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![1252, 0, 0x80, 4, 0x100, 8, 0x60, 0x200]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x100, 4).unwrap(), vec![0x80, 0xe9, b'!', 0]);
        assert_eq!(io.read_u32(0x200).unwrap(), 1);

        // CP1252 undefined byte 0x81 round-trips through the private-use C1 value.
        io.write_bytes(0x120, &[0x80, 0xe9, 0x81, 0x00]).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![1252, 0, 0x120, 4, 0x180, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(
            io.read_bytes(0x180, 8).unwrap(),
            [0xac, 0x20, 0xe9, 0x00, 0x81, 0x00, 0x00, 0x00].to_vec()
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![1252, 0, 0x180, 4, 0x1c0, 8, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x1c0, 4).unwrap(), vec![0x80, 0xe9, 0x81, 0]);

        // CP437: 0x82 -> U+00E9, 0xA0 -> U+00E1, 0xFF -> U+00A0.
        io.write_bytes(0x140, &[0x82, 0xa0, 0xff, 0x00]).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![1, 0, 0x140, 4, 0x1e0, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(
            io.read_bytes(0x1e0, 8).unwrap(),
            [0xe9, 0x00, 0xe1, 0x00, 0xa0, 0x00, 0x00, 0x00].to_vec()
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![437, 0, 0x1e0, 4, 0x220, 8, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x220, 4).unwrap(), vec![0x82, 0xa0, 0xff, 0]);

        // Unsupported legacy code pages fail closed.
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide_to_ansi,
                    wide_target,
                    &frame(vec![932, 0, 0x80, 4, 0x100, 8, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi_to_wide,
                    ansi_target,
                    &frame(vec![932, 0, 0x120, 4, 0x180, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
    }

    #[test]
    fn standard_handle_providers_report_character_devices() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let get_std = identity("GetStdHandle");
        let set_std = identity("SetStdHandle");
        let get_type = identity("GetFileType");
        let set_count = identity("SetHandleCount");
        let get_std_target = registry.target_address(&get_std).unwrap();
        let set_std_target = registry.target_address(&set_std).unwrap();
        let get_type_target = registry.target_address(&get_type).unwrap();
        let set_count_target = registry.target_address(&set_count).unwrap();
        let mut crt = CrtState::default();
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let mut handles = Vec::new();
        for identifier in [0xffff_fff6u32, 0xffff_fff5, 0xffff_fff4] {
            let handle = match registry
                .invoke(&get_std, get_std_target, &frame(vec![identifier]), &mut crt)
                .unwrap()
            {
                ProviderReturn::U32(handle) if handle != u32::MAX => handle,
                other => panic!("unexpected GetStdHandle result: {other:?}"),
            };
            assert_eq!(
                registry
                    .invoke(&get_type, get_type_target, &frame(vec![handle]), &mut crt,)
                    .unwrap(),
                ProviderReturn::U32(2)
            );
            handles.push(handle);
        }
        assert_eq!(handles[0], handles[1].wrapping_sub(4));
        assert_eq!(
            registry
                .invoke(&get_std, get_std_target, &frame(vec![0x1234]), &mut crt,)
                .unwrap(),
            ProviderReturn::U32(u32::MAX)
        );
        assert_eq!(crt.last_error, 6);
        assert_eq!(
            registry
                .invoke(
                    &set_std,
                    set_std_target,
                    &frame(vec![0xffff_fff5, 0x2222]),
                    &mut crt,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            registry
                .invoke(
                    &get_std,
                    get_std_target,
                    &frame(vec![0xffff_fff5]),
                    &mut crt,
                )
                .unwrap(),
            ProviderReturn::U32(0x2222)
        );
        assert_eq!(
            registry
                .invoke(&get_type, get_type_target, &frame(vec![0x2222]), &mut crt,)
                .unwrap(),
            ProviderReturn::U32(2)
        );
        assert_eq!(
            registry
                .invoke(&set_count, set_count_target, &frame(vec![32]), &mut crt,)
                .unwrap(),
            ProviderReturn::U32(32)
        );
    }

    #[test]
    fn get_string_type_providers_classify_bootstrap_characters() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let wide = identity("GetStringTypeW");
        let ansi = identity("GetStringTypeA");
        let wide_target = registry.target_address(&wide).unwrap();
        let ansi_target = registry.target_address(&ansi).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let wide_text = "A1 !\n";
        let mut wide_bytes = Vec::new();
        for unit in wide_text.encode_utf16() {
            wide_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        wide_bytes.extend_from_slice(&[0, 0]);
        io.write_bytes(0x80, &wide_bytes).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide,
                    wide_target,
                    &frame(vec![1, 0x80, u32::MAX, 0x100]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        let wide_result = io
            .read_bytes(0x100, wide_text.encode_utf16().count() * 2 + 2)
            .unwrap();
        let words: Vec<u16> = wide_result
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        assert_eq!(words[0], 0x0381); // A: upper | xdigit | alpha | defined
        assert_eq!(words[1], 0x0284); // 1: digit | xdigit | defined
        assert_eq!(words[2], 0x0248); // space: space | blank | defined
        assert_eq!(words[3], 0x0210); // !: punct | defined
        assert_eq!(words[4], 0x0228); // newline: space | cntrl | defined
        io.write_bytes(0x180, b"A1 \0").unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0x0409, 1, 0x180, u32::MAX, 0x200]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert_eq!(
            io.read_bytes(0x200, 8).unwrap(),
            vec![0x81, 0x03, 0x84, 0x02, 0x48, 0x02, 0x20, 0x02]
        );
    }

    #[test]
    fn lcmap_string_providers_case_map_and_size_strings() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity =
            |name: &str| ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name(name.into()));
        let ansi = identity("LCMapStringA");
        let wide = identity("LCMapStringW");
        let ansi_target = registry.target_address(&ansi).unwrap();
        let wide_target = registry.target_address(&wide).unwrap();
        let mut crt = CrtState::default();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x400],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        io.write_bytes(0x80, b"AbC\0").unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0x100, 0x80, u32::MAX, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0x100, 0x80, u32::MAX, 0x100, 4]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(4)
        );
        assert_eq!(io.read_bytes(0x100, 4).unwrap(), b"abc\0");
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0x200, 0x100, 3, 0x140, 2]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 122);
        io.write_bytes(0x180, &[b'A', 0, b'b', 0, 0, 0]).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide,
                    wide_target,
                    &frame(vec![0, 0x200, 0x180, u32::MAX, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &wide,
                    wide_target,
                    &frame(vec![0, 0x200, 0x180, u32::MAX, 0x200, 3]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(3)
        );
        assert_eq!(
            io.read_bytes(0x200, 6).unwrap(),
            vec![b'A', 0, b'B', 0, 0, 0]
        );
        assert_eq!(
            registry
                .invoke_with_io(
                    &ansi,
                    ansi_target,
                    &frame(vec![0, 0, 0x80, 4, 0, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.last_error, 87);
        // CP1252 sharp-s must not expand in the legacy CRT case table.
        io.write_bytes(0x180, &[0xdf, 0, b'a', 0]).unwrap();
        assert_eq!(registry.invoke_with_io(&wide, wide_target,
            &frame(vec![0, 0x200, 0x180, 2, 0x200, 2]), &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(2));
        assert_eq!(io.read_bytes(0x200, 4).unwrap(), vec![0xdf, 0, b'A', 0]);

    }

    #[test]
    fn registered_window_messages_and_clipboard_formats_are_stable() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let message = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("RegisterWindowMessageA".into()),
        );
        let clipboard = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("RegisterClipboardFormatA".into()),
        );
        let message_target = registry.target_address(&message).unwrap();
        let clipboard_target = registry.target_address(&clipboard).unwrap();
        let mut io = WritableTestIo {
            bytes: vec![0; 0x200],
            allocations: BTreeMap::new(),
            next_allocation: 0x1000,
        };
        io.write_bytes(0x80, b"AfxWndProc\\0").unwrap();
        io.write_bytes(0xa0, b"AfxSendMsg\\0").unwrap();
        io.write_bytes(0xc0, b"Rich Text Format\\0").unwrap();
        let mut crt = CrtState::default();
        let call = |pointer| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![pointer],
        };
        let first = registry
            .invoke_with_io(&message, message_target, &call(0x80), &mut crt, &mut io)
            .unwrap();
        let same = registry
            .invoke_with_io(&message, message_target, &call(0x80), &mut crt, &mut io)
            .unwrap();
        let second = registry
            .invoke_with_io(&message, message_target, &call(0xa0), &mut crt, &mut io)
            .unwrap();
        assert_eq!(first, same);
        assert_eq!(first, ProviderReturn::U32(0xc000));
        assert_eq!(second, ProviderReturn::U32(0xc001));

        let format = registry
            .invoke_with_io(&clipboard, clipboard_target, &call(0xc0), &mut crt, &mut io)
            .unwrap();
        assert_eq!(format, ProviderReturn::U32(0xc000));
    }

    #[test]
    fn mfc_system_colors_and_desktop_dc_are_available() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let color = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSysColor".into()));
        let brush =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSysColorBrush".into()));
        let get_dc = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetDC".into()));
        let get_caps = ImportIdentity::new("GDI32.dll", ImportSymbol::Name("GetDeviceCaps".into()));
        let release_dc = ImportIdentity::new("USER32.dll", ImportSymbol::Name("ReleaseDC".into()));
        let frame = |arguments| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        assert_eq!(
            registry
                .invoke(
                    &color,
                    registry.target_address(&color).unwrap(),
                    &frame(vec![15]),
                    &mut crt
                )
                .unwrap(),
            ProviderReturn::U32(0x00c0_c0c0)
        );
        let brush_handle = match registry
            .invoke(
                &brush,
                registry.target_address(&brush).unwrap(),
                &frame(vec![15]),
                &mut crt,
            )
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("unexpected brush result: {other:?}"),
        };
        assert_eq!(
            crt.gdi_objects.get(&brush_handle),
            Some(&GdiObject::Brush(0x00c0_c0c0))
        );

        let hdc = match registry
            .invoke(
                &get_dc,
                registry.target_address(&get_dc).unwrap(),
                &frame(vec![0]),
                &mut crt,
            )
            .unwrap()
        {
            ProviderReturn::U32(handle) => handle,
            other => panic!("unexpected GetDC result: {other:?}"),
        };
        assert_ne!(hdc, 0);
        assert!(matches!(
            crt.gdi_objects.get(&hdc),
            Some(GdiObject::Dc(GdiDc {
                hwnd: 0,
                is_window_dc: false,
                ..
            }))
        ));
        assert_eq!(
            registry
                .invoke(
                    &get_caps,
                    registry.target_address(&get_caps).unwrap(),
                    &frame(vec![hdc, 88]),
                    &mut crt
                )
                .unwrap(),
            ProviderReturn::U32(96)
        );
        assert_eq!(
            registry
                .invoke(
                    &release_dc,
                    registry.target_address(&release_dc).unwrap(),
                    &frame(vec![0, hdc]),
                    &mut crt
                )
                .unwrap(),
            ProviderReturn::U32(1)
        );
        assert!(!crt.gdi_objects.contains_key(&hdc));
    }

    struct MenuTestIo {
        bytes: Vec<u8>,
    }

    impl GuestIo for MenuTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let bytes = self.read_bytes(address, 4)?;
            Ok(u32::from_le_bytes(
                bytes.try_into().expect("four-byte read"),
            ))
        }

        fn write_u32(&mut self, _address: u32, _value: u32) -> Result<(), String> {
            Err("menu test memory is read-only".into())
        }

        fn write_bytes(&mut self, _address: u32, _bytes: &[u8]) -> Result<(), String> {
            Err("menu test memory is read-only".into())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let start = address as usize;
            let end = start
                .checked_add(length)
                .ok_or_else(|| "menu test read overflow".to_string())?;
            self.bytes
                .get(start..end)
                .map(|bytes| bytes.to_vec())
                .ok_or_else(|| "menu test read outside fixture".into())
        }

        fn allocate(&mut self, _size: u32) -> Result<u32, String> {
            Err("menu test memory is read-only".into())
        }

        fn allocate_aligned(&mut self, _size: u32, _alignment: u32) -> Result<u32, String> {
            Err("menu test memory is read-only".into())
        }

        fn free(&mut self, _address: u32) -> Result<(), String> {
            Err("menu test memory is read-only".into())
        }

        fn allocation_size(&self, _address: u32) -> Result<u32, String> {
            Err("menu test memory is read-only".into())
        }
    }

    fn append_menu_word(bytes: &mut Vec<u8>, value: u16) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn append_menu_item(bytes: &mut Vec<u8>, flags: u16, id: u16, text: &str) {
        append_menu_word(bytes, flags);
        append_menu_word(bytes, id);
        for unit in text.encode_utf16() {
            append_menu_word(bytes, unit);
        }
        append_menu_word(bytes, 0);
    }

    #[test]
    fn find_window_a_matches_registered_top_level_class() {
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.window_class.insert(hwnd, "recoilclass".into());
        crt.window_text.insert(hwnd, "recoil".into());

        let mut bytes = vec![0u8; 0x1_0140];
        bytes[0x1_0100..0x1_010c].copy_from_slice(b"RecoilClass\0");
        let io = MenuTestIo { bytes };

        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0), Ok(hwnd));
        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0120), Ok(0));
    }

    #[test]
    fn find_window_a_honors_title_and_ignores_child_windows() {
        let mut crt = CrtState::default();
        let main = 0x7000_0000;
        let child = 0x7000_0004;
        crt.window_proc.insert(main, 0x0040_1000);
        crt.window_proc.insert(child, 0x0040_2000);
        crt.window_class.insert(main, "recoilclass".into());
        crt.window_class.insert(child, "recoilclass".into());
        crt.window_text.insert(main, "Recoil".into());
        crt.window_text.insert(child, "Recoil".into());
        crt.window_parent.insert(child, main);
        crt.window_style.insert(child, 0x4000_0000); // WS_CHILD
        let owned = 0x7000_0008;
        crt.window_proc.insert(owned, 0x0040_3000);
        crt.window_class.insert(owned, "recoilclass".into());
        crt.window_text.insert(owned, "Owned".into());
        crt.window_parent.insert(owned, main); // owner, not WS_CHILD

        let mut bytes = vec![0u8; 0x1_0150];
        bytes[0x1_0100..0x1_010c].copy_from_slice(b"RECOILCLASS\0");
        bytes[0x1_0120..0x1_0127].copy_from_slice(b"recoil\0");
        bytes[0x1_0130..0x1_0136].copy_from_slice(b"other\0");
        bytes[0x1_0140..0x1_0146].copy_from_slice(b"owned\0");
        let io = MenuTestIo { bytes };

        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0120), Ok(main));
        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0130), Ok(0));
        assert_eq!(find_window_a(&crt, &io, 0, 0x1_0120), Ok(main));
        assert_eq!(find_window_a(&crt, &io, 0x1_0100, 0x1_0140), Ok(owned));
    }

    #[test]
    fn find_window_a_supports_registered_class_atoms() {
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.window_class.insert(hwnd, "recoilclass".into());
        crt.window_classes.insert(
            "recoilclass".into(),
            WindowClass {
                atom: 0xc001,
                wnd_proc: 0x0040_1000,
                instance: 0,
                cursor: 0,
                icon: 0,
                background: 0,
                style: 0,
            },
        );
        let io = MenuTestIo {
            bytes: vec![0; 0x140],
        };

        assert_eq!(find_window_a(&crt, &io, 0xc001, 0), Ok(hwnd));
        assert_eq!(find_window_a(&crt, &io, 0xc002, 0), Ok(0));
    }

    #[test]
    fn injected_command_sequence_parses_screen_gated_steps() {
        let commands = parse_injected_command_sequence("0x68,0x9c55@0x004f3e70,104").unwrap();
        assert_eq!(
            commands,
            VecDeque::from([
                InjectedCommand {
                    command_id: 0x68,
                    after_screen_object: None,
                },
                InjectedCommand {
                    command_id: 0x9c55,
                    after_screen_object: Some(0x004f_3e70),
                },
                InjectedCommand {
                    command_id: 104,
                    after_screen_object: None,
                },
            ])
        );
        assert!(parse_injected_command_sequence("0x68,,0x69").is_err());
        assert!(parse_injected_command_sequence("0x68@").is_err());
        assert!(parse_injected_command_sequence("0x68@0").is_err());
    }

    #[test]
    fn active_screen_object_requires_drained_queue_and_reads_top_stack_entry() {
        let mut bytes = vec![0u8; 0x004f_3df0];
        bytes[0x004f_3d70..0x004f_3d74].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x004f_3dec..0x004f_3df0].copy_from_slice(&0u32.to_le_bytes());
        bytes[0x004f_3d84..0x004f_3d88].copy_from_slice(&0x004f_3e70u32.to_le_bytes());
        let io = MenuTestIo { bytes };

        assert_eq!(active_screen_object(&io).unwrap(), Some(0x004f_3e70));
    }

    #[test]
    fn keyboard_replay_serializes_partial_buffer_reads() {
        let mut io = MenuTestIo {
            bytes: vec![0u8; 0x004f_3df0],
        };
        io.bytes[0x004f_3d80..0x004f_3d84].copy_from_slice(&0x004f_32c8u32.to_le_bytes());
        let replay = "0x13@0x004f32c8/0x46fa4b";
        assert!(replay_keyboard(replay, 0, 1, 16, 41, 0x46f6c3, &io)
            .unwrap()
            .is_empty());
        let press = replay_keyboard(replay, 0, 1, 16, 42, 0x46fa4b, &io).unwrap();
        let release = replay_keyboard(replay, 1, 1, 20, 43, 0x46f6c3, &io).unwrap();
        assert_eq!(
            press,
            [0x13, 0, 0, 0, 0x80, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            release,
            [0x13, 0, 0, 0, 0, 0, 0, 0, 43, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
        );
        assert!(replay_keyboard(replay, 2, 1, 16, 43, 0x46f6c3, &io)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn keyboard_replay_keeps_explicit_press_and_release_separate() {
        let mut io = MenuTestIo {
            bytes: vec![0u8; 0x004f_3df0],
        };
        io.bytes[0x004f_3d80..0x004f_3d84].copy_from_slice(&0x004f_32c8u32.to_le_bytes());
        let replay = "+0xc8@0x004f32c8/0x46fa4b;-0xc8@0x004f32c8/0x46f6c3";
        let press = replay_keyboard(replay, 0, 8, 16, 42, 0x46fa4b, &io).unwrap();
        assert_eq!(press.len(), 16);
        assert_eq!([press[0], press[4], press[12]], [0xc8, 0x80, 0]);
        let release = replay_keyboard(replay, 1, 8, 16, 43, 0x46f6c3, &io).unwrap();
        assert_eq!(release.len(), 16);
        assert_eq!([release[0], release[4], release[12]], [0xc8, 0, 1]);
    }

    #[test]
    fn mouse_replay_waits_for_screen_and_preserves_button_transitions() {
        let mut io = MenuTestIo {
            bytes: vec![0u8; 0x004f_3df0],
        };
        io.bytes[0x004f_3d80..0x004f_3d84].copy_from_slice(&0x004e_dc58u32.to_le_bytes());
        io.bytes[0x004f_3dec] = 1;
        let mut device = DinputDevice::default();
        let mut state = [0; 16];
        let replay = "27,-124,0@0x004edc58;0,0,1@0x004edc58;0,0,0@0x004edc58";

        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(device.mouse_replay_step, 0);
        assert_eq!(state, [0; 16]);

        io.bytes[0x004f_3dec] = 0;
        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(&state[..4], &27i32.to_le_bytes());
        assert_eq!(&state[4..8], &(-124i32).to_le_bytes());
        assert_eq!(state[12], 0);
        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(state[12], 0x80);
        replay_mouse(replay, &mut device, &io, &mut state).unwrap();
        assert_eq!(state, [0; 16]);
    }

    #[test]
    fn scheduled_command_waits_for_target_screen_and_pending_events() {
        let mut bytes = vec![0u8; 0x004f_3df0];
        bytes[0x004f_3d70..0x004f_3d74].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x004f_3dec..0x004f_3df0].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x004f_3d84..0x004f_3d88].copy_from_slice(&0x004f_3e48u32.to_le_bytes());
        let mut io = MenuTestIo { bytes };

        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.injected_commands.push_back(InjectedCommand {
            command_id: 0x9c55,
            after_screen_object: Some(0x004f_3e70),
        });

        assert!(!enqueue_next_injected_command(&mut crt, &io).unwrap());
        assert!(crt.message_queue.is_empty());
        assert_eq!(crt.injected_commands.len(), 1);

        io.bytes[0x004f_3dec..0x004f_3df0].copy_from_slice(&0u32.to_le_bytes());
        assert!(!enqueue_next_injected_command(&mut crt, &io).unwrap());
        assert!(crt.message_queue.is_empty());

        io.bytes[0x004f_3d84..0x004f_3d88].copy_from_slice(&0x004f_3e70u32.to_le_bytes());
        assert!(enqueue_next_injected_command(&mut crt, &io).unwrap());
        assert_eq!(crt.injected_commands.len(), 0);
        let message = crt.message_queue.pop_front().unwrap();
        assert_eq!(message.hwnd, hwnd);
        assert_eq!(message.message, 0x0111);
        assert_eq!(message.wparam, 0x9c55);
    }

    #[test]
    fn classic_menu_popup_uses_second_word_as_first_label_character() {
        let mut bytes = vec![0, 0, 0, 0]; // MENUITEMTEMPLATEHEADER
        append_menu_item(&mut bytes, MF_POPUP as u16, b'&' as u16, "Game");
        append_menu_item(&mut bytes, MF_END as u16, 0x68, "&Start");
        append_menu_item(
            &mut bytes,
            (MF_POPUP | MF_END) as u16,
            b'C' as u16,
            "ampaigns",
        );
        append_menu_item(&mut bytes, MF_END as u16, 0x9c55, "C1: Island Storm");

        let io = MenuTestIo { bytes };
        let mut cursor = 4;
        let mut menus = BTreeMap::new();
        let mut next_handle = 0x7000_0000;
        let items = parse_menu_level(
            &io,
            &mut cursor,
            io.bytes.len() as u32,
            &mut menus,
            &mut next_handle,
            0,
        )
        .unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, u32::MAX);
        assert_eq!(items[0].text, "&Game");
        let game = menus.get(&items[0].submenu.unwrap()).unwrap();
        assert_eq!(game.items[0].id, 0x68);
        assert_eq!(game.items[0].text, "&Start");

        assert_eq!(items[1].id, u32::MAX);
        assert_eq!(items[1].text, "Campaigns");
        let campaigns = menus.get(&items[1].submenu.unwrap()).unwrap();
        assert_eq!(campaigns.items[0].id, 0x9c55);
        assert_eq!(campaigns.items[0].text, "C1: Island Storm");
    }

    #[test]
    fn bootstrap_crt_provider_is_registered_under_exact_import_identity() {
        let registry = registry();
        let binding = registry
            .resolve_iat_target(&identity(), 0x7ffe_0000)
            .unwrap();
        assert_eq!(binding.address, GuestFunctionAddress(0x7ffe_0000));
        assert_eq!(
            binding.convention,
            CallingConvention::Cdecl { argument_count: 1 }
        );
    }

    #[test]
    fn unresolved_or_raw_on_disk_iat_values_are_rejected() {
        let registry = registry();
        assert!(matches!(
            registry.resolve_iat_target(&identity(), 0x000d_88a6),
            Err(DispatchError::IatTargetMismatch { .. })
        ));
        assert!(matches!(
            registry.resolve_iat_target(
                &ImportIdentity::new("KERNEL32.dll", ImportSymbol::Name("__set_app_type".into())),
                0x7ffe_0000
            ),
            Err(DispatchError::ProviderNotRegistered(_))
        ));
        assert_eq!(
            registry.resolve_iat_target(&identity(), 0),
            Err(DispatchError::NullIatTarget)
        );
    }

    #[test]
    fn cdecl_provider_reads_argument_and_updates_crt_state() {
        let registry = registry();
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x004c_6175,
            ecx: 0,
            argument_base: 0,
            arguments: vec![2],
        };
        assert_eq!(
            registry.invoke(&identity(), 0x7ffe_0000, &frame, &mut crt),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(crt.app_type, Some(CrtAppType::Gui));
    }

    #[test]
    fn provider_rejects_wrong_argument_count_and_invalid_app_type() {
        let registry = registry();
        let mut crt = CrtState::default();
        let no_args = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![],
        };
        assert!(matches!(
            registry.invoke(&identity(), 0x7ffe_0000, &no_args, &mut crt),
            Err(DispatchError::ArgumentCount { .. })
        ));
        let invalid = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![3],
        };
        assert!(matches!(
            registry.invoke(&identity(), 0x7ffe_0000, &invalid, &mut crt),
            Err(DispatchError::InvalidArgument { .. })
        ));
        assert_eq!(crt.app_type, None);
    }

    #[test]
    fn crt_mode_accessors_return_distinct_guest_storage_pointers() {
        let registry = registry();
        let mut crt = CrtState::default();
        let fmode = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__fmode".into()));
        let commode = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__p__commode".into()));
        let empty = |return_address| GuestCallFrame {
            return_address,
            ecx: 0,
            argument_base: 0,
            arguments: vec![],
        };

        assert_eq!(
            registry.invoke(&fmode, 0x7ffe_0004, &empty(0x1000), &mut crt),
            Ok(ProviderReturn::GuestPointer(CRT_FMODE_GUEST_ADDRESS))
        );
        assert_eq!(
            registry.invoke(&commode, 0x7ffe_0008, &empty(0x1004), &mut crt),
            Ok(ProviderReturn::GuestPointer(CRT_COMMODE_GUEST_ADDRESS))
        );
        assert_ne!(CRT_FMODE_GUEST_ADDRESS, CRT_COMMODE_GUEST_ADDRESS);

        let with_argument = GuestCallFrame {
            return_address: 0x1008,
            ecx: 0,
            argument_base: 0,
            arguments: vec![1],
        };
        assert!(matches!(
            registry.invoke(&fmode, 0x7ffe_0004, &with_argument, &mut crt),
            Err(DispatchError::ArgumentCount {
                expected: 0,
                actual: 1
            })
        ));
    }

    #[test]
    fn crt_adjust_fdiv_is_bound_as_data_not_a_callable_provider() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_adjust_fdiv".into()));
        assert_eq!(
            registry.target_address(&identity),
            Some(CRT_ADJUST_FDIV_GUEST_ADDRESS)
        );
        assert!(matches!(
            registry.resolve_iat_target(&identity, CRT_ADJUST_FDIV_GUEST_ADDRESS),
            Err(DispatchError::ProviderNotRegistered(_))
        ));
    }

    #[test]
    fn crt_user_math_error_setter_records_guest_callback_pointer() {
        let registry = registry();
        let identity =
            ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("__setusermatherr".into()));
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x0047_2d30],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_000c, &frame, &mut crt),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(crt.user_math_error_handler, Some(0x0047_2d30));
    }

    #[test]
    fn controlfp_applies_precision_mask_and_preserves_denormal_mask() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_controlfp".into()));
        let mut crt = CrtState::default();
        assert_eq!(crt.fp_control_word, 0x0009_001f);

        // Retail wrapper pushes 0x30000 then 0x10000, so cdecl receives
        // new=0x10000 and mask=0x30000.
        let frame = GuestCallFrame {
            return_address: 0x004c_635f,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x0001_0000, 0x0003_0000],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_0010, &frame, &mut crt),
            Ok(ProviderReturn::U32(0x0009_001f))
        );
        assert_eq!(crt.fp_control_word, 0x0009_001f);

        // The denormal exception mask is excluded even if the caller asks
        // to modify it; unrelated control-word bits must remain unchanged.
        let denormal = GuestCallFrame {
            return_address: 0x1004,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0, 0x0008_0000],
        };
        assert_eq!(
            registry.invoke(&identity, 0x7ffe_0010, &denormal, &mut crt),
            Ok(ProviderReturn::U32(0x0009_001f))
        );
    }

    struct ComTestIo {
        bytes: Vec<u8>,
    }

    impl ComTestIo {
        fn new() -> Self {
            Self {
                bytes: vec![0; 0x400],
            }
        }

        fn put_guid(&mut self, address: u32, guid: [u8; 16]) {
            self.bytes[address as usize..address as usize + 16].copy_from_slice(&guid);
        }
    }

    impl GuestIo for ComTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let bytes = self.read_bytes(address, 4)?;
            Ok(u32::from_le_bytes(bytes.try_into().expect("four bytes")))
        }

        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }

        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let start = address as usize;
            let end = start.checked_add(bytes.len()).ok_or("write overflow")?;
            let target = self.bytes.get_mut(start..end).ok_or("write out of range")?;
            target.copy_from_slice(bytes);
            Ok(())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let start = address as usize;
            let end = start.checked_add(length).ok_or("read overflow")?;
            self.bytes
                .get(start..end)
                .map(|slice| slice.to_vec())
                .ok_or_else(|| "read out of range".into())
        }

        fn allocate(&mut self, _size: u32) -> Result<u32, String> {
            Err("allocation is not supported by this fixture".into())
        }

        fn allocate_aligned(&mut self, _size: u32, _alignment: u32) -> Result<u32, String> {
            Err("allocation is not supported by this fixture".into())
        }

        fn free(&mut self, _address: u32) -> Result<(), String> {
            Err("free is not supported by this fixture".into())
        }

        fn allocation_size(&self, _address: u32) -> Result<u32, String> {
            Err("allocation size is not supported by this fixture".into())
        }
    }

    fn com_frame(arguments: Vec<u32>) -> GuestCallFrame {
        GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        }
    }

    #[test]
    fn ole32_initialization_tracks_s_ok_s_false_and_uninitialize() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ole32(&mut registry).unwrap();
        let mut state = CrtState::default();
        let mut io = ComTestIo::new();
        let init = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into()));
        let uninit = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoUninitialize".into()));

        assert_eq!(
            registry.invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![0]), &mut state, &mut io),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(state.com_init_count, 1);
        assert_eq!(
            registry.invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![0]), &mut state, &mut io),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(state.com_init_count, 2);
        assert_eq!(
            registry.invoke_with_io(
                &uninit,
                0x7ffe_0404,
                &com_frame(vec![]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(state.com_init_count, 1);
        assert_eq!(
            registry.invoke_with_io(
                &uninit,
                0x7ffe_0404,
                &com_frame(vec![]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(state.com_init_count, 0);
        assert_eq!(
            registry.invoke_with_io(
                &uninit,
                0x7ffe_0404,
                &com_frame(vec![]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::Void)
        );
        assert_eq!(state.com_init_count, 0);
    }

    #[test]
    fn ole32_cocreateinstance_fails_closed_and_clears_output() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ole32(&mut registry).unwrap();
        let mut state = CrtState::default();
        let mut io = ComTestIo::new();
        // Retail Recoil requests CLSID Chat (F5) and IID IChat (F4).
        io.put_guid(
            0x100,
            [
                0xf5, 0xba, 0xd3, 0x4d, 0x79, 0x75, 0xd1, 0x11, 0xb1, 0xc6, 0x00, 0x60, 0x97, 0x17,
                0x65, 0x56,
            ],
        );
        io.put_guid(
            0x120,
            [
                0xf4, 0xba, 0xd3, 0x4d, 0x79, 0x75, 0xd1, 0x11, 0xb1, 0xc6, 0x00, 0x60, 0x97, 0x17,
                0x65, 0x56,
            ],
        );
        io.write_u32(0x140, 0xdead_beef).unwrap();
        let create =
            ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoCreateInstance".into()));
        let args = vec![0x100, 0, 1, 0x120, 0x140];

        assert_eq!(
            registry.invoke_with_io(
                &create,
                0x7ffe_0408,
                &com_frame(args.clone()),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::U32(0x8004_01f0))
        );
        assert_eq!(io.read_u32(0x140).unwrap(), 0);

        let init = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into()));
        registry
            .invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![0]), &mut state, &mut io)
            .unwrap();
        io.write_u32(0x140, 0xdead_beef).unwrap();
        assert_eq!(
            registry.invoke_with_io(&create, 0x7ffe_0408, &com_frame(args), &mut state, &mut io),
            Ok(ProviderReturn::U32(0x8004_0154))
        );
        assert_eq!(io.read_u32(0x140).unwrap(), 0);
    }

    #[test]
    fn ole32_rejects_invalid_reserved_pointer_and_null_output() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ole32(&mut registry).unwrap();
        let mut state = CrtState::default();
        let mut io = ComTestIo::new();
        let init = ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoInitialize".into()));
        let create =
            ImportIdentity::new("OLE32.dll", ImportSymbol::Name("CoCreateInstance".into()));

        assert_eq!(
            registry.invoke_with_io(&init, 0x7ffe_0400, &com_frame(vec![1]), &mut state, &mut io),
            Ok(ProviderReturn::U32(0x8007_0057))
        );
        assert_eq!(state.com_init_count, 0);
        assert_eq!(
            registry.invoke_with_io(
                &create,
                0x7ffe_0408,
                &com_frame(vec![0x100, 0, 1, 0x120, 0]),
                &mut state,
                &mut io
            ),
            Ok(ProviderReturn::U32(0x8000_4003))
        );
    }

    #[test]
    fn controlfp_rejects_wrong_argument_count_without_changing_state() {
        let registry = registry();
        let identity = ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("_controlfp".into()));
        let mut crt = CrtState::default();
        let frame = GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x10000],
        };
        assert!(matches!(
            registry.invoke(&identity, 0x7ffe_0010, &frame, &mut crt),
            Err(DispatchError::ArgumentCount {
                expected: 2,
                actual: 1
            })
        ));
        assert_eq!(crt.fp_control_word, 0x0009_001f);
    }

    #[test]
    fn rejects_duplicate_guest_targets_and_zero_provider_addresses() {
        let mut registry = registry();
        let duplicate = ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0000),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        };
        assert!(registry.register_internal(identity(), duplicate).is_err());
        let zero = ProviderRegistration {
            address: GuestFunctionAddress(0),
            convention: CallingConvention::Cdecl { argument_count: 1 },
            implementation: InternalProvider::CrtSetAppType,
        };
        assert!(registry
            .register_internal(
                ImportIdentity::new("MSVCRT.dll", ImportSymbol::Name("other".into())),
                zero
            )
            .is_err());
    }

    #[test]
    fn user32_existing_instance_restore_and_foreground_path() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let hwnd = 0x7000_0000;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.window_visible.insert(hwnd, true);
        crt.window_minimized.insert(hwnd, true);

        let make_frame = |args: Vec<u32>| GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: args,
        };
        let iconic = ImportIdentity::new("USER32.dll", ImportSymbol::Name("IsIconic".into()));
        assert_eq!(
            registry.invoke(&iconic, 0x7ffe_0628, &make_frame(vec![hwnd]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );

        let show = ImportIdentity::new("USER32.dll", ImportSymbol::Name("ShowWindow".into()));
        assert_eq!(
            registry.invoke(&show, 0x7ffe_02ec, &make_frame(vec![hwnd, 9]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&iconic, 0x7ffe_0628, &make_frame(vec![hwnd]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );

        let set_foreground = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("SetForegroundWindow".into()),
        );
        assert_eq!(
            registry.invoke(
                &set_foreground,
                0x7ffe_0614,
                &make_frame(vec![hwnd]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(1))
        );
        let get_foreground = ImportIdentity::new(
            "USER32.dll",
            ImportSymbol::Name("GetForegroundWindow".into()),
        );
        assert_eq!(
            registry.invoke(&get_foreground, 0x7ffe_0610, &make_frame(vec![]), &mut crt),
            Ok(ProviderReturn::U32(hwnd))
        );
    }

    #[test]
    fn user32_defwindowproc_and_window_long_common_paths() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let defproc =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("DefWindowProcA".into()));
        let make_frame = |args: Vec<u32>| GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: args,
        };
        assert_eq!(
            registry.invoke(
                &defproc,
                0x7ffe_0254,
                &make_frame(vec![0, 0x81, 0, 0]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(
                &defproc,
                0x7ffe_0254,
                &make_frame(vec![0, 1, 0, 0]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0))
        );
        let set_long =
            ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetWindowLongA".into()));
        let hwnd = 0x7000_0000;
        assert_eq!(
            registry.invoke(
                &set_long,
                0x7ffe_025c,
                &make_frame(vec![hwnd, (-4i32) as u32, 0x5f40_219d]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(
            registry.invoke(
                &set_long,
                0x7ffe_025c,
                &make_frame(vec![hwnd, (-4i32) as u32, 0x1234]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0x5f40_219d))
        );
    }

    #[test]
    fn menu_object_model_preserves_relationships_and_checked_state() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let root = 0x7200_0000u32;
        let submenu = 0x7200_0004u32;
        let hwnd = 0x7000_0000u32;
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.menus.insert(
            submenu,
            Menu {
                items: vec![MenuItem {
                    id: 1000,
                    flags: 0,
                    submenu: None,
                    text: "Child".into(),
                }],
            },
        );
        crt.menus.insert(
            root,
            Menu {
                items: vec![
                    MenuItem {
                        id: 100,
                        flags: 0,
                        submenu: Some(submenu),
                        text: "Game".into(),
                    },
                    MenuItem {
                        id: 200,
                        flags: 0,
                        submenu: None,
                        text: "Exit".into(),
                    },
                ],
            },
        );
        let frame = |args: Vec<u32>| GuestCallFrame {
            return_address: 0x1000,
            ecx: 0,
            argument_base: 0,
            arguments: args,
        };
        let get_sub = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSubMenu".into()));
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 0]), &mut crt),
            Ok(ProviderReturn::U32(submenu))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 1]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
        let check = ImportIdentity::new("USER32.dll", ImportSymbol::Name("CheckMenuItem".into()));
        assert_eq!(
            registry.invoke(
                &check,
                0x7ffe_02ac,
                &frame(vec![submenu, 1000, 8]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(
            registry.invoke(
                &check,
                0x7ffe_02ac,
                &frame(vec![submenu, 1000, 0]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(8))
        );
        assert_eq!(
            registry.invoke(&check, 0x7ffe_02ac, &frame(vec![submenu, 999, 8]), &mut crt),
            Ok(ProviderReturn::U32(u32::MAX))
        );
        let set_menu = ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetMenu".into()));
        assert_eq!(
            registry.invoke(&set_menu, 0x7ffe_027c, &frame(vec![hwnd, root]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&set_menu, 0x7ffe_027c, &frame(vec![0xdead, root]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
        assert_eq!(
            registry.invoke(&set_menu, 0x7ffe_027c, &frame(vec![hwnd, 0xdead]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
        let remove = ImportIdentity::new("USER32.dll", ImportSymbol::Name("RemoveMenu".into()));
        assert_eq!(
            registry.invoke(&remove, 0x7ffe_0280, &frame(vec![root, 100, 0]), &mut crt),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 0]), &mut crt),
            Ok(ProviderReturn::U32(0))
        );
    }

    #[test]
    fn remove_menu_by_position_shifts_later_submenu_indices_without_destroying_handles() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let root = 0x7200_0100;
        let game = 0x7200_0104;
        let campaigns = 0x7200_0108;
        let options = 0x7200_010c;
        let help = 0x7200_0110;
        for handle in [game, campaigns, options, help] {
            crt.menus.insert(handle, Menu { items: Vec::new() });
        }
        crt.menus.insert(
            root,
            Menu {
                items: vec![
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(game),
                        text: "Game".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(campaigns),
                        text: "Campaigns".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(options),
                        text: "Options".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(help),
                        text: "Help".into(),
                    },
                ],
            },
        );
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_3040,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let remove = ImportIdentity::new("USER32.dll", ImportSymbol::Name("RemoveMenu".into()));
        let get_sub = ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetSubMenu".into()));

        assert_eq!(
            registry.invoke(
                &remove,
                0x7ffe_0280,
                &frame(vec![root, 1, MF_BYPOSITION]),
                &mut crt
            ),
            Ok(ProviderReturn::U32(1))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 1]), &mut crt),
            Ok(ProviderReturn::U32(options))
        );
        assert_eq!(
            registry.invoke(&get_sub, 0x7ffe_0284, &frame(vec![root, 2]), &mut crt),
            Ok(ProviderReturn::U32(help))
        );
        assert!(crt.menus.contains_key(&campaigns));
    }

    #[test]
    fn writable_asset_opens_are_redirected_to_runtime_filesystem() {
        let unique = format!(
            "recoil_asset_write_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let asset_root = std::env::temp_dir().join(format!("{unique}_assets"));
        let temp_root = std::env::temp_dir().join(format!("{unique}_runtime"));
        let guest_path = format!("C:\\{unique}\\asset.bin");
        let relative = guest_relative_path(&guest_path).unwrap();
        let asset_path = asset_root.join(&relative);
        let runtime_path = temp_root.join(&relative);
        std::fs::create_dir_all(asset_path.parent().unwrap()).unwrap();
        std::fs::write(&asset_path, b"retail-original").unwrap();

        // Plain reads may use the immutable retail asset directly.
        let read = open_guest_path_in_root(&guest_path, "r", Some(&asset_root), &temp_root)
            .unwrap()
            .expect("read-only asset open should succeed");
        assert_eq!(read.path, asset_path);
        drop(read);
        assert!(!runtime_path.exists());

        // r+ must copy first and never expose the retail file as writable.
        let mut update = open_guest_path_in_root(&guest_path, "r+", Some(&asset_root), &temp_root)
            .unwrap()
            .expect("read/write asset open should succeed");
        assert_eq!(update.path, runtime_path);
        update.file.seek(SeekFrom::Start(0)).unwrap();
        update.file.write_all(b"runtime-change").unwrap();
        drop(update);
        assert_eq!(std::fs::read(&asset_path).unwrap(), b"retail-original");
        assert_eq!(
            &std::fs::read(&runtime_path).unwrap()[..14],
            b"runtime-change"
        );

        // Append modes must preserve the retail asset contents in a private copy.
        let append_guest_path = format!("C:\\{unique}\\append.bin");
        let append_relative = guest_relative_path(&append_guest_path).unwrap();
        let append_asset = asset_root.join(&append_relative);
        let append_runtime = temp_root.join(&append_relative);
        std::fs::write(&append_asset, b"before").unwrap();
        let mut append =
            open_guest_path_in_root(&append_guest_path, "a", Some(&asset_root), &temp_root)
                .unwrap()
                .expect("append asset open should succeed");
        assert_eq!(append.path, append_runtime);
        append.file.write_all(b"-after").unwrap();
        drop(append);
        assert_eq!(std::fs::read(&append_asset).unwrap(), b"before");
        assert_eq!(std::fs::read(&append_runtime).unwrap(), b"before-after");

        // Win32 OPEN_EXISTING with write access must copy before opening.
        let second_guest_path = format!("C:\\{unique}\\second.bin");
        let second_relative = guest_relative_path(&second_guest_path).unwrap();
        let second_asset = asset_root.join(&second_relative);
        let second_runtime = temp_root.join(&second_relative);
        std::fs::write(&second_asset, b"second-original").unwrap();
        let opened = open_create_file_in_root(
            &second_guest_path,
            0xc000_0000,
            3,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("writable OPEN_EXISTING should succeed");
        assert_eq!(opened.path, second_runtime);
        drop(opened);
        assert_eq!(std::fs::read(&second_asset).unwrap(), b"second-original");

        // FILE_APPEND_DATA alone is still a write request and must be isolated.
        let append_only_guest_path = format!("C:\\{unique}\\append-only.bin");
        let append_only_relative = guest_relative_path(&append_only_guest_path).unwrap();
        let append_only_asset = asset_root.join(&append_only_relative);
        let append_only_runtime = temp_root.join(&append_only_relative);
        std::fs::write(&append_only_asset, b"append-original").unwrap();
        let mut append_only = open_create_file_in_root(
            &append_only_guest_path,
            0x4,
            3,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("FILE_APPEND_DATA OPEN_EXISTING should succeed");
        assert_eq!(append_only.path, append_only_runtime);
        append_only.file.write_all(b"-tail").unwrap();
        drop(append_only);
        assert_eq!(
            std::fs::read(&append_only_asset).unwrap(),
            b"append-original"
        );
        assert_eq!(
            std::fs::read(&append_only_runtime).unwrap(),
            b"append-original-tail"
        );

        // OPEN_ALWAYS with write access must copy existing retail contents.
        let open_always_guest_path = format!("C:\\{unique}\\open-always.bin");
        let open_always_relative = guest_relative_path(&open_always_guest_path).unwrap();
        let open_always_asset = asset_root.join(&open_always_relative);
        let open_always_runtime = temp_root.join(&open_always_relative);
        std::fs::write(&open_always_asset, b"open-always-original").unwrap();
        let opened = open_create_file_in_root(
            &open_always_guest_path,
            0x4000_0000,
            4,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("writable OPEN_ALWAYS should succeed");
        assert_eq!(opened.path, open_always_runtime);
        drop(opened);
        assert_eq!(
            std::fs::read(&open_always_asset).unwrap(),
            b"open-always-original"
        );
        assert_eq!(
            std::fs::read(&open_always_runtime).unwrap(),
            b"open-always-original"
        );

        // GENERIC_ALL is write-capable and must never open the retail source.
        let generic_all_guest_path = format!("C:\\{unique}\\generic-all.bin");
        let generic_all_relative = guest_relative_path(&generic_all_guest_path).unwrap();
        let generic_all_asset = asset_root.join(&generic_all_relative);
        let generic_all_runtime = temp_root.join(&generic_all_relative);
        std::fs::write(&generic_all_asset, b"generic-all-original").unwrap();
        let mut generic_all = open_create_file_in_root(
            &generic_all_guest_path,
            0x1000_0000,
            3,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("GENERIC_ALL OPEN_EXISTING should succeed");
        assert_eq!(generic_all.path, generic_all_runtime);
        assert!(generic_all.readable);
        generic_all.file.write_all(b"runtime").unwrap();
        drop(generic_all);
        assert_eq!(
            std::fs::read(&generic_all_asset).unwrap(),
            b"generic-all-original"
        );
        assert_eq!(
            std::fs::read(&generic_all_runtime).unwrap(),
            b"runtime-all-original"
        );

        // TRUNCATE_EXISTING must truncate the runtime copy, not the asset.
        let third_guest_path = format!("C:\\{unique}\\third.bin");
        let third_relative = guest_relative_path(&third_guest_path).unwrap();
        let third_asset = asset_root.join(&third_relative);
        let third_runtime = temp_root.join(&third_relative);
        std::fs::write(&third_asset, b"third-original").unwrap();
        let truncated = open_create_file_in_root(
            &third_guest_path,
            0x4000_0000,
            5,
            Some(&asset_root),
            &temp_root,
        )
        .unwrap()
        .expect("TRUNCATE_EXISTING on asset should succeed through a copy");
        assert_eq!(truncated.path, third_runtime);
        drop(truncated);
        assert_eq!(std::fs::read(&third_asset).unwrap(), b"third-original");
        assert_eq!(std::fs::metadata(&third_runtime).unwrap().len(), 0);

        let _ = std::fs::remove_dir_all(asset_root);
        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn create_file_dispositions_follow_win32_semantics() {
        let unique = format!(
            "recoil_cf_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let guest_path = format!("C:\\{unique}\\file.txt");
        let host_path = PathBuf::from("/tmp/recoil-runtime-fs")
            .join(&unique)
            .join("file.txt");
        let cleanup_root = host_path.parent().unwrap().to_path_buf();
        let _ = std::fs::remove_dir_all(&cleanup_root);
        // CREATE_NEW: absent succeeds, second attempt fails.
        let created = open_create_file(&guest_path, 0x4000_0000, 1, None)
            .unwrap()
            .expect("CREATE_NEW should create absent file");
        drop(created);
        assert!(host_path.is_file());
        assert!(open_create_file(&guest_path, 0x4000_0000, 1, None)
            .unwrap()
            .is_none());
        // OPEN_EXISTING + TRUNCATE_EXISTING.
        std::fs::write(&host_path, b"hello").unwrap();
        assert!(open_create_file(&guest_path, 0x8000_0000, 3, None)
            .unwrap()
            .is_some());
        let truncated = open_create_file(&guest_path, 0x4000_0000, 5, None)
            .unwrap()
            .expect("TRUNCATE_EXISTING should open existing file");
        drop(truncated);
        assert_eq!(std::fs::metadata(&host_path).unwrap().len(), 0);
        // CREATE_ALWAYS truncates existing contents.
        std::fs::write(&host_path, b"content").unwrap();
        let truncated = open_create_file(&guest_path, 0x4000_0000, 2, None)
            .unwrap()
            .expect("CREATE_ALWAYS should open/truncate");
        drop(truncated);
        assert_eq!(std::fs::metadata(&host_path).unwrap().len(), 0);
        // OPEN_ALWAYS preserves existing contents.
        std::fs::write(&host_path, b"keep").unwrap();
        let opened = open_create_file(&guest_path, 0x8000_0000 | 0x4000_0000, 4, None)
            .unwrap()
            .expect("OPEN_ALWAYS should preserve existing file");
        drop(opened);
        assert_eq!(std::fs::read(&host_path).unwrap(), b"keep");
        // Missing-file failures and OPEN_ALWAYS creation.
        let missing = format!("C:\\{unique}\\missing.txt");
        assert!(open_create_file(&missing, 0x8000_0000, 3, None)
            .unwrap()
            .is_none());
        assert!(open_create_file(&missing, 0x4000_0000, 5, None)
            .unwrap()
            .is_none());
        assert!(
            open_create_file(&missing, 0x8000_0000 | 0x4000_0000, 4, None)
                .unwrap()
                .is_some()
        );
        let _ = std::fs::remove_dir_all(&cleanup_root);
    }
}

#[cfg(test)]
mod injected_command_tests {
    use super::*;

    #[test]
    fn parses_decimal_and_hex_wm_command_ids() {
        assert_eq!(parse_injected_command("104").unwrap(), 104);
        assert_eq!(parse_injected_command("0x68").unwrap(), 0x68);
        assert_eq!(parse_injected_command("0X9c55").unwrap(), 0x9c55);
        assert!(parse_injected_command("0").is_err());
        assert!(parse_injected_command("0x10000").is_err());
        assert!(parse_injected_command("not-a-command").is_err());
    }

    #[test]
    fn injected_command_targets_the_focused_window_root() {
        let mut crt = CrtState::default();
        crt.window_proc.insert(0x7000_0000, 0x0040_1000);
        crt.window_proc.insert(0x7000_0004, 0x0040_2000);
        crt.window_parent.insert(0x7000_0004, 0x7000_0000);
        crt.focused_window = 0x7000_0004;

        let hwnd = enqueue_injected_command(&mut crt, 0x68, None).unwrap();
        assert_eq!(hwnd, 0x7000_0000);
        assert!(crt.synthetic_command_sent);
        let message = crt.message_queue.pop_front().unwrap();
        assert_eq!(message.hwnd, hwnd);
        assert_eq!(message.message, 0x0111); // WM_COMMAND
        assert_eq!(message.wparam, 0x68);
        assert_eq!(message.lparam, 0);
    }

    #[test]
    fn injected_command_prefers_a_top_level_window_with_a_menu() {
        let mut crt = CrtState::default();
        let main = 0x7000_0000;
        let splash = 0x7000_0004;
        let child = 0x7000_0008;
        crt.window_proc.insert(main, 0x0040_1000);
        crt.window_proc.insert(splash, 0x0040_2000);
        crt.window_proc.insert(child, 0x0040_3000);
        crt.window_parent.insert(child, splash);
        crt.window_menu.insert(main, 0x7200_0000);
        crt.focused_window = child;

        let hwnd = enqueue_injected_command(&mut crt, 0x68, None).unwrap();
        assert_eq!(hwnd, main);
        assert_eq!(crt.message_queue.front().unwrap().hwnd, main);
    }

    #[test]
    fn explicit_command_window_must_be_registered() {
        let mut crt = CrtState::default();
        crt.window_proc.insert(0x7000_0000, 0x0040_1000);
        assert!(enqueue_injected_command(&mut crt, 0x68, Some(0x7000_0004)).is_err());
        assert!(!crt.synthetic_command_sent);
        assert!(crt.message_queue.is_empty());
    }
    #[test]
    fn directdraw_getcaps_preserves_size_and_reports_software_blits() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_GetCaps".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let frame = GuestCallFrame {
            arguments: vec![0, 0x200, 0x400],
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
        };
        for (ptr, size) in [(0x200, 0x17c), (0x400, 0x13c)] {
            io.write_bytes(ptr, &vec![0xff; size + 4]).unwrap();
            io.write_u32(ptr, size as u32).unwrap();
        }
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        for (ptr, size, caps) in [(0x200, 0x17c, 0), (0x400, 0x13c, 0x40)] {
            assert_eq!(io.read_u32(ptr).unwrap(), size);
            assert_eq!(io.read_u32(ptr + 4).unwrap(), caps);
            assert_eq!(
                io.read_bytes(ptr + 8, size as usize - 8).unwrap(),
                vec![0; size as usize - 8]
            );
            assert_eq!(io.read_u32(ptr + size).unwrap(), u32::MAX);
        }
        io.write_u32(0x400, 8).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DDERR_INVALIDPARAMS)
        );
    }

    #[test]
    fn releasing_directdraw_base_destroys_retained_primary_surface() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let create_identity =
            ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        let create_result = registry
            .invoke_with_io(
                &create_identity,
                create_target,
                &frame(vec![0, 0x100, 0]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(create_result, ProviderReturn::U32(DD_OK));
        let ddraw = io.read_u32(0x100).unwrap();

        io.write_u32(0x200, 108).unwrap();
        io.write_u32(0x204, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT)
            .unwrap();
        io.write_u32(0x208, 480).unwrap();
        io.write_u32(0x20c, 640).unwrap();
        io.write_u32(0x268, DDSCAPS_PRIMARYSURFACE).unwrap();
        let create_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let create_surface_target = registry.target_address(&create_surface).unwrap();
        let surface_result = registry
            .invoke_with_io(
                &create_surface,
                create_surface_target,
                &frame(vec![ddraw, 0x200, 0x300, 0]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(surface_result, ProviderReturn::U32(DD_OK));
        let surface = io.read_u32(0x300).unwrap();

        let iid_surface3: [u8; 16] = [
            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa, 0x00, 0xb8,
            0xdf, 0xbb,
        ];
        let iid_surface4: [u8; 16] = [
            0x30, 0x86, 0x2b, 0x0b, 0x35, 0xad, 0xd0, 0x11, 0x8e, 0xa6, 0x00, 0x60, 0x97, 0x97,
            0xea, 0x5b,
        ];
        io.write_bytes(0x400, &iid_surface3).unwrap();
        io.write_bytes(0x410, &iid_surface4).unwrap();
        let query_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_0".into()),
        );
        let query_target = registry.target_address(&query_identity).unwrap();
        let mut queried = Vec::new();
        for output in [0x500, 0x504] {
            let iid_pointer = if output == 0x500 { 0x400 } else { 0x410 };
            let result = registry
                .invoke_with_io(
                    &query_identity,
                    query_target,
                    &frame(vec![surface, iid_pointer, output]),
                    &mut crt,
                    &mut io,
                )
                .unwrap();
            assert_eq!(result, ProviderReturn::U32(DD_OK));
            let interface = io.read_u32(output).unwrap();
            assert_ne!(interface, surface);
            queried.push(interface);
        }
        assert_ne!(queried[0], queried[1]);

        let release_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_2".into()),
        );
        let release_surface_target = registry.target_address(&release_surface).unwrap();
        let result = registry
            .invoke_with_io(
                &release_surface,
                release_surface_target,
                &frame(vec![surface]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        assert_eq!(crt.ddraw.primary, surface);
        assert_eq!(crt.ddraw.surfaces.len(), 1);

        let release_ddraw = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_Release".into()),
        );
        let release_ddraw_target = registry.target_address(&release_ddraw).unwrap();
        let result = registry
            .invoke_with_io(
                &release_ddraw,
                release_ddraw_target,
                &frame(vec![ddraw]),
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(0));
        assert_eq!(crt.ddraw.primary, 0);
        assert!(crt.ddraw.surfaces.is_empty());
        assert!(crt.ddraw.surface_interfaces.is_empty());
        for interface in queried {
            assert!(!io.allocations.contains_key(&interface));
        }
    }

    #[test]
    fn clipper_create_sethwnd_and_surface_attachment_follow_interface_reference_counts() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let create_identity =
            ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_identity,
                    create_target,
                    &frame(vec![0, 0x100, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let ddraw = io.read_u32(0x100).unwrap();

        let create_clipper = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw2_CreateClipper".into()),
        );
        let create_clipper_target = registry.target_address(&create_clipper).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_clipper,
                    create_clipper_target,
                    &frame(vec![ddraw, 0, 0x300, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let clipper = io.read_u32(0x300).unwrap();
        assert!(crt.ddraw.clippers.contains_key(&clipper));
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 1);

        let clipper_method = |index: usize| {
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawClipper_{index}")),
            )
        };
        let invoke_clipper = |registry: &GuestCallRegistry,
                              crt: &mut CrtState,
                              io: &mut DdrawTestIo,
                              index: usize,
                              arguments: Vec<u32>| {
            let identity = clipper_method(index);
            let target = registry.target_address(&identity).unwrap();
            registry
                .invoke_with_io(&identity, target, &frame(arguments), crt, io)
                .unwrap()
        };

        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 4, vec![clipper, 0x400]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x400).unwrap(), 0);
        assert_eq!(
            invoke_clipper(
                &registry,
                &mut crt,
                &mut io,
                8,
                vec![clipper, 0, 0x7000_0034]
            ),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 4, vec![clipper, 0x400]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x400).unwrap(), 0x7000_0034);
        assert_eq!(
            invoke_clipper(
                &registry,
                &mut crt,
                &mut io,
                8,
                vec![clipper, 1, 0x7000_0034]
            ),
            ProviderReturn::U32(DDERR_INVALIDPARAMS)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 7, vec![clipper, 0, 0]),
            ProviderReturn::U32(DDERR_CLIPPERISUSINGHWND)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 5, vec![clipper, ddraw, 0]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 5, vec![clipper, ddraw, 0]),
            ProviderReturn::U32(DDERR_ALREADYINITIALIZED)
        );

        let iid_clipper: [u8; 16] = [
            0x85, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b,
            0xe5, 0x60,
        ];
        io.write_bytes(0x500, &iid_clipper).unwrap();
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 0, vec![clipper, 0x500, 0x510]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x510).unwrap(), clipper);
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 2);
        assert_eq!(
            invoke_clipper(&registry, &mut crt, &mut io, 0, vec![clipper, 0x520, 0x530]),
            ProviderReturn::U32(0x8000_4002)
        );
        assert_eq!(io.read_u32(0x530).unwrap(), 0);

        // Retain one reference through surface SetClipper so releasing the
        // caller's clipper does not free the attached clipper storage.
        io.write_u32(0x600, 108).unwrap();
        io.write_u32(0x604, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT)
            .unwrap();
        io.write_u32(0x608, 480).unwrap();
        io.write_u32(0x60c, 640).unwrap();
        io.write_u32(0x668, DDSCAPS_PRIMARYSURFACE).unwrap();
        let create_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let create_surface_target = registry.target_address(&create_surface).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_surface,
                    create_surface_target,
                    &frame(vec![ddraw, 0x600, 0x700, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let surface = io.read_u32(0x700).unwrap();
        let surface_method = |index: usize| {
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")),
            )
        };
        let invoke_surface = |registry: &GuestCallRegistry,
                              crt: &mut CrtState,
                              io: &mut DdrawTestIo,
                              index: usize,
                              arguments: Vec<u32>| {
            let identity = surface_method(index);
            let target = registry.target_address(&identity).unwrap();
            registry
                .invoke_with_io(&identity, target, &frame(arguments), crt, io)
                .unwrap()
        };
        assert_eq!(
            invoke_surface(&registry, &mut crt, &mut io, 28, vec![surface, clipper]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 3);
        assert_eq!(
            invoke_surface(&registry, &mut crt, &mut io, 15, vec![surface, 0x400]),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(io.read_u32(0x400).unwrap(), clipper);
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 4);

        for _ in 0..3 {
            invoke_clipper(&registry, &mut crt, &mut io, 2, vec![clipper]);
        }
        assert_eq!(io.read_u32(clipper + 4).unwrap(), 1);
        assert!(crt.ddraw.clippers.contains_key(&clipper));

        let release_ddraw = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_Release".into()),
        );
        let release_ddraw_target = registry.target_address(&release_ddraw).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_ddraw,
                    release_ddraw_target,
                    &frame(vec![ddraw]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert!(crt.ddraw.clippers.is_empty());
        assert!(!io.allocations.contains_key(&clipper));
    }

    #[test]
    fn surface_interface_versions_keep_independent_reference_counts() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x20000);
        let frame = |arguments: Vec<u32>| GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments,
        };
        let create_identity =
            ImportIdentity::new("DDRAW.dll", ImportSymbol::Name("DirectDrawCreate".into()));
        let create_target = registry.target_address(&create_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_identity,
                    create_target,
                    &frame(vec![0, 0x100, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let ddraw = io.read_u32(0x100).unwrap();
        io.write_u32(0x200, 108).unwrap();
        io.write_u32(0x204, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT)
            .unwrap();
        io.write_u32(0x208, 480).unwrap();
        io.write_u32(0x20c, 640).unwrap();
        io.write_u32(0x268, DDSCAPS_PRIMARYSURFACE).unwrap();
        let create_surface = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let create_surface_target = registry.target_address(&create_surface).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &create_surface,
                    create_surface_target,
                    &frame(vec![ddraw, 0x200, 0x300, 0]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let surface = io.read_u32(0x300).unwrap();

        // Retail helper 0x004a88b0 creates a Surface, queries Surface3,
        // then releases the original Surface and requires Release to return
        // zero. Separate interface reference counts make that possible while
        // keeping the returned Surface3 interface alive.
        let iid_surface3: [u8; 16] = [
            0x00, 0x4e, 0x04, 0xda, 0xb2, 0x69, 0xd0, 0x11, 0xa1, 0xd5, 0x00, 0xaa, 0x00, 0xb8,
            0xdf, 0xbb,
        ];
        io.write_bytes(0x400, &iid_surface3).unwrap();
        let query_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_0".into()),
        );
        let query_target = registry.target_address(&query_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &query_identity,
                    query_target,
                    &frame(vec![surface, 0x400, 0x500]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        let surface3 = io.read_u32(0x500).unwrap();
        assert_ne!(surface3, surface);
        assert_eq!(crt.ddraw.surface_interfaces[&surface].version, 1);
        assert_eq!(crt.ddraw.surface_interfaces[&surface3].version, 3);

        let release_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_2".into()),
        );
        let release_target = registry.target_address(&release_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &frame(vec![surface]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.ddraw.primary, surface);

        let get_caps_identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_14".into()),
        );
        let get_caps_target = registry.target_address(&get_caps_identity).unwrap();
        assert_eq!(
            registry
                .invoke_with_io(
                    &get_caps_identity,
                    get_caps_target,
                    &frame(vec![surface3, 0x600]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            io.read_u32(0x600).unwrap() & DDSCAPS_PRIMARYSURFACE,
            DDSCAPS_PRIMARYSURFACE
        );

        assert_eq!(
            registry
                .invoke_with_io(
                    &release_identity,
                    release_target,
                    &frame(vec![surface3]),
                    &mut crt,
                    &mut io,
                )
                .unwrap(),
            ProviderReturn::U32(0)
        );
        assert_eq!(crt.ddraw.primary, 0);
        assert!(crt.ddraw.surfaces.is_empty());
        assert!(crt.ddraw.surface_interfaces.is_empty());
    }

    #[derive(Default)]
    pub(super) struct DdrawTestIo {
        memory: Vec<u8>,
        next_allocation: u32,
        pub(super) allocations: BTreeMap<u32, u32>,
    }

    impl DdrawTestIo {
        pub(super) fn new(size: usize) -> Self {
            Self {
                memory: vec![0; size],
                next_allocation: size as u32,
                allocations: BTreeMap::new(),
            }
        }

        fn range(&self, address: u32, length: usize) -> Result<std::ops::Range<usize>, String> {
            let start = address as usize;
            let end = start
                .checked_add(length)
                .ok_or_else(|| "test memory range overflow".to_owned())?;
            if end > self.memory.len() {
                return Err("test memory access out of range".into());
            }
            Ok(start..end)
        }
    }

    impl GuestIo for DdrawTestIo {
        fn read_u32(&self, address: u32) -> Result<u32, String> {
            let range = self.range(address, 4)?;
            Ok(u32::from_le_bytes(
                self.memory[range].try_into().expect("four bytes"),
            ))
        }

        fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String> {
            self.write_bytes(address, &value.to_le_bytes())
        }

        fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
            let range = self.range(address, bytes.len())?;
            self.memory[range].copy_from_slice(bytes);
            Ok(())
        }

        fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String> {
            let range = self.range(address, length)?;
            Ok(self.memory[range].to_vec())
        }

        fn allocate(&mut self, size: u32) -> Result<u32, String> {
            self.allocate_aligned(size, 8)
        }

        fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String> {
            if alignment == 0 || !alignment.is_power_of_two() {
                return Err(format!("invalid test allocation alignment {alignment:#x}"));
            }
            let size = size.max(1);
            let mask = alignment - 1;
            let address = self
                .next_allocation
                .checked_add(mask)
                .map(|value| value & !mask)
                .ok_or_else(|| "test allocation alignment overflow".to_owned())?;
            let end = address
                .checked_add(size)
                .ok_or_else(|| "test allocation overflow".to_owned())?;
            self.memory.resize(end as usize, 0);
            self.allocations.insert(address, size);
            self.next_allocation = end;
            Ok(address)
        }

        fn free(&mut self, address: u32) -> Result<(), String> {
            self.allocations
                .remove(&address)
                .map(|_| ())
                .ok_or_else(|| "test free of unknown allocation".into())
        }

        fn allocation_size(&self, address: u32) -> Result<u32, String> {
            self.allocations
                .get(&address)
                .copied()
                .ok_or_else(|| "test allocation not found".into())
        }
    }

    #[test]
    fn legacy_ddsurface_desc_stays_within_108_byte_boundary() {
        let pointer = 0x100;
        let mut io = DdrawTestIo::new(pointer as usize + 108);
        io.write_u32(pointer, 108).unwrap();
        io.write_u32(
            pointer + 4,
            DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT,
        )
        .unwrap();
        io.write_u32(pointer + 8, 480).unwrap();
        io.write_u32(pointer + 12, 640).unwrap();
        io.write_u32(pointer + 72, 32).unwrap();
        io.write_u32(pointer + 76, 0x40).unwrap();
        io.write_u32(pointer + 84, 16).unwrap();
        io.write_u32(pointer + 88, 0x7c00).unwrap();
        io.write_u32(pointer + 92, 0x03e0).unwrap();
        io.write_u32(pointer + 96, 0x001f).unwrap();
        io.write_u32(pointer + 100, 0x8000).unwrap();
        io.write_u32(pointer + 104, DDSCAPS_PRIMARYSURFACE).unwrap();

        let descriptor = ddraw_surface_descriptor(&io, pointer, 1024, 768, 16).unwrap();
        assert_eq!(descriptor.0, 640);
        assert_eq!(descriptor.1, 480);
        assert_eq!(
            descriptor.2,
            DdrawPixelFormat {
                flags: 0x40,
                bit_count: 16,
                red_mask: 0x7c00,
                green_mask: 0x03e0,
                blue_mask: 0x001f,
                alpha_mask: 0x8000,
            }
        );
        assert_eq!(descriptor.3, DDSCAPS_PRIMARYSURFACE);
        assert_eq!(descriptor.4, 0);
        assert_eq!(descriptor.5, 0);

        // GetSurfaceDesc may be given the same legacy-sized structure. Writing
        // its DDSCAPS field must not touch the first byte beyond the 108-byte
        // caller-owned buffer.
        ddraw_write_desc_fields(
            &mut io,
            pointer,
            108,
            DDSD_CAPS,
            0,
            0,
            0,
            ddraw_default_pixel_format(16),
            None,
            DDSCAPS_PRIMARYSURFACE,
            0xfeed_beef,
        )
        .unwrap();
        assert_eq!(io.read_u32(pointer + 104).unwrap(), DDSCAPS_PRIMARYSURFACE);

        ddraw_write_desc_fields(
            &mut io,
            pointer,
            108,
            DDSD_PIXELFORMAT,
            0,
            0,
            0,
            descriptor.2,
            None,
            0,
            0,
        )
        .unwrap();
        assert_eq!(io.read_u32(pointer + 88).unwrap(), 0x7c00);
        assert_eq!(io.read_u32(pointer + 92).unwrap(), 0x03e0);
        assert_eq!(io.read_u32(pointer + 96).unwrap(), 0x001f);
        assert_eq!(io.read_u32(pointer + 100).unwrap(), 0x8000);
    }

    #[test]
    fn extended_ddsurface_desc_reads_caps2_only_when_present() {
        let pointer = 0x100;
        let mut io = DdrawTestIo::new(pointer as usize + 124);
        io.write_u32(pointer, 124).unwrap();
        io.write_u32(pointer + 4, DDSD_CAPS).unwrap();
        io.write_u32(pointer + 104, DDSCAPS_PRIMARYSURFACE).unwrap();
        io.write_u32(pointer + 108, 0x1234_5678).unwrap();

        let descriptor = ddraw_surface_descriptor(&io, pointer, 1024, 768, 16).unwrap();
        assert_eq!(descriptor.3, DDSCAPS_PRIMARYSURFACE);
        assert_eq!(descriptor.4, 0x1234_5678);

        ddraw_write_desc_fields(
            &mut io,
            pointer,
            124,
            DDSD_CAPS,
            0,
            0,
            0,
            descriptor.2,
            None,
            DDSCAPS_PRIMARYSURFACE,
            0x8765_4321,
        )
        .unwrap();
        assert_eq!(io.read_u32(pointer + 108).unwrap(), 0x8765_4321);
    }

    #[test]
    fn directdraw_16_bit_channel_masks_roundtrip_argb1555_and_argb4444() {
        let mut io = DdrawTestIo::new(0x2000);
        let formats = [
            DdrawPixelFormat {
                flags: 0x40,
                bit_count: 16,
                red_mask: 0x7c00,
                green_mask: 0x03e0,
                blue_mask: 0x001f,
                alpha_mask: 0x8000,
            },
            DdrawPixelFormat {
                flags: 0x40,
                bit_count: 16,
                red_mask: 0x0f00,
                green_mask: 0x00f0,
                blue_mask: 0x000f,
                alpha_mask: 0xf000,
            },
        ];

        for (index, pixel_format) in formats.into_iter().enumerate() {
            let pixels = 0x1000 + index as u32 * 2;
            let surface = DdrawSurface {
                width: 1,
                height: 1,
                pitch: 2,
                bpp: 16,
                pixel_format,
                caps: 0,
                caps2: 0,
                pixels,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: false,
                dc_count: 0,
            };

            // Fully opaque red should decode as red regardless of the 16-bit
            // channel layout, then blue should encode back into that layout.
            let red = pixel_format.alpha_mask | pixel_format.red_mask;
            io.write_bytes(pixels, &(red as u16).to_le_bytes()).unwrap();
            assert_eq!(
                ddraw_surface_to_bgra(&io, &surface, None).unwrap(),
                [0, 0, 255, 255]
            );

            ddraw_bgra_to_surface(&mut io, &surface, &[255, 0, 0, 255], None).unwrap();
            let expected = (pixel_format.alpha_mask | pixel_format.blue_mask) as u16;
            assert_eq!(io.read_bytes(pixels, 2).unwrap(), expected.to_le_bytes());
        }
    }

    #[test]
    fn directdraw_page_lock_nests_and_requires_a_matching_unlock() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io = DdrawTestIo::new(0x1000);
        let mut crt = CrtState::default();
        let (handle, surface) = ddraw_create_surface_object(
            &mut io,
            2,
            2,
            ddraw_default_pixel_format(16),
            DDSCAPS_SYSTEMMEMORY,
            0,
            false,
        )
        .unwrap();
        crt.ddraw.surfaces.insert(handle, surface);
        let mut invoke = |method, flags| {
            let identity = ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{method}")),
            );
            let target = registry.target_address(&identity).unwrap();
            let frame = GuestCallFrame {
                return_address: 0x004a_7be2,
                ecx: 0,
                argument_base: 0,
                arguments: vec![handle, flags],
            };
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap()
        };

        assert_eq!(invoke(37, 1), ProviderReturn::U32(DDERR_INVALIDPARAMS));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DDERR_NOTPAGELOCKED));
        assert_eq!(invoke(37, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(37, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(38, 0), ProviderReturn::U32(DDERR_NOTPAGELOCKED));
    }

    #[test]
    fn directdraw_hud_blit_clips_paired_coordinates_and_stretches_keyed_pixels() {
        let mut io=DdrawTestIo::new(0x2000);
        let fmt=ddraw_default_pixel_format(16);
        let (_,src)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        let (_,dst)=ddraw_create_surface_object(&mut io,5,1,fmt,0,0,false).unwrap();
        io.write_bytes(src.pixels,&[1,0,2,0,3,0,0xee,0xee]).unwrap();
        io.write_bytes(dst.pixels,&[9,0,9,0,9,0,9,0,9,0,0xaa,0xaa]).unwrap();
        ddraw_copy_rect(&mut io,&dst,(-1,0,2,1),&src,(0,0,3,1),Some(2),None).unwrap();
        assert_eq!(io.read_bytes(dst.pixels,12).unwrap(),[9,0,3,0,9,0,9,0,9,0,0xaa,0xaa]);
        ddraw_copy_rect(&mut io,&dst,(0,0,4,1),&src,(0,0,2,1),Some(2),None).unwrap();
        assert_eq!(io.read_bytes(dst.pixels,12).unwrap(),[1,0,1,0,9,0,9,0,9,0,0xaa,0xaa]);
    }

    #[test]
    fn directdraw_blt_effect_keys_are_temporary_inclusive_ranges(){
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (src,source)=ddraw_create_surface_object(&mut io,4,1,fmt,0,0,false).unwrap();
        let (dst,dest)=ddraw_create_surface_object(&mut io,4,1,fmt,0,0,false).unwrap();
        let (sp,dp)=(source.pixels,dest.pixels);
        crt.ddraw.surfaces.insert(src,source);
        crt.ddraw.surfaces.insert(dst,dest);
        io.write_bytes(sp,&[1,0,2,0,3,0,4,0]).unwrap();
        let before=[8,0,8,0,9,0,7,0];
        io.write_bytes(dp,&before).unwrap();
        for (off,value) in [(0,100),(84,8),(88,9),(92,2),(96,3)] {
            io.write_u32(0x100+off,value).unwrap();
        }
        let id=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_5".into()));
        let target=registry.target_address(&id).unwrap();
        let invoke=|flags:u32,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let frame=GuestCallFrame{return_address:0,ecx:0,argument_base:0,arguments:vec![dst,0,src,0,flags,0x100]};
            registry.invoke_with_io(&id,target,&frame,crt,io).unwrap()
        };
        let flags=DDBLT_KEYDESTOVERRIDE|DDBLT_KEYSRCOVERRIDE;
        assert_eq!(invoke(flags,&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_bytes(dp,8).unwrap(),[1,0,8,0,9,0,7,0]);
        assert_eq!(crt.ddraw.surfaces[&src].src_color_key,None);
        assert_eq!(crt.ddraw.surfaces[&dst].dest_color_key,None);
        io.write_bytes(dp,&before).unwrap();
        io.write_u32(0x100+96,1).unwrap(); // inverted source range
        assert_eq!(invoke(flags,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        assert_eq!(invoke(flags|DDBLT_KEYSRC,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        assert_eq!(io.read_bytes(dp,8).unwrap(),before);
    }

    #[test]
    fn directdraw_destination_keyed_blits_preserve_occluding_pixels() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (src_handle,mut src)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        let (dst_handle,dst)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        let src_pixels=src.pixels;
        let dst_pixels=dst.pixels;
        src.src_color_key=Some(2);
        let before=[9,0,9,0,8,0,0xaa,0xaa];
        io.write_bytes(src_pixels,&[1,0,2,0,3,0,0xbb,0xbb]).unwrap();
        io.write_bytes(dst_pixels,&before).unwrap();
        crt.ddraw.surfaces.insert(src_handle,src);
        crt.ddraw.surfaces.insert(dst_handle,dst);
        let blt=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_5".into()));
        let fast=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_7".into()));
        for (identity,args) in [
            (blt,vec![dst_handle,0,src_handle,0,DDBLT_KEYSRC|DDBLT_KEYDEST,0]),
            (fast,vec![dst_handle,0,0,src_handle,0,DDBLTFAST_SRCCOLORKEY|DDBLTFAST_DESTCOLORKEY]),
        ] {
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame{return_address:0,ecx:0,argument_base:0,arguments:args};
            crt.ddraw.surfaces.get_mut(&dst_handle).unwrap().dest_color_key=None;
            io.write_bytes(dst_pixels,&before).unwrap();
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(DDERR_NOCOLORKEY));
            assert_eq!(io.read_bytes(dst_pixels,8).unwrap(),before);
            crt.ddraw.surfaces.get_mut(&dst_handle).unwrap().dest_color_key=Some(9);
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(DD_OK));
            assert_eq!(io.read_bytes(dst_pixels,8).unwrap(),[1,0,9,0,8,0,0xaa,0xaa]);
        }
        let src=&crt.ddraw.surfaces[&src_handle];
        let dst=&crt.ddraw.surfaces[&dst_handle];
        // Clipping preserves the original stretch mapping: the first
        // destination pixel samples opaque source, the next two sample key 2.
        io.write_bytes(dst_pixels,&[9,0,8,0,9,0,0xaa,0xaa]).unwrap();
        ddraw_copy_rect(&mut io,dst,(-1,0,5,1),src,(0,0,3,1),Some(2),Some(9)).unwrap();
        assert_eq!(io.read_bytes(dst_pixels,8).unwrap(),[1,0,8,0,9,0,0xaa,0xaa]);
    }

    #[test]
    fn directdraw_hud_self_blit_snapshots_vertical_overlap() {
        let mut io=DdrawTestIo::new(0x2000);
        let (_,s)=ddraw_create_surface_object(&mut io,1,3,ddraw_default_pixel_format(16),0,0,false).unwrap();
        io.write_bytes(s.pixels,&[1,0,0,0,2,0,0,0,3,0,0,0]).unwrap();
        ddraw_copy_rect(&mut io,&s,(0,1,1,3),&s,(0,0,1,2),None,None).unwrap();
        assert_eq!(io.read_bytes(s.pixels,12).unwrap(),[1,0,0,0,1,0,0,0,2,0,0,0]);
    }

    #[test]
    fn directdraw_wide_dc_honors_masks_and_preserves_padding_and_unused_bits() {
        let mut io=DdrawTestIo::new(0x2000);
        for bpp in [24,32] {
            let mut fmt=ddraw_default_pixel_format(bpp);
            // In this valid RGB ordering the red byte is lowest, not highest.
            fmt.red_mask=0x000000ff;
            fmt.blue_mask=0x00ff0000;
            let (_,surface)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
            let before=if bpp==24 {vec![0x11,0x22,0x33,0x44,0x55,0x66,0xab,0xcd]}
                else {vec![0x11,0x22,0x33,0x7a,0x44,0x55,0x66,0x8b]};
            io.write_bytes(surface.pixels,&before).unwrap();
            let mut bgra=ddraw_surface_to_bgra(&io,&surface,None).unwrap();
            assert_eq!(bgra,[0x33,0x22,0x11,255,0x66,0x55,0x44,255]);
            bgra[4..8].copy_from_slice(&[0xdd,0xcc,0xbb,255]);
            ddraw_bgra_to_surface(&mut io,&surface,&bgra,None).unwrap();
            let mut expected=before.clone();
            let at=if bpp==24 {3}else{4};
            expected[at..at+3].copy_from_slice(&[0xbb,0xcc,0xdd]);
            assert_eq!(io.read_bytes(surface.pixels,8).unwrap(),expected);
        }
        let mut fmt=ddraw_default_pixel_format(32);
        fmt.red_mask=0x3ff0_0000;fmt.green_mask=0x000f_fc00;fmt.blue_mask=0x0000_03ff;fmt.alpha_mask=0xc000_0000;
        let (_,surface)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
        let before=[0x3ff0_0000u32,0x8000_03ffu32];
        let bytes=before.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
        io.write_bytes(surface.pixels,&bytes).unwrap();
        let mut bgra=ddraw_surface_to_bgra(&io,&surface,None).unwrap();
        assert_eq!(bgra,[0,0,255,255,255,0,0,255]);
        bgra[4..8].copy_from_slice(&[0,255,0,255]);
        ddraw_bgra_to_surface(&mut io,&surface,&bgra,None).unwrap();
        assert_eq!(io.read_u32(surface.pixels).unwrap(),before[0]); // unchanged native alpha
        assert_eq!(io.read_u32(surface.pixels+4).unwrap(),0xc00f_fc00);
        fmt.blue_mask=fmt.red_mask;
        assert!(ddraw_wide_rgb_masks(fmt,32).is_err());
        fmt.blue_mask=0x8000_0001;
        assert!(ddraw_wide_rgb_masks(fmt,32).is_err());
    }

    #[test]
    fn directdraw_hud_dc_preserves_untouched_alpha_word_and_padding() {
        let mut io=DdrawTestIo::new(0x2000);
        let mut fmt=ddraw_default_pixel_format(16);
        fmt.red_mask=0x7c00; fmt.green_mask=0x03e0; fmt.blue_mask=0x001f; fmt.alpha_mask=0x8000;
        let (_,s)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        io.write_bytes(s.pixels,&[0,0,0,0,0,0,0xab,0xcd]).unwrap();
        let mut bgra=ddraw_surface_to_bgra(&io,&s,None).unwrap();
        bgra[4..8].copy_from_slice(&[0,255,0,255]);
        ddraw_bgra_to_surface(&mut io,&s,&bgra,None).unwrap();
        assert_eq!(io.read_bytes(s.pixels,8).unwrap(),[0,0,0xe0,0x83,0,0,0xab,0xcd]);
        // RGB555 has an unused high bit rather than an alpha channel.
        fmt.alpha_mask=0;
        let (_,s)=ddraw_create_surface_object(&mut io,3,1,fmt,0,0,false).unwrap();
        io.write_bytes(s.pixels,&[0,0,0,0x80,0,0,0xab,0xcd]).unwrap();
        let mut bgra=ddraw_surface_to_bgra(&io,&s,None).unwrap();
        bgra[4..8].copy_from_slice(&[0,255,0,255]);
        ddraw_bgra_to_surface(&mut io,&s,&bgra,None).unwrap();
        assert_eq!(io.read_bytes(s.pixels,8).unwrap(),[0,0,0xe0,0x83,0,0,0xab,0xcd]);
    }

    #[test]
    fn retail_fallback_sprite_uses_effective_scale_and_excludes_measured_draws() {
        let mut io=DdrawTestIo::new(0x1000);
        let format=ddraw_default_pixel_format(16);
        let (_,src)=ddraw_create_surface_object(&mut io,16,8,format,0,0,false).unwrap();
        // This is a geometry-only test: do not allocate a full framebuffer.
        let mut dest=src.clone();
        dest.width=1920; dest.height=1080;
        let rect=(10,10,26,18);
        let raw=Some((0,0,16,8));
        let transform=|scale,origin,self_copy| retail_fallback_sprite_rect(scale,0x004a_6b0d,origin,self_copy,&src,&dest,raw,rect);
        assert_eq!(transform(100,None,false),None);
        assert_eq!(transform(200,None,false),Some((20,20,52,36)));
        assert_eq!(transform(200,Some(0x004b_b4fe),false),None);
        assert_eq!(transform(200,Some(0x004b_3fe5),false),None);
        assert_eq!(transform(200,None,true),None);
        let mut retail=dest.clone();retail.width=640;retail.height=480;
        assert_eq!(retail_fallback_sprite_rect(200,0x004a_6b0d,None,false,&src,&retail,raw,rect),None);
    }

    #[test]
    fn directdraw_blt_source_key_preserves_matching_destination_pixels() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io = DdrawTestIo::new(0x1000);
        let mut crt = CrtState::default();
        let format = ddraw_default_pixel_format(16);
        let (source, src) =
            ddraw_create_surface_object(&mut io, 2, 1, format, 0, 0, false).unwrap();
        let (destination, dst) =
            ddraw_create_surface_object(&mut io, 2, 1, format, 0, 0, false).unwrap();
        io.write_bytes(src.pixels, &[0x1f, 0, 0xe0, 7]).unwrap();
        io.write_bytes(dst.pixels, &[0, 0xf8, 0, 0xf8]).unwrap();
        let destination_pixels = dst.pixels;
        crt.ddraw.surfaces.insert(destination, dst);
        crt.ddraw.surfaces.insert(source, src);
        let identity = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDrawSurface_5".into()),
        );
        let target = registry.target_address(&identity).unwrap();
        let frame = GuestCallFrame {
            return_address: 0x004a_6b0d,
            ecx: 0,
            argument_base: 0,
            arguments: vec![
                destination,
                0,
                source,
                0,
                DDBLT_WAIT | DDBLT_ASYNC | DDBLT_KEYSRC,
                0,
            ],
        };

        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DDERR_NOCOLORKEY)
        );
        let desc = 0x100;
        io.write_u32(desc, 108).unwrap();
        io.write_u32(
            desc + 4,
            DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_CKSRCBLT | DDSD_CKDESTBLT,
        )
        .unwrap();
        io.write_u32(desc+48,0xf800).unwrap();
        io.write_u32(desc+52,0xf800).unwrap();
        io.write_u32(desc + 8, 1).unwrap();
        io.write_u32(desc + 12, 2).unwrap();
        io.write_u32(desc + 104, DDSCAPS_SYSTEMMEMORY).unwrap();
        let create = ImportIdentity::new(
            "DDRAW.dll",
            ImportSymbol::Name("__com_IDirectDraw_CreateSurface".into()),
        );
        let result = registry
            .invoke_with_io(
                &create,
                registry.target_address(&create).unwrap(),
                &GuestCallFrame {
                    return_address: 0x004a_8462,
                    ecx: 0,
                    argument_base: 0,
                    arguments: vec![0, desc, 0x200, 0],
                },
                &mut crt,
                &mut io,
            )
            .unwrap();
        assert_eq!(result, ProviderReturn::U32(DD_OK));
        let keyed_source = io.read_u32(0x200).unwrap();
        let keyed = &crt.ddraw.surfaces[&keyed_source];
        assert_eq!(keyed.src_color_key, Some(0));
        assert_eq!(keyed.dest_color_key, Some(0xf800));
        io.write_bytes(keyed.pixels, &[0, 0, 0xe0, 7]).unwrap();
        let get_desc=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_22".into()));
        let output=0x300;
        io.write_u32(output,108).unwrap();
        assert_eq!(registry.invoke_with_io(&get_desc,registry.target_address(&get_desc).unwrap(),
            &GuestCallFrame{return_address:0,ecx:0,argument_base:0,arguments:vec![keyed_source,output]},
            &mut crt,&mut io).unwrap(),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_u32(output+4).unwrap()&(DDSD_CKDESTBLT|DDSD_CKSRCBLT),DDSD_CKDESTBLT|DDSD_CKSRCBLT);
        assert_eq!(io.read_u32(output+48).unwrap(),0xf800);
        assert_eq!(io.read_u32(output+52).unwrap(),0xf800);
        assert_eq!(io.read_u32(output+64).unwrap(),0);
        assert_eq!(io.read_u32(output+68).unwrap(),0);
        let mut frame = frame;
        frame.arguments[2] = keyed_source;
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(DD_OK)
        );
        assert_eq!(
            io.read_bytes(destination_pixels, 4).unwrap(),
            [0, 0xf8, 0xe0, 7]
        );
        assert_eq!(crt.ddraw.primary_copies, 0); // offscreen
        crt.ddraw.primary = destination;
        assert_eq!(registry.invoke_with_io(&identity, target, &frame, &mut crt, &mut io).unwrap(), ProviderReturn::U32(DD_OK));
        assert_eq!(crt.ddraw.primary_copies, 1);
        frame.arguments[2] = source; // no source key: rejected
        assert_eq!(registry.invoke_with_io(&identity, target, &frame, &mut crt, &mut io).unwrap(), ProviderReturn::U32(DDERR_NOCOLORKEY));
        assert_eq!(crt.ddraw.primary_copies, 1);
    }

    #[test]
    fn directdraw_surface_getdc_stages_rgb565_and_releases_back_to_surface() {
        let mut crt = CrtState::default();
        let surface_handle = 0x7100;
        let surface = DdrawSurface {
            width: 1,
            height: 1,
            pitch: 2,
            bpp: 16,
            pixel_format: ddraw_default_pixel_format(16),
            caps: 0,
            caps2: 0,
            pixels: 0x1000,
            locked: false,
            lost: false,
            attached: Vec::new(),
            palette: 0,
            src_color_key: None,
            dest_color_key: None,
            is_primary: false,
            dc_count: 0,
        };
        crt.ddraw.surfaces.insert(surface_handle, surface);
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &0xf800u16.to_le_bytes()).unwrap();

        let hdc = ddraw_surface_get_dc(&mut crt, &mut io, surface_handle).unwrap();
        let dc = match crt.gdi_objects.get(&hdc).unwrap() {
            GdiObject::Dc(dc) => dc,
            other => panic!("expected GDI DC, got {other:?}"),
        };
        let bitmap = match crt.gdi_objects.get(&dc.bitmap).unwrap() {
            GdiObject::Bitmap(bitmap) => bitmap,
            other => panic!("expected GDI bitmap, got {other:?}"),
        };
        assert_eq!(bitmap.bpp, 32);
        assert_eq!(io.read_bytes(bitmap.pixels, 4).unwrap(), [0, 0, 255, 255]);

        // Simulate GDI drawing a blue pixel into the staging bitmap.
        io.write_bytes(bitmap.pixels, &[255, 0, 0, 255]).unwrap();
        assert_eq!(
            ddraw_surface_release_dc(&mut crt, &mut io, surface_handle, hdc).unwrap(),
            DD_OK
        );
        assert_eq!(io.read_bytes(0x1000, 2).unwrap(), 0x001fu16.to_le_bytes());
        assert_eq!(crt.ddraw.surfaces[&surface_handle].dc_count, 0);
        assert!(!crt.ddraw.surface_dcs.contains_key(&surface_handle));
        assert!(!crt.gdi_objects.contains_key(&hdc));
        assert!(io.allocations.is_empty());
    }
    #[test]
    fn directdraw_dc_teardown_reclaims_staging_and_rejects_generic_deletion() {
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x2000);
        for destroy in [false,true] {
            let (handle,surface)=ddraw_create_surface_object(&mut io,2,1,ddraw_default_pixel_format(16),0,0,false).unwrap();
            let pixels=surface.pixels;
            let vtable=io.read_u32(handle).unwrap();
            crt.ddraw.surface_allocations.insert(handle,(pixels,vtable));
            crt.ddraw.surfaces.insert(handle,surface);
            let hdc=ddraw_surface_get_dc(&mut crt,&mut io,handle).unwrap();
            let dc=crt.ddraw.surface_dcs[&handle].clone();
            crt.gdi_dc_brushes.insert(hdc,0x1234);
            // Generic GDI deletion cannot invalidate a DirectDraw-owned DC.
            assert!(!gdi_delete_dc(&mut crt,hdc));
            assert!(!gdi_delete_object(&mut io,&mut crt,dc.bitmap).unwrap());
            io.write_bytes(dc.staging_pixels,&[255,0,0,255]).unwrap();
            if destroy {
                ddraw_destroy_surface_object(&mut crt,&mut io,handle).unwrap();
                // The backing no longer exists: destruction does not write.
                assert_eq!(io.read_bytes(pixels,2).unwrap(),[0,0]);
            } else {
                assert_eq!(ddraw_surface_release_dc(&mut crt,&mut io,handle,hdc).unwrap(),DD_OK);
                assert_eq!(io.read_bytes(pixels,2).unwrap(),0x001fu16.to_le_bytes());
                ddraw_destroy_surface_object(&mut crt,&mut io,handle).unwrap();
            }
            assert!(!crt.gdi_objects.contains_key(&hdc));
            assert!(!crt.gdi_objects.contains_key(&dc.bitmap));
            assert!(!crt.gdi_dc_brushes.contains_key(&hdc));
            assert!(!crt.ddraw.surface_dcs.contains_key(&handle));
            assert!(io.allocations.is_empty());
        }
    }

    #[test]
    fn directdraw_palette_attachment_balances_references_and_allocations() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let invoke=|name:&str,args:Vec<u32>,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(name.into()));
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame{return_address:0,ecx:0,argument_base:0,arguments:args};
            registry.invoke_with_io(&identity,target,&frame,crt,io).unwrap()
        };
        assert_eq!(invoke("DirectDrawCreate",vec![0,0x100,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        let dd=io.read_u32(0x100).unwrap();
        for out in [0x104,0x108] {
            assert_eq!(invoke("__com_IDirectDraw_CreatePalette",vec![dd,4,0x400,out,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        }
        let p=io.read_u32(0x104).unwrap();
        let q=io.read_u32(0x108).unwrap();
        let pv=io.read_u32(p).unwrap();
        let qv=io.read_u32(q).unwrap();
        let (handle,surface)=ddraw_create_surface_object(&mut io,2,2,ddraw_default_pixel_format(8),0,0,false).unwrap();
        crt.ddraw.surfaces.insert(handle,surface);
        let set="__com_IDirectDrawSurface_31";
        let release="__com_IDirectDrawPalette_2";
        for _ in 0..2 {
            assert_eq!(invoke(set,vec![handle,p],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
            assert_eq!(io.read_u32(p+4).unwrap(),2);
        }
        assert_eq!(invoke(release,vec![p],&mut crt,&mut io),ProviderReturn::U32(1));
        assert_eq!(invoke(set,vec![handle,q],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert!(!crt.ddraw.palettes.contains_key(&p));
        assert!(!io.allocations.contains_key(&p));
        assert!(!io.allocations.contains_key(&pv));
        assert_eq!(io.read_u32(q+4).unwrap(),2);
        assert_eq!(invoke(set,vec![handle,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_u32(q+4).unwrap(),1);
        assert_eq!(invoke(set,vec![handle,q],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(release,vec![q],&mut crt,&mut io),ProviderReturn::U32(1));
        ddraw_destroy_surface_object(&mut crt,&mut io,handle).unwrap();
        assert!(!crt.ddraw.palettes.contains_key(&q));
        assert!(!io.allocations.contains_key(&q));
        assert!(!io.allocations.contains_key(&qv));
    }

    #[test]
    fn directdraw_surface_getcaps_respects_interface_structure_size() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (base,surface)=ddraw_create_surface_object(&mut io,2,2,fmt,0x40,0x100,false).unwrap();
        crt.ddraw.surfaces.insert(base,surface);
        let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_14".into()));
        let target=registry.target_address(&identity).unwrap();
        for version in 1..=4 {
            let view=ddraw_surface_interface_handle(&mut crt,&mut io,base,version).unwrap();
            io.write_bytes(0x100,&[0xaa;20]).unwrap();
            let frame=GuestCallFrame{return_address:0,ecx:0,argument_base:0,arguments:vec![view,0x100]};
            assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(DD_OK));
            assert_eq!(io.read_u32(0x100).unwrap(),0x40);
            if version<4 {
                assert_eq!(io.read_bytes(0x104,16).unwrap(),[0xaa;16]);
            } else {
                assert_eq!(io.read_u32(0x104).unwrap(),0x100);
                assert_eq!(io.read_bytes(0x108,8).unwrap(),[0;8]);
                assert_eq!(io.read_u32(0x110).unwrap(),0xaaaaaaaa);
            }
        }
    }

    #[test]
    fn directdraw_colorfill_uses_actual_pe32_ddbltfx_fill_union() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (dst,dest)=ddraw_create_surface_object(&mut io,2,2,fmt,0,0,false).unwrap();
        let pixels=dest.pixels;
        let pitch=dest.pitch;
        crt.ddraw.surfaces.insert(dst,dest);
        let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name("__com_IDirectDrawSurface_5".into()));
        let target=registry.target_address(&identity).unwrap();
        let fill=|source:u32,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let frame=GuestCallFrame{return_address:0x004a825b,ecx:0,argument_base:0,
                arguments:vec![dst,0,source,0,DDBLT_WAIT|DDBLT_COLORFILL,0x100]};
            registry.invoke_with_io(&identity,target,&frame,crt,io).unwrap()
        };
        io.write_u32(0x100,100).unwrap();
        io.write_u32(0x100+48,0x780014d6).unwrap(); // unrelated Z-source union
        io.write_u32(0x100+80,0x000007e0).unwrap();
        assert_eq!(fill(0,&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        for y in 0..2 {
            assert_eq!(io.read_bytes(pixels+y*pitch,4).unwrap(),[0xe0,0x07,0xe0,0x07]);
        }
        io.write_u32(0x100,83).unwrap();
        io.write_u32(0x100+80,0xf800).unwrap();
        assert_eq!(fill(0,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        io.write_u32(0x100,100).unwrap();
        assert_eq!(fill(dst,&mut crt,&mut io),ProviderReturn::U32(DDERR_INVALIDPARAMS));
        for y in 0..2 {
            assert_eq!(io.read_bytes(pixels+y*pitch,4).unwrap(),[0xe0,0x07,0xe0,0x07]);
        }
    }

    #[test]
    fn directdraw_blits_respect_busy_lost_and_removed_keys() {
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_ddraw(&mut registry).unwrap();
        let mut io=DdrawTestIo::new(0x2000);
        let mut crt=CrtState::default();
        let fmt=ddraw_default_pixel_format(16);
        let (src,source)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
        let (dst,mut dest)=ddraw_create_surface_object(&mut io,2,1,fmt,0,0,false).unwrap();
        let pixels=dest.pixels;
        dest.attached.push(src);
        crt.ddraw.surfaces.insert(src,source);
        crt.ddraw.surfaces.insert(dst,dest);
        let invoke=|index:usize,args:Vec<u32>,crt:&mut CrtState,io:&mut DdrawTestIo| {
            let identity=ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")));
            let target=registry.target_address(&identity).unwrap();
            let frame=GuestCallFrame{return_address:0,ecx:0,argument_base:0,arguments:args};
            registry.invoke_with_io(&identity,target,&frame,crt,io).unwrap()
        };
        io.write_u32(0x100,5).unwrap(); io.write_u32(0x104,5).unwrap();
        assert_eq!(invoke(29,vec![src,DDCKEY_SRCBLT,0x100],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(29,vec![src,DDCKEY_SRCBLT,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(invoke(16,vec![src,DDCKEY_SRCBLT,0x100],&mut crt,&mut io),ProviderReturn::U32(DDERR_NOCOLORKEY));
        assert_eq!(invoke(5,vec![dst,0,src,0,DDBLT_KEYSRC,0],&mut crt,&mut io),ProviderReturn::U32(DDERR_NOCOLORKEY));
        io.write_u32(pixels,0x1234_5678).unwrap();
        for (method,args) in [(5,vec![dst,0,src,0,0,0]),(7,vec![dst,0,0,src,0,0]),(11,vec![dst,src,0])] {
            crt.ddraw.surfaces.get_mut(&src).unwrap().locked=true;
            assert_eq!(invoke(method,args.clone(),&mut crt,&mut io),ProviderReturn::U32(DDERR_SURFACEBUSY));
            crt.ddraw.surfaces.get_mut(&src).unwrap().locked=false;
            crt.ddraw.surfaces.get_mut(&dst).unwrap().dc_count=1;
            assert_eq!(invoke(method,args.clone(),&mut crt,&mut io),ProviderReturn::U32(DDERR_SURFACEBUSY));
            crt.ddraw.surfaces.get_mut(&dst).unwrap().dc_count=0;
            crt.ddraw.surfaces.get_mut(&src).unwrap().lost=true;
            assert_eq!(invoke(method,args.clone(),&mut crt,&mut io),ProviderReturn::U32(DDERR_SURFACELOST));
            crt.ddraw.surfaces.get_mut(&src).unwrap().lost=false;
            assert_eq!(io.read_u32(pixels).unwrap(),0x1234_5678);
        }
        assert_eq!(invoke(5,vec![dst,0,src,0,0,0],&mut crt,&mut io),ProviderReturn::U32(DD_OK));
        assert_eq!(io.read_u32(pixels).unwrap(),0);
    }

    #[test]
    fn directdraw_surface_status_reports_lost_and_busy_states() {
        let mut crt = CrtState::default();
        let surface_handle = 0x7200;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 1,
                height: 1,
                pitch: 2,
                bpp: 16,
                pixel_format: ddraw_default_pixel_format(16),
                caps: 0,
                caps2: 0,
                pixels: 0x1000,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: false,
                dc_count: 0,
            },
        );
        assert_eq!(ddraw_surface_ready_status(&crt, surface_handle), DD_OK);
        crt.ddraw.surfaces.get_mut(&surface_handle).unwrap().locked = true;
        assert_eq!(
            ddraw_surface_ready_status(&crt, surface_handle),
            DDERR_SURFACEBUSY
        );
        let surface = crt.ddraw.surfaces.get_mut(&surface_handle).unwrap();
        surface.locked = false;
        surface.lost = true;
        assert_eq!(
            ddraw_surface_ready_status(&crt, surface_handle),
            DDERR_SURFACELOST
        );
        assert_eq!(
            ddraw_surface_ready_status(&crt, 0xdead),
            DDERR_INVALIDOBJECT
        );
    }

    #[test]
    fn gdi_blit_to_window_surface_uses_actual_argb1555_masks() {
        let mut crt = CrtState::default();
        let dest_hdc = 0x7100;
        let src_hdc = 0x7110;
        let src_bitmap = 0x7120;
        let surface_handle = 0x7130;
        let format = DdrawPixelFormat {
            flags: 0x40,
            bit_count: 16,
            red_mask: 0x7c00,
            green_mask: 0x03e0,
            blue_mask: 0x001f,
            alpha_mask: 0x8000,
        };
        crt.ddraw.primary = surface_handle;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 1,
                height: 1,
                pitch: 2,
                bpp: 16,
                pixel_format: format,
                caps: 0,
                caps2: 0,
                pixels: 0x1100,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: true,
                dc_count: 0,
            },
        );
        crt.gdi_objects.insert(
            dest_hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0x1234,
                is_window_dc: true,
                font: 0,
                text_color: 0,
                bk_color: 0,
                bk_mode: 2,
            }),
        );
        crt.gdi_objects.insert(
            src_bitmap,
            GdiObject::Bitmap(GdiBitmap {
                width: 1,
                height: 1,
                bpp: 32,
                pixels: 0x1000,
            }),
        );
        crt.gdi_objects.insert(
            src_hdc,
            GdiObject::Dc(GdiDc {
                bitmap: src_bitmap,
                hwnd: 0,
                is_window_dc: false,
                font: 0,
                text_color: 0,
                bk_color: 0,
                bk_mode: 2,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &[0, 0, 255, 255]).unwrap();
        io.write_bytes(0x1100, &[0, 0]).unwrap();

        gdi_blit(&mut io, &mut crt, dest_hdc, 0, 0, 1, 1, src_hdc, 0, 0, 1, 1).unwrap();
        assert_eq!(io.read_bytes(0x1100, 2).unwrap(), (0xfc00u16).to_le_bytes());

        // Exercise a clipped, pitched destination and nonstandard RGB byte order
        // in both wide formats, keeping unused bits and outside pixels intact.
        for (bpp, masks, expected) in [
            (24, [0x0000ff, 0x00ff00, 0xff0000, 0], vec![255, 0, 0]),
            (32, [0x000000ff, 0x0000ff00, 0x00ff0000, 0], vec![255, 0, 0, 0x5a]),
            (16, [0x7c00, 0x03e0, 0x001f, 0], vec![0x00, 0xfc]),
        ] {
            let bytes = (bpp / 8) as usize;
            let surface = crt.ddraw.surfaces.get_mut(&surface_handle).unwrap();
            surface.width = 2;
            surface.height = 2;
            surface.pitch = 12;
            surface.bpp = bpp;
            surface.pixel_format = DdrawPixelFormat {
                bit_count: bpp, red_mask: masks[0], green_mask: masks[1],
                blue_mask: masks[2], alpha_mask: masks[3], flags: 0x40,
            };
            let mut original = vec![0x5a; 24];
            if bpp == 16 { original[12+bytes+1] |= 0x80; }
            io.write_bytes(0x1100, &original).unwrap();
            gdi_blit(&mut io, &mut crt, dest_hdc, 1, 1, 2, 1, src_hdc, 0, 0, 1, 1).unwrap();
            let mut wanted = original;
            wanted[12+bytes..12+2*bytes].copy_from_slice(&expected);
            assert_eq!(io.read_bytes(0x1100, 24).unwrap(), wanted);
        }
        // Reject overlap in a wide format before touching the destination.
        let surface = crt.ddraw.surfaces.get_mut(&surface_handle).unwrap();
        surface.bpp = 32;
        surface.pixel_format = DdrawPixelFormat {
            flags: 0x40, bit_count: 32, red_mask: 0xff, green_mask: 0xff,
            blue_mask: 0xff0000, alpha_mask: 0,
        };
        let before = io.read_bytes(0x1100, 24).unwrap();
        assert!(gdi_blit(&mut io, &mut crt, dest_hdc, 0, 0, 2, 2, src_hdc, 0, 0, 1, 1).is_err());
        assert_eq!(io.read_bytes(0x1100, 24).unwrap(), before);
    }

    #[cfg(feature = "system-fonts")]
    #[test]
    fn system_font_gdi_raster_preserves_key_and_clip() {
        let font = crate::system_font::cached(&crate::system_font::Request {
            family:"Arial".into(), height:-10, width:6, weight:600, italic:false, charset:0,
        }).expect("local sans-serif font required");
        let key = [0,0,0,255];
        let ink = [0,255,0,255];
        let mut frame = key.repeat(40*20);
        gdi_raster_system_line(&mut frame,40,(2,1,38,19),2,1,b"Rounds",&font,ink,None);
        assert!(frame.chunks_exact(4).any(|p| p==ink));
        assert!(frame.chunks_exact(4).all(|p| p==key || p==ink));
        for y in 0..20 {
            for x in 0..40 {
                if x<2 || x>=38 || y<1 || y>=19 {
                    assert_eq!(&frame[(y*40+x)*4..(y*40+x+1)*4], &key);
                }
            }
        }
    }

    #[test]
    fn draw_text_a_rasterizes_glyphs_into_selected_bitmap() {
        let mut crt = CrtState::default();
        let hdc = 0x7400;
        let bitmap = 0x7410;
        let font = 0x7420;
        crt.gdi_objects.insert(
            bitmap,
            GdiObject::Bitmap(GdiBitmap {
                width: 16,
                height: 10,
                bpp: 32,
                pixels: 0x1000,
            }),
        );
        crt.gdi_objects.insert(
            font,
            GdiObject::Font(GdiFont {
                height: 10,
                width: 0,
                weight: 400,
                italic: false,
                charset: 0,
                facename: "Arial".into(),
            }),
        );
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap,
                hwnd: 0,
                is_window_dc: false,
                font,
                text_color: 0x0000_00ff,
                bk_color: 0x00ff_ffff,
                bk_mode: 1,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &vec![0; 16 * 10 * 4]).unwrap();

        let height = gdi_draw_text(&mut io, &crt, hdc, b"A", (0, 0, 8, 8), 0x180, 0).unwrap();
        assert_eq!(height, 10);
        // The top row of the A has lit center columns; COLORREF red is BGRA [0,0,255,255].
        assert_eq!(io.read_bytes(0x1000 + 1 * 4, 4).unwrap(), [0, 0, 255, 255]);
        assert_eq!(io.read_bytes(0x1000, 4).unwrap(), [0, 0, 0, 0]);
        // The next scanline starts at the same x and draws the left stroke.
        assert_eq!(io.read_bytes(0x1000 + 16 * 4, 4).unwrap(), [0, 0, 255, 255]);
        if let Some(GdiObject::Font(f))=crt.gdi_objects.get_mut(&font) {
            f.width=6; f.weight=700;
        }
        io.write_bytes(0x1000,&vec![0;16*10*4]).unwrap();
        gdi_draw_text(&mut io,&crt,hdc,b"HH",(0,0,16,10),0x180,0).unwrap();
        // The horizontal bar may be solid but the measured bearing separates letters.
        let row=io.read_bytes(0x1000+5*16*4,16*4).unwrap();
        assert_eq!(&row[5*4..6*4],&[0,0,0,0]);
        assert_eq!(&row[11*4..12*4],&[0,0,0,0]);
    }

    #[test]
    fn draw_text_a_rasterizes_window_dc_into_primary_rgb565_surface() {
        let mut crt = CrtState::default();
        let surface_handle = 0x7000;
        let hdc = 0x7010;
        let pixel_format = ddraw_default_pixel_format(16);
        crt.ddraw.primary = surface_handle;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 8,
                height: 8,
                pitch: 16,
                bpp: 16,
                pixel_format,
                caps: 0,
                caps2: 0,
                pixels: 0x1000,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: true,
                dc_count: 0,
            },
        );
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0x1234,
                is_window_dc: true,
                font: 0,
                text_color: 0x0000_00ff,
                bk_color: 0x00ff_ffff,
                bk_mode: 1,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &vec![0; 8 * 8 * 2]).unwrap();

        assert_eq!(
            gdi_draw_text(&mut io, &crt, hdc, b"A", (0, 0, 8, 8), 0x180, 0).unwrap(),
            16
        );
        let output = io.read_bytes(0x1000, 8 * 8 * 2).unwrap();
        assert!(output.chunks_exact(2).any(|pixel| {
            let value = u16::from_le_bytes([pixel[0], pixel[1]]);
            value & pixel_format.red_mask as u16 == pixel_format.red_mask as u16
        }));
    }

    #[test]
    fn system_font_ink_above_cell_survives_bottom_clip(){
        let f=crate::system_font::Font::test_overhang_font();
        assert_eq!(f.upper_overhang(),2);
        assert!(gdi_line_can_reach_clip(4,4,f.upper_overhang()));
        assert!(gdi_line_can_reach_clip(5,4,f.upper_overhang()));
        assert!(!gdi_line_can_reach_clip(6,4,f.upper_overhang()));
        assert!(!gdi_line_can_reach_clip(4,4,0));
        let mut pixels=vec![0u8;4*4*4];
        let color=[10,20,30,255];
        gdi_raster_system_line(&mut pixels,4,(0,0,4,4),1,4,b"A",&f,color,None);
        for y in 0..4 {for x in 0..4{
            let at=(y*4+x)*4;
            assert_eq!(&pixels[at..at+4],if x==1&&y>=2{&color}else{&[0;4]});
        }}
    }

    #[test]
    fn draw_text_window_region_matches_bitmap_and_preserves_packed_padding() {
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x8000);
        let (width,height,pitch)=(31u32,24u32,132u32);
        let address=0x1000;
        let bitmap_address=0x3000;
        let hdc=0x7010;
        let surface_handle=0x7000;
        let bitmap=0x7020;
        let mem_dc=0x7030;
        crt.ddraw.primary=surface_handle;
        crt.ddraw.surfaces.insert(surface_handle,DdrawSurface {
            width,height,pitch,bpp:32,pixel_format:ddraw_default_pixel_format(32),
            caps:0,caps2:0,pixels:address,locked:false,lost:false,attached:Vec::new(),
            palette:0,src_color_key:None,dest_color_key:None,is_primary:true,dc_count:0,
        });
        crt.gdi_objects.insert(bitmap,GdiObject::Bitmap(GdiBitmap{
            width:width as i32,height:height as i32,bpp:32,pixels:bitmap_address,
        }));
        let dc=GdiDc{bitmap:0,hwnd:1,is_window_dc:true,font:0,text_color:0x00ffffff,bk_color:0,bk_mode:1};
        crt.gdi_objects.insert(hdc,GdiObject::Dc(dc.clone()));
        crt.gdi_objects.insert(mem_dc,GdiObject::Dc(GdiDc{bitmap,is_window_dc:false,..dc}));
        let mut initial=vec![0xa5;(pitch*height) as usize];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at=y*pitch as usize+x*4;
                initial[at..at+4].copy_from_slice(&[9,8,7,0x42]);
            }
        }
        io.write_bytes(address,&initial).unwrap();
        io.write_bytes(bitmap_address,&[9,8,7,255].repeat((width*height) as usize)).unwrap();
        // Right-aligned text near the bottom/right edge, clipped to the
        // surface and to a rectangle whose origin is not zero.
        let bounds=(7,11,35,25);
        for handle in [hdc,mem_dc] {
            assert_eq!(gdi_draw_text(&mut io,&crt,handle,b"AB",bounds,0,0x22).unwrap(),16);
        }
        let actual=io.read_bytes(address,initial.len()).unwrap();
        let expected=io.read_bytes(bitmap_address,(width*height*4) as usize).unwrap();
        assert!(expected.chunks_exact(4).any(|p|p==[255,255,255,255]));
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at=y*pitch as usize+x*4;
                let src=(y*width as usize+x)*4;
                assert_eq!(&actual[at..at+3],&expected[src..src+3]);
                if x<7 || y<11 || expected[src..src+3]==[9,8,7] {
                    assert_eq!(&actual[at..at+4],&initial[at..at+4]);
                }
            }
            assert_eq!(&actual[y*pitch as usize+width as usize*4..(y+1)*pitch as usize],
                &initial[y*pitch as usize+width as usize*4..(y+1)*pitch as usize]);
        }
        // A completely clipped rectangle performs no guest framebuffer I/O.
        assert_eq!(gdi_draw_text(&mut io,&crt,hdc,b"AB",(40,2,50,20),0,0x20).unwrap(),16);
        assert_eq!(io.read_bytes(address,initial.len()).unwrap(),actual);
        // NOCLIP permits glyphs outside the tiny request RECT but not the
        // surface. Signed vertical centering must match a memory DC.
        io.write_bytes(address,&initial).unwrap();
        io.write_bytes(bitmap_address,&[9,8,7,255].repeat((width*height) as usize)).unwrap();
        let tiny=(9,5,14,9);
        let flags=0x126;
        assert_eq!(gdi_text_start_y(tiny,flags,16),-1);
        for handle in [hdc,mem_dc] {
            assert_eq!(gdi_draw_text(&mut io,&crt,handle,b"AB",tiny,0,flags).unwrap(),16);
        }
        let actual=io.read_bytes(address,initial.len()).unwrap();
        let expected=io.read_bytes(bitmap_address,(width*height*4) as usize).unwrap();
        assert!(expected.chunks_exact(4).take((width*5) as usize).any(|p|p==[255,255,255,255]));
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at=y*pitch as usize+x*4;
                let src=(y*width as usize+x)*4;
                assert_eq!(&actual[at..at+3],&expected[src..src+3]);
                if expected[src..src+3]==[9,8,7] {
                    assert_eq!(&actual[at..at+4],&initial[at..at+4]);
                }
            }
            assert_eq!(&actual[y*pitch as usize+width as usize*4..(y+1)*pitch as usize],
                &initial[y*pitch as usize+width as usize*4..(y+1)*pitch as usize]);
        }
    }

    #[test]
    fn draw_menu_bar_rasterizes_attached_menu_captions_into_primary_surface() {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new("USER32.dll", ImportSymbol::Name("DrawMenuBar".into()));
        let target = registry.target_address(&identity).unwrap();
        let hwnd = 0x7000_0000;
        let menu_handle = 0x7000_0004;
        let surface_handle = 0x7000_0008;
        let pixel_format = ddraw_default_pixel_format(16);
        let mut crt = CrtState::default();
        crt.window_proc.insert(hwnd, 0x0040_1000);
        crt.menus.insert(
            menu_handle,
            Menu {
                items: vec![
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(0x7000_0010),
                        text: "Game".into(),
                    },
                    MenuItem {
                        id: u32::MAX,
                        flags: 0,
                        submenu: Some(0x7000_0014),
                        text: "Options".into(),
                    },
                ],
            },
        );
        crt.ddraw.primary = surface_handle;
        crt.ddraw.surfaces.insert(
            surface_handle,
            DdrawSurface {
                width: 64,
                height: 32,
                pitch: 128,
                bpp: 16,
                pixel_format,
                caps: 0,
                caps2: 0,
                pixels: 0x1000,
                locked: false,
                lost: false,
                attached: Vec::new(),
                palette: 0,
                src_color_key: None,
                dest_color_key: None,
                is_primary: true,
                dc_count: 0,
            },
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x1000, &vec![0; 64 * 32 * 2]).unwrap();
        let set_menu = ImportIdentity::new("USER32.dll", ImportSymbol::Name("SetMenu".into()));
        let set_target = registry.target_address(&set_menu).unwrap();
        let set_frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![hwnd, menu_handle],
        };
        assert_eq!(
            registry
                .invoke_with_io(&set_menu, set_target, &set_frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        let after_set_menu = io.read_bytes(0x1000, 64 * 32 * 2).unwrap();
        assert!(after_set_menu
            .chunks_exact(2)
            .any(|pixel| { u16::from_le_bytes([pixel[0], pixel[1]]) != 0 }));
        let frame = GuestCallFrame {
            return_address: 0x0040_1000,
            ecx: 0,
            argument_base: 0,
            arguments: vec![hwnd],
        };
        assert_eq!(
            registry
                .invoke_with_io(&identity, target, &frame, &mut crt, &mut io)
                .unwrap(),
            ProviderReturn::U32(1)
        );
        let pixels = io.read_bytes(0x1000, 64 * 32 * 2).unwrap();
        assert!(pixels
            .chunks_exact(2)
            .any(|pixel| { u16::from_le_bytes([pixel[0], pixel[1]]) != 0 }));
        assert!(crt.gdi_objects.is_empty());
        assert_eq!(io.allocations.len(), 0);
    }

    #[test]
    fn draw_text_a_rejects_invalid_dc_without_changing_bounds() {
        let crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x2000);
        let rect = 0x100;
        let original = [0xa5; 16];
        io.write_bytes(rect, &original).unwrap();
        for flags in [0, 0x400] {
            assert_eq!(
                gdi_draw_text(&mut io, &crt, 0, b"Test", (0, 0, 20, 20), rect, flags).unwrap(),
                0
            );
            assert_eq!(io.read_bytes(rect, 16).unwrap(), original);
        }
    }

    #[test]
    fn draw_text_a_wordbreak_layout_and_explicit_lines() {
        let layout = |bytes: &[u8], flags| gdi_layout_text(bytes, flags, 5, |_| 1);
        let lines = layout(b"one two\r\n\rthree\nfour", 0x10);
        let texts: Vec<&[u8]> = lines.iter().map(|l| l.bytes.as_slice()).collect();
        assert_eq!(texts, vec![&b"one"[..],&b"two"[..],&b""[..],&b"three"[..],&b"four"[..]]);
        assert_eq!(lines.iter().map(|l| l.width).collect::<Vec<_>>(),vec![3,3,0,5,4]);
        assert_eq!(layout(b"one two",0x30)[0].bytes,b"one two");
        assert_eq!(layout(b"one two",0)[0].width,7);
        let long = layout(b"abcdef g",0x10);
        assert_eq!(long[0].width,6); // overlong word remains intact
        assert_eq!(long[1].bytes,b"g");
        assert_eq!(layout(b"\r\n",0x10).len(),2);
        assert!(layout(b"",0x10).is_empty());
        assert_eq!(gdi_layout_height(3, 10, 2, 0),30);
        assert_eq!(gdi_layout_height(3, 10, 2, 0x200),36);
        assert_eq!(gdi_layout_height(0, 10, 2, 0),0);
    }

    #[test]
    fn draw_text_a_accelerators_measure_wrap_and_render_consistently() {
        let lines=gdi_layout_text(b"&One && &Two",0x10,5,|_|1);
        assert_eq!(lines.iter().map(|l|l.bytes.as_slice()).collect::<Vec<_>>(),vec![&b"One &"[..],&b"Two"[..]]);
        assert_eq!(lines[0].prefixes,vec![0]);
        assert_eq!(lines[1].prefixes,vec![0]);
        let literal=gdi_layout_text(b"&A && B",0x800,100,|_|1);
        assert_eq!(literal[0].bytes,b"&A && B");
        assert!(literal[0].prefixes.is_empty());
        let hidden=gdi_layout_text(b"&A && B",0x0010_0000,100,|_|1);
        assert_eq!(hidden[0].bytes,b"A & B");
        assert!(hidden[0].prefixes.is_empty());

        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x4000);
        let hdc=0x7400;
        let bitmap=0x7410;
        let pixels=0x1000;
        crt.gdi_objects.insert(bitmap,GdiObject::Bitmap(GdiBitmap{width:32,height:20,bpp:32,pixels}));
        crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc{
            bitmap,hwnd:0,is_window_dc:false,font:0,text_color:0x0000_ff00,
            bk_color:0,bk_mode:1,
        }));
        let rect=(1,1,31,19);
        assert_eq!(gdi_draw_text(&mut io,&crt,hdc,b"&A",rect,0x180,0x400).unwrap(),16);
        assert_eq!(io.read_u32(0x188).unwrap(),9);
        assert_eq!(gdi_draw_text(&mut io,&crt,hdc,b"&A",rect,0x180,0xc00).unwrap(),16);
        assert_eq!(io.read_u32(0x188).unwrap(),17);
        let initial=vec![0;32*20*4];
        let point=pixels+(16*32+8)*4;
        io.write_bytes(pixels,&initial).unwrap();
        gdi_draw_text(&mut io,&crt,hdc,b"&A",rect,0x180,0).unwrap();
        assert_eq!(io.read_bytes(point,4).unwrap(),[0,255,0,255]);
        io.write_bytes(pixels,&initial).unwrap();
        gdi_draw_text(&mut io,&crt,hdc,b"&A",rect,0x180,0x0010_0000).unwrap();
        assert_eq!(io.read_bytes(point,4).unwrap(),[0,0,0,0]);
    }

    #[test]
    fn draw_text_a_wordbreak_calcrect_and_two_pass_clip() {
        let mut crt = CrtState::default();
        let mut io = DdrawTestIo::new(0x4000);
        let hdc = 0x7400;
        let bitmap = 0x7410;
        let pixels = 0x1000;
        crt.gdi_objects.insert(bitmap,GdiObject::Bitmap(GdiBitmap {width:40,height:48,bpp:32,pixels}));
        crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc {
            bitmap, hwnd:0, is_window_dc:false, font:0, text_color:0x0000_ff00,
            bk_color:0x00ff_ffff, bk_mode:1,
        }));
        let key = [9,8,7,255];
        let initial = key.repeat(40*48);
        io.write_bytes(pixels,&initial).unwrap();
        let text = b"AA BB";
        let rect = (1,1,21,33);
        assert_eq!(gdi_draw_text(&mut io,&crt,hdc,text,rect,0x180,0x410).unwrap(),32);
        assert_eq!(io.read_u32(0x188).unwrap(),17);
        assert_eq!(io.read_u32(0x18c).unwrap(),33);
        assert_eq!(io.read_bytes(pixels,initial.len()).unwrap(),initial);
        assert_eq!(gdi_draw_text(&mut io,&crt,hdc,text,rect,0x180,0x10).unwrap(),32);
        if let Some(GdiObject::Dc(dc))=crt.gdi_objects.get_mut(&hdc) { dc.text_color=0x0000_00ff; }
        assert_eq!(gdi_draw_text(&mut io,&crt,hdc,text,(2,2,22,34),0x180,0x10).unwrap(),32);
        let output = io.read_bytes(pixels,initial.len()).unwrap();
        for (from,to) in [(1,17),(17,34)] {
            let rows = &output[from*40*4..to*40*4];
            assert!(rows.chunks_exact(4).any(|p| p==[0,255,0,255]));
            assert!(rows.chunks_exact(4).any(|p| p==[0,0,255,255]));
        }
        for y in 0..48 { for x in 0..40 {
            if x<1 || x>=22 || y<1 || y>=34 {
                assert_eq!(&output[(y*40+x)*4..(y*40+x+1)*4],&key);
            }
        }}
        assert!(output.chunks_exact(4).all(|p| p==key || p==[0,255,0,255] || p==[0,0,255,255]));
    }

    #[test]
    fn hud_ansi_trace_keeps_control_and_high_bytes_and_consumed_arguments() {
        assert_eq!(hud_ansi_preview(b"A\x01\x80\n"),r"A\x01\x80\n");
        let mut io = DdrawTestIo::new(0x2000);
        io.write_u32(0x100, 17).unwrap();
        io.write_u32(0x104, 0x200).unwrap();
        io.write_bytes(0x200, b"test\x80\0").unwrap();
        let mut args = Vec::new();
        let result = format_guest_string(&io,0x100,0,"%d %s %%",Some(&mut args)).unwrap();
        assert_eq!(result, "17 test\u{fffd} %"); // old formatting semantics retained
        assert_eq!(args,vec![(0,17,None),(1,0x200,Some(r"test\x80".into()))]);
        assert_eq!(format_guest_string(&io,0x100,0,"%d %s %%",None).unwrap(),result);
    }

    #[test]
    fn draw_text_a_calcrect_updates_bounds_without_drawing() {
        let mut crt = CrtState::default();
        let hdc = 0x7500;
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0,
                is_window_dc: true,
                font: 0,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );
        let mut io = DdrawTestIo::new(0x2000);
        io.write_bytes(0x100, &[0, 0, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let height =
            gdi_draw_text(&mut io, &crt, hdc, b"HI", (0, 0, 40, 20), 0x100, 0x400).unwrap();
        assert_eq!(height, 16);
        assert_eq!(
            io.read_bytes(0x100, 16).unwrap(),
            [0, 0, 0, 0, 0, 0, 0, 0, 13, 0, 0, 0, 16, 0, 0, 0]
        );
    }

    #[test]
    fn retail_text_font_scale_keeps_measurement_and_font_copy_consistent() {
        let mut crt=CrtState::default();
        crt.retail_ui_scale=200;
        let mut io=DdrawTestIo::new(0x2000);
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let invoke=|registry:&GuestCallRegistry,crt:&mut CrtState,io:&mut DdrawTestIo,name:&str,caller:u32,arguments:Vec<u32>| {
            let identity=ImportIdentity::new("GDI32.dll",ImportSymbol::Name(name.into()));
            registry.invoke_with_io(&identity,registry.target_address(&identity).unwrap(),
                &GuestCallFrame{return_address:caller,ecx:0,argument_base:0,arguments},crt,io).unwrap()
        };
        let args=vec![(-12i32) as u32,6,0,0,400,0,0,0,2,0,0,0,0,0];
        let ProviderReturn::U32(font)=invoke(&registry,&mut crt,&mut io,"CreateFontA",0x004b_abf9,args.clone()) else {panic!("font handle");};
        let GdiObject::Font(f)=&crt.gdi_objects[&font] else {panic!("font object");};
        assert_eq!((f.height,f.width),(-24,12));
        let unrelated=invoke(&registry,&mut crt,&mut io,"CreateFontA",0x123456,args);
        let ProviderReturn::U32(unrelated)=unrelated else {panic!("font handle");};
        let GdiObject::Font(f)=&crt.gdi_objects[&unrelated] else {panic!("font object");};
        assert_eq!((f.height,f.width),(-12,6));
        assert_eq!(invoke(&registry,&mut crt,&mut io,"GetObjectA",0x004b_a8b8,vec![font,60,0x100]),ProviderReturn::U32(60));
        let ProviderReturn::U32(copy)=invoke(&registry,&mut crt,&mut io,"CreateFontIndirectA",0x004b_a8c7,vec![0x100]) else {panic!("font copy");};
        assert_eq!(crt.gdi_objects[&font],crt.gdi_objects[&copy]);
        let dc=0x7500;
        crt.gdi_objects.insert(dc,GdiObject::Dc(GdiDc {bitmap:0,hwnd:0,is_window_dc:true,font:copy,
            text_color:0,bk_color:0xffffff,bk_mode:2}));
        io.write_bytes(0x200,b"AB").unwrap();
        assert_eq!(invoke(&registry,&mut crt,&mut io,"GetTextExtentPoint32A",0x004b_b31c,vec![dc,0x200,2,0x220]),ProviderReturn::U32(1));
        assert_eq!(io.read_u32(0x220).unwrap(),24);
        assert_eq!(io.read_u32(0x224).unwrap(),24);
        assert_eq!(gdi_draw_text(&mut io,&crt,dc,b"AB",(0,0,100,100),0x240,0x400).unwrap(),24);
        assert_eq!(io.read_u32(0x248).unwrap(),24);
        assert_eq!(io.read_u32(0x24c).unwrap(),24);
        assert_eq!(retail_text_font_dimensions(0x004b_abf9,false,100,-12,0),(-12,0));
        assert_eq!(retail_text_font_dimensions(0x004b_abf9,false,150,-11,0),(-17,0));
        assert_eq!(retail_text_font_dimensions(0x004b_abf9,false,300,-100,0),(-100,0));
        assert!(retail_text_sprite_origin(Some(0x004b_b4fe)));
        assert!(retail_text_sprite_origin(Some(0x004b_b527)));
        assert!(!retail_text_sprite_origin(None));
        for origin in [0x004b_3fe5,0x004b_4023,0x004c_7f9b,0x004b_b4fe,0x004b_b527] {
            assert!(retail_measured_sprite_origin(Some(origin)));
        }
        assert!(!retail_measured_sprite_origin(None));
    }

    #[test]
    fn explicit_text_wordwrap_and_font_scale_together_at_verified_binders(){
        let mut crt=CrtState::default();
        crt.retail_ui_scale=150;
        crt.ddraw.display_width=1920;
        crt.ddraw.display_height=1080;
        let mut io=DdrawTestIo::new(0x2000);
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let identity=ImportIdentity::new("GDI32.dll",ImportSymbol::Name("CreateFontA".into()));
        let frame=GuestCallFrame{return_address:0x004b_abf9,ecx:0,argument_base:0x100,
            arguments:vec![(-12i32) as u32,6,0,0,400,0,0,0,2,0,0,0,0,0]};
        let object=0x400;
        io.write_u32(0x100+56,object).unwrap();
        io.write_u32(0x100+60,0x004b_a20e).unwrap();
        io.write_u32(0x100+140,0x0040_3ae5).unwrap();
        io.write_u32(0x100+148,object).unwrap();
        io.write_u32(object,0x004d_3a88).unwrap();
        io.write_u32(object+0x14,200).unwrap();
        io.write_u32(object+0x18,300).unwrap();
        io.write_u32(object+0x278,1).unwrap();
        let reset=|io:&mut DdrawTestIo,w:u32,h:u32|{
            for (i,v) in [0,0,w,h].into_iter().enumerate(){
                io.write_u32(0x100+108+i as u32*4,v).unwrap();
                io.write_u32(object+0x27c+i as u32*4,v).unwrap();
            }
        };
        let create=|crt:&mut CrtState,io:&mut DdrawTestIo|{
            let ProviderReturn::U32(handle)=registry.invoke_with_io(
                &identity,registry.target_address(&identity).unwrap(),&frame,crt,io
            ).unwrap() else{panic!("font handle");};
            let GdiObject::Font(font)=&crt.gdi_objects[&handle] else{panic!("font object");};
            (font.height,font.width)
        };
        reset(&mut io,401,201);
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        assert_eq!(io.read_u32(object+0x288).unwrap(),302);
        assert_eq!((io.read_u32(object+0x14).unwrap(),io.read_u32(object+0x18).unwrap()),(200,300));
        // Same stack cannot multiply an already modified rectangle again.
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        // Insufficient room for the paired text expansion: retain both
        // the original extent and original font, never clip a larger font.
        reset(&mut io,1200,201);
        assert_eq!(create(&mut crt,&mut io),(-12,6));
        assert_eq!(io.read_u32(object+0x284).unwrap(),1200);
        reset(&mut io,401,201);
        crt.retail_ui_scale=100;
        assert_eq!(create(&mut crt,&mut io),(-12,6));
        assert_eq!(io.read_u32(object+0x284).unwrap(),401);
        // Signal Lost uses the separate TRANSMISSION_HALTED text object
        // but reaches the same verified binder and wrap/font sequence.
        crt.retail_ui_scale=150;
        io.write_u32(0x100+140,0x0040_3b21).unwrap();
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        reset(&mut io,401,201);
        // Non-briefing menu text uses the same explicitly verified binder.
        io.write_u32(0x100+140,0x0040_a874).unwrap();
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),602);
        reset(&mut io,1200,201);
        assert_eq!(create(&mut crt,&mut io),(-12,6));
        assert_eq!(io.read_u32(object+0x284).unwrap(),1200);
        reset(&mut io,401,201);
        // Unknown binders remain governed by the existing font policy.
        io.write_u32(0x100+140,0x0040_3b0e).unwrap();
        assert_eq!(create(&mut crt,&mut io),(-18,9));
        assert_eq!(io.read_u32(object+0x284).unwrap(),401);
    }

    #[test]
    fn signal_lost_message_provider_respects_resource_size_and_missing_entries(){
        let mut crt=CrtState::default();
        let mut io=DdrawTestIo::new(0x4000);
        let base=0x1000u32;
        // Synthetic PE32 message resource: type 11, name 1, language 0,
        // two entries including retail briefing ID 0x110.
        io.write_u32(base+0x3c,0x80).unwrap();
        io.write_bytes(base+0x98,&0x10bu16.to_le_bytes()).unwrap();
        io.write_u32(base+0x98+112,0x200).unwrap();
        let root=base+0x200;
        for (offset,id,next) in [(0,11,0x80000020),(0x20,1,0x80000040),(0x40,0,0x60)]{
            io.write_bytes(root+offset+14,&1u16.to_le_bytes()).unwrap();
            io.write_u32(root+offset+16,id).unwrap();
            io.write_u32(root+offset+20,next).unwrap();
        }
        io.write_u32(root+0x60,0x300).unwrap();
        let data=base+0x300;
        let mut resource=Vec::new();
        for word in [1u32,0x10f,0x110,16]{resource.extend_from_slice(&word.to_le_bytes());}
        for msg in [&b"Previous\0"[..],&b"Synthetic status\r\n\0"[..]]{
            resource.extend_from_slice(&((4+msg.len()) as u16).to_le_bytes());
            resource.extend_from_slice(&0u16.to_le_bytes());
            resource.extend_from_slice(msg);
        }
        io.write_u32(root+0x64,resource.len() as u32).unwrap();
        io.write_bytes(data,&resource).unwrap();
        let mut registry=GuestCallRegistry::new();
        register_bootstrap_kernel32(&mut registry).unwrap();
        let identity=ImportIdentity::new("KERNEL32.dll",ImportSymbol::Name("FormatMessageA".into()));
        let target=registry.target_address(&identity).unwrap();
        let mut frame=GuestCallFrame{return_address:0,ecx:0,argument_base:0,
            arguments:vec![0x900,base,0x110,0,0x80,256,0]};
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(18));
        let p=io.read_u32(0x80).unwrap();
        assert_eq!(io.read_bytes(p,19).unwrap(),b"Synthetic status\r\n\0");
        io.free(p).unwrap();
        // A fixed-size output must fail without publishing a truncated
        // message; a correctly sized buffer includes the terminator.
        frame.arguments[0]=0x800;
        frame.arguments[5]=18;
        io.write_bytes(0x80,&[0xa5;19]).unwrap();
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(crt.last_error,122);
        assert_eq!(io.read_bytes(0x80,19).unwrap(),vec![0xa5;19]);
        frame.arguments[5]=19;
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(18));
        assert_eq!(io.read_bytes(0x80,19).unwrap(),b"Synthetic status\r\n\0");
        frame.arguments[0]=0x900;
        frame.arguments[5]=256;

        io.write_u32(0x80,0x12345678).unwrap();
        frame.arguments[2]=0x111;
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(crt.last_error,317);
        frame.arguments[2]=0x110;
        io.write_u32(root+0x64,resource.len() as u32-1).unwrap();
        assert_eq!(registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut io).unwrap(),ProviderReturn::U32(0));
        assert_eq!(crt.last_error,13);
        assert_eq!(io.read_u32(0x80).unwrap(),0x12345678);
        assert!(io.allocations.is_empty());
        // A malformed preceding entry must never be skipped.
        io.write_u32(root+0x64,resource.len() as u32).unwrap();
        io.write_bytes(data+16,&2u16.to_le_bytes()).unwrap();
        assert!(read_message_table_entry(&io,data,resource.len() as u32,0x110).is_err());
    }

    #[test]
    fn format_message_allocated_buffer_honors_retail_minimum_and_terminator(){
        let mut io=DdrawTestIo::new(0x1000);
        let message=b"Synthetic briefing status";
        publish_format_message_buffer(&mut io,0x100,256,message).unwrap();
        let p=io.read_u32(0x100).unwrap();
        assert!(io.allocation_size(p).unwrap()>=256);
        let actual=io.read_bytes(p,message.len()+1).unwrap();
        assert_eq!(&actual[..message.len()],message);
        assert_eq!(actual[message.len()],0);
        io.free(p).unwrap();
        let before=io.allocations.len();
        assert!(publish_format_message_buffer(&mut io,0,256,message).is_err());
        assert_eq!(io.allocations.len(),before);
    }

    #[test]
    fn weapon_font_follows_committed_panel_geometry() {
        let mut crt = CrtState::default();
        crt.retail_ui_scale = 200;
        let mut io = DdrawTestIo::new(0x2000);
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_gdi32(&mut registry).unwrap();
        let identity = ImportIdentity::new("GDI32.dll", ImportSymbol::Name("CreateFontA".into()));
        let frame = GuestCallFrame {
            return_address: 0x004b_abf9, ecx: 0, argument_base: 0x100,
            arguments: vec![(-12i32) as u32, 6, 0, 0, 400, 0, 0, 0, 2, 0, 0, 0, 0, 0],
        };
        io.write_u32(0x138, 0x400).unwrap();
        io.write_u32(0x13c, 0x0041_3fbd).unwrap();
        io.write_u32(0x4e0, 0x004d_3a88).unwrap();
        io.write_u32(0x504, 100).unwrap();
        let create = |crt: &mut CrtState, io: &mut DdrawTestIo| {
            let ProviderReturn::U32(handle) = registry.invoke_with_io(
                &identity, registry.target_address(&identity).unwrap(), &frame, crt, io
            ).unwrap() else { panic!("font handle"); };
            let GdiObject::Font(font) = &crt.gdi_objects[&handle] else { panic!("font object"); };
            (font.height, font.width)
        };
        // OOM/original layout: the count must still fit the original panel.
        io.write_u32(0x50c, 112).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        // Successful atomic resize.
        io.write_u32(0x50c, 124).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-24, 12));
        // Invalid or partially published object does not opt into scaling.
        io.write_u32(0x4e0, 0).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        io.write_u32(0x4e0, 0x004d_3a88).unwrap();
        io.write_u32(0x50c, 116).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        // The early shield constructor must stay at its original scale
        // until the parent image transaction succeeds.
        io.write_u32(0x13c, 0x0040_f642).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
        // Other callers of the same general text-object constructor still scale.
        io.write_u32(0x13c, 0x123456).unwrap();
        assert_eq!(create(&mut crt, &mut io), (-24, 12));
        crt.retail_ui_scale = 100;
        assert_eq!(create(&mut crt, &mut io), (-12, 6));
    }

    #[test]
    fn gdi_text_extent_uses_same_advance_widths_as_text_rasterizer() {
        let nominal_width = 8;
        assert_eq!(gdi_measure_text(b"Il i", nominal_width), 19);
        assert_eq!(gdi_measure_text(b"AAAA", nominal_width), 32);
        assert_eq!(gdi_measure_text(b"", nominal_width), 0);
        assert_eq!(gdi_measure_text(b"AAAA", i32::MAX), i32::MAX);
    }

    #[test]
    fn gdi_delete_object_rejects_selected_bitmap_then_frees_it() {
        let mut crt = CrtState::default();
        let bitmap_handle = 0x7600;
        let dc_handle = 0x7610;
        let mut io = DdrawTestIo::new(0x1000);
        let pixels = io.allocate(64).unwrap();
        crt.gdi_objects.insert(
            bitmap_handle,
            GdiObject::Bitmap(GdiBitmap {
                width: 4,
                height: 4,
                bpp: 32,
                pixels,
            }),
        );
        crt.gdi_objects.insert(
            dc_handle,
            GdiObject::Dc(GdiDc {
                bitmap: bitmap_handle,
                hwnd: 0,
                is_window_dc: false,
                font: 0,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );

        assert!(!gdi_delete_object(&mut io, &mut crt, bitmap_handle).unwrap());
        assert!(crt.gdi_objects.contains_key(&bitmap_handle));
        assert!(io.allocations.contains_key(&pixels));

        if let Some(GdiObject::Dc(dc)) = crt.gdi_objects.get_mut(&dc_handle) {
            dc.bitmap = 0;
        }
        assert!(gdi_delete_object(&mut io, &mut crt, bitmap_handle).unwrap());
        assert!(!crt.gdi_objects.contains_key(&bitmap_handle));
        assert!(!io.allocations.contains_key(&pixels));
    }

    #[test]
    fn gdi_delete_dc_only_removes_compatible_memory_dcs() {
        let mut crt = CrtState::default();
        let memory_dc = 0x7700;
        let window_dc = 0x7710;
        for (handle, is_window_dc) in [(memory_dc, false), (window_dc, true)] {
            crt.gdi_objects.insert(
                handle,
                GdiObject::Dc(GdiDc {
                    bitmap: 0,
                    hwnd: if is_window_dc { 0x1234 } else { 0 },
                    is_window_dc,
                    font: 0,
                    text_color: 0,
                    bk_color: 0x00ff_ffff,
                    bk_mode: 2,
                }),
            );
        }

        assert!(gdi_delete_dc(&mut crt, memory_dc));
        assert!(!crt.gdi_objects.contains_key(&memory_dc));
        assert!(!gdi_delete_dc(&mut crt, window_dc));
        assert!(crt.gdi_objects.contains_key(&window_dc));
    }

    #[test]
    fn gdi_solid_brush_retains_color_and_selected_brush_cannot_be_deleted() {
        let mut crt = CrtState::default();
        let brush = 0x7800;
        let hdc = 0x7810;
        crt.gdi_objects.insert(brush, GdiObject::Brush(0x0012_3456));
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0,
                is_window_dc: false,
                font: 0,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );
        assert_eq!(
            crt.gdi_objects.get(&brush),
            Some(&GdiObject::Brush(0x0012_3456))
        );
        crt.gdi_dc_brushes.insert(hdc, brush);
        let mut io = DdrawTestIo::new(0x1000);
        assert!(!gdi_delete_object(&mut io, &mut crt, brush).unwrap());
        crt.gdi_dc_brushes.remove(&hdc);
        assert!(gdi_delete_object(&mut io, &mut crt, brush).unwrap());
    }

    #[test]
    fn gdi_fallback_preserves_lowercase_shapes() {
        assert_ne!(gdi_glyph_rows(b'a'), gdi_glyph_rows(b'A'));
        assert_ne!(gdi_glyph_rows(b'g'), gdi_glyph_rows(b'G'));
        assert_eq!(gdi_glyph_rows(b' '), [0; 7]);
    }

    #[test]
    fn gdi_text_metrics_reflect_selected_font_weight_and_italic_state() {
        let mut crt = CrtState::default();
        let hdc = 0x7900;
        let font = 0x7910;
        crt.gdi_objects.insert(
            font,
            GdiObject::Font(GdiFont {
                height: 18,
                width: 11,
                weight: 700,
                italic: true,
                charset: 2,
                facename: "Arial".into(),
            }),
        );
        crt.gdi_objects.insert(
            hdc,
            GdiObject::Dc(GdiDc {
                bitmap: 0,
                hwnd: 0,
                is_window_dc: false,
                font,
                text_color: 0,
                bk_color: 0x00ff_ffff,
                bk_mode: 2,
            }),
        );
        let metrics = gdi_text_metrics(&crt, hdc).unwrap();
        assert_eq!(i32::from_le_bytes(metrics[0..4].try_into().unwrap()), 18);
        assert_eq!(gdi_font_metrics(&crt, hdc), (18, 11));
        assert_eq!(gdi_measure_text(b"AB", 11), 22);
        assert_eq!(i32::from_le_bytes(metrics[28..32].try_into().unwrap()), 700);
        assert_eq!(metrics[48], 1);
        assert_eq!(metrics[52], 2);
        assert!(gdi_text_metrics(&crt, 0xdead).is_none());
    }
    #[test]
    fn directinput_provider_registration_uses_retail_stack_arity() {
        let mut registry = GuestCallRegistry::default();
        register_bootstrap_user32(&mut registry).unwrap();
        let identity = ImportIdentity::new(
            "DINPUT.dll",
            ImportSymbol::Name("DirectInputCreateA".into()),
        );
        let registration = registry.resolve_iat_target(&identity, 0x7ffe_0380).unwrap();
        assert!(matches!(
            registration.convention,
            CallingConvention::Stdcall { argument_count: 4 }
        ));
        for index in 0..DINPUT_INTERFACE_METHOD_COUNT {
            let (registration, _) = registry
                .resolve_by_target(GuestFunctionAddress(
                    dinput_interface_method_provider_address(index),
                ))
                .unwrap();
            assert_eq!(
                registration.convention,
                CallingConvention::Stdcall {
                    argument_count: dinput_interface_method_argument_count(index)
                }
            );
        }
        for index in 0..DINPUT_DEVICE_METHOD_COUNT {
            let (registration, _) = registry
                .resolve_by_target(GuestFunctionAddress(dinput_device_method_provider_address(
                    index,
                )))
                .unwrap();
            assert_eq!(
                registration.convention,
                CallingConvention::Stdcall {
                    argument_count: dinput_device_method_argument_count(index)
                }
            );
        }
    }

    #[test]
    fn directinput_headless_keyboard_mouse_and_empty_poll_are_supported() {
        let mut io = DdrawTestIo::new(0x1000);
        let mut crt = CrtState::default();
        let create_frame = GuestCallFrame {
            return_address: 0,
            ecx: 0,
            argument_base: 0,
            arguments: vec![0x0040_0000, 0x0500, 0x100, 0],
        };
        assert_eq!(
            dinput_create_a(&create_frame, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        let interface = io.read_u32(0x100).unwrap();
        assert!(crt.dinput.interfaces.contains(&interface));

        io.write_bytes(0x200, &GUID_SYS_KEYBOARD_BYTES).unwrap();
        let keyboard_create = GuestCallFrame {
            return_address: 0,
            ecx: interface,
            argument_base: 0,
            arguments: vec![interface, 0x200, 0x104, 0],
        };
        assert_eq!(
            dinput_interface_method(3, &keyboard_create, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        let keyboard = io.read_u32(0x104).unwrap();
        assert_eq!(io.read_u32(keyboard).unwrap(), crt.dinput.device_vtable);

        let format = 0x300;
        let mut format_bytes = [0u8; 24];
        format_bytes[0..4].copy_from_slice(&24u32.to_le_bytes());
        format_bytes[4..8].copy_from_slice(&16u32.to_le_bytes());
        format_bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        format_bytes[12..16].copy_from_slice(&0x100u32.to_le_bytes());
        format_bytes[16..20].copy_from_slice(&0x100u32.to_le_bytes());
        format_bytes[20..24].copy_from_slice(&0x400u32.to_le_bytes());
        io.write_bytes(format, &format_bytes).unwrap();
        let set_format = GuestCallFrame {
            return_address: 0,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, format],
        };
        assert_eq!(
            dinput_device_method(11, &set_format, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(crt.dinput.devices[&keyboard].data_size, 0x100);

        let mut property_bytes = [0u8; 20];
        property_bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
        property_bytes[4..8].copy_from_slice(&16u32.to_le_bytes());
        property_bytes[16..20].copy_from_slice(&16u32.to_le_bytes());
        io.write_bytes(0x480, &property_bytes).unwrap();
        let set_buffer_size = GuestCallFrame {
            return_address: 0,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 1, 0x480],
        };
        assert_eq!(
            dinput_device_method(6, &set_buffer_size, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(crt.dinput.devices[&keyboard].buffer_size, 16);

        let set_cooperative = GuestCallFrame {
            return_address: 0,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 0x1234, 0x0a],
        };
        assert_eq!(
            dinput_device_method(13, &set_cooperative, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(crt.dinput.devices[&keyboard].cooperative_window, 0x1234);
        assert_eq!(crt.dinput.devices[&keyboard].cooperative_flags, 0x0a);

        let count_pointer = 0x500;
        io.write_u32(count_pointer, 12).unwrap();
        let get_data_before_acquire = GuestCallFrame {
            return_address: 0,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 16, 0x600, count_pointer, 0],
        };
        assert_eq!(
            dinput_device_method(10, &get_data_before_acquire, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DIERR_NOTACQUIRED)
        );
        assert_eq!(io.read_u32(count_pointer).unwrap(), 12);

        let acquire = GuestCallFrame {
            return_address: 0,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard],
        };
        assert_eq!(
            dinput_device_method(7, &acquire, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert!(crt.dinput.devices[&keyboard].acquired);

        let get_data = GuestCallFrame {
            return_address: 0,
            ecx: keyboard,
            argument_base: 0,
            arguments: vec![keyboard, 16, 0x600, count_pointer, 0],
        };
        assert_eq!(
            dinput_device_method(10, &get_data, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(io.read_u32(count_pointer).unwrap(), 0);

        io.write_bytes(0x700, &GUID_SYS_MOUSE_BYTES).unwrap();
        let mouse_create = GuestCallFrame {
            return_address: 0,
            ecx: interface,
            argument_base: 0,
            arguments: vec![interface, 0x700, 0x704, 0],
        };
        assert_eq!(
            dinput_interface_method(3, &mouse_create, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        let mouse = io.read_u32(0x704).unwrap();
        io.write_bytes(0x720, &IID_IDIRECTINPUTDEVICE2A_BYTES)
            .unwrap();
        let query_device2 = GuestCallFrame {
            return_address: 0,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse, 0x720, 0x724],
        };
        assert_eq!(
            dinput_device_method(0, &query_device2, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(io.read_u32(0x724).unwrap(), mouse);
        assert_eq!(io.read_u32(mouse + 4).unwrap(), 2);

        io.write_bytes(0x740, &[0xaa; 16]).unwrap();
        let get_state = GuestCallFrame {
            return_address: 0,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse, 16, 0x740],
        };
        assert_eq!(
            dinput_device_method(9, &get_state, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DIERR_NOTACQUIRED)
        );
        assert_eq!(io.read_bytes(0x740, 16).unwrap(), vec![0xaa; 16]);

        let poll = GuestCallFrame {
            return_address: 0,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse],
        };
        assert_eq!(
            dinput_device_method(25, &poll, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DIERR_NOTACQUIRED)
        );

        let acquire_mouse = GuestCallFrame {
            return_address: 0,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse],
        };
        assert_eq!(
            dinput_device_method(7, &acquire_mouse, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );

        assert_eq!(
            dinput_device_method(9, &get_state, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
        assert_eq!(io.read_bytes(0x740, 16).unwrap(), vec![0; 16]);

        let poll = GuestCallFrame {
            return_address: 0,
            ecx: mouse,
            argument_base: 0,
            arguments: vec![mouse],
        };
        assert_eq!(
            dinput_device_method(25, &poll, &mut crt, &mut io).unwrap(),
            ProviderReturn::U32(DI_OK)
        );
    }
}
