//! Lazy native Processes page. A sleeping worker and one replaceable snapshot.
use std::{ffi::c_void,ptr,sync::{Arc,Mutex,Condvar,atomic::{AtomicU64,Ordering}},thread::{self,JoinHandle},time::Duration};
#[path="process_data.rs"]mod data;
#[path="process_apps.rs"]mod apps;
#[path="process_groups.rs"]mod groups;
use data::{Snapshot,Sampler};use crate::settings::controls::{self,Theme};
type H=*mut c_void;
#[repr(C)]struct Class{size:u32,style:u32,proc:Option<unsafe extern "system" fn(H,u32,usize,isize)->isize>,extra:i32,window_extra:i32,instance:H,icon:H,cursor:H,background:H,menu:*const u16,name:*const u16,small_icon:H}
#[repr(C)]#[derive(Default,Clone,Copy)]struct Rect{left:i32,top:i32,right:i32,bottom:i32}
#[repr(C)]struct Paint{dc:H,erase:i32,rect:Rect,restore:i32,incremental:i32,reserved:[u8;32]}

#[link(name="kernel32")]extern "system"{fn GetModuleHandleW(name:*const u16)->H;}
#[link(name="user32")]extern "system"{
 fn RegisterClassExW(c:*const Class)->u16;fn LoadCursorW(instance:H,name:*const u16)->H;fn CreateWindowExW(ex:u32,class:*const u16,title:*const u16,style:u32,x:i32,y:i32,w:i32,h:i32,parent:H,menu:H,instance:H,param:H)->H;
 fn GetDpiForWindow(h:H)->u32;fn GetClientRect(h:H,r:*mut Rect)->i32;fn FillRect(dc:H,r:*const Rect,b:H)->i32;fn DrawTextW(dc:H,t:*const u16,n:i32,r:*mut Rect,flags:u32)->i32;
 fn BeginPaint(h:H,p:*mut Paint)->H;fn EndPaint(h:H,p:*const Paint)->i32;fn DefWindowProcW(h:H,m:u32,w:usize,l:isize)->isize;fn InvalidateRect(h:H,r:*const Rect,erase:i32)->i32;
 fn GetWindowLongPtrW(h:H,n:i32)->isize;fn SetWindowLongPtrW(h:H,n:i32,v:isize)->isize;fn SendMessageW(h:H,m:u32,w:usize,l:isize)->isize;fn PostMessageW(h:H,m:u32,w:usize,l:isize)->i32;
 fn SetWindowPos(h:H,after:H,x:i32,y:i32,w:i32,height:i32,flags:u32)->i32;fn SetFocus(h:H)->H;fn GetFocus()->H;fn ShowWindow(h:H,command:i32)->i32;fn GetWindowTextW(h:H,text:*mut u16,n:i32)->i32;
 fn MessageBoxW(h:H,text:*const u16,title:*const u16,flags:u32)->i32;fn SetCapture(h:H)->H;fn ReleaseCapture()->i32;
}
#[link(name="gdi32")]extern "system"{fn CreateCompatibleDC(dc:H)->H;fn CreateCompatibleBitmap(dc:H,w:i32,h:i32)->H;fn DeleteDC(dc:H)->i32;fn SelectObject(dc:H,obj:H)->H;fn DeleteObject(obj:H)->i32;fn BitBlt(dst:H,x:i32,y:i32,w:i32,h:i32,src:H,sx:i32,sy:i32,op:u32)->i32;fn IntersectClipRect(dc:H,l:i32,t:i32,r:i32,b:i32)->i32;}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
const READY:u32=0x8021;
struct Control{active:bool,stop:bool,generation:u64,pending:Option<Result<Snapshot,String>>,icons:Vec<Arc<apps::App>>}
struct Shared{control:Mutex<Control>,wake:Condvar,samples:AtomicU64}
struct Worker{shared:Arc<Shared>,thread:Option<JoinHandle<()>>}
impl Worker{
 fn new(window:H)->Self{let shared=Arc::new(Shared{control:Mutex::new(Control{active:false,stop:false,generation:0,pending:None,icons:Vec::new()}),wake:Condvar::new(),samples:AtomicU64::new(0)});let s=shared.clone();let target=window as usize;
  let worker=thread::spawn(move||{let mut sampler=None;loop{
   let mut control=s.control.lock().unwrap_or_else(|e|e.into_inner());
   while !control.active&&!control.stop{drop(control);sampler=None;control=s.control.lock().unwrap_or_else(|e|e.into_inner());if !control.active&&!control.stop{control=s.wake.wait(control).unwrap_or_else(|e|e.into_inner());}}
   if control.stop{break;}let generation=control.generation;let icons=std::mem::take(&mut control.icons);drop(control);
   let sampler=sampler.get_or_insert_with(Sampler::new);sampler.resolve(icons);let result=sampler.sample();s.samples.fetch_add(1,Ordering::Relaxed);
   let mut control=s.control.lock().unwrap_or_else(|e|e.into_inner());if control.stop{break;}if control.active&&control.generation==generation{control.pending=Some(result);unsafe{PostMessageW(target as H,READY,0,0);}}
   let _=s.wake.wait_timeout_while(control,Duration::from_secs(1),|c|c.active&&!c.stop&&c.generation==generation).unwrap_or_else(|e|e.into_inner());
  }});Self{shared,thread:Some(worker)}
 }
 fn active(&self,on:bool){let mut c=self.shared.control.lock().unwrap_or_else(|e|e.into_inner());if c.active!=on{c.active=on;c.generation+=1;c.pending=None;c.icons.clear();self.shared.wake.notify_one();}}
 fn icons(&self,icons:Vec<Arc<apps::App>>){let mut c=self.shared.control.lock().unwrap_or_else(|e|e.into_inner());if c.active{c.icons=icons;}}
 fn take(&self)->Option<Result<Snapshot,String>>{self.shared.control.lock().unwrap_or_else(|e|e.into_inner()).pending.take()}
}
impl Drop for Worker{fn drop(&mut self){{let mut c=self.shared.control.lock().unwrap_or_else(|e|e.into_inner());c.stop=true;c.pending=None;self.shared.wake.notify_one();}if let Some(t)=self.thread.take(){let _=t.join();}}}
#[path="process_view.rs"]mod view;
pub use view::{create,active};
