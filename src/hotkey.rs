use tao::{event_loop::EventLoopProxy,platform::windows::WindowExtWindows,window::Window};
use windows::Win32::{Foundation::{HWND,LPARAM,LRESULT,WPARAM},UI::{Input::KeyboardAndMouse::{RegisterHotKey,UnregisterHotKey,HOT_KEY_MODIFIERS,MOD_ALT,MOD_CONTROL,MOD_NOREPEAT,MOD_SHIFT},Shell::{DefSubclassProc,RemoveWindowSubclass,SetWindowSubclass},WindowsAndMessaging::WM_HOTKEY}};

use crate::Command;

const HOTKEY_ID:i32=0x5052;
const SELLER_HOTKEY_ID:i32=0x5053;
const REFRESH_HOTKEY_ID:i32=0x5054;
#[cfg(debug_assertions)] const PRICE_HOTKEY_ID:i32=0x5055;
#[cfg(debug_assertions)] const PRICE_LOCKED_HOTKEY_ID:i32=0x5056;
const SUBCLASS_ID:usize=2;
const FIRST_MACRO_ID:i32=0x5100;

#[derive(Clone,PartialEq,Eq)]
pub struct Hotkey {pub label:String,modifiers:HOT_KEY_MODIFIERS,key:u32}
impl Hotkey {
    pub fn key_code(&self)->u16 {self.key as u16}
}

pub fn parse(value:&str)->Option<Hotkey>{
    parse_binding(value,false)
}

pub fn parse_macro(value:&str)->Option<Hotkey>{
    parse_binding(value,true)
}

fn parse_binding(value:&str,allow_function_key:bool)->Option<Hotkey>{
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
    let key=key?;
    if !(ctrl||shift||alt||allow_function_key&&(0x70..=0x7b).contains(&key)){return None}
    let mut modifiers=MOD_NOREPEAT;
    let mut label=Vec::new();
    if ctrl{modifiers|=MOD_CONTROL;label.push("Ctrl")}
    if shift{modifiers|=MOD_SHIFT;label.push("Shift")}
    if alt{modifiers|=MOD_ALT;label.push("Alt")}
    let key_label=if (0x70..=0x7b).contains(&key){format!("F{}",key-0x6f)}else{(key as u8 as char).to_string()};
    label.push(&key_label);
    Some(Hotkey{label:label.join("+"),modifiers,key})
}

pub struct Guard {hwnd:HWND,_proxy:Box<EventLoopProxy<Command>>,active:Option<Hotkey>,seller_active:bool,refresh_active:bool,#[cfg(debug_assertions)] price_active:bool,#[cfg(debug_assertions)] price_locked_active:bool,
    macros:Vec<(i32,Hotkey)>,next_macro_id:i32}
