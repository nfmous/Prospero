#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, fs, io::{Read,Write}, path::{Path, PathBuf}, thread, time::Duration};
use tao::{dpi::{LogicalSize,PhysicalPosition,PhysicalSize}, event::{Event,WindowEvent}, event_loop::{ControlFlow,EventLoopBuilder,EventLoopProxy}, window::WindowBuilder};
use wry::{Rect,WebContext,WebViewBuilder};
use tao::platform::windows::WindowExtWindows;
use base64::Engine;
use sha2::{Digest,Sha256};
use windows::{core::PCWSTR, Win32::{Foundation::{CloseHandle,HWND}, System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE}, UI::{Shell::ShellExecuteW,WindowsAndMessaging::{MessageBoxW,SetForegroundWindow,SetWindowPos,HWND_TOPMOST,SWP_NOMOVE,SWP_NOSIZE,SWP_SHOWWINDOW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,SW_SHOWNORMAL}}}};
#[path="versioned_backup.rs"] mod versioned_backup;
#[path="window_placement.rs"] mod window_placement;

fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(Some(0)).collect() }
fn message(owner:Option<HWND>, title: &str, body: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    let title=wide(title); let body=wide(body);
    unsafe { MessageBoxW(owner, PCWSTR(body.as_ptr()), PCWSTR(title.as_ptr()), flags | MB_SETFOREGROUND | MB_TOPMOST).0 }
}
fn error(text: &str) { message(None,"Prospero updater", text, MB_OK | MB_ICONERROR); }
fn version(value: &str) -> Option<Vec<u64>> {
    let value=value.trim_start_matches(['v','V']);
    let core=value.split(['-','+']).next()?;
    let mut parts=core.split('.').map(str::parse::<u64>).collect::<Result<Vec<_>,_>>().ok()?;
    if parts.len()==2 {parts.push(0)}
    (parts.len()==3).then_some(parts)
}
fn newer(latest: &str, current: &str) -> bool {
    match (version(latest),version(current)) { (Some(a),Some(b))=>a>b, _=>false }
}
fn repo_from_config(exe: &Path) -> Result<String,String> {
    let config=exe.with_file_name("updater.json");
    let data=fs::read(&config).map_err(|e|format!("Read {}: {e}",config.display()))?;
    let json:serde_json::Value=serde_json::from_slice(&data).map_err(|e|e.to_string())?;
    let repo=json.get("github_repo").and_then(|v|v.as_str()).unwrap_or("");
    let parts:Vec<_>=repo.split('/').collect();
    if parts.len()!=2 || parts.iter().any(|p|p.is_empty() || !p.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-' || b==b'_' || b==b'.')) {return Err("Set github_repo to owner/repository in updater.json".into())}
    Ok(repo.to_string())
}
fn args() -> Result<(u32,PathBuf,String,PathBuf),String> {
    let mut pid=None; let mut exe=None; let mut current=None;let mut signal=None;
    let mut args=env::args_os().skip(1);
    while let Some(key)=args.next() {
        let value=args.next().ok_or("Missing argument value")?;
        match key.to_str() {Some("--pid")=>pid=value.to_str().and_then(|s|s.parse().ok()),Some("--exe")=>exe=Some(PathBuf::from(value)),Some("--version")=>current=value.to_str().map(str::to_owned),Some("--signal")=>signal=Some(PathBuf::from(value)),_=>return Err("Invalid arguments".into())}
    }
    let exe=exe.ok_or("Missing executable path")?;
    if !exe.is_absolute() || !exe.is_file() || exe.file_name().and_then(|s|s.to_str()).map(|s|!s.eq_ignore_ascii_case("prospero.exe")).unwrap_or(true) {return Err("Invalid Prospero executable path".into())}
    Ok((pid.ok_or("Missing process ID")?,exe,current.ok_or("Missing version")?,signal.ok_or("Missing exit signal path")?))
}
fn request_exit_and_wait(pid:u32,signal:&Path) -> Result<(),String> {
    let handle=unsafe{OpenProcess(PROCESS_SYNCHRONIZE,false,pid)}.map_err(|e|format!("Open Prospero process: {e}"))?;
    if let Err(error)=fs::write(signal,b"update") {let _=unsafe{CloseHandle(handle)};return Err(format!("Request Prospero exit: {error}"))}
    let result=unsafe{WaitForSingleObject(handle,60_000)};
    let _=unsafe{CloseHandle(handle)};
    if result.0!=0 {return Err("Prospero did not close within one minute. Update canceled.".into())}
    Ok(())
}
struct UpdatePrompt { current:String, latest:String, patches:Vec<(String,String)> }
enum UpdateEvent { Approve, Later, Progress(u8,String), ElevatedStarted, Finished(Result<(),String>), Close }
fn report(proxy:&EventLoopProxy<UpdateEvent>,percent:u8,status:&str) {let _=proxy.send_event(UpdateEvent::Progress(percent,status.into()));}
fn file_digest(path:&Path)->Result<String,String>{
    let mut file=fs::File::open(path).map_err(|e|format!("Open {} for verification: {e}",path.display()))?;
    let mut digest=Sha256::new();
    let mut buffer=[0u8;65536];
    loop {let read=file.read(&mut buffer).map_err(|e|format!("Verify {}: {e}",path.display()))?;if read==0{break}digest.update(&buffer[..read]);}
    Ok(format!("{:x}",digest.finalize()))
}
fn install(pid:u32,exe:PathBuf,signal:PathBuf,current:String,url:String,expected_size:u64,expected_digest:Option<String>,restart_here:bool,client:reqwest::blocking::Client,proxy:EventLoopProxy<UpdateEvent>) -> Result<(),String> {
    let temp=exe.with_file_name(format!("Prospero.exe.download-{pid}"));
    let backup=exe.with_file_name(format!("Prospero.exe.backup-{pid}"));
    let result=(|| -> Result<(),String> {
        report(&proxy,0,"Closing Prospero");
        request_exit_and_wait(pid,&signal)?;
        report(&proxy,0,"Downloading the new Prospero");
        let mut response=client.get(url).timeout(Duration::from_secs(300)).send().and_then(|r|r.error_for_status()).map_err(|e|format!("Download update: {e}"))?;
        let mut file=fs::File::create(&temp).map_err(|e|format!("Create update file: {e}"))?;
        let mut buffer=[0u8;65536]; let mut received=0u64;
        loop {
            let count=response.read(&mut buffer).map_err(|e|format!("Read update: {e}"))?;
            if count==0 {break}
            file.write_all(&buffer[..count]).map_err(|e|format!("Save update: {e}"))?;
            received+=count as u64;
            report(&proxy,((received.saturating_mul(85)/expected_size).min(85)) as u8,"Downloading the new Prospero");
        }
        file.flush().map_err(|e|e.to_string())?;
        if received!=expected_size {return Err("Downloaded update size does not match the release asset".into())}
        drop(file);
        let downloaded_digest=file_digest(&temp)?;
        if expected_digest.as_ref().is_some_and(|digest|digest!=&downloaded_digest){return Err("Downloaded update checksum does not match the release asset".into())}
        report(&proxy,94,"Installing your update");
        thread::sleep(Duration::from_millis(300));
        versioned_backup::preserve(&exe,Some(&current))?;
        fs::rename(&exe,&backup).map_err(|e|format!("Back up existing Prospero.exe: {e}"))?;
        if let Err(e)=fs::rename(&temp,&exe) {let _=fs::rename(&backup,&exe);return Err(format!("Install update: {e}"))}
        let installed_digest=file_digest(&exe);
        if installed_digest.as_deref()!=Ok(downloaded_digest.as_str()) {
            let _=fs::remove_file(&exe);
            let _=fs::rename(&backup,&exe);
            return Err("Installed executable did not match the verified download; the previous version was restored".into())
        }
        let _=fs::remove_file(&backup);
        if restart_here {restart_prospero(&exe)?;}
        report(&proxy,100,"Prospero is ready!");
        Ok(())
    })();
    if result.is_err() {let _=fs::remove_file(&temp);}
    result
}
fn restart_prospero(exe:&Path)->Result<(),String>{
    std::process::Command::new(exe).current_dir(exe.parent().ok_or("Missing install folder")?).spawn().map_err(|e|format!("Update installed, but Prospero could not restart: {e}"))?;
    Ok(())
}
fn updater_position_path(exe:&Path)->PathBuf {
    let data=if exe.with_file_name(".prospero-installed").exists(){env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("Prospero").join("data")}
        else{exe.parent().unwrap_or_else(||Path::new(".")).join("data")};
    data.join("updater-window.json")
}
fn show_update(pid:u32,exe:PathBuf,signal:PathBuf,current:String,url:String,expected_size:u64,expected_digest:Option<String>,receipt:Option<PathBuf>,client:reqwest::blocking::Client,prompt:Option<UpdatePrompt>) -> Result<(),String> {
    let event_loop=EventLoopBuilder::<UpdateEvent>::with_user_event().build();
    let asks_user=prompt.is_some();
    let height=if asks_user{600.0}else{390.0};
    let width=if asks_user{550.0}else{420.0};
    let window=WindowBuilder::new().with_title("Prospero updater").with_always_on_top(true).with_visible(false).with_inner_size(LogicalSize::new(width,height)).with_resizable(false).build(&event_loop).map_err(|e|e.to_string())?;
    let owner_bounds=window_placement::prospero_bounds(Some(pid));
    let position_path=updater_position_path(&exe);let mut position=window_placement::FloatingPosition::load(&position_path);
    position.place(&window,&event_loop,owner_bounds);
    let profile_name=if asks_user{"UpdaterPromptWebView2"}else{"UpdaterWebView2"};
    let profile=env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("Prospero").join(profile_name);
    fs::create_dir_all(&profile).map_err(|e|format!("Create updater browser data folder {}: {e}",profile.display()))?;
    let mut context=WebContext::new(Some(profile));
    let logo=base64::engine::general_purpose::STANDARD.encode(include_bytes!("logo_128.png"));
    let payload=match prompt {Some(prompt)=>serde_json::json!({"prompt":true,"current":prompt.current,"latest":prompt.latest,"patches":prompt.patches.into_iter().map(|(version,notes)|serde_json::json!({"version":version,"notes":notes})).collect::<Vec<_>>()}),None=>serde_json::json!({"prompt":false})};
    let payload=base64::engine::general_purpose::STANDARD.encode(payload.to_string());
    let html=include_str!("updater_ui.html").replace("__LOGO_DATA__",&logo).replace("__PAYLOAD_DATA__",&payload);
    let size=window.inner_size();
    let input_proxy=event_loop.create_proxy();
    let webview=WebViewBuilder::new_with_web_context(&mut context).with_html(&html).with_bounds(Rect{position:PhysicalPosition::new(0,0).into(),size:PhysicalSize::new(size.width,size.height).into()}).with_ipc_handler(move |message|{
        let event=match message.body().as_str(){"approve"=>UpdateEvent::Approve,"later"=>UpdateEvent::Later,_=>return};
        let _=input_proxy.send_event(event);
    }).build(&window).map_err(|e|e.to_string())?;
    let hwnd=HWND(window.hwnd() as _);
    window.set_visible(true);
    unsafe{let _=SetWindowPos(hwnd,Some(HWND_TOPMOST),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_SHOWWINDOW);let _=SetForegroundWindow(hwnd);}
    let proxy=event_loop.create_proxy();
    let close_proxy=proxy.clone();
    if !asks_user{let _=proxy.send_event(UpdateEvent::Approve);}
    let mut job=Some((pid,exe,signal,current,url,expected_size,expected_digest,receipt,client));
    let mut started=false;
    let mut finished=false;
    event_loop.run(move |event,_,flow| { let _=&context; *flow=ControlFlow::Wait;match event {
        Event::UserEvent(UpdateEvent::Approve) if !started=>{
            let Some((pid,exe,signal,current,url,size,digest,receipt,client))=job.take() else{return};
            started=true;
            let _=webview.evaluate_script("showProgress()");
            let proxy=proxy.clone();
            thread::spawn(move || {
                let result=(||->Result<(),String>{
                    if let Some(receipt)=receipt {
                        let result=install(pid,exe,signal,current,url,size,digest,false,client,proxy.clone());
                        let status=match &result{Ok(())=>"ok".to_string(),Err(error)=>format!("error:{error}")};
                        fs::write(&receipt,status).map_err(|error|format!("Update finished, but could not notify the restart launcher: {error}"))?;
                        result
                    }else{
                        let program_files=env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(||PathBuf::from(r"C:\Program Files"));
                        if exe.starts_with(program_files){
                            let receipt=signal.with_file_name(format!(".update-restart-{pid}"));
                            let _=fs::remove_file(&receipt);
                            report(&proxy,0,"Waiting for administrator permission");
                            elevate_update(pid,&exe,&signal,&current,&url,size,digest.as_deref(),&receipt)?;
                            let _=proxy.send_event(UpdateEvent::ElevatedStarted);
                            for _ in 0..2100 {
                                if let Ok(status)=fs::read_to_string(&receipt){
                                    let _=fs::remove_file(&receipt);
                                    if status=="ok"{return restart_prospero(&exe)}
                                    return Err(status.trim_start_matches("error:").to_string())
                                }
                                thread::sleep(Duration::from_millis(200));
                            }
                            Err("Update did not report completion; restart Prospero manually if it was installed".into())
                        }else{install(pid,exe,signal,current,url,size,digest,true,client,proxy.clone())}
                    }
                })();
                let _=proxy.send_event(UpdateEvent::Finished(result));
            });
        },
        Event::UserEvent(UpdateEvent::Later) if !started=>{position.save(&position_path,&window,owner_bounds);*flow=ControlFlow::Exit},
        Event::UserEvent(UpdateEvent::Progress(p,s))=>{let script=format!("progress({p},{})",serde_json::to_string(&s).unwrap());let _=webview.evaluate_script(&script);},
        Event::UserEvent(UpdateEvent::ElevatedStarted)=>{position.save(&position_path,&window,owner_bounds);window.set_visible(false)},
        Event::UserEvent(UpdateEvent::Finished(Ok(())))=>{finished=true;let _=webview.evaluate_script("progress(100,'Prospero is ready!')");let proxy=close_proxy.clone();thread::spawn(move || {thread::sleep(Duration::from_secs(3));let _=proxy.send_event(UpdateEvent::Close);});},
        Event::UserEvent(UpdateEvent::Finished(Err(e)))=>{finished=true;position.save(&position_path,&window,owner_bounds);message(Some(hwnd),"Prospero updater",&e,MB_OK|MB_ICONERROR);*flow=ControlFlow::Exit;},
        Event::UserEvent(UpdateEvent::Close)=>{position.save(&position_path,&window,owner_bounds);*flow=ControlFlow::Exit},
        Event::WindowEvent{event:WindowEvent::CloseRequested,..} if !started||finished=>{position.save(&position_path,&window,owner_bounds);*flow=ControlFlow::Exit},
        Event::WindowEvent{event:WindowEvent::Focused(true),..}=>unsafe{let _=SetWindowPos(hwnd,Some(HWND_TOPMOST),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_SHOWWINDOW);},
        _=>{}
    }});
}
fn elevate_update(pid:u32,exe:&Path,signal:&Path,current:&str,url:&str,size:u64,digest:Option<&str>,receipt:&Path)->Result<(),String>{
    let payload=serde_json::json!({"pid":pid,"exe":exe,"signal":signal,"current":current,"url":url,"size":size,"digest":digest,"receipt":receipt}).to_string();
    let payload=base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload);
    let myself=env::current_exe().map_err(|e|e.to_string())?;
    let myself=wide(&myself.to_string_lossy());let verb=wide("runas");let arguments=wide(&format!("--apply {payload}"));
    let result=unsafe{ShellExecuteW(None,PCWSTR(verb.as_ptr()),PCWSTR(myself.as_ptr()),PCWSTR(arguments.as_ptr()),PCWSTR::null(),SW_SHOWNORMAL)};
    if result.0 as isize<=32{return Err("Administrator permission was declined or Windows could not start the update.".into())}
    Ok(())
}
fn apply(payload:&str)->Result<(),String>{
    let bytes=base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload).map_err(|e|e.to_string())?;
    let value:serde_json::Value=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    let pid=value["pid"].as_u64().and_then(|p|u32::try_from(p).ok()).ok_or("Missing process ID")?;
    let exe=PathBuf::from(value["exe"].as_str().ok_or("Missing executable path")?);
    let signal=PathBuf::from(value["signal"].as_str().ok_or("Missing exit signal")?);
    let current=value["current"].as_str().ok_or("Missing current version")?.to_string();
    let url=value["url"].as_str().ok_or("Missing download URL")?.to_string();
    let size=value["size"].as_u64().filter(|v|*v>0).ok_or("Invalid download size")?;
    let digest=value["digest"].as_str().filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())).map(str::to_ascii_lowercase);
    let receipt=PathBuf::from(value["receipt"].as_str().ok_or("Missing restart receipt")?);
    if !exe.is_absolute() || !signal.is_absolute() || !receipt.is_absolute() || !exe.is_file() || !exe.file_name().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("Prospero.exe")).unwrap_or(false){return Err("Invalid update paths".into())}
    if !url.starts_with("https://github.com/"){return Err("Invalid release download URL".into())}
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).user_agent("Prospero-Updater").build().map_err(|e|e.to_string())?;
    let result=show_update(pid,exe,signal,current,url,size,digest,Some(receipt.clone()),client,None);
    if let Err(error)=&result {let _=fs::write(receipt,format!("error:{error}"));}
    result
}
fn changes_since(client:&reqwest::blocking::Client,repo:&str,current:&str,latest:&serde_json::Value)->Vec<(String,String)>{
    let latest_tag=latest.get("tag_name").and_then(|v|v.as_str()).unwrap_or("");
    let mut patches=Vec::new();
    for page in 1..=5 {
        let releases:Vec<serde_json::Value>=match client.get(format!("https://api.github.com/repos/{repo}/releases?per_page=100&page={page}")).send().and_then(|r|r.error_for_status()).and_then(|r|r.json()) {Ok(items)=>items,Err(_)=>break};
        let count=releases.len();
        for release in releases {
            let Some(tag)=release.get("tag_name").and_then(|v|v.as_str()) else{continue};
            if newer(tag,current)&&!newer(tag,latest_tag){
                let notes=release.get("body").and_then(|v|v.as_str()).unwrap_or("").trim().to_string();
                patches.push((tag.to_string(),notes));
            }
        }
        if count<100{break}
    }
    if !patches.iter().any(|(tag,_)|tag==latest_tag){patches.push((latest_tag.into(),latest.get("body").and_then(|v|v.as_str()).unwrap_or("").trim().into()));}
    patches.sort_by(|a,b|version(&b.0).cmp(&version(&a.0)));
    patches
}
fn run() -> Result<(),String> {
    let (pid,exe,current,signal)=args()?;
    let repo=repo_from_config(&exe)?;
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).user_agent("Prospero-Updater").build().map_err(|e|e.to_string())?;
    // An hourly background check should not interrupt the user when offline.
    let release:serde_json::Value=match client.get(format!("https://api.github.com/repos/{repo}/releases/latest")).send().and_then(|r|r.error_for_status()).and_then(|r|r.json()) {
        Ok(release)=>release,
        Err(_)=>return Ok(()),
    };
    let tag=release.get("tag_name").and_then(|v|v.as_str()).ok_or("Release has no version tag")?;
    if !newer(tag,&current) {return Ok(())}
    let asset=release.get("assets").and_then(|v|v.as_array()).and_then(|assets|assets.iter().find(|a|a.get("name").and_then(|v|v.as_str()).map(|s|s.eq_ignore_ascii_case("Prospero.exe")).unwrap_or(false))).ok_or("Release has no Prospero.exe asset")?;
    let url=asset.get("browser_download_url").and_then(|v|v.as_str()).ok_or("Release asset has no download URL")?;
    let expected_size=asset.get("size").and_then(|v|v.as_u64()).ok_or("Release asset has no size")?;
    let expected_digest=asset.get("digest").and_then(|v|v.as_str()).and_then(|s|s.strip_prefix("sha256:")).filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())).map(str::to_ascii_lowercase);
    if expected_size==0 {return Err("Release asset is empty".into())}
    let patches=changes_since(&client,&repo,&current,&release);
    let prompt=UpdatePrompt{current:current.clone(),latest:tag.to_string(),patches};
    show_update(pid,exe,signal,current,url.to_string(),expected_size,expected_digest,None,client,Some(prompt))
}
fn main() {let args:Vec<String>=env::args().collect();let result=if args.get(1).map(String::as_str)==Some("--apply"){args.get(2).ok_or_else(||"Missing update settings".to_string()).and_then(|s|apply(s))}else{run()};if let Err(e)=result{error(&e)}}

#[cfg(test)]
mod tests { use super::*; #[test] fn versions() { assert!(newer("v1.2.0","1.1.9")); assert!(newer("v0.4","0.3.0")); assert!(!newer("v0.4","0.4.0")); assert!(!newer("v1.2.0","1.2.0")); assert!(!newer("bad","1.0.0")); } }
