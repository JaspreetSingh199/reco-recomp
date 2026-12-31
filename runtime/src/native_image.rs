//! Standalone native loader preflight. No executable mappings or guest calls yet.
use crate::{image::MappedImage, pe::Pe};

const PAGE: usize = 4096;
const R: u8 = 1;
const W: u8 = 2;
const X: u8 = 4;

fn mark(pages: &mut [u8], start: usize, len: usize, flags: u8) -> Result<(), String> {
    if len == 0 { return Ok(()); }
    let end = start.checked_add(len).ok_or("page extent overflow")?;
    let last = (end - 1) / PAGE;
    let range = pages.get_mut(start / PAGE..=last).ok_or("page extent outside image")?;
    for page in range { *page |= flags; }
    Ok(())
}

fn plan(image: &MappedImage) -> Result<Vec<u8>, String> {
    let mut pages = vec![0; image.bytes().len().div_ceil(PAGE)];
    mark(&mut pages, 0, image.headers_size as usize, R)?;
    for section in image.sections() {
        let flags = (if section.readable { R } else { 0 })
            | (if section.writable { W } else { 0 })
            | (if section.executable { X } else { 0 });
        mark(&mut pages, section.rva as usize, section.mapped_size as usize, flags)?;
    }
    if pages.iter().any(|p| p & (W | X) == (W | X)) {
        return Err("native mapping would require writable executable pages".into());
    }
    if image.entry_rva!=0 && !pages.get(image.entry_rva as usize / PAGE).is_some_and(|p| p & X != 0) {
        return Err("native entry page is not executable".into());
    }
    Ok(pages)
}

pub(crate) fn inspect(path: &str, output: Option<&str>) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let pe = Pe::parse(&bytes)?;
    let image = MappedImage::from_pe(&pe)?;
    let pages = plan(&image)?;
    println!("NATIVE_IMAGE base={:#010x} entry={:#010x} bytes={} pages={}",
        image.preferred_base, image.entrypoint_va, image.bytes().len(), pages.len());
    for (i, flags) in pages.iter().enumerate() {
        if i == 0 || pages[i-1] != *flags {
            println!("NATIVE_PAGE_RUN rva={:#010x} protection={}{}{}", i*PAGE,
                if flags & R != 0 {'r'} else {'-'},
                if flags & W != 0 {'w'} else {'-'},
                if flags & X != 0 {'x'} else {'-'});
        }
    }
    for (index, (rva, size)) in pe.directories.iter().enumerate() {
        if *size != 0 { println!("NATIVE_DIRECTORY index={index} rva={rva:#x} size={size:#x}"); }
    }
    let imports = pe.imports()?;
    let mut count = 0usize;
    let mut seen = std::collections::BTreeSet::new();
    let mut modules = std::collections::BTreeMap::new();
    for dll in &imports {
        for (index, symbol) in dll.symbols.iter().enumerate() {
            let offset = u32::try_from(index).map_err(|_| "import index overflow")?
                .checked_mul(4).ok_or("import offset overflow")?;
            let rva = dll.first_thunk_rva.checked_add(offset).ok_or("IAT RVA overflow")?;
            let end = rva.checked_add(4).ok_or("IAT extent overflow")?;
            if end as usize > image.bytes().len() || rva % 4 != 0 {
                return Err(format!("invalid native IAT slot {rva:#x}"));
            }
            if !seen.insert(rva) { return Err(format!("duplicate IAT slot {rva:#x}")); }
            *modules.entry(dll.name.to_ascii_lowercase()).or_insert(0usize) += 1;
            let va = image.preferred_base.checked_add(rva).ok_or("IAT VA overflow")?;
            println!("NATIVE_IMPORT va={va:#010x} dll={:?} symbol={symbol:?}", dll.name);
            count += 1;
        }
    }
    for (module, slots) in modules {
        println!("NATIVE_IMPORT_MODULE dll={module} slots={slots}");
    }
    println!("NATIVE_IMPORTS modules={} slots={count}", imports.len());
    if let Some(output) = output {
        export_image(&image, &pages, output)?;
    }
    Ok(())
}

#[cfg(any(test, all(target_os="linux", target_arch="x86", feature="discovery-dispatch")))]
fn native_export_is_direct(entry: &crate::pe::ExportEntry, size: u32) -> bool {
    entry.rva != 0 && entry.rva < size
        && !matches!(&entry.resolution, crate::pe::ExportResolution::Forwarder(_))
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_export_registration_rejects_forwarders_and_invalid_rvas() {
        use crate::pe::{ExportEntry, ExportResolution};
        let named = ExportEntry { rva: 0x1000, resolution: ExportResolution::Named("Func".into()) };
        let ordinal = ExportEntry { rva: 0x1000, resolution: ExportResolution::OrdinalOnly { ordinal: 7, rva: 0x1000 } };
        let forwarded = ExportEntry { rva: 0x1000, resolution: ExportResolution::Forwarder("OTHER.Func".into()) };
        assert!(native_export_is_direct(&named, 0x2000));
        assert!(native_export_is_direct(&ordinal, 0x2000));
        assert!(!native_export_is_direct(&forwarded, 0x2000));
        assert!(!native_export_is_direct(&named, 0x1000));
        assert!(!native_export_is_direct(&ExportEntry { rva: 0, ..named }, 0x2000));
    }

    use super::*;
    #[test]
    fn native_page_plan_merges_shared_pages_and_rejects_out_of_range() {
        let mut pages = [0; 2];
        mark(&mut pages, 0, 4097, R).unwrap();
        mark(&mut pages, 4096, 1, X).unwrap();
        assert_eq!(pages, [R, R | X]);
        assert!(mark(&mut pages, 8191, 2, W).is_err());
        assert_eq!(pages, [R, R | X]);
    }
}

/** Audit direct imports against explicitly supplied local PE DLLs. */
pub(crate) fn audit(game: &str, paths: &[String]) -> Result<(), String> {
    use crate::pe::ExportResolution;
    let bytes = std::fs::read(game).map_err(|e| e.to_string())?;
    let pe = Pe::parse(&bytes)?;
    let imports = pe.imports()?;
    let mut supplied = std::collections::BTreeMap::new();
    for path in paths {
        let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str())
            .ok_or("invalid DLL filename")?.to_ascii_lowercase();
        let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        if supplied.insert(name, data).is_some() { return Err("duplicate supplied DLL".into()); }
    }
    let (mut direct, mut forwarded, mut missing, mut absent) = (0,0,0,0);
    for dll in imports {
        let Some(data) = supplied.get(&dll.name.to_ascii_lowercase()) else {
            absent += dll.symbols.len();
            continue;
        };
        let module = Pe::parse(data)?;
        let mapped = MappedImage::from_pe(&module)?;
        println!("NATIVE_DLL name={} base={:#x} size={} dependencies={}", dll.name,
            mapped.preferred_base, mapped.bytes().len(), module.imports()?.len());
        for symbol in dll.symbols {
            let entry = match &symbol {
                crate::pe::Symbol::Name(name) => module.export_named_entry(name),
                crate::pe::Symbol::Ordinal(n) => module.export_entry(*n),
            };
            match entry {
                Ok(e) => match e.resolution {
                    ExportResolution::Forwarder(target) => {
                        forwarded += 1;
                        println!("NATIVE_FORWARD {} {:?} -> {}", dll.name, symbol, target);
                    }
                    _ if e.rva != 0 && (e.rva as usize) < mapped.bytes().len() => { direct += 1; }
                    _ => { missing += 1; println!("NATIVE_INVALID {} {:?}", dll.name, symbol); }
                },
                Err(e) => { missing += 1; println!("NATIVE_MISSING {} {:?}: {}", dll.name, symbol, e); }
            }
        }
        for dependency in module.imports()? {
            println!("NATIVE_DLL_DEPENDENCY parent={} dll={} slots={}", dll.name, dependency.name, dependency.symbols.len());
        }
    }
    println!("NATIVE_DLL_AUDIT direct={direct} forwarded={forwarded} missing={missing} unsupplied={absent}");
    Ok(())
}

