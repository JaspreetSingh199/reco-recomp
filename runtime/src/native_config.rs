//! Bounded import of explicitly supplied Windows registry configuration.
//! No host registry access, no default retail configuration.
use std::collections::BTreeMap;

pub(super) type RegistryKeys = BTreeMap<(u32,String),BTreeMap<String,(u32,Vec<u8>)>>;

fn quoted(input:&str)->Result<(String,&str),String>{
    let mut out=String::new();
    let mut chars=input.strip_prefix('"').ok_or("expected registry quoted string")?.char_indices();
    while let Some((i,c))=chars.next(){
        match c{
            '"'=>return Ok((out,&input[i+2..])),
            '\\'=>match chars.next(){
                Some((_,c @ ('\\'|'"')))=>out.push(c),
                _=>return Err("unsupported registry escape".into()),
            },
            _=>out.push(c),
        }
    }
    Err("unterminated registry string".into())
}

pub(super) fn parse_registry(bytes:&[u8])->Result<RegistryKeys,String>{
    if bytes.len()>4*1024*1024{return Err("registry import exceeds 4 MiB".into());}
    let text=if let Some(raw)=bytes.strip_prefix(&[0xff,0xfe]){
        if raw.len()%2!=0{return Err("odd UTF-16 registry length".into());}
        let words:Vec<u16>=raw.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect();
        String::from_utf16(&words).map_err(|_|"invalid UTF-16 registry")?
    }else{
        std::str::from_utf8(bytes.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(bytes))
            .map_err(|_|"registry import requires UTF-8 or UTF-16LE")?.to_owned()
    };
    let mut lines=text.lines();
    if !matches!(lines.next().map(str::trim),Some("Windows Registry Editor Version 5.00"|"REGEDIT4")){
        return Err("unrecognized registry header".into());
    }
    let mut keys=RegistryKeys::new();
    let mut current=None;
    let mut pending=String::new();
    for raw in lines{
        let line=raw.trim();
        if pending.is_empty() && (line.is_empty() || line.starts_with(';')){continue;}
        if let Some(part)=line.strip_suffix('\\'){
            pending.push_str(part);
            continue;
        }
        pending.push_str(line);
        let line=std::mem::take(&mut pending);
        if let Some(key)=line.strip_prefix('[').and_then(|s|s.strip_suffix(']')){
            if key.starts_with('-'){return Err("registry deletion is not supported".into());}
            let (hive,path)=key.split_once('\\').unwrap_or((key,""));
            let root=match hive.to_ascii_uppercase().as_str(){
                "HKEY_CLASSES_ROOT"=>0x80000000,"HKEY_CURRENT_USER"=>0x80000001,
                "HKEY_LOCAL_MACHINE"=>0x80000002,"HKEY_USERS"=>0x80000003,
                _=>return Err("unsupported registry hive".into()),
            };
            let mut name=String::new();
            for part in path.split('\\').filter(|s|!s.is_empty()){
                if !name.is_empty(){name.push('\\');}
                name.push_str(&part.to_ascii_lowercase());
                keys.entry((root,name.clone())).or_default();
            }
            let key=(root,name);
            keys.entry(key.clone()).or_default();
            current=Some(key);
            continue;
        }
        let key=current.clone().ok_or("registry value outside key")?;
        let (name,rest)=if let Some(rest)=line.strip_prefix('@'){(String::new(),rest)}
            else{quoted(&line)?};
        let raw=rest.strip_prefix('=').ok_or("missing registry value assignment")?.trim();
        let (kind,data)=if raw.starts_with('"'){
            let (value,tail)=quoted(raw)?;
            if !tail.trim().is_empty() || !value.is_ascii(){return Err("registry ANSI string must be ASCII".into());}
            let mut bytes=value.into_bytes();bytes.push(0);(1,bytes)
        }else if let Some(hex)=raw.strip_prefix("dword:"){
            if hex.len()!=8{return Err("invalid registry DWORD".into());}
            (4,u32::from_str_radix(hex,16).map_err(|_|"invalid registry DWORD")?.to_le_bytes().to_vec())
        }else{
            let (kind,hex)=if let Some(hex)=raw.strip_prefix("hex:"){(3,hex)}
                else if let Some(rest)=raw.strip_prefix("hex("){
                    let (kind,hex)=rest.split_once("):").ok_or("invalid registry hex type")?;
                    (u32::from_str_radix(kind,16).map_err(|_|"invalid registry hex type")?,hex)
                }else{return Err("unsupported registry value type".into());};
            let data:Vec<u8>=if hex.trim().is_empty(){vec![]}else{
                hex.split(',').map(|b|{
                    let b=b.trim();
                    if b.len()!=2{return Err("invalid registry byte".to_string());}
                    u8::from_str_radix(b,16).map_err(|_|"invalid registry byte".into())
                }).collect::<Result<_,String>>()?
            };
            if matches!(kind,1|2|7){
                if data.len()%2!=0{return Err("odd registry string bytes".into());}
                let mut ansi=Vec::new();
                for pair in data.chunks_exact(2){
                    let word=u16::from_le_bytes([pair[0],pair[1]]);
                    if word>127{return Err("registry ANSI string must be ASCII".into());}
                    ansi.push(word as u8);
                }
                (kind,ansi)
            }else{(kind,data)}
        };
        keys.get_mut(&key).unwrap().insert(name.to_ascii_lowercase(),(kind,data));
    }
    if !pending.is_empty(){return Err("unterminated registry continuation".into());}
    Ok(keys)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn native_registry_import_utf16_and_typed_values(){
        let fixture="Windows Registry Editor Version 5.00\r\n\r\n[HKEY_LOCAL_MACHINE\\Software\\Fixture]\r\n\"Name\"=\"a\\\\b\"\r\n\"Mode\"=dword:0000002a\r\n\"Bytes\"=hex:01,02,\\\r\n  03\r\n@=hex(2):41,00,00,00\r\n";
        let bytes:Vec<u8>=[0xff,0xfe].into_iter().chain(fixture.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let keys=parse_registry(&bytes).unwrap();
        let values=&keys[&(0x80000002,"software\\fixture".into())];
        assert_eq!(values["name"],(1,b"a\\b\0".to_vec()));
        assert_eq!(values["mode"],(4,42u32.to_le_bytes().to_vec()));
        assert_eq!(values["bytes"],(3,vec![1,2,3]));
        assert_eq!(values[""],(2,b"A\0".to_vec()));
        assert!(keys.contains_key(&(0x80000002,"software".into())));
        assert!(parse_registry(b"REGEDIT4\n[-HKEY_CURRENT_USER\\Example]\n").is_err());
    }
}
