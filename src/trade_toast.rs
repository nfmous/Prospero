use std::{ffi::c_void,time::{Duration,Instant}};

use tao::{dpi::PhysicalSize,event_loop::EventLoopWindowTarget,platform::windows::{WindowBuilderExtWindows,WindowExtWindows},window::{Window,WindowBuilder}};
use windows::core::BOOL;
use windows::Win32::{
    Foundation::{COLORREF,HWND,LPARAM,POINT,RECT,SIZE},
    Graphics::Gdi::{CreateCompatibleDC,CreateDIBSection,CreatePen,CreateSolidBrush,DeleteDC,DeleteObject,DrawTextW,GetDC,GetStockObject,ReleaseDC,RoundRect,SelectObject,SetBkMode,SetTextColor,AC_SRC_ALPHA,AC_SRC_OVER,BI_RGB,BITMAPINFO,BITMAPINFOHEADER,BLENDFUNCTION,DEFAULT_GUI_FONT,DIB_RGB_COLORS,DT_CENTER,DT_END_ELLIPSIS,DT_SINGLELINE,DT_VCENTER,HGDIOBJ,PS_SOLID,TRANSPARENT},
    UI::WindowsAndMessaging::{EnumWindows,GetForegroundWindow,GetWindowLongPtrW,GetWindowRect,GetWindowTextLengthW,GetWindowTextW,IsWindowVisible,SetWindowLongPtrW,ShowWindow,UpdateLayeredWindow,GWL_EXSTYLE,SW_HIDE,SW_SHOWNOACTIVATE,ULW_ALPHA,WS_EX_LAYERED,WS_EX_NOACTIVATE,WS_EX_TOOLWINDOW,WS_EX_TRANSPARENT}
};

use crate::Command;

const WIDTH:i32=460;
const HEIGHT:i32=72;

pub struct TradeToast {window:Window,text:String,until:Option<Instant>,last_position:Option<(i32,i32)>}

impl TradeToast {
    pub fn new(target:&EventLoopWindowTarget<Command>)->Result<Self,String>{
        let window=WindowBuilder::new().with_title("Prospero trade status").with_decorations(false)
            .with_always_on_top(true).with_skip_taskbar(true).with_visible(false)
            .with_inner_size(PhysicalSize::new(WIDTH as u32,HEIGHT as u32))
            .build(target).map_err(|error|error.to_string())?;
        let hwnd=HWND(window.hwnd() as _);
        unsafe {
            let style=GetWindowLongPtrW(hwnd,GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd,GWL_EXSTYLE,style|(WS_EX_LAYERED|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_TRANSPARENT).0 as isize);
        }
        Ok(Self{window,text:String::new(),until:None,last_position:None})
    }

    pub fn show(&mut self,message:&str){
        self.text=message.chars().take(180).collect();
        self.until=Some(Instant::now()+Duration::from_secs(4));
        self.last_position=None;
        self.tick();
    }

    pub fn active(&self)->bool{self.until.is_some()}


    pub fn tick(&mut self){
        let hwnd=HWND(self.window.hwnd() as _);
        if !self.until.is_some_and(|until|Instant::now()<until){
            self.until=None;self.last_position=None;
            unsafe{ShowWindow(hwnd,SW_HIDE);}
            return;
        }
        let Some(game)=foreground_poe_window() else {self.last_position=None;unsafe{ShowWindow(hwnd,SW_HIDE);}return};
        let mut bounds=RECT::default();
        if unsafe{GetWindowRect(game,&mut bounds)}.is_err(){return}
        let width=bounds.right-bounds.left;
        let height=bounds.bottom-bounds.top;
        if width<WIDTH||height<HEIGHT{self.last_position=None;unsafe{ShowWindow(hwnd,SW_HIDE);}return}
        let x=bounds.left+(width-WIDTH)/2;
        let y=bounds.bottom-height/5-HEIGHT/2;
        if self.last_position!=Some((x,y)){
            if let Err(error)=self.draw_at(x,y){eprintln!("Could not draw trade toast: {error}");return}
            self.last_position=Some((x,y));
        }
        unsafe{ShowWindow(hwnd,SW_SHOWNOACTIVATE);}
    }

    fn draw_at(&self,x:i32,y:i32)->Result<(),String>{
        let hwnd=HWND(self.window.hwnd() as _);
        unsafe {
            let screen=GetDC(None);
            let memory=CreateCompatibleDC(Some(screen));
            let mut info=BITMAPINFO::default();
            info.bmiHeader=BITMAPINFOHEADER{biSize:std::mem::size_of::<BITMAPINFOHEADER>() as u32,biWidth:WIDTH,biHeight:-HEIGHT,biPlanes:1,biBitCount:32,biCompression:BI_RGB.0,..Default::default()};
            let mut bits: *mut c_void=std::ptr::null_mut();
            let bitmap=match CreateDIBSection(Some(screen),&info,DIB_RGB_COLORS,&mut bits,None,0){
                Ok(bitmap)=>bitmap,
                Err(error)=>{let _=DeleteDC(memory);let _=ReleaseDC(None,screen);return Err(error.to_string())}
            };
            let old_bitmap=SelectObject(memory,HGDIOBJ(bitmap.0));
            let pixels=std::slice::from_raw_parts_mut(bits as *mut u8,(WIDTH*HEIGHT*4) as usize);
            pixels.fill(0);

            let background=CreateSolidBrush(COLORREF(0x00231c17));
            let border=CreatePen(PS_SOLID,1,COLORREF(0x0062a7c7));
            let old_brush=SelectObject(memory,HGDIOBJ(background.0));
            let old_pen=SelectObject(memory,HGDIOBJ(border.0));
            RoundRect(memory,4,4,WIDTH-4,HEIGHT-4,18,18);
            SelectObject(memory,old_brush);SelectObject(memory,old_pen);
            let _=DeleteObject(HGDIOBJ(background.0));let _=DeleteObject(HGDIOBJ(border.0));

            let font=GetStockObject(DEFAULT_GUI_FONT);
            let old_font=SelectObject(memory,font);
            SetBkMode(memory,TRANSPARENT);
            SetTextColor(memory,COLORREF(0x00e0eef5));
            let mut text:Vec<u16>=self.text.encode_utf16().collect();
            let mut text_rect=RECT{left:20,top:10,right:WIDTH-20,bottom:HEIGHT-10};
            DrawTextW(memory,&mut text,&mut text_rect,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
            SelectObject(memory,old_font);
            for pixel in pixels.chunks_exact_mut(4){if pixel[0]!=0||pixel[1]!=0||pixel[2]!=0{pixel[3]=255}}

            let destination=POINT{x,y};let origin=POINT{x:0,y:0};let size=SIZE{cx:WIDTH,cy:HEIGHT};
            let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
            let result=UpdateLayeredWindow(hwnd,Some(screen),Some(&destination),Some(&size),Some(memory),Some(&origin),COLORREF(0),Some(&blend),ULW_ALPHA).map_err(|error|error.to_string());
            SelectObject(memory,old_bitmap);
            let _=DeleteObject(HGDIOBJ(bitmap.0));let _=DeleteDC(memory);let _=ReleaseDC(None,screen);
            result
        }
    }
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
