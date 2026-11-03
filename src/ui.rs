//! Native window, tray, and telemetry for the unified tabbed interface.
use std::{ffi::c_void, ptr, sync::atomic::Ordering};

#[path="overlay.rs"] mod overlay;
pub(crate) fn overlay_monitor_count()->usize{overlay::monitors().len().max(1)}
pub(crate) fn monitor_size(index:usize)->(i32,i32){let list=overlay::monitors();list.get(index).or_else(||list.first()).map(|r|(r.right-r.left,r.bottom-r.top)).unwrap_or((1920,1080))}

static LATEST_SAMPLE:std::sync::Mutex<Option<crate::Sample>>=std::sync::Mutex::new(None);
pub(crate) fn latest_sample()->Option<crate::Sample>{LATEST_SAMPLE.lock().ok().and_then(|s|s.clone())}
pub(crate) fn osd_text(config:&crate::settings::Settings,sample:Option<&crate::Sample>)->String{
    let value=|v:Option<f64>|v.filter(|v|v.is_finite()).map(|v|format!("{v:.0}")).unwrap_or_else(||"--".into());
    let empty=crate::Sample::default();let s=sample.unwrap_or(&empty);let mut lines=Vec::new();
    if config.overlay_cpu{lines.push(format!("{}  {} °C   {} %",config.cpu_label(),value(s.cpu_temp),value(s.cpu_usage)));}
    if config.overlay_gpu{lines.push(format!("{}  {} °C   {} %",config.gpu_label(),value(s.gpu_temp),value(s.gpu_usage)));}
    if config.overlay_fps{lines.push(format!("FPS  {}",value(crate::fps::reading().value)));}if config.overlay_memory{lines.push(format!("RAM  {} %",value(s.memory_usage)));}lines.join("\n")
}

