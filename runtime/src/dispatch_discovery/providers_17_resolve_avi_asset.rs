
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