fn export_image(image: &MappedImage, pages: &[u8], output: &str) -> Result<(), String> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true)
            .open(output).map_err(|e| e.to_string())?;
        file.write_all(b"RN32").map_err(|e| e.to_string())?;
        for value in [image.preferred_base, image.entrypoint_va, image.bytes().len() as u32, pages.len() as u32] {
            file.write_all(&value.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        file.write_all(pages).and_then(|_| file.write_all(image.bytes())).map_err(|e| e.to_string())?;
    Ok(())
}

// Prebind only supplied, direct PE exports. Never execute a partial image.
pub(crate) fn bind(game: &str, output: &str, paths: &[String]) -> Result<(), String> {
    use crate::pe::{Symbol, ExportResolution};
    let mut sources = std::collections::BTreeMap::new();
    for path in paths {
        let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str())
            .ok_or("invalid DLL filename")?.to_ascii_lowercase();
        if sources.insert(name, std::fs::read(path).map_err(|e| e.to_string())?).is_some() {
            return Err("duplicate DLL".into());
        }
    }
    let bytes = std::fs::read(game).map_err(|e| e.to_string())?;
    let pe = Pe::parse(&bytes)?;
    let mut image = MappedImage::from_pe(&pe)?;
    let mut ranges = vec![(image.preferred_base as u64, image.preferred_base as u64 + image.bytes().len() as u64)];
    for data in sources.values() {
        let module = Pe::parse(data)?;
        let mapped = MappedImage::from_pe(&module)?;
        let start = mapped.preferred_base as u64;
        let end = start + mapped.bytes().len() as u64;
        if ranges.iter().any(|&(a,b)| start < b && a < end) { return Err("native image overlap".into()); }
        ranges.push((start,end));
    }
    let mut seen = std::collections::BTreeSet::new();
    let (mut bound, mut pending) = (0,0);
    for dll in pe.imports()? {
        let module = sources.get(&dll.name.to_ascii_lowercase()).map(|data| Pe::parse(data)).transpose()?;
        for (i,symbol) in dll.symbols.iter().enumerate() {
            let rva = dll.first_thunk_rva.checked_add(u32::try_from(i).map_err(|_| "IAT index overflow")?.checked_mul(4).ok_or("IAT overflow")?).ok_or("IAT overflow")?;
            if rva % 4 != 0 || !seen.insert(rva) { return Err("invalid or duplicate IAT slot".into()); }
            let slot = image.preferred_base.checked_add(rva).ok_or("IAT address overflow")?;
            image.validate_loader_fixup_va(slot,4)?;
            let target = if let Some(module) = &module {
                let entry = match symbol { Symbol::Name(n) => module.export_named_entry(n), Symbol::Ordinal(n) => module.export_entry(*n) }?;
                if matches!(entry.resolution, ExportResolution::Forwarder(_)) { None }
                else {
                    if entry.rva == 0 || entry.rva >= module.size_image { return Err("invalid export RVA".into()); }
                    Some(module.image_base.checked_add(entry.rva).ok_or("export VA overflow")?)
                }
            } else { None };
            image.write_loader_fixup_u32_va(slot,target.unwrap_or(0))?;
            if target.is_some() { bound += 1; } else { pending += 1; }
        }
    }
    let pages = plan(&image)?;
    export_image(&image,&pages,output)?;
    println!("NATIVE_BIND bound={bound} pending={pending} execution=disabled");
    Ok(())
}

pub(crate) fn dependency_inventory(paths: &[String]) -> Result<(), String> {
    let mut supplied = std::collections::BTreeSet::new();
    let mut required = std::collections::BTreeMap::<(String,String),usize>::new();
    for path in paths {
        let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str())
            .ok_or("invalid module filename")?.to_ascii_lowercase();
        if !supplied.insert(name) { return Err("duplicate module filename".into()); }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let pe = Pe::parse(&bytes)?;
        for dll in pe.imports()? {
            for symbol in dll.symbols {
                let identity = match symbol {
                    crate::pe::Symbol::Name(n) => format!("name:{n}"),
                    crate::pe::Symbol::Ordinal(n) => format!("ordinal:{n}"),
                };
                *required.entry((dll.name.to_ascii_lowercase(),identity)).or_default() += 1;
            }
        }
    }
    use crate::dispatch::*;
    let mut registry = GuestCallRegistry::new();
    for register in [register_bootstrap_crt, register_bootstrap_kernel32,
        register_bootstrap_user32, register_bootstrap_gdi32, register_bootstrap_winmm,
        register_bootstrap_avifil32, register_bootstrap_msvfw32, register_bootstrap_dsound,
        register_bootstrap_ole32, register_bootstrap_advapi32, register_bootstrap_ddraw,
        register_bootstrap_msvcp50] {
        register(&mut registry)?;
    }
    let mut candidates = 0;
    let mut candidate_slots = 0;
    let mut unique = 0;
    let mut slots = 0;
    for ((dll,symbol),count) in required {
        if supplied.contains(&dll) { continue; }
        let identity = ImportIdentity::new(&dll, if let Some(name) = symbol.strip_prefix("name:") {
            crate::compat::ImportSymbol::Name(name.into())
        } else {
            crate::compat::ImportSymbol::Ordinal(symbol.strip_prefix("ordinal:").ok_or("invalid symbol")?.parse::<u16>().map_err(|e| e.to_string())?)
        });
        let candidate = registry.target_address(&identity).is_some();
        if let Some(registration) = registry.registration(&identity) {
            println!("NATIVE_PROVIDER_ABI dll={dll} symbol={symbol} args={} callee_pop={} implementation={:?}",
                registration.convention.argument_count(), registration.convention.callee_pops_arguments(), registration.implementation);
        }
        if candidate { candidates += 1; candidate_slots += count; }
        println!("NATIVE_EXTERNAL dll={dll} symbol={symbol} slots={count} existing_provider={candidate}");
        unique += 1;
        slots += count;
    }
    println!("NATIVE_EXTERNAL_TOTAL unique={unique} slots={slots}");
    println!("NATIVE_PROVIDER_CANDIDATES unique={candidates} slots={candidate_slots} missing_unique={} missing_slots={}",unique-candidates,slots-candidate_slots);
    Ok(())
}

