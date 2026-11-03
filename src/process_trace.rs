//! On-demand disk/TCP/UDP byte counts. Own named ETW session; no log file.
use std::{collections::HashMap,ffi::{c_void,c_char},ptr,sync::{Arc,Mutex},thread::{self,JoinHandle}};
type H=*mut c_void;
#[repr(C)]#[derive(Clone,Copy,PartialEq)]struct Guid{a:u32,b:u16,c:u16,d:[u8;8]}
#[repr(C)]struct Wnode{size:u32,provider:u32,context:u64,time:i64,guid:Guid,client:u32,flags:u32}
#[repr(C)]struct Properties{node:Wnode,buffer:u32,min:u32,max:u32,max_file:u32,mode:u32,flush:u32,enable:u32,age:i32,buffers:u32,free:u32,lost:u32,written:u32,log_lost:u32,realtime_lost:u32,thread:H,file_offset:u32,name_offset:u32,name:[u16;96]}
#[repr(C)]struct Descriptor{id:u16,version:u8,channel:u8,level:u8,opcode:u8,task:u16,keyword:u64}
#[repr(C)]struct Header{size:u16,kind:u16,flags:u16,property:u16,tid:u32,pid:u32,time:i64,provider:Guid,event:Descriptor,processor:u64,activity:Guid}
#[repr(C)]struct Record{header:Header,context:u32,extended_count:u16,length:u16,extended:H,data:*const u8,user:H}
#[repr(C)]struct Logfile{file:*mut u16,name:*mut u16,time:i64,read:u32,mode:u32,event:[u64;11],header:[u64;35],buffer_callback:H,buffer_size:u32,filled:u32,lost:u32,callback:Option<unsafe extern "system" fn(*mut Record)>,kernel:u32,context:H}
type Start=unsafe extern "system" fn(*mut u64,*const u16,*mut Properties)->u32;
type Control=unsafe extern "system" fn(u64,*const u16,*mut Properties,u32)->u32;
type Open=unsafe extern "system" fn(*mut Logfile)->u64;
type Process=unsafe extern "system" fn(*const u64,u32,H,H)->u32;
type Close=unsafe extern "system" fn(u64)->u32;
#[link(name="kernel32")]extern "system"{fn LoadLibraryExW(name:*const u16,file:H,flags:u32)->H;fn GetProcAddress(h:H,name:*const c_char)->H;fn FreeLibrary(h:H)->i32;}
#[derive(Default)]pub struct Counts{pub bytes:HashMap<u32,(u64,u64)>,pub threads:HashMap<u32,u32>,pub events:u64}
const DISK:Guid=Guid{a:0x3d6fa8d4,b:0xfe05,c:0x11d0,d:[0x9d,0xda,0,0xc0,0x4f,0xd7,0xba,0x7c]};
const TCP:Guid=Guid{a:0x9a280ac0,b:0xc8e0,c:0x11d1,d:[0x84,0xe2,0,0xc0,0x4f,0xb9,0x98,0xa2]};
const UDP:Guid=Guid{a:0xbf3a50c5,b:0xa9c9,c:0x4988,d:[0xa0,0x05,0x2d,0xf0,0xb7,0xc8,0x0f,0x80]};
unsafe extern "system" fn event(record:*mut Record){unsafe{
 if record.is_null(){return;}let r=&*record;if r.user.is_null()||r.data.is_null(){return;}
 let payload=std::slice::from_raw_parts(r.data,r.length as usize);let op=r.header.event.opcode;
 let u32at=|i:usize|payload.get(i..i+4).map(|v|u32::from_le_bytes(v.try_into().unwrap()));
 let network=(r.header.provider==TCP||r.header.provider==UDP)&&matches!(op,10|11|26|27)&&r.header.event.version>=1;
 let disk=r.header.provider==DISK&&matches!(op,10|11)&&r.header.event.version>=2;
 if !network&&!disk{return;}
 let mut counts=(&*(r.user as *const Mutex<Counts>)).lock().unwrap_or_else(|e|e.into_inner());
 let(pid,size)=if network{let(Some(pid),Some(size))=(u32at(0),u32at(4))else{return;};(pid,size)}else{
  let at=if r.header.flags&0x20!=0{40}else{48};let Some(size)=u32at(8)else{return;};
  let pid=u32at(at).and_then(|tid|counts.threads.get(&tid).copied()).unwrap_or(r.header.pid);(pid,size)
 };
 if counts.bytes.len()>=32768&&!counts.bytes.contains_key(&pid){return;}
 let row=counts.bytes.entry(pid).or_default();if network{row.1=row.1.saturating_add(size as u64);}else{row.0=row.0.saturating_add(size as u64);}counts.events+=1;
}}
pub struct Trace{module:usize,handle:u64,consumer:u64,properties:Box<Properties>,control:Control,close:Close,worker:Option<JoinHandle<()>>,pub counts:Arc<Mutex<Counts>>}
unsafe impl Send for Trace{}
impl Trace{
 pub fn start()->Result<Self,String>{unsafe{
  let module=LoadLibraryExW("advapi32.dll\0".encode_utf16().collect::<Vec<_>>().as_ptr(),ptr::null_mut(),0x800);if module.is_null(){return Err("Disk/network tracing unavailable".into());}
  macro_rules! symbol{($name:literal,$ty:ty)=>{{let p=GetProcAddress(module,concat!($name,"\0").as_ptr().cast());if p.is_null(){FreeLibrary(module);return Err("Disk/network API unavailable".into());}std::mem::transmute::<H,$ty>(p)}}}
  let start=symbol!("StartTraceW",Start);let control=symbol!("ControlTraceW",Control);let open=symbol!("OpenTraceW",Open);let process=symbol!("ProcessTrace",Process);let close=symbol!("CloseTrace",Close);
  let mut properties:Box<Properties>=Box::new(std::mem::zeroed());let name:Vec<u16>=format!("QuietThermaProcesses_{}",std::process::id()).encode_utf16().chain(Some(0)).collect();properties.name[..name.len()].copy_from_slice(&name);
  properties.node.size=std::mem::size_of::<Properties>()as u32;properties.node.flags=0x20000;properties.node.client=1;
  properties.node.guid=Guid{a:0x84f73b12,b:std::process::id()as u16,c:0x4f91,d:[0xa9,0x51,0x32,0x6b,0x04,0x18,0xc1,0x63]};
  properties.buffer=64;properties.min=2;properties.max=8;properties.flush=1;properties.mode=0x12000100;properties.enable=0x100|0x10000|0x10000000;properties.name_offset=std::mem::offset_of!(Properties,name)as u32;
  let mut handle=0;let status=start(&mut handle,properties.name.as_ptr(),&mut*properties);if status!=0{FreeLibrary(module);return Err(format!("Disk/network unavailable (Windows {status})"));}
  let counts=Arc::new(Mutex::new(Counts::default()));let mut log:Logfile=std::mem::zeroed();log.name=properties.name.as_mut_ptr();log.mode=0x10000100;log.callback=Some(event);log.context=Arc::as_ptr(&counts)as H;
  let consumer=open(&mut log);if consumer==u64::MAX{control(handle,ptr::null(),&mut*properties,1);FreeLibrary(module);return Err("Disk/network consumer unavailable".into());}
  let worker=thread::spawn(move||{process(&consumer,1,ptr::null_mut(),ptr::null_mut());});
  Ok(Self{module:module as usize,handle,consumer,properties,control,close,worker:Some(worker),counts})
 }}
 pub fn take(&mut self,threads:HashMap<u32,u32>)->(HashMap<u32,(u64,u64)>,u64,u32){unsafe{(self.control)(self.handle,ptr::null(),&mut*self.properties,0);}let mut c=self.counts.lock().unwrap_or_else(|e|e.into_inner());c.threads=threads;let bytes=std::mem::take(&mut c.bytes);(bytes,c.events,self.properties.lost.saturating_add(self.properties.realtime_lost))}
}
impl Drop for Trace{fn drop(&mut self){unsafe{(self.control)(self.handle,ptr::null(),&mut*self.properties,1);(self.close)(self.consumer);if let Some(worker)=self.worker.take(){let _=worker.join();}FreeLibrary(self.module as H);}}}
#[cfg(test)]mod tests{use super::*;
 #[test]fn native_layouts(){assert_eq!(std::mem::size_of::<Header>(),80);assert_eq!(std::mem::size_of::<Record>(),112);assert_eq!(std::mem::size_of::<Logfile>(),448);assert_eq!(std::mem::offset_of!(Properties,name),120);}
 #[test]fn network_events_use_payload_pid_and_ignore_truncated_data(){unsafe{
  let counts=Mutex::new(Counts::default());let mut payload=[0u8;8];payload[..4].copy_from_slice(&257u32.to_le_bytes());payload[4..].copy_from_slice(&4096u32.to_le_bytes());let mut record:Record=std::mem::zeroed();record.user=(&counts as *const Mutex<Counts>)as H;record.data=payload.as_ptr();record.length=8;record.header.provider=TCP;record.header.pid=4;record.header.event.version=2;record.header.event.opcode=10;event(&mut record);
  record.header.provider=UDP;record.header.event.opcode=27;event(&mut record);record.length=4;event(&mut record);record.length=8;record.header.event.opcode=12;event(&mut record);
  let counts=counts.lock().unwrap();assert_eq!(counts.bytes.get(&257),Some(&(0,8192)));assert!(!counts.bytes.contains_key(&4));assert_eq!(counts.events,2);
 }}
 #[test]fn disk_events_resolve_the_issuing_thread(){unsafe{
  let mut c=Counts::default();c.threads.insert(123,257);let counts=Mutex::new(c);let mut payload=[0u8;52];payload[8..12].copy_from_slice(&512u32.to_le_bytes());payload[48..52].copy_from_slice(&123u32.to_le_bytes());let mut record:Record=std::mem::zeroed();record.user=(&counts as *const Mutex<Counts>)as H;record.data=payload.as_ptr();record.length=52;record.header.provider=DISK;record.header.pid=4;record.header.flags=0x40;record.header.event.version=3;record.header.event.opcode=11;event(&mut record);assert_eq!(counts.lock().unwrap().bytes.get(&257),Some(&(512,0)));
 }}
}
