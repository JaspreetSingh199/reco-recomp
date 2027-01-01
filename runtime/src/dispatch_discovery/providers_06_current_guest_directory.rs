
fn current_guest_directory(crt: &CrtState) -> String {
    let Some(path) = crt.module_file_names.get(&crt.main_module_base) else {
        return "C:\\Recoil".to_owned();
    };
    let trimmed = path.trim_end_matches(['\\', '/']);
    let Some(separator) = trimmed.rfind(['\\', '/']) else {
        return "C:\\Recoil".to_owned();
    };
    let parent = &trimmed[..separator];
    if parent.len() == 2 && parent.as_bytes()[1] == b':' {
        return format!("{parent}\\");
    }
    if parent.is_empty() {
        return "\\".to_owned();
    }
    parent.to_owned()
}

// Scoped to the observed legacy codec system.ini registration path.
// Do not alter the user's installed game or any host system configuration.
fn edit_codec_profile(text:&str,section:&str,key:Option<&str>,value:Option<&str>)->Result<String,u32>{
    let safe=|s:&str,forbidden:&[char]|!s.is_empty()&&s.is_ascii()&&!s.contains(['\r','\n','\0'])&&!s.chars().any(|c|forbidden.contains(&c));
    if !text.is_ascii()||!safe(section,&['[',']'])||key.is_some_and(|s|!safe(s,&['=','[',']']))||
        value.is_some_and(|s|!s.is_ascii()||s.contains(['\r','\n','\0']))||key.is_none()&&value.is_some(){return Err(87);}
    let mut output=Vec::<String>::new();
    let mut active=false;let mut found_section=false;let mut wrote=false;
    for line in text.lines(){
        let trimmed=line.trim();
        if let Some(name)=trimmed.strip_prefix('[').and_then(|s|s.strip_suffix(']')){
            if active&&!wrote{
                if let (Some(k),Some(v))=(key,value){output.push(format!("{k}={v}"));}
                wrote=true;
            }
            active=name.trim().eq_ignore_ascii_case(section);
            found_section|=active;
            if active&&key.is_none(){continue;}
            output.push(line.to_owned());continue;
        }
        if active{
            if key.is_none(){continue;}
            if trimmed.split_once('=').is_some_and(|(lhs,_)|lhs.trim().eq_ignore_ascii_case(key.unwrap())){
                if !wrote{if let Some(v)=value{output.push(format!("{}={v}",key.unwrap()));}wrote=true;}
                continue;
            }
        }
        output.push(line.to_owned());
    }
    if let (Some(k),Some(v))=(key,value){
        if active&&!wrote{output.push(format!("{k}={v}"));}
        if !found_section{output.push(format!("[{section}]"));output.push(format!("{k}={v}"));}
    }
    let mut result=output.join("\r\n");
    if !result.is_empty(){result.push_str("\r\n");}
    Ok(result)
}
fn write_codec_profile(root:&Path,section:&str,key:Option<&str>,value:Option<&str>)->Result<(),u32>{
    std::fs::create_dir_all(root).map_err(|_|5u32)?;
    let root=root.canonicalize().map_err(|_|5u32)?;
    let parent=resolve_case_insensitive_path(&root,Path::new("Windows"));
    std::fs::create_dir_all(&parent).map_err(|_|5u32)?;
    let parent=parent.canonicalize().map_err(|_|5u32)?;
    if !parent.starts_with(&root){return Err(5);}
    let path=resolve_case_insensitive_path(&parent,Path::new("system.ini"));
    let existing=match std::fs::symlink_metadata(&path){
        Ok(m)=>{
            if !m.is_file()||m.len()>1024*1024{return Err(5);}
            std::fs::read_to_string(&path).map_err(|_|13u32)?
        }
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>String::new(),
        Err(_)=>return Err(5)
    };
    let edited=edit_codec_profile(&existing,section,key,value)?;
    if edited.len()>1024*1024{return Err(112);}
    let temporary=parent.join(format!(".recoil-system-{}.tmp",std::process::id()));
    let mut file=OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|_|5u32)?;
    let result=file.write_all(edited.as_bytes()).and_then(|_|file.sync_all());
    drop(file);
    let result=result.and_then(|_|std::fs::rename(&temporary,&path));
    if result.is_err(){let _=std::fs::remove_file(&temporary);return Err(5);}
    Ok(())
}

fn map_guest_path(path: &str) -> Option<PathBuf> {
    let root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    Some(resolve_case_insensitive_path(
        &root,
        &guest_relative_path(path)?,
    ))
}

fn create_guest_directory(path: &Path) -> Result<(), u32> {
    use std::io::ErrorKind;
    std::fs::create_dir(path).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => 183,
        ErrorKind::NotFound | ErrorKind::NotADirectory => 3,
        ErrorKind::PermissionDenied => 5,
        ErrorKind::InvalidInput => 123,
        ErrorKind::StorageFull => 112,
        _ => 31,
    })
}

