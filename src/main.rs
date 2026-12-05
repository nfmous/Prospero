#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, fs, path::{Path,PathBuf}, sync::{Mutex,OnceLock}, time::{SystemTime, UNIX_EPOCH}};
use std::time::{Duration, Instant};
use std::collections::{BTreeSet,VecDeque};
use std::collections::HashMap;
use base64::Engine;
use tao::{dpi::{LogicalSize, PhysicalPosition, PhysicalSize}, event::{ElementState, Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy}, keyboard::KeyCode, window::{Icon,ResizeDirection,Window, WindowBuilder}};
use wry::{Rect, WebContext, WebView, WebViewBuilder};
use wry::WebViewExtWindows;
use windows::core::Interface;
use webview2_com::{TrySuspendCompletedHandler,Microsoft::Web::WebView2::Win32::{ICoreWebView2_3,ICoreWebView2_8,ICoreWebView2_19,COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL}};
use tao::platform::windows::WindowExtWindows;
use windows::{core::{w,PCWSTR}, Win32::{Foundation::{GetLastError,ERROR_ALREADY_EXISTS,HWND,LPARAM,LRESULT,POINT,WPARAM}, System::Threading::CreateMutexW, UI::{Shell::{DefSubclassProc,RemoveWindowSubclass,SetWindowSubclass,SetCurrentProcessExplicitAppUserModelID,ShellExecuteW,Shell_NotifyIconW,NOTIFYICONDATAW,NIF_ICON,NIF_MESSAGE,NIF_TIP,NIM_ADD,NIM_DELETE},WindowsAndMessaging::{AppendMenuW,CreateIconFromResourceEx,CreatePopupMenu,DestroyIcon,DestroyMenu,FindWindowW,GetCursorPos,SetForegroundWindow,ShowWindow,TrackPopupMenu,HICON,LR_DEFAULTCOLOR,MF_SEPARATOR,MF_STRING,TPM_RETURNCMD,TPM_RIGHTBUTTON,SW_RESTORE,SW_SHOWNORMAL,WM_APP,WM_LBUTTONUP,WM_LBUTTONDBLCLK,WM_RBUTTONUP}}}};

const TRADE_URL: &str = "https://www.pathofexile.com/trade/search";
const TRADE2_URL: &str = "https://www.pathofexile.com/trade2/search";
include!(concat!(env!("OUT_DIR"), "/embedded_sounds.rs"));
const EMBEDDED_UPDATER:&[u8]=include_bytes!(concat!(env!("OUT_DIR"),"/updater_payload.exe"));
const UPDATE_REPO:&str=match option_env!("PROSPERO_GITHUB_REPO"){Some(repo)=>repo,None=>""};
mod installer;
mod shopping;
mod shopping_tree;
mod shopping_report;
mod hotkey;
mod recovery;
mod trade_toast;
mod trade_regex;
mod clipboard;
#[cfg(debug_assertions)] mod price_check;
#[cfg(debug_assertions)] mod price_window;
mod toast_settings;
mod settings_window;
mod window_state;
mod window_placement;
mod versioned_backup;
mod trade_protocol;
mod fetch_budget;
mod fetch_gate;
#[cfg(debug_assertions)] mod dev_trace;
#[cfg(debug_assertions)] mod dev_diagnostics;

#[derive(Clone, Debug)]
enum Command { #[cfg(debug_assertions)] PriceHotkey(bool), #[cfg(debug_assertions)] PriceClipboard, #[cfg(debug_assertions)] PriceCopied(Result<String,String>,bool), #[cfg(debug_assertions)] PriceAction(String), #[cfg(debug_assertions)] PriceResult(u64,Result<serde_json::Value,String>), ImportPob(String,String,String), ImportBetterTrading(String,String), ShoppingImported(Result<(String,Vec<serde_json::Value>),String>,Option<String>), ShoppingAction(String), ShoppingReport(String), ShoppingReportDone(u64,usize,Result<(),String>), GeneralReport(String), GeneralReportDone(Result<(),String>), ReportConsent(bool), ShellPopup(bool), ShoppingDialog(bool), ShoppingLeague(String,Result<String,String>), RefreshShopping, ShoppingRefreshed(Vec<serde_json::Value>,usize), SignInUrl(usize,String), SwitchGame(String), DefaultGame(String), StartupLoadout(Option<u64>), StartupAction(String), StartupRestore(bool), SetHotkey(String), SetDeepSearchPages(u8), HotkeyTravel, HotkeySeller, HotkeyRefresh, RefreshSearch(usize), TradeStatus(usize,String), RegexReady(usize,String,Result<trade_regex::Generated,String>), Teleported(usize,String), ExtensionInvite(String), ExternalLinks, FetchQueue(usize,u64), FetchFinished(usize,u64,Vec<(String,String)>), FetchRetry(usize,u64), ShellReady, TrayOpen, TrayHide, TrayExit, WindowDrag, WindowResize(ResizeDirection), WindowMinimize, WindowMaximize, WindowClose, CloseBehavior(bool), AlwaysOnTop(bool), ShortcutKey(u8), #[cfg(debug_assertions)] Trace(usize,String), TradeReady(usize), ControlHeld(bool), SidebarWidth(u32,bool), SidebarCollapse(bool), SessionZoom(usize,Option<f64>), DefaultZoom(f64), ZoomStep(usize,i32), Add, AddUrl(String), Toggle(usize), Focus(usize), Travel(usize), TravelSeller(usize), Navigate(usize,String), Restore, Close(usize), CloseQueued(usize), CloseAll, Reload(usize), Title(usize, String), Rename(usize,String), Icon(usize, String), Url(usize, String), League(usize, String), Live(usize, bool), Lowest(usize,String), Ping(usize, String), Ack(usize), Menu(usize), Color(usize, String), Sound(usize, String), Preview(usize, String), Favorite(String), SoundDisabled(usize, bool), PulseDisabled(usize, bool), PulseLength(usize, String), NotificationMode(Option<usize>,String), NotificationCooldown(Option<usize>,u64), Threshold(usize,String), AutoTravel(usize,bool), Retention(u64), SessionSetting(String,bool), SaveLoadout(String), LoadLoadout(u64,bool), DeleteLoadout(u64), Rates(Result<RateSnapshot,String>), OpenSettings, SettingsAction(String), SettingsExtension, ToastSettings(toast_settings::ToastSettings), ToastSoundPreview(String) }

struct Session { id: usize, title: String, custom_title:bool, url:String, retained_live:bool, icon: Option<String>, league: Option<String>, live: bool, pinging: bool, pulse_started:Option<Instant>, latest_price: Option<String>, lowest_price: Option<String>, lowest_by_currency: HashMap<String,(f64,String)>, color: String, sound: String, sound_disabled: bool, pulse_disabled: bool, pulse_length: Option<Duration>, pulse_deadline: Option<Instant>, last_ping:Option<Instant>, last_notification:Option<Instant>, unread:u32, notification_mode:Option<String>, notification_cooldown:Option<u64>, threshold:Option<String>, auto_travel:bool, last_auto_row:Option<String>, last_auto_at:Option<Instant>, travel_limit:Option<(f64,String)>, travel_seller:bool, zoom_override:Option<f64>, visible_state:Option<bool>, ready:bool, travel_pending:bool, view: WebView }

struct PendingSession {queue_id:usize,url:String,title:Option<String>,retained_live:bool,saved:Option<serde_json::Value>,focus:bool}

#[derive(Clone, Debug)]
struct RateSnapshot { hour: u64, default_league: String, by_league: HashMap<String,HashMap<String,f64>> }

struct App { sign_in_url:Option<(usize,String)>, active_game:String, default_game:String, startup_loadout:Option<u64>, startup_action:String, startup_prompt_pending:bool, travel_hotkey:String, deep_search_pages:u8, copy_trade_regex:bool, last_travel_seller:Option<String>, hotkey_error:Option<String>, inactive_state:serde_json::Value, fetch_budget:fetch_budget::FetchBudget, window: Window, shell: WebView, context: WebContext, sessions: Vec<Session>, pending_sessions:VecDeque<PendingSession>, session_starts:VecDeque<Instant>, loadouts:Vec<serde_json::Value>, shopping:Vec<serde_json::Value>, shopping_folders:Vec<serde_json::Value>, shopping_dialog_open:bool, shell_popup_open:bool, report_consent:Option<bool>, pending_report:Option<(u64,usize)>, pending_general_report:Option<String>, favorites: BTreeSet<String>, used_sounds:BTreeSet<String>, expanded: Option<usize>, next_id: usize, next_queue_id:usize, creation_count:usize, sidebar_width:u32, sidebar_collapsed:bool, default_zoom:f64, proxy: EventLoopProxy<Command>, #[cfg(debug_assertions)] trace_sender:Option<std::sync::mpsc::Sender<String>>, rates: Option<RateSnapshot>, retention_hours:u64, keep_sessions:bool, restart_live:bool, only_live:bool, teleport_anyway:bool, close_to_tray:bool, always_on_top:bool, gate_open:bool, gate_step:usize, gate_started:Option<Instant>, notification_mode:String, notification_cooldown:u64, toast_settings:toast_settings::ToastSettings, restoring:bool, tray_hidden:bool, next_rate_refresh: Instant, rate_fetching: bool }

const ZOOM_STEPS:[f64;11]=[0.5,0.67,0.75,0.8,0.9,1.0,1.1,1.25,1.5,1.75,2.0];
fn valid_zoom(value:f64)->bool {value.is_finite()&&value>=0.5&&value<=2.0}

const COLORS:[&str;9]=["#41b96c","#4a90e2","#f05252","#f28c45","#e8c84b","#f27baa","#e8ecf2","#d75fe7","#8c6be5"];
const STARTER_SOUNDS:[&str;8]=["Dream_15.wav","Droplet_18.wav","Glass_14.wav","Glass_31.wav","Glass_38.wav","Marimba_06.wav","Marimba_22.wav","Marimba_38.wav"];

fn default_color(index:usize) -> &'static str {COLORS[index%COLORS.len()]}

fn default_sound(index:usize,available:&[String],used:&BTreeSet<String>,active:&BTreeSet<String>) -> String {
    if let Some(name)=STARTER_SOUNDS.get(index).filter(|name|available.iter().any(|file|file==**name)) {return (*name).into();}
    let candidates:Vec<_>=available.iter().filter(|name|!used.contains(*name)&&!STARTER_SOUNDS.contains(&name.as_str())).collect();
    let candidates=if candidates.is_empty(){available.iter().filter(|name|!active.contains(*name)).collect::<Vec<_>>()}else{candidates};
    if candidates.is_empty(){return available.first().cloned().unwrap_or_else(||"soft.wav".into());}
    let seed=SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_nanos()).unwrap_or(0);
    candidates[(seed as usize)%candidates.len()].clone()
}

fn rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect { position: PhysicalPosition::new(x, y).into(), size: PhysicalSize::new(w, h).into() }
}
const TITLEBAR_HEIGHT:i32=72;

fn app_dir()->PathBuf {env::current_exe().expect("Prospero executable path").parent().expect("Prospero executable directory").to_path_buf()}
fn ensure_updater() {
    if EMBEDDED_UPDATER.is_empty(){return}
    let path=app_dir().join("updater.exe");
    if fs::read(&path).ok().as_deref()!=Some(EMBEDDED_UPDATER) && fs::write(&path,EMBEDDED_UPDATER).is_err(){
        // The previous updater can still be closing when an updated Prospero restarts.
        std::thread::spawn(move || {for _ in 0..10 {std::thread::sleep(Duration::from_secs(2));if fs::write(&path,EMBEDDED_UPDATER).is_ok(){break}}});
    }
    if !UPDATE_REPO.is_empty(){let config=app_dir().join("updater.json");let content=serde_json::json!({"github_repo":UPDATE_REPO,"version":env!("CARGO_PKG_VERSION")}).to_string();let _=fs::write(config,content);}
}
fn user_storage()->Option<PathBuf>{if let Some(path)=env::var_os("PROSPERO_FALLBACK_STORAGE"){return Some(PathBuf::from(path))}if app_dir().join(".prospero-installed").exists(){env::var_os("LOCALAPPDATA").map(|base|PathBuf::from(base).join("Prospero"))}else{None}}
fn data_dir()->PathBuf {user_storage().map(|base|base.join("data")).unwrap_or_else(||app_dir().join("data"))}
fn profile_dir()->PathBuf {data_dir().join("WebView2")}
fn exchange_dir()->PathBuf {data_dir().join("Exchange")}

fn copy_legacy_directory(source:&std::path::Path,target:&std::path::Path) {
    let Ok(entries)=fs::read_dir(source) else{return};
    if fs::create_dir_all(target).is_err(){return}
    for entry in entries.flatten(){
        let Ok(kind)=entry.file_type() else{continue};
        if kind.is_symlink(){continue}
        let destination=target.join(entry.file_name());
        if kind.is_dir(){copy_legacy_directory(&entry.path(),&destination)}
        else if kind.is_file()&&!destination.exists(){let _=fs::copy(entry.path(),destination);}
    }
}

fn prepare_portable_storage() {
    let data=data_dir();let sounds=sounds_dir();
    fs::create_dir_all(&data).expect("Create Prospero data folder beside the executable");
    fs::create_dir_all(&sounds).expect("Create Prospero sounds folder beside the executable");
    if user_storage().is_some(){copy_legacy_directory(&app_dir().join("data"),&data);copy_legacy_directory(&app_dir().join("sounds"),&sounds);}
    let marker=data.join(".legacy-imported");
    if !marker.exists(){
        if !cfg!(debug_assertions){
            if let Some(base)=env::var_os("LOCALAPPDATA"){
                let legacy=PathBuf::from(base).join("Prospero");
                copy_legacy_directory(&legacy.join("Exchange"),&exchange_dir());
                copy_legacy_directory(&legacy.join("WebView2"),&profile_dir());
                for name in ["sessions.json","loadouts.json","shopping.json","shopping-folders.json","favorites.json"]{let source=legacy.join(name);let destination=data.join(name);if source.is_file()&&!destination.exists(){let _=fs::copy(source,destination);}}
            }
            let old=PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            copy_legacy_directory(&old.join(".prospero-profile"),&profile_dir());
            copy_legacy_directory(&old.join("Exchange"),&exchange_dir());
            for name in ["sessions.json","loadouts.json","shopping.json","shopping-folders.json"]{let source=old.join(name);let destination=data.join(name);if source.is_file()&&!destination.exists(){let _=fs::copy(source,destination);}}
            let old_favorites=old.join("sounds").join("favorites.json");let destination=data.join("favorites.json");if old_favorites.is_file()&&!destination.exists(){let _=fs::copy(old_favorites,destination);}
        }
        let _=fs::write(marker,b"1");
    }
    for &(name,bytes) in EMBEDDED_SOUNDS {let path=sounds.join(name);if !path.exists(){if let Err(error)=fs::write(path,bytes){eprintln!("Could not extract sound {name}: {error}");}}}
}

fn retention_path() -> PathBuf { exchange_dir().join("retention.json") }
fn last_rate_fetch_path() -> PathBuf { exchange_dir().join("last_attempt.json") }
fn unix_now() -> u64 {SystemTime::now().duration_since(UNIX_EPOCH).map(|time|time.as_secs()).unwrap_or(0)}
fn load_last_rate_fetch() -> Option<u64> {fs::read(last_rate_fetch_path()).ok().and_then(|bytes|serde_json::from_slice::<u64>(&bytes).ok())}
fn save_last_rate_fetch(time:u64) {if fs::create_dir_all(exchange_dir()).is_ok(){let _=fs::write(last_rate_fetch_path(),time.to_string());}}
fn rate_wait_seconds(now:u64,last:Option<u64>)->u64 {last.map(|time|3600u64.saturating_sub(now.saturating_sub(time))).unwrap_or(0)}

fn load_retention() -> u64 {
    fs::read(retention_path()).ok().and_then(|v|serde_json::from_slice::<u64>(&v).ok())
        .filter(|v|matches!(v,0|1|24|168|720)).unwrap_or(24)
}

fn snapshot_path(hour:u64) -> PathBuf { exchange_dir().join(format!("{hour}.json")) }

fn prune_snapshots(hours:u64) -> (usize,u64) {
    let now=SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs()).unwrap_or(0);
    let cutoff=now.saturating_sub(hours*3600);
    let mut count=0;let mut bytes=0;
    if let Ok(entries)=fs::read_dir(exchange_dir()) {for entry in entries.flatten(){
        let path=entry.path();
        let Some(hour)=path.file_stem().and_then(|v|v.to_str()).and_then(|v|v.parse::<u64>().ok()) else {continue};
        if path.extension().and_then(|v|v.to_str())!=Some("json") {continue;}
        if hours==0 || hour<cutoff {let _=fs::remove_file(path);continue;}
        if let Ok(metadata)=entry.metadata(){count+=1;bytes+=metadata.len();}
    }}
    (count,bytes)
}

fn save_snapshot(snapshot:&RateSnapshot) {
    if fs::create_dir_all(exchange_dir()).is_err(){return;}
    let value=serde_json::json!({"hour":snapshot.hour,"default_league":snapshot.default_league,"by_league":snapshot.by_league});
    if let Ok(bytes)=serde_json::to_vec(&value){let _=fs::write(snapshot_path(snapshot.hour),bytes);}
}

fn load_latest_snapshot() -> Option<RateSnapshot> {
    let mut hours:Vec<u64>=fs::read_dir(exchange_dir()).ok()?.flatten().filter_map(|e|e.path().file_stem()?.to_str()?.parse::<u64>().ok()).collect();
    hours.sort_unstable();
    for hour in hours.into_iter().rev(){
        let Ok(bytes)=fs::read(snapshot_path(hour)) else {continue};
        let Ok(value)=serde_json::from_slice::<serde_json::Value>(&bytes) else {continue};
        let (Some(default_league),Some(rates))=(value.get("default_league").and_then(|v|v.as_str()),value.get("by_league")) else {continue};
        if let Ok(by_league)=serde_json::from_value::<HashMap<String,HashMap<String,f64>>>(rates.clone()){
            return Some(RateSnapshot{hour,default_league:default_league.into(),by_league});
        }
    }
    None
}

fn sessions_path() -> PathBuf { data_dir().join("sessions.json") }
fn load_always_on_top()->bool {fs::read(sessions_path()).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok()).and_then(|data|data.get("always_on_top").and_then(|value|value.as_bool())).unwrap_or(false)}
fn load_close_to_tray()->bool {fs::read(sessions_path()).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok()).and_then(|data|data.get("close_to_tray").and_then(|value|value.as_bool())).unwrap_or(true)}
fn load_gate()->bool {fs::read(sessions_path()).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok()).and_then(|data|data.get("k1").and_then(|value|value.as_bool())).unwrap_or(false)}
fn advance_gate(step:&mut usize,started:&mut Option<Instant>,key:u8,now:Instant)->bool {
    if started.is_some_and(|first|now.duration_since(first)>Duration::from_secs(5)){*step=0;*started=None;}
    const SEQUENCE:[u8;7]=[1,1,1,1,2,2,2];
    if key==SEQUENCE[*step]{if *step==0{*started=Some(now)}*step+=1;}
    else{*step=usize::from(key==SEQUENCE[0]);*started=if *step==1{Some(now)}else{None};}
    if *step==SEQUENCE.len(){*step=0;*started=None;true}else{false}
}

fn valid_notification_mode(value:&str)->bool {matches!(value,"sound-flash"|"flash"|"sound")}
fn valid_notification_cooldown(value:u64)->bool {matches!(value,0|5|10|15|30|60|120|300)}
fn load_notification_settings()->(String,u64) {
    let data=fs::read(sessions_path()).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let mode=data.as_ref().and_then(|v|v.get("notification_mode")).and_then(|v|v.as_str()).filter(|v|valid_notification_mode(v)).unwrap_or("sound-flash").to_string();
    let cooldown=data.as_ref().and_then(|v|v.get("notification_cooldown")).and_then(|v|v.as_u64()).filter(|v|valid_notification_cooldown(*v)).unwrap_or(15);
    (mode,cooldown)
}
fn shopping_path()->PathBuf {data_dir().join("shopping.json")}
fn shopping_folders_path()->PathBuf {data_dir().join("shopping-folders.json")}
fn load_shopping_folders()->Vec<serde_json::Value>{
    fs::read(shopping_folders_path()).ok().filter(|bytes|bytes.len()<200_000)
        .and_then(|bytes|serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).ok()).unwrap_or_default()
        .into_iter().take(300).filter(|folder|folder["id"].as_u64().is_some()&&matches!(folder["game"].as_str(),Some("poe1"|"poe2"))&&folder["name"].as_str().is_some_and(|name|!name.is_empty()&&name.chars().count()<=80)).collect()
}
fn report_consent_path()->PathBuf {data_dir().join("modifier-report-consent.json")}
fn load_report_consent()->Option<bool>{fs::read(report_consent_path()).ok().and_then(|bytes|serde_json::from_slice(&bytes).ok())}
fn save_report_consent(allowed:bool){let path=report_consent_path();if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}let _=fs::write(path,if allowed{b"true".as_slice()}else{b"false".as_slice()});}
fn load_shopping()->Vec<serde_json::Value>{
    fs::read(shopping_path()).ok().filter(|bytes|bytes.len()<2_000_000)
        .and_then(|bytes|serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).ok()).unwrap_or_default()
        .into_iter().take(300).filter(|item|item.get("id").and_then(|v|v.as_u64()).is_some() && item.get("url").and_then(|v|v.as_str()).is_some_and(valid_trade_url)).map(|mut item|{shopping::normalize_item_mods(&mut item);item}).collect()
}
fn loadouts_path() -> PathBuf { data_dir().join("loadouts.json") }
fn load_loadouts() -> Vec<serde_json::Value> {
    fs::read(loadouts_path()).ok().filter(|bytes|bytes.len()<2_000_000).and_then(|bytes|serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).ok()).unwrap_or_default().into_iter().take(100).filter(|item|loadout_id(item).is_some()&&item.get("entries").and_then(|v|v.as_array()).is_some()).collect()
}
fn loadout_id(item:&serde_json::Value)->Option<u64>{item.get("id").and_then(|v|v.as_u64().or_else(||v.as_str()?.parse().ok()))}

fn valid_trade_url(url:&str) -> bool {
    url.len()<=2048 && (url==TRADE_URL || url==TRADE2_URL || url.starts_with("https://www.pathofexile.com/trade/") || url.starts_with("https://www.pathofexile.com/trade2/"))
}

fn trade_game_path(path:&str)->Option<&'static str>{
    if path.starts_with("/trade2/search/") && path.len()>"/trade2/search/".len(){Some("poe2")}
    else if path.starts_with("/trade/search/") && path.len()>"/trade/search/".len(){Some("poe1")}
    else{None}
}
fn trade_game_url(url:&str)->Option<&'static str>{trade_game_path(reqwest::Url::parse(url).ok()?.path())}

fn external_trade_url(input:&str)->Option<String>{
    let url=reqwest::Url::parse(input).ok()?;
    if url.scheme()!="https" || url.host_str()!=Some("www.pathofexile.com") || url.port().is_some() || !url.username().is_empty() || url.password().is_some() {return None}
    let path=url.path();
    if trade_game_path(path).is_none() || input.len()>4096 {return None}
    Some(url.to_string())
}

fn external_link_dir()->PathBuf {data_dir().join("ExternalLinks")}
fn protocol_trade_url(input:&str)->Option<String>{
    let url=reqwest::Url::parse(input).ok()?;
    if url.scheme()!="poetrade" || url.host_str()!=Some("open") || url.port().is_some() || url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() || !matches!(url.path(),""|"/"){return None}
    let mut pairs=url.query_pairs();
    let (name,trade)=pairs.next()?;
    if name!="url" || pairs.next().is_some(){return None}
    external_trade_url(&trade)
}
fn queue_external_link(url:&str)->std::io::Result<()>{
    let folder=external_link_dir();fs::create_dir_all(&folder)?;
    let name=format!("{}-{}.json",unix_now(),std::process::id());
    fs::write(folder.join(name),serde_json::to_vec(url).map_err(std::io::Error::other)?)
}
fn extension_invite_path()->PathBuf {data_dir().join("extension-invite-dismissed")}
fn open_setup_page(browser:&str){
    let url=match browser {"chromium"=>"https://github.com/nfmous/Prospero_Chrome/blob/main/INSTALL_CHROME.md","firefox"=>"https://github.com/nfmous/Prospero_Firefox#install-for-development",_=>return};
    let wide:Vec<u16>=url.encode_utf16().chain(Some(0)).collect();
    unsafe {let _=ShellExecuteW(None,w!("open"),PCWSTR(wide.as_ptr()),PCWSTR::null(),PCWSTR::null(),SW_SHOWNORMAL);}
}

fn normalize_address(input:&str) -> Option<String> {
    let input=input.trim();
    if input.is_empty()||input.len()>4096{return None;}
    let candidate=if input.contains("://"){input.to_string()}else{format!("https://{input}")};
    let url=reqwest::Url::parse(&candidate).ok()?;
    if !matches!(url.scheme(),"http"|"https")||url.host_str().is_none()||!url.username().is_empty()||url.password().is_some(){return None;}
    Some(url.to_string())
}

fn valid_session_url(url:&str) -> bool { normalize_address(url).is_some_and(|normalized|normalized==url) }

fn paused_url(url:&str) -> String {
    let (path,query)=url.split_once('?').map(|(a,b)|(a,format!("?{b}"))).unwrap_or((url,String::new()));
    format!("{}{}",path.strip_suffix("/live/").or_else(||path.strip_suffix("/live")).unwrap_or(path),query)
}

fn live_url(url:&str) -> String {
    let (path,query)=url.split_once('?').map(|(a,b)|(a,format!("?{b}"))).unwrap_or((url,String::new()));
    if path.ends_with("/live") {url.into()}else{format!("{}/live{query}",path.trim_end_matches('/'))}
}

fn load_session_state() -> (bool,bool,bool,bool,u32,f64,Option<usize>,usize,BTreeSet<String>,Vec<(String,String,bool,serde_json::Value)>) {
    let Ok(bytes)=fs::read(sessions_path()) else {return (true,false,false,true,320,1.0,None,0,BTreeSet::new(),Vec::new())};
    let Ok(data)=serde_json::from_slice::<serde_json::Value>(&bytes) else {return (true,false,false,true,320,1.0,None,0,BTreeSet::new(),Vec::new())};
    let keep=data.get("enabled").and_then(|v|v.as_bool()).unwrap_or(true);
    let restart=data.get("restart_live").and_then(|v|v.as_bool()).unwrap_or(false);
    let only_live=data.get("only_live").and_then(|v|v.as_bool()).unwrap_or(false);
    let teleport_anyway=data.get("teleport_anyway").and_then(|v|v.as_bool()).unwrap_or(true);
    let sidebar_width=data.get("sidebar_width").and_then(|v|v.as_u64()).filter(|v|*v>=160&&*v<=900).map(|v|v as u32).unwrap_or(320);
    let default_zoom=data.get("default_zoom").and_then(|v|v.as_f64()).filter(|v|valid_zoom(*v)).unwrap_or(1.0);
    let entries:Vec<_>=data.get("sessions").and_then(|v|v.as_array()).into_iter().flatten().take(32).filter_map(|entry|{
        let url=entry.get("url")?.as_str()?;
        if !valid_session_url(url){return None;}
        let title=entry.get("title").and_then(|v|v.as_str()).unwrap_or("Trade");
        let live=entry.get("live").and_then(|v|v.as_bool()).unwrap_or(false);
        Some((url.to_string(),title.chars().take(100).collect(),live,entry.clone()))
    }).collect();
    let focused=data.get("focused").and_then(|v|v.as_u64()).map(|v|v as usize);
    let creation_count=data.get("creation_count").and_then(|v|v.as_u64()).map(|v|v as usize).unwrap_or(entries.len());
    let used_sounds=data.get("used_sounds").and_then(|v|v.as_array()).into_iter().flatten().filter_map(|v|v.as_str()).filter(|v|v.len()<=255).map(str::to_string).collect();
    (keep,restart,only_live,teleport_anyway,sidebar_width,default_zoom,focused,creation_count,used_sounds,entries)
}

fn sounds_dir() -> PathBuf {user_storage().map(|base|base.join("sounds")).unwrap_or_else(||app_dir().join("sounds"))}

fn available_sounds() -> Vec<String> {
    let mut names:Vec<_>=fs::read_dir(sounds_dir()).into_iter().flatten().flatten()
        .filter_map(|entry|entry.file_name().into_string().ok())
        .filter(|name|["wav","mp3","ogg"].iter().any(|ext|name.to_ascii_lowercase().ends_with(&format!(".{ext}"))))
        .collect();
    names.sort();
    names
}

struct CachedSound { modified:Option<SystemTime>, len:u64, encoded:String, mime:&'static str }
#[derive(Default)]
struct SoundCache { entries:HashMap<PathBuf,CachedSound>, order:VecDeque<PathBuf> }
fn sound_data(name:&str)->Option<(String,&'static str)> {
    if Path::new(name).file_name().and_then(|file|file.to_str())!=Some(name){return None}
    let mime=match Path::new(name).extension()?.to_str()?.to_ascii_lowercase().as_str(){"mp3"=>"audio/mpeg","ogg"=>"audio/ogg","wav"=>"audio/wav",_=>return None};
    let path=sounds_dir().join(name);
    let metadata=fs::metadata(&path).ok()?;
    if !metadata.is_file()||metadata.len()>8_000_000{return None}
    let modified=metadata.modified().ok();
    static CACHE:OnceLock<Mutex<SoundCache>>=OnceLock::new();
    let cache=CACHE.get_or_init(||Mutex::new(SoundCache::default()));
    if let Ok(mut cache)=cache.lock(){
        if let Some(found)=cache.entries.get(&path).filter(|found|found.len==metadata.len()&&found.modified==modified){
            let result=(found.encoded.clone(),found.mime);
            cache.order.retain(|key|key!=&path);cache.order.push_back(path);
            return Some(result)
        }
    }
    let bytes=fs::read(&path).ok()?;
    if bytes.len() as u64!=metadata.len(){return None}
    let encoded=base64::engine::general_purpose::STANDARD.encode(bytes);
    if let Ok(mut cache)=cache.lock(){
        cache.order.retain(|key|key!=&path);
        while cache.order.len()>=8 {if let Some(old)=cache.order.pop_front(){cache.entries.remove(&old);}}
        cache.order.push_back(path.clone());
        cache.entries.insert(path,CachedSound{modified,len:metadata.len(),encoded:encoded.clone(),mime});
    }
    Some((encoded,mime))
}

fn favorites_path() -> PathBuf { data_dir().join("favorites.json") }

fn load_favorites() -> BTreeSet<String> {
    fs::read(favorites_path()).ok().and_then(|bytes|serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn parse_pulse_length(value: &str) -> Option<Option<Duration>> {
    match value {
        "until"=>Some(None),"15s"=>Some(Some(Duration::from_secs(15))),"30s"=>Some(Some(Duration::from_secs(30))),
        "1m"=>Some(Some(Duration::from_secs(60))),"5m"=>Some(Some(Duration::from_secs(300))),
        "15m"=>Some(Some(Duration::from_secs(900))),"1h"=>Some(Some(Duration::from_secs(3600))),_=>None,
    }
}

fn pulse_length_code(length: Option<Duration>) -> &'static str {
    match length.map(|d|d.as_secs()) {None=>"until",Some(15)=>"15s",Some(30)=>"30s",Some(60)=>"1m",Some(300)=>"5m",Some(900)=>"15m",Some(3600)=>"1h",_=>"until"}
}

fn parsed_price(text: &str) -> Option<(f64,String,String)> {
    for line in text.lines() {
        let line=line.trim();
        let lower=line.to_ascii_lowercase();
        if lower.starts_with("fee") || lower.starts_with("listed") {continue;}
        let words:Vec<_>=line.split_whitespace().collect();
        let Some(index)=words.iter().position(|word|word.trim_matches(|c:char|!c.is_ascii_digit()&&c!='.'&&c!=',').replace(',',"").parse::<f64>().is_ok()) else {continue};
        let amount_text=words[index].trim_matches(|c:char|!c.is_ascii_digit()&&c!='.'&&c!=',');
        let Ok(amount)=amount_text.replace(',',"").parse::<f64>() else {continue};
        if !amount.is_finite() || amount<0.0 {continue;}
        let currency_words:Vec<_>=words[index+1..].iter().take(4).take_while(|word| {
            let word=word.to_ascii_lowercase();
            !matches!(word.trim_matches(':'),"fee"|"fees"|"tax"|"listed"|"seller")
        }).map(|word|word.trim_matches(|c:char|c==':'||c==','||c==';')).filter(|word|!word.is_empty()).collect();
        if currency_words.is_empty() {continue;}
        let currency=currency_words.join(" ");
        let lower=currency.to_ascii_lowercase();
        let short=if lower.starts_with("orb of ") {&currency[7..]} else if lower.ends_with(" orb") {&currency[..currency.len()-4]} else {&currency};
        let short=short.trim();
        if short.is_empty() || short.eq_ignore_ascii_case("orb") {continue;}
        let short=short.to_ascii_lowercase();
        let label=format!("{amount_text} {short}");
        return Some((amount,short,label));
    }
    None
}

fn parse_threshold(input:&str) -> Option<(f64,&'static str)> {
    let input=input.trim().to_ascii_lowercase();
    let input=input.strip_suffix(" orb").unwrap_or(&input).trim();
    let (amount,currency)=if let Some(v)=input.strip_suffix("divine") {(v,"divine")}
        else if let Some(v)=input.strip_suffix("chaos") {(v,"chaos")}
        else if let Some(v)=input.strip_suffix("div") {(v,"divine")}
        else if let Some(v)=input.strip_suffix('d') {(v,"divine")}
        else if let Some(v)=input.strip_suffix('c') {(v,"chaos")}
        else {return None};
    let amount=amount.trim().replace(',',"").parse::<f64>().ok()?;
    if amount.is_finite()&&amount>0.0 {Some((amount,currency))}else{None}
}

fn meets_threshold(amount:f64,currency:&str,limit:f64,limit_currency:&str,rates:Option<&HashMap<String,f64>>) -> bool {
    if currency==limit_currency {return amount<=limit;}
    let Some(rates)=rates else {return false};
    match (rates.get(currency),rates.get(limit_currency)) {
        (Some(price_rate),Some(limit_rate))=>amount*price_rate<=limit*limit_rate,
        _=>false,
    }
}

fn currency_key(name: &str) -> String {
    let name=name.trim().to_ascii_lowercase();
    name.strip_prefix("orb of ").or_else(||name.strip_suffix(" orb")).unwrap_or(&name).to_string()
}

fn fetch_rates() -> Result<RateSnapshot,String> {
    let ids:HashMap<String,String>=serde_json::from_str(include_str!("../data/currency_ids.json")).map_err(|e|e.to_string())?;
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e|e.to_string())?;
    let now=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_secs();
    let hour=now/3600*3600;
    let mut last_error=String::new();
    for lag in 1..=1 {
        let stamp=hour.saturating_sub(lag*3600);
        let url=format!("https://web.poecdn.com/api/currency-exchange/{stamp}");
        let response=match client.get(url).send(){Ok(v)=>v,Err(e)=>{last_error=e.to_string();continue}};
        if !response.status().is_success(){last_error=format!("HTTP {}",response.status());continue;}
        let data:serde_json::Value=match response.json(){Ok(v)=>v,Err(e)=>{last_error=e.to_string();continue}};
        let Some(markets)=data.get("markets").and_then(|v|v.as_array()) else {last_error="Missing markets".into();continue};
        let mut by_league:HashMap<String,HashMap<String,f64>>=HashMap::new();
        let mut divine_volume:HashMap<String,f64>=HashMap::new();
        let mut fallback:Vec<(String,String,f64)>=Vec::new();
        for market in markets {
            let Some(league)=market.get("league").and_then(|v|v.as_str()) else {continue};
            let Some(pair)=market.get("market_pair").and_then(|v|v.as_array()) else {continue};
            if pair.len()!=2 {continue;}
            let Some(volumes)=market.get("volume_traded") else {continue};
            let (Some(a),Some(b))=(pair[0].as_str(),pair[1].as_str()) else {continue};
            let volume=|id:&str| volumes.get(id).and_then(|v|v.as_f64()).filter(|v|v.is_finite()&&*v>0.0);
            let (Some(va),Some(vb))=(volume(a),volume(b)) else {continue};
            const CHAOS:&str="Metadata/Items/Currency/CurrencyRerollRare";
            const DIVINE:&str="Metadata/Items/Currency/CurrencyModValues";
            if a==CHAOS || b==CHAOS {
                let (item,chaos,other)=if a==CHAOS {(b,va,vb)}else{(a,vb,va)};
                if let Some(name)=ids.get(item) {
                    let rate=chaos/other;
                    if rate.is_finite()&&rate>0.0 {
                        by_league.entry(league.into()).or_default().insert(currency_key(name),rate);
                        if item==DIVINE {divine_volume.insert(league.into(),chaos);}
                    }
                }
            } else if a==DIVINE || b==DIVINE {
                let (item,divine,other)=if a==DIVINE {(b,va,vb)}else{(a,vb,va)};
                if let Some(name)=ids.get(item) {fallback.push((league.into(),currency_key(name),divine/other));}
            }
        }
        for (league,item,rate) in fallback {
            if let Some(rates)=by_league.get_mut(&league) {
                if let Some(divine)=rates.get("divine").copied(){rates.entry(item).or_insert(rate*divine);}
            }
        }
        for rates in by_league.values_mut(){rates.insert("chaos".into(),1.0);}
        let default_league=divine_volume.iter().filter(|(name,_)|!matches!(name.as_str(),"Standard"|"Hardcore"|"Ruthless"))
            .max_by(|a,b|a.1.total_cmp(b.1)).or_else(||divine_volume.iter().max_by(|a,b|a.1.total_cmp(b.1)))
            .map(|(name,_)|name.clone());
        if let Some(default_league)=default_league {return Ok(RateSnapshot{hour:stamp,default_league,by_league});}
        last_error="No divine/chaos market".into();
    }
    Err(last_error)
}

fn number(value:f64) -> String {
    let precision=if value>=100.0 {0}else if value>=10.0 {1}else if value>=1.0 {2}else{3};
    let output=format!("{value:.precision$}");
    if precision==0 {output}else{output.trim_end_matches('0').trim_end_matches('.').to_string()}
}

#[cfg(test)]
mod price_tests {
    use super::{advance_gate,parsed_price,parse_threshold,meets_threshold,paused_url,live_url,valid_trade_url,valid_session_url,external_trade_url,protocol_trade_url,normalize_address,default_color,default_sound,loadout_id,STARTER_SOUNDS};
    use std::collections::{BTreeSet,HashMap};
    use std::time::{Duration,Instant};