#[cfg(any(test,all(target_os="linux",target_arch="x86",feature="discovery-dispatch")))]
fn parse_native_forwarder(value:&str)->Result<(String,crate::pe::Symbol),String>{
    let (module,symbol)=value.rsplit_once('.').ok_or("invalid PE export forwarder")?;
    if module.is_empty() || symbol.is_empty() || module.contains(['/', '\\']){return Err("invalid PE export forwarder".into());}
    let mut module=module.to_ascii_lowercase();
    if !module.ends_with(".dll"){module.push_str(".dll");}
    let symbol=if let Some(ordinal)=symbol.strip_prefix('#'){
        crate::pe::Symbol::Ordinal(ordinal.parse().map_err(|_|"invalid forwarder ordinal")?)
    }else{crate::pe::Symbol::Name(symbol.to_owned())};
    Ok((module,symbol))
}

#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
fn explicit_msvfw_codec_from_env()->Result<Vec<(String,u32,u32)>,String>{
    let Some(value)=std::env::var_os("RECOIL_MSVFW_CODEC")else{return Ok(Vec::new());};
    parse_explicit_msvfw_codecs(&value.into_string().map_err(|_|"invalid RECOIL_MSVFW_CODEC encoding")?)
}
#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
fn parse_explicit_msvfw_codecs(value:&str)->Result<Vec<(String,u32,u32)>,String>{
    let mut result=Vec::new();
    let mut modules=std::collections::BTreeSet::new();
    let mut handlers=std::collections::BTreeSet::new();
    let parse_fourcc=|field:&str|->Result<u32,String>{
        let bytes=field.as_bytes();
        if bytes.len()!=4||!bytes.iter().all(u8::is_ascii_alphanumeric){return Err("codec FourCC must contain four ASCII letters/digits".into());}
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    };
    for spec in value.split(','){
        let mut fields=spec.split(':');
        let module=fields.next().filter(|module|!module.is_empty()&&!module.contains(['/','\\'])&&module.to_ascii_lowercase().ends_with(".dll"))
            .ok_or("RECOIL_MSVFW_CODEC requires explicit supplied module filenames")?.to_ascii_lowercase();
        let stream=parse_fourcc(fields.next().ok_or("missing stream FourCC")?)?;
        let handler=parse_fourcc(fields.next().ok_or("missing handler FourCC")?)?;
        if fields.next().is_some()||stream!=crate::vfw::FOURCC_VIDC||!modules.insert(module.clone())||!handlers.insert((stream,handler))||result.len()>=8{
            return Err("invalid or duplicate explicit codec registration".into());
        }
        result.push((module,stream,handler));
    }
    Ok(result)
}
// Keep all non-codec images fixed; only explicitly requested conflicting
// codecs may be relocated via the existing PE32 HIGHLOW implementation.
#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
fn native_codec_base_plan(images:&std::collections::BTreeMap<String,(u32,u32)>,codecs:&[(String,u32,u32)])->Result<std::collections::BTreeMap<String,u32>,String>{
    let mut result=std::collections::BTreeMap::new();
    let mut ranges=Vec::<(u32,u32)>::new();
    let fits=|base:u32,size:u32,ranges:&[(u32,u32)]|->bool{
        base!=0&&base%4096==0&&size!=0&&base.checked_add(size).is_some_and(|end|ranges.iter().all(|&(lo,hi)|end<=lo||base>=hi))
    };
    for (name,&(base,size)) in images{
        if codecs.iter().any(|(module,_,_)|module==name){continue;}
        if !fits(base,size,&ranges){return Err(format!("fixed native image {name} overlaps another image"));}
        result.insert(name.clone(),base);ranges.push((base,base+size));
    }
    for (name,_,_) in codecs{
        let &(preferred,size)=images.get(name).ok_or("explicit codec module must be supplied")?;
        let base=if fits(preferred,size,&ranges){preferred}else{
            (0x6000_0000u32..0x6f00_0000).step_by(0x10000).find(|&base|fits(base,size,&ranges)&&base.checked_add(size).is_some_and(|end|end<=0x6f00_0000))
                .ok_or("no bounded native codec relocation range")?
        };
        result.insert(name.clone(),base);ranges.push((base,base+size));
    }
    Ok(result)
}

#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
fn resolve_native_export(sources:&std::collections::BTreeMap<String,Vec<u8>>,
    bases:&std::collections::BTreeMap<String,u32>,d:&mut crate::native_memory::NativeDispatch,module:&str,symbol:&crate::pe::Symbol)->Result<Option<u32>,String>{
    use crate::pe::{Symbol,ExportResolution};
    let mut module=module.to_ascii_lowercase();
    let mut symbol=symbol.clone();
    let mut visited=std::collections::BTreeSet::new();
    for _ in 0..32{
        let key=match &symbol{Symbol::Name(name)=>name.clone(),Symbol::Ordinal(n)=>format!("\0#{n}")};
        if !visited.insert((module.clone(),key.clone())){return Ok(None);}
        let Some(data)=sources.get(&module)else{
            let address=d.provider_export_by_module(&module,&key)?;
            return Ok((address!=0).then_some(address));
        };
        let pe=Pe::parse(data)?;
        let entry=match &symbol{Symbol::Name(name)=>pe.export_named_entry(name),Symbol::Ordinal(n)=>pe.export_entry(*n)};
        let Ok(entry)=entry else{return Ok(None);};
        match &entry.resolution{
            ExportResolution::Forwarder(value)=>{
                let Ok((next,next_symbol))=parse_native_forwarder(value)else{return Ok(None);};
                module=next;symbol=next_symbol;
            }
            _=>{
                if !native_export_is_direct(&entry,pe.size_image){return Ok(None);}
                return Ok(bases.get(&module).and_then(|base|base.checked_add(entry.rva)));
            }
        }
    }
    Ok(None)
}

// Deterministic dependency-first order for the explicitly supplied images.
// A back-edge is rejected rather than pretending Windows initialization of a
// cyclic component is equivalent to a simple topological walk.
#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
fn native_attach_order(graph:&std::collections::BTreeMap<String,Vec<String>>,main:&str)->Result<Vec<String>,String>{
    use std::collections::BTreeSet;
    fn visit(name:&str,graph:&std::collections::BTreeMap<String,Vec<String>>,active:&mut BTreeSet<String>,done:&mut BTreeSet<String>,out:&mut Vec<String>)->Result<(),String>{
        if done.contains(name){return Ok(());}
        if !graph.contains_key(name){return Ok(());}
        if !active.insert(name.to_owned()){return Err(format!("cyclic native DLL dependency involving {name}"));}
        for dep in &graph[name]{visit(dep,graph,active,done,out)?;}
        active.remove(name);
        done.insert(name.to_owned());
        out.push(name.to_owned());
        Ok(())
    }
    let mut active=BTreeSet::new();
    let mut done=BTreeSet::new();
    let mut out=Vec::new();
    for required in ["msvcrt.dll","mfc42.dll",main]{
        visit(required,graph,&mut active,&mut done,&mut out)?;
    }
    for name in graph.keys(){visit(name,graph,&mut active,&mut done,&mut out)?;}
    out.retain(|name|name!=main);
    Ok(out)
}

