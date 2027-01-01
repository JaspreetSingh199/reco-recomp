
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
