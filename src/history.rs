//! Native GDI Main page. History storage is bounded and painting stops when hidden.
use std::{ffi::c_void,ptr,sync::Mutex,time::{Duration,Instant}};
#[path="history_data.rs"] mod data;
use data::{nearest_sample,Point,Series,WINDOW};
use crate::settings::controls::{self,Theme};
type H=*mut c_void;
static HISTORY:Mutex<Option<(Instant,Series)>>=Mutex::new(None);
pub fn record(cpu:Option<f64>,gpu:Option<f64>){
    if let Ok(mut store)=HISTORY.lock(){let (start,series)=store.get_or_insert_with(||(Instant::now(),Series::new()));series.push(start.elapsed().as_secs_f64(),cpu,gpu);}
}
fn snapshot()->(f64,Vec<Point>){
    HISTORY.lock().ok().and_then(|s|s.as_ref().map(|(start,series)|{let now=start.elapsed().as_secs_f64();(now,series.points.iter().copied().filter(|p|now-p.at<=WINDOW).collect())})).unwrap_or_default()
}
#[repr(C)]struct Class{size:u32,style:u32,proc:Option<unsafe extern "system" fn(H,u32,usize,isize)->isize>,extra:i32,window_extra:i32,instance:H,icon:H,cursor:H,background:H,menu:*const u16,name:*const u16,small_icon:H}
#[repr(C)]#[derive(Default,Clone,Copy)]struct Rect{left:i32,top:i32,right:i32,bottom:i32}
#[repr(C)]#[derive(Clone,Copy,PartialEq)]struct NativePoint{x:i32,y:i32}
#[repr(C)]struct Track{size:u32,flags:u32,window:H,time:u32}
#[repr(C)]struct Paint{dc:H,erase:i32,rect:Rect,restore:i32,incremental:i32,reserved:[u8;32]}
const HOVER_INTERVAL:Duration=Duration::from_millis(33);
struct View{theme:Theme,hover:Option<NativePoint>,tracking:bool,pending_hover:Option<NativePoint>,hover_timer:bool,last_hover:Instant}
#[link(name="kernel32")]extern "system"{fn GetModuleHandleW(name:*const u16)->H;}
#[link(name="user32")]extern "system"{
    fn RegisterClassExW(class:*const Class)->u16;fn LoadCursorW(instance:H,name:*const u16)->H;
    fn GetDpiForWindow(h:H)->u32;fn GetClientRect(h:H,r:*mut Rect)->i32;fn FillRect(dc:H,r:*const Rect,b:H)->i32;
    fn DrawTextW(dc:H,text:*const u16,n:i32,r:*mut Rect,flags:u32)->i32;
    fn BeginPaint(h:H,p:*mut Paint)->H;fn EndPaint(h:H,p:*const Paint)->i32;
    fn DefWindowProcW(h:H,m:u32,w:usize,l:isize)->isize;fn IsWindowVisible(h:H)->i32;
    fn InvalidateRect(h:H,r:*const Rect,erase:i32)->i32;
    fn GetWindowLongPtrW(h:H,n:i32)->isize;fn SetWindowLongPtrW(h:H,n:i32,v:isize)->isize;
    fn TrackMouseEvent(t:*mut Track)->i32;
    fn SetTimer(h:H,id:usize,milliseconds:u32,callback:*const c_void)->usize;fn KillTimer(h:H,id:usize)->i32;
}
#[link(name="gdi32")]extern "system"{
    fn CreateCompatibleDC(dc:H)->H;fn CreateCompatibleBitmap(dc:H,w:i32,h:i32)->H;fn DeleteDC(dc:H)->i32;
    fn SelectObject(dc:H,obj:H)->H;fn DeleteObject(obj:H)->i32;
    fn CreatePen(style:i32,width:i32,color:u32)->H;fn MoveToEx(dc:H,x:i32,y:i32,old:*mut NativePoint)->i32;fn LineTo(dc:H,x:i32,y:i32)->i32;
    fn SetBkMode(dc:H,n:i32)->i32;fn SetTextColor(dc:H,color:u32)->u32;
    fn BitBlt(dst:H,x:i32,y:i32,w:i32,h:i32,src:H,sx:i32,sy:i32,op:u32)->i32;
    fn CreateSolidBrush(color:u32)->H;fn Ellipse(dc:H,left:i32,top:i32,right:i32,bottom:i32)->i32;
    fn IntersectClipRect(dc:H,left:i32,top:i32,right:i32,bottom:i32)->i32;
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
pub unsafe fn register(){unsafe{
    let name=wide("QuietThermaHistory");let c=Class{size:std::mem::size_of::<Class>()as u32,style:3,proc:Some(procedure),extra:0,window_extra:0,instance:GetModuleHandleW(ptr::null()),icon:ptr::null_mut(),cursor:LoadCursorW(ptr::null_mut(),32512usize as *const u16),background:ptr::null_mut(),menu:ptr::null(),name:name.as_ptr(),small_icon:ptr::null_mut()};RegisterClassExW(&c);
}}
pub unsafe fn refresh(h:H){unsafe{if IsWindowVisible(h)!=0{InvalidateRect(h,ptr::null(),0);}}}
unsafe fn invalidate_hover(h:H){unsafe{
    let mut bounds=Rect::default();GetClientRect(h,&mut bounds);let dpi=GetDpiForWindow(h).max(96);
    // At the supported canvas size the tooltip stays inside the history card.
    // Fall back to the whole canvas for unusually small embedded windows.
    if bounds.bottom>=430*dpi as i32/96{bounds.top=202*dpi as i32/96;}
    InvalidateRect(h,&bounds,0);
}}
unsafe fn clear_hover(h:H,view:&mut View,repaint:bool){unsafe{
    if view.hover_timer{KillTimer(h,1);view.hover_timer=false;}
    view.pending_hover=None;
    if view.hover.take().is_some()&&repaint{invalidate_hover(h);}
}}
unsafe fn text(dc:H,font:H,color:u32,value:&str,rect:Rect,flags:u32){unsafe{
    let old=SelectObject(dc,font);SetTextColor(dc,color);let value=wide(value);let mut rect=rect;DrawTextW(dc,value.as_ptr(),-1,&mut rect,flags|0x800);SelectObject(dc,old);
}}
fn value(value:Option<f64>,unit:&str)->String{
    value.filter(|v|v.is_finite()).map(|v|format!("{v:.0} {unit}")).unwrap_or_else(||"--".into())
}
fn range(points:&[Point],cpu:bool)->Option<(f64,f64)>{
    points.iter().filter_map(|p|if cpu{p.cpu}else{p.gpu}).fold(None,|range,value|{
        Some(match range{Some((low,peak))=>(f64::min(low,value),f64::max(peak,value)),None=>(value,value)})
    })
}
fn plot(bounds:Rect,dpi:u32)->Rect{
    let s=|n:i32|n*dpi as i32/96;
    let top=s(186+16+77);
    Rect{left:s(56),right:bounds.right-s(26),top,bottom:(bounds.bottom-s(37)).max(top+s(20))}
}
fn contains(rect:Rect,p:NativePoint)->bool{p.x>=rect.left&&p.x<=rect.right&&p.y>=rect.top&&p.y<=rect.bottom}
fn age_text(age:f64)->String{
    let seconds=age.max(0.0).round()as u64;
    if seconds==0{"Just now".into()}else if seconds<60{format!("{seconds}s ago")}else{format!("{}m {:02}s ago",seconds/60,seconds%60)}
}
unsafe fn draw_hover(dc:H,view:&View,bounds:Rect,plot:Rect,dpi:u32,now:f64,points:&[Point],scale:f64){unsafe{
    let Some(cursor)=view.hover.filter(|p|contains(plot,*p))else{return;};
    let width=(plot.right-plot.left).max(1);let height=(plot.bottom-plot.top).max(1);
    let at=now-(plot.right-cursor.x)as f64/width as f64*WINDOW;
    let Some(point)=nearest_sample(points,at)else{return;};
    let s=|n:i32|n*dpi as i32/96;
    let x=plot.right-((now-point.at).clamp(0.0,WINDOW)/WINDOW*width as f64).round()as i32;
    let pen=CreatePen(0,1,0xada39b);let old=SelectObject(dc,pen);
    MoveToEx(dc,x,plot.top,ptr::null_mut());LineTo(dc,x,plot.bottom);SelectObject(dc,old);DeleteObject(pen);
    for (temperature,color) in [(point.cpu,0x7ed8ee),(point.gpu,0xffdc50)]{
        if let Some(temperature)=temperature{
            let y=plot.bottom-(temperature/scale*height as f64).round()as i32;
            let pen=CreatePen(0,s(2).max(1),0xeee9e6);let brush=CreateSolidBrush(color);
            let old_pen=SelectObject(dc,pen);let old_brush=SelectObject(dc,brush);let radius=s(5).max(3);
            Ellipse(dc,x-radius,y-radius,x+radius+1,y+radius+1);
            SelectObject(dc,old_brush);SelectObject(dc,old_pen);DeleteObject(brush);DeleteObject(pen);
        }
    }
    let width=s(166).min(bounds.right-s(16)).max(1);let height=s(90).min(bounds.bottom-s(16)).max(1);let margin=s(8);
    let mut left=cursor.x+s(16);if left+width>bounds.right-margin{left=cursor.x-s(16)-width;}
    let mut top=cursor.y+s(16);if top+height>bounds.bottom-margin{top=cursor.y-s(16)-height;}
    left=left.clamp(margin,(bounds.right-margin-width).max(margin));top=top.clamp(margin,(bounds.bottom-margin-height).max(margin));
    controls::rounded(dc,left,top,left+width,top+height,s(12),controls::FIELD,0x60564a);
    let theme=&view.theme;
    text(dc,theme.label,0xada39b,&age_text(now-point.at),Rect{left:left+s(12),top:top+s(9),right:left+width-s(12),bottom:top+s(29)},0x20);
    for (row,name,temperature,color) in [(0,"CPU",point.cpu,0x7ed8ee),(1,"GPU",point.gpu,0xffdc50)]{
        text(dc,theme.body,color,name,Rect{left:left+s(12),top:top+s(31+24*row),right:left+s(55),bottom:top+s(55+24*row)},0x24);
        let reading=temperature.map(|t|format!("{t:.1} °C")).unwrap_or_else(||"Unavailable".into());
        text(dc,theme.body,0xeee9e6,&reading,Rect{left:left+s(55),top:top+s(31+24*row),right:left+width-s(12),bottom:top+s(55+24*row)},2|0x24);
    }
}}
unsafe fn draw(h:H,dc:H,view:&View,graph_only:bool){unsafe{
    let theme=&view.theme;
    let mut bounds=Rect::default();GetClientRect(h,&mut bounds);let dpi=GetDpiForWindow(h).max(96);let s=|n:i32|n*dpi as i32/96;
    FillRect(dc,&bounds,theme.background);SetBkMode(dc,1);
    let logical_width=bounds.right*96/dpi as i32;
    let r=|x,y,w,ht|Rect{left:s(x),top:s(y),right:s(x+w),bottom:s(y+ht)};
    let gap=16;let card_width=(logical_width-gap)/2;let card_height=186;
    if !graph_only{let sample=crate::ui::latest_sample();let empty=crate::Sample::default();let sample=sample.as_ref().unwrap_or(&empty);
    for (cpu,x,name,color) in [(true,0,"CPU",0x7ed8ee),(false,card_width+gap,"GPU",0xffdc50)]{
        controls::rounded(dc,s(x),0,s(x+card_width),s(card_height),s(18),controls::CARD,0x2b2521);
        text(dc,theme.heading,color,name,r(x+20,12,card_width-40,25),0x20);
        let device=if cpu{&sample.cpu_name}else{&sample.gpu_name};
        text(dc,theme.label,0xada39b,if device.is_empty(){"Detecting device…"}else{device},r(x+20,39,card_width-40,20),0x8020);
        let column=(card_width-40)/3;
        let headlines=if cpu{
            [("Temperature",value(sample.cpu_temp,"°C")),("Usage",value(sample.cpu_usage,"%")),("Frequency",value(sample.cpu_freq,"MHz"))]
        }else{
            [("Temperature",value(sample.gpu_temp,"°C")),("Usage",value(sample.gpu_usage,"%")),("Frequency",value(sample.gpu_freq,"MHz"))]
        };
        for (index,(label,reading)) in headlines.iter().enumerate(){
            let column_x=x+20+column*index as i32;
            text(dc,if index<2{theme.title}else{theme.heading},if index==0{color}else{0xeee9e6},reading,r(column_x,67,column-10,35),0x24);
            text(dc,theme.label,0xada39b,label,r(column_x,103,column-10,20),0x20);
        }
        let metrics=if cpu{
            [("Memory frequency",value(sample.memory_freq,"MT/s")),("Voltage",value(sample.cpu_voltage,"mV")),("",String::new())]
        }else{
            [("Memory frequency",value(sample.gpu_memory_freq,"MHz")),("Voltage",value(sample.gpu_voltage,"mV")),("Max TGP",value(sample.gpu_max_tgp,"W"))]
        };
        for (index,(label,reading)) in metrics.iter().enumerate(){
            let column_x=x+20+column*index as i32;
            text(dc,theme.label,0xada39b,label,r(column_x,137,column-10,18),0x20);
            text(dc,theme.body,0xeee9e6,reading,r(column_x,156,column-10,22),0x20);
        }
    }}
    let graph_y=card_height+gap;
    controls::rounded(dc,0,s(graph_y),bounds.right,bounds.bottom,s(18),controls::CARD,0x2b2521);
    text(dc,theme.heading,0xeee9e6,"Temperature history",r(20,graph_y+12,300,27),0x20);
    text(dc,theme.label,0xada39b,"Last 5 minutes · °C",r(logical_width-180,graph_y+16,160,22),2|0x20);
    let (now,points)=snapshot();
    for (cpu,x,name,color) in [(true,20,"CPU",0x7ed8ee),(false,logical_width/2,"GPU",0xffdc50)]{
        let label=range(&points,cpu).map(|(low,peak)|format!("{name}   Low {low:.0}° · Peak {peak:.0}°")).unwrap_or_else(||format!("{name}   Low -- · Peak --"));
        text(dc,theme.label,color,&label,r(x,graph_y+43,logical_width/2-40,22),0x20);
    }
    let plot=plot(bounds,dpi);let Rect{left,right,top,bottom}=plot;let width=(right-left).max(1);let height=(bottom-top).max(1);
    let max=points.iter().flat_map(|p|[p.cpu,p.gpu]).flatten().fold(120.0,f64::max);let scale=(max/20.0).ceil()*20.0;
    let grid=CreatePen(0,1,0x3b3430);let old=SelectObject(dc,grid);
    for i in 0..=4{let y=bottom-height*i/4;MoveToEx(dc,left,y,ptr::null_mut());LineTo(dc,right,y);text(dc,theme.label,0xada39b,&format!("{:.0}",scale*i as f64/4.0),Rect{left:s(8),top:y-s(9),right:left-s(10),bottom:y+s(10)},2);}
    for i in 0..=5{let x=left+width*i/5;MoveToEx(dc,x,top,ptr::null_mut());LineTo(dc,x,bottom);let label=if i==5{"Now".into()}else{format!("-{} min",5-i)};text(dc,theme.label,0xada39b,&label,Rect{left:x-s(27),top:bottom+s(12),right:x+s(30),bottom:bottom+s(32)},1);}
    SelectObject(dc,old);DeleteObject(grid);
    let mut any=false;
    for (cpu,color) in [(true,0x7ed8ee),(false,0xffdc50)]{
        let pen=CreatePen(0,s(2).max(1),color);let old=SelectObject(dc,pen);let mut previous=None;
        for p in &points{
            let value=if cpu{p.cpu}else{p.gpu};
            if let Some(value)=value{let x=right-((now-p.at).clamp(0.0,WINDOW)/WINDOW*width as f64).round()as i32;let y=bottom-(value/scale*height as f64).round()as i32;
                if previous.is_some_and(|t:f64|p.at-t<=10.0){LineTo(dc,x,y);}else{MoveToEx(dc,x,y,ptr::null_mut());LineTo(dc,x+1,y);}previous=Some(p.at);any=true;
            }else{previous=None;}
        }SelectObject(dc,old);DeleteObject(pen);
    }
    if !any{text(dc,theme.body,0xada39b,"Waiting for temperature readings…",Rect{left,top,right,bottom},0x25);}
    draw_hover(dc,view,bounds,plot,dpi,now,&points,scale);
}}
unsafe extern "system" fn procedure(h:H,m:u32,w:usize,l:isize)->isize{unsafe{
    if m==1{let view=View{theme:Theme::new(GetDpiForWindow(h).max(96)),hover:None,tracking:false,pending_hover:None,hover_timer:false,last_hover:Instant::now()-HOVER_INTERVAL};SetWindowLongPtrW(h,-21,Box::into_raw(Box::new(view))as isize);return 0;}
    let view=GetWindowLongPtrW(h,-21)as *mut View;
    match m{
        0x200 if !view.is_null()=>{
            let cursor=NativePoint{x:(l as u16 as i16)as i32,y:((l>>16)as u16 as i16)as i32};let mut bounds=Rect::default();GetClientRect(h,&mut bounds);
            let hover=contains(plot(bounds,GetDpiForWindow(h).max(96)),cursor).then_some(cursor);
            if hover.is_some()&&!(*view).tracking{let mut track=Track{size:std::mem::size_of::<Track>()as u32,flags:2,window:h,time:0};(*view).tracking=TrackMouseEvent(&mut track)!=0;}
            if let Some(cursor)=hover{
                if (*view).pending_hover!=Some(cursor)&&((*view).hover!=Some(cursor)||(*view).hover_timer){
                    (*view).pending_hover=Some(cursor);let elapsed=(*view).last_hover.elapsed();
                    if !(*view).hover_timer&&elapsed>=HOVER_INTERVAL{
                        (*view).hover=(*view).pending_hover.take();(*view).last_hover=Instant::now();invalidate_hover(h);
                    }else if !(*view).hover_timer{
                        let delay=HOVER_INTERVAL.saturating_sub(elapsed).as_millis().max(1)as u32;
                        (*view).hover_timer=SetTimer(h,1,delay,ptr::null())!=0;
                        if !(*view).hover_timer{(*view).hover=(*view).pending_hover.take();(*view).last_hover=Instant::now();invalidate_hover(h);}
                    }
                }
            }else{clear_hover(h,&mut *view,true);}0
        },
        0x113 if w==1&&!view.is_null()=>{KillTimer(h,1);(*view).hover_timer=false;
            if IsWindowVisible(h)!=0{if let Some(cursor)=(*view).pending_hover.take(){(*view).hover=Some(cursor);(*view).last_hover=Instant::now();invalidate_hover(h);}}
            else{clear_hover(h,&mut *view,false);}0},
        0x2a3 if !view.is_null()=>{(*view).tracking=false;clear_hover(h,&mut *view,true);0},
        0x18 if w==0&&!view.is_null()=>{clear_hover(h,&mut *view,false);(*view).tracking=false;0},
        0x5 if !view.is_null()=>{clear_hover(h,&mut *view,false);InvalidateRect(h,ptr::null(),0);0},
        0xf if !view.is_null()=>{let mut p:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut p);let mut r=Rect::default();GetClientRect(h,&mut r);let buffer=CreateCompatibleDC(dc);let bitmap=CreateCompatibleBitmap(dc,r.right.max(1),r.bottom.max(1));
            let graph_only=p.rect.top>=202*GetDpiForWindow(h).max(96)as i32/96;
            if buffer.is_null()||bitmap.is_null(){draw(h,dc,&*view,graph_only);}else{let old=SelectObject(buffer,bitmap);IntersectClipRect(buffer,p.rect.left,p.rect.top,p.rect.right,p.rect.bottom);draw(h,buffer,&*view,graph_only);BitBlt(dc,p.rect.left,p.rect.top,p.rect.right-p.rect.left,p.rect.bottom-p.rect.top,buffer,p.rect.left,p.rect.top,0xcc0020);SelectObject(buffer,old);}if !bitmap.is_null(){DeleteObject(bitmap);}if !buffer.is_null(){DeleteDC(buffer);}EndPaint(h,&p);0},
        0x317|0x318 if w!=0&&!view.is_null()=>{draw(h,w as H,&*view,false);0},
        0x14=>1,
        0x82=>{if !view.is_null(){clear_hover(h,&mut *view,false);drop(Box::from_raw(view));SetWindowLongPtrW(h,-21,0);}DefWindowProcW(h,m,w,l)},
        _=>DefWindowProcW(h,m,w,l)
    }
}}
