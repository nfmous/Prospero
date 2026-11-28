#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, fs, io::{Read,Write}, path::{Path, PathBuf}, thread, time::Duration};
use tao::{dpi::{LogicalSize,PhysicalPosition,PhysicalSize}, event::{Event,WindowEvent}, event_loop::{ControlFlow,EventLoopBuilder,EventLoopProxy}, window::WindowBuilder};
use wry::{Rect,WebContext,WebViewBuilder};
use tao::platform::windows::WindowExtWindows;
use base64::Engine;
use sha2::{Digest,Sha256};
use windows::{core::{w,PCWSTR}, Win32::{Foundation::{CloseHandle,HWND}, System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE}, UI::{Shell::ShellExecuteW,WindowsAndMessaging::{FindWindowW,IsWindowVisible,MessageBoxW,SetForegroundWindow,SetWindowPos,HWND_TOPMOST,SWP_NOMOVE,SWP_NOSIZE,SWP_SHOWWINDOW, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_YESNO, MB_SETFOREGROUND, MB_TOPMOST, IDYES,SW_SHOWNORMAL}}}};

fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(Some(0)).collect() }
fn message(owner:Option<HWND>, title: &str, body: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    let title=wide(title); let body=wide(body);
    unsafe { MessageBoxW(owner, PCWSTR(body.as_ptr()), PCWSTR(title.as_ptr()), flags | MB_SETFOREGROUND | MB_TOPMOST).0 }
}
fn error(text: &str) { message(None,"Prospero updater", text, MB_OK | MB_ICONERROR); }
fn version(value: &str) -> Option<Vec<u64>> {
    let value=value.trim_start_matches(['v','V']);
    let core=value.split(['-','+']).next()?;
    let parts=core.split('.').map(str::parse::<u64>).collect::<Result<Vec<_>,_>>().ok()?;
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
enum UpdateEvent { Progress(u8,String), Finished(Result<(),String>), Close }
fn report(proxy:&EventLoopProxy<UpdateEvent>,percent:u8,status:&str) {let _=proxy.send_event(UpdateEvent::Progress(percent,status.into()));}
fn file_digest(path:&Path)->Result<String,String>{
    let mut file=fs::File::open(path).map_err(|e|format!("Open {} for verification: {e}",path.display()))?;
    let mut digest=Sha256::new();
    let mut buffer=[0u8;65536];
    loop {let read=file.read(&mut buffer).map_err(|e|format!("Verify {}: {e}",path.display()))?;if read==0{break}digest.update(&buffer[..read]);}
    Ok(format!("{:x}",digest.finalize()))
}
fn install(pid:u32,exe:PathBuf,signal:PathBuf,url:String,expected_size:u64,expected_digest:Option<String>,restart_here:bool,client:reqwest::blocking::Client,proxy:EventLoopProxy<UpdateEvent>) -> Result<(),String> {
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
fn show_update(pid:u32,exe:PathBuf,signal:PathBuf,url:String,expected_size:u64,expected_digest:Option<String>,receipt:Option<PathBuf>,client:reqwest::blocking::Client) -> Result<(),String> {
    let event_loop=EventLoopBuilder::<UpdateEvent>::with_user_event().build();
    let window=WindowBuilder::new().with_title("Prospero updater").with_always_on_top(true).with_inner_size(LogicalSize::new(420.0,390.0)).with_resizable(false).build(&event_loop).map_err(|e|e.to_string())?;
    window.set_focus();
    let profile=env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("Prospero").join("UpdaterWebView2");
    fs::create_dir_all(&profile).map_err(|e|format!("Create updater browser data folder {}: {e}",profile.display()))?;
    let mut context=WebContext::new(Some(profile));
    let logo=base64::engine::general_purpose::STANDARD.encode(include_bytes!("logo_128.png"));
    let html=format!(r#"<!doctype html><html><head><meta charset="utf-8"><style>
      *{{box-sizing:border-box}}body{{margin:0;background:#10151d;color:#f6f0e5;font-family:Segoe UI,Arial,sans-serif;text-align:center;overflow:hidden}}
      .wrap{{padding:23px 30px}}img{{width:128px;height:128px;object-fit:contain}}h1{{font-size:25px;margin:8px 0 5px}}#status{{font-size:14px;color:#c7d0da;height:22px}}
      #joke{{font-size:17px;color:#f5c66d;margin:16px 0 18px;min-height:26px}}.track{{height:16px;border-radius:10px;background:#323b48;overflow:hidden;border:1px solid #53606e}}
      #bar{{height:100%;width:0%;background:linear-gradient(90deg,#f5ab4e,#f7d477);transition:width .2s}}#percent{{font-size:13px;margin-top:9px;color:#b8c3cd}}
      </style></head><body><div class="wrap"><img src="data:image/png;base64,{logo}"><h1>Updating Prospero</h1><div id="status">Getting started...</div>
      <div id="joke">Grilling cheese...</div><div class="track"><div id="bar"></div></div><div id="percent">0%</div></div><script>
      const lines=['Grilling cheese...','Putting the 1 next to the 0...','Teaching pixels to behave...','Polishing the loot goblins...','Convincing electrons to cooperate...','Making the progress bar feel important...','Rearranging the digital furniture...'];
      let i=0;setInterval(()=>{{i=(i+1)%lines.length;document.getElementById('joke').textContent=lines[i]}},1800);
      function progress(p,s){{document.getElementById('bar').style.width=p+'%';document.getElementById('percent').textContent=p+'%';document.getElementById('status').textContent=s;}}
      </script></body></html>"#);
    let size=window.inner_size();
    let webview=WebViewBuilder::new_with_web_context(&mut context).with_html(&html).with_bounds(Rect{position:PhysicalPosition::new(0,0).into(),size:PhysicalSize::new(size.width,size.height).into()}).build(&window).map_err(|e|e.to_string())?;
    let hwnd=HWND(window.hwnd() as _);
    unsafe{let _=SetWindowPos(hwnd,Some(HWND_TOPMOST),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_SHOWWINDOW);let _=SetForegroundWindow(hwnd);}
    let proxy=event_loop.create_proxy();
    let close_proxy=event_loop.create_proxy();
    thread::spawn(move || {
        let result=install(pid,exe,signal,url,expected_size,expected_digest,receipt.is_none(),client,proxy.clone());
        let result=if let Some(path)=receipt {
            let status=match &result {Ok(())=>"ok".to_string(),Err(error)=>format!("error:{error}")};
            match fs::write(&path,status) {Ok(())=>result,Err(error)=>Err(format!("Update finished, but could not notify the restart launcher: {error}"))}
        }else{result};
        let _=proxy.send_event(UpdateEvent::Finished(result));
    });
    event_loop.run(move |event,_,flow| { let _=&context; *flow=ControlFlow::Wait;match event {
        Event::UserEvent(UpdateEvent::Progress(p,s))=>{let script=format!("progress({p},{})",serde_json::to_string(&s).unwrap());let _=webview.evaluate_script(&script);},
        Event::UserEvent(UpdateEvent::Finished(Ok(())))=>{let _=webview.evaluate_script("progress(100,'Prospero is ready!')");let proxy=close_proxy.clone();thread::spawn(move || {thread::sleep(Duration::from_secs(3));let _=proxy.send_event(UpdateEvent::Close);});},
        Event::UserEvent(UpdateEvent::Finished(Err(e)))=>{window.set_visible(false);error(&e);*flow=ControlFlow::Exit;},
        Event::UserEvent(UpdateEvent::Close)|Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>*flow=ControlFlow::Exit,
        _=>{}
    }});
}
fn elevate_update(pid:u32,exe:&Path,signal:&Path,url:&str,size:u64,digest:Option<&str>,receipt:&Path)->Result<(),String>{
    let payload=serde_json::json!({"pid":pid,"exe":exe,"signal":signal,"url":url,"size":size,"digest":digest,"receipt":receipt}).to_string();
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
    let url=value["url"].as_str().ok_or("Missing download URL")?.to_string();
    let size=value["size"].as_u64().filter(|v|*v>0).ok_or("Invalid download size")?;
    let digest=value["digest"].as_str().filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())).map(str::to_ascii_lowercase);
    let receipt=PathBuf::from(value["receipt"].as_str().ok_or("Missing restart receipt")?);
    if !exe.is_absolute() || !signal.is_absolute() || !receipt.is_absolute() || !exe.is_file() || !exe.file_name().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("Prospero.exe")).unwrap_or(false){return Err("Invalid update paths".into())}
    if !url.starts_with("https://github.com/"){return Err("Invalid release download URL".into())}
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).user_agent("Prospero-Updater").build().map_err(|e|e.to_string())?;
    let result=show_update(pid,exe,signal,url,size,digest,Some(receipt.clone()),client);
    if let Err(error)=&result {let _=fs::write(receipt,format!("error:{error}"));}
    result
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
    let owner=unsafe{FindWindowW(None,w!("Prospero"))}.ok().filter(|hwnd|unsafe{IsWindowVisible(*hwnd)}.as_bool());
    if message(owner,"Prospero update",&format!("Prospero {tag} is available. You have {current}.\n\nInstall it now?"),MB_YESNO|MB_ICONQUESTION)!=IDYES.0 {return Ok(())}
    let program_files=env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(||PathBuf::from(r"C:\Program Files"));
    if exe.starts_with(program_files){
        let receipt=signal.with_file_name(format!(".update-restart-{pid}"));
        let _=fs::remove_file(&receipt);
        elevate_update(pid,&exe,&signal,url,expected_size,expected_digest.as_deref(),&receipt)?;
        for _ in 0..2100 {
            if let Ok(status)=fs::read_to_string(&receipt){
                let _=fs::remove_file(&receipt);
                if status=="ok" {restart_prospero(&exe)?;}
                return Ok(())
            }
            thread::sleep(Duration::from_millis(200));
        }
        Err("Update did not report completion; restart Prospero manually if it was installed".into())
    }else{show_update(pid,exe,signal,url.to_string(),expected_size,expected_digest,None,client)}
}
fn main() {let args:Vec<String>=env::args().collect();let result=if args.get(1).map(String::as_str)==Some("--apply"){args.get(2).ok_or_else(||"Missing update settings".to_string()).and_then(|s|apply(s))}else{run()};if let Err(e)=result{error(&e)}}

#[cfg(test)]
mod tests { use super::*; #[test] fn versions() { assert!(newer("v1.2.0","1.1.9")); assert!(!newer("v1.2.0","1.2.0")); assert!(!newer("bad","1.0.0")); } }
