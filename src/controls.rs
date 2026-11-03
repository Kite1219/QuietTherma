//! Small native control styling; standard Windows controls retain input handling.
use std::{ffi::c_void,ptr};
type H=*mut c_void;
#[repr(C)] #[derive(Default,Clone,Copy)] struct Rect{left:i32,top:i32,right:i32,bottom:i32}
#[repr(C)] struct Paint{dc:H,erase:i32,rect:Rect,restore:i32,incremental:i32,reserved:[u8;32]}
#[repr(C)] struct DrawItem{kind:u32,id:u32,item:u32,action:u32,state:u32,window:H,dc:H,rect:Rect,data:usize}
#[repr(C)] struct Track{size:u32,flags:u32,window:H,time:u32}
#[repr(C)] struct Point{x:i32,y:i32}
pub const BG:u32=0x161311;
pub const CARD:u32=0x201c19;
pub const FIELD:u32=0x2d2824;
const TEXT:u32=0xeee9e6;
const MUTED:u32=0xada39b;
const GOLD:u32=0x7ed8ee;
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
#[link(name="user32")] extern "system"{
 fn GetClientRect(h:H,r:*mut Rect)->i32;fn FillRect(dc:H,r:*const Rect,brush:H)->i32;
 fn DrawTextW(dc:H,text:*const u16,count:i32,r:*mut Rect,flags:u32)->i32;
 fn SendMessageW(h:H,m:u32,w:usize,l:isize)->isize;
 fn GetWindowTextW(h:H,s:*mut u16,n:i32)->i32;
 fn GetDpiForWindow(h:H)->u32;fn GetDlgCtrlID(h:H)->i32;
 fn BeginPaint(h:H,p:*mut Paint)->H;fn EndPaint(h:H,p:*const Paint)->i32;
 fn GetWindowLongPtrW(h:H,index:i32)->isize;fn SetWindowLongPtrW(h:H,index:i32,value:isize)->isize;
 fn SetPropW(h:H,name:*const u16,value:H)->i32;fn GetPropW(h:H,name:*const u16)->H;fn RemovePropW(h:H,name:*const u16)->H;
 fn CallWindowProcW(proc:isize,h:H,m:u32,w:usize,l:isize)->isize;
 fn InvalidateRect(h:H,r:*const Rect,erase:i32)->i32;fn TrackMouseEvent(t:*mut Track)->i32;
 fn GetFocus()->H;
 fn GetParent(h:H)->H;
}
#[link(name="gdi32")] extern "system"{
 fn CreateFontW(h:i32,w:i32,e:i32,o:i32,weight:i32,italic:u32,underline:u32,strike:u32,charset:u32,out:u32,clip:u32,quality:u32,family:u32,face:*const u16)->H;
 fn CreateSolidBrush(color:u32)->H;fn CreatePen(style:i32,width:i32,color:u32)->H;fn DeleteObject(h:H)->i32;
 fn SelectObject(dc:H,obj:H)->H;fn GetStockObject(index:i32)->H;
 fn RoundRect(dc:H,l:i32,t:i32,r:i32,b:i32,x:i32,y:i32)->i32;fn Ellipse(dc:H,l:i32,t:i32,r:i32,b:i32)->i32;
 fn MoveToEx(dc:H,x:i32,y:i32,old:*mut Point)->i32;fn LineTo(dc:H,x:i32,y:i32)->i32;
 fn Polygon(dc:H,p:*const Point,count:i32)->i32;
 fn SetTextColor(dc:H,color:u32)->u32;fn SetBkColor(dc:H,color:u32)->u32;fn SetBkMode(dc:H,mode:i32)->i32;
}
pub struct Theme{pub body:H,pub label:H,pub heading:H,pub title:H,pub field:H,pub card:H,pub background:H}
impl Theme{pub unsafe fn new(dpi:u32)->Self{unsafe{
 let font=|size:i32,weight:i32|CreateFontW(-(size*dpi as i32/96),0,0,0,weight,0,0,0,1,0,0,5,0,wide("Segoe UI").as_ptr());
 Self{body:font(14,400),label:font(12,400),heading:font(18,600),title:font(24,600),field:CreateSolidBrush(FIELD),card:CreateSolidBrush(CARD),background:CreateSolidBrush(BG)}
}}}
impl Drop for Theme{fn drop(&mut self){unsafe{for h in [self.body,self.label,self.heading,self.title,self.field,self.card,self.background]{DeleteObject(h);}}}}
pub unsafe fn rounded(dc:H,l:i32,t:i32,r:i32,b:i32,radius:i32,color:u32,border:u32){unsafe{
 let brush=CreateSolidBrush(color);let pen=CreatePen(0,1,border);let old_b=SelectObject(dc,brush);let old_p=SelectObject(dc,pen);
 RoundRect(dc,l,t,r,b,radius,radius);SelectObject(dc,old_b);SelectObject(dc,old_p);DeleteObject(brush);DeleteObject(pen);
}}
unsafe fn line(dc:H,a:(i32,i32),b:(i32,i32)){unsafe{MoveToEx(dc,a.0,a.1,ptr::null_mut());LineTo(dc,b.0,b.1);}}
unsafe fn toggled(h:H)->bool{unsafe{GetWindowLongPtrW(h,-21)!=0}}
fn toggle_id(id:i32)->bool{[101,102,108,109,110,115,130,131,132,171,172].contains(&id)}
pub unsafe fn install(h:H){unsafe{
 let old=SetWindowLongPtrW(h,-4,control_proc as *const () as isize);SetPropW(h,wide("QuietTherma.ControlProc").as_ptr(),old as H);
}}
unsafe fn draw_combo(h:H,dc:H){unsafe{
 let mut r=Rect::default();GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96);let s=|n|n*dpi as i32/96;
 let brush=CreateSolidBrush(CARD);FillRect(dc,&r,brush);DeleteObject(brush);
 let border=if GetFocus()==h{GOLD}else{0x3b3430};rounded(dc,0,0,r.right,r.bottom,s(10),FIELD,border);
 let font=SendMessageW(h,0x31,0,0)as H;let old=SelectObject(dc,font);SetBkMode(dc,1);SetTextColor(dc,TEXT);
 let selected=SendMessageW(h,0x147,0,0);let mut text=[0u16;256];if selected>=0{SendMessageW(h,0x148,selected as usize,text.as_mut_ptr()as isize);}
 let mut tr=Rect{left:s(10),top:0,right:r.right-s(30),bottom:r.bottom};DrawTextW(dc,text.as_ptr(),-1,&mut tr,0x8824);SelectObject(dc,old);
 let pen=CreatePen(0,s(1).max(1),MUTED);let old=SelectObject(dc,pen);let x=r.right-s(16);let y=r.bottom/2;
 line(dc,(x-s(4),y-s(2)),(x,y+s(2)));line(dc,(x,y+s(2)),(x+s(4),y-s(2)));SelectObject(dc,old);DeleteObject(pen);
}}
unsafe fn draw_label(h:H,dc:H){unsafe{
 let mut r=Rect::default();GetClientRect(h,&mut r);let data=GetWindowLongPtrW(h,-21);
 let bg=(data>>32)as u32;let brush=CreateSolidBrush(bg);FillRect(dc,&r,brush);DeleteObject(brush);
 let font=SelectObject(dc,SendMessageW(h,0x31,0,0)as H);SetBkMode(dc,1);SetTextColor(dc,data as u32);
 let mut text=[0u16;512];GetWindowTextW(h,text.as_mut_ptr(),512);DrawTextW(dc,text.as_ptr(),-1,&mut r,0x810);SelectObject(dc,font);
}}
pub unsafe fn draw_item(l:isize,background:u32)->bool{unsafe{
 let d=&*(l as *const DrawItem);let dpi=GetDpiForWindow(d.window).max(96);let s=|n|n*dpi as i32/96;let r=d.rect;
 let brush=CreateSolidBrush(if d.kind==3{if d.state&1!=0{FIELD}else{CARD}}else{background});FillRect(d.dc,&r,brush);DeleteObject(brush);
 if d.kind==3{
  let mut text=[0u16;256];if d.item!=u32::MAX{SendMessageW(d.window,0x148,d.item as usize,text.as_mut_ptr()as isize);}
  let old=SelectObject(d.dc,SendMessageW(d.window,0x31,0,0)as H);SetBkMode(d.dc,1);SetTextColor(d.dc,if d.state&1!=0{GOLD}else{TEXT});
  let mut tr=Rect{left:r.left+s(10),..r};DrawTextW(d.dc,text.as_ptr(),-1,&mut tr,0x8824);SelectObject(d.dc,old);return true;
 }
 if d.kind!=4{return false;}
 let hot=!GetPropW(d.window,wide("QuietTherma.Hot").as_ptr()).is_null();let focused=d.state&16!=0;
 if [130,131,132,172].contains(&d.id){
  let side=s(16);let x=(r.left+r.right-side)/2;let y=(r.top+r.bottom-side)/2;let on=toggled(d.window);
  rounded(d.dc,x,y,x+side,y+side,s(4),if on{GOLD}else{FIELD},if on||focused{GOLD}else{0x60564a});
  if on{let p=CreatePen(0,s(2).max(1),CARD);let old=SelectObject(d.dc,p);line(d.dc,(x+s(3),y+s(8)),(x+s(7),y+s(12)));line(d.dc,(x+s(7),y+s(12)),(x+s(13),y+s(4)));SelectObject(d.dc,old);DeleteObject(p);}
 }else if (140..=144).contains(&d.id){
  let colors=[0xf0f0f0,GOLD,0xffdc50,0x91f06e];let color=if d.id<144{colors[(d.id-140)as usize]}else{let v=GetWindowLongPtrW(d.window,-21);if v>=0{v as u32}else{0x60564a}};
  let cx=(r.left+r.right)/2;let cy=(r.top+r.bottom)/2;let brush=CreateSolidBrush(color);let pen=CreatePen(0,s(2).max(1),if focused||hot{GOLD}else{CARD});let b=SelectObject(d.dc,brush);let p=SelectObject(d.dc,pen);
  Ellipse(d.dc,cx-s(10),cy-s(10),cx+s(10),cy+s(10));SelectObject(d.dc,b);SelectObject(d.dc,p);DeleteObject(brush);DeleteObject(p);
  if d.id==144{let p=CreatePen(0,s(1).max(1),TEXT);let old=SelectObject(d.dc,p);line(d.dc,(cx-s(4),cy),(cx+s(4),cy));line(d.dc,(cx,cy-s(4)),(cx,cy+s(4)));SelectObject(d.dc,old);DeleteObject(p);}
 }else if (150..=153).contains(&d.id){
  let active=GetWindowLongPtrW(d.window,-21)!=0;rounded(d.dc,r.left,r.top,r.right,r.bottom,s(12),if active{FIELD}else{BG},if focused{GOLD}else{if active{FIELD}else{BG}});
  let old=SelectObject(d.dc,SendMessageW(d.window,0x31,0,0)as H);SetBkMode(d.dc,1);SetTextColor(d.dc,if active{GOLD}else{MUTED});let mut text=[0u16;32];GetWindowTextW(d.window,text.as_mut_ptr(),32);let mut tr=r;DrawTextW(d.dc,text.as_ptr(),-1,&mut tr,0x8025);SelectObject(d.dc,old);
 }else if toggle_id(d.id as i32){
  let on=toggled(d.window);let width=s(38);let height=s(22);let x=(r.left+r.right-width)/2;let y=(r.top+r.bottom-height)/2;
  let color=if on{GOLD}else if hot{0x504840}else{0x403830};rounded(d.dc,x,y,x+width,y+height,height,color,if focused{TEXT}else{color});
  let brush=CreateSolidBrush(if on{0x211c19}else{0xe3ddd6});let ob=SelectObject(d.dc,brush);let op=SelectObject(d.dc,GetStockObject(8));
  let dot=s(16);let dx=if on{x+width-dot-s(3)}else{x+s(3)};Ellipse(d.dc,dx,y+s(3),dx+dot,y+s(3)+dot);SelectObject(d.dc,ob);SelectObject(d.dc,op);DeleteObject(brush);
 }else{
  let fill=if d.state&1!=0{FIELD}else if hot{0x302a24}else{background};rounded(d.dc,r.left,r.top,r.right,r.bottom,s(12),fill,if focused{GOLD}else{fill});
  let pen=CreatePen(0,s(2).max(1),if hot{GOLD}else{TEXT});let op=SelectObject(d.dc,pen);let ob=SelectObject(d.dc,GetStockObject(5));
  let cx=(r.left+r.right)/2;let cy=(r.top+r.bottom)/2;
  if d.id==100{
   let mut points=Vec::new();for i in 0..32{let a=i as f64*std::f64::consts::TAU/32.0;let radius=s(if i%4==0||i%4==3{10}else{8})as f64;points.push(Point{x:cx+(a.cos()*radius).round()as i32,y:cy+(a.sin()*radius).round()as i32});}
   Polygon(d.dc,points.as_ptr(),points.len()as i32);Ellipse(d.dc,cx-s(3),cy-s(3),cx+s(3),cy+s(3));
  }else{line(d.dc,(cx+s(7),cy),(cx-s(7),cy));line(d.dc,(cx-s(7),cy),(cx-s(1),cy-s(6)));line(d.dc,(cx-s(7),cy),(cx-s(1),cy+s(6)));}
  SelectObject(d.dc,op);SelectObject(d.dc,ob);DeleteObject(pen);
 }true
}}
unsafe extern "system" fn control_proc(h:H,m:u32,w:usize,l:isize)->isize{unsafe{
 let old=GetPropW(h,wide("QuietTherma.ControlProc").as_ptr())as isize;let id=GetDlgCtrlID(h);let combo=[103,111,112,114,119].contains(&id);
 let label=id==0||[122,123,200,201,202].contains(&id);
 if label&&m==0xf{let mut p:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut p);draw_label(h,dc);EndPaint(h,&p);return 0;}
 if label&&(m==0x317||m==0x318)&&w!=0{draw_label(h,w as H);return 0;}
 if toggle_id(id){match m{0xf0=>return GetWindowLongPtrW(h,-21),0xf1=>{SetWindowLongPtrW(h,-21,(w!=0)as isize);InvalidateRect(h,ptr::null(),0);return 0;},_=>()}}
 if combo&&m==0xf{let mut p:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut p);draw_combo(h,dc);EndPaint(h,&p);return 0;}
 if !combo&&m==0xf&&[100,101,102,105,108,109,110,115,130,131,132,140,141,142,143,144,150,151,152,153,171,172].contains(&id){
  let mut p:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut p);let mut rect=Rect::default();GetClientRect(h,&mut rect);
  let item=DrawItem{kind:4,id:id as u32,item:0,action:1,state:if GetFocus()==h{16}else{0},window:h,dc,rect,data:0};
  draw_item(&item as *const DrawItem as isize,if id==100{0x101010}else if id==105{BG}else{CARD});EndPaint(h,&p);return 0;
 }
 if combo&&(m==0x317||m==0x318)&&w!=0{draw_combo(h,w as H);return 0;}
 if !combo&&(m==0x317||m==0x318)&&w!=0&&[100,101,102,105,108,109,110,115,130,131,132,140,141,142,143,144,150,151,152,153,171,172].contains(&id){
  let mut rect=Rect::default();GetClientRect(h,&mut rect);
  let item=DrawItem{kind:4,id:id as u32,item:0,action:1,state:if GetFocus()==h{16}else{0},window:h,dc:w as H,rect,data:0};
  draw_item(&item as *const DrawItem as isize,if id==100{0x101010}else if id==105{BG}else{CARD});return 0;
 }
 if m==0x200{if GetPropW(h,wide("QuietTherma.Hot").as_ptr()).is_null(){SetPropW(h,wide("QuietTherma.Hot").as_ptr(),1usize as H);let mut t=Track{size:std::mem::size_of::<Track>()as u32,flags:2,window:h,time:0};TrackMouseEvent(&mut t);InvalidateRect(h,ptr::null(),0);}}
 if m==0x2a3{RemovePropW(h,wide("QuietTherma.Hot").as_ptr());InvalidateRect(h,ptr::null(),0);}
 let result=CallWindowProcW(old,h,m,w,l);
 if [7,8,0x201,0x202,0x14e].contains(&m){InvalidateRect(h,ptr::null(),0);}
 if [7,8].contains(&m)&&[113,116,117,118,120,121].contains(&id){InvalidateRect(GetParent(h),ptr::null(),0);}
 if m==0x82{RemovePropW(h,wide("QuietTherma.ControlProc").as_ptr());RemovePropW(h,wide("QuietTherma.Hot").as_ptr());}
 result
}}
pub unsafe fn text_colors(dc:H,color:u32,background:u32){unsafe{SetTextColor(dc,color);SetBkColor(dc,background);SetBkMode(dc,1);}}
