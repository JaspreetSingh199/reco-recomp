    unsafe fn finish_window(p:*mut NativeDispatch,window:crate::dispatch::WindowCreation)->Result<u32,String>{
        let mut accepted=true;
        if let Some(hook)=&window.hook_call{
            accepted=unsafe{call_guest(p,hook)}?==0;
            if let Some(&cbt)=hook.arguments.get(2){
                unsafe{(&mut *p).memory.free(cbt)}?;
            }
        }
        let hwnd=window.hwnd;
        for message in [0x81u32,1]{
            if !accepted{break;}
            let target=unsafe{(&*p).crt.window_proc.get(&hwnd).copied().unwrap_or(0)};
            if target==0{accepted=false;break;}
            let call=crate::dispatch::GuestCall{target,arguments:vec![hwnd,message,0,window.create_struct]};
            let result=unsafe{call_guest(p,&call)}?;
            if (message==0x81 && result==0) || (message==1 && result==u32::MAX){
                accepted=false;break;
            }
        }
        // The structure remains live for the complete creation sequence.
        let d=unsafe{&mut *p};
        d.memory.free(window.create_struct)?;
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
        Ok(if accepted{hwnd}else{0})
    }
