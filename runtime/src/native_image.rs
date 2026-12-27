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
    if !pages.get(image.entry_rva as usize / PAGE).is_some_and(|p| p & X != 0) {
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
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true)
            .open(output).map_err(|e| e.to_string())?;
        file.write_all(b"RN32").map_err(|e| e.to_string())?;
        for value in [image.preferred_base, image.entrypoint_va, image.bytes().len() as u32, pages.len() as u32] {
            file.write_all(&value.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        file.write_all(&pages).and_then(|_| file.write_all(image.bytes())).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
