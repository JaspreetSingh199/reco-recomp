#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn load_rn32(memory:&mut live::LiveMemory,path:&str)->Result<(u32,u32),String>{
    use std::io::Read;
    let mut file=std::fs::File::open(path).map_err(|e|e.to_string())?;
    let mut header=[0u8;20];
    file.read_exact(&mut header).map_err(|e|e.to_string())?;
    if &header[..4]!=b"RN32"{return Err("invalid RN32 magic".into());}
    let word=|i:usize|u32::from_le_bytes(header[i..i+4].try_into().unwrap());
    let (base,entry,size,count)=(word(4),word(8),word(12),word(16));
    if size==0 || size>512*1024*1024 || size%4096!=0 || count!=size/4096 ||
        base.checked_add(size).is_none() || entry<base || entry-base>=size {
        return Err("invalid RN32 layout".into());
    }
    if file.metadata().map_err(|e|e.to_string())?.len()!=20+count as u64+size as u64{
        return Err("invalid RN32 file length".into());
    }
    let mut pages=vec![0;count as usize];
    file.read_exact(&mut pages).map_err(|e|e.to_string())?;
    if pages[((entry-base)/4096) as usize]&4==0{return Err("RN32 entry not executable".into());}
    let mut bytes=vec![0;size as usize];
    file.read_exact(&mut bytes).map_err(|e|e.to_string())?;
    memory.map_image(base,&bytes,&pages)?;
    Ok((base,entry))
}
#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn inspect_rn32(paths:&[String])->Result<(),String>{
    if paths.is_empty(){return Err("native-map requires RN32 images".into());}
    let mut memory=live::LiveMemory::default();
    for path in paths {
        let (base,entry)=load_rn32(&mut memory,path)?;
        println!("NATIVE_RUST_MAP base={base:08x} entry={entry:08x}");
    }
    println!("NATIVE_RUST_MAP_OK images={} execution=disabled",paths.len());
    Ok(())
}

