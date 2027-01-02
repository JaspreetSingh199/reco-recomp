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
    Some(OwnerItemIdentity{owner,target,id:*crt.window_id.get(&control)?,kind,style})
}

pub(crate) fn register_owner_items(crt:&mut CrtState,owner:u32)->Vec<u32>{
    let controls:Vec<_>=crt.window_parent.iter().filter_map(|(&control,&parent)|{
        if parent!=owner{return None;}
        Some((control,owner_item_identity(crt,control)?))
    }).collect();
    let mut fixed=Vec::new();
    for (control,identity) in controls{
        if crt.owner_items.contains_key(&control){continue;}
        crt.owner_items.insert(control,OwnerItems{identity,fixed:None,items:Vec::new(),selected:None,pending:None,deleting:None});
        if identity.style&0x30==0x10{fixed.push(control);}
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
        None if identity.style&0x30==0x10&&state.fixed.is_none()=>if identity.kind==3{u32::MAX}else{0},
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
        state.items.insert(index,OwnerItem{data:request.packet.data,dimensions:(width,height)});
        state.selected=state.selected.map(|i|if i>=index{i+1}else{i});
        Some(index as u32)
    }else{
        if state.fixed.is_some(){return None;}
        state.fixed=Some((width,height));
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
        _=>return Value(ERR),
    };
    match op{
        2=>Value(state.items.len() as u32),
        3=>Value(state.items.get(wparam as usize).map_or(ERR,|item|item.data)),
        5=>Value(state.fixed.or_else(||state.items.get(wparam as usize).map(|item|item.dimensions)).map_or(ERR,|d|d.1)),
        6=>Value(state.selected.map_or(ERR,|i|i as u32)),
        _ if state.pending.is_some()||state.deleting.is_some()=>Value(ERR),
        9=>Reset,
        8=>{
            let Some(item)=state.items.get(wparam as usize)else{return Value(ERR);};
            let request=OwnerItemDeletion{control,owner:identity.owner,target:identity.target,index:wparam,data:item.data,identity};
            state.deleting=Some(request);
            Delete(request)
        },
        7=>{
            if wparam==ERR{state.selected=None;return Value(ERR);}
            if wparam as usize>=state.items.len(){return Value(ERR);}
            state.selected=Some(wparam as usize);
            Value(wparam)
        },
        4=>match state.items.get_mut(wparam as usize){
            Some(item)=>{item.data=data;Value(0)},
            None=>Value(ERR),
        },
        0|1=>{
            if state.items.len()>=1024{return Value(ERRSPACE);}
            let index=if op==0||wparam==ERR{state.items.len()}else{wparam as usize};
            if index>state.items.len(){return Value(ERR);}
            if identity.style&0x30==0x10{
                let Some(dimensions)=state.fixed else{return Value(ERR);};
                state.items.insert(index,OwnerItem{data,dimensions});
                state.selected=state.selected.map(|i|if i>=index{i+1}else{i});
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
    state.selected=state.selected.and_then(|i|if i==index{None}else{Some(if i>index{i-1}else{i})});
    Some(state.items.len() as u32)
}

#[cfg(test)]
pub(crate) fn owner_item_test_dialog(crt:&mut CrtState,target:u32,style:u32,class:&str){
    crt.hidden_dialogs.insert(1);
    crt.window_proc.insert(1,target);
    crt.window_proc.insert(2,0x7ffe0254);
    crt.window_class.insert(2,class.into());
    crt.window_style.insert(2,0x40000000|style);
    crt.window_parent.insert(2,1);
    crt.window_id.insert(2,7);
    crt.window_rect.insert(2,(0,0,80,60));
}

#[cfg(test)]
mod owner_item_tests {
    use super::*;
    fn fixture(style:u32,class:&str)->CrtState{
        let mut crt=CrtState::default();
        owner_item_test_dialog(&mut crt,0x401000,style,class);
        crt
    }
    fn value(reply:OwnerItemReply)->u32{
        match reply{OwnerItemReply::Value(v)=>v,_=>panic!("unexpected measurement")}
    }
    fn measurement(reply:OwnerItemReply)->OwnerItemMeasurement{
        match reply{OwnerItemReply::Measure(r)=>r,_=>panic!("missing measurement")}
    }
    #[test]
    fn fixed_owner_items_wait_for_creation_measurement(){
        let mut crt=fixture(0x12,"combobox");
        assert_eq!(register_owner_items(&mut crt,1),vec![2]);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x143,0,0xdeadbeef])),u32::MAX);
        let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
        assert_eq!(r.packet.item,u32::MAX);
        assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,17))),Some(0));
        assert!(reserve_fixed_owner_measurement(&mut crt,2).is_none());
        assert_eq!(value(owner_item_message(&mut crt,[2,0x143,0,0xdeadbeef])),0);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x150,0,0])),0xdeadbeef);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x154,0,0])),17);
        assert_eq!(crt.owner_items[&2].items[0].dimensions,(80,17));
        destroy_dialog_subtree(&mut crt,1);
        assert!(!has_owner_items(&crt,2));
    }
    #[test]
    fn variable_owner_items_reentrant_failure_and_stale_owner(){
        let mut crt=fixture(0x20,"listbox");
        assert!(register_owner_items(&mut crt,1).is_empty());
        let r=measurement(owner_item_message(&mut crt,[2,0x180,0,0xfeedface]));
        assert_eq!(r.packet.data,0xfeedface);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x180,0,55])),u32::MAX);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x18b,0,0])),0);
        assert_eq!(finish_owner_measurement(&mut crt,r,None),None);
        assert!(crt.owner_items[&2].pending.is_none());
        let r=measurement(owner_item_message(&mut crt,[2,0x180,0,1]));
        crt.window_proc.insert(1,0x402000);
        assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,20))),None);
        assert!(crt.owner_items[&2].items.is_empty());
        assert!(crt.owner_items[&2].pending.is_none());
        crt.window_proc.insert(1,0x401000);
        let r=measurement(owner_item_message(&mut crt,[2,0x180,0,2]));
        assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,20))),Some(0));
        let r=measurement(owner_item_message(&mut crt,[2,0x181,0,3]));
        assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,30))),Some(0));
        assert_eq!(value(owner_item_message(&mut crt,[2,0x199,0,0])),3);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x1a1,1,0])),20);
        let r=measurement(owner_item_message(&mut crt,[2,0x180,0,4]));
        destroy_dialog_subtree(&mut crt,2);
        assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,10))),None);
        assert!(!has_owner_items(&crt,2));
    }
    #[test]
    fn owner_item_selection_tracks_insertions_and_rejects_reentry(){
        for (style,class,add,insert,set,get) in [
            (0x10,"listbox",0x180,0x181,0x186,0x188),
            (0x22,"combobox",0x143,0x14a,0x14e,0x147)]{
            let mut crt=fixture(style,class);
            register_owner_items(&mut crt,1);
            if style&0x30==0x10{
                let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
                finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
            }
            assert_eq!(value(owner_item_message(&mut crt,[2,get,0,0])),u32::MAX);
            for (msg,data) in [(add,77),(insert,88)]{
                match owner_item_message(&mut crt,[2,msg,0,data]){
                    OwnerItemReply::Value(v)=>assert_eq!(v,0),
                    OwnerItemReply::Delete(_)|OwnerItemReply::Reset=>panic!("unexpected deletion"),
                    OwnerItemReply::Measure(r)=>{
                        assert_eq!(value(owner_item_message(&mut crt,[2,set,u32::MAX,0])),u32::MAX);
                        finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
                    }
                }
                if msg==add{assert_eq!(value(owner_item_message(&mut crt,[2,set,0,0])),0);}
            }
            assert_eq!(value(owner_item_message(&mut crt,[2,get,0,0])),1);
            assert_eq!(value(owner_item_message(&mut crt,[2,set,99,0])),u32::MAX);
            assert_eq!(value(owner_item_message(&mut crt,[2,get,0,0])),1);
            assert_eq!(value(owner_item_message(&mut crt,[2,set,u32::MAX,0])),u32::MAX);
            assert_eq!(value(owner_item_message(&mut crt,[2,get,0,0])),u32::MAX);
        }
    }
    #[test]
    fn owner_item_delete_reservation_and_selection(){
        let mut crt=fixture(0x10,"listbox");
        register_owner_items(&mut crt,1);
        let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
        finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
        for data in [77,88]{value(owner_item_message(&mut crt,[2,0x180,0,data]));}
        value(owner_item_message(&mut crt,[2,0x186,1,0]));
        let OwnerItemReply::Delete(r)=owner_item_message(&mut crt,[2,0x182,0,0])else{panic!("missing deletion");};
        assert_eq!(r.bytes(),[2u32,7,0,2,77].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>().as_slice());
        assert_eq!(value(owner_item_message(&mut crt,[2,0x182,1,0])),u32::MAX);
        assert_eq!(finish_owner_deletion(&mut crt,r,false),None);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x18b,0,0])),2);
        let OwnerItemReply::Delete(r)=owner_item_message(&mut crt,[2,0x182,0,0])else{panic!("missing deletion");};
        assert_eq!(finish_owner_deletion(&mut crt,r,true),Some(1));
        assert_eq!(value(owner_item_message(&mut crt,[2,0x188,0,0])),0);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x199,0,0])),88);
    }
    #[test]
    fn owner_item_admission_rejects_string_sort_and_nodata(){
        for (style,class) in [(0x212,"combobox"),(0x112,"combobox"),(0x50,"listbox"),(0x2010,"listbox"),(0x12,"listbox")]{
            let mut crt=fixture(style,class);
            assert!(register_owner_items(&mut crt,1).is_empty());
            assert!(!has_owner_items(&crt,2));
        }
    }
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
        let (index,data,row_height)=match selected{
            Some((i,item))=>(i as u32,item.data,item.dimensions.1),
            None=>(u32::MAX,0,state.fixed.map_or(16,|d|d.1)),
        };
        let rect=(0,0,width,(row_height as i32).min(height));
        let flags=0x1000|(if enabled{0}else{4})|
            (if crt.focused_window==control{0x10}else{0});
        return vec![ModalOwnerDraw{control,item:index,data,rect,
            owner:identity.owner,target:identity.target,id:identity.id,kind:3,state:flags,bounds,clip}];
    }
    let mut y=0;
    let mut rows=Vec::new();
    for (index,item) in state.items.iter().enumerate(){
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

#[cfg(test)]
#[test]
fn owner_combo_selection_draw_packet(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x12,"combobox");
    crt.window_rect.insert(1,(0,0,100,100));
    crt.window_visible.insert(1,true);
    crt.window_visible.insert(2,true);
    crt.window_style.insert(2,0x50000012);
    register_owner_items(&mut crt,1);
    let request=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
    finish_owner_measurement(&mut crt,request,Some((80,18))).unwrap();
    let empty=modal_owner_list_draw_items(&crt,1,2);
    assert_eq!(empty.len(),1);
    assert_eq!(empty[0].item,u32::MAX);
    assert_eq!(empty[0].state,0x1000);
    assert!(matches!(owner_item_message(&mut crt,[2,0x143,0,0xdeadbeef]),OwnerItemReply::Value(0)));
    assert!(matches!(owner_item_message(&mut crt,[2,0x14e,0,0]),OwnerItemReply::Value(0)));
    crt.focused_window=2;
    let rows=modal_owner_list_draw_items(&crt,1,2);
    let words:Vec<_>=rows[0].bytes(99).chunks_exact(4)
        .map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(words,[3,7,0,1,0x1010,2,99,0,0,80,18,0xdeadbeef]);
}

