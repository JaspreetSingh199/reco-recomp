    unsafe fn close_vfw(p:*mut NativeDispatch,handle:u32)->BridgeResult<u32>{
        use crate::vfw::*;
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_close(handle)}{
            Ok(entry)=>entry,Err(_)=>return Ok(ICERR_NOTREADY)
        };
        let(target,id)=(entry.codec.driver_proc,entry.driver_id);
        let ended=if entry.state==VfwHandleState::DecompressInitialized{
            match unsafe{vfw_message(p,target,id,ICM_DECOMPRESS_END,0,0)}{
                Ok(result)=>result==ICERR_OK,
                Err(error)=>{
                    let state=unsafe{&mut (&mut *p).crt.msvfw};
                    state.quarantine_module(entry.codec.module_base);
                    let cleanup=state.finish_close(handle,false,false).map_err(|e|format!("VFW close completion: {e:?}"));
                    return finish_bridge_cleanup::<u32>(Err(error),cleanup);
                }
            }
        }else{false};
        let closed=unsafe{vfw_message(p,target,id,DRV_CLOSE,0,0)};
        let success=matches!(&closed,Ok(1));
        let mut shutdown=Ok(0);
        if success{
            shutdown=unsafe{vfw_message(p,target,0,DRV_DISABLE,0,0)};
            if shutdown.is_ok(){shutdown=unsafe{vfw_message(p,target,0,DRV_FREE,0,0)};}
        }
        let completed=unsafe{
            let state=&mut (&mut *p).crt.msvfw;
            if closed.is_err()||shutdown.is_err(){state.quarantine_module(entry.codec.module_base);}
            state.finish_close(handle,ended,success)
        }.map_err(|e|format!("VFW close completion: {e:?}"));
        let result=match closed{
            Ok(1)=>match shutdown{
                Ok(_)=>Ok(ICERR_OK),
                Err(error)=>Err(error),
            },
            Ok(_)=>Ok(ICERR_UNSUPPORTED),
            Err(error)=>Err(error),
        };
        finish_codec_cleanup(unsafe{&mut (*p).crt.msvfw},entry.codec.module_base,result,completed)
    }

    #[cfg(test)]
    #[test]
    fn vfw_open_query_close_requires_attached_module_and_rolls_back(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Synthetic DriverProc: return one for DRV_* and zero for ICM_*.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x0c,0x83,0xf8,6,
            0x0f,0x96,0xc0,0x0f,0xb6,0xc0,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let locate=|d:&mut NativeDispatch|d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        let h=locate(&mut d);
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.active_hic(),0);
        d.crt.msvfw.mark_module_attached(0x10000000);
        let h=locate(&mut d);
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),h);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().driver_id,1);
        let second=locate(&mut d);
        assert_eq!(unsafe{open_vfw(p,second)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.active_hic(),1);
        let begin=d.crt.msvfw.begin_decompress_call(h,0x100,0x200).unwrap();
        assert_eq!(unsafe{finish_vfw(p,begin)}.unwrap(),ICERR_OK);
        assert_eq!(unsafe{close_vfw(p,h)}.unwrap(),ICERR_OK);
        assert_eq!(d.crt.msvfw.active_hic(),0);
        // A driver that rejects query must be closed and removed.
        let reject=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc2,20,0]).unwrap();
        let handler=fourcc(b"TEST");
        d.crt.msvfw.register_codec(FOURCC_VIDC,handler,reject,0x20000000,|a|a==reject).unwrap();
        d.crt.msvfw.mark_module_attached(0x20000000);
        let h=d.crt.msvfw.locate(FOURCC_VIDC,handler,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.active_hic(),0);
        // Query returns one (failure) and CLOSE returns zero (failure).
        // This must retain a quarantined ID, not a decodable Located HIC.
        let stuck=d.memory.map_thunks(&[0x31,0xc0,0x83,0x7c,0x24,0x0c,4,
            0x0f,0x95,0xc0,0xc2,20,0]).unwrap();
        let handler=fourcc(b"STUK");
        d.crt.msvfw.register_codec(FOURCC_VIDC,handler,stuck,0x30000000,|a|a==stuck).unwrap();
        d.crt.msvfw.mark_module_attached(0x30000000);
        let h=d.crt.msvfw.locate(FOURCC_VIDC,handler,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().state,VfwHandleState::Quarantined);
        assert!(d.crt.msvfw.begin_decompress_call(h,0x100,0x200).is_err());
        assert!(!d.crt.msvfw.codec_available(FOURCC_VIDC,handler));
    }

    // Retail seeks by absolute sample number, even for delta-compressed IV50.
    // Replay bounded missing samples through the same initialized HIC and
    // persistent output surface; never publish intermediate frames.
    unsafe fn frame_vfw(p:*mut NativeDispatch,frame:crate::vfw::VfwFrameCall)->BridgeResult<u32>{
        use crate::vfw::*;
        let Some(origin)=frame.movie_origin else{return unsafe{frame_vfw_one(p,frame)};};
        if !unsafe{validate_vfw_frame_memory(p,&frame)}{return Ok(ICERR_BADPARAM);}
        if unsafe{(&*p).crt.msvfw.ready_to_decompress(frame.handle,frame.input_format,frame.output_format)}.is_err(){return Ok(ICERR_NOTREADY);}
        let module=match unsafe{(&*p).crt.msvfw.hic(frame.handle)}{
            Some(entry)=>entry.codec.module_base,None=>return Ok(ICERR_NOTREADY)
        };
        let (previous,decoder_dirty)=unsafe{(&*p).crt.msvfw.movie_cursor(&frame)};
        let previous=previous.filter(|old|old.stream==origin.stream);
        if previous==Some(origin){
            let repeat=VfwFrameCall{input_size:0,input_size_override:true,..frame};
            return Ok(if unsafe{(&mut *p).crt.msvfw.note_repeat(&repeat)}.is_ok(){ICERR_OK}else{ICERR_NOTREADY});
        }
        let plan={
            let d=unsafe{&*p};
            let Some(stream)=d.crt.avi.stream(origin.stream)else{return Ok(ICERR_BADPARAM);};
            if stream.variable_sample_bytes(origin.index).map(|b|b.len())!=Some(frame.input_size as usize){return Ok(ICERR_BADPARAM);}
            let Some((start,restart))=stream.movie_replay_start(origin.index,previous.map(|old|old.index))else{return Ok(ICERR_NOTREADY);};
            // Preflight sizes and bound total local scratch before any callbacks.
            let mut total=0usize;
            let mut largest=0usize;
            for i in start..origin.index{
                let Some(bytes)=stream.variable_sample_bytes(i)else{return Ok(ICERR_BADPARAM);};
                let Some(next)=total.checked_add(bytes.len())else{return Ok(ICERR_BADPARAM);};
                total=next;largest=largest.max(bytes.len());
                if total>64*1024*1024{return Ok(ICERR_NOTREADY);}
            }
            (start,restart,largest)
        };
        let (start,restart,largest)=plan;
        if restart&&decoder_dirty{
            let end=match unsafe{(&*p).crt.msvfw.end_decompress_call(frame.handle)}{Ok(call)=>call,Err(_)=>return Ok(ICERR_NOTREADY)};
            let value=unsafe{finish_vfw(p,end)}?;
            if value!=ICERR_OK{return Ok(value);}
            let begin=match unsafe{(&*p).crt.msvfw.begin_decompress_call(frame.handle,frame.input_format,frame.output_format)}{Ok(call)=>call,Err(_)=>return Ok(ICERR_NOTREADY)};
            let value=unsafe{finish_vfw(p,begin)}?;
            if value!=ICERR_OK{return Ok(value);}
        }
        let scratch=if largest==0{None}else{Some(unsafe{(&mut *p).memory.allocate(largest as u32)}?)};
        let replay=(||->BridgeResult<u32>{
            for index in start..origin.index{
                let bytes=unsafe{(&*p).crt.avi.stream(origin.stream)}
                    .and_then(|s|s.variable_sample_bytes(index)).ok_or("movie stream sample disappeared")?.to_vec();
                let address=scratch.unwrap_or(frame.input_data);
                if !bytes.is_empty(){unsafe{(&mut *p).memory.write_bytes(address,&bytes)}?;}
                let step=VfwFrameCall{input_data:address,input_size:bytes.len() as u32,input_size_override:true,
                    movie_origin:Some(VideoReadOrigin{stream:origin.stream,index}),..frame};
                let value=unsafe{frame_vfw_one(p,step)}?;
                if value!=ICERR_OK{return Ok(value);}
            }
            unsafe{frame_vfw_one(p,frame)}
        })();
        let freed=match scratch{
            Some(address)=>unsafe{(&mut *p).memory.free(address)},
            None=>Ok(()),
        };
        finish_codec_cleanup(unsafe{&mut (*p).crt.msvfw},module,replay,freed)
    }

    unsafe fn validate_vfw_frame_memory(p:*mut NativeDispatch,frame:&crate::vfw::VfwFrameCall)->bool{
        let overlap=|a:u32,n:u32,b:u32,m:u32|{
            u64::from(a)<u64::from(b)+u64::from(m)&&u64::from(b)<u64::from(a)+u64::from(n)
        };
        if frame.input_data==0||frame.output_data==0||frame.output_size==0||
            (frame.input_size==0&&!frame.input_size_override)||
            frame.input_size>64*1024*1024||frame.output_size>64*1024*1024||
            (frame.input_size!=0&&overlap(frame.input_data,frame.input_size,frame.output_data,frame.output_size))||
            overlap(frame.input_format,40,frame.output_data,frame.output_size)||
            overlap(frame.output_format,40,frame.output_data,frame.output_size){
            return false;
        }
        {
            let d=unsafe{&mut *p};
            if (frame.input_size!=0&&d.memory.read_bytes_view(frame.input_data,frame.input_size as usize).is_err())||
               d.memory.update_bytes(frame.output_data,frame.output_size as usize,&mut |_|Ok(())).is_err(){
                return false;
            }
        }
        true
    }

    unsafe fn frame_vfw_one(p:*mut NativeDispatch,frame:crate::vfw::VfwFrameCall)->BridgeResult<u32>{
        use crate::vfw::*;
        if !unsafe{validate_vfw_frame_memory(p,&frame)}{return Ok(ICERR_BADPARAM);}
        if frame.input_size==0{
            return Ok(if unsafe{(&mut *p).crt.msvfw.note_repeat(&frame)}.is_ok(){ICERR_OK}else{ICERR_NOTREADY});
        }
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_frame(&frame)}{
            Ok(e)=>e,Err(_)=>return Ok(ICERR_NOTREADY)
        };
        // The observed retail AVI player never writes the current sample
        // length into biSizeImage. Temporarily publish the exact one-shot read
        // length for the codec, then restore the caller's header.
        let original_size=if frame.input_size_override{
            let d=unsafe{&mut *p};
            let field=frame.input_format.checked_add(20);
            match field.and_then(|a|d.memory.read_u32(a).ok().map(|old|(a,old))){
                Some((a,old)) if d.memory.write_u32(a,frame.input_size).is_ok()=>Some((a,old)),
                _=>{
                    let state=&mut d.crt.msvfw;
                    let cleanup=state.complete_frame(&frame,false).map_err(|e|format!("{e:?}"));
                    return finish_codec_cleanup(state,entry.codec.module_base,Ok(ICERR_BADPARAM),cleanup);
                }
            }
        }else{None};
        let scratch=unsafe{(&mut *p).memory.allocate(ICDECOMPRESS_SIZE)};
        let mut callback_fault=false;
        let mut scratch_cleanup_fault=false;
        let result=match scratch{
            Ok(a)=>{
                let written=unsafe{(&mut *p).memory.write_bytes(a,&frame.bytes())};
                let called=match written{
                    Ok(())=>{
                        let result=unsafe{vfw_message(p,entry.codec.driver_proc,entry.driver_id,ICM_DECOMPRESS,a,ICDECOMPRESS_SIZE)};
                        callback_fault=result.is_err();
                        result
                    },
                    Err(e)=>Err(e.into()),
                };
                let freed=unsafe{(&mut *p).memory.free(a)};
                scratch_cleanup_fault=freed.is_err();
                finish_bridge_cleanup(called,freed)
            },
            Err(e)=>Err(e.into()),
        };
        let restored=if let Some((a,old))=original_size{unsafe{(&mut *p).memory.write_u32(a,old)}}else{Ok(())};
        let completed={
            let state=unsafe{&mut (&mut *p).crt.msvfw};
            let completion=state.complete_frame(&frame,matches!(&result,Ok(ICERR_OK))&&restored.is_ok())
                .map_err(|e|format!("VFW frame completion: {e:?}"));
            if callback_fault||scratch_cleanup_fault||restored.is_err()||completion.is_err(){state.quarantine_module(entry.codec.module_base);}
            completion
        };
        let result=finish_bridge_cleanup(result,restored);
        finish_bridge_cleanup(result,completed)
    }

    #[cfg(test)]
    #[test]
    fn vfw_frame_marshalling_checks_output_and_restores_state(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Load ICDECOMPRESS*, read input biSizeImage and write its low byte.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x10,0x8b,0x50,0x04,0x8b,0x52,0x14,0x8b,0x40,0x10,0x88,0x10,0x31,0xc0,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let input_header=d.memory.allocate(40).unwrap();
        d.memory.write_u32(input_header+20,0x7f).unwrap();
        let h=d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,input_header,0x200).unwrap();
        d.crt.msvfw.test_set_open_driver_id(h,1);
        d.crt.msvfw.begin_decompress(h,input_header,0x200).unwrap();
        let src=d.memory.allocate(16).unwrap();
        let dst=d.memory.allocate(16).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let request=VfwFrameCall{handle:h,flags:0,input_format:input_header,input_data:src,input_size:16,input_size_override:false,movie_origin:None,
            output_format:0x200,output_data:dst,output_size:16};
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{output_data:src,..request})}.unwrap(),ICERR_BADPARAM);
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{output_size:64*1024*1024,..request})}.unwrap(),ICERR_BADPARAM);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().state,VfwHandleState::DecompressInitialized);
        let repeat=VfwFrameCall{input_size:0,input_size_override:true,..request};
        assert_eq!(unsafe{frame_vfw(p,repeat)}.unwrap(),ICERR_NOTREADY);
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[0x7f]);
        assert_eq!(unsafe{frame_vfw(p,repeat)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[0x7f]);
        let other=d.memory.allocate(16).unwrap();
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{output_data:other,..repeat})}.unwrap(),ICERR_NOTREADY);
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{input_size_override:false,..repeat})}.unwrap(),ICERR_BADPARAM);
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{input_size_override:true,..request})}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[16]);
        assert_eq!(d.memory.read_u32(input_header+20).unwrap(),0x7f);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().state,VfwHandleState::DecompressInitialized);
        d.crt.msvfw.reserve_frame(&request).unwrap();
        assert!(d.crt.msvfw.reserve_close(h).is_err());
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_NOTREADY);
        d.crt.msvfw.end_frame(h).unwrap();
    }

    #[cfg(test)]
    #[test]
    fn vfw_movie_seek_replays_missing_frames_and_restarts_backward(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Synthetic driver increments one output byte for each frame only;
        // END and BEGIN succeed without reading ICDECOMPRESS arguments.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x0c,0x3d,0x0d,0x40,0,0,0x75,9,
            0x8b,0x44,0x24,0x10,0x8b,0x40,0x10,0xfe,0,0x31,0xc0,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let header=d.memory.allocate(40).unwrap();let src=d.memory.allocate(16).unwrap();let dst=d.memory.allocate(16).unwrap();
        d.memory.write_u32(header+20,16).unwrap();d.memory.write_bytes(dst,&[0]).unwrap();
        let h=d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,header,0x200).unwrap();
        d.crt.msvfw.test_set_open_driver_id(h,1);d.crt.msvfw.begin_decompress(h,header,0x200).unwrap();
        let stream=d.crt.avi.open_stream(crate::avi::synthetic_iv50_movie(),0).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let request=VfwFrameCall{handle:h,flags:0,input_format:header,input_data:src,input_size:3,input_size_override:true,
            movie_origin:Some(VideoReadOrigin{stream,index:2}),output_format:0x200,output_data:dst,output_size:16};
        d.memory.write_bytes(src,b"CCC").unwrap();
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[3]);
        assert_eq!(d.memory.read_bytes(src,3).unwrap(),b"CCC");
        assert_eq!(d.memory.read_u32(header+20).unwrap(),16);
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[3]);
        d.memory.write_bytes(src,b"A").unwrap();
        let backward=VfwFrameCall{input_size:1,movie_origin:Some(VideoReadOrigin{stream,index:0}),..request};
        assert_eq!(unsafe{frame_vfw(p,backward)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[4]);
        assert_eq!(d.crt.msvfw.movie_cursor(&backward).0,backward.movie_origin);
    }

    // No dispatcher borrow survives the guest call. Nested providers may
    // reenter, but cannot close or transition this reserved HIC.
    unsafe fn finish_vfw(p:*mut NativeDispatch,call:crate::vfw::VfwDriverCall)->BridgeResult<u32>{
        if !unsafe{(&*p).memory.is_executable(call.driver_proc)}{
            return Ok(crate::vfw::ICERR_UNSUPPORTED);
        }
        let module={
            let state=unsafe{&mut (*p).crt.msvfw};
            let Some(module)=state.hic(call.handle).map(|entry|entry.codec.module_base)else{
                return Ok(crate::vfw::ICERR_NOTREADY);
            };
            if state.start_driver_call(&call).is_err(){return Ok(crate::vfw::ICERR_NOTREADY);}
            module
        };
        let guest=crate::dispatch::GuestCall{target:call.driver_proc,arguments:call.arguments().to_vec()};
        let result=unsafe{call_guest(p,&guest)};
        let value=result.as_ref().copied().unwrap_or(crate::vfw::ICERR_UNSUPPORTED);
        let state=unsafe{&mut (*p).crt.msvfw};
        let cleanup=state.finish_driver_call(&call,value).map_err(|e|format!("VFW completion: {e:?}"));
        if result.is_err(){state.quarantine_module(module);}
        finish_codec_cleanup(state,module,result,cleanup)
    }

    #[cfg(test)]
    #[test]
    fn vfw_five_arg_bridge_reserves_initialized_handle_and_preserves_signed_result(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Return lParam1 - lParam2; RET 20 validates callee cleanup.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x10,0x2b,0x44,0x24,0x14,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let hic=d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let begin=d.crt.msvfw.begin_decompress_call(hic,0x100,0x200).unwrap();
        assert_eq!(unsafe{finish_vfw(p,begin)}.unwrap(),ICERR_NOTREADY);
        assert_eq!(d.crt.msvfw.hic(hic).unwrap().state,VfwHandleState::Located);
        d.crt.msvfw.test_set_open_driver_id(hic,17);
        let begin=d.crt.msvfw.begin_decompress_call(hic,0x100,0x200).unwrap();
        for _ in 0..16 {
            assert_eq!(unsafe{finish_vfw(p,begin)}.unwrap(),(-256i32) as u32);
            assert_eq!(d.crt.msvfw.hic(hic).unwrap().state,VfwHandleState::Located);
        }
        d.crt.msvfw.start_driver_call(&begin).unwrap();
        assert!(!d.crt.msvfw.release_hic(hic));
        assert!(d.crt.msvfw.start_driver_call(&begin).is_err());
        d.crt.msvfw.finish_driver_call(&begin,ICERR_OK).unwrap();
        let end=d.crt.msvfw.end_decompress_call(hic).unwrap();
        assert_eq!(unsafe{finish_vfw(p,end)}.unwrap(),ICERR_OK);
        assert_eq!(d.crt.msvfw.hic(hic).unwrap().state,VfwHandleState::Located);
    }
