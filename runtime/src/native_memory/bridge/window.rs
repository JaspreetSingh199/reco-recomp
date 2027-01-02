    unsafe fn finish_window(p:*mut NativeDispatch,window:crate::dispatch::WindowCreation)->BridgeResult<u32>{
        let mut accepted=true;
        let mut result:BridgeResult<()>=Ok(());
        if let Some(hook)=&window.hook_call{
            match unsafe{call_guest(p,hook)}{
                Ok(value)=>accepted=value==0,
                Err(error)=>{accepted=false;result=Err(error);}
            }
            if let Some(&cbt)=hook.arguments.get(2){
                let freed=unsafe{(&mut *p).memory.free(cbt)};
                result=finish_bridge_cleanup(result,freed);
            }
        }
        let hwnd=window.hwnd;
        if result.is_ok(){
            for message in [0x81u32,1]{
                if !accepted{break;}
                let target=unsafe{(&*p).crt.window_proc.get(&hwnd).copied().unwrap_or(0)};
                if target==0{accepted=false;break;}
                let call=crate::dispatch::GuestCall{target,arguments:vec![hwnd,message,0,window.create_struct]};
                match unsafe{call_guest(p,&call)}{
                    Ok(value)=>{
                        if (message==0x81 && value==0) || (message==1 && value==u32::MAX){
                            accepted=false;break;
                        }
                    }
                    Err(error)=>{accepted=false;result=Err(error);break;}
                }
            }
        }
        // The structure remains live for the complete creation sequence.
        let d=unsafe{&mut *p};
        let freed=d.memory.free(window.create_struct);
        result=finish_bridge_cleanup(result,freed);
        if result.is_err(){accepted=false;}
        if !accepted{
            d.crt.window_proc.remove(&hwnd);
            d.crt.window_class.remove(&hwnd);
            d.crt.window_long.retain(|(candidate,_),_|*candidate!=hwnd);
            d.crt.window_menu.remove(&hwnd);
            d.crt.window_text.remove(&hwnd);
            d.crt.window_rect.remove(&hwnd);
            d.crt.window_parent.remove(&hwnd);
            d.crt.window_id.remove(&hwnd);
            d.crt.window_style.remove(&hwnd);
            d.crt.window_enabled.remove(&hwnd);
            d.crt.window_minimized.remove(&hwnd);
            d.crt.window_visible.remove(&hwnd);
            if d.crt.focused_window==hwnd{d.crt.focused_window=0;}
            if d.crt.foreground_window==hwnd{d.crt.foreground_window=0;}
        }
        result?;
        Ok(if accepted{hwnd}else{0})
    }
