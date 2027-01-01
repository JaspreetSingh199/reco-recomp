
pub const DSOUND_METHOD_COUNT:usize=11;
pub const DSBUFFER_METHOD_COUNT:usize=21;
pub const DSOUND_ARGS:[usize;11]=[3,1,1,4,2,3,3,1,2,2,2];
pub const DSBUFFER_ARGS:[usize;21]=[3,1,1,2,3,4,2,2,2,2,3,8,4,2,2,2,2,2,1,5,1];
pub fn dsound_method_provider_address(i:usize)->u32{0x7ffe_0d00+i as u32*4}
pub fn dsbuffer_method_provider_address(i:usize)->u32{0x7ffe_0d40+i as u32*4}

const OK:u32=0;
const INVALID:u32=0x8007_0057;
const UNSUPPORTED:u32=0x8000_4001;
const NO_INTERFACE:u32=0x8000_4002;
const NO_AGGREGATION:u32=0x8004_0110;
const NO_DRIVER:u32=0x8878_0078;
const BAD_FORMAT:u32=0x8878_0064;
const INVALID_CALL:u32=0x8878_0032;
const CONTROL_UNAVAILABLE:u32=0x8878_001e;
const ALLOCATED:u32=0x8878_000a;
const OUT_OF_MEMORY:u32=0x8007_000e;
const PRIMARY:u32=1;
const CTRL_FREQ:u32=0x20;
const CTRL_PAN:u32=0x40;
const CTRL_VOLUME:u32=0x80;
const STICKY_FOCUS:u32=0x4000;
const GLOBAL_FOCUS:u32=0x8000;
const RATE:u32=48000;
const CHUNK:usize=512;
const UNKNOWN:[u8;16]=[0,0,0,0,0,0,0,0,0xc0,0,0,0,0,0,0,0x46];
const DSOUND:[u8;16]=[0x83,0xfa,0x9a,0x27,0x81,0x49,0xce,0x11,0xa5,0x21,0,0x20,0xaf,0x0b,0xe5,0x60];
const DSBUFFER:[u8;16]=[0x85,0xfa,0x9a,0x27,0x81,0x49,0xce,0x11,0xa5,0x21,0,0x20,0xaf,0x0b,0xe5,0x60];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Format{channels:u16,rate:u32,bits:u16}
impl Format{
    fn align(self)->usize{usize::from(self.channels)*usize::from(self.bits/8)}
    fn read(io:&dyn GuestIo,p:u32)->Result<Option<Self>,String>{
        if p==0{return Ok(None);}
        let b=io.read_bytes(p,16)?;
        let w=|i:usize|u16::from_le_bytes([b[i],b[i+1]]);
        let d=|i:usize|u32::from_le_bytes(b[i..i+4].try_into().unwrap());
        let f=Self{channels:w(2),rate:d(4),bits:w(14)};
        if w(0)!=1 || !matches!(f.channels,1|2) || !matches!(f.bits,8|16) ||
            !(100..=200000).contains(&f.rate) || usize::from(w(12))!=f.align() ||
            d(8)!=f.rate*f.align() as u32{return Ok(None);}
        Ok(Some(f))
    }
    fn bytes(self)->[u8;18]{
        let mut b=[0;18];
        b[0..2].copy_from_slice(&1u16.to_le_bytes());
        b[2..4].copy_from_slice(&self.channels.to_le_bytes());
        b[4..8].copy_from_slice(&self.rate.to_le_bytes());
        b[8..12].copy_from_slice(&(self.rate*self.align() as u32).to_le_bytes());
        b[12..14].copy_from_slice(&(self.align() as u16).to_le_bytes());
        b[14..16].copy_from_slice(&self.bits.to_le_bytes());
        b
    }
}
#[derive(Default)]
struct Device{refs:u32,children:u32,level:u32,speaker:u32}
struct Data{bytes:Vec<u8>,refs:u32}
#[derive(Clone)]
struct Buffer{
    refs:u32,owner:u32,flags:u32,format:Format,storage:u32,
    frequency:u32,volume:i32,pan:i32,cursor:f64,playing:bool,looping:bool,
    lock:Option<[u32;4]>,
}
#[derive(Default)]
pub struct AudioState{
    cd:cd_audio::CdAudio,
    devices:BTreeMap<u32,Device>,
    buffers:BTreeMap<u32,Buffer>,
    data:BTreeMap<u32,Data>,
    window_unfocused:bool,
    // Absolute host-frame positions; the SDL queue is ahead of playback.
    mixed_host_frames:u64,
    playback_starts:BTreeMap<u32,u64>,
    queued_one_shot_ends:BTreeMap<u32,u64>,
    // Retail voice pointer plus the original linear operands, scoped to the
    // lifetime of the actual DirectSound buffer (never copied to duplicates).
    retail_source_gain:BTreeMap<u32,(u32,f32,f32)>,
    #[cfg(feature="interactive")]
    host:u32,
    #[cfg(feature="interactive")]
    host_gain:Option<f32>,
}
#[cfg(feature="interactive")]
extern "C"{
    fn recoil_audio_open()->u32;
    fn recoil_audio_close(device:u32);
    fn recoil_audio_queued(device:u32)->u32;
    fn recoil_audio_queue(device:u32,samples:*const i16,bytes:u32)->i32;
}
impl Drop for AudioState{
    fn drop(&mut self){
        #[cfg(feature="interactive")]
        if self.host!=0{unsafe{recoil_audio_close(self.host)};}
    }
}
fn object(io:&mut dyn GuestIo,n:usize,provider:fn(usize)->u32)->Result<u32,String>{
    let p=io.allocate((4+n*4) as u32)?;
    let result=(||{
        io.write_u32(p,p+4)?;
        for i in 0..n{io.write_provider_pointer(p+4+i as u32*4,provider(i))?;}
        Ok::<_,String>(())
    })();
    if let Err(e)=result{let _=io.free(p);return Err(e);}
    Ok(p)
}
fn write_opt(io:&mut dyn GuestIo,p:u32,v:u32)->Result<(),String>{
    if p!=0{io.write_u32(p,v)?;} Ok(())
}
fn words(io:&mut dyn GuestIo,p:u32,values:&[u32])->Result<(),String>{
    let bytes:Vec<u8>=values.iter().flat_map(|v|v.to_le_bytes()).collect();
    io.write_bytes(p,&bytes)
}
fn query(io:&mut dyn GuestIo,object:u32,a:&[u32],iid:&[u8;16])->Result<u32,String>{
    if a[1]==0||a[2]==0{return Ok(INVALID);}
    io.write_u32(a[2],0)?;
    let id=io.read_bytes(a[1],16)?;
    if id.as_slice()!=iid && id.as_slice()!=UNKNOWN{return Ok(NO_INTERFACE);}
    io.write_u32(a[2],object)?;
    Ok(OK)
}
impl AudioState{
    pub(super) fn cd_aux(&mut self,io:&mut dyn GuestIo,method:u8,a:&[u32],enabled:bool)->Result<u32,String>{self.cd.aux(io,method,a,enabled)}
    pub(super) fn mci(&mut self,io:&mut dyn GuestIo,a:&[u32],enabled:bool)->Result<u32,String>{
        if a[0]==0&&a[1]==0x803{
            if !enabled||!self.cd.available(){return Ok(306);}
            #[cfg(feature="interactive")]
            {if self.host==0{self.host=unsafe{recoil_audio_open()};}if self.host==0{return Ok(306);}}
            #[cfg(not(feature="interactive"))]
            {return Ok(306);}
        }
        self.cd.command(io,a)
    }
    pub(crate) fn capture_retail_source_gain(&mut self,buffer:u32,voice:u32,base:f32,factor:f32){
        self.retail_source_gain.remove(&buffer);
        if self.buffers.contains_key(&buffer)&&voice!=0&&base.is_finite()&&factor.is_finite()&&base>=0.0&&factor>=0.0 {
            self.retail_source_gain.insert(buffer,(voice,base,factor));
        }
    }
    pub(crate) fn retail_effective_gain(&self,buffer:u32,voice:u32,slider:f32)->Option<f32>{
        if !self.buffers.contains_key(&buffer)||!slider.is_finite()||slider<0.0{return None;}
        let &(owner,base,factor)=self.retail_source_gain.get(&buffer)?;
        if owner!=voice{return None;}
        // Keep the actual pre-slider gain, including when slider was zero.
        // One final f32 conversion matches the original helper input domain.
        Some((f64::from(base)*f64::from(factor)*f64::from(slider)).min(1.0) as f32)
    }
    pub(crate) fn cd_notifications(&mut self)->Vec<(u32,u32,u32)>{self.cd.notifications()}
    pub(super) fn create(&mut self,io:&mut dyn GuestIo,a:&[u32],enabled:bool)->Result<u32,String>{
        if a[1]==0{return Ok(INVALID);}
        io.write_u32(a[1],0)?;
        if a[2]!=0{return Ok(NO_AGGREGATION);}
        if !enabled{return Ok(0x8000_4005);}
        if a[0]!=0 && io.read_bytes(a[0],16)?.iter().any(|&byte|byte!=0){return Ok(NO_DRIVER);} // default device only
        #[cfg(feature="interactive")]
        {
            if self.host==0{self.host=unsafe{recoil_audio_open()};}
            if self.host==0{return Ok(NO_DRIVER);}
            self.create_device(io,a[1])
        }
        #[cfg(not(feature="interactive"))]
        {Ok(NO_DRIVER)}
    }
    fn create_device(&mut self,io:&mut dyn GuestIo,out:u32)->Result<u32,String>{
        if self.devices.len()>=16{return Ok(OUT_OF_MEMORY);}
        let p=object(io,DSOUND_METHOD_COUNT,dsound_method_provider_address)?;
        if let Err(e)=io.write_u32(out,p){let _=io.free(p);return Err(e);}
        self.devices.insert(p,Device{refs:1,children:0,level:1,speaker:4});
        Ok(OK)
    }
    pub(super) fn device(&mut self,io:&mut dyn GuestIo,index:u8,a:&[u32])->Result<u32,String>{
        let p=a[0];
        if self.devices.get(&p).is_none_or(|d|d.refs==0){return Ok(INVALID_CALL);}
        match index{
            0=>{let result=query(io,p,a,&DSOUND)?;if result==OK{self.devices.get_mut(&p).unwrap().refs+=1;}Ok(result)}
            1=>{let d=self.devices.get_mut(&p).unwrap();d.refs=d.refs.saturating_add(1);Ok(d.refs)}
            2=>{let d=self.devices.get_mut(&p).unwrap();d.refs-=1;let n=d.refs;
                if n==0&&d.children==0{self.devices.remove(&p);io.free(p)?;}Ok(n)}
            3=>self.create_buffer(io,p,a),
            4=>{
                if a[1]==0||io.read_u32(a[1])?<96{return Ok(INVALID);}
                let mut caps=[0u32;24];caps[0]=96;caps[1]=0x0000_0f0f|0x20;caps[2]=100;caps[3]=200000;caps[4]=1;
                words(io,a[1],&caps)?;Ok(OK)
            }
            5=>self.duplicate(io,p,a[1],a[2]),
            6=>{if !(1..=4).contains(&a[2]){return Ok(INVALID);}
                self.devices.get_mut(&p).unwrap().level=a[2];Ok(OK)}
            7=>Ok(OK), // software buffers do not require compaction
            8=>{if a[1]==0{return Ok(INVALID);}io.write_u32(a[1],self.devices[&p].speaker)?;Ok(OK)}
            9=>{self.devices.get_mut(&p).unwrap().speaker=a[1];Ok(OK)}
            10=>Ok(0x8878_0082), // already initialized
            _=>Ok(UNSUPPORTED),
        }
    }
    fn create_buffer(&mut self,io:&mut dyn GuestIo,owner:u32,a:&[u32])->Result<u32,String>{
        if a[2]==0||a[1]==0{return Ok(INVALID);}
        io.write_u32(a[2],0)?;
        if a[3]!=0{return Ok(NO_AGGREGATION);}
        let desc=a[1];
        if io.read_u32(desc)?<20{return Ok(INVALID);}
        let flags=io.read_u32(desc+4)?;
        let size=io.read_u32(desc+8)?;
        let fmt=io.read_u32(desc+16)?;
        // Hardware-only, 3D, notification and FX interfaces are not exposed.
        if flags & (4|0x10|0x100|0x200)!=0{return Ok(UNSUPPORTED);}
        if self.buffers.len()>=256{return Ok(OUT_OF_MEMORY);}
        let primary=flags&PRIMARY!=0;
        let format=if primary{
            if size!=0||fmt!=0{return Ok(INVALID);}
            if self.buffers.values().any(|b|b.owner==owner && b.flags&PRIMARY!=0){return Ok(ALLOCATED);}
            Format{channels:2,rate:44100,bits:16}
        }else{
            let Some(f)=Format::read(io,fmt)? else{return Ok(BAD_FORMAT);};
            if size==0||size>16*1024*1024||size as usize%f.align()!=0{return Ok(INVALID);}
            if self.data.values().map(|d|d.bytes.len()).sum::<usize>()+size as usize>64*1024*1024{return Ok(OUT_OF_MEMORY);}
            f
        };
        let storage=if primary{0}else{io.allocate(size)?};
        let bytes=vec![if format.bits==8{128}else{0};size as usize];
        if storage!=0{
            if let Err(e)=io.write_bytes(storage,&bytes){let _=io.free(storage);return Err(e);}
        }
        let p=match object(io,DSBUFFER_METHOD_COUNT,dsbuffer_method_provider_address){
            Ok(p)=>p,Err(e)=>{if storage!=0{let _=io.free(storage);}return Err(e);}
        };
        if let Err(e)=io.write_u32(a[2],p){let _=io.free(p);if storage!=0{let _=io.free(storage);}return Err(e);}
        if storage!=0{self.data.insert(storage,Data{bytes,refs:1});}
        self.devices.get_mut(&owner).unwrap().children+=1;
        self.buffers.insert(p,Buffer{refs:1,owner,flags,format,storage,frequency:format.rate,
            volume:0,pan:0,cursor:0.0,playing:false,looping:false,lock:None});
        if std::env::var_os("RECOIL_AUDIO_TRACE").is_some(){eprintln!("DSOUND_BUFFER id={p:#x} flags={flags:#x} bytes={size} format={format:?}");}
        Ok(OK)
    }
    fn duplicate(&mut self,io:&mut dyn GuestIo,owner:u32,source:u32,out:u32)->Result<u32,String>{
        if out==0{return Ok(INVALID);}
        io.write_u32(out,0)?;
        let Some(mut b)=self.buffers.get(&source).cloned() else{return Ok(INVALID);};
        if b.owner!=owner||b.storage==0{return Ok(INVALID_CALL);}
        if self.buffers.len()>=256{return Ok(OUT_OF_MEMORY);}
        let p=object(io,DSBUFFER_METHOD_COUNT,dsbuffer_method_provider_address)?;
        if let Err(e)=io.write_u32(out,p){let _=io.free(p);return Err(e);}
        b.refs=1;b.playing=false;b.looping=false;b.cursor=0.0;b.lock=None;
        self.data.get_mut(&b.storage).unwrap().refs+=1;
        self.devices.get_mut(&owner).unwrap().children+=1;
        if std::env::var_os("RECOIL_WARNING_AUDIO_TRACE").is_some(){eprintln!("DSOUND_DUPLICATE source={source:#x} id={p:#x} storage={:#x} volume={}",b.storage,b.volume);}
        self.buffers.insert(p,b);Ok(OK)
    }
    pub(super) fn buffer(&mut self,io:&mut dyn GuestIo,index:u8,a:&[u32])->Result<u32,String>{
        let p=a[0];
        #[cfg(feature="interactive")]
        if self.host!=0 && matches!(index,4|9|12|13){
            let queued=unsafe{recoil_audio_queued(self.host)};
            self.retire_queued_tails(Self::played_host_frames(self.mixed_host_frames,queued,0));
        }
        let Some(b)=self.buffers.get_mut(&p) else{return Ok(INVALID_CALL);};
        let len=self.data.get(&b.storage).map_or(0,|d|d.bytes.len() as u32);
        match index{
            0=>{let r=query(io,p,a,&DSBUFFER)?;if r==OK{b.refs=b.refs.saturating_add(1);}Ok(r)}
            1=>{b.refs=b.refs.saturating_add(1);Ok(b.refs)}
            2=>{b.refs-=1;let refs=b.refs;if refs==0{
                let storage=b.storage;let owner=b.owner;self.buffers.remove(&p);self.playback_starts.remove(&p);self.queued_one_shot_ends.remove(&p);self.retail_source_gain.remove(&p);io.free(p)?;
                if let Some(data)=self.data.get_mut(&storage){data.refs-=1;if data.refs==0{self.data.remove(&storage);io.free(storage)?;}}
                let device=self.devices.get_mut(&owner).unwrap();device.children-=1;
                if device.children==0&&device.refs==0{self.devices.remove(&owner);io.free(owner)?;}
            }Ok(refs)}
            3=>{if a[1]==0||io.read_u32(a[1])?<20{return Ok(INVALID);}
                words(io,a[1],&[20,b.flags,len,0,0])?;Ok(OK)}
            4=>{
                if a[1]==0&&a[2]==0{return Ok(INVALID);}
                let pos=if len==0{0}else{(b.cursor as u32*b.format.align() as u32)%len};
                let lead=if b.playing {(b.frequency/50)*b.format.align() as u32}else{0};
                write_opt(io,a[1],pos)?;
                write_opt(io,a[2],if len==0{0}else{(pos+lead)%len})?;Ok(OK)
            }
            5=>{if a[1]==0&&a[3]==0{return Ok(INVALID);}
                write_opt(io,a[3],18)?;
                if a[1]!=0{if a[2]<16{return Ok(INVALID);}let bytes=b.format.bytes();io.write_bytes(a[1],&bytes[..(a[2] as usize).min(18)])?;}
                Ok(OK)}
            6|7|8=>{let (flag,value)=match index{6=>(CTRL_VOLUME,b.volume as u32),7=>(CTRL_PAN,b.pan as u32),_=>(CTRL_FREQ,b.frequency)};
                if b.flags&flag==0{return Ok(CONTROL_UNAVAILABLE);}
                if a[1]==0{return Ok(INVALID);}io.write_u32(a[1],value)?;Ok(OK)}
            9=>{if a[1]==0{return Ok(INVALID);}
                io.write_u32(a[1],if b.playing{1|if b.looping{4}else{0}}else if self.queued_one_shot_ends.contains_key(&p){1}else{0})?;Ok(OK)}
            10=>Ok(0x8878_0082),
            11=>self.lock_buffer(io,p,a),
            12=>{if a[3]&!1!=0{return Ok(UNSUPPORTED);}
                if b.storage==0 && a[3]&1==0{return Ok(INVALID_CALL);}
                if a[3]==0 && self.queued_one_shot_ends.contains_key(&p){return Ok(OK);}
                self.queued_one_shot_ends.remove(&p);
                b.looping=a[3]&1!=0;
                if b.cursor>=f64::from(len)/b.format.align() as f64{b.cursor=0.0;}
                if !b.playing {self.playback_starts.insert(p,self.mixed_host_frames);}
                b.playing=true;
                if std::env::var_os("RECOIL_WARNING_AUDIO_TRACE").is_some(){eprintln!("DSOUND_WARNING_PLAY id={p:#x} storage={:#x} bytes={len} volume={} pan={} cursor={} unfocused={} flags={:#x}",b.storage,b.volume,b.pan,b.cursor,self.window_unfocused,b.flags);}
                if std::env::var_os("RECOIL_AUDIO_TRACE").is_some(){eprintln!("DSOUND_PLAY id={p:#x} loop={} rate={}",b.looping,b.frequency);}
                Ok(OK)}
            13=>{if len==0||a[1]>=len||a[1] as usize%b.format.align()!=0{return Ok(INVALID);}
                if self.queued_one_shot_ends.remove(&p).is_some(){b.playing=true;}
                b.cursor=f64::from(a[1])/b.format.align() as f64;Ok(OK)}
            14=>{if b.flags&PRIMARY==0{return Ok(INVALID_CALL);}
                let Some(f)=Format::read(io,a[1])? else{return Ok(BAD_FORMAT);};
                b.format=f;b.frequency=f.rate;Ok(OK)}
            15=>{if b.flags&CTRL_VOLUME==0{return Ok(CONTROL_UNAVAILABLE);}
                let value=a[1] as i32;if !(-10000..=0).contains(&value){return Ok(INVALID);}b.volume=value;if std::env::var_os("RECOIL_WARNING_AUDIO_TRACE").is_some(){eprintln!("DSOUND_VOLUME id={p:#x} db={value}");}Ok(OK)}
            16=>{if b.flags&CTRL_PAN==0{return Ok(CONTROL_UNAVAILABLE);}
                let value=a[1] as i32;if !(-10000..=10000).contains(&value){return Ok(INVALID);}b.pan=value;Ok(OK)}
            17=>{if b.flags&CTRL_FREQ==0{return Ok(CONTROL_UNAVAILABLE);}
                if a[1]!=0 && !(100..=200000).contains(&a[1]){return Ok(INVALID);}
                b.frequency=if a[1]==0{b.format.rate}else{a[1]};Ok(OK)}
            18=>{b.playing=false;self.playback_starts.remove(&p);self.queued_one_shot_ends.remove(&p);if std::env::var_os("RECOIL_AUDIO_TRACE").is_some(){eprintln!("DSOUND_STOP id={p:#x}");}Ok(OK)}
            19=>self.unlock_buffer(io,p,a),
            20=>Ok(OK), // software storage is never lost
            _=>Ok(UNSUPPORTED),
        }
    }
    fn lock_buffer(&mut self,io:&mut dyn GuestIo,p:u32,a:&[u32])->Result<u32,String>{
        let b=&self.buffers[&p];let base=b.storage;
        if base==0{return Ok(UNSUPPORTED);}
        if self.buffers.values().any(|other|other.storage==base&&other.lock.is_some()){return Ok(INVALID_CALL);}
        let len=self.data[&base].bytes.len() as u32;
        if a[3]==0||a[4]==0||((a[5]==0)!=(a[6]==0))||a[7]&!3!=0{return Ok(INVALID);}
        let mut offset=a[1];let mut count=a[2];
        if a[7]&2!=0{offset=0;count=len;}
        else if a[7]&1!=0{let lead=if b.playing{b.frequency/50}else{0};offset=((b.cursor as u32+lead)*b.format.align() as u32)%len;}
        if offset>=len||count==0||count>len{return Ok(INVALID);}
        let first=count.min(len-offset);let second=count-first;
        if second!=0&&a[5]==0{return Ok(INVALID);}
        let parts=[base+offset,first,if second!=0{base}else{0},second];
        for (out,value) in a[3..7].iter().copied().zip(parts){write_opt(io,out,value)?;}
        self.buffers.get_mut(&p).unwrap().lock=Some(parts);Ok(OK)
    }
    fn unlock_buffer(&mut self,io:&mut dyn GuestIo,p:u32,a:&[u32])->Result<u32,String>{
        let b=&self.buffers[&p];
        let Some(parts)=b.lock else{return Ok(INVALID_CALL);};
        // Unlock reports the bytes actually written, which may be less
        // than the bytes reserved by Lock. Pointers must still identify
        // the two original regions, even for a zero-byte commit.
        if a[1]!=parts[0] || a[3]!=parts[2] || a[2]>parts[1] || a[4]>parts[3] {return Ok(INVALID);}
        let base=b.storage;
        // Read both reported ranges before changing the shared PCM snapshot.
        let first=if a[2]!=0 {io.read_bytes(parts[0],a[2] as usize)?}else{Vec::new()};
        let second=if a[4]!=0{io.read_bytes(parts[2],a[4] as usize)?}else{Vec::new()};
        let data=&mut self.data.get_mut(&base).unwrap().bytes;
        let off=(parts[0]-base) as usize;
        data[off..off+first.len()].copy_from_slice(&first);
        data[..second.len()].copy_from_slice(&second);
        self.buffers.get_mut(&p).unwrap().lock=None;Ok(OK)
    }