    #[test]
    fn external_links_accept_poe1_and_poe2_searches(){
        assert_eq!(external_trade_url("https://www.pathofexile.com/trade/search/Settlers/abc?x=1").as_deref(),Some("https://www.pathofexile.com/trade/search/Settlers/abc?x=1"));
        assert_eq!(external_trade_url("https://www.pathofexile.com/trade2/search/poe2/abc").as_deref(),Some("https://www.pathofexile.com/trade2/search/poe2/abc"));
        for url in ["https://www.pathofexile.com/trade/search/","https://www.pathofexile.com/trade2/search/","https://evil.example/trade/search/abc","http://www.pathofexile.com/trade/search/abc"] {assert!(external_trade_url(url).is_none(),"{url}");}
    }
    #[test]
    fn protocol_links_decode_only_trade_searches(){
        let link="poetrade://open?url=https%3A%2F%2Fwww.pathofexile.com%2Ftrade%2Fsearch%2FStandard%2Fabc%3Fx%3D1";
        assert_eq!(protocol_trade_url(link).as_deref(),Some("https://www.pathofexile.com/trade/search/Standard/abc?x=1"));
        assert_eq!(protocol_trade_url("poetrade://open?url=https%3A%2F%2Fwww.pathofexile.com%2Ftrade2%2Fsearch%2Fpoe2%2Fabc").as_deref(),Some("https://www.pathofexile.com/trade2/search/poe2/abc"));
        for invalid in ["poetrade://open?url=https%3A%2F%2Fevil.example%2Ftrade%2Fsearch%2Fabc","poetrade://open?url=x&url=y"]{assert!(protocol_trade_url(invalid).is_none());}
    }

    #[test]
    fn shortcut_requires_exact_sequence_within_five_seconds() {
        let now=Instant::now();let mut step=0;let mut started=None;
        for (i,key) in [1,1,1,1,2,2].into_iter().enumerate(){assert!(!advance_gate(&mut step,&mut started,key,now+Duration::from_millis(i as u64*500)));}
        assert!(advance_gate(&mut step,&mut started,2,now+Duration::from_secs(4)));
        for key in [1,1,0,1,1,1,2,2,2]{assert!(!advance_gate(&mut step,&mut started,key,now+Duration::from_millis(100)));}
        step=0;started=None;
        for key in [1,1,1,1,2,2]{assert!(!advance_gate(&mut step,&mut started,key,now));}
        assert!(!advance_gate(&mut step,&mut started,2,now+Duration::from_secs(6)));
    }

    #[test]
    fn loadout_ids_preserve_precision_across_saved_formats() {
        let id=18_446_744_073_709_551_000u64;
        assert_eq!(loadout_id(&serde_json::json!({"id":id})),Some(id));
        assert_eq!(loadout_id(&serde_json::json!({"id":id.to_string()})),Some(id));
    }

    #[test]
    fn strips_price_labels_and_fee_lines() {
        assert_eq!(parsed_price("Asking price:\n1 divine orb\nFee: 2 chaos orb"),Some((1.0,"divine".into(),"1 divine".into())));
        assert_eq!(parsed_price("Asking price: 25 chaos orb Fee: 1 chaos orb"),Some((25.0,"chaos".into(),"25 chaos".into())));
        assert_eq!(parsed_price("3 Chromatic Orb"),Some((3.0,"chromatic".into(),"3 chromatic".into())));
        assert_eq!(parsed_price("2 Orb of Annulment"),Some((2.0,"annulment".into(),"2 annulment".into())));
    }

    #[test]
    fn retained_live_url_can_reopen_paused_or_live() {
        let live="https://www.pathofexile.com/trade/search/Covens/abc/live?x=1";
        let paused=paused_url(live);
        assert_eq!(paused,"https://www.pathofexile.com/trade/search/Covens/abc?x=1");
        assert_eq!(live_url(&paused),live);
        assert!(valid_trade_url(live));
        assert!(!valid_trade_url("https://example.com/trade/search/Covens/abc/live"));
    }

    #[test]
    fn new_sessions_cycle_colors_and_then_choose_unused_sounds() {
        assert_eq!(default_color(0),"#41b96c");
        assert_eq!(default_color(8),"#8c6be5");
        assert_eq!(default_color(9),default_color(0));
        let mut sounds:Vec<String>=STARTER_SOUNDS.iter().map(|s|s.to_string()).collect();
        sounds.extend(["other_a.wav".into(),"other_b.wav".into()]);
        let used: BTreeSet<String>=sounds.iter().take(9).cloned().collect();
        assert_eq!(default_sound(0,&sounds,&BTreeSet::new(),&BTreeSet::new()),"Dream_15.wav");
        assert_eq!(default_sound(7,&sounds,&BTreeSet::new(),&BTreeSet::new()),"Marimba_38.wav");
        assert_eq!(default_sound(8,&sounds,&used,&BTreeSet::new()),"other_b.wav");
    }

    #[test]
    fn threshold_accepts_chaos_and_divine_and_compares_rates() {
        assert_eq!(parse_threshold("1.5d"),Some((1.5,"divine")));
        assert_eq!(parse_threshold("150 chaos orb"),Some((150.0,"chaos")));
        assert_eq!(parse_threshold("0d"),None);
        let rates=HashMap::from([("chaos".into(),1.0),("divine".into(),150.0)]);
        assert!(meets_threshold(140.0,"chaos",1.0,"divine",Some(&rates)));
        assert!(!meets_threshold(160.0,"chaos",1.0,"divine",Some(&rates)));
        assert!(!meets_threshold(140.0,"chaos",1.0,"divine",None));
    }

