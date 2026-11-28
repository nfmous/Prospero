use tao::{event_loop::EventLoopProxy,platform::windows::WindowExtWindows,window::Window};
use windows::Win32::{Foundation::{HWND,LPARAM,LRESULT,WPARAM},UI::{Input::KeyboardAndMouse::{RegisterHotKey,UnregisterHotKey,HOT_KEY_MODIFIERS,MOD_ALT,MOD_CONTROL,MOD_NOREPEAT,MOD_SHIFT},Shell::{DefSubclassProc,RemoveWindowSubclass,SetWindowSubclass},WindowsAndMessaging::WM_HOTKEY}};

use crate::Command;

const HOTKEY_ID:i32=0x5052;
const SUBCLASS_ID:usize=2;

#[derive(Clone,PartialEq,Eq)]
pub struct Hotkey {pub label:String,modifiers:HOT_KEY_MODIFIERS,key:u32}

pub fn parse(value:&str)->Option<Hotkey>{
    let mut ctrl=false;let mut shift=false;let mut alt=false;let mut key=None;
    for part in value.split('+'){
        let part=part.trim().to_ascii_uppercase();
        match part.as_str(){
            "CTRL"|"CONTROL" if !ctrl=>ctrl=true,
            "SHIFT" if !shift=>shift=true,
            "ALT" if !alt=>alt=true,
            _ if key.is_none()=>{
                let bytes=part.as_bytes();
                key=if bytes.len()==1&&(bytes[0].is_ascii_uppercase()||bytes[0].is_ascii_digit()){Some(bytes[0] as u32)}
                    else if let Some(number)=part.strip_prefix('F').and_then(|number|number.parse::<u32>().ok()).filter(|number|(1..=12).contains(number)){Some(0x6f+number)}
                    else{None};
                if key.is_none(){return None}
            },
            _=>return None,
        }
    }
    if !(ctrl||shift||alt){return None}
    let key=key?;
    let mut modifiers=MOD_NOREPEAT;
    let mut label=Vec::new();
    if ctrl{modifiers|=MOD_CONTROL;label.push("Ctrl")}
    if shift{modifiers|=MOD_SHIFT;label.push("Shift")}
    if alt{modifiers|=MOD_ALT;label.push("Alt")}
    let key_label=if (0x70..=0x7b).contains(&key){format!("F{}",key-0x6f)}else{(key as u8 as char).to_string()};
    label.push(&key_label);
    Some(Hotkey{label:label.join("+"),modifiers,key})
}

pub struct Guard {hwnd:HWND,_proxy:Box<EventLoopProxy<Command>>,active:Option<Hotkey>}
impl Guard {
    pub fn new(window:&Window,proxy:EventLoopProxy<Command>)->Result<Self,String>{
        let hwnd=HWND(window.hwnd() as _);
        let proxy=Box::new(proxy);
        if !unsafe{SetWindowSubclass(hwnd,Some(hotkey_proc),SUBCLASS_ID,&*proxy as *const _ as usize)}.as_bool(){return Err("Could not receive global hotkeys".into())}
        Ok(Self{hwnd,_proxy:proxy,active:None})
    }
    pub fn register(&mut self,hotkey:Hotkey)->Result<(),String>{
        if self.active.as_ref()==Some(&hotkey){return Ok(())}
        if self.active.is_some(){let _=unsafe{UnregisterHotKey(Some(self.hwnd),HOTKEY_ID)};}
        match unsafe{RegisterHotKey(Some(self.hwnd),HOTKEY_ID,hotkey.modifiers,hotkey.key)}{
            Ok(())=>{self.active=Some(hotkey);Ok(())},
            Err(error)=>{
                let previous=self.active.take();
                if let Some(previous)=previous{if unsafe{RegisterHotKey(Some(self.hwnd),HOTKEY_ID,previous.modifiers,previous.key)}.is_ok(){self.active=Some(previous)}}
                Err(format!("That shortcut is unavailable: {error}"))
            }
        }
    }
}
impl Drop for Guard {fn drop(&mut self){unsafe{if self.active.is_some(){let _=UnregisterHotKey(Some(self.hwnd),HOTKEY_ID);}let _=RemoveWindowSubclass(self.hwnd,Some(hotkey_proc),SUBCLASS_ID);}}}

unsafe extern "system" fn hotkey_proc(hwnd:HWND,message:u32,wparam:WPARAM,lparam:LPARAM,_subclass:usize,reference:usize)->LRESULT{
    if message==WM_HOTKEY&&wparam.0==HOTKEY_ID as usize{
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        let _=proxy.send_event(Command::HotkeyTravel);
        return LRESULT(0)
    }
    DefSubclassProc(hwnd,message,wparam,lparam)
}
