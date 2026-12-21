//! The egui interface: a library browser, a wallpaper view and settings.
pub mod views;

use crate::library::{scan_recursive, MediaKind, WallpaperEntry};
use crate::player::{Frame, VideoPlayer};
use crate::settings::Settings;
use egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, Vec2};
use std::path::{Path, PathBuf};

#[derive(PartialEq, Clone, Copy)]
pub enum Page {
    Library,
    Settings,
}

pub struct App {
    pub settings: Settings,
    pub page: Page,
    pub library: Vec<WallpaperEntry>,
    pub library_root: Option<PathBuf>,
    pub filter: String,
    pub selected: Option<usize>,
    pub player: VideoPlayer,
    pub scene: Option<crate::scenerender::SceneRenderer>,
    pub scene_path: Option<PathBuf>,
    pub texture: Option<TextureHandle>,
    pub image_texture: Option<TextureHandle>,
    pub image_preview: Option<TextureHandle>,
    pub image: Option<ColorImage>,
    pub status: String,
    pub tray_hidden: bool,
    pub dominant_color: Option<[u8; 3]>,
    pub apply_count: u64,
    pub scene_dt: f32,
    // dashboard stats
    pub started_at: std::time::Instant,
}

impl App {
    pub fn new() -> Self {
        let settings = Settings::load();
        let mut app = Self {
            player: VideoPlayer::new(1920, 1080),
            scene: None,
            scene_path: None,
            settings,
            page: Page::Library,
            library: Vec::new(),
            library_root: None,
            filter: String::new(),
            selected: None,
            texture: None,
            image_texture: None,
            image_preview: None,
            image: None,
            status: "Choose a folder with Open folder, or add videos with Add file.".into(),
            tray_hidden: false,
            dominant_color: None,
            apply_count: 0,
            scene_dt: 0.0,
            started_at: std::time::Instant::now(),
        };
        app.player.set_fps(app.settings.fps);
        app.player.set_volume(app.settings.volume);
        app.player
            .set_loop(app.settings.loop_start, app.settings.loop_end, app.settings.loop_segment);
        // remember the last media
        if let Some(last) = app.settings.last_media.clone() {
            let p = PathBuf::from(last);
            if p.is_file() {
                app.open_media(&p);
            }
        }
        app
    }

    pub fn scan_folder(&mut self, dir: &Path) {
        self.library = scan_recursive(dir);
        self.library_root = Some(dir.to_path_buf());
        self.status = format!("{} wallpapers found in {}", self.library.len(), dir.display());
    }

    pub fn open_media(&mut self, path: &Path) {
        if path.extension().map(|e| e.eq_ignore_ascii_case("pkg")).unwrap_or(false) {
            self.player.pause();
            self.image = None;
            match crate::scenerender::SceneRenderer::open(path, 960, 540) {
                Ok(sr) => {
                    self.scene = Some(sr);
                    self.scene_path = Some(path.to_path_buf());
                    self.status = format!("Scene wallpaper: {}", path.display());
                }
                Err(e) => {
                    self.status = format!("Cannot open scene: {e}");
                }
            }
            self.settings.last_media = Some(path.to_string_lossy().to_string());
            self.settings.save();
            self.apply_count += 1;
            return;
        }
        let kind = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .map(|e| {
                if crate::library::VIDEO_EXTS.contains(&e.as_str()) {
                    MediaKind::Video
                } else {
                    MediaKind::Image
                }
            })
            .unwrap_or(MediaKind::Image);
        match kind {
            MediaKind::Scene => {
                self.player.pause();
                self.image = None;
                match crate::scenerender::SceneRenderer::open(path, 960, 540) {
                    Ok(sr) => {
                        self.scene = Some(sr);
                        self.scene_path = Some(path.to_path_buf());
                        self.status = format!("Scene wallpaper: {}", path.display());
                    }
                    Err(e) => self.status = format!("Cannot open scene: {e}"),
                }
            }
            MediaKind::Video => {
                self.image = None;
                self.image_texture = None;
                self.player.load(path);
                self.player.play();
                self.status = format!("Playing {}", path.display());
            }
            MediaKind::Image => {
                self.player.pause();
                self.load_image(path);
            }
        }
        self.settings.last_media = Some(path.to_string_lossy().to_string());
        self.settings.save();
        self.apply_count += 1;
    }

