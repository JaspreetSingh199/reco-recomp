    use super::*;
    struct Mem{bytes:Vec<u8>,next:u32,alloc:BTreeMap<u32,u32>}
    impl Mem{fn new()->Self{Self{bytes:vec![0;65536],next:4096,alloc:BTreeMap::new()}}}
    impl GuestIo for Mem{
        fn read_u32(&self,p:u32)->Result<u32,String>{Ok(u32::from_le_bytes(self.read_bytes(p,4)?.try_into().unwrap()))}
        fn write_u32(&mut self,p:u32,v:u32)->Result<(),String>{self.write_bytes(p,&v.to_le_bytes())}
        fn read_bytes(&self,p:u32,n:usize)->Result<Vec<u8>,String>{self.bytes.get(p as usize..p as usize+n).map(|b|b.to_vec()).ok_or("read bounds".into())}
        fn write_bytes(&mut self,p:u32,b:&[u8])->Result<(),String>{
            self.bytes.get_mut(p as usize..p as usize+b.len()).ok_or("write bounds")?.copy_from_slice(b);Ok(())
        }
        fn allocate(&mut self,n:u32)->Result<u32,String>{self.allocate_aligned(n,4)}
        fn allocate_aligned(&mut self,n:u32,align:u32)->Result<u32,String>{
            let p=(self.next+align-1)&!(align-1);self.next=p+n;
            if self.next as usize>self.bytes.len(){return Err("test oom".into());}
            self.alloc.insert(p,n);Ok(p)
        }
        fn free(&mut self,p:u32)->Result<(),String>{self.alloc.remove(&p).map(|_|()).ok_or("unknown allocation".into())}
        fn allocation_size(&self,p:u32)->Result<u32,String>{self.alloc.get(&p).copied().ok_or("unknown allocation".into())}
    }

    #[test]
    fn retail_source_gain_recovers_from_saturation_and_tracks_buffer_lifetime(){
        let mut m=Mem::new();let mut a=AudioState::default();
        a.create_device(&mut m,64).unwrap();let dev=m.read_u32(64).unwrap();
        let f=Format{channels:1,rate:48000,bits:16};
        m.write_bytes(100,&f.bytes()).unwrap();words(&mut m,128,&[20,0,4096,0,100]).unwrap();
        a.device(&mut m,3,&[dev,128,68,0]).unwrap();let b=m.read_u32(68).unwrap();
        a.capture_retail_source_gain(b,0x100,2.0,0.75);
        assert_eq!(a.retail_effective_gain(b,0x100,1.0),Some(1.0));
        assert_eq!(a.retail_effective_gain(b,0x100,0.5),Some(0.75));
        assert_eq!(a.retail_effective_gain(b,0x100,0.0),Some(0.0));
        assert_eq!(a.retail_effective_gain(b,0x101,1.0),None);
        a.device(&mut m,5,&[dev,b,72]).unwrap();
        assert_eq!(a.retail_effective_gain(m.read_u32(72).unwrap(),0x100,1.0),None);
        a.capture_retail_source_gain(b,0x100,0.25,1.0);
        assert_eq!(a.retail_effective_gain(b,0x100,0.5),Some(0.125));
        a.capture_retail_source_gain(b,0x100,f32::NAN,1.0);
        assert_eq!(a.retail_effective_gain(b,0x100,1.0),None);
        a.capture_retail_source_gain(b,0x100,1.0,1.0);
        a.buffer(&mut m,2,&[b]).unwrap();
        assert!(!a.retail_source_gain.contains_key(&b));
    }

    #[test]
    fn movie_audio_clock_excludes_preexisting_and_queued_frames(){
        assert_eq!(AudioState::played_host_frames(1024,4096,512),0);
        assert_eq!(AudioState::played_host_frames(2048,4096,512),512);
        assert_eq!(AudioState::played_host_frames(2048,0,512),1536);
        assert_eq!(AudioState::played_host_frames(2048,1,512),1535);
        assert_eq!(AudioState::played_host_frames(0,4096,512),0);
        let mut m=Mem::new();let mut a=AudioState::default();
        a.create_device(&mut m,64).unwrap();let dev=m.read_u32(64).unwrap();
        let f=Format{channels:1,rate:48000,bits:16};
        m.write_bytes(100,&f.bytes()).unwrap();words(&mut m,128,&[20,0,4096,0,100]).unwrap();
        a.device(&mut m,3,&[dev,128,68,0]).unwrap();let b=m.read_u32(68).unwrap();
        a.mixed_host_frames=512;a.buffer(&mut m,12,&[b,0,0,1]).unwrap();
        a.mixed_host_frames=1024;a.buffer(&mut m,12,&[b,0,0,1]).unwrap();
        assert_eq!(a.playback_starts.get(&b),Some(&512));
        a.buffer(&mut m,18,&[b]).unwrap();assert!(!a.playback_starts.contains_key(&b));
        a.buffer(&mut m,12,&[b,0,0,1]).unwrap();assert_eq!(a.playback_starts.get(&b),Some(&1024));
        a.buffer(&mut m,2,&[b]).unwrap();assert!(!a.playback_starts.contains_key(&b));
    }

    #[test]
    fn directsound_stopped_write_cursor_matches_lock_origin(){
        let mut m=Mem::new();let mut a=AudioState::default();
        assert_eq!(a.create_device(&mut m,64).unwrap(),OK);
        let dev=m.read_u32(64).unwrap();
        let f=Format{channels:1,rate:48000,bits:16};
        m.write_bytes(100,&f.bytes()).unwrap();
        words(&mut m,128,&[20,0,4096,0,100]).unwrap();
        assert_eq!(a.device(&mut m,3,&[dev,128,68,0]).unwrap(),OK);
        let b=m.read_u32(68).unwrap();
        let base=a.buffers[&b].storage;
        assert_eq!(a.buffer(&mut m,13,&[b,100]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,4,&[b,76,80]).unwrap(),OK);
        assert_eq!(m.read_u32(76).unwrap(),100);
        assert_eq!(m.read_u32(80).unwrap(),100);
        assert_eq!(a.buffer(&mut m,11,&[b,0,2,200,204,0,0,1]).unwrap(),OK);
        assert_eq!(m.read_u32(200).unwrap(),base+100);
        assert_eq!(a.buffer(&mut m,19,&[b,base+100,0,0,0]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,12,&[b,0,0,1]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,4,&[b,76,80]).unwrap(),OK);
        assert_eq!(m.read_u32(80).unwrap(),2020);
        assert_eq!(a.buffer(&mut m,11,&[b,0,2,200,204,0,0,1]).unwrap(),OK);
        assert_eq!(m.read_u32(200).unwrap(),base+2020);
    }

    #[test]
    fn directsound_pcm_lock_duplicate_play_mix_and_release(){
        let mut m=Mem::new();let mut a=AudioState::default();
        assert_eq!(a.create(&mut m,&[0,64,0],false).unwrap(),0x8000_4005);
        assert_eq!(a.create_device(&mut m,64).unwrap(),OK);
        let dev=m.read_u32(64).unwrap();
        let table=m.read_u32(dev).unwrap();
        assert_eq!(m.read_u32(table+12).unwrap(),dsound_method_provider_address(3));
        let f=Format{channels:1,rate:48000,bits:16};
        m.write_bytes(100,&f.bytes()).unwrap();
        words(&mut m,128,&[20,CTRL_VOLUME|CTRL_PAN|CTRL_FREQ,8,0,100]).unwrap();
        assert_eq!(a.device(&mut m,3,&[dev,128,68,0]).unwrap(),OK);
        let b=m.read_u32(68).unwrap();
        assert_eq!(a.buffer(&mut m,11,&[b,6,4,200,204,208,212,0]).unwrap(),OK);
        let parts:[u32;4]=[200,204,208,212].map(|p|m.read_u32(p).unwrap());
        assert_eq!((parts[1],parts[3]),(2,2));
        m.write_bytes(parts[0],&1000i16.to_le_bytes()).unwrap();
        m.write_bytes(parts[2],&2000i16.to_le_bytes()).unwrap();
        assert_eq!(a.buffer(&mut m,19,&[b,parts[0],parts[1],parts[2],parts[3]]).unwrap(),OK);
        assert_eq!(a.device(&mut m,5,&[dev,b,72]).unwrap(),OK);
        let duplicate=m.read_u32(72).unwrap();
        assert_eq!(a.buffer(&mut m,16,&[b,10000]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,12,&[b,0,0,1]).unwrap(),OK);
        assert_eq!(a.mix(1),vec![0,2000]);
        assert_eq!(a.buffer(&mut m,9,&[b,76]).unwrap(),OK);
        assert_eq!(m.read_u32(76).unwrap(),5);
        assert_eq!(a.buffer(&mut m,18,&[b]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,2,&[b]).unwrap(),0);
        assert_eq!(a.buffer(&mut m,15,&[duplicate,0]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,16,&[duplicate,0]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,17,&[duplicate,24000]).unwrap(),OK);
        assert_eq!(a.buffer(&mut m,12,&[duplicate,0,0,0]).unwrap(),OK);
        assert_eq!(a.mix(2),vec![2000,2000,1000,1000]);
        a.mix(8);
        assert_eq!(a.buffer(&mut m,9,&[duplicate,76]).unwrap(),OK);
        assert_eq!(m.read_u32(76).unwrap(),0);
        assert_eq!(a.device(&mut m,2,&[dev]).unwrap(),0);
        assert_eq!(a.buffer(&mut m,2,&[duplicate]).unwrap(),0);
        assert!(m.alloc.is_empty());
    }
    #[test]
    fn directsound_unlock_commits_only_written_bytes_in_both_wrapped_regions(){
        let mut m=Mem::new();let mut a=AudioState::default();
        assert_eq!(a.create_device(&mut m,64).unwrap(),OK);
        let dev=m.read_u32(64).unwrap();
        let f=Format{channels:1,rate:48000,bits:16};
        m.write_bytes(100,&f.bytes()).unwrap();
        words(&mut m,128,&[20,CTRL_VOLUME,12,0,100]).unwrap();
        assert_eq!(a.device(&mut m,3,&[dev,128,68,0]).unwrap(),OK);
        let b=m.read_u32(68).unwrap();
        let storage=a.buffers[&b].storage;
        assert_eq!(a.device(&mut m,5,&[dev,b,72]).unwrap(),OK);
        let duplicate=m.read_u32(72).unwrap();
        assert_eq!(a.buffer(&mut m,11,&[b,8,8,200,204,208,212,0]).unwrap(),OK);
        let parts=[200,204,208,212].map(|p|m.read_u32(p).unwrap());
        assert_eq!(parts,[storage+8,4,storage,4]);
        m.write_bytes(parts[0],&[0x11,0x22,0x33,0x44]).unwrap();
        m.write_bytes(parts[2],&[0x55,0x66,0x77,0x88]).unwrap();
        assert_eq!(a.buffer(&mut m,19,&[b,parts[0],5,parts[2],2]).unwrap(),INVALID);
        assert_eq!(a.buffer(&mut m,19,&[b,parts[0],2,parts[2]+1,2]).unwrap(),INVALID);
        assert_eq!(a.data[&storage].bytes,vec![0;12]);
        assert!(a.buffers[&b].lock.is_some());
        assert_eq!(a.buffer(&mut m,11,&[duplicate,0,2,200,204,208,212,0]).unwrap(),INVALID_CALL);
        assert_eq!(a.buffer(&mut m,19,&[b,parts[0],2,parts[2],2]).unwrap(),OK);
        assert_eq!(a.data[&storage].bytes,[0x55,0x66,0,0,0,0,0,0,0x11,0x22,0,0]);
        assert_eq!(a.buffer(&mut m,12,&[duplicate,0,0,0]).unwrap(),OK);
        let sample=i16::from_le_bytes([0x55,0x66]);
        assert_eq!(a.mix(1),vec![sample,sample]);
        assert_eq!(a.buffer(&mut m,11,&[duplicate,0,4,200,204,0,0,0]).unwrap(),OK);
        let ptr=m.read_u32(200).unwrap();
        assert_eq!(a.buffer(&mut m,19,&[duplicate,ptr,0,0,0]).unwrap(),OK);
        assert!(a.buffers[&duplicate].lock.is_none());
        assert_eq!(a.data[&storage].bytes,[0x55,0x66,0,0,0,0,0,0,0x11,0x22,0,0]);
    }

    #[test]
    fn directsound_focus_mutes_normal_buffers_without_resetting_cursors(){
        let mut a=AudioState::default();
        let format=Format{channels:1,rate:48000,bits:16};
        let samples=[1000i16,2000,3000,4000];
        for (storage,flags) in [(1,0),(2,GLOBAL_FOCUS),(3,STICKY_FOCUS)] {
            a.data.insert(storage,Data{bytes:samples.into_iter().flat_map(i16::to_le_bytes).collect(),refs:1});
            a.buffers.insert(storage+10,Buffer{refs:1,owner:0,flags,format,storage,frequency:48000,
                volume:0,pan:0,cursor:0.0,playing:true,looping:true,lock:None});
        }
        assert_eq!(a.mix(1),vec![3000,3000]);
        a.set_window_focus(false);
        assert_eq!(a.mix(1),vec![4000,4000]); // both background-capable sounds
        assert_eq!(a.buffers[&11].cursor,2.0);
        assert!(a.buffers[&11].playing);
        a.set_window_focus(true);
        assert_eq!(a.mix(1),vec![9000,9000]); // normal resumes at current sample
        a.buffers.get_mut(&11).unwrap().looping=false;
        a.set_window_focus(false);
        assert_eq!(a.mix(1),vec![8000,8000]);
        assert!(!a.buffers[&11].playing); // muted one-shot expires normally
        a.set_window_focus(true);
        assert_eq!(a.mix(1),vec![2000,2000]); // no stale one-shot on refocus
    }

    #[test]
    fn directsound_output_failure_retires_all_playback_epochs(){
        let mut a=AudioState::default();
        let format=Format{channels:1,rate:48000,bits:16};
        a.data.insert(1,Data{bytes:vec![0,0],refs:1});
        a.buffers.insert(2,Buffer{refs:1,owner:0,flags:0,format,storage:1,
            frequency:48000,volume:0,pan:0,cursor:0.0,playing:true,looping:true,lock:None});
        a.playback_starts.insert(2,42);
        a.fail_output();
        assert!(!a.buffers[&2].playing);
        assert!(a.playback_starts.is_empty());
        assert_eq!(a.data[&1].bytes,vec![0,0]);
    }

    #[test]
    fn directsound_natural_completion_retires_only_finished_playback_epochs(){
        let mut a=AudioState::default();
        let format=Format{channels:1,rate:48000,bits:16};
        a.data.insert(1,Data{bytes:vec![0,0],refs:2});
        for (handle,looping) in [(2,false),(3,true)] {
            a.buffers.insert(handle,Buffer{refs:1,owner:0,flags:0,format,storage:1,
                frequency:48000,volume:0,pan:0,cursor:0.0,playing:true,looping,lock:None});
            a.playback_starts.insert(handle,42);
        }
        assert_eq!(a.mix(1),vec![0,0]);
        assert!(!a.buffers[&2].playing);
        assert!(!a.playback_starts.contains_key(&2));
        assert_eq!(a.playback_starts.get(&3),Some(&42));
    }

    #[test]
    fn directsound_host_gain_precedes_mix_saturation(){
        let mut a=AudioState::default();
        let f=Format{channels:1,rate:48000,bits:16};
        let bytes=[30000i16.to_le_bytes(),(-30000i16).to_le_bytes()].concat();
        a.data.insert(1,Data{bytes,refs:2});
        for handle in [2,3] {
            a.buffers.insert(handle,Buffer{refs:1,owner:0,flags:0,format:f,storage:1,frequency:48000,
                volume:0,pan:0,cursor:0.0,playing:true,looping:true,lock:None});
        }
        assert_eq!(a.mix_with_gain(2,0.5),vec![30000,30000,-30000,-30000]);
        assert_eq!(a.mix(2),vec![32767,32767,-32768,-32768]);
        assert_eq!(a.mix_with_gain(2,0.0),vec![0,0,0,0]);
    }
    #[test]
    fn directsound_fractional_rate_interpolates_stereo_and_loop_boundary(){
        let mut a=AudioState::default();
        let format=Format{channels:2,rate:24000,bits:8};
        a.data.insert(1,Data{bytes:vec![128,160,192,96],refs:1});
        a.buffers.insert(2,Buffer{refs:1,owner:0,flags:0,format,storage:1,
            frequency:24000,volume:0,pan:0,cursor:0.0,playing:true,looping:true,lock:None});
        assert_eq!(a.mix(4),vec![0,8192,8192,0,16384,-8192,8192,0]);
        assert_eq!(a.buffers[&2].cursor,0.0);
        let b=a.buffers.get_mut(&2).unwrap();
        b.looping=false;
        assert_eq!(a.mix(5),vec![0,8192,8192,0,16384,-8192,16384,-8192,0,0]);
        assert!(!a.buffers[&2].playing);
        assert_eq!(a.buffers[&2].cursor,0.0);
    }

    #[test]
    fn directsound_pcm_8bit_stereo_and_format_validation(){
        let mut m=Mem::new();
        let f=Format{channels:2,rate:22050,bits:8};
        m.write_bytes(100,&f.bytes()).unwrap();
        assert_eq!(Format::read(&m,100).unwrap(),Some(f));
        m.write_u32(108,0).unwrap();
        assert_eq!(Format::read(&m,100).unwrap(),None);
        let mut a=AudioState::default();
        a.data.insert(1,Data{bytes:vec![0,255],refs:1});
        a.buffers.insert(2,Buffer{refs:1,owner:0,flags:0,format:f,storage:1,frequency:48000,
            volume:0,pan:0,cursor:0.0,playing:true,looping:false,lock:None});
        assert_eq!(a.mix(1),vec![-32768,32512]);
    }

    #[test]
    fn queued_one_shot_stays_busy_until_last_submitted_frame(){
        let mut m=Mem::new();let mut a=AudioState::default();
        assert_eq!(a.create_device(&mut m,64).unwrap(),OK);
        let dev=m.read_u32(64).unwrap();
        let f=Format{channels:1,rate:48000,bits:16};
        m.write_bytes(100,&f.bytes()).unwrap();words(&mut m,128,&[20,0,4,0,100]).unwrap();
        assert_eq!(a.device(&mut m,3,&[dev,128,68,0]).unwrap(),OK);
        let b=m.read_u32(68).unwrap();
        a.mixed_host_frames=100;
        a.buffer(&mut m,12,&[b,0,0,0]).unwrap();
        a.mix_with_gain_impl(4,1.0,Some(100));
        a.mixed_host_frames=104;
        assert!(!a.buffers[&b].playing);
        assert_eq!(a.queued_one_shot_ends.get(&b),Some(&102));
        a.retire_queued_tails(AudioState::played_host_frames(104,12,0));
        a.buffer(&mut m,9,&[b,80]).unwrap();assert_eq!(m.read_u32(80).unwrap(),1);
        a.buffer(&mut m,12,&[b,0,0,0]).unwrap();
        assert!(!a.buffers[&b].playing);
        assert_eq!(a.playback_starts.get(&b),Some(&100));
        a.retire_queued_tails(AudioState::played_host_frames(104,8,0));
        a.buffer(&mut m,9,&[b,80]).unwrap();assert_eq!(m.read_u32(80).unwrap(),0);
        assert!(!a.playback_starts.contains_key(&b));
        a.buffer(&mut m,12,&[b,0,0,0]).unwrap();
        a.mix_with_gain_impl(4,1.0,Some(104));
        a.buffer(&mut m,13,&[b,0]).unwrap();
        assert!(!a.queued_one_shot_ends.contains_key(&b));
        assert!(a.buffers[&b].playing);
        a.buffer(&mut m,12,&[b,0,0,0]).unwrap();
        a.mix_with_gain_impl(4,1.0,Some(108));
        a.buffer(&mut m,18,&[b]).unwrap();
        assert!(!a.queued_one_shot_ends.contains_key(&b));
        a.buffer(&mut m,12,&[b,0,0,0]).unwrap();
        a.mix_with_gain_impl(4,1.0,Some(112));
        a.buffer(&mut m,2,&[b]).unwrap();
        assert!(!a.queued_one_shot_ends.contains_key(&b));
    }
