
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
