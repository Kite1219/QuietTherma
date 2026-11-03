use std::{ffi::c_void, path::PathBuf, ptr, sync::atomic::{AtomicBool, AtomicU64, Ordering}};

pub static MINIMIZE_ON_CLOSE: AtomicBool = AtomicBool::new(false);
pub static ALWAYS_ON_TOP: AtomicBool = AtomicBool::new(false);
pub static REFRESH_SECONDS: AtomicU64 = AtomicU64::new(1);
pub static FPS_ENABLED:AtomicBool=AtomicBool::new(false);
pub const CHANGED_MESSAGE: u32 = 0x8001;
pub const FLUSH_MESSAGE: u32 = 0x8003;
pub const HOTKEY_TRY_MESSAGE:u32=0x800c;
pub const OVERLAY_TOGGLED_MESSAGE:u32=0x800d;
pub const LIVE_CONFIG_MESSAGE:u32=0x800e;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub minimize_on_close: bool,
    pub always_on_top: bool,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub refresh_seconds: u64,
    pub overlay_enabled:bool, pub overlay_monitor:usize, pub overlay_corner:usize,
    pub overlay_size:i32, pub overlay_color:usize, pub overlay_background:bool, pub overlay_outline:bool,
    pub overlay_opacity:i32, pub overlay_x:i32, pub overlay_y:i32, pub overlay_font:usize,
    pub overlay_cpu_label:String, pub overlay_gpu_label:String,
    pub overlay_cpu:bool,pub overlay_gpu:bool,pub overlay_fps:bool,pub overlay_memory:bool,
    pub overlay_rgb:Option<u32>,pub overlay_position:Option<(f64,f64)>,
    pub overlay_hotkey:Option<crate::hotkey::Shortcut>,
}
impl Default for Settings {
    fn default() -> Self { Self { minimize_on_close: false, always_on_top: false, start_with_windows:false, start_minimized:true, refresh_seconds: 1,
        overlay_enabled:false,overlay_monitor:0,overlay_corner:0,overlay_size:18,overlay_color:0,
        overlay_background:false,overlay_outline:false,overlay_opacity:100,overlay_x:20,overlay_y:20,overlay_font:0,
        overlay_cpu_label:"CPU".into(),overlay_gpu_label:"GPU".into(),
        overlay_cpu:true,overlay_gpu:true,overlay_fps:false,overlay_memory:false,overlay_rgb:None,overlay_position:None,overlay_hotkey:crate::hotkey::default_shortcut() } }
}
impl Settings {
    pub fn color(&self)->u32{self.overlay_rgb.unwrap_or([0xf0f0f0,0x7ed8ee,0xffdc50,0x91f06e][self.overlay_color.min(3)])}
    pub fn outline_color(&self)->u32{let color=self.color();if (color&0xff)*299+((color>>8)&0xff)*587+((color>>16)&0xff)*114>=128000{0}else{0xffffff}}
    pub fn cpu_label(&self)->String{clean_label(&self.overlay_cpu_label,"CPU")}
    pub fn gpu_label(&self)->String{clean_label(&self.overlay_gpu_label,"GPU")}
    pub fn path() -> PathBuf {
        std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.join("settings.ini")))
            .unwrap_or_else(|| PathBuf::from("settings.ini"))
    }
    pub fn load() -> Self {
        let mut s = Self::default();let(mut px,mut py)=(None,None);
        if let Ok(text) = std::fs::read_to_string(Self::path()) {
            for line in text.lines() {
                if let Some((key, value)) = line.split_once('=') {
                    match key.trim() {
                        "minimize_on_close" => s.minimize_on_close = value.trim() == "true",
                        "always_on_top" => s.always_on_top = value.trim() == "true",
                        "start_minimized" => s.start_minimized = value.trim() == "true",
                        "refresh_seconds" => if let Ok(n @ (1 | 2 | 5)) = value.trim().parse() { s.refresh_seconds = n; },
                        "overlay_enabled"=>s.overlay_enabled=value.trim()=="true",
                        "overlay_monitor"=>s.overlay_monitor=value.trim().parse::<usize>().unwrap_or(0).min(31),
                        "overlay_corner"=>s.overlay_corner=value.trim().parse::<usize>().unwrap_or(0).min(3),
                        "overlay_size"=>s.overlay_size=value.trim().parse::<i32>().unwrap_or(18).clamp(12,48),
                        "overlay_color"=>s.overlay_color=value.trim().parse::<usize>().unwrap_or(0).min(3),
                        "overlay_background"=>s.overlay_background=value.trim()=="true",
                        "overlay_outline"=>s.overlay_outline=value.trim()=="true",
                        "overlay_opacity"=>s.overlay_opacity=value.trim().parse::<i32>().unwrap_or(100).clamp(30,100),
                        "overlay_x"=>s.overlay_x=value.trim().parse::<i32>().unwrap_or(20).clamp(0,10000),
                        "overlay_y"=>s.overlay_y=value.trim().parse::<i32>().unwrap_or(20).clamp(0,10000),
                        "overlay_font"=>s.overlay_font=value.trim().parse::<usize>().unwrap_or(0).min(1),
                        "overlay_cpu_label"=>s.overlay_cpu_label=clean_label(value,"CPU"),
                        "overlay_gpu_label"=>s.overlay_gpu_label=clean_label(value,"GPU"),
                        "overlay_cpu"=>s.overlay_cpu=value.trim()=="true",
                        "overlay_gpu"=>s.overlay_gpu=value.trim()=="true",
                        "overlay_fps"=>s.overlay_fps=value.trim()=="true",
                        "overlay_memory"=>s.overlay_memory=value.trim()=="true",
                        "overlay_rgb"=>s.overlay_rgb=u32::from_str_radix(value.trim(),16).ok().filter(|v|*v<=0xffffff),
                        "overlay_pos_x"=>px=value.trim().parse::<f64>().ok().filter(|v|v.is_finite()&&*v>=0.0&&*v<=1.0),
                        "overlay_pos_y"=>py=value.trim().parse::<f64>().ok().filter(|v|v.is_finite()&&*v>=0.0&&*v<=1.0),
                        "overlay_hotkey"=>if let Ok(encoded)=value.trim().parse::<u32>(){if let Ok(shortcut)=crate::hotkey::decode(encoded){s.overlay_hotkey=shortcut;}},
                        _ => (),
                    }
                }
            }
        }
        s.overlay_position=px.zip(py);s.start_with_windows=crate::startup::enabled();s
    }
    pub fn publish(&self) {
        MINIMIZE_ON_CLOSE.store(self.minimize_on_close, Ordering::Relaxed);
        ALWAYS_ON_TOP.store(self.always_on_top, Ordering::Relaxed);
        REFRESH_SECONDS.store(self.refresh_seconds, Ordering::Relaxed);
        FPS_ENABLED.store(self.overlay_enabled&&self.overlay_fps,Ordering::Relaxed);
    }
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        let temporary = path.with_extension("ini.tmp");
        std::fs::write(&temporary, format!("minimize_on_close={}\nalways_on_top={}\nstart_minimized={}\nrefresh_seconds={}\n",
            self.minimize_on_close, self.always_on_top, self.start_minimized, self.refresh_seconds)+&format!(
                "overlay_enabled={}\noverlay_monitor={}\noverlay_corner={}\noverlay_size={}\noverlay_color={}\noverlay_background={}\noverlay_outline={}\noverlay_opacity={}\noverlay_x={}\noverlay_y={}\noverlay_font={}\noverlay_cpu_label={}\noverlay_gpu_label={}\n",
                self.overlay_enabled,self.overlay_monitor,self.overlay_corner,self.overlay_size,self.overlay_color,self.overlay_background,self.overlay_outline,
                self.overlay_opacity,self.overlay_x,self.overlay_y,self.overlay_font,self.cpu_label(),self.gpu_label())+&format!(
                "overlay_cpu={}\noverlay_gpu={}\noverlay_fps={}\noverlay_memory={}\noverlay_rgb={}\noverlay_pos_x={}\noverlay_pos_y={}\n",
                self.overlay_cpu,self.overlay_gpu,self.overlay_fps,self.overlay_memory,self.overlay_rgb.map(|v|format!("{v:06x}")).unwrap_or_default(),
                self.overlay_position.map(|v|format!("{:.6}",v.0)).unwrap_or_default(),self.overlay_position.map(|v|format!("{:.6}",v.1)).unwrap_or_default())+&format!("overlay_hotkey={}\n",self.overlay_hotkey.map(|s|s.encode()).unwrap_or(0)))
            .map_err(|e| format!("Couldn't save settings: {e}"))?;
        let before=crate::startup::enabled();crate::startup::set(self.start_with_windows)?;
        if let Err(e)=std::fs::rename(&temporary,&path){let _=crate::startup::set(before);return Err(format!("Couldn't save settings: {e}"));}
        self.publish();
        Ok(())
    }
}