type Handle = *mut c_void;
type Hwnd = Handle;
type Hdc = Handle;
type Lresult = isize;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point { x: i32, y: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
struct WindowClass {
    size: u32, style: u32,
    procedure: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> Lresult>,
    class_extra: i32, window_extra: i32, instance: Handle, icon: Handle,
    cursor: Handle, background: Handle, menu_name: *const u16,
    class_name: *const u16, small_icon: Handle,
}
#[repr(C)]
struct CreateStruct {
    parameters: *mut c_void, instance: Handle, menu: Handle, parent: Hwnd,
    height: i32, width: i32, y: i32, x: i32, style: i32,
    name: *const u16, class: *const u16, extended_style: u32,
}
#[repr(C)]
struct Message {
    window: Hwnd, message: u32, wparam: usize, lparam: isize, time: u32,
    point: Point, private: u32,
}
#[repr(C)]
struct PaintStruct {
    dc: Hdc, erase: i32, rectangle: Rect, restore: i32, incremental: i32,
    reserved: [u8; 32],
}
#[repr(C)]
struct MinMaxInfo {
    reserved: Point, maximum_size: Point, maximum_position: Point,
    minimum_track: Point, maximum_track: Point,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetLastError() -> u32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn GetDpiForWindow(window: Hwnd) -> u32;
    fn GetDpiForSystem() -> u32;
    fn RegisterClassExW(class: *const WindowClass) -> u16;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    fn CreateWindowExW(extended_style: u32, class: *const u16, title: *const u16,
        style: u32, x: i32, y: i32, width: i32, height: i32, parent: Hwnd,
        menu: Handle, instance: Handle, parameters: *mut c_void) -> Hwnd;
    fn AdjustWindowRectExForDpi(rectangle: *mut Rect, style: u32, menu: i32, extended_style: u32, dpi: u32) -> i32;
    fn ShowWindow(window: Hwnd, command: i32) -> i32;
    fn IsIconic(window:Hwnd)->i32;
    fn UpdateWindow(window: Hwnd) -> i32;
    fn GetMessageW(message: *mut Message, window: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> Lresult;
    fn DefWindowProcW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> Lresult;
    fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    fn SetTimer(window: Hwnd, id: usize, milliseconds: u32, callback: *const c_void) -> usize;
    fn KillTimer(window: Hwnd, id: usize) -> i32;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(window: Hwnd) -> i32;
    fn GetClientRect(window: Hwnd, rectangle: *mut Rect) -> i32;
    fn GetDC(window: Hwnd) -> Hdc;
    fn ReleaseDC(window: Hwnd, dc: Hdc) -> i32;
    fn BeginPaint(window: Hwnd, paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(window: Hwnd, paint: *const PaintStruct) -> i32;
    fn InvalidateRect(window: Hwnd, rectangle: *const Rect, erase: i32) -> i32;
    fn FillRect(dc: Hdc, rectangle: *const Rect, brush: Handle) -> i32;
    fn DrawTextW(dc: Hdc, text: *const u16, length: i32, rectangle: *mut Rect, format: u32) -> i32;
    fn SetWindowPos(window: Hwnd, after: Hwnd, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn IsWindow(window: Hwnd) -> i32;
    fn IsWindowVisible(window:Hwnd)->i32;
    fn FindWindowW(class:*const u16,title:*const u16)->Hwnd;
    fn IsDialogMessageW(window: Hwnd, message: *mut Message) -> i32;
    fn PostMessageW(window:Hwnd,message:u32,w:usize,l:isize)->i32;
    fn SendMessageW(window:Hwnd,message:u32,w:usize,l:isize)->isize;
    fn LoadImageW(instance:Handle,name:*const u16,kind:u32,width:i32,height:i32,flags:u32)->Handle;
    fn RegisterWindowMessageW(name:*const u16)->u32;
    fn CreatePopupMenu()->Handle;
    fn AppendMenuW(menu:Handle,flags:u32,id:usize,text:*const u16)->i32;
    fn TrackPopupMenu(menu:Handle,flags:u32,x:i32,y:i32,reserved:i32,window:Hwnd,rect:*const Rect)->u32;
    fn DestroyMenu(menu:Handle)->i32;
    fn GetCursorPos(point:*mut Point)->i32;
    fn SetForegroundWindow(window:Hwnd)->i32;
    fn MessageBoxW(window:Hwnd,text:*const u16,title:*const u16,flags:u32)->i32;
}
#[repr(C)]
struct NotifyIconData {
    size:u32,window:Hwnd,id:u32,flags:u32,callback:u32,icon:Handle,tip:[u16;128],
    state:u32,state_mask:u32,info:[u16;256],timeout:u32,title:[u16;64],info_flags:u32,guid:[u8;16],balloon:Handle,
}
#[link(name="shell32")]
unsafe extern "system" {fn Shell_NotifyIconW(action:u32,data:*mut NotifyIconData)->i32;}
#[link(name="gdi32")]extern "system"{
    fn CreateSolidBrush(color:u32)->Handle;fn DeleteObject(object:Handle)->i32;
    fn CreateCompatibleDC(dc:Hdc)->Hdc;fn DeleteDC(dc:Hdc)->i32;
    fn CreateCompatibleBitmap(dc:Hdc,width:i32,height:i32)->Handle;
    fn SelectObject(dc:Hdc,object:Handle)->Handle;fn SetBkMode(dc:Hdc,mode:i32)->i32;fn SetTextColor(dc:Hdc,color:u32)->u32;
    fn CreateFontW(height:i32,width:i32,escapement:i32,orientation:i32,weight:i32,italic:u32,underline:u32,strikeout:u32,charset:u32,output_precision:u32,clip_precision:u32,quality:u32,pitch_and_family:u32,face:*const u16)->Handle;
    fn BitBlt(destination:Hdc,x:i32,y:i32,width:i32,height:i32,source:Hdc,source_x:i32,source_y:i32,operation:u32)->i32;
}
const WM_NCCREATE: u32 = 0x0081;
const WM_PAINT: u32 = 0x000f;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SIZE: u32 = 0x0005;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_TIMER: u32 = 0x0113;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_DPICHANGED: u32 = 0x02e0;
const GWLP_USERDATA: i32 = -21;
const WINDOW_STYLE: u32 = 0x02cf0000;
const BG:u32=crate::settings::controls::BG;
fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(Some(0)).collect() }
fn scaled(value: i32, dpi: u32) -> i32 { (value as i64 * dpi as i64 / 96) as i32 }

struct State {
    receiver:crate::SampleMailbox,sample:Option<crate::Sample>,
    settings_window:Hwnd,tray_added:bool,tray_pending:bool,taskbar_message:u32,overlay:Option<Box<overlay::Overlay>>,
    shortcut:Option<crate::hotkey::Registration>,shortcut_capturing:bool,
}
pub fn restore_existing(){unsafe{let window=FindWindowW(wide("TempMonitoringRustWindow").as_ptr(),ptr::null());if !window.is_null(){SendMessageW(window,0x111,401,0);}}}

/// Runs one native window. The receiver is drained once per second; the UI
/// never waits for telemetry and the normal Windows message loop stays idle.
pub fn run(receiver: crate::SampleMailbox) -> Result<(), String> {
    let arguments: Vec<_> = std::env::args_os().collect();
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        let instance = GetModuleHandleW(ptr::null());
        let class_name = wide("TempMonitoringRustWindow");
        let class = WindowClass { size: std::mem::size_of::<WindowClass>() as u32,
            style: 3, procedure: Some(window_proc), class_extra: 0, window_extra: 0,
            instance, icon: app_icon(32,GetDpiForSystem().max(96)), cursor: LoadCursorW(ptr::null_mut(), 32512usize as *const u16),
            background: ptr::null_mut(), menu_name: ptr::null(), class_name: class_name.as_ptr(), small_icon: app_icon(16,GetDpiForSystem().max(96)) };
        if RegisterClassExW(&class) == 0 && GetLastError() != 1410 {
            return Err(format!("Could not register the monitoring window (Windows error {}).", GetLastError()));
        }
        let mut state=Box::new(State{receiver,sample:None,settings_window:ptr::null_mut(),tray_added:false,tray_pending:false,overlay:None,shortcut:None,shortcut_capturing:false,
            taskbar_message:RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())});
        state.sample=state.receiver.take();
        let title = wide("QuietTherma");
        let initial_dpi = GetDpiForSystem().max(96);
        let mut frame = Rect { left: 0, top: 0, right: scaled(970, initial_dpi), bottom: scaled(610, initial_dpi) };
        AdjustWindowRectExForDpi(&mut frame, WINDOW_STYLE, 0, 0, initial_dpi);
        let window = CreateWindowExW(0, class_name.as_ptr(), title.as_ptr(), WINDOW_STYLE,
            i32::MIN, i32::MIN, frame.right - frame.left, frame.bottom - frame.top,
            ptr::null_mut(), ptr::null_mut(), instance, (&mut *state as *mut State).cast());
        if window.is_null() {
            return Err(format!("Could not create the monitoring window (Windows error {}).", GetLastError()));
        }
        state.shortcut=Some(crate::hotkey::Registration::new(window));
        match crate::settings::show(window){Ok(page)=>state.settings_window=page,Err(e)=>{DestroyWindow(window);return Err(e);}}
        if SetTimer(window, 1, 1000, ptr::null()) == 0 {
            let error = GetLastError();
            DestroyWindow(window);
            return Err(format!("Could not start the display refresh timer (Windows error {error})."));
        }
        apply_settings(window,&mut *state);
        let hidden=arguments.iter().any(|a|a=="--hidden");
        let minimized=arguments.iter().any(|a|a=="--startup")&&crate::settings::Settings::load().start_minimized;
        // The root was created hidden. Avoid ShowWindow entirely for silent
        // launches: its first call can honor the launcher's STARTUPINFO instead.
        // Explorer may not have created its notification area at sign-in yet.
        if !hidden{
            if minimized{ensure_tray(window,&mut *state);}else{ShowWindow(window,5);UpdateWindow(window);}
        }
        let mut message: Message = std::mem::zeroed();
        loop {
            let result = GetMessageW(&mut message, ptr::null_mut(), 0, 0);
            if result == 0 { return Ok(()); }
            if result == -1 {
                let error = GetLastError();
                DestroyWindow(window);
                return Err(format!("The monitoring window stopped (Windows error {error})."));
            }
            if message.message!=0x312&&IsWindow((*state).settings_window)!=0 && IsDialogMessageW(state.settings_window,&mut message)!=0 {continue;}
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> Lresult {
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam as *const CreateStruct);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.parameters as isize);
        }
        let state_ptr = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut State;
        if !state_ptr.is_null() && message==(*state_ptr).taskbar_message && message!=0 {
            (*state_ptr).tray_added=false;
            if crate::settings::MINIMIZE_ON_CLOSE.load(Ordering::Relaxed)||IsWindowVisible(window)==0 {ensure_tray(window,state_ptr);}
            return 0;
        }
        match message {
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(window).max(96);
                let info = &mut *(lparam as *mut MinMaxInfo);
                info.minimum_track = Point { x: scaled(1000, dpi), y: scaled(650, dpi) };
                0
            }
            WM_DPICHANGED => {
                let rectangle = &*(lparam as *const Rect);
                SetWindowPos(window, ptr::null_mut(), rectangle.left, rectangle.top,
                    rectangle.right - rectangle.left, rectangle.bottom - rectangle.top, 0x0014);
                InvalidateRect(window, ptr::null(), 0);
                0
            }
            0x2b=>{if crate::settings::controls::draw_item(lparam,BG){1}else{0}},
            WM_ERASEBKGND => 1,
            WM_SIZE => {
                if !state_ptr.is_null(){let state=&mut *state_ptr;let mut rect=Rect::default();GetClientRect(window,&mut rect);
                    if IsWindow(state.settings_window)!=0{SetWindowPos(state.settings_window,ptr::null_mut(),0,0,rect.right,rect.bottom,0x0014);SendMessageW(state.settings_window,0x8022,(wparam!=1&&IsWindowVisible(window)!=0)as usize,0);}}
                InvalidateRect(window, ptr::null(), 0); 0
            }
            0x18 if !state_ptr.is_null()=>{if IsWindow((*state_ptr).settings_window)!=0{SendMessageW((*state_ptr).settings_window,0x8022,(wparam!=0&&IsIconic(window)==0)as usize,0);}DefWindowProcW(window,message,wparam,lparam)}
            0x111 if (401..=403).contains(&(wparam as u32&0xffff)) && !state_ptr.is_null()=>{tray_action(window,state_ptr,wparam as u32&0xffff);0}
            crate::settings::CHANGED_MESSAGE if !state_ptr.is_null()=>{apply_settings(window,state_ptr);0}
            crate::settings::LIVE_CONFIG_MESSAGE if !state_ptr.is_null()&&lparam!=0=>{apply_config(window,state_ptr,(*(lparam as *const crate::settings::Settings)).clone());0}
            crate::settings::HOTKEY_TRY_MESSAGE if !state_ptr.is_null()=>{
                match crate::hotkey::decode(wparam as u32){
                    Ok(shortcut)=>set_shortcut(state_ptr,shortcut)as isize,
                    Err(e)=>{crate::settings::shortcut_status((*state_ptr).settings_window,Some(&e));0}
                }
            }
            crate::hotkey_picker::CAPTURE_MESSAGE if !state_ptr.is_null()=>{
                (*state_ptr).shortcut_capturing=wparam!=0;
                if let Some(shortcut)=(*state_ptr).shortcut.as_mut(){
                    if wparam!=0{shortcut.suspend();}else{
                        let saved=crate::settings::Settings::load().overlay_hotkey;
                        if shortcut.current()!=saved{
                            match shortcut.set(saved){Ok(())=>crate::settings::shortcut_status((*state_ptr).settings_window,None),Err(e)=>crate::settings::shortcut_status((*state_ptr).settings_window,Some(&e))}
                        }else if let Err(e)=shortcut.resume(){crate::settings::shortcut_status((*state_ptr).settings_window,Some(&e));}
                    }
                }0
            }
            0x312 if !state_ptr.is_null()=>{
                if !(*state_ptr).shortcut_capturing&&(*state_ptr).shortcut.as_ref().is_some_and(|s|s.is_active(wparam,lparam)){
                    let page=(*state_ptr).settings_window;
                    if IsWindow(page)!=0{SendMessageW(page,crate::settings::FLUSH_MESSAGE,0,0);}
                    let mut config=crate::settings::Settings::load();config.overlay_enabled=!config.overlay_enabled;
                    match config.save(){
                        Ok(())=>{if IsWindow(page)!=0{SendMessageW(page,crate::settings::OVERLAY_TOGGLED_MESSAGE,config.overlay_enabled as usize,0);}apply_settings(window,state_ptr);}
                        Err(e)=>crate::settings::shortcut_status(page,Some(&e)),
                    }
                }0
            }
            0x8002 if !state_ptr.is_null()=>{
                match lparam as u32&0xffff {
                    0x202|0x203=>tray_action(window,state_ptr,401),
                    0x205|0x7b=>tray_menu(window,state_ptr),_=>(),
                }0
            }
            WM_TIMER if wparam == 1 && !state_ptr.is_null() => {
                let state = &mut *state_ptr;
                if state.tray_pending{
                    if crate::settings::MINIMIZE_ON_CLOSE.load(Ordering::Relaxed)||IsWindowVisible(window)==0{ensure_tray(window,state);}else{state.tray_pending=false;}
                }
                let mut updated = false;
                if let Some(sample)=state.receiver.take(){state.sample=Some(sample);updated=true;}
                if updated{if let Ok(mut latest)=LATEST_SAMPLE.lock(){*latest=state.sample.clone();}}
                if updated||crate::settings::FPS_ENABLED.load(Ordering::Relaxed){if let Some(osd)=state.overlay.as_mut(){osd.update(state.sample.as_ref());}}
                0
            }
            WM_PAINT => {let mut p:PaintStruct=std::mem::zeroed();let dc=BeginPaint(window,&mut p);background(window,dc);EndPaint(window,&p);0}
            0x0317|0x0318 if wparam!=0=>{background(window,wparam as Hdc);0},
            WM_CLOSE => {
                if !state_ptr.is_null()&&IsWindow((*state_ptr).settings_window)!=0{SendMessageW((*state_ptr).settings_window,crate::settings::FLUSH_MESSAGE,0,0);}
                if !state_ptr.is_null() && crate::settings::MINIMIZE_ON_CLOSE.load(Ordering::Relaxed) && ensure_tray(window,state_ptr){

                    ShowWindow(window,0);
                }else{DestroyWindow(window);}0
            }
            WM_DESTROY => {
                if !state_ptr.is_null(){(*state_ptr).shortcut=None;(*state_ptr).overlay=None;remove_tray(window,state_ptr);}
                KillTimer(window, 1); PostQuitMessage(0); 0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe fn app_icon(size:i32,dpi:u32)->Handle{unsafe{
    LoadImageW(GetModuleHandleW(ptr::null()),101usize as *const u16,1,scaled(size,dpi),scaled(size,dpi),0x8000)
}}
unsafe fn tray_data(window:Hwnd)->NotifyIconData{unsafe{
    let mut data:NotifyIconData=std::mem::zeroed();data.size=std::mem::size_of::<NotifyIconData>()as u32;
    data.window=window;data.id=1;data.flags=7;data.callback=0x8002;
    data.icon=app_icon(16,GetDpiForWindow(window).max(96));
    let tip=wide("QuietTherma — CPU & GPU monitor");data.tip[..tip.len()].copy_from_slice(&tip);data
}}
unsafe fn ensure_tray(window:Hwnd,state:*mut State)->bool{unsafe{
    if (*state).tray_added{(*state).tray_pending=false;return true;}
    (*state).tray_added=Shell_NotifyIconW(0,&mut tray_data(window))!=0;
    (*state).tray_pending=!(*state).tray_added;(*state).tray_added
}}
unsafe fn remove_tray(window:Hwnd,state:*mut State){unsafe{
    (*state).tray_pending=false;
    if (*state).tray_added{Shell_NotifyIconW(2,&mut tray_data(window));(*state).tray_added=false;}
}}
unsafe fn apply_settings(window:Hwnd,state:*mut State){unsafe{
    let loaded=crate::settings::Settings::load();
    apply_config(window,state,loaded);
}}
unsafe fn apply_config(window:Hwnd,state:*mut State,loaded:crate::settings::Settings){unsafe{
    loaded.publish();
    if !(*state).shortcut_capturing{set_shortcut(state,loaded.overlay_hotkey);}
    let top=crate::settings::ALWAYS_ON_TOP.load(Ordering::Relaxed);
    if (GetWindowLongPtrW(window,-20)&8!=0)!=top{SetWindowPos(window,if top{-1isize as Hwnd}else{-2isize as Hwnd},0,0,0,0,0x0013);}
    if crate::settings::MINIMIZE_ON_CLOSE.load(Ordering::Relaxed)||(((*state).tray_added||(*state).tray_pending)&&IsWindowVisible(window)==0){ensure_tray(window,state);}else{remove_tray(window,state);}
    if !std::env::args().any(|a|a=="--hidden"||a=="--preview"){
        if loaded.overlay_enabled&&(*state).overlay.is_none(){match overlay::Overlay::new(){Ok(osd)=>(*state).overlay=Some(osd),Err(e)=>{MessageBoxW(window,wide(&e).as_ptr(),wide("QuietTherma").as_ptr(),0x10);}}}
        if let Some(osd)=(*state).overlay.as_mut(){osd.configure(loaded,(*state).sample.as_ref());}
    }
}}
unsafe fn set_shortcut(state:*mut State,shortcut:Option<crate::hotkey::Shortcut>)->bool{unsafe{
    let result=match (*state).shortcut.as_mut(){Some(binding)=>binding.set(shortcut),None=>Err("Shortcut is unavailable while the app is closing.".into())};
    match result{Ok(())=>{crate::settings::shortcut_status((*state).settings_window,None);true},Err(e)=>{crate::settings::shortcut_status((*state).settings_window,Some(&e));false}}
}}
unsafe fn tray_menu(window:Hwnd,state:*mut State){unsafe{
    let menu=CreatePopupMenu();if menu.is_null(){return;}
    AppendMenuW(menu,0,401,wide("Open QuietTherma").as_ptr());
    AppendMenuW(menu,0,402,wide("General settings").as_ptr());AppendMenuW(menu,0x800,0,ptr::null());
    AppendMenuW(menu,0,403,wide("Exit").as_ptr());
    let mut p=Point::default();GetCursorPos(&mut p);SetForegroundWindow(window);
    let command=TrackPopupMenu(menu,0x102,p.x,p.y,0,window,ptr::null());DestroyMenu(menu);PostMessageW(window,0,0,0);
    tray_action(window,state,command);
}}
unsafe fn tray_action(window:Hwnd,state:*mut State,command:u32){unsafe{
    match command{401=>{SendMessageW((*state).settings_window,0x111,152,0);ShowWindow(window,9);SetForegroundWindow(window);},402=>{SendMessageW((*state).settings_window,0x111,150,0);ShowWindow(window,9);SetForegroundWindow(window);},403=>{if IsWindow((*state).settings_window)!=0{SendMessageW((*state).settings_window,crate::settings::FLUSH_MESSAGE,0,0);}DestroyWindow(window);},_=>(),}
}}

unsafe fn background(window:Hwnd,dc:Hdc){unsafe{
    let mut rect=Rect::default();GetClientRect(window,&mut rect);let brush=CreateSolidBrush(BG);FillRect(dc,&rect,brush);DeleteObject(brush);
}}

#[cfg(test)]mod overlay_text_tests{
 #[test]fn ram_is_optional_and_uses_system_percentage(){let mut c=crate::settings::Settings::default();c.overlay_cpu=false;c.overlay_gpu=false;let s=crate::Sample{memory_usage:Some(37.0),..Default::default()};assert_eq!(super::osd_text(&c,Some(&s)),"");c.overlay_memory=true;assert_eq!(super::osd_text(&c,Some(&s)),"RAM  37 %");assert_eq!(super::osd_text(&c,None),"RAM  -- %");}
}