//! Small things only Windows can tell or do.

use std::{path::Path, ptr::null};

use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, MB_ICONERROR, MB_OK, MessageBoxW, SPI_GETCLIENTAREAANIMATION,
        SW_RESTORE, SetForegroundWindow, ShowWindow, SystemParametersInfoW,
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
            std::ptr::null_mut(),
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