fn clean_label(value:&str,fallback:&str)->String{let text:String=value.trim().chars().filter(|c|!c.is_control()&&*c!='=').take(16).collect();if text.is_empty(){fallback.into()}else{text}}

#[path="controls.rs"] pub(crate) mod controls;
#[path="interactive.rs"] mod interactive;

type H = *mut c_void;
#[repr(C)] struct WndClass {
    size:u32,style:u32,proc:Option<unsafe extern "system" fn(H,u32,usize,isize)->isize>,
    class_extra:i32,window_extra:i32,instance:H,icon:H,cursor:H,background:H,menu:*const u16,class:*const u16,small_icon:H,
}
#[repr(C)] struct CreateStruct {
    parameters:H,instance:H,menu:H,parent:H,height:i32,width:i32,y:i32,x:i32,style:i32,name:*const u16,class:*const u16,extended:u32,
}
#[repr(C)] struct Rect {left:i32,top:i32,right:i32,bottom:i32}
#[repr(C)] struct Paint {dc:H,erase:i32,rect:Rect,restore:i32,incremental:i32,reserved:[u8;32]}
#[repr(C)] struct Measure {kind:u32,id:u32,item:u32,width:u32,height:u32,data:usize}
#[link(name="kernel32")] extern "system" {fn GetModuleHandleW(name:*const u16)->H;fn GetLastError()->u32;}
#[link(name="user32")] extern "system" {
    fn RegisterClassExW(class:*const WndClass)->u16;
    fn LoadCursorW(instance:H,name:*const u16)->H;
    fn CreateWindowExW(ex:u32,class:*const u16,title:*const u16,style:u32,x:i32,y:i32,w:i32,h:i32,parent:H,menu:H,instance:H,param:H)->H;
    fn ShowWindow(window:H,command:i32)->i32;
    fn IsWindowVisible(window:H)->i32;fn IsIconic(window:H)->i32;
    fn GetDpiForWindow(window:H)->u32;
    fn SendMessageW(window:H,message:u32,w:usize,l:isize)->isize;
    fn DefWindowProcW(window:H,message:u32,w:usize,l:isize)->isize;
    fn SetWindowLongPtrW(window:H,index:i32,value:isize)->isize;
    fn GetWindowLongPtrW(window:H,index:i32)->isize;
    fn GetClientRect(window:H,rect:*mut Rect)->i32;
    fn FillRect(dc:H,rect:*const Rect,brush:H)->i32;
    fn SetFocus(window:H)->H;
    fn GetDlgItem(parent:H,id:i32)->H;
    fn BeginPaint(window:H,paint:*mut Paint)->H;
    fn EndPaint(window:H,paint:*const Paint)->i32;
    fn RedrawWindow(window:H,rect:*const Rect,region:H,flags:u32)->i32;
    fn GetFocus()->H;
    fn GetWindowTextW(window:H,text:*mut u16,count:i32)->i32;
    fn SetWindowTextW(window:H,text:*const u16)->i32;
    fn PostMessageW(window:H,message:u32,w:usize,l:isize)->i32;
    fn SetTimer(window:H,id:usize,milliseconds:u32,callback:*const c_void)->usize;
    fn KillTimer(window:H,id:usize)->i32;
    fn SetWindowPos(h:H,after:H,x:i32,y:i32,w:i32,height:i32,flags:u32)->i32;
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
struct Dialog {parent:H,close:H,top:H,refresh:H,theme:controls::Theme,owned:bool,
    color:Option<u32>,position:Option<(f64,f64)>,shortcut:Option<crate::hotkey::Shortcut>,saved:Settings,live_pending:bool,preview:H,general:Vec<H>,preview_controls:Vec<H>,standard:Vec<H>,history:H,processes:H,section:usize,forms_created:bool,error:Option<String>}