fn open_guest_path(
    path: &str,
    mode_string: &str,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    open_guest_path_in_root(path, mode_string, asset_root, &temp_root)
}

fn open_guest_path_in_root(
    path: &str,
    mode_string: &str,
    asset_root: Option<&Path>,
    temp_root: &Path,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let Some(relative) = guest_relative_path(path) else {
        return Ok(None);
    };
    let temp_path = resolve_case_insensitive_path(temp_root, &relative);
    let mut host_path = temp_path.clone();
    let write_intent =
        mode_string.contains('w') || mode_string.contains('a') || mode_string.contains('+');
    // Read and append modes consume existing asset contents. Writable modes
    // must first create a private runtime copy; only plain reads may open the
    // retail asset directly.
    if (mode_string.contains('r') || mode_string.contains('a')) && !temp_path.exists() {
        if let Some(root) = asset_root {
            let candidate = resolve_case_insensitive_path(root, &relative);
            if candidate.is_file() {
                if write_intent {
                    if let Some(parent) = temp_path.parent() {
                        std::fs::create_dir_all(parent).map_err(|error| {
                            DispatchError::GuestIo(format!(
                                "cannot create runtime copy parent directory: {error}"
                            ))
                        })?;
                    }
                    std::fs::copy(&candidate, &temp_path).map_err(|error| {
                        DispatchError::GuestIo(format!(
                            "cannot copy asset into runtime filesystem for writing: {error}"
                        ))
                    })?;
                } else {
                    host_path = candidate;
                }
            }
        }
    }
    if let Some(parent) = host_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            DispatchError::GuestIo(format!("cannot create file parent directory: {error}"))
        })?;
    }
    let mut options = OpenOptions::new();
    let readable = mode_string.contains('r') || mode_string.contains('+');
    let writable =
        mode_string.contains('w') || mode_string.contains('a') || mode_string.contains('+');
    if mode_string.contains('r') {
        options.read(true);
    }
    if mode_string.contains('w') {
        options.write(true).create(true).truncate(true);
    }
    if mode_string.contains('a') {
        options.write(true).create(true).append(true);
    }
    if mode_string.contains('+') {
        options.read(true).write(true);
    }
    match options.open(&host_path) {
        Ok(file) => Ok(Some(OpenGuestFile {
            file,
            path: host_path,
            readable,
            writable,
            eof: false,
            error: false,
        })),
        Err(_) => Ok(None),
    }
}

fn open_guest_file(
    io: &dyn GuestIo,
    filename: u32,
    mode: u32,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let path = read_guest_string_raw(io, filename)?;
    let mode_string = read_guest_string_raw(io, mode)?;
    open_guest_path(&path, &mode_string, asset_root)
}

fn open_create_file(
    path: &str,
    desired_access: u32,
    disposition: u32,
    asset_root: Option<&Path>,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    open_create_file_in_root(path, desired_access, disposition, asset_root, &temp_root)
}

