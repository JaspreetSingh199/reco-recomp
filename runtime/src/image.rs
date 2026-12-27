//! Minimal PE32 image mapper for the Recoil bootstrap MVP.
//!
//! Maps a validated file image into a flat guest virtual-address image at its
//! preferred base. `relocate_to` applies the supported PE32 base relocations
//! when a native module must move; this is still not a full OS loader: import
//! resolution, TLS, final page protections and general process execution remain
//! separate runtime responsibilities.

use super::Pe;

const MAX_IMAGE_SIZE: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct MappedSection {
    pub name: String,
    pub rva: u32,
    pub mapped_size: u32,
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
}

#[derive(Debug)]
pub struct MappedImage {
    pub preferred_base: u32,
    pub entry_rva: u32,
    pub entrypoint_va: u32,
    pub headers_size: u32,
    #[cfg(test)]
    pub bytes: Vec<u8>,
    #[cfg(not(test))]
    bytes: Vec<u8>,
    #[cfg(test)]
    pub sections: Vec<MappedSection>,
    #[cfg(not(test))]
    sections: Vec<MappedSection>,
    #[cfg(feature = "native-block-poc")]
    pub(crate) code_pages: CodePages,
    /// Additional independently mapped PE images (for example native PE32
    /// provider modules) share the same guest address space.
    pub modules: Vec<MappedImage>,
}

#[cfg(feature = "native-block-poc")]
#[derive(Debug, Default)]
pub(crate) struct CodePages {
    identity: u64,
    generations: Vec<u64>,
}

#[cfg(feature = "native-block-poc")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CodeStamp {
    owner: u64,
    index: usize,
    pub(crate) page: u32,
    generation: u64,
}

#[cfg(feature = "native-block-poc")]
impl CodePages {
    fn written(&mut self, range: &std::ops::Range<usize>) {
        if self.generations.is_empty() || range.is_empty() {
            return;
        }
        for stamp in &mut self.generations[range.start / 4096..=(range.end - 1) / 4096] {
            if *stamp != 0 {
                *stamp = stamp.saturating_add(1);
            }
        }
    }
}

impl MappedImage {
    pub(crate) fn from_raw(
        preferred_base: u32, entry_rva: u32, entrypoint_va: u32,
        headers_size: u32, bytes: Vec<u8>, sections: Vec<MappedSection>,
    ) -> Self {
        Self { preferred_base, entry_rva, entrypoint_va, headers_size, bytes, sections,
            modules: Vec::new(),
            #[cfg(feature = "native-block-poc")]
            code_pages: Default::default(),
        }
    }

