# Wallpaper Rust - a free, local-only wallpaper engine

A lightweight re-implementation of the Wallpaper Engine idea in Rust (egui).
No Steam, no servers, no subscriptions: it plays any video or image you own.

## Features

- Video wallpapers (mp4, webm, avi, mkv, mov, m4v, wmv) via ffmpeg frame piping
- Image wallpapers (jpg, png, gif, webp, bmp)
- Library browser that scans a folder tree (also reads a Steam Workshop folder)
- Timeline seek, play/pause, FPS + volume controls
- Trim / repeat segment: loop only a selected part of a video (e.g. 10s of a 20s clip)
- Fill (cover) or fit (contain) scaling
- Transparent Windows taskbar option
- Title-bar tint from the wallpaper's average colour
- Autostart with Windows (HKCU Run key, visible in Task Manager - Startup), plus
  a "start hidden in background" option
- Wallpaper mode that parents the window to the desktop WorkerW (`--wallpaper`)
- Settings persist in `%APPDATA%\WallpaperRust\settings.json`

## Requirements

- Windows 10/11
- ffmpeg + ffprobe on PATH (or set `WALLPAPER_FFMPEG_DIR` to a folder containing them)

## Build

```
cargo build --release
```

The exe lands in `target\release\wallpaper-rust.exe`.

## Run

```
wallpaper-rust.exe            # normal window
wallpaper-rust.exe --wallpaper   # renders as the desktop wallpaper
wallpaper-rust.exe --minimized   # starts in the background
wallpaper-rust.exe --selftest    # headless checks, writes selftest.log
```

## Library

Click **Open folder** and point it at any folder of videos/images, or at a
Steam Workshop content folder (`Steam\steamapps\workshop\content\431960`) and
every wallpaper you downloaded shows up in the list. **Add file** opens a
single file. Nothing is uploaded anywhere.

## Layout

```
src/
  main.rs      entry point, eframe app, --selftest
  lib.rs       crate root
  settings.rs  persisted settings
  media.rs     ffprobe probing + ffmpeg/ffprobe discovery
  player.rs    video frame decoding through ffmpeg's raw RGBA pipe
  library.rs   folder scanning (video/image)
  tray.rs      hide/show window to background
  winplat.rs   desktop parenting, taskbar transparency, title-bar tint, autostart
  ui/mod.rs    App state + texture handling
  ui/views.rs  the actual egui pages
```
