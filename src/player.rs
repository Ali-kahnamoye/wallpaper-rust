//! Video frame playback by piping raw frames out of ffmpeg.
//!
//! ffmpeg decodes the file and writes raw RGBA frames to stdout; a background
//! thread reads them into a bounded channel so the UI never blocks on I/O and
//! memory stays flat (only a few frames in flight).
use crate::media;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::thread;

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

pub struct VideoPlayer {
    path: Option<PathBuf>,
    duration: f64,
    src_width: u32,
    src_height: u32,
    playing: bool,
    /// Playback position in seconds at the last frame boundary.
    position: f64,
    /// Seconds since the last frame was consumed, to pace frames.
    last_frame_at: Option<std::time::Instant>,
    fps: u32,
    volume: f32,
    /// Target render size (wallpaper / window area).
    render_width: u32,
    render_height: u32,
    child: Option<Child>,
    frames: Option<Receiver<Frame>>,
    latest: Option<Frame>,
    /// Loop window in seconds, (start, end). end == 0 means whole file.
    loop_start: f64,
    loop_end: f64,
    looping: bool,
    // Frame timing / stats
    frames_shown: u64,
    started_at: Option<std::time::Instant>,
}

impl VideoPlayer {
    pub fn new(render_width: u32, render_height: u32) -> Self {
        Self {
            path: None,
            duration: 0.0,
            src_width: 1920,
            src_height: 1080,
            playing: false,
            position: 0.0,
            last_frame_at: None,
            fps: 30,
            volume: 0.0,
            render_width,
            render_height,
            child: None,
            frames: None,
            latest: None,
            loop_start: 0.0,
            loop_end: 0.0,
            looping: true,
            frames_shown: 0,
            started_at: None,
        }
    }

