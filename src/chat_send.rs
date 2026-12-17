use crate::clipboard::Temporary;
use std::time::{Duration, Instant};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::HWND,
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
                KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN,
                VK_SHIFT, VK_V,
            },
            WindowsAndMessaging::{
                FindWindowW, GetForegroundWindow, IsIconic, IsWindowVisible, SetForegroundWindow,
                ShowWindowAsync, SW_RESTORE,
            },
        },
    },
};

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    }
}

fn send(keys: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(keys, size_of::<INPUT>() as i32) } as usize;
    if sent == keys.len() {
        return Ok(());
    }
    // Release any incomplete chord. Never retry a press, especially Enter.
    if sent > 0 {
        let ups: Vec<_> = keys[sent..]
            .iter()
            .filter(|input| unsafe { input.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP) })
            .copied()
            .collect();
        if !ups.is_empty() {
            unsafe {
                SendInput(&ups, size_of::<INPUT>() as i32);
            }
        }
    }
    Err("Windows blocked chat input. Check the game's permission level.".into())
}

fn held(trigger: Option<u16>) -> bool {
    [
        VK_SHIFT, VK_MENU, VK_CONTROL, VK_LWIN, VK_RWIN, VK_RETURN, VK_V,
    ]
    .into_iter()
    .chain(trigger.map(VIRTUAL_KEY))
    .any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) < 0 })
}

#[derive(PartialEq, Eq)]
enum Step {
    Focus,
    Release,
    Paste,
    Submit,
    Restore,
}

// Driven by Tao deadlines on the owning window's thread. Idle macros need no timers or hooks.
pub struct Pending {
    window: HWND,
    row: usize,
    title: PCWSTR,
    trigger: Option<u16>,
    message: String,
    clipboard: Option<Temporary>,
    step: Step,
    deadline: Instant,
    pub due: Instant,
    error: Option<String>,
}

impl Pending {
    pub fn start(
        game: &str,
        message: &str,
        trigger: Option<u16>,
        row: usize,
    ) -> Result<Self, String> {
        let (title, name) = match game {
            "poe1" => (w!("Path of Exile"), "PoE1"),
            "poe2" => (w!("Path of Exile 2"), "PoE2"),
            _ => return Err("Select PoE1 or PoE2.".into()),
        };
        let window = unsafe { FindWindowW(w!("POEWindowClass"), title) }.map_err(|_| {
            format!("Could not find {name}. Check the game selected in the title bar.")
        })?;
        unsafe {
            if !IsWindowVisible(window).as_bool() {
                return Err(format!("{name} is hidden."));
            }
            if IsIconic(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_RESTORE);
            }
            if GetForegroundWindow() != window {
                let _ = SetForegroundWindow(window);
            }
        }
        let now = Instant::now();
        Ok(Self {
            window,
            row,
            title,
            trigger,
            message: message.into(),
            clipboard: None,
            step: Step::Focus,
            deadline: now + Duration::from_millis(900),
            due: now,
            error: None,
        })
    }

    fn focused(&self) -> bool {
        unsafe {
            GetForegroundWindow() == self.window
                && !IsIconic(self.window).as_bool()
                && FindWindowW(w!("POEWindowClass"), self.title).ok() == Some(self.window)
        }
    }

    fn verify(&self) -> Result<(), String> {
        if !self.focused() {
            return Err("Chat stopped because the game lost focus.".into());
        }
        if held(self.trigger) {
            return Err("Chat stopped because the keyboard is busy.".into());
        }
        if !self.clipboard.as_ref().is_some_and(Temporary::current) {
            return Err("Chat stopped because the clipboard changed.".into());
        }
        Ok(())
    }

    fn advance(&mut self, owner: HWND, on_submit: impl FnOnce(usize)) -> Result<(), String> {
        let now = Instant::now();
        self.due = now + Duration::from_millis(20);
        match self.step {
            Step::Focus => {
                if self.focused() {
                    self.step = Step::Release;
                    self.deadline = now + Duration::from_secs(5);
                } else if now >= self.deadline {
                    return Err("Could not focus the selected game.".into());
                }
            }
            Step::Release => {
                if !self.focused() {
                    return Err("The game lost focus.".into());
                }
                if held(self.trigger) {
                    if now >= self.deadline {
                        return Err("Release the shortcut keys to send chat.".into());
                    }
                    return Ok(());
                }
                self.clipboard = Temporary::begin(owner, &self.message)?;
                if self.clipboard.is_none() {
                    if now >= self.deadline {
                        return Err("The clipboard is busy.".into());
                    }
                    return Ok(());
                }
                self.verify()?;
                send(&[key(VK_RETURN, false), key(VK_RETURN, true)])?;
                self.step = Step::Paste;
                self.due = Instant::now() + Duration::from_millis(65);
            }
            Step::Paste => {
                self.verify()?;
                send(&[
                    key(VK_CONTROL, false),
                    key(VK_V, false),
                    key(VK_V, true),
                    key(VK_CONTROL, true),
                ])?;
                self.step = Step::Submit;
                self.due = Instant::now() + Duration::from_millis(90);
            }
            Step::Submit => {
                self.verify()?;
                send(&[key(VK_RETURN, false), key(VK_RETURN, true)])?;
                self.finish(None);
                on_submit(self.row);
            }
            Step::Restore => unreachable!(),
        }
        Ok(())
    }

    pub fn cancel(&mut self) {
        if self.step != Step::Restore {
            self.finish(None)
        }
    }

    fn finish(&mut self, error: Option<String>) {
        self.error = error;
        self.step = Step::Restore;
        self.due = Instant::now() + Duration::from_millis(65);
        self.deadline = self.due + Duration::from_secs(2);
    }

    pub fn tick(
        &mut self,
        owner: HWND,
        on_submit: impl FnOnce(usize),
    ) -> Option<Result<(), String>> {
        if Instant::now() < self.due {
            return None;
        }
        if self.step != Step::Restore {
            if let Err(error) = self.advance(owner, on_submit) {
                self.finish(Some(error))
            }
            return None;
        }
        if let Some(clipboard) = &mut self.clipboard {
            if let Err(e) = clipboard.restore() {
                if !clipboard.can_retry() || Instant::now() >= self.deadline {
                    return Some(Err(format!("Could not restore clipboard. {e}")));
                }
                self.due = Instant::now() + Duration::from_millis(25);
                return None;
            }
        }
        Some(self.error.take().map_or(Ok(()), Err))
    }
}
