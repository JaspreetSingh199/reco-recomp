
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCall {
    pub target: u32,
    pub arguments: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCreation {
    pub hwnd: u32,
    pub create_struct: u32,
    pub hook_call: Option<GuestCall>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderReturn {
    Void,
    GuestPointer(u32),
    U32(u32),
    VfwDriverCall(crate::vfw::VfwDriverCall),
    VfwClose(u32),
    VfwFrame(crate::vfw::VfwFrameCall),
    GuestCallSequence {
        calls: Vec<GuestCall>,
        final_eax: Option<u32>,
    },
    WindowCreation(WindowCreation),
    Thread(ThreadAction),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadAction {
    Create {
        stack_size: u32,
        entry: u32,
        parameter: u32,
        suspended: bool,
        id_out: u32,
    },
    Resume(u32),
    Exit(u32),
    Sleep(u32),
    EnterCriticalSection(u32),
    LeaveCriticalSection(u32),
    DeleteCriticalSection(u32),
}

fn standard_handle_index(identifier: u32) -> Option<usize> {
    match identifier as i32 {
        -10 => Some(0),
        -11 => Some(1),
        -12 => Some(2),
        _ => None,
    }
}

const VIRTUAL_PAGE_SIZE: u32 = 0x1000;
const VIRTUAL_ALLOCATION_GRANULARITY: u32 = 0x10000;

fn round_up_u32(value: u32, alignment: u32) -> Option<u32> {
    debug_assert!(alignment.is_power_of_two());
    value
        .checked_add(alignment.checked_sub(1)?)
        .map(|rounded| rounded & !(alignment - 1))
}

fn virtual_region_base_for_range(crt: &CrtState, address: u32, size: u32) -> Option<u32> {
    let end = address.checked_add(size)?;
    crt.virtual_allocations.iter().find_map(|(base, region)| {
        let reserved_end = base.checked_add(region.reserved_size)?;
        (address >= *base && end <= reserved_end).then_some(*base)
    })
}

fn io_u16(io: &dyn GuestIo, address: u32) -> Result<u16, DispatchError> {
    let bytes = io.read_bytes(address, 2).map_err(DispatchError::GuestIo)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn io_u32(io: &dyn GuestIo, address: u32) -> Result<u32, DispatchError> {
    let bytes = io.read_bytes(address, 4).map_err(DispatchError::GuestIo)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_guest_ascii(io: &dyn GuestIo, address: u32) -> Result<String, DispatchError> {
    let mut bytes = Vec::new();
    let mut cursor = address;
    loop {
        let byte = io.read_bytes(cursor, 1).map_err(DispatchError::GuestIo)?[0];
        if byte == 0 {
            break;
        }
        bytes.push(byte.to_ascii_lowercase());
        cursor = cursor
            .checked_add(1)
            .ok_or_else(|| DispatchError::GuestIo("guest string overflow".into()))?;
        if bytes.len() > 1024 {
            return Err(DispatchError::GuestIo("guest string too long".into()));
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Implements FindWindowA over the guest-owned USER32 window registry.
/// Only top-level windows participate; null class/title arguments are wildcards.
fn find_window_a(
    crt: &CrtState,
    io: &dyn GuestIo,
    class_pointer: u32,
    title_pointer: u32,
) -> Result<u32, DispatchError> {
    let class_name = if class_pointer == 0 {
        None
    } else if class_pointer < 0x1_0000 {
        match crt
            .window_classes
            .iter()
            .find(|(_, class)| class.atom == class_pointer)
        {
            Some((name, _)) => Some(name.clone()),
            None => return Ok(0),
        }
    } else {
        Some(read_guest_ascii(io, class_pointer)?)
    };
    let title = if title_pointer == 0 {
        None
    } else {
        Some(read_guest_ascii(io, title_pointer)?)
    };

    Ok(crt
        .window_proc
        .keys()
        .copied()
        .find(|hwnd| {
            // FindWindow searches top-level windows. An owned top-level
            // window may have an owner handle; only WS_CHILD excludes it.
            if crt.window_style.get(hwnd).copied().unwrap_or(0) & 0x4000_0000 != 0 {
                return false;
            }
            if let Some(expected) = &class_name {
                if !crt
                    .window_class
                    .get(hwnd)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
                {
                    return false;
                }
            }
            if let Some(expected) = &title {
                if !crt
                    .window_text
                    .get(hwnd)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
                {
                    return false;
                }
            }
            true
        })
        .unwrap_or(0))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ResourceKey {
    Id(u32),
    Name(String),
}

impl ResourceKey {
    fn from_guest(io: &dyn GuestIo, value: u32) -> Result<Self, DispatchError> {
        if value < 0x1_0000 {
            Ok(ResourceKey::Id(value))
        } else {
            Ok(ResourceKey::Name(read_guest_ascii(io, value)?))
        }
    }
}

#[derive(Debug,PartialEq,Eq)]
struct HiddenDialogControl {
    style:u32, ex_style:u32, rect:[i16;4], id:u32, class:String, text:String, bitmap:Option<ResourceKey>,
}
#[derive(Debug,PartialEq,Eq)]
struct HiddenDialogTemplate {
    style:u32, ex_style:u32, rect:[i16;4], text:String, controls:Vec<HiddenDialogControl>,
}
fn parse_hidden_dialog_template(bytes:&[u8])->Option<HiddenDialogTemplate>{parse_dialog_template(bytes,false)}
fn parse_dialog_template(bytes:&[u8],modal:bool)->Option<HiddenDialogTemplate>{
    struct Reader<'a>{b:&'a[u8],p:usize}
    impl Reader<'_>{
        fn word(&mut self)->Option<u16>{let v=u16::from_le_bytes(self.b.get(self.p..self.p.checked_add(2)?)?.try_into().ok()?);self.p+=2;Some(v)}
        fn dword(&mut self)->Option<u32>{let a=self.word()?;Some(u32::from(a)|(u32::from(self.word()?)<<16))}
        fn rect(&mut self)->Option<[i16;4]>{Some([self.word()? as i16,self.word()? as i16,self.word()? as i16,self.word()? as i16])}
        fn field(&mut self)->Option<(Option<u16>,String)>{
            let mut w=self.word()?;
            if w==0xffff{return Some((Some(self.word()?),String::new()));}
            let mut words=Vec::new();
            while w!=0{if words.len()>=1024{return None;}words.push(w);w=self.word()?;}
            Some((None,String::from_utf16(&words).ok()?))
        }
    }
    let mut r=Reader{b:bytes,p:0};
    let style=r.dword()?;let ex_style=r.dword()?;let count=r.word()?;
    // Standard, initially hidden WS_CHILD templates only. No host modal
    // surface or extended template is fabricated.
    if count>128||(if modal{style&0x40000000!=0}else{style&0x50000000!=0x40000000}){return None;}
    let rect=r.rect()?;
    if r.field()? != (None,String::new())||r.field()? != (None,String::new()){return None;}
    let (ordinal,text)=r.field()?;if ordinal.is_some(){return None;}
    if style&0x40!=0{
        // Verified codec property pages use this classic font. The virtual
        // dialog-unit geometry below is deterministic, not host DPI dependent.
        if r.word()?!=8||r.field()? != (None,"MS Sans Serif".to_string()){return None;}
    }
    let mut controls=Vec::with_capacity(count as usize);
    for _ in 0..count{
        r.p=r.p.checked_add(3)?&!3;
        let style=r.dword()?;let ex_style=r.dword()?;let rect=r.rect()?;let id=u32::from(r.word()?);
        let(class,_)=r.field()?;
        let class=match class?{0x80=>"button",0x81=>"edit",0x82=>"static",0x83=>"listbox",0x84=>"scrollbar",0x85=>"combobox",_=>return None};
        let(ordinal,text)=r.field()?;
        if modal&&(ordinal.is_some()||match class {
            "button"=>!matches!(style&0xf,0|1|3|7|0xb),
            "static"=>!matches!(style&0x1f,0|1|2|0xd),
            "combobox"=>!modal_standard_combo(style),
            // Bounded opaque owner list only. Native scrollbar and multi-column
            // presentation are not implemented; do not admit those templates.
            "listbox"=>style&0x4030_0000!=0x4000_0000||!modal_owner_list_style(style),
            "edit"=>style&0x2000==0||style&0x4!=0, // single-line ES_NUMBER
            _=>true,
        }){return None;}
        let bitmap=if class=="static"&&style&0x1f==0xe{
            ordinal.map(|v|ResourceKey::Id(u32::from(v))).or_else(||(!text.is_empty()).then(||ResourceKey::Name(text.clone())))
        }else{None};
        let text=ordinal.map_or(text,|v|format!("#{v}"));
        if r.word()?!=0{return None;}
        controls.push(HiddenDialogControl{style,ex_style,rect,id,class:class.into(),text,bitmap});
    }
    Some(HiddenDialogTemplate{style,ex_style,rect,text,controls})
}
fn create_hidden_dialog(crt:&mut CrtState,io:&dyn GuestIo,template:HiddenDialogTemplate,parent:u32,module:u32,proc:u32,param:u32)->Option<(u32,GuestCall)>{
    if parent==0{return None;}
    create_dialog_state(crt,io,template,parent,module,proc,param)
}
fn create_dialog_state(crt:&mut CrtState,io:&dyn GuestIo,template:HiddenDialogTemplate,parent:u32,module:u32,proc:u32,param:u32)->Option<(u32,GuestCall)>{
    if proc==0||(parent!=0&&!crt.window_proc.contains_key(&parent)){return None;}
    let hwnd=crt.next_object_handle;
    let end=hwnd.checked_add(4*(1+template.controls.len() as u32))?;
    if hwnd==0||(hwnd..end).step_by(4).any(|h|crt.window_proc.contains_key(&h)){return None;}
    crt.next_object_handle=end;
    // Classic virtual 8pt dialog base units; no host GUI is implied.
    let geometry=|r:[i16;4]|{let x=i32::from(r[0])*6/4;let y=i32::from(r[1])*13/8;(x,y,x+i32::from(r[2])*6/4,y+i32::from(r[3])*13/8)};
    let insert=|crt:&mut CrtState,h,owner,style,ex_style,rect,class:String,text:String,target|{
        crt.window_proc.insert(h,target);crt.window_class.insert(h,class);
        crt.window_parent.insert(h,owner);crt.window_style.insert(h,style);
        crt.window_long.insert((h,-20),ex_style);crt.window_long.insert((h,-6),module);
        crt.window_rect.insert(h,geometry(rect));crt.window_text.insert(h,text);
        crt.window_enabled.insert(h,style&0x08000000==0);crt.window_visible.insert(h,style&0x10000000!=0);
        crt.window_minimized.insert(h,false);
    };
    insert(crt,hwnd,parent,template.style,template.ex_style,template.rect,"#32770".into(),template.text,proc);
    let mut first=0;
    for (i,control) in template.controls.into_iter().enumerate(){
        let h=hwnd+4*(i as u32+1);
        let style=control.style;
        insert(crt,h,hwnd,style,control.ex_style,control.rect,control.class,control.text,0x7ffe0254);
        if first==0&&style&0x10010000==0x10010000&&style&0x08000000==0{first=h;}
        // ID is the child control's numeric identifier, not a menu handle.
        crt.window_id.insert(h,control.id);
        if let Some(key)=control.bitmap{
            let used:usize=crt.dialog_static_bitmaps.values().map(|c|c.pixels.len()).sum();
            if let Some(bitmap)=dialog_static_bitmap(io,module,&key,(16*1024*1024usize).saturating_sub(used)){
                crt.dialog_static_bitmaps.insert(h,bitmap);
            }
        }
    }
    crt.hidden_dialogs.insert(hwnd);
    Some((hwnd,GuestCall{target:proc,arguments:vec![hwnd,0x110,first,param]}))
}

#[derive(Debug)]
pub(crate) struct ModalDialog{
    pub hwnd:u32,
    pub result:Option<u32>,
    parent:u32,
    parent_enabled:bool,
    focus:u32,
    foreground:u32,
}
// Retained client-coordinate BGRA drawing, separate from DirectDraw. A zero
// alpha byte means untouched; GDI text and SRCCOPY publish opaque pixels.
#[derive(Debug)]
struct ModalCanvas {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct ModalInvalid { rect:(i32,i32,i32,i32), erase:bool }
fn modal_client_rect(crt:&CrtState,hwnd:u32)->Option<(i32,i32,i32,i32)> {
    let &(l,t,r,b)=crt.window_rect.get(&hwnd)?;
    Some((0,0,r.checked_sub(l)?.max(0),b.checked_sub(t)?.max(0)))
}
fn modal_intersect(a:(i32,i32,i32,i32),b:(i32,i32,i32,i32))->(i32,i32,i32,i32) {
    (a.0.max(b.0),a.1.max(b.1),a.2.min(b.2),a.3.min(b.3))
}
fn modal_invalidate(crt:&mut CrtState,hwnd:u32,rect:Option<(i32,i32,i32,i32)>,erase:bool) {
    let Some(client)=modal_client_rect(crt,hwnd) else{return;};
    let rect=modal_intersect(rect.unwrap_or(client),client);
    if rect.0>=rect.2||rect.1>=rect.3{return;}
    crt.modal_invalid.entry(hwnd).and_modify(|p|{
        p.rect=(p.rect.0.min(rect.0),p.rect.1.min(rect.1),p.rect.2.max(rect.2),p.rect.3.max(rect.3));
        p.erase|=erase;
    }).or_insert(ModalInvalid{rect,erase});
    if !crt.message_queue.iter().any(|m|m.hwnd==hwnd&&m.message==0xf){
        push_guest_message(crt,hwnd,0xf,0,0);
    }
}
fn modal_validate(crt:&mut CrtState,hwnd:u32) {
    crt.message_queue.retain(|m|m.hwnd!=hwnd||m.message!=0xf);
    if let Some(p)=crt.modal_invalid.remove(&hwnd){
        if p.erase {
            if let Some(c)=crt.modal_canvases.get_mut(&hwnd){
                let (l,t,r,b)=modal_intersect(p.rect,(0,0,c.width,c.height));
                if l<r&&t<b{
                    for y in t..b{
                        let start=(y as usize*c.width as usize+l as usize)*4;
                        c.pixels[start..start+(r-l) as usize*4].fill(0);
                    }
                }
            }
        }
    }
}
// Built-in controls are already rendered by the host. Subclassed children
// and the dialog root use their actual guest window procedure instead.
pub(crate) fn modal_paint_callback(crt:&mut CrtState,hwnd:u32)->Option<u32>{
    let target=crt.window_proc.get(&hwnd).copied()?;
    if target==0x7ffe0254 {
        // Only the owner-draw callback may consume its invalid region.
        // A queued WM_PAINT can arrive after a sibling invalidates it.
        if modal_builtin_owner_draw(crt,hwnd){return None;}
        modal_validate(crt,hwnd);
        None
    } else {Some(target)}
}
// Follow real child links only: an owned popup is not a child client.
pub(crate) fn modal_window_belongs_to(crt:&CrtState,root:u32,mut hwnd:u32)->bool{
    for _ in 0..=crt.window_proc.len(){
        if !crt.window_proc.contains_key(&hwnd){return false;}
        if hwnd==root{return true;}
        if crt.window_style.get(&hwnd).copied().unwrap_or(0)&0x4000_0000==0{return false;}
        let Some(&parent)=crt.window_parent.get(&hwnd) else{return false;};
        hwnd=parent;
    }
    false
}
fn modal_owns_window(crt: &CrtState, hwnd: u32) -> bool {
    crt.modal_dialog.iter().chain(crt.modal_owners.iter()).any(|m|
        modal_window_belongs_to(crt,m.hwnd,hwnd))
}
// Visible descendant bounds in root-client coordinates, clipped against
// every intervening client. Keep the unclipped origin for text/layout.
pub(crate) fn modal_descendant_geometry(crt:&CrtState,root:u32,hwnd:u32)
    ->Option<((i32,i32,i32,i32),(i32,i32,i32,i32),bool)>{
    if hwnd==root||!modal_window_belongs_to(crt,root,hwnd){return None;}
    let root_origin=window_screen_origin(crt,root)?;
    let mut current=hwnd;
    let mut clip=modal_client_rect(crt,root)?;
    let mut bounds=None;
    let mut enabled=true;
    while current!=root{
        if !crt.window_visible.get(&current).copied().unwrap_or(false){return None;}
        enabled &= crt.window_enabled.get(&current).copied().unwrap_or(true);
        let (sx,sy)=window_screen_origin(crt,current)?;
        let (x,y)=(sx.checked_sub(root_origin.0)?,sy.checked_sub(root_origin.1)?);
        let (_,_,w,h)=modal_client_rect(crt,current)?;
        let rect=(x,y,x.checked_add(w)?,y.checked_add(h)?);
        if bounds.is_none(){bounds=Some(rect);}
        clip=modal_intersect(clip,rect);
        if clip.0>=clip.2||clip.1>=clip.3{return None;}
        current=*crt.window_parent.get(&current)?;
    }
    Some((bounds?,clip,enabled))
}
pub(crate) fn take_modal_message(crt:&mut CrtState,root:u32)->Option<GuestMessage>{
    let i=crt.message_queue.iter().position(|m|m.hwnd==root||
        (modal_window_belongs_to(crt,root,m.hwnd)&&
            (m.message==0xf||(m.message==0x111&&crt.window_proc.get(&m.hwnd).is_some_and(|&proc|proc!=0&&proc!=0x7ffe0254)))))?;
    crt.message_queue.remove(i)
}
// Geometry changes must update retained drawing and invalid regions
// together. Preserve overlapping client pixels on no-redraw resize, and
// never leave a stale oversized BeginPaint rectangle or queued WM_PAINT.
fn modal_geometry_changed(crt:&mut CrtState,hwnd:u32,old:(i32,i32,i32,i32),repaint:bool){
    let Some(client)=modal_client_rect(crt,hwnd) else{return;};
    let resized=old.2.checked_sub(old.0)!=Some(client.2)||old.3.checked_sub(old.1)!=Some(client.3);
    if resized {
        if let Some(previous)=crt.modal_canvases.remove(&hwnd){
            if let Some(canvas)=modal_canvas(crt,hwnd){
                let width=previous.width.min(canvas.width) as usize*4;
                for row in 0..previous.height.min(canvas.height) as usize{
                    let source=row*previous.width as usize*4;
                    let dest=row*canvas.width as usize*4;
                    canvas.pixels[dest..dest+width].copy_from_slice(&previous.pixels[source..source+width]);
                }
            }
        }
    }
    if let Some(p)=crt.modal_invalid.get_mut(&hwnd){
        p.rect=modal_intersect(p.rect,client);
        if p.rect.0>=p.rect.2||p.rect.1>=p.rect.3{
            crt.modal_invalid.remove(&hwnd);
            crt.message_queue.retain(|m|m.hwnd!=hwnd||m.message!=0xf);
        }
    }
    for (hdc,clip) in &mut crt.modal_paint_clips{
        if crt.paint_contexts.get(hdc)==Some(&hwnd){*clip=modal_intersect(*clip,client);}
    }
    if repaint{modal_invalidate(crt,hwnd,None,true);}
}
fn modal_update_paint(crt:&mut CrtState,hwnd:u32)->Option<ProviderReturn>{
    if !modal_owns_window(crt,hwnd)||!crt.modal_invalid.contains_key(&hwnd){return None;}
    if modal_builtin_owner_draw(crt,hwnd){return None;} // Native modal loop owns DRAWITEMSTRUCT.
    crt.message_queue.retain(|m|m.hwnd!=hwnd||m.message!=0xf);
    modal_paint_callback(crt,hwnd).map(|target|ProviderReturn::GuestCallSequence{
        calls:vec![GuestCall{target,arguments:vec![hwnd,0xf,0,0]}],final_eax:Some(1)})
}

fn modal_canvas(crt: &mut CrtState, hwnd: u32) -> Option<&mut ModalCanvas> {
    if !modal_owns_window(crt, hwnd) { return None; }
    let (l,t,r,b) = *crt.window_rect.get(&hwnd)?;
    let width = r.checked_sub(l)?;
    let height = b.checked_sub(t)?;
    if !(1..=1024).contains(&width) || !(1..=1024).contains(&height) { return None; }
    if crt.modal_canvases.get(&hwnd).is_some_and(|c| c.width != width || c.height != height) {
        crt.modal_canvases.remove(&hwnd);
    }
    let length = width as usize * height as usize * 4;
    if !crt.modal_canvases.contains_key(&hwnd) {
        let used: usize = crt.modal_canvases.values().map(|c| c.pixels.len()).sum();
        if used + length > 16 * 1024 * 1024 { return None; }
        crt.modal_canvases.insert(hwnd, ModalCanvas{width,height,pixels:vec![0;length]});
    }
    crt.modal_canvases.get_mut(&hwnd)
}
// The host supplies the current panel/control geometry. Intersect the target
// with both its parent client and the host framebuffer before indexing.
pub(crate) fn composite_modal_canvas(crt: &CrtState, hwnd: u32, dest: &mut [u8],
    size: (i32,i32), origin: (i32,i32), scale: i32, clip: (i32,i32,i32,i32)) {
    let (w,h) = size;
    if scale <= 0 || w <= 0 || h <= 0 ||
        (w as usize).checked_mul(h as usize).and_then(|n|n.checked_mul(4)) != Some(dest.len()) { return; }
    let (ox,oy) = origin;
    // Resource bitmap is static control content, not erasable GDI paint.
    for canvas in crt.dialog_static_bitmaps.get(&hwnd).into_iter().chain(crt.modal_canvases.get(&hwnd)){
    let l=clip.0.max(ox).max(0);
    let t=clip.1.max(oy).max(0);
    let r=clip.2.min(ox.saturating_add(canvas.width.saturating_mul(scale))).min(w);
    let b=clip.3.min(oy.saturating_add(canvas.height.saturating_mul(scale))).min(h);
    for y in t..b {
        for x in l..r {
            let sx=(i64::from(x)-i64::from(ox))/i64::from(scale);
            let sy=(i64::from(y)-i64::from(oy))/i64::from(scale);
            let at=(sy as usize*canvas.width as usize+sx as usize)*4;
            let p=&canvas.pixels[at..at+4];
            if p[3]!=0 {
                let out=(y as usize*w as usize+x as usize)*4;
                dest[out..out+4].copy_from_slice(p);
            }
        }
    }
    }
}
/// The real modal loop runs only with a native interactive host. Reject
/// unsupported controls before publishing HWNDs or invoking guest code.
pub(crate) fn begin_modal_dialog(crt:&mut CrtState,io:&dyn GuestIo,args:&[u32])->Result<GuestCall,u32>{
    // Permit the codec's owned About modal while its configuration
    // modal remains active. No arbitrary unrelated modal or unbounded
    // recursive guest/host call stack.
    if let Some(active)=crt.modal_dialog.as_ref(){
        if args[2]!=active.hwnd||active.result.is_some()||crt.modal_owners.len()>=3{return Err(50);}
    }
    let module=if args[0]==0{crt.main_module_base}else{args[0]};
    if module==0||args[3]==0||(args[2]!=0&&!crt.window_proc.contains_key(&args[2])){return Err(87);}
    let key=ResourceKey::from_guest(io,args[1]).map_err(|_|87u32)?;
    let (rva,size)=find_pe_resource(io,module,&ResourceKey::Id(5),&key).map_err(|_|1814u32)?.ok_or(1814u32)?;
    if size>65536{return Err(13);}
    let address=module.checked_add(rva).ok_or(13u32)?;
    let bytes=io.read_bytes(address,size as usize).map_err(|_|13u32)?;
    let template=parse_dialog_template(&bytes,true).ok_or(50u32)?;
    let parent=args[2];
    let enabled=crt.window_enabled.get(&parent).copied().unwrap_or(true);
    let focus=crt.focused_window;let foreground=crt.foreground_window;
    let (hwnd,call)=create_dialog_state(crt,io,template,parent,module,args[3],args[4]).ok_or(87u32)?;
    if parent!=0{crt.window_enabled.insert(parent,false);}
    crt.window_visible.insert(hwnd,true);
    crt.focused_window=call.arguments[2];crt.foreground_window=hwnd;
    if let Some(owner)=crt.modal_dialog.take(){crt.modal_owners.push(owner);}
    crt.modal_dialog=Some(ModalDialog{hwnd,result:None,parent,parent_enabled:enabled,focus,foreground});
    modal_invalidate(crt,hwnd,None,false);
    Ok(call)
}

#[cfg(test)]
#[test]
fn modal_template_admits_only_supported_owner_list_styles(){
    fn template(style:u32,class:u16)->Vec<u8>{
        let mut b=Vec::new();
        b.extend_from_slice(&0u32.to_le_bytes()); // dialog style
        b.extend_from_slice(&0u32.to_le_bytes()); // ex-style
        for word in [1u16,0,0,100,100,0,0,0]{b.extend_from_slice(&word.to_le_bytes());}
        while b.len()%4!=0{b.push(0);}
        b.extend_from_slice(&style.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        for word in [0u16,0,60,40,7,0xffff,class,0,0]{b.extend_from_slice(&word.to_le_bytes());}
        b
    }
    for style in [0x50010011,0x50010021]{
        assert!(parse_dialog_template(&template(style,0x83),true).is_some());
    }
    for extra in [0x2,0x8,0x40,0x200,0x400,0x800,0x2000,0x4000,0x00100000,0x00200000]{
        assert!(parse_dialog_template(&template(0x50010011|extra,0x83),true).is_none());
    }
    assert!(parse_dialog_template(&template(0x50010001,0x83),true).is_none());
    assert!(parse_dialog_template(&template(0x50010012,0x85),true).is_none());
}
