//! Grouped process rows, lazy icons, and a native right-click menu.
use super::*;
use std::collections::HashSet;
use data::Row;use groups::{Group,Usage};use apps::Key;
#[derive(Clone,Copy,PartialEq)]enum Selection{Group(Key),Process(Key)}
#[derive(Clone,Copy)]struct Entry{group:usize,child:Option<usize>}
struct View{theme:Theme,worker:Worker,snapshot:Snapshot,groups:Vec<Group>,visible:Vec<Entry>,expanded:HashSet<Key>,search:H,hint:H,filter:String,sort:usize,descending:bool,selected:Option<Selection>,context:Option<Selection>,menu:H,scroll:usize,scroll_drag:Option<i32>,active:bool,note:String}
#[repr(C)]struct Point{x:i32,y:i32}
#[link(name="user32")]extern "system"{
 fn LoadIconW(instance:H,name:*const u16)->H;fn DrawIconEx(dc:H,x:i32,y:i32,icon:H,width:i32,height:i32,step:u32,brush:H,flags:u32)->i32;
 fn CreatePopupMenu()->H;fn AppendMenuW(menu:H,flags:u32,id:usize,label:*const u16)->i32;fn TrackPopupMenu(menu:H,flags:u32,x:i32,y:i32,reserved:i32,parent:H,rect:*const Rect)->u32;fn DestroyMenu(menu:H)->i32;
 fn ClientToScreen(h:H,p:*mut Point)->i32;fn ScreenToClient(h:H,p:*mut Point)->i32;
}
pub unsafe fn create(parent:H)->H{unsafe{
 std::panic::set_hook(Box::new(|error|{let _=std::fs::write(std::env::temp_dir().join("quiettherma-process-error.txt"),error.to_string());}));
 let name=wide("QuietThermaProcesses");let instance=GetModuleHandleW(ptr::null());let class=Class{size:std::mem::size_of::<Class>()as u32,style:11,proc:Some(procedure),extra:0,window_extra:0,instance,icon:ptr::null_mut(),cursor:LoadCursorW(ptr::null_mut(),32512usize as *const u16),background:ptr::null_mut(),menu:ptr::null(),name:name.as_ptr(),small_icon:ptr::null_mut()};RegisterClassExW(&class);
 CreateWindowExW(0,name.as_ptr(),wide("Processes").as_ptr(),0x46010000,0,0,10,10,parent,180usize as H,instance,ptr::null_mut())
}}
pub unsafe fn active(h:H,on:bool){unsafe{if h.is_null(){return;}let p=GetWindowLongPtrW(h,-21)as *mut View;if p.is_null()||(*p).active==on{return;}let v=&mut*p;v.active=on;v.worker.active(on);if !on{v.snapshot=Snapshot::default();v.groups=Vec::new();v.visible=Vec::new();v.note.clear();}else{v.note="Reading processes…".into();}InvalidateRect(h,ptr::null(),0);}}
fn label(row:&Row)->&str{row.app.as_ref().map(|a|a.label()).unwrap_or(&row.name)}
fn rate(v:Option<f64>,network:bool)->String{match v{None=>"—".into(),Some(v)if network=>format!("{:.2} Mbps",v*8.0/1_000_000.0),Some(v)=>format!("{:.2} MB/s",v/1_000_000.0)}}
fn percent(v:Option<f64>)->String{v.map(|v|format!("{v:.1}%")).unwrap_or("—".into())}
fn columns(width:i32)->[i32;7]{let name=(width-480).max(220);[0,name,name+80,name+190,name+290,name+400,width]}
fn selection(v:&View,entry:Entry)->Selection{let g=&v.groups[entry.group];match entry.child{Some(i)=>Selection::Process((v.snapshot.rows[i].pid,v.snapshot.rows[i].created)),None=>Selection::Group(g.key)}}
fn matching(row:&Row,filter:&str)->bool{filter.is_empty()||row.name.to_lowercase().contains(filter)||label(row).to_lowercase().contains(filter)||row.pid.to_string().contains(filter)}
fn allowed(v:&View,target:Selection)->bool{match target{Selection::Process(key)=>v.snapshot.rows.iter().find(|r|(r.pid,r.created)==key).is_some_and(|r|!data::protected(r)),Selection::Group(key)=>v.groups.iter().find(|g|g.key==key).is_some_and(|g|g.members.iter().all(|i|!data::protected(&v.snapshot.rows[*i])))}}
unsafe fn text(dc:H,font:H,color:u32,value:&str,mut r:Rect,flags:u32){unsafe{let old=SelectObject(dc,font);controls::text_colors(dc,color,controls::BG);DrawTextW(dc,wide(value).as_ptr(),-1,&mut r,flags|0x8800);SelectObject(dc,old);}}
unsafe fn layout(h:H,v:&View){unsafe{let dpi=GetDpiForWindow(h).max(96);let s=|n:i32|n*dpi as i32/96;let mut r=Rect::default();GetClientRect(h,&mut r);SetWindowPos(v.search,ptr::null_mut(),s(172),s(5),(r.right-s(172)).max(s(180)),s(30),0x14);SetWindowPos(v.hint,ptr::null_mut(),s(180),s(8),(r.right-s(188)).max(s(164)),s(24),0x14);}}
unsafe fn scroll_geometry(h:H,v:&View)->(Rect,usize){unsafe{let mut r=Rect::default();GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96)as i32;let top=112*dpi/96;let height=(r.bottom-30*dpi/96-top).max(1);let page=(height/(30*dpi/96).max(1)).max(1)as usize;let max=v.visible.len().saturating_sub(page);let thumb=(height*page as i32/v.visible.len().max(1)as i32).max(24*dpi/96).min(height);let y=top+((height-thumb)as usize*v.scroll.min(max)/max.max(1))as i32;(Rect{left:r.right-9*dpi/96,top:y,right:r.right-2*dpi/96,bottom:y+thumb},max)}}
unsafe fn update_scroll(h:H,v:&mut View){unsafe{let(_,max)=scroll_geometry(h,v);v.scroll=v.scroll.min(max);}}
unsafe fn drag_scroll(h:H,v:&mut View,y:i32){unsafe{let(thumb,max)=scroll_geometry(h,v);let mut r=Rect::default();GetClientRect(h,&mut r);let dpi=GetDpiForWindow(h).max(96)as i32;let top=112*dpi/96;let travel=(r.bottom-30*dpi/96-top-(thumb.bottom-thumb.top)).max(1);v.scroll=((y-top-v.scroll_drag.unwrap_or(0)).clamp(0,travel)as usize*max/travel as usize).min(max);request_icons(v);InvalidateRect(h,ptr::null(),0);}}
fn request_icons(v:&View){let mut seen=HashSet::new();let mut requests=Vec::new();for entry in v.visible.iter().skip(v.scroll).take(32){let g=&v.groups[entry.group];let row=&v.snapshot.rows[entry.child.unwrap_or(g.root)];if let Some(app)=&row.app{if app.details.get().is_none()&&seen.insert(Arc::as_ptr(app)as usize){requests.push(app.clone());}}}v.worker.icons(requests);}
unsafe fn rebuild(h:H,v:&mut View){unsafe{
 v.groups=groups::build(&v.snapshot.rows,&v.snapshot.engines);let rows=&v.snapshot.rows;let sort=v.sort;let descending=v.descending;
 v.groups.sort_unstable_by(|a,b|{let(a_usage,b_usage)=(&a.usage,&b.usage);let order=match sort{0=>label(&rows[a.root]).to_lowercase().cmp(&label(&rows[b.root]).to_lowercase()),1=>a_usage.cpu.partial_cmp(&b_usage.cpu).unwrap_or(std::cmp::Ordering::Equal),2=>a_usage.memory.cmp(&b_usage.memory),3=>a_usage.disk.partial_cmp(&b_usage.disk).unwrap_or(std::cmp::Ordering::Equal),4=>a_usage.network.partial_cmp(&b_usage.network).unwrap_or(std::cmp::Ordering::Equal),_=>a_usage.gpu.partial_cmp(&b_usage.gpu).unwrap_or(std::cmp::Ordering::Equal)};let order=if descending{order.reverse()}else{order};order.then(a.key.cmp(&b.key))});
 let live:HashSet<Key>=v.groups.iter().map(|g|g.key).collect();v.expanded.retain(|key|live.contains(key));v.visible.clear();
 for(i,g)in v.groups.iter().enumerate(){let own_match=matching(&rows[g.root],&v.filter);let child_match=g.members.iter().any(|i|matching(&rows[*i],&v.filter));if !own_match&&!child_match{continue;}v.visible.push(Entry{group:i,child:None});if g.members.len()>1&&(v.expanded.contains(&g.key)||!own_match&&!v.filter.is_empty()){for index in &g.members{if own_match||matching(&rows[*index],&v.filter){v.visible.push(Entry{group:i,child:Some(*index)});}}}}
 update_scroll(h,v);request_icons(v);InvalidateRect(h,ptr::null(),0);
}}
unsafe fn toggle(h:H,v:&mut View,key:Key){unsafe{if !v.expanded.remove(&key){v.expanded.insert(key);}rebuild(h,v);}}
unsafe fn draw(h:H,dc:H,v:&View){unsafe{
 let mut r=Rect::default();GetClientRect(h,&mut r);FillRect(dc,&r,v.theme.background);let dpi=GetDpiForWindow(h).max(96);let s=|n:i32|n*dpi as i32/96;let cols=columns(r.right*96/dpi as i32-12);
 text(dc,v.theme.heading,0xeee9e6,"Processes",Rect{left:0,top:0,right:s(160),bottom:s(38)},0x24);
 controls::rounded(dc,0,s(48),r.right,s(112),0,controls::CARD,controls::CARD);
 let totals=[String::new(),percent(v.snapshot.cpu),format!("{}%",v.snapshot.memory_percent),rate(v.snapshot.disk,false),rate(v.snapshot.network,true),percent(v.snapshot.gpu)];
 for(i,name)in ["Name","CPU","Memory","Disk","Network","GPU"].iter().enumerate(){
  let area=|top,bottom|Rect{left:s(cols[i]+8),top:s(top),right:s(cols[i+1]-8),bottom:s(bottom)};
  if i>0{text(dc,v.theme.body,0xeee9e6,&totals[i],area(48,80),0x26);}
  let name=if i==v.sort{format!("{name} {}",if v.descending{"↓"}else{"↑"})}else{name.to_string()};
  text(dc,v.theme.label,if i==v.sort{0x7ed8ee}else{0xada39b},&name,area(80,112),0x24|if i>0{2}else{0});
 } text(dc,v.theme.label,0xada39b,"Status",Rect{left:s(cols[1]-104),top:s(80),right:s(cols[1]-8),bottom:s(112)},0x24); let row_height=s(30);let first=s(112);let bottom=r.bottom-s(30);let count=((bottom-first)/row_height).max(0)as usize;let default_icon=LoadIconW(ptr::null_mut(),32512usize as *const u16);
 for(position,entry)in v.visible.iter().skip(v.scroll).take(count).enumerate(){let g=&v.groups[entry.group];let row=&v.snapshot.rows[entry.child.unwrap_or(g.root)];let y=first+position as i32*row_height;let selected=v.selected==Some(selection(v,*entry));let bg=if selected{0x44392b}else if entry.child.is_some(){0x1c1816}else{controls::BG};if selected||entry.child.is_some(){controls::rounded(dc,0,y,r.right-s(12),y+row_height,0,bg,bg);}
  let eco=if entry.child.is_some(){row.efficiency}else{g.members.iter().any(|i|v.snapshot.rows[*i].efficiency)};let paused=if entry.child.is_some(){row.suspended}else{g.members.iter().all(|i|v.snapshot.rows[*i].suspended)};status_icon(dc,s(cols[1]-30),y+s(6),s(18),eco,paused);
  let usage=if entry.child.is_some(){Usage{cpu:row.cpu,memory:row.memory,disk:row.disk,network:row.network,gpu:row.gpu}}else{g.usage.clone()};let name=if entry.child.is_none()&&g.members.len()>1{format!("{} ({})",label(row),g.members.len())}else{label(row).to_string()};
  let values=[name,percent(usage.cpu),format!("{} MB",grouped_memory(usage.memory)),rate(usage.disk,false),rate(usage.network,true),percent(usage.gpu)];
  if entry.child.is_none()&&g.members.len()>1{text(dc,v.theme.body,0xada39b,if v.expanded.contains(&g.key)||!v.filter.is_empty()&&!matching(&v.snapshot.rows[g.root],&v.filter){"▾"}else{"▸"},Rect{left:s(4),top:y,right:s(22),bottom:y+row_height},0x25);}
  let icon_x=if entry.child.is_some(){48}else{24};let icon=row.app.as_ref().and_then(|a|a.icon()).unwrap_or(default_icon);DrawIconEx(dc,s(icon_x),y+(row_height-s(16))/2,icon,s(16),s(16),0,ptr::null_mut(),3);
  for(i,value)in values.iter().enumerate(){if i>=1&&!selected{let intensity=match i{1=>usage.cpu.unwrap_or(0.0)/100.0,2=>usage.memory as f64/v.snapshot.used_memory.max(1)as f64,_=>0.0}.clamp(0.0,1.0);if intensity>0.002{let color=0x261a25+((intensity*45.0)as u32);controls::rounded(dc,s(cols[i]),y,s(cols[i+1]),y+row_height,0,color,color);}}
   text(dc,v.theme.body,if i==0{0xeee9e6}else{0xd6cec7},value,Rect{left:if i==0{s(icon_x+24)}else{s(cols[i]+8)},top:y,right:s(cols[i+1]-8-if i==0{112}else{0}),bottom:y+row_height},0x24|if i>0{2}else{0});}
 }
 let(thumb,max)=scroll_geometry(h,v);if max>0{controls::rounded(dc,thumb.left,thumb.top,thumb.right,thumb.bottom,s(5),0x60564a,0x60564a);}if v.visible.is_empty(){text(dc,v.theme.body,0xada39b,if v.snapshot.rows.is_empty(){if v.note.is_empty(){"Reading processes…"}else{&v.note}}else{"No matching apps"},Rect{left:0,top:first+s(20),right:r.right,bottom:first+s(50)},0x25);}
 let child=v.selected.and_then(|s|match s{Selection::Process(key)=>v.snapshot.rows.iter().find(|r|(r.pid,r.created)==key),_=>None});
 let status=if !v.note.is_empty(){v.note.clone()}else if !v.snapshot.note.is_empty(){v.snapshot.note.clone()}else if let Some(row)=child{format!("{} · {} threads · {} handles · Right-click ends only this process",label(row),row.threads,row.handles)}else{format!("{} processes · {} app groups · Right-click to end task · Memory: private working set · Pauses when hidden",v.snapshot.rows.len(),v.groups.len())};text(dc,v.theme.label,0xada39b,&status,Rect{left:0,top:r.bottom-s(26),right:r.right,bottom:r.bottom},0x24);
}}
unsafe fn end_target(h:H,p:*mut View,target:Selection){unsafe{
 let plan={let v=&*p;if !allowed(v,target){return;}match target{Selection::Group(key)=>v.groups.iter().find(|g|g.key==key).map(|g|(v.snapshot.rows[g.root].clone(),g.members.len(),true)),Selection::Process(key)=>v.snapshot.rows.iter().find(|r|(r.pid,r.created)==key).map(|r|(r.clone(),1,false))}};let Some((row,_count,group))=plan else{return;};
 let name=label(&row).to_string();
 let result=if group{data::end_group(&row)}else{data::end_task(&row).map(|_|1)};(*p).note=match result{Ok(n)=>format!("Ended {name}: {n} process{}.",if n==1{""}else{"es"}),Err(e)=>e};InvalidateRect(h,ptr::null(),0);
}}
unsafe fn context_menu(h:H,p:*mut View,l:isize){unsafe{
 let mut screen=Point{x:(l as u16 as i16)as i32,y:((l>>16)as u16 as i16)as i32};
 if screen.x==-1&&screen.y==-1{let v=&*p;let Some(target)=v.selected else{return;};let index=v.visible.iter().position(|e|selection(v,*e)==target).unwrap_or(v.scroll);screen=Point{x:40*GetDpiForWindow(h).max(96)as i32/96,y:(127+(index.saturating_sub(v.scroll))as i32*30)*GetDpiForWindow(h).max(96)as i32/96};ClientToScreen(h,&mut screen);}else{let mut point=Point{x:screen.x,y:screen.y};ScreenToClient(h,&mut point);let dpi=GetDpiForWindow(h).max(96)as i32;let y=point.y*96/dpi;let mut r=Rect::default();GetClientRect(h,&mut r);if y<112||y>=r.bottom*96/dpi-30{return;}let v=&mut*p;let Some(entry)=v.visible.get(v.scroll+(y-112)as usize/30).copied()else{return;};v.selected=Some(selection(v,entry));InvalidateRect(h,ptr::null(),0);}
 let Some(target)=(*p).selected else{return;};(*p).context=Some(target);let menu=CreatePopupMenu();if menu.is_null(){(*p).context=None;return;}AppendMenuW(menu,if allowed(&*p,target){0}else{1},6001,wide("End task").as_ptr());
 let expand=match target{Selection::Group(key)=>(*p).groups.iter().find(|g|g.key==key).filter(|g|g.members.len()>1).map(|_|key),_=>None};if let Some(key)=expand{AppendMenuW(menu,0,6002,wide(if (*p).expanded.contains(&key){"Collapse"}else{"Expand"}).as_ptr());}
 (*p).menu=menu;let command=TrackPopupMenu(menu,0x102,screen.x,screen.y,0,h,ptr::null());(*p).menu=ptr::null_mut();DestroyMenu(menu);(*p).context=None;
 match command{6001=>end_target(h,p,target),6002=>if let Some(key)=expand{toggle(h,&mut*p,key);},_=>()}
}}
unsafe extern "system" fn procedure(h:H,m:u32,w:usize,l:isize)->isize{unsafe{
 if m==1{let theme=Theme::new(GetDpiForWindow(h).max(96));let instance=GetModuleHandleW(ptr::null());let search=CreateWindowExW(0,wide("EDIT").as_ptr(),wide("").as_ptr(),0x50010080,0,0,100,30,h,501usize as H,instance,ptr::null_mut());SendMessageW(search,0x30,theme.body as usize,0);SendMessageW(search,0xc5,128,0);let margin=(8*GetDpiForWindow(h).max(96)/96)as isize;SendMessageW(search,0xd3,3,margin|(margin<<16));let hint=CreateWindowExW(0,wide("STATIC").as_ptr(),wide("Search apps or processes").as_ptr(),0x50000100,0,0,100,30,h,503usize as H,instance,ptr::null_mut());SendMessageW(hint,0x30,theme.body as usize,0);
  let v=Box::new(View{theme,worker:Worker::new(h),snapshot:Snapshot::default(),groups:Vec::new(),visible:Vec::new(),expanded:HashSet::new(),search,hint,filter:String::new(),sort:2,descending:true,selected:None,context:None,menu:ptr::null_mut(),scroll:0,scroll_drag:None,active:false,note:String::new()});SetWindowLongPtrW(h,-21,Box::into_raw(v)as isize);return 0;}
 let p=GetWindowLongPtrW(h,-21)as *mut View;if p.is_null(){return DefWindowProcW(h,m,w,l);}let v=&mut*p;
 match m{
  READY=>{if v.active{if let Some(result)=v.worker.take(){match result{Ok(snapshot)=>{v.snapshot=snapshot;if v.note=="Reading processes…"{v.note.clear();}},Err(e)=>v.note=e}rebuild(h,v);}}0},
  0x111 if w&0xffff==501&&(w>>16)&0xffff==0x300=>{let mut text=[0u16;129];let n=GetWindowTextW(v.search,text.as_mut_ptr(),129).max(0)as usize;v.filter=String::from_utf16_lossy(&text[..n]).to_lowercase();ShowWindow(v.hint,if v.filter.is_empty()&&GetFocus()!=v.search{5}else{0});v.scroll=0;rebuild(h,v);0},
  0x111 if w&0xffff==503=>{SetFocus(v.search);0},
  0x111 if w&0xffff==501&&matches!((w>>16)&0xffff,0x100|0x200)=>{ShowWindow(v.hint,if (w>>16)&0xffff==0x200&&v.filter.is_empty(){5}else{0});0},
  0x111 if w&0xffff==6001=>{if let Some(target)=v.context{end_target(h,p,target);}0},
  0x7b=>{context_menu(h,p,l);0},
  0x201|0x203=>{SetFocus(h);let dpi=GetDpiForWindow(h).max(96)as i32;let x=(l as u16 as i16)as i32*96/dpi;let y=((l>>16)as u16 as i16)as i32*96/dpi;let mut r=Rect::default();GetClientRect(h,&mut r);
   if x>=r.right*96/dpi-12&&y>=112&&y<r.bottom*96/dpi-30{let(thumb,max)=scroll_geometry(h,v);if max>0{let y=y*dpi/96;v.scroll_drag=Some(if y>=thumb.top&&y<thumb.bottom{y-thumb.top}else{(thumb.bottom-thumb.top)/2});SetCapture(h);drag_scroll(h,v,y);}return 0;}
   if (48..112).contains(&y){let cols=columns(r.right*96/dpi-12);if let Some(i)=(0..6).find(|i|x>=cols[*i]&&x<cols[*i+1]){if v.sort==i{v.descending=!v.descending;}else{v.sort=i;v.descending=i>0;}v.scroll=0;rebuild(h,v);}}
   else if y>=112&&y<r.bottom*96/dpi-30{if let Some(entry)=v.visible.get(v.scroll+(y-112)as usize/30).copied(){v.selected=Some(selection(v,entry));v.note.clear();let g=&v.groups[entry.group];if entry.child.is_none()&&g.members.len()>1&&(x<22||m==0x203){let key=g.key;toggle(h,v,key);}else{InvalidateRect(h,ptr::null(),0);}}}0},
  0x20a=>{let amount=(w>>16)as u16 as i16 as i32;v.scroll=(v.scroll as i32-amount/120*3).max(0)as usize;update_scroll(h,v);request_icons(v);InvalidateRect(h,ptr::null(),0);0},
  0x200 if v.scroll_drag.is_some()=>{drag_scroll(h,v,((l>>16)as u16 as i16)as i32);0},0x202=>{if v.scroll_drag.take().is_some(){ReleaseCapture();}0},0x215=>{v.scroll_drag=None;0},0x18 if w==0=>{active(h,false);DefWindowProcW(h,m,w,l)},
  0x100=>{if w==0x2e{if let Some(target)=v.selected{end_target(h,p,target);}}else if matches!(w,0x25|0x27){if let Some(Selection::Group(key))=v.selected{if (w==0x25&&v.expanded.contains(&key))||(w==0x27&&!v.expanded.contains(&key)){toggle(h,v,key);}}}else if matches!(w,0x26|0x28|0x24|0x23|0x21|0x22){let current=v.selected.and_then(|key|v.visible.iter().position(|e|selection(v,*e)==key)).unwrap_or(0);let i=match w{0x26=>current.saturating_sub(1),0x28=>current+1,0x24=>0,0x23=>v.visible.len().saturating_sub(1),0x21=>current.saturating_sub(12),_=>current+12}.min(v.visible.len().saturating_sub(1));if let Some(entry)=v.visible.get(i){v.selected=Some(selection(v,*entry));if i<v.scroll{v.scroll=i;}if i>v.scroll+10{v.scroll=i-10;}update_scroll(h,v);request_icons(v);InvalidateRect(h,ptr::null(),0);}}0},
  0x87=>1,0x5=>{layout(h,v);update_scroll(h,v);request_icons(v);InvalidateRect(h,ptr::null(),0);0},
  0x133=>{controls::text_colors(w as H,0xeee9e6,controls::FIELD);v.theme.field as isize},0x138=>{controls::text_colors(w as H,0xada39b,controls::FIELD);v.theme.field as isize},
  0xf=>{let mut paint:Paint=std::mem::zeroed();let dc=BeginPaint(h,&mut paint);let mut r=Rect::default();GetClientRect(h,&mut r);let buffer=CreateCompatibleDC(dc);let bitmap=CreateCompatibleBitmap(dc,r.right.max(1),r.bottom.max(1));if !buffer.is_null()&&!bitmap.is_null(){let old=SelectObject(buffer,bitmap);IntersectClipRect(buffer,paint.rect.left,paint.rect.top,paint.rect.right,paint.rect.bottom);draw(h,buffer,v);BitBlt(dc,paint.rect.left,paint.rect.top,paint.rect.right-paint.rect.left,paint.rect.bottom-paint.rect.top,buffer,paint.rect.left,paint.rect.top,0xcc0020);SelectObject(buffer,old);}else{draw(h,dc,v);}if !bitmap.is_null(){DeleteObject(bitmap);}if !buffer.is_null(){DeleteDC(buffer);}EndPaint(h,&paint);0},
  0x317|0x318 if w!=0=>{draw(h,w as H,v);0},0x14=>1,
  0x8030=>v.worker.shared.samples.load(Ordering::Relaxed)as isize,0x8031=>v.snapshot.rows.len()as isize,0x8032=>v.snapshot.events as isize,0x8033=>v.snapshot.rows.iter().filter(|r|r.cpu.is_some()).count()as isize,0x8034=>v.visible.len()as isize,
  0x8035=>v.selected.map(|key|match key{Selection::Group(key)|Selection::Process(key)=>key.0 as isize}).unwrap_or(0),0x8038=>v.snapshot.rows.iter().filter(|r|r.gpu.is_some()).count()as isize,0x8039=>v.active as isize,0x803a=>(v.snapshot.milliseconds*1000.0)as isize,0x803b=>v.sort as isize,0x803c=>v.scroll as isize,
  0x803d=>v.groups.len()as isize,0x803e=>v.selected.and_then(|s|match s{Selection::Group(key)=>v.groups.iter().find(|g|g.key==key).map(|g|g.members.len()),Selection::Process(_)=>Some(1)}).unwrap_or(0)as isize,
  0x8040=>v.snapshot.rows.iter().filter(|r|r.app.as_ref().and_then(|a|a.icon()).is_some()).count()as isize,
  0x8042=>v.menu as isize,
  0x8047=>v.snapshot.rows.iter().filter(|r|r.efficiency).count()as isize,0x8048=>v.snapshot.rows.iter().filter(|r|r.suspended).count()as isize,
  0x8045=>v.snapshot.rows.iter().find(|r|r.pid==w as u32).map(|r|r.memory as isize).unwrap_or(0),
  0x8043=>v.visible.iter().position(|e|e.child.is_none()&&v.groups[e.group].key.0==w as u32).map(|i|i as isize).unwrap_or(-1),
  0x8044=>v.visible.iter().position(|e|e.child.is_some_and(|i|v.snapshot.rows[i].pid==w as u32)).map(|i|i as isize).unwrap_or(-1),
  0x82=>{SetWindowLongPtrW(h,-21,0);drop(Box::from_raw(p));DefWindowProcW(h,m,w,l)},_=>DefWindowProcW(h,m,w,l)
 }
}}

