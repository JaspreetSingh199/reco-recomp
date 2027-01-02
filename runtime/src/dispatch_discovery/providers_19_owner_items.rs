// Native dialog owner-drawn items are separate from the standard string combo.
// Limit admission to opaque, unsorted, single-selection items. Visible modal
// list/combo templates remain gated until item drawing/input/deletion exist.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct OwnerItemIdentity {
    owner:u32, target:u32, id:u32, kind:u32, style:u32,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct OwnerItem {
    data:u32, dimensions:(u32,u32),
}
#[derive(Debug)]
struct OwnerItems {
    identity:OwnerItemIdentity,
    fixed:Option<(u32,u32)>,
    items:Vec<OwnerItem>,
    selected:Option<usize>,
    top:usize,
    pending:Option<OwnerItemMeasurement>,
    deleting:Option<OwnerItemDeletion>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OwnerItemMeasurement {
    pub control:u32,
    pub owner:u32,
    pub target:u32,
    pub packet:ModalMeasureItem,
    index:Option<usize>,
    identity:OwnerItemIdentity,
}

fn owner_item_identity(crt:&CrtState,control:u32)->Option<OwnerItemIdentity>{
    if crt.window_proc.get(&control)!=Some(&0x7ffe0254){return None;}
    let style=*crt.window_style.get(&control)?;
    if style&0x40000000==0||!matches!(style&0x30,0x10|0x20){return None;}
    let kind=match crt.window_class.get(&control)?.as_str(){
        "listbox" if style&0x284a==0=>2, // no NODATA, EXTENDEDSEL, HASSTRINGS, MULTIPLESEL, SORT
        "combobox" if style&3==2&&style&0x300==0=>3, // no HASSTRINGS/SORT
        _=>return None,
    };
    let owner=*crt.window_parent.get(&control)?;
    if !crt.hidden_dialogs.contains(&owner){return None;}
    let target=*crt.window_proc.get(&owner)?;
    if target==0||(0x7ffe0000..0x7fff0000).contains(&target){return None;}
    Some(OwnerItemIdentity{owner,target,id:*crt.window_id.get(&control)?,kind,style:style&0xffff})
}

pub(crate) fn register_owner_items(crt:&mut CrtState,owner:u32)->Vec<u32>{
    let controls:Vec<_>=crt.window_parent.iter().filter_map(|(&control,&parent)|{
        if parent!=owner{return None;}
        Some((control,owner_item_identity(crt,control)?))
    }).collect();
    let mut fixed=Vec::new();
    for (control,identity) in controls{
        if crt.owner_items.contains_key(&control){continue;}
        crt.owner_items.insert(control,OwnerItems{identity,fixed:None,items:Vec::new(),selected:None,top:0,pending:None,deleting:None});
        if identity.style&0x30==0x10||identity.kind==3{fixed.push(control);}
    }
    fixed
}

pub(crate) fn has_owner_items(crt:&CrtState,control:u32)->bool{
    crt.owner_items.contains_key(&control)
}

fn reserve_owner_measurement(crt:&mut CrtState,control:u32,index:Option<usize>,data:u32)
    ->Option<OwnerItemMeasurement>{
    let identity=owner_item_identity(crt,control)?;
    let (_,_,width,_)=modal_client_rect(crt,control)?;
    if !(1..=1024).contains(&width){return None;}
    let state=crt.owner_items.get_mut(&control)?;
    if state.identity!=identity||state.pending.is_some()||state.deleting.is_some(){return None;}
    let item=match index{
        None if (identity.style&0x30==0x10||identity.kind==3)&&state.fixed.is_none()=>if identity.kind==3{u32::MAX}else{0},
        Some(i) if identity.style&0x30==0x20&&i<=state.items.len()&&state.items.len()<1024=>i as u32,
        _=>return None,
    };
    let request=OwnerItemMeasurement{control,owner:identity.owner,target:identity.target,index,identity,
        packet:ModalMeasureItem{kind:identity.kind,id:identity.id,item,width:width as u32,height:0,data}};
    state.pending=Some(request);
    Some(request)
}

pub(crate) fn reserve_fixed_owner_measurement(crt:&mut CrtState,control:u32)->Option<OwnerItemMeasurement>{
    reserve_owner_measurement(crt,control,None,0)
}

// Exactly one matching reservation may publish. Clear it even when the
// callback rejected the packet, changed ownership or returned an error.
pub(crate) fn finish_owner_measurement(crt:&mut CrtState,request:OwnerItemMeasurement,
    dimensions:Option<(u32,u32)>)->Option<u32>{
    let current=owner_item_identity(crt,request.control);
    let state=crt.owner_items.get_mut(&request.control)?;
    if state.pending!=Some(request){return None;}
    state.pending=None;
    if current!=Some(request.identity)||state.identity!=request.identity{return None;}
    let (width,height)=dimensions?;
    if width>1024||!(1..=1024).contains(&height){return None;}
    if let Some(index)=request.index{
        if index>state.items.len()||state.items.len()>=1024{return None;}
        if state.top>0&&index<=state.top{state.top+=1;}
        state.items.insert(index,OwnerItem{data:request.packet.data,dimensions:(width,height)});
        state.selected=state.selected.map(|i|if i>=index{i+1}else{i});
        invalidate_modal_owner_draw(crt,request.control);
        Some(index as u32)
    }else{
        if state.fixed.is_some(){return None;}
        state.fixed=Some((width,height));
        invalidate_modal_owner_draw(crt,request.control);
        Some(0)
    }
}

pub(crate) enum OwnerItemReply {
    Value(u32),
    Measure(OwnerItemMeasurement),
    Delete(OwnerItemDeletion),
    Reset,
}

pub(crate) fn owner_item_message(crt:&mut CrtState,[control,message,wparam,data]:[u32;4])->OwnerItemReply{
    use OwnerItemReply::{Value,Measure,Delete,Reset};
    const ERR:u32=u32::MAX;
    const ERRSPACE:u32=u32::MAX-1;
    let Some(identity)=owner_item_identity(crt,control)else{return Value(ERR);};
    let Some(state)=crt.owner_items.get_mut(&control)else{return Value(ERR);};
    if state.identity!=identity{return Value(ERR);}
    // Normalize only explicitly implemented messages; the list and combo
    // message number spaces overlap unrelated USER messages.
    let op=match (identity.kind,message){
        (2,0x180)|(3,0x143)=>0, // ADDSTRING (opaque DWORD)
        (2,0x181)|(3,0x14a)=>1, // INSERTSTRING
        (2,0x18b)|(3,0x146)=>2, // GETCOUNT
        (2,0x199)|(3,0x150)=>3, // GETITEMDATA
        (2,0x19a)|(3,0x151)=>4, // SETITEMDATA
        (2,0x1a1)|(3,0x154)=>5, // GETITEMHEIGHT
        (2,0x188)|(3,0x147)=>6, // GETCURSEL
        (2,0x186)|(3,0x14e)=>7, // SETCURSEL
        (2,0x182)|(3,0x144)=>8, // DELETESTRING
        (2,0x184)|(3,0x14b)=>9, // RESETCONTENT
        (2,0x18e)|(3,0x15b)=>10, // GETTOPINDEX
        (2,0x197)|(3,0x15c)=>11, // SETTOPINDEX
        _=>return Value(ERR),
    };
    match op{
        2=>Value(state.items.len() as u32),
        3=>Value(state.items.get(wparam as usize).map_or(ERR,|item|item.data)),
        5=>{
            let dimensions=if identity.kind==3&&wparam==ERR{
                state.fixed // selection field, not a popup row
            }else if identity.style&0x30==0x10{
                state.fixed
            }else{
                state.items.get(wparam as usize).map(|item|item.dimensions)
            };
            Value(dimensions.map_or(ERR,|d|d.1))
        },
        6=>Value(state.selected.map_or(ERR,|i|i as u32)),
        10=>Value(state.top as u32),
        _ if state.pending.is_some()||state.deleting.is_some()=>Value(ERR),
        9=>Reset,
        11=>{
            let index=wparam as usize;
            if index>=state.items.len(){return Value(ERR);}
            if state.top!=index{state.top=index;invalidate_modal_owner_draw(crt,control);}
            Value(0)
        },
        8=>{
            let Some(item)=state.items.get(wparam as usize)else{return Value(ERR);};
            let request=OwnerItemDeletion{control,owner:identity.owner,target:identity.target,index:wparam,data:item.data,identity};
            state.deleting=Some(request);
            Delete(request)
        },
        7=>{
            if wparam==ERR{if state.selected.take().is_some(){invalidate_modal_owner_draw(crt,control);}return Value(ERR);}
            if wparam as usize>=state.items.len(){return Value(ERR);}
            if state.selected!=Some(wparam as usize){state.selected=Some(wparam as usize);invalidate_modal_owner_draw(crt,control);}
            Value(wparam)
        },
        4=>match state.items.get_mut(wparam as usize){
            Some(item)=>{if item.data!=data{item.data=data;invalidate_modal_owner_draw(crt,control);}Value(0)},
            None=>Value(ERR),
        },
        0|1=>{
            if state.items.len()>=1024{return Value(ERRSPACE);}
            let index=if op==0||wparam==ERR{state.items.len()}else{wparam as usize};
            if index>state.items.len(){return Value(ERR);}
            if identity.style&0x30==0x10{
                let Some(dimensions)=state.fixed else{return Value(ERR);};
                if state.top>0&&index<=state.top{state.top+=1;}
                state.items.insert(index,OwnerItem{data,dimensions});
                state.selected=state.selected.map(|i|if i>=index{i+1}else{i});
                invalidate_modal_owner_draw(crt,control);
                Value(index as u32)
            }else{
                reserve_owner_measurement(crt,control,Some(index),data).map_or(Value(ERR),Measure)
            }
        },
        _=>Value(ERR),
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OwnerItemDeletion{
    pub control:u32,pub owner:u32,pub target:u32,index:u32,data:u32,identity:OwnerItemIdentity,
}
impl OwnerItemDeletion{
    pub(crate) fn bytes(self)->[u8;20]{
        let mut bytes=[0;20];
        for (i,word) in [self.identity.kind,self.identity.id,self.index,self.control,self.data].into_iter().enumerate(){
            bytes[i*4..i*4+4].copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }
    pub(crate) fn callback(self,packet:u32)->GuestCall{
        GuestCall{target:self.target,arguments:vec![self.owner,0x2d,self.identity.id,packet]}
    }
}
// Reserve the last surviving item for reset. Reuse the normal deletion
// transaction so callbacks cannot mutate the list while it is reserved.
pub(crate) fn reserve_owner_reset_item(crt:&mut CrtState,control:u32)->Result<Option<OwnerItemDeletion>,()>{
    let identity=owner_item_identity(crt,control).ok_or(())?;
    let state=crt.owner_items.get(&control).ok_or(())?;
    if state.identity!=identity||state.pending.is_some()||state.deleting.is_some(){return Err(());}
    if state.items.is_empty(){return Ok(None);}
    let index=(state.items.len()-1) as u32;
    let message=if identity.kind==2{0x182}else{0x144};
    match owner_item_message(crt,[control,message,index,0]){
        OwnerItemReply::Delete(request)=>Ok(Some(request)),
        _=>Err(()),
    }
}

pub(crate) fn finish_owner_deletion(crt:&mut CrtState,request:OwnerItemDeletion,completed:bool)->Option<u32>{
    let current=owner_item_identity(crt,request.control);
    let state=crt.owner_items.get_mut(&request.control)?;
    if state.deleting!=Some(request){return None;}
    state.deleting=None;
    if !completed||current!=Some(request.identity)||state.identity!=request.identity{return None;}
    let index=request.index as usize;
    if state.items.get(index)?.data!=request.data{return None;}
    state.items.remove(index);
    if index<state.top{state.top-=1;}
    state.top=state.top.min(state.items.len().saturating_sub(1));
    state.selected=state.selected.and_then(|i|if i==index{None}else{Some(if i>index{i-1}else{i})});
    let count=state.items.len() as u32;
    invalidate_modal_owner_draw(crt,request.control);
    Some(count)
}

// Build per-row packets for the bounded listbox subset. Combo popup geometry
// is deliberately not guessed; it requires its own input/presentation path.
fn modal_owner_list_draw_items(crt:&CrtState,root:u32,control:u32)->Vec<ModalOwnerDraw>{
    let Some(identity)=owner_item_identity(crt,control)else{return Vec::new();};
    let Some(state)=crt.owner_items.get(&control)else{return Vec::new();};
    if state.identity!=identity{return Vec::new();}
    let Some((bounds,clip,enabled))=modal_descendant_geometry(crt,root,control)else{return Vec::new();};
    let Some((_,_,width,height))=modal_client_rect(crt,control)else{return Vec::new();};
    if !(1..=1024).contains(&width)||!(1..=1024).contains(&height){return Vec::new();}
    if identity.kind==3{
        let selected=state.selected.and_then(|i|state.items.get(i).map(|item|(i,item)));
        let (index,data)=match selected{
            Some((i,item))=>(i as u32,item.data),
            None=>(u32::MAX,0),
        };
        // The selection field is measured once with itemID=-1. Variable
        // popup row heights must not move the field or change its hit area.
        let field_height=state.fixed.map_or(16,|d|d.1);
        let rect=(0,0,width,(field_height as i32).min(height));
        let flags=0x1000|(if enabled{0}else{4})|
            (if crt.focused_window==control{0x10}else{0});
        return vec![ModalOwnerDraw{control,item:index,data,rect,
            owner:identity.owner,target:identity.target,id:identity.id,kind:3,state:flags,bounds,clip}];
    }
    let mut y=0;
    let mut rows=Vec::new();
    for (index,item) in state.items.iter().enumerate().skip(state.top){
        let bottom=y+item.dimensions.1 as i32;
        let rect=(0,y,width,bottom);
        if y>=height{break;}
        if bounds.1+bottom>clip.1&&bounds.1+y<clip.3{
            let selected=state.selected==Some(index);
            let flags=u32::from(selected)|(if enabled{0}else{4})|
                (if selected&&crt.focused_window==control{0x10}else{0});
            rows.push(ModalOwnerDraw{control,item:index as u32,data:item.data,rect,
                owner:identity.owner,target:identity.target,id:identity.id,kind:2,state:flags,bounds,clip});
        }
        y=bottom;
    }
    rows
}

// Only the supported single-selection opaque list model is interactive.
// Exclude styles needing different selection, keyboard callbacks or columns.
pub(crate) fn modal_owner_list_style(style:u32)->bool{
    matches!(style&0x30,0x10|0x20)&&style&0x6e4a==0
}
pub(crate) fn modal_owner_list_interactive(crt:&CrtState,root:u32,control:u32)->bool{
    crt.modal_dialog.as_ref().is_some_and(|m|m.hwnd==root&&m.result.is_none())&&
        owner_item_identity(crt,control).is_some_and(|id|id.kind==2&&modal_owner_list_style(id.style)&&
            crt.owner_items.get(&control).is_some_and(|s|s.identity==id&&s.pending.is_none()&&s.deleting.is_none()))&&
        modal_descendant_geometry(crt,root,control).is_some_and(|(_,_,enabled)|enabled)
}

// Use the same clipped, measured rectangles as WM_DRAWITEM. Coordinates
// are in the root client, before host scaling.
pub(crate) fn modal_owner_list_hit(crt:&CrtState,root:u32,control:u32,x:i32,y:i32)->Option<usize>{
    if !modal_owner_list_interactive(crt,root,control){return None;}
    modal_owner_list_draw_items(crt,root,control).into_iter().find(|row|{
        let (l,t,r,b)=row.clip;
        if x<l||x>=r||y<t||y>=b{return false;}
        let Some(local_y)=y.checked_sub(row.bounds.1)else{return false;};
        local_y>=row.rect.1&&local_y<row.rect.3
    }).map(|row|row.item as usize)
}

// Return whether a user selection should notify the immediate parent.
// Programmatic selection uses owner_item_message and never notifies.
pub(crate) fn modal_owner_list_user_select(crt:&mut CrtState,root:u32,control:u32,index:usize)->bool{
    if !modal_owner_list_interactive(crt,root,control){return false;}
    let Some((_,_,_,height))=modal_client_rect(crt,control)else{return false;};
    let Some(state)=crt.owner_items.get_mut(&control)else{return false;};
    if index>=state.items.len()||state.selected==Some(index){return false;}
    state.selected=Some(index);
    if index<state.top{state.top=index;}
    let occupied:u32=state.items[state.top..=index].iter().map(|item|item.dimensions.1).sum();
    if occupied>height.max(0) as u32{
        // Keep the selected row visible, including a row taller than the client.
        let mut remaining=occupied;
        while state.top<index&&remaining>height.max(0) as u32{
            remaining-=state.items[state.top].dimensions.1;
            state.top+=1;
        }
    }
    let notify=state.identity.style&1!=0;
    invalidate_modal_owner_draw(crt,control);
    notify
}

pub(crate) fn modal_owner_list_key(crt:&mut CrtState,root:u32,control:u32,key:i32)->bool{
    if !modal_owner_list_interactive(crt,root,control){return false;}
    let Some(state)=crt.owner_items.get(&control)else{return false;};
    let Some(last)=state.items.len().checked_sub(1)else{return false;};
    let index=match key{
        74=>0,77=>last, // Home/End
        81=>state.selected.map_or(0,|i|(i+1).min(last)),
        82=>state.selected.map_or(0,|i|i.saturating_sub(1)),
        _=>return false,
    };
    modal_owner_list_user_select(crt,root,control,index)
}

pub(crate) fn owner_item_descendants(crt:&CrtState,root:u32)->Vec<u32>{
    crt.owner_items.keys().copied().filter(|&control|
        control==root||modal_window_belongs_to(crt,root,control)).collect()
}

pub(crate) fn owner_destroy_controls(crt:&CrtState,hwnd:u32)->Vec<u32>{
    let mut controls=owner_item_descendants(crt,hwnd);
    for (&child,&parent) in &crt.window_parent{
        if parent==hwnd&&crt.hidden_dialogs.contains(&child){
            controls.extend(owner_item_descendants(crt,child));
        }
    }
    controls.sort_unstable();controls.dedup();controls
}
pub(crate) fn owner_destroy_allowed(crt:&CrtState,hwnd:u32)->bool{
    crt.window_proc.contains_key(&hwnd)&&
        !crt.modal_owners.iter().any(|m|m.hwnd==hwnd||m.parent==hwnd)&&
        owner_destroy_controls(crt,hwnd).iter().all(|control|
            crt.owner_items.get(control).is_some_and(|state|state.pending.is_none()&&state.deleting.is_none()))
}
#[cfg(test)]
include!("providers_19_owner_items_tests.rs");

#[cfg(test)]
#[test]
fn owner_list_user_selection_and_top_index_share_measured_rows(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x21,"listbox");
    crt.window_rect.insert(1,(0,0,100,100));
    crt.window_rect.insert(2,(0,0,80,35));
    crt.window_visible.insert(2,true);
    crt.modal_dialog=Some(ModalDialog{hwnd:1,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
    register_owner_items(&mut crt,1);
    for (data,height) in [(11,10),(22,20),(33,15),(44,20)]{
        let OwnerItemReply::Measure(r)=owner_item_message(&mut crt,[2,0x180,0,data])else{panic!("measurement");};
        finish_owner_measurement(&mut crt,r,Some((80,height))).unwrap();
    }
    assert_eq!(modal_owner_list_hit(&crt,1,2,3,10),Some(1));
    assert_eq!(modal_owner_list_hit(&crt,1,2,3,35),None);
    assert!(modal_owner_list_user_select(&mut crt,1,2,1));
    assert!(!modal_owner_list_user_select(&mut crt,1,2,1));
    assert!(modal_owner_list_key(&mut crt,1,2,77));
    assert_eq!(crt.owner_items[&2].selected,Some(3));
    assert_eq!(crt.owner_items[&2].top,2);
    assert_eq!(modal_owner_list_hit(&crt,1,2,3,0),Some(2));
    assert!(matches!(owner_item_message(&mut crt,[2,0x18e,0,0]),OwnerItemReply::Value(2)));
    assert!(matches!(owner_item_message(&mut crt,[2,0x197,0,0]),OwnerItemReply::Value(0)));
    assert_eq!(modal_owner_list_hit(&crt,1,2,3,0),Some(0));
    crt.window_enabled.insert(2,false);
    assert_eq!(modal_owner_list_hit(&crt,1,2,3,0),None);
    assert!(!modal_owner_list_key(&mut crt,1,2,74));
    assert_eq!(crt.owner_items[&2].selected,Some(3));
}

#[cfg(test)]
#[test]
fn owner_combo_variable_field_height_and_popup_viewport_are_independent(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x22,"combobox");
    crt.window_rect.insert(1,(0,0,100,100));
    crt.window_visible.insert(1,true);
    crt.window_visible.insert(2,true);
    assert_eq!(register_owner_items(&mut crt,1),vec![2]);
    let field=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
    assert_eq!(field.packet.item,u32::MAX);
    assert_eq!(finish_owner_measurement(&mut crt,field,Some((80,18))),Some(0));
    for (data,height) in [(11,10),(22,34),(33,15)]{
        let OwnerItemReply::Measure(row)=owner_item_message(&mut crt,[2,0x143,0,data])else{panic!("row");};
        finish_owner_measurement(&mut crt,row,Some((80,height))).unwrap();
    }
    assert!(matches!(owner_item_message(&mut crt,[2,0x154,u32::MAX,0]),OwnerItemReply::Value(18)));
    assert!(matches!(owner_item_message(&mut crt,[2,0x154,1,0]),OwnerItemReply::Value(34)));
    assert!(matches!(owner_item_message(&mut crt,[2,0x154,3,0]),OwnerItemReply::Value(u32::MAX)));
    for index in [0,1,2]{
        assert!(matches!(owner_item_message(&mut crt,[2,0x14e,index,0]),OwnerItemReply::Value(v) if v==index));
        let rows=modal_owner_list_draw_items(&crt,1,2);
        assert_eq!(rows.len(),1);
        assert_eq!(rows[0].rect,(0,0,80,18));
        assert_eq!(rows[0].item,index);
    }
    assert!(matches!(owner_item_message(&mut crt,[2,0x15c,2,0]),OwnerItemReply::Value(0)));
    assert!(matches!(owner_item_message(&mut crt,[2,0x15b,0,0]),OwnerItemReply::Value(2)));
    assert!(matches!(owner_item_message(&mut crt,[2,0x15c,3,0]),OwnerItemReply::Value(u32::MAX)));
    let OwnerItemReply::Delete(row)=owner_item_message(&mut crt,[2,0x144,0,0])else{panic!("deletion");};
    assert_eq!(finish_owner_deletion(&mut crt,row,true),Some(2));
    assert!(matches!(owner_item_message(&mut crt,[2,0x15b,0,0]),OwnerItemReply::Value(1)));
}
