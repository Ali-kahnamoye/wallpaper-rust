#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use eframe::NativeOptions;
use wallpaper_rust::settings::Settings;
use wallpaper_rust::ui::App;

fn main() {
    // --selftest: run headless checks and exit (works in the release GUI build too,
    // where there is no console: results go to selftest.log next to the exe).
    if std::env::args().any(|a| a == "--selftest") {
        let code = selftest();
        std::process::exit(code);
    }

    let minimized = std::env::args().any(|a| a == "--minimized");
    let wallpaper_mode = std::env::args().any(|a| a == "--wallpaper");

    let mut app = App::new();
    if minimized || app.settings.start_minimized {
        // start hidden in the background: egui cannot launch invisible, so start
        // minimized by the OS right after the first frame.
    }
    if wallpaper_mode {
        app.settings.fullscreen = true;
    }

    let options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([720.0, 480.0])
            .with_title("Wallpaper Rust")
            .with_transparent(app.settings.fullscreen),
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Wallpaper Rust",
        options,
        Box::new(move |cc| Ok(Box::new(WallpaperApp::new(cc, app, minimized, wallpaper_mode)))),
    );
}

struct WallpaperApp {
    app: App,
    minimized: bool,
    wallpaper_mode: bool,
    started: std::time::Instant,
    hwnd: Option<isize>,
}

impl WallpaperApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        app: App,
        minimized: bool,
        wallpaper_mode: bool,
    ) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = egui::Color32::from_rgb(16, 17, 20);
        style.visuals.window_fill = egui::Color32::from_rgb(20, 22, 26);
        cc.egui_ctx.set_style(style);
        Self {
            app,
            minimized,
            wallpaper_mode,
            started: std::time::Instant::now(),
            hwnd: None,
        }
    }
}

impl eframe::App for WallpaperApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Grab the native window handle once.
        if self.hwnd.is_none() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = frame.window_handle() {
                if let RawWindowHandle::Win32(h) = handle.as_raw() {
                    self.hwnd = Some(h.hwnd.get());
                }
            }
        }

        // Apply desktop integrations once things are ready.
        if let Some(hwnd) = self.hwnd {
            let hwnd = hwnd as *mut core::ffi::c_void;
            #[cfg(windows)]
            {
                if self.app.settings.taskbar_transparent {
                    wallpaper_rust::winplat::set_taskbar_transparency(true);
                }
                if self.wallpaper_mode {
                    wallpaper_rust::winplat::set_as_desktop_child(hwnd);
                }
                if self.app.settings.auto_theme {
                    if let Some(c) = self.app.dominant_color {
                        wallpaper_rust::winplat::set_titlebar_color(hwnd, c);
                    }
                }
                wallpaper_rust::winplat::set_rounded_corners(hwnd);
            }
        }

        // minimise shortly after startup (viewport commands during frame 0 are dropped)
        if self.minimized && self.started.elapsed().as_secs_f32() > 0.4 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            self.minimized = false;
        }

        self.app.tick();

        if self.wallpaper_mode {
            wallpaper_rust::ui::views::draw_wallpaper(ctx, &mut self.app);
        } else {
            wallpaper_rust::ui::views::draw(ctx, &mut self.app);
        }

        // Hide-to-background: ask the OS to hide the window, keep running.
        if self.app.tray_hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        // Keep repainting while video plays so frames are pumped.
        if self.app.player.is_playing() {
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.settings.save();
    }
}

