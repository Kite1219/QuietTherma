//! Desktop OSD: one idle Win32 layered window, fed by the dashboard's samples.
use super::*;
#[repr(C)] struct MonitorInfo {size:u32, monitor:Rect, work:Rect, flags:u32}
#[link(name="user32")] extern "system" {
    fn EnumDisplayMonitors(dc:Hdc,clip:*const Rect,callback:Option<unsafe extern "system" fn(Handle,Hdc,*mut Rect,isize)->i32>,data:isize)->i32;
    fn GetMonitorInfoW(monitor:Handle,info:*mut MonitorInfo)->i32;
    fn SetLayeredWindowAttributes(window:Hwnd,key:u32,alpha:u8,flags:u32)->i32;
    fn SetWindowTextW(window:Hwnd,text:*const u16)->i32;
    fn GetWindowRect(window:Hwnd,rect:*mut Rect)->i32;
}

pub fn monitors()->Vec<Rect>{unsafe{
    unsafe extern "system" fn collect(handle:Handle,_:Hdc,_:*mut Rect,data:isize)->i32{unsafe{
        let mut info=MonitorInfo{size:std::mem::size_of::<MonitorInfo>()as u32,monitor:Rect::default(),work:Rect::default(),flags:0};
        if GetMonitorInfoW(handle,&mut info)!=0{let list=&mut *(data as *mut Vec<(bool,Rect)>);list.push((info.flags&1!=0,info.monitor));}1
    }}
    let mut list:Vec<(bool,Rect)>=Vec::new();EnumDisplayMonitors(ptr::null_mut(),ptr::null(),Some(collect),&mut list as *mut _ as isize);
    list.sort_by_key(|(primary,r)|(!*primary,r.left,r.top));list.into_iter().map(|(_,r)|r).collect()
}}
pub struct Overlay {window:Hwnd,font:Handle,config:crate::settings::Settings,text:String,width:i32,height:i32,dpi:u32}
impl Overlay {
    pub unsafe fn new()->Result<Box<Self>,String>{unsafe{
        let instance=GetModuleHandleW(ptr::null());let name=wide("QuietThermaOverlay");
        let class=WindowClass{size:std::mem::size_of::<WindowClass>()as u32,style:0,procedure:Some(procedure),class_extra:0,window_extra:0,instance,
            icon:ptr::null_mut(),cursor:ptr::null_mut(),background:ptr::null_mut(),menu_name:ptr::null(),class_name:name.as_ptr(),small_icon:ptr::null_mut()};
        if RegisterClassExW(&class)==0&&GetLastError()!=1410{return Err("Could not register the on-screen display.".into());}
        let mut state=Box::new(Self{window:ptr::null_mut(),font:ptr::null_mut(),config:crate::settings::Settings::default(),text:String::new(),width:1,height:1,dpi:96});
        // TOOLWINDOW + NOACTIVATE + LAYERED + TRANSPARENT + TOPMOST. No owner:
        // minimizing the dashboard must not minimize the OSD.
        state.window=CreateWindowExW(0x080800a8,name.as_ptr(),wide("QuietTherma on-screen display").as_ptr(),0x80000000,0,0,1,1,
            ptr::null_mut(),ptr::null_mut(),instance,(&mut *state as *mut Self).cast());
        if state.window.is_null(){return Err("Could not create the on-screen display.".into());}Ok(state)
    }}
    pub unsafe fn configure(&mut self,config:crate::settings::Settings,sample:Option<&crate::Sample>){unsafe{
        let enabled=config.overlay_enabled;let font_changed=self.font.is_null()||config.overlay_size!=self.config.overlay_size||config.overlay_font!=self.config.overlay_font;self.config=config;if font_changed{self.rebuild_font();}self.update(sample);
        if enabled&&!self.text.is_empty(){ShowWindow(self.window,4);}else{ShowWindow(self.window,0);}
    }}
    unsafe fn rebuild_font(&mut self){unsafe{
        if !self.font.is_null(){DeleteObject(self.font);}
        self.font=CreateFontW(-scaled(self.config.overlay_size,self.dpi),0,0,0,600,0,0,0,1,0,0,3,0,
            wide(if self.config.overlay_font==1{"Consolas"}else{"Segoe UI"}).as_ptr());
    }}
    pub unsafe fn update(&mut self,sample:Option<&crate::Sample>){unsafe{
        if !self.config.overlay_enabled{ return; }
        self.text=crate::ui::osd_text(&self.config,sample);
        if self.text.is_empty(){ShowWindow(self.window,0);return;}
        ShowWindow(self.window,4);
        SetWindowTextW(self.window,wide(&self.text).as_ptr());
        let display=monitors();if display.is_empty(){return;}let r=display[self.config.overlay_monitor.min(display.len()-1)];
        // Move only when changing displays; avoid a visible jump to the corner
        // before every ordinary sample repaint.
        let mut current=Rect::default();GetWindowRect(self.window,&mut current);
        let cx=(current.left+current.right)/2;let cy=(current.top+current.bottom)/2;
        if cx<r.left||cx>=r.right||cy<r.top||cy>=r.bottom{SetWindowPos(self.window,-1isize as Hwnd,r.left,r.top,0,0,0x0011);}
        let dpi=GetDpiForWindow(self.window).max(96);if dpi!=self.dpi{self.dpi=dpi;self.rebuild_font();}
        let dc=GetDC(self.window);let old=SelectObject(dc,self.font);
        // Measure the same multiline layout we draw. Font size is glyph height,
        // not line height; guessing from it clips the last row at large sizes.
        let mut bounds=Rect::default();let text=wide(&self.text);
        DrawTextW(dc,text.as_ptr(),-1,&mut bounds,0xc00);
        SelectObject(dc,old);ReleaseDC(self.window,dc);
        let pad=scaled(10,dpi);self.width=(bounds.right-bounds.left+pad*2).min(r.right-r.left).max(1);self.height=(bounds.bottom-bounds.top+pad*2).min(r.bottom-r.top).max(1);        let dx=scaled(self.config.overlay_x,dpi);let dy=scaled(self.config.overlay_y,dpi);
        let right=self.config.overlay_corner==1||self.config.overlay_corner==3;let bottom=self.config.overlay_corner>=2;
        let (x,y)=if let Some((x,y))=self.config.overlay_position{(r.left+((r.right-r.left-self.width)as f64*x).round()as i32,r.top+((r.bottom-r.top-self.height)as f64*y).round()as i32)}else{
            (if right{r.right-self.width-dx}else{r.left+dx}.clamp(r.left,r.right-self.width),if bottom{r.bottom-self.height-dy}else{r.top+dy}.clamp(r.top,r.bottom-self.height))};
        SetLayeredWindowAttributes(self.window,0x010101,(self.config.overlay_opacity*255/100)as u8,if self.config.overlay_background{2}else{3});
        SetWindowPos(self.window,-1isize as Hwnd,x,y,self.width,self.height,0x0010);
        InvalidateRect(self.window,ptr::null(),0);
    }}
    unsafe fn paint(&self){unsafe{
        let mut ps:PaintStruct=std::mem::zeroed();let target=BeginPaint(self.window,&mut ps);
        self.draw(target);EndPaint(self.window,&ps);
    }}
    unsafe fn draw(&self,target:Hdc){unsafe{
        let dc=CreateCompatibleDC(target);let bmp=CreateCompatibleBitmap(target,self.width,self.height);
        if !dc.is_null()&&!bmp.is_null(){
            let old=SelectObject(dc,bmp);let brush=CreateSolidBrush(if self.config.overlay_background{0x181818}else{0x010101});
            let frame=Rect{left:0,top:0,right:self.width,bottom:self.height};FillRect(dc,&frame,brush);DeleteObject(brush);
            let font=SelectObject(dc,self.font);SetBkMode(dc,1);
            let text=wide(&self.text);let pad=scaled(10,self.dpi);let mut rect=Rect{left:pad,top:pad,right:self.width-pad,bottom:self.height};
            if self.config.overlay_outline{
                SetTextColor(dc,self.config.outline_color());let edge=((self.dpi+48)/96).max(1)as i32;
                for (x,y) in [(-1,-1),(0,-1),(1,-1),(-1,0),(1,0),(-1,1),(0,1),(1,1)]{
                    let mut border=Rect{left:rect.left+x*edge,top:rect.top+y*edge,right:rect.right+x*edge,bottom:rect.bottom+y*edge};
                    DrawTextW(dc,text.as_ptr(),-1,&mut border,0x800);
                }
            }
            SetTextColor(dc,self.config.color());
            DrawTextW(dc,text.as_ptr(),-1,&mut rect,0x800);
            BitBlt(target,0,0,self.width,self.height,dc,0,0,0x00cc0020);SelectObject(dc,font);SelectObject(dc,old);
        }
        if !bmp.is_null(){DeleteObject(bmp);}if !dc.is_null(){DeleteDC(dc);}
    }}
}
impl Drop for Overlay{fn drop(&mut self){unsafe{if IsWindow(self.window)!=0{DestroyWindow(self.window);}if !self.font.is_null(){DeleteObject(self.font);}}}}
unsafe extern "system" fn procedure(window:Hwnd,message:u32,w:usize,l:isize)->isize{unsafe{
    if message==WM_NCCREATE{SetWindowLongPtrW(window,GWLP_USERDATA,(*(l as *const CreateStruct)).parameters as isize);}
    let state=GetWindowLongPtrW(window,GWLP_USERDATA)as *mut Overlay;
    match message{WM_PAINT if !state.is_null()=>{(*state).paint();0},0x317|0x318 if !state.is_null()&&w!=0=>{(*state).draw(w as Hdc);0},WM_ERASEBKGND=>1,0x21=>3,0x84=>-1,WM_CLOSE=>0,_=>DefWindowProcW(window,message,w,l)}
}}
