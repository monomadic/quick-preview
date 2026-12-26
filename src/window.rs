use std::time::Duration;

use eframe::egui::{self, Color32, ColorImage, RichText, TextureHandle, TextureOptions};
use sb_media::SeekablePlayer;

use crate::PreviewOptions;

pub fn show(options: PreviewOptions) -> eframe::Result {
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Preview")
            .with_inner_size([options.width as f32, options.height as f32])
            .with_min_inner_size([320.0, 180.0])
            .with_decorations(false)
            .with_transparent(true),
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
    hover_until: f64,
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
            hover_until: 0.0,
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
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.set_playing(!self.playing);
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
                if response.hovered() {
                    self.hover_until = ctx.input(|i| i.time) + 1.5;
                }

                if ctx.input(|i| i.time) <= self.hover_until {
                    let controls = egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 16.0, rect.bottom() - 68.0),
                        egui::pos2(rect.right() - 16.0, rect.bottom() - 12.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(controls), |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_black_alpha(210))
                            .corner_radius(9)
                            .inner_margin(8)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui.button(if self.playing { "⏸" } else { "▶" }).clicked()
                                    {
                                        self.set_playing(!self.playing);
                                    }
                                    let mut at = self.position as f32;
                                    let slider = egui::Slider::new(
                                        &mut at,
                                        0.0..=self.duration.max(0.01) as f32,
                                    )
                                    .show_value(false);
                                    if ui
                                        .add_sized([ui.available_width() - 80.0, 24.0], slider)
                                        .changed()
                                    {
                                        self.seek(at as f64);
                                    }
                                    if ui.button(if self.expanded { "↙" } else { "⛶" }).clicked()
                                    {
                                        self.expand(&ctx);
                                    }
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "{} / {}",
                                        clock(self.position),
                                        clock(self.duration)
                                    ))
                                    .small()
                                    .color(Color32::LIGHT_GRAY),
                                );
                            });
                    });
                }
            });
        ctx.request_repaint_after(Duration::from_millis(if self.playing { 16 } else { 100 }));
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}
