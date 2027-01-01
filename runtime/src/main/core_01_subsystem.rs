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
        "usage: recoil-runtime <analyze|map-pe|plan-iat|bind-iat|native-bind-live> <exe>",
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
    let path = if matches!(first.as_str(), "boot-probe" | "play" | "diff-run") {
        return Err("Interpreter retired on work/native-x86; use runtime/tools/play_recoil.fish or work/discovery-shadow for interpreter research".into());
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

