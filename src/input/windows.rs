use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetActiveWindow, MapVirtualKeyW, MAPVK_VK_TO_VSC_EX},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP, WM_NCDESTROY, WM_SYSKEYDOWN, WM_SYSKEYUP},
    },
};

/// Miniquad reads physical scan codes on Windows. On-screen and remote keyboards
/// can send just a virtual key, so fill the missing scan code on our own window.
pub fn attach_to_game_window() -> bool {
    // GetActiveWindow only returns an active window belonging to this calling thread.
    unsafe {
        let hwnd = GetActiveWindow();
        !hwnd.is_null() && SetWindowSubclass(hwnd, Some(key_message), 1, 0) != 0
    }
}

unsafe extern "system" fn key_message(
    hwnd: HWND,
    msg: u32,
    key: WPARAM,
    mut flags: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if matches!(msg, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP) && flags & 0xff0000 == 0 {
        let scan = MapVirtualKeyW(key as u32, MAPVK_VK_TO_VSC_EX);
        flags |= ((scan as LPARAM) & 0xff) << 16;
        if scan >> 8 == 0xe0 {
            flags |= 1 << 24;
        }
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(key_message), id);
    }
    DefSubclassProc(hwnd, msg, key, flags)
}