    #[test]
    fn address_input_normalizes_web_urls() {
        assert_eq!(normalize_address("example.com/path"),Some("https://example.com/path".into()));
        assert!(valid_session_url("https://example.com/path#section"));
        assert_eq!(normalize_address("javascript:alert(1)"),None);
        assert_eq!(normalize_address("file:///C:/secret"),None);
    }
}


fn trade_script(id: usize) -> String {
    format!(r#"(() => {{
      const installEarlyBackground=()=>{{
        if(location.origin!=='https://www.pathofexile.com'||!/^\/trade(?:2)?(?:\/|$)/.test(location.pathname))return true;
        if(!document.head)return false;
        if(document.getElementById('prospero-black-background'))return true;
        const black=document.createElement('style');black.id='prospero-black-background';
        black.textContent='html,body,body>.container-fluid,body>.container-fluid>.content,body>.container-fluid>.content>.wrapper{{background-color:#000!important;background-image:none!important}}';
        document.head.prepend(black);return true;
      }};
      if(!installEarlyBackground()){{const earlyObserver=new MutationObserver(()=>{{if(installEarlyBackground())earlyObserver.disconnect()}});earlyObserver.observe(document,{{childList:true,subtree:true}})}}
      const install = () => {{
        if (!document.body) return;
        if (location.origin !== 'https://www.pathofexile.com' || !/^\/trade(?:2)?(?:\/|$)/.test(location.pathname)) {{
          let reported = null;
          const reportSignIn = () => {{
            const signInPage = /(?:login|sign-?in|authenticate)/i.test(location.pathname) || !!document.querySelector('input[type=password]');
            const url = signInPage ? location.href : '';
            if (url !== reported) {{ reported = url; window.ipc.postMessage('sign-in-url:{id}:'+url); }}
          }};
          reportSignIn();
          new MutationObserver(reportSignIn).observe(document.body,{{childList:true,subtree:true}});
          window.addEventListener('popstate',reportSignIn);
          window.addEventListener('hashchange',reportSignIn);
          return;
        }}
        window.ipc.postMessage('sign-in-url:{id}:');
        if (document.getElementById('prospero-control')) return;
        const style = document.createElement('style');
        style.textContent = `#prospero-control{{position:fixed;left:5px;bottom:5px;z-index:2147483647;width:30px;height:30px;border:1px solid #817861;background:#17191ee8;color:#eee;font:24px/26px sans-serif;border-radius:4px;cursor:pointer;opacity:0;transition:opacity .12s}}body:hover #prospero-control{{opacity:1}}#prospero-title{{position:fixed;left:42px;bottom:5px;z-index:2147483646;max-width:calc(100vw - 55px);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;padding:5px 9px;border:1px solid #817861;border-radius:4px;background:#17191ee8;color:#eee;font:13px/18px Segoe UI,sans-serif;pointer-events:none}}#prospero-menu{{position:fixed;z-index:2147483647;background:#22252c;border:1px solid #817861;padding:4px;box-shadow:0 3px 12px #000}}#prospero-menu button{{display:block;width:120px;padding:7px;background:none;border:0;color:#eee;text-align:left;cursor:pointer}}#prospero-menu button:hover{{background:#45494f}}body{{margin:0!important;padding-top:40px!important}}#statusBar{{position:fixed!important;top:0!important;left:0!important;width:100vw!important;height:30px!important;min-height:30px!important;box-sizing:border-box!important;z-index:2147483645!important;display:flex!important;align-items:center!important;gap:10px!important;padding:0 8px!important;overflow-x:auto!important;overflow-y:hidden!important;white-space:nowrap!important}}#statusBar .row1,#statusBar .row2{{position:static!important;display:inline-flex!important;align-items:center!important;gap:8px!important;width:auto!important;height:auto!important;float:none!important;margin:0!important;padding:0!important;white-space:nowrap!important}}#statusBar .statusItem{{display:inline-flex!important;align-items:center!important;gap:4px!important;white-space:nowrap!important}}#statusBar br{{display:none!important}}#statusBar,#statusBar .row1,#statusBar .row2,#statusBar .statusItem{{background-color:#1b1d21!important;background-image:none!important}}`;
        style.textContent += `@keyframes prosperoPulse{{0%,100%{{background:#17191ee}}50%{{background:color-mix(in srgb,var(--ping-color,#f05252) 55%,#17191e)}}}}#prospero-title.pinging{{animation:prosperoPulse 2.8s ease-in-out infinite}}.prospero-conversion{{display:inline-block;margin-left:5px;color:#d3b36d;font:12px Segoe UI,sans-serif;white-space:nowrap}}#prospero-status{{position:fixed;left:50%;transform:translateX(-50%);bottom:10px;z-index:2147483647;max-width:calc(100vw - 24px);padding:8px 12px;background:#252a31;color:#eee;border:1px solid #9d875a;border-radius:5px;font:12px Segoe UI,sans-serif;text-align:center;pointer-events:none}}#prospero-address{{position:fixed!important;bottom:4px!important;left:42px!important;width:calc(100vw - 50px)!important;height:32px!important;z-index:2147483647!important;padding:5px 9px!important;background:#17191e!important;color:#fff!important;border:1px solid #b59760!important;border-radius:4px!important;box-sizing:border-box!important;font:13px Segoe UI,sans-serif!important;outline:none!important}}#prospero-address[hidden]{{display:none!important}}`;
        style.textContent += `#prospero-profile-bar{{position:absolute!important;top:0!important;left:0!important;z-index:1!important;display:flex!important;align-items:center!important;gap:16px!important;width:100vw!important;height:30px!important;box-sizing:border-box!important;padding:0 8px!important;overflow-x:auto!important;overflow-y:hidden!important;white-space:nowrap!important;background:#1b1d21!important}}#prospero-profile-bar>*{{position:static!important;display:inline-flex!important;align-items:center!important;flex:0 0 auto!important;width:auto!important;min-width:max-content!important;max-width:none!important;height:auto!important;float:none!important;margin:0!important;padding:0!important;overflow:visible!important;white-space:nowrap!important;background:transparent!important}}#prospero-profile-bar .row2>*{{position:static!important;display:inline-flex!important;align-items:center!important;flex:0 0 auto!important;width:auto!important;height:auto!important;float:none!important;margin:0 12px 0 0!important;overflow:visible!important}}#prospero-profile-bar .shopCurrentCoinValue{{display:inline!important;visibility:visible!important;width:auto!important;overflow:visible!important}}#prospero-profile-bar a{{display:inline!important;visibility:visible!important;white-space:nowrap!important}}`;
        style.textContent += `.prospero-language-menu{{position:fixed!important;top:0!important;right:0!important;left:auto!important;bottom:auto!important;z-index:2147483646!important;display:flex!important;align-items:center!important;justify-content:flex-end!important;gap:5px!important;width:auto!important;min-width:110px!important;height:30px!important;margin:0!important;padding:3px 8px!important;box-sizing:border-box!important;border:1px solid #817861!important;background:#17191ef2!important;box-shadow:0 2px 8px #0008!important;opacity:0;transition:opacity .12s}}.prospero-language-menu:hover,.prospero-language-menu:focus-within{{opacity:1}}.prospero-language-menu a{{display:inline-flex!important;align-items:center!important;justify-content:center!important;width:24px!important;height:22px!important;margin:0!important;padding:0!important;visibility:visible!important}}.prospero-language-menu img{{display:block!important;max-width:20px!important;max-height:16px!important}}`;
        style.textContent += `html,body,body>.container-fluid,body>.container-fluid>.content,body>.container-fluid>.content>.wrapper{{background-color:#000!important;background-image:none!important}}`;
        style.textContent += `html,body,body>.container-fluid,body>.container-fluid>.content,body>.container-fluid>.content>.wrapper{{overflow-x:hidden!important;scrollbar-width:thin;scrollbar-color:#4b515a #000}}::-webkit-scrollbar{{width:6px;height:0}}::-webkit-scrollbar:horizontal{{display:none}}::-webkit-scrollbar-track{{background:#000}}::-webkit-scrollbar-thumb{{border-radius:8px;background:#4b515a}}::-webkit-scrollbar-thumb:hover{{background:#827056}}`;
        style.textContent += `#prospero-trade-tools{{position:fixed;right:8px;bottom:7px;z-index:2147483647;display:flex;align-items:center;gap:4px}}#prospero-trade-tools button,#prospero-trade-tools select{{padding:6px 7px;border:1px solid #9d875a;border-radius:5px;background:#252a31;color:#eee;font:12px Segoe UI,sans-serif;cursor:pointer}}#prospero-deep-button.rate-limited{{border-color:#e65050;background:#8d1f29;color:#fff;font-weight:700}}#prospero-trade-tools select{{max-width:55px}}#prospero-sellers[hidden]{{display:none!important}}#prospero-sellers{{position:fixed;right:8px;bottom:43px;z-index:2147483647;width:min(310px,calc(100vw - 16px));max-height:min(430px,70vh);overflow:auto;padding:9px;border:1px solid #9d875a;border-radius:6px;background:#20242bee;color:#eee;box-shadow:0 5px 18px #000b;font:12px Segoe UI,sans-serif}}#prospero-sellers .seller-heading{{font-weight:600;color:#e3c78d;margin-bottom:3px}}#prospero-sellers .seller-note{{color:#aab0b8;margin-bottom:7px}}#prospero-sellers .seller-entry{{display:flex;align-items:center;gap:6px;padding:4px 0;border-top:1px solid #454b54}}#prospero-sellers .seller-name{{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;background:none;border:0;color:#eee;text-align:left;cursor:pointer}}#prospero-sellers .seller-count{{color:#e3c78d;font-weight:600}}#prospero-sellers .seller-travel{{padding:3px 6px;border:1px solid #817861;border-radius:4px;background:#303740;color:#eee;cursor:pointer}}.prospero-seller-highlight{{outline:2px solid #d4af6a!important}}`;
        document.head.appendChild(style);
        const buildProfileBar=()=>{{
          const source=document.getElementById('statusBar');
          if(!source)return;
          const account=source.querySelector('.loggedInStatus');
          const amount=source.querySelector('.shopCurrentCoinValue');
          const actions=source.querySelector('.row2');
          if(!account||!amount||!actions)return;
          let bar=document.getElementById('prospero-profile-bar');
          if(!bar){{bar=document.createElement('div');bar.id='prospero-profile-bar';document.body.appendChild(bar)}}
          const key=[account.outerHTML,amount.closest('.statusItem')?.outerHTML||amount.outerHTML,actions.outerHTML].join('|');
          if(bar.dataset.profileKey===key)return;
          bar.dataset.profileKey=key;
          const clone=node=>{{const copy=node.cloneNode(true);copy.querySelectorAll('[id]').forEach(child=>child.removeAttribute('id'));copy.removeAttribute('id');return copy}};
          const coin=amount.closest('.statusItem')||amount.parentElement;
          const actionRow=clone(actions);
          actionRow.addEventListener('click',event=>{{
            const target=event.target.closest('a,button,[onclick]');if(!target)return;
            const original=[...actions.querySelectorAll('a,button,[onclick]')].find(item=>item.textContent.trim()===target.textContent.trim());
            if(original){{event.preventDefault();original.click()}}
          }});
          bar.replaceChildren(clone(account),clone(coin),actionRow);
          source.style.setProperty('display','none','important');
        }};
        let profileTimer=null;
        const queueProfileBar=()=>{{clearTimeout(profileTimer);profileTimer=setTimeout(buildProfileBar,80)}};
        new MutationObserver(records=>{{
          if(records.some(record=>{{const target=record.target.nodeType===1?record.target:record.target.parentElement;return target?.closest?.('#statusBar')||[...record.addedNodes].some(node=>node.nodeType===1&&(node.id==='statusBar'||node.querySelector?.('#statusBar')))}}))queueProfileBar();
        }}).observe(document.body,{{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:['class']}});
        buildProfileBar();
        const control = document.createElement('button'); control.id='prospero-control'; control.textContent='×'; control.title='Expand or restore';
        control.onclick = e => {{ e.preventDefault(); e.stopPropagation(); window.ipc.postMessage('toggle:{id}'); }};
        document.body.appendChild(control);
        const title = document.createElement('div'); title.id='prospero-title'; title.textContent='Trade {id}'; document.body.appendChild(title);
        const address=document.createElement('input');address.id='prospero-address';address.type='url';address.autocomplete='off';address.spellcheck=false;address.placeholder='Enter a URL';address.hidden=true;document.body.appendChild(address);
        let altHeld=false;
        const hideAddress=()=>{{address.hidden=true;address.setCustomValidity('');if(document.activeElement===address)address.blur()}};
        const showAddress=()=>{{if(address.hidden){{address.value=location.href;address.hidden=false}}address.focus();address.select()}};
        document.addEventListener('keydown',e=>{{if(e.key==='Alt'&&!e.repeat){{altHeld=true;showAddress()}}}},true);
        document.addEventListener('keyup',e=>{{if(e.key==='Alt'){{altHeld=false;if(document.activeElement!==address)hideAddress()}}}},true);
        address.addEventListener('keydown',e=>{{if(e.key==='Escape'){{e.preventDefault();e.stopPropagation();hideAddress()}}else if(e.key==='Enter'){{e.preventDefault();e.stopPropagation();const raw=address.value.trim();const candidate=raw.includes('://')?raw:'https://'+raw;try{{const target=new URL(candidate);if(!['http:','https:'].includes(target.protocol))throw new Error('URL');window.ipc.postMessage('navigate:{id}:'+target.href);hideAddress()}}catch{{address.setCustomValidity('Enter an http or https URL');address.reportValidity()}}}}}});
        address.addEventListener('input',()=>address.setCustomValidity(''));
        address.addEventListener('blur',()=>{{if(!altHeld)setTimeout(()=>{{if(document.activeElement!==address)hideAddress()}},0)}});
        window.addEventListener('blur',()=>{{altHeld=false;hideAddress()}});
        const trimHeader = () => {{
          if (location.origin!=='https://www.pathofexile.com'||!location.pathname.startsWith('/trade')) return;
          const languageCandidates=[...document.querySelectorAll('[class*="language" i],[class*="locale" i],[class*="flag" i],[class*="lang-" i],[id*="language" i]')].filter(node=>!node.closest('.resultset,.results,.result,.profile-link')&&node!==document.body);
          const flagGroups=[...new Set(languageCandidates.filter(node=>/flag/i.test(node.className||'')).map(node=>node.parentElement))].filter(node=>node&&!node.closest('.resultset,.results,.result,.profile-link'));
          const languageMenu=flagGroups.find(node=>node.querySelectorAll('[class*="flag" i]').length>=2&&node.textContent.length<120)||languageCandidates.find(node=>{{
            const flags=node.querySelectorAll('[class*="flag" i],img[src*="flag" i]');
            const controls=node.querySelectorAll('a,button,[role="button"]');
            return (flags.length>=2||controls.length>=2)&&node.textContent.length<120;
          }})||languageCandidates.find(node=>node.querySelectorAll('a,button,[role="button"]').length>=2&&/language|locale|lang/i.test(node.className||node.id||''));
          if(languageMenu&&!languageMenu.classList.contains('prospero-language-menu')){{
            languageMenu.classList.add('prospero-language-menu');
            languageMenu.setAttribute('aria-label','Language');
            document.body.appendChild(languageMenu);
          }}
          for (const link of document.querySelectorAll('a[href]')) {{
            if(link.closest('.prospero-language-menu'))continue;
            const label = (link.textContent || '').trim();
            const href = link.getAttribute('href') || '';
            if (/^(back to main site|contact support)$/i.test(label)) link.style.display='none';
          }}
          for (const image of document.querySelectorAll('img')) {{
            const source = image.getAttribute('src') || '';
            const alt = image.getAttribute('alt') || '';
            if (/(trade.*logo|logo.*trade)/i.test(source + ' ' + alt)) image.style.display='none';
          }}
        }};
        let headerTimer=null;
        const queueHeaderTrim=()=>{{clearTimeout(headerTimer);headerTimer=setTimeout(trimHeader,120)}};
        new MutationObserver(records=>{{
          if(records.some(record=>{{
            const target=record.target.nodeType===1?record.target:record.target.parentElement;
            if(!target||target.closest?.('.resultset,.results,#prospero-profile-bar,#prospero-sellers'))return false;
            if(record.type==='attributes')return true;
            return [...record.addedNodes].some(node=>node.nodeType===1&&!node.closest?.('.resultset,.results')&&(node.matches?.('a,img,[class*="language" i],[class*="flag" i]')||node.querySelector?.('a,img,[class*="language" i],[class*="flag" i]')));
          }}))queueHeaderTrim();
        }}).observe(document.body,{{childList:true,subtree:true,attributes:true,attributeFilter:['class']}});
        trimHeader();setTimeout(trimHeader,700);
        const titleFromSearch = () => {{
          if (location.origin!=='https://www.pathofexile.com'||!location.pathname.startsWith('/trade')) return '';
          const candidates = document.querySelectorAll('input[placeholder*="Search Items"], input[placeholder*="Item Name"], .search-left input[type="text"], .search-left .multiselect__single, input[placeholder*="Search"], input[placeholder*="search"], input[placeholder*="Name"], input[placeholder*="name"]');
          for (const node of candidates) {{
            const value = (node?.value || node?.textContent || '').trim();
            if (value && value.length <= 100 && !/^(search|name|item|any|all|select|choose)(\s+items?)?\.*$/i.test(value)) return value;
          }}
          return '';
        }};
        let titleTimer;
        const updateTitle = () => {{
          clearTimeout(titleTimer);
          titleTimer = setTimeout(() => {{ const value=titleFromSearch(); if(value && value!==title.textContent) {{ title.textContent=value; window.ipc.postMessage('title:{id}:'+value); }} }}, 120);
        }};
        document.addEventListener('keydown',e=>{{if(!e.repeat)window.ipc.postMessage('shortcut-key:{id}:'+(e.code==='ArrowDown'?1:e.code==='KeyA'?2:0))}},true);
        document.addEventListener('input', updateTitle, true);
        document.addEventListener('change', updateTitle, true);
        document.addEventListener('click', updateTitle, true);
        updateTitle();
        let lastIcon='';
        const resultSelector = '.resultset .row, .resultset .result, .results .row, .results .result';
        const itemImage=row=>row?.querySelector('.item-icon img, img.item-icon, .icon img, img.icon, [class*="item-icon"], [class*="itemIcon"]')||[...(row?.querySelectorAll('img')||[])].find(image=>!image.closest('.currency-image,[data-field="price"]'));
        const prioritizeListingImages=rows=>{{
          for(const row of rows){{
            const image=itemImage(row);
            const img=image?.tagName==='IMG'?image:image?.querySelector?.('img');
            if(img){{img.loading='lazy';img.decoding='async';img.fetchPriority='low'}}
          }}
        }};
        new MutationObserver(mutations=>{{
          const rows=new Set();
          for(const mutation of mutations)for(const node of mutation.addedNodes)if(node.nodeType===1){{
            const row=node.closest?.(resultSelector);if(row)rows.add(row);
            if(node.matches?.(resultSelector))rows.add(node);
            node.querySelectorAll?.(resultSelector).forEach(entry=>rows.add(entry));
          }}
          if(rows.size)prioritizeListingImages(rows);
        }}).observe(document.body,{{childList:true,subtree:true}});
        prioritizeListingImages(document.querySelectorAll(resultSelector));
        const itemSource=image=>{{
          if(!image)return '';
          const raw=image.currentSrc||image.getAttribute('src')||image.getAttribute('data-src')||image.querySelector?.('img')?.getAttribute('src')||getComputedStyle(image).backgroundImage.match(/^url\(["']?(.*?)["']?\)$/)?.[1]||'';
          try{{const url=new URL(raw,location.href);return url.protocol==='https:'?url.href:''}}catch{{return ''}}
        }};
        const updateIcon=()=>{{
          for(const row of document.querySelectorAll(resultSelector)){{
            const source=itemSource(itemImage(row));
            if(source){{if(source!==lastIcon){{lastIcon=source;window.ipc.postMessage('icon:{id}:'+source)}}break}}
          }}
        }};
        let focused=false;
        let rates={{}};
        const normalize=name=>{{name=(name||'').trim().toLowerCase();return name.startsWith('orb of ')?name.slice(7):name.endsWith(' orb')?name.slice(0,-4):name}};
        const amountText=value=>{{const digits=value>=100?0:value>=10?1:value>=1?2:3;return Number(value.toFixed(digits)).toString()}};
        const renderConversions=()=>{{
          if(!focused)return;
          const divine=rates.divine;
          if(!divine)return;
          for(const node of document.querySelectorAll('.resultset [data-field="price"], .results [data-field="price"]')){{
            const image=node.querySelector('.currency-image img');
            const file=decodeURIComponent((image?.src||'').split('/').pop().split('?')[0]).split('.')[0].replaceAll('-',' ').replaceAll('_',' ');
            const currency=normalize([image?.title,image?.alt,file].find(value=>value&&value.trim().toLowerCase()!=='orb')||'');
            const raw=[...node.childNodes].filter(n=>n.nodeType===3).map(n=>n.textContent.trim()).find(v=>/^[0-9][0-9.,]*$/.test(v));
            const amount=Number((raw||node.textContent.match(/[0-9][0-9.,]*/)?.[0]||'').replaceAll(',',''));
            const rate=rates[currency];
            const old=node.querySelector('.prospero-conversion');
            if(!rate||!Number.isFinite(amount)||amount<=0){{old?.remove();continue}}
            const chaos=amount*rate;
            const label=currency==='divine'?`(${{amountText(chaos)}}c)`:currency==='chaos'?`(${{amountText(chaos/divine)}}d)`:`(${{amountText(chaos)}}c / ${{amountText(chaos/divine)}}d)`;
            if(old){{if(old.textContent!==label)old.textContent=label}}else{{const span=document.createElement('span');span.className='prospero-conversion';span.textContent=label;node.appendChild(span)}}
          }}
        }};
        let travelBusy=false;
        const unavailableListings=new Set();
        let lastTravelSeller=null;
        let travelCleanup=null;
        const unavailableText=text=>/no longer available|item (?:is )?unavailable|item (?:does not|doesn't) exist|already sold/i.test(text||'');
        let toastsEnabled=true;
        window.addEventListener('message',event=>{{if(typeof event.data?.prosperoToastsEnabled==='boolean'){{toastsEnabled=event.data.prosperoToastsEnabled;if(!toastsEnabled)document.getElementById('prospero-status')?.remove()}}}});
        const travelStatus=message=>{{if(toastsEnabled){{let node=document.getElementById('prospero-status');if(!node){{node=document.createElement('div');node.id='prospero-status';document.body.appendChild(node)}}node.textContent=message;clearTimeout(node.hideTimer);node.hideTimer=setTimeout(()=>node.remove(),3500)}}window.ipc.postMessage('trade-status:{id}:'+message)}};
        window.addEventListener('message',event=>{{if(typeof event.data?.prosperoRegexStatus==='string')travelStatus(event.data.prosperoRegexStatus)}});
        const refreshSearch=()=>{{
          if(location.origin!=='https://www.pathofexile.com'||!location.pathname.startsWith('/trade')){{travelStatus('Open a PoE trade search to refresh');return}}
          if(deepActive)stopDeepSearch('Deep Search stopped: refreshing search');
          const search=[...document.querySelectorAll('button')].find(button=>button.matches('.search-btn,.btn-search')&&!button.disabled)||[...document.querySelectorAll('button')].find(button=>!button.disabled&&(button.textContent||'').trim().toLowerCase()==='search');
          unavailableListings.clear();lastTravelSeller=null;
          travelStatus('Refreshing trade search…');
          if(search)search.click();else location.reload();
        }};
        const directButton=(row,kind)=>[...row.querySelectorAll('.btn-group > button.direct-btn:not([disabled])')].find(button=>{{const label=(button.textContent||'').replace(/\s+/g,' ').trim().toLowerCase();return kind==='travel'?label==='travel to hideout':/teleport anyway|in demand/.test(label)}});
        const listingPrice=row=>{{
          const node=row.querySelector('[data-field="price"]');if(!node)return null;
          const image=node.querySelector('.currency-image img');
          const file=decodeURIComponent((image?.src||'').split('/').pop().split('?')[0]).split('.')[0].replaceAll('-',' ').replaceAll('_',' ');
          const currency=normalize([image?.title,image?.alt,file].find(value=>value&&value.trim().toLowerCase()!=='orb')||'');
          const raw=[...node.childNodes].filter(n=>n.nodeType===3).map(n=>n.textContent.trim()).find(v=>/^[0-9][0-9.,]*$/.test(v));
          const amount=Number((raw||node.textContent.match(/[0-9][0-9.,]*/)?.[0]||'').replaceAll(',',''));
          return currency&&Number.isFinite(amount)&&amount>0?{{currency,amount}}:null;
        }};
        const sellerName=row=>{{
          const link=row.querySelector('a[href*="/account/view-profile/"],a[href*="/account/view-profile%2F"]');
          const name=link?.textContent?.trim()||row.querySelector('.accountName,[data-field="seller"] .account-name,.seller-name')?.textContent?.trim()||'';
          return name.replace(/\s+/g,' ').slice(0,100);
        }};
        const sellerGroups=()=>{{
          const groups=new Map(),seen=new Set();
          for(const row of document.querySelectorAll('.resultset .row[data-id]:not(.exchange):not(.expired),.results .row[data-id]:not(.exchange):not(.expired)')){{
            const id=row.getAttribute('data-id');if(!id||seen.has(id))continue;seen.add(id);
            const name=sellerName(row);if(!name)continue;
            if(!groups.has(name))groups.set(name,[]);
            groups.get(name).push(row);
          }}
          return [...groups].map(([name,rows])=>({{name,rows}})).sort((a,b)=>b.rows.length-a.rows.length);
        }};
        const tradeTools=document.createElement('div');tradeTools.id='prospero-trade-tools';document.body.appendChild(tradeTools);
        const refreshButton=document.createElement('button');refreshButton.id='prospero-refresh-button';refreshButton.type='button';refreshButton.textContent='Refresh Search';refreshButton.title='Rerun this trade search · Ctrl+Shift+R';refreshButton.onclick=refreshSearch;tradeTools.appendChild(refreshButton);
        const deepButton=document.createElement('button');deepButton.id='prospero-deep-button';deepButton.type='button';deepButton.textContent='Deep Search';tradeTools.appendChild(deepButton);
        const deepPageLimit=document.createElement('select');deepPageLimit.id='prospero-deep-pages';deepPageLimit.title='Maximum total pages for this search (1–10, including the current page)';deepPageLimit.setAttribute('aria-label','Deep Search pages');
        for(let page=1;page<=10;page++){{const option=document.createElement('option');option.value=String(page);option.textContent=String(page);deepPageLimit.appendChild(option)}}
        deepPageLimit.value='10';tradeTools.appendChild(deepPageLimit);
        let deepOverride=false;deepPageLimit.onchange=()=>{{deepOverride=true;updateDeepButton()}};
        const sellersButton=document.createElement('button');sellersButton.id='prospero-sellers-button';sellersButton.type='button';sellersButton.textContent='Sellers';sellersButton.title='Show matching listings grouped by seller';tradeTools.appendChild(sellersButton);
        const sellersPanel=document.createElement('div');sellersPanel.id='prospero-sellers';sellersPanel.hidden=true;document.body.appendChild(sellersPanel);
        const renderSellers=()=>{{
          const groups=sellerGroups();
          sellersButton.textContent=groups.length?`Top: ${{groups[0].name}} (${{groups[0].rows.length}})`:'Sellers: 0';
          sellersButton.title=groups.length?'Current leader among loaded listings. Count updates as pages load.':'Show matching listings grouped by seller';
          if(sellersPanel.hidden)return;
          sellersPanel.replaceChildren();
          const heading=document.createElement('div');heading.className='seller-heading';heading.textContent='Matching listings by seller';sellersPanel.appendChild(heading);
          const note=document.createElement('div');note.className='seller-note';note.textContent='Counts update as pages load; the leader may change.';sellersPanel.appendChild(note);
          if(!groups.length){{const empty=document.createElement('div');empty.textContent='No seller listings loaded yet.';sellersPanel.appendChild(empty);return}}
          for(const group of groups){{
            const entry=document.createElement('div');entry.className='seller-entry';
            const name=document.createElement('button');name.className='seller-name';name.type='button';name.textContent=group.name;name.title='Find first listing from this seller';name.onclick=()=>{{document.querySelectorAll('.prospero-seller-highlight').forEach(row=>row.classList.remove('prospero-seller-highlight'));group.rows.forEach(row=>row.classList.add('prospero-seller-highlight'));group.rows[0]?.scrollIntoView({{block:'center',behavior:'smooth'}})}};entry.appendChild(name);
            const count=document.createElement('span');count.className='seller-count';count.textContent=String(group.rows.length);count.title='Loaded matching listings';entry.appendChild(count);
            sellersPanel.appendChild(entry);
          }}
          const travel=document.createElement('button');travel.className='seller-travel';travel.type='button';travel.textContent='Travel to top seller · Alt+Shift+T';travel.onclick=()=>window.ipc.postMessage('travel-seller:{id}');sellersPanel.appendChild(travel);
        }};
        sellersButton.onclick=()=>{{sellersPanel.hidden=!sellersPanel.hidden;renderSellers()}};
        renderSellers();
        let deepActive=false,deepTimer=null,deepPagesLoaded=0,deepWaiting=false,deepStartedUrl='',deepClickedAt=0,deepPageReadyAt=0,deepMissingAt=0,deepRateBlockedUntil=0,deepSeen=new Set();
        const deepPageDelay=page=>[0,300,500,1000,2000,3000,6000,10000,10000,10000][Math.min(page,9)];
        const deepRowIds=()=>[...document.querySelectorAll('.resultset .row[data-id],.results .row[data-id]')].map(row=>row.getAttribute('data-id')).filter(Boolean);
        const loadMoreButton=()=>[...document.querySelectorAll('button,a,[role="button"]')].find(button=>/^load more$/i.test((button.textContent||'').replace(/\s+/g,' ').trim())&&button.getClientRects().length>0);
        const updateDeepButton=()=>{{const wait=deepActive?Math.max(0,Math.ceil((deepRateBlockedUntil-Date.now())/1000)):0;deepButton.classList.toggle('rate-limited',wait>0);deepButton.textContent=wait>0?`[RATE LIMITED - WAITING ${{wait}}s]`:deepActive?`Stop Deep Search ${{deepPagesLoaded}}/${{deepPageLimit.value}}`:'Deep Search';deepButton.title=wait>0?'Trade API is paused; click to stop Deep Search':deepActive?'Stop loading more results':`Load up to ${{deepPageLimit.value}} total pages with paced requests`}};
        const stopDeepSearch=message=>{{deepActive=false;deepWaiting=false;clearInterval(deepTimer);deepTimer=null;updateDeepButton();if(message)travelStatus(message)}};
        const tickDeepSearch=()=>{{
          if(!deepActive)return;
          updateDeepButton();
          if(deepRateBlockedUntil>Date.now())return;
          if(location.href!==deepStartedUrl){{stopDeepSearch('Deep Search stopped: search changed');return}}
          const now=Date.now();
          const ids=deepRowIds();
          const added=ids.some(id=>!deepSeen.has(id));ids.forEach(id=>deepSeen.add(id));
          if(deepWaiting){{
            if(added){{deepWaiting=false;deepPagesLoaded++;deepPageReadyAt=now;deepMissingAt=0;updateDeepButton();renderSellers()}}
            else if(now-deepClickedAt>360000){{stopDeepSearch('Deep Search stopped: no new page loaded');return}}
            else return;
          }}
          if(deepPagesLoaded>=Number(deepPageLimit.value)){{stopDeepSearch(`Deep Search loaded ${{deepPagesLoaded}} pages`);return}}
          if(now-deepPageReadyAt<deepPageDelay(deepPagesLoaded))return;
          const button=loadMoreButton();
          if(!button){{if(!deepMissingAt)deepMissingAt=now;else if(now-deepMissingAt>10000)stopDeepSearch(`Deep Search finished: ${{deepPagesLoaded}} pages loaded`);return}}
          deepMissingAt=0;
          if(button.disabled||button.getAttribute('aria-disabled')==='true')return;
          deepWaiting=true;deepClickedAt=now;button.click();
        }};
        deepButton.onclick=()=>{{
          if(deepActive){{stopDeepSearch('Deep Search stopped');return}}
          if(!document.querySelector('.resultset,.results')){{travelStatus('Run a trade search before Deep Search');return}}
          deepActive=true;deepPagesLoaded=1;deepWaiting=false;deepStartedUrl=location.href;deepPageReadyAt=Date.now();deepMissingAt=0;deepSeen=new Set(deepRowIds());updateDeepButton();
          tickDeepSearch();deepTimer=setInterval(tickDeepSearch,250);
        }};
        updateDeepButton();
        const cheapestListing=(limit,seller=null)=>{{
          const resultset=document.querySelector('.resultset,.results');
          if(!resultset)return null;
          const rows=[...resultset.querySelectorAll('.row[data-id]:not(.exchange)')];
          if(seller){{
            const matches=rows.filter(row=>!unavailableListings.has(row.getAttribute('data-id'))&&!row.classList.contains('expired')&&sellerName(row)===seller&&directButton(row,'travel'));
            if(!matches.length)return null;
            matches.sort((a,b)=>{{const left=listingPrice(a),right=listingPrice(b);return left&&right&&left.currency===right.currency?left.amount-right.amount:0}});
            return {{row:matches[0]}};
          }}
          let listings=rows.filter(row=>!unavailableListings.has(row.getAttribute('data-id'))&&!row.classList.contains('expired')).map(row=>({{row,button:directButton(row,'travel'),price:listingPrice(row)}})).filter(item=>item.button&&item.price);
          if(!listings.length)return null;
          if(limit){{
            const limitRate=rates[limit.currency];
            if(listings.some(item=>item.price.currency!==limit.currency&&(!limitRate||!rates[item.price.currency])))return {{error:'Cannot compare threshold without exchange rates'}};
            listings=listings.filter(item=>item.price.currency===limit.currency?item.price.amount<=limit.amount:item.price.amount*rates[item.price.currency]<=limit.amount*limitRate);
            if(!listings.length)return {{error:'No hideout listing under threshold'}};
          }}
          const currencies=new Set(listings.map(item=>item.price.currency));
          if(currencies.size>1&&listings.some(item=>!rates[item.price.currency]))return {{error:'Cannot compare these currencies without exchange rates'}};
          listings.sort((a,b)=>{{const rate=currencies.size===1?1:rates[a.price.currency];const other=currencies.size===1?1:rates[b.price.currency];return a.price.amount*rate-b.price.amount*other}});
          return listings[0];
        }};
        const travelCheapest=(confirmDemand,limit,mostSeller=false,selectedSeller=null,previousSeller=null,skippedSellers=new Set())=>{{
          if(location.origin!=='https://www.pathofexile.com'||!location.pathname.startsWith('/trade')){{travelStatus('Hideout travel requires the PoE trade site');return}}
          const seller=selectedSeller||(mostSeller?sellerGroups().find(group=>!skippedSellers.has(group.name)&&cheapestListing(limit,group.name))?.name:null);
          if(mostSeller&&!seller){{travelStatus('No matching seller listings loaded yet');return}}
          if(travelBusy)return;travelCleanup?.();travelBusy=true;
          let watch=null;let failureWatch=null;let timer=null;
          const finish=message=>{{watch?.disconnect();failureWatch?.disconnect();clearTimeout(timer);travelBusy=false;travelCleanup=null;travelStatus(message)}};
          const attempt=()=>{{
            const found=cheapestListing(limit,seller);
            if(!found)return;
            if(found.error){{finish(found.error);return}}
            watch?.disconnect();clearTimeout(timer);
            const row=found.row;const button=directButton(row,'travel');
            if(!button)return;
            const currentSeller=sellerName(row);
            const repeated=!!currentSeller&&(currentSeller===lastTravelSeller||currentSeller===previousSeller);
            let failedListing=false;
            const failed=()=>{{
              if(failedListing)return;failedListing=true;
              unavailableListings.add(row.getAttribute('data-id'));lastTravelSeller=null;window.ipc.postMessage('teleported:{id}:');
              if(mostSeller){{
                skippedSellers.add(currentSeller);
                const next=sellerGroups().find(group=>!skippedSellers.has(group.name)&&cheapestListing(limit,group.name));
                if(next){{watch?.disconnect();failureWatch?.disconnect();clearTimeout(timer);travelBusy=false;travelCleanup=null;travelStatus('Item unavailable. Trying next seller…');setTimeout(()=>travelCheapest(confirmDemand,limit,true,next.name,currentSeller,skippedSellers),0);return}}
                finish('Item no longer available. No other seller listing available.');return;
              }}
              finish('Item no longer available. Ctrl+click again for the next cheapest.');
            }};
            const checkFailure=records=>{{
              if(row.classList.contains('expired')||unavailableText(row.textContent)){{failed();return}}
              for(const record of records){{
                const nodes=record.type==='characterData'?[record.target]:[...record.addedNodes];
                if(nodes.some(node=>unavailableText(node.textContent)&&((node.parentElement||node).closest?.('.alert,.error,.notification,.toast,[role="alert"],.resultset')))){{failed();return}}
              }}
            }};
            failureWatch=new MutationObserver(checkFailure);
            failureWatch.observe(document.body,{{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:['class']}});
            let confirmed=false;
            const confirm=()=>{{if(!row.isConnected||confirmed)return;const next=directButton(row,'confirm');if(next){{confirmed=true;next.click()}}}};
            if(confirmDemand){{watch=new MutationObserver(confirm);watch.observe(row,{{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:['disabled']}})}}
            timer=setTimeout(()=>finish(confirmed?'Teleport anyway confirmed':repeated?'Repeated teleport to '+currentSeller+' · item highlighted':'Travel to Hideout requested'),4000);
            travelCleanup=()=>{{watch?.disconnect();failureWatch?.disconnect();clearTimeout(timer)}};
            button.click();
            lastTravelSeller=currentSeller||null;
            if(currentSeller)window.ipc.postMessage('teleported:{id}:'+currentSeller);
            if(repeated){{document.querySelectorAll('.prospero-seller-highlight').forEach(item=>item.classList.remove('prospero-seller-highlight'));row.classList.add('prospero-seller-highlight');row.scrollIntoView({{block:'center',behavior:'smooth'}});travelStatus('Repeated teleport to '+currentSeller+' · item highlighted')}}
            else travelStatus('Teleporting to '+(currentSeller||'seller'));
            travelBusy=false;
            if(confirmDemand)confirm();
          }};
          watch=new MutationObserver(attempt);watch.observe(document.body,{{childList:true,subtree:true,attributes:true,attributeFilter:['disabled']}});
          timer=setTimeout(()=>finish(seller?'No hideout travel available for '+seller:'No priced hideout listing available'),5000);
          attempt();
        }};
        setTimeout(()=>{{if(focused)updateIcon()}},900);
        let lastLive = null;
        let lastUrl = null;
        let lastLeague = null;
        let resultObserver = null;
        let armTimer = null;
        const armResults = () => {{
          if (resultObserver) resultObserver.disconnect();
          clearTimeout(armTimer);
          if (!lastLive) return;
          armTimer=setTimeout(() => {{
            resultObserver=new MutationObserver(records => {{
              if (!lastLive) return;
              let newest=null;
              for(const record of records) for(const node of record.addedNodes) if(node.nodeType===1) {{
                const rows=node.matches(resultSelector)?[node]:[...node.querySelectorAll(resultSelector)];
                if(rows.length)newest=rows[rows.length-1];
              }}
              if(newest) setTimeout(()=>{{
                if(!lastLive)return;
                const imageForItem=itemImage(newest);
                const source=itemSource(imageForItem);
                if(source&&source!==lastIcon){{lastIcon=source;window.ipc.postMessage('icon:{id}:'+source)}}
                const priceNode=newest.querySelector('[data-field="price"], .price, .price-container, [class*="price"]');
                const image=priceNode?.querySelector('.currency-image img');
                const imageFile=decodeURIComponent((image?.src||'').split('/').pop().split('?')[0]).split('.')[0].replaceAll('-',' ').replaceAll('_',' ');
                const currency=[image?.title,image?.alt,imageFile].find(value=>value && !/^orb$/i.test(value.trim())) || '';
                const directText=[...(priceNode?.childNodes||[])].filter(node=>node.nodeType===3).map(node=>node.textContent.trim()).find(value=>/^[0-9][0-9.,]*$/.test(value));
                const amount=directText || (priceNode?.textContent||'').match(/[0-9][0-9.,]*/)?.[0] || '';
                const price=(amount && currency ? amount+' '+currency : (priceNode?.innerText||priceNode?.textContent||'')).trim().slice(0,90);
                const rowId=newest.getAttribute('data-id')||newest.closest('.row[data-id]')?.getAttribute('data-id')||newest.querySelector('.row[data-id]')?.getAttribute('data-id')||'';
                window.ipc.postMessage('ping:{id}:'+JSON.stringify({{price,rowId}}));
              }},80);
            }});
            resultObserver.observe(document.body,{{childList:true,subtree:true}});
          }},800);
        }};
        let lowestTimer=null,lastLowest=null;
        const regularLowest=()=>{{
          const rows=[...document.querySelectorAll('.resultset .row[data-id]:not(.exchange):not(.expired)')];
          const prices=rows.map(listingPrice).filter(Boolean);
          if(!prices.length)return '';
          const currencies=new Set(prices.map(price=>price.currency));
          if(currencies.size>1&&prices.some(price=>!rates[price.currency]))return '';
          prices.sort((a,b)=>a.amount*(currencies.size===1?1:rates[a.currency])-b.amount*(currencies.size===1?1:rates[b.currency]));
          return amountText(prices[0].amount)+' '+prices[0].currency;
        }};
        const scanLowest=()=>{{if(lastLive||!focused)return;const value=regularLowest();if(value!==lastLowest){{lastLowest=value;window.ipc.postMessage('lowest:{id}:'+value)}}}};
        const scheduleLowest=()=>{{clearTimeout(lowestTimer);if(focused&&!lastLive)lowestTimer=setTimeout(scanLowest,180)}};
        let resultRefreshTimer=null;
        const resultRefreshObserver=new MutationObserver(records=>{{
          if(!records.some(record=>{{const target=record.target.nodeType===1?record.target:record.target.parentElement;return target?.closest?.('.resultset,.results')||[...record.addedNodes].some(node=>node.nodeType===1&&(node.matches?.('.resultset,.results')||node.querySelector?.('.resultset,.results')))}}))return;
          clearTimeout(resultRefreshTimer);
          resultRefreshTimer=setTimeout(()=>{{updateIcon();if(focused)renderConversions();scheduleLowest();renderSellers()}},120);
        }});
        resultRefreshObserver.observe(document.body,{{childList:true,subtree:true,attributes:true,attributeFilter:['src','data-src','style','class']}});
        const watchLowest=()=>{{if(focused&&!lastLive)scheduleLowest()}};
        const updateLive = () => {{
          const url=location.origin+location.pathname+location.search+location.hash;
          if(url!==lastUrl){{if(deepActive)stopDeepSearch('Deep Search stopped: search changed');lastUrl=url;lastLowest=null;unavailableListings.clear();lastTravelSeller=null;document.querySelectorAll('.prospero-seller-highlight').forEach(row=>row.classList.remove('prospero-seller-highlight'));window.ipc.postMessage('url:{id}:'+url);scheduleLowest();renderSellers();queueHeaderTrim();}}
          const league=location.pathname.match(/^\/trade(?:2)?\/(?:search|exchange)\/([^/]+)/i)?.[1]||'';
          if(league!==lastLeague){{lastLeague=league;window.ipc.postMessage('league:{id}:'+decodeURIComponent(league));}}
          const live = location.origin==='https://www.pathofexile.com'&&/\/trade(?:2)?\/.*\/live\/?$/i.test(location.pathname);
          if (live !== lastLive) {{ lastLive=live; window.ipc.postMessage('live:{id}:'+(live?'1':'0')); armResults();watchLowest(); }}
        }};
        for (const method of ['pushState','replaceState']) {{
          const original=history[method];
          history[method]=function(...args) {{ const result=original.apply(this,args); updateLive(); return result; }};
        }}
        window.addEventListener('popstate',updateLive);
        window.addEventListener('hashchange',updateLive);
        document.addEventListener('click',() => setTimeout(updateLive,150),true);
        updateLive();
        window.addEventListener('message', e => {{
          if(e.data && e.data.prosperoExpanded !== undefined) {{ focused=e.data.prosperoExpanded; control.textContent=focused?'−':'×'; control.title=focused?'Shrink to grid':'Make tile larger'; watchLowest();if(focused){{updateIcon();renderConversions()}} }}
          if(e.data && e.data.prosperoPinging !== undefined) {{ title.classList.toggle('pinging',e.data.prosperoPinging); title.style.setProperty('--ping-color',e.data.prosperoColor || '#f05252'); }}
          if(e.data && e.data.prosperoRates){{rates=e.data.prosperoRates;if(focused)renderConversions();scheduleLowest();}}
          if(e.data && Number.isInteger(e.data.prosperoDeepPages)&&!deepOverride){{deepPageLimit.value=String(Math.max(1,Math.min(10,e.data.prosperoDeepPages)));updateDeepButton()}}
          if(e.data && Number.isFinite(e.data.prosperoFetchBlocked)){{deepRateBlockedUntil=Date.now()+Math.max(0,e.data.prosperoFetchBlocked)*1000;updateDeepButton()}}
          if(e.data?.prosperoFetchRetry){{deepWaiting=false;deepPageReadyAt=Date.now()-deepPageDelay(deepPagesLoaded)}}
          if(e.data && e.data.prosperoTravel)travelCheapest(!!e.data.prosperoConfirm,e.data.prosperoLimit||null,!!e.data.prosperoSeller,null,e.data.prosperoPreviousSeller||null);
          if(e.data && e.data.prosperoRefresh)refreshSearch();
        }});
        document.addEventListener('click',() => window.ipc.postMessage('ack:{id}'),true);
        document.addEventListener('click', e => {{ if (!focused && e.isTrusted && !e.target.closest('#prospero-control,#prospero-menu,#prospero-address,#prospero-trade-tools,#prospero-sellers')) {{ e.preventDefault(); e.stopPropagation(); window.ipc.postMessage('focus:{id}'); }} }}, true);
        document.addEventListener('keydown', e => {{ if(e.key==='Escape') {{ window.ipc.postMessage('restore:{id}'); }} }}, true);
        document.addEventListener('keydown',e=>{{if(e.key==='Control'&&!e.repeat)window.ipc.postMessage('modifier:{id}:1')}},true);
        document.addEventListener('keyup',e=>{{if(e.key==='Control')window.ipc.postMessage('modifier:{id}:0')}},true);
        window.addEventListener('blur',()=>window.ipc.postMessage('modifier:{id}:0'));
        document.addEventListener('wheel',e=>{{if(e.ctrlKey){{e.preventDefault();window.ipc.postMessage('zoom-step:{id}:'+(e.deltaY<0?'1':'-1'))}}}},{{capture:true,passive:false}});
        document.addEventListener('contextmenu', e => {{
          e.preventDefault(); const old=document.getElementById('prospero-menu'); if(old) old.remove();
          const menu=document.createElement('div'); menu.id='prospero-menu'; menu.style.left=Math.min(e.clientX,innerWidth-135)+'px'; menu.style.top=Math.min(e.clientY,innerHeight-85)+'px';
          for(const [label,command] of [['Reload','reload'],['Close','close']]){{ const b=document.createElement('button');b.textContent=label;b.onclick=()=>{{menu.remove();window.ipc.postMessage(command+':{id}')}};menu.appendChild(b); }}
          document.body.appendChild(menu);
        }});
        document.addEventListener('click',e=>{{const m=document.getElementById('prospero-menu');if(m&&!m.contains(e.target))m.remove()}});
        window.ipc.postMessage('trade-ready:{id}');
      }};
      if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',install,{{once:true}});else install();
    }})();"#)
}

fn suspend_webview(view:&WebView) {
    let _=view.set_visible(false);
    if let Ok(core)=view.webview().cast::<ICoreWebView2_19>() {let _=unsafe{core.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)};}
    if let Ok(core)=view.webview().cast::<ICoreWebView2_3>() {
        let callback=TrySuspendCompletedHandler::create(Box::new(|_,_|Ok(())));
        if let Err(error)=unsafe{core.TrySuspend(&callback)}{eprintln!("Could not suspend WebView2: {error}");}
    }
}

fn resume_webview(view:&WebView) {
    if let Ok(core)=view.webview().cast::<ICoreWebView2_3>() {if let Err(error)=unsafe{core.Resume()}{eprintln!("Could not resume WebView2: {error}");}}
}

impl App {
    fn accept_shortcut_key(&mut self,key:u8) {
        if self.gate_open{return}
        if advance_gate(&mut self.gate_step,&mut self.gate_started,key,Instant::now()){self.gate_open=true;self.update_session_settings();self.save_session_state();}
    }
    fn hide_to_tray(&mut self) {
        if self.tray_hidden{return}
        self.tray_hidden=true;
        self.window.set_visible(false);
        for session in &mut self.sessions {
            session.pinging=false;session.pulse_deadline=None;session.travel_pending=false;
            session.visible_state=None;
            suspend_webview(&session.view);
        }
        suspend_webview(&self.shell);
    }

    fn open_from_tray(&mut self) {
        if self.tray_hidden {
            self.tray_hidden=false;
            resume_webview(&self.shell);
            let _=self.shell.set_visible(true);
            for session in &self.sessions {resume_webview(&session.view);}
            self.window.set_visible(true);
            self.layout();
            self.update_sidebar();
            for session in &self.sessions {self.send_session_rates(session.id);}
        } else {self.window.set_visible(true);}
        self.window.set_minimized(false);
        self.window.set_focus();
    }
    fn new(window: Window, proxy: EventLoopProxy<Command>) -> wry::Result<Self> {
        let mut context = WebContext::new(Some(profile_dir()));
        let shell_html = r##"<!doctype html><html><head><meta name="color-scheme" content="dark"><style>
          *{box-sizing:border-box}html,body{margin:0;width:100%;height:100%;overflow:hidden;background:#15171b;color:#ddd;font-family:Segoe UI,sans-serif}
          @font-face{font-family:'Pirata One';src:url(data:font/ttf;base64,__PIRATA_DATA__) format('truetype');font-display:block}
          #titlebar{position:fixed;inset:0 0 auto;height:72px;z-index:70;display:flex;align-items:center;gap:8px;padding:0 8px 0 4px;background:#1b1d21;border-bottom:1px solid #3b342d;box-shadow:0 2px 12px #0007;user-select:none}
          #title-drag{display:flex;align-items:center;gap:10px;min-width:0;flex:1;height:100%;cursor:default}#app-logo{width:64px;height:64px;object-fit:contain;flex:none;pointer-events:none}#brand-name{font:30px 'Pirata One',Georgia,serif;letter-spacing:.4px;color:#e3c78d;text-shadow:0 1px 3px #000;white-space:nowrap;pointer-events:none}
          .window-button{width:38px;height:34px;flex:none;border:0;border-radius:5px;background:transparent;color:#c9cdd3;cursor:pointer;font:17px Segoe UI,sans-serif}.window-button:hover{background:#363b42;color:#fff}#window-close:hover{background:#a63c3c}.resize-edge{position:fixed;z-index:90;touch-action:none}.resize-edge.side{top:10px;bottom:10px;width:5px;cursor:ew-resize}.resize-edge.horizontal{left:10px;right:10px;height:5px;cursor:ns-resize}.resize-edge.corner{width:10px;height:10px}.resize-edge[data-direction=NorthWest],.resize-edge[data-direction=SouthEast]{cursor:nwse-resize}.resize-edge[data-direction=NorthEast],.resize-edge[data-direction=SouthWest]{cursor:nesw-resize}
          #sign-in-chrome{position:absolute;top:82px;left:10px;height:96px;display:flex;flex-direction:column;gap:4px;color:#cbd0d7;font:11px Segoe UI,sans-serif}#sign-in-chrome[hidden]{display:none}#sign-in-address{width:100%;height:32px;padding:5px 9px;border:1px solid #69717b;border-radius:5px;background:#171b20;color:#f0f2f4;font:13px Segoe UI,sans-serif}#sign-in-chrome p{margin:0;line-height:16px}
          #panel{position:absolute;top:82px;right:10px;bottom:10px;display:flex;flex-direction:column;gap:8px;min-width:150px;transition:transform .22s ease}
          #divider{position:fixed;top:82px;bottom:10px;width:10px;z-index:30;cursor:col-resize;background:transparent;touch-action:none;display:none}#divider::before{content:'';position:absolute;top:0;bottom:0;left:4px;width:2px;background:#41464e;border-radius:2px}#divider:hover::before,#divider.dragging::before{background:#8b7656}body.focused #divider{display:block}#panel.sidebar-collapsed{transform:translateX(calc(100% + 20px));pointer-events:none}#divider.sidebar-collapsed{right:0!important;width:20px;cursor:default}#divider.sidebar-collapsed::before{display:none}#divider-toggle{position:absolute;top:50%;left:15px;transform:translateY(-50%);width:20px;height:92px;padding:0;border:1px solid #a98d62;border-radius:9px;background:#3b342d;color:#f6dcaa;font:22px/88px Segoe UI,sans-serif;cursor:pointer;opacity:0;pointer-events:none;box-shadow:0 2px 8px #0009;transition:opacity .15s,background .15s}#divider.sidebar-collapsed #divider-toggle{left:0}#divider-toggle:hover{background:#675239}#divider:hover #divider-toggle,#divider-toggle:focus-visible{opacity:1;pointer-events:auto}#panel.loadout-mode+#divider #divider-toggle,#panel.shopping-mode+#divider #divider-toggle{display:none}
          #divider:not(.sidebar-collapsed) #divider-toggle{display:none}#divider.sidebar-collapsed:hover #divider-toggle,#divider.sidebar-collapsed #divider-toggle:focus-visible{opacity:1;pointer-events:auto}#panel-toggle{position:absolute;top:50%;left:5px;z-index:2;transform:translateY(-50%);width:20px;height:92px;padding:0;border:1px solid #a98d62;border-radius:9px;background:#3b342d;color:#f6dcaa;font:22px/88px Segoe UI,sans-serif;cursor:pointer;opacity:0;pointer-events:auto;box-shadow:0 2px 8px #0009;transition:opacity .15s,background .15s}#panel-toggle:hover{background:#675239;opacity:1}#panel-toggle:focus-visible{opacity:1}#panel.sidebar-collapsed #panel-toggle,body:not(.focused) #panel-toggle,#panel.loadout-mode #panel-toggle,#panel.shopping-mode #panel-toggle{display:none}
          #options-button{border:1px solid #454b54;border-radius:5px;background:#22262d;color:#c9cdd3;padding:6px 9px;cursor:pointer;font:12px Segoe UI,sans-serif}#options-button:hover{background:#343a43}#options{position:absolute;z-index:75;top:76px;right:10px;width:245px;max-height:calc(100vh - 86px);overflow:auto;padding:12px;border:1px solid #5a626c;border-radius:7px;background:#252a31;box-shadow:0 8px 24px #000a;font:12px Segoe UI,sans-serif}#options[hidden]{display:none}#options label{display:block;margin:9px 0 5px;color:#c8ccd2}#options select,#options input[type=text]{width:100%;padding:6px;background:#15191f;color:#eee;border:1px solid #59616c;border-radius:4px}#travel-hotkey{cursor:pointer}#hotkey-status{margin-top:4px;color:#aeb6c0;font-size:11px}#options .check{display:flex;align-items:center;gap:7px;cursor:pointer}#options .check input{margin:0;accent-color:#b59760}#options .sub{padding-left:15px}#options .sub:has(input:disabled){opacity:.5}#options hr{border:0;border-top:1px solid #4b525c;margin:12px 0}#data-usage{margin-top:10px;color:#aeb6c0}
          #heading{display:flex;align-items:center;justify-content:space-between;font-size:13px;color:#8e959f;padding:2px 4px}#close-all{border:1px solid #6b4343;border-radius:4px;background:#382527;color:#e6b9b9;padding:4px 8px;cursor:pointer;font:11px Segoe UI,sans-serif}#close-all:hover{background:#593035;color:#fff}#rate{font-size:14px;color:#d3b36d;padding:4px}#sessions{overflow-y:auto;overflow-x:hidden;min-width:0;min-height:0;flex:1 1 auto;scrollbar-width:thin;scrollbar-color:#555b63 transparent}
          #sessions::-webkit-scrollbar,#shopping::-webkit-scrollbar,#loadouts::-webkit-scrollbar{width:5px;height:0}#sessions::-webkit-scrollbar:horizontal,#shopping::-webkit-scrollbar:horizontal,#loadouts::-webkit-scrollbar:horizontal{display:none}#sessions::-webkit-scrollbar-track,#shopping::-webkit-scrollbar-track,#loadouts::-webkit-scrollbar-track{background:transparent}#sessions::-webkit-scrollbar-thumb,#shopping::-webkit-scrollbar-thumb,#loadouts::-webkit-scrollbar-thumb{background:#4b515a;border-radius:8px}#sessions::-webkit-scrollbar-thumb:hover,#shopping::-webkit-scrollbar-thumb:hover,#loadouts::-webkit-scrollbar-thumb:hover{background:#887354}
          #game-selector{display:flex;gap:3px;margin-right:8px}#game-selector button{padding:5px 9px;border:1px solid #444b55;border-radius:4px;background:#22262c;color:#b9c0ca;cursor:pointer}#game-selector button.active{border-color:#b99760;background:#373025;color:white}#tabs{display:flex;gap:4px}#tabs button{flex:1;padding:7px;border:1px solid #444b55;border-radius:5px;background:#22262c;color:#b9c0ca;cursor:pointer}#tabs button.active{border-color:#b99760;color:#fff;background:#373025}#tabs button:disabled{color:#737b85;background:#1d2025;border-color:#343941;cursor:not-allowed}#shopping{display:none;min-height:0;flex:1;overflow-y:auto;overflow-x:hidden}#panel.shopping-mode #sessions,#panel.shopping-mode #heading,#panel.shopping-mode #add-actions,#panel.shopping-mode #fetch-budget,#panel.shopping-mode #rate{display:none}#panel.shopping-mode #shopping{display:block}#shopping textarea,#shopping input{width:100%;min-width:0;padding:7px;border:1px solid #505763;border-radius:4px;background:#171b20;color:#eee;font:12px Segoe UI,sans-serif}#shopping textarea{height:75px;resize:vertical}#shopping button{padding:6px 8px;border:1px solid #515b68;border-radius:4px;background:#303640;color:#eee;cursor:pointer}#shopping button:hover{background:#444b55}#shopping .shop-card{padding:8px;margin:7px 0;border:1px solid #414955;border-radius:5px;background:#22262d}#shopping .shop-card.done{opacity:.6}#shopping .shop-card strong{display:block;font-size:13px}#shopping .shop-card small{display:block;color:#aab1bc;margin:4px 0}#shopping .shop-actions{display:flex;gap:4px;flex-wrap:wrap;margin-top:6px}#shopping .shop-form{display:grid;gap:5px;margin:8px 0 12px}#shopping .shop-status{min-height:16px;color:#d3b36d;font-size:11px}#loadouts{display:none;min-height:0;min-width:0;flex:1;overflow-y:auto;overflow-x:hidden}#panel.loadout-mode #sessions,#panel.loadout-mode #heading,#panel.loadout-mode #add-actions,#panel.loadout-mode #fetch-budget{display:none}#panel.loadout-mode #loadouts{display:block}#loadout-form{display:grid;grid-template-columns:1fr 45px 44px;gap:5px;margin:7px 0}#loadout-form input,#loadout-form select,#loadout-filter{min-width:0;padding:7px;border:1px solid #505763;border-radius:4px;background:#171b20;color:#eee}#loadout-category,#loadout-form select,#loadout-picks{grid-column:span 3}#loadout-picks{display:none;max-height:140px;overflow:auto;font-size:11px}#loadout-picks label{display:block;padding:2px 0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}#loadout-form button{grid-column:span 3;padding:8px;border:1px solid #8f784f;border-radius:4px;background:#393123;color:#eee;cursor:pointer}.loadout-card{padding:9px;margin:8px 0;border:1px solid #414955;border-left:4px solid var(--loadout-color);border-radius:5px;background:#22262d}.loadout-card strong{font-size:13px}.loadout-card small{display:block;color:#aab1bc;margin:4px 0 8px}.loadout-actions{display:flex;gap:5px}.loadout-actions button{flex:1;padding:5px;border:1px solid #515b68;border-radius:4px;background:#303640;color:#eee;cursor:pointer}
          .session-line{display:flex;align-items:flex-start;gap:6px;margin-bottom:8px}.item-icon{width:30px;height:30px;flex:none;object-fit:contain;border-radius:4px;background:#0e1115}.session-stack{flex:1;min-width:0}.row{display:flex;min-width:0;align-items:center;gap:3px;border:1px solid #343942;border-radius:5px;background:#202329;min-height:38px}.session-meta{padding:4px 7px 0;color:#9ba3ad;font-size:11px;line-height:16px}.session-meta div{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.session-meta strong{color:#d9dde2;font-weight:500}.fetch-state{display:block;margin-top:2px;font-size:10px;color:#88929d}.fetch-state.next{color:#d3b36d}.fetch-state.slowed{color:#df9380}
          .row.active{border-color:#9d875a;background:#2e2a24}.select{flex:1;min-width:0;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;padding:9px;border:0;background:transparent;color:#eee;cursor:pointer;font:13px Segoe UI,sans-serif}
          .queued{opacity:.7;border-style:dashed}.queue-status{flex:none;color:#b99760;font:11px Segoe UI,sans-serif;padding:0 7px}.unread{background:#b73c3c;color:#fff;border-radius:10px;min-width:17px;padding:2px 5px;text-align:center;font:700 11px Segoe UI,sans-serif;white-space:nowrap}.live{color:#f05252;font:700 11px Segoe UI,sans-serif;white-space:nowrap;margin-left:5px}
          @keyframes pingPulse{0%,100%{background:#202329}50%{background:color-mix(in srgb,var(--ping-color,#f05252) 48%,#202329)}}
          .row.pinging{animation:pingPulse 2.8s ease-in-out infinite;animation-delay:var(--pulse-offset,0ms)}
          .small{width:27px;height:27px;border:0;background:transparent;color:#9ba2ab;cursor:pointer;font:18px Segoe UI,sans-serif}.small:hover,.select:hover{color:white;background:#383d45}
          #menu{position:fixed;z-index:50;width:max-content;min-width:230px;max-width:calc(100vw - 16px);box-sizing:border-box;white-space:nowrap;max-height:min(70vh,440px);overflow:auto;padding:6px;border:1px solid #747b86;border-radius:6px;background:#252a31;box-shadow:0 8px 24px #000a}#menu[hidden]{display:none}#menu button,#menu .color-option{display:flex;justify-content:space-between;align-items:center;position:relative;width:100%;padding:8px;border:0;background:transparent;color:#e7e7e7;text-align:left;cursor:pointer;font:13px Segoe UI,sans-serif}#menu button{gap:20px}#menu button span{flex:none}#menu button:hover,#menu .color-option:hover{background:#3c434d}#menu .selected{color:#f0ce82}#menu .separator{height:1px;background:#555d67;margin:5px 2px}#menu input[type=color]{position:absolute;inset:0;width:100%;height:100%;opacity:0;cursor:pointer}#menu input[type=text]{width:100%;padding:7px;background:#15191f;border:1px solid #747b86;border-radius:4px;color:#eee}#menu .hint{padding:6px 8px;color:#aeb6c0;font:11px Segoe UI,sans-serif}
          #sound-browser{position:absolute;z-index:40;top:82px;right:10px;bottom:10px;display:flex;flex-direction:column;gap:8px;padding:10px;border:1px solid #555d67;border-radius:7px;background:#1d2127;box-shadow:0 8px 24px #000a}#sound-browser[hidden]{display:none}
          #sound-filter{width:100%;padding:8px;border:1px solid #4c535e;border-radius:5px;background:#12161b;color:#eee;outline:none}#sound-filter:focus{border-color:#a48a60}
          #browser-head{display:flex;justify-content:space-between;align-items:center;font-size:14px;font-weight:600}#browser-close{border:0;background:transparent;color:#bbb;font-size:22px;cursor:pointer}#browser-content{overflow:auto;min-height:0;flex:1}#browser-content h4{margin:14px 2px 7px;color:#aeb6c0;font-size:11px;text-transform:uppercase}#browser-content h4:first-child{margin-top:0}.sound-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(115px,1fr));gap:7px}.sound-tile{display:flex;align-items:center;gap:5px;min-width:0;min-height:53px;padding:6px;border:1px solid #414751;border-radius:5px;background:#292e36;color:#eee;cursor:pointer}.sound-tile:hover{background:#373e48}.sound-tile.selected{border-color:#d3aa65}.sound-name{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:11px;text-align:left}.preview{width:28px;height:28px;flex:none;border:1px solid #626a75;border-radius:4px;background:#20252c;color:white;cursor:pointer}.preview:hover{background:#4a535f}.favorite-star{color:#e9bb60}
          #add-actions{display:flex;gap:8px;width:100%;flex:none}#add-actions button{flex:1;min-width:0;height:76px;border:1px dashed #50545c;border-radius:8px;background:#202329;color:#aeb5c0;font-size:32px;cursor:pointer}#add-actions button:hover{background:#30343b;color:white}#add-url{position:relative}#add-url span{display:block;font-size:11px;line-height:10px}#fetch-budget{flex:none;padding:10px 12px;border:1px solid #3e444c;border-radius:8px;background:#1e2228;color:#aab1ba;font:12px Segoe UI,sans-serif;transition:color .3s,border-color .3s,box-shadow .3s;cursor:help}#fetch-budget .fetch-heading{display:flex;justify-content:space-between;gap:8px;align-items:baseline}#fetch-budget strong{font-size:17px;color:#7f8792;font-variant-numeric:tabular-nums}#fetch-budget .fetch-track{height:5px;margin-top:7px;border-radius:10px;background:#343b44;overflow:hidden}#fetch-budget .fetch-fill{height:100%;width:calc(var(--heat,0)*100%);background:linear-gradient(90deg,#717983,#bd4b41,#8b101b);border-radius:10px;transition:width .3s}#fetch-budget.hot{border-color:#8d3036;box-shadow:0 0 14px #a3193d88}#fetch-budget .fetch-queue{margin-top:5px;font-size:10px;color:#939ba5}
          body.empty #panel{left:0;right:0;top:82px;bottom:0;width:auto!important;align-items:center;justify-content:center}body.empty #add-actions{align-self:center;width:min(320px,calc(100vw - 40px))}body.empty #heading,body.empty #sessions,body.empty #rate,body.empty #fetch-budget{display:none}body.empty #panel.loadout-mode,body.empty #panel.shopping-mode{align-items:stretch;justify-content:flex-start;width:min(600px,calc(100% - 24px))!important}body.empty #panel.loadout-mode #rate{display:block}
          body.overview #panel{left:50%;right:auto;transform:translateX(-50%);width:min(600px,calc(100% - 24px))!important}
          body.overview #sound-browser{left:50%;right:auto;transform:translateX(-50%);width:min(600px,calc(100% - 24px))!important}
          #extension-invite{position:fixed;z-index:85;left:50%;top:50%;bottom:auto;transform:translate(-50%,-50%);width:min(360px,calc(100vw - 32px));padding:15px 17px;border:1px solid #59677a;border-radius:10px;background:#242c38;box-shadow:0 8px 28px #000b;font:13px Segoe UI,sans-serif}#extension-invite[hidden],#extension-picker[hidden]{display:none}#extension-invite strong{display:block;color:#f3d39a;font-size:14px}#extension-invite p{margin:7px 0 12px;color:#d3d9e1;line-height:1.4}#extension-invite button,#extension-picker button{border:1px solid #667689;border-radius:6px;padding:7px 11px;background:#344252;color:#f4f5f7;cursor:pointer}#extension-invite .primary,#extension-picker .primary{border-color:#d2a967;background:#aa8050;color:#111820;font-weight:600}#extension-invite .quiet{margin-left:6px;background:transparent;color:#bac3cf}
          #extension-picker{position:fixed;z-index:86;inset:0;display:grid;place-items:center;background:#090d13b8}#extension-picker .card{width:min(520px,calc(100vw - 30px));padding:24px;border:1px solid #66717f;border-radius:12px;background:#242b35;box-shadow:0 14px 40px #000c}#extension-picker h2{margin:0 0 7px;color:#f0d09a;font-size:20px}#extension-picker p{color:#c8d1dc;line-height:1.45}#extension-picker .choices{display:flex;gap:12px;margin:18px 0}#extension-picker .browser-choice{flex:1;display:flex;align-items:center;justify-content:center;flex-direction:column;gap:8px;min-height:140px;font-size:14px}#extension-picker svg{width:66px;height:66px}#extension-picker .both{display:block;margin:10px 0 18px;color:#c8d1dc;font-size:12px}#extension-picker .both input{accent-color:#b99760}#extension-picker .footnote{font-size:11px;color:#aeb7c3}
        </style></head><body class="empty"><div id="titlebar"><div id="title-drag"><img id="app-logo" src="data:image/png;base64,__LOGO_DATA__" alt=""><span id="brand-name">Prospero</span></div><div id="game-selector"><button id="poe1-button" class="active">PoE1</button><button id="poe2-button">PoE2</button></div><button id="options-button" title="Options">⚙ Options</button><button id="window-minimize" class="window-button" title="Minimize">−</button><button id="window-maximize" class="window-button" title="Maximize">□</button><button id="window-close" class="window-button" title="Close">×</button></div><div class="resize-edge horizontal" data-direction="North" style="top:0"></div><div class="resize-edge horizontal" data-direction="South" style="bottom:0"></div><div class="resize-edge side" data-direction="West" style="left:0"></div><div class="resize-edge side" data-direction="East" style="right:0"></div><div class="resize-edge corner" data-direction="NorthWest" style="top:0;left:0"></div><div class="resize-edge corner" data-direction="NorthEast" style="top:0;right:0"></div><div class="resize-edge corner" data-direction="SouthWest" style="bottom:0;left:0"></div><div class="resize-edge corner" data-direction="SouthEast" style="bottom:0;right:0"></div><div id="sign-in-chrome" hidden><input id="sign-in-address" type="url" aria-label="Current page address" spellcheck="false" autocomplete="off"><p>Verify that this is the legitimate URL before signing in.</p><p>WebView2 stores this site’s cookies locally in Prospero’s profile. The trade site connects to GGG; Prospero fetches GGG exchange rates and trade stats for imports, and checks GitHub for updates.</p></div><div id="panel"><div id="rate" title="Last completed exchange hour">1d : —c</div><div id="tabs"><button id="sessions-tab" class="active">Sessions</button><button id="loadouts-tab">Loadouts</button><button id="shopping-tab">Shopping</button></div><div id="heading"><span>Trade sessions</span><button id="close-all" title="Close all open and queued trades">Close all</button></div><div id="sessions"></div><div id="shopping"><div id="shopping-toolbar"><div id="shopping-import-wrap"><button id="shopping-import-toggle" type="button" aria-expanded="false">Import <span id="shopping-import-arrow">▾</span></button><div id="shopping-import-menu" hidden><button type="button" data-import="pob">PoB / pobb.in</button><button type="button" data-import="better">PoE Better Trading</button><button type="button" disabled title="Coming soon">Prospero</button></div></div><button id="shopping-add-toggle" type="button">+ Add Item</button><button id="shopping-folder-create" type="button">+ Folder</button></div><div id="shopping-global-status" role="status"></div><div class="shop-form" id="shopping-pob-form" hidden><div class="shop-form-head"><strong>Import Path of Building</strong><button type="button" class="shop-form-close" aria-label="Close Path of Building import">×</button></div><input id="pob-name" type="text" maxlength="80" placeholder="Import name (optional; PoB Import N by default)" aria-label="PoB import name"><textarea id="pob-code" placeholder="Paste a PoB/PoB2 code or pobb.in link, or load XML"></textarea><input id="pob-file" type="file" accept=".xml,.txt,.pob"><input id="shopping-league" placeholder="Trade league (current league by default)"><button id="import-pob">Import equipped items</button><div id="shopping-status" class="shop-status"></div></div><div class="shop-form" id="shopping-better-form" hidden><div class="shop-form-head"><strong>Import Better Trading</strong><button type="button" class="shop-form-close" aria-label="Close Better Trading import">×</button></div><textarea id="better-code" placeholder="Paste Better Trading export code(s), or load a TXT file"></textarea><input id="better-file" type="file" accept=".txt"><button id="import-better">Import saved searches</button><div class="shop-status" id="better-status"></div></div><div class="shop-form" id="shopping-add-form" hidden><div class="shop-form-head"><strong>Add trade link</strong><button type="button" class="shop-form-close" aria-label="Close Add Item">×</button></div><input id="shopping-title" placeholder="Item name"><input id="shopping-url" type="url" placeholder="Official PoE trade search URL"><select id="shopping-add-folder" aria-label="Destination folder"><option value="">Top level</option></select><button id="shopping-add">Add to list</button></div><div id="shopping-list"></div></div><div id="loadouts"><div id="loadout-form"><input id="loadout-name" placeholder="Loadout name" maxlength="80"><input id="loadout-icon" placeholder="Icon" maxlength="4" value="⚔"><input id="loadout-color" type="color" value="#b99760"><input id="loadout-category" placeholder="Category (e.g. Maps)" maxlength="50"><select id="loadout-scope"><option value="all">Save all open sessions</option><option value="selected">Save current search</option><option value="picked">Save checked searches</option></select><div id="loadout-picks"></div><button id="save-loadout">Save loadout</button></div><input id="loadout-filter" type="search" placeholder="Filter loadouts or categories" style="width:100%"><div id="loadout-list"></div></div><div id="add-actions"><button id="add" title="New trade session" aria-label="New trade session">+</button>__PRICE_BUTTON__<button id="add-url" title="New session from web URL" aria-label="New session from web URL">+<span>URL</span></button></div><div id="fetch-budget" title="Grinding Gear Games limits trade fetch requests by IP address. Prospero follows the server's rate-limit headers across all searches and queues requests when the shared allowance is low. Other browsers on the same IP use the same server allowance."><div class="fetch-heading"><span>Current Rate per Minute</span><strong id="fetch-count">0 / 20</strong></div><div class="fetch-track"><div class="fetch-fill"></div></div><div class="fetch-queue" id="fetch-queue">No fetches waiting</div></div></div><div id="divider" title="Drag to resize sessions"><button id="divider-toggle" type="button" title="Collapse sessions" aria-label="Collapse sessions">›</button></div><div id="options" hidden><strong>Options</strong><label for="default-game">Open on launch</label><select id="default-game"><option value="poe1">PoE1</option><option value="poe2">PoE2</option></select><label for="startup-source">Startup sessions</label><select id="startup-source"><option value="last">Last Session</option><option value="loadout">Loadout</option></select><select id="startup-loadout" aria-label="Startup loadout" hidden></select><label for="deep-search-pages">Deep Search default pages</label><select id="deep-search-pages" aria-label="Default total pages for Deep Search"></select><div class="hint">Up to 10 total pages per search, including the first. Each trade can use its own limit.</div><label for="travel-hotkey">Teleport active trade hotkey</label><input id="travel-hotkey" type="text" readonly value="Ctrl+Shift+T" title="Click, then press a shortcut with Ctrl, Shift, or Alt"><div id="hotkey-status" class="hint">Click and press a new shortcut.</div><label for="notification-mode">Notifications</label><select id="notification-mode"><option value="sound-flash">Sound + flash</option><option value="flash">Flash only</option><option value="sound">Ping only</option></select><label for="notification-cooldown">Notification cooldown</label><select id="notification-cooldown"><option value="0">None</option><option value="5">5 seconds</option><option value="10">10 seconds</option><option value="15">15 seconds</option><option value="30">30 seconds</option><option value="60">1 minute</option><option value="120">2 minutes</option><option value="300">5 minutes</option></select><label for="close-behavior">Closing behavior</label><select id="close-behavior"><option value="tray">To tray</option><option value="exit">Close program</option></select><label class="check"><input id="always-on-top" type="checkbox">Always on top</label><hr><label class="check"><input id="keep-sessions" type="checkbox">Restore trade sessions on launch</label><label class="check sub"><input id="restart-live" type="checkbox">Restart live searches automatically</label><label class="check sub"><input id="only-live" type="checkbox">Keep only live searches</label><hr><label class="check"><input id="teleport-anyway" type="checkbox">Teleport anyway if in demand</label><hr><label for="retention">Keep GGG exchange data</label><select id="retention"><option value="0">Don't keep on disk</option><option value="1">1 hour</option><option value="24">24 hours</option><option value="168">7 days</option><option value="720">30 days</option></select><div id="data-usage">Stored snapshots: 0 · 0 B</div><hr><button id="extension-settings" type="button">Browser extension…</button></div><div id="menu" hidden></div><div id="sound-browser" hidden><div id="browser-head"><span>Choose ping sound</span><button id="browser-close" title="Close">×</button></div><input id="sound-filter" type="search" placeholder="Find a sound…"><div id="browser-content"></div></div>
<div id="extension-invite" hidden><strong>Open trade links in Prospero</strong><p>A small browser extension can send PoE trade searches here. It asks before opening each link unless you choose automatic opening.</p><button id="extension-invite-choose" class="primary">Choose browser</button><button id="extension-invite-later" class="quiet">Don't show again</button></div>
<div id="extension-picker" hidden><div class="card"><h2>Choose your browser</h2><p>Choose a browser for the Prospero trade-link extension.</p><div class="choices">
<button class="browser-choice" id="extension-chromium" aria-label="Brave, Chrome, and Edge"><svg viewBox="0 0 64 64" role="img" aria-label="Blue Chromium icon"><circle cx="32" cy="32" r="29" fill="#2477cc"/><path d="M32 3a29 29 0 0 1 25 14H31L20 38 7 16A29 29 0 0 1 32 3Z" fill="#55aff1"/><path d="M57 17a29 29 0 0 1-25 44L45 38 31 17Z" fill="#16599f"/><circle cx="32" cy="32" r="13" fill="#d6efff"/><circle cx="32" cy="32" r="9" fill="#348cd5"/></svg><span>Brave · Chrome · Edge</span></button>
<button class="browser-choice" id="extension-firefox" aria-label="Firefox"><svg viewBox="0 0 64 64" role="img" aria-label="Firefox icon"><circle cx="32" cy="33" r="26" fill="#422a91"/><path d="M47 12c-1 9-7 12-8 16 7 2 12 8 11 16-2 11-12 17-23 15C15 57 8 48 8 36c0-9 5-16 13-20-2 6 0 11 4 13 1-12 8-20 22-17Z" fill="#fa7a29"/><path d="M45 8c-1 8-4 13-9 17 9 1 14 9 11 17-3 8-12 12-20 9 9 0 15-7 13-14-2-6-9-8-14-5 2-12 7-19 19-24Z" fill="#ffd05b"/></svg><span>Firefox</span></button>
</div><label class="both"><input type="checkbox" id="extension-both"> Open setup for both browsers</label><button id="extension-picker-close">Close</button></div></div><script>
          const defaultGame=document.getElementById('default-game');window.setDefaultGame=game=>defaultGame.value=game;defaultGame.onchange=()=>window.ipc.postMessage('default-game:0:'+defaultGame.value);
          const signInChrome=document.getElementById('sign-in-chrome'),signInAddress=document.getElementById('sign-in-address');
          let signInSession=0;
          window.setSignInAddress=(url,id)=>{signInChrome.hidden=!url;signInSession=id;if(url&&document.activeElement!==signInAddress)signInAddress.value=url};
          signInAddress.onkeydown=e=>{if(e.key==='Enter'&&signInSession){window.ipc.postMessage('navigate:'+signInSession+':'+signInAddress.value.trim());signInAddress.blur()}};
          const list=document.getElementById('sessions');
          window.setGame=game=>{for(const key of ['poe1','poe2'])document.getElementById(key+'-button').classList.toggle('active',key===game)};
          for(const key of ['poe1','poe2'])document.getElementById(key+'-button').onclick=()=>window.ipc.postMessage('switch-game:0:'+key);
          const titleDrag=document.getElementById('title-drag');
          titleDrag.onpointerdown=e=>{if(e.button===0)window.ipc.postMessage('window-drag:0')};
          titleDrag.ondblclick=()=>window.ipc.postMessage('window-maximize:0');
          for(const [id,command] of [['window-minimize','window-minimize'],['window-maximize','window-maximize'],['window-close','window-close']])document.getElementById(id).onclick=()=>window.ipc.postMessage(command+':0');
          for(const edge of document.querySelectorAll('.resize-edge'))edge.onpointerdown=e=>{if(e.button===0)window.ipc.postMessage('window-resize:0:'+edge.dataset.direction)};
          window.setMaximized=value=>{const button=document.getElementById('window-maximize');button.textContent=value?'❐':'□';button.title=value?'Restore':'Maximize'};
          const panel=document.getElementById('panel'),loadoutList=document.getElementById('loadout-list');let loadouts=[],activeSession=null;
          const shellPopupLayers=new Set();
          const setShellPopupLayer=(name,open)=>{if(open)shellPopupLayers.add(name);else shellPopupLayers.delete(name);window.ipc.postMessage('shell-popup:0:'+(shellPopupLayers.size?'1':'0'))};
          const appDialog=(kind,message,initial='')=>new Promise(resolve=>{
            const previous=document.activeElement;setShellPopupLayer('app-dialog',true);
            const overlay=document.createElement('div');overlay.setAttribute('role','dialog');overlay.setAttribute('aria-modal','true');overlay.setAttribute('aria-label',message);overlay.style.cssText='position:fixed;inset:0;z-index:400;display:grid;place-items:center;padding:18px;background:#000c';
            const box=document.createElement('div');box.style.cssText='width:min(410px,100%);padding:18px;border:1px solid #a58a61;border-radius:9px;background:#242a32;color:#edf0f3;box-shadow:0 16px 42px #000b;font:13px Segoe UI,sans-serif';
            const text=document.createElement('p');text.textContent=message;text.style.cssText='margin:0 0 14px;line-height:1.45;white-space:pre-wrap';box.appendChild(text);
            let input;if(kind==='prompt'){input=document.createElement('input');input.type='text';input.value=initial;input.setAttribute('aria-label',message);input.style.cssText='box-sizing:border-box;width:100%;padding:8px;border:1px solid #68727e;border-radius:5px;background:#151a20;color:#fff;font:13px Segoe UI,sans-serif';box.appendChild(input)}
            const actions=document.createElement('div');actions.style.cssText='display:flex;justify-content:flex-end;gap:8px;margin-top:16px';
            const finish=value=>{overlay.remove();setShellPopupLayer('app-dialog',false);previous?.focus?.();resolve(value)};
            if(kind!=='alert'){const cancel=document.createElement('button');cancel.textContent='Cancel';cancel.onclick=()=>finish(kind==='confirm'?false:null);actions.appendChild(cancel)}
            const accept=document.createElement('button');accept.textContent=kind==='confirm'?'Confirm':'OK';accept.onclick=()=>finish(kind==='prompt'?input.value:true);actions.appendChild(accept);
            for(const button of actions.children)button.style.cssText='padding:7px 12px;border:1px solid #77808c;border-radius:5px;background:#343e49;color:#fff;cursor:pointer';accept.style.cssText+=';border-color:#c6a36c;background:#785d38';
            box.appendChild(actions);overlay.appendChild(box);overlay.onclick=event=>{if(event.target===overlay)finish(kind==='confirm'?false:null)};overlay.onkeydown=event=>{if(event.key==='Escape'){event.preventDefault();finish(kind==='confirm'?false:null)}else if(event.key==='Enter'){event.preventDefault();accept.click()}};document.body.appendChild(overlay);(input||accept).focus();if(input)input.select();
          });
          const folderDeleteDialog=name=>new Promise(resolve=>{
            setShellPopupLayer('folder-delete',true);
            const overlay=document.createElement('div');overlay.setAttribute('role','dialog');overlay.setAttribute('aria-modal','true');overlay.setAttribute('aria-label','Delete '+name);overlay.style.cssText='position:fixed;inset:0;z-index:400;display:grid;place-items:center;padding:18px;background:#000c';
            const box=document.createElement('div');box.style.cssText='width:min(420px,100%);padding:18px;border:1px solid #a58a61;border-radius:9px;background:#242a32;color:#edf0f3;box-shadow:0 16px 42px #000b;font:13px Segoe UI,sans-serif';
            const heading=document.createElement('strong');heading.textContent='Delete '+name+'?';heading.style.cssText='display:block;margin-bottom:14px;font-size:15px';box.appendChild(heading);
            const finish=value=>{overlay.remove();setShellPopupLayer('folder-delete',false);resolve(value)};
            for(const [label,value,detail] of [['Keep contents','keep','Move items and subfolders up one level'],['Delete everything','all','Delete this folder, its items, and all subfolders']]){const button=document.createElement('button');button.type='button';button.style.cssText='display:block;width:100%;margin:7px 0;padding:10px;border:1px solid #6d7682;border-radius:6px;background:#343e49;color:#fff;text-align:left;cursor:pointer';button.textContent=label;const small=document.createElement('small');small.textContent=detail;small.style.cssText='display:block;margin-top:3px;color:#bac3ce';button.appendChild(small);button.onclick=()=>finish(value);box.appendChild(button)}
            const cancel=document.createElement('button');cancel.textContent='Cancel';cancel.style.cssText='margin-top:9px;padding:7px 12px;border:1px solid #77808c;border-radius:5px;background:#343e49;color:#fff;cursor:pointer';cancel.onclick=()=>finish(null);box.appendChild(cancel);overlay.appendChild(box);overlay.onclick=event=>{if(event.target===overlay)finish(null)};overlay.onkeydown=event=>{if(event.key==='Escape')finish(null)};document.body.appendChild(overlay);cancel.focus();
          });
          const generalReportButton=document.createElement('button');generalReportButton.id='general-report-button';generalReportButton.type='button';generalReportButton.textContent='Report';generalReportButton.title='Report a feature that is not working';generalReportButton.style.cssText='position:fixed;right:12px;bottom:12px;z-index:120;padding:5px 9px;border:1px solid #e48282;border-radius:5px;background:#a32d35;color:#fff;font:700 11px Segoe UI,sans-serif;box-shadow:0 2px 8px #000a;cursor:pointer';document.body.appendChild(generalReportButton);
          generalReportButton.onclick=()=>{
            if(document.getElementById('general-report-dialog'))return;
            setShellPopupLayer('general-report',true);
            const overlay=document.createElement('div');overlay.id='general-report-dialog';overlay.setAttribute('role','dialog');overlay.setAttribute('aria-modal','true');overlay.setAttribute('aria-label','Report a problem');overlay.style.cssText='position:fixed;inset:0;z-index:220;background:#000d;display:flex;align-items:center;justify-content:center;padding:18px';
            const panel=document.createElement('div');panel.style.cssText='width:min(470px,100%);padding:18px;border:1px solid #bb6969;border-radius:9px;background:#20262d;color:#e9edf1;box-shadow:0 18px 44px #000b;font:13px Segoe UI,sans-serif';
            const heading=document.createElement('h2');heading.textContent='Report a problem';heading.style.cssText='margin:0 0 9px;color:#f3c0c0;font-size:18px';panel.appendChild(heading);
            const hint=document.createElement('p');hint.textContent='Describe what is not working. Your message, app version, and selected PoE game are sent to the report collector.';hint.style.cssText='margin:0 0 12px;line-height:1.4;color:#cbd2db';panel.appendChild(hint);
            const input=document.createElement('textarea');input.placeholder='What happened? What did you expect?';input.setAttribute('aria-label','Problem description');input.style.cssText='width:100%;height:130px;resize:vertical;padding:9px;border:1px solid #68717d;border-radius:5px;background:#151a20;color:#fff;font:13px Segoe UI,sans-serif';panel.appendChild(input);
            const count=document.createElement('div');count.textContent='0 / 512';count.style.cssText='text-align:right;color:#aeb6c0;font-size:11px';input.oninput=()=>{if([...input.value].length>512)input.value=[...input.value].slice(0,512).join('');count.textContent=[...input.value].length+' / 512';status.textContent=''};panel.appendChild(count);
            const status=document.createElement('p');status.setAttribute('role','status');status.style.cssText='min-height:18px;margin:7px 0;color:#f0a0a0;font-size:12px';panel.appendChild(status);
            const actions=document.createElement('div');actions.style.cssText='display:flex;justify-content:flex-end;gap:8px';const cancel=document.createElement('button');cancel.textContent='Close';const send=document.createElement('button');send.textContent='Send report';for(const button of [cancel,send])button.style.cssText='padding:7px 11px;border:1px solid #697586;border-radius:5px;background:#354150;color:#fff;cursor:pointer';send.style.cssText+=';border-color:#df8181;background:#a32d35';const close=()=>{overlay.remove();setShellPopupLayer('general-report',false);window.generalReportDone=null};cancel.onclick=close;overlay.onclick=e=>{if(e.target===overlay)close()};send.onclick=()=>{const message=input.value.trim();if(!message||[...message].length>512){status.textContent='Enter up to 512 characters';return}send.disabled=true;status.textContent='Sending…';window.ipc.postMessage('general-report:0:'+JSON.stringify({message}))};window.generalReportDone=result=>{send.disabled=false;if(result.ok){status.textContent='Report sent. Thank you.';status.style.color='#a4d7a5';send.disabled=true;input.disabled=true}else{status.textContent=result.message||'Could not send report';status.style.color='#f0a0a0'}};actions.append(cancel,send);panel.appendChild(actions);overlay.appendChild(panel);document.body.appendChild(overlay);input.focus();
          };
          const shoppingTab=document.getElementById('shopping-tab');shoppingTab.title='Shopping list';
          const shoppingUiStyle=document.createElement('style');shoppingUiStyle.textContent='#shopping .shop-form[hidden],#shopping-import-menu[hidden]{display:none}#shopping .shop-form select{width:100%;padding:7px;border:1px solid #505763;border-radius:4px;background:#171b20;color:#eee;font:12px Segoe UI,sans-serif}#shopping-toolbar{position:sticky;top:0;z-index:12;display:flex;gap:5px;align-items:center;padding:5px 0;background:#15171b}#shopping-toolbar button{padding:7px 9px;border:1px solid #756348;border-radius:5px;background:#383026;color:#f3e1c4;font:600 11px Segoe UI,sans-serif;cursor:pointer;white-space:nowrap}#shopping-toolbar button:hover{background:#54452f}#shopping-import-wrap{position:relative}#shopping-import-menu{position:absolute;top:100%;left:0;z-index:15;width:160px;padding:4px;border:1px solid #7f6b4b;border-radius:5px;background:#252a31;box-shadow:0 6px 16px #000b}#shopping-import-menu button{display:block;width:100%;margin:2px 0;text-align:left}#shopping-import-menu button:disabled{opacity:.45;cursor:not-allowed}#shopping .shop-row-dragging{opacity:.45}#shopping .shop-drop-before{box-shadow:0 -3px 0 #dfa957!important}#shopping .shop-drop-inside{outline:2px solid #dfa957}#shopping-root-drop{padding:8px;margin:8px 0;border:1px dashed #626b77;border-radius:5px;color:#aeb6c0;font-size:11px;text-align:center}';document.head.appendChild(shoppingUiStyle);
          shoppingUiStyle.textContent+='#panel.shopping-mode #shopping{display:flex;flex-direction:column;overflow:hidden}#shopping-list{flex:1;min-height:0;overflow-y:auto;overflow-x:hidden}#shopping-list::-webkit-scrollbar{width:5px}#shopping-list::-webkit-scrollbar-thumb{background:#4b515a;border-radius:8px}#shopping-toolbar{position:relative;top:auto;flex:none;padding:6px 0 8px;border-bottom:1px solid #41464e;box-shadow:0 3px 8px #0002}#shopping-import-menu{top:100%;bottom:auto}#shopping .shop-form{position:relative;flex:none;max-height:min(52vh,450px);overflow-y:auto;padding:12px;margin:9px 0;border:1px solid #59616a;border-radius:9px;background:linear-gradient(#252b32,#20262d);box-shadow:inset 0 1px 0 #ffffff12,0 3px 9px #0005}#shopping .shop-form-head{display:flex;align-items:center;gap:8px}#shopping .shop-form-head strong{flex:1;color:#e9d4ad}#shopping .shop-form-head .shop-form-close{width:25px;height:25px;padding:0;border:1px solid #69717d;border-radius:5px;background:#343b44;color:#dce1e7;font-size:17px;line-height:20px}#shopping-global-status{min-height:0;flex:none;color:#d3b36d;font-size:11px}#shopping-global-status:empty{display:none}';
          const instantTip=document.createElement('div');instantTip.hidden=true;instantTip.style.cssText='position:fixed;z-index:1000;max-width:280px;padding:5px 7px;border:1px solid #806c4f;border-radius:4px;background:#252a31;color:#f3e6d1;box-shadow:0 3px 12px #000a;font:11px Segoe UI,sans-serif;line-height:1.3;pointer-events:none';document.body.appendChild(instantTip);
          let tippedButton=null;const hideInstantTip=()=>{instantTip.hidden=true;tippedButton=null};document.addEventListener('pointerover',event=>{const button=event.target.closest?.('button');if(!button)return;const title=button.getAttribute('title');if(title){button.dataset.instantTip=title;button.removeAttribute('title');if(!button.hasAttribute('aria-label'))button.setAttribute('aria-label',title)}const tip=button.dataset.instantTip;if(!tip)return;tippedButton=button;instantTip.textContent=tip;instantTip.hidden=false;const rect=button.getBoundingClientRect();instantTip.style.left=Math.max(6,Math.min(rect.left,innerWidth-instantTip.offsetWidth-6))+'px';instantTip.style.top=(rect.bottom+instantTip.offsetHeight+6<innerHeight?rect.bottom+5:Math.max(5,rect.top-instantTip.offsetHeight-5))+'px'},true);document.addEventListener('pointerout',event=>{if(tippedButton&&event.target.closest?.('button')===tippedButton&&!tippedButton.contains(event.relatedTarget))hideInstantTip()},true);document.addEventListener('pointerdown',hideInstantTip,true);document.addEventListener('scroll',hideInstantTip,true);window.addEventListener('blur',hideInstantTip);
          const importToggle=document.getElementById('shopping-import-toggle'),importMenu=document.getElementById('shopping-import-menu');importToggle.onclick=()=>{importMenu.hidden=!importMenu.hidden;importToggle.setAttribute('aria-expanded',String(!importMenu.hidden));document.getElementById('shopping-import-arrow').textContent=importMenu.hidden?'▾':'▴'};const closeImportMenu=()=>{importMenu.hidden=true;importToggle.setAttribute('aria-expanded','false');document.getElementById('shopping-import-arrow').textContent='▾'};
          const shoppingForms=['shopping-pob-form','shopping-better-form','shopping-add-form'].map(id=>document.getElementById(id));const shoppingPanel=document.getElementById('shopping');shoppingPanel.append(document.getElementById('shopping-toolbar'),document.getElementById('shopping-global-status'),...shoppingForms,document.getElementById('shopping-list'));const showShoppingForm=id=>{for(const form of shoppingForms)form.hidden=form.id!==id;document.getElementById('shopping-global-status').textContent='';closeImportMenu()};
          for(const close of document.querySelectorAll('#shopping .shop-form-close'))close.onclick=()=>{close.closest('.shop-form').hidden=true};
          for(const button of importMenu.querySelectorAll('[data-import]'))button.onclick=()=>showShoppingForm(button.dataset.import==='pob'?'shopping-pob-form':'shopping-better-form');
          document.getElementById('shopping-add-toggle').onclick=()=>showShoppingForm('shopping-add-form');
          document.getElementById('shopping-folder-create').onclick=async()=>{const name=await appDialog('prompt','New folder name');if(name?.trim())shoppingAction({action:'folder-create',game:shoppingGame,name:name.trim(),parent:null})};
          const showTab=mode=>{panel.classList.toggle('loadout-mode',mode==='loadouts');panel.classList.toggle('shopping-mode',mode==='shopping');for(const key of ['sessions','loadouts','shopping'])document.getElementById(key+'-tab').classList.toggle('active',mode===key)};
          document.getElementById('sessions-tab').onclick=()=>showTab('sessions');document.getElementById('loadouts-tab').onclick=()=>showTab('loadouts');shoppingTab.onclick=()=>showTab('shopping');
          let shopping=[],shoppingGame='poe1';const shoppingList=document.getElementById('shopping-list'),shoppingStatus=document.getElementById('shopping-status');
          const shoppingAction=value=>window.ipc.postMessage('shopping-action:0:'+JSON.stringify(value));
          function shoppingRarityColor(item){const rarity=String(item.rarity||'').toUpperCase();return rarity==='UNIQUE'||rarity==='RELIC'?'#e9a15d':rarity==='MAGIC'?'#a6adff':rarity==='RARE'?'#f0dd75':null}
          function shoppingArt(item,size){const tone=shoppingRarityColor(item);const art=document.createElement('div');art.style.cssText=`width:${size}px;height:${size}px;flex:none;display:grid;place-items:center;overflow:hidden;border:1px solid ${tone||'#706049'};border-radius:5px;background:linear-gradient(145deg,#6a2229,#241a20);color:${tone||'#e9d2b1'};font:700 ${Math.round(size*.28)}px Georgia,serif`;const fallback=()=>{art.textContent=(item.title||'?').slice(0,1).toUpperCase()};if(item.icon&&item.icon.startsWith('https://web.poecdn.com/image/')){const image=document.createElement('img');image.src=item.icon;image.alt=item.title||'Item';image.style.cssText='width:100%;height:100%;object-fit:contain';image.onerror=()=>{image.remove();fallback()};art.appendChild(image)}else fallback();return art}
          const openShoppingFolders=new Set();const shoppingFolderStyle=document.createElement('style');shoppingFolderStyle.textContent='#shopping details>summary::-webkit-details-marker{display:none}';document.head.appendChild(shoppingFolderStyle);
          const openShoppingItem=(item,baseOnly=false)=>{if(baseOnly&&item.base)shoppingAction({action:'base',id:item.id});else if(item.mods?.length)showModifierPicker(item);else shoppingAction({action:'open',id:item.id})};
          __SHOPPING_VIEW_JS__
          function showModifierPicker(item){
            document.getElementById('shop-modifier-dialog')?.remove();window.ipc.postMessage('shopping-dialog:0:1');const overlay=document.createElement('div');overlay.id='shop-modifier-dialog';overlay.style.cssText='position:fixed;inset:0;z-index:100;background:#000b;display:flex;align-items:center;justify-content:center;padding:18px';
            const panel=document.createElement('div');panel.style.cssText='width:min(680px,100%);max-height:85vh;overflow:auto;padding:18px;border:1px solid #a07b4e;border-radius:8px;background:#20262d;color:#eee';
            const head=document.createElement('div');head.style.cssText='display:flex;gap:14px;align-items:flex-start;margin-bottom:14px';const art=shoppingArt(item,88);const info=document.createElement('div');info.style.cssText='min-width:0;flex:1';const heading=document.createElement('h3');heading.textContent=item.title;heading.style.cssText='margin:0 0 3px;color:#e9d3a7';info.appendChild(heading);if(item.base&&item.base!==item.title){const base=document.createElement('div');base.textContent=item.base;base.style.cssText='color:#b4bdc9;font-size:12px';info.appendChild(base)}const core=document.createElement('div');core.style.cssText='display:grid;grid-template-columns:repeat(auto-fit,minmax(140px,1fr));gap:2px 10px;margin-top:8px;color:#ced5dc;font-size:11px';for(const stat of item.core_stats||[]){const line=document.createElement('div');line.textContent=stat;core.appendChild(line)}info.appendChild(core);head.append(art,info);panel.appendChild(head);
            const hint=document.createElement('p');hint.textContent='Choose up to 20 modifiers for the trade search.';hint.style.cssText='font-size:12px;color:#b9c1cb';panel.appendChild(hint);
            const board=document.createElement('div');board.style.cssText='border:1px solid #5d626a;border-radius:5px;background:#15191e;overflow:hidden';const checks=[],rows=[];const sections=new Map();for(const [index,mod] of (item.mods||[]).entries()){const tag=String(mod).trimStart().match(/^\{(crafted|fractured|enchant)\}/);const group=(item.mod_groups||[])[index]||tag?.[1]||'explicit';if(!sections.has(group))sections.set(group,[]);sections.get(group).push([index,mod])}const order=['implicit','explicit','crafted','fractured','enchant',...sections.keys()];const names={implicit:'Implicit modifiers',explicit:'Modifiers',crafted:'Crafted modifiers',fractured:'Fractured modifiers',enchant:'Enchantments'};for(const group of new Set(order)){const entries=sections.get(group);if(!entries?.length)continue;const section=document.createElement('div');if(board.children.length)section.style.borderTop='1px solid #4a5059';const label=document.createElement('div');label.textContent=(names[group]||group)+' · '+entries.length;label.style.cssText='padding:7px 10px;background:#252b33;color:#d3b879;font-size:11px;font-weight:700;text-transform:uppercase;letter-spacing:.04em';section.appendChild(label);for(const [index,mod] of entries){const row=document.createElement('label');row.style.cssText='display:flex;align-items:flex-start;gap:8px;padding:7px 10px;border-top:1px solid #303640;color:#e4e7ec;font-size:12px;line-height:1.35;cursor:pointer';const check=document.createElement('input');check.type='checkbox';check.style.cssText='flex:none;margin:2px 0 0;accent-color:#c5a36e';check.checked=(item.selected_mods||[]).includes(index);const text=document.createElement('span');text.textContent=String(mod).replace(/^\s*(?:\{[^}]+\}\s*)+/,'');text.style.cssText='min-width:0;overflow-wrap:anywhere';checks[index]=check;rows[index]=row;row.append(check,text);section.appendChild(row)}board.appendChild(section)}panel.appendChild(board);
            const buttons=document.createElement('div');buttons.style.cssText='display:flex;gap:8px;margin-top:14px';
            const close=()=>{overlay.remove();window.ipc.postMessage('shopping-dialog:0:0')};
            const error=document.createElement('p');error.style.color='#f0a0a0';panel.appendChild(error);
            const reportStatus=document.createElement('p');reportStatus.style.cssText='color:#f0a0a0;font-size:12px';reportStatus.setAttribute('role','status');panel.appendChild(reportStatus);
            const reportButtons=[];
            const clearErrors=()=>{for(const row of rows){row.style.color='';row.style.background='';row.removeAttribute('title');row.querySelector('.shop-mod-report')?.remove()}reportButtons.length=0;reportStatus.textContent=''};
            window.shoppingReportDone=(id,index,result)=>{if(id!==item.id)return;const button=reportButtons[index];if(!button||!button.isConnected)return;if(result.ok){button.textContent='Sent';button.title='Report received';button.disabled=true;reportStatus.textContent='Report sent.';reportStatus.style.color='#a4d7a5'}else{button.textContent='Report';button.title=result.message||'Report failed; click to try again';button.disabled=false;reportStatus.textContent='Report failed: '+button.title;reportStatus.style.color='#f0a0a0'}};
            window.shoppingModifiersDone=result=>{save.disabled=false;clearErrors();if(result){error.textContent=result.message;for(const index of result.unmatched||[]){const row=rows[index];if(!row)continue;row.style.color='#ff8b8b';row.style.background='#5c2525';row.title='No matching trade filter for this modifier';const report=document.createElement('button');report.className='shop-mod-report';report.type='button';report.textContent='Report';report.title='Send this modifier, item name and base, game, and app version to the report collector';report.style.cssText='flex:none;margin-left:auto;padding:3px 7px;border:1px solid #e29a9a;border-radius:4px;background:#6a3037;color:#fff;font-size:11px;cursor:pointer';report.onclick=e=>{e.preventDefault();e.stopPropagation();if(report.disabled)return;report.disabled=true;report.textContent='Sending…';window.ipc.postMessage('shopping-report:0:'+JSON.stringify({id:item.id,index}))};reportButtons[index]=report;row.appendChild(report)}}else{close()}};
            const save=document.createElement('button');save.textContent='Save modifiers';save.onclick=()=>{save.disabled=true;clearErrors();error.textContent='Matching trade modifiers…';shoppingAction({action:'modifiers',id:item.id,selected:checks.flatMap((check,index)=>check.checked?[index]:[])})};
            const cancel=document.createElement('button');cancel.textContent='Cancel';cancel.onclick=close;buttons.append(save,cancel);panel.appendChild(buttons);overlay.appendChild(panel);overlay.onclick=e=>{if(e.target===overlay)close()};document.body.appendChild(overlay)
          }
          window.showReportConsent=()=>{
            if(document.getElementById('report-consent-dialog'))return;
            setShellPopupLayer('report-consent',true);
            const overlay=document.createElement('div');overlay.id='report-consent-dialog';overlay.setAttribute('role','dialog');overlay.setAttribute('aria-modal','true');overlay.setAttribute('aria-label','Problem reports');overlay.style.cssText='position:fixed;inset:0;z-index:300;background:#000c;display:flex;align-items:center;justify-content:center;padding:18px';
            const panel=document.createElement('div');panel.style.cssText='width:min(440px,100%);padding:20px;border:1px solid #a07b4e;border-radius:10px;background:#20262d;color:#e9edf1;box-shadow:0 18px 44px #000b;font:13px Segoe UI,sans-serif';
            const heading=document.createElement('h2');heading.textContent='Allow problem reports?';heading.style.cssText='margin:0 0 12px;color:#f0d5a4;font-size:18px';panel.appendChild(heading);
            for(const message of ['Prospero sends a report only when you click a Report button. General reports contain your message, selected PoE game, and app version.','Modifier reports contain the modifier text and type, item name and base, selected modifier count, PoE game, and app version.','Prospero does not attach webpage content, account names, trade links, full builds, local logs, or activity outside the program.']){const paragraph=document.createElement('p');paragraph.textContent=message;paragraph.style.cssText='line-height:1.5;margin:0 0 11px;color:#d2dae3';panel.appendChild(paragraph)}
            const actions=document.createElement('div');actions.style.cssText='display:flex;justify-content:flex-end;gap:8px;margin-top:18px';const deny=document.createElement('button');deny.textContent="Don't allow";const allow=document.createElement('button');allow.textContent='Allow reports';for(const button of [deny,allow])button.style.cssText='padding:8px 13px;border:1px solid #697586;border-radius:6px;background:#354150;color:#fff;cursor:pointer';allow.style.cssText+=';border-color:#d2a967;background:#aa8050;color:#111820;font-weight:700';const finish=allowed=>{overlay.remove();setShellPopupLayer('report-consent',false);window.ipc.postMessage('report-consent:0:'+(allowed?'allow':'deny'))};deny.onclick=()=>finish(false);allow.onclick=()=>finish(true);actions.append(deny,allow);panel.appendChild(actions);overlay.appendChild(panel);document.body.appendChild(overlay);allow.focus();
          };
          document.getElementById('better-file').onchange=async e=>{const file=e.target.files[0];if(file){if(file.size>2000000){document.getElementById('better-status').textContent='File is too large';return}document.getElementById('better-code').value=await file.text()}};
          document.getElementById('import-better').onclick=()=>{const code=document.getElementById('better-code').value.trim(),status=document.getElementById('better-status');if(!code){status.textContent='Paste an export code or select a TXT file';return}const button=document.getElementById('import-better');button.disabled=true;status.textContent='Importing…';window.ipc.postMessage('import-better:0:'+JSON.stringify({code,league:document.getElementById('shopping-league').value.trim()}))};
          document.getElementById('pob-file').onchange=async e=>{const file=e.target.files[0];if(file){if(file.size>2000000){shoppingStatus.textContent='File is too large';return}document.getElementById('pob-code').value=await file.text()}};
          document.getElementById('import-pob').onclick=()=>{const code=document.getElementById('pob-code').value.trim();if(!code){shoppingStatus.textContent='Paste a PoB code or select an XML file';return}const button=document.getElementById('import-pob');button.disabled=true;shoppingStatus.textContent='Importing…';window.ipc.postMessage('import-pob:0:'+JSON.stringify({code,league:document.getElementById('shopping-league').value.trim(),name:document.getElementById('pob-name').value.trim()}))};
          window.setShoppingDefaultLeague=(game,league)=>{const input=document.getElementById('shopping-league');if(shoppingGame===game && (!input.value||input.dataset.defaultLeague===input.value)){input.value=league;input.dataset.defaultLeague=league}};
          window.shoppingImportDone=message=>{document.getElementById('import-pob').disabled=false;document.getElementById('import-better').disabled=false;shoppingStatus.textContent=message;document.getElementById('better-status').textContent=message;if(message.startsWith('Imported ')||message.startsWith('Regenerated '))document.getElementById('shopping-global-status').textContent=message;if(message.startsWith('Imported ')){document.getElementById('shopping-pob-form').hidden=true;document.getElementById('shopping-better-form').hidden=true;if(message.includes(' items into '))document.getElementById('pob-name').value=''}};
          document.getElementById('shopping-add').onclick=()=>{const title=document.getElementById('shopping-title').value.trim(),url=document.getElementById('shopping-url').value.trim();if(!title||!url){shoppingStatus.textContent='Enter an item name and trade URL';return}shoppingAction({action:'add',game:shoppingGame,title,url,folder_id:document.getElementById('shopping-add-folder').value||null});document.getElementById('shopping-title').value='';document.getElementById('shopping-url').value=''};
          const renderLoadouts=()=>{loadoutList.replaceChildren();const filter=document.getElementById('loadout-filter').value.toLowerCase().trim();const visible=loadouts.filter(item=>(item.name+' '+item.category).toLowerCase().includes(filter)).sort((a,b)=>(a.category||'').localeCompare(b.category||'')||a.name.localeCompare(b.name));let category=null;for(const item of visible){if(item.category!==category){category=item.category;const h=document.createElement('div');h.className='hint';h.textContent=category||'Uncategorized';loadoutList.appendChild(h)}const card=document.createElement('div');card.className='loadout-card';card.style.setProperty('--loadout-color',item.color);const title=document.createElement('strong');title.textContent=(item.icon||'⚔')+' '+item.name;card.appendChild(title);const detail=document.createElement('small');detail.textContent=item.entries.length+' saved '+(item.entries.length===1?'search':'searches')+' · '+item.entries.map(entry=>entry.title).join(', ');card.appendChild(detail);const actions=document.createElement('div');actions.className='loadout-actions';for(const [label,action] of [['Open',()=>{showTab('sessions');window.ipc.postMessage('load-loadout:0:'+item.id)}],['Replace',async()=>{if(await appDialog('confirm','Replace all open sessions with '+item.name+'?')){showTab('sessions');window.ipc.postMessage('replace-loadout:0:'+item.id)}}],['Delete',async()=>{if(await appDialog('confirm','Delete loadout '+item.name+'?'))window.ipc.postMessage('delete-loadout:0:'+item.id)}]]){const b=document.createElement('button');b.textContent=label;b.onclick=action;actions.appendChild(b)}card.appendChild(actions);loadoutList.appendChild(card)}if(!visible.length)loadoutList.textContent=loadouts.length?'No matching loadouts':'No loadouts saved yet'};
          document.getElementById('loadout-scope').onchange=e=>{document.getElementById('loadout-picks').style.display=e.target.value==='picked'?'block':'none'};
          const startupSource=document.getElementById('startup-source'),startupLoadout=document.getElementById('startup-loadout');let selectedStartupLoadout=null;
          const refreshStartupLoadouts=()=>{startupLoadout.replaceChildren();for(const item of loadouts){const option=document.createElement('option');option.value=String(item.id);option.textContent=item.name;startupLoadout.appendChild(option)}if(selectedStartupLoadout!==null)startupLoadout.value=String(selectedStartupLoadout);if(!startupLoadout.value&&loadouts.length)startupLoadout.value=String(loadouts[0].id);startupLoadout.hidden=startupSource.value!=='loadout';startupLoadout.disabled=!loadouts.length};
          window.setStartupLoadout=id=>{selectedStartupLoadout=id;startupSource.value=id===null?'last':'loadout';refreshStartupLoadouts()};
          startupSource.onchange=()=>{refreshStartupLoadouts();window.ipc.postMessage('startup-loadout:0:'+(startupSource.value==='loadout'?startupLoadout.value:'last'))};
          startupLoadout.onchange=()=>window.ipc.postMessage('startup-loadout:0:'+startupLoadout.value);
          window.setLoadouts=items=>{loadouts=items;renderLoadouts();refreshStartupLoadouts()};document.getElementById('loadout-filter').oninput=renderLoadouts;
          document.getElementById('save-loadout').onclick=async()=>{const name=document.getElementById('loadout-name').value.trim();if(!name){document.getElementById('loadout-name').focus();return}const scope=document.getElementById('loadout-scope').value;if(scope==='selected'&&activeSession===null){await appDialog('alert','Select a trade session first');return}if(scope==='picked'&&!pickedSessions.size){await appDialog('alert','Check at least one search');return}const payload={name,category:document.getElementById('loadout-category').value.trim(),icon:document.getElementById('loadout-icon').value.trim(),color:document.getElementById('loadout-color').value,session:scope==='selected'?activeSession:null,sessions:scope==='picked'?[...pickedSessions]:null};window.ipc.postMessage('save-loadout:0:'+JSON.stringify(payload));document.getElementById('loadout-name').value=''};
          const options=document.getElementById('options'),retention=document.getElementById('retention');
          const keepSessions=document.getElementById('keep-sessions'),restartLive=document.getElementById('restart-live'),onlyLive=document.getElementById('only-live');
          const teleportAnyway=document.getElementById('teleport-anyway');
          const deepSearchPages=document.getElementById('deep-search-pages');
          for(let page=1;page<=10;page++){const option=document.createElement('option');option.value=String(page);option.textContent=String(page);deepSearchPages.appendChild(option)}
          window.setDeepSearchPages=pages=>deepSearchPages.value=String(pages);
          deepSearchPages.onchange=()=>window.ipc.postMessage('deep-search-pages:0:'+deepSearchPages.value);
          const notificationMode=document.getElementById('notification-mode'),notificationCooldown=document.getElementById('notification-cooldown');
          const travelHotkey=document.getElementById('travel-hotkey'),hotkeyStatus=document.getElementById('hotkey-status');
          window.setTravelHotkey=(label,error)=>{travelHotkey.value=label;hotkeyStatus.textContent=error||'Click and press a new shortcut.';hotkeyStatus.style.color=error?'#e49b8d':'#aeb6c0'};
          travelHotkey.onfocus=()=>hotkeyStatus.textContent='Press Ctrl, Shift, or Alt with a letter, number, or F1–F12.';
          travelHotkey.onkeydown=e=>{e.preventDefault();e.stopPropagation();if(e.key==='Escape'){travelHotkey.blur();return}const key=/^Key[A-Z]$/.test(e.code)?e.code.slice(3):/^Digit[0-9]$/.test(e.code)?e.code.slice(5):/^F([1-9]|1[0-2])$/.test(e.code)?e.code:null;if(!key||!(e.ctrlKey||e.shiftKey||e.altKey))return;const label=[e.ctrlKey?'Ctrl':null,e.shiftKey?'Shift':null,e.altKey?'Alt':null,key].filter(Boolean).join('+');travelHotkey.value=label;travelHotkey.blur();window.ipc.postMessage('travel-hotkey:0:'+label)};
          const closeBehavior=document.getElementById('close-behavior');window.setCloseBehavior=toTray=>{closeBehavior.value=toTray?'tray':'exit';document.getElementById('window-close').title=toTray?'Close to tray':'Close program'};closeBehavior.onchange=()=>window.ipc.postMessage('close-behavior:0:'+closeBehavior.value);
          const alwaysOnTop=document.getElementById('always-on-top');window.setAlwaysOnTop=enabled=>alwaysOnTop.checked=enabled;alwaysOnTop.onchange=()=>window.ipc.postMessage('always-on-top:0:'+(alwaysOnTop.checked?'1':'0'));
          window.setNotificationSettings=(mode,cooldown)=>{notificationMode.value=mode;notificationCooldown.value=String(cooldown)};
          notificationMode.onchange=()=>window.ipc.postMessage('notification-mode:0:'+notificationMode.value);
          notificationCooldown.onchange=()=>window.ipc.postMessage('notification-cooldown:0:'+notificationCooldown.value);
          window.setSessionSettings=(keep,restart,only,anyway)=>{keepSessions.checked=keep;restartLive.checked=restart;onlyLive.checked=only;restartLive.disabled=!keep;onlyLive.disabled=!keep;teleportAnyway.checked=anyway};
          for(const [node,key] of [[keepSessions,'enabled'],[restartLive,'restart_live'],[onlyLive,'only_live']])node.onchange=()=>{if(node===keepSessions){restartLive.disabled=!node.checked;onlyLive.disabled=!node.checked}window.ipc.postMessage('session-setting:0:'+key+'='+(node.checked?'1':'0'))};
          teleportAnyway.onchange=()=>window.ipc.postMessage('session-setting:0:teleport_anyway='+(teleportAnyway.checked?'1':'0'));
          document.getElementById('options-button').onclick=e=>{e.stopPropagation();window.ipc.postMessage('open-settings:0:')};
          retention.onchange=()=>window.ipc.postMessage('retention:0:'+retention.value);
          window.setDataUsage=(hours,count,bytes)=>{retention.value=String(hours);const size=bytes<1024?bytes+' B':bytes<1048576?(bytes/1024).toFixed(1)+' KB':(bytes/1048576).toFixed(1)+' MB';document.getElementById('data-usage').textContent='Stored snapshots: '+count+' · '+size};
          document.addEventListener('click',e=>{if(!options.hidden&&!options.contains(e.target)&&e.target.id!=='options-button')options.hidden=true});
          window.setRate=(value,tip)=>{const node=document.getElementById('rate');node.textContent=value;node.title=tip};
          const menu=document.getElementById('menu');let menuPoint=[0,0];
          let gateOpen=false;window.setGate=value=>{gateOpen=!!value};
          let controlHeld=false;
          window.setControlHeld=held=>{if(controlHeld===held)return;controlHeld=held;for(const select of list.querySelectorAll('.select')){select.textContent=held?'[Click to teleport to cheapest]':select.dataset.title;select.title=select.textContent}};
          document.addEventListener('keydown',e=>{if(e.key==='Control')window.setControlHeld(true)},true);
          document.addEventListener('keydown',e=>{if(!e.repeat)window.ipc.postMessage('shortcut-key:0:'+(e.code==='ArrowDown'?1:e.code==='KeyA'?2:0))},true);
          document.addEventListener('keyup',e=>{if(e.key==='Control')window.setControlHeld(false)},true);
          window.addEventListener('blur',()=>window.setControlHeld(false));
          const divider=document.getElementById('divider'),dividerToggle=document.getElementById('divider-toggle');let sidebarCollapsed=false;
          const panelToggle=document.createElement('button');panelToggle.id='panel-toggle';panelToggle.type='button';panelToggle.textContent='›';panelToggle.title='Collapse sessions';panelToggle.setAttribute('aria-label',panelToggle.title);document.getElementById('panel').appendChild(panelToggle);
          window.setSidebar=(width,mode,collapsed)=>{sidebarCollapsed=!!collapsed&&mode==='focused';const panel=document.getElementById('panel');panel.style.width=width+'px';panel.classList.toggle('sidebar-collapsed',sidebarCollapsed);document.getElementById('sound-browser').style.width=width+'px';divider.classList.toggle('sidebar-collapsed',sidebarCollapsed);divider.style.right=(sidebarCollapsed?10:width+10)+'px';signInChrome.style.right=(sidebarCollapsed?30:width+30)+'px';dividerToggle.textContent=sidebarCollapsed?'‹':'›';dividerToggle.title=sidebarCollapsed?'Open sessions':'Collapse sessions';dividerToggle.setAttribute('aria-label',dividerToggle.title);document.body.className=mode};
          dividerToggle.onpointerdown=e=>e.stopPropagation();
          dividerToggle.onclick=e=>{e.stopPropagation();window.ipc.postMessage('sidebar-collapse:0:'+(sidebarCollapsed?'0':'1'))};
          panelToggle.onclick=e=>{e.stopPropagation();window.ipc.postMessage('sidebar-collapse:0:1')};
          let drag=null;
          divider.onpointerdown=e=>{if(sidebarCollapsed)return;drag={x:e.clientX,width:parseInt(document.getElementById('panel').style.width,10),last:0};divider.setPointerCapture(e.pointerId);divider.classList.add('dragging');e.preventDefault()};
          divider.onpointermove=e=>{if(!drag)return;const width=Math.max(160,Math.min(900,Math.round(drag.width+drag.x-e.clientX)));if(width!==drag.last){drag.last=width;window.ipc.postMessage('sidebar:0:'+width)}};
          const endDrag=e=>{if(!drag)return;const width=drag.last||drag.width;drag=null;divider.classList.remove('dragging');if(divider.hasPointerCapture(e.pointerId))divider.releasePointerCapture(e.pointerId);window.ipc.postMessage('sidebar-done:0:'+width)};
          divider.onpointerup=endDrag;divider.onpointercancel=endDrag;
          const budgetElement=document.getElementById('fetch-budget'),budgetCount=document.getElementById('fetch-count'),budgetQueue=document.getElementById('fetch-queue');
          let recentFetches=[],fetchPending=0,fetchBlocked=0;
          const refreshFetchBudget=()=>{{const now=Date.now();recentFetches=recentFetches.filter(at=>now-at<60000);const count=recentFetches.length;const heat=Math.min(1,count/19);budgetElement.style.setProperty('--heat',heat.toFixed(3));budgetCount.style.color='rgb('+Math.round(127+42*heat)+','+Math.round(135-119*heat)+','+Math.round(146-119*heat)+')';budgetElement.classList.toggle('hot',count>=16);budgetCount.textContent=count+' / 20';budgetQueue.textContent=fetchBlocked>0?'Server pause: '+fetchBlocked+'s remaining':fetchPending?fetchPending+' fetch'+(fetchPending===1?'':'es')+' waiting across searches':'No fetches waiting';if(fetchBlocked>0)fetchBlocked--}};
          window.setFetchBudget=state=>{{const now=Date.now();recentFetches=state.recent_ages_ms.map(age=>now-age);fetchPending=state.pending;fetchBlocked=state.blocked_seconds;refreshFetchBudget()}};
          window.showStartupRestore=slides=>{
            if(!slides.length)return;
            const overlay=document.createElement('div');overlay.id='startup-restore-prompt';overlay.style.cssText='position:fixed;inset:0;z-index:500;background:#000d;display:grid;place-items:center;padding:18px';
            const panel=document.createElement('div');panel.style.cssText='width:min(760px,100%);max-height:92vh;overflow:auto;padding:22px;border:1px solid #aa8e62;border-radius:10px;background:#20262d;color:#edf0f3;box-shadow:0 20px 50px #000b';
            const heading=document.createElement('h2');heading.textContent='Restore your sessions?';heading.style.cssText='margin:0 0 6px;font-size:20px';panel.appendChild(heading);
            const detail=document.createElement('p');detail.textContent=slides.length+' '+(slides.length===1?'slide':'slides')+' ready to reopen';detail.style.cssText='margin:0 0 15px;color:#bfc9d3';panel.appendChild(detail);
            const grid=document.createElement('div');grid.style.cssText='display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px';
            const card=slide=>{const tile=document.createElement('div');tile.style.cssText='display:flex;align-items:center;gap:9px;min-width:0;min-height:48px;padding:8px 10px;border:1px solid #52606b;border-radius:7px;background:#2b333c';if(slide.icon){const img=document.createElement('img');img.src=slide.icon;img.alt='';img.style.cssText='width:26px;height:26px;flex:none;object-fit:contain';tile.appendChild(img)}else{const icon=document.createElement('span');icon.textContent='⚔';icon.style.cssText='width:26px;flex:none;text-align:center;color:#d6bd83';tile.appendChild(icon)}const title=document.createElement('strong');title.textContent=slide.title||'Trade';title.title=title.textContent;title.style.cssText='min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';tile.appendChild(title);return tile};
            const visible=slides.length>6?slides.slice(0,5):slides;
            for(const slide of visible)grid.appendChild(card(slide));
            if(slides.length>6){const more=document.createElement('div');more.textContent='& More';more.tabIndex=0;more.style.cssText='position:relative;display:grid;place-items:center;min-height:48px;border:1px dashed #aa8e62;border-radius:7px;background:#303740;font-weight:700;cursor:default';const tooltip=document.createElement('div');tooltip.style.cssText='display:none;position:absolute;left:0;bottom:calc(100% + 7px);z-index:2;width:min(350px,75vw);max-height:210px;overflow:auto;padding:10px;border:1px solid #aa8e62;border-radius:6px;background:#171d24;box-shadow:0 8px 22px #000b;font-weight:400';for(const slide of slides.slice(5)){const line=document.createElement('div');line.textContent=slide.title||'Trade';line.style.cssText='padding:4px 0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';tooltip.appendChild(line)}more.appendChild(tooltip);more.onmouseenter=more.onfocus=()=>tooltip.style.display='block';more.onmouseleave=more.onblur=()=>tooltip.style.display='none';grid.appendChild(more)}panel.appendChild(grid);
            const actions=document.createElement('div');actions.style.cssText='display:flex;justify-content:flex-end;gap:10px;margin-top:18px';for(const [label,value] of [['Start fresh','no'],['Restore sessions','yes']]){const button=document.createElement('button');button.textContent=label;button.style.cssText='padding:9px 14px;border:1px solid #9c865f;border-radius:5px;background:#394450;color:#fff';button.onclick=()=>{overlay.remove();window.ipc.postMessage('startup-restore:0:'+value)};actions.appendChild(button)}panel.appendChild(actions);overlay.appendChild(panel);document.body.appendChild(overlay);actions.lastElementChild.focus();
          };
          setInterval(refreshFetchBudget,1000);
          let sessionNodes=new Map();window.setSessions=(sessions,active)=>{const scroll=list.scrollTop;const ordered=[],nextNodes=new Map();for(const session of sessions){const key=String(session.id),signature=JSON.stringify([session,active===session.id,controlHeld]);const cached=sessionNodes.get(key);if(cached?.signature===signature){ordered.push(cached.node);nextNodes.set(key,cached);continue}const line=document.createElement('div');line.className='session-line';const icon=document.createElement('img');icon.className='item-icon';icon.alt='';if(session.icon)icon.src=session.icon;else icon.style.visibility='hidden';line.appendChild(icon);const stack=document.createElement('div');stack.className='session-stack';const row=document.createElement('div');row.className='row'+(session.id===active?' active':'')+(session.pinging?' pinging':'');row.style.setProperty('--ping-color',session.color);if(session.pinging)row.style.setProperty('--pulse-offset','-'+session.pulse_elapsed+'ms');if(session.queued){row.classList.add('queued');const label=document.createElement('span');label.className='select';label.textContent=session.title;row.appendChild(label);const status=document.createElement('span');status.className='queue-status';status.textContent='Queued';row.appendChild(status);const cancel=document.createElement('button');cancel.className='small';cancel.textContent='×';cancel.title='Remove queued search';cancel.onclick=()=>window.ipc.postMessage('close-queued:0:'+session.queue_index);row.appendChild(cancel);stack.appendChild(row);line.appendChild(stack);ordered.push(line);nextNodes.set(key,{node:line,signature});continue}line.oncontextmenu=e=>{e.preventDefault();menuPoint=[e.clientX,e.clientY];window.ipc.postMessage('menu:'+session.id)};const select=document.createElement('button');select.className='select';select.dataset.title=session.title;select.textContent=controlHeld?'[Click to teleport to cheapest]':session.title;select.title=select.textContent;select.onclick=e=>window.ipc.postMessage((e.ctrlKey?'travel:':'select:')+session.id);row.appendChild(select);if(session.live){const live=document.createElement('span');live.className='live';live.textContent='[LIVE]';row.appendChild(live);if(session.unread){const badge=document.createElement('span');badge.className='unread';badge.textContent=session.unread>99?'99+':String(session.unread);badge.title=session.unread+' unread live-search pings';row.appendChild(badge)}}for(const [label,command,tip] of [['↻','reload','Reload'],['×','close','Close']]){const b=document.createElement('button');b.className='small';b.textContent=label;b.title=tip;b.onclick=()=>window.ipc.postMessage(command+':'+session.id);row.appendChild(b)}stack.appendChild(row);const meta=document.createElement('div');meta.className='session-meta';for(const [label,value] of [['Price',session.price],['Lowest',session.lowest]]){const line=document.createElement('div');const strong=document.createElement('strong');strong.textContent=label+': ';line.appendChild(strong);line.appendChild(document.createTextNode(value||'—'));line.title=value||'';meta.appendChild(line)}if(session.fetch_pending){{const state=document.createElement('div');state.className='fetch-state '+(session.fetch_next?'next':'slowed');state.textContent=session.fetch_next?'Prioritized · next fetch':'Slowed · '+session.fetch_pending+' waiting';state.title=session.fetch_next?'This search is next in the shared fetch queue.':'Requests from this search are queued to keep all searches below the trade fetch limit.';meta.appendChild(state)}}stack.appendChild(meta);line.appendChild(stack);ordered.push(line);nextNodes.set(key,{node:line,signature})}for(let index=0;index<ordered.length;index++)if(list.children[index]!==ordered[index])list.insertBefore(ordered[index],list.children[index]||null);while(list.children.length>ordered.length)list.lastElementChild.remove();sessionNodes=nextNodes;list.scrollTop=scroll};
          const pickedSessions=new Set(),picks=document.getElementById('loadout-picks');
          const originalSetSessions=window.setSessions;let pickNodes=new Map();window.setSessions=(sessions,active)=>{activeSession=active;originalSetSessions(sessions,active);const ordered=[],nextPicks=new Map();for(const session of sessions){if(session.queued)continue;let entry=pickNodes.get(session.id);if(!entry||entry.title!==session.title){const label=document.createElement('label');const check=document.createElement('input');check.type='checkbox';check.checked=pickedSessions.has(session.id);check.onchange=()=>{if(check.checked)pickedSessions.add(session.id);else pickedSessions.delete(session.id)};label.append(check,document.createTextNode(' '+session.title));entry={label,title:session.title}}ordered.push(entry.label);nextPicks.set(session.id,entry)}for(let index=0;index<ordered.length;index++)if(picks.children[index]!==ordered[index])picks.insertBefore(ordered[index],picks.children[index]||null);while(picks.children.length>ordered.length)picks.lastElementChild.remove();pickNodes=nextPicks};
          window.showSessionMenu=(id,title,sounds,color,sound,soundDisabled,pulseDisabled,pulseLength,favorites,threshold,autoTravel,zoomOverride,defaultZoom,notifyMode,notifyCooldown,globalMode,globalCooldown)=>{
            const positionMenu=()=>{if(menu.hidden)return;menu.style.left=Math.max(8,Math.min(menuPoint[0],innerWidth-menu.offsetWidth-8))+'px';menu.style.top=Math.max(8,Math.min(menuPoint[1],innerHeight-menu.offsetHeight-8))+'px'};
            const button=(label,onClick,mark='')=>{const b=document.createElement('button');const text=document.createElement('span');text.textContent=label;b.appendChild(text);const status=document.createElement('span');status.textContent=mark;b.appendChild(status);b.onclick=e=>{e.stopPropagation();onClick();positionMenu()};menu.appendChild(b)};
            const show=()=>{menu.replaceChildren();
              button('Rename session',async()=>{menu.hidden=true;const value=await appDialog('prompt','Session name:',title);if(value!==null&&value.trim())window.ipc.postMessage('rename:'+id+':'+value.trim())},'✎');
              button('Save search to loadout',()=>{activeSession=id;document.getElementById('loadout-scope').value='selected';menu.hidden=true;showTab('loadouts');document.getElementById('loadout-name').focus()},'→');
              button('Price threshold',showThreshold,threshold||'Off');
              if(gateOpen)button(String.fromCharCode(...[67,127,101,114,100,127,120,123,115,55,118,98,99,120,55,67,71].map(n=>n^23)),()=>{if(!threshold){showThreshold();return}autoTravel=!autoTravel;window.ipc.postMessage('m2:'+id+':'+(autoTravel?'1':'0'));show()},autoTravel?'[✓]':'[  ]');
              const thresholdSeparator=document.createElement('div');thresholdSeparator.className='separator';menu.appendChild(thresholdSeparator);
              button('Trade view scale',()=>showZoom(false),Math.round((zoomOverride??defaultZoom)*100)+'% ›');
              button('Global default scale',()=>showZoom(true),Math.round(defaultZoom*100)+'% ›');
              const zoomSeparator=document.createElement('div');zoomSeparator.className='separator';menu.appendChild(zoomSeparator);
              button('Notification mode',showNotificationModes,({'sound-flash':'Sound + flash','flash':'Flash only','sound':'Ping only'}[notifyMode||globalMode])+' ›');
              button('Notification cooldown',showNotificationCooldowns,(notifyCooldown===null?'Global: ':'')+(notifyCooldown??globalCooldown)+'s ›');
              const selected=[['until','Until checked'],['15s','15s'],['30s','30s'],['1m','1m'],['5m','5m'],['15m','15m'],['1h','1hr']].find(([code])=>code===pulseLength);
              button('Pulse length',showLengths,(selected?.[1]||'Until checked')+' ›');
              button('Disable Ping Sounds',()=>{soundDisabled=!soundDisabled;window.ipc.postMessage('sound-disabled:'+id+':'+(soundDisabled?'1':'0'));show(false)},soundDisabled?'[✓]':'[  ]');
              button('Disable Ping Pulse',()=>{pulseDisabled=!pulseDisabled;window.ipc.postMessage('pulse-disabled:'+id+':'+(pulseDisabled?'1':'0'));show(false)},pulseDisabled?'[✓]':'[  ]');
              const separator=document.createElement('div');separator.className='separator';menu.appendChild(separator);
              const choice=document.createElement('div');choice.className='color-option';choice.textContent='Change pulse color';const swatch=document.createElement('span');swatch.style.cssText='width:17px;height:17px;border-radius:3px;border:1px solid #fff8;background:'+color;choice.appendChild(swatch);const picker=document.createElement('input');picker.type='color';picker.value=color;picker.oninput=()=>{color=picker.value;swatch.style.background=color;window.ipc.postMessage('color:'+id+':'+color)};picker.onchange=()=>menu.hidden=true;choice.appendChild(picker);menu.appendChild(choice);
              button('Change pulse tone',()=>{menu.hidden=true;window.openSoundBrowser(id,sounds,sound,favorites)},'›');
              menu.hidden=false;positionMenu()};
            const showNotificationModes=()=>{menu.replaceChildren();button('← Back',show);for(const [code,label] of [[null,'Use global default'],['sound-flash','Sound + flash'],['flash','Flash only'],['sound','Ping only']])button(label,()=>{notifyMode=code;window.ipc.postMessage('notification-mode:'+id+':'+(code||'default'));show()},notifyMode===code?'✓':'')};
            const showNotificationCooldowns=()=>{menu.replaceChildren();button('← Back',show);for(const [value,label] of [[null,'Use global default'],[0,'None'],[5,'5 seconds'],[10,'10 seconds'],[15,'15 seconds'],[30,'30 seconds'],[60,'1 minute'],[120,'2 minutes'],[300,'5 minutes']])button(label,()=>{notifyCooldown=value;window.ipc.postMessage('notification-cooldown:'+id+':'+(value===null?'default':value));show()},notifyCooldown===value?'✓':'')};
            const showLengths=()=>{menu.replaceChildren();button('← Back',show);for(const [code,label] of [['until','Until checked'],['15s','15s'],['30s','30s'],['1m','1m'],['5m','5m'],['15m','15m'],['1h','1hr']])button(label,()=>{pulseLength=code;menu.hidden=true;window.ipc.postMessage('pulse-length:'+id+':'+code)},code===pulseLength?'✓':'')};
            const showThreshold=()=>{menu.replaceChildren();button('← Back',show);const input=document.createElement('input');input.type='text';input.placeholder='1d or 150 chaos';input.value=threshold||'';menu.appendChild(input);const hint=document.createElement('div');hint.className='hint';hint.textContent='Maximum price: chaos or divine';menu.appendChild(hint);button('Save threshold',()=>{const value=input.value.trim();const match=value.match(/^([0-9][0-9,.]*)\s*(d|div|divine|c|chaos)(?:\s+orb)?$/i);if(!match||!Number.isFinite(Number(match[1].replaceAll(',','')))||Number(match[1].replaceAll(',',''))<=0){hint.textContent='Use a positive amount, e.g. 1d or 150 chaos';return}threshold=value;window.ipc.postMessage('threshold:'+id+':'+value);show()});button('Clear threshold',()=>{threshold='';autoTravel=false;window.ipc.postMessage('threshold:'+id+':');window.ipc.postMessage('m2:'+id+':0');show()});input.focus()};
            const showZoom=global=>{menu.replaceChildren();button('← Back',show);if(!global)button('Use global default',()=>{zoomOverride=null;window.ipc.postMessage('zoom:'+id+':default');show()},zoomOverride===null?'✓':'');for(const value of [.5,.67,.75,.8,.9,1,1.1,1.25,1.5,1.75,2])button(Math.round(value*100)+'%',()=>{if(global){defaultZoom=value;window.ipc.postMessage('default-zoom:0:'+value)}else{zoomOverride=value;window.ipc.postMessage('zoom:'+id+':'+value)}show()},Math.abs((global?defaultZoom:zoomOverride)-value)<.001?'✓':'')};
            show();
          };
          const browser=document.getElementById('sound-browser'),content=document.getElementById('browser-content'),soundFilter=document.getElementById('sound-filter');
          let browserState=null,previewAudio=null,previewName=null;const previewButtons=new Map();
          const markPreview=(file,playing)=>{for(const button of previewButtons.get(file)||[])button.textContent=playing?'Ⅱ':'▶'};
          const stopPreview=()=>{if(previewAudio){const audio=previewAudio;previewAudio=null;audio.onended=null;audio.onerror=null;audio.pause();audio.src=''}previewName=null;for(const buttons of previewButtons.values())for(const button of buttons)button.textContent='▶'};
          const togglePreview=file=>{if(previewAudio&&previewName===file){if(previewAudio.paused){previewAudio.play().catch(()=>{});markPreview(file,true)}else{previewAudio.pause();markPreview(file,false)}return}stopPreview();previewName=file;window.ipc.postMessage('preview:'+browserState.id+':'+file)};
          window.startPreview=(file,data,mime)=>{if(!browserState||browser.hidden||previewName!==file)return;previewAudio=new Audio('data:'+mime+';base64,'+data);previewAudio.volume=.75;previewAudio.onended=stopPreview;previewAudio.onerror=stopPreview;previewAudio.play().then(()=>markPreview(file,true)).catch(stopPreview)};
          const renderBrowser=()=>{stopPreview();content.replaceChildren();previewButtons.clear();if(!browserState)return;const section=(heading,files)=>{if(!files.length)return;const h=document.createElement('h4');h.textContent=heading;content.appendChild(h);const grid=document.createElement('div');grid.className='sound-grid';for(const file of files){const tile=document.createElement('div');tile.className='sound-tile'+(file===browserState.selected?' selected':'');tile.title='Select '+file;tile.onclick=()=>{stopPreview();browser.hidden=true;window.ipc.postMessage('sound:'+browserState.id+':'+file)};tile.oncontextmenu=e=>{e.preventDefault();e.stopPropagation();menu.replaceChildren();const item=document.createElement('button');item.textContent=browserState.favorites.includes(file)?'Remove from favorites':'Add to favorites';item.onclick=event=>{event.stopPropagation();menu.hidden=true;window.ipc.postMessage('favorite:'+browserState.id+':'+file)};menu.appendChild(item);menu.style.left=Math.max(0,Math.min(e.clientX,innerWidth-240))+'px';menu.style.top=Math.max(0,Math.min(e.clientY,innerHeight-80))+'px';menu.hidden=false};const name=document.createElement('span');name.className='sound-name';name.textContent=file;tile.appendChild(name);const play=document.createElement('button');play.className='preview';play.textContent='▶';play.title='Preview '+file;play.onclick=e=>{e.stopPropagation();togglePreview(file)};tile.appendChild(play);const buttons=previewButtons.get(file)||[];buttons.push(play);previewButtons.set(file,buttons);grid.appendChild(tile)}content.appendChild(grid)};const matches=browserState.sounds.filter(file=>file.toLowerCase().includes(soundFilter.value.trim().toLowerCase()));section('Favorites',matches.filter(file=>browserState.favorites.includes(file)));section('All sounds',matches);if(!matches.length)content.textContent=browserState.sounds.length?'No matching sounds':'No .wav, .mp3, or .ogg files in /sounds';};
          window.openSoundBrowser=(id,sounds,selected,favorites)=>{stopPreview();browserState={id,sounds,selected,favorites};soundFilter.value='';renderBrowser();browser.hidden=false};
          window.setFavorites=favorites=>{if(browserState){browserState.favorites=favorites;renderBrowser()}};
          soundFilter.oninput=renderBrowser;
          document.getElementById('browser-close').onclick=()=>{stopPreview();browser.hidden=true};
          document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!browser.hidden){e.stopPropagation();stopPreview();browser.hidden=true}},true);
          const playingTones=new Set();
          window.playTone=(data,mime)=>{const audio=new Audio('data:'+mime+';base64,'+data);audio.volume=.75;playingTones.add(audio);const clear=()=>{playingTones.delete(audio);audio.src=''};audio.onended=clear;audio.onerror=clear;audio.play().catch(clear)};
          document.addEventListener('click',e=>{if(!menu.hidden&&!menu.contains(e.target))menu.hidden=true});
          document.getElementById('add').onclick=()=>window.ipc.postMessage('add');__PRICE_HANDLER__document.getElementById('add-url').onclick=async()=>{const url=await appDialog('prompt','Enter a web URL to open in a new session:');if(url&&url.trim())window.ipc.postMessage('add-url:0:'+url.trim())};document.getElementById('close-all').onclick=()=>window.ipc.postMessage('close-all:0');
          const extensionInvite=document.getElementById('extension-invite'),extensionPicker=document.getElementById('extension-picker');
          const extensionDevelopment=__EXTENSION_DEVELOPMENT__;
          if(!extensionDevelopment){document.getElementById('extension-firefox').disabled=true;document.getElementById('extension-both').disabled=true;}
          let extensionInviteTimer=null;
          const hideExtensionInvite=()=>{if(extensionInviteTimer!==null){clearTimeout(extensionInviteTimer);extensionInviteTimer=null}extensionInvite.hidden=true;setShellPopupLayer('extension-invite',false)};
          window.showExtensionInvite=()=>{extensionInvite.hidden=false;setShellPopupLayer('extension-invite',true);if(extensionInviteTimer!==null)clearTimeout(extensionInviteTimer);extensionInviteTimer=setTimeout(hideExtensionInvite,30000)};
          const showExtensionPicker=()=>{hideExtensionInvite();extensionPicker.hidden=false;setShellPopupLayer('extension-picker',true);options.hidden=true};
          document.getElementById('extension-invite-choose').onclick=showExtensionPicker;
          document.getElementById('extension-settings').onclick=showExtensionPicker;
          document.getElementById('extension-invite-later').onclick=()=>{hideExtensionInvite();window.ipc.postMessage('extension-invite:0:dismiss')};
          document.getElementById('extension-picker-close').onclick=()=>{extensionPicker.hidden=true;setShellPopupLayer('extension-picker',false)};
          for(const name of ['chromium','firefox'])document.getElementById('extension-'+name).onclick=()=>{const both=document.getElementById('extension-both').checked;extensionPicker.hidden=true;setShellPopupLayer('extension-picker',false);window.ipc.postMessage('extension-invite:0:'+(both?'both':name))};
          window.ipc.postMessage('shell-ready');
        </script></body></html>"##;
        let logo_data=base64::engine::general_purpose::STANDARD.encode(include_bytes!("logo_64.png"));
        let shell_html=shell_html.replace("__LOGO_DATA__",&logo_data).replace("__PIRATA_DATA__",include_str!("PirataOne-Regular.ttf.b64").trim());
        let shell_html=shell_html.replace("__EXTENSION_DEVELOPMENT__",if cfg!(debug_assertions){"true"}else{"false"});
        let shell_html=shell_html.replace("__SHOPPING_VIEW_JS__",include_str!("shopping_view.js"));
        #[cfg(debug_assertions)] let shell_html=shell_html.replace("__PRICE_BUTTON__",r#"<button id="price-clipboard" title="Check an item already copied from PoE" aria-label="Check copied item">$<span>Item</span></button>"#).replace("__PRICE_HANDLER__",r#"document.getElementById('price-clipboard').onclick=()=>window.ipc.postMessage('price-clipboard:0');"#);
        #[cfg(not(debug_assertions))] let shell_html=shell_html.replace("__PRICE_BUTTON__","").replace("__PRICE_HANDLER__","");
        let p = proxy.clone();
        let shell = WebViewBuilder::new_with_web_context(&mut context).with_html(shell_html).with_autoplay(true).with_bounds(rect(0,0,100,100)).with_ipc_handler(move |m| {
            let body=m.body();
            let mut parts=body.splitn(3,':');
            let command=parts.next().unwrap_or_default();
            let id=parts.next().and_then(|v|v.parse::<usize>().ok());
            let value=parts.next().unwrap_or_default();
            let event=match (command,id) { ("shell-ready",_)=>Command::ShellReady,("open-settings",_)=>Command::OpenSettings,("import-pob",_)=>{let Ok(payload)=serde_json::from_str::<serde_json::Value>(value) else{return};let Some(code)=payload.get("code").and_then(|v|v.as_str()).filter(|code|code.len()<=2_000_000) else{return};let league=payload.get("league").and_then(|v|v.as_str()).unwrap_or("").chars().take(80).collect();Command::ImportPob(code.into(),league,payload.get("name").and_then(|v|v.as_str()).unwrap_or("").chars().take(80).collect())},("import-better",_)=>{let Ok(payload)=serde_json::from_str::<serde_json::Value>(value) else{return};let Some(code)=payload.get("code").and_then(|v|v.as_str()).filter(|code|code.len()<=2_000_000) else{return};let league=payload.get("league").and_then(|v|v.as_str()).unwrap_or("").chars().take(80).collect();Command::ImportBetterTrading(code.into(),league)},("shopping-action",_)=>Command::ShoppingAction(value.into()),("shopping-report",_)=>Command::ShoppingReport(value.into()),("general-report",_)=>Command::GeneralReport(value.into()),("report-consent",_)=>match value{"allow"=>Command::ReportConsent(true),"deny"=>Command::ReportConsent(false),_=>return},("shopping-dialog",_)=>Command::ShoppingDialog(value=="1"),("shell-popup",_)=>Command::ShellPopup(value=="1"),("shopping-refresh",_)=>Command::RefreshShopping,("switch-game",_)=>Command::SwitchGame(value.into()),("default-game",_)=>Command::DefaultGame(value.into()),("travel-hotkey",_)=>Command::SetHotkey(value.into()),("deep-search-pages",_)=>match value.parse::<u8>(){Ok(pages) if (1..=10).contains(&pages)=>Command::SetDeepSearchPages(pages),_=>return},("startup-loadout",_)=>if value=="last"{Command::StartupLoadout(None)}else{match value.parse::<u64>(){Ok(id)=>Command::StartupLoadout(Some(id)),Err(_)=>return}},("add-url",_)=>Command::AddUrl(value.into()),("extension-invite",_)=>Command::ExtensionInvite(value.into()),("window-drag",_)=>Command::WindowDrag,("window-minimize",_)=>Command::WindowMinimize,("window-maximize",_)=>Command::WindowMaximize,("window-close",_)=>Command::WindowClose,("shortcut-key",_)=>Command::ShortcutKey(value.parse::<u8>().unwrap_or(0)),("close-behavior",_)=>match value {"tray"=>Command::CloseBehavior(true),"exit"=>Command::CloseBehavior(false),_=>return},("always-on-top",_)=>Command::AlwaysOnTop(value=="1"),("window-resize",_)=>match value {"North"=>Command::WindowResize(ResizeDirection::North),"South"=>Command::WindowResize(ResizeDirection::South),"East"=>Command::WindowResize(ResizeDirection::East),"West"=>Command::WindowResize(ResizeDirection::West),"NorthEast"=>Command::WindowResize(ResizeDirection::NorthEast),"NorthWest"=>Command::WindowResize(ResizeDirection::NorthWest),"SouthEast"=>Command::WindowResize(ResizeDirection::SouthEast),"SouthWest"=>Command::WindowResize(ResizeDirection::SouthWest),_=>return},#[cfg(debug_assertions)] ("price-clipboard",_)=>Command::PriceClipboard,("add",_)=>Command::Add,("close-all",_)=>Command::CloseAll,("close-queued",_)=>match value.parse::<usize>(){Ok(index)=>Command::CloseQueued(index),Err(_)=>return},("save-loadout",_)=>Command::SaveLoadout(value.into()),("load-loadout",_)=>match value.parse(){Ok(id)=>Command::LoadLoadout(id,false),Err(_)=>return},("replace-loadout",_)=>match value.parse(){Ok(id)=>Command::LoadLoadout(id,true),Err(_)=>return},("delete-loadout",_)=>match value.parse(){Ok(id)=>Command::DeleteLoadout(id),Err(_)=>return},("select",Some(id))=>Command::Toggle(id),("travel",Some(id))=>Command::Travel(id),("travel-seller",Some(id))=>Command::TravelSeller(id),("close",Some(id))=>Command::Close(id),("reload",Some(id))=>Command::Reload(id),("menu",Some(id))=>Command::Menu(id),("rename",Some(id))=>Command::Rename(id,value.into()),("color",Some(id))=>Command::Color(id,value.into()),("sound",Some(id))=>Command::Sound(id,value.into()),("preview",Some(id))=>Command::Preview(id,value.into()),("favorite",Some(_))=>Command::Favorite(value.into()),("sound-disabled",Some(id))=>Command::SoundDisabled(id,value=="1"),("pulse-disabled",Some(id))=>Command::PulseDisabled(id,value=="1"),("pulse-length",Some(id))=>Command::PulseLength(id,value.into()),("notification-mode",id)=>Command::NotificationMode(id.filter(|id|*id!=0),value.into()),("notification-cooldown",id)=>match value.parse::<u64>(){Ok(seconds)=>Command::NotificationCooldown(id.filter(|id|*id!=0),seconds),Err(_)=>if value=="default"{Command::NotificationCooldown(id.filter(|id|*id!=0),u64::MAX)}else{return}},("threshold",Some(id))=>Command::Threshold(id,value.into()),("m2",Some(id))=>Command::AutoTravel(id,value=="1"),("sidebar-collapse",_)=>Command::SidebarCollapse(value=="1"),("sidebar",Some(_))=>match value.parse::<u32>(){Ok(v)=>Command::SidebarWidth(v,false),Err(_)=>return},("sidebar-done",Some(_))=>match value.parse::<u32>(){Ok(v)=>Command::SidebarWidth(v,true),Err(_)=>return},("zoom",Some(id))=>if value=="default"{Command::SessionZoom(id,None)}else{match value.parse::<f64>(){Ok(v)=>Command::SessionZoom(id,Some(v)),Err(_)=>return}},("default-zoom",Some(_))=>match value.parse::<f64>(){Ok(v)=>Command::DefaultZoom(v),Err(_)=>return},("retention",Some(_))=>match value.parse::<u64>(){Ok(v)=>Command::Retention(v),Err(_)=>return},("startup-restore",Some(_))=>Command::StartupRestore(value=="yes"),("session-setting",Some(_))=>match value.split_once('='){Some((key,flag))=>Command::SessionSetting(key.into(),flag=="1"),None=>return},_=>return };
            let _=p.send_event(event);
        }).build_as_child(&window)?;
        let retention_hours=load_retention();
        prune_snapshots(retention_hours);
        let rates=if retention_hours==0 {None}else{load_latest_snapshot()};
        let (keep_sessions,restart_live,only_live,teleport_anyway,sidebar_width,default_zoom,mut focused,creation_count,used_sounds,mut restore)=load_session_state();
        let state=fs::read(sessions_path()).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok()).unwrap_or_default();
        let saved_game=state.get("active_game").and_then(|v|v.as_str()).filter(|v|*v=="poe2").unwrap_or("poe1");
        let default_game=state.get("default_game").and_then(|v|v.as_str()).filter(|v|matches!(*v,"poe1"|"poe2")).unwrap_or(saved_game).to_string();
        let loadouts=load_loadouts();
        let startup_loadout=state.get("startup_loadout").and_then(|v|v.as_u64().or_else(||v.as_str()?.parse().ok())).filter(|id|loadouts.iter().any(|item|loadout_id(item)==Some(*id)));
        let startup_action=state.get("startup_action").and_then(|v|v.as_str()).filter(|v|matches!(*v,"prompt"|"auto"|"none")).unwrap_or("prompt").to_string();
        let deep_search_pages=state.get("deep_search_pages").and_then(|v|v.as_u64()).filter(|v|*v>=1&&*v<=10).unwrap_or(10) as u8;
        let travel_hotkey=state.get("travel_hotkey").and_then(|v|v.as_str()).and_then(hotkey::parse).map(|hotkey|hotkey.label).unwrap_or_else(||"Ctrl+Shift+T".into());
        let sidebar_collapsed=state.get("sidebar_collapsed").and_then(|v|v.as_bool()).unwrap_or(false);
        let mut inactive_state=state.get("inactive_state").cloned().unwrap_or_else(||serde_json::json!({"sessions":[],"focused":null}));
        if default_game!=saved_game && startup_loadout.is_none() {
            focused=inactive_state.get("focused").and_then(|v|v.as_u64()).map(|v|v as usize);
            restore=inactive_state.get("sessions").and_then(|v|v.as_array()).into_iter().flatten().take(32).filter_map(|entry|{
                let url=entry.get("url")?.as_str()?;if !valid_session_url(url){return None}
                let title=entry.get("title").and_then(|v|v.as_str()).unwrap_or("Trade").chars().take(100).collect();
                let live=entry.get("live").and_then(|v|v.as_bool()).unwrap_or(false);
                Some((url.to_string(),title,live,entry.clone()))
            }).collect();
            inactive_state=serde_json::json!({"sessions":state.get("sessions").cloned().unwrap_or_default(),"focused":state.get("focused").cloned().unwrap_or_default()});
        }
        let mut active_game=default_game.clone();
        if let Some(entries)=startup_loadout.and_then(|id|loadouts.iter().find(|item|loadout_id(item)==Some(id))).and_then(|item|item.get("entries")).and_then(|v|v.as_array()){
            let selected:Vec<_>=entries.iter().take(32).filter_map(|entry|{let url=entry.get("url")?.as_str()?;if !valid_session_url(url){return None}let title=entry.get("title").and_then(|v|v.as_str()).unwrap_or("Trade").chars().take(100).collect();let live=entry.get("live").and_then(|v|v.as_bool()).unwrap_or(false);Some((url.to_string(),title,live,entry.clone()))}).collect();
            if let Some(game)=selected.first().and_then(|(url,_,_,_)|trade_game_url(url)){active_game=game.into();}
            if active_game!=saved_game {inactive_state=serde_json::json!({"sessions":state.get("sessions").cloned().unwrap_or_default(),"focused":state.get("focused").cloned().unwrap_or_default()});}
            restore=selected.into_iter().filter(|(url,_,_,_)|trade_game_url(url).is_none_or(|game|game==active_game)).collect();focused=Some(0);
        }
        let (notification_mode,notification_cooldown)=load_notification_settings();
        let close_to_tray=load_close_to_tray();
        let always_on_top=load_always_on_top();
        window.set_always_on_top(always_on_top);
        let gate_open=load_gate();
        let last_attempt=load_last_rate_fetch().or_else(||rates.as_ref().and_then(|snapshot|fs::metadata(snapshot_path(snapshot.hour)).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|time|time.as_secs())));
        let next_rate_refresh=Instant::now()+Duration::from_secs(rate_wait_seconds(unix_now(),last_attempt));
        let copy_trade_regex=state.get("copy_trade_regex").and_then(|value|value.as_bool()).unwrap_or(true);
        let toast_settings=state.get("toast_settings").and_then(|value|serde_json::from_value(value.clone()).ok()).unwrap_or_default();
        let toast_settings=toast_settings::ToastSettings::validate(toast_settings,&available_sounds());
        let mut shopping=load_shopping();let mut shopping_folders=load_shopping_folders();shopping_tree::reconcile(&mut shopping,&mut shopping_folders);
        let mut app = Self { sign_in_url:None, active_game,default_game,startup_loadout,startup_action:startup_action.clone(),startup_prompt_pending:startup_action=="prompt" && !restore.is_empty() && (keep_sessions || startup_loadout.is_some()),travel_hotkey,deep_search_pages,copy_trade_regex,last_travel_seller:None,hotkey_error:None,inactive_state, fetch_budget:fetch_budget::FetchBudget::new(), window, shell, context, sessions: Vec::new(), pending_sessions:VecDeque::new(), session_starts:VecDeque::new(), loadouts, shopping, shopping_folders, shopping_dialog_open:false, shell_popup_open:false, report_consent:load_report_consent(), pending_report:None, pending_general_report:None, favorites: load_favorites(), used_sounds, expanded: None, next_id: 1, next_queue_id:1, creation_count, sidebar_width,sidebar_collapsed,default_zoom, proxy, #[cfg(debug_assertions)] trace_sender:dev_trace::start_writer(data_dir().join("trade-trace.jsonl")), rates, retention_hours, keep_sessions,restart_live,only_live,teleport_anyway,close_to_tray,always_on_top,gate_open,gate_step:0,gate_started:None,notification_mode,notification_cooldown,toast_settings, restoring:true, tray_hidden:false, next_rate_refresh, rate_fetching:false };
        app.layout();
        app.update_data_usage();
        app.update_session_settings();
        let game_json=serde_json::to_string(&app.active_game).unwrap_or_default();let _=app.shell.evaluate_script(&format!("setGame({game_json})"));
        if startup_action!="none" && (keep_sessions || startup_loadout.is_some()) {for (index,(url,title,live,saved)) in restore.into_iter().enumerate() {let url=if live&&!restart_live {paused_url(&url)}else{url};app.queue_session(url,Some(title),live,Some(saved),focused==Some(index));}app.pump_sessions();app.layout();}
        app.restoring=false;
        app.save_session_state();
        Ok(app)
    }

    fn refresh_shopping_league(&self){
        let game=self.active_game.clone();let proxy=self.proxy.clone();
        std::thread::spawn(move||{let result=shopping::current_league(&game);let _=proxy.send_event(Command::ShoppingLeague(game,result));});
    }

    fn switch_game(&mut self, game:&str) {
        if !matches!(game,"poe1"|"poe2") || self.active_game==game {return}
        self.save_session_state();
        let current=fs::read(sessions_path()).ok().and_then(|bytes|serde_json::from_slice::<serde_json::Value>(&bytes).ok()).unwrap_or_default();
        let outgoing=serde_json::json!({"sessions":current.get("sessions").cloned().unwrap_or_default(),"focused":current.get("focused").cloned().unwrap_or_default()});
        let incoming=std::mem::replace(&mut self.inactive_state,outgoing);
        self.fetch_budget.clear_pending();
        self.pending_sessions.clear();
        self.sessions.clear();
        self.expanded=None;
        self.sign_in_url=None;
        self.active_game=game.into();
        self.session_starts.clear();
        if self.keep_sessions {
            let focused=incoming.get("focused").and_then(|v|v.as_u64()).map(|v|v as usize);
            if let Some(entries)=incoming.get("sessions").and_then(|v|v.as_array()) {for (index,entry) in entries.iter().take(32).enumerate() {
                let Some(url)=entry.get("url").and_then(|v|v.as_str()).filter(|url|valid_session_url(url)) else {continue};
                let live=entry.get("live").and_then(|v|v.as_bool()).unwrap_or(false);
                let title=entry.get("title").and_then(|v|v.as_str()).unwrap_or("Trade").chars().take(100).collect();
                let target=if live&&!self.restart_live {paused_url(url)}else{url.into()};
                self.queue_session(target,Some(title),live,Some(entry.clone()),focused==Some(index));
            }}
        }
        let game_json=serde_json::to_string(game).unwrap_or_default();
        let _=self.shell.evaluate_script(&format!("setGame({game_json})"));
        self.pump_sessions();
        self.layout();
        self.save_session_state();
        self.publish_shopping();
        self.refresh_shopping_league();
    }

    fn add(&mut self) {
        if self.sessions.len()+self.pending_sessions.len()>=32{return}
        self.creation_count+=1;
        self.add_url(if self.active_game=="poe2" {TRADE2_URL}else{TRADE_URL},None,false,None);
    }

    fn queue_session(&mut self,url:String,title:Option<String>,retained_live:bool,saved:Option<serde_json::Value>,focus:bool) {
        if !valid_session_url(&url)||self.sessions.len()+self.pending_sessions.len()>=32{return}
        let queue_id=self.next_queue_id;self.next_queue_id+=1;self.pending_sessions.push_back(PendingSession{queue_id,url,title,retained_live,saved,focus});
    }

    fn next_session_start(&self)->Option<Instant> {
        if self.tray_hidden||self.startup_prompt_pending||self.pending_sessions.is_empty(){return None}
        let now=Instant::now();
        let gap=self.session_starts.back().map(|last|*last+Duration::from_secs(10)).unwrap_or(now);
        let window=if self.session_starts.len()>=4 {self.session_starts.front().map(|oldest|*oldest+Duration::from_secs(61)).unwrap_or(now)}else{now};
        Some(gap.max(window))
    }

    fn pump_sessions(&mut self) {
        if self.next_session_start().is_none_or(|due|due>Instant::now()){return}
        let Some(pending)=self.pending_sessions.pop_front() else{return};
        let previous_focus=self.expanded;
        let id=self.next_id;
        self.session_starts.push_back(Instant::now());
        while self.session_starts.len()>4{self.session_starts.pop_front();}
        self.add_url(&pending.url,pending.title,pending.retained_live,pending.saved);
        if !pending.focus {self.expanded=previous_focus;self.layout();}
        else if self.sessions.iter().any(|session|session.id==id){self.expanded=Some(id);self.layout();}
        self.save_session_state();
    }

    fn add_url(&mut self,url:&str,title:Option<String>,retained_live:bool,saved:Option<serde_json::Value>) {
        if !valid_session_url(url){return;}
        let id = self.next_id; self.next_id += 1;
        let p = self.proxy.clone();
        let init_script=fetch_gate::script(id)+&trade_script(id);
        #[cfg(debug_assertions)] let init_script=init_script+&dev_trace::script(id);
        let view = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(url)
            .with_initialization_script(init_script)
            .with_bounds(rect(0,0,100,100))
            .with_ipc_handler(move |m| {
                let body = m.body(); let mut parts=body.splitn(3,':');
                let command=parts.next().unwrap_or_default();
                if parts.next().and_then(|v|v.parse::<usize>().ok()) != Some(id) { return; }
                let event=match command { #[cfg(debug_assertions)] "trace"=>Command::Trace(id,parts.next().unwrap_or_default().to_string()), "fetch-queue"=>{let Some(request)=parts.next().and_then(|value|value.parse().ok()) else{return};Command::FetchQueue(id,request)}, "fetch-finished"=>{let Ok(data)=serde_json::from_str::<serde_json::Value>(parts.next().unwrap_or_default()) else{return};let Some(request)=data["request"].as_u64() else{return};let policies=data["policies"].as_array().into_iter().flatten().take(4).filter_map(|pair|Some((pair.get(0)?.as_str()?.chars().take(200).collect(),pair.get(1)?.as_str()?.chars().take(200).collect()))).collect();Command::FetchFinished(id,request,policies)}, "fetch-retry"=>{let Some(seconds)=parts.next().and_then(|value|value.parse().ok()) else{return};Command::FetchRetry(id,seconds)}, "trade-ready"=>Command::TradeReady(id), "trade-status"=>Command::TradeStatus(id,parts.next().unwrap_or_default().to_string()), "teleported"=>Command::Teleported(id,parts.next().unwrap_or_default().to_string()), "sign-in-url"=>Command::SignInUrl(id,parts.next().unwrap_or_default().to_string()), "toggle"=>Command::Toggle(id), "focus"=>Command::Focus(id), "modifier"=>Command::ControlHeld(parts.next()==Some("1")), "zoom-step"=>Command::ZoomStep(id,if parts.next()==Some("1"){1}else{-1}), "navigate"=>Command::Navigate(id,parts.next().unwrap_or_default().to_string()), "restore"=>Command::Restore, "close"=>Command::Close(id), "reload"=>Command::Reload(id), "title"=>Command::Title(id,parts.next().unwrap_or_default().to_string()), "icon"=>Command::Icon(id,parts.next().unwrap_or_default().to_string()), "url"=>Command::Url(id,parts.next().unwrap_or_default().to_string()), "league"=>Command::League(id,parts.next().unwrap_or_default().to_string()), "live"=>Command::Live(id,parts.next()==Some("1")), "lowest"=>Command::Lowest(id,parts.next().unwrap_or_default().to_string()), "ping"=>Command::Ping(id,parts.next().unwrap_or_default().to_string()), "ack"=>Command::Ack(id), _=>return };
                let _=p.send_event(event);
            }).build_as_child(&self.window);
        match view { Ok(view)=>{
            match view.webview().cast::<ICoreWebView2_8>() {
                Ok(core)=>if let Err(e)=unsafe { core.SetIsMuted(true) } {eprintln!("Could not mute trade WebView: {e}")},
                Err(e)=>eprintln!("WebView2 audio muting unavailable: {e}"),
            }
            let saved=saved.as_ref();
            let index=self.creation_count.saturating_sub(1);
            let color=saved.and_then(|v|v.get("color")).and_then(|v|v.as_str()).filter(|v|v.len()==7&&v.starts_with('#')&&v[1..].bytes().all(|b|b.is_ascii_hexdigit())).unwrap_or(default_color(index)).to_string();
            let available=available_sounds();
            let active=self.sessions.iter().map(|s|s.sound.clone()).collect();
            let sound=saved.and_then(|v|v.get("sound")).and_then(|v|v.as_str()).filter(|v|available.iter().any(|name|name==*v)).map(str::to_string).unwrap_or_else(||default_sound(index,&available,&self.used_sounds,&active));
            self.used_sounds.insert(sound.clone());
            let icon=saved.and_then(|v|v.get("icon")).and_then(|v|v.as_str()).filter(|v|v.len()<=1500&&v.starts_with("https://")).map(str::to_string);
            let sound_disabled=saved.and_then(|v|v.get("sound_disabled")).and_then(|v|v.as_bool()).unwrap_or(false);
            let pulse_disabled=saved.and_then(|v|v.get("pulse_disabled")).and_then(|v|v.as_bool()).unwrap_or(false);
            let notification_mode=saved.and_then(|v|v.get("notification_mode")).and_then(|v|v.as_str()).filter(|v|valid_notification_mode(v)).map(str::to_string);
            let notification_cooldown=saved.and_then(|v|v.get("notification_cooldown")).and_then(|v|v.as_u64()).filter(|v|valid_notification_cooldown(*v));
            let pulse_length=saved.and_then(|v|v.get("pulse_length")).and_then(|v|v.as_str()).and_then(parse_pulse_length).unwrap_or(None);
            let threshold=saved.and_then(|v|v.get("threshold")).and_then(|v|v.as_str()).filter(|v|parse_threshold(v).is_some()).map(str::to_string);
            let auto_travel=saved.and_then(|v|v.get("m2").or_else(||v.get(&*String::from_utf8_lossy(&[97,117,116,111,95,116,114,97,118,101,108])))).and_then(|v|v.as_bool()).unwrap_or(false);
            let zoom_override=saved.and_then(|v|v.get("zoom")).and_then(|v|v.as_f64()).filter(|v|valid_zoom(*v));
            if let Err(error)=view.zoom(zoom_override.unwrap_or(self.default_zoom)){eprintln!("Could not set trade view scale: {error}");}
            let custom_title=saved.and_then(|v|v.get("custom_title")).and_then(|v|v.as_bool()).unwrap_or(false);
            self.sessions.push(Session{id,title:title.unwrap_or_else(||format!("Trade {id}")),custom_title,url:url.into(),retained_live,icon,league:None,live:false,pinging:false,pulse_started:None,latest_price:None,lowest_price:None,lowest_by_currency:HashMap::new(),color,sound,sound_disabled,pulse_disabled,pulse_length,pulse_deadline:None,last_ping:None,last_notification:None,unread:0,notification_mode,notification_cooldown,threshold,auto_travel,last_auto_row:None,last_auto_at:None,travel_limit:None,travel_seller:false,zoom_override,visible_state:None,ready:false,travel_pending:false,view});self.expanded=Some(id);self.layout();self.send_session_rates(id);self.save_session_state();}, Err(e)=>eprintln!("Could not open trade session: {e}") }
    }

    fn layout(&mut self) {
        self.layout_impl(true);
    }

    fn layout_impl(&mut self,refresh_sidebar:bool) {
        if self.tray_hidden{return}
        let size=self.window.inner_size(); let (w,h)=(size.width.max(1),size.height.max(1));
        let _=self.shell.set_bounds(rect(0,0,w,h));
        let _=self.shell.evaluate_script(&format!("setMaximized({})",self.window.is_maximized()));
        let mode=if self.sessions.is_empty()&&self.pending_sessions.is_empty(){"empty"}else if self.expanded.is_some(){"focused"}else{"overview"};
        let collapsed=self.sidebar_collapsed&&mode=="focused";
        let panel_width=(self.sidebar_width as i32).clamp(160,(w as i32-220).max(160)).min(w as i32/2);
        let sidebar=if collapsed{0}else{panel_width};
        let _=self.shell.evaluate_script(&format!("setSidebar({panel_width},'{mode}',{collapsed})"));
        if refresh_sidebar {self.update_sidebar();}
        let sign_in=self.sign_in_url.as_ref().filter(|(id,_)|self.expanded==Some(*id)).map(|(_,url)|url.as_str());
        let payload=serde_json::to_string(&sign_in).unwrap_or_else(|_|"null".into());
        let id=self.expanded.unwrap_or(0);let _=self.shell.evaluate_script(&format!("setSignInAddress({payload},{id})"));
        let main_w=(w as i32-sidebar-if collapsed{85}else{30}).max(1) as u32;
        for s in &mut self.sessions {
            let focused=self.expanded==Some(s.id) && !self.shopping_dialog_open && !self.shell_popup_open;
            if focused { let top=if sign_in.is_some(){TITLEBAR_HEIGHT+110}else{TITLEBAR_HEIGHT+10};let _=s.view.set_bounds(rect(10,top,main_w,(h as i32-top-10).max(1) as u32)); }
            if s.visible_state!=Some(focused) {
                let _=s.view.set_visible(focused);
                if let Ok(core)=s.view.webview().cast::<ICoreWebView2_19>() {
                    let level=if focused {COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL}else{COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW};
                    if let Err(error)=unsafe{core.SetMemoryUsageTargetLevel(level)} {eprintln!("Could not set WebView2 memory target: {error}");}
                }
                let _=s.view.evaluate_script(&format!("window.postMessage({{prosperoExpanded:{focused}}},'*')"));
                s.visible_state=Some(focused);
            }
        }
    }

    fn update_sidebar(&self) {
        if self.tray_hidden{return}
        let mut sessions:Vec<_>=self.sessions.iter().map(|s|serde_json::json!({"id":s.id,"title":s.title,"icon":s.icon,"live":s.live,"unread":s.unread,"pinging":s.pinging && !s.pulse_disabled,"pulse_elapsed":s.pulse_started.map(|start|start.elapsed().as_millis()%2800).unwrap_or(0),"color":s.color,"price":self.display_price(s,s.latest_price.as_deref()),"lowest":self.display_price(s,s.lowest_price.as_deref()),"fetch_pending":self.fetch_budget.pending_for(s.id),"fetch_next":self.fetch_budget.next_session()==Some(s.id)})).collect();
        for pending in &self.pending_sessions {sessions.push(serde_json::json!({"id":format!("queued-{}",pending.queue_id),"title":pending.title.as_deref().unwrap_or("New trade"),"icon":pending.saved.as_ref().and_then(|saved|saved.get("icon")).and_then(|icon|icon.as_str()),"queued":true,"queue_index":pending.queue_id,"live":pending.retained_live,"unread":0,"pinging":false,"color":"#454b55","price":null,"lowest":null}));}
        let payload=serde_json::to_string(&sessions).unwrap_or_else(|_|"[]".into());
        let active=self.expanded.map_or("null".into(),|id|id.to_string());
        let _=self.shell.evaluate_script(&format!("setSessions({payload},{active})"));
        let now=Instant::now();
        let budget=serde_json::json!({"recent_ages_ms":self.fetch_budget.recent_ages_ms(now),"pending":self.fetch_budget.pending_total(),"blocked_seconds":self.fetch_budget.blocked_seconds(now)});
        let _=self.shell.evaluate_script(&format!("setFetchBudget({budget})"));
        let blocked=self.fetch_budget.blocked_seconds(now);
        for session in &self.sessions {let _=session.view.evaluate_script(&format!("window.postMessage({{prosperoFetchBlocked:{blocked}}},'*')"));}
        let selected=self.expanded.and_then(|id|self.sessions.iter().find(|s|s.id==id));
        let league=selected.and_then(|s|s.league.as_deref()).or_else(||self.rates.as_ref().map(|r|r.default_league.as_str()));
        let rate=league.and_then(|name|self.rates.as_ref()?.by_league.get(name)?.get("divine").copied());
        let label=rate.map(|v|format!("1d : {}c",number(v))).unwrap_or_else(||"1d : —c".into());
        let tip=match (&self.rates,league){(Some(snapshot),Some(name))=>format!("{name} · exchange hour starting at Unix {}",snapshot.hour),_=>"Exchange rate unavailable".into()};
        let _=self.shell.evaluate_script(&format!("setRate({},{})",serde_json::to_string(&label).unwrap(),serde_json::to_string(&tip).unwrap()));
    }

    fn update_data_usage(&self) {
        let (count,bytes)=prune_snapshots(self.retention_hours);
        let _=self.shell.evaluate_script(&format!("setDataUsage({},{count},{bytes})",self.retention_hours));
    }

    fn settings_snapshot(&self) -> serde_json::Value {
        let (count,bytes)=prune_snapshots(self.retention_hours);
        let size=if bytes<1024 {format!("{bytes} B")}else if bytes<1_048_576 {format!("{:.1} KB",bytes as f64/1024.0)}else{format!("{:.1} MB",bytes as f64/1_048_576.0)};
        let loadouts:Vec<_>=self.loadouts.iter().filter_map(|item|Some(serde_json::json!({"id":loadout_id(item)?,"name":item.get("name")?.as_str()?}))).collect();
        serde_json::json!({
            "default_game":self.default_game,"startup_loadout":self.startup_loadout,"startup_action":self.startup_action,"deep_search_pages":self.deep_search_pages,
            "travel_hotkey":self.travel_hotkey,"hotkey_error":self.hotkey_error,"notification_mode":self.notification_mode,
            "notification_cooldown":self.notification_cooldown,"close_to_tray":self.close_to_tray,"always_on_top":self.always_on_top,
            "keep_sessions":self.keep_sessions,"restart_live":self.restart_live,"only_live":self.only_live,
            "teleport_anyway":self.teleport_anyway,"copy_trade_regex":self.copy_trade_regex,"retention":self.retention_hours,"snapshot_count":count,"snapshot_size":size,
            "loadouts":loadouts,"sounds":available_sounds(),"toast":self.toast_settings
        })
    }

    fn update_session_settings(&self) {
        let _=self.shell.evaluate_script(&format!("setSessionSettings({},{},{},{})",self.keep_sessions,self.restart_live,self.only_live,self.teleport_anyway));
        let _=self.shell.evaluate_script(&format!("setDeepSearchPages({})",self.deep_search_pages));
        for session in &self.sessions {let _=session.view.evaluate_script(&format!("window.postMessage({{prosperoDeepPages:{}}},'*')",self.deep_search_pages));}
        let game=serde_json::to_string(&self.default_game).unwrap_or_default();let _=self.shell.evaluate_script(&format!("setDefaultGame({game})"));
        let _=self.shell.evaluate_script(&format!("setCloseBehavior({})",self.close_to_tray));
        let _=self.shell.evaluate_script(&format!("setAlwaysOnTop({})",self.always_on_top));
        let label=serde_json::to_string(&self.travel_hotkey).unwrap_or_default();
        let error=serde_json::to_string(&self.hotkey_error).unwrap_or_else(|_|"null".into());
        let _=self.shell.evaluate_script(&format!("setTravelHotkey({label},{error})"));
        let _=self.shell.evaluate_script(&format!("setGate({})",self.gate_open));
        let mode=serde_json::to_string(&self.notification_mode).unwrap_or_default();
        let _=self.shell.evaluate_script(&format!("setNotificationSettings({mode},{})",self.notification_cooldown));
    }

    fn update_toast_enabled(&self) {
        for session in &self.sessions {
            let _=session.view.evaluate_script(&format!("window.postMessage({{prosperoToastsEnabled:{}}},'*')",self.toast_settings.enabled));
        }
    }

    fn save_session_state(&self) {
        if self.restoring {return;}
        let retained:Vec<_>=if self.keep_sessions {self.sessions.iter().filter(|s|!self.only_live||s.live||s.retained_live).collect()}else{Vec::new()};
        let focused=self.expanded.and_then(|id|retained.iter().position(|s|s.id==id)).or_else(||self.pending_sessions.iter().filter(|pending|!self.only_live||pending.retained_live).position(|pending|pending.focus).map(|index|retained.len()+index));
        let mut entries:Vec<_>=retained.iter().map(|s|{
            let live=s.live||s.retained_live;
            let url=if live {live_url(&s.url)}else{s.url.clone()};
            serde_json::json!({"url":url,"title":s.title,"custom_title":s.custom_title,"live":live,"icon":s.icon,"color":s.color,"sound":s.sound,"sound_disabled":s.sound_disabled,"pulse_disabled":s.pulse_disabled,"pulse_length":pulse_length_code(s.pulse_length),"notification_mode":s.notification_mode,"notification_cooldown":s.notification_cooldown,"threshold":s.threshold,"m2":s.auto_travel,"zoom":s.zoom_override})
        }).collect();
        if self.keep_sessions {for pending in &self.pending_sessions {
            if self.only_live&&!pending.retained_live {continue}
            let mut entry=pending.saved.clone().unwrap_or_else(||serde_json::json!({}));
            if let Some(object)=entry.as_object_mut(){object.insert("url".into(),serde_json::json!(if pending.retained_live{live_url(&pending.url)}else{pending.url.clone()}));object.insert("title".into(),serde_json::json!(pending.title));object.insert("live".into(),serde_json::json!(pending.retained_live));}
            entries.push(entry);
        }}
        let state=serde_json::json!({"enabled":self.keep_sessions,"restart_live":self.restart_live,"only_live":self.only_live,"teleport_anyway":self.teleport_anyway,"close_to_tray":self.close_to_tray,"always_on_top":self.always_on_top,"k1":self.gate_open,"notification_mode":self.notification_mode,"notification_cooldown":self.notification_cooldown,"toast_settings":self.toast_settings,"sidebar_width":self.sidebar_width,"sidebar_collapsed":self.sidebar_collapsed,"default_zoom":self.default_zoom,"focused":focused,"creation_count":self.creation_count,"used_sounds":self.used_sounds,"sessions":entries,"active_game":self.active_game,"default_game":self.default_game,"startup_loadout":self.startup_loadout.map(|id|id.to_string()),"startup_action":self.startup_action,"travel_hotkey":self.travel_hotkey,"deep_search_pages":self.deep_search_pages,"copy_trade_regex":self.copy_trade_regex,"inactive_state":if self.keep_sessions {self.inactive_state.clone()}else{serde_json::json!({"sessions":[],"focused":null})}});
        let path=sessions_path();
        if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
        if let Ok(bytes)=serde_json::to_vec(&state){if let Err(error)=fs::write(path,bytes){eprintln!("Could not save trade sessions: {error}");}}
    }

    fn saved_entry(session:&Session) -> serde_json::Value {
        let live=session.live||session.retained_live;
        serde_json::json!({"url":if live {live_url(&session.url)}else{session.url.clone()},"title":session.title,"custom_title":session.custom_title,"live":live,"icon":session.icon,"color":session.color,"sound":session.sound,"sound_disabled":session.sound_disabled,"pulse_disabled":session.pulse_disabled,"pulse_length":pulse_length_code(session.pulse_length),"notification_mode":session.notification_mode,"notification_cooldown":session.notification_cooldown,"threshold":session.threshold,"m2":session.auto_travel,"zoom":session.zoom_override})
    }

    fn publish_loadouts(&self) {
        let items:Vec<_>=self.loadouts.iter().map(|item|{let mut entry=item.clone();if let (Some(id),Some(object))=(loadout_id(item),entry.as_object_mut()){object.insert("id".into(),serde_json::Value::String(id.to_string()));}entry}).collect();
        if let Ok(payload)=serde_json::to_string(&items){let _=self.shell.evaluate_script(&format!("setLoadouts({payload})"));}
        let selected=self.startup_loadout.map_or("null".into(),|id|serde_json::to_string(&id.to_string()).unwrap_or_default());
        let _=self.shell.evaluate_script(&format!("setStartupLoadout({selected})"));
    }

    fn publish_shopping(&self){
        let items=serde_json::to_string(&self.shopping).unwrap_or_else(|_|"[]".into());
        let folders=serde_json::to_string(&self.shopping_folders).unwrap_or_else(|_|"[]".into());
        let game=serde_json::to_string(&self.active_game).unwrap_or_default();
        let _=self.shell.evaluate_script(&format!("setShopping({items},{game},{folders})"));
    }
    fn save_shopping(&self){
        let path=shopping_path();if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
        if let Ok(bytes)=serde_json::to_vec(&self.shopping){if let Err(error)=fs::write(path,bytes){eprintln!("Could not save shopping list: {error}");}}
        if let Ok(bytes)=serde_json::to_vec(&self.shopping_folders){if let Err(error)=fs::write(shopping_folders_path(),bytes){eprintln!("Could not save shopping folders: {error}");}}
        self.publish_shopping();
    }
    fn save_loadouts(&self) {
        let path=loadouts_path();if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
        if let Ok(bytes)=serde_json::to_vec(&self.loadouts){if let Err(error)=fs::write(path,bytes){eprintln!("Could not save loadouts: {error}");}}
    }

    fn session_rates<'a>(&'a self, session:&Session) -> Option<&'a HashMap<String,f64>> {
        let snapshot=self.rates.as_ref()?;
        let league=session.league.as_deref().unwrap_or(&snapshot.default_league);
        snapshot.by_league.get(league)
    }

    fn display_price(&self,session:&Session,price:Option<&str>) -> Option<String> {
        let price=price?;
        let Some((amount,currency,_))=parsed_price(price) else {return Some(price.into())};
        let Some(rates)=self.session_rates(session) else {return Some(price.into())};
        let (Some(rate),Some(divine))=(rates.get(&currency),rates.get("divine")) else {return Some(price.into())};
        let chaos=amount*rate;
        let conversion=if currency=="divine" {format!("{}c",number(chaos))}
          else if currency=="chaos" {format!("{}d",number(chaos/divine))}
          else {format!("{}c / {}d",number(chaos),number(chaos/divine))};
        Some(format!("{price} ({conversion})"))
    }

    fn send_session_rates(&self,id:usize) {
        let Some(session)=self.sessions.iter().find(|s|s.id==id) else {return};
        let rates=self.session_rates(session).cloned().unwrap_or_default();
        if let Ok(payload)=serde_json::to_string(&rates){let _=session.view.evaluate_script(&format!("window.postMessage({{prosperoRates:{payload}}},'*')"));}
    }

    fn send_travel(&mut self,id:usize) {
        let previous_seller=serde_json::to_string(&self.last_travel_seller).unwrap_or_else(|_|"null".into());
        if let Some(session)=self.sessions.iter_mut().find(|s|s.id==id) {
            if !session.ready || !session.travel_pending {return;}
            let limit=serde_json::to_string(&session.travel_limit.as_ref().map(|(amount,currency)|serde_json::json!({"amount":amount,"currency":currency}))).unwrap_or_else(|_|"null".into());
            let script=format!("window.postMessage({{prosperoTravel:true,prosperoSeller:{},prosperoConfirm:{},prosperoLimit:{limit},prosperoPreviousSeller:{previous_seller}}},'*')",session.travel_seller,self.teleport_anyway);
            if session.view.evaluate_script(&script).is_ok(){session.travel_pending=false;session.travel_limit=None;session.travel_seller=false;}
        }
    }

    fn maybe_refresh_rates(&mut self) {
        if self.tray_hidden || self.rate_fetching || Instant::now()<self.next_rate_refresh {return;}
        self.rate_fetching=true;
        self.next_rate_refresh=Instant::now()+Duration::from_secs(3600);
        save_last_rate_fetch(unix_now());
        let proxy=self.proxy.clone();
        std::thread::spawn(move || {let _=proxy.send_event(Command::Rates(fetch_rates()));});
    }

    fn update_ping_title(session: &Session) {
        let color=serde_json::to_string(&session.color).unwrap_or_else(|_|"\"#f05252\"".into());
        let _=session.view.evaluate_script(&format!("window.postMessage({{prosperoPinging:{},prosperoColor:{color}}},'*')",session.pinging && !session.pulse_disabled));
    }

    fn send_audio(&self, name: &str, preview: bool) {
        let Some((encoded,mime))=sound_data(name) else{return};
        let script=if preview {
            let file=serde_json::to_string(name).unwrap_or_default();
            format!("startPreview({file},'{encoded}','{mime}')")
        } else {format!("playTone('{encoded}','{mime}')")};
        let _=self.shell.evaluate_script(&script);
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::ToastSettings(settings)=>{self.toast_settings=settings.validate(&available_sounds());self.update_toast_enabled();self.save_session_state();},
            Command::RegexReady(id,url,result)=>{
                if !self.copy_trade_regex{return;}
                let Some(session)=self.sessions.iter().find(|session|session.id==id&&session.url==url) else{return};
                let message=match result{
                    Ok(regex) if !regex.text.is_empty()=>match clipboard::copy_text(HWND(self.window.hwnd() as _),&regex.text){
                        Ok(()) if regex.omitted>0=>format!("Search regex copied; {} trade filters are not represented in the in-game search",regex.omitted),
                        Ok(())=>"Search regex copied to clipboard".into(),
                        Err(error)=>format!("Could not copy search regex: {error}"),
                    },
                    Ok(_)=>"No supported item filters to copy as a regex".into(),
                    Err(error)=>format!("Could not generate search regex: {error}"),
                };
                let message=serde_json::to_string(&message).unwrap_or_default();
                let _=session.view.evaluate_script(&format!("window.postMessage({{prosperoRegexStatus:{message}}},'*')"));
            },
            Command::ToastSoundPreview(sound)=>self.send_audio(&sound,false),
            Command::SettingsExtension=>{let _=self.shell.evaluate_script("document.getElementById('extension-settings').click()");self.window.set_focus();},
            Command::OpenSettings|Command::SettingsAction(_)=>{},
            Command::ExtensionInvite(action)=>{
                if matches!(action.as_str(),"dismiss"|"chromium"|"firefox"|"both") {
                    let path=extension_invite_path();
                    if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
                    let _=fs::write(path,b"1");
                }
                match action.as_str(){
                    "chromium"|"firefox"=>open_setup_page(&action),
                    "both"=>{open_setup_page("chromium");open_setup_page("firefox");},
                    _=>{}
                }
            },
            Command::ExternalLinks=>{
                if let Ok(entries)=fs::read_dir(external_link_dir()) {for entry in entries.flatten().take(32) {
                    let path=entry.path();if path.extension().and_then(|v|v.to_str())!=Some("json"){continue}
                    let bytes=fs::read(&path).ok();let _=fs::remove_file(&path);
                    if let Some(url)=bytes.and_then(|v|serde_json::from_slice::<String>(&v).ok()).and_then(|v|external_trade_url(&v)) {
                        if let Some(game)=trade_game_url(&url){self.switch_game(game);}
                        self.queue_session(url,None,false,None,true);
                        self.window.set_visible(true);self.window.set_minimized(false);let _=unsafe{SetForegroundWindow(HWND(self.window.hwnd() as _))};
                    }
                }}
            },
            Command::FetchQueue(id,request)=>{self.fetch_budget.enqueue(id,request);self.update_sidebar();},
            Command::FetchFinished(id,request,policies)=>{self.fetch_budget.finished(id,request,&policies);self.update_sidebar();},
            Command::FetchRetry(id,seconds)=>{self.fetch_budget.retry_after(seconds);if let Some(session)=self.sessions.iter().find(|session|session.id==id){let _=session.view.evaluate_script("window.postMessage({prosperoFetchRetry:true},'*')");}self.update_sidebar();},
            Command::WindowDrag=>{let _=self.window.drag_window();},
            Command::WindowResize(direction)=>{let _=self.window.drag_resize_window(direction);},
            Command::WindowMinimize=>self.window.set_minimized(true),
            Command::WindowMaximize=>{self.window.set_maximized(!self.window.is_maximized());self.layout();},
            Command::WindowClose=>{},
            Command::CloseBehavior(to_tray)=>{self.close_to_tray=to_tray;self.update_session_settings();self.save_session_state();},
            Command::AlwaysOnTop(enabled)=>{self.always_on_top=enabled;self.window.set_always_on_top(enabled);self.update_session_settings();self.save_session_state();},
            Command::ShortcutKey(key)=>self.accept_shortcut_key(key),
            #[cfg(debug_assertions)] Command::Trace(id,payload)=>{
                if payload.len()>65536{return}
                let (Some(sender),Ok(event),Some(session))=(&self.trace_sender,serde_json::from_str::<serde_json::Value>(&payload),self.sessions.iter().find(|session|session.id==id)) else{return};
                let recorded_ms=SystemTime::now().duration_since(UNIX_EPOCH).map(|time|time.as_millis()).unwrap_or(0);
                let line=serde_json::json!({"recorded_unix_ms":recorded_ms,"window_id":id,"window_title":session.title,"session_url":session.url,"session_live":session.live,"event":event}).to_string();
                let _=sender.send(line);
            },
            Command::TrayOpen=>self.open_from_tray(),
            Command::TrayHide=>self.hide_to_tray(),
            Command::TrayExit=>{},
            Command::ShellReady=>{let game_json=serde_json::to_string(&self.active_game).unwrap_or_default();let _=self.shell.evaluate_script(&format!("setGame({game_json})"));self.shell_popup_open=!extension_invite_path().exists()||self.report_consent.is_none();self.layout();self.update_data_usage();self.update_session_settings();self.publish_loadouts();self.publish_shopping();self.refresh_shopping_league();if self.startup_prompt_pending{let slides:Vec<_>=self.pending_sessions.iter().map(|pending|serde_json::json!({"title":pending.title,"url":pending.url,"icon":pending.saved.as_ref().and_then(|item|item.get("icon"))})).collect();if let Ok(payload)=serde_json::to_string(&slides){let _=self.shell.evaluate_script(&format!("showStartupRestore({payload})"));}}else if self.report_consent.is_none(){let _=self.shell.evaluate_script("showReportConsent()");}else if !extension_invite_path().exists(){let _=self.shell.evaluate_script("showExtensionInvite()");}},
            Command::SaveLoadout(payload)=>{
                let Ok(value)=serde_json::from_str::<serde_json::Value>(&payload) else{return};
                let Some(name)=value.get("name").and_then(|v|v.as_str()).map(str::trim).filter(|s|!s.is_empty()&&s.len()<=80) else{return};
                let category=value.get("category").and_then(|v|v.as_str()).unwrap_or("").trim();if category.len()>50{return}
                let icon=value.get("icon").and_then(|v|v.as_str()).unwrap_or("⚔");if icon.len()>16{return}
                let color=value.get("color").and_then(|v|v.as_str()).unwrap_or("#b99760");if color.len()!=7||!color.starts_with('#')||!color[1..].bytes().all(|b|b.is_ascii_hexdigit()){return}
                let selected=value.get("session").and_then(|v|v.as_u64()).map(|v|v as usize);
                let picked=value.get("sessions").and_then(|v|v.as_array()).map(|values|values.iter().filter_map(|v|v.as_u64()).map(|v|v as usize).collect::<BTreeSet<_>>());
                let entries:Vec<_>=self.sessions.iter().filter(|s|selected.is_none_or(|id|s.id==id)&&picked.as_ref().is_none_or(|ids|ids.contains(&s.id))).take(32).map(Self::saved_entry).collect();
                if entries.is_empty()||self.loadouts.len()>=100{return}
                let id=SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_nanos() as u64).unwrap_or(0);
                self.loadouts.push(serde_json::json!({"id":id.to_string(),"name":name,"category":category,"icon":icon,"color":color,"entries":entries}));
                self.save_loadouts();self.publish_loadouts();
            },
            Command::LoadLoadout(id,replace)=>{
                let Some(entries)=self.loadouts.iter().find(|item|loadout_id(item)==Some(id)).and_then(|item|item.get("entries")).and_then(|v|v.as_array()).cloned() else{return};
                let valid:Vec<_>=entries.into_iter().take(32).filter_map(|entry|{let url=entry.get("url")?.as_str()?;if !valid_session_url(url){return None}let title=entry.get("title").and_then(|v|v.as_str()).unwrap_or("Trade").chars().take(100).collect();let live=entry.get("live").and_then(|v|v.as_bool()).unwrap_or(false);Some((url.to_string(),title,live,entry))}).collect();
                if valid.is_empty(){return}
                if replace{self.sessions.clear();self.pending_sessions.clear();self.expanded=None;self.layout();}
                let previous_pending=self.pending_sessions.len();
                for (index,(url,title,live,saved)) in valid.into_iter().take(32usize.saturating_sub(self.sessions.len()+self.pending_sessions.len())).enumerate(){let target=if live&&!self.restart_live{paused_url(&url)}else{url};self.queue_session(target,Some(title),live,Some(saved),index==0);}
                let added=self.pending_sessions.len()-previous_pending;
                self.pending_sessions.rotate_right(added);
                self.pump_sessions();
                self.layout();
                self.save_session_state();
            },
            Command::DeleteLoadout(id)=>{let before=self.loadouts.len();self.loadouts.retain(|item|loadout_id(item)!=Some(id));if self.loadouts.len()!=before{if self.startup_loadout==Some(id){self.startup_loadout=None;self.save_session_state();}self.save_loadouts();self.publish_loadouts();}},
            Command::ControlHeld(held)=>{let _=self.shell.evaluate_script(&format!("setControlHeld({held})"));},
            Command::SidebarWidth(width,commit)=>{if (160..=900).contains(&width){self.sidebar_width=width;self.layout_impl(false);if commit{self.save_session_state();}}},
            Command::SidebarCollapse(collapsed)=>{if self.sidebar_collapsed!=collapsed{self.sidebar_collapsed=collapsed;self.layout_impl(false);self.save_session_state();}},
            Command::SessionZoom(id,value)=>{if value.is_none_or(valid_zoom){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){let zoom=value.unwrap_or(self.default_zoom);if s.view.zoom(zoom).is_ok(){s.zoom_override=value;self.save_session_state();}}}},
            Command::DefaultZoom(value)=>{if valid_zoom(value){self.default_zoom=value;for s in &self.sessions{if s.zoom_override.is_none(){let _=s.view.zoom(value);}}self.save_session_state();}},
            Command::NotificationMode(id,value)=>{
                if value!="default"&&!valid_notification_mode(&value){return}
                if let Some(id)=id {if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.notification_mode=if value=="default"{None}else{Some(value)};s.pinging=false;s.pulse_deadline=None;Self::update_ping_title(s);self.update_sidebar();self.save_session_state();}}
                else if value!="default" {self.notification_mode=value;if self.notification_mode=="sound" {for s in &mut self.sessions {if s.notification_mode.is_none(){s.pinging=false;s.pulse_deadline=None;Self::update_ping_title(s);}}self.update_sidebar();}self.update_session_settings();self.save_session_state();}
            },
            Command::NotificationCooldown(id,value)=>{
                if value!=u64::MAX&&!valid_notification_cooldown(value){return}
                if let Some(id)=id {if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.notification_cooldown=if value==u64::MAX{None}else{Some(value)};self.save_session_state();}}
                else if value!=u64::MAX {self.notification_cooldown=value;self.update_session_settings();self.save_session_state();}
            },
            Command::ZoomStep(id,direction)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){let current=s.zoom_override.unwrap_or(self.default_zoom);let next=if direction>0{ZOOM_STEPS.iter().copied().find(|v|*v>current+0.001)}else{ZOOM_STEPS.iter().rev().copied().find(|v|*v<current-0.001)};if let Some(next)=next{if s.view.zoom(next).is_ok(){s.zoom_override=Some(next);self.save_session_state();}}}},
            Command::TradeReady(id)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.ready=true;let focused=self.expanded==Some(id);let _=s.view.evaluate_script(&format!("window.postMessage({{prosperoExpanded:{focused},prosperoDeepPages:{},prosperoToastsEnabled:{}}},'*')",self.deep_search_pages,self.toast_settings.enabled));Self::update_ping_title(s);self.send_session_rates(id);self.send_travel(id);}},
            Command::ShoppingDialog(open)=>{self.shopping_dialog_open=open;self.layout();},
            Command::ShellPopup(open)=>{self.shell_popup_open=open;self.layout();},
            Command::ShoppingLeague(game,result)=>{if self.active_game==game{match result{Ok(league)=>{let _=self.shell.evaluate_script(&format!("setShoppingDefaultLeague({},{})",serde_json::to_string(&game).unwrap(),serde_json::to_string(&league).unwrap()));},Err(error)=>{let _=self.shell.evaluate_script(&format!("shoppingImportDone({})",serde_json::to_string(&error).unwrap()));}}}},
            Command::ImportPob(code,league,name)=>{let proxy=self.proxy.clone();std::thread::spawn(move||{let result=shopping::import(&code,&league);let _=proxy.send_event(Command::ShoppingImported(result,Some(name)));});},
            Command::ImportBetterTrading(code,league)=>{let proxy=self.proxy.clone();std::thread::spawn(move||{let result=shopping::import_better_trading(&code,&league);let _=proxy.send_event(Command::ShoppingImported(result,None));});},
            Command::ShoppingImported(result,name)=>match result{Ok((game,items))=>{let better=name.is_none();let mut count=0usize;let mut next=self.shopping.iter().filter_map(|item|item.get("id").and_then(|id|id.as_u64())).max().unwrap_or(0).saturating_add(1);let category=name.as_deref().map(|requested|shopping_tree::import_name(&self.shopping_folders,&game,requested)).unwrap_or_default();let import_id=next;for mut item in items{if self.shopping.len()>=300{break}item["id"]=serde_json::json!(next);if let Some(name)=item.get("category").and_then(|v|v.as_str()).map(str::to_string){item["category"]=serde_json::json!(format!("{name} · import {import_id}"));}else{item["category"]=serde_json::json!(category);}next=next.saturating_add(1);self.shopping.push(item);count+=1;}shopping_tree::reconcile(&mut self.shopping,&mut self.shopping_folders);self.save_shopping();self.switch_game(&game);let _=self.shell.evaluate_script(&format!("shoppingImportDone({})",serde_json::to_string(&if count==0{"Shopping list is full".into()}else if better{format!("Imported {count} Better Trading searches")}else{format!("Imported {count} items into {category}")}).unwrap()));},Err(error)=>{let _=self.shell.evaluate_script(&format!("shoppingImportDone({})",serde_json::to_string(&error).unwrap()));}},
            Command::RefreshShopping=>{let proxy=self.proxy.clone();let mut items=self.shopping.clone();std::thread::spawn(move||{let count=shopping::regenerate(&mut items);let _=proxy.send_event(Command::ShoppingRefreshed(items,count));});},
            Command::ShoppingRefreshed(items,count)=>{for updated in items {if let Some(current)=self.shopping.iter_mut().find(|item|item["id"]==updated["id"] && item["custom_link"]!=true){current["url"]=updated["url"].clone();current["matched_mods"]=updated["matched_mods"].clone();current["league"]=updated["league"].clone();}}self.save_shopping();let message=format!("Regenerated {count} links");let _=self.shell.evaluate_script(&format!("shoppingImportDone({})",serde_json::to_string(&message).unwrap()));},
            Command::ShoppingReport(payload)=>{
                let Ok(value)=serde_json::from_str::<serde_json::Value>(&payload) else{return};
                let (Some(id),Some(index))=(value["id"].as_u64(),value["index"].as_u64().and_then(|index|usize::try_from(index).ok())) else{return};
                let Some(item)=self.shopping.iter().find(|item|item["id"].as_u64()==Some(id)) else{return};
                if item["mods"].get(index).and_then(serde_json::Value::as_str).is_none(){return}
                if self.report_consent!=Some(true){self.pending_report=Some((id,index));self.shell_popup_open=true;self.layout();let _=self.shell.evaluate_script("showReportConsent()");return}
                let item=item.clone();let proxy=self.proxy.clone();
                std::thread::spawn(move||{let result=shopping_report::send(&item,index);let _=proxy.send_event(Command::ShoppingReportDone(id,index,result));});
            },
            Command::GeneralReport(payload)=>{
                let Ok(value)=serde_json::from_str::<serde_json::Value>(&payload) else{return};
                let Some(message)=value.get("message").and_then(|value|value.as_str()).map(str::trim).filter(|message|!message.is_empty()&&message.chars().count()<=512).map(str::to_string) else{
                    self.command(Command::GeneralReportDone(Err("Enter a report of up to 512 characters".into())));return
                };
                if self.report_consent!=Some(true){self.pending_general_report=Some(message);self.shell_popup_open=true;self.layout();let _=self.shell.evaluate_script("showReportConsent()");return}
                let game=self.active_game.clone();let proxy=self.proxy.clone();
                std::thread::spawn(move||{let result=shopping_report::send_feedback(&message,&game);let _=proxy.send_event(Command::GeneralReportDone(result));});
            },
            Command::ReportConsent(allowed)=>{
                let first_choice=self.report_consent.is_none();
                self.report_consent=Some(allowed);save_report_consent(allowed);
                if first_choice && !extension_invite_path().exists(){let _=self.shell.evaluate_script("showExtensionInvite()");}
                if let Some((id,index))=self.pending_report.take(){
                    if allowed {if let Some(item)=self.shopping.iter().find(|item|item["id"].as_u64()==Some(id)).cloned(){let proxy=self.proxy.clone();std::thread::spawn(move||{let result=shopping_report::send(&item,index);let _=proxy.send_event(Command::ShoppingReportDone(id,index,result));});}}
                    else {self.command(Command::ShoppingReportDone(id,index,Err("Reporting is off. Click Report to change your choice.".into())))}
                }
                if let Some(message)=self.pending_general_report.take(){
                    if allowed {let game=self.active_game.clone();let proxy=self.proxy.clone();std::thread::spawn(move||{let result=shopping_report::send_feedback(&message,&game);let _=proxy.send_event(Command::GeneralReportDone(result));});}
                    else {self.command(Command::GeneralReportDone(Err("Reporting is off. Click Send report to change your choice.".into())))}
                }
            },
            Command::ShoppingReportDone(id,index,result)=>{
                #[cfg(debug_assertions)] dev_diagnostics::record(&format!("modifier report {}: {}",if result.is_ok(){"sent"}else{"failed"},result.as_ref().err().map(String::as_str).unwrap_or("ok")));
                let payload=match result {Ok(())=>serde_json::json!({"ok":true}),Err(message)=>serde_json::json!({"ok":false,"message":message})};
                let _=self.shell.evaluate_script(&format!("shoppingReportDone({id},{index},{payload})"));
            },
            Command::GeneralReportDone(result)=>{
                #[cfg(debug_assertions)] dev_diagnostics::record(&format!("general report {}: {}",if result.is_ok(){"sent"}else{"failed"},result.as_ref().err().map(String::as_str).unwrap_or("ok")));
                let payload=match result {Ok(())=>serde_json::json!({"ok":true}),Err(message)=>serde_json::json!({"ok":false,"message":message})};
                let _=self.shell.evaluate_script(&format!("if(window.generalReportDone)generalReportDone({payload})"));
            },
            Command::ShoppingAction(payload)=>{let Ok(value)=serde_json::from_str::<serde_json::Value>(&payload) else{return};let action=value.get("action").and_then(|v|v.as_str()).unwrap_or("");let id=value.get("id").and_then(|v|v.as_u64());match action{
                "folder-create"=>{let Some(game)=value["game"].as_str() else{return};let Some(name)=value["name"].as_str() else{return};if shopping_tree::create(&mut self.shopping_folders,game,name,value["parent"].as_u64()){self.save_shopping();}},
                "folder-rename"=>{let (Some(game),Some(id),Some(name))=(value["game"].as_str(),id,value["name"].as_str()) else{return};if shopping_tree::rename(&mut self.shopping_folders,game,id,name){self.save_shopping();}},
                "folder-remove"=>{let (Some(game),Some(id))=(value["game"].as_str(),id) else{return};if if value["mode"]=="all" {shopping_tree::remove_with_children(&mut self.shopping,&mut self.shopping_folders,game,id)} else if value["mode"]=="keep" {shopping_tree::remove(&mut self.shopping,&mut self.shopping_folders,game,id)} else {false} {self.save_shopping();}},
                "move"=>{let (Some(game),Some(kind),Some(id))=(value["game"].as_str(),value["kind"].as_str(),id) else{return};let before=value["before_kind"].as_str().zip(value["before_id"].as_u64());if shopping_tree::move_entry(&mut self.shopping,&mut self.shopping_folders,game,kind,id,value["parent"].as_u64(),before){self.save_shopping();}},
                "league-folder"=>{let (Some(game),Some(folder_id),Some(league))=(value["game"].as_str(),value["folder_id"].as_u64(),value["league"].as_str().map(str::trim).filter(|league|!league.is_empty()&&league.len()<=80)) else{return};if !self.shopping_folders.iter().any(|folder|folder["id"]==folder_id&&folder["game"]==game){return}for item in self.shopping.iter_mut().filter(|item|item["game"]==game&&item["folder_id"]==folder_id){if let Some(url)=item["url"].as_str().and_then(|url|shopping::with_league(url,league)){item["url"]=serde_json::json!(url);item["league"]=serde_json::json!(league);}}self.save_shopping();},
                "open"=>{let Some(index)=self.shopping.iter().position(|item|item["id"].as_u64()==id) else{return};let item=&self.shopping[index];let Some(original)=item["url"].as_str().map(str::to_string) else{return};let generated=item["slot"]!="Manual"&&item["custom_link"]!=true;let url=if generated{let Some(url)=shopping::buyout_url(&original) else{let _=self.shell.evaluate_script("shoppingImportDone('Could not update this search link. Regenerate it and try again.')");return};url}else{original.clone()};if generated&&url!=original{self.shopping[index]["url"]=serde_json::json!(url);self.save_shopping();}self.command(Command::AddUrl(url));},
                "base"=>{let Some(item)=self.shopping.iter().find(|item|item["id"].as_u64()==id) else{return};match shopping::base_url(item){Ok(url)=>self.command(Command::AddUrl(url)),Err(message)=>{let _=self.shell.evaluate_script(&format!("shoppingImportDone({})",serde_json::to_string(&message).unwrap()));}}},
                "toggle"=>{if let Some(item)=self.shopping.iter_mut().find(|item|item["id"].as_u64()==id){item["acquired"]=serde_json::json!(!item["acquired"].as_bool().unwrap_or(false));self.save_shopping();}},
                "delete"=>{self.shopping.retain(|item|item["id"].as_u64()!=id);self.save_shopping();},
                "clear"=>{let Some(category)=value.get("category").and_then(|v|v.as_str()) else{return};let game=value.get("game").and_then(|v|v.as_str());self.shopping.retain(|item|!(item["category"].as_str().unwrap_or("Manual")==category && item["game"].as_str()==game));self.save_shopping();},
                "league"=>{let Some(category)=value.get("category").and_then(|v|v.as_str()) else{return};let Some(game)=value.get("game").and_then(|v|v.as_str()) else{return};let Some(league)=value.get("league").and_then(|v|v.as_str()).map(str::trim).filter(|v|!v.is_empty()&&v.len()<=80) else{return};for item in self.shopping.iter_mut().filter(|item|item["category"].as_str().unwrap_or("Manual")==category&&item["game"]==game){if let Some(url)=item["url"].as_str().and_then(|url|shopping::with_league(url,league)){item["url"]=serde_json::json!(url);item["league"]=serde_json::json!(league);}}self.save_shopping();},
                "modifiers"=>{let Some(item)=self.shopping.iter_mut().find(|item|item["id"].as_u64()==id) else{return};let Some(selected)=value.get("selected").and_then(|v|v.as_array()) else{return};if selected.len()>20{return}let count=item["mods"].as_array().map_or(0,Vec::len);let mut indices:Vec<usize>=selected.iter().filter_map(|v|v.as_u64()).filter_map(|v|usize::try_from(v).ok()).filter(|v|*v<count).collect();indices.sort_unstable();indices.dedup();if indices.len()!=selected.len(){return}match shopping::selected_url(item,&indices){Ok((url,matched))=>{item["url"]=serde_json::json!(url);item["selected_mods"]=serde_json::json!(indices);item["matched_mods"]=serde_json::json!(matched);item["reviewed"]=serde_json::json!(true);item["custom_link"]=serde_json::json!(false);self.save_shopping();let _=self.shell.evaluate_script("shoppingModifiersDone(null)");},Err(error)=>{let payload=serde_json::json!({"message":error.message,"unmatched":error.unmatched});let _=self.shell.evaluate_script(&format!("shoppingModifiersDone({payload})"));}}},
                "url"=>{if let (Some(item),Some(url))=(self.shopping.iter_mut().find(|item|item["id"].as_u64()==id),value.get("url").and_then(|v|v.as_str()).filter(|url|valid_trade_url(url))){item["url"]=serde_json::json!(url);item["custom_link"]=serde_json::json!(true);self.save_shopping();}},
                "add"=>{let game=value.get("game").and_then(|v|v.as_str()).unwrap_or("");let title=value.get("title").and_then(|v|v.as_str()).unwrap_or("").trim();let url=value.get("url").and_then(|v|v.as_str()).unwrap_or("");if matches!(game,"poe1"|"poe2")&&title.len()<=100&&!title.is_empty()&&valid_trade_url(url)&&self.shopping.len()<300{let folder_id=value.get("folder_id").and_then(|v|v.as_str()).and_then(|v|v.parse::<u64>().ok()).filter(|folder_id|self.shopping_folders.iter().any(|folder|folder["id"]==*folder_id&&folder["game"]==game));let order=(self.shopping.len()+self.shopping_folders.len()) as i64;let id=self.shopping.iter().filter_map(|item|item["id"].as_u64()).max().unwrap_or(0).saturating_add(1);self.shopping.push(serde_json::json!({"id":id,"game":game,"title":title,"slot":"Manual","base":"","mods":[],"url":url,"acquired":false,"category":"Manual","folder_id":folder_id,"order":order}));self.save_shopping();}},
                _=>{}
            }},
            Command::SignInUrl(id,url)=>{if let Some(session)=self.sessions.iter().find(|s|s.id==id) {self.sign_in_url=if url.is_empty(){None}else{session.view.url().ok().filter(|actual|actual.len()<4096).map(|actual|(id,actual))};self.layout();}},
            Command::SwitchGame(game)=>self.switch_game(&game),
            Command::DefaultGame(game)=>{if matches!(game.as_str(),"poe1"|"poe2"){self.default_game=game;self.update_session_settings();self.save_session_state();}},
            Command::SetDeepSearchPages(pages)=>{if (1..=10).contains(&pages){self.deep_search_pages=pages;self.update_session_settings();self.save_session_state();}},
            Command::StartupAction(action)=>{if matches!(action.as_str(),"prompt"|"auto"|"none"){self.startup_action=action;self.save_session_state();}},
            Command::StartupRestore(restore)=>{if self.startup_prompt_pending{self.startup_prompt_pending=false;if !restore{self.pending_sessions.clear();}self.shell_popup_open=false;self.layout();self.save_session_state();if restore{self.pump_sessions();}if self.report_consent.is_none(){self.shell_popup_open=true;self.layout();let _=self.shell.evaluate_script("showReportConsent()");}else if !extension_invite_path().exists(){self.shell_popup_open=true;self.layout();let _=self.shell.evaluate_script("showExtensionInvite()");}}},
            Command::StartupLoadout(id)=>{if id.is_none_or(|id|self.loadouts.iter().any(|item|loadout_id(item)==Some(id))){self.startup_loadout=id;self.publish_loadouts();self.save_session_state();}},
            Command::Add=>self.add(),
            Command::AddUrl(input)=>{if let Some(url)=normalize_address(&input){if let Some(game)=trade_game_url(&url){self.switch_game(game);}self.queue_session(url,None,false,None,true);self.pump_sessions();self.layout();self.save_session_state();}},
            Command::Toggle(id)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.pinging=false;s.pulse_deadline=None;s.unread=0;Self::update_ping_title(s);self.expanded=if self.expanded==Some(id){None}else{Some(id)};self.layout();self.save_session_state();}},
            Command::Focus(id)=>{if self.expanded!=Some(id) && self.sessions.iter().any(|s|s.id==id){self.expanded=Some(id);if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.unread=0;s.pinging=false;s.pulse_deadline=None;Self::update_ping_title(s);}self.layout();self.save_session_state();}},
            Command::Travel(id)|Command::TravelSeller(id)=>{if !self.sessions.iter().any(|s|s.id==id){return;}if matches!(command,Command::TravelSeller(_))&&self.copy_trade_regex{if let Some(session)=self.sessions.iter().find(|s|s.id==id){let url=session.url.clone();let proxy=self.proxy.clone();std::thread::spawn(move||{let result=trade_regex::from_url(&url);let _=proxy.send_event(Command::RegexReady(id,url,result));});}}self.expanded=Some(id);if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.pinging=false;s.pulse_deadline=None;s.unread=0;s.travel_limit=None;s.travel_seller=matches!(command,Command::TravelSeller(_));s.travel_pending=true;Self::update_ping_title(s);}self.layout();self.save_session_state();self.send_travel(id);},
            Command::SetHotkey(_)|Command::HotkeyTravel|Command::HotkeySeller|Command::HotkeyRefresh|Command::TradeStatus(_,_)=>{},
            #[cfg(debug_assertions)] Command::PriceHotkey(_)|Command::PriceClipboard|Command::PriceCopied(_,_)|Command::PriceAction(_)|Command::PriceResult(_,_)=>{},
            Command::Teleported(id,seller)=>{if seller.len()<=100&&self.sessions.iter().any(|session|session.id==id){self.last_travel_seller=if seller.is_empty(){None}else{Some(seller)};}},
            Command::Navigate(id,input)=>{if let Some(target)=normalize_address(&input){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){match s.view.load_url(&target){Ok(())=>{s.url=target.clone();s.ready=false;s.travel_pending=false;s.live=false;s.retained_live=false;s.pinging=false;s.pulse_deadline=None;if !valid_trade_url(&target){s.title=reqwest::Url::parse(&target).ok().and_then(|url|url.host_str().map(str::to_string)).unwrap_or_else(||"Web page".into());s.icon=None;}self.update_sidebar();self.save_session_state();},Err(error)=>eprintln!("Could not navigate WebView: {error}")}}}},
            Command::Restore=>{if self.expanded.take().is_some(){self.layout();self.save_session_state();}},
            Command::Close(id)=>{self.fetch_budget.remove_session(id);self.sessions.retain(|s|s.id!=id);if self.expanded==Some(id){self.expanded=None;}self.layout();self.save_session_state();},
            Command::CloseQueued(id)=>{if let Some(index)=self.pending_sessions.iter().position(|pending|pending.queue_id==id){self.pending_sessions.remove(index);self.layout();self.save_session_state();}},
            Command::CloseAll=>{self.fetch_budget.clear_pending();self.pending_sessions.clear();self.sessions.clear();self.expanded=None;self.layout();self.save_session_state();},
            Command::RefreshSearch(id)=>{if let Some(s)=self.sessions.iter().find(|s|s.id==id){if s.ready{let _=s.view.evaluate_script("window.postMessage({prosperoRefresh:true},'*')");}}},
            Command::Reload(id)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.ready=false;s.travel_pending=false;let _=s.view.reload();}},
            Command::Title(id,title)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){let title=title.trim();if !s.custom_title && !title.is_empty() && title.len()<=100 && s.title!=title {s.title=title.to_string();self.update_sidebar();self.save_session_state();}}},
            Command::Rename(id,title)=>{let title=title.trim();if !title.is_empty() && title.chars().count()<=100 && !title.chars().any(char::is_control){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.title=title.to_string();s.custom_title=true;self.update_sidebar();self.save_session_state();}}},
            Command::Icon(id,icon)=>{if icon.len()<=1500 && icon.starts_with("https://") {if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){if s.icon.as_deref()!=Some(&icon){s.icon=Some(icon);self.update_sidebar();self.save_session_state();}}}},
            Command::Url(id,url)=>{if valid_session_url(&url){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){if s.url!=url {s.url=url;s.retained_live=false;s.latest_price=None;s.lowest_price=None;s.lowest_by_currency.clear();self.update_sidebar();self.save_session_state();}}}},
            Command::League(id,league)=>{if league.len()<=80 {if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.league=if league.is_empty(){None}else{Some(league)};self.update_sidebar();self.send_session_rates(id);}}},
            Command::Live(id,live)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){if s.live!=live {s.live=live;if live {s.retained_live=true;s.last_auto_row=None;s.last_auto_at=None;}else{s.pinging=false;s.pulse_deadline=None;Self::update_ping_title(s);}s.latest_price=None;s.lowest_price=None;s.lowest_by_currency.clear();self.update_sidebar();self.save_session_state();}}},
            Command::Lowest(id,price)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){if !s.live {let value=parsed_price(&price).map(|(_,_,label)|label);if s.lowest_price!=value{s.lowest_price=value;self.update_sidebar();}}}},
            Command::Ping(id,payload)=>{
                if self.tray_hidden{return}
                let data=serde_json::from_str::<serde_json::Value>(&payload).ok();
                let price=data.as_ref().and_then(|v|v.get("price")).and_then(|v|v.as_str()).unwrap_or(&payload);
                let row_id=data.as_ref().and_then(|v|v.get("rowId")).and_then(|v|v.as_str()).unwrap_or("");
                let mut candidate=None;
                let mut sound=None;
                let now=Instant::now();
                if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){
                    if !s.live {return;}
                    let fresh=!s.last_ping.is_some_and(|last|now.duration_since(last)<Duration::from_millis(700));
                    if fresh{s.last_ping=Some(now);s.unread=s.unread.saturating_add(1);}
                    let cooldown=s.notification_cooldown.unwrap_or(self.notification_cooldown);
                    let notify=fresh&&!s.last_notification.is_some_and(|last|now.duration_since(last)<Duration::from_secs(cooldown));
                    let mode=s.notification_mode.as_deref().unwrap_or(&self.notification_mode);
                    if notify {s.last_notification=Some(now);if mode!="flash"&&!s.sound_disabled {sound=Some(s.sound.clone());}}
                    if let Some((amount,currency,label))=parsed_price(price){
                        s.latest_price=Some(label.clone());
                        let entry=s.lowest_by_currency.entry(currency.clone()).or_insert((amount,label.clone()));
                        if amount<entry.0 {*entry=(amount,label);}
                        s.lowest_price=Some(entry.1.clone());
                        if self.gate_open && s.auto_travel && !row_id.is_empty() && s.last_auto_row.as_deref()!=Some(row_id)
                            && !s.last_auto_at.is_some_and(|last|now.duration_since(last)<Duration::from_secs(3)) {
                            if let Some(threshold)=&s.threshold {candidate=Some((amount,currency,row_id.to_string(),threshold.clone()));}
                        }
                    }else{s.latest_price=None;s.lowest_price=None;}
                    if notify&&mode!="sound"&&!s.pulse_disabled {s.pinging=true;s.pulse_started=Some(now);s.pulse_deadline=s.pulse_length.map(|length|now+length);}
                    Self::update_ping_title(s);
                }
                self.update_sidebar();
                if let Some(sound)=sound {self.send_audio(&sound,false);}
                if let Some((amount,currency,row_id,threshold))=candidate {
                    if let Some((limit,limit_currency))=parse_threshold(&threshold) {
                        let matches=self.sessions.iter().find(|s|s.id==id).is_some_and(|s|meets_threshold(amount,&currency,limit,limit_currency,self.session_rates(s)));
                        if matches {if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.last_auto_row=Some(row_id);s.last_auto_at=Some(now);s.travel_limit=Some((limit,limit_currency.into()));s.travel_pending=true;}
                            self.expanded=Some(id);self.layout();self.save_session_state();self.send_travel(id);}
                    }
                }
            },
            Command::Ack(id)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){if s.pinging||s.unread>0 {s.pinging=false;s.pulse_deadline=None;s.unread=0;Self::update_ping_title(s);self.update_sidebar();}}},
            Command::Menu(id)=>{if let Some(s)=self.sessions.iter().find(|s|s.id==id){let title=serde_json::to_string(&s.title).unwrap_or_default();let sounds=serde_json::to_string(&available_sounds()).unwrap_or_else(|_|"[]".into());let favorites=serde_json::to_string(&self.favorites).unwrap_or_else(|_|"[]".into());let color=serde_json::to_string(&s.color).unwrap_or_default();let sound=serde_json::to_string(&s.sound).unwrap_or_default();let length=serde_json::to_string(pulse_length_code(s.pulse_length)).unwrap_or_default();let threshold=serde_json::to_string(&s.threshold).unwrap_or_else(|_|"null".into());let zoom=serde_json::to_string(&s.zoom_override).unwrap_or_else(|_|"null".into());let notify_mode=serde_json::to_string(&s.notification_mode).unwrap_or_else(|_|"null".into());let notify_cooldown=serde_json::to_string(&s.notification_cooldown).unwrap_or_else(|_|"null".into());let global_mode=serde_json::to_string(&self.notification_mode).unwrap_or_default();let _=self.shell.evaluate_script(&format!("showSessionMenu({id},{title},{sounds},{color},{sound},{},{},{length},{favorites},{threshold},{},{zoom},{},{notify_mode},{notify_cooldown},{global_mode},{})",s.sound_disabled,s.pulse_disabled,s.auto_travel,self.default_zoom,self.notification_cooldown));}},
            Command::Color(id,color)=>{if color.len()==7 && color.starts_with('#') && color[1..].bytes().all(|c|c.is_ascii_hexdigit()){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.color=color;Self::update_ping_title(s);self.update_sidebar();self.save_session_state();}}},
            Command::Sound(id,sound)=>{if available_sounds().contains(&sound){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.sound=sound.clone();self.used_sounds.insert(sound);self.save_session_state();}}},
            Command::Preview(id,sound)=>{if self.sessions.iter().any(|s|s.id==id){self.send_audio(&sound,true);}},
            Command::Favorite(sound)=>{if available_sounds().contains(&sound){if !self.favorites.remove(&sound){self.favorites.insert(sound);}if let Ok(bytes)=serde_json::to_vec(&self.favorites){let _=fs::write(favorites_path(),bytes);}let favorites=serde_json::to_string(&self.favorites).unwrap_or_else(|_|"[]".into());let _=self.shell.evaluate_script(&format!("setFavorites({favorites})"));}},
            Command::SoundDisabled(id,disabled)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.sound_disabled=disabled;self.save_session_state();}},
            Command::PulseDisabled(id,disabled)=>{if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.pulse_disabled=disabled;Self::update_ping_title(s);self.update_sidebar();self.save_session_state();}},
            Command::PulseLength(id,value)=>{if let Some(length)=parse_pulse_length(&value){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.pulse_length=length;s.pulse_deadline=if s.pinging {length.map(|duration|Instant::now()+duration)}else{None};self.save_session_state();}}},
            Command::Threshold(id,value)=>{if value.is_empty()||parse_threshold(&value).is_some(){if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.threshold=if value.is_empty(){None}else{Some(value)};if s.threshold.is_none(){s.auto_travel=false;}self.save_session_state();}}},
            Command::AutoTravel(id,enabled)=>{if self.gate_open {if let Some(s)=self.sessions.iter_mut().find(|s|s.id==id){s.auto_travel=enabled&&s.threshold.is_some();self.save_session_state();}}},
            Command::Retention(hours)=>{if matches!(hours,0|1|24|168|720){self.retention_hours=hours;if let Err(error)=fs::create_dir_all(exchange_dir()).and_then(|_|fs::write(retention_path(),hours.to_string())){eprintln!("Could not save exchange retention: {error}");}if hours>0 {if let Some(snapshot)=&self.rates {save_snapshot(snapshot);}}self.update_data_usage();}},
            Command::SessionSetting(key,enabled)=>{match key.as_str(){"enabled"=>self.keep_sessions=enabled,"restart_live"=>self.restart_live=enabled,"only_live"=>self.only_live=enabled,"teleport_anyway"=>self.teleport_anyway=enabled,"copy_trade_regex"=>self.copy_trade_regex=enabled,_=>return}self.update_session_settings();self.save_session_state();},
            Command::Rates(result)=>{self.rate_fetching=false;match result {Ok(snapshot)=>{if self.retention_hours>0 {save_snapshot(&snapshot);}self.rates=Some(snapshot);if !self.tray_hidden {self.update_data_usage();self.update_sidebar();for session in &self.sessions {self.send_session_rates(session.id);}}},Err(error)=>{eprintln!("Exchange rate refresh failed: {error}");}}},
        }
    }

    fn expire_pulses(&mut self) {
        let now=Instant::now();
        let mut changed=false;
        for session in &mut self.sessions {
            if session.pulse_deadline.is_some_and(|deadline|deadline<=now) {
                session.pulse_deadline=None;
                session.pinging=false;
                Self::update_ping_title(session);
                changed=true;
            }
        }
        if changed {self.update_sidebar();}
    }

    fn pump_fetches(&mut self) {
        let now=Instant::now();
        let mut changed=false;
        while let Some((id,request))=self.fetch_budget.pop_ready(now) {
            changed=true;
            if let Some(session)=self.sessions.iter().find(|session|session.id==id) {
                let _=session.view.evaluate_script(&format!("window.prosperoFetchPermit?.({request})"));
            }
        }
        if changed {self.update_sidebar();}
    }

    fn next_flow(&self) -> ControlFlow {
        let deadline=self.sessions.iter().filter_map(|session|session.pulse_deadline).chain(std::iter::once(self.next_rate_refresh)).chain(self.next_session_start()).chain(self.fetch_budget.next_due(Instant::now())).min().unwrap();
        ControlFlow::WaitUntil(deadline)
    }
}

