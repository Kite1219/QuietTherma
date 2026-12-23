//! Groups follow process ancestry and executable identity, never a name-only kill.
use std::collections::{HashMap,HashSet};
use super::{data::{Row,EngineUsage},apps::Key};
#[derive(Default,Clone,Debug)]pub struct Usage{pub cpu:Option<f64>,pub memory:u64,pub disk:Option<f64>,pub network:Option<f64>,pub gpu:Option<f64>}
#[derive(Debug)]pub struct Group{pub key:Key,pub root:usize,pub members:Vec<usize>,pub usage:Usage}
fn add(to:&mut Option<f64>,value:Option<f64>){if let Some(value)=value{*to=Some(to.unwrap_or(0.0)+value);}}
fn launcher(row:&Row)->bool{super::data::protected(row)||["explorer.exe","services.exe","svchost.exe","cmd.exe","powershell.exe","pwsh.exe","conhost.exe","windowsterminal.exe","taskhostw.exe","taskeng.exe","userinit.exe","runtimebroker.exe","sihost.exe"].iter().any(|v|row.name.eq_ignore_ascii_case(v))}
fn path(row:&Row)->Option<&str>{row.app.as_ref().map(|a|a.normalized.as_str()).filter(|p|!p.is_empty())}
pub fn root(index:usize,rows:&[Row],pids:&HashMap<u32,usize>)->usize{
 let mut current=index;let mut seen=HashSet::new();
 for _ in 0..64{if !seen.insert(current){return index;}let row=&rows[current];let Some(parent)=pids.get(&row.parent).copied()else{break;};let ancestor=&rows[parent];
  if row.created<ancestor.created||launcher(ancestor)||super::data::protected(row)||path(row).is_none()||path(ancestor).is_none(){break;}
  // Separate executable tools/services retain their own rows even when an app
  // launched them. The installed WebView runtime belongs to its embedding app.
  if path(row)!=path(ancestor){let webview=path(row).is_some_and(|p|p.contains("\\microsoft\\edgewebview\\application\\")&&p.ends_with("\\msedgewebview2.exe"));if row.window||!webview{break;}}current=parent;
 }current
}
pub fn build(rows:&[Row],engines:&[EngineUsage])->Vec<Group>{
 let pids:HashMap<u32,usize>=rows.iter().enumerate().map(|(i,r)|(r.pid,i)).collect();let mut roots=HashMap::new();let mut result:Vec<Group>=Vec::new();let mut owners=HashMap::new();
 for (i,row) in rows.iter().enumerate(){let root=root(i,rows,&pids);let key=(rows[root].pid,rows[root].created);let group=*roots.entry(key).or_insert_with(||{result.push(Group{key,root,members:Vec::new(),usage:Usage::default()});result.len()-1});owners.insert(row.pid,group);let group=&mut result[group];group.members.push(i);add(&mut group.usage.cpu,row.cpu);group.usage.memory=group.usage.memory.saturating_add(row.memory);add(&mut group.usage.disk,row.disk);add(&mut group.usage.network,row.network);add(&mut group.usage.gpu,row.gpu);}
 let mut totals:HashMap<(usize,u32),f64>=HashMap::new();for cell in engines{if let Some(group)=owners.get(&cell.pid){*totals.entry((*group,cell.engine)).or_default()+=cell.value;}}
 if !engines.is_empty(){for group in &mut result{if group.usage.gpu.is_some(){group.usage.gpu=Some(0.0);}}for((i,_),value)in totals{result[i].usage.gpu=Some(result[i].usage.gpu.unwrap_or(0.0).max(value).min(100.0));}}
 for group in &mut result{if let Some(cpu)=group.usage.cpu.as_mut(){*cpu=cpu.min(100.0);}if let Some(gpu)=group.usage.gpu.as_mut(){*gpu=gpu.min(100.0);}group.members.sort_unstable_by_key(|i|(rows[*i].created,rows[*i].pid));}result
}
#[cfg(test)]mod tests{use super::*;use std::sync::{Arc,OnceLock};use super::super::apps::App;
 fn row(pid:u32,parent:u32,created:u64,path:&str,window:bool)->Row{Row{pid,parent,created,name:path.rsplit('\\').next().unwrap().into(),cpu:Some(1.0),memory:10,disk:Some(2.0),network:Some(3.0),gpu:Some(10.0),threads:1,handles:1,window,efficiency:false,suspended:false,app:Some(Arc::new(App{path:path.into(),normalized:path.to_lowercase(),fallback:path.into(),application_id:String::new(),details:OnceLock::new()}))}}
 #[test]fn groups_same_executable_but_separates_helper_tools(){let rows=vec![row(100,20,1,"C:\\App\\app.exe",true),row(101,100,2,"C:\\App\\app.exe",false),row(102,101,3,"C:\\App\\helper.exe",false)];let g=build(&rows,&[]);assert_eq!(g.len(),2);assert_eq!(g[0].members.len(),2);assert_eq!(g[0].usage.memory,20);assert_eq!(g[0].usage.cpu,Some(2.0));assert_eq!(g[0].usage.network,Some(6.0));}
 #[test]fn separate_instances_visible_apps_and_reused_parents_stay_separate(){let rows=vec![row(100,20,10,"C:\\A\\app.exe",true),row(101,20,11,"C:\\A\\app.exe",true),row(102,100,12,"C:\\B\\app.exe",true),row(103,100,9,"C:\\A\\app.exe",false)];assert_eq!(build(&rows,&[]).len(),4);}
 #[test]fn explorer_children_are_not_one_big_group(){let rows=vec![row(100,20,1,"C:\\Windows\\explorer.exe",true),row(101,100,2,"C:\\App\\app.exe",true)];assert_eq!(build(&rows,&[]).len(),2);}
 #[test]fn chatgpt_does_not_absorb_codex_tools(){let rows=vec![row(100,20,1,"C:\\Apps\\ChatGPT.exe",true),row(101,100,2,"C:\\Apps\\ChatGPT.exe",false),row(102,100,3,"C:\\Tools\\codex.exe",false),row(103,102,4,"C:\\Tools\\codex.exe",false),row(104,100,5,"C:\\Tools\\node.exe",false)];let g=build(&rows,&[]);assert_eq!(g.len(),3);assert_eq!(g[0].members,vec![0,1]);assert_eq!(g[1].members,vec![2,3]);}
 #[test]fn embedded_webview_remains_with_host(){let rows=vec![row(100,20,1,"C:\\Windows\\SystemApps\\SearchHost.exe",true),row(101,100,2,"C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\1.0\\msedgewebview2.exe",false),row(102,101,3,"C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\1.0\\msedgewebview2.exe",false)];assert_eq!(build(&rows,&[])[0].members.len(),3);}
 #[test]fn busiest_engine_is_aggregated_without_summing_different_engines(){let rows=vec![row(100,20,1,"C:\\App\\app.exe",true),row(101,100,2,"C:\\App\\app.exe",false)];let cells=vec![EngineUsage{pid:100,engine:0,value:10.0},EngineUsage{pid:101,engine:1,value:10.0}];assert_eq!(build(&rows,&cells)[0].usage.gpu,Some(10.0));}
}
