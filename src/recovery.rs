use std::{env,fs,path::{Path,PathBuf},process::Command,time::{Duration,Instant}};
use windows::{core::PCWSTR,Win32::{Foundation::CloseHandle,System::Threading::{OpenProcess,WaitForSingleObject,PROCESS_SYNCHRONIZE},UI::WindowsAndMessaging::{MessageBoxW,MB_ICONWARNING,MB_SETFOREGROUND,MB_TOPMOST,MB_YESNO,IDYES}}};

use crate::data_dir;

pub struct FallbackRun {pub target:PathBuf,pub target_version:String}

fn wait_for_parent(parent:u32)->bool{
    if let Ok(handle)=unsafe{OpenProcess(PROCESS_SYNCHRONIZE,false,parent)}{
        let result=unsafe{WaitForSingleObject(handle,30_000)};
        unsafe{let _=CloseHandle(handle);}
        result.0==0
    }else{true}
}

fn version(value:&str)->Option<[u64;3]>{
    let mut parts=value.trim_start_matches(['v','V']).split('.').map(str::parse::<u64>);
    let result=[parts.next()?.ok()?,parts.next()?.ok()?,parts.next()?.ok()?];
    parts.next().is_none().then_some(result)
}

fn marker_path()->PathBuf{data_dir().join(".last-run.json")}

pub fn fallback_args()->Option<FallbackRun>{
    let mut args=env::args_os().skip(1);
    if args.next()?.to_str()!=Some("--fallback-run"){return None}
    let parent=args.next()?.to_str()?.parse::<u32>().ok()?;
    let target=PathBuf::from(args.next()?);
    let target_version=args.next()?.to_str()?.to_string();
    if args.next().is_some()||!target.is_absolute()||target.file_name()?.to_str()? != "Prospero.exe"||version(&target_version).is_none(){return None}
    // The launching copy still owns the single-instance mutex until it exits.
    if !wait_for_parent(parent){return None}
    Some(FallbackRun{target,target_version})
}

