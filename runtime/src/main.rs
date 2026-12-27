mod compat;
mod cpu;
#[cfg(feature = "d3d2-prototype")]
mod d3d2;
#[cfg(feature = "d3d2-gpu-test")]
mod hw_profile;
#[cfg(not(feature = "discovery-dispatch"))]
mod dispatch;
#[cfg(feature = "discovery-dispatch")]
#[path = "dispatch_discovery.rs"]
mod dispatch;
mod iat;
mod image;
mod native_image;
#[cfg(feature = "discovery-dispatch")]
mod native_memory;
#[cfg(feature = "interactive")]
mod live;
mod paging;
mod pe;
mod task;

// Compile the isolated provider experiment only in test builds. The retail
// executable never links or executes this shadow module.
#[cfg(all(test, not(feature = "discovery-dispatch")))]
#[path = "dispatch_discovery.rs"]
mod dispatch_discovery;
#[cfg(all(test, feature = "discovery-dispatch"))]
use crate::dispatch as dispatch_discovery;

use compat::{ExportBinding, ImportRegistry, ImportSymbol, ProviderKind, ResolveError};
use image::MappedImage;
use pe::{ExportResolution, Pe, Symbol};
#[cfg(test)]
use pe::{FileOffset, Rva, Va};
use std::{collections::BTreeMap, env, fs, path::Path};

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
    let first = a.next().ok_or(
        "usage: recoil-runtime <analyze|map-pe|plan-iat|bind-iat|boot-probe|play|diff-run> <exe>",
    )?;
    #[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
    if first == "native-map" {
        return native_memory::inspect_rn32(&a.collect::<Vec<_>>());
    }
    #[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
    if first == "native-bind-live" {
        return native_image::native_bind_live(&a.collect::<Vec<_>>());
    }
    if first == "native-dependencies" {
        let paths: Vec<String> = a.collect();
        if paths.is_empty() { return Err("native-dependencies requires local PE paths".into()); }
        return native_image::dependency_inventory(&paths);
    }
    if first == "native-bind" {
        let game = a.next().ok_or("native-bind requires input PE")?;
        let output = a.next().ok_or("native-bind requires output RN32")?;
        let paths: Vec<String> = a.collect();
        return native_image::bind(&game, &output, &paths);
    }
    if first == "native-dll-audit" {
        let game = a.next().ok_or("native-dll-audit requires a PE32 path")?;
        let paths: Vec<String> = a.collect();
        return native_image::audit(&game, &paths);
    }
    if first == "native-inspect" {
        let path = a.next().ok_or("native-inspect requires a PE32 path")?;
        let output = a.next();
        if a.next().is_some() { return Err("unexpected native-inspect argument".into()); }
        return native_image::inspect(&path, output.as_deref());
    }
    let path = if matches!(first.as_str(), "boot-probe" | "play") {
        let play = first == "play";
        if play && !cfg!(feature = "interactive") {
            return Err("play requires the runtime interactive feature".into());
        }
        let pe_path = a.next().ok_or(
            "usage: recoil-runtime boot-probe <exe> [--max-steps N] [--guest-path WINDOWS_PATH]",
        )?;
        let mut max_steps = if play { usize::MAX } else { 64 };
        let mut fullscreen = false;
        let mut guest_module_path: Option<String> = None;
        let mut native_modules = Vec::new();
        while let Some(arg) = a.next() {
            match arg.as_str() {
                "--fullscreen" if play => fullscreen = true,
                "--max-steps" if !play => {
                    max_steps = a
                        .next()
                        .ok_or("--max-steps requires a number")?
                        .parse()
                        .map_err(|_| "--max-steps must be a positive integer")?;
                    if max_steps == 0 {
                        return Err("--max-steps must be greater than zero".into());
                    }
                }
                "--guest-path" => {
                    let value = a.next().ok_or("--guest-path requires a Windows path")?;
                    if value.is_empty() {
                        return Err("--guest-path must not be empty".into());
                    }
                    guest_module_path = Some(value);
                }
                "--module" => {
                    let value = a.next().ok_or("--module requires DLL=path")?;
                    let (name, path) =
                        value.split_once('=').ok_or("--module syntax is DLL=path")?;
                    if name.is_empty() || path.is_empty() {
                        return Err("--module requires non-empty DLL and path".into());
                    }
                    native_modules.push((name.to_owned(), path.to_owned()));
                }
                _ => return Err(format!("unknown boot-probe argument: {arg}")),
            }
        }
        cpu::probe_file(
            &pe_path,
            max_steps,
            &native_modules,
            guest_module_path.as_deref(),
            play.then_some(fullscreen),
        )?;
        return Ok(());
    } else if first == "diff-run" {
        let vector_path = a
            .next()
            .ok_or("usage: recoil-runtime diff-run <reference-vectors.tsv>")?;
        if a.next().is_some() {
            return Err("usage: recoil-runtime diff-run <reference-vectors.tsv>".into());
        }
        let (passed, failed) = cpu::run_differential_vectors(&vector_path)?;
        println!("RECOIL CPU REFERENCE VECTORS");
        println!("Vector file: {}", Path::new(&vector_path).display());
        println!("Passed: {passed}");
        println!("Failed: {failed}");
        if failed != 0 {
            return Err("one or more pinned CPU reference vectors failed".into());
        }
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
                println!(
                    "BLOCKED {}!{} at VA {:#010x} (RVA {:#010x}): {}",
                    entry.module, entry.symbol, entry.slot_va, entry.slot_rva, reason
                );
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
                println!(
                    "IAT transaction committed: {} slots written.",
                    result.slots_written
                );
            }
            Err(error) => {
                println!("IAT transaction BLOCKED: {error}");
                println!("No guest IAT writes were committed.");
            }
        }
        return Ok(());
    } else if first == "map-pe" {
        let pe_path = a
            .next()
            .ok_or("usage: recoil-runtime map-pe <exe> [--dump path]")?;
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
        println!("Mapped image size: {:#x} bytes", mapped.bytes().len());
        println!(
            "Entrypoint: RVA {:#010x} -> VA {:#010x}",
            mapped.entry_rva, mapped.entrypoint_va
        );
        println!("Sections:");
        for section in mapped.sections() {
            println!(
                "  {:8} RVA {:#010x} size {:#010x} R={} W={} X={}",
                section.name,
                section.rva,
                section.mapped_size,
                section.readable as u8,
                section.writable as u8,
                section.executable as u8
            );
        }
        if let Some(output) = dump_path {
            fs::write(&output, mapped.bytes())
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
        assert_eq!(
            pe.rva_to_file(Rva(0x1000), 0x200).unwrap(),
            FileOffset(0x200)
        );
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
        let second = 0x98 + 224 + 40;
        b[second..second + 5].copy_from_slice(b".data");
        put32(&mut b, second + 8, 0x100);
        put32(&mut b, second + 12, 0x1000);
        put32(&mut b, second + 16, 0x200);
        put32(&mut b, second + 20, 0x400);
        put32(&mut b, second + 36, 0xc000_0040);
        assert!(Pe::parse(&b)
            .err()
            .unwrap()
            .contains("overlapping virtual sections"));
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
        assert!(Pe::parse(&b)
            .unwrap()
            .imports()
            .unwrap_err()
            .contains("no terminator"));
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
        assert!(
            matches!(pe.export_ordinal(1).unwrap(), ExportResolution::Named(name) if name == "Func")
        );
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
        assert!(
            matches!(pe.export_ordinal(1).unwrap(), ExportResolution::Forwarder(value) if value == "X.Func")
        );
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
        // Fill the rest of the file-backed section so no implicit zero byte terminates the name.
        b[0x230..0x400].fill(b'X');
        let pe = Pe::parse(&b).unwrap();
        assert!(pe
            .imports()
            .unwrap_err()
            .contains("unterminated import DLL name"));
    }
}
