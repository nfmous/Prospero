use tao::{dpi::LogicalSize,event_loop::{EventLoopProxy,EventLoopWindowTarget},platform::windows::{WindowBuilderExtWindows,WindowExtWindows},window::{Window,WindowBuilder}};
use wry::{WebContext,WebView,WebViewBuilder};
use base64::Engine;
use crate::Command;
use crate::window_state::WindowState;

pub struct SettingsWindow { view: WebView, pub window: Window }

impl SettingsWindow {
    pub fn new(target: &EventLoopWindowTarget<Command>, proxy: EventLoopProxy<Command>, owner: &Window, positions: &WindowState, context: &mut WebContext) -> Result<Self,String> {
        let icon=tao::window::Icon::from_rgba(include_bytes!("logo_64.rgba").to_vec(),64,64).ok();
        let window=WindowBuilder::new().with_title("Prospero Settings").with_window_icon(icon)
            .with_owner_window(owner.hwnd())
            .with_visible(false)
            .with_inner_size(LogicalSize::new(840.0,740.0)).with_min_inner_size(LogicalSize::new(680.0,590.0))
            .build(target).map_err(|error|error.to_string())?;
        positions.place_settings(&window,owner);
        let logo=base64::engine::general_purpose::STANDARD.encode(include_bytes!("logo_64.png"));
        let html=HTML.replace("__LOGO_DATA__",&logo);
        let view=WebViewBuilder::new_with_web_context(context).with_html(html).with_ipc_handler(move |message| {
            let body=message.body();
            if body.len()<=8192 {let _=proxy.send_event(Command::SettingsAction(body.to_string()));}
        }).build(&window).map_err(|error|error.to_string())?;
        window.set_visible(true);
        Ok(Self{window,view})
    }

    pub fn conflict(&self) { let _=self.view.evaluate_script("window.travelConflict()"); }

    pub fn sync(&self, state: &serde_json::Value) {
        if let Ok(json)=serde_json::to_string(state) {let _=self.view.evaluate_script(&format!("window.setSettings({json})"));}
    }
}

pub fn decode_action(body: &str) -> Option<Command> {
    let value:serde_json::Value=serde_json::from_str(body).ok()?;
    let key=value.get("key")?.as_str()?;
    let val=value.get("value")?;
    let string=||val.as_str().map(str::to_string);
    let boolean=||val.as_bool();
    Some(match key {
        "macros_enabled"=>Command::MacroAction(crate::chat_macros::Action::Enable{enabled:boolean()?}),
        "macro_startup"=>Command::MacroAction(crate::chat_macros::Action::Startup{name:string()?}),
        "travel_record"=>Command::Recording(true,boolean()?),
        "default_game"=>Command::DefaultGame(string()?),
        "startup_action"=>Command::StartupAction(string()?),
        "startup_loadout"=>Command::StartupLoadout(if val.is_null(){None}else{Some(val.as_u64()?)}),
        "deep_search_pages"=>Command::SetDeepSearchPages(val.as_u64()?.try_into().ok()?),
        "travel_hotkey"=>Command::SetHotkey(string()?),
        "notification_mode"=>Command::NotificationMode(None,string()?),
        "notification_cooldown"=>Command::NotificationCooldown(None,val.as_u64()?),
        "close_to_tray"=>Command::CloseBehavior(boolean()?),
        "always_on_top"=>Command::AlwaysOnTop(boolean()?),
        "keep_sessions"=>Command::SessionSetting("enabled".into(),boolean()?),
        "restart_live"=>Command::SessionSetting("restart_live".into(),boolean()?),
        "only_live"=>Command::SessionSetting("only_live".into(),boolean()?),
        "teleport_anyway"=>Command::SessionSetting("teleport_anyway".into(),boolean()?),
        "copy_trade_regex"=>Command::SessionSetting("copy_trade_regex".into(),boolean()?),
        "retention"=>Command::Retention(val.as_u64()?),
        "toast"=>Command::ToastSettings(serde_json::from_value(val.clone()).ok()?),
        "sound_preview"=>Command::ToastSoundPreview(string()?),
        "extension"=>Command::SettingsExtension,
        _=>return None,
    })
}

