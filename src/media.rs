//! Media probing through ffprobe.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct MediaInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub is_video: bool,
}

/// Locate an ffmpeg-family binary: explicit override, PATH, then common local tools.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let exe = format!("{name}.exe");
    // 1. environment override
    for var in ["WALLPAPER_FFMPEG_DIR"] {
        if let Some(dir) = std::env::var_os(var) {
            let p = PathBuf::from(dir).join(&exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // 2. next to our own executable (a bundled ffmpeg folder)
    if let Ok(own) = std::env::current_exe() {
        if let Some(dir) = own.parent() {
            let p = dir.join(&exe);
            if p.is_file() {
                return Some(p);
            }
            let p = dir.join("ffmpeg").join(&exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // 3. PATH
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        let p = dir.join(&exe);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Probe a media file. Returns None when ffprobe is missing or the file is unreadable.
pub fn probe(path: &Path) -> Option<MediaInfo> {
    let ffprobe = find_tool("ffprobe")?;
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: Value = serde_json::from_slice(&out.stdout).ok()?;
    let streams = json.get("streams")?.as_array()?;
    let vstream = streams.iter().find(|s| {
        s.get("codec_type").and_then(|c| c.as_str()) == Some("video")
            && s.get("disposition")
                .and_then(|d| d.get("attached_pic"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                == 0
    });
    let duration = json
        .pointer("/format/duration")
        .and_then(|d| d.as_str())
        .and_then(|d| d.parse::<f64>().ok())
        .or_else(|| {
            vstream
                .and_then(|s| s.get("duration"))
                .and_then(|d| d.as_str())
                .and_then(|d| d.parse::<f64>().ok())
        })
        .unwrap_or(0.0);
    let (width, height) = match vstream {
        Some(s) => (
            s.get("width").and_then(|w| w.as_u64()).unwrap_or(1920) as u32,
            s.get("height").and_then(|h| h.as_u64()).unwrap_or(1080) as u32,
        ),
        None => (1920, 1080),
    };
    Some(MediaInfo {
        duration,
        width,
        height,
        is_video: vstream.is_some(),
    })
}
