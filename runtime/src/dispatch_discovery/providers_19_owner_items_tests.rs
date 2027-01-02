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
    fn owner_list_viewport_lifetime(){
        let mut crt=fixture(0x10,"listbox");
        register_owner_items(&mut crt,1);
        let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
        assert_eq!(value(owner_item_message(&mut crt,[2,0x197,0,0])),u32::MAX);
        assert_eq!(crt.owner_items[&2].top,0);
        finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
        for (i,data) in [10,20,30,40].into_iter().enumerate(){
            assert_eq!(value(owner_item_message(&mut crt,[2,0x180,0,data])),i as u32);
        }
        assert_eq!(value(owner_item_message(&mut crt,[2,0x197,2,0])),0);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x197,4,0])),u32::MAX);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x181,1,99])),1);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x18e,0,0])),3);
        assert_eq!(crt.owner_items[&2].items[3].data,30);
        for (index,top,data) in [(1,2,30),(3,2,30),(2,1,20)]{
            let OwnerItemReply::Delete(r)=owner_item_message(&mut crt,[2,0x182,index,0])else{panic!("deletion");};
            let before=crt.owner_items[&2].top;
            assert_eq!(value(owner_item_message(&mut crt,[2,0x197,0,0])),u32::MAX);
            assert_eq!(crt.owner_items[&2].top,before);
            finish_owner_deletion(&mut crt,r,true).unwrap();
            assert_eq!(value(owner_item_message(&mut crt,[2,0x18e,0,0])),top);
            assert_eq!(crt.owner_items[&2].items[top as usize].data,data);
        }
        assert!(matches!(owner_item_message(&mut crt,[2,0x184,0,0]),OwnerItemReply::Reset));
        while let Some(r)=reserve_owner_reset_item(&mut crt,2).unwrap(){
            finish_owner_deletion(&mut crt,r,true).unwrap();
        }
        assert_eq!(value(owner_item_message(&mut crt,[2,0x18e,0,0])),0);
        assert_eq!(value(owner_item_message(&mut crt,[2,0x18b,0,0])),0);
    }
    #[test]
    fn owner_list_notification_and_clipped_input(){
        for notify in [false,true]{
            let mut crt=fixture(0x10|u32::from(notify),"listbox");
            crt.window_rect.insert(1,(0,0,40,35));
            crt.window_rect.insert(2,(-5,-5,75,55));
            crt.window_visible.insert(2,true);
            crt.modal_dialog=Some(ModalDialog{hwnd:1,result:None,parent:0,parent_enabled:true,focus:0,foreground:0});
            register_owner_items(&mut crt,1);
            let r=reserve_fixed_owner_measurement(&mut crt,2).unwrap();
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),None);
            finish_owner_measurement(&mut crt,r,Some((80,16))).unwrap();
            for data in [10,20,30]{value(owner_item_message(&mut crt,[2,0x180,0,data]));}
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),Some(0));
            assert_eq!(modal_owner_list_hit(&crt,1,2,39,34),Some(2));
            for (x,y) in [(-1,0),(0,-1),(40,0),(0,35)]{
                assert_eq!(modal_owner_list_hit(&crt,1,2,x,y),None);
            }
            assert_eq!(modal_owner_list_user_select(&mut crt,1,2,1),notify);
            assert_eq!(value(owner_item_message(&mut crt,[2,0x188,0,0])),1);
            assert!(!modal_owner_list_user_select(&mut crt,1,2,1));
            crt.window_visible.insert(2,false);
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),None);
            crt.window_visible.insert(2,true);
            crt.window_enabled.insert(2,false);
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),None);
            crt.window_enabled.insert(2,true);
            crt.window_proc.insert(1,0x402000);
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),None);
            crt.window_proc.insert(1,0x401000);
            let OwnerItemReply::Delete(r)=owner_item_message(&mut crt,[2,0x182,0,0])else{panic!("deletion");};
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),None);
            assert!(!modal_owner_list_user_select(&mut crt,1,2,0));
            assert_eq!(finish_owner_deletion(&mut crt,r,false),None);
            assert_eq!(value(owner_item_message(&mut crt,[2,0x188,0,0])),1);
            assert_eq!(modal_owner_list_hit(&crt,1,2,0,0),Some(0));
        }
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

#[cfg(test)]
#[test]
fn owner_item_identity_ignores_visibility_and_disabled_state(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x20,"listbox");
    register_owner_items(&mut crt,1);
    let OwnerItemReply::Measure(r)=owner_item_message(&mut crt,[2,0x180,0,77])
        else{panic!("missing reservation");};
    crt.window_style.insert(2,0x58000020);
    assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,16))),Some(0));
    assert!(matches!(owner_item_message(&mut crt,[2,0x199,0,0]),OwnerItemReply::Value(77)));
    let OwnerItemReply::Measure(r)=owner_item_message(&mut crt,[2,0x180,0,88])
        else{panic!("missing reservation");};
    crt.window_style.insert(2,0x58000060);
    assert_eq!(finish_owner_measurement(&mut crt,r,Some((80,16))),None);
    crt.window_style.insert(2,0x40000020);
    assert!(matches!(owner_item_message(&mut crt,[2,0x18b,0,0]),OwnerItemReply::Value(1)));
}

#[cfg(test)]
#[test]
fn registered_owner_items_use_owner_paint_routing(){
    let mut crt=CrtState::default();
    owner_item_test_dialog(&mut crt,0x401000,0x20,"listbox");
    assert!(!modal_builtin_owner_draw(&crt,2));
    register_owner_items(&mut crt,1);
    assert!(modal_builtin_owner_draw(&crt,2));
    crt.window_style.insert(2,0x40000060);
    assert!(!modal_builtin_owner_draw(&crt,2));
}
