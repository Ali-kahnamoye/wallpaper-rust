/// UI panel - main interface component
use egui;
use video_player::VideoPlayer;

/// Show the main UI panel for Wallpaper Rust
pub fn main_panel(
    ui: &mut egui::Context,
    is_playing: &mut bool,
    video_player: &mut Option<VideoPlayer>,
    file_path: &mut String,
) {
    ui.vertical_centered(|ui| {
        ui.heading("Wallpaper Engine - Rust Edition");
        ui.add_space(20.0);
        
        // File selection row
        ui.horizontal(|ui| {
            ui.label("Video File:");
            ui.text_edit_singleline(file_path)
                .desired_width(f32::INFINITY);
            if ui.button("Browse").clicked() {
                // TODO: Open file dialog
                // *file_path = rfd::FileDialog::new()
                //     .add_filter("Video", &["mp4", "webm", "avi", "mkv"])
                //     .pick_file()
                //     .unwrap_or_default();
            }
        });
        
        if file_path.is_empty() {
            ui.label("Select a video file to use as wallpaper");
            return;
        }
        
        // Video info display
        ui.horizontal(|ui| {
            ui.label("Duration:");
            if let Some(vp) = video_player {
                ui.label(format!("{:.1}s", vp.duration()));
            } else {
                ui.label("Unknown");
            }
        });
        
        ui.horizontal(|ui| {
            ui.label("Position:");
            if let Some(vp) = video_player {
                ui.add(
                    egui::Slider::new(&mut vp.position(), 0.0..=vp.duration()).text(""),
                );
            }
        });
        
        // Play/pause control
        ui.horizontal(|ui| {
            if *is_playing {
                if ui.button("Pause").clicked() {
                    if let Some(vp) = video_player {
                        vp.toggle_play();
                    }
                }
            } else {
                if ui.button("Play").clicked() {
                    if let Some(vp) = video_player {
                        vp.toggle_play();
                    }
                }
            }
        });
        
        // Segment repeat settings
        ui.horizontal(|ui| {
            ui.label("Repeat segment:");
        });
        
        ui.horizontal(|ui| {
            if let Some(vp) = video_player {
                ui.add(
                    egui::Slider::new(&mut vp.segment_start(), 0.0..=vp.duration()).text("Start"),
                );
                ui.add(
                    egui::Slider::new(&mut vp.segment_end(), 0.0..=vp.duration()).text("End"),
                );
            }
        });
        
        // Timeline seek bar
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label("Seek:");
            if let Some(vp) = video_player {
                ui.add(
                    egui::Slider::new(&mut vp.position(), 0.0..=vp.duration()).text(""),
                );
            }
        });
        
        // Instructions
        ui.add_space(20.0);
        ui.label("Features:");
        ui.label("• Video wallpaper playback");
        ui.label("• Timeline seeking and segment repeat");
        ui.label("• Windows taskbar transparency");
        ui.label("• Theme adaptation from video colors");
        ui.label("• Autostart control");
    });
}