// Discover only the existing optional local resource module, never a substitute.
#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
fn append_local_messages(paths:&mut Vec<String>)->Result<(),String>{
    use std::path::Path;
    if paths.iter().any(|path|Path::new(path).file_name().is_some_and(|name|
        name.to_str().is_some_and(|name|name.eq_ignore_ascii_case("messages.dll")))){
        return Ok(());
    }
    let game=std::fs::canonicalize(&paths[0]).map_err(|e|e.to_string())?;
    let root=game.parent().ok_or("game installation directory missing")?;
    let mut found=None;
    for entry in std::fs::read_dir(root).map_err(|e|e.to_string())?{
        let entry=entry.map_err(|e|e.to_string())?;
        if !entry.file_name().to_str().is_some_and(|name|name.eq_ignore_ascii_case("messages.dll")){continue;}
        let path=entry.path().canonicalize().map_err(|e|e.to_string())?;
        if !path.is_file() || path.parent()!=Some(root) || !path.file_name().is_some_and(|name|name.to_str().is_some_and(|name|name.eq_ignore_ascii_case("messages.dll"))){
            return Err("local messages.dll is not a file inside the game installation".into());
        }
        if found.is_some(){return Err("ambiguous local messages.dll names".into());}
        found=Some(path);
    }
    if let Some(path)=found{
        paths.push(path.to_str().ok_or("non-UTF-8 messages.dll path")?.to_owned());
    }
    Ok(())
}

