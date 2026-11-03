//! Local shortcut recording; no keyboard hooks or polling.
use std::{ffi::c_void,ptr};
use crate::hotkey::{self,Shortcut};
use crate::settings::controls;
type H=*mut c_void;
pub const CAPTURE_MESSAGE:u32=0x8009;
pub const PICKED_MESSAGE:u32=0x800a;
#[repr(C)] #[derive(Default,Clone,Copy)] struct Rect{left:i32,top:i32,right:i32,bottom:i32}
#[repr(C)] struct Paint{dc:H,erase:i32,rect:Rect,restore:i32,incremental:i32,reserved:[u8;32]}
#[repr(C)] struct Point{x:i32,y:i32}
#[repr(C)] struct Message{window:H,message:u32,w:usize,l:isize,time:u32,point:Point,private:u32}
#[repr(C)] struct WindowClass{size:u32,style:u32,proc:Option<unsafe extern "system" fn(H,u32,usize,isize)->isize>,class_extra:i32,window_extra:i32,instance:H,icon:H,cursor:H,background:H,menu:*const u16,class:*const u16,small_icon:H}
#[link(name="user32")] extern "system"{
 fn RegisterClassExW(c:*const WindowClass)->u16;fn LoadCursorW(instance:H,name:*const u16)->H;
 fn DefWindowProcW(h:H,m:u32,w:usize,l:isize)->isize;fn GetWindowLongPtrW(h:H,index:i32)->isize;fn SetWindowLongPtrW(h:H,index:i32,value:isize)->isize;
 fn GetParent(h:H)->H;fn SetFocus(h:H)->H;fn GetFocus()->H;fn GetKeyState(key:i32)->i16;
 fn SendMessageW(h:H,m:u32,w:usize,l:isize)->isize;fn SetWindowTextW(h:H,text:*const u16)->i32;
 fn InvalidateRect(h:H,r:*const Rect,erase:i32)->i32;fn GetClientRect(h:H,r:*mut Rect)->i32;fn GetDpiForWindow(h:H)->u32;
 fn BeginPaint(h:H,p:*mut Paint)->H;fn EndPaint(h:H,p:*const Paint)->i32;fn DrawTextW(dc:H,text:*const u16,count:i32,r:*mut Rect,flags:u32)->i32;
}
#[link(name="kernel32")] extern "system"{fn GetModuleHandleW(name:*const u16)->H;}
#[link(name="gdi32")] extern "system"{fn SelectObject(dc:H,object:H)->H;fn GetStockObject(index:i32)->H;}
struct Pending{key:u32,shortcut:Option<Shortcut>}
struct Picker{current:Option<Shortcut>,pending:Option<Pending>,recording:bool,font:H,text:String,error:bool}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
unsafe fn state(h:H)->*mut Picker{unsafe{GetWindowLongPtrW(h,-21)as *mut Picker}}
pub unsafe fn register(){unsafe{
 let name=wide("QuietThermaHotkey");let c=WindowClass{size:std::mem::size_of::<WindowClass>()as u32,style:3,proc:Some(window_proc),class_extra:0,window_extra:0,instance:GetModuleHandleW(ptr::null()),icon:ptr::null_mut(),cursor:LoadCursorW(ptr::null_mut(),32649usize as *const u16),background:ptr::null_mut(),menu:ptr::null(),class:name.as_ptr(),small_icon:ptr::null_mut()};RegisterClassExW(&c);
}}
unsafe fn refresh(h:H){unsafe{
 let p=state(h);if p.is_null(){return;}SetWindowTextW(h,wide(&(*p).text).as_ptr());InvalidateRect(h,ptr::null(),0);
}}
pub unsafe fn set(h:H,shortcut:Option<Shortcut>){unsafe{
 let p=state(h);if p.is_null(){return;}(*p).current=shortcut;
 if !(*p).recording{(*p).text=hotkey::label(shortcut);(*p).error=false;refresh(h);}
}}
unsafe fn begin(h:H){unsafe{
 let p=state(h);if p.is_null()||(*p).recording{return;}SetFocus(h);(*p).recording=true;(*p).pending=None;(*p).error=false;(*p).text="Press shortcut…".into();refresh(h);
 SendMessageW(GetParent(h),CAPTURE_MESSAGE,1,h as isize);
}}
unsafe fn cancel(h:H){unsafe{
 let p=state(h);if p.is_null()||!(*p).recording{return;}(*p).recording=false;(*p).pending=None;(*p).error=false;(*p).text=hotkey::label((*p).current);refresh(h);
 SendMessageW(GetParent(h),CAPTURE_MESSAGE,0,h as isize);
}}
fn modifier_key(key:u32)->bool{matches!(key,0x10|0x11|0x12|0x5b|0x5c|0xa0..=0xa5)}
unsafe fn modifiers()->u32{unsafe{
 let down=|key|GetKeyState(key)<0;
 (if down(0x12){1}else{0})|(if down(0x11){2}else{0})|(if down(0x10){4}else{0})|(if down(0x5b)||down(0x5c){8}else{0})
}}
unsafe fn key_down(h:H,key:u32,repeated:bool){unsafe{
 let p=state(h);if p.is_null(){return;}
 if !(*p).recording{if !repeated&&matches!(key,0x0d|0x20){begin(h);}else if !repeated&&key==0x1b{SendMessageW(GetParent(h),0x111,2,0);}return;}
 if key==0x1b||key==0x09{cancel(h);return;}if modifier_key(key)||repeated{return;}
 (*p).pending=None;let mods=modifiers();
 let picked=if mods==0&&matches!(key,0x08|0x2e){Ok(None)}else{hotkey::decode(Shortcut{modifiers:mods,key}.encode())};
 match picked{
  Ok(shortcut)=>{(*p).pending=Some(Pending{key,shortcut});(*p).error=false;(*p).text=if shortcut.is_none(){"Release to clear".into()}else{format!("{} · release to set",hotkey::label(shortcut))};},
  Err(message)=>{(*p).error=true;(*p).text=if key==0x7b{"F12 is reserved by Windows".into()}else if message.starts_with("Use Ctrl"){"Add Ctrl, Alt, Shift or Win".into()}else if message.starts_with("Choose a letter"){"Choose a letter, number or F-key".into()}else{message.chars().take(38).collect()};}
 }refresh(h);
}}
unsafe fn key_up(h:H,key:u32){unsafe{
 let p=state(h);if p.is_null()||!(*p).recording{return;}
 if (*p).pending.as_ref().map(|v|v.key)!=Some(key){return;}
 let picked=(*p).pending.take().unwrap().shortcut;
 (*p).recording=false;(*p).current=picked;(*p).error=false;(*p).text=hotkey::label(picked);refresh(h);
 let parent=GetParent(h);SendMessageW(parent,PICKED_MESSAGE,picked.map(|v|v.encode()).unwrap_or(0)as usize,h as isize);
 SendMessageW(parent,CAPTURE_MESSAGE,0,h as isize);
}}
unsafe fn draw(h:H,dc:H){unsafe{
 let p=state(h);if p.is_null(){return;}let mut r=Rect::default();GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96)as i32;let s=|v|v*dpi/96;
 controls::rounded(dc,0,0,r.right,r.bottom,0,controls::CARD,controls::CARD);
 let border=if (*p).error{0x7d91e3}else if (*p).recording||GetFocus()==h{0x7ed8ee}else{0x3b3430};
 controls::rounded(dc,0,0,r.right,r.bottom,s(10),controls::FIELD,border);
 let font=if (*p).font.is_null(){GetStockObject(17)}else{(*p).font};let old=SelectObject(dc,font);
 controls::text_colors(dc,if (*p).error{0x7d91e3}else if (*p).recording{0x7ed8ee}else{0xeee9e6},controls::FIELD);
 let mut tr=Rect{left:s(10),top:0,right:r.right-s(10),bottom:r.bottom};DrawTextW(dc,wide(&(*p).text).as_ptr(),-1,&mut tr,0x8824);SelectObject(dc,old);
}}
unsafe extern "system" fn window_proc(h:H,m:u32,w:usize,l:isize)->isize{unsafe{
 if m==0x81{let p=Box::new(Picker{current:None,pending:None,recording:false,font:ptr::null_mut(),text:hotkey::label(None),error:false});SetWindowLongPtrW(h,-21,Box::into_raw(p)as isize);}
 let p=state(h);if p.is_null(){return DefWindowProcW(h,m,w,l);}
 match m{
  1=>{refresh(h);0},
  0x30=>{(*p).font=w as H;if l!=0{InvalidateRect(h,ptr::null(),0);}0},0x31=>(*p).font as isize,
  0xc=>{let result=DefWindowProcW(h,m,w,l);InvalidateRect(h,ptr::null(),0);result},
  0x201|0xf5=>{begin(h);0},
  0x100|0x104=>{key_down(h,w as u32,l&(1<<30)!=0);0},
  0x101|0x105=>{key_up(h,w as u32);0},0x102|0x106|0x103|0x107=>0,
  0x87=>{if w==0x09||(l!=0&&(*(l as *const Message)).w==0x09){0}else{4}},
  7=>{InvalidateRect(h,ptr::null(),0);0},8=>{cancel(h);InvalidateRect(h,ptr::null(),0);0},
  0x18 if w==0=>{cancel(h);DefWindowProcW(h,m,w,l)},0xa if w==0=>{cancel(h);DefWindowProcW(h,m,w,l)},
  0xf=>{let mut paint:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut paint);draw(h,dc);EndPaint(h,&paint);0},
  0x317|0x318 if w!=0=>{draw(h,w as H);0},0x14=>1,
  0x82=>{cancel(h);SetWindowLongPtrW(h,-21,0);drop(Box::from_raw(p));DefWindowProcW(h,m,w,l)},
  _=>DefWindowProcW(h,m,w,l)
 }
}}
