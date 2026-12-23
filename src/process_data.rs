//! One bulk process snapshot per visible refresh. No per-process WMI queries.
use std::{collections::HashMap,ffi::c_void,ptr,time::Instant,sync::Arc};
#[path="process_trace.rs"]mod trace;
type H=*mut c_void;
#[repr(C)]struct Unicode{len:u16,max:u16,buffer:*const u16}
#[repr(C)]struct ProcessInfo{next:u32,threads:u32,private_working:i64,hard_faults:u32,thread_peak:u32,cycles:u64,created:i64,user:i64,kernel:i64,name:Unicode,priority:i32,pid:usize,parent:usize,handles:u32,session:u32,key:usize,peak_virtual:usize,virtual_size:usize,faults:u32,peak_working:usize,working:usize,quota_peak_paged:usize,quota_paged:usize,quota_peak_nonpaged:usize,quota_nonpaged:usize,pagefile:usize,peak_pagefile:usize,private_pages:usize,read_ops:i64,write_ops:i64,other_ops:i64,read_bytes:i64,write_bytes:i64,other_bytes:i64}
#[repr(C)]struct ThreadInfo{kernel:i64,user:i64,created:i64,wait:u32,start:H,pid:usize,tid:usize,priority:i32,base:i32,switches:u32,state:u32,reason:u32}
#[repr(C)]#[derive(Default)]struct Times{low:u32,high:u32}
impl Times{fn value(&self)->u64{((self.high as u64)<<32)|self.low as u64}}
#[repr(C)]struct Memory{length:u32,load:u32,total:u64,available:u64,page_total:u64,page_available:u64,virtual_total:u64,virtual_available:u64,extended:u64}
#[link(name="ntdll")]extern "system"{fn NtQuerySystemInformation(class:u32,buffer:H,size:u32,needed:*mut u32)->i32;}
#[link(name="kernel32")]extern "system"{fn GetSystemTimes(idle:*mut Times,kernel:*mut Times,user:*mut Times)->i32;fn GlobalMemoryStatusEx(mem:*mut Memory)->i32;fn OpenProcess(access:u32,inherit:i32,pid:u32)->H;fn GetProcessTimes(process:H,created:*mut Times,exit:*mut Times,kernel:*mut Times,user:*mut Times)->i32;fn IsProcessCritical(process:H,critical:*mut i32)->i32;fn TerminateProcess(process:H,code:u32)->i32;fn CloseHandle(handle:H)->i32;fn GetLastError()->u32;fn GetExitCodeProcess(h:H,code:*mut u32)->i32;}
#[repr(C)]struct Value{status:u32,value:f64}
#[repr(C)]struct Item{name:*const u16,value:Value}
#[link(name="pdh")]extern "system"{fn PdhOpenQueryW(source:*const u16,data:usize,query:*mut H)->u32;fn PdhAddEnglishCounterW(query:H,path:*const u16,data:usize,counter:*mut H)->u32;fn PdhCollectQueryData(query:H)->u32;fn PdhGetFormattedCounterArrayW(counter:H,format:u32,bytes:*mut u32,count:*mut u32,buffer:H)->u32;fn PdhCloseQuery(query:H)->u32;}
#[derive(Clone,Debug)]pub struct Row{pub pid:u32,pub parent:u32,pub window:bool,pub efficiency:bool,pub suspended:bool,pub app:Option<Arc<super::apps::App>>,pub created:u64,pub name:String,pub cpu:Option<f64>,pub memory:u64,pub disk:Option<f64>,pub network:Option<f64>,pub gpu:Option<f64>,pub threads:u32,pub handles:u32}
#[derive(Clone,Debug)]pub struct EngineUsage{pub pid:u32,pub engine:u32,pub value:f64}
#[derive(Default)]pub struct Snapshot{pub rows:Vec<Row>,pub engines:Vec<EngineUsage>,pub cpu:Option<f64>,pub memory_percent:u32,pub used_memory:u64,pub disk:Option<f64>,pub network:Option<f64>,pub gpu:Option<f64>,pub note:String,pub milliseconds:f64,pub events:u64}
#[derive(Default)]struct Previous{created:u64,time:u64}
struct Gpu{query:H,counter:H,buffer:Vec<u64>,ready:bool}
impl Gpu{
 fn new()->Self{unsafe{let mut g=Self{query:ptr::null_mut(),counter:ptr::null_mut(),buffer:Vec::new(),ready:false};if PdhOpenQueryW(ptr::null(),0,&mut g.query)==0{let path:Vec<u16>="\\GPU Engine(*)\\Utilization Percentage\0".encode_utf16().collect();PdhAddEnglishCounterW(g.query,path.as_ptr(),0,&mut g.counter);}g}}
 fn read(&mut self)->(HashMap<u32,f64>,Option<f64>,Vec<EngineUsage>){unsafe{
  let mut processes=HashMap::new();if self.query.is_null()||self.counter.is_null(){return(processes,None,Vec::new());}
  if PdhCollectQueryData(self.query)!=0{return(processes,None,Vec::new());}if !self.ready{self.ready=true;return(processes,None,Vec::new());}
  let(mut bytes,mut count)=(0,0);let code=PdhGetFormattedCounterArrayW(self.counter,0x200|0x8000,&mut bytes,&mut count,ptr::null_mut());if code!=0&&code!=0x800007d2{return(processes,None,Vec::new());}if bytes>16*1024*1024{return(processes,None,Vec::new());}
  self.buffer.resize((bytes as usize+7)/8,0);if bytes==0||PdhGetFormattedCounterArrayW(self.counter,0x200|0x8000,&mut bytes,&mut count,self.buffer.as_mut_ptr().cast())!=0{return(processes,None,Vec::new());}
  if count as usize>bytes as usize/std::mem::size_of::<Item>(){return(processes,None,Vec::new());}let mut engines:HashMap<String,(u32,f64)>=HashMap::new();let mut cells=Vec::new();
  for item in std::slice::from_raw_parts(self.buffer.as_ptr().cast::<Item>(),count as usize){if item.value.status>1||!item.value.value.is_finite(){continue;}let address=item.name as usize;let start=self.buffer.as_ptr()as usize;let end=start+bytes as usize;if address<start||address>=end||address%2!=0{continue;}
   let raw=std::slice::from_raw_parts(item.name,(end-address)/2);let n=raw.iter().position(|v|*v==0).unwrap_or(raw.len());let name=String::from_utf16_lossy(&raw[..n]);let Some(tail)=name.strip_prefix("pid_")else{continue;};let Some((id,engine))=tail.split_once('_')else{continue;};let Ok(pid)=id.parse::<u32>()else{continue;};
   let value=item.value.value.clamp(0.0,100.0);let current=processes.entry(pid).or_insert(0.0f64);*current=current.max(value);let next=engines.len()as u32;let engine=engines.entry(engine.to_owned()).or_insert((next,0.0));engine.1+=value;if value>0.0{cells.push(EngineUsage{pid,engine:engine.0,value});}
  }let total=engines.values().map(|v|v.1).reduce(f64::max).unwrap_or(0.0).clamp(0.0,100.0);(processes,Some(total),cells)
 }}
}
impl Drop for Gpu{fn drop(&mut self){if !self.query.is_null(){unsafe{PdhCloseQuery(self.query);}}}}
pub struct Sampler{buffer:Vec<u64>,previous:HashMap<u32,Previous>,last:Instant,system:(u64,u64),gpu:Gpu,trace:Result<trace::Trace,String>,apps:super::apps::Cache}
impl Sampler{
 pub fn new()->Self{Self{buffer:vec![0;131072],previous:HashMap::new(),last:Instant::now(),system:(0,0),gpu:Gpu::new(),trace:trace::Trace::start(),apps:super::apps::Cache::default()}}
 pub fn resolve(&mut self,requests:Vec<Arc<super::apps::App>>){self.apps.resolve(requests);}
 pub fn sample(&mut self)->Result<Snapshot,String>{unsafe{
  let started=Instant::now();let mut used=0;
  for attempt in 0..5{let status=NtQuerySystemInformation(5,self.buffer.as_mut_ptr().cast(),(self.buffer.len()*8)as u32,&mut used);if status>=0{break;}if status as u32!=0xc0000004||attempt==4||used>32*1024*1024{return Err(format!("Process snapshot unavailable (0x{:08x})",status as u32));}self.buffer.resize(((used as usize+65536)+7)/8,0);}
  let now=Instant::now();let seconds=now.duration_since(self.last).as_secs_f64().max(0.001);let mut idle=Times::default();let mut kernel=Times::default();let mut user=Times::default();let valid=GetSystemTimes(&mut idle,&mut kernel,&mut user)!=0;let total=kernel.value().saturating_add(user.value());let system_delta=valid.then_some(total.saturating_sub(self.system.1)).filter(|v|*v>0&&self.system.1!=0);let cpu=system_delta.map(|delta|100.0*(delta.saturating_sub(idle.value().saturating_sub(self.system.0)))as f64/delta as f64);if valid{self.system=(idle.value(),total);}
  let mut snapshot=Snapshot::default();snapshot.cpu=cpu;let mut memory:Memory=std::mem::zeroed();memory.length=std::mem::size_of::<Memory>()as u32;if GlobalMemoryStatusEx(&mut memory)!=0{snapshot.memory_percent=memory.load;snapshot.used_memory=memory.total.saturating_sub(memory.available);}
  let bytes=std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(),(used as usize).min(self.buffer.len()*8));let start=bytes.as_ptr()as usize;let end=start+bytes.len();let mut offset=0;let mut previous=HashMap::with_capacity(self.previous.len());let mut threads=HashMap::new();
  loop{if offset+std::mem::size_of::<ProcessInfo>()>bytes.len(){return Err("Invalid process snapshot layout".into());}let p=&*(bytes.as_ptr().add(offset)as *const ProcessInfo);let entry_end=if p.next==0{bytes.len()}else{offset.checked_add(p.next as usize).filter(|v|*v<=bytes.len()&&*v>offset).ok_or("Invalid process entry")?};
   let address=p.name.buffer as usize;let len=p.name.len as usize;let name=if len>0&&len%2==0&&address>=start&&address.checked_add(len).is_some_and(|v|v<=end)&&address%2==0{String::from_utf16_lossy(std::slice::from_raw_parts(p.name.buffer,len/2))}else{match p.pid{0=>"System Idle Process".into(),4=>"System".into(),_=>format!("Process {}",p.pid)}};
   let pid=p.pid as u32;let created=p.created as u64;let time=(p.user.max(0)as u64).saturating_add(p.kernel.max(0)as u64);let cpu=self.previous.get(&pid).filter(|v|v.created==created).and_then(|old|system_delta.and_then(|delta|cpu_percent(time,old.time,delta)));
   if pid!=0{snapshot.rows.push(Row{pid,parent:p.parent as u32,window:false,efficiency:false,suspended:false,app:None,created,name,cpu,memory:p.private_working.max(0) as u64,disk:None,network:None,gpu:None,threads:p.threads,handles:p.handles});}previous.insert(pid,Previous{created,time});
   let first=offset+std::mem::size_of::<ProcessInfo>();let count=(p.threads as usize).min(entry_end.saturating_sub(first)/std::mem::size_of::<ThreadInfo>());
   let mut suspended=count>0&&count==p.threads as usize;for i in 0..count{let t=&*(bytes.as_ptr().add(first+i*std::mem::size_of::<ThreadInfo>())as *const ThreadInfo);suspended &= t.state==5&&matches!(t.reason,5|12);threads.insert(t.tid as u32,pid);}
   if let Some(row)=snapshot.rows.last_mut().filter(|r|r.pid==pid){row.suspended=suspended;}
   if p.next==0{break;}if p.next as usize%8!=0{return Err("Unaligned process entry".into());}offset=entry_end;
  }
  self.apps.enrich(&mut snapshot.rows);let (gpu,total_gpu,engines)=self.gpu.read();snapshot.gpu=total_gpu;snapshot.engines=engines;
  match &mut self.trace{Ok(trace)=>{let (rates,events,lost)=trace.take(threads);snapshot.events=events;let(disk,network)=rates.values().fold((0u64,0u64),|(disk,network),bytes|(disk.saturating_add(bytes.0),network.saturating_add(bytes.1)));for row in &mut snapshot.rows{let bytes=rates.get(&row.pid).copied().unwrap_or_default();row.disk=Some(bytes.0 as f64/seconds);row.network=Some(bytes.1 as f64/seconds);}snapshot.disk=Some(disk as f64/seconds);snapshot.network=Some(network as f64/seconds);if lost>0{snapshot.note="Some disk/network events were lost; values may be incomplete.".into();}},Err(error)=>snapshot.note=error.clone()}
  for row in &mut snapshot.rows{row.gpu=gpu.get(&row.pid).copied().or(total_gpu.map(|_|0.0));}
  self.previous=previous;self.last=now;snapshot.milliseconds=started.elapsed().as_secs_f64()*1000.0;Ok(snapshot)
 }}
}
pub fn cpu_percent(now:u64,before:u64,total:u64)->Option<f64>{if total==0||now<before{None}else{Some((100.0*(now-before)as f64/total as f64).clamp(0.0,100.0))}}
pub fn protected(row:&Row)->bool{row.pid<=4||row.pid==std::process::id()||["csrss.exe","wininit.exe","winlogon.exe","services.exe","smss.exe","lsass.exe","registry","secure system","memory compression"].iter().any(|v|row.name.eq_ignore_ascii_case(v))}
struct ProcessHandle(H);
impl Drop for ProcessHandle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn verified(row:&Row)->Result<Option<ProcessHandle>,String>{unsafe{
 if protected(row){return Err("This system process cannot be ended here.".into());}
 let h=OpenProcess(0x1001,0,row.pid);if h.is_null(){let code=GetLastError();return if code==87{Ok(None)}else{Err(format!("Cannot open {} (Windows {code})",row.name))};}let h=ProcessHandle(h);
 let(mut created,mut exit,mut kernel,mut user)=(Times::default(),Times::default(),Times::default(),Times::default());if GetProcessTimes(h.0,&mut created,&mut exit,&mut kernel,&mut user)==0{return Err("Cannot verify process identity.".into());}if created.value()!=row.created{return Ok(None);}
 let mut critical=0;if IsProcessCritical(h.0,&mut critical)==0||critical!=0{return Err("Windows protects this process from termination.".into());}
 Ok(Some(h))
}}
pub fn end_task(row:&Row)->Result<(),String>{unsafe{
 let h=verified(row)?.ok_or("That process has exited or changed. Refresh and select it again.")?;
 if TerminateProcess(h.0,1)==0{return Err(format!("Cannot end process (Windows {})",GetLastError()));}Ok(())
}}
fn fresh_rows()->Result<Vec<Row>,String>{unsafe{
 let mut buffer=vec![0u64;131072];let mut used=0;
 for attempt in 0..5{let status=NtQuerySystemInformation(5,buffer.as_mut_ptr().cast(),(buffer.len()*8)as u32,&mut used);if status>=0{break;}if status as u32!=0xc0000004||attempt==4||used>32*1024*1024{return Err("Cannot refresh the app's process family.".into());}buffer.resize((used as usize+65543)/8,0);}
 let bytes=std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(),(used as usize).min(buffer.len()*8));let start=bytes.as_ptr()as usize;let end=start+bytes.len();let mut offset=0;let mut rows=Vec::new();
 loop{if offset+std::mem::size_of::<ProcessInfo>()>bytes.len()||offset%8!=0{return Err("Invalid process snapshot.".into());}let p=&*(bytes.as_ptr().add(offset)as *const ProcessInfo);let address=p.name.buffer as usize;let len=p.name.len as usize;
  let name=if len>0&&len%2==0&&address%2==0&&address>=start&&address.checked_add(len).is_some_and(|v|v<=end){String::from_utf16_lossy(std::slice::from_raw_parts(p.name.buffer,len/2))}else{format!("Process {}",p.pid)};
  if p.pid!=0{rows.push(Row{pid:p.pid as u32,parent:p.parent as u32,window:false,efficiency:false,suspended:false,app:None,created:p.created as u64,name,cpu:None,memory:p.working as u64,disk:None,network:None,gpu:None,threads:p.threads,handles:p.handles});}
  if p.next==0{break;}offset=offset.checked_add(p.next as usize).filter(|v|*v<=bytes.len()).ok_or("Invalid process entry.")?;
 }Ok(rows)
}}
pub fn end_group(root:&Row)->Result<usize,String>{unsafe{
 // Hold verified handles across both passes so none of these identities can be reused.
 let root_handle=verified(root)?.ok_or("The app has exited or changed. Refresh and select it again.")?;
 let key=(root.pid,root.created);let mut held=vec![root_handle];let mut known=vec![root.clone()];let mut ended=std::collections::HashSet::new();let mut cache=super::apps::Cache::default();let mut count=0;let mut failed=std::collections::HashSet::new();
 for pass in 0..2{let mut rows=fresh_rows()?;for previous in &known{if !rows.iter().any(|r|r.pid==previous.pid){rows.push(previous.clone());}}cache.enrich(&mut rows);let groups=super::groups::build(&rows,&[]);let group=groups.iter().find(|g|g.key==key).ok_or("The app's process family changed. Refresh and select it again.")?;
  let mut targets=Vec::new();for index in &group.members{let row=&rows[*index];let identity=(row.pid,row.created);if ended.contains(&identity)||identity==key{continue;}if let Some(handle)=verified(row)?{targets.push((row.clone(),handle));}else if failed.remove(&identity){ended.insert(identity);count+=1;}}
  // Preflight the entire first batch before stopping anything; stop the app first
  // so it cannot keep respawning its renderers, then clean up its descendants.
  if pass==0{if TerminateProcess(held[0].0,1)==0{return Err(format!("Cannot end app (Windows {})",GetLastError()));}ended.insert(key);count+=1;}
  for(row,handle)in targets{let identity=(row.pid,row.created);let stopped=TerminateProcess(handle.0,1)!=0;let mut exit=259;if stopped||(GetExitCodeProcess(handle.0,&mut exit)!=0&&exit!=259){count+=1;ended.insert(identity);failed.remove(&identity);}else{failed.insert(identity);}known.push(row);held.push(handle);}
 }if failed.is_empty(){Ok(count)}else{Err(format!("Stopped {count} processes; {} could not be ended.",failed.len()))}
}}
#[cfg(test)]mod tests{use super::*;#[test]fn process_layout(){assert_eq!(std::mem::size_of::<ProcessInfo>(),256);assert_eq!(std::mem::size_of::<ThreadInfo>(),80);assert_eq!(std::mem::offset_of!(ProcessInfo,created),32);assert_eq!(std::mem::offset_of!(ProcessInfo,working),144);}#[test]fn cpu_deltas(){assert_eq!(cpu_percent(200,100,1000),Some(10.0));assert_eq!(cpu_percent(99,100,1000),None);assert_eq!(cpu_percent(200,100,0),None);assert_eq!(cpu_percent(2000,0,1000),Some(100.0));}}