const TRAY_MESSAGE:u32=WM_APP+17;
const TRAY_ID:u32=1;
struct TrayGuard {hwnd:HWND, icon:HICON, _proxy:Box<EventLoopProxy<Command>>}
impl Drop for TrayGuard {
    fn drop(&mut self){unsafe{
        let mut data=NOTIFYICONDATAW::default();data.cbSize=std::mem::size_of::<NOTIFYICONDATAW>() as u32;data.hWnd=self.hwnd;data.uID=TRAY_ID;
        let _=Shell_NotifyIconW(NIM_DELETE,&data);let _=RemoveWindowSubclass(self.hwnd,Some(tray_proc),TRAY_ID as usize);let _=DestroyIcon(self.icon);
    }}
}

unsafe extern "system" fn tray_proc(hwnd:HWND,message:u32,wparam:WPARAM,lparam:LPARAM,_subclass:usize,reference:usize)->LRESULT {
    if message==TRAY_MESSAGE {
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        match lparam.0 as u32 {
            WM_LBUTTONUP|WM_LBUTTONDBLCLK=>{let _=proxy.send_event(Command::TrayOpen);},
            WM_RBUTTONUP=>{
                if let Ok(menu)=CreatePopupMenu(){
                    let _=AppendMenuW(menu,MF_STRING,1,w!("Open Prospero"));
                    let _=AppendMenuW(menu,MF_STRING,2,w!("Hide to tray"));
                    let _=AppendMenuW(menu,MF_SEPARATOR,0,PCWSTR::null());
                    let _=AppendMenuW(menu,MF_STRING,3,w!("Exit Prospero"));
                    let mut point=POINT::default();
                    if GetCursorPos(&mut point).is_ok(){let _=SetForegroundWindow(hwnd);
                        let selected=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_RIGHTBUTTON,point.x,point.y,None,hwnd,None).0;
                        let command=match selected{1=>Some(Command::TrayOpen),2=>Some(Command::TrayHide),3=>Some(Command::TrayExit),_=>None};
                        if let Some(command)=command{let _=proxy.send_event(command);}
                    }
                    let _=DestroyMenu(menu);
                }
            },
            _=>{}
        }
        return LRESULT(0);
    }
    DefSubclassProc(hwnd,message,wparam,lparam)
}