#[cfg(test)]
#[test]
fn owner_reset_reserves_each_surviving_item(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x10,"listbox");
    register_owner_items(&mut crt,1);
    let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
    finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
    for data in [10,20,30]{assert!(matches!(owner_item_message(&mut crt,[2,0x180,0,data]),OwnerItemReply::Value(_)));}
    assert!(matches!(owner_item_message(&mut crt,[2,0x184,0,0]),OwnerItemReply::Reset));
    for remaining in [2,1,0]{
        let r=reserve_owner_reset_item(&mut crt,2).unwrap().unwrap();
        assert!(reserve_owner_reset_item(&mut crt,2).is_err());
        assert_eq!(finish_owner_deletion(&mut crt,r,true),Some(remaining));
    }
    assert!(reserve_owner_reset_item(&mut crt,2).unwrap().is_none());
}

pub(crate) fn owner_item_descendants(crt:&CrtState,root:u32)->Vec<u32>{
    crt.owner_items.keys().copied().filter(|&control|
        control==root||modal_window_belongs_to(crt,root,control)).collect()
}

#[cfg(test)]
#[test]
fn owner_item_teardown_scope_excludes_unrelated_controls(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x20,"listbox");
    register_owner_items(&mut crt,1);
    assert_eq!(owner_item_descendants(&crt,1),vec![2]);
    assert_eq!(owner_item_descendants(&crt,2),vec![2]);
    assert!(owner_item_descendants(&crt,3).is_empty());
    destroy_dialog_subtree(&mut crt,1);
    assert!(owner_item_descendants(&crt,1).is_empty());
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