    pub fn from_pe(pe: &Pe<'_>) -> Result<Self, String> {
        let image_size = usize::try_from(pe.size_image)
            .map_err(|_| "SizeOfImage does not fit host address space")?;
        let headers_size = usize::try_from(pe.size_headers)
            .map_err(|_| "SizeOfHeaders does not fit host address space")?;

        if image_size == 0 || image_size > MAX_IMAGE_SIZE {
            return Err(format!("unsupported SizeOfImage: {image_size:#x}"));
        }
        if headers_size == 0 || headers_size > image_size || headers_size > pe.bytes.len() {
            return Err(format!(
                "invalid SizeOfHeaders {headers_size:#x} for image/file size {image_size:#x}/{:#x}",
                pe.bytes.len()
            ));
        }

        let entry_end = pe
            .entry_rva
            .checked_add(1)
            .ok_or("entrypoint RVA overflow")?;
        if pe.entry_rva == 0 || entry_end > pe.size_image {
            return Err(format!(
                "entrypoint RVA {:#x} is outside image",
                pe.entry_rva
            ));
        }

        let mut bytes = vec![0u8; image_size];
        bytes[..headers_size].copy_from_slice(&pe.bytes[..headers_size]);

        let mut sections = Vec::with_capacity(pe.sections.len());
        for section in &pe.sections {
            // VirtualSize defines the section's in-memory extent. Raw data may
            // be larger because of file alignment; bytes beyond VirtualSize
            // are not part of the guest mapping.
            let mapped_size = section.virtual_size;
            let virtual_end = section
                .virtual_address
                .checked_add(mapped_size)
                .ok_or_else(|| format!("{} virtual range overflow", section.name))?;
            if virtual_end > pe.size_image {
                return Err(format!(
                    "{} virtual range ends at {virtual_end:#x}, beyond SizeOfImage {:#x}",
                    section.name, pe.size_image
                ));
            }

            let raw_start = usize::try_from(section.raw_ptr)
                .map_err(|_| format!("{} raw offset does not fit host", section.name))?;
            let raw_size = usize::try_from(section.raw_size)
                .map_err(|_| format!("{} raw size does not fit host", section.name))?;
            let raw_end = raw_start
                .checked_add(raw_size)
                .ok_or_else(|| format!("{} raw range overflow", section.name))?;
            if raw_end > pe.bytes.len() {
                return Err(format!("{} raw data exceeds file", section.name));
            }

            let virtual_start = section.virtual_address as usize;
            // Copy only the file-backed portion that belongs to the virtual
            // section. The destination was zero-initialized, so any remaining
            // virtual tail is the PE-required zero-fill region.
            let copy_size = section.virtual_size.min(section.raw_size) as usize;
            let virtual_raw_end = virtual_start
                .checked_add(copy_size)
                .ok_or_else(|| format!("{} mapped raw range overflow", section.name))?;
            if virtual_raw_end > bytes.len() {
                return Err(format!("{} mapped raw data exceeds image", section.name));
            }
            if copy_size > 0 {
                bytes[virtual_start..virtual_raw_end]
                    .copy_from_slice(&pe.bytes[raw_start..raw_start + copy_size]);
            }

            let flags = section.characteristics;
            sections.push(MappedSection {
                name: section.name.clone(),
                rva: section.virtual_address,
                mapped_size,
                readable: flags & 0x4000_0000 != 0,
                writable: flags & 0x8000_0000 != 0,
                executable: flags & 0x2000_0000 != 0,
            });
        }

        let entrypoint_va = pe
            .image_base
            .checked_add(pe.entry_rva)
            .ok_or("entrypoint virtual address overflow")?;

        Ok(Self::from_raw(pe.image_base, pe.entry_rva, entrypoint_va, pe.size_headers, bytes, sections))
    }
}

impl MappedImage {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn sections(&self) -> &[MappedSection] {
        &self.sections
    }

