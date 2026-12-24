//! Small things only Windows can tell or do.

use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    },
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        Threading::CreateMutexW,
    },
    UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
    },
    UI::WindowsAndMessaging::{
        FindWindowW, GetForegroundWindow, IsIconic, MB_ICONERROR, MB_OK, MessageBoxW,
        SPI_GETCLIENTAREAANIMATION, SW_RESTORE, SetForegroundWindow, ShowWindow,
        SystemParametersInfoW,
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The user has turned animations off in Windows.
pub fn wants_stillness() -> bool {
    let mut animated: i32 = 1;
    // SAFETY: this parameter writes one BOOL to the pointer.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animated).cast(), 0)
    };
    ok != 0 && animated == 0
}

/// Says why there is no window, since there is also no console.
pub fn complain(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both texts end with a zero and outlive the call.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Held for as long as this copy of the program runs.
pub struct OnlyOne(#[allow(dead_code)] HANDLE);

/// `None` if GameRune already runs with this data folder. Two copies would
/// share one identity and throw each other out.
pub fn only_one(data: &Path) -> Option<OnlyOne> {
    let folder = data.to_string_lossy().to_lowercase();
    // Backslashes are not allowed in the name.
    let name = wide(&format!("GameRune {}", folder.replace('\\', "/")));
    // SAFETY: the name ends with a zero and outlives the call.
    unsafe {
        let handle = CreateMutexW(null(), 0, name.as_ptr());
        (GetLastError() != ERROR_ALREADY_EXISTS).then_some(OnlyOne(handle))
    }
}

/// Brings the window of the copy that already runs to the front.
pub fn show_running(title: &str) {
    let title = wide(title);
    // SAFETY: the title ends with a zero; a missing window is null, which the
    // calls after it are never given.
    unsafe {
        let window = FindWindowW(null(), title.as_ptr());
        if !window.is_null() {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
    }
}

/// Rounds the corners of a window that draws its own title bar, and gives its
/// thin edge the colour of the app. Windows 10 ignores both.
pub fn dress(window: isize, edge: [u8; 3]) {
    let round = DWMWCP_ROUND;
    let edge = u32::from_le_bytes([edge[0], edge[1], edge[2], 0]);
    let window = window as HANDLE;
    // SAFETY: both values are four bytes long, as the calls say.
    unsafe {
        let corners = DWMWA_WINDOW_CORNER_PREFERENCE as u32;
        DwmSetWindowAttribute(window, corners, (&raw const round).cast(), 4);
        let border = DWMWA_BORDER_COLOR as u32;
        DwmSetWindowAttribute(window, border, (&raw const edge).cast(), 4);
    }
}

/// The window in front, which a file dialog then belongs to.
pub fn front_window() -> isize {
    // SAFETY: takes no arguments.
    unsafe { GetForegroundWindow() as isize }
}

/// Asks for a picture file. Waits for the answer, so not for the window's own
/// thread.
pub fn choose_picture(owner: isize, name: &str) -> Option<PathBuf> {
    let kinds = "*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp";
    let filter = wide(&format!("{name}\0{kinds}\0"));
    let mut path = vec![0_u16; 4096];
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as HANDLE,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: the buffers outlive the call, and the filter ends with two zeros.
    let chosen = unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let chosen = GetOpenFileNameW(&raw mut ask) != 0;
        if com {
            CoUninitialize();
        }
        chosen
    };
    let end = path.iter().position(|c| *c == 0)?;
    chosen.then(|| PathBuf::from(String::from_utf16_lossy(&path[..end])))
}
