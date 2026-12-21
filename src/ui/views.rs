//! Drawing code for the app pages: a Wallpaper Engine style layout with a
//! left sidebar, a wallpaper card grid and a right properties panel.
use super::{fmt_time, App, Page};
use crate::settings::Settings;
use egui::{Color32, RichText, Sense, Stroke, Vec2};

const PANEL_BG: Color32 = Color32::from_rgb(18, 19, 23);
const CARD_BG: Color32 = Color32::from_rgb(24, 26, 32);
const CARD_BG_HOVER: Color32 = Color32::from_rgb(34, 37, 46);
const ACCENT: Color32 = Color32::from_rgb(99, 166, 255);
const TEXT_DIM: Color32 = Color32::from_rgb(150, 155, 165);

pub fn draw(ctx: &egui::Context, app: &mut App) {
    // ---------------- left sidebar ----------------
    egui::SidePanel::left("sidebar")
        .resizable(false)
        .exact_width(168.0)
        .frame(egui::Frame::none().fill(PANEL_BG).inner_margin(egui::Margin::symmetric(10.0, 14.0)))
        .show(ctx, |ui| {
            ui.label(RichText::new("Wallpaper Rust").strong().size(16.0));
            ui.add_space(18.0);
            sidebar_item(ui, app, Page::Library, "Library");
            sidebar_item(ui, app, Page::Settings, "Settings");
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(RichText::new("OPEN").color(TEXT_DIM).size(10.0));
            ui.add_space(4.0);
            if ui.button("Open folder").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    app.scan_folder(&dir);
                }
            }
            if ui.button("Add file").clicked() {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("Media", &["mp4", "webm", "avi", "mkv", "jpg", "png", "gif", "pkg"])
                    .pick_file()
                {
                    app.open_media(&file);
                }
            }
            ui.add_space(8.0);
            if ui.button("Rescan").clicked() {
                if let Some(root) = app.library_root.clone() {
                    app.scan_folder(&root);
                }
            }
            // bottom: playback status
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} wallpapers",
                        app.library.len()
                    ))
                    .color(TEXT_DIM)
                    .size(11.0),
                );
                let playing = app.player.is_playing() || app.scene.is_some();
                ui.label(
                    RichText::new(if playing { "playing" } else { "idle" })
                        .color(if playing { ACCENT } else { TEXT_DIM })
                        .size(11.0),
                );
            });
        });

    // ---------------- bottom status ----------------
    egui::TopBottomPanel::bottom("statusbar")
        .frame(egui::Frame::none().fill(PANEL_BG).inner_margin(egui::Margin::symmetric(10.0, 6.0)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&app.status).color(TEXT_DIM).size(11.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} fps  |  applied {}",
                            app.settings.fps, app.apply_count
                        ))
                        .color(TEXT_DIM)
                        .size(11.0),
                    );
                });
            });
        });

    // ---------------- right properties panel ----------------
    if app.page == Page::Library {
        egui::SidePanel::right("properties")
            .resizable(true)
            .default_width(280.0)
            .frame(egui::Frame::none().fill(PANEL_BG).inner_margin(egui::Margin::same(12.0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    properties(ui, app);
                });
            });
    }

    // ---------------- centre ----------------
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(Color32::from_rgb(14, 15, 18)).inner_margin(egui::Margin::same(12.0)))
        .show(ctx, |ui| match app.page {
            Page::Library => grid_page(ui, app),
            Page::Settings => settings_page(ui, app),
        });
}

fn sidebar_item(ui: &mut egui::Ui, app: &mut App, page: Page, label: &str) {
    let selected = app.page == page;
    let text = RichText::new(label)
        .color(if selected { Color32::WHITE } else { TEXT_DIM })
        .size(13.0);
    let resp = egui::Frame::none()
        .fill(if selected {
            Color32::from_rgb(38, 42, 52)
        } else {
            Color32::TRANSPARENT
        })
        .rounding(6.0)
        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(text);
        })
        .response
        .interact(Sense::click());
    if resp.clicked() {
        app.page = page;
    }
    ui.add_space(2.0);
}

