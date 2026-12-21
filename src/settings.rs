//! Persisted application settings.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_volume() -> f32 {
    0.0
}
fn default_fps() -> u32 {
    30
}
fn true_() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// Last media the user opened.
    pub last_media: Option<String>,
    /// wallpaper or window mode.
    pub fullscreen: bool,
    /// Playback volume, 0..=1. Muted by default (wallpapers rarely want sound).
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    /// Looping media restarts at `loop_start` instead of 0.
    pub loop_segment: bool,
    pub loop_start: f64,
    pub loop_end: f64,
    /// Fill mode: cover (fill, may crop) or contain (letterbox).
    #[serde(default = "true_")]
    pub fill_cover: bool,
    /// Start with the Windows taskbar made transparent.
    pub taskbar_transparent: bool,
    /// Tint the title bar with the media's dominant colour.
    pub auto_theme: bool,
    /// Launch this app at logon via HKCU Run.
    pub autostart: bool,
    /// Start hidden to the tray-less background (minimised) at launch.
    pub start_minimized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_media: None,
            fullscreen: false,
            volume: 0.0,
            fps: 30,
            loop_segment: false,
            loop_start: 0.0,
            loop_end: 0.0,
            fill_cover: true,
            taskbar_transparent: false,
            auto_theme: false,
            autostart: false,
            start_minimized: false,
        }
    }
}

impl Settings {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("WallpaperRust").join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}
