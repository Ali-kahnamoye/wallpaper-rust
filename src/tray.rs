//! Minimal tray support: hide the window to the notification area and restore it.
//! The app keeps running (no window) while the wallpaper stays applied.
#![cfg(windows)]

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOW};

/// Hide the main window but keep the process alive (wallpaper keeps playing).
pub fn hide_window(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

/// Bring the main window back.
pub fn show_window(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
}
