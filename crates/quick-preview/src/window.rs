use std::time::Duration;

use eframe::egui::{self, Color32, ColorImage, Stroke, TextureHandle, TextureOptions};
use sb_media::SeekablePlayer;

use crate::PreviewOptions;

/// Open the preview window and run its event loop until the window closes.
/// Call this on the macOS main thread.
pub fn show(options: PreviewOptions) -> eframe::Result {
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Preview")
            .with_inner_size([options.width as f32, options.height as f32])
            .with_min_inner_size([320.0, 180.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false),
        ..Default::default()
    };
    eframe::run_native(
        "Preview",
        native,
        Box::new(move |cc| Ok(Box::new(Preview::new(cc, options)))),
    )
}

struct Preview {
    options: PreviewOptions,
    player: Option<SeekablePlayer>,
    texture: Option<TextureHandle>,
    duration: f64,
    position: f64,
    playing: bool,
    expanded: bool,
    controls_opacity: f32,
    last_ui_time: f64,
    error: Option<String>,
}

impl Preview {
    fn new(_cc: &eframe::CreationContext<'_>, options: PreviewOptions) -> Self {
        let meta = sb_media::probe(&options.path);
        let duration = meta.as_ref().and_then(|m| m.duration).unwrap_or(0.0);
        let playing = options.autoplay;
        let player = playing.then(|| Self::spawn(&options, 0.0)).flatten();
        let error = if player.is_none() && playing {
            Some("Could not open video".into())
        } else {
            None
        };
        Self {
            options,
            player,
            texture: None,
            duration,
            position: 0.0,
            playing,
            expanded: false,
            controls_opacity: 0.0,
            last_ui_time: 0.0,
            error,
        }
    }

    fn spawn(options: &PreviewOptions, at: f64) -> Option<SeekablePlayer> {
        SeekablePlayer::spawn(&options.path, options.width, options.height, at, None)
    }

    fn set_playing(&mut self, playing: bool) {
        if self.playing == playing {
            return;
        }
        self.playing = playing;
        if playing {
            self.player = Self::spawn(&self.options, self.position);
        } else {
            self.player = None;
        }
    }

    fn seek(&mut self, seconds: f64) {
        self.position = seconds.clamp(0.0, self.duration.max(0.0));
        if let Some(player) = &self.player {
            player.seek(self.position, false);
        } else {
            // Show the requested frame even while paused. A subsequent pause
            // keeps the last texture on screen.
            self.player = Self::spawn(&self.options, self.position);
        }
    }

    fn expand(&mut self, ctx: &egui::Context) {
        self.expanded = !self.expanded;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.expanded));
    }
}

