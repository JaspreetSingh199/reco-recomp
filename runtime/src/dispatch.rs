//! Fail-closed boundary between guest IAT calls and runtime-owned providers.
//!
//! Provider addresses are synthetic guest trampoline VAs. They are never host
//! pointers. A call is dispatched only when the exact import identity, IAT
//! value, provider registration, calling convention, and argument frame agree.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::compat::ImportSymbol;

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
    CrtSetAppType,
    CrtGetFmode,
    CrtGetCommode,
    CrtSetUserMathErr,
    CrtControlFp,
    CrtInitTerm,
    CrtGetMainArgs,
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
    KernelLocalAlloc,
    KernelLocalFree,
    KernelLocalLock,
    KernelLocalUnlock,
    KernelLocalSize,
    KernelLocalReAlloc,
    KernelGlobalReAlloc,
    KernelGetVersion,
    KernelGetCurrentProcessId,
    KernelGetCurrentThreadId,
    KernelGetCurrentProcess,
    KernelGetCurrentThread,
    KernelLstrlenA,
    KernelGetStartupInfoA,
    KernelGetModuleHandleA,
    KernelSetErrorMode,
    KernelGetModuleFileNameA,
    KernelGetCommandLineA,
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
    KernelReadFile,
    KernelCloseHandle,
    KernelSetFilePointer,
    KernelGetFileSize,
    KernelInterlockedIncrement,
    KernelInterlockedDecrement,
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
    DdrawSurfaceMethod(u8),
    DinputCreateA,
    DsoundCreate,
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
    UserRemoveMenu,
    UserGetSubMenu,
    UserCheckMenuItem,
    UserSetWindowTextA,
    UserPostMessageA,
    AdvapiRegOpenKeyExA,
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
    UserSetWindowsHookExA,
    UserUnhookWindowsHookEx,
    UserFindWindowA,
    UserLoadIconA,
    UserLoadCursorA,
    UserGetSystemMetrics,
    UserGetClassInfoA,
    UserRegisterClassA,
    UserSetRectEmpty,
    UserSetRect,
    UserCopyRect,
    UserOffsetRect,
    UserInflateRect,
    UserEqualRect,
    GdiLoadBitmapA,
    GdiCreateObject,
    GdiSelectObject,
    GdiDeleteObject,
    GdiDeleteDC,
    GdiGetObjectA,
    UserGetCursorPos,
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
    GdiGetStockObject,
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
}

/// Guest-owned CRT data slots returned by the pointer accessors.
/// These are guest virtual addresses, never host pointers.
pub const CRT_FMODE_GUEST_ADDRESS: u32 = 0x7ffd_c000;
pub const CRT_COMMODE_GUEST_ADDRESS: u32 = 0x7ffd_c004;
pub const CRT_ADJUST_FDIV_GUEST_ADDRESS: u32 = 0x7ffd_c008;
pub const CRT_IOB_GUEST_ADDRESS: u32 = 0x7ffd_c400;
pub const CRT_ACMDLN_GUEST_ADDRESS: u32 = 0x7ffd_c020;
pub const CRT_CMDLINE_GUEST_ADDRESS: u32 = 0x7ffd_c100;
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