fn create_tray(window:&Window,proxy:EventLoopProxy<Command>)->Result<TrayGuard,String>{unsafe{
    let hwnd=HWND(window.hwnd() as *mut _);
    let icon=CreateIconFromResourceEx(include_bytes!("logo_32.png"),true,0x00030000,32,32,LR_DEFAULTCOLOR).map_err(|e|e.to_string())?;
    let proxy=Box::new(proxy);
    if !SetWindowSubclass(hwnd,Some(tray_proc),TRAY_ID as usize,&*proxy as *const _ as usize).as_bool(){let _=DestroyIcon(icon);return Err("Could not attach tray events".into())}
    let mut data=NOTIFYICONDATAW::default();data.cbSize=std::mem::size_of::<NOTIFYICONDATAW>() as u32;data.hWnd=hwnd;data.uID=TRAY_ID;
    data.uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP;data.uCallbackMessage=TRAY_MESSAGE;
    data.hIcon=icon;
    for (dest,source) in data.szTip.iter_mut().zip("Prospero - searches paused in tray".encode_utf16()){*dest=source;}
    if !Shell_NotifyIconW(NIM_ADD,&data).as_bool(){let _=RemoveWindowSubclass(hwnd,Some(tray_proc),TRAY_ID as usize);let _=DestroyIcon(icon);return Err("Could not add system tray icon".into())}
    Ok(TrayGuard{hwnd,icon,_proxy:proxy})
}}

