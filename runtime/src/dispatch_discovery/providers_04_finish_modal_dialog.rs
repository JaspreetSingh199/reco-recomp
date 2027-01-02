pub(crate) fn finish_modal_dialog(crt:&mut CrtState){
    let Some(modal)=crt.modal_dialog.take() else{return;};
    destroy_dialog_subtree(crt,modal.hwnd);
    if modal.parent!=0&&crt.window_proc.contains_key(&modal.parent){crt.window_enabled.insert(modal.parent,modal.parent_enabled);}
    crt.focused_window=if crt.window_proc.contains_key(&modal.focus){modal.focus}else{0};
    crt.foreground_window=if crt.window_proc.contains_key(&modal.foreground){modal.foreground}else{0};
    crt.modal_dialog=crt.modal_owners.pop();
}
// Modal control updates share the exact state queried by SendMessageA,
// IsDlgButtonChecked and GetDlgItemInt. Programmatic changes do not emit
// notifications; the host event loop sends WM_COMMAND for user actions.
pub(crate) fn modal_combo_select(crt:&mut CrtState,hwnd:u32,index:usize)->bool{
    let Some(text)=crt.window_combo_items.get(&hwnd).and_then(|v|v.get(index)).cloned() else{return false;};
    let changed=crt.window_combo_selection.insert(hwnd,index)!=Some(index);
    crt.window_text.insert(hwnd,text);changed
}
// Auto-radio controls clear only radio siblings in their WS_GROUP span.
// Manual radio controls still notify their parent without changing selection.
pub(crate) fn modal_auto_radio_select(crt:&mut CrtState,hwnd:u32)->bool{
    let Some(&parent)=crt.window_parent.get(&hwnd)else{return false;};
    let radio=|h|crt.window_class.get(&h).is_some_and(|s|s=="button")&&
        matches!(crt.window_style.get(&h).copied().unwrap_or(0)&0xf,4|9);
    if !radio(hwnd)||crt.window_style.get(&hwnd).copied().unwrap_or(0)&0xf!=9{return false;}
    let siblings:Vec<_>=crt.window_parent.iter().filter_map(|(&h,&p)|(p==parent&&crt.window_proc.contains_key(&h)).then_some(h)).collect();
    let Some(index)=siblings.iter().position(|&h|h==hwnd)else{return false;};
    let group_start=|h|crt.window_style.get(&h).copied().unwrap_or(0)&0x0002_0000!=0;
    let first=(0..=index).rev().find(|&i|group_start(siblings[i])).unwrap_or(0);
    let last=(index+1..siblings.len()).find(|&i|group_start(siblings[i])).unwrap_or(siblings.len());
    let buttons:Vec<_>=siblings[first..last].iter().copied().filter(|&h|radio(h)).collect();
    for h in buttons{crt.window_button_checks.insert(h,u32::from(h==hwnd));}
    true
}
pub(crate) fn modal_numeric_key(crt:&mut CrtState,hwnd:u32,key:i32)->bool{
    let text=crt.window_text.entry(hwnd).or_default();
    if !text.is_ascii(){return false;}
    let len=text.len();
    let (a,b)=crt.window_edit_selection.get(&hwnd).copied().unwrap_or((len,len));
    let (mut a,mut b)=(a.min(len),b.min(len));
    if a>b{std::mem::swap(&mut a,&mut b);}
    let digit=match key {30..=38=>Some((b'1'+(key-30) as u8) as char),39|98=>Some('0'),
        89..=97=>Some((b'1'+(key-89) as u8) as char),_=>None};
    if let Some(ch)=digit{
        if len-(b-a)>=10{return false;}
        text.replace_range(a..b,&ch.to_string());a+=1;
    }else if key==42{
        if a==b{a=a.saturating_sub(1);}
        text.replace_range(a..b,"");
    }else if key==76{
        if a==b{b=(b+1).min(len);}
        text.replace_range(a..b,"");
    }else{
        let caret=match key{80=>a.saturating_sub(usize::from(a==b)),79=>(b+usize::from(a==b)).min(len),74=>0,77=>len,_=>return false};
        crt.window_edit_selection.insert(hwnd,(caret,caret));return false;
    }
    crt.window_edit_selection.insert(hwnd,(a,a));true
}
// Collect before mutating parent links. Nested modeless dialogs can own
// controls of their own; visit each descendant once even for a damaged cycle.
pub(crate) fn destroy_dialog_subtree(crt:&mut CrtState,hwnd:u32){
    let mut seen=BTreeSet::new();
    let mut windows=vec![hwnd];
    seen.insert(hwnd);
    let mut index=0;
    while index<windows.len(){
        let parent=windows[index];
        for (&child,&owner) in &crt.window_parent{
            if owner==parent&&seen.insert(child){windows.push(child);}
        }
        index+=1;
    }
    for window in windows.into_iter().rev(){destroy_window_state(crt,window);}
}
fn destroy_window_state(crt:&mut CrtState,hwnd:u32){
    // Window-owned DCs cannot survive their HWND. Memory DCs and selected
    // shared GDI objects remain independently owned.
    crt.modal_canvases.remove(&hwnd);
    crt.dialog_static_bitmaps.remove(&hwnd);
    crt.modal_invalid.remove(&hwnd);
    let retired:Vec<_>=crt.gdi_objects.iter().filter_map(|(&h,o)|matches!(o,GdiObject::Dc(dc) if dc.is_window_dc&&dc.hwnd==hwnd).then_some(h)).collect();
    for h in retired {crt.gdi_dc_brushes.remove(&h);crt.modal_paint_clips.remove(&h);}
    crt.paint_contexts.retain(|_,owner|*owner!=hwnd);
    crt.gdi_objects.retain(|_,object|!matches!(object,GdiObject::Dc(dc) if dc.is_window_dc&&dc.hwnd==hwnd));
    crt.window_proc.remove(&hwnd);
    crt.window_class.remove(&hwnd);
    crt.window_long
        .retain(|(candidate, _), _| *candidate != hwnd);
    crt.window_menu.remove(&hwnd);
    crt.window_text.remove(&hwnd);
    crt.window_button_checks.remove(&hwnd);
    crt.owner_items.remove(&hwnd);
    crt.window_combo_items.remove(&hwnd);
    crt.window_combo_selection.remove(&hwnd);
    crt.window_edit_selection.remove(&hwnd);
    crt.window_rect.remove(&hwnd);
    crt.window_parent.remove(&hwnd);
    crt.window_id.remove(&hwnd);
    crt.window_style.remove(&hwnd);
    crt.window_enabled.remove(&hwnd);
    crt.window_minimized.remove(&hwnd);
    crt.window_visible.remove(&hwnd);
    crt.hidden_dialogs.remove(&hwnd);
    crt.message_queue.retain(|message|message.hwnd!=hwnd);
    if crt.focused_window == hwnd {
        crt.focused_window = 0;
    }
    if crt.foreground_window == hwnd {
        crt.foreground_window = 0;
    }
}

