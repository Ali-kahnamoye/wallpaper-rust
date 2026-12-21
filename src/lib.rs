//! Wallpaper Rust: a lightweight, local-only video/image wallpaper engine.
pub mod library;
pub mod media;
pub mod player;
pub mod scene;
pub mod scenerender;
pub mod settings;
pub mod tray;
pub mod ui;

#[cfg(windows)]
pub mod winplat;