fn grid_page(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("WALLPAPERS").color(TEXT_DIM).size(11.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.filter)
                    .hint_text("Search…")
                    .desired_width(180.0),
            );
        });
    });
    ui.add_space(8.0);

    let filter = app.filter.to_lowercase();
    let entries: Vec<(usize, crate::library::WallpaperEntry)> = app
        .library
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            filter.is_empty()
                || e.title.to_lowercase().contains(&filter)
                || e.file_name().to_lowercase().contains(&filter)
        })
        .map(|(i, e)| (i, e.clone()))
        .collect();

    let mut clicked: Option<usize> = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if entries.is_empty() {
                ui.label(
                    RichText::new("No wallpapers yet. Open a folder with the button on the left.")
                        .color(TEXT_DIM),
                );
                return;
            }
            let spacing = 10.0;
            let cols = ((ui.available_width() + spacing) / (230.0 + spacing))
                .floor()
                .max(1.0) as usize;
            let card_w = (ui.available_width() - spacing * (cols as f32 - 1.0)) / cols as f32;
            let card_h = card_w * 0.75 + 34.0;
            let mut idx = 0;
            while idx < entries.len() {
                ui.horizontal(|ui| {
                    for _ in 0..cols {
                        if idx >= entries.len() {
                            break;
                        }
                        let (real_idx, entry) = &entries[idx];
                        idx += 1;
                        let selected = app.selected == Some(*real_idx);
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(card_w, card_h),
                            Sense::click(),
                        );
                        let hovered = resp.hovered();
                        let painter = ui.painter_at(rect);
                        // card background
                        painter.rect_filled(
                            rect,
                            8.0,
                            if selected {
                                Color32::from_rgb(42, 50, 66)
                            } else if hovered {
                                CARD_BG_HOVER
                            } else {
                                CARD_BG
                            },
                        );
                        // thumbnail area
                        let thumb = egui::Rect::from_min_max(
                            rect.min + Vec2::new(4.0, 4.0),
                            egui::pos2(rect.max.x - 4.0, rect.max.y - 34.0),
                        );
                        painter.rect_filled(thumb, 6.0, Color32::from_rgb(10, 11, 14));
                        let kind_label = match entry.kind {
                            crate::library::MediaKind::Video => "VIDEO",
                            crate::library::MediaKind::Image => "IMAGE",
                            crate::library::MediaKind::Scene => "SCENE",
                        };
                        let kind_col = match entry.kind {
                            crate::library::MediaKind::Video => Color32::from_rgb(120, 220, 150),
                            crate::library::MediaKind::Image => Color32::from_rgb(230, 190, 110),
                            crate::library::MediaKind::Scene => ACCENT,
                        };
                        painter.text(
                            thumb.center(),
                            egui::Align2::CENTER_CENTER,
                            kind_label,
                            egui::FontId::proportional(24.0),
                            kind_col.gamma_multiply(0.5),
                        );
                        painter.text(
                            egui::pos2(rect.min.x + 8.0, rect.max.y - 26.0),
                            egui::Align2::LEFT_CENTER,
                            &entry.title,
                            egui::FontId::proportional(12.0),
                            Color32::from_rgb(220, 222, 228),
                        );
                        painter.text(
                            egui::pos2(rect.max.x - 8.0, rect.max.y - 12.0),
                            egui::Align2::RIGHT_CENTER,
                            format!("{:.1} MB", entry.size as f64 / 1024.0 / 1024.0),
                            egui::FontId::proportional(10.0),
                            TEXT_DIM,
                        );
                        if hovered {
                            painter.rect_stroke(
                                rect,
                                8.0,
                                Stroke::new(1.0_f32, ACCENT),
                            );
                        }
                        if resp.clicked() {
                            clicked = Some(*real_idx);
                        }
                    }
                });
                ui.add_space(spacing);
            }
        });

    if let Some(idx) = clicked {
        app.selected = Some(idx);
        let path = app.library[idx].path.clone();
        app.open_media(&path);
    }
}

