//! Shared, bounded app metadata. Local executable icons are loaded off the UI thread.
use std::{collections::{HashMap,HashSet},ffi::{c_void,c_char},ptr,sync::{Arc,Weak,OnceLock}};
use super::data::Row;
type H=*mut c_void;
pub type Key=(u32,u64);
#[derive(Debug)]pub struct Icon(usize);
impl Icon{pub fn handle(&self)->H{self.0 as H}}
impl Drop for Icon{fn drop(&mut self){if self.0!=0{unsafe{DestroyIcon(self.0 as H);}}}}
#[derive(Debug)]pub struct App{pub path:String,pub normalized:String,pub fallback:String,pub application_id:String,pub details:OnceLock<Details>}
#[derive(Debug)]pub struct Details{pub label:String,pub icon:Icon}
impl App{pub fn label(&self)->&str{self.details.get().map(|d|d.label.as_str()).unwrap_or(&self.fallback)}pub fn icon(&self)->Option<H>{self.details.get().map(|d|d.icon.handle()).filter(|h|!h.is_null())}}
#[link(name="kernel32")]extern "system"{fn OpenProcess(access:u32,inherit:i32,pid:u32)->H;fn CloseHandle(h:H)->i32;fn QueryFullProcessImageNameW(h:H,flags:u32,name:*mut u16,size:*mut u32)->i32;fn LoadLibraryExW(name:*const u16,file:H,flags:u32)->H;fn GetProcAddress(h:H,name:*const c_char)->H;fn FreeLibrary(h:H)->i32;}
#[link(name="user32")]extern "system"{fn EnumWindows(callback:unsafe extern "system" fn(H,isize)->i32,value:isize)->i32;fn GetWindowThreadProcessId(h:H,pid:*mut u32)->u32;fn IsWindowVisible(h:H)->i32;fn GetWindow(h:H,command:u32)->H;fn DestroyIcon(h:H)->i32;}
#[link(name="shell32")]extern "system"{fn ExtractIconExW(path:*const u16,index:i32,large:*mut H,small:*mut H,count:u32)->u32;}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
#[link(name="kernel32")]extern "system"{fn GetApplicationUserModelId(process:H,length:*mut u32,id:*mut u16)->i32;fn GetProcessInformation(process:H,class:u32,value:H,size:u32)->i32;}
#[repr(C)]struct Guid{a:u32,b:u16,c:u16,d:[u8;8]}
#[link(name="shell32")]extern "system"{fn SHCreateItemFromParsingName(name:*const u16,context:H,iid:*const Guid,item:*mut H)->i32;}
#[link(name="ole32")]extern "system"{fn CoInitializeEx(reserved:H,flags:u32)->i32;fn CoUninitialize();fn CoTaskMemFree(value:H);}
fn application_id(pid:u32)->String{unsafe{let h=OpenProcess(0x1000,0,pid);if h.is_null(){return String::new();}let mut id=[0u16;512];let mut n=id.len()as u32;let result=GetApplicationUserModelId(h,&mut n,id.as_mut_ptr());CloseHandle(h);if result==0&&n>0&&n<=id.len()as u32{String::from_utf16_lossy(&id[..n as usize-1])}else{String::new()}}}
// Resolve the registered Windows app name, including localized ms-resource values.
// This only runs for visible-row metadata requests on the collector thread.
fn registered_name(id:&str)->Option<String>{unsafe{
 if id.is_empty(){return None;}let init=CoInitializeEx(ptr::null_mut(),0);if init<0{return None;}struct Com;impl Drop for Com{fn drop(&mut self){unsafe{CoUninitialize();}}}let _com=Com;
 let iid=Guid{a:0x43826d1e,b:0xe718,c:0x42ee,d:[0xbc,0x55,0xa1,0xe2,0x61,0xc3,0x7b,0xfe]};let mut item=ptr::null_mut();if SHCreateItemFromParsingName(wide(&format!("shell:AppsFolder\\{id}")).as_ptr(),ptr::null_mut(),&iid,&mut item)<0||item.is_null(){return None;}
 let table=*(item as *const *const usize);let display:unsafe extern "system" fn(H,u32,*mut *mut u16)->i32=std::mem::transmute(*table.add(5));let release:unsafe extern "system" fn(H)->u32=std::mem::transmute(*table.add(2));let mut value=ptr::null_mut();let result=display(item,0,&mut value);release(item);if result<0||value.is_null(){return None;}
 let mut n=0;while n<512&&*value.add(n)!=0{n+=1;}let name=String::from_utf16_lossy(std::slice::from_raw_parts(value,n));CoTaskMemFree(value.cast());let name=name.trim();if name.is_empty()||n==512{None}else{Some(name.to_owned())}
}}
fn executable(pid:u32)->String{unsafe{let h=OpenProcess(0x1000,0,pid);if h.is_null(){return String::new();}let mut text=[0u16;2048];let mut count=text.len()as u32;let ok=QueryFullProcessImageNameW(h,0,text.as_mut_ptr(),&mut count);CloseHandle(h);if ok!=0{String::from_utf16_lossy(&text[..count as usize])}else{String::new()}}}
unsafe extern "system" fn window(h:H,context:isize)->i32{unsafe{if IsWindowVisible(h)!=0{let mut pid=0;GetWindowThreadProcessId(h,&mut pid);(*(context as *mut HashSet<u32>)).insert(pid);}1}}
#[derive(Default)]pub struct Cache{processes:HashMap<Key,Arc<App>>,apps:HashMap<String,Weak<App>>,loaded:usize}
impl Cache{
 pub fn enrich(&mut self,rows:&mut [Row]){let alive:HashSet<Key>=rows.iter().map(|r|(r.pid,r.created)).collect();self.processes.retain(|k,_|alive.contains(k));self.apps.retain(|_,v|v.strong_count()>0);let mut windows:HashSet<u32>=HashSet::new();unsafe{EnumWindows(window,&mut windows as *mut _ as isize);}
  for row in rows{row.efficiency=efficiency(row.pid);row.window=windows.contains(&row.pid);let key=(row.pid,row.created);let app=self.processes.entry(key).or_insert_with(||{let path=executable(row.pid);let normalized=path.to_lowercase();if !path.is_empty(){if let Some(app)=self.apps.get(&normalized).and_then(Weak::upgrade){return app;}}
   let app=Arc::new(App{path,normalized:normalized.clone(),fallback:row.name.strip_suffix(".exe").unwrap_or(&row.name).to_string(),application_id:application_id(row.pid),details:OnceLock::new()});if !normalized.is_empty(){self.apps.insert(normalized,Arc::downgrade(&app));}app
  });row.app=Some(app.clone());}
 }
 pub fn resolve(&mut self,requests:Vec<Arc<App>>){for app in requests.into_iter().take(24){if app.details.get().is_some(){continue;}let details=if self.loaded<128&&!app.path.is_empty()&&!app.path.starts_with("\\\\"){self.loaded+=1;let path=wide(&app.path);let mut icon=ptr::null_mut();unsafe{ExtractIconExW(path.as_ptr(),0,ptr::null_mut(),&mut icon,1);}Details{label:registered_name(&app.application_id).or_else(||description(&path)).unwrap_or_else(||app.fallback.clone()),icon:Icon(icon as usize)}}else{Details{label:app.fallback.clone(),icon:Icon(0)}};let _=app.details.set(details);}}
}
fn description(path:&[u16])->Option<String>{unsafe{
 type Size=unsafe extern "system" fn(*const u16,*mut u32)->u32;type Get=unsafe extern "system" fn(*const u16,u32,u32,H)->i32;type Query=unsafe extern "system" fn(H,*const u16,*mut H,*mut u32)->i32;
 let library=LoadLibraryExW(wide("version.dll").as_ptr(),ptr::null_mut(),0x800);if library.is_null(){return None;}struct Module(H);impl Drop for Module{fn drop(&mut self){unsafe{FreeLibrary(self.0);}}}let _module=Module(library);
 let size=GetProcAddress(library,b"GetFileVersionInfoSizeW\0".as_ptr().cast());let get=GetProcAddress(library,b"GetFileVersionInfoW\0".as_ptr().cast());let query=GetProcAddress(library,b"VerQueryValueW\0".as_ptr().cast());if size.is_null()||get.is_null()||query.is_null(){return None;}let size:Size=std::mem::transmute(size);let get:Get=std::mem::transmute(get);let query:Query=std::mem::transmute(query);
 let bytes=size(path.as_ptr(),ptr::null_mut());if bytes==0||bytes>1024*1024{return None;}let mut buffer=vec![0u64;(bytes as usize+7)/8];let block=buffer.as_mut_ptr().cast();if get(path.as_ptr(),0,bytes,block)==0{return None;}
 let(mut value,mut length)=(ptr::null_mut(),0);let mut language=0x0409;let mut codepage=0x04b0;
 if query(block,wide("\\VarFileInfo\\Translation").as_ptr(),&mut value,&mut length)!=0&&length>=4{let pair=std::slice::from_raw_parts(value as *const u16,2);language=pair[0];codepage=pair[1];}
 let key=wide(&format!("\\StringFileInfo\\{language:04x}{codepage:04x}\\FileDescription"));if query(block,key.as_ptr(),&mut value,&mut length)==0||length==0||length>512{return None;}
 let start=block as usize;let address=value as usize;if address<start||address.checked_add(length as usize*2).is_none_or(|end|end>start+bytes as usize)||address%2!=0{return None;}let raw=std::slice::from_raw_parts(value as *const u16,length as usize);let text=String::from_utf16_lossy(&raw[..raw.iter().position(|v|*v==0).unwrap_or(raw.len())]);let text=text.trim();if text.is_empty(){None}else{Some(text.to_string())}
}}

#[repr(C)]struct Throttling{version:u32,control:u32,state:u32}
fn efficiency(pid:u32)->bool{unsafe{let h=OpenProcess(0x1000,0,pid);if h.is_null(){return false;}let mut state=Throttling{version:1,control:0,state:0};let ok=GetProcessInformation(h,4,(&mut state as *mut Throttling).cast(),12)!=0;CloseHandle(h);ok&&state.control&state.state&1!=0}}