fn open_create_file_in_root(
    path: &str,
    desired_access: u32,
    disposition: u32,
    asset_root: Option<&Path>,
    temp_root: &Path,
) -> Result<Option<OpenGuestFile>, DispatchError> {
    let Some(relative) = guest_relative_path(path) else {
        return Ok(None);
    };
    let temp_path = resolve_case_insensitive_path(temp_root, &relative);
    let asset_path = asset_root.map(|root| resolve_case_insensitive_path(root, &relative));
    let temp_exists = temp_path.is_file();
    let asset_exists = asset_path
        .as_ref()
        .is_some_and(|candidate| candidate.is_file());
    let exists = temp_exists || asset_exists;
    const FILE_APPEND_DATA: u32 = 0x0000_0004;
    const WRITE_ACCESS_MASK: u32 = 0x4000_0000 // GENERIC_WRITE
        | 0x1000_0000 // GENERIC_ALL
        | 0x0200_0000 // MAXIMUM_ALLOWED (conservatively writable)
        | 0x0000_0002 // FILE_WRITE_DATA
        | FILE_APPEND_DATA;
    let want_read = desired_access & 0x8000_0000 != 0
        || desired_access & 0x1 != 0
        || desired_access & (0x1000_0000 | 0x0200_0000) != 0;
    let append_only = desired_access & FILE_APPEND_DATA != 0
        && desired_access & (WRITE_ACCESS_MASK & !FILE_APPEND_DATA) == 0;
    let want_write = desired_access & WRITE_ACCESS_MASK != 0;
    let create_parent = |target: &Path| -> Result<(), DispatchError> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                DispatchError::GuestIo(format!("cannot create parent directory: {error}"))
            })?;
        }
        Ok(())
    };
    match disposition {
        1 => {
            // CREATE_NEW
            if exists {
                return Ok(None);
            }
            create_parent(&temp_path)?;
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            if want_read {
                options.read(true);
            }
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: true,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        2 => {
            // CREATE_ALWAYS: create or truncate at temp path.
            create_parent(&temp_path)?;
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(true);
            if want_read {
                options.read(true);
            }
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: true,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        3 => {
            // OPEN_EXISTING
            if !exists {
                return Ok(None);
            }
            let target = if temp_exists {
                temp_path
            } else if want_write {
                let source = asset_path.as_ref().unwrap();
                create_parent(&temp_path)?;
                std::fs::copy(source, &temp_path).map_err(|error| {
                    DispatchError::GuestIo(format!(
                        "cannot copy asset into runtime filesystem for writing: {error}"
                    ))
                })?;
                temp_path
            } else {
                asset_path.unwrap()
            };
            let mut options = OpenOptions::new();
            options.read(want_read || !want_write);
            if want_write {
                options.write(true);
            }
            options.append(append_only);
            match options.open(&target) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: target,
                    readable: want_read || !want_write,
                    writable: want_write,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        4 => {
            // OPEN_ALWAYS: preserve existing contents or create.
            if !temp_exists && asset_exists {
                let source = asset_path.unwrap();
                create_parent(&temp_path)?;
                if want_write {
                    std::fs::copy(&source, &temp_path).map_err(|error| {
                        DispatchError::GuestIo(format!("cannot copy asset for write: {error}"))
                    })?;
                } else {
                    let file = std::fs::File::open(&source).map_err(|error| {
                        DispatchError::GuestIo(format!("cannot open asset: {error}"))
                    })?;
                    return Ok(Some(OpenGuestFile {
                        file,
                        path: source,
                        readable: true,
                        writable: false,
                        eof: false,
                        error: false,
                    }));
                }
            } else if !temp_exists {
                create_parent(&temp_path)?;
            } else if !want_write {
                let file = std::fs::File::open(&temp_path).map_err(|error| {
                    DispatchError::GuestIo(format!("cannot open file: {error}"))
                })?;
                return Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: true,
                    writable: false,
                    eof: false,
                    error: false,
                }));
            }
            let mut options = OpenOptions::new();
            options
                .read(want_read)
                .write(want_write)
                .append(append_only)
                .create(true);
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: want_write,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        5 => {
            // TRUNCATE_EXISTING: require an existing logical file, but truncate
            // only a runtime-owned copy when the source is a retail asset.
            if !exists {
                return Ok(None);
            }
            if !temp_exists && asset_exists {
                let source = asset_path.as_ref().unwrap();
                create_parent(&temp_path)?;
                std::fs::copy(source, &temp_path).map_err(|error| {
                    DispatchError::GuestIo(format!(
                        "cannot copy asset into runtime filesystem for truncation: {error}"
                    ))
                })?;
            } else {
                create_parent(&temp_path)?;
            }
            let mut options = OpenOptions::new();
            options.write(true).truncate(true);
            if want_read {
                options.read(true);
            }
            match options.open(&temp_path) {
                Ok(file) => Ok(Some(OpenGuestFile {
                    file,
                    path: temp_path,
                    readable: want_read,
                    writable: true,
                    eof: false,
                    error: false,
                })),
                Err(_) => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern = if pattern == "*.*" { "*" } else { pattern };
    let pattern_bytes = pattern.to_ascii_lowercase().into_bytes();
    let name_bytes = name.to_ascii_lowercase().into_bytes();
    let mut dp = vec![false; name_bytes.len() + 1];
    dp[0] = true;
    for &pc in &pattern_bytes {
        let mut next = vec![false; name_bytes.len() + 1];
        if pc == b'*' {
            next[0] = dp[0];
            for j in 1..=name_bytes.len() {
                next[j] = dp[j] || next[j - 1];
            }
        } else {
            for j in 1..=name_bytes.len() {
                next[j] = dp[j - 1] && (pc == b'?' || pc == name_bytes[j - 1]);
            }
        }
        dp = next;
    }
    dp[name_bytes.len()]
}

pub(crate) fn guest_file_attributes(path: &str, asset_root: Option<&Path>) -> u32 {
    const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
    let Some(relative) = guest_relative_path(path) else {
        return INVALID_FILE_ATTRIBUTES;
    };
    let temp_root = std::env::var("RECOIL_RUNTIME_FS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/recoil-runtime-fs"));
    let mut candidates = vec![resolve_case_insensitive_path(&temp_root, &relative)];
    if let Some(root) = asset_root {
        candidates.push(resolve_case_insensitive_path(root, &relative));
    }
    for candidate in candidates {
        if let Ok(metadata) = std::fs::metadata(&candidate) {
            return if metadata.is_dir() { 0x10 } else { 0x20 };
        }
    }
    INVALID_FILE_ATTRIBUTES
}
