mod compat;
mod dispatch;
mod image;
mod iat;
mod cpu;

use compat::{ExportBinding, ImportRegistry, ImportSymbol, ProviderKind, ResolveError};
use image::MappedImage;
use std::{collections::BTreeMap, env, fs, path::Path};

#[derive(Debug, Clone)]
struct Section {
    name: String,
    virtual_size: u32,
    virtual_address: u32,
    raw_size: u32,
    raw_ptr: u32,
    characteristics: u32,
}
#[derive(Debug, Clone)]
enum Symbol { Name(String), Ordinal(u16) }
#[derive(Debug, Clone)]
struct ImportDll { name: String, first_thunk_rva: u32, symbols: Vec<Symbol> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rva(u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileOffset(usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Va(u32);

struct Pe<'a> {
    bytes: &'a [u8],
    image_base: u32,
    entry_rva: u32,
    size_image: u32,
    size_headers: u32,
    sections: Vec<Section>,
    directories: Vec<(u32, u32)>,
}
const MAX_PE_IMAGE_SIZE: u32 = 512 * 1024 * 1024;
const MAX_IMPORT_THUNKS: u32 = 65_536;

fn checked_end(start: usize, length: usize, what: &str) -> Result<usize, String> {
    start.checked_add(length).ok_or_else(|| format!("{what} range overflow"))
}
fn slice_at(bytes: &[u8], offset: usize, length: usize, what: &str) -> Result<&[u8], String> {
    let end = checked_end(offset, length, what)?;
    bytes.get(offset..end).ok_or_else(|| format!("truncated {what} at {offset:#x} (need {length:#x} bytes)"))
}
fn u16le(b: &[u8], o: usize) -> Result<u16, String> {
    let s = slice_at(b, o, 2, "u16")?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    let s = slice_at(b, o, 4, "u32")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn checked_u32_end(start: u32, length: u32, what: &str) -> Result<u32, String> {
    start.checked_add(length).ok_or_else(|| format!("{what} range overflow"))
}
fn align_up(value: u32, alignment: u32, what: &str) -> Result<u32, String> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return Err(format!("invalid {what} alignment {alignment:#x}"));
    }
    value.checked_add(alignment - 1).map(|v| v & !(alignment - 1))
        .ok_or_else(|| format!("{what} alignment overflow"))
}
fn cstr_bounded(bytes: &[u8], offset: usize, limit: usize, what: &str) -> Result<String, String> {
    let end = checked_end(offset, limit, what)?.min(bytes.len());
    let region = bytes.get(offset..end).ok_or_else(|| format!("{what} offset outside file"))?;
    let nul = region.iter().position(|byte| *byte == 0)
        .ok_or_else(|| format!("unterminated {what}"))?;
    Ok(String::from_utf8_lossy(&region[..nul]).into_owned())
}
impl<'a> Pe<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        slice_at(bytes, 0, 0x40, "DOS header")?;
        if &bytes[..2] != b"MZ" { return Err("missing DOS MZ signature".into()); }
        let pe_offset = usize::try_from(u32le(bytes, 0x3c)?).map_err(|_| "e_lfanew does not fit host")?;
        if slice_at(bytes, pe_offset, 4, "NT signature")? != b"PE\0\0" {
            return Err("missing PE signature".into());
        }
        let coff = checked_end(pe_offset, 4, "COFF header")?;
        let coff_bytes = slice_at(bytes, coff, 20, "COFF header")?;
        let machine = u16le(coff_bytes, 0)?;
        if machine != 0x014c { return Err(format!("expected i386 PE, got {machine:#x}")); }
        let section_count = usize::from(u16le(coff_bytes, 2)?);
        let optional_size = usize::from(u16le(coff_bytes, 16)?);
        if section_count == 0 { return Err("PE contains no sections".into()); }
        if section_count > 96 { return Err(format!("section count {section_count} exceeds PE limit 96")); }
        let optional = checked_end(coff, 20, "optional header")?;
        let opt = slice_at(bytes, optional, optional_size, "declared optional header")?;
        if optional_size < 96 || u16le(opt, 0)? != 0x010b {
            return Err("expected complete PE32 optional header".into());
        }
        let image_base = u32le(opt, 28)?;
        let section_alignment = u32le(opt, 32)?;
        let file_alignment = u32le(opt, 36)?;
        let entry_rva = u32le(opt, 16)?;
        let size_image = u32le(opt, 56)?;
        let size_headers = u32le(opt, 60)?;
        let directory_count = usize::try_from(u32le(opt, 92)?).map_err(|_| "directory count does not fit host")?;
        let available_directories = (optional_size - 96) / 8;
        if directory_count > available_directories {
            return Err(format!("NumberOfRvaAndSizes {directory_count} exceeds {available_directories} entries in optional header"));
        }
        if directory_count > 16 {
            return Err(format!("unsupported PE32 data-directory count {directory_count} (maximum 16 defined entries)"));
        }
        let mut directories = Vec::with_capacity(directory_count);
        for i in 0..directory_count {
            let at = 96usize.checked_add(i.checked_mul(8).ok_or("directory offset overflow")?)
                .ok_or("directory offset overflow")?;
            directories.push((u32le(opt, at)?, u32le(opt, at + 4)?));
        }
        let section_table = checked_end(optional, optional_size, "section table")?;
        let section_bytes = section_count.checked_mul(40).ok_or("section table size overflow")?;
        let table_end = checked_end(section_table, section_bytes, "section table")?;
        slice_at(bytes, section_table, section_bytes, "section table")?;

