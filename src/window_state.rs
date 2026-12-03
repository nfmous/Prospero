use std::fs;

use serde::{Deserialize,Serialize};
use tao::{dpi::{PhysicalPosition,PhysicalSize},event_loop::EventLoopWindowTarget,window::{Window,WindowBuilder}};

use crate::{data_dir,Command};

#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub struct Bounds { pub x:i32, pub y:i32, pub width:u32, pub height:u32 }

#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub struct Offset { pub x:i32, pub y:i32 }

#[derive(Default,Serialize,Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub main:Option<Bounds>,
    pub main_maximized:bool,
    pub settings_offset:Option<Offset>,
}

impl WindowState {
    pub fn load()->Self {
        fs::read(data_dir().join("window-state.json")).ok()
            .and_then(|bytes|serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let path=data_dir().join("window-state.json");
        if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
        if let Ok(bytes)=serde_json::to_vec(self){if let Err(error)=fs::write(path,bytes){eprintln!("Could not save window positions: {error}");}}
    }

    pub fn main_builder(&self,mut builder:WindowBuilder,target:&EventLoopWindowTarget<Command>)->WindowBuilder {
        if let Some(mut bounds)=self.main.filter(|bounds|bounds.width>=400&&bounds.height>=300&&bounds.width<=8000&&bounds.height<=8000){
            let monitors:Vec<_>=target.available_monitors().collect();
            let matching=monitors.iter().find(|monitor|{
                let p=monitor.position();let s=monitor.size();
                let right=(bounds.x as i64+bounds.width as i64).min(p.x as i64+s.width as i64);
                let bottom=(bounds.y as i64+bounds.height as i64).min(p.y as i64+s.height as i64);
                right-bounds.x.max(p.x) as i64>=120 && bottom-bounds.y.max(p.y) as i64>=80
            });
            if let Some(monitor)=matching.or_else(||target.primary_monitor().as_ref().and_then(|primary|monitors.iter().find(|monitor|monitor.name()==primary.name()))).or_else(||monitors.first()){
                let p=monitor.position();let s=monitor.size();
                bounds.width=bounds.width.min(s.width).max(400.min(s.width));
                bounds.height=bounds.height.min(s.height).max(300.min(s.height));
                if matching.is_none(){
                    bounds.x=p.x+(s.width as i32-bounds.width as i32)/2;
                    bounds.y=p.y+(s.height as i32-bounds.height as i32)/2;
                }else{
                    bounds.x=bounds.x.clamp(p.x,p.x+(s.width-bounds.width) as i32);
                    bounds.y=bounds.y.clamp(p.y,p.y+(s.height-bounds.height) as i32);
                }
            }
            builder=builder.with_inner_size(PhysicalSize::new(bounds.width,bounds.height))
                .with_position(PhysicalPosition::new(bounds.x,bounds.y));
        }else if let Some(monitor)=target.primary_monitor().or_else(||target.available_monitors().next()){
            let p=monitor.position();let s=monitor.size();
            builder=builder.with_position(PhysicalPosition::new(
                p.x+(s.width as i32-1280)/2,
                p.y+(s.height as i32-800)/2));
        }
        builder.with_maximized(self.main_maximized)
    }

    pub fn capture_main(&mut self,window:&Window) {
        if window.is_minimized(){return}
        self.main_maximized=window.is_maximized();
        if !self.main_maximized {
            if let Ok(position)=window.outer_position(){
                let size=window.inner_size();
                if size.width>=400&&size.height>=300 {self.main=Some(Bounds{x:position.x,y:position.y,width:size.width,height:size.height});}
            }
        }
    }

    pub fn place_settings(&self,settings:&Window,owner:&Window) {
        if owner.is_minimized(){return}
        let (Ok(owner_position),Some(monitor))=(owner.outer_position(),owner.current_monitor()) else{return};
        let owner_size=owner.outer_size();let settings_size=settings.outer_size();
        let center_x=owner_position.x+owner_size.width as i32/2-settings_size.width as i32/2;
        let center_y=owner_position.y+owner_size.height as i32/2-settings_size.height as i32/2;
        let offset=self.settings_offset.unwrap_or(Offset{x:0,y:0});
        let monitor_position=monitor.position();let monitor_size=monitor.size();
        let max_x=monitor_position.x+(monitor_size.width as i32-settings_size.width as i32).max(0);
        let max_y=monitor_position.y+(monitor_size.height as i32-settings_size.height as i32).max(0);
        settings.set_outer_position(PhysicalPosition::new(
            center_x.saturating_add(offset.x).clamp(monitor_position.x,max_x),
            center_y.saturating_add(offset.y).clamp(monitor_position.y,max_y)));
    }

    pub fn capture_settings(&mut self,settings:&Window,owner:&Window) {
        let (Ok(settings_position),Ok(owner_position))=(settings.outer_position(),owner.outer_position()) else{return};
        let owner_size=owner.outer_size();let settings_size=settings.outer_size();
        let center_x=owner_position.x+owner_size.width as i32/2-settings_size.width as i32/2;
        let center_y=owner_position.y+owner_size.height as i32/2-settings_size.height as i32/2;
        self.settings_offset=Some(Offset{x:settings_position.x-center_x,y:settings_position.y-center_y});
    }

    pub fn save_open_windows(&mut self,owner:&Window,settings:Option<&Window>) {
        self.capture_main(owner);
        if let Some(settings)=settings{self.capture_settings(settings,owner);}
        self.save();
    }
}
