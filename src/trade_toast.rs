use std::{ffi::c_void,time::{Duration,Instant}};

use tao::{dpi::PhysicalSize,event_loop::EventLoopWindowTarget,platform::windows::{WindowBuilderExtWindows,WindowExtWindows},window::{Window,WindowBuilder}};
use windows::core::{BOOL,PCWSTR};
use windows::Win32::{
    Foundation::{COLORREF,HWND,LPARAM,POINT,RECT,SIZE},
    Graphics::Gdi::{CreateCompatibleDC,CreateDIBSection,CreateFontW,CreatePen,CreateSolidBrush,DeleteDC,DeleteObject,GetDC,GetTextExtentPoint32W,ReleaseDC,RoundRect,SelectObject,SetBkMode,SetTextColor,TextOutW,AC_SRC_ALPHA,AC_SRC_OVER,BI_RGB,BITMAPINFO,BITMAPINFOHEADER,BLENDFUNCTION,CLEARTYPE_QUALITY,CLIP_DEFAULT_PRECIS,DEFAULT_CHARSET,DIB_RGB_COLORS,HGDIOBJ,OUT_DEFAULT_PRECIS,PS_SOLID,TRANSPARENT},
    UI::WindowsAndMessaging::{EnumWindows,GetForegroundWindow,GetWindowLongPtrW,GetWindowRect,GetWindowTextLengthW,GetWindowTextW,IsWindowVisible,SetWindowLongPtrW,ShowWindow,UpdateLayeredWindow,GWL_EXSTYLE,SW_HIDE,SW_SHOWNOACTIVATE,ULW_ALPHA,WS_EX_LAYERED,WS_EX_NOACTIVATE,WS_EX_TOOLWINDOW,WS_EX_TRANSPARENT}
};

use crate::Command;
use crate::toast_settings::{FontStyle,ToastSettings};

const MIN_WIDTH:i32=96;
const HORIZONTAL_PADDING:i32=48;
const HEIGHT:i32=80;

pub struct TradeToast {window:Window,text:String,settings:ToastSettings,content_width:i32,until:Option<Instant>,last_position:Option<(i32,i32,i32)>}

impl TradeToast {
    pub fn new(target:&EventLoopWindowTarget<Command>)->Result<Self,String>{
        let window=WindowBuilder::new().with_title("Prospero trade status").with_decorations(false)
            .with_always_on_top(true).with_skip_taskbar(true).with_visible(false)
            .with_inner_size(PhysicalSize::new(MIN_WIDTH as u32,HEIGHT as u32))
            .build(target).map_err(|error|error.to_string())?;
        let hwnd=HWND(window.hwnd() as _);
        unsafe {
            let style=GetWindowLongPtrW(hwnd,GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd,GWL_EXSTYLE,style|(WS_EX_LAYERED|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_TRANSPARENT).0 as isize);
        }
        Ok(Self{window,text:String::new(),settings:ToastSettings::default(),content_width:0,until:None,last_position:None})
    }

    pub fn set_settings(&mut self, settings: ToastSettings) {
        self.settings=settings;
        self.content_width=self.measure_text_width();
        self.last_position=None;
        if !self.settings.enabled {self.hide();}
        else if self.active(){self.tick();}
    }

    pub fn hide(&mut self){
        self.until=None;
        self.last_position=None;
        unsafe{let _=ShowWindow(HWND(self.window.hwnd() as _),SW_HIDE);}
    }

    pub fn show(&mut self,message:&str){
        self.text=message.chars().take(180).collect();
        self.content_width=self.measure_text_width();
        self.until=Some(Instant::now()+Duration::from_secs(4));
        self.last_position=None;
        self.tick();
    }

    pub fn active(&self)->bool{self.until.is_some()}