#[derive(Debug)]
pub struct CrtState {
    pub app_type: Option<CrtAppType>,
    pub user_math_error_handler: Option<u32>,
    /// x87 control word used by the observed MSVCRT _controlfp path.
    pub fp_control_word: u32,
    /// Main-thread dynamic TLS slots. None means the index is free.
    pub tls_slots: Vec<Option<u32>>,
    /// Multibyte code page selected by _setmbcp.
    pub mb_codepage: i32,
    /// Cleanup callbacks registered through _onexit.
    pub onexit_callbacks: Vec<u32>,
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
    pub perf_counter: u64,
    pub resource_handles: BTreeMap<u32, ResourceHandle>,
    pub next_resource_handle: u32,
    pub hooks: BTreeMap<u32, (u32, u32, u32, u32)>,
    pub window_classes: BTreeMap<String, WindowClass>,
    pub next_class_atom: u32,
    pub file_handles: BTreeMap<u32, OpenGuestFile>,
    pub window_proc: BTreeMap<u32, u32>,
    pub window_long: BTreeMap<(u32, i32), u32>,
    pub window_menu: BTreeMap<u32, u32>,
    pub window_text: BTreeMap<u32, String>,
    pub window_rect: BTreeMap<u32, (i32, i32, i32, i32)>,
    pub defer_positions: BTreeMap<u32, Vec<(u32, i32, i32, i32, i32)>>,
    pub menus: BTreeMap<u32, Menu>,
    pub next_menu_handle: u32,
    pub posted_messages: Vec<(u32, u32, u32, u32)>,
    pub current_cursor: u32,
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
            app_type: None,
            user_math_error_handler: None,
            fp_control_word: 0x0009_001f,
            tls_slots: Vec::new(),
            mb_codepage: 0,
            onexit_callbacks: Vec::new(),
            next_object_handle: 0x7000_0000,
            stock_gdi_objects: BTreeMap::new(),
            modules: BTreeMap::new(),
            main_module_base: 0,
            module_file_names: BTreeMap::new(),
            module_exports: BTreeMap::new(),
            error_mode: 0,
            last_error: 0,
            perf_counter: 0,
            resource_handles: BTreeMap::new(),
            next_resource_handle: 0x7100_0000,
            hooks: BTreeMap::new(),
            window_classes: BTreeMap::new(),
            next_class_atom: 0xc001,
            file_handles: BTreeMap::new(),
            window_proc: BTreeMap::new(),
            window_long: BTreeMap::new(),
            window_menu: BTreeMap::new(),
            window_text: BTreeMap::new(),
            window_rect: BTreeMap::new(),
            defer_positions: BTreeMap::new(),
            menus: BTreeMap::new(),
            next_menu_handle: 0x7200_0000,
            posted_messages: Vec::new(),
            current_cursor: 0,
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
    fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String>;
    fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String>;
    fn allocate(&mut self, size: u32) -> Result<u32, String>;
    fn free(&mut self, address: u32) -> Result<(), String>;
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
        let id = u32::from(io_u16(
            io,
            cursor
                .checked_add(2)
                .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?,
        )?);
        *cursor = cursor
            .checked_add(4)
            .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?;
        let mut text = String::new();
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
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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

fn map_guest_path(path: &str) -> Option<PathBuf> {
    let root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    Some(root.join(guest_relative_path(path)?))
}

fn open_guest_path(
    path: &str,
    mode_string: &str,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let Some(relative) = guest_relative_path(path) else {
        return Ok(None);
    };
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    let mut host_path = temp_root.join(&relative);
    if mode_string.contains('r') && !host_path.exists() {
        if let Some(root) = asset_root {
            let candidate = root.join(&relative);
            if candidate.exists() {
                host_path = candidate;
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

fn format_guest_string(
    io: &dyn GuestIo,
    vararg_base: u32,
    first_vararg_index: usize,
    format: &str,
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
                let pointer = read_vararg_u32(io, vararg_base, vararg)?;
                vararg += 1;
                let mut value = if pointer == 0 {
                    "(null)".to_owned()
                } else {
                    read_guest_string_raw(io, pointer)?
                };
                if let Some(limit) = precision {
                    if value.chars().count() > limit {
                        value = value.chars().take(limit).collect();
                    }
                }
                pad(value, width, left, false, false)
            }
            'c' => {
                let value = read_vararg_u32(io, vararg_base, vararg)?;
                vararg += 1;
                let ch = (value as u8) as char;
                pad(ch.to_string(), width, left, false, false)
            }
            'd' | 'i' => {
                let value = read_vararg_u32(io, vararg_base, vararg)? as i32;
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
                let value = read_vararg_u32(io, vararg_base, vararg)?;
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
                let low = read_vararg_u32(io, vararg_base, vararg)? as u64;
                let high = read_vararg_u32(io, vararg_base, vararg + 1)? as u64;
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

pub const DDRAW_SURFACE_METHOD_COUNT: usize = 64;
pub const DDRAW_SURFACE_PROVIDER_BASE: u32 = 0x7ffe_0400;

pub fn ddraw_surface_method_provider_address(index: usize) -> u32 {
    DDRAW_SURFACE_PROVIDER_BASE + (index as u32) * 4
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
            next_trap_address: 0x7ffe_1000,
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
        self.register_internal(
            identity,
            ProviderRegistration {
                address,
                convention: CallingConvention::Cdecl { argument_count: 0 },
                implementation: InternalProvider::NativeGuest,
            },
        )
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
            || self.data.values().any(|address| *address == guest_address)
        {
            return Err(format!(
                "guest data address already assigned: {guest_address:#010x}"
            ));
        }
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
        if self.targets.get(&registration.address) != Some(identity) {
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
                    None => Ok(ProviderReturn::U32(u32::MAX)),
                }
            }
            InternalProvider::KernelTlsGetValue => {
                let index = frame.arguments[0] as usize;
                let value = crt.tls_slots.get(index).and_then(|slot| *slot).unwrap_or(0);
                Ok(ProviderReturn::U32(value))
            }
            InternalProvider::KernelTlsSetValue => {
                let index = frame.arguments[0] as usize;
                let value = frame.arguments[1];
                match crt.tls_slots.get_mut(index) {
                    Some(slot @ Some(_)) => {
                        *slot = Some(value);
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
                Ok(ProviderReturn::Void)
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
                let mut result = 0i32;
                loop {
                    let a = io.read_bytes(left, 1).map_err(DispatchError::GuestIo)?[0];
                    let b = io.read_bytes(right, 1).map_err(DispatchError::GuestIo)?[0];
                    if a != b || a == 0 {
                        result = i32::from(a) - i32::from(b);
                        break;
                    }
                    left = left
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp left overflow".into()))?;
                    right = right
                        .checked_add(1)
                        .ok_or_else(|| DispatchError::GuestIo("strcmp right overflow".into()))?;
                }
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
                // Compatibility profile: Windows NT 4.0 (4.0, build 1381).
                Ok(ProviderReturn::U32(0x0893_0005))
            }
            InternalProvider::KernelGetCurrentProcessId
            | InternalProvider::KernelGetCurrentThreadId => Ok(ProviderReturn::U32(1)),
            InternalProvider::KernelGetCurrentProcess => Ok(ProviderReturn::U32(u32::MAX)),
            InternalProvider::KernelGetCurrentThread => Ok(ProviderReturn::U32(u32::MAX - 1)),
            InternalProvider::GdiGetStockObject => {
                let index = frame.arguments[0] as i32;
                let handle = *crt.stock_gdi_objects.entry(index).or_insert_with(|| {
                    let handle = crt.next_object_handle;
                    crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                    handle
                });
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
                io.write_bytes(pointer, &[0u8; 8])
                    .map_err(DispatchError::GuestIo)?;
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
            InternalProvider::KernelGetCommandLineA => {
                Ok(ProviderReturn::U32(CRT_CMDLINE_GUEST_ADDRESS))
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
            InternalProvider::UserFindWindowA => Ok(ProviderReturn::U32(0)),
            InternalProvider::UserLoadIconA
            | InternalProvider::UserLoadCursorA
            | InternalProvider::GdiLoadBitmapA => {
                let handle = crt.next_object_handle;
                crt.next_object_handle = crt.next_object_handle.saturating_add(4);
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
            InternalProvider::GdiDeleteObject | InternalProvider::GdiDeleteDC => {
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::GdiGetObjectA => {
                let object = frame.arguments[0];
                let size = frame.arguments[1] as usize;
                let buffer = frame.arguments[2];
                if object == 0 || buffer == 0 || size == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let capped = size.min(1024);
                io.write_bytes(buffer, &vec![0u8; capped])
                    .map_err(DispatchError::GuestIo)?;
                Ok(ProviderReturn::U32(capped as u32))
            }
            InternalProvider::UserGetClassInfoA => Ok(ProviderReturn::U32(0)),
            InternalProvider::UserRegisterClassA => {
                let pointer = frame.arguments[0];
                if pointer == 0 {
                    return Ok(ProviderReturn::U32(0));
                }
                let is_ex = identity.symbol == ImportSymbol::Name("RegisterClassExA".into());
                let base = if is_ex { 4 } else { 0 };
                let style = io_u32(io, pointer)?;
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
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => Ok(ProviderReturn::U32(0)),
                }
            }
            InternalProvider::CrtFopen => {
                let filename = frame.arguments[0];
                let mode = frame.arguments[1];
                match open_guest_file(io, filename, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        let stream = io.allocate(0x40).map_err(DispatchError::GuestIo)?;
                        io.write_bytes(stream, &[0u8; 0x40])
                            .map_err(DispatchError::GuestIo)?;
                        crt.file_handles.insert(stream, file);
                        Ok(ProviderReturn::U32(stream))
                    }
                    None => Ok(ProviderReturn::U32(0)),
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
                let format = read_guest_string_raw(io, format_pointer)?;
                let format = format_guest_string(io, frame.argument_base, 2, &format)?;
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
                let format = read_guest_string_raw(io, format_pointer)?;
                let format = format_guest_string(io, frame.argument_base, 1, &format)?;
                print!("{format}");
                let _ = std::io::stdout().flush();
                Ok(ProviderReturn::U32(format.len() as u32))
            }
            InternalProvider::DdrawEnumerateA => {
                let callback = frame.arguments[0];
                let context = frame.arguments[1];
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
                    io.write_u32(entry, ddraw_method_provider_address(index))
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
                Ok(ProviderReturn::U32(0))
            }
            InternalProvider::DdrawMethod(index) => match index {
                0 => {
                    let riid_pointer = frame.arguments[1];
                    let output = frame.arguments[2];
                    if riid_pointer == 0 || output == 0 {
                        return Ok(ProviderReturn::U32(0x8007_0057));
                    }
                    let riid = io
                        .read_bytes(riid_pointer, 16)
                        .map_err(DispatchError::GuestIo)?;
                    let matches = [
                        // IID_IUnknown
                        [
                            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00,
                            0x00, 0x00, 0x00, 0x46,
                        ],
                        // IID_IDirectDraw
                        [
                            0x80, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20,
                            0xaf, 0x0b, 0xe5, 0x60,
                        ],
                        // IID_IDirectDraw2
                        [
                            0xe0, 0xf3, 0xa6, 0xb3, 0x43, 0x2b, 0xcf, 0x11, 0xa2, 0xde, 0x00, 0xaa,
                            0x00, 0xb9, 0x33, 0x56,
                        ],
                    ];
                    if matches.iter().any(|guid| guid == &riid.as_slice()) {
                        io.write_u32(output, frame.arguments[0])
                            .map_err(DispatchError::GuestIo)?;
                        Ok(ProviderReturn::U32(0))
                    } else {
                        Ok(ProviderReturn::U32(0x8000_4002))
                    }
                }
                1 => Ok(ProviderReturn::U32(1)),
                2 => Ok(ProviderReturn::U32(0)),
                20 => Ok(ProviderReturn::U32(0)),
                6 => {
                    let description = frame.arguments[1];
                    let surface_out = frame.arguments[2];
                    if description == 0 || surface_out == 0 {
                        return Ok(ProviderReturn::U32(0x8007_0057));
                    }
                    let vtable = io
                        .allocate((DDRAW_SURFACE_METHOD_COUNT * 4) as u32)
                        .map_err(DispatchError::GuestIo)?;
                    for index in 0..DDRAW_SURFACE_METHOD_COUNT {
                        let entry = vtable.checked_add(index as u32 * 4).ok_or_else(|| {
                            DispatchError::GuestIo("surface vtable overflow".into())
                        })?;
                        io.write_u32(entry, ddraw_surface_method_provider_address(index))
                            .map_err(DispatchError::GuestIo)?;
                    }
                    let object = io.allocate(8).map_err(DispatchError::GuestIo)?;
                    io.write_bytes(object, &[0u8; 8])
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(object, vtable)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(object.checked_add(4).unwrap(), 1)
                        .map_err(DispatchError::GuestIo)?;
                    io.write_u32(surface_out, object)
                        .map_err(DispatchError::GuestIo)?;
                    Ok(ProviderReturn::U32(0))
                }
                11 => {
                    let driver_caps = frame.arguments[1];
                    let hel_caps = frame.arguments[2];
                    if driver_caps != 0 {
                        io.write_u32(driver_caps, 0x17c)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(driver_caps.checked_add(4).unwrap(), 0)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    if hel_caps != 0 {
                        io.write_u32(hel_caps, 0x17c)
                            .map_err(DispatchError::GuestIo)?;
                        io.write_u32(hel_caps.checked_add(4).unwrap(), 0)
                            .map_err(DispatchError::GuestIo)?;
                    }
                    Ok(ProviderReturn::U32(0))
                }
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
                    Ok(ProviderReturn::U32(0))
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
            },
            InternalProvider::CrtSprintf => {
                let buffer = frame.arguments[0];
                let format_pointer = frame.arguments[1];
                let format = read_guest_string_raw(io, format_pointer)?;
                let formatted = format_guest_string(io, frame.argument_base, 2, &format)?;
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
                crt.window_proc.insert(hwnd, class.wnd_proc);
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
            InternalProvider::UserGetParent => Ok(ProviderReturn::U32(0)),
            InternalProvider::UserSetWindowLongA => {
                let hwnd = frame.arguments[0];
                let index = frame.arguments[1] as i32;
                let value = frame.arguments[2];
                let old = if index == -4 {
                    crt.window_proc.get(&hwnd).copied().unwrap_or(0)
                } else {
                    crt.window_long.get(&(hwnd, index)).copied().unwrap_or(0)
                };
                if index == -4 {
                    crt.window_proc.insert(hwnd, value);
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
                crt.menus.insert(handle, Menu { items });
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
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserRemoveMenu => {
                let menu_handle = frame.arguments[0];
                let item = frame.arguments[1];
                let flags = frame.arguments[2];
                let Some(menu) = crt.menus.get_mut(&menu_handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                let removed = if flags & MF_BYPOSITION != 0 {
                    let index = item as usize;
                    if index < menu.items.len() {
                        menu.items.remove(index);
                        true
                    } else {
                        false
                    }
                } else if let Some(index) = menu.items.iter().position(|entry| entry.id == item) {
                    menu.items.remove(index);
                    true
                } else {
                    false
                };
                Ok(ProviderReturn::U32(u32::from(removed)))
            }
            InternalProvider::UserGetSubMenu => {
                let menu_handle = frame.arguments[0];
                let position = frame.arguments[1] as usize;
                let result = crt
                    .menus
                    .get(&menu_handle)
                    .and_then(|menu| menu.items.get(position))
                    .and_then(|item| item.submenu)
                    .filter(|submenu| crt.menus.contains_key(submenu))
                    .unwrap_or(0);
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
                let format = read_guest_string_raw(io, format_pointer)?;
                let formatted = format_guest_string(io, vararg_base, 0, &format)?;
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
                    Err(DispatchError::GuestIo(format!(
                        "CallWindowProcA guest window procedure {previous:#010x} is not supported yet"
                    )))
                }
            }
            InternalProvider::UserPostMessageA => {
                let hwnd = frame.arguments[0];
                if hwnd == 0 || !crt.window_proc.contains_key(&hwnd) {
                    return Ok(ProviderReturn::U32(0));
                }
                crt.posted_messages.push((
                    hwnd,
                    frame.arguments[1],
                    frame.arguments[2],
                    frame.arguments[3],
                ));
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
                    (0, 0, right - left, bottom - top)
                } else {
                    (left, top, right, bottom)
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
                ));
                Ok(ProviderReturn::U32(handle))
            }
            InternalProvider::UserEndDeferWindowPos => {
                let handle = frame.arguments[0];
                let Some(entries) = crt.defer_positions.remove(&handle) else {
                    return Ok(ProviderReturn::U32(0));
                };
                for (hwnd, x, y, cx, cy) in entries {
                    crt.window_rect
                        .insert(hwnd, (x, y, x.wrapping_add(cx), y.wrapping_add(cy)));
                }
                Ok(ProviderReturn::U32(1))
            }
            InternalProvider::UserGetTopWindow => {
                let parent = frame.arguments[0];
                let result = if parent == 0 {
                    crt.window_proc.keys().next().copied().unwrap_or(0)
                } else {
                    0
                };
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
                let windows: Vec<u32> = crt.window_proc.keys().copied().collect();
                let result = match command {
                    0 => windows.first().copied().unwrap_or(0), // GW_HWNDFIRST
                    1 => windows.last().copied().unwrap_or(0),  // GW_HWNDLAST
                    2 => windows
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| windows.get(index + 1).copied())
                        .unwrap_or(0), // GW_HWNDNEXT
                    3 => windows
                        .iter()
                        .position(|candidate| *candidate == hwnd)
                        .and_then(|index| index.checked_sub(1))
                        .and_then(|index| windows.get(index).copied())
                        .unwrap_or(0), // GW_HWNDPREV
                    _ => 0,
                };
                Ok(ProviderReturn::U32(result))
            }
            InternalProvider::UserSystemParametersInfoA => {
                let action = frame.arguments[0];
                let output = frame.arguments[2];
                match action {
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
                Ok(ProviderReturn::U32(u32::from(was_visible)))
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
                if module == 0 || name_pointer == 0 || name_pointer < 0x1_0000 {
                    return Ok(ProviderReturn::U32(0));
                }
                let name = read_guest_string_raw(io, name_pointer)?;
                let result = if module == 0x7300_0000 && name == "DirectDrawCreate" {
                    0x7ffe_0248
                } else if module == 0x7300_1000 && name == "DirectInputCreateA" {
                    0x7ffe_0380
                } else {
                    crt.module_exports
                        .get(&module)
                        .and_then(|exports| exports.get(&name).copied())
                        .unwrap_or(0)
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
                if flags & 0x800 == 0 || source == 0 {
                    return Err(DispatchError::GuestIo(format!(
                        "FormatMessageA flags {flags:#x} source {source:#x} unsupported"
                    )));
                }
                let Some((data_rva, _)) =
                    find_pe_resource(io, source, &ResourceKey::Id(11), &ResourceKey::Id(1))?
                else {
                    return Ok(ProviderReturn::U32(0));
                };
                let data = source
                    .checked_add(data_rva)
                    .ok_or_else(|| DispatchError::GuestIo("message table overflow".into()))?;
                let block_count = io_u32(io, data)?;
                if block_count > 65536 {
                    return Err(DispatchError::GuestIo("message table too large".into()));
                }
                let mut entry_va = None;
                for index in 0..block_count {
                    let block = data
                        .checked_add(4 + index * 12)
                        .ok_or_else(|| DispatchError::GuestIo("message block overflow".into()))?;
                    let low = io_u32(io, block)?;
                    let high = io_u32(io, block + 4)?;
                    if message_id >= low && message_id <= high {
                        let offset = io_u32(io, block + 8)?;
                        let mut cursor = data.checked_add(offset).ok_or_else(|| {
                            DispatchError::GuestIo("message entry overflow".into())
                        })?;
                        for id in low..=message_id {
                            let length = u32::from(io_u16(io, cursor)?) as usize;
                            let entry_flags = io_u16(io, cursor + 2)?;
                            if id == message_id {
                                if length < 4 || length > 65535 {
                                    return Err(DispatchError::GuestIo(
                                        "invalid message entry length".into(),
                                    ));
                                }
                                let text_bytes = io
                                    .read_bytes(cursor + 4, length - 4)
                                    .map_err(DispatchError::GuestIo)?;
                                let text = if entry_flags & 1 != 0 {
                                    let mut out = String::new();
                                    for pair in text_bytes.chunks_exact(2) {
                                        let unit = u16::from_le_bytes([pair[0], pair[1]]);
                                        if unit == 0 {
                                            break;
                                        }
                                        if unit <= 0x7f {
                                            out.push(unit as u8 as char);
                                        } else {
                                            out.push('?');
                                        }
                                    }
                                    out
                                } else {
                                    let text = String::from_utf8_lossy(&text_bytes).into_owned();
                                    text.trim_end_matches('\0').to_owned()
                                };
                                let _ = entry_va;
                                // Basic %1..%9 insert substitution from lpArguments.
                                let mut formatted = String::new();
                                let chars: Vec<char> = text.chars().collect();
                                let mut pos = 0usize;
                                while pos < chars.len() {
                                    if chars[pos] == '%' && pos + 1 < chars.len() {
                                        if chars[pos + 1] == '%' {
                                            formatted.push('%');
                                            pos += 2;
                                            continue;
                                        }
                                        if let Some(digit) = chars[pos + 1].to_digit(10) {
                                            if digit >= 1 && digit <= 9 && arguments != 0 {
                                                let slot = arguments
                                                    .checked_add((digit - 1) * 4)
                                                    .ok_or_else(|| {
                                                    DispatchError::GuestIo(
                                                        "FormatMessage argument overflow".into(),
                                                    )
                                                })?;
                                                let string_pointer = io_u32(io, slot)?;
                                                if string_pointer != 0 {
                                                    formatted.push_str(&read_guest_string_raw(
                                                        io,
                                                        string_pointer,
                                                    )?);
                                                }
                                                pos += 2;
                                                continue;
                                            }
                                        }
                                    }
                                    formatted.push(chars[pos]);
                                    pos += 1;
                                }
                                let bytes = formatted.as_bytes();
                                if flags & 0x100 != 0 {
                                    let allocated = io
                                        .allocate((bytes.len() + 1) as u32)
                                        .map_err(DispatchError::GuestIo)?;
                                    io.write_bytes(allocated, bytes)
                                        .map_err(DispatchError::GuestIo)?;
                                    io.write_bytes(allocated + bytes.len() as u32, &[0])
                                        .map_err(DispatchError::GuestIo)?;
                                    io.write_u32(buffer_out, allocated)
                                        .map_err(DispatchError::GuestIo)?;
                                } else {
                                    if buffer_out == 0 || buffer_size == 0 {
                                        return Ok(ProviderReturn::U32(0));
                                    }
                                    let copy = bytes.len().min(buffer_size.saturating_sub(1));
                                    io.write_bytes(buffer_out, &bytes[..copy])
                                        .map_err(DispatchError::GuestIo)?;
                                    io.write_bytes(buffer_out + copy as u32, &[0])
                                        .map_err(DispatchError::GuestIo)?;
                                }
                                return Ok(ProviderReturn::U32(bytes.len() as u32));
                            }
                            cursor = cursor.checked_add(length as u32).ok_or_else(|| {
                                DispatchError::GuestIo("message entry overflow".into())
                            })?;
                        }
                        entry_va = Some(cursor);
                    }
                }
                let _ = entry_va;
                Ok(ProviderReturn::U32(0))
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
            InternalProvider::UserMessageBoxA => {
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
                    if let Ok(metadata) = std::fs::metadata(root.join(&relative)) {
                        found = Some(metadata);
                    }
                }
                if found.is_none() {
                    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
                    if let Ok(metadata) = std::fs::metadata(temp_root.join(&relative)) {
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
            InternalProvider::DinputCreateA => Err(DispatchError::GuestIo(
                "DirectInputCreateA COM object is not implemented yet".into(),
            )),
            InternalProvider::DdrawSurfaceMethod(index) => match index {
                0 => {
                    let output = frame.arguments[2];
                    if output == 0 {
                        return Ok(ProviderReturn::U32(0x8007_0057));
                    }
                    io.write_u32(output, frame.arguments[0])
                        .map_err(DispatchError::GuestIo)?;
                    Ok(ProviderReturn::U32(0))
                }
                1 => Ok(ProviderReturn::U32(1)),
                2 => Ok(ProviderReturn::U32(0)),
                _ => Err(DispatchError::GuestIo(format!(
                    "unimplemented IDirectDrawSurface method #{index}"
                ))),
            },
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
                    .is_some_and(|root| root.join(&relative).exists());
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
            InternalProvider::DsoundCreate => Ok(ProviderReturn::U32(0x8000_4005)),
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
            InternalProvider::KernelCreateFileA => {
                let path_pointer = frame.arguments[0];
                let desired = frame.arguments[1];
                let disposition = frame.arguments[4];
                if path_pointer == 0 {
                    return Ok(ProviderReturn::U32(u32::MAX));
                }
                let path = read_guest_string_raw(io, path_pointer)?;
                let readable = desired & 0x8000_0000 != 0 || desired & 0x1 != 0;
                let writable = desired & 0x4000_0000 != 0 || desired & 0x2 != 0;
                let mode = match (readable, writable, disposition) {
                    (_, false, 3) => "rb",
                    (_, true, 2) | (_, true, 4) => "wb+",
                    (_, true, 1) => "wb",
                    (_, true, 5) => "wb",
                    (true, false, _) => "rb",
                    _ => "rb",
                };
                match open_guest_path(&path, mode, crt.asset_root.as_deref())? {
                    Some(file) => {
                        let handle = crt.next_object_handle;
                        crt.next_object_handle = crt.next_object_handle.saturating_add(4);
                        crt.file_handles.insert(handle, file);
                        Ok(ProviderReturn::U32(handle))
                    }
                    None => Ok(ProviderReturn::U32(u32::MAX)),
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
            InternalProvider::KernelCloseHandle => {
                let handle = frame.arguments[0];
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
        ImportIdentity::new("USER32.dll", ImportSymbol::Name("GetCursorPos".into())),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_0134),
            convention: CallingConvention::Stdcall { argument_count: 1 },
            implementation: InternalProvider::UserGetCursorPos,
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
    for index in 0..DDRAW_SURFACE_METHOD_COUNT {
        registry.register_internal(
            ImportIdentity::new(
                "DDRAW.dll",
                ImportSymbol::Name(format!("__com_IDirectDrawSurface_{index}")),
            ),
            ProviderRegistration {
                address: GuestFunctionAddress(ddraw_surface_method_provider_address(index)),
                convention: CallingConvention::Stdcall {
                    argument_count: match index {
                        0 => 3,
                        1 | 2 => 1,
                        _ => 0,
                    },
                },
                implementation: InternalProvider::DdrawSurfaceMethod(index as u8),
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
            convention: CallingConvention::Stdcall { argument_count: 3 },
            implementation: InternalProvider::DinputCreateA,
        },
    )?;
    Ok(())
}

pub fn register_bootstrap_dsound(registry: &mut GuestCallRegistry) -> Result<(), String> {
    registry.register_internal(
        ImportIdentity::new("DSOUND.dll", ImportSymbol::Ordinal(1)),
        ProviderRegistration {
            address: GuestFunctionAddress(0x7ffe_03a0),
            convention: CallingConvention::Stdcall { argument_count: 3 },
            implementation: InternalProvider::DsoundCreate,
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
    )
}

pub fn register_bootstrap_ddraw(registry: &mut GuestCallRegistry) -> Result<(), String> {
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
                    argument_count: match index {
                        0 => 3,
                        1 | 2 => 1,
                        6 => 4,
                        11 => 3,
                        20 => 3,
                        23 => 4,
                        _ => 0,
                    },
                },
                implementation: InternalProvider::DdrawMethod(index as u8),
            },
        )?;
    }
    Ok(())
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
            InternalProvider::GdiCreateObject,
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
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreateFontIndirectA",
            0x7ffe_01c4u32,
            1usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreateCompatibleDC",
            0x7ffe_01c8u32,
            1usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "CreateCompatibleBitmap",
            0x7ffe_01ccu32,
            3usize,
            InternalProvider::GdiCreateObject,
        ),
        (
            "SelectObject",
            0x7ffe_01d0u32,
            2usize,
            InternalProvider::GdiSelectObject,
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
            InternalProvider::GdiGetObjectA,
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

pub fn register_bootstrap_kernel32(registry: &mut GuestCallRegistry) -> Result<(), String> {
    let providers = [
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
            "GlobalSize",
            0x7ffe_0050u32,
            1usize,
            InternalProvider::KernelGlobalSize,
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
            "GetModuleFileNameA",
            0x7ffe_0154u32,
            3usize,
            InternalProvider::KernelGetModuleFileNameA,
        ),
        (
            "GetCommandLineA",
            0x7ffe_0158u32,
            0usize,
            InternalProvider::KernelGetCommandLineA,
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
    use super::*;

    fn registry() -> GuestCallRegistry {
        let mut registry = GuestCallRegistry::new();
        register_bootstrap_crt(&mut registry).unwrap();
        registry
    }

    fn identity() -> ImportIdentity {
        ImportIdentity::new("MSVCRT.DLL", ImportSymbol::Name("__set_app_type".into()))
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
}