        if section_alignment == 0 || file_alignment == 0 ||
            !section_alignment.is_power_of_two() || !file_alignment.is_power_of_two() {
            return Err("SectionAlignment and FileAlignment must be nonzero powers of two".into());
        }
        if section_alignment < 0x1000 {
            if section_alignment != file_alignment {
                return Err("low SectionAlignment must equal FileAlignment".into());
            }
        } else if !(0x200..=0x10000).contains(&file_alignment) || section_alignment < file_alignment {
            return Err("invalid PE FileAlignment/SectionAlignment relationship".into());
        }
        if image_base == 0 || image_base & 0xffff != 0 {
            return Err(format!("PE32 ImageBase is not 64-KiB aligned: {image_base:#x}"));
        }
        image_base.checked_add(size_image).ok_or("image range exceeds PE32 address space")?;
        if size_image == 0 || size_image > MAX_PE_IMAGE_SIZE || size_image % section_alignment != 0 {
            return Err(format!("invalid SizeOfImage {size_image:#x}"));
        }
        let minimum_headers = u32::try_from(table_end).map_err(|_| "header extent exceeds PE32")?;
        if size_headers < minimum_headers || size_headers as usize > bytes.len() ||
            size_headers % file_alignment != 0 {
            return Err(format!("invalid SizeOfHeaders {size_headers:#x}; header table ends at {minimum_headers:#x}"));
        }

        let mut sections = Vec::with_capacity(section_count);
        let mut raw_ranges: Vec<(u32,u32,String)> = Vec::new();
        let mut virtual_ranges: Vec<(u32,u32,String)> = Vec::new();
        for index in 0..section_count {
            let at = section_table.checked_add(index.checked_mul(40).ok_or("section offset overflow")?)
                .ok_or("section offset overflow")?;
            let record = slice_at(bytes, at, 40, "section header")?;
            let name_bytes = &record[..8];
            let name_end = name_bytes.iter().position(|b| *b == 0).unwrap_or(8);
            let name = String::from_utf8_lossy(&name_bytes[..name_end]).into_owned();
            let section = Section {
                name,
                virtual_size: u32le(record, 8)?,
                virtual_address: u32le(record, 12)?,
                raw_size: u32le(record, 16)?,
                raw_ptr: u32le(record, 20)?,
                characteristics: u32le(record, 36)?,
            };
            let virtual_size = section.virtual_size;
            if virtual_size > 0 {
                if section.virtual_address % section_alignment != 0 {
                    return Err(format!("{} VirtualAddress is not SectionAlignment-aligned", section.name));
                }
                let vend = checked_u32_end(section.virtual_address, virtual_size, "section virtual")?;
                if section.virtual_address < size_headers || vend > size_image {
                    return Err(format!("{} virtual range overlaps headers or exceeds SizeOfImage", section.name));
                }
                virtual_ranges.push((section.virtual_address, vend, section.name.clone()));
            }
            if section.raw_size > 0 {
                if section.raw_ptr == 0 || section.raw_ptr % file_alignment != 0 {
                    return Err(format!("{} PointerToRawData is not FileAlignment-aligned", section.name));
                }
                if section_alignment < 0x1000 && section.raw_ptr != section.virtual_address {
                    return Err(format!("{} violates low-alignment raw/virtual address equality", section.name));
                }
                if section.raw_size % file_alignment != 0 {
                    return Err(format!("{} SizeOfRawData is not FileAlignment-aligned", section.name));
                }
                let rend = checked_u32_end(section.raw_ptr, section.raw_size, "section raw")?;
                if rend as u64 > bytes.len() as u64 || section.raw_ptr < size_headers {
                    return Err(format!("{} raw range overlaps headers or exceeds file", section.name));
                }
                raw_ranges.push((section.raw_ptr, rend, section.name.clone()));
            }
            sections.push(section);
        }
        virtual_ranges.sort_by_key(|r| r.0);
        for pair in virtual_ranges.windows(2) {
            if pair[1].0 < pair[0].1 {
                return Err(format!("overlapping virtual sections {} and {}", pair[0].2, pair[1].2));
            }
        }
        raw_ranges.sort_by_key(|r| r.0);
        for pair in raw_ranges.windows(2) {
            if pair[1].0 < pair[0].1 {
                return Err(format!("overlapping raw sections {} and {}", pair[0].2, pair[1].2));
            }
        }
        let max_virtual_end = virtual_ranges.iter().map(|r| r.1).max().unwrap_or(size_headers);
        let required_image = align_up(max_virtual_end.max(size_headers), section_alignment, "image")?;
        if size_image < required_image {
            return Err(format!("SizeOfImage {size_image:#x} is smaller than required {required_image:#x}"));
        }
        if entry_rva != 0 && entry_rva >= size_image {
            return Err(format!("entrypoint RVA {entry_rva:#x} is outside SizeOfImage"));
        }

