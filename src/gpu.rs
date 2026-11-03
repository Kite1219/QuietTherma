//! NVAPI supplies live readings. NVML owns only an on-demand fallback client.
use std::time::{Instant,Duration};
use crate::{Sample,nvapi::Nvapi,nvml::Nvml};
pub struct Sensors {
    primary:Result<Nvapi,String>,fallback:Option<Nvml>,
    name:String,max_tgp:Option<f64>,nvml_info:String,error:Option<String>,
    healthy_samples:u8,retry:Instant,
}
fn complete(s:&Sample)->bool{s.gpu_temp.is_some()&&s.gpu_freq.is_some()&&s.gpu_memory_freq.is_some()&&s.gpu_usage.is_some()}
fn fill_missing(s:&mut Sample,fallback:&Sample){
    s.gpu_temp=s.gpu_temp.or(fallback.gpu_temp);s.gpu_freq=s.gpu_freq.or(fallback.gpu_freq);
    s.gpu_memory_freq=s.gpu_memory_freq.or(fallback.gpu_memory_freq);s.gpu_usage=s.gpu_usage.or(fallback.gpu_usage);
}
impl Sensors {
    pub fn new()->Self {
        let mut s=Self{primary:Nvapi::new(),fallback:None,name:"NVIDIA GPU".into(),max_tgp:None,
            nvml_info:String::new(),error:None,healthy_samples:0,retry:Instant::now()};
        // Name and maximum TGP are static metadata, cached exactly as before.
        s.load_fallback();s
    }
    fn load_fallback(&mut self){
        match Nvml::new(){
            Ok(client)=>{(self.name,self.max_tgp)=client.metadata();self.nvml_info=client.diagnostics();self.fallback=Some(client);self.error=None;},
            Err(error)=>{self.nvml_info=error.clone();self.error=Some(error);self.retry=Instant::now()+Duration::from_secs(5);}
        }
    }
    pub fn begin_sample(&self,s:&mut Sample){
        s.gpu_name.clone_from(&self.name);s.gpu_max_tgp=self.max_tgp;
        // Clear the entire live GPU snapshot before ASUS/NVAPI/fallback reads.
        s.gpu_temp=None;s.gpu_freq=None;s.gpu_memory_freq=None;s.gpu_usage=None;s.gpu_voltage=None;
    }
    pub fn read(&mut self,s:&mut Sample){
        if let Ok(primary)=&mut self.primary{primary.read(s);}
        if complete(s){
            self.healthy_samples=self.healthy_samples.saturating_add(1);
            // Hysteresis avoids reloading NVML on a single transient failure.
            if self.healthy_samples>=3{if let Some(client)=self.fallback.take(){self.nvml_info=client.diagnostics();drop(client);}}
        }else{
            self.healthy_samples=0;
            if self.fallback.is_none()&&Instant::now()>=self.retry{self.load_fallback();}
            if let Some(client)=&mut self.fallback{let mut fresh=Sample::default();client.read(&mut fresh);fill_missing(s,&fresh);}
        }
        // A fallback recovery may also have supplied previously unavailable metadata.
        s.gpu_name.clone_from(&self.name);s.gpu_max_tgp=self.max_tgp;
    }
    pub fn error(&self)->Option<&str>{self.error.as_deref()}
    pub fn diagnostics(&self)->String{
        let primary=match &self.primary{Ok(p)=>p.diagnostics(),Err(e)=>e.clone()};
        let fallback=match &self.fallback{Some(p)=>p.diagnostics(),None=>format!("{}\nNVML live client released; automatic fallback available",self.nvml_info)};
        format!("{primary}\n{fallback}")
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn fallback_fills_only_missing_gpu_values(){
        let mut current=Sample{cpu_temp:Some(60.0),gpu_temp:Some(50.0),gpu_usage:Some(25.0),gpu_voltage:Some(620.0),..Default::default()};
        let fallback=Sample{cpu_temp:Some(90.0),gpu_temp:Some(75.0),gpu_usage:Some(80.0),gpu_freq:Some(210.0),gpu_memory_freq:Some(405.0),gpu_voltage:Some(999.0),..Default::default()};
        fill_missing(&mut current,&fallback);
        assert_eq!(current.cpu_temp,Some(60.0));assert_eq!(current.gpu_temp,Some(50.0));assert_eq!(current.gpu_usage,Some(25.0));
        assert_eq!(current.gpu_freq,Some(210.0));assert_eq!(current.gpu_memory_freq,Some(405.0));assert_eq!(current.gpu_voltage,Some(620.0));
    }
    #[test]fn voltage_does_not_request_an_unhelpful_nvml_fallback(){
        let mut s=Sample{gpu_temp:Some(50.0),gpu_usage:Some(25.0),gpu_freq:Some(210.0),gpu_memory_freq:Some(405.0),..Default::default()};
        assert!(complete(&s));s.gpu_usage=None;assert!(!complete(&s));
    }
}
