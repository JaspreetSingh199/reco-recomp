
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

// Locale fields requested by the original codec CRT (including calendar and
// currency initialization). The guest already exposes ACP 1252/OEM 437.
fn parse_dialog_integer(s:&str,signed:bool)->Option<u32>{
    let s=s.trim_start_matches(|c:char|c.is_ascii_whitespace());
    let negative=signed&&s.starts_with('-');
    let digits=if negative{&s[1..]}else{s};
    let len=digits.bytes().take_while(u8::is_ascii_digit).count();
    if len==0{return None;}
    let value=digits[..len].parse::<u64>().ok()?;
    if signed{
        if negative{if value>0x8000_0000{return None;}Some((-(value as i64)) as u32)}
        else{if value>i32::MAX as u64{return None;}Some(value as u32)}
    }else{u32::try_from(value).ok()}
}
fn codec_locale_info(kind:u32)->Option<&'static str>{
    const DAYS:[&str;7]=["Monday","Tuesday","Wednesday","Thursday","Friday","Saturday","Sunday"];
    const ABBR_DAYS:[&str;7]=["Mon","Tue","Wed","Thu","Fri","Sat","Sun"];
    const MONTHS:[&str;12]=["January","February","March","April","May","June","July","August","September","October","November","December"];
    const ABBR_MONTHS:[&str;12]=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
    Some(match kind{
        1=>"0409",2=>"English (United States)",3=>"ENU",4=>"English",
        5=>"1",6=>"United States",7=>"USA",8=>"United States",9=>"0409",
        0xa=>"1",0xb=>"437",0xc=>"0",0xd=>";",0xe=>".",0xf=>",",0x10=>"3;0",
        0x11=>"2",0x12=>"1",0x13=>"0123456789",0x14=>"$",0x15=>"USD",
        0x16=>".",0x17=>",",0x18=>"3;0",0x19|0x1a=>"2",0x1b=>"0",0x1c=>"0",
        0x1d=>"/",0x1e=>":",0x1f=>"M/d/yyyy",0x20=>"dddd, MMMM d, yyyy",
        0x21=>"0",0x22=>"0",0x23=>"0",0x24=>"1",0x25|0x26|0x27=>"0",
        0x28=>"AM",0x29=>"PM",0x2a..=0x30=>DAYS[(kind-0x2a) as usize],
        0x31..=0x37=>ABBR_DAYS[(kind-0x31) as usize],
        0x38..=0x43=>MONTHS[(kind-0x38) as usize],
        0x44..=0x4f=>ABBR_MONTHS[(kind-0x44) as usize],
        0x50=>"",0x51=>"-",0x52=>"3",0x53=>"0",0x54|0x56=>"1",0x55|0x57=>"0",
        0x1003=>"h:mm:ss tt",0x1004=>"1252",0x1005=>"0",
        _=>return None
    })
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

// Original retail warning: category, source, line and printf-style format.
pub(crate) fn retail_warning_message(io:&dyn GuestIo,entry_sp:u32)->Result<String,DispatchError>{
    let base=entry_sp.checked_add(4).ok_or_else(||DispatchError::GuestIo("warning stack overflow".into()))?;
    let args=io.read_bytes(base,16).map_err(DispatchError::GuestIo)?;
    let word=|i:usize|u32::from_le_bytes(args[i*4..i*4+4].try_into().unwrap());
    let category=word(0);
    let source=read_guest_string_raw(io,word(1))?;
    let line=word(2);
    let format=read_guest_string_raw(io,word(3))?;
    let message=format_guest_string(io,base,4,&format,None).unwrap_or(format);
    Ok(format!("category={category:#x} source={source:?}:{line} message={:?}",message.chars().take(4096).collect::<String>()))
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
