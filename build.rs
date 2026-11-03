// Embeds the multi-size app icon using std only; no resource compiler is needed.
use std::{env,fs,path::PathBuf};
enum Resource{Directory(Vec<(u32,Resource)>),Data(Vec<u8>)}
fn word(bytes:&[u8],offset:usize)->u16{u16::from_le_bytes(bytes[offset..offset+2].try_into().unwrap())}
fn dword(bytes:&[u8],offset:usize)->u32{u32::from_le_bytes(bytes[offset..offset+4].try_into().unwrap())}
fn set32(bytes:&mut [u8],offset:usize,value:u32){bytes[offset..offset+4].copy_from_slice(&value.to_le_bytes());}
fn emit(node:&Resource,bytes:&mut Vec<u8>,relocations:&mut Vec<u32>)->u32{
    while bytes.len()%4!=0{bytes.push(0);}
    let offset=bytes.len();
    match node{
        Resource::Directory(entries)=>{
            bytes.resize(offset+16+entries.len()*8,0);
            bytes[offset+14..offset+16].copy_from_slice(&(entries.len()as u16).to_le_bytes());
            for (index,(id,child)) in entries.iter().enumerate(){
                let address=emit(child,bytes,relocations);
                set32(bytes,offset+16+index*8,*id);
                set32(bytes,offset+20+index*8,address|if matches!(child,Resource::Directory(_)){0x80000000}else{0});
            }
        }
        Resource::Data(data)=>{
            bytes.resize(offset+16,0);let payload=bytes.len()as u32;
            set32(bytes,offset,payload);set32(bytes,offset+4,data.len()as u32);
            relocations.push(offset as u32);bytes.extend_from_slice(data);
        }
    }
    offset as u32
}
fn object(icon:&[u8])->Vec<u8>{
    assert_eq!(word(icon,2),1,"Not an ICO file");let count=word(icon,4)as usize;
    let mut images=Vec::new();let mut group=icon[..6].to_vec();
    for i in 0..count{
        let offset=6+i*16;let start=dword(icon,offset+12)as usize;let size=dword(icon,offset+8)as usize;
        group.extend_from_slice(&icon[offset..offset+12]);group.extend_from_slice(&((i+1)as u16).to_le_bytes());
        images.push(((i+1)as u32,Resource::Directory(vec![(0x409,Resource::Data(icon[start..start+size].to_vec()))])));
    }
    let tree=Resource::Directory(vec![(3,Resource::Directory(images)),(14,Resource::Directory(vec![(101,Resource::Directory(vec![(0x409,Resource::Data(group))]))])),(24,Resource::Directory(vec![(1,Resource::Directory(vec![(0x409,Resource::Data(include_bytes!("assets/QuietTherma.manifest").to_vec()))]))]))]);
    let mut data=Vec::new();let mut relocations=Vec::new();emit(&tree,&mut data,&mut relocations);
    let relocation_offset=60+data.len()as u32;let symbol_offset=relocation_offset+relocations.len()as u32*10;
    let mut coff=vec![0u8;60];coff[..2].copy_from_slice(&0x8664u16.to_le_bytes());coff[2..4].copy_from_slice(&1u16.to_le_bytes());
    set32(&mut coff,8,symbol_offset);set32(&mut coff,12,1);
    coff[20..28].copy_from_slice(b".rsrc\0\0\0");set32(&mut coff,36,data.len()as u32);set32(&mut coff,40,60);set32(&mut coff,44,relocation_offset);
    coff[52..54].copy_from_slice(&(relocations.len()as u16).to_le_bytes());set32(&mut coff,56,0x40300040);
    coff.extend_from_slice(&data);
    for offset in relocations{coff.extend_from_slice(&offset.to_le_bytes());coff.extend_from_slice(&0u32.to_le_bytes());coff.extend_from_slice(&3u16.to_le_bytes());}
    coff.extend_from_slice(b".rsrc\0\0\0");coff.extend_from_slice(&0u32.to_le_bytes());coff.extend_from_slice(&1u16.to_le_bytes());
    coff.extend_from_slice(&0u16.to_le_bytes());coff.extend_from_slice(&[3,0]);coff.extend_from_slice(&4u32.to_le_bytes());coff
}
fn main(){
    let cargo=env::var_os("OUT_DIR");
    if let Some(ref output)=cargo{
        let target=env::var("TARGET").unwrap_or_default();
        assert!(target.starts_with("x86_64-pc-windows"),"QuietTherma targets 64-bit Windows");
        let path=PathBuf::from(output).join("quiettherma-icon.obj");fs::write(&path,object(include_bytes!("assets/QuietTherma.ico"))).unwrap();
        println!("cargo:rustc-link-arg={}",path.display());println!("cargo:rerun-if-changed=assets/QuietTherma.ico");
        println!("cargo:rerun-if-changed=assets/QuietTherma.manifest");
        // Cargo's output executable needs the optional FPS collector beside it.
        if let Some(bin_dir)=PathBuf::from(output).ancestors().nth(3){
            let helpers=bin_dir.join("helpers");fs::create_dir_all(&helpers).unwrap();
            fs::copy(PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("helpers/PresentMon.exe"),helpers.join("PresentMon.exe")).unwrap();
        }
        println!("cargo:rerun-if-changed=helpers/PresentMon.exe");
    }else{
        let output=env::args_os().nth(1).expect("Output object path required");fs::write(output,object(include_bytes!("assets/QuietTherma.ico"))).unwrap();
    }
}