fn resource_entry_matches(
    io: &dyn GuestIo,
    root_va: u32,
    name_field: u32,
    key: &ResourceKey,
) -> Result<bool, DispatchError> {
    let is_named = name_field & 0x8000_0000 != 0;
    match key {
        ResourceKey::Id(id) => Ok(!is_named && (name_field & 0xffff) == (*id & 0xffff)),
        ResourceKey::Name(expected) => {
            if !is_named {
                return Ok(false);
            }
            let name_offset = name_field & 0x7fff_ffff;
            let name_va = root_va
                .checked_add(name_offset)
                .ok_or_else(|| DispatchError::GuestIo("resource name VA overflow".into()))?;
            let length = io_u16(io, name_va)? as usize;
            if length > 512 {
                return Err(DispatchError::GuestIo("resource name too long".into()));
            }
            let bytes = io
                .read_bytes(
                    name_va
                        .checked_add(2)
                        .ok_or_else(|| DispatchError::GuestIo("resource name overflow".into()))?,
                    length * 2,
                )
                .map_err(DispatchError::GuestIo)?;
            let mut decoded = String::new();
            for pair in bytes.chunks_exact(2) {
                let unit = u16::from_le_bytes([pair[0], pair[1]]);
                if unit > 0x7f {
                    return Ok(false);
                }
                decoded.push((unit as u8).to_ascii_lowercase() as char);
            }
            Ok(decoded == *expected)
        }
    }
}

