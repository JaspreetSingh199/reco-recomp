//! Strict, bounded PE32/i386 parsing and file-backed RVA translation.

#[derive(Debug, Clone)]
pub(crate) struct Section {
    pub(crate) name: String,
    pub(crate) virtual_size: u32,
    pub(crate) virtual_address: u32,
    pub(crate) raw_size: u32,
    pub(crate) raw_ptr: u32,
    pub(crate) characteristics: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Symbol {
    Name(String),
    Ordinal(u16),
}
#[derive(Debug, Clone)]
pub(crate) struct ImportDll {
    pub(crate) name: String,
    pub(crate) first_thunk_rva: u32,
    pub(crate) symbols: Vec<Symbol>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rva(pub(crate) u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileOffset(pub(crate) usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Va(pub(crate) u32);

pub(crate) struct Pe<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) image_base: u32,
    pub(crate) entry_rva: u32,
    pub(crate) size_image: u32,
    pub(crate) size_headers: u32,
    pub(crate) stack_reserve: u32,
    pub(crate) stack_commit: u32,
    pub(crate) sections: Vec<Section>,
    pub(crate) directories: Vec<(u32, u32)>,
}
const MAX_PE_IMAGE_SIZE: u32 = 512 * 1024 * 1024;
const MAX_IMPORT_THUNKS: u32 = 65_536;
const MAX_IMPORT_DESCRIPTORS: u32 = 4_096;
const MAX_IMPORT_SYMBOLS: usize = 1_000_000;

fn checked_end(start: usize, length: usize, what: &str) -> Result<usize, String> {
    start
        .checked_add(length)
        .ok_or_else(|| format!("{what} range overflow"))
}
fn slice_at<'a>(
    bytes: &'a [u8],
    offset: usize,
    length: usize,
    what: &str,
) -> Result<&'a [u8], String> {
    let end = checked_end(offset, length, what)?;
    bytes
        .get(offset..end)
        .ok_or_else(|| format!("truncated {what} at {offset:#x} (need {length:#x} bytes)"))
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
    start
        .checked_add(length)
        .ok_or_else(|| format!("{what} range overflow"))
}
fn align_up(value: u32, alignment: u32, what: &str) -> Result<u32, String> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return Err(format!("invalid {what} alignment {alignment:#x}"));
    }
    value
        .checked_add(alignment - 1)
        .map(|v| v & !(alignment - 1))
        .ok_or_else(|| format!("{what} alignment overflow"))
}
fn cstr_bounded(bytes: &[u8], offset: usize, limit: usize, what: &str) -> Result<String, String> {
    let end = checked_end(offset, limit, what)?.min(bytes.len());
    let region = bytes
        .get(offset..end)
        .ok_or_else(|| format!("{what} offset outside file"))?;
    let nul = region
        .iter()
        .position(|byte| *byte == 0)
        .ok_or_else(|| format!("unterminated {what}"))?;
    Ok(String::from_utf8_lossy(&region[..nul]).into_owned())
}
impl<'a> Pe<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        slice_at(bytes, 0, 0x40, "DOS header")?;
        if &bytes[..2] != b"MZ" {
            return Err("missing DOS MZ signature".into());
        }
        let pe_offset =
            usize::try_from(u32le(bytes, 0x3c)?).map_err(|_| "e_lfanew does not fit host")?;
        if slice_at(bytes, pe_offset, 4, "NT signature")? != b"PE\0\0" {
            return Err("missing PE signature".into());
        }
        let coff = checked_end(pe_offset, 4, "COFF header")?;
        let coff_bytes = slice_at(bytes, coff, 20, "COFF header")?;
        let machine = u16le(coff_bytes, 0)?;
        if machine != 0x014c {
            return Err(format!("expected i386 PE, got {machine:#x}"));
        }
        let section_count = usize::from(u16le(coff_bytes, 2)?);
        let optional_size = usize::from(u16le(coff_bytes, 16)?);
        if section_count == 0 {
            return Err("PE contains no sections".into());
        }
        if section_count > 96 {
            return Err(format!("section count {section_count} exceeds PE limit 96"));
        }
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
        let stack_reserve = u32le(opt, 72)?;
        let stack_commit = u32le(opt, 76)?;
        let directory_count =
            usize::try_from(u32le(opt, 92)?).map_err(|_| "directory count does not fit host")?;
        let available_directories = (optional_size - 96) / 8;
        if directory_count > available_directories {
            return Err(format!("NumberOfRvaAndSizes {directory_count} exceeds {available_directories} entries in optional header"));
        }
        if directory_count > 16 {
            return Err(format!("unsupported PE32 data-directory count {directory_count} (maximum 16 defined entries)"));
        }
        let mut directories = Vec::with_capacity(directory_count);
        for i in 0..directory_count {
            let at = 96usize
                .checked_add(i.checked_mul(8).ok_or("directory offset overflow")?)
                .ok_or("directory offset overflow")?;
            directories.push((u32le(opt, at)?, u32le(opt, at + 4)?));
        }
        let section_table = checked_end(optional, optional_size, "section table")?;
        let section_bytes = section_count
            .checked_mul(40)
            .ok_or("section table size overflow")?;
        let table_end = checked_end(section_table, section_bytes, "section table")?;
        slice_at(bytes, section_table, section_bytes, "section table")?;

        if section_alignment == 0
            || file_alignment == 0
            || !section_alignment.is_power_of_two()
            || !file_alignment.is_power_of_two()
        {
            return Err("SectionAlignment and FileAlignment must be nonzero powers of two".into());
        }
        if section_alignment < 0x1000 {
            if section_alignment != file_alignment {
                return Err("low SectionAlignment must equal FileAlignment".into());
            }
        } else if !(0x200..=0x10000).contains(&file_alignment) || section_alignment < file_alignment
        {
            return Err("invalid PE FileAlignment/SectionAlignment relationship".into());
        }
        if image_base == 0 || image_base & 0xffff != 0 {
            return Err(format!(
                "PE32 ImageBase is not 64-KiB aligned: {image_base:#x}"
            ));
        }
        image_base
            .checked_add(size_image)
            .ok_or("image range exceeds PE32 address space")?;
        if size_image == 0 || size_image > MAX_PE_IMAGE_SIZE || size_image % section_alignment != 0
        {
            return Err(format!("invalid SizeOfImage {size_image:#x}"));
        }
        let minimum_headers = u32::try_from(table_end).map_err(|_| "header extent exceeds PE32")?;
        if size_headers < minimum_headers
            || size_headers as usize > bytes.len()
            || size_headers % file_alignment != 0
        {
            return Err(format!("invalid SizeOfHeaders {size_headers:#x}; header table ends at {minimum_headers:#x}"));
        }

        let mut sections = Vec::with_capacity(section_count);
        let mut raw_ranges: Vec<(u32, u32, String)> = Vec::new();
        let mut virtual_ranges: Vec<(u32, u32, String)> = Vec::new();
        for index in 0..section_count {
            let at = section_table
                .checked_add(index.checked_mul(40).ok_or("section offset overflow")?)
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
                    return Err(format!(
                        "{} VirtualAddress is not SectionAlignment-aligned",
                        section.name
                    ));
                }
                let vend =
                    checked_u32_end(section.virtual_address, virtual_size, "section virtual")?;
                if section.virtual_address < size_headers || vend > size_image {
                    return Err(format!(
                        "{} virtual range overlaps headers or exceeds SizeOfImage",
                        section.name
                    ));
                }
                virtual_ranges.push((section.virtual_address, vend, section.name.clone()));
            }
            if section.raw_size > 0 {
                if section.raw_ptr == 0 || section.raw_ptr % file_alignment != 0 {
                    return Err(format!(
                        "{} PointerToRawData is not FileAlignment-aligned",
                        section.name
                    ));
                }
                if section_alignment < 0x1000 && section.raw_ptr != section.virtual_address {
                    return Err(format!(
                        "{} violates low-alignment raw/virtual address equality",
                        section.name
                    ));
                }
                if section.raw_size % file_alignment != 0 {
                    return Err(format!(
                        "{} SizeOfRawData is not FileAlignment-aligned",
                        section.name
                    ));
                }
                let rend = checked_u32_end(section.raw_ptr, section.raw_size, "section raw")?;
                if rend as u64 > bytes.len() as u64 || section.raw_ptr < size_headers {
                    return Err(format!(
                        "{} raw range overlaps headers or exceeds file",
                        section.name
                    ));
                }
                raw_ranges.push((section.raw_ptr, rend, section.name.clone()));
            }
            sections.push(section);
        }
        virtual_ranges.sort_by_key(|r| r.0);
        for pair in virtual_ranges.windows(2) {
            if pair[1].0 < pair[0].1 {
                return Err(format!(
                    "overlapping virtual sections {} and {}",
                    pair[0].2, pair[1].2
                ));
            }
        }
        raw_ranges.sort_by_key(|r| r.0);
        for pair in raw_ranges.windows(2) {
            if pair[1].0 < pair[0].1 {
                return Err(format!(
                    "overlapping raw sections {} and {}",
                    pair[0].2, pair[1].2
                ));
            }
        }
        let max_virtual_end = virtual_ranges
            .iter()
            .map(|r| r.1)
            .max()
            .unwrap_or(size_headers);
        let required_image = align_up(
            max_virtual_end.max(size_headers),
            section_alignment,
            "image",
        )?;
        if size_image < required_image {
            return Err(format!(
                "SizeOfImage {size_image:#x} is smaller than required {required_image:#x}"
            ));
        }
        if entry_rva != 0 && entry_rva >= size_image {
            return Err(format!(
                "entrypoint RVA {entry_rva:#x} is outside SizeOfImage"
            ));
        }

        let pe = Self {
            bytes,
            image_base,
            entry_rva,
            size_image,
            size_headers,
            stack_reserve,
            stack_commit,
            sections,
            directories,
        };
        pe.validate_directories()?;
        Ok(pe)
    }

    fn validate_directories(&self) -> Result<(), String> {
        for (index, &(address, size)) in self.directories.iter().enumerate() {
            if address == 0 && size == 0 {
                continue;
            }
            if address == 0 || size == 0 {
                return Err(format!(
                    "data directory {index} has inconsistent address/size"
                ));
            }
            if index == 4 {
                if address & 7 != 0 {
                    return Err("security directory file offset is not 8-byte aligned".into());
                }
                let start =
                    usize::try_from(address).map_err(|_| "security directory offset overflow")?;
                let length =
                    usize::try_from(size).map_err(|_| "security directory size overflow")?;
                slice_at(self.bytes, start, length, "security directory")?;
            } else {
                self.rva_range(address, size)?;
            }
        }
        Ok(())
    }

    pub(crate) fn dir(&self, index: usize) -> (u32, u32) {
        self.directories.get(index).copied().unwrap_or((0, 0))
    }

    pub(crate) fn rva_to_file(&self, address: Rva, length: u32) -> Result<FileOffset, String> {
        let rva = address.0;
        let end = checked_u32_end(rva, length, "RVA")?;
        if length == 0 {
            return Err("zero-length RVA translation is not a byte range".into());
        }
        if end <= self.size_headers {
            let start = usize::try_from(rva).map_err(|_| "header RVA does not fit host")?;
            slice_at(self.bytes, start, length as usize, "header RVA")?;
            return Ok(FileOffset(start));
        }
        let mut found = None;
        for section in &self.sections {
            let file_backed = section.virtual_size.min(section.raw_size);
            let section_end =
                checked_u32_end(section.virtual_address, file_backed, "file-backed section")?;
            if rva >= section.virtual_address && end <= section_end {
                if found.is_some() {
                    return Err(format!("ambiguous overlapping RVA {rva:#x}"));
                }
                let delta = rva - section.virtual_address;
                let offset = section
                    .raw_ptr
                    .checked_add(delta)
                    .ok_or("RVA-to-file offset overflow")?;
                let offset =
                    usize::try_from(offset).map_err(|_| "file offset does not fit host")?;
                slice_at(self.bytes, offset, length as usize, "RVA-backed file range")?;
                found = Some(FileOffset(offset));
            }
        }
        found.ok_or_else(|| format!("RVA range {rva:#x}..{end:#x} is unmapped, zero-fill, or crosses a section boundary"))
    }

    pub(crate) fn rva_range(&self, rva: u32, length: u32) -> Result<usize, String> {
        Ok(self.rva_to_file(Rva(rva), length)?.0)
    }

    pub(crate) fn rva_to_va(&self, rva: Rva) -> Result<Va, String> {
        self.image_base
            .checked_add(rva.0)
            .map(Va)
            .ok_or_else(|| format!("RVA {:#x} overflows the PE32 guest address space", rva.0))
    }

    fn rva_cstr(&self, rva: u32, max_len: u32, what: &str) -> Result<String, String> {
        let mut limit = max_len;
        if rva < self.size_headers {
            limit = limit.min(self.size_headers - rva);
        } else {
            let section = self
                .sections
                .iter()
                .find(|s| {
                    let backed = s.virtual_size.min(s.raw_size);
                    s.virtual_address <= rva
                        && s.virtual_address
                            .checked_add(backed)
                            .is_some_and(|end| rva < end)
                })
                .ok_or_else(|| format!("{what} RVA {rva:#x} is not file-backed"))?;
            let backed_end = checked_u32_end(
                section.virtual_address,
                section.virtual_size.min(section.raw_size),
                what,
            )?;
            limit = limit.min(backed_end - rva);
        }
        if limit == 0 {
            return Err(format!("empty {what} range"));
        }
        let offset = self.rva_range(rva, 1)?;
        cstr_bounded(self.bytes, offset, limit as usize, what)
    }

    pub(crate) fn imports(&self) -> Result<Vec<ImportDll>, String> {
        let (directory_rva, directory_size) = self.dir(1);
        if directory_rva == 0 && directory_size == 0 {
            return Ok(Vec::new());
        }
        if directory_size < 20 {
            return Err("import directory is smaller than one descriptor".into());
        }
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        // Real linkers (including Microsoft MFC42.DLL) sometimes report an
        // import directory size that includes trailing padding not divisible
        // by the 20-byte descriptor size. Walk only complete descriptors and
        // still require a null terminator within that bounded set.
        let descriptor_count = directory_size / 20;
        if descriptor_count > MAX_IMPORT_DESCRIPTORS {
            return Err("import descriptor count exceeds safety limit".into());
        }
        let mut imports = Vec::new();
        let mut total_symbols = 0usize;
        let mut terminated = false;
        for index in 0..descriptor_count {
            let delta = index
                .checked_mul(20)
                .ok_or("import descriptor offset overflow")?;
            let at = directory_offset
                .checked_add(delta as usize)
                .ok_or("import descriptor offset overflow")?;
            let descriptor = slice_at(self.bytes, at, 20, "import descriptor")?;
            let oft = u32le(descriptor, 0)?;
            let name_rva = u32le(descriptor, 12)?;
            let first_thunk = u32le(descriptor, 16)?;
            if descriptor.iter().all(|b| *b == 0) {
                terminated = true;
                break;
            }
            if name_rva == 0 || first_thunk == 0 {
                return Err(format!(
                    "import descriptor {index} has null name or FirstThunk"
                ));
            }
            let name = self.rva_cstr(name_rva, 4096, "import DLL name")?;
            let lookup_rva = if oft == 0 { first_thunk } else { oft };
            let mut symbols = Vec::new();
            let mut thunk_terminated = false;
            for thunk_index in 0..MAX_IMPORT_THUNKS {
                let offset = thunk_index
                    .checked_mul(4)
                    .ok_or("import thunk offset overflow")?;
                let lookup_slot = lookup_rva
                    .checked_add(offset)
                    .ok_or("import lookup RVA overflow")?;
                let lookup_file = self.rva_range(lookup_slot, 4)?;
                let value = u32le(self.bytes, lookup_file)?;
                let iat_slot = first_thunk.checked_add(offset).ok_or("IAT RVA overflow")?;
                self.rva_range(iat_slot, 4)?;
                if value == 0 {
                    thunk_terminated = true;
                    break;
                }
                if value & 0x8000_0000 != 0 {
                    if value & 0x7fff_0000 != 0 {
                        return Err(format!(
                            "import {name} thunk {thunk_index} has reserved ordinal bits set"
                        ));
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
            if !thunk_terminated {
                return Err(format!("unterminated import thunk table: {name}"));
            }
            total_symbols = total_symbols
                .checked_add(symbols.len())
                .ok_or("total import symbol count overflow")?;
            if total_symbols > MAX_IMPORT_SYMBOLS {
                return Err("total import symbol count exceeds safety limit".into());
            }
            imports.push(ImportDll {
                name,
                first_thunk_rva: first_thunk,
                symbols,
            });
        }
        if !terminated {
            return Err("import descriptor table has no terminator within directory size".into());
        }
        Ok(imports)
    }

    pub(crate) fn export_names(&self) -> Result<Vec<(String, u32)>, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 {
            return Ok(Vec::new());
        }
        if directory_size < 40 {
            return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into());
        }
        let directory_end = checked_u32_end(directory_rva, directory_size, "export directory")?;
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let base = u32le(header, 16)?;
        let function_count = u32le(header, 20)?;
        let name_count = u32le(header, 24)?;
        let functions_rva = u32le(header, 28)?;
        let names_rva = u32le(header, 32)?;
        let ordinals_rva = u32le(header, 36)?;
        if function_count > 1_000_000 || name_count > 1_000_000 {
            return Err("export table count exceeds safety limit".into());
        }
        if name_count == 0 {
            return Ok(Vec::new());
        }
        if functions_rva == 0 || names_rva == 0 || ordinals_rva == 0 {
            return Err("export table has a null RVA".into());
        }
        let function_bytes = function_count
            .checked_mul(4)
            .ok_or("export function table size overflow")?;
        let name_bytes = name_count
            .checked_mul(4)
            .ok_or("export name table size overflow")?;
        let ordinal_bytes = name_count
            .checked_mul(2)
            .ok_or("export ordinal table size overflow")?;
        let function_offset = self.rva_range(functions_rva, function_bytes)?;
        let name_offset = self.rva_range(names_rva, name_bytes)?;
        let ordinal_offset = self.rva_range(ordinals_rva, ordinal_bytes)?;
        let mut exports = Vec::new();
        for i in 0..name_count {
            let name_rva = u32le(self.bytes, name_offset + i as usize * 4)?;
            let name = self.rva_cstr(name_rva, 4096, "export name")?;
            let ordinal_index = u16le(self.bytes, ordinal_offset + i as usize * 2)? as u32;
            if ordinal_index >= function_count {
                return Err("export name ordinal index exceeds function table".into());
            }
            let function_rva = u32le(self.bytes, function_offset + ordinal_index as usize * 4)?;
            if function_rva != 0 && !(function_rva >= directory_rva && function_rva < directory_end)
            {
                let _ = base;
                exports.push((name, function_rva));
            }
        }
        Ok(exports)
    }

    pub(crate) fn export_ordinals(&self) -> Result<Vec<(u16, u32)>, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 {
            return Ok(Vec::new());
        }
        if directory_size < 40 {
            return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into());
        }
        let directory_end = checked_u32_end(directory_rva, directory_size, "export directory")?;
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let base = u32le(header, 16)?;
        let function_count = u32le(header, 20)?;
        let functions_rva = u32le(header, 28)?;
        if function_count > 65_536 || base > 65_535 || base.saturating_add(function_count) > 65_536
        {
            return Err("export ordinal range exceeds PE32 ordinal limits".into());
        }
        if function_count == 0 {
            return Ok(Vec::new());
        }
        if functions_rva == 0 {
            return Err("export function table has a null RVA".into());
        }
        let function_bytes = function_count
            .checked_mul(4)
            .ok_or("export function table size overflow")?;
        let function_offset = self.rva_range(functions_rva, function_bytes)?;
        let mut exports = Vec::new();
        for index in 0..function_count {
            let function_rva = u32le(self.bytes, function_offset + index as usize * 4)?;
            if function_rva == 0 || (function_rva >= directory_rva && function_rva < directory_end)
            {
                // Empty slots and forwarded exports are not direct guest VAs.
                continue;
            }
            if function_rva >= self.size_image {
                return Err(format!(
                    "ordinal {} export RVA {function_rva:#x} is outside SizeOfImage",
                    base + index
                ));
            }
            let ordinal = u16::try_from(base + index)
                .map_err(|_| "export ordinal does not fit PE32 import encoding")?;
            exports.push((ordinal, function_rva));
        }
        Ok(exports)
    }

    pub(crate) fn export_named_entries(&self) -> Result<Vec<(String, ExportEntry)>, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 {
            return Ok(Vec::new());
        }
        if directory_size < 40 {
            return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into());
        }
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let function_count = u32le(header, 20)?;
        let name_count = u32le(header, 24)?;
        let names_rva = u32le(header, 32)?;
        let ordinals_rva = u32le(header, 36)?;
        if function_count > 65_536 || name_count > 1_000_000 {
            return Err("export table count exceeds safety limit".into());
        }
        if name_count == 0 {
            return Ok(Vec::new());
        }
        if names_rva == 0 || ordinals_rva == 0 {
            return Err("export name or ordinal table has a null RVA".into());
        }
        let names_at = self.rva_range(
            names_rva,
            name_count
                .checked_mul(4)
                .ok_or("export name table size overflow")?,
        )?;
        let ordinals_at = self.rva_range(
            ordinals_rva,
            name_count
                .checked_mul(2)
                .ok_or("export ordinal table size overflow")?,
        )?;
        let mut entries = Vec::with_capacity(name_count as usize);
        for index in 0..name_count {
            let name_rva = u32le(self.bytes, names_at + index as usize * 4)?;
            let name = self.rva_cstr(name_rva, 4096, "export name")?;
            let ordinal_index = u32::from(u16le(self.bytes, ordinals_at + index as usize * 2)?);
            if ordinal_index >= function_count {
                return Err("export name ordinal index exceeds function table".into());
            }
            let base = u32le(header, 16)?;
            let ordinal = u16::try_from(
                base.checked_add(ordinal_index)
                    .ok_or("export ordinal overflow")?,
            )
            .map_err(|_| "export ordinal exceeds PE32 limit")?;
            entries.push((name, self.export_entry(ordinal)?));
        }
        Ok(entries)
    }

    pub(crate) fn export_all_ordinal_entries(&self) -> Result<Vec<(u16, ExportEntry)>, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 {
            return Ok(Vec::new());
        }
        if directory_size < 40 {
            return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into());
        }
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let base = u32le(header, 16)?;
        let count = u32le(header, 20)?;
        if count > 65_536 || base > 65_535 || base.saturating_add(count) > 65_536 {
            return Err("export ordinal range exceeds PE32 ordinal limits".into());
        }
        let mut entries = Vec::new();
        for index in 0..count {
            let ordinal = u16::try_from(base + index).map_err(|_| "export ordinal overflow")?;
            match self.export_entry(ordinal) {
                Ok(entry) => entries.push((ordinal, entry)),
                Err(error) if error.contains("is an empty export slot") => {}
                Err(error) => return Err(error),
            }
        }
        Ok(entries)
    }

    pub(crate) fn export_ordinal_key(ordinal: u16) -> String {
        format!("\0#{ordinal}")
    }

    pub(crate) fn export_entry(&self, ordinal: u16) -> Result<ExportEntry, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 {
            return Err("DLL has no export directory".into());
        }
        if directory_size < 40 {
            return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into());
        }
        let directory_end = checked_u32_end(directory_rva, directory_size, "export directory")?;
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let base = u32le(header, 16)?;
        let function_count = u32le(header, 20)?;
        let name_count = u32le(header, 24)?;
        let functions_rva = u32le(header, 28)?;
        let names_rva = u32le(header, 32)?;
        let ordinals_rva = u32le(header, 36)?;
        if function_count > 1_000_000 || name_count > 1_000_000 {
            return Err("export table count exceeds safety limit".into());
        }
        let function_bytes = function_count
            .checked_mul(4)
            .ok_or("export function table size overflow")?;
        let name_bytes = name_count
            .checked_mul(4)
            .ok_or("export name table size overflow")?;
        let ordinal_bytes = name_count
            .checked_mul(2)
            .ok_or("export ordinal table size overflow")?;
        if functions_rva == 0 || function_bytes == 0 {
            return Err("export function table is empty or has a null RVA".into());
        }
        if name_count > 0 && (names_rva == 0 || ordinals_rva == 0) {
            return Err("export name or ordinal table has a null RVA".into());
        }
        let function_offset = self.rva_range(functions_rva, function_bytes)?;
        let name_offset = if name_bytes == 0 {
            None
        } else {
            Some(self.rva_range(names_rva, name_bytes)?)
        };
        let ordinal_offset = if ordinal_bytes == 0 {
            None
        } else {
            Some(self.rva_range(ordinals_rva, ordinal_bytes)?)
        };
        let index = (ordinal as u32)
            .checked_sub(base)
            .ok_or_else(|| format!("ordinal {ordinal} below export base {base}"))?;
        if index >= function_count {
            return Err(format!("ordinal {ordinal} outside export range"));
        }
        let function_rva = u32le(self.bytes, function_offset + index as usize * 4)?;
        if function_rva == 0 {
            return Err(format!("ordinal {ordinal} is an empty export slot"));
        }
        if function_rva >= self.size_image {
            return Err(format!(
                "ordinal {ordinal} export RVA {function_rva:#x} is outside SizeOfImage"
            ));
        }
        if function_rva >= directory_rva && function_rva < directory_end {
            let remaining = directory_end - function_rva;
            return Ok(ExportEntry {
                rva: function_rva,
                resolution: ExportResolution::Forwarder(self.rva_cstr(
                    function_rva,
                    remaining,
                    "export forwarder",
                )?),
            });
        }
        if let (Some(names_at), Some(ordinals_at)) = (name_offset, ordinal_offset) {
            for i in 0..name_count {
                let name_rva = u32le(self.bytes, names_at + i as usize * 4)?;
                let name = self.rva_cstr(name_rva, 4096, "export name")?;
                let ordinal_index = u16le(self.bytes, ordinals_at + i as usize * 2)? as u32;
                if ordinal_index >= function_count {
                    return Err("export name ordinal index exceeds function table".into());
                }
                if ordinal_index == index {
                    return Ok(ExportEntry {
                        rva: function_rva,
                        resolution: ExportResolution::Named(name),
                    });
                }
            }
        }
        Ok(ExportEntry {
            rva: function_rva,
            resolution: ExportResolution::OrdinalOnly {
                ordinal,
                rva: function_rva,
            },
        })
    }

    pub(crate) fn export_named_entry(&self, wanted: &str) -> Result<ExportEntry, String> {
        let (directory_rva, directory_size) = self.dir(0);
        if directory_rva == 0 && directory_size == 0 {
            return Err("DLL has no export directory".into());
        }
        if directory_size < 40 {
            return Err("export directory is smaller than IMAGE_EXPORT_DIRECTORY".into());
        }
        let directory_offset = self.rva_range(directory_rva, directory_size)?;
        let header = slice_at(self.bytes, directory_offset, 40, "export directory header")?;
        let base = u32le(header, 16)?;
        let function_count = u32le(header, 20)?;
        let name_count = u32le(header, 24)?;
        let names_rva = u32le(header, 32)?;
        let ordinals_rva = u32le(header, 36)?;
        if function_count > 65_536 || name_count > 1_000_000 {
            return Err("export table count exceeds safety limit".into());
        }
        if name_count == 0 || names_rva == 0 || ordinals_rva == 0 {
            return Err(format!("DLL does not export {wanted}"));
        }
        let name_bytes = name_count
            .checked_mul(4)
            .ok_or("export name table size overflow")?;
        let ordinal_bytes = name_count
            .checked_mul(2)
            .ok_or("export ordinal table size overflow")?;
        let names_at = self.rva_range(names_rva, name_bytes)?;
        let ordinals_at = self.rva_range(ordinals_rva, ordinal_bytes)?;
        for index in 0..name_count {
            let name_rva = u32le(self.bytes, names_at + index as usize * 4)?;
            let name = self.rva_cstr(name_rva, 4096, "export name")?;
            if name != wanted {
                continue;
            }
            let ordinal_index = u32::from(u16le(self.bytes, ordinals_at + index as usize * 2)?);
            if ordinal_index >= function_count {
                return Err("export name ordinal index exceeds function table".into());
            }
            let ordinal = u16::try_from(
                base.checked_add(ordinal_index)
                    .ok_or("export ordinal overflow")?,
            )
            .map_err(|_| "export ordinal exceeds PE32 limit")?;
            return self.export_entry(ordinal);
        }
        Err(format!("DLL does not export {wanted}"))
    }

    pub(crate) fn export_ordinal(&self, ordinal: u16) -> Result<ExportResolution, String> {
        Ok(self.export_entry(ordinal)?.resolution)
    }
}

