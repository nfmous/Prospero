use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{
            GetLastError, GlobalFree, SetLastError, ERROR_SUCCESS, HANDLE, HGLOBAL, HWND,
        },
        Graphics::Gdi::{CopyEnhMetaFileW, DeleteEnhMetaFile, DeleteObject, HENHMETAFILE, HGDIOBJ},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
                GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{
                OleDuplicateData, CF_BITMAP, CF_DIB, CF_DIBV5, CF_ENHMETAFILE, CF_METAFILEPICT,
                CF_PALETTE, CF_UNICODETEXT, CLIPBOARD_FORMAT,
            },
        },
    },
};

struct Open;
impl Open {
    fn new(owner: HWND) -> Result<Self, String> {
        unsafe { OpenClipboard(Some(owner)) }
            .map_err(|error| format!("Could not open clipboard: {error}"))?;
        Ok(Self)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

// Own a handle until SetClipboardData transfers it to Windows.
struct Data {
    format: CLIPBOARD_FORMAT,
    handle: HANDLE,
}
impl Drop for Data {
    fn drop(&mut self) {
        unsafe {
            match self.format {
                CF_BITMAP | CF_PALETTE => {
                    let _ = DeleteObject(HGDIOBJ(self.handle.0));
                }
                CF_ENHMETAFILE => {
                    let _ = DeleteEnhMetaFile(Some(HENHMETAFILE(self.handle.0)));
                }
                _ => {
                    let _ = GlobalFree(Some(HGLOBAL(self.handle.0)));
                }
            }
        }
    }
}

impl Data {
    fn text(text: &str) -> Result<Self, String> {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * size_of::<u16>())
                .map_err(|error| format!("Could not allocate clipboard text: {error}"))?;
            let data = Self {
                format: CF_UNICODETEXT,
                handle: HANDLE(memory.0),
            };
            let pointer = GlobalLock(memory) as *mut u16;
            if pointer.is_null() {
                return Err("Could not lock clipboard memory".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), pointer, wide.len());
            let _ = GlobalUnlock(memory);
            Ok(data)
        }
    }

    fn put(self, _: &Open) -> Result<(), String> {
        unsafe { SetClipboardData(self.format.0 as u32, Some(self.handle)) }
            .map_err(|e| format!("Could not set clipboard data: {e}"))?;
        std::mem::forget(self);
        Ok(())
    }

    fn snapshot(_: &Open) -> Result<Vec<Self>, String> {
        let mut formats = vec![];
        let mut format = 0;
        unsafe {
            loop {
                SetLastError(ERROR_SUCCESS);
                format = EnumClipboardFormats(format);
                if format == 0 {
                    if GetLastError() != ERROR_SUCCESS {
                        return Err("Could not read clipboard formats.".into());
                    }
                    break;
                }
                formats.push(CLIPBOARD_FORMAT(format as u16));
            }
            let mut saved = Vec::new();
            for &kind in &formats {
                // Windows synthesizes these from their device-independent counterparts.
                if kind == CF_BITMAP && (formats.contains(&CF_DIB) || formats.contains(&CF_DIBV5))
                    || kind == CF_METAFILEPICT && formats.contains(&CF_ENHMETAFILE)
                {
                    continue;
                }
                // Owner-display, private GDI and legacy metafile handles cannot be copied as bytes.
                if kind == CF_METAFILEPICT || (0x80..0x400).contains(&kind.0) {
                    return Err("Cannot safely preserve this clipboard format.".into());
                }
                let source =
                    GetClipboardData(kind.0 as u32).map_err(|_| "Could not read the clipboard.")?;
                let copy = if kind == CF_ENHMETAFILE {
                    HANDLE(CopyEnhMetaFileW(HENHMETAFILE(source.0), PCWSTR::null()).0)
                } else {
                    OleDuplicateData(source, kind, GMEM_MOVEABLE)
                };
                if copy.is_invalid() {
                    return Err("Could not preserve the clipboard.".into());
                }
                saved.push(Self {
                    format: kind,
                    handle: copy,
                });
            }
            Ok(saved)
        }
    }
}

fn clear(_: &Open) -> Result<(), String> {
    unsafe { EmptyClipboard() }.map_err(|e| format!("Could not clear clipboard: {e}"))
}

pub fn copy_text(owner: HWND, text: &str) -> Result<(), String> {
    let text = Data::text(text)?;
    let open = Open::new(owner)?;
    clear(&open)?;
    text.put(&open)
}

pub struct Temporary {
    owner: HWND,
    sequence: u32,
    saved: Option<Vec<Data>>,
}

impl Temporary {
    pub fn begin(owner: HWND, text: &str) -> Result<Option<Self>, String> {
        let Ok(open) = Open::new(owner) else {
            return Ok(None);
        };
        let text = Data::text(text)?;
        let saved = Data::snapshot(&open)?;
        clear(&open)?;
        if let Err(e) = text.put(&open) {
            Self::replace(&open, saved)?;
            return Err(e);
        }
        drop(open);
        let sequence = unsafe { GetClipboardSequenceNumber() };
        Ok(Some(Self {
            owner,
            sequence,
            saved: Some(saved),
        }))
    }

    pub fn current(&self) -> bool {
        unsafe {
            GetClipboardSequenceNumber() == self.sequence
                && GetClipboardOwner().ok() == Some(self.owner)
        }
    }

    pub fn can_retry(&self) -> bool {
        self.saved.is_some()
    }

    fn replace(open: &Open, saved: Vec<Data>) -> Result<(), String> {
        let mut result = Ok(());
        for item in saved {
            if let Err(e) = item.put(open) {
                result = Err(e)
            }
        }
        result
    }

    pub fn restore(&mut self) -> Result<(), String> {
        if self.saved.is_none() {
            return Ok(());
        }
        let open = Open::new(self.owner)?;
        // Never overwrite a newer copy made by the user or another application.
        if !self.current() {
            self.saved = None;
            return Ok(());
        }
        clear(&open)?;
        Self::replace(&open, self.saved.take().unwrap())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}
