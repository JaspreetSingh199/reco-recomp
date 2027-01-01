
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