        let pe = Self { bytes, image_base, entry_rva, size_image, size_headers, sections, directories,
            };
        pe.validate_directories()?;
        Ok(pe)
    }

    fn validate_directories(&self) -> Result<(), String> {
        for (index, &(address, size)) in self.directories.iter().enumerate() {
            if address == 0 && size == 0 { continue; }
            if address == 0 || size == 0 {
                return Err(format!("data directory {index} has inconsistent address/size"));
            }
            if index == 4 {
                if address & 7 != 0 { return Err("security directory file offset is not 8-byte aligned".into()); }
                let start = usize::try_from(address).map_err(|_| "security directory offset overflow")?;
                let length = usize::try_from(size).map_err(|_| "security directory size overflow")?;
                slice_at(self.bytes, start, length, "security directory")?;
            } else {
                self.rva_range(address, size)?;
            }
        }
        Ok(())
    }

    fn dir(&self, index: usize) -> (u32, u32) {
        self.directories.get(index).copied().unwrap_or((0, 0))
    }

    fn rva_to_file(&self, address: Rva, length: u32) -> Result<FileOffset, String> {
        let rva = address.0;
        let end = checked_u32_end(rva, length, "RVA")?;
        if length == 0 { return Err("zero-length RVA translation is not a byte range".into()); }
        if end <= self.size_headers {
            let start = usize::try_from(rva).map_err(|_| "header RVA does not fit host")?;
            slice_at(self.bytes, start, length as usize, "header RVA")?;
            return Ok(FileOffset(start));
        }
        let mut found = None;
        for section in &self.sections {
            let file_backed = section.virtual_size.min(section.raw_size);
            let section_end = checked_u32_end(section.virtual_address, file_backed, "file-backed section")?;
            if rva >= section.virtual_address && end <= section_end {
                if found.is_some() { return Err(format!("ambiguous overlapping RVA {rva:#x}")); }
                let delta = rva - section.virtual_address;
                let offset = section.raw_ptr.checked_add(delta).ok_or("RVA-to-file offset overflow")?;
                let offset = usize::try_from(offset).map_err(|_| "file offset does not fit host")?;
                slice_at(self.bytes, offset, length as usize, "RVA-backed file range")?;
                found = Some(FileOffset(offset));
            }
        }
        found.ok_or_else(|| format!("RVA range {rva:#x}..{end:#x} is unmapped, zero-fill, or crosses a section boundary"))
    }

    fn rva_range(&self, rva: u32, length: u32) -> Result<usize, String> {
        Ok(self.rva_to_file(Rva(rva), length)?.0)
    }

    fn rva_to_va(&self, rva: Rva) -> Result<Va, String> {
        self.image_base.checked_add(rva.0).map(Va)
            .ok_or_else(|| format!("RVA {:#x} overflows the PE32 guest address space", rva.0))
    }

    fn rva_cstr(&self, rva: u32, max_len: u32, what: &str) -> Result<String, String> {
        let mut limit = max_len;
        if rva < self.size_headers {
            limit = limit.min(self.size_headers - rva);
        } else {
            let section = self.sections.iter().find(|s| {
                let backed = s.virtual_size.min(s.raw_size);
                s.virtual_address <= rva && s.virtual_address.checked_add(backed).is_some_and(|end| rva < end)
            }).ok_or_else(|| format!("{what} RVA {rva:#x} is not file-backed"))?;
            let backed_end = checked_u32_end(section.virtual_address, section.virtual_size.min(section.raw_size), what)?;
            limit = limit.min(backed_end - rva);
        }
        if limit == 0 { return Err(format!("empty {what} range")); }
        let offset = self.rva_range(rva, 1)?;
        cstr_bounded(self.bytes, offset, limit as usize, what)
    }

    fn imports(&self) -> Result<Vec<ImportDll>, String> {
        let (directory_rva, directory_size) = self.dir(1);
        if directory_rva == 0 && directory_size == 0 { return Ok(Vec::new()); }
        if directory_size < 20 { return Err("import directory is smaller than one descriptor".into()); }
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let descriptor_count = directory_size / 20;
        if directory_size % 20 != 0 { return Err("import directory size is not a whole number of descriptors".into()); }
        let mut imports = Vec::new();
        let mut terminated = false;
        for index in 0..descriptor_count {
            let delta = index.checked_mul(20).ok_or("import descriptor offset overflow")?;
            let at = directory_offset.checked_add(delta as usize).ok_or("import descriptor offset overflow")?;
            let descriptor = slice_at(self.bytes, at, 20, "import descriptor")?;
            let oft = u32le(descriptor, 0)?;
            let name_rva = u32le(descriptor, 12)?;
            let first_thunk = u32le(descriptor, 16)?;
            if descriptor.iter().all(|b| *b == 0) {
                terminated = true;
                break;
            }
            if name_rva == 0 || first_thunk == 0 {
                return Err(format!("import descriptor {index} has null name or FirstThunk"));
            }
            let name = self.rva_cstr(name_rva, 4096, "import DLL name")?;
            let lookup_rva = if oft == 0 { first_thunk } else { oft };
            let mut symbols = Vec::new();
            let mut thunk_terminated = false;
            for thunk_index in 0..MAX_IMPORT_THUNKS {
                let offset = thunk_index.checked_mul(4).ok_or("import thunk offset overflow")?;
                let lookup_slot = lookup_rva.checked_add(offset).ok_or("import lookup RVA overflow")?;
                let lookup_file = self.rva_range(lookup_slot, 4)?;
                let value = u32le(self.bytes, lookup_file)?;
                let iat_slot = first_thunk.checked_add(offset).ok_or("IAT RVA overflow")?;
                self.rva_range(iat_slot, 4)?;
                if value == 0 { thunk_terminated = true; break; }
                if value & 0x8000_0000 != 0 {
                    if value & 0x7fff_0000 != 0 {
                        return Err(format!("import {name} thunk {thunk_index} has reserved ordinal bits set"));
                    }
                    symbols.push(Symbol::Ordinal((value & 0xffff) as u16));
                } else {
                    let hint_name = self.rva_range(value, 2)?;
                    let name_rva = value.checked_add(2).ok_or("import name RVA overflow")?;
                    let symbol_name = self.rva_cstr(name_rva, 4096, "import symbol name")?;
                    let _hint = u16le(self.bytes, hint_name)?;
                    symbols.push(Symbol::Name(symbol_name));
                }
            }
            if !thunk_terminated { return Err(format!("unterminated import thunk table: {name}")); }
            imports.push(ImportDll { name, first_thunk_rva: first_thunk, symbols });
        }
        if !terminated { return Err("import descriptor table has no terminator within directory size".into()); }
        Ok(imports)
    }

    fn export_ordinal(&self, ordinal: u16) -> Result<ExportResolution, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 { return Err("DLL has no export directory".into()); }
        if directory_size < 40 { return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into()); }
        let directory_end = checked_u32_end(directory_rva, directory_size, "export directory")?;
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let base = u32le(header, 16)?;
        let function_count = u32le(header, 20)?;
        let name_count = u32le(header, 24)?;
        let functions_rva = u32le(header, 28)?;
        let names_rva = u32le(header, 32)?;
        let ordinals_rva = u32le(header, 36)?;
        if function_count > 1_000_000 || name_count > 1_000_000 { return Err("export table count exceeds safety limit".into()); }
        let function_bytes = function_count.checked_mul(4).ok_or("export function table size overflow")?;
        let name_bytes = name_count.checked_mul(4).ok_or("export name table size overflow")?;
        let ordinal_bytes = name_count.checked_mul(2).ok_or("export ordinal table size overflow")?;
        if functions_rva == 0 || function_bytes == 0 { return Err("export function table is empty or has a null RVA".into()); }
        if name_count > 0 && (names_rva == 0 || ordinals_rva == 0) {
            return Err("export name or ordinal table has a null RVA".into());
        }
        let function_offset = self.rva_range(functions_rva, function_bytes)?;
        let name_offset = if name_bytes == 0 { None } else { Some(self.rva_range(names_rva, name_bytes)?) };
        let ordinal_offset = if ordinal_bytes == 0 { None } else { Some(self.rva_range(ordinals_rva, ordinal_bytes)?) };
        let index = (ordinal as u32).checked_sub(base).ok_or_else(|| format!("ordinal {ordinal} below export base {base}"))?;
        if index >= function_count { return Err(format!("ordinal {ordinal} outside export range")); }
        let function_rva = u32le(self.bytes, function_offset + index as usize * 4)?;
        if function_rva == 0 { return Err(format!("ordinal {ordinal} is an empty export slot")); }
        if function_rva >= self.size_image { return Err(format!("ordinal {ordinal} export RVA {function_rva:#x} is outside SizeOfImage")); }
        if function_rva >= directory_rva && function_rva < directory_end {
            let remaining = directory_end - function_rva;
            return Ok(ExportResolution::Forwarder(self.rva_cstr(function_rva, remaining, "export forwarder")?));
        }
        if let (Some(names_at), Some(ordinals_at)) = (name_offset, ordinal_offset) {
            for i in 0..name_count {
                let name_rva = u32le(self.bytes, names_at + i as usize * 4)?;
                let name = self.rva_cstr(name_rva, 4096, "export name")?;
                let ordinal_index = u16le(self.bytes, ordinals_at + i as usize * 2)? as u32;
                if ordinal_index >= function_count { return Err("export name ordinal index exceeds function table".into()); }
                if ordinal_index == index { return Ok(ExportResolution::Named(name)); }
            }
        }
        Ok(ExportResolution::OrdinalOnly { ordinal, rva: function_rva })
    }
}
#[derive(Debug)]
enum ExportResolution {
    Named(String),
    Forwarder(String),
    OrdinalOnly { ordinal: u16, rva: u32 },
}
fn subsystem(d: &str) -> (&'static str, &'static str) {
    match d.to_ascii_lowercase().as_str() {
        "mfc42.dll" => ("framework", "MFC 4.2 framework"),
        "msvcp50.dll" => ("runtime", "Visual C++ 5 standard library"),
        "msvcrt.dll" => ("runtime", "Visual C runtime"),
        "kernel32.dll" => ("win32-core", "kernel, files, threads, timing, loader"),
        "user32.dll" => ("win32-ui", "windows, messages, dialogs, cursor"),
        "gdi32.dll" => ("win32-gdi", "GDI drawing and fonts"),
        "advapi32.dll" => ("win32-registry", "registry and user identity"),
        "shell32.dll" => ("win32-shell", "shell execution and file associations"),
        "comdlg32.dll" => ("win32-dialogs", "common file dialogs"),
        "ole32.dll" => ("com", "COM activation and lifecycle"),
        "ws2_32.dll" => ("network", "Winsock"),
        "dplayx.dll" => ("network", "DirectPlay"),
        "ddraw.dll" => ("graphics", "DirectDraw"),
        "dinput.dll" => ("input", "DirectInput"),
        "dsound.dll" => ("audio", "DirectSound"),
        "winmm.dll" => ("audio", "multimedia timers, mixer, MCI"),
        "avifil32.dll" => ("video", "AVI stream/file APIs"),
        "msvfw32.dll" => ("video", "Video for Windows codec APIs"),
        _ => ("unclassified", "unclassified imported module"),
    }
}
fn esc(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '"' => "\\\"".chars().collect::<Vec<_>>(),
            '\\' => "\\\\".chars().collect(),
            '\n' => "\\n".chars().collect(),
            '\r' => "\\r".chars().collect(),
            '\t' => "\\t".chars().collect(),
            c if c < ' ' => format!("\\u{:04x}", c as u32).chars().collect(),
            c => vec![c],
        })
        .collect()
}
fn json_symbol(s: &Symbol, res: Option<&ExportResolution>) -> String {
    match s {
        Symbol::Name(n) => format!("{{\"kind\":\"name\",\"name\":\"{}\"}}", esc(n)),
        Symbol::Ordinal(o) => {
            let resolved = match res {
                Some(ExportResolution::Named(n)) => format!(",\"resolved_name\":\"{}\"", esc(n)),
                Some(ExportResolution::Forwarder(f)) => format!(",\"forwarder\":\"{}\"", esc(f)),
                Some(ExportResolution::OrdinalOnly { rva, .. }) => {
                    format!(",\"export_rva\":\"0x{rva:08x}\"")
                }
                _ => String::new(),
            };
            format!("{{\"kind\":\"ordinal\",\"ordinal\":{o},\"display\":\"#{o}\"{resolved}}}")
        }
    }
}
fn import_key(symbol: &Symbol) -> ImportSymbol {
    match symbol {
        Symbol::Name(name) => ImportSymbol::Name(name.clone()),
        Symbol::Ordinal(ordinal) => ImportSymbol::Ordinal(*ordinal),
    }
}

