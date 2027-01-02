    // Shared synchronous measurement boundary. The caller must revalidate
    // control/item ownership before publishing the returned dimensions.
    #[cfg(feature="interactive")]
    unsafe fn measure_modal_item(p:*mut NativeDispatch,owner:u32,target:u32,
        item:crate::dispatch::ModalMeasureItem)->BridgeResult<(u32,u32)>{
        if unsafe{(&*p).crt.window_proc.get(&owner).copied()}!=Some(target){
            return Err("owner-draw measurement owner changed".into());
        }
        let packet=unsafe{(&mut *p).memory.allocate(24)}?;
        let result=(||{
            unsafe{(&mut *p).memory.write_bytes(packet,&item.bytes())}?;
            let handled=unsafe{call_guest(p,&item.callback(owner,target,packet))}?;
            let d=unsafe{&*p};
            if handled==0||d.crt.window_proc.get(&owner).copied()!=Some(target){
                return Err("owner-draw measurement rejected or owner changed".into());
            }
            let bytes=d.memory.read_bytes(packet,24)?;
            item.measured(&bytes).ok_or_else(||"invalid owner-draw measurement output".into())
        })();
        let free=unsafe{(&mut *p).memory.free(packet)};
        finish_bridge_cleanup(result,free)
    }

    #[cfg(feature="interactive")]
    unsafe fn draw_modal_owner_controls(p:*mut NativeDispatch,hwnd:u32,
        drawn:&mut std::collections::BTreeMap<u32,crate::dispatch::ModalOwnerDraw>)->BridgeResult<()>{
        use crate::dispatch::*;
        let pressed=unsafe{(&*p).window.as_ref().and_then(|window|window.modal_pressed_control())};
        let items=modal_owner_draw_items(unsafe{&(*p).crt},hwnd,pressed);
        drawn.retain(|control,_|items.iter().any(|(item,_)|item.control==*control));
        for (item,invalid) in items{
            if !invalid&&drawn.get(&item.control)==Some(&item){continue;}
            let d=unsafe{&mut *p};
            if d.crt.modal_dialog.as_ref().is_none_or(|modal|modal.hwnd!=hwnd||modal.result.is_some()){break;}
            let packet=d.memory.allocate(48)?;
            let Some(hdc)=begin_modal_owner_draw(&mut d.crt,hwnd,item,pressed)else{
                d.memory.free(packet)?;
                continue;
            };
            let result=match d.memory.write_bytes(packet,&item.bytes(hdc)){
                Ok(())=>unsafe{call_guest(p,&item.callback(packet))}.map(|_|()),
                Err(error)=>Err(error.into()),
            };
            let d=unsafe{&mut *p};
            let dc=finish_modal_owner_draw(&mut d.crt,item.control,hdc);
            let free=d.memory.free(packet);
            finish_bridge_cleanup(finish_bridge_cleanup(result,dc),free)?;
            drawn.insert(item.control,item);
        }
        Ok(())
    }

    #[cfg(feature="interactive")]
    unsafe fn run_modal(p:*mut NativeDispatch,init:crate::dispatch::GuestCall)->BridgeResult<u32>{
        let hwnd=init.arguments[0];
        let result=(||{
            unsafe{call_guest(p,&init)}?;
            let mut drawn=std::collections::BTreeMap::new();
            loop{
                unsafe{draw_modal_owner_controls(p,hwnd,&mut drawn)}?;
                let event={
                    let d=unsafe{&mut *p};
                    if let Some(value)=d.crt.modal_dialog.as_ref().and_then(|m|m.result){return Ok(value);}
                    if !d.crt.window_proc.contains_key(&hwnd){return Ok(u32::MAX);}
                    // Explicitly posted messages to the modal root remain
                    // ordered; unrelated window messages stay queued.
                    if let Some(m)=crate::dispatch::take_modal_message(&mut d.crt,hwnd){
                        Some((m.hwnd,m.message,m.wparam,m.lparam))
                    }else{
                        d.window.as_mut().ok_or("modal window unavailable")?.modal_step(&mut d.crt)?
                            .map(|(msg,w,l)|{
                                // Host-generated control notifications belong to
                                // the immediate dialog/page parent, not its root.
                                let recipient=if msg==0x111&&l!=0{
                                    d.crt.window_parent.get(&l).copied()
                                        .filter(|&parent|crate::dispatch::modal_window_belongs_to(&d.crt,hwnd,parent))
                                        .unwrap_or(hwnd)
                                }else{hwnd};
                                (recipient,msg,w,l)
                            })
                    }
                };
                if let Some((recipient,msg,wparam,lparam))=event{
                    let target=if msg==0xf {
                        let d=unsafe{&mut *p};
                        let Some(target)=crate::dispatch::modal_paint_callback(&mut d.crt,recipient) else{continue;};
                        target
                    }else{
                        unsafe{(&*p).crt.window_proc.get(&recipient).copied()}.ok_or("modal procedure disappeared")?
                    };
                    unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![recipient,msg,wparam,lparam]})}?;
                    // A close event may be unhandled; cancel rather than
                    // wait forever after the host window was closed.
                    if msg==0x10&&unsafe{(&*p).crt.modal_dialog.as_ref().is_some_and(|m|m.result.is_none())}{return Ok(u32::MAX);}
                }else{std::thread::sleep(std::time::Duration::from_millis(8));}
            }
        })();
        // Destruction notifications must run before the recorded owner is
        // re-enabled; never call an already destroyed root.
        let result=if result.is_ok(){
            let mut cleanup=Ok(0);
            for msg in [2,0x82]{
                // WM_DESTROY can subclass or destroy its own window. Do not
                // invoke a stale procedure for the next notification.
                let Some(target)=(unsafe{(&*p).crt.window_proc.get(&hwnd).copied()})else{break;};
                cleanup=unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![hwnd,msg,0,0]})};
                if cleanup.is_err(){break;}
            }
            cleanup.and(result)
        }else{result};
        let d=unsafe{&mut *p};
        crate::dispatch::finish_modal_dialog(&mut d.crt);
        if let Some(window)=d.window.as_mut(){window.modal_finished();}
        result
    }
