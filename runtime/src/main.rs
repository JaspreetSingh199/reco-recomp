use std::{env, fs, path::Path, process};

#[derive(Debug)]
struct Section {
    name: String,
    virtual_size: u32,
    virtual_address: u32,
    raw_size: u32,
    raw_ptr: u32,
    characteristics: u32,
}

struct Pe<'a> {
    bytes: &'a [u8],
    image_base: u32,
    entry_rva: u32,
    size_image: u32,
    size_headers: u32,
    sections: Vec<Section>,
    import_rva: u32,
    import_size: u32,
    reloc_rva: u32,
    reloc_size: u32,
}

fn u16le(b: &[u8], o: usize) -> Result<u16, String> {
    let s = b.get(o..o + 2).ok_or_else(|| format!("truncated u16 at {o:#x}"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    let s = b.get(o..o + 4).ok_or_else(|| format!("truncated u32 at {o:#x}"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn c_string(b: &[u8], o: usize) -> Result<String, String> {
    let tail = b.get(o..).ok_or_else(|| format!("string offset out of range: {o:#x}"))?;
    let end = tail.iter().position(|&x| x == 0).ok_or("unterminated string")?;
    Ok(String::from_utf8_lossy(&tail[..end]).into_owned())
}

impl<'a> Pe<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.len() < 0x40 || &bytes[..2] != b"MZ" {
            return Err("missing DOS MZ header".into());
        }
        let pe = u32le(bytes, 0x3c)? as usize;
        if bytes.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err(format!("missing PE signature at {pe:#x}"));
        }
        let coff = pe + 4;
        let machine = u16le(bytes, coff)?;
        if machine != 0x14c {
            return Err(format!("unsupported machine {machine:#06x}; expected i386 (0x014c)"));
        }
        let section_count = u16le(bytes, coff + 2)? as usize;
        let opt_size = u16le(bytes, coff + 16)? as usize;
        let opt = coff + 20;
        if u16le(bytes, opt)? != 0x10b {
            return Err("expected PE32 optional-header magic 0x10b".into());
        }
        if opt_size < 96 {
            return Err("optional header too small".into());
        }
        let entry_rva = u32le(bytes, opt + 16)?;
        let image_base = u32le(bytes, opt + 28)?;
        let size_image = u32le(bytes, opt + 56)?;
        let size_headers = u32le(bytes, opt + 60)?;
        let num_dirs = u32le(bytes, opt + 92)? as usize;
        let dir = |index: usize| -> Result<(u32, u32), String> {
            if index >= num_dirs || opt_size < 96 + (index + 1) * 8 { return Ok((0, 0)); }
            Ok((u32le(bytes, opt + 96 + index * 8)?, u32le(bytes, opt + 100 + index * 8)?))
        };
        let (import_rva, import_size) = dir(1)?;
        let (reloc_rva, reloc_size) = dir(5)?;
        let section_table = opt + opt_size;
        let mut sections = Vec::new();
        for i in 0..section_count {
            let o = section_table + i * 40;
            let raw_name = bytes.get(o..o + 8).ok_or("truncated section table")?;
            let n = raw_name.iter().position(|&x| x == 0).unwrap_or(8);
            sections.push(Section {
                name: String::from_utf8_lossy(&raw_name[..n]).into_owned(),
                virtual_size: u32le(bytes, o + 8)?,
                virtual_address: u32le(bytes, o + 12)?,
                raw_size: u32le(bytes, o + 16)?,
                raw_ptr: u32le(bytes, o + 20)?,
                characteristics: u32le(bytes, o + 36)?,
            });
        }
        let image = Self { bytes, image_base, entry_rva, size_image, size_headers, sections,
            import_rva, import_size, reloc_rva, reloc_size };
        image.validate_sections()?;
        Ok(image)
    }

    fn validate_sections(&self) -> Result<(), String> {
        for s in &self.sections {
            let raw_end = (s.raw_ptr as usize).checked_add(s.raw_size as usize).ok_or("raw range overflow")?;
            if raw_end > self.bytes.len() {
                return Err(format!("section {} raw range exceeds file", s.name));
            }
            let virtual_end = s.virtual_address.checked_add(s.virtual_size.max(s.raw_size))
                .ok_or_else(|| format!("section {} virtual range overflow", s.name))?;
            if virtual_end > self.size_image {
                return Err(format!("section {} exceeds SizeOfImage", s.name));
            }
        }
        Ok(())
    }

    fn rva_to_offset(&self, rva: u32) -> Result<usize, String> {
        if rva < self.size_headers && (rva as usize) < self.bytes.len() {
            return Ok(rva as usize);
        }
        for s in &self.sections {
            let span = s.virtual_size.max(s.raw_size);
            if rva >= s.virtual_address && rva < s.virtual_address.saturating_add(span) {
                let delta = rva - s.virtual_address;
                if delta >= s.raw_size {
                    return Err(format!("RVA {rva:#x} is in zero-filled tail of {}", s.name));
                }
                let offset = s.raw_ptr.checked_add(delta).ok_or("RVA mapping overflow")? as usize;
                if offset >= self.bytes.len() { return Err("RVA maps outside file".into()); }
                return Ok(offset);
            }
        }
        Err(format!("RVA {rva:#x} is not backed by headers or section data"))
    }

    fn imports(&self) -> Result<Vec<(String, Vec<String>)>, String> {
        let mut out = Vec::new();
        if self.import_rva == 0 || self.import_size == 0 { return Ok(out); }
        let mut descriptor = self.rva_to_offset(self.import_rva)?;
        for _ in 0..4096 {
            let original = u32le(self.bytes, descriptor)?;
            let name_rva = u32le(self.bytes, descriptor + 12)?;
            let first = u32le(self.bytes, descriptor + 16)?;
            if original == 0 && name_rva == 0 && first == 0 { return Ok(out); }
            let dll = c_string(self.bytes, self.rva_to_offset(name_rva)?)?;
            let thunk_rva = if original != 0 { original } else { first };
            let mut symbols = Vec::new();
            let mut terminated = false;
            for n in 0..65536u32 {
                let rva = thunk_rva.checked_add(n.checked_mul(4).ok_or("thunk index overflow")?)
                    .ok_or("thunk RVA overflow")?;
                let value = u32le(self.bytes, self.rva_to_offset(rva)?)?;
                if value == 0 { terminated = true; break; }
                if value & 0x8000_0000 != 0 {
                    symbols.push(format!("#{}", value & 0xffff));
                } else {
                    let name_offset = self.rva_to_offset(value)?;
                    symbols.push(c_string(self.bytes, name_offset + 2)?);
                }
            }
            if !terminated { return Err(format!("unterminated thunk table for {dll}")); }
            out.push((dll, symbols));
            descriptor += 20;
        }
        Err("import descriptor table did not terminate".into())
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("usage: recoil-runtime <Recoil.exe> inspect-pe")?;
    if args.next().as_deref() != Some("inspect-pe") {
        return Err("usage: recoil-runtime <Recoil.exe> inspect-pe".into());
    }
    let bytes = fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let pe = Pe::parse(&bytes)?;
    let imports = pe.imports()?;

    println!("RECOIL RUNTIME / PE32 INSPECTION");
    println!("File: {}", Path::new(&path).display());
    println!("File size: {} bytes", bytes.len());
    println!("Architecture: x86 (IMAGE_FILE_MACHINE_I386)");
    println!("Image base: {:#010x}", pe.image_base);
    println!("Entry point: RVA {:#010x} (VA {:#010x})", pe.entry_rva, pe.image_base.wrapping_add(pe.entry_rva));
    println!("SizeOfImage: {:#010x}", pe.size_image);
    println!("SizeOfHeaders: {:#010x}", pe.size_headers);
    println!("\nSECTIONS");
    for s in &pe.sections {
        let exec = if s.characteristics & 0x2000_0000 != 0 { " executable" } else { "" };
        println!("  {:8} RVA={:#010x} virtual={:#010x} raw={:#010x}+{:#010x}{}",
            s.name, s.virtual_address, s.virtual_size, s.raw_ptr, s.raw_size, exec);
    }
    println!("\nIMPORTS ({} DLLs)", imports.len());
    let mut total = 0usize;
    for (dll, symbols) in &imports {
        total += symbols.len();
        println!("  {dll} ({} symbols)", symbols.len());
        for symbol in symbols { println!("    {symbol}"); }
    }
    println!("Total imported symbols: {total}");
    println!("\nRELOCATION DIRECTORY");
    if pe.reloc_rva == 0 || pe.reloc_size == 0 {
        println!("  absent — fixed-base policy until relocation behaviour is independently verified");
    } else {
        println!("  RVA={:#x}, size={:#x}", pe.reloc_rva, pe.reloc_size);
    }
    println!("\nBOOTSTRAP VERDICT");
    println!("  [OK] DOS + PE32/i386 headers parsed");
    println!("  [OK] section raw ranges validated");
    println!("  [OK] import descriptors and thunk names parsed");
    println!("  [NOT YET] guest memory mapping / x86 execution / Win32 API implementation");
    println!("  [NOT YET] DirectDraw + Direct3D compatibility layer");
    println!("  [NOT YET] D3D11 renderer");
    println!("\nRead-only inspection; the executable was not modified or run.");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        process::exit(2);
    }
}
