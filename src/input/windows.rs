use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetActiveWindow, MapVirtualKeyW, MAPVK_VK_TO_VSC_EX},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP, WM_NCDESTROY, WM_SYSKEYDOWN, WM_SYSKEYUP},
    },
};

static DEACTIVATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn foreground() -> bool {
    unsafe {
        let own = GetActiveWindow();
        !own.is_null() && own == windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow()
    }
}
pub fn take_deactivation() -> bool {
    DEACTIVATED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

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
    if msg == windows_sys::Win32::UI::WindowsAndMessaging::WM_ACTIVATEAPP && key == 0 {
        windows_sys::Win32::UI::WindowsAndMessaging::ClipCursor(std::ptr::null());
        DEACTIVATED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(key_message), id);
    }
    DefSubclassProc(hwnd, msg, key, flags)
}

pub fn window_mode(borderless: bool, fullscreen: bool) {
    use std::{cell::Cell, ptr};
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    thread_local! {
        static WINDOW:Cell<Option<(i32,RECT)>>=const{Cell::new(None)};
        static EXCLUSIVE:Cell<Option<[u16;32]>>=const{Cell::new(None)};
    }
    unsafe {
        let hwnd = GetActiveWindow();
        if hwnd.is_null() {
            return;
        }
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of_val(&info) as u32;
        if GetMonitorInfoW(
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            &mut info.monitorInfo,
        ) == 0
        {
            return;
        }
        let device = info.szDevice;
        EXCLUSIVE.with(|active| {
            if active.get() != Some(device) || !fullscreen {
                if let Some(prev) = active.take() {
                    ChangeDisplaySettingsExW(
                        prev.as_ptr(),
                        ptr::null(),
                        ptr::null_mut(),
                        0,
                        ptr::null(),
                    );
                }
            }
            if fullscreen && active.get().is_none() {
                let mut mode: DEVMODEW = std::mem::zeroed();
                mode.dmSize = std::mem::size_of_val(&mode) as u16;
                if EnumDisplaySettingsW(device.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
                    && ChangeDisplaySettingsExW(
                        device.as_ptr(),
                        &mode,
                        ptr::null_mut(),
                        CDS_FULLSCREEN,
                        ptr::null(),
                    ) == DISP_CHANGE_SUCCESSFUL
                {
                    active.set(Some(device));
                }
            }
        });
        WINDOW.with(|saved| {
            let (style, r) = if borderless || fullscreen {
                let style = GetWindowLongW(hwnd, GWL_STYLE);
                if saved.get().is_none() {
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut r);
                    saved.set(Some((style, r)));
                }
                (
                    (style as u32 & !WS_OVERLAPPEDWINDOW | WS_POPUP) as i32,
                    info.monitorInfo.rcMonitor,
                )
            } else if let Some(pair) = saved.take() {
                pair
            } else {
                return;
            };
            SetWindowLongW(hwnd, GWL_STYLE, style);
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOZORDER,
            );
        });
    }
}
