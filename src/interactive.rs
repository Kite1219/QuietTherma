//! Interactive miniature monitor and a compact native slider.
use super::*;
use std::time::{Instant,Duration};
#[link(name="user32")]extern "system"{
 fn SetCapture(h:H)->H;fn ReleaseCapture()->i32;fn GetCapture()->H;fn GetParent(h:H)->H;
 fn InvalidateRect(h:H,r:*const Rect,erase:i32)->i32;fn DrawTextW(dc:H,text:*const u16,count:i32,r:*mut Rect,flags:u32)->i32;
 fn GetPropW(h:H,name:*const u16)->H;fn SetPropW(h:H,name:*const u16,value:H)->i32;fn RemovePropW(h:H,name:*const u16)->H;
 fn GetDC(h:H)->H;fn ReleaseDC(h:H,dc:H)->i32;fn IsWindowVisible(h:H)->i32;
}
#[link(name="gdi32")]extern "system"{
 fn CreateFontW(h:i32,w:i32,e:i32,o:i32,weight:i32,italic:u32,underline:u32,strike:u32,charset:u32,out:u32,clip:u32,quality:u32,family:u32,face:*const u16)->H;
 fn SelectObject(dc:H,obj:H)->H;fn DeleteObject(obj:H)->i32;
}

pub const PREVIEW_CHANGED:u32=0x8005;
#[repr(C)]struct ChooseColor{size:u32,parent:H,instance:H,result:u32,colors:*mut u32,flags:u32,data:isize,hook:H,template:*const u16}
#[link(name="kernel32")]extern "system"{fn LoadLibraryW(name:*const u16)->H;fn GetProcAddress(module:H,name:*const std::ffi::c_char)->H;fn FreeLibrary(module:H)->i32;}
pub unsafe fn choose_color(parent:H,color:u32)->Option<u32>{unsafe{
 let module=LoadLibraryW(wide("comdlg32.dll").as_ptr());if module.is_null(){return None;}let address=GetProcAddress(module,b"ChooseColorW\0".as_ptr().cast());
 if address.is_null(){FreeLibrary(module);return None;}let chooser:unsafe extern "system" fn(*mut ChooseColor)->i32=std::mem::transmute(address);
 let mut colors=[0x7ed8ee;16];let mut data=ChooseColor{size:std::mem::size_of::<ChooseColor>()as u32,parent,instance:ptr::null_mut(),result:color,colors:colors.as_mut_ptr(),flags:3,data:0,hook:ptr::null_mut(),template:ptr::null()};
 let result=if chooser(&mut data)!=0{Some(data.result)}else{None};FreeLibrary(module);result
}}
struct Preview{parent:H,config:Settings,font:H,font_size:i32,font_key:Option<(u32,i32,usize,i32,i32,usize)>,dragging:bool,grab:(i32,i32),saved:Instant}
impl Drop for Preview{fn drop(&mut self){unsafe{if !self.font.is_null(){DeleteObject(self.font);}}}}
pub unsafe fn register(){unsafe{
 let instance=GetModuleHandleW(ptr::null());
 for (name,proc) in [("QuietThermaSlider",slider_proc as unsafe extern "system" fn(H,u32,usize,isize)->isize),("QuietThermaPreview",preview_proc)]{
  let name=wide(name);let c=WndClass{size:std::mem::size_of::<WndClass>()as u32,style:3,proc:Some(proc),class_extra:0,window_extra:0,instance,icon:ptr::null_mut(),cursor:LoadCursorW(ptr::null_mut(),32649usize as *const u16),background:ptr::null_mut(),menu:ptr::null(),class:name.as_ptr(),small_icon:ptr::null_mut()};RegisterClassExW(&c);
 }
}}
pub unsafe fn set_preview(h:H,config:Settings){unsafe{let p=GetWindowLongPtrW(h,-21)as *mut Preview;if !p.is_null(){(*p).config=config;InvalidateRect(h,ptr::null(),0);}}}
pub unsafe fn position(h:H)->Option<(f64,f64)>{unsafe{let p=GetWindowLongPtrW(h,-21)as *mut Preview;if p.is_null(){None}else{(*p).config.overlay_position}}}
fn coords(l:isize)->(i32,i32){((l as u16 as i16)as i32,((l>>16)as u16 as i16)as i32)}
unsafe fn font(h:H,size:i32,face:&str)->H{unsafe{let dpi=GetDpiForWindow(h).max(96);CreateFontW(-size*dpi as i32/96,0,0,0,500,0,0,0,1,0,0,5,0,wide(face).as_ptr())}}
unsafe fn slider_draw(h:H,dc:H){unsafe{
 let mut r=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96);let s=|n|n*dpi as i32/96;
 controls::rounded(dc,0,0,r.right,r.bottom,0,controls::CARD,controls::CARD);
 let value=GetWindowLongPtrW(h,-21).clamp(12,48)as i32;let end=(r.right-s(48)).max(s(10));let x=s(8)+(end-s(8))*(value-12)/36;let y=r.bottom/2;
 controls::rounded(dc,s(8),y-s(2),end,y+s(2),s(4),0x504840,0x504840);controls::rounded(dc,s(8),y-s(2),x.max(s(9)),y+s(2),s(4),0x7ed8ee,0x7ed8ee);
 controls::rounded(dc,x-s(6),y-s(6),x+s(6),y+s(6),s(12),0x7ed8ee,0x7ed8ee);
 let old=SelectObject(dc,GetPropW(h,wide("Font").as_ptr()));controls::text_colors(dc,0xeee9e6,controls::CARD);let text=wide(&value.to_string());let mut tr=Rect{left:end+s(10),top:0,right:r.right,bottom:r.bottom};DrawTextW(dc,text.as_ptr(),-1,&mut tr,0x824);SelectObject(dc,old);
}}
unsafe fn slider_value(h:H,value:i32){unsafe{let v=value.clamp(12,48);if GetWindowLongPtrW(h,-21)==v as isize{return;}SetWindowLongPtrW(h,-21,v as isize);SetWindowTextW(h,wide(&v.to_string()).as_ptr());InvalidateRect(h,ptr::null(),0);SendMessageW(GetParent(h),0x114,5,h as isize);}}
unsafe fn slide(h:H,x:i32){unsafe{let mut r=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96);let start=8*dpi as i32/96;let end=(r.right-48*dpi as i32/96).max(start+1);slider_value(h,12+((x-start)*36/(end-start)).clamp(0,36));}}
unsafe extern "system" fn slider_proc(h:H,m:u32,w:usize,l:isize)->isize{unsafe{
 match m{
  1=>{let mut text=[0u16;16];let n=GetWindowTextW(h,text.as_mut_ptr(),16);let v=String::from_utf16_lossy(&text[..n.max(0)as usize]).parse::<i32>().unwrap_or(18).clamp(12,48);SetWindowLongPtrW(h,-21,v as isize);0},
  0xc=>{let mut n=0;let p=l as *const u16;while n<16&&*p.add(n)!=0{n+=1;}if let Ok(v)=String::from_utf16_lossy(std::slice::from_raw_parts(p,n)).parse::<i32>(){SetWindowLongPtrW(h,-21,v.clamp(12,48)as isize);}InvalidateRect(h,ptr::null(),0);DefWindowProcW(h,m,w,l)},
  0x30=>{SetPropW(h,wide("Font").as_ptr(),w as H);0},0x31=>GetPropW(h,wide("Font").as_ptr())as isize,
  0x201=>{SetFocus(h);SetCapture(h);slide(h,coords(l).0);0},0x200 if GetCapture()==h=>{slide(h,coords(l).0);0},0x202=>{if GetCapture()==h{slide(h,coords(l).0);ReleaseCapture();}0},
  0x100=>{let old=GetWindowLongPtrW(h,-21)as i32;match w{0x25|0x28=>slider_value(h,old-1),0x26|0x27=>slider_value(h,old+1),0x24=>slider_value(h,12),0x23=>slider_value(h,48),_=>()}0},0x87=>1,
  0x405=>{slider_value(h,l as i32);0},
  0xf=>{let mut p:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut p);slider_draw(h,dc);EndPaint(h,&p);0},0x317|0x318 if w!=0=>{slider_draw(h,w as H);0},0x14=>1,
  0x82=>{RemovePropW(h,wide("Font").as_ptr());DefWindowProcW(h,m,w,l)},_=>DefWindowProcW(h,m,w,l)
 }
}}
unsafe fn preview_block(h:H,p:*mut Preview)->(Rect,String){unsafe{
 let dpi=GetDpiForWindow(h).max(96);let s=|n|n*dpi as i32/96;let mut r=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(h,&mut r);
 let sample=crate::ui::latest_sample();let text=crate::ui::osd_text(&(*p).config,sample.as_ref());
 let size=((*p).config.overlay_size*11/20).clamp(9,26);let face=(*p).config.overlay_font;let key=(dpi,size,face,r.right,r.bottom,text.lines().count());
 if (*p).font_key!=Some(key)||(*p).font.is_null(){let replacement=font(h,size,if face==1{"Consolas"}else{"Segoe UI"});if !replacement.is_null(){if !(*p).font.is_null(){DeleteObject((*p).font);}(*p).font=replacement;(*p).font_size=size;(*p).font_key=Some(key);}}
 let dc=GetDC(h);let old=SelectObject(dc,(*p).font);
 let mut measured=Rect{left:0,top:0,right:0,bottom:0};DrawTextW(dc,wide(&text).as_ptr(),-1,&mut measured,0xc00);
 let available_w=(r.right-s(26)).max(1);let available_h=(r.bottom-s(24)).max(1);
 if measured.right>available_w||measured.bottom>available_h{
  let factor=(available_w as f64/measured.right.max(1)as f64).min(available_h as f64/measured.bottom.max(1)as f64);
  let fitted=(((*p).font_size as f64*factor).floor()as i32).clamp(6,(*p).font_size.max(6));
  let replacement=font(h,fitted,if face==1{"Consolas"}else{"Segoe UI"});
  if !replacement.is_null(){SelectObject(dc,old);DeleteObject((*p).font);(*p).font=replacement;(*p).font_size=fitted;SelectObject(dc,replacement);measured=Rect{left:0,top:0,right:0,bottom:0};DrawTextW(dc,wide(&text).as_ptr(),-1,&mut measured,0xc00);}
 }
 SelectObject(dc,old);ReleaseDC(h,dc);
 let measured_height=measured.bottom-measured.top;
 let width=(measured.right-measured.left+s(14)).max(s(32)).min(r.right-s(12)).max(1);
 let height=(measured_height+s(12)).min(r.bottom-s(12)).max(1); let pos=(*p).config.overlay_position.unwrap_or_else(||{let c=(*p).config.overlay_corner;let (mw,mh)=crate::ui::monitor_size((*p).config.overlay_monitor);
        let actual_w=width*(*p).config.overlay_size/(*p).font_size.max(1);let actual_h=measured_height*(*p).config.overlay_size/(*p).font_size.max(1)+s(20);
        let mx=(s((*p).config.overlay_x)as f64/(mw-actual_w).max(1)as f64).clamp(0.0,1.0);let my=(s((*p).config.overlay_y)as f64/(mh-actual_h).max(1)as f64).clamp(0.0,1.0);
        (if c==1||c==3{1.0-mx}else{mx},if c>=2{1.0-my}else{my})});
 let x=s(6)+((r.right-s(12)-width)as f64*pos.0).round()as i32;let y=s(6)+((r.bottom-s(12)-height)as f64*pos.1).round()as i32;
 (Rect{left:x,top:y,right:x+width,bottom:y+height},text)
}}
unsafe fn preview_draw(h:H,dc:H,p:*mut Preview){unsafe{
 let mut r=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96);let s=|n|n*dpi as i32/96;
 controls::rounded(dc,0,0,r.right,r.bottom,0,controls::CARD,controls::CARD);controls::rounded(dc,0,0,r.right,r.bottom,s(12),0x2d2824,0x504840);
 let (mut rect,text)=preview_block(h,p);
 if text.is_empty(){controls::text_colors(dc,0xada39b,0x2d2824);let old=SelectObject(dc,(*p).font);DrawTextW(dc,wide("Select CPU, GPU, FPS or RAM").as_ptr(),-1,&mut r,0x825);SelectObject(dc,old);return;}
 controls::rounded(dc,rect.left,rect.top,rect.right,rect.bottom,s(6),if (*p).config.overlay_background{0x181818}else{0x2d2824},if (*p).dragging{0x7ed8ee}else{0x504840});
 let old=SelectObject(dc,(*p).font);rect.left+=s(7);rect.top+=s(6);let text=wide(&text);
 if (*p).config.overlay_outline{
  controls::text_colors(dc,(*p).config.outline_color(),0x2d2824);let edge=((dpi+48)/96).max(1)as i32;
  for (x,y) in [(-1,-1),(0,-1),(1,-1),(-1,0),(1,0),(-1,1),(0,1),(1,1)]{
   let mut border=Rect{left:rect.left+x*edge,top:rect.top+y*edge,right:rect.right+x*edge,bottom:rect.bottom+y*edge};
   DrawTextW(dc,text.as_ptr(),-1,&mut border,0x800);
  }
 }
 controls::text_colors(dc,(*p).config.color(),0x2d2824);DrawTextW(dc,text.as_ptr(),-1,&mut rect,0x800);SelectObject(dc,old);
}}
unsafe fn drag(h:H,p:*mut Preview,x:i32,y:i32,commit:bool){unsafe{
 let (b,_)=preview_block(h,p);let dpi=GetDpiForWindow(h).max(96);let margin=6*dpi as i32/96;let mut r=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(h,&mut r);
 let dx=(r.right-2*margin-(b.right-b.left)).max(1);let dy=(r.bottom-2*margin-(b.bottom-b.top)).max(1);
 (*p).config.overlay_position=Some((((x-(*p).grab.0-margin)as f64/dx as f64).clamp(0.0,1.0),((y-(*p).grab.1-margin)as f64/dy as f64).clamp(0.0,1.0)));
 InvalidateRect(h,ptr::null(),0);
 if commit||(*p).saved.elapsed()>=Duration::from_millis(50){(*p).saved=Instant::now();SendMessageW((*p).parent,PREVIEW_CHANGED,commit as usize,h as isize);}
}}
unsafe extern "system" fn preview_proc(h:H,m:u32,w:usize,l:isize)->isize{unsafe{
 if m==0x81{let state=Box::new(Preview{parent:(*(l as *const CreateStruct)).parent,config:Settings::load(),font:ptr::null_mut(),font_size:0,font_key:None,dragging:false,grab:(0,0),saved:Instant::now()});SetWindowLongPtrW(h,-21,Box::into_raw(state)as isize);}
 let p=GetWindowLongPtrW(h,-21)as *mut Preview;if p.is_null(){return DefWindowProcW(h,m,w,l);}
 match m{
  1=>{SetTimer(h,1,1000,ptr::null());0},
  0x201=>{let(x,y)=coords(l);let(b,_)=preview_block(h,p);(*p).grab=if x>=b.left&&x<=b.right&&y>=b.top&&y<=b.bottom{(x-b.left,y-b.top)}else{((b.right-b.left)/2,(b.bottom-b.top)/2)};(*p).dragging=true;SetCapture(h);drag(h,p,x,y,true);0},
  0x200 if (*p).dragging=>{let(x,y)=coords(l);drag(h,p,x,y,false);0},
  0x202=>{if (*p).dragging{(*p).dragging=false;ReleaseCapture();let(x,y)=coords(l);drag(h,p,x,y,true);}0},
  0x215=>{(*p).dragging=false;0},0x113=>{if IsWindowVisible(h)!=0{InvalidateRect(h,ptr::null(),0);}0},
  0xf=>{let mut paint:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut paint);preview_draw(h,dc,p);EndPaint(h,&paint);0},
  0x317|0x318 if w!=0=>{preview_draw(h,w as H,p);0},0x14=>1,
  0x82=>{KillTimer(h,1);SetWindowLongPtrW(h,-21,0);drop(Box::from_raw(p));DefWindowProcW(h,m,w,l)},_=>DefWindowProcW(h,m,w,l)
 }
}}