    pub fn set_fps(&mut self, fps: u32) {
        self.fps = fps.clamp(1, 120);
    }
    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
    }
    pub fn set_render_size(&mut self, w: u32, h: u32) {
        if (self.render_width, self.render_height) != (w, h) {
            self.render_width = w;
            self.render_height = h;
            if self.playing {
                self.restart_from(self.position);
            }
        }
    }
    pub fn set_loop(&mut self, start: f64, end: f64, enabled: bool) {
        self.loop_start = start.max(0.0);
        self.loop_end = end.max(0.0);
        self.looping = enabled;
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }
    pub fn position(&self) -> f64 {
        self.position
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn has_media(&self) -> bool {
        self.path.is_some()
    }
    pub fn frames_shown(&self) -> u64 {
        self.frames_shown
    }
    pub fn src_size(&self) -> (u32, u32) {
        (self.src_width, self.src_height)
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn load(&mut self, path: &Path) {
        let info = media::probe(path);
        if let Some(info) = info {
            self.duration = info.duration;
            self.src_width = info.width;
            self.src_height = info.height;
        }
        self.path = Some(path.to_path_buf());
        self.position = 0.0;
        self.loop_start = 0.0;
        self.loop_end = 0.0;
        self.frames_shown = 0;
        self.stop();
    }

    pub fn seek(&mut self, seconds: f64) {
        self.position = seconds.clamp(0.0, self.duration.max(0.0));
        if self.playing {
            self.restart_from(self.position);
        }
    }

    pub fn toggle(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn play(&mut self) {
        if self.path.is_none() || self.playing {
            return;
        }
        self.playing = true;
        self.started_at = Some(std::time::Instant::now());
        self.restart_from(self.position);
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.stop();
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.frames = None;
        self.last_frame_at = None;
    }

    fn restart_from(&mut self, start: f64) {
        self.stop();
        let Some(path) = self.path.clone() else {
            return;
        };
        let Some(ffmpeg) = media::find_tool("ffmpeg") else {
            return;
        };
        // Render at the requested size, preserving aspect ratio via letterbox-free
        // scale that keeps AR: fit inside render area.
        let (rw, rh) = self.fit_size();
        let filter = format!(
            "scale={rw}:{rh}:force_original_aspect_ratio=decrease,pad={rw}:{rh}:(ow-iw)/2:(oh-ih)/2:color=black"
        );
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-re"])
            .arg("-ss")
            .arg(format!("{start:.3}"))
            .arg("-i")
            .arg(&path)
            .args(["-an", "-vf"])
            .arg(&filter)
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => return,
        };
        let stdout = match child.stdout.take() {
            Some(s) => s,
            None => {
                let _ = child.kill();
                return;
            }
        };
        let frame_bytes = (rw as usize) * (rh as usize) * 4;
        let (tx, rx) = std::sync::mpsc::sync_channel::<Frame>(3);
        thread::spawn(move || {
            let mut reader = stdout;
            let mut buf = vec![0u8; frame_bytes];
            loop {
                match reader.read_exact(&mut buf) {
                    Ok(()) => {
                        let frame = Frame {
                            width: rw as usize,
                            height: rh as usize,
                            rgba: buf.clone(),
                        };
                        if tx.send(frame).is_err() {
                            break; // receiver dropped: player stopped
                        }
                    }
                    Err(_) => break, // EOF or killed
                }
            }
        });
        self.child = Some(child);
        self.frames = Some(rx);
        self.last_frame_at = None;
        self.position = start;
    }

    /// Render size that fits the source AR inside the render area.
    fn fit_size(&self) -> (u32, u32) {
        let rw = self.render_width.max(320);
        let rh = self.render_height.max(240);
        // even dimensions keep every codec happy
        (rw & !1, rh & !1)
    }

    /// Pull the next decoded frame, pacing to the requested fps. Returns true
    /// when a new frame is ready for display.
    pub fn tick(&mut self) -> bool {
        if !self.playing {
            return false;
        }
        // pace: only consume a frame every 1/fps seconds
        let frame_dt = std::time::Duration::from_secs_f64(1.0 / self.fps as f64);
        if let Some(last) = self.last_frame_at {
            if last.elapsed() < frame_dt {
                return false;
            }
        }
        let Some(rx) = &self.frames else {
            return false;
        };
        match rx.try_recv() {
            Ok(frame) => {
                self.latest = Some(frame);
                self.frames_shown += 1;
                self.last_frame_at = Some(std::time::Instant::now());
                self.position += 1.0 / self.fps as f64;
                // loop handling
                let end = if self.loop_end > self.loop_start {
                    self.loop_end
                } else {
                    self.duration
                };
                if self.duration > 0.0 && self.position >= end {
                    if self.looping {
                        let restart = if self.loop_start < end {
                            self.loop_start
                        } else {
                            0.0
                        };
                        self.restart_from(restart);
                    } else {
                        self.pause();
                        self.position = 0.0;
                    }
                }
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // stream ended (end of file without loop window)
                if self.looping && self.duration > 0.0 {
                    let restart = if self.loop_start > 0.0 {
                        self.loop_start
                    } else {
                        0.0
                    };
                    self.restart_from(restart);
                } else {
                    self.pause();
                }
                false
            }
        }
    }

    pub fn latest_frame(&self) -> Option<&Frame> {
        self.latest.as_ref()
    }

    /// A 1x1 average colour of the latest frame, useful for theme tinting.
    pub fn average_color(&self) -> Option<[u8; 3]> {
        let f = self.latest.as_ref()?;
        let step = ((f.width * f.height) / 4096).max(1);
        let mut r = 0u64;
        let mut g = 0u64;
        let mut b = 0u64;
        let mut n = 0u64;
        for i in (0..f.width * f.height).step_by(step) {
            let o = i * 4;
            r += f.rgba[o] as u64;
            g += f.rgba[o + 1] as u64;
            b += f.rgba[o + 2] as u64;
            n += 1;
        }
        if n == 0 {
            return None;
        }
        Some([(r / n) as u8, (g / n) as u8, (b / n) as u8])
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}
