use std::path::Path;
use windows::{core::{w,PCWSTR},Win32::System::Registry::{RegCloseKey,RegCreateKeyExW,RegSetValueExW,HKEY,HKEY_CURRENT_USER,KEY_SET_VALUE,REG_OPTION_NON_VOLATILE,REG_SZ}};

fn set_registry_value(path:&str,name:PCWSTR,value:&str)->Result<(),String>{
    let path_wide:Vec<u16>=path.encode_utf16().chain(Some(0)).collect();
    let mut key=HKEY::default();
    let result=unsafe{RegCreateKeyExW(HKEY_CURRENT_USER,PCWSTR(path_wide.as_ptr()),None,PCWSTR::null(),REG_OPTION_NON_VOLATILE,KEY_SET_VALUE,None,&mut key,None)};
    if result.0!=0{return Err(format!("Create protocol key {path}: {result:?}"))}
    let wide:Vec<u16>=value.encode_utf16().chain(Some(0)).collect();
    let bytes=unsafe{std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(),wide.len()*2)};
    let result=unsafe{RegSetValueExW(key,name,None,REG_SZ,Some(bytes))};
    let _=unsafe{RegCloseKey(key)};
    if result.0!=0{return Err(format!("Set protocol value {path}: {result:?}"))}
    Ok(())
}

pub fn register(executable:&Path)->Result<(),String>{
    let executable=executable.to_str().ok_or("Prospero executable path is not Unicode")?;
    let base=r"Software\Classes\poetrade";
    set_registry_value(base,PCWSTR::null(),"URL:Prospero Trade Link")?;
    set_registry_value(base,w!("URL Protocol"),"")?;
    set_registry_value(&format!(r"{base}\shell\open\command"),PCWSTR::null(),&format!("\"{executable}\" \"%1\""))?;
    Ok(())
}