fn find_resource_directory_entry(
    io: &dyn GuestIo,
    root_va: u32,
    directory_va: u32,
    key: &ResourceKey,
) -> Result<Option<u32>, DispatchError> {
    let header = io
        .read_bytes(directory_va, 16)
        .map_err(DispatchError::GuestIo)?;
    let named = u16::from_le_bytes([header[12], header[13]]) as usize;
    let id_entries = u16::from_le_bytes([header[14], header[15]]) as usize;
    let total = named
        .checked_add(id_entries)
        .ok_or_else(|| DispatchError::GuestIo("resource entry count overflow".into()))?;
    if total > 65536 {
        return Err(DispatchError::GuestIo(
            "resource directory too large".into(),
        ));
    }
    for index in 0..total {
        let entry_va = directory_va
            .checked_add(16)
            .and_then(|value| value.checked_add((index * 8) as u32))
            .ok_or_else(|| DispatchError::GuestIo("resource entry address overflow".into()))?;
        let name_field = io_u32(io, entry_va)?;
        if resource_entry_matches(io, root_va, name_field, key)? {
            return Ok(Some(io_u32(
                io,
                entry_va
                    .checked_add(4)
                    .ok_or_else(|| DispatchError::GuestIo("resource entry overflow".into()))?,
            )?));
        }
    }
    Ok(None)
}

fn first_resource_leaf(
    io: &dyn GuestIo,
    root_va: u32,
    directory_va: u32,
    depth: u32,
) -> Result<Option<u32>, DispatchError> {
    if depth > 4 {
        return Err(DispatchError::GuestIo("resource tree too deep".into()));
    }
    let header = io
        .read_bytes(directory_va, 16)
        .map_err(DispatchError::GuestIo)?;
    let named = u16::from_le_bytes([header[12], header[13]]) as usize;
    let id_entries = u16::from_le_bytes([header[14], header[15]]) as usize;
    if named + id_entries == 0 {
        return Ok(None);
    }
    let offset_field = io_u32(
        io,
        directory_va
            .checked_add(16 + 4)
            .ok_or_else(|| DispatchError::GuestIo("resource entry overflow".into()))?,
    )?;
    if offset_field & 0x8000_0000 != 0 {
        let child = root_va
            .checked_add(offset_field & 0x7fff_ffff)
            .ok_or_else(|| DispatchError::GuestIo("resource child overflow".into()))?;
        first_resource_leaf(io, root_va, child, depth + 1)
    } else {
        Ok(Some(root_va.checked_add(offset_field).ok_or_else(
            || DispatchError::GuestIo("resource leaf overflow".into()),
        )?))
    }
}

fn find_pe_resource(
    io: &dyn GuestIo,
    module_base: u32,
    resource_type: &ResourceKey,
    resource_name: &ResourceKey,
) -> Result<Option<(u32, u32)>, DispatchError> {
    let pe_offset = io_u32(
        io,
        module_base
            .checked_add(0x3c)
            .ok_or_else(|| DispatchError::GuestIo("module base overflow".into()))?,
    )?;
    let optional = pe_offset
        .checked_add(module_base)
        .and_then(|value| value.checked_add(24))
        .ok_or_else(|| DispatchError::GuestIo("optional header overflow".into()))?;
    let magic = io_u16(io, optional)?;
    if magic != 0x10b {
        return Ok(None);
    }
    let resource_dir = optional
        .checked_add(96 + 2 * 8)
        .ok_or_else(|| DispatchError::GuestIo("data directory overflow".into()))?;
    let resource_rva = io_u32(io, resource_dir)?;
    if resource_rva == 0 {
        return Ok(None);
    }
    let root_va = module_base
        .checked_add(resource_rva)
        .ok_or_else(|| DispatchError::GuestIo("resource root overflow".into()))?;
    let Some(type_offset) = find_resource_directory_entry(io, root_va, root_va, resource_type)?
    else {
        return Ok(None);
    };
    if type_offset & 0x8000_0000 == 0 {
        return Ok(None);
    }
    let type_dir = root_va
        .checked_add(type_offset & 0x7fff_ffff)
        .ok_or_else(|| DispatchError::GuestIo("resource type overflow".into()))?;
    let Some(name_offset) = find_resource_directory_entry(io, root_va, type_dir, resource_name)?
    else {
        return Ok(None);
    };
    let name_dir = if name_offset & 0x8000_0000 != 0 {
        root_va
            .checked_add(name_offset & 0x7fff_ffff)
            .ok_or_else(|| DispatchError::GuestIo("resource name dir overflow".into()))?
    } else {
        root_va
            .checked_add(name_offset)
            .ok_or_else(|| DispatchError::GuestIo("resource leaf overflow".into()))?
    };
    let data_entry_va = if name_offset & 0x8000_0000 == 0 {
        name_dir
    } else {
        match first_resource_leaf(io, root_va, name_dir, 0)? {
            Some(value) => value,
            None => return Ok(None),
        }
    };
    let data_rva = io_u32(io, data_entry_va)?;
    let size = io_u32(
        io,
        data_entry_va
            .checked_add(4)
            .ok_or_else(|| DispatchError::GuestIo("resource data entry overflow".into()))?,
    )?;
    Ok(Some((data_rva, size)))
}

