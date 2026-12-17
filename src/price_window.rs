use tao::{dpi::{PhysicalPosition,PhysicalSize},event_loop::{EventLoopProxy,EventLoopWindowTarget},window::{Window,WindowBuilder}};
use tao::platform::windows::{WindowBuilderExtWindows,WindowExtWindows};
use wry::{WebView,WebViewBuilder};
use windows::Win32::{Foundation::{HWND,POINT,RECT},UI::{Input::KeyboardAndMouse::{GetAsyncKeyState,VK_CONTROL},WindowsAndMessaging::{GetCursorPos,GetWindowRect,ShowWindow,SW_HIDE,SW_SHOWNOACTIVATE}}};
use serde_json::{json,Value};
use std::{fs,time::{Duration,Instant}};

use crate::{Command,price_check::{self,Item,ModifierValue,SearchOptions}};

pub struct PriceWindow {pub window:Window,view:WebView,item:Option<Item>,game:String,league:String,selected:Vec<usize>,unmatched:Vec<usize>,modifier_values:Vec<ModifierValue>,options:SearchOptions,listed:String,show_seller:bool,locked:bool,visible:bool,hold_seen:bool,opened_at:Instant,request_id:u64,last_url:Option<String>}

fn popup_position(cursor:POINT,screen:RECT,width:i32,height:i32)->PhysicalPosition<i32>{
    PhysicalPosition::new(
        (cursor.x+24).clamp(screen.left,screen.right-width),
        (cursor.y-60).clamp(screen.top,screen.bottom-height),
    )
}

