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
enum Symbol {
    Name(String),
    Ordinal(u16),
}
#[derive(Debug, Clone)]
struct ImportDll {
    name: String,
    first_thunk_rva: u32,
    symbols: Vec<Symbol>,
}
struct Pe<'a> {
    bytes: &'a [u8],
    image_base: u32,
    entry_rva: u32,
    size_image: u32,
    size_headers: u32,
    sections: Vec<Section>,
    directories: Vec<(u32, u32)>,
}

fn u16le(b: &[u8], o: usize) -> Result<u16, String> {
    let s = b
        .get(o..o + 2)
        .ok_or_else(|| format!("truncated u16 at {o:#x}"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    let s = b
        .get(o..o + 4)
        .ok_or_else(|| format!("truncated u32 at {o:#x}"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn cstr(b: &[u8], o: usize) -> Result<String, String> {
    let t = b.get(o..).ok_or("string offset out of range")?;
    let e = t
        .iter()
        .position(|&x| x == 0)
        .ok_or("unterminated string")?;
    Ok(String::from_utf8_lossy(&t[..e]).into_owned())
}
impl<'a> Pe<'a> {
    fn parse(b: &'a [u8]) -> Result<Self, String> {
        if b.len() < 0x40 || &b[..2] != b"MZ" {
            return Err("missing DOS MZ header".into());
        }
        let pe = u32le(b, 0x3c)? as usize;
        if b.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err("missing PE signature".into());
        }
        let c = pe + 4;
        let machine = u16le(b, c)?;
        if machine != 0x14c {
            return Err(format!("expected i386 PE, got {machine:#x}"));
        }
        let n = u16le(b, c + 2)? as usize;
        let os = u16le(b, c + 16)? as usize;
        let o = c + 20;
        if u16le(b, o)? != 0x10b || os < 96 {
            return Err("expected valid PE32 optional header".into());
        }
        let image_base = u32le(b, o + 28)?;
        let entry_rva = u32le(b, o + 16)?;
        let size_image = u32le(b, o + 56)?;
        let size_headers = u32le(b, o + 60)?;
        let nd = u32le(b, o + 92)? as usize;
        let count = nd.min(16).min(os.saturating_sub(96) / 8);
        let mut directories = Vec::new();
        for i in 0..count {
            directories.push((u32le(b, o + 96 + i * 8)?, u32le(b, o + 100 + i * 8)?))
        }
        let mut sections = Vec::new();
        let st = o + os;
        for i in 0..n {
            let x = st + i * 40;
            let nm = b.get(x..x + 8).ok_or("truncated section table")?;
            let z = nm.iter().position(|&v| v == 0).unwrap_or(8);
            sections.push(Section {
                name: String::from_utf8_lossy(&nm[..z]).into_owned(),
                virtual_size: u32le(b, x + 8)?,
                virtual_address: u32le(b, x + 12)?,
                raw_size: u32le(b, x + 16)?,
                raw_ptr: u32le(b, x + 20)?,
                characteristics: u32le(b, x + 36)?,
            });
        }
        let p = Self {
            bytes: b,
            image_base,
            entry_rva,
            size_image,
            size_headers,
            sections,
            directories,
        };
        p.validate()?;
        Ok(p)
    }
    fn validate(&self) -> Result<(), String> {
        for s in &self.sections {
            let end = (s.raw_ptr as usize)
                .checked_add(s.raw_size as usize)
                .ok_or("section range overflow")?;
            if end > self.bytes.len() {
                return Err(format!("{} raw range exceeds file", s.name));
            }
            let ve = s
                .virtual_address
                .checked_add(s.virtual_size.max(s.raw_size))
                .ok_or("virtual range overflow")?;
            if ve > self.size_image {
                return Err(format!("{} exceeds SizeOfImage", s.name));
            }
        }
        Ok(())
    }
    fn dir(&self, i: usize) -> (u32, u32) {
        self.directories.get(i).copied().unwrap_or((0, 0))
    }
    fn rva(&self, r: u32) -> Result<usize, String> {
        if r < self.size_headers && (r as usize) < self.bytes.len() {
            return Ok(r as usize);
        }
        for s in &self.sections {
            let span = s.virtual_size.max(s.raw_size);
            if r >= s.virtual_address && r < s.virtual_address.saturating_add(span) {
                let d = r - s.virtual_address;
                if d >= s.raw_size {
                    return Err(format!("RVA {r:#x} is zero-fill in {}", s.name));
                }
                let x = s.raw_ptr.checked_add(d).ok_or("RVA overflow")? as usize;
                if x >= self.bytes.len() {
                    return Err("RVA outside file".into());
                }
                return Ok(x);
            }
        }
        Err(format!("unmapped RVA {r:#x}"))
    }
    fn imports(&self) -> Result<Vec<ImportDll>, String> {
        let (rva, size) = self.dir(1);
        let mut out = Vec::new();
        if rva == 0 || size == 0 {
            return Ok(out);
        }
        let mut d = self.rva(rva)?;
        for _ in 0..4096 {
            let oft = u32le(self.bytes, d)?;
            let nr = u32le(self.bytes, d + 12)?;
            let ft = u32le(self.bytes, d + 16)?;
            if oft == 0 && nr == 0 && ft == 0 {
                return Ok(out);
            }
            let name = cstr(self.bytes, self.rva(nr)?)?;
            let tr = if oft != 0 { oft } else { ft };
            let mut symbols = Vec::new();
            let mut ended = false;
            for i in 0..65536u32 {
                let rr = tr
                    .checked_add(i.checked_mul(4).ok_or("thunk overflow")?)
                    .ok_or("thunk RVA overflow")?;
                let v = u32le(self.bytes, self.rva(rr)?)?;
                if v == 0 {
                    ended = true;
                    break;
                }
                if v & 0x80000000 != 0 {
                    symbols.push(Symbol::Ordinal((v & 0xffff) as u16))
                } else {
                    let no = self.rva(v)?;
                    symbols.push(Symbol::Name(cstr(self.bytes, no + 2)?))
                }
            }
            if !ended {
                return Err(format!("unterminated import thunk table: {name}"));
            }
            out.push(ImportDll { name, first_thunk_rva: ft, symbols });
            d += 20;
        }
        Err("import descriptor table did not terminate".into())
    }
    fn export_ordinal(&self, ordinal: u16) -> Result<ExportResolution, String> {
        let (rva, size) = self.dir(0);
        if rva == 0 || size == 0 {
            return Err("DLL has no export directory".into());
        }
        let o = self.rva(rva)?;
        let base = u32le(self.bytes, o + 16)?;
        let nf = u32le(self.bytes, o + 20)?;
        let nn = u32le(self.bytes, o + 24)?;
        let funcs = u32le(self.bytes, o + 28)?;
        let names = u32le(self.bytes, o + 32)?;
        let ords = u32le(self.bytes, o + 36)?;
        let idx = (ordinal as u32)
            .checked_sub(base)
            .ok_or_else(|| format!("ordinal {ordinal} below export base {base}"))?;
        if idx >= nf {
            return Err(format!(
                "ordinal {ordinal} outside export range base={base} functions={nf}"
            ));
        }
        let fr = u32le(self.bytes, self.rva(funcs)? + (idx as usize) * 4)?;
        if fr == 0 {
            return Err(format!("ordinal {ordinal} is an empty export slot"));
        }
        let end = rva.saturating_add(size);
        if fr >= rva && fr < end {
            return Ok(ExportResolution::Forwarder(cstr(
                self.bytes,
                self.rva(fr)?,
            )?));
        }
        for i in 0..nn {
            let nr = u32le(self.bytes, self.rva(names)? + (i as usize) * 4)?;
            let oi = u16le(self.bytes, self.rva(ords)? + (i as usize) * 2)? as u32;
            if oi == idx {
                return Ok(ExportResolution::Named(cstr(self.bytes, self.rva(nr)?)?));
            }
        }
        Ok(ExportResolution::OrdinalOnly { ordinal, rva: fr })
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