/// Older backups do not understand fallback arguments. A current-version helper
/// starts them after the mutex is released and checks updates for the installed copy.
pub fn run_helper_if_requested()->bool{
    let mut args=env::args_os().skip(1);
    if args.next().as_deref()!=Some(std::ffi::OsStr::new("--fallback-helper")){return false}
    let settings=(||->Option<(u32,PathBuf,PathBuf,String,PathBuf)>{
        let parent=args.next()?.to_str()?.parse::<u32>().ok()?;
        let backup=PathBuf::from(args.next()?);
        let target=PathBuf::from(args.next()?);
        let current=args.next()?.to_str()?.to_string();
        let storage=PathBuf::from(args.next()?);
        if args.next().is_some()||!backup.is_file()||!target.is_file()||!storage.is_absolute()||version(&current).is_none(){return None}
        if !backup.starts_with(target.parent()?.join("backups")){return None}
        Some((parent,backup,target,current,storage))
    })();
    let Some((parent,backup,target,current,storage))=settings else{return true};
    if !wait_for_parent(parent){return true}
    let Some(folder)=backup.parent() else{return true};
    let marker=storage.join("data/.last-run.json");
    let original_marker=fs::read(&marker).ok();
    let mut child=match Command::new(&backup).current_dir(folder).env("PROSPERO_FALLBACK_STORAGE",&storage).env("PROSPERO_FALLBACK_CHILD","1").spawn(){Ok(child)=>child,Err(error)=>{eprintln!("Could not launch backup: {error}");return true}};
    let updater=target.with_file_name("updater.exe");
    let config=target.with_file_name("updater.json");
    let signal=storage.join("data").join(format!(".update-exit-{}",child.id()));
    let mut next_check=Instant::now();
    let mut last_updater:Option<std::process::Child>=None;
    let mut protocol_restored=false;
    let started=Instant::now();
    loop {
        if child.try_wait().ok().flatten().is_some(){break}
        if !protocol_restored&&started.elapsed()>=Duration::from_secs(3){
            if !cfg!(debug_assertions)&&target.with_file_name(".prospero-installed").is_file(){let _=crate::trade_protocol::register(&target);}
            protocol_restored=true;
        }
        if Instant::now()>=next_check&&updater.is_file()&&config.is_file(){
            let ready=last_updater.as_mut().is_none_or(|process|process.try_wait().map(|status|status.is_some()).unwrap_or(false));
            if ready{last_updater=Command::new(&updater).arg("--pid").arg(child.id().to_string()).arg("--exe").arg(&target).arg("--version").arg(&current).arg("--signal").arg(&signal).spawn().ok();next_check=Instant::now()+Duration::from_secs(3600);}
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if let Some(contents)=original_marker {let _=fs::write(marker,contents);}
    true
}

fn newest_backup(exe:&Path,current:&str)->Option<(String,PathBuf)>{
    let current=version(current)?;
    let directory=exe.parent()?.join("backups");
    let versioned=fs::read_dir(&directory).ok()?.flatten().filter_map(|entry|{
        if !entry.file_type().ok()?.is_dir(){return None}
        let folder=entry.file_name().to_string_lossy().to_string();
        let candidate=version(&folder)?;
        if candidate>=current{return None}
        let path=entry.path().join("Prospero.exe");
        path.is_file().then_some((candidate,folder,path))
    }).max_by_key(|(candidate,_,_)|*candidate).map(|(_,label,path)|(label,path));
    versioned.or_else(||{let path=directory.join("legacy/Prospero.exe");path.is_file().then_some(("previous version".into(),path))})
}

pub fn offer_fallback(exe:&Path,current:&str)->bool{
    let Ok(bytes)=fs::read(marker_path()) else{return false};
    let Ok(marker)=serde_json::from_slice::<serde_json::Value>(&bytes) else{return false};
    let same_exe=marker["exe"].as_str().is_some_and(|path|path.eq_ignore_ascii_case(&exe.to_string_lossy()));
    if !same_exe||marker["version"].as_str()!=Some(current){return false}
    let Some((backup_version,backup))=newest_backup(exe,current) else{return false};
    let title:Vec<u16>="Prospero recovery".encode_utf16().chain(Some(0)).collect();
    let message=format!("Prospero {current} did not close normally last time.\n\nRun backup {backup_version} for this session? The installed version stays in place, and the backup can still check for newer updates.");
    let message:Vec<u16>=message.encode_utf16().chain(Some(0)).collect();
    let answer=unsafe{MessageBoxW(None,PCWSTR(message.as_ptr()),PCWSTR(title.as_ptr()),MB_YESNO|MB_ICONWARNING|MB_SETFOREGROUND|MB_TOPMOST)};
    if answer!=IDYES{return false}
    let storage=if exe.with_file_name(".prospero-installed").exists(){
        env::var_os("LOCALAPPDATA").map(PathBuf::from).map(|base|base.join("Prospero"))
    }else{exe.parent().map(Path::to_path_buf)};
    let Some(storage)=storage else{return false};
    let legacy=version(&backup_version).is_none_or(|candidate|candidate<[0,4,2]);
    let mut launch=if legacy{let mut command=Command::new(exe);command.arg("--fallback-helper").arg(std::process::id().to_string()).arg(&backup).arg(exe).arg(current).arg(&storage);command}
        else{let mut command=Command::new(backup);command.arg("--fallback-run").arg(std::process::id().to_string()).arg(exe).arg(current).env("PROSPERO_FALLBACK_STORAGE",storage);command};
    match launch.spawn(){
        Ok(_)=>true,
        Err(error)=>{eprintln!("Could not start fallback: {error}");false}
    }
}

pub struct CrashGuard {path:PathBuf,pid:u32}

impl CrashGuard {
    pub fn start(exe:&Path,version:&str)->Result<Self,String>{
        let path=marker_path();
        fs::create_dir_all(path.parent().ok_or("Missing data folder")?).map_err(|error|error.to_string())?;
        let pid=std::process::id();
        let value=serde_json::json!({"exe":exe.to_string_lossy(),"version":version,"pid":pid});
        fs::write(&path,value.to_string()).map_err(|error|format!("Save run marker: {error}"))?;
        Ok(Self{path,pid})
    }
}

impl Drop for CrashGuard {
    fn drop(&mut self){
        if std::thread::panicking(){return}
        let Ok(bytes)=fs::read(&self.path) else{return};
        let Ok(value)=serde_json::from_slice::<serde_json::Value>(&bytes) else{return};
        if value["pid"].as_u64()==Some(self.pid as u64){let _=fs::remove_file(&self.path);}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_selection_uses_newest_older_version(){
        let root=env::temp_dir().join(format!("prospero-recovery-test-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        for name in ["v0.4.0","v0.4.1","v0.5.0"]{
            let dir=root.join("backups").join(name);fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Prospero.exe"),b"test").unwrap();fs::write(dir.join(".prospero-installed"),b"1").unwrap();
        }
        let selected=newest_backup(&root.join("Prospero.exe"),"0.5.0").unwrap();
        assert_eq!(selected.0,"v0.4.1");
        let legacy=root.join("backups/legacy");fs::create_dir_all(&legacy).unwrap();fs::write(legacy.join("Prospero.exe"),b"old").unwrap();
        assert_eq!(newest_backup(&root.join("Prospero.exe"),"0.5.0").unwrap().0,"v0.4.1");
        let _=fs::remove_dir_all(root);
    }
    #[test]
    fn clean_exit_removes_only_its_own_marker(){
        let path=env::temp_dir().join(format!("prospero-crash-guard-test-{}.json",std::process::id()));
        let pid=std::process::id();
        fs::write(&path,serde_json::json!({"pid":pid}).to_string()).unwrap();
        drop(CrashGuard{path:path.clone(),pid});
        assert!(!path.exists());
        fs::write(&path,serde_json::json!({"pid":pid+1}).to_string()).unwrap();
        drop(CrashGuard{path:path.clone(),pid});
        assert!(path.exists());
        let _=fs::remove_file(path);
    }
}