impl PriceWindow {
    pub fn new(target:&EventLoopWindowTarget<Command>,proxy:EventLoopProxy<Command>)->Result<Self,String>{
        let window=WindowBuilder::new().with_title("Prospero Price Check").with_decorations(false).with_always_on_top(true).with_skip_taskbar(true).with_visible(false).with_inner_size(PhysicalSize::new(440,720)).build(target).map_err(|error|error.to_string())?;
        let view=WebViewBuilder::new().with_html(include_str!("price_window.html")).with_ipc_handler(move |message|{let _=proxy.send_event(Command::PriceAction(message.body().to_string()));}).build(&window).map_err(|error|error.to_string())?;
        let settings=fs::read(crate::data_dir().join("price-check.json")).ok().and_then(|bytes|serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
        let currency=settings["currency"].as_str().filter(|currency|matches!(*currency,"any"|"chaos"|"exalted"|"divine")).unwrap_or("any").to_string();
        let listed=settings["listed"].as_str().filter(|listed|matches!(*listed,"any"|"1day"|"3days"|"1week"|"2weeks"|"1month"|"2months")).unwrap_or("any").to_string();
        let saved_range=settings["stat_range"].as_u64().filter(|range|*range<=50).unwrap_or(10);
        let range=if saved_range==2&&settings["stat_range_default_version"].as_u64().unwrap_or(0)<2{10}else{saved_range} as u8;
        Ok(Self{window,view,item:None,game:"poe1".into(),league:String::new(),selected:Vec::new(),unmatched:Vec::new(),modifier_values:Vec::new(),options:SearchOptions{online:true,currency,listed:listed.clone(),stat_range:range},listed,show_seller:settings["show_seller"].as_bool().unwrap_or(false),locked:false,visible:false,hold_seen:false,opened_at:Instant::now(),request_id:0,last_url:None})
    }
    pub fn show_item(&mut self,item:Item,game:&str,league:&str,locked:bool,target:&EventLoopWindowTarget<Command>){
        if matches!(self.options.currency.as_str(),"chaos"|"exalted") {
            self.options.currency=crate::exchange::base_currency(game).0.into();
        }
        self.selected=price_check::default_modifiers(&item);
        self.item=Some(item);
        self.game=game.into();self.league=league.into();self.unmatched.clear();self.modifier_values.clear();self.options.online=true;self.locked=locked;self.visible=true;self.hold_seen=false;self.opened_at=Instant::now();self.last_url=None;
        let mut point=POINT::default();let _=unsafe{GetCursorPos(&mut point)};
        let monitor=target.available_monitors().find(|monitor|{let p=monitor.position();let s=monitor.size();point.x>=p.x&&point.x<p.x+s.width as i32&&point.y>=p.y&&point.y<p.y+s.height as i32})
            .or_else(||target.primary_monitor()).or_else(||target.available_monitors().next());
        if let Some(monitor)=monitor{
            let p=monitor.position();let s=monitor.size();
            let width=440.min(s.width as i32);let height=720.min((s.height as i32-48).max(1));
            self.window.set_inner_size(PhysicalSize::new(width as u32,height as u32));
            let screen=RECT{left:p.x,top:p.y,right:p.x+s.width as i32,bottom:p.y+s.height as i32-48};
            self.window.set_outer_position(popup_position(point,screen,width,height));
        }
        let item=self.item.as_ref().unwrap();
        let icon=crate::shopping::item_icon(game,&item.title,&item.base);
        let payload=json!({"title":item.title,"base":item.base,"rarity":item.rarity,"icon":icon,"mods":item.mods,"modLabels":item.mod_labels,"modValues":item.mod_values,"selected":self.selected,"league":self.league,"game":self.game,"locked":locked,"currency":self.options.currency,"listed":self.listed,"statRange":self.options.stat_range,"showSeller":self.show_seller});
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
                if let Some(currency)=action["currency"].as_str().filter(|currency|matches!(*currency,"any"|"divine")||*currency==crate::exchange::base_currency(&self.game).0){self.options.currency=currency.into();}
                if let Some(listed)=action["listed"].as_str().filter(|listed|matches!(*listed,"any"|"1day"|"3days"|"1week"|"2weeks"|"1month"|"2months")){self.listed=listed.into();self.options.listed=listed.into();}
                self.options.stat_range=action["statRange"].as_u64().filter(|range|*range<=50).unwrap_or(2) as u8;
                self.show_seller=action["showSeller"].as_bool().unwrap_or(false);
                let settings=json!({"currency":self.options.currency,"listed":self.listed,"stat_range":self.options.stat_range,"stat_range_default_version":2,"show_seller":self.show_seller});
                let _=fs::write(crate::data_dir().join("price-check.json"),settings.to_string());
                if let Some(league)=action["league"].as_str().map(str::trim).filter(|league|!league.is_empty()&&league.len()<=80&&!league.contains('/')&&!league.contains('\\')){self.league=league.into();}
                if action["type"]=="search"{self.search(proxy);}
            },
            "open"=>return self.last_url.clone(),
            "report"=>{
                let index=action["index"].as_u64().and_then(|index|usize::try_from(index).ok())?;
                if !self.unmatched.contains(&index){return None}
                let item=self.item.as_ref()?;
                let context=json!({"game":self.game,"title":item.title,"base":item.base,"mods":item.mods,"mod_groups":item.mod_groups,"selected_mods":self.selected});
                let _=proxy.send_event(Command::PriceReport(context,index,self.request_id));
            },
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
            let context=json!({"game":game,"title":item.title,"base":item.base,"mods":item.mods,"mod_groups":item.mod_groups});
            let unmatched=crate::shopping::unmatched_modifiers(&context);
            let result=league.and_then(|league|price_check::check(&item,&game,&league,&selected,&values,&options));
            let _=proxy.send_event(Command::PriceResult(id,result,unmatched));
        });
    }
    pub fn result(&mut self,id:u64,result:Result<Value,String>,unmatched:Vec<usize>,rates:&std::collections::HashMap<&str,crate::exchange::RateState>){
        if id!=self.request_id{return}
        self.unmatched=unmatched;
        let _=self.view.evaluate_script(&format!("setPriceModifierErrors({})",json!(self.unmatched)));
        match result{
            Ok(mut data)=>{
                self.league=data["league"].as_str().unwrap_or("").into();
                if let Some(table)=rates.get(self.game.as_str()).and_then(|state|state.snapshot.as_ref()).and_then(|snapshot|snapshot.by_league.get(&self.league)) {
                    for listing in data["listings"].as_array_mut().into_iter().flatten() {
                        let (Some(amount),Some(currency))=(listing["amount"].as_f64(),listing["currency"].as_str()) else {continue};
                        if let Some(value)=crate::exchange::conversion(&self.game,table,amount,currency) {
                            listing["conversion"]=json!(value);
                        }
                    }
                }
                self.last_url=data["url"].as_str().map(str::to_string);
                let _=self.view.evaluate_script(&format!("setPriceResult({data})"));
            },
            Err(error)=>{let message=serde_json::to_string(&error).unwrap_or_default();let _=self.view.evaluate_script(&format!("setPriceStatus({message})"));}
        }
    }
    pub fn report_result(&mut self,id:u64,index:usize,result:Result<(),String>){
        if id!=self.request_id||!self.unmatched.contains(&index){return}
        let payload=match result{Ok(())=>json!({"ok":true}),Err(message)=>json!({"ok":false,"message":message})};
        let _=self.view.evaluate_script(&format!("priceReportDone({index},{payload})"));
    }
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn footer_stays_on_screen_near_bottom_edge(){
        let screen=RECT{left:2000,top:0,right:3280,bottom:672};
        let pos=popup_position(POINT{x:3150,y:650},screen,500,620);
        assert_eq!((pos.x,pos.y),(2780,52));
    }
}