    #[cfg(feature = "native-block-poc")]
    pub(crate) fn track_code_page(&mut self, address: u32) -> Option<CodeStamp> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);

        // Only full primary-image pages in a single executable section.
        // Overlapping sections have byte-dependent permission precedence.
        if self.preferred_base & 4095 != 0 {
            return None;
        }
        let offset = address.checked_sub(self.preferred_base)? as usize & !4095;
        let end = offset + 4096;
        if end > self.bytes.len() {
            return None;
        }
        let mut overlaps = self.sections.iter().filter(|section| {
            let start = section.rva as usize;
            let end_section = start + section.mapped_size as usize;
            start < end && end_section > offset
        });
        let section = overlaps.next()?;
        if !section.executable || section.rva as usize > offset
            || (section.rva as usize + section.mapped_size as usize) < end
            || overlaps.next().is_some()
        {
            return None;
        }
        if self.code_pages.generations.is_empty() {
            self.code_pages.identity = NEXT.fetch_add(1, Ordering::Relaxed);
            self.code_pages.generations.resize(self.bytes.len().div_ceil(4096), 0);
        }
        let index = offset / 4096;
        let generation = &mut self.code_pages.generations[index];
        if *generation == 0 { *generation = 1; }
        if *generation == u64::MAX { return None; }
        Some(CodeStamp { owner: self.code_pages.identity, index, page: address & !4095, generation: *generation })
    }

    #[cfg(feature = "native-block-poc")]
    #[inline]
    fn code_page_current(&self, stamp: CodeStamp) -> bool {
        self.code_pages.identity == stamp.owner
            && stamp.page.checked_sub(self.preferred_base) == Some((stamp.index * 4096) as u32)
    }

    #[cfg(feature = "native-block-poc")]
    #[inline]
    pub(crate) fn code_stamp_current(&self, stamp: CodeStamp) -> bool {
        self.code_page_current(stamp)
            && self.code_pages.generations.get(stamp.index) == Some(&stamp.generation)
    }

    #[cfg(feature = "native-block-poc")]
    pub(crate) fn stamped_code(&self, stamp: CodeStamp, address: u32, length: usize) -> Option<&[u8]> {
        if !self.code_stamp_current(stamp) { return None; }
        self.tracked_page_bytes(stamp, address, length)
    }

    // Instruction fetch reads the current backing bytes directly. A write
    // stales decoded/native code, but it does not change the page's mapping.
    #[cfg(feature = "native-block-poc")]
    #[inline]
    pub(crate) fn tracked_page_bytes(&self, stamp: CodeStamp, address: u32, length: usize) -> Option<&[u8]> {
        let offset = address.wrapping_sub(stamp.page) as usize;
        let end = offset.checked_add(length)?;
        if end > 4096 || !self.code_page_current(stamp) { return None; }
        let base = stamp.index * 4096;
        self.bytes.get(base + offset..base + end)
    }

    fn own_end(&self) -> u64 {
        u64::from(self.preferred_base) + self.bytes.len() as u64
    }

    fn contains_address(&self, address: u32) -> bool {
        let address = u64::from(address);
        address >= u64::from(self.preferred_base) && address < self.own_end()
    }

    fn module_index_containing(&self, address: u32) -> Option<usize> {
        self.modules
            .iter()
            .position(|module| module.contains_address(address))
    }

    /// Rebase a PE32 image using its base-relocation directory.
    /// Only ABSOLUTE and HIGHLOW entries are accepted; unsupported relocation
    /// types fail closed instead of silently corrupting guest code.
    pub fn relocate_to(
        &mut self,
        new_base: u32,
        relocation_rva: u32,
        relocation_size: u32,
    ) -> Result<(), String> {
        let old_base = self.preferred_base;
        if new_base == old_base {
            return Ok(());
        }
        if relocation_rva == 0 || relocation_size == 0 {
            return Err(format!("image at {old_base:#010x} has no base relocations"));
        }
        new_base
            .checked_add(u32::try_from(self.bytes.len()).map_err(|_| "image too large to rebase")?)
            .ok_or("rebased image exceeds PE32 address space")?;
        let delta = new_base.wrapping_sub(old_base);
        let start = relocation_rva as usize;
        let end = start
            .checked_add(relocation_size as usize)
            .ok_or("relocation directory overflow")?;
        if end > self.bytes.len() {
            return Err("base relocation directory exceeds mapped image".into());
        }
        #[cfg(feature = "native-block-poc")]
        { self.code_pages = CodePages::default(); }
        let mut cursor = start;
        while cursor < end {
            if end - cursor < 8 {
                return Err("truncated base relocation block".into());
            }
            let page_rva = u32::from_le_bytes(self.bytes[cursor..cursor + 4].try_into().unwrap());
            let block_size =
                u32::from_le_bytes(self.bytes[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
            if block_size < 8
                || block_size % 2 != 0
                || cursor.checked_add(block_size).is_none_or(|v| v > end)
            {
                return Err("invalid base relocation block size".into());
            }
            let entries: Vec<u16> = self.bytes[cursor + 8..cursor + block_size]
                .chunks_exact(2)
                .map(|entry| u16::from_le_bytes([entry[0], entry[1]]))
                .collect();

            for raw in entries {
                let kind = raw >> 12;
                let offset = u32::from(raw & 0x0fff);
                match kind {
                    0 => {}
                    3 => {
                        let rva = page_rva
                            .checked_add(offset)
                            .ok_or("relocation RVA overflow")?;
                        let at = rva as usize;
                        let target = self
                            .bytes
                            .get_mut(at..at + 4)
                            .ok_or("HIGHLOW relocation target outside image")?;
                        let value =
                            u32::from_le_bytes(target.try_into().unwrap()).wrapping_add(delta);
                        target.copy_from_slice(&value.to_le_bytes());
                    }
                    other => {
                        return Err(format!(
                            "unsupported PE32 relocation type {other} at RVA {:#x}",
                            page_rva + offset
                        ))
                    }
                }
            }
            cursor += block_size;
        }
        self.preferred_base = new_base;
        self.entrypoint_va = new_base
            .checked_add(self.entry_rva)
            .ok_or("rebased entrypoint overflow")?;
        Ok(())
    }

    pub fn add_module(&mut self, module: MappedImage) -> Result<(), String> {
        if !module.modules.is_empty() {
            return Err("nested mapped modules are not supported".into());
        }
        let module_start = u64::from(module.preferred_base);
        let module_end = module_start + module.bytes.len() as u64;
        if module_start < module_end
            && module_start < self.own_end()
            && u64::from(self.preferred_base) < module_end
        {
            return Err(format!(
                "module base {:#010x} overlaps primary image",
                module.preferred_base
            ));
        }
        for existing in &self.modules {
            let existing_start = u64::from(existing.preferred_base);
            let existing_end = existing_start + existing.bytes.len() as u64;
            if module_start < existing_end && existing_start < module_end {
                return Err(format!(
                    "module base {:#010x} overlaps module at {:#010x}",
                    module.preferred_base, existing.preferred_base
                ));
            }
        }
        self.modules.push(module);
        Ok(())
    }

    fn checked_range(&self, address: u32, length: usize) -> Result<std::ops::Range<usize>, String> {
        let rva = address
            .checked_sub(self.preferred_base)
            .ok_or_else(|| format!("guest address {address:#010x} is below image base"))?;
        let start = usize::try_from(rva).map_err(|_| "guest RVA does not fit host")?;
        let end = start
            .checked_add(length)
            .ok_or("guest memory range overflow")?;
        if end > self.bytes.len() {
            return Err(format!(
                "guest range {address:#010x}+{length:#x} exceeds mapped image"
            ));
        }
        Ok(start..end)
    }

    fn section_for_range(&self, range: &std::ops::Range<usize>) -> Option<&MappedSection> {
        self.sections.iter().find(|section| {
            let start = section.rva as usize;
            let end = start.checked_add(section.mapped_size as usize);
            range.start >= start && end.is_some_and(|end| range.end <= end)
        })
    }

    /// Fetches instruction bytes only from a mapped executable section.
    pub fn read_executable_va(&self, address: u32, length: usize) -> Result<&[u8], String> {
        // Fetches are overwhelmingly one byte. Check the current section and
        // backing bytes directly so writes to executable memory remain visible.
        if length == 1 {
            if let Some(offset) = address.checked_sub(self.preferred_base).map(|v| v as usize) {
                if let Some(byte) = self.bytes.get(offset) {
                    if self.sections.iter().find(|section| {
                        let start = section.rva as usize;
                        start <= offset && offset - start < section.mapped_size as usize
                    }).is_some_and(|section| section.executable) {
                        return Ok(std::slice::from_ref(byte));
                    }
                }
            }
        }
        if !self.contains_address(address) {
            if let Some(index) = self.module_index_containing(address) {
                return self.modules[index].read_executable_va(address, length);
            }
        }
        let range = self.checked_range(address, length)?;
        let section = self.section_for_range(&range).ok_or_else(|| {
            format!("instruction fetch at {address:#010x} is not contained in one mapped section")
        })?;
        if !section.executable {
            return Err(format!(
                "instruction fetch denied by {} section permissions",
                section.name
            ));
        }
        Ok(&self.bytes[range])
    }

    pub fn read_va(&self, address: u32, length: usize) -> Result<&[u8], String> {
        if !self.contains_address(address) {
            if let Some(index) = self.module_index_containing(address) {
                return self.modules[index].read_va(address, length);
            }
        }
        let range = self.checked_range(address, length)?;
        let header_end = (self.headers_size as usize).min(self.bytes.len());
        if range.end <= header_end {
            return Ok(&self.bytes[range]);
        }
        let section = self.section_for_range(&range).ok_or_else(|| {
            format!("guest range at {address:#010x} is not contained in one mapped section")
        })?;
        if !section.readable {
            return Err(format!(
                "guest read denied by {} section permissions",
                section.name
            ));
        }
        Ok(&self.bytes[range])
    }

    pub fn validate_write_va(&self, address: u32, length: usize) -> Result<(), String> {
        if !self.contains_address(address) {
            if let Some(index) = self.module_index_containing(address) {
                return self.modules[index].validate_write_va(address, length);
            }
        }
        let range = self.checked_range(address, length)?;
        let section = self.section_for_range(&range).ok_or_else(|| {
            format!("guest write at {address:#010x} is not contained in one mapped section")
        })?;
        if !section.writable {
            return Err(format!(
                "guest write denied by {} section permissions",
                section.name
            ));
        }
        Ok(())
    }

    /// Validates a loader-owned fixup destination without applying final guest
    /// page permissions. PE import/relocation fixups happen before those
    /// protections are enforced; the destination must still be inside one
    /// mapped section and wholly inside the image.
    pub fn validate_loader_fixup_va(&self, address: u32, length: usize) -> Result<(), String> {
        if !self.contains_address(address) {
            if let Some(index) = self.module_index_containing(address) {
                return self.modules[index].validate_loader_fixup_va(address, length);
            }
        }
        let range = self.checked_range(address, length)?;
        self.section_for_range(&range).ok_or_else(|| {
            format!("loader fixup at {address:#010x} is not contained in one mapped section")
        })?;
        Ok(())
    }

    /// Writes a loader fixup while the image is in its loading phase. This is
    /// deliberately separate from write_va, which enforces final guest
    /// section permissions.
    pub fn write_loader_fixup_va(&mut self, address: u32, data: &[u8]) -> Result<(), String> {
        if !self.contains_address(address) {
            if let Some(index) = self.module_index_containing(address) {
                return self.modules[index].write_loader_fixup_va(address, data);
            }
        }
        self.validate_loader_fixup_va(address, data.len())?;
        let range = self.checked_range(address, data.len())?;
        #[cfg(feature = "native-block-poc")]
        self.code_pages.written(&range);
        self.bytes[range].copy_from_slice(data);
        Ok(())
    }

    pub fn write_va(&mut self, address: u32, data: &[u8]) -> Result<(), String> {
        if !self.contains_address(address) {
            if let Some(index) = self.module_index_containing(address) {
                return self.modules[index].write_va(address, data);
            }
        }
        self.validate_write_va(address, data.len())?;
        let range = self.checked_range(address, data.len())?;
        #[cfg(feature = "native-block-poc")]
        self.code_pages.written(&range);
        self.bytes[range].copy_from_slice(data);
        Ok(())
    }

    pub fn read_u32_va(&self, address: u32) -> Result<u32, String> {
        let bytes = self.read_va(address, 4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("four-byte read"),
        ))
    }

    pub fn write_u32_va(&mut self, address: u32, value: u32) -> Result<(), String> {
        self.write_va(address, &value.to_le_bytes())
    }

    pub fn write_loader_fixup_u32_va(&mut self, address: u32, value: u32) -> Result<(), String> {
        self.write_loader_fixup_va(address, &value.to_le_bytes())
    }
}

