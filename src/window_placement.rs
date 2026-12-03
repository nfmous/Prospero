use std::{fs,path::Path};

use serde::{Deserialize,Serialize};
use tao::{dpi::PhysicalPosition,event_loop::EventLoopWindowTarget,window::Window};
use windows::{core::BOOL,Win32::{Foundation::{HWND,LPARAM,RECT},UI::WindowsAndMessaging::{EnumWindows,GetWindowRect,GetWindowTextW,GetWindowThreadProcessId,IsWindowVisible}}};

#[derive(Clone,Copy,Default,Serialize,Deserialize)]
struct Point { x:i32, y:i32 }

#[derive(Default,Serialize,Deserialize)]
#[serde(default)]
pub struct FloatingPosition { absolute:Option<Point>, offset:Option<Point> }

struct WindowSearch { pid:Option<u32>, bounds:Option<RECT> }

unsafe extern "system" fn find_window(hwnd:HWND,param:LPARAM)->BOOL {
    let search=&mut *(param.0 as *mut WindowSearch);
    if !IsWindowVisible(hwnd).as_bool(){return BOOL(1)}
    if let Some(expected)=search.pid {
        let mut actual=0u32;
        GetWindowThreadProcessId(hwnd,Some(&mut actual));
        if actual!=expected{return BOOL(1)}
    }
    let mut title=[0u16;64];
    let length=GetWindowTextW(hwnd,&mut title);
    if length==0 || String::from_utf16_lossy(&title[..length as usize])!="Prospero" {return BOOL(1)}
    let mut bounds=RECT::default();
    if GetWindowRect(hwnd,&mut bounds).is_ok(){search.bounds=Some(bounds);return BOOL(0)}
    BOOL(1)
}

pub fn prospero_bounds(pid:Option<u32>)->Option<RECT>{
    let mut search=WindowSearch{pid,bounds:None};
    unsafe{let _=EnumWindows(Some(find_window),LPARAM((&mut search as *mut WindowSearch) as isize));}
    search.bounds
}

fn center(bounds:RECT,width:i32,height:i32)->Point {
    Point{x:bounds.left+(bounds.right-bounds.left-width)/2,y:bounds.top+(bounds.bottom-bounds.top-height)/2}
}

impl FloatingPosition {
    pub fn load(path:&Path)->Self {
        fs::read(path).ok().and_then(|bytes|serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn place<T>(&self,window:&Window,target:&EventLoopWindowTarget<T>,owner:Option<RECT>){
        let size=window.outer_size();let width=size.width as i32;let height=size.height as i32;
        let mut desired=match (owner,self.offset,self.absolute) {
            (Some(bounds),offset,_)=>{let mut point=center(bounds,width,height);if let Some(offset)=offset{point.x=point.x.saturating_add(offset.x);point.y=point.y.saturating_add(offset.y)}point},
            (None,_,Some(point))=>point,
            _=>{let Some(monitor)=target.primary_monitor().or_else(||target.available_monitors().next()) else{return};let p=monitor.position();let s=monitor.size();Point{x:p.x+(s.width as i32-width)/2,y:p.y+(s.height as i32-height)/2}}
        };
        let reference=owner.map(|rect|Point{x:rect.left+(rect.right-rect.left)/2,y:rect.top+(rect.bottom-rect.top)/2}).unwrap_or(desired);
        let monitors:Vec<_>=target.available_monitors().collect();
        let located=monitors.iter().find(|monitor|{let p=monitor.position();let s=monitor.size();reference.x>=p.x&&reference.x<p.x+s.width as i32&&reference.y>=p.y&&reference.y<p.y+s.height as i32});
        let monitor=located
            .or_else(||target.primary_monitor().as_ref().and_then(|primary|monitors.iter().find(|monitor|monitor.name()==primary.name())))
            .or_else(||monitors.first());
        let Some(monitor)=monitor else{return};let p=monitor.position();let s=monitor.size();
        if owner.is_none()&&self.absolute.is_some()&&located.is_none(){desired=Point{x:p.x+(s.width as i32-width)/2,y:p.y+(s.height as i32-height)/2};}
        let max_x=p.x+(s.width as i32-width).max(0);let max_y=p.y+(s.height as i32-height).max(0);
        window.set_outer_position(PhysicalPosition::new(desired.x.clamp(p.x,max_x),desired.y.clamp(p.y,max_y)));
    }

    pub fn save(&mut self,path:&Path,window:&Window,owner:Option<RECT>){
        let Ok(position)=window.outer_position() else{return};
        let size=window.outer_size();self.absolute=Some(Point{x:position.x,y:position.y});
        if let Some(bounds)=owner {let centered=center(bounds,size.width as i32,size.height as i32);self.offset=Some(Point{x:position.x-centered.x,y:position.y-centered.y});}
        if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
        if let Ok(bytes)=serde_json::to_vec(self){let _=fs::write(path,bytes);}
    }
}
