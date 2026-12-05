use tao::{dpi::{PhysicalPosition,PhysicalSize},event_loop::{EventLoopProxy,EventLoopWindowTarget},window::{Window,WindowBuilder}};
use tao::platform::windows::{WindowBuilderExtWindows,WindowExtWindows};
use wry::{WebView,WebViewBuilder};
use windows::Win32::{Foundation::{HWND,POINT,RECT},UI::{Input::KeyboardAndMouse::{GetAsyncKeyState,VK_CONTROL},WindowsAndMessaging::{GetCursorPos,GetForegroundWindow,GetWindowRect,ShowWindow,SW_HIDE,SW_SHOWNOACTIVATE}}};
use serde_json::{json,Value};
use std::{fs,time::{Duration,Instant}};

use crate::{Command,price_check::{self,Item,ModifierValue,SearchOptions}};

pub struct PriceWindow {pub window:Window,view:WebView,item:Option<Item>,game:String,league:String,selected:Vec<usize>,modifier_values:Vec<ModifierValue>,options:SearchOptions,listed:String,show_seller:bool,locked:bool,visible:bool,hold_seen:bool,opened_at:Instant,request_id:u64,last_url:Option<String>}

impl PriceWindow {
    pub fn new(target:&EventLoopWindowTarget<Command>,proxy:EventLoopProxy<Command>)->Result<Self,String>{
        let window=WindowBuilder::new().with_title("Prospero Price Check").with_decorations(false).with_always_on_top(true).with_skip_taskbar(true).with_visible(false).with_inner_size(PhysicalSize::new(500,720)).build(target).map_err(|error|error.to_string())?;
        let view=WebViewBuilder::new().with_html(include_str!("price_window.html")).with_ipc_handler(move |message|{let _=proxy.send_event(Command::PriceAction(message.body().to_string()));}).build(&window).map_err(|error|error.to_string())?;
        let settings=fs::read(crate::data_dir().join("price-check.json")).ok().and_then(|bytes|serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
        let currency=settings["currency"].as_str().filter(|currency|matches!(*currency,"any"|"chaos"|"divine")).unwrap_or("any").to_string();
        let listed=settings["listed"].as_str().filter(|listed|matches!(*listed,"any"|"1day"|"3days"|"1week"|"2weeks"|"1month"|"2months")).unwrap_or("any").to_string();
        let range=settings["stat_range"].as_u64().filter(|range|*range<=50).unwrap_or(2) as u8;
        Ok(Self{window,view,item:None,game:"poe1".into(),league:String::new(),selected:Vec::new(),modifier_values:Vec::new(),options:SearchOptions{online:true,currency,listed:listed.clone(),stat_range:range},listed,show_seller:settings["show_seller"].as_bool().unwrap_or(false),locked:false,visible:false,hold_seen:false,opened_at:Instant::now(),request_id:0,last_url:None})
    }
    pub fn show_item(&mut self,item:Item,game:&str,league:&str,locked:bool){
        self.item=Some(item);
        self.game=game.into();self.league=league.into();self.selected.clear();self.modifier_values.clear();self.options.online=true;self.locked=locked;self.visible=true;self.hold_seen=false;self.opened_at=Instant::now();self.last_url=None;
        let mut point=POINT::default();let _=unsafe{GetCursorPos(&mut point)};
        let mut bounds=RECT::default();let hwnd=unsafe{GetForegroundWindow()};let _=unsafe{GetWindowRect(hwnd,&mut bounds)};
        let x=if bounds.right>bounds.left{(point.x+24).min(bounds.right-510).max(bounds.left)}else{point.x+24};
        let y=if bounds.bottom>bounds.top{(point.y-60).min(bounds.bottom-730).max(bounds.top)}else{point.y-60};
        self.window.set_outer_position(PhysicalPosition::new(x,y));
        let item=self.item.as_ref().unwrap();
        let icon=crate::shopping::item_icon(game,&item.title,&item.base);
        let payload=json!({"title":item.title,"base":item.base,"rarity":item.rarity,"icon":icon,"mods":item.mods,"modLabels":item.mod_labels,"modValues":item.mod_values,"league":self.league,"game":self.game,"locked":locked,"currency":self.options.currency,"listed":self.listed,"statRange":self.options.stat_range,"showSeller":self.show_seller});
        let _=self.view.evaluate_script(&format!("showItem({payload})"));
        unsafe{let _=ShowWindow(HWND(self.window.hwnd() as _),SW_SHOWNOACTIVATE);}
        if locked{self.window.set_focus();}
    }
    pub fn hide(&mut self){self.visible=false;self.request_id+=1;self.last_url=None;unsafe{let _=ShowWindow(HWND(self.window.hwnd() as _),SW_HIDE);}self.window.set_visible(false)}
    pub fn tick(&mut self){if self.visible&&!self.locked{
        let held=unsafe{GetAsyncKeyState(VK_CONTROL.0 as i32)}<0;
        if held{self.hold_seen=true;}
        let mut point=POINT::default();let mut bounds=RECT::default();
        let hovered=unsafe{GetCursorPos(&mut point).is_ok()&&GetWindowRect(HWND(self.window.hwnd() as _),&mut bounds).is_ok()}&&point.x>=bounds.left&&point.x<bounds.right&&point.y>=bounds.top&&point.y<bounds.bottom;
        if !hovered&&self.opened_at.elapsed()>Duration::from_secs(2)&&((self.hold_seen&&!held)||self.opened_at.elapsed()>Duration::from_secs(8)){self.hide();}
    }}
    pub fn active_quick(&self)->bool{self.visible&&!self.locked}
    pub fn action(&mut self,body:&str,proxy:&EventLoopProxy<Command>)->Option<String>{
        let Ok(action)=serde_json::from_str::<Value>(body) else{return None};
        match action["type"].as_str()?{
            "close"=>self.hide(),
            "search"|"settings"=>{
                let selected=action["selected"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|n|n as usize).filter(|n|self.item.as_ref().is_some_and(|item|*n<item.mods.len())).take(30).collect();
                self.selected=selected;
                self.modifier_values=action["modifierValues"].as_array().into_iter().flatten().filter_map(|value|{
                    let index=value["index"].as_u64()? as usize;
                    if !self.selected.contains(&index){return None}
                    let number=|field:&str|value[field].as_f64().filter(|number|number.is_finite()&&number.abs()<=1_000_000.0);
                    let (min,max)=(number("min"),number("max"));
                    if min.zip(max).is_some_and(|(min,max)|min>max){return None}
                    Some(ModifierValue{index,min,max})
                }).take(30).collect();
                self.options.online=action["online"].as_bool().unwrap_or(true);
                if let Some(currency)=action["currency"].as_str().filter(|currency|matches!(*currency,"any"|"chaos"|"divine")){self.options.currency=currency.into();}
                if let Some(listed)=action["listed"].as_str().filter(|listed|matches!(*listed,"any"|"1day"|"3days"|"1week"|"2weeks"|"1month"|"2months")){self.listed=listed.into();self.options.listed=listed.into();}
                self.options.stat_range=action["statRange"].as_u64().filter(|range|*range<=50).unwrap_or(2) as u8;
                self.show_seller=action["showSeller"].as_bool().unwrap_or(false);
                let settings=json!({"currency":self.options.currency,"listed":self.listed,"stat_range":self.options.stat_range,"show_seller":self.show_seller});
                let _=fs::write(crate::data_dir().join("price-check.json"),settings.to_string());
                if let Some(league)=action["league"].as_str().map(str::trim).filter(|league|!league.is_empty()&&league.len()<=80&&!league.contains('/')&&!league.contains('\\')){self.league=league.into();}
                if action["type"]=="search"{self.search(proxy);}
            },
            "open"=>return self.last_url.clone(),
            _=>{},
        }
        None
    }
    pub fn search(&mut self,proxy:&EventLoopProxy<Command>){
        let Some(item)=self.item.clone() else{return};
        self.request_id+=1;let id=self.request_id;
        self.last_url=None;
        let _=self.view.evaluate_script("setPriceStatus('Searching PoE trade…')");
        let game=self.game.clone();let league=self.league.clone();let selected=self.selected.clone();let values=self.modifier_values.clone();let options=self.options.clone();let proxy=proxy.clone();
        std::thread::spawn(move||{
            let league=if league.is_empty(){crate::shopping::current_league(&game)}else{Ok(league)};
            let result=league.and_then(|league|price_check::check(&item,&game,&league,&selected,&values,&options));
            let _=proxy.send_event(Command::PriceResult(id,result));
        });
    }
    pub fn result(&mut self,id:u64,result:Result<Value,String>){
        if id!=self.request_id{return}
        match result{
            Ok(data)=>{
                self.league=data["league"].as_str().unwrap_or("").into();
                self.last_url=data["url"].as_str().map(str::to_string);
                let _=self.view.evaluate_script(&format!("setPriceResult({data})"));
            },
            Err(error)=>{let message=serde_json::to_string(&error).unwrap_or_default();let _=self.view.evaluate_script(&format!("setPriceStatus({message})"));}
        }
    }
}