/// Narrow guest-memory interface exposed to runtime providers. Providers never
/// receive host pointers; all addresses are guest virtual addresses and are
/// checked by the CPU's unified memory accessors.
pub trait GuestIo {
    fn read_u32(&self, address: u32) -> Result<u32, String>;
    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), String>;
    /// Publish an interpreter provider identity as a callable guest pointer.
    /// The interpreter uses synthetic addresses unchanged; native adapters
    /// must translate them to executable ABI thunks before publication.
    fn write_provider_pointer(&mut self, address: u32, provider: u32) -> Result<(), String> {
        self.write_u32(address, provider)
    }
    fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), String>;
    fn read_bytes(&self, address: u32, length: usize) -> Result<Vec<u8>, String>;
    /// Synchronous read view; adapters without stable contiguous mappings retain
    /// the checked owned-copy implementation. Never retain across guest execution.
    fn read_bytes_view(&self, address: u32, length: usize) -> Result<std::borrow::Cow<'_, [u8]>, String> {
        self.read_bytes(address, length).map(std::borrow::Cow::Owned)
    }
    /// Checked read/modify/write for a synchronous, non-reentrant operation.
    /// The operation must validate its layout before changing any byte.
    fn update_bytes(&mut self, address: u32, length: usize,
        update: &mut dyn FnMut(&mut [u8]) -> Result<(), String>) -> Result<(), String> {
        let mut bytes = self.read_bytes(address, length)?;
        update(&mut bytes)?;
        self.write_bytes(address, &bytes)
    }
    /// Copy non-overlapping rows. Default adapters preserve checked row-by-row
    /// access; native can preflight the contiguous surface spans and avoid allocations.
    fn copy_rows(&mut self,source:u32,destination:u32,source_pitch:usize,destination_pitch:usize,row_bytes:usize,rows:usize)->Result<(),String>{
        for y in 0..rows {
            let address=|base:u32,pitch:usize| y.checked_mul(pitch).and_then(|n|u32::try_from(n).ok())
                .and_then(|n|base.checked_add(n)).ok_or("row copy address overflow");
            let bytes=self.read_bytes(address(source,source_pitch)?,row_bytes)?;
            self.write_bytes(address(destination,destination_pitch)?,&bytes)?;
        }
        Ok(())
    }
    fn allocate(&mut self, size: u32) -> Result<u32, String>;
    fn allocate_aligned(&mut self, size: u32, alignment: u32) -> Result<u32, String>;
    fn free(&mut self, address: u32) -> Result<(), String>;
    fn resize_allocation_in_place(&mut self, _address: u32, _size: u32) -> Result<bool, String> {
        Ok(false)
    }
    fn allocation_size(&self, address: u32) -> Result<u32, String>;
}

const MF_POPUP: u32 = 0x10;
const MF_CHECKED: u32 = 0x8;
const MF_END: u32 = 0x80;
const MF_BYPOSITION: u32 = 0x400;