fn import_symbol_json(symbol: &ImportSymbol) -> String {
    match symbol {
        ImportSymbol::Name(name) => format!("{{\"kind\":\"name\",\"name\":\"{}\"}}", esc(name)),
        ImportSymbol::Ordinal(ordinal) => format!("{{\"kind\":\"ordinal\",\"ordinal\":{ordinal}}}"),
    }
}

fn provider_class(provider: &ProviderKind) -> &'static str {
    match provider {
        ProviderKind::InternalShim { .. } => "internal-shim",
        ProviderKind::NativePe32 { .. } => "native-pe32",
        ProviderKind::HostModule { .. } => "host-module",
    }
}

fn audited_symbol_json(
    symbol: &Symbol,
    export: Option<&ExportResolution>,
    resolution: Result<&ExportBinding, ResolveError>,
) -> String {
    let mut output = json_symbol(symbol, export);
    output.pop();
    match resolution {
        Ok(binding) => {
            output.push_str(&format!(
                ",\"resolution\":\"resolved\",\"provider_class\":\"{}\",\"provider_address\":\"0x{:08x}\",\"provider_symbol\":{}",
                provider_class(&binding.provider),
                binding.address.0,
                import_symbol_json(&binding.provider_symbol)
            ));
            match &binding.provider {
                ProviderKind::InternalShim { component } => output.push_str(&format!(
                    ",\"provider_component\":\"{}\"", esc(component)
                )),
                ProviderKind::NativePe32 { path, sha256 } => output.push_str(&format!(
                    ",\"provider_path\":\"{}\",\"provider_sha256\":\"{}\"", esc(path), esc(sha256)
                )),
                ProviderKind::HostModule { module } => output.push_str(&format!(
                    ",\"provider_module\":\"{}\"", esc(module)
                )),
            }
            if let Some(name) = &binding.resolved_name {
                output.push_str(&format!(",\"provider_resolved_name\":\"{}\"", esc(name)));
            }
        }
        Err(ResolveError::ModuleNotRegistered { module }) => output.push_str(&format!(
            ",\"resolution\":\"unresolved\",\"reason\":\"module_not_registered\",\"normalized_module\":\"{}\"", esc(&module)
        )),
        Err(ResolveError::SymbolNotRegistered { module, .. }) => output.push_str(&format!(
            ",\"resolution\":\"unresolved\",\"reason\":\"symbol_not_registered\",\"normalized_module\":\"{}\"", esc(&module)
        )),
    }
    output.push('}');
    output
}