/// Headless self-test: validates settings round-trip, library scanning,
/// media probing and frame decoding. Returns process exit code.
fn selftest() -> i32 {
    let mut failures: Vec<String> = Vec::new();
    let mut log = String::new();
    let mut check = |name: &str, ok: bool, detail: &str| {
        let mark = if ok { "PASS" } else { "FAIL" };
        log.push_str(&format!("[{mark}] {name} {detail}\n"));
        if !ok {
            failures.push(name.to_string());
        }
    };

    // 1. settings round-trip
    let s = Settings {
        fps: 45,
        volume: 0.5,
        ..Default::default()
    };
    let text = serde_json::to_string(&s).unwrap_or_default();
    let back: Settings = serde_json::from_str(&text).unwrap_or_default();
    check("settings round-trip", back.fps == 45 && (back.volume - 0.5).abs() < 1e-6, "");

    // 2. library scan finds the bundled workshop assets
    let assets = std::path::Path::new("assets/workshop");
    let entries = wallpaper_rust::library::scan_recursive(assets);
    let videos = entries
        .iter()
        .filter(|e| e.kind == wallpaper_rust::library::MediaKind::Video)
        .count();
    check(
        "library scan",
        entries.len() > 0,
        &format!("({} media, {} videos)", entries.len(), videos),
    );

    // 3. ffprobe on the first video
    if let Some(v) = entries
        .iter()
        .find(|e| e.kind == wallpaper_rust::library::MediaKind::Video)
    {
        let info = wallpaper_rust::media::probe(&v.path);
        match info {
            Some(i) => check(
                "ffprobe",
                i.duration > 0.0 && i.width > 0,
                &format!("({:.1}s {}x{})", i.duration, i.width, i.height),
            ),
            None => check("ffprobe", false, "(probe failed)"),
        }

        // 4. decode real frames through ffmpeg
        let mut player = wallpaper_rust::player::VideoPlayer::new(320, 180);
        player.load(&v.path);
        player.set_fps(60);
        player.play();
        let mut frames = 0;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while frames < 5 && std::time::Instant::now() < deadline {
            if player.tick() {
                frames += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        check("frame decode", frames >= 5, &format!("({frames} frames)"));
        let avg = player.average_color();
        check("average colour", avg.is_some(), &format!("({avg:?})"));
    } else {
        check("ffprobe", false, "(no video found)");
    }

    // 5. image loading
    if let Some(img) = entries
        .iter()
        .find(|e| e.kind == wallpaper_rust::library::MediaKind::Image)
    {
        let ok = image::open(&img.path).is_ok();
        check("image decode", ok, &format!("({})", img.file_name()));
    } else {
        check("image decode", false, "(no image found)");
    }

    // 6. scene package (.pkg) parsing and texture decoding
    let pkg_path = std::path::Path::new(
        r"C:\Program Files (x86)\Steam\steamapps\workshop\content\431960\1120440003\scene.pkg",
    );
    if pkg_path.is_file() {
        match wallpaper_rust::scene::ScenePackage::open(pkg_path) {
            Ok(pkg) => {
                let entry_count = pkg.entries.len();
                check("scene package", entry_count > 0, &format!("({entry_count} entries)"));
                let scene_ok = pkg.get_json("scene.json").is_some();
                check("scene.json parsed", scene_ok, "");
                // decode the first .tex entry
                let tex_name = pkg.list().into_iter().find(|n| n.ends_with(".tex"));
                match tex_name {
                    Some(name) => match pkg.get(name).and_then(wallpaper_rust::scene::SceneTexture::parse) {
                        Some(tex) => check(
                            "texture decode",
                            tex.width > 0 && tex.rgba.len() == (tex.width * tex.height * 4) as usize,
                            &format!("({}x{} rgba {} bytes)", tex.width, tex.height, tex.rgba.len()),
                        ),
                        None => check("texture decode", false, "(decode failed)"),
                    },
                    None => check("texture decode", false, "(no .tex entry)"),
                }

                // render 3 scene frames
                let mut renderer = wallpaper_rust::scenerender::SceneRenderer::from_package(&pkg, 480, 270);
                let f1 = renderer.render(1.0 / 30.0);
                let f2 = renderer.render(1.0 / 30.0);
                let f3 = renderer.render(1.0 / 30.0);
                let nonblank = f1.chunks_exact(4).any(|px| px[0] > 8 || px[1] > 8 || px[2] > 8);
                let animated = f1 != f3;
                check(
                    "scene render",
                    f1.len() == 480 * 270 * 4 && nonblank,
                    &format!("({} bytes, non-blank: {nonblank}, animated: {animated})", f2.len()),
                );
            }
            Err(_) => check("scene package", false, "(cannot open)"),
        }
    } else {
        check("scene package", false, "(scene.pkg not found)");
    }

    let summary = format!(
        "\n{} checks, {} failed\n",
        log.lines().count(),
        failures.len()
    );
    log.push_str(&summary);
    // always write the log next to the exe so the GUI build is testable
    let log_path = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("selftest.log")))
        .unwrap_or_else(|| std::path::PathBuf::from("selftest.log"));
    let _ = std::fs::write(&log_path, &log);
    // also print when a console is attached
    print!("{log}");
    if failures.is_empty() {
        0
    } else {
        1
    }
}