fn parse_menu_level(
    io: &dyn GuestIo,
    cursor: &mut u32,
    end: u32,
    menus: &mut BTreeMap<u32, Menu>,
    next_handle: &mut u32,
    depth: u32,
) -> Result<Vec<MenuItem>, DispatchError> {
    if depth > 16 {
        return Err(DispatchError::GuestIo(
            "menu template nesting too deep".into(),
        ));
    }
    let mut items = Vec::new();
    while *cursor < end {
        if items.len() > 4096 {
            return Err(DispatchError::GuestIo("menu template too large".into()));
        }
        let flags = u32::from(io_u16(io, *cursor)?);
        let encoded_id_or_first_char = u32::from(io_u16(
            io,
            cursor
                .checked_add(2)
                .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?,
        )?);
        *cursor = cursor
            .checked_add(4)
            .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?;
        let is_popup = flags & MF_POPUP != 0;
        // In the classic MENU resource format, popup items have no command ID:
        // the second WORD is the first UTF-16 character of the popup label.
        let id = if is_popup {
            u32::MAX
        } else {
            encoded_id_or_first_char
        };
        let mut text = String::new();
        if is_popup {
            let first = encoded_id_or_first_char as u16;
            text.push(if first <= 0x7f {
                first as u8 as char
            } else {
                '?'
            });
        }
        loop {
            if *cursor + 1 >= end {
                return Err(DispatchError::GuestIo("unterminated menu string".into()));
            }
            let unit = io_u16(io, *cursor)?;
            *cursor = cursor
                .checked_add(2)
                .ok_or_else(|| DispatchError::GuestIo("menu template overflow".into()))?;
            if unit == 0 {
                break;
            }
            let ch = if unit <= 0x7f {
                unit as u8 as char
            } else {
                '?'
            };
            text.push(ch);
            if text.len() > 512 {
                return Err(DispatchError::GuestIo("menu string too long".into()));
            }
        }
        let submenu = if flags & MF_POPUP != 0 {
            let children = parse_menu_level(io, cursor, end, menus, next_handle, depth + 1)?;
            let handle = *next_handle;
            *next_handle = next_handle
                .checked_add(4)
                .ok_or_else(|| DispatchError::GuestIo("menu handle overflow".into()))?;
            menus.insert(handle, Menu { items: children });
            Some(handle)
        } else {
            None
        };
        items.push(MenuItem {
            id,
            flags: flags & !(MF_POPUP | MF_END),
            submenu,
            text,
        });
        if flags & MF_END != 0 {
            break;
        }
    }
    Ok(items)
}

fn read_guest_string_raw(io: &dyn GuestIo, address: u32) -> Result<String, DispatchError> {
    Ok(String::from_utf8_lossy(&read_guest_c_string_bytes(io, address)?).into_owned())
}

// MESSAGE_RESOURCE_DATA offsets and lengths are confined to the resource
// directory's reported size, including entries preceding the desired ID.
fn read_message_table_entry(io:&dyn GuestIo,data:u32,size:u32,id:u32)
    ->Result<Option<Vec<u8>>,DispatchError>{
    let invalid=||DispatchError::GuestIo("invalid message resource bounds".into());
    let addr=|offset:u32,length:u32|->Result<u32,DispatchError>{
        if offset.checked_add(length).is_none_or(|end|end>size){return Err(invalid());}
        let p=data.checked_add(offset).ok_or_else(invalid)?;
        p.checked_add(length).ok_or_else(invalid)?;
        Ok(p)
    };
    let count=io_u32(io,addr(0,4)?)?;
    if count>65536{return Err(invalid());}
    let table_end=4+count*12;
    addr(0,table_end)?;
    for index in 0..count{
        let block=addr(4+index*12,12)?;
        let low=io_u32(io,block)?;
        let high=io_u32(io,block+4)?;
        if low>high{return Err(invalid());}
        if id<low || id>high{continue;}
        let mut offset=io_u32(io,block+8)?;
        if offset<table_end{return Err(invalid());}
        for current in low..=id{
            let entry=addr(offset,4)?;
            let length=u32::from(io_u16(io,entry)?);
            let flags=io_u16(io,entry+2)?;
            if length<4{return Err(invalid());}
            addr(offset,length)?;
            if current==id{
                let bytes=io.read_bytes(entry+4,(length-4) as usize).map_err(DispatchError::GuestIo)?;
                if bytes.len()!=(length-4) as usize{return Err(invalid());}
                let text=if flags&1!=0{
                    if bytes.len()%2!=0{return Err(invalid());}
                    bytes.chunks_exact(2).map(|p|u16::from_le_bytes([p[0],p[1]]))
                        .take_while(|&u|u!=0).map(|u|if u<=0x7f{u as u8}else{b'?'}).collect()
                }else{bytes.into_iter().take_while(|&b|b!=0).collect()};
                return Ok(Some(text));
            }
            offset=offset.checked_add(length).ok_or_else(invalid)?;
        }
    }
    Ok(None)
}
