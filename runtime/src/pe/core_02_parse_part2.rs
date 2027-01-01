impl<'a> Pe<'a> {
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