impl Guard {
    pub fn new(window:&Window,proxy:EventLoopProxy<Command>)->Result<Self,String>{
        let hwnd=HWND(window.hwnd() as _);
        let proxy=Box::new(proxy);
        if !unsafe{SetWindowSubclass(hwnd,Some(hotkey_proc),SUBCLASS_ID,&*proxy as *const _ as usize)}.as_bool(){return Err("Could not receive global hotkeys".into())}
        Ok(Self{hwnd,_proxy:proxy,active:None,seller_active:false,refresh_active:false,#[cfg(debug_assertions)] price_active:false,#[cfg(debug_assertions)] price_locked_active:false,
            macros:Vec::new(),next_macro_id:FIRST_MACRO_ID})
    }
    pub fn macro_binding(&self,id:i32)->Option<&Hotkey>{
        self.macros.iter().find(|entry|entry.0==id).map(|entry|&entry.1)
    }
    pub fn retain_macros(&mut self,keep:impl Fn(&str)->bool){
        self.macros.retain(|(id,key)|{
            if keep(&key.label){return true}
            let _=unsafe{UnregisterHotKey(Some(self.hwnd),*id)};
            false
        });
    }
    pub fn register_macro(&mut self,binding:Hotkey)->Result<(),String>{
        if self.macros.iter().any(|(_,key)|key==&binding){return Ok(())}
        // Avoid recycling an ID while an old WM_HOTKEY could still be queued.
        for _ in FIRST_MACRO_ID..0xc000 {
            let id=self.next_macro_id;
            self.next_macro_id=if id==0xbfff{FIRST_MACRO_ID}else{id+1};
            if self.macro_binding(id).is_some(){continue}
            unsafe{RegisterHotKey(Some(self.hwnd),id,binding.modifiers,binding.key)}
                .map_err(|_|format!("{} is unavailable. Choose another shortcut.",binding.label))?;
            self.macros.push((id,binding));
            return Ok(())
        }
        Err("No global shortcut slots available".into())
    }
    pub fn register(&mut self,hotkey:Hotkey)->Result<(),String>{
        if hotkey.label=="Shift+Alt+T"{return Err("Alt+Shift+T is reserved for travel to the seller with the most matching listings".into())}
        if hotkey.label=="Ctrl+Shift+R"{return Err("Ctrl+Shift+R is reserved for refreshing the active trade search".into())}
        #[cfg(debug_assertions)] if matches!(hotkey.label.as_str(),"Ctrl+D"|"Ctrl+Alt+D"){return Err("That shortcut is reserved for item price checking".into())}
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
    pub fn register_seller(&mut self)->Result<(),String>{
        unsafe{RegisterHotKey(Some(self.hwnd),SELLER_HOTKEY_ID,MOD_ALT|MOD_SHIFT|MOD_NOREPEAT,'T' as u32)}
            .map_err(|error|format!("Alt+Shift+T is unavailable: {error}"))?;
        self.seller_active=true;
        Ok(())
    }
    pub fn register_refresh(&mut self)->Result<(),String>{
        unsafe{RegisterHotKey(Some(self.hwnd),REFRESH_HOTKEY_ID,MOD_CONTROL|MOD_SHIFT|MOD_NOREPEAT,'R' as u32)}
            .map_err(|error|format!("Ctrl+Shift+R is unavailable: {error}"))?;
        self.refresh_active=true;
        Ok(())
    }
    #[cfg(debug_assertions)] pub fn register_price(&mut self)->Result<(),String>{
        unsafe{RegisterHotKey(Some(self.hwnd),PRICE_HOTKEY_ID,MOD_CONTROL|MOD_NOREPEAT,'D' as u32)}
            .map_err(|error|format!("Ctrl+D price check is unavailable: {error}"))?;
        self.price_active=true;
        match unsafe{RegisterHotKey(Some(self.hwnd),PRICE_LOCKED_HOTKEY_ID,MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,'D' as u32)}{
            Ok(())=>{self.price_locked_active=true;Ok(())},
            Err(error)=>Err(format!("Ctrl+Alt+D locked price check is unavailable: {error}")),
        }
    }
}
impl Drop for Guard {fn drop(&mut self){self.retain_macros(|_|false);unsafe{if self.active.is_some(){let _=UnregisterHotKey(Some(self.hwnd),HOTKEY_ID);}if self.seller_active{let _=UnregisterHotKey(Some(self.hwnd),SELLER_HOTKEY_ID);}if self.refresh_active{let _=UnregisterHotKey(Some(self.hwnd),REFRESH_HOTKEY_ID);}#[cfg(debug_assertions)] if self.price_active{let _=UnregisterHotKey(Some(self.hwnd),PRICE_HOTKEY_ID);}#[cfg(debug_assertions)] if self.price_locked_active{let _=UnregisterHotKey(Some(self.hwnd),PRICE_LOCKED_HOTKEY_ID);}let _=RemoveWindowSubclass(self.hwnd,Some(hotkey_proc),SUBCLASS_ID);}}}

unsafe extern "system" fn hotkey_proc(hwnd:HWND,message:u32,wparam:WPARAM,lparam:LPARAM,_subclass:usize,reference:usize)->LRESULT{
    if message==WM_HOTKEY&&(FIRST_MACRO_ID as usize..0xc000).contains(&wparam.0){
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        let _=proxy.send_event(Command::MacroHotkey(wparam.0 as i32));
        return LRESULT(0)
    }
    if message==WM_HOTKEY&&wparam.0==HOTKEY_ID as usize{
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        let _=proxy.send_event(Command::HotkeyTravel);
        return LRESULT(0)
    }
    if message==WM_HOTKEY&&wparam.0==SELLER_HOTKEY_ID as usize{
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        let _=proxy.send_event(Command::HotkeySeller);
        return LRESULT(0)
    }
    if message==WM_HOTKEY&&wparam.0==REFRESH_HOTKEY_ID as usize{
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        let _=proxy.send_event(Command::HotkeyRefresh);
        return LRESULT(0)
    }
    #[cfg(debug_assertions)] if message==WM_HOTKEY&&(wparam.0==PRICE_HOTKEY_ID as usize||wparam.0==PRICE_LOCKED_HOTKEY_ID as usize){
        let proxy=&*(reference as *const EventLoopProxy<Command>);
        let _=proxy.send_event(Command::PriceHotkey(wparam.0==PRICE_LOCKED_HOTKEY_ID as usize));
        return LRESULT(0)
    }
    DefSubclassProc(hwnd,message,wparam,lparam)
}