    fn styled_segments(&self)->(&FontStyle,Vec<(String,&'static str)>) {
        let message=self.text.as_str();
        if let Some(user)=message.strip_prefix("Teleporting to ") {
            return (self.settings.teleport.as_ref().unwrap_or(&self.settings.base),vec![("Teleporting to ".into(),"action"),(user.into(),"user")]);
        }
        if let Some(rest)=message.strip_prefix("Repeated teleport to ") {
            let (user,suffix)=rest.split_once(" · ").unwrap_or((rest,""));
            let mut parts=vec![("Repeated teleport to ".into(),"action"),(user.into(),"user")];
            if !suffix.is_empty(){parts.push((format!(" · {suffix}"),"action"));}
            return (self.settings.teleport.as_ref().unwrap_or(&self.settings.base),parts);
        }
        if message.starts_with("Item no longer available") {
            return (self.settings.unavailable.as_ref().unwrap_or(&self.settings.base),vec![("Item".into(),"item"),(message[4..].into(),"action")]);
        }
        (&self.settings.base,vec![(message.into(),"action")])
    }

    fn measure_text_width(&self)->i32 {
        let (style,segments)=self.styled_segments();
        unsafe {
            let screen=GetDC(None);
            let memory=CreateCompatibleDC(Some(screen));
            let face:Vec<u16>=style.family.encode_utf16().chain(std::iter::once(0)).collect();
            let font=CreateFontW(-(style.size as i32),0,0,0,if style.bold{700}else{400},u32::from(style.italic),0,0,
                DEFAULT_CHARSET,OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,CLEARTYPE_QUALITY,0,PCWSTR(face.as_ptr()));
            let old_font=SelectObject(memory,HGDIOBJ(font.0));
            let mut width=0i32;
            for (text,_) in segments {
                let encoded:Vec<u16>=text.encode_utf16().collect();
                let mut size=SIZE::default();
                if GetTextExtentPoint32W(memory,&encoded,&mut size).as_bool(){width=width.saturating_add(size.cx);}
            }
            SelectObject(memory,old_font);
            let _=DeleteObject(HGDIOBJ(font.0));let _=DeleteDC(memory);let _=ReleaseDC(None,screen);
            width
        }
    }


    pub fn tick(&mut self){
        if !self.settings.enabled {self.hide();return}
        let hwnd=HWND(self.window.hwnd() as _);
        if !self.until.is_some_and(|until|Instant::now()<until){
            self.until=None;self.last_position=None;
            unsafe{let _=ShowWindow(hwnd,SW_HIDE);}
            return;
        }
        let Some(game)=foreground_poe_window() else {self.last_position=None;unsafe{let _=ShowWindow(hwnd,SW_HIDE);}return};
        let mut bounds=RECT::default();
        if unsafe{GetWindowRect(game,&mut bounds)}.is_err(){return}
        let width=bounds.right-bounds.left;
        let height=bounds.bottom-bounds.top;
        if width<MIN_WIDTH+24||height<HEIGHT{self.last_position=None;unsafe{let _=ShowWindow(hwnd,SW_HIDE);}return}
        let toast_width=self.content_width.saturating_add(HORIZONTAL_PADDING).max(MIN_WIDTH).min(width-24);
        let x=bounds.left+(width-toast_width)/2;
        let y=bounds.bottom-height/5-HEIGHT/2;
        if self.last_position!=Some((x,y,toast_width)){
            if let Err(error)=self.draw_at(x,y,toast_width){eprintln!("Could not draw trade toast: {error}");return}
            self.last_position=Some((x,y,toast_width));
        }
        unsafe{let _=ShowWindow(hwnd,SW_SHOWNOACTIVATE);}
    }

    fn draw_at(&self,x:i32,y:i32,width:i32)->Result<(),String>{
        let hwnd=HWND(self.window.hwnd() as _);
        unsafe {
            let screen=GetDC(None);
            let memory=CreateCompatibleDC(Some(screen));
            let mut info=BITMAPINFO::default();
            info.bmiHeader=BITMAPINFOHEADER{biSize:std::mem::size_of::<BITMAPINFOHEADER>() as u32,biWidth:width,biHeight:-HEIGHT,biPlanes:1,biBitCount:32,biCompression:BI_RGB.0,..Default::default()};
            let mut bits: *mut c_void=std::ptr::null_mut();
            let bitmap=match CreateDIBSection(Some(screen),&info,DIB_RGB_COLORS,&mut bits,None,0){
                Ok(bitmap)=>bitmap,
                Err(error)=>{let _=DeleteDC(memory);let _=ReleaseDC(None,screen);return Err(error.to_string())}
            };
            let old_bitmap=SelectObject(memory,HGDIOBJ(bitmap.0));
            let pixels=std::slice::from_raw_parts_mut(bits as *mut u8,(width*HEIGHT*4) as usize);
            pixels.fill(0);

            let background=CreateSolidBrush(COLORREF(0x00231c17));
            let border=CreatePen(PS_SOLID,1,COLORREF(0x0062a7c7));
            let old_brush=SelectObject(memory,HGDIOBJ(background.0));
            let old_pen=SelectObject(memory,HGDIOBJ(border.0));
            let _=RoundRect(memory,4,4,width-4,HEIGHT-4,18,18);
            SelectObject(memory,old_brush);SelectObject(memory,old_pen);
            let _=DeleteObject(HGDIOBJ(background.0));let _=DeleteObject(HGDIOBJ(border.0));

            let (style,segments)=self.styled_segments();
            let mut face:Vec<u16>=style.family.encode_utf16().chain(std::iter::once(0)).collect();
            let font=CreateFontW(-(style.size as i32),0,0,0,if style.bold{700}else{400},u32::from(style.italic),0,0,
                DEFAULT_CHARSET,OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,CLEARTYPE_QUALITY,0,PCWSTR(face.as_mut_ptr()));
            let old_font=SelectObject(memory,HGDIOBJ(font.0));
            SetBkMode(memory,TRANSPARENT);
            let measured:Vec<_>=segments.iter().map(|(text,part)|{
                let encoded:Vec<u16>=text.encode_utf16().collect();
                let mut size=SIZE::default();
                let _=GetTextExtentPoint32W(memory,&encoded,&mut size);
                (encoded,*part,size)
            }).collect();
            let total:i32=measured.iter().map(|(_,_,size)|size.cx).sum();
            let mut left=((width-total)/2).max(16);
            for (text,part,size) in &measured {
                let color=match *part {"item"=>&self.settings.item_color,"user"=>&self.settings.user_color,_=>&self.settings.action_color};
                SetTextColor(memory,parse_color(color));
                let _=TextOutW(memory,left,(HEIGHT-size.cy)/2,text);
                left+=size.cx;
            }
            SelectObject(memory,old_font);
            let _=DeleteObject(HGDIOBJ(font.0));
            for pixel in pixels.chunks_exact_mut(4){if pixel[0]!=0||pixel[1]!=0||pixel[2]!=0{pixel[3]=255}}

            let destination=POINT{x,y};let origin=POINT{x:0,y:0};let size=SIZE{cx:width,cy:HEIGHT};
            let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
            let result=UpdateLayeredWindow(hwnd,Some(screen),Some(&destination),Some(&size),Some(memory),Some(&origin),COLORREF(0),Some(&blend),ULW_ALPHA).map_err(|error|error.to_string());
            SelectObject(memory,old_bitmap);
            let _=DeleteObject(HGDIOBJ(bitmap.0));let _=DeleteDC(memory);let _=ReleaseDC(None,screen);
            result
        }
    }
}

fn parse_color(hex:&str)->COLORREF {
    let value=u32::from_str_radix(hex.trim_start_matches('#'),16).unwrap_or(0xe0eef5);
    COLORREF(((value&0xff)<<16)|(value&0xff00)|((value>>16)&0xff))
}

fn foreground_poe_window()->Option<HWND>{
    let foreground=unsafe{GetForegroundWindow()};
    let mut games=Vec::<HWND>::new();
    unsafe{let _=EnumWindows(Some(collect_poe_windows),LPARAM((&mut games as *mut Vec<HWND>) as isize));}
    games.into_iter().find(|window|*window==foreground)
}

unsafe extern "system" fn collect_poe_windows(hwnd:HWND,param:LPARAM)->BOOL{
    if !IsWindowVisible(hwnd).as_bool(){return true.into()}
    let length=GetWindowTextLengthW(hwnd);
    if length<=0||length>256{return true.into()}
    let mut title=vec![0u16;length as usize+1];
    let actual=GetWindowTextW(hwnd,&mut title);
    let title=String::from_utf16_lossy(&title[..actual as usize]).to_ascii_lowercase();
    if title.starts_with("path of exile"){
        let games=&mut *(param.0 as *mut Vec<HWND>);
        games.push(hwnd);
    }
    true.into()
}