pub unsafe fn show(parent:H)->Result<H,String>{unsafe{
    let instance=GetModuleHandleW(ptr::null());
    let class_name=wide("QuietThermaSettings");
    let class=WndClass{size:std::mem::size_of::<WndClass>()as u32,style:3,proc:Some(dialog_proc),class_extra:0,window_extra:0,
        instance,icon:ptr::null_mut(),cursor:LoadCursorW(ptr::null_mut(),32512usize as *const u16),background:ptr::null_mut(),menu:ptr::null(),class:class_name.as_ptr(),small_icon:ptr::null_mut()};
    if RegisterClassExW(&class)==0&&GetLastError()!=1410{return Err("Couldn't open Settings.".into());}
    let dpi=GetDpiForWindow(parent).max(96);
    let scale=|n:i32|n*dpi as i32/96;
    let theme=controls::Theme::new(dpi);let font=theme.body;
    let saved=Settings::load();crate::history::register();
    let mut state=Box::new(Dialog{color:saved.overlay_rgb,position:saved.overlay_position,shortcut:saved.overlay_hotkey,saved:saved.clone(),live_pending:false,preview:ptr::null_mut(),general:Vec::new(),preview_controls:Vec::new(),standard:Vec::new(),history:ptr::null_mut(),processes:ptr::null_mut(),section:2,forms_created:false,error:None,parent,close:ptr::null_mut(),top:ptr::null_mut(),refresh:ptr::null_mut(),theme,owned:false});
    let mut frame=Rect{left:0,top:0,right:0,bottom:0};
    GetClientRect(parent,&mut frame);
    let window=CreateWindowExW(0x10000,class_name.as_ptr(),wide("Settings").as_ptr(),0x52000000,0,0,
        frame.right,frame.bottom,parent,ptr::null_mut(),instance,(&mut*state as *mut Dialog).cast());
    if window.is_null(){return Err("Couldn't create Settings window.".into());}
    let child=|class:&str,title:&str,extra:u32,id:usize,x:i32,y:i32,w:i32,h:i32|{
        let control=CreateWindowExW(0,wide(class).as_ptr(),wide(title).as_ptr(),0x50000000|extra,scale(x),scale(y),scale(w),scale(h),window,id as H,instance,ptr::null_mut());
        SendMessageW(control,0x30,font as usize,0);control
    };
    let label=|id:usize,text:&str,x:i32,y:i32,w:i32,h:i32,font:H,color:u32,bg:u32|{
        let control=child("STATIC",text,0,id,x,y,w,h);
        SetWindowLongPtrW(control,-21,((bg as isize)<<32)|color as isize);
        SendMessageW(control,0x30,font as usize,0);controls::install(control);control
    };
    label(200,"QuietTherma",30,21,280,32,state.theme.title,0xeee9e6,controls::BG);
    label(201,"Your system, at a glance.",30,56,280,20,state.theme.label,0xada39b,controls::BG);
    label(202,"Changes save automatically",740,36,205,24,state.theme.label,0x7ed8ee,controls::BG);
    let nav_main=child("BUTTON","Main",0x1000b,152,330,30,85,32);controls::install(nav_main);
    let nav_general=child("BUTTON","General",0x1000b,150,420,30,85,32);controls::install(nav_general);
    let nav_overlay=child("BUTTON","Overlay",0x1000b,151,510,30,85,32);controls::install(nav_overlay);
    let nav_processes=child("BUTTON","Processes",0x1000b,153,600,30,120,32);controls::install(nav_processes);
    state.history=child("QuietThermaHistory","Main",0,160,30,88,910,492);ShowWindow(state.history,0);
    label(123,"Reading sensors…",30,585,915,20,state.theme.label,0xada39b,controls::BG);
    SetTimer(window,2,1000,ptr::null());
    state.owned=true;
    let _=Box::into_raw(state);
    SendMessageW(window,0x111,152,0);layout_page(window);
    ShowWindow(window,5);
    RedrawWindow(window,ptr::null(),ptr::null_mut(),0x185);
    Ok(window)
}}
unsafe fn ensure_forms(window:H,pointer:*mut Dialog){unsafe{
    if (*pointer).forms_created{return;}
    let owned=(*pointer).owned;
    (*pointer).owned=false;
    let saved=Settings::load();
    (*pointer).color=saved.overlay_rgb;
    (*pointer).position=saved.overlay_position;
    (*pointer).shortcut=saved.overlay_hotkey;
    (*pointer).saved=saved.clone();
    let instance=GetModuleHandleW(ptr::null());
    let dpi=GetDpiForWindow(window).max(96);
    let scale=|n:i32|n*dpi as i32/96;
    let font=(*pointer).theme.body;
    interactive::register();
    crate::hotkey_picker::register();
    let created=std::cell::RefCell::new(Vec::new());
    let child=|class:&str,title:&str,extra:u32,id:usize,x:i32,y:i32,w:i32,h:i32|{
        let control=CreateWindowExW(0,wide(class).as_ptr(),wide(title).as_ptr(),0x50000000|extra,scale(x),scale(y),scale(w),scale(h),window,id as H,instance,ptr::null_mut());
        SendMessageW(control,0x30,font as usize,0);created.borrow_mut().push((id,control));control
    };
    let label=|id:usize,text:&str,x:i32,y:i32,w:i32,h:i32,font:H,color:u32,bg:u32|{
        let control=child("STATIC",text,0,id,x,y,w,h);
        SetWindowLongPtrW(control,-21,((bg as isize)<<32)|color as isize);
        SendMessageW(control,0x30,font as usize,0);controls::install(control);control
    };
    let toggle=|id:usize,name:&str,x:i32,y:i32,on:bool|{
        let control=child("BUTTON",name,0x1000b,id,x,y,44,30);controls::install(control);SendMessageW(control,0xf1,on as usize,0);control
    };
    (*pointer).general.push(label(0,"General",52,109,290,25,(*pointer).theme.heading,0xeee9e6,controls::CARD));
    (*pointer).general.push(label(0,"Window and reading preferences",52,139,290,20,(*pointer).theme.label,0xada39b,controls::CARD));
    for (id,title,description,y,on) in [(108,"Start with Windows","Launch when you sign in",166,saved.start_with_windows),(109,"Start minimized","Open in the tray on sign-in",214,saved.start_minimized),(101,"Close to tray","Keep monitoring after closing",262,saved.minimize_on_close),(102,"Always on top","Keep the monitor above windows",310,saved.always_on_top)]{
        (*pointer).general.push(label(0,title,52,y,215,24,font,0xeee9e6,controls::CARD));
        (*pointer).general.push(label(0,description,52,y+22,220,19,(*pointer).theme.label,0xada39b,controls::CARD));
        let h=toggle(id,title,282,y+4,on);(*pointer).general.push(h);if id==101{(*pointer).close=h;}if id==102{(*pointer).top=h;}
    }
    let combo=|id:usize,x:i32,y:i32,w:i32,items:Vec<String>,selected:usize|{
        let h=child("COMBOBOX","",0x00210213,id,x,y,w,190);
        for item in items{SendMessageW(h,0x143,0,wide(&item).as_ptr()as isize);}
        SendMessageW(h,0x153,usize::MAX,scale(30)as isize);SendMessageW(h,0x153,0,scale(28)as isize);
        SendMessageW(h,0x14e,selected,0);controls::install(h);h
    };
    let edit=|id:usize,x:i32,y:i32,w:i32,text:&str,numeric:bool|{
        let h=child("EDIT",text,0x10080|if numeric{0x2000}else{0},id,x+10,y+5,w-20,22);
        SendMessageW(h,0xc5,if numeric{5}else{16},0);controls::install(h);h
    };
    let strings=|items:&[&str]|items.iter().map(|s|s.to_string()).collect();
    (*pointer).general.push(label(0,"Refresh interval",52,363,145,24,font,0xeee9e6,controls::CARD));
    (*pointer).refresh=combo(103,206,354,132,strings(&["1 second","2 seconds","5 seconds"]),match saved.refresh_seconds{2=>1,5=>2,_=>0});(*pointer).general.push((*pointer).refresh);
    label(0,"On-screen display",402,109,420,25,(*pointer).theme.heading,0xeee9e6,controls::CARD);
    label(0,"CPU / GPU temperature and usage",402,139,440,20,(*pointer).theme.label,0xada39b,controls::CARD);
    toggle(110,"Show on-screen display",874,111,saved.overlay_enabled);
    let field_label=|text:&str,x,y,w|label(0,text,x,y,w,18,(*pointer).theme.label,0xada39b,controls::CARD);
    field_label("Position preset",402,174,240);field_label("Font",666,174,250);
    combo(112,402,193,240,strings(&["Top left","Top right","Bottom left","Bottom right","Custom (dragged)"]),if saved.overlay_position.is_some(){4}else{saved.overlay_corner});
    combo(119,666,193,250,strings(&["Segoe UI","Consolas"]),saved.overlay_font);
    field_label("Text size",402,237,240);field_label("Text color",666,237,250);
    child("QuietThermaSlider",&saved.overlay_size.to_string(),0x10000,113,402,255,240,34);
    let hidden=combo(114,666,256,156,strings(&["White","Gold","Cyan","Green"]),saved.overlay_color);ShowWindow(hidden,0);
    for (i,name) in ["White","Gold","Cyan","Green","Custom color"].iter().enumerate(){let h=child("BUTTON",name,0x1000b,140+i,666+i as i32*40,255,30,32);controls::install(h);if i==4{SetWindowLongPtrW(h,-21,saved.overlay_rgb.map(|v|v as isize).unwrap_or(-1));}}
    label(0,"Dark background",402,307,170,24,font,0xeee9e6,controls::CARD);
    toggle(115,"Dark background",598,302,saved.overlay_background);
    label(0,"Opacity",666,307,76,24,font,0xeee9e6,controls::CARD);
    edit(116,750,302,68,&saved.overlay_opacity.to_string(),true);
    label(0,"%",831,307,26,24,(*pointer).theme.label,0xada39b,controls::CARD);
    field_label("Horizontal inset",402,340,115);field_label("Vertical inset",526,340,116);
    edit(117,402,359,115,&saved.overlay_x.to_string(),true);edit(118,526,359,116,&saved.overlay_y.to_string(),true);
    field_label("CPU label",666,340,120);field_label("GPU label",798,340,118);
    edit(120,666,359,120,&saved.cpu_label(),false);edit(121,798,359,118,&saved.gpu_label(),false);
    (*pointer).preview_controls.push(field_label("Show / hide shortcut",402,408,330));
    let shortcut=child("QuietThermaHotkey","",0x10000,170,402,428,330,34);
    crate::hotkey_picker::set(shortcut,saved.overlay_hotkey);(*pointer).preview_controls.push(shortcut);
    (*pointer).preview_controls.push(label(0,"Click and press keys.\nBackspace clears.",750,421,166,43,(*pointer).theme.label,0xada39b,controls::CARD));
    label(122,"Overlay ignores clicks and stays visible when the monitor is minimized.",30,423,915,38,(*pointer).theme.label,0xada39b,controls::BG);
    (*pointer).preview_controls.push(label(0,"Preview",52,109,290,25,(*pointer).theme.heading,0xeee9e6,controls::CARD));
    (*pointer).preview_controls.push(label(0,"Drag the readings to position them",52,139,286,22,(*pointer).theme.label,0xada39b,controls::CARD));
    (*pointer).preview=child("QuietThermaPreview","Overlay preview",0,133,52,170,286,150);
    interactive::set_preview((*pointer).preview,saved.clone());(*pointer).preview_controls.push((*pointer).preview);
    for (id,name,x,on) in [(130,"CPU",52,saved.overlay_cpu),(131,"GPU",124,saved.overlay_gpu),(132,"FPS",196,saved.overlay_fps),(172,"RAM",268,saved.overlay_memory)]{
        let check=child("BUTTON",name,0x1000b,id,x,333,20,26);controls::install(check);SendMessageW(check,0xf1,on as usize,0);(*pointer).preview_controls.push(check);
        (*pointer).preview_controls.push(label(0,name,x+26,338,40,24,font,0xeee9e6,controls::CARD));
    }
    let count=crate::ui::overlay_monitor_count();
    (*pointer).preview_controls.push(combo(111,52,369,286,(0..count).map(|i|if i==0{"Display 1 (primary)".into()}else{format!("Display {}",i+1)}).collect(),saved.overlay_monitor.min(count-1)));
    (*pointer).preview_controls.push(label(0,"Text outline",52,424,215,24,font,0xeee9e6,controls::CARD));
    (*pointer).preview_controls.push(toggle(171,"Text outline",282,420,saved.overlay_outline));
    (*pointer).standard=created.borrow().iter().map(|(_,h)|*h).collect();
    (*pointer).forms_created=true;
    (*pointer).owned=owned;
}}

