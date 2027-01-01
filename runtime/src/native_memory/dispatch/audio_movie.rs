#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    #[cfg(feature="interactive")]
    pub(crate) fn install_sound_source_gain(&mut self)->Result<(),String>{
        let mut thunks=[0;2];
        for (i,name) in ["RetailCaptureSourceGain","RetailResumeSourceGain"].into_iter().enumerate(){
            let identity=crate::dispatch::ImportIdentity::new("recoil.internal",
                crate::compat::ImportSymbol::Name(name.into()));
            let id=self.next_dynamic_id;
            if id>=0x8000_0000{return Err("retail source gain provider ID exhausted".into());}
            self.next_dynamic_id+=1;
            let code=self.bind(id,identity,bridge_address())?;
            thunks[i]=self.memory.map_thunks(&code)?;
        }
        self.memory.install_sound_resume_gain(thunks[0],thunks[1])
    }
    fn retail_voice_buffer(&self,voice:u32)->Option<u32>{
        if voice==0||self.memory.read_u32(0x0056b2ac).ok()?!=0{return None;}
        self.memory.read_u32(voice.checked_add(8)?).ok().filter(|&p|p!=0)
    }
    fn retail_resume_source_gain(&self,voice:u32)->Option<u32>{
        let buffer=self.retail_voice_buffer(voice)?;
        let slider_ptr=self.memory.read_u32(0x0056b3c4).ok()?;
        let slider=f32::from_bits(self.memory.read_u32(slider_ptr).ok()?);
        self.crt.audio.retail_effective_gain(buffer,voice,slider).map(f32::to_bits)
    }
    #[cfg(feature="interactive")]
    pub(crate) fn install_retail_warnings(&mut self)->Result<(),String>{
        let identity=crate::dispatch::ImportIdentity::new("recoil.internal",crate::compat::ImportSymbol::Name("RetailWarning".into()));
        let id=self.next_dynamic_id;
        if id>=0x8000_0000{return Err("retail warning provider ID exhausted".into());}
        self.next_dynamic_id+=1;
        let code=self.bind(id,identity,bridge_address())?;
        let provider=self.memory.map_thunks(&code)?;
        self.memory.install_retail_warning_thunk(provider)
    }
    #[cfg(feature="interactive")]
    pub(crate) fn install_movie_audio_clock(&mut self)->Result<(),String>{
        let identity=crate::dispatch::ImportIdentity::new("recoil.internal",
            crate::compat::ImportSymbol::Name("MovieAudioClock".into()));
        let id=self.next_dynamic_id;
        if id>=0x8000_0000{return Err("movie clock provider ID exhausted".into());}
        self.next_dynamic_id+=1;
        let code=self.bind(id,identity,bridge_address())?;
        let provider=self.memory.map_thunks(&code)?;
        self.memory.install_movie_audio_clock_thunk(provider)
    }
    // Consumed host frames determine video time while the actual PCM
    // stream has audio left; after PCM ends retain elapsed-time fallback.
    fn movie_audio_frame(played:u64,audio_len:u32,audio_rate:u32,audio_scale:u32,
        video_rate:u32,video_scale:u32,previous:u32)->Option<u32>{
        if audio_len==0||audio_rate==0||audio_scale==0||video_rate==0||video_scale==0{return None;}
        let time=u128::from(played);
        if time*u128::from(audio_rate)>=48000*u128::from(audio_len)*u128::from(audio_scale){return None;}
        let frame=time*u128::from(video_rate)/(48000*u128::from(video_scale));
        let frame=u32::try_from(frame).ok().filter(|&f|f<=i32::MAX as u32)?;
        Some(if previous<=i32::MAX as u32{frame.max(previous)}else{frame})
    }
    #[cfg(feature="interactive")]
    fn native_movie_audio_frame(&mut self,controller:u32,wall:u32,previous:u32)->u32{
        let read=|offset:u32|controller.checked_add(offset).and_then(|p|self.memory.read_u32(p).ok());
        let audio=(||{
            if self.memory.read_u32(0x0056b2ac).ok()?!=0||read(0x130)?!=1{return None;}
            let sound=read(0x1d0)?;
            if sound==0{return None;}
            let buffer=self.memory.read_u32(sound.checked_add(0x4c)?).ok()?;
            let played=self.crt.audio.movie_played_frames(buffer)?;
            Self::movie_audio_frame(played,read(0x158)?,read(0x150)?,read(0x14c)?,
                read(0x68)?,read(0x64)?,u32::MAX)
        })();
        MovieSync::select(&mut self.movie_sync,controller,wall,previous,audio)
    }
}
