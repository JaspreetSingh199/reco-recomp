//! File-backed CD audio for the original five-track mixed-mode disc.
//! Only explicitly supplied local PCM WAV files are opened.
use super::{GuestIo,RATE};
use std::{fs::File,io::{Read,Seek,SeekFrom},path::Path,time::{Duration,Instant},collections::VecDeque};
const SOURCE:u64=44100;
const SECTOR:u64=588;
const DATA_SECTORS:u64=216951;
const INVALID:u32=257;
const UNSUPPORTED:u32=274;
const RANGE:u32=282;
const UNAVAILABLE:u32=306;
const MISSING:u32=273;
struct Track{file:File,offset:u64,start:u64,end:u64}
impl Track{
    fn open(path:&Path,start:u64)->std::io::Result<Self>{
        let bad=||std::io::Error::new(std::io::ErrorKind::InvalidData,"invalid CD PCM WAV");
        let mut file=File::open(path)?;
        let mut head=[0;12];file.read_exact(&mut head)?;
        if &head[..4]!=b"RIFF"|| &head[8..]!=b"WAVE"{return Err(bad());}
        let limit=8+u64::from(u32::from_le_bytes(head[4..8].try_into().unwrap()));
        if limit>file.metadata()?.len(){return Err(bad());}
        let mut at=12;let mut format=false;let mut data=None;
        while at+8<=limit{
            file.seek(SeekFrom::Start(at))?;
            let mut chunk=[0;8];file.read_exact(&mut chunk)?;
            let len=u64::from(u32::from_le_bytes(chunk[4..].try_into().unwrap()));
            let offset=at+8;
            if offset+len>limit{return Err(bad());}
            if &chunk[..4]==b"fmt "{
                if len<16{return Err(bad());}
                let mut fmt=[0;16];file.read_exact(&mut fmt)?;
                format=fmt==[1,0,2,0,0x44,0xac,0,0,0x10,0xb1,2,0,4,0,16,0];
            }else if &chunk[..4]==b"data"{
                if data.is_some(){return Err(bad());}
                data=Some((offset,len));
            }
            at=offset+len+(len&1);
        }
        let (offset,len)=data.ok_or_else(bad)?;
        if !format||len==0||len%(4*SECTOR)!=0{return Err(bad());}
        Ok(Self{file,offset,start,end:start+len/4})
    }
}
struct Disc{tracks:Vec<Track>,end:u64,data:u64}
impl Disc{
    fn open(dir:&Path,data_sectors:u64)->std::io::Result<Self>{
        let mut tracks=Vec::new();let mut end=0;
        for n in 2..=5{
            let track=Track::open(&dir.join(format!("track{n}.wav")),end)?;
            end=track.end;tracks.push(track);
        }
        Ok(Self{tracks,end,data:data_sectors*SECTOR})
    }
    fn track(&self,n:u32)->Option<(u64,u64)>{
        if n==1{return Some((0,self.data));}
        let t=self.tracks.get(n.checked_sub(2)? as usize)?;
        Some((self.data+t.start,self.data+t.end))
    }
    fn total(&self)->u64{self.data+self.end}
    fn decode(&self,v:u32,format:u32)->Option<u64>{
        let (base,msf,end)=if format==10{
            let (s,e)=self.track(v&255)?;(s,v>>8,e)
        }else{(0,v,self.total())};
        let m=msf&255;let s=(msf>>8)&255;let f=(msf>>16)&255;
        if msf>>24!=0||s>=60||f>=75{return None;}
        let pos=base+(u64::from(m)*4500+u64::from(s)*75+u64::from(f))*SECTOR;
        (pos<=end).then_some(pos)
    }
    fn position(&self,pos:u64,format:u32)->u32{
        if format!=10{return msf(pos);}
        let n=(1..=5).find(|&n|self.track(n).is_some_and(|(_,e)|pos<e)).unwrap_or(5);
        n | (msf(pos-self.track(n).unwrap().0)<<8)
    }
}
fn msf(samples:u64)->u32{
    let f=samples/SECTOR;
    (f/4500) as u32 | (((f/75)%60) as u32)<<8 | ((f%75) as u32)<<16
}
pub(super) struct CdAudio{
    disc:Option<Disc>,id:u32,next:u32,format:u32,phase:u64,end:u64,playing:bool,
    volume:u32,notify:Option<(u32,u32)>,finished:Option<(u32,u32)>,
    deadline:Option<Instant>,messages:VecDeque<(u32,u32,u32)>,
}
impl Default for CdAudio{
    fn default()->Self{Self{disc:None,id:0,next:1,format:2,phase:0,end:0,playing:false,
        volume:u32::MAX,notify:None,finished:None,deadline:None,messages:VecDeque::new()}}
}
impl CdAudio{
    pub(super) fn available(&mut self)->bool{
        if self.disc.is_none(){
            if let Some(dir)=std::env::var_os("RECOIL_CD_AUDIO_DIR"){
                let sectors=std::env::var("RECOIL_CD_DATA_FRAMES").ok().and_then(|s|s.parse::<u64>().ok())
                    .filter(|&s|s<=255*4500).unwrap_or(DATA_SECTORS);
                self.disc=Disc::open(Path::new(&dir),sectors).ok();
            }
        }
        self.disc.is_some()
    }
    fn cancel(&mut self,status:u32){
        self.playing=false;self.deadline=None;
        if let Some((hwnd,id))=self.notify.take().or(self.finished.take()){
            self.messages.push_back((hwnd,status,id));
        }
        self.finished=None;
    }
    pub(super) fn fail(&mut self){self.cancel(8);}
    pub(super) fn queued(&mut self,bytes:u32){
        if self.finished.is_some()&&self.deadline.is_none(){
            self.deadline=Some(Instant::now()+Duration::from_secs_f64(f64::from(bytes)/f64::from(RATE*4)));
        }
    }
    pub(super) fn notifications(&mut self)->Vec<(u32,u32,u32)>{
        if self.deadline.is_some_and(|t|Instant::now()>=t){
            if let Some((hwnd,id))=self.finished.take(){self.messages.push_back((hwnd,1,id));}
            self.deadline=None;
        }
        self.messages.drain(..).collect()
    }
    pub(super) fn aux(&mut self,io:&mut dyn GuestIo,method:u8,a:&[u32],enabled:bool)->Result<u32,String>{
        let available=enabled&&self.available();
        if method==0{return Ok(u32::from(available));}
        if !available||a[0]!=0{return Ok(2);}
        match method{
            1=>{
                if a[1]==0{return Ok(11);}
                let mut b=[0u8;48];b[4..8].copy_from_slice(&0x100u32.to_le_bytes());
                b[8..23].copy_from_slice(b"Local CD audio\0");
                b[40..42].copy_from_slice(&1u16.to_le_bytes());
                b[44..48].copy_from_slice(&3u32.to_le_bytes());
                io.write_bytes(a[1],&b[..(a[2] as usize).min(b.len())])?;
            }
            2=>{if a[1]==0{return Ok(11);}io.write_u32(a[1],self.volume)?;}
            3=>self.volume=a[1],
            _=>return Ok(8),
        }
        Ok(0)
    }
    pub(super) fn command(&mut self,io:&mut dyn GuestIo,a:&[u32])->Result<u32,String>{
        let (id,cmd,flags,p)=(a[0],a[1],a[2],a[3]);
        if cmd==0x803&&id==0{
            if self.disc.is_none(){return Ok(UNAVAILABLE);}
            if self.id!=0{return Ok(265);}
            if p==0||flags&0x2000==0{return Ok(MISSING);}
            let kind=io.read_u32(p+8)?;
            if flags&0x1000!=0{
                if kind!=516{return Ok(UNAVAILABLE);}
            }else{
                if kind==0{return Ok(MISSING);}
                let mut name=Vec::new();
                for i in 0..16{let b=io.read_bytes(kind+i,1)?[0];if b==0{break;}name.push(b);}
                if !name.eq_ignore_ascii_case(b"cdaudio"){return Ok(UNAVAILABLE);}
            }
            io.write_u32(p+4,self.next)?;
            self.id=self.next;self.next=self.next%65535+1;self.format=2;self.phase=0;
            return Ok(0);
        }
        if id==0||id!=self.id{return Ok(INVALID);}
        if p==0&&!matches!(cmd,0x804|0x808){return Ok(MISSING);}
        let disc=self.disc.as_ref().unwrap();
        let pos=(self.phase/u64::from(RATE)+disc.data).min(disc.total());
        match cmd{
            0x804=>{self.cancel(4);self.id=0;}
            0x80d=>{
                if flags&0x400==0{return Ok(UNSUPPORTED);}
                let format=io.read_u32(p+4)?;
                if !matches!(format,2|10){return Ok(UNSUPPORTED);}
                self.format=format;
            }
            0x814=>{
                if flags&0x100==0{return Ok(MISSING);}
                let item=io.read_u32(p+8)?;
                let track=if flags&0x10!=0{io.read_u32(p+12)?}else{0};
                let value=match item{
                    1=>{let (s,e)=if track!=0{let Some(pair)=disc.track(track)else{return Ok(RANGE);};pair}else{(0,disc.total())};msf(e-s)}
                    2=>{if track!=0{let Some((s,_))=disc.track(track)else{return Ok(RANGE);};disc.position(s,self.format)}else{disc.position(pos,self.format)}}
                    3=>5,
                    4=>if self.playing||self.finished.is_some(){526}else{525},
                    5|7=>1,
                    6=>self.format,
                    8=>disc.position(pos,10)&255,
                    0x4001=>{if disc.track(track).is_none(){return Ok(RANGE);}if track==1{0x441}else{0x440}},
                    _=>return Ok(UNSUPPORTED),
                };
                io.write_u32(p+4,value)?;
            }
            0x806=>{
                // The retail game requests asynchronous playback and supplies
                // TMSF track boundaries. Do not report synchronous success.
                if flags&2!=0{return Ok(UNSUPPORTED);}
                let from=if flags&4!=0{disc.decode(io.read_u32(p+4)?,self.format)}else{Some(pos)};
                let to=if flags&8!=0{disc.decode(io.read_u32(p+8)?,self.format)}else{Some(disc.total())};
                let (Some(from),Some(to))=(from,to)else{return Ok(RANGE);};
                if from<disc.data||to<=from||to>disc.total(){return Ok(RANGE);}
                let callback=if flags&1!=0{io.read_u32(p)?}else{0};
                let start=from-disc.data;let end=to-disc.data;
                self.cancel(2);
                self.phase=start*u64::from(RATE);self.end=end;self.playing=true;
                if callback!=0{self.notify=Some((callback,id));}
            }
            0x808=>self.cancel(4),
            0x807=>{
                let to=if flags&0x100!=0{Some(disc.data)}else if flags&0x200!=0{Some(disc.total())}
                    else if flags&8!=0{disc.decode(io.read_u32(p+4)?,self.format)}else{None};
                let Some(to)=to else{return Ok(RANGE);};
                if to<disc.data||to>disc.total(){return Ok(RANGE);}
                let start=to-disc.data;
                self.cancel(4);self.phase=start*u64::from(RATE);
            }
            _=>return Ok(UNSUPPORTED),
        }
        Ok(0)
    }
    pub(super) fn mix(&mut self,mix:&mut[f32]){
        if !self.playing{return;}
        let rate=u64::from(RATE);
        let left=(self.volume&65535) as f32/65535.0;
        let right=(self.volume>>16) as f32/65535.0;
        let mut offset=0;
        while offset<mix.len()/2&&self.phase<self.end*rate{
            let index=self.phase/rate;
            let Some(track)=self.disc.as_mut().and_then(|d|d.tracks.iter_mut().find(|t|index>=t.start&&index<t.end))else{self.fail();return;};
            let boundary=track.end.min(self.end);
            let count=((boundary*rate-self.phase).div_ceil(SOURCE) as usize).min(mix.len()/2-offset);
            let last=(self.phase+(count as u64-1)*SOURCE)/rate;
            let mut bytes=vec![0;((last-index+1)*4) as usize];
            if track.file.seek(SeekFrom::Start(track.offset+(index-track.start)*4)).and_then(|_|track.file.read_exact(&mut bytes)).is_err(){self.fail();return;}
            for frame in mix[offset*2..(offset+count)*2].chunks_exact_mut(2){
                let i=((self.phase/rate-index)*4) as usize;
                frame[0]+=f32::from(i16::from_le_bytes([bytes[i],bytes[i+1]]))*left;
                frame[1]+=f32::from(i16::from_le_bytes([bytes[i+2],bytes[i+3]]))*right;
                self.phase+=SOURCE;
            }
            offset+=count;
        }
        if self.phase>=self.end*rate{
            self.phase=self.end*rate;self.playing=false;self.finished=self.notify.take();
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[derive(Default)]
    struct Mem{bytes:Vec<u8>}
    impl GuestIo for Mem{
        fn read_u32(&self,p:u32)->Result<u32,String>{Ok(u32::from_le_bytes(self.read_bytes(p,4)?.try_into().unwrap()))}
        fn write_u32(&mut self,p:u32,v:u32)->Result<(),String>{self.write_bytes(p,&v.to_le_bytes())}
        fn read_bytes(&self,p:u32,n:usize)->Result<Vec<u8>,String>{self.bytes.get(p as usize..p as usize+n).map(|b|b.to_vec()).ok_or("test read".into())}
        fn write_bytes(&mut self,p:u32,b:&[u8])->Result<(),String>{self.bytes.get_mut(p as usize..p as usize+b.len()).ok_or("test write".to_string())?.copy_from_slice(b);Ok(())}
        fn allocate(&mut self,_:u32)->Result<u32,String>{Err("unused".into())}
        fn free(&mut self,_:u32)->Result<(),String>{Err("unused".into())}
        fn allocate_aligned(&mut self,_:u32,_:u32)->Result<u32,String>{Err("unused".into())}
        fn allocation_size(&self,_:u32)->Result<u32,String>{Err("unused".into())}
    }
    #[test]
    fn cd_audio_preserves_track_numbers_and_sector_lengths(){
        let dir=std::env::temp_dir().join(format!("recoil-cd-test-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut wav=b"RIFF".to_vec();wav.extend_from_slice(&(36+2352u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&[1,0,2,0,0x44,0xac,0,0,0x10,0xb1,2,0,4,0,16,0]);
        wav.extend_from_slice(b"data");wav.extend_from_slice(&2352u32.to_le_bytes());
        for _ in 0..588{wav.extend_from_slice(&[0x00,0x40,0x00,0xc0]);}
        for n in 2..=5{std::fs::write(dir.join(format!("track{n}.wav")),&wav).unwrap();}
        let disc=Disc::open(&dir,150).unwrap();
        assert_eq!(disc.decode(2,10),Some(150*SECTOR));
        assert_eq!(disc.decode(5,10),Some(153*SECTOR));
        assert_eq!(disc.position(152*SECTOR,10),4);
        assert_eq!(msf(disc.total()),0x00040200);
        let mut cd=CdAudio{disc:Some(disc),..Default::default()};
        let mut mem=Mem{bytes:vec![0;256]};
        mem.write_bytes(100,b"cdaudio\0").unwrap();mem.write_u32(40+8,100).unwrap();
        assert_eq!(cd.command(&mut mem,&[0,0x803,0x2000,40]).unwrap(),0);
        let id=mem.read_u32(44).unwrap();assert_eq!(id,1);
        mem.write_u32(44,10).unwrap();assert_eq!(cd.command(&mut mem,&[id,0x80d,0x402,40]).unwrap(),0);
        mem.write_u32(48,3).unwrap();assert_eq!(cd.command(&mut mem,&[id,0x814,0x102,40]).unwrap(),0);assert_eq!(mem.read_u32(44).unwrap(),5);
        mem.write_u32(40,99).unwrap();mem.write_u32(44,2).unwrap();mem.write_u32(48,3).unwrap();
        assert_eq!(cd.command(&mut mem,&[id,0x806,13,40]).unwrap(),0);
        let mut pcm=vec![0.0;640*2];cd.mix(&mut pcm);
        assert_eq!(pcm[0],16384.0);assert_eq!(pcm[1],-16384.0);
        assert!(!cd.playing);assert!(cd.notifications().is_empty());
        cd.queued(0);assert_eq!(cd.notifications(),vec![(99,1,1)]);
        cd.notify=Some((99,1));cd.cancel(4);assert_eq!(cd.notifications(),vec![(99,4,1)]);
        drop(cd);std::fs::remove_dir_all(dir).unwrap();
    }
}