unsafe fn layout_page(window:H){unsafe{
    let dpi=GetDpiForWindow(window).max(96);let s=|n:i32|n*dpi as i32/96;let mut r=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(window,&mut r);
    SetWindowPos(GetDlgItem(window,160),ptr::null_mut(),s(30),s(88),(r.right-s(60)).max(s(910)),(r.bottom-s(118)).max(s(430)),0x14);
    SetWindowPos(GetDlgItem(window,123),ptr::null_mut(),s(30),r.bottom-s(24),(r.right-s(60)).max(s(910)),s(20),0x14);
    let tasks=GetDlgItem(window,180);if !tasks.is_null(){SetWindowPos(tasks,ptr::null_mut(),s(30),s(88),(r.right-s(60)).max(s(910)),(r.bottom-s(118)).max(s(430)),0x14);}
}}

unsafe fn draw_page(window:H,dc:H,state:*mut Dialog){unsafe{
    let dpi=GetDpiForWindow(window).max(96);let s=|n|n*dpi as i32/96;let mut rect=Rect{left:0,top:0,right:0,bottom:0};GetClientRect(window,&mut rect);
    FillRect(dc,&rect,(*state).theme.background);
    if (*state).section>=2{return;}
    let card_height=if (*state).section==1{394}else{318};
    for (x,y,w,h) in [(30,88,330,card_height),(380,88,560,card_height)]{controls::rounded(dc,s(x),s(y),s(x+w),s(y+h),s(20),controls::CARD,0x2b2521);}
    for (id,x,y,w) in [(116,750,302,68),(117,402,359,115),(118,526,359,116),(120,666,359,120),(121,798,359,118)]{
        controls::rounded(dc,s(x),s(y),s(x+w),s(y+32),s(10),controls::FIELD,if GetFocus()==GetDlgItem(window,id){0x7ed8ee}else{0x3b3430});
    }
}}

