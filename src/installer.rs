use std::{env,fs,path::{Path,PathBuf},process::Command};
use base64::Engine;
use tao::{dpi::{LogicalSize,PhysicalPosition,PhysicalSize},event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoopBuilder},window::WindowBuilder};
use tao::platform::windows::WindowExtWindows;
use wry::{Rect,WebViewBuilder};
use windows::{core::PCWSTR,Win32::{Foundation::{CloseHandle,HWND},System::Threading::{OpenProcess,WaitForSingleObject,PROCESS_SYNCHRONIZE},UI::{Shell::ShellExecuteW,WindowsAndMessaging::{MessageBoxW,MB_ICONERROR,MB_ICONQUESTION,MB_OK,MB_YESNO,IDYES,SW_SHOWNORMAL}}}};
use crate::window_placement::{self,FloatingPosition};

#[derive(Clone)]
struct Choices {folder:String,start_menu:bool,startup:bool,appdata:String}
enum InstallEvent {Browse,Install(Choices),Installed(Result<PathBuf,String>)}
fn wide(value:&str)->Vec<u16>{value.encode_utf16().chain(Some(0)).collect()}
fn alert(owner:Option<HWND>,message:&str){let title=wide("Prospero installer");let message=wide(message);unsafe{MessageBoxW(owner,PCWSTR(message.as_ptr()),PCWSTR(title.as_ptr()),MB_OK|MB_ICONERROR);}}
fn running_prospero()->Result<Vec<(u32,PathBuf)>,String>{
    let script="Get-CimInstance Win32_Process -Filter \"Name = 'Prospero.exe'\" | ForEach-Object { if ($_.ExecutablePath -and $_.CommandLine -notmatch '--fallback-helper') { [Console]::WriteLine([string]$_.ProcessId + '|' + $_.ExecutablePath) } }";
    let output=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|format!("Check running Prospero: {e}"))?;
    if !output.status.success(){return Err("Could not check whether Prospero is running".into())}
    Ok(String::from_utf8_lossy(&output.stdout).lines().filter_map(|line|{
        let (pid,path)=line.trim().split_once('|')?;
        let pid=pid.parse::<u32>().ok()?;
        let path=PathBuf::from(path);
        (pid!=std::process::id() && path.file_name().is_some_and(|name|name.eq_ignore_ascii_case("Prospero.exe"))).then_some((pid,path))
    }).collect())
}
fn close_running_prospero(owner:HWND)->Result<bool,String>{
    let running=running_prospero()?;
    if running.is_empty(){return Ok(true)}
    let title=wide("Prospero installer");
    let message=wide("Prospero is running. Close it and continue installation?\n\nThe app will exit before its files are replaced.");
    if unsafe{MessageBoxW(Some(owner),PCWSTR(message.as_ptr()),PCWSTR(title.as_ptr()),MB_YESNO|MB_ICONQUESTION)}!=IDYES{return Ok(false)}
    for (pid,exe) in running {
        let handle=unsafe{OpenProcess(PROCESS_SYNCHRONIZE,false,pid)}.map_err(|e|format!("Open running Prospero ({pid}): {e}"))?;
        let data=if exe.parent().is_some_and(|folder|folder.join(".prospero-installed").exists()){
            env::var_os("LOCALAPPDATA").map(PathBuf::from).ok_or("Missing local app data")?.join("Prospero").join("data")
        }else{exe.parent().ok_or("Missing Prospero folder")?.join("data")};
        let signal=data.join(format!(".update-exit-{pid}"));
        let result=(||->Result<(),String>{
            fs::create_dir_all(&data).map_err(|e|format!("Prepare Prospero exit request: {e}"))?;
            fs::write(&signal,b"installer").map_err(|e|format!("Request Prospero exit: {e}"))?;
            if unsafe{WaitForSingleObject(handle,15_000)}.0!=0{return Err("Prospero did not close within 15 seconds. Installation was not started.".into())}
            Ok(())
        })();
        let _=unsafe{CloseHandle(handle)};
        if result.is_err(){let _=fs::remove_file(signal);}
        result?;
    }
    Ok(true)
}
fn default_folder()->PathBuf {env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(||PathBuf::from(r"C:\Program Files")).join("Prospero")}
fn installer_position_path()->PathBuf {env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("Prospero").join("data").join("installer-window.json")}
fn browse_folder(owner:HWND)->Option<String>{
    let script="Add-Type -AssemblyName System.Windows.Forms; Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition 'using System; using System.Windows.Forms; public sealed class ProsperoDialogOwner : IWin32Window { public IntPtr Handle { get; set; } }'; $o=New-Object ProsperoDialogOwner; $o.Handle=[IntPtr]([long]$env:PROSPERO_OWNER_HWND); $d=New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description='Choose where to install Prospero'; if($d.ShowDialog($o) -eq 'OK'){$d.SelectedPath}";
    let output=Command::new("powershell.exe").args(["-STA","-NoProfile","-NonInteractive","-Command",script]).env("PROSPERO_OWNER_HWND",(owner.0 as isize).to_string()).output().ok()?;
    if !output.status.success(){return None}
    let path=String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!path.is_empty()).then_some(path)
}
fn html(folder:&Path)->String {
    let logo=base64::engine::general_purpose::STANDARD.encode(include_bytes!("logo_128.png"));
    let folder=serde_json::to_string(&folder.to_string_lossy().to_string()).unwrap();
    format!(r#"<!doctype html><html><head><meta charset="utf-8"><style>
      *{{box-sizing:border-box}}body{{margin:0;background:#10151d;color:#f7f2e9;font-family:Segoe UI,Arial,sans-serif}}.page{{padding:28px 34px}}
      .head{{display:flex;align-items:center;gap:18px;margin-bottom:21px}}img{{height:88px;width:88px;object-fit:contain}}h1{{font-size:27px;margin:0 0 5px}}.sub{{font-size:14px;color:#bbc7d2}}
      label{{display:block;font-size:13px;color:#d5dde5;margin:17px 0 8px}}.row{{display:flex;gap:8px}}input[type=text]{{flex:1;min-width:0;background:#202b38;color:white;border:1px solid #596879;border-radius:8px;padding:12px;font-size:13px}}
      button{{border:0;border-radius:8px;padding:10px 18px;cursor:pointer;font-weight:600}}#browse{{background:#394a5c;color:white}}.choice{{display:flex;align-items:center;gap:11px;margin:15px 0;color:#e6eaf0;font-size:14px}}
      input[type=checkbox]{{accent-color:#f3b65e;width:17px;height:17px}}.foot{{display:flex;justify-content:space-between;align-items:center;margin-top:28px}}.hint{{color:#9dacbc;font-size:12px;max-width:240px}}#install{{background:#f4ba68;color:#17202a;font-size:15px;padding:12px 28px}}
      </style></head><body><div class="page"><div class="head"><img src="data:image/png;base64,{logo}"><div><h1>Install Prospero</h1><div class="sub">Set it up once. Open it whenever you like.</div></div></div>
      <label for="folder">Install location</label><div class="row"><input id="folder" type="text"><button id="browse" onclick="window.ipc.postMessage('browse')">Browse</button></div>
      <label class="choice"><input id="menu" type="checkbox" checked>Add Prospero to the Start menu</label>
      <label class="choice"><input id="startup" type="checkbox">Start with Windows (after 15 seconds)</label>
      <div class="foot"><span class="hint">Installing in Program Files may ask for administrator permission.</span><button id="install" onclick="install()">Install Prospero</button></div></div>
      <script>document.getElementById('folder').value={folder};function setFolder(v){{document.getElementById('folder').value=v}}
      function install(){{const v={{folder:document.getElementById('folder').value,start_menu:document.getElementById('menu').checked,startup:document.getElementById('startup').checked}};window.ipc.postMessage('install:'+JSON.stringify(v));}}
      </script></body></html>"#)
}
fn launch_worker(choices:&Choices)->Result<(PathBuf,PathBuf),String>{
    let exe=env::current_exe().map_err(|e|e.to_string())?;
    let receipt=PathBuf::from(&choices.appdata).join(format!("prospero-install-{}.result",std::process::id()));
    let _=fs::remove_file(&receipt);
    let localappdata=env::var("LOCALAPPDATA").map_err(|e|e.to_string())?;
    let json=serde_json::json!({"folder":choices.folder,"start_menu":choices.start_menu,"startup":choices.startup,"appdata":choices.appdata,"localappdata":localappdata,"receipt":receipt}).to_string();
    let payload=base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json);
    let folder=PathBuf::from(&choices.folder);
    let program_files=env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(||PathBuf::from(r"C:\Program Files"));
    if folder.starts_with(&program_files){
        let exe=wide(&exe.to_string_lossy());let verb=wide("runas");let args=wide(&format!("--install-worker {payload}"));
        let result=unsafe{ShellExecuteW(None,PCWSTR(verb.as_ptr()),PCWSTR(exe.as_ptr()),PCWSTR(args.as_ptr()),PCWSTR::null(),SW_SHOWNORMAL)};
        if result.0 as isize<=32{return Err("Administrator permission was declined or Windows could not start installation.".into())}
    }else{
        Command::new(exe).arg("--install-worker").arg(payload).spawn().map_err(|e|e.to_string())?;
    }
    Ok((receipt,folder.join("Prospero.exe")))
}
fn make_shortcut(target:&Path,link:&Path,args:&str)->Result<(),String>{
    if let Some(parent)=link.parent(){fs::create_dir_all(parent).map_err(|e|e.to_string())?;}
    let script="$w=New-Object -ComObject WScript.Shell; $s=$w.CreateShortcut($env:PROSPERO_LINK); $s.TargetPath=$env:PROSPERO_TARGET; $s.WorkingDirectory=$env:PROSPERO_WORKDIR; $s.Arguments=$env:PROSPERO_ARGS; $s.Save()";
    let status=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-WindowStyle","Hidden","-Command",script])
        .env("PROSPERO_LINK",link).env("PROSPERO_TARGET",target).env("PROSPERO_WORKDIR",target.parent().unwrap()).env("PROSPERO_ARGS",args).status().map_err(|e|e.to_string())?;
    if !status.success(){return Err("Could not create shortcut".into())}Ok(())
}
fn worker(payload:&str)->Result<(),String>{
    let bytes=base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload).map_err(|e|e.to_string())?;
    let data:serde_json::Value=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    let folder=PathBuf::from(data["folder"].as_str().ok_or("Missing folder")?);
    if !folder.is_absolute() || folder.parent().is_none(){return Err("Choose a full installation folder path".into())}
    let source=env::current_exe().map_err(|e|e.to_string())?;
    if source.parent()==Some(folder.as_path()){return Err("Prospero is already running from this folder".into())}
    fs::create_dir_all(&folder).map_err(|e|format!("Create install folder: {e}"))?;
    let target=folder.join("Prospero.exe");
    if target.is_file(){
        let prior=fs::read(folder.join("updater.json")).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        let version=prior.as_ref().and_then(|value|value.get("version")).and_then(|value|value.as_str());
        super::versioned_backup::preserve(&target,version)?;
    }
    fs::copy(&source,&target).map_err(|e|format!("Copy Prospero: {e}"))?;
    let user_data=PathBuf::from(data["localappdata"].as_str().ok_or("Missing local app data")?).join("Prospero");
    super::copy_legacy_directory(&source.parent().unwrap().join("data"),&user_data.join("data"));
    super::copy_legacy_directory(&source.parent().unwrap().join("sounds"),&user_data.join("sounds"));
    if !super::EMBEDDED_UPDATER.is_empty(){fs::write(folder.join("updater.exe"),super::EMBEDDED_UPDATER).map_err(|e|e.to_string())?;}
    if !super::UPDATE_REPO.is_empty(){fs::write(folder.join("updater.json"),serde_json::json!({"github_repo":super::UPDATE_REPO,"version":env!("CARGO_PKG_VERSION")}).to_string()).map_err(|e|e.to_string())?;}
    fs::write(folder.join(".prospero-installed"),b"1").map_err(|e|e.to_string())?;
    let appdata=PathBuf::from(data["appdata"].as_str().ok_or("Missing user profile")?);
    if data["start_menu"].as_bool()==Some(true){make_shortcut(&target,&appdata.join(r"Microsoft\Windows\Start Menu\Programs\Prospero.lnk"),"")?;}
    if data["startup"].as_bool()==Some(true){make_shortcut(&target,&appdata.join(r"Microsoft\Windows\Start Menu\Programs\Startup\Prospero.lnk"),"--startup-delay")?;}
    Ok(())
}
pub fn handle_launch()->bool {
    let args:Vec<String>=env::args().collect();
    if args.get(1).map(String::as_str)==Some("--install-worker") {let result=args.get(2).ok_or_else(||"Missing install settings".to_string()).and_then(|p|worker(p));if let Some(payload)=args.get(2){if let Ok(bytes)=base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload){if let Ok(data)=serde_json::from_slice::<serde_json::Value>(&bytes){if let Some(receipt)=data["receipt"].as_str(){let content=match &result{Ok(())=>"ok".to_string(),Err(e)=>format!("error:{e}")};let _=fs::write(receipt,content);}}}}if let Err(e)=result{alert(None,&e)}return true}
    if args.get(1).map(String::as_str)==Some("--startup-delay") {std::thread::sleep(std::time::Duration::from_secs(15));return false}
    if args.get(1).map(String::as_str)==Some("--fallback-run") {return false}
    if cfg!(debug_assertions) && args.get(1).map(String::as_str)!=Some("--installer-preview"){return false}
    let Ok(exe)=env::current_exe() else{return false};
    if exe.with_file_name(".prospero-installed").exists() || exe.parent()==Some(default_folder().as_path()){return false}
    let event_loop=EventLoopBuilder::<InstallEvent>::with_user_event().build();
    let window=WindowBuilder::new().with_title("Install Prospero").with_inner_size(LogicalSize::new(600.0,430.0)).with_resizable(false).with_visible(false).build(&event_loop).expect("installer window");
    let owner_bounds=window_placement::prospero_bounds(None);
    let position_path=installer_position_path();let mut position=FloatingPosition::load(&position_path);
    position.place(&window,&event_loop,owner_bounds);
    let hwnd=HWND(window.hwnd() as _);
    let proxy=event_loop.create_proxy();
    let completion_proxy=event_loop.create_proxy();
    let appdata=env::var("APPDATA").unwrap_or_default();
    let page=html(&default_folder());let size=window.inner_size();
    let webview=WebViewBuilder::new().with_html(&page).with_bounds(Rect{position:PhysicalPosition::new(0,0).into(),size:PhysicalSize::new(size.width,size.height).into()})
        .with_ipc_handler(move |message|{let body=message.body();if body=="browse"{let _=proxy.send_event(InstallEvent::Browse);}else if let Some(json)=body.strip_prefix("install:"){if let Ok(value)=serde_json::from_str::<serde_json::Value>(json){let choices=Choices{folder:value["folder"].as_str().unwrap_or("").to_string(),start_menu:value["start_menu"].as_bool().unwrap_or(false),startup:value["startup"].as_bool().unwrap_or(false),appdata:appdata.clone()};let _=proxy.send_event(InstallEvent::Install(choices));}}})
        .build(&window).expect("installer webview");
    window.set_visible(true);
    event_loop.run(move |event,_,flow|{*flow=ControlFlow::Wait;match event{
        Event::UserEvent(InstallEvent::Browse)=>{if let Some(path)=browse_folder(hwnd){let script=format!("setFolder({})",serde_json::to_string(&path).unwrap());let _=webview.evaluate_script(&script);}},
        Event::UserEvent(InstallEvent::Install(choices))=>{if !Path::new(&choices.folder).is_absolute(){alert(Some(hwnd),"Choose a full installation folder path");}else if let Err(error)=close_running_prospero(hwnd){alert(Some(hwnd),&error)}else if running_prospero().is_ok_and(|running|running.is_empty()){match launch_worker(&choices){Err(e)=>alert(Some(hwnd),&e),Ok((receipt,target))=>{let proxy=completion_proxy.clone();std::thread::spawn(move||{let result=(||->Result<PathBuf,String>{for _ in 0..120{std::thread::sleep(std::time::Duration::from_millis(500));if let Ok(content)=fs::read_to_string(&receipt){let _=fs::remove_file(&receipt);return if content=="ok"{Ok(target)}else{Err(content.trim_start_matches("error:").to_string())}}}Err("Installation did not finish. Check the administrator prompt and try again.".into())})();let _=proxy.send_event(InstallEvent::Installed(result));});let _=webview.evaluate_script("document.getElementById('install').disabled=true;document.getElementById('install').textContent='Installing...'");}}}},
        Event::UserEvent(InstallEvent::Installed(Ok(target)))=>{position.save(&position_path,&window,owner_bounds);if let Err(e)=Command::new(target).spawn(){alert(Some(hwnd),&format!("Could not start Prospero: {e}"));}*flow=ControlFlow::Exit;},
        Event::UserEvent(InstallEvent::Installed(Err(e)))=>{alert(Some(hwnd),&e);let _=webview.evaluate_script("document.getElementById('install').disabled=false;document.getElementById('install').textContent='Install Prospero'");},
        Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>{position.save(&position_path,&window,owner_bounds);*flow=ControlFlow::Exit},
        _=>{}
    }});
}
