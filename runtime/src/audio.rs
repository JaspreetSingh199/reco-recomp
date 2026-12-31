//! DirectSound 1 compatibility: checked guest PCM storage and a bounded host mixer.
//! No retail assets, guest pointers on SDL's thread, or fabricated CD devices.
use super::{GuestIo, DispatchError, ProviderReturn};
use std::collections::BTreeMap;
#[path="cd_audio.rs"] mod cd_audio;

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
        self.buffers.insert(p,b);Ok(OK)
    }
    pub(super) fn buffer(&mut self,io:&mut dyn GuestIo,index:u8,a:&[u32])->Result<u32,String>{
        let p=a[0];
        let Some(b)=self.buffers.get_mut(&p) else{return Ok(INVALID_CALL);};
        let len=self.data.get(&b.storage).map_or(0,|d|d.bytes.len() as u32);
        match index{
            0=>{let r=query(io,p,a,&DSBUFFER)?;if r==OK{b.refs=b.refs.saturating_add(1);}Ok(r)}
            1=>{b.refs=b.refs.saturating_add(1);Ok(b.refs)}
            2=>{b.refs-=1;let refs=b.refs;if refs==0{
                let storage=b.storage;let owner=b.owner;self.buffers.remove(&p);self.playback_starts.remove(&p);self.retail_source_gain.remove(&p);io.free(p)?;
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
                io.write_u32(a[1],if b.playing{1|if b.looping{4}else{0}}else{0})?;Ok(OK)}
            10=>Ok(0x8878_0082),
            11=>self.lock_buffer(io,p,a),
            12=>{if a[3]&!1!=0{return Ok(UNSUPPORTED);}
                if b.storage==0 && a[3]&1==0{return Ok(INVALID_CALL);}
                b.looping=a[3]&1!=0;
                if b.cursor>=f64::from(len)/b.format.align() as f64{b.cursor=0.0;}
                if !b.playing {self.playback_starts.insert(p,self.mixed_host_frames);}
                b.playing=true;
                if std::env::var_os("RECOIL_AUDIO_TRACE").is_some(){eprintln!("DSOUND_PLAY id={p:#x} loop={} rate={}",b.looping,b.frequency);}
                Ok(OK)}
            13=>{if len==0||a[1]>=len||a[1] as usize%b.format.align()!=0{return Ok(INVALID);}
                b.cursor=f64::from(a[1])/b.format.align() as f64;Ok(OK)}
            14=>{if b.flags&PRIMARY==0{return Ok(INVALID_CALL);}
                let Some(f)=Format::read(io,a[1])? else{return Ok(BAD_FORMAT);};
                b.format=f;b.frequency=f.rate;Ok(OK)}
            15=>{if b.flags&CTRL_VOLUME==0{return Ok(CONTROL_UNAVAILABLE);}
                let value=a[1] as i32;if !(-10000..=0).contains(&value){return Ok(INVALID);}b.volume=value;Ok(OK)}
            16=>{if b.flags&CTRL_PAN==0{return Ok(CONTROL_UNAVAILABLE);}
                let value=a[1] as i32;if !(-10000..=10000).contains(&value){return Ok(INVALID);}b.pan=value;Ok(OK)}
            17=>{if b.flags&CTRL_FREQ==0{return Ok(CONTROL_UNAVAILABLE);}
                if a[1]!=0 && !(100..=200000).contains(&a[1]){return Ok(INVALID);}
                b.frequency=if a[1]==0{b.format.rate}else{a[1]};Ok(OK)}
            18=>{b.playing=false;self.playback_starts.remove(&p);if std::env::var_os("RECOIL_AUDIO_TRACE").is_some(){eprintln!("DSOUND_STOP id={p:#x}");}Ok(OK)}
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
    fn mix_with_gain(&mut self,frames:usize,host_gain:f32)->Vec<i16>{
        let mut mix=vec![0.0f32;frames*2];
        let data=&self.data;
        let unfocused=self.window_unfocused;
        let master:BTreeMap<_,_>=self.buffers.values().filter(|b|b.flags&PRIMARY!=0).map(|b|(b.owner,b.volume)).collect();
        for b in self.buffers.values_mut(){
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
            }
            if b.cursor>=count as f64{
                if b.looping{b.cursor%=count as f64;}else{b.playing=false;b.cursor=0.0;}
            }
        }

        // Natural one-shot completion must retire its playback epoch just
        // like Stop and Release. Retain only active buffer clocks.
        self.playback_starts.retain(|handle,_|self.buffers.get(handle).is_some_and(|b|b.playing));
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
    #[cfg(feature="interactive")]
    pub(crate) fn movie_played_frames(&self,buffer:u32)->Option<u64>{
        if self.host==0||!self.buffers.get(&buffer).is_some_and(|b|b.playing&&b.storage!=0){return None;}
        let start=*self.playback_starts.get(&buffer)?;
        let queued=unsafe{recoil_audio_queued(self.host)};
        Some(Self::played_host_frames(self.mixed_host_frames,queued,start))
    }
    fn fail_output(&mut self){
        for b in self.buffers.values_mut(){b.playing=false;}
        self.playback_starts.clear();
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
            if queued>=2*bytes{break;}
            let gain=*self.host_gain.get_or_insert_with(|| {
                std::env::var("RECOIL_AUDIO_VOLUME").ok()
                    .and_then(|value| value.parse::<u32>().ok())
                    .filter(|&value| value <= 100)
                    .unwrap_or(100) as f32 / 100.0
            });
            let pcm=self.mix_with_gain(CHUNK,gain);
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

#[cfg(test)]
mod tests{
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
}