fn main() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let first = a
        .next()
        .ok_or("usage: recoil-runtime <analyze|map-pe|plan-iat|bind-iat|boot-probe> <exe>")?;
    let path = if first == "boot-probe" {
        let pe_path = a.next().ok_or("usage: recoil-runtime boot-probe <exe> [--max-steps N]")?;
        let mut max_steps = 64usize;
        while let Some(arg) = a.next() {
            match arg.as_str() {
                "--max-steps" => {
                    max_steps = a.next().ok_or("--max-steps requires a number")?.parse()
                        .map_err(|_| "--max-steps must be a positive integer")?;
                    if max_steps == 0 { return Err("--max-steps must be greater than zero".into()); }
                }
                _ => return Err(format!("unknown boot-probe argument: {arg}")),
            }
        }
        cpu::probe_file(&pe_path, max_steps)?;
        return Ok(());
    } else if first == "plan-iat" {
        let pe_path = a.next().ok_or("usage: recoil-runtime plan-iat <exe>")?;
        if a.next().is_some() {
            return Err("usage: recoil-runtime plan-iat <exe>".into());
        }
        let file = fs::read(&pe_path).map_err(|e| format!("cannot read {pe_path}: {e}"))?;
        let pe = Pe::parse(&file)?;
        let mapped = MappedImage::from_pe(&pe)?;
        let registry = ImportRegistry::new();
        let report = iat::inspect(&pe, &mapped, &registry)?;
        println!("RECOIL IAT BINDING PLAN");
        println!("Source: {}", Path::new(&pe_path).display());
        println!("Imported modules: {}", report.module_count);
        println!("IAT slots inspected: {}", report.slot_count);
        println!("Provider bindings available: {}", report.resolved_count);
        println!("Unresolved imports: {}", report.unresolved_count);
        println!("Invalid IAT slots: {}", report.invalid_slot_count);
        for entry in &report.entries {
            if let Some(reason) = &entry.unresolved_reason {
                println!("BLOCKED {}!{} at VA {:#010x} (RVA {:#010x}): {}", entry.module, entry.symbol, entry.slot_va, entry.slot_rva, reason);
            }
        }
        if report.invalid_slot_count > 0 || report.unresolved_count > 0 {
            println!("Status: BLOCKED; no IAT entries were modified.");
        } else {
            println!("Status: READY TO BIND; this command is inspection-only and did not modify the IAT.");
        }
        return Ok(());
    } else if first == "bind-iat" {
        let pe_path = a.next().ok_or("usage: recoil-runtime bind-iat <exe>")?;
        if a.next().is_some() {
            return Err("usage: recoil-runtime bind-iat <exe>".into());
        }
        let file = fs::read(&pe_path).map_err(|e| format!("cannot read {pe_path}: {e}"))?;
        let pe = Pe::parse(&file)?;
        let mut mapped = MappedImage::from_pe(&pe)?;
        let registry = ImportRegistry::new();
        match iat::bind_all(&pe, &mut mapped, &registry) {
            Ok(result) => {
                println!("IAT transaction committed: {} slots written.", result.slots_written);
            }
            Err(error) => {
                println!("IAT transaction BLOCKED: {error}");
                println!("No guest IAT writes were committed.");
            }
        }
        return Ok(());
    } else if first == "map-pe" {
        let pe_path = a.next().ok_or("usage: recoil-runtime map-pe <exe> [--dump path]")?;
        let mut dump_path: Option<String> = None;
        while let Some(arg) = a.next() {
            match arg.as_str() {
                "--dump" => dump_path = Some(a.next().ok_or("--dump requires a path")?),
                _ => return Err(format!("unknown map-pe argument: {arg}")),
            }
        }
        let file = fs::read(&pe_path).map_err(|e| format!("cannot read {pe_path}: {e}"))?;
        let pe = Pe::parse(&file)?;
        let mapped = MappedImage::from_pe(&pe)?;
        println!("RECOIL PE32 IMAGE MAP");
        println!("Source: {}", Path::new(&pe_path).display());
        println!("Preferred base: {:#010x}", mapped.preferred_base);
        println!("Mapped image size: {:#x} bytes", mapped.bytes.len());
        println!("Entrypoint: RVA {:#010x} -> VA {:#010x}", mapped.entry_rva, mapped.entrypoint_va);
        println!("Sections:");
        for section in &mapped.sections {
            println!(
                "  {:8} RVA {:#010x} size {:#010x} R={} W={} X={}",
                section.name, section.rva, section.mapped_size,
                section.readable as u8, section.writable as u8, section.executable as u8
            );
        }
        if let Some(output) = dump_path {
            fs::write(&output, &mapped.bytes)
                .map_err(|e| format!("cannot write mapped image {output}: {e}"))?;
            println!("Mapped image dump: {}", Path::new(&output).display());
        }
        println!("Status: mapped at preferred base; imports, relocations, protections and execution are not implemented.");
        return Ok(());
    } else if first == "analyze" {
        a.next().ok_or("missing executable path")?
    } else if first == "inspect-pe" {
        return Err("use: recoil-runtime analyze <exe> or map-pe <exe>".into());
    } else {
        first
    };
    let mut manifest = String::from("recoil-dependencies.json");
    let mut export_paths: BTreeMap<String, String> = BTreeMap::new();
    while let Some(arg) = a.next() {
        match arg.as_str() {
            "--manifest" => manifest = a.next().ok_or("--manifest requires a path")?,
            "--exports" => {
                let v = a.next().ok_or("--exports requires DLL=path")?;
                let (k, p) = v.split_once('=').ok_or("--exports syntax is DLL=path")?;
                export_paths.insert(k.to_ascii_lowercase(), p.into());
            }
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    let bytes = fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let pe = Pe::parse(&bytes)?;
    let imports = pe.imports()?;
    let mut export_tables: BTreeMap<String, Pe<'_>> = BTreeMap::new();
    let mut export_bytes: Vec<(String, Vec<u8>)> = Vec::new();
    for (k, p) in &export_paths {
        let b = fs::read(p).map_err(|e| format!("cannot read export DLL {p}: {e}"))?;
        export_bytes.push((k.clone(), b));
    }
    // Keep export buffers alive before borrowing them as PE images.
    for (k, b) in &export_bytes {
        export_tables.insert(k.clone(), Pe::parse(b)?);
    }
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, d) in imports.iter().enumerate() {
        groups
            .entry(subsystem(&d.name).0.into())
            .or_default()
            .push(i);
    }
    // No provider is trusted by default. Concrete providers must be registered explicitly.
    let registry = ImportRegistry::new();
    let mut total = 0usize;
    let mut ordinals = 0usize;
    let mut unresolved = 0usize;
    let mut provider_resolved = 0usize;
    let mut module_unregistered = 0usize;
    let mut symbol_unregistered = 0usize;
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": 2,\n  \"source\": {\"path\": \"");
    json.push_str(&esc(&path));
    json.push_str(&format!("\", \"size_bytes\": {}, \"image_base\": \"0x{:08x}\", \"entry_rva\": \"0x{:08x}\"}},\n  \"subsystems\": [",bytes.len(),pe.image_base,pe.entry_rva));
    let mut first_group = true;
    for (group, indices) in &groups {
        if !first_group {
            json.push(',')
        }
        first_group = false;
        let desc = subsystem(&imports[indices[0]].name).1;
        json.push_str(&format!(
            "\n    {{\"id\":\"{}\",\"description\":\"{}\",\"dlls\":[",
            group, desc
        ));
        for (j, idx) in indices.iter().enumerate() {
            if j > 0 {
                json.push(',')
            }
            let d = &imports[*idx];
            json.push_str(&format!("\"{}\"", esc(&d.name)))
        }
        json.push_str("]}");
    }
    json.push_str("\n  ],\n  \"modules\": [");
    for (i, d) in imports.iter().enumerate() {
        if i > 0 {
            json.push(',')
        }
        let (group, desc) = subsystem(&d.name);
        json.push_str(&format!(
            "\n    {{\"name\":\"{}\",\"subsystem\":\"{}\",\"description\":\"{}\",\"symbols\":[",
            esc(&d.name),
            group,
            desc
        ));
        for (j, s) in d.symbols.iter().enumerate() {
            if j > 0 {
                json.push(',')
            }
            total += 1;
            let (resolution, export_status, export_error) = if let Symbol::Ordinal(o) = s {
                ordinals += 1;
                match export_tables.get(&d.name.to_ascii_lowercase()) {
                    None => {
                        unresolved += 1;
                        (None, Some("export_table_not_supplied"), None)
                    }
                    Some(table) => match table.export_ordinal(*o) {
                        Ok(result) => {
                            let status = match &result {
                                ExportResolution::Named(_) => "resolved_named",
                                ExportResolution::Forwarder(_) => "resolved_forwarder",
                                ExportResolution::OrdinalOnly { .. } => "resolved_ordinal_only",
                            };
                            (Some(result), Some(status), None)
                        }
                        Err(error) => {
                            unresolved += 1;
                            let status = if error.contains("no export directory") {
                                "export_directory_missing"
                            } else if error.contains("below export base") {
                                "ordinal_below_export_base"
                            } else if error.contains("outside export range") {
                                "ordinal_out_of_range"
                            } else if error.contains("empty export slot") {
                                "empty_export_slot"
                            } else {
                                "malformed_export_table"
                            };
                            (None, Some(status), Some(error))
                        }
                    },
                }
            } else {
                (None, None, None)
            };
            let provider_resolution = registry.resolve(&d.name, &import_key(s));
            match &provider_resolution {
                Ok(_) => provider_resolved += 1,
                Err(ResolveError::ModuleNotRegistered { .. }) => module_unregistered += 1,
                Err(ResolveError::SymbolNotRegistered { .. }) => symbol_unregistered += 1,
            }
            let mut symbol_json = audited_symbol_json(s, resolution.as_ref(), provider_resolution);
            if let Some(status) = export_status {
                symbol_json.pop();
                symbol_json.push_str(&format!(r#","export_audit_status":"{}""#, status));
                if let Some(error) = export_error {
                    symbol_json.push_str(&format!(r#","export_audit_error":"{}""#, esc(&error)));
                }
                symbol_json.push('}');
            }
            json.push_str(&symbol_json);
        }
        json.push_str("]}");
    }
    json.push_str("\n  ],\n  \"summary\": {");
    json.push_str(&format!("\"dll_count\":{},\"symbol_count\":{},\"ordinal_count\":{},\"unresolved_ordinal_count\":{},\"provider_resolved_import_count\":{},\"provider_unregistered_module_import_count\":{},\"provider_unregistered_symbol_import_count\":{},\"relocation_directory_present\":{}}},\n",imports.len(),total,ordinals,unresolved,provider_resolved,module_unregistered,symbol_unregistered,pe.dir(5).0!=0&&pe.dir(5).1!=0));
    json.push_str("  \"first_execution_requirements\": {\n    \"loader_rule\": \"Every static import descriptor and symbol must resolve before the PE entry point can execute; symbols need not all be reimplemented if a compatible host module supplies them.\",\n    \"priority_0\": [\"PE32 image mapping at preferred base 0x00400000\", \"all 18 imported DLL identities and all 436 static symbols resolvable\", \"MFC42 ordinal table matched to the exact target DLL build\", \"MSVCRT startup, _beginthread, SEH and C++ exception support\", \"KERNEL32 loader, file, thread, event, timing and synchronization APIs\"],\n    \"priority_1\": [\"USER32 message pump, windows, dialogs, focus and cursor APIs\", \"GDI32 bitmap, font, palette and blit APIs\", \"DirectDraw COM interfaces and surface lifecycle\", \"DirectInput initialization and device APIs\", \"DirectSound and WinMM startup paths\"],\n    \"deferred_until_called\": [\"Winsock and DirectPlay multiplayer\", \"AVIFile and Video for Windows playback\", \"registry and shell/common-dialog paths not reached during boot\"],\n    \"evidence_limit\": \"Static imports define eager loader resolution, not the actual first-boot call graph. Runtime tracing and disassembly are required to separate boot-critical calls from later features. LoadLibraryA/GetProcAddress also imply dynamic imports beyond this manifest.\"\n  }\n}\n");
    fs::write(&manifest, &json).map_err(|e| format!("cannot write manifest {manifest}: {e}"))?;
    println!("RECOIL IMPORT AUDIT");
    println!("Executable: {}", Path::new(&path).display());
    println!(
        "DLLs: {} | symbols: {} | ordinal imports: {}",
        imports.len(),
        total,
        ordinals
    );
    for (g, ids) in &groups {
        let n: usize = ids.iter().map(|i| imports[*i].symbols.len()).sum();
        println!(
            "  {g:18} {n:3} symbols  [{}]",
            ids.iter()
                .map(|i| imports[*i].name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    println!(
        "Provider resolution: {provider_resolved} resolved; {module_unregistered} module-unregistered; {symbol_unregistered} symbol-unregistered."
    );
    println!("Manifest: {}", Path::new(&manifest).display());
    if ordinals > 0 && export_tables.is_empty() {
        println!("Ordinal policy: preserved exactly; unresolved until matching DLL export tables are supplied.");
    } else if unresolved > 0 {
        println!("Ordinal resolution: {unresolved} unresolved (missing DLL export table or ordinal not exported).");
    } else if ordinals > 0 {
        println!("Ordinal resolution: supplied export tables resolved all ordinal imports.");
    }
    println!("Loader note: all static imports must resolve before entrypoint; minimum *implemented* call surface still needs runtime tracing.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_registry_audit_distinguishes_missing_module_and_symbol() {
        let mut registry = ImportRegistry::new();
        registry.register(
            "KERNEL32.DLL",
            ImportSymbol::Name("CreateFileA".into()),
            ExportBinding {
                address: compat::ProviderAddress(0x1000_0000),
                provider: ProviderKind::InternalShim {
                    component: "win32/files".into(),
                },
                provider_symbol: ImportSymbol::Name("CreateFileA".into()),
                resolved_name: None,
            },
        );

        let resolved = audited_symbol_json(
            &Symbol::Name("CreateFileA".into()),
            None,
            registry.resolve("KERNEL32.DLL", &ImportSymbol::Name("CreateFileA".into())),
        );
        assert!(resolved.contains("\"resolution\":\"resolved\""));
        assert!(resolved.contains("\"provider_class\":\"internal-shim\""));
        assert!(resolved.contains("\"provider_component\":\"win32/files\""));

        let missing_symbol = audited_symbol_json(
            &Symbol::Name("CreateFileW".into()),
            None,
            registry.resolve("KERNEL32.DLL", &ImportSymbol::Name("CreateFileW".into())),
        );
        assert!(missing_symbol.contains("\"reason\":\"symbol_not_registered\""));

        let missing_module = audited_symbol_json(
            &Symbol::Ordinal(5300),
            None,
            registry.resolve("MFC42.DLL", &ImportSymbol::Ordinal(5300)),
        );
        assert!(missing_module.contains("\"reason\":\"module_not_registered\""));
        assert!(missing_module.contains("\"ordinal\":5300"));
    }

    #[test]
    fn preserves_ordinal_imports_as_ordinals() {
        let value = json_symbol(&Symbol::Ordinal(5300), None);
        assert!(value.contains("\"kind\":\"ordinal\""));
        assert!(value.contains("\"ordinal\":5300"));
        assert!(value.contains("\"display\":\"#5300\""));
        assert!(!value.contains("resolved_name"));
    }

    #[test]
    fn emits_resolved_export_name_without_discarding_ordinal() {
        let value = json_symbol(
            &Symbol::Ordinal(42),
            Some(&ExportResolution::Named("ExampleExport".into())),
        );
        assert!(value.contains("\"ordinal\":42"));
        assert!(value.contains("\"resolved_name\":\"ExampleExport\""));
    }

    #[test]
    fn classifies_graphics_and_runtime_modules() {
        assert_eq!(subsystem("DDRAW.dll").0, "graphics");
        assert_eq!(subsystem("MFC42.DLL").0, "framework");
        assert_eq!(subsystem("MSVCRT.dll").0, "runtime");
        assert_eq!(subsystem("KERNEL32.dll").0, "win32-core");
    }

    #[test]
    fn json_escaping_handles_quotes_and_control_characters() {
        assert_eq!(esc("a\"b\\c\n"), "a\\\"b\\\\c\\n");
    }
}


#[cfg(test)]
mod pe_hardening_tests {
    use super::*;

    fn put16(bytes: &mut [u8], offset: usize, value: u16) {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn put32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn fixture() -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ");
        put32(&mut b, 0x3c, 0x80);
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut b, 0x84, 0x014c);
        put16(&mut b, 0x86, 1);
        put16(&mut b, 0x94, 224);
        let o = 0x98;
        put16(&mut b, o, 0x010b);
        put32(&mut b, o + 16, 0x1000);
        put32(&mut b, o + 28, 0x0040_0000);
        put32(&mut b, o + 32, 0x1000);
        put32(&mut b, o + 36, 0x200);
        put32(&mut b, o + 56, 0x2000);
        put32(&mut b, o + 60, 0x200);
        put32(&mut b, o + 92, 16);
        let s = o + 224;
        b[s..s + 5].copy_from_slice(b".text");
        put32(&mut b, s + 8, 0x200);
        put32(&mut b, s + 12, 0x1000);
        put32(&mut b, s + 16, 0x200);
        put32(&mut b, s + 20, 0x200);
        put32(&mut b, s + 36, 0x6000_0020);
        b
    }

    #[test]
    fn accepts_minimal_valid_pe32_and_translates_only_file_backed_rvas() {
        let b = fixture();
        let pe = Pe::parse(&b).unwrap();
        assert_eq!(pe.image_base, 0x0040_0000);
        assert_eq!(pe.rva_to_va(Rva(0x1000)).unwrap(), Va(0x0040_1000));
        assert_eq!(pe.rva_to_file(Rva(0x1000), 0x200).unwrap(), FileOffset(0x200));
        assert_eq!(pe.rva_range(0x1000, 0x200).unwrap(), 0x200);
        assert!(pe.rva_range(0x11ff, 2).is_err());
    }

    #[test]
    fn rejects_all_truncated_prefixes_without_panicking() {
        let b = fixture();
        for end in 0..b.len() {
            let result = std::panic::catch_unwind(|| Pe::parse(&b[..end]));
            match result {
                Ok(parsed) => assert!(parsed.is_err(), "accepted truncated prefix {end}"),
                Err(_) => panic!("parser panicked for prefix length {end}"),
            }
        }
    }

    #[test]
    fn rejects_directory_count_larger_than_optional_header_storage() {
        let mut b = fixture();
        put32(&mut b, 0x98 + 92, 17);
        assert!(Pe::parse(&b).err().unwrap().contains("NumberOfRvaAndSizes"));
    }

    #[test]
    fn rejects_overlapping_virtual_sections() {
        let mut b = fixture();
        b.resize(0x600, 0);
        put16(&mut b, 0x86, 2);
        let first = 0x98 + 224;
        let second = first + 40;
        b[second..second + 5].copy_from_slice(b".data");
        put32(&mut b, second + 8, 0x100);
        put32(&mut b, second + 12, 0x1000);
        put32(&mut b, second + 16, 0x200);
        put32(&mut b, second + 20, 0x400);
        put32(&mut b, second + 36, 0xc000_0040);
        assert!(Pe::parse(&b).err().unwrap().contains("overlapping virtual sections"));
        let _ = first;
    }

    #[test]
    fn import_descriptor_walk_must_terminate_inside_directory_size() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 8, 0x1000);
        put32(&mut b, o + 96 + 12, 20);
        put32(&mut b, 0x200, 0x1040);
        put32(&mut b, 0x20c, 0x1030);
        put32(&mut b, 0x210, 0x1050);
        b[0x230..0x236].copy_from_slice(b"x.dll\0");
        assert!(Pe::parse(&b).unwrap().imports().unwrap_err().contains("no terminator"));
    }

    #[test]
    fn accepts_a_terminated_import_directory_and_reads_exact_identity() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 8, 0x1000);
        put32(&mut b, o + 96 + 12, 40);
        put32(&mut b, 0x200, 0x1040);
        put32(&mut b, 0x20c, 0x1030);
        put32(&mut b, 0x210, 0x1050);
        b[0x230..0x236].copy_from_slice(b"x.dll\0");
        let pe = Pe::parse(&b).unwrap();
        let imports = pe.imports().unwrap();
        assert_eq!(imports.len(), 1);
        assert_eq!(imports[0].name, "x.dll");
        assert!(imports[0].symbols.is_empty());
    }

    #[test]
    fn security_directory_uses_file_offset_not_rva() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 4 * 8, 0x300);
        put32(&mut b, o + 96 + 4 * 8 + 4, 0x10);
        assert!(Pe::parse(&b).is_ok());
    }

    #[test]
    fn arbitrary_input_never_panics() {
        for length in 0..2048usize {
            let mut b = vec![0u8; length];
            for (i, byte) in b.iter_mut().enumerate() {
                *byte = ((i.wrapping_mul(37) + length.wrapping_mul(13)) & 0xff) as u8;
            }
            let result = std::panic::catch_unwind(|| Pe::parse(&b));
            assert!(result.is_ok(), "parser panicked at input length {length}");
        }
    }

    #[test]
    fn export_name_table_and_ordinal_index_are_range_checked() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96, 0x1000);
        put32(&mut b, o + 100, 40);
        put32(&mut b, 0x200 + 16, 1);
        put32(&mut b, 0x200 + 20, 1);
        put32(&mut b, 0x200 + 24, 1);
        put32(&mut b, 0x200 + 28, 0x1040);
        put32(&mut b, 0x200 + 32, 0x1044);
        put32(&mut b, 0x200 + 36, 0x1048);
        put32(&mut b, 0x240, 0x1100);
        put32(&mut b, 0x244, 0x1050);
        put16(&mut b, 0x248, 0);
        b[0x250..0x255].copy_from_slice(b"Func\0");
        let pe = Pe::parse(&b).unwrap();
        assert!(matches!(pe.export_ordinal(1).unwrap(), ExportResolution::Named(name) if name == "Func"));
    }

    #[test]
    fn export_forwarder_string_is_bounded_by_export_directory() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96, 0x1000);
        put32(&mut b, o + 100, 40);
        put32(&mut b, 0x200 + 16, 1);
        put32(&mut b, 0x200 + 20, 1);
        put32(&mut b, 0x200 + 28, 0x1040);
        put32(&mut b, 0x240, 0x1020);
        b[0x220..0x228].copy_from_slice(b"X.Func\0\0");
        let pe = Pe::parse(&b).unwrap();
        assert!(matches!(pe.export_ordinal(1).unwrap(), ExportResolution::Forwarder(value) if value == "X.Func"));
    }

    #[test]
    fn rejects_unterminated_import_dll_name() {
        let mut b = fixture();
        let o = 0x98;
        put32(&mut b, o + 96 + 8, 0x1000);
        put32(&mut b, o + 96 + 12, 40);
        put32(&mut b, 0x200, 0x1040);
        put32(&mut b, 0x20c, 0x1030);
        put32(&mut b, 0x210, 0x1050);
        b[0x230..0x240].fill(b'X');
        let pe = Pe::parse(&b).unwrap();
        assert!(pe.imports().unwrap_err().contains("unterminated import DLL name"));
    }

}
