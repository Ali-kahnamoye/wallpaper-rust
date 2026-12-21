//! Native Windows integration: desktop parenting, taskbar transparency,
//! title-bar tinting and autostart. Everything here is HKCU-only (no admin).
#![cfg(windows)]

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows_sys::Win32::UI::Shell::{
    SHAppBarMessage, ABM_GETTASKBARPOS, APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The Progman/WorkerW window that sits behind desktop icons.
pub fn desktop_workerw() -> HWND {
    unsafe {
        // Ask Progman to spawn the wallpaper WorkerW behind the icons.
        let progman = FindWindowW(wide("Progman").as_ptr(), std::ptr::null());
        if !progman.is_null() {
            const MSG: u32 = 0x052C;
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW(
                progman,
                MSG,
                0,
                0,
                windows_sys::Win32::UI::WindowsAndMessaging::SMTO_NORMAL,
                1000,
                std::ptr::null_mut(),
            );
        }
        // Find the WorkerW that sits below the icons (its sibling holds SHELLDLL_DefView).
        let mut ctx = EnumCtx { defview_owner: std::ptr::null_mut() };
        windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows(
            Some(enum_proc_ctx),
            &mut ctx as *mut _ as isize,
        );
        if ctx.defview_owner.is_null() {
            return progman;
        }
        // The wallpaper WorkerW is the next WorkerW sibling after the defview owner.
        let next = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW(
            std::ptr::null_mut(),
            ctx.defview_owner,
            wide("WorkerW").as_ptr(),
            std::ptr::null(),
        );
        if !next.is_null() { next } else { ctx.defview_owner }
    }
}

struct EnumCtx {
    defview_owner: HWND,
}


unsafe extern "system" fn enum_proc_ctx(hwnd: HWND, lparam: isize) -> i32 {
    let ctx = &mut *(lparam as *mut EnumCtx);
    // if this window has a SHELLDLL_DefView child, its sibling WorkerW holds the wallpaper
    let defview = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW(
        hwnd,
        std::ptr::null_mut(),
        wide("SHELLDLL_DefView").as_ptr(),
        std::ptr::null(),
    );
    if !defview.is_null() {
        ctx.defview_owner = hwnd;
    }
    1
}

/// Reparent an HWND to the desktop wallpaper layer.
pub fn set_as_desktop_child(hwnd: HWND) {
    unsafe {
        let worker = desktop_workerw();
        if worker.is_null() {
            return;
        }
        windows_sys::Win32::UI::WindowsAndMessaging::SetParent(hwnd, worker);
        // fill the screen
        let mut rect: RECT = std::mem::zeroed();
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(worker, &mut rect);
        SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOACTIVATE,
        );
    }
}

/// Make the Windows taskbar translucent by applying a layered alpha.
/// Uses AppBar API to find the taskbar, then tweaks its extended style.
pub fn set_taskbar_transparency(enabled: bool) -> bool {
    unsafe {
        let taskbar = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
        if taskbar.is_null() {
            return false;
        }
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED,
        };
        let ex = GetWindowLongPtrW(taskbar, GWL_EXSTYLE);
        if enabled {
            SetWindowLongPtrW(taskbar, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            // set the alpha through SetLayeredWindowAttributes
            use windows_sys::Win32::UI::WindowsAndMessaging::SetLayeredWindowAttributes;
            // 0xC8 = 200/255 alpha => translucent
            SetLayeredWindowAttributes(taskbar, 0, 200, 0x2 /* LWA_ALPHA */);
            true
        } else {
            SetWindowLongPtrW(taskbar, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
            true
        }
    }
}

/// Taller taskbar? (optional, matches "ماکزیمم فضا")
pub fn taskbar_height() -> Option<i32> {
    unsafe {
        let mut abd: APPBARDATA = std::mem::zeroed();
        abd.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
        if SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) == 0 {
            return None;
        }
        Some(abd.rc.bottom - abd.rc.top)
    }
}

/// Tint the title bar to the given colour using DWM attributes.
pub fn set_titlebar_color(hwnd: HWND, rgb: [u8; 3]) {
    unsafe {
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        };
        // COLORREF is 0x00BBGGRR
        let color = (rgb[2] as u32) << 16 | (rgb[1] as u32) << 8 | rgb[0] as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            &color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        // choose readable text (dark on light, light on dark)
        let lum = 0.2126 * rgb[0] as f32 + 0.7152 * rgb[1] as f32 + 0.0722 * rgb[2] as f32;
        let text: u32 = if lum > 140.0 { 0x0010_1010 } else { 0x00FF_FFFF };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR as u32,
            &text as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub fn set_rounded_corners(hwnd: HWND) {
    unsafe {
        let pref: u32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

// ---------------- Autostart (HKCU Run) ----------------

fn run_key(access: u32) -> Option<HKEY> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let sub = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, access, &mut key);
        if rc == 0 {
            Some(key)
        } else {
            None
        }
    }
}

pub fn set_autostart(enabled: bool) -> bool {
    unsafe {
        let Some(key) = run_key(KEY_READ | KEY_WRITE) else {
            return false;
        };
        let name = wide("WallpaperRust");
        if enabled {
            let exe = std::env::current_exe().unwrap_or_default();
            let value = format!("\"{}\" --minimized", exe.display());
            let data = wide(&value);
            let bytes = std::slice::from_raw_parts(
                data.as_ptr() as *const u8,
                data.len() * 2,
            );
            let rc = RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
            RegCloseKey(key);
            rc == 0
        } else {
            let rc = RegDeleteValueW(key, name.as_ptr());
            RegCloseKey(key);
            rc == 0 || rc == 2 // 2 = value not found, already off
        }
    }
}

pub fn is_autostart() -> bool {
    unsafe {
        let Some(key) = run_key(KEY_READ) else {
            return false;
        };
        let name = wide("WallpaperRust");
        let mut size: u32 = 0;
        let rc = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(key);
        rc == 0
    }
}
