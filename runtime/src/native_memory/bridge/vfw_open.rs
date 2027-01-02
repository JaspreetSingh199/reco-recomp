    unsafe fn vfw_message(p:*mut NativeDispatch,target:u32,id:u32,msg:u32,first:u32,second:u32)->BridgeResult<u32>{
        unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![id,crate::vfw::DRIVER_PROC_HDRVR,msg,first,second]})}
    }

    // A mandatory codec cleanup failure invalidates the module lifecycle,
    // even if the original callback returned success. Keep the module
    // identity captured before reentry rather than looking up a stale HIC.
    fn finish_codec_cleanup<T>(state:&mut crate::vfw::VfwState,module:u32,
        result:BridgeResult<T>,cleanup:Result<(),String>)->BridgeResult<T>{
        if cleanup.is_err(){state.quarantine_module(module);}
        finish_bridge_cleanup(result,cleanup)
    }

    unsafe fn open_vfw(p:*mut NativeDispatch,handle:u32)->BridgeResult<u32>{
        use crate::vfw::*;
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_open(handle)}{
            Ok(entry)=>entry,
            Err(_)=>{unsafe{(&mut *p).crt.msvfw.release_hic(handle)};return Ok(0);}
        };
        let target=entry.codec.driver_proc;
        let scratch=match unsafe{(&mut *p).memory.allocate(ICOPEN_SIZE)}{
            Ok(a)=>a,Err(_)=>{
                let state=unsafe{&mut (*p).crt.msvfw};
                let cleanup=state.finish_open(handle,0).map_err(|e|format!("{e:?}"));
                return finish_codec_cleanup(state,entry.codec.module_base,Ok(0),cleanup);
            }
        };
        let(mut loaded,mut enabled,mut id)=(false,false,0);
        let opened=(||->BridgeResult<bool>{
            unsafe{(&mut *p).memory.write_bytes(scratch,&icopen_bytes(entry.codec))}?;
            loaded=unsafe{vfw_message(p,target,0,DRV_LOAD,0,0)}?==1;
            if !loaded{return Ok(false);}
            unsafe{vfw_message(p,target,0,DRV_ENABLE,0,0)}?;
            enabled=true;
            id=unsafe{vfw_message(p,target,0,DRV_OPEN,0,scratch)}?;
            if id==0{return Ok(false);}
            Ok(unsafe{vfw_message(p,target,id,ICM_DECOMPRESS_QUERY,entry.input_format,entry.output_format)}?==ICERR_OK)
        })();
        let free=unsafe{(&mut *p).memory.free(scratch)};
        let success=matches!(&opened,Ok(true))&&free.is_ok();
        // If rollback close fails, retain the undisclosed instance as a
        // quarantine: never FREE a live driver or admit another HIC.
        let mut module_fault=opened.is_err();
        let mut quarantined=module_fault&&id!=0;
        let mut rollback_error=None;
        if !success&&!module_fault{
            if id!=0{
                match unsafe{vfw_message(p,target,id,DRV_CLOSE,0,0)}{
                    Ok(value)=>quarantined=value!=1,
                    Err(error)=>{quarantined=true;module_fault=true;rollback_error=Some(error);}
                }
            }
            if !quarantined{
                for (needed,message) in [(enabled,DRV_DISABLE),(loaded,DRV_FREE)]{
                    if needed&&!module_fault{
                        if let Err(error)=unsafe{vfw_message(p,target,0,message,0,0)}{
                            module_fault=true;
                            rollback_error=Some(error);
                        }
                    }
                }
            }
        }
        let completed=unsafe{
            let state=&mut (&mut *p).crt.msvfw;
            if module_fault{state.quarantine_module(entry.codec.module_base);}
            if quarantined{state.quarantine_open(handle,id)}else{state.finish_open(handle,if success{id}else{0})}
        }.map_err(|e|format!("VFW open completion: {e:?}"));
        let mut result=match opened{
            Ok(_)=>Ok(if success{handle}else{0}),
            Err(error)=>Err(error),
        };
        if let Some(error)=rollback_error{result=Err(error);}
        let state=unsafe{&mut (*p).crt.msvfw};
        result=finish_codec_cleanup(state,entry.codec.module_base,result,free);
        finish_codec_cleanup(state,entry.codec.module_base,result,completed)
    }


    #[cfg(test)]
    #[test]
    fn codec_cleanup_failure_quarantines_original_module(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let proc=d.memory.map_thunks(&[0xc2,20,0]).unwrap();
        let module=0x10000000;
        let state=&mut d.crt.msvfw;
        state.register_codec(FOURCC_VIDC,FOURCC_IV50,proc,module,|a|a==proc).unwrap();
        state.mark_module_attached(module);
        assert!(state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        assert_eq!(finish_codec_cleanup(state,module,Ok(42),Ok(())).unwrap(),42);
        assert!(state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        // Failure after an apparent success is not a successful publication.
        let result=finish_codec_cleanup(state,module,Ok(42),Err("cleanup".into()));
        assert!(matches!(result,Err(BridgeError::Message(ref e)) if e=="cleanup"));
        assert!(!state.codec_available(FOURCC_VIDC,FOURCC_IV50));
        assert!(state.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).is_none());
    }