#[cfg(all(target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
pub(crate) fn native_bind_live(paths:&[String])->Result<(),String>{
    let (attach,paths)=match paths.first().map(String::as_str){Some("--probe-crt")=>(1,&paths[1..]),Some("--probe-mfc")=>(2,&paths[1..]),Some("--probe-game")=>(3,&paths[1..]),_=>(0,paths)};
    use crate::dispatch::*;
    use crate::pe::{Symbol,ExportResolution};
    use crate::native_memory::NativeDispatch;
    if paths.is_empty(){return Err("native-bind-live requires local PE paths".into());}
    let mut local_paths=paths.to_vec();
    if attach==3{append_local_messages(&mut local_paths)?;}
    let paths=&local_paths;
    let mut sources=std::collections::BTreeMap::new();
    for path in paths{
        let name=std::path::Path::new(path).file_name().and_then(|n|n.to_str()).ok_or("invalid filename")?.to_ascii_lowercase();
        if sources.insert(name,std::fs::read(path).map_err(|e|e.to_string())?).is_some(){return Err("duplicate module".into());}
    }
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry)?;
    register_bootstrap_user32(&mut registry)?;
    register_bootstrap_gdi32(&mut registry)?;
    register_bootstrap_winmm(&mut registry)?;
    register_bootstrap_dsound(&mut registry)?;
    register_bootstrap_ole32(&mut registry)?;
    register_bootstrap_ddraw(&mut registry)?;
    register_bootstrap_advapi32(&mut registry)?;
    register_bootstrap_avifil32(&mut registry)?;
    register_bootstrap_msvfw32(&mut registry)?;
    register_bootstrap_msvcp50(&mut registry)?;
    if sources.contains_key("iccvid.dll"){register_bootstrap_codec_crt(&mut registry)?;}
    crate::native_memory::register_native_game_providers(&mut registry)?;
    let mut d=NativeDispatch::new(registry);
    let main_path=std::fs::canonicalize(&paths[0]).map_err(|e|e.to_string())?;
    d.set_asset_root(main_path.parent().ok_or("game installation directory missing")?.to_path_buf());
    let main_name=main_path.file_name().and_then(|n|n.to_str()).ok_or("invalid game filename")?.to_owned();
    let sprite_fix=attach==3 && std::env::var("RECOIL_SPRITE_OFFSET_FIX").as_deref()==Ok("1");
    let render_resolution=if attach==3 {std::env::var("RECOIL_RENDER_RESOLUTION").ok()} else {None};
    let ui_requested = if attach == 3 {
        match std::env::var("RECOIL_UI_SCALE") {
            Ok(value) => Some(value.parse::<u32>().map_err(|_| "invalid UI scale percentage")?),
            Err(std::env::VarError::NotPresent) => None,
            Err(_) => return Err("invalid UI scale environment".into()),
        }
    } else { None };
    if let Some(requested) = ui_requested {
        ui_scale_percent(640, 480, requested)?;
        if render_resolution.is_none() {
            return Err("UI scale requires explicit render resolution".into());
        }
    }
    let hud_widen=attach==3 && std::env::var("RECOIL_HUD_WIDEN").as_deref()==Ok("1");
    if hud_widen && render_resolution.is_none(){return Err("HUD widening requires explicit render resolution".into());}
    let mut sprite_verified=false;
    #[cfg(feature="interactive")]
    if attach==3 && (std::env::var_os("RECOIL_FRONTEND").is_some() || std::env::var_os("RECOIL_MSVFW_CODEC").is_some() || sprite_fix || hud_widen || render_resolution.is_some()) {
        // Hash the already-read image bytes, not a second open of the path.
        // Missing sha256sum or a different build leaves normal Start available.
        use std::io::Write;
        let verified=(||->Option<bool>{
            let key=std::path::Path::new(&paths[0]).file_name()?.to_str()?.to_ascii_lowercase();
            let bytes=sources.get(&key)?;
            let mut child=std::process::Command::new("sha256sum")
                .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped())
                .spawn().ok()?;
            let written=child.stdin.take()?.write_all(bytes).is_ok();
            let output=child.wait_with_output().ok()?;
            Some(written && output.status.success() && output.stdout.starts_with(
                b"22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0 "))
        })().unwrap_or(false);
        sprite_verified=verified;
        d.set_frontend_image_verified(verified);
        eprintln!("FRONTEND retail image verified={verified}");
    }
    let guest_main=format!("C:\\{main_name}");
    let explicit_codecs=explicit_msvfw_codec_from_env()?;
    if explicit_codecs.iter().any(|(name,_,_)|name==&main_name.to_ascii_lowercase()){return Err("main game cannot be registered as codec".into());}
    let image_layout=sources.iter().map(|(name,data)|{let pe=Pe::parse(data)?;Ok((name.clone(),(pe.image_base,pe.size_image)))}).collect::<Result<std::collections::BTreeMap<_,_>,String>>()?;
    let mapped_bases=native_codec_base_plan(&image_layout,&explicit_codecs)?;
    d.prepare_com_thunks()?;
    for (name,data) in &sources{
        let pe=Pe::parse(data)?;
        let mut image=MappedImage::from_pe(&pe)?;
        let mapped=mapped_bases[name];
        if mapped!=pe.image_base{
            let (rva,size)=pe.directories.get(5).copied().unwrap_or((0,0));
            image.relocate_to(mapped,rva,size)?;
            eprintln!("NATIVE_CODEC_RELOCATED module={name} preferred={:#x} mapped={mapped:#x}",pe.image_base);
        }
        d.memory.map_image(image.preferred_base,image.bytes(),&plan(&image)?)?;
        let path=paths.iter().find(|p|std::path::Path::new(p).file_name().and_then(|n|n.to_str()).is_some_and(|n|n.eq_ignore_ascii_case(name))).ok_or("missing module path")?;
        let guest_path=if path==&paths[0]{guest_main.clone()}else{format!("C:\\{name}")};
        d.register_image(name,if attach==3{&guest_path}else{path},image.preferred_base,path==&paths[0]);
        for (symbol,rva) in pe.export_names()? {
            if rva!=0 && rva<pe.size_image && native_export_is_direct(&pe.export_named_entry(&symbol)?, pe.size_image){
                d.register_export(image.preferred_base,symbol,image.preferred_base.checked_add(rva).ok_or("export overflow")?);
            }
        }
        for (ordinal,rva) in pe.export_ordinals()? {
            if rva!=0 && rva<pe.size_image && native_export_is_direct(&pe.export_entry(ordinal)?, pe.size_image){
                d.register_export(image.preferred_base,format!("\0#{ordinal}"),image.preferred_base.checked_add(rva).ok_or("export overflow")?);
            }
        }
    }
    #[cfg(feature="interactive")]
    if sprite_verified{
        d.memory.install_difficulty_archive_lookup()?;
        d.memory.install_script_scroll_off_fix()?;
        d.memory.install_pickup_instance_parser()?;
        d.memory.install_scene_skip_input_fix()?;
        d.memory.install_finale_skip()?;
        d.memory.install_palette_attachment_fix()?;
        d.memory.install_paletted_uniform_alpha_fix()?;
        d.memory.install_simulation_tick_precision_fix()?;
        d.memory.install_cd_selection_guard()?;
        d.memory.install_sound_snapshot_cleanup()?;
        d.install_sound_source_gain()?;
        d.install_retail_warnings()?;
        eprintln!("NATIVE_FINALE_SKIP enabled");
        eprintln!("NATIVE_SCENE_SKIP_INPUT_FIX enabled");
        eprintln!("NATIVE_PICKUP_INSTANCE_PARSER enabled");
        eprintln!("NATIVE_SCRIPT_SCROLL_OFF_FIX enabled");
        eprintln!("NATIVE_DIFFICULTY_ARCHIVE_LOOKUP enabled");
    }
    for (module,stream_type,handler) in &explicit_codecs{
        if !sources.contains_key(module){
            return Err("RECOIL_MSVFW_CODEC module must be explicitly supplied".into());
        }
        d.register_msvfw_codec_export(module,"DriverProc",*stream_type,*handler)?;
        println!("NATIVE_MSVFW_CODEC module={module} stream={stream_type:#010x} handler={handler:#010x} execution=deferred");
    }
    if !explicit_codecs.is_empty(){
        // Exact original image only, on explicit user-supplied codec runs.
        #[cfg(feature="interactive")]
        if sprite_verified{
            d.memory.install_movie_error_guards()?;
            d.memory.install_movie_allocation_guards()?;
            d.memory.install_movie_output_guards()?;
            d.install_movie_audio_clock()?;
            d.memory.install_movie_audio_guards()?;
            eprintln!("NATIVE_MSVFW_ERROR_GUARDS enabled");
        }
    }
    let mut hud_scale=100;
    let mut hud_height=480;
    if let Some(mode)=render_resolution {
        if !sprite_verified {return Err("render resolution requires verified retail image".into());}
        let (width,height)=match mode.as_str(){
            "800x600"=>(800,600),"1024x768"=>(1024,768),
            "1280x720"=>(1280,720),"1280x800"=>(1280,800),
            "1600x900"=>(1600,900),"1920x1080"=>(1920,1080),
            "2560x1440"=>(2560,1440),"3840x2160"=>(3840,2160),
            _=>return Err("unsupported render resolution".into()),
        };
        d.memory.install_render_resolution(width,height)?;
        d.memory.install_custom_screen_origin(width,height)?;
        if width>1024 || height>768 {
            d.memory.install_sensor_half_edges()?;
        }
        hud_height=height;
        if let Some(requested) = ui_requested {
            let effective = ui_scale_percent(width, height, requested)?;
            hud_scale=effective;
            // This call site is the atlas loader immediately before the
            // retail bitmap-font parser; unchanged at original/UI 100 modes.
            if effective>100 {
                d.memory.install_font_atlas_scale(effective)?;
                d.memory.install_ui_group_scale(effective)?;
                d.memory.install_nanite_ui_scale(effective)?;
                d.memory.install_sensor_ui_scale(effective,width,height)?;
                d.memory.install_objective_layout(effective,width,height)?;
                d.memory.install_objective_motion_scale(effective,width,height)?;
                d.memory.install_menu_layout_positions(effective,width,height)?;
                d.memory.install_menu_briefing_geometry(effective,width,height)?;
                d.memory.install_brief_picture_scale(effective,width,height)?;
                d.memory.install_menu_image_scale(effective,width,height)?;
                d.memory.install_menu_button_scale(effective,width,height)?;
                d.memory.install_menu_list_scale(effective,width,height)?;
                d.memory.install_text_button_bounds(effective)?;
                d.memory.install_menu_animation_scale(effective,width,height)?;
                d.memory.install_shield_ui_scale(effective)?;
                d.memory.install_timer_ui_scale(effective)?;
                d.memory.install_hud_stats_text_scale(effective)?;
                eprintln!("NATIVE_BITMAP_FONT_SCALE installed scale={effective}");
            }
            d.set_retail_ui_scale(effective);
            eprintln!("NATIVE_UI_SCALE requested={requested} effective={effective} render={width}x{height} retail_text_fonts=true");
        }
        eprintln!("NATIVE_RENDER_RESOLUTION {width}x{height}");
    }
    if sprite_fix {
        if !sprite_verified {return Err("sprite fix requires verified retail image and interactive build".into());}
        d.memory.install_sprite_offset_fix()?;
        eprintln!("NATIVE_SPRITE_OFFSET_FIX installed");
    }
    if hud_widen {
        if !sprite_verified {return Err("HUD widening requires verified retail image".into());}
        d.memory.install_hud_background_resize(hud_scale,hud_height)?;
        eprintln!("NATIVE_HUD_WIDEN installed scale={hud_scale}");
    }
    d.register_provider_modules()?;
    // Resolve forwarded dynamic exports only against supplied PE images or
    // explicitly admitted runtime providers. Never return interpreter addresses.
    for (name,data) in &sources{
        let pe=Pe::parse(data)?;
        for (symbol,_) in pe.export_names()?{
            if matches!(pe.export_named_entry(&symbol)?.resolution,ExportResolution::Forwarder(_)){
                if let Some(address)=resolve_native_export(&sources,&mapped_bases,&mut d,name,&Symbol::Name(symbol.clone()))?{
                    d.register_export(mapped_bases[name],symbol,address);
                }
            }
        }
        for (ordinal,_) in pe.export_ordinals()?{
            if matches!(pe.export_entry(ordinal)?.resolution,ExportResolution::Forwarder(_)){
                if let Some(address)=resolve_native_export(&sources,&mapped_bases,&mut d,name,&Symbol::Ordinal(ordinal))?{
                    d.register_export(mapped_bases[name],format!("\0#{ordinal}"),address);
                }
            }
        }
    }
    let (mut direct,mut provider,mut pending)=(0u32,0u32,0u32);
    let mut seen=std::collections::BTreeSet::new();
    let mut missing_modules=std::collections::BTreeMap::<String,u32>::new();
    let mut missing_images=std::collections::BTreeSet::new();
    for (name,data) in &sources{
        let pe=Pe::parse(data)?;
        let image=MappedImage::from_pe(&pe)?;
        for dll in pe.imports()?{
            let module=sources.get(&dll.name.to_ascii_lowercase()).map(|b|Pe::parse(b)).transpose()?;
            for (i,symbol) in dll.symbols.iter().enumerate(){
                let rva=dll.first_thunk_rva.checked_add(u32::try_from(i).map_err(|_|"IAT index overflow")?.checked_mul(4).ok_or("IAT overflow")?).ok_or("IAT overflow")?;
                let slot=mapped_bases[name].checked_add(rva).ok_or("IAT address overflow")?;
                image.validate_loader_fixup_va(pe.image_base.checked_add(rva).ok_or("preferred IAT address overflow")?,4)?;
                if slot%4!=0 || !seen.insert(slot){return Err("invalid or duplicate IAT slot".into());}
                let target=if module.is_some(){
                    resolve_native_export(&sources,&mapped_bases,&mut d,&dll.name,symbol)?
                }else{None};
                if let Some(target)=target{
                    d.memory.patch_iat(slot,target)?;
                    direct+=1;
                }else if module.is_none() && d.approved(&ImportIdentity::new(&dll.name,match symbol{Symbol::Name(n)=>crate::compat::ImportSymbol::Name(n.clone()),Symbol::Ordinal(n)=>crate::compat::ImportSymbol::Ordinal(*n)})){
                    let identity=ImportIdentity::new(&dll.name,match symbol{Symbol::Name(n)=>crate::compat::ImportSymbol::Name(n.clone()),Symbol::Ordinal(n)=>crate::compat::ImportSymbol::Ordinal(*n)});
                    let thunk=d.install(provider+1,identity,crate::native_memory::bridge_address(),slot)?;
                    println!("NATIVE_LIVE_PROVIDER image={name} slot={slot:08x} thunk={thunk:08x}");
                    provider+=1;
                }else{
                    missing_images.insert(name.clone());
                    let trap=d.install_missing(slot)?;
                    *missing_modules.entry(dll.name.to_ascii_lowercase()).or_default()+=1;
                    println!("NATIVE_MISSING image={name} dll={} symbol={symbol:?} slot={slot:08x} trap={trap:08x}",dll.name);
                    pending+=1;
                }
            }
        }
    }
    for (dll,count) in missing_modules{println!("NATIVE_MISSING_MODULE dll={dll} slots={count}");}
    if !explicit_codecs.is_empty(){
        let mut pending=explicit_codecs.iter().map(|(module,_,_)|module.clone()).collect::<Vec<_>>();
        let mut visited=std::collections::BTreeSet::new();
        while let Some(name)=pending.pop(){
            if !visited.insert(name.clone()){continue;}
            if missing_images.contains(&name){return Err(format!("VFW codec dependency {name} has unresolved imports; refusing process attach"));}
            if let Some(data)=sources.get(&name){
                let pe=Pe::parse(data)?;
                pending.extend(pe.imports()?.into_iter().map(|dll|dll.name.to_ascii_lowercase()).filter(|dep|sources.contains_key(dep)));
            }
        }
    }
    let main_bytes=std::fs::read(&paths[0]).map_err(|e|e.to_string())?;
    let main_pe=Pe::parse(&main_bytes)?;
    if attach==3{
        if !sources.contains_key("msvcrt.dll") || !sources.contains_key("mfc42.dll"){
            return Err("MSVCRT and MFC42 required for native game probe".into());
        }
        if main_pe.entry_rva==0{return Err("game has no entrypoint".into());}
        let mut graph=std::collections::BTreeMap::new();
        for (name,data) in &sources{
            let pe=Pe::parse(data)?;
            graph.insert(name.clone(),pe.imports()?.into_iter().map(|dll|dll.name.to_ascii_lowercase()).collect());
        }
        let main_key=std::path::Path::new(&paths[0]).file_name().and_then(|n|n.to_str()).ok_or("invalid game filename")?.to_ascii_lowercase();
        let mut entries=Vec::new();
        for name in native_attach_order(&graph,&main_key)?{
            let pe=Pe::parse(&sources[&name])?;
            if pe.entry_rva!=0{
                let base=mapped_bases[&name];
                entries.push((base,base.checked_add(pe.entry_rva).ok_or("DLL entry overflow")?));
            }
        }
        let entry=main_pe.image_base.checked_add(main_pe.entry_rva).ok_or("game entry overflow")?;
        if let Some(paths)=std::env::var_os("RECOIL_NATIVE_REGISTRY"){
            for path in std::env::split_paths(&paths){
                d.import_registry_file(&path)?;
            }
        }
        if std::env::var_os("RECOIL_NATIVE_WINDOW").is_some(){
            #[cfg(feature="interactive")]
            d.enable_window(std::env::var_os("RECOIL_FULLSCREEN").is_some())?;
            #[cfg(not(feature="interactive"))]
            return Err("RECOIL_NATIVE_WINDOW requires the interactive feature".into());
        }
        println!("NATIVE_PROBE execution=game-entry direct={direct} provider={provider} pending={pending}");
        d.probe_game_entry(main_pe.image_base,&guest_main,&entries,entry)?;
        return Ok(());
    }
    if attach!=0{
        let crt=Pe::parse(sources.get("msvcrt.dll").ok_or("MSVCRT required for attach probe")?)?;
        let entry=crt.image_base.checked_add(crt.entry_rva).ok_or("CRT entry overflow")?;
        if crt.entry_rva==0{return Err("CRT has no entrypoint".into());}
        if attach==2 {
            let mfc=Pe::parse(sources.get("mfc42.dll").ok_or("MFC42 required for attach probe")?)?;
            if mfc.entry_rva==0{return Err("MFC has no entrypoint".into());}
            let mfc_entry=mfc.image_base.checked_add(mfc.entry_rva).ok_or("MFC entry overflow")?;
            println!("NATIVE_PROBE execution=crt-mfc-attach");
            return d.probe_dll_sequence(main_pe.image_base,&paths[0],&[(crt.image_base,entry),(mfc.image_base,mfc_entry)]);
        }
        println!("NATIVE_PROBE execution=crt-attach-only");
        return d.probe_dll_attach(main_pe.image_base,&paths[0],crt.image_base,entry);
    }
    d.prepare_process(main_pe.image_base,&paths[0])?;
    println!("NATIVE_LIVE_BIND direct={direct} provider={provider} pending={pending} execution=disabled");
    Ok(())
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_supplied_codec_static_imports_are_admitted(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    register_bootstrap_winmm(&mut registry).unwrap();
    register_bootstrap_dsound(&mut registry).unwrap();
    register_bootstrap_ole32(&mut registry).unwrap();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_bootstrap_avifil32(&mut registry).unwrap();
    register_bootstrap_msvfw32(&mut registry).unwrap();
    register_bootstrap_msvcp50(&mut registry).unwrap();
    register_bootstrap_codec_crt(&mut registry).unwrap();
    crate::native_memory::register_native_game_providers(&mut registry).unwrap();
    let dispatch=crate::native_memory::NativeDispatch::new(registry);
    // PE import names only, not codec code or resources. Union of supplied
    // 32-bit Indeo and Cinepak direct named imports.
    let inventory:&[(&str,&[&str])]=&[
        ("winmm.dll",&["DefDriverProc","timeGetTime"]),
        ("kernel32.dll",&["GetSystemDirectoryA","GlobalUnlock","GlobalHandle","MapViewOfFile","CreateFileMappingA","OpenFileMappingA","GlobalReAlloc","UnmapViewOfFile","CloseHandle","CreateSemaphoreA","WaitForSingleObject","ReleaseSemaphore","OutputDebugStringA","Sleep","GetLastError","GetSystemInfo","FreeLibrary","GetProcAddress","LoadLibraryA","GetModuleHandleA","WritePrivateProfileStringA","GetVersion","GlobalAlloc","GlobalFree","GetModuleFileNameA","InitializeCriticalSection","DeleteCriticalSection","InterlockedIncrement","InterlockedDecrement","VirtualAlloc","VirtualFree","WideCharToMultiByte","GetACP","GetCurrentThreadId","GetVersionExA","DisableThreadLibraryCalls","lstrlenA","GetShortPathNameA","LocalHandle","RtlUnwind","GetCommandLineA","TlsSetValue","TlsAlloc","IsBadReadPtr","GlobalLock","TlsGetValue","RaiseException","ExitProcess","HeapFree","TerminateProcess","GetCurrentProcess","SetHandleCount","GetStdHandle","GetFileType","GetStartupInfoA","GetCPInfo","GetOEMCP","FreeEnvironmentStringsA","FreeEnvironmentStringsW","GetEnvironmentStrings","GetEnvironmentStringsW","HeapDestroy","HeapCreate","WriteFile","SetUnhandledExceptionFilter","IsBadWritePtr","IsBadCodePtr","LocalAlloc","LCMapStringA","LCMapStringW","GetStringTypeA","GetStringTypeW","GetLocaleInfoA","GetLocaleInfoW","FlushFileBuffers","SetStdHandle","SetFilePointer","LocalLock","MultiByteToWideChar","QueryPerformanceCounter","QueryPerformanceFrequency","FindResourceA","LoadResource","LockResource","FreeResource","EnterCriticalSection","LeaveCriticalSection","LocalUnlock","LocalFree","TlsFree","SetLastError","HeapAlloc","GetModuleHandleW","GetTickCount","HeapReAlloc"]),
        ("user32.dll",&["GetDesktopWindow","BeginPaint","PostMessageA","wsprintfA","SendMessageA","EnableWindow","GetDlgItem","SetWindowTextA","WinHelpA","ShowWindow","SetFocus","MessageBoxA","SetWindowPos","OffsetRect","MapWindowPoints","GetClientRect","CheckRadioButton","IsRectEmpty","CreateDialogParamA","MoveWindow","InvalidateRect","DestroyWindow","DefWindowProcA","LoadStringW","LoadBitmapA","GetWindowRect","EndPaint","SetDlgItemTextA","EndDialog","GetDC","ReleaseDC","SetDlgItemInt","CheckDlgButton","GetFocus","GetDlgCtrlID","IsDlgButtonChecked","GetDlgItemInt","GetWindowLongA","SetWindowLongA","wvsprintfA","DialogBoxParamA","LoadStringA"]),
        ("gdi32.dll",&["DeleteDC","SelectObject","CreateCompatibleDC","GetObjectA","GetSystemPaletteEntries","BitBlt"]),
        ("advapi32.dll",&["RegCreateKeyExA","RegSetValueA","RegCloseKey","RegOpenKeyExA","RegSetValueExA","RegDeleteKeyA","RegQueryValueExA","RegQueryValueA","RegOpenKeyA","RegCreateKeyA","RegDeleteValueA","RegEnumKeyExA"]),
        ("ole32.dll",&["CoCreateInstance","CoTaskMemAlloc","CoUninitialize","CoFreeUnusedLibraries","CoInitialize","CoTaskMemFree","StringFromGUID2"]),
        ("ntdll.dll",&["_vsnprintf"]),
        ("ucrtbase.dll",&["__acrt_iob_func","__stdio_common_vsprintf","_strdup","free","fwrite","getenv","isprint","malloc","memcmp","memcpy","memmove","strchr","strcmp","strcspn","strlen"]),
    ];
    for (dll,names) in inventory{
        for name in *names{
            let identity=ImportIdentity::new(dll,ImportSymbol::Name((*name).into()));
            assert!(dispatch.approved(&identity),"unadmitted codec import {dll}!{name}");
        }
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_image_explicit_codecs_plan_only_relocates_conflicts(){
    let codecs=parse_explicit_msvfw_codecs("Ir50_32.dll:vidc:IV50,iccvid.dll:vidc:cvid").unwrap();
    assert_eq!(codecs[0].0,"ir50_32.dll");assert_eq!(codecs.len(),2);
    assert!(parse_explicit_msvfw_codecs("x.dll:vidc:IV50,y.dll:vidc:IV50").is_err());
    assert!(parse_explicit_msvfw_codecs("a/x.dll:vidc:IV50").is_err());
    let images=std::collections::BTreeMap::from([
        ("game.exe".to_owned(),(0x00400000,0x00400000)),
        ("ir50_32.dll".to_owned(),(0x10000000,0xbe000)),
        ("iccvid.dll".to_owned(),(0x10000000,0x24000)),
        ("fixed.dll".to_owned(),(0x60000000,0x20000)),
    ]);
    let bases=native_codec_base_plan(&images,&codecs).unwrap();
    assert_eq!(bases["game.exe"],0x00400000);assert_eq!(bases["ir50_32.dll"],0x10000000);
    assert_eq!(bases["iccvid.dll"],0x60020000);assert_eq!(bases["fixed.dll"],0x60000000);
    assert!(native_codec_base_plan(&images,&[]).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_image_attach_order_is_dependency_first(){
    let graph=std::collections::BTreeMap::from([
        ("game.exe".to_owned(),vec!["mfc42.dll".to_owned(),"msvcp50.dll".to_owned()]),
        ("mfc42.dll".to_owned(),vec!["msvcrt.dll".to_owned(),"kernel32.dll".to_owned()]),
        ("msvcp50.dll".to_owned(),vec!["msvcrt.dll".to_owned()]),
        ("msvcrt.dll".to_owned(),vec![]),
    ]);
    assert_eq!(native_attach_order(&graph,"game.exe").unwrap(),vec!["msvcrt.dll","mfc42.dll","msvcp50.dll"]);
    let mut cyclic=graph;
    cyclic.get_mut("msvcrt.dll").unwrap().push("mfc42.dll".into());
    assert!(native_attach_order(&cyclic,"game.exe").is_err());
}

#[cfg(test)]
#[test]
fn native_image_forwarder_parses_names_ordinals_and_rejects_paths(){
    use crate::pe::Symbol;
    assert_eq!(parse_native_forwarder("KERNEL32.Sleep").unwrap(),("kernel32.dll".into(),Symbol::Name("Sleep".into())));
    assert_eq!(parse_native_forwarder("other.dll.#42").unwrap(),("other.dll".into(),Symbol::Ordinal(42)));
    assert!(parse_native_forwarder("other.#65536").is_err());
    assert!(parse_native_forwarder("other.").is_err());
    assert!(parse_native_forwarder("C:\\other.Func").is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="discovery-dispatch"))]
#[test]
fn native_optional_module_discovery_uses_only_local_files(){
    let root=std::env::temp_dir().join(format!("recoil-native-module-{}",std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let game=root.join("fixture.exe");
    std::fs::write(&game,b"synthetic").unwrap();
    let mut paths=vec![game.to_str().unwrap().to_owned()];
    append_local_messages(&mut paths).unwrap();
    assert_eq!(paths.len(),1);
    let messages=root.join("MESSAGES.DLL");
    std::fs::write(&messages,b"synthetic").unwrap();
    append_local_messages(&mut paths).unwrap();
    assert_eq!(paths.len(),2);
    assert_eq!(std::path::Path::new(&paths[1]),messages.canonicalize().unwrap());
    append_local_messages(&mut paths).unwrap();
    assert_eq!(paths.len(),2);
    std::fs::write(root.join("messages.dll"),b"ambiguous").unwrap();
    paths.truncate(1);
    assert!(append_local_messages(&mut paths).is_err());
    std::fs::remove_dir_all(root).unwrap();
}


// UI scale policy, independent of host window size and 3D projection.
// Percentage is explicit; original video modes retain retail layout.
#[allow(dead_code)]
pub(crate) fn ui_scale_percent(width: u32, height: u32, requested: u32) -> Result<u32, String> {
    if !(100..=300).contains(&requested) {
        return Err("UI scale must be between 100 and 300 percent".into());
    }
    let cap = if width <= 1024 && height <= 768 {
        100
    } else if height < 900 {
        100
    } else if height < 1440 {
        200
    } else if height < 2160 {
        250
    } else {
        300
    };
    Ok(requested.min(cap))
}

#[test]
fn ui_scale_policy_preserves_retail_and_caps_high_resolution() {
    for (w, h, cap) in [(640,480,100), (1024,768,100),
        (1280,720,100), (1280,800,100), (1920,1080,200),
        (2560,1440,250), (3840,2160,300)] {
        assert_eq!(ui_scale_percent(w,h,300).unwrap(),cap);
        assert_eq!(ui_scale_percent(w,h,100).unwrap(),100);
    }
    assert_eq!(ui_scale_percent(1920,1080,150).unwrap(),150);
    assert!(ui_scale_percent(1920,1080,99).is_err());
    assert!(ui_scale_percent(1920,1080,301).is_err());
}


// Scale both rectangle endpoints about an explicit layout anchor.
// Signed coordinates are retained until the existing clipping stage.
#[allow(dead_code)]
pub(crate) fn ui_scale_axis(start: i32, end: i32, anchor: i32, percent: u32) -> Result<(i32, i32), String> {
    if start > end || !(100..=300).contains(&percent) {
        return Err("invalid UI scale rectangle".into());
    }
    let transform = |value: i32| -> Result<i32, String> {
        let delta = (i64::from(value) - i64::from(anchor)) * i64::from(percent);
        let rounded = if delta < 0 { (delta - 50) / 100 } else { (delta + 50) / 100 };
        i32::try_from(i64::from(anchor) + rounded).map_err(|_| "UI coordinate overflow".into())
    };
    Ok((transform(start)?, transform(end)?))
}

#[test]
fn ui_scale_axis_preserves_anchors_and_signed_clipping() {
    assert_eq!(ui_scale_axis(10,110,0,200).unwrap(), (20,220));
    assert_eq!(ui_scale_axis(1810,1910,1920,200).unwrap(), (1700,1900));
    assert_eq!(ui_scale_axis(910,1010,960,200).unwrap(), (860,1060));
    assert_eq!(ui_scale_axis(970,1070,1080,200).unwrap(), (860,1060));
    assert_eq!(ui_scale_axis(-10,10,0,150).unwrap(), (-15,15));
    assert_eq!(ui_scale_axis(-1,1,0,150).unwrap(), (-2,2));
    assert_eq!(ui_scale_axis(17,29,960,100).unwrap(), (17,29));
    assert!(ui_scale_axis(10,0,0,200).is_err());
    assert!(ui_scale_axis(i32::MAX,i32::MAX,0,300).is_err());
}


// Semantic anchor points are explicit. The generic sprite dispatcher does not
// know the layout of its owner; for interior sprites preserve the local center,
// not an inferred screen quadrant. A small edge margin is the only provisional
// screen-relative hint. This remains an opt-in sprite experiment, not menu DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiAxisAnchor {
    Start,
    Center,
    End,
    LocalCenter,
}

fn ui_anchor_coordinate(start: i32, end: i32, limit: i32, anchor: UiAxisAnchor) -> i32 {
    match anchor {
        UiAxisAnchor::Start => 0,
        UiAxisAnchor::Center => limit / 2,
        UiAxisAnchor::End => limit,
        UiAxisAnchor::LocalCenter => start + (end - start) / 2,
    }
}

pub(crate) fn ui_anchored_rect(rect: (i32,i32,i32,i32), width: i32, height: i32, scale: u32,
    horizontal: UiAxisAnchor, vertical: UiAxisAnchor) -> Result<(i32,i32,i32,i32), String>
{
    let (l,t,r,b) = rect;
    if width <= 0 || height <= 0 || l < 0 || t < 0 || r > width || b > height || l >= r || t >= b {
        return Err("invalid UI sprite bounds".into());
    }
    let (l,r) = ui_scale_axis(l,r,ui_anchor_coordinate(l,r,width,horizontal),scale)?;
    let (t,b) = ui_scale_axis(t,b,ui_anchor_coordinate(t,b,height,vertical),scale)?;
    // Never translate a scaled rectangle to force it onto the screen. That
    // loses the layout anchor and can displace menu controls from hitboxes.
    if l < 0 || t < 0 || r > width || b > height {
        return Err("scaled sprite would exceed target".into());
    }
    Ok((l,t,r,b))
}

pub(crate) fn ui_sprite_rect(rect: (i32,i32,i32,i32), width: i32, height: i32, scale: u32)
    -> Result<(i32,i32,i32,i32), String>
{
    let (l,t,r,b) = rect;
    if width <= 0 || height <= 0 || l < 0 || t < 0 || r > width || b > height || l >= r || t >= b {
        return Err("invalid UI sprite bounds".into());
    }
    let edge = |start: i32, end: i32, limit: i32| {
        let far = limit - end;
        if start <= 32 && start < far { UiAxisAnchor::Start }
        else if far <= 32 && far < start { UiAxisAnchor::End }
        else { UiAxisAnchor::LocalCenter }
    };
    ui_anchored_rect(rect,width,height,scale,edge(l,r,width),edge(t,b,height))
}

#[test]
fn ui_sprite_rect_anchors_and_identity() {
    assert_eq!(ui_sprite_rect((10,970,110,1070),1920,1080,200).unwrap(),(20,860,220,1060));
    assert_eq!(ui_sprite_rect((1810,970,1910,1070),1920,1080,200).unwrap(),(1700,860,1900,1060));
    assert_eq!(ui_sprite_rect((910,10,1010,30),1920,1080,200).unwrap(),(860,20,1060,60));
    assert_eq!(ui_sprite_rect((17,29,100,80),1920,1080,100).unwrap(),(17,29,100,80));
}

#[test]
fn ui_sprite_rect_interior_trace_stays_near_original_position() {
    // Actual 1080p trace previously mapped this sprite to x=0, y=288.
    assert_eq!(ui_sprite_rect((412,414,559,443),1920,1080,200).unwrap(),(339,400,633,458));
    assert_eq!(ui_sprite_rect((141,231,314,248),1920,1080,200).unwrap(),(55,223,401,257));
    assert!(ui_sprite_rect((40,40,120,80),160,100,300).is_err());
    assert_eq!(ui_anchored_rect((910,10,1010,30),1920,1080,200,UiAxisAnchor::Center,UiAxisAnchor::Start).unwrap(),(860,20,1060,60));
    assert_eq!(ui_anchored_rect((1810,970,1910,1070),1920,1080,200,UiAxisAnchor::End,UiAxisAnchor::End).unwrap(),(1700,860,1900,1060));
}