pub(crate) struct ExportEntry {
    pub(crate) rva: u32,
    pub(crate) resolution: ExportResolution,
}
#[derive(Debug)]
pub(crate) enum ExportResolution {
    Named(String),
    Forwarder(String),
    OrdinalOnly { ordinal: u16, rva: u32 },
}

#[cfg(test)]
mod export_key_tests {
    use super::{ExportResolution, Pe};

    fn put16(bytes: &mut [u8], offset: usize, value: u16) {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn export_fixture() -> Vec<u8> {
        let mut bytes = vec![0u8; 0x600];
        bytes[0..2].copy_from_slice(b"MZ");
        put32(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut bytes, 0x84, 0x014c);
        put16(&mut bytes, 0x86, 1);
        put16(&mut bytes, 0x94, 224);
        let opt = 0x98;
        put16(&mut bytes, opt, 0x010b);
        put32(&mut bytes, opt + 16, 0x1100);
        put32(&mut bytes, opt + 28, 0x0040_0000);
        put32(&mut bytes, opt + 32, 0x1000);
        put32(&mut bytes, opt + 36, 0x200);
        put32(&mut bytes, opt + 56, 0x2000);
        put32(&mut bytes, opt + 60, 0x200);
        put32(&mut bytes, opt + 92, 16);
        put32(&mut bytes, opt + 96, 0x1000);
        put32(&mut bytes, opt + 100, 0x100);
        let section = opt + 224;
        bytes[section..section + 8].copy_from_slice(b".rdata\0\0");
        put32(&mut bytes, section + 8, 0x400);
        put32(&mut bytes, section + 12, 0x1000);
        put32(&mut bytes, section + 16, 0x400);
        put32(&mut bytes, section + 20, 0x200);
        put32(&mut bytes, section + 36, 0x4000_0040);

        let file = |rva: usize| 0x200 + rva - 0x1000;
        let export = file(0x1000);
        put32(&mut bytes, export + 16, 1); // ordinal base
        put32(&mut bytes, export + 20, 2); // function count
        put32(&mut bytes, export + 24, 1); // named count
        put32(&mut bytes, export + 28, 0x1040);
        put32(&mut bytes, export + 32, 0x1048);
        put32(&mut bytes, export + 36, 0x104c);
        put32(&mut bytes, file(0x1040), 0x1100);
        put32(&mut bytes, file(0x1044), 0x1080);
        put32(&mut bytes, file(0x1048), 0x1050);
        put16(&mut bytes, file(0x104c), 1); // Alias is ordinal 2
        bytes[file(0x1050)..file(0x1056)].copy_from_slice(b"Alias\0");
        bytes[file(0x1080)..file(0x1080 + 12)].copy_from_slice(b"TARGET.Func\0");
        bytes
    }

    #[test]
    fn ordinal_export_key_is_nul_prefixed_and_stable() {
        assert_eq!(Pe::export_ordinal_key(1576), "\0#1576");
        assert_ne!(Pe::export_ordinal_key(1576), "#1576");
    }

    #[test]
    fn named_and_ordinal_export_enumeration_preserves_forwarders() {
        let bytes = export_fixture();
        let pe = Pe::parse(&bytes).unwrap();
        let named = pe.export_named_entries().unwrap();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].0, "Alias");
        assert!(matches!(
            &named[0].1.resolution,
            ExportResolution::Forwarder(value) if value == "TARGET.Func"
        ));
        let ordinals = pe.export_all_ordinal_entries().unwrap();
        assert_eq!(ordinals.len(), 2);
        assert!(matches!(
            &ordinals[1].1.resolution,
            ExportResolution::Forwarder(value) if value == "TARGET.Func"
        ));
    }

    #[test]
    fn named_export_lookup_returns_forwarder_entry() {
        let bytes = export_fixture();
        let pe = Pe::parse(&bytes).unwrap();
        let entry = pe.export_named_entry("Alias").unwrap();
        assert!(matches!(
            entry.resolution,
            ExportResolution::Forwarder(value) if value == "TARGET.Func"
        ));
        assert!(pe.export_named_entry("Missing").is_err());
    }
}
