//! Push-to-talk that works while a game has the focus.
//!
//! Windows sends a copy of the raw input to a hidden window of ours. Nothing is
//! hooked or injected, and the game still receives the key. Only the chosen key
//! is compared; everything else is dropped at once and never stored.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::{
            GetRawInputData, HRAWINPUT,
            KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyNameTextW, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
                KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, SendInput, VK_CONTROL,
                VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MBUTTON, VK_MENU, VK_RCONTROL, VK_RMENU,
                VK_RSHIFT, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2,
            },
            RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEKEYBOARD,
            RIM_TYPEMOUSE, RegisterRawInputDevices,
        },
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
            PostMessageW, RI_KEY_BREAK, RI_KEY_E0, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP,
            RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN,
            RI_MOUSE_MIDDLE_BUTTON_UP, RegisterClassW, SetTimer, WM_APP, WM_INPUT, WM_TIMER,
            WNDCLASSW,
        },
    },
};

/// A key or a mouse button that can be held to talk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Key {
    /// A Windows virtual key code, with left and right modifiers apart.
    Board(u16),
    /// Middle is 3, the side buttons are 4 and 5.
    Mouse(u8),
}

impl Key {
    /// Raw input reports both Shift keys, and so on, as the same key.
    pub fn from_board(code: u16, scan: u16, extended: bool) -> Self {
        const RIGHT_SHIFT: u16 = 0x36;
        Self::Board(match (code, extended) {
            (VK_SHIFT, _) if scan == RIGHT_SHIFT => VK_RSHIFT,
            (VK_SHIFT, _) => VK_LSHIFT,
            (VK_CONTROL, true) => VK_RCONTROL,
            (VK_CONTROL, false) => VK_LCONTROL,
            (VK_MENU, true) => VK_RMENU,
            (VK_MENU, false) => VK_LMENU,
            _ => code,
        })
    }

    /// The name printed on the key, in the language of the keyboard.
    pub fn name(self) -> String {
        let code = match self {
            Self::Mouse(n) => return format!("Mouse {n}"),
            Self::Board(code) => code,
        };
        let mut text = [0; 64];
        // SAFETY: `text` is writable for the length passed along with it.
        let len = unsafe {
            let scan = MapVirtualKeyW(code.into(), MAPVK_VK_TO_VSC_EX);
            let extended = u32::from(scan & 0xFF00 != 0);
            let place = (scan & 0xFF) << 16 | extended << 24;
            GetKeyNameTextW(place.cast_signed(), text.as_mut_ptr(), text.len() as i32)
        };
        match usize::try_from(len) {
            Ok(len) if len > 0 => String::from_utf16_lossy(&text[..len]),
            _ => format!("Key {code}"),
        }
    }

    /// Whether pressing it in a text field writes a character.
    pub fn types(self) -> bool {
        const SPACE: u16 = 0x20;
        matches!(
            self,
            Self::Board(SPACE | 0x30..=0x5A | 0x60..=0x6F | 0xBA..=0xE2)
        )
    }

    fn is_held(self) -> bool {
        let code = match self {
            Self::Board(code) => code,
            Self::Mouse(3) => VK_MBUTTON,
            Self::Mouse(4) => VK_XBUTTON1,
            Self::Mouse(_) => VK_XBUTTON2,
        };
        // SAFETY: only reads the state of a key.
        unsafe { GetAsyncKeyState(code.into()) < 0 }
    }
}

/// Follows one key and reports only when it changes.
#[derive(Default)]
pub struct Tracker {
    key: Option<Key>,
    down: bool,
}

impl Tracker {
    /// Returns `Some(false)` if the old key was still held.
    pub fn watch(&mut self, key: Option<Key>) -> Option<bool> {
        self.key = key;
        self.release()
    }

    pub fn input(&mut self, key: Key, down: bool) -> Option<bool> {
        if self.key != Some(key) || self.down == down {
            return None;
        }
        self.down = down;
        Some(down)
    }

    /// Windows does not report a key released on its secure screens, such as a
    /// permission prompt. Without this the microphone would stay open.
    pub fn check(&mut self, is_held: impl Fn(Key) -> bool) -> Option<bool> {
        let key = self.key.filter(|_| self.down)?;
        if is_held(key) { None } else { self.release() }
    }

    fn release(&mut self) -> Option<bool> {
        std::mem::take(&mut self.down).then_some(false)
    }
}

struct Listener {
    tracker: Tracker,
    on_change: Option<Box<dyn Fn(bool) + Send>>,
    /// Receives the next key pressed, for choosing one in the settings.
    choosing: Option<Box<dyn FnOnce(Key) + Send>>,
}

/// One per program, because the window procedure has no other way to find it.
static LISTENER: Mutex<Listener> = Mutex::new(Listener {
    tracker: Tracker {
        key: None,
        down: false,
    },
    on_change: None,
    choosing: None,
});

