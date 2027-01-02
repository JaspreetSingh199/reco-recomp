// Standard Win32 button/static owner drawing. List and combo owner drawing
// requires a separate item model and WM_MEASUREITEM contract.
pub(crate) fn modal_owner_draw_type(class:&str,style:u32)->Option<u32>{
    match class {
        "button" if style&0xf==0xb=>Some(4), // ODT_BUTTON
        "static" if style&0x1f==0xd=>Some(5), // ODT_STATIC
        _=>None,
    }
}

// The retained combo model stores strings, never arbitrary itemData. Owner
// drawing (fixed/variable) requires WM_MEASUREITEM and its own item model.
pub(crate) fn modal_standard_combo(style:u32)->bool{
    style&3==2&&style&0x130==0
}
fn invalidate_modal_owner_draw(crt:&mut CrtState,hwnd:u32){
    if modal_owns_window(crt,hwnd)&&modal_builtin_owner_draw(crt,hwnd){
        modal_invalidate(crt,hwnd,None,true);
    }
}
fn modal_builtin_owner_draw(crt:&CrtState,hwnd:u32)->bool{
    crt.window_proc.get(&hwnd)==Some(&0x7ffe0254)&&
        (crt.owner_items.get(&hwnd).is_some_and(|state|Some(state.identity)==owner_item_identity(crt,hwnd))||
        crt.window_class.get(&hwnd).and_then(|class|modal_owner_draw_type(class,*crt.window_style.get(&hwnd)?)).is_some())
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct ModalOwnerDraw {
    pub control:u32,
    pub item:u32,
    data:u32,
    rect:(i32,i32,i32,i32),
    owner:u32,
    target:u32,
    id:u32,
    kind:u32,
    state:u32,
    bounds:(i32,i32,i32,i32),
    clip:(i32,i32,i32,i32),
}

fn modal_owner_draw_item(crt:&CrtState,root:u32,control:u32,pressed:Option<u32>)->Option<ModalOwnerDraw>{
    if crt.window_proc.get(&control)!=Some(&0x7ffe0254){return None;}
    let kind=modal_owner_draw_type(crt.window_class.get(&control)?,*crt.window_style.get(&control)?)?;
    let (bounds,clip,enabled)=modal_descendant_geometry(crt,root,control)?;
    let owner=*crt.window_parent.get(&control)?;
    let target=*crt.window_proc.get(&owner)?;
    if target==0||target==0x7ffe0254{return None;}
    let (_,_,width,height)=modal_client_rect(crt,control)?;
    if !(1..=1024).contains(&width)||!(1..=1024).contains(&height){return None;}
    let state=u32::from(kind==4&&pressed==Some(control)&&enabled)
        | (if enabled{0}else{4}) | (if crt.focused_window==control{0x10}else{0});
    Some(ModalOwnerDraw{control,item:0,data:0,rect:(0,0,width,height),owner,target,id:*crt.window_id.get(&control)?,kind,state,bounds,clip})
}

pub(crate) fn modal_owner_draw_items(crt:&CrtState,root:u32,pressed:Option<u32>)->Vec<(ModalOwnerDraw,bool)>{
    let mut items=Vec::new();
    for &control in crt.window_parent.keys(){
        let invalid=crt.modal_invalid.contains_key(&control);
        if let Some(item)=modal_owner_draw_item(crt,root,control,pressed){items.push((item,invalid));}
        items.extend(modal_owner_list_draw_items(crt,root,control).into_iter().map(|item|(item,invalid)));
    }
    items
}

// Include empty controls: their retained canvas still needs erasing.
pub(crate) fn prepare_owner_item_canvases(crt:&mut CrtState,root:u32,
    drawn:&mut std::collections::BTreeMap<(u32,u32),ModalOwnerDraw>)->Result<(),String>{
    let controls:Vec<_>=crt.owner_items.keys().copied().filter(|&control|
        modal_builtin_owner_draw(crt,control)&&modal_descendant_geometry(crt,root,control).is_some()&&
        modal_client_rect(crt,control).is_some_and(|(_,_,w,h)|
            (1..=1024).contains(&w)&&(1..=1024).contains(&h))).collect();
    for control in controls{
        let rows=modal_owner_list_draw_items(crt,root,control);
        let previous:Vec<_>=drawn.values().filter(|item|item.control==control).copied().collect();
        if rows==previous&&!crt.modal_invalid.contains_key(&control){continue;}
        modal_invalidate(crt,control,None,true);
        modal_canvas(crt,control).ok_or("owner item canvas unavailable")?;
        modal_validate(crt,control);
        drawn.retain(|key,_|key.0!=control);
    }
    Ok(())
}

impl ModalOwnerDraw {
    // DRAWITEMSTRUCT, Win32 ABI: twelve 32-bit words including RECT.
    pub(crate) fn bytes(self,hdc:u32)->[u8;48]{
        let words=[self.kind,self.id,self.item,1,self.state,self.control,hdc,
            self.rect.0 as u32,self.rect.1 as u32,self.rect.2 as u32,self.rect.3 as u32,self.data];
        let mut bytes=[0u8;48];
        for (index,word) in words.into_iter().enumerate(){
            bytes[index*4..index*4+4].copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }
    pub(crate) fn callback(self,packet:u32)->GuestCall{
        GuestCall{target:self.target,arguments:vec![self.owner,0x2b,self.id,packet]}
    }
}

pub(crate) fn begin_modal_owner_draw(crt:&mut CrtState,root:u32,item:ModalOwnerDraw,pressed:Option<u32>)->Option<u32>{
    if modal_owner_draw_item(crt,root,item.control,pressed)!=Some(item)&&
        !modal_owner_list_draw_items(crt,root,item.control).contains(&item){return None;}
    // List/combo rows share one prepared canvas. A preceding guest callback
    // may invalidate it after preparation; defer remaining rows until the
    // next pass clears the region and rebuilds the complete row snapshot.
    if matches!(item.kind,2|3)&&crt.modal_invalid.contains_key(&item.control){return None;}
    // Allocate/validate the retained client canvas before invoking the owner.
    modal_canvas(crt,item.control)?;
    if item.kind!=2&&item.kind!=3{modal_validate(crt,item.control);}
    let hdc=gdi_next_handle(crt);
    // Borrowed drawing context. A guest ReleaseDC cannot retire a borrowed
    // paint context; teardown also retires the DC if its control disappears.
    let clip=((item.clip.0-item.bounds.0).max(item.rect.0),(item.clip.1-item.bounds.1).max(item.rect.1),
        (item.clip.2-item.bounds.0).min(item.rect.2),(item.clip.3-item.bounds.1).min(item.rect.3));
    crt.modal_paint_clips.insert(hdc,clip);
    crt.paint_contexts.insert(hdc,item.control);
    crt.gdi_objects.insert(hdc,GdiObject::Dc(GdiDc{bitmap:0,hwnd:item.control,
        is_window_dc:true,font:0,text_color:0,bk_color:0x00ff_ffff,bk_mode:2}));
    Some(hdc)
}

pub(crate) fn finish_modal_owner_draw(crt:&mut CrtState,control:u32,hdc:u32)->Result<(),String>{
    if !crt.window_proc.contains_key(&control)&&!crt.gdi_objects.contains_key(&hdc){return Ok(());}
    let intact=crt.paint_contexts.get(&hdc)==Some(&control)&&
        matches!(crt.gdi_objects.get(&hdc),Some(GdiObject::Dc(dc)) if dc.is_window_dc&&dc.hwnd==control);
    if crt.paint_contexts.get(&hdc)==Some(&control){crt.paint_contexts.remove(&hdc);}
    crt.modal_paint_clips.remove(&hdc);
    if matches!(crt.gdi_objects.get(&hdc),Some(GdiObject::Dc(dc)) if dc.is_window_dc&&dc.hwnd==control){
        crt.gdi_dc_brushes.remove(&hdc);
        crt.gdi_objects.remove(&hdc);
    }
    if intact{Ok(())}else{Err("modal owner-draw context changed during callback".into())}
}

#[cfg(test)]
#[test]
fn modal_owner_draw_packet_state_and_borrowed_dc(){
    let mut crt=CrtState::default();
    let (root,control)=(0x7000,0x7004);
    crt.window_proc.insert(root,0x1234);
    crt.window_proc.insert(control,0x7ffe0254);
    crt.window_parent.insert(control,root);
    crt.window_class.insert(control,"button".into());
    crt.window_style.insert(control,0x5000000b);
    crt.window_id.insert(control,7);
    crt.window_rect.insert(root,(0,0,100,80));
    crt.window_rect.insert(control,(80,10,110,30));
    crt.window_visible.insert(control,true);
    crt.focused_window=control;
    crt.modal_dialog=Some(ModalDialog{hwnd:root,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
    invalidate_modal_owner_draw(&mut crt,control);
    assert!(modal_owner_draw_items(&crt,root,Some(control))[0].1);
    let item=modal_owner_draw_items(&crt,root,Some(control))[0].0;
    let hdc=begin_modal_owner_draw(&mut crt,root,item,Some(control)).unwrap();
    let words:Vec<_>=item.bytes(hdc).chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(words,[4,7,0,1,0x11,control,hdc,0,0,30,20,0]);
    assert_eq!(crt.modal_paint_clips.get(&hdc),Some(&(0,0,20,20)));
    assert_eq!(item.callback(0x8000).arguments,vec![root,0x2b,7,0x8000]);
    finish_modal_owner_draw(&mut crt,control,hdc).unwrap();
    assert!(!modal_owner_draw_items(&crt,root,Some(control))[0].1);
    invalidate_modal_owner_draw(&mut crt,control);
    assert!(modal_owner_draw_items(&crt,root,Some(control))[0].1);
    assert_eq!(modal_paint_callback(&mut crt,control),None);
    assert!(modal_owner_draw_items(&crt,root,Some(control))[0].1);
    assert!(!crt.gdi_objects.contains_key(&hdc));
    assert!(!crt.paint_contexts.contains_key(&hdc));
    crt.window_enabled.insert(control,false);
    let disabled=modal_owner_draw_items(&crt,root,Some(control))[0].0;
    assert_eq!(disabled.state,0x14);
    assert!(begin_modal_owner_draw(&mut crt,root,item,Some(control)).is_none());
    let hdc=begin_modal_owner_draw(&mut crt,root,disabled,Some(control)).unwrap();
    destroy_dialog_subtree(&mut crt,root);
    finish_modal_owner_draw(&mut crt,control,hdc).unwrap();
}

#[cfg(test)]
#[test]
fn modal_combo_string_model_rejects_owner_draw_styles(){
    assert!(modal_standard_combo(2));
    assert!(!modal_standard_combo(0x12)); // CBS_OWNERDRAWFIXED
    assert!(!modal_standard_combo(0x22)); // CBS_OWNERDRAWVARIABLE
    assert!(!modal_standard_combo(0x112));
}

// Win32 MEASUREITEMSTRUCT is six DWORDs on the guest's 32-bit ABI.
// Keep itemData opaque: it may be an integer, not a guest pointer.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct ModalMeasureItem {
    pub kind:u32,
    pub id:u32,
    pub item:u32,
    pub width:u32,
    pub height:u32,
    pub data:u32,
}

impl ModalMeasureItem {
    pub(crate) fn bytes(self)->[u8;24]{
        let mut bytes=[0;24];
        for (index,word) in [self.kind,self.id,self.item,self.width,self.height,self.data].into_iter().enumerate(){
            bytes[index*4..index*4+4].copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }
    pub(crate) fn callback(self,owner:u32,target:u32,packet:u32)->GuestCall{
        GuestCall{target,arguments:vec![owner,0x2c,self.id,packet]}
    }
    // Only the measured dimensions are output fields. Reject malformed
    // identity or item-data changes before publishing any geometry.
    pub(crate) fn measured(self,bytes:&[u8])->Option<(u32,u32)>{
        if bytes.len()!=24{return None;}
        let word=|index:usize|u32::from_le_bytes(bytes[index*4..index*4+4].try_into().unwrap());
        if word(0)!=self.kind||word(1)!=self.id||word(2)!=self.item||word(5)!=self.data{return None;}
        let (width,height)=(word(3),word(4));
        if width>1024||!(1..=1024).contains(&height){return None;}
        Some((width,height))
    }
}

#[cfg(test)]
#[test]
fn modal_measure_item_packet_preserves_opaque_data_and_identity(){
    let item=ModalMeasureItem{kind:3,id:7,item:u32::MAX,width:80,height:16,data:0xdeadbeef};
    let mut bytes=item.bytes();
    assert_eq!(bytes.len(),24);
    assert_eq!(item.callback(0x7000,0x1234,0x8000).arguments,vec![0x7000,0x2c,7,0x8000]);
    bytes[16..20].copy_from_slice(&24u32.to_le_bytes());
    assert_eq!(item.measured(&bytes),Some((80,24)));
    assert_eq!(item.measured(&bytes[..20]),None);
    bytes[16..20].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(item.measured(&bytes),None);
    bytes[16..20].copy_from_slice(&24u32.to_le_bytes());
    bytes[20..24].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(item.measured(&bytes),None);
}

#[cfg(test)]
#[test]
fn owner_empty_list_erases_retained_canvas(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x10,"listbox");
    crt.window_rect.insert(1,(0,0,100,100));
    crt.window_visible.insert(2,true);
    crt.modal_dialog=Some(ModalDialog{hwnd:1,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
    register_owner_items(&mut crt,1);
    let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
    finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
    assert!(matches!(owner_item_message(&mut crt,[2,0x180,0,77]),OwnerItemReply::Value(0)));
    let mut drawn=std::collections::BTreeMap::new();
    prepare_owner_item_canvases(&mut crt,1,&mut drawn).unwrap();
    let row=modal_owner_list_draw_items(&crt,1,2)[0];
    drawn.insert((2,0),row);
    modal_canvas(&mut crt,2).unwrap().pixels.fill(255);
    let OwnerItemReply::Delete(r)=owner_item_message(&mut crt,[2,0x182,0,0])
        else{panic!("missing deletion");};
    assert_eq!(finish_owner_deletion(&mut crt,r,true),Some(0));
    prepare_owner_item_canvases(&mut crt,1,&mut drawn).unwrap();
    assert!(drawn.is_empty());
    assert!(modal_owner_list_draw_items(&crt,1,2).is_empty());
    assert!(crt.modal_canvases[&2].pixels.iter().all(|&v|v==0));
    assert!(!crt.modal_invalid.contains_key(&2));
}

#[cfg(test)]
#[test]
fn owner_list_defers_rows_after_reentrant_invalidation(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x10,"listbox");
    crt.window_rect.insert(1,(0,0,100,100));
    crt.window_visible.insert(2,true);
    crt.modal_dialog=Some(ModalDialog{hwnd:1,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
    register_owner_items(&mut crt,1);
    let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
    finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
    for data in [77,88]{
        assert!(matches!(owner_item_message(&mut crt,[2,0x180,0,data]),OwnerItemReply::Value(_)));
    }
    let mut drawn=std::collections::BTreeMap::new();
    prepare_owner_item_canvases(&mut crt,1,&mut drawn).unwrap();
    let rows=modal_owner_list_draw_items(&crt,1,2);
    assert_eq!(rows.len(),2);
    let hdc=begin_modal_owner_draw(&mut crt,1,rows[0],None).unwrap();
    // Simulate an owner callback changing a different item's data.
    assert!(matches!(owner_item_message(&mut crt,[2,0x19a,0,99]),OwnerItemReply::Value(0)));
    finish_modal_owner_draw(&mut crt,2,hdc).unwrap();
    drawn.insert((2,0),rows[0]);
    assert_eq!(modal_owner_list_draw_items(&crt,1,2)[1],rows[1]);
    assert!(begin_modal_owner_draw(&mut crt,1,rows[1],None).is_none());
    assert!(crt.modal_invalid.contains_key(&2));
    assert!(crt.paint_contexts.is_empty());
    prepare_owner_item_canvases(&mut crt,1,&mut drawn).unwrap();
    assert!(drawn.is_empty());
    assert!(!crt.modal_invalid.contains_key(&2));
    let fresh=modal_owner_list_draw_items(&crt,1,2);
    assert_eq!(fresh[0].data,99);
    for row in fresh{
        let hdc=begin_modal_owner_draw(&mut crt,1,row,None).unwrap();
        finish_modal_owner_draw(&mut crt,2,hdc).unwrap();
    }
}