    pub fn load_image(&mut self, path: &Path) {
        match image::open(path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                // Downscale huge images for memory sanity
                let max_w = 1920usize;
                let (w, h, bytes) = if size[0] > max_w {
                    let scaled = image::imageops::resize(
                        &rgba,
                        max_w as u32,
                        (size[1] * max_w / size[0]) as u32,
                        image::imageops::FilterType::Triangle,
                    );
                    let s = [scaled.width() as usize, scaled.height() as usize];
                    (s[0], s[1], scaled.into_raw())
                } else {
                    (size[0], size[1], rgba.into_raw())
                };
                let ci = ColorImage::from_rgba_unmultiplied([w, h], &bytes);
                self.image = Some(ci);
                self.image_texture = None; // uploaded lazily by the UI
                self.status = format!("Image wallpaper: {}", path.display());
            }
            Err(e) => {
                self.status = format!("Cannot load image: {e}");
            }
        }
    }

    /// Upload the current video frame to egui, returns the texture.
    pub fn video_texture(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        let frame: &Frame = self.player.latest_frame()?;
        let ci = ColorImage::from_rgba_unmultiplied(
            [frame.width, frame.height],
            &frame.rgba,
        );
        let name = format!("videoframe-{}", self.player.frames_shown());
        // Reuse one texture handle by name each frame
        let tex = ctx.load_texture(name, ci, TextureOptions::LINEAR);
        self.texture = Some(tex);
        self.texture.as_ref()
    }

    pub fn image_texture(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        if self.image_texture.is_none() {
            if let Some(img) = &self.image {
                self.image_texture =
                    Some(ctx.load_texture("image-wallpaper", img.clone(), TextureOptions::LINEAR));
            }
        }
        self.image_texture.as_ref()
    }

    pub fn tick(&mut self) {
        if self.settings.loop_segment {
            self.player.set_loop(
                self.settings.loop_start,
                self.settings.loop_end,
                true,
            );
        } else {
            self.player
                .set_loop(0.0, 0.0, true);
        }
        if self.player.is_playing() {
            self.player.tick();
        }
        if self.scene.is_some() {
            self.scene_dt = (self.scene_dt + 1.0 / 30.0).min(0.2);
        }
        if self.settings.auto_theme {
            if let Some(c) = self.player.average_color() {
                self.dominant_color = Some(c);
            }
        }
    }

    /// Paint a media entry filling the given rect (cover or contain).
    pub fn paint_media(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        texture: &TextureHandle,
        src_size: Vec2,
    ) {
        let painter = ui.painter_at(rect);
        let avail = rect.size();
        let tex_aspect = src_size.x / src_size.y.max(1.0);
        let avail_aspect = avail.x / avail.y.max(1.0);
        let fill = if self.settings.fill_cover {
            // cover: scale so the short side fits
            if avail_aspect > tex_aspect {
                // area wider than texture: height fits
                Vec2::new(avail.y * tex_aspect, avail.y)
            } else {
                Vec2::new(avail.x, avail.x / tex_aspect)
            }
        } else {
            if avail_aspect > tex_aspect {
                Vec2::new(avail.y * tex_aspect, avail.y)
            } else {
                Vec2::new(avail.x, avail.x / tex_aspect)
            }
        };
        let draw_rect = Rect::from_center_size(rect.center(), fill);
        painter.image(
            texture.id(),
            draw_rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// Format seconds as m:ss.
pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