const HTML:&str=r##"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>
:root{color-scheme:dark;font:13px 'Segoe UI',sans-serif;background:#111820;color:#e1e8ec}*{box-sizing:border-box}body{margin:0}button,select,input{font:inherit}button{cursor:pointer}header{height:60px;padding:0 26px;display:flex;align-items:center;gap:14px;border-bottom:1px solid #35404a;background:#19232b}header img{width:30px;height:30px}header strong{font-size:20px}nav{display:flex;gap:8px;margin-left:auto}nav button{background:#27333d;border:1px solid #40505b;border-radius:7px;color:#d7e2e8;padding:8px 16px}nav button.active{background:#315b63;border-color:#65afbd;color:white}main{height:calc(100vh - 60px);overflow:auto;padding:24px 26px 38px}.page{display:none}.page.active{display:block}.grid{display:grid;grid-template-columns:1fr 1fr;gap:18px}.panel{background:#1b252e;border:1px solid #35434d;border-radius:10px;padding:16px 18px}.panel h2{font-size:13px;letter-spacing:.08em;text-transform:uppercase;color:#8eb8c3;margin:0 0 13px}.row{display:flex;align-items:center;justify-content:space-between;gap:15px;min-height:42px}.row+.row{border-top:1px solid #33414b}.row label:first-child{flex:1}.row select,.row input[type=text],.row input[type=number]{width:190px;max-width:56%;background:#101a22;color:#eef4f5;border:1px solid #4a5b65;border-radius:5px;padding:6px 8px}.row input[type=checkbox]{width:17px;height:17px;accent-color:#68bdc6}.row button,.secondary{background:#30424a;color:#e7eff2;border:1px solid #56727c;border-radius:5px;padding:6px 11px}.hint{color:#91a4ae;font-size:12px;line-height:1.4;margin:6px 0 2px}.stack{display:flex;flex-direction:column;gap:13px}.wide{grid-column:1/-1}.font-grid{display:grid;grid-template-columns:minmax(160px,1fr) 80px auto auto;gap:8px;align-items:center}.font-grid select,.font-grid input[type=number]{width:100%;background:#101a22;color:#eef4f5;border:1px solid #4a5b65;border-radius:5px;padding:7px}.font-grid label{white-space:nowrap}.font-grid input[type=checkbox]{accent-color:#68bdc6}.style-head{display:flex;align-items:center;justify-content:space-between;gap:15px;margin:0 0 8px}.style-head strong{font-size:13px}.style-head label{color:#adc2c9}.substyle{padding-top:13px;border-top:1px solid #34424b}.colors{display:grid;grid-template-columns:repeat(3,1fr);gap:12px}.color-field{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:9px 11px;border:1px solid #40505a;border-radius:6px}.color-field input{width:39px;height:29px;border:0;background:none;cursor:pointer}.preview{margin-top:12px;display:grid;place-items:center;min-height:116px;background:repeating-linear-gradient(45deg,#243039,#243039 10px,#202b33 10px,#202b33 20px);border-radius:7px}.preview[hidden]{display:none}.toast{width:max-content;min-width:0;max-width:95%;padding:19px 22px;text-align:center;background:#171c23;border:1px solid #c7a762;border-radius:15px;box-shadow:0 10px 24px #0009;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.preview-controls{display:flex;align-items:center;gap:12px}.preview-controls select{background:#101a22;color:#eef4f5;border:1px solid #4a5b65;border-radius:5px;padding:6px 8px}.sound-row{display:grid;grid-template-columns:95px 1fr auto;align-items:center;gap:10px;margin-top:9px}.sound-row select{min-width:0;background:#101a22;color:#eef4f5;border:1px solid #4a5b65;border-radius:5px;padding:7px}.sound-row button{background:#30424a;color:#e7eff2;border:1px solid #56727c;border-radius:5px;padding:6px 10px}
</style></head><body><header><img src="data:image/png;base64,__LOGO_DATA__" alt=""><strong>Settings</strong><nav><button class="active" data-page="general">General</button><button data-page="toasts">Toasts</button></nav></header><main>
<section id="general" class="page active"><div class="grid">
<div class="panel"><h2>Launch &amp; window</h2><div class="row"><label for="default_game">Open on launch</label><select id="default_game"><option value="poe1">PoE1</option><option value="poe2">PoE2</option></select></div><div class="row"><label for="startup_action">Startup action</label><select id="startup_action"><option value="prompt">Prompt to restore</option><option value="auto">Restore session automatically</option><option value="none">Do not restore</option></select></div><div class="row"><label for="startup_loadout">Startup sessions</label><select id="startup_loadout"></select></div><div class="row"><label for="close_to_tray">Close to tray</label><input id="close_to_tray" type="checkbox"></div><div class="row"><label for="always_on_top">Always on top</label><input id="always_on_top" type="checkbox"></div></div>
<div class="panel"><h2>Search &amp; travel</h2><div class="row"><label for="deep_search_pages">Deep Search pages</label><select id="deep_search_pages"></select></div><div class="row"><label for="travel_hotkey">Teleport hotkey</label><input id="travel_hotkey" type="text" readonly title="Click, then press Ctrl, Shift, or Alt with a letter, digit, or F key"></div><div class="row"><label for="teleport_anyway">Teleport anyway if in demand</label><input id="teleport_anyway" type="checkbox"></div><div class="row"><label for="copy_trade_regex">Copy search regex on top seller teleport</label><input id="copy_trade_regex" type="checkbox"></div><p class="hint" id="hotkey_status">Click the shortcut and press a new combination.</p></div>
<div class="panel"><h2>Search notifications</h2><div class="row"><label for="notification_mode">Mode</label><select id="notification_mode"><option value="sound-flash">Sound + flash</option><option value="flash">Flash only</option><option value="sound">Ping only</option></select></div><div class="row"><label for="notification_cooldown">Cooldown</label><select id="notification_cooldown"><option value="0">None</option><option value="5">5 seconds</option><option value="10">10 seconds</option><option value="15">15 seconds</option><option value="30">30 seconds</option><option value="60">1 minute</option><option value="120">2 minutes</option><option value="300">5 minutes</option></select></div></div>
<div class="panel"><h2>Sessions</h2><div class="row"><label for="keep_sessions">Save sessions for startup</label><input id="keep_sessions" type="checkbox"></div><div class="row"><label for="restart_live">Restart live searches</label><input id="restart_live" type="checkbox"></div><div class="row"><label for="only_live">Keep only live searches</label><input id="only_live" type="checkbox"></div></div>
<div class="panel wide"><h2>Chat Macros</h2>
<div class="row"><label for="macros_enabled">Enable chat macros and global hotkeys</label><input id="macros_enabled" type="checkbox"></div>
<div class="row"><label for="macro_startup">Startup category</label><select id="macro_startup"></select></div>
<p class="hint" id="macro_error"></p></div>
<div class="panel wide"><h2>Storage &amp; integration</h2><div class="row"><label for="retention">Keep exchange data</label><select id="retention"><option value="0">Don't keep on disk</option><option value="1">1 hour</option><option value="24">24 hours</option><option value="168">7 days</option><option value="720">30 days</option></select></div><div class="row"><span id="data_usage">Stored snapshots: 0 · 0 B</span><button id="extension" class="secondary">Browser extension…</button></div></div>
</div></section>
<section id="toasts" class="page"><div class="stack">
<div class="panel"><div class="row"><label for="toasts_enabled">Enable trade toasts</label><input id="toasts_enabled" type="checkbox" checked></div><div class="style-head" style="margin-top:12px"><h2 style="margin:0">Preview</h2><label><input id="preview_enabled" type="checkbox"> Show preview</label></div><div class="preview-controls"><label for="preview_kind">Example</label><select id="preview_kind"><option value="teleport">Teleporting to @seller</option><option value="unavailable">Item not available</option><option value="other">Search refreshed</option></select></div><div id="preview" class="preview" hidden><div id="toast" class="toast"></div></div></div>
<div class="panel"><div class="style-head"><h2 style="margin:0">Default font</h2></div><div id="font_base" class="font-grid"></div></div>
<div class="panel"><div class="style-head"><strong>Item not available</strong><label><input id="override_unavailable" type="checkbox"> Own font</label></div><div id="font_unavailable" class="font-grid substyle"></div></div>
<div class="panel"><div class="style-head"><strong>Teleporting to @</strong><label><input id="override_teleport" type="checkbox"> Own font</label></div><div id="font_teleport" class="font-grid substyle"></div></div>
<div class="panel"><h2>Message colors</h2><div class="colors"><label class="color-field">&lt;Item&gt; <input id="item_color" type="color"></label><label class="color-field">&lt;Action&gt; <input id="action_color" type="color"></label><label class="color-field">&lt;User&gt; <input id="user_color" type="color"></label></div></div>
<div class="panel"><h2>Trade sounds</h2><p class="hint">Choose a ping for trade status and a separate sound for errors. “Silent” disables that sound.</p><div class="sound-row"><label for="ping_sound">Ping</label><select id="ping_sound"></select><button data-play="ping_sound">Play</button></div><div class="sound-row"><label for="error_sound">Error</label><select id="error_sound"></select><button data-play="error_sound">Play</button></div></div>
</div></section></main><script>
const $=id=>document.getElementById(id),send=(key,value)=>window.ipc.postMessage(JSON.stringify({key,value}));let state=null;let previewEnabled=false;
for(const nav of document.querySelectorAll('nav button'))nav.onclick=()=>{for(const button of document.querySelectorAll('nav button'))button.classList.toggle('active',button===nav);for(const page of document.querySelectorAll('.page'))page.classList.toggle('active',page.id===nav.dataset.page)};
for(let page=1;page<=10;page++){let option=document.createElement('option');option.value=String(page);option.textContent=page+' page'+(page===1?'':'s');$('deep_search_pages').append(option)}
const families=['Segoe UI','Arial','Tahoma','Verdana','Georgia','Consolas'];
for(const key of ['base','unavailable','teleport']){let node=$('font_'+key);node.innerHTML='<select aria-label="Font family"></select><input type="number" min="12" max="34" aria-label="Font size"><label><input type="checkbox"> Bold</label><label><input type="checkbox"> Italic</label>';for(const family of families){const option=document.createElement('option');option.value=family;option.textContent=family;node.children[0].append(option)}for(const input of node.querySelectorAll('select,input'))input.onchange=()=>updateFont(key)}
function font(key){const children=$('font_'+key).children;return {family:children[0].value,size:Number(children[1].value),bold:children[2].firstElementChild.checked,italic:children[3].firstElementChild.checked}}
function setFont(key,style){const children=$('font_'+key).children;children[0].value=style.family;children[1].value=style.size;children[2].firstElementChild.checked=style.bold;children[3].firstElementChild.checked=style.italic}
function updateFont(key){if(!state)return;state.toast[key]=key==='base'?font(key):$('override_'+key).checked?font(key):null;saveToast()}
function saveToast(){send('toast',state.toast);renderPreview()}
function renderPreview(){if(!state)return;$('preview').hidden=!previewEnabled;if(!previewEnabled)return;const kind=$('preview_kind').value,style=kind==='teleport'?(state.toast.teleport||state.toast.base):kind==='unavailable'?(state.toast.unavailable||state.toast.base):state.toast.base;const node=$('toast');node.style.fontFamily=style.family;node.style.fontSize=style.size+'px';node.style.fontWeight=style.bold?'700':'400';node.style.fontStyle=style.italic?'italic':'normal';let segments=kind==='teleport'?[['Teleporting to ','action'],['@ExampleSeller','user']]:kind==='unavailable'?[['Item','item'],[' no longer available','action']]:[['Search refreshed','action']];node.replaceChildren(...segments.map(([text,part])=>{let span=document.createElement('span');span.textContent=text;span.style.color=state.toast[part+'_color'];return span}))}
window.setSettings=next=>{state=next;for(const key of ['default_game','startup_action','deep_search_pages','notification_mode','notification_cooldown','retention'])$(key).value=String(next[key]);for(const key of ['close_to_tray','always_on_top','teleport_anyway','copy_trade_regex','keep_sessions','restart_live','only_live'])$(key).checked=!!next[key];$('restart_live').disabled=!next.keep_sessions;$('only_live').disabled=!next.keep_sessions;$('travel_hotkey').value=next.travel_hotkey;$('hotkey_status').textContent=next.hotkey_error||'Click the shortcut and press a new combination.';$('hotkey_status').style.color=next.hotkey_error?'#e69a8d':'';let source=$('startup_loadout');source.replaceChildren();let last=document.createElement('option');last.value='';last.textContent='Last session';source.append(last);for(const item of next.loadouts){let option=document.createElement('option');option.value=String(item.id);option.textContent=item.name;source.append(option)}source.value=next.startup_loadout===null?'':String(next.startup_loadout);$('data_usage').textContent='Stored snapshots: '+next.snapshot_count+' · '+next.snapshot_size;for(const key of ['base','unavailable','teleport']){let override=key==='base'||!!next.toast[key];if(key!=='base')$('override_'+key).checked=override;setFont(key,next.toast[key]||next.toast.base);for(const control of $('font_'+key).querySelectorAll('input,select'))control.disabled=!override}for(const key of ['item_color','action_color','user_color'])$(key).value=next.toast[key];for(const key of ['ping_sound','error_sound']){let select=$(key),selected=next.toast[key];select.replaceChildren();let silent=document.createElement('option');silent.value='';silent.textContent='Silent';select.append(silent);for(const sound of next.sounds){let option=document.createElement('option');option.value=sound;option.textContent=sound;select.append(option)}select.value=selected}renderPreview()};
const setSettingsWithoutToastToggle=window.setSettings;
window.setSettings=next=>{setSettingsWithoutToastToggle(next);
  $('macros_enabled').checked=next.macros.enabled;
  $('macro_startup').replaceChildren(...next.macros.categories.map(name=>new Option(name,name)));
  $('macro_startup').value=next.macros.startup;
  $('macro_error').textContent=next.macros.error||'Only the selected category is active. Choose it in Macros on the title bar.';
  $('toasts_enabled').checked=next.toast.enabled};
for(const key of ['default_game','startup_action','deep_search_pages','notification_mode','notification_cooldown','retention'])$(key).onchange=()=>send(key,['deep_search_pages','notification_cooldown','retention'].includes(key)?Number($(key).value):$(key).value);
for(const key of ['close_to_tray','always_on_top','teleport_anyway','copy_trade_regex','keep_sessions','restart_live','only_live'])$(key).onchange=()=>{if(key==='keep_sessions'){$('restart_live').disabled=!$(key).checked;$('only_live').disabled=!$(key).checked}send(key,$(key).checked)};
$('startup_loadout').onchange=()=>send('startup_loadout',$('startup_loadout').value?Number($('startup_loadout').value):null);
$('macros_enabled').onchange=e=>send('macros_enabled',e.target.checked);
$('macro_startup').onchange=e=>send('macro_startup',e.target.value);
$('travel_hotkey').onfocus=()=>send('travel_record',true);
$('travel_hotkey').onblur=()=>send('travel_record',false);
window.addEventListener('blur',()=>$('travel_hotkey').blur());
window.travelConflict=()=>{$('hotkey_status').textContent='That shortcut is already in use.';$('hotkey_status').style.color='#e69a8d'};
$('travel_hotkey').onkeydown=e=>{e.preventDefault();if(e.repeat)return;if(e.key==='Escape'){e.target.blur();return}const key=/^Key[A-Z]$/.test(e.code)?e.code.slice(3):/^Digit[0-9]$/.test(e.code)?e.code.slice(5):/^F([1-9]|1[0-2])$/.test(e.code)?e.code:null;if(!key||!(e.ctrlKey||e.shiftKey||e.altKey))return;send('travel_hotkey',[e.ctrlKey?'Ctrl':null,e.shiftKey?'Shift':null,e.altKey?'Alt':null,key].filter(Boolean).join('+'));e.target.blur()};
$('preview_enabled').onchange=()=>{previewEnabled=$('preview_enabled').checked;renderPreview()};$('preview_kind').onchange=renderPreview;
for(const key of ['unavailable','teleport'])$('override_'+key).onchange=()=>{for(const control of $('font_'+key).querySelectorAll('input,select'))control.disabled=!$('override_'+key).checked;state.toast[key]=$('override_'+key).checked?font(key):null;saveToast()};
for(const key of ['item_color','action_color','user_color','ping_sound','error_sound'])$(key).onchange=()=>{state.toast[key]=$(key).value;saveToast()};for(const button of document.querySelectorAll('[data-play]'))button.onclick=()=>{const sound=$(button.dataset.play).value;if(sound)send('sound_preview',sound)};
$('extension').onclick=()=>send('extension',true);
$('toasts_enabled').onchange=()=>{state.toast.enabled=$('toasts_enabled').checked;saveToast()};
send('ready',true);
</script></body></html>"##;