#[cfg(test)]
mod guest_memory_tests {
    use super::*;
    use crate::pe::Section;

    #[cfg(feature = "native-block-poc")]
    #[test]
    fn code_page_stamps_track_cross_page_loader_writes() {
        let mut map = MappedImage::from_raw(
            0x400000, 0, 0x400000, 0, vec![0; 0x3000],
            vec![MappedSection { name: ".text".into(), rva: 0, mapped_size: 0x3000,
                readable: true, writable: false, executable: true }],
        );
        let a = map.track_code_page(0x400000).unwrap();
        let b = map.track_code_page(0x401000).unwrap();
        let c = map.track_code_page(0x402000).unwrap();
        assert!(map.write_va(0x400fff, &[0x11, 0x22]).is_err());
        assert!(map.code_stamp_current(a));
        map.write_loader_fixup_va(0x400fff, &[0x11, 0x22]).unwrap();
        assert!(!map.code_stamp_current(a));
        assert!(!map.code_stamp_current(b));
        assert!(map.code_stamp_current(c));
        assert_eq!(map.tracked_page_bytes(a, 0x400fff, 1), Some(&[0x11][..]));
        let new = map.track_code_page(0x400000).unwrap();
        assert_eq!(map.stamped_code(new, 0x400fff, 1), Some(&[0x11][..]));
        assert!(map.stamped_code(new, 0x400fff, 2).is_none());
    }

