#![windows_subsystem = "windows"]
mod ui;
mod fps;
mod history;
mod processes;
mod startup;
mod settings;
mod hotkey;
mod hotkey_picker;
mod nvml;
mod nvapi;
mod gpu;
mod wmi;
mod asus;
mod atk;
use std::{ffi::c_void, sync::{Arc,Mutex}, thread, time::{Duration,Instant}};
#[derive(Default,Clone,Debug)]
pub struct Sample {
 pub memory_usage:Option<f64>,
 pub cpu_name:String,pub gpu_name:String,pub cpu_freq:Option<f64>,pub cpu_usage:Option<f64>,pub memory_freq:Option<f64>,pub cpu_temp:Option<f64>,pub cpu_voltage:Option<f64>,pub gpu_freq:Option<f64>,pub gpu_usage:Option<f64>,pub gpu_memory_freq:Option<f64>,pub gpu_temp:Option<f64>,pub gpu_voltage:Option<f64>,pub gpu_max_tgp:Option<f64>,pub status:String,
}
#[derive(Clone,Default)]
pub struct SampleMailbox(Arc<Mutex<Option<Sample>>>);
impl SampleMailbox {
 fn publish(&self,sample:Sample){if let Ok(mut pending)=self.0.lock(){*pending=Some(sample);}}
 fn take(&self)->Option<Sample>{self.0.lock().ok().and_then(|mut pending|pending.take())}
 fn connected(&self)->bool{Arc::strong_count(&self.0)>1}
}
#[repr(C)] #[derive(Default)]struct FileTime {lo:u32,hi:u32}
#[repr(C)]struct MemoryStatus{length:u32,load:u32,total:u64,available:u64,page_total:u64,page_available:u64,virtual_total:u64,virtual_available:u64,extended:u64}
#[link(name="kernel32")]extern "system"{fn GlobalMemoryStatusEx(memory:*mut MemoryStatus)->i32;}
fn read_memory(s:&mut Sample){unsafe{let mut m:MemoryStatus=std::mem::zeroed();m.length=std::mem::size_of::<MemoryStatus>()as u32;s.memory_usage=if GlobalMemoryStatusEx(&mut m)!=0{Some(m.load as f64)}else{None};}}
impl FileTime {fn value(&self)->u64{(self.hi as u64)<<32|self.lo as u64}}
#[link(name="kernel32")] extern "system" {fn GetSystemTimes(idle:*mut FileTime,kernel:*mut FileTime,user:*mut FileTime)->i32;}
#[link(name="kernel32")]extern "system"{fn CreateMutexW(security:*const c_void,owner:i32,name:*const u16)->*mut c_void;fn GetLastError()->u32;fn CloseHandle(handle:*mut c_void)->i32;}
struct Instance(*mut c_void);
impl Instance{fn open()->Option<Self>{unsafe{let name:Vec<u16>="Local\\QuietTherma".encode_utf16().chain(Some(0)).collect();let handle=CreateMutexW(std::ptr::null(),0,name.as_ptr());if handle.is_null(){return None;}if GetLastError()==183{CloseHandle(handle);None}else{Some(Self(handle))}}}}
impl Drop for Instance{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
#[repr(C)]struct PdhValue {status:u32,value:f64}
#[link(name="pdh")]extern "system" {fn PdhOpenQueryW(source:*const u16,data:usize,q:*mut *mut c_void)->u32;fn PdhAddEnglishCounterW(q:*mut c_void,path:*const u16,data:usize,c:*mut *mut c_void)->u32;fn PdhCollectQueryData(q:*mut c_void)->u32;fn PdhGetFormattedCounterValue(c:*mut c_void,format:u32,ty:*mut u32,value:*mut PdhValue)->u32;fn PdhCloseQuery(q:*mut c_void)->u32;}
struct Cpu {last:(u64,u64),q:*mut c_void,freq:*mut c_void,perf:*mut c_void,utility:*mut c_void,base:Option<f64>}
impl Cpu {
 fn new(base:Option<f64>)->Self{unsafe{let mut c=Self{last:(0,0),q:std::ptr::null_mut(),freq:std::ptr::null_mut(),perf:std::ptr::null_mut(),utility:std::ptr::null_mut(),base};if PdhOpenQueryW(std::ptr::null(),0,&mut c.q)==0 {for (name,out) in [("Processor Frequency",&mut c.freq),("% Processor Performance",&mut c.perf),("% Processor Utility",&mut c.utility)]{let w:Vec<u16>=format!("\\Processor Information(_Total)\\{name}").encode_utf16().chain(Some(0)).collect();PdhAddEnglishCounterW(c.q,w.as_ptr(),0,out);}}c}}
 fn read(&mut self,s:&mut Sample){s.cpu_usage=None;s.cpu_freq=None;unsafe{let(mut idle,mut kernel,mut user)=(FileTime::default(),FileTime::default(),FileTime::default());if GetSystemTimes(&mut idle,&mut kernel,&mut user)!=0{let total=kernel.value()+user.value();let now=(idle.value(),total);if self.last.1!=0&&total>self.last.1 {let delta=total-self.last.1;s.cpu_usage=Some((100.0*(delta.saturating_sub(now.0.saturating_sub(self.last.0)))as f64/delta as f64).clamp(0.0,100.0));}self.last=now;}if !self.q.is_null()&&PdhCollectQueryData(self.q)==0{let read=|c:*mut c_void|{let mut v=PdhValue{status:0,value:0.0};if !c.is_null()&&PdhGetFormattedCounterValue(c,0x200|0x8000,std::ptr::null_mut(),&mut v)==0&&v.status<=1&&v.value.is_finite(){Some(v.value)}else{None}};s.cpu_freq=match(self.base,read(self.perf)){(Some(base),Some(perf))if perf>0.0=>Some((base*perf/100.0).round()),_=>read(self.freq)};if let Some(u)=read(self.utility){s.cpu_usage=Some(u.clamp(0.0,100.0).trunc());}}}}
}
impl Drop for Cpu{fn drop(&mut self){if !self.q.is_null(){unsafe{PdhCloseQuery(self.q);}}}}
fn hardware(s:&mut Sample)->Option<f64>{let mut base=None;if let Ok(w)=wmi::Client::connect("ROOT\\CIMV2"){if let Ok(v)=w.query("SELECT Name,MaxClockSpeed FROM Win32_Processor"){if let Some(c)=v.first(){s.cpu_name=c.get("Name").text().trim().into();base=c.get("MaxClockSpeed").number();}}if let Ok(v)=w.query("SELECT ConfiguredClockSpeed FROM Win32_PhysicalMemory"){s.memory_freq=v.iter().filter_map(|r|r.get("ConfiguredClockSpeed").number()).filter(|v|*v>0.0).min_by(|a,b|a.total_cmp(b));}}base}
fn worker(tx:Option<SampleMailbox>,diagnostic:Option<std::path::PathBuf>){let _apartment=wmi::Apartment::new();let mut s=Sample::default();let base=hardware(&mut s);let mut cpu=Cpu::new(base);let mut gpu=gpu::Sensors::new();let mut asus=asus::AsusSensors::new();let mut atk=atk::Atk::new();let mut count=0;loop{let interval=if diagnostic.is_some(){1}else{settings::REFRESH_SECONDS.load(std::sync::atomic::Ordering::Relaxed)};let started=Instant::now();s.cpu_temp=None;s.cpu_voltage=None;cpu.read(&mut s);read_memory(&mut s);gpu.begin_sample(&mut s);if let Ok(ref mut a)=atk {a.read(&mut s);}gpu.read(&mut s);if let Ok(ref mut a)=asus {a.read(&mut s);}let asus_status=if atk.as_ref().is_ok_and(|a|a.has_temperature()) {atk.as_ref().unwrap().status()} else {match &asus {Ok(a)=>a.status(),Err(e)=>e.clone()}};s.status=format!("Live · {} second refresh · {}",interval,asus_status);if let Some(e)=gpu.error(){s.status.push_str(&format!(" · NVIDIA: {e}"));}if let Some(ref path)=diagnostic{if count==2{let json=sample_json(&s);let mut detail=format!("{}\n\n{}\n",json,match &asus {Ok(a)=>a.diagnostics(),Err(e)=>e.clone()});detail.push_str(&gpu.diagnostics());detail.push_str(&format!("\n{}",match &atk {Ok(a)=>a.diagnostics(),Err(e)=>e.clone()}));let _=std::fs::write(path,detail);break;}}if let Some(ref sender)=tx{if !sender.connected(){break;}history::record(s.cpu_temp,s.gpu_temp);sender.publish(s.clone());}count+=1;thread::sleep(Duration::from_secs(interval).saturating_sub(started.elapsed()).max(Duration::from_millis(100)));}}
fn escaped(s:&str)->String{s.replace('\\',"\\\\").replace('"',"\\\"").replace('\n',"\\n").replace('\r',"\\r")}
fn sample_json(s:&Sample)->String{fn n(v:Option<f64>)->String{v.filter(|v|v.is_finite()).map(|v|format!("{v:.2}")).unwrap_or("null".into())}format!("{{\n  \"cpu_name\":\"{}\",\n  \"gpu_name\":\"{}\",\n  \"cpu_frequency_mhz\":{},\n  \"cpu_usage_percent\":{},\n  \"memory_frequency_mts\":{},\n  \"cpu_temperature_c\":{},\n  \"cpu_voltage_mv\":{},\n  \"gpu_frequency_mhz\":{},\n  \"gpu_usage_percent\":{},\n  \"gpu_memory_frequency_mhz\":{},\n  \"gpu_temperature_c\":{},\n  \"gpu_voltage_mv\":{},\n  \"gpu_max_tgp_w\":{},\n  \"status\":\"{}\"\n}}",escaped(&s.cpu_name),escaped(&s.gpu_name),n(s.cpu_freq),n(s.cpu_usage),n(s.memory_freq),n(s.cpu_temp),n(s.cpu_voltage),n(s.gpu_freq),n(s.gpu_usage),n(s.gpu_memory_freq),n(s.gpu_temp),n(s.gpu_voltage),n(s.gpu_max_tgp),escaped(&s.status))}
fn main(){let args:Vec<_>=std::env::args_os().collect();if args.get(1).is_some_and(|a|a=="--fps-check"){if let Some(path)=args.get(2){fps::diagnostics(std::path::Path::new(path));}return;}if args.get(1).is_some_and(|a|a=="--diagnostics"){let path=args.get(2).map(std::path::PathBuf::from).unwrap_or("diagnostics.txt".into());worker(None,Some(path));return;}let Some(_instance)=Instance::open()else{if !args.iter().any(|a|a=="--startup"){ui::restore_existing();}return;};settings::Settings::load().publish();let fps_thread=fps::start();let rx=SampleMailbox::default();let tx=rx.clone();thread::spawn(move||worker(Some(tx),None));if let Err(e)=ui::run(rx){let _=std::fs::write(std::env::temp_dir().join("quiettherma-error.txt"),e);}fps::shutdown(fps_thread);}
#[cfg(test)]mod handoff_tests{
 use super::*;
 #[test]fn stalled_ui_receives_latest_snapshot_without_backlog(){let reader=SampleMailbox::default();let writer=reader.clone();for temperature in 0..10000{writer.publish(Sample{cpu_temp:Some(temperature as f64),..Default::default()});}assert_eq!(reader.take().unwrap().cpu_temp,Some(9999.0));assert!(reader.take().is_none());assert!(writer.connected());drop(reader);assert!(!writer.connected());}
}




