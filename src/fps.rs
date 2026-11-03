//! Optional independent FPS collection via Intel's small, MIT-licensed PresentMon console.
use std::{ffi::c_void,io::{BufRead,BufReader},os::windows::process::CommandExt,path::PathBuf,process::{Child,Command,Stdio},sync::{atomic::{AtomicBool,Ordering},Mutex},thread::{self,JoinHandle},time::{Duration,Instant}};
#[path="fps_data.rs"] mod data;
#[derive(Clone)] pub struct Reading{pub value:Option<f64>,pub status:String,pub source:u32,pub time:Option<Instant>}
static READING:Mutex<Reading>=Mutex::new(Reading{value:None,status:String::new(),source:0,time:None});
static STOP:AtomicBool=AtomicBool::new(false);
#[link(name="user32")] extern "system"{fn GetForegroundWindow()->*mut c_void;fn GetWindowThreadProcessId(window:*mut c_void,pid:*mut u32)->u32;}
fn publish(value:Option<f64>,status:&str,source:u32){if let Ok(mut r)=READING.lock(){*r=Reading{value,status:status.into(),source,time:value.map(|_|Instant::now())};}}
pub fn reading()->Reading{let mut r=READING.lock().unwrap_or_else(|e|e.into_inner()).clone();if r.source==0{r.value=None;}if r.time.is_some_and(|t|t.elapsed()>Duration::from_secs(2)){r.value=None;r.status="FPS: waiting for frames".into();}r}
fn command(path:&PathBuf)->Command{let mut c=Command::new(path);c.creation_flags(0x08000000).stdin(Stdio::null());c}
fn helper()->PathBuf{std::env::current_exe().unwrap_or_default().with_file_name("helpers").join("PresentMon.exe")}
fn fields(line:&str)->Vec<&str>{data::Fields::new(line).collect()}
struct Collector{child:Child,threads:Vec<JoinHandle<()>>,path:PathBuf,session:String,started:Instant}
impl Collector{
 fn new(pid:u32)->Result<Self,String>{
  let path=helper();let session=format!("QuietThermaFPS_{}",std::process::id());
  // FPS uses present intervals only; skip GPU/display completion tracking.
  let mut child=command(&path).args(["-process_id",&pid.to_string(),"-output_stdout","-no_top","-no_track_display","-session_name",&session]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e|format!("FPS collector could not start: {e}"))?;
  let stdout=child.stdout.take().unwrap();let stderr=child.stderr.take().unwrap();
  publish(None,"FPS: waiting for frames",pid);
  let frames=thread::spawn(move||{
   let mut columns:Option<data::Columns>=None;let mut window=data::FrameWindow::default();
   let mut reader=BufReader::new(stdout);let mut buffer=String::with_capacity(512);
   loop{
    buffer.clear();match reader.read_line(&mut buffer){Ok(0)|Err(_)=>break,Ok(_)=>{}}
    let line=buffer.trim_end_matches(['\r','\n']);
    if columns.is_none(){columns=data::Columns::detect(line);continue;}
    let Some((chain,ms))=columns.unwrap().values(line)else{continue;};
    if let Some(value)=window.observe(chain,Instant::now(),ms){publish(Some(value),"FPS follows the foreground application",pid);}
   }
  });
  let errors=thread::spawn(move||{for line in BufReader::new(stderr).lines().map_while(Result::ok){if line.to_ascii_lowercase().contains("access denied"){publish(None,"FPS needs administrator access. Restart QuietTherma as administrator.",pid);}}});
  Ok(Self{child,threads:vec![frames,errors],path,session,started:Instant::now()})
 }
 fn stop(mut self){
  let _=self.child.kill();let _=self.child.wait();for t in self.threads.drain(..){let _=t.join();}
  // A trace can be started before the first CSV frame/header arrives.
  // Only clean up this app's trace, and never wait indefinitely for the helper.
  if let Ok(mut cleanup)=command(&self.path).args(["-session_name",&self.session,"-terminate_existing"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn(){
   let deadline=Instant::now()+Duration::from_secs(2);
   loop{match cleanup.try_wait(){Ok(Some(_))=>break,Ok(None)if Instant::now()<deadline=>thread::sleep(Duration::from_millis(20)),_=>{let _=cleanup.kill();let _=cleanup.wait();break;}}}
  }
 }
}
pub fn start()->JoinHandle<()>{STOP.store(false,Ordering::Relaxed);thread::spawn(||{
 let mut collector:Option<Collector>=None;let mut target=0;let mut failures=0u32;let mut retry:Option<Instant>=None;let mut foreground=data::ForegroundTarget::default();let own=std::process::id();
 while !STOP.load(Ordering::Relaxed){
  if !crate::settings::FPS_ENABLED.load(Ordering::Relaxed){if let Some(c)=collector.take(){c.stop();}target=0;failures=0;retry=None;foreground=data::ForegroundTarget::default();publish(None,"",0);thread::sleep(Duration::from_millis(200));continue;}
  let mut pid=0;unsafe{GetWindowThreadProcessId(GetForegroundWindow(),&mut pid);}
  if let Some(pid)=foreground.observe(pid,own,target,Instant::now()){if let Some(c)=collector.take(){c.stop();}target=pid;failures=0;retry=None;publish(None,"FPS: waiting for frames",target);}
  if target!=0&&collector.is_none()&&retry.is_none_or(|t|Instant::now()>=t){match Collector::new(target){Ok(c)=>{collector=Some(c);retry=None;},Err(e)=>{publish(None,&e,target);failures=failures.saturating_add(1);retry=Some(Instant::now()+data::retry_delay(failures));}}}
  if let Some(c)=collector.as_mut(){
   if c.child.try_wait().ok().flatten().is_some(){let c=collector.take().unwrap();c.stop();failures=failures.saturating_add(1);retry=Some(Instant::now()+data::retry_delay(failures));if !reading().status.contains("administrator access"){publish(None,"FPS collector stopped. Retrying shortly.",target);}}
   else if c.started.elapsed()>=Duration::from_secs(10){failures=0;}
  }
  thread::sleep(Duration::from_millis(200));
 }
 if let Some(c)=collector{c.stop();}
})}
pub fn shutdown(worker:JoinHandle<()>){STOP.store(true,Ordering::Relaxed);let _=worker.join();}
pub fn diagnostics(path:&std::path::Path){
 let session=format!("QuietThermaFPSCheck_{}",std::process::id());
 let output=command(&helper()).args(["-captureall","-output_stdout","-no_top","-no_track_display","-timed","3","-terminate_after_timed","-session_name",&session]).output();
 let report=match output{
  Ok(out)=>{
   let text=String::from_utf8_lossy(&out.stdout);let mut column=None;let mut count=0;let mut sum=0.0;let mut first=None;
   for line in text.lines(){let f=fields(line);if column.is_none(){column=f.iter().position(|s|*s=="msBetweenPresents");continue;}
    if let Some(ms)=f.get(column.unwrap()).and_then(|v|v.parse::<f64>().ok()).filter(|v|v.is_finite()&&*v>0.0&&*v<2000.0){count+=1;sum+=ms;if first.is_none(){first=Some(ms);}}
   }
   format!("{{\"exit_code\":{},\"frame_intervals\":{},\"example_interval_ms\":{},\"example_fps\":{},\"all_intervals_mean_ms\":{},\"error\":{:?}}}",out.status.code().unwrap_or(-1),count,first.unwrap_or(0.0),first.map(|v|1000.0/v).unwrap_or(0.0),if count>0{sum/count as f64}else{0.0},String::from_utf8_lossy(&out.stderr).to_string())
  },Err(e)=>format!("{{\"error\":{:?}}}",e.to_string())
 };let _=std::fs::write(path,report);
}
