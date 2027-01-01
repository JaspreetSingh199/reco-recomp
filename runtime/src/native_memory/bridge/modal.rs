    #[cfg(feature="interactive")]
    unsafe fn run_modal(p:*mut NativeDispatch,init:crate::dispatch::GuestCall)->Result<u32,String>{
        let hwnd=init.arguments[0];
        let result=(||{
            unsafe{call_guest(p,&init)}?;
            loop{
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
