//! Built-in Windows task scheduler handles elevated sign-in launch.
//! No permanent helper process; status is queried once per app launch.
use std::{os::windows::process::CommandExt,path::PathBuf,process::{Command,Output},sync::{OnceLock,atomic::{AtomicBool,Ordering}}};
static ENABLED:OnceLock<AtomicBool>=OnceLock::new();
const TASK:&str="QuietTherma";
fn system(name:&str)->PathBuf{PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(||"C:\\Windows".into())).join("System32").join(name)}
fn run(name:&str,args:&[&str])->Result<Output,String>{Command::new(system(name)).args(args).creation_flags(0x08000000).output().map_err(|e|format!("Couldn't change Windows startup: {e}"))}
fn decode(bytes:&[u8])->String{
    if bytes.starts_with(&[0xff,0xfe])||bytes.get(1)==Some(&0){let start=if bytes.starts_with(&[0xff,0xfe]){2}else{0};String::from_utf16_lossy(&bytes[start..].chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect::<Vec<_>>())}else{String::from_utf8_lossy(bytes).into_owned()}
}
fn xml(value:&str)->String{value.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;")}
fn query()->bool{
    let Ok(out)=run("schtasks.exe",&["/Query","/TN",TASK,"/XML"])else{return false;};
    let Ok(path)=std::env::current_exe()else{return false;};let text=decode(&out.stdout);
    let settings=text.split("<Settings>").nth(1).and_then(|v|v.split("</Settings>").next()).unwrap_or("");
    out.status.success()&&settings.contains("<Enabled>true</Enabled>")&&text.contains("<RunLevel>HighestAvailable</RunLevel>")&&text.contains(&format!("<Command>{}</Command>",xml(&path.to_string_lossy())))
}
pub fn enabled()->bool{ENABLED.get_or_init(||AtomicBool::new(query())).load(Ordering::Relaxed)}
pub fn set(on:bool)->Result<(),String>{
    if enabled()==on{return Ok(());}
    let out=if on{
        let user=run("whoami.exe",&["/user","/fo","csv","/nh"])?;
        let text=decode(&user.stdout);let sid=text.trim().rsplit(',').next().unwrap_or("").trim_matches('"');
        if !user.status.success()||!sid.starts_with("S-1-")||!sid.bytes().all(|b|b.is_ascii_digit()||b==b'-'||b==b'S'){return Err("Couldn't identify your Windows sign-in account.".into());}
        let path=std::env::current_exe().map_err(|e|e.to_string())?;
        let definition=format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>QuietTherma temperature monitoring at sign-in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="User"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><AllowHardTerminate>true</AllowHardTerminate><StartWhenAvailable>true</StartWhenAvailable><RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable><IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings><AllowStartOnDemand>true</AllowStartOnDemand><Enabled>true</Enabled><Hidden>false</Hidden><RunOnlyIfIdle>false</RunOnlyIfIdle><WakeToRun>false</WakeToRun><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>7</Priority></Settings>
  <Actions Context="User"><Exec><Command>{}</Command><Arguments>--startup</Arguments><WorkingDirectory>{}</WorkingDirectory></Exec></Actions>
</Task>"#,xml(&path.to_string_lossy()),xml(&path.parent().unwrap_or(std::path::Path::new(".")).to_string_lossy()));
        let temporary=std::env::temp_dir().join(format!("quiettherma-startup-{}.xml",std::process::id()));
        let mut bytes=vec![0xff,0xfe];for word in definition.encode_utf16(){bytes.extend_from_slice(&word.to_le_bytes());}
        std::fs::write(&temporary,bytes).map_err(|e|e.to_string())?;
        let output=run("schtasks.exe",&["/Create","/TN",TASK,"/XML",&temporary.to_string_lossy(),"/F"]);let _=std::fs::remove_file(temporary);output?
    }else{run("schtasks.exe",&["/Delete","/TN",TASK,"/F"])?};
    if !out.status.success(){let error=format!("{} {}",decode(&out.stderr),decode(&out.stdout));return Err(format!("Couldn't change Windows startup: {}",error.trim()));}
    ENABLED.get().unwrap().store(on,Ordering::Relaxed);Ok(())
}
