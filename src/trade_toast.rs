use std::time::{Duration,Instant};

use tao::{dpi::{PhysicalPosition,PhysicalSize},event_loop::EventLoopWindowTarget,platform::windows::{WindowBuilderExtWindows,WindowExtWindows},window::{Window,WindowBuilder}};
use windows::core::BOOL;
use windows::Win32::{
    Foundation::{COLORREF,HWND,LPARAM,LRESULT,RECT,WPARAM},
    Graphics::Gdi::{BeginPaint,CreatePen,CreateSolidBrush,DeleteObject,DrawTextW,EndPaint,FillRect,GetStockObject,InvalidateRect,PAINTSTRUCT,RoundRect,SelectObject,SetBkMode,SetTextColor,UpdateWindow,DEFAULT_GUI_FONT,DT_CENTER,DT_END_ELLIPSIS,DT_SINGLELINE,DT_VCENTER,HGDIOBJ,PS_SOLID,TRANSPARENT},
    UI::{Shell::{DefSubclassProc,RemoveWindowSubclass,SetWindowSubclass},WindowsAndMessaging::{EnumWindows,GetForegroundWindow,GetWindowLongPtrW,GetWindowRect,GetWindowTextLengthW,GetWindowTextW,IsWindowVisible,SetLayeredWindowAttributes,SetWindowLongPtrW,ShowWindow,GWL_EXSTYLE,LWA_COLORKEY,SW_HIDE,SW_SHOWNOACTIVATE,WM_ERASEBKGND,WM_PAINT,WS_EX_LAYERED,WS_EX_NOACTIVATE,WS_EX_TOOLWINDOW,WS_EX_TRANSPARENT}}
};

use crate::Command;

const WIDTH:i32=460;
const HEIGHT:i32=72;
const SUBCLASS_ID:usize=0x5054;
const CLEAR:COLORREF=COLORREF(0x00ff00ff);

struct ToastState {text:Vec<u16>}
pub struct TradeToast {window:Window,state:Box<ToastState>,until:Option<Instant>}

impl TradeToast {
    pub fn new(target:&EventLoopWindowTarget<Command>)->Result<Self,String>{
        let window=WindowBuilder::new().with_title("Prospero trade status").with_decorations(false)
            .with_always_on_top(true).with_skip_taskbar(true).with_visible(false)
            .with_inner_size(PhysicalSize::new(WIDTH as u32,HEIGHT as u32))
            .build(target).map_err(|error|error.to_string())?;
        let hwnd=HWND(window.hwnd() as _);
        let state=Box::new(ToastState{text:Vec::new()});
        unsafe {
            let style=GetWindowLongPtrW(hwnd,GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd,GWL_EXSTYLE,style|(WS_EX_LAYERED|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_TRANSPARENT).0 as isize);
            SetLayeredWindowAttributes(hwnd,CLEAR,255,LWA_COLORKEY).map_err(|error|error.to_string())?;
            if !SetWindowSubclass(hwnd,Some(toast_proc),SUBCLASS_ID,&*state as *const ToastState as usize).as_bool(){
                return Err("Could not attach trade toast painter".into());
            }
        }
        Ok(Self{window,state,until:None})
    }

    pub fn show(&mut self,message:&str){
        self.state.text=message.chars().take(180).collect::<String>().encode_utf16().collect();
        self.until=Some(Instant::now()+Duration::from_secs(4));
        let hwnd=HWND(self.window.hwnd() as _);
        unsafe{InvalidateRect(Some(hwnd),None,true);}
        self.tick();
    }

    pub fn active(&self)->bool{self.until.is_some()}

    pub fn tick(&mut self){
        let hwnd=HWND(self.window.hwnd() as _);
        if !self.until.is_some_and(|until|Instant::now()<until){
            self.until=None;
            unsafe{ShowWindow(hwnd,SW_HIDE);}
            return;
        }
        let Some(game)=foreground_poe_window() else {unsafe{ShowWindow(hwnd,SW_HIDE);}return};
        let mut bounds=RECT::default();
        if unsafe{GetWindowRect(game,&mut bounds)}.is_err(){return}
        let width=bounds.right-bounds.left;
        let height=bounds.bottom-bounds.top;
        if width<WIDTH||height<HEIGHT{unsafe{ShowWindow(hwnd,SW_HIDE);}return}
        let x=bounds.left+(width-WIDTH)/2;
        let y=bounds.bottom-height/5-HEIGHT/2;
        self.window.set_outer_position(PhysicalPosition::new(x,y));
        unsafe{ShowWindow(hwnd,SW_SHOWNOACTIVATE);let _=UpdateWindow(hwnd);}
    }
}

impl Drop for TradeToast {
    fn drop(&mut self){let hwnd=HWND(self.window.hwnd() as _);unsafe{let _=RemoveWindowSubclass(hwnd,Some(toast_proc),SUBCLASS_ID);}}
}

unsafe extern "system" fn toast_proc(hwnd:HWND,message:u32,wparam:WPARAM,lparam:LPARAM,_subclass:usize,reference:usize)->LRESULT{
    if message==WM_ERASEBKGND{return LRESULT(1)}
    if message==WM_PAINT{
        let state=&*(reference as *const ToastState);
        let mut paint=PAINTSTRUCT::default();
        let dc=BeginPaint(hwnd,&mut paint);
        let full=RECT{left:0,top:0,right:WIDTH,bottom:HEIGHT};
        let clear=CreateSolidBrush(CLEAR);
        FillRect(dc,&full,clear);
        let _=DeleteObject(HGDIOBJ(clear.0));

        let background=CreateSolidBrush(COLORREF(0x00231c17));
        let border=CreatePen(PS_SOLID,1,COLORREF(0x0062a7c7));
        let previous_brush=SelectObject(dc,HGDIOBJ(background.0));
        let previous_pen=SelectObject(dc,HGDIOBJ(border.0));
        RoundRect(dc,4,4,WIDTH-4,HEIGHT-4,18,18);
        SelectObject(dc,previous_brush);SelectObject(dc,previous_pen);
        let _=DeleteObject(HGDIOBJ(background.0));let _=DeleteObject(HGDIOBJ(border.0));

        let font=GetStockObject(DEFAULT_GUI_FONT);
        let previous_font=SelectObject(dc,font);
        SetBkMode(dc,TRANSPARENT);
        SetTextColor(dc,COLORREF(0x00e0eef5));
        let mut text=state.text.clone();
        let mut text_rect=RECT{left:20,top:10,right:WIDTH-20,bottom:HEIGHT-10};
        DrawTextW(dc,&mut text,&mut text_rect,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
        SelectObject(dc,previous_font);
        EndPaint(hwnd,&paint);
        return LRESULT(0)
    }
    DefSubclassProc(hwnd,message,wparam,lparam)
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