unsafe fn apply_page(window:H,state:*mut Dialog){unsafe{
    apply_page_mode(window,state,true);
}}
unsafe fn apply_live(window:H,state:*mut Dialog){unsafe{
    apply_page_mode(window,state,false);
    if SetTimer(window,1,400,ptr::null())==0{apply_page(window,state);}
}}
unsafe fn apply_page_mode(window:H,state:*mut Dialog,persist:bool){unsafe{
    if !(*state).owned||!(*state).forms_created{return;}
    KillTimer(window,1);
    let control=|id|GetDlgItem(window,id);
    let selected=|id|SendMessageW(control(id),0x147,0,0).max(0)as usize;
    let text=|id|{let mut buf=[0u16;64];let count=GetWindowTextW(control(id),buf.as_mut_ptr(),64).max(0)as usize;String::from_utf16_lossy(&buf[..count])};
    let number=|id,lo,hi|text(id).parse::<i32>().ok().filter(|v|*v>=lo&&*v<=hi);
    let current=(*state).saved.clone();
    let (size,opacity,x,y)=(number(113,12,48),number(116,30,100),number(117,0,10000),number(118,0,10000));
    let invalid=size.is_none()||opacity.is_none()||x.is_none()||y.is_none();
    let candidate=Settings{
        minimize_on_close:SendMessageW((*state).close,0xf0,0,0)==1,
        always_on_top:SendMessageW((*state).top,0xf0,0,0)==1,
        start_with_windows:SendMessageW(control(108),0xf0,0,0)==1,
        start_minimized:SendMessageW(control(109),0xf0,0,0)==1,
        refresh_seconds:match SendMessageW((*state).refresh,0x147,0,0){1=>2,2=>5,_=>1},
        overlay_enabled:SendMessageW(control(110),0xf0,0,0)==1,
        overlay_monitor:selected(111),overlay_corner:if selected(112)<4{selected(112)}else{current.overlay_corner},overlay_size:size.unwrap_or(current.overlay_size),overlay_color:selected(114),
        overlay_background:SendMessageW(control(115),0xf0,0,0)==1,overlay_outline:SendMessageW(control(171),0xf0,0,0)==1,overlay_opacity:opacity.unwrap_or(current.overlay_opacity),
        overlay_x:x.unwrap_or(current.overlay_x),overlay_y:y.unwrap_or(current.overlay_y),overlay_font:selected(119),
        overlay_cpu:SendMessageW(control(130),0xf0,0,0)==1,overlay_gpu:SendMessageW(control(131),0xf0,0,0)==1,overlay_fps:SendMessageW(control(132),0xf0,0,0)==1,overlay_memory:SendMessageW(control(172),0xf0,0,0)==1,
        overlay_rgb:(*state).color,overlay_position:(*state).position,
        overlay_cpu_label:clean_label(&text(120),"CPU"),overlay_gpu_label:clean_label(&text(121),"GPU"),
        overlay_hotkey:(*state).shortcut,
    };
    interactive::set_preview((*state).preview,candidate.clone());
    let status=control(122);
    if !persist{
        (*state).live_pending=true;
        SendMessageW((*state).parent,LIVE_CONFIG_MESSAGE,0,&candidate as *const Settings as isize);
        return;
    }
    if candidate==current&&(*state).live_pending{SendMessageW((*state).parent,LIVE_CONFIG_MESSAGE,0,&candidate as *const Settings as isize);(*state).live_pending=false;}
    if candidate!=current{
        let shortcut_changed=candidate.overlay_hotkey!=current.overlay_hotkey;
        if shortcut_changed&&SendMessageW((*state).parent,HOTKEY_TRY_MESSAGE,candidate.overlay_hotkey.map(|s|s.encode()).unwrap_or(0)as usize,0)==0{
            (*state).shortcut=current.overlay_hotkey;crate::hotkey_picker::set(control(170),current.overlay_hotkey);return;
        }
        if let Err(e)=candidate.save(){
            if shortcut_changed{SendMessageW((*state).parent,HOTKEY_TRY_MESSAGE,current.overlay_hotkey.map(|s|s.encode()).unwrap_or(0)as usize,0);(*state).shortcut=current.overlay_hotkey;crate::hotkey_picker::set(control(170),current.overlay_hotkey);}
            SendMessageW((*state).parent,LIVE_CONFIG_MESSAGE,0,&current as *const Settings as isize);
            (*state).live_pending=false;
            SetWindowTextW(status,wide(&e).as_ptr());(*state).error=Some(e);SendMessageW(control(108),0xf1,current.start_with_windows as usize,0);return;
        }
        (*state).saved=candidate;
        (*state).live_pending=false;
        (*state).error=None;
        // Apply after the control finishes its own click/selection handling.
        PostMessageW((*state).parent,CHANGED_MESSAGE,0,0);
    }
    SetWindowTextW(status,wide(if invalid{"Use text size 12-48, opacity 30-100%, insets 0-10000. Invalid numbers keep their last valid value."}
        else{footer_hint()}).as_ptr());
}}
fn footer_hint()->&'static str{"The overlay shortcut works while QuietTherma is in the tray. Changes save automatically."}
unsafe fn set_text_if_changed(window:H,value:&str){unsafe{
    let mut current=[0u16;512];let length=GetWindowTextW(window,current.as_mut_ptr(),current.len()as i32).max(0)as usize;
    if !value.encode_utf16().eq(current[..length].iter().copied()){SetWindowTextW(window,wide(value).as_ptr());}
}}
pub(crate) unsafe fn shortcut_status(window:H,error:Option<&str>){unsafe{
    if window.is_null(){return;}let state=GetWindowLongPtrW(window,-21)as *mut Dialog;if state.is_null(){return;}
    (*state).error=error.map(str::to_owned);SetWindowTextW(GetDlgItem(window,122),wide(error.unwrap_or(footer_hint())).as_ptr());
}}
unsafe extern "system" fn dialog_proc(window:H,message:u32,w:usize,l:isize)->isize{unsafe{
    if message==0x81{SetWindowLongPtrW(window,-21,(*(l as *const CreateStruct)).parameters as isize);}
    let pointer=GetWindowLongPtrW(window,-21)as *mut Dialog;
    if pointer.is_null(){return DefWindowProcW(window,message,w,l);}
    match message{
        0x111=>{
            let id=w&0xffff;let notification=(w>>16)&0xffff;
            if id==2||id==105{
                SendMessageW(window,0x111,152,0);
            }else if (*pointer).owned{
                if notification==0&&[101,102,108,109,110,115,130,131,132,171,172].contains(&id){
                    let control=GetDlgItem(window,id as i32);let on=SendMessageW(control,0xf0,0,0)==0;SendMessageW(control,0xf1,on as usize,0);apply_page(window,pointer);
                }else if notification==1&&[103,111,112,114,119].contains(&id){if id==112&&SendMessageW(GetDlgItem(window,112),0x147,0,0)<4{(*pointer).position=None;}if id==114{(*pointer).color=None;}apply_page(window,pointer);}
                else if notification==0&&(140..=143).contains(&id){(*pointer).color=None;SendMessageW(GetDlgItem(window,114),0x14e,id-140,0);apply_page(window,pointer);}
                else if notification==0&&id==144{if let Some(color)=interactive::choose_color(window,(*pointer).saved.color()){(*pointer).color=Some(color);SetWindowLongPtrW(GetDlgItem(window,144),-21,color as isize);apply_page(window,pointer);RedrawWindow(window,ptr::null(),ptr::null_mut(),0x185);}}
                else if notification==0&&(150..=153).contains(&id){
                    if id==150||id==151{ensure_forms(window,pointer);}
                    apply_page(window,pointer);let section=id-150;(*pointer).section=section;
                    for h in &(*pointer).standard{ShowWindow(*h,if section>=2{0}else{5});}
                    ShowWindow(GetDlgItem(window,114),0);
                    for h in &(*pointer).general{ShowWindow(*h,if section==0{5}else{0});}
                    for h in &(*pointer).preview_controls{ShowWindow(*h,if section==1{5}else{0});}
                    ShowWindow((*pointer).history,if section==2{5}else{0});
                    ShowWindow(GetDlgItem(window,123),if section==2{5}else{0});
                    if section==3&&(*pointer).processes.is_null(){(*pointer).processes=crate::processes::create(window);layout_page(window);}
                    ShowWindow((*pointer).processes,if section==3{5}else{0});
                    crate::processes::active((*pointer).processes,section==3&&IsWindowVisible(window)!=0&&IsIconic((*pointer).parent)==0);
                    let dpi=GetDpiForWindow(window).max(96);let s=|n:i32|n*dpi as i32/96;
                    SetWindowPos(GetDlgItem(window,122),ptr::null_mut(),s(30),s(if section==1{499}else{423}),s(915),s(38),0x14);
                    ShowWindow(GetDlgItem(window,122),if section>=2{0}else{5});
                    for nav in 150..=153{SetWindowLongPtrW(GetDlgItem(window,nav),-21,(nav as usize==id)as isize);}
                    SetWindowTextW(GetDlgItem(window,202),wide(if section==2{"Live monitoring"}else if section==3{"Pauses when hidden"}else{"Changes save automatically"}).as_ptr());
                    RedrawWindow(window,ptr::null(),ptr::null_mut(),0x185);
                }
                else if notification==0x300&&[113,116,117,118,120,121].contains(&id){if id==117||id==118{(*pointer).position=None;SendMessageW(GetDlgItem(window,112),0x14e,(*pointer).saved.overlay_corner,0);}
                    if SetTimer(window,1,400,ptr::null())==0{apply_page(window,pointer);}
                }
            }0
        },
        0x114 if l!=0=>{apply_live(window,pointer);0},
        interactive::PREVIEW_CHANGED=>{(*pointer).position=interactive::position((*pointer).preview);SendMessageW(GetDlgItem(window,112),0x14e,4,0);if w!=0{apply_page(window,pointer);}else{apply_live(window,pointer);}0},
        crate::hotkey_picker::CAPTURE_MESSAGE=>{
            if w!=0{apply_page(window,pointer);}SendMessageW((*pointer).parent,crate::hotkey_picker::CAPTURE_MESSAGE,w,0);0
        },
        crate::hotkey_picker::PICKED_MESSAGE=>{
            if let Ok(shortcut)=crate::hotkey::decode(w as u32){(*pointer).shortcut=shortcut;apply_page(window,pointer);crate::hotkey_picker::set(GetDlgItem(window,170),(*pointer).shortcut);}0
        },
        OVERLAY_TOGGLED_MESSAGE=>{
            (*pointer).saved=Settings::load();
            if (*pointer).forms_created{SendMessageW(GetDlgItem(window,110),0xf1,w,0);interactive::set_preview((*pointer).preview,(*pointer).saved.clone());}0
        },
        0x113 if w==1=>{apply_page(window,pointer);0},
        0x113 if w==2=>{if (*pointer).owned&&IsWindowVisible(window)!=0&&IsIconic((*pointer).parent)==0{
            if (*pointer).section==2{crate::history::refresh((*pointer).history);if let Some(sample)=crate::ui::latest_sample(){set_text_if_changed(GetDlgItem(window,123),&sample.status);}}
            else if (*pointer).section<2&&(*pointer).forms_created{let status=if let Some(ref error)=(*pointer).error{error.clone()}else if FPS_ENABLED.load(Ordering::Relaxed){let fps=crate::fps::reading();if fps.status.is_empty(){"FPS follows the foreground application; waiting for frames.".into()}else{fps.status}}else{footer_hint().into()};set_text_if_changed(GetDlgItem(window,122),&status);}
        }0},
        FLUSH_MESSAGE=>{apply_page(window,pointer);0},
        0x8022=>{crate::processes::active((*pointer).processes,w!=0&&(*pointer).section==3);0},
        0x803f=>(*pointer).section as isize,
        0x10=>{apply_page(window,pointer);SendMessageW((*pointer).parent,0x10,0,0);0},
        0x5=>{layout_page(window);0},
        0x2b=>{if controls::draw_item(l,controls::CARD){1}else{0}},
        0x2c=>{let item=&mut *(l as *mut Measure);item.height=28*GetDpiForWindow(window).max(96)/96;1},
        0x133=>{controls::text_colors(w as H,0xeee9e6,controls::FIELD);(*pointer).theme.field as isize},
        0x134=>{controls::text_colors(w as H,0xeee9e6,controls::CARD);(*pointer).theme.card as isize},
        0x138=>{let data=GetWindowLongPtrW(l as H,-21);let bg=(data>>32)as u32;controls::text_colors(w as H,data as u32,bg);if bg==controls::BG{(*pointer).theme.background as isize}else{(*pointer).theme.card as isize}},
        0xf=>{let mut paint:Paint=std::mem::zeroed();let dc=BeginPaint(window,&mut paint);draw_page(window,dc,pointer);EndPaint(window,&paint);0},
        0x318 if w!=0=>{draw_page(window,w as H,pointer);0},
        0x14=>1,
        0x400=>0,
        0x82=>{let owned=(*pointer).owned;KillTimer(window,1);KillTimer(window,2);SetWindowLongPtrW(window,-21,0);if owned{drop(Box::from_raw(pointer));}DefWindowProcW(window,message,w,l)},
        _=>DefWindowProcW(window,message,w,l),
    }
}}
