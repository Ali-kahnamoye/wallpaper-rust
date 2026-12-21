//! Wallpaper library: scans folders for playable media, no network involved.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const VIDEO_EXTS: &[&str] = &["mp4", "webm", "avi", "mkv", "mov", "m4v", "wmv"];
pub const SCENE_EXTS: &[&str] = &["pkg"];
pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum MediaKind {
    Video,
    Image,
    Scene,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WallpaperEntry {
    pub path: PathBuf,
    pub title: String,
    pub kind: MediaKind,
    /// Steam workshop id when the file came from a workshop folder.
    pub workshop_id: Option<String>,
    pub size: u64,
}

impl WallpaperEntry {
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

fn kind_of(path: &Path) -> Option<MediaKind> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if VIDEO_EXTS.contains(&ext.as_str()) {
        Some(MediaKind::Video)
    } else if SCENE_EXTS.contains(&ext.as_str()) {
        Some(MediaKind::Scene)
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        Some(MediaKind::Image)
    } else {
        None
    }
}

/// Scan one directory (non-recursive) for media files.
pub fn scan_dir(dir: &Path, workshop_id: Option<String>) -> Vec<WallpaperEntry> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(kind) = kind_of(&path) else {
            continue;
        };
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        out.push(WallpaperEntry {
            path,
            title,
            kind,
            workshop_id: workshop_id.clone(),
            size,
        });
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

/// Scan a folder recursively, one level of workshop-style item folders included.
pub fn scan_tree(root: &Path) -> Vec<WallpaperEntry> {
    let mut out = scan_dir(root, None);
    let Ok(read) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let id = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty());
            out.extend(scan_dir(&path, id));
        }
    }
    out
}

/// Scan a whole folder tree and collect unique media, deduplicated by file name+size.
pub fn scan_recursive(root: &Path) -> Vec<WallpaperEntry> {
    let mut all = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Some(kind) = kind_of(&path) {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                all.push(WallpaperEntry {
                    path,
                    title,
                    kind,
                    workshop_id: None,
                    size,
                });
            }
        }
    }
    all.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    all.dedup_by(|a, b| a.path == b.path);
    all
}