    fn memory() -> MappedImage {
        MappedImage {
            preferred_base: 0x0040_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x0040_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            #[cfg(feature = "native-block-poc")]
            code_pages: Default::default(),
            bytes: vec![0; 0x3000],
            sections: vec![
                MappedSection {
                    name: ".data".into(),
                    rva: 0x1000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: true,
                    executable: false,
                },
                MappedSection {
                    name: ".text".into(),
                    rva: 0x2000,
                    mapped_size: 0x1000,
                    readable: true,
                    writable: false,
                    executable: true,
                },
            ],
        }
    }

    fn pe_with_section(virtual_size: u32, raw_size: u32) -> Pe<'static> {
        let mut file = vec![0u8; 0x400];
        for (index, byte) in file[0x200..0x200 + raw_size as usize]
            .iter_mut()
            .enumerate()
        {
            *byte = (index as u8).wrapping_add(1);
        }
        Pe {
            bytes: Box::leak(file.into_boxed_slice()),
            image_base: 0x0040_0000,
            entry_rva: 0x1000,
            size_image: 0x3000,
            size_headers: 0x200,
            stack_reserve: 0,
            stack_commit: 0,
            sections: vec![Section {
                name: ".data".into(),
                virtual_size,
                virtual_address: 0x1000,
                raw_size,
                raw_ptr: 0x200,
                characteristics: 0xc000_0040,
            }],
            directories: Vec::new(),
        }
    }

    #[test]
    fn maps_raw_data_and_zero_fills_virtual_tail_when_raw_is_smaller() {
        let pe = pe_with_section(0x100, 0x40);
        let mapped = MappedImage::from_pe(&pe).unwrap();
        assert_eq!(mapped.sections[0].mapped_size, 0x100);
        assert_eq!(
            &mapped.bytes[0x1000..0x1040],
            &(1u8..=0x40).collect::<Vec<_>>()
        );
        assert!(mapped.bytes[0x1040..0x1100].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn maps_exact_virtual_extent_when_raw_and_virtual_sizes_match() {
        let pe = pe_with_section(0x40, 0x40);
        let mapped = MappedImage::from_pe(&pe).unwrap();
        assert_eq!(mapped.sections[0].mapped_size, 0x40);
        assert_eq!(
            &mapped.bytes[0x1000..0x1040],
            &(1u8..=0x40).collect::<Vec<_>>()
        );
    }

    #[test]
    fn does_not_map_raw_file_padding_beyond_virtual_extent() {
        let pe = pe_with_section(0x40, 0x100);
        let mapped = MappedImage::from_pe(&pe).unwrap();
        assert_eq!(mapped.sections[0].mapped_size, 0x40);
        assert_eq!(
            &mapped.bytes[0x1000..0x1040],
            &(1u8..=0x40).collect::<Vec<_>>()
        );
        assert!(mapped.read_va(0x0040_1040, 1).is_err());
    }

    #[test]
    fn added_native_module_participates_in_checked_guest_memory() {
        let mut primary = memory();
        let mut module_bytes = vec![0; 0x2000];
        module_bytes[0x1000..0x1002].copy_from_slice(&[0xc3, 0x90]);
        let module = MappedImage {
            preferred_base: 0x5f40_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x5f40_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            #[cfg(feature = "native-block-poc")]
            code_pages: Default::default(),
            bytes: module_bytes,
            sections: vec![MappedSection {
                name: ".text".into(),
                rva: 0x1000,
                mapped_size: 0x1000,
                readable: true,
                writable: false,
                executable: true,
            }],
        };
        primary.add_module(module).unwrap();
        assert_eq!(primary.read_executable_va(0x5f40_1000, 1).unwrap(), &[0xc3]);
        assert!(primary.write_va(0x5f40_1000, &[0x90]).is_err());
        let overlap = MappedImage {
            preferred_base: 0x5f40_0000,
            entry_rva: 0x1000,
            entrypoint_va: 0x5f40_1000,
            headers_size: 0x400,
            modules: Vec::new(),
            #[cfg(feature = "native-block-poc")]
            code_pages: Default::default(),
            bytes: vec![0; 0x1000],
            sections: Vec::new(),
        };
        assert!(primary.add_module(overlap).is_err());
    }

    #[test]
    fn guest_virtual_address_reads_and_writes_are_checked() {
        let mut mapped = memory();
        mapped.write_u32_va(0x0040_1000, 0x1234_5678).unwrap();
        assert_eq!(mapped.read_u32_va(0x0040_1000).unwrap(), 0x1234_5678);
        assert!(mapped.read_u32_va(0x003f_ffff).is_err());
        assert!(mapped.read_u32_va(0x0040_3000).is_err());
    }

    #[test]
    fn guest_writes_obey_section_permissions() {
        let mut mapped = memory();
        assert!(mapped.write_u32_va(0x0040_2000, 0xdead_beef).is_err());
        assert_eq!(mapped.read_u32_va(0x0040_2000).unwrap(), 0);
    }

    #[test]
    fn loader_fixups_can_write_read_only_sections_without_changing_final_permissions() {
        let mut mapped = memory();
        assert!(mapped.write_u32_va(0x0040_2000, 0xdead_beef).is_err());
        mapped
            .write_loader_fixup_u32_va(0x0040_2000, 0x1234_5678)
            .unwrap();
        assert_eq!(mapped.read_u32_va(0x0040_2000).unwrap(), 0x1234_5678);
        assert!(!mapped.sections[1].writable);
        assert!(mapped.write_u32_va(0x0040_2000, 0xdead_beef).is_err());
    }

    #[test]
    fn guest_access_cannot_cross_section_boundaries() {
        let mapped = memory();
        assert!(mapped.read_va(0x0040_1ffe, 4).is_err());
    }
}