    #[cfg(test)]
    fn mix(&mut self,frames:usize)->Vec<i16>{self.mix_with_gain(frames,1.0)}
    #[cfg(test)]
    fn mix_with_gain(&mut self,frames:usize,host_gain:f32)->Vec<i16>{self.mix_with_gain_impl(frames,host_gain,None)}
    fn mix_with_gain_impl(&mut self,frames:usize,host_gain:f32,timeline:Option<u64>)->Vec<i16>{
        let mut mix=vec![0.0f32;frames*2];
        let data=&self.data;
        let unfocused=self.window_unfocused;
        let master:BTreeMap<_,_>=self.buffers.values().filter(|b|b.flags&PRIMARY!=0).map(|b|(b.owner,b.volume)).collect();
        for (&handle,b) in self.buffers.iter_mut(){
            if !b.playing||b.storage==0{continue;}
            let bytes=&data[&b.storage].bytes;
            let align=b.format.align();let count=bytes.len()/align;
            let gain=|db:i32|if db<=-10000{0.0}else{10.0f32.powf(db as f32/2000.0)};
            // SDL only exposes our window focus, not the focused application's
            // DirectSound/exclusive mode. Preserve sticky/global buffers and
            // mute normal ones without changing their playback progression.
            let audible=!unfocused || b.flags&(STICKY_FOCUS|GLOBAL_FOCUS)!=0;
            let volume=if audible {gain(b.volume)*gain(master.get(&b.owner).copied().unwrap_or(0))}else{0.0};
            let left=volume*gain(-b.pan.max(0));
            let right=volume*gain(b.pan.min(0));
            let step=f64::from(b.frequency)/f64::from(RATE);
            let mut mixed_frames=0u64;
            for frame in mix.chunks_exact_mut(2){
                if b.cursor>=count as f64{
                    if b.looping{b.cursor%=count as f64;}else{b.playing=false;b.cursor=0.0;break;}
                }
                // Interpolate fractional source frames instead of repeating or
                // dropping whole samples when the guest changes playback pitch.
                // A loop wraps its interpolation endpoint; a one-shot holds
                // the last sample for its fractional tail and then expires.
                let index=b.cursor as usize;
                let fraction=(b.cursor-index as f64) as f32;
                let next=if index+1<count {index+1}else if b.looping{0}else{index};
                let read=|index:usize,channel:usize| if b.format.bits==8{
                    (f32::from(bytes[index*align+channel])-128.0)*256.0
                }else{
                    let at=index*align+channel*2;
                    f32::from(i16::from_le_bytes([bytes[at],bytes[at+1]]))
                };
                let sample=|channel:usize| {
                    let first=read(index,channel);
                    if fraction==0.0 || next==index {first}
                    else {first+(read(next,channel)-first)*fraction}
                };
                frame[0]+=sample(0)*left;
                frame[1]+=sample(usize::from(b.format.channels-1))*right;
                b.cursor+=step;
                mixed_frames+=1;
            }
            if b.cursor>=count as f64{
                if b.looping{b.cursor%=count as f64;}else{b.playing=false;b.cursor=0.0;}
            }
            if !b.playing && mixed_frames!=0{
                if let Some(start)=timeline{self.queued_one_shot_ends.insert(handle,start.saturating_add(mixed_frames));}
            }
        }

        // A natural one-shot ends when the submitted PCM is consumed, not
        // when the mixer finishes producing it. Headless mixes retire immediately.
        self.playback_starts.retain(|handle,_|self.buffers.get(handle).is_some_and(|b|b.playing)||self.queued_one_shot_ends.contains_key(handle));
        self.cd.mix(&mut mix);
        // Apply the output gain to the floating-point bus before quantizing.
        // Reducing a clipped i16 bus cannot undo the lost dynamic range.
        mix.into_iter().map(|v|(v*host_gain).clamp(-32768.0,32767.0) as i16).collect()
    }
    // SDL's queued byte count includes PCM not yet heard. Subtract it
    // from the submitted host timeline before measuring this buffer's play
    // interval. Queue underrun freezes rather than advancing the movie.
    fn played_host_frames(submitted:u64,queued_bytes:u32,start:u64)->u64{
        submitted.saturating_sub(u64::from(queued_bytes).div_ceil(4)).saturating_sub(start)
    }
    #[cfg(any(feature="interactive",test))]
    fn retire_queued_tails(&mut self,played:u64){
        self.queued_one_shot_ends.retain(|handle,end|{
            if *end<=played{self.playback_starts.remove(handle);false}else{true}
        });
    }
    #[cfg(feature="interactive")]
    pub(crate) fn movie_played_frames(&self,buffer:u32)->Option<u64>{
        if self.host==0||!self.buffers.get(&buffer).is_some_and(|b|(b.playing||self.queued_one_shot_ends.contains_key(&buffer))&&b.storage!=0){return None;}
        let start=*self.playback_starts.get(&buffer)?;
        let queued=unsafe{recoil_audio_queued(self.host)};
        let played=Self::played_host_frames(self.mixed_host_frames,queued,0);
        if self.queued_one_shot_ends.get(&buffer).is_some_and(|end|played>=*end){return None;}
        Some(played.saturating_sub(start))
    }
    fn fail_output(&mut self){
        for b in self.buffers.values_mut(){b.playing=false;}
        self.playback_starts.clear();
        self.queued_one_shot_ends.clear();
        self.cd.fail();
    }
    pub(crate) fn set_window_focus(&mut self,focused:bool){self.window_unfocused=!focused;}
    #[cfg(feature="interactive")]
    pub(crate) fn set_host_volume(&mut self,percent:u32){self.host_gain=Some(percent.min(100) as f32/100.0);}
    #[cfg(feature="interactive")]
    pub(crate) fn pump(&mut self){
        if self.host==0{return;}
        let bytes=(CHUNK*4) as u32;
        // SDL owns copied samples, never the guest's memory or Rust state.
        for _ in 0..3{
            let queued=unsafe{recoil_audio_queued(self.host)};
            self.retire_queued_tails(Self::played_host_frames(self.mixed_host_frames,queued,0));
            if queued>=2*bytes{break;}
            let gain=*self.host_gain.get_or_insert_with(|| {
                std::env::var("RECOIL_AUDIO_VOLUME").ok()
                    .and_then(|value| value.parse::<u32>().ok())
                    .filter(|&value| value <= 100)
                    .unwrap_or(100) as f32 / 100.0
            });
            let pcm=self.mix_with_gain_impl(CHUNK,gain,Some(self.mixed_host_frames));
            if unsafe{recoil_audio_queue(self.host,pcm.as_ptr(),bytes)}<0{
                eprintln!("DSOUND_OUTPUT queue failed; audio disabled");
                unsafe{recoil_audio_close(self.host)};self.host=0;
                self.fail_output();
                break;
            }
            self.mixed_host_frames=self.mixed_host_frames.saturating_add(CHUNK as u64);
            self.cd.queued(queued.saturating_add(bytes));
        }
    }
}
pub(super) fn result(value:Result<u32,String>)->Result<ProviderReturn,DispatchError>{
    value.map(ProviderReturn::U32).map_err(DispatchError::GuestIo)
}