fn main() {
    std::panic::set_hook(Box::new(|info|{
        let message=format!("Prospero could not start:\n\n{info}");
        if let Some(base)=env::var_os("LOCALAPPDATA"){
            let folder=PathBuf::from(base).join("Prospero");let _=fs::create_dir_all(&folder);let _=fs::write(folder.join("startup-error.txt"),&message);
        }
        let body:Vec<u16>=message.encode_utf16().chain(Some(0)).collect();
        let title:Vec<u16>="Prospero startup error".encode_utf16().chain(Some(0)).collect();
        unsafe{windows::Win32::UI::WindowsAndMessaging::MessageBoxW(None,PCWSTR(body.as_ptr()),PCWSTR(title.as_ptr()),windows::Win32::UI::WindowsAndMessaging::MB_OK|windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR);}
    }));
    #[cfg(debug_assertions)] dev_diagnostics::install_panic_hook();
    if let Some(arg)=env::args().nth(1).filter(|value|value.starts_with("poetrade:")){
        let Some(url)=protocol_trade_url(&arg) else{return};
        if let Err(error)=queue_external_link(&url){eprintln!("Could not queue trade link: {error}");return}
    }
    if recovery::run_helper_if_requested(){return}
    let fallback_run=recovery::fallback_args();
    let helper_child=env::var_os("PROSPERO_FALLBACK_CHILD").is_some();
    if installer::handle_launch(){return}
    let mutex_name=if cfg!(debug_assertions){w!("Local\\ProsperoTradeCompanionDev")}else{w!("Local\\ProsperoTradeCompanion")};
    let _instance_mutex=unsafe{CreateMutexW(None,false,mutex_name)}.expect("Prospero instance mutex");
    if unsafe{GetLastError()}==ERROR_ALREADY_EXISTS{
        if let Ok(hwnd)=unsafe{FindWindowW(None,w!("Prospero"))}{
            unsafe{let _=ShowWindow(hwnd,SW_RESTORE);let _=SetForegroundWindow(hwnd);}
        }
        return
    }
    let current_exe=env::current_exe().expect("Prospero executable path");
    if fallback_run.is_none()&&!helper_child&&recovery::offer_fallback(&current_exe,env!("CARGO_PKG_VERSION")){return}
    #[cfg(debug_assertions)] dev_diagnostics::record_previous_run();
    let crash_guard=if fallback_run.is_none()&&!helper_child{recovery::CrashGuard::start(&current_exe,env!("CARGO_PKG_VERSION")).map_err(|error|eprintln!("Crash recovery unavailable: {error}")).ok()}else{None};
    ensure_updater();
    prepare_portable_storage();
    if !cfg!(debug_assertions)&&fallback_run.is_none()&&!helper_child{if let Err(error)=trade_protocol::register(&current_exe){eprintln!("Could not register poetrade protocol: {error}");}}
    let update_signal=data_dir().join(format!(".update-exit-{}",std::process::id()));
    let _=fs::remove_file(&update_signal);
    if let Ok(exe)=env::current_exe(){
        let updater=exe.with_file_name("updater.exe");
        if !helper_child&&updater.is_file() && exe.with_file_name("updater.json").is_file(){
            let signal=update_signal.clone();
            let target=fallback_run.as_ref().map(|fallback|fallback.target.clone()).unwrap_or_else(||exe.clone());
            let target_version=fallback_run.as_ref().map(|fallback|fallback.target_version.clone()).unwrap_or_else(||env!("CARGO_PKG_VERSION").to_string());
            std::thread::spawn(move || {
                let mut previous:Option<std::process::Child>=None;
                loop {
                    let ready=previous.as_mut().is_none_or(|child|child.try_wait().map(|exit|exit.is_some()).unwrap_or(false));
                    if ready {
                        previous=std::process::Command::new(&updater).arg("--pid").arg(std::process::id().to_string()).arg("--exe").arg(&target).arg("--version").arg(&target_version).arg("--signal").arg(&signal).spawn().ok();
                    }
                    std::thread::sleep(Duration::from_secs(3600));
                }
            });
        }
    }
    if let Err(error)=unsafe{SetCurrentProcessExplicitAppUserModelID(w!("Prospero.TradeCompanion"))}{eprintln!("Could not set Prospero app identity: {error}");}
    let event_loop=EventLoopBuilder::<Command>::with_user_event().build();
    let update_proxy=event_loop.create_proxy();
    let external_proxy=event_loop.create_proxy();
    std::thread::spawn(move ||loop {let _=external_proxy.send_event(Command::ExternalLinks);std::thread::sleep(Duration::from_millis(400));});
    std::thread::spawn(move ||loop {std::thread::sleep(Duration::from_millis(500));if update_signal.exists(){let _=fs::remove_file(&update_signal);let _=update_proxy.send_event(Command::TrayExit);break;}});
    let window_icon=Icon::from_rgba(include_bytes!("logo_64.rgba").to_vec(),64,64).expect("window icon");
    let mut window_state=window_state::WindowState::load();
    let builder=WindowBuilder::new().with_title("Prospero").with_decorations(false).with_window_icon(Some(window_icon)).with_inner_size(LogicalSize::new(1280.0,800.0)).with_min_inner_size(LogicalSize::new(400.0,300.0));
    let window=window_state.main_builder(builder,&event_loop).build(&event_loop).expect("window");
    window_state.capture_main(&window);
    let mut app=App::new(window,event_loop.create_proxy()).expect("WebView2 runtime");
    let mut trade_toast=trade_toast::TradeToast::new(&event_loop).map_err(|error|eprintln!("Trade overlay unavailable: {error}")).ok();
    if let Some(toast)=trade_toast.as_mut(){toast.set_settings(app.toast_settings.clone());}
    let mut settings_window:Option<settings_window::SettingsWindow>=None;
    #[cfg(debug_assertions)] let mut price_window:Option<price_window::PriceWindow>=None;
    let mut hotkey_guard=match hotkey::Guard::new(&app.window,event_loop.create_proxy()) {Ok(guard)=>Some(guard),Err(error)=>{app.hotkey_error=Some(error);None}};
    if let Some(guard)=hotkey_guard.as_mut(){if let Err(error)=guard.register_seller(){eprintln!("{error}");}}
    if let Some(guard)=hotkey_guard.as_mut(){if let Err(error)=guard.register_refresh(){eprintln!("{error}");}}
    #[cfg(debug_assertions)] if let Some(guard)=hotkey_guard.as_mut(){if let Err(error)=guard.register_price(){eprintln!("{error}");}}
    if let (Some(guard),Some(binding))=(hotkey_guard.as_mut(),hotkey::parse(&app.travel_hotkey)){
        if let Err(error)=guard.register(binding){app.hotkey_error=Some(error);}
    }
    app.update_session_settings();
    let mut tray=create_tray(&app.window,event_loop.create_proxy()).map_err(|error|eprintln!("System tray unavailable: {error}")).ok();
    app.maybe_refresh_rates();
    event_loop.run(move |event,target,flow| {let _=&crash_guard; match event {
        Event::UserEvent(Command::TrayExit)=>{window_state.save_open_windows(&app.window,settings_window.as_ref().map(|settings|&settings.window));tray.take();*flow=ControlFlow::Exit;return;},
        Event::UserEvent(Command::WindowClose)=>{window_state.save_open_windows(&app.window,settings_window.as_ref().map(|settings|&settings.window));if app.close_to_tray&&tray.is_some(){app.hide_to_tray();}else{tray.take();*flow=ControlFlow::Exit;return;}},
        Event::UserEvent(Command::SetHotkey(value))=>{
            if let Some(binding)=hotkey::parse(&value){
                if let Some(guard)=hotkey_guard.as_mut(){
                    match guard.register(binding.clone()){
                        Ok(())=>{app.travel_hotkey=binding.label;app.hotkey_error=None;app.save_session_state();},
                        Err(error)=>app.hotkey_error=Some(error),
                    }
                }else{app.hotkey_error=Some("Global hotkeys are unavailable".into());}
                app.update_session_settings();
                if let Some(settings)=settings_window.as_ref(){settings.sync(&app.settings_snapshot());}
            }
        },
        Event::UserEvent(Command::OpenSettings)=>{
            #[cfg(debug_assertions)] dev_diagnostics::record("open settings");
            if settings_window.is_none(){
                match settings_window::SettingsWindow::new(target,app.proxy.clone(),&app.window,&window_state) {
                    Ok(window)=>settings_window=Some(window),
                    Err(error)=>eprintln!("Could not open settings: {error}"),
                }
            }
            if let Some(settings)=settings_window.as_ref(){settings.window.set_focus();settings.sync(&app.settings_snapshot());}
        },
        Event::UserEvent(Command::SettingsAction(body))=>{
            if let Some(command)=settings_window::decode_action(&body){let _=app.proxy.send_event(command);}
            else if let Some(settings)=settings_window.as_ref(){settings.sync(&app.settings_snapshot());}
        },
        Event::UserEvent(Command::HotkeyTravel)=>{if !app.tray_hidden{if let Some(id)=app.expanded{app.command(Command::Travel(id));}}},
        Event::UserEvent(Command::HotkeySeller)=>{if !app.tray_hidden{if let Some(id)=app.expanded{app.command(Command::TravelSeller(id));}}},
        Event::UserEvent(Command::HotkeyRefresh)=>{if !app.tray_hidden{if let Some(id)=app.expanded{app.command(Command::RefreshSearch(id));}}},
        #[cfg(debug_assertions)] Event::UserEvent(Command::PriceHotkey(locked))=>{
            if price_check::game_foreground(){let proxy=app.proxy.clone();std::thread::spawn(move||{let _=proxy.send_event(Command::PriceCopied(price_check::copy_game_item(locked),locked));});}
        },
        #[cfg(debug_assertions)] Event::UserEvent(Command::PriceClipboard)=>{
            let proxy=app.proxy.clone();std::thread::spawn(move||{let _=proxy.send_event(Command::PriceCopied(price_check::read_clipboard(),true));});
        },
        #[cfg(debug_assertions)] Event::UserEvent(Command::PriceCopied(result,locked))=>match result.and_then(|text|price_check::parse_item(&text)){
            Ok(item)=>{
                if price_window.is_none(){match price_window::PriceWindow::new(target,app.proxy.clone()){Ok(window)=>price_window=Some(window),Err(error)=>{eprintln!("Price check window unavailable: {error}");return}}}
                if let Some(window)=price_window.as_mut(){
                    let league=app.expanded.and_then(|id|app.sessions.iter().find(|session|session.id==id)).and_then(|session|session.league.as_deref()).or_else(||app.rates.as_ref().map(|rates|rates.default_league.as_str())).unwrap_or("");
                    window.show_item(item,&app.active_game,league,locked);window.search(&app.proxy);
                }
            },
            Err(error)=>{eprintln!("Price check: {error}");if let Some(toast)=trade_toast.as_mut(){toast.show(&error);}else{let message=serde_json::to_string(&error).unwrap_or_default();let _=app.shell.evaluate_script(&format!("appDialog('alert',{message})"));}}
        },
        #[cfg(debug_assertions)] Event::UserEvent(Command::PriceAction(body))=>{if let Some(window)=price_window.as_mut(){if let Some(url)=window.action(&body,&app.proxy){app.command(Command::AddUrl(url));app.window.set_focus();}}},
        #[cfg(debug_assertions)] Event::UserEvent(Command::PriceResult(id,result))=>{if let Some(window)=price_window.as_mut(){window.result(id,result);}},
        Event::UserEvent(Command::TradeStatus(id,message))=>{if app.toast_settings.enabled&&app.sessions.iter().any(|session|session.id==id){
            #[cfg(debug_assertions)] dev_diagnostics::record(if toast_settings::ToastSettings::is_error(&message){"trade status error"}else{"trade status"});
            let sound=if toast_settings::ToastSettings::is_error(&message){&app.toast_settings.error_sound}else{&app.toast_settings.ping_sound};
            if !sound.is_empty(){app.send_audio(sound,false);}
            if let Some(toast)=trade_toast.as_mut(){toast.show(&message);}
        }},
        Event::UserEvent(command)=>{
            let sync=matches!(&command,Command::DefaultGame(_)|Command::StartupAction(_)|Command::StartupLoadout(_)|Command::SetDeepSearchPages(_)|Command::NotificationMode(None,_)|Command::NotificationCooldown(None,_)|Command::CloseBehavior(_)|Command::AlwaysOnTop(_)|Command::SessionSetting(_,_ )|Command::Retention(_)|Command::ToastSettings(_)|Command::SaveLoadout(_)|Command::DeleteLoadout(_));
            let toast_changed=matches!(&command,Command::ToastSettings(_));
            #[cfg(debug_assertions)] if toast_changed{dev_diagnostics::record("toast settings changed");}
            app.command(command);
            if toast_changed{if let Some(toast)=trade_toast.as_mut(){toast.set_settings(app.toast_settings.clone());}}
            if sync{if let Some(settings)=settings_window.as_ref(){settings.sync(&app.settings_snapshot());}}
        },
        Event::WindowEvent{window_id,event:WindowEvent::CloseRequested,..} if settings_window.as_ref().is_some_and(|settings|settings.window.id()==window_id)=>{
            #[cfg(debug_assertions)] dev_diagnostics::record("close settings");
            if let Some(settings)=settings_window.as_ref(){window_state.capture_settings(&settings.window,&app.window);window_state.save();}
            settings_window=None;
        },
        #[cfg(debug_assertions)] Event::WindowEvent{window_id,event:WindowEvent::CloseRequested,..} if price_window.as_ref().is_some_and(|price|price.window.id()==window_id)=>{if let Some(price)=price_window.as_mut(){price.hide();}},
        Event::WindowEvent{window_id,event:WindowEvent::Moved(_),..} if settings_window.as_ref().is_some_and(|settings|settings.window.id()==window_id)=>{
            if let Some(settings)=settings_window.as_ref(){window_state.capture_settings(&settings.window,&app.window);}
        },
        Event::WindowEvent{window_id,event:WindowEvent::Moved(_),..} if window_id==app.window.id()=>{
            window_state.capture_main(&app.window);
            if let Some(settings)=settings_window.as_ref(){window_state.place_settings(&settings.window,&app.window);}
        },
        Event::WindowEvent{window_id,event:WindowEvent::Resized(_),..} if window_id==app.window.id()=>{
            app.layout();window_state.capture_main(&app.window);
            if let Some(settings)=settings_window.as_ref(){window_state.place_settings(&settings.window,&app.window);}
        },
        Event::WindowEvent{window_id,event:WindowEvent::KeyboardInput { event: key, .. },..} if window_id==app.window.id() && key.state==ElementState::Pressed && key.physical_key==KeyCode::Escape=>app.command(Command::Restore),
        Event::WindowEvent{window_id,event:WindowEvent::CloseRequested,..} if window_id==app.window.id()=>{window_state.save_open_windows(&app.window,settings_window.as_ref().map(|settings|&settings.window));if app.close_to_tray&&tray.is_some(){app.hide_to_tray();}else{tray.take();*flow=ControlFlow::Exit;return;}},
        _=>{}
    }app.expire_pulses();app.pump_sessions();app.pump_fetches();app.maybe_refresh_rates();
    if let Some(toast)=trade_toast.as_mut(){toast.tick();}
    #[cfg(debug_assertions)] if let Some(price)=price_window.as_mut(){price.tick();}
    let next=app.next_flow();
    #[cfg(debug_assertions)] let price_active=price_window.as_ref().is_some_and(|price|price.active_quick());
    #[cfg(not(debug_assertions))] let price_active=false;
    *flow=if trade_toast.as_ref().is_some_and(|toast|toast.active())||price_active{
        let tick=Instant::now()+Duration::from_millis(100);
        match next {ControlFlow::WaitUntil(deadline)=>ControlFlow::WaitUntil(deadline.min(tick)),other=>other}
    }else{next};});
}
