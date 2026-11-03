//! Narrow, read-only WMI client using the Windows COM API. No managed runtime.
use std::{ffi::c_void, ptr};
type P = *mut c_void;
#[repr(C)] struct Guid { a:u32,b:u16,c:u16,d:[u8;8] }
#[repr(C)] struct Variant { vt:u16,r:[u16;3],data:[u64;2] }
#[link(name="ole32")] extern "system" {
 fn CoInitializeEx(p:P,flags:u32)->i32;
 fn CoUninitialize();
 fn CoInitializeSecurity(sd:P,c:i32,services:P,r:P,auth:u32,imp:u32,info:P,cap:u32,r3:P)->i32;
 fn CoCreateInstance(clsid:*const Guid,outer:P,ctx:u32,iid:*const Guid,out:*mut P)->i32;
 fn CoSetProxyBlanket(p:P,a:u32,z:u32,principal:*const u16,level:u32,imp:u32,info:P,caps:u32)->i32;
}
#[link(name="oleaut32")] extern "system" {
 fn SysAllocString(s:*const u16)->*mut u16;
 fn SysFreeString(s:*mut u16);
 fn SysStringLen(s:*const u16)->u32;
 fn VariantClear(v:*mut Variant)->i32;
 fn SafeArrayGetLBound(a:P,d:u32,out:*mut i32)->i32;
 fn SafeArrayGetUBound(a:P,d:u32,out:*mut i32)->i32;
 fn SafeArrayGetElement(a:P,index:*const i32,out:P)->i32;
}
fn wide(s:&str)->Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
struct Bstr(*mut u16);
impl Bstr { fn new(s:&str)->Self { Self(unsafe{SysAllocString(wide(s).as_ptr())}) } }
impl Drop for Bstr { fn drop(&mut self){unsafe{SysFreeString(self.0)}} }
pub struct Object(P);
impl Drop for Object { fn drop(&mut self){if !self.0.is_null(){unsafe{let f:extern "system" fn(P)->u32=std::mem::transmute(slot(self.0,2));f(self.0);}}} }
unsafe fn slot(p:P,i:usize)->P { *(*(p as *mut *mut P)).add(i) }
fn ok(hr:i32)->Result<(),String> { if hr<0 {Err(format!("WMI 0x{:08X}",hr as u32))} else {Ok(())} }
#[derive(Debug,Clone)] pub enum Value { Text(String),Num(f64),Array(Vec<Value>),Empty }
impl Value { pub fn number(&self)->Option<f64>{ match self {Self::Num(n)=>Some(*n),Self::Text(t)=>t.parse().ok(),_=>None} } pub fn text(&self)->String{ match self{Self::Text(t)=>t.clone(),Self::Num(n)=>n.to_string(),_=>String::new()} } }
unsafe fn btext(p:*const u16)->String {if p.is_null(){String::new()}else{String::from_utf16_lossy(std::slice::from_raw_parts(p,SysStringLen(p) as usize))}}
unsafe fn value(v:&Variant)->Value {
 if v.vt & 0x2000 != 0 {
  let a=v.data[0] as P;let(mut lo,mut hi)=(0,0);if a.is_null()||SafeArrayGetLBound(a,1,&mut lo)<0||SafeArrayGetUBound(a,1,&mut hi)<0||hi-lo>4096{return Value::Empty;}
  let mut result=Vec::new();for i in lo..=hi { let item=match v.vt & 0xfff {
   8=>{let mut s=ptr::null_mut();if SafeArrayGetElement(a,&i,&mut s as *mut _ as P)>=0 {let t=btext(s);SysFreeString(s);Value::Text(t)}else{Value::Empty}},
   17=>{let mut n=0u8;SafeArrayGetElement(a,&i,&mut n as *mut _ as P);Value::Num(n as f64)},
   3|19=>{let mut n=0u32;SafeArrayGetElement(a,&i,&mut n as *mut _ as P);Value::Num(n as f64)},
   20|21=>{let mut n=0i64;SafeArrayGetElement(a,&i,&mut n as *mut _ as P);Value::Num(n as f64)},
   12=>{let mut item:Variant=std::mem::zeroed();SafeArrayGetElement(a,&i,&mut item as *mut _ as P);let r=value(&item);VariantClear(&mut item);r},_=>Value::Empty};result.push(item);
  }return Value::Array(result);
 }
 match v.vt {8=>Value::Text(btext(v.data[0] as *const u16)),2=>Value::Num(v.data[0] as i16 as f64),3=>Value::Num(v.data[0] as i32 as f64),19=>Value::Num(v.data[0] as u32 as f64),20=>Value::Num(v.data[0] as i64 as f64),21=>Value::Num(v.data[0] as f64),4=>Value::Num(f32::from_bits(v.data[0] as u32) as f64),5=>Value::Num(f64::from_bits(v.data[0])),_=>Value::Empty}
}
impl Object {
 pub fn get(&self,key:&str)->Value { unsafe{let f:extern "system" fn(P,*const u16,i32,*mut Variant,*mut i32,*mut i32)->i32=std::mem::transmute(slot(self.0,4));let mut v=std::mem::zeroed();if f(self.0,wide(key).as_ptr(),0,&mut v,ptr::null_mut(),ptr::null_mut())<0{return Value::Empty;}let result=value(&v);VariantClear(&mut v);result} }
 pub fn path(&self)->String {self.get("__PATH").text()}
}
pub struct Client { services:Object }
pub struct Apartment;
impl Apartment {pub fn new()->Result<Self,String>{unsafe{ok(CoInitializeEx(ptr::null_mut(),0))?;CoInitializeSecurity(ptr::null_mut(),-1,ptr::null_mut(),ptr::null_mut(),0,3,ptr::null_mut(),0,ptr::null_mut());}Ok(Self)}}
impl Drop for Apartment{fn drop(&mut self){unsafe{CoUninitialize()}}}
impl Client {
 pub fn connect(ns:&str)->Result<Self,String>{unsafe{
  let cls=Guid{a:0x4590f811,b:0x1d3a,c:0x11d0,d:[0x89,0x1f,0,0xaa,0,0x4b,0x2e,0x24]};let iid=Guid{a:0xdc12a687,b:0x737f,c:0x11cf,d:[0x88,0x4d,0,0xaa,0,0x4b,0x2e,0x24]};let mut p=ptr::null_mut();ok(CoCreateInstance(&cls,ptr::null_mut(),1,&iid,&mut p))?;let loc=Object(p);
  let f:extern "system" fn(P,*mut u16,*mut u16,*mut u16,*mut u16,i32,*mut u16,P,*mut P)->i32=std::mem::transmute(slot(loc.0,3));let ns=Bstr::new(ns);let mut services=ptr::null_mut();ok(f(loc.0,ns.0,ptr::null_mut(),ptr::null_mut(),ptr::null_mut(),0,ptr::null_mut(),ptr::null_mut(),&mut services))?;let obj=Object(services);ok(CoSetProxyBlanket(services,10,0,ptr::null(),3,3,ptr::null_mut(),0))?;Ok(Self{services:obj})
 }}
 pub fn query(&self,query:&str)->Result<Vec<Object>,String>{unsafe{let f:extern "system" fn(P,*mut u16,*mut u16,i32,P,*mut P)->i32=std::mem::transmute(slot(self.services.0,20));let lang=Bstr::new("WQL");let q=Bstr::new(query);let mut en=ptr::null_mut();ok(f(self.services.0,lang.0,q.0,48,ptr::null_mut(),&mut en))?;let en=Object(en);let next:extern "system" fn(P,i32,u32,*mut P,*mut u32)->i32=std::mem::transmute(slot(en.0,4));let mut result=Vec::new();loop{let mut obj=ptr::null_mut();let mut count=0;let hr=next(en.0,2000,1,&mut obj,&mut count);ok(hr)?;if count==0{break;}result.push(Object(obj));if result.len()>512{break;}}Ok(result)}}
 pub fn method(&self,path:&str,method:&str)->Result<Object,String>{unsafe{let f:extern "system" fn(P,*mut u16,*mut u16,i32,P,P,*mut P,*mut P)->i32=std::mem::transmute(slot(self.services.0,24));let path=Bstr::new(path);let method=Bstr::new(method);let mut out=ptr::null_mut();ok(f(self.services.0,path.0,method.0,0,ptr::null_mut(),ptr::null_mut(),&mut out,ptr::null_mut()))?;if out.is_null(){return Err("Empty WMI method output".into());}Ok(Object(out))}}
 pub fn method_u32(&self,path:&str,method:&str,key:&str,n:u32)->Result<Object,String>{unsafe{
  let get:extern "system" fn(P,*mut u16,i32,P,*mut P,*mut P)->i32=std::mem::transmute(slot(self.services.0,6));let path_b=Bstr::new(path);let class_name=path.rsplit(':' ).next().unwrap_or(path).split('.').next().unwrap_or(path);let class_b=Bstr::new(class_name);let mut class=ptr::null_mut();ok(get(self.services.0,class_b.0,0,ptr::null_mut(),&mut class,ptr::null_mut()))?;let class=Object(class);
  let get_method:extern "system" fn(P,*const u16,i32,*mut P,*mut P)->i32=std::mem::transmute(slot(class.0,19));let mut signature=ptr::null_mut();ok(get_method(class.0,wide(method).as_ptr(),0,&mut signature,ptr::null_mut()))?;if signature.is_null(){return Err("WMI method has no input signature".into());}let signature=Object(signature);
  let spawn:extern "system" fn(P,i32,*mut P)->i32=std::mem::transmute(slot(signature.0,15));let mut input=ptr::null_mut();ok(spawn(signature.0,0,&mut input))?;let input=Object(input);let put:extern "system" fn(P,*const u16,i32,*mut Variant,i32)->i32=std::mem::transmute(slot(input.0,5));let mut v=Variant{vt:3,r:[0;3],data:[n as u64,0]};ok(put(input.0,wide(key).as_ptr(),0,&mut v,19))?;
  let exec:extern "system" fn(P,*mut u16,*mut u16,i32,P,P,*mut P,*mut P)->i32=std::mem::transmute(slot(self.services.0,24));let method_b=Bstr::new(method);let mut output=ptr::null_mut();ok(exec(self.services.0,path_b.0,method_b.0,0,ptr::null_mut(),input.0,&mut output,ptr::null_mut()))?;if output.is_null(){return Err("Empty WMI method output".into());}Ok(Object(output))
 }}
}