fn properties(ui: &mut egui::Ui, app: &mut App) {
    ui.label(RichText::new("PROPERTIES").color(TEXT_DIM).size(11.0));
    ui.add_space(8.0);
    let selected = app.selected.and_then(|i| app.library.get(i)).cloned();
    match &selected {
        Some(entry) => {
            ui.label(RichText::new(&entry.title).strong().size(14.0));
            ui.add_space(4.0);
            ui.label(RichText::new(entry.file_name()).color(TEXT_DIM).size(11.0));
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Type").color(TEXT_DIM).size(11.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let t = match entry.kind {
                        crate::library::MediaKind::Video => "Video",
                        crate::library::MediaKind::Image => "Image",
                        crate::library::MediaKind::Scene => "Scene",
                    };
                    ui.label(RichText::new(t).size(11.0));
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Size").color(TEXT_DIM).size(11.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.1} MB", entry.size as f64 / 1024.0 / 1024.0))
                            .size(11.0),
                    );
                });
            });
            if let Some(id) = &entry.workshop_id {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Workshop").color(TEXT_DIM).size(11.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(id).size(11.0));
                    });
                });
            }
        }
        None => {
            ui.label(RichText::new("Select a wallpaper").color(TEXT_DIM).size(12.0));
        }
    }

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("PREVIEW").color(TEXT_DIM).size(11.0));
    ui.add_space(4.0);
    let avail = ui.available_size();
    let view_h = (avail.y - 260.0).max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x, view_h), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, Color32::from_rgb(10, 11, 14));
    let mut painted = false;
    if app.scene.is_some() {
        let dt = app.scene_dt;
        app.scene_dt = 0.0;
        let frame = app.scene.as_mut().map(|s| s.render(dt.max(1.0 / 60.0)));
        if let Some(rgba) = frame {
            let (w, h) = (960usize, 540usize);
            if rgba.len() == w * h * 4 {
                let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                let tex = ui
                    .ctx()
                    .load_texture("props-scene", ci, egui::TextureOptions::LINEAR);
                let draw = fit_rect(rect, w as f32, h as f32, app.settings.fill_cover);
                ui.painter().image(
                    tex.id(),
                    draw,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                painted = true;
                ui.ctx().request_repaint();
            }
        }
    } else if app.player.has_media() && app.player.is_playing() {
        let (w, h) = app.player.src_size();
        if let Some(tex_id) = app.video_texture(ui.ctx()).map(|t| t.id()) {
            let draw = fit_rect(rect, w as f32, h as f32, app.settings.fill_cover);
            ui.painter().image(
                tex_id,
                draw,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painted = true;
        }
    } else if let Some(size) = app.image.as_ref().map(|i| [i.size[0] as f32, i.size[1] as f32]) {
        let tex_id = app.image_texture(ui.ctx()).map(|t| t.id());
        if let Some(tex_id) = tex_id {
            let draw = fit_rect(rect, size[0], size[1], app.settings.fill_cover);
            ui.painter().image(
                tex_id,
                draw,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painted = true;
        }
    }
    if !painted {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No preview",
            egui::FontId::proportional(13.0),
            TEXT_DIM,
        );
    }

    ui.add_space(8.0);
    // transport
    ui.horizontal(|ui| {
        if ui.button(if app.player.is_playing() { "Pause" } else { "Play" }).clicked() {
            app.player.toggle();
        }
        if ui.button("Restart").clicked() {
            app.player.seek(0.0);
        }
    });
    if app.player.has_media() {
        ui.label(
            RichText::new(format!(
                "{} / {}",
                fmt_time(app.player.position()),
                fmt_time(app.player.duration())
            ))
            .color(TEXT_DIM)
            .monospace()
            .size(11.0),
        );
        let mut pos = app.player.position() as f32;
        let dur = app.player.duration().max(0.01) as f32;
        if ui.add(egui::Slider::new(&mut pos, 0.0..=dur).show_value(false)).changed() {
            app.player.seek(pos as f64);
        }
    }

    ui.add_space(6.0);
    ui.label(RichText::new("TRIM / REPEAT").color(TEXT_DIM).size(11.0));
    let dur = app.player.duration().max(0.01);
    let mut on = app.settings.loop_segment;
    if ui.checkbox(&mut on, "Repeat segment").changed() {
        app.settings.loop_segment = on;
        app.settings.save();
    }
    let mut start = app.settings.loop_start.min(dur);
    let mut end = if app.settings.loop_end <= 0.0 { dur } else { app.settings.loop_end.min(dur) };
    ui.add(egui::Slider::new(&mut start, 0.0..=dur).text("From"));
    ui.add(egui::Slider::new(&mut end, 0.0..=dur).text("To"));
    if end <= start + 0.2 {
        end = (start + 0.2).min(dur);
    }
    if start != app.settings.loop_start || end != app.settings.loop_end {
        app.settings.loop_start = start;
        app.settings.loop_end = end;
        app.settings.save();
    }
    ui.label(
        RichText::new(format!(
            "Loops {} .. {} ({:.1}s)",
            fmt_time(start),
            fmt_time(end),
            (end - start).max(0.0)
        ))
        .color(TEXT_DIM)
        .size(10.0),
    );

    ui.add_space(6.0);
    let mut vol = app.settings.volume;
    if ui.add(egui::Slider::new(&mut vol, 0.0..=1.0).text("Volume")).changed() {
        app.settings.volume = vol;
        app.player.set_volume(vol);
    }
    let mut fps = app.settings.fps;
    if ui.add(egui::Slider::new(&mut fps, 10..=60).text("FPS")).changed() {
        app.settings.fps = fps;
        app.player.set_fps(fps);
    }
    let mut cover = app.settings.fill_cover;
    ui.radio_value(&mut cover, true, "Fill (cover)");
    ui.radio_value(&mut cover, false, "Fit (contain)");
    app.settings.fill_cover = cover;
}

fn settings_page(ui: &mut egui::Ui, app: &mut App) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.label(RichText::new("SETTINGS").color(TEXT_DIM).size(11.0));
        ui.add_space(8.0);

        ui.heading("Desktop integration");
        ui.add_space(4.0);
        let mut changed = false;
        changed |= ui
            .checkbox(&mut app.settings.taskbar_transparent, "Transparent Windows taskbar")
            .changed();
        changed |= ui
            .checkbox(&mut app.settings.auto_theme, "Tint Windows title bar from wallpaper")
            .changed();
        changed |= ui
            .checkbox(&mut app.settings.autostart, "Start with Windows (autostart)")
            .changed();
        changed |= ui
            .checkbox(&mut app.settings.start_minimized, "Start hidden in background")
            .changed();
        if changed {
            #[cfg(windows)]
            {
                crate::winplat::set_autostart(app.settings.autostart);
            }
            app.settings.save();
        }

        ui.add_space(12.0);
        ui.heading("Playback");
        let mut changed = false;
        changed |= ui
            .checkbox(&mut app.settings.loop_segment, "Loop only the trimmed segment")
            .changed();
        changed |= ui
            .add(egui::Slider::new(&mut app.settings.fps, 10..=60).text("FPS"))
            .changed();
        changed |= ui
            .add(egui::Slider::new(&mut app.settings.volume, 0.0..=1.0).text("Volume"))
            .changed();
        if changed {
            app.player.set_fps(app.settings.fps);
            app.player.set_volume(app.settings.volume);
            app.settings.save();
        }

        ui.add_space(12.0);
        ui.heading("Library location");
        if let Some(root) = &app.library_root {
            ui.label(RichText::new(root.display().to_string()).monospace().size(11.0));
        } else {
            ui.label(RichText::new("No folder opened yet").color(TEXT_DIM));
        }
        ui.horizontal(|ui| {
            if ui.button("Open folder...").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    app.scan_folder(&dir);
                }
            }
            if ui.button("Rescan").clicked() {
                if let Some(root) = app.library_root.clone() {
                    app.scan_folder(&root);
                }
            }
        });

        ui.add_space(12.0);
        ui.heading("About");
        ui.label("Wallpaper Rust: a free, local-only wallpaper engine.");
        ui.label("No Steam, no servers: it plays any video, image or scene you own.");
        ui.label(
            RichText::new(format!("Settings: {}", Settings::config_path().display()))
                .color(TEXT_DIM)
                .size(10.0),
        );
    });
}