// Constant-size vector icons; no image cache or icon font is needed.
#[repr(C)]struct IconPoint{x:i32,y:i32}
#[link(name="gdi32")]extern "system"{fn CreatePen(style:i32,width:i32,color:u32)->H;fn MoveToEx(dc:H,x:i32,y:i32,old:*mut IconPoint)->i32;fn LineTo(dc:H,x:i32,y:i32)->i32;fn PolyBezier(dc:H,points:*const IconPoint,count:u32)->i32;}
unsafe fn status_icon(dc:H,x:i32,y:i32,size:i32,eco:bool,paused:bool){unsafe{
 if !eco&&!paused{return;}let color=if paused{0x7ed8ee}else{0x70cc80};let pen=CreatePen(0,(size/12).max(1),color);let old=SelectObject(dc,pen);let p=|a,b|IconPoint{x:x+a*size/18,y:y+b*size/18};
 if paused{for dx in [6,12]{MoveToEx(dc,x+dx*size/18,y+3*size/18,ptr::null_mut());LineTo(dc,x+dx*size/18,y+15*size/18);}}else{
 for points in [[p(8,13),p(1,14),p(0,8),p(1,2),p(8,2),p(11,6),p(8,13)],[p(8,13),p(7,5),p(12,3),p(17,4),p(17,11),p(13,15),p(8,13)]]{PolyBezier(dc,points.as_ptr(),7);}MoveToEx(dc,x+6*size/18,y+17*size/18,ptr::null_mut());LineTo(dc,x+13*size/18,y+8*size/18);
 }SelectObject(dc,old);DeleteObject(pen);
}}

fn grouped_memory(bytes:u64)->String{
 let value=format!("{:.1}",bytes as f64/1048576.0);
 let (whole,fraction)=value.split_once('.').unwrap();let mut result=String::with_capacity(value.len()+whole.len()/3);
 for(i,c)in whole.chars().enumerate(){if i>0&&(whole.len()-i)%3==0{result.push(',');}result.push(c);}result.push('.');result.push_str(fraction);result
}