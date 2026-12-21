//! Runtime check of the Windows desktop integrations. Reversible: every
//! change is restored before exit.
fn main() {
    let mut results: Vec<(String, bool, String)> = Vec::new();

    // 1. Autostart registry write + read-back + removal
    let before = wallpaper_rust::winplat::is_autostart();
    let set_ok = wallpaper_rust::winplat::set_autostart(true);
    let during = wallpaper_rust::winplat::is_autostart();
    let unset_ok = wallpaper_rust::winplat::set_autostart(false);
    let after = wallpaper_rust::winplat::is_autostart();
    results.push((
        "autostart HKCU Run".into(),
        set_ok && during && unset_ok && !after,
        format!("before={before} set={set_ok} during={during} unset={unset_ok} after={after}"),
    ));

    // 2. Taskbar transparency (verify layered style appears, then restore)
    let ok = wallpaper_rust::winplat::set_taskbar_transparency(true);
    std::thread::sleep(std::time::Duration::from_millis(150));
    let layered_on = taskbar_layered().unwrap_or(false);
    let restore = wallpaper_rust::winplat::set_taskbar_transparency(false);
    std::thread::sleep(std::time::Duration::from_millis(150));
    let layered_off = taskbar_layered().unwrap_or(true);
    results.push((
        "taskbar transparency".into(),
        ok && layered_on && restore && !layered_off,
        format!("set={ok} layered_on={layered_on} restore={restore} layered_off={layered_off}"),
    ));

    // 3. WorkerW desktop window discovery
    let worker = wallpaper_rust::winplat::desktop_workerw();
    results.push((
        "desktop WorkerW".into(),
        !worker.is_null(),
        format!("hwnd={worker:?}"),
    ));

    let mut failed = 0;
    for (name, ok, detail) in &results {
        println!("[{}] {name} {detail}", if *ok { "PASS" } else { "FAIL" });
        if !ok {
            failed += 1;
        }
    }
    println!("\n{} checks, {failed} failed", results.len());
    std::process::exit(if failed == 0 { 0 } else { 1 });
}

#[cfg(windows)]
fn taskbar_layered() -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED,
    };
    let name: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(name.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return None;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        Some(ex & (WS_EX_LAYERED as isize) != 0)
    }
}

#[cfg(not(windows))]
fn taskbar_layered() -> Option<bool> {
    None
}
