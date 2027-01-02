    unsafe fn vfw_message(p:*mut NativeDispatch,target:u32,id:u32,msg:u32,first:u32,second:u32)->BridgeResult<u32>{
        unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![id,crate::vfw::DRIVER_PROC_HDRVR,msg,first,second]})}
    }

    unsafe fn open_vfw(p:*mut NativeDispatch,handle:u32)->BridgeResult<u32>{
        use crate::vfw::*;
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_open(handle)}{
            Ok(entry)=>entry,
            Err(_)=>{unsafe{(&mut *p).crt.msvfw.release_hic(handle)};return Ok(0);}
        };
        let target=entry.codec.driver_proc;
        let scratch=match unsafe{(&mut *p).memory.allocate(ICOPEN_SIZE)}{
            Ok(a)=>a,Err(_)=>{unsafe{(&mut *p).crt.msvfw.finish_open(handle,0)}.map_err(|e|format!("{e:?}"))?;return Ok(0);}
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
        if !success&&!module_fault{
            if id!=0{quarantined=!matches!(unsafe{vfw_message(p,target,id,DRV_CLOSE,0,0)},Ok(1));}
            if !quarantined{
                if enabled{module_fault=unsafe{vfw_message(p,target,0,DRV_DISABLE,0,0)}.is_err();}
                if loaded&&!module_fault{module_fault=unsafe{vfw_message(p,target,0,DRV_FREE,0,0)}.is_err();}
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
        result=finish_bridge_cleanup(result,free);
        finish_bridge_cleanup(result,completed)
    }