fn listener() -> MutexGuard<'static, Listener> {
    LISTENER.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Listener {
    fn report(&self, change: Option<bool>) {
        if let (Some(down), Some(f)) = (change, &self.on_change) {
            f(down);
        }
    }

    fn input(&mut self, key: Key, down: bool) {
        if down && let Some(choose) = self.choosing.take() {
            choose(key);
            return;
        }
        let change = self.tracker.input(key, down);
        self.report(change);
    }
}

pub struct Keys {
    window: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

const QUIT: u32 = WM_APP + 1;

impl Keys {
    /// `on_change` is told when the watched key goes down or up. It must not
    /// call back into `Keys`, which is locked meanwhile.
    pub fn start(on_change: impl Fn(bool) + Send + 'static) -> Self {
        listener().on_change = Some(Box::new(on_change));
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("keys".into())
            .spawn(move || listen(&tx))
            .ok();
        Self {
            window: rx.recv().unwrap_or(0),
            thread,
        }
    }

    pub fn watch(&self, key: Option<Key>) {
        let mut l = listener();
        let change = l.tracker.watch(key);
        l.report(change);
    }

    /// Hands the next key pressed to `f` instead of treating it as speech.
    pub fn choose(&self, f: impl FnOnce(Key) + Send + 'static) {
        listener().choosing = Some(Box::new(f));
    }

    pub fn stop_choosing(&self) {
        listener().choosing = None;
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        if self.window != 0 {
            // SAFETY: posting to a window that no longer exists only fails.
            unsafe { PostMessageW(self.window as HWND, QUIT, 0, 0) };
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let mut l = listener();
        l.tracker.watch(None);
        (l.on_change, l.choosing) = (None, None);
    }
}

/// Runs the hidden window until it is told to quit.
fn listen(ready: &std::sync::mpsc::Sender<isize>) {
    let class: Vec<u16> = "GameRuneKeys\0".encode_utf16().collect();
    // SAFETY: plain window creation on this thread. `class` outlives the
    // window, and all structures are fully initialised.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let mut info: WNDCLASSW = std::mem::zeroed();
        info.lpfnWndProc = Some(on_message);
        info.hInstance = module;
        info.lpszClassName = class.as_ptr();
        RegisterClassW(&info);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        );
        // Usage page 1: 6 is the keyboard, 2 the mouse.
        let devices = [6, 2].map(|usage| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: window,
        });
        RegisterRawInputDevices(devices.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32);
        SetTimer(window, 1, 200, None);
        let _ = ready.send(window as isize);
        let mut message: MSG = std::mem::zeroed();
        while !window.is_null() && GetMessageW(&mut message, window, 0, 0) > 0 {
            if message.message == QUIT {
                break;
            }
            DispatchMessageW(&message);
        }
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_INPUT => {
            if let Some((key, down)) = read(l as HRAWINPUT) {
                listener().input(key, down);
            }
        }
        WM_TIMER => {
            let mut l = listener();
            let change = l.tracker.check(Key::is_held);
            l.report(change);
        }
        _ => {}
    }
    // SAFETY: passes on exactly what Windows gave us. WM_INPUT needs this too.
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn read(handle: HRAWINPUT) -> Option<(Key, bool)> {
    // SAFETY: Windows fills at most `size` bytes of `raw`, which is large
    // enough for keyboard and mouse. The union is read only as the type that
    // the header names.
    unsafe {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let head = size_of::<RAWINPUTHEADER>() as u32;
        let got = GetRawInputData(handle, RID_INPUT, (&raw mut raw).cast(), &mut size, head);
        if got == u32::MAX || got == 0 {
            return None;
        }
        match raw.header.dwType {
            RIM_TYPEKEYBOARD => {
                let k = raw.data.keyboard;
                let flags = u32::from(k.Flags);
                // 255 marks filler that belongs to a longer sequence.
                (k.VKey != 255).then(|| {
                    let key = Key::from_board(k.VKey, k.MakeCode, flags & RI_KEY_E0 != 0);
                    (key, flags & RI_KEY_BREAK == 0)
                })
            }
            RIM_TYPEMOUSE => {
                let flags = u32::from(raw.data.mouse.Anonymous.Anonymous.usButtonFlags);
                [
                    (RI_MOUSE_MIDDLE_BUTTON_DOWN, 3, true),
                    (RI_MOUSE_MIDDLE_BUTTON_UP, 3, false),
                    (RI_MOUSE_BUTTON_4_DOWN, 4, true),
                    (RI_MOUSE_BUTTON_4_UP, 4, false),
                    (RI_MOUSE_BUTTON_5_DOWN, 5, true),
                    (RI_MOUSE_BUTTON_5_UP, 5, false),
                ]
                .into_iter()
                .find(|(flag, ..)| flags & flag != 0)
                .map(|(_, button, down)| (Key::Mouse(button), down))
            }
            _ => None,
        }
    }
}

#[doc(hidden)]
pub fn press_for_test(code: u16, down: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: 0,
                dwFlags: if down { 0 } else { KEYEVENTF_KEYUP },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one fully initialised structure of the size we state.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}
