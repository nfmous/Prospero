use windows::Win32::{
    Foundation::{GlobalFree,HANDLE,HWND},
    System::{DataExchange::{CloseClipboard,EmptyClipboard,OpenClipboard,SetClipboardData},Memory::{GlobalAlloc,GlobalLock,GlobalUnlock,GMEM_MOVEABLE}},
};

pub fn copy_text(owner:HWND,text:&str)->Result<(),String>{
    let wide:Vec<u16>=text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let memory=GlobalAlloc(GMEM_MOVEABLE,wide.len()*size_of::<u16>()).map_err(|error|format!("Could not allocate clipboard text: {error}"))?;
        let pointer=GlobalLock(memory) as *mut u16;
        if pointer.is_null(){let _=GlobalFree(Some(memory));return Err("Could not lock clipboard memory".into())}
        std::ptr::copy_nonoverlapping(wide.as_ptr(),pointer,wide.len());
        let _=GlobalUnlock(memory);
        if let Err(error)=OpenClipboard(Some(owner)){let _=GlobalFree(Some(memory));return Err(format!("Could not open clipboard: {error}"))}
        let result=EmptyClipboard().and_then(|_|SetClipboardData(13,Some(HANDLE(memory.0))).map(|_|())).map_err(|error|format!("Could not set clipboard text: {error}"));
        let _=CloseClipboard();
        if result.is_err(){let _=GlobalFree(Some(memory));}
        result
    }
}