impl eframe::App for Preview {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The default eframe clear has alpha 180. In a transparent borderless
        // window that paints a square veil around our rounded content.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.set_playing(!self.playing);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::Enter)) {
            self.expand(&ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.expanded {
                self.expand(&ctx);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if let Some(player) = &self.player {
            if let Some(rgba) = player.take_frame() {
                self.position = player.position();
                let image = ColorImage::from_rgba_unmultiplied(
                    [player.w as usize, player.h as usize],
                    &rgba,
                );
                if let Some(texture) = &mut self.texture {
                    texture.set(image, TextureOptions::LINEAR);
                } else {
                    self.texture = Some(ctx.load_texture("video", image, TextureOptions::LINEAR));
                }
                player.recycle(rgba);
                if !self.playing {
                    self.player = None;
                }
            } else if player.failed() {
                self.error = Some("Video decode failed".into());
                self.player = None;
                self.playing = false;
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
            .show(root, |ui| {
                let rect = ui.max_rect();
                ui.painter().rect_filled(rect, 12.0, Color32::BLACK);
                if let Some(texture) = &self.texture {
                    let size = texture.size_vec2();
                    let scale = (rect.width() / size.x).min(rect.height() / size.y);
                    let image_rect = egui::Rect::from_center_size(rect.center(), size * scale);
                    ui.put(
                        image_rect,
                        egui::Image::new((texture.id(), image_rect.size())).corner_radius(12),
                    );
                } else if let Some(error) = &self.error {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        error,
                        egui::FontId::proportional(15.0),
                        Color32::WHITE,
                    );
                }

                let response = ui.interact(rect, ui.scope_id().with("video"), egui::Sense::click());
                if response.double_clicked() {
                    self.expand(&ctx);
                }
                let now = ctx.input(|i| i.time);
                let dt = (now - self.last_ui_time).max(0.0) as f32;
                self.last_ui_time = now;
                if ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p))) {
                    self.controls_opacity = 1.0;
                } else {
                    self.controls_opacity = (self.controls_opacity - dt / 0.15).max(0.0);
                }

                if self.controls_opacity > 0.0 {
                    let previous_opacity = ui.opacity();
                    ui.set_opacity(previous_opacity * self.controls_opacity);
                    let controls = egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 14.0, rect.bottom() - 68.0),
                        egui::pos2(rect.right() - 14.0, rect.bottom() - 14.0),
                    );
                    ui.painter()
                        .rect_filled(controls, 12.0, Color32::from_black_alpha(190));
                    let center_y = controls.top() + 23.0;
                    let play_rect = egui::Rect::from_center_size(
                        egui::pos2(controls.left() + 27.0, center_y),
                        egui::vec2(36.0, 38.0),
                    );
                    let full_rect = egui::Rect::from_center_size(
                        egui::pos2(controls.right() - 27.0, center_y),
                        egui::vec2(36.0, 38.0),
                    );
                    let track = egui::Rect::from_min_max(
                        egui::pos2(play_rect.right() + 12.0, center_y - 1.5),
                        egui::pos2(full_rect.left() - 12.0, center_y + 1.5),
                    );
                    let seek_hit = track.expand2(egui::vec2(0.0, 14.0));
                    let painter = ui.painter();
                    painter.rect_filled(track, 2.0, Color32::from_white_alpha(72));
                    let progress = if self.duration > 0.0 {
                        (self.position / self.duration).clamp(0.0, 1.0) as f32
                    } else {
                        0.0
                    };
                    let x = track.left() + track.width() * progress;
                    painter.rect_filled(
                        egui::Rect::from_min_max(track.min, egui::pos2(x, track.bottom())),
                        2.0,
                        Color32::from_gray(235),
                    );
                    painter.circle_filled(egui::pos2(x, center_y), 5.0, Color32::WHITE);
                    draw_play(painter, play_rect.center(), self.playing);
                    draw_expand(painter, full_rect.center(), self.expanded);
                    painter.text(
                        egui::pos2(controls.center().x, controls.bottom() - 9.0),
                        egui::Align2::CENTER_BOTTOM,
                        format!("{} / {}", clock(self.position), clock(self.duration)),
                        egui::FontId::proportional(11.0),
                        Color32::from_white_alpha(175),
                    );
                    if ui
                        .interact(play_rect, ui.scope_id().with("play"), egui::Sense::click())
                        .clicked()
                    {
                        self.set_playing(!self.playing);
                    }
                    if ui
                        .interact(
                            full_rect,
                            ui.scope_id().with("expand"),
                            egui::Sense::click(),
                        )
                        .clicked()
                    {
                        self.expand(&ctx);
                    }
                    let seek = ui.interact(
                        seek_hit,
                        ui.scope_id().with("seek"),
                        egui::Sense::click_and_drag(),
                    );
                    if (seek.clicked() || seek.dragged()) && self.duration > 0.0 {
                        if let Some(pointer) = seek.interact_pointer_pos() {
                            let fraction =
                                ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
                            self.seek(fraction as f64 * self.duration);
                        }
                    }
                    ui.set_opacity(previous_opacity);
                }
            });
        let fading = self.controls_opacity > 0.0 && self.controls_opacity < 1.0;
        ctx.request_repaint_after(Duration::from_millis(if self.playing || fading {
            16
        } else {
            100
        }));
    }
}

fn draw_play(p: &egui::Painter, at: egui::Pos2, playing: bool) {
    if playing {
        for dx in [-4.0, 4.0] {
            p.line_segment(
                [at + egui::vec2(dx, -6.0), at + egui::vec2(dx, 6.0)],
                Stroke::new(2.5, Color32::WHITE),
            );
        }
    } else {
        p.add(egui::Shape::convex_polygon(
            vec![
                at + egui::vec2(-4.0, -7.0),
                at + egui::vec2(7.0, 0.0),
                at + egui::vec2(-4.0, 7.0),
            ],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
}

fn draw_expand(p: &egui::Painter, at: egui::Pos2, expanded: bool) {
    let color = Stroke::new(1.8, Color32::WHITE);
    let (outer, direction) = if expanded { (4.0, 1.0) } else { (9.0, -1.0) };
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            let corner = at + egui::vec2(sx * outer, sy * outer);
            p.line_segment(
                [corner, corner + egui::vec2(sx * direction * 4.0, 0.0)],
                color,
            );
            p.line_segment(
                [corner, corner + egui::vec2(0.0, sy * direction * 4.0)],
                color,
            );
        }
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}