fn fit_rect(rect: egui::Rect, tex_w: f32, tex_h: f32, cover: bool) -> egui::Rect {
    let avail = rect.size();
    let tex_aspect = tex_w / tex_h.max(1.0);
    let avail_aspect = avail.x / avail.y.max(1.0);
    let size = if cover {
        if avail_aspect > tex_aspect {
            Vec2::new(avail.y * tex_aspect, avail.y)
        } else {
            Vec2::new(avail.x, avail.x / tex_aspect)
        }
    } else if avail_aspect > tex_aspect {
        Vec2::new(avail.y * tex_aspect, avail.y)
    } else {
        Vec2::new(avail.x, avail.x / tex_aspect)
    };
    egui::Rect::from_center_size(rect.center(), size)
}

/// Draw the wallpaper view filling the whole screen (used in wallpaper mode).
pub fn draw_wallpaper(ctx: &egui::Context, app: &mut App) {
    egui::CentralPanel::default()
        .frame(egui::Frame::none())
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
            let cover = app.settings.fill_cover;
            if app.scene.is_some() {
                let dt = app.scene_dt;
                app.scene_dt = 0.0;
                let frame = app.scene.as_mut().map(|s| s.render(dt.max(1.0 / 60.0)));
                if let Some(rgba) = frame {
                    let (w, h) = (960usize, 540usize);
                    if rgba.len() == w * h * 4 {
                        let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                        let tex = ui
                            .ctx()
                            .load_texture("wall-scene", ci, egui::TextureOptions::LINEAR);
                        let draw = fit_rect(rect, w as f32, h as f32, cover);
                        ui.painter().image(
                            tex.id(),
                            draw,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.ctx().request_repaint();
                    }
                }
            } else if app.player.has_media() {
                let (w, h) = app.player.src_size();
                if let Some(tex_id) = app.video_texture(ui.ctx()).map(|t| t.id()) {
                    let draw = fit_rect(rect, w as f32, h as f32, cover);
                    ui.painter().image(
                        tex_id,
                        draw,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            } else if let Some(size) = app.image.as_ref().map(|i| [i.size[0] as f32, i.size[1] as f32]) {
                let tex_id = app.image_texture(ui.ctx()).map(|t| t.id());
                if let Some(tex_id) = tex_id {
                    let draw = fit_rect(rect, size[0], size[1], cover);
                    ui.painter().image(
                        tex_id,
                        draw,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
        });
}
